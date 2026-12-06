use anyhow::Result;
use log::{debug, info};
use std::fs;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

pub struct UsearchEngine {
    // 使用 Mutex 保护，因为 add 操作需要独占访问
    index: Mutex<Index>,
    dimensions: usize,
    path: PathBuf,
}

impl UsearchEngine {

    fn options(&self) -> IndexOptions {
        IndexOptions {
            dimensions: self.dimensions,
            metric: MetricKind::Cos,
            quantization: ScalarKind::I8,
            connectivity: 0,
            expansion_add: 0,
            expansion_search: 0,
            multi: false,
        }
    }

    /// 1. 初始化或加载索引
    pub fn new_for_search(index_path: &Path, dimensions: usize) -> Result<Self> {
        debug!("new_for_search path {}", index_path.display());
        let options = IndexOptions {
            dimensions,
            metric: MetricKind::Cos,
            quantization: ScalarKind::I8,
            connectivity: 0,
            expansion_add: 0,
            expansion_search: 0,
            multi: false,
        };
        debug!("Creating index directory: {:?}", index_path);
        let index = Index::new(&options)?;

        if index_path.exists() {
            info!("搜索模式：使用 mmap 只读加载索引...");
            index.view(index_path.to_str().unwrap())?;
        } else {
            info!("索引不存在，创建空索引...");
            index.reserve(100_000)?;
        }

        Ok(Self {
            index: Mutex::new(index),
            dimensions,
            path: PathBuf::from(index_path),
        })
    }

    /// 用于“构建/导入阶段”的初始化 (完整加载到内存，支持写入)
    pub fn new_for_ingestion(index_path: &Path, dimensions: usize) -> Result<Self> {
        debug!("new_for_ingestion path {}", index_path.display());
        let options = IndexOptions {
            dimensions,
            metric: MetricKind::Cos,
            quantization: ScalarKind::I8,
            connectivity: 0,
            expansion_add: 0,
            expansion_search: 0,
            multi: false,
        };
        let index = Index::new(&options)?;

        if index_path.exists() {
            info!("🛠️ 导入模式：将索引完整加载到内存以支持追加写入...");
            // 🌟 核心修改：使用 load 而不是 view！
            index.load(index_path.to_str().unwrap())?;
        } else {
            info!("✨ 创建新索引，预留 150 万条容量...");
            // 对于 2GiB 数据，直接预留足够容量，避免中途扩容
            index.reserve(1_500_000)?;
        }

        Ok(Self {
            index: Mutex::new(index),
            dimensions,
            path: PathBuf::from(index_path),
        })
    }

    /// 2. 批量添加向量数据
    pub fn add_batch(&self, chunk_ids: &[u64], vectors: &[Vec<f32>]) -> Result<()> {
        debug!("Usearch add_batch start ");
        if chunk_ids.len() != vectors.len() {
            anyhow::bail!("IDs 和 Vectors 的数量不匹配！");
        }

        let index = self.index.lock().expect("Failed to lock Usearch Index");

        // 检查容量，如果不够则自动扩容
        let current_capacity = index.capacity();
        let current_size = index.size();
        let needed_capacity = current_size + chunk_ids.len();

        if needed_capacity > current_capacity {
            let new_capacity = needed_capacity + 100_000;
            index.reserve(new_capacity)?;
        }

        // 逐条添加 (usearch 底层会自动构建 HNSW 图)
        let mut added_count = 0;
        let mut skipped_count = 0;
        for (id, vec) in chunk_ids.iter().zip(vectors.iter()) {
            // 检查 key 是否已存在，如果存在则先删除
            if index.contains(*id) {
                index.remove(*id)?;
                skipped_count += 1;
            }
            index.add(*id, vec.as_slice())?;
            added_count += 1;
        }
        
        if skipped_count > 0 {
            info!("Usearch add_batch: 添加了 {} 个向量，跳过了 {} 个重复 key", added_count, skipped_count);
        }
        
        debug!("Usearch add_batch end ");
        Ok(())
    }


