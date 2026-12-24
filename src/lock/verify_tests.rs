//! The tests of `lock` and its modules.

use std::path::PathBuf;

use super::judges::*;
use super::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::error::Error;
use crate::fetch::FromMap;
use crate::manifest::GitInstall;
use crate::{files, layout};

/// The platform the fixture locks in these tests pin, whatever machine runs them: what
/// is under test is the resolving, not this build's own triple.
const PLATFORM: &str = "aarch64-apple-darwin";
const OTHER_PLATFORM: &str = "x86_64-unknown-linux-musl";
const URL: &str = "https://example.invalid/weeder-aarch64-apple-darwin.tar.gz";

/// The judge's own executable, small and real: it reads a payload and allows, which is
/// the bed contract the umbrella ruled on 2026-09-08.
const EXECUTABLE: &[u8] = b"#!/bin/sh\ncat >/dev/null\nexit 0\n";
const SKILL: &[u8] = b"# weeder\n\nThe judge of the diff.\n";

fn weeder_manifest() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("contracts/fixtures/manifest/weeder.garden.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A .tar.gz built here, entry by entry, so the bytes the fetcher serves are a real
/// archive and not a recording of one.
fn tarball(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    for (name, bytes) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Regular);
        header.set_mode(0o755);
        header.set_mtime(0);
        header.set_size(bytes.len() as u64);
        builder
            .append_data(&mut header, name, *bytes)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    builder
        .into_inner()
        .expect("the tar closes")
        .finish()
        .expect("the gzip closes")
}

/// The artifact the tests fetch: the executable, the manifest and the skill at its root.
fn artifact() -> Vec<u8> {
    tarball(&[
        ("weeder", EXECUTABLE),
        ("garden.json", weeder_manifest().as_bytes()),
        ("SKILL.md", SKILL),
    ])
}

fn lock_pinning(judge: &str, platform: &str, url: &str, sha256: &str) -> Lock {
    let mut platforms = BTreeMap::new();
    platforms.insert(
        platform.to_owned(),
        Artifact {
            url: url.to_owned(),
            sha256: sha256.to_owned(),
        },
    );
    let mut judges = BTreeMap::new();
    judges.insert(
        judge.to_owned(),
        Judge {
            version: "0.1.0".to_owned(),
            npm: None,
            platforms,
            git: None,
            extra: BTreeMap::new(),
        },
    );
    Lock {
        season: "2026.09".to_owned(),
        judges,
        extra: BTreeMap::new(),
    }
}

fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .permissions()
        .mode()
}

fn only(reports: &[JudgeReport]) -> &JudgeReport {
    match reports {
        [one] => one,
        other => panic!("expected one report, got {other:?}"),
    }
}

/// Every file under `.plotplot/bin/`, sorted; empty when the directory is not there.
fn placed(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = match std::fs::read_dir(layout::bin_dir(root)) {
        Ok(entries) => entries
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

#[test]
fn a_matching_artifact_is_fetched_unpacked_placed_and_its_manifest_cached() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = artifact();
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", PLATFORM, URL, &digest);
    let fetcher = FromMap::serving(URL, bytes);

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a verified lock");
    assert_eq!(only(&reports).state, JudgeState::Fetched { manifest: true });
    assert_eq!(fetcher.calls(), [URL]);

    let binary = layout::judge_binary(root.path(), "weeder");
    assert!(binary.is_file(), "{} is not there", binary.display());
    assert_eq!(mode(&binary) & 0o111, 0o111, "the judge is not executable");
    assert_eq!(
        std::fs::read(&binary).expect("the placed judge"),
        EXECUTABLE
    );

    let recorded = std::fs::read_to_string(layout::judge_digest(root.path(), "weeder"))
        .expect("the digest companion");
    assert_eq!(recorded.trim(), digest);

    let cached = std::fs::read_to_string(layout::bed_manifest(root.path(), "weeder"))
        .expect("the cached manifest");
    assert_eq!(cached, weeder_manifest());

    // The whole artifact is kept, not only what was copied out of it.
    let skill = layout::bed_artifact(root.path(), "weeder").join("SKILL.md");
    assert_eq!(std::fs::read(&skill).expect("the skill"), SKILL);
}

#[test]
fn a_second_verify_is_verified_and_fetches_nothing() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = artifact();
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", PLATFORM, URL, &digest);
    let fetcher = FromMap::serving(URL, bytes);

    verify(root.path(), &lock, PLATFORM, &fetcher).expect("the first verify");
    assert_eq!(fetcher.calls().len(), 1);

    let again = verify(root.path(), &lock, PLATFORM, &fetcher).expect("the second verify");
    assert_eq!(only(&again).state, JudgeState::Verified);
    assert_eq!(fetcher.calls().len(), 1, "the second verify fetched again");
}

