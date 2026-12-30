//! Reading and changing other programs' windows, only ever from the outside: with the same calls
//! that move, resize and style any window. Nothing is loaded into the other program.
use crate::win::narrow;
use edgeless_core::model::{Profile, Rect, Screen};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::{w, BOOL},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::{Magnification::*, Shell::*, WindowsAndMessaging::*},
    },
};

pub type Id = isize;
pub(crate) fn h(id: Id) -> HWND { HWND(id as _) }
fn rect(r: RECT) -> Rect { Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top) }

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub id: Id,
    pub pid: u32,
    pub title: String,
    pub class: String,
    pub rect: Rect,
    pub minimized: bool,
    /// Without a title bar or an edge to drag, like a splash screen or a game that's borderless itself.
    pub bare: bool,
}

/// Every normal window that's open, front to back.
pub fn all() -> Vec<Win> {
    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<Win>);
        if let Some(x) = look(w) { out.push(x); }
        BOOL(1)
    }
    let mut out: Vec<Win> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}
pub(crate) unsafe fn look(w: HWND) -> Option<Win> {
    let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
    if !IsWindowVisible(w).as_bool() || (ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0) || ex & WS_EX_NOACTIVATE.0 != 0 { return None; }
    if GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid() && IsWindowVisible(o).as_bool()) { return None; }
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
    if cloaked != 0 { return None; }
    let mut pid = 0;
    GetWindowThreadProcessId(w, Some(&mut pid));
    if pid == 0 || pid == std::process::id() { return None; }
    let mut buf = [0u16; 256];
    if GetWindowTextW(w, &mut buf) == 0 { return None; }
    let title = narrow(&buf);
    let mut buf = [0u16; 128];
    GetClassNameW(w, &mut buf);
    let class = narrow(&buf);
    if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class.as_str()) { return None; }
    let style = GetWindowLongW(w, GWL_STYLE) as u32;
    let bare = style & WS_CAPTION.0 != WS_CAPTION.0 && style & WS_THICKFRAME.0 == 0;
    Some(Win { id: w.0 as isize, pid, title, class, rect: place(w.0 as isize)?, minimized: IsIconic(w).as_bool(), bare })
}

pub fn place(id: Id) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h(id), &mut r).ok()?; }
    Some(rect(r))
}
/// The picture inside the window, in desktop pixels.
pub fn inside(id: Id) -> Option<Rect> {
    let (mut r, mut p) = (RECT::default(), POINT::default());
    unsafe {
        GetClientRect(h(id), &mut r).ok()?;
        if !ClientToScreen(h(id), &mut p).as_bool() { return None; }
    }
    Some(Rect::new(p.x, p.y, r.right, r.bottom))
}
pub fn exists(id: Id, pid: u32) -> bool {
    let mut p = 0;
    unsafe { IsWindow(Some(h(id))).as_bool() && { GetWindowThreadProcessId(h(id), Some(&mut p)); p == pid } }
}
pub fn zoomed(id: Id) -> bool { unsafe { IsZoomed(h(id)).as_bool() } }
pub fn exists_any(id: Id) -> bool { unsafe { IsWindow(Some(h(id))).as_bool() } }
pub fn minimized(id: Id) -> bool { unsafe { IsIconic(h(id)).as_bool() } }
pub fn front() -> Id { unsafe { GetForegroundWindow().0 as isize } }
pub fn to_front(id: Id) { unsafe { let _ = SetForegroundWindow(h(id)); } }
/// Does it answer? A game busy loading may not, and waiting for it would hold everything up.
pub fn answers(id: Id) -> bool {
    let mut r = 0usize;
    unsafe { !IsHungAppWindow(h(id)).as_bool() && SendMessageTimeoutW(h(id), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 400, Some(&mut r)).0 != 0 }
}

