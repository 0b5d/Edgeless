#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod art;
mod tray;
mod update;
mod zones;

use edgeless_core::{detect::App as Program, model::*};
use edgeless_sys::{engine::{self, Msg, Offer, Out, Shared, Status}, win, window};
use std::{collections::VecDeque, path::PathBuf, sync::{mpsc::{channel, Sender}, Arc, Mutex}, time::Duration};
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

pub struct App {
    pub shared: Arc<Shared>,
    tx: Mutex<Sender<Msg>>,
    /// Games to ask about, the first one on screen now.
    offers: Mutex<VecDeque<Offer>>,
    /// The area being chosen, while the overlay is open.
    area: Mutex<Option<Area>>,
    /// The profile the window should open on.
    goto: Mutex<Option<String>>,
    pub zones: zones::Zones,
}
#[derive(serde::Serialize, Clone)]
struct Area { rect: Option<Rect>, screens: Vec<Screen>, others: Vec<Rect>, name: String }

impl App { fn send(&self, m: Msg) { let _ = self.tx.lock().unwrap().send(m); } }

#[derive(serde::Serialize)]
struct Snapshot { config: Config, status: Status, zones: zones_sys::service::Status, autostart: bool, admin: bool, steam: bool, version: &'static str, goto: Option<String> }

#[tauri::command]
fn snapshot(app: State<App>) -> Snapshot {
    Snapshot { config: app.shared.config.lock().unwrap().clone(), status: app.shared.status.lock().unwrap().clone(), zones: app.zones.shared.status.lock().unwrap().clone(), autostart: win::autostart(), admin: win::is_admin(), steam: !win::steam_folders().is_empty(), version: env!("CARGO_PKG_VERSION"), goto: app.goto.lock().unwrap().take() }
}
/// Every change to the settings goes through here.
pub(crate) fn keep(app: &App, handle: &AppHandle, mut config: Config, always: bool) -> Result<Config, String> {
    config.tidy();
    let theme = {
        let mut c = app.shared.config.lock().unwrap();
        app.shared.back_up(always);
        app.shared.save(&config)?;
        let changed = c.settings.theme != config.settings.theme;
        *c = config.clone();
        changed
    };
    apply_pin(handle, config.settings.pinned);
    if theme { apply_theme(handle, &config.settings.theme); }
    app.send(Msg::Config);
    app.zones.take(&config);
    tray::refresh();
    Ok(config)
}
#[tauri::command]
fn save(app: State<App>, handle: AppHandle, window: WebviewWindow, config: Config) -> Result<Config, String> {
    let c = keep(&app, &handle, config, false)?;
    // Drawn on the screen itself: the main window has to hear about it.
    if window.label() != "main" { let _ = handle.emit_to("main", "config", &c); }
    Ok(c)
}

fn new_id() -> String { format!("p{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros())) }
/// Makes a profile for a program, or finds the one it already has.
/// `now`: also use it on what's open already, instead of letting the user set it up first.
fn make(app: &App, handle: &AppHandle, program: Program, game: bool, now: bool) -> Result<String, String> {
    let mut c = app.shared.config.lock().unwrap().clone();
    if let Some(p) = c.profiles.iter().find(|p| p.matching.by == By::Exe && fits(&p.matching, &Seen { exe: program.exe.clone(), ..Default::default() })) { return Ok(p.id.clone()); }
    if !now { app.send(Msg::NotYet(program.exe.clone())); }
    let id = new_id();
    let name = program.name.clone();
    c.settings.ignored.retain(|a| a.exe != program.exe);
    c.profiles.push(c.make(id.clone(), &name, program, game));
    let c = keep(app, handle, c, false)?;
    let _ = handle.emit("config", c);
    Ok(id)
}
#[tauri::command]
async fn make_profile(app: State<'_, App>, handle: AppHandle, window: Option<isize>, program: Option<Program>) -> Result<String, String> {
    let open = window.and_then(|w| app.shared.status.lock().unwrap().windows.iter().find(|o| o.id == w).cloned());
    match (open, program) {
        (Some(o), _) => make(&app, &handle, engine::app_of(&Seen { exe: o.exe, path: o.path, title: o.title, class: String::new() }), o.game, false),
        (None, Some(p)) => make(&app, &handle, p, false, false),
        _ => Err("That window has closed".into()),
    }
}
#[tauri::command]
fn act(app: State<App>, what: String, window: Option<isize>, profile: Option<String>) {
    match (what.as_str(), window, profile) {
        ("apply", Some(w), _) => app.send(Msg::Apply(w)),
        ("restore", Some(w), _) => app.send(Msg::Restore(w)),
        ("apply", _, Some(p)) => app.send(Msg::ApplyProfile(p)),
        ("restore", _, Some(p)) => app.send(Msg::RestoreProfile(p)),
        _ => {}
    }
}
/// Puts what's open of a profile in a zone.
#[tauri::command]
fn to_zone(app: State<App>, profile: String, layout: String, zone: usize, screen: String) { app.send(Msg::ToZone(profile, zones_sys::bar::Spot { layout, zone, screen, normal: None, asked: true })); }
#[tauri::command]
async fn icon(path: String) -> Option<String> { win::icon(&path, 64) }
#[tauri::command]
async fn browse() -> Option<Program> {
    let path = rfd::FileDialog::new().add_filter("Programs", &["exe"]).pick_file()?.display().to_string();
    Some(win::app(&path, ""))
}
#[derive(serde::Serialize)]
struct Hits { trouble: Option<String>, windows: Vec<isize> }
/// Which open windows a match would catch.
#[tauri::command]
fn try_match(app: State<App>, matching: Match) -> Hits {
    let trouble = matches!(matching.by, By::TitlePattern | By::PathPattern).then(|| pattern(&matching.text).err()).flatten();
    let windows = app.shared.status.lock().unwrap().windows.iter().filter(|w| fits(&matching, &Seen { exe: w.exe.clone(), path: w.path.clone(), title: w.title.clone(), class: String::new() })).map(|w| w.id).collect();
    Hits { trouble, windows }
}

// ---------------------------------------------------------------- choosing an area on screen

/// One see-through window per screen, so each can have its own scale.
#[tauri::command]
async fn pick_area(app: State<'_, App>, handle: AppHandle, rect: Option<Rect>, name: String) -> Result<(), String> {
    if app.area.lock().unwrap().is_some() { return Ok(()); }
    let screens = window::screens();
    let own = handle.get_webview_window("main");
    if let Some(m) = &own { let _ = m.hide(); }
    let others = window::all().into_iter().filter(|w| !w.minimized).map(|w| w.rect).collect();
    *app.area.lock().unwrap() = Some(Area { rect, screens: screens.clone(), others, name });
    for (n, _) in screens.iter().enumerate() {
        let made = WebviewWindowBuilder::new(&handle, format!("area-{n}"), WebviewUrl::default())
            .title("Edgeless").decorations(false).shadow(false).transparent(true).resizable(false).skip_taskbar(true).always_on_top(true).visible(false).focused(false).build();
        if let Err(e) = made { close_area(&handle, None); return Err(e.to_string()); }
    }
    Ok(())
}
#[tauri::command]
fn area_start(app: State<App>, window: WebviewWindow) -> Option<(Area, usize)> {
    let a = app.area.lock().unwrap().clone()?;
    let n: usize = window.label().strip_prefix("area-")?.parse().ok()?;
    window::cover(id_of(&window)?, a.screens.get(n)?.rect);
    Some((a, n))
}
/// Drawn and ready. The keyboard goes to the screen the area is on.
#[tauri::command]
fn area_show(app: State<App>, window: WebviewWindow) {
    let Some(a) = app.area.lock().unwrap().clone() else { return };
    let Some((id, me)) = id_of(&window).zip(window.label().strip_prefix("area-").and_then(|n| n.parse::<usize>().ok())) else { return };
    let _ = window.show();
    if let Some(s) = a.screens.get(me) { window::cover(id, s.rect); }
    let main = a.rect.and_then(|r| edgeless_core::geometry::screen_of(&a.screens, &r).map(|s| s.number)).or(a.screens.iter().find(|s| s.primary).map(|s| s.number)).unwrap_or(1);
    if main == me + 1 { let _ = window.set_focus(); }
}
#[tauri::command]
fn area_move(app: State<App>, handle: AppHandle, window: WebviewWindow, rect: Option<Rect>) {
    if let Some(a) = app.area.lock().unwrap().as_mut() { a.rect = rect; }
    let _ = handle.emit("area", (window.label(), rect));
}
#[tauri::command]
fn area_done(handle: AppHandle, rect: Option<Rect>) { close_area(&handle, rect); }
fn close_area(handle: &AppHandle, rect: Option<Rect>) {
    let Some(a) = handle.state::<App>().area.lock().unwrap().take() else { return };
    for n in 0..a.screens.len() { if let Some(w) = handle.get_webview_window(&format!("area-{n}")) { let _ = w.destroy(); } }
    if let Some(m) = handle.get_webview_window("main") { let _ = m.show(); let _ = m.set_focus(); }
    let _ = handle.emit("area-picked", rect);
}
pub(crate) fn id_of(w: &WebviewWindow) -> Option<isize> { w.hwnd().ok().map(|h| h.0 as isize) }

// ---------------------------------------------------------------- the note about a new game

fn next_offer(handle: &AppHandle) {
    let app = handle.state::<App>();
    if handle.get_webview_window("offer").is_some() || app.offers.lock().unwrap().is_empty() { return; }
    let h = handle.clone();
    std::thread::spawn(move || {
        let _ = WebviewWindowBuilder::new(&h, "offer", WebviewUrl::default()).title("Edgeless").inner_size(OFFER.0, OFFER.1)
            .decorations(false).shadow(false).transparent(true).resizable(false).skip_taskbar(true).always_on_top(true).visible(false).focused(false).build();
    });
}
const OFFER: (f64, f64) = (404.0, 176.0);
#[tauri::command]
fn offer_start(app: State<App>) -> Option<(Offer, Settings)> { app.offers.lock().unwrap().front().cloned().map(|o| (o, app.shared.config.lock().unwrap().settings.clone())) }
#[tauri::command]
fn offer_show(app: State<App>, window: WebviewWindow) {
    let Some((o, id)) = app.offers.lock().unwrap().front().cloned().zip(id_of(&window)) else { return };
    let screens = window::screens();
    let at = window::place(o.id).and_then(|r| edgeless_core::geometry::screen_of(&screens, &r).cloned()).or_else(|| screens.iter().find(|s| s.primary).cloned());
    let Some(s) = at else { return };
    let scale = window.available_monitors().ok().and_then(|m| m.into_iter().find(|m| m.position().x == s.rect.x && m.position().y == s.rect.y)).map_or(1.0, |m| m.scale_factor());
    let (w, h) = ((OFFER.0 * scale).round() as i32, (OFFER.1 * scale).round() as i32);
    window::cover(id, Rect::new(s.work.right() - w, s.work.bottom() - h, w, h));
    window::show_quietly(id);
}
#[tauri::command]
async fn offer_answer(app: State<'_, App>, handle: AppHandle, window: WebviewWindow, what: String) -> Result<(), String> {
    let Some(o) = app.offers.lock().unwrap().pop_front() else { return Ok(()) };
    let _ = window.destroy();
    match what.as_str() {
        "go" => { make(&app, &handle, o.app, true, true)?; }
        "set" => {
            let id = make(&app, &handle, o.app, true, false)?;
            *app.goto.lock().unwrap() = Some(id.clone());
            let _ = handle.emit("goto", id);
            show(&handle);
        }
        "never" => {
            let mut c = app.shared.config.lock().unwrap().clone();
            if !c.settings.ignored.iter().any(|a| a.exe == o.app.exe) { c.settings.ignored.push(o.app); }
            let c = keep(&app, &handle, c, false)?;
            let _ = handle.emit("config", c);
        }
        _ => {}
    }
    let h = handle.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(400)); next_offer(&h); });
    Ok(())
}