#[test]
fn a_digest_the_bytes_do_not_have_is_a_mismatch_and_places_nothing() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = artifact();
    let real = files::sha256(&bytes);
    let wrong = "0".repeat(64);
    let lock = lock_pinning("weeder", PLATFORM, URL, &wrong);
    let fetcher = FromMap::serving(URL, bytes);

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a report");
    assert_eq!(
        only(&reports).state,
        JudgeState::Mismatch {
            expected: wrong,
            actual: real,
        }
    );
    assert!(placed(root.path()).is_empty(), "{:?}", placed(root.path()));
    assert!(!layout::bed_manifest(root.path(), "weeder").exists());
}

#[test]
fn a_lock_that_moved_refetches_and_replaces_the_stale_judge() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = artifact();
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", PLATFORM, URL, &digest);
    let fetcher = FromMap::serving(URL, bytes);

    // What a bump leaves behind: the previous version's judge and the record of its bytes.
    let stale = "1".repeat(64);
    files::write(&layout::judge_binary(root.path(), "weeder"), "an old judge")
        .expect("a judge already on disk");
    files::write(
        &layout::judge_digest(root.path(), "weeder"),
        format!("{stale}\n"),
    )
    .expect("its companion");
    let old_artifact = layout::bed_artifact(root.path(), "weeder").join("left-over");
    files::write(&old_artifact, "from the previous artifact").expect("an old artifact file");

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a report");
    assert_eq!(only(&reports).state, JudgeState::Fetched { manifest: true });
    assert_eq!(
        fetcher.calls(),
        [URL],
        "the lock moved, so the bytes it names are fetched"
    );
    assert_eq!(
        std::fs::read(layout::judge_binary(root.path(), "weeder")).expect("the judge"),
        EXECUTABLE,
        "the stale judge was not replaced"
    );
    let recorded = std::fs::read_to_string(layout::judge_digest(root.path(), "weeder"))
        .expect("the digest companion");
    assert_eq!(
        recorded.trim(),
        digest,
        "the record still names the old bytes"
    );
    assert!(
        !old_artifact.exists(),
        "a file from the previous artifact survived beside the new one"
    );
}

#[test]
fn a_lock_that_moved_to_bytes_the_remote_does_not_serve_is_a_mismatch_and_keeps_the_old_judge() {
    let root = tempfile::tempdir().expect("a temp root");
    let served = artifact();
    let pinned = "2".repeat(64);
    let lock = lock_pinning("weeder", PLATFORM, URL, &pinned);
    let fetcher = FromMap::serving(URL, served.clone());

    let stale = "1".repeat(64);
    files::write(&layout::judge_binary(root.path(), "weeder"), "an old judge")
        .expect("a judge already on disk");
    files::write(
        &layout::judge_digest(root.path(), "weeder"),
        format!("{stale}\n"),
    )
    .expect("its companion");

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a report");
    assert_eq!(
        only(&reports).state,
        JudgeState::Mismatch {
            expected: pinned,
            actual: files::sha256(&served),
        }
    );
    assert_eq!(
        std::fs::read_to_string(layout::judge_binary(root.path(), "weeder"))
            .expect("the judge on disk"),
        "an old judge",
        "bytes the lock does not pin replaced the judge"
    );
    assert_eq!(
        std::fs::read_to_string(layout::judge_digest(root.path(), "weeder"))
            .expect("the companion")
            .trim(),
        stale,
        "the record moved although nothing was placed"
    );
}

#[test]
fn a_platform_the_judge_does_not_cover_is_missing_and_names_it() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = artifact();
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", OTHER_PLATFORM, URL, &digest);
    let fetcher = FromMap::serving(URL, bytes);

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a report");
    match &only(&reports).state {
        JudgeState::Missing(reason) => assert!(reason.contains(PLATFORM), "{reason}"),
        other => panic!("got {other:?}"),
    }
    assert!(fetcher.calls().is_empty());
}

