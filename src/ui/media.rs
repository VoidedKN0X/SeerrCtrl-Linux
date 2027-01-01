// SPDX-License-Identifier: GPL-3.0-only
//! A movie or series page with everything the web page offers (MediaScreen.kt), the request
//! dialog (RequestDialog.kt), reporting an issue and the admin tools (Manage.kt).

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::api::models::{MediaStatus, RequestStatus, Tile, issue_type_name, issue_types, perm};
use crate::api::{self, J, json as js};
use crate::data::{cache, session};
use crate::i18n::{f, pf, t};
use crate::rt;
use crate::ui::browse::{self, Spec};
use crate::ui::window::Window;
use crate::ui::{img, requests, util};

const ANIME_KEYWORD: i64 = 210024;

struct Loaded {
    d: Value,
    ratings: Option<Value>,
    recommended: Vec<Tile>,
    similar: Vec<Tile>,
}

pub fn page(win: &Window, kind: &str, id: i64) -> adw::NavigationPage {
    let kind = if kind == "tv" { "tv" } else { "movie" }.to_string();
    let slot = util::Slot::new();
    let (p, _header) = util::page(t("Loading…"), slot.widget());
    let reload: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let (w, k, rl, pg) = (win.clone(), kind.clone(), reload.clone(), p.clone());
    let r = util::load(
        &slot,
        {
            let kind = kind.clone();
            move || {
                let kind = kind.clone();
                async move {
                    let base = format!("/{kind}/{id}");
                    let tv = kind == "tv";
                    let (p1, p2, p3) = (if tv { format!("{base}/ratings") } else { format!("{base}/ratingscombined") }, format!("{base}/recommendations"), format!("{base}/similar"));
                    let (ratings, rec, sim) = futures_util::join!(api::get(&p1, &[]), api::get(&p2, &[]), api::get(&p3, &[]));
                    cache::invalidate(&kind, id);
                    let d = cache::media(&kind, id).await?;
                    let tiles = |v: anyhow::Result<Value>| v.map(|v| v.a("results").iter().filter_map(Tile::from).collect()).unwrap_or_default();
                    Ok(Loaded { d, ratings: ratings.ok(), recommended: tiles(rec), similar: tiles(sim) })
                }
            }
        },
        move |l| {
            pg.set_title(&l.d.s("title").or_else(|| l.d.s("name")).unwrap_or_default());
            let reload = rl.borrow().clone().unwrap_or_else(|| Rc::new(|_| {}));
            render(&w, &k, id, l, reload)
        },
    );
    reload.replace(Some(r));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = reload.clone(); move || drop(c.take()) });
    p
}

