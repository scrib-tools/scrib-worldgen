//! Baked trees: sound, within budget, the same bytes on any number of threads.
use crate::common;
use trees::tree::Kind;

#[test]
fn the_recipes_of_the_repository_bake_sound_trees() {
    let (dir, plans) = (common::folder("full"), common::plans());
    let baked = trees::bake_all(&plans, &dir, None, &|_| {}).unwrap();
    assert_eq!(baked.len(), plans.len());
    for (tree, plan) in baked.iter().zip(&plans) {
        let bytes = std::fs::read(dir.join(&tree.file)).unwrap();
        assert_eq!(blake3::hash(&bytes).to_string(), tree.blake3);
        let summary = trees::check(&bytes).unwrap();
        assert_eq!(
            summary.tree.as_ref(),
            Some(&tree.tree),
            "read back as written"
        );

        let (budgets, lods) = (&plan.recipe.lods.triangles, &tree.tree.lods);
        assert_eq!(lods.len(), budgets.len() + 1, "{}", tree.file);
        for (lod, budget) in lods.iter().zip(budgets) {
            assert_eq!((lod.kind, lod.budget), (Kind::Mesh, *budget));
            assert!(lod.triangles <= *budget, "{}: {}", tree.file, lod.triangles);
        }
        assert_eq!(lods.last().unwrap().kind, Kind::Impostor);
        assert!(
            !tree.tree.capsules.is_empty(),
            "{}: a trunk to collide with",
            tree.file
        );
        assert!(tree.tree.trunk_radius_m > 0.0 && tree.tree.crown_radius_m > 0.0);
    }
}

/// Files and contents of a folder, by name.
fn contents(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            (
                path.file_name().unwrap().display().to_string(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn four_jobs_write_the_bytes_of_one() {
    let dir = common::folder("small-4-jobs");
    trees::bake_all(&common::small_plans(), &dir, Some(4), &|_| {}).unwrap();
    let (one, four) = (contents(&common::small().0), contents(&dir));
    assert_eq!(
        one.len(),
        7,
        "three recipes with two seeds, and the manifest"
    );
    for (a, b) in one.iter().zip(&four) {
        assert_eq!(a.0, b.0);
        assert!(a.1 == b.1, "{} differs", a.0);
    }
    assert_eq!(one.len(), four.len());
}

#[test]
fn another_seed_is_another_tree() {
    let trees = &common::small().1;
    for pair in trees.chunks(2) {
        let (a, b) = (&pair[0].tree, &pair[1].tree);
        assert_eq!((&a.species, a.seed, b.seed), (&b.species, 1, 2));
        // Not only the seed in the metadata: the shape.
        assert_ne!(a.height_m.to_bits(), b.height_m.to_bits(), "{}", a.species);
        assert_ne!(a.lods[0].triangles, b.lods[0].triangles, "{}", a.species);
    }
}

#[test]
fn a_level_over_its_budget_fails_the_bake() {
    let mut plan = common::plan("palm");
    (plan.recipe.impostor.frames, plan.recipe.impostor.frame_size) = (2, 16);
    // A trunk of three sides and one leaf take more than 4 triangles.
    plan.recipe.lods.triangles = vec![8000, 4];
    let dir = common::folder("over-budget");
    let error = trees::bake_all(&[plan], &dir, Some(1), &|_| {}).unwrap_err();
    assert!(
        error.contains("palm_1_a20") && error.contains("LOD1"),
        "{error}"
    );
    assert!(error.contains("over its budget of 4"), "{error}");
    assert!(contents(&dir).is_empty(), "nothing is written");
}

#[test]
fn one_id_twice_is_an_error() {
    let plan = common::plan("palm");
    let dir = common::folder("twice");
    let error = trees::bake_all(&[plan.clone(), plan], &dir, Some(1), &|_| {}).unwrap_err();
    assert!(error.contains("`palm`"), "{error}");
}
