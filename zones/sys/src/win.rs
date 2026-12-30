//! Reading and moving other programs' windows, only from the outside: the same calls any window
//! mover uses. Nothing is loaded into other programs, and no keyboard or mouse hooks are set.
use std::ffi::c_void;
use base64::Engine as _;
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Devices::Display::*,
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::FileSystem::*,
        System::{Diagnostics::ToolHelp::*, LibraryLoader::{GetModuleHandleW, GetProcAddress}},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use zones_core::Rect;

pub type Id = isize;
pub fn h(id: Id) -> HWND { HWND(id as _) }
pub fn rect(r: RECT) -> Rect { Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top) }
pub fn back(r: Rect) -> RECT { RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() } }
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub fn narrow(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]) }

pub fn place(id: Id) -> Option<Rect> { let mut r = RECT::default(); unsafe { GetWindowRect(h(id), &mut r).ok()?; } Some(rect(r)) }
/// The part of the window that can be seen, without the shadow Windows counts as part of it.
pub fn seen(id: Id) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h(id), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()?; }
    (r.right > r.left).then(|| rect(r))
}
pub fn inside(id: Id) -> Option<Rect> {
    let (mut r, mut p) = (RECT::default(), POINT::default());
    unsafe { GetClientRect(h(id), &mut r).ok()?; if !ClientToScreen(h(id), &mut p).as_bool() { return None; } }
    Some(Rect::new(p.x, p.y, r.right, r.bottom))
}
pub fn zoomed(id: Id) -> bool { unsafe { IsZoomed(h(id)).as_bool() } }
pub fn iconic(id: Id) -> bool { unsafe { IsIconic(h(id)).as_bool() } }
pub fn exists(id: Id) -> bool { unsafe { IsWindow(Some(h(id))).as_bool() } }
pub fn style(id: Id) -> u32 { unsafe { GetWindowLongW(h(id), GWL_STYLE) as u32 } }
pub fn ex(id: Id) -> u32 { unsafe { GetWindowLongW(h(id), GWL_EXSTYLE) as u32 } }
pub fn captioned(id: Id) -> bool { style(id) & WS_CAPTION.0 == WS_CAPTION.0 }
pub fn pid(id: Id) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h(id), Some(&mut p)); } p }
pub fn class(id: Id) -> String { let mut b = [0u16; 128]; unsafe { GetClassNameW(h(id), &mut b); } narrow(&b) }
pub fn title(id: Id) -> String { let mut b = [0u16; 200]; unsafe { GetWindowTextW(h(id), &mut b); } narrow(&b) }
pub fn front() -> Id { unsafe { GetForegroundWindow().0 as isize } }
pub fn cursor() -> (i32, i32) { let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } (p.x, p.y) }
/// The window the user is moving or resizing right now, if any.
pub fn moving() -> Option<Id> {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(GetForegroundWindow(), None), &mut g).ok()?; }
    (g.flags.0 & GUI_INMOVESIZE.0 != 0 && !g.hwndMoveSize.is_invalid()).then_some(g.hwndMoveSize.0 as isize)
}
pub fn root_at(p: (i32, i32)) -> Id { unsafe { GetAncestor(WindowFromPoint(POINT { x: p.0, y: p.1 }), GA_ROOT).0 as isize } }
/// Does this spot belong to the window? Newer apps lay small windows of their own over their title bar.
pub fn covers(id: Id, p: (i32, i32)) -> bool {
    let at = unsafe { WindowFromPoint(POINT { x: p.0, y: p.1 }) };
    if at.is_invalid() { return false; }
    let (root, owner) = unsafe { (GetAncestor(at, GA_ROOT).0 as isize, GetAncestor(at, GA_ROOTOWNER).0 as isize) };
    if root == id || owner == id { return true; }
    let (Some(a), Some(b)) = (place(root), place(id)) else { return false };
    pid(root) == pid(id) && a.x >= b.x - 2 && a.y >= b.y - 2 && a.right() <= b.right() + 2 && a.bottom() <= b.bottom() + 2
}
fn cloaked(id: Id) -> bool { let mut c = 0u32; unsafe { let _ = DwmGetWindowAttribute(h(id), DWMWA_CLOAKED, &mut c as *mut _ as *mut c_void, 4); } c != 0 }
fn topmost(id: Id) -> bool { ex(id) & WS_EX_TOPMOST.0 != 0 }
fn above(id: Id) -> Id { unsafe { GetWindow(h(id), GW_HWNDPREV) }.map_or(0, |w| w.0 as isize) }
/// What keeps this spot of a window from being seen, if anything. Small things that float over everything, such as
/// a clock or a volume display, don't count.
pub fn blocked(id: Id, p: (i32, i32)) -> Option<Id> {
    let at = root_at(p);
    if at == id || covers(id, p) && !captioned(at) { return None; }
    let mut w = unsafe { GetTopWindow(None) }.map_or(0, |w| w.0 as isize);
    while w != 0 && w != id {
        let floats = ex(w) & WS_EX_TRANSPARENT.0 != 0 || topmost(w) && !captioned(w) && pid(w) != std::process::id();
        if !floats && unsafe { IsWindowVisible(h(w)) }.as_bool() && !iconic(w) && !cloaked(w) && seen(w).is_some_and(|r| r.has(p)) {
            let part = pid(w) == pid(id) && !captioned(w) || unsafe { GetAncestor(h(w), GA_ROOTOWNER).0 as isize } == id;
            if !part { return Some(w); }
        }
        w = unsafe { GetWindow(h(w), GW_HWNDNEXT) }.map_or(0, |w| w.0 as isize);
    }
    None
}
/// Puts one of our own windows right on top of another, below everything that's in front of that one.
pub fn lay_on(own: Id, w: Id) {
    if above(w) == own { return; }
    let set = |after: HWND| unsafe { let _ = SetWindowPos(h(own), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING); };
    if topmost(own) != topmost(w) { set(if topmost(w) { HWND_TOPMOST } else { HWND_NOTOPMOST }); }
    if above(w) == own { return; }
    let over = above(w);
    // Below one that floats over everything means on top of the ordinary ones.
    set(if over == 0 || topmost(over) && !topmost(w) { HWND_TOP } else { h(over) });
    if above(w) != own && over != 0 { set(h(over)); }
}
pub fn down(k: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0 } }
/// Held down, or pressed since the last time this was asked.
pub fn tapped(k: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8001 != 0 } }
/// The main mouse button, also when left and right are swapped.
pub fn pressed() -> bool { down(if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON }) }
pub fn scale(id: Id) -> f64 { let d = unsafe { GetDpiForWindow(h(id)) }; if d == 0 { 1. } else { d as f64 / 96. } }