/// How a window was before Edgeless changed it. Kept on disk too, so it can be put back even
/// after Edgeless has been restarted.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Before {
    pub id: Id,
    pub pid: u32,
    style: u32,
    ex: u32,
    pub rect: Rect,
    pub client: (i32, i32),
    menu: isize,
    zoomed: bool,
}
impl Before {
    pub fn of(id: Id, pid: u32) -> Option<Before> {
        unsafe {
            let w = h(id);
            let zoomed = IsZoomed(w).as_bool();
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            // A maximized or minimized window's own size is the one it would go back to.
            let r = if zoomed || IsIconic(w).as_bool() { GetWindowPlacement(w, &mut p).ok()?; rect(p.rcNormalPosition) } else { place(id)? };
            let c = inside(id)?;
            Some(Before { id, pid, style: GetWindowLongW(w, GWL_STYLE) as u32, ex: GetWindowLongW(w, GWL_EXSTYLE) as u32, rect: r, client: (c.w, c.h), menu: GetMenu(w).0 as isize, zoomed })
        }
    }
    pub fn at(self, rect: Rect) -> Before { Before { rect, ..self } }
    /// Goes back to its ordinary size, also if it was maximized.
    pub fn small(self) -> Before { Before { zoomed: false, ..self } }
    fn topmost(&self) -> bool { self.ex & WS_EX_TOPMOST.0 != 0 }
    pub fn same_window(&self, id: Id, pid: u32) -> bool { self.id == id && self.pid == pid }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    /// It runs as administrator and Edgeless doesn't.
    Admin,
    /// It isn't answering at the moment.
    Busy,
    /// It keeps going back to its own size.
    Fights,
    /// The screen or area isn't there right now.
    NoScreen,
    Failed,
}
fn why() -> Trouble { unsafe { if GetLastError() == ERROR_ACCESS_DENIED { Trouble::Admin } else { Trouble::Failed } } }

const EDGES: u32 = WS_CAPTION.0 | WS_THICKFRAME.0;
const EX_EDGES: u32 = WS_EX_DLGMODALFRAME.0 | WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0;
/// Bits a window changes by itself while it's used.
const MOVING: u32 = WS_VISIBLE.0 | WS_MINIMIZE.0 | WS_MAXIMIZE.0 | WS_DISABLED.0;

fn set_long(w: HWND, what: WINDOW_LONG_PTR_INDEX, to: u32) -> Result<(), Trouble> {
    unsafe {
        if GetWindowLongW(w, what) as u32 == to { return Ok(()); }
        SetLastError(ERROR_SUCCESS);
        if SetWindowLongW(w, what, to as i32) == 0 && GetLastError() != ERROR_SUCCESS { return Err(why()); }
    }
    Ok(())
}

/// The part of the frame Windows draws as shadow. The window has to be that much bigger for its
/// visible edge to end up where it should.
fn shadow(w: HWND) -> RECT {
    let (mut a, mut b) = (RECT::default(), RECT::default());
    unsafe {
        let _ = GetWindowRect(w, &mut a);
        if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut b as *mut _ as _, size_of::<RECT>() as u32).is_err() || b.right <= b.left { return RECT::default(); }
    }
    let k = |v: i32| v.clamp(0, 40);
    RECT { left: k(b.left - a.left), top: k(b.top - a.top), right: k(a.right - b.right), bottom: k(a.bottom - b.bottom) }
}

