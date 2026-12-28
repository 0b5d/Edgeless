//! Updating from inside Edgeless: the newest release on GitHub, its installer checked and run.
use crate::App;
use edgeless_core::update::{self, Update};
use edgeless_sys::win;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::Duration};
use tauri::{AppHandle, Manager};

fn newest() -> Result<Option<Update>, String> {
    let answer = win::fetch_update(update::LATEST)?;
    update::read(&String::from_utf8_lossy(&answer), env!("CARGO_PKG_VERSION"))
}

fn folder() -> PathBuf { std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Edgeless").join("update") }

/// Downloads the installer and starts it, only if it's exactly the file GitHub described. The
/// installer then asks this copy to quit, which puts every window back first.
fn install(app: &AppHandle, u: &Update) -> Result<(), String> {
    let file = win::fetch_update(&u.url)?;
    let sum: String = Sha256::digest(&file).iter().map(|b| format!("{b:02x}")).collect();
    if file.len() as u64 != u.size || sum != u.sha256 { return Err("The download didn’t match the release, so it wasn’t installed".into()); }
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn’t save the update: {e}"))?;
    let exe = dir.join("Edgeless-Setup.exe");
    std::fs::write(&exe, &file).map_err(|e| format!("Couldn’t save the update: {e}"))?;
    let shown = app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false);
    let mut run = std::process::Command::new(&exe);
    run.args(["/S", "/RELAUNCH"]);
    if !shown { run.arg("/HIDDEN"); }
    run.spawn().map(|_| ()).map_err(|e| format!("Couldn’t start the installer: {e}"))
}

#[tauri::command]
pub async fn update_check() -> Result<Option<String>, String> { Ok(newest()?.map(|u| u.version)) }

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let u = newest()?.ok_or("You have the newest version")?;
    install(&app, &u)
}

/// Only for those who turned automatic updates on. A version that didn't take isn't tried again
/// by itself, so a bad release can't keep restarting Edgeless.
pub fn at_start(app: &AppHandle) {
    if !app.state::<App>().shared.config.lock().unwrap().settings.auto_update { return; }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        let Ok(Some(u)) = newest() else { return };
        let tried = folder().join("tried.txt");
        if std::fs::read_to_string(&tried).is_ok_and(|v| v == u.version) { return; }
        let _ = std::fs::create_dir_all(folder());
        if std::fs::write(&tried, &u.version).is_err() { return; }
        let _ = install(&app, &u);
    });
}
