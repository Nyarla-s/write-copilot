mod data;
mod llm_cfg;

use crate::data::all_methods::{DataState, init_data, save_file, search_in_txt, setup_logger};
use crate::data::structs::ChunkMetadata;
use log::{LevelFilter, error, info};
use std::error::Error;
use std::fs;
use tauri::{Manager, State};
use time::OffsetDateTime;
use time::macros::format_description;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
async fn set_work_dir(path: String, data_state: State<'_, DataState>) -> Result<String, String> {
    let res = format!("Hello, {}! You've been greeted from Rust!", path);
    info!("{}", res);

    let db = data_state.db.clone();
    let tan_engine = data_state.tantivy_engine.clone();
    let embedding = data_state.embedding_engine.clone();
    let w_usearch = data_state.w_usearch_engine.clone();

    // 🌟 核心：必须用 spawn_blocking 包裹！
    let _ = tauri::async_runtime::spawn_blocking(move || {
        // 在后台线程中执行耗时的同步任务
        save_file(&path, db, tan_engine, embedding, w_usearch)
    })
    .await
    .map_err(|e| format!("任务崩溃: {}", e));

    Ok(res)
}

#[tauri::command]
async fn search_in(
    key_word: String,
    data_state: State<'_, DataState>,
) -> Result<Vec<(ChunkMetadata, f32)>, String> {
    info!("Searching in: {}", key_word);
    let db = data_state.db.clone();
    let tan_engine = data_state.tantivy_engine.clone();
    let res = search_in_txt(&key_word, db, tan_engine).map_err(|e| e.to_string())?;
    info!("{:?}", res);
    Ok(res)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(init_data());

            match setup_logger() {
                Ok(_) => {}
                Err(e) => {
                    error!("set log failed{}", e);
                }
            };

            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![greet, set_work_dir, search_in])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
