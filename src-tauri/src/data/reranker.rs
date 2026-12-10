use anyhow::{Context, Result, anyhow, bail, ensure};
use candle_core::{DType, Device, Module, Tensor};
use candle_nn::{Linear, VarBuilder, linear};
use candle_transformers::models::{
    bert::{BertModel, Config as BertConfig},
    xlm_roberta::{Config as XlmConfig, XLMRobertaModel},
};
use log::{info, warn};
use serde_json::Value;
use std::path::Path;
use tokenizers::{
    PaddingDirection, PaddingParams, PaddingStrategy, Tokenizer, TruncationDirection,
    TruncationParams, TruncationStrategy,
};

// 应用层上限，包含 query、candidate 和特殊 token。
// 这是速度/显存策略，不代表模型本身最多只支持 512。
const APP_MAX_LENGTH: usize = 512;

enum RerankModel {
    XlmRoberta {
        encoder: XLMRobertaModel,
        dense: Linear,
        out_proj: Linear,
    },
    Bert {
        encoder: BertModel,
        pooler: Linear,
        classifier: Linear,
    },
}

pub struct RerankEngine {
    model: RerankModel,
    tokenizer: Tokenizer,
    device: Device,
    vocab_size: usize,
    type_vocab_size: usize,
    max_length: usize,
    pad_id: u32,
}

#[derive(Debug, Clone)]
pub struct RerankResult {
    /// 候选文本在原始 candidates 列表中的下标。
    pub index: usize,
    /// sigmoid(logit)，范围为 0~1；不是经过校准的相关概率。
    pub score: f32,
}

impl RerankEngine {
    pub fn new(model_dir: &Path) -> Result<Self> {
        let device = Device::cuda_if_available(0).unwrap_or_else(|err| {
            warn!("CUDA 初始化失败，切换到 CPU：{}", err);
            Device::Cpu
        });
        Self::new_on_device(model_dir, device)
    }

