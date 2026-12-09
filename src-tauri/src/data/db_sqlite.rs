use crate::data::structs::{BookIn, ChunkMetadata, PromptDBOut};
use anyhow::Result;
use log::debug;
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use time::OffsetDateTime;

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

        writer.execute_batch(
            "
            -- 1. 创建主表
            CREATE TABLE IF NOT EXISTS chunks (
                chunk_id INTEGER PRIMARY KEY,
                source_file_path TEXT NOT NULL,
                file_name TEXT NOT NULL,
                file_hash TEXT NOT NULL DEFAULT '',
                chunk_index INTEGER NOT NULL,
                start_char_offset INTEGER NOT NULL,
                end_char_offset INTEGER NOT NULL,
                content TEXT NOT NULL,
                prev_chunk_id INTEGER,
                next_chunk_id INTEGER,
                embed INTEGER NOT NULL DEFAULT 0
            );

            -- 2. 创建索引 (如果不存在)
            CREATE INDEX IF NOT EXISTS idx_chunks_source_file_path ON chunks(source_file_path);
            CREATE INDEX IF NOT EXISTS idx_chunks_embed ON chunks(embed);


            CREATE TABLE IF NOT EXISTS prompts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            content TEXT NOT NULL DEFAULT '',
            deleted_at INTEGER);

            CREATE TABLE IF NOT EXISTS client_cfg (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL);

            CREATE TABLE IF NOT EXISTS book (
                book_id       INTEGER PRIMARY KEY AUTOINCREMENT,
                book_name     TEXT    NOT NULL,
                author        TEXT    NOT NULL,
                created_at    TEXT    NOT NULL,
                last_modified TEXT    NOT NULL,
                deleted       INTEGER NOT NULL DEFAULT 0  -- 0 = false, 1 = true
            );


            CREATE TABLE IF NOT EXISTS book_chapter (
                id                INTEGER PRIMARY KEY AUTOINCREMENT,
                book_id           INTEGER NOT NULL,
                chapter           TEXT    NOT NULL,
                chapter_id        INTEGER NOT NULL,
                base64ed_content  TEXT    NOT NULL,
                created_at        TEXT    NOT NULL,
                last_modified     TEXT    NOT NULL,
                deleted           INTEGER NOT NULL DEFAULT 0  -- 0 = false, 1 = true
            );

            -- 常用索引（根据实际查询需求调整）
            CREATE INDEX IF NOT EXISTS idx_book_chapter_book_id  ON book_chapter (book_id);
            CREATE INDEX IF NOT EXISTS idx_book_chapter_chapter_id ON book_chapter (chapter_id);

            -- 如果业务上要求同一本书下的 chapter_id 必须唯一，可以加上联合唯一索引：
            CREATE UNIQUE INDEX IF NOT EXISTS uk_book_chapter_book_chapter ON book_chapter (book_id, chapter_id) WHERE deleted = 0;

            CREATE TABLE IF NOT EXISTS books (
            book_hash TEXT PRIMARY KEY,  -- 主键
            path TEXT NOT NULL);

            ",
        )?;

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
    pub fn insert_chunks_batch(&self, chunks: &[ChunkMetadata]) -> Result<()> {
        debug!("Inserting chunks batch start");

        let conn = self.writer.lock().expect("Failed to lock database writer");

        // 开启事务 (unchecked_transaction 性能略高于 transaction，适合批量导入)
        let tx = conn.unchecked_transaction()?;

        // 预编译 SQL 语句 (避免在循环中重复解析 SQL)
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO chunks
            (chunk_id, source_file_path, file_name, file_hash, chunk_index, start_char_offset, end_char_offset, content, prev_chunk_id, next_chunk_id, embed)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
            )?;

            for chunk in chunks {
                stmt.execute(params![
                    chunk.chunk_id as i64,
                    chunk.source_file_path,
                    chunk.file_name,
                    chunk.file_hash,
                    chunk.chunk_index as i64,
                    chunk.start_char_offset as i64,
                    chunk.end_char_offset as i64,
                    chunk.content,
                    chunk.prev_chunk_id.map(|v| v as i64),
                    chunk.next_chunk_id.map(|v| v as i64),
                    chunk.embed as i32,
                ])?;
            }
        }

        // 提交事务，一次性刷盘
        tx.commit()?;

        debug!("Inserting chunks batch end");

        Ok(())
    }

    // ================= 查 (Read) =================

    /// 4. 根据 ID 列表批量查询 (用于 Rerank 前提取原文)
    pub fn get_chunks_by_ids(&self, chunk_ids: &[String]) -> Result<Vec<ChunkMetadata>> {
        debug!("Getting chunks by ids");
        if chunk_ids.is_empty() {
            debug!("chunks from db is empty ");
            return Ok(Vec::new());
        }

        // 动态生成占位符: "?1, ?2, ?3..."
        let placeholders: Vec<String> = (1..=chunk_ids.len()).map(|i| format!("?{}", i)).collect();
        let sql = format!(
            "SELECT chunk_id, source_file_path, file_name, file_hash, chunk_index, start_char_offset, end_char_offset, content, prev_chunk_id, next_chunk_id, embed
             FROM chunks WHERE chunk_id IN ({})",
            placeholders.join(",")
        );
        debug!("before conn");
        let conn = self.reader.lock().expect("Failed to lock database writer");
        let mut stmt = conn.prepare(&sql)?;
        debug!(" after conn");
        // 将 Vec<String> 转换为 debug!("before conn");rusqlite 需要的参数切片
        let params: Vec<&dyn rusqlite::types::ToSql> = chunk_ids
            .iter()
            .map(|id| id as &dyn rusqlite::types::ToSql)
            .collect();

        let chunks = stmt
            .query_map(params.as_slice(), |row| {
                Ok(ChunkMetadata {
                    chunk_id: row.get::<_, i64>(0)? as u64,
                    source_file_path: row.get(1)?,
                    file_name: row.get(2)?,
                    file_hash: row.get(3)?,
                    chunk_index: row.get::<_, i64>(4)? as usize,
                    start_char_offset: row.get::<_, i64>(5)? as usize,
                    end_char_offset: row.get::<_, i64>(6)? as usize,
                    content: row.get(7)?,
                    prev_chunk_id: row.get::<_, Option<i64>>(8)?.map(|v| v as u64),
                    next_chunk_id: row.get::<_, Option<i64>>(9)?.map(|v| v as u64),
                    embed: row.get::<_, i32>(10)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        debug!("Getting chunks by ids len {}", chunks.len());
        Ok(chunks)
    }

    /// 5. 查询某个文件的所有 Chunks (用于前端展示文件目录或重新索引前检查)
    pub fn get_chunks_by_file_path(
        &self,
        file_path: &str,
        con: Connection,
    ) -> Result<Vec<ChunkMetadata>> {
        let mut stmt = con.prepare(
            "SELECT chunk_id, source_file_path, file_name, file_hash, chunk_index, start_char_offset, end_char_offset, content, prev_chunk_id, next_chunk_id, embed
             FROM chunks WHERE source_file_path = ?1 ORDER BY chunk_index ASC"
        )?;

        let chunks = stmt
            .query_map(params![file_path], |row| {
                Ok(ChunkMetadata {
                    chunk_id: row.get::<_, i64>(0)? as u64,
                    source_file_path: row.get(1)?,
                    file_name: row.get(2)?,
                    file_hash: row.get(3)?,
                    chunk_index: row.get::<_, i64>(4)? as usize,
                    start_char_offset: row.get::<_, i64>(5)? as usize,
                    end_char_offset: row.get::<_, i64>(6)? as usize,
                    content: row.get(7)?,
                    prev_chunk_id: row.get::<_, Option<i64>>(8)?.map(|v| v as u64),
                    next_chunk_id: row.get::<_, Option<i64>>(9)?.map(|v| v as u64),
                    embed: row.get::<_, i32>(10)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(chunks)
    }

    // ================= 改 (Update) =================

    /// 6. 批量更新 chunks 的 embed 状态
    pub fn update_embed_status(&self, chunk_ids: &[String], embed: bool) -> Result<()> {
        if chunk_ids.is_empty() {
            return Ok(());
        }

        debug!("Updating embed status for {} chunks", chunk_ids.len());

        let conn = self.writer.lock().expect("Failed to lock database writer");

        // 动态生成占位符
        let placeholders: Vec<String> = (2..=chunk_ids.len() + 1)
            .map(|i| format!("?{}", i))
            .collect();
        let sql = format!(
            "UPDATE chunks SET embed = ?1 WHERE chunk_id IN ({})",
            placeholders.join(",")
        );

        let mut stmt = conn.prepare(&sql)?;

        // 构建参数列表
        let mut params_vec: Vec<&dyn rusqlite::types::ToSql> =
            Vec::with_capacity(chunk_ids.len() + 1);
        let embed_value: i32 = if embed { 1 } else { 0 };
        params_vec.push(&embed_value);
        for id in chunk_ids {
            params_vec.push(id);
        }

        stmt.execute(params_vec.as_slice())?;

        debug!("Updated embed status for {} chunks", chunk_ids.len());
        Ok(())
    }

    // ================= 统计 (Count) =================

    /// 7. 获取未向量化的 chunk 数量
    pub fn get_unembedded_count(&self) -> Result<usize> {
        let conn = self.reader.lock().expect("Failed to lock database reader");
        let mut stmt = conn.prepare("SELECT COUNT(*) FROM chunks WHERE embed = 0")?;
        let count: i64 = stmt.query_row([], |row| row.get(0))?;
        Ok(count as usize)
    }

    /// 8. 分批获取未向量化的 chunks
    pub fn get_unembedded_chunks(&self, limit: usize) -> Result<Vec<ChunkMetadata>> {
        let conn = self.reader.lock().expect("Failed to lock database reader");
        let mut stmt = conn.prepare(
            "SELECT chunk_id, source_file_path, file_name, file_hash, chunk_index, start_char_offset, end_char_offset, content, prev_chunk_id, next_chunk_id, embed
             FROM chunks WHERE embed = 0 ORDER BY chunk_id ASC LIMIT ?1"
        )?;

        let chunks = stmt
            .query_map(params![limit as i64], |row| {
                Ok(ChunkMetadata {
                    chunk_id: row.get::<_, i64>(0)? as u64,
                    source_file_path: row.get(1)?,
                    file_name: row.get(2)?,
                    file_hash: row.get(3)?,
                    chunk_index: row.get::<_, i64>(4)? as usize,
                    start_char_offset: row.get::<_, i64>(5)? as usize,
                    end_char_offset: row.get::<_, i64>(6)? as usize,
                    content: row.get(7)?,
                    prev_chunk_id: row.get::<_, Option<i64>>(8)?.map(|v| v as u64),
                    next_chunk_id: row.get::<_, Option<i64>>(9)?.map(|v| v as u64),
                    embed: row.get::<_, i32>(10)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(chunks)
    }

    pub fn update_prompt_by_id(
        &self,
        id: i64,
        name: &str,
        summary: &str,
        content: &str,
        deleted_at: Option<OffsetDateTime>,
    ) -> std::result::Result<PromptDBOut, rusqlite::Error> {
        let deleted_at_ts = deleted_at.map(|dt| dt.unix_timestamp());

        let conn = self.writer.lock().expect("Failed to lock database reader");
        conn.execute(
            "UPDATE prompts SET name = ?1, summary = ?2, content = ?3, deleted_at = ?4 WHERE id = ?5",
            params![name, summary, content, deleted_at_ts, id],
        )?;
        conn.query_row(
            "SELECT id, name, summary, content FROM prompts WHERE id = ?1",
            params![id],
            |row| {
                Ok(PromptDBOut {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    summary: row.get(2)?,
                    content: row.get(3)?,
                })
            },
        )
    }

    pub fn insert_prompt(
        &self,
        name: &str,
        summary: &str,
        content: &str,
    ) -> std::result::Result<i64, rusqlite::Error> {
        let conn = self.writer.lock().expect("Failed to lock database reader");

        conn.execute(
            "INSERT INTO prompts (name, summary, content) VALUES (?1, ?2, ?3)",
            params![name, summary, content],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// 根据 id 查找 prompt
    pub fn get_prompt_by_id(
        &self,
        id: i64,
    ) -> std::result::Result<Option<PromptDBOut>, rusqlite::Error> {
        let conn = self.reader.lock().expect("Failed to lock database reader");
        let mut stmt =
            conn.prepare("SELECT id, name, summary, content FROM prompts WHERE id = ?1")?;
        let result = stmt.query_row(params![id], |row| {
            Ok(PromptDBOut {
                id: row.get(0)?,
                name: row.get(1)?,
                summary: row.get(2)?,
                content: row.get(3)?,
            })
        });
        match result {
            Ok(prompt) => Ok(Some(prompt)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn del_prompt_by_name_physic(
        &self,
        name: &str,
    ) -> std::result::Result<i64, rusqlite::Error> {
        let conn = self.writer.lock().expect("Failed to lock database reader");
        let affected = conn.execute("DELETE FROM prompts WHERE name = ?1", params![name])?;
        Ok(affected as i64)
    }

    /// 全量获取所有 prompt 记录
    pub fn get_all_prompts(&self) -> std::result::Result<Vec<PromptDBOut>, rusqlite::Error> {
        let conn = self.reader.lock().expect("Failed to lock database reader");
        let mut stmt = conn.prepare(
                "SELECT id, name, summary, content FROM prompts WHERE deleted_at IS NULL ORDER BY id ASC",
            )?;
        let prompts = stmt
            .query_map([], |row| {
                Ok(PromptDBOut {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    summary: row.get(2)?,
                    content: row.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(prompts)
    }

    /// 根据 name 查找 prompt
    pub fn get_prompt_by_name(
        &self,
        name: &str,
    ) -> std::result::Result<Option<PromptDBOut>, rusqlite::Error> {
        let conn = self.reader.lock().expect("Failed to lock database reader");
        let mut stmt =
            conn.prepare("SELECT id, name, summary, content FROM prompts WHERE name = ?1")?;
        let result = stmt.query_row(params![name], |row| {
            Ok(PromptDBOut {
                id: row.get(0)?,
                name: row.get(1)?,
                summary: row.get(2)?,
                content: row.get(3)?,
            })
        });
        match result {
            Ok(prompt) => Ok(Some(prompt)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    // ================= client_cfg 表操作 =================

    /// 插入或更新 client_cfg 配置项
    /// 如果 key 已存在则更新 value，否则插入新记录
    pub fn upsert_client_cfg(
        &self,
        key: &str,
        value: &str,
    ) -> std::result::Result<(), rusqlite::Error> {
        let conn = self.writer.lock().expect("Failed to lock database writer");
        conn.execute(
            "INSERT OR REPLACE INTO client_cfg (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    /// 插入 client_cfg 配置项（如果 key 已存在会报错）
    pub fn insert_client_cfg(
        &self,
        key: &str,
        value: &str,
    ) -> std::result::Result<(), rusqlite::Error> {
        let conn = self.writer.lock().expect("Failed to lock database writer");
        conn.execute(
            "INSERT INTO client_cfg (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    /// 更新 client_cfg 配置项（如果 key 不存在则不执行任何操作）
    pub fn update_client_cfg(
        &self,
        key: &str,
        value: &str,
    ) -> std::result::Result<usize, rusqlite::Error> {
        let conn = self.writer.lock().expect("Failed to lock database writer");
        let affected = conn.execute(
            "UPDATE client_cfg SET value = ?1 WHERE key = ?2",
            params![value, key],
        )?;
        Ok(affected)
    }

    /// 根据 key 查询 client_cfg 配置项
    pub fn get_client_cfg(
        &self,
        key: &str,
    ) -> std::result::Result<Option<String>, rusqlite::Error> {
        let conn = self.reader.lock().expect("Failed to lock database reader");
        let mut stmt = conn.prepare("SELECT value FROM client_cfg WHERE key = ?1")?;
        let result = stmt.query_row(params![key], |row| row.get::<_, String>(0));
        match result {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 删除 client_cfg 配置项
    pub fn delete_client_cfg(&self, key: &str) -> std::result::Result<usize, rusqlite::Error> {
        let conn = self.writer.lock().expect("Failed to lock database writer");
        let affected = conn.execute("DELETE FROM client_cfg WHERE key = ?1", params![key])?;
        Ok(affected)
    }

    /// 获取所有 client_cfg 配置项
    pub fn get_all_client_cfg(
        &self,
    ) -> std::result::Result<Vec<(String, String)>, rusqlite::Error> {
        let conn = self.reader.lock().expect("Failed to lock database reader");
        let mut stmt = conn.prepare("SELECT key, value FROM client_cfg ORDER BY key ASC")?;
        let cfgs = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(cfgs)
    }

    pub fn book_exists_by_res(&self, book_hash: &String) -> Result<bool> {
        // 使用 reader 连接（只读操作）
        let conn = self.reader.lock().expect("Failed to lock database reader");
        // EXISTS 查询：SQLite 找到第一条匹配就立即返回，不扫描全表
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM books WHERE book_hash = ?1)",
            params![book_hash],
            |row| row.get(0),
        )?;
        Ok(exists)
    }

    pub fn upsert_book(&self, book_hash: &str, path: &str) -> Result<()> {
        let conn = self.writer.lock().expect("Failed to lock database writer");

        conn.execute(
            "INSERT OR REPLACE INTO books (book_hash, path) VALUES (?1, ?2)",
            params![book_hash, path],
        )?;

        Ok(())
    }
}
