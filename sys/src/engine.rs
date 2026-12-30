//! Watches which windows are open and gives each the profile made for it.
//!
//! One thread that looks around once a second, and five times a second at which window is in use.
//! No hooks. Everything it changes is remembered, so it can be put back.
use crate::{clone::{Clone, Look}, sound, win, window::{self, Before, Id, Trouble, Win}};
use edgeless_core::{detect::{self, App, Known}, games, geometry, model::*};
use serde::{Deserialize, Serialize};
use zones_sys::{bar::{Ask, Spot, Top}, service};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{mpsc::{channel, Receiver, RecvTimeoutError, Sender}, Arc, Mutex},
    time::{Duration, Instant},
};

pub enum Msg {
    /// The settings changed.
    Config,
    /// The shortcut: turns the window in use borderless, or puts it back.
    Toggle,
    /// By hand, for one window. Without a profile it gets the one made for it, or the standard one.
    Apply(Id),
    Restore(Id),
    /// By hand, for every open window of a profile.
    ApplyProfile(String),
    RestoreProfile(String),
    /// This program is about to get a profile, but what's open now waits until the user is ready.
    NotYet(String),
    /// Something was done with the slim title bar over a borderless window.
    Bar(Ask),
    /// The open windows of a profile go to this zone.
    ToZone(String, Spot),
    /// Games may have been installed.
    Known(Known),
    Quit(Sender<()>),
}
pub enum Out {
    Status,
    /// A game without a profile.
    Offer(Offer),
    /// Something to tell the user after the shortcut was used.
    Say(String),
}
#[derive(Clone, Serialize)]
pub struct Offer { pub id: Id, pub app: App }

#[derive(Clone, Serialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Open {
    pub id: Id,
    pub title: String,
    pub exe: String,
    pub path: String,
    /// The profile it has or would get.
    pub profile: Option<String>,
    pub on: bool,
    pub game: bool,
    /// Edgeless would be allowed to change it, but the user put it back by hand.
    pub released: bool,
    /// Counting down the profile's delay.
    pub waiting: bool,
    pub trouble: Option<Trouble>,
    pub rect: Rect,
    pub client: (i32, i32),
    /// The zone it was put in, when that's not the area of its profile.
    pub moved: Option<Size>,
}
#[derive(Clone, Serialize, PartialEq, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status { pub windows: Vec<Open>, pub screens: Vec<Screen>, pub hotkey_ok: bool, pub front: Id, /** False until the open windows have been looked at. */ pub looked: bool }

pub struct Shared { pub config: Mutex<Config>, pub status: Mutex<Status>, pub dir: PathBuf }
impl Shared {
    pub fn save(&self, c: &Config) -> Result<(), String> { write_file(&self.dir.join("config.json"), &serde_json::to_string_pretty(c).map_err(|e| e.to_string())?) }
    fn backups_dir(&self) -> PathBuf { self.dir.join("backups") }
    /// Newest first.
    pub fn backups(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.backups_dir()).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(".json")).collect();
        v.sort_by(|a, b| b.cmp(a));
        v
    }
    pub fn read_backup(&self, name: &str) -> Result<Config, String> {
        if !self.backups().iter().any(|b| b == name) { return Err("That backup is gone".into()); }
        Config::parse(&std::fs::read_to_string(self.backups_dir().join(name)).map_err(|e| e.to_string())?)
    }
    /// Copies what's saved now, before it's replaced. At most one every ten minutes unless `always`.
    pub fn back_up(&self, always: bool) {
        let old = self.backups();
        let recent = || Some(std::fs::metadata(self.backups_dir().join(old.first()?)).ok()?.modified().ok()?.elapsed().ok()? < Duration::from_secs(600));
        let Ok(now) = std::fs::read_to_string(self.dir.join("config.json")) else { return };
        if Config::parse(&now).is_err() || (!always && recent() == Some(true)) { return; }
        if old.first().and_then(|b| std::fs::read_to_string(self.backups_dir().join(b)).ok()).is_some_and(|b| b == now) { return; }
        let _ = write_file(&self.backups_dir().join(format!("{}.json", win::stamp())), &now);
        for b in self.backups().iter().skip(40) { let _ = std::fs::remove_file(self.backups_dir().join(b)); }
    }
}
/// Never leaves a half-written file behind.
pub fn write_file(path: &std::path::Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(&tmp, text)).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
}

/// What has to survive a restart: how changed windows were, and which programs are muted.
#[derive(Serialize, Deserialize, Default, PartialEq, Clone)]
#[serde(default)]
struct Kept { windows: Vec<Before>, muted: Vec<String>, moved: Vec<(Id, u32, Size)>, /** The zone each profile was in last, for when it's opened again. */ last: BTreeMap<String, Size> }

