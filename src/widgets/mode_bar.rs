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

//! The mode bar: whether the profile has separate settings for each mode and, when it does, the
//! mode shown, which follows the selector on the stick until another one is picked
//! (docs/internal/ui.md, "Mode bar").

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::glib;
use x52::input::Mode;

use crate::i18n::fill;
use crate::profile::ProfileKind;
use crate::profile::editor::EditorState;
use crate::profile::mfd::mode_number;
use crate::profile::mode_names::ModeNames;
use crate::widgets::RowAction;
use crate::window::Window;

/// The name of `mode`'s toggle.
const fn toggle_name(mode: Mode) -> &'static str {
    match mode {
        Mode::One => "1",
        Mode::Two => "2",
        Mode::Three => "3",
    }
}

/// What the switch row says below its title: which mode's settings are shown and why, for the
/// mode selector at `selector` (`None` while its position is not known).
fn subtitle(kind: ProfileKind, mode: Mode, selector: Option<Mode>) -> String {
    match (kind, selector) {
        (ProfileKind::Single, _) => {
            gettext("Same settings in every mode; the selector has no effect")
        }
        (ProfileKind::PerMode, None) => fill(
            // Translators: {mode} is the number of a mode of the mode selector, 1 to 3.
            &gettext("Editing mode {mode} · Selector unavailable"),
            &[("mode", &mode_number(mode))],
        ),
        (ProfileKind::PerMode, Some(selector)) if selector == mode => {
            gettext("Follows the mode selector")
        }
        (ProfileKind::PerMode, Some(selector)) => fill(
            // Translators: {mode} is the number of the mode shown and {selector} the number of the
            // mode the selector on the joystick is at, both 1 to 3.
            &gettext("Previewing mode {mode} · Selector at mode {selector}"),
            &[
                ("mode", &mode_number(mode)),
                ("selector", &mode_number(selector)),
            ],
        ),
    }
}

/// Whether the switch is on: the profile is per-mode, and no dialog asks to end that.
const fn switch_is_on(kind: ProfileKind, confirming_single: bool) -> bool {
    matches!(kind, ProfileKind::PerMode) && !confirming_single
}

/// What the toggle of one mode shows: its number and its name, or "Mode 2" without a name.
#[derive(Debug)]
struct ModeToggle {
    /// The mode.
    mode: Mode,
    /// The toggle.
    toggle: adw::Toggle,
    /// The number and the name, one above the other in the narrow window.
    content: gtk::Box,
    /// "2", or "Mode 2" without a name.
    number: gtk::Label,
    /// The name, shortened in the middle, so names with the same start stay apart.
    name: gtk::Label,
}

impl ModeToggle {
    /// Fills `toggle` for `mode`.
    fn new(mode: Mode, toggle: adw::Toggle) -> Self {
        let number = gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let name = gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        let content = gtk::Box::builder()
            .halign(gtk::Align::Center)
            // Keeps a long name off the edges of its toggle.
            .margin_start(4)
            .margin_end(4)
            .build();
        content.append(&number);
        content.append(&name);
        toggle.set_child(Some(&content));
        Self {
            mode,
            toggle,
            content,
            number,
            name,
        }
    }

    /// Shows the mode's name in `names`.
    fn show(&self, names: &ModeNames) {
        let name = names.get(self.mode);
        let full = names.full(self.mode);
        self.number.set_label(&if name.is_some() {
            mode_number(self.mode)
        } else {
            full.clone()
        });
        self.name.set_label(name.unwrap_or_default());
        self.name.set_visible(name.is_some());
        // The tooltip is markup, and only says more than the toggle when it has a name.
        self.toggle.set_tooltip(&if name.is_some() {
            glib::markup_escape_text(&full)
        } else {
            glib::GString::new()
        });
        self.tell_screen_readers(&full);
    }

