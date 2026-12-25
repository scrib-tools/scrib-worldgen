//! `worldgen-houses`: the houses of a world's places as plain shapes.
//!
//! In: a guide folder with `water.json`, `sites.json` (format 2) and `roads.json`, the site table (its kits), the
//! hamlets' `settle` recipe and the roads recipe. Every laid-out hamlet is cropped out of the guide, planned by Magna
//! Urbis through `crates/settle` (streets, lots, the footprint it draws on each lot), its streets are joined to the
//! regional roads (cut where they meet them, `roads::Settled`); farms, workplaces and lone places already carry their
//! buildings. Out: `buildings.json` (format 1, guide frame metres, x east, y north) and `roads.json` with the streets.
//!
//! `buildings.json`: `{ "format": 1, "looks": { "<look>": {..} }, "buildings": [{ "id", "site", "look", "at": [x, y],
//! "yaw_deg", "size_m": [along the ridge, across], "height_m" }] }`; `yaw_deg` turns counter-clockwise seen from above.
//! Heights over the ground are the reader's: it knows the ground it shows.
use roads::{Guide, MuRaster, RoadsFile, Settled, SitesFile, WaterFile};
use serde::Serialize;
use serde_json::{Value, json};
use settle::site::{SiteMeta, SiteRaster};
use sites::Table;
use sites::table::Kit;
use std::collections::BTreeMap;
use std::path::Path;

/// `buildings.json` format this tool writes.
pub const FORMAT: u32 = 1;

/// One house.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct House {
    pub id: String,
    /// Key of its site in `sites.json`.
    pub site: String,
    pub look: String,
    pub at: [f64; 2],
    pub yaw_deg: f64,
    /// Along the ridge, across it.
    pub size_m: [f64; 2],
    pub height_m: f64,
}

/// What a run gives.
pub struct Built {
    /// `buildings.json`.
    pub buildings: String,
    /// `roads.json`, the hamlets' streets in it.
    pub roads: String,
    /// Houses per site row, before those in the water went.
    pub per_row: BTreeMap<String, usize>,
    /// Houses left out: a corner in a river or lake narrower than the planning grid sees.
    pub in_water: usize,
    pub streets: usize,
}

/// Everything a run reads besides the folder.
pub struct Plan<'a> {
    pub table: &'a Table,
    pub hamlets: &'a HamletRecipe,
    pub roads: &'a roads::Recipe,
}

/// `hamlets.toml`: the `settle` recipe every hamlet shares, and how high its houses are.
pub struct HamletRecipe {
    pub settle: settle::Recipe,
    pub storey_m: f64,
    /// Roof height over the house's narrow side.
    pub roof_pitch: f64,
}

impl HamletRecipe {
    /// Read `path` over its `base`. The table `[house]` (`storey_m`, `roof_pitch`) is ours, the rest is `settle`'s.
    ///
    /// # Errors
    /// See [`recipe::text`] and `settle::Recipe::parse`; a house value that is missing or not over 0.
    pub fn load(path: &Path) -> Result<Self, String> {
        let at = |e: String| format!("{}: {e}", path.display());
        let mut t: toml::Table = recipe::text(path)?.parse().map_err(|e: toml::de::Error| at(e.to_string()))?;
        let house = t.remove("house").ok_or_else(|| at("no [house] table".into()))?;
        let value = |k: &str| {
            let v = house.get(k).and_then(|e| e.get("value")).and_then(toml::Value::as_float);
            v.filter(|v| *v > 0.0).ok_or_else(|| at(format!("house.{k}: a value over 0")))
        };
        let (storey_m, roof_pitch) = (value("storey_m")?, value("roof_pitch")?);
        let settle = settle::Recipe::parse(&toml::to_string(&t).map_err(|e| at(e.to_string()))?).map_err(at)?;
        Ok(Self { settle, storey_m, roof_pitch })
    }
}

