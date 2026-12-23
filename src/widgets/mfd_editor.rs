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

//! The MFD view of the profile editor: the mode bar, the simulated display with its clock
//! switcher, the line rows, and the brightness and shift rows (docs/internal/ui.md, "MFD view").

use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::glib;
use jiff::tz::TimeZone;

use crate::profile::editor::EditorState;
use crate::profile::mfd::{self, LineSource, ShownClock};
use crate::profile::{MfdLineSource, ProfileKind, mode_names};
use crate::time;
use crate::widgets::mfd_display::DateArea;
use crate::widgets::mfd_entry::MfdEntry;
use crate::widgets::ticker::{Ticker, Ticking};
use crate::widgets::{MfdDisplay, brightness_at};

/// How long the date area shows the number of a clock just picked, as the device does.
const CLOCK_FLASH: Duration = Duration::from_secs(3);

/// The widgets of one MFD line.
#[derive(Debug)]
struct LineRow {
    /// The source of the line.
    source: adw::ComboRow,
    /// The text of a custom text line.
    text: MfdEntry,
    /// The name of the mode shown, below the first line that shows it.
    mode_name: MfdEntry,
    /// Shows the mode name on this line in every mode.
    everywhere: adw::ButtonRow,
}

/// What a custom text row lets in of an insertion: the part that fits the line.
fn text_insert(before: &str, inserted: &str, after: &str) -> String {
    mfd::accepted_insert(before, inserted, after).to_owned()
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;
    use gtk::prelude::*;
    use x52::input::Mode;

    use super::LineRow;
    use crate::profile::ProfileKind;
    use crate::profile::mfd::ShownClock;
    use crate::widgets::ticker::Ticker;
    use crate::widgets::{MfdDisplay, ModeBar};

    #[derive(Debug, Default, gtk::CompositeTemplate)]
    #[template(resource = "/com/leinardi/gx52/ui/mfd-editor.ui")]
    pub struct MfdEditor {
        #[template_child]
        pub(super) mode_bar: TemplateChild<ModeBar>,
        #[template_child]
        pub(super) display: TemplateChild<MfdDisplay>,
        #[template_child]
        pub(super) clock_toggles: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub(super) lines_group: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub(super) brightness_scale: TemplateChild<gtk::Scale>,
        #[template_child]
        pub(super) brightness_value: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) shift_row: TemplateChild<adw::SwitchRow>,
        /// The rows of each line.
        pub(super) rows: RefCell<Vec<LineRow>>,
        /// The profile kind whose sources the line rows list.
        pub(super) sources_for: Cell<Option<ProfileKind>>,
        /// The mode shown, whose name the entry below a mode name line edits.
        pub(super) mode: Cell<Option<Mode>>,
        /// The clock the display shows: the user's choice, never the device's.
        pub(super) clock: Cell<ShownClock>,
        /// The minute tick of the display.
        pub(super) ticker: Ticker,
        /// The timer that ends the flash of a picked clock's number in the date area.
        pub(super) flash: RefCell<Option<glib::SourceId>>,
        /// Set while the editor shows a state itself, so the change is not taken as the user's.
        pub(super) syncing: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MfdEditor {
        const NAME: &'static str = "GX52MfdEditor";
        type Type = super::MfdEditor;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            ModeBar::ensure_type();
            MfdDisplay::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for MfdEditor {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.build_line_rows();
            obj.setup_rows();
            // The zone is read once now, so the display is complete the first time it is shown.
            Ticker::tick(&*obj);
        }
    }

    impl WidgetImpl for MfdEditor {
        fn map(&self) {
            self.parent_map();
            Ticker::tick(&*self.obj());
        }

        fn unmap(&self) {
            self.ticker.stop();
            self.parent_unmap();
        }
    }

    impl BinImpl for MfdEditor {}
}

