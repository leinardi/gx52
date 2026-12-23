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

use x52::device::DeviceType;

use super::*;
use crate::profile::editing::EditingMode;
use crate::profile::undo::SettingsUndo;

/// A per-mode profile's settings with the mode names `names`.
fn named(names: [Option<&str>; 3]) -> ModeSets {
    let mut sets = Profile::builtin_default(DeviceType::X52Pro)
        .settings
        .into_per_mode();
    for (mode, name) in Mode::ALL.into_iter().zip(names) {
        sets.for_mode_mut(mode).mode_name = name.map(str::to_owned);
    }
    sets
}

/// The mode names `names`.
fn names(names: [Option<&str>; 3]) -> ModeNames {
    ModeNames::of(&named(names))
}

fn profile() -> ProfileId {
    ProfileId::default_for(DeviceType::X52Pro)
}

#[test]
fn a_mode_is_written_with_its_name_where_it_has_one() {
    let sets = named([None, Some("Air-to-ground"), None]);
    let names = ModeNames::of(&sets);
    assert_eq!(names.caption(Mode::One), "Mode 1");
    assert_eq!(names.caption(Mode::Two), "2 · Air-to-ground");
    assert_eq!(names.full(Mode::Two), "Mode 2 · Air-to-ground");
    assert_eq!(names.full(Mode::Three), "Mode 3");
    assert!(names.any());
    assert!(!ModeNames::default().any());
}

#[test]
fn the_tray_names_the_mode_shown_of_a_per_mode_profile_only() {
    let mut profile = Profile::builtin_default(DeviceType::X52Pro);
    assert_eq!(in_tray(&profile, Mode::Two), None);
    profile.settings = named([None, Some("Air-to-ground"), None]);
    assert_eq!(
        in_tray(&profile, Mode::Two).as_deref(),
        Some("Air-to-ground")
    );
    assert_eq!(in_tray(&profile, Mode::Three).as_deref(), Some("Mode 3"));
}

#[test]
fn the_copy_menu_names_the_other_modes_as_typed() {
    let before = names([Some("Navigation"), None, None]);
    assert_eq!(
        copy_items(ProfileKind::PerMode, Mode::Two, &before),
        [
            (Mode::One, "_Copy Names From Mode 1 · Navigation".to_owned()),
            (Mode::Three, "_Copy Names From Mode 3".to_owned()),
        ]
    );
    // The menu is built again when these change: renaming mode 1 while mode 2 is shown does.
    let renamed = copy_items(
        ProfileKind::PerMode,
        Mode::Two,
        &names([Some("NAV_{mode}"), None, None]),
    );
    assert_eq!(renamed[0].1, "_Copy Names From Mode 1 · NAV__{mode}");
    assert_eq!(copy_items(ProfileKind::Single, Mode::One, &before), []);
}

#[test]
fn the_confirmation_says_which_names_go() {
    let ask = |modes| single_question("DCS {name}", &names(modes));
    assert_eq!(
        ask([None, None, None]),
        "“DCS {name}” will use mode 1’s settings in every mode. The settings of modes 2 and 3 will be removed."
    );
    assert_eq!(
        ask([None, None, Some("Landing")]),
        "“DCS {name}” will use mode 1’s settings in every mode. The settings of modes 2 and 3 will be removed, with their names."
    );
    assert_eq!(
        ask([Some("Navigation"), None, None]),
        "“DCS {name}” will use the settings of mode 1, “Navigation”, in every mode. The settings of modes 2 and 3 and all mode names will be removed."
    );
}

#[test]
fn a_line_shows_the_mode_name_in_every_mode() {
    let mut sets = named([Some("Navigation"), None, None]);
    sets.for_mode_mut(Mode::One).mfd_lines[1] = MfdLineSource::ModeName;
    assert_eq!(name_line(sets.for_mode(Mode::One)), Some(1));
    assert_eq!(name_line(sets.for_mode(Mode::Two)), None);
    assert!(others_lack_it(&sets, Mode::One, 1));

    let mut drafts = TextDrafts::default();
    let changed = show_everywhere(&profile(), &sets, 1, &mut drafts).expect("two modes change");
    assert!(!others_lack_it(&changed, Mode::One, 1));
    assert!(others_lack_it(&changed, Mode::One, 0));
    for mode in Mode::ALL {
        let mut expected = sets.for_mode(mode).clone();
        expected.mfd_lines[1] = MfdLineSource::ModeName;
        assert_eq!(*changed.for_mode(mode), expected, "only the line changes");
    }
    assert_eq!(show_everywhere(&profile(), &changed, 1, &mut drafts), None);
    assert_eq!(show_everywhere(&profile(), &changed, 9, &mut drafts), None);
}

#[test]
fn a_line_changed_in_the_mode_shown_only_leaves_the_others_alone() {
    let mut sets = named([None, None, None]);
    for mode in [Mode::One, Mode::Three] {
        sets.for_mode_mut(mode).mfd_lines[0] = MfdLineSource::ModeName;
    }
    // Mode 2 is the only one without it: switching its line changes no other mode.
    assert!(!others_lack_it(&sets, Mode::Two, 0));
    assert!(others_lack_it(&sets, Mode::One, 0));
    assert!(!others_lack_it(&sets, Mode::One, 9));
}

#[test]
fn a_single_profile_never_gets_a_mode_name_line() {
    let single = Profile::builtin_default(DeviceType::X52Pro).settings;
    assert!(!others_lack_it(&single, Mode::One, 0));
    let mut drafts = TextDrafts::default();
    assert_eq!(show_everywhere(&profile(), &single, 0, &mut drafts), None);
}

#[test]
fn the_text_a_line_had_comes_back_without_the_undo() {
    let mut sets = named([None, None, None]);
    sets.for_mode_mut(Mode::One).mfd_lines[2] = MfdLineSource::ModeName;
    sets.for_mode_mut(Mode::Two).mfd_lines[2] = MfdLineSource::Text("Landing".to_owned());
    let mut drafts = TextDrafts::default();
    let mut changed = show_everywhere(&profile(), &sets, 2, &mut drafts).expect("a change");

    let key = DraftKey {
        profile: profile(),
        set: SettingsSet::Mode(Mode::Two),
        line: 2,
    };
    let line = &mut changed.for_mode_mut(Mode::Two).mfd_lines[2];
    switch_source(line, LineSource::CustomText, &key, &mut drafts);
    assert_eq!(*line, MfdLineSource::Text("Landing".to_owned()));
}

#[test]
fn undoing_it_keeps_the_picked_mode() {
    let mut sets = named([None, None, None]);
    sets.for_mode_mut(Mode::Two).mfd_lines[0] = MfdLineSource::ModeName;
    let changed =
        show_everywhere(&profile(), &sets, 0, &mut TextDrafts::default()).expect("a change");
    let undo = SettingsUndo::new(profile(), sets.clone(), changed.clone());
    let restored = undo.restore(&changed).expect("nothing was edited");
    assert_eq!(restored, sets);
    let mut editing = EditingMode::default();
    editing.pick(Mode::Two, Some(Mode::One));
    editing.follow_kind(restored.kind());
    assert_eq!(editing.shown(Some(Mode::One)), Mode::Two);
}

#[test]
fn a_blank_name_is_no_name() {
    assert_eq!(from_typed("  "), None);
    assert_eq!(from_typed("Landing"), Some("Landing".to_owned()));
}
