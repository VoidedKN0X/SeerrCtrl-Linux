// SPDX-License-Identifier: GPL-3.0-only
//! Every server settings page of the web UI (AdminSettings.kt): general, users, network, the
//! media server and its libraries, Radarr/Sonarr, metadata, Tautulli, override rules, notification
//! agents, discover sliders, jobs and caches, logs, and about.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use crate::api::models::MediaServer;
use crate::api::{self, J, json as js};
use crate::data::session;
use crate::i18n::{f, pf, t};
use crate::rt;
use crate::ui::jsonform::{self, Form, Spec};
use crate::ui::users::{notification_types, permission_editor};
use crate::ui::util;
use crate::ui::window::Window;

pub fn page(win: &Window) -> adw::NavigationPage {
    let ms = session::media_server();
    let col = util::vbox(18);
    util::margins(&col, 12, 16, 120);
    let add = |g: &adw::PreferencesGroup, icon: &str, title: &str, sub: &str, section: &'static str| {
        let w = win.clone();
        g.add(&util::nav_row(Some(icon), title, Some(sub), move || w.push(&section_page(&w, section))));
    };
    let g = util::group(Some(t("Server")));
    add(&g, "emblem-system-symbolic", t("General"), t("Title, URL, image cache, discover region, display options"), "general");
    add(&g, "system-users-symbolic", t("Users"), t("Sign-in methods, default permissions and quotas"), "users");
    add(&g, "network-wired-symbolic", t("Network settings"), t("Proxy, CSRF, DNS cache, timeouts"), "network");
    add(&g, "help-about-symbolic", t("About"), t("Version, totals, paths"), "about");
    col.append(&g);
    let g = util::group(Some(t("Media")));
    add(&g, "video-x-generic-symbolic", if ms != MediaServer::None { ms.label() } else { t("Media server") }, t("Connection, libraries and scans"), "mediaserver");
    add(&g, "network-server-symbolic", t("Services"), t("Radarr and Sonarr servers"), "services");
    add(&g, "preferences-system-symbolic", t("Metadata"), t("Metadata providers for movies, series and anime"), "metadata");
    if ms == MediaServer::Plex {
        add(&g, "drive-harddisk-symbolic", t("Tautulli"), t("Watch history from Tautulli"), "tautulli");
    }
    add(&g, "view-list-symbolic", t("Override rules"), t("Route requests to specific servers and profiles"), "overrides");
    col.append(&g);
    let g = util::group(Some(t("Behaviour")));
    add(&g, "preferences-system-notifications-symbolic", t("Notifications"), t("Email, Discord, Telegram, webhooks and more"), "notifications");
    add(&g, "seerr-compass-symbolic", t("Discover"), t("Choose and order the discover sliders"), "discover");
    add(&g, "alarm-symbolic", t("Jobs & cache"), t("Run scans now, change schedules, flush caches"), "jobs");
    add(&g, "text-x-generic-symbolic", t("Logs"), t("Server log, filterable by level"), "logs");
    col.append(&g);
    let (p, h) = util::page(t("Server settings"), &util::scroll(&util::clamp(&col)));
    h.set_subtitle(&session::app_title());
    p
}

pub fn section_page(win: &Window, section: &str) -> adw::NavigationPage {
    match section {
        "general" => settings_form(t("General"), "/settings/main", general_spec(), false, true),
        "users" => users_settings(),
        "network" => settings_form(t("Network settings"), "/settings/network", network_spec(), false, false),
        "mediaserver" => media_server(),
        "metadata" => settings_form(t("Metadata"), "/settings/metadatas", Spec::default().labels(&[("tv", t("Series")), ("anime", t("Anime"))]), true, false),
        "tautulli" => settings_form(t("Tautulli"), "/settings/tautulli", Spec::default().labels(&[("urlBase", t("URL base")), ("externalUrl", t("External URL"))]).types(&[("port", "int")]).also(&["hostname", "port", "useSsl", "urlBase", "apiKey", "externalUrl"]), false, false),
        "services" => services(win),
        "notifications" => agents_page(win),
        "discover" => sliders(),
        "jobs" => jobs(),
        "logs" => logs(),
        "about" => about(),
        "overrides" => overrides(),
        _ => util::page("", &gtk::Box::new(gtk::Orientation::Vertical, 0)).0,
    }
}

fn general_spec() -> Spec {
    Spec::default()
        .labels(&[
            ("applicationTitle", t("Application title")), ("applicationUrl", t("Application URL")), ("cacheImages", t("Cache images locally")),
            ("hideAvailable", t("Hide available media")), ("hideBlocklisted", t("Hide blocklisted items")), ("hideRequested", t("Hide requested media")),
            ("discoverRegion", t("Discover region (ISO code)")), ("streamingRegion", t("Streaming region (ISO code)")), ("originalLanguage", t("Discover language (ISO codes)")),
            ("partialRequestsEnabled", t("Allow partial series requests")), ("enableSpecialEpisodes", t("Allow special episode requests")),
            ("youtubeUrl", t("YouTube URL")), ("versionCheck", t("Check for updates")), ("blocklistedTags", t("Blocklisted tags")),
            ("blocklistedTagsLimit", t("Blocklisted tags limit")), ("blocklistRegion", t("Blocklist region")), ("blocklistLanguage", t("Blocklist language")),
        ])
        .help("apiKey", t("Read-only here. Use Regenerate to make a new one."))
        .help("cacheImages", t("Proxy and cache TMDB images through Seerr"))
        .help("applicationUrl", t("Used in notifications and links"))
        .read_only(&["apiKey", "mediaServerType"])
        .hide(&["mediaServerType", "locale", "localLogin", "mediaServerLogin", "newPlexLogin", "defaultPermissions", "defaultQuotas"])
        .order(&["applicationTitle", "applicationUrl", "apiKey"])
}

fn network_spec() -> Spec {
    Spec::default()
        .labels(&[
            ("csrfProtection", t("CSRF protection")), ("forceIpv4First", t("Force IPv4 resolution first")), ("trustProxy", t("Trust proxy (behind a reverse proxy)")),
            ("apiRequestTimeout", t("API request timeout (ms)")), ("bypassFilter", t("Bypass proxy for addresses")), ("bypassLocalAddresses", t("Bypass proxy for local addresses")),
            ("forceMinTtl", t("Minimum TTL (s)")), ("forceMaxTtl", t("Maximum TTL (s, -1 = off)")),
            ("enabled", t("Enabled")), ("hostname", t("Hostname or IP")), ("port", t("Port")), ("useSsl", t("Use SSL")), ("user", t("User")), ("password", t("Password")),
            ("dnsCache", t("DNS cache")),
        ])
        .help("csrfProtection", t("Only turn on if you know what it does; it can lock you out of the web UI over plain HTTP."))
}

fn wrap(col: &gtk::Box) -> gtk::Widget {
    util::margins(col, 12, 16, 120);
    util::scroll(&util::clamp(col)).upcast()
}

