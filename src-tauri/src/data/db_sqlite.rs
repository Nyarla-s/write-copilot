use anyhow::{Result, bail};
use rusqlite::Connection;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkMetadata {
    pub chunk_id: String,         // 唯一标识 (UUID)
    pub source_file_path: String, // 原始 TXT 文件的绝对路径
    pub file_name: String,        // 文件名 (如 "公司规章制度.txt")
    pub chunk_index: usize,       // 该 Chunk 在文件中的序号 (0, 1, 2...)
    pub start_char_offset: usize, // 在原文本中的起始字符偏移量
    pub end_char_offset: usize,   // 结束字符偏移量
    pub content: String,
    // 上下文指针 (用于"上下文窗口"扩展)
    pub prev_chunk_id: Option<String>,
    pub next_chunk_id: Option<String>,
}




// 定义数据库管理器，包含独立的读写连接
pub struct Database {
    // 专职写入的连接（被独立的 Mutex 保护）
    writer: Mutex<Connection>,
    // 专职读取的连接（被独立的 Mutex 保护）
    reader: Mutex<Connection>,
}

impl Database {
    pub fn new(db_path: &Path) -> Result<Self> {
        let writer = Connection::open(db_path)?;
        // 开启 WAL 模式 (这是读写分离能生效的物理基础)
        writer.execute_batch("PRAGMA journal_mode=WAL;")?;
        // 对于本地桌面应用，NORMAL 同步级别足够安全且速度极快
        writer.execute_batch("PRAGMA synchronous=NORMAL;")?;

        let reader = Connection::open(db_path)?;
        // 开启 WAL 模式 (这是读写分离能生效的物理基础)
        reader.execute_batch("PRAGMA journal_mode=WAL;")?;
        // 对于本地桌面应用，NORMAL 同步级别足够安全且速度极快
        reader.execute_batch("PRAGMA synchronous=NORMAL;")?;
        // 为 Reader 开启只读优化 (可选，告诉 SQLite 这个连接不会写入)
        reader.execute_batch("PRAGMA query_only=ON;")?;

        Ok(Self {
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
        })
    }

}
