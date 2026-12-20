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

//! What CI may skip, and what it must not: the advisory audit is the only gate a change can do
//! without, by the rules of .github/ci-changes.rules, and the wiring of ci.yaml to
//! gh-composite-actions' `ci-changes` and `ci-result` lets it skip on an explicit `false` only.
//! The release gate and the weekly scan read the advisories a push leaves out, and only main saves a
//! build cache. Every rule has its negative control.

use std::collections::{BTreeMap, BTreeSet};

use meta::repo;
use regex::Regex;
use serde_yaml_ng::Value;

const CI: &str = ".github/workflows/ci.yaml";
const WARM_UP: &str = ".github/workflows/pre-commit-warmup.yaml";
const SCAN: &str = ".github/workflows/scheduled-scan.yaml";
const GATE: &str = ".github/workflows/release-gate.yaml";
const RULES: &str = ".github/ci-changes.rules";

const ON_PULL_REQUESTS: &str = "github.event_name == 'pull_request'";
const ON_MAIN: &str = "${{ github.ref == 'refs/heads/main' }}";

/// Every job of ci.yaml with a condition, and the condition; a job that is not here has none.
const CONDITIONS: [(&str, &str); 8] = [
    ("actionlint", ON_PULL_REQUESTS),
    ("pre-commit-hooks", ON_PULL_REQUESTS),
    ("markdownlint", ON_PULL_REQUESTS),
    ("shellcheck", ON_PULL_REQUESTS),
    ("yamllint", ON_PULL_REQUESTS),
    ("conventional-commits", ON_PULL_REQUESTS),
    (
        "audit",
        "${{ !cancelled() && needs.changes.outputs.deps != 'false' }}",
    ),
    ("ci-result", "always()"),
];

/// The files `make rust-deny` reads, besides every member's Cargo.toml and the make fragments.
const AUDIT_INPUTS: [&str; 9] = [
    "Cargo.lock",
    "Cargo.toml",
    "deny.toml",
    "meta/Cargo.lock",
    "meta/deny.toml",
    "Makefile",
    "rust-toolchain.toml",
    "scripts/bootstrap-mk-common.sh",
    CI,
];

/// The text of the workflows the checks read.
#[derive(Clone, PartialEq, Eq)]
struct Texts {
    ci: String,
    warm_up: String,
    scan: String,
    gate: String,
}

fn texts() -> Texts {
    Texts {
        ci: repo::read(CI),
        warm_up: repo::read(WARM_UP),
        scan: repo::read(SCAN),
        gate: repo::read(GATE),
    }
}