/// A window Edgeless has changed.
struct Held {
    before: Before,
    exe: String,
    /// The profile it came from, or none after the shortcut on a window without one.
    profile: Option<String>,
    does: Profile,
    goal: Rect,
    /// Where it really ended up, with the frame's shadow counted in. For a clone: where the real window is.
    at: Rect,
    /// Its own window was changed, not just copied.
    shaped: bool,
    tries: u32,
    since: Instant,
    trouble: Option<Trouble>,
    /// The screen it was on, for profiles that use that one.
    screen: String,
    clone: Option<Clone>,
    /// The zone it was put in, or the side of the screen, instead of the area of its profile.
    moved: Option<Size>,
}
/// Taken out of its borderless area by the slim title bar. Maximizing it brings it back there.
struct TakenOut { profile: String, before: Before, zoomed: bool, looks: u8, moved: Option<Size>, /** At the side of the screen, put there by Windows, and how often it was seen there since. */ snapped: bool, snaps: u8 }
/// Being dragged out right now, and where that began. Escape puts it back.
struct Pulled { id: Id, at: Rect, since: Instant, still: u8 }
/// Was just put in a zone the user chose. `was`: the zone it was in before that, if any.
struct Trial { id: Id, pid: u32, exe: String, was: Option<Size>, since: Instant }
struct Info { seen: Seen, first: Instant, matched: Option<Instant>, rect: Rect, steady: u32 }

struct Engine<F: Fn(Out)> {
    shared: Arc<Shared>,
    out: F,
    known: Known,
    matcher: Matcher,
    config: Config,
    screens: Vec<Screen>,
    /// The same screens as zones know them.
    spots: Vec<(String, zones_core::Rect)>,
    info: HashMap<(Id, u32), Info>,
    held: HashMap<Id, Held>,
    /// Windows the user put back, left alone until they say otherwise.
    released: HashSet<Id>,
    out_by_bar: HashMap<Id, TakenOut>,
    pulled: Option<Pulled>,
    trial: Option<Trial>,
    /// Programs already asked about since Edgeless started.
    offered: HashSet<String>,
    front: Id,
    muted: HashSet<String>,
    kept: Kept,
    /// What `state.json` holds.
    written: String,
    tick: Duration,
    /// Something here is hiding or keeping in the pointer.
    pointing: bool,
    /// The taskbar slides away by itself, and comes back when the pointer touches its edge.
    sliding: bool,
}

/// The screens by the names zones use, with the part that's free. `fresh`: they may have been plugged in differently.
fn spots(fresh: bool) -> Vec<(String, zones_core::Rect)> { if fresh { zones_sys::win::forget_screens(); } zones_sys::win::screens().into_iter().map(|s| (s.id, s.work)).collect() }
/// How often a window that moves itself away is put back before giving up.
const TRIES: u32 = 5;

impl<F: Fn(Out)> Engine<F> {
    fn does(&self, id: Option<&str>, moved: Option<&Size>) -> Profile {
        let plain = Profile::default();
        let p = id.and_then(|i| self.config.profile(i)).unwrap_or(&plain);
        let own = self.config.settle(p, &self.spots).effect();
        // Another zone, while that's there.
        let there = moved.map(|m| self.config.settle(&Profile { size: m.clone(), ..p.clone() }, &self.spots).effect());
        there.filter(|t| matches!(t.size, Size::Area { .. })).unwrap_or(own)
    }

    /// The area a profile asks for, or nothing while its screen is away.
    fn area(&self, p: &Profile, before: &Before, screen: &str) -> Option<Rect> {
        match &p.size {
            Size::Current | Size::Saved { .. } => self.screens.iter().find(|s| s.id == screen).or_else(|| geometry::screen_of(&self.screens, &before.rect)).or(self.screens.iter().find(|s| s.primary)).map(|s| s.rect),
            // Only still a zone when the screen it's on isn't there.
            Size::Zone { .. } => None,
            Size::Screen { id } => self.screens.iter().find(|s| s.id == *id).map(|s| s.rect),
            Size::Area { rect } => self.screens.iter().any(|s| s.rect.overlap(rect) > 0).then_some(*rect),
        }
    }

    fn apply(&mut self, id: Id, pid: u32, exe: &str, profile: Option<String>, moved: Option<Size>) -> Option<Trouble> {
        self.released.remove(&id);
        if self.out_by_bar.remove(&id).is_some() { self.tell_away(); }
        let does = self.does(profile.as_deref(), moved.as_ref());
        // How it was before the first change, also when that was in an earlier run.
        let mut h = match self.held.remove(&id) {
            Some(h) => h,
            None => {
                // If it's in a zone, it gets its own frame back there before anything about it is remembered.
                zones_sys::service::hand_over(id);
                let b = self.kept.windows.iter().find(|b| b.same_window(id, pid)).cloned().or_else(|| Before::of(id, pid));
                let Some(before) = b else { zones_sys::service::hand_back(id); return Some(Trouble::Failed) };
                let screen = geometry::screen_of(&self.screens, &before.rect).map(|s| s.id.clone()).unwrap_or_default();
                Held { before, exe: exe.into(), profile: None, does: does.clone(), goal: Rect::default(), at: Rect::default(), shaped: false, tries: 0, since: Instant::now(), trouble: None, screen, clone: None, moved: None }
            }
        };
        h.profile = profile;
        h.moved = moved;
        h.does = does;
        h.tries = 0;
        self.place(&mut h, false);
        let t = h.trouble;
        zones_sys::log!("{exe} borderless{} at {:?}{}", if h.profile.is_some() { " by its profile" } else { "" }, h.goal, t.map_or(String::new(), |t| format!(", but: {t:?}")));
        self.held.insert(id, h);
        self.remember();
        t
    }

