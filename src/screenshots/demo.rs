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

//! What the fake X52 Pro does in the demo run, by frame: where a hand means to move each axis, and
//! a model of the hand that moves it there, with its inertia, overshoot, wobble and tremor. It has
//! no randomness, so every run shows the same.

use std::f64::consts::TAU;
use std::sync::LazyLock;

use x52::input::{Axis, AxisRange, Input, InputMap, Mode};

use super::backend::{self, Posture};
use crate::application::Application;

/// The frames the demo has per second once it is a video.
pub(crate) const FPS: u16 = 30;

/// The frame the section about the modes starts at: the selector turns in it.
pub(crate) const MODES_AT: u16 = 595;

/// The frame the section about the names starts at: buttons are pressed in it.
pub(crate) const NAMES_AT: u16 = 905;

/// How many frames the demo has: 36.5 seconds.
pub(crate) const FRAMES: u16 = 1095;

/// The window size of the demo, in application pixels: the whole input tester is in view.
pub(crate) const WINDOW: (i32, i32) = (1200, 960);

/// How much larger than the window the frames are, so the video's text is sharp.
pub(crate) const SCALE: f32 = 2.0;

/// The steps the hand is simulated in per frame.
const STEPS: u16 = 16;

/// How an axis is moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grip {
    /// Held and moved with care.
    Steady,
    /// Held and moved quickly, so it overshoots.
    Flick,
    /// Let go: its spring returns it, and nothing moves it after.
    Release,
    /// Pushed against friction, which holds it where it is left.
    Push,
}

impl Grip {
    /// The natural frequency (radians per second) and damping ratio the axis follows with.
    const fn spring(self) -> (f64, f64) {
        match self {
            Self::Steady => (11.0, 0.8),
            Self::Flick => (20.0, 0.55),
            Self::Release => (42.0, 0.3),
            Self::Push => (13.0, 0.95),
        }
    }

    /// How much of a resting hand's tremor and drift the axis shows.
    const fn unrest(self) -> f64 {
        match self {
            Self::Steady | Self::Flick => 1.0,
            Self::Release | Self::Push => 0.0,
        }
    }
}

/// Where the hand means to have an axis from a frame on.
type Intent = (u16, f64, Grip);

/// How one axis moves.
struct Motion {
    /// The evdev code.
    code: u16,
    /// Where it starts.
    start: f64,
    /// What the hand means to do, in order.
    intents: &'static [Intent],
    /// How much of the stick's left-to-right deflection the hand passes on to it.
    coupling: f64,
}

/// The evdev code of the stick's left-to-right axis, the first of [`MOTIONS`].
const STICK_X: u16 = 0x00;

/// The stick's centre.
const STICK_CENTRE: f64 = 512.0;

use Grip::{Flick, Push, Release, Steady};

/// The axes. The right hand flies: a turn one way and the other, then it steadies on a target and
/// lets go. The left hand works the throttle, then one control at a time.
const MOTIONS: [Motion; 9] = [
    Motion {
        code: STICK_X,
        start: 508.0,
        intents: &[
            (9, 310.0, Steady),
            (23, 262.0, Steady),
            (37, 325.0, Flick),
            (50, 500.0, Steady),
            (60, 735.0, Flick),
            (71, 688.0, Steady),
            (83, 610.0, Steady),
            (93, 470.0, Flick),
            (101, 548.0, Steady),
            (108, 486.0, Steady),
            (115, 524.0, Steady),
            (124, 503.0, Steady),
            (149, 640.0, Steady),
            (158, 668.0, Steady),
            (173, 405.0, Flick),
            (184, 476.0, Steady),
            (195, 520.0, Steady),
            (207, 512.0, Release),
        ],
        coupling: 0.0,
    },
    Motion {
        code: 0x01,
        start: 515.0,
        intents: &[
            (14, 585.0, Steady),
            (26, 690.0, Steady),
            (41, 655.0, Steady),
            (53, 545.0, Steady),
            (64, 660.0, Flick),
            (79, 615.0, Steady),
            (90, 440.0, Flick),
            (100, 530.0, Steady),
            (109, 488.0, Steady),
            (118, 512.0, Steady),
            (152, 600.0, Steady),
            (161, 655.0, Steady),
            (175, 430.0, Flick),
            (187, 505.0, Steady),
            (207, 512.0, Release),
        ],
        coupling: 0.06,
    },
    // The throttle (255 at the back), in a few pushes.
    Motion {
        code: 0x02,
        start: 196.0,
        intents: &[
            (6, 134.0, Push),
            (17, 102.0, Push),
            (30, 92.0, Push),
            (58, 38.0, Push),
            (67, 26.0, Push),
            (122, 88.0, Push),
            (134, 121.0, Push),
            (196, 104.0, Push),
        ],
        coupling: 0.0,
    },
    // A rotary, in turns of the wrist.
    Motion {
        code: 0x03,
        start: 46.0,
        intents: &[
            (77, 88.0, Push),
            (87, 126.0, Push),
            (98, 141.0, Push),
            (107, 136.0, Push),
        ],
        coupling: 0.0,
    },
    Motion {
        code: 0x04,
        start: 171.0,
        intents: &[],
        coupling: 0.0,
    },
    // The twist: mostly what the hand passes on, and a little rudder on the target.
    Motion {
        code: 0x05,
        start: 512.0,
        intents: &[
            (9, 512.0, Steady),
            (62, 560.0, Steady),
            (84, 520.0, Steady),
            (97, 590.0, Steady),
            (106, 478.0, Steady),
            (116, 515.0, Steady),
            (207, 512.0, Release),
        ],
        coupling: 0.18,
    },
    Motion {
        code: 0x06,
        start: 34.0,
        intents: &[(147, 83.0, Push), (156, 118.0, Push), (164, 111.0, Push)],
        coupling: 0.0,
    },
    // The ministick, under the thumb.
    Motion {
        code: 0x28,
        start: 8.0,
        intents: &[
            (171, 12.6, Steady),
            (179, 10.5, Steady),
            (186, 4.2, Steady),
            (193, 8.0, Release),
        ],
        coupling: 0.0,
    },
    Motion {
        code: 0x29,
        start: 8.0,
        intents: &[
            (172, 5.8, Steady),
            (178, 2.6, Steady),
            (187, 6.4, Steady),
            (193, 8.0, Release),
        ],
        coupling: 0.0,
    },
];

