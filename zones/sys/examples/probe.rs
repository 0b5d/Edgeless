//! Drives the engine from another program's side and checks what happens to its windows.
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() { t::run() }
#[cfg(windows)]
mod t {
    use std::{cell::Cell, fmt::Write as _, io::Write as _, process::{Child, Command, Stdio}, time::{Duration, Instant}};
    use windows::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};
    use zones_core::{model::*, geometry::Pick, Rect};
    use zones_sys::win::{self, Id};
    thread_local! { static MIN_W: Cell<(isize, i32)> = const { Cell::new((0, 0)) }; static STUBBORN: Cell<isize> = const { Cell::new(0) }; static WEBVIEW: Cell<isize> = const { Cell::new(0) }; static OWN_DRAG: Cell<isize> = const { Cell::new(0) }; }
    unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_GETMINMAXINFO && MIN_W.get().0 == h.0 as isize { DefWindowProcW(h, m, a, l); (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize.x = MIN_W.get().1; return LRESULT(0); }
        // Some apps: while maximized it insists on the whole screen.
        if m == WM_WINDOWPOSCHANGING && STUBBORN.get() == h.0 as isize { let p = &mut *(l.0 as *mut WINDOWPOS); if win::zoomed(h.0 as isize) { (p.x, p.y, p.cx, p.cy) = (0, 0, 5120, 1440); return LRESULT(0); } }
        // Doesn't let Windows drag it.
        if m == WM_SYSCOMMAND && a.0 & 0xfff0 == SC_MOVE as usize && OWN_DRAG.get() == h.0 as isize { return LRESULT(0); }
        // Like Tauri's own-title-bar windows: maximized, the inside is always the whole screen.
        if m == WM_NCCALCSIZE && a.0 != 0 && WEBVIEW.get() == h.0 as isize { if win::zoomed(h.0 as isize) { (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0] = RECT { left: 0, top: 0, right: 5120, bottom: 1439 }; } return LRESULT(0); }
        DefWindowProcW(h, m, a, l)
    }
    fn wait(ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end { unsafe { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } } std::thread::sleep(Duration::from_millis(5)); }
    }
    fn window(r: Rect) -> Id {
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("Victim"), w!("A window with a long enough title"), WS_OVERLAPPEDWINDOW, r.x, r.y, r.w, r.h, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            wait(1700); // older than a window that opens maximized
            h.0 as isize
        }
    }
    fn mouse_to(x: i32, y: i32) { unsafe { let _ = SetCursorPos(x, y); } }
    /// Nudged a few times, since Wine sometimes reports an old place.
    fn mouse(x: i32, y: i32) { for i in 0..8 { unsafe { let _ = SetCursorPos(x + i % 2, y); } wait(30); } }
    fn press(down: bool) { unsafe { mouse_event(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0, 0, 0, 0); } wait(60); }
    fn key(k: VIRTUAL_KEY, down: bool) { unsafe { keybd_event(k.0 as u8, 0, if down { Default::default() } else { KEYEVENTF_KEYUP }, 0); } wait(60); }
    /// Moves the mouse from another thread, since a window that's being dragged keeps this one busy.
    fn by_hand(f: impl FnOnce() + Send + 'static) { let t = std::thread::spawn(f); while !t.is_finished() { wait(20); } let _ = t.join(); }
    fn nap(ms: u64) { std::thread::sleep(Duration::from_millis(ms)); }
    fn button(down: bool) { unsafe { mouse_event(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0, 0, 0, 0); } nap(60); }
    struct Tool { child: Child, c: Config }
    impl Tool {
        fn start(exe: &std::path::Path, dir: &std::path::Path) -> Tool {
            let child = Command::new(exe).arg(dir).stdin(Stdio::piped()).spawn().unwrap();
            wait(1500);
            let c = Config::parse(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
            Tool { child, c }
        }
        fn say(&mut self, s: &str) { let _ = writeln!(self.child.stdin.as_mut().unwrap(), "{s}"); wait(500); }
        fn set(&mut self, f: impl FnOnce(&mut Config)) { f(&mut self.c); let s = serde_json::to_string(&self.c).unwrap(); self.say(&s); }
        fn layout(&mut self, id: &str) { let id = id.to_string(); self.set(|c| for l in c.screens.values_mut() { *l = id.clone(); }); }
        fn mode(&mut self, mode: Mode) { self.set(|c| { c.apps = vec![Profile { exe: "probe.exe".into(), look: Look { mode, ..Default::default() }, ..Default::default() }]; }); }
        fn zone(&self, id: &str, n: usize) -> Rect { self.c.layout(id).unwrap().on(&Rect::new(0, 0, 5120, 1440))[n] }
        fn quit(&mut self) { self.say("quit"); wait(900); }
    }
    pub fn run() {
        let mut out = String::new();
        let mut bad = 0;
        macro_rules! check { ($n:expr, $ok:expr, $($x:tt)*) => { let ok = $ok; if !ok { bad += 1; } let _ = writeln!(out, "{} {}{}", if ok { "ok  " } else { "FAIL" }, $n, if ok { String::new() } else { format!("  <- {}", format!($($x)*)) }); } }
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None).unwrap().into(), lpszClassName: w!("Victim"), hbrBackground: GetSysColorBrush(COLOR_WINDOW), ..Default::default() };
            RegisterClassW(&c);
            let me = std::env::current_exe().unwrap();
            let exe = me.parent().unwrap().parent().unwrap().join("zones-engine.exe");
            let dir = me.with_file_name("data");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let show = |w: Id, c| { let _ = ShowWindow(win::h(w), c); wait(500); };
            let near = |w: Id, r: Rect| win::seen(w).is_some_and(|s| s.near(&r, 2));
            let already = { let h = CreateWindowExW(Default::default(), w!("Victim"), w!("Before"), WS_OVERLAPPEDWINDOW, 100, 100, 600, 400, None, None, None, None).unwrap(); let _ = ShowWindow(h, SW_SHOWMAXIMIZED); wait(500); h.0 as isize };
            let mut t = Tool::start(&exe, &dir);
            let quiet = window(Rect::new(1500, 200, 900, 600));
            show(quiet, SW_MAXIMIZE);
            check!("nothing happens before zones are turned on", !t.c.on && win::zoomed(quiet), "{:?}", win::place(quiet));
            t.set(|c| c.on = true);
            check!("turning them on leaves what's open alone", win::zoomed(quiet), "{:?}", win::place(quiet));
            show(quiet, SW_RESTORE); show(quiet, SW_MAXIMIZE);
            check!("and then maximizing fills a zone", near(quiet, t.zone("cine", 1)), "{:?}", win::seen(quiet));
            t.say(&format!("give {quiet}"));
            let there = win::place(quiet);
            show(quiet, SW_MAXIMIZE);
            check!("a window that's borderless by a profile isn't touched", win::zoomed(quiet) && there.is_some(), "{:?}", win::place(quiet));
            show(quiet, SW_RESTORE);
            t.say(&format!("return {quiet}"));
            show(quiet, SW_MAXIMIZE); wait(300);
            check!("after it's put back it fills zones again", near(quiet, t.zone("cine", 1)), "{:?}", win::seen(quiet));
            t.mode(Mode::Borderless);
            check!("borderless in its zone", !win::captioned(quiet), "{:x}", win::style(quiet));
            t.say(&format!("give {quiet}"));
            check!("handing it over gives its frame back first", win::captioned(quiet), "{:x}", win::style(quiet));
            t.say(&format!("return {quiet}"));
            show(quiet, SW_RESTORE); show(quiet, SW_MAXIMIZE); wait(300);
            t.set(|c| c.on = false);
            check!("turning them off gives frames back", win::captioned(quiet), "{:x}", win::style(quiet));
            show(quiet, SW_RESTORE); show(quiet, SW_MAXIMIZE);
            check!("and maximizing works as usual", win::zoomed(quiet), "{:?}", win::place(quiet));
            show(quiet, SW_RESTORE);
            t.set(|c| { c.on = true; c.apps.clear(); });
            t.say("spoken probe.exe"); show(quiet, SW_MAXIMIZE);
            check!("an app with a borderless profile isn't put in a zone first", win::zoomed(quiet), "{:?}", win::place(quiet));
            show(quiet, SW_RESTORE); t.say("spoken none.exe");
            let _ = DestroyWindow(win::h(quiet)); wait(300);
            check!("a new screen gets layouts to start with", t.c.layouts.len() == 6 && t.c.screens.values().next().map(String::as_str) == Some("cine"), "{:?}", t.c.screens);
            check!("a window that was maximized before is left alone", win::zoomed(already) && win::place(already).unwrap().w >= 5120, "{:?}", win::place(already));

            mouse(2500, 1300);
            let a = window(Rect::new(1500, 200, 900, 600));
            show(a, SW_MAXIMIZE);
            check!("maximize fills the middle zone", near(a, t.zone("cine", 1)) && !win::zoomed(a), "{:?}", win::seen(a));
            t.say("status");
            let s = std::fs::read_to_string(dir.join("status.json")).unwrap();
            check!("the status knows about it", s.contains("\"exe\":\"probe.exe\"") && s.contains("\"zone\":1"), "{s}");
            show(a, SW_MINIMIZE);
            show(a, SW_RESTORE);
            check!("comes back into the zone after minimizing", near(a, t.zone("cine", 1)), "{:?}", win::seen(a));
            t.layout("thirds");
            check!("switching layouts moves it", near(a, t.zone("thirds", 1)), "{:?}", win::seen(a));
            t.layout("float");
            check!("a floating zone works", near(a, Rect::new(1600, 180, 1920, 1080)), "{:?}", win::seen(a));
            t.set(|c| { let l = c.layouts.iter_mut().find(|l| l.id == "float").unwrap(); l.zones[1] = Zone { x: 0.1, y: 0.1, w: 0.3, h: 0.5, lock: None }; });
            check!("changing the zone takes the window along", near(a, Rect::new(512, 144, 1536, 720)), "{:?}", win::seen(a));
            t.layout("cine");
            t.set(|c| { let l = c.layouts.iter_mut().find(|l| l.id == "cine").unwrap(); (l.gap, l.rim) = (12, 20); });
            let z = t.zone("cine", 1);
            check!("spacing", near(a, z) && z.x > 840 && z.y == 20, "{:?} want {z:?}", win::seen(a));
            t.set(|c| { let l = c.layouts.iter_mut().find(|l| l.id == "cine").unwrap(); (l.gap, l.rim) = (0, 0); });
            show(a, SW_MAXIMIZE);
            check!("maximizing again gives the old size", win::place(a) == Some(Rect::new(1500, 200, 900, 600)), "{:?}", win::place(a));

            // Choosing the zone
            let put = |w: Id, r: Rect| { let _ = SetWindowPos(win::h(w), None, r.x, r.y, r.w, r.h, SWP_NOZORDER); wait(350); };
            put(a, Rect::new(20, 100, 900, 600));
            show(a, SW_MAXIMIZE);
            check!("the zone follows the window's center", near(a, t.zone("cine", 0)), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE);
            t.set(|c| c.settings.pick = Pick::Mouse);
            mouse(4600, 700);
            show(a, SW_MAXIMIZE);
            check!("or the mouse, if that's chosen", near(a, t.zone("cine", 2)), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE);
            t.set(|c| { c.settings.pick = Pick::Center; c.apps = vec![Profile { exe: "probe.exe".into(), homes: [("cine".to_string(), 2)].into(), ..Default::default() }]; });
            show(a, SW_MAXIMIZE);
            check!("an app's own zone comes first", near(a, t.zone("cine", 2)), "{:?}", win::seen(a));
            t.layout("stack");
            check!("without one in the next layout it's the closest", near(a, t.zone("stack", 1)) || near(a, t.zone("stack", 2)), "{:?}", win::seen(a));
            t.layout("cine");
            check!("and back in its own after switching back", near(a, t.zone("cine", 2)), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE);
            t.set(|c| c.apps.clear());

            // What a second maximize does, and what switching does
            t.set(|c| c.settings.again = Again::Fill);
            show(a, SW_MAXIMIZE);
            show(a, SW_MAXIMIZE);
            check!("maximizing again can fill the screen", win::zoomed(a) && win::place(a).unwrap().w >= 5120, "{:?}", win::place(a));
            show(a, SW_RESTORE);
            t.set(|c| c.settings.again = Again::Stay);
            put(a, Rect::new(1500, 200, 900, 600));
            show(a, SW_MAXIMIZE);
            show(a, SW_MAXIMIZE);
            check!("or change nothing", near(a, t.zone("cine", 1)) && !win::zoomed(a), "{:?}", win::seen(a));
            t.set(|c| { c.settings.again = Again::Restore; c.settings.follow = Follow::Nothing; });
            t.layout("halves");
            check!("windows can stay put when switching", near(a, t.zone("cine", 1)), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE);
            check!("until they're maximized again", near(a, t.zone("halves", 1)) || near(a, t.zone("halves", 0)), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE);
            check!("and still know their old size", win::place(a) == Some(Rect::new(1500, 200, 900, 600)), "{:?}", win::place(a));
            t.set(|c| c.settings.follow = Follow::Home);
            t.layout("cine");

            // Switched off
            t.set(|c| c.settings.triggers.other = false);
            mouse(2500, 1300);
            show(a, SW_MAXIMIZE);
            check!("a trigger that's off does nothing", win::zoomed(a), "{:?}", win::place(a));
            show(a, SW_RESTORE);
            mouse(1900, 212);
            show(a, SW_MAXIMIZE);
            check!("the title bar counts as another trigger", near(a, t.zone("cine", 1)), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE);
            t.set(|c| { c.settings.triggers.other = true; c.on = false; });
            show(a, SW_MAXIMIZE);
            check!("paused means nothing happens", win::zoomed(a), "{:?}", win::place(a));
            show(a, SW_RESTORE);
            t.set(|c| c.on = true);
            key(VK_SHIFT, true);
            show(a, SW_MAXIMIZE);
            key(VK_SHIFT, false);
            check!("Shift fills the whole screen", win::zoomed(a) && win::place(a).unwrap().w >= 5120, "{:?}", win::place(a));
            show(a, SW_RESTORE);

            // Dragging with Shift
            put(a, Rect::new(1500, 200, 900, 600));
            let _ = SetForegroundWindow(win::h(a));
            mouse(1900, 212);
            // From another thread, since Windows keeps this one busy for as long as the drag lasts.
            let hand = std::thread::spawn(|| {
                let z = |ms| std::thread::sleep(Duration::from_millis(ms));
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0); z(150);
                for i in 1..=12 { let _ = SetCursorPos(1900 + i * 230, 212 + i * 30); z(50); if i == 4 { keybd_event(VK_SHIFT.0 as u8, 0, Default::default(), 0); } }
                for i in 0..8 { let _ = SetCursorPos(4660 + i % 2, 572); z(50); }
                let seen = FindWindowW(w!("ZonesOverlay"), None).is_ok();
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0); z(150);
                keybd_event(VK_SHIFT.0 as u8, 0, KEYEVENTF_KEYUP, 0);
                seen
            });
            wait(2300);
            check!("Shift + drag shows the zones", hand.join().unwrap(), "");
            check!("and drops the window in the one under the mouse", near(a, t.zone("cine", 2)), "{:?}", win::seen(a));
            check!("the zones are gone again", FindWindowW(w!("ZonesOverlay"), None).is_err(), "");
            show(a, SW_MAXIMIZE);
            check!("and it still has its old size", win::place(a) == Some(Rect::new(1500, 200, 900, 600)), "{:?}", win::place(a));

            // Borderless
            put(a, Rect::new(20, 100, 900, 600));
            show(a, SW_MAXIMIZE);
            let before = win::style(a);
            mouse(2500, 1300);
            t.mode(Mode::Borderless);
            check!("borderless takes the frame off", !win::captioned(a) && win::inside(a).is_some_and(|r| r.near(&t.zone("cine", 0), 1)), "{:x} {:?}", win::style(a), win::inside(a));
            let bar = || FindWindowW(w!("ZonesBar"), None).ok().filter(|b| IsWindowVisible(*b).as_bool()).and_then(|b| win::place(b.0 as isize));
            check!("no bar while the mouse is away", bar().is_none(), "{:?}", bar());
            mouse(400, 5); wait(400);
            check!("the bar appears near the top edge", bar().is_some_and(|b| b.x == 0 && b.y == 0 && b.w == 840), "{:?}", bar());
            mouse(400, 700); wait(500);
            check!("and goes away again", bar().is_none(), "{:?}", bar());
            t.set(|c| c.apps[0].range = Some(60));
            mouse(400, 45); wait(400);
            check!("an app can have its own distance", bar().is_some(), "{:?}", bar());
            mouse(774, 15); press(true); press(false); wait(500);
            check!("its restore button gives everything back", win::place(a) == Some(Rect::new(20, 100, 900, 600)) && win::style(a) == before, "{:?} {:x} {before:x}", win::place(a), win::style(a));
            show(a, SW_MAXIMIZE);
            check!("the profile is remembered", !win::captioned(a), "{:x}", win::style(a));
            mouse(400, 5); wait(400);
            by_hand(|| { button(true); for i in 1..=10 { mouse_to(400 + i * 60, 5 + i * 30); nap(40); } button(false); nap(300); });
            let r = win::place(a).unwrap();
            check!("dragging the bar pulls it out at its old size", (r.w, r.h) == (900, 600) && r.has((1000, 306)) && win::captioned(a), "{r:?}");
            // Escape in the middle of that puts it back where it was.
            put(a, Rect::new(1500, 100, 900, 600));
            show(a, SW_MAXIMIZE); wait(300);
            let home = win::inside(a).unwrap();
            mouse(home.x + 400, 5); wait(400);
            check!("the bar is there", bar().is_some(), "{:?}", bar());
            let x = home.x;
            let free = std::sync::Arc::new(std::sync::Mutex::new((Rect::default(), false)));
            let seen = free.clone();
            by_hand(move || {
                button(true);
                for i in 1..=10 { mouse_to(x + 400 + i * 40, 5 + i * 30); nap(40); }
                *seen.lock().unwrap() = (win::place(a).unwrap(), win::captioned(a));
                keybd_event(VK_ESCAPE.0 as u8, 0, Default::default(), 0); nap(120); keybd_event(VK_ESCAPE.0 as u8, 0, KEYEVENTF_KEYUP, 0); nap(300);
                button(false); nap(500);
            });
            let (free, framed) = *free.lock().unwrap();
            check!("while it's dragged it has its old size and frame", (free.w, free.h) == (900, 600) && framed && (free.y - 293).abs() < 45, "{free:?}");
            check!("Escape puts it back in its zone, borderless", win::inside(a).is_some_and(|i| i.near(&home, 2)) && !win::captioned(a), "{:?} {:x}", win::inside(a), win::style(a));
            show(a, SW_MAXIMIZE); wait(300);
            check!("with its old size still known", win::place(a) == Some(Rect::new(1500, 100, 900, 600)), "{:?}", win::place(a));

            OWN_DRAG.set(a);
            show(a, SW_MAXIMIZE); wait(300);
            mouse(x + 400, 5); wait(400);
            by_hand(move || { button(true); for i in 1..=14 { mouse_to(x + 400 + i * 30, 5 + i * 20); nap(40); } keybd_event(VK_ESCAPE.0 as u8, 0, Default::default(), 0); nap(120); keybd_event(VK_ESCAPE.0 as u8, 0, KEYEVENTF_KEYUP, 0); nap(200); button(false); nap(500); });
            check!("an app Windows can't drag: Escape works too", win::inside(a).is_some_and(|i| i.near(&home, 2)) && !win::captioned(a), "{:?}", win::inside(a));
            mouse(x + 60, 700); wait(400); mouse(x + 400, 5); wait(500);
            by_hand(move || { button(true); for i in 1..=14 { mouse_to(x + 400 + i * 30, 5 + i * 20); nap(40); } button(false); nap(400); });
            let r = win::place(a).unwrap();
            check!("and it can be dragged out", (r.w, r.h) == (900, 600) && r.has((x + 820, 285)) && win::captioned(a), "{r:?}");
            OWN_DRAG.set(0);

            // A button of its own on the maximize button
            t.set(|c| { c.apps.clear(); c.settings.zone_click = ZoneClick { on: true, button: Button::Middle }; });
            put(a, Rect::new(1500, 300, 900, 600)); let _ = SetForegroundWindow(win::h(a));
            let k = { let mut at = (0, 0); for x in (1500 + 700..1500 + 900).rev() { mouse_to(x, 312); if win::max_button((x, 312)) == Some(a) { at = (x - 4, 312); break; } } at };
            check!("the maximize button is found", k.0 > 0, "{k:?}");
            let middle = |down: bool| { mouse_event(if down { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_MIDDLEUP }, 0, 0, 0, 0); wait(80); };
            mouse(k.0, k.1); middle(true); middle(false); wait(500);
            check!("a middle click on it fills the zone", near(a, t.zone("cine", 1)) && !win::zoomed(a), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE); wait(300);
            check!("an ordinary maximize fills the screen, also from a zone", win::zoomed(a) || t.c.settings.triggers.other, "{:?}", win::place(a));
            show(a, SW_RESTORE); put(a, Rect::new(1500, 300, 900, 600)); wait(300);
            mouse(k.0, k.1); wait(200); show(a, SW_MAXIMIZE); wait(400);
            check!("an ordinary click works as usual", win::zoomed(a) && win::place(a).unwrap().w >= 5120, "{:?}", win::place(a));
            show(a, SW_RESTORE); put(a, Rect::new(1500, 300, 900, 600)); wait(300);
            mouse(1500 + 300, 312); middle(true); middle(false); wait(300);
            check!("a middle click elsewhere on the title bar does nothing", win::place(a) == Some(Rect::new(1500, 300, 900, 600)), "{:?}", win::place(a));
            // The same button while a window is dragged
            put(a, Rect::new(1500, 300, 900, 600)); wait(200);
            let drag = |x0: i32, y0: i32, dx: i32, up_first: bool| { let ev = |e: MOUSE_EVENT_FLAGS| mouse_event(e, 0, 0, 0, 0); mouse_to(x0, y0); nap(60); button(true); for i in 1..=10 { mouse_to(x0 + dx * i / 10, y0 + i * 10); nap(40); } ev(MOUSEEVENTF_MIDDLEDOWN); nap(120); ev(MOUSEEVENTF_MIDDLEUP); nap(500); if !up_first { for i in 1..=5 { mouse_to(x0 + dx - i * 20, y0 + 100); nap(40); } } button(false); nap(300); };
            by_hand(move || drag(1800, 312, 100, false));
            check!("dragging and a middle click: into the closest zone", near(a, t.zone("cine", 1)) && !win::zoomed(a), "{:?}", win::seen(a));
            show(a, SW_MAXIMIZE); wait(300); show(a, SW_RESTORE); put(a, Rect::new(1500, 300, 900, 600)); wait(300);
            by_hand(move || drag(1800, 312, -1500, true));
            check!("the closest zone to where it was dragged", near(a, t.zone("cine", 0)), "{:?}", win::seen(a));
            mouse(k.0, k.1); wait(100);
            { let r = win::place(a).unwrap(); let p = (r.right() - (1500 + 900 - k.0), r.y + 12); mouse(p.0, p.1); middle(true); middle(false); wait(400); }
            check!("and back to where the drag began", win::place(a) == Some(Rect::new(1500, 300, 900, 600)), "{:?}", win::place(a));
            t.set(|c| c.settings.zone_click.button = Button::Left);
            by_hand(move || drag(1800, 312, 100, true));
            check!("with the left button chosen, the middle one does it", near(a, t.zone("cine", 1)), "{:?}", win::seen(a));
            t.set(|c| c.settings.zone_click.button = Button::Middle);
            // Pulled out of a borderless zone by the slim bar, and sent to another
            t.mode(Mode::Borderless); mouse(1500, 700); wait(400); mouse(1500, 5); wait(500);
            by_hand(move || drag(1500, 5, -1200, true));
            check!("also when it's pulled by the slim title bar", win::inside(a).is_some_and(|i| i.near(&t.zone("cine", 0), 2)) && !win::captioned(a), "{:?}", win::inside(a));
            OWN_DRAG.set(a); mouse(300, 700); wait(400); mouse(300, 5); wait(500);
            by_hand(move || drag(300, 5, 1500, true));
            check!("and with an app Windows can't drag", win::inside(a).is_some_and(|i| i.near(&t.zone("cine", 1), 2)) && !win::captioned(a), "{:?}", win::inside(a));
            OWN_DRAG.set(0);
            // Something in front of a part of it
            let _ = SetForegroundWindow(win::h(a)); wait(200);
            let z1 = t.zone("cine", 1); let f = window(Rect::new(z1.x + 200, 0, 900, 300));
            let at = |x: i32| win::root_at((x, 15)); let own = || FindWindowW(w!("ZonesBar"), None).map_or(0, |b| b.0 as isize);
            mouse(z1.x + 1800, 5); wait(500);
            check!("in the back it still has its slim bar", bar().is_some() && at(z1.x + 1800) == own(), "{:?}", bar());
            check!("but below the window in front", at(z1.x + 600) == f, "{} {f} {}", at(z1.x + 600), own());
            let _ = SetForegroundWindow(win::h(a)); wait(200);
            check!("its window comes to the front: the bar too", at(z1.x + 600) == own() && at(z1.x + 1800) == own(), "{} {}", at(z1.x + 600), own());
            let _ = SetForegroundWindow(win::h(f)); wait(200);
            check!("and to the back again", at(z1.x + 600) == f && at(z1.x + 1800) == own(), "{} {f} {}", at(z1.x + 600), own());
            press(true); press(false); wait(300);
            check!("a click on the bar brings its window to the front", at(z1.x + 600) == own() && win::front() == a, "{} {}", at(z1.x + 600), win::front());
            let _ = SetForegroundWindow(win::h(f)); mouse(z1.x + 600, 700); wait(400); mouse(z1.x + 600, 5); wait(500);
            check!("nothing where the other window covers it", bar().is_none(), "{:?}", bar());
            // Something small that floats over everything, at the top of the screen
            let _ = DestroyWindow(win::h(f)); let _ = SetForegroundWindow(win::h(a));
            let n = CreateWindowExW(WS_EX_TOPMOST, w!("Victim"), w!("Notch"), WS_POPUP | WS_VISIBLE, z1.x, 0, z1.w, 8, None, None, None, None).unwrap().0 as isize;
            mouse(z1.x + 1000, 700); wait(400); mouse(z1.x + 1000, 5); wait(500);
            check!("a small thing on top of everything doesn't keep it away", bar().is_some() && win::root_at((z1.x + 1000, 5)) == n && at(z1.x + 1000) == own(), "{:?} {}", bar(), win::root_at((z1.x + 1000, 5)));
            let _ = DestroyWindow(win::h(n));
            let _ = SetWindowPos(win::h(a), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE); mouse(z1.x + 1000, 700); wait(400); mouse(z1.x + 1000, 5); wait(500);
            check!("over a window that's always on top as well", at(z1.x + 1000) == own(), "{:?}", bar());
            let _ = SetWindowPos(win::h(a), Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE); let f = a;
            let _ = f; let _ = SetForegroundWindow(win::h(a));
            show(a, SW_MAXIMIZE); wait(300);
            t.set(|c| { c.apps.clear(); c.settings.zone_click.on = false; });
            t.mode(Mode::Alone);
            show(a, SW_MAXIMIZE);
            check!("an app can be left alone", win::zoomed(a), "{:?}", win::place(a));
            show(a, SW_RESTORE);
            t.set(|c| c.apps.clear());

            // Awkward windows
            let b = window(Rect::new(4400, 200, 500, 600));
            MIN_W.set((b, 1200));
            show(b, SW_MAXIMIZE); wait(800);
            check!("a window with a smallest size settles", win::place(b).is_some_and(|r| r.x >= 4200 && r.x < 4300), "{:?}", win::place(b));
            let c = window(Rect::new(1500, 200, 900, 600));
            STUBBORN.set(c);
            show(c, SW_MAXIMIZE); wait(500);
            check!("an app that insists on the whole screen, still fills the zone", near(c, t.zone("cine", 1)), "{:?}", win::seen(c));
            show(c, SW_MAXIMIZE);
            check!("an app that insists: gets its old size back", win::place(c) == Some(Rect::new(1500, 200, 900, 600)), "{:?}", win::place(c));
            let y = window(Rect::new(1500, 200, 700, 900));
            WEBVIEW.set(y);
            let _ = SetWindowPos(win::h(y), None, 1500, 200, 700, 900, SWP_NOZORDER | SWP_FRAMECHANGED);
            wait(300);
            show(y, SW_MAXIMIZE); wait(400);
            check!("an app with a title bar of its own: that stays in sight", win::inside(y).is_some_and(|i| i.near(&t.zone("cine", 1), 2)), "{:?}", win::inside(y));
            for w in [c, y] { let _ = DestroyWindow(win::h(w)); }
            let d = { let h = CreateWindowExW(Default::default(), w!("Victim"), w!("Opened"), WS_OVERLAPPEDWINDOW, 1500, 100, 800, 600, None, None, None, None).unwrap(); let _ = ShowWindow(h, SW_SHOWMAXIMIZED); wait(700); h.0 as isize };
            check!("a window that opens maximized goes to a zone", near(d, t.zone("cine", 1)), "{:?}", win::seen(d));
            let e = { let h = CreateWindowExW(Default::default(), w!("Victim"), w!("Full"), WS_POPUP | WS_VISIBLE, 0, 0, 5120, 1440, None, None, None, None).unwrap(); let _ = ShowWindow(h, SW_SHOWMAXIMIZED); wait(700); h.0 as isize };
            check!("a full screen game is left alone", win::place(e).is_some_and(|r| r.w == 5120), "{:?}", win::place(e));
            let _ = DestroyWindow(win::h(e));

            // Shortcuts, all screens as one, and leaving
            let _ = SetForegroundWindow(win::h(d));
            // Wine only knows shortcuts from a real keyboard, so this is what Windows would send.
            let _ = PostMessageW(FindWindowW(w!("EdgelessZones"), None).ok(), WM_HOTKEY, WPARAM(1), LPARAM(0));
            wait(700);
            check!("Ctrl+Alt+1 switches", near(d, t.zone("thirds", 1)), "{:?}", win::seen(d));
            let saved = Config::parse(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
            check!("and is saved", saved.screens.values().all(|l| l == "thirds"), "{:?}", saved.screens);
            t.c = saved;
            t.set(|c| { c.layouts.push(Layout { id: "desk".into(), name: "Desk".into(), w: 5120, h: 1440, zones: vec![Zone { x: 0., y: 0., w: 0.4, h: 1., lock: None }, Zone { x: 0.4, y: 0., w: 0.6, h: 1., lock: None }], across: true, ..Default::default() }); c.across = "desk".into(); c.as_one = true; });
            check!("all screens as one", near(d, Rect::new(2048, 0, 3072, 1440)) || near(d, Rect::new(0, 0, 2048, 1440)), "{:?}", win::seen(d));
            t.set(|c| c.as_one = false);
            check!("and separate again", near(d, t.zone("thirds", 2)) || near(d, t.zone("thirds", 0)), "{:?}", win::seen(d));

            t.mode(Mode::Borderless);
            let _ = t.child.kill(); wait(500);
            check!("after a crash the frame is still off", !win::captioned(d), "");
            let first = std::fs::read_to_string(dir.join("zones-log.txt")).unwrap_or_default();
            t = Tool::start(&exe, &dir);
            wait(1500);
            let last: std::collections::BTreeMap<String, zones_sys::engine::Last> = serde_json::from_str(&std::fs::read_to_string(dir.join("zones-last.json")).unwrap()).unwrap();
            check!("starting again puts it back in its zone, borderless", !win::captioned(d) && last.values().any(|l| near(d, l.at) && !l.normal.near(&l.at, 30)), "{:x} {:?} {last:?}", win::style(d), win::seen(d));
            put(d, Rect::new(1800, 100, 800, 600));
            show(d, SW_MAXIMIZE); wait(300);
            check!("and still does its job", near(d, t.zone("thirds", 1)) && !win::captioned(d), "{:?}", win::seen(d));
            t.quit();
            check!("quitting gives frames back", win::captioned(d), "{:x}", win::style(d));
            check!("and it's really gone", t.child.try_wait().ok().flatten().is_some(), "");
            let _ = t.child.kill();
            t = Tool::start(&exe, &dir);
            t.mode(Mode::Default);
            put(d, Rect::new(1800, 100, 800, 600));
            show(d, SW_MAXIMIZE);
            t.quit();
            check!("quitting leaves ordinary windows where they are", near(d, t.zone("thirds", 1)), "{:?}", win::seen(d));
            let _ = writeln!(out, "{bad} failed\n\n--- log ---\n{first}");
            std::fs::write(me.with_file_name("probe.txt"), &out).unwrap();
        }
    }
}