    fn goal(&self, h: &Held) -> Option<Rect> {
        let area = self.area(&h.does, &h.before, &h.screen)?;
        // A clone goes by the picture as it is now. Anything else has already
        // changed the window, so it goes by how it was.
        let client = match window::inside(h.before.id).filter(|c| h.does.mode == Mode::Clone && !h.shaped && c.w > 0) {
            Some(c) => (c.w, c.h),
            None => h.before.client,
        };
        if h.does.mode == Mode::Clone { return Some(geometry::target_cropped(area, &h.does.offsets, h.does.fit, client, &h.does.crop, h.does.crop_gap)); }
        Some(geometry::target(area, &h.does.offsets, h.does.fit, client))
    }

    fn place(&self, h: &mut Held, firm: bool) {
        h.since = Instant::now();
        if h.does.mode == Mode::Clone && h.shaped {
            // It was changed directly until now.
            if let Err(t) = window::restore(&h.before) { h.trouble = Some(t); return; }
            h.shaped = false;
        }
        let Some(goal) = self.goal(h) else { h.trouble = Some(Trouble::NoScreen); return };
        h.goal = goal;
        if h.does.mode == Mode::Clone {
            h.at = window::tuck(h.before.id, h.goal).unwrap_or_default();
            let look = Look { to: h.goal, crop: h.does.crop, hide: h.does.hide_cursor, keep: h.does.keep_cursor };
            match &h.clone {
                Some(c) if c.alive() => c.set(look),
                _ => h.clone = Some(Clone::start(h.before.id, look)),
            }
            h.trouble = None;
            return;
        }
        h.clone = None;
        h.shaped = true;
        match window::shape(h.before.id, &h.before, &h.does, h.goal, firm) {
            Ok(at) => { h.at = at; h.trouble = None; }
            Err(t) => { if h.at == Rect::default() { h.at = h.goal; } h.trouble = Some(t); }
        }
    }

    fn restore(&mut self, id: Id) -> Option<Trouble> {
        let Some(mut h) = self.held.remove(&id) else { return None };
        h.clone = None;
        let r = window::restore(&h.before);
        zones_sys::service::hand_back(id);
        self.kept.windows.retain(|b| b.id != id);
        zones_sys::log!("{} has its frame back", h.exe);
        self.focus(true);
        self.remember();
        r.err()
    }

