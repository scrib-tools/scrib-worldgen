//! Recipes: the ones of the repository parse, mistakes are named.
use crate::common;
use trees::Recipe;

const GOOD: &str = r#"
format = 1
id = "test"
growth = { preset = "shrub", overrides = { "foliage.length" = 0.1 } }
trees = { seeds = [1, 2], ages = [5], scale = 1.0 }
lods = { triangles = [900, 300], tolerance_m = 0.01, tolerance_exponent = 1.0, radius_factor = 0.5 }
impostor = { frames = 4, frame_size = 64 }
capsules = { min_radius_m = 0.05, tolerance_m = 0.05, max_count = 4, max_order = 1 }
"#;

#[test]
fn the_recipes_of_the_repository_parse() {
    let plans = common::plans();
    assert!(plans.len() >= 3);
}

#[test]
fn a_mistake_is_an_error_that_names_the_key() {
    Recipe::parse(GOOD).unwrap();
    let cases = [
        ("format = 1", "format = 2", "`format`"),
        ("format = 1", "format = 1\nheigth = 3", "heigth"),
        ("scale = 1.0", "scale = 1.0, sede = 1", "sede"),
        ("max_order = 1", "max_order = 1, radius = 1.0", "radius"),
        ("scale = 1.0", "scale = nan", "`trees.scale`"),
        ("id = \"test\"", "id = \"a/b\"", "`id`"),
        (
            "preset = \"shrub\"",
            "preset = \"shrub\", file = \"x.toml\"",
            "`growth`",
        ),
        ("preset = \"shrub\", ", "", "`growth`"),
        ("seeds = [1, 2]", "seeds = [1, 1]", "`trees.seeds`"),
        ("ages = [5]", "ages = [0]", "`trees.ages`"),
        ("[900, 300]", "[300, 900]", "`lods.triangles`"),
        ("[900, 300]", "[]", "`lods.triangles`"),
        (
            "tolerance_m = 0.01",
            "tolerance_m = 0.0",
            "`lods.tolerance_m`",
        ),
        (
            "tolerance_exponent = 1.0",
            "tolerance_exponent = -1.0",
            "`lods.tolerance_exponent`",
        ),
        (
            "radius_factor = 0.5",
            "radius_factor = 11.0",
            "`lods.radius_factor`",
        ),
        ("frames = 4", "frames = 5", "`impostor.frames`"),
        (
            "frame_size = 64",
            "frame_size = 1024",
            "`impostor.frame_size`",
        ),
        (
            "min_radius_m = 0.05",
            "min_radius_m = 0.0",
            "`capsules.min_radius_m`",
        ),
        ("max_count = 4", "max_count = 1000", "`capsules.max_count`"),
    ];
    for (from, to, named) in cases {
        let text = GOOD.replacen(from, to, 1);
        assert_ne!(text, GOOD, "{from}");
        let error = Recipe::parse(&text).unwrap_err();
        assert!(error.contains(named), "{to}: {error}");
    }
}

#[test]
fn a_file_is_loaded_with_its_growth_species() {
    let dir = common::folder("recipes");
    std::fs::create_dir_all(&dir).unwrap();
    let load = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        trees::Plan::load(&path)
    };
    let plan = load("test.toml", GOOD).unwrap();
    assert!(
        (plan.species.foliage.length - 0.1).abs() < 1e-6,
        "the override"
    );
    let error = load("other.toml", GOOD).unwrap_err();
    assert!(
        error.contains("other.toml") && error.contains("`id`"),
        "{error}"
    );
    let error = load("test.toml", &GOOD.replace("shrub", "no_such")).unwrap_err();
    assert!(error.contains("no_such"), "{error}");
    let error = load(
        "test.toml",
        &GOOD.replace("foliage.length", "foliage.lenght"),
    )
    .unwrap_err();
    assert!(error.contains("lenght"), "{error}");
    let empty = dir.join("growth");
    std::fs::create_dir(&empty).unwrap();
    let error = trees::recipe_files(&empty).unwrap_err();
    assert!(error.contains("no recipe"), "{error}");
}