/// The program's file name, in lower case.
pub fn exe(pid: u32) -> String {
    if let Some(p) = path_of(pid) { return p.rsplit('\\').next().unwrap_or(&p).to_lowercase(); }
    every_program(|e| (e.th32ProcessID == pid).then(|| narrow(&e.szExeFile).to_lowercase())).unwrap_or_else(|| "?".into())
}
pub fn running(exe: &str) -> bool { every_program(|e| (narrow(&e.szExeFile).eq_ignore_ascii_case(exe)).then_some(())).is_some() }
fn every_program<T>(mut f: impl FnMut(&PROCESSENTRY32W) -> Option<T>) -> Option<T> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        let mut found = None;
        while more && found.is_none() { found = f(&e); more = Process32NextW(snap, &mut e).is_ok(); }
        let _ = CloseHandle(snap);
        found
    }
}
/// The process a window is really about. Store apps all sit in windows of one shared program, with
/// the app itself inside.
pub fn owner(id: Id) -> u32 {
    let shell = pid(id);
    if class(id) != "ApplicationFrameWindow" { return shell; }
    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
        let f = &mut *(l.0 as *mut (u32, u32));
        let p = pid(w.0 as isize);
        if p != f.0 && p != 0 { f.1 = p; return BOOL(0); }
        BOOL(1)
    }
    let mut f = (shell, 0u32);
    unsafe { let _ = EnumChildWindows(Some(h(id)), Some(each), LPARAM(&mut f as *mut _ as isize)); }
    if f.1 != 0 { f.1 } else { shell }
}

