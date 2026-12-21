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

//! Translation helpers: marking a string that is looked up later, and telling whether the MFD can
//! show a translation.

use x52::charset;

/// Marks `msgid` for extraction into the translation template and returns it untranslated.
///
/// xgettext knows this name. The caller looks the string up with `gettext` when it needs the
/// translation, and keeps the English for where the translation cannot be shown.
pub(crate) const fn gettext_noop(msgid: &'static str) -> &'static str {
    msgid
}

/// Whether the MFD can show every character of `text`, as its glyph or as its base letter (`ő` as
/// `o`): none becomes `?`.
pub(crate) fn legible_on_mfd(text: &str) -> bool {
    charset::substitutions(text)
        .iter()
        .all(|(_, shown)| *shown != '?')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_legible_until_a_character_becomes_a_question_mark() {
        for text in ["Fire", "Détente", "Spoušť", "What?"] {
            assert!(legible_on_mfd(text), "{text}");
        }
        for text in ["Größe", "Przełącznik", "Курок", "扳机"] {
            assert!(!legible_on_mfd(text), "{text}");
        }
    }
}
