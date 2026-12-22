//! The rules for the triangles and vertices of one mesh.
use super::geometry::{self, Geometry};
use super::wind;
use glam::{Vec3, Vec4};
use gltf::mesh::Mode;
use gltf::{Mesh, Primitive};

/// How far the length of a normal or tangent may be from 1: well above the rounding of a normalized f32 vector
/// (about 1e-7), well below what shading shows.
const UNIT_SLACK: f32 = 1e-3;

/// What the rules on levels and capsules need of a mesh.
#[derive(Clone, Copy, Debug, Default)]
pub struct Measured {
    pub triangles: usize,
    /// Smallest and largest corner over the finite positions.
    pub bounds: Option<(Vec3, Vec3)>,
}

/// Texture coordinates of a part, by the `semantic` Arbrume writes in its extras.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Uvs {
    /// The bark texture repeats: `v` runs up the axis past 1 by design.
    Tiling,
    /// Leaves and impostor views are cells of an atlas: outside 0..1 they would show another cell.
    Atlas,
    /// A part of another tool: finite is all that can be asked.
    Unknown,
}

/// Problems of one part, one line per rule with the number of offenders and the first one.
struct Faults<'a> {
    part: String,
    problems: &'a mut Vec<String>,
}

impl Faults<'_> {
    fn add(&mut self, problem: &str) {
        self.problems.push(format!("{}: {problem}", self.part));
    }

    /// Report the elements of `values` for which `bad` holds.
    fn each<T>(&mut self, values: &[T], rule: &str, bad: impl Fn(&T) -> bool) {
        let mut offenders = values
            .iter()
            .enumerate()
            .filter(|(_, value)| bad(value))
            .map(|(i, _)| i);
        if let Some(first) = offenders.next() {
            let count = 1 + offenders.count();
            self.add(&format!(
                "{rule} ({count} of {}, first {first})",
                values.len()
            ));
        }
    }
}

fn finite<const N: usize>(value: &[f32; N]) -> bool {
    value.iter().all(|c| c.is_finite())
}

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}

/// Check every part of `mesh`; with `baked`, also that it has all the attributes the bake writes.
pub fn check(
    mesh: &Mesh,
    node: &str,
    bin: &[u8],
    baked: bool,
    problems: &mut Vec<String>,
) -> Measured {
    let branches = wind::branches(mesh, node, problems);
    if baked && branches.is_none() {
        problems.push(format!("{node}: no wind table"));
    }
    let mut out = Measured::default();
    for primitive in mesh.primitives() {
        let semantic = semantic(&primitive);
        let label = semantic
            .clone()
            .unwrap_or_else(|| format!("part {}", primitive.index()));
        let mut faults = Faults {
            part: format!("{node} {label}"),
            problems,
        };
        if primitive.mode() != Mode::Triangles {
            faults.add(&format!("{:?}, want a triangle list", primitive.mode()));
            continue;
        }
        let part = geometry::read(&primitive, bin, &mut |e| faults.add(&e));
        let uvs = match semantic.as_deref() {
            Some("bark") => Uvs::Tiling,
            Some("leaf" | "billboard") => Uvs::Atlas,
            _ => Uvs::Unknown,
        };
        check_attributes(&primitive, &part, baked, &mut faults);
        check_vertices(&part, uvs, &mut faults);
        if let Some(branches) = branches {
            check_wind(&part, branches, &mut faults);
        }
        check_triangles(&part, &mut faults);
        out.triangles += part.indices.len() / 3;
        for point in part
            .positions
            .iter()
            .filter(|p| finite(p))
            .map(|&p| Vec3::from(p))
        {
            let (low, high) = out.bounds.unwrap_or((point, point));
            out.bounds = Some((low.min(point), high.max(point)));
        }
    }
    out
}

fn semantic(primitive: &Primitive) -> Option<String> {
    let extras: serde_json::Value =
        serde_json::from_str(primitive.extras().as_ref()?.get()).ok()?;
    Some(extras.get("semantic")?.as_str()?.to_owned())
}