#[test]
fn an_artifact_with_no_manifest_is_fetched_and_says_so() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = tarball(&[("tilth", EXECUTABLE)]);
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("tilth", PLATFORM, URL, &digest);
    let fetcher = FromMap::serving(URL, bytes);

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a report");
    assert_eq!(
        only(&reports).state,
        JudgeState::Fetched { manifest: false }
    );
    assert_eq!(placed(root.path()), ["tilth", "tilth.sha256"]);
    assert!(
        !layout::bed_manifest(root.path(), "tilth").exists(),
        "an artifact with no manifest cached one anyway"
    );
}

#[test]
fn the_executable_is_the_one_the_manifest_names_and_not_the_lock_key() {
    let root = tempfile::tempdir().expect("a temp root");
    let manifest = weeder_manifest().replace(
        "\"install\": {\n    \"cargo\": \"weeder\",",
        "\"install\": {\n    \"binary_name\": \"weeder-cli\",\n    \"cargo\": \"weeder\",",
    );
    assert!(manifest.contains("weeder-cli"), "the fixture edit missed");
    let bytes = tarball(&[
        ("weeder-cli", EXECUTABLE),
        ("garden.json", manifest.as_bytes()),
    ]);
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", PLATFORM, URL, &digest);
    let fetcher = FromMap::serving(URL, bytes);

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a report");
    assert_eq!(only(&reports).state, JudgeState::Fetched { manifest: true });
    assert_eq!(placed(root.path()), ["weeder-cli", "weeder-cli.sha256"]);

    // And the second run finds it under that name rather than under the lock's key.
    let again = verify(root.path(), &lock, PLATFORM, &fetcher).expect("the second verify");
    assert_eq!(only(&again).state, JudgeState::Verified);
    assert_eq!(fetcher.calls().len(), 1);
}

#[test]
fn an_artifact_missing_the_executable_it_names_is_refused_by_path() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = tarball(&[("garden.json", weeder_manifest().as_bytes())]);
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", PLATFORM, URL, &digest);
    let fetcher = FromMap::serving(URL, bytes);

    match verify(root.path(), &lock, PLATFORM, &fetcher) {
        Err(Error::Archive { path, problem }) => {
            assert_eq!(path, layout::bed_artifact(root.path(), "weeder"));
            assert!(problem.contains("weeder"), "{problem}");
        }
        other => panic!("got {other:?}"),
    }
}

#[test]
fn a_zip_artifact_is_refused_by_name_rather_than_half_unpacked() {
    let root = tempfile::tempdir().expect("a temp root");
    let url = "https://example.invalid/weeder-x86_64-pc-windows-msvc.zip";
    let bytes = artifact();
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", PLATFORM, url, &digest);
    let fetcher = FromMap::serving(url, bytes);

    match verify(root.path(), &lock, PLATFORM, &fetcher) {
        Err(Error::Archive { path, problem }) => {
            assert_eq!(path, PathBuf::from(url));
            assert!(problem.contains("zip"), "{problem}");
        }
        other => panic!("got {other:?}"),
    }
    assert!(placed(root.path()).is_empty());
}

#[test]
fn a_url_that_gives_up_no_bytes_is_an_error_and_not_a_verdict() {
    let root = tempfile::tempdir().expect("a temp root");
    let lock = lock_pinning("weeder", PLATFORM, URL, &"0".repeat(64));
    let fetcher = FromMap::serving("https://example.invalid/other.tar.gz", Vec::new());

    match verify(root.path(), &lock, PLATFORM, &fetcher) {
        Err(Error::Fetch { url, .. }) => assert_eq!(url, URL),
        other => panic!("got {other:?}"),
    }
}

#[test]
fn a_judge_pinned_by_nothing_at_all_is_missing_rather_than_a_panic() {
    let root = tempfile::tempdir().expect("a temp root");
    let mut judges = BTreeMap::new();
    judges.insert(
        "weeder".to_owned(),
        Judge {
            version: "0.1.0".to_owned(),
            npm: None,
            platforms: BTreeMap::new(),
            git: None,
            extra: BTreeMap::new(),
        },
    );
    let lock = Lock {
        season: "2026.09".to_owned(),
        judges,
        extra: BTreeMap::new(),
    };
    let fetcher = FromMap::serving(URL, Vec::new());

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a report");
    assert!(matches!(only(&reports).state, JudgeState::Missing(_)));
}

