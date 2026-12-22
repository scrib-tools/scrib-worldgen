//! Collision capsules follow the wood they stand for.
use crate::common;
use arbrume_core::graph::{ChainKind, Metamer, PlantGraph};
use arbrume_gen::{GenParams, generate};
use glam::Vec3;
use trees::Plan;
use trees::capsules::{Fitted, distance_to_segment, fit};
use trees::recipe::Capsules;

fn graph(plan: &Plan) -> PlantGraph {
    let params = GenParams::new(plan.recipe.trees.seeds[0], plan.recipe.trees.ages[0]);
    generate(&plan.species, &params).unwrap().graph
}

/// How far the surface of the nearest capsule is from a point of an axis of radius `radius`.
fn off(capsules: &[Fitted], point: Vec3, radius: f32) -> f32 {
    let one = |c: &Fitted| distance_to_segment(point, c.a, c.b) + (c.radius - radius).abs();
    capsules.iter().map(one).fold(f32::INFINITY, f32::min)
}

#[test]
fn the_trunk_is_covered_within_the_tolerance() {
    for plan in common::plans() {
        let (graph, settings) = (graph(&plan), &plan.recipe.capsules);
        let capsules = fit(&graph, settings);
        let mut checked = 0;
        for view in graph
            .chain_ids()
            .filter_map(|chain| graph.chain_view(chain))
            .filter(|v| v.order == 0)
        {
            let mut start = view.origin;
            for (&end, &radius) in view.positions.iter().zip(view.radii) {
                if radius < settings.min_radius_m {
                    break;
                }
                for step in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    let off = off(&capsules, start.lerp(end, step), radius);
                    // The slack is the rounding of f32 at tree size.
                    assert!(
                        off <= settings.tolerance_m + 1e-5,
                        "{}: {off} m",
                        plan.recipe.id
                    );
                }
                checked += 1;
                start = end;
            }
        }
        assert!(
            checked > 5,
            "{}: {checked} internodes of trunk",
            plan.recipe.id
        );
    }
}

#[test]
fn the_trunk_comes_first_then_the_thickest_limbs() {
    let mut plan = common::plan("oak");
    let graph = graph(&plan);
    let all = fit(&graph, &plan.recipe.capsules);
    let limbs = all
        .iter()
        .position(|c| c.order > 0)
        .expect("an old oak has limbs to collide with");
    assert!(all[..limbs].iter().all(|c| c.order == 0));
    assert!(
        all[limbs..].iter().all(|c| c.order == 1),
        "no order above the recipe's"
    );
    assert!(all[limbs..].is_sorted_by(|a, b| a.radius >= b.radius));
    assert!(
        all.iter()
            .all(|c| c.radius >= plan.recipe.capsules.min_radius_m)
    );

    plan.recipe.capsules.max_count = limbs + 1;
    assert_eq!(
        fit(&graph, &plan.recipe.capsules),
        all[..=limbs],
        "the cap cuts the thinnest"
    );
}

#[test]
fn palm_fronds_have_no_collision() {
    let mut plan = common::plan("palm");
    // Even when the wood of the fronds is thick enough.
    plan.recipe.capsules.min_radius_m = 0.01;
    plan.recipe.capsules.max_count = 256;
    let graph = graph(&plan);
    assert!(
        fit(&graph, &plan.recipe.capsules)
            .iter()
            .all(|c| c.order == 0)
    );
    plan.recipe.capsules.max_order = 1;
    assert!(
        fit(&graph, &plan.recipe.capsules)
            .iter()
            .any(|c| c.order == 1),
        "the order decides"
    );
}

#[test]
fn a_run_is_as_long_as_the_tolerance_allows() {
    // Five internodes up, five sideways, all of one radius: two capsules that meet in the corner.
    let mut graph = PlantGraph::new();
    let base = graph.add_root_chain(Vec3::ZERO, Metamer::new(Vec3::Y, 0.2, 0));
    let trunk = graph.chain_of(base);
    let corner = Vec3::Y * 5.0;
    for step in [2.0, 3.0, 4.0, 5.0] {
        graph.extend_chain(trunk, Metamer::new(Vec3::Y * step, 0.2, 0));
    }
    for step in [1.0, 2.0, 3.0, 4.0, 5.0] {
        graph.extend_chain(trunk, Metamer::new(corner + Vec3::X * step, 0.2, 0));
    }
    // A stub that ends inside the trunk.
    graph.add_chain(
        base,
        ChainKind::Lateral,
        Metamer::new(Vec3::new(0.1, 1.0, 0.0), 0.15, 0),
    );
    let settings = Capsules {
        min_radius_m: 0.1,
        tolerance_m: 0.01,
        max_count: 9,
        max_order: 1,
    };
    let capsules = fit(&graph, &settings);
    let ends: Vec<_> = capsules.iter().map(|c| (c.a, c.b)).collect();
    assert_eq!(
        ends,
        [(Vec3::ZERO, corner), (corner, Vec3::new(5.0, 5.0, 0.0))]
    );

    let thicker = Capsules {
        min_radius_m: 0.21,
        ..settings
    };
    assert!(fit(&graph, &thicker).is_empty(), "thinner than the minimum");
}