    /// 可显式指定 Device::Cpu，用于和 GPU 或参考实现对照。
    pub fn new_on_device(model_dir: &Path, device: Device) -> Result<Self> {
        let config_path = model_dir.join("config.json");
        let tokenizer_path = model_dir.join("tokenizer.json");
        let weights_path = model_dir.join("model.safetensors");

        for path in [&config_path, &tokenizer_path, &weights_path] {
            ensure!(path.is_file(), "缺少模型文件：{}", path.display());
        }

        let config_text = std::fs::read_to_string(&config_path)
            .with_context(|| format!("读取 {} 失败", config_path.display()))?;
        let raw: Value = serde_json::from_str(&config_text).context("解析 config.json 失败")?;

        let model_type = raw
            .get("model_type")
            .and_then(Value::as_str)
            .context("config.json 缺少有效的 model_type")?;

        ensure!(
            matches!(model_type, "xlm-roberta" | "bert"),
            "不支持 model_type={}；此实现只支持标准 xlm-roberta / bert 序列分类模型",
            model_type
        );

        let vocab_size = config_usize(&raw, "vocab_size")?;
        let type_vocab_size = config_usize(&raw, "type_vocab_size")?;
        let hidden_size = config_usize(&raw, "hidden_size")?;
        let max_positions = config_usize(&raw, "max_position_embeddings")?;
        let pad_id_usize = config_usize(&raw, "pad_token_id")?;
        let pad_id = u32::try_from(pad_id_usize).context("pad_token_id 超出 u32 范围")?;

        ensure!(hidden_size > 0, "hidden_size 必须大于 0");
        ensure!(type_vocab_size > 0, "type_vocab_size 必须大于 0");
        ensure!(
            pad_id_usize < vocab_size,
            "pad_token_id={} 越界，vocab_size={}",
            pad_id,
            vocab_size
        );

        // 有些 Hugging Face 配置不显式存 num_labels。
        // 即使这里没有该字段，后续 linear(..., 1, ...) 也会校验权重形状。
        if let Some(n) = raw.get("num_labels").and_then(Value::as_u64) {
            ensure!(
                n == 1,
                "此实现仅支持单 logit reranker；当前 num_labels={}",
                n
            );
        }

        let model_max_length = match model_type {
            "xlm-roberta" => {
                // 标准 XLM-R 的第一个非 pad 位置从 pad_id + 1 开始。
                max_positions
                    .checked_sub(pad_id_usize + 1)
                    .filter(|&n| n > 0)
                    .context("XLM-R 位置表大小与 pad_token_id 不兼容")?
            }
            "bert" => max_positions,
            _ => unreachable!(),
        };

        let max_length = APP_MAX_LENGTH.min(model_max_length);

        let mut tokenizer = Tokenizer::from_file(&tokenizer_path)
            .map_err(|e| anyhow!("加载 {} 失败：{}", tokenizer_path.display(), e))?;

        let pad_token = tokenizer
            .id_to_token(pad_id)
            .ok_or_else(|| anyhow!("tokenizer 中找不到 pad_token_id={}", pad_id))?;

        if let Some(existing) = tokenizer.get_padding() {
            ensure!(
                existing.pad_id == pad_id,
                "tokenizer 与模型的 pad ID 不一致：tokenizer={}，model={}",
                existing.pad_id,
                pad_id
            );
        }

        // 确认长度足以容纳句对分隔符，并传播 truncation 配置错误。
        let empty_pair = tokenizer
            .encode(("", ""), false)
            .map_err(|e| anyhow!("检查 tokenizer 句对编码失败：{}", e))?;
        // 下面实际的特殊 token 数检查不应受原 tokenizer 的固定 padding 影响。
        drop(empty_pair);
        tokenizer.with_padding(None);
        tokenizer
            .with_truncation(None)
            .map_err(|e| anyhow!("清除 tokenizer 原截断配置失败：{}", e))?;

        let pair_special_len = tokenizer
            .encode(("", ""), true)
            .map_err(|e| anyhow!("检查 tokenizer 句对特殊 token 失败：{}", e))?
            .get_ids()
            .len();

        ensure!(
            max_length > pair_special_len,
            "可用长度 {} 不足以容纳句对特殊 token 和正文",
            max_length
        );

        tokenizer
            .with_truncation(Some(TruncationParams {
                direction: TruncationDirection::Right,
                max_length,
                strategy: TruncationStrategy::LongestFirst,
                stride: 0,
            }))
            .map_err(|e| anyhow!("配置 tokenizer 截断失败：{}", e))?;

        tokenizer.with_padding(Some(PaddingParams {
            strategy: PaddingStrategy::BatchLongest,
            direction: PaddingDirection::Right,
            pad_to_multiple_of: None,
            pad_id,
            pad_type_id: 0,
            pad_token,
        }));

        // SAFETY：在模型使用期间，不要修改或截短底层权重文件。
        let vb =
            unsafe { VarBuilder::from_mmaped_safetensors(&[&weights_path], DType::F32, &device) }
                .with_context(|| format!("映射权重失败：{}", weights_path.display()))?;

        let model = match model_type {
            "xlm-roberta" => {
                let config: XlmConfig = serde_json::from_str(&config_text)
                    .context("解析 Candle XLM-RoBERTa 配置失败")?;

                let backbone = backbone_builder(&vb, "roberta")?;
                let encoder =
                    XLMRobertaModel::new(&config, backbone).context("加载 XLM-RoBERTa 骨干失败")?;

                let dense = linear(hidden_size, hidden_size, vb.pp("classifier").pp("dense"))
                    .context("加载 classifier.dense 失败；不是预期的 XLM-R 分类头")?;

                let out_proj = linear(hidden_size, 1, vb.pp("classifier").pp("out_proj"))
                    .context("加载 classifier.out_proj 失败；预期输出维度为 1")?;

                RerankModel::XlmRoberta {
                    encoder,
                    dense,
                    out_proj,
                }
            }

            "bert" => {
                let config: BertConfig =
                    serde_json::from_str(&config_text).context("解析 Candle BERT 配置失败")?;

                let backbone = backbone_builder(&vb, "bert")?;

                // Candle 的 BertModel::forward 返回序列隐藏状态。
                // 标准 BertForSequenceClassification 使用 pooler_output，
                // 所以要单独加载训练好的 pooler。
                let pooler = linear(hidden_size, hidden_size, backbone.pp("pooler").pp("dense"))
                    .context("缺少 BERT pooler.dense；不能按标准 BERT 分类头推理")?;

                let encoder = BertModel::load(backbone, &config).context("加载 BERT 骨干失败")?;

                let classifier = linear(hidden_size, 1, vb.pp("classifier"))
                    .context("加载 BERT classifier 失败；预期输出维度为 1")?;

                RerankModel::Bert {
                    encoder,
                    pooler,
                    classifier,
                }
            }

            _ => unreachable!(),
        };

        info!(
            "Reranker 加载成功：model_type={}, device={:?}, max_length={}, pad_id={}",
            model_type, device, max_length, pad_id
        );

        Ok(Self {
            model,
            tokenizer,
            device,
            vocab_size,
            type_vocab_size,
            max_length,
            pad_id,
        })
    }