// ---------------------------------------------------------------- backups

#[derive(serde::Serialize)]
struct Earlier { file: String, profiles: usize }
#[tauri::command]
fn backups(app: State<App>) -> Vec<Earlier> {
    app.shared.backups().into_iter().filter_map(|b| app.shared.read_backup(&b).ok().map(|c| Earlier { profiles: c.profiles.len(), file: b })).collect()
}
#[tauri::command]
fn restore(app: State<App>, handle: AppHandle, file: String) -> Result<Config, String> { let c = app.shared.read_backup(&file)?.keep_zones(&app.shared.config.lock().unwrap()); keep(&app, &handle, c, true) }
/// Everything, or one profile.
#[tauri::command]
async fn export_file(app: State<'_, App>, profile: Option<String>) -> Result<bool, String> {
    let c = app.shared.config.lock().unwrap().clone();
    // A file with one profile has to work without the saved areas of this PC.
    let one = profile.and_then(|p| c.profile(&p).map(|p| c.settle(p, &app.zones.spots())));
    let name = match &one { Some(p) => format!("{} (Edgeless profile).json", p.name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "")), None => format!("Edgeless backup {}.json", &win::stamp()[..10]) };
    let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter("Edgeless file", &["json"]).save_file() else { return Ok(false) };
    let settings = one.is_none().then(|| c.settings.clone());
    let zones = one.is_none().then(|| c.zones.clone());
    let areas = if one.is_none() { c.areas } else { vec![] };
    let profiles = one.map_or(c.profiles, |p| vec![p]);
    let covers = profiles.iter().filter_map(|p| Some((p.id.clone(), art::kept(&app, &p.id)?))).collect();
    let text = serde_json::to_string_pretty(&Backup { edgeless: 1, profiles, areas, settings, zones, covers }).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map(|_| true).map_err(|e| e.to_string())
}
#[derive(serde::Serialize)]
struct Imported { config: Config, whole: bool, count: usize }
#[tauri::command]
async fn import_file(app: State<'_, App>, handle: AppHandle) -> Result<Option<Imported>, String> {
    let Some(path) = rfd::FileDialog::new().add_filter("Edgeless file", &["json"]).pick_file() else { return Ok(None) };
    let b = Backup::read(&std::fs::read_to_string(path).map_err(|_| "Couldn’t read that file".to_string())?)?;
    let (whole, count) = (b.settings.is_some(), b.profiles.len());
    let (c, covers) = b.merge(&app.shared.config.lock().unwrap().clone());
    for (id, d) in covers { art::bring(&app, &id, &d); }
    Ok(Some(Imported { config: keep(&app, &handle, c, true)?, whole, count }))
}

