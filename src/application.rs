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
//
// Adapted from gtk-rs-skills/skills/gtk-rs-new-app/assets/template/src/application.rs at 42eb5e9,
// originally MIT-licensed, Copyright (c) 2026 Roberto Leinardi

//! The `AdwApplication` subclass: application actions, accelerators, the About dialog, and the
//! device service, whose events it turns into the device status the windows show.

use std::path::PathBuf;

use adw::{prelude::*, subclass::prelude::*};
use gettextrs::gettext;
use gtk::{gio, glib};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use x52::device::DeviceType;
use x52::input::{AxisValues, HeldInputs, Input, InputMap, Mode};
use x52::state::DeviceState;

use crate::config;
use crate::device::mouse_loop::MouseStatus;
use crate::device::notch::{self, HoldTimer, NOTCH_HOLD, NotchHold};
use crate::device::reader::HeldChange;
use crate::device::status::DeviceStatus;
use crate::device::{DeviceEvent, DeviceService, access};
use crate::i18n::join_list;
use crate::model::{ProfileObject, splice};
use crate::preferences;
use crate::profile::legacy::{self, FileWriter};
use crate::profile::mfd::{self, MfdPreview, ShownClock};
use crate::profile::startup::{self, ImportOutcome};
use crate::profile::store::{Entry, LoadReport, ProfileStore};
use crate::profile::{
    self, LiveValues, MfdLineSource, Profile, ProfileId, ProfileKind, active, list, order,
};
use crate::screenshots::{self, ScreenshotBackend};
use crate::time::{self, AppClock};
use crate::widgets::PreferencesDialog;
use crate::window::{self, Window};

mod autostart;
mod background;
mod clocks;
mod editing;
mod persistence;

pub(crate) use self::autostart::{AutostartStatus, Refusal};
pub(crate) use self::persistence::RenameProblem;

/// The settings key that records the one-time GX52 0.7 import as done.
const LEGACY_IMPORT_DONE: &str = "legacy-import-done";

/// The settings key with the type of the last device seen, whose profiles are shown while no
/// device is connected.
const LAST_DEVICE_TYPE: &str = "last-device-type";

/// A running profile import: see [`Application::begin_profile_import`].
pub(crate) struct ImportGuard(glib::WeakRef<Application>);

impl Drop for ImportGuard {
    fn drop(&mut self) {
        if let Some(app) = self.0.upgrade() {
            app.imp().importing.set(false);
        }
    }
}

/// Marks the legacy import's plan completed once the imported settings and the done flag are on
/// disk, so an exit before that point runs the plan again at the next start instead of losing the
/// settings.
fn finish_legacy_import(plan: legacy::Plan) {
    glib::spawn_future_local(async move {
        let finished = gio::spawn_blocking(move || {
            // Waits for the settings backend to write the pending changes.
            gio::Settings::sync();
            startup::finish_import(&profile::config_dir(), &plan, &mut FileWriter);
        })
        .await;
        if finished.is_err() {
            tracing::error!("The task completing the GX52 0.7 import panicked");
        }
    });
}

