//! Reading the layouts someone made in PowerToys FancyZones.
use crate::model::{Config, Layout, Zone};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One layout found, before the user has said whether to bring it in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub layout: Layout,
    /// A layout with the same zones is already here.
    pub have: bool,
}

fn num(v: &Value, k: &str) -> Option<f64> { v.get(k)?.as_f64() }
fn list(v: &Value, k: &str) -> Option<Vec<f64>> { v.get(k)?.as_array()?.iter().map(Value::as_f64).collect() }

/// Free zones on a canvas, in pixels of the screen they were drawn on.
fn canvas(info: &Value) -> Option<(i32, i32, Vec<Zone>)> {
    let (w, h) = (num(info, "ref-width")?, num(info, "ref-height")?);
    if w < 1. || h < 1. { return None; }
    let zones = info.get("zones")?.as_array()?.iter().map(|z| Some(Zone { x: num(z, "X")? / w, y: num(z, "Y")? / h, w: num(z, "width")? / w, h: num(z, "height")? / h, lock: None })).collect::<Option<Vec<_>>>()?;
    Some((w as i32, h as i32, zones))
}
/// Rows and columns in parts of 10000, with a map of which cells belong together.
fn grid(info: &Value) -> Option<Vec<Zone>> {
    let edges = |k| { let mut at = 0.; let mut v = vec![0.]; for p in list(info, k)? { at += p / 10000.; v.push(at); } Some(v) };
    let (rows, cols) = (edges("rows-percentage")?, edges("columns-percentage")?);
    let map = info.get("cell-child-map")?.as_array()?.iter().map(|r| r.as_array()?.iter().map(Value::as_i64).collect::<Option<Vec<_>>>()).collect::<Option<Vec<_>>>()?;
    if map.is_empty() || map.len() != rows.len() - 1 || map.iter().any(|r| r.len() != cols.len() - 1) { return None; }
    let mut found: std::collections::BTreeMap<i64, (usize, usize, usize, usize)> = Default::default();
    for (r, row) in map.iter().enumerate() { for (c, id) in row.iter().enumerate() {
        let e = found.entry(*id).or_insert((r, c, r, c));
        *e = (e.0.min(r), e.1.min(c), e.2.max(r), e.3.max(c));
    } }
    Some(found.values().map(|&(r0, c0, r1, c1)| Zone { x: cols[c0], y: rows[r0], w: cols[c1 + 1] - cols[c0], h: rows[r1 + 1] - rows[r0], lock: None }).collect())
}

