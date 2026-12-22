//! One tree: grow, build the levels, fit the capsules, write and check the glb.
use crate::capsules;
use crate::check::check;
use crate::recipe::Plan;
use crate::tree::{Capsule, FORMAT, KEY, Kind, Lod, ScribTree, rounded};
use arbrume_core::graph::PlantGraph;
use arbrume_export::{ExportOptions, GlbLevel, GlbOptions, WindLayout, write_glb_levels};
use arbrume_gen::{
    GENERATOR, GenParams, Generator, ImpostorOptions, LodKind, LodMesh, LodOptions, LodSettings,
    metadata,
};
use arbrume_mesh::OrphanLeaves;
use serde_json::{Value, json};

/// A checked tree, ready to be written.
#[derive(Clone, Debug)]
pub struct Baked {
    pub tree: ScribTree,
    pub glb: Vec<u8>,
}

/// Name of a tree's file and nodes, without extension.
#[must_use]
pub fn name(id: &str, seed: u64, age: u16) -> String {
    format!("{id}_{seed}_a{age}")
}

/// Bake one tree of `plan`. `generator` only lends its memory and its textures.
///
/// # Errors
/// The messages of Arbrume, or every problem the checker finds in the result, budgets included.
pub fn bake(generator: &mut Generator, plan: &Plan, seed: u64, age: u16) -> Result<Baked, String> {
    let Plan { recipe, species } = plan;
    let mut params = GenParams::new(seed, age).with_scale(recipe.trees.scale);
    params.mesh.tolerance = recipe.lods.tolerance_m;
    let plant = generator
        .generate(species, &params)
        .map_err(|e| e.to_string())?;
    let levels = generator
        .lod_chain(&plant, species, &settings(plan))
        .map_err(|e| e.to_string())?;

    let name = name(&recipe.id, seed, age);
    let tree = describe(plan, &name, &params, &plant.graph, &levels);
    let mut extras = metadata(species, &plant);
    extras[KEY] = serde_json::to_value(&tree).map_err(|e| e.to_string())?;
    let glb = write(name, extras, &levels)?;
    check(&glb).map_err(|problems| problems.join("; "))?;
    Ok(Baked { tree, glb })
}

/// The levels to build: the recipe's budgets and impostor, the rest Arbrume's defaults.
fn settings(plan: &Plan) -> LodSettings {
    let budgets = &plan.recipe.lods.triangles;
    let mut lod = LodOptions {
        levels: budgets.len(),
        tolerance_exponent: plan.recipe.lods.tolerance_exponent,
        radius_factor: plan.recipe.lods.radius_factor,
        // Few limbs fit a small budget. Leaves moved to the ones that do would shrink the crown to a column; left in
        // place they lose only wood thinner than the tolerance of the level.
        orphan_leaves: OrphanLeaves::Keep,
        ..LodOptions::default()
    };
    for (slot, &budget) in lod.budgets.iter_mut().zip(budgets) {
        *slot = Some(budget);
    }
    let impostor = ImpostorOptions {
        frames: plan.recipe.impostor.frames,
        frame_size: plan.recipe.impostor.frame_size,
        ..ImpostorOptions::default()
    };
    LodSettings {
        lod,
        impostor: Some(impostor),
        wind: true,
        ..LodSettings::default()
    }
}

/// Sizes, levels and capsules of the tree.
fn describe(
    plan: &Plan,
    name: &str,
    params: &GenParams,
    graph: &PlantGraph,
    levels: &[LodMesh],
) -> ScribTree {
    let points = || {
        levels[0]
            .mesh
            .parts
            .iter()
            .flat_map(|part| &part.buffers.positions)
    };
    let height = points().fold(0.0_f32, |most, p| most.max(p[1]));
    let crown = points().fold(0.0_f32, |most, p| most.max(p[0].hypot(p[2])));
    // Several stems: the thickest. Chains without a parent are the stems and, below ground, the roots.
    let stems = graph
        .chain_ids()
        .filter_map(|chain| graph.chain_view(chain))
        .filter(|view| {
            view.attach.is_none()
                && !view.is_empty()
                && !graph.flags()[view.first.index()].is_root()
        });
    let trunk = stems.fold(0.0_f32, |most, view| most.max(view.radii[0]));
    let lods = levels.iter().enumerate().map(|(index, level)| Lod {
        node: format!("{name}_LOD{index}"),
        kind: if level.kind == LodKind::Mesh {
            Kind::Mesh
        } else {
            Kind::Impostor
        },
        triangles: level.triangles,
        budget: level.budget,
        max_screen_height: rounded(level.max_screen_height),
    });
    let capsules = capsules::fit(graph, &plan.recipe.capsules)
        .into_iter()
        .map(|c| Capsule {
            a: c.a.to_array().map(rounded),
            b: c.b.to_array().map(rounded),
            radius: rounded(c.radius),
        });
    ScribTree {
        format: FORMAT,
        species: plan.recipe.id.clone(),
        seed: params.seed,
        age: params.age,
        scale: rounded(params.scale),
        height_m: rounded(height),
        crown_radius_m: rounded(crown),
        trunk_radius_m: rounded(trunk),
        lods: lods.collect(),
        capsules: capsules.collect(),
    }
}

/// Extras of a level's node, the keys of Arbrume's own command (`arbrume-cli/src/lods.rs`, not vendored). The
/// impostor layout is what a shader needs to draw the last level (`vendor/arbrume/docs/lod.md`).
fn level_extras(index: usize, level: &LodMesh) -> Value {
    let mut extras = json!({ "lod": index, "quality": level.quality });
    if let Some(layout) = &level.impostor {
        extras["impostor"] = json!({
            "layout": "hemi-octahedral",
            "frames": layout.frames,
            "frame_size": layout.frame_size,
            "center": layout.center,
            "radius": layout.radius,
        });
    }
    extras
}

fn write(name: String, extras: Value, levels: &[LodMesh]) -> Result<Vec<u8>, String> {
    let options = GlbOptions {
        name,
        generator: format!("worldgen-trees {} ({GENERATOR})", env!("CARGO_PKG_VERSION")),
        extras: Some(extras),
    };
    let export = ExportOptions {
        wind: WindLayout::TexCoord,
        ..ExportOptions::default()
    };
    let levels: Vec<GlbLevel> = levels
        .iter()
        .enumerate()
        .map(|(index, level)| GlbLevel {
            mesh: &level.mesh,
            extras: Some(level_extras(index, level)),
            extra: &[],
            leaves: None,
            base_color_mips: None,
        })
        .collect();
    let mut glb = Vec::new();
    write_glb_levels(&levels, &options, &export, &mut glb).map_err(|e| e.to_string())?;
    Ok(glb)
}
