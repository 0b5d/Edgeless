//! Where the pointer goes with a clone.
//!
//! While a cloned game is in use the real pointer is over its real window, out of sight, and a
//! picture of it is drawn on the copy ("in"). Everywhere else it's just itself ("out"): beside the
//! copy, or on a pinned Edgeless lying over it. This decides when it changes from one to the other.
use crate::{geometry::onto, model::Rect};

pub type Spot = (i32, i32);
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum At { In, Out }
pub struct Scene<'a> {
    /// The shown part of the real window, and where the copy shows it.
    pub from: Rect,
    pub to: Rect,
    pub screens: &'a [Rect],
    /// Edgeless itself, when it's pinned over things.
    pub pinned: Option<Rect>,
    /// The user wants the pointer kept inside the game.
    pub keep: bool,
    /// A mouse button is down, so nothing changes hands in the middle of a drag.
    pub button: bool,
}
#[derive(PartialEq, Debug)]
pub struct Next { pub at: At, pub move_to: Option<Spot>, pub limit: Option<Rect> }

pub fn has(r: &Rect, p: Spot) -> bool { p.0 >= r.x && p.0 < r.right() && p.1 >= r.y && p.1 < r.bottom() }
fn into(r: &Rect, p: Spot) -> Spot { (p.0.clamp(r.x, r.right() - 1), p.1.clamp(r.y, r.bottom() - 1)) }
/// How far past an edge the real pointer may go, to notice that it wants out.
const ROOM: i32 = 120;

pub fn step(at: At, real: Spot, s: &Scene) -> Next {
    let on_screen = |p: Spot| s.screens.iter().any(|x| has(x, p));
    let stay = |move_to| {
        let mut limit = s.from;
        if !s.keep && !s.button {
            let (x, y) = into(&s.to, onto(into(&s.from, real), &s.from, &s.to));
            let (l, r) = (on_screen((s.to.x - 1, y)), on_screen((s.to.right(), y)));
            let (t, b) = (on_screen((x, s.to.y - 1)), on_screen((x, s.to.bottom())));
            let g = |on: bool| if on { ROOM } else { 0 };
            limit = Rect::new(limit.x - g(l), limit.y - g(t), limit.w + g(l) + g(r), limit.h + g(t) + g(b));
        }
        Next { at: At::In, move_to, limit: Some(limit) }
    };
    let out = |move_to| Next { at: At::Out, move_to, limit: None };
    match at {
        At::In => {
            let mut p = onto(real, &s.from, &s.to);
            let inside = has(&s.from, real);
            if !s.button {
                // A few pixels further in than where it comes back, or it would flicker at the edge.
                let core = |r: &Rect| Rect::new(r.x + 4, r.y + 4, r.w - 8, r.h - 8);
                if s.pinned.is_some_and(|w| has(&core(&w), into(&s.to, p))) { return out(Some(into(&s.to, p))); }
                if !inside && !s.keep {
                    if real.0 < s.from.x { p.0 = p.0.min(s.to.x - 1); }
                    if real.0 >= s.from.right() { p.0 = p.0.max(s.to.right()); }
                    if real.1 < s.from.y { p.1 = p.1.min(s.to.y - 1); }
                    if real.1 >= s.from.bottom() { p.1 = p.1.max(s.to.bottom()); }
                    if on_screen(p) { return out(Some(p)); }
                }
            }
            stay((!inside).then(|| into(&s.from, real)))
        }
        At::Out => {
            let over = s.pinned.is_some_and(|w| has(&w, real));
            if s.button || over || (!s.keep && !has(&s.to, real)) { return out(None); }
            stay(Some(into(&s.from, onto(into(&s.to, real), &s.to, &s.from))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREENS: [Rect; 2] = [Rect::new(0, 0, 3840, 1440), Rect::new(3840, 0, 1920, 1080)];
    fn scene(pinned: Option<Rect>) -> Scene<'static> { Scene { from: Rect::new(1600, 180, 1920, 1080), to: Rect::new(1280, 0, 2560, 1440), screens: &SCREENS, pinned, keep: false, button: false } }
    #[test]
    fn leaves_and_comes_back_where_it_seems_to_be() {
        let s = scene(None);
        assert_eq!(step(At::In, (2000, 600), &s), Next { at: At::In, move_to: None, limit: Some(Rect::new(1480, 180, 2160, 1080)) }, "room left and right, none above or below where there's no screen");
        let n = step(At::In, (1590, 720), &s);
        assert_eq!((n.at, n.move_to), (At::Out, Some((1267, 720))));
        assert_eq!(step(At::Out, (900, 700), &s), Next { at: At::Out, move_to: None, limit: None });
        assert_eq!(step(At::Out, (1280, 720), &s).move_to, Some((1600, 720)));
        assert_eq!(step(At::Out, (3839, 1439), &s).move_to, Some((3519, 1259)));
        assert_eq!(step(At::In, (2000, 1270), &s).move_to, Some((2000, 1259)), "nothing below the screen");
    }
    #[test]
    fn a_kept_pointer_stays() {
        let s = Scene { keep: true, ..scene(None) };
        assert_eq!(step(At::In, (1590, 720), &s), Next { at: At::In, move_to: Some((1600, 720)), limit: Some(s.from) });
        assert_eq!(step(At::Out, (10, 720), &s).move_to, Some((1600, 720)), "and is fetched when the game gets used");
    }
    #[test]
    fn reaches_a_pinned_window() {
        let w = Rect::new(2000, 300, 1320, 800);
        for keep in [false, true] {
            let s = Scene { keep, ..scene(Some(w)) };
            let inside = onto((2500, 700), &s.to, &s.from);
            let n = step(At::In, inside, &s);
            assert_eq!(n.at, At::Out);
            assert!(has(&w, n.move_to.unwrap()));
            assert_eq!(step(At::Out, (2500, 700), &s).at, At::Out);
            let back = step(At::Out, (1999, 700), &s);
            assert_eq!(back.at, At::In);
            assert_eq!(step(At::In, back.move_to.unwrap(), &s).at, At::In, "and doesn't bounce");
        }
    }
    #[test]
    fn never_bounces_at_any_edge_or_scale() {
        for (fw, fh) in [(1920, 1080), (640, 480), (2560, 1440), (3000, 1400), (1910, 880)] {
            let s = Scene { from: Rect::new(1700, 10, fw, fh), ..scene(None) };
            for x in [s.from.x - 1, s.from.x - 7, s.from.right(), s.from.right() + 5] {
                let n = step(At::In, (x, 200), &s);
                assert_eq!(n.at, At::Out, "{fw} {x}");
                assert_eq!(step(At::Out, n.move_to.unwrap(), &s).at, At::Out, "{fw} {x}");
            }
            for x in [s.to.x, s.to.right() - 1] {
                let n = step(At::Out, (x, 700), &s);
                assert_eq!((n.at, step(At::In, n.move_to.unwrap(), &s).at), (At::In, At::In));
            }
        }
    }
    #[test]
    fn nothing_changes_hands_during_a_drag() {
        let s = Scene { button: true, ..scene(Some(Rect::new(2000, 300, 1320, 800))) };
        assert_eq!(step(At::In, (1590, 720), &s).at, At::In);
        assert_eq!(step(At::In, (2500, 700), &s).at, At::In);
        assert_eq!(step(At::Out, (1500, 100), &s).at, At::Out);
    }
}