fn render(win: &Window, kind: &str, id: i64, l: Loaded, reload: Rc<dyn Fn(bool)>) -> gtk::Widget {
    let d = l.d.clone();
    let tv = kind == "tv";
    let info = d.o("mediaInfo").clone();
    let title = d.s("title").or_else(|| d.s("name")).unwrap_or_default();
    let status = MediaStatus::of(info.io("status"));
    let status4k = MediaStatus::of(info.io("status4k"));
    let col = util::vbox(0);
    col.set_margin_bottom(120);
    // Backdrop with the poster and the facts over it.
    let top = gtk::Overlay::new();
    let back = img::fill(session::tmdb(d.s("backdropPath").as_deref(), "w1280"), 300);
    back.set_valign(gtk::Align::Start);
    back.add_css_class("backdrop");
    top.set_child(Some(&back));
    let fade = gtk::Box::new(gtk::Orientation::Vertical, 0);
    fade.add_css_class("backdrop-fade");
    top.add_overlay(&fade);
    let head = util::hbox(14);
    head.set_margin_start(20);
    head.set_margin_end(20);
    head.set_margin_top(150);
    head.set_valign(gtk::Align::End);
    head.append(&img::framed(session::tmdb(d.s("posterPath").as_deref(), "w342"), 110, 165, "video-x-generic-symbolic", "poster"));
    let hcol = util::vbox(6);
    hcol.set_valign(gtk::Align::End);
    hcol.set_hexpand(true);
    let pills = util::hbox(10);
    if let Some(p) = util::media_pill(status, false) {
        pills.append(&p);
    }
    if (session::movie4k() && !tv) || (session::series4k() && tv) {
        if let Some(p) = util::media_pill(status4k, true) {
            pills.append(&p);
        }
    }
    hcol.append(&pills);
    hcol.append(&util::heading(&title, "title-1"));
    let mut facts = vec![];
    if let Some(y) = js::year(d.s("releaseDate").or_else(|| d.s("firstAirDate")).as_deref()) {
        facts.push(y);
    }
    if tv {
        let n = d.i("numberOfSeasons");
        if n > 0 {
            facts.push(pf(n, "{n} season", "{n} seasons", &[("n", &n as &dyn std::fmt::Display)]));
        }
    } else if let Some(r) = js::runtime(d.i("runtime")) {
        facts.push(r);
    }
    let genres: Vec<String> = d.a("genres").iter().take(3).filter_map(|g| g.s("name")).collect();
    if !genres.is_empty() {
        facts.push(genres.join(", "));
    }
    hcol.append(&util::label(&facts.join(" · "), &["caption", "dim-label", "mono"]));
    head.append(&hcol);
    head.add_css_class("on-backdrop");
    top.add_overlay(&head);
    top.set_measure_overlay(&head, true);
    col.append(&top);
    col.append(&action_row(win, kind, id, &d, status, status4k, reload.clone()));
    if let Some(tag) = d.s("tagline") {
        let l = util::label(&tag, &["heading", "accent"]);
        util::margins(&l, 4, 20, 4);
        col.append(&l);
    }
    let ov = util::label(&d.s("overview").unwrap_or_else(|| t("No overview available.").into()), &["body", "dim-label"]);
    util::margins(&ov, 6, 20, 6);
    ov.set_selectable(true);
    col.append(&ov);
    // Downloads
    let downloads: Vec<Value> = info.a("downloadStatus").iter().chain(info.a("downloadStatus4k").iter()).cloned().collect();
    if !downloads.is_empty() {
        col.append(&util::section_header(t("Downloading"), None));
        for dl in &downloads {
            col.append(&download_row(dl));
        }
    }
    // Requests on this title
    let me = session::user_id();
    let can_all = session::can_any(&[perm::MANAGE_REQUESTS, perm::REQUEST_VIEW]);
    let visible: Vec<Value> = info.a("requests").iter().filter(|r| can_all || r.o("requestedBy").i("id") == me).cloned().collect();
    if !visible.is_empty() {
        col.append(&util::section_header(t("Requests"), None));
        let b = util::vbox(8);
        util::margins(&b, 0, 16, 0);
        for r in &visible {
            let rl = reload.clone();
            b.append(&requests::inline(win, r, &d, kind, Rc::new(move || rl(true))));
        }
        col.append(&b);
    }
    col.append(&ratings_row(&d, l.ratings.as_ref()));
    if let Some(fw) = facts_card(&d, tv) {
        col.append(&fw);
    }
    // Where to watch
    let region = session::streaming_region();
    if let Some(p) = d.a("watchProviders").iter().find(|p| p.s("iso_3166_1").as_deref() == Some(region.as_str())) {
        let streams = p.a("flatrate");
        if !streams.is_empty() {
            col.append(&util::section_header(&f("Streaming in {a0}", &[("a0", &region as &dyn std::fmt::Display)]), None));
            let link = p.s("link");
            let items: Vec<gtk::Widget> = streams
                .iter()
                .map(|s| {
                    let w = img::framed(session::tmdb(s.s("logoPath").as_deref(), "w92"), 48, 48, "video-x-generic-symbolic", "provider-logo");
                    w.set_tooltip_text(s.s("name").as_deref());
                    if let Some(l) = link.clone() {
                        util::clickable(&w, move || util::open_url(&l));
                    }
                    w
                })
                .collect();
            col.append(&util::hrow(&items, 10));
        }
    }
    // Seasons
    if tv {
        let seasons: Vec<Value> = d.a("seasons").iter().filter(|s| session::special_episodes() || s.i("seasonNumber") > 0).cloned().collect();
        if !seasons.is_empty() {
            col.append(&util::section_header(t("Seasons"), None));
            let list = gtk::ListBox::new();
            list.add_css_class("boxed-list");
            list.set_selection_mode(gtk::SelectionMode::None);
            util::margins(&list, 0, 16, 0);
            for s in &seasons {
                let n = s.i("seasonNumber");
                let sinfo = info.a("seasons").iter().find(|x| x.i("seasonNumber") == n).cloned().unwrap_or(Value::Null);
                list.append(&season_row(id, s, &sinfo));
            }
            col.append(&list);
        }
    }
    // Collection
    if let Some(c) = d.get("collection").filter(|c| c.is_object()) {
        col.append(&util::section_header(t("Part of a collection"), None));
        let ov = gtk::Overlay::new();
        ov.add_css_class("collection-card");
        ov.set_overflow(gtk::Overflow::Hidden);
        util::margins(&ov, 0, 20, 0);
        ov.set_child(Some(&img::fill(session::tmdb(c.s("backdropPath").as_deref(), "w780"), 110)));
        let shade = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shade.add_css_class("genre-shade");
        ov.add_overlay(&shade);
        let cb = util::vbox(2);
        cb.set_valign(gtk::Align::Center);
        cb.set_margin_start(20);
        cb.append(&util::label(&c.s("name").unwrap_or_else(|| t("Collection").into()), &["title-3", "on-image"]));
        cb.append(&util::label(&t("View collection").to_uppercase(), &["ctrl-label", "accent"]));
        ov.add_overlay(&cb);
        let (w, cid) = (win.clone(), c.i("id"));
        util::clickable(&ov, move || w.open_route(&format!("collection/{cid}")));
        col.append(&ov);
    }
    // Cast and crew
    let mut seen = BTreeSet::new();
    let person = |v: &Value, job: Option<&str>| {
        let mut v = v.clone();
        v["mediaType"] = json!("person");
        if let Some(j) = job {
            v["job"] = json!(j);
        }
        Tile::from(&v)
    };
    let cast: Vec<Tile> = d.o("credits").a("cast").iter().filter(|c| seen.insert(c.i("id"))).take(30).filter_map(|c| person(c, None)).collect();
    if let Some(r) = util::tile_row(t("Cast"), &cast, None) {
        col.append(&r);
    }
    let jobs = ["Director", "Screenplay", "Writer", "Producer", "Original Music Composer", "Director of Photography", "Novel", "Creator"];
    let mut seen = BTreeSet::new();
    let crew: Vec<Tile> = d.o("credits").a("crew").iter().filter(|c| c.s("job").map(|j| jobs.contains(&j.as_str())).unwrap_or(false)).filter(|c| seen.insert(c.i("id"))).take(20).filter_map(|c| person(c, None)).collect();
    if let Some(r) = util::tile_row(t("Crew"), &crew, None) {
        col.append(&r);
    }
    if tv {
        let mut seen = BTreeSet::new();
        let creators: Vec<Tile> = d.a("createdBy").iter().filter(|c| seen.insert(c.i("id"))).filter_map(|c| person(c, Some(t("Creator")))).collect();
        if let Some(r) = util::tile_row(t("Created by"), &creators, None) {
            col.append(&r);
        }
    }
    // Issues
    let issues = info.a("issues");
    if !issues.is_empty() && session::can_any(&[perm::MANAGE_ISSUES, perm::VIEW_ISSUES]) {
        col.append(&util::section_header(t("Issues"), None));
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        util::margins(&list, 0, 16, 0);
        for i in issues {
            let open = i.i("status") == 1;
            let iid = i.i("id");
            let w = win.clone();
            let row = util::nav_row(None, &f("{a0} issue", &[("a0", &issue_type_name(i.i("issueType")) as &dyn std::fmt::Display)]), None, move || w.open_route(&format!("issue/{iid}")));
            row.add_prefix(&util::line(&format!("#{iid}"), &["mono", "dim-label", "caption"]));
            row.add_suffix(&util::pill(if open { t("Open") } else { t("Resolved") }, if open { "st-open" } else { "st-inactive" }));
            list.append(&row);
        }
        col.append(&list);
    }
    // Keywords
    let keywords = d.a("keywords");
    if !keywords.is_empty() {
        col.append(&util::section_header(t("Keywords"), None));
        let fb = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(8).max_children_per_line(30).build();
        util::margins(&fb, 0, 20, 0);
        for k in keywords {
            let name = k.s("name").unwrap_or_default();
            let b = util::button(&name, &["ctrl-chip"]);
            let (w, kid, n) = (win.clone(), k.i("id"), name.clone());
            b.connect_clicked(move |_| browse::open(&w, Spec { title: n.clone(), path: if tv { "/discover/tv" } else { "/discover/movies" }.into(), params: vec![("keywords".into(), kid.to_string())] }));
            fb.append(&b);
        }
        col.append(&fb);
    }
    let (w, tt, k) = (win.clone(), title.clone(), kind.to_string());
    if let Some(r) = util::tile_row(t("Recommendations"), &l.recommended, Some(Rc::new(move || browse::open(&w, Spec { title: f("Recommendations · {a0}", &[("a0", &tt as &dyn std::fmt::Display)]), path: format!("/{k}/{id}/recommendations"), params: vec![] })))) {
        col.append(&r);
    }
    let (w, tt, k) = (win.clone(), title.clone(), kind.to_string());
    if let Some(r) = util::tile_row(t("Similar"), &l.similar, Some(Rc::new(move || browse::open(&w, Spec { title: f("Similar to {a0}", &[("a0", &tt as &dyn std::fmt::Display)]), path: format!("/{k}/{id}/similar"), params: vec![] })))) {
        col.append(&r);
    }
    let scroll = util::scroll(&util::clamp(&col));
    // A tap on a long description doesn't jump to its end.
    crate::ui::stays::stays(&scroll);
    let r = reload.clone();
    crate::ui::pull::on_pull(&scroll, move || r(true));
    scroll.upcast()
}

/// The hand-off to ArrCtrl (Radarr and Sonarr), when it's installed: arrctrl://movie?tmdb=… or
/// arrctrl://series?tvdb=…&tmdb=….
fn arr_link(d: &Value, tv: bool) -> Option<String> {
    gio::AppInfo::default_for_uri_scheme("arrctrl")?;
    let tmdb = d.io("id").filter(|i| *i > 0).or_else(|| d.o("mediaInfo").io("tmdbId").filter(|i| *i > 0));
    if tv {
        let tvdb = d.o("externalIds").io("tvdbId").filter(|i| *i > 0).or_else(|| d.o("mediaInfo").io("tvdbId").filter(|i| *i > 0));
        let mut q = vec![];
        if let Some(t) = tvdb {
            q.push(format!("tvdb={t}"));
        }
        if let Some(t) = tmdb {
            q.push(format!("tmdb={t}"));
        }
        (!q.is_empty()).then(|| format!("arrctrl://series?{}", q.join("&")))
    } else {
        tmdb.map(|t| format!("arrctrl://movie?tmdb={t}"))
    }
}

