use crate::data::ai_methods::reload_all_config;
use crate::data::db_sqlite::Database;
use crate::data::file_reader::find_dirs_with_extension;
use crate::data::reranker::RerankEngine;
use crate::data::structs::{BookIn, ChunkMetadata};
use crate::data::txt_embedding::LocalCandleEngine;
use crate::data::txt_splitter::split_file_into_chunks;
use crate::data::txt_tantivy::TantivyEngine;
use crate::data::txt_usearch::UsearchEngine;
use anyhow::{Result, format_err};
use log::{LevelFilter, debug, error, info};
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Runtime};
use time::OffsetDateTime;
use time::macros::format_description;
use xxhash_rust::xxh64::Xxh64;

pub struct DataState {
    pub(crate) db: Arc<Database>,
    pub(crate) tantivy_engine: Arc<TantivyEngine>,
    pub(crate) embedding_engine: Arc<LocalCandleEngine>,
    pub(crate) r_usearch_engine: Arc<UsearchEngine>,
    pub(crate) w_usearch_engine: Arc<UsearchEngine>,
    pub(crate) rerank_engine: Arc<RerankEngine>,
}

pub fn init_data() -> Result<DataState> {
    if let Some(home_base) = dirs_next::home_dir() {
        let base = home_base.join(".writer-copilot");
        fs::create_dir_all(&base)?;

        debug!("home dir: {:?}", base);

        let db_path = base.join("writer.db");
        let tantivy_path = base.join("tantivy");
        let embedding_path = base.join("embedd").join("bge-m3");
        let rerank_path = base.join("embedd").join("reranker");
        let usearch_path = base.join("usearch");

        let embedding_engine = Arc::from(LocalCandleEngine::new(&embedding_path)?);
        let w_usearch_engine = Arc::from(UsearchEngine::new_for_ingestion(
            &usearch_path,
            embedding_engine.hidden_size,
        )?);
        let r_usearch_engine = Arc::from(UsearchEngine::new_for_search(
            &usearch_path,
            embedding_engine.hidden_size,
        )?);
        let rerank_engine = Arc::from(RerankEngine::new(&rerank_path)?);

        Ok(DataState {
            db: Arc::from(Database::new(&db_path)?),
            tantivy_engine: Arc::from(TantivyEngine::new(&tantivy_path, 100_000_000)?),
            embedding_engine,
            w_usearch_engine,
            r_usearch_engine,
            rerank_engine,
        })
    } else {
        Err(format_err!("no home directory found"))
    }
}

const LOG_TIME_FORMAT: &[time::format_description::FormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3]");

/// 解析环境变量中的日志等级字符串
fn parse_level_from_env(val: &str) -> LevelFilter {
    match val.to_lowercase().trim() {
        "trace" => LevelFilter::Trace,
        "debug" => LevelFilter::Debug,
        "info" => LevelFilter::Info,
        "warn" | "warning" => LevelFilter::Warn,
        "error" => LevelFilter::Error,
        "off" => LevelFilter::Off,
        _ => LevelFilter::Error, // 无法识别时，Release 环境默认回退到 Error
    }
}

