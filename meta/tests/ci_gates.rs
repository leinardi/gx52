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
// Adapted from swarm-device-access/meta/tests/ci_gates.rs at 4cd31c4, originally Apache-2.0-licensed,
// Copyright (c) 2026 Roberto Leinardi

//! Every CI gate is required: each job of ci.yaml that is a gate rather than an annotation is needed
//! by `ci-result`, the one required check, and `pre-commit-all` skips only the hooks that needed jobs
//! run instead, with the command of the hook. Together, the flatpak and the meta job test every member
//! of the two Cargo workspaces, and rustdoc warnings fail the local verify target and CI.

use meta::{document, edited, parse, repo};
use repo_meta::ci::{CiGates, command_problems};
use repo_meta::meson::CargoTestSplit;
use repo_meta::yaml::{Value, jobs, pre_commit_hooks};
use repo_meta::{Problem, report, workspace};

const CI_WORKFLOW: &str = ".github/workflows/ci.yaml";
const PRE_COMMIT: &str = ".pre-commit-config.yaml";
const MESON_TESTS: &str = "src/meson.build";
const RUST_FRAGMENT: &str = ".mk/rust.mk";

/// The application's tests need GTK 4 and libadwaita, which only the GNOME SDK has, so they run in the
/// meson test of the flatpak job (src/meson.build's cargo-test). The meta-tests read the git checkout,
/// which a Flatpak build lacks, so they run in the meta job on the bare runner. The advisories of the
/// cargo-deny hooks run in the audit job (`ci_wiring.rs`).
const GATES: CiGates<'static> = CiGates {
    result_job: "ci-result",
    pre_commit_job: "pre-commit-all",
    annotate_only: &[
        "actionlint",
        "pre-commit-hooks",
        "markdownlint",
        "shellcheck",
        "yamllint",
    ],
    skipped_hook_runners: &[
        ("cargo-clippy", "sdk-checks"),
        ("cargo-clippy-meta", "meta"),
        ("cargo-test", "flatpak"),
        ("cargo-test-meta", "meta"),
        ("cargo-deny", "deny"),
        ("cargo-deny-meta", "deny"),
        ("blueprint-format", "sdk-checks"),
        ("meson-format", "sdk-checks"),
        ("flatpak-builder-lint", "flatpak"),
    ],
};

/// What the jobs run, as whole commands, so one that narrows its command to some tests, or allows
/// warnings, is not taken for it: the hooks they stand in for, but for the two below, and the rustdoc
/// gates.
const COMMANDS: &[(&str, &str)] = &[
    (
        "meta",
        "cargo test --manifest-path meta/Cargo.toml --workspace --locked",
    ),
    (
        "meta",
        "cargo clippy --manifest-path meta/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings",
    ),
    ("meta", "make rust-doc-meta"),
    (
        "sdk-checks",
        "cargo clippy --workspace --all-targets --all-features --locked -- -D warnings",
    ),
    ("sdk-checks", "make rust-doc-app"),
    ("sdk-checks", "blueprint-compiler format data"),
    ("deny", "make rust-deny-offline"),
    (
        "flatpak",
        "make flatpak-lint-manifest FLATPAK_BUILDER_LINT=flatpak-builder-lint",
    ),
];

/// The flatpak job's meson test runs the application's workspace.
const TESTS: CargoTestSplit<'static> = CargoTestSplit {
    file: CI_WORKFLOW,
    meson: Some(("flatpak", MESON_TESTS)),
    jobs: &[],
};

/// Everything wrong with the gates of `workflow`, with the tests of `meson_tests`.
fn gate_problems(workflow: &Value, meson_tests: &str) -> Vec<Problem> {
    let hooks = pre_commit_hooks(PRE_COMMIT, &document(PRE_COMMIT))
        .unwrap_or_else(|problem| panic!("{problem}"));
    let members = workspace::packages(&repo()).unwrap_or_else(|problem| panic!("{problem}"));
    let jobs = jobs(workflow);
    [
        GATES.result_problems(&jobs),
        GATES.skip_problems(&jobs, &hooks),
        command_problems(CI_WORKFLOW, workflow, COMMANDS),
        TESTS.problems(workflow, meson_tests, &members),
    ]
    .concat()
}

