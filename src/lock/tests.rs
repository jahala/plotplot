//! The tests of `lock` and its modules.

use std::path::PathBuf;

use super::*;
use std::path::Path;

use crate::error::Error;
use crate::layout;

/// The stem's own snapshot of a real lock (tests/fixtures/garden.lock), so these tests
/// pin what the stem reads and not the contracts' test data, which moves with every
/// release; one test below still parses the contracts' fixture as it stands.
fn fixture() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/garden.lock");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_contracts_own_lock_fixture_parses_as_it_stands() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/fixtures/garden.lock");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lock =
        parse_lock_at(&path, &text).expect("the contracts' fixture is a lock the stem reads");
    assert!(!lock.judges.is_empty());
    assert!(lock.judges.values().all(|judge| !judge.version.is_empty()));
}

fn toml_error(text: &str) -> String {
    match parse_lock(text) {
        Err(Error::Toml { path, message }) => {
            assert_eq!(path, PathBuf::from(layout::GARDEN_LOCK));
            message
        }
        other => panic!("expected Error::Toml, got {other:?}"),
    }
}

/// The triple this test binary was compiled for, derived from `cfg!` rather than from
/// the build script, so it is an independent witness of what `platform()` reports.
fn triple_from_cfg() -> String {
    let arch = std::env::consts::ARCH;
    let vendor = if cfg!(target_vendor = "apple") {
        "apple"
    } else if cfg!(target_vendor = "pc") {
        "pc"
    } else if cfg!(target_vendor = "unknown") {
        "unknown"
    } else {
        panic!("this test knows the apple, pc and unknown vendors; add this one")
    };
    let system = match std::env::consts::OS {
        "macos" | "ios" => "darwin",
        other => other,
    };
    let abi = if cfg!(target_env = "musl") {
        "musl"
    } else if cfg!(target_env = "gnu") {
        "gnu"
    } else if cfg!(target_env = "msvc") {
        "msvc"
    } else {
        ""
    };
    if abi.is_empty() {
        format!("{arch}-{vendor}-{system}")
    } else {
        format!("{arch}-{vendor}-{system}-{abi}")
    }
}

#[test]
fn the_fixture_lock_parses_into_its_season_and_its_judges() {
    let lock = parse_lock(&fixture()).expect("the fixture lock");
    assert_eq!(lock.season, "2026.09");
    assert_eq!(
        lock.judges.keys().map(String::as_str).collect::<Vec<_>>(),
        ["tend", "tilth", "weeder"]
    );

    let tilth = lock.judges.get("tilth").expect("the tilth judge");
    assert_eq!(tilth.version, "0.10.1");
    assert_eq!(tilth.npm, None);
    assert_eq!(tilth.git, None);
    assert_eq!(
        tilth
            .platforms
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            "aarch64-apple-darwin",
            "aarch64-unknown-linux-musl",
            "x86_64-apple-darwin",
            "x86_64-unknown-linux-musl",
        ]
    );
    let darwin = tilth
        .platforms
        .get("aarch64-apple-darwin")
        .expect("the darwin artifact");
    assert_eq!(
        darwin.url,
        "https://github.com/jahala/tilth/releases/download/v0.10.1/tilth-aarch64-apple-darwin.tar.gz"
    );
    assert_eq!(
        darwin.sha256,
        "38c36e471f61d5a7101d9e0f9dfd401939c5a363e0f4a96384b86f43a662fa55"
    );
    let linux = tilth
        .platforms
        .get("x86_64-unknown-linux-musl")
        .expect("the linux artifact");
    assert_eq!(
        linux.url,
        "https://github.com/jahala/tilth/releases/download/v0.10.1/tilth-x86_64-unknown-linux-musl.tar.gz"
    );
    assert_eq!(
        linux.sha256,
        "3df16574ed9fc33e4d9c63107994c78d48f93ab0099a37232b4410223e2ad2ea"
    );

    let tend = lock.judges.get("tend").expect("the tend judge");
    assert_eq!(tend.version, "1.0.0");
    assert_eq!(tend.npm.as_deref(), Some("@plotplot/tend"));
    assert!(tend.platforms.is_empty());
}

#[test]
fn a_digest_that_is_not_sixty_four_lowercase_hex_is_refused() {
    for bad in [
        "38C36E471F61D5A7101D9E0F9DFD401939C5A363E0F4A96384B86F43A662FA55",
        "38c36e471f61d5a7101d9e0f9dfd401939c5a363e0f4a96384b86f43a662fa5",
        "sha256-38c36e471f61d5a7101d9e0f9dfd401939c5a363e0f4a96384b86f43a662fa55",
        "",
    ] {
        let text = fixture().replace(
            "38c36e471f61d5a7101d9e0f9dfd401939c5a363e0f4a96384b86f43a662fa55",
            bad,
        );
        let message = toml_error(&text);
        assert!(message.starts_with(SCHEMA_REFUSED), "{bad}: {message}");
        assert!(message.contains("sha256"), "{bad}: {message}");
    }
}

#[test]
fn a_lock_without_judges_is_refused() {
    let message = toml_error("season = \"2026.09\"\n");
    assert!(message.starts_with(SCHEMA_REFUSED), "{message}");
    assert!(message.contains("judges"), "{message}");
}

