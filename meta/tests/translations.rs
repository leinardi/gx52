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

//! Translatable Rust sources keep each string on one line. The `.pot` is extracted from them as C
//! (Meson's `glib` preset), and C keeps the indentation after a `\` line continuation that Rust
//! drops, so such a string's msgid never matches the text the app looks up: it is never translated.

use meta::repo;
use repo_meta::flatpak::string_continuation_problems;
use repo_meta::report;

/// The Rust files of po/POTFILES.in, with their texts.
fn translatable() -> Vec<(String, String)> {
    let files: Vec<String> = repo()
        .read("po/POTFILES.in")
        .lines()
        .filter(|line| line.starts_with("src/"))
        .map(str::to_owned)
        .collect();
    repo().read_all(&files)
}

#[test]
fn translatable_sources_have_no_string_continuations() {
    let problems = string_continuation_problems(&translatable());
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control: a continued string added to a real source.
#[test]
fn a_continued_string_is_refused() {
    let mut sources = translatable();
    sources[0]
        .1
        .push_str("\nconst TEXT: &str = \"it may \\\n    never be translated\";\n");
    let problems = string_continuation_problems(&sources);
    assert_eq!(problems.len(), 1, "{}", report(&problems));
}
