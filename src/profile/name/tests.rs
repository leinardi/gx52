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
use x52::input::Mode;

use super::*;
use crate::profile::{LiveValues, MfdLineSource, Profile, schema};

fn chars(count: usize) -> String {
    "x".repeat(count)
}

#[test]
fn names_are_trimmed_and_limited_to_64_characters() {
    assert_eq!(normalise("  Night flying "), Ok("Night flying".to_owned()));
    assert_eq!(normalise(""), Err(NameProblem::Empty));
    assert_eq!(normalise(" \t "), Err(NameProblem::Empty));
    assert_eq!(normalise(&chars(64)), Ok(chars(64)));
    assert_eq!(normalise(&chars(65)), Err(NameProblem::TooLong(65)));
    // Characters, not bytes: 64 two-byte characters are allowed.
    assert_eq!(normalise(&"é".repeat(64)), Ok("é".repeat(64)));
}

#[test]
fn truncate_cuts_long_names_and_rejects_empty_ones() {
    assert_eq!(truncate(&chars(80)), Some(chars(64)));
    assert_eq!(truncate("  a  "), Some("a".to_owned()));
    assert_eq!(truncate("   "), None);
    assert_eq!(
        truncate(&"日本".repeat(40)).map(|name| name.chars().count()),
        Some(64)
    );
}

#[test]
fn a_free_name_is_kept() {
    assert_eq!(unique("Default", |_| false), "Default");
}

#[test]
fn a_taken_name_gets_the_first_free_counter() {
    let taken = ["Default", "Default (2)", "Default (3)"];
    assert_eq!(
        unique("Default", |name| taken.contains(&name)),
        "Default (4)"
    );
}

#[test]
fn a_suffixed_64_character_name_stays_within_the_limit() {
    let base = chars(64);
    let second = unique(&base, |name| name == base);
    assert_eq!(second, format!("{} (2)", chars(60)));
    assert_eq!(second.chars().count(), MAX_CHARS);
    assert_eq!(normalise(&second), Ok(second.clone()));
}

#[test]
fn a_multi_digit_counter_shortens_the_base_further() {
    let base = chars(64);
    let taken = |name: &str| name == base || name.ends_with(')') && !name.ends_with("(10)");
    let tenth = unique(&base, taken);
    assert_eq!(tenth, format!("{} (10)", chars(59)));
    assert_eq!(normalise(&tenth), Ok(tenth.clone()));
}

#[test]
fn multi_byte_names_are_cut_on_character_boundaries() {
    let base = "飛".repeat(64);
    let second = unique(&base, |name| name == base);
    assert_eq!(second, format!("{} (2)", "飛".repeat(60)));
    assert_eq!(normalise(&second), Ok(second.clone()));
}

#[test]
fn a_cut_never_leaves_a_space_before_the_suffix() {
    let base = format!("{} {}", chars(59), chars(4));
    let second = unique(&base, |name| name == base);
    assert_eq!(second, format!("{} (2)", chars(59)));
}

/// The names the app generates, in Chinese.
fn chinese() -> [(String, &'static str); 3] {
    [
        ("默认".to_owned(), "Default"),
        ("新配置".to_owned(), "New profile"),
        ("未命名配置".to_owned(), "Unnamed profile"),
    ]
}

#[test]
fn the_mfd_shows_a_generated_name_it_has_no_letters_for_in_english() {
    assert_eq!(for_mfd("默认", &chinese()), "Default");
    assert_eq!(for_mfd("新配置 (2)", &chinese()), "New profile (2)");
}

#[test]
fn a_generated_name_keeps_its_whole_suffix_on_the_mfd() {
    let shown = ["(2)", "(3)", "(10)"].map(|counter| {
        let name = for_mfd(&format!("未命名配置 {counter}"), &chinese());
        assert_eq!(MfdText::fit(&name).preview(), name, "it fits a line");
        name
    });
    assert_eq!(
        shown,
        ["Unnamed prof (2)", "Unnamed prof (3)", "Unnamed pro (10)"]
    );
}

#[test]
fn a_generated_name_shortened_for_its_suffix_is_still_generated() {
    let long = "Ж".repeat(MAX_CHARS);
    let generated = [(long.clone(), "New profile")];
    let second = unique(&long, |name| name == long);
    assert!(!second.starts_with(&long));
    assert_eq!(for_mfd(&second, &generated), "New profile (2)");
}

#[test]
fn a_translation_that_ends_like_a_suffix_is_matched_whole() {
    let generated = [("配置 (2)".to_owned(), "New profile")];
    assert_eq!(for_mfd("配置 (2)", &generated), "New profile");
    assert_eq!(for_mfd("配置 (2) (3)", &generated), "New profile (3)");
    assert_eq!(for_mfd("配置", &generated), "配置");
}

#[test]
fn a_name_the_user_gave_is_shown_as_it_is() {
    for name in [
        "夜间飞行",
        "默认飞行",
        "默认 (1)",
        "默认 (02)",
        "默认 (x)",
        "Night flying",
    ] {
        assert_eq!(for_mfd(name, &chinese()), name);
    }
    // The name alone does not say who wrote it: one typed like a generated name counts as one.
    assert_eq!(for_mfd("默认", &chinese()), "Default");
}

#[test]
fn a_generated_name_the_mfd_can_show_stays_translated() {
    let italian = [("Predefinito".to_owned(), "Default")];
    assert_eq!(for_mfd("Predefinito", &italian), "Predefinito");
    let french = [("Par défaut".to_owned(), "Default")];
    assert_eq!(for_mfd("Par défaut (2)", &french), "Par défaut (2)");
}

#[test]
fn an_untranslated_name_is_cut_to_a_line() {
    assert_eq!(mfd_text("Unnamed profile").preview(), "Unnamed profile");
    assert_eq!(
        mfd_text("A name of twenty-one!").preview(),
        "A name of twenty"
    );
}

#[test]
fn showing_a_generated_name_in_english_leaves_the_saved_profile_alone() {
    let mut profile = Profile::builtin(DeviceType::X52Pro, "默认 (2)".to_owned());
    profile.settings.for_mode_mut(Mode::One).mfd_lines[0] = MfdLineSource::ProfileName;
    let saved = schema::write(&profile);

    assert_eq!(for_mfd(&profile.name, &chinese()), "Default (2)");
    let state = profile.to_device_state(Mode::One, &LiveValues::default());
    assert_ne!(state.mfd_lines[0], MfdText::EMPTY);

    let after = schema::write(&profile);
    assert_eq!(after.as_bytes(), saved.as_bytes());
    assert!(after.contains("name = \"默认 (2)\""), "{after}");
}
