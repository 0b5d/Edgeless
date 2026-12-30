//! Draws a few zones into files, to look at them.
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() {
    use zones_core::Rect;
    use zones_sys::overlay;
    overlay::register();
    let t = std::time::Instant::now();
    overlay::sizes(true);
    overlay::show(&[Rect::new(0, 0, 840, 1440), Rect::new(840, 0, 3440, 1440), Rect::new(4280, 0, 420, 300)], Some(1), 0xe6b86d, None, None);
    println!("drawn in {:?}", t.elapsed());
}