#[test]
fn judges_are_reported_in_name_order() {
    let root = tempfile::tempdir().expect("a temp root");
    let mut lock = lock_pinning("weeder", OTHER_PLATFORM, URL, &"0".repeat(64));
    for name in ["tilth", "copeca"] {
        let judge = lock
            .judges
            .get("weeder")
            .cloned()
            .expect("the weeder judge");
        lock.judges.insert(name.to_owned(), judge);
    }
    let fetcher = FromMap::serving(URL, Vec::new());

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("three reports");
    assert_eq!(
        reports
            .iter()
            .map(|report| report.name.as_str())
            .collect::<Vec<_>>(),
        ["copeca", "tilth", "weeder"]
    );
}

#[test]
fn each_state_has_its_own_line() {
    let report = |state| JudgeReport {
        name: "tilth".to_owned(),
        version: "0.10.1".to_owned(),
        state,
    };
    assert_eq!(line(&report(JudgeState::Verified)), "tilth 0.10.1 verified");
    assert_eq!(
        line(&report(JudgeState::Fetched { manifest: true })),
        "tilth 0.10.1 fetched"
    );
    assert_eq!(
        line(&report(JudgeState::Fetched { manifest: false })),
        "tilth 0.10.1 fetched, no manifest in artifact"
    );
    assert_eq!(
        line(&report(JudgeState::Missing("no artifact for x".to_owned()))),
        "tilth 0.10.1 missing: no artifact for x"
    );
    assert_eq!(
        line(&report(JudgeState::Mismatch {
            expected: "aa".to_owned(),
            actual: "bb".to_owned(),
        })),
        "tilth 0.10.1 mismatch: expected aa, got bb"
    );
}

#[test]
fn only_verified_and_fetched_judges_count_as_resolved() {
    let report = |state| JudgeReport {
        name: "tilth".to_owned(),
        version: "0.10.1".to_owned(),
        state,
    };
    assert!(resolved(&[
        report(JudgeState::Verified),
        report(JudgeState::Fetched { manifest: false }),
    ]));
    assert!(!resolved(&[report(JudgeState::Missing("x".to_owned()))]));
    assert!(!resolved(&[report(JudgeState::Mismatch {
        expected: "a".to_owned(),
        actual: "b".to_owned(),
    })]));
}

#[test]
fn the_face_prints_a_line_per_judge_and_answers_zero() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = artifact();
    let digest = files::sha256(&bytes);
    let url = format!(
        "https://example.invalid/weeder-{}.tar.gz",
        crate::lock::platform()
    );
    let lock = lock_pinning("weeder", crate::lock::platform(), &url, &digest);
    files::write(
        &layout::garden_lock(root.path()),
        toml::to_string(&lock).expect("the lock serialises"),
    )
    .expect("a lock at the root");
    let fetcher = FromMap::serving(&url, bytes);

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = verify_face(root.path(), None, &fetcher, &mut stdout, &mut stderr);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
    assert_eq!(String::from_utf8_lossy(&stdout), "weeder 0.1.0 fetched\n");
    assert!(stderr.is_empty());
}

#[test]
fn the_face_answers_three_when_a_judge_is_missing() {
    let root = tempfile::tempdir().expect("a temp root");
    let lock = lock_pinning("weeder", "sparc-unknown-linux-gnu", URL, &"0".repeat(64));
    files::write(
        &layout::garden_lock(root.path()),
        toml::to_string(&lock).expect("the lock serialises"),
    )
    .expect("a lock at the root");
    let fetcher = FromMap::serving(URL, Vec::new());

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = verify_face(root.path(), None, &fetcher, &mut stdout, &mut stderr);
    assert_eq!(code, 3);
    let printed = String::from_utf8_lossy(&stdout);
    assert!(printed.starts_with("weeder 0.1.0 missing: "), "{printed}");
    assert!(printed.contains(crate::lock::platform()), "{printed}");
}

#[test]
fn the_face_answers_one_when_there_is_no_lock_to_verify() {
    let root = tempfile::tempdir().expect("a temp root");
    let fetcher = FromMap::serving(URL, Vec::new());

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = verify_face(root.path(), None, &fetcher, &mut stdout, &mut stderr);
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    let said = String::from_utf8_lossy(&stderr);
    assert!(said.contains(layout::GARDEN_LOCK), "{said}");
}

