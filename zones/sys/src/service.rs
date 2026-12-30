//! The part that's always running: one thread that listens to what windows do, and puts them where
//! they belong. No hooks into other programs; Windows tells us about changes from outside.
use crate::{bar::{self, Ask, Top}, engine::{self, Engine, Set}, log, overlay::{self, Tag}, swap::{self, Did}, win::{self, Id}};
use serde::Serialize;
use std::{cell::RefCell, collections::HashMap, path::PathBuf, sync::{atomic::{AtomicBool, AtomicIsize, Ordering}, mpsc::{channel, Receiver, Sender}, Arc, Mutex}, time::{Duration, Instant}};
use windows::{core::w, Win32::{Foundation::*, System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount}, UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};
use zones_core::{model::{starters, Button, Config, Layout}, Rect};

pub enum Msg {
    /// The settings changed.
    Config,
    /// Show the zones for a moment. With zones that aren't saved yet, or as they are.
    Flash(Option<Vec<Rect>>),
    /// Back to its own size.
    Release(Id),
    ReleaseAll,
    /// The maximize button of our own window.
    Toggle(Id),
    /// A window that was borderless by its profile and was pulled out by the slim title bar: drag it on.
    Carry(Id, (i32, i32)),
    /// Something the user should know, at the bottom of the screen that window is on.
    Say(Id, String),
    Quit(Sender<()>),
}
pub enum Out {
    Status,
    /// The settings were changed here, by a shortcut or a new screen.
    Config,
}

/// An open window, for choosing apps.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Open { pub id: Id, pub title: String, pub exe: String, pub path: String, pub zone: Option<usize>, pub layout: Option<String> }
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub screens: Vec<win::Screen>,
    /// All screens together.
    pub desk: Rect,
    /// The ready-made layouts for these screens, as they were made.
    pub ready: Vec<Layout>,
    pub windows: Vec<Open>,
    /// False until the open windows have been looked at.
    pub looked: bool,
    /// The program used last.
    pub last: Option<win::Program>,
    /// Programs that run as administrator, so they can't be moved.
    pub refused: Vec<String>,
    /// Shortcut numbers another program has.
    pub keys_taken: Vec<u8>,
    /// The shortcut for choosing another zone belongs to another program.
    pub swap_taken: bool,
    pub fancy_zones: bool,
    /// The separate Zones app is running as well.
    pub zones_app: bool,
}
/// `config` is a copy of what Edgeless keeps with its other settings. Changes made here are told with `Out::Config`.
pub struct Shared { pub config: Mutex<Config>, pub status: Mutex<Status>, pub dir: PathBuf }

const EVENTS: u32 = WM_APP + 1;
const WAKE: u32 = WM_APP + 2;
/// From the part that makes windows borderless: it takes this one, or is done with it.
const GIVE: u32 = WM_APP + 3;
const RETURNED: u32 = WM_APP + 4;
const CLASS: windows::core::PCWSTR = w!("EdgelessZones");
/// The separate Zones app that came before this. It quits when it's sent the second one.
const OLD_APP: windows::core::PCWSTR = w!("ZonesHidden");
const OLD_QUIT: u32 = WM_APP + 3;
/// The number of that shortcut.
const SWAP: i32 = 20;
const FAST: usize = 1;
const SLOW: usize = 2;
static HIDDEN: AtomicIsize = AtomicIsize::new(0);
/// Is our own window open? Looking at every window is only worth it then.
pub static WATCHED: AtomicBool = AtomicBool::new(false);
struct App {
    e: Engine,
    shared: Arc<Shared>,
    rx: Receiver<Msg>,
    out: Box<dyn Fn(Out) + Send>,
    /// When to look at the screens again.
    relay: Option<Instant>,
    /// What's in the file with windows to put right after a crash.
    bare: String,
    lasts: std::collections::BTreeMap<String, engine::Last>,
    keys: Option<zones_core::model::Keys>,
    taken: Vec<u8>,
    looked: Option<Instant>,
    fancy: (bool, Option<Instant>),
    names: HashMap<(Id, u32), (String, String)>,
    /// What programs are called, by their path.
    called: HashMap<String, win::Program>,
    /// How Windows tells us about changes. Only while zones are on.
    ears: Vec<HWINEVENTHOOK>,
    grab: Option<Grab>,
    /// The maximize button the user's own button went down on, if it was one.
    press: Option<Option<Id>>,
    /// Sent to a zone in the middle of a drag, and whether Windows was asked twice to end that.
    sent: Option<(Id, Instant, bool)>,
    /// Where a window from outside the zones was when its drag began.
    start: Option<(Id, Rect)>,
    quick: bool,
    /// Another zone is being chosen.
    swap: Option<Swapping>,
    combo: bool,
    /// What's in front, since when, and what was before that. A click on another window brings that one to the front.
    fronts: (Id, Instant, Id),
    swap_taken: bool,
}
struct Swapping { w: Id, name: String, sets: Vec<(String, Rect, Set)>, tags: Vec<Tag>, /** Where in all of them. */ hot: Option<usize>, under: Vec<usize>, step: i32, typed: Option<(usize, Instant)>, at: (i32, i32), since: Instant }
/// A window that Windows was asked to drag.
struct Grab { w: Id, up: Option<Instant>, native: bool, /** Its title bar was pressed at this spot, held like this. Windows begins once the mouse moves. */ asked: Option<((i32, i32), (i32, i32), Instant)>, /** It has gone to a zone, so nothing may drag it any more. */ over: bool, /** When to ask Windows once more. An app only knows that the button is down after it has seen the mouse move. */ again: Option<Instant> }
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<Vec<(u32, Id, u32)>> = const { RefCell::new(vec![]) };
}
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

