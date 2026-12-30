//! Shows zones on screen: for a moment after switching layouts, and while a window is dragged with
//! Shift. Every zone is its own small see-through window, so only the ones that change are drawn.
use crate::{bar::bright, win::{back, h, wide, Id}};
use std::cell::RefCell;
use windows::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*}};
use zones_core::Rect;
const HIDE: usize = 1;
struct Pane { id: Id, rect: Rect, n: usize, hot: bool, small: bool }
#[derive(Default)]
struct State { panes: Vec<Pane>, sizes: bool, color: u32, above: Option<Id> }
/// What's written on a zone, and whether it's too small to be chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tag { pub n: usize, pub small: bool }
/// Zones numbered per screen, the way they are everywhere else.
pub fn tags(per: impl IntoIterator<Item = usize>) -> Vec<Tag> { per.into_iter().flat_map(|n| (1..=n).map(|n| Tag { n, small: false })).collect() }
thread_local!(static S: RefCell<State> = RefCell::new(State::default()));

pub fn register() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), lpszClassName: w!("ZonesOverlay"), ..Default::default() };
        RegisterClassW(&c);
    }
}
pub fn clear() {
    let old = S.with(|s| std::mem::take(&mut s.borrow_mut().panes));
    for p in old { unsafe { let _ = DestroyWindow(h(p.id)); } }
}
/// Whether zones have their size written on them.
pub fn sizes(on: bool) { S.with(|s| s.borrow_mut().sizes = on); }
pub fn showing() -> bool { S.with(|s| !s.borrow().panes.is_empty()) }

