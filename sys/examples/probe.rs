//! Runs the real engine against real windows of another process. Meant for Wine, but works on Windows too.
//! `probe` runs every check. `probe window <title> <kind>` is the other process.
#[cfg(windows)]
mod it {
    use edgeless_core::model::*;
    use edgeless_sys::{engine::*, window, win};
    use std::{process::{Child, Command}, sync::{mpsc::*, Arc, Mutex}, time::{Duration, Instant}};
    use windows::{core::*, Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*}};

    unsafe extern "system" fn proc(w: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match m {
            WM_DESTROY => { PostQuitMessage(0); LRESULT(0) }
            // A stubborn game: goes back to its own size a moment after every change.
            WM_TIMER => { let _ = SetWindowPos(w, None, 50, 50, 640, 480, SWP_NOZORDER | SWP_NOACTIVATE); LRESULT(0) }
            _ => DefWindowProcW(w, m, wp, lp),
        }
    }
    pub fn window(title: &str, kind: &str) {
        unsafe {
            let inst = GetModuleHandleW(None).unwrap();
            let name = if kind == "sdl" { w!("SDL_app") } else { w!("Plain") };
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: name, ..Default::default() });
            let menu = if kind == "menu" { let m = CreateMenu().unwrap(); AppendMenuW(m, MF_STRING, 1, w!("File")).unwrap(); Some(m) } else { None };
            let style = if kind == "splash" { WS_POPUP } else { WS_OVERLAPPEDWINDOW };
            let t: Vec<u16> = title.encode_utf16().chain([0]).collect();
            let h = CreateWindowExW(Default::default(), name, PCWSTR(t.as_ptr()), style | WS_VISIBLE, 100, 80, 816, 639, None, menu, Some(inst.into()), None).unwrap();
            if kind == "stubborn" { SetTimer(Some(h), 1, 150, None); }
            if kind == "max" { let _ = ShowWindow(h, SW_MAXIMIZE); }
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        }
    }
    struct Proc(Child);
    impl Drop for Proc { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
    fn open(title: &str, kind: &str) -> Proc { Proc(Command::new(std::env::current_exe().unwrap()).args(["window", title, kind]).spawn().unwrap()) }

    fn wait<T>(what: &str, s: u64, mut f: impl FnMut() -> Option<T>) -> T {
        let t = Instant::now();
        loop {
            if let Some(x) = f() { println!("  ok  {what}"); return x; }
            if t.elapsed() > Duration::from_secs(s) { println!("FAIL  {what}"); FAILS.fetch_add(1, std::sync::atomic::Ordering::SeqCst); return loop { if let Some(x) = f() { break x; } if t.elapsed() > Duration::from_secs(s + 4) { std::process::exit(1) } std::thread::sleep(Duration::from_millis(100)) }; }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    static FAILS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    fn check(what: &str, ok: bool) { println!("{}  {what}", if ok { "  ok" } else { "FAIL" }); if !ok { FAILS.fetch_add(1, std::sync::atomic::Ordering::SeqCst); } }
    fn p(id: &str, title: &str, size: Size) -> Profile { Profile { id: id.into(), name: id.into(), matching: Match { by: By::Title, text: title.into() }, size, ..Default::default() } }
    fn style(id: isize) -> u32 { unsafe { GetWindowLongW(HWND(id as _), GWL_STYLE) as u32 } }
    const EDGE: u32 = 0x00C0_0000 | 0x0004_0000;

    pub fn run() {
        let dir = std::env::temp_dir().join(format!("edgeless-probe-{}", std::process::id()));
        let area = Rect::new(320, 40, 640, 480);
        let config = Config { profiles: vec![
            p("area", "Area", Size::Area { rect: area }),
            Profile { remove_menu: true, on_top: true, ..p("menu", "Menu", Size::Current) },
            Profile { fit: Fit::Aspect, offsets: Offsets { left: 100, ..Default::default() }, reverse: true, nudge: true, redraw: true, ..p("aspect", "Aspect", Size::Current) },
            Profile { keep_frame: true, ..p("frame", "Frame", Size::Area { rect: area }) },
            p("stubborn", "Stubborn", Size::Current), p("max", "Max", Size::Area { rect: area }),
            Profile { enabled: false, ..p("off", "Off", Size::Current) },
            Profile { delay: 3, ..p("late", "Late", Size::Current) },
            p("splash", "Splash", Size::Current),
            p("away", "Away", Size::Screen { id: "gone".into() }),
        ], settings: Settings { hotkey: Hotkey { on: false, ..Default::default() }, ..Default::default() }, ..Default::default() };
        let shared = Arc::new(Shared { config: Mutex::new(config), status: Mutex::new(Status::default()), dir: dir.clone() });
        let (otx, offers) = channel();
        let otx = Mutex::new(otx);
        let begin = |s: Arc<Shared>| { let o = otx.lock().unwrap().clone(); start_every(s, Duration::from_millis(250), move |x| if let Out::Offer(f) = x { let _ = o.send(f); }) };
        let mut tx = begin(shared.clone());
        let get = |t: &str| shared.status.lock().unwrap().windows.iter().find(|w| w.title == t).cloned();
        let on = |t: &str| get(t).filter(|w| w.on);
        let edit = |tx: &Sender<Msg>, id: &str, f: &dyn Fn(&mut Profile)| { f(shared.config.lock().unwrap().profiles.iter_mut().find(|p| p.id == id).unwrap()); tx.send(Msg::Config).unwrap(); };

        println!("a custom area, applied by itself");
        let a = open("Area", "");
        let w = wait("turned on", 15, || on("Area"));
        let screen = shared.status.lock().unwrap().screens[0].rect;
        println!("  screen {screen:?}");
        check("exactly on the area", window::place(w.id) == Some(area));
        check("no title bar or edges", style(w.id) & EDGE == 0);
        check("the whole window is picture", window::inside(w.id) == Some(area));
        println!("changing the profile while it's open");
        edit(&tx, "area", &|p| p.offsets = Offsets { left: 10, top: 0, right: -20, bottom: 5 });
        wait("moved along", 5, || (window::place(w.id) == Some(Rect::new(330, 40, 610, 485))).then_some(()));
        println!("putting it back");
        tx.send(Msg::RestoreProfile("area".into())).unwrap();
        wait("original size and place", 5, || (window::place(w.id) == Some(Rect::new(100, 80, 816, 639)) && style(w.id) & EDGE == EDGE).then_some(()));
        std::thread::sleep(Duration::from_millis(1500));
        check("and left alone after that", window::place(w.id) == Some(Rect::new(100, 80, 816, 639)) && get("Area").is_some_and(|w| w.released && !w.on));
        tx.send(Msg::Apply(w.id)).unwrap();
        wait("on again by hand", 5, || on("Area"));
        println!("turning the profile off");
        edit(&tx, "area", &|p| p.enabled = false);
        wait("goes back", 5, || (window::place(w.id) == Some(Rect::new(100, 80, 816, 639))).then_some(()));
        edit(&tx, "area", &|p| { p.enabled = true; p.offsets = Offsets::default(); });
        wait("and on with the profile", 5, || on("Area"));
        println!("after a restart");
        let (done, quit) = channel();
        tx.send(Msg::Quit(done)).unwrap();
        quit.recv_timeout(Duration::from_secs(5)).unwrap();
        check("stays borderless while Edgeless is closed", window::place(w.id) == Some(area));
        *shared.status.lock().unwrap() = Status::default();
        tx = begin(shared.clone());
        wait("picked up again", 5, || on("Area"));
        tx.send(Msg::Restore(w.id)).unwrap();
        wait("still knows the original", 5, || (window::place(w.id) == Some(Rect::new(100, 80, 816, 639)) && style(w.id) & EDGE == EDGE).then_some(()));
        drop(a);

        println!("menu bar and always on top");
        let _m = open("Menu", "menu");
        let w = wait("turned on", 10, || on("Menu"));
        let hw = || HWND(w.id as _);
        unsafe {
            check("menu gone, on top, whole screen", GetMenu(hw()).is_invalid() && GetWindowLongW(hw(), GWL_EXSTYLE) as u32 & 8 != 0 && window::inside(w.id) == Some(screen));
            tx.send(Msg::Restore(w.id)).unwrap();
            wait("not on top any more", 5, || (GetWindowLongW(hw(), GWL_EXSTYLE) as u32 & 8 == 0).then_some(()));
        }

        // Wine keeps menus private to a program, so only real Windows can show this one.
        println!("  menu bar is {}", if unsafe { GetMenu(hw()).is_invalid() } { "NOT back (expected in Wine only)" } else { "back" });

        println!("shape kept, an offset, and all three options for stubborn windows");
        let _b = open("Aspect", "");
        let w = wait("turned on", 10, || on("Aspect"));
        let r = window::place(w.id).unwrap();
        println!("  picture was {:?}, now {r:?}", w.client);
        check("same shape", (r.w as f64 / r.h as f64 - w.client.0 as f64 / w.client.1 as f64).abs() < 0.01);
        check("in the middle of what's left", (r.x - 100 + (r.x + r.w) - screen.w).abs() <= 2 && r.y >= 0 && r.h <= screen.h);

        println!("title bar kept");
        let _c = open("Frame", "");
        let w = wait("turned on", 10, || on("Frame"));
        check("has its edges", style(w.id) & EDGE == EDGE && window::place(w.id).unwrap().near(&area, 40));

        println!("maximized before"); 
        let _d = open("Max", "max");
        let w = wait("turned on", 10, || on("Max"));
        check("on the area", window::place(w.id) == Some(area));
        tx.send(Msg::Restore(w.id)).unwrap();
        wait("maximized again", 5, || (style(w.id) & 0x0100_0000 != 0).then_some(()));

        println!("a window that keeps changing back");
        let _e = open("Stubborn", "stubborn");
        wait("says so and stops trying", 25, || get("Stubborn").filter(|w| w.trouble == Some(window::Trouble::Fights)));

        println!("things that shouldn't happen");
        let (_f, _g, _s) = (open("Off", ""), open("Late", ""), open("Splash", "splash"));
        let w = wait("counting down", 10, || get("Late").filter(|w| w.waiting));
        check("not yet", !w.on);
        wait("then on", 10, || on("Late"));
        check("a profile that's off does nothing", get("Off").is_some_and(|w| !w.on && w.profile.as_deref() == Some("off")));
        check("a splash screen is left alone", get("Splash").is_some_and(|w| !w.on));
        let _h = open("Away", "");
        let w = wait("a missing screen is waited for", 10, || get("Away").filter(|w| w.trouble == Some(window::Trouble::NoScreen)));
        check("without moving anything", window::place(w.id) == Some(Rect::new(100, 80, 816, 639)));

        println!("a game without a profile");
        let _i = open("New Game", "sdl");
        let o = offers.recv_timeout(Duration::from_secs(15));
        println!("  {:?}", o.as_ref().map(|o| (&o.app.name, &o.app.exe, &o.app.path)));
        check("is offered", o.as_ref().is_ok_and(|o| o.app.name == "New Game" && o.app.exe == "probe.exe"));
        check("only once", offers.recv_timeout(Duration::from_secs(3)).is_err());
        let id = get("New Game").unwrap().id;
        window::to_front(id);
        wait("in front", 5, || (window::front() == id).then_some(()));
        println!("the shortcut");
        tx.send(Msg::Toggle).unwrap();
        wait("whole screen without a profile", 5, || (window::place(id) == Some(screen)).then_some(()));
        tx.send(Msg::Toggle).unwrap();
        wait("and back", 5, || (window::place(id) == Some(Rect::new(100, 80, 816, 639))).then_some(()));
        println!("a new profile waits for the user");
        tx.send(Msg::NotYet("probe.exe".into())).unwrap();
        shared.config.lock().unwrap().areas = vec![SavedArea { id: "mine".into(), name: "Mine".into(), rect: area }];
        shared.config.lock().unwrap().profiles.push(p("new", "New Game", Size::Saved { id: "mine".into() }));
        tx.send(Msg::Config).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        check("nothing happens by itself", window::place(id) == Some(Rect::new(100, 80, 816, 639)) && get("New Game").is_some_and(|w| !w.on && w.released));
        edit(&tx, "new", &|p| p.on_top = true);
        std::thread::sleep(Duration::from_millis(900));
        check("not while it's being set up either", window::place(id) == Some(Rect::new(100, 80, 816, 639)));
        tx.send(Msg::ApplyProfile("new".into())).unwrap();
        wait("until asked, on the saved area", 5, || (window::place(id) == Some(area)).then_some(()));
        shared.config.lock().unwrap().areas[0].rect.w = 700;
        tx.send(Msg::Config).unwrap();
        wait("changing the saved area moves it along", 5, || (window::place(id) == Some(Rect { w: 700, ..area })).then_some(()));
        tx.send(Msg::Restore(id)).unwrap();
        wait("back", 5, || (window::place(id) == Some(Rect::new(100, 80, 816, 639))).then_some(()));
        shared.config.lock().unwrap().profiles.retain(|p| p.id != "new");

        println!("a clone, with cropping");
        let crop = Offsets { left: 8, top: 30, right: 0, bottom: 5 };
        shared.config.lock().unwrap().profiles.push(Profile { mode: Mode::Clone, crop, ..p("clone", "New Game", Size::Current) });
        tx.send(Msg::Config).unwrap();
        tx.send(Msg::ApplyProfile("clone".into())).unwrap();
        let find = |n: PCWSTR| unsafe { FindWindowW(w!("EdgelessClone"), n).ok().map(|h| h.0 as isize) };
        let copy = wait("a copy is there", 5, || find(w!("Edgeless clone")));
        check("over the whole area", window::place(copy) == Some(screen));
        wait("the real window is behind it, in the middle, same size and frame", 5, || (window::place(id) == Some(Rect::new((screen.w - 816) / 2, (screen.h - 639) / 2, 816, 639)) && style(id) & EDGE == EDGE).then_some(()));
        window::to_front(id);
        let ex = |i: isize| unsafe { GetWindowLongW(HWND(i as _), GWL_EXSTYLE) as u32 };
        wait("in use: on top, and clicks fall through", 5, || (window::front() == id && ex(copy) & 0x28 == 0x28).then_some(()));
        let real = window::inside(id).unwrap();
        let from = edgeless_core::geometry::cropped(real, &crop);
        let clip = || unsafe { let mut r = RECT::default(); let _ = GetClipCursor(&mut r); Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top) };
        wait("the pointer stays on the part that's shown", 5, || (clip() == from).then_some(()));
        unsafe { let _ = SetCursorPos(from.x + from.w / 4, from.y + from.h / 2); }
        std::thread::sleep(Duration::from_millis(400));
        let at = find(w!("Edgeless pointer")).and_then(window::place).unwrap();
        println!("  drawn at {},{} for {},{}", at.x, at.y, screen.w / 4, screen.h / 2);
        check("and is drawn at the matching spot", (at.x - screen.w / 4).abs() <= 16 && (at.y - screen.h / 2).abs() <= 16);
        edit(&tx, "clone", &|p| p.fit = Fit::Aspect);
        wait("shape kept, going by the cropped picture", 5, || window::place(copy).filter(|r| r.w < screen.w && (r.w as f64 / r.h as f64 - from.w as f64 / from.h as f64).abs() < 0.01).map(|_| ()));
        println!("in and out of a clone");
        edit(&tx, "clone", &|p| { p.fit = Fit::Fill; p.crop = Offsets::default(); p.size = Size::Area { rect: Rect::new(500, 100, 800, 600) }; });
        let zone = Rect::new(500, 100, 800, 600);
        wait("on its area", 5, || (window::place(copy) == Some(zone)).then_some(()));
        std::thread::sleep(Duration::from_millis(700));
        let from = window::inside(id).unwrap();
        let at = || unsafe { let mut p = POINT::default(); let _ = GetCursorPos(&mut p); (p.x, p.y) };
        let go = |x: i32, y: i32| { unsafe { let _ = SetCursorPos(x, y); } std::thread::sleep(Duration::from_millis(250)); at() };
        let dot = || find(w!("Edgeless pointer")).is_some_and(|d| unsafe { IsWindowVisible(HWND(d as _)).as_bool() });
        let mid = (from.x + from.w / 2, from.y + from.h / 2);
        // The game's window is behind its copy, so entering the copy leads into it.
        let q = go(600, 200);
        check("moving onto the copy goes into the game", q == (from.x + (100 * from.w) / zone.w, from.y + (100 * from.h) / zone.h) || ((q.0 - from.x) * zone.w / from.w - 100).abs() <= 2);
        check("where a copy of the pointer is shown", dot());
        go(mid.0, mid.1);
        let q = go(from.x - 6, mid.1);
        check("past its left side it's outside, next to the copy", q.0 < zone.x && q.0 > zone.x - 40 && (q.1 - 400).abs() < 6 && !dot());
        check("and free", go(60, 700) == (60, 700));
        go(600, 200);
        edit(&tx, "clone", &|p| p.keep_cursor = true);
        std::thread::sleep(Duration::from_millis(500));
        go(mid.0, mid.1);
        let q = go(from.x - 60, mid.1);
        check("kept inside when that's on", q.0 >= from.x && dot());
        println!("a pinned window over it");
        let own = unsafe {
            let inst = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("Own"), ..Default::default() });
            CreateWindowExW(Default::default(), w!("Own"), w!("Own"), WS_POPUP | WS_VISIBLE, 700, 250, 400, 300, None, None, Some(inst.into()), None).unwrap().0 as isize
        };
        // Its thread has to answer, like the real one does.
        let pump = |ms: u64| { let t = Instant::now(); while t.elapsed() < Duration::from_millis(ms) { unsafe { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } } std::thread::sleep(Duration::from_millis(5)); } };
        window::to_front(id);
        window::pin(Some(own));
        pump(500);
        let go = |x: i32, y: i32| { unsafe { let _ = SetCursorPos(x, y); } pump(300); at() };
        let onto = |x: i32, y: i32| edgeless_core::geometry::onto((x, y), &zone, &from);
        let (x, y) = onto(560, 140);
        go(x, y);
        check("stays on top", ex(own) & 8 != 0);
        check("lets clicks through while the pointer is elsewhere", ex(own) & 0x20 != 0 && dot());
        let (x, y) = onto(900, 400);
        let q = go(x, y);
        check("moving onto it hands the pointer over", (q.0 - 900).abs() <= 2 && (q.1 - 400).abs() <= 2 && ex(own) & 0x20 == 0 && !dot());
        let q = go(650, 400);
        check("and back to the game", (q.0 - onto(650, 400).0).abs() <= 1 && ex(own) & 0x20 != 0 && dot());
        window::pin(None);
        pump(100);
        check("unpinned: clicks land on it again", ex(own) & 0x20 == 0);
        unsafe { let _ = DestroyWindow(HWND(own as _)); }

        edit(&tx, "clone", &|p| p.mode = Mode::Modify);
        wait("changing to Modify", 5, || (find(w!("Edgeless clone")).is_none() && style(id) & EDGE == 0).then_some(()));
        edit(&tx, "clone", &|p| p.mode = Mode::Clone);
        wait("and back again", 5, || (find(w!("Edgeless clone")).is_some() && window::place(id).is_some_and(|r| (r.w, r.h) == (816, 639)) && style(id) & EDGE == EDGE).then_some(()));
        tx.send(Msg::Restore(id)).unwrap();
        wait("copy gone, window where it was, pointer free", 5, || (find(w!("Edgeless clone")).is_none() && window::place(id) == Some(Rect::new(100, 80, 816, 639)) && clip() != from).then_some(()));
        shared.config.lock().unwrap().profiles.retain(|p| p.id != "clone");

        println!("keeping the pointer in");
        shared.config.lock().unwrap().profiles.push(Profile { keep_cursor: true, hide_taskbar: true, mute: true, ..p("cursor", "New Game", Size::Area { rect: area }) });
        tx.send(Msg::Config).unwrap();
        tx.send(Msg::Apply(id)).unwrap();
        window::to_front(id);
        let clip = || unsafe { let mut r = RECT::default(); let _ = GetClipCursor(&mut r); r };
        wait("inside the window", 6, || (clip() == RECT { left: 320, top: 40, right: 960, bottom: 520 }).then_some(()));
        let (done, quit) = channel();
        tx.send(Msg::Quit(done)).unwrap();
        quit.recv_timeout(Duration::from_secs(5)).unwrap();
        check("let go on quitting", clip().right != 960);
        println!("shortcut registration");
        check("accepted", win::set_hotkey(&Hotkey::default()));
        let _ = std::fs::remove_dir_all(dir);
        let n = FAILS.load(std::sync::atomic::Ordering::SeqCst);
        println!("{}", if n == 0 { "ALL GOOD".into() } else { format!("{n} FAILED") });
        std::process::exit(n as i32);
    }
}
fn main() {
    #[cfg(windows)]
    { let a: Vec<String> = std::env::args().collect(); if a.get(1).is_some_and(|x| x == "window") { it::window(&a[2], a.get(3).map_or("", |s| s)) } else { it::run() } }
}