/// When POV 1 is pushed, under the right thumb: (evdev axis, from, until, value).
const POV_1: [(u16, u16, u16, i32); 2] = [(0x11, 43, 48, -1), (0x10, 53, 57, 1)];

/// When each button is held, by evdev code (x52's X52 Pro map): (code, from, until).
const BUTTONS: [(u16, u16, u16); 20] = [
    // The pinkie through the second turn.
    (293, 59, 89),
    // Two taps of the trigger, then a burst through its second stage.
    (288, 106, 110),
    (288, 115, 118),
    (288, 124, 143),
    (302, 128, 141),
    // Fire, A, and POV 2 under the right thumb.
    (289, 72, 76),
    (290, 151, 156),
    (707, 163, 167),
    (708, 171, 176),
    // The throttle's hat, D and the clutch under the left hand.
    (711, 36, 40),
    (294, 69, 72),
    (718, 111, 116),
    // A toggle, up and back, and the MFD's start/stop once the hands are free.
    (298, 208, 215),
    (299, 219, 224),
    (720, 229, 233),
    // The named buttons, one after another.
    (295, NAMES_AT + 62, NAMES_AT + 78),
    (288, NAMES_AT + 91, NAMES_AT + 104),
    (708, NAMES_AT + 115, NAMES_AT + 129),
    (714, NAMES_AT + 139, NAMES_AT + 153),
    (290, NAMES_AT + 163, NAMES_AT + 182),
];

/// The mode the selector is in until the frame, exclusive, and mode 1 after the last: the right hand turns it once it let
/// go of the stick.
const MODES: [(u16, Mode); 8] = [
    (216, Mode::One),
    (227, Mode::Two),
    (237, Mode::Three),
    (245, Mode::Two),
    (MODES_AT + 34, Mode::One),
    (MODES_AT + 66, Mode::Two),
    (MODES_AT + 98, Mode::Three),
    (MODES_AT + 102, Mode::Two),
];

/// A resting hand's movement at `seconds`, about -1 to 1: slow drift, and tremor at 8 to 11 Hz.
/// `phase` sets one axis apart from another.
fn unrest(seconds: f64, phase: f64) -> f64 {
    const WAVES: [(f64, f64); 5] = [
        (0.43, 0.42),
        (1.17, 0.28),
        (2.31, 0.16),
        (8.3, 0.08),
        (10.9, 0.06),
    ];
    WAVES
        .iter()
        .zip(1u8..)
        .map(|((hertz, share), wave)| {
            (TAU * hertz * seconds + phase * 2.399 * f64::from(wave)).sin() * share
        })
        .sum()
}

