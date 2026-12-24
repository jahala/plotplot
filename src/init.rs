//! `plotplot init`: plant the garden in this repository, and change nothing on the way back.
//!
//! `init` composes what the other faces already do and adds nothing they do: the lock
//! resolves the judges, `bundle` generates the three vendor bundles, `plant` renders the
//! garden block, the git hooks and the git configuration, `install` puts each bundle where
//! its vendor looks. What lives here is the order, the choosing, and the one rule the whole
//! face turns on: every write compares the bytes first, so a second run writes nothing and
//! says `nothing to do`.
//!
//! Two things it never does. It never installs anything globally: a judge goes into
//! `.plotplot/bin/`, a bundle into `.plotplot/bundles/`, and the vendors are asked for
//! project scope. And it never edits a user-scope settings file; where a vendor's own
//! install command records something at user scope, the note says so and the stem still
//! wrote nothing there.

pub mod choice;
pub mod gate;
pub mod on_github;

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::bundle::{BundleInput, FileTree};
use crate::cli::InitArgs;
use crate::error::{Error, Result};
use crate::fetch::Https;
use crate::harness::Harness;
use crate::init::choice::{Detected, chosen, chosen_beds, detect, filter_lock};
use crate::init::gate::{is_stems_own, write_weeder_guardrails, write_workflow};
use crate::init::on_github::{GithubStop, github};
use crate::lock::Lock;
use crate::lock::judges::JudgeState;
use crate::plant::{garden_block, gitconfig, githooks, gitignore};
use crate::platform::gh::{Gh, GhCli};
use crate::platform::policy;
use crate::{bundle, files, git, install, layout, lock, manifest, platform};

/// What `init` prints when a run changed nothing.
pub const NOTHING: &str = "nothing to do";

/// Exit codes. Zero is a planted repository; the other three are the three ways this face
/// stops, and each is a different thing for a planter to do about it.
pub const PLANTED: i32 = 0;
/// The command itself was wrong: a flag the run needed was not given, or `--github` was asked
/// of a repository it cannot reach (no `gh`, or no origin on github.com).
pub const USAGE: i32 = 2;
/// The lock could not be resolved, so nothing was planted. Fail closed.
pub const REFUSED: i32 = 3;
/// Something the run needed could not be read or written.
pub const FAILED: i32 = 1;

/// What one run of `init` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Planted {
    /// One entry per file or setting whose bytes changed, in the order they were written.
    pub changed: Vec<String>,
    /// What the planter has to know: what a vendor cannot do at project scope, what waits
    /// on their trust, what a vendor recorded outside the repository.
    pub notes: Vec<String>,
}

