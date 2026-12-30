//! The Zones page's side of things: starting the part that listens to Windows, keeping its settings with the
//! rest, the FancyZones import, and drawing zones on the screen itself.
use crate::{id_of, keep, tray, App};
use edgeless_core::model::Config;
use edgeless_sys::engine::Shared;
use std::{path::PathBuf, sync::{atomic::Ordering, mpsc::{channel, Receiver}, Arc, Mutex}};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use zones_core::{fancy::{self, Found}, model::{Button, Config as Zoning, Layout}, Rect};
use zones_sys::{engine::OWN, service::{self, Line, Msg, Out, WATCHED}, win};

pub struct Zones {
    pub shared: Arc<service::Shared>,
    line: Line,
    /// The layout being drawn on the screen itself, while that's open.
    draw: Mutex<Option<Draw>>,
}
#[derive(serde::Serialize, Clone)]
pub struct Draw { layout: String, area: Rect, full: Rect, name: String }

/// The settings of the separate Zones app, if it was used on this PC.
pub fn from_old_app() -> Option<Zoning> {
    Zoning::from_zones_app(&std::fs::read_to_string(std::env::var_os("APPDATA").map(PathBuf::from)?.join("Zones").join("config.json")).ok()?)
}

impl Zones {
    pub fn start(handle: &AppHandle, main: &Arc<Shared>) -> Zones {
        let shared = Arc::new(service::Shared { config: Mutex::new(main.config.lock().unwrap().zones.clone()), status: Mutex::default(), dir: main.dir.clone() });
        let (told, s2, main) = (handle.clone(), shared.clone(), main.clone());
        let line = service::start(shared.clone(), move |o| {
            match o {
                Out::Status => { let s = s2.status.lock().unwrap().clone(); let _ = told.emit_to("main", "zones", s); }
                // A shortcut, or a screen that wasn't there before.
                Out::Config => {
                    let c = {
                        let mut c = main.config.lock().unwrap();
                        c.zones = s2.config.lock().unwrap().clone();
                        let _ = main.save(&c);
                        c.clone()
                    };
                    let _ = told.emit_to("main", "config", c);
                }
            }
            tray::refresh();
        });
        Zones { shared, line, draw: Mutex::new(None) }
    }
    /// After every change to the settings.
    pub fn take(&self, c: &Config) {
        zones_sys::engine::spoken_for(c.spoken_for());
        let new = { let mut now = self.shared.config.lock().unwrap(); let new = *now != c.zones; if new { *now = c.zones.clone(); } new };
        if new { self.line.send(Msg::Config); }
    }
    pub fn send(&self, m: Msg) { self.line.send(m); }
    /// The screens there are, with the part of each that's free.
    pub fn spots(&self) -> Vec<(String, Rect)> { self.shared.status.lock().unwrap().screens.iter().map(|s| (s.id.clone(), s.work)).collect() }
    pub fn drawing(&self) -> bool { self.draw.lock().unwrap().is_some() }
    pub fn quit(&self) -> Receiver<()> { let (tx, rx) = channel(); self.line.send(Msg::Quit(tx)); rx }
}

/// Whether our own window is open. Looking at every window is only worth it then.
pub fn watched(id: Option<isize>) { OWN.store(id.unwrap_or(0), Ordering::SeqCst); WATCHED.store(id.is_some(), Ordering::SeqCst); service::wake(); }

#[tauri::command]
pub async fn zone_act(app: State<'_, App>, what: String) -> Result<(), String> {
    match what.as_str() {
        "flash" => app.zones.send(Msg::Flash(None)),
        "closeZones" => service::close_old_app()?,
        _ => {}
    }
    Ok(())
}
/// Our own window goes to a zone too, with the same button as other windows.
#[tauri::command]
pub fn maximize(app: State<App>, window: WebviewWindow, button: Button) {
    let (on, s) = { let c = app.shared.config.lock().unwrap(); (c.zones.on, c.zones.settings.clone()) };
    let zone = on && if s.zone_click.on { s.zone_click.button == button } else { button == Button::Left && s.triggers.button };
    if !zone && button != Button::Left { return; }
    if zone { if let Some(id) = id_of(&window) { return app.zones.send(Msg::Toggle(id)); } }
    let _ = if window.is_maximized().unwrap_or(false) { window.unmaximize() } else { window.maximize() };
}
#[tauri::command]
pub async fn program(path: String) -> win::Program { win::program(&path) }