/// Who hears about the slim title bar over a window that's borderless by its profile.
type Told = Box<dyn Fn(Ask) + Send>;
static TOLD: Mutex<Option<Told>> = Mutex::new(None);
static OWN_LINE: Mutex<Option<Line>> = Mutex::new(None);
pub(crate) fn tell(a: Ask) { if let Some(f) = &*TOLD.lock().unwrap() { f(a); } }
pub fn on_bar(f: impl Fn(Ask) + Send + 'static) { *TOLD.lock().unwrap() = Some(Box::new(f)); }
/// The windows with a slim title bar that aren't in a zone. Also works while zones are off.
pub fn bars(t: Vec<Top>) { if bar::set_tops(t) { wake(); } }
/// Tells the user something about a window.
pub fn say(w: Id, text: String) { if let Some(l) = &*OWN_LINE.lock().unwrap() { l.send(Msg::Say(w, text)); } }
/// Drags a window on, held at this spot.
pub fn carry(w: Id, grip: (i32, i32)) { if let Some(l) = &*OWN_LINE.lock().unwrap() { l.send(Msg::Carry(w, grip)); } }

/// For sending it messages. Waking it up is part of that.
#[derive(Clone)]
pub struct Line(Sender<Msg>);
impl Line { pub fn send(&self, m: Msg) { let _ = self.0.send(m); wake(); } }
pub fn wake() { let w = HIDDEN.load(Ordering::SeqCst); if w != 0 { unsafe { let _ = PostMessageW(Some(win::h(w)), WAKE, WPARAM(0), LPARAM(0)); } } }

pub fn start(shared: Arc<Shared>, out: impl Fn(Out) + Send + 'static) -> Line {
    let (tx, rx) = channel();
    let (up, ready) = channel::<()>();
    std::thread::spawn(move || unsafe { run(shared, rx, Box::new(out), up) });
    let _ = ready.recv_timeout(Duration::from_secs(5));
    *OWN_LINE.lock().unwrap() = Some(Line(tx.clone()));
    Line(tx)
}
/// Before a window becomes borderless. When this returns, nothing here touches it any more and it has its own frame.
pub fn hand_over(w: Id) {
    if !engine::mark(w, true) { return; }
    let me = HIDDEN.load(Ordering::SeqCst);
    if me == 0 { return; }
    // It can be in the middle of moving something, and then has to be asked again.
    for _ in 0..12 {
        let mut done = 0usize;
        unsafe { SendMessageTimeoutW(win::h(me), GIVE, WPARAM(w as usize), LPARAM(0), SMTO_ABORTIFHUNG, 1000, Some(&mut done)); }
        if done == 1 { return; }
        std::thread::sleep(Duration::from_millis(40));
    }
}
/// After it was put back.
pub fn hand_back(w: Id) {
    if !engine::mark(w, false) { return; }
    let me = HIDDEN.load(Ordering::SeqCst);
    if me != 0 { unsafe { let _ = PostMessageW(Some(win::h(me)), RETURNED, WPARAM(w as usize), LPARAM(0)); } }
}
fn old_app() -> Option<HWND> { unsafe { FindWindowW(OLD_APP, None).ok().filter(|h| !h.is_invalid()) } }
/// Quits the separate Zones app, and keeps it from starting with Windows. Its files stay where they are.
pub fn close_old_app() -> Result<(), String> {
    if let Some(h) = old_app() { let mut done = 0usize; unsafe { SendMessageTimeoutW(h, OLD_QUIT, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, Some(&mut done)); } }
    for _ in 0..60 { if old_app().is_none() { break; } std::thread::sleep(Duration::from_millis(100)); }
    if old_app().is_some() { return Err("Zones didn’t close. Quit it from its tray icon.".into()); }
    win::forget_old_app();
    wake();
    Ok(())
}

/// Windows tells us about changes here. Only noted down, since more can arrive while one is being
/// dealt with.
unsafe extern "system" fn event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, time: u32) {
    if obj != OBJID_WINDOW.0 || child != 0 || h.is_invalid() { return; }
    if ev == EVENT_OBJECT_LOCATIONCHANGE && GetAncestor(h, GA_ROOT) != h { return; }
    let first = QUEUE.with(|q| { let mut q = q.borrow_mut(); let e = (ev, h.0 as isize); if !q.iter().any(|x| (x.0, x.1) == e) { q.push((ev, h.0 as isize, time)); } q.len() == 1 });
    if first { let _ = PostMessageW(Some(win::h(HIDDEN.load(Ordering::SeqCst))), EVENTS, WPARAM(0), LPARAM(0)); }
}
fn drain() {
    loop {
        let next = QUEUE.with(|q| { let mut q = q.borrow_mut(); (!q.is_empty()).then(|| q.remove(0)) });
        let Some((ev, w, time)) = next else { return };
        with(|a| match ev {
            EVENT_OBJECT_LOCATIONCHANGE | EVENT_OBJECT_SHOW | EVENT_SYSTEM_MINIMIZEEND => a.e.changed(w, unsafe { GetTickCount() }.wrapping_sub(time)),
            EVENT_OBJECT_DESTROY => a.e.gone(w),
            EVENT_SYSTEM_FOREGROUND => a.e.front(w),
            EVENT_SYSTEM_MOVESIZESTART => a.e.drag_start(w),
            EVENT_SYSTEM_MOVESIZEEND => { overlay::clear(); a.e.drag_end(w); }
            _ => {}
        });
    }
}