/// A settings object as a form with Save (and Regenerate API key on General).
fn settings_form(title: &str, path: &'static str, spec: Spec, put: bool, regen: bool) -> adw::NavigationPage {
    let slot = util::Slot::new();
    let reload: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let rl = reload.clone();
    // What was typed and not saved yet, for the page that is drawn after a new key.
    let keep: Rc<RefCell<Option<Value>>> = Rc::new(RefCell::new(None));
    let r = util::load(&slot, move || async move { api::get(path, &[]).await }, move |mut data| {
        // Seerr answers {} for a Tautulli it hasn't been told about yet: offer its fields anyway.
        if path == "/settings/tautulli" && data.as_object().is_some_and(|o| o.is_empty()) {
            data = serde_json::json!({"hostname": "", "port": 8181, "useSsl": false, "urlBase": "", "apiKey": "", "externalUrl": ""});
        }
        let kept = keep.take();
        let typed = kept.is_some();
        if let Some(mut k) = kept {
            k["apiKey"] = data["apiKey"].clone();
            data = k;
        }
        let form = Form::new(data);
        form.dirty.set(typed);
        let col = util::vbox(14);
        col.append(&jsonform::fields(&form, &spec, ""));
        // (Below each other when they don't fit beside each other: large text.)
        let row = adw::WrapBox::builder().child_spacing(8).line_spacing(8).align(1.0).build();
        if regen {
            let b = util::button(t("Regenerate API key"), &["pill"]);
            let (rl, keep, form) = (rl.clone(), keep.clone(), Rc::downgrade(&form));
            b.connect_clicked(move |_| {
                let (rl, keep, form) = (rl.clone(), keep.clone(), form.clone());
                let d = util::confirm(t("Regenerate API key?"), Some(t("Everything that uses the old key stops working until you give it the new one.")), t("Regenerate"), true, move || {
                    let (rl, keep, form) = (rl.clone(), keep.clone(), form.clone());
                    util::act(Some(t("New API key generated").into()), async { api::post0("/settings/main/regenerate").await }, move |_| {
                        keep.replace(form.upgrade().filter(|x| x.dirty.get()).map(|x| x.value()));
                        if let Some(r) = rl.borrow().clone() {
                            r(true);
                        }
                    });
                });
                d.set_default_response(Some("cancel"));
            });
            row.append(&b);
        }
        let save = jsonform::save_button(&form, t("Save"));
        let f2 = form.clone();
        save.connect_clicked(move |_| {
            // Seerr refuses its own API key in the general settings ("read-only"), and keeps what isn't sent.
            let body = if regen { f2.value_without(&["apiKey", "mediaServerType", "locale", "localLogin", "mediaServerLogin", "newPlexLogin", "defaultPermissions", "defaultQuotas"]) } else { f2.value() };
            let f3 = f2.clone();
            util::act(Some(t("Saved").into()), async move { if put { api::put(path, body).await } else { api::post(path, body).await } }, move |_| {
                f3.saved();
                rt::spawn_local(async {
                    let _ = rt::run(session::refresh()).await;
                });
            });
        });
        row.append(&save);
        col.append(&row);
        wrap(&col)
    });
    reload.replace(Some(r));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = reload.clone(); move || drop(c.take()) });
    util::page(title, slot.widget()).0
}

fn users_settings() -> adw::NavigationPage {
    let slot = util::Slot::new();
    let reload: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let rl = reload.clone();
    let get = || async {
        let main = api::get("/settings/main", &[]).await?;
        // (Without them, the page would show none, and save that. Seerr always names both quotas, "{}" when there is no limit.)
        let quotas = &main["defaultQuotas"];
        if main["defaultPermissions"].is_i64() && quotas["movie"].is_object() && quotas["tv"].is_object() { Ok(main) } else { Err(api::unread(200)) }
    };
    let r = util::load(&slot, get, move |main| {
        let mut q = main["defaultQuotas"].clone();
        for k in ["movie", "tv"] {
            for f_ in ["quotaLimit", "quotaDays"] {
                if q[k].get(f_).is_none() {
                    q[k][f_] = Value::Null;
                }
            }
        }
        let mut subset = json!({});
        for k in ["localLogin", "mediaServerLogin", "newPlexLogin"] {
            if let Some(v) = main.get(k) {
                subset[k] = v.clone();
            }
        }
        subset["defaultQuotas"] = q;
        let mut spec = Spec::default()
            .labels(&[
                ("localLogin", t("Allow email & password sign-in")), ("mediaServerLogin", t("Allow media server sign-in")), ("newPlexLogin", t("Allow new Plex users to sign in")),
                ("defaultQuotas", t("Default request limits")), ("movie", t("Movie requests")), ("tv", t("Series")), ("quotaLimit", t("Request limit")), ("quotaDays", t("Period (days)")),
            ])
            .types(&[("quotaLimit", "int"), ("quotaDays", "int")]);
        if session::media_server() != MediaServer::Plex {
            spec = spec.hide(&["newPlexLogin"]);
        }
        let form = Form::new(subset);
        let col = util::vbox(14);
        col.append(&jsonform::fields(&form, &spec, ""));
        col.append(&util::label(t("Default permissions for new users"), &["heading", "accent"]));
        let initial = main.i("defaultPermissions");
        let perms = Rc::new(Cell::new(initial));
        let save = util::button(t("Save"), &["suggested-action", "pill"]);
        save.set_halign(gtk::Align::End);
        save.set_sensitive(false);
        let upd: Rc<dyn Fn()> = {
            let (s, f2, p) = (save.clone(), Rc::downgrade(&form), perms.clone());
            Rc::new(move || {
                if let Some(f2) = f2.upgrade() {
                    s.set_sensitive(f2.right() && (f2.dirty.get() || p.get() != initial));
                }
            })
        };
        let u = upd.clone();
        form.on_change(move || u());
        col.append(&permission_editor(perms.clone(), true, upd));
        col.append(&save);
        let rl = rl.clone();
        save.connect_clicked(move |_| {
            // Only what this page shows: Seerr keeps the rest.
            let mut body = form.value();
            body["defaultPermissions"] = json!(perms.get());
            let (f3, rl) = (form.clone(), rl.clone());
            util::act(Some(t("Saved").into()), async move { api::post("/settings/main", body).await }, move |_| {
                f3.saved();
                if let Some(r) = rl.borrow().clone() {
                    r(true);
                }
            });
        });
        wrap(&col)
    });
    reload.replace(Some(r));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = reload.clone(); move || drop(c.take()) });
    util::page(t("User settings"), slot.widget()).0
}

