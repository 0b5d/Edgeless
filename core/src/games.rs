//! Where games are installed, from the stores' own records and the folders they use.
//!
//! Only reads those records and folder names on disk. The list of game names comes from
//! areweanticheatyet.com (MIT licence) and helps to spot games installed outside a store's folder.
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Where launchers put games. `*\` is any folder on any drive, `?:\` the top of any drive.
pub const FOLDERS: [(&str, &str); 13] = [
    ("Steam", r"*\steamapps\common\"),
    ("Epic Games", r"*\Epic Games\"),
    ("EA", r"*\EA Games\"),
    ("EA (Origin)", r"*\Origin Games\"),
    ("Riot Games", r"*\Riot Games\"),
    ("Ubisoft", r"*\Ubisoft Game Launcher\games\"),
    ("Rockstar Games", r"*\Rockstar Games\"),
    ("Xbox", r"*\XboxGames\"),
    ("GOG Galaxy", r"*\GOG Galaxy\Games\"),
    ("GOG", r"*\GOG Games\"),
    ("HoYoPlay", r"*\HoYoPlay\games\"),
    ("Games folder", r"?:\Games\"),
    ("Xbox (older)", r"*\ModifiableWindowsApps\"),
];
pub fn usual() -> Vec<String> {
    FOLDERS.iter().map(|f| f.1.to_string()).collect()
}
fn norm(p: &str) -> String {
    p.trim_start_matches(r"\\?\").replace('/', "\\").to_lowercase()
}
/// Is `path` somewhere in the folder `rule`?
pub fn inside(rule: &str, path: &str) -> bool {
    let (mut r, p) = (norm(rule.trim()), norm(path));
    if !r.ends_with('\\') {
        r.push('\\');
    }
    match (r.strip_prefix('*'), r.strip_prefix('?')) {
        (Some(r), _) => r.len() > 1 && p.contains(r),
        (_, Some(r)) => r.len() > 2 && p.get(1..).is_some_and(|p| p.starts_with(r)),
        _ => r.len() > 1 && p.starts_with(&r),
    }
}

const BUILT_IN: &str = include_str!("../data/games.json");

#[derive(Deserialize)]
struct Stores {
    #[serde(default)]
    steam: Option<serde_json::Value>,
}
#[derive(Deserialize)]
struct Entry {
    name: String,
    #[serde(default)]
    anticheats: Vec<String>,
    #[serde(default, rename = "storeIds")]
    stores: Option<Stores>,
}

#[derive(Default)]
pub struct List {
    steam: HashMap<String, String>,
    name: HashMap<String, String>,
    pub len: usize,
}
impl List {
    /// Reads the site's games.json. Refuses anything that clearly isn't it.
    pub fn read(json: &str) -> Result<List, String> {
        let all: Vec<Entry> = serde_json::from_str(json).map_err(|_| "That isn't the game list")?;
        let mut l = List::default();
        for e in all.into_iter().filter(|e| !e.anticheats.is_empty()) {
            let why = e.anticheats.join(", ");
            if let Some(id) = e.stores.and_then(|s| s.steam).map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).filter(|s| s != "null") {
                l.steam.insert(id, why.clone());
            }
            l.name.entry(key(&e.name)).or_insert(why);
            l.len += 1;
        }
        if l.len < 100 { Err("That isn't the game list".into()) } else { Ok(l) }
    }
    pub fn built_in() -> List {
        List::read(BUILT_IN).unwrap_or_default()
    }
}

/// A name boiled down for comparing: "Battlefield™ 6" and "Battlefield 6" are the same.
pub fn key(name: &str) -> String {
    name.replace(['™', '®', '©'], "").chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Where to look. Missing places are fine.
#[derive(Default)]
pub struct Places {
    /// Drives, as "C:\\".
    pub roots: Vec<PathBuf>,
    pub steam: Vec<PathBuf>,
    /// Epic's folder of .item records.
    pub epic: Option<PathBuf>,
    /// Installed programs as (name, publisher, folder).
    pub installed: Vec<(String, String, PathBuf)>,
}

/// Values of `"key" "value"` lines in Valve's text files.
fn vdf(text: &str, want: &str) -> Vec<String> {
    text.lines().filter_map(|l| {
        let mut p = l.split('"').skip(1).step_by(2);
        (p.next()?.eq_ignore_ascii_case(want)).then(|| p.next().map(|v| v.replace("\\\\", "\\"))).flatten()
    }).collect()
}

/// Folders on this PC that a rule stands for.
fn places_of(rule: &str, roots: &[PathBuf]) -> Vec<PathBuf> {
    let tail = |t: &str| t.trim_matches('\\').split('\\').collect::<PathBuf>();
    if let Some(t) = rule.strip_prefix(r"*\") {
        const IN: [&str; 5] = ["", "Program Files", "Program Files (x86)", "Program Files (x86)/Ubisoft", "Games"];
        return roots.iter().flat_map(|r| IN.map(|i| r.join(i).join(tail(t)))).collect();
    }
    if let Some(t) = rule.strip_prefix(r"?:\") {
        return roots.iter().map(|r| r.join(tail(t))).collect();
    }
    vec![rule.into()]
}

/// Parts of launchers that sit next to the games.
const NOT_GAMES: [&str; 14] = [
    "launcher", "directxredist", "riot client", "social club", "steamworks shared", "epic online services", "steam controller configs", "battle.net", "content", "gamesave", "metadata", "redist", "_commonredist", "steamvr",
];

/// Games found by their store's records, wherever they are. Quick: opens no game folders.
fn recorded(places: &Places, list: &List) -> Vec<(String, Option<String>, PathBuf)> {
    let mut games = vec![];
    for root in &places.steam {
        let mut libs = vec![root.clone()];
        for f in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            libs.extend(std::fs::read_to_string(root.join(f)).map(|t| vdf(&t, "path")).unwrap_or_default().into_iter().map(PathBuf::from));
        }
        for lib in libs {
            let apps = lib.join("steamapps");
            for e in std::fs::read_dir(&apps).into_iter().flatten().flatten() {
                if e.path().extension().is_none_or(|x| x != "acf") {
                    continue;
                }
                let Ok(t) = std::fs::read_to_string(e.path()) else { continue };
                let one = |k| vdf(&t, k).into_iter().next();
                if let (Some(id), Some(name), Some(dir)) = (one("appid"), one("name"), one("installdir")) {
                    games.push((name, Some(id), apps.join("common").join(dir)));
                }
            }
        }
    }
    for e in places.epic.iter().flat_map(std::fs::read_dir).flatten().flatten() {
        let Some(v) = std::fs::read_to_string(e.path()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
        if let (Some(n), Some(d)) = (v["DisplayName"].as_str(), v["InstallLocation"].as_str()) {
            games.push((n.into(), None, d.into()));
        }
    }
    // Ordinary installs: only what the list knows, or what comes from Battle.net, which has no
    // folder of its own.
    for (name, by, dir) in &places.installed {
        let by = by.to_lowercase();
        if list.name.contains_key(&key(name)) || by.contains("blizzard") || by.contains("activision") {
            games.push((name.clone(), None, dir.clone()));
        }
    }
    // A record pointing at a whole drive or at Program Files would cover far too much.
    games.retain(|(n, _, d)| {
        let last = d.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        !NOT_GAMES.contains(&n.to_lowercase().as_str()) && !["", "program files", "program files (x86)", "windows", "users", "programdata"].contains(&last.as_str()) && d.is_dir()
    });
    games
}

/// Installed games that none of the rules cover. These are told apart by folder.
pub fn elsewhere(places: &Places, list: &List, rules: &[String]) -> Vec<String> {
    let mut out: Vec<String> = recorded(places, list).into_iter().map(|g| shown(&g.2)).filter(|d| !rules.iter().any(|r| inside(r, &format!("{d}\\")))).collect();
    out.sort();
    out.dedup();
    out
}
fn shown(dir: &Path) -> String {
    dir.to_string_lossy().trim_end_matches(['\\', '/']).to_string()
}

/// Every game on the PC as (name, Steam number, folder), from the stores' records and from the
/// folders the rules stand for.
pub fn all(places: &Places, list: &List, rules: &[String]) -> Vec<(String, Option<String>, PathBuf)> {
    let mut games = recorded(places, list);
    let bases: Vec<PathBuf> = rules.iter().filter(|r| !r.to_lowercase().contains("steamapps")).flat_map(|r| places_of(r, &places.roots)).collect();
    for b in &bases {
        for e in std::fs::read_dir(b).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
            let name = e.file_name().to_string_lossy().into_owned();
            // A launcher's folder inside "Games" is looked at on its own.
            let nested = bases.iter().any(|o| o.starts_with(e.path())) || e.path().join("steamapps").is_dir();
            if !nested && !NOT_GAMES.contains(&name.to_lowercase().as_str()) {
                games.push((name, None, e.path()));
            }
        }
    }
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: PathBuf, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    /// A make-believe PC with two Steam libraries, Epic and a loose games folder.
    fn pc(tag: &str) -> (PathBuf, Places) {
        let r = std::env::temp_dir().join(format!("edgeless-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        let (steam, lib2) = (r.join("Steam"), r.join("D"));
        put(steam.join("steamapps/libraryfolders.vdf"), &format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}", steam.display(), lib2.display()));
        let acf = |id: &str, n: &str, d: &str| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{n}\"\n\t\"installdir\"\t\t\"{d}\"\n}}");
        put(steam.join("steamapps/appmanifest_1172470.acf"), &acf("1172470", "Apex Legends™", "Apex Legends"));
        put(steam.join("steamapps/common/Apex Legends/r5apex_dx12.exe"), &"x".repeat(900));
        put(steam.join("steamapps/common/Apex Legends/start_protected_game.exe"), "x");
        put(steam.join("steamapps/common/Apex Legends/EasyAntiCheat/EasyAntiCheat_EOS_Setup.exe"), "x");
        put(steam.join("steamapps/appmanifest_1.acf"), &acf("1", "Quiet Farm", "Quiet Farm"));
        put(steam.join("steamapps/common/Quiet Farm/QuietFarm.exe"), "x");
        put(lib2.join("steamapps/appmanifest_739630.acf"), &acf("739630", "Phasmophobia", "Phasmophobia"));
        put(lib2.join("steamapps/common/Phasmophobia/Phasmophobia.exe"), "x");
        put(lib2.join("steamapps/common/Phasmophobia/UnityCrashHandler64.exe"), &"x".repeat(5000));
        put(r.join("epic/a.item"), &serde_json::json!({"DisplayName":"Fortnite","InstallLocation": r.join("Fortnite")}).to_string());
        put(r.join("Fortnite/FortniteGame/Binaries/Win64/FortniteClient-Win64-Shipping.exe"), "x");
        put(r.join("Games/Brand New Shooter/bin/shooter.exe"), "x");
        put(r.join("Games/Brand New Shooter/BattlEye/BEClient_x64.dll"), "x");
        put(r.join("Games/Old Puzzle/puzzle.exe"), "x");
        put(r.join("Games/Epic Games/Launcher/x.exe"), "x");
        put(r.join("Program Files/Riot Games/VALORANT/live/VALORANT.exe"), "x");
        put(r.join("Program Files/Riot Games/Riot Client/RiotClientServices.exe"), "x");
        put(r.join("Program Files (x86)/Star Courier/_retail_/Star Courier.exe"), "x");
        put(r.join("Program Files (x86)/Battle.net/Battle.net.exe"), "x");
        put(r.join("Program Files/Notes/notes.exe"), "x");
        let i = |n: &str, by: &str, d: &str| (n.to_string(), by.to_string(), r.join(d));
        let installed = vec![i("Star Courier", "Blizzard Entertainment", "Program Files (x86)/Star Courier"), i("Battle.net", "Blizzard Entertainment", "Program Files (x86)/Battle.net"), i("Notes", "Someone", "Program Files/Notes"), i("Rust", "Facepunch", "Program Files")];
        let p = Places { roots: vec![r.clone()], steam: vec![steam], epic: Some(r.join("epic")), installed };
        (r, p)
    }

    #[test]
    fn finds_games_wherever_they_are() {
        let (r, p) = pc("find");
        let l = List::built_in();
        let mut n: Vec<_> = all(&p, &l, &usual().iter().map(|x| x.replace(r"?:\Games\", &r.join("Games").to_string_lossy())).collect::<Vec<_>>()).into_iter().map(|g| g.0).collect();
        n.sort(); n.dedup();
        for g in ["Fortnite", "Old Puzzle", "Star Courier", "Phasmophobia", "Quiet Farm", "VALORANT"] { assert!(n.iter().any(|x| x == g), "{g} in {n:?}"); }
        assert!(!n.iter().any(|x| x == "Battle.net" || x == "Notes"), "{n:?}");
        assert_eq!(elsewhere(&p, &l, &usual()), [shown(&r.join("Fortnite")), shown(&r.join("Program Files (x86)/Star Courier"))], "and never Program Files itself");
        let _ = std::fs::remove_dir_all(r);
    }
    #[test]
    fn folder_rules() {
        for (rule, path, yes) in [
            (r"*\steamapps\common\", r"D:\Lib\SteamApps\Common\X\x.exe", true),
            (r"*\steamapps\common\", r"\Device\HarddiskVolume9\steamapps\common\X\x.exe", true),
            (r"*\Epic Games\", r"C:\My Epic Games\x.exe", false),
            (r"?:\Games\", r"E:\Games\x.exe", true),
            (r"?:\Games\", r"E:\Work\Games\x.exe", false),
            (r"D:\Play", r"D:\Play\x.exe", true),
            (r"D:\Play", r"D:\Playlists\x.exe", false),
            ("", r"C:\x.exe", false), ("*", r"C:\x.exe", false), (r"D:\Play", "", false),
        ] {
            assert_eq!(inside(rule, path), yes, "{rule} {path}");
        }
    }
    #[test]
    fn the_built_in_list_is_good_and_junk_is_refused() {
        let l = List::built_in();
        assert!(l.len > 1000);
        assert!(l.steam.contains_key("1172470") && l.name.contains_key("valorant"));
        for bad in ["", "{}", "[]", "<html>", r#"[{"name":"x","anticheats":["y"]}]"#] {
            assert!(List::read(bad).is_err());
        }
    }
}