/// Makes the window look and sit the way the profile says. `firm` is for a window that didn't
/// listen the first time. Can be repeated: it always starts from how the window was before.
pub fn shape(id: Id, before: &Before, p: &Profile, goal: Rect, firm: bool) -> Result<Rect, Trouble> {
    let w = h(id);
    if !answers(id) { return Err(Trouble::Busy); }
    unsafe {
        if IsIconic(w).as_bool() || (IsZoomed(w).as_bool() && !p.maximize) { let _ = ShowWindow(w, SW_RESTORE); }
        let now = GetWindowLongW(w, GWL_STYLE) as u32;
        let ex_now = GetWindowLongW(w, GWL_EXSTYLE) as u32;
        let (style, ex) = if p.keep_frame { (before.style, before.ex) } else { (before.style & !EDGES, before.ex & !EX_EDGES) };
        let style = (style & !MOVING) | (now & MOVING);
        let ex = (ex & !WS_EX_TOPMOST.0) | (ex_now & WS_EX_TOPMOST.0);
        let strip = || -> Result<(), Trouble> { set_long(w, GWL_STYLE, style)?; set_long(w, GWL_EXSTYLE, ex) };

        let above = if p.on_top || before.topmost() { Some(HWND_TOPMOST) } else if ex_now & WS_EX_TOPMOST.0 != 0 { Some(HWND_NOTOPMOST) } else { None };
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if above.is_none() { flags |= SWP_NOZORDER; }
        if firm { flags |= SWP_NOSENDCHANGING; }
        if !p.redraw { flags |= SWP_FRAMECHANGED; }
        let put = |r: Rect, more: SET_WINDOW_POS_FLAGS| SetWindowPos(w, above, r.x, r.y, r.w, r.h, flags | more).map_err(|_| why());
        let frame = || -> Result<(), Trouble> {
            if p.redraw {
                let _ = RedrawWindow(Some(w), None, None, RDW_FRAME | RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
                Ok(())
            } else {
                SetWindowPos(w, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER).map_err(|_| why())
            }
        };

        // The menu bar goes first, since it takes up room inside the window.
        let menu = GetMenu(w).0 as isize;
        let want = if p.remove_menu { 0 } else { before.menu };
        if menu != want { let _ = SetMenu(w, (want != 0).then(|| HMENU(want as _))); }

        let grown = |r: Rect| {
            if !p.keep_frame { return r; }
            let s = shadow(w);
            Rect::new(r.x - s.left, r.y - s.top, r.w + s.left + s.right, r.h + s.top + s.bottom)
        };
        let to;
        if p.reverse {
            to = grown(goal);
            put(to, Default::default())?;
            strip()?;
            frame()?;
            if p.nudge {
                put(Rect { w: to.w + 1, h: to.h + 1, ..to }, Default::default())?;
                put(to, Default::default())?;
            }
        } else {
            strip()?;
            if p.redraw { frame()?; }
            to = grown(goal);
            put(to, Default::default())?;
        }
        if p.maximize && !IsZoomed(w).as_bool() { let _ = ShowWindow(w, SW_MAXIMIZE); }
        Ok(if p.maximize { place(id).unwrap_or(to) } else { to })
    }
}

/// Moves a window behind its copy without changing anything else about it, so none of it shows
/// beside the copy. Gives its place, also when it won't move.
pub fn tuck(id: Id, behind: Rect) -> Option<Rect> {
    let now = place(id)?;
    let to = edgeless_core::geometry::middle(&behind, now.w, now.h);
    if now != to && answers(id) {
        unsafe { let _ = SetWindowPos(h(id), None, to.x, to.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER); }
    }
    place(id)
}

/// Did the window stay the way `shape` left it?
pub fn holds(id: Id, before: &Before, p: &Profile, to: Rect) -> bool {
    let style = unsafe { GetWindowLongW(h(id), GWL_STYLE) as u32 };
    let edges = if p.keep_frame { before.style & EDGES } else { 0 };
    style & EDGES == edges && (p.maximize || place(id).is_some_and(|r| r.near(&to, 1)))
}

/// Puts everything back: edges, menu, order, size and place.
pub fn restore(b: &Before) -> Result<(), Trouble> {
    let w = h(b.id);
    if !exists(b.id, b.pid) { return Ok(()); }
    if !answers(b.id) { return Err(Trouble::Busy); }
    unsafe {
        let (now, ex_now) = (GetWindowLongW(w, GWL_STYLE) as u32, GetWindowLongW(w, GWL_EXSTYLE) as u32);
        if now & WS_MAXIMIZE.0 != 0 && !b.zoomed { let _ = ShowWindow(w, SW_RESTORE); }
        let moving = MOVING & !WS_MAXIMIZE.0;
        set_long(w, GWL_STYLE, (b.style & !MOVING) | (now & moving))?;
        set_long(w, GWL_EXSTYLE, (b.ex & !WS_EX_TOPMOST.0) | (ex_now & WS_EX_TOPMOST.0))?;
        if GetMenu(w).0 as isize != b.menu { let _ = SetMenu(w, (b.menu != 0).then(|| HMENU(b.menu as _))); }
        let above = if b.topmost() { HWND_TOPMOST } else { HWND_NOTOPMOST };
        SetWindowPos(w, Some(above), b.rect.x, b.rect.y, b.rect.w, b.rect.h, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED).map_err(|_| why())?;
        if b.zoomed {
            let r = RECT { left: b.rect.x, top: b.rect.y, right: b.rect.right(), bottom: b.rect.bottom() };
            let p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_SHOWMAXIMIZED.0 as u32, rcNormalPosition: r, ..Default::default() };
            let _ = SetWindowPlacement(w, &p);
            if !IsZoomed(w).as_bool() { let _ = ShowWindow(w, SW_MAXIMIZE); }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- screens

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<Screen>);
        let mut i = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
        if GetMonitorInfoW(m, &mut i.monitorInfo).as_bool() {
            out.push(Screen { id: narrow(&i.szDevice), number: 0, primary: i.monitorInfo.dwFlags & 1 != 0, rect: rect(i.monitorInfo.rcMonitor), work: rect(i.monitorInfo.rcWork) });
        }
        BOOL(1)
    }
    let mut out: Vec<Screen> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out.sort_by_key(|s| (s.rect.x, s.rect.y));
    for (n, s) in out.iter_mut().enumerate() { s.number = n + 1; }
    out
}

