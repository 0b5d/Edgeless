//! What happened, in a text file beside the program. Program names only, never window titles.
use std::{fs::File, io::Write, sync::{Mutex, OnceLock}, time::Instant};
static OUT: OnceLock<(Mutex<Option<File>>, Instant)> = OnceLock::new();
pub fn start(path: &std::path::Path) { let _ = OUT.set((Mutex::new(File::create(path).ok()), Instant::now())); }
pub fn line(s: std::fmt::Arguments) {
    if let Some((f, t)) = OUT.get() {
        if let Ok(mut f) = f.lock() { if let Some(f) = f.as_mut() { let _ = write!(f, "{:9.3}  {s}\r\n", t.elapsed().as_secs_f64()); } }
    }
    if cfg!(debug_assertions) { eprintln!("{s}"); }
}
#[macro_export]
macro_rules! log { ($($a:tt)*) => { $crate::log::line(format_args!($($a)*)) } }
