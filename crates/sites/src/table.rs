//! `sites.toml` (Scrib `superfargoth/docs/specs/sites.md` "Site table"). Scrib's `scrib-worldgen reach --table` reads
//! the same rows for the rules only the finished ground and roads can judge (`slope_max_deg`, `distance_m`).
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub format: u32,
    /// Same guide, table and seed = same sites. A number: `sites.json` carries it.
    pub seed: u64,
    pub region: Region,
    pub placement: Placement,
    /// Changes to Magna Urbis's data documents (`{ "<document>": <patch> }`, `magna_urbis_core::data`): how often which
    /// lone place stands where, templates of the world's own.
    #[serde(default)]
    pub pack: Option<serde_json::Value>,
    /// Settlements, each one named.
    #[serde(default, rename = "place")]
    pub places: Vec<Place>,
    /// Kinds of generated sites.
    #[serde(default, rename = "row")]
    pub rows: Vec<Row>,
    /// What the houses of a row look like.
    #[serde(default, rename = "kit")]
    pub kits: Vec<Kit>,
}

/// Plain shapes for the houses of the rows that name it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kit {
    pub id: String,
    /// Houses stand at this share of their height (a ruin is low).
    #[serde(default = "whole")]
    pub height: f64,
    /// The look per roof Magna Urbis drew (`gable`, `flat`, `cone`..); `other` takes the rest. A Scrib stand-in look
    /// (`sf_worldgen::standin::StandinLook`), written on as it is.
    pub roof: BTreeMap<String, serde_json::Value>,
}

fn whole() -> f64 {
    1.0
}

impl Kit {
    /// The key of the look for `roof`.
    #[must_use]
    pub fn look_of(&self, roof: &str) -> &str {
        self.roof.get_key_value(roof).map_or("other", |(k, _)| k)
    }
}

/// What Magna Urbis's resource model reads of the climate (`resources/prior.rs` `RegionInput`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    /// Mean of the year at sea level, degrees C.
    pub temperature: f32,
    /// mm a year.
    pub precipitation: f32,
    /// Magna Urbis biome or climate zone (`temperate`, `desert`, `alpine`..).
    pub biome: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// Side (cells) of the raster Magna Urbis reads, 16 to 1024.
    pub raster_n: usize,
    /// Depth (m) of the sea padding the guide out to a square.
    pub pad_depth_m: f64,
    /// Magna Urbis `Config::farm_density`: 1 = about 0.45 farms per km2 of land, 0 to 10.
    pub farm_density: f64,
    /// Magna Urbis `Config::remote_places`: how often dramatic ground carries a lone place, 0 to 10.
    pub remote_places: f64,
    /// Other Magna Urbis `Config` weights by their camelCase name (`coastWeight`, `edgeMargin`..).
    #[serde(default)]
    pub config: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub key: String,
    #[serde(default)]
    pub name: String,
    pub population: u32,
    /// Magna Urbis culture id.
    pub culture: String,
    /// Guide frame metres; absent: where Magna Urbis scores best.
    #[serde(default)]
    pub at: Option<[f64; 2]>,
    /// Magna Urbis site type (`auto`, `harbor`, `bridge`, `hilltop`..).
    #[serde(default = "auto")]
    pub site_type: String,
    /// The row that says how it is treated.
    pub row: String,
}

fn auto() -> String {
    "auto".into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The `[[place]]` entries that name this row.
    Hamlet,
    Farm,
    /// Workplaces and shrines tied to a settlement and a resource.
    Activity,
    /// Lone places on dramatic ground.
    Remote,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub id: String,
    pub source: Source,
    /// Magna Urbis template ids; empty = any. A site takes the first row that fits it.
    #[serde(default)]
    pub templates: Vec<String>,
    /// At most so many in the world.
    #[serde(default)]
    pub most: Option<usize>,
    /// Steepest ground over the footprint.
    #[serde(default)]
    pub slope_max_deg: Option<f64>,
    /// `[min, max]` over the sea.
    #[serde(default)]
    pub altitude_m: Option<[f64; 2]>,
    #[serde(default)]
    pub distance_m: Distances,
    /// Kit style its buildings come from.
    #[serde(default)]
    pub kit: String,
    /// Kept free of plants beyond the footprint.
    #[serde(default)]
    pub clearing_m: f64,
    /// The ground under it is flattened.
    #[serde(default)]
    pub pad: bool,
    /// `foot`, `swim` or `any`: how it must be reachable.
    #[serde(default = "any")]
    pub reach: String,
    #[serde(default)]
    pub name_key: String,
}

fn any() -> String {
    "any".into()
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Distances {
    /// Least gap to another site of this row.
    #[serde(default)]
    pub same: Option<f64>,
    /// `[min, max]` to a road, judged once the roads are in.
    #[serde(default)]
    pub road: Option<[f64; 2]>,
    /// `[min, max]` to water, judged by Scrib (its least).
    #[serde(default)]
    pub water: Option<[f64; 2]>,
}

impl Table {
    /// # Errors
    /// TOML errors, unknown keys, another format, a value out of range, a key or row named twice or not at all.
    pub fn parse(text: &str) -> Result<Self, String> {
        let t: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if t.format != 1 {
            return Err(format!("sites table format {} (1 expected)", t.format));
        }
        if !(16..=1024).contains(&t.placement.raster_n) {
            return Err("placement.raster_n: 16 to 1024".into());
        }
        if !(t.placement.pad_depth_m.is_finite() && t.placement.pad_depth_m > 0.0) {
            return Err("placement.pad_depth_m: more than 0".into());
        }
        for (k, r) in t.rows.iter().enumerate() {
            if r.id.is_empty() || t.rows[..k].iter().any(|o| o.id == r.id) {
                return Err(format!("row `{}`: ids must be there and differ", r.id));
            }
            if !["foot", "swim", "any"].contains(&r.reach.as_str()) {
                return Err(format!("row `{}`: reach is foot, swim or any", r.id));
            }
            if r.altitude_m.is_some_and(|[a, b]| a.is_nan() || b.is_nan() || a > b) || r.clearing_m.is_nan() || r.clearing_m < 0.0 {
                return Err(format!("row `{}`: a range or clearing that does not hold", r.id));
            }
        }
        for (i, k) in t.kits.iter().enumerate() {
            if t.kits[..i].iter().any(|o| o.id == k.id) || !k.roof.contains_key("other") || !(k.height > 0.0 && k.height <= 2.0) {
                return Err(format!("kit `{}`: one of each id, a roof `other`, a height over 0 up to 2", k.id));
            }
        }
        if let Some(r) = t.rows.iter().find(|r| !r.kit.is_empty() && !t.kits.iter().any(|k| k.id == r.kit)) {
            return Err(format!("row `{}`: no kit `{}`", r.id, r.kit));
        }
        for (k, p) in t.places.iter().enumerate() {
            if p.key.is_empty() || t.places[..k].iter().any(|o| o.key == p.key) {
                return Err(format!("place `{}`: keys must be there and differ", p.key));
            }
            if !t.rows.iter().any(|r| r.id == p.row && r.source == Source::Hamlet) {
                return Err(format!("place `{}`: no hamlet row `{}`", p.key, p.row));
            }
        }
        Ok(t)
    }
}