/// Puts one of our own windows over exactly these pixels.
pub fn cover(id: Id, r: Rect) {
    // Twice: crossing to a screen with another scale makes the first one land at the wrong size.
    for _ in 0..2 { unsafe { let _ = SetWindowPos(h(id), Some(HWND_TOPMOST), r.x, r.y, r.w, r.h, SWP_NOACTIVATE | SWP_FRAMECHANGED); } }
}
static PINNED: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Our own window, when the user wants it above everything.
pub fn pin(id: Option<Id>) {
    let old = PINNED.swap(id.unwrap_or(0), Ordering::SeqCst);
    if old != 0 && Some(old) != id { see_through(old, false); }
    raise_pinned();
}
pub fn pinned() -> Option<(Id, Rect)> {
    let id = PINNED.load(Ordering::SeqCst);
    (id != 0 && unsafe { IsWindowVisible(h(id)).as_bool() } && !minimized(id)).then(|| place(id).map(|r| (id, r))).flatten()
}
/// Puts it back above games that are kept on top too, and above clones.
pub fn raise_pinned() {
    if let Some((id, _)) = pinned() { unsafe { let _ = SetWindowPos(h(id), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER); } }
}
/// Lets clicks through one of our own windows. Needed while the real pointer is somewhere under it
/// and the drawn one isn't.
pub fn see_through(id: Id, on: bool) {
    unsafe {
        let ex = GetWindowLongW(h(id), GWL_EXSTYLE) as u32;
        if (ex & WS_EX_TRANSPARENT.0 != 0) == on || !IsWindow(Some(h(id))).as_bool() { return; }
        if on && ex & WS_EX_LAYERED.0 == 0 {
            SetWindowLongW(h(id), GWL_EXSTYLE, (ex | WS_EX_LAYERED.0) as i32);
            let _ = SetLayeredWindowAttributes(h(id), COLORREF(0), 255, LWA_ALPHA);
        }
        let ex = GetWindowLongW(h(id), GWL_EXSTYLE) as u32;
        SetWindowLongW(h(id), GWL_EXSTYLE, (if on { ex | WS_EX_TRANSPARENT.0 } else { ex & !WS_EX_TRANSPARENT.0 }) as i32);
    }
}
/// Shows one of our own windows without taking the keyboard away from the game.
pub fn show_quietly(id: Id) {
    unsafe {
        let ex = GetWindowLongW(h(id), GWL_EXSTYLE);
        SetWindowLongW(h(id), GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as i32);
        let _ = ShowWindow(h(id), SW_SHOWNOACTIVATE);
    }
}