fn action_row(win: &Window, kind: &str, id: i64, d: &Value, status: MediaStatus, status4k: MediaStatus, reload: Rc<dyn Fn(bool)>) -> gtk::Widget {
    let tv = kind == "tv";
    let info = d.o("mediaInfo");
    // Two groups, the same in every language: the buttons with words, wrapping at their own
    // widths, and under them the row of square icon buttons. (In one flow the squares landed in
    // the columns of the first line when a long label pushed them down: one stretched, one small.)
    let fb = adw::WrapBox::builder().child_spacing(8).line_spacing(8).build();
    let squares = util::hbox(8);
    squares.set_halign(gtk::Align::Start);
    let can_request = session::can_any(&[perm::REQUEST, if tv { perm::REQUEST_TV } else { perm::REQUEST_MOVIE }]);
    let can4k = (if tv { session::series4k() } else { session::movie4k() }) && session::can_any(&[perm::REQUEST_4K, if tv { perm::REQUEST_4K_TV } else { perm::REQUEST_4K_MOVIE }]);
    let requestable = |st: MediaStatus| st == MediaStatus::Unknown || st == MediaStatus::Deleted || (tv && st == MediaStatus::Partial) || (tv && st == MediaStatus::Processing && session::partial_requests());
    if let (Some(url), true) = (info.s("mediaUrl"), matches!(status, MediaStatus::Available | MediaStatus::Partial)) {
        // A film that is there opens straight in JellyCtrl when that app is installed (it finds the
        // title in your own library by its ids); otherwise, and when that fails, in the browser.
        let link = jellyctrl_link(tv, id, d).filter(|_| matches!(session::media_server(), crate::api::models::MediaServer::Jellyfin) && jellyctrl_installed());
        let label = if link.is_some() { t("Play in JellyCtrl").to_string() } else { f("Play on {a0}", &[("a0", &session::media_server().label() as &dyn std::fmt::Display)]) };
        let b = util::icon_text_button("media-playback-start-symbolic", &label, &["suggested-action", "big-button"]);
        b.connect_clicked(move |_| {
            if let Some(link) = &link {
                crate::ui::lock::expect_return();
                if gtk::gio::AppInfo::launch_default_for_uri(link, gtk::gio::AppLaunchContext::NONE).is_ok() {
                    return;
                }
            }
            util::open_url(&url);
        });
        fb.append(&b);
    }
    if let (Some(url), true) = (info.s("mediaUrl4k"), matches!(status4k, MediaStatus::Available | MediaStatus::Partial)) {
        let b = util::icon_text_button("media-playback-start-symbolic", t("Play 4K"), &[]);
        b.connect_clicked(move |_| util::open_url(&url));
        fb.append(&b);
    }
    if status == MediaStatus::Blocklisted {
        let b = util::icon_text_button("action-unavailable-symbolic", t("Blocklisted"), &[]);
        b.set_sensitive(false);
        fb.append(&b);
    } else {
        if can_request && requestable(status) {
            let label = if tv && status != MediaStatus::Unknown && status != MediaStatus::Deleted { t("Request more") } else { t("Request") };
            let b = util::icon_text_button("list-add-symbolic", label, &["suggested-action", "big-button"]);
            let (w, k, d2, rl) = (win.clone(), kind.to_string(), d.clone(), reload.clone());
            b.connect_clicked(move |_| {
                let rl = rl.clone();
                request_dialog(&w, &k, &d2, false, None, Rc::new(move || rl(true)));
            });
            fb.append(&b);
        }
        // Easter egg: poke a title that's already on its way three times and Yoda has a word.
        if !requestable(status) && matches!(status, MediaStatus::Pending | MediaStatus::Processing) {
            let b = util::icon_text_button("seerr-hourglass-symbolic", status.label(), &["big-button", "outline-button"]);
            let pokes = Cell::new(0);
            let w = win.clone();
            b.connect_clicked(move |_| {
                pokes.set(pokes.get() + 1);
                if pokes.get() % 3 == 0 {
                    w.egg_note(t("Patience, young padawan ⏳"));
                }
            });
            fb.append(&b);
        }
        if can4k && requestable(status4k) {
            let b = util::icon_text_button("list-add-symbolic", t("Request 4K"), &[]);
            let (w, k, d2, rl) = (win.clone(), kind.to_string(), d.clone(), reload.clone());
            b.connect_clicked(move |_| {
                let rl = rl.clone();
                request_dialog(&w, &k, &d2, true, None, Rc::new(move || rl(true)));
            });
            fb.append(&b);
        }
    }
    let videos = d.a("relatedVideos");
    if let Some(url) = videos.iter().find(|v| v.s("type").as_deref() == Some("Trailer")).or(videos.first()).and_then(|v| v.s("url")) {
        let b = util::icon_text_button("media-playback-start-symbolic", t("Trailer"), &[]);
        b.connect_clicked(move |_| util::open_url(&url));
        fb.append(&b);
    }
    let on_list = d.b("onUserWatchlist");
    let wl = util::square(if on_list { "user-bookmarks-symbolic" } else { "bookmark-new-symbolic" }, if on_list { t("Remove from watchlist") } else { t("Add to watchlist") });
    if on_list {
        wl.add_css_class("accent");
    }
    let title = d.s("title").or_else(|| d.s("name")).unwrap_or_default();
    {
        let (k, rl, title) = (kind.to_string(), reload.clone(), title.clone());
        wl.connect_clicked(move |_| {
            let (k, rl, title) = (k.clone(), rl.clone(), title.clone());
            if on_list {
                util::act(Some(t("Removed from watchlist").into()), async move { api::delete(&format!("/watchlist/{id}"), &crate::q!["mediaType" => k]).await }, move |_| rl(true));
            } else {
                util::act(Some(t("Added to watchlist").into()), async move { api::post("/watchlist", json!({"tmdbId": id, "mediaType": k, "title": title})).await }, move |_| rl(true));
            }
        });
    }
    squares.append(&wl);
    if info.is_object() && session::can_any(&[perm::CREATE_ISSUES, perm::MANAGE_ISSUES]) && [status, status4k].iter().any(|s| matches!(s, MediaStatus::Available | MediaStatus::Partial)) {
        let b = util::square("dialog-warning-symbolic", t("Report an issue"));
        let (w, d2) = (win.clone(), d.clone());
        b.connect_clicked(move |_| report_issue(&w, &d2, tv));
        squares.append(&b);
    }
    if session::can_any(&[perm::MANAGE_REQUESTS, perm::MANAGE_BLOCKLIST]) {
        let b = util::square("applications-engineering-symbolic", t("Manage"));
        let (w, d2, k, rl) = (win.clone(), d.clone(), kind.to_string(), reload.clone());
        b.connect_clicked(move |_| manage_sheet(&w, &d2, &k, rl.clone()));
        squares.append(&b);
    }
    if let Some(link) = arr_link(d, tv) {
        let b = util::square("seerr-external-symbolic", t("Open in ArrCtrl"));
        b.connect_clicked(move |_| {
            crate::ui::lock::expect_return();
            let _ = gio::AppInfo::launch_default_for_uri(&link, gio::AppLaunchContext::NONE);
        });
        squares.append(&b);
    }
    let col = util::vbox(8);
    util::margins(&col, 14, 20, 14);
    if fb.first_child().is_some() {
        col.append(&fb);
    }
    col.append(&squares);
    col.upcast()
}

