//! `worldgen-trees bake <recipe.toml | folder>... --out <dir> [--jobs N]` and `worldgen-trees check <file.glb>...`.
use clap::{Parser, Subcommand};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use trees::{Plan, Tree};

/// Bake trees from species text files with Arbrume.
#[derive(Parser)]
#[command(version)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Bake every tree of the recipes: one checked .glb each, and manifest.json.
    Bake {
        /// Recipes, or folders of recipes (*.toml directly inside).
        #[arg(required = true)]
        recipes: Vec<PathBuf>,
        /// Output folder.
        #[arg(long)]
        out: PathBuf,
        /// Threads (default: every core). The bytes do not depend on it.
        #[arg(long)]
        jobs: Option<NonZeroUsize>,
    },
    /// Check .glb files: finite, indices in range, no degenerate triangle, unit normals, UVs, wind, budgets, capsules.
    Check {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
}

/// The line of a baked tree.
fn line(done: &Tree) -> String {
    let tree = &done.tree;
    let triangles: Vec<String> = tree
        .lods
        .iter()
        .map(|lod| lod.triangles.to_string())
        .collect();
    format!(
        "{} seed {} age {}: triangles {}, capsules {}, {} bytes, {} ms",
        tree.species,
        tree.seed,
        tree.age,
        triangles.join("/"),
        tree.capsules.len(),
        done.bytes,
        done.time.as_millis()
    )
}

fn bake(recipes: &[PathBuf], out: &Path, jobs: Option<NonZeroUsize>) -> Result<(), String> {
    let mut plans = Vec::new();
    for path in recipes {
        for file in trees::recipe_files(path)? {
            plans.push(Plan::load(&file)?);
        }
    }
    let done = trees::bake_all(&plans, out, jobs.map(NonZeroUsize::get), &|tree| {
        println!("{}", line(tree));
    })?;
    println!("worldgen-trees: {} trees -> {}", done.len(), out.display());
    Ok(())
}

fn check(files: &[PathBuf]) -> Result<(), String> {
    let mut failed = 0;
    for path in files {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        match trees::check(&bytes) {
            Ok(summary) => {
                let triangles: Vec<String> = summary
                    .meshes
                    .iter()
                    .map(|(_, count)| count.to_string())
                    .collect();
                let extent = if summary.tree.is_some() {
                    ""
                } else {
                    " (meshes only: no `scrib_tree`)"
                };
                println!(
                    "{}: ok{extent}, triangles {}",
                    path.display(),
                    triangles.join("/")
                );
            }
            Err(problems) => {
                failed += 1;
                for problem in problems {
                    println!("{}: {problem}", path.display());
                }
            }
        }
    }
    if failed > 0 {
        Err(format!("{failed} of {} files failed", files.len()))
    } else {
        Ok(())
    }
}

fn main() -> ExitCode {
    let result = match Args::parse().command {
        Command::Bake { recipes, out, jobs } => bake(&recipes, &out, jobs),
        Command::Check { files } => check(&files),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("worldgen-trees: {e}");
            ExitCode::FAILURE
        }
    }
}
