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

//! What CI may skip, and what it must not: the advisory audit is the only gate a change can do without,
//! by the rules of .github/ci-changes.rules, and the wiring of ci.yaml to gh-composite-actions'
//! `ci-changes` and `ci-result` lets it skip on an explicit `false` only. The weekly scan reads the
//! advisories a push leaves out (the release gate, gh-reusable-workflows' `flatpak-release-gate`, does
//! too, which its own tests check), and only main saves a build cache. Every rule has its negative
//! control.

use meta::{document, edited, parse, repo};
use repo_meta::ci::{
    AuditSplit, ChangeRules, CiWiring, JobSkip, Output, cache_problems, command_problems,
    fetch_problems, python_problems,
};
use repo_meta::yaml::{Value, scalar_text};
use repo_meta::{Problem, report};

const CI: &str = ".github/workflows/ci.yaml";
const WARM_UP: &str = ".github/workflows/pre-commit-warmup.yaml";
const SCAN: &str = ".github/workflows/scheduled-scan.yaml";
const RULES: &str = ".github/ci-changes.rules";

const ON_PULL_REQUESTS: &str = "github.event_name == 'pull_request'";
const ON_MAIN: &str = "${{ github.ref == 'refs/heads/main' }}";

const ANNOTATE_ONLY: &[&str] = &[
    "actionlint",
    "pre-commit-hooks",
    "markdownlint",
    "shellcheck",
    "yamllint",
];

const WIRING: CiWiring<'static> = CiWiring {
    file: CI,
    result_job: "ci-result",
    changes_job: "changes",
    annotate_only: ANNOTATE_ONLY,
    skips: &[
        JobSkip::unneeded("audit", Output::Deps),
        JobSkip::non_pr("conventional-commits"),
    ],
};

const AUDIT: AuditSplit<'static> = AuditSplit {
    file: CI,
    offline_job: "deny",
    audit_job: "audit",
    audit_command: "make rust-deny",
};

/// The root manifest of each workspace, both of which cargo-deny checks.
const MANIFESTS: &[&str] = &["Cargo.toml", "meta/Cargo.toml"];

/// What `make rust-deny` reads besides the manifests, the lock files, the make files and the
/// toolchain, which the shared rule knows: the meta-tests' own policy, the files every make call reads,
/// and the workflow that runs the audit.
const AUDIT_INPUTS: &[&str] = &[
    "meta/deny.toml",
    "build-aux/release.conf",
    "scripts/release-conf.sh",
    CI,
];

fn text(value: Option<&Value>) -> String {
    value.map_or_default(scalar_text)
}

/// The steps of every job, each with the job's name.
fn steps(workflow: &Value) -> impl Iterator<Item = (&str, &Value)> {
    workflow
        .get("jobs")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .flat_map(|(name, job)| {
            job.get("steps")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(move |step| (name.as_str(), step))
        })
}

/// A cache saved off main, which no other branch can restore: of the Rust builds, of the Flatpak builds
/// and of the SDK checks. One Flatpak entry is about 2.5 GB of the 10 GB GitHub keeps.
fn saved_off_main(workflow: &Value) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut kinds = 0;
    for (name, step) in steps(workflow) {
        let uses = text(step.get("uses"));
        let action = uses.split('@').next().unwrap_or_default();
        let input = |key: &str| text(step.get("with").and_then(|with| with.get(key)));
        let saves_on_main = match action {
            "Swatinem/rust-cache" => input("save-if") == ON_MAIN,
            "flatpak/flatpak-github-actions/flatpak-builder" => input("save-cache") == ON_MAIN,
            "actions/cache/save" => {
                text(step.get("if")).starts_with("github.ref == 'refs/heads/main' && ")
            }
            "actions/cache" => false,
            _ => continue,
        };
        kinds += 1;
        if !saves_on_main {
            problems.push(Problem::at(CI, format!("{name} saves a cache off main")));
        }
    }
    if kinds == 0 {
        problems.push(Problem::at(
            CI,
            "saves no cache; the check would see nothing",
        ));
    }
    problems
}

/// An annotation job that runs, or fails, off a pull request; and a run off a pull request that another
/// could cancel or replace, although a release waits for CI on its exact commit.
fn run_problems(workflow: &Value) -> Vec<Problem> {
    let mut problems = Vec::new();
    for name in ANNOTATE_ONLY {
        let job = workflow.get("jobs").and_then(|jobs| jobs.get(name));
        if text(job.and_then(|job| job.get("if"))) != ON_PULL_REQUESTS {
            problems.push(Problem::at(
                CI,
                format!("{name} does not run on pull requests alone"),
            ));
        }
    }
    let concurrency =
        |key: &str| text(workflow.get("concurrency").and_then(|group| group.get(key)));
    if concurrency("cancel-in-progress") != format!("${{{{ {ON_PULL_REQUESTS} }}}}")
        || !concurrency("group").ends_with("|| github.run_id }}")
    {
        problems.push(Problem::at(
            CI,
            "a run off a pull request can be cancelled or replaced",
        ));
    }
    problems
}

fn all_problems(ci: &Value, warm_up: &Value, scan: &Value) -> Vec<Problem> {
    let workflows = [(CI, ci), (WARM_UP, warm_up)];
    [
        WIRING.problems(ci),
        AUDIT.problems(ci),
        fetch_problems(CI, ci, AUDIT.offline_job, MANIFESTS),
        command_problems(SCAN, scan, &[("dependencies", AUDIT.audit_command)]),
        cache_problems(&workflows),
        saved_off_main(ci),
        python_problems(&workflows),
        run_problems(ci),
    ]
    .concat()
}

