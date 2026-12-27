// SPDX-License-Identifier: GPL-3.0-only
//! You (You.kt), opened from your picture: your account and server, Settings, log out and About,
//! in the same order as the other Ctrl apps.

use adw::prelude::*;

use crate::api::models::user_type_name;
use crate::api::{self, J};
use crate::data::session;
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::window::Window;
use crate::ui::{img, settings, setup, users, util};

const SPONSOR_URL: &str = "https://github.com/sponsors/VoidedKN0X";
const REPO_URL: &str = "https://github.com/VoidedKN0X/SeerrCtrl-Linux";
const ISSUES_URL: &str = "https://github.com/VoidedKN0X/SeerrCtrl-Linux/issues";
const LICENCE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

pub fn page(win: &Window) -> adw::NavigationPage {
    let me = session::me();
    let col = util::vbox(18);
    util::margins(&col, 8, 16, 32);
    let head = util::hbox(16);
    let name = session::display_name();
    let av = img::avatar(session::avatar(me.s("avatar").as_deref()), &name, 68);
    av.add_css_class("you-avatar");
    head.append(&av);
    let c = util::vbox(4);
    c.set_valign(gtk::Align::Center);
    c.append(&util::line(&name, &["title-2"]));
    let base = api::api().base();
    c.append(&util::line(base.split_once("://").map(|x| x.1).unwrap_or(&base).trim_end_matches('/'), &["caption", "dim-label", "mono"]));
    let mut parts = vec![user_type_name(me.i("userType")).to_string()];
    if let Some(e) = me.s("email").filter(|e| *e != name) {
        parts.push(e);
    }
    c.append(&util::label(&parts.join("  ·  "), &["caption", "dim-label"]));
    head.append(&c);
    col.append(&head);
    let g = util::group(None);
    let (w, uid) = (win.clone(), session::user_id());
    g.add(&util::nav_row(Some("avatar-default-symbolic"), t("Profile"), Some(t("Your requests, quota and stats")), move || w.open_route(&format!("user/{uid}"))));
    let w = win.clone();
    g.add(&util::nav_row(Some("system-users-symbolic"), t("Account settings"), Some(t("Name, region, notifications and password on your Seerr server")), move || w.push(&users::user_settings(&w, uid))));
    col.append(&g);
    let g = util::group(Some(t("Server")));
    let server_row = util::info_row(Some("network-server-symbolic"), &session::app_title(), Some(&base));
    g.add(&server_row);
    {
        let (r, base) = (server_row.clone(), base.clone());
        rt::spawn_local(async move {
            if let Ok(s) = rt::run(async { api::get("/status", &[]).await }).await {
                if let Some(v) = s.s("version") {
                    let mut line = f("{a0} · v{a1}", &[("a0", &base as &dyn std::fmt::Display), ("a1", &v as &dyn std::fmt::Display)]);
                    if api::api().is_http() {
                        line = format!("{line}\n{}", t("Not encrypted (HTTP)"));
                    }
                    r.set_subtitle(&gtk::glib::markup_escape_text(&line));
                }
            }
        });
    }
    if api::api().is_http() {
        server_row.set_subtitle(&gtk::glib::markup_escape_text(&format!("{base}\n{}", t("Not encrypted (HTTP)"))));
    }
    let pinned = api::api().pinned();
    if !pinned.is_empty() || (session::server().allow_insecure && !api::api().is_http()) {
        let sub = if pinned.is_empty() { t("None yet. Tap to check and trust the server's certificate").to_string() } else { f("SHA-256 {a0}…  Tap to check the server again", &[("a0", &api::tls::pretty(&pinned).chars().take(23).collect::<String>() as &dyn std::fmt::Display)]) };
        let row = util::nav_row(Some("channel-secure-symbolic"), t("Trusted certificate"), Some(&sub), move || {
            let pinned = api::api().pinned();
            let b = api::api().base();
            rt::spawn_local(async move {
                let b2 = b.clone();
                match rt::run(async move { api::tls::fetch_fingerprint(&b2).await }).await {
                    Ok(fp) => {
                        let same = pinned.is_empty() || fp.eq_ignore_ascii_case(&pinned);
                        let host = b.split_once("://").map(|x| x.1).unwrap_or(&b).split('/').next().unwrap_or("").to_string();
                        let fp2 = fp.clone();
                        setup::cert_dialog(&host, &fp, !same, t("Cancel"), move |ok| {
                            if ok {
                                session::pin_saved_server(&fp2);
                            }
                        });
                    }
                    Err(e) => {
                        let d = adw::AlertDialog::new(Some(t("Couldn't check the certificate")), Some(&util::err_text(&e)));
                        d.add_response("ok", t("OK"));
                        util::present(&d);
                    }
                }
            });
        });
        g.add(&row);
    }
    col.append(&g);
    let g = util::group(None);
    let w = win.clone();
    g.add(&util::nav_row(Some("preferences-system-symbolic"), t("Settings"), Some(t("Appearance, notifications, privacy and security, browsing")), move || w.push(&settings::page(&w))));
    let out = adw::ActionRow::builder().title(t("Log out")).activatable(true).build();
    out.add_prefix(&util::row_tile("system-log-out-symbolic"));
    out.add_css_class("error");
    let w = win.clone();
    out.connect_activated(move |_| {
        let w = w.clone();
        util::confirm(t("Log out?"), Some(t("You'll be signed out of this server on this phone.")), t("Log out"), true, move || w.log_out());
    });
    g.add(&out);
    col.append(&g);
    let g = util::group(Some(t("About")));
    g.add(&util::nav_row(Some("dialog-warning-symbolic"), t("Report a bug"), Some(t("Found a problem or have an idea? Open an issue on GitHub")), || util::open_url(ISSUES_URL)));
    g.add(&util::nav_row(Some("seerr-code-symbolic"), t("Source code"), Some("github.com/VoidedKN0X/SeerrCtrl-Linux"), || util::open_url(REPO_URL)));
    g.add(&util::nav_row(Some("seerr-licence-symbolic"), t("Licence"), Some(t("GNU General Public License v3.0")), || util::open_url(LICENCE_URL)));
    col.append(&g);
    let sponsor = util::icon_text_button("seerr-heart-symbolic", t("Support SeerrCtrl"), &["suggested-action", "pill", "big-button"]);
    sponsor.connect_clicked(|_| util::open_url(SPONSOR_URL));
    col.append(&sponsor);
    let foot = gtk::Label::builder().label(format!("SeerrCtrl {} · VKNXWorks", env!("CARGO_PKG_VERSION"))).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).build();
    foot.add_css_class("caption");
    foot.add_css_class("dim-label");
    foot.add_css_class("mono");
    col.append(&foot);
    let brand = gtk::Label::builder().label(t("TELEMETRY-FREE · LINUX · ARM64")).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).build();
    brand.add_css_class("ctrl-label");
    col.append(&brand);
    util::page(t("You"), &util::scroll(&util::clamp(&col))).0
}
