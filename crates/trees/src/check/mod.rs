//! `worldgen-trees check`: is a glb sound? Measures only, no opinion on looks. The bake runs it on the bytes it is
//! about to write. Any glb can be checked; the rules on budgets, capsules and wind data apply to files that carry
//! `scrib_tree`.
mod geometry;
mod mesh;
mod wind;

use crate::tree::{self, ScribTree};
use glam::Vec3;
use gltf::{Gltf, Node, image};
use mesh::Measured;

/// How far (share of the tree's height) a capsule end may lie outside the box of level 0. The ends are on the axes
/// of the wood, but a coarse mesh cuts the corners of a bent axis.
const CAPSULE_SLACK: f32 = 0.01;

/// What a sound file holds.
#[derive(Clone, Debug)]
pub struct Summary {
    /// Node and triangles of every mesh, in file order.
    pub meshes: Vec<(String, usize)>,
    /// `None` for a file not baked here: its budgets and capsules were not checked.
    pub tree: Option<ScribTree>,
}

/// Check the bytes of a `.glb`.
///
/// # Errors
/// Every problem found, one message per kind, mesh part and attribute.
pub fn check(bytes: &[u8]) -> Result<Summary, Vec<String>> {
    // Also checks the JSON: every reference in range, every required property there.
    let file = Gltf::from_slice(bytes).map_err(|e| vec![format!("not a readable glb: {e}")])?;
    let mut problems = Vec::new();
    let tree = scrib_tree(&file).unwrap_or_else(|e| {
        problems.push(e);
        None
    });
    let bin = file.blob.as_deref().unwrap_or_default();
    let mut meshes = Vec::new();
    for node in file.nodes() {
        if let Some(mesh) = node.mesh() {
            let measured = mesh::check(&mesh, name(&node), bin, tree.is_some(), &mut problems);
            meshes.push((name(&node).to_owned(), measured));
        }
    }
    if meshes.is_empty() {
        problems.push("no mesh".to_owned());
    }
    if let Some(tree) = &tree {
        check_levels(tree, &meshes, &mut problems);
        check_capsules(tree, &meshes, &mut problems);
        let linked = file
            .images()
            .filter(|i| matches!(i.source(), image::Source::Uri { .. }))
            .count();
        if linked > 0 {
            problems.push(format!("{linked} images are not embedded"));
        }
    }
    if problems.is_empty() {
        let meshes = meshes
            .into_iter()
            .map(|(name, measured)| (name, measured.triangles))
            .collect();
        Ok(Summary { meshes, tree })
    } else {
        Err(problems)
    }
}

fn name<'a>(node: &Node<'a>) -> &'a str {
    node.name().unwrap_or("unnamed node")
}

/// The `scrib_tree` object of the file, if any.
fn scrib_tree(file: &Gltf) -> Result<Option<ScribTree>, String> {
    let bad = |e: serde_json::Error| format!("{}: {e}", tree::KEY);
    for node in file.scenes().flat_map(|scene| scene.nodes()) {
        let Some(extras) = node.extras() else {
            continue;
        };
        let mut extras: serde_json::Value = serde_json::from_str(extras.get()).map_err(bad)?;
        if let Some(object) = extras.get_mut(tree::KEY) {
            let tree: ScribTree = serde_json::from_value(object.take()).map_err(bad)?;
            if tree.format != tree::FORMAT {
                return Err(format!(
                    "{}: format {}, want {}",
                    tree::KEY,
                    tree.format,
                    tree::FORMAT
                ));
            }
            return Ok(Some(tree));
        }
    }
    Ok(None)
}

/// Levels and mesh nodes match one to one, and every level is within its budget.
fn check_levels(tree: &ScribTree, meshes: &[(String, Measured)], problems: &mut Vec<String>) {
    for (index, lod) in tree.lods.iter().enumerate() {
        let Some((_, measured)) = meshes.iter().find(|(name, _)| *name == lod.node) else {
            problems.push(format!("LOD{index}: no mesh node `{}`", lod.node));
            continue;
        };
        let count = measured.triangles;
        if count > lod.budget {
            problems.push(format!(
                "LOD{index}: {count} triangles, over its budget of {}",
                lod.budget
            ));
        }
        if count != lod.triangles {
            problems.push(format!(
                "LOD{index}: {count} triangles, `{}` says {}",
                tree::KEY,
                lod.triangles
            ));
        }
    }
    // An engine that picks the level by this height would never draw one meant for more than the level before.
    for (index, pair) in tree.lods.windows(2).enumerate() {
        let (above, below) = (pair[0].max_screen_height, pair[1].max_screen_height);
        if !(below > 0.0 && below <= above) {
            problems.push(format!(
                "LOD{}: meant for a height of {below} px on screen, the level before for {above}",
                index + 1
            ));
        }
    }
    for (name, _) in meshes {
        if !tree.lods.iter().any(|lod| lod.node == *name) {
            problems.push(format!(
                "{name}: a mesh that is no level of `{}`",
                tree::KEY
            ));
        }
    }
}

/// Every capsule is finite, has a positive radius and lies inside the box of level 0.
#[allow(clippy::cast_possible_truncation)] // Metres written from f32: back to what they were.
fn check_capsules(tree: &ScribTree, meshes: &[(String, Measured)], problems: &mut Vec<String>) {
    let first = tree
        .lods
        .first()
        .and_then(|lod| meshes.iter().find(|(name, _)| *name == lod.node));
    let Some((low, high)) = first.and_then(|(_, measured)| measured.bounds) else {
        problems.push("no level 0 to hold the capsules against".to_owned());
        return;
    };
    let slack = Vec3::splat((high.y - low.y) * CAPSULE_SLACK);
    for (index, capsule) in tree.capsules.iter().enumerate() {
        if !(capsule.radius > 0.0 && capsule.radius.is_finite()) {
            problems.push(format!("capsule {index}: radius {}", capsule.radius));
        }
        for end in [capsule.a, capsule.b] {
            let end = Vec3::from_array(end.map(|metres| metres as f32));
            // A NaN fails the comparison too.
            if !(end.cmpge(low - slack).all() && end.cmple(high + slack).all()) {
                problems.push(format!(
                    "capsule {index}: end {end} outside the tree ({low} to {high})"
                ));
            }
        }
    }
}
