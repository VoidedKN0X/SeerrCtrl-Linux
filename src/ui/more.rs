// SPDX-License-Identifier: GPL-3.0-only
//! More (MainScreen.kt MoreTab): your watchlist and the upcoming calendar, and with the right
//! permissions users, the blocklist and the server's settings.

use adw::prelude::*;

use crate::api::models::perm;
use crate::data::session;
use crate::i18n::t;
use crate::ui::window::Window;
use crate::ui::{admin, calendar, users, util};

pub fn view(win: &Window) -> gtk::Widget {
    let col = util::vbox(18);
    util::margins(&col, 12, 16, 104);
    let g = util::group(None);
    let w = win.clone();
    g.add(&util::nav_row(Some("user-bookmarks-symbolic"), t("Watchlist"), None, move || w.push(&users::watchlist(&w, session::user_id()))));
    let w = win.clone();
    g.add(&util::nav_row(Some("x-office-calendar-symbolic"), t("Upcoming"), Some(t("Release dates and new episodes for your requests")), move || w.push(&calendar::page(&w))));
    col.append(&g);
    if session::can_any(&[perm::MANAGE_USERS, perm::MANAGE_SETTINGS, perm::MANAGE_BLOCKLIST, perm::VIEW_BLOCKLIST]) {
        let g = util::group(Some(t("Manage")));
        if session::can(&[perm::MANAGE_USERS]) {
            let w = win.clone();
            g.add(&util::nav_row(Some("system-users-symbolic"), t("Users"), Some(t("Accounts, permissions and quotas")), move || w.push(&users::users_page(&w))));
        }
        if session::can_any(&[perm::MANAGE_BLOCKLIST, perm::VIEW_BLOCKLIST]) {
            let w = win.clone();
            g.add(&util::nav_row(Some("action-unavailable-symbolic"), t("Blocklist"), Some(t("Titles hidden from discovery")), move || w.push(&users::blocklist(&w))));
        }
        if session::can(&[perm::MANAGE_SETTINGS]) {
            let w = win.clone();
            g.add(&util::nav_row(Some("emblem-system-symbolic"), t("Server settings"), Some(t("Media server, services, notifications, jobs, logs")), move || w.push(&admin::page(&w))));
        }
        col.append(&g);
    }
    util::scroll(&util::clamp(&col)).upcast()
}
