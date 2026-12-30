//! What the user makes and chooses: layouts, app profiles and settings.
use crate::geometry::{Pick, Rect, Tie};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A zone as parts of the screen (0 to 1), so a layout fits any resolution. It can be anywhere, and
/// can overlap others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub x: f64, pub y: f64, pub w: f64, pub h: f64,
    /// The shape it's held to while it's edited, such as 21:9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<(u32, u32)>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layout {
    pub id: String,
    pub name: String,
    /// The size of the screen it was made on. It's offered on screens of about that shape.
    pub w: i32, pub h: i32,
    pub zones: Vec<Zone>,
    /// Pixels between zones that touch, and between zones and the edge of the screen.
    pub gap: i32, pub rim: i32,
    /// The number in its shortcut: its place in the list of layouts for a screen like that, up to 9. 0 for none.
    pub key: u8,
    /// Made for all screens together.
    pub across: bool,
    /// Kept, but not offered anywhere.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}
const MEET: i32 = 1;
impl Layout {
    pub fn suits(&self, w: i32, h: i32) -> bool {
        if self.w <= 0 || self.h <= 0 || w <= 0 || h <= 0 { return false; }
        ((self.w as f64 / self.h as f64) / (w as f64 / h as f64)).ln().abs() < 0.15
    }
    /// The zones in pixels, without spacing. Edges are rounded, not sizes, so neighbors always meet.
    pub fn plain(&self, area: &Rect) -> Vec<Rect> {
        self.zones.iter().map(|z| {
            let at = |part: f64, from: i32, size: i32| from + (part * size as f64).round() as i32;
            let (l, t) = (at(z.x, area.x, area.w), at(z.y, area.y, area.h));
            let (r, b) = (at(z.x + z.w, area.x, area.w), at(z.y + z.h, area.y, area.h));
            Rect::new(l, t, (r - l).max(1), (b - t).max(1))
        }).collect()
    }
    /// The zones in pixels, with spacing. Only sides that touch another zone or the edge move in, so a
    /// zone floating by itself keeps the size it was given.
    pub fn on(&self, area: &Rect) -> Vec<Rect> {
        let plain = self.plain(area);
        if self.gap <= 0 && self.rim <= 0 { return plain; }
        let (near, far) = (self.gap / 2, self.gap - self.gap / 2);
        let meets = |a: i32, b: i32| (a - b).abs() <= MEET;
        plain.iter().enumerate().map(|(i, z)| {
            let beside = |f: &dyn Fn(&Rect) -> bool| plain.iter().enumerate().any(|(j, o)| j != i && f(o));
            let rows = |o: &Rect| o.y < z.bottom() - MEET && z.y < o.bottom() - MEET;
            let cols = |o: &Rect| o.x < z.right() - MEET && z.x < o.right() - MEET;
            let l = if meets(z.x, area.x) { self.rim } else if beside(&|o| meets(o.right(), z.x) && rows(o)) { far } else { 0 };
            let r = if meets(z.right(), area.right()) { self.rim } else if beside(&|o| meets(o.x, z.right()) && rows(o)) { near } else { 0 };
            let t = if meets(z.y, area.y) { self.rim } else if beside(&|o| meets(o.bottom(), z.y) && cols(o)) { far } else { 0 };
            let b = if meets(z.bottom(), area.bottom()) { self.rim } else if beside(&|o| meets(o.y, z.bottom()) && cols(o)) { near } else { 0 };
            Rect::new(z.x + l, z.y + t, (z.w - l - r).max(32), (z.h - t - b).max(32))
        }).collect()
    }
}

/// How an app fills its zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode { #[default] Default, Borderless, Alone }
/// The color of the slim title bar over a borderless window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Paint { #[default] App, Accent, Dark, Light, Custom }