fn media_server() -> adw::NavigationPage {
    let ms = session::media_server();
    let key = if ms == MediaServer::Plex { "plex" } else { "jellyfin" };
    let slot = util::Slot::new();
    util::load(&slot, move || async move { api::get(&format!("/settings/{key}"), &[]).await }, move |data| {
        let col = util::vbox(14);
        col.append(&util::label(t("Connection"), &["heading", "accent"]));
        let mut spec = Spec::default()
            .hide(&["libraries", "machineId", "apiKey", "serverId", "serverID"])
            .labels(&[("ip", t("Hostname or IP")), ("useSsl", t("Use SSL")), ("urlBase", t("URL base")), ("externalHostname", t("External URL")), ("jellyfinForgotPasswordUrl", t("Forgot password URL")), ("webAppUrl", t("Web app URL"))]);
        // (Seerr asks the media server itself for its name.)
        spec = spec.read_only(&["name"]);
        if key == "plex" {
            spec = spec.also(&["webAppUrl"]);
        }
        let form = Form::new(data);
        col.append(&jsonform::fields(&form, &spec, ""));
        let save = jsonform::save_button(&form, t("Save connection"));
        let f2 = form.clone();
        save.connect_clicked(move |_| {
            // Only the connection: Seerr keeps the rest, and the libraries may have changed since this was read.
            let body = f2.value_without(&["libraries", "name", "machineId", "serverId", "serverID", "apiKey"]);
            let f3 = f2.clone();
            util::act(Some(t("Saved").into()), async move { api::post(&format!("/settings/{key}"), body).await }, move |_| f3.saved());
        });
        col.append(&save);
        col.append(&util::label(t("Libraries"), &["heading", "accent"]));
        let libs = adw::PreferencesGroup::new();
        libs.add_css_class("ctrl-group");
        let scan_box = util::vbox(8);
        scan_box.add_css_class("card");
        scan_box.add_css_class("padded-card");
        let poll: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let p: Rc<dyn Fn()> = {
            let (libs, scan_box, poll2) = (libs.clone(), scan_box.clone(), poll.clone());
            Rc::new(move || {
                let (libs, scan_box, poll2) = (libs.clone(), scan_box.clone(), poll2.clone());
                rt::spawn_local(async move {
                    let read = rt::run(async move { api::libraries::read(key).await }).await;
                    // Rebuilt from scratch: remove every row.
                    let mut rows = vec![];
                    let mut i = 0;
                    while let Some(r) = libs_row(&libs, i) {
                        rows.push(r);
                        i += 1;
                    }
                    for r in rows {
                        libs.remove(&r);
                    }
                    libs.set_sensitive(true);
                    match read {
                        Ok(l) => {
                            for lib in &l {
                                let name = lib.s("name").unwrap_or_default();
                                let kind = match lib.s("type").as_deref() {
                                    Some("movie") => t("Movies").to_string(),
                                    Some("show" | "tv") => t("Series").to_string(),
                                    k => k.map(js::humanize).unwrap_or_default(),
                                };
                                let id = lib.s("id").unwrap_or_default();
                                let row = adw::SwitchRow::builder().title(glib::markup_escape_text(&name)).subtitle(kind).active(lib.b("enabled")).build();
                                let (pp, group) = (poll2.clone(), libs.downgrade());
                                row.connect_active_notify(move |r| {
                                    let (on, id, pp) = (r.is_active(), id.clone(), pp.clone());
                                    if let Some(g) = group.upgrade() {
                                        g.set_sensitive(false);
                                    }
                                    rt::spawn_local(async move {
                                        if let Err(e) = rt::run(async move { api::libraries::set(key, &id, on).await }).await {
                                            util::toast(&util::err_text(&e));
                                        }
                                        // Also after a refusal: the switches show what Seerr has.
                                        let again = pp.borrow().clone();
                                        if let Some(p) = again {
                                            p();
                                        }
                                    });
                                });
                                libs.add(&row);
                            }
                        }
                        Err(e) => libs.add(&adw::ActionRow::builder().use_markup(false).title(util::err_text(&e)).title_lines(0).build()),
                    }
                    // The full scan, followed every 2 seconds while it runs.
                    loop {
                        let sc = rt::run(async move { api::get(&format!("/settings/{key}/sync"), &[]).await }).await;
                        while let Some(c) = scan_box.first_child() {
                            scan_box.remove(&c);
                            crate::ui::release::removed(&c);
                        }
                        let sc = sc.unwrap_or(Value::Null);
                        let running = sc.b("running");
                        if running {
                            let (total, prog) = (sc.i("total"), sc.i("progress"));
                            scan_box.append(&util::label(&f("Scanning {a0}… {a1} of {a2}", &[("a0", &sc.o("currentLibrary").s("name").unwrap_or_default() as &dyn std::fmt::Display), ("a1", &prog as &dyn std::fmt::Display), ("a2", &total as &dyn std::fmt::Display)]), &[]));
                            let bar = gtk::ProgressBar::new();
                            bar.set_fraction(if total > 0 { prog as f64 / total as f64 } else { 0.0 });
                            scan_box.append(&bar);
                            let b = util::icon_text_button("media-playback-stop-symbolic", t("Cancel scan"), &[]);
                            let pp = poll2.clone();
                            b.connect_clicked(move |_| {
                                let pp = pp.clone();
                                util::act(Some(t("Scan cancelled").into()), async move { api::post(&format!("/settings/{key}/sync"), json!({"cancel": true})).await }, move |_| {
                                    if let Some(p) = pp.borrow().clone() {
                                        p();
                                    }
                                });
                            });
                            scan_box.append(&b);
                        } else {
                            scan_box.append(&util::label(t("Checks every enabled library for new and removed items. Recently added items are also picked up by a scheduled job."), &["caption"]));
                            let b = util::icon_text_button("media-playback-start-symbolic", t("Start full scan"), &["suggested-action"]);
                            let pp = poll2.clone();
                            b.connect_clicked(move |_| {
                                let pp = pp.clone();
                                util::act(Some(t("Scan started").into()), async move { api::post(&format!("/settings/{key}/sync"), json!({"start": true})).await }, move |_| {
                                    if let Some(p) = pp.borrow().clone() {
                                        p();
                                    }
                                });
                            });
                            scan_box.append(&b);
                        }
                        if !running || scan_box.root().is_none() {
                            break;
                        }
                        glib::timeout_future_seconds(2).await;
                    }
                });
            })
        };
        poll.replace(Some(p.clone()));
        // The closure holds itself through poll: let go of it when the screen closes (release.rs).
        crate::ui::release::on_close(&scan_box, { let c = poll.clone(); move || drop(c.take()) });
        let sync = util::icon_text_button("view-refresh-symbolic", t("Sync libraries"), &[]);
        sync.set_halign(gtk::Align::Start);
        let pp = p.clone();
        sync.connect_clicked(move |_| {
            let pp = pp.clone();
            util::act(Some(t("Libraries synced").into()), async move { api::libraries::sync(key).await }, move |_| pp());
        });
        col.append(&sync);
        col.append(&libs);
        col.append(&util::label(t("Full library scan"), &["heading", "accent"]));
        col.append(&scan_box);
        p();
        wrap(&col)
    });
    util::page(ms.label(), slot.widget()).0
}

/// The `i`th row added to a PreferencesGroup, if any (to clear it).
fn libs_row(g: &adw::PreferencesGroup, i: i32) -> Option<gtk::Widget> {
    // PreferencesGroup keeps its rows in an inner GtkListBox.
    fn find_list(w: &gtk::Widget) -> Option<gtk::ListBox> {
        if let Ok(l) = w.clone().downcast::<gtk::ListBox>() {
            return Some(l);
        }
        let mut c = w.first_child();
        while let Some(ch) = c {
            if let Some(l) = find_list(&ch) {
                return Some(l);
            }
            c = ch.next_sibling();
        }
        None
    }
    let list = find_list(g.upcast_ref())?;
    list.row_at_index(i).map(|r| r.upcast())
}

fn services(win: &Window) -> adw::NavigationPage {
    let slot = util::Slot::new();
    let (p, header) = util::page(t("Services"), slot.widget());
    let w = win.clone();
    let r = util::load(&slot, || async { Ok((api::get("/settings/radarr", &[]).await?, api::get("/settings/sonarr", &[]).await?)) }, move |(radarr, sonarr)| {
        let col = util::vbox(18);
        for (kind, list) in [("radarr", radarr), ("sonarr", sonarr)] {
            let label = if kind == "radarr" { t("Radarr") } else { t("Sonarr") };
            let g = util::group(Some(label));
            for srv in js::arr(&list) {
                let mut parts = vec![format!("{}{}:{}{}", if srv.b("useSsl") { "https://" } else { "http://" }, srv.s("hostname").unwrap_or_default(), srv.i("port"), srv.s("baseUrl").unwrap_or_default())];
                if srv.b("is4k") {
                    parts.push("4K".into());
                }
                if srv.b("isDefault") {
                    parts.push(t("Default").into());
                }
                let (w, id) = (w.clone(), srv.i("id"));
                g.add(&util::nav_row(Some("network-server-symbolic"), &srv.s("name").unwrap_or_else(|| t("Server").into()), Some(&parts.join(" · ")), move || w.push(&service_editor(kind, Some(id)))));
            }
            let w = w.clone();
            g.add(&util::nav_row(Some("list-add-symbolic"), &f("Add {a0} server", &[("a0", &if kind == "radarr" { "Radarr" } else { "Sonarr" } as &dyn std::fmt::Display)]), None, move || w.push(&service_editor(kind, None))));
            col.append(&g);
        }
        wrap(&col)
    });
    let b = util::icon_button("view-refresh-symbolic", t("Refresh"));
    b.connect_clicked(move |_| r(true));
    header.pack_end(&b);
    p
}

fn new_service(kind: &str) -> Value {
    let mut v = json!({
        "name": "", "hostname": "", "port": if kind == "radarr" { 7878 } else { 8989 }, "apiKey": "", "useSsl": false, "baseUrl": "",
        "activeProfileId": null, "activeProfileName": "", "activeDirectory": "", "tags": [], "is4k": false, "isDefault": false,
        "externalUrl": "", "syncEnabled": false, "preventSearch": false, "tagRequests": false,
    });
    if kind == "radarr" {
        v["minimumAvailability"] = json!("released");
    } else {
        for (k, val) in [("seriesType", json!("standard")), ("animeSeriesType", json!("anime")), ("activeAnimeProfileId", Value::Null), ("activeAnimeProfileName", json!("")), ("activeAnimeDirectory", json!("")), ("activeLanguageProfileId", Value::Null), ("activeAnimeLanguageProfileId", Value::Null), ("animeTags", json!([])), ("enableSeasonFolders", json!(true))] {
            v[k] = val;
        }
    }
    v
}

/// The server as it is sent. (Without a language profile, Seerr takes the name left out, but not with nothing in it.)
fn service_body(form: &Form) -> Value {
    let mut v = form.value_without(&["id"]);
    if let Some(o) = v.as_object_mut() {
        o.retain(|k, v| k != "activeLanguageProfileId" || !v.is_null());
    }
    v
}

