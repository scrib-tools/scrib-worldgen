//! `worldgen-landuse`: the worked land round a world's hamlets and farms (Scrib `docs/specs/worldgen-landuse.md`,
//! slices `WG-LU1c` and `WG-LU1d`).
//!
//! In: a guide folder with `water.json`, `sites.json` (or the judged `sites.valid.json`), `roads.json` and, when
//! there, `buildings.json`. Magna Urbis's rural land use (`core/src/landuse`, called through `wire::execute` as its own
//! host does) farms one place's map at a time, so the world is cut into **parishes**: a settlement with the farms that
//! name it as parent. Each parish gets a square window over the land its people can walk to, with every other place in
//! it as blocked ground; what comes back is kept where the parish is the nearest one. Magna Urbis adds no farm of its own
//! (`plan.farmsteads`, `plan.demandFarms` off): the farms are the site list's.
//!
//! Out: `landuse.json` format 1, guide frame metres (x east, y north): `{ "format": 1, "producer", "seed", "inputs":
//! { file: blake3 }, "covers": { kind: .. }, "boundaries": { material: .. }, "parishes": [{ "key", "culture", "stats", "areas": [{ "id", "kind", "ring", "holes",
//! "strip_angle_deg", "strips", "layout", "cultivation", "enclosed", "enclosure" }], "ways", "headlands" }] }`.
//! The recipe's `covers` (what grows in rows on a kind of land) and `boundaries` (what stands round an enclosed one) go
//! along as they are: the reader draws them. `strip_angle_deg` turns counter-clockwise from east. A parish run alone gives the same as in a whole run.
// Raster and cell conversions: values are bounded by the raster dims; short coordinate names read best.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
use magna_urbis_core::landuse::wire;
use magna_urbis_core::urban::{ParcelConfig, resolve_enclosure};
use roads::{Frame, Guide, MuRaster, WaterFile};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// `landuse.json` format this tool writes.
pub const FORMAT: u32 = 1;

/// One recipe value with its unit and where it comes from.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tunable<T> {
    pub value: T,
    pub unit: String,
    pub source: String,
}

/// `landuse.toml` (`recipes/landuse-world.toml` says what each value is).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub seed: Tunable<String>,
    pub cell_m: Tunable<f64>,
    pub window_margin_m: Tunable<f64>,
    pub farm_reach_m: Tunable<f64>,
    pub place_reach_m: Tunable<f64>,
    pub farm_population: Tunable<f64>,
    pub min_piece_m2: Tunable<f64>,
    pub crop_surplus: Tunable<f64>,
    pub field_enclosure: Tunable<f64>,
    pub biome: Tunable<String>,
    pub relief: Tunable<String>,
    /// Kinds of land left to others (a scatter owns the woods).
    pub leave: Tunable<Vec<String>>,
    /// Per kind of land (`field`, `orchard`..).
    #[serde(default)]
    pub covers: BTreeMap<String, Cover>,
    /// Per boundary material (`wall`, `hedge`, `fence`).
    #[serde(default)]
    pub boundaries: BTreeMap<String, Boundary>,
}

/// What grows on a kind of land, and what a scatter may still put there.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cover {
    /// Nothing wild grows here.
    #[serde(default)]
    pub clear: bool,
    /// Share of the wild trees and shrubs left standing.
    #[serde(default = "one")]
    pub trees: f64,
    /// Plants in rows along the strips; none: bare.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Rows>,
}

fn one() -> f64 {
    1.0
}

/// Plants in rows. `look` is a Scrib stand-in look (`sf_worldgen::standin::StandinLook`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rows {
    pub look: Value,
    pub height_m: f64,
    /// Crown radius.
    pub crown_m: f64,
    /// Between rows, and between plants in a row.
    pub row_m: f64,
    pub step_m: f64,
    /// Farthest a plant stands off its place.
    #[serde(default)]
    pub jitter_m: f64,
}

/// Pieces end to end round an enclosed area.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    pub look: Value,
    pub height_m: f64,
    pub thick_m: f64,
    /// Longest piece.
    pub piece_m: f64,
    /// Opening at the nearest road or way.
    pub gate_m: f64,
}