/// Used for every app that has no profile, and as the start for new ones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Look { pub mode: Mode, /** Borderless: does a slim title bar appear when the mouse is at the top edge? */ pub bar: bool, pub paint: Paint, pub color: String }
impl Default for Look { fn default() -> Self { Look { mode: Mode::Default, bar: true, paint: Paint::App, color: "#10252f".into() } } }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    /// The program's file name, in lower case.
    pub exe: String,
    pub name: String,
    pub path: String,
    #[serde(flatten)]
    pub look: Look,
    /// How close the mouse has to be, when it's not the general setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<i32>,
    /// Its own zone in a layout, by the layout's id.
    pub homes: BTreeMap<String, usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Again { #[default] Restore, Fill, Stay }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Follow { #[default] Home, Nearest, Nothing }
/// Which apps open in the zone they were in when they were closed: the ones in the list, all of them, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reopen { #[default] Listed, All, Never }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Triggers { pub button: bool, pub double_click: bool, pub win_up: bool, pub top: bool, pub opened: bool, pub other: bool }
impl Default for Triggers { fn default() -> Self { Triggers { button: true, double_click: true, win_up: true, top: true, opened: true, other: true } } }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Keys { pub on: bool, pub ctrl: bool, pub alt: bool, pub shift: bool, pub win: bool }
impl Default for Keys { fn default() -> Self { Keys { on: true, ctrl: true, alt: true, shift: false, win: false } } }

/// Lets the user choose another zone for the borderless window in front. A mouse button, by its Windows number up to 6,
/// or a key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Swap { pub on: bool, pub ctrl: bool, pub alt: bool, pub shift: bool, pub win: bool, pub vk: u32, pub name: String }
impl Default for Swap { fn default() -> Self { Swap { on: true, ctrl: true, alt: false, shift: false, win: true, vk: 4, name: "Middle click".into() } } }
impl Swap {
    pub fn mouse(&self) -> bool { (1..=6).contains(&self.vk) }
    /// Without Ctrl and the like, a mouse button would stop being an ordinary one. The left one always is.
    fn fits(&self) -> bool { (1..255).contains(&self.vk) && (!self.mouse() || self.vk != 1 && self.vk != 3 && (self.ctrl || self.alt || self.shift || self.win)) }
}

/// The mouse button that sends a window to its zone when it's used on the maximize button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Button { Left, #[default] Middle, Right, Back, Forward }
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ZoneClick { pub on: bool, pub button: Button }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub triggers: Triggers,
    /// With this on, an ordinary click on the maximize button works the way it does without zones.
    pub zone_click: ZoneClick,
    /// Holding Shift while dragging shows the zones and drops the window in one.
    pub shift_drag: bool,
    /// Holding Shift while maximizing fills the whole screen.
    pub shift_full: bool,
    pub pick: Pick, pub tie: Tie, pub again: Again, pub follow: Follow, pub reopen: Reopen,
    /// Shows the zones for a moment after switching layouts.
    pub flash: bool,
    /// Writes the size in pixels on zones that are shown.
    pub sizes: bool,
    /// The slim title bar: how close the mouse has to be, in pixels, and how long it has to stay.
    pub range: i32, pub delay: i32,
    pub base: Look,
    /// Square corners in zones, for ordinary windows and for borderless ones. Otherwise the way Windows has them.
    pub square: bool, pub square_bare: bool, pub calm: bool,
    pub keys: Keys,
    pub swap: Swap,
    /// Windows go back to their old size when Edgeless quits.
    pub undo_on_quit: bool,
}
impl Settings {
    /// What sends a window to its zone. A button of its own takes the place of the ordinary click.
    pub fn ways(&self) -> Triggers { Triggers { button: if self.zone_click.on { self.zone_click.button == Button::Left } else { self.triggers.button }, ..self.triggers } }
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            triggers: Triggers::default(), zone_click: ZoneClick::default(), shift_drag: true, shift_full: true, pick: Pick::Center, tie: Tie::Closest, again: Again::Restore, follow: Follow::Home, reopen: Reopen::Listed, flash: true, sizes: true, range: 10, delay: 150, base: Look::default(),
            square: false, square_bare: false, calm: true, keys: Keys::default(), swap: Swap::default(), undo_on_quit: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    /// Off until the user turns it on. Maximizing then works as if this wasn't there.
    pub on: bool,
    pub layouts: Vec<Layout>,
    /// Which layout each screen uses, by the screen's own id.
    pub screens: BTreeMap<String, String>,
    /// All screens as one, with the layout for that.
    pub as_one: bool,
    pub across: String,
    pub apps: Vec<Profile>,
    pub settings: Settings,
}

