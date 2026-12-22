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

None.