impl Recipe {
    /// Read a recipe file, laid over the `base` it names.
    ///
    /// # Errors
    /// See [`recipe::text`]; a value out of range.
    pub fn load(path: &Path) -> Result<Self, String> {
        let at = |e: String| format!("{}: {e}", path.display());
        let r: Self = toml::from_str(&recipe::text(path)?).map_err(|e| at(e.to_string()))?;
        let ranges = [
            ("cell_m", r.cell_m.value, 4.0, 32.0),
            ("window_margin_m", r.window_margin_m.value, 0.0, 3000.0),
            ("farm_reach_m", r.farm_reach_m.value, 100.0, 5000.0),
            ("place_reach_m", r.place_reach_m.value, 100.0, 5000.0),
            ("farm_population", r.farm_population.value, 1.0, 15.0),
            ("min_piece_m2", r.min_piece_m2.value, 0.0, 2000.0),
            ("crop_surplus", r.crop_surplus.value, 0.0, 3.0),
            ("field_enclosure", r.field_enclosure.value, 0.0, 1.0),
        ];
        let over = |v: f64| v > 0.0 && v < 100.0;
        let rows = r.covers.values().filter_map(|c| c.rows.as_ref());
        if !rows.into_iter().all(|w| over(w.height_m) && over(w.crown_m) && w.row_m >= 0.5 && w.step_m >= 0.5 && w.jitter_m >= 0.0)
            || !r.covers.values().all(|c| (0.0..=1.0).contains(&c.trees))
            || !r.boundaries.values().all(|b| over(b.height_m) && over(b.thick_m) && over(b.piece_m) && b.gate_m >= 0.0)
        {
            return Err(at("covers and boundaries: sizes over 0 and under 100 m, rows and steps from 0.5 m, trees 0 to 1".into()));
        }
        match ranges.iter().find(|(_, v, lo, hi)| !(*lo..=*hi).contains(v)) {
            Some((name, _, lo, hi)) => Err(at(format!("{name}: {lo} to {hi}"))),
            None => Ok(r),
        }
    }
}