fn made(id: &str, name: &str, w: i32, h: i32, z: &[(f64, f64, f64, f64)]) -> Layout {
    Layout { id: id.into(), name: name.into(), w, h, zones: z.iter().map(|&(x, y, zw, zh)| Zone { x, y, w: zw, h: zh, lock: None }).collect(), ..Default::default() }
}
/// Layouts to start with, for a screen of this shape.
pub fn starters(w: i32, h: i32) -> Vec<Layout> {
    let (fw, fh) = (w as f64, h as f64);
    let ratio = fw / fh;
    let t = 1. / 3.;
    // A centered part with this shape at full height, and what's left on both sides.
    let center = |a: f64, b: f64| { let m = (fh * a / b / fw).min(1.); let s = (1. - m) / 2.; vec![(0., 0., s, 1.), (s, 0., m, 1.), (s + m, 0., s, 1.)] };
    // The common "21:9" really is 3440 by 1440.
    let wide = center(3440., 1440.);
    if ratio > 2.9 {
        let m = fh * 3440. / 1440. / fw;
        vec![
            made("thirds", "Three splits", w, h, &[(0., 0., t, 1.), (t, 0., t, 1.), (2. * t, 0., t, 1.)]),
            made("cine", "21:9 center", w, h, &wide),
            made("wide", "16:9 center", w, h, &center(16., 9.)),
            made("stack", "Main and stack", w, h, &[(0., 0., m, 1.), (m, 0., 1. - m, 0.5), (m, 0.5, 1. - m, 0.5)]),
            made("halves", "Two 16:9", w, h, &[(0., 0., 0.5, 1.), (0.5, 0., 0.5, 1.)]),
            made("float", "Floating 16:9", w, h, &[(0., 0., 0.25, 1.), (0.5 - 0.375 * fh * 16. / 9. / fw, 0.125, 0.75 * fh * 16. / 9. / fw, 0.75), (0.75, 0., 0.25, 1.)]),
        ]
    } else if ratio > 2.0 {
        vec![
            made("uw-thirds", "Three splits", w, h, &[(0., 0., t, 1.), (t, 0., t, 1.), (2. * t, 0., t, 1.)]),
            made("uw-wide", "16:9 and side", w, h, &[(0., 0., fh * 16. / 9. / fw, 1.), (fh * 16. / 9. / fw, 0., 1. - fh * 16. / 9. / fw, 1.)]),
            made("uw-center", "Wide center", w, h, &[(0., 0., 0.25, 1.), (0.25, 0., 0.5, 1.), (0.75, 0., 0.25, 1.)]),
            made("uw-halves", "Halves", w, h, &[(0., 0., 0.5, 1.), (0.5, 0., 0.5, 1.)]),
        ]
    } else if ratio >= 1.0 {
        vec![
            made("full", "Whole screen", w, h, &[(0., 0., 1., 1.)]),
            made("side", "Halves", w, h, &[(0., 0., 0.5, 1.), (0.5, 0., 0.5, 1.)]),
            made("main", "Wide and side", w, h, &[(0., 0., 0.68, 1.), (0.68, 0., 0.32, 1.)]),
            made("four", "Quarters", w, h, &[(0., 0., 0.5, 0.5), (0.5, 0., 0.5, 0.5), (0., 0.5, 0.5, 0.5), (0.5, 0.5, 0.5, 0.5)]),
        ]
    } else {
        vec![
            made("up-full", "Whole screen", w, h, &[(0., 0., 1., 1.)]),
            made("up-two", "Top and bottom", w, h, &[(0., 0., 1., 0.5), (0., 0.5, 1., 0.5)]),
            made("up-three", "Three stacked", w, h, &[(0., 0., 1., t), (0., t, 1., t), (0., 2. * t, 1., t)]),
            made("up-middle", "Big middle", w, h, &[(0., 0., 1., 0.2), (0., 0.2, 1., 0.6), (0., 0.8, 1., 0.2)]),
        ]
    }
}