    /// The user put it back, so next time it opens in its own area.
    fn forget(&mut self, id: Id) { if let Some(p) = self.held.get(&id).and_then(|h| h.profile.as_ref()) { self.kept.last.remove(p); } }
    fn remember(&mut self) {
        let mut k = Kept { windows: self.held.values().map(|h| h.before.clone()).collect(), muted: self.muted.iter().cloned().collect(), moved: self.held.values().filter_map(|h| Some((h.before.id, h.before.pid, h.moved.clone()?))).collect(), last: self.kept.last.clone() };
        for h in self.held.values() {
            let Some(p) = h.profile.as_deref().and_then(|p| self.config.profile(p)) else { continue };
            match &h.moved { Some(m) if p.in_zones => { k.last.insert(p.id.clone(), m.clone()); } _ => { k.last.remove(&p.id); } }
        }
        k.last.retain(|p, _| self.config.profile(p).is_some_and(|p| p.in_zones));
        // From an earlier run, still open and not picked up again yet.
        for b in &self.kept.windows { if !k.windows.iter().any(|x| x.id == b.id) && window::exists(b.id, b.pid) { k.windows.push(b.clone()); } }
        for m in &self.kept.moved { if !self.held.contains_key(&m.0) && k.windows.iter().any(|b| b.same_window(m.0, m.1)) { k.moved.push(m.clone()); } }
        k.windows.sort_by_key(|b| b.id);
        k.moved.sort_by_key(|m| m.0);
        k.muted.sort();
        self.kept = k;
        self.write();
        self.bars();
    }
    /// Tells which windows get a slim title bar.
    fn bars(&self) {
        let mut t: Vec<Top> = self.held.iter().filter(|(_, h)| h.shaped && h.does.has_bar() && matches!(h.trouble, None | Some(Trouble::Fights))).map(|(id, h)| {
            let l = &h.does.bar_look;
            Top { id: *id, range: l.range, look: zones_core::model::Look { paint: l.paint, color: l.color.clone(), ..Default::default() } }
        }).collect();
        t.sort_by_key(|t| t.id);
        service::bars(t);
        // Ones that can be put in a zone: borderless already, or an ordinary window for as long as nothing else makes it borderless.
        let can = |p: Option<&str>, on: bool| p.and_then(|p| self.config.profile(p)).is_some_and(|p| p.in_zones && (p.enabled || on));
        let mut all: std::collections::BTreeSet<Id> = self.held.iter().filter(|(_, h)| can(h.profile.as_deref(), true)).map(|(i, _)| *i).collect();
        all.extend(self.info.iter().filter(|((i, _), _)| !self.held.contains_key(i) && (self.released.contains(i) || !self.config.settings.auto)).filter(|(_, i)| can(self.matcher.find(&i.seen), false)).map(|((i, _), _)| *i));
        zones_sys::engine::roaming(all);
        zones_sys::engine::games(self.held.iter().filter(|(_, h)| h.profile.as_deref().and_then(|p| self.config.profile(p)).is_some_and(|p| p.game)).map(|(i, _)| *i).collect());
    }
    /// Puts a window in a zone, with everything else the way its profile says.
    fn to_zone(&mut self, id: Id, s: Spot) {
        let Some((exe, pid, found)) = self.info.iter().find(|(k, _)| k.0 == id).map(|(k, i)| (i.seen.exe.clone(), k.1, self.matcher.find(&i.seen).map(String::from))) else { return };
        let was = self.held.get(&id).map(|h| h.moved.clone());
        let profile = match self.held.get(&id) { Some(h) => h.profile.clone(), None => self.out_by_bar.get(&id).map(|o| o.profile.clone()).or(found) };
        // Without a profile only when it's borderless already, by the shortcut.
        if was.is_none() && profile.is_none() { return; }
        if !s.asked && !profile.as_deref().and_then(|p| self.config.profile(p)).is_some_and(|p| p.in_zones) { return; }
        let Some(r) = self.config.zones.spot(&s.layout, s.zone, &s.screen, &self.spots) else { return };
        if self.pulled.as_ref().is_some_and(|p| p.id == id) { self.pulled = None; }
        let moved = Some(Size::Zone { layout: s.layout, zone: s.zone, screen: s.screen });
        if !self.held.contains_key(&id) {
            let known = self.out_by_bar.get(&id).map(|o| o.before.clone()).or_else(|| self.kept.windows.iter().find(|b| b.same_window(id, pid)).cloned());
            let Some(b) = known.or_else(|| Before::of(id, pid)).map(Before::small) else { return };
            let b = match s.normal { Some(n) => b.at(Rect::new(n.x, n.y, n.w, n.h)), None => b };
            self.kept.windows.retain(|x| x.id != id);
            self.kept.windows.push(b);
            service::hand_over(id);
            // Straight from maximized to its place, without showing its old size in between.
            if window::zoomed(id) { let _ = zones_sys::win::settle_at(id, r); }
        }
        self.apply(id, pid, &exe, profile, moved);
        self.trial = was.filter(|_| s.asked).map(|was| Trial { id, pid, exe, was, since: Instant::now() });
    }
    /// Some apps don't get as small as a zone is. One that was just put there goes back to where it was.
    fn judge(&mut self) {
        if !self.trial.as_ref().is_some_and(|t| t.since.elapsed() > Duration::from_millis(1500)) { return; }
        let t = self.trial.take().unwrap();
        let Some(h) = self.held.get(&t.id).filter(|h| h.shaped && h.does.mode == Mode::Modify && !window::minimized(t.id)) else { return };
        let (g, Some(r)) = (h.goal, zones_sys::win::seen(t.id)) else { return };
        if r.w <= g.w + g.w / 10 + 8 && r.h <= g.h + g.h / 10 + 8 { return; }
        let (profile, name) = (h.profile.clone(), h.profile.as_deref().and_then(|p| self.config.profile(p)).map_or(t.exe.clone(), |p| p.name.clone()));
        zones_sys::log!("{} doesn't fit there: {}x{} for {}x{}, so it goes back", t.exe, r.w, r.h, g.w, g.h);
        self.apply(t.id, t.pid, &t.exe, profile, t.was);
        service::say(t.id, format!("{name} doesn’t get that small, so it went back"));
    }
    /// The frame comes back, at its ordinary size. `to`: under the mouse instead, held at that spot, all in one step.
    fn take_out(&mut self, id: Id, to: Option<(Rect, (i32, i32))>) {
        let Some(h) = self.held.remove(&id) else { return };
        if let Some(p) = &h.profile { self.kept.last.remove(p); }
        zones_sys::log!("{} taken out by its title bar", h.exe);
        let before = h.before.clone().small();
        let _ = window::restore(&before.clone().at(to.map_or(before.rect, |t| t.0)));
        if let Some(profile) = h.profile.clone() { self.out_by_bar.insert(id, TakenOut { profile, before, zoomed: window::zoomed(id), looks: 0, moved: h.moved.clone(), snapped: zones_sys::win::snapped(id), snaps: 0 }); self.tell_away(); }
        service::hand_back(id);
        // First the drag, then everything that can wait.
        if let Some((_, grip)) = to { if let Some(at) = window::place(id) { self.pulled = Some(Pulled { id, at, since: Instant::now(), still: 0 }); service::carry(id, grip); } }
        self.released.insert(id);
        self.kept.windows.retain(|b| b.id != id);
        self.focus(true);
        self.remember();
    }
    fn tell_away(&self) { zones_sys::engine::away(self.out_by_bar.keys().copied().collect()); }
    /// Borderless again, the way its profile says.
    fn bring_back(&mut self, id: Id) {
        let Some(o) = self.out_by_bar.remove(&id) else { return };
        self.tell_away();
        if self.config.profile(&o.profile).is_none() { return; }
        let Some((exe, pid)) = self.info.iter().find(|(k, _)| k.0 == id).map(|(k, i)| (i.seen.exe.clone(), k.1)) else { return };
        // How it was is known from the first time. A maximized window can't tell.
        self.kept.windows.retain(|x| x.id != id);
        self.kept.windows.push(o.before);
        self.apply(id, pid, &exe, Some(o.profile), o.moved);
    }
    fn from_bar(&mut self, a: Ask) {
        match a {
            Ask::Release(id) => self.take_out(id, None),
            Ask::DragOut(id, part, y) => {
                let Some(r) = self.held.get(&id).map(|h| h.before.rect) else { return };
                let (c, grip) = (zones_sys::win::cursor(), zones_sys::bar::grip(id, r.w, part, y));
                self.take_out(id, Some((Rect::new(c.0 - grip.0, c.1 - grip.1, r.w, r.h), grip)));
            }
            Ask::Place(id, s) => self.to_zone(id, s),
            _ => {}
        }
    }
    /// What became of windows the slim title bar let go of.
    fn after_bar(&mut self) {
        if let Some(p) = &mut self.pulled {
            let over = p.since.elapsed() > Duration::from_millis(150) && zones_sys::win::moving() != Some(p.id) && !zones_sys::bar::carrying() && !zones_sys::bar::holding(p.id);
            p.still = if over { p.still + 1 } else { 0 };
            // Seen a few times, so the other side has had a look at how it ended.
            if p.still > 2 {
                let (id, at) = (p.id, p.at);
                self.pulled = None;
                // Given up with Escape, or not really moved.
                if zones_sys::bar::escaped(id) || window::place(id).is_some_and(|r| r.near(&at, 1)) { self.bring_back(id); }
                // Wherever it is now, it was put there by this drag.
                else if let Some(o) = self.out_by_bar.get_mut(&id) { o.snapped = false; }
            }
            return;
        }
        let mut there = vec![];
        let up: Vec<Id> = self.out_by_bar.iter_mut().filter_map(|(id, o)| {
            let z = window::zoomed(*id);
            // One that can go to zones may be on its way to one, so that gets a moment.
            let wait = z && !o.zoomed && o.looks == 0 && self.config.zones.on && self.config.profile(&o.profile).is_some_and(|p| p.in_zones);
            o.looks = wait as u8;
            if wait { return None; }
            let up = z && !o.zoomed;
            o.zoomed = z;
            // Windows put it at the side or in a corner: that's its area now.
            let side = !z && !window::minimized(*id) && zones_sys::win::snapped(*id);
            if !side { o.snapped = false; }
            o.snaps = if side && !o.snapped && zones_sys::win::moving().is_none() && !zones_sys::win::pressed() { o.snaps + 1 } else { 0 };
            if o.snaps > 1 { if let Some(r) = zones_sys::win::seen(*id) { there.push((*id, r)); } }
            // Its last ordinary place is the one it gets back later.
            if let Some(r) = window::place(*id).filter(|_| !z && !side && !window::minimized(*id)) { o.before.rect = r; }
            up.then_some(*id)
        }).collect();
        for id in up { self.bring_back(id); }
        for (id, r) in there {
            if let Some(o) = self.out_by_bar.get_mut(&id) { o.moved = Some(Size::Area { rect: Rect::new(r.x, r.y, r.w, r.h) }); }
            // An ordinary window at that place, so Windows doesn't move it along with the ones next to it.
            service::hand_over(id);
            let _ = zones_sys::win::settle_at(id, r);
            self.bring_back(id);
        }
    }

