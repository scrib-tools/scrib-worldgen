//! Bake trees from species text files (docs/specs/trees.md). Growth, meshes, levels of detail, impostor, textures and
//! wind data are Arbrume (`vendor/arbrume`); this crate reads the recipes, asks for absolute triangle budgets, fits
//! the collision capsules, checks the bytes and writes the files.

pub mod bake;
pub mod capsules;
pub mod check;
pub mod recipe;
pub mod run;
pub mod tree;

pub use check::check;
pub use recipe::{Plan, Recipe};
pub use run::{Tree, bake_all, recipe_files};
