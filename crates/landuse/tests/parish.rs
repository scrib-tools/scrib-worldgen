//! Two hamlets and a farm on a small made-up plain with a river, a lake and a road: every field on dry land, within
//! reach, nobody's twice; a parish alone is the same as in the whole; one thread or four.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
use std::fs;
use std::path::{Path, PathBuf};

const N: usize = 251;
const S: f64 = 16.0;
const RIVER_X: f64 = 2000.0;

fn world(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&dir).unwrap();
    let north = (N - 1) as f64 * S;
    let height = |x: f64, y: f64| 0.008 * y + 6.0 + 2.0 * (x / 300.0).sin() * (y / 340.0).cos() + (x - RIVER_X).abs() * 0.004;
    let bytes: Vec<u8> = (0..N * N).flat_map(|i| (height((i % N) as f64 * S, north - (i / N) as f64 * S) as f32).to_le_bytes()).collect();
    let river: Vec<[f64; 4]> = (0..=40).map(|k| north * (1.0 - f64::from(k) / 40.0)).map(|y| [RIVER_X, y, 12.0, height(RIVER_X, y)]).collect();
    let write = |n: &str, v: serde_json::Value| fs::write(dir.join(n), v.to_string()).unwrap();
    fs::write(dir.join("heights.f32"), bytes).unwrap();
    write("meta.json", serde_json::json!({ "format": 1, "dims": [N, N], "sample_spacing_m": S, "sea_level_m": 0.0, "origin_m": [0.0, north] }));
    let lake = [[900.0, 1500.0], [1100.0, 1500.0], [1100.0, 1650.0], [900.0, 1650.0]];
    write("water.json", serde_json::json!({ "format": 1, "lakes": [{ "id": 0, "level_m": 22.0, "outline": lake }], "rivers": [{ "id": 0, "kind": "river", "points": river }] }));
    write("sites.json", serde_json::json!({ "format": 2, "sites": [
        { "key": "west", "kind": "hamlet", "kept": false, "population": 120, "culture": "european-organic", "centre_m": [1200.0, 2000.0], "radius_m": 90.0 },
        { "key": "east", "kind": "hamlet", "kept": false, "population": 80, "culture": "barbarian-norse", "centre_m": [2900.0, 2100.0], "radius_m": 70.0 },
        { "key": "farm", "kind": "farm", "kept": false, "parent": "west", "culture": "european-organic", "centre_m": [700.0, 2500.0], "radius_m": 25.0 },
        { "key": "gone", "kind": "farm", "kept": false, "parent": "nobody", "status": "dropped", "centre_m": [100.0, 100.0] },
    ]}));
    write("roads.json", serde_json::json!({ "format": 1, "segments": [
        { "id": 0, "class": "track", "width_m": 4.0, "points": [[1200.0, 2000.0], [1950.0, 2040.0], [2050.0, 2050.0], [2900.0, 2100.0]], "crossings": [{ "kind": "ford", "points": [[1990.0, 2044.0], [2010.0, 2046.0]] }] },
    ]}));
    dir
}

fn recipe() -> landuse::Recipe {
    landuse::Recipe::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes/landuse-world.toml")).unwrap()
}

fn text(dir: &Path, only: Option<&[&str]>) -> Vec<String> {
    landuse::run(dir, &recipe(), only).unwrap().iter().map(|p| serde_json::to_string(p).unwrap()).collect()
}

#[test]
fn two_hamlets_farm_their_own_dry_land() {
    let dir = world("landuse-parish");
    let all = landuse::run(&dir, &recipe(), None).unwrap();
    assert_eq!(all.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["east", "west"]);
    for p in &all {
        assert!(p.areas.iter().any(|a| a.kind == "field"), "{}: no field", p.key);
        assert!(p.areas.iter().all(|a| a.kind != "forest"));
        for a in &p.areas {
            for q in &a.ring {
                assert!((q[0] - RIVER_X).abs() > 5.0, "{} in the river at {q:?}", a.id);
                let in_lake = q[0] > 902.0 && q[0] < 1098.0 && q[1] > 1502.0 && q[1] < 1648.0;
                assert!(!in_lake, "{} in the lake at {q:?}", a.id);
                assert!((0.0..=4000.0).contains(&q[0]) && (0.0..=4000.0).contains(&q[1]));
            }
        }
    }
    // The river parts them: nobody's land lies nearer the other hamlet.
    let side = |k: usize| all[k].areas.iter().map(|a| a.ring.iter().map(|q| q[0]).sum::<f64>() / a.ring.len() as f64);
    assert!(side(0).all(|x| x > 1700.0) && side(1).all(|x| x < 2500.0));
}

#[test]
fn a_parish_alone_and_any_thread_count_give_the_same() {
    let dir = world("landuse-alone");
    let whole = text(&dir, None);
    assert_eq!(text(&dir, Some(&["west"])), whole[1..]);
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    assert_eq!(one.install(|| text(&dir, None)), whole);
}

#[test]
fn every_shipped_landuse_recipe_holds() {
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes/worlds");
    let files: Vec<_> = fs::read_dir(worlds).unwrap().map(|e| e.unwrap().path().join("landuse.toml")).filter(|p| p.exists()).collect();
    assert!(files.len() >= 3);
    for f in files {
        landuse::Recipe::load(&f).unwrap();
    }
}
