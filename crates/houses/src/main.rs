//! `worldgen-houses --guide <dir> --table <sites.toml> --hamlets <hamlets.toml> --roads <roads.toml>`.
use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

/// Lay out a world's hamlets and write the houses of all its places (`buildings.json`, streets into `roads.json`).
#[derive(Parser)]
#[command(version)]
struct Args {
    /// World folder with sites.json and roads.json; `buildings.json` and the new `roads.json` go into it.
    #[arg(long)]
    guide: PathBuf,
    /// The site table sites.json was made from.
    #[arg(long)]
    table: PathBuf,
    /// The hamlets' recipe.
    #[arg(long)]
    hamlets: PathBuf,
    /// The roads recipe roads.json was made with.
    #[arg(long)]
    roads: PathBuf,
}

fn run(args: &Args) -> Result<(), String> {
    let at = |e: String| format!("{}: {e}", args.table.display());
    let text = std::fs::read_to_string(&args.table).map_err(|e| at(e.to_string()))?;
    let table = sites::Table::parse(&text).map_err(at)?;
    let (hamlets, roads) = (houses::HamletRecipe::load(&args.hamlets)?, roads::Recipe::load(&args.roads)?);
    let built = houses::build(&args.guide, &houses::Plan { table: &table, hamlets: &hamlets, roads: &roads })?;
    for (name, text) in [("buildings.json", &built.buildings), ("roads.json", &built.roads)] {
        std::fs::write(args.guide.join(name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    println!("worldgen-houses: houses {:?}, {} left out in water, {} streets -> {}", built.per_row, built.in_water, built.streets, args.guide.display());
    Ok(())
}

fn main() -> ExitCode {
    match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("worldgen-houses: {e}");
            ExitCode::FAILURE
        }
    }
}
