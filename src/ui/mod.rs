// SPDX-License-Identifier: GPL-3.0-only
pub mod admin;
pub mod browse;
pub mod calendar;
pub mod calm;
pub mod inview;
pub mod room;
pub mod slider;
pub mod discover;
mod fit;
pub mod hint;
pub mod fold;
pub mod home;
pub mod img;
pub mod issues;
pub mod jsonform;
pub mod cover;
pub mod unreadable;
pub mod lock;
pub mod panel;
pub mod media;
pub mod more;
pub mod people;
pub mod pull;
pub mod requests;
pub mod search;
pub mod says;
pub mod settings;
pub mod setup;
pub mod users;
pub mod util;
pub mod title_slot;
pub mod touchtext;
pub mod stays;
pub mod window;
pub mod you;

/// For checking screens on a device: SEERRCTRL_PAGE=you|settings|admin|calendar|users|pushsetup|movie/603…
pub fn debug_page(w: &window::Window, p: &str) {
    match p {
        "you" => w.push(&you::page(w)),
        #[cfg(feature = "testhooks")]
        "app-lock" => lock::request(w, lock::PinRequest::Enable, |_| {}),
        #[cfg(feature = "testhooks")]
        "toast" => w.toast("A message that is long enough to wrap over two lines"),
        "settings" => w.push(&settings::page(w)),
        "admin" => w.push(&admin::page(w)),
        "users" => w.push(&users::users_page(w)),
        "blocklist" => w.push(&users::blocklist(w)),
        "pushsetup" => w.push(&settings::push_setup(w)),
        "pin:enable" => lock::request(w, lock::PinRequest::Enable, |_| {}),
        "pin:disable" => lock::request(w, lock::PinRequest::Disable, |_| {}),
        "usersettings" => w.push(&users::user_settings(w, 1)),
        // The easter egg's bubble, to check how it looks.
        "egg" => w.egg_note(crate::i18n::t("Patience, young padawan ⏳")),
        other if other.starts_with("admin:") => w.push(&admin::section_page(w, &other[6..])),
        other if other.starts_with("req:") || other.starts_with("manage:") || other.starts_with("report:") => {
            let (what, rest) = other.split_once(':').unwrap();
            let (kind, id) = rest.split_once('/').unwrap_or(("movie", "0"));
            let (w, kind, id, what) = (w.clone(), kind.to_string(), id.parse::<i64>().unwrap_or(0), what.to_string());
            crate::rt::spawn_local(async move {
                let k = kind.clone();
                if let Ok(d) = crate::rt::run(async move { crate::data::cache::media(&k, id).await }).await {
                    match what.as_str() {
                        "req" => media::request_dialog(&w, &kind, &d, false, None, std::rc::Rc::new(|| {})),
                        "manage" => media::manage_sheet(&w, &d, &kind, std::rc::Rc::new(|_| {})),
                        _ => media::report_issue(&w, &d, kind == "tv"),
                    }
                }
            });
        }
        other if other.starts_with("filters:") => browse::filter_sheet(other.ends_with("tv"), vec![], |_| {}),
        other => w.open_route(other),
    }
}
pub mod release;
#[cfg(feature = "testhooks")]
pub mod frametest;
pub mod blurbar;
#[cfg(feature = "testhooks")]
pub mod soak;