fn service_editor(kind: &'static str, id: Option<i64>) -> adw::NavigationPage {
    let label = if kind == "radarr" { t("Radarr") } else { t("Sonarr") };
    let slot = util::Slot::new();
    let title = if id.is_none() { f("Add {a0} server", &[("a0", &label as &dyn std::fmt::Display)]) } else { f("Edit {a0} server", &[("a0", &label as &dyn std::fmt::Display)]) };
    let (p, header) = util::page(&title, slot.widget());
    if let Some(id) = id {
        let b = util::icon_button("user-trash-symbolic", t("Delete"));
        let pg = p.clone();
        b.connect_clicked(move |_| {
            let pg = pg.clone();
            util::confirm(&f("Delete this {a0} server?", &[("a0", &label as &dyn std::fmt::Display)]), None, t("Delete"), true, move || {
                let pg = pg.clone();
                util::act(Some(t("Deleted").into()), async move { api::delete(&format!("/settings/{kind}/{id}"), &[]).await }, move |_| pop(&pg));
            });
        });
        header.pack_end(&b);
    }
    let pg = p.clone();
    util::load(
        &slot,
        move || async move {
            match id {
                None => Ok(new_service(kind)),
                Some(id) => js::arr(&api::get(&format!("/settings/{kind}"), &[]).await?).iter().find(|s| s.i("id") == id).cloned().ok_or_else(|| anyhow::anyhow!(t("Server not found"))),
            }
        },
        move |data| {
            let form = Form::new(data);
            let holder = util::vbox(14);
            let test: Rc<RefCell<Option<Value>>> = Rc::new(RefCell::new(None));
            let draw: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
            let d: Rc<dyn Fn()> = {
                let (holder, form, test, pg, draw2) = (holder.clone(), form.clone(), test.clone(), pg.clone(), draw.clone());
                Rc::new(move || {
                    while let Some(c) = holder.first_child() {
                        holder.remove(&c);
                        crate::ui::release::removed(&c);
                    }
                    let tr = test.borrow().clone();
                    let tv = tr.clone().unwrap_or(Value::Null);
                    let profiles: Vec<(String, String)> = tv.a("profiles").iter().map(|p| (p.i("id").to_string(), p.s("name").unwrap_or_default())).collect();
                    let folders: Vec<(String, String)> = tv.a("rootFolders").iter().map(|p| (p.s("path").unwrap_or_default(), p.s("path").unwrap_or_default())).collect();
                    let langs: Vec<(String, String)> = tv.a("languageProfiles").iter().map(|p| (p.i("id").to_string(), p.s("name").unwrap_or_default())).collect();
                    let mut spec = Spec::default()
                        .hide(&["id", "activeProfileName", "activeAnimeProfileName"])
                        .labels(&[
                            ("is4k", t("4K server")), ("isDefault", t("Default server")), ("useSsl", t("Use SSL")), ("apiKey", t("API key")), ("baseUrl", t("URL base")),
                            ("activeProfileId", t("Quality profile")), ("activeDirectory", t("Root folder")), ("activeAnimeProfileId", t("Anime quality profile")),
                            ("activeAnimeDirectory", t("Anime root folder")), ("activeLanguageProfileId", t("Language profile")), ("activeAnimeLanguageProfileId", t("Anime language profile")),
                            ("tags", t("Tag IDs")), ("animeTags", t("Anime tag IDs")), ("externalUrl", t("External URL")), ("syncEnabled", t("Enable scan")),
                            ("preventSearch", t("Don't search on add")), ("tagRequests", t("Tag requests with the user")), ("enableSeasonFolders", t("Season folders")),
                            ("minimumAvailability", t("Minimum availability")),
                        ])
                        .help("activeProfileId", if tr.is_none() { t("Test the connection to pick from the server's profiles") } else { "" })
                        .types(&[("tags", "intlist"), ("animeTags", "intlist"), ("activeProfileId", "int"), ("activeAnimeProfileId", "int"), ("activeLanguageProfileId", "int"), ("activeAnimeLanguageProfileId", "int")])
                        .order(&["name", "hostname", "port", "useSsl", "apiKey", "baseUrl", "is4k", "isDefault"])
                        // (Seerr doesn't add the switches to a server that was set up before it had them.)
                        .also(&["baseUrl", "externalUrl", "syncEnabled", "preventSearch", "tagRequests"]);
                    if kind == "sonarr" {
                        spec = spec.also(&["activeAnimeProfileId", "activeAnimeDirectory", "activeLanguageProfileId", "activeAnimeLanguageProfileId", "animeTags"]);
                    }
                    if !profiles.is_empty() {
                        spec = spec.choice("activeProfileId", profiles.clone()).choice("activeAnimeProfileId", profiles.clone());
                    }
                    if !folders.is_empty() {
                        spec = spec.choice("activeDirectory", folders.clone()).choice("activeAnimeDirectory", folders);
                    }
                    if !langs.is_empty() {
                        spec = spec.choice("activeLanguageProfileId", langs.clone()).choice("activeAnimeLanguageProfileId", langs);
                    }
                    let types = vec![("standard".to_string(), t("Standard").to_string()), ("daily".into(), t("Daily").into()), ("anime".into(), t("Anime").into())];
                    spec = spec
                        .choice("minimumAvailability", vec![("announced".into(), t("Announced").into()), ("inCinemas".into(), t("In cinemas").into()), ("released".into(), t("Released").into())])
                        .choice("seriesType", types.clone())
                        .choice("animeSeriesType", types);
                    holder.append(&jsonform::fields(&form, &spec, ""));
                    // Keep the profile names in step with the picked ids, as the web UI does.
                    if !profiles.is_empty() {
                        let (f2, pr) = (Rc::downgrade(&form), profiles.clone());
                        form.on_change(move || {
                            let Some(f2) = f2.upgrade() else { return };
                            for (idk, namek) in [("activeProfileId", "activeProfileName"), ("activeAnimeProfileId", "activeAnimeProfileName")] {
                                if let Some(pid) = f2.get(idk).as_i64() {
                                    if let Some(n) = pr.iter().find(|p| p.0 == pid.to_string()).map(|p| p.1.clone()) {
                                        if f2.get(namek).as_str() != Some(n.as_str()) {
                                            f2.obj.borrow_mut()[namek] = json!(n);
                                        }
                                    }
                                }
                            }
                        });
                    }
                    let tags = tv.a("tags");
                    if !tags.is_empty() {
                        holder.append(&util::label(&f("Tags on this server: {a0}", &[("a0", &tags.iter().map(|x| format!("{} = {}", x.i("id"), x.s("label").unwrap_or_default())).collect::<Vec<_>>().join(", ") as &dyn std::fmt::Display)]), &["caption"]));
                    }
                    let row = util::hbox(8);
                    row.set_halign(gtk::Align::End);
                    let tb = util::button(t("Test"), &["pill"]);
                    let (f2, test2, d2) = (form.clone(), test.clone(), draw2.clone());
                    tb.connect_clicked(move |_| {
                        let body = service_body(&f2);
                        let (f3, test3, d3) = (f2.clone(), test2.clone(), d2.clone());
                        util::act(Some(f("Connected to {a0}", &[("a0", &label as &dyn std::fmt::Display)])), async move { api::post(&format!("/settings/{kind}/test"), body).await }, move |res| {
                            if let Some(u) = res.s("urlBase") {
                                if f3.get("baseUrl").as_str().unwrap_or("").is_empty() {
                                    f3.set("baseUrl", json!(u));
                                }
                            }
                            test3.replace(Some(res));
                            if let Some(d) = d3.borrow().clone() {
                                d();
                            }
                        });
                    });
                    jsonform::needs_right(&form, &tb);
                    row.append(&tb);
                    let sb = util::button(t("Save"), &["suggested-action", "pill"]);
                    sb.set_sensitive(form.dirty.get() || id.is_none());
                    let (s2, f4) = (sb.clone(), Rc::downgrade(&form));
                    form.on_change(move || {
                        if let Some(f4) = f4.upgrade() {
                            s2.set_sensitive(f4.right() && (f4.dirty.get() || id.is_none()));
                        }
                    });
                    let (f2, pg2) = (form.clone(), pg.clone());
                    sb.connect_clicked(move |_| {
                        // The number is in the address; in the body Seerr refuses it ("read-only").
                        let body = service_body(&f2);
                        let pg3 = pg2.clone();
                        util::act(Some(t("Saved").into()), async move { match id { None => api::post(&format!("/settings/{kind}"), body).await, Some(id) => api::put(&format!("/settings/{kind}/{id}"), body).await } }, move |_| pop(&pg3));
                    });
                    row.append(&sb);
                    holder.append(&row);
                })
            };
            draw.replace(Some(d.clone()));
            // The closure holds itself through draw: let go of it when the screen closes (release.rs).
            crate::ui::release::on_close(&holder, { let c = draw.clone(); move || drop(c.take()) });
            d();
            let col = util::vbox(0);
            col.append(&holder);
            wrap(&col)
        },
    );
    p
}

fn pop(p: &adw::NavigationPage) {
    if let Some(w) = Window::current() {
        if w.nav().visible_page().as_ref() == Some(p) {
            w.pop();
        }
    }
}

