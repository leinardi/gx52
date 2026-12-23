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

use x52::input::Mode;
use x52::state::Leds;

use super::*;
use crate::profile::tests::fixture;

fn input(key: &str) -> Input {
    Input::from_key(key).unwrap_or_else(|| panic!("no input {key}"))
}

fn text(text: &str) -> MfdLineSource {
    MfdLineSource::Text(text.to_owned())
}

fn readable(name: &str) -> (Profile, Vec<FieldProblem>) {
    match parse(&fixture(name), Schema::CURRENT) {
        Ok(Parsed::Readable {
            profile,
            problems,
            migrated_from: None,
        }) => (*profile, problems),
        other => panic!("{name}: {other:?}"),
    }
}

fn problem(key: &str, kind: ProblemKind) -> FieldProblem {
    FieldProblem {
        key: key.to_owned(),
        kind,
    }
}

fn keys(problems: &[FieldProblem]) -> Vec<&str> {
    problems
        .iter()
        .map(|problem| problem.key.as_str())
        .collect()
}

#[test]
fn the_profiles_md_example_reads_completely() {
    let (profile, problems) = readable("valid-x52-pro.toml");
    assert_eq!(problems, []);
    assert_eq!(profile.device_type, DeviceType::X52Pro);
    assert_eq!(profile.name, "Night flying");
    assert_eq!(profile.kind(), ProfileKind::Single);
    let settings = profile.settings_for(Mode::One);
    assert_eq!(settings.led_brightness.level(), 64);
    assert_eq!(settings.mfd_brightness.level(), 32);
    assert_eq!(profile.date_format, DateFormat::DdMmYy);
    assert_eq!(settings.leds.colour(BiColourLed::ButtonD), LedColour::Red);
    assert_eq!(settings.leds.colour(BiColourLed::T1T2), LedColour::Amber);
    assert_eq!(settings.leds.colour(BiColourLed::ButtonI), LedColour::Off);
    assert!(settings.leds.is_on(SingleColourLed::Fire));
    assert_eq!(
        settings.mfd_lines,
        [
            text("GX52"),
            MfdLineSource::LastButton,
            MfdLineSource::ProfileName
        ]
    );
    assert_eq!(profile.clock1.source, Clock1Source::Local);
    assert_eq!(
        profile.clock2.source,
        ZoneSpec::Iana(IanaZone::new("Europe/Rome").unwrap())
    );
    assert_eq!(
        profile.clock3.source,
        ZoneSpec::Fixed(FixedOffset::new(345).unwrap())
    );
    assert!(!profile.clock3.h24);
}

#[test]
fn an_x52_profile_reads_without_leds_shift_or_blink() {
    let (profile, problems) = readable("valid-x52.toml");
    assert_eq!(problems, []);
    assert_eq!(profile.device_type, DeviceType::X52);
    assert_eq!(profile.clock1.source, Clock1Source::Utc);
    assert_eq!(profile.settings_for(Mode::One).mfd_brightness.level(), 0);
}

#[test]
fn the_per_mode_example_reads_one_set_per_mode() {
    let (profile, problems) = readable("valid-x52-pro-per-mode.toml");
    assert_eq!(problems, []);
    assert_eq!(profile.name, "DCS World");
    assert_eq!(profile.kind(), ProfileKind::PerMode);
    let levels = Mode::ALL.map(|mode| profile.settings_for(mode).led_brightness.level());
    assert_eq!(levels, [64, 96, 128]);
    let button_a =
        Mode::ALL.map(|mode| profile.settings_for(mode).leds.colour(BiColourLed::ButtonA));
    assert_eq!(
        button_a,
        [LedColour::Green, LedColour::Red, LedColour::Amber]
    );
    assert_eq!(
        profile.settings_for(Mode::Two).mfd_lines,
        [
            MfdLineSource::LastButton,
            MfdLineSource::Empty,
            text("Ready")
        ]
    );
    assert_eq!(
        profile.settings_for(Mode::Three).mfd_lines,
        [const { MfdLineSource::Empty }; MFD_LINES]
    );
}

