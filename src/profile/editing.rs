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

//! The mode the editor shows and the device shows: the one picked in the mode bar, else the one
//! the selector on the stick is at (docs/internal/ui.md, "Mode bar").

use x52::input::Mode;

use super::{ProfileId, ProfileKind};

/// The mode picked in the mode bar, kept until the selector moves, the active profile changes or
/// becomes single, or the device goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct EditingMode {
    picked: Option<Mode>,
}

impl EditingMode {
    /// The mode shown when the selector is at `active`: the picked one, else `active`, else
    /// mode 1. The device, the editor and the profile list's badges all show this one.
    pub(crate) const fn shown(self, active: Option<Mode>) -> Mode {
        match (self.picked, active) {
            (Some(mode), _) | (None, Some(mode)) => mode,
            (None, None) => Mode::One,
        }
    }

    /// Picks `mode` in the bar while the selector is at `active`. Picking the mode the selector
    /// shows anyway drops the pick, so the selector takes over again.
    pub(crate) fn pick(&mut self, mode: Mode, active: Option<Mode>) {
        self.picked = (mode != active.unwrap_or(Mode::One)).then_some(mode);
    }

    /// The active profile's mode settings were replaced by `kind` ones: a single profile has no
    /// mode to pick, so the pick goes; a per-mode one keeps the mode being edited.
    pub(crate) fn follow_kind(&mut self, kind: ProfileKind) {
        if kind == ProfileKind::Single {
            self.clear();
        }
    }

    /// Drops the pick: the selector moved, the active profile changed or became single, or the
    /// device went.
    pub(crate) const fn clear(&mut self) {
        self.picked = None;
    }
}

/// The profile whose modes 2 and 3 a dialog asks about, while it is open.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PendingSingle(Option<ProfileId>);

impl PendingSingle {
    /// Marks `id` as the profile asked about; `false` while another question is open, which
    /// stays as it is.
    #[must_use]
    pub(crate) fn begin(&mut self, id: &ProfileId) -> bool {
        if self.0.is_some() {
            return false;
        }
        self.0 = Some(id.clone());
        true
    }

    /// Whether the open question is about `id`.
    pub(crate) fn is_about(&self, id: &ProfileId) -> bool {
        self.0.as_ref() == Some(id)
    }

    /// The question was answered or closed.
    pub(crate) fn end(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use x52::device::DeviceType;

    use super::*;

    #[test]
    fn a_pending_question_is_about_its_own_profile_only() {
        let mut pending = PendingSingle::default();
        let asked = ProfileId::default_for(DeviceType::X52Pro);
        let other = ProfileId::default_for(DeviceType::X52);
        assert!(!pending.is_about(&asked));
        assert!(pending.begin(&asked));
        assert!(pending.is_about(&asked));
        assert!(!pending.is_about(&other));
    }

    #[test]
    fn a_second_question_is_refused_until_the_first_ends() {
        let mut pending = PendingSingle::default();
        let asked = ProfileId::default_for(DeviceType::X52Pro);
        let other = ProfileId::default_for(DeviceType::X52);
        assert!(pending.begin(&asked));
        assert!(!pending.begin(&other));
        assert!(!pending.begin(&asked));
        assert!(pending.is_about(&asked));
        pending.end();
        assert!(!pending.is_about(&asked));
        assert!(pending.begin(&other));
    }

    #[test]
    fn a_pick_shows_its_mode_while_the_selector_stays() {
        let mut editing = EditingMode::default();
        editing.pick(Mode::Two, Some(Mode::One));
        assert_eq!(editing.shown(Some(Mode::One)), Mode::Two);
    }

    #[test]
    fn without_a_pick_the_selector_is_shown() {
        let editing = EditingMode::default();
        assert_eq!(editing.shown(Some(Mode::Three)), Mode::Three);
        // Mode 1 until the selector is known.
        assert_eq!(editing.shown(None), Mode::One);
    }

    #[test]
    fn the_selector_moving_takes_over() {
        let mut editing = EditingMode::default();
        editing.pick(Mode::Two, Some(Mode::One));
        // The application clears the pick when the selector reports a new mode.
        editing.clear();
        assert_eq!(editing.shown(Some(Mode::Three)), Mode::Three);
    }

    #[test]
    fn only_single_settings_drop_the_pick() {
        let mut editing = EditingMode::default();
        editing.pick(Mode::Three, Some(Mode::One));
        editing.follow_kind(ProfileKind::PerMode);
        assert_eq!(editing.shown(Some(Mode::One)), Mode::Three);
        editing.follow_kind(ProfileKind::Single);
        assert_eq!(editing.shown(Some(Mode::One)), Mode::One);
    }

    #[test]
    fn picking_the_selectors_mode_drops_the_pick() {
        let mut editing = EditingMode::default();
        editing.pick(Mode::Two, Some(Mode::One));
        editing.pick(Mode::One, Some(Mode::One));
        assert_eq!(editing, EditingMode::default());
        // Mode 1 is shown while the selector is unknown.
        editing.pick(Mode::One, None);
        assert_eq!(editing, EditingMode::default());
        editing.pick(Mode::Three, None);
        assert_eq!(editing.shown(None), Mode::Three);
    }

    #[test]
    fn with_the_selector_unknown_dropping_a_pick_shows_mode_1() {
        // Offline: pick 2, then 1. The badges and the editor both show mode 1, not nothing.
        let mut editing = EditingMode::default();
        editing.pick(Mode::Two, None);
        assert_eq!(editing.shown(None), Mode::Two);
        editing.pick(Mode::One, None);
        assert_eq!(editing.shown(None), Mode::One);
    }
}
