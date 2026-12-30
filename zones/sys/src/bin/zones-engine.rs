//! Only the part that's always running, for the automatic checks. Takes its orders from another
//! program, one line of JSON at a time.
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() {
    use std::sync::{Arc, Mutex};
    use zones_sys::service::{self, Msg, Shared, WATCHED};
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let config = std::fs::read_to_string(dir.join("config.json")).ok().and_then(|s| zones_core::model::Config::parse(&s).ok()).unwrap_or_default();
    WATCHED.store(true, std::sync::atomic::Ordering::SeqCst);
    let shared = Arc::new(Shared { config: Mutex::new(config), status: Mutex::default(), dir });
    let line = { let s = shared.clone(); let save = move || std::fs::write(s.dir.join("config.json"), serde_json::to_string(&*s.config.lock().unwrap()).unwrap()).unwrap(); service::start(shared.clone(), move |o| if matches!(o, service::Out::Config) { save() }) };
    for l in std::io::stdin().lines().map_while(Result::ok) {
        match l.as_str() {
            "quit" => { let (tx, rx) = std::sync::mpsc::channel(); line.send(Msg::Quit(tx)); let _ = rx.recv_timeout(std::time::Duration::from_secs(3)); return; }
            l if l.starts_with("give ") => service::hand_over(l[5..].parse().unwrap()),
            l if l.starts_with("return ") => service::hand_back(l[7..].parse().unwrap()),
            l if l.starts_with("spoken ") => zones_sys::engine::spoken_for([l[7..].to_string()].into()),
            "release" => line.send(Msg::ReleaseAll),
            "status" => { let s = serde_json::to_string(&*shared.status.lock().unwrap()).unwrap(); std::fs::write(shared.dir.join("status.json"), s).unwrap(); }
            _ => { let c = zones_core::model::Config::parse(&l).expect("settings"); std::fs::write(shared.dir.join("config.json"), l).unwrap(); *shared.config.lock().unwrap() = c; line.send(Msg::Config); }
        }
    }
}