    /// Makes `full` the toggle's name for screen readers. A toggle with a child of its own is
    /// labelled by the group's hidden label, which has no text, and described by its tooltip, which
    /// would only repeat the name.
    fn tell_screen_readers(&self, full: &str) {
        let button = self
            .content
            .parent()
            .filter(|widget| widget.accessible_role() == gtk::AccessibleRole::Radio);
        if let Some(button) = button {
            button.reset_relation(gtk::AccessibleRelation::LabelledBy);
            button.reset_property(gtk::AccessibleProperty::Description);
            button.update_property(&[gtk::accessible::Property::Label(full)]);
        }
    }

    /// Puts the name below the number in the narrow window, next to it otherwise.
    fn set_narrow(&self, narrow: bool) {
        self.content.set_orientation(if narrow {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        });
        self.content.set_spacing(if narrow { 0 } else { 6 });
    }
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;
    use x52::input::Mode;

    use super::{ModeToggle, toggle_name};
    use crate::profile::ProfileId;
    use crate::window::Window;

    #[derive(Debug, Default, gtk::CompositeTemplate)]
    #[template(resource = "/com/leinardi/gx52/ui/mode-bar.ui")]
    pub struct ModeBar {
        #[template_child]
        pub(super) per_mode_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) modes_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) toggles: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub(super) name_button: TemplateChild<gtk::Button>,
        /// The content of the toggles.
        pub(super) mode_toggles: RefCell<Vec<ModeToggle>>,
        /// The handler that follows the window's breakpoint, which outlives the bar.
        pub(super) breakpoint: RefCell<Option<(glib::WeakRef<Window>, glib::SignalHandlerId)>>,
        /// The profile shown.
        pub(super) profile: RefCell<Option<ProfileId>>,
        /// Set while the bar shows a state itself, so the change is not taken as the user's.
        pub(super) syncing: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ModeBar {
        const NAME: &'static str = "GX52ModeBar";
        type Type = super::ModeBar;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ModeBar {
        fn constructed(&self) {
            self.parent_constructed();
            let mode_toggles = Mode::ALL
                .into_iter()
                .filter_map(|mode| {
                    let toggle = self.toggles.toggle_by_name(toggle_name(mode))?;
                    Some(ModeToggle::new(mode, toggle))
                })
                .collect();
            self.mode_toggles.replace(mode_toggles);
            self.name_button.connect_clicked(glib::clone!(
                #[weak(rename_to = bar)]
                self.obj(),
                move |_| {
                    if let Some(window) = bar.root().and_downcast::<Window>()
                        && let Some(app) = window.app()
                    {
                        window.reveal_mode_name(app.shown_mode());
                    }
                }
            ));
            self.per_mode_row.connect_active_notify(glib::clone!(
                #[weak(rename_to = bar)]
                self.obj(),
                move |row| {
                    if !bar.imp().syncing.get() {
                        bar.change_kind(row.is_active());
                    }
                }
            ));
            self.toggles.connect_active_name_notify(glib::clone!(
                #[weak(rename_to = bar)]
                self.obj(),
                move |toggles| {
                    if bar.imp().syncing.get() {
                        return;
                    }
                    let name = toggles.active_name();
                    let picked = Mode::ALL
                        .into_iter()
                        .find(|mode| name.as_deref() == Some(toggle_name(*mode)));
                    if let Some(mode) = picked
                        && let Some(app) = crate::widgets::app_of(&bar)
                    {
                        app.pick_editing_mode(mode);
                    }
                }
            ));
        }
    }

    impl WidgetImpl for ModeBar {
        fn root(&self) {
            self.parent_root();
            let Some(window) = self.obj().root().and_downcast::<Window>() else {
                return;
            };
            let handler = window.connect_current_breakpoint_notify(glib::clone!(
                #[weak(rename_to = bar)]
                self.obj(),
                move |window| bar.set_narrow(window.current_breakpoint().is_some())
            ));
            self.obj().set_narrow(window.current_breakpoint().is_some());
            self.breakpoint.replace(Some((window.downgrade(), handler)));
        }

        fn unroot(&self) {
            if let Some((window, handler)) = self.breakpoint.take()
                && let Some(window) = window.upgrade()
            {
                window.disconnect(handler);
            }
            self.parent_unroot();
        }
    }
    impl BoxImpl for ModeBar {}
}

