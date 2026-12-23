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

//! The text budget, the preview, the line sources and the drafts of the MFD editor.

use jiff::tz;
use x52::charset::MfdText;
use x52::clock::{Clock1Source, DateFormat, FixedOffset, ZoneSource};

use super::*;

const FULL: &str = "ABCDEFGHIJKLMNOP";

/// The line `inserted` typed at `at` (a character offset) of `text` makes.
fn typed(text: &str, at: usize, inserted: &str) -> String {
    let split = text
        .char_indices()
        .nth(at)
        .map_or(text.len(), |(index, _)| index);
    let (before, after) = text.split_at(split);
    format!(
        "{before}{}{after}",
        accepted_insert(before, inserted, after)
    )
}

#[test]
fn a_full_line_accepts_nothing_and_keeps_its_text() {
    for at in [0, 8, 16] {
        assert_eq!(typed(FULL, at, "X"), FULL, "typed at {at}");
    }
}

#[test]
fn typing_fills_the_line_and_stops_at_16() {
    assert_eq!(typed("ABC", 3, "D"), "ABCD");
    assert_eq!(typed("ABCDEFGHIJKLMNO", 15, "P"), FULL);
    assert_eq!(typed("ABCDEFGHIJKLMNO", 0, "x"), "xABCDEFGHIJKLMNO");
}

#[test]
fn a_paste_is_cut_to_the_room_left() {
    assert_eq!(typed("ABCDEFGHIJKL", 12, "1234567890"), "ABCDEFGHIJKL1234");
    assert_eq!(typed("ABCDEFGHIJKL", 4, "1234567890"), "ABCD1234EFGHIJKL");
    // Characters without a glyph still take one byte each.
    assert_eq!(typed("", 0, "€€€€€€€€€€€€€€€€€€"), "€".repeat(16));
}

#[test]
fn a_selection_replaced_by_longer_text_keeps_the_rest() {
    // "EFGH" selected in a full line and deleted: GTK then inserts the replacement.
    let before = "ABCD";
    let after = "IJKLMNOP";
    assert_eq!(accepted_insert(before, "123456", after), "1234");
}

#[test]
fn a_combining_accent_is_accepted_on_a_full_line() {
    // e followed by a combining acute composes to é, one byte: the line stays at 16.
    let line = "ABCDEFGHIJKLMNOe";
    assert_eq!(accepted_insert(line, "\u{301}", ""), "\u{301}");
    assert_eq!(charset::encode(&typed(line, 16, "\u{301}")).len(), 16);
}

#[test]
fn a_character_that_composes_with_the_text_after_it_is_accepted() {
    // A Hangul vowel jamo has no glyph and takes a byte; a leading consonant typed before it
    // composes with it into one syllable, so the line stays at 16.
    let line = format!("\u{1161}{}", &FULL[1..]);
    assert_eq!(charset::encode(&line).len(), 16);
    assert_eq!(accepted_insert("", "\u{1100}", &line), "\u{1100}");
    assert_eq!(accepted_insert("", "x", &line), "");
}

#[test]
fn combining_marks_stop_at_the_character_limit() {
    // Marks take no byte on the MFD: only the character limit stops them.
    let marks = "\u{301}".repeat(4096);
    let accepted = accepted_insert("e", &marks, "");
    assert_eq!(accepted.chars().count(), MFD_TEXT_MAX_CHARS - 1);
    assert!(crate::profile::line_text(&format!("e{accepted}")).is_ok());
    // A line already at the limit takes nothing more, wherever the insertion point is.
    let full = format!("e{}", "\u{301}".repeat(MFD_TEXT_MAX_CHARS - 1));
    assert_eq!(accepted_insert(&full, "\u{301}", ""), "");
    assert_eq!(accepted_insert("", "x", &full), "");
}

#[test]
fn a_huge_paste_is_cut_without_converting_it_whole() {
    let paste = "A".repeat(1 << 20);
    assert_eq!(accepted_insert("", &paste, ""), "A".repeat(16));
}

