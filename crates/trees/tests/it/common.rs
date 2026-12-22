//! Recipes of the repository and small bakes of them.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use trees::{Plan, Tree};

/// The recipes of the repository.
pub fn plans() -> Vec<Plan> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes/trees");
    let files = trees::recipe_files(&folder).unwrap();
    files.iter().map(|file| Plan::load(file).unwrap()).collect()
}

/// The recipe `id` of the repository.
pub fn plan(id: &str) -> Plan {
    plans().into_iter().find(|p| p.recipe.id == id).unwrap()
}

/// The recipes with a tiny impostor, by far the slowest part of a bake, and two seeds.
pub fn small_plans() -> Vec<Plan> {
    let mut plans = plans();
    for plan in &mut plans {
        (plan.recipe.impostor.frames, plan.recipe.impostor.frame_size) = (2, 16);
        plan.recipe.trees.seeds = vec![1, 2];
    }
    plans
}

/// An empty folder for the output of the test `name`.
pub fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    dir
}

/// `small_plans` baked once for all tests on one thread: the folder and its trees.
pub fn small() -> &'static (PathBuf, Vec<Tree>) {
    static BAKED: OnceLock<(PathBuf, Vec<Tree>)> = OnceLock::new();
    BAKED.get_or_init(|| {
        let dir = folder("small-1-job");
        let trees = trees::bake_all(&small_plans(), &dir, Some(1), &|_| {}).unwrap();
        (dir, trees)
    })
}

/// The bytes of a small sound tree of `species`.
pub fn glb(species: &str) -> Vec<u8> {
    let (dir, trees) = small();
    let tree = trees.iter().find(|t| t.tree.species == species).unwrap();
    std::fs::read(dir.join(&tree.file)).unwrap()
}
