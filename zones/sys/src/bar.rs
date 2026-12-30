//! The slim title bar that slides over a borderless window when the mouse is near its top edge.
use crate::{engine::Engine, win::{self, back, Id}};
use std::{cell::RefCell, sync::{atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst}, Mutex}, time::{Duration, Instant}};
use windows::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{Input::KeyboardAndMouse::{ReleaseCapture, SetCapture}, WindowsAndMessaging::*}}};
use zones_core::{model::{bgr, Look, Paint}, Rect};

/// A zone, and the size a window gets back later.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot { pub layout: String, pub zone: usize, pub screen: String, pub normal: Option<Rect>, /** The user chose this zone for it, so it goes there whatever its profile allows by itself. */ pub asked: bool }
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// A window with a profile of its own goes to this zone.
    Place(Id, Spot),
    Release(Id), Minimize(Id), Close(Id), DragOut(Id, f64, i32) }
/// A window that's borderless by a profile, and gets the slim title bar too.
#[derive(Clone, Debug, PartialEq)]
pub struct Top { pub id: Id, pub look: Look, pub range: i32 }
static TOPS: Mutex<Vec<Top>> = Mutex::new(vec![]);
pub(crate) fn tops() -> Vec<Top> { TOPS.lock().unwrap().clone() }
/// Did that change anything?
pub(crate) fn set_tops(t: Vec<Top>) -> bool { let mut now = TOPS.lock().unwrap(); let new = *now != t; *now = t; new }

/// A window the bar can slide over right now.
struct Over { w: Id, view: Rect, look: Look, range: i32, round: bool }
fn all(e: &Engine) -> Vec<Over> {
    let mut l: Vec<Over> = e.held.iter().filter(|(_, m)| m.bare.is_some() && e.config.look(&m.exe).bar).map(|(w, m)| Over { w: *w, view: m.view, look: e.config.look(&m.exe).clone(), range: e.config.range(&m.exe), round: !e.config.settings.square_bare }).collect();
    l.extend(tops().into_iter().filter_map(|t| Some(Over { w: t.id, view: win::inside(t.id)?, look: t.look, range: t.range, round: false })));
    l.retain(|o| !win::iconic(o.w));
    l
}
#[derive(Default)]
struct State { h: isize, of: Id, title: String, rect: Rect, k: f64, back: u32, ink: u32, over: Option<Instant>, away: Option<Instant>, hot: i32, press: Option<(i32, i32)>, asks: Vec<Ask>, font: Option<LOGFONTW>, round: bool, said: Id }
thread_local!(static S: RefCell<State> = RefCell::new(State::default()));
const DARK: u32 = 0x2f2510;
/// Is dark text easier to read on it?
pub(crate) fn bright(c: u32) -> bool { (c & 255) * 299 + (c >> 8 & 255) * 587 + (c >> 16 & 255) * 114 > 140_000 }
/// A little of one color over another.
fn mix(a: u32, b: u32, part: u32) -> u32 { [0, 8, 16].iter().map(|s| ((a >> s & 255) * (100 - part) + (b >> s & 255) * part) / 100 << s).sum() }
const LINGER: Duration = Duration::from_millis(250);

pub fn create() -> bool {
    unsafe {
        let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), lpszClassName: w!("ZonesBar"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&c);
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("ZonesBar"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None) else { return false };
        S.with(|s| s.borrow_mut().h = h.0 as isize);
        true
    }
}
pub fn busy() -> bool { S.with(|s| s.borrow().of != 0) }
/// What was clicked since the last time. Handled by the main loop, never from inside the bar.
pub fn asks() -> Vec<Ask> { S.with(|s| std::mem::take(&mut s.borrow_mut().asks)) }
pub fn hide() {
    let h = S.with(|s| { let mut s = s.borrow_mut(); s.of = 0; s.over = None; s.away = None; s.press = None; s.hot = 0; s.h });
    unsafe { let _ = ShowWindow(HWND(h as _), SW_HIDE); }
}
static CARRIED: AtomicIsize = AtomicIsize::new(0);
static GIVEN_UP: AtomicIsize = AtomicIsize::new(0);
static ESCAPED: AtomicIsize = AtomicIsize::new(0);
static HELD: AtomicIsize = AtomicIsize::new(0);
static LET_GO: AtomicBool = AtomicBool::new(false);
/// The window follows the mouse, once for every picture the screen shows, until Windows drags it itself, the button
/// is up or Escape is pressed. Some apps take a moment to begin, and some never do.
pub fn follow(w: Id, grip: (i32, i32)) {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    LET_GO.store(false, SeqCst);
    CARRIED.store(w, SeqCst);
    std::thread::spawn(move || {
        let mut last = (i32::MIN, 0);
        loop {
            if win::down(VK_ESCAPE) { GIVEN_UP.store(w, SeqCst); ESCAPED.store(w, SeqCst); break; }
            if LET_GO.load(SeqCst) || win::moving() == Some(w) { break; }
            let c = win::cursor();
            if c != last { last = c; unsafe { let _ = SetWindowPos(win::h(w), None, c.0 - grip.0, c.1 - grip.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS); } }
            if !win::pressed() || !win::exists(w) { break; }
            if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() { std::thread::sleep(Duration::from_millis(6)); }
        }
        CARRIED.store(0, SeqCst);
    });
}
pub fn carrying() -> bool { CARRIED.load(SeqCst) != 0 }
/// Where the mouse holds a window that's pulled out by the bar, from where it held the bar.
pub fn grip(w: Id, width: i32, part: f64, y: i32) -> (i32, i32) { let k = win::scale(w); ((part * width as f64) as i32, y.clamp((12. * k) as i32, (22. * k) as i32)) }
/// Is the mouse still holding this window by its title bar?
pub fn holding(w: Id) -> bool { HELD.load(SeqCst) == w }
pub(crate) fn hold(w: Id) { HELD.store(w, SeqCst); }
pub(crate) fn begin() { ESCAPED.store(0, SeqCst); LET_GO.store(false, SeqCst); win::tapped(windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE); }
/// Was Escape pressed since this window's drag began?
pub fn escaped(w: Id) -> bool { ESCAPED.load(SeqCst) == w }
pub(crate) fn escape(w: Id) { ESCAPED.store(w, SeqCst); }
/// Stops following the mouse, though the button is still down.
pub fn let_go() { LET_GO.store(true, SeqCst); }
/// The window Escape was pressed for, once.
pub fn given_up() -> Option<Id> { Some(GIVEN_UP.swap(0, SeqCst)).filter(|w| *w != 0) }

