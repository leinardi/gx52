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
// Adapted from swarm-device-access/meta/tests/vacuous_flags.rs at 4cd31c4, originally Apache-2.0-licensed,
// Copyright (c) 2026 Roberto Leinardi

//! No gate carries a flag that makes it pass on nothing: the Makefile and its fragments, the
//! pre-commit configuration and every YAML file under .github. A reviewed exception would be an exact
//! fragment; there is none.

use meta::repo;
use repo_meta::report;
use repo_meta::vacuous::VacuousFlags;

/// The files that define gates, with their texts.
fn gate_files() -> Vec<(String, String)> {
    let repo = repo();
    let fragments = repo.files_under(".mk", &[".mk"]);
    let workflows = repo.files_under(".github", &[".yaml", ".yml"]);
    assert!(
        !fragments.is_empty() && !workflows.is_empty(),
        "no make fragment or no workflow found; the scan would miss gates"
    );
    let mut files = vec!["Makefile".to_owned(), ".pre-commit-config.yaml".to_owned()];
    files.extend(fragments);
    files.extend(workflows);
    repo.read_all(&files)
}

#[test]
fn no_vacuous_flags() {
    let problems = VacuousFlags::core()
        .with_rust()
        .problems(&gate_files(), &[]);
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control: a flag of each kind, in a file of each kind, as a gate would carry it.
#[test]
fn vacuous_flags_are_recognized() {
    for (file, line) in [
        ("Makefile", "\tmeson test -C _build || true"),
        (".mk/rust.mk", "\t-meson test -C _build"),
        (
            ".mk/rust.mk",
            "\t$(CARGO) clippy --workspace --all-targets --locked",
        ),
        (
            ".pre-commit-config.yaml",
            "        entry: cargo test --workspace --locked -- --skip slow",
        ),
        (
            ".github/workflows/ci.yaml",
            "        continue-on-error: true",
        ),
        (".github/workflows/ci.yaml", "    if: false"),
    ] {
        let mut files = gate_files();
        let (_, content) = files
            .iter_mut()
            .find(|(name, _)| name == file)
            .unwrap_or_else(|| panic!("{file} is not scanned"));
        content.extend(["\n", line, "\n"]);
        let problems = VacuousFlags::core().with_rust().problems(&files, &[]);
        assert_eq!(problems.len(), 1, "{line:?}: {}", report(&problems));
    }
}
