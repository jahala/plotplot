//! What a run plants: the harnesses found or asked for, and the beds kept from the template.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;

use crate::cli::Profile;
use crate::error::{Error, Result, one_line};
use crate::harness::Harness;
use crate::{files, install, lock};

/// What the minimal profile plants: the judge of the diff, and nothing else
/// (jahala/plotplot issue 17). Everything else the minimal profile writes, it writes for
/// weeder: its hooks, the git hooks it declared, the garden block that names it.
pub const MINIMAL_BEDS: [&str; 1] = ["weeder"];

/// Which harnesses this machine and this repository already know about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detected {
    /// The harnesses whose CLI is on the search path.
    pub on_path: Vec<Harness>,
    /// The harnesses this repository already carries a project configuration for.
    pub configured: Vec<Harness>,
}

/// The CLI each harness is called by on a search path.
fn cli_name(harness: Harness) -> &'static str {
    // The three vendors' commands are their own names; this says so once rather than
    // leaving `Harness::name` to mean two things.
    harness.name()
}

/// What this repository already carries for a harness: a project settings file for Claude
/// and Gemini, a project directory for Codex.
fn project_marker(harness: Harness) -> &'static str {
    match harness {
        Harness::Claude => install::CLAUDE_SETTINGS,
        Harness::Gemini => install::GEMINI_SETTINGS,
        Harness::Codex => ".codex",
    }
}

/// Which harnesses are on `search_path`, and which this repository already configures.
///
/// The search path arrives as an argument rather than being read here: this is a fact of
/// the environment the process was started in, and the library is told it.
pub fn detect(root: &Path, search_path: Option<&OsStr>) -> Detected {
    let mut on_path = Vec::new();
    let mut configured = Vec::new();
    for harness in Harness::ALL {
        if files::find_on_path(cli_name(harness), search_path).is_some() {
            on_path.push(harness);
        }
        if root.join(project_marker(harness)).exists() {
            configured.push(harness);
        }
    }
    Detected {
        on_path,
        configured,
    }
}

/// The harnesses this run plants.
///
/// A `--harness` list is an explicit ask and is taken as given: Gemini and Codex are planted
/// by writing their project files, which the stem does itself, so a planter may plant a
/// harness before installing it. With no list, what was detected is what is planted.
pub fn chosen(requested: Option<&[Harness]>, detected: &Detected) -> Vec<Harness> {
    if let Some(requested) = requested {
        return Harness::ALL
            .into_iter()
            .filter(|harness| requested.contains(harness))
            .collect();
    }
    Harness::ALL
        .into_iter()
        .filter(|harness| {
            detected.on_path.contains(harness) || detected.configured.contains(harness)
        })
        .collect()
}

/// The beds this run plants, out of the judges a lock pins.
///
/// `--beds` overrides the profile. The minimal profile keeps the beds [`MINIMAL_BEDS`]
/// names; the full profile keeps every judge the lock pins.
///
/// # Errors
///
/// [`Error::Bed`] naming a bed the lock does not pin, because a bed the lock cannot resolve
/// is a bed nothing can verify, and planting it would be a claim about bytes nobody has.
pub fn chosen_beds(
    profile: Profile,
    requested: Option<&[String]>,
    judges: &BTreeMap<String, lock::Judge>,
) -> Result<Vec<String>> {
    let wanted: Vec<String> = match (requested, profile) {
        (Some(requested), _) => requested.to_vec(),
        (None, Profile::Minimal) => MINIMAL_BEDS.iter().map(|bed| (*bed).to_owned()).collect(),
        (None, Profile::Full) => return Ok(judges.keys().cloned().collect()),
    };

    let mut beds = Vec::with_capacity(wanted.len());
    for bed in wanted {
        if !judges.contains_key(&bed) {
            return Err(Error::Bed {
                bed: bed.clone(),
                problem: format!(
                    "is not pinned by the lock, which pins {}",
                    judges.keys().cloned().collect::<Vec<_>>().join(", ")
                ),
            });
        }
        if !beds.contains(&bed) {
            beds.push(bed);
        }
    }
    Ok(beds)
}

/// A lock template with every judge but `beds` taken out, as TOML.
///
/// The template is read as a table rather than as a [`lock::Lock`], so a key the stem does not
/// know survives into the lock a planter ends up carrying. What comes out is put back
/// through [`lock::parse_lock`], so a filtered lock the contracts would refuse never
/// reaches disk.
///
/// # Errors
///
/// [`Error::Toml`] naming the template when it is not TOML or has no judges table,
/// [`Error::Bed`] when a chosen bed is not in it, and whatever [`lock::parse_lock`] refuses
/// of the result.
pub fn filter_lock(template: &str, template_path: &Path, beds: &[String]) -> Result<String> {
    let refuse = |message: String| Error::Toml {
        path: template_path.to_path_buf(),
        message,
    };

    let mut table: toml::Table = template
        .parse()
        .map_err(|error: toml::de::Error| refuse(one_line(&error.to_string())))?;

    let judges = match table.get("judges") {
        Some(toml::Value::Table(judges)) => judges.clone(),
        _ => return Err(refuse("it pins no judges table".to_owned())),
    };

    let mut kept = toml::map::Map::new();
    for bed in beds {
        let judge = judges.get(bed).ok_or_else(|| Error::Bed {
            bed: bed.clone(),
            problem: format!("is not pinned by {}", template_path.display()),
        })?;
        kept.insert(bed.clone(), judge.clone());
    }
    table.insert("judges".to_owned(), toml::Value::Table(kept));

    let text =
        toml::to_string_pretty(&table).map_err(|error| refuse(one_line(&error.to_string())))?;
    lock::parse_lock(&text)?;
    Ok(text)
}