#[test]
fn writing_gives_the_layout_of_profiles_md() {
    for name in [
        "valid-x52-pro.toml",
        "valid-x52-pro-per-mode.toml",
        "valid-x52.toml",
        "names-x52-pro-per-mode.toml",
        "mode-names-x52-pro.toml",
    ] {
        let (profile, _) = readable(name);
        assert_eq!(
            write(&profile),
            String::from_utf8(fixture(name)).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn written_profiles_read_back_unchanged() {
    let mut odd = Profile::builtin(DeviceType::X52Pro, "\"Quoted\" \\ 'name' — 飛行".to_owned());
    let mut settings = ModeSettings::builtin(DeviceType::X52Pro);
    settings.mfd_lines = [text("a\"b"), text("\\"), text("ÄÖÜ")];
    settings.leds = Leds::uniform(LedColour::Amber, false);
    settings.names = BTreeMap::from([
        (input("e"), "\"E\" \\ 'x'".to_owned()),
        (input("pov_1_left"), "ÄÖÜ".to_owned()),
        (input("select"), " padded ".to_owned()),
    ]);
    odd.settings = ModeSets::Single(settings.clone());
    odd.clock2.source = ZoneSpec::Iana(IanaZone::new("America/Santiago").unwrap());
    let mut per_mode = odd.clone();
    let mut mode_3 = settings.clone();
    mode_3.mfd_lines = [
        MfdLineSource::Empty,
        MfdLineSource::LastButton,
        MfdLineSource::ProfileName,
    ];
    mode_3.shift = true;
    mode_3.mode_name = Some("\"Ä\" \\ 'x'".to_owned());
    let mut mode_2 = ModeSettings::builtin(DeviceType::X52Pro);
    mode_2.mfd_lines[1] = MfdLineSource::ModeName;
    per_mode.settings = ModeSets::PerMode(Box::new([settings, mode_2, mode_3]));
    let mut x52_per_mode = Profile::builtin_default(DeviceType::X52);
    x52_per_mode.settings = x52_per_mode.settings.into_per_mode();
    for profile in [
        Profile::builtin_default(DeviceType::X52Pro),
        Profile::builtin_default(DeviceType::X52),
        odd,
        per_mode,
        x52_per_mode,
    ] {
        let written = write(&profile);
        match parse(written.as_bytes(), Schema::CURRENT) {
            Ok(Parsed::Readable {
                profile: read,
                problems,
                migrated_from: None,
            }) => {
                assert_eq!(problems, [], "{written}");
                assert_eq!(*read, profile, "{written}");
            }
            other => panic!("{written}: {other:?}"),
        }
    }
}

#[test]
fn documents_that_are_not_profiles_are_refused() {
    let cases = [
        ("not-utf8.bin", ParseError::NotUtf8),
        (
            "missing-schema-version.toml",
            ParseError::MissingSchemaVersion,
        ),
        (
            "wrong-schema-version.toml",
            ParseError::WrongSchemaVersion("\"one\"".to_owned()),
        ),
        (
            "zero-schema-version.toml",
            ParseError::WrongSchemaVersion("0".to_owned()),
        ),
        ("missing-device-type.toml", ParseError::MissingDeviceType),
        (
            "unknown-device-type.toml",
            ParseError::UnknownDeviceType("x56".to_owned()),
        ),
    ];
    for (name, expected) in cases {
        assert_eq!(
            parse(&fixture(name), Schema::CURRENT),
            Err(expected),
            "{name}"
        );
    }
    assert!(matches!(
        parse(&fixture("malformed.txt"), Schema::CURRENT),
        Err(ParseError::Malformed(_))
    ));
}

#[test]
fn out_of_range_fields_get_the_builtin_value() {
    let (profile, problems) = readable("out-of-range.toml");
    let builtin = Profile::builtin(DeviceType::X52Pro, fallback_name());
    assert_eq!(
        keys(&problems),
        [
            "name",
            "clock_3.source",
            "settings.led_brightness",
            "settings.mfd_brightness",
            "settings.mfd.lines[1].text",
        ]
    );
    assert_eq!(
        problems[0],
        problem("name", ProblemKind::Name(NameProblem::Empty))
    );
    assert_eq!(
        problems[3],
        problem("settings.mfd_brightness", ProblemKind::Missing)
    );
    assert_eq!(profile.name, builtin.name);
    let settings = profile.settings_for(Mode::One);
    let builtin_settings = builtin.settings_for(Mode::One);
    assert_eq!(settings.led_brightness, builtin_settings.led_brightness);
    assert_eq!(settings.mfd_brightness, builtin_settings.mfd_brightness);
    assert_eq!(
        settings.mfd_lines,
        [text("GX52"), MfdLineSource::Empty, text("Night flying")]
    );
    assert_eq!(profile.clock3.source, builtin.clock3.source);
    // The rest of the profile loads.
    assert_eq!(
        profile.clock2.source,
        ZoneSpec::Iana(IanaZone::new("Europe/Rome").unwrap())
    );
    assert_eq!(settings.leds.colour(BiColourLed::ButtonD), LedColour::Red);
}

#[test]
fn an_mfd_without_three_lines_gets_the_builtin_lines() {
    let (profile, problems) = readable("two-mfd-lines.toml");
    assert_eq!(keys(&problems), ["settings.mfd.lines"]);
    assert_eq!(
        profile.settings_for(Mode::One).mfd_lines,
        ModeSettings::builtin(DeviceType::X52Pro).mfd_lines
    );
}

#[test]
fn unknown_values_get_the_builtin_value() {
    let (profile, problems) = readable("unknown-values.toml");
    let builtin = Profile::builtin(DeviceType::X52Pro, fallback_name());
    assert_eq!(
        keys(&problems),
        [
            "date_format",
            "clock_1.source",
            "clock_2.source",
            "clock_3.source",
            "settings.leds.a",
        ]
    );
    assert!(
        problems
            .iter()
            .all(|problem| matches!(problem.kind, ProblemKind::UnknownValue(_)))
    );
    assert_eq!(profile.date_format, builtin.date_format);
    assert_eq!(
        profile
            .settings_for(Mode::One)
            .leds
            .colour(BiColourLed::ButtonA),
        LedColour::Green
    );
    assert_eq!(profile.clock1.source, builtin.clock1.source);
    assert_eq!(profile.clock2.source, builtin.clock2.source);
    assert_eq!(profile.clock3.source, builtin.clock3.source);
    assert_eq!(profile.name, "Night flying");
}

#[test]
fn unknown_keys_and_keys_of_the_other_type_are_ignored_and_reported() {
    let (profile, problems) = readable("unknown-keys-x52.toml");
    assert_eq!(
        problems,
        [
            problem("colour_scheme", ProblemKind::UnknownKey),
            problem("settings.shift", ProblemKind::NotForDeviceType),
            problem("settings.blink", ProblemKind::NotForDeviceType),
            problem("settings.leds", ProblemKind::NotForDeviceType),
            problem("settings.mfd.scroll", ProblemKind::UnknownKey),
        ]
    );
    assert!(!profile.settings_for(Mode::One).shift);
    assert_eq!(profile.name, "Plain");
}

#[test]
fn an_unknown_kind_is_read_as_single() {
    let (profile, problems) = readable("unknown-kind.toml");
    assert_eq!(
        problems,
        [problem(
            "kind",
            ProblemKind::UnknownValue("\"triple\"".to_owned())
        )]
    );
    assert_eq!(profile.kind(), ProfileKind::Single);
    assert_eq!(profile.settings_for(Mode::One).led_brightness.level(), 64);
}

#[test]
fn a_missing_kind_is_read_as_single() {
    let contents = String::from_utf8(fixture("valid-x52-pro.toml"))
        .unwrap()
        .replace("kind = \"single\"\n", "");
    let Ok(Parsed::Readable {
        profile, problems, ..
    }) = parse(contents.as_bytes(), Schema::CURRENT)
    else {
        panic!("{contents}");
    };
    assert_eq!(problems, [problem("kind", ProblemKind::Missing)]);
    assert_eq!(profile.kind(), ProfileKind::Single);
    assert_eq!(profile.settings_for(Mode::One).led_brightness.level(), 64);
}

#[test]
fn a_missing_mode_table_gets_the_builtin_settings() {
    let (profile, problems) = readable("missing-mode-table.toml");
    assert_eq!(problems, [problem("mode_2", ProblemKind::Missing)]);
    assert_eq!(profile.kind(), ProfileKind::PerMode);
    assert_eq!(
        profile.settings_for(Mode::Two),
        &ModeSettings::builtin(DeviceType::X52Pro)
    );
    assert_eq!(
        profile.settings_for(Mode::Three).led_brightness.level(),
        128
    );
    assert_eq!(profile.settings_for(Mode::One).led_brightness.level(), 64);
}

#[test]
fn tables_of_the_other_kind_are_ignored_and_reported() {
    let (profile, problems) = readable("other-kind-tables.toml");
    assert_eq!(problems, [problem("mode_2", ProblemKind::UnknownKey)]);
    assert_eq!(profile.kind(), ProfileKind::Single);
    assert_eq!(profile.settings_for(Mode::Two).led_brightness.level(), 64);

    let per_mode = String::from_utf8(fixture("valid-x52-pro-per-mode.toml")).unwrap()
        + "\n[settings]\nled_brightness = 1\n";
    let Ok(Parsed::Readable { problems, .. }) = parse(per_mode.as_bytes(), Schema::CURRENT) else {
        panic!("{per_mode}");
    };
    assert_eq!(problems, [problem("settings", ProblemKind::UnknownKey)]);
}

#[test]
fn an_unknown_line_source_gives_an_empty_line() {
    let (profile, problems) = readable("unknown-line-source.toml");
    assert_eq!(
        problems,
        [
            problem(
                "settings.mfd.lines[1].source",
                ProblemKind::UnknownValue("\"mode\"".to_owned())
            ),
            problem("settings.mfd.lines[2].text", ProblemKind::UnknownKey),
        ]
    );
    assert_eq!(
        profile.settings_for(Mode::One).mfd_lines,
        [
            text("GX52"),
            MfdLineSource::Empty,
            MfdLineSource::LastButton
        ]
    );
}

#[test]
fn text_lines_are_checked_on_the_converted_bytes() {
    let (profile, problems) = readable("line-text-too-long.toml");
    assert_eq!(keys(&problems), ["settings.mfd.lines[1].text"]);
    assert!(matches!(problems[0].kind, ProblemKind::OutOfRange(_)));
    assert_eq!(
        profile.settings_for(Mode::One).mfd_lines,
        [
            text("ABCDEFGHIJKLMNOP"),
            MfdLineSource::Empty,
            text("ÄÖÜäöüéèêëàâçñ¿¡")
        ]
    );
}

#[test]
fn text_lines_are_checked_on_the_characters_as_typed() {
    // One letter and 64 combining marks: one byte on the MFD, but 65 characters as typed.
    let marks = format!("e{}", "\u{301}".repeat(64));
    let file = String::from_utf8(fixture("valid-x52-pro.toml"))
        .unwrap()
        .replace("text = \"GX52\"", &format!("text = \"{marks}\""));
    let Ok(Parsed::Readable {
        profile, problems, ..
    }) = parse(file.as_bytes(), Schema::CURRENT)
    else {
        panic!("{file}");
    };
    assert_eq!(keys(&problems), ["settings.mfd.lines[0].text"]);
    assert!(matches!(problems[0].kind, ProblemKind::OutOfRange(_)));
    assert_eq!(
        profile.settings_for(Mode::One).mfd_lines[0],
        MfdLineSource::Empty
    );
}

#[test]
fn the_largest_profile_stays_within_the_file_limit() {
    // Every character of the name and of all nine lines the widest UTF-8 can make: a four-byte
    // combining mark after one letter still fits a line's 16 bytes.
    let widest_line = format!(
        "e{}",
        "\u{1d167}".repeat(crate::profile::MFD_TEXT_MAX_CHARS - 1)
    );
    assert!(crate::profile::line_text(&widest_line).is_ok());
    let mut profile = Profile::builtin(
        DeviceType::X52Pro,
        "\u{1d11e}".repeat(crate::profile::name::MAX_CHARS),
    );
    let mut settings = ModeSettings::builtin(DeviceType::X52Pro);
    settings.mfd_lines = [text(&widest_line), text(&widest_line), text(&widest_line)];
    assert!(crate::profile::name_text(&widest_line).is_ok());
    settings.names = InputMap::for_device(DeviceType::X52Pro)
        .nameable()
        .map(|control| (control, widest_line.clone()))
        .collect();
    assert_eq!(settings.names.len(), 40);
    settings.mode_name = Some(widest_line);
    profile.settings = ModeSets::PerMode(Box::new([settings.clone(), settings.clone(), settings]));
    let written = write(&profile);
    assert!(
        written.len() < usize::try_from(crate::profile::files::PROFILE_LIMIT).unwrap(),
        "{} bytes",
        written.len()
    );
    let Ok(Parsed::Readable {
        profile: read,
        problems,
        ..
    }) = parse(written.as_bytes(), Schema::CURRENT)
    else {
        panic!("{written}");
    };
    assert_eq!(problems, []);
    assert_eq!(*read, profile);
}

#[test]
fn a_text_line_without_text_gives_an_empty_line() {
    let (profile, problems) = readable("line-text-missing.toml");
    assert_eq!(
        problems,
        [
            problem("settings.mfd.lines[0].text", ProblemKind::Missing),
            problem(
                "settings.mfd.lines[1]",
                ProblemKind::WrongType {
                    expected: "a table"
                }
            ),
        ]
    );
    assert_eq!(
        profile.settings_for(Mode::One).mfd_lines,
        [const { MfdLineSource::Empty }; MFD_LINES]
    );
}

#[test]
fn a_newer_schema_is_only_listed() {
    assert_eq!(
        parse(&fixture("newer-schema.toml"), Schema::CURRENT),
        Ok(Parsed::Newer {
            version: 99,
            device_type: DeviceType::X52Pro,
            name: Some("Night flying".to_owned()),
        })
    );
}

#[test]
fn an_older_schema_is_migrated_in_memory() {
    for (old, version, current) in [
        ("valid-x52-pro-v1.toml", 1, "valid-x52-pro.toml"),
        ("valid-x52-pro-v2.toml", 2, "valid-x52-pro.toml"),
        (
            "names-x52-pro-per-mode-v2.toml",
            2,
            "names-x52-pro-per-mode.toml",
        ),
    ] {
        match parse(&fixture(old), Schema::CURRENT) {
            Ok(Parsed::Readable {
                profile,
                problems,
                migrated_from,
            }) => {
                assert_eq!(migrated_from, Some(version), "{old}");
                assert_eq!(problems, [], "{old}");
                assert_eq!(*profile, readable(current).0, "{old}");
            }
            other => panic!("{old}: {other:?}"),
        }
    }
}

#[test]
fn mode_names_are_read_per_mode() {
    let (profile, problems) = readable("mode-names-x52-pro.toml");
    assert_eq!(problems, []);
    assert_eq!(
        Mode::ALL.map(|mode| profile.settings_for(mode).mode_name.clone()),
        [
            Some("Navigation".to_owned()),
            Some("Air-to-ground".to_owned()),
            None
        ]
    );
    assert_eq!(
        profile.settings_for(Mode::One).mfd_lines[2],
        MfdLineSource::ModeName
    );
}

/// The problems and the profile of `text`, whatever its version.
fn read_text(text: &str) -> (Profile, Vec<FieldProblem>) {
    match parse(text.as_bytes(), Schema::CURRENT) {
        Ok(Parsed::Readable {
            profile, problems, ..
        }) => (*profile, problems),
        other => panic!("{text}: {other:?}"),
    }
}

#[test]
fn mode_names_in_an_older_file_are_unknown() {
    let current = String::from_utf8(fixture("mode-names-x52-pro.toml")).unwrap();
    for version in [1, 2] {
        let old = current.replace("schema_version = 3", &format!("schema_version = {version}"));
        let (profile, problems) = read_text(&old);
        assert_eq!(
            problems,
            [
                problem("mode_1.name", ProblemKind::UnknownKey),
                problem(
                    "mode_1.mfd.lines[2].source",
                    ProblemKind::UnknownValue("\"mode_name\"".to_owned())
                ),
                problem("mode_2.name", ProblemKind::UnknownKey),
                problem(
                    "mode_2.mfd.lines[1].source",
                    ProblemKind::UnknownValue("\"mode_name\"".to_owned())
                ),
            ],
            "version {version}"
        );
        for mode in Mode::ALL {
            let settings = profile.settings_for(mode);
            assert_eq!(settings.mode_name, None);
            assert!(!settings.mfd_lines.contains(&MfdLineSource::ModeName));
        }
    }
}

#[test]
fn a_single_profile_has_no_mode_name() {
    let single = String::from_utf8(fixture("valid-x52-pro.toml")).unwrap();
    let named = single
        .replace("[settings]\n", "[settings]\nname = \"Navigation\"\n")
        .replace("\"last_button\"", "\"mode_name\"");
    let (profile, problems) = read_text(&named);
    assert_eq!(
        problems[0],
        problem("settings.name", ProblemKind::UnknownKey)
    );
    assert!(
        problems[1..]
            .iter()
            .all(|problem| problem.kind == ProblemKind::UnknownValue("\"mode_name\"".to_owned()))
    );
    assert!(problems.len() > 1, "{problems:?}");
    assert_eq!(profile.settings_for(Mode::One).mode_name, None);
}

#[test]
fn a_mode_name_that_cannot_be_used_is_left_out() {
    let current = String::from_utf8(fixture("mode-names-x52-pro.toml")).unwrap();
    for (value, reported) in [
        ("\"17 characters lon\"", true),
        // A tab, escaped as TOML wants it.
        ("\"a\\tb\"", true),
        ("7", true),
        ("\"  \"", false),
    ] {
        let (profile, problems) = read_text(&current.replace("\"Navigation\"", value));
        assert_eq!(profile.settings_for(Mode::One).mode_name, None, "{value}");
        let expected: &[&str] = if reported { &["mode_1.name"] } else { &[] };
        assert_eq!(keys(&problems), expected, "{value}");
    }
}

#[test]
fn names_in_a_version_1_file_are_unknown() {
    match parse(&fixture("names-in-v1.toml"), Schema::CURRENT) {
        Ok(Parsed::Readable {
            profile,
            problems,
            migrated_from,
        }) => {
            assert_eq!(migrated_from, Some(1));
            assert_eq!(
                problems,
                [problem("settings.names", ProblemKind::UnknownKey)]
            );
            assert!(profile.settings_for(Mode::One).names.is_empty());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn names_are_read_per_mode() {
    let (profile, problems) = readable("names-x52-pro-per-mode.toml");
    assert_eq!(problems, []);
    assert_eq!(
        profile.settings_for(Mode::One).names,
        BTreeMap::from([
            (input("e"), "Emerg. Lights".to_owned()),
            (input("throttle_hat_left"), "Gear".to_owned()),
            (input("pov_1_up"), "Pips: SYS".to_owned()),
        ])
    );
    assert_eq!(
        profile.settings_for(Mode::Two).names,
        BTreeMap::from([
            (input("e"), "Eject".to_owned()),
            (input("page_up"), "Zoom in".to_owned()),
        ])
    );
    assert!(profile.settings_for(Mode::Three).names.is_empty());
}

#[test]
fn names_that_cannot_be_used_are_reported_and_left_out() {
    let (profile, problems) = readable("names-problems-x52.toml");
    assert_eq!(
        profile.settings_for(Mode::One).names,
        BTreeMap::from([(input("a"), "Weapons".to_owned())]),
        "the blank name is no name, the others keep their built-in names"
    );
    assert_eq!(
        keys(&problems),
        [
            "settings.names.b",
            "settings.names.d",
            "settings.names.e",
            "settings.names.page_up",
            "settings.names.warp_drive",
        ]
    );
    assert_eq!(
        problems[0].kind,
        ProblemKind::WrongType {
            expected: "a string"
        }
    );
    assert_eq!(
        problems[1].kind,
        ProblemKind::OutOfRange("the name has a control character".to_owned())
    );
    assert!(
        matches!(problems[2].kind, ProblemKind::OutOfRange(_)),
        "{:?}",
        problems[2]
    );
    assert_eq!(problems[3].kind, ProblemKind::NotForDeviceType);
    assert_eq!(problems[4].kind, ProblemKind::UnknownKey);
}

#[test]
fn names_that_are_not_a_table_are_reported() {
    let file = String::from_utf8(fixture("valid-x52.toml"))
        .unwrap()
        .replace("[settings]\n", "[settings]\nnames = \"E\"\n");
    let Ok(Parsed::Readable {
        profile, problems, ..
    }) = parse(file.as_bytes(), Schema::CURRENT)
    else {
        panic!("{file}");
    };
    assert_eq!(
        problems,
        [problem(
            "settings.names",
            ProblemKind::WrongType {
                expected: "a table"
            }
        )]
    );
    assert!(profile.settings_for(Mode::One).names.is_empty());
}

#[test]
fn problems_have_a_message_for_the_user() {
    let (_, problems) = readable("out-of-range.toml");
    let messages: Vec<String> = problems.iter().map(FieldProblem::message).collect();
    assert_eq!(
        messages[0],
        "The name is empty or too long; a default name is used"
    );
    assert_eq!(
        messages[1],
        "clock_3.source is out of range; the default is used"
    );
    assert_eq!(
        messages[3],
        "settings.mfd_brightness is missing; the default is used"
    );
}

#[test]
fn a_damaged_file_names_its_device_type_when_it_is_toml() {
    for (name, expected) in [
        ("missing-schema-version.toml", Some(DeviceType::X52Pro)),
        ("wrong-schema-version.toml", Some(DeviceType::X52Pro)),
        ("valid-x52.toml", Some(DeviceType::X52)),
        ("malformed.txt", None),
        ("not-utf8.bin", None),
        ("missing-device-type.toml", None),
        ("unknown-device-type.toml", None),
    ] {
        assert_eq!(sniff_device_type(&fixture(name)), expected, "{name}");
    }
}