// ---------------------------------------------------------------- the app itself

#[tauri::command]
fn set_autostart(on: bool) -> Result<bool, String> { win::set_autostart(on)?; Ok(win::autostart()) }
#[tauri::command]
fn accent() -> Vec<String> { win::accent() }
#[tauri::command]
fn restart_admin(handle: AppHandle) -> bool { let ok = win::start_as_admin("--takeover"); if ok { quit_now(&handle); } ok }

/// The close button: to the tray, or all the way out, whichever the user chose.
fn close_main(app: &AppHandle) {
    let stay = app.state::<App>().shared.config.lock().unwrap().settings.close_to_tray;
    if stay { zones::watched(None); }
    if !stay { quit_now(app); } else if let Some(w) = app.get_webview_window("main") { let _ = w.destroy(); }
}
#[tauri::command]
fn close_window(handle: AppHandle) { close_main(&handle); }

/// Disappears at once, then finishes in the background.
pub(crate) fn quit_now(app: &AppHandle) {
    let (tx, rx) = channel();
    let (gone, cleared) = channel::<()>();
    app.state::<App>().send(Msg::Quit(tx));
    let done = app.state::<App>().zones.quit();
    // Leaves even when a window of ours is stuck and can't be hidden.
    std::thread::spawn(move || { let _ = rx.recv_timeout(Duration::from_secs(4)); let _ = done.recv_timeout(Duration::from_secs(2)); let _ = cleared.recv_timeout(Duration::from_secs(1)); win::end(); });
    let app = app.clone();
    let clear = move || {
        for w in app.webview_windows().values() { let _ = w.hide(); }
        if let Some(t) = app.tray_by_id("tray") { let _ = t.set_visible(false); }
        let _ = gone.send(());
    };
    std::thread::spawn(clear);
}
/// Keeps our window above everything, or lets it go.
fn apply_pin(app: &AppHandle, on: bool) {
    let Some(w) = app.get_webview_window("main") else { return };
    if w.is_always_on_top().unwrap_or(false) != on { let _ = w.set_always_on_top(on); }
    window::pin(on.then(|| id_of(&w)).flatten());
}
fn theme_of(t: &str) -> Option<tauri::Theme> { match t { "light" => Some(tauri::Theme::Light), "dark" => Some(tauri::Theme::Dark), _ => None } }
fn apply_theme(app: &AppHandle, t: &str) { if let Some(w) = app.get_webview_window("main") { let _ = w.set_theme(theme_of(t)); } }