/// Puts one of our own windows over a screen, above everything. Twice, since moving to a screen with
/// another scale changes its size.
pub fn cover(id: Id, r: Rect) {
    for _ in 0..2 { unsafe { let _ = SetWindowPos(h(id), Some(HWND_TOPMOST), r.x, r.y, r.w, r.h, SWP_NOACTIVATE | SWP_FRAMECHANGED); } }
}

/// Is it a normal window people maximize? The reason why not is for the log.
pub fn unfit(id: Id) -> Option<&'static str> {
    let (s, x) = (style(id), ex(id));
    unsafe {
        if !IsWindowVisible(h(id)).as_bool() { return Some("hidden"); }
        if GetAncestor(h(id), GA_ROOT) != h(id) { return Some("part of another window"); }
    }
    if x & WS_EX_TOOLWINDOW.0 != 0 { return Some("tool window"); }
    if s & WS_CAPTION.0 != WS_CAPTION.0 && s & (WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0) == 0 { return Some("no frame, probably full screen by itself"); }
    if cloaked(id) { return Some("on another desktop"); }
    if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland", "MultitaskingViewFrame"].contains(&class(id).as_str()) { return Some("part of Windows"); }
    None
}
pub fn all() -> Vec<Id> {
    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL { (*(l.0 as *mut Vec<Id>)).push(w.0 as isize); BOOL(1) }
    let mut out: Vec<Id> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}
/// A program busy with something would hold us up if we waited for it.
pub fn answers(id: Id) -> bool {
    let mut r = 0usize;
    unsafe { SendMessageTimeoutW(h(id), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 400, Some(&mut r)).0 != 0 }
}

/// `id` stays the same when screens are moved around or plugged in again.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Screen { pub id: String, pub name: String, pub full: Rect, pub work: Rect, pub primary: bool, pub scale: f64 }
fn screen(m: HMONITOR) -> Option<Screen> {
    let mut i = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
    if unsafe { !GetMonitorInfoW(m, &mut i.monitorInfo).as_bool() } { return None; }
    let device = narrow(&i.szDevice);
    let (id, name) = known(&device);
    let (mut dx, mut dy) = (96, 96);
    unsafe { let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy); }
    Some(Screen { id, name, full: rect(i.monitorInfo.rcMonitor), work: rect(i.monitorInfo.rcWork), primary: i.monitorInfo.dwFlags & 1 != 0, scale: dx as f64 / 96. })
}
thread_local!(static NAMES: std::cell::RefCell<Vec<(String, String, String)>> = const { std::cell::RefCell::new(vec![]) });
/// Forgets the screens' names, after screens were plugged in or out.
pub fn forget_screens() { NAMES.with(|n| n.borrow_mut().clear()); }
fn known(device: &str) -> (String, String) {
    NAMES.with(|n| {
        let mut n = n.borrow_mut();
        if !n.iter().any(|x| x.0 == device) {
            *n = names();
            if !n.iter().any(|x| x.0 == device) { n.push((device.into(), device.into(), String::new())); }
        }
        n.iter().find(|x| x.0 == device).map(|x| (x.1.clone(), x.2.clone())).unwrap()
    })
}
/// For each screen: Windows' name for its place, its own lasting id, and what it calls itself.
fn names() -> Vec<(String, String, String)> {
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() { return vec![]; }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).is_err() { return vec![]; }
        let mut out: Vec<(String, String, String)> = vec![];
        for p in &paths[..np as usize] {
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            s.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of_val(&s) as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id };
            let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            t.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size: size_of_val(&t) as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id };
            if DisplayConfigGetDeviceInfo(&mut s.header) != 0 || DisplayConfigGetDeviceInfo(&mut t.header) != 0 { continue; }
            let (device, path) = (narrow(&s.viewGdiDeviceName), narrow(&t.monitorDevicePath));
            if !device.is_empty() { out.push((device.clone(), if path.is_empty() { device } else { path }, narrow(&t.monitorFriendlyDeviceName))); }
        }
        out
    }
}
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL { if let Some(s) = screen(m) { (*(l.0 as *mut Vec<Screen>)).push(s); } BOOL(1) }
    let mut out: Vec<Screen> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out.sort_by_key(|s| (!s.primary, s.full.x, s.full.y));
    for n in 0..out.len() { if out[n].name.is_empty() { out[n].name = format!("Screen {}", n + 1); } }
    out
}
pub fn screen_of(id: Id) -> Option<Screen> { screen(unsafe { MonitorFromWindow(h(id), MONITOR_DEFAULTTONEAREST) }) }
pub fn screen_at(p: (i32, i32)) -> Option<Screen> { screen(unsafe { MonitorFromPoint(POINT { x: p.0, y: p.1 }, MONITOR_DEFAULTTONEAREST) }) }

