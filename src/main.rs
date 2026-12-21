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
// Adapted from gtk-rs-skills/skills/gtk-rs-new-app/assets/template/src/main.rs at 42eb5e9,
// originally MIT-licensed, Copyright (c) 2026 Roberto Leinardi

//! GX52: configure the Logitech X52 and X52 Pro HOTAS.

mod application;
mod config;
mod device;
mod i18n;
mod model;
mod preferences;
mod profile;
mod screenshots;
mod time;
mod tray;
mod widgets;
mod window;
mod zones;

use std::{
    env, io,
    io::Write,
    path::{Path, PathBuf},
};

use gtk::{gio, glib, prelude::*};
use tracing_subscriber::EnvFilter;

use self::application::Application;

fn main() -> glib::ExitCode {
    // INFO for this crate and WARN for everything else; override with RUST_LOG. zbus's proxies
    // warn on every Background portal request (ashpd's request object is gone once it answered).
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(concat!(
            env!("CARGO_CRATE_NAME"),
            "=info,zbus::proxy=error,warn"
        ))
    });
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        // Logs go to stderr, so stdout carries only the device check's report.
        .with_writer(io::stderr)
        .init();

    // The device check harness runs without GTK (Devel builds only).
    let args: Vec<String> = env::args().skip(1).collect();
    match device::check::parse_args(&args, config::is_devel()) {
        Ok(Some(scenario)) => {
            return glib::ExitCode::from(device::check::run_on_device(scenario, &mut io::stdout()));
        }
        Ok(None) => {}
        Err(error) => {
            let _ = writeln!(io::stderr(), "gx52: {error}");
            return glib::ExitCode::from(2);
        }
    }

    // The screenshot mode (Devel builds only) replaces the config root, the clock and the
    // settings before the application reads them.
    let (session, app_args) = match screenshots::parse_args(&args, config::is_devel()) {
        Ok(Some(request)) => {
            let backend = env::var_os("GSETTINGS_BACKEND");
            match screenshots::prepare(&request, backend.as_deref()) {
                Ok(session) => (Some(session), request.remaining),
                Err(error) => {
                    let _ = writeln!(io::stderr(), "gx52: {error}");
                    return glib::ExitCode::FAILURE;
                }
            }
        }
        Ok(None) => (None, args),
        Err(error) => {
            let _ = writeln!(io::stderr(), "gx52: {error}");
            return glib::ExitCode::from(2);
        }
    };

    // Screenshots bind the domain to an empty directory, so the strings stay untranslated.
    let locale_dir = session.as_ref().map_or_else(
        || PathBuf::from(config::LOCALEDIR),
        screenshots::Session::locale_dir,
    );
    init_i18n(&locale_dir);

    let path = match resources_path() {
        Ok(path) => path,
        Err(err) => {
            tracing::error!("Unable to locate the executable: {err}");
            return glib::ExitCode::FAILURE;
        }
    };
    match gio::Resource::load(&path) {
        Ok(resources) => gio::resources_register(&resources),
        Err(err) => {
            tracing::error!(
                "Unable to load the resources from {}: {err}",
                path.display()
            );
            return glib::ExitCode::FAILURE;
        }
    }

    let program = env::args()
        .next()
        .unwrap_or_else(|| env!("CARGO_PKG_NAME").to_owned());
    let command_line: Vec<String> = std::iter::once(program).chain(app_args).collect();
    let code = Application::new().run_with_args(&command_line);
    // The temporary config root goes only once the application is done with it.
    drop(session);
    screenshots::exit_code(code)
}

/// Selects the translation domain.
///
/// The locale itself is set by GTK: `gtk_init`, which runs in the application's `startup`, calls
/// `setlocale(LC_ALL, "")` before any string is translated.
fn init_i18n(locale_dir: &Path) {
    if let Err(err) = gettextrs::bindtextdomain(config::GETTEXT_PACKAGE, locale_dir) {
        tracing::warn!("Unable to bind the text domain: {err}");
    }
    // gettext-rs panics on a translation that is not UTF-8, which is what a locale such as
    // de_DE (ISO-8859-1) would get.
    if let Err(err) = gettextrs::bind_textdomain_codeset(config::GETTEXT_PACKAGE, "UTF-8") {
        tracing::warn!("Unable to set the text domain's encoding: {err}");
    }
    if let Err(err) = gettextrs::textdomain(config::GETTEXT_PACKAGE) {
        tracing::warn!("Unable to switch to the text domain: {err}");
    }
}

/// The path of the compiled `GResource` bundle.
///
/// Under `meson devenv` the uninstalled bundle lives in the build directory, in the `data/`
/// directory next to the binary's `src/`; otherwise it is installed in `PKGDATADIR`.
fn resources_path() -> io::Result<PathBuf> {
    if env::var_os("MESON_DEVENV").is_some() {
        let mut path = env::current_exe()?;
        path.pop();
        path.pop();
        path.push("data/resources/resources.gresource");
        Ok(path)
    } else {
        Ok(PathBuf::from(config::PKGDATADIR).join("resources.gresource"))
    }
}