fn download_status(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "downloading" => t("Downloading").into(),
        "completed" => t("Completed").into(),
        "failed" => t("Failed").into(),
        "paused" => t("Paused").into(),
        "queued" => t("Queued").into(),
        "delay" => t("Delayed").into(),
        "warning" => t("Warning").into(),
        _ => {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

fn download_row(dl: &Value) -> gtk::Widget {
    let size = dl.i("size");
    let left = dl.i("sizeLeft");
    let progress = if size > 0 { (1.0 - left as f64 / size as f64).clamp(0.0, 1.0) } else { 0.0 };
    let b = util::vbox(6);
    util::margins(&b, 6, 20, 6);
    b.append(&util::line(&dl.s("title").unwrap_or_else(|| t("Download").into()), &[]));
    let bar = gtk::ProgressBar::new();
    bar.set_fraction(progress);
    b.append(&bar);
    let mut parts = vec![format!("{}%", (progress * 100.0) as i64)];
    if size > 0 {
        parts.push(f("{a0} of {a1}", &[("a0", &js::human_bytes(size - left) as &dyn std::fmt::Display), ("a1", &js::human_bytes(size) as &dyn std::fmt::Display)]));
    }
    if let Some(s) = dl.s("status") {
        parts.push(download_status(&s));
    }
    if let Some(e) = dl.s("estimatedCompletionTime") {
        parts.push(f("ETA {a0}", &[("a0", &js::pretty_datetime(Some(&e)).unwrap_or_default() as &dyn std::fmt::Display)]));
    }
    b.append(&util::label(&parts.join(" · "), &["caption", "dim-label", "mono"]));
    b.upcast()
}

fn rating_chip(label: &str, value: &str, url: Option<String>) -> gtk::Widget {
    let b = util::vbox(4);
    b.add_css_class("rating-chip");
    b.append(&util::line(&label.to_uppercase(), &["ctrl-label"]));
    let r = util::hbox(4);
    let star = gtk::Image::from_icon_name("starred-symbolic");
    star.add_css_class("accent");
    r.append(&star);
    r.append(&util::line(value, &["heading", "mono"]));
    b.append(&r);
    if let Some(u) = url {
        util::clickable(&b, move || util::open_url(&u));
    }
    b.upcast()
}

fn ratings_row(d: &Value, ratings: Option<&Value>) -> gtk::Widget {
    let row = util::hbox(10);
    util::margins(&row, 10, 20, 10);
    let null = Value::Null;
    let ratings = ratings.unwrap_or(&null);
    let rt_ = if ratings.o("rt").is_object() { ratings.o("rt").clone() } else if ratings.get("criticsScore").is_some() && ratings.get("imdb").is_none() { ratings.clone() } else { Value::Null };
    let imdb = ratings.o("imdb");
    if let Some(v) = d.d("voteAverage").filter(|v| *v > 0.0) {
        row.append(&rating_chip(t("TMDB"), &format!("{}%", (v * 10.0) as i64), None));
    }
    if let Some(s) = rt_.io("criticsScore") {
        row.append(&rating_chip(t("🍅 Critics"), &format!("{s}%"), rt_.s("url")));
    }
    if let Some(s) = rt_.io("audienceScore") {
        row.append(&rating_chip(t("🍿 Audience"), &format!("{s}%"), rt_.s("url")));
    }
    if let Some(s) = imdb.d("criticsScore") {
        row.append(&rating_chip("IMDb", &crate::i18n::decimal(s), imdb.s("url")));
    }
    let s = gtk::ScrolledWindow::new();
    s.set_vscrollbar_policy(gtk::PolicyType::Never);
    s.set_propagate_natural_height(true);
    s.set_child(Some(&row));
    s.upcast()
}

fn facts_card(d: &Value, tv: bool) -> Option<gtk::Widget> {
    let mut rows: Vec<(&str, String)> = vec![];
    if let Some(s) = d.s("status") {
        rows.push((t("Status"), s));
    }
    let money = |v: i64| format!("${}", js::grouped(v));
    if tv {
        if let Some(x) = js::pretty_date(d.s("firstAirDate").as_deref()) {
            rows.push((t("First aired"), x));
        }
        if let Some(x) = js::pretty_date(d.s("lastAirDate").as_deref()) {
            rows.push((t("Last aired"), x));
        }
        if let Some(n) = d.get("nextEpisodeToAir").filter(|n| n.is_object()) {
            rows.push((t("Next episode"), f("S{a0}E{a1} · {a2}", &[("a0", &n.i("seasonNumber") as &dyn std::fmt::Display), ("a1", &n.i("episodeNumber") as &dyn std::fmt::Display), ("a2", &js::pretty_date(n.s("airDate").as_deref()).unwrap_or_else(|| "TBA".into()) as &dyn std::fmt::Display)])));
        }
        let eps = d.i("numberOfEpisodes");
        if eps > 0 {
            rows.push((t("Episodes"), eps.to_string()));
        }
        let nets: Vec<String> = d.a("networks").iter().filter_map(|n| n.s("name")).collect();
        if !nets.is_empty() {
            rows.push((t("Network"), nets.join(", ")));
        }
        if let Some(rt_) = d.a("episodeRunTime").first().and_then(|v| v.as_i64()).filter(|v| *v > 0) {
            rows.push((t("Episode runtime"), f("{a0} min", &[("a0", &rt_ as &dyn std::fmt::Display)])));
        }
    } else {
        if let Some(x) = js::pretty_date(d.s("releaseDate").as_deref()) {
            rows.push((t("Release date"), x));
        }
        if d.i("budget") > 0 {
            rows.push((t("Budget"), money(d.i("budget"))));
        }
        if d.i("revenue") > 0 {
            rows.push((t("Revenue"), money(d.i("revenue"))));
        }
    }
    if let Some(l) = d.s("originalLanguage") {
        rows.push((t("Original language"), js::language_name(&l)));
    }
    let c: Vec<String> = d.a("productionCountries").iter().filter_map(|n| n.s("name")).collect();
    if !c.is_empty() {
        rows.push((t("Countries"), c.join(", ")));
    }
    let s: Vec<String> = d.a("productionCompanies").iter().take(4).filter_map(|n| n.s("name")).collect();
    if !s.is_empty() {
        rows.push((t("Studios"), s.join(", ")));
    }
    if rows.is_empty() {
        return None;
    }
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    util::margins(&list, 8, 20, 8);
    for (k, v) in rows {
        let r = util::hbox(12);
        util::margins(&r, 12, 16, 12);
        let kl = util::label(&k.to_uppercase(), &["ctrl-label"]);
        kl.set_width_chars(14);
        kl.set_max_width_chars(14);
        r.append(&kl);
        let vl = util::label(&v, &[]);
        vl.set_hexpand(true);
        vl.set_selectable(true);
        r.append(&vl);
        list.append(&gtk::ListBoxRow::builder().child(&r).activatable(false).build());
    }
    Some(list.upcast())
}

fn season_row(tv_id: i64, season: &Value, info: &Value) -> gtk::Widget {
    let n = season.i("seasonNumber");
    let st = MediaStatus::of(info.io("status"));
    let st4k = MediaStatus::of(info.io("status4k"));
    let ec = season.i("episodeCount");
    let mut sub = vec![pf(ec, "{n} episode", "{n} episodes", &[("n", &ec as &dyn std::fmt::Display)])];
    if let Some(y) = js::year(season.s("airDate").as_deref()) {
        sub.push(y);
    }
    let row = adw::ExpanderRow::builder().title(glib::markup_escape_text(&season.s("name").unwrap_or_else(|| f("Season {a0}", &[("a0", &n as &dyn std::fmt::Display)])))).subtitle(sub.join(" · ")).build();
    row.add_prefix(&util::line(&format!("S{n:02}"), &["mono", "dim-label", "caption"]));
    let pills = util::vbox(2);
    pills.set_valign(gtk::Align::Center);
    if let Some(p) = util::media_pill(st, false) {
        pills.append(&p);
    }
    if session::series4k() {
        if let Some(p) = util::media_pill(st4k, true) {
            pills.append(&p);
        }
    }
    row.add_suffix(&pills);
    let loaded = Cell::new(false);
    let inner = util::vbox(10);
    util::margins(&inner, 8, 12, 8);
    row.add_row(&inner);
    row.connect_expanded_notify(move |r| {
        if !r.is_expanded() || loaded.replace(true) {
            return;
        }
        let slot = util::Slot::new();
        inner.append(slot.widget());
        util::load(&slot, move || async move { api::get(&format!("/tv/{tv_id}/season/{n}"), &[]).await }, |v| {
            let b = util::vbox(10);
            for e in v.a("episodes") {
                let r = util::hbox(10);
                r.append(&img::framed(session::tmdb(e.s("stillPath").as_deref(), "w300"), 120, 68, "video-x-generic-symbolic", "still"));
                let c = util::vbox(2);
                c.set_hexpand(true);
                c.append(&util::label(&format!("{}. {}", e.i("episodeNumber"), e.s("name").unwrap_or_default()), &["heading"]));
                if let Some(dt) = js::pretty_date(e.s("airDate").as_deref()) {
                    c.append(&util::label(&dt, &["caption", "dim-label", "mono"]));
                }
                if let Some(o) = e.s("overview") {
                    let l = util::label(&o, &["caption"]);
                    l.set_lines(3);
                    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    c.append(&l);
                }
                r.append(&c);
                b.append(&r);
            }
            b.upcast()
        });
    });
    row.upcast()
}

/// Request (or edit a request for) a movie or series: seasons, 4K, and the advanced options:
/// server, quality profile, root folder, language profile, tags and "request as".
pub fn request_dialog(_win: &Window, kind: &str, details: &Value, is4k: bool, existing: Option<Value>, done: Rc<dyn Fn()>) {
    let tv = kind == "tv";
    let kind = kind.to_string();
    let tmdb = details.i("id");
    let title = details.s("title").or_else(|| details.s("name")).unwrap_or_default();
    let info = details.o("mediaInfo").clone();
    let service = if tv { "sonarr" } else { "radarr" };
    let advanced = session::can_any(&[perm::REQUEST_ADVANCED, perm::MANAGE_REQUESTS]);
    let can_as = session::can(&[perm::MANAGE_REQUESTS]) && session::can(&[perm::MANAGE_USERS]);
    let anime = details.a("keywords").iter().any(|k| k.i("id") == ANIME_KEYWORD);
    let ex = existing.clone().unwrap_or(Value::Null);
    let ex_id = ex.i("id");
    let tvdb = details.o("externalIds").io("tvdbId");
    let all: Vec<i64> = details.a("seasons").iter().map(|s| s.i("seasonNumber")).filter(|n| session::special_episodes() || *n > 0).collect();
    // Seasons already available or with an open request can't be requested again.
    let mut taken = BTreeSet::new();
    for s in info.a("seasons") {
        let st = MediaStatus::of(s.io(if is4k { "status4k" } else { "status" }));
        if matches!(st, MediaStatus::Available | MediaStatus::Partial | MediaStatus::Processing) {
            taken.insert(s.i("seasonNumber"));
        }
    }
    for r in info.a("requests") {
        if r.b("is4k") == is4k && r.i("id") != ex_id && matches!(RequestStatus::of(r.i("status")), RequestStatus::Pending | RequestStatus::Approved) {
            for s in r.a("seasons") {
                taken.insert(s.i("seasonNumber"));
            }
        }
    }
    let selected: Rc<RefCell<BTreeSet<i64>>> = Rc::new(RefCell::new(if existing.is_some() { ex.a("seasons").iter().map(|s| s.i("seasonNumber")).collect() } else if !session::partial_requests() { all.iter().filter(|n| !taken.contains(n)).cloned().collect() } else { BTreeSet::new() }));
    struct Adv {
        server: Cell<Option<i64>>,
        profile: Cell<Option<i64>>,
        root: RefCell<Option<String>>,
        lang: Cell<Option<i64>>,
        tags: RefCell<Vec<i64>>,
        as_user: Cell<Option<i64>>,
    }
    let adv = Rc::new(Adv { server: Cell::new(ex.io("serverId")), profile: Cell::new(ex.io("profileId")), root: RefCell::new(ex.s("rootFolder")), lang: Cell::new(ex.io("languageProfileId")), tags: RefCell::new(ex.a("tags").iter().filter_map(|v| v.as_i64()).collect()), as_user: Cell::new(ex.o("requestedBy").io("id")) });
    let col = util::vbox(10);
    util::margins(&col, 6, 20, 16);
    let quota = util::label("", &["dim-label"]);
    quota.set_visible(false);
    col.append(&quota);
    let confirm = util::button(t("Request"), &["suggested-action", "pill"]);
    let update_confirm: Rc<dyn Fn()> = {
        let (c, sel) = (confirm.clone(), selected.clone());
        let ex2 = existing.is_some();
        Rc::new(move || {
            let n = sel.borrow().len() as i64;
            c.set_label(&if ex2 { t("Save").to_string() } else if tv && n > 0 { pf(n, "Request {n} season", "Request {n} seasons", &[("n", &n as &dyn std::fmt::Display)]) } else { t("Request").to_string() });
        })
    };
    if tv {
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        let free: Vec<i64> = all.iter().filter(|n| !taken.contains(n) || selected.borrow().contains(n)).cloned().collect();
        let all_row = adw::SwitchRow::builder().title(t("All seasons")).active(!free.is_empty() && free.iter().all(|n| selected.borrow().contains(n))).build();
        list.append(&all_row);
        let mut checks: Vec<(i64, gtk::CheckButton)> = vec![];
        for s in details.a("seasons").iter().filter(|s| all.contains(&s.i("seasonNumber"))) {
            let n = s.i("seasonNumber");
            let blocked = taken.contains(&n) && !selected.borrow().contains(&n);
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(&s.s("name").unwrap_or_else(|| f("Season {a0}", &[("a0", &n as &dyn std::fmt::Display)])))).subtitle(f("{a0} episodes", &[("a0", &s.i("episodeCount") as &dyn std::fmt::Display)])).build();
            let cb = gtk::CheckButton::new();
            cb.set_active(selected.borrow().contains(&n));
            cb.set_sensitive(!blocked);
            row.add_prefix(&cb);
            row.set_activatable_widget(Some(&cb));
            let st = info.a("seasons").iter().find(|x| x.i("seasonNumber") == n).map(|x| MediaStatus::of(x.io(if is4k { "status4k" } else { "status" })));
            match st.filter(|s| *s != MediaStatus::Unknown) {
                Some(s) => {
                    if let Some(p) = util::media_pill(s, false) {
                        row.add_suffix(&p);
                    }
                }
                None if blocked => row.add_suffix(&util::pill(t("Requested"), "st-processing")),
                None => {}
            }
            let (sel, u) = (selected.clone(), update_confirm.clone());
            cb.connect_toggled(move |cb| {
                if cb.is_active() {
                    sel.borrow_mut().insert(n);
                } else {
                    sel.borrow_mut().remove(&n);
                }
                u();
            });
            checks.push((n, cb.clone()));
            list.append(&row);
        }
        let checks = Rc::new(checks);
        all_row.connect_active_notify(move |r| {
            for (n, cb) in checks.iter() {
                if free.contains(n) {
                    cb.set_active(r.is_active());
                }
            }
        });
        col.append(&list);
    }
    update_confirm();
    // Advanced
    let adv_box = util::vbox(10);
    let adv_exp = gtk::Expander::new(Some(t("Advanced")));
    adv_exp.set_child(Some(&adv_box));
    adv_exp.set_visible(false);
    col.append(&adv_exp);
    let err = util::label("", &["error"]);
    err.set_visible(false);
    col.append(&err);
    col.append(&confirm);
    let d = adw::Dialog::builder().title(if existing.is_some() { t("Edit request") } else if is4k { t("Request in 4K") } else { t("Request") }).content_width(460).build();
    let tvw = adw::ToolbarView::new();
    let hb = adw::HeaderBar::new();
    hb.set_title_widget(Some(&adw::WindowTitle::new(&d.title(), &title)));
    tvw.add_top_bar(&hb);
    tvw.set_content(Some(&util::scroll(&col)));
    d.set_child(Some(&tvw));
    d.set_content_height(560);
    // Quota, servers and users from the server.
    let server_details = util::vbox(10);
    let load_server: Rc<dyn Fn(i64, bool)> = {
        let (sd, adv) = (server_details.clone(), adv.clone());
        let ex_server = ex.io("serverId");
        Rc::new(move |sid: i64, initial: bool| {
            while let Some(c) = sd.first_child() {
                sd.remove(&c);
                crate::ui::release::removed(&c);
            }
            sd.append(&util::spinner());
            let (sd, adv) = (sd.clone(), adv.clone());
            rt::spawn_local(async move {
                let det = rt::run(async move { api::get(&format!("/service/{service}/{sid}"), &[]).await }).await;
                while let Some(c) = sd.first_child() {
                    sd.remove(&c);
                    crate::ui::release::removed(&c);
                }
                let Ok(det) = det else { return };
                let srv = det.o("server");
                let fresh = !(initial && ex_server == Some(sid));
                let at = anime && tv;
                if fresh || adv.profile.get().is_none() {
                    adv.profile.set(srv.io(if at { "activeAnimeProfileId" } else { "activeProfileId" }).or_else(|| srv.io("activeProfileId")));
                }
                if fresh || adv.root.borrow().is_none() {
                    adv.root.replace(srv.s(if at { "activeAnimeDirectory" } else { "activeDirectory" }).or_else(|| srv.s("activeDirectory")));
                }
                if fresh || adv.lang.get().is_none() {
                    adv.lang.set(srv.io(if anime { "activeAnimeLanguageProfileId" } else { "activeLanguageProfileId" }));
                }
                if fresh {
                    adv.tags.replace(srv.a(if at { "activeAnimeTags" } else { "activeTags" }).iter().filter_map(|v| v.as_i64()).collect());
                }
                let profiles: Vec<(String, String)> = det.a("profiles").iter().map(|p| (p.i("id").to_string(), p.s("name").unwrap_or_default())).collect();
                let a = adv.clone();
                sd.append(&util::labelled(t("Quality profile"), &util::dropdown(&profiles, &adv.profile.get().map(|p| p.to_string()).unwrap_or_default(), move |v| a.profile.set(v.parse().ok()))));
                let folders: Vec<(String, String)> = det
                    .a("rootFolders")
                    .iter()
                    .map(|r| {
                        let p = r.s("path").unwrap_or_default();
                        let free = r.i("freeSpace");
                        (p.clone(), if free > 0 { f("{a0} ({a1} free)", &[("a0", &p as &dyn std::fmt::Display), ("a1", &js::human_bytes(free) as &dyn std::fmt::Display)]) } else { p })
                    })
                    .collect();
                let a = adv.clone();
                sd.append(&util::labelled(t("Root folder"), &util::dropdown(&folders, &adv.root.borrow().clone().unwrap_or_default(), move |v| {
                    a.root.replace(Some(v));
                })));
                let langs = det.a("languageProfiles");
                if !langs.is_empty() {
                    let opts: Vec<(String, String)> = langs.iter().map(|p| (p.i("id").to_string(), p.s("name").unwrap_or_default())).collect();
                    let a = adv.clone();
                    sd.append(&util::labelled(t("Language profile"), &util::dropdown(&opts, &adv.lang.get().map(|p| p.to_string()).unwrap_or_default(), move |v| a.lang.set(v.parse().ok()))));
                }
                let tags = det.a("tags");
                if !tags.is_empty() {
                    let fb = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(6).row_spacing(6).max_children_per_line(20).build();
                    for tg in tags {
                        let id = tg.i("id");
                        let c = util::chip(&tg.s("label").unwrap_or_else(|| id.to_string()), adv.tags.borrow().contains(&id));
                        let a = adv.clone();
                        c.connect_toggled(move |c| {
                            a.tags.borrow_mut().retain(|x| *x != id);
                            if c.is_active() {
                                a.tags.borrow_mut().push(id);
                            }
                        });
                        fb.append(&c);
                    }
                    sd.append(&util::labelled(t("Tags"), &fb));
                }
            });
        })
    };
    let quota_load: Rc<dyn Fn(i64)> = {
        let q = quota.clone();
        Rc::new(move |uid: i64| {
            let q = q.clone();
            rt::spawn_local(async move {
                if let Ok(v) = rt::run(async move { api::get(&format!("/user/{uid}/quota"), &[]).await }).await {
                    let part = v.o(if tv { "tv" } else { "movie" });
                    let limit = part.i("limit");
                    if limit > 0 {
                        let a = [("a0", &part.i("remaining") as &dyn std::fmt::Display), ("a1", &limit as &dyn std::fmt::Display), ("a2", &part.i("days") as &dyn std::fmt::Display)];
                        q.set_text(&if tv { f("{a0} of {a1} season requests left (resets every {a2} days)", &a) } else { f("{a0} of {a1} movie requests left (resets every {a2} days)", &a) });
                        if part.b("restricted") {
                            q.add_css_class("error");
                        }
                        q.set_visible(true);
                    } else {
                        q.set_visible(false);
                    }
                }
            });
        })
    };
    quota_load(adv.as_user.get().unwrap_or_else(session::user_id));
    {
        let (adv_box, adv_exp, adv, sd, ls, ql) = (adv_box.clone(), adv_exp.clone(), adv.clone(), server_details.clone(), load_server.clone(), quota_load.clone());
        rt::spawn_local(async move {
            let (servers, users) = rt::run(async move {
                let s = if advanced { api::get(&format!("/service/{service}"), &[]).await.ok() } else { None };
                let u = if can_as { api::get("/user", &crate::q!["take" => 1000, "sort" => "displayname"]).await.ok() } else { None };
                (s, u)
            })
            .await;
            let servers: Vec<Value> = servers.map(|s| js::arr(&s).iter().filter(|x| x.b("is4k") == is4k).cloned().collect()).unwrap_or_default();
            if !servers.is_empty() {
                if adv.server.get().is_none() {
                    adv.server.set(servers.iter().find(|s| s.b("isDefault")).or(servers.first()).and_then(|s| s.io("id")));
                }
                if servers.len() > 1 {
                    let opts: Vec<(String, String)> = servers
                        .iter()
                        .map(|s| {
                            let n = s.s("name").unwrap_or_else(|| t("Server").into());
                            (s.i("id").to_string(), if s.b("isDefault") { f("{a0} (default)", &[("a0", &n as &dyn std::fmt::Display)]) } else { n })
                        })
                        .collect();
                    let (a, ls) = (adv.clone(), ls.clone());
                    adv_box.append(&util::labelled(t("Server"), &util::dropdown(&opts, &adv.server.get().map(|s| s.to_string()).unwrap_or_default(), move |v| {
                        if let Ok(id) = v.parse() {
                            a.server.set(Some(id));
                            ls(id, false);
                        }
                    })));
                }
                adv_box.append(&sd);
                if let Some(sid) = adv.server.get() {
                    ls(sid, true);
                }
                adv_exp.set_visible(true);
            }
            if let Some(u) = users {
                let list = u.a("results");
                if !list.is_empty() {
                    let opts: Vec<(String, String)> = list.iter().map(|x| (x.i("id").to_string(), x.s("displayName").or_else(|| x.s("email")).unwrap_or_else(|| f("User {a0}", &[("a0", &x.i("id") as &dyn std::fmt::Display)])))).collect();
                    let a = adv.clone();
                    let cur = adv.as_user.get().unwrap_or_else(session::user_id).to_string();
                    adv_box.append(&util::labelled(t("Request as"), &util::dropdown(&opts, &cur, move |v| {
                        a.as_user.set(v.parse().ok());
                        if let Ok(id) = v.parse() {
                            ql(id);
                        }
                    })));
                    adv_exp.set_visible(true);
                }
            }
        });
    }
    let d2 = d.clone();
    confirm.connect_clicked(move |btn| {
        if tv && selected.borrow().is_empty() {
            err.set_text(t("Pick at least one season"));
            err.set_visible(true);
            return;
        }
        let mut body = json!({"mediaType": kind, "mediaId": tmdb, "is4k": is4k});
        if tv {
            if let Some(tvdb) = tvdb {
                body["tvdbId"] = json!(tvdb);
            }
            body["seasons"] = json!(selected.borrow().iter().cloned().collect::<Vec<_>>());
        }
        if advanced {
            if let Some(sid) = adv.server.get() {
                body["serverId"] = json!(sid);
                if let Some(p) = adv.profile.get() {
                    body["profileId"] = json!(p);
                }
                if let Some(r) = adv.root.borrow().clone() {
                    body["rootFolder"] = json!(r);
                }
                if let Some(l) = adv.lang.get() {
                    body["languageProfileId"] = json!(l);
                }
                body["tags"] = json!(adv.tags.borrow().clone());
            }
        }
        if let Some(u) = adv.as_user.get().filter(|u| *u != session::user_id()) {
            body["userId"] = json!(u);
        }
        btn.set_sensitive(false);
        let (btn, err, d2, done, title, kind) = (btn.clone(), err.clone(), d2.clone(), done.clone(), title.clone(), kind.clone());
        rt::spawn_local(async move {
            let k2 = kind.clone();
            let r = rt::run(async move { if ex_id > 0 { api::put(&format!("/request/{ex_id}"), body).await } else { api::post("/request", body).await } }).await;
            btn.set_sensitive(true);
            match r {
                Ok(_) => {
                    cache::invalidate(&k2, tmdb);
                    util::toast(&if ex_id > 0 { t("Request updated").to_string() } else if is4k { f("Requested {a0} in 4K", &[("a0", &title as &dyn std::fmt::Display)]) } else { f("Requested {a0}", &[("a0", &title as &dyn std::fmt::Display)]) });
                    d2.close();
                    done();
                }
                Err(e) => {
                    err.set_text(&util::err_text(&e));
                    err.set_visible(true);
                }
            }
        });
    });
    util::present(&d);
}

/// Report a playback problem (video, audio, subtitles, other), optionally for a season or episode.
pub fn report_issue(win: &Window, details: &Value, tv: bool) {
    let media_id = details.o("mediaInfo").i("id");
    let seasons: Vec<Value> = details.a("seasons").iter().filter(|s| s.i("seasonNumber") > 0 || session::special_episodes()).cloned().collect();
    let col = util::vbox(10);
    util::margins(&col, 6, 20, 16);
    col.append(&util::label(&details.s("title").or_else(|| details.s("name")).unwrap_or_default(), &["heading"]));
    let kind = Rc::new(Cell::new(1i64));
    let k2 = kind.clone();
    let types: Vec<(String, &str)> = issue_types().into_iter().map(|(i, n)| (i.to_string(), n)).collect();
    let tref: Vec<(&str, &str)> = types.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let chips = util::radio_chips(&tref, "1", move |k| k2.set(k.parse().unwrap_or(1)));
    let fb = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(8).max_children_per_line(4).build();
    for c in chips {
        fb.append(&c);
    }
    col.append(&fb);
    let season = Rc::new(Cell::new(0i64));
    let episode = Rc::new(Cell::new(0i64));
    if tv {
        let mut opts = vec![("0".to_string(), t("All seasons").to_string())];
        opts.extend(seasons.iter().map(|s| (s.i("seasonNumber").to_string(), s.s("name").unwrap_or_else(|| f("Season {a0}", &[("a0", &s.i("seasonNumber") as &dyn std::fmt::Display)])))));
        let ep_slot = util::vbox(0);
        let (se, ep, slot, seasons2) = (season.clone(), episode.clone(), ep_slot.clone(), seasons.clone());
        col.append(&util::labelled(t("Season"), &util::dropdown(&opts, "0", move |v| {
            let n: i64 = v.parse().unwrap_or(0);
            se.set(n);
            ep.set(0);
            while let Some(c) = slot.first_child() {
                slot.remove(&c);
                crate::ui::release::removed(&c);
            }
            let count = seasons2.iter().find(|s| s.i("seasonNumber") == n).map(|s| s.i("episodeCount")).unwrap_or(0);
            if n != 0 && count > 0 {
                let mut eo = vec![("0".to_string(), t("All episodes").to_string())];
                eo.extend((1..=count).map(|i| (i.to_string(), f("Episode {a0}", &[("a0", &i as &dyn std::fmt::Display)]))));
                let ep = ep.clone();
                slot.append(&util::labelled(t("Episode"), &util::dropdown(&eo, "0", move |v| ep.set(v.parse().unwrap_or(0)))));
            }
        })));
        col.append(&ep_slot);
    }
    let text = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).height_request(100).build();
    text.add_css_class("text-area");
    util::follows_cursor(&text);
    col.append(&util::labelled(t("What's wrong?"), &text));
    let err = util::label("", &["error"]);
    err.set_visible(false);
    col.append(&err);
    let submit = util::button(t("Submit"), &["suggested-action", "pill"]);
    submit.set_sensitive(false);
    let s2 = submit.clone();
    // The buffer isn't a widget (release.rs doesn't drop its handlers): drop them with the view.
    crate::ui::release::on_close(&text, { let b: gtk::glib::Object = text.buffer().upcast(); move || unsafe { gtk::glib::gobject_ffi::g_signal_handlers_destroy(b.as_ptr()) } });
    text.buffer().connect_changed(move |b| s2.set_sensitive(!b.text(&b.start_iter(), &b.end_iter(), false).trim().is_empty()));
    col.append(&submit);
    let d = adw::Dialog::builder().title(t("Report an issue")).content_width(460).content_height(560).build();
    let tvw = adw::ToolbarView::new();
    tvw.add_top_bar(&adw::HeaderBar::new());
    tvw.set_content(Some(&util::scroll(&col)));
    d.set_child(Some(&tvw));
    let (w, d2) = (win.clone(), d.clone());
    submit.connect_clicked(move |b| {
        let buf = text.buffer();
        let msg = buf.text(&buf.start_iter(), &buf.end_iter(), false).trim().to_string();
        b.set_sensitive(false);
        let body = json!({"issueType": kind.get(), "message": msg, "mediaId": media_id, "problemSeason": season.get(), "problemEpisode": episode.get()});
        let (b, err, w, d2) = (b.clone(), err.clone(), w.clone(), d2.clone());
        rt::spawn_local(async move {
            match rt::run(async move { api::post("/issue", body).await }).await {
                Ok(v) => {
                    d2.close();
                    w.open_route(&format!("issue/{}", v.i("id")));
                }
                Err(e) => {
                    b.set_sensitive(true);
                    err.set_text(&util::err_text(&e));
                    err.set_visible(true);
                }
            }
        });
    });
    util::present(&d);
}

