use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn log(level: &str, msg: &str) {
    let _guard = LOG_LOCK.lock().ok();
    let dir = crate::config::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("app.log");
    let ts = crate::config::now_ms();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "[{ts}] [{level}] {msg}");
    }
    #[cfg(debug_assertions)]
    eprintln!("[{level}] {msg}");
}

pub fn info(msg: &str) {
    log("INFO", msg);
}

pub fn warn(msg: &str) {
    log("WARN", msg);
}

pub fn error(msg: &str) {
    log("ERROR", msg);
}
