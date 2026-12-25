//! `sites.json` (guide frame metres; format 1: towns only; format 2, `worldgen-sites`: also farms, workplaces and lone
//! places, which join the network by a track or trail to their `access`, [`SitesFile::split`]): the settlements to link, fixed (Magna Urbis never moves a road site,
//! `settlements/mod.rs:3`).
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The town list, format 1.
pub const SITES_FORMAT: u32 = 1;
/// The site list of `worldgen-sites`, format 2 (a superset).
pub const SITES_FORMAT_V2: u32 = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SitesFile {
    pub format: u32,
    pub sites: Vec<SiteIn>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SiteIn {
    /// Unique key; junctions name their site by it.
    pub key: String,
    #[serde(default)]
    pub name: String,
    /// Inhabitants: sets the road class of the trips it makes and its Delaunay importance (`roads/mod.rs:202`).
    pub population: u32,
    /// Culture, mapped to a road profile by the recipe's `profiles`.
    pub culture: String,
    pub centre_m: [f64; 2],
    /// Settlement extent (m); 0 = Magna Urbis's own from the population (`settlements/mod.rs:655`).
    #[serde(default)]
    pub radius_m: f64,
    /// A town the settlement tool lays out after the roads: its roads run on to its centre (or landing), with no cut at
    /// its disc. Kept towns, whose buildings already stand, stay false.
    #[serde(default)]
    pub laid_out: bool,
    /// Format 2: `town`, `hamlet`, `farm`, `activity`, `remote`, `node`; empty in format 1 (a town).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// Format 2: where a track or trail reaches it, and which (`road`, `track`, `trail`, `none`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_class: Option<String>,
    /// Format 2: key of the settlement it belongs to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub parent: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub installations: Vec<Installation>,
}

/// The part of a site's installation read here: a stair or causeway is an open line ending at the `access`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installation {
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
}

impl SiteIn {
    /// A settlement, a road site of its own.
    #[must_use]
    pub fn settled(&self) -> bool {
        matches!(self.kind.as_str(), "" | "town" | "hamlet")
    }

    /// The line from a lone place down to its access, if it has one.
    #[must_use]
    pub fn approach(&self) -> &[[f64; 2]] {
        let Some(at) = self.access else { return &[] };
        let ends = |i: &&Installation| !i.closed && i.points.len() >= 2 && i.points.last().is_some_and(|p| (p[0] - at[0]).hypot(p[1] - at[1]) < 0.05);
        self.installations.iter().find(ends).map_or(&[], |i| &i.points)
    }
}

impl SitesFile {
    /// The settlements, and the other sites a track or trail leads to (those with access `none` are no one's end).
    #[must_use]
    pub fn split(&self) -> (Self, Vec<&SiteIn>) {
        let towns = self.sites.iter().filter(|s| s.settled()).cloned().collect();
        let tied = |s: &&SiteIn| !s.settled() && s.access.is_some() && matches!(s.access_class.as_deref(), Some("track" | "trail"));
        (Self { format: self.format, sites: towns }, self.sites.iter().filter(tied).collect())
    }

    /// # Errors
    /// An unreadable or malformed file, another format, a duplicate key.
    pub fn load(path: &Path) -> Result<Self, String> {
        let at = |e: String| format!("{}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| at(e.to_string()))?;
        let file: Self = serde_json::from_str(&text).map_err(|e| at(e.to_string()))?;
        if ![SITES_FORMAT, SITES_FORMAT_V2].contains(&file.format) {
            return Err(at(format!("format {} (this tool reads {SITES_FORMAT} and {SITES_FORMAT_V2})", file.format)));
        }
        let mut keys: Vec<&str> = file.sites.iter().map(|s| s.key.as_str()).collect();
        keys.sort_unstable();
        if let Some(&[key, _]) = keys.windows(2).find(|w| w[0] == w[1]) {
            return Err(at(format!("site key `{key}` twice")));
        }
        Ok(file)
    }
}
