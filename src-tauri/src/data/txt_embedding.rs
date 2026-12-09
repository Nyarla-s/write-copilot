use anyhow::Result;
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::xlm_roberta::{Config, XLMRobertaModel};
use log::{debug, info};
use std::path::Path;
use tokenizers::{
    PaddingDirection, PaddingStrategy, Tokenizer, TruncationDirection, TruncationParams,
    TruncationStrategy,
};

pub struct LocalCandleEngine {
    model: XLMRobertaModel,
    tokenizer: Tokenizer,
    device: Device,
    pub hidden_size: usize,
}

const MAX_BATCH_SIZE: usize = 32;

impl LocalCandleEngine {
    /// 🌟 核心：从本地目录加载模型 (绝不联网)
    pub fn new(model_dir: &Path) -> Result<Self> {
        // 1. 校验本地文件是否存在
        let config_path = model_dir.join("config.json");
        let tokenizer_path = model_dir.join("tokenizer.json");
        let weights_path = model_dir.join("model.safetensors");

        if !config_path.exists() || !tokenizer_path.exists() || !weights_path.exists() {
            anyhow::bail!(
                "模型文件缺失！请确保 {} 目录下包含 config.json, tokenizer.json 和 model.safetensors",
                model_dir.display()
            );
        }

        // 2. 加载配置 (Config)
        let config_str = std::fs::read_to_string(&config_path)?;
        // candle 的 Config 结构体兼容 HuggingFace 的 config.json 格式
        let config: Config = serde_json::from_str(&config_str)?;
        let hidden_size = config.hidden_size;

        // 3. 加载分词器 (Tokenizer)
        let mut tokenizer = Tokenizer::from_file(&tokenizer_path)
            .map_err(|e| anyhow::anyhow!("加载 Tokenizer 失败: {}", e))?;

        // 🌟 核心修复：配置 Padding 策略
        let padding_params = tokenizers::PaddingParams {
            strategy: PaddingStrategy::BatchLongest, // 自动对齐到当前 Batch 中最长的文本
            direction: PaddingDirection::Right,      // 在右侧补 0
            pad_to_multiple_of: None,
            pad_id: 1, // 假设 pad_token_id 是 0 (bge 模型通常如此)
            pad_type_id: 0,
            pad_token: "[PAD]".to_string(),
        };
        tokenizer.with_padding(Some(padding_params));

        let truncation_params = TruncationParams {
            direction: TruncationDirection::Right,
            max_length: 512, // bge-m3 的最大支持长度
            strategy: TruncationStrategy::LongestFirst,
            stride: 0,
        };
        let _ = tokenizer.with_truncation(Some(truncation_params));

        // 4. 初始化设备 (桌面端默认使用 CPU，如果有 NVIDIA GPU 可改为 Device::new_cuda(0)?)
        let device = Device::cuda_if_available(0).unwrap_or(Device::Cpu);
        // 5. 核心魔法：使用内存映射 (mmap) 加载 safetensors 权重
        // 这不会把几个 GB 的模型一次性读入内存，而是映射到虚拟内存，用到哪块加载哪块，极其省内存！
        let vb =
            unsafe { VarBuilder::from_mmaped_safetensors(&[&weights_path], DType::F32, &device)? };

        // 6. 实例化模型
        let model = XLMRobertaModel::new(&config, vb)?;

        info!("本地 Candle 模型加载成功！(Hidden Size: {})", hidden_size);

        Ok(Self {
            model,
            tokenizer,
            device,
            hidden_size,
        })
    }

    /// 执行 Embedding 推理（自动分片，包含 Mean Pooling 和 L2 归一化）
    pub fn encode_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        debug!("Embedding encode_batch start, 总文本数: {}", texts.len());

        if texts.is_empty() {
            return Ok(vec![]);
        }

        // 预先分配足够的容量，避免后续反复扩容
        let mut all_embeddings = Vec::with_capacity(texts.len());

        // 计算总批次数（向上取整），仅用于日志展示
        let total_batches = (texts.len() + MAX_BATCH_SIZE - 1) / MAX_BATCH_SIZE;