fn parse(file: &str, content: &str) -> Value {
    serde_yaml_ng::from_str(content).unwrap_or_else(|error| panic!("parse {file}: {error}"))
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn words(value: &str) -> BTreeSet<&str> {
    value.split_whitespace().collect()
}

fn jobs(workflow: &Value) -> Vec<(&str, &Value)> {
    workflow["jobs"]
        .as_mapping()
        .into_iter()
        .flatten()
        .filter_map(|(name, job)| Some((name.as_str()?, job)))
        .collect()
}

fn steps(job: &Value) -> &[Value] {
    job["steps"].as_sequence().map_or(&[], Vec::as_slice)
}

/// Whether the step uses `action`, at any version.
fn uses(step: &Value, action: &str) -> bool {
    text(&step["uses"]).split('@').next() == Some(action)
}

/// Where `job` runs exactly `command`, in a step that always runs.
fn place(job: &Value, command: &str) -> Option<usize> {
    steps(job)
        .iter()
        .position(|step| text(&step["run"]).trim() == command && step["if"].is_null())
}

/// No job but the listed ones has a condition, and the changes job decides from the merge commit.
fn decision_problems(ci: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let conditions = BTreeMap::from(CONDITIONS);
    for (name, job) in jobs(ci) {
        let want = conditions.get(name).copied().unwrap_or_default();
        if text(&job["if"]) != want {
            problems.push(format!("{name} runs if {:?}, not {want:?}", job["if"]));
        }
    }
    let changes = &ci["jobs"]["changes"];
    let decides = steps(changes).iter().any(|step| {
        uses(step, "leinardi/gh-composite-actions/ci-changes")
            && text(&step["id"]) == "changes"
            && step["if"].is_null()
    });
    if !decides || text(&changes["outputs"]["deps"]) != "${{ steps.changes.outputs.deps }}" {
        problems.push("the changes job does not give ci-changes' deps".to_owned());
    }
    let fetches_both_parents = steps(changes).iter().any(|step| {
        uses(step, "actions/checkout") && step["with"]["fetch-depth"].as_u64() == Some(2)
    });
    if !fetches_both_parents {
        problems.push("the changes job does not check out with fetch-depth: 2".to_owned());
    }
    if text(&ci["jobs"]["audit"]["needs"]) != "changes" {
        problems.push("the audit job does not need changes, so it reads no decision".to_owned());
    }
    problems
}

/// ci-result judges exactly the jobs it needs, and accepts no other skip than the two.
fn verdict_problems(ci: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let result = &ci["jobs"]["ci-result"];
    let [verdict] = steps(result) else {
        return vec!["ci-result is not one step".to_owned()];
    };
    if !uses(verdict, "leinardi/gh-composite-actions/ci-result") || !verdict["if"].is_null() {
        problems.push("ci-result does not always run the ci-result action".to_owned());
    }
    let inputs = &verdict["with"];
    if text(&inputs["needs"]) != "${{ toJSON(needs) }}" {
        problems.push("ci-result does not judge its needs".to_owned());
    }
    let needed: BTreeSet<&str> = result["needs"]
        .as_sequence()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let expected = words(text(&inputs["jobs"]));
    if needed.is_empty() || needed != expected {
        problems.push(format!(
            "ci-result needs {needed:?} but expects {expected:?}"
        ));
    }
    let accepted = words(text(&inputs["skips"]));
    if accepted != BTreeSet::from(["audit:deps", "conventional-commits:non-pr"]) {
        problems.push(format!("ci-result accepts the skips {accepted:?}"));
    }
    problems
}

/// What the deny job fetches before the offline check, one lock file at a time: without its own
/// fetch, a workspace is checked only where the cache happens to hold its crates.
const FETCHES: [&str; 2] = [
    "cargo fetch --locked",
    "cargo fetch --locked --manifest-path meta/Cargo.toml",
];

/// Every change runs cargo-deny offline over both workspaces, and only the audit jobs read the
/// advisories: ci.yaml's, the release gate's and the weekly scan's.
fn audit_problems(ci: &Value, scan: &Value, gate: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let deny = &ci["jobs"]["deny"];
    let checked = place(deny, "make rust-deny-offline");
    for fetch in FETCHES {
        let fetched = place(deny, fetch);
        if fetched.is_none() || checked.is_none() || checked < fetched {
            problems.push(format!(
                "deny does not run {fetch} and then make rust-deny-offline"
            ));
        }
    }
    for (file, workflow, name) in [
        (CI, ci, "audit"),
        (SCAN, scan, "dependencies"),
        (GATE, gate, "audit"),
    ] {
        if place(&workflow["jobs"][name], "make rust-deny").is_none() {
            problems.push(format!("{file}: {name} does not run make rust-deny"));
        }
    }
    if !gate["jobs"]["audit"]["if"].is_null() {
        problems.push(format!("{GATE}: the audit can be skipped"));
    }
    for (name, job) in jobs(ci).into_iter().filter(|(name, _)| *name != "audit") {
        let reads_advisories = steps(job).iter().any(|step| {
            uses(step, "EmbarkStudios/cargo-deny-action")
                || text(&step["run"])
                    .split_whitespace()
                    .any(|word| ["rust-deny", "audit-deps", "deny", "cargo-deny"].contains(&word))
        });
        if reads_advisories {
            problems.push(format!("{name} reads the advisories, which only audit may"));
        }
    }
    problems
}

/// Only main saves a build cache, each key has one writer, and the release gate saves none.
fn cache_problems(ci: &Value, gate: &Value) -> Vec<String> {
    const FLATPAK_BUILDER: &str = "flatpak/flatpak-github-actions/flatpak-builder";
    let mut problems = Vec::new();
    let mut writers = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let all_steps = jobs(ci)
        .into_iter()
        .flat_map(|(name, job)| steps(job).iter().map(move |step| (name, step)));
    for (name, step) in all_steps {
        let inputs = &step["with"];
        if uses(step, "Swatinem/rust-cache") {
            seen.insert("rust-cache");
            let key = text(&inputs["shared-key"]);
            if key.is_empty() || !inputs["key"].is_null() {
                problems.push(format!("{name}: the Rust cache has more than a shared-key"));
            }
            if text(&inputs["save-if"]) != ON_MAIN {
                problems.push(format!("{name} saves the Rust cache off main"));
            }
            if !writers.insert(key) {
                problems.push(format!("the Rust cache {key} has more than one writer"));
            }
        }
        if uses(step, FLATPAK_BUILDER) {
            seen.insert("flatpak-builder");
            if text(&inputs["save-cache"]) != ON_MAIN {
                problems.push(format!("{name} saves the Flatpak cache off main"));
            }
        }
        if uses(step, "actions/cache") {
            problems.push(format!("{name} saves a cache on every ref"));
        }
        if uses(step, "actions/cache/save") {
            seen.insert("cache/save");
            if !text(&step["if"]).starts_with("github.ref == 'refs/heads/main' && ") {
                problems.push(format!("{name} saves a cache off main"));
            }
        }
    }
    if seen.len() != 3 {
        problems.push(format!(
            "of the three kinds of cache only {seen:?} were found"
        ));
    }
    let gate_saves = jobs(gate)
        .into_iter()
        .flat_map(|(_, job)| steps(job))
        .filter(|step| uses(step, FLATPAK_BUILDER))
        .any(|step| step["with"]["save-cache"].as_bool() != Some(false));
    if gate_saves {
        problems.push(format!("{GATE} saves a Flatpak cache no release restores"));
    }
    problems
}

/// CI restores the pre-commit cache under the key the warm-up saves it with, whose Python is one
/// exact release, named in every job that runs hooks; and a run off a pull request has a concurrency group of its own.
fn run_problems(ci: &Value, warm_up: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let exact =
        Regex::new(r"^\d+\.\d+\.\d+$").unwrap_or_else(|error| panic!("invalid pattern: {error}"));
    let built = text(&warm_up["jobs"]["warm-pre-commit-cache"]["with"]["python_version"]);
    let pre_commit = steps(&ci["jobs"]["pre-commit-all"]);
    let used = pre_commit
        .iter()
        .find(|step| uses(step, "actions/setup-python") && text(&step["id"]) == "python")
        .map_or_else(Default::default, |step| {
            text(&step["with"]["python-version"])
        });
    if used != built || !exact.is_match(used) {
        problems.push(format!(
            "pre-commit-all runs on Python {used:?} and the warm-up on {built:?}, not on one exact \
             release"
        ));
    }
    let mut annotated = 0;
    for (name, job) in jobs(ci) {
        for step in steps(job) {
            if text(&step["uses"]).starts_with("leinardi/gha-pre-commit-reviewdog-actions/") {
                annotated += 1;
                let python = text(&step["with"]["python-version"]);
                if python != built {
                    problems.push(format!(
                        "{name} runs its hooks on Python {python:?}, not the warm-up's {built:?}"
                    ));
                }
            }
        }
    }
    if annotated == 0 {
        problems.push("no step runs a hook through reviewdog".to_owned());
    }
    let key = "pre-commit|${{ runner.os }}|${{ steps.python.outputs.python-version }}|\
               ${{ hashFiles('.pre-commit-config.yaml') }}";
    if !pre_commit
        .iter()
        .any(|step| uses(step, "actions/cache/restore") && text(&step["with"]["key"]) == key)
    {
        problems.push("pre-commit-all does not restore the warm-up's cache key".to_owned());
    }
    let concurrency = &ci["concurrency"];
    if text(&concurrency["cancel-in-progress"]) != format!("${{{{ {ON_PULL_REQUESTS} }}}}")
        || !text(&concurrency["group"]).ends_with("|| github.run_id }}")
    {
        problems.push("a run off a pull request can be cancelled or replaced".to_owned());
    }
    problems
}

fn all_problems(texts: &Texts) -> Vec<String> {
    let ci = parse(CI, &texts.ci);
    let gate = parse(GATE, &texts.gate);
    [
        decision_problems(&ci),
        verdict_problems(&ci),
        audit_problems(&ci, &parse(SCAN, &texts.scan), &gate),
        cache_problems(&ci, &gate),
        run_problems(&ci, &parse(WARM_UP, &texts.warm_up)),
    ]
    .concat()
}

/// The rules in order: the glob of each, and whether a path it matches needs the audit.
fn parse_rules(content: &str) -> Vec<(Regex, bool)> {
    content
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (outputs, glob) = line
                .split_once(char::is_whitespace)
                .unwrap_or_else(|| panic!("{RULES}: {line:?} is no rule"));
            assert!(
                ["deps", "none"].contains(&outputs),
                "{RULES}: {line:?}: only the audit may be skipped, so a rule is deps or none"
            );
            let glob = regex::escape(glob.trim()).replace(r"\*", ".*");
            let glob = Regex::new(&format!("^{glob}$"))
                .unwrap_or_else(|error| panic!("{RULES}: {line:?}: {error}"));
            (glob, outputs == "deps")
        })
        .collect()
}

