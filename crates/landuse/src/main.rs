//! `worldgen-landuse --guide <dir> --recipe <landuse.toml>`: writes `<dir>/landuse.json`.
use clap::Parser;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

/// Fields, pastures and field ways round a world's farming places.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// World folder with water.json, sites.json and roads.json; `landuse.json` goes into it.
    #[arg(long)]
    guide: PathBuf,
    /// Recipe (TOML).
    #[arg(long)]
    recipe: PathBuf,
}

fn run(args: &Args) -> Result<(), String> {
    let recipe = landuse::Recipe::load(&args.recipe)?;
    let parishes = landuse::run(&args.guide, &recipe, None)?;
    std::fs::write(args.guide.join("landuse.json"), landuse::to_json(&args.guide, &recipe, &parishes)?).map_err(|e| format!("landuse.json: {e}"))?;
    for p in &parishes {
        let mut ha: BTreeMap<&str, f64> = BTreeMap::new();
        for a in &p.areas {
            *ha.entry(&a.kind).or_default() += landuse::area_m2(&a.ring).abs() / 1e4;
        }
        let ha: Vec<String> = ha.iter().map(|(k, v)| format!("{k} {v:.0} ha")).collect();
        println!("worldgen-landuse: {}: {} areas ({}), {} ways", p.key, p.areas.len(), ha.join(", "), p.ways.len());
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("worldgen-landuse: {e}");
            ExitCode::FAILURE
        }
    }
}
