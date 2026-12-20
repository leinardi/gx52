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
// Adapted from swarm-device-access/meta/tests/ci_gates.rs at 4cd31c4, originally
// Apache-2.0-licensed, Copyright (c) 2026 Roberto Leinardi

//! Every CI gate is required: each job of ci.yaml that is a gate rather than an annotation is
//! needed by `ci-result`, the one required check, and `pre-commit-all` skips only the hooks that
//! needed jobs run instead. Together, the flatpak and the meta job test every member of the two
//! Cargo workspaces, and the meta job runs every gate of the meta-tests' own.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use meta::repo;
use regex::Regex;
use serde_yaml_ng::Value;

const CI_WORKFLOW: &str = ".github/workflows/ci.yaml";
const RESULT_JOB: &str = "ci-result";
const PRE_COMMIT_JOB: &str = "pre-commit-all";
const SDK_JOB: &str = "sdk-checks";
const META_JOB: &str = "meta";
const FLATPAK_JOB: &str = "flatpak";
const FLATPAK_BUILDER_ACTION: &str = "flatpak/flatpak-github-actions/flatpak-builder";
const MESON_TESTS: &str = "src/meson.build";
/// The gates of the meta-tests' workspace, as the meta job runs them: whole commands, so one that
/// narrows them to some tests, or allows warnings, is not taken for them.
const META_GATES: [&str; 3] = [
    "cargo test --manifest-path meta/Cargo.toml --workspace --locked",
    "cargo clippy --manifest-path meta/Cargo.toml --workspace --all-targets --all-features --locked \
     -- -D warnings",
    "make rust-doc-meta",
];

/// The `test('cargo-test', ...)` call of src/meson.build, up to its closing parenthesis.
static MESON_CARGO_TEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\btest\(\s*'cargo-test',(.*?)\n\)")
        .unwrap_or_else(|error| panic!("invalid pattern: {error}"))
});
/// A `'-p', '<package>'` pair of a Meson argument list.
static MESON_PACKAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"'(?:-p|--package)',\s*'([^']+)'")
        .unwrap_or_else(|error| panic!("invalid pattern: {error}"))
});

/// For each hook `pre-commit-all` may skip, the ci.yaml jobs that run it instead. A skip is only
/// safe when every one of those jobs exists and `ci-result` needs it.
///
/// The application's tests need GTK 4 and libadwaita, which only the GNOME SDK has, so they run in
/// the meson test of the flatpak job (src/meson.build's cargo-test). The meta-tests read the git
/// checkout, which a Flatpak build lacks, so they run in the meta job on the bare runner.
/// `cargo_test_jobs_cover_the_workspaces` checks that both run whole.
const SKIPPED_HOOK_RUNNERS: &[(&str, &[&str])] = &[
    ("cargo-clippy", &[SDK_JOB]),
    ("cargo-clippy-meta", &[META_JOB]),
    ("cargo-test", &[FLATPAK_JOB]),
    ("cargo-test-meta", &[META_JOB]),
    ("cargo-deny", &["deny", "audit"]),
    ("cargo-deny-meta", &["deny", "audit"]),
    ("blueprint-format", &[SDK_JOB]),
    ("meson-format", &[SDK_JOB]),
    ("flatpak-builder-lint", &["flatpak"]),
];

/// The jobs that only post review comments on a pull request; `ci-result` does not need them,
/// because `pre-commit-all` runs the same hooks on every file.
const ANNOTATE_ONLY_JOBS: [&str; 5] = [
    "actionlint",
    "pre-commit-hooks",
    "markdownlint",
    "shellcheck",
    "yamllint",
];

/// One job of the workflow: the jobs it needs, the `SKIP` value of each of its steps, the shell
/// its steps run, and whether a flatpak-builder step runs the manifest's tests.
#[derive(Debug, Default)]
struct Job {
    needs: Vec<String>,
    skips: Vec<String>,
    runs: Vec<String>,
    runs_flatpak_tests: bool,
}