impl Config {
    /// What the separate Zones app kept, for someone who used that before. Stays off until it's turned on here.
    pub fn from_zones_app(s: &str) -> Option<Config> { Config::parse(s).ok().filter(|c| !c.layouts.is_empty()).map(|c| Config { on: false, ..c }) }
    pub fn parse(s: &str) -> Result<Config, String> {
        let mut c: Config = serde_json::from_str(s).map_err(|e| format!("Not a settings file with zones ({e})"))?;
        c.tidy();
        Ok(c)
    }
    pub fn layout(&self, id: &str) -> Option<&Layout> { self.layouts.iter().find(|l| l.id == id) }
    pub fn app(&self, exe: &str) -> Option<&Profile> { self.apps.iter().find(|a| a.exe == exe) }
    pub fn look(&self, exe: &str) -> &Look { self.app(exe).map_or(&self.settings.base, |a| &a.look) }
    pub fn range(&self, exe: &str) -> i32 { self.app(exe).and_then(|a| a.range).unwrap_or(self.settings.range) }
    pub fn free_id(&self, like: &str) -> String {
        (0..).map(|n| if n == 0 { like.to_string() } else { format!("{like}-{n}") }).find(|i| self.layout(i).is_none()).unwrap()
    }
    pub fn free_name(&self, like: &str) -> String {
        (1..).map(|n| if n == 1 { like.to_string() } else { format!("{like} {n}") }).find(|i| !self.layouts.iter().any(|l| l.name == *i)).unwrap()
    }
    /// Makes sure this screen has a layout, with ones to choose from. True if anything was added.
    pub fn meet(&mut self, screen: &str, w: i32, h: i32) -> bool {
        if self.screens.get(screen).is_some_and(|l| self.layout(l).is_some()) { return false; }
        if !self.layouts.iter().any(|l| !l.across && l.suits(w, h)) {
            for mut l in starters(w, h) {
                l.id = self.free_id(&l.id);
                self.layouts.push(l);
            }
            self.number();
        }
        // Hidden ones only when there's nothing else.
        let mut suited: Vec<&Layout> = self.layouts.iter().filter(|l| !l.across && l.suits(w, h)).collect();
        if suited.iter().any(|l| !l.hidden) { suited.retain(|l| !l.hidden); }
        // The very wide screens start with the big 21:9 in the middle, others with their first.
        let id = suited.iter().find(|l| l.id == "cine").or(suited.first()).map(|l| l.id.clone()).unwrap_or_default();
        self.screens.insert(screen.into(), id);
        true
    }
    /// A zone in pixels, for something that has to go there no matter which layout is in use. `screens` are ids with
    /// the part of each that's free. Nothing when that screen isn't there.
    pub fn spot(&self, layout: &str, zone: usize, screen: &str, screens: &[(String, Rect)]) -> Option<Rect> {
        let l = self.layout(layout)?;
        let area = if l.across { screens.iter().map(|s| s.1).reduce(|a, b| a.around(&b))? } else { screens.iter().find(|s| s.0 == screen)?.1 };
        l.on(&area).get(zone).copied()
    }
    /// Each kind of screen counts from 1, in the order of the list. Hidden layouts don't count.
    fn number(&mut self) {
        let of: Vec<u8> = self.layouts.iter().enumerate().map(|(i, l)| {
            if l.hidden { return 0; }
            let n = 1 + self.layouts[..i].iter().filter(|o| !o.hidden && o.across == l.across && (l.across || o.suits(l.w, l.h))).count();
            if n > 9 { 0 } else { n as u8 }
        }).collect();
        for (l, n) in self.layouts.iter_mut().zip(of) { l.key = n; }
    }
    /// The layout a shortcut number means on a screen of this shape.
    pub fn by_key(&self, key: u8, w: i32, h: i32) -> Option<&Layout> {
        if key == 0 { return None; }
        self.layouts.iter().find(|l| l.key == key && !l.hidden && if self.as_one { l.across } else { !l.across && l.suits(w, h) })
    }
    /// Straightens out anything that can't be, such as after editing the file by hand.
    pub fn tidy(&mut self) {
        let mut ids = std::collections::HashSet::new();
        if !self.settings.swap.fits() { self.settings.swap = Swap { on: self.settings.swap.on, ..Swap::default() }; }
        self.layouts.retain(|l| !l.id.is_empty() && !l.zones.is_empty() && ids.insert(l.id.clone()));
        for l in &mut self.layouts {
            l.name = l.name.trim().chars().take(60).collect();
            if l.name.is_empty() { l.name = "Layout".into(); }
            (l.w, l.h) = (l.w.clamp(1, 60000), l.h.clamp(1, 60000));
            (l.gap, l.rim) = (l.gap.clamp(0, 200), l.rim.clamp(0, 200));
            l.zones.truncate(64);
            for z in &mut l.zones {
                let f = |v: f64| if v.is_finite() { v } else { 0. };
                z.w = f(z.w).clamp(0.004, 1.); z.h = f(z.h).clamp(0.004, 1.);
                z.x = f(z.x).clamp(0., 1. - z.w); z.y = f(z.y).clamp(0., 1. - z.h);
                if z.lock.is_some_and(|(a, b)| a == 0 || b == 0) { z.lock = None; }
            }
        }
        self.number();
        let known = |l: &Vec<Layout>, id: &str| l.iter().any(|x| x.id == id);
        self.screens.retain(|_, l| known(&self.layouts, l));
        if !self.layouts.iter().any(|l| l.across && l.id == self.across) { self.across = self.layouts.iter().find(|l| l.across).map(|l| l.id.clone()).unwrap_or_default(); }
        if self.across.is_empty() { self.as_one = false; }
        let mut exes = std::collections::HashSet::new();
        for a in &mut self.apps {
            a.exe = a.exe.trim().to_lowercase();
            if a.name.trim().is_empty() { a.name = a.exe.trim_end_matches(".exe").to_string(); }
            a.range = a.range.map(|r| r.clamp(1, 300));
            let l = &self.layouts;
            a.homes.retain(|id, z| l.iter().any(|x| x.id == *id && *z < x.zones.len()));
        }
        self.apps.retain(|a| !a.exe.is_empty() && exes.insert(a.exe.clone()));
        let s = &mut self.settings;
        (s.range, s.delay) = (s.range.clamp(1, 300), s.delay.clamp(0, 3000));
        let color = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit());
        for l in std::iter::once(&mut s.base).chain(self.apps.iter_mut().map(|a| &mut a.look)) { if !color(&l.color) { l.color = Look::default().color; } }
        // A shortcut without any of these would take a plain number key away from everything else.
        let k = &mut s.keys;
        if !(k.ctrl || k.alt || k.win) { (k.ctrl, k.alt) = (true, true); }
    }
}
/// "#rrggbb" the way Windows wants it.
pub fn bgr(c: &str) -> Option<u32> { let n = u32::from_str_radix(c.strip_prefix('#')?, 16).ok()?; Some((n & 0xff) << 16 | n & 0xff00 | n >> 16 & 0xff) }

