# Vendored Arbrume

Trees and plants are Arbrume, a procedural plant generator (`docs/specs/trees.md` "Reuse check"). This folder is a
copy of its library crates. A behaviour we miss is added **inside this copy**, generic and data-driven, and listed
below; nothing is rewritten.

- Upstream: <https://github.com/arbrume/arbrume>
- Commit: `2bd5dd2458eedf45dcc75e8c0b9e027f4a218253` (upstream HEAD, 2026-12-22; vendored the same day)
- Licence: GPL-3.0-or-later (`LICENSE`, `THIRD_PARTY.md`, copied unchanged). GPLv3 section 13 and AGPLv3 section 13
  allow linking it with our AGPL-3.0-or-later crates; these files stay GPL-3.0-or-later.

## What was copied (`git archive` of the commit)

`crates/arbrume-{core,grow,mesh,texture,raster,lod,export,gen}` with their tests, benches and species files, `docs/`,
`LICENSE`, `THIRD_PARTY.md`, `clippy.toml`.

Left out: `arbrume-cli` (our `crates/trees` is the command), `arbrume-py`, `arbrume-fit`, `arbrume-metrics`,
`arbrume-pack`, `arbrume-forest`, `arbrume-ecosystem` (its part of `THIRD_PARTY.md` therefore does not apply here),
`blender/`, `examples/`, `tools/`, `Cargo.lock`, `rust-toolchain.toml` (1.100.0; we build with our own, upstream's
`rust-version` is 1.90). Some pages of `docs/` describe left-out crates.

`Cargo.toml` is a nested workspace, trimmed to these crates. Our root excludes `vendor/`, so our lints and clippy
never touch it and our root profiles apply. `.gitattributes` is ours: upstream bytes are kept on every checkout.

## Local changes

The options default to upstream's behaviour; the search and the wind change act only where upstream missed a budget or
left a leaf still. Upstream's tests of `arbrume-gen` and `arbrume-mesh` pass with them, except
`every_preset_is_closed_per_stem` (`waterweed_like`, age 12), which fails the same way without them on our Rust 1.98.1.

| File | What | Why |
|---|---|---|
| `crates/arbrume-mesh/src/lod.rs` | `LodOptions::budgets`: an absolute triangle budget per level, level 0 included | Upstream leaves level 0 at full detail (130 000 triangles and more) and gives the others a share of it |
| same | `LodOptions::tolerance_exponent`, 2 by default | At 2 the wood of a plant made of flat leaf cards goes first |
| same | `LodOptions::orphan_leaves`, `Reattach` by default; with `Keep`, `reach_factor` does not apply | In a small budget few limbs are left; leaves moved to them shrink the crown to a column |
| same, `Mesher::search` | When no quality tried fits the budget, the interval below the last is halved, six times at most | The search assumes triangles fall with the square of the quality; flat cards do not, and it ended above the budget |
| `crates/arbrume-mesh/src/wind.rs`, `fill_leaves` | A leaf kept in place by a dropped axis takes the wind data of its nearest meshed ancestor | It had none and stood still while the tree moved |
| `crates/arbrume-gen/tests/lod.rs` | Two tests of the above | |
| `docs/lod.md` | Three rows in the table of `LodOptions` | |