/// The name a planted repository's own manifest takes: the directory it sits in, or, when
/// that is not a name the contracts accept, the last segment of its `origin` remote.
///
/// # Errors
///
/// [`Error::Manifest`] when neither yields a name matching the schema's pattern, naming
/// both of the things it looked at, because guessing a name here would put a manifest the
/// contracts refuse into somebody's repository.
pub fn repository_name(root: &Path, remote: Option<&str>) -> Result<String> {
    // The remote names the repository; the directory is whatever the clone was called. A
    // Conductor workspace, a worktree or a scratch clone carries the same repository under
    // another directory name, and the manifest must say which repository it is.
    let from_remote = remote
        .map(|url| {
            url.trim_end_matches('/')
                .trim_end_matches(".git")
                .rsplit(['/', ':'])
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .unwrap_or_default();
    if let Some(name) = as_manifest_name(&from_remote) {
        return Ok(name);
    }
    let directory = root.file_name().and_then(OsStr::to_str).unwrap_or_default();
    if let Some(name) = as_manifest_name(directory) {
        return Ok(name);
    }
    Err(Error::Manifest {
        bed: directory.to_owned(),
        problem: format!(
            "neither the directory name \"{directory}\" nor the origin remote \
             \"{from_remote}\" is a name the manifest schema accepts; write garden.json by \
             hand with a name matching ^[a-z][a-z0-9-]*$"
        ),
    })
}

/// `candidate` as a manifest name, or `None` when nothing usable is left.
///
/// Letters and digits survive lowercased, everything else becomes one hyphen, and the name
/// has to start with a letter. This is the schema's own pattern and nothing looser.
fn as_manifest_name(candidate: &str) -> Option<String> {
    let mut name = String::with_capacity(candidate.len());
    for character in candidate.chars() {
        if character.is_ascii_alphanumeric() {
            name.push(character.to_ascii_lowercase());
        } else if !name.ends_with('-') && !name.is_empty() {
            name.push('-');
        }
    }
    let name = name.trim_end_matches('-').to_owned();
    if name.starts_with(|c: char| c.is_ascii_lowercase()) {
        Some(name)
    } else {
        None
    }
}

/// The planted repository's own `garden.json`: a name and the one kind that says this is not
/// a bed (contracts v1.3.0).
pub fn repository_manifest(name: &str) -> String {
    format!(
        "{{\n  \"name\": \"{name}\",\n  \"kind\": [\n    \"{}\"\n  ]\n}}\n",
        manifest::REPOSITORY_KIND
    )
}

/// `plotplot init`: plant, and print one line per change.
///
/// The search path arrives as an argument for the reason the repository root does: nothing
/// in the library reads the environment. `main` reads both and passes them down.
pub fn run(
    root: &Path,
    args: &InitArgs,
    search_path: Option<&OsStr>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let detected = detect(root, search_path);
    let harnesses = chosen(args.harness.as_deref(), &detected);
    let _ = writeln!(stderr, "{}", detection_line(&detected, &harnesses));

    let existing = match lock::read_lock(root) {
        Ok(existing) => existing,
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return FAILED;
        }
    };
    if existing.is_none() && args.lock.is_none() {
        let _ = writeln!(
            stderr,
            "this repository pins no {}, so init needs --lock <path> naming the template to \
             copy it from",
            layout::GARDEN_LOCK
        );
        return USAGE;
    }

    match plant(root, args, &harnesses, existing) {
        Ok(mut planted) => {
            let stop = if args.github {
                let gh = files::find_on_path(platform::gh::GH, search_path)
                    .map(|program| GhCli { program });
                github(
                    root,
                    origin_url(root).as_deref(),
                    gh.as_ref().map(|gh| gh as &dyn Gh),
                    &mut planted,
                )
            } else {
                None
            };
            report(&planted, stop.as_ref(), stdout, stderr)
        }
        Err(Refusal::Unresolved(reasons)) => {
            for reason in &reasons {
                let _ = writeln!(stderr, "{reason}");
            }
            let _ = writeln!(
                stderr,
                "nothing was planted: the stem runs only judges the lock can account for"
            );
            REFUSED
        }
        Err(Refusal::Failed(error)) => {
            let _ = writeln!(stderr, "{error}");
            FAILED
        }
    }
}

/// What `init` prints after planting, and the exit code it answers.
///
/// The notes first, then one line per change on stdout, or `nothing to do` when a finished
/// run changed nothing. When `--github` stopped short, what it could not do follows on
/// stderr, after everything the run did change.
pub fn report(
    planted: &Planted,
    stop: Option<&GithubStop>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    for note in &planted.notes {
        let _ = writeln!(stderr, "{note}");
    }
    let lines = match (planted.changed.is_empty(), stop) {
        (true, None) => Some(NOTHING.to_owned()),
        (true, Some(_)) => None,
        (false, _) => Some(planted.changed.join("\n")),
    };
    if let Some(lines) = lines
        && let Err(error) = writeln!(stdout, "{lines}")
    {
        let _ = writeln!(stderr, "stdout: {error}");
        return FAILED;
    }
    match stop {
        None => PLANTED,
        Some(GithubStop::Unreachable(why)) => {
            let _ = writeln!(stderr, "--github wrote nothing: {why}");
            USAGE
        }
        Some(GithubStop::Failed(error)) => {
            let _ = writeln!(stderr, "{error}");
            FAILED
        }
        Some(GithubStop::Unapplied(unapplied)) => {
            let _ = write!(stderr, "{}", platform::unapplied_text(unapplied));
            FAILED
        }
        Some(GithubStop::Blocked(unapplied)) => {
            let _ = writeln!(
                stderr,
                "{}GitHub blocks {} on a public repository without that policy, so ruleset \
                 \"{}\" was not applied",
                platform::unapplied_text(unapplied),
                policy::EVENT,
                platform::ruleset::RULESET_NAME
            );
            FAILED
        }
    }
}

/// The two ways planting stops, which are two different exit codes.
enum Refusal {
    /// The lock named a judge this machine could not account for. Nothing was planted.
    Unresolved(Vec<String>),
    /// Something could not be read or written.
    Failed(Error),
}

impl From<Error> for Refusal {
    fn from(error: Error) -> Refusal {
        Refusal::Failed(error)
    }
}

/// Plant, in the order §5 of `docs/plans/stem.md` gives.
///
/// Nothing after the lock runs until the lock resolves, so a repository whose judges cannot
/// be accounted for keeps whatever it had.
fn plant(
    root: &Path,
    args: &InitArgs,
    harnesses: &[Harness],
    existing: Option<Lock>,
) -> std::result::Result<Planted, Refusal> {
    let mut planted = Planted::default();

    // 3. The lock: written from the template when there is none, then always resolved,
    //    because the resolving is what puts the beds' manifests where everything else reads
    //    them from.
    let lock = match existing {
        Some(lock) => lock,
        None => write_lock(root, args, &mut planted)?,
    };
    resolve(root, &lock, &mut planted)?;

    // 4. The bundles, from the beds the resolved lock placed.
    let beds = manifest::load_beds(root)?;
    let skills = bundle::read_skills(root, &beds)?;
    let input = BundleInput {
        stem_version: crate::VERSION,
        season: &lock.season,
        beds: &beds,
        skills: &skills,
    };
    for name in manifest::unplantable_channels(root)? {
        planted.notes.push(format!(
            "{name}: declares an MCP face with no launch line, so it is a channel the stem \
             cannot plant yet"
        ));
    }

    let stem = bundle::running_stem()?;
    for harness in harnesses {
        let tree = bundle::generate(*harness, &input)?;
        write_bundle(root, *harness, &tree, &stem, &mut planted)?;

        // 5. The install, in the vendor's own mechanism or the vendor's own project file.
        let installed = install::install(root, *harness, &tree)?;
        planted.changed.extend(installed.changed);
        planted.notes.extend(installed.notes);
    }

    // 6. The stem the post-commit hook seals each commit with.
    let hook_stem = layout::hook_stem(root);
    if files::copy_if_changed(&stem, &hook_stem)? {
        planted.changed.push(install::relative(root, &hook_stem));
    }

    //    The git hooks, the configuration that makes git run them, and the ignores that keep
    //    the stem's own state out of every commit.
    write_git_hooks(root, &beds, &mut planted)?;
    write_git_config(root, &mut planted)?;
    write_gitignore(root, &mut planted)?;
    write_weeder_guardrails(root, &mut planted)?;

    // 7. The garden block, and the repository's own manifest.
    write_garden_block(root, &lock, &beds, &mut planted)?;
    write_own_manifest(root, &mut planted)?;

    // 8. The gate every pull request passes.
    write_workflow(root, is_stems_own(root)?, &mut planted)?;

    Ok(planted)
}

/// Copy the template the planter named, filtered to the chosen beds.
fn write_lock(
    root: &Path,
    args: &InitArgs,
    planted: &mut Planted,
) -> std::result::Result<Lock, Refusal> {
    let Some(template_path) = &args.lock else {
        // `run` refuses this before planting starts; this says the same where the value is
        // needed, rather than unwrapping an option somebody else checked.
        return Err(Refusal::Failed(Error::Io {
            path: PathBuf::from(layout::GARDEN_LOCK),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "init needs --lock <path> to write a garden.lock from",
            ),
        }));
    };
    let template = std::fs::read_to_string(template_path).map_err(Error::io(template_path))?;
    let judges = lock::parse_lock_at(template_path, &template)?.judges;
    let beds = chosen_beds(args.profile, args.beds.as_deref(), &judges)?;
    let text = filter_lock(&template, template_path, &beds)?;

    let path = layout::garden_lock(root);
    if files::write_if_changed(&path, text.as_bytes())? {
        planted.changed.push(layout::GARDEN_LOCK.to_owned());
    }
    Ok(lock::parse_lock(&text)?)
}

