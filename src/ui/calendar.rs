// SPDX-License-Identifier: GPL-3.0-only
//! Upcoming (Calendar.kt): release dates and new episodes for what you (or everyone) requested,
//! or your watchlist, on a month grid. "Add to calendar" hands an event to the phone's calendar app.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use serde_json::Value;

use crate::api::models::{MediaStatus, perm};
use crate::api::{self, J};
use crate::data::{cache, session};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::window::Window;
use crate::ui::{img, util};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cinema,
    Digital,
    Physical,
    Release,
    Episode,
    Premiere,
}

#[derive(Clone)]
struct Event {
    /// (year, month, day)
    date: (i32, i32, i32),
    kind_media: String,
    tmdb: i64,
    title: String,
    poster: Option<String>,
    label: String,
    kind: Kind,
}

fn day(raw: Option<String>) -> Option<(i32, i32, i32)> {
    let d = crate::api::json::parse_day(raw.as_deref())?;
    Some((d.year(), d.month(), d.day_of_month()))
}

fn events_for(kind: &str, d: &Value, region: &str) -> Vec<Event> {
    let id = d.i("id");
    let Some(title) = d.s("title").or_else(|| d.s("name")) else { return vec![] };
    let poster = d.s("posterPath");
    let mut out: Vec<Event> = vec![];
    let ev = |date, label: String, k| Event { date, kind_media: kind.to_string(), tmdb: id, title: title.clone(), poster: poster.clone(), label, kind: k };
    if kind == "tv" {
        if let Some(e) = d.get("nextEpisodeToAir").filter(|e| e.is_object()) {
            if let Some(dt) = day(e.s("airDate")) {
                let a = [("a0", &e.i("seasonNumber") as &dyn std::fmt::Display), ("a1", &e.i("episodeNumber") as &dyn std::fmt::Display)];
                let label = match e.s("name") {
                    Some(n) => f("S{a0}E{a1} · {a2}", &[a[0], a[1], ("a2", &n as &dyn std::fmt::Display)]),
                    None => f("S{a0}E{a1}", &a),
                };
                out.push(ev(dt, label, Kind::Episode));
            }
        }
        for s in d.a("seasons").iter().filter(|s| s.i("seasonNumber") > 0) {
            if let Some(dt) = day(s.s("airDate")) {
                if !out.iter().any(|e| e.date == dt) {
                    let name = s.s("name").unwrap_or_else(|| f("Season {a0}", &[("a0", &s.i("seasonNumber") as &dyn std::fmt::Display)]));
                    out.push(ev(dt, f("{a0} premiere", &[("a0", &name as &dyn std::fmt::Display)]), Kind::Premiere));
                }
            }
        }
    } else {
        let rel = d.o("releases").a("results");
        let local = rel.iter().find(|r| r.s("iso_3166_1").as_deref() == Some(region)).or_else(|| rel.iter().find(|r| r.s("iso_3166_1").as_deref() == Some("US")));
        let mut dates: Vec<Value> = local.map(|l| l.a("release_dates").to_vec()).unwrap_or_default();
        dates.sort_by_key(|r| r.s("release_date").unwrap_or_default());
        let mut seen = vec![];
        for r in dates {
            let Some(dt) = day(r.s("release_date")) else { continue };
            let k = match r.i("type") {
                1..=3 => Kind::Cinema,
                4 => Kind::Digital,
                5 => Kind::Physical,
                _ => continue,
            };
            if seen.contains(&k) {
                continue;
            }
            seen.push(k);
            let base = match k {
                Kind::Cinema => t("In cinemas"),
                Kind::Digital => t("Digital release"),
                _ => t("Disc release"),
            };
            let label = match r.s("note").filter(|n| !n.trim().is_empty()) {
                Some(n) => f("{a0} · {a1}", &[("a0", &base as &dyn std::fmt::Display), ("a1", &n as &dyn std::fmt::Display)]),
                None => base.to_string(),
            };
            out.push(ev(dt, label, k));
        }
        if out.is_empty() {
            if let Some(dt) = day(d.s("releaseDate")) {
                out.push(ev(dt, t("Release").into(), Kind::Release));
            }
        }
    }
    out
}

