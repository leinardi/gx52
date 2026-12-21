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

//! The names of the joystick's controls (docs/protocol.md, "Buttons" and "Hats and names"): as the
//! MFD's "last button" line shows them, and as the input tester labels its indicators.
//!
//! Each MFD name fits an MFD line: at most 16 characters in English, shortened where the full
//! name is longer ("Trigger stage 1", "Thr. hat left"). A translation that is longer, or that has
//! letters the MFD lacks, is shown there in English instead. The input tester shows a shorter label on each indicator
//! and the full name in its tooltip (docs/internal/ui.md, "Input tester").

use gettextrs::gettext;
use x52::charset::MfdText;
use x52::input::{Button, Input, Pov1Direction};

use crate::i18n::{gettext_noop, legible_on_mfd};

/// The short name of `input`, translated: "Trigger stage 1", "POV 1 up".
pub(crate) fn input_name(input: Input) -> String {
    gettext(input_msgid(input))
}

/// What the MFD shows for `input`: its translated name when that fits a line and the MFD has its
/// letters, else its English name, which always does.
pub(crate) fn mfd_name(input: Input) -> MfdText {
    let english = input_msgid(input);
    MfdText::fit(for_mfd(&gettext(english), english))
}

/// `translated` when the MFD can show it whole, else `english`.
fn for_mfd<'name>(translated: &'name str, english: &'name str) -> &'name str {
    if MfdText::new(translated).is_ok() && legible_on_mfd(translated) {
        translated
    } else {
        english
    }
}

/// The English name of `input`, marked for translation.
fn input_msgid(input: Input) -> &'static str {
    match input {
        Input::Button(button) => button_msgid(button),
        Input::Pov1(Pov1Direction::Up) => gettext_noop("POV 1 up"),
        Input::Pov1(Pov1Direction::Right) => gettext_noop("POV 1 right"),
        Input::Pov1(Pov1Direction::Down) => gettext_noop("POV 1 down"),
        Input::Pov1(Pov1Direction::Left) => gettext_noop("POV 1 left"),
    }
}

/// The name of `button`, translated.
fn button_name(button: Button) -> String {
    gettext(button_msgid(button))
}

/// The English name of `button`, marked for translation.
fn button_msgid(button: Button) -> &'static str {
    match button {
        // Translators: shown on the joystick's 16-character display, like every name here; a
        // name that is longer, or has a letter the display lacks (Cyrillic, Chinese, ł),
        // is shown there in English. The trigger's first stage.
        Button::TriggerStage1 => gettext_noop("Trigger stage 1"),
        // Translators: the trigger pulled all the way, its second stage.
        Button::TriggerStage2 => gettext_noop("Trigger stage 2"),
        Button::Fire => gettext_noop("Fire"),
        // Translators: the A button of the joystick.
        Button::ButtonA => gettext_noop("A"),
        // Translators: the B button of the joystick.
        Button::ButtonB => gettext_noop("B"),
        // Translators: the C button of the joystick.
        Button::ButtonC => gettext_noop("C"),
        Button::Pinkie => gettext_noop("Pinkie switch"),
        // Translators: the D button of the joystick.
        Button::ButtonD => gettext_noop("D"),
        // Translators: the E button of the joystick.
        Button::ButtonE => gettext_noop("E"),
        // Translators: toggle switch 1 up, labelled T1 on the throttle.
        Button::T1 => gettext_noop("T1"),
        // Translators: toggle switch 1 down, labelled T2 on the throttle.
        Button::T2 => gettext_noop("T2"),
        // Translators: toggle switch 2 up, labelled T3 on the throttle.
        Button::T3 => gettext_noop("T3"),
        // Translators: toggle switch 2 down, labelled T4 on the throttle.
        Button::T4 => gettext_noop("T4"),
        // Translators: toggle switch 3 up, labelled T5 on the throttle.
        Button::T5 => gettext_noop("T5"),
        // Translators: toggle switch 3 down, labelled T6 on the throttle.
        Button::T6 => gettext_noop("T6"),
        Button::MouseButton => gettext_noop("Mouse button"),
        // Translators: the throttle's scroll wheel, one notch down.
        Button::ScrollDown => gettext_noop("Scroll down"),
        // Translators: the throttle's scroll wheel, one notch up.
        Button::ScrollUp => gettext_noop("Scroll up"),
        // Translators: the throttle's scroll wheel pressed.
        Button::ScrollPress => gettext_noop("Scroll press"),
        Button::Pov2Up => gettext_noop("POV 2 up"),
        Button::Pov2Right => gettext_noop("POV 2 right"),
        Button::Pov2Down => gettext_noop("POV 2 down"),
        Button::Pov2Left => gettext_noop("POV 2 left"),
        // Translators: the throttle hat pushed up; "Thr." is short for throttle.
        Button::ThrottleHatUp => gettext_noop("Thr. hat up"),
        // Translators: the throttle hat pushed right.
        Button::ThrottleHatRight => gettext_noop("Thr. hat right"),
        // Translators: the throttle hat pushed down.
        Button::ThrottleHatDown => gettext_noop("Thr. hat down"),
        // Translators: the throttle hat pushed left.
        Button::ThrottleHatLeft => gettext_noop("Thr. hat left"),
        // The mode selector positions are never a "last button"; named as `profile::mode_text` does.
        Button::Mode1 => gettext_noop("Mode 1"),
        Button::Mode2 => gettext_noop("Mode 2"),
        Button::Mode3 => gettext_noop("Mode 3"),
        // Translators: the i button on the throttle, also called the clutch.
        Button::Clutch => gettext_noop("i (clutch)"),
        // Translators: the Function button of the MFD, the left wheel pressed.
        Button::Function => gettext_noop("Function"),
        Button::StartStop => gettext_noop("Start/Stop"),
        // Translators: the Reset button of the MFD, next to Start/Stop.
        Button::Reset => gettext_noop("Reset"),
        Button::PageUp => gettext_noop("Page Up"),
        Button::PageDown => gettext_noop("Page Down"),
        // Translators: the right MFD wheel turned up.
        Button::Up => gettext_noop("Up"),
        // Translators: the right MFD wheel turned down.
        Button::Down => gettext_noop("Down"),
        Button::Select => gettext_noop("Select"),
    }
}

