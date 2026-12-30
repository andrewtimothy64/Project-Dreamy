#![cfg_attr(not(test), windows_subsystem = "windows")]
mod app;
mod ui;

// Kontrak Mesin + implementasi WebView2 (ADR 0001, ADR 0008).
mod engine;

use std::path::PathBuf;

fn main() {
    app::App::new().run();
}

/// Jejak debug: release ini panic=abort + tanpa console, sehingga eprintln
/// hilang tanpa jejak. Baris terakhir jejak.log menunjukkan tahap terakhir
/// sebelum crash. Hidup di crate root supaya src/engine/ memakainya tanpa
/// bergantung pada src/app/ (layering satu arah, AGENTS).
pub(crate) fn log(line: &str) {
    use std::io::Write;
    let dir = exe_dir().join("data").join("mesin");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("jejak.log"))
    {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let _ = writeln!(f, "{stamp} {line}");
    }
}

/// Direktori data: di sebelah exe (portable; diformalisasi di M7).
pub(crate) fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default()
}