/// Whole centimetres.
fn cm(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The smallest rectangle round `ring` with a side along one of its edges: centre, direction of the long side
/// (degrees), long and short side. `None` for a ring without area.
fn rectangle(ring: &[[f64; 2]]) -> Option<([f64; 2], f64, [f64; 2])> {
    let mut best: Option<(f64, [f64; 2], f64, [f64; 2])> = None;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
        if (b[0] - a[0]).hypot(b[1] - a[1]) < 0.05 {
            continue;
        }
        let (sin, cos) = angle.sin_cos();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in ring {
            let q = [p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin];
            for k in 0..2 {
                (lo[k], hi[k]) = (lo[k].min(q[k]), hi[k].max(q[k]));
            }
        }
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        let mid = [f64::midpoint(lo[0], hi[0]), f64::midpoint(lo[1], hi[1])];
        let centre = [mid[0] * cos - mid[1] * sin, mid[0] * sin + mid[1] * cos];
        if best.as_ref().is_none_or(|b| size[0] * size[1] < b.0 - 1e-9) {
            best = Some((size[0] * size[1], centre, angle, size));
        }
    }
    let (_, centre, angle, size) = best.filter(|b| b.0 > 0.5)?;
    let (angle, size) = if size[0] >= size[1] { (angle, size) } else { (angle + std::f64::consts::FRAC_PI_2, [size[1], size[0]]) };
    Some((centre, angle.to_degrees().rem_euclid(180.0), size))
}

fn house(site: &str, n: usize, kit: &Kit, roof: &str, ring: &[[f64; 2]], height_m: f64) -> Option<House> {
    let (at, yaw_deg, size_m) = rectangle(ring)?;
    Some(House {
        id: format!("{site}#{n}"),
        site: site.into(),
        look: format!("{}_{}", kit.id, kit.look_of(roof)),
        at: at.map(cm),
        yaw_deg: cm(yaw_deg),
        size_m: size_m.map(cm),
        height_m: cm(height_m * kit.height),
    })
}

fn corners(h: &House) -> [[f64; 2]; 4] {
    let (sin, cos) = h.yaw_deg.to_radians().sin_cos();
    let (u, v) = (0.5 * h.size_m[0], 0.5 * h.size_m[1]);
    [[u, v], [-u, v], [-u, -v], [u, -v]].map(|[a, b]| [h.at[0] + a * cos - b * sin, h.at[1] + a * sin + b * cos])
}

/// Whether `p` lies in a lake or a river's own width.
fn wet(water: Option<&WaterFile>, p: [f64; 2]) -> bool {
    let Some(water) = water else { return false };
    let inside = |ring: &[[f64; 2]]| {
        (0..ring.len()).fold(false, |odd, i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            odd ^ ((a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
        })
    };
    let near = |a: &[f64; 4], b: &[f64; 4]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let width = a[2] + (b[2] - a[2]) * t;
        let half = 0.5 * width;
        (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1]) <= half + BANK_M
    };
    water.lakes.iter().any(|l| inside(&l.outline) && !l.holes.iter().any(|h| inside(h)))
        || water.rivers.iter().any(|r| r.points.windows(2).any(|w| near(&w[0], &w[1])))
}

/// A house keeps this far off a river's edge, m.
const BANK_M: f64 = 1.0;