impl App {
    fn hear(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Config => { let c = self.shared.config.lock().unwrap().clone(); self.take(c); }
                Msg::Flash(None) => self.flash(1800),
                Msg::Flash(Some(z)) => overlay::show(&z, None, self.e.color(), None, Some(1800)),
                Msg::Release(w) => self.e.release(w),
                Msg::ReleaseAll => self.e.release_all(),
                Msg::Toggle(w) => self.e.toggle(w),
                Msg::Carry(w, grip) => self.drag_on(w, grip),
                Msg::Say(w, text) => self.say(w, &text),
                Msg::Quit(done) => { self.swap_end(None); overlay::clear(); bar::hide(); self.e.quit(); self.keep(); log!("quit"); let _ = done.send(()); unsafe { PostQuitMessage(0) } }
            }
        }
        self.keep();
        self.pace();
    }
    /// Looks often only while there's something to look for: zones, or a borderless window with a slim title bar.
    fn pace(&mut self) {
        let quick = self.e.config.on || self.grab.is_some() || bar::busy() || bar::carrying() || !bar::tops().is_empty();
        if quick == std::mem::replace(&mut self.quick, quick) { return; }
        let me = Some(win::h(HIDDEN.load(Ordering::SeqCst)));
        unsafe { if quick { SetTimer(me, FAST, 25, None); } else { let _ = KillTimer(me, FAST); } }
    }
    /// Starts or stops listening. While it's off nothing is watched, and windows are left the way they are.
    fn power(&mut self) {
        overlay::sizes(self.e.config.settings.sizes);
        let me = Some(win::h(HIDDEN.load(Ordering::SeqCst)));
        let on = self.e.config.on;
        if on == !self.ears.is_empty() { return; }
        log!("zones are {}", if on { "on" } else { "off" });
        unsafe {
            if on {
                self.ears = [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE)]
                    .iter().map(|&(a, b)| SetWinEventHook(a, b, None, Some(event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)).collect();
                if self.ears.iter().any(|h| h.is_invalid()) { log!("Windows didn't let us listen for changes"); }
                self.e.front(win::front());
            } else {
                for x in self.ears.drain(..) { let _ = UnhookWinEvent(x); }
            }
            SetTimer(me, SLOW, if on { 200 } else { 1000 }, None);
        }
        self.pace();
    }
    fn flash(&self, ms: u32) {
        let all = self.e.everything();
        let tags = overlay::tags(all.iter().map(|s| s.zones.len()));
        let z: Vec<Rect> = all.into_iter().flat_map(|s| s.zones).collect();
        overlay::show_as(&z, &tags, None, self.e.color(), None, Some(ms));
    }
    fn take(&mut self, c: Config) {
        if c.on != self.e.config.on {
            // Off: borderless windows get their frame back, the rest stays put. On: whatever is open now counts as it is.
            if !c.on { self.swap_end(None); overlay::clear(); bar::hide(); self.e.quit(); }
            self.e = Engine::new(c.clone());
            self.set_keys(&c);
            self.power();
            if c.on && c.settings.flash { self.flash(1600); }
            return;
        }
        if self.keys != Some(c.settings.keys) || self.e.config.settings.swap != c.settings.swap { self.set_keys(&c); }
        overlay::sizes(c.settings.sizes);
        // Other layouts, not only another look for one: show where the zones are now.
        let (was, now) = ((self.e.config.screens.clone(), self.e.config.as_one, self.e.config.across.clone()), (c.screens.clone(), c.as_one, c.across.clone()));
        self.e.adopt(c);
        if was != now && self.swap.is_some() { self.swap_sets(); }
        else if was != now && self.e.config.on && self.e.config.settings.flash { self.flash(1100); }
    }
    /// Settings changed on this side.
    fn change(&mut self, f: impl FnOnce(&mut Config)) {
        let c = { let mut c = self.shared.config.lock().unwrap(); f(&mut c); c.tidy(); c.clone() };
        self.take(c);
        (self.out)(Out::Config);
    }
    /// Every screen has a layout.
    fn meet(&mut self) {
        let need = self.e.screens.iter().any(|s| !self.e.config.screens.get(&s.id).is_some_and(|l| self.e.config.layout(l).is_some()));
        if need { let all = self.e.screens.clone(); self.change(|c| for s in &all { c.meet(&s.id, s.full.w, s.full.h); }); }
    }
    fn set_keys(&mut self, c: &Config) {
        let k = c.settings.keys;
        self.keys = Some(k);
        self.taken.clear();
        let w = win::h(HIDDEN.load(Ordering::SeqCst));
        let mods = [(k.alt, MOD_ALT), (k.ctrl, MOD_CONTROL), (k.shift, MOD_SHIFT), (k.win, MOD_WIN)].iter().filter(|m| m.0).fold(MOD_NOREPEAT.0, |a, m| a | m.1 .0);
        for n in 1..=9u8 {
            unsafe {
                let _ = UnregisterHotKey(Some(w), n as i32);
                if c.on && k.on && RegisterHotKey(Some(w), n as i32, HOT_KEY_MODIFIERS(mods), 0x30 + n as u32).is_err() { self.taken.push(n); }
            }
        }
        // A mouse button can't be registered, so that one is looked at instead.
        let s = &c.settings.swap;
        let mods = [(s.alt, MOD_ALT), (s.ctrl, MOD_CONTROL), (s.shift, MOD_SHIFT), (s.win, MOD_WIN)].iter().filter(|m| m.0).fold(MOD_NOREPEAT.0, |a, m| a | m.1 .0);
        unsafe { let _ = UnregisterHotKey(Some(w), SWAP); self.swap_taken = c.on && s.on && !s.mouse() && RegisterHotKey(Some(w), SWAP, HOT_KEY_MODIFIERS(mods), s.vk).is_err(); }
        if !self.taken.is_empty() { log!("shortcuts another program has: {:?}", self.taken); }
    }
    /// The number was pressed: for the screen the mouse is on, or else the first it means something for.
    fn key(&mut self, n: u8) {
        if self.e.config.as_one {
            if let Some(id) = self.e.config.by_key(n, 0, 0).map(|l| l.id.clone()) { self.change(|c| c.across = id); }
            return;
        }
        let mouse = win::cursor();
        let mut all = self.e.screens.clone();
        all.sort_by_key(|s| !s.full.has(mouse));
        let hit = all.iter().find_map(|s| self.e.config.by_key(n, s.full.w, s.full.h).map(|l| (s.id.clone(), l.id.clone(), l.name.clone())));
        if let Some((screen, id, name)) = hit { log!("shortcut {n}: {name}"); self.change(|c| { c.screens.insert(screen, id); }); }
    }
    /// Remembers which windows have no frame, for after a crash.
    fn keep(&mut self) {
        if self.e.note() || self.e.lasts != self.lasts {
            self.lasts = self.e.lasts.clone();
            if let Ok(j) = serde_json::to_string(&self.lasts) { let _ = std::fs::write(self.shared.dir.join("zones-last.json"), j); }
        }
        let now = self.e.bare();
        if now == self.bare { return; }
        let p = self.shared.dir.join("zones-undo.txt");
        let _ = if now.is_empty() { std::fs::remove_file(p) } else { std::fs::write(p, &now) };
        self.bare = now;
    }
    fn look(&mut self) {
        let watched = WATCHED.load(Ordering::SeqCst);
        if self.looked.is_some_and(|t| t.elapsed() < Duration::from_millis(if watched { 700 } else { 5000 })) { return; }
        self.looked = Some(Instant::now());
        if watched && self.fancy.1.is_none_or(|t| t.elapsed() > Duration::from_secs(6)) { self.fancy = (win::running("PowerToys.FancyZones.exe"), Some(Instant::now())); }
        let mut windows = vec![];
        if watched {
            for w in win::all() {
                if win::pid(w) == std::process::id() || win::unfit(w).is_some() && !self.e.held.contains_key(&w) { continue; }
                let title = win::title(w);
                if title.is_empty() { continue; }
                let pid = win::owner(w);
                let (exe, path) = self.names.entry((w, pid)).or_insert_with(|| (win::exe(pid), win::path_of(pid).unwrap_or_default())).clone();
                let held = self.e.held.get(&w);
                windows.push(Open { id: w, title, exe, path, zone: held.map(|m| m.zone), layout: held.map(|m| m.layout.clone()) });
            }
        }
        let last = self.e.last.filter(|w| win::exists(*w)).and_then(|w| {
            let pid = win::owner(w);
            let (exe, path) = self.names.entry((w, pid)).or_insert_with(|| (win::exe(pid), win::path_of(pid).unwrap_or_default())).clone();
            if exe.is_empty() { return None; }
            Some(self.called.entry(if path.is_empty() { exe.clone() } else { path.clone() }).or_insert_with_key(|k| win::Program { exe, path, ..win::program(k) }).clone())
        });
        let mut ready: Vec<Layout> = vec![];
        for q in &self.e.screens { for l in starters(q.full.w, q.full.h) { if !ready.iter().any(|x| x.id == l.id) { ready.push(l); } } }
        let s = Status { screens: self.e.screens.clone(), desk: self.e.desk(), ready, windows, looked: watched, last, refused: self.e.refused.clone(), keys_taken: self.taken.clone(), swap_taken: self.swap_taken, fancy_zones: self.fancy.0, zones_app: watched && old_app().is_some() };
        let new = { let mut now = self.shared.status.lock().unwrap(); let new = *now != s; *now = s; new };
        if new { (self.out)(Out::Status); }
    }
    /// Looks after a window that was pulled out by the slim title bar.
    fn carry(&mut self) {
        if let Some(w) = bar::given_up() {
            overlay::clear();
            // Not from a zone: back where the drag began, which is how the other side knows.
            if !self.e.give_up(w) { if let Some((_, r)) = self.start.take().filter(|s| s.0 == w) { let _ = win::put(w, r, Default::default()); } }
        }
        let Some(g) = &mut self.grab else { return };
        if win::tapped(VK_ESCAPE) { bar::escape(g.w); }
        let (moving, pressed) = (win::moving() == Some(g.w), win::pressed());
        g.native |= moving;
        if let Some((at, grip, since)) = g.asked {
            let c = win::cursor();
            if moving || !pressed || g.over { g.asked = None; }
            // The mouse is well on its way, but the window isn't.
            else if since.elapsed() > Duration::from_millis(250) && (c.0 - at.0).abs().max((c.1 - at.1).abs()) > 12 && (win::answers(g.w) || since.elapsed() > Duration::from_secs(1)) {
                g.asked = None;
                log!("dragged by hand");
                bar::follow(g.w, grip);
                win::grab(g.w);
            }
        }
        if moving || !pressed || g.over { g.again = None; }
        if g.again.is_some_and(|t| Instant::now() > t) && self.start.is_some_and(|(w, r)| w == g.w && win::place(w).is_some_and(|n| !n.near(&r, 12))) && win::answers(g.w) { g.again = None; win::grab(g.w); }
        if pressed && !g.over { g.up = None; } else { bar::hold(0); }
        if !pressed || g.over {
            let up = g.up.get_or_insert_with(Instant::now).elapsed();
            // The button came up before Windows had really begun, and nobody told it.
            if moving && up > Duration::from_millis(120) { win::drop_it(g.w); g.up = None; }
            // A slow app can still begin a moment later.
            else if !moving && (g.native || up > Duration::from_secs(1)) { { self.grab = None; bar::hold(0); } }
        } else if g.native && !moving {
            // Over with the button still down: that was Escape.
            bar::escape(g.w);
            { self.grab = None; bar::hold(0); }
        }
    }
    /// Goes on dragging a window that has just got its own title bar back, held at this spot.
    fn drag_on(&mut self, w: Id, grip: (i32, i32)) {
        bar::hide();
        bar::begin();
        // The mouse may have moved on since.
        let c = win::cursor();
        if let Some(r) = win::place(w).filter(|r| (r.x, r.y) != (c.0 - grip.0, c.1 - grip.1)) { let _ = win::put(w, Rect { x: c.0 - grip.0, y: c.1 - grip.1, ..r }, Default::default()); }
        self.start = win::place(w).map(|r| (w, r));
        bar::hold(w);
        if self.e.config.on { self.e.drag_start(w); }
        let asked = win::press_title(w).then(|| (c, grip, Instant::now()));
        // An app that draws its own title bar: the window follows the mouse until Windows takes over, if it does.
        if asked.is_none() { bar::follow(w, grip); win::grab(w); }
        self.grab = Some(Grab { w, up: None, native: false, again: asked.is_none().then(|| Instant::now() + Duration::from_millis(120)), asked, over: false });
    }
    /// The user's own button on a maximize button. It counts when it's let go there too, like any button.
    fn click(&mut self) {
        let z = self.e.config.settings.zone_click;
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let key = match z.button { _ if !z.on => return, Button::Left | Button::Middle => VK_MBUTTON, Button::Right => if swapped { VK_LBUTTON } else { VK_RBUTTON }, Button::Back => VK_XBUTTON1, Button::Forward => VK_XBUTTON2 };
        let state = unsafe { GetAsyncKeyState(key.0 as i32) } as u16;
        let (down, tapped) = (state & 0x8000 != 0, state & 1 != 0);
        // Which button is held during a drag doesn't matter to Windows, so it's free for this. The left one is
        // busy then, and the middle one stands in for it.
        if self.e.dragging() && win::pressed() {
            // The right button opens a menu when it comes up, so that one waits until then.
            let hit = if z.button == Button::Right { !down && (tapped || self.press.is_some()) } else { tapped || down && self.press.is_none() };
            self.press = down.then_some(None);
            if hit { if let Some(w) = self.e.send() { overlay::clear(); if let Some(g) = &mut self.grab { g.over = true; } if bar::carrying() { bar::let_go() } else { win::drop_it(w) } self.sent = Some((w, Instant::now(), false)); } }
            return;
        }
        if z.button == Button::Left { return; }
        match (self.press, down) {
            (None, true) => self.press = Some(win::max_button(win::cursor())),
            // Down and up again since the last look.
            (None, false) if !tapped => {}
            (Some(_), true) => {}
            (was, false) => {
                self.press = None;
                let Some(w) = win::max_button(win::cursor()).filter(|w| was.is_none_or(|x| x == Some(*w))) else { return };
                // The right button also opens a menu there.
                if z.button == Button::Right { std::thread::sleep(Duration::from_millis(60)); unsafe { let _ = PostMessageW(Some(win::h(w)), WM_CANCELMODE, WPARAM(0), LPARAM(0)); } }
                self.e.clicked(w);
            }
        }
    }
    /// A window that was sent to a zone goes there as soon as its drag is over.
    fn sent(&mut self) {
        let Some((w, t, twice)) = self.sent else { return };
        let over = !bar::carrying() && win::moving() != Some(w);
        if self.e.dragged_now() != Some(w) { self.sent = None; }
        else if over || t.elapsed() > Duration::from_millis(500) { self.sent = None; overlay::clear(); self.e.drag_end(w); }
        else if !twice && t.elapsed() > Duration::from_millis(150) { self.sent = Some((w, t, true)); win::cancel(w); }
    }
    fn say(&self, w: Id, text: &str) {
        let screen = win::seen(w).and_then(|r| self.e.screen_at(r.center())).or(self.e.screens.first()).map_or(Rect::new(0, 0, 1920, 1080), |s| s.full);
        swap::say(text, screen, win::scale(w), Some(3500));
    }
    /// Was the shortcut for choosing another zone pressed, when that's a mouse button?
    fn combo(&mut self) -> bool {
        let s = &self.e.config.settings.swap;
        let mods = s.on && s.mouse() && win::down(VK_CONTROL) == s.ctrl && win::down(VK_MENU) == s.alt && win::down(VK_SHIFT) == s.shift && (win::down(VK_LWIN) || win::down(VK_RWIN)) == s.win;
        // Only asked about now, because asking also forgets a quick click someone else is waiting for.
        if !mods { self.combo = false; return false; }
        let turned = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let state = unsafe { GetAsyncKeyState(if s.vk == VK_RBUTTON.0 as u32 && turned { VK_LBUTTON.0 as i32 } else { s.vk as i32 }) } as u16;
        let (down, tapped) = (state & 0x8000 != 0, state & 1 != 0);
        let hit = tapped || down && !self.combo;
        self.combo = down;
        hit
    }
    /// The shortcut: starts choosing a zone for the borderless window in front, or stops.
    fn swap_key(&mut self) {
        if self.swap.is_some() { return self.swap_end(None); }
        if !self.e.config.on || self.e.dragging() { return; }
        let bare = |w: Id| w != 0 && (engine::taken(w) || self.e.held.get(&w).is_some_and(|m| m.bare.is_some()));
        let (f, was) = (win::front(), self.fronts);
        // The click itself may have just called up another one.
        let before = if was.0 != f { was.0 } else if was.1.elapsed() < Duration::from_millis(300) { was.2 } else { 0 };
        let w = if bare(before) && win::exists(before) { before } else { f };
        if w == 0 || win::iconic(w) || win::pid(w) == std::process::id() { return; }
        let exe = win::exe(win::owner(w));
        let name = { let t = win::title(w); if t.is_empty() { exe.clone() } else if t.chars().count() > 40 { t.chars().take(38).collect::<String>() + "…" } else { t } };
        if !bare(w) {
            log!("no zone to choose for {exe}: it isn't borderless");
            return self.say(w, &format!("{name} isn’t borderless"));
        }
        log!("choosing another zone for {exe}");
        bar::hide();
        overlay::clear();
        self.swap = Some(Swapping { w, name, sets: vec![], tags: vec![], hot: None, under: vec![], step: 0, typed: None, at: win::cursor(), since: Instant::now() });
        swap::begin(win::down(VK_LWIN) || win::down(VK_RWIN));
        self.swap_sets();
        self.swap_tick();
    }
    /// The zones to choose from. Also after switching to another layout meanwhile.
    fn swap_sets(&mut self) {
        let Some(w) = self.swap.as_ref().map(|s| s.w) else { return };
        let sets: Vec<(String, Rect, Set)> = if self.e.config.as_one { self.e.screens.first().map(|s| (String::new(), self.e.desk(), self.e.set_for(s))).into_iter().collect() } else { self.e.screens.iter().map(|s| (s.id.clone(), s.full, self.e.set_for(s))).collect() };
        // What the app says, and at least a size most of them can still draw. Games are pickier.
        let (own, floor) = (win::least(w), if engine::game(w) { (640, 360) } else { (300, 200) });
        let (mw, mh) = (own.0.max(floor.0), own.1.max(floor.1));
        let mut tags = overlay::tags(sets.iter().map(|s| s.2.zones.len()));
        for (t, z) in tags.iter_mut().zip(sets.iter().flat_map(|s| &s.2.zones)) { t.small = z.w < mw || z.h < mh; }
        let several = sets.iter().any(|(_, _, s)| s.zones.iter().enumerate().any(|(i, a)| s.zones[..i].iter().any(|b| a.overlap(b) > 400)));
        let s = self.swap.as_mut().unwrap();
        (s.sets, s.tags, s.hot, s.under, s.step, s.typed) = (sets, tags, None, vec![], 0, None);
        let text = format!("Click a zone for {}{}. Esc to cancel", s.name, if several { ", scroll where zones overlap" } else { "" });
        let screen = win::seen(w).and_then(|r| self.e.screen_at(r.center())).or(self.e.screens.first()).map(|s| s.full);
        if let Some(r) = screen { swap::say(&text, r, win::scale(w), None); }
    }
    fn swap_tick(&mut self) {
        if self.combo() { return self.swap_end(None); }
        let Some(s) = self.swap.as_mut() else { return };
        if !win::exists(s.w) || win::iconic(s.w) { return self.swap_end(None); }
        if s.since.elapsed() < Duration::from_millis(400) { swap::insist(); }
        else if win::front() != swap::open() && win::tapped(VK_ESCAPE) { return self.swap_end(None); }
        let mut take = false;
        for d in swap::did() {
            match d {
                // Coming to the front takes a moment, and the app may fight for it.
                Did::Leave if s.since.elapsed() < Duration::from_millis(400) && win::front() == s.w => {}
                Did::Leave => return self.swap_end(None),
                Did::Click | Did::Enter => take = true,
                Did::Wheel(n) => { s.step += n; s.typed = None; }
                // More than nine zones: a second digit soon after belongs to the first.
                Did::Digit(n) => { let n = match s.typed { Some((o, t)) if t.elapsed() < Duration::from_millis(1200) && o < 10 => o * 10 + n as usize, _ => n as usize }; s.typed = Some((n, Instant::now())); }
            }
        }
        let c = win::cursor();
        if c != s.at { s.at = c; if s.typed.is_some_and(|t| t.1.elapsed() > Duration::from_millis(300)) { s.typed = None; } }
        let all: Vec<Rect> = s.sets.iter().flat_map(|x| x.2.zones.clone()).collect();
        // The screen the mouse is on, and where its zones begin in the list of all of them.
        let here = s.sets.iter().position(|x| x.1.has(c)).unwrap_or(0);
        let first: usize = s.sets[..here.min(s.sets.len())].iter().map(|x| x.2.zones.len()).sum();
        let count = s.sets.get(here).map_or(0, |x| x.2.zones.len());
        let hot = match s.typed {
            Some((n, _)) => (1..=count).contains(&n).then(|| first + n - 1),
            None => {
                let under: Vec<usize> = swap::stack(&all[first..first + count], c, self.e.config.settings.tie).into_iter().map(|i| i + first).filter(|i| !s.tags[*i].small).collect();
                if under != s.under { s.under = under; s.step = 0; }
                (!s.under.is_empty()).then(|| s.under[s.step.rem_euclid(s.under.len() as i32) as usize])
            }
        }.filter(|i| !s.tags[*i].small);
        let new = hot != s.hot || !overlay::showing();
        s.hot = hot;
        if take { if let Some(i) = hot { return self.swap_end(Some(i)); } }
        let color = self.e.color();
        let s = self.swap.as_ref().unwrap();
        if new { overlay::show_as(&all, &s.tags, hot, color, None, None); swap::raise_note(); }
    }
    fn swap_end(&mut self, to: Option<usize>) {
        let Some(s) = self.swap.take() else { return };
        overlay::clear();
        swap::end(s.w);
        self.press = Some(None);
        let Some(mut i) = to else { return };
        for (screen, _, set) in &s.sets {
            if i >= set.zones.len() { i -= set.zones.len(); continue; }
            log!("zone {} {:?} chosen", i + 1, set.zones[i]);
            if engine::taken(s.w) { tell(Ask::Place(s.w, bar::Spot { layout: set.layout.clone(), zone: i, screen: screen.clone(), normal: None, asked: true })); }
            else { self.e.move_to(s.w, &set.layout, i, set.zones[i]); self.keep(); }
            return;
        }
    }
    fn fast(&mut self) {
        // Nothing else while a zone is being chosen: the mouse is only for that.
        if self.swap.is_some() { self.swap_tick(); return self.pace(); }
        if self.e.config.on && self.combo() { self.press = Some(None); return self.swap_key(); }
        let f = win::front();
        if f != self.fronts.0 { self.fronts = (f, Instant::now(), self.fronts.0); }
        if self.e.config.on { self.click(); self.sent(); }
        self.carry();
        if self.e.config.on { self.follow_drag(); }
        if bar::busy() || !bar::tops().is_empty() || self.e.held.values().any(|m| m.bare.is_some()) { bar::tick(&self.e); }
        for ask in bar::asks() {
            // When it's pulled, the bar stays until the window has its own.
            if !matches!(ask, Ask::DragOut(..)) { bar::hide(); }
            let (Ask::Release(w) | Ask::Minimize(w) | Ask::Close(w) | Ask::DragOut(w, ..) | Ask::Place(w, _)) = ask;
            match ask {
                Ask::Minimize(w) => win::show(w, SW_MINIMIZE),
                Ask::Close(w) => unsafe { let _ = PostMessageW(Some(win::h(w)), WM_CLOSE, WPARAM(0), LPARAM(0)); },
                // Someone else made that one borderless, and knows how to put it back.
                _ if engine::taken(w) => tell(ask),
                Ask::Place(..) => {}
                Ask::Release(w) => self.e.release(w),
                // Windows does the dragging, so it's as smooth as with any other window.
                Ask::DragOut(w, part, y) => if let Some(grip) = self.e.pull(w, part, y) { self.drag_on(w, grip); },
            }
        }
        self.pace();
    }
    fn follow_drag(&mut self) {
        // In case Windows didn't tell us that a drag began or ended.
        match (self.e.dragged_now(), win::pressed()) {
            (None, true) => if let Some(w) = win::moving() { self.e.drag_start(w); },
            (Some(w), false) if win::moving().is_none() && !bar::carrying() => { overlay::clear(); self.e.drag_end(w); }
            _ => {}
        }
        // Once the button is up, the last zone under the mouse counts, even if Shift is let go before Windows tells us.
        if self.e.dragging() && win::pressed() {
            let color = self.e.color();
            match self.e.aim() { Some((w, set, hot)) => overlay::show(&set.zones, hot, color, Some(w), None), None => overlay::clear() }
        }
    }
    fn slow(&mut self) {
        if self.e.config.on { self.e.sweep(); self.e.arrive(); self.e.check(); self.keep(); }
        if self.relay.is_some_and(|t| t <= Instant::now()) {
            self.relay = None;
            log!("the screens or the taskbar changed");
            self.e.rescreen();
            self.meet();
            self.looked = None;
        }
        self.look();
        self.pace();
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        EVENTS => drain(),
        WAKE => { with(|x| { x.hear(); x.looked = None; x.look(); }); }
        GIVE => return LRESULT(with(|x| { overlay::clear(); bar::hide(); x.e.give(a.0 as Id); x.keep(); }).is_some() as isize),
        RETURNED => { with(|x| x.e.returned(a.0 as Id)); }
        WM_HOTKEY if a.0 == SWAP as usize => { with(App::swap_key); }
        WM_HOTKEY => { with(|x| x.key(a.0 as u8)); }
        WM_TIMER if a.0 == FAST => { with(App::fast); }
        WM_TIMER if a.0 == SLOW => { with(App::slow); }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE if m == WM_DISPLAYCHANGE || a.0 == SPI_SETWORKAREA.0 as usize => { with(|x| x.relay = Some(Instant::now() + Duration::from_millis(600))); }
        WM_ENDSESSION if a.0 != 0 => { with(|x| { x.e.quit(); x.keep(); }); }
        _ => return DefWindowProcW(h, m, a, l),
    }
    LRESULT(0)
}