        // 🌟 核心：按 MAX_BATCH_SIZE 分片处理
        for (batch_idx, batch_texts) in texts.chunks(MAX_BATCH_SIZE).enumerate() {
            debug!(
                "🧩 处理子批次 {}/{} ({} 个文本)...",
                batch_idx + 1,
                total_batches,
                batch_texts.len()
            );

            // 处理单个小批次，并将结果合并到总结果中
            let batch_embeddings = self.encode_single_batch(batch_texts)?;
            all_embeddings.extend(batch_embeddings);
        }

        debug!(
            "Embedding encode_batch end, 最终向量数量: {}",
            all_embeddings.len()
        );
        Ok(all_embeddings)
    }

    /// 私有方法：处理单个小批次（不超过 MAX_BATCH_SIZE 个文本）
    fn encode_single_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        // 1. Tokenize
        let encodings = self
            .tokenizer
            .encode_batch(texts.to_vec(), true)
            .map_err(|e| anyhow::anyhow!("Tokenize 失败: {}", e))?;

        let batch_size = texts.len();
        let max_len = encodings[0].get_ids().len();
        debug!("  Tokenize end, max_len = {}", max_len);

        // 2. 构建张量数据
        let mut input_ids_vec = Vec::with_capacity(batch_size * max_len);
        let mut attention_mask_vec = Vec::with_capacity(batch_size * max_len);
        let mut token_type_ids_vec = Vec::with_capacity(batch_size * max_len);

        for encoding in &encodings {
            input_ids_vec.extend(encoding.get_ids().iter().map(|&x| x as i64));
            attention_mask_vec.extend(encoding.get_attention_mask().iter().map(|&x| x as i64));
            // bge 模型通常不需要区分 segment，全填 0 即可
            token_type_ids_vec.extend(vec![0i64; max_len]);
        }
        debug!("  encoding end");

        // 3. 转换为 Candle Tensor
        let input_ids = Tensor::from_vec(input_ids_vec, (batch_size, max_len), &self.device)?;
        let attention_mask =
            Tensor::from_vec(attention_mask_vec, (batch_size, max_len), &self.device)?;
        let token_type_ids =
            Tensor::from_vec(token_type_ids_vec, (batch_size, max_len), &self.device)?;
        debug!(" Candle Tensor end");

        // 4. 模型前向传播 (Forward Pass)
        let t = std::time::Instant::now();
        debug!("forward 开始 (batch_size = {})...", batch_size);

        let embeddings = self.model.forward(
            &input_ids,
            &attention_mask,
            &token_type_ids,
            None,
            None,
            None,
        )?;
        // embeddings 形状: [batch_size, seq_len, hidden_size]
        debug!("forward 结束，耗时 {:?}", t.elapsed());

        // 5. 🌟 后处理：Mean Pooling (平均池化)
        // 将 attention_mask 扩展维度以便与 embeddings 相乘: [batch, seq, 1]
        let mask = attention_mask.unsqueeze(2)?.to_dtype(DType::F32)?;
        let masked_embeddings = embeddings.broadcast_mul(&mask)?;

        // 沿序列长度 (dim=1) 求和
        let sum_embeddings = masked_embeddings.sum(1)?;
        let sum_mask = mask.sum(1)?;

        // 求平均 (防止除以 0)
        let sum_mask = sum_mask.clamp(1e-9, f32::INFINITY)?;
        let mean_embeddings = sum_embeddings.broadcast_div(&sum_mask)?;
        debug!("  Mean Pooling end");

        // 6. 🌟 后处理：L2 归一化
        let norm = mean_embeddings.sqr()?.sum(1)?.sqrt()?.unsqueeze(1)?;
        let normalized_embeddings = mean_embeddings.broadcast_div(&norm)?;

        // 7. 提取为 Rust Vec<Vec<f32>>
        let final_vecs: Vec<Vec<f32>> = normalized_embeddings.to_vec2()?;
        debug!("  当前批次向量数量: {}", final_vecs.len());

        Ok(final_vecs)
    }
}
