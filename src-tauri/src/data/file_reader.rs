use log::info;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn find_dirs_with_extension<P: AsRef<Path> + ?Sized>(root: &P, ext: &str) -> Vec<PathBuf> {
    let mut dirs = HashSet::new();

    // 遍历目录，filter_map(|e| e.ok()) 会自动跳过没有权限访问的目录
    for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();

        // 只处理文件
        if path.is_file() {
            // 提取扩展名，并忽略大小写进行比对
            if let Some(file_ext) = path.extension().and_then(|e| e.to_str()) {
                if file_ext.eq_ignore_ascii_case(ext) {
                    dirs.insert(path.to_path_buf());
                }
            }
        }
    }

    // 将 HashSet 转换为 Vec 并排序，保证每次返回的顺序一致
    let mut result: Vec<PathBuf> = dirs.into_iter().collect();
    result.sort();
    info!("{:?}", result);
    result
}
