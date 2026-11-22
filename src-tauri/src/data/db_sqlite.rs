use anyhow::{Result, bail};
use rusqlite::{Connection, params};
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

    // ================= 增 (Create) =================

    /// 3. 批量写入 Chunks (必须使用事务，否则 70 万条数据会写几个小时)
    pub fn insert_chunks_batch(&self, chunks: &[ChunkMetadata], con: &Connection) -> Result<()> {
        // 开启事务 (unchecked_transaction 性能略高于 transaction，适合批量导入)
        let tx = con.unchecked_transaction()?;

        // 预编译 SQL 语句 (避免在循环中重复解析 SQL)
        {
            let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO chunks
            (chunk_id, source_file_path, file_name, chunk_index, start_char_offset, end_char_offset, content, prev_chunk_id, next_chunk_id)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
        )?;

            for chunk in chunks {
                stmt.execute(params![
                    chunk.chunk_id,
                    chunk.source_file_path,
                    chunk.file_name,
                    chunk.chunk_index as i64, // usize 转 i64 存入 SQLite
                    chunk.start_char_offset as i64,
                    chunk.end_char_offset as i64,
                    chunk.content,
                    chunk.prev_chunk_id,
                    chunk.next_chunk_id,
                ])?;
            }
        }

        // 提交事务，一次性刷盘
        tx.commit()?;
        Ok(())
    }

    // ================= 查 (Read) =================

    /// 4. 根据 ID 列表批量查询 (用于 Rerank 前提取原文)
    pub fn get_chunks_by_ids(
        &self,
        chunk_ids: &[String],
        con: &Connection,
    ) -> Result<Vec<ChunkMetadata>> {
        if chunk_ids.is_empty() {
            return Ok(Vec::new());
        }

        // 动态生成占位符: "?1, ?2, ?3..."
        let placeholders: Vec<String> = (1..=chunk_ids.len()).map(|i| format!("?{}", i)).collect();
        let sql = format!(
            "SELECT chunk_id, source_file_path, file_name, chunk_index, start_char_offset, end_char_offset, content, prev_chunk_id, next_chunk_id
             FROM chunks WHERE chunk_id IN ({})",
            placeholders.join(",")
        );

        let mut stmt = con.prepare(&sql)?;

        // 将 Vec<String> 转换为 rusqlite 需要的参数切片
        let params: Vec<&dyn rusqlite::types::ToSql> = chunk_ids
            .iter()
            .map(|id| id as &dyn rusqlite::types::ToSql)
            .collect();

        let chunks = stmt
            .query_map(params.as_slice(), |row| {
                Ok(ChunkMetadata {
                    chunk_id: row.get(0)?,
                    source_file_path: row.get(1)?,
                    file_name: row.get(2)?,
                    chunk_index: row.get::<_, i64>(3)? as usize, // i64 转回 usize
                    start_char_offset: row.get::<_, i64>(4)? as usize,
                    end_char_offset: row.get::<_, i64>(5)? as usize,
                    content: row.get(6)?,
                    prev_chunk_id: row.get(7)?,
                    next_chunk_id: row.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(chunks)
    }

    /// 5. 查询某个文件的所有 Chunks (用于前端展示文件目录或重新索引前检查)
    pub fn get_chunks_by_file_path(
        &self,
        file_path: &str,
        con: Connection,
    ) -> Result<Vec<ChunkMetadata>> {
        let mut stmt =con.prepare(
            "SELECT chunk_id, source_file_path, file_name, chunk_index, start_char_offset, end_char_offset, content, prev_chunk_id, next_chunk_id
             FROM chunks WHERE source_file_path = ?1 ORDER BY chunk_index ASC"
        )?;

        let chunks = stmt
            .query_map(params![file_path], |row| {
                Ok(ChunkMetadata {
                    chunk_id: row.get(0)?,
                    source_file_path: row.get(1)?,
                    file_name: row.get(2)?,
                    chunk_index: row.get::<_, i64>(3)? as usize,
                    start_char_offset: row.get::<_, i64>(4)? as usize,
                    end_char_offset: row.get::<_, i64>(5)? as usize,
                    content: row.get(6)?,
                    prev_chunk_id: row.get(7)?,
                    next_chunk_id: row.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(chunks)
    }
}
