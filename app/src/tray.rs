//! The icon next to the clock, and its menu.
use crate::{keep, quit_now, show, App};
use edgeless_core::model::Config;
use std::sync::{mpsc::{channel, Sender}, Mutex, OnceLock};
use tauri::{menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}, AppHandle, Emitter, Manager, Wry};
use zones_core::model::{Keys, Layout, Mode, Profile};
use zones_sys::{service::Msg, win::Program};

/// A screen's id and name, and its layouts: id, name, in use.
type Choices = (String, String, Vec<(String, String, bool)>);
/// What the menu says, so it's only built again when that changed.
#[derive(Clone, PartialEq, Default)]
struct Shown { auto: bool, zones: bool, screens: Vec<Choices>, app: Option<(Program, (Mode, bool))> }

fn now(app: &App) -> Shown {
    let c = app.shared.config.lock().unwrap().clone();
    let (z, s) = (&c.zones, app.zones.shared.status.lock().unwrap().clone());
    if !z.on { return Shown { auto: c.settings.auto, ..Default::default() }; }
    let label = |l: &Layout| if l.key > 0 && z.settings.keys.on { format!("{}\t{}", l.name, keys(&z.settings.keys, l.key)) } else { l.name.clone() };
    let screens = if z.as_one {
        vec![(String::new(), "All screens".into(), z.layouts.iter().filter(|l| l.across && !l.hidden).map(|l| (l.id.clone(), label(l), l.id == z.across)).collect())]
    } else {
        s.screens.iter().map(|m| {
            let on = z.screens.get(&m.id);
            (m.id.clone(), m.name.clone(), z.layouts.iter().filter(|l| Some(&l.id) == on || !l.across && !l.hidden && l.suits(m.full.w, m.full.h)).map(|l| (l.id.clone(), label(l), Some(&l.id) == on)).collect())
        }).collect()
    };
    let last = s.last.map(|p| { let mode = (z.look(&p.exe).mode, z.look(&p.exe).bar); let name = z.app(&p.exe).map(|a| a.name.clone()).unwrap_or(p.name.clone()); (Program { name, ..p }, mode) });
    Shown { auto: c.settings.auto, zones: true, screens, app: last }
}
fn keys(k: &Keys, n: u8) -> String { [(k.win, "Win"), (k.ctrl, "Ctrl"), (k.alt, "Alt"), (k.shift, "Shift")].iter().filter(|x| x.0).map(|x| format!("{}+", x.1)).collect::<String>() + &n.to_string() }
/// A single & would underline the next letter.
fn plain(s: &str) -> String { s.replace('&', "&&") }

fn menu(h: &AppHandle, s: &Shown) -> tauri::Result<Menu<Wry>> {
    let m = Menu::new(h)?;
    let line = || PredefinedMenuItem::separator(h);
    m.append(&MenuItem::with_id(h, "open", "Open Edgeless", true, None::<&str>)?)?;
    m.append(&CheckMenuItem::with_id(h, "auto", "Apply profiles automatically", true, s.auto, None::<&str>)?)?;
    m.append(&line()?)?;
    m.append(&CheckMenuItem::with_id(h, "zones", "Use zones", true, s.zones, None::<&str>)?)?;
    if s.zones {
        let layouts = |id: &str, l: &[(String, String, bool)]| l.iter().map(|(l, name, on)| CheckMenuItem::with_id(h, format!("use|{id}|{l}"), plain(name), true, *on, None::<&str>)).collect::<tauri::Result<Vec<_>>>();
        for (id, name, l) in &s.screens {
            let items = layouts(id, l)?;
            let title = if s.screens.len() == 1 { "Layout".to_string() } else { format!("Layout on {}", plain(name)) };
            m.append(&Submenu::with_items(h, title, true, &items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect::<Vec<_>>())?)?;
        }
        if let Some((Program { exe, name, .. }, mode)) = &s.app {
            let items = [(Mode::Default, false, "default", "Keep its title bar"), (Mode::Borderless, false, "borderless", "Borderless"), (Mode::Borderless, true, "bar", "Borderless + title on hover"), (Mode::Alone, false, "alone", "Leave it alone")].into_iter()
                .map(|(m, bar, id, text)| CheckMenuItem::with_id(h, format!("mode|{id}|{exe}"), text, true, m == mode.0 && (m != Mode::Borderless || bar == mode.1), None::<&str>)).collect::<tauri::Result<Vec<_>>>()?;
            m.append(&Submenu::with_items(h, format!("{} in a zone", plain(name)), true, &items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect::<Vec<_>>())?)?;
        }
        m.append(&MenuItem::with_id(h, "flash", "Show the zones", true, None::<&str>)?)?;
        m.append(&MenuItem::with_id(h, "out", "Take all windows out of their zones", true, None::<&str>)?)?;
    }
    m.append(&line()?)?;
    m.append(&MenuItem::with_id(h, "quit", "Quit", true, None::<&str>)?)?;
    Ok(m)
}

