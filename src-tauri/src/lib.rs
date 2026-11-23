mod data;

use crate::data::all_methods::{DataState, init_data, save_file, setup_logger};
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

    // 🌟 核心：必须用 spawn_blocking 包裹！
    let _ = tauri::async_runtime::spawn_blocking(move || {
        // 在后台线程中执行耗时的同步任务
        save_file(&path, db, tan_engine)
    })
    .await
    .map_err(|e| format!("任务崩溃: {}", e));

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
        .invoke_handler(tauri::generate_handler![greet, set_work_dir])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
