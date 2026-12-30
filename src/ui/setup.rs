// SPDX-License-Identifier: GPL-3.0-only
//! First start and signing in again (SetupScreen.kt, ServerTrust.kt): the server address, then
//! whichever sign-in methods the server has on: Plex, Jellyfin/Emby (with Quick Connect) and
//! Seerr's own accounts. Certificates and plain http are confirmed before anything is sent.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::models::MediaServer;
use crate::api::{self, J};
use crate::data::session;
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::util;
use crate::ui::window::Window;

/// "Trust this certificate?" with its fingerprint. `then(true)` when trusted.
pub fn cert_dialog(host: &str, fp: &str, changed: bool, cancel: &str, then: impl Fn(bool) + 'static) {
    let body = if changed {
        f("{a0} now shows a different certificate than the one you trusted. If you didn't renew it yourself, someone may be intercepting the connection. Only trust it if the fingerprint matches your server's.", &[("a0", &host as &dyn std::fmt::Display)])
    } else {
        f("{a0} uses a certificate your phone doesn't recognise. Check that this SHA-256 fingerprint matches your server's certificate. SeerrCtrl will only accept this exact certificate from now on.", &[("a0", &host as &dyn std::fmt::Display)])
    };
    let d = adw::AlertDialog::new(Some(if changed { t("Certificate changed") } else { t("Trust this certificate?") }), Some(&body));
    let fpl = gtk::Label::new(Some(&api::tls::pretty(fp)));
    fpl.set_wrap(true);
    fpl.set_wrap_mode(gtk::pango::WrapMode::Char);
    fpl.set_selectable(true);
    fpl.add_css_class("monospace");
    fpl.add_css_class("caption");
    d.set_extra_child(Some(&fpl));
    d.add_responses(&[("cancel", cancel), ("ok", t("Trust"))]);
    d.set_close_response("cancel");
    d.connect_response(None, move |_, r| then(r == "ok"));
    util::present(&d);
}

