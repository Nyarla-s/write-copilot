use log::{LevelFilter, error, info};
use std::error::Error;
use std::fs;
use time::OffsetDateTime;
use time::macros::format_description;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
fn set_work_dir(path: &str) -> String {
    let res = format!("Hello, {}! You've been greeted from Rust!", path);
    info!("{}", res);
    res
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
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![greet, set_work_dir])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

const LOG_TIME_FORMAT: &[time::format_description::FormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3]");

fn setup_logger() -> Result<(), Box<dyn Error>> {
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
        .chain(fern::log_file(log_file)?) // 输出到指定文件
        .apply()?;
    Ok(())
}