// ---------------------------------------------------------------- taskbar and pointer

fn taskbars() -> Vec<HWND> {
    let mut out = vec![];
    unsafe {
        out.extend(FindWindowW(w!("Shell_TrayWnd"), None).ok());
        let mut last = None;
        while let Ok(x) = FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) {
            if out.len() > 16 { break; }
            out.push(x);
            last = Some(x);
        }
    }
    out
}
static BAR_HIDDEN: AtomicBool = AtomicBool::new(false);
pub fn taskbar(shown: bool) {
    if shown && !BAR_HIDDEN.swap(false, Ordering::SeqCst) { return; }
    if !shown { BAR_HIDDEN.store(true, Ordering::SeqCst); }
    for b in taskbars() { unsafe { if IsWindowVisible(b).as_bool() != shown { let _ = ShowWindow(b, if shown { SW_SHOWNA } else { SW_HIDE }); } } }
}
/// Is the taskbar set to hide itself?
pub fn taskbar_slides() -> bool {
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 & ABS_AUTOHIDE != 0 }
}
/// Should Windows bring the bar back while it's meant to be hidden, this keeps the pointer off the
/// thin strip that makes it slide out.
pub fn off_taskbar(r: Rect) -> Rect {
    const STRIP: i32 = 3;
    let mut r = r;
    let screens = screens();
    for b in taskbars() {
        if unsafe { !IsWindowVisible(b).as_bool() } { continue; }
        let Some(bar) = place(b.0 as isize) else { continue };
        let Some(s) = edgeless_core::geometry::screen_of(&screens, &bar).map(|s| s.rect).filter(|s| s.overlap(&r) > 0) else { continue };
        let (wide, right, bottom) = (bar.w >= bar.h, r.right(), r.bottom());
        if wide && bar.bottom() >= s.bottom() { r.h = bottom.min(s.bottom() - STRIP) - r.y; }
        else if wide { r.y = r.y.max(s.y + STRIP); r.h = bottom - r.y; }
        else if bar.right() >= s.right() { r.w = right.min(s.right() - STRIP) - r.x; }
        else { r.x = r.x.max(s.x + STRIP); r.w = right - r.x; }
    }
    r
}
/// For starting up after a crash that left it hidden.
pub fn taskbar_rescue() { BAR_HIDDEN.store(true, Ordering::SeqCst); taskbar(true); }

pub fn clip(r: Option<Rect>) {
    unsafe {
        match r {
            Some(r) if r.w > 0 && r.h > 0 => {
                let want = RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() };
                let mut now = RECT::default();
                // Left alone when a game already keeps the pointer in, or a little further in.
                if GetClipCursor(&mut now).is_ok() && now.left >= want.left && now.top >= want.top && now.right <= want.right && now.bottom <= want.bottom { return; }
                let _ = ClipCursor(Some(&want));
            }
            _ => { let _ = ClipCursor(None); }
        }
    }
}
static POINTER_HIDDEN: AtomicBool = AtomicBool::new(false);
/// Hides the pointer everywhere without changing the user's pointer theme. Windows brings it back
/// by itself if Edgeless ever ends without doing so.
pub fn pointer(shown: bool) {
    if POINTER_HIDDEN.swap(!shown, Ordering::SeqCst) == !shown { return; }
    if cfg!(debug_assertions) { return; } // Wine, where test builds run, can't do this
    unsafe {
        // Once for each thread that does this: the engine's, and one for every clone.
        thread_local!(static READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        if !READY.replace(true) { let _ = MagInitialize(); }
        let _ = MagShowSystemCursor(shown);
    }
}
