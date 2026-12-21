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

//! What happens in the window in the demo run: the pointer that works it, the ministick that moves
//! the pointer, and the captions. Everything goes by the frame, never by the clock.

use std::f64::consts::PI;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, graphene, gsk, pango};
use x52::device::DeviceType;
use x52::input::InputMap;

use super::super::backend::{self, Posture};
use super::super::demo;
use super::{Readiness, check, sized};
use crate::application::Application;
use crate::device::mouse::{AxisMotion, MINISTICK_CENTRE, Tuning};
use crate::window::Window;

/// The frame each section starts at, and its caption.
const SECTIONS: [(u16, &str); 6] = [
    (0, "Test every axis and button, live"),
    (MOUSE, "Use the ministick as a mouse"),
    (LEDS, "Set the colour of every LED"),
    (MODES, "Each mode has its own settings"),
    (MFD, "Write your own text on the MFD"),
    (NAMES, "Name the buttons: the MFD shows what you press"),
];

const MOUSE: u16 = 250;
const LEDS: u16 = 355;
const MODES: u16 = demo::MODES_AT;
const MFD: u16 = 725;
const NAMES: u16 = demo::NAMES_AT;

/// The frames a caption fades in and out over.
const FADE: u16 = 8;

/// The frames the ring of a click shows for.
const RING: u16 = 9;

/// The text typed on the first MFD line.
const TYPED: &str = "FLY SAFE, PILOT";

/// The frame the typing starts at.
const TYPING: u16 = MFD + 72;

/// The evdev code of the mouse button next to the ministick.
const MOUSE_BUTTON: u16 = 303;

/// The profile the ministick selects.
const PROFILE: &str = "Combat Flight";