/// Everything in `custom-layouts.json`. `keys` is `layout-hotkeys.json`, if there is one. Grids don't
/// say which screen they were for, so they get the size of `screen`.
pub fn read(text: &str, keys: Option<&str>, have: &Config, screen: (i32, i32)) -> Result<Vec<Found>, String> {
    let bad = || "That isn’t a FancyZones layouts file".to_string();
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| bad())?;
    let all = v.get("custom-layouts").and_then(Value::as_array).ok_or_else(bad)?;
    let keys: Vec<(String, u8)> = keys.and_then(|k| serde_json::from_str::<Value>(k.trim_start_matches('\u{feff}')).ok())
        .and_then(|k| Some(k.get("layout-hotkeys")?.as_array()?.iter().filter_map(|x| Some((x.get("layout-id")?.as_str()?.to_lowercase(), x.get("key")?.as_u64()? as u8))).collect())).unwrap_or_default();
    Ok(all.iter().filter_map(|l| {
        let info = l.get("info")?;
        let (w, h, zones) = match l.get("type")?.as_str()? { "canvas" => canvas(info)?, "grid" => (screen.0, screen.1, grid(info)?), _ => return None };
        if zones.is_empty() { return None; }
        let spacing = if info.get("show-spacing").and_then(Value::as_bool).unwrap_or(false) { num(info, "spacing").unwrap_or(0.) as i32 } else { 0 };
        let uuid = l.get("uuid").and_then(Value::as_str).unwrap_or_default().to_lowercase();
        let key = keys.iter().find(|k| k.0 == uuid).map_or(0, |k| k.1);
        let mut c = Config { layouts: vec![Layout { id: format!("fz-{}", uuid.trim_matches(['{', '}'])), name: l.get("name").and_then(Value::as_str).unwrap_or("FancyZones layout").into(), w, h, zones, gap: spacing, rim: spacing, key, across: false, hidden: false }], ..Default::default() };
        c.tidy();
        let layout = c.layouts.pop()?;
        let same = |a: &Layout| a.zones.len() == layout.zones.len() && a.suits(layout.w, layout.h) && a.zones.iter().zip(&layout.zones).all(|(p, q)| [p.x - q.x, p.y - q.y, p.w - q.w, p.h - q.h].iter().all(|d| d.abs() < 0.002));
        Some(Found { have: have.layouts.iter().any(same), layout })
    }).collect())
}
/// Adds the chosen ones at the end. Names that are taken get another.
pub fn bring(c: &mut Config, chosen: Vec<Layout>) -> usize {
    let n = chosen.len();
    for mut l in chosen {
        l.id = c.free_id(&l.id);
        l.name = c.free_name(&l.name);
        c.layouts.push(l);
    }
    c.tidy();
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;
    const FILE: &str = r#"{"custom-layouts":[
      {"uuid":"{AAAA}","name":"Desk","type":"canvas","info":{"ref-width":5120,"ref-height":1440,"zones":[{"X":100,"Y":50,"width":1920,"height":1080},{"X":2500,"Y":0,"width":2620,"height":1440}],"sensitivity-radius":20}},
      {"uuid":"{BBBB}","name":"Grid","type":"grid","info":{"rows":2,"columns":3,"rows-percentage":[5000,5000],"columns-percentage":[2500,5000,2500],"cell-child-map":[[0,1,2],[0,1,3]],"show-spacing":true,"spacing":16,"sensitivity-radius":20}},
      {"uuid":"{CCCC}","name":"Broken","type":"grid","info":{"rows":1,"columns":2,"rows-percentage":[10000],"columns-percentage":[5000,5000],"cell-child-map":[[0]]}},
      {"uuid":"{DDDD}","name":"Empty","type":"canvas","info":{"ref-width":1920,"ref-height":1080,"zones":[]}}]}"#;
    const KEYS: &str = r#"{"layout-hotkeys":[{"key":1,"layout-id":"{BBBB}"},{"key":7,"layout-id":"{AAAA}"}]}"#;
    fn base() -> Config { let mut c = Config::default(); c.meet("wide", 5120, 1440); c }

    #[test]
    fn both_kinds() {
        let f = read(FILE, Some(KEYS), &base(), (5120, 1440)).unwrap();
        assert_eq!(f.iter().map(|x| x.layout.name.as_str()).collect::<Vec<_>>(), ["Desk", "Grid"]);
        let wide = Rect::new(0, 0, 5120, 1440);
        assert_eq!(f[0].layout.on(&wide), [Rect::new(100, 50, 1920, 1080), Rect::new(2500, 0, 2620, 1440)]);
        // The same pixels FancyZones itself comes to: 16 around the edge, 8 on both sides of a border.
        assert_eq!(f[1].layout.on(&wide), [Rect::new(16, 16, 1256, 1408), Rect::new(1288, 16, 2544, 1408), Rect::new(3848, 16, 1256, 696), Rect::new(3848, 728, 1256, 696)]);
        assert!(!f[0].have && !f[1].have);
    }
    #[test]
    fn brings_in_what_was_chosen() {
        let mut c = base();
        let before = c.layouts.len();
        let f = read(FILE, Some(KEYS), &c, (5120, 1440)).unwrap();
        assert_eq!(bring(&mut c, f.into_iter().map(|x| x.layout).collect()), 2);
        assert_eq!(c.layouts.len(), before + 2);
        // 7 was free, 1 wasn't and gets the next one.
        assert_eq!(c.layouts[before..].iter().map(|l| l.key).collect::<Vec<_>>(), [7, 8]);
        assert!(read(FILE, None, &c, (5120, 1440)).unwrap().iter().all(|x| x.have));
    }
    #[test]
    fn other_files() {
        for t in ["", "[]", "{}", r#"{"custom-layouts":5}"#] { assert!(read(t, None, &base(), (1, 1)).is_err(), "{t}"); }
        assert!(read(r#"{"custom-layouts":[]}"#, Some("junk"), &base(), (1, 1)).unwrap().is_empty());
        assert!(read("\u{feff}{\"custom-layouts\":[]}", None, &base(), (1, 1)).is_ok());
    }
}
