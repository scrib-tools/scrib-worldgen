//! A tree recipe (`recipes/trees/<id>.toml`): the growth species, which trees to bake and the limits of the output.
//! Every tunable is in the file with its unit in a comment; none lives in code. What Arbrume has and
//! no recipe sets keeps Arbrume's default.
use arbrume_core::species::Species;
use arbrume_gen::{LodOptions, preset_toml, species_with_overrides};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Version of the recipe format.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub format: u32,
    /// Name of the species in the output; also the name of the recipe file.
    pub id: String,
    pub growth: Growth,
    pub trees: Trees,
    pub lods: Lods,
    pub impostor: Impostor,
    pub capsules: Capsules,
}

/// Where the growth species comes from: exactly one of `file` and `preset`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Growth {
    /// Arbrume species file, relative to the recipe.
    pub file: Option<PathBuf>,
    /// Name of a preset built into Arbrume.
    pub preset: Option<String>,
    /// Dotted path of a species parameter -> value (`arbrume_gen::species_with_overrides`).
    #[serde(default)]
    pub overrides: toml::Table,
}

/// One tree is baked per seed and age.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trees {
    pub seeds: Vec<u64>,
    /// Growth cycles, about one a year.
    pub ages: Vec<u16>,
    /// Factor on every length and radius.
    pub scale: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lods {
    /// Most triangles of each mesh level, finest first.
    pub triangles: Vec<usize>,
    /// Largest distance (m) of the finest level from the smooth shape; coarser when the budget asks for it.
    pub tolerance_m: f32,
    /// How fast the tolerance grows down the levels: `LodOptions::tolerance_exponent`. Less keeps more wood and fewer
    /// leaves.
    pub tolerance_exponent: f32,
    /// Limbs whose base radius is below this many tolerances of their level are left out, their leaves stay:
    /// `LodOptions::radius_factor`.
    pub radius_factor: f32,
}

/// The far level: `frames` x `frames` views in one square atlas.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Impostor {
    /// Views along each side of the atlas.
    pub frames: u32,
    /// Texels along each side of a view.
    pub frame_size: u32,
}

/// Limits of the collision capsules (`crate::capsules`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capsules {
    /// Wood thinner than this radius (m) has no collision.
    pub min_radius_m: f32,
    /// Largest distance (m) between the surface of a capsule and the wood it stands for.
    pub tolerance_m: f32,
    /// Most capsules of one tree; 0 for none.
    pub max_count: usize,
    /// Highest branching order that gets capsules: 0 the trunk alone, 1 its limbs too.
    pub max_order: u8,
}

/// A recipe with its growth species resolved, ready to bake.
#[derive(Clone, Debug)]
pub struct Plan {
    pub recipe: Recipe,
    pub species: Species,
}

fn want(ok: bool, field: &str, want: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("`{field}`: want {want}"))
    }
}

/// Not empty and nothing twice.
fn distinct<T: Ord>(values: &[T]) -> bool {
    let set: std::collections::BTreeSet<_> = values.iter().collect();
    !values.is_empty() && set.len() == values.len()
}

impl Recipe {
    /// Parse and validate a recipe.
    ///
    /// # Errors
    /// TOML errors, an unknown key, a value out of range.
    pub fn parse(text: &str) -> Result<Self, String> {
        let recipe: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        recipe.validate()?;
        Ok(recipe)
    }