/// "Not encrypted": plain http sends the password and session unencrypted.
pub fn http_warning(host: &str, fallback: bool, cancel: &str, then: impl Fn(bool) + 'static) {
    let body = if fallback {
        f("{a0} didn't answer over https. Over plain http, your password and session are sent unencrypted, so anyone on the same network can read them. Only continue on a network you trust, or put Seerr behind https.", &[("a0", &host as &dyn std::fmt::Display)])
    } else {
        t("Over plain http, your password and session are sent unencrypted, so anyone on the same network can read them. Only continue on a network you trust, or put Seerr behind https.").to_string()
    };
    let d = adw::AlertDialog::new(Some(t("Not encrypted (HTTP)")), Some(&body));
    d.add_responses(&[("cancel", cancel), ("ok", if fallback { t("Use http") } else { t("Continue") })]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
    d.set_close_response("cancel");
    d.connect_response(None, move |_, r| then(r == "ok"));
    util::present(&d);
}

fn host_of(base: &str) -> String {
    base.split_once("://").map(|x| x.1).unwrap_or(base).split('/').next().unwrap_or("").to_string()
}

struct Setup {
    win: Window,
    stack: gtk::Stack,
    url: gtk::Entry,
    insecure: gtk::CheckButton,
    error: gtk::Label,
    go: gtk::Button,
    busy: Cell<bool>,
    sign_in_box: gtk::Box,
    /// A running Quick Connect or Plex wait, stopped when leaving.
    job: RefCell<Option<glib::JoinHandle<()>>>,
}

/// The keyring doesn't answer: never the sign-in page, as nobody is signed out.
pub fn waiting() -> adw::NavigationPage {
    let p = adw::StatusPage::builder().icon_name("system-lock-screen-symbolic").title(t("Your sign-in can't be read now")).description(t("This phone's keyring isn't answering, and it keeps your sign-in. You're not signed out: SeerrCtrl goes on by itself when the keyring answers.")).vexpand(true).build();
    let b = gtk::Button::builder().label(t("Try again")).halign(gtk::Align::Center).css_classes(["pill", "suggested-action"]).build();
    b.connect_clicked(|_| session::try_now());
    p.set_child(Some(&b));
    let (page, h) = util::page("SeerrCtrl", &p);
    h.set_show_title(false);
    page
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
    // Server address
    let col = util::vbox(14);
    util::margins(&col, 24, 24, 24);
    let name = gtk::Label::new(Some("SeerrCtrl"));
    name.add_css_class("setup-title");
    col.append(&name);
    let tag = gtk::Label::new(Some(t("Request movies and series from your own Seerr server")));
    tag.set_wrap(true);
    tag.set_justify(gtk::Justification::Center);
    tag.add_css_class("dim-label");
    col.append(&tag);
    let url = gtk::Entry::builder().placeholder_text("https://requests.example.com").input_purpose(gtk::InputPurpose::Url).primary_icon_name("network-server-symbolic").text(session::server().base_url).build();
    crate::ui::hint::fits(&url);
    col.append(&util::labelled(t("Server address"), &url));
    let insecure = gtk::CheckButton::with_label(t("Allow self-signed certificate (you'll confirm its fingerprint)"));
    insecure.set_active(session::server().allow_insecure);
    if let Some(l) = insecure.last_child().and_downcast::<gtk::Label>() {
        l.set_wrap(true);
    }
    col.append(&insecure);
    let error = util::label("", &["error"]);
    error.set_visible(false);
    col.append(&error);
    let go = util::button(t("Continue"), &["suggested-action", "pill"]);
    col.append(&go);
    let works = gtk::Label::new(Some(t("Works with Seerr, Jellyseerr and Overseerr.")));
    works.add_css_class("dim-label");
    works.add_css_class("caption");
    works.set_wrap(true);
    col.append(&works);
    stack.add_named(&util::scroll(&util::clamp(&col)), Some("server"));
    let sign_in_box = util::vbox(12);
    util::margins(&sign_in_box, 24, 20, 24);
    stack.add_named(&util::scroll(&util::clamp(&sign_in_box)), Some("signin"));
    let s = Rc::new(Setup { win: win.clone(), stack: stack.clone(), url: url.clone(), insecure, error, go: go.clone(), busy: Cell::new(false), sign_in_box, job: RefCell::new(None) });
    let s2 = s.clone();
    go.connect_clicked(move |_| connect(&s2));
    let s2 = s.clone();
    url.connect_activate(move |_| connect(&s2));
    let s2 = s.clone();
    url.connect_changed(move |_| s2.error.set_visible(false));
    if session::damaged() {
        say(&s, Some(t("This sign-in can't be read any more. Sign in again.")));
    }
    let (p, header) = util::page("SeerrCtrl", &stack);
    header.set_show_title(false);
    let back = util::square("go-previous-symbolic", t("Back"));
    back.set_valign(gtk::Align::Center);
    back.set_visible(false);
    header.hb.pack_start(&back);
    let s2 = s.clone();
    back.connect_clicked(move |b| {
        stop_job(&s2);
        s2.stack.set_visible_child_name("server");
        b.set_visible(false);
    });
    let b2 = back.clone();
    stack.connect_visible_child_name_notify(move |st| b2.set_visible(st.visible_child_name().as_deref() == Some("signin")));
    let s2 = s.clone();
    p.connect_hidden(move |_| stop_job(&s2));
    let u = url.clone();
    p.connect_shown(move |_| {
        u.grab_focus();
    });
    p
}

fn stop_job(s: &Setup) {
    if let Some(j) = s.job.borrow_mut().take() {
        j.abort();
    }
}

fn say(s: &Setup, msg: Option<&str>) {
    s.error.set_text(msg.unwrap_or(""));
    s.error.set_visible(msg.is_some());
}

fn busy(s: &Setup, on: bool) {
    s.busy.set(on);
    s.go.set_sensitive(!on);
    if on {
        s.go.set_child(Some(&adw::Spinner::new()));
    } else {
        s.go.set_label(t("Continue"));
    }
}

/// Talks to `base` with the given trust settings. Ok(None) when the server answered as Seerr.
async fn probe(base: String, pin: String, allow_http: bool) -> Result<Option<Value>, anyhow::Error> {
    api::api().use_candidate(&base, &pin, allow_http);
    match api::get("/settings/public", &[]).await {
        // It answers, but not with what Seerr says: [check_public] tells.
        Err(e) if e.downcast_ref::<api::ApiError>().is_some_and(|a| (200..300).contains(&a.code)) => Ok(Some(Value::Null)),
        r => r.map(Some),
    }
}

fn check_public(s: &Rc<Setup>, pubv: Value) {
    if pubv.get("applicationTitle").is_none() && pubv.get("initialized").is_none() {
        say(s, Some(t("That doesn't look like a Seerr, Jellyseerr or Overseerr server")));
    } else if !pubv.bo("initialized", true) {
        say(s, Some(t("This server hasn't been set up yet. Finish Seerr's setup in a browser first.")));
    } else {
        show_sign_in(s, pubv);
    }
}

fn connect_with(s: &Rc<Setup>, base: String, pin: String, allow_http: bool) {
    busy(s, true);
    say(s, None);
    let s = s.clone();
    rt::spawn_local(async move {
        let r = rt::run(probe(base, pin, allow_http)).await;
        busy(&s, false);
        match r {
            Ok(Some(p)) => check_public(&s, p),
            Ok(None) => {}
            Err(e) => say(&s, Some(&f("Couldn't reach the server: {a0}", &[("a0", &util::err_text(&e) as &dyn std::fmt::Display)]))),
        }
    });
}

fn connect(s: &Rc<Setup>) {
    if s.busy.get() {
        return;
    }
    let typed = s.url.text().to_string();
    let explicit = api::has_scheme(&typed);
    let base = api::normalize(&typed);
    if base.is_empty() {
        say(s, Some(t("Enter your Seerr address")));
        return;
    }
    s.url.set_text(&base);
    if base.starts_with("http://") {
        // A new server over plain HTTP only on your own network or VPN (the saved one stays).
        if crate::nethost::public_plain_http(&base) && base != session::server().base_url.trim_end_matches('/') {
            say(s, Some(t(crate::nethost::REFUSED)));
            return;
        }
        // http:// typed by hand: still say what that means before anything is sent.
        let s2 = s.clone();
        let b = base.clone();
        http_warning(&host_of(&base), false, t("Cancel"), move |ok| {
            if ok {
                connect_with(&s2, b.clone(), String::new(), true);
            }
        });
        return;
    }
    // Keep the certificate already trusted for this exact server (signing in again).
    let saved = session::server();
    let saved_pin = if base == saved.base_url.trim_end_matches('/') { saved.pinned_cert } else { String::new() };
    busy(s, true);
    say(s, None);
    let s = s.clone();
    let insecure = s.insecure.is_active();
    rt::spawn_local(async move {
        let b = base.clone();
        let r = rt::run(probe(b, saved_pin, false)).await;
        match r {
            Ok(Some(p)) => {
                busy(&s, false);
                check_public(&s, p);
            }
            Ok(None) => busy(&s, false),
            Err(e) if api::is_cert_error(&e) && insecure => {
                let b = base.clone();
                let fp = rt::run(async move { api::tls::fetch_fingerprint(&b).await }).await;
                busy(&s, false);
                match fp {
                    Ok(fp) => {
                        let (s2, b2, fp2) = (s.clone(), base.clone(), fp.clone());
                        cert_dialog(&host_of(&base), &fp, false, t("Cancel"), move |ok| {
                            if ok {
                                connect_with(&s2, b2.clone(), fp2.clone(), false);
                            } else {
                                say(&s2, Some(t("Certificate not trusted")));
                            }
                        });
                    }
                    Err(x) => say(&s, Some(&f("Couldn't read the server's certificate: {a0}", &[("a0", &util::err_text(&x) as &dyn std::fmt::Display)]))),
                }
            }
            Err(e) if api::is_cert_error(&e) => {
                busy(&s, false);
                say(&s, Some(&f("Secure connection failed ({a0}). If the server uses a self-signed certificate, turn on the option below.", &[("a0", &util::err_text(&e) as &dyn std::fmt::Display)])));
            }
            Err(e) if !explicit && api::is_no_https(&e) && !crate::nethost::public_plain_http(&api::to_http(&base)) => {
                busy(&s, false);
                let http = api::to_http(&base);
                let (s2, h2) = (s.clone(), http.clone());
                http_warning(&host_of(&base), true, t("Cancel"), move |ok| {
                    if ok {
                        s2.url.set_text(&h2);
                        connect_with(&s2, h2.clone(), String::new(), true);
                    }
                });
            }
            Err(e) => {
                busy(&s, false);
                say(&s, Some(&f("Couldn't reach the server: {a0}", &[("a0", &util::err_text(&e) as &dyn std::fmt::Display)])));
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Method_ {
    MediaServer,
    Plex,
    Local,
}

fn show_sign_in(s: &Rc<Setup>, pubv: Value) {
    let b = &s.sign_in_box;
    while let Some(c) = b.first_child() {
        b.remove(&c);
        crate::ui::release::removed(&c);
    }
    let kind = MediaServer::of(pubv.io("mediaServerType"));
    let ms_login = pubv.bo("mediaServerLogin", true);
    let mut methods = vec![];
    if ms_login && kind == MediaServer::Plex {
        methods.push(Method_::Plex);
    }
    if ms_login && (kind == MediaServer::Jellyfin || kind == MediaServer::Emby) {
        methods.push(Method_::MediaServer);
    }
    if pubv.bo("localLogin", true) || methods.is_empty() {
        methods.push(Method_::Local);
    }
    let card = util::vbox(12);
    card.add_css_class("card");
    card.add_css_class("padded-card");
    let title = util::label(&f("Sign in to {a0}", &[("a0", &pubv.s("applicationTitle").unwrap_or_else(|| "Seerr".into()) as &dyn std::fmt::Display)]), &["title-2"]);
    card.append(&title);
    card.append(&util::label(&api::api().base(), &["caption", "dim-label"]));
    let inner = gtk::Stack::new();
    inner.set_vhomogeneous(false);
    for m in &methods {
        let (name, w) = match m {
            Method_::Plex => ("plex", plex(s)),
            Method_::MediaServer => ("ms", jellyfin(s, kind, &pubv)),
            Method_::Local => ("local", local(s, &pubv)),
        };
        let label = match m {
            Method_::Plex => t("Plex"),
            Method_::MediaServer => kind.label(),
            Method_::Local => t("Seerr account"),
        };
        inner.add_titled(&w, Some(name), label);
    }
    if methods.len() > 1 {
        let sw = gtk::StackSwitcher::new();
        sw.set_stack(Some(&inner));
        sw.set_halign(gtk::Align::Fill);
        card.append(&sw);
    }
    card.append(&inner);
    b.append(&card);
    s.stack.set_visible_child_name("signin");
}

/// Sign-in worked: save the server and session, load who we are, show the app.
fn signed_in(s: &Rc<Setup>, user: Value) {
    stop_job(s);
    let w = s.win.clone();
    rt::spawn_local(async move {
        let saved = rt::run(async move {
            if !session::commit_candidate().await {
                return false;
            }
            if user.is_object() {
                session::set_me(Some(user));
            }
            let _ = session::refresh().await;
            true
        })
        .await;
        if saved {
            w.signed_in();
        } else {
            w.toast(t("This couldn't be saved. Is this phone's storage full?"));
        }
    });
}

fn err_label() -> gtk::Label {
    let l = util::label("", &["error"]);
    l.set_visible(false);
    l
}

fn show_err(l: &gtk::Label, e: Option<String>) {
    l.set_visible(e.is_some());
    l.set_text(&e.unwrap_or_default());
}

fn password_entry() -> gtk::PasswordEntry {
    gtk::PasswordEntry::builder().show_peek_icon(true).build()
}

fn local(s: &Rc<Setup>, pubv: &Value) -> gtk::Widget {
    let b = util::vbox(10);
    let email = gtk::Entry::builder().input_purpose(gtk::InputPurpose::Email).build();
    b.append(&util::labelled(t("Email"), &email));
    let e2 = email.clone();
    glib::idle_add_local_once(move || {
        e2.grab_focus();
    });
    let pass = password_entry();
    b.append(&util::labelled(t("Password"), &pass));
    let err = err_label();
    b.append(&err);
    let info = util::label("", &["accent"]);
    info.set_visible(false);
    b.append(&info);
    let go = util::icon_text_button("system-users-symbolic", t("Sign in"), &["suggested-action", "pill"]);
    b.append(&go);
    let run: Rc<dyn Fn()> = {
        let (s, email, pass, err, go) = (s.clone(), email.clone(), pass.clone(), err.clone(), go.clone());
        Rc::new(move || {
            let (e, p) = (email.text().trim().to_string(), pass.text().to_string());
            if e.is_empty() || p.is_empty() {
                return;
            }
            go.set_sensitive(false);
            show_err(&err, None);
            let (s, err, go) = (s.clone(), err.clone(), go.clone());
            rt::spawn_local(async move {
                let r = rt::run(async move { api::post("/auth/local", json!({"email": e, "password": p})).await }).await;
                go.set_sensitive(true);
                match r {
                    Ok(u) => signed_in(&s, u),
                    Err(e) => show_err(&err, Some(util::err_text(&e))),
                }
            });
        })
    };
    let r = run.clone();
    go.connect_clicked(move |_| r());
    let r = run.clone();
    pass.connect_activate(move |_| r());
    if pubv.b("emailEnabled") {
        let forgot = util::button(t("Forgot password?"), &["flat"]);
        let (email, err, info) = (email.clone(), err.clone(), info.clone());
        forgot.connect_clicked(move |_| {
            let e = email.text().trim().to_string();
            if e.is_empty() {
                show_err(&err, Some(t("Enter your email first").into()));
                return;
            }
            let (err, info) = (err.clone(), info.clone());
            rt::spawn_local(async move {
                match rt::run(async move { api::post("/auth/reset-password", json!({"email": e})).await }).await {
                    Ok(_) => {
                        info.set_text(t("If that account exists, a reset link is on its way by email."));
                        info.set_visible(true);
                    }
                    Err(e) => show_err(&err, Some(util::err_text(&e))),
                }
            });
        });
        b.append(&forgot);
    }
    b.upcast()
}

fn jellyfin(s: &Rc<Setup>, kind: MediaServer, pubv: &Value) -> gtk::Widget {
    let outer = gtk::Stack::new();
    outer.set_vhomogeneous(false);
    let b = util::vbox(10);
    let user = gtk::Entry::new();
    b.append(&util::labelled(&f("{a0} username", &[("a0", &kind.label() as &dyn std::fmt::Display)]), &user));
    let pass = password_entry();
    b.append(&util::labelled(t("Password"), &pass));
    let err = err_label();
    b.append(&err);
    let go = util::icon_text_button("system-users-symbolic", &f("Sign in with {a0}", &[("a0", &kind.label() as &dyn std::fmt::Display)]), &["suggested-action", "pill"]);
    b.append(&go);
    let run: Rc<dyn Fn()> = {
        let (s, user, pass, err, go) = (s.clone(), user.clone(), pass.clone(), err.clone(), go.clone());
        Rc::new(move || {
            let (u, p) = (user.text().trim().to_string(), pass.text().to_string());
            if u.is_empty() {
                return;
            }
            go.set_sensitive(false);
            show_err(&err, None);
            let (s, err, go) = (s.clone(), err.clone(), go.clone());
            rt::spawn_local(async move {
                let r = rt::run(async move { api::post("/auth/jellyfin", json!({"username": u, "password": p, "email": u})).await }).await;
                go.set_sensitive(true);
                match r {
                    Ok(u) => signed_in(&s, u),
                    Err(e) => show_err(&err, Some(util::err_text(&e))),
                }
            });
        })
    };
    let r = run.clone();
    go.connect_clicked(move |_| r());
    let r = run.clone();
    pass.connect_activate(move |_| r());
    // Quick Connect: a code to enter in Jellyfin on a signed-in device.
    let qc = util::vbox(10);
    qc.append(&util::label(t("Quick Connect"), &["heading"]));
    qc.append(&util::label(t("In Jellyfin on a signed-in device, open your profile → Quick Connect and enter this code:"), &[]));
    let code = gtk::Label::new(None);
    code.add_css_class("quick-code");
    qc.append(&code);
    let wait = util::hbox(10);
    wait.append(&adw::Spinner::new());
    wait.append(&gtk::Label::new(Some(t("Waiting for approval…"))));
    qc.append(&wait);
    let qerr = err_label();
    qc.append(&qerr);
    let qcancel = util::button(t("Cancel"), &["pill"]);
    qc.append(&qcancel);
    outer.add_named(&b, Some("form"));
    outer.add_named(&qc, Some("qc"));
    {
        let (s2, o) = (s.clone(), outer.clone());
        qcancel.connect_clicked(move |_| {
            stop_job(&s2);
            o.set_visible_child_name("form");
        });
    }
    if kind == MediaServer::Jellyfin {
        let qbtn = util::button(t("Use Quick Connect"), &["pill"]);
        b.append(&qbtn);
        let (s2, o, code, err, qerr) = (s.clone(), outer.clone(), code.clone(), err.clone(), qerr.clone());
        qbtn.connect_clicked(move |_| {
            stop_job(&s2);
            show_err(&qerr, None);
            let (s3, o, code, err) = (s2.clone(), o.clone(), code.clone(), err.clone());
            let h = glib::MainContext::default().spawn_local(async move {
                let init = rt::run(async { api::post0("/auth/jellyfin/quickconnect/initiate").await }).await;
                let (Some(secret), Some(c)) = (init.as_ref().ok().and_then(|v| v.s("secret")), init.as_ref().ok().and_then(|v| v.s("code"))) else {
                    show_err(&err, Some(init.err().map(|e| util::err_text(&e)).unwrap_or_else(|| t("No code").into())));
                    return;
                };
                code.set_text(&c);
                o.set_visible_child_name("qc");
                let deadline = glib::monotonic_time() + 5 * 60 * 1_000_000;
                while glib::monotonic_time() < deadline {
                    glib::timeout_future_seconds(2).await;
                    let sec = secret.clone();
                    let chk = rt::run(async move { api::get("/auth/jellyfin/quickconnect/check", &crate::q!["secret" => sec]).await }).await;
                    match chk {
                        Ok(v) if v.b("authenticated") => {
                            let sec = secret.clone();
                            match rt::run(async move { api::post("/auth/jellyfin/quickconnect/authenticate", json!({"secret": sec})).await }).await {
                                Ok(u) => signed_in(&s3, u),
                                Err(e) => {
                                    o.set_visible_child_name("form");
                                    show_err(&err, Some(util::err_text(&e)));
                                }
                            }
                            return;
                        }
                        Ok(_) => {}
                        Err(e) => {
                            o.set_visible_child_name("form");
                            show_err(&err, Some(util::err_text(&e)));
                            return;
                        }
                    }
                }
                o.set_visible_child_name("form");
                show_err(&err, Some(t("The Quick Connect code expired. Try again.").into()));
            });
            s2.job.replace(Some(h));
        });
    }
    if let Some(link) = pubv.s("jellyfinForgotPasswordUrl") {
        let fb = util::button(t("Forgot password?"), &["flat"]);
        fb.connect_clicked(move |_| util::open_url(&link));
        b.append(&fb);
    }
    outer.upcast()
}

fn plex(s: &Rc<Setup>) -> gtk::Widget {
    let b = util::vbox(10);
    b.append(&util::label(t("You'll sign in on plex.tv in a browser tab, then come back here."), &["dim-label"]));
    let err = err_label();
    b.append(&err);
    let go = util::button(t("Sign in with Plex"), &["suggested-action", "pill"]);
    b.append(&go);
    let cancel = util::button(t("Cancel"), &["pill"]);
    cancel.set_visible(false);
    b.append(&cancel);
    {
        let (s2, go, cancel2) = (s.clone(), go.clone(), cancel.clone());
        cancel.connect_clicked(move |_| {
            stop_job(&s2);
            go.set_sensitive(true);
            go.set_label(t("Sign in with Plex"));
            cancel2.set_visible(false);
        });
    }
    let s2 = s.clone();
    go.connect_clicked(move |go| {
        stop_job(&s2);
        go.set_sensitive(false);
        go.set_label(t("Waiting for Plex…"));
        cancel.set_visible(true);
        show_err(&err, None);
        let client_id = session::plex_client_id();
        let device = std::fs::read_to_string("/proc/device-tree/model").map(|m| m.trim_end_matches('\0').trim().to_string()).unwrap_or_else(|_| "Linux phone".into());
        let headers: Vec<(&'static str, String)> = vec![
            ("X-Plex-Product", "SeerrCtrl".into()),
            ("X-Plex-Version", "1.0".into()),
            ("X-Plex-Client-Identifier", client_id.clone()),
            ("X-Plex-Platform", "Linux".into()),
            ("X-Plex-Device", device.clone()),
            ("X-Plex-Device-Name", format!("SeerrCtrl ({device})")),
        ];
        let (s3, go, cancel, err) = (s2.clone(), go.clone(), cancel.clone(), err.clone());
        let h = glib::MainContext::default().spawn_local(async move {
            let fail = |m: String| {
                go.set_sensitive(true);
                go.set_label(t("Sign in with Plex"));
                cancel.set_visible(false);
                show_err(&err, Some(m));
            };
            let hd = headers.clone();
            let pin = match rt::run(async move { api::external(Method::POST, "https://plex.tv/api/v2/pins?strong=true", &hd).await }).await {
                Ok(p) => p,
                Err(e) => return fail(util::err_text(&e)),
            };
            let Some(id) = pin.io("id").filter(|i| *i > 0) else { return fail(t("Plex didn't return a sign-in code").into()) };
            let Some(code) = pin.s("code").filter(|c| c.chars().all(|x| x.is_ascii_alphanumeric())) else { return fail(t("Plex didn't return a code").into()) };
            let enc = |x: &str| url::form_urlencoded::byte_serialize(x.as_bytes()).collect::<String>();
            util::open_url(&format!("https://app.plex.tv/auth/#!?clientID={}&code={}&context%5Bdevice%5D%5Bproduct%5D=SeerrCtrl&context%5Bdevice%5D%5Bplatform%5D=Linux", enc(&client_id), enc(&code)));
            let deadline = glib::monotonic_time() + 10 * 60 * 1_000_000;
            while glib::monotonic_time() < deadline {
                glib::timeout_future(std::time::Duration::from_millis(1500)).await;
                let hd = headers.clone();
                let p = rt::run(async move { api::external(Method::GET, &format!("https://plex.tv/api/v2/pins/{id}"), &hd).await }).await;
                match p {
                    Ok(p) => {
                        if let Some(token) = p.s("authToken") {
                            match rt::run(async move { api::post("/auth/plex", json!({"authToken": token})).await }).await {
                                Ok(u) => signed_in(&s3, u),
                                Err(e) => fail(util::err_text(&e)),
                            }
                            return;
                        }
                    }
                    Err(e) => return fail(util::err_text(&e)),
                }
            }
            fail(t("Plex sign-in timed out. Try again.").into());
        });
        s2.job.replace(Some(h));
    });
    b.upcast()
}