#[test]
fn text_info_counts_converted_bytes_and_lists_substitutions() {
    let info = TextInfo::of("Éjszakai repülő €");
    assert_eq!(info.count, 17);
    assert_eq!(info.substitutions, "ő → o, € → ?");
    let info = TextInfo::of("e\u{301}");
    assert_eq!(info.count, 1);
    assert_eq!(info.counter(), "1/16");
    assert_eq!(info.counter_label(), "1 of 16 characters");
    assert_eq!(info.substitutions, "");
}

#[test]
fn sources_round_trip_in_combo_order() {
    let labels = |kind| {
        LineSource::for_kind(kind)
            .iter()
            .map(|source| source.label())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(ProfileKind::Single),
        ["Custom text", "Profile name", "Last button", "Empty"]
    );
    assert_eq!(
        labels(ProfileKind::PerMode),
        [
            "Custom text",
            "Profile name",
            "Last button",
            "Mode name",
            "Empty"
        ]
    );
    for kind in [ProfileKind::Single, ProfileKind::PerMode] {
        for source in LineSource::for_kind(kind) {
            let line = source.to_line(|| "GX52".to_owned());
            assert_eq!(LineSource::of(&line), *source);
            let position = source.position(kind).expect("a listed source");
            assert_eq!(LineSource::at(kind, position), Some(*source), "{kind:?}");
        }
    }
    assert_eq!(
        LineSource::CustomText.to_line(|| "Fire".to_owned()),
        MfdLineSource::Text("Fire".to_owned())
    );
}

#[test]
fn a_position_belongs_to_the_list_of_its_kind() {
    // "Empty" moves when the profile gets per-mode: the same position is another source there.
    let position = LineSource::Empty.position(ProfileKind::Single);
    assert_eq!(position, Some(3));
    assert_eq!(
        LineSource::at(ProfileKind::PerMode, 3),
        Some(LineSource::ModeName)
    );
    assert_eq!(LineSource::Empty.position(ProfileKind::PerMode), Some(4));
    assert_eq!(LineSource::at(ProfileKind::Single, 4), None);
    assert_eq!(LineSource::ModeName.position(ProfileKind::Single), None);
}

/// 2026-11-09 at 12:45 UTC.
fn noon() -> Timestamp {
    "2026-11-09T12:45:00Z".parse().unwrap()
}

/// The built-in X52 Pro state with `lines`.
fn state(lines: [&str; MFD_LINES]) -> DeviceState {
    let mut state = DeviceState::default_for(DeviceType::X52Pro);
    state.mfd_lines = lines.map(|line| MfdText::new(line).unwrap());
    state.clock1.source = Clock1Source::Utc;
    state.date_format = DateFormat::DdMmYy;
    state
}

fn shown(state: &DeviceState, clock: ShownClock) -> MfdPreview {
    at(state, clock, noon(), &TimeZone::UTC)
}

fn at(state: &DeviceState, clock: ShownClock, now: Timestamp, local: &TimeZone) -> MfdPreview {
    preview(state, DeviceType::X52Pro, None, clock, now, local).unwrap()
}

/// The time with its AM/PM indicator, as one string.
fn time(preview: &MfdPreview) -> String {
    match preview.half {
        Some(half) => format!("{} {half}", preview.time),
        None => preview.time.clone(),
    }
}

#[test]
fn a_character_without_a_glyph_previews_as_its_fallback() {
    let preview = shown(&state(["repülő €", "", "Fire"]), ShownClock::One);
    assert_eq!(preview.lines[0], "repülo ?        ");
    assert_eq!(preview.lines[1], " ".repeat(16));
    assert_eq!(preview.lines[2], "Fire            ");
    assert!(preview.lines.iter().all(|line| line.chars().count() == 16));
}