    pub fn save(&self) -> Result<()> {
        debug!("usearch  save start");

        let temp_path = self.path.with_extension("usearch.tmp");

        // 1. 如果临时文件已存在，先删掉
        if temp_path.exists() {
            fs::remove_file(&temp_path)?;
        }

        {
            let mut guard = self.index.lock().expect("Failed to lock Usearch Index");
            let inde = guard.deref();
            inde.save(temp_path.to_str().unwrap())?;
        }

        // 3. 🌟 销毁旧 Index（用 replace 换出，旧值被 drop 释放 mmap 锁）
        {
            let mut guard = self.index.lock().expect("Failed to lock Usearch Index");

            // 创建一个占位的空 Index（此时不能用 view，因为原文件还在）
            let placeholder = Index::new(&self.options())?;

            // 替换：旧 Index 被 move 出来，并在这里立即 drop
            let old_index = std::mem::replace(&mut *guard, placeholder);
            drop(old_index); // 释放 mmap 文件锁！

            info!("🔓 旧索引已销毁，文件锁已释放");
        } // guard 在这里释放

        // 4. 替换旧文件（使用 copy + remove 策略，避免文件锁问题）
        // 先尝试直接覆盖（Windows 上 rename 不能覆盖已存在的文件）
        if self.path.exists() {
            // 尝试复制临时文件到目标位置
            let mut retry_count = 0;
            let max_retries = 20;
            let retry_delay = std::time::Duration::from_millis(1000);
            
            loop {
                match fs::copy(&temp_path, &self.path) {
                    Ok(_) => {
                        info!("✅ 索引文件已更新");
                        // 删除临时文件
                        if let Err(e) = fs::remove_file(&temp_path) {
                            debug!("删除临时文件失败: {}", e);
                        }
                        break;
                    }
                    Err(e) if retry_count < max_retries => {
                        retry_count += 1;
                        
                        debug!("复制索引文件失败，重试 {}/{}: {}", retry_count, max_retries, e);
                        std::thread::sleep(retry_delay);
                    }
                    Err(e) => {
                        return Err(anyhow::anyhow!("复制索引文件失败（重试 {} 次后）: {}", max_retries, e));
                    }
                }
            }
        } else {
            // 如果目标文件不存在，直接重命名
            fs::rename(&temp_path, &self.path)
                .map_err(|e| anyhow::anyhow!("重命名临时文件失败: {}", e))?;
        }

        // 5. 🌟 重新加载新索引（使用 load 保持可写模式）
        {
            let mut guard = self.index.lock().expect("Failed to lock Usearch Index");
            let new_index = Index::new(&self.options())?;
            new_index.load(self.path.to_str().unwrap())?;
            *guard = new_index;
        }

        info!("✅ 索引已安全保存并重新加载: {:?}", self.path);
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

    /// 5. 重新加载索引 (用于 mmap 模式下感知磁盘上的新数据)
    pub fn reload(&self) -> Result<()> {
        // 如果文件不存在，跳过 reload
        if !self.path.exists() {
            debug!("索引文件不存在，跳过 reload: {:?}", self.path);
            return Ok(());
        }
        
        let mut guard = self.index.lock().expect("Failed to lock Usearch Index");
        
        // 先销毁旧索引，释放 mmap 文件锁
        let placeholder = Index::new(&self.options())?;
        let old_index = std::mem::replace(&mut *guard, placeholder);
        drop(old_index);
        
        // 创建新的索引并 view
        let new_index = Index::new(&self.options())?;
        new_index.view(self.path.to_str().unwrap())?;
        *guard = new_index;
        
        info!("向量索引已重新加载 {}", self.path.to_str().unwrap());
        Ok(())
    }

    /// 6. 销毁索引，释放 mmap 文件锁
    /// 用于在写入引擎保存前，手动释放读取引擎持有的文件锁
    pub fn destroy(&self) -> Result<()> {
        let mut guard = self.index.lock().expect("Failed to lock Usearch Index");
        
        // 创建一个空的占位索引替换当前索引
        let placeholder = Index::new(&self.options())?;
        let old_index = std::mem::replace(&mut *guard, placeholder);
        drop(old_index); // 立即释放 mmap 文件锁
        
        info!("🔓 索引已销毁，mmap 文件锁已释放: {:?}", self.path);
        Ok(())
    }
}