pub fn setup_logger() -> Result<(), Box<dyn Error>> {
    // 1. 准备日志目录
    let home = dirs_next::home_dir()
        .ok_or("无法获取用户主目录")?
        .join(".writer-copilot")
        .join("logs");
    fs::create_dir_all(&home)?;
    let log_file = home.join("app.log");

    // 2. 🌟 核心逻辑：决定当前的日志等级
    let current_level = match std::env::var("RUST_LOG") {
        Ok(env_val) => {
            // 如果设置了环境变量，优先使用环境变量的配置
            parse_level_from_env(&env_val)
        }
        Err(_) => {
            // 如果没有设置环境变量，根据编译模式 (Debug/Release) 决定默认等级
            if cfg!(debug_assertions) {
                // 【需求 1】本地 pnpm tauri dev (Debug 构建) -> 默认 Debug
                LevelFilter::Debug
            } else {
                // 【需求 2】GitHub Release (Release 构建) -> 默认 Error
                LevelFilter::Error
            }
        }
    };

    // 获取当前 crate 的名称 (通常是 src-tauri 的 package name，如 "app" 或 "writer_copilot")
    let current_crate = env!("CARGO_CRATE_NAME").replace('-', "_");

    // 3. 配置 fern 日志分发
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
        .level(current_level) // 设置全局基础级别
        //
        // 压制第三方库噪音 (即使全局开了 Debug，它们也只显示 Warn/Error)
        //
        .level_for("candle_core", LevelFilter::Warn)
        .level_for("candle_nn", LevelFilter::Warn)
        .level_for("candle_transformers", LevelFilter::Warn)
        .level_for("tantivy", LevelFilter::Warn)
        .level_for("tantivy_jieba", LevelFilter::Warn)
        .level_for("reqwest", LevelFilter::Warn)
        .level_for("tokio", LevelFilter::Warn)
        .level_for("rustls", LevelFilter::Warn)
        .level_for("tauri", LevelFilter::Info)
        //
        // 🌟 确保你自己的业务代码始终遵循全局设定的 current_level
        //
        .level_for(current_crate, current_level)
        .level_for("write_copilot_lib", current_level)
        //
        .chain(std::io::stdout()) // 输出到控制台
        .chain(fern::log_file(log_file)?) // 输出到本地文件
        .apply()?;

    // 打印一条启动日志，验证配置是否生效
    info!(
        "✅ 日志系统初始化成功 (当前级别: {:?}, 构建模式: {})",
        current_level,
        if cfg!(debug_assertions) {
            "Debug (本地开发)"
        } else {
            "Release (生产环境)"
        }
    );

    Ok(())
}

fn get_all_txt_file(root: &str) -> Vec<PathBuf> {
    find_dirs_with_extension(root, "txt")
}

