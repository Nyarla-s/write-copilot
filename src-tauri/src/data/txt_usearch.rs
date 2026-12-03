use anyhow::Result;
use std::path::Path;
use std::sync::Mutex;
use log::info;
use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

pub struct UsearchEngine {
    // 使用 Mutex 保护，因为 add 操作需要独占访问
    index: Mutex<Index>,
    dimensions: usize,
}

impl UsearchEngine {
    /// 1. 初始化或加载索引
    pub fn new(index_path: &Path, dimensions: usize) -> Result<Self> {
        let options = IndexOptions {
            dimensions,
            metric: MetricKind::Cos, // 🌟 核心：使用余弦相似度 (Cosine Similarity)
            quantization: ScalarKind::I8, // int8 量化减少内存占用
            connectivity: 0,         // 0 表示使用默认的 HNSW 图连接度
            expansion_add: 0,
            expansion_search: 0,
            multi: false,
        };

        let index = Index::new(&options)?;

        if index_path.exists() {
            // view (mmap) 加载索引 这不会把几个 GB 的索引读入内存，而是映射到虚拟内存，减少内存使用
            info!("🔄 发现现有向量索引，使用 mmap 加载中...");
            index.view(index_path.to_str().unwrap())?;
        } else {
            info!("✨ 创建新的向量索引...");
            index.reserve(100_000)?;
        }

        Ok(Self {
            index: Mutex::new(index),
            dimensions,
        })
    }

    /// 2. 批量添加向量数据
    pub fn add_batch(&self, chunk_ids: &[u64], vectors: &[Vec<f32>]) -> Result<()> {
        if chunk_ids.len() != vectors.len() {
            anyhow::bail!("IDs 和 Vectors 的数量不匹配！");
        }

        let mut index = self.index.lock().expect("Failed to lock Usearch Index");

        // 检查容量，如果不够则自动扩容
        let current_capacity = index.capacity();
        let current_size = index.size();
        let needed_capacity = current_size + chunk_ids.len();

        if needed_capacity > current_capacity {
            let new_capacity = (needed_capacity as f64 * 1.5) as usize; // 多预留 50% 空间
            index.reserve(new_capacity)?;
        }

        // 逐条添加 (usearch 底层会自动构建 HNSW 图)
        for (id, vec) in chunk_ids.iter().zip(vectors.iter()) {
            index.add(*id, vec.as_slice())?;
        }

        Ok(())
    }

    /// 3. 将索引保存到磁盘 (持久化)
    pub fn save(&self, index_path: &Path) -> Result<()> {
        let index = self.index.lock().expect("Failed to lock Usearch Index");
        index.save(index_path.to_str().unwrap())?;
        info!("💾 向量索引已保存至: {:?}", index_path);
        Ok(())
    }

    /// 4. 语义检索 (输入查询向量，返回 Top-K 的 chunk_id)
    pub fn search(&self, query_vector: &[f32], top_k: usize) -> Result<Vec<(u64, f32)>> {
        if query_vector.len() != self.dimensions {
            anyhow::bail!(
                "查询向量维度 ({}) 与索引维度 ({}) 不匹配！",
                query_vector.len(),
                self.dimensions
            );
        }

        let index = self.index.lock().expect("Failed to lock Usearch Index");

        // 如果索引为空，直接返回
        if index.size() == 0 {
            return Ok(vec![]);
        }

        // 执行 KNN 搜索
        let results = index.search(query_vector, top_k)?;

        // 提取结果：(chunk_id, distance)
        // 注意：usearch 返回的是 distance (距离)，对于 Cosine 距离，越小越相似。
        // 如果需要转换为 0~1 的相似度分数，可以计算 1.0 - distance
        let mut output = Vec::with_capacity(results.keys.len());
        for i in 0..results.keys.len() {
            output.push((results.keys[i], results.distances[i]));
        }

        Ok(output)
    }
}