/// A place of the site list as the land use sees it.
#[derive(Clone, Debug)]
struct Place {
    key: String,
    parent: String,
    culture: String,
    at: [f64; 2],
    people: f64,
    /// A settlement, a farm, or ground that is only in the way.
    role: Role,
    /// Ground it stands on, guide frame.
    ring: Vec<[f64; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Settlement,
    Farm,
    Other,
}

/// The fields of one settlement.
#[derive(Clone, Debug, Serialize)]
pub struct Parish {
    pub key: String,
    pub culture: String,
    /// Magna Urbis's figures (hectares and counts), its clock left out.
    pub stats: BTreeMap<String, f64>,
    pub areas: Vec<Area>,
    pub ways: Vec<Vec<[f64; 2]>>,
    pub headlands: Vec<Vec<[f64; 2]>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Area {
    pub id: String,
    /// field, meadow, pasture, forest, orchard, garden, marsh or commons.
    pub kind: String,
    pub ring: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[f64; 2]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strip_angle_deg: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub strips: Vec<Vec<[f64; 2]>>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layout: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cultivation: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub enclosed: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub enclosure: String,
}

/// Whole centimetres.
fn cm(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Signed area of a ring.
#[must_use]
pub fn area_m2(ring: &[[f64; 2]]) -> f64 {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}

fn disc(at: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    (0..16).map(|k| (f64::from(k) * std::f64::consts::TAU / 16.0).sin_cos()).map(|(s, c)| [at[0] + r * c, at[1] + r * s]).collect()
}

/// The places of the site list; the dropped ones stand nowhere.
fn places(list: &Value, farm_people: f64) -> Result<Vec<Place>, String> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let point = |v: &Value| serde_json::from_value::<[f64; 2]>(v.clone());
    list["sites"]
        .as_array()
        .ok_or("site list: no sites")?
        .iter()
        .filter(|s| s["status"] != "dropped")
        .map(|s| {
            let key = text(&s["key"]);
            let at = point(&s["centre_m"]).map_err(|e| format!("site `{key}`: {e}"))?;
            let ring: Vec<[f64; 2]> = serde_json::from_value(s["footprint"].clone()).unwrap_or_default();
            let role = match s["kind"].as_str() {
                Some("town" | "hamlet") => Role::Settlement,
                Some("farm") => Role::Farm,
                _ => Role::Other,
            };
            let radius = s["radius_m"].as_f64().unwrap_or(0.0).max(15.0);
            Ok(Place {
                parent: text(&s["parent"]),
                culture: text(&s["culture"]),
                people: match role {
                    Role::Settlement => s["population"].as_f64().unwrap_or(0.0),
                    Role::Farm => farm_people,
                    Role::Other => 0.0,
                },
                ring: if ring.len() >= 3 { ring } else { disc(at, radius) },
                key,
                at,
                role,
            })
        })
        .collect()
}

/// A square planning grid in the guide, rows from the north (Magna Urbis's frame: x east, y south from the corner).
struct Window {
    frame: Frame,
    height: Vec<f32>,
    slope: Vec<f32>,
    water: Vec<u8>,
    hab: Vec<f32>,
    d_water: Vec<f32>,
    d_sea: Vec<f32>,
}

/// Per cell its nearest set cell of `mask` (`usize::MAX` without one), by passing the nearest known one to the
/// neighbours until nothing changes: exact but for rare ties.
fn nearest(mask: impl Fn(usize) -> bool, n: usize) -> Vec<usize> {
    let mut near: Vec<usize> = (0..n * n).map(|i| if mask(i) { i } else { usize::MAX }).collect();
    let d2 = |i: usize, j: usize| if j == usize::MAX { usize::MAX } else { (i % n).abs_diff(j % n).pow(2) + (i / n).abs_diff(j / n).pow(2) };
    let relax = |near: &mut Vec<usize>, i: usize, j: usize| {
        if d2(i, near[j]) < d2(i, near[i]) {
            near[i] = near[j];
        }
    };
    for _ in 0..2 {
        for i in 0..n * n {
            let (x, y) = (i % n, i / n);
            for (ok, back) in [(x > 0, 1), (y > 0, n), (x > 0 && y > 0, n + 1), (x + 1 < n && y > 0, n - 1)] {
                if ok {
                    relax(&mut near, i, i.wrapping_sub(back));
                }
            }
        }
        for i in (0..n * n).rev() {
            let (x, y) = (i % n, i / n);
            for (ok, on) in [(x + 1 < n, 1), (y + 1 < n, n), (x + 1 < n && y + 1 < n, n + 1), (x > 0 && y + 1 < n, n - 1)] {
                if ok {
                    relax(&mut near, i, i + on);
                }
            }
        }
    }
    near
}

impl Window {
    fn new(guide: &Guide, raster: &MuRaster, centre: [f64; 2], half: f64, cell: f64) -> Self {
        let n = (2.0 * half / cell).ceil() as usize;
        let width = n as f64 * cell;
        let frame = Frame { west_m: centre[0] - width / 2.0, north_m: centre[1] + width / 2.0, width_m: width, n, cell_m: cell };
        let pad = guide.sea_level_m as f32 - 50.0;
        let at = |i: usize| frame.centre(i % n, i / n);
        let height: Vec<f32> = (0..n * n).map(at).map(|p| guide.height_at(p[0], p[1]).unwrap_or(pad)).collect();
        // Off the map is sea: nobody farms it.
        let water: Vec<u8> = (0..n * n).map(at).map(|p| raster.frame.cell(p).map_or(roads::raster::SEA, |c| raster.water[c])).collect();
        let level: Vec<f32> =
            (0..n * n).map(at).map(|p| raster.frame.cell(p).map_or(guide.sea_level_m as f32, |c| raster.water_level[c])).collect();
        let slope = (0..n * n)
            .map(|i| {
                let (x, y) = (i % n, i / n);
                let (x0, x1, y0, y1) = (x.saturating_sub(1), (x + 1).min(n - 1), y.saturating_sub(1), (y + 1).min(n - 1));
                let d = |a: usize, b: usize, k: usize| f64::from(height[b] - height[a]) / (k.max(1) as f64 * cell);
                d(y * n + x0, y * n + x1, x1 - x0).hypot(d(y0 * n + x, y1 * n + x, y1 - y0)) as f32
            })
            .collect();
        let far = (width * std::f64::consts::SQRT_2) as f32;
        let away = |near: &[usize]| -> Vec<f32> {
            let d = |i: usize, j: usize| (((i % n).abs_diff(j % n).pow(2) + (i / n).abs_diff(j / n).pow(2)) as f64).sqrt() * cell;
            near.iter().enumerate().map(|(i, &j)| if j == usize::MAX { far } else { d(i, j) as f32 }).collect()
        };
        let (wet, sea) = (nearest(|i| water[i] != 0, n), nearest(|i| water[i] == roads::raster::SEA, n));
        let hab = (0..n * n).map(|i| if wet[i] == usize::MAX { far } else { height[i] - level[wet[i]] }).collect();
        let (d_water, d_sea) = (away(&wet), away(&sea));
        Self { frame, height, slope, water, hab, d_water, d_sea }
    }

