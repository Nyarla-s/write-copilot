use anyhow::Result;
use candle_core::{DType, Device, Module, Tensor};
use candle_nn::{Linear, VarBuilder, linear};
use candle_transformers::models::bert::{BertModel, Config};
use log::info;
use std::path::Path;
use tokenizers::{Tokenizer, TruncationDirection};

pub struct RerankEngine {
    model: BertModel,
    classifier: Linear, // 🌟 分类头：将 hidden_size 映射为 1 维的 logit
    tokenizer: Tokenizer,
    device: Device,
}

// 返回结构：(原始候选列表的索引, 相关度得分 0.0~1.0)
pub struct RerankResult {
    pub index: usize,
    pub score: f32,
}

impl RerankEngine {
    /// 初始化引擎
    pub fn new(model_dir: &Path) -> Result<Self> {
        let config_path = model_dir.join("config.json");
        let tokenizer_path = model_dir.join("tokenizer.json");
        let weights_path = model_dir.join("model.safetensors");

        let config_str = std::fs::read_to_string(&config_path)?;
        let config: Config = serde_json::from_str(&config_str)?;

        let mut tokenizer = Tokenizer::from_file(&tokenizer_path)
            .map_err(|e| anyhow::anyhow!("加载 Reranker Tokenizer 失败: {}", e))?;

        // 🌟 强制截断，防止超长文本导致 Panic (Rerank 阶段通常截断到 512 或 1024 以保证速度)
        let _ = tokenizer.with_truncation(Some(tokenizers::TruncationParams {
            direction: TruncationDirection::Right,
            max_length: 512,
            strategy: tokenizers::TruncationStrategy::LongestFirst,
            stride: 0,
        }));

        let device = Device::cuda_if_available(0).unwrap_or(Device::Cpu);
        let vb =
            unsafe { VarBuilder::from_mmaped_safetensors(&[&weights_path], DType::F32, &device)? };

        // 🌟 兼容权重前缀：bge-reranker 可能是 "bert." 或 "roberta." 前缀，或者没有前缀
        // 我们尝试获取 "bert" 命名空间，如果失败则使用根命名空间
        let model_vb = if vb.contains_tensor("bert.embeddings.word_embeddings.weight") {
            vb.pp("bert")
        } else if vb.contains_tensor("roberta.embeddings.word_embeddings.weight") {
            vb.pp("roberta")
        } else {
            vb.clone()
        };

        let model = BertModel::load(model_vb, &config)?;

        // 🌟 加载分类头 (Classifier)
        // bge-reranker-v2-m3 的结构可能是:
        // - classifier.dense (1024x1024 中间层) + classifier.out_proj (1x1024 输出层)
        // - 或者直接 classifier.weight (1x1024)
        let classifier_vb = if vb.contains_tensor("classifier.weight") {
            // 标准 BERT 格式
            vb.pp("classifier")
        } else if vb.contains_tensor("classifier.out_proj.weight") {
            // bge-reranker-v2-m3: 使用 out_proj 作为最终输出层
            vb.pp("classifier").pp("out_proj")
        } else if vb.contains_tensor("classifier.output.weight") {
            // 某些变体使用 output
            vb.pp("classifier").pp("output")
        } else {
            // fallback: 尝试根命名空间
            vb.clone()
        };

        // 创建一个从 hidden_size (如 1024) 到 1 的线性层
        let classifier = linear(config.hidden_size, 1, classifier_vb)?;

        info!("✅ Rerank 模型加载成功！");
        Ok(Self {
            model,
            classifier,
            tokenizer,
            device,
        })
    }