/// Resolve every judge the lock pins, and refuse to plant when any cannot be accounted for.
fn resolve(root: &Path, lock: &Lock, planted: &mut Planted) -> std::result::Result<(), Refusal> {
    let reports = lock::judges::verify(root, lock, lock::platform(), &Https)?;
    let unresolved: Vec<String> = reports
        .iter()
        .filter(|report| {
            !matches!(
                report.state,
                JudgeState::Verified | JudgeState::Fetched { .. }
            )
        })
        .map(lock::judges::line)
        .collect();
    if !unresolved.is_empty() {
        return Err(Refusal::Unresolved(unresolved));
    }
    for report in &reports {
        if matches!(report.state, JudgeState::Fetched { .. }) {
            planted.changed.push(lock::judges::line(report));
        }
    }
    Ok(())
}

/// One harness's bundle on disk, with the running stem in its `bin/`.
fn write_bundle(
    root: &Path,
    harness: Harness,
    tree: &FileTree,
    stem: &Path,
    planted: &mut Planted,
) -> Result<()> {
    let bundle = layout::bundle_dir(root, harness);
    for (relative, bytes) in &tree.0 {
        let path = bundle.join(relative);
        if files::write_if_changed(&path, bytes)? {
            planted.changed.push(install::relative(root, &path));
        }
    }
    let placed = bundle.join(bundle::STEM_BINARY);
    if files::copy_if_changed(stem, &placed)? {
        planted.changed.push(install::relative(root, &placed));
    }
    Ok(())
}