/// A path no rule matches, and a dependency input whose change would not run the audit.
fn rule_problems(rules: &str, paths: &[String]) -> Vec<String> {
    let rules = parse_rules(rules);
    paths
        .iter()
        .filter_map(|path| {
            let Some((_, audited)) = rules.iter().find(|(glob, _)| glob.is_match(path)) else {
                return Some(format!("no rule matches {path}"));
            };
            let input = AUDIT_INPUTS.contains(&path.as_str())
                || path.ends_with("/Cargo.toml")
                || path.starts_with(".mk/")
                || path.starts_with(".cargo/");
            (input && !audited).then(|| format!("a change to {path} does not run the audit"))
        })
        .collect()
}

#[test]
fn ci_skips_only_the_audit() {
    let problems = all_problems(&texts());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_file_has_a_rule() {
    let paths = repo::tracked_or_new(&[]);
    for input in AUDIT_INPUTS {
        assert!(paths.iter().any(|path| path == input), "{input} is gone");
    }
    let rules = repo::read(RULES);
    let problems = rule_problems(&rules, &paths);
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    // The rules save something: documentation and the application's sources skip the audit.
    let parsed = parse_rules(&rules);
    for path in ["docs/protocol.md", "src/main.rs"] {
        let rule = parsed.iter().find(|(glob, _)| glob.is_match(path));
        assert!(rule.is_some_and(|(_, audited)| !audited), "{path}");
    }
}

/// The negative control of the rules: a file nobody listed, and dependency inputs hidden behind an
/// earlier rule or given none.
#[test]
fn rules_are_checked() {
    let rules = repo::read(RULES);
    let paths = [
        "x52/Cargo.toml",
        "meta/Cargo.toml",
        "meta/Cargo.lock",
        "meta/deny.toml",
        ".mk/rust.mk",
        "new-file",
    ]
    .map(str::to_owned);
    assert_eq!(rule_problems(&rules, &paths), ["no rule matches new-file"]);
    let hidden = format!(
        "none  x52/*\nnone  meta/*\n{}",
        rules.replace("deps  .mk/*", "none  .mk/*")
    );
    assert_eq!(
        rule_problems(&hidden, &paths[..5]),
        paths[..5]
            .iter()
            .map(|path| format!("a change to {path} does not run the audit"))
            .collect::<Vec<String>>()
    );
}

/// One alteration of the real workflows per rule, and the problem it must raise.
const BREAKS: &[(&str, &str, &str)] = &[
    ("    if: always()\n", "", "ci-result runs if"),
    (
        "!cancelled() && needs.changes",
        "needs.changes",
        "audit runs if",
    ),
    (
        "  deny:\n",
        "  deny:\n    if: github.actor != 'x'\n",
        "deny runs if",
    ),
    (
        "      deps: ${{ steps.changes.outputs.deps }}",
        "      deps: 'false'",
        "does not give ci-changes' deps",
    ),
    ("fetch-depth: 2", "fetch-depth: 1", "fetch-depth: 2"),
    ("    needs: changes\n", "", "does not need changes"),
    (
        "uses: leinardi/gh-composite-actions/ci-result@",
        "uses: leinardi/other@",
        "does not always run the ci-result action",
    ),
    (
        "toJSON(needs)",
        "toJSON(github)",
        "does not judge its needs",
    ),
    ("      - sdk-checks\n", "", "but expects"),
    ("audit:deps", "audit,deny:deps", "accepts the skips"),
    (
        "run: cargo fetch --locked\n",
        "run: cargo fetch\n",
        "deny does not run cargo fetch --locked and then",
    ),
    (
        "run: cargo fetch --locked --manifest-path meta/Cargo.toml\n",
        "run: cargo fetch --locked\n",
        "deny does not run cargo fetch --locked --manifest-path meta/Cargo.toml and then",
    ),
    (
        "run: make rust-deny-offline",
        "run: make rust-deny",
        "deny reads the advisories",
    ),
    (
        "run: make rust-deny\n",
        "run: make rust-deny-offline\n",
        "does not run make rust-deny",
    ),
    (
        "  audit:\n    runs-on",
        "  audit:\n    if: inputs.patch_artifact == ''\n    runs-on",
        "the audit can be skipped",
    ),
    (
        "          shared-key: ci\n",
        "          shared-key: ci\n          key: static\n",
        "has more than a shared-key",
    ),
    (
        "shared-key: ci-pre-commit",
        "shared-key: ci",
        "more than one writer",
    ),
    (
        "save-if: ${{ github.ref == 'refs/heads/main' }}",
        "save-if: true",
        "saves the Rust cache off main",
    ),
    (
        "          save-cache: ${{ github.ref == 'refs/heads/main' }}\n",
        "",
        "saves the Flatpak cache off main",
    ),
    (
        "          save-cache: false\n",
        "",
        "saves a Flatpak cache no release restores",
    ),
    (
        "actions/cache/restore@",
        "actions/cache@",
        "saves a cache on every ref",
    ),
    (
        "if: github.ref == 'refs/heads/main' && steps.cache",
        "if: steps.cache",
        "saves a cache off main",
    ),
    (
        "python-version: \"",
        "python-version: \"9",
        "not on one exact",
    ),
    (
        "head.sha }}\n          python-version: \"",
        "head.sha }}\n          reporter: \"",
        "runs its hooks on Python \"\"",
    ),
    (
        "head.sha }}\n          python-version: \"",
        "head.sha }}\n          python-version: \"9",
        "runs its hooks on Python \"9",
    ),
    (
        "|${{ steps.python.outputs.python-version }}",
        "",
        "the warm-up's cache key",
    ),
    (
        "cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
        "cancel-in-progress: true",
        "can be cancelled",
    ),
    ("github.run_id", "github.ref", "can be cancelled"),
];

/// The negative control of the workflows. Each is altered on its own, so a rule that several of
/// them follow is checked in each.
#[test]
fn the_wiring_is_checked() {
    let real = texts();
    for (from, to, want) in BREAKS {
        let replace = |content: &str| content.replacen(from, to, 1);
        let altered: Vec<Texts> = [
            Texts {
                ci: replace(&real.ci),
                ..real.clone()
            },
            Texts {
                scan: replace(&real.scan),
                ..real.clone()
            },
            Texts {
                gate: replace(&real.gate),
                ..real.clone()
            },
        ]
        .into_iter()
        .filter(|texts| *texts != real)
        .collect();
        assert!(!altered.is_empty(), "{from:?} is gone");
        for texts in &altered {
            let problems = all_problems(texts);
            assert!(
                problems.iter().any(|problem| problem.contains(want)),
                "{from:?} -> {to:?}: {problems:#?}"
            );
        }
    }
}
