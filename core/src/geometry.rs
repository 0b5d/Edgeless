//! Where a window goes. All numbers are real pixels on the whole desktop.
use crate::model::{Fit, Offsets, Rect};

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect { Rect { x, y, w, h } }
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn overlap(&self, o: &Rect) -> i64 {
        let w = (self.right().min(o.right()) - self.x.max(o.x)).max(0) as i64;
        let h = (self.bottom().min(o.bottom()) - self.y.max(o.y)).max(0) as i64;
        w * h
    }
    /// The same place, give or take `by` pixels on every edge.
    pub fn near(&self, o: &Rect, by: i32) -> bool {
        [(self.x, o.x), (self.y, o.y), (self.right(), o.right()), (self.bottom(), o.bottom())].iter().all(|(a, b)| (a - b).abs() <= by)
    }
}

/// Smaller than this and a window can't be found again.
const LEAST: i32 = 64;

/// `client` is the size of the picture inside the window before anything was changed.
pub fn target(area: Rect, o: &Offsets, fit: Fit, client: (i32, i32)) -> Rect {
    // Each number moves one edge: right or down when positive.
    let (l, t) = (area.x + o.left, area.y + o.top);
    let (r, b) = (area.right() + o.right, area.bottom() + o.bottom);
    let a = Rect::new(l, t, (r - l).max(LEAST), (b - t).max(LEAST));
    let (cw, ch) = client;
    if fit == Fit::Fill || cw <= 0 || ch <= 0 { return a; }
    let (w, h) = match fit {
        Fit::Client => (cw, ch),
        _ => {
            let k = (a.w as f64 / cw as f64).min(a.h as f64 / ch as f64);
            ((cw as f64 * k).round() as i32, (ch as f64 * k).round() as i32)
        }
    };
    Rect::new(a.x + (a.w - w) / 2, a.y + (a.h - h) / 2, w.max(LEAST), h.max(LEAST))
}

/// What's left of a picture after cutting its sides. Never less than a sliver, however much is cut.
pub fn cropped(r: Rect, c: &Offsets) -> Rect {
    let side = |len: i32, a: i32, b: i32| {
        let least = LEAST.min(len.max(1));
        let a = a.clamp(0, len - least);
        (a, (len - a - b.max(0)).max(least))
    };
    let ((l, w), (t, h)) = (side(r.w, c.left, c.right), side(r.h, c.top, c.bottom));
    Rect::new(r.x + l, r.y + t, w, h)
}
/// Where a cropped picture goes. The uncropped one sets the frame, and cropping never makes it
/// bigger than that. `gap`: what's cut off stays empty. Otherwise the rest grows into it, as far as
/// `fit` lets it.
pub fn target_cropped(area: Rect, o: &Offsets, fit: Fit, picture: (i32, i32), crop: &Offsets, gap: bool) -> Rect {
    let frame = target(area, o, fit, picture);
    let whole = Rect::new(0, 0, picture.0, picture.1);
    if picture.0 <= 0 || picture.1 <= 0 { return frame; }
    let c = cropped(whole, crop);
    if c == whole { return frame; }
    if gap {
        let ((x, y), (r, b)) = (onto((c.x, c.y), &whole, &frame), onto((c.right(), c.bottom()), &whole, &frame));
        return Rect::new(x, y, (r - x).max(1), (b - y).max(1));
    }
    if fit == Fit::Fill { frame } else { target(frame, &Offsets::default(), fit, (c.w, c.h)) }
}
/// A spot on the real picture, moved to where the copy shows it.
pub fn onto(p: (i32, i32), from: &Rect, to: &Rect) -> (i32, i32) {
    let at = |v: i32, f: i32, fl: i32, t: i32, tl: i32| t + ((v - f) as f64 * tl as f64 / fl.max(1) as f64).round() as i32;
    (at(p.0, from.x, from.w, to.x, to.w), at(p.1, from.y, from.h, to.y, to.h))
}
/// Where a window of this size sits in the middle of `area`.
pub fn middle(area: &Rect, w: i32, h: i32) -> Rect { Rect::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h) }