    fn xy(&self, p: [f64; 2]) -> Value {
        let q = self.frame.to_local(p);
        json!({ "x": q.x, "y": q.y })
    }

    fn ring(&self, ring: &[[f64; 2]]) -> Value {
        ring.iter().map(|&p| self.xy(p)).collect()
    }
}

/// What every parish reads.
struct World {
    guide: Guide,
    raster: MuRaster,
    water: WaterFile,
    roads: Value,
    places: Vec<Place>,
}

impl World {
    /// The parish guide point `p` belongs to: the nearest settlement or farm speaks for it. Ties: the lowest key.
    fn owner(&self, p: [f64; 2]) -> Option<&str> {
        let farming = self.places.iter().filter(|q| q.role != Role::Other);
        let parish = |q: &'_ Place| if q.role == Role::Farm { q.parent.clone() } else { q.key.clone() };
        let nearest = farming.map(|q| (dist(q.at, p), parish(q))).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
        self.places.iter().map(|q| q.key.as_str()).find(|k| *k == nearest.1)
    }

    fn request(&self, main: &Place, w: &Window, r: &Recipe) -> (String, Vec<u8>) {
        let n = w.frame.n;
        let box_ = [w.frame.west_m, w.frame.north_m - w.frame.width_m, w.frame.west_m + w.frame.width_m, w.frame.north_m];
        let meets = |ps: &mut dyn Iterator<Item = [f64; 2]>| {
            let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for p in ps {
                b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
            }
            b[0] <= box_[2] && b[2] >= box_[0] && b[1] <= box_[3] && b[3] >= box_[1]
        };
        let segments = self.roads["segments"].as_array().cloned().unwrap_or_default();
        let roads: Vec<Value> = segments
            .iter()
            .filter_map(|s| {
                let path: Vec<[f64; 2]> = serde_json::from_value(s["points"].clone()).ok()?;
                meets(&mut path.iter().copied()).then(|| json!({ "path": w.ring(&path), "width": s["width_m"], "kind": s["class"] }))
            })
            .collect();
        let rivers: Vec<Value> = self
            .water
            .rivers
            .iter()
            .filter(|v| meets(&mut v.points.iter().map(|p| [p[0], p[1]])))
            .map(|v| json!({ "path": v.points.iter().map(|p| w.xy([p[0], p[1]])).collect::<Vec<_>>(), "width": v.points.iter().map(|p| p[2]).collect::<Vec<_>>() }))
            .collect();
        let lakes: Vec<Value> = self
            .water
            .lakes
            .iter()
            .filter(|l| meets(&mut l.outline.iter().copied()))
            .flat_map(|l| std::iter::once(&l.outline).chain(&l.holes))
            .map(|ring| w.ring(ring))
            .collect();
        let region = |p: &Place| json!([{ "outer": w.ring(&p.ring), "holes": [] }]);
        let near: Vec<&Place> = self.places.iter().filter(|p| p.key != main.key && meets(&mut p.ring.iter().copied())).collect();
        let mut settlements = vec![json!({ "key": main.key, "main": true, "center": w.xy(main.at), "population": main.people })];
        settlements.extend(near.iter().map(|p| {
            // Another parish's farm, a workplace, a ruin: ground in the way, with nobody to feed.
            let own = p.role == Role::Farm && p.parent == main.key;
            json!({ "key": p.key, "center": w.xy(p.at), "population": if own { p.people } else { 0.0 }, "detail": if own { "farmstead" } else { "" } })
        }));
        let footprints: BTreeMap<&str, Value> = near.iter().map(|p| (p.key.as_str(), region(p))).collect();
        let material = resolve_enclosure(&main.culture, Some(main.people as u32), &ParcelConfig::default()).field_material;
        // Water is crossed at a bridge or ford, waded where it is a brook, else it stops.
        let mut pass: Vec<u8> = w.water.iter().map(|&v| match v { 0 => 1, roads::raster::RIVER => 2, _ => 0 }).collect();
        for p in segments.iter().flat_map(|s| s["crossings"].as_array().into_iter().flatten()).flat_map(|c| c["points"].as_array().into_iter().flatten()) {
            if let Some(c) = serde_json::from_value(p.clone()).ok().and_then(|p| w.frame.cell(p)) {
                pass[c] = 3;
            }
        }
        let mut bytes = Vec::new();
        let mut planes = Vec::new();
        for (name, plane) in [("height", &w.height), ("slope", &w.slope), ("hab", &w.hab), ("dWater", &w.d_water), ("dSea", &w.d_sea)] {
            planes.push(json!({ "name": name, "offset": bytes.len(), "length": plane.len(), "kind": "f32" }));
            bytes.extend(plane.iter().flat_map(|v| v.to_le_bytes()));
        }
        for (name, plane) in [("water", &w.water), ("pass", &pass)] {
            planes.push(json!({ "name": name, "offset": bytes.len(), "length": plane.len(), "kind": "u8" }));
            bytes.extend(plane);
        }
        let header = json!({
            "operation": "rural", "seed": format!("{}:{}", r.seed.value, main.key), "w": n, "h": n, "cell": w.frame.cell_m,
            "mapSize": w.frame.width_m, "biome": r.biome.value, "seaLevel": self.guide.sea_level_m, "planes": planes,
            "travelFrom": w.frame.cell(main.at),
            "options": { "mapSize": w.frame.width_m, "culture": main.culture, "relief": r.relief.value },
            "geometry": { "roads": roads, "terrain": { "rivers": rivers, "lakes": lakes }, "settlements": settlements, "site": { "reserveRadius": 0 } },
            "plan": {
                "footprint": region(main), "population": main.people, "settlementFootprints": footprints, "farmsteads": false,
                "demandFarms": false, "fieldEnclosure": r.field_enclosure.value, "fieldMaterial": material, "cropSurplus": r.crop_surplus.value,
            },
        });
        (header.to_string(), bytes)
    }