/// Called many times a second while there are borderless windows it could slide over.
pub fn tick(e: &Engine) {
    let c = win::cursor();
    if carrying() { return; }
    let all = all(e);
    let (of, rect, pressed, me) = S.with(|s| { let s = s.borrow(); (s.of, s.rect, s.press.is_some(), s.h) });
    if of != 0 {
        // Its window came to the front, or went behind another: it goes along.
        win::lay_on(me, of);
        if pressed { return; }
        let o = all.iter().find(|o| o.w == of);
        let near = Rect::new(rect.x, rect.y, rect.w, rect.h.max(o.map_or(0, |o| o.range)) + 6).has(c);
        let done = S.with(|s| { let mut s = s.borrow_mut(); if near { s.away = None; false } else { s.away.get_or_insert_with(Instant::now).elapsed() > LINGER } });
        if o.is_none() || done { hide(); }
        return;
    }
    let strip = |o: &Over| Rect::new(o.view.x, o.view.y, o.view.w, (36. * win::scale(o.w)) as i32);
    let hit = all.into_iter().find(|o| Rect::new(o.view.x, o.view.y, o.view.w, o.range).has(c) && {
        let by = win::blocked(o.w, c);
        // Once for each: helps to find out why it doesn't come.
        if let Some(b) = by { if S.with(|s| std::mem::replace(&mut s.borrow_mut().said, b)) != b { crate::log!("no title bar for {}: {} [{}] is in front", win::exe(win::owner(o.w)), win::exe(win::owner(b)), win::class(b)); } }
        by.is_none()
    });
    let Some(o) = hit else { S.with(|s| s.borrow_mut().over = None); return };
    if S.with(|s| s.borrow_mut().over.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(e.config.settings.delay as u64)) { return; }
    let (w, r, k, look) = (o.w, strip(&o), win::scale(o.w), &o.look);
    let back = match look.paint { Paint::App => win::mostly(r.x, r.y + 2, r.w).unwrap_or(DARK), Paint::Accent => e.color(), Paint::Dark => DARK, Paint::Light => 0xf7f3ee, Paint::Custom => bgr(&look.color).unwrap_or(DARK) };
    let font = win::title_font((96. * k).round() as u32);
    let round = o.round && S.with(|s| win::corners(s.borrow().h, win::Corners::Square));
    let h = S.with(|s| { let mut s = s.borrow_mut(); s.font = Some(font); s.round = round; (s.back, s.ink) = (back, if bright(back) { 0x221b0f } else { 0xf5f1e9 }); (s.of, s.title, s.rect, s.k, s.hot) = (w, win::title(w), r, k, 0); s.h });
    if cfg!(debug_assertions) { crate::log!("bar over {:?} color {back:x}", r); }
    unsafe {
        // Over round corners it has the same ones, but only at the top.
        let d = (16. * k) as i32;
        let shape = round.then(|| CreateRoundRectRgn(0, 0, r.w + 1, r.h + d, d, d));
        SetWindowRgn(HWND(h as _), shape, false);
        let _ = SetWindowPos(HWND(h as _), None, r.x, r.y, r.w, r.h, SWP_NOACTIVATE | SWP_NOZORDER);
        win::lay_on(h, w);
        let _ = ShowWindow(HWND(h as _), SW_SHOWNOACTIVATE);
        win::lay_on(h, w);
        let _ = InvalidateRect(Some(HWND(h as _)), None, false);
    }
}
/// 1 close, 2 restore, 3 minimize, 0 the bar itself.
fn button(s: &State, x: i32) -> i32 { let n = (s.rect.w - x) / (46. * s.k) as i32 + 1; if (1..=3).contains(&n) { n } else { 0 } }

unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    if cfg!(debug_assertions) && matches!(m, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_SHOWWINDOW | WM_CAPTURECHANGED) { crate::log!("bar {m:x} {:x} {:x}", a.0, l.0); }
    let (x, y) = (l.0 as u16 as i16 as i32, (l.0 >> 16) as u16 as i16 as i32);
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let of = S.with(|s| { let mut s = s.borrow_mut(); s.press = Some((x, y)); s.of });
            SetCapture(h);
            // As with any title bar, its window comes to the front.
            if win::front() != of { let _ = SetForegroundWindow(win::h(of)); win::lay_on(h.0 as isize, of); }
        }
        WM_LBUTTONDBLCLK => S.with(|s| { let mut s = s.borrow_mut(); if button(&s, x) == 0 { let w = s.of; s.asks.push(Ask::Release(w)); } else { s.press = Some((x, y)); } }),
        WM_MOUSEMOVE => {
            let (redraw, out) = S.with(|s| {
                let mut s = s.borrow_mut();
                let hot = if y >= 0 && y < s.rect.h { button(&s, x) } else { 0 };
                let redraw = std::mem::replace(&mut s.hot, hot) != hot;
                let out = s.press.is_some_and(|p| button(&s, p.0) == 0 && (p.0 - x).abs().max((p.1 - y).abs()) > (6. * s.k) as i32);
                if out { let p = s.press.take().unwrap(); let ask = Ask::DragOut(s.of, p.0 as f64 / s.rect.w.max(1) as f64, p.1); s.asks.push(ask); }
                (redraw, out)
            });
            if out { let _ = ReleaseCapture(); }
            if redraw { let _ = InvalidateRect(Some(h), None, false); }
        }
        WM_LBUTTONUP => {
            S.with(|s| {
                let mut s = s.borrow_mut();
                let (w, b) = (s.of, button(&s, x));
                if s.press.take().is_some_and(|p| button(&s, p.0) == b) && y >= 0 && y < s.rect.h {
                    match b { 1 => s.asks.push(Ask::Close(w)), 2 => s.asks.push(Ask::Release(w)), 3 => s.asks.push(Ask::Minimize(w)), _ => {} }
                }
            });
            let _ = ReleaseCapture();
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            S.with(|s| draw(dc, &s.borrow()));
            let _ = EndPaint(h, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, a, l)
}
unsafe fn draw(dc: HDC, s: &State) {
    let fill = |r: Rect, c: u32| { let b = CreateSolidBrush(COLORREF(c)); FillRect(dc, &back(r), b); let _ = DeleteObject(b.into()); };
    let (w, h, k) = (s.rect.w, s.rect.h, s.k);
    let bw = (46. * k) as i32;
    fill(Rect::new(0, 0, w - bw * 3, h), s.back);
    for b in 1..=3 { fill(Rect::new(w - bw * b, 0, bw, h), if s.hot != b { s.back } else if b == 1 { 0x3b2fc4 } else { mix(s.back, s.ink, 14) }); }
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(s.ink));
    // The same writing as in the title bar Windows gives this window.
    if let Some(f) = &s.font {
        let f = CreateFontIndirectW(f);
        let old = SelectObject(dc, f.into());
        let (mut t, mut r) = (win::wide(&s.title), back(Rect::new((14. * k) as i32, 0, w - bw * 3 - (28. * k) as i32, h)));
        t.pop();
        DrawTextW(dc, &mut t, &mut r, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, old);
        let _ = DeleteObject(f.into());
    }
    let pen = CreatePen(PS_SOLID, k.round().max(1.) as i32, COLORREF(s.ink));
    let old = SelectObject(dc, pen.into());
    let hollow = SelectObject(dc, GetStockObject(NULL_BRUSH));
    let d = (5. * k) as i32;
    let mid = |b: i32| (w - bw * b + bw / 2, h / 2);
    let line = |a: (i32, i32), b: (i32, i32)| { let _ = MoveToEx(dc, a.0, a.1, None); let _ = LineTo(dc, b.0, b.1); };
    let (x, y) = mid(1);
    line((x - d, y - d), (x + d + 1, y + d + 1));
    line((x + d, y - d), (x - d - 1, y + d + 1));
    let (x, y) = mid(2);
    let _ = Rectangle(dc, x - d, y - d, x + d + 1, y + d + 1);
    let (x, y) = mid(3);
    line((x - d, y), (x + d + 1, y));
    SelectObject(dc, hollow);
    SelectObject(dc, old);
    let _ = DeleteObject(pen.into());
}