/// 批量向量化并写入 Usearch 索引
/// 这是一个耗时操作，适合在数据库保存完成后异步执行
/// 从数据库中分批获取 embed=false 的 chunks，每批 32 个
pub async fn embed_and_index_chunks<R: Runtime>(
    db: Arc<Database>,
    embedding_engine: Arc<LocalCandleEngine>,
    w_usearch_engine: Arc<UsearchEngine>,
    r_usearch_engine: Arc<UsearchEngine>,
    embed_batch_size: Option<usize>,
    app: &tauri::AppHandle<R>,
) -> Result<(), String> {
    // 获取未向量化的 chunk 总数（作为进度条的总数）
    let total_unembedded = db.get_unembedded_count().map_err(|e| {
        let message = format!("获取未向量化数量失败: {}", e);
        error!("{}", message);
        message
    })?;

    if total_unembedded == 0 {
        info!("没有需要向量化的 chunks");
        // 发送完成进度
        let _ = app.emit(
            "embed-progress",
            serde_json::json!({
                "phase": "complete",
                "current": 0,
                "total": total_unembedded,
                "message": "重复,本次跳过".to_string()
            }),
        );

        info!("重复提交, 本次跳过");
        return Ok(());
    }

    info!(
        "开始批量向量化，共 {} 个 chunks，每批 {} 个...",
        total_unembedded,
        embed_batch_size.unwrap_or(32)
    );
    let started_embed = std::time::Instant::now();
    let mut processed_count = 0;

    // 发送向量化开始进度
    let _ = app.emit(
        "embed-progress",
        serde_json::json!({
            "phase": "start",
            "current": 0,
            "total": total_unembedded,
            "message": format!("开始向量化 {} 个 chunks", total_unembedded)
        }),
    );

    // 循环分批处理
    loop {
        debug!("start chunk embed");
        // 从数据库获取一批未向量化的 chunks
        let chunks = db
            .get_unembedded_chunks(embed_batch_size.unwrap_or(32))
            .map_err(|e| {
                let message = format!("获取未向量化 chunks 失败: {}", e);
                error!("{}", message);
                message
            })?;

        if chunks.is_empty() {
            info!("所有 chunks 已处理完成");
            break;
        }

        let batch_size = chunks.len();
        info!("获取到 {} 个未向量化的 chunks，开始处理...", batch_size);

        // 使用 spawn_blocking 执行 CPU 密集型的向量化任务
        let result = tauri::async_runtime::spawn_blocking({
            let db = db.clone();
            let app = app.clone();
            let embedding_engine = embedding_engine.clone();
            let w_usearch_engine = w_usearch_engine.clone();
            let r_usearch_engine = r_usearch_engine.clone();
            let total_unembedded = total_unembedded;
            let processed_count = processed_count;
            move || {
                // 1. 提取纯文本引用
                let texts: Vec<&str> = chunks.iter().map(|c| c.content.as_str()).collect();

                // 发送向量化中进度
                let _ = app.emit("embed-progress", serde_json::json!({
                    "phase": "embedding",
                    "current": processed_count,
                    "total": total_unembedded,
                    "message": format!("正在向量化 {}/{}...", processed_count, total_unembedded)
                }));

                // 2. 批量向量化
                let embeddings = embedding_engine.encode_batch(&texts).map_err(|e| {
                    let message = format!("批量向量化失败: {}", e);
                    error!("{}", message);
                    message
                })?;

                // 发送向量化完成进度
                let _ = app.emit("embed-progress", serde_json::json!({
                    "phase": "embedding_done",
                    "current": processed_count + batch_size,
                    "total": total_unembedded,
                    "message": format!("向量化完成 {}/{}，正在写入索引...", processed_count + batch_size, total_unembedded)
                }));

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

                // 先销毁读取引擎，释放 mmap 文件锁，避免写入引擎保存时文件被锁定
                r_usearch_engine.destroy().map_err(|e| {
                    let message = format!("Usearch 读取引擎销毁失败: {}", e);
                    error!("{}", message);
                    message
                })?;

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

                // 发送更新状态进度
                let _ = app.emit("embed-progress", serde_json::json!({
                    "phase": "updating_status",
                    "current": processed_count + batch_size,
                    "total": total_unembedded,
                    "message": format!("正在更新数据库状态 {}/{}...", processed_count + batch_size, total_unembedded)
                }));

                Ok::<usize, String>(batch_size)
            }
        })
            .await
            .map_err(|e| format!("异步任务崩溃: {}", e))?;

        match result {
            Ok(batch_processed) => {
                processed_count += batch_processed;
                info!(
                    "本批处理完成，累计处理 {}/{}",
                    processed_count, total_unembedded
                );
            }
            Err(e) => {
                // 发送失败进度
                let _ = app.emit(
                    "embed-progress",
                    serde_json::json!({
                        "phase": "error",
                        "current": processed_count,
                        "total": total_unembedded,
                        "message": format!("向量化失败: {}", e)
                    }),
                );
                return Err(e);
            }
        }
    }

    // 发送完成进度
    let _ = app.emit(
        "embed-progress",
        serde_json::json!({
            "phase": "complete",
            "current": processed_count,
            "total": total_unembedded,
            "message": format!("向量化完成！共处理 {} 个 chunks", processed_count)
        }),
    );

    info!(
        "批量向量化完成，共处理 {} 个 chunks，总耗时 {:?}",
        processed_count,
        started_embed.elapsed()
    );
    Ok(())
}

pub fn get_book_hash_u64(path: &PathBuf) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Xxh64::new(0);

    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }

    Ok(format!("{:016x}", hasher.digest())) // 直接返回 u64！
}