#[cfg(test)]
mod tests {
    use super::*;
    const WIDE: Rect = Rect::new(0, 0, 5120, 1440);
    const UP: Rect = Rect::new(5120, -800, 1080, 2560);
    fn two() -> Config { let mut c = Config::default(); c.meet("wide", 5120, 1440); c.meet("up", 1080, 2560); c }

    #[test]
    fn neighbors_meet_on_every_size() {
        for (w, h) in [(5120, 1440), (3440, 1440), (2560, 1440), (3839, 1391), (1366, 728), (1080, 2560), (1080, 1920)] {
            let area = Rect::new(-w, 40, w, h);
            for l in starters(w, h).iter().filter(|l| l.id != "float") {
                let z = l.on(&area);
                assert_eq!(z.iter().map(Rect::area).sum::<i64>(), area.area(), "{} on {w}x{h}", l.name);
                for (i, a) in z.iter().enumerate() { for b in &z[i + 1..] { assert_eq!(a.overlap(b), 0, "{}", l.name); } }
            }
        }
    }
    #[test]
    fn real_sizes() {
        let s = starters(5120, 1440);
        assert_eq!(s[1].on(&WIDE), [Rect::new(0, 0, 840, 1440), Rect::new(840, 0, 3440, 1440), Rect::new(4280, 0, 840, 1440)]);
        assert_eq!(s[0].on(&WIDE).iter().map(|z| z.w).collect::<Vec<_>>(), [1707, 1706, 1707]);
        assert_eq!(s[5].on(&WIDE)[1], Rect::new(1600, 180, 1920, 1080));
    }
    #[test]
    fn spacing_only_where_zones_touch() {
        let mut l = starters(5120, 1440).remove(1);
        (l.gap, l.rim) = (10, 20);
        assert_eq!(l.on(&WIDE), [Rect::new(20, 20, 815, 1400), Rect::new(845, 20, 3430, 1400), Rect::new(4285, 20, 815, 1400)]);
        l = starters(5120, 1440).remove(5);
        (l.gap, l.rim) = (10, 0);
        assert_eq!(l.on(&WIDE)[1], Rect::new(1600, 180, 1920, 1080));
        l = starters(5120, 1440).remove(3);
        (l.gap, l.rim) = (8, 0);
        let z = l.on(&WIDE);
        assert_eq!((z[1].x - z[0].right(), z[2].y - z[1].bottom()), (8, 8));
    }
    #[test]
    fn each_screen_gets_its_own_kind() {
        let c = two();
        assert_eq!(c.layout(&c.screens["wide"]).unwrap().name, "21:9 center");
        assert_eq!(c.layout(&c.screens["up"]).unwrap().name, "Whole screen");
        assert_eq!(c.by_key(1, 5120, 1440).unwrap().id, "thirds");
        assert_eq!(c.by_key(2, 1080, 2560).unwrap().name, "Top and bottom");
        assert!(c.by_key(7, 5120, 1440).is_none() && c.by_key(0, 5120, 1440).is_none());
        assert_eq!(c.layout("up-two").unwrap().on(&UP)[1], Rect::new(5120, 480, 1080, 1280));
        let mut again = c.clone();
        assert!(!again.meet("wide", 5120, 1440));
        // The same screen in another place, or a new one of the same shape, reuses what's there.
        assert!(again.meet("other", 3840, 1080));
        assert_eq!(again.layouts.len(), c.layouts.len());
    }
    #[test]
    fn survives_a_round_trip_and_nonsense() {
        let mut c = two();
        c.apps.push(Profile { exe: "Notepad.EXE ".into(), homes: [("cine".to_string(), 2), ("cine2".to_string(), 0), ("thirds".to_string(), 9)].into(), ..Default::default() });
        c.apps.push(Profile { exe: "notepad.exe".into(), ..Default::default() });
        c.layouts[0].zones[0] = Zone { x: 5., y: f64::NAN, w: 0., h: 9., lock: Some((0, 4)) };
        c.settings.keys = Keys { on: true, ctrl: false, alt: false, shift: true, win: false };
        c.as_one = true;
        c.tidy();
        assert_eq!((c.apps.len(), c.apps[0].exe.as_str(), c.apps[0].homes.len()), (1, "notepad.exe", 1));
        let z = c.layouts[0].zones[0];
        assert!(z.x + z.w <= 1. && z.y == 0. && z.w > 0. && z.lock.is_none());
        assert!(c.settings.keys.ctrl && !c.as_one);
        assert_eq!(Config::parse(&serde_json::to_string(&c).unwrap()).unwrap(), c);
        assert_eq!(Config::parse("{}").unwrap(), Config::default());
        assert!(Config::parse("nope").is_err());
    }
    #[test]
    fn a_button_of_its_own() {
        let mut s = Settings::default();
        assert!(s.ways().button && s.zone_click.button == Button::Middle);
        s.zone_click.on = true;
        assert!(!s.ways().button && s.ways().double_click);
        s.zone_click.button = Button::Left; s.triggers.button = false;
        assert!(s.ways().button);
    }
    #[test]
    fn a_zone_as_a_place() {
        let mut c = two();
        let at = [("wide".to_string(), WIDE), ("up".to_string(), UP)];
        assert_eq!(c.spot("cine", 1, "wide", &at), Some(Rect::new(840, 0, 3440, 1440)));
        assert_eq!(c.spot("up-two", 1, "up", &at), Some(Rect::new(5120, 480, 1080, 1280)));
        assert_eq!((c.spot("cine", 3, "wide", &at), c.spot("cine", 1, "gone", &at), c.spot("no", 0, "wide", &at)), (None, None, None));
        c.layouts[0].across = true;
        assert_eq!(c.spot("thirds", 0, "", &at[..1]).map(|r| r.w), Some(1707));
    }
    #[test]
    fn the_shortcut_for_another_zone_never_takes_an_ordinary_click() {
        let mut c = two();
        assert_eq!(c.settings.swap, Swap::default());
        for bad in [Swap { vk: 1, ..Swap::default() }, Swap { ctrl: false, win: false, ..Swap::default() }, Swap { vk: 0, ..Swap::default() }] { c.settings.swap = Swap { on: false, ..bad }; c.tidy(); assert_eq!(c.settings.swap, Swap { on: false, ..Swap::default() }); }
        let key = Swap { vk: 0x5a, name: "Z".into(), ..Swap::default() };
        c.settings.swap = key.clone(); c.tidy();
        assert_eq!(c.settings.swap, key);
    }
    #[test]
    fn shortcuts_follow_the_order_of_the_list() {
        let mut c = two();
        let order = |c: &Config| (1..=4).filter_map(|k| c.by_key(k, 5120, 1440).map(|l| l.id.clone())).collect::<Vec<_>>();
        let was = order(&c);
        let (a, b) = (c.layouts.iter().position(|l| l.id == was[0]).unwrap(), c.layouts.iter().position(|l| l.id == was[2]).unwrap());
        c.layouts.swap(a, b);
        // As an older version kept it.
        for l in &mut c.layouts { l.key = 9 - l.key; }
        c.tidy();
        assert_eq!(order(&c), [&was[2], &was[1], &was[0]].into_iter().chain(&was[3..]).cloned().collect::<Vec<_>>());
        assert_eq!(c.by_key(1, 1080, 2560).unwrap().key, 1);
    }
    #[test]
    fn hidden_layouts_are_left_out() {
        let mut c = two();
        for l in &mut c.layouts { l.hidden = l.id == "cine" || l.id == "thirds"; }
        c.tidy();
        assert!(c.by_key(1, 5120, 1440).is_some_and(|l| l.id != "cine" && l.id != "thirds"));
        assert!(c.meet("new", 5120, 1440) && c.screens["new"] == "wide", "{:?}", c.screens);
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!((text.matches("hidden").count(), Config::parse(&text).unwrap()), (2, c));
    }
    #[test]
    fn settings_of_the_zones_app_come_along() {
        let mut v = serde_json::to_value(two()).unwrap();
        v["settings"]["theme"] = "dark".into(); v["settings"]["paused"] = true.into(); v["on"] = true.into();
        let c = Config::from_zones_app(&v.to_string()).unwrap();
        assert!(!c.on && c.layouts == two().layouts && c.screens == two().screens);
        assert!(Config::from_zones_app("{}").is_none() && Config::from_zones_app("nope").is_none());
    }
    #[test]
    fn a_missing_layout_is_replaced() {
        let mut c = two();
        c.layouts.retain(|l| l.id != "cine");
        c.tidy();
        assert!(!c.screens.contains_key("wide"));
        assert!(c.meet("wide", 5120, 1440));
        assert_eq!(c.screens["wide"], "thirds");
    }
    #[test]
    fn profiles_and_what_everything_else_gets() {
        let mut c = two();
        c.settings.base.mode = Mode::Alone;
        c.apps.push(Profile { exe: "a.exe".into(), look: Look { mode: Mode::Borderless, ..Default::default() }, range: Some(40), ..Default::default() });
        assert_eq!((c.look("a.exe").mode, c.look("b.exe").mode, c.range("a.exe"), c.range("b.exe")), (Mode::Borderless, Mode::Alone, 40, 10));
        // Settings from before that was a choice.
        assert!(serde_json::from_str::<Profile>(r#"{"exe":"a.exe","mode":"borderless"}"#).unwrap().look.bar);
        assert!(!serde_json::from_str::<Profile>(r#"{"exe":"a.exe","mode":"borderless","bar":false}"#).unwrap().look.bar);
    }
    #[test]
    fn names_and_ids_stay_apart() {
        let c = two();
        assert_eq!((c.free_id("cine").as_str(), c.free_id("new").as_str()), ("cine-1", "new"));
        assert_eq!((c.free_name("21:9 center").as_str(), c.free_name("New").as_str()), ("21:9 center 2", "New"));
    }
    #[test]
    fn colors() { assert_eq!((bgr("#112233"), bgr("112233")), (Some(0x332211), None)); }
}