fn ring_of(v: &Value) -> Vec<[f64; 2]> {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// The houses a farm, workplace or lone place carries: each building's ring, its roof and its highest piece.
fn own_houses(site: &Value, key: &str, kit: &Kit) -> Vec<House> {
    let none = Vec::new();
    let buildings = site["buildings"].as_array().unwrap_or(&none);
    buildings
        .iter()
        .enumerate()
        .filter_map(|(n, b)| {
            let pieces = b["massing"].as_array().unwrap_or(&none);
            let volumes = pieces.iter().flat_map(|p| p["volumes"].as_array().map_or_else(|| vec![p], |v| v.iter().collect()));
            let height = |v: &Value| v["eave_m"].as_f64().unwrap_or(0.0) + v["rise_m"].as_f64().unwrap_or(0.0);
            let top = volumes.max_by(|a, b| height(a).total_cmp(&height(b)))?;
            // A threshing floor is no house.
            (height(top) >= LEAST_HOUSE_M).then(|| house(key, n, kit, top["roof"].as_str().unwrap_or("other"), &ring_of(&b["ring"]), height(top)))?
        })
        .collect()
}

/// Lower pieces are yards and floors.
const LEAST_HOUSE_M: f64 = 1.0;

/// The part of the guide a hamlet is planned on, at the raster's cells.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn crop(guide: &Guide, raster: &MuRaster, name: &str, centre: [f64; 2], radius: f64) -> SiteRaster {
    let f = &raster.frame;
    let index = |v: f64| (v / f.cell_m).floor().clamp(0.0, (f.n - 1) as f64) as usize;
    let (c0, c1) = (index(centre[0] - radius - f.west_m), index(centre[0] + radius - f.west_m));
    let (r0, r1) = (index(f.north_m - centre[1] - radius), index(f.north_m - centre[1] + radius));
    let (w, h) = (c1 - c0 + 1, r1 - r0 + 1);
    let cells = (r0..=r1).flat_map(|r| (c0..=c1).map(move |c| r * f.n + c));
    let meta = SiteMeta {
        format: settle::site::FORMAT,
        name: name.into(),
        producer: format!("worldgen-houses {}", env!("CARGO_PKG_VERSION")),
        origin_m: [f.west_m + c0 as f64 * f.cell_m, f.north_m - r0 as f64 * f.cell_m],
        cell_m: f.cell_m,
        dims: [w, h],
        water_level_m: guide.sea_level_m,
        centre_m: centre,
        source: "guide".into(),
        claim: None,
        blake3: BTreeMap::new(),
    };
    SiteRaster {
        meta,
        heights: cells.clone().map(|i| raster.height[i]).collect(),
        water: cells.map(|i| u8::from(raster.water[i] != 0)).collect(),
        roads: None,
    }
}

/// Build the houses of the world folder `dir`.
///
/// # Errors
/// Unreadable inputs, a site without its row or kit, `settle`'s and the road tool's own errors.
pub fn build(dir: &Path, plan: &Plan) -> Result<Built, String> {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let list: Value = serde_json::from_str(&read("sites.json")?).map_err(|e| format!("sites.json: {e}"))?;
    let regional = settle::RegionalRoads::parse(&read("roads.json")?).map_err(|e| format!("roads.json: {e}"))?;
    let guide = Guide::load(dir)?;
    let water = WaterFile::load(&dir.join("water.json"))?;
    let raster = MuRaster::build(&guide, water.as_ref(), plan.table.placement.raster_n, plan.table.placement.pad_depth_m);

    let mut houses: Vec<House> = Vec::new();
    let mut per_row: BTreeMap<String, usize> = BTreeMap::new();
    let mut settled: Vec<Settled> = Vec::new();
    let mut streets: Vec<settle::streets::StreetsFile> = Vec::new();
    for site in list["sites"].as_array().ok_or("sites.json: no sites")? {
        let key = site["key"].as_str().ok_or("sites.json: a site without a key")?;
        let row = plan.table.rows.iter().find(|r| site["row"] == r.id.as_str()).ok_or_else(|| format!("site `{key}`: no such row"))?;
        let Some(kit) = plan.table.kits.iter().find(|k| k.id == row.kit) else { continue };
        let before = houses.len();
        if site["laid_out"] == true {
            let at: [f64; 2] = serde_json::from_value(site["centre_m"].clone()).map_err(|e| format!("site `{key}`: {e}"))?;
            let mut recipe = plan.hamlets.settle.clone();
            recipe.seed.value = format!("{}:{key}", recipe.seed.value);
            recipe.population.value = site["population"].as_u64().and_then(|p| u32::try_from(p).ok()).ok_or_else(|| format!("site `{key}`: population"))?;
            let culture = site["culture"].as_str().unwrap_or_default();
            recipe.cultures.value = vec![culture.into()];
            let ground = crop(&guide, &raster, key, at, recipe.crop_radius_m.value + 2.0 * raster.frame.cell_m);
            let prepared = settle::run::prepare_with_roads(&ground, &recipe, Some(&regional)).map_err(|e| format!("{key}: {e}"))?;
            let run = settle::run::run_culture(&prepared, &recipe, culture).map_err(|e| format!("{key}: {e}"))?;
            let lots = settle::lots::lots(&ground, &recipe.seed.value, &prepared, &run).file;
            let mut n = 0;
            for lot in &lots.lots {
                let storeys = lot.floors.map_or(1.0, |f| f64::midpoint(f64::from(f[0]), f64::from(f[1])).round().max(1.0));
                for part in lot.preview_parts.iter().filter(|p| p.label == "building") {
                    let narrow = rectangle(&part.polygon).map_or(0.0, |r| r.2[1]);
                    let height = storeys * plan.hamlets.storey_m + narrow * plan.hamlets.roof_pitch;
                    houses.extend(house(key, n, kit, "gable", &part.polygon, height));
                    n += 1;
                }
            }
            if let Some(spec) = &recipe.streets {
                let along = prepared.regional.as_ref().map_or(&[][..], |r| &r.streets[..]);
                let file = settle::streets::streets(culture, &run.layout.streets, &prepared.grid.frame, &ground, along, spec);
                settled.push(Settled { key: key.into(), streets: file.segments.iter().map(|s| s.points.clone()).collect() });
                streets.push(file);
            }
        } else {
            houses.extend(own_houses(site, key, kit));
        }
        *per_row.entry(row.id.clone()).or_default() += houses.len() - before;
    }
    let all = houses.len();
    houses.retain(|h| !corners(h).iter().any(|&p| wet(water.as_ref(), p)));
    let in_water = all - houses.len();
    let sites = SitesFile::load(&dir.join("sites.json"))?;
    let network = roads::route(dir, &sites, plan.roads, &settled)?.file;
    let (roads, count) = join_streets(&network, &streets)?;
    let looks: BTreeMap<String, &Value> =
        plan.table.kits.iter().flat_map(|k| k.roof.iter().map(move |(r, look)| (format!("{}_{r}", k.id), look))).collect();
    let file = json!({ "format": FORMAT, "producer": format!("worldgen-houses {}", env!("CARGO_PKG_VERSION")), "looks": looks, "buildings": houses });
    Ok(Built { buildings: serde_json::to_string_pretty(&file).map_err(|e| e.to_string())? + "\n", roads, per_row, in_water, streets: count })
}

