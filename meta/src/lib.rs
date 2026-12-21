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
// Adapted from swarm-device-access/meta/src/lib.rs at 4cd31c4, originally Apache-2.0-licensed,
// Copyright (c) 2026 Roberto Leinardi

//! Repository meta-tests: checks on the repository itself rather than on the application. The tests
//! live under `tests/` and run the checks of rust-common's `repo-meta` crate on this repository,
//! each with this repository's parameters, beside the rules that are this repository's own; this
//! library holds what they share. Every meta-test fails rather than skips when something it needs is
//! missing, and carries a negative control: a case proving the rule fails on the input it exists to
//! stop.

pub mod po;

use repo_meta::Repo;
use repo_meta::yaml::{self, Value};

/// This repository: the meta crate sits one level below its root. Its git commands keep the process's
/// environment, so under the commit hook its listings name the index being committed.
#[must_use]
pub fn repo() -> Repo {
    Repo::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
}

/// The YAML document `content` of `file`.
///
/// # Panics
///
/// It is not YAML.
#[must_use]
pub fn parse(file: &str, content: &str) -> Value {
    yaml::parse(file, content).unwrap_or_else(|problem| panic!("{problem}"))
}

/// The document of the YAML file at `file`.
///
/// # Panics
///
/// The file cannot be read or is not YAML.
#[must_use]
pub fn document(file: &str) -> Value {
    parse(file, &repo().read(file))
}

/// `content` with the first `from` replaced by `to`, for a negative control on a real file.
///
/// # Panics
///
/// Nothing changes: the control would prove nothing.
#[must_use]
pub fn edited(content: &str, from: &str, to: &str) -> String {
    let edited = content.replacen(from, to, 1);
    assert_ne!(edited, content, "{from:?} is gone");
    edited
}
