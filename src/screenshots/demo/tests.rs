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

#[test]
fn every_axis_has_a_value_within_its_range_in_every_frame() {
    let map = InputMap::for_device(DeviceType::X52Pro);
    for frame in 0..FRAMES {
        let posture = posture_at(frame);
        for (code, axis) in map.axes() {
            let range = backend::range(code).unwrap();
            assert!(
                (range.min..=range.max).contains(&posture.axes[&code]),
                "frame {frame}, {axis:?}: {}",
                posture.axes[&code]
            );
        }
    }
}

#[test]
fn every_button_is_the_x52_pros_and_is_released_within_the_demo() {
    let map = InputMap::for_device(DeviceType::X52Pro);
    for (code, from, until) in BUTTONS {
        assert!(map.button(code).is_some(), "{code}");
        assert!(from < until && until <= FRAMES, "{code}");
    }
}

#[test]
fn every_frame_holds_the_key_of_its_one_mode() {
    let map = InputMap::for_device(DeviceType::X52Pro);
    for frame in 0..FRAMES {
        let modes: Vec<Mode> = posture_at(frame)
            .keys
            .iter()
            .filter_map(|code| map.mode_for(*code))
            .collect();
        assert_eq!(modes, [mode_at(frame)], "frame {frame}");
    }
}

#[test]
fn the_intents_are_in_order_within_the_demo() {
    for motion in &MOTIONS {
        assert!(
            motion.intents.is_sorted_by(|one, next| one.0 < next.0),
            "{:#x}",
            motion.code
        );
        assert!(motion.intents.iter().all(|(from, ..)| *from < FRAMES));
    }
}

#[test]
fn a_flicked_axis_overshoots_and_a_released_one_comes_to_rest_at_its_centre() {
    let flicked = Motion {
        code: STICK_X,
        start: 512.0,
        intents: &[(10, 800.0, Flick)],
        coupling: 0.0,
    };
    let highest = trace(&flicked, 1023.0).into_iter().fold(0.0, f64::max);
    assert!(highest > 810.0, "{highest}");

    let last = posture_at(FRAMES - 1);
    assert_eq!((last.axes[&0x00], last.axes[&0x01]), (512, 512));
    assert_eq!((last.axes[&0x28], last.axes[&0x29]), (8, 8));
}

#[test]
fn a_pushed_axis_stays_where_it_is_left() {
    let throttle: Vec<i32> = (44..58)
        .map(|frame| posture_at(frame).axes[&0x02])
        .collect();
    assert!(
        throttle.windows(2).all(|pair| pair[0] == pair[1]),
        "{throttle:?}"
    );
}
