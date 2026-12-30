//! Notices windows being maximized and puts them in their zone instead.
use crate::{bar::{self, Ask, Spot}, log, service, win::{self, Corners, Id}};
use std::{collections::{BTreeMap, BTreeSet, HashMap, HashSet}, sync::{atomic::{AtomicIsize, Ordering}, Mutex}, time::{Duration, Instant}};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use zones_core::{geometry::{at, pick, Pick}, model::{Again, Config, Follow, Mode, Reopen, Triggers}, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cause { Button, DoubleClick, WinUp, DragToTop, Opened, App, Dropped }
impl Cause {
    fn allowed(self, t: &Triggers) -> bool { match self { Cause::Button => t.button, Cause::DoubleClick => t.double_click, Cause::WinUp => t.win_up, Cause::DragToTop => t.top, Cause::Opened => t.opened, Cause::App => t.other, Cause::Dropped => true } }
}

/// The zones that count at some spot, and the layout they come from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set { pub layout: String, pub zones: Vec<Rect> }

#[derive(Clone, Debug)]
pub struct Held {
    pub exe: String,
    pub normal: Rect,
    pub layout: String,
    pub zone: usize,
    pub goal: Rect,
    /// Where it ended up. Not the goal when the app has a smallest size.
    pub sits: Rect,
    /// Borderless, and draws its own title bar.
    own: bool,
    /// What can be seen of a borderless window.
    pub view: Rect,
    /// Style and extended style from before the frame was taken off.
    pub bare: Option<(u32, u32)>,
    tries: Vec<Instant>,
    check: Option<Instant>,
    /// Sent here in the middle of a drag, which Windows may still have to finish.
    sent: Option<Instant>,
}

impl Held {
    fn new(exe: String) -> Held { Held { exe, normal: Rect::default(), layout: String::new(), zone: 0, goal: Rect::default(), sits: Rect::default(), own: false, view: Rect::default(), bare: None, tries: vec![], check: None, sent: None } }
}
/// Tried again later, by looking.
const BUSY: &str = "busy, not answering";
const EDGES: u32 = WS_CAPTION.0 | WS_THICKFRAME.0;
const EX_EDGES: u32 = WS_EX_DLGMODALFRAME.0 | WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0;

/// Our own main window. It goes to zones like any other.
pub static OWN: AtomicIsize = AtomicIsize::new(0);
/// Windows that are borderless by a profile, or by the shortcut. Someone else looks after those.
static TAKEN: Mutex<BTreeSet<Id>> = Mutex::new(BTreeSet::new());
/// Programs with a profile that makes them borderless by itself. Theirs aren't put in a zone first.
static SPOKEN_FOR: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
pub fn taken(w: Id) -> bool { TAKEN.lock().unwrap().contains(&w) }
pub(crate) fn mark(w: Id, on: bool) -> bool { let mut t = TAKEN.lock().unwrap(); if on { t.insert(w) } else { t.remove(&w) } }
/// Pulling an edge: two sides stay where they are.
fn pulls_edge(now: &Rect, from: &Rect) -> bool { (now.w, now.h) != (from.w, from.h) && (now.x == from.x || now.right() == from.right()) && (now.y == from.y || now.bottom() == from.bottom()) }
/// Borderless windows that are games. Those break sooner when they get too small.
static GAMES: Mutex<BTreeSet<Id>> = Mutex::new(BTreeSet::new());
pub fn games(w: BTreeSet<Id>) { *GAMES.lock().unwrap() = w; }
pub fn game(w: Id) -> bool { GAMES.lock().unwrap().contains(&w) }
/// Taken out of their borderless place for a moment. Maximizing brings those back there, not to a zone.
static AWAY: Mutex<BTreeSet<Id>> = Mutex::new(BTreeSet::new());
pub fn away(w: Vec<Id>) { *AWAY.lock().unwrap() = w.into_iter().collect(); }
/// Windows with a profile that can be put in any zone. They go there the way their profile says.
static ROAMING: Mutex<BTreeSet<Id>> = Mutex::new(BTreeSet::new());
pub fn roaming(w: BTreeSet<Id>) { *ROAMING.lock().unwrap() = w; }
fn roams(w: Id) -> bool { ROAMING.lock().unwrap().contains(&w) }
pub fn spoken_for(exes: BTreeSet<String>) { *SPOKEN_FOR.lock().unwrap() = exes; }

pub struct Engine {
    pub config: Config,
    pub screens: Vec<win::Screen>,
    pub held: HashMap<Id, Held>,
    /// The last window that was used, for the tray menu.
    pub last: Option<Id>,
    /// Programs that couldn't be moved because they run as administrator.
    pub refused: Vec<String>,
    known: HashSet<Id>,
    places: HashMap<Id, Rect>,
    /// What to go back to, for windows that stayed in their old zone after switching layouts.
    olds: HashMap<Id, (Rect, Rect)>,
    since: HashMap<Id, Instant>,
    calmed: HashSet<Id>,
    drag: Option<(Id, Rect)>,
    dragged: Option<(Id, Instant)>,
    /// Pulled out of its zone by the slim title bar, and where the drag began. Escape puts it back.
    pulled: Option<(Id, Held, Rect)>,
    /// While a window is dragged with Shift: the zones shown, and the one under the mouse.
    aim: Option<(Set, Option<usize>)>,
    /// The zone button was pressed during a drag: where the window goes once Windows lets go of it.
    sent: Option<(Id, Set, usize)>,
    /// The zone each program was in last, for when it's opened again. By its .exe name.
    pub lasts: BTreeMap<String, Last>,
    /// Windows that have been looked at for that, and since when the others are waiting.
    met: HashMap<Id, Option<Instant>>,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Last { pub layout: String, pub zone: usize, pub at: Rect, /** The size it had before that. */ pub normal: Rect }

impl Engine {
    pub fn new(config: Config) -> Engine {
        let mut e = Engine { config, screens: win::screens(), held: HashMap::new(), last: None, refused: vec![], known: HashSet::new(), places: HashMap::new(), olds: HashMap::new(), since: HashMap::new(), calmed: HashSet::new(), drag: None, dragged: None, pulled: None, aim: None, sent: None, lasts: BTreeMap::new(), met: HashMap::new() };
        let old = Instant::now().checked_sub(Duration::from_secs(60)).unwrap_or_else(Instant::now);
        for w in win::all() {
            e.since.insert(w, old);
            // Already maximized before we came: stays as it is until it's maximized again.
            if win::zoomed(w) { e.known.insert(w); } else if let Some(r) = win::place(w).filter(|_| !win::iconic(w)) { e.places.insert(w, r); }
        }
        for s in &e.screens { log!("screen \"{}\" {} full {:?} free {:?} scale {}{}", s.name, s.id, s.full, s.work, s.scale, if s.primary { ", main" } else { "" }); }
        e
    }
    /// The part of the desktop all screens together take up.
    pub fn desk(&self) -> Rect { self.screens.iter().map(|s| s.work).reduce(|a, b| a.around(&b)).unwrap_or_default() }
    pub(crate) fn screen_at(&self, p: (i32, i32)) -> Option<&win::Screen> {
        self.screens.iter().find(|s| s.full.has(p)).or_else(|| self.screens.iter().min_by_key(|s| {
            let (dx, dy) = ((s.full.x - p.0).max(p.0 - s.full.right()).max(0) as i64, (s.full.y - p.1).max(p.1 - s.full.bottom()).max(0) as i64);
            dx * dx + dy * dy
        }))
    }
    pub fn set_for(&self, s: &win::Screen) -> Set {
        let (id, area) = if self.config.as_one { (self.config.across.clone(), self.desk()) } else { (self.config.screens.get(&s.id).cloned().unwrap_or_default(), s.work) };
        self.config.layout(&id).map(|l| Set { zones: l.on(&area), layout: id }).unwrap_or_default()
    }
    fn set_at(&self, p: (i32, i32)) -> Option<Set> { self.screen_at(p).map(|s| self.set_for(s)).filter(|s| !s.zones.is_empty()) }
    /// The zones to show on every screen, each only once.
    pub fn everything(&self) -> Vec<Set> {
        if self.config.as_one { return self.screens.first().map(|s| self.set_for(s)).into_iter().collect(); }
        self.screens.iter().map(|s| self.set_for(s)).collect()
    }
    pub fn color(&self) -> u32 { win::accent() }
    /// Games often have no frame of their own, which is fine for one with a profile.
    fn fit(w: Id) -> bool { win::unfit(w).is_none_or(|why| roams(w) && why.starts_with("no frame")) }
    fn mode(&self, w: Id, exe: &str) -> Mode { if roams(w) { Mode::Borderless } else { self.config.look(exe).mode } }
    /// Not for us to move: what's borderless already, and everything of our own except the main window.
    fn ours(w: Id) -> bool { taken(w) || win::pid(w) == std::process::id() && w != OWN.load(Ordering::SeqCst) }

    pub fn front(&mut self, w: Id) {
        if w == 0 || taken(w) || win::pid(w) == std::process::id() || win::unfit(w).is_some() && !self.held.contains_key(&w) { return; }
        self.last = Some(w);
        if self.config.settings.calm && self.calmed.insert(w) { win::animate(w, false); }
    }
    /// Windows' own maximize animation would show the full size for a moment.
    fn calm(&mut self) { if self.config.settings.calm { if let Some(w) = self.last { self.front(w); } } else { for w in self.calmed.drain() { win::animate(w, true); } } }
    pub fn gone(&mut self, w: Id) {
        if win::exists(w) { return; }
        self.held.remove(&w); self.known.remove(&w); self.places.remove(&w); self.since.remove(&w); self.calmed.remove(&w); self.olds.remove(&w); self.met.remove(&w);
        if self.last == Some(w) { self.last = None; }
    }
    pub fn dragged_now(&self) -> Option<Id> { self.drag.map(|d| d.0) }
    pub fn drag_start(&mut self, w: Id) { if self.drag.is_some_and(|d| d.0 == w) { return; } if let Some(r) = win::place(w) { self.drag = Some((w, r)); } }
    pub fn dragging(&self) -> bool { self.drag.is_some() }
    /// Many times a second during a drag: with Shift held, the zones to show under the window and the
    /// one the mouse is over.
    pub fn aim(&mut self) -> Option<(Id, &Set, Option<usize>)> {
        let s = &self.config.settings;
        let on = s.shift_drag && self.config.on && self.sent.is_none() && win::down(VK_SHIFT);
        let next = self.drag.filter(|_| on).and_then(|(w, from)| {
            let now = win::place(w)?;
            // A maximized window, or one Windows had put at the side, gets its own size back when it's dragged. That's not pulling an edge.
            if pulls_edge(&now, &from) || now == from || Self::ours(w) && !roams(w) || !Self::fit(w) || self.mode(w, &win::exe(win::owner(w))) == Mode::Alone { return None; }
            let c = win::cursor();
            let set = self.set_at(c)?;
            let hot = at(&set.zones, c, s.tie);
            Some((set, hot))
        });
        self.aim = next;
        self.drag.zip(self.aim.as_ref()).map(|((w, _), (set, hot))| (w, set, *hot))
    }
    /// The zone button was pressed during a drag: it goes to the zone it would get when it's maximized right
    /// here, or to the one that's lit up. The window, if there's one to let go of.
    pub fn send(&mut self) -> Option<Id> {
        let (w, from) = self.drag.filter(|_| self.config.on && self.sent.is_none())?;
        let now = win::place(w)?;
        if pulls_edge(&now, &from) || Self::ours(w) && !roams(w) || !Self::fit(w) || self.mode(w, &win::exe(win::owner(w))) == Mode::Alone { return None; }
        let (s, c) = (&self.config.settings, win::cursor());
        let (set, zone) = match self.aim.take() {
            Some((set, Some(z))) => (set, z),
            _ => {
                let set = self.set_at(if s.pick == Pick::Mouse { c } else { now.center() })?;
                let z = pick(&set.zones, &now, c, s.pick, s.tie)?;
                (set, z)
            }
        };
        self.sent = Some((w, set, zone));
        Some(w)
    }
    pub fn drag_end(&mut self, w: Id) {
        let from = self.drag.take();
        let aim = self.aim.take();
        let pulled = self.pulled.take().filter(|p| p.0 == w);
        let Some(now) = win::place(w) else { return };
        if let Some((_, set, zone)) = self.sent.take().filter(|s| s.0 == w) {
            let exe = win::exe(win::owner(w));
            let mode = self.mode(w, &exe);
            let normal = from.filter(|f| f.0 == w && (f.1.w, f.1.h) == (now.w, now.h)).map_or(now, |f| f.1);
            let mut m = self.held.remove(&w).or(pulled.map(|p| p.1)).unwrap_or_else(|| Held { normal, ..Held::new(exe) });
            (m.layout, m.zone, m.goal, m.sent) = (set.layout, zone, set.zones[zone], Some(Instant::now()));
            log!("{} sent to zone {} {:?} while it was dragged", m.exe, zone + 1, m.goal);
            return self.enter(w, m, mode, 0);
        }
        // Given up with Escape, or not really moved.
        let escaped = bar::escaped(w) || pulled.is_some() && win::pressed() && !bar::carrying();
        if let Some((_, m, at)) = pulled { if escaped || now.near(&at, 1) { return self.put_back(w, m); } }
        if from.is_some_and(|(id, r)| id == w && r != now) || win::zoomed(w) { self.dragged = Some((w, Instant::now())); }
        if let (Some((set, Some(zone))), Some((id, from)), false) = (aim, from, win::zoomed(w)) {
            // In the same place as before: given up with Escape.
            if id == w && now != from && !escaped {
                let held = self.held.remove(&w);
                let exe = win::exe(win::owner(w));
                let mode = self.mode(w, &exe);
                let mut m = held.unwrap_or_else(|| Held { normal: if (from.w, from.h) == (now.w, now.h) { from } else { now }, ..Held::new(exe) });
                (m.layout, m.zone, m.goal) = (set.layout, zone, set.zones[zone]);
                log!("{} dropped in zone {} {:?}", m.exe, zone + 1, m.goal);
                return self.enter(w, m, mode, 0);
            }
        }
        // A window taken out of its zone gets its old size back, under the mouse.
        if let Some(m) = self.held.get(&w).filter(|m| !win::zoomed(w) && !now.near(&m.sits, 2)).cloned() {
            self.held.remove(&w);
            self.dress(w, &m);
            if (now.w, now.h) == (m.sits.w, m.sits.h) {
                let c = win::cursor();
                let part = (c.0 - now.x) as f64 / now.w.max(1) as f64;
                let _ = win::put(w, Rect::new(c.0 - (part * m.normal.w as f64) as i32, now.y, m.normal.w, m.normal.h), Default::default());
            }
            log!("{} dragged out of its zone", m.exe);
            self.forget(&m.exe);
        }
        self.changed(w, 0);
    }

    /// Something about a window's size, place or state changed.
    pub fn changed(&mut self, w: Id, late: u32) {
        if !win::exists(w) || Self::ours(w) { return; }
        self.since.entry(w).or_insert_with(Instant::now);
        if self.held.contains_key(&w) { return self.tend(w); }
        if win::iconic(w) { return; }
        if !win::zoomed(w) {
            self.known.remove(&w);
            if let Some(r) = win::place(w) { self.places.insert(w, r); }
            return;
        }
        if self.known.contains(&w) { return; }
        if let Some(why) = win::unfit(w) {
            // A window can be maximized a moment before it's shown.
            if why != "hidden" { self.known.insert(w); }
            return;
        }
        self.known.insert(w);
        if !self.config.on { return; }
        let exe = win::exe(win::owner(w));
        if !roams(w) && (SPOKEN_FOR.lock().unwrap().contains(&exe) || AWAY.lock().unwrap().contains(&w)) { log!("{exe} maximized, but its profile makes it borderless"); return; }
        let mode = self.mode(w, &exe);
        let cause = self.cause(w, self.places.get(&w).copied());
        if mode == Mode::Alone { log!("{exe} maximized ({cause:?}), left alone"); return; }
        if !cause.allowed(&self.config.settings.ways()) { log!("{exe} maximized ({cause:?}), which is turned off"); return; }
        if self.whole() { log!("{exe} maximized ({cause:?}) with Shift, whole screen"); return; }
        self.take(w, exe, mode, cause, late);
    }
    fn whole(&self) -> bool { self.config.settings.shift_full && win::down(VK_SHIFT) }

    /// Nobody tells us what the user did, so this looks at what the keyboard and mouse are doing.
    fn cause(&self, w: Id, was: Option<Rect>) -> Cause {
        if self.since.get(&w).is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) { return Cause::Opened; }
        let c = win::cursor();
        let top = win::screen_at(c).is_some_and(|s| c.1 <= s.full.y + 12);
        if top && (self.dragged.is_some_and(|(id, t)| id == w && t.elapsed() < Duration::from_millis(500)) || self.drag.is_some_and(|(id, r)| id == w && self.places.get(&w) != Some(&r))) { return Cause::DragToTop; }
        if (win::down(VK_LWIN) || win::down(VK_RWIN)) && !win::pressed() { return Cause::WinUp; }
        if let Some(r) = was.filter(|r| r.has(c)) {
            let k = win::scale(w);
            if c.1 < r.y + (60. * k) as i32 { return if c.0 > r.right() - (155. * k) as i32 { Cause::Button } else { Cause::DoubleClick }; }
        }
        Cause::App
    }

    /// The zone an app was given in this layout.
    /// What to remember about the windows in zones. True if that changed.
    pub fn note(&mut self) -> bool {
        let mut new = false;
        for m in self.held.values() {
            let l = Last { layout: m.layout.clone(), zone: m.zone, at: m.goal, normal: m.normal };
            if !m.exe.is_empty() && self.lasts.get(&m.exe) != Some(&l) { self.lasts.insert(m.exe.clone(), l); new = true; }
        }
        new
    }
    /// Taken out of its zone, so it opens the way it likes again.
    fn forget(&mut self, exe: &str) { if !self.held.values().any(|m| m.exe == exe) { self.lasts.remove(exe); } }
    /// The zone an app goes back to when it's opened.
    fn last_zone(&self, exe: &str) -> Option<(Set, usize)> {
        let wanted = match self.config.settings.reopen { Reopen::Never => false, Reopen::All => true, Reopen::Listed => self.config.app(exe).is_some() };
        // With two windows, only the first one.
        if !wanted || self.held.values().any(|m| m.exe == exe) { return None; }
        let l = self.lasts.get(exe)?;
        let set = self.set_at(l.at.center())?;
        let zone = if set.layout == l.layout && l.zone < set.zones.len() { l.zone } else { self.home(exe, &set).or_else(|| pick(&set.zones, &l.at, win::cursor(), Default::default(), self.config.settings.tie))? };
        Some((set, zone))
    }
    /// Windows that were opened since the last look: the ones that were in a zone go back there.
    pub fn arrive(&mut self) {
        if self.lasts.is_empty() || self.config.settings.reopen == Reopen::Never { return; }
        for w in win::all() {
            if self.met.get(&w).is_some_and(|m| m.is_none()) { continue; }
            if Self::ours(w) || self.held.contains_key(&w) { self.met.insert(w, None); continue; }
            // A window can be there long before it's shown, so waiting only begins then.
            if win::iconic(w) || win::unfit(w).is_some() { continue; }
            let exe = win::exe(win::owner(w));
            if SPOKEN_FOR.lock().unwrap().contains(&exe) || self.mode(w, &exe) == Mode::Alone || self.last_zone(&exe).is_none() { self.met.insert(w, None); continue; }
            // Many put themselves in their own old place first.
            let since = *self.met.entry(w).or_insert_with(|| Some(Instant::now()));
            if since.is_some_and(|t| t.elapsed() < Duration::from_millis(350)) || self.drag.is_some_and(|d| d.0 == w) { continue; }
            self.met.insert(w, None);
            let Some((set, zone)) = self.last_zone(&exe) else { continue };
            let normal = if win::zoomed(w) { win::normal(w) } else { win::place(w) }.unwrap_or_default();
            // Still sitting there, because Edgeless is what was started again: that isn't its own size.
            let normal = self.lasts.get(&exe).filter(|l| normal.near(&l.at, 16)).map_or(normal, |l| l.normal);
            let mode = self.mode(w, &exe);
            log!("{exe} opened, back to zone {} {:?}", zone + 1, set.zones[zone]);
            if win::zoomed(w) { self.known.insert(w); }
            self.enter(w, Held { normal, zone, goal: set.zones[zone], layout: set.layout, ..Held::new(exe) }, mode, 0);
        }
        self.met.retain(|w, _| win::exists(*w));
    }
    fn home(&self, exe: &str, set: &Set) -> Option<usize> { self.config.app(exe).and_then(|a| a.homes.get(&set.layout)).copied().filter(|z| *z < set.zones.len()) }

    fn take(&mut self, w: Id, exe: String, mode: Mode, cause: Cause, late: u32) {
        let normal = win::normal(w).unwrap_or_default();
        let mut was = self.places.get(&w).copied().unwrap_or(normal);
        // Still in the zone of an earlier layout: that isn't the size to go back to.
        let old = self.olds.remove(&w).filter(|(_, sat)| was.near(sat, 4)).map(|(n, _)| n);
        let c = win::cursor();
        let by_mouse = cause == Cause::DragToTop;
        let Some(mut set) = self.set_at(if by_mouse { c } else { was.center() }) else { return };
        let s = &self.config.settings;
        let last = if cause == Cause::Opened { self.last_zone(&exe) } else { None };
        let zone = if let Some((there, z)) = last { set = there; Some(z) } else if by_mouse { at(&set.zones, c, s.tie).or_else(|| pick(&set.zones, &Rect::new(c.0, c.1, 1, 1), c, s.pick, s.tie)) } else { self.home(&exe, &set).or_else(|| pick(&set.zones, &was, c, s.pick, s.tie)) };
        let Some(zone) = zone else { return };
        if by_mouse { was = normal; }
        let m = Held { normal: old.unwrap_or(was), zone, goal: set.zones[zone], layout: set.layout, ..Held::new(exe) };
        log!("{} [{}] maximized ({cause:?}) from {was:?}, style {:x}, to zone {} {:?}{}", m.exe, win::class(w), win::style(w), zone + 1, m.goal, if mode == Mode::Borderless { ", borderless" } else { "" });
        self.enter(w, m, mode, late);
    }
    fn enter(&mut self, w: Id, mut m: Held, mode: Mode, late: u32) {
        if roams(w) {
            self.dress(w, &m);
            log!("{} goes to zone {} the way its profile says", m.exe, m.zone + 1);
            let screen = if self.config.as_one { String::new() } else { self.screen_at(m.goal.center()).map(|s| s.id.clone()).unwrap_or_default() };
            return service::tell(Ask::Place(w, Spot { layout: m.layout, zone: m.zone, screen, normal: Some(m.normal), asked: false }));
        }
        match self.settle(w, &mut m, mode) {
            Ok(()) => { log!("    done, {}: window {:?}, visible {:?}, inside {:?}{}", if late == u32::MAX { "noticed by looking".into() } else { format!("noticed after {late} ms") }, m.sits, win::seen(w), win::inside(w), if m.own { ", own title bar" } else { "" }); self.held.insert(w, m); }
            Err(BUSY) => { log!("    {BUSY}"); if !win::zoomed(w) { self.held.insert(w, m); } else { self.known.remove(&w); } }
            Err(why) => { log!("    {why}"); if why.contains("administrator") && !self.refused.contains(&m.exe) { self.refused.push(m.exe.clone()); } self.dress(w, &m); }
        }
    }

    /// Makes the window look and sit the way it should. Safe to repeat.
    fn settle(&mut self, w: Id, m: &mut Held, mode: Mode) -> Result<(), &'static str> {
        if !win::answers(w) { return Err(BUSY); }
        if mode == Mode::Borderless {
            if m.bare.is_none() {
                m.bare = Some((win::style(w), win::ex(w)));
                // Is its title bar part of its own picture, like Notepad's and most chat apps'?
                m.own = win::inside(w).zip(win::place(w)).is_some_and(|(i, p)| i.y - p.y < (18. * win::scale(w)) as i32);
            }
            // Those keep the invisible edge for resizing: without it Windows shows it, as a colored rim.
            win::set_style(w, GWL_STYLE, win::style(w) & !if m.own { WS_CAPTION.0 } else { EDGES })?;
            if !m.own { win::set_style(w, GWL_EXSTYLE, win::ex(w) & !EX_EDGES)?; }
        } else if m.bare.is_some() { self.dress(w, m); m.bare = None; }
        self.fill(w, m)?;
        // Some draw an edge of their own that stays when the frame is gone: push it out of sight.
        if let (true, Some(i), Some(a)) = (m.bare.is_some(), win::inside(w), win::place(w)) {
            let k = |v: i32| v.clamp(0, 40);
            let (l, t, r, d) = (k(i.x - m.goal.x), k(i.y - m.goal.y), k(m.goal.right() - i.right()), k(m.goal.bottom() - i.bottom()));
            if l + t + r + d > 0 {
                win::put(w, Rect::new(a.x - l, a.y - t, a.w + l + r, a.h + t + d), Default::default())?;
            }
        }
        m.sits = win::place(w).unwrap_or(m.goal);
        m.view = win::inside(w).filter(|i| i.near(&m.goal, 40)).unwrap_or(m.goal);
        m.check = Some(Instant::now() + Duration::from_millis(600));
        Ok(())
    }
    /// An ordinary window with the size of the zone. Leaving it maximized and only making it smaller
    /// looks wrong: Windows then draws the frame it otherwise hides past the screen's edge, and many
    /// apps insist on the size of the whole screen.
    fn fill(&self, w: Id, m: &Held) -> Result<(), &'static str> {
        if win::zoomed(w) { win::settle_at(w, m.goal)?; }
        self.corners(w, m.bare.is_some());
        win::put(w, m.goal, SWP_FRAMECHANGED)?;
        // Windows counts its invisible edges as part of the window, so grow by whatever is missing.
        if let (Some(a), Some(b)) = (win::place(w), win::seen(w)) {
            let k = |v: i32| v.clamp(0, 40);
            let (l, t, r, d) = (k(b.x - a.x), k(b.y - a.y), k(a.right() - b.right()), k(a.bottom() - b.bottom()));
            if l + t + r + d > 0 { win::put(w, Rect::new(m.goal.x - l, m.goal.y - t, m.goal.w + l + r, m.goal.h + t + d), Default::default())?; }
        }
        Ok(())
    }
    /// Borderless windows have to ask for the round corners that Windows gives the others by itself.
    fn corners(&self, w: Id, bare: bool) {
        let s = &self.config.settings;
        win::corners(w, if bare { if s.square_bare { Corners::Square } else { Corners::Round } } else if s.square { Corners::Square } else { Corners::Usual });
    }
    /// The frame's style. It shows once the window is moved or told about it.
    fn clothe(&self, w: Id, m: &Held) {
        let Some((s, x)) = m.bare else { return };
        let _ = win::set_style(w, GWL_STYLE, win::style(w) | s & EDGES);
        let _ = win::set_style(w, GWL_EXSTYLE, win::ex(w) | x & EX_EDGES);
    }
    /// Gives the frame back.
    fn dress(&self, w: Id, m: &Held) {
        win::corners(w, Corners::Usual);
        if m.bare.is_none() { return; }
        self.clothe(w, m);
        unsafe { let _ = SetWindowPos(win::h(w), None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER); }
    }

    /// Looks after a window that's in a zone.
    fn tend(&mut self, w: Id) {
        if win::iconic(w) { return; }
        let Some(m) = self.held.get(&w) else { return };
        // Its own full screen, like a video: come back to it when the frame is back.
        if m.bare.is_none() && !win::captioned(w) && win::style(w) & WS_THICKFRAME.0 == 0 { return; }
        let (now, zoomed) = (win::place(w).unwrap_or_default(), win::zoomed(w));
        // Let go at the edge of the screen, where Windows has plans of its own.
        let sent = m.sent.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if zoomed && !sent { return self.again(w); }
        if now.near(&m.sits, 2) || (self.drag.is_some_and(|(id, _)| id == w)) { return; }
        if !now.near(&m.goal, 60) && !sent { // the user or the app took it elsewhere
            let m = self.held.remove(&w).unwrap();
            log!("{} left its zone", m.exe);
            self.known.remove(&w);
            self.dress(w, &m);
            self.places.insert(w, now);
            self.forget(&m.exe);
            return;
        }
        let mut m = self.held.remove(&w).unwrap();
        m.tries.retain(|t| t.elapsed() < Duration::from_secs(3));
        m.tries.push(Instant::now());
        if m.tries.len() > 6 { log!("{} keeps going back to {now:?}, giving up", m.exe); self.dress(w, &m); self.known.insert(w); return; }
        log!("{} moved itself to {now:?}, put back", m.exe);
        let mode = if m.bare.is_some() { Mode::Borderless } else { Mode::Default };
        match self.settle(w, &mut m, mode) { Ok(()) | Err(BUSY) => { self.held.insert(w, m); } Err(why) => log!("    {why}") }
    }
    /// A window that's in a zone was maximized once more.
    fn again(&mut self, w: Id) {
        let mut m = self.held.remove(&w).unwrap();
        let mode = if m.bare.is_some() { Mode::Borderless } else { Mode::Default };
        self.known.remove(&w);
        // A way of maximizing that has nothing to do with zones does what it always does.
        let usual = !self.cause(w, Some(m.sits)).allowed(&self.config.settings.ways());
        match if usual || self.whole() { Again::Fill } else { self.config.settings.again } {
            Again::Restore => {
                log!("{} back to its own size", m.exe);
                self.dress(w, &m);
                let _ = win::settle_at(w, m.normal);
                if let Some(r) = win::place(w) { self.places.insert(w, r); }
                self.forget(&m.exe);
            }
            Again::Fill => {
                self.forget(&m.exe);
                log!("{} fills the whole screen", m.exe);
                self.dress(w, &m);
                self.known.insert(w);
                win::maximize_from(w, m.normal);
            }
            Again::Stay => match self.settle(w, &mut m, mode) { Ok(()) | Err(BUSY) => { self.held.insert(w, m); } Err(why) => log!("    {why}") },
        }
    }
    /// In case Windows didn't tell us about a change, which it doesn't promise to.
    pub fn sweep(&mut self) {
        let mut all: Vec<Id> = self.held.keys().copied().collect();
        let f = win::front();
        self.front(f);
        if f != 0 && !all.contains(&f) { all.push(f); }
        for w in all { if win::exists(w) { self.changed(w, u32::MAX); } else { self.gone(w); } }
    }
    /// A moment later: did it stay?
    pub fn check(&mut self) {
        let due: Vec<Id> = self.held.iter().filter(|(_, m)| m.check.is_some_and(|t| t <= Instant::now())).map(|(w, _)| *w).collect();
        for w in due {
            let bare = self.held.get(&w).is_some_and(|m| m.bare.is_some());
            // Some apps set their own corners when their size changes.
            self.corners(w, bare);
            if let Some(m) = self.held.get_mut(&w) {
                m.check = None;
                let now = win::place(w).unwrap_or_default();
                let fits = if m.bare.is_some() { win::inside(w) } else { win::seen(w) }.map(|s| s.near(&m.goal, 2));
                log!("    {} later: {}{}", m.exe, if now.near(&m.sits, 2) { "stayed" } else { "moved" }, if fits == Some(true) { ", fills the zone" } else { ", does NOT fill the zone exactly" });
            }
            self.tend(w);
        }
    }

    /// Takes over changed settings, and brings the windows in zones along.
    pub fn adopt(&mut self, config: Config) {
        let old = std::mem::replace(&mut self.config, config);
        self.calm();
        let moved = self.everything() != { let now = std::mem::replace(&mut self.config, old.clone()); let e = self.everything(); self.config = now; e };
        if moved || old.apps != self.config.apps || old.settings.base != self.config.settings.base || (old.settings.square, old.settings.square_bare) != (self.config.settings.square, self.config.settings.square_bare) { self.relayout(); }
    }
    /// The screens or the taskbar changed.
    pub fn rescreen(&mut self) { win::forget_screens(); self.screens = win::screens(); self.relayout(); }
    /// Moves everything in a zone to the zones as they are now.
    fn relayout(&mut self) {
        for w in self.held.keys().copied().collect::<Vec<_>>() {
            let Some(mut m) = self.held.remove(&w) else { continue };
            if !win::exists(w) { continue; }
            let mode = self.config.look(&m.exe).mode;
            if mode == Mode::Alone { self.held.insert(w, m); self.release(w); continue; }
            let Some(set) = self.set_at(m.goal.center()) else { self.held.insert(w, m); continue };
            let s = &self.config.settings;
            let zone = if set.layout == m.layout && m.zone < set.zones.len() {
                Some(m.zone) // the same layout with its zones changed: stay in the same one
            } else {
                match s.follow {
                    Follow::Nothing => None,
                    Follow::Home => self.home(&m.exe, &set).or_else(|| pick(&set.zones, &m.goal, win::cursor(), Default::default(), s.tie)),
                    Follow::Nearest => pick(&set.zones, &m.goal, win::cursor(), Default::default(), s.tie),
                }
            };
            let Some(zone) = zone else {
                // Stays where it is, as an ordinary window, until it's maximized again.
                self.dress(w, &m);
                if let Some(r) = win::place(w) { self.olds.insert(w, (m.normal, r)); self.places.insert(w, r); }
                continue;
            };
            let same = m.goal == set.zones[zone] && (mode == Mode::Borderless) == m.bare.is_some();
            (m.zone, m.goal, m.layout) = (zone, set.zones[zone], set.layout);
            m.tries.clear();
            if win::iconic(w) { m.sits = m.goal; self.held.insert(w, m); continue; }
            if same { self.corners(w, m.bare.is_some()); self.held.insert(w, m); continue; }
            match self.settle(w, &mut m, mode) { Ok(()) => { log!("{} to zone {} {:?}", m.exe, zone + 1, m.goal); self.held.insert(w, m); } Err(BUSY) => { m.sits = m.goal; self.held.insert(w, m); } Err(why) => log!("{}: {why}", m.exe) }
        }
    }
    /// The user's own button was used on the maximize button: into its zone, or out of it again.
    pub fn clicked(&mut self, w: Id) {
        // Our own window hears about it from its own button.
        if Self::ours(w) || win::pid(w) == std::process::id() || !self.config.on { return; }
        if self.held.contains_key(&w) { return self.release(w); }
        if win::iconic(w) || !Self::fit(w) { return; }
        let exe = win::exe(win::owner(w));
        let mode = self.mode(w, &exe);
        if mode == Mode::Alone { return; }
        if let Some(r) = win::place(w).filter(|_| !win::zoomed(w)) { self.places.insert(w, r); }
        self.take(w, exe, mode, Cause::Button, 0);
        if !self.held.contains_key(&w) && win::zoomed(w) { self.known.insert(w); }
    }
    /// The slim title bar was pulled: its old size and frame again, under the mouse, all in one step.
    pub fn pull(&mut self, w: Id, part: f64, y: i32) -> Option<(i32, i32)> {
        let m = self.held.remove(&w)?;
        self.known.remove(&w);
        let (n, c) = (m.normal, win::cursor());
        let grip = bar::grip(w, n.w, part, y);
        self.clothe(w, &m);
        let _ = win::put(w, Rect::new(c.0 - grip.0, c.1 - grip.1, n.w, n.h), SWP_FRAMECHANGED);
        win::corners(w, Corners::Usual);
        let at = win::place(w)?;
        self.places.insert(w, at);
        log!("{} pulled out of its zone", m.exe);
        self.forget(&m.exe);
        self.pulled = Some((w, Held { bare: None, ..m }, at));
        Some(grip)
    }
    /// Escape during that drag, when Windows isn't the one doing the dragging.
    /// False if it wasn't pulled out of a zone.
    pub fn give_up(&mut self, w: Id) -> bool { self.drag = None; self.aim = None; match self.pulled.take() { Some((id, m, _)) if id == w => { self.put_back(w, m); true } _ => false } }
    fn put_back(&mut self, w: Id, m: Held) {
        log!("{} goes back to its zone", m.exe);
        let mode = self.config.look(&m.exe).mode;
        self.enter(w, m, mode, 0);
    }
    /// The maximize button of our own window.
    /// To the zone the user chose for it.
    pub fn move_to(&mut self, w: Id, layout: &str, zone: usize, goal: Rect) {
        let Some(mut m) = self.held.remove(&w) else { return };
        (m.layout, m.zone, m.goal, m.sent) = (layout.into(), zone, goal, None);
        let mode = self.mode(w, &m.exe);
        self.enter(w, m, mode, 0);
    }
    pub fn toggle(&mut self, w: Id) {
        if self.held.contains_key(&w) { return self.release(w); }
        if win::zoomed(w) { return win::show(w, SW_RESTORE); }
        if !self.config.on || self.whole() { self.known.insert(w); return win::show(w, SW_MAXIMIZE); }
        if let Some(r) = win::place(w) { self.places.insert(w, r); }
        self.take(w, win::exe(win::owner(w)), Mode::Default, Cause::Button, 0);
    }
    /// Another part of Edgeless is about to change this window. It gets its frame back and stays where it is.
    pub fn give(&mut self, w: Id) {
        if self.calmed.remove(&w) { win::animate(w, true); }
        let Some(m) = self.held.remove(&w) else { return };
        self.dress(w, &m);
        // For when it's put back and maximized again later.
        if let Some(r) = win::place(w) { self.olds.insert(w, (m.normal, r)); }
        log!("{} becomes borderless, so it's not in a zone any more", m.exe);
    }
    /// It's an ordinary window again, and stays the way it is until it's maximized once more.
    pub fn returned(&mut self, w: Id) { if win::zoomed(w) { self.known.insert(w); } else { self.known.remove(&w); if let Some(r) = win::place(w) { self.places.insert(w, r); } } }
    /// Back to the size it had before it was maximized.
    pub fn release(&mut self, w: Id) {
        let Some(m) = self.held.remove(&w) else { return };
        self.known.remove(&w);
        self.dress(w, &m);
        if win::iconic(w) { return; }
        let _ = win::settle_at(w, m.normal);
        if let Some(r) = win::place(w) { self.places.insert(w, r); }
        log!("{} let go, now {:?}", m.exe, win::place(w));
        self.forget(&m.exe);
    }
    /// The windows without their frame, for putting it back after a crash.
    pub fn bare(&self) -> String { let mut l: Vec<_> = self.held.iter().filter_map(|(w, m)| m.bare.map(|(s, x)| format!("{w} {} {s} {x}\r\n", win::pid(*w)))).collect(); l.sort(); l.concat() }
    pub fn rescue(&self, list: &str) {
        for l in list.lines() {
            let n: Vec<i64> = l.split(' ').filter_map(|x| x.parse().ok()).collect();
            let [w, pid, s, x] = n[..] else { continue };
            let w = w as Id;
            if win::exists(w) && win::pid(w) as i64 == pid && !win::captioned(w) {
                let m = Held { bare: Some((s as u32, x as u32)), ..Held::new(String::new()) };
                self.dress(w, &m);
                log!("gave {} its frame back after a crash", win::exe(pid as u32));
            }
        }
    }
    pub fn release_all(&mut self) { for w in self.held.keys().copied().collect::<Vec<_>>() { self.release(w); } }
    /// Windows without a frame always get it back. The rest only if that's what the user wants.
    pub fn quit(&mut self) {
        // Not the user's doing: they go back to their zones next time.
        let lasts = self.lasts.clone();
        self.met.clear();
        for (w, m) in self.held.clone() { if self.config.settings.undo_on_quit || m.bare.is_some() { self.release(w); } else { win::corners(w, Corners::Usual); } }
        for w in self.calmed.drain() { win::animate(w, true); }
        self.held.clear();
        self.lasts = lasts;
    }
}