/// The positions of one axis whose full travel is `travel`, by frame, where the hand takes it.
fn trace(motion: &Motion, travel: f64) -> Vec<f64> {
    // How far the drift of a still hand takes an axis it holds, of its travel.
    const DRIFT: f64 = 0.022;
    // How far a moving hand strays from its line, of its travel, at one travel per second.
    const WOBBLE: f64 = 0.045;

    let step = 1.0 / (f64::from(FPS) * f64::from(STEPS));
    let phase = f64::from(motion.code) + 1.0;
    let (mut position, mut speed, mut unsteady) = (motion.start, 0.0_f64, 0.0_f64);
    let mut seconds = 0.0_f64;
    let mut positions = Vec::with_capacity(usize::from(FRAMES));
    for frame in 0..FRAMES {
        let intent = motion
            .intents
            .iter()
            .rev()
            .find(|(from, _, _)| *from <= frame);
        let (target, grip) = intent.map_or((motion.start, Release), |(_, target, grip)| {
            (*target, *grip)
        });
        let (frequency, damping) = grip.spring();
        for _ in 0..STEPS {
            let pull =
                frequency * frequency * (target - position) - 2.0 * damping * frequency * speed;
            speed += pull * step;
            position += speed * step;
            // The hand takes hold and lets go within a tenth of a second.
            unsteady += (grip.unrest() - unsteady) * step * 20.0;
            seconds += step;
        }
        let moving = (speed.abs() / travel).min(1.5);
        let stray = unrest(seconds, phase) * travel * DRIFT * unsteady
            + unrest(seconds * 2.6, phase + 40.0) * travel * WOBBLE * moving;
        positions.push(position + stray);
    }
    positions
}

/// Every frame's posture.
static POSTURES: LazyLock<Vec<Posture>> = LazyLock::new(|| {
    let traces: Vec<(&Motion, AxisRange, Vec<f64>)> = MOTIONS
        .iter()
        .filter_map(|motion| {
            let range = backend::range(motion.code)?;
            let travel = f64::from(range.max - range.min);
            Some((motion, range, trace(motion, travel)))
        })
        .collect();
    let stick: Vec<f64> = traces
        .iter()
        .find(|(motion, ..)| motion.code == STICK_X)
        .map(|(_, _, positions)| positions.clone())
        .unwrap_or_default();
    (0..FRAMES)
        .map(|frame| {
            let index = usize::from(frame);
            let deflection = stick.get(index).map_or(0.0, |x| x - STICK_CENTRE);
            let axes = traces
                .iter()
                .map(|(motion, range, positions)| {
                    let value = positions[index] + motion.coupling * deflection;
                    (motion.code, whole(value, *range))
                })
                .chain([0x10, 0x11].map(|code| (code, pov_1_at(code, frame))))
                .collect();
            Posture {
                axes,
                keys: keys_at(frame),
            }
        })
        .collect()
});

/// The value the joystick reports for `value`, within `range`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to an axis's range, far below i32's limits, and rounded"
)]
fn whole(value: f64, range: AxisRange) -> i32 {
    value
        .clamp(f64::from(range.min), f64::from(range.max))
        .round() as i32
}

/// POV 1's axis `code` at `frame`.
fn pov_1_at(code: u16, frame: u16) -> i32 {
    POV_1
        .iter()
        .find(|(axis, from, until, _)| *axis == code && (*from..*until).contains(&frame))
        .map_or(0, |(_, _, _, value)| *value)
}

/// The mode selector's position at `frame`.
pub(super) fn mode_at(frame: u16) -> Mode {
    MODES
        .iter()
        .find(|(until, _)| frame < *until)
        .map_or(Mode::One, |(_, mode)| *mode)
}

/// The keys held at `frame`, the mode selector's first.
fn keys_at(frame: u16) -> Vec<u16> {
    let mode_key = match mode_at(frame) {
        Mode::One => backend::MODE_1_KEY,
        Mode::Two => backend::MODE_1_KEY + 1,
        Mode::Three => backend::MODE_1_KEY + 2,
    };
    std::iter::once(mode_key)
        .chain(
            BUTTONS
                .iter()
                .filter(|(_, from, until)| (*from..*until).contains(&frame))
                .map(|(code, _, _)| *code),
        )
        .collect()
}

/// Where everything is at `frame`, one of [`FRAMES`].
pub(super) fn posture_at(frame: u16) -> &'static Posture {
    &POSTURES[usize::from(frame)]
}

/// Whether `app` has read all of `posture`, with the selector in `mode`, and the axes only while
/// the `tester` listens to them; the error names what it has not.
pub(super) fn arrived(
    app: &Application,
    map: &InputMap,
    posture: &Posture,
    mode: Mode,
    tester: bool,
) -> Result<(), &'static str> {
    if app.selector_mode() != Some(mode) {
        return Err("the frame's mode is active");
    }
    let held = app.held_inputs();
    let buttons_match = map
        .buttons()
        .filter(|(code, _)| map.mode_for(*code).is_none())
        .all(|(code, button)| held.is_held(Input::Button(button)) == posture.keys.contains(&code));
    if !buttons_match {
        return Err("the frame's buttons are held");
    }
    let values = app.axis_values();
    let axes_match = !tester
        || map
            .axes()
            .filter(|(_, axis)| !matches!(axis, Axis::Pov1X | Axis::Pov1Y))
            .all(|(code, axis)| {
                posture
                    .axes
                    .get(&code)
                    .is_some_and(|want| values.get(axis).is_some_and(|state| state.value == *want))
            });
    if axes_match {
        Ok(())
    } else {
        Err("the frame's axes are read")
    }
}

#[cfg(test)]
mod tests;