/// The size a maximized window goes back to, in desktop pixels. Windows keeps it relative to the
/// part of the screen the taskbar leaves free.
pub fn normal(id: Id) -> Option<Rect> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(h(id), &mut p).ok()?; }
    let mut r = rect(p.rcNormalPosition);
    if let Some(s) = screen_of(id) { r.x += s.work.x - s.full.x; r.y += s.work.y - s.full.y; }
    Some(r)
}

pub fn why() -> &'static str { unsafe { if GetLastError() == ERROR_ACCESS_DENIED { "refused: it runs as administrator" } else { "refused" } } }
pub fn put(id: Id, r: Rect, more: SET_WINDOW_POS_FLAGS) -> Result<(), &'static str> {
    unsafe { SetWindowPos(h(id), None, r.x, r.y, r.w, r.h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | more).map_err(|_| why()) }
}
pub fn set_style(id: Id, what: WINDOW_LONG_PTR_INDEX, to: u32) -> Result<(), &'static str> {
    unsafe {
        if GetWindowLongW(h(id), what) as u32 == to { return Ok(()); }
        SetLastError(ERROR_SUCCESS);
        if SetWindowLongW(h(id), what, to as i32) == 0 && GetLastError() != ERROR_SUCCESS { return Err(why()); }
    }
    Ok(())
}
/// Un-maximizes a window straight to a place, without stopping at its old size on the way.
pub fn settle_at(id: Id, r: Rect) -> Result<(), &'static str> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let s = screen_at(r.center()).map(|s| (s.work.x - s.full.x, s.work.y - s.full.y)).unwrap_or_default();
    unsafe {
        if GetWindowPlacement(h(id), &mut p).is_ok() {
            p.rcNormalPosition = back(Rect::new(r.x - s.0, r.y - s.1, r.w, r.h));
            p.showCmd = SW_RESTORE.0 as u32;
            p.flags = Default::default();
            let _ = SetWindowPlacement(h(id), &p);
        }
    }
    // Where that didn't work, in two steps.
    if zoomed(id) { show(id, SW_RESTORE); }
    put(id, r, Default::default())
}
/// Lets a window be maximized the usual way, with this as the size it goes back to.
pub fn maximize_from(id: Id, normal: Rect) {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let s = screen_at(normal.center()).map(|s| (s.work.x - s.full.x, s.work.y - s.full.y)).unwrap_or_default();
    unsafe {
        if GetWindowPlacement(h(id), &mut p).is_ok() {
            p.rcNormalPosition = back(Rect::new(normal.x - s.0, normal.y - s.1, normal.w, normal.h));
            p.showCmd = SW_SHOWMAXIMIZED.0 as u32;
            let _ = SetWindowPlacement(h(id), &p);
        }
    }
    if !zoomed(id) { show(id, SW_MAXIMIZE); }
}
/// Windows 11 rounds the corners of windows that aren't maximized, which leaves holes between zones.
#[derive(Clone, Copy, PartialEq)]
pub enum Corners { Usual, Square, Round }
/// False on Windows 10, which only has square ones.
pub fn corners(id: Id, how: Corners) -> bool {
    let v: i32 = match how { Corners::Usual => 0, Corners::Square => 1, Corners::Round => 2 };
    unsafe { DwmSetWindowAttribute(h(id), DWMWA_WINDOW_CORNER_PREFERENCE, &v as *const _ as _, 4).is_ok() }
}
/// The font Windows writes window titles in, at this size of screen.
pub fn title_font(dpi: u32) -> LOGFONTW {
    let mut m = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    unsafe {
        if SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, m.cbSize, Some(&mut m as *mut _ as _), 0, dpi).is_ok() && m.lfCaptionFont.lfHeight != 0 { return m.lfCaptionFont; }
    }
    let mut f = LOGFONTW { lfHeight: -(12 * dpi as i32 / 96), lfWeight: 400, ..Default::default() };
    for (a, b) in f.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) { *a = b; }
    f
}
/// Is this spot on the maximize button of a window? Windows' own answer, and for apps that draw their buttons
/// themselves without telling Windows, the place where it usually is.
pub fn max_button(c: (i32, i32)) -> Option<Id> {
    let at = unsafe { WindowFromPoint(POINT { x: c.0, y: c.1 }) };
    let id = unsafe { GetAncestor(at, GA_ROOT) }.0 as isize;
    if id == 0 || style(id) & WS_MAXIMIZEBOX.0 == 0 { return None; }
    let spot = LPARAM(((c.1 as u16 as u32) << 16 | c.0 as u16 as u32) as i32 as isize);
    let ask = |w: HWND| { let mut r = 0usize; unsafe { SendMessageTimeoutW(w, WM_NCHITTEST, WPARAM(0), spot, SMTO_ABORTIFHUNG, 150, Some(&mut r)).0 != 0 }.then_some(r as u32) };
    let said = ask(h(id))?;
    if said == HTMAXBUTTON || at.0 as isize != id && ask(at) == Some(HTMAXBUTTON) { return Some(id); }
    let (r, i, k) = (place(id)?, inside(id)?, scale(id));
    let own = i.y - r.y < (18. * k) as i32;
    let from_right = (i.right() - c.0) as f64 / (46. * k);
    (own && ![HTMINBUTTON, HTCLOSE].contains(&said) && (c.1 - i.y) as f64 <= 34. * k && (1.0..2.0).contains(&from_right)).then_some(id)
}
/// Has Windows itself drag a window that the mouse is on with its button down, as if by its title bar.
/// Presses the main mouse button once more, on the window's own title bar under the mouse, so Windows drags it like
/// any other: along the edges of the screen, too. The user is still holding the button, and lets go of it as usual.
/// False if there's no title bar at that spot.
pub fn press_title(id: Id) -> bool {
    let c = cursor();
    let at = unsafe { WindowFromPoint(POINT { x: c.0, y: c.1 }) };
    if root_at(c) != id { return false; }
    let spot = LPARAM(((c.1 as u16 as u32) << 16 | c.0 as u16 as u32) as i32 as isize);
    let mut said = 0usize;
    let heard = unsafe { SendMessageTimeoutW(at, WM_NCHITTEST, WPARAM(0), spot, SMTO_ABORTIFHUNG, 100, Some(&mut said)).0 != 0 };
    if !heard || said as u32 != HTCAPTION { return false; }
    let (up, down) = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { (MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_RIGHTDOWN) } else { (MOUSEEVENTF_LEFTUP, MOUSEEVENTF_LEFTDOWN) };
    let one = |f| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } } };
    // Looked at last of all: pressed again after the user let go, it would stay down.
    let both = [one(up), one(down)];
    pressed() && unsafe { SendInput(&both, size_of::<INPUT>() as i32) == 2 }
}
/// The smallest size the app says it can have.
pub fn least(id: Id) -> (i32, i32) {
    let mut m = MINMAXINFO::default();
    let mut r = 0usize;
    let said = unsafe { SendMessageTimeoutW(h(id), WM_GETMINMAXINFO, WPARAM(0), LPARAM(&mut m as *mut _ as isize), SMTO_ABORTIFHUNG, 150, Some(&mut r)).0 != 0 };
    if said { (m.ptMinTrackSize.x, m.ptMinTrackSize.y) } else { (0, 0) }
}
/// Put at the side or in a corner of the screen by Windows itself.
pub fn snapped(id: Id) -> bool {
    static ASK: std::sync::OnceLock<Option<unsafe extern "system" fn(HWND) -> BOOL>> = std::sync::OnceLock::new();
    #[cfg(debug_assertions)] // Only for the tests, where there's no such thing.
    if !unsafe { GetPropW(h(id), w!("EdgelessSnapped")) }.is_invalid() { return true; }
    let f = ASK.get_or_init(|| unsafe { GetProcAddress(GetModuleHandleW(w!("user32.dll")).ok()?, windows::core::s!("IsWindowArranged")).map(|f| std::mem::transmute(f)) });
    f.is_some_and(|f| unsafe { f(h(id)) }.as_bool())
}
pub fn grab(id: Id) {
    unsafe {
        if front() != id { let _ = SetForegroundWindow(h(id)); }
        let _ = PostMessageW(Some(h(id)), WM_SYSCOMMAND, WPARAM(SC_MOVE as usize | HTCAPTION as usize), LPARAM(0));
    }
}
/// Ends a drag that didn't notice the button coming up.
pub fn drop_it(id: Id) { let c = cursor(); unsafe { let _ = PostMessageW(Some(h(id)), WM_LBUTTONUP, WPARAM(0), LPARAM(((c.1 as u16 as u32) << 16 | c.0 as u16 as u32) as i32 as isize)); } }
/// The same, for one that didn't listen.
pub fn cancel(id: Id) { unsafe { let _ = PostMessageW(Some(h(id)), WM_CANCELMODE, WPARAM(0), LPARAM(0)); } }
/// The accent color picked in Windows' settings, as 0xBBGGRR.
pub fn accent() -> u32 { accents().get(3).or(accents().first()).and_then(|c| zones_core::model::bgr(c)).unwrap_or(0xd47800) }
/// The color most of a thin line of the screen has.
pub fn mostly(x: i32, y: i32, w: i32) -> Option<u32> {
    if w <= 0 { return None; }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -1, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let mut out = None;
        if let Ok(b) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, b.into());
            if BitBlt(dc, 0, 0, w, 1, Some(screen), x, y, SRCCOPY).is_ok() {
                let _ = GdiFlush();
                // Close shades count together, and the answer is a real one of them.
                let mut n = std::collections::HashMap::<u32, (u32, u32)>::new();
                for p in std::slice::from_raw_parts(bits as *const u32, w as usize) { let e = n.entry(p & 0xf8f8f8).or_insert((0, *p)); e.0 += 1; }
                out = n.values().max_by_key(|v| v.0).map(|v| (v.1 & 0xff) << 16 | v.1 & 0xff00 | v.1 >> 16 & 0xff);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        out
    }
}
pub fn show(id: Id, how: SHOW_WINDOW_CMD) { unsafe { let _ = ShowWindow(h(id), how); } }
/// Windows' own grow and shrink animation, for one window.
pub fn animate(id: Id, on: bool) {
    let off = BOOL(!on as i32);
    unsafe { let _ = DwmSetWindowAttribute(h(id), DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as _, 4); }
}