/// The version of Cargo.toml and meson.build until the release workflow sets the first one
/// (docs/internal/release.md, "One version source").
const UNRELEASED_VERSION: &str = "0.0.0";

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use adw::{prelude::*, subclass::prelude::*};
    use gettextrs::gettext;
    use gtk::{gio, glib};
    use x52::input::{AxisValues, HeldInputs, Mode};

    use crate::device::notch::NotchHold;
    use crate::profile::names::{NameGenerations, NamesUndo};

    use super::autostart::{AutostartSync, HIDDEN, Instance, Launch};
    use crate::config;
    use crate::device::status::DeviceStatus;
    use crate::device::{CurrentSelection, DeviceService};
    use crate::profile::ProfileId;
    use crate::profile::clocks::ZoneMemory;
    use crate::profile::editing::EditingMode;
    use crate::profile::mfd::TextDrafts;
    use crate::profile::removals::Removals;
    use crate::profile::reservations::Reservations;
    use crate::profile::store::ProfileStore;
    use crate::profile::undo::SettingsUndo;
    use crate::profile::writes::WriteQueue;
    use crate::tray::{ModelSlot, TrayHandle, TrayLifecycle, TrayMessage, TrayModel};
    use crate::widgets::PreferencesDialog;
    use crate::window::{Placement, Window};
    use crate::zones::ZoneEntry;

    #[derive(Debug, Default)]
    pub struct Application {
        /// The running device service, from `startup` to `shutdown`.
        pub(crate) device: RefCell<Option<DeviceService>>,
        /// What the windows show about the device.
        pub(crate) device_status: Cell<DeviceStatus>,
        /// The app's settings, from `startup`.
        pub(crate) settings: OnceCell<gio::Settings>,
        /// The profiles, once loaded.
        pub(crate) profiles: RefCell<Option<ProfileStore>>,
        /// The selected device's mode: the last one reported, kept while the evdev node is
        /// reopened, cleared when the device goes.
        pub(crate) active_mode: Cell<Option<Mode>>,
        /// The mode picked in the mode bar, shown instead of the active mode.
        pub(crate) editing_mode: Cell<EditingMode>,
        /// The selection the device events are followed for; events of an earlier one are
        /// dropped.
        pub(crate) selection: Cell<CurrentSelection>,
        /// Messages for a toast, kept until a window can show them.
        pub(crate) pending_toasts: RefCell<Vec<adw::Toast>>,
        /// Whether a profile import is running, from the file chooser to the write.
        pub(crate) importing: Cell<bool>,
        /// The profile and mode last logged as applied, so a push logs only when they change.
        pub(crate) last_logged: RefCell<Option<(ProfileId, Mode)>>,
        /// The buttons and POV 1 directions held on the selected device.
        pub(crate) held: RefCell<HeldInputs>,
        /// The wheel notch the "Last button" line holds after its release.
        pub(crate) notch: Cell<NotchHold>,
        /// The timer that ends the hold of [`Self::notch`].
        pub(crate) notch_timer: RefCell<Option<glib::SourceId>>,
        /// How many names edits each set of mode settings has had, for the Undo of Copy and
        /// Clear.
        pub(crate) name_generations: RefCell<NameGenerations>,
        /// The last Copy or Clear of names and its toast, while its Undo can still apply.
        pub(crate) names_undo: RefCell<Option<(NamesUndo, adw::Toast)>>,
        /// The last change of all the mode settings of a profile and its toast, while its Undo can
        /// still apply.
        pub(crate) settings_undo: RefCell<Option<(SettingsUndo, adw::Toast)>>,
        /// The window whose Names view waits for a press on the device to find a control.
        pub(crate) finding: RefCell<Option<glib::WeakRef<Window>>>,
        /// The other axes of the selected device, known only while an input tester listens.
        pub(crate) axes: RefCell<AxisValues>,
        /// How many input testers are shown; the reader reports the axes while there is one.
        pub(crate) axis_listeners: Cell<u32>,
        /// Whether the set last pushed has a "last button" MFD line, so a change of the held
        /// inputs pushes only when the device shows it.
        pub(crate) shows_last_button: Cell<bool>,
        /// The shown device type's profiles, as the profile list shows them.
        pub(crate) profile_list: OnceCell<gio::ListStore>,
        /// Every pending save, delete and create.
        pub(crate) writes: RefCell<WriteQueue>,
        /// The names of profiles not in the store yet, or removed until their file is gone.
        pub(crate) reservations: RefCell<Reservations>,
        /// The running debounce timers, by profile.
        pub(crate) debounces: RefCell<BTreeMap<ProfileId, glib::SourceId>>,
        /// Holds the application while the write queue is busy.
        pub(crate) hold: RefCell<Option<gio::ApplicationHoldGuard>>,
        /// The logout inhibition taken at the end of the session while profiles are saved.
        pub(crate) inhibit_cookie: Cell<Option<u32>>,
        /// The removed profiles whose removal can still be undone.
        pub(crate) removals: RefCell<Removals>,
        /// The profiles whose last save failed, so the failure is reported once.
        pub(crate) failed_saves: RefCell<BTreeSet<ProfileId>>,
        /// The default profiles whose damaged file the user chose to keep this session.
        pub(crate) declined_replacements: RefCell<BTreeSet<ProfileId>>,
        /// Whether the window closed or the session is ending with writes pending, until the
        /// queue is idle or a window opens again: no dialog asks anything meanwhile.
        pub(crate) draining: Cell<bool>,
        /// The text of the custom text MFD lines switched to another source this session.
        pub(crate) text_drafts: RefCell<TextDrafts>,
        /// The time zones clocks 2 and 3 left this session, by profile and clock.
        pub(crate) zone_memory: RefCell<ZoneMemory>,
        /// The preferences dialog while it is open, so the action shows it instead of a second.
        pub(crate) preferences_dialog: glib::WeakRef<PreferencesDialog>,
        /// The zones of the search dialog, once read.
        pub(crate) zone_catalog: RefCell<Option<Arc<[ZoneEntry]>>>,
        /// Keeps the application running while it runs in the background with no window.
        pub(crate) background_hold: RefCell<Option<gio::ApplicationHoldGuard>>,
        /// Whether Quit was chosen: closing the window then ends the application, and the tray
        /// is gone. A launch calls it off.
        pub(crate) quitting: Cell<bool>,
        /// The tray, while "Run in Background" is on.
        pub(crate) tray: RefCell<TrayLifecycle<TrayHandle>>,
        /// Where every tray sends its clicks, from `startup`.
        pub(crate) tray_actions: OnceCell<async_channel::Sender<TrayMessage>>,
        /// What the tray reads its menu from.
        pub(crate) tray_model: ModelSlot,
        /// The model last published to the tray, so an unchanged one is not sent again.
        pub(crate) tray_published: RefCell<Option<TrayModel>>,
        /// The activation token of the tray click that asked for the window, for its next
        /// presentation.
        pub(crate) startup_id: RefCell<Option<String>>,
        /// The autostart entry requests to the Background portal.
        pub(crate) autostart: RefCell<AutostartSync>,
        /// Holds the application while a Background portal request runs.
        pub(crate) portal_hold: RefCell<Option<gio::ApplicationHoldGuard>>,
        /// Whether the host build registered its app id with the portals.
        pub(crate) portal_registered: Cell<bool>,
        /// Why the last Start on Login enable was refused, until something turns it off.
        pub(crate) autostart_failure: Cell<Option<super::Refusal>>,
        /// Whether the refusal waits for the window's banner: no preferences showed it.
        pub(crate) autostart_notice: Cell<bool>,
        /// What the last window showed when it closed, for the next one: a window reopened from
        /// the background shows it again (docs/internal/ui.md, "Start-up").
        pub(crate) window_placement: RefCell<Option<Placement>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Application {
        const NAME: &'static str = "GX52Application";
        type Type = super::Application;
        type ParentType = adw::Application;
    }

    impl ObjectImpl for Application {}

    impl ApplicationImpl for Application {
        // Runs once per process: register actions and accelerators here.
        fn startup(&self) {
            // Chain up first: it initializes GTK and libadwaita (locale, styles, icons,
            // shortcuts), so translated strings are only looked up after it.
            self.parent_startup();
            glib::set_application_name(&gettext("GX52"));
            gtk::Window::set_default_icon_name(config::APP_ID);
            let app = self.obj();
            app.setup_actions();
            app.setup_settings();
            app.setup_background();
            app.refresh_autostart();
            app.connect_query_end(super::Application::on_query_end);
            if crate::screenshots::active() {
                crate::screenshots::pin_look();
            }
            app.start_device_service();
            app.load_profiles();
        }

        // Runs in the primary instance for every command-line launch, its own and the ones a
        // second launch forwards; a D-Bus activation goes to `activate` directly.
        fn command_line(&self, command_line: &gio::ApplicationCommandLine) -> glib::ExitCode {
            let instance = if command_line.is_remote() {
                Instance::Forwarded
            } else {
                Instance::Primary
            };
            let hidden = command_line.options_dict().contains(HIDDEN);
            self.obj().launch(Launch { instance, hidden });
            glib::ExitCode::SUCCESS
        }

        // Runs on every launch, including a second launch of the single instance:
        // present the existing window instead of opening a new one.
        fn activate(&self) {
            self.parent_activate();
            let app = self.obj();
            let window = app.active_window().unwrap_or_else(|| {
                let window = Window::new(&app);
                if let Some(placement) = app.imp().window_placement.take() {
                    window.restore(placement);
                }
                window.set_profiles(&app.profile_list());
                window.upcast()
            });
            app.imp().draining.set(false);
            if let Some(startup_id) = app.imp().startup_id.take() {
                // Ends the launch the tray host started for the click, and grants the focus.
                window.set_startup_id(&startup_id);
            }
            window.present();
            app.back_from_background();
            app.show_pending_toasts();
            if crate::screenshots::active()
                && let Some(window) = window.downcast_ref::<Window>()
            {
                crate::screenshots::capture::start(&app, window);
            }
        }

        fn shutdown(&self) {
            // The hold keeps the application alive until the queue is idle; only a forced end
            // gets here with work pending.
            if !self.obj().writes_idle() {
                tracing::warn!("Exiting with profile changes not written");
            }
            self.obj().stop_tray();
            // Returns at once: the device threads are joined on a thread of their own.
            if let Some(device) = self.device.take() {
                device.shutdown();
            }
            self.parent_shutdown();
        }
    }

    impl GtkApplicationImpl for Application {}
    impl AdwApplicationImpl for Application {}
}