    fn write(&mut self) {
        let text = serde_json::to_string(&self.kept).unwrap_or_default();
        if text != self.written && write_file(&self.shared.dir.join("state.json"), &text).is_ok() { self.written = text; }
    }

    /// Everything that depends on which window is in use: taskbar, sound and pointer.
    fn focus(&mut self, all: bool) {
        let now = window::front();
        // While a zone is being chosen it's still the same app that counts, but its pointer is free.
        if zones_sys::swap::open() != 0 {
            if self.pointing { window::clip(None); self.pointing = false; }
            window::pointer(true);
            return;
        }
        let changed = now != self.front;
        self.front = now;
        if changed { window::raise_pinned(); }
        let here = self.held.get(&now).filter(|h| h.trouble.is_none() || h.trouble == Some(Trouble::Fights));

        // Keeping the pointer in also means it can't call up a taskbar that hides itself. Hiding that
        // for real leaves the whole window in reach, down to its last row of pixels.
        let hide_bar = match here {
            Some(h) => h.does.hide_taskbar || (self.sliding && h.does.keep_cursor),
            None => self.held.values().any(|h| h.does.hide_taskbar && !h.does.taskbar_back && h.trouble.is_none() && !window::minimized(h.before.id)),
        };
        window::taskbar(!hide_bar);

        // The pointer is checked every time, because Windows lets it out again by itself.
        let direct = here.filter(|h| h.does.mode == Mode::Modify);
        let cloning = here.is_some_and(|h| h.does.mode == Mode::Clone);
        if !cloning {
            let keep = direct.filter(|h| h.does.keep_cursor);
            let hide = direct.is_some_and(|h| h.does.hide_cursor);
            if let Some(h) = keep {
                let r = window::inside(h.before.id);
                window::clip(if self.sliding { r.map(window::off_taskbar) } else { r });
            }
            else if self.pointing { window::clip(None); }
            self.pointing = keep.is_some();
            // A clone's own thread does this for itself, and stops doing it when it's not in use.
            if hide || !self.held.values().any(|h| h.clone.is_some()) { window::pointer(!hide); }
        } else { self.pointing = false; }

        if changed || all {
            let here_exe = here.map(|h| h.exe.clone());
            let quiet: HashSet<String> = self.held.values().filter(|h| h.does.mute && Some(&h.exe) != here_exe.as_ref()).map(|h| h.exe.clone()).collect();
            // Repeated while it's in the background: it may have only just started making sound.
            for e in &quiet { sound::mute(e, true); }
            let back: Vec<String> = self.muted.difference(&quiet).cloned().collect();
            for e in &back { sound::mute(e, false); }
            if quiet != self.muted { self.muted = quiet; self.remember(); }
        }
    }