// ---------------------------------------------------------------- programs, startup and other things to ask Windows

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
}
#[repr(C)]
struct ProcessIdInfo {
    pid: usize,
    len: u16,
    max: u16,
    buf: *mut u16,
}

/// Full path of a process' program, asked from Windows rather than from the process.
fn nt_path(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut info = ProcessIdInfo { pid: pid as usize, len: 0, max: 2046, buf: buf.as_mut_ptr() };
    let ok = unsafe { NtQuerySystemInformation(0x58, &mut info as *mut _ as _, size_of::<ProcessIdInfo>() as u32, std::ptr::null_mut()) } >= 0;
    (ok && info.len > 0).then(|| String::from_utf16_lossy(&buf[..info.len as usize / 2]))
}

/// "\Device\HarddiskVolume3\Games\x.exe" to "C:\Games\x.exe".
fn dos_path(nt: &str) -> String {
    let drives = unsafe { GetLogicalDrives() };
    for i in (0..26u8).filter(|i| drives & (1 << i) != 0) {
        let name = format!("{}:", (b'A' + i) as char);
        let mut buf = [0u16; 512];
        if unsafe { QueryDosDeviceW(PCWSTR(wide(&name).as_ptr()), Some(&mut buf)) } > 0 {
            let dev = narrow(&buf);
            if let Some(rest) = nt.strip_prefix(&dev).filter(|r| r.starts_with('\\')) {
                return name + rest;
            }
        }
    }
    nt.to_string()
}

