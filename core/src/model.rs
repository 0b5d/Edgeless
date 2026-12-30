//! Profiles and settings, as they're kept on disk and shown in the window.
use crate::detect::App;
use regex_lite::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Screen {
    /// Windows' own name for it, such as `\\.\DISPLAY1`.
    pub id: String,
    pub number: usize,
    pub primary: bool,
    pub rect: Rect,
    /// Without the taskbar.
    pub work: Rect,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub enum By { #[default] Exe, Title, TitlePattern, PathPattern }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Match { pub by: By, pub text: String }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Size {
    /// Whichever screen the window opened on.
    #[default]
    Current,
    Screen { id: String },
    Area { rect: Rect },
    /// One of the user's saved areas, so changing that changes every profile that uses it.
    Saved { id: String },
    /// A zone of one of the layouts, also while another layout is in use.
    Zone { layout: String, zone: usize, screen: String },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct SavedArea { pub id: String, pub name: String, pub rect: Rect }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub enum Fit { #[default] Fill, Aspect, Client }
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub enum Mode { #[default] Modify, Clone }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Offsets { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub matching: Match,
    /// The program it was made from: for its icon and for finding a cover.
    pub app: Option<App>,
    /// Known to be a game, so covers may be looked up by its name alone.
    pub game: bool,
    pub mode: Mode,
    pub size: Size,
    pub fit: Fit,
    pub keep_frame: bool,
    pub offsets: Offsets,
    /// Pixels cut off each side of the game's own picture. Only Clone can do that.
    pub crop: Offsets,
    /// What was cropped stays empty, instead of the rest growing into it.
    pub crop_gap: bool,
    pub on_top: bool,
    pub maximize: bool,
    pub remove_menu: bool,
    pub hide_taskbar: bool,
    pub taskbar_back: bool,
    pub mute: bool,
    /// Seconds.
    pub delay: u32,
    pub keep_cursor: bool,
    pub hide_cursor: bool,
    pub reverse: bool,
    pub redraw: bool,
    pub nudge: bool,
    /// A slim title bar slides over the window when the mouse is at its top edge.
    pub title_bar: bool,
    /// Its window can be put in any zone, and is borderless there with these settings.
    pub in_zones: bool,
    pub bar_look: BarLook,
}
/// The color of that title bar, and how close the mouse has to be.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct BarLook { pub paint: zones_core::model::Paint, pub color: String, pub range: i32 }
impl Default for BarLook { fn default() -> Self { let l = zones_core::model::Look::default(); BarLook { paint: l.paint, color: l.color, range: 10 } } }
impl Default for Profile {
    fn default() -> Self {
        Profile {
            id: String::new(), name: String::new(), enabled: true, matching: Match::default(), app: None, game: false, mode: Mode::Modify, size: Size::Current, fit: Fit::Fill,
            keep_frame: false, offsets: Offsets::default(), crop: Offsets::default(), crop_gap: false, on_top: false, maximize: false, remove_menu: false, hide_taskbar: false, taskbar_back: true, mute: false, delay: 0,
            keep_cursor: false, hide_cursor: false, reverse: false, redraw: false, nudge: false, title_bar: false, in_zones: false, bar_look: BarLook::default(),
        }
    }
}
impl Profile {
    /// What it does to a window. Two profiles with the same answer need no change on screen.
    pub fn effect(&self) -> Profile {
        Profile { id: String::new(), name: String::new(), enabled: true, matching: Match::default(), app: None, game: false, in_zones: false, delay: 0, ..self.clone() }
    }
    /// Only for a window that has lost its own.
    pub fn has_bar(&self) -> bool { self.title_bar && self.mode == Mode::Modify && !self.keep_frame }
    /// The same treatment for another app.
    pub fn like(&self) -> Profile { Profile { in_zones: self.in_zones, ..self.effect() } }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Hotkey { pub on: bool, pub ctrl: bool, pub alt: bool, pub shift: bool, pub win: bool, pub vk: u32, pub name: String }
impl Default for Hotkey {
    fn default() -> Self { Hotkey { on: true, ctrl: true, alt: true, shift: false, win: false, vk: 0x42, name: "B".into() } }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub colors: String,
    /// Applies profiles by itself. Off: only the buttons and the shortcut do.
    pub auto: bool,
    /// Asks about games without a profile.
    pub offer: bool,
    /// Programs never to ask about.
    pub ignored: Vec<App>,
    pub hotkey: Hotkey,
    /// Starts in the tray, without showing the window.
    pub open_in_tray: bool,
    /// Closing the window leaves Edgeless running in the tray. Off: closing it quits.
    pub close_to_tray: bool,
    /// Edgeless' own window stays above everything.
    pub pinned: bool,
    /// Asks Windows for administrator rights every time it starts.
    pub run_as_admin: bool,
    /// The profile new ones copy their settings from, or nothing for the standard ones.
    pub start_from: String,
    /// The note about Steam not being found was dismissed for good.
    pub hide_steam_note: bool,
    /// Installs a newer release by itself when Edgeless starts. Off unless the user turns it on.
    pub auto_update: bool,
    /// Looks for a newer release now and then, and says so. It installs nothing.
    pub tell_updates: bool,
    /// A release the user doesn't want to hear about again.
    pub skip_version: String,
    /// The newest version whose changes the user has seen.
    pub seen_version: String,
}
impl Default for Settings {
    fn default() -> Self { Settings { theme: "system".into(), colors: "windows".into(), auto: true, offer: true, ignored: vec![], hotkey: Hotkey::default(), open_in_tray: false, close_to_tray: true, pinned: false, run_as_admin: false, start_from: String::new(), hide_steam_note: false, auto_update: false, tell_updates: true, skip_version: String::new(), seen_version: String::new() } }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Config { pub profiles: Vec<Profile>, pub areas: Vec<SavedArea>, pub settings: Settings, /** Where maximized windows go. */ pub zones: zones_core::model::Config }

pub fn safe_id(id: &str) -> bool { !id.is_empty() && id.len() < 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') }

impl Config {
    pub fn parse(s: &str) -> Result<Config, String> {
        let mut c: Config = serde_json::from_str(s).map_err(|e| e.to_string())?;
        c.tidy();
        Ok(c)
    }
    /// Puts right what a hand-edited or older file could have wrong.
    pub fn tidy(&mut self) {
        self.zones.tidy();
        let size = |r: &mut Rect| { r.w = r.w.clamp(64, 40000); r.h = r.h.clamp(64, 40000); };
        let mut ids = HashSet::new();
        for (n, a) in self.areas.iter_mut().enumerate() {
            if !safe_id(&a.id) || !ids.insert(a.id.clone()) {
                a.id = (0..).map(|k| format!("s{n}x{k}")).find(|i| !ids.contains(i)).unwrap();
                ids.insert(a.id.clone());
            }
            a.name = a.name.trim().chars().take(40).collect();
            if a.name.is_empty() { a.name = format!("Area {}", n + 1); }
            size(&mut a.rect);
        }
        let mut seen = HashSet::new();
        for (n, p) in self.profiles.iter_mut().enumerate() {
            if !safe_id(&p.id) || !seen.insert(p.id.clone()) {
                p.id = (0..).map(|k| format!("r{n}x{k}")).find(|i| !seen.contains(i)).unwrap();
                seen.insert(p.id.clone());
            }
            p.name = p.name.trim().chars().take(80).collect();
            p.delay = p.delay.min(600);
            p.bar_look.range = p.bar_look.range.clamp(1, 300);
            let c = &p.bar_look.color;
            if c.len() != 7 || !c.starts_with('#') || !c[1..].bytes().all(|x| x.is_ascii_hexdigit()) { p.bar_look.color = BarLook::default().color; }
            for o in [&mut p.offsets.left, &mut p.offsets.top, &mut p.offsets.right, &mut p.offsets.bottom] { *o = (*o).clamp(-20000, 20000); }
            for o in [&mut p.crop.left, &mut p.crop.top, &mut p.crop.right, &mut p.crop.bottom] { *o = (*o).clamp(0, 20000); }
            match &mut p.size {
                Size::Area { rect } => size(rect),
                Size::Saved { id } if !ids.contains(id) => p.size = Size::Current,
                Size::Zone { layout, zone, .. } if !self.zones.layouts.iter().any(|l| l.id == *layout && *zone < l.zones.len()) => p.size = Size::Current,
                _ => {}
            }
        }
        if !seen.contains(&self.settings.start_from) { self.settings.start_from.clear(); }
    }
    pub fn profile(&self, id: &str) -> Option<&Profile> { self.profiles.iter().find(|p| p.id == id) }

    /// Programs a profile makes borderless by itself, so nothing else moves their windows first.
    pub fn spoken_for(&self) -> std::collections::BTreeSet<String> {
        if !self.settings.auto { return Default::default(); }
        self.profiles.iter().filter(|p| p.enabled && p.matching.by == By::Exe).map(|p| format!("{}.exe", stem(&p.matching.text))).collect()
    }
    /// An older backup has no zones in it. Going back to one keeps the zones there are now.
    pub fn keep_zones(mut self, now: &Config) -> Config { if self.zones.layouts.is_empty() { self.zones = now.zones.clone(); } self }

    /// The profile with its saved area or zone filled in, for doing something with it. `screens`: the ids zones know
    /// them by, with the part of each that's free.
    pub fn settle(&self, p: &Profile, screens: &[(String, zones_core::Rect)]) -> Profile {
        let mut p = p.clone();
        if let Size::Zone { layout, zone, screen } = &p.size {
            // Stays a zone while its screen is away, so it's waited for.
            if let Some(r) = self.zones.spot(layout, *zone, screen, screens) { p.size = Size::Area { rect: Rect::new(r.x, r.y, r.w, r.h) }; }
        }
        if let Size::Saved { id } = &p.size { p.size = self.areas.iter().find(|a| a.id == *id).map_or(Size::Current, |a| Size::Area { rect: a.rect }); }
        p
    }

    /// A new profile for a program, set up the way the user starts all of them.
    pub fn make(&self, id: String, name: &str, app: App, game: bool) -> Profile {
        let from = self.profile(&self.settings.start_from).map(Profile::like).unwrap_or_default();
        Profile { id, name: name.trim().into(), matching: Match { by: By::Exe, text: app.exe.clone() }, app: Some(app), game, ..from }
    }
}

// ---------------------------------------------------------------- backup files

/// What Export writes: everything, or a single profile. Covers come along as small pictures.
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Backup {
    pub edgeless: u32,
    pub profiles: Vec<Profile>,
    pub areas: Vec<SavedArea>,
    /// Missing in a file that holds only profiles, which is added to what's there.
    pub settings: Option<Settings>,
    /// Missing in files from before Edgeless had zones.
    pub zones: Option<zones_core::model::Config>,
    pub covers: BTreeMap<String, String>,
}
impl Backup {
    pub fn read(text: &str) -> Result<Backup, String> {
        let b: Backup = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "That isn’t an Edgeless file")?;
        if b.edgeless == 0 { return Err("That isn’t an Edgeless file".into()); }
        if b.edgeless > 1 { return Err("That file is from a newer version of Edgeless".into()); }
        Ok(b)
    }
    /// The settings after bringing this file in, with its covers under the ids they ended up with.
    pub fn merge(self, now: &Config) -> (Config, Vec<(String, String)>) {
        let whole = self.settings.is_some();
        let mut c = if whole { Config { profiles: vec![], areas: self.areas, settings: self.settings.unwrap(), zones: self.zones.unwrap_or_else(|| now.zones.clone()) } } else { now.clone() };
        let mut covers = vec![];
        for mut p in self.profiles {
            let old = p.id.clone();
            if !safe_id(&p.id) || c.profile(&p.id).is_some() {
                p.id = (1..).map(|n| format!("i{n}{}", old.chars().filter(char::is_ascii_alphanumeric).take(20).collect::<String>())).find(|i| c.profile(i).is_none()).unwrap();
            }
            if !whole && c.profiles.iter().any(|x| x.name == p.name) { p.name = format!("{} (imported)", p.name); }
            if let Some(d) = self.covers.get(&old) { covers.push((p.id.clone(), d.clone())); }
            c.profiles.push(p);
        }
        c.tidy();
        (c, covers)
    }
}

// ---------------------------------------------------------------- which profile a window gets

/// What's known about a window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen { pub exe: String, pub path: String, pub title: String, pub class: String }

pub fn pattern(text: &str) -> Result<Regex, String> {
    if text.trim().is_empty() { return Err("Type a pattern first".into()); }
    RegexBuilder::new(text).case_insensitive(true).size_limit(1 << 20).build().map_err(|e| e.to_string())
}
fn stem(exe: &str) -> String {
    let e = exe.trim().to_lowercase();
    e.strip_suffix(".exe").map(String::from).unwrap_or(e)
}

enum Test { Exe(String), Title(String), TitleLike(Regex), PathLike(Regex) }
impl Test {
    fn new(m: &Match) -> Option<Test> {
        if m.text.trim().is_empty() { return None; }
        Some(match m.by {
            By::Exe => Test::Exe(stem(&m.text)),
            By::Title => Test::Title(m.text.trim().to_lowercase()),
            By::TitlePattern => Test::TitleLike(pattern(&m.text).ok()?),
            By::PathPattern => Test::PathLike(pattern(&m.text).ok()?),
        })
    }
    fn fits(&self, w: &Seen) -> bool {
        match self {
            Test::Exe(e) => stem(&w.exe) == *e,
            Test::Title(t) => w.title.trim().to_lowercase() == *t,
            Test::TitleLike(r) => r.is_match(&w.title),
            Test::PathLike(r) => r.is_match(&w.path),
        }
    }
    /// A window's title says more than its program, so those profiles go first.
    fn rank(&self) -> u8 { match self { Test::Title(_) => 0, Test::TitleLike(_) => 1, Test::PathLike(_) => 2, Test::Exe(_) => 3 } }
}
pub fn fits(m: &Match, w: &Seen) -> bool { Test::new(m).is_some_and(|t| t.fits(w)) }

/// Every profile's test, ready to run on each new window.
#[derive(Default)]
pub struct Matcher(Vec<(String, bool, Test)>);
impl Matcher {
    pub fn new(c: &Config) -> Matcher {
        let mut v: Vec<_> = c.profiles.iter().filter_map(|p| Some((p.id.clone(), p.enabled, Test::new(&p.matching)?))).collect();
        // Stable, so between equals the one higher in the list wins. Ones that are on beat ones that are off.
        v.sort_by_key(|(_, on, t)| (!on, t.rank()));
        Matcher(v)
    }
    pub fn find(&self, w: &Seen) -> Option<&str> { self.0.iter().find(|(_, _, t)| t.fits(w)).map(|(id, _, _)| id.as_str()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(id: &str, by: By, text: &str) -> Profile { Profile { id: id.into(), name: id.into(), matching: Match { by, text: text.into() }, ..Default::default() } }
    fn w(exe: &str, title: &str) -> Seen { Seen { exe: exe.into(), path: format!(r"D:\Games\Zelda\{exe}"), title: title.into(), class: String::new() } }

    #[test]
    fn picks_the_most_exact_profile() {
        let mut c = Config { profiles: vec![p("exe", By::Exe, "Skyracer.exe"), p("title", By::Title, "Paper Quest"), p("like", By::TitlePattern, r"^sky.*fps"), p("path", By::PathPattern, r"\\zelda\\")], ..Default::default() };
        let f = |c: &Config, x: &Seen| Matcher::new(c).find(x).map(String::from);
        assert_eq!(f(&c, &w("other.exe", "paper quest ")).as_deref(), Some("title"));
        assert_eq!(f(&c, &w("skyracer.exe", "Skyracer FPS: 60")).as_deref(), Some("like"));
        assert_eq!(f(&c, &w("skyracer.exe", "Skyracer")).as_deref(), Some("path"));
        c.profiles[3].enabled = false;
        assert_eq!(f(&c, &w("skyracer.exe", "Skyracer")).as_deref(), Some("exe"), "one that's off steps aside");
        c.profiles[0].enabled = false;
        assert!(f(&c, &w("skyracer.exe", "Skyracer")).is_some(), "but is still known, so nobody offers to make another");
        assert_eq!(f(&Config { profiles: vec![p("a", By::Exe, "skyracer")], ..Default::default() }, &w("SkyRacer.EXE", "")).as_deref(), Some("a"));
    }
    #[test]
    fn empty_and_broken_matches_fit_nothing() {
        for (by, t) in [(By::Exe, " "), (By::Title, ""), (By::TitlePattern, "("), (By::PathPattern, "")] { assert!(!fits(&Match { by, text: t.into() }, &w("", "")), "{t}"); }
        assert!(pattern("(").is_err() && pattern("a|b").is_ok());
    }
    #[test]
    fn old_and_partial_files_still_load() {
        let c = Config::parse(r#"{"profiles":[{"id":"a","name":" Game "},{"id":"a","delay":9999,"size":{"kind":"area","rect":{"x":0,"y":0,"w":1,"h":1}}},{"id":"../x"}],"settings":{"startFrom":"gone"}}"#).unwrap();
        assert_eq!(c.profiles[0].name, "Game");
        assert!(c.profiles[0].enabled && c.settings.auto && c.settings.close_to_tray && c.settings.start_from.is_empty());
        let ids: HashSet<_> = c.profiles.iter().map(|p| p.id.clone()).collect();
        assert!(ids.len() == 3 && ids.iter().all(|i| safe_id(i)));
        assert_eq!((c.profiles[1].delay, &c.profiles[1].size), (600, &Size::Area { rect: Rect::new(0, 0, 64, 64) }));
        assert!(Config::parse("nope").is_err());
        assert_eq!(Config::parse(&serde_json::to_string(&c).unwrap()).unwrap(), c);
    }
    #[test]
    fn a_profile_can_use_a_zone() {
        let mut c = Config::default();
        c.zones.meet("one", 3840, 1440);
        let (id, n) = (c.zones.layouts[0].id.clone(), c.zones.layouts[0].zones.len());
        let to = |zone| Profile { size: Size::Zone { layout: id.clone(), zone, screen: "one".into() }, ..p("a", By::Exe, "a") };
        c.profiles = vec![to(1), Profile { id: "b".into(), ..to(n) }];
        c.tidy();
        assert_eq!(c.profiles[1].size, Size::Current, "that zone doesn't exist");
        assert_eq!(Config::parse(&serde_json::to_string(&c).unwrap()).unwrap(), c);
        let at = [("one".to_string(), zones_core::Rect::new(100, 0, 3840, 1400))];
        let z = c.zones.layouts[0].on(&at[0].1)[1];
        assert_eq!(c.settle(&c.profiles[0], &at).size, Size::Area { rect: Rect::new(z.x, z.y, z.w, z.h) });
        assert_eq!(c.settle(&c.profiles[0], &[]).size, c.profiles[0].size, "its screen is away");
    }
    #[test]
    fn zones_are_kept_with_the_rest() {
        let mut now = Config { profiles: vec![p("a", By::Exe, "Game"), p("b", By::Title, "x"), Profile { enabled: false, ..p("c", By::Exe, "off.exe") }], ..Default::default() };
        now.zones.meet("one", 3840, 1440); now.zones.on = true; now.tidy();
        assert_eq!(Config::parse(&serde_json::to_string(&now).unwrap()).unwrap(), now);
        assert_eq!(now.spoken_for().into_iter().collect::<Vec<_>>(), ["game.exe"]);
        assert_eq!(Config::default().keep_zones(&now).zones, now.zones);
        // A backup file with zones replaces them, an older one leaves them alone.
        let file = |z| Backup { edgeless: 1, settings: Some(Settings::default()), zones: z, ..Default::default() };
        assert_eq!(file(None).merge(&now).0.zones, now.zones);
        assert!(file(Some(Default::default())).merge(&now).0.zones.layouts.is_empty());
        now.settings.auto = false;
        assert!(now.spoken_for().is_empty());
    }
    #[test]
    fn a_full_backup_replaces_and_a_profile_file_adds() {
        let now = Config { profiles: vec![p("a", By::Exe, "a"), p("b", By::Exe, "b")], ..Default::default() };
        let file = |s: Option<Settings>| serde_json::to_string(&Backup { edgeless: 1, profiles: vec![p("a", By::Exe, "z")], settings: s, covers: [("a".to_string(), "pic".to_string())].into(), ..Default::default() }).unwrap();
        let (c, art) = Backup::read(&file(Some(Settings { offer: false, ..Default::default() }))).unwrap().merge(&now);
        assert_eq!((c.profiles.len(), c.settings.offer, art), (1, false, vec![("a".to_string(), "pic".to_string())]));
        let (c, art) = Backup::read(&file(None)).unwrap().merge(&now);
        assert_eq!((c.profiles.len(), c.profiles[0].matching.text.as_str(), c.profiles[2].name.as_str()), (3, "a", "a (imported)"));
        assert_eq!(art[0].0, c.profiles[2].id, "its cover follows it to the new id");
        for bad in ["", "{}", "[]", r#"{"profiles":[]}"#, r#"{"edgeless":2}"#] { assert!(Backup::read(bad).is_err(), "{bad}"); }
    }
    #[test]
    fn saved_areas() {
        let r = Rect::new(1280, 0, 2560, 1440);
        let mut c = Config { profiles: vec![Profile { size: Size::Saved { id: "m".into() }, ..p("a", By::Exe, "a") }, Profile { size: Size::Saved { id: "gone".into() }, ..p("b", By::Exe, "b") }], areas: vec![SavedArea { id: "m".into(), name: " Middle ".into(), rect: r }, SavedArea { id: "m".into(), ..Default::default() }], ..Default::default() };
        c.tidy();
        assert_eq!((c.areas[0].name.as_str(), c.areas[1].name.as_str(), c.areas[1].rect.w), ("Middle", "Area 2", 64));
        assert_ne!(c.areas[1].id, "m");
        assert_eq!(c.settle(&c.profiles[0], &[]).size, Size::Area { rect: r });
        assert_eq!(c.profiles[1].size, Size::Current, "its area is gone");
        assert_eq!(Config::parse(&serde_json::to_string(&c).unwrap()).unwrap(), c);
        let b = Backup { edgeless: 1, profiles: c.profiles.clone(), areas: c.areas.clone(), settings: Some(c.settings.clone()), ..Default::default() };
        assert_eq!(Backup::read(&serde_json::to_string(&b).unwrap()).unwrap().merge(&Config::default()).0, c);
    }
    #[test]
    fn new_profiles_copy_the_chosen_one() {
        let mut c = Config { profiles: vec![Profile { size: Size::Area { rect: Rect::new(1280, 0, 2560, 1440) }, delay: 5, ..p("a", By::Title, "x") }], ..Default::default() };
        let app = App { exe: "g.exe".into(), ..Default::default() };
        assert_eq!(c.make("n".into(), "G", app.clone(), true).size, Size::Current);
        c.settings.start_from = "a".into();
        let n = c.make("n".into(), " G ", app, true);
        assert_eq!((n.id.as_str(), n.name.as_str(), n.delay, n.matching.by, n.matching.text.as_str(), n.game), ("n", "G", 0, By::Exe, "g.exe", true));
        assert_eq!(n.size, c.profiles[0].size);
    }
}
