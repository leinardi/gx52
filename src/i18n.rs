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

//! Translation helpers: marking a string that is looked up later, joining the items of a list,
//! filling in a template, and telling whether the MFD can show a translation.

use std::borrow::Borrow;

use gettextrs::pgettext;
use x52::charset::{self, MfdText};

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

/// `translated` when the MFD can show it whole, on one line and with its own letters, else
/// `english`.
pub(crate) fn for_mfd<'text>(translated: &'text str, english: &'text str) -> &'text str {
    if MfdText::new(translated).is_ok() && legible_on_mfd(translated) {
        translated
    } else {
        english
    }
}

/// `items` in one text, separated as the language separates the items of a list.
pub(crate) fn join_list(items: &[impl Borrow<str>]) -> String {
    // Translators: what separates the items of a list, with its space: "Gear, Flaps". Chinese uses 、
    // and no space.
    items.join(&pgettext("list separator", ", "))
}

/// `template` with each `{key}` of `values` replaced by its value, in one pass: a value is never
/// searched for placeholders, so text the user typed into a line stays as it is.
pub(crate) fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut filled = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        filled.push_str(&rest[..start]);
        let placeholder = &rest[start + 1..];
        let found = values.iter().find(|(key, _)| {
            placeholder
                .strip_prefix(key)
                .is_some_and(|after| after.starts_with('}'))
        });
        if let Some((key, value)) = found {
            filled.push_str(value);
            rest = &placeholder[key.len() + 1..];
        } else {
            filled.push('{');
            rest = placeholder;
        }
    }
    filled.push_str(rest);
    filled
}

#[cfg(test)]
mod tests;
