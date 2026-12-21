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
// Adapted from swarm-device-access/meta/tests/workspace_lints.rs at 4cd31c4, originally Apache-2.0-licensed,
// Copyright (c) 2026 Roberto Leinardi

//! Each of the two workspaces, the application's and the meta-tests', declares the shared lint set in
//! its `[workspace.lints]`, the same one in both, and a package only obeys it when its own manifest
//! opts in: `[lints]` is not inherited by workspace members. A member that forgets
//! `[lints] workspace = true` builds and passes clippy with the default lints, silently.

use meta::{edited, repo};
use repo_meta::scratch::ScratchRepo;
use repo_meta::workspace::{lint_copy_problems, lint_opt_in};
use repo_meta::{Problem, Repo, report};
use toml::Table;

const ROOT: &str = "Cargo.toml";
const META: &str = "meta/Cargo.toml";

fn table(file: &str, content: &str) -> Table {
    content
        .parse()
        .unwrap_or_else(|error| panic!("parse {file}: {error}"))
}

/// What differs between the lint set of the root manifest and the one in `meta`, the text of
/// meta/Cargo.toml.
fn copy_problems(meta: &str) -> Vec<Problem> {
    lint_copy_problems(
        (ROOT, &table(ROOT, &repo().read(ROOT))),
        (META, &table(META, meta)),
    )
}

#[test]
fn every_member_of_both_workspaces_has_the_same_lints() {
    let problems = [
        lint_opt_in(&repo(), None),
        lint_opt_in(&Repo::new(repo().path("meta")), None),
        copy_problems(&repo().read(META)),
    ]
    .concat();
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control: a lint the meta-tests' copy lowers or lacks, or a table only it has.
#[test]
fn a_different_lint_set_is_refused() {
    let meta = repo().read(META);
    for (from, to) in [
        ("unsafe_code = \"deny\"", "unsafe_code = \"warn\""),
        ("unwrap_used = \"deny\"\n", ""),
        (
            "[workspace.lints.clippy]",
            "[workspace.lints.rustdoc]\nall = \"deny\"\n\n[workspace.lints.clippy]",
        ),
    ] {
        let problems = copy_problems(&edited(&meta, from, to));
        assert_eq!(problems.len(), 1, "{from:?}: {}", report(&problems));
    }
}

/// The negative control: a member of the real workspace that no longer opts in.
#[test]
fn a_member_without_the_opt_in_is_refused() {
    const MEMBER: &str = "x52/Cargo.toml";
    let scratch = ScratchRepo::new();
    scratch.write(ROOT, &repo().read(ROOT));
    scratch.write(
        MEMBER,
        &edited(
            &repo().read(MEMBER),
            "[lints]\nworkspace = true",
            "[lints]\nworkspace = false",
        ),
    );
    let problems = lint_opt_in(&scratch.repo(), None);
    assert!(
        problems.len() == 1 && report(&problems).contains(MEMBER),
        "{}",
        report(&problems)
    );
}