/// The window is created when needed and thrown away when closed, so only the small background
/// part stays in memory while you play.
pub(crate) fn show(app: &AppHandle) {
    if app.state::<App>().area.lock().unwrap().is_some() || app.state::<App>().zones.drawing() { return; }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let theme = app.state::<App>().shared.config.lock().unwrap().settings.theme.clone();
        let (mut w, mut h) = (1716.0, 1040.0);
        if let Some(m) = app.primary_monitor().ok().flatten() {
            let s = m.size().to_logical::<f64>(m.scale_factor());
            (w, h) = (f64::min(w, s.width - 40.0), f64::min(h, s.height - 90.0));
        }
        let _ = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .title("Edgeless").inner_size(w, h).min_inner_size(w.min(1060.0), h.min(640.0)).center().visible(false).decorations(false).shadow(true).theme(theme_of(&theme)).build();
    });
}
#[tauri::command]
fn ready(app: State<App>, handle: AppHandle, window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
    let on = app.shared.config.lock().unwrap().settings.pinned;
    apply_pin(&handle, on);
    zones::watched(id_of(&window));
}

/// If the settings file is damaged, falls back to the newest good backup.
fn load(dir: &std::path::Path) -> Config {
    let file = dir.join("config.json");
    let Ok(s) = std::fs::read_to_string(&file) else { return Config::default() };
    Config::parse(&s).unwrap_or_else(|_| {
        let _ = std::fs::copy(&file, dir.join("config-damaged.json"));
        let mut all: Vec<PathBuf> = std::fs::read_dir(dir.join("backups")).into_iter().flatten().flatten().map(|e| e.path()).collect();
        all.sort();
        all.iter().rev().find_map(|p| Config::parse(&std::fs::read_to_string(p).ok()?).ok()).unwrap_or_default()
    })
}

