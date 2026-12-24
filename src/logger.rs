use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use chrono::Utc;

const MAX_LOG_BYTES: u64 = 512 * 1024; // 512 KB cap

static LOG_DIR: OnceLock<PathBuf> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn init(base_dir: PathBuf) {
    let _ = LOG_DIR.set(base_dir);
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        log_error("PANIC", &format!("{msg} at {loc}"));
        prev_hook(info);
    }));
}

pub fn log_path() -> Option<PathBuf> {
    LOG_DIR.get().map(|d| d.join("phybrowser.log"))
}

pub fn log_error(tag: &str, msg: &str) {
    let Some(path) = log_path() else {
        return;
    };
    let Ok(_guard) = LOG_LOCK.lock() else {
        return;
    };
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let old = path.with_extension("log.old");
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&path, &old);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let ts = Utc::now().format("%Y-%m-%d %H:%M:%S UTC");
        let clean = msg.replace(['\r', '\n'], " ");
        let _ = writeln!(f, "[{ts}] [ERROR][{tag}] {clean}");
    }
}

pub fn ensure_log_file() -> Option<PathBuf> {
    let path = log_path()?;
    if !path.exists() {
        let ts = Utc::now().format("%Y-%m-%d %H:%M:%S UTC");
        let _ = fs::write(&path, format!("[{ts}] [INFO] PhyBrowser log aktif. Belum ada error tercatat.\n"));
    }
    Some(path)
}
