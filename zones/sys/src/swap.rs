//! Choosing another zone for the window in front, for apps without a title bar to drag. A see-through window over all
//! screens takes the mouse and the keyboard meanwhile, so nothing of it reaches the app.
use crate::win::{self, back, h, wide, Id};
use std::{cell::RefCell, sync::atomic::{AtomicIsize, Ordering::SeqCst}};
use windows::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};
use zones_core::{geometry::{self, Tie}, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did { Click, Leave, Wheel(i32), Digit(u8), Enter }
#[derive(Default)]
struct State { catcher: Id, note: Id, text: String, px: i32, did: Vec<Did>, pressed: bool }
thread_local!(static S: RefCell<State> = RefCell::new(State::default()));
static OPEN: AtomicIsize = AtomicIsize::new(0);
/// The window that takes the mouse while a zone is being chosen, or 0.
pub fn open() -> Id { OPEN.load(SeqCst) }

pub fn create() {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default().into();
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(catch), hInstance: inst, lpszClassName: w!("ZonesPick"), hCursor: arrow, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(note_proc), hInstance: inst, lpszClassName: w!("ZonesNote"), hCursor: arrow, ..Default::default() });
        let c = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("ZonesPick"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None).map_or(0, |x| x.0 as isize);
        let n = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("ZonesNote"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None).map_or(0, |x| x.0 as isize);
        let _ = SetLayeredWindowAttributes(h(c), COLORREF(0), 70, LWA_ALPHA);
        let _ = SetLayeredWindowAttributes(h(n), COLORREF(0), 244, LWA_ALPHA);
        S.with(|s| { let mut s = s.borrow_mut(); s.catcher = c; s.note = n; });
    }
}
/// Covers all screens and takes the keyboard. `mask`: the Windows key is down, and letting go of it mustn't open Start.
pub fn begin(mask: bool) {
    let c = S.with(|s| { let mut s = s.borrow_mut(); s.did.clear(); s.pressed = false; s.catcher });
    unsafe {
        let m = |i| GetSystemMetrics(i);
        let _ = SetWindowPos(h(c), Some(HWND_TOPMOST), m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN), SWP_NOACTIVATE | SWP_SHOWWINDOW);
        OPEN.store(c, SeqCst);
        // Windows only lets the program that was used last come to the front. This key means nothing to anyone.
        let key = |f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: f, ..Default::default() } } };
        let still = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT::default() } };
        if mask { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32); } else { SendInput(&[still], size_of::<INPUT>() as i32); }
        let _ = SetForegroundWindow(h(c));
        let _ = ClipCursor(None);
    }
}
/// Tries again to have the keyboard, and keeps the mouse from being held by the app.
pub fn insist() { let c = open(); unsafe { if win::front() != c { let _ = SetForegroundWindow(h(c)); } let _ = ClipCursor(None); } }
/// Gives the front back to that window.
pub fn end(to: Id) {
    let c = OPEN.swap(0, SeqCst);
    if c == 0 { return; }
    unsafe { if win::front() == c && win::exists(to) { let _ = SetForegroundWindow(h(to)); } let _ = ShowWindow(h(c), SW_HIDE); }
    hush();
}
pub fn did() -> Vec<Did> { S.with(|s| std::mem::take(&mut s.borrow_mut().did)) }
fn note_down(d: Did) { S.with(|s| s.borrow_mut().did.push(d)); }

unsafe extern "system" fn catch(w: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // Only a click that began here, not the end of the one that opened this.
        WM_LBUTTONDOWN => S.with(|s| s.borrow_mut().pressed = true),
        WM_LBUTTONUP => if S.with(|s| std::mem::take(&mut s.borrow_mut().pressed)) { note_down(Did::Click) },
        WM_RBUTTONUP => note_down(Did::Leave),
        WM_MOUSEWHEEL => note_down(Did::Wheel(if (a.0 >> 16) as i16 > 0 { -1 } else { 1 })),
        WM_KEYDOWN => match VIRTUAL_KEY(a.0 as u16) {
            VK_ESCAPE => note_down(Did::Leave),
            VK_RETURN | VK_SPACE => note_down(Did::Enter),
            VK_TAB => note_down(Did::Wheel(1)),
            k if (0x30..=0x39).contains(&k.0) => note_down(Did::Digit((k.0 - 0x30) as u8)),
            k if (0x60..=0x69).contains(&k.0) => note_down(Did::Digit((k.0 - 0x60) as u8)),
            _ => {}
        },
        // Another window was called up meanwhile.
        WM_ACTIVATE if a.0 & 0xffff == 0 && open() != 0 => note_down(Did::Leave),
        WM_CLOSE => note_down(Did::Leave),
        _ => return DefWindowProcW(w, m, a, l),
    }
    LRESULT(0)
}