fn main() {
    let has = |x: &str| std::env::args().any(|a| a == x);
    if has("--takeover") {
        // Started again as administrator: the first one needs a moment to leave.
        for _ in 0..60 { if !win::already_running() { break; } std::thread::sleep(Duration::from_millis(100)); }
        std::thread::sleep(Duration::from_millis(500));
    } else if win::already_running() && (has("--hidden") || win::show_running()) {
        return;
    }
    let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("Edgeless");
    let first = !dir.join("config.json").exists();
    let config = load(&dir);
    // Asked once. After a no it simply starts without.
    if config.settings.run_as_admin && !win::is_admin() && !has("--elevated") && win::start_as_admin(if has("--hidden") { "--elevated --hidden" } else if has("--updated") { "--elevated --updated" } else { "--elevated" }) { return; }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .invoke_handler(tauri::generate_handler![
            snapshot, save, make_profile, act, icon, browse, try_match, pick_area, area_start, area_show, area_move, area_done, offer_start, offer_show, offer_answer, backups, restore, export_file, import_file,
            set_autostart, accent, restart_admin, close_window, ready, to_zone, zones::zone_act, zones::maximize, zones::program, zones::fancy_read, zones::fancy_file, zones::fancy_bring, zones::draw_open, zones::draw_start, zones::draw_show, zones::draw_done, update::update_check, update::update_install, update::update_pending, update::update_dismiss, art::art, art::art_find, art::art_put, art::art_search, art::art_fetch, art::art_file, art::art_settings, art::art_key_page
        ])
        .setup(move |app| {
            art::lock_old_key(&dir);
            let mut config = config.clone();
            // A new installation has nothing to catch up on.
            if first { config.settings.seen_version = env!("CARGO_PKG_VERSION").into(); }
            // Someone who used the separate Zones app before finds everything from there here.
            if config.zones.layouts.is_empty() { if let Some(z) = zones::from_old_app() { config.zones = z; } }
            zones_sys::engine::spoken_for(config.spoken_for());
            let shared = Arc::new(Shared { config: Mutex::new(config), status: Mutex::new(Status::default()), dir });
            let _ = shared.save(&shared.config.lock().unwrap());

            let zones = zones::Zones::start(app.handle(), &shared);
            let handle = app.handle().clone();
            let (tray_status, s2) = (handle.clone(), shared.clone());
            let (wait_tx, wait) = channel::<()>();
            let tx = engine::start(shared.clone(), move |o| {
                let _ = wait.recv_timeout(Duration::from_secs(5)); // until the state below is in place
                match o {
                    Out::Status => {
                        let s = s2.status.lock().unwrap().clone();
                        let on = s.windows.iter().filter(|w| w.on).count();
                        if let Some(t) = tray_status.tray_by_id("tray") { let _ = t.set_tooltip(Some(match on { 0 => "Edgeless".to_string(), 1 => format!("Edgeless: {}", s.windows.iter().find(|w| w.on).unwrap().title), n => format!("Edgeless: {n} borderless windows") })); }
                        let _ = tray_status.emit("status", s);
                    }
                    Out::Offer(o) => { tray_status.state::<App>().offers.lock().unwrap().push_back(o); next_offer(&tray_status); }
                    Out::Say(t) => { show(&tray_status); let _ = tray_status.emit("say", t); }
                }
            });
            app.manage(App { shared, tx: Mutex::new(tx), offers: Mutex::default(), area: Mutex::new(None), goto: Mutex::new(None), zones });
            drop(wait_tx);
            let asked = app.handle().clone();
            win::when_asked(move |shown| if shown { show(&asked) } else { quit_now(&asked) });

            app.manage(update::News::default());
            tray::create(app)?;
            // Opening it again while it's in the tray shows the window, whatever this is set to.
            // After an update the user asked for, the window comes back whatever it's set to.
            let quiet = std::env::args().any(|a| a == "--hidden") || (app.state::<App>().shared.config.lock().unwrap().settings.open_in_tray && !std::env::args().any(|a| a == "--takeover" || a == "--updated"));
            if first || !quiet { show(app.handle()); }
            update::watch(app.handle());
            Ok(())
        })
        // Alt+F4, or Close on the taskbar. On the overlay it's the same as Cancel.
        .on_window_event(|w, e| if let tauri::WindowEvent::CloseRequested { api, .. } = e {
            if w.label() == "draw" { api.prevent_close(); zones::close_draw(w.app_handle()); }
            if w.label().starts_with("area-") { close_area(w.app_handle(), None); }
            if w.label() == "main" { api.prevent_close(); close_main(w.app_handle()); }
        })
        .build(tauri::generate_context!())
        .expect("Edgeless couldn't start")
        .run(|_, e| if let tauri::RunEvent::ExitRequested { api, code, .. } = e {
            if code.is_none() { api.prevent_exit(); } // closing the window keeps the tray running
        });
}
