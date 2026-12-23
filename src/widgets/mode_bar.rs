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

use crate::profile::editor::EditorState;
use crate::profile::{ProfileKind, mode_index};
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
    let text = match (kind, selector) {
        (ProfileKind::Single, _) => {
            gettext("Same settings in every mode; the selector has no effect")
        }
        // Translators: {mode} is the number of a mode of the mode selector, 1 to 3.
        (ProfileKind::PerMode, None) => gettext("Editing mode {mode} · Selector unavailable"),
        (ProfileKind::PerMode, Some(selector)) if selector == mode => {
            gettext("Follows the mode selector")
        }
        // Translators: {mode} is the number of a mode of the mode selector, 1 to 3.
        (ProfileKind::PerMode, Some(_)) => gettext("Showing mode {mode} until the selector moves"),
    };
    text.replace("{mode}", &(mode_index(mode) + 1).to_string())
}

/// Whether the switch is on: the profile is per-mode, and no dialog asks to end that.
const fn switch_is_on(kind: ProfileKind, confirming_single: bool) -> bool {
    matches!(kind, ProfileKind::PerMode) && !confirming_single
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;
    use x52::input::Mode;

    use super::toggle_name;
    use crate::profile::ProfileId;

    #[derive(Debug, Default, gtk::CompositeTemplate)]
    #[template(resource = "/com/leinardi/gx52/ui/mode-bar.ui")]
    pub struct ModeBar {
        #[template_child]
        pub(super) per_mode_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(super) toggles: TemplateChild<adw::ToggleGroup>,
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

    impl WidgetImpl for ModeBar {}
    impl BoxImpl for ModeBar {}
}

glib::wrapper! {
    pub struct ModeBar(ObjectSubclass<imp::ModeBar>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl ModeBar {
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
        imp.toggles.set_visible(state.kind == ProfileKind::PerMode);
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
    fn the_selectors_mode_follows_it_and_another_waits_for_it() {
        assert_eq!(
            subtitle(ProfileKind::PerMode, Mode::Two, Some(Mode::Two)),
            "Follows the mode selector"
        );
        assert_eq!(
            subtitle(ProfileKind::PerMode, Mode::Three, Some(Mode::Two)),
            "Showing mode 3 until the selector moves"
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
