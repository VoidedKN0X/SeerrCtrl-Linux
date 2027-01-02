// SPDX-License-Identifier: GPL-3.0-only
//! Paged poster grids for any discover-style list ("See all", genres, studios, keywords, search),
//! and the discover filters of the web UI (Discover.kt BrowseScreen, Filters.kt).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use adw::prelude::*;
use serde_json::Value;

use crate::api::models::Tile;
use crate::api::{self, J, json};
use crate::data::{cache, session};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::util;
use crate::ui::window::Window;

/// A paged list from a discover-style endpoint.
#[derive(Clone, Debug)]
pub struct Spec {
    pub title: String,
    pub path: String,
    pub params: Vec<(String, String)>,
}

/// One page of tiles, and how many pages there are.
pub async fn page_tiles(path: &str, params: &[(String, String)], page: i64) -> anyhow::Result<(Vec<Tile>, i64)> {
    let mut q: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    q.push(("page", page.to_string()));
    let j = api::get(path, &q).await?;
    let results = j.a("results");
    let tiles = if results.first().map(|r| r.get("tmdbId").is_some() && r.get("posterPath").is_none()).unwrap_or(false) {
        // Watchlist entries only carry ids.
        cache::tiles_for(results.iter().map(|r| (r.s("mediaType").unwrap_or_else(|| "movie".into()), r.i("tmdbId"))).collect()).await
    } else {
        results.iter().filter_map(Tile::from).collect()
    };
    Ok((tiles, j.io("totalPages").unwrap_or(1)))
}

/// A grid of posters that loads the next page near its end. `header` goes above it.
pub fn paged_grid(path: String, params: Vec<(String, String)>, header: Option<gtk::Widget>) -> gtk::Widget {
    let col = util::vbox(0);
    if let Some(h) = header {
        col.append(&h);
    }
    let grid = util::poster_grid();
    col.append(&grid);
    let foot = util::vbox(0);
    col.append(&foot);
    let scroll = util::scroll(&col);
    let width = util::poster_width();
    struct St {
        page: Cell<i64>,
        total: Cell<i64>,
        loading: Cell<bool>,
        seen: RefCell<HashSet<String>>,
    }
    let st = Rc::new(St { page: Cell::new(0), total: Cell::new(1), loading: Cell::new(false), seen: RefCell::new(HashSet::new()) });
    let next: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let n2 = next.clone();
    let f: Rc<dyn Fn()> = Rc::new(move || {
        if st.loading.get() || st.page.get() >= st.total.get() {
            return;
        }
        st.loading.set(true);
        while let Some(c) = foot.first_child() {
            foot.remove(&c);
            crate::ui::release::removed(&c);
        }
        foot.append(&util::spinner());
        let (path, params, page) = (path.clone(), params.clone(), st.page.get() + 1);
        let (st, grid, foot, next) = (st.clone(), grid.clone(), foot.clone(), n2.clone());
        rt::spawn_local(async move {
            let r = rt::run(async move { page_tiles(&path, &params, page).await }).await;
            st.loading.set(false);
            while let Some(c) = foot.first_child() {
                foot.remove(&c);
                crate::ui::release::removed(&c);
            }
            match r {
                Ok((list, tp)) => {
                    st.total.set(tp);
                    st.page.set(page);
                    for tile in list {
                        if st.seen.borrow_mut().insert(tile.key()) {
                            grid.append(&util::poster_card(&tile, width));
                        }
                    }
                    if st.seen.borrow().is_empty() {
                        foot.append(&util::empty("video-x-generic-symbolic", t("Nothing here")));
                    }
                }
                Err(e) => {
                    let retry = next.borrow().clone();
                    foot.append(&util::error_box(&util::err_text(&e), retry));
                }
            }
        });
    });
    next.replace(Some(f.clone()));
    // The closure holds itself through next: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&scroll, { let c = next.clone(); move || drop(c.take()) });
    let f2 = f.clone();
    util::on_near_end(&scroll, move || f2());
    f();
    scroll.upcast()
}

pub fn open(win: &Window, spec: Spec) {
    win.push(&page(win, spec));
}

