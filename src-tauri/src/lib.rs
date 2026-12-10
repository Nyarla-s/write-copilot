mod custom_err;
mod data;
use crate::data::ai_api::{get_last_used_llm_cfg, set_update_last_used_llm_cfg};
use crate::data::data_methods::{
    DataState, embed_and_index_chunks, init_data, save_file, search_in_txt, setup_logger,
    write_text_to_file,
};
use crate::data::structs::{ChatState, ChunkMetadata};
use data::ai_api::{
    add_or_update_a_prompt, add_update_llm_provider, cancel_current_chat, chat_with_agent_comp,
    delete_a_prompt, delete_ai_provider, get_ai_provider_config, get_all_prompts,
    list_ai_providers, list_llm_by_provider,
};
use log::{debug, error, info};
use parking_lot::Mutex as ParkingLock;
use std::collections::HashMap;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn set_work_dir<R: tauri::Runtime>(
    path: String,
    target_size: Option<usize>,
    over_lap: Option<usize>,
    embed_batch_size: Option<usize>,
    data_state: State<'_, DataState>,
    app: tauri::AppHandle<R>,
) -> Result<(), String> {
    let db = data_state.db.clone();
    let tan_engine = data_state.tantivy_engine.clone();
    let embedding = data_state.embedding_engine.clone();
    let w_usearch = data_state.w_usearch_engine.clone();
    let r_usearch = data_state.r_usearch_engine.clone();

    // 🌟 第一阶段：同步执行数据库保存（文本切片、SQLite、Tantivy）
    tauri::async_runtime::spawn_blocking({
        let path = path.clone();
        let db = db.clone();
        let tan_engine = tan_engine.clone();
        let app = app.clone();
        move || save_file(&path, db, tan_engine, target_size, over_lap, &app)
    })
    .await
    .map_err(|e| format!("数据库保存任务崩溃: {}", e))?
    .map_err(|e| {
        error!("数据库保存失败: {}", e);
        e
    })?;

    info!("数据库保存完成，开始向量化...");

    // 🌟 第二阶段：异步执行向量化和 Usearch 索引
    // 使用 spawn 启动后台任务，不阻塞前端响应
    tauri::async_runtime::spawn(async move {
        if let Err(e) =
            embed_and_index_chunks(db, embedding, w_usearch, r_usearch, embed_batch_size, &app)
                .await
        {
            error!("异步向量化任务失败: {}", e);
        }
    });
    debug!("向量化 over");
    Ok(())
}

#[tauri::command]
async fn search_in(
    key_word: String,
    use_rerank: bool,
    data_state: State<'_, DataState>,
) -> Result<Vec<(ChunkMetadata, f32)>, String> {
    info!("Searching in: {}", key_word);
    let db = data_state.db.clone();
    let tan_engine = data_state.tantivy_engine.clone();
    let embedding = data_state.embedding_engine.clone();
    let r_usearch = data_state.r_usearch_engine.clone();

    let rerank = data_state.rerank_engine.clone();
    // 🌟 Query 向量化是重计算，必须用 spawn_blocking 包裹，避免卡住 async runtime
    let res = tauri::async_runtime::spawn_blocking(move || {
        search_in_txt(
            &key_word, db, tan_engine, embedding, r_usearch, rerank, use_rerank,
        )
    })
    .await
    .map_err(|e| format!("任务崩溃: {}", e))?
    .map_err(|e| e.to_string())?;

    info!("search_in 返回 {} 条结果", res.len());
    Ok(res)
}

#[tauri::command]
fn save_text_file(file_path: String, content: String) -> Result<(), String> {
    info!("保存文件到: {}", file_path);
    write_text_to_file(&file_path, &content)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            match setup_logger() {
                Ok(_) => {}
                Err(e) => {
                    error!("set log failed{}", e);
                }
            };
            app.manage(ChatState {
                cancel_token: ParkingLock::new(HashMap::new()),
            });

            match init_data() {
                Ok(data_state) => {
                    app.manage(data_state);
                    Ok(())
                }
                Err(e) => {
                    // 🌟 弹出原生错误对话框（阻塞式）
                    app.dialog()
                        .message(format!(
                            "应用初始化失败，无法继续启动。\n\n错误详情：\n{}",
                            e
                        ))
                        .title("初始化错误")
                        .kind(tauri_plugin_dialog::MessageDialogKind::Error)
                        .blocking_show(); // 阻塞直到用户点击确认

                    log::error!("初始化失败: {:#?}", e);

                    Err(Box::new(std::io::Error::other(e)))
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            set_work_dir,
            search_in,
            save_text_file,
            list_ai_providers,
            get_ai_provider_config,
            delete_ai_provider,
            list_llm_by_provider,
            chat_with_agent_comp,
            add_or_update_a_prompt,
            delete_a_prompt,
            get_all_prompts,
            cancel_current_chat,
            add_update_llm_provider,
            get_last_used_llm_cfg,
            set_update_last_used_llm_cfg
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