/// Shows these zones, or only what's different from what's shown already. `under` puts them right
/// below a window that's being dragged.
pub fn show(zones: &[Rect], hot: Option<usize>, color: u32, under: Option<Id>, ms: Option<u32>) { show_as(zones, &tags([zones.len()]), hot, color, under, ms) }
pub fn show_as(zones: &[Rect], tags: &[Tag], hot: Option<usize>, color: u32, under: Option<Id>, ms: Option<u32>) {
    let same = S.with(|s| { let s = s.borrow(); s.color == color && s.above == under && s.panes.len() == zones.len() && s.panes.iter().zip(zones).zip(tags).all(|((p, z), t)| p.rect == *z && p.n == t.n && p.small == t.small) });
    if !same {
        clear();
        S.with(|s| { let mut s = s.borrow_mut(); s.color = color; s.above = under; });
        for (n, z) in zones.iter().enumerate() {
            unsafe {
                let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | if under.is_none() { WS_EX_TOPMOST } else { Default::default() };
                let Ok(w) = CreateWindowExW(ex, w!("ZonesOverlay"), w!(""), WS_POPUP, z.x, z.y, z.w, z.h, None, None, None, None) else { continue };
                let p = Pane { id: w.0 as isize, rect: *z, n: tags[n].n, hot: hot == Some(n), small: tags[n].small };
                paint(&p, color, S.with(|s| s.borrow().sizes));
                let _ = SetWindowPos(w, Some(under.map_or(HWND_TOPMOST, h)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                if let Some(ms) = ms { SetTimer(Some(w), HIDE, ms, None); }
                S.with(|s| s.borrow_mut().panes.push(p));
            }
        }
        return;
    }
    S.with(|s| { let mut s = s.borrow_mut(); let sizes = s.sizes; for (n, p) in s.panes.iter_mut().enumerate() {
        if p.hot != (hot == Some(n)) { p.hot = !p.hot; unsafe { paint(p, color, sizes); if p.hot && under.is_none() { let _ = SetWindowPos(h(p.id), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } } }
        if let Some(ms) = ms { unsafe { SetTimer(Some(h(p.id)), HIDE, ms, None); } }
    } });
}
unsafe extern "system" fn proc(w: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_TIMER { let _ = KillTimer(Some(w), HIDE); clear(); return LRESULT(0); }
    DefWindowProcW(w, m, a, l)
}

/// How much of the pixel at (x, y) is inside a rounded box, 0 to 1.
fn cover(x: f32, y: f32, w: f32, h: f32, inset: f32, r: f32) -> f32 {
    let (hx, hy) = (w / 2. - inset, h / 2. - inset);
    let (qx, qy) = ((x - w / 2.).abs() - hx + r, (y - h / 2.).abs() - hy + r);
    let d = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - r;
    (0.5 - d).clamp(0., 1.)
}
/// Color and see-through-ness as Windows wants them for such a window: already multiplied.
fn mixed(bgr: u32, a: f32) -> u32 {
    let c = |s: u32| ((bgr >> s & 255) as f32 * a).round() as u32;
    ((a * 255.).round() as u32) << 24 | c(0) << 16 | c(8) << 8 | c(16)
}
unsafe fn paint(p: &Pane, color: u32, sizes: bool) {
    let (w, hh) = (p.rect.w, p.rect.h);
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(Some(screen));
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    if let Ok(b) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
        let old = SelectObject(dc, b.into());
        let k = (w.min(hh) as f32 / 700.).clamp(0.6, 1.6);
        let ink = if p.hot && bright(color) { 0x221b0f } else { 0xffffff };
        // The writing first, white on black, to use as how strong the ink is.
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xffffff));
        let (big, small, pad) = ((84. * k) as i32, (22. * k) as i32, (26. * k) as i32);
        text(dc, &p.n.to_string(), big, 600, Rect::new(pad, pad - big / 6, w - pad, big * 5 / 4));
        if p.small { text(dc, "Too small", small, 500, Rect::new(pad, pad + big, w - pad, small * 2)); }
        else if sizes { text(dc, &format!("{} × {}", w, hh), small, 500, Rect::new(pad, pad + big, w - pad, small * 2)); }
        let _ = GdiFlush();
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * hh) as usize);
        let (fill, edge) = if p.hot { (mixed(color, 0.62), color) } else { (mixed(0x221b0f, if p.small { 0.3 } else { 0.58 }), 0xe9e0d5) };
        let line = mixed(edge, if p.hot { 1. } else if p.small { 0.3 } else { 0.75 });
        let (r, thick) = (10.0f32, if p.hot { 3.0f32 } else { 1.5 });
        let blend = |a: u32, b: u32, t: f32| [0, 8, 16, 24].iter().fold(0u32, |o, s| o | (((a >> s & 255) as f32 * (1. - t) + (b >> s & 255) as f32 * t).round() as u32) << s);
        let rim = r as i32 + 4;
        let writing = pad + big + small * 2;
        for y in 0..hh {
            let row = &mut px[(y * w) as usize..((y + 1) * w) as usize];
            let edge_row = y < rim || y >= hh - rim;
            // Nearly all of a zone is one color. Only its edges and the writing need a closer look.
            if !edge_row && y > writing { row[rim as usize..(w - rim).max(rim) as usize].fill(fill); }
            for x in 0..w {
                let at_edge = edge_row || x < rim || x >= w - rim;
                if !at_edge && y > writing { continue; }
                let t = (row[x as usize] >> 8 & 255) as f32 / 255.;
                let mut c = fill;
                if at_edge {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let outer = cover(fx, fy, w as f32, hh as f32, 1., r);
                    let inner = cover(fx, fy, w as f32, hh as f32, 1. + thick, r - thick);
                    c = blend(blend(0, line, outer), fill, inner);
                }
                if t > 0. { c = blend(c, mixed(ink, 1.), if p.small { t * 0.6 } else { t }); }
                row[x as usize] = c;
            }
        }
        #[cfg(debug_assertions)] // for looking at it: Wine doesn't show see-through windows
        if let Some(d) = std::env::var_os("ZONES_LOOK") { let _ = std::fs::write(std::path::Path::new(&d).join(format!("zone{}-{w}x{hh}.raw", p.n)), std::slice::from_raw_parts(bits as *const u8, (w * hh * 4) as usize)); }
        let (at, size, from) = (POINT { x: p.rect.x, y: p.rect.y }, SIZE { cx: w, cy: hh }, POINT::default());
        let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(h(p.id), Some(screen), Some(&at), Some(&size), Some(dc), Some(&from), COLORREF(0), Some(&how), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteObject(b.into());
    }
    let _ = DeleteDC(dc);
    ReleaseDC(None, screen);
}
pub(crate) unsafe fn text(dc: HDC, s: &str, px: i32, weight: i32, r: Rect) {
    let f = CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
    let old = SelectObject(dc, f.into());
    let mut t = wide(s);
    t.pop();
    let mut r = back(r);
    DrawTextW(dc, &mut t, &mut r, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old);
    let _ = DeleteObject(f.into());
}
