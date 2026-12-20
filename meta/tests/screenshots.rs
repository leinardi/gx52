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

//! The metainfo screenshots (docs/internal/release.md, "Screenshots"): every image the metainfo names
//! is a PNG in `data/screenshots/`, committed with it, that directory holds no other PNG, and every
//! image is under the trunk URL the release gate rewrites off the trunk, so a dry run of a branch
//! mirrors that branch's screenshots.

use meta::{edited, repo};
use repo_meta::flatpak::screenshot_problems;
use repo_meta::report;
use repo_meta::scratch::ScratchRepo;

const METAINFO: &str = "data/com.leinardi.gx52.metainfo.xml.in.in";
const SCREENSHOTS: &str = "data/screenshots";
const TRUNK: &str = "https://raw.githubusercontent.com/leinardi/gx52/main/data/screenshots/";

#[test]
fn every_metainfo_screenshot_is_a_committed_png() {
    let problems = screenshot_problems(&repo(), METAINFO, SCREENSHOTS);
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control: the real metainfo in a repository that has none of its screenshots.
#[test]
fn missing_screenshots_are_refused() {
    let scratch = ScratchRepo::new();
    let metainfo = repo().read(METAINFO);
    scratch.write(METAINFO, &metainfo);
    let problems = screenshot_problems(&scratch.repo(), METAINFO, SCREENSHOTS);
    assert_eq!(
        problems.len(),
        metainfo.matches("<image>").count(),
        "{}",
        report(&problems)
    );
}

/// The images of the metainfo that are not under the trunk URL.
fn elsewhere(metainfo: &str) -> Vec<&str> {
    metainfo
        .split("<image>")
        .skip(1)
        .filter(|image| !image.starts_with(TRUNK))
        .collect()
}

#[test]
fn the_screenshots_follow_the_trunk_url() {
    let metainfo = repo().read(METAINFO);
    assert!(
        metainfo.contains("<image>"),
        "the metainfo lists no screenshots"
    );
    assert_eq!(elsewhere(&metainfo), Vec::<&str>::new());
    let tagged = edited(&metainfo, "/main/data/", "/v1.0.0/data/");
    assert_eq!(elsewhere(&tagged).len(), 1, "a tagged URL is accepted");
}