unsafe fn run(shared: Arc<Shared>, rx: Receiver<Msg>, out: Box<dyn Fn(Out) + Send>, up: Sender<()>) {
    let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let _ = std::fs::create_dir_all(&shared.dir);
    log::start(&shared.dir.join("zones-log.txt"));
    log!("Edgeless {}", env!("CARGO_PKG_VERSION"));
    let inst = GetModuleHandleW(None).unwrap_or_default();
    let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: CLASS, ..Default::default() };
    RegisterClassW(&c);
    overlay::register();
    bar::create();
    swap::create();
    let Ok(h) = CreateWindowExW(Default::default(), CLASS, w!(""), Default::default(), 0, 0, 0, 0, None, None, Some(inst.into()), None) else { return };
    HIDDEN.store(h.0 as isize, Ordering::SeqCst);
    let mut e = Engine::new(shared.config.lock().unwrap().clone());
    e.rescue(&std::fs::read_to_string(shared.dir.join("zones-undo.txt")).unwrap_or_default());
    let lasts: std::collections::BTreeMap<String, engine::Last> = std::fs::read_to_string(shared.dir.join("zones-last.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    e.lasts = lasts.clone();
    let mut a = App { e, shared, rx, out, relay: None, bare: String::new(), lasts, keys: None, taken: vec![], looked: None, fancy: (false, None), names: HashMap::new(), called: HashMap::new(), ears: vec![], grab: None, press: None, sent: None, start: None, quick: false, swap: None, combo: false, fronts: (0, Instant::now(), 0), swap_taken: false };
    let c = a.e.config.clone();
    a.set_keys(&c);
    a.meet();
    a.power();
    SetTimer(Some(h), SLOW, if c.on { 200 } else { 1000 }, None);
    a.look();
    APP.with(|x| *x.borrow_mut() = Some(a));
    let _ = up.send(());
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    with(|a| for x in a.ears.drain(..) { unsafe { let _ = UnhookWinEvent(x); } });
    let _ = DestroyWindow(h);
}