glib::wrapper! {
    pub struct ModeBar(ObjectSubclass<imp::ModeBar>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl ModeBar {
    /// Hides the button that leads to the mode names: the bar is in the view that has them.
    pub(crate) fn hide_name_button(&self) {
        self.imp().name_button.set_visible(false);
    }

    /// Lays the toggles out for the narrow window, or the wide one.
    fn set_narrow(&self, narrow: bool) {
        for toggle in self.imp().mode_toggles.borrow().iter() {
            toggle.set_narrow(narrow);
        }
    }

    /// Shows `state`'s kind and mode.
    pub(crate) fn show(&self, state: &EditorState) {
        let imp = self.imp();
        imp.profile.replace(Some(state.profile.clone()));
        let window = self.root().and_downcast::<Window>();
        let confirming = window
            .as_ref()
            .is_some_and(|window| window.is_confirming_single(&state.profile));
        imp.syncing.set(true);
        imp.per_mode_row
            .set_active(switch_is_on(state.kind, confirming));
        imp.toggles.set_active_name(Some(toggle_name(state.mode)));
        imp.syncing.set(false);
        for toggle in imp.mode_toggles.borrow().iter() {
            toggle.show(&state.mode_names);
        }
        imp.modes_box
            .set_visible(state.kind == ProfileKind::PerMode);
        let subtitle = subtitle(state.kind, state.mode, state.selector);
        let previous = imp.per_mode_row.subtitle().unwrap_or_default();
        if previous == subtitle.as_str() {
            return;
        }
        imp.per_mode_row.set_subtitle(&subtitle);
        // Three views have a bar: only the one the user is at tells about the change.
        if !previous.is_empty()
            && self.is_mapped()
            && window.is_some_and(|window| window.is_active())
        {
            self.announce(&subtitle, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    /// Gives the profile separate settings for each mode, or asks before it drops them.
    fn change_kind(&self, per_mode: bool) {
        let id = self.imp().profile.borrow().clone();
        if let (Some(window), Some(id)) = (self.root().and_downcast::<Window>(), id) {
            let action = if per_mode {
                RowAction::UsePerMode
            } else {
                RowAction::UseSingle
            };
            window.run_row_action(action, &id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_profile_says_the_selector_has_no_effect() {
        for selector in [None, Some(Mode::One), Some(Mode::Three)] {
            assert_eq!(
                subtitle(ProfileKind::Single, Mode::One, selector),
                "Same settings in every mode; the selector has no effect"
            );
        }
    }

    #[test]
    fn another_mode_than_the_selectors_is_a_preview() {
        assert_eq!(
            subtitle(ProfileKind::PerMode, Mode::Two, Some(Mode::Two)),
            "Follows the mode selector"
        );
        assert_eq!(
            subtitle(ProfileKind::PerMode, Mode::Three, Some(Mode::Two)),
            "Previewing mode 3 · Selector at mode 2"
        );
    }

    #[test]
    fn an_unknown_selector_is_said_for_the_default_and_a_picked_mode() {
        assert_eq!(
            subtitle(ProfileKind::PerMode, Mode::One, None),
            "Editing mode 1 · Selector unavailable"
        );
        assert_eq!(
            subtitle(ProfileKind::PerMode, Mode::Two, None),
            "Editing mode 2 · Selector unavailable"
        );
    }

    #[test]
    fn the_switch_is_off_while_its_dialog_is_open() {
        assert!(switch_is_on(ProfileKind::PerMode, false));
        assert!(!switch_is_on(ProfileKind::PerMode, true));
        assert!(!switch_is_on(ProfileKind::Single, false));
    }
}