/// The label of `button` on its input tester indicator, translated: "Trigger", "Wheel up".
pub(crate) fn tester_label(button: Button) -> String {
    match button {
        // Translators: a label on the input tester's indicator for the trigger's first stage;
        // the labels there are short, the full name is in the tooltip.
        Button::TriggerStage1 => gettext("Trigger"),
        // Translators: the trigger's second stage, on its input tester indicator.
        Button::TriggerStage2 => gettext("Trigger 2"),
        // Translators: the pinkie switch, on its input tester indicator.
        Button::Pinkie => gettext("Pinkie"),
        // Translators: the mouse button next to the ministick, on its input tester indicator.
        Button::MouseButton => gettext("Mouse"),
        // Translators: the throttle's scroll wheel turned one notch down, on its input tester
        // indicator.
        Button::ScrollDown => gettext("Wheel down"),
        // Translators: the throttle's scroll wheel turned one notch up.
        Button::ScrollUp => gettext("Wheel up"),
        // Translators: the throttle's scroll wheel pressed.
        Button::ScrollPress => gettext("Wheel press"),
        // Translators: the throttle hat pushed up, on its input tester indicator.
        Button::ThrottleHatUp => gettext("Hat up"),
        // Translators: the throttle hat pushed right.
        Button::ThrottleHatRight => gettext("Hat right"),
        // Translators: the throttle hat pushed down.
        Button::ThrottleHatDown => gettext("Hat down"),
        // Translators: the throttle hat pushed left.
        Button::ThrottleHatLeft => gettext("Hat left"),
        // Translators: the i button on the throttle, on its input tester indicator.
        Button::Clutch => gettext("i"),
        Button::Fire
        | Button::ButtonA
        | Button::ButtonB
        | Button::ButtonC
        | Button::ButtonD
        | Button::ButtonE
        | Button::T1
        | Button::T2
        | Button::T3
        | Button::T4
        | Button::T5
        | Button::T6
        | Button::Pov2Up
        | Button::Pov2Right
        | Button::Pov2Down
        | Button::Pov2Left
        | Button::Mode1
        | Button::Mode2
        | Button::Mode3
        | Button::Function
        | Button::StartStop
        | Button::Reset
        | Button::PageUp
        | Button::PageDown
        | Button::Up
        | Button::Down
        | Button::Select => button_name(button),
    }
}

/// The full name of `button`, translated, for the input tester's tooltips: "Trigger, first
/// stage", "Scroll wheel down".
pub(crate) fn full_name(button: Button) -> String {
    match button {
        Button::TriggerStage1 => gettext("Trigger, first stage"),
        Button::TriggerStage2 => gettext("Trigger, second stage"),
        Button::ScrollDown => gettext("Scroll wheel down"),
        Button::ScrollUp => gettext("Scroll wheel up"),
        Button::ScrollPress => gettext("Scroll wheel press"),
        Button::ThrottleHatUp => gettext("Throttle hat up"),
        Button::ThrottleHatRight => gettext("Throttle hat right"),
        Button::ThrottleHatDown => gettext("Throttle hat down"),
        Button::ThrottleHatLeft => gettext("Throttle hat left"),
        // Translators: the left MFD wheel, which pressed is Function, turned up.
        Button::PageUp => gettext("Function wheel up"),
        // Translators: the left MFD wheel turned down.
        Button::PageDown => gettext("Function wheel down"),
        // Translators: the right MFD wheel, which pressed is Select, turned up.
        Button::Up => gettext("Select wheel up"),
        // Translators: the right MFD wheel turned down.
        Button::Down => gettext("Select wheel down"),
        Button::Fire
        | Button::ButtonA
        | Button::ButtonB
        | Button::ButtonC
        | Button::Pinkie
        | Button::ButtonD
        | Button::ButtonE
        | Button::T1
        | Button::T2
        | Button::T3
        | Button::T4
        | Button::T5
        | Button::T6
        | Button::MouseButton
        | Button::Pov2Up
        | Button::Pov2Right
        | Button::Pov2Down
        | Button::Pov2Left
        | Button::Mode1
        | Button::Mode2
        | Button::Mode3
        | Button::Clutch
        | Button::Function
        | Button::StartStop
        | Button::Reset
        | Button::Select => button_name(button),
    }
}

#[cfg(test)]
mod tests;
