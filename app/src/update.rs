//! Updating from inside Edgeless: the newest release on GitHub, its installer checked and run.
use crate::App;
use edgeless_core::update::{self, Update};
use edgeless_sys::win;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Mutex, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};

/// What's known about a newer release while Edgeless runs.
#[derive(Default)]
pub struct News {
    found: Mutex<Option<Update>>,
    /// Put off with "Not now", until Edgeless starts again.
    later: Mutex<String>,
}

#[derive(serde::Serialize, Clone)]
pub struct Found { version: String, notes: Vec<String> }
impl From<&Update> for Found { fn from(u: &Update) -> Self { Found { version: u.version.clone(), notes: u.notes.clone() } } }

fn newest() -> Result<Option<Update>, String> {
    let answer = win::fetch_update(update::LATEST)?;
    update::read(&String::from_utf8_lossy(&answer), env!("CARGO_PKG_VERSION"))
}

fn folder() -> PathBuf { std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Edgeless").join("update") }

/// Downloads the installer and starts it, only if it's exactly the file GitHub described. The
/// installer then asks this copy to quit, which puts every window back first. `quiet`: come back
/// in the tray, for an update nobody pressed a button for.
fn install(u: &Update, quiet: bool) -> Result<(), String> {
    let file = win::fetch_update(&u.url)?;
    let sum: String = Sha256::digest(&file).iter().map(|b| format!("{b:02x}")).collect();
    if file.len() as u64 != u.size || sum != u.sha256 { return Err("The download didn’t match the release, so it wasn’t installed".into()); }
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn’t save the update: {e}"))?;
    let exe = dir.join("Edgeless-Setup.exe");
    std::fs::write(&exe, &file).map_err(|e| format!("Couldn’t save the update: {e}"))?;
    let mut run = std::process::Command::new(&exe);
    run.args(["/S", "/RELAUNCH"]);
    if quiet { run.arg("/HIDDEN"); }
    run.spawn().map(|_| ()).map_err(|e| format!("Couldn’t start the installer: {e}"))
}

/// The newer release to speak of, if the user wants to hear about it.
fn wanted(app: &AppHandle) -> Option<Found> {
    let news = app.state::<News>();
    let found = news.found.lock().unwrap().as_ref().map(Found::from)?;
    let s = app.state::<App>().shared.config.lock().unwrap().settings.clone();
    let off = !s.tell_updates || s.skip_version == found.version || *news.later.lock().unwrap() == found.version;
    (!off).then_some(found)
}

/// Brings the window up to date. It's the only place a new version is mentioned: nothing pops up
/// and nothing changes in the tray.
pub fn tell(app: &AppHandle) { let _ = app.emit("update", wanted(app)); }

/// Installing by the user's own press of a button.
pub fn now(app: &AppHandle) -> Result<(), String> {
    let known = app.state::<News>().found.lock().unwrap().clone();
    let u = match known { Some(u) => u, None => newest()?.ok_or("You have the newest version")? };
    install(&u, false)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Found>, String> {
    let u = newest()?;
    let found = u.as_ref().map(Found::from);
    *app.state::<News>().found.lock().unwrap() = u;
    tell(&app);
    Ok(found)
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> { now(&app) }

#[tauri::command]
pub fn update_pending(app: AppHandle) -> Option<Found> { wanted(&app) }

/// "later", "skip" this version, or "never" be told.
#[tauri::command]
pub async fn update_dismiss(app: State<'_, App>, handle: AppHandle, what: String) -> Result<(), String> {
    let version = handle.state::<News>().found.lock().unwrap().as_ref().map(|u| u.version.clone()).unwrap_or_default();
    if what == "later" {
        *handle.state::<News>().later.lock().unwrap() = version;
    } else {
        let mut c = app.shared.config.lock().unwrap().clone();
        if what == "skip" { c.settings.skip_version = version; } else { c.settings.tell_updates = false; }
        let c = crate::keep(&app, &handle, c, false)?;
        let _ = handle.emit("config", c);
    }
    tell(&handle);
    Ok(())
}

/// Looks a little after starting and a few times a day, only if the user wants to be told or has
/// automatic updates on. Those install at the start only, so nothing restarts in the middle of
/// anything. A version that didn't take isn't tried again by itself, so a bad release can't keep
/// restarting Edgeless.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        let mut first = true;
        loop {
            let s = app.state::<App>().shared.config.lock().unwrap().settings.clone();
            if s.tell_updates || (first && s.auto_update) {
                if let Ok(u) = newest() {
                    if let (true, true, Some(u)) = (first, s.auto_update, &u) {
                        let tried = folder().join("tried.txt");
                        if !std::fs::read_to_string(&tried).is_ok_and(|v| v == u.version) {
                            let _ = std::fs::create_dir_all(folder());
                            let shown = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false));
                            if std::fs::write(&tried, &u.version).is_ok() { let _ = install(u, !shown); }
                        }
                    }
                    *app.state::<News>().found.lock().unwrap() = u;
                    tell(&app);
                }
            }
            first = false;
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}
