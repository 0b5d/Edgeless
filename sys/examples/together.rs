//! Runs the whole program and checks that borderless profiles and zones leave each other's windows alone.
//! together.exe <edgeless.exe> <an empty folder>
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() { t::run() }
#[cfg(windows)]
mod t {
    use edgeless_core::model::*;
    use std::{process::Command, time::{Duration, Instant}};
    use windows::{core::{w, HSTRING}, Win32::{Foundation::*, Graphics::Gdi::*, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};
    use zones_sys::win::{self, Id};
    use std::cell::Cell;
    thread_local! { /** What the app says is its smallest width. */ static LEAST: Cell<i32> = const { Cell::new(0) }; /** What it is without saying so. */ static STUBBORN: Cell<i32> = const { Cell::new(0) }; /** Gets a size of its own when it's dragged. */ static SIDE: Cell<isize> = const { Cell::new(0) }; }
    unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
        let r = DefWindowProcW(h, m, a, l);
        if m == WM_GETMINMAXINFO && LEAST.get() > 0 { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize.x = LEAST.get(); }
        if m == WM_WINDOWPOSCHANGING && STUBBORN.get() > 0 { let p = &mut *(l.0 as *mut WINDOWPOS); if !p.flags.contains(SWP_NOSIZE) { p.cx = p.cx.max(STUBBORN.get()); } }
        // In the middle of its drag, as Windows does it: another size, still under the mouse.
        if m == WM_WINDOWPOSCHANGING && SIDE.get() == h.0 as isize { let p = &mut *(l.0 as *mut WINDOWPOS); let mut c = POINT::default(); let _ = GetCursorPos(&mut c); if c.y > 30 && c.y < 1300 { p.flags &= !SWP_NOSIZE; (p.x, p.y, p.cx, p.cy) = (c.x - 400, c.y - 12, 900, 600); } }
        r
    }
    fn wait(ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end { unsafe { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } } std::thread::sleep(Duration::from_millis(5)); }
    }
    fn window(title: &str, x: i32, y: i32) -> Id { unsafe {
        let h = CreateWindowExW(Default::default(), w!("Together"), &HSTRING::from(title), WS_OVERLAPPEDWINDOW, x, y, 900, 600, None, None, None, None).unwrap();
        let _ = ShowWindow(h, SW_SHOW); let _ = SetForegroundWindow(h);
        h.0 as isize
    } }
    pub fn run() {
        let (exe, dir) = (std::env::args().nth(1).unwrap(), std::path::PathBuf::from(std::env::args().nth(2).unwrap()));
        let (kept, old) = (dir.join("Edgeless").join("config.json"), dir.join("Zones").join("config.json"));
        let mut bad = 0;
        macro_rules! check { ($n:expr, $ok:expr, $($x:tt)*) => { if $ok { println!("ok   {}", $n) } else { bad += 1; println!("FAIL {}  <- {}", $n, format!($($x)*)) } } }
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("Together"), hbrBackground: GetSysColorBrush(COLOR_WINDOW), ..Default::default() });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(old.parent().unwrap()).unwrap();
            std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
            // As Zones 1.0 kept it, and settings from an Edgeless without zones.
            let area = Rect::new(320, 40, 640, 480);
            let mine = zones_core::model::Layout { id: "mine".into(), name: "Mine".into(), w: 5120, h: 1440, zones: vec![zones_core::model::Zone { x: 0., y: 0., w: 0.5, h: 1., lock: None }, zones_core::model::Zone { x: 0.5, y: 0., w: 0.5, h: 1., lock: None }], ..Default::default() };
            let was = zones_core::model::Config { layouts: vec![mine], ..Default::default() };
            std::fs::write(&old, serde_json::to_string(&was).unwrap()).unwrap();
            let c = Config { profiles: vec![Profile { id: "g".into(), name: "Game".into(), matching: Match { by: By::Title, text: "Game".into() }, size: Size::Area { rect: area }, ..Default::default() }], settings: Settings { open_in_tray: true, offer: false, tell_updates: false, ..Default::default() }, ..Default::default() };
            let mut v = serde_json::to_value(&c).unwrap(); v.as_object_mut().unwrap().remove("zones");
            std::fs::write(&kept, v.to_string()).unwrap();
            let read = || Config::parse(&std::fs::read_to_string(&kept).unwrap()).unwrap();
            let start = || { let c = Command::new(&exe).arg("--hidden").env("APPDATA", &dir).spawn().unwrap(); wait(7000); c };
            let quit = |c: &mut std::process::Child| { let mut r = 0usize; if let Ok(h) = FindWindowW(w!("EdgelessHidden"), None) { SendMessageTimeoutW(h, WM_APP + 3, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3000, Some(&mut r)); } for _ in 0..80 { if c.try_wait().ok().flatten().is_some() { return true; } wait(100); } let _ = c.kill(); false };
            let max = |w: Id| { let _ = ShowWindow(win::h(w), SW_MAXIMIZE); wait(900); };

            let mut app = start();
            let c = read();
            check!("layouts of the Zones app came along, switched off", c.zones.layouts.iter().any(|l| l.id == "mine") && !c.zones.on && c.profiles.len() == 1, "{:?}", c.zones);
            check!("and the screen uses one", c.zones.screens.values().all(|l| l == "mine"), "{:?}", c.zones.screens);
            let n = window("Notes", 300, 200); wait(2500);
            max(n);
            check!("off: maximizing is untouched", win::zoomed(n), "{:?}", win::place(n));
            let _ = ShowWindow(win::h(n), SW_RESTORE);
            check!("it quits", quit(&mut app), "");

            let mut c = read(); c.zones.on = true;
            std::fs::write(&kept, serde_json::to_string(&c).unwrap()).unwrap();
            app = start();
            let left = Rect::new(0, 0, 2560, 1440);
            let at = |w: Id| win::seen(w).map(|r| Rect::new(r.x, r.y, r.w, r.h)).unwrap_or_default();
            let near = |a: Rect, b: Rect| (a.x - b.x).abs() < 3 && (a.y - b.y).abs() < 3 && (a.w - b.w).abs() < 3 && (a.h - b.h).abs() < 3;
            max(n);
            check!("on: it fills its zone", near(at(n), left) && !win::zoomed(n), "{:?}", at(n));
            let g = window("Game", 2000, 300); wait(4500);
            check!("a game with a profile goes borderless in its area", near(at(g), area) && !win::captioned(g), "{:?} {:x}", at(g), win::style(g));
            let _ = SetForegroundWindow(win::h(g)); wait(1500);
            check!("and stays there with zones on", near(at(g), area), "{:?}", at(g));
            check!("the other window is still in its zone", near(at(n), left), "{:?}", at(n));
            // The shortcut on a window that's in a zone, and once more. Wine has no real keyboard, so this is what Windows would send.
            let press = || { let _ = PostMessageW(FindWindowW(w!("EdgelessHidden"), None).ok(), WM_HOTKEY, WPARAM(1), LPARAM(0)); wait(1500); };
            let _ = SetForegroundWindow(win::h(n)); wait(800);
            press();
            check!("the shortcut takes a window over from its zone", !win::captioned(n) && at(n).w == 5120, "{:?} {:x}", at(n), win::style(n));
            wait(1500);
            check!("without a fight", !win::captioned(n) && at(n).w == 5120, "{:?}", at(n));
            press();
            check!("and gives it back with its frame", win::captioned(n) && at(n).w < 2600, "{:?} {:x}", at(n), win::style(n));
            let _ = ShowWindow(win::h(n), SW_RESTORE); wait(300); max(n);
            check!("after that it fills zones again", near(at(n), left), "{:?}", at(n));
            max(n);
            check!("and still knows its size from before", near(win::place(n).map(|r| Rect::new(r.x, r.y, r.w, r.h)).unwrap(), Rect::new(300, 200, 900, 600)), "{:?}", win::place(n));
            // A game that uses a zone, also when that changes.
            let _ = DestroyWindow(win::h(g)); let _ = quit(&mut app);
            let mut c = read(); let screen = c.zones.screens.keys().next().unwrap().clone();
            c.profiles[0].size = Size::Zone { layout: "mine".into(), zone: 1, screen };
            std::fs::write(&kept, serde_json::to_string(&c).unwrap()).unwrap();
            app = start();
            let g = window("Game", 300, 300); wait(4500);
            check!("a game goes borderless into its zone", near(at(g), Rect::new(2560, 0, 2560, 1440)) && !win::captioned(g), "{:?} {:x}", at(g), win::style(g));
            let _ = SetForegroundWindow(win::h(g)); wait(300); press();
            check!("and back to its own size", win::captioned(g) && near(at(g), Rect::new(300, 300, 900, 600)), "{:?}", at(g));
            let _ = DestroyWindow(win::h(g)); let _ = quit(&mut app);
            // The slim title bar over a borderless profile, with zones off and on.
            for zones in [false, true] {
                let name = if zones { "zones on" } else { "zones off" };
                let mouse = |x: i32, y: i32| for i in 0..8 { let _ = SetCursorPos(x + i % 2, y); wait(30); };
                let bar = || FindWindowW(w!("ZonesBar"), None).ok().filter(|b| IsWindowVisible(*b).as_bool()).and_then(|b| win::place(b.0 as isize));
                let setup = |on: bool| { let mut c = read(); c.zones.on = zones; c.profiles[0].size = Size::Area { rect: area }; c.profiles[0].title_bar = on; std::fs::write(&kept, serde_json::to_string(&c).unwrap()).unwrap(); };
                setup(false);
                app = start();
                let g = window("Game", 300, 700); wait(4500);
                mouse(500, 45); wait(700);
                check!(format!("{name}: no slim title bar unless it's asked for"), !win::captioned(g) && bar().is_none(), "{:?}", bar());
                let _ = DestroyWindow(win::h(g)); let _ = quit(&mut app);
                setup(true);
                app = start();
                let g = window("Game", 300, 700); wait(4500);
                mouse(500, 300); wait(300);
                check!(format!("{name}: borderless, no bar while the mouse is away"), !win::captioned(g) && bar().is_none(), "{:?}", bar());
                mouse(500, 45); wait(600);
                check!(format!("{name}: the bar slides over it"), bar().is_some_and(|b| (b.x, b.y, b.w) == (320, 40, 640)), "{:?}", bar());
                let click = |down: bool| { mouse_event(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0, 0, 0, 0); wait(70); };
                mouse(960 - 46 - 20, 55); click(true); click(false); wait(1200);
                check!(format!("{name}: its button gives the frame back"), win::captioned(g) && near(at(g), Rect::new(300, 700, 900, 600)), "{:?}", at(g));
                wait(2500);
                check!(format!("{name}: and it stays that way"), win::captioned(g) && near(at(g), Rect::new(300, 700, 900, 600)), "{:?}", at(g));
                max(g); wait(800);
                check!(format!("{name}: maximizing makes it borderless again"), !win::captioned(g) && near(at(g), area), "{:?} {:x}", at(g), win::style(g));
                let pull = |esc: bool| {
                    mouse(500, 300); wait(400); mouse(500, 45); wait(600);
                    let t = std::thread::spawn(move || {
                        let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
                        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0); nap(60);
                        for i in 1..=25 { let _ = SetCursorPos(500 + i * 30, 45 + i * 12); nap(40); }
                        if esc { keybd_event(VK_ESCAPE.0 as u8, 0, Default::default(), 0); nap(120); keybd_event(VK_ESCAPE.0 as u8, 0, KEYEVENTF_KEYUP, 0); nap(300); }
                        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0); nap(300);
                    });
                    while !t.is_finished() { wait(20); }
                    wait(1200);
                };
                pull(true);
                check!(format!("{name}: Escape while dragging puts it back"), !win::captioned(g) && near(at(g), area), "{:?} {:x}", at(g), win::style(g));
                pull(false);
                let r = at(g);
                check!(format!("{name}: dragging the bar takes it out"), win::captioned(g) && (r.w - 900).abs() < 3 && (r.x..r.x + r.w).contains(&1250) && (r.y..r.y + r.h).contains(&350), "{r:?}");
                max(g); wait(800);
                check!(format!("{name}: and maximizing brings it back"), !win::captioned(g) && near(at(g), area), "{:?}", at(g));
                let _ = SetForegroundWindow(win::h(g)); wait(300); press();
                check!(format!("{name}: the shortcut then gives it its last place"), win::captioned(g) && near(at(g), r), "{:?} {r:?}", at(g));
                if !zones { let _ = DestroyWindow(win::h(g)); let _ = quit(&mut app); }
            }
            // A profile whose window can be put in any zone.
            let _ = DestroyWindow(win::h(g)); let _ = quit(&mut app);
            let mut c = read();
            c.zones.on = true; c.zones.settings.zone_click = zones_core::model::ZoneClick { on: true, button: zones_core::model::Button::Middle };
            (c.profiles[0].in_zones, c.profiles[0].title_bar, c.profiles[0].on_top) = (true, true, true);
            std::fs::write(&kept, serde_json::to_string(&c).unwrap()).unwrap();
            app = start();
            let g = window("Game", 300, 700); wait(4500);
            let right = Rect::new(2560, 0, 2560, 1440);
            let top = |w: Id| win::ex(w) & WS_EX_TOPMOST.0 != 0;
            check!("a roaming profile starts in its own area", !win::captioned(g) && near(at(g), area) && top(g), "{:?}", at(g));
            let mouse = |x: i32, y: i32| for i in 0..8 { let _ = SetCursorPos(x + i % 2, y); wait(30); };
            // Pulls the slim title bar from one place to another, and does something before letting go.
            static NATIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            let pull = |x: i32, y: i32, to: i32, what: u8| {
                mouse(x, y + 300); wait(400); mouse(x, y + 5); wait(600);
                let t = std::thread::spawn(move || {
                    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
                    let key = |k: VIRTUAL_KEY, up: bool| { keybd_event(k.0 as u8, 0, if up { KEYEVENTF_KEYUP } else { Default::default() }, 0); nap(100); };
                    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0); nap(60);
                    for i in 1..=25 { let _ = SetCursorPos(x + (to - x) * i / 25, y + 5 + i * 8); nap(40); }
                    NATIVE.store(win::moving() == Some(g), std::sync::atomic::Ordering::SeqCst);
                    if what == 1 { mouse_event(MOUSEEVENTF_MIDDLEDOWN, 0, 0, 0, 0); nap(120); mouse_event(MOUSEEVENTF_MIDDLEUP, 0, 0, 0, 0); nap(300); }
                    if what == 2 { key(VK_ESCAPE, false); key(VK_ESCAPE, true); nap(200); }
                    if what == 3 { key(VK_SHIFT, false); for i in 0..6 { let _ = SetCursorPos(to + i * 4, y + 210); nap(40); } }
                    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0); nap(200);
                    if what == 3 { key(VK_SHIFT, true); }
                });
                while !t.is_finished() { wait(20); }
                wait(1200);
            };
            pull(500, 40, 3600, 1);
            check!("dragged with the zone button: borderless in that zone, with its settings", !win::captioned(g) && near(at(g), right) && top(g), "{:?} {:x}", at(g), win::style(g));
            wait(2500);
            check!("Windows itself did the dragging", NATIVE.load(std::sync::atomic::Ordering::SeqCst), "");
            check!("and it stays there", near(at(g), right), "{:?}", at(g));
            pull(3600, 0, 1500, 2);
            check!("Escape brings it back to that zone, not to its own area", !win::captioned(g) && near(at(g), right), "{:?}", at(g));
            pull(3600, 0, 1500, 3);
            check!("Shift and drag onto another zone", !win::captioned(g) && near(at(g), left) && top(g), "{:?}", at(g));
            pull(1000, 0, 3700, 0);
            let r = at(g);
            check!("let go outside: an ordinary window", win::captioned(g) && (r.w - 900).abs() < 3 && !top(g), "{r:?}");
            if std::env::var("SNAP").is_ok() {
                // As if Windows had put it at the side of the screen.
                let bar = || FindWindowW(w!("ZonesBar"), None).ok().filter(|b| IsWindowVisible(*b).as_bool()).and_then(|b| win::place(b.0 as isize));
                let side = Rect::new(0, 100, 1700, 1200);
                let _ = SetWindowPos(win::h(g), None, side.x, side.y, side.w, side.h, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = SetPropW(win::h(g), w!("EdgelessSnapped"), Some(HANDLE(1 as _))); wait(1500);
                let _ = RemovePropW(win::h(g), w!("EdgelessSnapped"));
                check!("snapped by Windows: borderless right there", !win::captioned(g) && near(at(g), side) && top(g), "{:?}", at(g));
                mouse(900, 600); wait(400); mouse(900, 105); wait(600);
                check!("with its slim title bar", bar().is_some_and(|b| (b.x, b.y, b.w) == (0, 100, 1700)), "{:?}", bar());
                pull(900, 100, 3700, 0);
                let n = at(g);
                check!("and pulled out it has its own size again", win::captioned(g) && (n.w - r.w).abs() < 3 && (n.h - r.h).abs() < 3, "{n:?}");
            }
            let r = at(g);
            max(g); wait(800);
            check!("maximizing it fills the closest zone, borderless", !win::captioned(g) && near(at(g), right) && top(g), "{:?}", at(g));
            let _ = quit(&mut app); app = start();
            check!("still there after Edgeless restarts", !win::captioned(g) && near(at(g), right), "{:?}", at(g));
            // Choosing another zone with the shortcut, for the borderless window in front.
            let (left, right) = (Rect::new(0, 0, 2560, 1440), right);
            let pick = || FindWindowW(w!("ZonesPick"), None).ok().is_some_and(|p| IsWindowVisible(p).as_bool());
            let panes = || { let mut n = 0; let mut at = None; while let Ok(p) = FindWindowExW(None, at, w!("ZonesOverlay"), None) { n += 1; at = Some(p); } n };
            let combo = || { let r = at(win::front()); mouse(r.x + r.w / 2, r.y + r.h / 2); wait(100); keybd_event(VK_LWIN.0 as u8, 0, Default::default(), 0); keybd_event(VK_CONTROL.0 as u8, 0, Default::default(), 0); wait(200); mouse_event(MOUSEEVENTF_MIDDLEDOWN, 0, 0, 0, 0); wait(200); mouse_event(MOUSEEVENTF_MIDDLEUP, 0, 0, 0, 0); wait(40); keybd_event(VK_CONTROL.0 as u8, 0, KEYEVENTF_KEYUP, 0); keybd_event(VK_LWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0); wait(600); };
            let key = |k: u16| { keybd_event(k as u8, 0, Default::default(), 0); wait(60); keybd_event(k as u8, 0, KEYEVENTF_KEYUP, 0); wait(150); };
            let click = || { mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0); wait(80); mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0); wait(1200); };
            let _ = SetForegroundWindow(win::h(g)); mouse(1000, 700); wait(300);
            let f = win::front(); combo();
            check!("the shortcut shows the zones to choose from", pick() && panes() == 2 && win::front() != g, "{} {} front {f} {}", pick(), panes(), g);
            mouse(1000, 700); wait(200); click();
            check!("a click on one moves it there, with its settings", !pick() && panes() == 0 && near(at(g), left) && !win::captioned(g) && top(g), "{:?}", at(g));
            check!("and it's in front again", win::front() == g, "{} {g}", win::front());
            wait(2000); check!("and it stays", near(at(g), left), "{:?}", at(g));
            combo(); let shown = pick(); key(VK_ESCAPE.0);
            check!("Escape leaves it where it is", shown && !pick() && panes() == 0 && near(at(g), left) && win::front() == g, "{:?}", at(g));
            combo(); key(0x32); key(VK_RETURN.0); wait(1000);
            check!("by its number and Enter", !pick() && near(at(g), right), "{:?}", at(g));
            combo(); let once = pick(); combo();
            check!("the shortcut again closes it", once && !pick() && near(at(g), right), "{:?}", at(g));
            let other = window("Plain", 400, 300); let _ = SetForegroundWindow(win::h(other)); wait(400); combo();
            check!("not for a window that isn't borderless", !pick() && panes() == 0, "{}", pick());
            let _ = DestroyWindow(win::h(other)); let _ = SetForegroundWindow(win::h(g)); wait(300);
            LEAST.set(3000); combo(); mouse(1000, 700); wait(200); click();
            check!("too small for what the app says: can't be chosen", pick() && near(at(g), right), "{:?}", at(g));
            key(VK_ESCAPE.0); LEAST.set(0);
            // Says nothing beforehand, and then doesn't get smaller.
            STUBBORN.set(2900); combo(); let shown = pick(); mouse(1000, 700); wait(200); click(); wait(2500); STUBBORN.set(0); wait(1500);
            check!("an app that won't fit goes back to where it was", shown && near(at(g), right) && at(g).x > 2000, "{:?}", at(g));
            // Windows gives a window it had put at the side its own size back when it's dragged.
            let n = window("Side", 100, 100); let _ = SetWindowPos(win::h(n), None, 0, 0, 1700, 1440, SWP_NOZORDER); wait(500);
            SIDE.set(n); let _ = SetForegroundWindow(win::h(n)); mouse(800, 12); wait(200);
            let t = std::thread::spawn(|| {
                let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0); nap(80);
                for i in 1..=20 { let _ = SetCursorPos(800 + i * 110, 12 + i * 15); nap(40); }
                keybd_event(VK_SHIFT.0 as u8, 0, Default::default(), 0); nap(150);
                for i in 1..=5 { let _ = SetCursorPos(3000 + i * 5, 320); nap(40); }
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0); nap(250); keybd_event(VK_SHIFT.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            });
            while !t.is_finished() { wait(20); }
            wait(1000); SIDE.set(0);
            check!("Shift and drag works for a window Windows had put at the side", near(at(n), right), "{:?}", at(n));
            let _ = DestroyWindow(win::h(n)); wait(300);
            let _ = SetForegroundWindow(win::h(g)); wait(300); press();
            check!("the shortcut gives it its old size", win::captioned(g) && near(at(g), r), "{:?} {r:?}", at(g));
            press();
            check!("and once more its own area", !win::captioned(g) && near(at(g), area), "{:?}", at(g));
            check!("quits with both parts running", quit(&mut app), "");
            check!("zones are kept with the other settings", read().zones.on && read().profiles.len() == 1, "");
            println!("{bad} failed");
        }
    }
}