glib::wrapper! {
    pub struct Application(ObjectSubclass<imp::Application>)
        @extends adw::Application, gtk::Application, gio::Application,
        @implements gio::ActionGroup, gio::ActionMap;
}

impl Application {
    pub fn new() -> Self {
        let mut flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
        if screenshots::active() {
            // A running GX52 Devel neither takes the run's command line nor sees its window.
            flags |= gio::ApplicationFlags::NON_UNIQUE;
        }
        let app: Self = glib::Object::builder()
            .property("application-id", config::APP_ID)
            // Without this, a .Devel app id would make libadwaita look for style.css,
            // icons and shortcuts-dialog.ui under the wrong resource path.
            .property("resource-base-path", config::RESOURCE_BASE_PATH)
            // For --hidden, which `activate` alone cannot tell apart.
            .property("flags", flags)
            .build();
        app.add_main_option(
            autostart::HIDDEN,
            glib::Char::from(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            // Looked up before GTK sets the locale in `startup`, so --help shows it untranslated.
            &gettext("Start in the background, without a window"),
            None,
        );
        app
    }

    fn setup_actions(&self) {
        let quit = gio::ActionEntry::builder("quit")
            .activate(|app: &Self, _, _| app.quit_for_good())
            .build();
        let about = gio::ActionEntry::builder("about")
            .activate(|app: &Self, _, _| app.show_about_dialog())
            .build();
        let preferences = gio::ActionEntry::builder("preferences")
            .activate(|app: &Self, _, _| app.show_preferences_dialog())
            .build();
        let retry_device = gio::ActionEntry::builder("retry-device")
            .activate(|app: &Self, _, _| {
                if let Some(device) = app.imp().device.borrow().as_ref() {
                    device.retry();
                }
            })
            .build();
        let autostart_help = gio::ActionEntry::builder("autostart-help")
            .activate(|app: &Self, _, _| app.show_autostart_help())
            .build();
        self.add_action_entries([quit, about, preferences, retry_device, autostart_help]);

        self.set_accels_for_action("app.quit", &["<Control>q"]);
        self.set_accels_for_action("app.preferences", &["<Control>comma"]);
        self.set_accels_for_action("window.close", &["<Control>w"]);
        self.set_accels_for_action("win.new-profile", &["<Control>n"]);
        self.set_accels_for_action("win.import", &["<Control>o"]);
        self.set_accels_for_action("win.export-selected", &["<Control><Shift>e"]);
        for (view, accel) in [
            ("leds", "<Control>1"),
            ("mfd", "<Control>2"),
            ("clocks", "<Control>3"),
            ("names", "<Control>4"),
        ] {
            self.set_accels_for_action(&format!("win.show-view::{view}"), &[accel]);
        }
    }

    /// Creates the settings and follows the active profiles and the profile order.
    fn setup_settings(&self) {
        let settings = gio::Settings::new(config::APP_ID);
        for device_type in DeviceType::ALL {
            settings.connect_changed(
                Some(active::settings_key(device_type)),
                glib::clone!(
                    #[weak(rename_to = app)]
                    self,
                    move |_, _| {
                        // Another profile is active: the selector's mode is shown again.
                        app.clear_editing_mode();
                        app.push_desired_state();
                        app.refresh_profiles();
                    }
                ),
            );
            settings.connect_changed(
                Some(order::settings_key(device_type)),
                glib::clone!(
                    #[weak(rename_to = app)]
                    self,
                    move |_, _| app.refresh_profiles()
                ),
            );
        }
        // Before the background rule, which may turn the key off now.
        self.follow_autostart(&settings);
        preferences::follow_background(&settings);
        // Set once, in startup.
        let _ = self.imp().settings.set(settings);
    }

    /// Starts the device service and follows its events on the main loop.
    fn start_device_service(&self) {
        let started = if screenshots::active() {
            DeviceService::start_with(
                AppClock,
                ScreenshotBackend {
                    local_zone: time::local_zone_source(),
                },
            )
        } else {
            DeviceService::start(AppClock)
        };
        match started {
            Ok((device, events)) => {
                self.imp().device.replace(Some(device));
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = app)]
                    self,
                    async move {
                        while let Ok(event) = events.recv().await {
                            app.on_device_event(&event);
                        }
                    }
                ));
            }
            Err(error) => tracing::error!("Cannot start the device service: {error}"),
        }
        self.follow_virtual_mouse();
    }

    /// Passes the virtual mouse's switch and tuning to the device service, now and on every
    /// change: the switch turns the loop on or off, a tuning key changes the running pointer.
    fn follow_virtual_mouse(&self) {
        let Some(settings) = self.imp().settings.get() else {
            return;
        };
        for key in preferences::VIRTUAL_MOUSE_KEYS {
            settings.connect_changed(
                Some(key),
                glib::clone!(
                    #[weak(rename_to = app)]
                    self,
                    move |settings, key| {
                        let tuning = preferences::virtual_mouse(settings);
                        let device = app.imp().device.borrow();
                        let Some(device) = device.as_ref() else {
                            return;
                        };
                        match tuning {
                            Some(tuning) if key != preferences::VIRTUAL_MOUSE => {
                                device.tune_virtual_mouse(tuning);
                            }
                            tuning => device.set_virtual_mouse(tuning),
                        }
                    }
                ),
            );
        }
        // Reads every key, which arms `changed` for each.
        let tuning = preferences::virtual_mouse(settings);
        if let Some(device) = self.imp().device.borrow().as_ref() {
            device.set_virtual_mouse(tuning);
        }
    }

    /// Loads the profile store off the main thread.
    fn load_profiles(&self) {
        let import_done = self
            .imp()
            .settings
            .get()
            .is_some_and(|settings| settings.boolean(LEGACY_IMPORT_DONE));
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let prepared = gio::spawn_blocking(move || {
                    startup::prepare_profiles(
                        &profile::config_dir(),
                        &legacy::database_path(),
                        import_done,
                        &mut FileWriter,
                    )
                })
                .await;
                if let Ok(prepared) = prepared {
                    app.on_legacy_import(&prepared.import);
                    app.on_profiles_loaded(prepared.store, &prepared.load_report);
                } else {
                    tracing::error!("The profile loading task panicked");
                }
            }
        ));
    }

    /// Records what the legacy import did: the settings and the done flag when it is over, and
    /// one toast.
    fn on_legacy_import(&self, outcome: &ImportOutcome) {
        let settings = self.imp().settings.get();
        if outcome.is_done()
            && let Some(settings) = settings
        {
            if let ImportOutcome::Completed {
                settings: legacy, ..
            } = outcome
            {
                preferences::apply_legacy(settings, *legacy);
            }
            if let Err(error) = settings.set_boolean(LEGACY_IMPORT_DONE, true) {
                tracing::warn!("Cannot record the GX52 0.7 import as done: {error}");
            }
            if let ImportOutcome::Completed { plan, .. } = outcome {
                finish_legacy_import(plan.clone());
            }
        }
        match outcome {
            ImportOutcome::NotDue => {}
            ImportOutcome::Completed { report, .. } => {
                for problem in &report.problems {
                    tracing::warn!("GX52 0.7 import: {problem}");
                }
                for conflict in &report.conflicts {
                    tracing::warn!(
                        "GX52 0.7 import: row {} of {} not imported, {} was changed meanwhile",
                        conflict.row_id,
                        conflict.table.name(),
                        conflict.target.file_name()
                    );
                }
                let count = u32::try_from(report.imported.len()).unwrap_or(u32::MAX);
                tracing::info!("Imported {count} profiles from GX52 0.7");
                let message = gettextrs::ngettext(
                    "Imported {count} profile from GX52 0.7",
                    "Imported {count} profiles from GX52 0.7",
                    count,
                )
                .replace("{count}", &count.to_string());
                let mut details = report.problems.clone();
                details.extend(report.conflicts.iter().map(|conflict| {
                    gettext(
                        "A profile was not imported because its file was changed meanwhile: {file}",
                    )
                    .replace("{file}", &conflict.target.file_name())
                }));
                if details.is_empty() {
                    self.toast(&message);
                } else {
                    self.toast_with_details(message, details);
                }
            }
            ImportOutcome::DatabaseFailed(error) => {
                tracing::warn!("GX52 0.7 profiles not imported: {error}");
                self.toast(&gettext(
                    "The GX52 0.7 profiles could not be imported: their database cannot be read",
                ));
            }
            ImportOutcome::Deferred(error) => {
                tracing::warn!("GX52 0.7 import deferred: {error}");
                self.toast(&gettext(
                    "The GX52 0.7 profiles could not be imported because GX52 0.7 is running; close it and start GX52 again",
                ));
            }
            ImportOutcome::WriteFailed(error) => {
                tracing::warn!("GX52 0.7 import interrupted: {error}");
                self.toast(&gettext(
                    "The GX52 0.7 profiles could not be imported yet; GX52 tries again at the next start",
                ));
            }
        }
    }

    /// Keeps the loaded store and reports its problems once.
    fn on_profiles_loaded(&self, store: ProfileStore, report: &LoadReport) {
        report.log(&store);
        let mut files: Vec<String> = report
            .failed_files()
            .into_iter()
            .map(str::to_owned)
            .collect();
        files.extend(store.entries().filter_map(|(id, entry)| match entry {
            Entry::Loaded(loaded) if !loaded.problems.is_empty() => Some(id.file_name()),
            Entry::Loaded(_) | Entry::Newer(_) | Entry::Damaged(_) => None,
        }));
        self.imp().profiles.replace(Some(store));
        self.push_desired_state();
        self.refresh_profiles();
        if report.unlisted.is_some() {
            self.toast(&gettext("The profile folder could not be read"));
        }
        if !files.is_empty() {
            let count = u32::try_from(files.len()).unwrap_or(u32::MAX);
            let message = gettextrs::ngettext(
                "A profile file has problems: {files}",
                "{count} profile files have problems: {files}",
                count,
            )
            .replace("{count}", &count.to_string())
            .replace("{files}", &join_list(&files));
            self.toast(&message);
        }
    }

    /// A copy of the usable profile `id`, once the profiles are loaded.
    pub(crate) fn profile(&self, id: &ProfileId) -> Option<Profile> {
        let profiles = self.imp().profiles.borrow();
        Some(profiles.as_ref()?.loaded(id)?.profile.clone())
    }

    /// Marks a profile import as running until the returned guard is dropped; `None` while
    /// another import runs, so two imports never pick the same name.
    pub(crate) fn begin_profile_import(&self) -> Option<ImportGuard> {
        if self.imp().importing.replace(true) {
            None
        } else {
            Some(ImportGuard(self.downgrade()))
        }
    }

    /// The preferences dialog, while it is open.
    pub(crate) fn preferences_dialog(&self) -> Option<PreferencesDialog> {
        self.imp().preferences_dialog.upgrade()
    }

    /// The device status the windows show.
    pub(crate) fn device_status(&self) -> DeviceStatus {
        self.imp().device_status.get()
    }

    /// The device type whose profiles are shown: the connected one, or the last one seen; `None`
    /// before any device was seen.
    pub(crate) fn shown_device_type(&self) -> Option<DeviceType> {
        let last =
            self.imp().settings.get().and_then(|settings| {
                profile::device_type_from_id(&settings.string(LAST_DEVICE_TYPE))
            });
        self.device_status().shown_type(last)
    }

    /// The shown device type's profiles, as the profile list shows them.
    pub(crate) fn profile_list(&self) -> gio::ListStore {
        self.imp()
            .profile_list
            .get_or_init(gio::ListStore::new::<ProfileObject>)
            .clone()
    }

    /// The id of `device_type`'s active profile, once the profiles are loaded.
    fn active_profile_id(&self, device_type: DeviceType) -> Option<ProfileId> {
        let imp = self.imp();
        let profiles = imp.profiles.borrow();
        let settings = imp.settings.get()?;
        Some(active::resolve(
            &settings.string(active::settings_key(device_type)),
            device_type,
            profiles.as_ref()?,
        ))
    }

    /// The kind of the shown device type's active profile.
    fn active_profile_kind(&self) -> ProfileKind {
        self.shown_device_type()
            .and_then(|device_type| self.active_profile_id(device_type))
            .and_then(|id| Some(self.profile(&id)?.kind()))
            .unwrap_or(ProfileKind::Single)
    }

    /// Makes the usable profile `id` its device type's active profile.
    pub(crate) fn activate_profile(&self, id: &ProfileId) {
        let device_type = {
            let profiles = self.imp().profiles.borrow();
            let Some(loaded) = profiles.as_ref().and_then(|store| store.loaded(id)) else {
                tracing::debug!("Profile {id} cannot be made active: it is not usable");
                return;
            };
            loaded.profile.device_type
        };
        let Some(settings) = self.imp().settings.get() else {
            return;
        };
        self.imp().removals.borrow_mut().forget_active(device_type);
        if let Err(error) = settings.set_string(active::settings_key(device_type), id.as_str()) {
            tracing::warn!("Cannot make profile {id} active: {error}");
        }
    }

    /// The path of the file of `id`.
    pub(crate) fn profile_path(&self, id: &ProfileId) -> PathBuf {
        let profiles = self.imp().profiles.borrow();
        profiles.as_ref().map_or_else(
            || profile::profiles_dir(&profile::config_dir()).join(id.file_name()),
            |store| store.path(id),
        )
    }

    /// Rebuilds the profile list from the store, the order and the active profile, keeping the
    /// objects of the profiles that stay, then refreshes the windows.
    fn refresh_profiles(&self) {
        let imp = self.imp();
        let list = self.profile_list();
        let rows = {
            let profiles = imp.profiles.borrow();
            match (
                self.shown_device_type(),
                profiles.as_ref(),
                imp.settings.get(),
            ) {
                (Some(device_type), Some(store), Some(settings)) => {
                    let entries = settings.strv(order::settings_key(device_type));
                    let entries: Vec<&str> = entries.iter().map(glib::GStringPtr::as_str).collect();
                    list::rows(store, device_type, &entries)
                }
                _ => Vec::new(),
            }
        };
        let current: Vec<ProfileObject> = list
            .iter::<ProfileObject>()
            .filter_map(Result::ok)
            .collect();
        let objects: Vec<ProfileObject> = rows
            .iter()
            .map(|row| {
                current
                    .iter()
                    .find(|object| object.id() == row.id.as_str())
                    .map_or_else(
                        || ProfileObject::new(row),
                        |object| {
                            object.update(row);
                            object.clone()
                        },
                    )
            })
            .collect();
        self.mark_active(&objects);
        // Only the rows that changed are recreated: a row being renamed or holding the focus
        // outside them is kept.
        if let Some(splice) = splice::between(&current, &objects) {
            let position = u32::try_from(splice.position).unwrap_or(u32::MAX);
            let removed = u32::try_from(splice.removed).unwrap_or(u32::MAX);
            list.splice(position, removed, &objects[splice.added]);
        }
        self.update_windows();
    }

    /// Marks the active profile among `objects`, with the mode shown.
    fn mark_active(&self, objects: &[ProfileObject]) {
        let active = self
            .shown_device_type()
            .and_then(|device_type| self.active_profile_id(device_type));
        // The mode the editor and the device show, mode 1 included while the selector is unknown.
        let mode = self.shown_mode();
        for object in objects {
            let is_active = active.as_ref().is_some_and(|id| object.id() == id.as_str());
            object.show_active(is_active, mode);
        }
    }

    /// Marks the active profile in the profile list, with the mode shown, without touching the
    /// list itself.
    fn update_markers(&self) {
        let objects: Vec<ProfileObject> = self
            .profile_list()
            .iter::<ProfileObject>()
            .filter_map(Result::ok)
            .collect();
        self.mark_active(&objects);
    }

    /// The mode whose settings the device and the editor show: the one picked in the mode bar,
    /// else the selector's, else mode 1. A pick counts only while the active profile is
    /// per-mode: one left over from another profile is ignored.
    pub(crate) fn shown_mode(&self) -> Mode {
        let imp = self.imp();
        let mut editing = imp.editing_mode.get();
        if self.active_profile_kind() != ProfileKind::PerMode {
            editing.clear();
        }
        editing.shown(imp.active_mode.get())
    }

    /// Drops the mode picked in the mode bar.
    fn clear_editing_mode(&self) {
        let imp = self.imp();
        let mut editing = imp.editing_mode.get();
        editing.clear();
        imp.editing_mode.set(editing);
    }

    /// Shows `mode`'s settings on the device and in the editor until the selector moves.
    pub(crate) fn pick_editing_mode(&self, mode: Mode) {
        let imp = self.imp();
        let mut editing = imp.editing_mode.get();
        editing.pick(mode, imp.active_mode.get());
        if editing == imp.editing_mode.get() {
            return;
        }
        imp.editing_mode.set(editing);
        self.push_desired_state();
        self.update_markers();
        self.update_windows();
    }

    /// Shows the current state in every window and in the tray.
    fn update_windows(&self) {
        self.expire_settings_undo();
        for window in self.windows() {
            if let Ok(window) = window.downcast::<Window>() {
                window.refresh();
            }
        }
        self.update_tray();
    }

    /// Shows `message` in the active window, or keeps it until a window is presented.
    fn toast(&self, message: &str) {
        self.queue_toast(window::plain_toast(message));
    }

    /// Shows `message` with a "Details" button that lists `details` in a dialog.
    fn toast_with_details(&self, message: String, details: Vec<String>) {
        let toast = adw::Toast::builder()
            .title(message)
            .button_label(gettext("_Details"))
            .use_markup(false)
            .build();
        toast.connect_button_clicked(glib::clone!(
            #[weak(rename_to = app)]
            self,
            move |toast| {
                let dialog =
                    adw::AlertDialog::new(toast.title().as_deref(), Some(&details.join("\n")));
                dialog.add_response("close", &gettext("_Close"));
                dialog.present(app.active_window().as_ref());
            }
        ));
        self.queue_toast(toast);
    }

    fn queue_toast(&self, toast: adw::Toast) {
        self.imp().pending_toasts.borrow_mut().push(toast);
        self.show_pending_toasts();
    }

    fn show_pending_toasts(&self) {
        let Some(window) = self
            .active_window()
            .and_then(|window| window.downcast::<Window>().ok())
        else {
            return;
        };
        let toasts = self.imp().pending_toasts.take();
        for toast in toasts {
            window.add_toast(toast);
        }
    }

    /// Applies a device event: shows a changed status in every window and pushes the desired
    /// state when the device or its mode changed.
    fn on_device_event(&self, event: &DeviceEvent) {
        let imp = self.imp();
        let mut selection = imp.selection.get();
        let current = selection.accept(event);
        imp.selection.set(selection);
        if !current {
            tracing::debug!("Dropped an event of an earlier selection: {event:?}");
            return;
        }
        let mut status = imp.device_status.get();
        let mut changed = status.apply(event);
        if changed {
            tracing::info!("Device status: {status:?}");
            imp.device_status.set(status);
        }
        match event {
            DeviceEvent::Selected(device) => {
                // A new selection's mode and held inputs are unknown until its reader reports
                // them.
                imp.active_mode.set(None);
                self.clear_editing_mode();
                imp.held.borrow_mut().clear();
                self.end_notch_hold();
                self.cancel_find();
                imp.axes.borrow_mut().clear();
                if let Some(settings) = imp.settings.get()
                    && let Err(error) =
                        settings.set_string(LAST_DEVICE_TYPE, device.device_type.id())
                {
                    tracing::warn!("Cannot record the device type: {error}");
                }
                self.push_desired_state();
            }
            DeviceEvent::Mode { mode, .. } => {
                if imp.active_mode.replace(Some(*mode)) != Some(*mode) {
                    // The selector moved: it picks the mode shown again. The footer shows it, also
                    // when the status kept the same mode of the device before.
                    changed = true;
                    self.clear_editing_mode();
                    self.push_desired_state();
                }
            }
            DeviceEvent::Gone(_) => {
                imp.active_mode.set(None);
                self.clear_editing_mode();
                imp.held.borrow_mut().clear();
                self.end_notch_hold();
                self.cancel_find();
                imp.axes.borrow_mut().clear();
            }
            DeviceEvent::InputNode { node: None, .. } => {
                imp.axes.borrow_mut().clear();
                self.change_held(None);
                self.cancel_find();
            }
            DeviceEvent::Held { change, .. } => {
                let pressed = notch::pressed_input(change, &imp.held.borrow());
                self.change_held(Some(change));
                if let Some(input) = pressed {
                    self.find_pressed(input);
                }
            }
            // A change sent before the last tester went is not kept: nothing would update it.
            DeviceEvent::Axes { change, .. } => {
                if imp.axis_listeners.get() > 0 {
                    change.apply(&mut imp.axes.borrow_mut());
                }
            }
            DeviceEvent::Retried(access::AccessState::NoPermission) => {
                self.toast(&gettext("Still no access to the device"));
            }
            // Sent once per change, so each is logged once; the Preferences warning runs its own
            // access check.
            DeviceEvent::VirtualMouse(MouseStatus::Failed(failure)) => {
                tracing::warn!("Virtual mouse: {failure}");
            }
            DeviceEvent::VirtualMouse(status) => tracing::info!("Virtual mouse: {status:?}"),
            DeviceEvent::Access(_)
            | DeviceEvent::Retried(_)
            | DeviceEvent::InputNode { node: Some(_), .. }
            | DeviceEvent::X52dRunning(_)
            | DeviceEvent::Error(_)
            | DeviceEvent::Sent(_) => {}
        }
        if changed {
            // The device type, its mode or its state changed: the list and the footer follow,
            // and so does the input tester, which every window refresh updates.
            self.refresh_profiles();
        } else if imp.axis_listeners.get() > 0 && event.shows_in_tester() {
            self.update_testers();
        }
    }

    /// An input tester is shown: the reader reports the axes while at least one is.
    pub(crate) fn listen_to_axes(&self) {
        let imp = self.imp();
        let listeners = imp.axis_listeners.get();
        imp.axis_listeners.set(listeners + 1);
        if listeners == 0
            && let Some(device) = imp.device.borrow().as_ref()
        {
            device.listen_to_axes();
        }
    }

    /// An input tester is no longer shown.
    pub(crate) fn ignore_axes(&self) {
        let imp = self.imp();
        let listeners = imp.axis_listeners.get().saturating_sub(1);
        imp.axis_listeners.set(listeners);
        if listeners == 0 {
            if let Some(device) = imp.device.borrow().as_ref() {
                device.ignore_axes();
            }
            // Nothing keeps them current any more.
            imp.axes.borrow_mut().clear();
        }
    }

    /// The buttons and POV 1 directions held now.
    pub(crate) fn held_inputs(&self) -> HeldInputs {
        self.imp().held.borrow().clone()
    }

    /// The axes other than POV 1 and their values, while an input tester listens.
    pub(crate) fn axis_values(&self) -> AxisValues {
        self.imp().axes.borrow().clone()
    }

    /// The mode selector's position: the last one reported, kept while the node is reopened.
    pub(crate) fn selector_mode(&self) -> Option<Mode> {
        self.imp().active_mode.get()
    }

    /// Shows the live input again in every window's input tester, and nothing else.
    fn update_testers(&self) {
        for window in self.windows() {
            if let Ok(window) = window.downcast::<Window>() {
                window.refresh_tester();
            }
        }
    }

    /// Applies `change` to the held inputs and the notch hold, or clears both when it is `None`;
    /// pushes the state when the input the "Last button" line shows changed and the device shows
    /// it, and the editor's display follows. Never logs: this runs per input event.
    fn change_held(&self, change: Option<&HeldChange>) {
        let imp = self.imp();
        let (changed, timer) = {
            let mut held = imp.held.borrow_mut();
            let mut notch = imp.notch.get();
            let before = notch.shown(&held);
            let timer = if let Some(change) = change {
                let timer = notch.apply(change, &held);
                change.apply(&mut held);
                timer
            } else {
                held.clear();
                notch.cancel()
            };
            imp.notch.set(notch);
            (notch.shown(&held) != before, timer)
        };
        match timer {
            HoldTimer::Arm => self.arm_notch_timer(),
            HoldTimer::Cancel => self.stop_notch_timer(),
            HoldTimer::Keep => {}
        }
        if changed {
            self.shown_input_changed();
        }
    }

    /// Pushes the state when the device shows the "Last button" line, and updates the editor's
    /// display.
    fn shown_input_changed(&self) {
        if self.imp().shows_last_button.get() {
            self.push_desired_state();
            self.update_mfd_previews();
        }
    }

    /// Starts the notch hold's time again.
    fn arm_notch_timer(&self) {
        let source = glib::timeout_add_local_once(
            NOTCH_HOLD,
            glib::clone!(
                #[weak(rename_to = app)]
                self,
                move || {
                    let imp = app.imp();
                    // The source is done: taken, so nothing removes it again.
                    imp.notch_timer.take();
                    let mut notch = imp.notch.get();
                    let changed = {
                        let held = imp.held.borrow();
                        let before = notch.shown(&held);
                        notch.cancel();
                        notch.shown(&held) != before
                    };
                    imp.notch.set(notch);
                    if changed {
                        app.shown_input_changed();
                    }
                }
            ),
        );
        if let Some(previous) = self.imp().notch_timer.replace(Some(source)) {
            previous.remove();
        }
    }

    /// Stops the notch hold's timer, if it runs.
    fn stop_notch_timer(&self) {
        if let Some(source) = self.imp().notch_timer.take() {
            source.remove();
        }
    }

    /// Ends the notch hold without a push: the device selection changed or the device went.
    fn end_notch_hold(&self) {
        self.imp().notch.set(NotchHold::default());
        self.stop_notch_timer();
    }

    /// Makes `window`'s Names view wait for the next press on the device; a find another window
    /// started ends.
    pub(crate) fn start_find(&self, window: &Window) {
        let previous = self.imp().finding.replace(Some(window.downgrade()));
        if let Some(previous) = previous.and_then(|previous| previous.upgrade())
            && previous != *window
        {
            previous.show_finding(false);
        }
    }

    /// Ends the find, if one waits: its view was left, or the device or its node went.
    pub(crate) fn cancel_find(&self) {
        let finding = self.imp().finding.take();
        if let Some(window) = finding.and_then(|window| window.upgrade()) {
            window.show_finding(false);
        }
    }

    /// Ends the find of `window`, if it waits: its Names view was left or shows another
    /// profile. A find another window started goes on.
    pub(crate) fn cancel_find_for(&self, window: &Window) {
        if self.is_finding(window) {
            self.cancel_find();
        }
    }

    /// Whether `window`'s Names view waits for a press.
    pub(crate) fn is_finding(&self, window: &Window) -> bool {
        self.imp()
            .finding
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade)
            .is_some_and(|finding| finding == *window)
    }

    /// `input` was pressed on the device: a find that waits ends, and its window shows the
    /// input's name. An input the device type cannot name leaves the find waiting.
    fn find_pressed(&self, input: Input) {
        let Some(device_type) = self.device_status().device_type else {
            return;
        };
        if !InputMap::for_device(device_type).is_nameable(input) {
            return;
        }
        let finding = self.imp().finding.take();
        if let Some(window) = finding.and_then(|window| window.upgrade()) {
            window.reveal_name(input);
        }
    }

    /// The values the dynamic MFD lines show.
    fn live_values(&self) -> LiveValues {
        let imp = self.imp();
        LiveValues {
            last_input: imp.notch.get().shown(&imp.held.borrow()),
        }
    }

    /// The desired state of `device_type`'s active profile in `mode`, once the profiles are
    /// loaded; `None` when the profile is not usable.
    fn desired_state(
        &self,
        device_type: DeviceType,
        mode: Mode,
        live: &LiveValues,
    ) -> Option<(ProfileId, DeviceState)> {
        let imp = self.imp();
        let profiles = imp.profiles.borrow();
        let settings = imp.settings.get()?;
        active::state_for(
            profiles.as_ref()?,
            &settings.string(active::settings_key(device_type)),
            device_type,
            mode,
            live,
        )
    }

    /// What the editor's simulated MFD shows at `now`, with `local` as the system time zone and
    /// `shown_clock` in the clock area: the shown device type's active profile in the mode shown,
    /// with or without a device, as the device shows it. While nothing on the device is shown on
    /// the "Last button" line, `preview_input` is shown there as if held: on this display only,
    /// never on the device.
    pub(crate) fn mfd_preview(
        &self,
        shown_clock: ShownClock,
        now: Timestamp,
        local: &TimeZone,
        preview_input: Option<Input>,
    ) -> Option<MfdPreview> {
        let device_type = self.shown_device_type()?;
        let mut live = self.live_values();
        live.last_input = live.last_input.or(preview_input);
        let (_, state) = self.desired_state(device_type, self.shown_mode(), &live)?;
        // The MODE area shows the selector's position, which the device lights by itself.
        let selector = self.imp().active_mode.get();
        mfd::preview(&state, device_type, selector, shown_clock, now, local)
            .inspect_err(|error| tracing::warn!("Cannot show the MFD clocks: {error}"))
            .ok()
    }

    /// Shows the dynamic MFD lines again in every window's display, and nothing else.
    fn update_mfd_previews(&self) {
        for window in self.windows() {
            if let Ok(window) = window.downcast::<Window>() {
                window.refresh_mfd();
            }
        }
    }

    /// Sends the device its type's active profile, in the set of the mode shown (mode 1 until the
    /// mode is known), or the built-in default until the profiles are loaded.
    ///
    /// Logs only when the profile or the mode changes, never per push.
    fn push_desired_state(&self) {
        let imp = self.imp();
        let Some(device_type) = imp.device_status.get().device_type else {
            return;
        };
        let device = imp.device.borrow();
        let Some(device) = device.as_ref() else {
            return;
        };
        let mode = self.shown_mode();
        let resolved = self.desired_state(device_type, mode, &self.live_values());
        let shows_last_button = resolved.as_ref().is_some_and(|(id, _)| {
            self.profile(id).is_some_and(|profile| {
                profile
                    .settings_for(mode)
                    .mfd_lines
                    .contains(&MfdLineSource::LastButton)
            })
        });
        imp.shows_last_button.set(shows_last_button);
        let state = match resolved {
            Some((id, state)) => {
                let applied = (id, mode);
                if imp.last_logged.borrow().as_ref() != Some(&applied) {
                    tracing::info!("Mode {mode:?} on the {device_type}: profile {}", applied.0);
                    imp.last_logged.replace(Some(applied));
                }
                state
            }
            None => DeviceState::default_for(device_type),
        };
        device.set_state(state);
    }

    fn show_preferences_dialog(&self) {
        let Some(settings) = self.imp().settings.get() else {
            return;
        };
        let imp = self.imp();
        let dialog = imp.preferences_dialog.upgrade().unwrap_or_else(|| {
            let dialog = PreferencesDialog::new(settings);
            imp.preferences_dialog.set(Some(&dialog));
            dialog
        });
        dialog.present(self.active_window().as_ref());
        // The dialog shows the refusal now: the window's banner has told about it.
        self.imp().autostart_notice.set(false);
        self.show_autostart_status();
    }

    fn show_about_dialog(&self) {
        // The metainfo's <release> entries hold the plain version; a Devel build appends a
        // suffix (-devel or the commit hash) that from_appdata() would not find.
        let release = config::VERSION.split('-').next().unwrap_or(config::VERSION);
        // A build the release workflow has not versioned yet has no <release> entry to show the
        // notes of (from_appdata() logs a critical for a version it cannot find).
        let release_notes = (release != UNRELEASED_VERSION).then_some(release);
        let dialog = adw::AboutDialog::from_appdata(
            &format!("{}/metainfo.xml", config::RESOURCE_BASE_PATH),
            release_notes,
        );
        dialog.set_version(config::VERSION);
        dialog.set_developers(&["Roberto Leinardi"]);
        // Translators: Replace "translator-credits" with your name/username, and optionally an
        // email or URL.
        dialog.set_translator_credits(&gettext("translator-credits"));
        dialog.present(self.active_window().as_ref());
    }
}