async fn load(source: String, region: String, me: i64) -> anyhow::Result<Vec<Event>> {
    let mut pairs: Vec<(String, i64)> = if source == "watchlist" {
        let mut v = vec![];
        for p in 1..=3 {
            if let Ok(j) = api::get("/discover/watchlist", &crate::q!["page" => p]).await {
                v.extend(j.a("results").iter().map(|r| (r.s("mediaType").unwrap_or_else(|| "movie".into()), r.i("tmdbId"))));
            }
        }
        v
    } else {
        let by = if source == "mine" { me.to_string() } else { String::new() };
        let j = api::get("/request", &crate::q!["take" => 100, "sort" => "modified", "filter" => "all", "requestedBy" => by]).await?;
        // Leave out titles fully on the server already, unless a series might get new episodes.
        j.a("results")
            .iter()
            .filter(|r| r.o("media").s("mediaType").as_deref() == Some("tv") || MediaStatus::of(r.o("media").io("status")) != MediaStatus::Available)
            .map(|r| (r.o("media").s("mediaType").unwrap_or_else(|| "movie".into()), r.o("media").i("tmdbId")))
            .collect()
    };
    let mut seen = std::collections::HashSet::new();
    pairs.retain(|p| seen.insert(p.clone()));
    let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(6));
    let futs = pairs.into_iter().map(|(k, id)| {
        let (gate, region) = (gate.clone(), region.clone());
        async move {
            let _p = gate.acquire().await;
            cache::media(&k, id).await.map(|d| events_for(&k, &d, &region)).unwrap_or_default()
        }
    });
    let mut all: Vec<Event> = futures_util::future::join_all(futs).await.into_iter().flatten().collect();
    all.sort_by_key(|e| e.date);
    Ok(all)
}

/// Writes an all-day event and opens it with the phone's calendar app.
fn add_to_calendar(e: &Event) {
    let (y, m, d) = e.date;
    let next = glib::DateTime::from_local(y, m, d, 0, 0, 0.0).ok().and_then(|x| x.add_days(1).ok()).map(|x| (x.year(), x.month(), x.day_of_month())).unwrap_or((y, m, d));
    let esc = |s: &str| s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n");
    let uid = format!("seerrctrl-{}-{}-{y}{m:02}{d:02}", e.kind_media, e.tmdb);
    let ics = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//VKNXWorks//SeerrCtrl//EN\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:{y}{m:02}{d:02}T000000Z\r\nDTSTART;VALUE=DATE:{y}{m:02}{d:02}\r\nDTEND;VALUE=DATE:{}{:02}{:02}\r\nSUMMARY:{}\r\nDESCRIPTION:{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        next.0, next.1, next.2, esc(&format!("{}: {}", e.title, e.label)), esc(t("From SeerrCtrl"))
    );
    let dir = crate::data::prefs::cache_dir().join("calendar");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{uid}.ics"));
    if std::fs::write(&path, ics).is_err() {
        return;
    }
    crate::ui::lock::expect_return();
    let parent = Window::current().map(|w| w.widget().clone().upcast::<gtk::Window>());
    gtk::FileLauncher::new(Some(&gtk::gio::File::for_path(&path))).launch(parent.as_ref(), gtk::gio::Cancellable::NONE, |r| {
        if let Err(e) = r {
            util::toast(&e.to_string());
        }
    });
}

