//! Is this window a game?
//!
//! Goes by where the program is, by Windows' own list of games, and by the kind of window game
//! engines make. The program itself is never opened or looked into.
use crate::{games, model::Seen};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct App { pub exe: String, pub name: String, pub path: String, pub icon: Option<String> }

/// Programs that live among games but aren't one.
const NOT: [&str; 32] = [
    "steam.exe", "steamwebhelper.exe", "gameoverlayui.exe", "epicgameslauncher.exe", "epicwebhelper.exe", "eadesktop.exe", "ealauncher.exe", "origin.exe", "upc.exe", "ubisoftconnect.exe",
    "galaxyclient.exe", "battle.net.exe", "riotclientservices.exe", "riotclientux.exe", "riotclientuxrender.exe", "leagueclientux.exe", "hyp.exe", "xboxpcapp.exe", "wallpaper32.exe", "wallpaper64.exe",
    "ui32.exe", "losslessscaling.exe", "vrmonitor.exe", "vrserver.exe", "unrealeditor.exe", "unity.exe", "unity hub.exe", "blender.exe", "obs64.exe", "rtss.exe",
    "msiafterburner.exe", "soundpad.exe",
];
/// Parts of names that give away a helper.
const HELPERS: [&str; 11] = ["launcher", "crash", "setup", "install", "redist", "updater", "webhelper", "cefprocess", "bootstrap", "anticheat", "start_protected"];
/// Windows made by game engines. SDL and GLFW cover most ports and emulators.
const ENGINES: [&str; 9] = ["unitywndclass", "unrealwindow", "sdl_app", "glfw30", "lwjgl", "valve001", "yygamemakeryy", "engine", "launchunrealuwindowsclient"];

pub struct Known {
    /// Folders of installed games that sit outside the usual places.
    pub dirs: Vec<String>,
    /// Programs Windows itself has down as games.
    pub windows: Vec<String>,
}

pub fn is_game(w: &Seen, k: &Known) -> bool {
    let exe = w.exe.to_lowercase();
    if exe.is_empty() || NOT.contains(&exe.as_str()) || HELPERS.iter().any(|h| exe.contains(h)) { return false; }
    let path = w.path.to_lowercase();
    if path.contains(r"\windows\") || path.contains(r"\wallpaper_engine\") || path.contains(r"\steamvr\") { return false; }
    games::FOLDERS.iter().any(|f| games::inside(f.1, &w.path)) || k.dirs.iter().any(|d| games::inside(d, &w.path))
        || k.windows.iter().any(|g| g.eq_ignore_ascii_case(&w.path)) || ENGINES.contains(&w.class.to_lowercase().as_str())
}

/// The best name for a program: what its file says, unless that says nothing.
pub fn name(described: Option<&str>, title: &str, exe: &str) -> String {
    const EMPTY: [&str; 8] = ["unrealengine", "bootstrappackagedgame", "unity", "game", "electron", "application", "openglapplication", ""];
    let stem = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    let own = games::key(stem);
    let title = title.trim().trim_end_matches(['™', '®']).trim();
    let described = described.map(str::trim).filter(|d| !EMPTY.contains(&games::key(d).as_str()) && !d.to_lowercase().ends_with("-win64-shipping"));
    // Titles with a document, a frame counter or a version in them would look odd as a name.
    let tidy = (2..=48).contains(&title.chars().count()) && !title.contains(" - ") && !title.to_lowercase().contains("fps");
    match described {
        Some(d) if games::key(d) != own => d.into(),
        // Written like the file, so the title may have it with spaces.
        _ if games::key(title) == own => title.into(),
        Some(d) => d.into(),
        None if tidy => title.into(),
        None => stem.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(path: &str, class: &str) -> Seen { Seen { exe: path.rsplit('\\').next().unwrap().to_lowercase(), path: path.into(), title: "T".into(), class: class.into() } }
    #[test]
    fn tells_games_from_the_rest() {
        let k = Known { dirs: vec![r"C:\Star Courier".into()], windows: vec![r"C:\Emulators\retro.exe".into()] };
        for (path, class, yes) in [
            (r"C:\Program Files (x86)\Steam\steamapps\common\Paper Quest\PaperQuest.exe", "UnityWndClass", true),
            (r"C:\Star Courier\_retail_\Star Courier.exe", "x", true),
            (r"C:\emulators\Retro.exe", "wxWindowNR", true),
            (r"C:\Ports\Skyracer\skyracer.exe", "SDL_app", true),
            (r"C:\Windows\System32\notepad.exe", "Notepad", false),
            (r"C:\Program Files\WindowsApps\Notepad\Notepad.exe", "Notepad", false),
            (r"C:\Program Files\Web Browser\browser.exe", "MozillaWindowClass", false),
            (r"C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\ui32.exe", "x", false),
            (r"C:\Program Files (x86)\Steam\steamapps\common\X\XLauncher.exe", "x", false),
            (r"C:\Program Files\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe", "UnrealWindow", false),
            ("", "SDL_app", false),
        ] { assert_eq!(is_game(&w(path, class), &k), yes, "{path}"); }
    }
    #[test]
    fn names() {
        assert_eq!(name(Some("Notepad"), "todo.txt - Notepad", "notepad.exe"), "Notepad");
        assert_eq!(name(Some("PaperQuest"), "Paper Quest", "PaperQuest.exe"), "Paper Quest");
        assert_eq!(name(None, "Final Fantasy™", "ff-Win64-Shipping.exe"), "Final Fantasy");
        assert_eq!(name(Some("Web Browser"), "x", "browser.exe"), "Web Browser");
        assert_eq!(name(None, "Skyracer - FPS: 60.0", "Skyracer.exe"), "Skyracer");
        assert_eq!(name(Some("BootstrapPackagedGame"), "Paper Quest", "dc.exe"), "Paper Quest");
    }
}
