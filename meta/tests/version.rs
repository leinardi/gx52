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

//! One version source (docs/internal/release.md): the root package's version in `Cargo.toml`, its
//! `Cargo.lock` entry, the Meson project version and the newest `<release>` of the metainfo agree.

use meta::{edited, repo};
use repo_meta::flatpak::{Source, VersionFiles, newest_release};
use repo_meta::{Problem, report};

/// The four files `make release-bump` writes.
const FILES: [&str; 4] = [
    "Cargo.toml",
    "Cargo.lock",
    "meson.build",
    "data/com.leinardi.gx52.metainfo.xml.in.in",
];

/// The disagreements between the four files, given their texts in the order of [`FILES`].
fn problems(texts: &[String; 4]) -> Vec<Problem> {
    let source = |index: usize| Source {
        file: FILES[index],
        content: &texts[index],
    };
    VersionFiles {
        package: "gx52",
        manifest: source(0),
        lock: source(1),
        meson: source(2),
        metainfo: source(3),
    }
    .problems()
}

#[test]
fn the_version_has_one_source() {
    let problems = problems(&FILES.map(|file| repo().read(file)));
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control: each real file, given another version, disagrees with the others.
#[test]
fn each_file_is_compared() {
    let texts = FILES.map(|file| repo().read(file));
    let version = newest_release(&texts[3]).expect("the metainfo has a release");
    for (index, from, to) in [
        (0, format!("version = \"{version}\""), "version = \"9.9.9\""),
        (
            1,
            format!("name = \"gx52\"\nversion = \"{version}\""),
            "name = \"gx52\"\nversion = \"9.9.9\"",
        ),
        (2, format!("version: '{version}'"), "version: '9.9.9'"),
        (
            3,
            format!("<release version=\"{version}\""),
            "<release version=\"9.9.9\"",
        ),
    ] {
        let mut altered = texts.clone();
        altered[index] = edited(&texts[index], &from, to);
        assert!(!problems(&altered).is_empty(), "{}", FILES[index]);
    }
}
