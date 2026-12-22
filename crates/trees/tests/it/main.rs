//! One binary for every test of the crate; the slow part, baking, is shared (`common::small`).
mod bake;
mod capsules;
mod check;
mod common;
mod recipes;
