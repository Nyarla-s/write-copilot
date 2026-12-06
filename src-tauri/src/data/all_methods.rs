use crate::data::db_sqlite::Database;
use crate::data::file_reader::find_dirs_with_extension;
use crate::data::structs::ChunkMetadata;
use crate::data::txt_embedding::LocalCandleEngine;
use crate::data::txt_splitter::split_file_into_chunks;
use crate::data::txt_tantivy::TantivyEngine;
use crate::data::txt_usearch::UsearchEngine;
use anyhow::Result;
use log::{LevelFilter, debug, error, info};
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use time::OffsetDateTime;
use time::macros::format_description;

pub struct DataState {
    pub(crate) db: Arc<Database>,
    pub(crate) tantivy_engine: Arc<TantivyEngine>,
    pub(crate) embedding_engine: Arc<LocalCandleEngine>,
    pub(crate) r_usearch_engine: Arc<UsearchEngine>,
    pub(crate) w_usearch_engine: Arc<UsearchEngine>,
}

pub fn init_data() -> DataState {
    let home = dirs_next::home_dir().unwrap().join(".writer-copilot");
    fs::create_dir_all(&home).unwrap();
    let db_path = home.join("writer.db");
    let tantivy_path = home.join("tantivy");
    let embedding_path = home.join("embedd").join("bge-m3");
    let _rerank_path = home.join("embedd").join("rerank");
    let usearch_path = home.join("usearch");

    let w_usearch_engine =
        Arc::from(UsearchEngine::new_for_ingestion(&usearch_path, 1024).unwrap());
    let r_usearch_engine = Arc::from(UsearchEngine::new_for_search(&usearch_path, 1024).unwrap());

    DataState {
        db: Arc::from(Database::new(&db_path).unwrap()),
        tantivy_engine: Arc::from(TantivyEngine::new(&tantivy_path, 100_000_000).unwrap()),
        embedding_engine: Arc::from(LocalCandleEngine::new(&embedding_path).unwrap()),
        w_usearch_engine,
        r_usearch_engine,
    }
}

const LOG_TIME_FORMAT: &[time::format_description::FormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3]");

pub fn setup_logger() -> Result<(), Box<dyn Error>> {
    let home = dirs_next::home_dir()
        .unwrap()
        .join(".writer-copilot")
        .join("logs");
    fs::create_dir_all(&home)?;
    let log_file = home.join("app.log");
    fern::Dispatch::new()
        .format(|out, message, record| {
            let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
            out.finish(format_args!(
                "[{}][{}][{}] {}",
                now.format(LOG_TIME_FORMAT).unwrap(),
                record.level(),
                record.target(),
                message
            ))
        })
        .level(LevelFilter::Debug)
        .chain(std::io::stdout())
        .chain(fern::log_file(log_file)?)
        .apply()?;
    Ok(())
}

fn get_all_txt_file(root: &str) -> Vec<PathBuf> {
    find_dirs_with_extension(root, "txt")
}