pub fn page(_win: &Window, spec: Spec) -> adw::NavigationPage {
    let holder = util::vbox(0);
    holder.append(&paged_grid(spec.path.clone(), spec.params.clone(), None));
    let (p, header) = util::page(&spec.title, &holder);
    let can_filter = spec.path == "/discover/movies" || spec.path == "/discover/tv";
    if can_filter {
        let b = util::icon_button("seerr-funnel-symbolic", t("Filters"));
        let current = Rc::new(RefCell::new(spec.params.clone()));
        let path = spec.path.clone();
        b.connect_clicked(move |_| {
            let (holder, current, path) = (holder.clone(), current.clone(), path.clone());
            let cur = current.borrow().clone();
            filter_sheet(path.contains("/tv"), cur, move |m| {
                current.replace(m.clone());
                while let Some(c) = holder.first_child() {
                    holder.remove(&c);
                    crate::ui::release::removed(&c);
                }
                holder.append(&paged_grid(path.clone(), m, None));
            });
        });
        header.pack_end(&b);
    }
    p
}

fn get(params: &[(String, String)], k: &str) -> Option<String> {
    params.iter().find(|p| p.0 == k).map(|p| p.1.clone())
}

fn movie_sorts() -> Vec<(&'static str, &'static str)> {
    vec![
        ("popularity.desc", t("Most popular")), ("popularity.asc", t("Least popular")),
        ("primary_release_date.desc", t("Newest")), ("primary_release_date.asc", t("Oldest")),
        ("vote_average.desc", t("Highest rated")), ("vote_average.asc", t("Lowest rated")),
        ("vote_count.desc", t("Most votes")), ("revenue.desc", t("Highest revenue")),
        ("original_title.asc", t("Title A–Z")), ("original_title.desc", t("Title Z–A")),
    ]
}

fn tv_sorts() -> Vec<(&'static str, &'static str)> {
    vec![
        ("popularity.desc", t("Most popular")), ("popularity.asc", t("Least popular")),
        ("first_air_date.desc", t("Newest")), ("first_air_date.asc", t("Oldest")),
        ("vote_average.desc", t("Highest rated")), ("vote_average.asc", t("Lowest rated")),
        ("vote_count.desc", t("Most votes")), ("original_name.asc", t("Title A–Z")), ("original_name.desc", t("Title Z–A")),
    ]
}

