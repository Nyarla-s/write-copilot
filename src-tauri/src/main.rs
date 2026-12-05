// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    rayon::ThreadPoolBuilder::new()
        .num_threads(10) // 16 核留 2 核给 UI 和系统
        .build_global()
        .expect("Rayon 线程池初始化失败");
    write_copilot_lib::run()
}
