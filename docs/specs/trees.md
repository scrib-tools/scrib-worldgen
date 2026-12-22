# Trees and plants (TR)

> Status 2026-12-22: slices 1 to 3 built, lane done. Choices marked (A) are decided by the agents, owner to confirm.
> Nobody has looked at any output yet.

## Goal

An offline baker: species text files in, game-ready plants out, for Scrib and any engine that reads glb. One more
species needs one more file, never Rust. Scrib only reads the files; no code of this repo goes into it.

## Reuse check

Research: Scrib `superfargoth/docs/research/flora-gen-sweep-{a,b}-2026-12-20.md`. **Base: Arbrume** (A)
(github.com/arbrume/arbrume, GPL-3.0-or-later), vendored at `2bd5dd2` in `vendor/arbrume` (`VENDOR.md`: what was
copied, every local change). GPLv3 section 13 allows linking it with our AGPL code.

Built and tried on 2026-12-22 (Linux, 4 cores, no graphics card) before vendoring:

| Question | Result |
|---|---|
| Does it build? | Yes: 1 m 45 s from nothing; the library crates also on our pinned Rust 1.98.1 |
| Oak, spruce, palm, fern with 3 LODs, wind, impostor | 1.6 to 3.8 s each, one thread |
| Valid meshes? | No NaN, bad index, bad normal or degenerate triangle in any level |
| Same bytes on 1 and 3 threads? | Yes, 4 oaks compared by SHA-256 |

It already has growth, meshing, textures, the LOD chain, impostor and wind data. We add the recipe, absolute budgets,
collision capsules, the checker and the command. Next candidate if it fails us later: Telperion (MIT).

## In: a recipe per plant

`recipes/trees/<id>.toml` names a growth species (an Arbrume species file in `recipes/trees/growth/`, or a built-in
preset), dotted overrides, seeds, ages, scale, triangle budgets, impostor size and capsule limits. Names are generic.

## Out: one glb per plant

Metres, Y up, base of the trunk at the origin. Textures are embedded.

- **Levels:** sibling nodes `_LOD0`, `_LOD1`, `_LOD2` and the far impostor. `MSFT_lod` is not used: most importers
  Arbrume tried drop it (`vendor/arbrume/docs/wind.md`).
- **Far impostor:** hemi-octahedral atlas of albedo with coverage, and normal with height
  (`vendor/arbrume/docs/lod.md`). It needs a shader; without one it draws as a single vertical card.
- **Wind per vertex** (Habel et al. 2009, `vendor/arbrume/docs/wind.md`): `TEXCOORD_1..3` hold the position along
  the branch of each level (`x0..x3`), the branch index and the leaf flutter. The mesh extras `arbrume_wind` hold per
  branch parent, level, pivot, tangent, length, radii and mass. This covers the list of sweep B, section 2 (hierarchy,
  pivot and axis, stiffness weight, flutter); the phase per plant or leaf is the reader's.
- **Root extras `scrib_tree`,** `format: 1`: species id, seed, age, scale, sizes, per level the node, kind, triangles,
  budget and largest screen height, and the collision `capsules` (`a`, `b`, `radius`).
- `manifest.json`: every file with its blake3, no times, so it is reproducible.

**Collision** (A): capsules from the plant graph, trunk first, then the thickest limbs, up to a count set in the
recipe. None on fronds, bushes or ferns. The root flare is not covered.

**Known limit:** a coarse level drops thin limbs and keeps their leaves in place, so some leaves hang free of any wood
there. Arbrume's own way (moving them to a kept limb) shrank the crown at these budgets.

## Triangle budgets

| Kind (A) | LOD0 | LOD1 | LOD2 | Far |
|---|---|---|---|---|
| Broadleaf, conifer | 12 000 | 4 000 | 1 200 | 2 |
| Palm | 8 000 | 2 700 | 800 | 2 |
| Bush | 2 000 | 650 | 200 | 2 |
| Fern | 400 | 130 | 40 | 2 |

**These are guesses, weakly sourced.** On 2026-12-22 the pages of Simplygon, Epic, Unity, 80.lv and CryEngine were
blocked here, so no shipped game or vendor number was read. What was read are small GitHub projects:

| Source | LOD0 / 1 / 2 triangles |
|---|---|
| bagobor/verdant, oak; spruce | 8 257 / 5 767 / 4 233; 7 621 / 4 613 / 2 591 |
| SimStm/AskrGarden, LOD0 only | broadleaf ~12 000, conifer ~17 500, bush and fern ~5 000 |
| fontanierh/atelier PR 276, broadleaf | 4 480 / 1 530 / 480 |
| badsadcode/NoorVegetation, LOD0 only | broadleaf 3 000 to 4 700, bush 700 to 2 000, fern 380 |
| caoboyeehaw/DUS-Imposter-Research | 28 636 / 10 387; 1 024 trees took 12.4 / 7.7 ms, impostors 1.9 ms (GPU not named) |

Ours sit inside that range, each level about a third of the one above (atelier: 34 %, 31 %). The palm has no real
source: it is set by its frond count. Budgets are recipe data; the frame cost must be measured in Scrib. A level
over its budget fails the bake.

## Checks

The bake checks the bytes it writes, and `worldgen-trees check` checks any file: finite values, indices in bounds, no
degenerate triangle, unit normals, leaf and impostor UVs in 0..1 (bark `v` tiles along the branch by design), wind
values in range, budgets, screen heights that do not rise, capsules inside the bounds. Tests also compare the bytes of one seed on 1 and 4 threads.
The Khronos validator (2.0.0-dev.3.10, run by hand on 2026-12-22) gives no
error or warning on the first three trees. Equal bytes across operating systems or processors are not tested. Looks are the owner's to judge.

## Slices

1. This spec, Arbrume vendored.
2. The command with one broadleaf, one conifer, one palm; the GitHub workflow.
3. LOD chain, far impostor, capsules (Arbrume has the first two, so they land with 2).

The lane stops here (owner 2026-12-22, relayed on pull request 1): a broadleaf, a conifer and a palm bake from text files.

**Later, not started:** more species and ages, dead and wind-bent forms, bushes, ferns.
