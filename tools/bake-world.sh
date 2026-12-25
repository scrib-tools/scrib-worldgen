#!/usr/bin/env bash
# From a world's text files to the folder the game opens: ground, water, (places, roads), beds, rocks and plants, and
# the check that no river runs uphill, through a hill or into nothing.
#
#   bash tools/bake-world.sh skerry_sound            # -> <Scrib>/target/worldgen/skerry_sound
#   bash tools/bake-world.sh --list                  # the worlds there are
#
# A world is two sets of text: its ground in Scrib (`superfargoth/base/framework/worldgen/worlds/<name>.world.toml`,
# with its geology and species files) and `recipes/worlds/<name>/` here (`water.toml`; `sites.toml`, `roads.toml`
# `hamlets.toml` and `landuse.toml` when it has places). SCRIB names the Scrib checkout; without it the folders beside this one are tried.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
if [ -z "${SCRIB:-}" ]; then
    for d in "$here/../Scrib" "$here/../Bevyrrowind/Bevyrrowind" "$here/../Bevyrrowind" "$here/../Bevy/Bevyrrowind"; do
        if [ -f "$d/bevyrrowind/tools/cargo_turn.sh" ]; then SCRIB="$(cd "$d" && pwd)"; break; fi
    done
fi
[ -n "${SCRIB:-}" ] || { echo "bake-world: no Scrib checkout beside $here; set SCRIB=<path>" >&2; exit 2; }
worlds="$SCRIB/superfargoth/base/framework/worldgen/worlds"

if [ "${1:---list}" = "--list" ]; then
    for d in "$here"/recipes/worlds/*/; do basename "$d"; done
    exit 0
fi
name="$1"
own="$here/recipes/worlds/$name"
ground_recipe="$worlds/$name.world.toml"
for f in "$ground_recipe" "$own/water.toml"; do
    [ -f "$f" ] || { echo "bake-world: no $f" >&2; exit 2; }
done
out="$SCRIB/target/worldgen/$name"
work="$SCRIB/target/worldgen/.work/$name"
mkdir -p "$work" "$out"

started=$SECONDS
step() { echo "-- $1 ($((SECONDS - started)) s)"; }
turn="$SCRIB/bevyrrowind/tools/cargo_turn.sh"
step "build the tools"
(cd "$SCRIB" && bash "$turn" build --release -q -p sf_worldgen --bin scrib-worldgen)
(cd "$here" && bash "$turn" build --release -q -p water -p sites -p roads -p houses -p landuse)
gen="$SCRIB/target/release/scrib-worldgen"
tools="$here/target/release"
baking=$SECONDS

step "ground, rock and climate"
"$gen" world "$ground_recipe" --out "$work/ground" --bare
step "rivers and lakes"
"$tools/worldgen-water" --guide "$work/ground" --recipe "$own/water.toml" --out "$out"
# What an earlier bake left here and this one may not write again.
rm -f -- "${out:?}/sites.json" "${out:?}/sites.valid.json" "${out:?}/roads.json" "${out:?}/buildings.json" "${out:?}/landuse.json"
if [ -f "$own/sites.toml" ]; then
    step "places"
    "$tools/worldgen-sites" --guide "$out" --table "$own/sites.toml" --out "$out/sites.json"
    step "roads"
    "$tools/worldgen-roads" --guide "$out" --sites "$out/sites.json" --recipe "$own/roads.toml" --out "$out/roads.json"
    if [ -f "$own/hamlets.toml" ]; then
        step "hamlets and houses"
        "$tools/worldgen-houses" --guide "$out" --table "$own/sites.toml" --hamlets "$own/hamlets.toml" --roads "$own/roads.toml"
    fi
fi
step "river beds and shores"
"$gen" water-beds "$out"
if [ -f "$own/sites.toml" ]; then
    step "can every place be reached"
    "$gen" reach --guide "$out" --sites "$out/sites.json" --roads "$out/roads.json" --table "$own/sites.toml" --out "$out/sites.valid.json"
    step "level ground under the houses"
    "$gen" site-pads --guide "$out"
    if [ -f "$own/landuse.toml" ]; then
        step "fields and pastures"
        "$tools/worldgen-landuse" --guide "$out" --recipe "$own/landuse.toml"
    fi
fi
step "what the ground is made of"
"$gen" world-ground "$out"
step "rocks and plants"
"$gen" world-scatter "$out"
step "check"
"$gen" water-check "$out" --before "$work/ground"
echo "== $name is in $out, baked in $((SECONDS - baking)) s"
