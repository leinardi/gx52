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

//! The shots of a run in another language: the metainfo's scenes in a window tall enough for whole
//! pages, the same pages in the narrow window, and the dialogs and guides the metainfo leaves out;
//! and the check that the language's catalog is the one on screen.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use x52::device::DeviceType;

use super::stage::find;
use super::{
    Readiness, SHOTS, Shot, check, device_ready, fully_open, pose_read, resize, show_view, sized,
    wide,
};
use crate::application::{Application, AutostartStatus, Refusal};
use crate::profile::leds::LedChoice;
use crate::widgets::{AutostartPage, PreferencesDialog, UinputPage, ZoneClockGroup, ZoneDialog};
use crate::window::Window;

/// The window size of the wide shots.
pub(super) const WIDE: (i32, i32) = (1000, 1600);

/// The window size of the narrow shots.
const NARROW: (i32, i32) = (420, 1600);

/// The window sizes of the Names page, the longest one, with every group open.
const NAMES_WIDE: (i32, i32) = (WIDE.0, 3700);
const NAMES_NARROW: (i32, i32) = (NARROW.0, 3900);

/// The height of the preferences dialog for the help pages, which scroll in its own.
const HELP_HEIGHT: i32 = 1300;

/// The place of the input tester in [`SHOTS`]: it leaves the joystick in its pose, so the shots of
/// this module that need it at rest come before it.
const TESTER: usize = SHOTS.len() - 1;

/// The shots between the metainfo's other scenes and the input tester's.
static EXTRA: [Shot; 11] = [
    Shot {
        name: "leds-narrow",
        set_up: |_, window| narrow_view(window, "leds"),
        ready: |app, window| narrow(app, window, &*window.imp().led_editor),
    },
    Shot {
        name: "mfd-narrow",
        set_up: |_, window| narrow_view(window, "mfd"),
        ready: |app, window| narrow(app, window, &*window.imp().mfd_editor),
    },
    Shot {
        name: "clocks-narrow",
        set_up: |_, window| narrow_view(window, "clocks"),
        ready: |app, window| {
            narrow(app, window, &*window.imp().clock_editor)?;
            check(
                window.imp().clock_editor.times_shown(),
                "every clock shows its time",
            )
        },
    },
    Shot {
        name: "names-all",
        set_up: |_, window| show_all_names(window, NAMES_WIDE),
        ready: |app, window| all_names(app, window, NAMES_WIDE),
    },
    Shot {
        name: "names-narrow",
        set_up: |_, window| show_all_names(window, NAMES_NARROW),
        ready: |app, window| all_names(app, window, NAMES_NARROW),
    },
    Shot {
        name: "time-zone",
        set_up: |_, window| {
            show_view(window, "clocks", WIDE);
            if let Some(group) = find::<ZoneClockGroup>(&*window.imp().clock_editor, &|_| true) {
                group.open_dialog();
            }
        },
        ready: |app, window| {
            let dialog = open_dialog::<ZoneDialog>(app, window)?;
            check(
                find::<adw::ActionRow>(&dialog, &WidgetExt::is_mapped).is_some(),
                "the time zones are listed",
            )
        },
    },
    Shot {
        name: "shortcuts",
        set_up: |app, window| open(app, window, "shortcuts"),
        ready: |app, window| open_dialog::<adw::ShortcutsDialog>(app, window).map(drop),
    },
    Shot {
        name: "about",
        set_up: |app, window| open(app, window, "about"),
        ready: |app, window| open_dialog::<adw::AboutDialog>(app, window).map(drop),
    },
    Shot {
        name: "virtual-mouse-help",
        set_up: |app, window| {
            open(app, window, "preferences");
            let _ = app
                .preferences_dialog()
                .map(|dialog| WidgetExt::activate_action(&dialog, "preferences.uinput-help", None));
        },
        ready: |app, window| subpage::<UinputPage>(app, window),
    },
    Shot {
        name: "autostart-help",
        set_up: |app, window| {
            open(app, window, "preferences");
            if let Some(dialog) = app.preferences_dialog() {
                dialog.set_content_height(HELP_HEIGHT);
                dialog.show_autostart(AutostartStatus {
                    pending: false,
                    failure: Some(Refusal::Denied),
                });
                dialog.show_autostart_help();
            }
        },
        ready: |app, window| subpage::<AutostartPage>(app, window),
    },
    // Last: the input tester, which comes next, puts the content back.
    Shot {
        name: "udev-guide",
        set_up: |_, window| {
            close_dialogs(window);
            resize(window, WIDE);
            let imp = window.imp();
            imp.udev_guide.set_device_type(DeviceType::X52Pro);
            imp.content_page.set_title(&gettext("Device Access"));
            imp.wide_title_stack.set_visible_child_name("title");
            imp.content_stack.set_visible_child_name("no-permission");
        },
        ready: |app, window| {
            device_ready(app)?;
            sized(window, wide())?;
            check(no_dialog(window), "the dialogs are closed")?;
            check(window.imp().udev_guide.is_mapped(), "the guide is mapped")?;
            whole(&*window.imp().udev_guide)
        },
    },
];