fn agents() -> Vec<(&'static str, &'static str)> {
    vec![
        ("email", t("Email")), ("discord", t("Discord")), ("slack", t("Slack")), ("telegram", t("Telegram")), ("pushbullet", t("Pushbullet")),
        ("pushover", t("Pushover")), ("gotify", t("Gotify")), ("ntfy", "ntfy"), ("webhook", t("Webhook")), ("webpush", t("Web push")),
    ]
}

fn agents_page(win: &Window) -> adw::NavigationPage {
    let slot = util::Slot::new();
    let w = win.clone();
    util::load(
        &slot,
        || async {
            let mut out = vec![];
            for (k, l) in agents() {
                let on = api::get(&format!("/settings/notifications/{k}"), &[]).await.map(|v| v.b("enabled")).unwrap_or(false);
                out.push((k, l, on));
            }
            Ok(out)
        },
        move |list| {
            let g = util::group(None);
            for (k, l, on) in list {
                let w = w.clone();
                let r = util::nav_row(Some("preferences-system-notifications-symbolic"), l, Some(if on { t("On") } else { t("Off") }), move || w.push(&agent_page(k)));
                if on {
                    r.add_suffix(&util::pill(t("On"), "st-available"));
                }
                g.add(&r);
            }
            let col = util::vbox(0);
            col.append(&g);
            wrap(&col)
        },
    );
    util::page(t("Notifications"), slot.widget()).0
}

/// An agent's settings that Seerr leaves out of its answer while they aren't set, for a server of this version.
fn agent_also(agent: &str, version: &str) -> Vec<&'static str> {
    let num: Vec<u32> = version.trim_start_matches('v').split(['.', '-']).map_while(|p| p.parse().ok()).collect();
    // (A development version has no number. Older servers would keep what they don't know without using it.)
    let since = |a: u32, b: u32| !version.is_empty() && (num.len() < 2 || (num[0], num[1]) >= (a, b));
    let mut keys = match agent {
        "email" => vec!["options.authUser", "options.authPass", "options.pgpPrivateKey", "options.pgpPassword"],
        "discord" => vec!["options.botUsername", "options.botAvatarUrl"],
        "telegram" => vec!["options.botUsername"],
        "pushbullet" => vec!["options.channelTag"],
        "webhook" => vec!["options.authHeader"],
        "ntfy" => vec!["options.authMethodUsernamePassword", "options.username", "options.password", "options.authMethodToken", "options.token"],
        _ => vec![],
    };
    if agent == "webhook" && since(3, 0) {
        keys.push("options.supportVariables");
    }
    if agent == "discord" && since(3, 4) {
        keys.push("options.webhookThreadId");
    }
    keys
}

pub fn agent_page(agent: &'static str) -> adw::NavigationPage {
    let name = agents().into_iter().find(|a| a.0 == agent).map(|a| a.1).unwrap_or(agent);
    let slot = util::Slot::new();
    let get = move || async move {
        let data = api::get(&format!("/settings/notifications/{agent}"), &[]).await?;
        Ok((data, api::get("/status", &[]).await.ok().and_then(|s| s.s("version")).unwrap_or_default()))
    };
    util::load(&slot, get, move |(data, version)| {
        let path = format!("/settings/notifications/{agent}");
        let form = Form::new(data);
        let spec = Spec::default()
            .hide(&["types"])
            .labels(&[
                ("enabled", t("Enable agent")), ("embedPoster", t("Embed poster")), ("options", t("Options")), ("jsonPayload", t("JSON payload (base64)")),
                ("authHeader", t("Authorization header")), ("webhookUrl", t("Webhook URL")), ("botAPI", t("Bot token")), ("chatId", t("Chat ID")), ("sendSilently", t("Send silently")),
                ("smtpHost", t("SMTP host")), ("smtpPort", t("SMTP port")), ("authUser", t("SMTP user")), ("authPass", t("SMTP password")), ("emailFrom", t("Sender address")),
                ("senderName", t("Sender name")), ("secure", t("Use SSL")), ("ignoreTls", t("Ignore TLS")), ("requireTls", t("Require TLS")), ("allowSelfSigned", t("Allow self-signed certificates")),
                ("userEmailRequired", t("Require user email")), ("pgpPrivateKey", t("PGP private key")), ("pgpPassword", t("PGP password")), ("accessToken", t("Access token")),
                ("channelTag", t("Channel tag")), ("userToken", t("User key")), ("botUsername", t("Bot username")), ("botAvatarUrl", t("Bot avatar URL")), ("enableMentions", t("Enable mentions")),
                ("messageThreadId", t("Thread ID")), ("supportVariables", t("Support URL variables")), ("priority", t("Priority")), ("sound", t("Sound")), ("url", t("Server URL")),
                ("token", if agent == "ntfy" { t("Access token") } else { t("Application token") }), ("topic", t("Topic")), ("webhookThreadId", t("Thread ID")),
                ("username", t("User")), ("password", t("Password")), ("authMethodUsernamePassword", t("Sign in with username and password")), ("authMethodToken", t("Sign in with an access token")),
                ("webhookRoleId", t("Notification role ID")), ("locale", t("Notification language")), ("useUserLocale", t("Use the recipient's language")), ("usePublicLogo", t("Use the public Seerr logo")),
            ])
            .also(&agent_also(agent, &version))
            .multiline(&["pgpPrivateKey", "jsonPayload"]);
        let col = util::vbox(14);
        col.append(&jsonform::fields(&form, &spec, ""));
        col.append(&util::label(t("Send notifications for"), &["heading", "accent"]));
        let types = util::vbox(0);
        for (bit, l) in notification_types() {
            let cb = gtk::CheckButton::with_label(l);
            util::wrap_check(&cb);
            cb.set_active(form.get("types").as_i64().unwrap_or(0) & bit != 0);
            let f2 = form.clone();
            cb.connect_toggled(move |cb| {
                let cur = f2.get("types").as_i64().unwrap_or(0);
                f2.set("types", json!(if cb.is_active() { cur | bit } else { cur & !bit }));
            });
            types.append(&cb);
        }
        col.append(&types);
        let row = util::hbox(8);
        row.set_halign(gtk::Align::End);
        let test = util::button(t("Send test"), &["pill"]);
        let (f2, p2) = (form.clone(), path.clone());
        test.connect_clicked(move |_| {
            let (body, p) = (f2.value(), p2.clone());
            util::act(Some(t("Test notification sent").into()), async move { api::post(&format!("{p}/test"), body).await }, |_| {});
        });
        jsonform::needs_right(&form, &test);
        row.append(&test);
        let save = jsonform::save_button(&form, t("Save"));
        let f2 = form.clone();
        save.connect_clicked(move |_| {
            let (body, p, f3) = (f2.value(), path.clone(), f2.clone());
            util::act(Some(t("Saved").into()), async move { api::post(&p, body).await }, move |_| f3.saved());
        });
        row.append(&save);
        col.append(&row);
        wrap(&col)
    });
    util::page(name, slot.widget()).0
}

fn slider_names() -> Vec<(i64, &'static str)> {
    vec![
        (1, t("Recently added")), (2, t("Recent requests")), (3, t("Watchlist")), (4, t("Trending")), (5, t("Popular movies")), (6, t("Movie genres")),
        (7, t("Upcoming movies")), (8, t("Studios")), (9, t("Popular series")), (10, t("Series genres")), (11, t("Upcoming series")), (12, t("Networks")),
        (13, t("Movie keywords")), (14, t("Movie genre")), (15, t("Series keywords")), (16, t("Series genre")), (17, t("Search")), (18, t("Studio")),
        (19, t("Network")), (20, t("Movie streaming services")), (21, t("Series streaming services")),
    ]
}

fn slider_name(k: i64) -> Option<&'static str> {
    slider_names().into_iter().find(|x| x.0 == k).map(|x| x.1)
}