#[test]
fn a_lock_with_no_judge_in_judges_is_refused() {
    let message = toml_error("season = \"2026.09\"\n\n[judges]\n");
    assert!(message.starts_with(SCHEMA_REFUSED), "{message}");
}

#[test]
fn a_season_that_is_not_a_season_is_refused() {
    for bad in ["2026-09", "2026.9", "2026.13", "september"] {
        let text = fixture().replace("season = \"2026.09\"", &format!("season = \"{bad}\""));
        let message = toml_error(&text);
        assert!(message.starts_with(SCHEMA_REFUSED), "{bad}: {message}");
    }
}

#[test]
fn a_judge_with_neither_npm_nor_an_artifact_is_refused() {
    let message = toml_error("season = \"2026.09\"\n\n[judges.weeder]\nversion = \"0.1.0\"\n");
    assert!(message.starts_with(SCHEMA_REFUSED), "{message}");
}

#[test]
fn text_that_is_not_toml_is_refused_without_naming_the_schema() {
    let message = toml_error("season = \n");
    assert!(!message.starts_with(SCHEMA_REFUSED), "{message}");
    assert!(!message.is_empty());
}

#[test]
fn read_lock_on_a_root_without_a_lock_is_none() {
    let root = tempfile::tempdir().expect("a temp root");
    assert!(read_lock(root.path()).expect("no lock").is_none());
}

#[test]
fn read_lock_reads_the_lock_at_the_root() {
    let root = tempfile::tempdir().expect("a temp root");
    std::fs::write(layout::garden_lock(root.path()), fixture()).expect("the lock");
    let lock = read_lock(root.path())
        .expect("a readable lock")
        .expect("a lock at the root");
    assert_eq!(lock.season, "2026.09");
    assert_eq!(lock.judges.len(), 3);
}

#[test]
fn read_lock_names_the_lock_it_could_not_read() {
    let root = tempfile::tempdir().expect("a temp root");
    let path = layout::garden_lock(root.path());
    std::fs::write(&path, "season = \n").expect("a broken lock");
    match read_lock(root.path()) {
        Err(Error::Toml { path: named, .. }) => assert_eq!(named, path),
        other => panic!("got {other:?}"),
    }
}

#[test]
fn platform_is_the_triple_cargo_built_for() {
    let platform = platform();
    assert!(!platform.is_empty());
    assert_eq!(platform, triple_from_cfg());
    let parts = platform.split('-').count();
    assert!((3..=5).contains(&parts), "{platform}");
}

#[test]
fn an_artifact_is_found_under_its_exact_triple_first() {
    let lock = parse_lock(&fixture()).expect("the fixture lock");
    let tilth = lock.judges.get("tilth").expect("the tilth judge");
    let (key, artifact) = artifact_for(tilth, "aarch64-apple-darwin").expect("the darwin artifact");
    assert_eq!(key, "aarch64-apple-darwin");
    assert!(artifact.url.ends_with("tilth-aarch64-apple-darwin.tar.gz"));
}

#[test]
fn a_glibc_linux_build_takes_the_musl_sibling_and_nothing_else_is_substituted() {
    let lock = parse_lock(&fixture()).expect("the fixture lock");
    let tilth = lock.judges.get("tilth").expect("the tilth judge");
    let (key, artifact) =
        artifact_for(tilth, "x86_64-unknown-linux-gnu").expect("the musl sibling");
    assert_eq!(key, "x86_64-unknown-linux-musl");
    assert!(
        artifact
            .url
            .ends_with("tilth-x86_64-unknown-linux-musl.tar.gz")
    );
    assert!(artifact_for(tilth, "x86_64-pc-windows-msvc").is_none());
    assert!(artifact_for(tilth, "riscv64gc-unknown-linux-gnu").is_none());
    let tend = lock.judges.get("tend").expect("the tend judge");
    assert!(artifact_for(tend, "aarch64-apple-darwin").is_none());
}

#[test]
fn a_judge_pinned_by_a_commit_keeps_its_pin() {
    let text = concat!(
        "season = \"2026.09\"\n\n",
        "[judges.petals]\n",
        "version = \"0.1.0\"\n\n",
        "[judges.petals.git]\n",
        "url = \"https://github.com/jahala/petals.git\"\n",
        "rev = \"af3129f2858ce211468d99ff96e74631ac92be71\"\n"
    );
    let lock = parse_lock(text).expect("a lock pinned by commit");
    let petals = lock.judges.get("petals").expect("the petals judge");
    assert_eq!(
        petals.git.as_ref().map(|git| git.rev.as_str()),
        Some("af3129f2858ce211468d99ff96e74631ac92be71")
    );
}

#[test]
fn unknown_lock_fields_are_kept_rather_than_dropped() {
    // A key after the first table would belong to that table, so it goes at the top.
    let text = format!("next_season = \"2026.10\"\n{}", fixture());
    let lock = parse_lock(&text).expect("a lock with a field the stem does not read");
    assert_eq!(
        lock.extra.get("next_season"),
        Some(&serde_json::json!("2026.10"))
    );
}
