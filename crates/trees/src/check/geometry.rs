//! The buffers of one mesh part, read from the binary chunk.
use gltf::accessor::{DataType, Dimensions, Item, Iter};
use gltf::{Accessor, Primitive, Semantic, buffer};

/// Attributes the part does not have are empty.
#[derive(Debug, Default)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tangents: Vec<[f32; 4]>,
    pub colors: Vec<[f32; 4]>,
    /// `TEXCOORD_0` to `TEXCOORD_3`.
    pub uvs: [Vec<[f32; 2]>; 4],
    pub indices: Vec<u32>,
}

/// The elements of `accessor`, which must hold floats of `dimensions`.
fn floats<T: Item>(
    accessor: &Accessor,
    dimensions: Dimensions,
    bin: &[u8],
) -> Result<Vec<T>, String> {
    let (kind, shape) = (accessor.data_type(), accessor.dimensions());
    if kind != DataType::F32 || shape != dimensions {
        return Err(format!(
            "{shape:?} of {kind:?}, this checker reads {dimensions:?} of F32"
        ));
    }
    elements(accessor, bin)
}

fn elements<T: Item>(accessor: &Accessor, bin: &[u8]) -> Result<Vec<T>, String> {
    let count = accessor.count();
    let read = (count > 0)
        .then(|| {
            Iter::new(accessor.clone(), |b| {
                matches!(b.source(), buffer::Source::Bin).then_some(bin)
            })
        })
        .flatten()
        .map(Iterator::collect::<Vec<T>>);
    read.filter(|values| values.len() == count)
        .ok_or_else(|| format!("no data for its {count} elements"))
}

fn indices(accessor: &Accessor, bin: &[u8]) -> Result<Vec<u32>, String> {
    match (accessor.data_type(), accessor.dimensions()) {
        (DataType::U8, Dimensions::Scalar) => Ok(widened(elements::<u8>(accessor, bin)?)),
        (DataType::U16, Dimensions::Scalar) => Ok(widened(elements::<u16>(accessor, bin)?)),
        (DataType::U32, Dimensions::Scalar) => elements(accessor, bin),
        (kind, shape) => Err(format!("{shape:?} of {kind:?} is no index list")),
    }
}

fn widened<T: Into<u32>>(values: Vec<T>) -> Vec<u32> {
    values.into_iter().map(Into::into).collect()
}

/// Read the part; what cannot be read is reported and left empty.
pub fn read(primitive: &Primitive, bin: &[u8], report: &mut impl FnMut(String)) -> Geometry {
    let mut out = Geometry::default();
    for (semantic, accessor) in primitive.attributes() {
        let read = match &semantic {
            Semantic::Positions => {
                floats(&accessor, Dimensions::Vec3, bin).map(|v| out.positions = v)
            }
            Semantic::Normals => floats(&accessor, Dimensions::Vec3, bin).map(|v| out.normals = v),
            Semantic::Tangents => {
                floats(&accessor, Dimensions::Vec4, bin).map(|v| out.tangents = v)
            }
            Semantic::Colors(0) => floats(&accessor, Dimensions::Vec4, bin).map(|v| out.colors = v),
            Semantic::TexCoords(set) => {
                match out.uvs.get_mut(usize::try_from(*set).unwrap_or(usize::MAX)) {
                    Some(uvs) => floats(&accessor, Dimensions::Vec2, bin).map(|v| *uvs = v),
                    None => Err("this checker reads sets 0 to 3".to_owned()),
                }
            }
            _ => Err("not an attribute this checker knows".to_owned()),
        };
        if let Err(e) = read {
            report(format!("{}: {e}", semantic.to_string()));
        }
    }
    // Without an index list the vertices are the corners of the triangles in turn.
    let read = match primitive.indices() {
        Some(accessor) => indices(&accessor, bin),
        None => u32::try_from(out.positions.len())
            .map(|n| (0..n).collect())
            .map_err(|e| e.to_string()),
    };
    match read {
        Ok(values) => out.indices = values,
        Err(e) => report(format!("indices: {e}")),
    }
    out
}