/// The screen most of `r` is on.
pub fn screen_of<'a>(screens: &'a [crate::model::Screen], r: &Rect) -> Option<&'a crate::model::Screen> {
    screens.iter().filter(|s| s.rect.overlap(r) > 0).max_by_key(|s| s.rect.overlap(r))
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIDE: Rect = Rect::new(0, 0, 3840, 1440);
    #[test]
    fn fits() {
        let none = Offsets::default();
        assert_eq!(target(WIDE, &none, Fit::Fill, (1920, 1080)), WIDE);
        assert_eq!(target(WIDE, &none, Fit::Aspect, (1920, 1080)), Rect::new(640, 0, 2560, 1440));
        assert_eq!(target(WIDE, &none, Fit::Client, (1920, 1080)), Rect::new(960, 180, 1920, 1080));
        assert_eq!(target(Rect::new(3840, 0, 1920, 1440), &none, Fit::Aspect, (1920, 1080)), Rect::new(3840, 180, 1920, 1080));
        assert_eq!(target(WIDE, &none, Fit::Aspect, (0, 0)), WIDE, "nothing to go by");
    }
    #[test]
    fn cropping_and_pointing() {
        let r = Rect::new(100, 50, 1920, 1080);
        assert_eq!(cropped(r, &Offsets::default()), r);
        let c = cropped(r, &Offsets { left: 10, top: 40, right: 30, bottom: 0 });
        assert_eq!(c, Rect::new(110, 90, 1880, 1040));
        assert_eq!(cropped(r, &Offsets { left: 5000, top: 0, right: 5000, bottom: 1070 }), Rect::new(1956, 50, 64, 64));
        let to = Rect::new(1280, 0, 2560, 1440);
        assert_eq!((onto((110, 90), &c, &to), onto((1990, 1130), &c, &to), onto((1050, 610), &c, &to)), ((1280, 0), (3840, 1440), (2560, 720)));
        assert_eq!(middle(&to, 1936, 1119), Rect::new(1592, 160, 1936, 1119));
    }
    #[test]
    fn cropping_never_grows_past_the_frame() {
        let (none, crop) = (Offsets::default(), Offsets { left: 0, top: 0, right: 10, bottom: 200 });
        let t = |area, fit, gap| target_cropped(area, &none, fit, (1920, 1080), &crop, gap);
        // Cropping on a very wide screen must not make the picture grow.
        assert_eq!(t(WIDE, Fit::Aspect, false), Rect::new(640, 130, 2560, 1179));
        assert_eq!(t(WIDE, Fit::Aspect, true), Rect::new(640, 0, 2547, 1173));
        let mid = Rect::new(1280, 0, 2560, 1440);
        assert_eq!(t(mid, Fit::Fill, false), mid, "stretches into the area, exactly");
        assert_eq!(t(mid, Fit::Fill, true), Rect::new(1280, 0, 2547, 1173));
        assert_eq!(t(mid, Fit::Client, false), Rect::new(1605, 280, 1910, 880));
        assert_eq!(t(mid, Fit::Client, true), Rect::new(1600, 180, 1910, 880), "right where it was");
        for fit in [Fit::Fill, Fit::Aspect, Fit::Client] { for gap in [true, false] { for n in [0, 1, 50, 400, 5000] {
            let f = target(mid, &none, fit, (1920, 1080));
            let r = target_cropped(mid, &none, fit, (1920, 1080), &Offsets { left: n, top: n / 3, right: 0, bottom: n }, gap);
            assert!(r.x >= f.x && r.y >= f.y && r.right() <= f.right() && r.bottom() <= f.bottom(), "{fit:?} {gap} {n}: {r:?} in {f:?}");
        }}}
    }
    #[test]
    fn offsets_move_one_edge_each() {
        let o = Offsets { left: 10, top: -5, right: 0, bottom: 7 };
        assert_eq!(target(Rect::new(100, 100, 800, 600), &o, Fit::Fill, (1, 1)), Rect::new(110, 95, 790, 612));
        let o = Offsets { left: 900, ..Default::default() };
        assert_eq!(target(Rect::new(0, 0, 800, 600), &o, Fit::Fill, (1, 1)).w, LEAST, "never inside out");
    }
}
