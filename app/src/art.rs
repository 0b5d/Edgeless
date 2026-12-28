//! Cover pictures: finding them, fetching them and keeping them.
//!
//! Kept apart from the profiles, in the `art` folder next to the settings. Nothing here runs
//! unless the window is open, and nothing goes online except to Steam and SteamGridDB, and only
//! with the name or number of a game.
use crate::App;
use edgeless_sys::{engine::write_file, win};
use base64::Engine as _;
use edgeless_core::{art::{self, Cover}, games, model::Profile};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex, time::{SystemTime, UNIX_EPOCH}};
use tauri::State;

#[derive(Serialize, Deserialize, Clone, Default)]
struct Item {
    /// "auto": found by itself, "user": picked by hand, "none": the user wants no picture,
    /// "miss": looked and found nothing.
    by: String,
    /// What the search went by, so a change of app or settings starts a new one.
    #[serde(default)]
    sig: String,
    #[serde(default)]
    at: u64,
}
#[derive(Serialize, Deserialize, Clone)]
struct Index {
    #[serde(default = "yes")]
    online: bool,
    /// In memory it's the key itself. On disk it's locked to this Windows account.
    #[serde(default, with = "locked")]
    key: String,
    #[serde(default)]
    items: BTreeMap<String, Item>,
}
fn yes() -> bool { true }
impl Default for Index {
    fn default() -> Self { Index { online: true, key: String::new(), items: BTreeMap::new() } }
}

mod locked {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use edgeless_sys::win;
    use serde::{ser::Error as _, Deserialize as _, Deserializer, Serializer};
    const MARK: &str = "dpapi:";
    pub fn serialize<S: Serializer>(key: &str, s: S) -> Result<S::Ok, S::Error> {
        if key.is_empty() { return s.serialize_str(""); }
        let b = win::protect(key.as_bytes()).ok_or_else(|| S::Error::custom("Windows couldn't encrypt the key"))?;
        s.serialize_str(&format!("{MARK}{}", STANDARD.encode(b)))
    }
    /// A key without the mark was saved by an older version, and is locked at the next write.
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<String, D::Error> {
        let t = String::deserialize(d)?;
        let Some(b) = t.strip_prefix(MARK) else { return Ok(t) };
        Ok(STANDARD.decode(b).ok().and_then(|b| win::unprotect(&b)).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default())
    }
}
/// Locks a key an older version left readable, as soon as Edgeless starts.
pub fn lock_old_key(dir: &std::path::Path) {
    let file = dir.join("art").join("index.json");
    let Ok(text) = std::fs::read_to_string(&file) else { return };
    let Ok(i) = serde_json::from_str::<Index>(&text) else { return };
    if i.key.is_empty() || text.contains("\"dpapi:") { return; }
    if let Ok(t) = serde_json::to_string_pretty(&i) { let _ = write_file(&file, &t); }
}

