//! Finding a cover picture for a profile's game.
//!
//! Official art comes first: the picture Steam already keeps on this PC, then the one from its
//! store. SteamGridDB has the rest. This file only picks and reads; `app/src/art.rs` does the
//! asking and the storing.
use crate::games::{key, Places};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Programs with these names sit in many games' folders, so they say nothing about which it is.
const SHARED: [&str; 8] = ["launcher.exe", "start_protected_game.exe", "game.exe", "setup.exe", "steam.exe", "unitycrashhandler64.exe", "crashreportclient.exe", "client.exe"];

fn holds(dir: &Path, exe: &str) -> bool {
    let (mut todo, mut left) = (vec![(dir.to_path_buf(), 0)], 3000);
    while let Some((d, depth)) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            left -= 1;
            if left == 0 {
                return false;
            }
            if e.file_name().to_string_lossy().eq_ignore_ascii_case(exe) {
                return true;
            }
            if depth < 4 && e.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push((e.path(), depth + 1));
            }
        }
    }
    false
}

/// Which installed game an app is: by its name, or else by whose folder has the program in it.
/// `games` is (name, Steam number, folder).
pub fn which<'a>(games: &'a [(String, Option<String>, PathBuf)], exe: &str, names: &[&str]) -> Option<&'a (String, Option<String>, PathBuf)> {
    let names: Vec<String> = names.iter().map(|n| key(n)).filter(|n| !n.is_empty()).collect();
    let named = |g: &&(String, Option<String>, PathBuf)| names.contains(&key(&g.0));
    // A Steam record is worth more than a folder of the same name.
    games.iter().filter(named).find(|g| g.1.is_some()).or_else(|| games.iter().find(named)).or_else(|| {
        (exe.to_lowercase().ends_with(".exe") && !SHARED.contains(&exe.to_lowercase().as_str())).then(|| games.iter().find(|g| holds(&g.2, exe))).flatten()
    })
}

/// The cover Steam keeps on disk for a game. Its folders have changed layout over the years.
pub fn on_disk(places: &Places, id: &str) -> Option<PathBuf> {
    let rank = |n: &str| match n {
        "library_600x900.jpg" => 0,
        "library_capsule.jpg" => 1,
        "library_600x900_2x.jpg" => 2,
        _ if n.starts_with("library_600x900") || n.starts_with("library_capsule") => 3,
        _ => 9,
    };
    let mut best: Option<(i32, PathBuf)> = None;
    for root in &places.steam {
        let cache = root.join("appcache/librarycache");
        let old = cache.join(format!("{id}_library_600x900.jpg"));
        if old.is_file() {
            return Some(old);
        }
        let mut todo = vec![(cache.join(id), 0)];
        while let Some((d, depth)) = todo.pop() {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if e.path().is_dir() {
                    if depth < 2 { todo.push((e.path(), depth + 1)); }
                } else if (name.ends_with(".jpg") || name.ends_with(".png")) && rank(&name) < 9 && best.as_ref().is_none_or(|b| rank(&name) < b.0) {
                    best = Some((rank(&name), e.path()));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// For putting text in a web address.
pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Cover {
    pub url: String,
    pub thumb: String,
    /// The game it's for.
    pub game: String,
    /// Who made it, or nothing if it's the official one.
    pub by: String,
}

pub fn store_search(term: &str) -> String {
    format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", encode(term))
}
/// Games in Steam's answer, as (number, name).
pub fn store_found(json: &str) -> Vec<(u64, String)> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v["items"].as_array().into_iter().flatten().filter_map(|i| Some((i["id"].as_u64()?, i["name"].as_str()?.to_string()))).collect()
}
/// Asks where the covers of these games are. Newer ones have an address nobody could guess.
pub fn store_items(ids: &[u64]) -> String {
    let ids: Vec<Value> = ids.iter().map(|i| serde_json::json!({ "appid": i })).collect();
    let q = serde_json::json!({ "ids": ids, "context": { "language": "english", "country_code": "US" }, "data_request": { "include_assets": true } });
    format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", encode(&q.to_string()))
}
/// The usual address, right for most older games.
pub fn store_cover(id: u64) -> String {
    format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{id}/library_600x900.jpg")
}
/// Covers in the answer to `store_items`, as (number, address).
pub fn store_covers(json: &str) -> Vec<(u64, String)> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v["response"]["store_items"].as_array().into_iter().flatten().filter_map(|i| {
        let a = &i["assets"];
        let file = a["library_capsule"].as_str().filter(|f| !f.is_empty())?;
        let at = a["asset_url_format"].as_str()?.replace("${FILENAME}", file);
        Some((i["appid"].as_u64().or_else(|| i["id"].as_u64())?, format!("https://shared.steamstatic.com/store_item_assets/{}", at.trim_start_matches('/'))))
    }).collect()
}

const GRID: &str = "https://www.steamgriddb.com/api/v2";
pub fn grid_search(term: &str) -> String {
    format!("{GRID}/search/autocomplete/{}", encode(term))
}
pub fn grid_found(json: &str) -> Vec<(u64, String)> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v["data"].as_array().into_iter().flatten().filter_map(|i| Some((i["id"].as_u64()?, i["name"].as_str()?.to_string()))).collect()
}
pub fn grid_covers_url(id: u64) -> String {
    format!("{GRID}/grids/game/{id}?dimensions=600x900,342x482,660x930&types=static&nsfw=false&humor=false")
}
pub fn grid_covers(json: &str, game: &str) -> Vec<Cover> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v["data"].as_array().into_iter().flatten().filter_map(|i| {
        let url = i["url"].as_str()?.to_string();
        Some(Cover { thumb: i["thumb"].as_str().unwrap_or(&url).to_string(), url, game: game.into(), by: i["author"]["name"].as_str().unwrap_or("SteamGridDB").to_string() })
    }).collect()
}
/// The entry that is this game and not one that only sounds like it.
pub fn exact(found: &[(u64, String)], name: &str) -> Option<u64> {
    found.iter().find(|f| key(&f.1) == key(name)).map(|f| f.0)
}

