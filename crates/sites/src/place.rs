//! One run: guide + water + table -> Magna Urbis `Terrain::place` -> the sites the rows keep.
use crate::table::{Row, Source, Table};
use magna_urbis_core::resources::RegionInput;
use magna_urbis_core::settlements::activities::ActivitySite;
use magna_urbis_core::settlements::{Config, Point, SettlementSpec, Terrain};
use roads::{Frame, Guide, MuRaster, WaterFile};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// `sites.json` format this tool writes.
pub const SITES_FORMAT: u32 = 2;

/// What a run gives: the file and what became of Magna Urbis's sites.
pub struct Placed {
    /// `sites.json`, deterministic.
    pub json: String,
    /// Sites kept per row.
    pub kept: BTreeMap<String, usize>,
    /// Sites left out per reason (`no row`, `<row>: most`, `<row>: slope`..).
    pub left_out: BTreeMap<String, usize>,
    /// Magna Urbis's own warnings.
    pub warnings: Vec<String>,
}

/// Magna Urbis's `Config` in list mode from the table.
fn config(t: &Table, frame: &Frame) -> Result<Config, String> {
    let list = t
        .places
        .iter()
        .map(|p| SettlementSpec {
            key: p.key.clone(),
            name: p.name.clone(),
            population: p.population,
            culture: p.culture.clone(),
            site_type: p.site_type.clone(),
            position: p.at.map(|at| frame.to_local(at)),
            ..SettlementSpec::default()
        })
        .collect();
    let base = Config { mode: "list".into(), list, farm_density: t.placement.farm_density, remote_places: t.placement.remote_places, ..Config::default() };
    let mut v = serde_json::to_value(&base).map_err(|e| e.to_string())?;
    for (k, x) in &t.placement.config {
        match v.get_mut(k) {
            Some(old) if old.is_number() => *old = json!(x),
            _ => return Err(format!("placement.config.{k}: not a Magna Urbis weight")),
        }
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

fn source_of(a: &ActivitySite) -> Source {
    if a.kind == "remote" {
        Source::Remote
    } else if a.kind == "farm" || a.template.contains("farm") {
        Source::Farm
    } else {
        Source::Activity
    }
}

/// Steepest guide ground (deg) between neighbouring samples within `radius` m of `at`.
fn slope_deg(g: &Guide, at: [f64; 2], radius: f64) -> f64 {
    let s = g.spacing_m;
    let r = radius.max(s);
    let mut worst = 0.0_f64;
    let mut y = at[1] - r;
    while y <= at[1] + r {
        let mut x = at[0] - r;
        while x <= at[0] + r {
            if let (Some(a), Some(b), Some(c)) = (g.height_at(x, y), g.height_at(x + s, y), g.height_at(x, y + s)) {
                worst = worst.max(f64::from(b - a).hypot(f64::from(c - a)) / s);
            }
            x += s;
        }
        y += s;
    }
    worst.atan().to_degrees()
}

/// Hull of the buildings' rings (guide frame), counter-clockwise; empty without buildings.
fn hull(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return Vec::new();
    }
    let turn = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let half = |it: &mut dyn Iterator<Item = &[f64; 2]>| {
        let mut h: Vec<[f64; 2]> = Vec::new();
        for &q in it {
            while h.len() >= 2 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut out = half(&mut p.iter());
    out.extend(half(&mut p.iter().rev()));
    out
}

/// `v` with every `{x, y}` point of Magna Urbis's frame as a guide `[x, y]`.
fn to_guide(v: &Value, f: &Frame) -> Value {
    match v {
        Value::Object(m) => match (m.len(), m.get("x").and_then(Value::as_f64), m.get("y").and_then(Value::as_f64)) {
            (2, Some(x), Some(y)) => json!(f.to_guide(Point { x, y }).map(cm)),
            _ => Value::Object(m.iter().map(|(k, v)| (k.clone(), to_guide(v, f))).collect::<Map<_, _>>()),
        },
        Value::Array(a) => Value::Array(a.iter().map(|v| to_guide(v, f)).collect()),
        v => v.clone(),
    }
}

/// Whole centimetres.
fn cm(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Installs the table's `[pack]` into Magna Urbis: once per process, before [`place`].
///
/// # Errors
/// A patch Magna Urbis refuses (an unknown document or directive, data already read).
pub fn install_pack(table: &Table) -> Result<(), String> {
    table.pack.as_ref().map_or(Ok(()), |p| magna_urbis_core::data::install_packs(std::slice::from_ref(p)).map_err(|e| e.to_string()))
}

/// Place the sites of `table` (its text hashed into the header) on the guide folder `dir`.
///
/// # Errors
/// Unreadable inputs, a place outside the guide, Magna Urbis's own errors.
pub fn place(dir: &Path, table: &Table, text: &str) -> Result<Placed, String> {
    let guide = Guide::load(dir)?;
    let water = WaterFile::load(&dir.join("water.json"))?;
    let raster = MuRaster::build(&guide, water.as_ref(), table.placement.raster_n, table.placement.pad_depth_m);
    let frame = raster.frame;
    let cfg = config(table, &frame)?;
    let seed = format!("sites:{}", table.seed);
    let mut terrain = Terrain::new(raster.raster())?;
    let r = &table.region;
    terrain.set_region(RegionInput { seed: seed.clone(), temperature: r.temperature, precipitation: r.precipitation, biome: r.biome.clone(), x: 0.0, y: 0.0 });
    let out = terrain.place(&seed, &cfg)?;

    let mut kept: BTreeMap<String, usize> = table.rows.iter().map(|r| (r.id.clone(), 0)).collect();
    let mut left_out: BTreeMap<String, usize> = BTreeMap::new();
    let mut centres: Vec<(String, [f64; 2])> = Vec::new();
    let mut sites: Vec<Value> = Vec::new();
    // The rules that need only the ground; a named place is the table's own word and passes.
    let mut admit = |row: &Row, at: [f64; 2], radius: f64, kept: &BTreeMap<String, usize>, centres: &[(String, [f64; 2])]| -> bool {
        let over_sea = guide.height_at(at[0], at[1]).map_or(f64::NEG_INFINITY, |h| f64::from(h) - guide.sea_level_m);
        let why = if row.most.is_some_and(|m| kept[&row.id] >= m) {
            "most"
        } else if row.altitude_m.is_some_and(|[a, b]| over_sea < a || over_sea > b) {
            "altitude"
        } else if row.distance_m.same.is_some_and(|d| centres.iter().any(|(id, c)| *id == row.id && (c[0] - at[0]).hypot(c[1] - at[1]) < d)) {
            "same"
        } else if row.slope_max_deg.is_some_and(|m| slope_deg(&guide, at, radius) > m) {
            "slope"
        } else {
            return true;
        };
        *left_out.entry(format!("{}: {why}", row.id)).or_default() += 1;
        false
    };
    for s in &out.settlements {
        let p = table.places.iter().find(|p| p.key == s.spec.key).ok_or("a settlement nobody asked for")?;
        let row = table.rows.iter().find(|r| r.id == p.row).ok_or("no such row")?;
        let at = frame.to_guide(s.center).map(cm);
        *kept.entry(row.id.clone()).or_default() += 1;
        sites.push(json!({
            "key": p.key, "name": p.name, "name_key": row.name_key, "population": s.spec.population, "culture": p.culture,
            "centre_m": at, "radius_m": cm(s.radius), "laid_out": true, "kind": "hamlet", "kept": false, "row": row.id,
            "template": s.cls, "ground_m": guide.height_at(at[0], at[1]).map(|h| cm(f64::from(h))), "access": at,
            "access_class": "road", "kit": row.kit, "clearing_m": row.clearing_m, "pad": row.pad, "reach": row.reach,
        }));
    }
    let mut unmatched: BTreeMap<String, usize> = BTreeMap::new();
    for a in &out.activities {
        let source = source_of(a);
        let Some(row) = table.rows.iter().find(|r| r.source == source && (r.templates.is_empty() || r.templates.contains(&a.template))) else {
            *unmatched.entry(format!("no row for {source:?} {}", a.template)).or_default() += 1;
            continue;
        };
        let at = frame.to_guide(Point { x: a.x, y: a.y }).map(cm);
        let ring = hull(a.buildings.iter().flat_map(|b| &b.ring).map(|&p| frame.to_guide(p).map(cm)).collect());
        let radius = ring.iter().map(|p| (p[0] - at[0]).hypot(p[1] - at[1])).fold(0.0, f64::max);
        if !admit(row, at, radius, &kept, &centres) {
            continue;
        }
        *kept.entry(row.id.clone()).or_default() += 1;
        centres.push((row.id.clone(), at));
        let kind = match source {
            Source::Farm => "farm",
            Source::Remote => "remote",
            Source::Hamlet | Source::Activity => "activity",
        };
        let part = |v: Result<Value, serde_json::Error>| v.map(|v| to_guide(&v, &frame)).map_err(|e| e.to_string());
        sites.push(json!({
            "key": format!("site:{}:{}", row.id, a.id), "name_key": row.name_key, "population": a.residents, "culture": a.culture,
            "centre_m": at, "radius_m": cm(radius), "kind": kind, "kept": false, "row": row.id, "template": a.template,
            "mode": a.mode, "parent": a.parent, "ground_m": cm(a.ground), "footprint": ring,
            "access": frame.to_guide(a.access).map(cm), "access_class": a.access_class, "approach": a.approach,
            "situation": a.situation, "kit": row.kit, "clearing_m": row.clearing_m, "pad": row.pad, "reach": row.reach,
            "buildings": part(serde_json::to_value(&a.buildings))?, "installations": part(serde_json::to_value(&a.installations))?,
        }));
    }
    left_out.append(&mut unmatched);
    let hash = |b: &[u8]| blake3::hash(b).to_hex().to_string();
    let heights = std::fs::read(dir.join("heights.f32")).map_err(|e| format!("heights.f32: {e}"))?;
    let file = json!({
        "format": SITES_FORMAT, "seed": table.seed, "guide_blake3": hash(&heights), "table_blake3": hash(text.as_bytes()),
        "packs_blake3": table.pack.as_ref().map_or_else(String::new, |p| hash(p.to_string().as_bytes())), "producer": format!("worldgen-sites {}", env!("CARGO_PKG_VERSION")), "sites": sites,
    });
    Ok(Placed { json: serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?, kept, left_out, warnings: out.warnings })
}