/// What the pointer goes to.
#[derive(Debug, Clone, Copy)]
enum Target {
    /// A view in the header's switcher.
    Tab(&'static str),
    /// An LED.
    Led(&'static str),
    /// A state in the open popover.
    Choice(&'static str),
    /// An entry row.
    Entry(&'static str),
    /// A point of the window.
    At(f64, f64),
}

/// What happens at a frame.
#[derive(Debug, Clone, Copy)]
enum Cue {
    /// The pointer shows.
    Appear,
    /// The pointer goes to the target within the frames.
    Glide(Target, u16),
    /// A click on an LED.
    OpenLed(&'static str),
    /// A click on a state in the open popover.
    Choose(&'static str),
    /// A click on the view's tab: the view's name.
    ShowView(&'static str),
    /// A click in an entry row: its text is selected.
    Edit(&'static str),
}

/// The corners of the pointer's arrow, from its tip.
const ARROW: [(f32, f32); 6] = [
    (0.0, 22.0),
    (5.2, 17.2),
    (9.0, 25.6),
    (12.6, 24.0),
    (8.9, 15.9),
    (15.8, 15.9),
];

/// The entry row the MFD section types in.
const ENTRY: &str = "Line 1 text";

/// What happens, in order.
const CUES: [(u16, Cue); 22] = [
    (MOUSE, Cue::Appear),
    (LEDS + 6, Cue::Glide(Target::Led("A"), 25)),
    (LEDS + 37, Cue::OpenLed("A")),
    (LEDS + 49, Cue::Glide(Target::Choice("Green"), 17)),
    (LEDS + 73, Cue::Choose("Green")),
    (LEDS + 88, Cue::Glide(Target::Led("T1/T2"), 23)),
    (LEDS + 116, Cue::OpenLed("T1/T2")),
    (LEDS + 127, Cue::Glide(Target::Choice("Amber"), 15)),
    (LEDS + 147, Cue::Choose("Amber")),
    (LEDS + 164, Cue::Glide(Target::Led("POV 2"), 22)),
    (LEDS + 190, Cue::OpenLed("POV 2")),
    (LEDS + 200, Cue::Glide(Target::Choice("Red"), 14)),
    (LEDS + 219, Cue::Choose("Red")),
    (MODES, Cue::Glide(Target::At(1120.0, 560.0), 24)),
    (MFD + 2, Cue::Glide(Target::Tab("MFD"), 22)),
    (MFD + 28, Cue::ShowView("mfd")),
    (MFD + 40, Cue::Glide(Target::Entry(ENTRY), 21)),
    (MFD + 65, Cue::Edit(ENTRY)),
    (MFD + 78, Cue::Glide(Target::At(1105.0, 640.0), 26)),
    (NAMES + 2, Cue::Glide(Target::Tab("Names"), 24)),
    (NAMES + 30, Cue::ShowView("names")),
    (NAMES + 42, Cue::Glide(Target::At(1120.0, 600.0), 24)),
];

/// A point of the window.
type Place = (f64, f64);

/// A movement of the pointer by hand.
#[derive(Debug, Clone, Copy)]
struct Glide {
    from: Place,
    to: Place,
    start: u16,
    frames: u16,
}

impl Glide {
    /// Where the pointer is at `frame`: the hand speeds up and slows down, in a slight arc.
    fn at(&self, frame: u16) -> Place {
        let part = (f64::from(frame.saturating_sub(self.start)) / f64::from(self.frames)).min(1.0);
        let eased = part.powi(3) * (10.0 + part * (6.0 * part - 15.0));
        let (dx, dy) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        let arc = (PI * eased).sin() * 0.06;
        (
            self.from.0 + dx * eased - dy * arc,
            self.from.1 + dy * eased + dx * arc,
        )
    }
}

/// The thumb on the ministick: it steers the pointer to the target, then clicks.
#[derive(Debug, Default)]
struct Thumb {
    /// How far the ministick is pushed, right and down.
    push: Place,
    /// GX52's own motion of the two axes.
    motion: (AxisMotion, AxisMotion),
    /// The frame the pointer came to rest on the target at.
    rested: Option<u16>,
    /// The frame the click was made at.
    clicked: Option<u16>,
}

impl Thumb {
    /// How far one axis is to be pushed when the target is `distance` away.
    fn wanted(distance: f64, close: f64) -> f64 {
        if distance.abs() < close {
            0.0
        } else {
            distance.signum() * (1.7 + distance.abs() / 55.0).min(4.7)
        }
    }

    /// Moves the ministick and the pointer at `place` on by one frame; true once at rest on
    /// `target`.
    fn steer(&mut self, frame: u16, place: &mut Place, target: Place) -> bool {
        let away = (target.0 - place.0, target.1 - place.1);
        let wanted = (Self::wanted(away.0, 24.0), Self::wanted(away.1, 6.0));
        // The thumb lags behind the eye, so the pointer overshoots a little.
        self.push.0 += (wanted.0 - self.push.0) * 0.3;
        self.push.1 += (wanted.1 - self.push.1) * 0.3;
        let offset = self.offset();
        let tuning = Tuning::default();
        // GX52 moves the pointer every 10 ms.
        let ticks = (u32::from(frame) + 1) * 10 / 3 - u32::from(frame) * 10 / 3;
        for _ in 0..ticks {
            place.0 += f64::from(self.motion.0.step(offset.0, &tuning));
            place.1 += f64::from(self.motion.1.step(offset.1, &tuning));
        }
        offset == (0, 0) && wanted == (0.0, 0.0)
    }

    /// The ministick's offset from its centre, in the device's steps.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped to the ministick's few steps, and rounded"
    )]
    fn offset(&self) -> (i32, i32) {
        (
            self.push.0.clamp(-8.0, 7.0).round() as i32,
            self.push.1.clamp(-8.0, 7.0).round() as i32,
        )
    }
}

/// The running demo.
#[derive(Debug)]
pub(super) struct Stage {
    /// Where the pointer is, and whether it shows.
    place: Place,
    shown: bool,
    glide: Option<Glide>,
    /// The frame of the last click.
    click: Option<u16>,
    thumb: Thumb,
    /// The popover open over the window.
    popover: Option<gtk::Popover>,
    /// How much of [`TYPED`] is typed.
    typed: usize,
    /// What the joystick does in the current frame.
    posture: Posture,
}

impl Stage {
    /// The demo before its first frame.
    pub(super) fn new() -> Self {
        Self {
            place: (905.0, 690.0),
            shown: false,
            glide: None,
            click: None,
            thumb: Thumb::default(),
            popover: None,
            typed: 0,
            posture: demo::posture_at(0).clone(),
        }
    }

    /// Brings `window` to `frame`, the one after the last.
    ///
    /// # Errors
    ///
    /// What the window does not show that the frame needs.
    pub(super) fn step(&mut self, frame: u16, window: &Window) -> Result<(), String> {
        if frame == 0 {
            super::resize(window, demo::WINDOW);
            window.open_tester();
            window.imp().split_view.set_show_content(true);
        }
        if let Some(glide) = self.glide {
            self.place = glide.at(frame);
        }
        for (_, cue) in CUES.iter().filter(|(at, _)| *at == frame) {
            self.play(*cue, frame, window)?;
        }
        self.posture = demo::posture_at(frame).clone();
        if (MOUSE + 14..LEDS).contains(&frame) {
            self.work_ministick(frame, window)?;
        }
        self.type_text(frame, window)?;
        if self
            .popover
            .as_ref()
            .is_some_and(|popover| !popover.is_mapped() && !popover.is_visible())
        {
            self.popover = None;
        }
        if frame + 1 == LEDS && self.thumb.clicked.is_none() {
            return Err(format!(
                "the ministick did not reach {PROFILE}: {:?}",
                self.place
            ));
        }
        backend::show(self.posture.clone());
        Ok(())
    }

    /// Plays `cue`.
    fn play(&mut self, cue: Cue, frame: u16, window: &Window) -> Result<(), String> {
        match cue {
            Cue::Appear => self.shown = true,
            Cue::Glide(target, frames) => {
                self.glide = Some(Glide {
                    from: self.place,
                    to: self.find(target, window)?,
                    start: frame,
                    frames,
                });
            }
            Cue::OpenLed(led) => {
                self.click = Some(frame);
                let button = led_button(led, window)?;
                let popover = button.popover().ok_or("the LED has no popover")?;
                // No pointer grab: the headless compositor has no pointer.
                popover.set_autohide(false);
                button.popup();
                self.popover = Some(popover);
            }
            Cue::Choose(choice) => {
                self.click = Some(frame);
                let popover = self.popover.as_ref().ok_or("no popover is open")?;
                let toggles = find::<adw::ToggleGroup>(popover, &|_| true)
                    .ok_or("the popover has no states")?;
                let name = (0..toggles.n_toggles())
                    .filter_map(|index| toggles.toggle(index))
                    .find(|toggle| toggle.label().as_deref() == Some(choice))
                    .map(|toggle| toggle.name())
                    .ok_or_else(|| format!("the popover has no {choice}"))?;
                toggles.set_active_name(Some(&name));
            }
            Cue::ShowView(view) => {
                self.click = Some(frame);
                window.imp().view_stack.set_visible_child_name(view);
            }
            Cue::Edit(title) => {
                self.click = Some(frame);
                let row = entry_row(title, window)?;
                row.grab_focus();
                row.select_region(0, -1);
            }
        }
        Ok(())
    }

    /// The thumb steers the pointer to [`PROFILE`] and clicks it.
    fn work_ministick(&mut self, frame: u16, window: &Window) -> Result<(), String> {
        if let Some(clicked) = self.thumb.clicked {
            if frame < clicked + 5 {
                self.posture.keys.push(MOUSE_BUTTON);
            }
            if frame == clicked + 2 {
                let list = &window.imp().profile_list;
                let row = (0..)
                    .map_while(|index| list.row_at_index(index))
                    .find(|row| label(row.upcast_ref(), PROFILE).is_some())
                    .ok_or("the profile is not in the list")?;
                list.select_row(Some(&row));
            }
            return Ok(());
        }
        let list = window.imp().profile_list.clone().upcast::<gtk::Widget>();
        let name = label(&list, PROFILE).ok_or("the profile is not in the list")?;
        let target = middle(&name, window)?;
        let at_rest = self.thumb.steer(frame, &mut self.place, target);
        let (right, down) = self.thumb.offset();
        self.posture.axes.insert(0x28, MINISTICK_CENTRE + right);
        self.posture.axes.insert(0x29, MINISTICK_CENTRE + down);
        if at_rest {
            let rested = *self.thumb.rested.get_or_insert(frame);
            if frame >= rested + 9 {
                self.thumb.clicked = Some(frame);
                self.click = Some(frame);
                self.posture.keys.push(MOUSE_BUTTON);
            }
        }
        Ok(())
    }

    /// Types as much of [`TYPED`] as is due.
    fn type_text(&mut self, frame: u16, window: &Window) -> Result<(), String> {
        // Uneven strokes.
        let mut due = TYPING;
        let mut count = 0;
        for index in 0..TYPED.len() {
            if frame < due {
                break;
            }
            count = index + 1;
            due += 3 + u16::try_from(index * 7 % 5).unwrap_or_default();
        }
        if count > self.typed {
            let row = entry_row(ENTRY, window)?;
            row.set_text(&TYPED[..count]);
            row.set_position(-1);
            self.typed = count;
        }
        Ok(())
    }

    /// Where `target` is.
    fn find(&self, target: Target, window: &Window) -> Result<Place, String> {
        match target {
            Target::At(left, top) => Ok((left, top)),
            Target::Tab(name) => {
                let switcher = find::<adw::ViewSwitcher>(window, &WidgetExt::is_mapped)
                    .ok_or("the view switcher is not shown")?;
                let tab = label(switcher.upcast_ref(), name)
                    .ok_or_else(|| format!("there is no {name} tab"))?;
                middle(&tab, window)
            }
            Target::Led(led) => middle(led_button(led, window)?.upcast_ref(), window),
            Target::Entry(title) => {
                let row = entry_row(title, window)?;
                let (_, down) = middle(row.upcast_ref(), window)?;
                let bounds = row
                    .compute_bounds(window)
                    .ok_or("the entry row is not in the window")?;
                Ok((f64::from(bounds.x()) + 170.0, down + 6.0))
            }
            Target::Choice(choice) => {
                let popover = self.popover.as_ref().ok_or("no popover is open")?;
                let origin = popover_origin(popover, window).ok_or("the popover has no place")?;
                let name = label(popover.upcast_ref(), choice)
                    .ok_or_else(|| format!("the popover has no {choice}"))?;
                let (left, top) = middle_in(&name, popover.upcast_ref())?;
                Ok((origin.0 + left, origin.1 + top))
            }
        }
    }

    /// Whether `window` shows `frame` completely.
    pub(super) fn ready(&self, app: &Application, window: &Window, frame: u16) -> Readiness {
        sized(window, demo::WINDOW)?;
        check(
            self.popover
                .as_ref()
                .is_none_or(|popover| popover.width() > 0),
            "the popover is laid out",
        )?;
        let tester = window.imp().tester_open.get();
        let map = InputMap::for_device(DeviceType::X52Pro);
        demo::arrived(app, &map, &self.posture, demo::mode_at(frame), tester)?;
        check(
            !tester || window.imp().input_tester.shows_current(app),
            "the input tester shows the frame",
        )
    }

    /// Draws what is over the window in `frame`: the popover, the pointer and the caption.
    pub(super) fn draw(&self, frame: u16, snapshot: &gtk::Snapshot, window: &Window) {
        if let Some(popover) = self.popover.as_ref().filter(|popover| popover.is_mapped())
            && let Some((left, top)) = popover_origin(popover, window)
        {
            snapshot.save();
            snapshot.translate(&point(left, top));
            gtk::WidgetPaintable::new(Some(popover)).snapshot(
                snapshot,
                f64::from(popover.width()),
                f64::from(popover.height()),
            );
            snapshot.restore();
        }
        draw_caption(frame, snapshot, window);
        if self.shown {
            self.draw_pointer(frame, snapshot);
        }
    }

    fn draw_pointer(&self, frame: u16, snapshot: &gtk::Snapshot) {
        if let Some(age) = self.click.map(|click| frame.saturating_sub(click))
            && age < RING
        {
            let part = f32::from(age) / f32::from(RING);
            let ring = gsk::PathBuilder::new();
            ring.add_circle(&point(self.place.0, self.place.1), 6.0 + 16.0 * part);
            snapshot.append_stroke(
                &ring.to_path(),
                &gsk::Stroke::new(3.0),
                &gdk::RGBA::new(0.21, 0.52, 0.89, 1.0 - part),
            );
        }
        let arrow = gsk::PathBuilder::new();
        arrow.move_to(0.0, 0.0);
        for (right, down) in ARROW {
            arrow.line_to(right, down);
        }
        arrow.close();
        let arrow = arrow.to_path();
        snapshot.save();
        snapshot.translate(&point(self.place.0, self.place.1));
        let stroke = gsk::Stroke::new(3.0);
        stroke.set_line_join(gsk::LineJoin::Round);
        snapshot.append_stroke(&arrow, &stroke, &gdk::RGBA::WHITE);
        snapshot.append_fill(&arrow, gsk::FillRule::Winding, &gdk::RGBA::BLACK);
        snapshot.restore();
    }
}

/// The section at `frame`: its caption, and how much of it shows, 0 to 1.
fn caption_at(frame: u16) -> (&'static str, f32) {
    let index = SECTIONS
        .iter()
        .rposition(|(start, _)| *start <= frame)
        .unwrap_or_default();
    let (start, text) = SECTIONS[index];
    let end = SECTIONS
        .get(index + 1)
        .map_or(demo::FRAMES + FADE, |(next, _)| *next);
    let near = (frame - start + 1).min(end - frame).min(FADE);
    // The first caption is there from the first frame, which is also the video's thumbnail.
    let shown = if index == 0 && frame < FADE {
        FADE
    } else {
        near
    };
    (text, f32::from(shown) / f32::from(FADE))
}

/// Draws the caption at the bottom of the window's content.
fn draw_caption(frame: u16, snapshot: &gtk::Snapshot, window: &Window) {
    const HEIGHT: f32 = 42.0;
    const PADDING: f32 = 22.0;
    const BOTTOM: f32 = 8.0;
    let (text, shown) = caption_at(frame);
    let layout = window.create_pango_layout(Some(text));
    let mut font = pango::FontDescription::from_string("Adwaita Sans");
    font.set_weight(pango::Weight::Semibold);
    font.set_absolute_size(f64::from(20 * pango::SCALE));
    layout.set_font_description(Some(&font));
    #[expect(
        clippy::cast_precision_loss,
        reason = "window and text sizes are far below f32's exact integer range"
    )]
    let (text_width, text_height, left, width, height) = {
        let (text_width, text_height) = layout.pixel_size();
        let sidebar = window
            .imp()
            .split_view
            .sidebar()
            .map_or(0, |sidebar| sidebar.width());
        (
            text_width as f32,
            text_height as f32,
            sidebar as f32,
            (window.width() - sidebar) as f32,
            window.height() as f32,
        )
    };
    let pill = graphene::Rect::new(
        (left + (width - text_width) / 2.0 - PADDING).round(),
        height - HEIGHT - BOTTOM,
        text_width + 2.0 * PADDING,
        HEIGHT,
    );
    snapshot.push_opacity(f64::from(shown));
    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(pill, HEIGHT / 2.0));
    snapshot.append_color(&gdk::RGBA::new(0.11, 0.11, 0.13, 0.92), &pill);
    snapshot.pop();
    snapshot.save();
    snapshot.translate(&graphene::Point::new(
        pill.x() + PADDING,
        pill.y() + (HEIGHT - text_height) / 2.0,
    ));
    snapshot.append_layout(&layout, &gdk::RGBA::WHITE);
    snapshot.restore();
    snapshot.pop();
}

/// A point for a snapshot.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a point of a window, where an f32 is exact enough"
)]
fn point(left: f64, top: f64) -> graphene::Point {
    graphene::Point::new(left as f32, top as f32)
}

/// The first widget of type `T` under `root` that `wanted` accepts.
pub(super) fn find<T: IsA<gtk::Widget>>(
    root: &impl IsA<gtk::Widget>,
    wanted: &dyn Fn(&T) -> bool,
) -> Option<T> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = widget.downcast_ref::<T>().filter(|found| wanted(found)) {
            return Some(found.clone());
        }
        if let Some(found) = find(&widget, wanted) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

/// The shown label under `root` that reads `text`.
fn label(root: &gtk::Widget, text: &str) -> Option<gtk::Widget> {
    find::<gtk::Label>(root, &|label| label.label() == text && label.is_mapped()).map(Cast::upcast)
}

/// The button of the LED named `led`.
fn led_button(led: &str, window: &Window) -> Result<gtk::MenuButton, String> {
    let title = format!("{led} LED");
    find::<gtk::MenuButton>(&*window.imp().led_editor, &|button| {
        button.popover().is_some_and(|popover| {
            find::<gtk::Label>(&popover, &|label| label.label() == title).is_some()
        })
    })
    .ok_or_else(|| format!("there is no {title}"))
}

/// The shown entry row titled `title`.
fn entry_row(title: &str, window: &Window) -> Result<adw::EntryRow, String> {
    find::<adw::EntryRow>(window, &|row| row.title() == title && row.is_mapped())
        .ok_or_else(|| format!("there is no entry row {title}"))
}

/// The middle of `widget` in `window`.
fn middle(widget: &gtk::Widget, window: &Window) -> Result<Place, String> {
    middle_in(widget, window.upcast_ref())
}

/// The middle of `widget` in `root`.
fn middle_in(widget: &gtk::Widget, root: &gtk::Widget) -> Result<Place, String> {
    let centre = widget
        .compute_bounds(root)
        .ok_or("a target is not in the window")?
        .center();
    Ok((f64::from(centre.x()), f64::from(centre.y())))
}

/// Where `popover`, which has a surface of its own, is in `window`.
fn popover_origin(popover: &gtk::Popover, window: &Window) -> Option<Place> {
    let popup = popover.surface()?.dynamic_cast::<gdk::Popup>().ok()?;
    let inner = popover.surface_transform();
    let outer = window.surface_transform();
    Some((
        f64::from(popup.position_x()) + inner.0 - outer.0,
        f64::from(popup.position_y()) + inner.1 - outer.1,
    ))
}

#[cfg(test)]
mod tests;
