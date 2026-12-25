//! Places and roads on a small made-up island: the table's rules hold, two runs give the same bytes, and the road tool
//! ends a track at every place that wants one.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const N: usize = 257;
const S: f64 = 16.0;

/// A plain rising from a south coast to a steep ridge in the north.
fn height(x: f64, y: f64) -> f64 {
    let plain = 0.02 * (y - 300.0) + 3.0 * (x / 260.0).sin() * (y / 310.0).cos();
    let ridge = 260.0 * (-((y - 3500.0) / 260.0).powi(2)).exp() * (1.0 + 0.3 * (x / 420.0).sin());
    plain + ridge
}

fn guide(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&dir).unwrap();
    let north = (N - 1) as f64 * S;
    let bytes: Vec<u8> = (0..N * N).flat_map(|i| (height((i % N) as f64 * S, north - (i / N) as f64 * S) as f32).to_le_bytes()).collect();
    fs::write(dir.join("heights.f32"), bytes).unwrap();
    let meta = serde_json::json!({ "format": 1, "dims": [N, N], "sample_spacing_m": S, "sea_level_m": 0.0, "origin_m": [0.0, north] });
    fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
    dir
}

const TABLE: &str = r#"
format = 1
seed = 3
[region]
temperature = 11
precipitation = 700
biome = "temperate"
[placement]
raster_n = 256
pad_depth_m = 50
farm_density = 4
remote_places = 10
[[place]]
key = "ford"
population = 120
culture = "european-organic"
at = [1500, 1200]
row = "village"
[[place]]
key = "anywhere"
population = 60
culture = "european-organic"
row = "village"
[[row]]
id = "village"
source = "hamlet"
[[row]]
id = "farm"
source = "farm"
most = 5
slope_max_deg = 15
distance_m = { same = 300 }
altitude_m = [5, 80]
[[row]]
id = "lone"
source = "remote"
most = 2
"#;

fn run(dir: &Path) -> (String, Value) {
    let placed = sites::place(dir, &sites::Table::parse(TABLE).unwrap(), TABLE).unwrap();
    let v = serde_json::from_str(&placed.json).unwrap();
    (placed.json, v)
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

#[test]
fn the_table_says_which_and_where() {
    let dir = guide("sites-table");
    let (text, v) = run(&dir);
    assert_eq!(text, run(&dir).0);
    let all = v["sites"].as_array().unwrap();
    let of = |row: &str| all.iter().filter(|s| s["row"] == row).collect::<Vec<_>>();
    assert_eq!(of("village").len(), 2);
    let ford = all.iter().find(|s| s["key"] == "ford").unwrap();
    assert!((xy(&ford["centre_m"])[0] - 1500.0).abs() < 0.02 && (xy(&ford["centre_m"])[1] - 1200.0).abs() < 0.02);
    let farms = of("farm");
    assert!((1..=5).contains(&farms.len()) && of("lone").len() <= 2, "{} farms", farms.len());
    for f in &farms {
        let [x, y] = xy(&f["centre_m"]);
        assert!((5.0..=80.0).contains(&height(x, y).round()), "a farm at {x} {y}");
        assert!(farms.iter().all(|g| g["key"] == f["key"] || (xy(&g["centre_m"])[0] - x).hypot(xy(&g["centre_m"])[1] - y) >= 300.0));
        // The buildings came over into the guide's frame with their site.
        let ring = f["buildings"][0]["ring"].as_array().unwrap();
        assert!(ring.iter().all(|p| (xy(p)[0] - x).hypot(xy(p)[1] - y) < 200.0));
    }
    // Every other workplace has no row here.
    assert!(all.iter().all(|s| ["village", "farm", "lone"].contains(&s["row"].as_str().unwrap())));
}

#[test]
fn a_track_ends_at_every_place_that_wants_one() {
    let dir = guide("sites-roads");
    fs::write(dir.join("sites.json"), run(&dir).0).unwrap();
    let list = roads::SitesFile::load(&dir.join("sites.json")).unwrap();
    let mut recipe = roads::Recipe::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes/roads-world.toml")).unwrap();
    (recipe.raster_n.value, recipe.grid.value) = (256, 256);
    let net = roads::route(&dir, &list, &recipe, &[]).unwrap().file;
    assert!(net.unreachable.is_empty(), "{:?}", net.unreachable);
    let (towns, tied) = list.split();
    assert_eq!(towns.sites.len(), 2);
    assert!(!tied.is_empty());
    for s in tied {
        let at = s.access.unwrap();
        let near = net.segments.iter().flat_map(|g| &g.points).map(|p| (p[0] - at[0]).hypot(p[1] - at[1])).fold(f64::INFINITY, f64::min);
        assert!(near < 2.0 * net.routing_cell_m, "{}: {near:.0} m from any road", s.key);
    }
}

#[test]
fn a_table_that_does_not_hold_is_refused() {
    let bad = |from: &str, to: &str| sites::Table::parse(&TABLE.replace(from, to)).unwrap_err();
    assert!(bad("row = \"village\"\n[[row]]", "row = \"town\"\n[[row]]").contains("no hamlet row"));
    assert!(bad("id = \"lone\"", "id = \"farm\"").contains("differ"));
    assert!(bad("most = 2", "mots = 2").contains("mots"));
    assert!(bad("key = \"anywhere\"", "key = \"ford\"").contains("differ"));
}

#[test]
fn every_shipped_table_holds() {
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes/worlds");
    for dir in fs::read_dir(worlds).unwrap().map(|e| e.unwrap().path()).filter(|d| d.join("sites.toml").exists()) {
        sites::Table::parse(&fs::read_to_string(dir.join("sites.toml")).unwrap()).unwrap();
        roads::Recipe::load(&dir.join("roads.toml")).unwrap();
    }
}