    fn look(&mut self) {
        let screens = window::screens();
        // All screens gone means they're asleep or being changed, so nothing is moved.
        if !screens.is_empty() && screens != self.screens { self.screens = screens; self.spots = spots(true); self.redo(); }
        self.sliding = window::taskbar_slides();
        let wins = window::all();
        let now = Instant::now();
        let open: HashSet<Id> = wins.iter().map(|w| w.id).collect();
        self.info.retain(|k, _| open.contains(&k.0) || window::exists(k.0, k.1));
        self.released.retain(|i| window::exists_any(*i));
        if self.out_by_bar.keys().any(|i| !window::exists_any(*i)) { self.out_by_bar.retain(|i, _| window::exists_any(*i)); self.tell_away(); }
        let gone: Vec<Id> = self.held.iter().filter(|(i, h)| !window::exists(**i, h.before.pid)).map(|(i, _)| *i).collect();
        for g in gone { self.held.remove(&g); zones_sys::service::hand_back(g); self.kept.windows.retain(|b| b.id != g); }

        let mut list = vec![];
        let mut offers = vec![];
        for w in &wins {
            let i = self.info.entry((w.id, w.pid)).or_insert_with(|| {
                let path = win::path_of(w.pid).unwrap_or_default();
                let exe = if path.is_empty() { win::exe_of(w.pid).unwrap_or_default() } else { win::file_name(&path) };
                Info { seen: Seen { exe, path, title: String::new(), class: w.class.clone() }, first: now, matched: None, rect: w.rect, steady: 0 }
            });
            i.seen.title = w.title.clone();
            i.steady = if i.rect == w.rect { i.steady + 1 } else { 0 };
            i.rect = w.rect;
            if ["applicationframehost.exe", "textinputhost.exe", "explorer.exe"].contains(&i.seen.exe.as_str()) && w.class != "CabinetWClass" { continue; }
            let (seen, first, steady) = (i.seen.clone(), i.first, i.steady);
            let id = self.matcher.find(&seen).map(String::from);
            let p = id.as_deref().and_then(|x| self.config.profile(x)).filter(|p| p.enabled);
            let since = match (p, i.matched) { (None, _) => { i.matched = None; now } (_, Some(t)) => t, (_, None) => { i.matched = Some(now); now } };
            let game = p.is_some_and(|p| p.game) || detect::is_game(&seen, &self.known);

            let mut waiting = false;
            if let Some(p) = p.filter(|_| self.config.settings.auto && !self.held.contains_key(&w.id) && !self.released.contains(&w.id)) {
                let left = Duration::from_secs(p.delay as u64).saturating_sub(now.duration_since(since));
                waiting = !left.is_zero();
                // A splash screen has no edges and is small. The real window comes after it.
                let ours = self.kept.windows.iter().any(|b| b.same_window(w.id, w.pid));
                let splash = w.bare && !ours && w.rect.w < 1000 && w.rect.h < 700 && first.elapsed() < Duration::from_secs(20);
                if left.is_zero() && steady >= 1 && !splash && !w.minimized {
                    let pid = w.pid;
                    // Also in the zone it was in before Edgeless was restarted.
                    let moved = self.kept.moved.iter().find(|m| (m.0, m.1) == (w.id, pid)).map(|m| m.2.clone())
                        .or_else(|| id.as_ref().filter(|p| self.config.zones.settings.reopen != zones_core::model::Reopen::Never && !self.held.values().any(|h| h.profile.as_ref() == Some(p))).and_then(|p| self.kept.last.get(p)).cloned());
                    self.apply(w.id, pid, &seen.exe, id.clone(), moved);
                }
            } else if id.is_none() && game && self.config.settings.auto && self.config.settings.offer && !self.held.contains_key(&w.id) && !self.released.contains(&w.id) {
                let known = self.offered.contains(&seen.exe) || self.config.settings.ignored.iter().any(|a| a.exe == seen.exe);
                let big = w.rect.w >= 600 && w.rect.h >= 400;
                if !known && big && steady >= 2 && first.elapsed() > Duration::from_secs(3) && !w.minimized {
                    self.offered.insert(seen.exe.clone());
                    offers.push(Offer { id: w.id, app: app_of(&seen) });
                }
            }

            // Still where it belongs?
            if let Some(mut h) = self.held.remove(&w.id) {
                self.tend(&mut h, w, steady);
                self.held.insert(w.id, h);
            }
            let h = self.held.get(&w.id);
            list.push(Open {
                id: w.id, title: w.title.clone(), exe: seen.exe, path: seen.path, profile: h.map_or(id, |h| h.profile.clone()), game, released: self.released.contains(&w.id), waiting,
                on: h.is_some_and(|h| !matches!(h.trouble, Some(Trouble::Admin | Trouble::Busy | Trouble::NoScreen | Trouble::Failed))), trouble: h.and_then(|h| h.trouble),
                rect: window::place(w.id).unwrap_or(w.rect), client: h.filter(|h| h.shaped).map_or_else(|| window::inside(w.id).map_or((0, 0), |c| (c.w, c.h)), |h| h.before.client),
                moved: h.and_then(|h| h.moved.clone()),
            });
        }
        self.focus(true);
        self.remember();
        let s = Status { windows: list, screens: self.screens.clone(), hotkey_ok: win::HOTKEY_OK.load(std::sync::atomic::Ordering::SeqCst), front: self.front, looked: true };
        let mut cur = self.shared.status.lock().unwrap();
        if *cur != s {
            *cur = s;
            drop(cur);
            (self.out)(Out::Status);
        } else { drop(cur); }
        for o in offers { (self.out)(Out::Offer(o)); }
    }