#[test]
fn archives_are_told_from_the_binaries_the_lock_pins_directly() {
    let into = tempfile::tempdir().expect("a temp dir");
    let archive = tarball(&[("weeder", b"#!/bin/sh\n")]);
    let unpacked = |url: &str| unpack(&archive, url, &into.path().join("artifact"));
    assert!(unpacked("https://example.invalid/weeder-aarch64-apple-darwin.tar.gz").is_ok());
    assert!(unpacked("https://example.invalid/weeder-aarch64-apple-darwin").is_err());
    assert!(unpacked("https://example.invalid/weeder.exe").is_err());
}

// ------------------------------------------------------------------ the git judge

fn git(at: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(at)
        .args(args)
        .output()
        .expect("git runs on the build machine");
    assert!(
        output.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A one-commit repository carrying a manifest, and the commit it is standing on.
fn origin(at: &Path) -> String {
    std::fs::create_dir_all(at).expect("the origin directory");
    git(at, &["init", "--quiet"]);
    git(at, &["config", "user.email", "fixture@example.invalid"]);
    git(at, &["config", "user.name", "fixture"]);
    std::fs::write(at.join(layout::GARDEN_JSON), weeder_manifest()).expect("the manifest");
    git(at, &["add", "."]);
    git(at, &["commit", "--quiet", "-m", "the fixture bed"]);
    git(at, &["rev-parse", "HEAD"]).trim().to_owned()
}

fn git_lock(url: &str, rev: &str) -> Lock {
    let mut judges = BTreeMap::new();
    judges.insert(
        "weeder".to_owned(),
        Judge {
            version: "0.1.0".to_owned(),
            npm: None,
            platforms: BTreeMap::new(),
            git: Some(GitInstall {
                url: url.to_owned(),
                rev: rev.to_owned(),
            }),
            extra: BTreeMap::new(),
        },
    );
    Lock {
        season: "2026.09".to_owned(),
        judges,
        extra: BTreeMap::new(),
    }
}

#[test]
fn a_judge_pinned_by_a_commit_is_cloned_checked_out_and_its_manifest_cached() {
    let scratch = tempfile::tempdir().expect("a temp scratch");
    let source = scratch.path().join("origin");
    let rev = origin(&source);
    let root = tempfile::tempdir().expect("a temp root");
    let lock = git_lock(&source.display().to_string(), &rev);
    let fetcher = FromMap::serving(URL, Vec::new());

    let reports = verify(root.path(), &lock, PLATFORM, &fetcher).expect("a clone");
    assert_eq!(only(&reports).state, JudgeState::Fetched { manifest: true });
    assert_eq!(
        std::fs::read_to_string(layout::bed_manifest(root.path(), "weeder"))
            .expect("the cached manifest"),
        weeder_manifest()
    );
    assert_eq!(
        git(
            &layout::bed_artifact(root.path(), "weeder"),
            &["rev-parse", "HEAD"]
        )
        .trim(),
        rev
    );

    let again = verify(root.path(), &lock, PLATFORM, &fetcher).expect("the second verify");
    assert_eq!(only(&again).state, JudgeState::Verified);
}

/// A second commit in `at`, whose manifest declares another version.
fn next_commit(at: &Path) -> String {
    let moved = weeder_manifest().replace("0.1.0", "0.2.0");
    assert_ne!(moved, weeder_manifest(), "the second manifest differs");
    std::fs::write(at.join(layout::GARDEN_JSON), moved).expect("the manifest");
    git(at, &["add", layout::GARDEN_JSON]);
    git(at, &["commit", "--quiet", "-m", "the next release"]);
    git(at, &["rev-parse", "HEAD"]).trim().to_owned()
}

#[test]
fn a_clone_on_another_commit_is_replaced_when_the_lock_moves() {
    let scratch = tempfile::tempdir().expect("a temp scratch");
    let source = scratch.path().join("origin");
    let first = origin(&source);
    let url = source.display().to_string();
    let root = tempfile::tempdir().expect("a temp root");
    let fetcher = FromMap::serving(URL, Vec::new());
    verify(root.path(), &git_lock(&url, &first), PLATFORM, &fetcher).expect("the first clone");

    let second = next_commit(&source);
    let moved = git_lock(&url, &second);
    let reports = verify(root.path(), &moved, PLATFORM, &fetcher).expect("the lock moved");
    assert_eq!(only(&reports).state, JudgeState::Fetched { manifest: true });
    let clone = layout::bed_artifact(root.path(), "weeder");
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]).trim(), second);
    assert!(
        std::fs::read_to_string(layout::bed_manifest(root.path(), "weeder"))
            .expect("the cached manifest")
            .contains("0.2.0"),
        "the manifest cached is the new commit's"
    );
    let again = verify(root.path(), &moved, PLATFORM, &fetcher).expect("the second verify");
    assert_eq!(only(&again).state, JudgeState::Verified);
}