fn sliders() -> adw::NavigationPage {
    let slot = util::Slot::new();
    let (p, header) = util::page(t("Discover sliders"), slot.widget());
    let reload: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let rl = reload.clone();
    let r = util::load(&slot, || async { api::get("/settings/discover", &[]).await }, move |v| {
        let mut list: Vec<Value> = js::arr(&v).to_vec();
        list.sort_by_key(|s| s.i("order"));
        let items = Rc::new(RefCell::new(list));
        let dirty = Rc::new(Cell::new(false));
        let col = util::vbox(12);
        let save = util::button(t("Save order"), &["suggested-action", "pill"]);
        save.set_halign(gtk::Align::End);
        save.set_sensitive(false);
        col.append(&save);
        let listbox = gtk::ListBox::new();
        listbox.add_css_class("boxed-list");
        listbox.set_selection_mode(gtk::SelectionMode::None);
        col.append(&listbox);
        // (Not beside the page's title: at large text the title had no room left.)
        let reset = util::button(t("Reset"), &["pill"]);
        reset.set_halign(gtk::Align::End);
        let rl2 = rl.clone();
        reset.connect_clicked(move |_| {
            let rl = rl2.clone();
            util::confirm(t("Reset sliders?"), Some(t("The Discover page goes back to how Seerr set it up at the start, for everyone on this server. Sliders you added are deleted.")), t("Reset"), true, move || {
                let rl = rl.clone();
                util::act(Some(t("Sliders reset").into()), async { api::get("/settings/discover/reset", &[]).await }, move |_| {
                    let r = rl.borrow().clone();
                    if let Some(r) = r {
                        r(true);
                    }
                });
            });
        });
        col.append(&reset);
        let draw: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let d: Rc<dyn Fn()> = {
            let (items, lb, dirty, save, draw2, rl) = (items.clone(), listbox.clone(), dirty.clone(), save.clone(), draw.clone(), rl.clone());
            Rc::new(move || {
                lb.remove_all();
                let n = items.borrow().len();
                let Some(redraw) = draw2.borrow().clone() else { return };
                for (i, s) in items.borrow().iter().enumerate() {
                    let kind = slider_name(s.i("type"));
                    let title = s.s("title").or_else(|| kind.map(str::to_string)).unwrap_or_else(|| t("Slider").into());
                    let k = if s.b("isBuiltIn") { t("Built in").to_string() } else { kind.unwrap_or(t("Custom")).to_string() };
                    let sub = match s.s("data") {
                        Some(d) => f("{a0} · {a1}", &[("a0", &k as &dyn std::fmt::Display), ("a1", &d as &dyn std::fmt::Display)]),
                        None => k,
                    };
                    let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title)).subtitle(glib::markup_escape_text(&sub)).build();
                    let sw = gtk::Switch::builder().active(s.b("enabled")).valign(gtk::Align::Center).build();
                    let (items2, dirty2, save2) = (items.clone(), dirty.clone(), save.clone());
                    sw.connect_active_notify(move |sw| {
                        items2.borrow_mut()[i]["enabled"] = json!(sw.is_active());
                        dirty2.set(true);
                        save2.set_sensitive(true);
                    });
                    row.add_prefix(&sw);
                    for (icon, tip, delta, ok) in [("go-up-symbolic", t("Up"), -1i64, i > 0), ("go-down-symbolic", t("Down"), 1, i + 1 < n)] {
                        let b = util::icon_button(icon, tip);
                        b.set_valign(gtk::Align::Center);
                        b.set_sensitive(ok);
                        let (items2, dirty2, save2, rd) = (items.clone(), dirty.clone(), save.clone(), redraw.clone());
                        b.connect_clicked(move |_| {
                            let j = (i as i64 + delta) as usize;
                            items2.borrow_mut().swap(i, j);
                            dirty2.set(true);
                            save2.set_sensitive(true);
                            let rd = rd.clone();
                            glib::idle_add_local_once(move || rd());
                        });
                        row.add_suffix(&b);
                    }
                    if !s.b("isBuiltIn") {
                        let b = util::icon_button("user-trash-symbolic", t("Delete"));
                        b.set_valign(gtk::Align::Center);
                        let (sid, rl) = (s.i("id"), rl.clone());
                        b.connect_clicked(move |_| {
                            let rl = rl.clone();
                            util::act(Some(t("Slider deleted").into()), async move { api::delete(&format!("/settings/discover/{sid}"), &[]).await }, move |_| {
                                let r = rl.borrow().clone();
                                if let Some(r) = r {
                                    r(true);
                                }
                            });
                        });
                        row.add_suffix(&b);
                    }
                    lb.append(&row);
                }
            })
        };
        draw.replace(Some(d.clone()));
        // The closure holds itself through draw: let go of it when the screen closes (release.rs).
        crate::ui::release::on_close(&listbox, { let c = draw.clone(); move || drop(c.take()) });
        d();
        let (items2, rl2) = (items.clone(), rl.clone());
        save.connect_clicked(move |_| {
            let arr: Vec<Value> = items2.borrow().iter().enumerate().map(|(i, s)| {
                let mut s = s.clone();
                s["order"] = json!(i);
                s
            }).collect();
            let rl = rl2.clone();
            util::act(Some(t("Saved").into()), async move { api::post("/settings/discover", Value::from(arr)).await }, move |_| {
                let r = rl.borrow().clone();
                if let Some(r) = r {
                    r(true);
                }
            });
        });
        wrap(&col)
    });
    reload.replace(Some(r.clone()));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = reload.clone(); move || drop(c.take()) });
    let add = util::icon_button("list-add-symbolic", t("Add slider"));
    add.connect_clicked(move |_| add_slider(r.clone()));
    header.pack_start(&add);
    p
}

fn add_slider(reload: Rc<dyn Fn(bool)>) {
    let hint = |k: &str| -> &'static str {
        match k {
            "13" | "15" => t("Keyword IDs, comma separated"),
            "14" | "16" => t("Genre ID"),
            "17" => t("Search text"),
            "18" => t("Studio ID"),
            "19" => t("Network ID"),
            "20" | "21" => t("Region,provider IDs (e.g. US,8)"),
            _ => t("Value"),
        }
    };
    let col = util::vbox(10);
    util::margins(&col, 6, 16, 16);
    let kind = Rc::new(RefCell::new("13".to_string()));
    let opts: Vec<(String, String)> = (13..=21).map(|i| (i.to_string(), slider_name(i).unwrap_or("").to_string())).collect();
    let data_label = util::label(hint("13"), &["caption-heading", "dim-label"]);
    let (k2, dl) = (kind.clone(), data_label.clone());
    col.append(&util::labelled(t("Type"), &util::dropdown(&opts, "13", move |v| {
        dl.set_text(hint(&v));
        k2.replace(v);
    })));
    let title = gtk::Entry::new();
    col.append(&util::labelled(t("Title"), &title));
    let data = gtk::Entry::new();
    col.append(&data_label);
    col.append(&data);
    col.append(&util::label(t("IDs are TMDB ids; find them in the web UI's slider search or on themoviedb.org."), &["caption"]));
    let go = util::button(t("Add"), &["suggested-action", "pill"]);
    go.set_sensitive(false);
    let chk = {
        let (t1, d1, g) = (title.clone(), data.clone(), go.clone());
        move || g.set_sensitive(!t1.text().trim().is_empty() && !d1.text().trim().is_empty())
    };
    let c = chk.clone();
    title.connect_changed(move |_| c());
    data.connect_changed(move |_| chk());
    col.append(&go);
    let d = adw::Dialog::builder().title(t("Add slider")).content_width(440).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&col));
    d.set_child(Some(&tv));
    let d2 = d.clone();
    go.connect_clicked(move |_| {
        let body = json!({"type": kind.borrow().parse::<i64>().unwrap_or(13), "title": title.text().as_str(), "data": data.text().as_str(), "enabled": true});
        let r = reload.clone();
        util::save_in(&d2, &col, Some(t("Slider added").into()), async move { api::post("/settings/discover/add", body).await }, move |_| r(true));
    });
    if let Some(w) = Window::current() {
        crate::ui::panel::scrolls(&d, w.widget());
    }
    util::present(&d);
}