/// Building a menu waits for the main thread, so it's done on a thread of its own.
static ASK: OnceLock<Mutex<Sender<()>>> = OnceLock::new();
pub fn refresh() { if let Some(t) = ASK.get() { let _ = t.lock().unwrap().send(()); } }

pub fn create(app: &tauri::App) -> tauri::Result<()> {
    let h = app.handle().clone();
    let first = now(&h.state::<App>());
    TrayIconBuilder::with_id("tray").icon(app.default_window_icon().unwrap().clone()).tooltip("Edgeless").menu(&menu(&h, &first)?).show_menu_on_left_click(false)
        .on_menu_event(|h, e| {
            let app = h.state::<App>();
            let change = |f: &dyn Fn(&mut Config)| { let mut c = app.shared.config.lock().unwrap().clone(); f(&mut c); if let Ok(c) = keep(&app, h, c, false) { let _ = h.emit("config", c); } };
            let id = e.id.as_ref().to_string();
            match id.splitn(3, '|').collect::<Vec<_>>().as_slice() {
                ["open"] => show(h),
                ["auto"] => change(&|c| c.settings.auto = !c.settings.auto),
                ["zones"] => change(&|c| c.zones.on = !c.zones.on),
                ["use", "", l] => change(&|c| c.zones.across = l.to_string()),
                ["use", s, l] => change(&|c| { c.zones.screens.insert(s.to_string(), l.to_string()); }),
                ["mode", m, exe] => {
                    let mode = match *m { "borderless" | "bar" => Mode::Borderless, "alone" => Mode::Alone, _ => Mode::Default };
                    let (name, path) = app.zones.shared.status.lock().unwrap().last.clone().filter(|p| p.exe == *exe).map(|p| (p.name, p.path)).unwrap_or_default();
                    change(&|c| {
                        let z = &mut c.zones;
                        let base = z.settings.base.clone();
                        let at = z.apps.iter().position(|a| a.exe == *exe).unwrap_or_else(|| { z.apps.push(Profile { exe: exe.to_string(), name: name.clone(), path: path.clone(), look: base, ..Default::default() }); z.apps.len() - 1 });
                        z.apps[at].look.mode = mode;
                        if mode == Mode::Borderless { z.apps[at].look.bar = *m == "bar"; }
                    });
                }
                ["flash"] => app.zones.send(Msg::Flash(None)),
                ["out"] => app.zones.send(Msg::ReleaseAll),
                ["quit"] => quit_now(h),
                _ => {}
            }
        })
        .on_tray_icon_event(|t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show(t.app_handle()); })
        .build(app)?;
    let (tx, rx) = channel();
    let _ = ASK.set(Mutex::new(tx));
    std::thread::spawn(move || {
        let mut last = first;
        while rx.recv().is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(60));
            while rx.try_recv().is_ok() {}
            let new = now(&h.state::<App>());
            if new == last { continue; }
            if let (Ok(m), Some(t)) = (menu(&h, &new), h.tray_by_id("tray")) { let _ = t.set_menu(Some(m)); }
            last = new;
        }
    });
    Ok(())
}
