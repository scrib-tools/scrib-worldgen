//! Collision capsules of a tree, from its plant graph: the trunk first, then the limbs, thickest first.
//!
//! An axis is a polyline with a radius per internode. A capsule covers as many consecutive internodes as it can while
//! its surface stays within the tolerance of theirs: the distance of every node from the capsule's segment plus the
//! difference of the radii. The root flare is mesh detail and is not covered.
use crate::recipe::Capsules;
use arbrume_core::graph::PlantGraph;
use glam::Vec3;
use std::cmp::Reverse;

/// A capsule and the part of the plant it stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
    /// Branching order of the axis, 0 for the trunk.
    pub order: u8,
}

/// Distance from `point` to the segment `a`-`b`.
#[must_use]
pub fn distance_to_segment(point: Vec3, a: Vec3, b: Vec3) -> f32 {
    let along = b - a;
    let t = (point - a).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
    point.distance(a + along * t.clamp(0.0, 1.0))
}

/// The radius for internodes `radii`, or `None` when a capsule from the first to the last of `points` would be more
/// than `tolerance` off.
fn cover(points: &[Vec3], radii: &[f32], tolerance: f32) -> Option<f32> {
    let (low, high) = radii
        .iter()
        .fold((f32::INFINITY, 0.0_f32), |(low, high), &r| {
            (low.min(r), high.max(r))
        });
    let radius = f32::midpoint(low, high);
    let (a, b) = (points[0], points[points.len() - 1]);
    let off_axis = points
        .iter()
        .map(|&p| distance_to_segment(p, a, b))
        .fold(0.0, f32::max);
    (off_axis + (high - radius) <= tolerance).then_some(radius)
}

/// Capsules along one axis: `points` has one more entry than `radii`.
fn along_axis(points: &[Vec3], radii: &[f32], order: u8, tolerance: f32) -> Vec<Fitted> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < radii.len() {
        // One internode is straight and of one radius: always within the tolerance.
        let (mut end, mut radius) = (start + 1, radii[start]);
        while end < radii.len()
            && let Some(wider) = cover(&points[start..=end + 1], &radii[start..=end], tolerance)
        {
            (end, radius) = (end + 1, wider);
        }
        out.push(Fitted {
            a: points[start],
            b: points[end],
            radius,
            order,
        });
        start = end;
    }
    out
}

/// The capsules of `graph` within the limits of `settings`.
#[must_use]
pub fn fit(graph: &PlantGraph, settings: &Capsules) -> Vec<Fitted> {
    let mut all = Vec::new();
    for view in graph
        .chain_ids()
        .filter_map(|chain| graph.chain_view(chain))
    {
        let below_ground = !view.is_empty() && graph.flags()[view.first.index()].is_root();
        if view.order > settings.max_order || below_ground {
            continue;
        }
        let thick = view
            .radii
            .iter()
            .take_while(|&&r| r >= settings.min_radius_m)
            .count();
        let points: Vec<Vec3> = std::iter::once(view.origin)
            .chain(view.positions[..thick].iter().copied())
            .collect();
        let axis = along_axis(
            &points,
            &view.radii[..thick],
            view.order,
            settings.tolerance_m,
        );
        // A limb starts on the centreline of its parent: a stub that ends inside it adds nothing.
        let inside = view.parent_radius.unwrap_or(0.0);
        all.extend(
            axis.into_iter()
                .filter(|c| c.b.distance(view.origin) > inside),
        );
    }
    // Stable, so equal radii keep the order of the graph.
    all.sort_by_key(|c| (c.order > 0, Reverse(ordered(c.radius))));
    all.truncate(settings.max_count);
    all
}

/// Bits of a positive float, which sort like the float.
fn ordered(radius: f32) -> u32 {
    radius.to_bits()
}