// ---------------------------------------------------------------- a line of text at the bottom of a screen

/// `ms`: goes away by itself after that.
pub fn say(text: &str, screen: Rect, scale: f64, ms: Option<u32>) {
    let n = S.with(|s| { let mut s = s.borrow_mut(); s.text = text.into(); s.px = (16. * scale) as i32; s.note });
    unsafe {
        let dc = GetDC(None);
        let old = SelectObject(dc, font((16. * scale) as i32).into());
        let mut t = wide(text); t.pop();
        let mut r = RECT::default();
        DrawTextW(dc, &mut t, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        let _ = DeleteObject(SelectObject(dc, old));
        ReleaseDC(None, dc);
        let (w, hh) = ((r.right + (44. * scale) as i32).min(screen.w - 20), (44. * scale) as i32);
        let _ = SetWindowPos(h(n), Some(HWND_TOPMOST), screen.x + (screen.w - w) / 2, screen.bottom() - hh - (60. * scale) as i32, w, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let round = (12. * scale) as i32;
        SetWindowRgn(h(n), Some(CreateRoundRectRgn(0, 0, w + 1, hh + 1, round, round)), true);
        let _ = InvalidateRect(Some(h(n)), None, true);
        let _ = KillTimer(Some(h(n)), 1);
        if let Some(ms) = ms { SetTimer(Some(h(n)), 1, ms, None); }
    }
}
pub fn hush() { let n = S.with(|s| s.borrow().note); unsafe { let _ = KillTimer(Some(h(n)), 1); let _ = ShowWindow(h(n), SW_HIDE); } }
/// Back on top of zones that were shown after it.
pub fn raise_note() { let n = S.with(|s| s.borrow().note); unsafe { if IsWindowVisible(h(n)).as_bool() { let _ = SetWindowPos(h(n), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } } }
unsafe fn font(px: i32) -> HFONT { CreateFontW(-px, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI")) }
unsafe extern "system" fn note_proc(w: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_TIMER => { let _ = KillTimer(Some(w), 1); let _ = ShowWindow(w, SW_HIDE); }
        WM_PAINT => {
            let (text, px) = S.with(|s| { let s = s.borrow(); (s.text.clone(), s.px) });
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(w, &mut p);
            let mut r = RECT::default();
            let _ = GetClientRect(w, &mut r);
            let dark = CreateSolidBrush(COLORREF(0x221b0f));
            FillRect(dc, &r, dark);
            let _ = DeleteObject(dark.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xffffff));
            let old = SelectObject(dc, font(px).into());
            let mut t = wide(&text); t.pop();
            let mut r = back(Rect::new(px, 0, r.right - 2 * px, r.bottom));
            DrawTextW(dc, &mut t, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            let _ = DeleteObject(SelectObject(dc, old));
            let _ = EndPaint(w, &p);
        }
        _ => return DefWindowProcW(w, m, a, l),
    }
    LRESULT(0)
}

/// The zones under the mouse, the one it would usually be first and then the rest, small ones before large ones.
pub fn stack(zones: &[Rect], p: (i32, i32), tie: Tie) -> Vec<usize> {
    let mut l: Vec<usize> = (0..zones.len()).filter(|i| zones[*i].has(p)).collect();
    l.sort_by_key(|i| zones[*i].area());
    if let Some(first) = geometry::at(zones, p, tie) { l.retain(|i| *i != first); l.insert(0, first); }
    l
}
