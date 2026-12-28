use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use log::{info, warn};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

const OPEN_FILE_EVENT: &str = "skn-open-file";
const MAIN_WINDOW_LABEL: &str = "main";
const SKN_EXTENSION: &str = "skn";

static PENDING_OPEN_FILE: Mutex<Option<OpenFileRequest>> = Mutex::new(None);
static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenFileRequest {
    id: u64,
    path: String,
}

pub fn handle_launch_args(app: &AppHandle) {
    handle_args(app, std::env::args());
}

pub fn handle_args<I>(app: &AppHandle, args: I)
where
    I: IntoIterator<Item = String>,
{
    for arg in args {
        if let Some(path) = skn_path_of_arg(&arg) {
            deliver(app, path);
        }
    }
}

pub fn handle_run_event(app: &AppHandle, event: &tauri::RunEvent) {
    #[cfg(target_os = "macos")]
    if let tauri::RunEvent::Opened { urls } = event {
        for url in urls {
            if let Some(path) = skn_path_of_arg(url.as_str()) {
                deliver(app, path);
            }
        }
        return;
    }

    let _ = (app, event);
}

fn arg_to_path(arg: &str) -> Option<PathBuf> {
    if is_windows_drive_path(arg) {
        return Some(PathBuf::from(arg));
    }
    match url::Url::parse(arg) {
        Ok(url) if url.scheme() == "file" => url.to_file_path().ok(),
        Ok(_) => None,
        Err(_) => Some(PathBuf::from(arg)),
    }
}

// Windows 盘符路径会被 Url::parse 当成单字母 scheme，必须先按本地路径处理
fn is_windows_drive_path(arg: &str) -> bool {
    let bytes = arg.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn skn_path_of_arg(arg: &str) -> Option<PathBuf> {
    let path = arg_to_path(arg)?;
    let is_skn = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(SKN_EXTENSION));
    if !is_skn {
        return None;
    }
    // 桌面启动时工作目录可能是 /，相对参数必须先补成绝对路径再交给前端
    let path = std::path::absolute(&path).unwrap_or(path);
    if !path.is_file() {
        warn!("忽略不存在的关联文件：{}", path.display());
        return None;
    }
    Some(path)
}

// 启动早期前端还没挂载事件监听，所以请求同时留一份待取，由前端启动时兜底拉取
fn deliver(app: &AppHandle, path: PathBuf) {
    let request = OpenFileRequest {
        id: NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed),
        path: path.to_string_lossy().into_owned(),
    };
    info!("收到关联打开请求：{}", request.path);
    *PENDING_OPEN_FILE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(request.clone());
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL)
        && let Err(error) = window.emit(OPEN_FILE_EVENT, request)
    {
        warn!("通知前端打开关联文件失败：{error}");
    }
}

#[tauri::command]
pub fn take_pending_open_file() -> Option<OpenFileRequest> {
    PENDING_OPEN_FILE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp_skn(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("sketile-open-{}-{name}.skn", std::process::id()));
        std::fs::write(&path, b"test").expect("写入测试笔记");
        path
    }

    #[test]
    fn accepts_existing_absolute_path() {
        let path = write_temp_skn("absolute");
        let parsed = skn_path_of_arg(path.to_str().expect("临时路径为 UTF-8"));
        assert_eq!(parsed.as_deref(), Some(path.as_path()));
        std::fs::remove_file(path).expect("清理测试笔记");
    }

    #[test]
    fn accepts_file_url_and_uppercase_extension() {
        let path =
            std::env::temp_dir().join(format!("sketile-open-{}-URL.SKN", std::process::id()));
        std::fs::write(&path, b"test").expect("写入测试笔记");
        let url = url::Url::from_file_path(&path).expect("转换为文件 URL");
        let parsed = skn_path_of_arg(url.as_str());
        assert_eq!(parsed.as_deref(), Some(path.as_path()));
        std::fs::remove_file(path).expect("清理测试笔记");
    }

    #[test]
    fn parses_windows_drive_path_without_treating_it_as_url() {
        assert_eq!(
            arg_to_path(r"C:\Users\demo\note.skn"),
            Some(PathBuf::from(r"C:\Users\demo\note.skn"))
        );
        assert_eq!(
            arg_to_path("D:/notes/note.skn"),
            Some(PathBuf::from("D:/notes/note.skn"))
        );
    }

    #[test]
    fn ignores_other_extensions_and_missing_files() {
        assert!(skn_path_of_arg("/tmp/sketile-note.txt").is_none());
        assert!(skn_path_of_arg("/tmp/sketile-missing-note.skn").is_none());
    }
}
