// Copyright 2026 Roberto Leinardi.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Adapted from swarm-device-access/meta/tests/toolchain.rs at 4cd31c4, originally Apache-2.0-licensed,
// Copyright (c) 2026 Roberto Leinardi

//! The repository's tooling pins: one exact Rust release across rust-toolchain.toml, the
//! `rust-version` of both workspaces, every CI toolchain step and the release gate's input; the
//! whole-tree hooks running once; the license header hook as make-common means it; and no meta-test
//! that skips on a missing tool. `vacuous_flags.rs` checks the rest of the gates.
//!
//! The Rust release is the one of the `org.freedesktop.Sdk.Extension.rust-stable` extension the
//! Flatpak builds use (docs/architecture.md): Cargo refuses a `rust-version` newer than its `rustc`.
//! Every rule has its negative control.

use meta::{document, edited, parse, repo};
use repo_meta::toolchain::{PinSource, PinValue, always_run_problems, one_value, rust_release};
use repo_meta::yaml::{Value, action_steps, pre_commit_hooks};
use repo_meta::{Problem, pattern, report};

const RUST_TOOLCHAIN: &str = "rust-toolchain.toml";
const CI: &str = ".github/workflows/ci.yaml";
const PUBLISH: &str = ".github/workflows/release-publish.yaml";
const PRE_COMMIT: &str = ".pre-commit-config.yaml";

/// The steps and the calls that take a Rust release, and the input they take it by.
const TOOLCHAIN_INPUTS: [(&str, &str); 2] = [
    ("dtolnay/rust-toolchain", "toolchain"),
    (
        "leinardi/gh-reusable-workflows/.github/workflows/flatpak-release-gate.yaml",
        "rust_toolchain",
    ),
];

/// The files that name the Rust release, with their texts: the toolchain file, both root manifests and
/// every YAML file under .github.
fn rust_files() -> Vec<(String, String)> {
    let repo = repo();
    let mut files = [RUST_TOOLCHAIN, "Cargo.toml", "meta/Cargo.toml"]
        .map(str::to_owned)
        .to_vec();
    files.extend(repo.files_under(".github", &[".yaml", ".yml"]));
    repo.read_all(&files)
}

/// Everything wrong with the Rust release of `files`: the one of rust-toolchain.toml, exact, must be
/// the only one, and both kinds of [`TOOLCHAIN_INPUTS`] must be there.
fn rust_problems(files: &[(String, String)]) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut sources = Vec::new();
    let mut values = Vec::new();
    let mut seen = [false; TOOLCHAIN_INPUTS.len()];
    for (file, content) in files {
        if file == RUST_TOOLCHAIN {
            problems.extend(rust_release(file, content).err());
            sources.push(PinSource::rust_channel(file, content));
        } else if !file.starts_with(".github/") {
            sources.push(PinSource::rust_version(file, content));
        } else {
            for step in action_steps(file, &parse(file, content)) {
                for (index, (action, input)) in TOOLCHAIN_INPUTS.iter().enumerate() {
                    if step.action == *action {
                        seen[index] = true;
                        let value = step.with.get(*input).map_or("nothing", String::as_str);
                        values.push(PinValue::new(value, file));
                    }
                }
            }
        }
    }
    for ((action, _), seen) in TOOLCHAIN_INPUTS.iter().zip(seen) {
        if !seen {
            problems.push(Problem::new(format!(
                "nothing under .github uses {action}; the check would see nothing"
            )));
        }
    }
    problems.extend(one_value("the Rust release", &sources, &values));
    problems
}