#[test]
fn clock_1_shows_24_h_and_12_h() {
    let mut state = state(["", "", ""]);
    let h24 = shown(&state, ShownClock::One);
    assert_eq!((h24.time.as_str(), h24.half), ("12:45", None));
    state.clock1.h24 = false;
    let h12 = shown(&state, ShownClock::One);
    assert_eq!((h12.time.as_str(), h12.half), ("12:45", Some("PM")));
    state.clock1.source = Clock1Source::Local;
    let midnight = at(
        &state,
        ShownClock::One,
        noon(),
        &TimeZone::fixed(tz::offset(11)),
    );
    assert_eq!(time(&midnight), "11:45 PM");
    let morning = at(
        &state,
        ShownClock::One,
        noon(),
        &TimeZone::fixed(tz::offset(-12)),
    );
    assert_eq!(time(&morning), "12:45 AM");
    assert_eq!(morning.date, "09.11.26");
    let noon_hour = at(
        &state,
        ShownClock::One,
        "2026-11-09T12:00:00Z".parse().unwrap(),
        &TimeZone::UTC,
    );
    assert_eq!(time(&noon_hour), "12:00 PM");
}

#[test]
fn clocks_2_and_3_show_clock_1_plus_their_offset() {
    let mut state = state(["", "", ""]);
    // A zone with daylight saving time: New York is at UTC−05:00 in November.
    state.clock2.source = ZoneSource::Zone(TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap());
    // A fixed offset that crosses midnight: 12:45 UTC is 00:15 the next day at UTC+11:30.
    state.clock3.source = ZoneSource::Fixed(FixedOffset::new(690).unwrap());
    assert_eq!(shown(&state, ShownClock::Two).time, "07:45");
    let three = shown(&state, ShownClock::Three);
    assert_eq!(three.time, "00:15");
    // The date is always clock 1's.
    assert_eq!(three.date, "09.11.26");
    state.clock3.h24 = false;
    assert_eq!(time(&shown(&state, ShownClock::Three)), "12:15 AM");
}

#[test]
fn picking_a_clock_flashes_its_number_where_the_date_is() {
    let three = shown(&state(["", "", ""]), ShownClock::Three);
    assert_eq!(three.clock_flash(), " 3      ");
    assert_eq!(
        three.clock_flash().chars().count(),
        three.date.chars().count()
    );
}

#[test]
fn the_date_follows_the_format_with_dots() {
    let mut state = state(["", "", ""]);
    for (format, date) in [
        (DateFormat::DdMmYy, "09.11.26"),
        (DateFormat::MmDdYy, "11.09.26"),
        (DateFormat::YyMmDd, "26.11.09"),
    ] {
        state.date_format = format;
        assert_eq!(shown(&state, ShownClock::One).date, date, "{format:?}");
    }
}

/// The preview of `state` on `device_type` with the selector at `selector`.
fn on(state: &DeviceState, device_type: DeviceType, selector: Option<Mode>) -> MfdPreview {
    preview(
        state,
        device_type,
        selector,
        ShownClock::One,
        noon(),
        &TimeZone::UTC,
    )
    .unwrap()
}

#[test]
fn shift_is_lit_only_where_the_device_has_it() {
    let mut state = state(["", "", ""]);
    state.shift = true;
    assert!(shown(&state, ShownClock::One).shift);
    assert!(!on(&state, DeviceType::X52, None).shift);
}

#[test]
fn the_mode_area_lights_the_selector() {
    let state = state(["", "", ""]);
    assert_eq!(
        on(&state, DeviceType::X52Pro, Some(Mode::Two)).mode,
        Some(Mode::Two)
    );
    assert_eq!(shown(&state, ShownClock::One).mode, None);
    assert_eq!(Mode::ALL.map(mode_number), ["1", "2", "3"]);
}

#[test]
fn the_backlight_has_four_steps() {
    for (level, step) in [
        (0, Backlight::Off),
        (1, Backlight::Low),
        (40, Backlight::Low),
        (41, Backlight::Medium),
        (90, Backlight::Medium),
        (91, Backlight::High),
        (128, Backlight::High),
    ] {
        assert_eq!(
            Backlight::of(Brightness::new(level).unwrap()),
            step,
            "{level}"
        );
    }
    let mut state = state(["", "", ""]);
    state.mfd_brightness = Brightness::new(0).unwrap();
    assert_eq!(shown(&state, ShownClock::One).backlight, Backlight::Off);
}