#[test]
fn a_commit_the_repository_does_not_carry_is_refused_and_the_old_clone_stays() {
    let scratch = tempfile::tempdir().expect("a temp scratch");
    let source = scratch.path().join("origin");
    let first = origin(&source);
    let url = source.display().to_string();
    let root = tempfile::tempdir().expect("a temp root");
    let fetcher = FromMap::serving(URL, Vec::new());
    verify(root.path(), &git_lock(&url, &first), PLATFORM, &fetcher).expect("the first clone");

    let absent = git_lock(&url, &"0".repeat(40));
    // Twice, because what the first refusal leaves behind must not block the second.
    for _ in 0..2 {
        let refused = verify(root.path(), &absent, PLATFORM, &fetcher)
            .expect_err("no repository carries the zero commit");
        assert!(matches!(refused, Error::Git { .. }), "{refused}");
    }
    let clone = layout::bed_artifact(root.path(), "weeder");
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]).trim(), first);
}

// ------------------------------------------------------------------ the npm judge

/// A judge npm resolves from a folder on this machine, so no registry is asked.
fn npm_lock(package: &Path, version: &str) -> Lock {
    let mut lock = git_lock("", "");
    let judge = lock.judges.get_mut("weeder").expect("the judge");
    judge.git = None;
    judge.npm = Some("@plotplot/weeder".to_owned());
    judge.version = version.to_owned();
    std::fs::create_dir_all(package).expect("the package");
    std::fs::write(
        package.join("package.json"),
        format!(
            "{{\"name\": \"@plotplot/weeder\", \"version\": \"{version}\", \"bin\": \"weeder.js\"}}\n"
        ),
    )
    .expect("package.json");
    std::fs::write(
        package.join("weeder.js"),
        format!("#!/usr/bin/env node\nconsole.log('{version}');\n"),
    )
    .expect("the bin");
    lock
}

/// Put `package` where npm would have, and link its bin the way a first verify does.
fn installed(root: &Path, package: &Path) {
    let at = layout::npm_prefix(root, "weeder").join("node_modules/@plotplot/weeder");
    std::fs::create_dir_all(&at).expect("the installed package");
    for file in ["package.json", "weeder.js"] {
        std::fs::copy(package.join(file), at.join(file)).expect("a package file");
    }
    place_npm(root, "weeder", "@plotplot/weeder").expect("the bin is linked");
}

#[test]
fn an_npm_judge_is_settled_only_at_the_version_the_lock_pins() {
    let scratch = tempfile::tempdir().expect("a temp scratch");
    let root = tempfile::tempdir().expect("a temp root");
    let (old, new) = (scratch.path().join("old"), scratch.path().join("new"));
    let first = npm_lock(&old, "1.0.0");
    let second = npm_lock(&new, "2.0.0");
    let pinned = |lock: &Lock| {
        pinned_as(root.path(), "weeder", &lock.judges["weeder"], PLATFORM).expect("an answer")
    };

    installed(root.path(), &old);
    assert_eq!(pinned(&first), None);
    let fetcher = FromMap::serving(URL, Vec::new());
    let reports = verify(root.path(), &first, PLATFORM, &fetcher).expect("a settled judge");
    assert_eq!(only(&reports).state, JudgeState::Verified);
    assert!(
        pinned(&second).is_some(),
        "a binary on disk is not the version the lock moved to"
    );

    // The link is already there from the version before, and is replaced.
    installed(root.path(), &new);
    assert_eq!(pinned(&second), None);

    std::fs::remove_file(layout::judge_binary(root.path(), "weeder")).expect("the link");
    assert!(
        pinned(&second).is_some(),
        "an installed package whose bin nothing links to is not a judge placed"
    );
}

