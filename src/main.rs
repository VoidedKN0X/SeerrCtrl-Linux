// SPDX-License-Identifier: GPL-3.0-only
//! SeerrCtrl for Linux phones: discover, request and manage movies and series on your Seerr
//! (Jellyseerr, Overseerr) server, on GTK4/libadwaita.

// (zbus 6.12 nests its types deeper than the compiler follows by default.)
#![recursion_limit = "256"]

/// A test or debug hook from the environment (`<APP>_TAB`, …): only in builds with the
/// `testhooks` feature; release builds don't read (or contain) them.
#[macro_export]
macro_rules! hook {
    ($name:literal) => {{
        #[cfg(feature = "testhooks")]
        let v = std::env::var($name);
        #[cfg(not(feature = "testhooks"))]
        let v: ::std::result::Result<String, ::std::env::VarError> = Err(std::env::VarError::NotPresent);
        v
    }};
}

/// [hook] for `var_os`.
#[macro_export]
macro_rules! hook_os {
    ($name:literal) => {{
        #[cfg(feature = "testhooks")]
        let v = std::env::var_os($name);
        #[cfg(not(feature = "testhooks"))]
        let v: Option<std::ffi::OsString> = None;
        v
    }};
}

/// Forgets a test hook once it has been used (testhooks builds only).
#[macro_export]
macro_rules! unhook {
    ($name:literal) => {{
        #[cfg(feature = "testhooks")]
        {
            let name: &str = $name;
            unsafe { std::env::remove_var(name) };
        }
    }};
}

mod plain;
mod api;
mod nethost;
mod data;
mod haptic;
mod i18n;
#[allow(dead_code)]
mod intact;
mod picsize;
mod notify;
mod ntfyctrl;
mod refused;
mod rt;
mod saved;
mod theme;
mod ui;

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk::{gio, glib};

/// Started at login with --background: check for news without opening the window.
static BACKGROUND: AtomicBool = AtomicBool::new(false);

pub const APP_ID: &str = "com.vknxworks.SeerrCtrl";

/// SEERRCTRL_TEST=1: a test instance for checking screens on a device. It has its own app id (so it
/// never talks to a running SeerrCtrl) and keeps its "keyring" in a file in its data folder, so it
/// never reads or writes the real keyring. Use it with temporary XDG_CONFIG/DATA/CACHE_HOME folders.
pub fn test_mode() -> bool {
    static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *T.get_or_init(|| crate::hook!("SEERRCTRL_TEST").is_ok_and(|v| v == "1"))
}

/// The application id in use: APP_ID, or its .Test twin in test mode.
pub fn app_id() -> &'static str {
    if test_mode() { "com.vknxworks.SeerrCtrl.Test" } else { APP_ID }
}