    fn tend(&self, h: &mut Held, w: &Win, steady: u32) {
        // While the user drags it by its own title bar, it's left to them.
        if w.minimized || zones_sys::win::moving() == Some(w.id) { return; }
        let Some(goal) = self.goal(h) else { h.trouble = Some(Trouble::NoScreen); return };
        // A screen came back or changed its size.
        if goal != h.goal || h.trouble == Some(Trouble::NoScreen) { h.tries = 0; return self.place(h, false); }
        if h.does.mode == Mode::Clone {
            if !h.clone.as_ref().is_some_and(|c| c.alive()) { h.trouble = Some(Trouble::Failed); return; }
            // The game changed its size or place: back behind the copy, unless it insists.
            if window::place(h.before.id).is_some_and(|r| r != h.at) && steady >= 1 && h.tries < TRIES { h.tries += 1; h.at = window::tuck(h.before.id, h.goal).unwrap_or(h.at); }
            if h.since.elapsed() > Duration::from_secs(60) { h.tries = 0; h.since = Instant::now(); }
            return;
        }
        if matches!(h.trouble, Some(Trouble::Admin | Trouble::Failed)) { return; }
        if h.trouble == Some(Trouble::Busy) { return self.place(h, false); }
        if window::holds(h.before.id, &h.before, &h.does, h.at) {
            if h.trouble == Some(Trouble::Fights) { h.trouble = None; }
            // Quiet for a minute: whatever comes next is a new change, not the same fight.
            if h.since.elapsed() > Duration::from_secs(60) { h.tries = 0; }
        } else if steady >= 1 {
            if h.tries >= TRIES { h.trouble = Some(Trouble::Fights); return; }
            h.tries += 1;
            self.place(h, h.tries > 1);
        }
    }

    fn reload(&mut self) {
        let new = self.shared.config.lock().unwrap().clone();
        let old = std::mem::replace(&mut self.config, new);
        self.matcher = Matcher::new(&self.config);
        if old.settings.hotkey != self.config.settings.hotkey { win::set_hotkey(&self.config.settings.hotkey); }
        // Switched on just now: windows put back earlier take part again. A new profile isn't that.
        let on: HashSet<String> = self.config.profiles.iter().filter(|p| p.enabled && old.profile(&p.id).is_some_and(|o| !o.enabled)).map(|p| p.id.clone()).collect();
        let again: Vec<Id> = self.info.iter().filter(|(_, i)| self.matcher.find(&i.seen).is_some_and(|m| on.contains(m))).map(|(k, _)| k.0).collect();
        for a in again { self.released.remove(&a); }

        // Another area was chosen while it was closed.
        self.kept.last.retain(|p, _| self.config.profile(p).is_some_and(|n| old.profile(p).is_none_or(|o| o.size == n.size)));
        for id in self.held.keys().copied().collect::<Vec<_>>() {
            let Some(profile) = self.held[&id].profile.clone() else { continue };
            let still = self.config.profile(&profile).is_some_and(|p| (p.enabled || old.profile(&profile).is_some_and(|o| !o.enabled)) && self.info.iter().find(|(k, _)| k.0 == id).is_none_or(|(_, i)| fits(&p.matching, &i.seen) || old.profile(&profile).is_some_and(|o| o.matching == p.matching)));
            if !still { self.restore(id); continue; }
            // Another area was chosen, or it may not go to zones any more: back to where it belongs.
            let other = self.config.profile(&profile).is_some_and(|p| old.profile(&profile).is_some_and(|o| o.size != p.size || o.in_zones && !p.in_zones && matches!(self.held[&id].moved, Some(Size::Zone { .. }))));
            if other { self.held.get_mut(&id).unwrap().moved = None; }
            self.again(id, &profile);
        }
        self.remember();
    }
    /// Everything that's borderless, after the screens changed.
    fn redo(&mut self) { for (id, p) in self.held.iter().filter_map(|(i, h)| Some((*i, h.profile.clone()?))).collect::<Vec<_>>() { self.again(id, &p); } }
    /// Does what its profile says now, if that's something else than before.
    fn again(&mut self, id: Id, profile: &str) {
        let does = self.does(Some(profile), self.held[&id].moved.as_ref());
        if does == self.held[&id].does { return; }
        let mut h = self.held.remove(&id).unwrap();
        h.does = does;
        h.tries = 0;
        self.place(&mut h, false);
        self.held.insert(id, h);
        self.remember();
    }

    fn by_hand(&mut self, id: Id) -> Option<Trouble> {
        let Some(((_, pid), i)) = self.info.iter().find(|(k, _)| k.0 == id) else { return Some(Trouble::Failed) };
        let (pid, seen) = (*pid, i.seen.clone());
        let profile = self.matcher.find(&seen).map(String::from);
        self.apply(id, pid, &seen.exe, profile, None)
    }
    fn windows_of(&self, profile: &str) -> Vec<Id> {
        self.shared.status.lock().unwrap().windows.iter().filter(|w| w.profile.as_deref() == Some(profile)).map(|w| w.id).collect()
    }