/// The discover filters: sort, genres, years, language, runtime, rating, votes, streaming services.
pub fn filter_sheet(tv: bool, current: Vec<(String, String)>, apply: impl Fn(Vec<(String, String)>) + 'static) {
    let date_from = if tv { "firstAirDateGte" } else { "primaryReleaseDateGte" };
    let date_to = if tv { "firstAirDateLte" } else { "primaryReleaseDateLte" };
    let region = session::streaming_region();
    let col = util::vbox(14);
    util::margins(&col, 12, 20, 20);
    let sorts: Vec<(String, String)> = if tv { tv_sorts() } else { movie_sorts() }.into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let sort = Rc::new(RefCell::new(get(&current, "sortBy").unwrap_or_else(|| "popularity.desc".into())));
    let s2 = sort.clone();
    let sort_dd = util::dropdown(&sorts, &sort.borrow(), move |v| {
        s2.replace(v);
    });
    col.append(&util::labelled(t("Sort by"), &sort_dd));
    let years = util::hbox(12);
    let from = gtk::Entry::builder().placeholder_text(t("From")).input_purpose(gtk::InputPurpose::Digits).max_length(4).text(get(&current, date_from).map(|d| d.chars().take(4).collect::<String>()).unwrap_or_default()).hexpand(true).build();
    crate::ui::hint::fits(&from);
    let to = gtk::Entry::builder().placeholder_text(t("To")).input_purpose(gtk::InputPurpose::Digits).max_length(4).text(get(&current, date_to).map(|d| d.chars().take(4).collect::<String>()).unwrap_or_default()).hexpand(true).build();
    crate::ui::hint::fits(&to);
    years.append(&from);
    years.append(&to);
    col.append(&util::labelled(t("Release year"), &years));
    let genres: Rc<RefCell<Vec<i64>>> = Rc::new(RefCell::new(get(&current, "genre").map(|g| g.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default()));
    let genre_box = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(8).max_children_per_line(20).build();
    col.append(&util::labelled(t("Genres"), &genre_box));
    let lang = Rc::new(RefCell::new(get(&current, "language").unwrap_or_default()));
    let lang_slot = util::vbox(0);
    col.append(&util::labelled(t("Original language"), &lang_slot));
    let rt_min = get(&current, "withRuntimeGte").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let rt_max = get(&current, "withRuntimeLte").and_then(|v| v.parse::<f64>().ok()).unwrap_or(400.0);
    let rt_label = util::label("", &["caption-heading", "dim-label"]);
    let rt_a = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 400.0, 10.0);
    rt_a.set_value(rt_min);
    let rt_b = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 400.0, 10.0);
    rt_b.set_value(rt_max);
    let upd_rt = {
        let (l, a, b) = (rt_label.clone(), rt_a.clone(), rt_b.clone());
        move || l.set_text(&f("Runtime: {a0}–{a1} min", &[("a0", &(a.value() as i64) as &dyn std::fmt::Display), ("a1", &(b.value() as i64) as &dyn std::fmt::Display)]))
    };
    upd_rt();
    let u = upd_rt.clone();
    rt_a.connect_value_changed(move |_| u());
    rt_b.connect_value_changed(move |_| upd_rt());
    col.append(&rt_label);
    col.append(&rt_a);
    col.append(&rt_b);
    [&rt_a, &rt_b].into_iter().for_each(crate::ui::slider::stays);
    let va = get(&current, "voteAverageGte").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let vb = get(&current, "voteAverageLte").and_then(|v| v.parse::<f64>().ok()).unwrap_or(10.0);
    let rating_label = util::label("", &["caption-heading", "dim-label"]);
    let ra = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 10.0, 0.5);
    ra.set_value(va);
    let rb = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 10.0, 0.5);
    rb.set_value(vb);
    let upd_r = {
        let (l, a, b) = (rating_label.clone(), ra.clone(), rb.clone());
        move || l.set_text(&f("TMDB rating: {a0}–{a1}", &[("a0", &crate::i18n::decimal(a.value()) as &dyn std::fmt::Display), ("a1", &crate::i18n::decimal(b.value()) as &dyn std::fmt::Display)]))
    };
    upd_r();
    let u = upd_r.clone();
    ra.connect_value_changed(move |_| u());
    rb.connect_value_changed(move |_| upd_r());
    col.append(&rating_label);
    col.append(&ra);
    col.append(&rb);
    [&ra, &rb].into_iter().for_each(crate::ui::slider::stays);
    let votes = gtk::Entry::builder().input_purpose(gtk::InputPurpose::Digits).text(get(&current, "voteCountGte").unwrap_or_default()).build();
    col.append(&util::labelled(t("Minimum number of votes"), &votes));
    let providers: Rc<RefCell<Vec<i64>>> = Rc::new(RefCell::new(get(&current, "watchProviders").map(|g| g.split(['|', ',']).filter_map(|x| x.parse().ok()).collect()).unwrap_or_default()));
    let prov_box = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(8).max_children_per_line(20).build();
    let prov_title = util::label(&f("Streaming services ({a0})", &[("a0", &region as &dyn std::fmt::Display)]), &["caption-heading", "dim-label"]);
    prov_title.set_visible(false);
    col.append(&prov_title);
    col.append(&prov_box);
    // The lists come from the server.
    {
        let (gb, genres) = (genre_box.clone(), genres.clone());
        let (ls, lang) = (lang_slot.clone(), lang.clone());
        let (pb, pt, providers) = (prov_box.clone(), prov_title.clone(), providers.clone());
        let region = region.clone();
        rt::spawn_local(async move {
            let r = rt::run(async move {
                let g = api::get(if tv { "/genres/tv" } else { "/genres/movie" }, &[]).await.ok();
                let l = api::get("/languages", &[]).await.ok();
                let p = api::get(if tv { "/watchproviders/tv" } else { "/watchproviders/movies" }, &crate::q!["watchRegion" => region]).await.ok();
                (g, l, p)
            })
            .await;
            if let Some(g) = r.0 {
                for x in json::arr(&g) {
                    let id = x.i("id");
                    let c = util::chip(&x.s("name").unwrap_or_default(), genres.borrow().contains(&id));
                    crate::ui::fit::button(c.upcast_ref());
                    let genres = genres.clone();
                    c.connect_toggled(move |c| {
                        let mut v = genres.borrow_mut();
                        v.retain(|i| *i != id);
                        if c.is_active() {
                            v.push(id);
                        }
                    });
                    gb.append(&c);
                }
            }
            if let Some(l) = r.1 {
                let mut list: Vec<Value> = json::arr(&l).to_vec();
                list.sort_by_key(|x| x.s("english_name").unwrap_or_default());
                let mut opts = vec![(String::new(), t("Any").to_string())];
                opts.extend(list.iter().map(|x| (x.s("iso_639_1").unwrap_or_default(), x.s("english_name").or_else(|| x.s("iso_639_1")).unwrap_or_default())));
                let lang2 = lang.clone();
                let dd = util::dropdown(&opts, &lang.borrow(), move |v| {
                    lang2.replace(v);
                });
                dd.set_enable_search(true);
                ls.append(&dd);
            }
            if let Some(p) = r.2 {
                let list = json::arr(&p);
                pt.set_visible(!list.is_empty());
                for x in list.iter().take(60) {
                    let id = x.i("id");
                    let c = util::chip(&x.s("name").unwrap_or_default(), providers.borrow().contains(&id));
                    let providers = providers.clone();
                    c.connect_toggled(move |c| {
                        let mut v = providers.borrow_mut();
                        v.retain(|i| *i != id);
                        if c.is_active() {
                            v.push(id);
                        }
                    });
                    pb.append(&c);
                }
            }
        });
    }
    // (Large text: under each other instead of broken words.)
    let buttons = adw::WrapBox::builder().child_spacing(12).line_spacing(8).justify(adw::JustifyMode::Fill).justify_last_line(true).build();
    let reset = util::button(t("Reset"), &["pill"]);
    let ok = util::button(t("Apply"), &["suggested-action", "pill"]);
    buttons.append(&reset);
    buttons.append(&ok);
    col.append(&buttons);
    let d = adw::Dialog::builder().title(t("Filters")).content_width(480).content_height(680).build();
    let tv_ = adw::ToolbarView::new();
    tv_.add_top_bar(&adw::HeaderBar::new());
    tv_.set_content(Some(&util::scroll(&col)));
    d.set_child(Some(&tv_));
    let apply = Rc::new(apply);
    {
        let (d, apply, current) = (d.clone(), apply.clone(), current.clone());
        reset.connect_clicked(move |_| {
            apply(current.iter().filter(|(k, _)| ["keywords", "studio", "network"].contains(&k.as_str())).cloned().collect());
            d.close();
        });
    }
    let d2 = d.clone();
    ok.connect_clicked(move |_| {
        let mut m: Vec<(String, String)> = current.clone();
        let set = |m: &mut Vec<(String, String)>, k: &str, v: Option<String>| {
            m.retain(|p| p.0 != k);
            if let Some(v) = v.filter(|v| !v.is_empty()) {
                m.push((k.into(), v));
            }
        };
        let s = sort.borrow().clone();
        set(&mut m, "sortBy", (s != "popularity.desc").then_some(s));
        set(&mut m, "genre", Some(genres.borrow().iter().map(|g| g.to_string()).collect::<Vec<_>>().join(",")));
        let (fy, ty) = (from.text().to_string(), to.text().to_string());
        set(&mut m, date_from, (fy.len() == 4 && fy.chars().all(|c| c.is_ascii_digit())).then(|| format!("{fy}-01-01")));
        set(&mut m, date_to, (ty.len() == 4 && ty.chars().all(|c| c.is_ascii_digit())).then(|| format!("{ty}-12-31")));
        set(&mut m, "language", Some(lang.borrow().clone()));
        let (a, b) = (rt_a.value().min(rt_b.value()) as i64, rt_a.value().max(rt_b.value()) as i64);
        set(&mut m, "withRuntimeGte", (a > 0).then(|| a.to_string()));
        set(&mut m, "withRuntimeLte", (b < 400).then(|| b.to_string()));
        let (a, b) = (ra.value().min(rb.value()), ra.value().max(rb.value()));
        set(&mut m, "voteAverageGte", (a > 0.0).then(|| format!("{a}")));
        set(&mut m, "voteAverageLte", (b < 10.0).then(|| format!("{b}")));
        set(&mut m, "voteCountGte", Some(votes.text().chars().filter(|c| c.is_ascii_digit()).collect()));
        let pv = providers.borrow().iter().map(|g| g.to_string()).collect::<Vec<_>>().join("|");
        set(&mut m, "watchRegion", (!pv.is_empty()).then(|| region.clone()));
        set(&mut m, "watchProviders", Some(pv));
        apply(m);
        d2.close();
    });
    util::present(&d);
}