/// 批量向量化并写入 Usearch 索引
/// 这是一个耗时操作，适合在数据库保存完成后异步执行
pub async fn embed_and_index_chunks(
    chunks: Vec<ChunkMetadata>,
    db: Arc<Database>,
    embedding_engine: Arc<LocalCandleEngine>,
    w_usearch_engine: Arc<UsearchEngine>,
    r_usearch_engine: Arc<UsearchEngine>,
) -> Result<(), String> {
    if chunks.is_empty() {
        info!("没有需要向量化的 chunks");
        return Ok(());
    }

    info!("开始批量向量化 {} 个 chunks...", chunks.len());
    let started_embed = std::time::Instant::now();
    let chunks_count = chunks.len();

    // 使用 spawn_blocking 执行 CPU 密集型的向量化任务
    let result = tauri::async_runtime::spawn_blocking(move || {
        // 1. 提取纯文本引用
        let texts: Vec<&str> = chunks.iter().map(|c| c.content.as_str()).collect();

        // 2. 批量向量化
        let embeddings = embedding_engine.encode_batch(&texts).map_err(|e| {
            let message = format!("批量向量化失败: {}", e);
            error!("{}", message);
            message
        })?;

        // 3. 提取 chunk_id 列表
        let chunk_ids: Vec<u64> = chunks.iter().map(|c| c.chunk_id).collect();

        // 4. 写入 Usearch
        let started_usearch = std::time::Instant::now();
        w_usearch_engine.add_batch(&chunk_ids, &embeddings).map_err(|e| {
            let message = format!("Usearch 批量写入失败: {}", e);
            error!("{}", message);
            message
        })?;

        info!(
            "Usearch 批量写入完成，耗时 {:?}",
            started_usearch.elapsed()
        );

        // 5. 保存 Usearch 索引到磁盘
        let started_save = std::time::Instant::now();
        w_usearch_engine.save().map_err(|e| {
            let message = format!("Usearch 保存失败: {}", e);
            error!("{}", message);
            message
        })?;
        info!("Usearch 保存成功，耗时 {:?}", started_save.elapsed());

        // 6. 重新加载读取引擎的 mmap 映射
        r_usearch_engine.reload().map_err(|e| {
            let message = format!("Usearch 读取引擎 reload 失败: {}", e);
            error!("{}", message);
            message
        })?;
        info!("Usearch 读取引擎 reload 成功");

        // 7. 更新数据库中的 embed 状态为 true
        let chunk_id_strings: Vec<String> = chunk_ids.iter().map(|id| id.to_string()).collect();
        if let Err(e) = db.update_embed_status(&chunk_id_strings, true) {
            error!("更新 embed 状态失败: {}", e);
            // 不返回错误，因为向量化和索引已经成功
        }

        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("异步任务崩溃: {}", e))?;

    match result {
        Ok(()) => {
            info!(
                "批量向量化完成，共处理 {} 个 chunks，总耗时 {:?}",
                chunks_count,
                started_embed.elapsed()
            );
            Ok(())
        }
        Err(e) => Err(e),
    }
}

pub fn save_file(
    root: &str,
    db: Arc<Database>,
    tan_engine: Arc<TantivyEngine>,
) -> Result<Vec<ChunkMetadata>, String> {
    let all_txt_file = get_all_txt_file(root);
    info!(
        " 发现 {} 个 TXT 文件，开始全链路处理...",
        all_txt_file.len()
    );

    let mut indexed_chunks = 0usize;
    let mut failed_files = 0usize;
    let mut all_chunks: Vec<ChunkMetadata> = Vec::new();

    for path in all_txt_file {
        // 1. 文本切片
        let chunks = match split_file_into_chunks(&path, 600, 50) {
            Ok(chunks) => chunks,
            Err(e) => {
                failed_files += 1;
                error!(" 文件切片失败 {:?}: {}", path, e);
                continue;
            }
        };

        debug!("chunks ready {} ", chunks.len());

        if chunks.is_empty() {
            continue;
        }

        // 2. 写入 SQLite (元数据与原文)
        if let Err(e) = db.insert_chunks_batch(&chunks) {
            failed_files += 1;
            error!(" SQLite 写入失败 {:?}: {}", path, e);
            continue;
        }

        // 3. 写入 Tantivy (精确搜索索引)
        let started_tantivy = std::time::Instant::now();
        if let Err(e) = tan_engine.add_chunks(&chunks) {
            failed_files += 1;
            error!(" Tantivy 写入失败 {:?}: {}", path, e);
            continue;
        }

        // 收集所有成功的 chunks，稍后统一向量化
        all_chunks.extend(chunks.clone());
        indexed_chunks += chunks.len();

        // 🌟 详细的单文件性能日志
        info!(
            "✅ 文件 {:?} 处理完成 ({} chunks) | Tantivy: {:?}",
            path.file_name().unwrap_or_default(),
            chunks.len(),
            started_tantivy.elapsed(),
        );
    }

    info!("所有文件处理完毕，开始提交全局索引...");

    // 提交 Tantivy
    let started_commit = std::time::Instant::now();
    tan_engine.commit().map_err(|e| {
        let message = format!("Tantivy 提交失败: {}", e);
        error!("{}", message);
        message
    })?;
    info!("💾 Tantivy 提交成功，耗时 {:?}", started_commit.elapsed());

    if failed_files > 0 {
        return Err(format!(
            "处理已完成，但有 {} 个文件处理失败",
            failed_files
        ));
    }

    info!(
        "数据库入库完成！共成功处理 {} 个 chunks，等待向量化...",
        indexed_chunks
    );
    Ok(all_chunks)
}

/// BM25 (Tantivy) 召回条数
const BM25_TOP_K: usize = 10;
/// 向量 (Usearch) 召回条数
const VECTOR_TOP_K: usize = 10;
/// 融合权重：关键词命中
const BM25_WEIGHT: f32 = 0.4;
/// 融合权重：语义命中
const VECTOR_WEIGHT: f32 = 0.6;

pub fn search_in_txt(
    key_word: &str,
    db: Arc<Database>,
    tan_engine: Arc<TantivyEngine>,
    embedding_engine: Arc<LocalCandleEngine>,
    usearch_engine: Arc<UsearchEngine>,
) -> Result<Vec<(ChunkMetadata, f32)>> {
    let started = std::time::Instant::now();

    // 1. BM25 关键词检索（分数越大越相关）
    let keyword_results = tan_engine.search(key_word, BM25_TOP_K)?;

    // 2. Usearch 语义检索（返回 cosine distance，越小越相关）
    //    向量化或检索失败时只降级为纯 BM25，不让整个搜索失败
    let mut vector_results: Vec<(u64, f32)> = Vec::new();
    if key_word.trim().is_empty() {
        debug!("关键词为空，跳过 Usearch 语义检索");
    } else {
        let started_embed = std::time::Instant::now();
        match embedding_engine.encode_batch(&[key_word]) {
            Ok(mut embeddings) if !embeddings.is_empty() => {
                let query_vector = embeddings.remove(0);
                info!(
                    "Query 向量化完成, 维度={}, 耗时={:?}",
                    query_vector.len(),
                    started_embed.elapsed()
                );
                match usearch_engine.search(&query_vector, VECTOR_TOP_K) {
                    Ok(res) => vector_results = res,
                    Err(e) => error!("Usearch 检索失败，降级为纯 BM25: {}", e),
                }
            }
            Ok(_) => error!("Query 向量化结果为空，降级为纯 BM25"),
            Err(e) => error!("Query 向量化失败，降级为纯 BM25: {}", e),
        }
    }

    info!(
        "关键词命中 {} 条，语义命中 {} 条",
        keyword_results.len(),
        vector_results.len()
    );

    // 3. 两路分数归一化后融合到同一个 chunk_id 上（双路命中会叠加）
    let mut fused_scores: HashMap<String, f32> = HashMap::new();

    // BM25 分数无上界，用本批最大值归一到 0~1
    let max_bm25 = keyword_results
        .iter()
        .map(|(_, s)| *s)
        .fold(0.0f32, f32::max);
    for (id, score) in &keyword_results {
        let normalized = if max_bm25 > 0.0 {
            score / max_bm25
        } else {
            0.0
        };
        *fused_scores.entry(id.clone()).or_insert(0.0) += BM25_WEIGHT * normalized;
    }

    for (id, distance) in &vector_results {
        // cos distance 理论范围 0~2，转相似度后裁剪到 0~1
        let similarity = (1.0 - distance).clamp(0.0, 1.0);
        *fused_scores.entry(id.to_string()).or_insert(0.0) += VECTOR_WEIGHT * similarity;
    }

    if fused_scores.is_empty() {
        info!("两路检索均无结果");
        return Ok(Vec::new());
    }

    // 4. 两路 id 合并后只查一次 SQLite
    let chunk_ids: Vec<String> = fused_scores.keys().cloned().collect();
    let chunks = db.get_chunks_by_ids(&chunk_ids)?;

    let mut chunk_map: HashMap<String, ChunkMetadata> = chunks
        .into_iter()
        .map(|c| (c.chunk_id.to_string(), c))
        .collect();

    // 5. 按融合分数降序输出
    let mut result: Vec<(ChunkMetadata, f32)> = fused_scores
        .into_iter()
        // 处理 从 chunk_map 获取值为 option , 返回some 就返回值, 返回none 跳过
        .filter_map(|(id, score)| chunk_map.remove(&id).map(|chunk| (chunk, score)))
        .collect();

    result.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    info!(
        "混合检索完成，返回 {} 条，总耗时 {:?}",
        result.len(),
        started.elapsed()
    );

    Ok(result)
}