/// The input tester in the narrow window, after the wide one.
static TESTER_NARROW: Shot = Shot {
    name: "tester-narrow",
    set_up: |_, window| resize(window, NARROW),
    ready: |app, window| {
        let tester = &window.imp().input_tester;
        narrow(app, window, &**tester)?;
        // The page listens to the axes again once it is in the narrow layout, from nothing.
        pose_read(app)?;
        check(tester.shows_current(app), "the input tester shows the pose")
    },
};

/// Every shot, in order.
pub(super) fn shots() -> Vec<&'static Shot> {
    let (scenes, tester) = SHOTS.split_at(TESTER);
    scenes
        .iter()
        .chain(&EXTRA)
        .chain(tester)
        .chain(std::iter::once(&TESTER_NARROW))
        .collect()
}

/// Whether `window` shows the labels the language's catalog has: one a template sets, one Rust does.
pub(super) fn translated(window: &Window) -> Readiness {
    let expected = super::super::expected_labels().ok_or("the expected labels are known")?;
    let imp = window.imp();
    check(
        find::<gtk::Label>(&*imp.test_row, &|label| {
            label.label() == expected.test_input
        })
        .is_some(),
        "the sidebar's \"Test input\" is the catalog's translation",
    )?;
    // The popover holds the toggles whether it is open or not.
    let green = find::<gtk::MenuButton>(&*imp.led_editor, &|button| {
        button
            .popover()
            .and_then(|popover| find::<adw::ToggleGroup>(&popover, &|_| true))
            .and_then(|toggles| toggles.toggle_by_name(LedChoice::Green.id()))
            .and_then(|toggle| toggle.label())
            .is_some_and(|label| label == expected.green)
    });
    check(
        green.is_some(),
        "an LED's \"Green\" toggle is the catalog's translation",
    )
}

/// Closes the dialogs of `window`.
fn close_dialogs(window: &Window) {
    while let Some(dialog) = window.visible_dialog() {
        dialog.force_close();
    }
}

/// Whether `window` shows no dialog.
fn no_dialog(window: &Window) -> bool {
    window.visible_dialog().is_none()
}

/// Shows the view `name` alone in the narrow window.
fn narrow_view(window: &Window, name: &str) {
    close_dialogs(window);
    show_view(window, name, NARROW);
}

/// Shows the Names page in a window of `size`, with every group open.
fn show_all_names(window: &Window, size: (i32, i32)) {
    close_dialogs(window);
    show_view(window, "names", size);
}

/// Whether `window`, of `size`, shows every row of the Names page.
fn all_names(app: &Application, window: &Window, size: (i32, i32)) -> Readiness {
    device_ready(app)?;
    sized(window, size)?;
    check(no_dialog(window), "the dialogs are closed")?;
    let editor = &window.imp().names_editor;
    check(editor.is_mapped(), "the page is mapped")?;
    check(editor.rows_built(), "the name rows are built")?;
    // The rows are built when the page is shown, so the groups are opened here.
    let closed = find::<adw::ExpanderRow>(&**editor, &|group| {
        let open = group.is_expanded();
        group.set_expanded(true);
        !open
    });
    check(closed.is_none(), "every group is open")?;
    whole(&**editor)
}

/// Whether `page` is whole in the window: nothing in it is left to scroll to.
fn whole(page: &impl IsA<gtk::Widget>) -> Readiness {
    let cut = find::<gtk::ScrolledWindow>(page, &|scrolled| {
        let adjustment = scrolled.vadjustment();
        scrolled.is_mapped() && adjustment.upper() > adjustment.page_size()
    });
    check(cut.is_none(), "the whole page is in the window")
}

/// Whether the narrow window shows `page`, whole, and only it.
fn narrow(app: &Application, window: &Window, page: &impl IsA<gtk::Widget>) -> Readiness {
    device_ready(app)?;
    sized(window, NARROW)?;
    check(no_dialog(window), "the dialogs are closed")?;
    check(
        window.imp().split_view.is_collapsed(),
        "the narrow window shows one page",
    )?;
    check(page.is_mapped(), "the page is mapped")?;
    whole(page)
}

/// Opens the dialog of the application's `action` in the wide window, and no other.
fn open(app: &Application, window: &Window, action: &str) {
    close_dialogs(window);
    resize(window, WIDE);
    app.activate_action(action, None);
}

/// The dialog of type `T`, once `window` shows it completely.
fn open_dialog<T: IsA<adw::Dialog>>(app: &Application, window: &Window) -> Result<T, &'static str> {
    device_ready(app)?;
    sized(window, wide())?;
    let dialog = window
        .visible_dialog()
        .and_downcast::<T>()
        .ok_or("the dialog is open")?;
    check(dialog.upcast_ref().is_mapped(), "the dialog is mapped")?;
    check(
        fully_open(&dialog, window),
        "the dialog has finished opening",
    )?;
    Ok(dialog)
}

/// Whether the preferences dialog shows its page of type `T`, whole.
fn subpage<T: IsA<gtk::Widget>>(app: &Application, window: &Window) -> Readiness {
    let dialog = open_dialog::<PreferencesDialog>(app, window)?;
    let page = find::<T>(&dialog, &WidgetExt::is_mapped).ok_or("the page is shown")?;
    whole(&page)
}
