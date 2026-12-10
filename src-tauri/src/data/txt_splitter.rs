use anyhow::Result;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use log::debug;
use text_splitter::{ChunkConfig, TextSplitter};

use crate::data::structs::ChunkMetadata;

static ID_GENERATOR: AtomicU64 = AtomicU64::new(1);

/// 计算字符串的 hash (使用标准库的 DefaultHasher)
fn compute_hash(content: &str) -> String {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// 将单个 TXT 文件切片并生成带有完整元数据的 ChunkMetadata 列表
pub fn split_file_into_chunks(
    file_path: &Path,
    target_size: usize,
    overlap: usize,
) -> Result<Vec<ChunkMetadata>> {
    debug!("split_file_into_chunks start");
    // 1. 读取文件内容 (假设文件为 UTF-8 编码)
    let text = std::fs::read_to_string(file_path)?;

    // 2. 计算文件内容的 hash
    let file_hash = compute_hash(&text);

    // 3. 提取文件元信息
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown.txt")
        .to_string();

    let source_file_path = file_path.canonicalize()?.to_string_lossy().to_string();
    let config = ChunkConfig::new(target_size).with_overlap(overlap)?;
    let splitter = TextSplitter::new(config);

    let mut chunks_meta: Vec<ChunkMetadata> = Vec::new();

    for (index, chunk_index) in splitter.chunk_char_indices(&text).enumerate() {
        chunks_meta.push(ChunkMetadata {
            chunk_id: ID_GENERATOR.fetch_add(1, Ordering::SeqCst),
            source_file_path: source_file_path.clone(),
            file_name: file_name.clone(),
            file_hash: file_hash.clone(),
            chunk_index: index,
            start_char_offset: chunk_index.char_offset,
            end_char_offset: chunk_index.char_offset + chunk_index.chunk.chars().count(),
            content: chunk_index.chunk.to_string(), // 提取实际文本
            prev_chunk_id: None,
            next_chunk_id: None,
            embed: false, // 默认未向量化
        });
    }

    let len = chunks_meta.len();
    for i in 0..len {
        if i > 0 {
            chunks_meta[i].prev_chunk_id = Some(chunks_meta[i - 1].chunk_id.clone());
        }
        if i < len - 1 {
            chunks_meta[i].next_chunk_id = Some(chunks_meta[i + 1].chunk_id.clone());
        }
    }

    debug!("split_file_into_chunks end size {}", chunks_meta.len());

    Ok(chunks_meta)
}