#[test]
fn ci_skips_only_the_audit() {
    let problems = all_problems(&document(CI), &document(WARM_UP), &document(SCAN));
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// One alteration of the real ci.yaml per rule, and what its problem must say. What else each shared
/// check refuses, repo-meta's own tests show.
const BREAKS: &[(&str, &str, &str)] = &[
    ("    if: always()\n", "", "ci-result"),
    ("!cancelled() && needs.changes", "needs.changes", "audit"),
    (
        "  deny:\n",
        "  deny:\n    if: github.actor != 'x'\n",
        "deny has an if",
    ),
    ("fetch-depth: 2", "fetch-depth: 1", "fetch-depth: 2"),
    ("audit:deps", "audit,deny:deps", "ci-result"),
    (
        "run: cargo fetch --locked\n",
        "run: cargo fetch\n",
        "cargo fetch --locked",
    ),
    (
        "run: cargo fetch --locked --manifest-path meta/Cargo.toml\n",
        "run: cargo fetch --locked\n",
        "cargo fetch --locked --manifest-path meta/Cargo.toml",
    ),
    (
        "run: make rust-deny-offline",
        "run: make rust-deny",
        "deny reads the advisories",
    ),
    (
        "run: make rust-deny\n",
        "run: make rust-deny-offline\n",
        "audit does not run make rust-deny",
    ),
    (
        "          shared-key: ci\n",
        "          shared-key: ci\n          key: static\n",
        "beside shared-key",
    ),
    (
        "shared-key: ci-pre-commit",
        "shared-key: ci",
        "more than one writer",
    ),
    (
        "          save-if: ${{ github.ref == 'refs/heads/main' }}\n",
        "",
        "saves a cache off main",
    ),
    (
        "save-cache: ${{ github.ref == 'refs/heads/main' }}",
        "save-cache: true",
        "flatpak saves a cache off main",
    ),
    (
        "if: github.ref == 'refs/heads/main' && steps.cache",
        "if: steps.cache",
        "sdk-checks saves a cache off main",
    ),
    (
        "actions/cache/restore@",
        "actions/cache@",
        "pre-commit-all saves a cache off main",
    ),
    ("python-version: \"", "python-version: \"9", "Python"),
    (
        "head.sha }}\n          python-version: \"",
        "head.sha }}\n          reporter: \"",
        "names no Python release",
    ),
    (
        "|${{ steps.python.outputs.python-version }}",
        "",
        "never finds the warm-up's entry",
    ),
    (
        "    if: github.event_name == 'pull_request'\n    runs-on",
        "    runs-on",
        "does not run on pull requests alone",
    ),
    (
        "cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
        "cancel-in-progress: true",
        "can be cancelled",
    ),
    ("github.run_id", "github.ref", "can be cancelled"),
];

#[test]
fn the_wiring_is_checked() {
    let (ci, warm_up, scan) = (repo().read(CI), document(WARM_UP), document(SCAN));
    for (from, to, want) in BREAKS {
        let problems = all_problems(&parse(CI, &edited(&ci, from, to)), &warm_up, &scan);
        assert!(
            report(&problems).contains(want),
            "{from:?} -> {to:?}: {}",
            report(&problems)
        );
    }
    let offline = edited(
        &repo().read(SCAN),
        "run: make rust-deny\n",
        "run: make rust-deny-offline\n",
    );
    let problems = all_problems(&document(CI), &warm_up, &parse(SCAN, &offline));
    assert!(
        problems.len() == 1 && report(&problems).contains("dependencies"),
        "{}",
        report(&problems)
    );
}

fn rules(content: &str) -> ChangeRules {
    ChangeRules::parse(RULES, content).unwrap_or_else(|problem| panic!("{problem}"))
}

#[test]
fn every_file_has_a_rule() {
    let rules = rules(&repo().read(RULES));
    let problems = rules.problems(&repo().tracked_or_new(&[]), AUDIT_INPUTS);
    assert!(problems.is_empty(), "{}", report(&problems));
    // The rules save something: documentation and the application's sources skip the audit.
    for path in ["docs/protocol.md", "src/main.rs"] {
        assert_eq!(rules.outputs(path), Some(&[][..]), "{path}");
    }
    // Only the audit may be skipped, so a rule is deps or none.
    for path in repo().tracked_or_new(&[]) {
        let outputs = rules.outputs(&path).unwrap_or_default();
        assert!(outputs.is_empty() || outputs == [Output::Deps], "{path}");
    }
}

/// The negative control of the rules: a file nobody listed, and dependency inputs hidden behind an
/// earlier rule.
#[test]
fn rules_are_checked() {
    let content = repo().read(RULES);
    let mut tracked = repo().tracked_or_new(&[]);
    tracked.push("new-file".to_owned());
    let problems = rules(&content).problems(&tracked, AUDIT_INPUTS);
    assert!(
        problems.len() == 1 && report(&problems).contains("new-file"),
        "{}",
        report(&problems)
    );
    let hidden = rules(&format!(
        "none  x52/*\nnone  meta/*\nnone  build-aux/*\n{}",
        content.replace("deps  .mk/*", "none  .mk/*")
    ));
    let problems = report(&hidden.problems(&repo().tracked_or_new(&[]), AUDIT_INPUTS));
    for path in [
        "x52/Cargo.toml",
        "meta/Cargo.toml",
        "meta/Cargo.lock",
        "meta/deny.toml",
        "build-aux/release.conf",
        ".mk/rust.mk",
    ] {
        assert!(problems.contains(path), "{path}: {problems}");
    }
}