static LOCK: Mutex<()> = Mutex::new(());
fn dir(app: &App) -> PathBuf { app.shared.dir.join("art") }
fn read(app: &App) -> Index {
    std::fs::read_to_string(dir(app).join("index.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
fn change<T>(app: &App, f: impl FnOnce(&mut Index) -> T) -> Result<T, String> {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut i = read(app);
    let r = f(&mut i);
    write_file(&dir(app).join("index.json"), &serde_json::to_string_pretty(&i).map_err(|e| e.to_string())?)?;
    Ok(r)
}
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// Profile ids become file names, so only plain ones do.
fn file(app: &App, id: &str) -> Option<PathBuf> {
    (!id.is_empty() && id.len() < 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then(|| dir(app).join(format!("{id}.img")))
}
fn data(b: &[u8]) -> Option<String> {
    Some(format!("data:{};base64,{}", art::kind(b)?, base64::engine::general_purpose::STANDARD.encode(b)))
}
fn read_picture(p: &std::path::Path) -> Option<String> {
    if std::fs::metadata(p).ok()?.len() > 40_000_000 { return None; }
    data(&std::fs::read(p).ok()?)
}
#[derive(Serialize)]
pub struct Picture { by: String, data: Option<String> }
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Art { online: bool, has_key: bool, items: BTreeMap<String, Picture> }

/// What a search for this profile goes by.
fn sig(p: &Profile, i: &Index) -> String {
    let a = p.app.clone().unwrap_or_default();
    format!("{}|{}|{} {} {} {}", a.exe, a.name, p.name, p.game, i.online, !i.key.is_empty())
}
/// A profile's kept picture, for a backup file.
pub fn kept(app: &App, id: &str) -> Option<String> { read_picture(&file(app, id)?) }
/// Brings back a picture from a backup file.
pub fn bring(app: &App, id: &str, picture: &str) {
    let Some((f, b)) = file(app, id).zip(bytes(picture)) else { return };
    if std::fs::create_dir_all(dir(app)).and_then(|_| std::fs::write(&f, b)).is_ok() {
        let _ = change(app, |i| i.items.insert(id.into(), Item { by: "user".into(), sig: String::new(), at: now() }));
    }
}
fn bytes(d: &str) -> Option<Vec<u8>> {
    d.split_once("base64,").and_then(|(_, b)| base64::engine::general_purpose::STANDARD.decode(b).ok()).filter(|b| art::kind(b).is_some())
}

/// Every picture that's ready. Profiles left out still have to be looked up.
#[tauri::command]
pub async fn art(app: State<'_, App>) -> Result<Art, ()> {
    let i = read(&app);
    let profiles = app.shared.config.lock().unwrap().profiles.clone();
    let mut items = BTreeMap::new();
    for p in &profiles {
        let Some(it) = i.items.get(&p.id) else { continue };
        let old = it.sig != sig(p, &i);
        let stale = match it.by.as_str() { "auto" => old, "miss" => old || now().saturating_sub(it.at) > 7 * 86400, _ => false };
        if stale { continue; }
        let data = matches!(it.by.as_str(), "auto" | "user").then(|| file(&app, &p.id).and_then(|f| read_picture(&f))).flatten();
        if data.is_none() && matches!(it.by.as_str(), "auto" | "user") { continue; }
        items.insert(p.id.clone(), Picture { by: it.by.clone(), data });
    }
    // Pictures of profiles that are long gone. Their undo has passed by the next time this runs.
    let known: Vec<String> = profiles.iter().map(|p| p.id.clone()).collect();
    let gone: Vec<String> = i.items.iter().filter(|(k, v)| !known.contains(k) && now().saturating_sub(v.at) > 30 * 86400).map(|(k, _)| k.clone()).collect();
    if !gone.is_empty() {
        for g in &gone { if let Some(f) = file(&app, g) { let _ = std::fs::remove_file(f); } }
        let _ = change(&app, |i| i.items.retain(|k, _| !gone.contains(k)));
    }
    Ok(Art { online: i.online, has_key: !i.key.is_empty(), items })
}

fn get(url: &str, key: Option<&str>) -> Result<Vec<u8>, String> {
    if !art::allowed(url) { return Err("That address isn't one Edgeless gets pictures from".into()); }
    win::fetch(url, key)
}
fn text(url: &str, key: Option<&str>) -> Result<String, String> { get(url, key).map(|b| String::from_utf8_lossy(&b).into_owned()) }

/// Official covers of these Steam games, trying the address the store gives before the usual one.
fn official(ids: &[u64]) -> Vec<(u64, String)> {
    let known = text(&art::store_items(ids), None).map(|t| art::store_covers(&t)).unwrap_or_default();
    ids.iter().map(|i| known.iter().find(|k| k.0 == *i).cloned().unwrap_or_else(|| (*i, art::store_cover(*i)))).collect()
}

/// Looks for a profile's picture: Steam's copy on this PC, Steam's store, then SteamGridDB.
fn find(p: &Profile, i: &Index) -> Option<String> {
    let app = p.app.clone().unwrap_or_default();
    let places = win::game_places();
    let all = games::all(&places, &games::List::built_in(), &games::usual());
    // Whose folder is the program in? Failing that, an installed game of the same name.
    let mut home: Vec<_> = all.iter().filter(|g| !app.path.is_empty() && games::inside(&g.2.to_string_lossy(), &app.path)).collect();
    home.sort_by_key(|g| g.1.is_none());
    let game = home.first().copied().or_else(|| art::which(&all, &app.exe, &[&app.name, &p.name]));
    if let Some(d) = game.and_then(|g| read_picture(&art::on_disk(&places, g.1.as_ref()?)?)) { return Some(d); }
    // An ordinary app is never looked up online, so Notepad can't end up with the cover of a game
    // that happens to share its name.
    if !i.online || (game.is_none() && !p.game) { return None; }
    if let Some(id) = game.and_then(|g| g.1.as_ref()?.parse().ok()) {
        if let Some(d) = data(&get(&official(&[id]).first()?.1, None).ok()?) { return Some(d); }
    }
    let plain = p.name.split(['(', '[']).next().unwrap_or("").trim().to_string();
    let mut names: Vec<String> = vec![];
    for n in [game.map(|g| g.0.clone()).unwrap_or_default(), p.name.clone(), plain, app.name.clone()] {
        if games::key(&n).len() > 1 && !names.iter().any(|x| games::key(x) == games::key(&n)) { names.push(n); }
    }
    for name in &names {
        let store = || {
            let id = art::exact(&art::store_found(&text(&art::store_search(name), None).ok()?), name)?;
            data(&get(&official(&[id]).first()?.1, None).ok()?)
        };
        if let Some(d) = store() { return Some(d); }
        if i.key.is_empty() { continue; }
        let grid = || {
            let id = art::exact(&art::grid_found(&text(&art::grid_search(name), Some(&i.key)).ok()?), name)?;
            art::grid_covers(&text(&art::grid_covers_url(id), Some(&i.key)).ok()?, name).into_iter().find_map(|c| data(&get(&c.url, None).ok()?))
        };
        if let Some(d) = grid() { return Some(d); }
    }
    None
}

/// Finds a picture for a profile. The window makes it small and hands it back to be kept.
#[tauri::command]
pub async fn art_find(app: State<'_, App>, id: String) -> Result<Option<String>, String> {
    let i = read(&app);
    let Some(p) = app.shared.config.lock().unwrap().profile(&id).cloned() else { return Ok(None) };
    let s = sig(&p, &i);
    let found = find(&p, &i);
    let by = if found.is_some() { "auto" } else { "miss" };
    change(&app, |x| x.items.insert(id, Item { by: by.into(), sig: s, at: now() }))?;
    Ok(found)
}

/// Keeps a picture. `by` is "auto" for one Edgeless found, "user" for one picked by hand, and
/// "none" or "again" (look it up again) come without one.
#[tauri::command]
pub async fn art_put(app: State<'_, App>, id: String, by: String, picture: Option<String>) -> Result<(), String> {
    let f = file(&app, &id).ok_or("That profile can't have a picture")?;
    match picture {
        Some(d) => {
            let b = bytes(&d).ok_or("That isn't a picture")?;
            std::fs::create_dir_all(dir(&app)).and_then(|_| std::fs::write(&f, b)).map_err(|e| e.to_string())?;
        }
        None => { let _ = std::fs::remove_file(&f); }
    }
    change(&app, |i| match by.as_str() {
        "again" => { i.items.remove(&id); }
        // `art_find` already noted what this one was found by.
        "auto" => {}
        _ => { i.items.insert(id, Item { by, sig: String::new(), at: now() }); }
    })
}

#[derive(Serialize)]
pub struct Covers { covers: Vec<Cover>, trouble: Option<String> }

/// Covers to choose from: official ones first, then SteamGridDB's if there's a key.
#[tauri::command]
pub async fn art_search(app: State<'_, App>, term: String) -> Result<Covers, ()> {
    let i = read(&app);
    let mut out = Covers { covers: vec![], trouble: None };
    if term.trim().is_empty() || !i.online { return Ok(out); }
    match text(&art::store_search(&term), None) {
        Ok(t) => {
            let mut found = art::store_found(&t);
            found.sort_by_key(|f| games::key(&f.1) != games::key(&term)); // the exact one first
            found.truncate(4);
            let ids: Vec<u64> = found.iter().map(|f| f.0).collect();
            if !ids.is_empty() {
                out.covers.extend(official(&ids).into_iter().zip(&found).map(|((_, url), f)| Cover { thumb: url.clone(), url, game: f.1.clone(), by: String::new() }));
            }
        }
        Err(e) => out.trouble = Some(e),
    }
    if !i.key.is_empty() {
        let got = text(&art::grid_search(&term), Some(&i.key)).map(|t| {
            let mut g = art::grid_found(&t);
            g.sort_by_key(|f| games::key(&f.1) != games::key(&term));
            for (id, name) in g.into_iter().take(2) {
                if let Ok(t) = text(&art::grid_covers_url(id), Some(&i.key)) { out.covers.extend(art::grid_covers(&t, &name).into_iter().take(40)); }
            }
        });
        if let Err(e) = got { out.trouble = Some(if e.contains("401") { "SteamGridDB doesn’t accept your key any more. You can enter a new one in Settings.".into() } else { e }); }
    }
    Ok(out)
}
#[tauri::command]
pub async fn art_fetch(url: String) -> Result<String, String> { data(&get(&url, None)?).ok_or("That isn't a picture Edgeless can show".into()) }
#[tauri::command]
pub async fn art_file() -> Result<Option<String>, String> {
    let Some(p) = rfd::FileDialog::new().add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "gif", "bmp"]).pick_file() else { return Ok(None) };
    read_picture(&p).map(Some).ok_or("That isn't a picture Edgeless can show".into())
}
/// Going online for pictures, and the user's own SteamGridDB key. A new key is tried out first.
#[tauri::command]
pub async fn art_settings(app: State<'_, App>, online: Option<bool>, key: Option<String>) -> Result<(), String> {
    let key = key.map(|k| k.trim().to_string());
    if let Some(k) = key.as_ref().filter(|k| !k.is_empty()) {
        if !k.chars().all(|c| c.is_ascii_alphanumeric()) { return Err("That doesn’t look like a SteamGridDB key".into()); }
        text(&art::grid_search("Portal"), Some(k)).map_err(|e| if e.contains("401") { "SteamGridDB doesn’t recognise that key".to_string() } else { format!("Couldn’t check the key: {e}") })?;
    }
    change(&app, |i| {
        if let Some(o) = online { i.online = o; }
        if let Some(k) = key { i.key = k; }
    })
}
#[tauri::command]
pub fn art_key_page() { let _ = win::open("https://www.steamgriddb.com/profile/preferences/api"); }