pub fn path_of(pid: u32) -> Option<String> {
    nt_path(pid).map(|p| dos_path(&p))
}
/// What a program is called and looks like, read from its file.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Program { pub exe: String, pub name: String, pub path: String }
pub fn program(path: &str) -> Program {
    let file = path.rsplit('\\').next().unwrap_or(path);
    let plain = file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(file);
    Program { exe: file.to_lowercase(), name: description(path).unwrap_or_else(|| plain.to_string()), path: path.into() }
}

/// The friendly name a program file carries.
fn description(path: &str) -> Option<String> {
    let p = wide(path);
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if n == 0 {
            return None;
        }
        let mut data = vec![0u8; n as usize];
        GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, data.as_mut_ptr() as _).ok()?;
        let (mut ptr, mut len) = (std::ptr::null_mut::<c_void>(), 0u32);
        if !VerQueryValueW(data.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len).as_bool() || len < 4 {
            return None;
        }
        let t = *(ptr as *const [u16; 2]);
        let key = wide(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]));
        if !VerQueryValueW(data.as_ptr() as _, PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() || len < 2 {
            return None;
        }
        let s = narrow(std::slice::from_raw_parts(ptr as *const u16, len as usize)).trim().to_string();
        (!s.is_empty() && s.len() < 50).then_some(s)
    }
}