// ---------------------------------------------------------------- layouts from FancyZones

#[derive(serde::Serialize)]
pub struct Fancy { found: Vec<Found>, file: String }
/// Where PowerToys keeps them, or a file the user chose.
#[tauri::command]
pub async fn fancy_read(app: State<'_, App>, file: Option<String>, w: i32, h: i32) -> Result<Fancy, String> {
    let own = || std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Microsoft").join("PowerToys").join("FancyZones").join("custom-layouts.json");
    let path = file.map(PathBuf::from).unwrap_or_else(own);
    let text = std::fs::read_to_string(&path).map_err(|_| "none".to_string())?;
    let keys = std::fs::read_to_string(path.with_file_name("layout-hotkeys.json")).ok();
    let have = app.shared.config.lock().unwrap().zones.clone();
    Ok(Fancy { found: fancy::read(&text, keys.as_deref(), &have, (w, h))?, file: path.display().to_string() })
}
#[tauri::command]
pub async fn fancy_file() -> Option<String> { Some(rfd::FileDialog::new().add_filter("FancyZones layouts", &["json"]).pick_file()?.display().to_string()) }
#[tauri::command]
pub fn fancy_bring(app: State<App>, handle: AppHandle, layouts: Vec<Layout>) -> Result<Config, String> {
    let mut c = app.shared.config.lock().unwrap().clone();
    fancy::bring(&mut c.zones, layouts);
    keep(&app, &handle, c, true)
}

// ---------------------------------------------------------------- drawing on the screen itself

#[tauri::command]
pub async fn draw_open(app: State<'_, App>, handle: AppHandle, layout: String, screen: String) -> Result<(), String> {
    if app.zones.drawing() { return Ok(()); }
    let (all, desk) = { let s = app.zones.shared.status.lock().unwrap(); (s.screens.clone(), s.desk) };
    let across = app.shared.config.lock().unwrap().zones.as_one;
    let Some(s) = all.iter().find(|s| s.id == screen).or(all.first()) else { return Err("That screen is gone".into()) };
    let whole = all.iter().map(|s| s.full).reduce(|a, b| a.around(&b)).unwrap_or(s.full);
    *app.zones.draw.lock().unwrap() = Some(if across { Draw { layout, area: desk, full: whole, name: "All screens".into() } } else { Draw { layout, area: s.work, full: s.full, name: s.name.clone() } });
    if let Some(m) = handle.get_webview_window("main") { let _ = m.hide(); }
    let made = WebviewWindowBuilder::new(&handle, "draw", WebviewUrl::default()).title("Edgeless").decorations(false).shadow(false).transparent(true).resizable(false).skip_taskbar(true).always_on_top(true).visible(false).focused(false).build();
    if let Err(e) = made { close_draw(&handle); return Err(e.to_string()); }
    Ok(())
}
#[tauri::command]
pub fn draw_start(app: State<App>, window: WebviewWindow) -> Option<Draw> {
    let d = app.zones.draw.lock().unwrap().clone()?;
    win::cover(id_of(&window)?, d.full);
    Some(d)
}
/// Drawn and ready.
#[tauri::command]
pub fn draw_show(app: State<App>, window: WebviewWindow) {
    let Some((d, id)) = app.zones.draw.lock().unwrap().clone().zip(id_of(&window)) else { return };
    let _ = window.show();
    win::cover(id, d.full);
    let _ = window.set_focus();
}
#[tauri::command]
pub fn draw_done(handle: AppHandle) { close_draw(&handle); }
pub fn close_draw(handle: &AppHandle) {
    if handle.state::<App>().zones.draw.lock().unwrap().take().is_none() { return; }
    if let Some(w) = handle.get_webview_window("draw") { let _ = w.destroy(); }
    if let Some(m) = handle.get_webview_window("main") { let _ = m.show(); let _ = m.set_focus(); }
}