fn month_name(y: i32, m: i32) -> String {
    glib::DateTime::from_local(y, m, 1, 0, 0, 0.0).map(|d| crate::i18n::format_date(&d, "%B %Y")).unwrap_or_default()
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let can_all = session::can_any(&[perm::MANAGE_REQUESTS, perm::REQUEST_VIEW]);
    let col = util::vbox(0);
    let source = Rc::new(RefCell::new("mine".to_string()));
    let now = glib::DateTime::now_local().unwrap();
    let today = (now.year(), now.month(), now.day_of_month());
    let month = Rc::new(Cell::new((today.0, today.1)));
    let selected: Rc<Cell<Option<(i32, i32, i32)>>> = Rc::new(Cell::new(None));
    let events: Rc<RefCell<Vec<Event>>> = Rc::new(RefCell::new(vec![]));
    let slot = util::Slot::new();
    let body = util::vbox(0);
    body.set_margin_bottom(120);
    let draw: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let d: Rc<dyn Fn()> = {
        let (w, body, month, selected, events, draw2) = (win.clone(), body.clone(), month.clone(), selected.clone(), events.clone(), draw.clone());
        Rc::new(move || {
            while let Some(c) = body.first_child() {
                body.remove(&c);
                crate::ui::release::removed(&c);
            }
            // (None: the screen was closed, and this is a late answer.)
            let Some(redraw) = draw2.borrow().clone() else { return };
            let (y, m) = month.get();
            let all = events.borrow().clone();
            let mut by_day: BTreeMap<(i32, i32, i32), Vec<Event>> = BTreeMap::new();
            for e in &all {
                by_day.entry(e.date).or_default().push(e.clone());
            }
            // Month header
            let head = util::hbox(4);
            util::margins(&head, 4, 12, 4);
            let prev = util::icon_button("go-previous-symbolic", t("Previous month"));
            let next = util::icon_button("go-next-symbolic", t("Next month"));
            let title = util::label(&month_name(y, m), &["title-3"]);
            title.set_hexpand(true);
            title.set_xalign(0.5);
            head.append(&prev);
            head.append(&title);
            head.append(&next);
            for (b, delta) in [(prev, -1), (next, 1)] {
                let (month, selected, r) = (month.clone(), selected.clone(), redraw.clone());
                b.connect_clicked(move |_| {
                    let (y, m) = month.get();
                    let total = y * 12 + (m - 1) + delta;
                    month.set((total / 12, total % 12 + 1));
                    selected.set(None);
                    r();
                });
            }
            body.append(&head);
            let grid = gtk::Grid::new();
            grid.set_column_homogeneous(true);
            grid.set_row_spacing(2);
            grid.set_column_spacing(2);
            util::margins(&grid, 0, 12, 0);
            // Weeks start on Monday in nl/fr/de, Sunday in English.
            let monday_first = crate::i18n::lang() != "en";
            let first = glib::DateTime::from_local(y, m, 1, 0, 0, 0.0).unwrap();
            for i in 0..7 {
                let wd = if monday_first { i + 1 } else { if i == 0 { 7 } else { i } };
                // 2024-01-01 was a Monday.
                let name = glib::DateTime::from_local(2024, 1, wd, 0, 0, 0.0).map(|d| crate::i18n::format_date(&d, "%a")).map(|s| s.chars().take(1).collect::<String>().to_uppercase()).unwrap_or_default();
                let l = gtk::Label::new(Some(&name));
                l.add_css_class("caption");
                l.add_css_class("dim-label");
                grid.attach(&l, i, 0, 1, 1);
            }
            let dow = first.day_of_week(); // 1 = Monday
            let lead = if monday_first { dow - 1 } else { dow % 7 };
            let days_in = glib::DateTime::from_local(y, m, 1, 0, 0, 0.0).and_then(|d| d.add_months(1)).and_then(|d| d.add_days(-1)).map(|d| d.day_of_month()).unwrap_or(30);
            for dnum in 1..=days_in {
                let cell = lead + dnum - 1;
                let date = (y, m, dnum);
                let has = by_day.get(&date).cloned().unwrap_or_default();
                let b = gtk::Button::new();
                b.add_css_class("cal-day");
                let c = util::vbox(1);
                let l = gtk::Label::new(Some(&dnum.to_string()));
                if !has.is_empty() {
                    l.add_css_class("heading");
                }
                c.append(&l);
                let dots = util::hbox(2);
                dots.set_halign(gtk::Align::Center);
                for e in has.iter().take(3) {
                    let dt = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                    dt.add_css_class("cal-dot");
                    dt.add_css_class(if matches!(e.kind, Kind::Episode | Kind::Premiere) { "st-processing" } else { "st-available" });
                    dots.append(&dt);
                }
                c.append(&dots);
                b.set_child(Some(&c));
                if selected.get() == Some(date) {
                    b.add_css_class("selected");
                } else if date == today {
                    b.add_css_class("today");
                }
                b.set_sensitive(!has.is_empty());
                let (selected, r) = (selected.clone(), redraw.clone());
                b.connect_clicked(move |_| {
                    selected.set(if selected.get() == Some(date) { None } else { Some(date) });
                    r();
                });
                grid.attach(&b, cell % 7, 1 + cell / 7, 1, 1);
            }
            body.append(&grid);
            // The list under it.
            let shown: Vec<Event> = match selected.get() {
                Some(s) => by_day.get(&s).cloned().unwrap_or_default(),
                None => all.iter().filter(|e| e.date.0 == y && e.date.1 == m && ((y, m) != (today.0, today.1) || e.date >= today)).cloned().collect(),
            };
            let lh = util::hbox(6);
            util::margins(&lh, 8, 16, 8);
            let ltitle = match selected.get() {
                Some((sy, sm, sd)) => glib::DateTime::from_local(sy, sm, sd, 0, 0, 0.0).map(|d| crate::i18n::format_date(&d, "%A %e %B %Y")).unwrap_or_default(),
                None if (y, m) == (today.0, today.1) => t("Coming up this month").into(),
                None => month_name(y, m),
            };
            let tl = util::label(&ltitle, &["heading"]);
            tl.set_hexpand(true);
            lh.append(&tl);
            if selected.get().is_some() {
                let b = util::button(t("Whole month"), &["flat"]);
                let (selected, r) = (selected.clone(), redraw.clone());
                b.connect_clicked(move |_| {
                    selected.set(None);
                    r();
                });
                lh.append(&b);
            }
            body.append(&lh);
            let mut last: Option<(i32, i32, i32)> = None;
            for e in &shown {
                if selected.get().is_none() && last != Some(e.date) {
                    let dt = glib::DateTime::from_local(e.date.0, e.date.1, e.date.2, 0, 0, 0.0).map(|d| crate::i18n::format_date(&d, "%a %e %b")).unwrap_or_default();
                    let h = util::label(&dt, &["caption-heading", "accent"]);
                    util::margins(&h, 10, 16, 4);
                    body.append(&h);
                }
                last = Some(e.date);
                let row = util::hbox(12);
                util::margins(&row, 6, 16, 6);
                row.append(&img::framed(session::tmdb(e.poster.as_deref(), "w92"), 44, 66, "video-x-generic-symbolic", "poster-small"));
                let c = util::vbox(2);
                c.set_hexpand(true);
                c.append(&util::line(&e.title, &["heading"]));
                let l = util::label(&e.label, &["caption", "dim-label"]);
                l.set_lines(2);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                c.append(&l);
                row.append(&c);
                let add = util::icon_button("x-office-calendar-symbolic", t("Add to calendar"));
                add.set_valign(gtk::Align::Center);
                let e2 = e.clone();
                add.connect_clicked(move |_| add_to_calendar(&e2));
                row.append(&add);
                let (w, k, id) = (w.clone(), e.kind_media.clone(), e.tmdb);
                util::clickable(&c, move || w.open_media(&k, id));
                body.append(&row);
            }
            if shown.is_empty() {
                body.append(&util::empty("x-office-calendar-symbolic", if all.is_empty() { t("Nothing dated is coming up for these titles") } else { t("Nothing on these dates") }));
            }
        })
    };
    draw.replace(Some(d.clone()));
    // The closure holds itself through draw: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&body, { let c = draw.clone(); move || drop(c.take()) });
    let content = util::scroll(&util::clamp(&body));
    let reload: Rc<dyn Fn()> = {
        let (slot, source, events, d, content, selected) = (slot.clone(), source.clone(), events.clone(), d.clone(), content.clone(), selected.clone());
        // Only the answer to the last tap counts, whichever comes last.
        let last = Rc::new(Cell::new(0u64));
        Rc::new(move || {
            let n = last.get() + 1;
            last.set(n);
            slot.loading();
            selected.set(None);
            let (src, region, me) = (source.borrow().clone(), session::streaming_region(), session::user_id());
            let (slot, events, d, content, last) = (slot.clone(), events.clone(), d.clone(), content.clone(), last.clone());
            rt::spawn_local(async move {
                let answer = rt::run(load(src, region, me)).await;
                if last.get() != n {
                    return;
                }
                match answer {
                    Ok(e) => {
                        events.replace(e);
                        d();
                        slot.set(&content);
                    }
                    Err(e) => slot.error(&util::err_text(&e), None),
                }
            });
        })
    };
    let mut opts = vec![("mine", t("My requests"))];
    if can_all {
        opts.push(("all", t("All requests")));
    }
    opts.push(("watchlist", t("Watchlist")));
    let (s2, r) = (source.clone(), reload.clone());
    col.append(&util::chip_row(&util::radio_chips(&opts, "mine", move |k| {
        s2.replace(k);
        r();
    })));
    col.append(slot.widget());
    reload();
    util::page(t("Upcoming"), &col).0
}
