//! The checker finds each kind of damage done to a sound file.
use crate::common;
use gltf::{Gltf, Semantic};
use serde_json::{Value, json};

/// Start of the binary chunk's data.
fn bin_start(glb: &[u8]) -> usize {
    20 + json_len(glb) + 8
}

fn json_len(glb: &[u8]) -> usize {
    u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize
}

/// Where the elements of one accessor of the first part with `semantic` in its extras are: start and stride.
/// `None` stands for the index list.
fn locate(glb: &[u8], part: &str, attribute: Option<&Semantic>) -> (usize, usize) {
    let file = Gltf::from_slice(glb).unwrap();
    let primitive = file
        .meshes()
        .flat_map(|mesh| mesh.primitives())
        .find(|p| p.extras().as_ref().unwrap().get().contains(part))
        .unwrap();
    let accessor = match attribute {
        Some(semantic) => primitive.get(semantic).unwrap(),
        None => primitive.indices().unwrap(),
    };
    let view = accessor.view().unwrap();
    let start = bin_start(glb) + view.offset() + accessor.offset();
    (start, view.stride().unwrap_or(accessor.size()))
}

/// `glb` with `values` written from component `component` of vertex 0.
fn with_floats(
    glb: &[u8],
    part: &str,
    attribute: &Semantic,
    component: usize,
    values: &[f32],
) -> Vec<u8> {
    let (start, _) = locate(glb, part, Some(attribute));
    let mut out = glb.to_vec();
    for (i, value) in values.iter().enumerate() {
        let at = start + 4 * (component + i);
        out[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    out
}

/// `glb` with its JSON changed by `edit`.
fn with_json(glb: &[u8], edit: impl Fn(&mut Value)) -> Vec<u8> {
    let mut json: Value = serde_json::from_slice(&glb[20..20 + json_len(glb)]).unwrap();
    edit(&mut json);
    let mut text = serde_json::to_vec(&json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let bin = &glb[20 + json_len(glb)..];
    let word = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    let mut out = glb[..8].to_vec();
    out.extend(word(20 + text.len() + bin.len()));
    out.extend(word(text.len()));
    out.extend(b"JSON");
    out.extend(text);
    out.extend(bin);
    out
}

/// The checker's only complaint about `glb` holds `words`: one damage, one kind of problem.
fn rejects(glb: &[u8], words: &str) {
    let problems = trees::check(glb).expect_err(words);
    assert!(
        problems.iter().all(|p| p.contains(words)),
        "want `{words}`, got {problems:#?}"
    );
}

#[test]
fn damaged_vertices_are_found() {
    let glb = common::glb("palm");
    trees::check(&glb).unwrap();
    let (nan, infinity) = (f32::NAN, f32::INFINITY);
    let cases: [(&str, Semantic, usize, &[f32], &str); 16] = [
        (
            "bark",
            Semantic::Positions,
            0,
            &[nan],
            "position not finite",
        ),
        (
            "leaf",
            Semantic::Positions,
            1,
            &[infinity],
            "position not finite",
        ),
        ("leaf", Semantic::Colors(0), 0, &[nan], "colour not finite"),
        (
            "bark",
            Semantic::Normals,
            0,
            &[0.0, 2.0, 0.0],
            "normal not of length 1",
        ),
        (
            "bark",
            Semantic::Normals,
            0,
            &[0.0, 0.0, 0.0],
            "normal not of length 1",
        ),
        (
            "leaf",
            Semantic::Normals,
            0,
            &[nan],
            "normal not of length 1",
        ),
        (
            "leaf",
            Semantic::Tangents,
            0,
            &[0.0, 0.0, 0.0],
            "tangent not of length 1",
        ),
        (
            "bark",
            Semantic::Tangents,
            3,
            &[0.5],
            "tangent not of length 1",
        ),
        ("leaf", Semantic::TexCoords(0), 0, &[1.5], "UV outside 0..1"),
        ("leaf", Semantic::TexCoords(0), 1, &[nan], "UV outside 0..1"),
        (
            "billboard",
            Semantic::TexCoords(0),
            0,
            &[-0.1],
            "UV outside 0..1",
        ),
        ("bark", Semantic::TexCoords(0), 1, &[-1.0], "bark UV"),
        ("bark", Semantic::TexCoords(0), 1, &[infinity], "bark UV"),
        (
            "leaf",
            Semantic::TexCoords(1),
            0,
            &[1.1],
            "wind position outside 0..1",
        ),
        ("leaf", Semantic::TexCoords(3), 0, &[1e6], "branch index"),
        ("leaf", Semantic::TexCoords(3), 1, &[-0.1], "flutter"),
    ];
    for (part, attribute, component, values, words) in cases {
        rejects(
            &with_floats(&glb, part, &attribute, component, values),
            words,
        );
    }
    // Bark tiles along the branch: a large `v` is no damage.
    trees::check(&with_floats(
        &glb,
        "bark",
        &Semantic::TexCoords(0),
        1,
        &[60.0],
    ))
    .unwrap();
}

#[test]
fn damaged_triangles_are_found() {
    let glb = common::glb("palm");
    // The level has fewer than 65 536 vertices, so its indices are u16.
    let (start, stride) = locate(&glb, "leaf", None);
    assert_eq!(stride, 2);
    let mut far = glb.clone();
    far[start..start + 2].copy_from_slice(&u16::MAX.to_le_bytes());
    rejects(&far, "index past the");

    let mut twice = glb.clone();
    twice.copy_within(start..start + 2, start + 2);
    rejects(&twice, "degenerate triangle");

    // Three vertices, two in one place.
    let corner = |k: usize| {
        let at = start + 2 * k;
        usize::from(u16::from_le_bytes(glb[at..at + 2].try_into().unwrap()))
    };
    let (positions, stride) = locate(&glb, "leaf", Some(&Semantic::Positions));
    let at = |k: usize| positions + stride * corner(k);
    let mut flat = glb.clone();
    flat.copy_within(at(0)..at(0) + 12, at(1));
    rejects(&flat, "degenerate triangle");
}

#[test]
fn wrong_metadata_is_found() {
    let glb = common::glb("palm");
    let tree = |edit: fn(&mut Value)| {
        with_json(&glb, |json| {
            edit(&mut json["nodes"][0]["extras"]["scrib_tree"]);
        })
    };
    trees::check(&tree(|_| {})).unwrap();
    rejects(&tree(|t| t["lods"][0]["budget"] = json!(10)), "LOD0");
    rejects(&tree(|t| t["lods"][1]["triangles"] = json!(10)), "LOD1");
    rejects(
        &tree(|t| t["lods"][2]["max_screen_height"] = json!(1e6)),
        "px on screen",
    );
    rejects(&tree(|t| t["format"] = json!(2)), "format 2");
    rejects(&tree(|t| t["colour"] = json!(2)), "colour");
    rejects(
        &tree(|t| t["capsules"][0]["radius"] = json!(0.0)),
        "capsule 0: radius",
    );
    rejects(
        &tree(|t| t["capsules"][0]["b"][1] = json!(50.0)),
        "outside the tree",
    );
    let wind = with_json(&glb, |json| {
        json["meshes"][0]["extras"]["arbrume_wind"]["branches"]["mass"][0] = Value::Null;
    });
    rejects(&wind, "`mass` holds a value that is not finite");
    let no_wind = with_json(&glb, |json| json["meshes"][1]["extras"] = json!({}));
    rejects(&no_wind, "no wind table");
}

#[test]
fn a_broken_file_is_an_error_not_a_panic() {
    let glb = common::glb("palm");
    for len in [0, 11, 19, 400, glb.len() / 2, glb.len() - 4] {
        trees::check(&glb[..len]).unwrap_err();
    }
    let short = with_json(&glb, |json| {
        json["accessors"][0]["count"] = json!(100_000_000);
    });
    trees::check(&short).unwrap_err();
    let narrow = with_json(&glb, |json| json["accessors"][0]["type"] = json!("VEC2"));
    trees::check(&narrow).unwrap_err();
}

#[test]
fn a_glb_of_another_tool_is_checked_for_its_meshes() {
    let glb = with_json(&common::glb("palm"), |json| {
        json["nodes"][0]["extras"] = json!({});
    });
    assert_eq!(trees::check(&glb).unwrap().tree, None);
    rejects(
        &with_floats(&glb, "bark", &Semantic::Positions, 0, &[f32::NAN]),
        "position not finite",
    );
}