/// The attributes are there and have one entry per vertex.
fn check_attributes(primitive: &Primitive, part: &Geometry, baked: bool, faults: &mut Faults) {
    let vertices = part.positions.len();
    let normal_mapped = primitive.material().normal_texture().is_some();
    let attributes = [
        ("POSITION", vertices, true),
        ("NORMAL", part.normals.len(), true),
        ("TANGENT", part.tangents.len(), baked && normal_mapped),
        ("COLOR_0", part.colors.len(), false),
        ("TEXCOORD_0", part.uvs[0].len(), baked),
        ("TEXCOORD_1", part.uvs[1].len(), baked),
        ("TEXCOORD_2", part.uvs[2].len(), baked),
        ("TEXCOORD_3", part.uvs[3].len(), baked),
    ];
    for (name, len, needed) in attributes {
        if len == 0 && needed {
            faults.add(&format!("no {name}"));
        } else if len != 0 && len != vertices {
            faults.add(&format!("{name} has {len} entries for {vertices} vertices"));
        }
    }
}

fn check_vertices(part: &Geometry, uvs: Uvs, faults: &mut Faults) {
    faults.each(&part.positions, "position not finite", |p| !finite(p));
    faults.each(&part.colors, "colour not finite", |c| !finite(c));
    // Written so that a NaN fails as well.
    let one = |length: f32| (length - 1.0).abs() <= UNIT_SLACK;
    faults.each(&part.normals, "normal not of length 1", |&n| {
        !one(Vec3::from(n).length())
    });
    faults.each(
        &part.tangents,
        "tangent not of length 1 with a sign",
        |&t| !(one(Vec4::from(t).truncate().length()) && t[3].abs().to_bits() == 1.0_f32.to_bits()),
    );
    match uvs {
        Uvs::Tiling => faults.each(&part.uvs[0], "bark UV not finite or below 0", |uv| {
            !(finite(uv) && uv[0] >= 0.0 && uv[1] >= 0.0)
        }),
        Uvs::Atlas => faults.each(&part.uvs[0], "UV outside 0..1", |uv| {
            !uv.iter().all(|&c| unit(c))
        }),
        Uvs::Unknown => faults.each(&part.uvs[0], "UV not finite", |uv| !finite(uv)),
    }
}

/// Arbrume's layout: `TEXCOORD_1` and `TEXCOORD_2` the position along the branch of each level, `TEXCOORD_3` the
/// branch index and the flutter.
#[allow(clippy::cast_precision_loss)] // Branch indices are written as floats, exact below 2^24.
fn check_wind(part: &Geometry, branches: usize, faults: &mut Faults) {
    for uvs in &part.uvs[1..3] {
        faults.each(uvs, "wind position outside 0..1", |uv| {
            !uv.iter().all(|&c| unit(c))
        });
    }
    faults.each(&part.uvs[3], "branch index not in the wind table", |uv| {
        !(uv[0] >= 0.0 && uv[0] < branches as f32 && uv[0].fract() == 0.0)
    });
    faults.each(&part.uvs[3], "flutter outside 0..1", |uv| !unit(uv[1]));
}

/// Indices in range and no degenerate triangle.
///
/// A triangle is degenerate when it names a vertex twice or when its smallest height is at most the distance
/// between neighbouring f32 values at the largest coordinate of the part: thinner than that, its three corners
/// are on one line as far as the numbers can tell, and its normal is noise. For a tree of 16 m that is 2 micrometres.
fn check_triangles(part: &Geometry, faults: &mut Faults) {
    let vertices = part.positions.len();
    let (triangles, rest) = part.indices.as_chunks::<3>();
    if !rest.is_empty() {
        faults.add(&format!(
            "{} indices, not a multiple of 3",
            part.indices.len()
        ));
    }
    let point = |index: u32| part.positions.get(index as usize).map(|&p| Vec3::from(p));
    faults.each(
        &part.indices,
        &format!("index past the {vertices} vertices"),
        |&i| point(i).is_none(),
    );
    let largest = part
        .positions
        .iter()
        .flatten()
        .filter(|c| c.is_finite())
        .fold(0.0_f32, |m, c| m.max(c.abs()));
    let thinnest = largest * f32::EPSILON;
    faults.each(triangles, "degenerate triangle", |&[a, b, c]| {
        // Bad indices and positions are reported above, once.
        let (Some(p), Some(q), Some(r)) = (point(a), point(b), point(c)) else {
            return false;
        };
        if !(p.is_finite() && q.is_finite() && r.is_finite()) {
            return false;
        }
        let longest = p.distance(q).max(q.distance(r)).max(r.distance(p));
        // Twice the area over the longest side is the smallest height.
        a == b || b == c || c == a || (q - p).cross(r - p).length() <= thinnest * longest
    });
}