/// Admin tools for a title: availability, Radarr/Sonarr, removing files, clearing data, blocklist.
pub fn manage_sheet(_win: &Window, details: &Value, kind: &str, changed: Rc<dyn Fn(bool)>) {
    let info = details.o("mediaInfo").clone();
    let media_id = info.io("id");
    let tv = kind == "tv";
    let has4k = if tv { session::series4k() } else { session::movie4k() };
    let title = details.s("title").or_else(|| details.s("name")).unwrap_or_default();
    let tmdb = details.i("id");
    let arr = if tv { "Sonarr" } else { "Radarr" };
    let d = adw::Dialog::builder().title(f("Manage {a0}", &[("a0", &title as &dyn std::fmt::Display)])).content_width(460).build();
    let col = util::vbox(14);
    util::margins(&col, 6, 16, 16);
    let kind = kind.to_string();
    let done: Rc<dyn Fn(String, std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<Value>> + Send>>)> = {
        let (d, kind, changed) = (d.clone(), kind.clone(), changed.clone());
        Rc::new(move |msg, fut| {
            let (d, kind, changed) = (d.clone(), kind.clone(), changed.clone());
            util::act(Some(msg), fut, move |_| {
                cache::invalidate(&kind, tmdb);
                changed(true);
                d.close();
            });
        })
    };
    let item = |g: &adw::PreferencesGroup, icon: &str, title: &str, sub: Option<&str>, danger: bool, f: Rc<dyn Fn()>| {
        let r = adw::ActionRow::builder().title(glib::markup_escape_text(title)).activatable(true).build();
        if let Some(s) = sub {
            r.set_subtitle(&glib::markup_escape_text(s));
        }
        r.add_prefix(&util::row_tile(icon));
        if danger {
            r.add_css_class("error");
        }
        r.connect_activated(move |_| f());
        g.add(&r);
    };
    if let (true, Some(mid)) = (session::can(&[perm::MANAGE_REQUESTS]), media_id) {
        for four_k in if has4k { vec![false, true] } else { vec![false] } {
            let label = if four_k { " (4K)" } else { "" };
            let st = MediaStatus::of(info.io(if four_k { "status4k" } else { "status" }));
            let g = util::group(Some(&f("Availability{a0} · {a1}", &[("a0", &label as &dyn std::fmt::Display), ("a1", &st.label() as &dyn std::fmt::Display)])));
            if let Some(url) = info.s(if four_k { "serviceUrl4k" } else { "serviceUrl" }) {
                item(&g, "seerr-external-symbolic", &f("Open in {a0}{a1}", &[("a0", &arr as &dyn std::fmt::Display), ("a1", &label as &dyn std::fmt::Display)]), None, false, Rc::new(move || util::open_url(&url)));
            }
            let lab = [("a0", &label as &dyn std::fmt::Display)];
            if st != MediaStatus::Available {
                let dn = done.clone();
                item(&g, "object-select-symbolic", &f("Mark as available{a0}", &lab), None, false, Rc::new(move || dn(t("Marked as available").into(), Box::pin(async move { api::post(&format!("/media/{mid}/available"), json!({"is4k": four_k})).await }))));
            }
            if tv && st != MediaStatus::Partial {
                let dn = done.clone();
                item(&g, "object-select-symbolic", &f("Mark as partially available{a0}", &lab), None, false, Rc::new(move || dn(t("Marked as partially available").into(), Box::pin(async move { api::post(&format!("/media/{mid}/partial"), json!({"is4k": four_k})).await }))));
            }
            if matches!(st, MediaStatus::Available | MediaStatus::Partial) {
                let dn = done.clone();
                item(&g, "content-loading-symbolic", &f("Mark as not available{a0}", &lab), None, false, Rc::new(move || dn(t("Status reset").into(), Box::pin(async move { api::post(&format!("/media/{mid}/unknown"), json!({"is4k": four_k})).await }))));
            }
            if info.io(if four_k { "serviceId4k" } else { "serviceId" }).is_some() || info.io(if four_k { "externalServiceId4k" } else { "externalServiceId" }).is_some() {
                let (dn, title) = (done.clone(), title.clone());
                item(&g, "list-remove-symbolic", &f("Remove from {a0}{a1}", &[("a0", &arr as &dyn std::fmt::Display), ("a1", &label as &dyn std::fmt::Display)]), None, true, Rc::new(move || {
                    let dn = dn.clone();
                    util::confirm(&f("Remove from {a0}?", &[("a0", &arr as &dyn std::fmt::Display)]), Some(&f("This deletes {a0} and its files from {a1}{a2}.", &[("a0", &title as &dyn std::fmt::Display), ("a1", &arr as &dyn std::fmt::Display), ("a2", &label as &dyn std::fmt::Display)])), t("Confirm"), true, move || {
                        dn(t("Done").into(), Box::pin(async move { api::delete(&format!("/media/{mid}/file"), &crate::q!["is4k" => four_k]).await }))
                    });
                }));
            }
            col.append(&g);
        }
        let g = util::group(Some(t("Data")));
        let (dn, title2) = (done.clone(), title.clone());
        item(&g, "edit-clear-all-symbolic", t("Clear data"), Some(t("Removes requests, status and issues for this title from Seerr")), true, Rc::new(move || {
            let dn = dn.clone();
            util::confirm(t("Clear data?"), Some(&f("All of Seerr's data for {a0} (requests, availability, issues) will be removed. Files are not touched.", &[("a0", &title2 as &dyn std::fmt::Display)])), t("Confirm"), true, move || dn(t("Done").into(), Box::pin(async move { api::delete(&format!("/media/{mid}"), &[]).await })));
        }));
        col.append(&g);
    }
    if session::can(&[perm::MANAGE_BLOCKLIST]) {
        let g = util::group(Some(t("Blocklist")));
        let (dn, k, title) = (done.clone(), kind.clone(), title.clone());
        item(&g, "action-unavailable-symbolic", t("Add to blocklist"), Some(t("Hides it from discovery and blocks requests")), true, Rc::new(move || {
            let body = json!({"tmdbId": tmdb, "mediaType": k, "title": title, "user": session::user_id()});
            dn(t("Added to blocklist").into(), Box::pin(async move { api::post("/blocklist", body).await }));
        }));
        col.append(&g);
    }
    let tvw = adw::ToolbarView::new();
    let hb = adw::HeaderBar::new();
    if util::large_text() {
        // (The usual title of a sheet has one line: "Manage Echoes of Spring" was cut.)
        let tl = gtk::Label::builder().label(d.title()).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).justify(gtk::Justification::Center).css_classes(["title"]).build();
        hb.set_title_widget(Some(&tl));
    }
    tvw.add_top_bar(&hb);
    tvw.set_content(Some(&util::scroll(&col)));
    d.set_child(Some(&tvw));
    d.set_content_height(560);
    util::present(&d);
}

