use crate::data::db_sqlite::ChunkMetadata;
use std::path::Path;
use text_splitter::{ChunkConfig, TextSplitter};
use uuid::Uuid;

/// 将单个 TXT 文件切片并生成带有完整元数据的 ChunkMetadata 列表
pub fn split_file_into_chunks(
    file_path: &Path,
    target_size: usize, // 目标切片大小 (字符数)，推荐 500-800
    overlap: usize,     // 重叠字符数，推荐 50-100
) -> Result<Vec<ChunkMetadata>, Box<dyn std::error::Error>> {
    // 1. 读取文件内容 (假设文件为 UTF-8 编码)
    let text = std::fs::read_to_string(file_path)?;

    // 2. 提取文件元信息
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown.txt")
        .to_string();

    // 使用 canonicalize 获取跨平台的绝对路径，并转换为 String
    let source_file_path = file_path.canonicalize()?.to_string_lossy().to_string();

    // 3. 配置 TextSplitter
    // ChunkConfig::new 设置目标大小，with_overlap 设置重叠部分
    let config = ChunkConfig::new(target_size).with_overlap(overlap)?;
    let splitter = TextSplitter::new(config);

    // 4. 执行切片并构建基础元数据
    let mut chunks_meta: Vec<ChunkMetadata> = Vec::new();

    // splitter.chunks() 会智能地在句子/段落边界处切分，避免硬切词语
    for (index, chunk_index) in splitter.chunk_char_indices(&text).enumerate() {
        chunks_meta.push(ChunkMetadata {
            chunk_id: Uuid::new_v4().to_string(),
            source_file_path: source_file_path.clone(),
            file_name: file_name.clone(),
            chunk_index: index,
            start_char_offset: chunk_index.char_offset,
            end_char_offset: chunk_index.char_offset + chunk_index.chunk.chars().count(),
            content: chunk_index.chunk.to_string(), // 提取实际文本
            prev_chunk_id: None,
            next_chunk_id: None,
        });
    }

    // 5. 填充上下文指针 (Prev / Next)
    // 这一步对于后续实现“搜索结果带上下文展示”至关重要
    let len = chunks_meta.len();
    for i in 0..len {
        if i > 0 {
            chunks_meta[i].prev_chunk_id = Some(chunks_meta[i - 1].chunk_id.clone());
        }
        if i < len - 1 {
            chunks_meta[i].next_chunk_id = Some(chunks_meta[i + 1].chunk_id.clone());
        }
    }

    Ok(chunks_meta)
}