/// `roads.json` text of `network` with the hamlets' streets after its own segments, ids carried on.
fn join_streets(network: &RoadsFile, streets: &[settle::streets::StreetsFile]) -> Result<(String, usize), String> {
    let mut v = serde_json::to_value(network).map_err(|e| e.to_string())?;
    let mut count = 0;
    for file in streets {
        let (s0, j0) = (len(&v["segments"]), len(&v["junctions"]));
        for s in &file.segments {
            let mut out = serde_json::to_value(s).map_err(|e| e.to_string())?;
            out["id"] = json!(s0 + s.id as usize);
            out["a"] = json!(j0 + s.a as usize);
            out["b"] = json!(j0 + s.b as usize);
            v["segments"].as_array_mut().ok_or("no segments")?.push(out);
            count += 1;
        }
        for j in &file.junctions {
            let mut out = serde_json::to_value(j).map_err(|e| e.to_string())?;
            out["id"] = json!(j0 + j.id as usize);
            v["junctions"].as_array_mut().ok_or("no junctions")?.push(out);
        }
    }
    serde_json::to_string_pretty(&v).map(|s| (s + "\n", count)).map_err(|e| e.to_string())
}

fn len(v: &Value) -> usize {
    v.as_array().map_or(0, Vec::len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_house_is_its_rectangle() {
        let (sin, cos) = 30f64.to_radians().sin_cos();
        let ring = [[-6.0, -3.0], [6.0, -3.0], [6.0, 3.0], [-6.0, 3.0]].map(|p| [100.0 + p[0] * cos - p[1] * sin, 50.0 + p[0] * sin + p[1] * cos]);
        let (at, yaw, size) = rectangle(&ring).unwrap();
        assert!((at[0] - 100.0).abs() < 1e-9 && (at[1] - 50.0).abs() < 1e-9 && (yaw - 30.0).abs() < 1e-9);
        assert!((size[0] - 12.0).abs() < 1e-9 && (size[1] - 6.0).abs() < 1e-9);
        assert!(rectangle(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]).is_none());
    }
}