pub fn save_file<R: Runtime>(
    root: &str,
    db: Arc<Database>,
    tan_engine: Arc<TantivyEngine>,
    target_size: Option<usize>,
    over_lap: Option<usize>,
    app: &tauri::AppHandle<R>,
) -> Result<(), String> {
    let all_txt_file = get_all_txt_file(root);
    let total_files = all_txt_file.len();
    info!(" 发现 {} 个 TXT 文件，开始全链路处理...", total_files);

    // 发送初始进度
    let _ = app.emit(
        "save-progress",
        serde_json::json!({
            "phase": "start",
            "current": 0,
            "total": total_files,
            "message": format!("开始处理 {} 个文件", total_files)
        }),
    );

    let mut indexed_chunks = 0usize;
    let mut failed_files = 0usize;

    for (index, path) in all_txt_file.iter().enumerate() {
        let path_str = path.file_name().unwrap_or_default().to_string_lossy();

        // 发送当前文件处理进度
        let _ = app.emit(
            "save-progress",
            serde_json::json!({
                "phase": "processing",
                "current": index + 1,
                "total": total_files,
                "message": format!("处理文件 {}/{}: {}", index + 1, total_files, &path_str)
            }),
        );

        let book_hash_res = get_book_hash_u64(path);

        let book_saved = match book_hash_res {
            Ok(hash) => (db.book_exists_by_res(&hash).unwrap_or(false), hash),
            Err(e) => {
                error!("hash book {} failed reason {}", &path_str, e);
                (false, String::from(""))
            }
        };

        if book_saved.0 {
            continue;
        }

        // 1. 文本切片
        let chunks = match split_file_into_chunks(
            path,
            target_size.unwrap_or(600),
            over_lap.unwrap_or(50),
        ) {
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
            error!("chunks SQLite 写入失败 {:?}: {}", path, e);
            continue;
        }

        if let Err(e) = db.upsert_book(&book_saved.1, &path_str) {
            error!("book hash SQLite 写入失败 {:?}: {}", path, e);
            continue;
        }

        // 3. 写入 Tantivy (精确搜索索引)
        let started_tantivy = std::time::Instant::now();
        if let Err(e) = tan_engine.add_chunks(&chunks) {
            failed_files += 1;
            error!(" Tantivy 写入失败 {:?}: {}", path, e);
            continue;
        }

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

    // 发送提交进度
    let _ = app.emit(
        "save-progress",
        serde_json::json!({
            "phase": "committing",
            "current": total_files,
            "total": total_files,
            "message": "提交索引..."
        }),
    );

    // 提交 Tantivy
    let started_commit = std::time::Instant::now();
    tan_engine.commit().map_err(|e| {
        let message = format!("Tantivy 提交失败: {}", e);
        error!("{}", message);
        message
    })?;
    info!("💾 Tantivy 提交成功，耗时 {:?}", started_commit.elapsed());

    // 发送完成进度
    let _ = app.emit(
        "save-progress",
        serde_json::json!({
            "phase": "complete",
            "current": total_files,
            "total": total_files,
            "message": format!("数据库入库完成！共处理 {} 个 chunks", indexed_chunks)
        }),
    );

    if failed_files > 0 {
        return Err(format!("处理已完成，但有 {} 个文件处理失败", failed_files));
    }

    info!(
        "数据库入库完成！共成功处理 {} 个 chunks，等待向量化...",
        indexed_chunks
    );
    Ok(())
}

/// 将文本内容写入指定文件路径
pub fn write_text_to_file(file_path: &str, content: &str) -> Result<(), String> {
    use std::fs::File;
    use std::io::Write;

    let path = std::path::Path::new(file_path);

    // 确保父目录存在
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent).map_err(|e| {
                let message = format!("创建目录失败: {}", e);
                error!("{}", message);
                message
            })?;
        }
    }

    let mut file = File::create(path).map_err(|e| {
        let message = format!("创建文件失败: {}", e);
        error!("{}", message);
        message
    })?;

    file.write_all(content.as_bytes()).map_err(|e| {
        let message = format!("写入文件失败: {}", e);
        error!("{}", message);
        message
    })?;

    info!("文件保存成功: {}", file_path);
    Ok(())
}

/// BM25 (Tantivy) 召回条数
const BM25_TOP_K: usize = 10;
/// 向量 (Usearch) 召回条数
const VECTOR_TOP_K: usize = 10;
/// 融合权重：关键词命中
const BM25_WEIGHT: f32 = 0.6;
/// 融合权重：语义命中
const VECTOR_WEIGHT: f32 = 0.4;

