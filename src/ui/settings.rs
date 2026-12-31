// SPDX-License-Identifier: GPL-3.0-only
//! Settings (AppSettingsScreen.kt, BackupSection.kt, PushSetup.kt): appearance, notifications and
//! instant notifications through ntfy, privacy and security (the app lock), browsing, and backing
//! up SeerrCtrl's own settings.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::json;

use crate::api::models::perm;
use crate::api::{self, J};
use crate::data::{backup, fprint, lock, prefs, session};
use crate::i18n::{f, t};
use crate::notify::{self, PushStatus};
use crate::rt;
use crate::ui::lock::PinRequest;
use crate::ui::window::Window;
use crate::ui::{admin, util};

/// The page anew, where it was scrolled to. In one go: a page that goes and one that comes at the same time
/// left the page before it on the screen.
fn rebuild(win: &Window) {
    let w = win.clone();
    glib::idle_add_local_once(move || {
        let mut pages: Vec<adw::NavigationPage> = w.nav().navigation_stack().iter::<adw::NavigationPage>().flatten().collect();
        let Some(old) = pages.pop_if(|p| p.tag().as_deref() == Some("appsettings")) else { return };
        // (Two pages with one name: the new one could be refused, and the page under this one shows.)
        old.set_tag(None);
        let at = scroller(old.upcast_ref()).map(|s| s.vadjustment().value());
        let new = page(&w);
        pages.push(new.clone());
        w.nav().replace(&pages);
        crate::ui::release::removed(&old);
        if let (Some(at), Some(s)) = (at, scroller(new.upcast_ref())) {
            glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
                let a = s.vadjustment();
                a.set_value(at);
                if a.value() + 1.0 >= at {
                    return;
                }
                // Not laid out yet on a slow phone: there again once the page is long enough.
                let (id, was) = (Rc::new(std::cell::RefCell::new(None::<glib::SignalHandlerId>)), a.value());
                let id2 = id.clone();
                let h = a.connect_changed(move |a| {
                    let moved = (a.value() - was).abs() > 1.0;
                    if !moved && a.upper() - a.page_size() + 1.0 < at {
                        return;
                    }
                    if let Some(h) = id2.take() {
                        a.disconnect(h);
                    }
                    if !moved {
                        let a = a.clone();
                        glib::idle_add_local_once(move || a.set_value(at));
                    }
                });
                id.replace(Some(h));
            });
        }
    });
}