#[test]
fn the_label_reads_the_indicators_the_lines_the_clock_and_the_date() {
    let mut state = state(["GX52", "Fire", ""]);
    assert_eq!(
        accessible_label(&shown(&state, ShownClock::One)),
        "Simulated MFD: GX52, Fire, blank; clock 1 12:45, date 09.11.26"
    );
    assert!(accessible_label(&shown(&state, ShownClock::Three)).contains("; clock 3 "));
    state.shift = true;
    state.clock1.h24 = false;
    assert_eq!(
        accessible_label(&on(&state, DeviceType::X52Pro, Some(Mode::Two))),
        "Simulated MFD: mode 2, SHIFT on; GX52, Fire, blank; clock 1 12:45 PM, date 09.11.26"
    );
}

fn key(profile: &str, set: SettingsSet, line: usize) -> DraftKey {
    DraftKey {
        profile: ProfileId::parse(profile).unwrap(),
        set,
        line,
    }
}

#[test]
fn a_draft_comes_back_only_in_its_profile_set_and_line() {
    let mut drafts = TextDrafts::default();
    drafts.leave(key("aaa", SettingsSet::Single, 0), "Fire".to_owned());
    assert_eq!(drafts.resume(&key("bbb", SettingsSet::Single, 0)), "");
    assert_eq!(drafts.resume(&key("aaa", SettingsSet::Single, 1)), "");
    assert_eq!(
        drafts.resume(&key("aaa", SettingsSet::Mode(Mode::One), 0)),
        ""
    );
    assert_eq!(drafts.resume(&key("aaa", SettingsSet::Single, 0)), "Fire");
}

#[test]
fn a_mode_draft_stays_in_its_mode() {
    let mut drafts = TextDrafts::default();
    let one = key("aaa", SettingsSet::Mode(Mode::One), 2);
    let two = key("aaa", SettingsSet::Mode(Mode::Two), 2);
    drafts.leave(one.clone(), "Landing".to_owned());
    assert_eq!(drafts.resume(&two), "");
    assert_eq!(drafts.resume(&one), "Landing");
    // Taken back: the text is in the profile again, and leaving keeps the new text.
    assert_eq!(drafts.resume(&one), "");
}

#[test]
fn the_set_follows_the_profile_kind() {
    assert_eq!(
        SettingsSet::of(ProfileKind::Single, Mode::Two),
        SettingsSet::Single
    );
    assert_eq!(
        SettingsSet::of(ProfileKind::PerMode, Mode::Two),
        SettingsSet::Mode(Mode::Two)
    );
}

#[test]
fn each_backlight_step_has_its_own_class() {
    let classes: Vec<&str> = Backlight::ALL.map(Backlight::css_class).to_vec();
    assert_eq!(
        classes,
        ["backlight-0", "backlight-1", "backlight-2", "backlight-3"]
    );
}

#[test]
fn the_clocks_are_numbered_from_1() {
    assert_eq!(ShownClock::ALL.map(ShownClock::number), [1, 2, 3]);
    assert_eq!(ShownClock::default(), ShownClock::One);
}

#[test]
fn placeholders_typed_into_a_line_stay_as_typed_in_the_label() {
    let state = state(["{date} {time}", "{number}", "{lines}"]);
    assert_eq!(
        accessible_label(&shown(&state, ShownClock::One)),
        "Simulated MFD: {date} {time}, {number}, {lines}; clock 1 12:45, date 09.11.26"
    );
}

#[test]
fn fill_replaces_known_placeholders_once_and_keeps_the_rest() {
    assert_eq!(
        fill("{a} and {b}, {c} {", &[("a", "{b}"), ("b", "2")]),
        "{b} and 2, {c} {"
    );
}

#[test]
fn a_name_insertion_drops_control_characters_then_fits_the_line() {
    assert_eq!(
        accepted_name_insert("", "Emerg.\nLights", ""),
        "Emerg.Lights"
    );
    assert_eq!(accepted_name_insert("A", "\0B\t", ""), "B");
    assert_eq!(accepted_name_insert("", "\u{7}", ""), "");
    let paste = "x".repeat(20);
    assert_eq!(accepted_name_insert("ABCDEFGHIJKL", &paste, ""), "xxxx");
    let accepted = accepted_name_insert("", "Gear", "");
    assert!(crate::profile::name_text(&accepted).is_ok());
}