    fn parish(&self, main: &Place, r: &Recipe) -> Result<Parish, String> {
        let at = |e: String| format!("parish `{}`: {e}", main.key);
        let reach = |p: &Place| dist(p.at, main.at) + if p.role == Role::Farm { r.farm_reach_m.value } else { r.place_reach_m.value };
        let own = self.places.iter().filter(|p| p.key == main.key || (p.role == Role::Farm && p.parent == main.key));
        let half = own.map(reach).fold(0.0, f64::max) + r.window_margin_m.value;
        let w = Window::new(&self.guide, &self.raster, main.at, half, r.cell_m.value);
        let (header, bytes) = self.request(main, &w, r);
        let reply = wire::decode_reply(&wire::execute(&header, &bytes).map_err(at)?).map_err(at)?;
        let ring = |v: &Value| -> Vec<[f64; 2]> {
            let p = |v: &Value| Some(w.frame.to_guide(magna_urbis_core::settlements::Point { x: v["x"].as_f64()?, y: v["y"].as_f64()? }).map(cm));
            v.as_array().map_or_else(Vec::new, |a| a.iter().filter_map(p).collect())
        };
        let rings = |v: &Value| v.as_array().map_or_else(Vec::new, |a| a.iter().map(ring).collect::<Vec<_>>());
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let layer = &reply["layer"];
        if layer["farmsteads"].as_array().is_some_and(|f| !f.is_empty()) {
            return Err(at("Magna Urbis built a farm of its own".into()));
        }
        // A piece belongs to the parish its middle lies in; strips go with their field.
        let ours = |ring: &[[f64; 2]]| {
            let k = ring.len().max(1) as f64;
            let mid = ring.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0] / k, m[1] + p[1] / k]);
            self.owner(mid) == Some(main.key.as_str())
        };
        let mut areas = Vec::new();
        for a in layer["areas"].as_array().into_iter().flatten() {
            let outer = ring(&a["poly"]);
            if r.leave.value.iter().any(|k| a["kind"] == k.as_str()) || outer.len() < 3 || area_m2(&outer).abs() < r.min_piece_m2.value || !ours(&outer) {
                continue;
            }
            areas.push(Area {
                id: format!("{}:{}", main.key, areas.len()),
                kind: text(&a["kind"]),
                ring: outer,
                holes: rings(&a["holes"]),
                // Magna Urbis's y runs south.
                strip_angle_deg: a["stripAngle"].as_f64().map(|v| cm((-v).to_degrees().rem_euclid(180.0))),
                strips: rings(&a["strips"]),
                layout: text(&a["fieldLayout"]),
                cultivation: text(&a["cultivation"]),
                enclosed: a["enclosed"] == true,
                enclosure: text(&a["enclosure"]),
            });
        }
        let lines = |v: &Value| rings(v).into_iter().filter(|l| l.len() >= 2 && ours(l)).collect();
        let stats = reply["stats"].as_object().into_iter().flatten();
        let stats = stats.filter(|(k, _)| !k.starts_with("ms.")).filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect();
        Ok(Parish { key: main.key.clone(), culture: main.culture.clone(), stats, areas, ways: lines(&layer["ways"]), headlands: lines(&layer["headlands"]) })
    }
}

