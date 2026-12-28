//! Clone mode: the game's own window keeps its size and only moves behind the copy. Windows' compositor draws a live copy of
//! it over the chosen area. No screen capture and nothing inside the game.
//!
//! While the game is in use the real pointer is over its real window, hidden, and a copy of it is
//! drawn at the matching spot on the clone. So clicks land where they seem to. `pointer.rs` says
//! when it's let out.
use crate::window::{clip, h, inside, minimized, pinned, pointer, raise_pinned, screens, see_through, to_front, Id};
use edgeless_core::{geometry::{cropped, onto}, model::{Offsets, Rect}, pointer::{step, At, Scene}};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::GetAsyncKeyState, WindowsAndMessaging::*},
    },
};

/// Where the copy goes, what's cut off, and whether the pointer is left out or kept in.
#[derive(Clone, Copy, PartialEq)]
pub struct Look { pub to: Rect, pub crop: Offsets, pub hide: bool, pub keep: bool }

pub struct Clone {
    stop: Arc<AtomicBool>,
    look: Arc<Mutex<Look>>,
    done: Option<std::thread::JoinHandle<()>>,
}
impl Clone {
    pub fn start(source: Id, look: Look) -> Clone {
        let (stop, place) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(look)));
        let (s, p) = (stop.clone(), place.clone());
        let done = std::thread::spawn(move || unsafe { let _ = run(source, &s, &p); clip(None); pointer(true); if let Some((w, _)) = pinned() { see_through(w, false); } });
        Clone { stop, look: place, done: Some(done) }
    }
    pub fn set(&self, look: Look) { *self.look.lock().unwrap() = look; }
    pub fn alive(&self) -> bool { self.done.as_ref().is_some_and(|d| !d.is_finished()) }
}
impl Drop for Clone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(d) = self.done.take() { let _ = d.join(); }
    }
}

unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Only reached while the game isn't in use; then a click on the copy goes to the game.
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => to_front(GetWindowLongPtrW(w, GWLP_USERDATA)),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return DefWindowProcW(w, msg, wp, lp),
    }
    LRESULT(0)
}

