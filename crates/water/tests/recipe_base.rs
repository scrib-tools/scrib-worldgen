//! `base` in a recipe: a short file over a whole one, the shipped world recipes, and what is refused.
use std::fs;
use std::path::{Path, PathBuf};
use water::Recipe;

fn recipes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes")
}

#[test]
fn every_shipped_world_has_a_whole_water_recipe() {
    let mut seen = 0;
    for dir in fs::read_dir(recipes().join("worlds")).unwrap().map(|e| e.unwrap().path()) {
        let (r, _) = Recipe::load(&dir.join("water.toml")).unwrap();
        assert!(r.lake_lip_m.is_some() && r.breach_m.is_some(), "{}", dir.display());
        seen += 1;
    }
    assert!(seen >= 2);
}

#[test]
fn a_base_is_laid_under_and_misuse_is_refused() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("recipe_base");
    fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    fs::copy(recipes().join("water-x10s.toml"), dir.join("whole.toml")).unwrap();
    write("own.toml", "base = \"whole.toml\"\n[climate.temperature]\nvalue = 3.0\nsource = \"test\"\n");
    let (whole, own) = (Recipe::load(&dir.join("whole.toml")).unwrap().0, Recipe::load(&dir.join("own.toml")).unwrap().0);
    assert!((own.climate.temperature.value - 3.0).abs() < 1e-9);
    assert_eq!(own.climate.temperature.unit, whole.climate.temperature.unit);
    assert_eq!(own.seed.value, whole.seed.value);
    write("unsourced.toml", "base = \"whole.toml\"\n[climate.temperature]\nvalue = 3.0\n");
    assert!(Recipe::load(&dir.join("unsourced.toml")).unwrap_err().contains("source"));
    write("round.toml", "base = \"round.toml\"\n");
    assert!(Recipe::load(&dir.join("round.toml")).unwrap_err().contains("itself"));
}
