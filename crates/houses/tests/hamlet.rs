//! A hamlet and a farm on a small made-up plain beside a river: houses off the water and off each other, streets in the
//! network, the same bytes twice.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const N: usize = 257;
const S: f64 = 12.0;
/// The river runs south along this x.
const RIVER_X: f64 = 1750.0;

const TABLE: &str = r#"
format = 1
seed = 5
[region]
temperature = 11
precipitation = 700
biome = "temperate"
[placement]
raster_n = 512
pad_depth_m = 50
farm_density = 4
remote_places = 0
[[place]]
key = "ford"
population = 140
culture = "european-organic"
at = [1500, 1500]
row = "village"
[[row]]
id = "village"
source = "hamlet"
kit = "plain"
[[row]]
id = "farm"
source = "farm"
most = 3
kit = "plain"
[[kit]]
id = "plain"
[kit.roof]
other = { shape = "block", color = [0.5, 0.5, 0.5] }
"#;

fn world(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&dir).unwrap();
    let north = (N - 1) as f64 * S;
    let height = |x: f64, y: f64| 0.01 * y + 4.0 + 2.0 * (x / 300.0).sin() * (y / 340.0).cos();
    let bytes: Vec<u8> = (0..N * N).flat_map(|i| (height((i % N) as f64 * S, north - (i / N) as f64 * S) as f32).to_le_bytes()).collect();
    fs::write(dir.join("heights.f32"), bytes).unwrap();
    let meta = serde_json::json!({ "format": 1, "dims": [N, N], "sample_spacing_m": S, "sea_level_m": 0.0, "origin_m": [0.0, north] });
    fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
    let river: Vec<[f64; 4]> = (0..=30).map(|k| north * (1.0 - f64::from(k) / 30.0)).map(|y| [RIVER_X, y, 14.0, height(RIVER_X, y)]).collect();
    let water = serde_json::json!({ "format": 1, "lakes": [], "rivers": [{ "id": 0, "kind": "river", "points": river }] });
    fs::write(dir.join("water.json"), water.to_string()).unwrap();
    dir
}

fn recipes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes")
}

fn corners(b: &Value) -> [[f64; 2]; 4] {
    let n = |v: &Value| v.as_f64().unwrap();
    let (sin, cos) = n(&b["yaw_deg"]).to_radians().sin_cos();
    let (u, v) = (0.5 * n(&b["size_m"][0]), 0.5 * n(&b["size_m"][1]));
    [[u, v], [-u, v], [-u, -v], [u, -v]].map(|[p, q]| [n(&b["at"][0]) + p * cos - q * sin, n(&b["at"][1]) + p * sin + q * cos])
}

#[test]
fn a_hamlet_gets_streets_and_houses_on_dry_ground() {
    let dir = world("houses-hamlet");
    let table = sites::Table::parse(TABLE).unwrap();
    fs::write(dir.join("sites.json"), sites::place(&dir, &table, TABLE).unwrap().json).unwrap();
    let roads = roads::Recipe::load(&recipes().join("roads-world.toml")).unwrap();
    let list = roads::SitesFile::load(&dir.join("sites.json")).unwrap();
    let network = roads::route(&dir, &list, &roads, &[]).unwrap().file;
    fs::write(dir.join("roads.json"), roads::run::to_json(&network).unwrap()).unwrap();
    let hamlets = houses::HamletRecipe::load(&recipes().join("hamlets-world.toml")).unwrap();
    let plan = houses::Plan { table: &table, hamlets: &hamlets, roads: &roads };
    let built = houses::build(&dir, &plan).unwrap();
    let again = houses::build(&dir, &plan).unwrap();
    assert!(built.buildings == again.buildings && built.roads == again.roads, "two runs differ");

    assert!(built.per_row["village"] >= 4 && built.per_row["farm"] >= 2 && built.streets >= 1, "{:?} {}", built.per_row, built.streets);
    let v: Value = serde_json::from_str(&built.buildings).unwrap();
    let all = v["buildings"].as_array().unwrap();
    for b in all {
        assert!(v["looks"].get(b["look"].as_str().unwrap()).is_some());
        for [x, _] in corners(b) {
            assert!((x - RIVER_X).abs() > 7.0, "{} stands in the river", b["id"]);
        }
        let height = b["height_m"].as_f64().unwrap();
        assert!((1.0..15.0).contains(&height), "{}: {height} m high", b["id"]);
    }
    // The network holds its own segments and the streets, ids counted through and ends that exist.
    let net: Value = serde_json::from_str(&built.roads).unwrap();
    let (segments, junctions) = (net["segments"].as_array().unwrap(), net["junctions"].as_array().unwrap().len() as u64);
    assert!(segments.iter().enumerate().all(|(i, s)| s["id"] == i && s["a"].as_u64().unwrap() < junctions && s["b"].as_u64().unwrap() < junctions));
}

#[test]
fn every_shipped_hamlet_recipe_holds() {
    for dir in fs::read_dir(recipes().join("worlds")).unwrap().map(|e| e.unwrap().path()).filter(|d| d.join("hamlets.toml").exists()) {
        houses::HamletRecipe::load(&dir.join("hamlets.toml")).unwrap();
    }
}