fn main() -> glib::ExitCode {
    // The main thread owns the main context from here on: a thread that is ready before run() starts would take it otherwise, and the app wouldn't open.
    let context = gtk::glib::MainContext::default();
    let _main = context.acquire();
    // No core dumps: they would hold keys and whatever is on screen.
    data::guard::harden_process();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .init();
    let _ = rt::rt();
    // How the lock's file is, before anything is written.
    data::lock::init();
    refused::keep_in(data::prefs::data_dir().join("refused"));
    // "Forgot PIN?": what it started is finished before anything shows.
    data::reset::finish();
    gio::resources_register_include!("seerrctrl.gresource").expect("bundled resources");
    let app = adw::Application::builder().application_id(app_id()).flags(gio::ApplicationFlags::HANDLES_OPEN).build();
    app.connect_startup(|app| {
        // Icons ship inside the binary, so the phone's icon theme needn't have them.
        if let Some(d) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&d).add_resource_path("/com/vknxworks/SeerrCtrl/icons");
        }
        let p = data::prefs::load();
        // Test hooks: SEERRCTRL_TEST_FONT=1.25 (or CTRL_FONT_SCALE) scales every text like the phone's text size setting.
        #[cfg(feature = "testhooks")]
        ui::soak::font("SEERRCTRL_TEST_FONT");
        theme::init("/com/vknxworks/SeerrCtrl", &p.theme, p.wallpaper_colour, p.reduce_transparency);
        install_actions(app);
        // The phone locks its screen or goes to sleep: SeerrCtrl locks with it.
        data::guard::on_screen_lock(|| {
            if let Some(w) = ui::window::Window::current() {
                ui::lock::lock_now(&w);
            }
        });
        // The app lock's state in the keyring and in the app's files are brought in line, off the
        // start path (it asks the keyring). A lock taken off by deleting a file comes back on.
        rt::spawn_local(async {
            ui::lock::settled(rt::run(data::lock::reconcile()).await);
        });
        // NtfyCtrl wakes SeerrCtrl for a push or a due check (see ntfyctrl.rs).
        ntfyctrl::install_action(app, notify::on_wake);
    });
    app.connect_activate(|app| activate(app, !BACKGROUND.swap(false, Ordering::SeqCst)));
    // seerrctrl://movie/603 from the other Ctrl apps, and TMDB or IMDb links handed to SeerrCtrl.
    app.connect_open(|app, files, _| {
        activate(app, true);
        for f in files {
            let uri = f.uri().to_string();
            if let Some(w) = ui::window::Window::current() {
                w.open_link(&uri);
            }
        }
    });
    let mut args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--background") {
        args.remove(i);
        BACKGROUND.store(true, Ordering::SeqCst);
    }
    app.run_with_args(&args)
}

fn activate(app: &adw::Application, show: bool) {
    // Started at login while NtfyCtrl does the background work: hand over (the registration is
    // brought up to date, the own autostart entry goes) and end.
    if !show && ui::window::Window::current().is_none() && ntfyctrl::in_use() {
        let hold = app.hold();
        rt::spawn_local(async move {
            rt::run(data::session::load()).await;
            notify::schedule();
            drop(hold);
        });
        return;
    }
    // Started with --background while "Run in the background" (or notifications) is off: nothing to do.
    let p = data::prefs::load();
    if !show && ui::window::Window::current().is_none() && !(p.notify_enabled && p.run_in_background) {
        return;
    }
    if show {
        notify::window_shown();
    }
    if let Some(w) = ui::window::Window::current() {
        if show {
            w.present();
        }
        return;
    }
    if show {
        // Somebody is here: a session that had ended is asked about once more.
        refused::start_anew();
    }
    let win = ui::window::Window::new(app);
    if show {
        win.present();
    }
    win.start(show);
}

fn install_actions(app: &adw::Application) {
    // A notification was tapped: open what it's about ("movie/603", "issue/4", "requests").
    let open = gio::SimpleAction::new("open-route", Some(glib::VariantTy::STRING));
    let a = app.clone();
    open.connect_activate(move |_, p| {
        let Some(route) = p.and_then(|v| v.str().map(str::to_owned)) else { return };
        // Tapped after the process that posted it ended (NtfyCtrl started SeerrCtrl for the tap).
        if ui::window::Window::current().is_none() {
            activate(&a, true);
        }
        if let Some(w) = ui::window::Window::current() {
            w.present();
            w.open_route_checked(&route);
        }
    });
    app.add_action(&open);
    // Approve / Decline on a "new request" notification: (request id, notification id, title, token).
    for (name, approve) in [("approve", true), ("decline", false)] {
        let a = gio::SimpleAction::new(name, Some(glib::VariantTy::new("(xsss)").unwrap()));
        a.connect_activate(move |_, p| {
            if let Some((rid, nid, title, token)) = p.and_then(|v| v.get::<(i64, String, String, String)>()) {
                notify::decide_from_notification(rid, nid, title, token, approve);
            }
        });
        app.add_action(&a);
    }
    // Runs a background check straight away (also from outside: gapplication action com.vknxworks.SeerrCtrl check-now).
    let check = gio::SimpleAction::new("check-now", None);
    check.connect_activate(|_, _| notify::check_now(None));
    app.add_action(&check);
    let quit = gio::SimpleAction::new("quit", None);
    let a = app.clone();
    quit.connect_activate(move |_, _| a.quit());
    app.add_action(&quit);
}