/// The part of ci.yaml these checks read, by job name.
fn parse_ci(content: &str) -> BTreeMap<String, Job> {
    let document: Value = serde_yaml_ng::from_str(content)
        .unwrap_or_else(|error| panic!("parse the CI workflow: {error}"));
    let Some(jobs) = document.get("jobs").and_then(Value::as_mapping) else {
        return BTreeMap::new();
    };
    jobs.iter()
        .filter_map(|(name, job)| {
            let needs = match job.get("needs") {
                Some(Value::String(need)) => vec![need.clone()],
                Some(Value::Sequence(needs)) => needs
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                Some(
                    Value::Null
                    | Value::Bool(_)
                    | Value::Number(_)
                    | Value::Mapping(_)
                    | Value::Tagged(_),
                )
                | None => Vec::new(),
            };
            let steps: &[Value] = job
                .get("steps")
                .and_then(Value::as_sequence)
                .map_or(&[], Vec::as_slice);
            let skips = steps
                .iter()
                .filter_map(|step| step.get("env")?.get("SKIP")?.as_str())
                .map(str::to_owned)
                .collect();
            let runs = steps
                .iter()
                .filter_map(|step| step.get("run")?.as_str())
                .map(str::to_owned)
                .collect();
            let runs_flatpak_tests = steps.iter().any(|step| {
                let action = step.get("uses").and_then(Value::as_str).unwrap_or_default();
                let run_tests = step.get("with").and_then(|with| with.get("run-tests"));
                action.split('@').next() == Some(FLATPAK_BUILDER_ACTION)
                    && matches!(run_tests, Some(Value::Bool(true)))
            });
            Some((
                name.as_str()?.to_owned(),
                Job {
                    needs,
                    skips,
                    runs,
                    runs_flatpak_tests,
                },
            ))
        })
        .collect()
}

/// Every gate job `ci-result` does not need.
fn ci_result_problems(jobs: &BTreeMap<String, Job>) -> Vec<String> {
    let Some(result) = jobs.get(RESULT_JOB) else {
        return vec![format!("the CI workflow has no {RESULT_JOB} job")];
    };
    jobs.keys()
        .filter(|name| *name != RESULT_JOB && !ANNOTATE_ONLY_JOBS.contains(&name.as_str()))
        .filter(|name| !result.needs.contains(name))
        .map(|name| format!("{RESULT_JOB} does not need the {name} job"))
        .collect()
}

/// Every hook `pre-commit-all` skips that is not a hook of `hooks` (the pre-commit
/// configuration), or is not run by jobs `ci-result` needs.
fn skip_problems(jobs: &BTreeMap<String, Job>, hooks: &str) -> Vec<String> {
    let Some(job) = jobs.get(PRE_COMMIT_JOB) else {
        return vec![format!("the CI workflow has no {PRE_COMMIT_JOB} job")];
    };
    let needed: &[String] = jobs
        .get(RESULT_JOB)
        .map_or(&[], |result| result.needs.as_slice());
    let mut problems = Vec::new();
    for hook in job.skips.iter().flat_map(|skip| skip.split(',')) {
        let hook = hook.trim();
        if hook.is_empty() {
            continue;
        }
        if !hooks.contains(&format!("- id: {hook}\n")) {
            problems.push(format!("{PRE_COMMIT_JOB} skips {hook}, which is no hook"));
            continue;
        }
        let Some((_, runners)) = SKIPPED_HOOK_RUNNERS
            .iter()
            .find(|(skipped, _)| *skipped == hook)
        else {
            problems.push(format!(
                "{PRE_COMMIT_JOB} skips {hook}, which no dedicated job is recorded to run"
            ));
            continue;
        };
        for runner in *runners {
            if !jobs.contains_key(*runner) {
                problems.push(format!(
                    "{PRE_COMMIT_JOB} skips {hook}, to be run by the {runner} job, which does \
                     not exist"
                ));
            } else if !needed.iter().any(|need| need == runner) {
                problems.push(format!(
                    "{PRE_COMMIT_JOB} skips {hook}, run by the {runner} job, which {RESULT_JOB} \
                     does not need"
                ));
            }
        }
    }
    problems
}

