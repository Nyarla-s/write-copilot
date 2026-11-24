use crate::data::db_sqlite::Database;
use crate::data::file_reader::find_dirs_with_extension;
use crate::data::txt_splitter::split_file_into_chunks;
use crate::data::txt_tantivy::TantivyEngine;
use anyhow::Result;
use log::{LevelFilter, error, info};
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use time::OffsetDateTime;
use time::macros::format_description;
use crate::data::structs::ChunkMetadata;

pub struct DataState {
    pub(crate) db: Arc<Database>,
    pub(crate) tantivy_engine: Arc<TantivyEngine>,
}

pub fn init_data() -> DataState {
    let home = dirs_next::home_dir().unwrap().join(".writer-copilot");
    fs::create_dir_all(&home).unwrap();
    let db_path = home.join("writer.db");
    let tantivy_path = home.join("tantivy");
    DataState {
        db: Arc::from(Database::new(&db_path).unwrap()),
        tantivy_engine: Arc::from(TantivyEngine::new(&*tantivy_path, 100_000_000).unwrap()),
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

pub fn save_file(
    root: &str,
    db: Arc<Database>,
    tan_engine: Arc<TantivyEngine>,
) -> Result<(), String> {
    let all_txt_file = get_all_txt_file(root);
    info!("发现 {} 个 TXT 文件，开始处理...", all_txt_file.len());

    let mut indexed_chunks = 0usize;
    let mut failed_files = 0usize;

    for path in all_txt_file {
        let chunks = match split_file_into_chunks(&path, 600, 50) {
            Ok(chunks) => chunks,
            Err(e) => {
                failed_files += 1;
                error!("文件切片失败 {:?}: {}", path, e);
                continue;
            }
        };

        if let Err(e) = db.insert_chunks_batch(&chunks) {
            failed_files += 1;
            error!("SQLite 写入失败 {:?}: {}", path, e);
            continue;
        }

        let started = std::time::Instant::now();

        if let Err(e) = tan_engine.add_chunks(&chunks) {
            failed_files += 1;
            error!("Tantivy 写入失败 {:?}: {}", path, e);
            continue;
        }

        indexed_chunks += chunks.len();

        info!(
            "Tantivy add_chunks 返回: 文件={:?}, chunks={}, 耗时={:?}",
            path,
            chunks.len(),
            started.elapsed()
        );
    }

    info!(
        "开始调用 TantivyEngine::commit: 已添加 chunks={}, 失败文件={}",
        indexed_chunks, failed_files
    );

    let started = std::time::Instant::now();

    tan_engine.commit().map_err(|e| {
        let message = format!("Tantivy 提交失败，耗时 {:?}: {}", started.elapsed(), e);
        error!("{}", message);
        message
    })?;

    info!("Tantivy 提交成功，耗时 {:?}", started.elapsed());

    if failed_files > 0 {
        return Err(format!("提交已完成，但有 {} 个文件处理失败", failed_files));
    }

    info!("全部文件处理并提交完成！");
    Ok(())
}

pub fn search_in_txt(
    key_word: &str,
    db: Arc<Database>,
    tan_engine: Arc<TantivyEngine>,
) -> Result<Vec<(ChunkMetadata, f32)>> {
    let search_results = tan_engine.search(key_word, 5)?;

    // 1. 提取 keys 查数据库
    let chunk_ids: Vec<String> = search_results.iter().map(|(id, _)| id.clone()).collect();
    let chunks = db.get_chunks_by_ids(&chunk_ids)?;

    let mut chunk_map: HashMap<String, ChunkMetadata> = chunks
        .into_iter()
        .map(|c| (c.chunk_id.to_string(), c))
        .collect();

    let result: Vec<(ChunkMetadata, f32)> = search_results
        .into_iter()
        // 处理 从 chunk_map 获取值为 option , 返回some 就返回值, 返回none 跳过
        .filter_map(|(id, score)| chunk_map.remove(&id).map(|chunk| (chunk, score)))
        .collect();

    Ok(result)
}