/// The program's icon as a PNG data URL, read from its file on disk.
pub fn icon(path: &str, size: i32) -> Option<String> {
    let mut name = [0u16; 260];
    let p = wide(path);
    if p.len() > 260 {
        return None;
    }
    name[..p.len()].copy_from_slice(&p);
    unsafe {
        let mut icons = [HICON::default()];
        if PrivateExtractIconsW(&name, 0, size, size, Some(&mut icons), None, 0) == 0 || icons[0].is_invalid() {
            return None;
        }
        let mut info = ICONINFO::default();
        let got = GetIconInfo(icons[0], &mut info);
        let _ = DestroyIcon(icons[0]);
        got.ok()?;
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut px = vec![0u8; (size * size * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, info.hbmColor, 0, size as u32, Some(px.as_mut_ptr() as _), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        if lines == 0 {
            return None;
        }
        let opaque = px.chunks(4).all(|p| p[3] == 0);
        for p in px.chunks_mut(4) {
            p.swap(0, 2);
            if opaque {
                p[3] = 255;
            }
        }
        let mut out = vec![];
        let mut enc = png::Encoder::new(&mut out, size as u32, size as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&px).ok()?;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
    }
}

pub fn accents() -> Vec<String> {
    use winreg::{enums::*, RegKey};
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let hex = |c: &[u8]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let palette = user.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent").and_then(|k| k.get_raw_value("AccentPalette")).map(|v| v.bytes.to_vec()).unwrap_or_default();
    if palette.len() >= 28 {
        return palette.chunks_exact(4).take(7).map(hex).collect();
    }
    // Without the shades, the color itself. Stored as blue, green, red.
    let one = user.open_subkey(r"Software\Microsoft\Windows\DWM").and_then(|k| k.get_value::<u32, _>("AccentColor")).unwrap_or(0xffd47800);
    vec![hex(&one.to_le_bytes())]
}
/// The separate Zones app doesn't start with Windows any more.
pub fn forget_old_app() {
    if let Ok(k) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", winreg::enums::KEY_SET_VALUE) { let _ = k.delete_value("Zones"); }
}