fn jellyctrl_installed() -> bool {
    let name = "applications/com.vknxworks.JellyCtrl.desktop";
    std::iter::once(gtk::glib::user_data_dir()).chain(gtk::glib::system_data_dirs()).any(|d| d.join(name).exists())
}

/// The link JellyCtrl opens for a film (jellyctrl://item?type=movie&tmdb=…&imdb=…&title=…&year=…).
/// None for shows (JellyCtrl takes single episodes, not a whole show).
fn jellyctrl_link(tv: bool, tmdb: i64, d: &Value) -> Option<String> {
    if tv || tmdb <= 0 {
        return None;
    }
    let enc = |v: &str| url::form_urlencoded::byte_serialize(v.as_bytes()).collect::<String>();
    let mut link = format!("jellyctrl://item?type=movie&tmdb={tmdb}");
    let imdb = d.get("imdbId").and_then(Value::as_str).or_else(|| d.get("externalIds").and_then(|e| e.get("imdbId")).and_then(Value::as_str));
    if let Some(i) = imdb.filter(|i| i.starts_with("tt")) {
        link.push_str(&format!("&imdb={}", enc(i)));
    }
    if let Some(title) = d.get("title").and_then(Value::as_str).filter(|x| !x.is_empty()) {
        link.push_str(&format!("&title={}", enc(title)));
    }
    if let Some(y) = d.get("releaseDate").and_then(Value::as_str).and_then(|r| r.get(..4)).filter(|y| y.chars().all(|c| c.is_ascii_digit())) {
        link.push_str(&format!("&year={y}"));
    }
    Some(link)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn films_open_in_jellyctrl_by_their_ids() {
        let d = json!({"title": "The Matrix & more", "releaseDate": "1999-03-31", "externalIds": {"imdbId": "tt0133093"}});
        assert_eq!(super::jellyctrl_link(false, 603, &d).as_deref(), Some("jellyctrl://item?type=movie&tmdb=603&imdb=tt0133093&title=The+Matrix+%26+more&year=1999"));
        // Without a date or an IMDb id the TMDB id and the title still do.
        assert_eq!(super::jellyctrl_link(false, 11, &json!({"title": "Star"})).as_deref(), Some("jellyctrl://item?type=movie&tmdb=11&title=Star"));
        // Shows aren't handed over.
        assert_eq!(super::jellyctrl_link(true, 1399, &d), None);
    }
}
