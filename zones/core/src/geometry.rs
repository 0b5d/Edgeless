//! Rectangles, and which zone a window belongs to.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self { Self { x, y, w, h } }
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn center(&self) -> (i32, i32) { (self.x + self.w / 2, self.y + self.h / 2) }
    pub fn has(&self, p: (i32, i32)) -> bool { p.0 >= self.x && p.0 < self.right() && p.1 >= self.y && p.1 < self.bottom() }
    pub fn area(&self) -> i64 { self.w.max(0) as i64 * self.h.max(0) as i64 }
    pub fn overlap(&self, o: &Rect) -> i64 {
        let w = self.right().min(o.right()) - self.x.max(o.x);
        let h = self.bottom().min(o.bottom()) - self.y.max(o.y);
        if w <= 0 || h <= 0 { 0 } else { w as i64 * h as i64 }
    }
    pub fn near(&self, o: &Rect, by: i32) -> bool {
        (self.x - o.x).abs() <= by && (self.y - o.y).abs() <= by && (self.w - o.w).abs() <= by && (self.h - o.h).abs() <= by
    }
    /// The smallest rectangle around both.
    pub fn around(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
}

/// What decides a window's zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pick { #[default] Center, Overlap, Mouse }
/// Which zone wins where several overlap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tie { #[default] Closest, Smallest, Largest }

fn far(a: (i32, i32), b: (i32, i32)) -> i64 { let (x, y) = ((a.0 - b.0) as i64, (a.1 - b.1) as i64); x * x + y * y }

/// The zone a point is in. Centers in the same place (75 as in FancyZones) count as equally close,
/// and then the smaller zone wins.
pub fn at(zones: &[Rect], p: (i32, i32), tie: Tie) -> Option<usize> {
    let inside = zones.iter().enumerate().filter(|(_, z)| z.has(p));
    inside.reduce(|a, b| {
        let better = match tie {
            Tie::Smallest => b.1.area() < a.1.area(),
            Tie::Largest => b.1.area() > a.1.area(),
            Tie::Closest if far(a.1.center(), b.1.center()) > 75 => far(b.1.center(), p) < far(a.1.center(), p),
            Tie::Closest => b.1.area() < a.1.area(),
        };
        if better { b } else { a }
    }).map(|(i, _)| i)
}
/// The zone for a window. Always finds one when there are any: outside all of them it's the one
/// covered most, and else the closest.
pub fn pick(zones: &[Rect], window: &Rect, mouse: (i32, i32), how: Pick, tie: Tie) -> Option<usize> {
    let covered = || (0..zones.len()).filter(|&i| zones[i].overlap(window) > 0).max_by_key(|&i| (zones[i].overlap(window), -zones[i].area()));
    let first = match how { Pick::Center => at(zones, window.center(), tie), Pick::Overlap => covered(), Pick::Mouse => at(zones, mouse, tie).or_else(|| at(zones, window.center(), tie)) };
    first.or_else(covered).or_else(|| (0..zones.len()).min_by_key(|&i| far(zones[i].center(), window.center())))
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOWHERE: (i32, i32) = (-9999, -9999);
    fn three() -> Vec<Rect> { vec![Rect::new(0, 0, 840, 1440), Rect::new(840, 0, 3440, 1440), Rect::new(4280, 0, 840, 1440)] }

    #[test]
    fn center_decides() {
        assert_eq!(pick(&three(), &Rect::new(300, 100, 1200, 800), NOWHERE, Pick::Center, Tie::Closest), Some(1));
        assert_eq!(pick(&three(), &Rect::new(200, 100, 1200, 800), NOWHERE, Pick::Center, Tie::Closest), Some(0));
    }
    #[test]
    fn overlap_and_mouse() {
        let w = Rect::new(0, 0, 1600, 1440); // more of it in the first zone, its center too
        assert_eq!(pick(&three(), &w, NOWHERE, Pick::Overlap, Tie::Closest), Some(0));
        assert_eq!(pick(&three(), &w, (4500, 10), Pick::Mouse, Tie::Closest), Some(2));
        assert_eq!(pick(&three(), &w, NOWHERE, Pick::Mouse, Tie::Closest), Some(0));
    }
    #[test]
    fn outside_all_zones() {
        let z = [Rect::new(0, 0, 100, 100), Rect::new(200, 0, 100, 100)];
        for how in [Pick::Center, Pick::Overlap, Pick::Mouse] {
            assert_eq!(pick(&z, &Rect::new(90, 0, 130, 50), NOWHERE, how, Tie::Closest), Some(1));
            assert_eq!(pick(&z, &Rect::new(900, 0, 50, 50), NOWHERE, how, Tie::Closest), Some(1));
            assert_eq!(pick(&[], &Rect::new(0, 0, 5, 5), NOWHERE, how, Tie::Closest), None);
        }
    }
    #[test]
    fn ties() {
        let z = [Rect::new(0, 0, 1000, 1000), Rect::new(600, 0, 1000, 1000), Rect::new(400, 400, 200, 200)];
        assert_eq!(at(&z, (700, 500), Tie::Closest), Some(0));
        assert_eq!(at(&z, (950, 500), Tie::Closest), Some(1));
        assert_eq!(at(&z, (500, 500), Tie::Closest), Some(2));
        assert_eq!(at(&z, (500, 500), Tie::Largest), Some(0));
        assert_eq!(at(&z, (500, 500), Tie::Smallest), Some(2));
    }
    #[test]
    fn around_both() { assert_eq!(Rect::new(0, 0, 5120, 1440).around(&Rect::new(5120, -800, 1080, 2560)), Rect::new(0, -800, 6200, 2560)); }
}