// ------------------------------------------------------- what a lock says is placed

#[test]
fn a_judges_file_name_comes_from_its_manifest_and_falls_back_to_the_lock_key() {
    let root = tempfile::tempdir().expect("a temp root");
    let named = |name: &str| cached_binary_name(root.path(), name).expect("a name");
    assert_eq!(named("weeder"), "weeder", "no manifest is cached yet");

    let mut manifest: Value = serde_json::from_str(&weeder_manifest()).expect("the manifest");
    manifest["install"]["binary_name"] = "weeder-cli".into();
    files::write(
        &layout::bed_manifest(root.path(), "weeder"),
        manifest.to_string(),
    )
    .expect("a cached manifest");
    assert_eq!(named("weeder"), "weeder-cli");
    assert_eq!(named("tilth"), "tilth");
}

#[test]
fn an_artifact_judge_is_pinned_as_placed_only_by_its_own_digest_record() {
    let root = tempfile::tempdir().expect("a temp root");
    let bytes = artifact();
    let digest = files::sha256(&bytes);
    let lock = lock_pinning("weeder", PLATFORM, URL, &digest);
    verify(root.path(), &lock, PLATFORM, &FromMap::serving(URL, bytes)).expect("a fetch");
    let judge = &lock.judges["weeder"];

    assert_eq!(
        pinned_as(root.path(), "weeder", judge, PLATFORM).expect("an answer"),
        None
    );

    let other = lock_pinning("weeder", PLATFORM, URL, &"0".repeat(64));
    let differs = pinned_as(root.path(), "weeder", &other.judges["weeder"], PLATFORM)
        .expect("an answer")
        .expect("another digest is not the judge placed");
    assert!(differs.contains(&digest), "{differs}");
    assert!(differs.contains(&"0".repeat(64)), "{differs}");

    std::fs::remove_file(layout::judge_digest(root.path(), "weeder")).expect("the record");
    assert!(
        pinned_as(root.path(), "weeder", judge, PLATFORM)
            .expect("an answer")
            .is_some(),
        "a judge with no record is not the pinned one"
    );
}

#[test]
fn a_clone_judge_is_pinned_as_placed_only_on_its_commit() {
    let scratch = tempfile::tempdir().expect("a temp scratch");
    let source = scratch.path().join("origin");
    let rev = origin(&source);
    let root = tempfile::tempdir().expect("a temp root");
    let url = source.display().to_string();
    let lock = git_lock(&url, &rev);
    verify(
        root.path(),
        &lock,
        PLATFORM,
        &FromMap::serving(URL, Vec::new()),
    )
    .expect("a clone");

    assert_eq!(
        pinned_as(root.path(), "weeder", &lock.judges["weeder"], PLATFORM).expect("an answer"),
        None
    );
    let other = git_lock(&url, &"0".repeat(40));
    let differs = pinned_as(root.path(), "weeder", &other.judges["weeder"], PLATFORM)
        .expect("an answer")
        .expect("another commit is not the clone placed");
    assert!(differs.contains(&rev), "{differs}");
}

#[test]
fn an_npm_judge_is_pinned_as_placed_only_at_its_version() {
    let root = tempfile::tempdir().expect("a temp root");
    let package_json =
        layout::npm_prefix(root.path(), "tend").join("node_modules/@plotplot/tend/package.json");
    std::fs::create_dir_all(package_json.parent().expect("a parent")).expect("the package");
    std::fs::write(&package_json, "{\"version\": \"1.0.0\"}\n").expect("package.json");
    let binary = layout::judge_binary(root.path(), "tend");
    std::fs::create_dir_all(binary.parent().expect("a parent")).expect("the bin directory");
    std::fs::write(&binary, "").expect("the judge");
    let judge = |version: &str| Judge {
        version: version.to_owned(),
        npm: Some("@plotplot/tend".to_owned()),
        platforms: BTreeMap::new(),
        git: None,
        extra: BTreeMap::new(),
    };

    assert_eq!(
        pinned_as(root.path(), "tend", &judge("1.0.0"), PLATFORM).expect("an answer"),
        None
    );
    let differs = pinned_as(root.path(), "tend", &judge("1.1.0"), PLATFORM)
        .expect("an answer")
        .expect("another version is not the package installed");
    assert!(
        differs.contains("1.0.0") && differs.contains("1.1.0"),
        "{differs}"
    );
}
