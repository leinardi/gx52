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

//! The simulated MFD of the MFD view, laid out as the device's display: the MODE area with SHIFT
//! and the mode numbers, three lines of 16 cells, the clock and the date, lit by the MFD
//! brightness (docs/internal/ui.md, "MFD view").

use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{glib, pango};
use x52::charset::LINE_BYTES;
use x52::input::Mode;

use crate::profile::MFD_LINES;
use crate::profile::mfd::{self, Backlight, MfdPreview};

/// The style class of a segment the display draws unlit: faint, as on the device.
const UNLIT: &str = "unlit";

/// What the date area shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DateArea {
    /// The date.
    Date,
    /// The number of the clock just picked, for a moment, as the device does.
    ClockNumber,
}

/// Lays `widget` and everything in it out as the device's glass is in every language: left to
/// right, in the font Pango picks for English. Left to the desktop's language, a Chinese desktop
/// gets digits and Latin letters of a CJK font, whose cells do not line up. GTK takes a widget's
/// direction from the default, not from its parent, so each one is set.
fn lay_out_as_glass(widget: &gtk::Widget) {
    widget.set_direction(gtk::TextDirection::Ltr);
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        let attributes = pango::AttrList::new();
        attributes.insert(pango::AttrLanguage::new(&pango::Language::from_string(
            "en",
        )));
        label.set_attributes(Some(&attributes));
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        lay_out_as_glass(&current);
        child = current.next_sibling();
    }
}

/// Draws `widget` lit or unlit.
fn light(widget: &impl IsA<gtk::Widget>, lit: bool) {
    if lit {
        widget.remove_css_class(UNLIT);
    } else {
        widget.add_css_class(UNLIT);
    }
}

mod imp {
    use std::cell::RefCell;

    use adw::subclass::prelude::*;
    use gtk::glib;
    use gtk::prelude::*;

    #[derive(Debug, Default, gtk::CompositeTemplate)]
    #[template(resource = "/com/leinardi/gx52/ui/mfd-display.ui")]
    pub struct MfdDisplay {
        #[template_child]
        pub(super) screen: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) shift: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) mode_1: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) mode_2: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) mode_3: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) lines: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) time: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) half: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) date: TemplateChild<gtk::Label>,
        /// The cells of each line, left to right.
        pub(super) cells: RefCell<Vec<Vec<gtk::Label>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MfdDisplay {
        const NAME: &'static str = "GX52MfdDisplay";
        type Type = super::MfdDisplay;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
            // One image for assistive technologies, read by its label.
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for MfdDisplay {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build_cells();
            super::lay_out_as_glass(self.screen.upcast_ref());
            // The label reads the whole display: its parts are not read one by one.
            self.screen
                .update_state(&[gtk::accessible::State::Hidden(true)]);
        }
    }

    impl WidgetImpl for MfdDisplay {}
    impl BinImpl for MfdDisplay {}
}

glib::wrapper! {
    pub struct MfdDisplay(ObjectSubclass<imp::MfdDisplay>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl MfdDisplay {
    /// Builds the 16 cells of each line.
    fn build_cells(&self) {
        let imp = self.imp();
        let cells = (0..MFD_LINES)
            .map(|_| {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 1);
                let cells: Vec<gtk::Label> = (0..LINE_BYTES)
                    .map(|_| {
                        let cell = gtk::Label::builder()
                            .label(" ")
                            .width_chars(1)
                            .css_classes(["mfd-cell"])
                            .build();
                        line.append(&cell);
                        cell
                    })
                    .collect();
                imp.lines.append(&line);
                cells
            })
            .collect();
        imp.cells.replace(cells);
    }

    /// The lines shown, one per line, and the time: what a screenshot checks before it is taken.
    pub(crate) fn shown_text(&self) -> (Vec<String>, String) {
        let imp = self.imp();
        let lines = imp
            .cells
            .borrow()
            .iter()
            .map(|cells| cells.iter().map(|cell| cell.label().to_string()).collect())
            .collect();
        (lines, imp.time.label().into())
    }

    /// Shows `preview`, with `date_area` in the date area.
    pub(crate) fn show(&self, preview: &MfdPreview, date_area: DateArea) {
        let imp = self.imp();
        light(&*imp.shift, preview.shift);
        for (mode, label) in Mode::ALL
            .into_iter()
            .zip([&*imp.mode_1, &*imp.mode_2, &*imp.mode_3])
        {
            light(label, preview.mode == Some(mode));
        }
        for (cells, line) in imp.cells.borrow().iter().zip(&preview.lines) {
            for (cell, character) in cells.iter().zip(line.chars()) {
                let text = character.to_string();
                if cell.label() != text {
                    cell.set_label(&text);
                }
            }
        }
        imp.time.set_label(&preview.time);
        imp.half.set_label(preview.half.unwrap_or_default());
        imp.half.set_visible(preview.half.is_some());
        imp.date.set_label(&match date_area {
            DateArea::Date => preview.date.clone(),
            DateArea::ClockNumber => preview.clock_flash(),
        });
        for backlight in Backlight::ALL {
            if backlight == preview.backlight {
                imp.screen.add_css_class(backlight.css_class());
            } else {
                imp.screen.remove_css_class(backlight.css_class());
            }
        }
        self.update_property(&[gtk::accessible::Property::Label(&mfd::accessible_label(
            preview,
        ))]);
    }
}