/// The land use of the world folder `dir`; `only` names the parishes to run (none: all).
///
/// # Errors
/// Unreadable inputs, Magna Urbis's own errors.
pub fn run(dir: &Path, r: &Recipe, only: Option<&[&str]>) -> Result<Vec<Parish>, String> {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let parse = |name: &str| -> Result<Value, String> { serde_json::from_str(&read(name)?).map_err(|e| format!("{name}: {e}")) };
    let guide = Guide::load(dir)?;
    let water = WaterFile::load(&dir.join("water.json"))?.unwrap_or(WaterFile { format: roads::water::WATER_FORMAT, lakes: Vec::new(), rivers: Vec::new() });
    let (west, north, east, south) = guide.extent();
    let n = ((east - west).max(north - south) / r.cell_m.value).ceil() as usize;
    let raster = MuRaster::build(&guide, Some(&water), n, 50.0);
    let world = World { raster, water, roads: parse("roads.json")?, places: places(&parse(site_list(dir))?, r.farm_population.value)?, guide };
    let mut main: Vec<&Place> = world.places.iter().filter(|p| p.role == Role::Settlement && only.is_none_or(|o| o.contains(&p.key.as_str()))).collect();
    main.sort_by(|a, b| a.key.cmp(&b.key));
    main.into_iter().map(|p| world.parish(p, r)).collect()
}

/// The judged site list when there is one.
fn site_list(dir: &Path) -> &'static str {
    if dir.join("sites.valid.json").exists() { "sites.valid.json" } else { "sites.json" }
}

/// `landuse.json` text.
///
/// # Errors
/// An input that cannot be read for its hash.
pub fn to_json(dir: &Path, r: &Recipe, parishes: &[Parish]) -> Result<String, String> {
    let mut inputs = BTreeMap::new();
    for name in ["heights.f32", "water.json", site_list(dir), "roads.json"] {
        if let Ok(b) = std::fs::read(dir.join(name)) {
            inputs.insert(name, blake3::hash(&b).to_hex().to_string());
        }
    }
    let file = json!({
        "format": FORMAT, "producer": format!("worldgen-landuse {}", env!("CARGO_PKG_VERSION")), "seed": r.seed.value,
        "inputs": inputs, "covers": r.covers, "boundaries": r.boundaries, "parishes": parishes,
    });
    serde_json::to_string(&file).map(|s| s + "\n").map_err(|e| e.to_string())
}
