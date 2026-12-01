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
fn the_cues_and_sections_are_in_order_within_the_demo() {
    assert!(CUES.is_sorted_by_key(|(frame, _)| *frame));
    assert!(CUES.iter().all(|(frame, _)| *frame < demo::FRAMES));
    assert!(SECTIONS.is_sorted_by_key(|(frame, _)| *frame));
}

#[test]
fn every_frame_has_a_caption_that_is_whole_away_from_the_section_s_ends() {
    for frame in 0..demo::FRAMES {
        let (text, shown) = caption_at(frame);
        assert!(!text.is_empty() && shown > 0.0 && shown <= 1.0, "{frame}");
    }
    assert!((caption_at(LEDS + FADE).1 - 1.0).abs() < f32::EPSILON);
}

#[test]
fn a_glide_starts_and_ends_at_its_ends() {
    let glide = Glide {
        from: (10.0, 20.0),
        to: (110.0, 70.0),
        start: 5,
        frames: 10,
    };
    for (frame, want) in [(5, glide.from), (15, glide.to), (30, glide.to)] {
        let place = glide.at(frame);
        assert!((place.0 - want.0).abs() < 1e-6 && (place.1 - want.1).abs() < 1e-6);
    }
}

#[test]
fn the_thumb_brings_the_pointer_to_the_target_and_lets_go() {
    let (mut thumb, mut place) = (Thumb::default(), (905.0, 690.0));
    let target = (90.0, 146.0);
    let frames = (0..LEDS - MOUSE - 40)
        .position(|frame| thumb.steer(frame, &mut place, target))
        .unwrap();
    assert!(frames > 20, "{frames}");
    assert!(
        (place.0 - target.0).abs() < 40.0 && (place.1 - target.1).abs() < 14.0,
        "{place:?}"
    );
}