glib::wrapper! {
    pub struct MfdEditor(ObjectSubclass<imp::MfdEditor>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl MfdEditor {
    /// Builds the source and text rows of each line.
    fn build_line_rows(&self) {
        let imp = self.imp();
        let rows = (0..crate::profile::MFD_LINES)
            .map(|line| {
                let number = (line + 1).to_string();
                let source = adw::ComboRow::builder()
                    // Translators: {number} is the number of an MFD line, 1 to 3.
                    .title(gettext("Line {number}").replace("{number}", &number))
                    .build();
                let text = adw::EntryRow::builder()
                    // Translators: {number} is the number of an MFD line, 1 to 3.
                    .title(gettext("Line {number} text").replace("{number}", &number))
                    .build();
                let text = MfdEntry::new(
                    text,
                    text_insert,
                    glib::clone!(
                        #[weak(rename_to = editor)]
                        self,
                        #[upgrade_or]
                        true,
                        move || editor.imp().syncing.get()
                    ),
                );
                let mode_name = MfdEntry::new(
                    adw::EntryRow::new(),
                    mfd::accepted_name_insert,
                    glib::clone!(
                        #[weak(rename_to = editor)]
                        self,
                        #[upgrade_or]
                        true,
                        move || editor.imp().syncing.get()
                    ),
                );
                let everywhere = adw::ButtonRow::builder()
                    .title(gettext("Show the Mode Name in Every Mode"))
                    .build();
                self.connect_line(line, &source, text.row());
                self.connect_mode_name(line, &source, mode_name.row(), &everywhere);
                for row in [
                    source.upcast_ref::<gtk::Widget>(),
                    text.row().upcast_ref(),
                    mode_name.row().upcast_ref(),
                    everywhere.upcast_ref(),
                ] {
                    imp.lines_group.add(row);
                }
                LineRow {
                    source,
                    text,
                    mode_name,
                    everywhere,
                }
            })
            .collect();
        imp.rows.replace(rows);
    }

    /// Sends the changes of line `line`'s rows to the application.
    fn connect_line(&self, line: usize, source: &adw::ComboRow, text: &adw::EntryRow) {
        source.connect_selected_notify(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |row| {
                if editor.imp().syncing.get() {
                    return;
                }
                let picked = editor
                    .imp()
                    .sources_for
                    .get()
                    .and_then(|kind| LineSource::at(kind, row.selected()));
                if let Some(picked) = picked
                    && let Some(app) = crate::widgets::app_of(&editor)
                {
                    app.set_mfd_source(line, picked);
                }
            }
        ));
        text.connect_changed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |row| {
                if editor.imp().syncing.get() {
                    return;
                }
                if let Some(app) = crate::widgets::app_of(&editor) {
                    app.set_mfd_text(line, row.text().into());
                }
            }
        ));
    }

    /// Sends the name typed below line `line` to the application, and the press of its button.
    fn connect_mode_name(
        &self,
        line: usize,
        source: &adw::ComboRow,
        name: &adw::EntryRow,
        everywhere: &adw::ButtonRow,
    ) {
        name.connect_changed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |row| {
                let imp = editor.imp();
                if imp.syncing.get() {
                    return;
                }
                if let Some(mode) = imp.mode.get()
                    && let Some(app) = crate::widgets::app_of(&editor)
                {
                    app.set_mode_name(mode, &row.text());
                }
            }
        ));
        everywhere.connect_activated(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            #[weak]
            source,
            move |_| {
                // The button goes once it is done: the focus stays at its line.
                source.grab_focus();
                if let Some(app) = crate::widgets::app_of(&editor) {
                    app.show_mode_name_everywhere(line);
                }
            }
        ));
    }

    /// Sends the clock switcher, brightness and shift rows' changes on.
    fn setup_rows(&self) {
        let imp = self.imp();
        imp.clock_toggles.connect_active_name_notify(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |toggles| {
                let name = toggles.active_name();
                let picked = ShownClock::ALL
                    .into_iter()
                    .find(|clock| name.as_deref() == Some(clock.number().to_string().as_str()));
                if let Some(clock) = picked {
                    editor.imp().clock.set(clock);
                    editor.flash_clock_number();
                }
            }
        ));
        imp.brightness_scale.connect_value_changed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |scale| {
                if editor.imp().syncing.get() {
                    return;
                }
                if let Some(brightness) = brightness_at(scale.value())
                    && let Some(app) = crate::widgets::app_of(&editor)
                {
                    app.set_mfd_brightness(brightness);
                }
            }
        ));
        imp.shift_row.connect_active_notify(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |row| {
                if editor.imp().syncing.get() {
                    return;
                }
                if let Some(app) = crate::widgets::app_of(&editor) {
                    app.set_shift(row.is_active());
                }
            }
        ));
    }

    /// Lists the sources of a `kind` profile in every line row, unless they list them already. The
    /// caller is syncing and selects each line's source next, so a row never picks from another
    /// list than the one it shows.
    fn list_sources(&self, kind: ProfileKind) {
        let imp = self.imp();
        if imp.sources_for.replace(Some(kind)) == Some(kind) {
            return;
        }
        let labels: Vec<String> = LineSource::for_kind(kind)
            .iter()
            .map(|source| source.label())
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        for row in imp.rows.borrow().iter() {
            row.source.set_model(Some(&gtk::StringList::new(&labels)));
        }
    }

    /// Shows `state`.
    pub(crate) fn show(&self, state: &EditorState) {
        let imp = self.imp();
        imp.mode_bar.show(state);
        let settings = &state.settings;
        imp.syncing.set(true);
        self.list_sources(state.kind);
        imp.mode.set(Some(state.mode));
        let name_title = gettext(
            // Translators: {mode} is the number of a mode of the mode selector, 1 to 3.
            "Name of mode {mode} (optional)",
        )
        .replace("{mode}", &mfd::mode_number(state.mode));
        let name_line = mode_names::name_line(settings);
        for (index, (row, line)) in imp
            .rows
            .borrow()
            .iter()
            .zip(&settings.mfd_lines)
            .enumerate()
        {
            let source = LineSource::of(line);
            let position = source
                .position(state.kind)
                .unwrap_or(gtk::INVALID_LIST_POSITION);
            row.source.set_selected(position);
            let text = match line {
                MfdLineSource::Text(text) => text.as_str(),
                MfdLineSource::Empty
                | MfdLineSource::ProfileName
                | MfdLineSource::LastButton
                | MfdLineSource::ModeName => "",
            };
            // Only a different text is set: setting it again would move the cursor.
            let entry = row.text.row();
            if entry.text() != text {
                entry.set_text(text);
            }
            entry.set_visible(source == LineSource::CustomText);
            row.text.show_info(text);
            let names_mode = name_line == Some(index);
            let entry = row.mode_name.row();
            entry.set_title(&name_title);
            entry.set_visible(names_mode);
            row.mode_name
                .show_name(state.mode_names.get(state.mode).unwrap_or_default());
            row.everywhere
                .set_visible(names_mode && !state.mode_name_everywhere[index]);
        }
        let level = settings.mfd_brightness.level();
        imp.brightness_scale.set_value(f64::from(level));
        imp.shift_row.set_active(settings.shift);
        imp.syncing.set(false);
        imp.brightness_value.set_label(&level.to_string());
        imp.shift_row.set_visible(state.device_type.has_shift());
        self.refresh_display();
    }

    /// The MFD preview.
    pub(crate) fn display(&self) -> MfdDisplay {
        self.imp().display.get()
    }

    /// Shows the display again: the dynamic lines and the time follow the device and the clock.
    pub(crate) fn refresh_display(&self) {
        let imp = self.imp();
        let Some(zone) = imp.ticker.zone() else {
            // The zone is read when the editor is mapped; the display waits for it.
            return;
        };
        let Some(app) = crate::widgets::app_of(self) else {
            return;
        };
        let date_area = if imp.flash.borrow().is_some() {
            DateArea::ClockNumber
        } else {
            DateArea::Date
        };
        if let Some(preview) = app.mfd_preview(imp.clock.get(), time::now(), &zone, None) {
            imp.display.show(&preview, date_area);
        }
    }

    /// Shows the number of the clock just picked in the date area for a moment, then the date
    /// again.
    fn flash_clock_number(&self) {
        let source = glib::timeout_add_local_once(
            CLOCK_FLASH,
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move || {
                    // The timer has fired: it is no longer there to remove.
                    editor.imp().flash.take();
                    editor.refresh_display();
                }
            ),
        );
        if let Some(previous) = self.imp().flash.replace(Some(source)) {
            previous.remove();
        }
        self.refresh_display();
    }
}

impl Ticking for MfdEditor {
    fn ticker(&self) -> &Ticker {
        &self.imp().ticker
    }

    fn on_tick(&self, _zone: &TimeZone) {
        self.refresh_display();
    }
}
