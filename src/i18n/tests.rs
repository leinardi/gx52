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

use super::*;

#[test]
fn a_list_is_joined_with_the_separator() {
    assert_eq!(join_list(&["Gear", "Flaps"]), "Gear, Flaps");
    assert_eq!(join_list(&["Gear".to_owned()]), "Gear");
    let none: [&str; 0] = [];
    assert_eq!(join_list(&none), "");
}

#[test]
fn a_text_is_legible_until_a_character_becomes_a_question_mark() {
    for text in ["Fire", "Détente", "Spoušť", "What?"] {
        assert!(legible_on_mfd(text), "{text}");
    }
    for text in ["Größe", "Przełącznik", "Курок", "扳机"] {
        assert!(!legible_on_mfd(text), "{text}");
    }
}

#[test]
fn fill_replaces_known_placeholders_once_and_keeps_the_rest() {
    assert_eq!(
        fill("{a} and {b}, {c} {", &[("a", "{b}"), ("b", "2")]),
        "{b} and 2, {c} {"
    );
}