pub fn search_in_txt(
    key_word: &str,
    db: Arc<Database>,
    tan_engine: Arc<TantivyEngine>,
    embedding_engine: Arc<LocalCandleEngine>,
    usearch_engine: Arc<UsearchEngine>,
    rerank_engine: Arc<RerankEngine>,
    use_rerank: bool,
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

    debug!("normalized ");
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
        debug!("id {},srcore {}, normalized {}", id, score, normalized);
        *fused_scores.entry(id.clone()).or_insert(0.0) += BM25_WEIGHT * normalized;
    }

    for (id, distance) in &vector_results {
        // cos distance 理论范围 0~2，转相似度后裁剪到 0~1
        let similarity = (1.0 - distance).clamp(0.0, 1.0);
        *fused_scores.entry(id.to_string()).or_insert(0.0) += VECTOR_WEIGHT * similarity;
    }
    debug!(" cos distance end");
    if fused_scores.is_empty() {
        info!("两路检索均无结果");
        return Ok(Vec::new());
    }

    // 4. 两路 id 合并后只查一次 SQLite
    let chunk_ids: Vec<String> = fused_scores.keys().cloned().collect();
    debug!(" chunk_ids {:?} ", &chunk_ids);
    let chunks = db.get_chunks_by_ids(&chunk_ids)?;
    debug!(" get_chunks_by_ids .len {}", chunks.len());
    let mut chunk_map: HashMap<String, ChunkMetadata> = chunks
        .into_iter()
        .map(|c| (c.chunk_id.to_string(), c))
        .collect();
    debug!(" chunk_map.len {}", chunk_map.len());
    // 5. 按融合分数降序输出
    let mut result: Vec<(ChunkMetadata, f32)> = fused_scores
        .into_iter()
        // 处理 从 chunk_map 获取值为 option , 返回some 就返回值, 返回none 跳过
        .filter_map(|(id, score)| chunk_map.remove(&id).map(|chunk| (chunk, score)))
        .collect();
    debug!(" result.len {}", result.len());
    debug!(" result {:?}", result);
    result.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    info!(
        "混合检索完成，返回 {} 条，耗时 {:?}",
        result.len(),
        started.elapsed()
    );

    // 6. Rerank 精排（如果启用）
    if use_rerank && !result.is_empty() {
        info!("开始 Rerank 精排...");
        let started_rerank = std::time::Instant::now();

        // 提取所有 chunk 的 content 作为 candidates
        let candidates: Vec<String> = result
            .iter()
            .map(|(chunk, _)| chunk.content.clone())
            .collect();

        // 调用 rerank 引擎进行精排
        match rerank_engine.rerank(key_word, &candidates, 16) {
            Ok(rerank_results) => {
                info!(
                    "Rerank 完成，返回 {} 条结果，耗时 {:?}",
                    rerank_results.len(),
                    started_rerank.elapsed()
                );

                // 根据 rerank 结果重新排序
                // rerank_results 已经按 score 降序排序，index 对应 candidates 的原始索引
                let reranked_result: Vec<(ChunkMetadata, f32)> = rerank_results
                    .into_iter()
                    .filter_map(|rerank_result| {
                        if rerank_result.index < result.len() {
                            // 使用 rerank 的 score 作为新的排序分数
                            Some((result[rerank_result.index].0.clone(), rerank_result.score))
                        } else {
                            None
                        }
                    })
                    .collect();

                info!(
                    "Rerank 精排完成，返回 {} 条，总耗时 {:?}",
                    reranked_result.len(),
                    started.elapsed()
                );
                return Ok(reranked_result);
            }
            Err(e) => {
                error!("Rerank 失败，降级为混合检索结果: {}", e);
                // Rerank 失败时继续使用混合检索的结果
            }
        }
    }

    info!(
        "检索完成，返回 {} 条，总耗时 {:?}",
        result.len(),
        started.elapsed()
    );

    Ok(result)
}
