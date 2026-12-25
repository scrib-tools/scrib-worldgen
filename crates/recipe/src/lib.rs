//! A recipe file (TOML) may name a `base` beside it and give only what differs: a world's own file is then a few lines
//! over the shared one.
use std::path::{Path, PathBuf};

/// Lays `over` on `under`: tables merge key by key, anything else replaces. An entry that gives a new `value` must say
/// its own `source`, or the old one would vouch for it.
fn lay(under: &mut toml::Table, over: toml::Table, path: &str) -> Result<(), String> {
    if over.contains_key("value") && !over.contains_key("source") {
        return Err(format!("recipe `{path}`: a new value needs its own source"));
    }
    for (key, v) in over {
        match (under.get_mut(&key), v) {
            (Some(toml::Value::Table(a)), toml::Value::Table(b)) => lay(a, b, &format!("{path}{}{key}", if path.is_empty() { "" } else { "." }))?,
            (_, v) => {
                under.insert(key, v);
            }
        }
    }
    Ok(())
}

/// The recipe file's table over its `base` (a file name beside it, which may name another).
fn table(path: &Path, seen: &mut Vec<PathBuf>) -> Result<toml::Table, String> {
    let at = |e: String| format!("{}: {e}", path.display());
    if seen.iter().any(|p| p == path) {
        return Err(at("its `base` leads back to itself".into()));
    }
    seen.push(path.to_owned());
    let mut own: toml::Table = std::fs::read_to_string(path).map_err(|e| at(e.to_string()))?.parse().map_err(|e: toml::de::Error| at(e.to_string()))?;
    let Some(base) = own.remove("base") else { return Ok(own) };
    let base = base.as_str().ok_or_else(|| at("`base` names a file".into()))?;
    let mut under = table(&path.with_file_name(base), seen)?;
    lay(&mut under, own, "").map_err(at)?;
    Ok(under)
}

/// The whole recipe of `path` as TOML text, its bases laid under it.
///
/// # Errors
/// An unreadable file, a `base` that is no file name or leads in a circle, a new `value` without its own `source`.
pub fn text(path: &Path) -> Result<String, String> {
    toml::to_string(&table(path, &mut Vec::new())?).map_err(|e| e.to_string())
}
