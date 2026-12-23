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

//! The names of the modes of a per-mode profile: how the window and the tray write them, and the
//! change that shows them on the same MFD line in every mode (docs/internal/ui.md, "Mode bar" and
//! "Mode names").

use gettextrs::gettext;
use x52::input::Mode;

use super::mfd::{DraftKey, LineSource, SettingsSet, TextDrafts, mode_number, switch_source};
use super::{
    MfdLineSource, ModeSets, ModeSettings, Profile, ProfileId, ProfileKind, mode_index, mode_text,
};
use crate::i18n::fill;

/// The names the user gave the modes of a profile; a single profile has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ModeNames([Option<String>; Mode::ALL.len()]);

impl ModeNames {
    /// The mode names of `sets`.
    pub(crate) fn of(sets: &ModeSets) -> Self {
        Self(Mode::ALL.map(|mode| sets.for_mode(mode).mode_name.clone()))
    }

    /// The name of `mode`, if it has one.
    pub(crate) fn get(&self, mode: Mode) -> Option<&str> {
        self.0[mode_index(mode)].as_deref()
    }

    /// Whether any mode has a name.
    pub(crate) fn any(&self) -> bool {
        self.0.iter().any(Option::is_some)
    }

    /// `mode` by its number and its name, where there is little room: "2 · Air-to-ground", or
    /// "Mode 2".
    pub(crate) fn caption(&self, mode: Mode) -> String {
        self.get(mode).map_or_else(
            || mode_text(mode),
            |name| format!("{} · {name}", mode_number(mode)),
        )
    }

    /// `mode` in full: "Mode 2 · Air-to-ground", or "Mode 2".
    pub(crate) fn full(&self, mode: Mode) -> String {
        self.get(mode).map_or_else(
            || mode_text(mode),
            |name| format!("{} · {name}", mode_text(mode)),
        )
    }
}

/// What the tray says of `mode`, the mode shown of `profile`: its name alone, "Air-to-ground", or
/// "Mode 2"; nothing for a single profile, which has no modes.
pub(crate) fn in_tray(profile: &Profile, mode: Mode) -> Option<String> {
    (profile.kind() == ProfileKind::PerMode).then(|| {
        let name = profile.settings_for(mode).mode_name.clone();
        name.unwrap_or_else(|| mode_text(mode))
    })
}

/// The modes whose control names can be copied into `mode`, with their menu labels; none in a
/// single profile. An underscore of a name is doubled: a menu label reads one as an access key.
pub(crate) fn copy_items(kind: ProfileKind, mode: Mode, names: &ModeNames) -> Vec<(Mode, String)> {
    if kind == ProfileKind::Single {
        return Vec::new();
    }
    Mode::ALL
        .into_iter()
        .filter(|from| *from != mode)
        .map(|from| {
            let number = mode_number(from);
            let label = names.get(from).map_or_else(
                // Translators: {mode} is the number of a mode of the mode selector, 1 to 3.
                || gettext("_Copy Names From Mode {mode}").replace("{mode}", &number),
                |name| {
                    fill(
                        // Translators: {mode} is the number of a mode of the mode selector, 1 to 3,
                        // and {name} the name the user gave it, as "Navigation".
                        &gettext("_Copy Names From Mode {mode} · {name}"),
                        &[("mode", &number), ("name", &name.replace('_', "__"))],
                    )
                },
            );
            (from, label)
        })
        .collect()
}

/// What the confirmation of one set of settings for every mode says about `profile`: whose
/// settings stay, by name, and what goes, the mode names included.
pub(crate) fn single_question(profile: &str, names: &ModeNames) -> String {
    if let Some(mode) = names.get(Mode::One) {
        return fill(
            &gettext(
                // Translators: {profile} is a profile's name and {name} the name the user gave mode
                // 1, as "Navigation".
                "“{profile}” will use the settings of mode 1, “{name}”, in every mode. The settings of modes 2 and 3 and all mode names will be removed.",
            ),
            &[("profile", profile), ("name", mode)],
        );
    }
    let question = if names.any() {
        gettext(
            "“{name}” will use mode 1’s settings in every mode. The settings of modes 2 and 3 will be removed, with their names.",
        )
    } else {
        gettext(
            "“{name}” will use mode 1’s settings in every mode. The settings of modes 2 and 3 will be removed.",
        )
    };
    question.replace("{name}", profile)
}

/// The first MFD line of `settings` that shows the mode's name, from `0`.
pub(crate) fn name_line(settings: &ModeSettings) -> Option<usize> {
    settings
        .mfd_lines
        .iter()
        .position(|line| *line == MfdLineSource::ModeName)
}

/// Whether MFD line `line` shows something else than the mode's name in a mode of the per-mode
/// `sets` other than `shown`.
pub(crate) fn others_lack_it(sets: &ModeSets, shown: Mode, line: usize) -> bool {
    sets.kind() == ProfileKind::PerMode
        && Mode::ALL
            .into_iter()
            .filter(|mode| *mode != shown)
            .any(|mode| lacks_it(sets, mode, line))
}

/// Whether MFD line `line` shows something else than the mode's name in `mode`; no line past the
/// last one does.
fn lacks_it(sets: &ModeSets, mode: Mode, line: usize) -> bool {
    sets.for_mode(mode)
        .mfd_lines
        .get(line)
        .is_some_and(|source| *source != MfdLineSource::ModeName)
}

/// The settings of the per-mode `profile` with MFD line `line` showing the mode's name in every
/// mode; `None` when it already does, or the profile is single. The custom text a line had is kept
/// in `drafts`, as when its source is changed by hand.
pub(crate) fn show_everywhere(
    profile: &ProfileId,
    sets: &ModeSets,
    line: usize,
    drafts: &mut TextDrafts,
) -> Option<ModeSets> {
    let needed = sets.kind() == ProfileKind::PerMode
        && Mode::ALL.into_iter().any(|mode| lacks_it(sets, mode, line));
    if !needed {
        return None;
    }
    let mut changed = sets.clone();
    for mode in Mode::ALL {
        let key = DraftKey {
            profile: profile.clone(),
            set: SettingsSet::Mode(mode),
            line,
        };
        let current = &mut changed.for_mode_mut(mode).mfd_lines[line];
        switch_source(current, LineSource::ModeName, &key, drafts);
    }
    Some(changed)
}

/// `text` as a mode's name, as typed; a blank one is no name. The text is checked with
/// [`super::name_text`] before.
pub(crate) fn from_typed(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests;