    /// 🌟 核心：对候选 Chunks 进行交叉注意力重排打分
    pub fn rerank(
        &self,
        query: &str,
        candidates: &[String],
        batch_size: usize,
    ) -> Result<Vec<RerankResult>> {
        if candidates.is_empty() {
            return Ok(vec![]);
        }

        let mut all_scores: Vec<f32> = Vec::with_capacity(candidates.len());

        // 1. 分批处理 (Batching)
        for batch in candidates.chunks(batch_size) {
            // 🌟 构建 (Query, Candidate) 的 Pair 列表
            // tokenizers 库原生支持 Pair 编码，会自动处理 [SEP] 和 token_type_ids (0和1)
            let pairs: Vec<(String, String)> = batch
                .iter()
                .map(|text| (query.to_string(), text.clone()))
                .collect();

            let encodings = self
                .tokenizer
                .encode_batch(pairs, true)
                .map_err(|e| anyhow::anyhow!("Tokenize 失败: {}", e))?;

            let current_batch_size = batch.len();

            // 🌟 找到所有编码中的最大长度（不同样本可能有不同长度）
            let max_len = encodings
                .iter()
                .map(|e| e.get_ids().len())
                .max()
                .unwrap_or(0);

            // 2. 构建张量（需要填充到相同长度）
            let mut input_ids_vec = Vec::with_capacity(current_batch_size * max_len);
            let mut attention_mask_vec = Vec::with_capacity(current_batch_size * max_len);
            let mut token_type_ids_vec = Vec::with_capacity(current_batch_size * max_len);

            for encoding in &encodings {
                let ids = encoding.get_ids();
                let attention_mask = encoding.get_attention_mask();
                let type_ids = encoding.get_type_ids();

                let seq_len = ids.len();
                let pad_len = max_len - seq_len;

                // 1. input_ids: 复制实际内容 + 填充 0 (PAD token)
                input_ids_vec.extend(ids.iter().map(|&x| x as i64));
                input_ids_vec.extend(std::iter::repeat(0i64).take(pad_len));

                // 2. attention_mask: 实际位置为 1，填充位置为 0
                attention_mask_vec.extend(attention_mask.iter().map(|&x| x as i64));
                attention_mask_vec.extend(std::iter::repeat(0i64).take(pad_len));

                // 3. token_type_ids: 复制实际内容 + 填充 0
                token_type_ids_vec.extend(type_ids.iter().map(|&x| x as i64));
                token_type_ids_vec.extend(std::iter::repeat(0i64).take(pad_len));
            }

            let input_ids =
                Tensor::from_vec(input_ids_vec, (current_batch_size, max_len), &self.device)?;
            let attention_mask = Tensor::from_vec(
                attention_mask_vec,
                (current_batch_size, max_len),
                &self.device,
            )?;
            let token_type_ids = Tensor::from_vec(
                token_type_ids_vec,
                (current_batch_size, max_len),
                &self.device,
            )?;

            // 3. 模型前向传播
            let embeddings =
                self.model
                    .forward(&input_ids, &token_type_ids, Some(&attention_mask))?;
            // embeddings 形状: [batch_size, seq_len, hidden_size]

            // 4. 🌟 提取 [CLS] Token 的向量 (序列的第 0 个位置)
            let cls_embeddings = embeddings.narrow(1, 0, 1)?.squeeze(1)?;
            // cls_embeddings 形状: [batch_size, hidden_size]

            // 🌟 确保张量是连续的，避免 matmul 失败
            let cls_embeddings = cls_embeddings.contiguous()?;

            // 5. 通过分类头 (Linear) 得到 Logits
            let logits = self.classifier.forward(&cls_embeddings)?;
            // logits 形状: [batch_size, 1]

            // 6. 应用 Sigmoid 激活函数，转换为 0.0 ~ 1.0 的概率
            let probs = candle_nn::ops::sigmoid(&logits)?;

            // 7. 提取为 Rust Vec
            let batch_scores: Vec<f32> = probs.squeeze(1)?.to_vec1()?;
            all_scores.extend(batch_scores);
        }

        // 8. 将得分与原始索引绑定，并按得分降序排序
        let mut results: Vec<RerankResult> = all_scores
            .into_iter()
            .enumerate()
            .map(|(index, score)| RerankResult { index, score })
            .collect();

        results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());

        Ok(results)
    }
}