unsafe fn run(source: Id, stop: &AtomicBool, place: &Mutex<Look>) -> windows::core::Result<()> {
    let inst = GetModuleHandleW(None)?;
    let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("EdgelessClone"), hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() };
    RegisterClassW(&class);
    let ex = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    let Look { mut to, mut crop, .. } = *place.lock().unwrap();
    let view = CreateWindowExW(ex, class.lpszClassName, w!("Edgeless clone"), WS_POPUP, to.x, to.y, to.w, to.h, None, None, Some(inst.into()), None)?;
    let dot = CreateWindowExW(ex | WS_EX_TRANSPARENT | WS_EX_TOPMOST, class.lpszClassName, w!("Edgeless pointer"), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst.into()), None)?;
    SetWindowLongPtrW(view, GWLP_USERDATA, source);
    SetLayeredWindowAttributes(view, COLORREF(0), 255, LWA_ALPHA)?;
    struct Gone(HWND, HWND);
    impl Drop for Gone { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.1); let _ = DestroyWindow(self.0); } } }
    let _gone = Gone(view, dot);

    // Wine has no live pictures. Test builds go on without one, to check everything around it.
    let thumb = match DwmRegisterThumbnail(view, h(source)) { Err(_) if cfg!(debug_assertions) => 0, t => t? };
    // The part of the game's picture to show, counted from the corner inside its frame.
    let part = |crop: &Offsets| inside(source).filter(|f| f.w > 0 && f.h > 0).map(|f| cropped(Rect::new(0, 0, f.w, f.h), crop));
    let draw = |to: Rect, from: Option<Rect>| {
        let f = from.unwrap_or_default();
        DwmUpdateThumbnailProperties(thumb, &DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY | if from.is_some() { DWM_TNP_RECTSOURCE } else { 0 },
            rcDestination: RECT { left: 0, top: 0, right: to.w, bottom: to.h }, rcSource: RECT { left: f.x, top: f.y, right: f.right(), bottom: f.bottom() },
            opacity: 255, fVisible: true.into(), fSourceClientAreaOnly: true.into(),
        })
    };
    let mut from = part(&crop);
    let drawn = draw(to, from);
    if !cfg!(debug_assertions) { drawn?; }
    let _ = ShowWindow(view, SW_SHOWNOACTIVATE);

    let (mut used, mut shape, mut ghost) = (None, 0isize, Ghost::default());
    let (mut at, mut drawn_at) = (At::Out, None);
    // The limit set last. Another one inside the picture is the game's own, for looking around with the mouse.
    let mut ours: Option<Rect> = None;
    let (mut all, mut looked) = (vec![], None::<std::time::Instant>);
    while !stop.load(Ordering::SeqCst) && IsWindow(Some(h(source))).as_bool() {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        let look = *place.lock().unwrap();
        let hide = look.hide;
        crop = look.crop;
        // The game may change its own size at any moment, for instance after its intro.
        let new = part(&crop);
        if look.to != to || (new != from && new.is_some()) {
            if look.to != to { to = look.to; let _ = SetWindowPos(view, None, to.x, to.y, to.w, to.h, SWP_NOACTIVATE | SWP_NOZORDER); }
            from = new;
            let _ = draw(to, from);
        }

        let now = GetForegroundWindow() == h(source) && !minimized(source);
        if used != Some(now) {
            used = Some(now);
            // In use: on top, and clicks fall through to the real window underneath.
            SetWindowLongW(view, GWL_EXSTYLE, (ex.0 | if now { WS_EX_TRANSPARENT.0 } else { 0 }) as i32);
            let _ = SetWindowPos(view, Some(if now { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            if now { raise_pinned(); } else {
                // Behind whatever the user switched to, but still over the game itself.
                let _ = SetWindowPos(view, Some(GetForegroundWindow()), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                let _ = ShowWindow(dot, SW_HIDE);
                clip(None);
                // It goes on from where it seemed to be.
                if let Some((x, y)) = drawn_at.take().filter(|_| at == At::In) { let _ = SetCursorPos(x, y); }
                pointer(true);
                if let Some((w, _)) = pinned() { see_through(w, false); }
            }
            at = At::Out;
        }
        if now {
            if let Some(from) = inside(source).filter(|f| f.w > 0 && f.h > 0).map(|f| cropped(f, &crop)) {
                if looked.is_none_or(|t| t.elapsed().as_secs() >= 1) { all = screens().iter().map(|s| s.rect).collect(); looked = Some(std::time::Instant::now()); }
                let own = pinned();
                let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
                let got = GetCursorInfo(&mut c).is_ok();
                let button = [1, 2, 4].iter().any(|b| GetAsyncKeyState(*b) as u16 & 0x8000 != 0);
                let mut real = (c.ptScreenPos.x, c.ptScreenPos.y);
                if got {
                    let mut held = RECT::default();
                    let held = GetClipCursor(&mut held).is_ok().then(|| Rect::new(held.left, held.top, held.right - held.left, held.bottom - held.top));
                    let locked = at == At::In && held.is_some_and(|r| held != ours && r.x >= from.x && r.y >= from.y && r.right() <= from.right() && r.bottom() <= from.bottom());
                    let was = at;
                    let next = step(at, real, &Scene { from, to, screens: &all, pinned: own.map(|o| o.1), keep: look.keep || locked, button });
                    at = next.at;
                    // Freed first, or the move would stop at the old limit.
                    if was != at { clip(None); }
                    if let Some(p) = next.move_to { let _ = SetCursorPos(p.0, p.1); real = p; }
                    // Clicks go to Edgeless only when the pointer is seen to be on it.
                    if let Some((w, _)) = own { see_through(w, at == At::In); }
                    if !locked || at == At::Out { limit(next.limit); ours = next.limit; }
                    pointer(at == At::Out);
                }
                if got && at == At::In && c.flags == CURSOR_SHOWING && !hide {
                    let (x, y) = onto(real, &from, &to);
                    drawn_at = Some((x, y));
                    if shape != c.hCursor.0 as isize { shape = c.hCursor.0 as isize; ghost = Ghost::of(c.hCursor); ghost.show(dot); }
                    let _ = SetWindowPos(dot, Some(HWND_TOPMOST), x - ghost.hot.0, y - ghost.hot.1, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                } else {
                    drawn_at = (at == At::In).then(|| onto(real, &from, &to));
                    let _ = ShowWindow(dot, SW_HIDE);
                }
            }
            if DwmFlush().is_err() { std::thread::sleep(std::time::Duration::from_millis(8)); }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
    }
    let _ = DwmUnregisterThumbnail(thumb);
    Ok(())
}

/// Like `clip`, but also widens a limit that's tighter than needed: here it's ours to set.
fn limit(r: Option<Rect>) {
    let mut now = RECT::default();
    let want = r.map(|r| RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() });
    unsafe {
        match want {
            Some(w) => if GetClipCursor(&mut now).is_err() || now != w { let _ = ClipCursor(Some(&w)); },
            None => clip(None),
        }
    }
}

/// A picture of the pointer, for the copy.
#[derive(Default)]
struct Ghost { size: (i32, i32), hot: (i32, i32), px: Vec<u8> }
impl Ghost {
    unsafe fn of(c: HCURSOR) -> Ghost {
        let mut i = ICONINFO::default();
        if GetIconInfo(HICON(c.0), &mut i).is_err() { return Ghost::default(); }
        let mut b = BITMAP::default();
        GetObjectW(HGDIOBJ(i.hbmMask.0), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
        // One-color pointers keep two pictures stacked in one.
        let (w, hh) = (b.bmWidth, if i.hbmColor.is_invalid() { b.bmHeight / 2 } else { b.bmHeight });
        let _ = DeleteObject(HGDIOBJ(i.hbmMask.0));
        let _ = DeleteObject(HGDIOBJ(i.hbmColor.0));
        if w <= 0 || hh <= 0 || w > 512 || hh > 512 { return Ghost::default(); }
        // Drawn on black and on white: where the two differ, the pointer is see-through.
        let (dark, light) = (on(c, w, hh, 0), on(c, w, hh, 255));
        let mut px = dark.clone();
        for (p, l) in px.chunks_mut(4).zip(light.chunks(4)) {
            let a = 255 - (l[1] as i32 - p[1] as i32).clamp(0, 255);
            p[3] = a as u8;
            for k in 0..3 { p[k] = p[k].min(p[3]); }
        }
        Ghost { size: (w, hh), hot: (i.xHotspot as i32, i.yHotspot as i32), px }
    }
    unsafe fn show(&self, w: HWND) {
        if self.px.is_empty() { return; }
        let dc = CreateCompatibleDC(None);
        if let Some((bmp, bits)) = sheet(dc, self.size.0, self.size.1) {
            std::ptr::copy_nonoverlapping(self.px.as_ptr(), bits, self.px.len());
            let old = SelectObject(dc, HGDIOBJ(bmp.0));
            let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
            let _ = UpdateLayeredWindow(w, None, None, Some(&SIZE { cx: self.size.0, cy: self.size.1 }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
        }
        let _ = DeleteDC(dc);
    }
}
unsafe fn sheet(dc: HDC, w: i32, hh: i32) -> Option<(HBITMAP, *mut u8)> {
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    let b = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    (!bits.is_null()).then_some((b, bits as *mut u8))
}
unsafe fn on(c: HCURSOR, w: i32, hh: i32, back: u8) -> Vec<u8> {
    let n = (w * hh * 4) as usize;
    let mut out = vec![back; n];
    let dc = CreateCompatibleDC(None);
    if let Some((bmp, bits)) = sheet(dc, w, hh) {
        std::ptr::write_bytes(bits, back, n);
        let old = SelectObject(dc, HGDIOBJ(bmp.0));
        let _ = DrawIconEx(dc, 0, 0, HICON(c.0), w, hh, 0, None, DI_NORMAL);
        let _ = GdiFlush();
        std::ptr::copy_nonoverlapping(bits, out.as_mut_ptr(), n);
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
    }
    let _ = DeleteDC(dc);
    out
}
