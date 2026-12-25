//! `worldgen-sites`: hamlets, farms and lone places on a guide, placed by Magna Urbis from one table (Scrib
//! `superfargoth/docs/specs/sites.md`, WG-P1b).
//!
//! In: a guide folder (heights, `water.json`) and `sites.toml` ([`table::Table`]). Out: `sites.json` format 2, guide
//! frame metres (x east, y north), read by `worldgen-roads`, `settle` and Scrib's `sf_worldgen::sites`. Magna Urbis
//! (github.com/dunkean/magna-urbis, AGPL-3.0-only) does all the placing (`settlements/mod.rs` `Terrain::place` in list
//! mode: a `[[place]]` with `at` stands there, one without is put where Magna Urbis scores best); a `[[row]]` says
//! which of the farms, workplaces and lone places it finds are kept, how many, on which ground, and what each becomes.
// Grid and geometry code: short coordinate names (x, y, s, g) read best.
#![allow(clippy::many_single_char_names)]
pub mod place;
pub mod table;

pub use place::{Placed, SITES_FORMAT, install_pack, place};
pub use table::Table;
