//! A water recipe (`recipes/water-*.toml`, `recipes/worlds/<name>/water.toml`; `base = "<file beside it>"` takes the
//! rest from another). Every value is a tunable carrying its unit and source (`Guess` allowed),
//! as in Scrib's `superfargoth/docs/specs/tunables.md`; none lives in code.
//!
//! Magna Urbis's own options are passed through by name (camelCase, as Magna Urbis's serde names them):
//! `[settings.<key>]` fills its `vector_water::Settings` (`vector_water/mod.rs:71-109`; no default in Magna Urbis, so
//! every required key must be given), `[conditioning.<key>]` its `Conditioning` (`conditioning.rs:5-40`; absent keys
//! take Magna Urbis's `Default`). A key Magna Urbis does not know is refused.
use magna_urbis_terrain::vector_water::{Climate, Conditioning, Settings};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One recipe value with its unit and where it comes from.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tunable<T> {
    pub value: T,
    pub unit: String,
    pub source: String,
}

/// The climate Magna Urbis's water budget reads (`vector_water/mod.rs:131`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClimateRecipe {
    /// Sea-level mean temperature (°C); Magna Urbis lowers it with altitude.
    pub temperature: Tunable<f64>,
    /// Yearly precipitation (mm).
    pub precipitation: Tunable<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    /// Seed string handed to Magna Urbis (meanders, hollows); same guide, same recipe = same output.
    pub seed: Tunable<String>,
    /// Integer factor the padded square is box-averaged by before the chain (1 = full guide resolution); the
    /// height change is brought back with Magna Urbis's own `upsample_delta`.
    pub downsample: Tunable<u32>,
    /// Depth (m below sea) of the cells that pad the guide to a square.
    pub pad_depth_m: Tunable<f64>,
    /// Douglas-Peucker tolerance (m) of the lake outlines (traced as the shoreline iso-contour of the carved heights).
    pub lake_simplify_m: Tunable<f64>,
    /// Distance (m) a lake outline is pushed out past its shoreline, under the bank.
    pub lake_overlap_m: Tunable<f64>,
    /// Share of a river's bed depth filled with water: the surface sits at the carved centre ground plus
    /// `river_fill · bed_depth(width)`.
    pub river_fill: Tunable<f64>,
    /// Largest dry closed basin (km²) a river course crossing it at its spill level fills as a lake; a larger one
    /// (or one touching a stamp or other water) ends the course at the basin's rim.
    pub max_basin_lake_km2: Tunable<f64>,
    /// Width (m) of the ground kept round a lake where a valley was cut into its shore: its brook runs over this lip,
    /// then falls. Absent: the cut stays, and the lake's water can end in the air over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lake_lip_m: Option<Tunable<f64>>,
    /// Highest sill (m) of a course that is cut through instead of filling the hollow behind it. Absent: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breach_m: Option<Tunable<f64>>,
    pub climate: ClimateRecipe,
    /// Magna Urbis `Settings`, by its camelCase key.
    pub settings: BTreeMap<String, Tunable<toml::Value>>,
    /// Magna Urbis `Conditioning`, by its camelCase key.
    #[serde(default)]
    pub conditioning: BTreeMap<String, Tunable<toml::Value>>,
}

fn check<T>(name: &str, t: &Tunable<T>, ok: bool, want: &str) -> Result<(), String> {
    if t.unit.trim().is_empty() || t.source.trim().is_empty() {
        return Err(format!("recipe `{name}`: unit and source are required"));
    }
    if ok { Ok(()) } else { Err(format!("recipe `{name}`: {want}")) }
}

