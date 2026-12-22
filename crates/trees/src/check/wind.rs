//! The branch table Arbrume writes in the extras of a mesh (`vendor/arbrume/docs/wind.md`): one array per field.
use gltf::Mesh;
use serde_json::Value;

/// Number of branches of the table of `mesh`, `None` without a table; reports what is wrong with it.
pub fn branches(mesh: &Mesh, node: &str, problems: &mut Vec<String>) -> Option<usize> {
    let extras: Value = serde_json::from_str(mesh.extras().as_ref()?.get()).ok()?;
    let table = extras.get("arbrume_wind")?.get("branches")?.as_object()?;
    let count = table
        .get("count")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())?;
    for (field, values) in table.iter().filter(|(field, _)| *field != "count") {
        let values = values.as_array().map(Vec::as_slice).unwrap_or_default();
        // A vector field has a whole number of entries per branch.
        if values.is_empty() || count == 0 || !values.len().is_multiple_of(count) {
            problems.push(format!(
                "{node}: wind table `{field}` has {} entries for {count} branches",
                values.len()
            ));
        }
        // JSON has no NaN: a value that was not finite is written as null.
        if values.iter().any(|value| !value.is_number()) {
            problems.push(format!(
                "{node}: wind table `{field}` holds a value that is not finite"
            ));
        }
    }
    let parents = table
        .get("parent")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let before = |(index, parent): (usize, &Value)| {
        parent
            .as_i64()
            .is_some_and(|p| p == -1 || usize::try_from(p).is_ok_and(|p| p < index))
    };
    if !parents.iter().enumerate().all(before) {
        problems.push(format!(
            "{node}: wind table has a parent that does not come before its branch"
        ));
    }
    Some(count)
}