/// The packages the cargo-test of src/meson.build (`meson_tests`) names with `-p`.
fn meson_tested_packages(meson_tests: &str) -> BTreeSet<String> {
    MESON_CARGO_TEST
        .captures(meson_tests)
        .and_then(|captures| captures.get(1))
        .map_or_else(Default::default, |arguments| {
            MESON_PACKAGE
                .captures_iter(arguments.as_str())
                .map(|captures| captures[1].to_owned())
                .collect()
        })
}

/// What CI leaves untested: the flatpak job's meson test, whose cargo-test is in `meson_tests`,
/// must test exactly `members`, the packages of the application's workspace, and the meta job must
/// run every gate of the meta-tests' workspace.
fn cargo_test_problems(
    jobs: &BTreeMap<String, Job>,
    meson_tests: &str,
    members: &BTreeSet<String>,
) -> Vec<String> {
    let mut tested = BTreeSet::new();
    let mut problems = Vec::new();
    match jobs.get(FLATPAK_JOB) {
        Some(job) if job.runs_flatpak_tests => {
            tested = meson_tested_packages(meson_tests);
            if tested.is_empty() {
                problems.push(format!(
                    "{MESON_TESTS} has no cargo-test naming its packages with -p"
                ));
            }
        }
        Some(_) => problems.push(format!(
            "the {FLATPAK_JOB} job has no {FLATPAK_BUILDER_ACTION} step with run-tests: true"
        )),
        None => problems.push(format!("the CI workflow has no {FLATPAK_JOB} job")),
    }
    for missing in members.difference(&tested) {
        problems.push(format!(
            "no CI job runs the tests of the workspace member {missing}"
        ));
    }
    for unknown in tested.difference(members) {
        problems.push(format!("CI tests {unknown}, which is no workspace member"));
    }
    let Some(meta) = jobs.get(META_JOB) else {
        problems.push(format!("the CI workflow has no {META_JOB} job"));
        return problems;
    };
    for gate in META_GATES {
        if !meta.runs.iter().any(|run| run.trim() == gate) {
            problems.push(format!("the {META_JOB} job does not run {gate:?}"));
        }
    }
    problems
}

/// The package names of the members of the application's workspace.
fn workspace_packages() -> BTreeSet<String> {
    let parse = |relative: &str| -> toml::Table {
        repo::read(relative)
            .parse()
            .unwrap_or_else(|error| panic!("parse {relative}: {error}"))
    };
    let root = parse("Cargo.toml");
    let members = root
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("the root Cargo.toml lists no workspace members"));
    members
        .iter()
        .map(|member| {
            let member = member
                .as_str()
                .unwrap_or_else(|| panic!("member {member} is not a path"));
            let manifest = parse(&format!("{member}/Cargo.toml"));
            manifest
                .get("package")
                .and_then(|package| package.get("name"))
                .and_then(toml::Value::as_str)
                .unwrap_or_else(|| panic!("{member}/Cargo.toml names no package"))
                .to_owned()
        })
        .collect()
}

