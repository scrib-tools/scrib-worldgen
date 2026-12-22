//! A bake: every tree of the given recipes, in parallel, and the manifest.
use crate::bake::{Baked, bake, name};
use crate::recipe::Plan;
use crate::tree::ScribTree;
use arbrume_gen::{TextureCache, run_batch};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A tree that was written.
#[derive(Clone, Debug)]
pub struct Tree {
    pub file: String,
    pub bytes: usize,
    pub blake3: String,
    pub tree: ScribTree,
    pub time: Duration,
}

/// `manifest.json`: the files of one bake, by name. No times, so equal bakes give equal manifests.
#[derive(Serialize)]
struct Manifest<'a> {
    format: u32,
    files: Vec<ManifestFile<'a>>,
}

#[derive(Serialize)]
struct ManifestFile<'a> {
    file: &'a str,
    blake3: &'a str,
    bytes: usize,
    species: &'a str,
    seed: u64,
    age: u16,
}

/// The recipes `path` stands for: itself, or every `.toml` directly in that folder, by name.
///
/// # Errors
/// An unreadable folder, or one without recipes.
pub fn recipe_files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if !path.is_dir() {
        return Ok(vec![path.to_path_buf()]);
    }
    let at = |e: std::io::Error| format!("{}: {e}", path.display());
    let entries = std::fs::read_dir(path)
        .map_err(at)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(at)?;
    let mut files: Vec<PathBuf> = entries.iter().map(std::fs::DirEntry::path).collect();
    files.retain(|file| file.is_file() && file.extension().is_some_and(|e| e == "toml"));
    files.sort();
    if files.is_empty() {
        Err(format!("{}: no recipe (*.toml)", path.display()))
    } else {
        Ok(files)
    }
}

/// Bake every tree of `plans` into the folder `out` on `jobs` threads (all cores when `None`); `done` hears of each
/// tree as it is written. The result is in the order of the recipes, whatever the number of threads.
///
/// # Errors
/// Two recipes with one id, or the problems of every tree that failed: the others are written, the manifest is not.
pub fn bake_all(
    plans: &[Plan],
    out: &Path,
    jobs: Option<usize>,
    done: &(dyn Fn(&Tree) + Sync),
) -> Result<Vec<Tree>, String> {
    let mut ids = BTreeSet::new();
    if let Some(twice) = plans.iter().find(|plan| !ids.insert(&plan.recipe.id)) {
        return Err(format!("two recipes have the id `{}`", twice.recipe.id));
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut trees = Vec::new();
    for plan in plans {
        for &seed in &plan.recipe.trees.seeds {
            trees.extend(plan.recipe.trees.ages.iter().map(|&age| (plan, seed, age)));
        }
    }
    let textures = Arc::new(TextureCache::default());
    // 0 lets rayon take every core.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs.unwrap_or(0))
        .build()
        .map_err(|e| e.to_string())?;
    let results = pool.install(|| {
        run_batch(trees.len(), |generator, _, index| {
            generator.set_textures(Some(Arc::clone(&textures)));
            let (plan, seed, age) = trees[index];
            let file = format!("{}.glb", name(&plan.recipe.id, seed, age));
            let start = Instant::now();
            let tree = bake(generator, plan, seed, age)
                .and_then(|baked| save(out, file.clone(), baked, start))
                .map_err(|e| format!("{file}: {e}"))?;
            done(&tree);
            Ok(tree)
        })
    });
    let (written, failed): (Vec<_>, Vec<_>) = results.into_iter().partition(Result::is_ok);
    let failed: Vec<String> = failed.into_iter().filter_map(Result::err).collect();
    if !failed.is_empty() {
        return Err(failed.join("\n"));
    }
    let written: Vec<Tree> = written.into_iter().flatten().collect();
    write_manifest(out, &written)?;
    Ok(written)
}

fn save(out: &Path, file: String, baked: Baked, start: Instant) -> Result<Tree, String> {
    std::fs::write(out.join(&file), &baked.glb).map_err(|e| e.to_string())?;
    Ok(Tree {
        file,
        bytes: baked.glb.len(),
        blake3: blake3::hash(&baked.glb).to_string(),
        tree: baked.tree,
        time: start.elapsed(),
    })
}

fn write_manifest(out: &Path, trees: &[Tree]) -> Result<(), String> {
    let mut files: Vec<ManifestFile> = trees
        .iter()
        .map(|t| ManifestFile {
            file: &t.file,
            blake3: &t.blake3,
            bytes: t.bytes,
            species: &t.tree.species,
            seed: t.tree.seed,
            age: t.tree.age,
        })
        .collect();
    files.sort_by_key(|entry| entry.file);
    let mut json =
        serde_json::to_string_pretty(&Manifest { format: 1, files }).map_err(|e| e.to_string())?;
    json.push('\n');
    let path = out.join("manifest.json");
    std::fs::write(&path, json).map_err(|e| format!("{}: {e}", path.display()))
}
