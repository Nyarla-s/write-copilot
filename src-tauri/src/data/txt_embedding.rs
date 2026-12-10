use anyhow::{anyhow, ensure, Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::xlm_roberta::{Config, XLMRobertaModel};
use log::{debug, info};
use std::collections::BTreeMap;
use std::path::Path;
use tokenizers::{
    Encoding, Tokenizer, TruncationDirection, TruncationParams, TruncationStrategy,
};

// 同一次 forward 最多处理多少条等长序列。
const MAX_BATCH_SIZE: usize = 8;

// 限制每个子批的 token 总量；不是显存保证。
// 长文本即使 batch_size = 1，也可能因 attention 开销而显存不足。
const MAX_BATCH_TOKENS: usize = 8192;

// 应用层上限；实际使用值还受模型位置表限制。
const APP_MAX_SEQ_LEN: usize = 8192;

pub struct LocalCandleEngine {
    model: XLMRobertaModel,
    tokenizer: Tokenizer,
    device: Device,
    vocab_size: usize,
    max_seq_len: usize,
    pub hidden_size: usize,
}

impl LocalCandleEngine {
    pub fn new(model_dir: &Path) -> Result<Self> {
        let device = Device::cuda_if_available(0).unwrap_or(Device::Cpu);
        Self::new_on_device(model_dir, device)
    }

    // 排查问题时可以显式传 Device::Cpu，复用完全相同的加载和推理逻辑。
    pub fn new_on_device(model_dir: &Path, device: Device) -> Result<Self> {
        let config_path = model_dir.join("config.json");
        let tokenizer_path = model_dir.join("tokenizer.json");
        let weights_path = model_dir.join("model.safetensors");

        for path in [&config_path, &tokenizer_path, &weights_path] {
            ensure!(path.is_file(), "模型文件不存在：{}", path.display());
        }

        let config_str = std::fs::read_to_string(&config_path)
            .with_context(|| format!("读取 {} 失败", config_path.display()))?;
        let config: Config = serde_json::from_str(&config_str)
            .with_context(|| format!("解析 {} 失败", config_path.display()))?;

        let vocab_size = config.vocab_size;
        let hidden_size = config.hidden_size;
        let pad_id = usize::try_from(config.pad_token_id)
            .context("模型 pad_token_id 无法转换为 usize")?;

        ensure!(
            pad_id < vocab_size,
            "模型配置异常：pad_token_id={}，vocab_size={}",
            pad_id,
            vocab_size
        );
        ensure!(
            config.type_vocab_size > 0,
            "模型配置异常：type_vocab_size=0，无法使用 token_type_id=0"
        );

        // XLM-R 的首个非 pad token 的位置索引为 pad_id + 1。
        // 例如：位置表 514 行，pad_id=1，最多可输入 512 个 token，
        // 包括 tokenizer 自动添加的特殊 token。
        let max_seq_len = config
            .max_position_embeddings
            .checked_sub(pad_id + 1)
            .filter(|&n| n > 0)
            .ok_or_else(|| {
                anyhow!(
                    "位置表配置异常：max_position_embeddings={}，pad_token_id={}",
                    config.max_position_embeddings,
                    pad_id
                )
            })?
            .min(APP_MAX_SEQ_LEN);

        let mut tokenizer = Tokenizer::from_file(&tokenizer_path)
            .map_err(|e| anyhow!("加载 {} 失败：{}", tokenizer_path.display(), e))?;

        // 关键：关闭 tokenizer.json 可能自带的 padding。
        // 后续按实际 token 长度组批，不需要任何人为补齐。
        tokenizer.with_padding(None);

        tokenizer
            .with_truncation(Some(TruncationParams {
                direction: TruncationDirection::Right,
                max_length: max_seq_len,
                strategy: TruncationStrategy::LongestFirst,
                stride: 0,
            }))
            .map_err(|e| anyhow!("配置 tokenizer 截断失败：{}", e))?;

        // SAFETY：模型使用期间，底层 safetensors 文件不能被修改或截短。
        let vb = unsafe {
            VarBuilder::from_mmaped_safetensors(
                &[&weights_path],
                DType::F32,
                &device,
            )?
        };

        // 沿用原代码的权重命名布局。
        let model = XLMRobertaModel::new(&config, vb)
            .context("加载 XLM-RoBERTa 权重失败，请确认配置和权重来自同一模型")?;

        info!(
            "XLM-RoBERTa 加载成功：device={:?}, hidden_size={}, \
             vocab_size={}, max_seq_len={}",
            device, hidden_size, vocab_size, max_seq_len
        );

        Ok(Self {
            model,
            tokenizer,
            device,
            vocab_size,
            max_seq_len,
            hidden_size,
        })
    }

    /// 输入可不等长；返回顺序与 texts 一致。
    pub fn encode_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }

        let encodings = self
            .tokenizer
            .encode_batch(texts.to_vec(), true)
            .map_err(|e| anyhow!("分词失败：{}", e))?;

        ensure!(
            encodings.len() == texts.len(),
            "分词结果数量异常：输入 {} 条，得到 {} 条",
            texts.len(),
            encodings.len()
        );

        // key = 加入特殊 token、完成截断后的长度，不是字符数。
        // value = 原始输入下标。
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();

        for (original_idx, encoding) in encodings.iter().enumerate() {
            self.validate_encoding(original_idx, encoding)?;
            groups
                .entry(encoding.get_ids().len())
                .or_default()
                .push(original_idx);
        }

        debug!(
            "开始推理：输入 {} 条，按实际 token 长度分成 {} 组",
            texts.len(),
            groups.len()
        );

        let mut result: Vec<Option<Vec<f32>>> = vec![None; texts.len()];

        for (seq_len, indices) in groups {
            // validate_encoding 已确保 seq_len > 0。
            let batch_size = (MAX_BATCH_TOKENS / seq_len)
                .max(1)
                .min(MAX_BATCH_SIZE);

            for chunk_indices in indices.chunks(batch_size) {
                let vectors = self
                    .encode_equal_len_batch(&encodings, chunk_indices, seq_len)
                    .with_context(|| {
                        format!(
                            "等长子批推理失败：seq_len={}，原始 chunk 下标={:?}",
                            seq_len, chunk_indices
                        )
                    })?;

                ensure!(
                    vectors.len() == chunk_indices.len(),
                    "输出行数异常：预期 {}，实际 {}",
                    chunk_indices.len(),
                    vectors.len()
                );

                for (&idx, vector) in chunk_indices.iter().zip(vectors) {
                    result[idx] = Some(vector);
                }
            }
        }

        result
            .into_iter()
            .enumerate()
            .map(|(idx, vector)| {
                vector.ok_or_else(|| anyhow!("缺少原始 chunk[{}] 的输出", idx))
            })
            .collect()
    }

    fn validate_encoding(&self, idx: usize, encoding: &Encoding) -> Result<()> {
        let ids = encoding.get_ids();
        let mask = encoding.get_attention_mask();

        ensure!(!ids.is_empty(), "chunk[{}] 分词后长度为 0", idx);
        ensure!(
            ids.len() <= self.max_seq_len,
            "chunk[{}] 有 {} 个 token，超过允许上限 {}",
            idx,
            ids.len(),
            self.max_seq_len
        );
        ensure!(
            mask.len() == ids.len(),
            "chunk[{}] 的 attention_mask 长度 {} 与 input_ids 长度 {} 不一致",
            idx,
            mask.len(),
            ids.len()
        );

        for (pos, &id) in ids.iter().enumerate() {
            ensure!(
                (id as usize) < self.vocab_size,
                "chunk[{}] 第 {} 个 token 的 id={} 越界，vocab_size={}；\
                 请检查 tokenizer.json 和模型权重是否匹配",
                idx,
                pos,
                id,
                self.vocab_size
            );
        }

        // 下面的 mean pooling 利用“没有 padding”这一条件。
        // 如果自定义 tokenizer 仍产生了被屏蔽的位置，明确报错，而不静默算错。
        ensure!(
            mask.iter().all(|&m| m == 1),
            "chunk[{}] 在关闭 padding 后仍产生非全 1 的 attention_mask",
            idx
        );

        Ok(())
    }

    fn encode_equal_len_batch(
        &self,
        encodings: &[Encoding],
        indices: &[usize],
        seq_len: usize,
    ) -> Result<Vec<Vec<f32>>> {
        let batch_size = indices.len();
        ensure!(batch_size > 0 && seq_len > 0, "不能推理空子批");

        let shape = (batch_size, seq_len);
        let mut ids = Vec::<u32>::with_capacity(batch_size * seq_len);

        for &idx in indices {
            let row = encodings[idx].get_ids();
            ensure!(
                row.len() == seq_len,
                "等长分组异常：chunk[{}] 长度为 {}，预期 {}",
                idx,
                row.len(),
                seq_len
            );
            ids.extend_from_slice(row);
        }

        let input_ids = Tensor::from_vec(ids, shape, &self.device)?;
        let attention_mask = Tensor::ones(shape, DType::U32, &self.device)?;
        let token_type_ids = Tensor::zeros(shape, DType::U32, &self.device)?;

        // 使用具名变量，避免把全 1 的 attention_mask 当作 segment ID。
        // 此处按 forward(input_ids, attention_mask, token_type_ids, ...) 调用。
        let hidden = self.model.forward(
            &input_ids,
            &attention_mask,
            &token_type_ids,
            None,
            None,
            None,
        )?;

        let (out_batch, out_seq, out_hidden) = hidden.dims3()?;
        ensure!(
            (out_batch, out_seq, out_hidden) == (batch_size, seq_len, self.hidden_size),
            "模型输出形状异常：实际 {:?}，预期 {:?}",
            (out_batch, out_seq, out_hidden),
            (batch_size, seq_len, self.hidden_size)
        );

        // 每一个位置都有效，因此 mean(1) 与原来的 masked mean 等价。
        let pooled = hidden.to_dtype(DType::F32)?.mean(1)?;
        let norm = pooled
            .sqr()?
            .sum(1)?
            .sqrt()?
            .clamp(1e-12_f32, f32::INFINITY)?
            .unsqueeze(1)?;

        let normalized = pooled.broadcast_div(&norm)?;
        Ok(normalized.to_vec2::<f32>()?)
    }
}