    fn validate(&self) -> Result<(), String> {
        want(self.format == FORMAT, "format", "1")?;
        // The id is part of file and node names.
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let id = !self.id.is_empty() && self.id.chars().all(plain);
        want(id, "id", "lower-case letters, digits and `_`")?;
        let growth = &self.growth;
        let one = growth.file.is_some() != growth.preset.is_some();
        want(one, "growth", "one of `file` and `preset`")?;

        let Trees { seeds, ages, scale } = &self.trees;
        want(distinct(seeds), "trees.seeds", "one or more, each once")?;
        let grown = distinct(ages) && ages.iter().all(|age| (1..=500).contains(age));
        want(grown, "trees.ages", "one or more of 1 to 500, each once")?;
        want((0.05..=20.0).contains(scale), "trees.scale", "0.05 to 20")?;

        let most = LodOptions::MAX_BUDGETS;
        let budgets = &self.lods.triangles;
        let falling = budgets.windows(2).all(|pair| pair[1] < pair[0]);
        let count = (1..=most).contains(&budgets.len()) && !budgets.contains(&0);
        let wanted = format!("1 to {most} budgets above 0, each below the one before");
        want(falling && count, "lods.triangles", &wanted)?;

        let Lods {
            tolerance_m,
            tolerance_exponent,
            radius_factor,
            ..
        } = self.lods;
        want(
            (0.0005..=0.2).contains(&tolerance_m),
            "lods.tolerance_m",
            "0.0005 to 0.2",
        )?;
        want(
            (0.0..=3.0).contains(&tolerance_exponent),
            "lods.tolerance_exponent",
            "0 to 3",
        )?;

        want(
            (0.0..=10.0).contains(&radius_factor),
            "lods.radius_factor",
            "0 to 10",
        )?;

        // Powers of two, so that each mipmap of the atlas halves whole views and none bleeds into the next.
        let Impostor { frames, frame_size } = self.impostor;
        let power = |n: u32, low: u32, high: u32| n.is_power_of_two() && (low..=high).contains(&n);
        want(
            power(frames, 2, 32),
            "impostor.frames",
            "a power of two, 2 to 32",
        )?;
        let size = power(frame_size, 16, 512) && frames * frame_size <= 8192;
        let wanted = "a power of two, 16 to 512, and an atlas of at most 8192 texels a side";
        want(size, "impostor.frame_size", wanted)?;

        let Capsules {
            min_radius_m,
            tolerance_m,
            max_count,
            ..
        } = self.capsules;
        want(
            (0.01..=10.0).contains(&min_radius_m),
            "capsules.min_radius_m",
            "0.01 to 10",
        )?;
        want(
            (0.001..=1.0).contains(&tolerance_m),
            "capsules.tolerance_m",
            "0.001 to 1",
        )?;
        want(max_count <= 256, "capsules.max_count", "0 to 256")
    }

    /// The growth species, with the overrides applied; `dir` is the folder of the recipe.
    fn species(&self, dir: &Path) -> Result<Species, String> {
        let file = self.growth.file.as_ref().map(|file| dir.join(file));
        let (text, from) = match (&file, &self.growth.preset) {
            (Some(path), _) => {
                let from = path.display().to_string();
                (
                    std::fs::read_to_string(path).map_err(|e| format!("{from}: {e}"))?,
                    from,
                )
            }
            (None, name) => {
                let name = name.as_deref().unwrap_or_default();
                let text = preset_toml(name)
                    .ok_or_else(|| format!("`growth.preset`: Arbrume has no `{name}`"))?;
                (text.to_owned(), format!("preset `{name}`"))
            }
        };
        let mut species = species_with_overrides(&text, &self.growth.overrides)
            .map_err(|e| format!("{from}: {e}"))?;
        // Image files a species names are found next to it.
        species.asset_dir = file.and_then(|path| path.parent().map(Path::to_path_buf));
        Ok(species)
    }
}

impl Plan {
    /// Read the recipe at `path` and its growth species.
    ///
    /// # Errors
    /// An unreadable or invalid file (named in the message), or an `id` that is not the name of the file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let at = |e: String| format!("{}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| at(e.to_string()))?;
        let recipe = Recipe::parse(&text).map_err(at)?;
        let named = path
            .file_stem()
            .is_some_and(|stem| stem == recipe.id.as_str());
        want(named, "id", "the name of the file").map_err(at)?;
        let species = recipe
            .species(path.parent().unwrap_or(Path::new("")))
            .map_err(at)?;
        Ok(Self { recipe, species })
    }
}