fn scroller(w: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    if let Some(s) = w.downcast_ref::<gtk::ScrolledWindow>() {
        return Some(s.clone());
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(s) = scroller(&x) {
            return Some(s);
        }
        c = x.next_sibling();
    }
    None
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let p = prefs::load();
    let col = util::vbox(18);
    util::margins(&col, 12, 16, 40);
    // Appearance
    let g = util::group(Some(t("Appearance")));
    let themes = [t("Follow system"), t("Light"), t("Dark"), t("Pure black")];
    let keys = ["system", "light", "dark", "black"];
    let cur = keys.iter().position(|k| *k == p.theme).unwrap_or(0) as u32;
    g.add(&util::choice_row(Some("weather-clear-night-symbolic"), t("Theme"), &themes, cur, move |i| {
        let k = keys[i as usize];
        prefs::update(|p| p.theme = k.into());
        crate::theme::apply(k);
    }));
    g.add(&util::choice_row(Some("view-grid-symbolic"), t("Poster size"), &[t("Small"), t("Medium"), t("Large")], p.poster_size.min(2), |i| {
        prefs::update(|p| p.poster_size = i);
    }));
    col.append(&g);
    col.append(&notifications(win, &p));
    // Privacy and security
    let g = util::group(Some(t("Privacy and security")));
    let lock_on = lock::enabled();
    let w = win.clone();
    g.add(&util::switch_row(Some("system-lock-screen-symbolic"), t("App lock"), Some(if p.notify_enabled { t("Ask for an app PIN (and optionally your fingerprint) when opening SeerrCtrl. While locked, your sign-in stays encrypted with the PIN, except the copy notifications need to check your server in the background.") } else { t("Ask for an app PIN (and optionally your fingerprint) when opening SeerrCtrl. While locked, your sign-in stays encrypted with the PIN.") }), lock_on, move |on| {
        if on == lock::enabled() {
            return;
        }
        let w2 = w.clone();
        crate::ui::lock::request(&w, if on { PinRequest::Enable } else { PinRequest::Disable }, move |_| rebuild(&w2));
    }));
    if lock_on {
        let w = win.clone();
        g.add(&util::nav_row(Some("dialog-password-symbolic"), t("Change app PIN"), Some(&f("At least {a0} digits, separate from your phone's PIN", &[("a0", &lock::PIN_MIN as &dyn std::fmt::Display)])), move || {
            crate::ui::lock::request(&w, PinRequest::Change, |_| {});
        }));
        let w = win.clone();
        let fp = util::switch_row(Some("seerr-fingerprint-symbolic"), t("Unlock with fingerprint"), Some(t("Your fingerprint, checked by the phone itself. The PIN is still needed after a restart and every 72 hours.")), lock::bio_enabled(), move |on| {
            if on == lock::bio_enabled() {
                return;
            }
            if !on {
                rt::spawn_local(async move {
                    rt::run(lock::disable_bio()).await;
                    if let Some(w) = Window::current() {
                        rebuild(&w);
                    }
                });
                return;
            }
            // The PIN first: only who knows it decides that a finger opens the app.
            let w2 = w.clone();
            crate::ui::lock::request(&w, PinRequest::Fingerprint, move |right| {
                if !right {
                    return rebuild(&w2);
                }
                let (at, stays) = (lock::locks(), crate::ui::lock::page_stays(&w2));
                util::toast(t("Touch the fingerprint sensor"));
                rt::spawn_local(async move {
                    let Some(front) = Window::current().map(|w| w.widget().clone()) else { return };
                    let matched = fprint::ask(None, || lock::locks() == at && front.is_active() && stays()).await == fprint::Answer::Match;
                    let fingers = if matched { fprint::fingers().await } else { None };
                    let ok = lock::locks() == at && rt::run(lock::enable_bio(fingers)).await;
                    if !ok && lock::locks() == at {
                        util::toast(t("Couldn't set up fingerprint unlock"));
                    }
                    if let Some(w) = Window::current() {
                        rebuild(&w);
                    }
                });
            });
        });
        let fp2 = fp.clone();
        rt::spawn_local(async move {
            if !fprint::available().await && !lock::bio_enabled() {
                fp2.set_sensitive(false);
                fp2.set_subtitle(t("Set up a fingerprint on this phone first"));
            }
        });
        g.add(&fp);
        let labels = [t("As soon as you leave the app"), t("After 1 minute away"), t("After 5 minutes away"), t("After 15 minutes away"), t("After 1 hour away"), t("Only when the app restarts")];
        let cur = prefs::LOCK_AGAIN.iter().position(|x| x.0 == p.lock_again).unwrap_or(0) as u32;
        g.add(&util::choice_row(Some("alarm-symbolic"), t("Lock again"), &labels, cur, |i| {
            prefs::update(|p| p.lock_again = prefs::LOCK_AGAIN[i as usize].0.into());
        }));
    }
    // "Colour from wallpaper" and "Reduce transparency" sit at the end of Privacy and security, as on Android.
    g.add(&util::switch_row(Some("applications-graphics-symbolic"), t("Colour from wallpaper"), Some(t("Use your wallpaper's colour as the accent instead of this app's own")), p.wallpaper_colour, |on| {
        let p = prefs::update(|p| p.wallpaper_colour = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    g.add(&util::switch_row(Some("view-dual-symbolic"), t("Reduce transparency"), Some(t("Solid panels instead of glass, nothing blurred")), p.reduce_transparency, |on| {
        let p = prefs::update(|p| p.reduce_transparency = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    g.add(&util::switch_row(Some("avatar-default-symbolic"), t("Profile pictures from Gravatar and Plex"), Some(t("Gravatar and Plex see your IP address and whose profiles you look at. Off shows initials instead")), p.external_avatars, |on| {
        prefs::update(|p| p.external_avatars = on);
    }));
    col.append(&g);
    col.append(&util::label(t("SeerrCtrl has no analytics or tracking. It only talks to your own Seerr server, plus TMDB's images when your server doesn't cache them, plex.tv while you sign in with Plex, and Gravatar and Plex for profile pictures if you turn those on. With push through ntfy on, it also connects to the ntfy server you chose."), &["caption", "dim-label"]));
    // Browsing
    let g = util::group(Some(t("Browsing")));
    g.add(&util::switch_row(Some("view-conceal-symbolic"), t("Hide available titles"), Some(t("Leave out what's already on your media server from discover rows")), p.hide_available, |on| {
        prefs::update(|p| p.hide_available = on);
    }));
    col.append(&g);
    col.append(&backup_section(win));
    let page = util::page(t("Settings"), &util::scroll(&util::clamp(&col))).0;
    page.set_tag(Some("appsettings"));
    page
}

fn notifications(win: &Window, p: &prefs::Prefs) -> gtk::Widget {
    let g = util::group(Some(t("Notifications")));
    let w = win.clone();
    g.add(&util::switch_row(Some("preferences-system-notifications-symbolic"), t("Notifications"), Some(t("Checks your server in the background")), p.notify_enabled, move |on| {
        prefs::update(|p| p.notify_enabled = on);
        let w2 = w.clone();
        rt::spawn_local(async move {
            // With notifications on, the sign-in can't stay sealed by the app lock (the check needs it).
            rt::run(session::reseal()).await;
            notify::schedule();
            rebuild(&w2);
        });
    }));
    if p.notify_enabled {
        let w = win.clone();
        g.add(&util::switch_row(Some("system-run-symbolic"), t("Run in the background"), Some(t("Keeps SeerrCtrl running after you close it, and starts it when you log in. Off: no notifications while it's closed.")), p.run_in_background, move |on| {
            prefs::update(|p| p.run_in_background = on);
            notify::schedule();
            rebuild(&w);
        }));
        g.add(&util::switch_row(None, t("Your requests"), Some(t("Approved, declined, failed, now available")), p.notify_mine, |on| {
            prefs::update(|p| p.notify_mine = on);
        }));
        if session::can(&[perm::MANAGE_REQUESTS]) {
            g.add(&util::switch_row(None, t("Requests to approve"), Some(t("New requests, with Approve and Decline buttons")), p.notify_pending, |on| {
                prefs::update(|p| p.notify_pending = on);
            }));
        }
        g.add(&util::switch_row(None, t("Issues"), Some(if session::can(&[perm::MANAGE_ISSUES]) { t("New issues, and replies on issues you reported") } else { t("Replies and fixes on issues you reported") }), p.notify_issues, |on| {
            prefs::update(|p| p.notify_issues = on);
        }));
        let every = [15u32, 30, 60];
        let cur = every.iter().position(|e| *e == p.notify_every).unwrap_or(0) as u32;
        g.add(&util::choice_row(Some("alarm-symbolic"), t("Check every"), &[t("15 min"), t("30 min"), t("1 hour")], cur, move |i| {
            prefs::update(|p| p.notify_every = every[i as usize]);
            notify::schedule();
        }));
        push_rows(win, &g, p);
        g.add(&util::nav_row(Some("view-refresh-symbolic"), t("Check now"), Some(t("Run a check straight away")), || notify::check_now(None)));
    }
    g.upcast()
}

/// Instant notifications: off (background checks only) or ntfy, its status, setup and a test.
fn push_rows(win: &Window, g: &adw::PreferencesGroup, p: &prefs::Prefs) {
    let w = win.clone();
    let choice = util::choice_row(Some("weather-storm-symbolic"), t("Instant notifications"), &[t("Off (background checks only)"), t("ntfy")], p.push_enabled as u32, move |i| {
        let mut on = i == 1;
        if on && prefs::load().push_server.trim().is_empty() {
            w.toast(t("Enter your ntfy server first (your own, or a public one such as https://ntfy.sh)"));
            on = false;
        }
        prefs::update(|p| {
            p.push_enabled = on;
            if on {
                if p.push_endpoint.is_none() {
                    p.push_endpoint = Some(notify::new_endpoint(&p.push_server));
                }
            } else {
                p.push_endpoint = None;
                p.push_last = 0;
            }
        });
        notify::schedule();
        rebuild(&w);
    });
    g.add(&choice);
    g.add(&util_caption(t("With ntfy, Seerr's webhook wakes SeerrCtrl the moment something happens. ntfy is the only push app SeerrCtrl uses, and background checks keep running as a fallback.")));
    if !p.push_enabled {
        // The ntfy server to use (ntfy.sh, or your own).
        let e = adw::EntryRow::builder().title(t("ntfy server")).text(&p.push_server).show_apply_button(true).build();
        crate::ui::hint::fits(&e);
        e.add_prefix(&util::row_tile("network-server-symbolic"));
        e.connect_apply(|e| {
            let s = api::normalize(&e.text());
            if !s.is_empty() {
                prefs::update(|p| p.push_server = s.clone());
                e.set_text(&s);
            }
        });
        g.add(&e);
    }
    let status = match (p.push_enabled, notify::push_status()) {
        (false, _) => t("Off. Background checks only").to_string(),
        (true, PushStatus::Unavailable) => t("ntfy's server can't be reached right now. Your push address stays the same, and background checks keep running.").to_string(),
        (true, _) if p.push_last > 0 => f("On. Last push {a0}", &[("a0", &crate::api::json::time_ago(glib::DateTime::from_unix_utc(p.push_last).ok().and_then(|d| d.format_iso8601().ok()).as_deref()).unwrap_or_default() as &dyn std::fmt::Display)]),
        (true, _) => t("On. Nothing pushed yet: set up Seerr's webhook below").to_string(),
    };
    g.add(&util::info_row(None, t("Push status"), Some(&status)));
    if let (true, Some(endpoint)) = (p.push_enabled, p.push_endpoint.clone()) {
        let w = win.clone();
        g.add(&util::nav_row(Some("network-server-symbolic"), t("Set up Seerr's webhook"), Some(t("The webhook address and JSON payload to give Seerr")), move || w.push(&push_setup(&w))));
        let row = adw::ActionRow::builder().title(t("Send a test push")).subtitle(t("Posts to your push address, like Seerr will, and shows a test notification when it arrives")).activatable(true).build();
        row.add_prefix(&util::row_tile("mail-send-symbolic"));
        row.connect_activated(move |_| {
            let e = endpoint.clone();
            rt::spawn_local(async move {
                let ok = rt::run(notify::send_test(e)).await;
                util::toast(if ok { t("Sent. A test notification shows when it arrives.") } else { t("Couldn't reach the push address. Is your ntfy server reachable from this phone?") });
            });
        });
        g.add(&row);
    }
}

fn util_caption(text: &str) -> gtk::Widget {
    let l = util::label(text, &["caption", "dim-label"]);
    util::margins(&l, 6, 12, 6);
    l.upcast()
}

/// What to set in Seerr's webhook agent, with copy buttons, and (for those who may change Seerr's
/// settings) a button that sets it all up after confirming.
pub fn push_setup(win: &Window) -> adw::NavigationPage {
    let col = util::vbox(18);
    util::margins(&col, 12, 16, 32);
    let endpoint = prefs::load().push_endpoint;
    match endpoint {
        None => col.append(&util::label(t("Waiting for ntfy to give a push address…"), &["dim-label"])),
        Some(endpoint) => {
            col.append(&util::label(t("Seerr sends events to SeerrCtrl through its Webhook notification agent. It posts to your push address on your ntfy server, and ntfy wakes SeerrCtrl, which then asks your Seerr server for the details and shows the notification. The payload holds only the kind of event and numbers, no titles or names."), &["dim-label"]));
            if session::can(&[perm::MANAGE_SETTINGS]) {
                let g = util::group(Some(t("Automatic")));
                g.set_description(Some(t("This changes a server setting for everyone: Seerr's Webhook agent can only post to one address. Your Seerr server must be able to reach your ntfy server.")));
                let ep = endpoint.clone();
                g.add(&util::nav_row(Some("starred-symbolic"), t("Set up Seerr's webhook for me"), Some(t("Turns on Seerr's Webhook agent with your push address and payload")), move || {
                    let ep = ep.clone();
                    rt::spawn_local(async move {
                        // Read the current webhook first, so the question can say what gets replaced.
                        let cur = match rt::run(async { api::get("/settings/notifications/webhook", &[]).await }).await {
                            Ok(v) => v,
                            Err(e) => return util::toast(&util::err_text(&e)),
                        };
                        let old_url = cur.o("options").s("webhookUrl");
                        let replaces = cur.b("enabled") && old_url.as_ref().map(|u| *u != ep).unwrap_or(false);
                        let body_text = if replaces { f("Seerr's Webhook agent already posts to {a0}. That address will be replaced by your push address, so whatever used it stops getting events from Seerr.", &[("a0", &old_url.clone().unwrap_or_default() as &dyn std::fmt::Display)]) } else { t("Seerr's Webhook agent will be turned on and post request and issue events to your push address on your ntfy server.").to_string() };
                        let auth = if old_url.as_deref() == Some(ep.as_str()) { cur.o("options").s("authHeader").unwrap_or_default() } else { String::new() };
                        let ep2 = ep.clone();
                        util::confirm(t("Change Seerr's webhook?"), Some(&body_text), t("Set up"), false, move || {
                            let body = json!({
                                "enabled": true, "embedPoster": false, "types": notify::WEBHOOK_TYPES,
                                "options": {"webhookUrl": ep2, "jsonPayload": notify::TEMPLATE, "authHeader": auth, "customHeaders": [], "supportVariables": false},
                            });
                            util::act(Some(t("Seerr's webhook is set up. Send a test from Seerr or make a request to try it.").into()), async move { api::post("/settings/notifications/webhook", body).await }, |_| {});
                        });
                    });
                }));
                col.append(&g);
            }
            let g = util::group(Some(t("By hand")));
            g.set_description(Some(t("Background checks keep running whatever you set here, so nothing is missed if a push doesn't arrive.")));
            let w = win.clone();
            g.add(&util::nav_row(Some("network-server-symbolic"), t("1. Open the Webhook agent"), Some(t("In Seerr: Settings › Notifications › Webhook (or in SeerrCtrl: More › Server settings › Notifications › Webhook), and turn on Enable agent.")), move || {
                if session::can(&[perm::MANAGE_SETTINGS]) {
                    w.push(&admin::agent_page("webhook"));
                }
            }));
            let r = util::info_row(Some("insert-link-symbolic"), t("2. Webhook URL"), Some(&endpoint));
            let copy = util::icon_button("edit-copy-symbolic", t("Copy"));
            copy.set_valign(gtk::Align::Center);
            let e2 = endpoint.clone();
            copy.connect_clicked(move |_| util::copy(&e2));
            r.add_suffix(&copy);
            g.add(&r);
            g.add(&util::info_row(None, t("3. Authorization header"), Some(t("Leave it empty, unless your ntfy server needs a login to publish."))));
            let r = util::info_row(Some("seerr-code-symbolic"), t("4. JSON payload"), Some(t("Tap to copy, then replace Seerr's payload with it:")));
            let copy = util::icon_button("edit-copy-symbolic", t("Copy"));
            copy.set_valign(gtk::Align::Center);
            copy.connect_clicked(|_| util::copy(notify::TEMPLATE));
            r.add_suffix(&copy);
            g.add(&r);
            let code = util::label(notify::TEMPLATE, &["monospace", "caption"]);
            code.set_selectable(true);
            util::margins(&code, 10, 16, 10);
            g.add(&code);
            g.add(&util::info_row(None, t("5. Notification types"), Some(t("Tick every request and issue type, then Save."))));
            col.append(&g);
        }
    }
    util::page(t("Seerr's webhook"), &util::scroll(&util::clamp(&col))).0
}

fn backup_section(win: &Window) -> gtk::Widget {
    let b = util::vbox(8);
    let g = util::group(Some(t("Back up and restore")));
    let w = win.clone();
    g.add(&util::nav_row(Some("document-save-symbolic"), t("Save settings to a file"), Some(t("Pick where to keep it")), move || {
        let today = glib::DateTime::now_local().ok().and_then(|d| d.format("%Y-%m-%d").ok()).map(|s| s.to_string()).unwrap_or_default();
        let dlg = gtk::FileDialog::builder().initial_name(format!("seerrctrl-settings-{today}.json")).build();
        crate::ui::lock::expect_return();
        dlg.save(Some(w.widget()), gio::Cancellable::NONE, |r| {
            let Ok(file) = r else { return };
            let now = glib::DateTime::now_local().ok().and_then(|d| d.format_iso8601().ok()).map(|s| s.to_string()).unwrap_or_default();
            let text = backup::export(&prefs::load(), &now);
            let ok = file.replace_contents(text.as_bytes(), None, false, gio::FileCreateFlags::REPLACE_DESTINATION, gio::Cancellable::NONE).is_ok();
            util::toast(if ok { t("Settings saved") } else { t("Couldn't save the file") });
        });
    }));
    let w = win.clone();
    g.add(&util::nav_row(Some("document-open-symbolic"), t("Restore settings from a file"), Some(t("Shows what will change and asks first")), move || {
        let filter = gtk::FileFilter::new();
        filter.add_mime_type("application/json");
        filter.add_mime_type("text/plain");
        filter.add_suffix("json");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dlg = gtk::FileDialog::builder().filters(&filters).build();
        crate::ui::lock::expect_return();
        let w2 = w.clone();
        dlg.open(Some(w.widget()), gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let text = file.load_contents(gio::Cancellable::NONE).ok().filter(|(b, _)| b.len() <= backup::MAX_BYTES).and_then(|(b, _)| String::from_utf8(b.to_vec()).ok());
            match text.map(|t| backup::parse(&t)) {
                Some(Ok(b)) => ask_restore(&w2, b),
                Some(Err(backup::BackupError::TooNew)) => util::toast(t("That file was made by a newer SeerrCtrl. Update the app first.")),
                _ => util::toast(t("That isn't a SeerrCtrl settings file")),
            }
        });
    }));
    b.append(&g);
    b.append(&util::label(t("A small file with SeerrCtrl's own settings: poster size, the browsing switches, which notifications you want and how often the background check runs, and the two hide switches. Your server's address, your sign-in, the app PIN and a trusted certificate are never in it. Restoring never touches the app lock, never turns notifications or instant notifications on or off, never turns a hide switch off and never turns on profile pictures from Gravatar and Plex."), &["caption", "dim-label"]));
    b.upcast()
}

fn ask_restore(win: &Window, b: backup::Backup) {
    let (on, off) = (t("on"), t("off"));
    let flag = |v: bool| if v { on } else { off };
    let sizes = [t("Small"), t("Medium"), t("Large")];
    let mut lines = vec![];
    if let Some(s) = b.poster_size {
        lines.push(format!("{}: {}", t("Poster size"), sizes[s as usize]));
    }
    if let Some(v) = b.hide_available {
        lines.push(format!("{}: {}", t("Hide available titles"), flag(v)));
    }
    for (v, name) in [(b.notify_mine, t("Your requests")), (b.notify_pending, t("Requests to approve")), (b.notify_issues, t("Issues"))] {
        if let Some(v) = v {
            lines.push(format!("{}: {}", f("Notify: {a0}", &[("a0", &name as &dyn std::fmt::Display)]), flag(v)));
        }
    }
    if let Some(m) = b.notify_every {
        lines.push(f("Check every {a0} minutes", &[("a0", &m as &dyn std::fmt::Display)]));
    }
    let list = if lines.is_empty() { t("Nothing: the file has no settings this version knows.").to_string() } else { lines.iter().map(|l| format!("• {l}")).collect::<Vec<_>>().join("\n") };
    let date: String = b.created_at.chars().take(10).collect();
    let body = f("Saved on {a0}. Your settings are replaced with:\n\n{a1}", &[("a0", &if date.is_empty() { "?".to_string() } else { date } as &dyn std::fmt::Display), ("a1", &list as &dyn std::fmt::Display)]);
    let (w, b) = (win.clone(), Rc::new(b));
    util::confirm(t("Restore these settings?"), Some(&body), t("Restore"), false, move || {
        let mut p = prefs::load();
        backup::restore(&b, &mut p);
        let ok = prefs::save(&p);
        notify::schedule();
        rebuild(&w);
        if ok {
            util::toast(t("Settings restored"));
        }
    });
}
