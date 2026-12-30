//! Opens, closes and opens apps again while Edgeless runs, and looks where they end up.
//! relaunch.exe <Edgeless.exe> <data folder> <folder with player.exe and music.exe>
fn main() { unsafe {
    use std::{process::{Child, Command}, time::Duration}; use windows::{core::*, Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}; use zones_sys::win;
    let a: Vec<String> = std::env::args().collect();
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    let mut app = Command::new(&a[1]).env("APPDATA", &a[2]).arg("--tray").spawn().unwrap(); nap(5000);
    let open = |n: &str| -> (Child, isize) { let c = Command::new(format!("{}\\{n}.exe", a[3])).arg(n).spawn().unwrap(); let t: Vec<u16> = n.encode_utf16().chain([0]).collect(); for _ in 0..50 { nap(100); if let Ok(w) = FindWindowW(w!("Victim"), PCWSTR(t.as_ptr())) { return (c, w.0 as isize); } } panic!("no window") };
    let close = |mut c: Child, w: isize| { let _ = PostMessageW(Some(win::h(w)), WM_CLOSE, Default::default(), Default::default()); let _ = c.wait(); nap(2500); };
    for n in 0..3 { let (c, w) = open("player"); nap(4000); println!("player {n}: frame {} at {:?}", win::captioned(w), win::place(w)); close(c, w); }
    let failed = std::cell::Cell::new(0);
    let check = |what: &str, ok: bool| { println!("{} {what}", if ok { "ok  " } else { "FAIL" }); if !ok { failed.set(failed.get() + 1); } };
    let now = |w| (win::captioned(w), win::place(w).unwrap());
    let max = |w: isize| { let _ = PostMessageW(Some(win::h(w)), WM_SYSCOMMAND, windows::Win32::Foundation::WPARAM(SC_MAXIMIZE as usize), Default::default()); nap(2500); };
    // Pulls the slim title bar at the top of the screen to another place.
    let pull = |x: i32, to: i32| {
        for (y, t) in [(300, 400), (5, 700)] { for i in 0..8 { let _ = SetCursorPos(x + i % 2, y); nap(30); } nap(t); }
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0); nap(60);
        for i in 1..=25 { let _ = SetCursorPos(x + (to - x) * i / 25, 5 + i * 8); nap(40); }
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0); nap(1500);
    };
    // In the list, and borderless there.
    let (c, w) = open("music"); nap(3000); let fresh = now(w); println!("     new: {fresh:?}");
    check("an app from the list opens the way it likes the first time", fresh.0);
    max(w); let zoned = now(w); println!("     in a zone: {zoned:?}");
    check("maximizing puts it in a zone, borderless", !zoned.0 && zoned.1 != fresh.1); close(c, w);
    for n in 1..=2 { let (c, w) = open("music"); nap(3000); println!("     again: {:?}", now(w)); check(&format!("opened again ({n}), it's back in that zone, borderless"), now(w) == zoned); close(c, w); }
    // Edgeless itself closes and starts again in between.
    let _ = Command::new(&a[1]).env("APPDATA", &a[2]).arg("--quit").spawn().map(|mut c| c.wait());
    let _ = app.kill(); let _ = app.wait(); nap(1000);
    app = Command::new(&a[1]).env("APPDATA", &a[2]).arg("--tray").spawn().unwrap(); nap(5000);
    let (c, w) = open("music"); nap(3000); check("also after Edgeless was restarted", now(w) == zoned);
    let _ = SetWindowPos(win::h(w), None, 900, 300, 900, 600, SWP_NOZORDER | SWP_NOACTIVATE); nap(2500); println!("     moved away: {:?}", now(w)); close(c, w);
    let (c, w) = open("music"); nap(3000); println!("     after that: {:?}", now(w)); check("taken out of its zone, it opens the way it likes again", now(w) == fresh); close(c, w);
    // Borderless with and without the slim title bar.
    let bar = |w: isize| { let r = win::place(w).unwrap(); for y in [600, 3] { for i in 0..8 { let _ = SetCursorPos(r.x + 400 + i % 2, r.y + y); nap(30); } nap(700); } let b = FindWindowW(w!("ZonesBar"), None).is_ok_and(|b| IsWindowVisible(b).as_bool()); let _ = SetCursorPos(r.x + 400, r.y + 900); nap(700); b };
    for (n, want) in [("music", true), ("bare", false)] { let (c, w) = open(n); nap(2000); max(w); let ok = !win::captioned(w); let b = bar(w); check(&format!("{n}: borderless, title bar on hover {want}"), ok && b == want); close(c, w); }
    // Not in the list.
    let (c, w) = open("other"); nap(2000); let fresh = now(w); max(w); check("another app goes to a zone too", now(w).1 != fresh.1); close(c, w);
    let (c, w) = open("other"); nap(3000); check("but opens the way it likes", now(w) == fresh); close(c, w);
    // A profile that may go to any zone.
    let (c, w) = open("player"); nap(4000); let own = now(w); pull(1000, 3600); let free = now(w); check("pulled out by its title bar, it's an ordinary window anywhere", free.0 && free.1.w < 2000); max(w); let there = now(w); println!("     player {own:?} -> {there:?}");
    check("a profile with Any zone goes to a zone", !there.0 && there.1 != own.1); close(c, w);
    let (c, w) = open("player"); nap(4000); println!("     again: {:?}", now(w)); check("and opens there again", now(w) == there);
    pull(there.1.x + 600, 2500); check("pulled out again", now(w).0); close(c, w);
    let (c, w) = open("player"); nap(4000); check("and then it opens in its own area", now(w) == own); close(c, w);
    let _ = app.kill(); let _ = app.wait();
    println!("{} failed", failed.get());
} }