/// Pictures are only ever fetched from these places.
pub fn allowed(url: &str) -> bool {
    let Some(host) = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()) else { return false };
    !host.contains(['@', ':', '\\']) && ["steamstatic.com", "steampowered.com", "steamgriddb.com"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Where a redirect from `from` leads, if that's also a place pictures may come from.
pub fn next_hop(from: &str, to: &str) -> Option<String> {
    let url = if to.starts_with("https://") {
        to.to_string()
    } else if let Some(rest) = to.strip_prefix("//") {
        format!("https://{rest}")
    } else if to.starts_with('/') {
        let host = from.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
        format!("https://{host}{to}")
    } else {
        return None;
    };
    allowed(&url).then_some(url)
}
/// The user's SteamGridDB key goes to SteamGridDB and nowhere else.
pub fn takes_key(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("");
    allowed(url) && (host == "steamgriddb.com" || host.ends_with(".steamgriddb.com"))
}

/// What kind of picture this is, going by its first bytes. None: not one a window can show.
pub fn kind(b: &[u8]) -> Option<&'static str> {
    Some(match b {
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'B', b'M', ..] => "image/bmp",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redirects_stay_on_the_list() {
        let from = "https://cdn2.steamgriddb.com/a/b.png";
        assert_eq!(next_hop(from, "/c.png").as_deref(), Some("https://cdn2.steamgriddb.com/c.png"));
        assert_eq!(next_hop(from, "//shared.steamstatic.com/c").as_deref(), Some("https://shared.steamstatic.com/c"));
        for no in ["http://cdn2.steamgriddb.com/c", "https://evil.com/c", "//evil.com/c", "c.png", ""] { assert_eq!(next_hop(from, no), None, "{no}"); }
        assert!(takes_key("https://www.steamgriddb.com/api/v2") && !takes_key("https://store.steampowered.com/") && !takes_key("https://evilsteamgriddb.com/"));
    }
    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("edgeless-art-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn finds_the_game_by_name_then_by_program() {
        let d = tmp("which");
        std::fs::create_dir_all(d.join("bf/bin")).unwrap();
        std::fs::write(d.join("bf/bin/BF6.exe"), "").unwrap();
        std::fs::create_dir_all(d.join("ph")).unwrap();
        std::fs::write(d.join("ph/launcher.exe"), "").unwrap();
        let g = vec![("Phasmophobia".to_string(), None, d.join("x")), ("Phasmophobia".into(), Some("739630".into()), d.join("ph")), ("Battlefield™ 6".into(), Some("2807960".into()), d.join("bf"))];
        assert_eq!(which(&g, "phasmophobia.exe", &["PHASMOPHOBIA"]).unwrap().1.as_deref(), Some("739630"));
        assert_eq!(which(&g, "bf6.exe", &["bf"]).unwrap().1.as_deref(), Some("2807960"));
        assert!(which(&g, "discord.exe", &["Discord"]).is_none());
        assert!(which(&g, "launcher.exe", &["Something"]).is_none());
    }
    #[test]
    fn reads_every_layout_of_steams_cache() {
        let d = tmp("cache");
        let c = d.join("appcache/librarycache");
        std::fs::create_dir_all(c.join("1/abc")).unwrap();
        std::fs::create_dir_all(c.join("2")).unwrap();
        std::fs::write(c.join("1/header.jpg"), "").unwrap();
        std::fs::write(c.join("1/abc/library_capsule.jpg"), "").unwrap();
        std::fs::write(c.join("2/library_600x900_2x.jpg"), "").unwrap();
        std::fs::write(c.join("2/library_600x900.jpg"), "").unwrap();
        std::fs::write(c.join("3_library_600x900.jpg"), "").unwrap();
        let p = Places { steam: vec![d], ..Default::default() };
        let end = |id| on_disk(&p, id).map(|f| f.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!(end("1").as_deref(), Some("library_capsule.jpg"));
        assert_eq!(end("2").as_deref(), Some("library_600x900.jpg"));
        assert_eq!(end("3").as_deref(), Some("3_library_600x900.jpg"));
        assert_eq!(end("4"), None);
    }
    #[test]
    fn reads_the_stores_answers() {
        let s = store_found(r#"{"total":2,"items":[{"type":"app","name":"Zen Garden","id":5},{"type":"app","name":"Phasmophobia","id":739630}]}"#);
        assert_eq!(exact(&s, "phasmophobia"), Some(739630));
        assert_eq!(exact(&s, "Zen"), None);
        let c = store_covers(r#"{"response":{"store_items":[{"appid":7,"assets":{"asset_url_format":"steam/apps/7/${FILENAME}?t=1","library_capsule":"ab/library_600x900.jpg"}},{"appid":8,"assets":{}}]}}"#);
        assert_eq!(c, [(7, "https://shared.steamstatic.com/store_item_assets/steam/apps/7/ab/library_600x900.jpg?t=1".to_string())]);
        let g = grid_covers(r#"{"success":true,"data":[{"id":1,"url":"https://cdn2.steamgriddb.com/grid/a.png","thumb":"https://cdn2.steamgriddb.com/thumb/a.jpg","author":{"name":"Ann"}}]}"#, "X");
        assert_eq!((g[0].by.as_str(), g[0].thumb.as_str()), ("Ann", "https://cdn2.steamgriddb.com/thumb/a.jpg"));
        assert!(store_found("<html>").is_empty() && store_covers("").is_empty() && grid_covers("null", "").is_empty());
        assert_eq!(grid_search("Assassin's Creed"), "https://www.steamgriddb.com/api/v2/search/autocomplete/Assassin%27s%20Creed");
    }
    #[test]
    fn only_fetches_from_the_art_sites() {
        for ok in ["https://shared.steamstatic.com/a.jpg", "https://cdn2.steamgriddb.com/x?y", "https://steamgriddb.com"] { assert!(allowed(ok), "{ok}"); }
        for no in ["http://cdn2.steamgriddb.com/x", "https://evilsteamgriddb.com/x", "https://steamgriddb.com.evil.com/", "https://steamgriddb.com@evil.com/", "https://evil.com/steamgriddb.com", "file:///c:/x", "https://steamgriddb.com:99/"] { assert!(!allowed(no), "{no}"); }
    }
}