fn jobs() -> adw::NavigationPage {
    let slot = util::Slot::new();
    let (p, header) = util::page(t("Jobs & cache"), slot.widget());
    let reload: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let rl = reload.clone();
    let r = util::load(&slot, || async { Ok((api::get("/settings/jobs", &[]).await?, api::get("/settings/cache", &[]).await?)) }, move |(jobs, cache)| {
        let again = move |rl: &Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>| {
            if let Some(r) = rl.borrow().clone() {
                r(true);
            }
        };
        let col = util::vbox(18);
        let g = util::group(Some(t("Jobs")));
        let mut running = false;
        for j in js::arr(&jobs) {
            let id = j.s("id").unwrap_or_default();
            let name = j.s("name").unwrap_or_else(|| id.clone());
            let sub = if j.b("running") {
                running = true;
                t("Running…").to_string()
            } else {
                f("Next: {a0} · {a1}", &[("a0", &js::pretty_datetime(j.s("nextExecutionTime").as_deref()).unwrap_or_else(|| "—".into()) as &dyn std::fmt::Display), ("a1", &j.s("cronSchedule").unwrap_or_default() as &dyn std::fmt::Display)])
            };
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(&name)).subtitle(glib::markup_escape_text(&sub)).build();
            let sched = util::icon_button("alarm-symbolic", t("Change schedule"));
            sched.set_valign(gtk::Align::Center);
            let (cron, id2, n2, rl2) = (j.s("cronSchedule").unwrap_or_default(), id.clone(), name.clone(), rl.clone());
            sched.connect_clicked(move |_| {
                let e = gtk::Entry::builder().text(&cron).build();
                let b = util::vbox(8);
                b.append(&util::labelled(t("Cron schedule"), &e));
                b.append(&util::label(t("Six fields: second minute hour day month weekday. Example: 0 */5 * * * * runs every 5 minutes."), &["caption"]));
                let (dlg, save) = util::save_sheet(&n2, &b);
                let (id3, rl3, d2) = (id2.clone(), rl2.clone(), dlg.clone());
                save.connect_clicked(move |_| {
                    let (s, id4, rl4) = (e.text().trim().to_string(), id3.clone(), rl3.clone());
                    util::save_in(&d2, &b, Some(t("Schedule updated").into()), async move { api::post(&format!("/settings/jobs/{id4}/schedule"), json!({"schedule": s})).await }, move |_| again(&rl4));
                });
                util::present(&dlg);
            });
            row.add_suffix(&sched);
            let (icon, tip) = if j.b("running") { ("media-playback-stop-symbolic", t("Cancel")) } else { ("media-playback-start-symbolic", t("Run now")) };
            let b = util::icon_button(icon, tip);
            b.set_valign(gtk::Align::Center);
            let (run, id2, rl2) = (j.b("running"), id.clone(), rl.clone());
            b.connect_clicked(move |_| {
                let (id3, rl3) = (id2.clone(), rl2.clone());
                if run {
                    util::act(Some(t("Cancelled").into()), async move { api::post0(&format!("/settings/jobs/{id3}/cancel")).await }, move |_| again(&rl3));
                } else {
                    util::act(Some(f("Started {a0}", &[("a0", &name as &dyn std::fmt::Display)])), async move { api::post0(&format!("/settings/jobs/{id3}/run")).await }, move |_| again(&rl3));
                }
            });
            row.add_suffix(&b);
            g.add(&row);
        }
        col.append(&g);
        let g = util::group(Some(t("API caches")));
        for c in cache.a("apiCaches") {
            let st = c.o("stats");
            let sub = f("{a0} keys · {a1} hits · {a2} misses · {a3}", &[("a0", &st.i("keys") as &dyn std::fmt::Display), ("a1", &st.i("hits") as &dyn std::fmt::Display), ("a2", &st.i("misses") as &dyn std::fmt::Display), ("a3", &js::human_bytes(st.i("ksize") + st.i("vsize")) as &dyn std::fmt::Display)]);
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(&c.s("name").or_else(|| c.s("id")).unwrap_or_default())).subtitle(sub).build();
            // (An icon, as in the list above: the word was broken over lines beside a long name.)
            let b = util::icon_button("user-trash-symbolic", t("Flush"));
            b.set_valign(gtk::Align::Center);
            let (cid, rl2) = (c.s("id").unwrap_or_default(), rl.clone());
            b.connect_clicked(move |_| {
                let (cid, rl3) = (cid.clone(), rl2.clone());
                util::act(Some(t("Cache flushed").into()), async move { api::post0(&format!("/settings/cache/{cid}/flush")).await }, move |_| again(&rl3));
            });
            row.add_suffix(&b);
            g.add(&row);
        }
        col.append(&g);
        let g = util::group(Some(t("Image cache")));
        for k in ["tmdb", "avatar"] {
            let ic = cache.o("imageCache").o(k);
            if ic.is_object() {
                g.add(&util::info_row(None, if k == "tmdb" { t("TMDB images") } else { t("Avatars") }, Some(&f("{a0} images · {a1}", &[("a0", &ic.i("imageCount") as &dyn std::fmt::Display), ("a1", &js::human_bytes(ic.i("size")) as &dyn std::fmt::Display)]))));
            }
        }
        col.append(&g);
        let dns = cache.o("dnsCache").o("stats");
        if dns.is_object() {
            let g = util::group(Some(t("DNS cache")));
            g.add(&util::info_row(None, &f("{a0} entries", &[("a0", &dns.i("size") as &dyn std::fmt::Display)]), Some(&f("{a0} hits · {a1} misses", &[("a0", &dns.i("hits") as &dyn std::fmt::Display), ("a1", &dns.i("misses") as &dyn std::fmt::Display)]))));
            col.append(&g);
        }
        if running {
            let rl2 = rl.clone();
            glib::timeout_add_seconds_local_once(3, move || again(&rl2));
        }
        wrap(&col)
    });
    reload.replace(Some(r.clone()));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = reload.clone(); move || drop(c.take()) });
    let b = util::icon_button("view-refresh-symbolic", t("Refresh"));
    b.connect_clicked(move |_| r(true));
    header.pack_end(&b);
    p
}

fn logs() -> adw::NavigationPage {
    let col = util::vbox(0);
    let search = gtk::SearchEntry::builder().placeholder_text(t("Search logs")).build();
    crate::ui::hint::fits(&search);
    search.set_search_delay(350);
    util::margins(&search, 6, 16, 6);
    col.append(&util::clamp(&search));
    let level = Rc::new(RefCell::new("info".to_string()));
    let take = Rc::new(Cell::new(100i64));
    let holder = util::vbox(0);
    holder.set_vexpand(true);
    let run: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let r: Rc<dyn Fn()> = {
        let (holder, search, level, take, run2) = (holder.clone(), search.clone(), level.clone(), take.clone(), run.clone());
        Rc::new(move || {
            while let Some(c) = holder.first_child() {
                holder.remove(&c);
                crate::ui::release::removed(&c);
            }
            let slot = util::Slot::new();
            holder.append(slot.widget());
            let q = crate::q!["take" => take.get(), "skip" => 0, "filter" => level.borrow(), "search" => search.text().trim()];
            let (take2, run3) = (take.clone(), run2.clone());
            let n = take.get();
            util::load(&slot, move || {
                let q = q.clone();
                async move { api::get("/settings/logs", &q).await }
            }, move |v| {
                let list = util::vbox(8);
                util::margins(&list, 8, 16, 96);
                // Older servers answer with the list, newer ones with a page of it.
                let logs = if v.is_array() { js::arr(&v) } else { v.a("results") };
                for l in logs {
                    let lv = l.s("level").unwrap_or_else(|| "info".into());
                    let card = util::vbox(4);
                    card.add_css_class("card");
                    card.add_css_class("padded-card");
                    let top = util::hbox(8);
                    if util::large_text() {
                        top.set_orientation(gtk::Orientation::Vertical);
                        top.set_spacing(2);
                    }
                    top.append(&util::pill(&lv, match lv.as_str() { "error" => "st-declined", "warn" => "st-pending", "debug" => "st-muted", _ => "st-processing" }));
                    let lab = util::line(&l.s("label").unwrap_or_default(), &["caption-heading"]);
                    lab.set_hexpand(true);
                    top.append(&lab);
                    top.append(&util::line(&js::pretty_datetime(l.s("timestamp").as_deref()).unwrap_or_default(), &["caption", "dim-label"]));
                    card.append(&top);
                    let m = util::label(&l.s("message").unwrap_or_default(), &["monospace", "caption"]);
                    m.set_selectable(true);
                    card.append(&m);
                    if let Some(d) = l.get("data").filter(|d| d.as_object().map(|o| !o.is_empty()).unwrap_or(false)) {
                        card.append(&util::label(&serde_json::to_string_pretty(d).unwrap_or_default(), &["monospace", "caption", "dim-label"]));
                    }
                    list.append(&card);
                }
                if logs.is_empty() {
                    list.append(&util::empty("text-x-generic-symbolic", t("No log lines")));
                }
                if logs.len() as i64 >= n {
                    let b = util::button(t("Load more"), &["flat"]);
                    let (take3, run4) = (take2.clone(), run3.clone());
                    b.connect_clicked(move |_| {
                        take3.set(take3.get() + 200);
                        if let Some(r) = run4.borrow().clone() {
                            r();
                        }
                    });
                    list.append(&b);
                }
                util::scroll(&util::clamp(&list)).upcast()
            });
        })
    };
    run.replace(Some(r.clone()));
    // The closure holds itself through run: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&holder, { let c = run.clone(); move || drop(c.take()) });
    let (l2, r2) = (level.clone(), r.clone());
    col.append(&util::chip_row(&util::radio_chips(&[("debug", t("Debug")), ("info", t("Info")), ("warn", t("Warnings")), ("error", t("Errors"))], "info", move |k| {
        l2.replace(k);
        r2();
    })));
    col.append(&holder);
    let r3 = r.clone();
    search.connect_search_changed(move |_| r3());
    r();
    let (p, header) = util::page(t("Logs"), &col);
    let b = util::icon_button("view-refresh-symbolic", t("Refresh"));
    b.connect_clicked(move |_| r());
    header.pack_end(&b);
    p
}