/// The four hook files under `core.hooksPath`, each runnable.
fn write_git_hooks(root: &Path, beds: &[crate::bed::Bed], planted: &mut Planted) -> Result<()> {
    for hook in crate::bed::GitHook::ALL {
        let path = layout::git_hook(root, hook);
        let script = githooks::render(hook, beds);
        let written = files::write_if_changed(&path, script.as_bytes())?;
        // The bit is set every run, not only when the bytes changed: a hook nothing can run
        // is a boundary that silently never fires, and that is worth one syscall.
        files::make_executable(&path)?;
        if written {
            planted.changed.push(install::relative(root, &path));
        }
    }
    Ok(())
}

/// `core.hooksPath`, and the receipts ref by name when origin has it.
fn write_git_config(root: &Path, planted: &mut Planted) -> Result<()> {
    let desired = gitconfig::desired();
    let current = gitconfig::read(root)?;
    let missing = gitconfig::missing(&desired, &current);
    if !missing.is_empty() {
        gitconfig::apply(root, &missing)?;
        for (key, value) in missing {
            planted.changed.push(format!("{key} {value}"));
        }
    }
    // The receipts ref travels when asked, never by a refspec: bring it now when origin has
    // it, so a fresh clone carries the receipts its history was sealed with.
    match gitconfig::fetch_receipts(root)? {
        gitconfig::Receipts::Fetched => planted
            .changed
            .push(format!("{} fetched from origin", gitconfig::RECEIPTS_REF)),
        gitconfig::Receipts::Unreachable(why) => planted.notes.push(format!(
            "origin could not be asked for {}, so no receipts were fetched: {why}",
            gitconfig::RECEIPTS_REF
        )),
        gitconfig::Receipts::AlreadyHere
        | gitconfig::Receipts::NoneOnRemote
        | gitconfig::Receipts::NoOrigin => {}
    }
    Ok(())
}

/// The stem's region of `.gitignore`, and every other line of that file left alone.
fn write_gitignore(root: &Path, planted: &mut Planted) -> Result<()> {
    let path = layout::gitignore(root);
    let existing = files::read_if_present(&path)?.unwrap_or_default();
    let text = format!(
        "{}\n",
        gitignore::replace_in(&existing)?.trim_end_matches('\n')
    );
    if files::write_if_changed(&path, text.as_bytes())? {
        planted.changed.push(layout::GITIGNORE.to_owned());
    }
    Ok(())
}

/// The garden block in `AGENTS.md`, and every other byte of that file left alone.
fn write_garden_block(
    root: &Path,
    lock: &Lock,
    beds: &[crate::bed::Bed],
    planted: &mut Planted,
) -> Result<()> {
    let path = layout::agents_md(root);
    let existing = files::read_if_present(&path)?.unwrap_or_default();
    let block = garden_block::render(&lock.season, beds);
    let planted_text = garden_block::replace_in(&existing, &block)?;
    if files::write_if_changed(&path, planted_text.as_bytes())? {
        planted.changed.push(layout::AGENTS_MD.to_owned());
    }
    Ok(())
}

/// The planted repository's own `garden.json`, written only when it has none.
fn write_own_manifest(root: &Path, planted: &mut Planted) -> Result<()> {
    let path = root.join(layout::GARDEN_JSON);
    if path.exists() {
        return Ok(());
    }
    let name = repository_name(root, origin_url(root).as_deref())?;
    let document = repository_manifest(&name);
    manifest::validate_repository(&document)?;
    if files::write_if_changed(&path, document.as_bytes())? {
        planted.changed.push(layout::GARDEN_JSON.to_owned());
    }
    Ok(())
}

/// The url of `origin`, or `None` when the repository has no such remote. A repository with
/// no remote is not a failure; it is a repository that has not been pushed anywhere.
pub(crate) fn origin_url(root: &Path) -> Option<String> {
    let url = git::text(root, &["remote", "get-url", "origin"]).ok()?;
    let url = url.trim();
    (!url.is_empty()).then(|| url.to_owned())
}

/// What `init` says it found before it plants anything.
fn detection_line(detected: &Detected, harnesses: &[Harness]) -> String {
    let names = |list: &[Harness]| {
        if list.is_empty() {
            "none".to_owned()
        } else {
            list.iter()
                .map(|harness| harness.name())
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    format!(
        "on PATH: {}; already configured here: {}; planting: {}",
        names(&detected.on_path),
        names(&detected.configured),
        names(harnesses)
    )
}

#[cfg(test)]
mod tests;