/// One exact Rust release, patch included, so the toolchain a developer, a hook and CI build with is
/// one compiler. The Flatpak jobs use the SDK extension's Rust, which the pin follows.
#[test]
fn rust_line_is_one_release() {
    let problems = rust_problems(&rust_files());
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control, on the real files: another release in each of them, a channel, a release
/// without its patch, and a step with no toolchain.
#[test]
fn another_rust_release_is_refused() {
    let files = rust_files();
    let release = rust_release(RUST_TOOLCHAIN, &repo().read(RUST_TOOLCHAIN))
        .unwrap_or_else(|problem| panic!("{problem}"));
    let line = release
        .rsplit_once('.')
        .map(|(line, _)| line.to_owned())
        .expect("a release has a patch");
    for (file, from, to) in [
        (
            RUST_TOOLCHAIN,
            format!("channel = \"{release}\""),
            "channel = \"stable\"".to_owned(),
        ),
        (
            "Cargo.toml",
            format!("rust-version = \"{release}\""),
            format!("rust-version = \"{line}\""),
        ),
        (
            "meta/Cargo.toml",
            format!("rust-version = \"{release}\""),
            "rust-version = \"1.98.0\"".to_owned(),
        ),
        (
            CI,
            format!("toolchain: {release}"),
            format!("toolchain: \"{line}\""),
        ),
        (CI, format!("toolchain: {release}"), "targets: x".to_owned()),
        (
            PUBLISH,
            format!("rust_toolchain: {release}"),
            "rust_toolchain: 1.98.0".to_owned(),
        ),
    ] {
        let mut altered = files.clone();
        let (_, content) = altered
            .iter_mut()
            .find(|(name, _)| name == file)
            .unwrap_or_else(|| panic!("{file} is not read"));
        *content = edited(content, &from, &to);
        assert!(!rust_problems(&altered).is_empty(), "{file}: {to:?}");
    }
}

/// Everything wrong with the whole-tree hooks and the license header hook of a pre-commit
/// configuration. The link check is configured here; the license header hook is always run as well, but
/// make-common, where it lives, sets its stage and the rest, so nothing here may override them.
fn hook_problems(config: &Value) -> Vec<Problem> {
    const LICENSES: &str = "check-license-headers";
    let hooks = pre_commit_hooks(PRE_COMMIT, config).unwrap_or_else(|problem| panic!("{problem}"));
    let mut problems =
        always_run_problems(PRE_COMMIT, &hooks, "pre-commit", &["markdownlint-cli2"]);
    let found: Vec<&Value> = hooks
        .iter()
        .filter(|(id, _)| id == LICENSES)
        .map(|(_, hook)| hook)
        .collect();
    match found.as_slice() {
        [hook] if hook.as_object().is_some_and(|hook| hook.len() == 1) => {}
        [_] => problems.push(Problem::at(
            PRE_COMMIT,
            format!("{LICENSES} overrides a setting of make-common's"),
        )),
        _ => problems.push(Problem::at(
            PRE_COMMIT,
            format!("{LICENSES} appears {} times, want once", found.len()),
        )),
    }
    problems
}

#[test]
fn whole_tree_hooks_run_once() {
    let problems = hook_problems(&document(PRE_COMMIT));
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control, on the real configuration: each hook missing, doubled or moved.
#[test]
fn weakened_whole_tree_hooks_are_refused() {
    const LICENSES: &str = "      - id: check-license-headers\n";
    let config = repo().read(PRE_COMMIT);
    for (from, to) in [
        (
            "      - id: markdownlint-cli2\n",
            "      - id: other\n".to_owned(),
        ),
        (
            "        always_run: true\n        stages: [pre-commit]\n",
            "        stages: [pre-commit]\n".to_owned(),
        ),
        (
            "        always_run: true\n        stages: [pre-commit]\n",
            "        always_run: true\n".to_owned(),
        ),
        (LICENSES, "      - id: other\n".to_owned()),
        (LICENSES, LICENSES.repeat(2)),
        (LICENSES, format!("{LICENSES}        stages: [manual]\n")),
    ] {
        let problems = hook_problems(&parse(PRE_COMMIT, &edited(&config, from, &to)));
        assert_eq!(
            problems.len(),
            1,
            "{from:?} -> {to:?}: {}",
            report(&problems)
        );
    }
}

/// No meta-test may skip on a missing tool: none looks a tool up on `PATH`, since a skip on a missing
/// tool is a pass CI cannot turn into a failure. A test that needs an external tool fails without it.
#[test]
fn no_meta_test_skips_on_a_missing_tool() {
    let lookup =
        pattern(r"\bsplit_paths\(|\bvar_os\(\s*\x22PATH\x22|Command::new\(\s*\x22which\x22");
    // Not all of meta/: its target directory holds the sources build scripts generate.
    let repo = repo();
    let sources = [
        repo.files_under("meta/src", &[".rs"]),
        repo.files_under("meta/tests", &[".rs"]),
    ]
    .concat();
    assert!(
        sources.iter().any(|path| path == "meta/tests/toolchain.rs"),
        "the walk did not reach meta/tests: {sources:?}"
    );
    for (path, content) in repo.read_all(&sources) {
        assert!(
            !lookup.is_match(&content),
            "{path} looks a tool up on PATH; a meta-test needing a tool must fail without it"
        );
    }

    // The negative control. The samples are split so this file does not match its own check.
    for sample in [
        concat!("let found = env::split", "_paths(&paths);"),
        concat!("std::env::var", "_os(\x22PATH\x22)"),
        concat!("Command::new(\x22wh", "ich\x22)"),
    ] {
        assert!(lookup.is_match(sample), "{sample:?} was not recognised");
    }
}