    fn handle(&mut self, m: Msg) -> bool {
        match m {
            Msg::Config => self.reload(),
            Msg::Bar(a) => self.from_bar(a),
            Msg::ToZone(p, s) => for id in self.windows_of(&p) { self.to_zone(id, s.clone()); },
            Msg::Known(k) => self.known = k,
            Msg::NotYet(exe) => {
                let open: Vec<Id> = self.info.iter().filter(|(k, i)| i.seen.exe == exe && !self.held.contains_key(&k.0)).map(|(k, _)| k.0).collect();
                self.released.extend(open);
            }
            Msg::Apply(id) => { self.by_hand(id); }
            Msg::Restore(id) => { self.forget(id); self.restore(id); self.released.insert(id); }
            Msg::ApplyProfile(p) => for id in self.windows_of(&p) { self.by_hand(id); },
            Msg::RestoreProfile(p) => for id in self.windows_of(&p) { self.forget(id); self.restore(id); self.released.insert(id); },
            Msg::Toggle => {
                let id = window::front();
                if self.held.contains_key(&id) { self.forget(id); self.restore(id); self.released.insert(id); }
                else {
                    if !self.info.keys().any(|k| k.0 == id) { self.look(); }
                    let say = match self.by_hand(id) {
                        Some(Trouble::Admin) => "That app runs as administrator, so Edgeless can’t change it.",
                        Some(Trouble::Busy) => "That app isn’t answering right now.",
                        Some(Trouble::NoScreen) => "The screen that profile uses isn’t connected.",
                        _ => "",
                    };
                    if !say.is_empty() { (self.out)(Out::Say(say.into())); }
                }
            }
            Msg::Quit(done) => { self.end(); let _ = done.send(()); return false; }
        }
        true
    }

    /// Windows stay the way they are, but nothing that affects the whole PC is left behind.
    fn end(&mut self) {
        self.remember();
        for h in self.held.values_mut() { h.clone = None; }
        for e in self.muted.drain() { sound::mute(&e, false); }
        window::clip(None);
        window::pointer(true);
        window::taskbar(true);
        self.kept.muted.clear();
        self.write();
    }
}

/// The program behind a window, also when Windows doesn't say where it is.
pub fn app_of(s: &Seen) -> App {
    if !s.path.is_empty() { return win::app(&s.path, &s.title); }
    App { exe: s.exe.clone(), name: detect::name(None, &s.title, &s.exe), ..Default::default() }
}

pub fn find_known() -> Known {
    Known { dirs: games::elsewhere(&win::game_places(), &games::List::built_in(), &games::usual()), windows: win::windows_games() }
}

pub fn start(shared: Arc<Shared>, out: impl Fn(Out) + Send + 'static) -> Sender<Msg> {
    start_every(shared, Duration::from_millis(1000), out)
}
/// `every`: how long between looks at all windows.
pub fn start_every(shared: Arc<Shared>, every: Duration, out: impl Fn(Out) + Send + 'static) -> Sender<Msg> {
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = channel();
    let (t, k) = (tx.clone(), tx.clone());
    std::thread::spawn(move || {
        let b = k.clone();
        service::on_bar(move |a| { let _ = b.send(Msg::Bar(a)); });
        win::listen(move || { let _ = t.send(Msg::Toggle); });
        sound::ready();
        // Looking through the stores' records can take a moment.
        let k = k.clone();
        std::thread::spawn(move || loop {
            if k.send(Msg::Known(find_known())).is_err() { return; }
            std::thread::sleep(Duration::from_secs(600));
        });
        // Something unforeseen in here would stop everything about profiles without a word. It starts over instead, and
        // windows that are borderless already are known from the file.
        for n in 1..=5 {
            let whole = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let kept: Kept = std::fs::read_to_string(shared.dir.join("state.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                // Left over from a crash.
                window::taskbar_rescue();
                for e in &kept.muted { sound::mute(e, false); }
                let config = shared.config.lock().unwrap().clone();
                win::set_hotkey(&config.settings.hotkey);
                let mut e = Engine {
                    matcher: Matcher::new(&config), config, shared: shared.clone(), out: &out, known: Known { dirs: vec![], windows: win::windows_games() }, screens: window::screens(), spots: spots(false), info: HashMap::new(), held: HashMap::new(), released: HashSet::new(), out_by_bar: HashMap::new(), pulled: None, trial: None,
                    offered: HashSet::new(), front: 0, muted: kept.muted.iter().cloned().collect(), kept, written: String::new(), tick: every, pointing: false, sliding: window::taskbar_slides(),
                };
                let mut last: Option<Instant> = None;
                loop {
                    e.after_bar();
                    e.judge();
                    if last.is_none_or(|l| l.elapsed() >= e.tick) { e.look(); last = Some(Instant::now()); } else { e.focus(false); }
                    match rx.recv_timeout(Duration::from_millis(if e.pulled.is_some() { 25 } else { 200 }).min(e.tick)) {
                        Ok(m) => { if !e.handle(m) { return; } last = None; }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => { e.end(); return; }
                    }
                }
            }));
            let Err(why) = whole else { return };
            let why = why.downcast_ref::<String>().cloned().or_else(|| why.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            zones_sys::log!("the part for profiles stopped ({why}), start {n}");
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    tx
}