fn about() -> adw::NavigationPage {
    let slot = util::Slot::new();
    util::load(&slot, || async { Ok((api::get("/settings/about", &[]).await?, api::get("/status", &[]).await.unwrap_or(Value::Null))) }, |(about, status)| {
        let col = util::vbox(18);
        let g = util::group(Some(t("Server")));
        let fact = |k: &str, v: &str| {
            let r = adw::ActionRow::builder().title(glib::markup_escape_text(k)).subtitle(glib::markup_escape_text(v)).build();
            r.add_css_class("property");
            r.set_subtitle_selectable(true);
            r
        };
        g.add(&fact(t("Version"), &about.s("version").or_else(|| status.s("version")).unwrap_or_else(|| "?".into())));
        if let Some(c) = status.s("commitTag") {
            g.add(&fact(t("Commit"), &c));
        }
        if status.b("updateAvailable") {
            g.add(&fact(t("Update"), &status.io("commitsBehind").map(|n| pf(n, "An update is available ({n} commit behind)", "An update is available ({n} commits behind)", &[("n", &n as &dyn std::fmt::Display)])).unwrap_or_else(|| t("An update is available").into())));
        }
        if status.b("restartRequired") {
            g.add(&fact(t("Restart"), t("A restart is required to apply settings")));
        }
        g.add(&fact(t("Media items"), &about.i("totalMediaItems").to_string()));
        g.add(&fact(t("Requests"), &about.i("totalRequests").to_string()));
        if let Some(tz) = about.s("tz") {
            g.add(&fact(t("Time zone"), &tz));
        }
        if let Some(p) = about.s("appDataPath") {
            g.add(&fact(t("Data folder"), &p));
        }
        col.append(&g);
        let g = util::group(Some(t("Links")));
        g.add(&util::nav_row(Some("help-about-symbolic"), t("Documentation"), Some("docs.seerr.dev"), || util::open_url("https://docs.seerr.dev")));
        g.add(&util::nav_row(Some("help-about-symbolic"), t("GitHub"), Some("seerr-team/seerr"), || util::open_url("https://github.com/seerr-team/seerr")));
        col.append(&g);
        wrap(&col)
    });
    util::page(t("About"), slot.widget()).0
}

fn overrides() -> adw::NavigationPage {
    let slot = util::Slot::new();
    let reload: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let rl = reload.clone();
    let r = util::load(&slot, || async { api::get("/overrideRule", &[]).await }, move |v| {
        let col = util::vbox(12);
        col.append(&util::label(t("Rules send matching requests to a specific server, profile, folder or tags. Create new rules in the web UI; you can edit and delete them here."), &["caption", "dim-label"]));
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        let rules = js::arr(&v);
        for r in rules {
            let id = r.i("id");
            let mut conds = vec![];
            if let Some(x) = r.s("users") {
                conds.push(f("users {a0}", &[("a0", &x as &dyn std::fmt::Display)]));
            }
            if let Some(x) = r.s("genre") {
                conds.push(f("genres {a0}", &[("a0", &x as &dyn std::fmt::Display)]));
            }
            if let Some(x) = r.s("language") {
                conds.push(f("language {a0}", &[("a0", &x as &dyn std::fmt::Display)]));
            }
            if let Some(x) = r.s("keywords") {
                conds.push(f("keywords {a0}", &[("a0", &x as &dyn std::fmt::Display)]));
            }
            let target = r.io("radarrServiceId").map(|n| f("Radarr #{a0}", &[("a0", &n as &dyn std::fmt::Display)])).or_else(|| r.io("sonarrServiceId").map(|n| f("Sonarr #{a0}", &[("a0", &n as &dyn std::fmt::Display)]))).unwrap_or_else(|| t("Rule").into());
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&f("{a0} · rule {a1}", &[("a0", &target as &dyn std::fmt::Display), ("a1", &id as &dyn std::fmt::Display)])))
                .subtitle(glib::markup_escape_text(&if conds.is_empty() { t("No conditions").to_string() } else { conds.join(" · ") }))
                .build();
            let e = util::icon_button("document-edit-symbolic", t("Edit"));
            e.set_valign(gtk::Align::Center);
            let (r2, rl2) = (r.clone(), rl.clone());
            e.connect_clicked(move |_| {
                let form = Form::new(r2.clone());
                let spec = Spec::default().hide(&["id", "createdAt", "updatedAt"]).types(&[("radarrServiceId", "int"), ("sonarrServiceId", "int"), ("profileId", "int"), ("users", "string"), ("genre", "string"), ("language", "string"), ("keywords", "string"), ("rootFolder", "string"), ("tags", "string")]);
                let c = util::vbox(10);
                util::margins(&c, 6, 16, 16);
                c.append(&jsonform::fields(&form, &spec, ""));
                let save = util::button(t("Save"), &["suggested-action", "pill"]);
                jsonform::needs_right(&form, &save);
                c.append(&save);
                let d = adw::Dialog::builder().title(f("Edit rule {a0}", &[("a0", &id as &dyn std::fmt::Display)])).content_width(480).content_height(600).build();
                let tv = adw::ToolbarView::new();
                tv.add_top_bar(&adw::HeaderBar::new());
                tv.set_content(Some(&util::scroll(&c)));
                d.set_child(Some(&tv));
                let (d2, rl3) = (d.clone(), rl2.clone());
                save.connect_clicked(move |_| {
                    let (body, rl4) = (form.value(), rl3.clone());
                    util::save_in(&d2, &c, Some(t("Rule saved").into()), async move { api::put(&format!("/overrideRule/{id}"), body).await }, move |_| {
                        if let Some(r) = rl4.borrow().clone() {
                            r(true);
                        }
                    });
                });
                util::present(&d);
            });
            row.add_suffix(&e);
            let del = util::icon_button("user-trash-symbolic", t("Delete"));
            del.set_valign(gtk::Align::Center);
            let rl2 = rl.clone();
            del.connect_clicked(move |_| {
                let rl3 = rl2.clone();
                util::act(Some(t("Rule deleted").into()), async move { api::delete(&format!("/overrideRule/{id}"), &[]).await }, move |_| {
                    if let Some(r) = rl3.borrow().clone() {
                        r(true);
                    }
                });
            });
            row.add_suffix(&del);
            list.append(&row);
        }
        if rules.is_empty() {
            col.append(&util::empty("view-list-symbolic", t("No override rules")));
        } else {
            col.append(&list);
        }
        wrap(&col)
    });
    reload.replace(Some(r));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = reload.clone(); move || drop(c.take()) });
    util::page(t("Override rules"), slot.widget()).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_offers_what_its_server_knows() {
        for (version, thread, variables) in [("2.7.3", false, false), ("3.0.1", false, true), ("3.3.0", false, true), ("3.4.0", true, true), ("v3.5.0", true, true), ("develop-0a1b2c", true, true), ("", false, false)] {
            assert_eq!(agent_also("discord", version).contains(&"options.webhookThreadId"), thread, "{version}");
            assert_eq!(agent_also("webhook", version).contains(&"options.supportVariables"), variables, "{version}");
        }
        assert!(agent_also("email", "").contains(&"options.authUser"));
        assert!(agent_also("slack", "3.5.0").is_empty());
    }

    #[test]
    fn a_new_sonarr_without_a_language_profile_can_be_saved() {
        let form = Form::new(new_service("sonarr"));
        let body = service_body(&form);
        assert!(body.get("activeLanguageProfileId").is_none() && body.get("activeAnimeProfileId") == Some(&Value::Null));
        form.set("activeLanguageProfileId", json!(1));
        assert_eq!(service_body(&form)["activeLanguageProfileId"], json!(1));
    }
}
