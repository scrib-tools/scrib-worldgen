//! `worldgen-sites --guide <dir> --table <sites.toml> --out <sites.json>`.
use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

/// Place hamlets, farms and lone places on a guide with Magna Urbis.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Guide folder (format 1: meta.json, heights.f32; optional water.json).
    #[arg(long)]
    guide: PathBuf,
    /// Site table (TOML).
    #[arg(long)]
    table: PathBuf,
    /// Output file (sites.json, format 2).
    #[arg(long)]
    out: PathBuf,
}

fn run(args: &Args) -> Result<(), String> {
    let at = |e: String| format!("{}: {e}", args.table.display());
    let text = std::fs::read_to_string(&args.table).map_err(|e| at(e.to_string()))?;
    let table = sites::Table::parse(&text).map_err(at)?;
    sites::install_pack(&table).map_err(at)?;
    let placed = sites::place(&args.guide, &table, &text)?;
    std::fs::write(&args.out, &placed.json).map_err(|e| format!("{}: {e}", args.out.display()))?;
    for w in &placed.warnings {
        eprintln!("warning: {w}");
    }
    println!("worldgen-sites: {:?}; left out {:?} -> {}", placed.kept, placed.left_out, args.out.display());
    Ok(())
}

fn main() -> ExitCode {
    match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("worldgen-sites: {e}");
            ExitCode::FAILURE
        }
    }
}