#[test]
fn ci_gates_are_required_and_complete() {
    let problems = gate_problems(&document(CI_WORKFLOW), &repo().read(MESON_TESTS));
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control, on the real files: a gate `ci-result` does not need, a hook skipped that no
/// job runs, each command replaced or narrowed, tests switched off, and x52 dropped from the meson test
/// or a package in it that is no member.
#[test]
fn weakened_gates_are_refused() {
    let workflow = repo().read(CI_WORKFLOW);
    let meson_tests = repo().read(MESON_TESTS);
    let mut edits = vec![
        ("      - sdk-checks\n", "", "sdk-checks"),
        (
            "SKIP: cargo-clippy,",
            "SKIP: markdownlint-cli2,cargo-clippy,",
            "markdownlint-cli2",
        ),
        ("SKIP: cargo-clippy,", "SKIP: ghost,cargo-clippy,", "ghost"),
        ("run-tests: true", "run-tests: false", "flatpak"),
        ("\n  meta:\n", "\n  other:\n", "meta"),
        (
            "meta/Cargo.toml --workspace --locked\n",
            "meta/Cargo.toml --workspace --locked --test ci_gates\n",
            COMMANDS[0].1,
        ),
    ];
    edits.extend(
        COMMANDS
            .iter()
            .map(|(_, command)| (*command, "echo none", *command)),
    );
    for (from, to, want) in edits {
        let problems = gate_problems(
            &parse(CI_WORKFLOW, &edited(&workflow, from, to)),
            &meson_tests,
        );
        assert!(
            report(&problems).contains(want),
            "{from:?} -> {to:?}: {}",
            report(&problems)
        );
    }
    for (from, to, want) in [
        (", '-p', 'x52'", "", "x52"),
        ("'-p', 'x52'", "'-p', 'x52', '-p', 'ghost'", "ghost"),
    ] {
        let problems = gate_problems(
            &parse(CI_WORKFLOW, &workflow),
            &edited(&meson_tests, from, to),
        );
        assert!(
            problems.len() == 1 && report(&problems).contains(want),
            "{from:?} -> {to:?}: {}",
            report(&problems)
        );
    }
}

/// Whether rustdoc warnings fail `make verify-rust` in each workspace. [`COMMANDS`] holds CI to the
/// same two targets.
fn rustdoc_gate_present(fragment: &str) -> bool {
    const DOC: &str = "RUSTDOCFLAGS=\"$(RUSTDOCFLAGS) -D warnings\" $(CARGO) doc";
    const SCOPE: &str = "--workspace --all-features --no-deps --locked";
    let has = |rule: &str| fragment.contains(&format!("\n{rule}\n"));
    let verify = fragment.lines().any(|line| {
        line.starts_with("verify-rust:")
            && line.split_whitespace().any(|target| target == "rust-doc")
    });
    verify
        && has(
            "rust-doc: rust-doc-app rust-doc-meta ## Check Rust documentation, warnings as errors",
        )
        && has(&format!("rust-doc-app:\n\t{DOC} {SCOPE}"))
        && has(&format!(
            "rust-doc-meta:\n\t{DOC} --manifest-path $(META_MANIFEST) {SCOPE}"
        ))
}

#[test]
fn rust_documentation_is_a_required_gate() {
    assert!(rustdoc_gate_present(&repo().read(RUST_FRAGMENT)));
}

/// The negative control: a gate absent from verify, or one allowing warnings.
#[test]
fn weakened_rustdoc_gates_are_refused() {
    let fragment = repo().read(RUST_FRAGMENT);
    for (from, to) in [
        ("rust-test rust-doc", "rust-test"),
        (
            " -D warnings\" $(CARGO) doc --workspace",
            "\" $(CARGO) doc --workspace",
        ),
        (
            " -D warnings\" $(CARGO) doc --manifest",
            "\" $(CARGO) doc --manifest",
        ),
        (
            "rust-doc: rust-doc-app rust-doc-meta",
            "rust-doc: rust-doc-app",
        ),
    ] {
        assert!(
            !rustdoc_gate_present(&edited(&fragment, from, to)),
            "{from:?}"
        );
    }
}
