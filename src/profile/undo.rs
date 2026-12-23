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

//! The Undo of a change to all the mode settings of a profile at once (docs/internal/ui.md,
//! "Mode bar").

use x52::input::Mode;

use super::{ModeSets, ProfileId};

/// A change of every mode setting of one profile that can be undone while nothing has edited them
/// since.
///
/// It holds the settings themselves and compares them, so putting the old ones back can never
/// discard an edit. The profile's name and its clocks are not part of it: a change to those is
/// kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SettingsUndo {
    /// The profile.
    profile: ProfileId,
    /// The settings the change replaced.
    before: ModeSets,
    /// The settings the change made.
    after: ModeSets,
}

impl SettingsUndo {
    /// The change of `profile`'s settings from `before` to `after`.
    pub(crate) const fn new(profile: ProfileId, before: ModeSets, after: ModeSets) -> Self {
        Self {
            profile,
            before,
            after,
        }
    }

    /// The profile the change was made in.
    pub(crate) const fn profile(&self) -> &ProfileId {
        &self.profile
    }

    /// The settings the change made.
    pub(crate) const fn after(&self) -> &ModeSets {
        &self.after
    }

    /// Whether the change left the control names alone, in the same sets of mode settings: an Undo
    /// of names still fits then.
    pub(crate) fn keeps_control_names(&self) -> bool {
        self.before.kind() == self.after.kind()
            && Mode::ALL
                .into_iter()
                .all(|mode| self.before.for_mode(mode).names == self.after.for_mode(mode).names)
    }

    /// Whether the change can still be undone: `shown` is its profile, whose settings `current`
    /// are still the ones it made.
    pub(crate) fn is_current(&self, shown: &ProfileId, current: &ModeSets) -> bool {
        *shown == self.profile && *current == self.after
    }

    /// The settings to put back in place of `current`; `None` once they were edited.
    pub(crate) fn restore(self, current: &ModeSets) -> Option<ModeSets> {
        (*current == self.after).then_some(self.before)
    }
}

#[cfg(test)]
mod tests {
    use x52::device::DeviceType;
    use x52::input::{Button, Input};

    use super::*;
    use crate::profile::{MfdLineSource, Profile, ProfileKind};

    /// A profile just made per-mode, with the Undo of that.
    fn turned_on() -> (Profile, SettingsUndo) {
        let mut profile = Profile::builtin_default(DeviceType::X52Pro);
        let before = profile.settings.clone();
        profile.settings = before.clone().into_per_mode();
        let id = ProfileId::default_for(DeviceType::X52Pro);
        let undo = SettingsUndo::new(id, before, profile.settings.clone());
        (profile, undo)
    }

    #[test]
    fn an_undo_puts_the_single_settings_back() {
        let (profile, undo) = turned_on();
        assert!(undo.is_current(undo.profile(), &profile.settings));
        let restored = undo.restore(&profile.settings).expect("nothing was edited");
        assert_eq!(restored.kind(), ProfileKind::Single);
    }

    #[test]
    fn an_edit_of_any_mode_makes_it_stale() {
        for mode in Mode::ALL {
            let (mut profile, undo) = turned_on();
            let settings = profile.settings.for_mode_mut(mode);
            settings.shift = !settings.shift;
            assert!(!undo.is_current(undo.profile(), &profile.settings));
            assert_eq!(undo.restore(&profile.settings), None, "{mode:?} was edited");
        }
    }

    #[test]
    fn a_kind_change_makes_it_stale() {
        let (profile, undo) = turned_on();
        let single = profile.settings.into_single();
        assert!(!undo.is_current(undo.profile(), &single));
    }

    #[test]
    fn only_a_change_of_the_lines_keeps_the_control_names() {
        let (profile, turned_on) = turned_on();
        assert!(!turned_on.keeps_control_names(), "the sets are new ones");
        let sets = profile.settings;
        let id = turned_on.profile().clone();

        let mut lines = sets.clone();
        lines.for_mode_mut(Mode::Two).mfd_lines[0] = MfdLineSource::ModeName;
        assert!(SettingsUndo::new(id.clone(), sets.clone(), lines).keeps_control_names());

        let mut names = sets.clone();
        let input = Input::Button(Button::Fire);
        let set = &mut names.for_mode_mut(Mode::Two).names;
        set.insert(input, "Guns".to_owned());
        assert!(!SettingsUndo::new(id, sets, names).keeps_control_names());
    }

    #[test]
    fn it_belongs_to_its_profile_only() {
        let (profile, undo) = turned_on();
        let other = ProfileId::default_for(DeviceType::X52);
        assert!(!undo.is_current(&other, &profile.settings));
    }

    #[test]
    fn a_clock_or_name_changed_meanwhile_is_kept() {
        let (mut profile, undo) = turned_on();
        profile.name = "Renamed".to_owned();
        profile.clock2.h24 = !profile.clock2.h24;
        let edited = profile.clone();
        assert!(undo.is_current(undo.profile(), &profile.settings));
        profile.settings = undo
            .restore(&profile.settings)
            .expect("no mode setting was edited");
        assert_eq!(profile.name, edited.name);
        assert_eq!(profile.clock2, edited.clock2);
        assert_eq!(profile.kind(), ProfileKind::Single);
    }
}
