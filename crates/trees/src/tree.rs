//! The `scrib_tree` object in the extras of a baked file's root node: what an engine needs besides the meshes.
//! Metres, Y up, the base of the trunk at the origin.
use serde::{Deserialize, Serialize};

/// Version of the object.
pub const FORMAT: u32 = 1;
/// Its key in the extras of the root node.
pub const KEY: &str = "scrib_tree";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScribTree {
    pub format: u32,
    /// Id of the recipe.
    pub species: String,
    pub seed: u64,
    /// Growth cycles, about one a year.
    pub age: u16,
    pub scale: f64,
    /// Highest point of level 0.
    pub height_m: f64,
    /// Largest distance of level 0 from the vertical through the base.
    pub crown_radius_m: f64,
    /// Radius of the trunk at its base, before the root flare widens the mesh.
    pub trunk_radius_m: f64,
    /// Finest first, the impostor last.
    pub lods: Vec<Lod>,
    pub capsules: Vec<Capsule>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lod {
    /// Name of the node that holds the level.
    pub node: String,
    pub kind: Kind,
    pub triangles: usize,
    pub budget: usize,
    /// Height of the plant on screen (pixels) up to which the level is meant to be drawn.
    pub max_screen_height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mesh,
    Impostor,
}

/// A segment with a radius.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capsule {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub radius: f64,
}

/// A tenth of a millimetre is finer than any use of these numbers and keeps the JSON short.
#[must_use]
pub fn rounded(value: f32) -> f64 {
    (f64::from(value) * 1e4).round() / 1e4
}