/// Every job of ci.yaml that is a gate rather than an annotation is needed by `ci-result`, so a
/// new gate cannot fail without failing the pull request.
#[test]
fn ci_gates_are_required() {
    let problems = ci_result_problems(&parse_ci(&repo::read(CI_WORKFLOW)));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// `pre-commit-all` runs every hook on every file except the ones in its `SKIP` list, and each of
/// those must be run by jobs `ci-result` needs.
#[test]
fn pre_commit_all_skips_only_hooks_run_elsewhere() {
    let jobs = parse_ci(&repo::read(CI_WORKFLOW));
    assert!(
        jobs.get(PRE_COMMIT_JOB)
            .is_some_and(|job| !job.skips.is_empty()),
        "{PRE_COMMIT_JOB} skips nothing; the check would pass on nothing"
    );
    let problems = skip_problems(&jobs, &repo::read(".pre-commit-config.yaml"));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The flatpak and the meta job test every member of the two workspaces, so a new member cannot fall
/// out of CI.
#[test]
fn cargo_test_jobs_cover_the_workspaces() {
    let members = workspace_packages();
    assert!(
        members.len() >= 2,
        "the workspace members were not read: {members:?}"
    );
    let problems = cargo_test_problems(
        &parse_ci(&repo::read(CI_WORKFLOW)),
        &repo::read(MESON_TESTS),
        &members,
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The negative control of the three checks above.
#[test]
fn ci_structure_rules() {
    let jobs = parse_ci(
        "jobs:
  pre-commit-all:
    steps:
      - env:
          SKIP: cargo-test,cargo-test-meta,cargo-clippy,unknown-hook,meson-format
  sdk-checks:
    steps:
      - run: cargo clippy --workspace -- -D warnings
  flatpak:
    steps:
      - uses: flatpak/flatpak-github-actions/flatpak-builder@0123456789abcdef0123456789abcdef01234567
        with:
          run-tests: true
  meta:
    steps: []
  test:
    steps: []
  markdownlint:
    steps: []
  ci-result:
    needs: [pre-commit-all, sdk-checks, flatpak, test]
",
    );
    let hooks = "      - id: cargo-test\n      - id: cargo-test-meta\n      - id: cargo-clippy\n      \
                 - id: meson-format\n";

    // meta is a gate ci-result does not need; markdownlint only annotates.
    let problems = ci_result_problems(&jobs);
    assert!(
        problems.len() == 1 && problems[0].contains("meta"),
        "want one problem naming meta, got {problems:?}"
    );

    // cargo-test-meta is run by meta, which ci-result does not need; cargo-test by flatpak,
    // cargo-clippy and meson-format by sdk-checks, which it does; unknown-hook is no hook at all.
    let problems = skip_problems(&jobs, hooks);
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(
        problems[0].contains("cargo-test-meta") && problems[0].contains("the meta job"),
        "{problems:#?}"
    );

    // A flatpak-builder-lint skip with no flatpak job at all.
    let problems = skip_problems(
        &parse_ci(
            "jobs:\n  pre-commit-all:\n    steps:\n      - env:\n          SKIP: \
             flatpak-builder-lint\n  ci-result:\n    needs: [pre-commit-all]\n",
        ),
        "      - id: flatpak-builder-lint\n",
    );
    assert!(
        problems.len() == 1 && problems[0].contains("does not exist"),
        "{problems:#?}"
    );

    let problems = skip_problems(&parse_ci("jobs:\n  ci-result:\n    needs: []\n"), hooks);
    assert_eq!(
        problems.len(),
        1,
        "a workflow without pre-commit-all: {problems:?}"
    );
    let problems = ci_result_problems(&parse_ci("jobs:\n  test:\n    steps: []\n"));
    assert_eq!(
        problems.len(),
        1,
        "a workflow without ci-result: {problems:?}"
    );
}

/// The negative control of the test coverage: x52 dropped from src/meson.build is tested by no job, a
/// package that is no member is refused, and so are a flatpak job that skips the tests and a meta job
/// that drops a gate, narrows it or allows warnings.
#[test]
fn cargo_test_rules() {
    let workflow = repo::read(CI_WORKFLOW);
    let jobs = parse_ci(&workflow);
    let members: BTreeSet<String> = ["gx52", "x52"].map(str::to_owned).into();
    let meson_tests = repo::read(MESON_TESTS);
    assert_eq!(
        meson_tested_packages(&meson_tests),
        members,
        "{MESON_TESTS}'s cargo-test was not read"
    );
    assert_eq!(
        cargo_test_problems(&jobs, &meson_tests, &members),
        Vec::<String>::new()
    );
    let without_x52 = meson_tests.replacen(", '-p', 'x52'", "", 1);
    let ghost = meson_tests.replacen("'-p', 'x52'", "'-p', 'x52', '-p', 'ghost'", 1);
    for (altered, want) in [(without_x52, "x52"), (ghost, "ghost")] {
        assert_ne!(altered, meson_tests, "the sample for {want} is the file");
        let problems = cargo_test_problems(&jobs, &altered, &members);
        assert!(
            problems.len() == 1 && problems[0].contains(want),
            "{problems:#?}"
        );
    }
    let mut breaks = vec![
        ("run-tests: true", "run-tests: false", "run-tests: true"),
        ("\n  meta:\n", "\n  other:\n", "has no meta job"),
        (
            "meta/Cargo.toml --workspace --locked\n",
            "meta/Cargo.toml --workspace --locked --test docs\n",
            META_GATES[0],
        ),
    ];
    breaks.extend(META_GATES.map(|gate| (gate, "echo none", gate)));
    for (from, to, want) in breaks {
        let altered = workflow.replacen(from, to, 1);
        assert_ne!(altered, workflow, "{from:?} is gone");
        let problems = cargo_test_problems(&parse_ci(&altered), &meson_tests, &members);
        assert!(
            problems.iter().any(|problem| problem.contains(want)),
            "{from:?} -> {to:?}: {problems:#?}"
        );
    }
}

/// Rustdoc warnings must fail the local verify target and CI, for each workspace: the sdk-checks job
/// runs `make rust-doc-app` in the GNOME SDK, and the meta job `make rust-doc-meta`.
fn rustdoc_gate_present(fragment: &str, workflow: &str) -> bool {
    const DOC: &str = "RUSTDOCFLAGS=\"$(RUSTDOCFLAGS) -D warnings\" $(CARGO) doc";
    const SCOPE: &str = "--workspace --all-features --no-deps --locked";
    let has = |rule: &str| fragment.contains(&format!("\n{rule}\n"));
    let verify = fragment.lines().any(|line| {
        line.starts_with("verify-rust:")
            && line.split_whitespace().any(|target| target == "rust-doc")
    });
    let recipes =
        has("rust-doc: rust-doc-app rust-doc-meta ## Check Rust documentation, warnings as errors")
            && has(&format!("rust-doc-app:\n\t{DOC} {SCOPE}"))
            && has(&format!(
                "rust-doc-meta:\n\t{DOC} --manifest-path $(META_MANIFEST) {SCOPE}"
            ));
    let jobs = parse_ci(workflow);
    let runs = |job: &str, command: &str| {
        jobs.get(job).is_some_and(|job| {
            job.runs
                .iter()
                .flat_map(|run| run.lines())
                .any(|line| line.trim() == command)
        })
    };
    verify && recipes && runs(SDK_JOB, "make rust-doc-app") && runs(META_JOB, "make rust-doc-meta")
}

#[test]
fn rust_documentation_is_a_required_gate() {
    assert!(rustdoc_gate_present(
        &repo::read(".mk/rust.mk"),
        &repo::read(CI_WORKFLOW),
    ));
}

/// Negative controls: a gate absent from verify or CI, or one allowing warnings, must fail.
#[test]
fn weakened_rustdoc_gates_are_refused() {
    let fragment = repo::read(".mk/rust.mk");
    let workflow = repo::read(CI_WORKFLOW);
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
        let broken = fragment.replace(from, to);
        assert_ne!(broken, fragment, "{from:?} is gone");
        assert!(!rustdoc_gate_present(&broken, &workflow), "{from:?}");
    }
    for command in ["make rust-doc-app\n", "make rust-doc-meta\n"] {
        let without = workflow.replace(command, "echo missing documentation gate\n");
        assert_ne!(without, workflow, "the workflow runs no {command:?} line");
        assert!(!rustdoc_gate_present(&fragment, &without), "{command:?}");
    }
}