/// Build a Magna Urbis options struct from the recipe's pass-through table; refuses keys it does not serialize back.
fn pass_through<T: DeserializeOwned + Serialize>(
    table: &str,
    entries: &BTreeMap<String, Tunable<toml::Value>>,
) -> Result<T, String> {
    let mut map = serde_json::Map::new();
    for (key, t) in entries {
        check(&format!("{table}.{key}"), t, true, "")?;
        let v = serde_json::to_value(&t.value).map_err(|e| format!("recipe `{table}.{key}`: {e}"))?;
        map.insert(key.clone(), v);
    }
    let out: T = serde_json::from_value(serde_json::Value::Object(map)).map_err(|e| format!("recipe `[{table}]`: {e}"))?;
    let known = serde_json::to_value(&out).map_err(|e| e.to_string())?;
    for key in entries.keys() {
        if known.get(key).is_none() {
            return Err(format!("recipe `{table}.{key}`: not a Magna Urbis key"));
        }
    }
    Ok(out)
}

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
fn table(path: &std::path::Path, seen: &mut Vec<std::path::PathBuf>) -> Result<toml::Table, String> {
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

impl Recipe {
    /// Read a recipe file, laid over the `base` it names. Returns it with the text of the whole.
    ///
    /// # Errors
    /// An unreadable file, a `base` that leads in a circle, or what [`Recipe::parse`] refuses.
    pub fn load(path: &std::path::Path) -> Result<(Self, String), String> {
        let text = toml::to_string(&table(path, &mut Vec::new())?).map_err(|e| e.to_string())?;
        let recipe = Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((recipe, text))
    }

    /// Parse and validate a recipe.
    ///
    /// # Errors
    /// TOML errors, a missing unit or source, a value out of range, an unknown or missing Magna Urbis key.
    pub fn parse(text: &str) -> Result<Self, String> {
        let recipe: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        recipe.validate()?;
        Ok(recipe)
    }

    /// # Errors
    /// See [`Recipe::parse`].
    pub fn validate(&self) -> Result<(), String> {
        check("seed", &self.seed, !self.seed.value.is_empty(), "not empty")?;
        check("downsample", &self.downsample, self.downsample.value >= 1, "1 or more")?;
        let p = self.pad_depth_m.value;
        check("pad_depth_m", &self.pad_depth_m, p.is_finite() && p > 0.0, "more than 0")?;
        let l = self.lake_simplify_m.value;
        check("lake_simplify_m", &self.lake_simplify_m, l.is_finite() && l >= 0.0, "0 or more")?;
        let o = self.lake_overlap_m.value;
        check("lake_overlap_m", &self.lake_overlap_m, o.is_finite() && o >= 0.0, "0 or more")?;
        let f = self.river_fill.value;
        check("river_fill", &self.river_fill, (0.0..=1.0).contains(&f), "0 to 1")?;
        let b = self.max_basin_lake_km2.value;
        check("max_basin_lake_km2", &self.max_basin_lake_km2, b.is_finite() && b >= 0.0, "0 or more")?;
        for (name, t) in [("lake_lip_m", &self.lake_lip_m), ("breach_m", &self.breach_m)] {
            if let Some(t) = t {
                check(name, t, t.value.is_finite() && t.value >= 0.0, "0 or more")?;
            }
        }
        let c = &self.climate;
        check("climate.temperature", &c.temperature, c.temperature.value.is_finite(), "finite")?;
        let pr = c.precipitation.value;
        check("climate.precipitation", &c.precipitation, pr.is_finite() && pr >= 0.0, "0 or more")?;
        // Magna Urbis's own wire check (`vector_water/wire.rs:480-510`): positive river area and width scale.
        let s = self.mu_settings()?;
        if !(s.river_area.is_finite() && s.river_area > 0.0) {
            return Err("recipe `settings.riverArea`: more than 0".into());
        }
        if !(s.width_scale.is_finite() && s.width_scale > 0.0) {
            return Err("recipe `settings.widthScale`: more than 0".into());
        }
        self.mu_conditioning()?;
        Ok(())
    }

    /// Magna Urbis `Settings` from `[settings]`.
    ///
    /// # Errors
    /// A missing required key, an unknown key, a wrong type.
    pub fn mu_settings(&self) -> Result<Settings, String> {
        pass_through("settings", &self.settings)
    }

    /// Magna Urbis `Conditioning` from `[conditioning]`.
    ///
    /// # Errors
    /// An unknown key, a wrong type.
    pub fn mu_conditioning(&self) -> Result<Conditioning, String> {
        pass_through("conditioning", &self.conditioning)
    }

    #[must_use]
    pub fn mu_climate(&self) -> Climate {
        Climate { temperature: self.climate.temperature.value, precipitation: self.climate.precipitation.value }
    }
}