    pub fn rerank(
        &self,
        query: &str,
        candidates: &[String],
        batch_size: usize,
    ) -> Result<Vec<RerankResult>> {
        ensure!(batch_size > 0, "batch_size 必须大于 0");

        let mut results = Vec::with_capacity(candidates.len());

        for batch in candidates.chunks(batch_size) {
            let offset = results.len();
            let scores = self
                .score_batch(query, batch)
                .with_context(|| format!("候选下标从 {} 开始的批次推理失败", offset))?;

            ensure!(
                scores.len() == batch.len(),
                "输出分数数量错误：输入 {} 条，输出 {} 条",
                batch.len(),
                scores.len()
            );

            for (i, score) in scores.into_iter().enumerate() {
                ensure!(
                    score.is_finite(),
                    "候选下标 {} 得到了非有限分数：{}",
                    offset + i,
                    score
                );
                results.push(RerankResult {
                    index: offset + i,
                    score,
                });
            }
        }

        // 分数降序；同分时保留原始候选顺序。
        results.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.index.cmp(&b.index))
        });

        Ok(results)
    }

    fn score_batch(&self, query: &str, batch: &[String]) -> Result<Vec<f32>> {
        if batch.is_empty() {
            return Ok(Vec::new());
        }

        // 借用字符串，不必为每个候选复制 query 和正文。
        let pairs: Vec<(&str, &str)> = batch
            .iter()
            .map(|candidate| (query, candidate.as_str()))
            .collect();

        let encodings = self
            .tokenizer
            .encode_batch(pairs, true)
            .map_err(|e| anyhow!("句对分词失败：{}", e))?;

        ensure!(
            encodings.len() == batch.len(),
            "tokenizer 返回的行数与输入不一致"
        );

        let seq_len = encodings[0].get_ids().len();
        ensure!(
            seq_len > 0 && seq_len <= self.max_length,
            "分词后的序列长度 {} 不在 1..={} 内",
            seq_len,
            self.max_length
        );

        let shape = (batch.len(), seq_len);
        let capacity = batch
            .len()
            .checked_mul(seq_len)
            .context("批次张量大小溢出")?;

        let mut ids = Vec::<u32>::with_capacity(capacity);
        let mut masks = Vec::<u32>::with_capacity(capacity);
        let mut types = Vec::<u32>::with_capacity(capacity);

        for (row, enc) in encodings.iter().enumerate() {
            let row_ids = enc.get_ids();
            let row_masks = enc.get_attention_mask();
            let row_types = enc.get_type_ids();

            ensure!(
                row_ids.len() == seq_len
                    && row_masks.len() == seq_len
                    && row_types.len() == seq_len,
                "批内第 {} 行长度不一致；请检查 tokenizer padding 配置",
                row
            );

            // 两个分类头都读取第 0 个位置，因此必须是有效 token。
            ensure!(
                row_masks[0] == 1,
                "批内第 {} 行第 0 个位置不是有效 token",
                row
            );

            // 在进入 GPU 前校验 embedding 索引，避免 CUDA device-side assert。
            for pos in 0..seq_len {
                let id = row_ids[pos];
                let mask = row_masks[pos];
                let type_id = row_types[pos];

                ensure!(
                    (id as usize) < self.vocab_size,
                    "批内第 {} 行位置 {}：token_id={} 超出 vocab_size={}",
                    row,
                    pos,
                    id,
                    self.vocab_size
                );
                ensure!(
                    (type_id as usize) < self.type_vocab_size,
                    "批内第 {} 行位置 {}：type_id={} 超出 type_vocab_size={}；\
                     请确认 tokenizer 和模型来自同一 checkpoint",
                    row,
                    pos,
                    type_id,
                    self.type_vocab_size
                );
                ensure!(
                    mask <= 1 && (mask != 0 || id == self.pad_id),
                    "批内第 {} 行位置 {}：attention_mask={}，token_id={}，pad_id={}",
                    row,
                    pos,
                    mask,
                    id,
                    self.pad_id
                );
            }

            ids.extend_from_slice(row_ids);
            masks.extend_from_slice(row_masks);
            types.extend_from_slice(row_types);
        }

        let input_ids = Tensor::from_vec(ids, shape, &self.device)?;
        let attention_mask = Tensor::from_vec(masks, shape, &self.device)?;
        let token_type_ids = Tensor::from_vec(types, shape, &self.device)?;

        // 注意：Candle 的 BERT 和 XLM-R 前向参数顺序不同。
        let logits = match &self.model {
            RerankModel::XlmRoberta {
                encoder,
                dense,
                out_proj,
            } => {
                let hidden = encoder.forward(
                    &input_ids,
                    &attention_mask,
                    &token_type_ids,
                    None,
                    None,
                    None,
                )?;
                let cls = first_token(&hidden)?;
                let features = dense.forward(&cls)?.tanh()?;
                out_proj.forward(&features)?
            }

            RerankModel::Bert {
                encoder,
                pooler,
                classifier,
            } => {
                let hidden = encoder.forward(&input_ids, &token_type_ids, Some(&attention_mask))?;
                let cls = first_token(&hidden)?;
                let pooled = pooler.forward(&cls)?.tanh()?;
                classifier.forward(&pooled)?
            }
        };

        let logits = logits.squeeze(1)?;
        let scores = candle_nn::ops::sigmoid(&logits)?;
        Ok(scores.to_vec1::<f32>()?)
    }
}

fn first_token(hidden: &Tensor) -> Result<Tensor> {
    Ok(hidden.narrow(1, 0, 1)?.squeeze(1)?.contiguous()?)
}

fn config_usize(raw: &Value, key: &str) -> Result<usize> {
    let value = raw
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| anyhow!("config.json 缺少非负整数字段 {}", key))?;
    usize::try_from(value).with_context(|| format!("配置字段 {} 超出 usize 范围", key))
}

// 这里只识别同一种骨干的权重布局，不用前缀猜模型架构。
fn backbone_builder<'a>(vb: &VarBuilder<'a>, prefix: &str) -> Result<VarBuilder<'a>> {
    const EMBEDDING: &str = "embeddings.word_embeddings.weight";

    let prefixed = vb.pp(prefix);
    if prefixed.contains_tensor(EMBEDDING) {
        return Ok(prefixed);
    }

    if vb.contains_tensor(EMBEDDING) {
        return Ok(vb.clone());
    }

    bail!(
        "找不到骨干权重：既没有 {}.{}，也没有 {}",
        prefix,
        EMBEDDING,
        EMBEDDING
    );
}
