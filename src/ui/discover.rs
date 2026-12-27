// SPDX-License-Identifier: GPL-3.0-only
//! Discover (Discover.kt): the server's own sliders, in its order, with the hero card on top. The
//! page saved on the phone shows at once and the fresh one follows.

use std::rc::Rc;

use adw::prelude::*;
use serde_json::Value;

use crate::api::models::{MediaStatus, Tile, perm};
use crate::api::{self, J, json};
use crate::data::cache::{self, SavedRow};
use crate::data::{prefs, session};
use crate::i18n::{pf, t};
use crate::rt;
use crate::ui::browse::{self, Spec};
use crate::ui::window::Window;
use crate::ui::{requests, util};

pub struct Studio {
    pub id: i64,
    pub name: &'static str,
    pub logo: &'static str,
}

/// TMDB's size for studio and network logos (white duotone), as Seerr's web app uses.
const LOGO_SIZE: &str = "w780_filter(duotone,ffffff,bababa)";

pub const STUDIOS: [Studio; 11] = [
    Studio { id: 2, name: "Disney", logo: "/wdrCwmRnLFJhEoH8GSfymY85KHT.png" },
    Studio { id: 127928, name: "20th Century Studios", logo: "/h0rjX5vjW5r8yEnUBStFarjcLT4.png" },
    Studio { id: 34, name: "Sony Pictures", logo: "/GagSvqWlyPdkFHMfQ3pNq6ix9P.png" },
    Studio { id: 174, name: "Warner Bros. Pictures", logo: "/ky0xOc5OrhzkZ1N6KyUxacfQsCk.png" },
    Studio { id: 33, name: "Universal", logo: "/8lvHyhjr8oUKOOy2dKXoALWKdp0.png" },
    Studio { id: 4, name: "Paramount", logo: "/fycMZt242LVjagMByZOLUGbCvv3.png" },
    Studio { id: 3, name: "Pixar", logo: "/1TjvGVDMYsj6JBxOAkUHpPEwLf7.png" },
    Studio { id: 521, name: "Dreamworks", logo: "/kP7t6RwGz2AvvTkvnI1uteEwHet.png" },
    Studio { id: 420, name: "Marvel Studios", logo: "/hUzeosd33nzE5MCNsZxCGEKTXaQ.png" },
    Studio { id: 9993, name: "DC", logo: "/2Tc1P3Ac8M479naPp1kYT3izLS5.png" },
    Studio { id: 41077, name: "A24", logo: "/1ZXsGaFPgrgS6ZZGS37AqD5uU12.png" },
];

pub const NETWORKS: [Studio; 22] = [
    Studio { id: 213, name: "Netflix", logo: "/wwemzKWzjKYJFfCeiB57q3r4Bcm.png" },
    Studio { id: 2739, name: "Disney+", logo: "/gJ8VX6JSu3ciXHuC2dDGAo2lvwM.png" },
    Studio { id: 1024, name: "Prime Video", logo: "/ifhbNuuVnlwYy5oXA5VIb2YR8AZ.png" },
    Studio { id: 2552, name: "Apple TV+", logo: "/4KAy34EHvRM25Ih8wb82AuGU7zJ.png" },
    Studio { id: 453, name: "Hulu", logo: "/pqUTCleNUiTLAVlelGxUgWn1ELh.png" },
    Studio { id: 49, name: "HBO", logo: "/tuomPhY2UtuPTqqFnKMVHvSb724.png" },
    Studio { id: 4353, name: "Discovery+", logo: "/1D1bS3Dyw4ScYnFWTlBOvJXC3nb.png" },
    Studio { id: 2, name: "ABC", logo: "/ndAvF4JLsliGreX87jAc9GdjmJY.png" },
    Studio { id: 19, name: "FOX", logo: "/1DSpHrWyOORkL9N2QHX7Adt31mQ.png" },
    Studio { id: 359, name: "Cinemax", logo: "/6mSHSquNpfLgDdv6VnOOvC5Uz2h.png" },
    Studio { id: 174, name: "AMC", logo: "/pmvRmATOCaDykE6JrVoeYxlFHw3.png" },
    Studio { id: 67, name: "Showtime", logo: "/Allse9kbjiP6ExaQrnSpIhkurEi.png" },
    Studio { id: 318, name: "Starz", logo: "/8GJjw3HHsAJYwIWKIPBPfqMxlEa.png" },
    Studio { id: 71, name: "The CW", logo: "/ge9hzeaU7nMtQ4PjkFlc68dGAJ9.png" },
    Studio { id: 6, name: "NBC", logo: "/o3OedEP0f9mfZr33jz2BfXOUK5.png" },
    Studio { id: 16, name: "CBS", logo: "/nm8d7P7MJNiBLdgIzUK0gkuEA4r.png" },
    Studio { id: 4330, name: "Paramount+", logo: "/fi83B1oztoS47xxcemFdPMhIzK.png" },
    Studio { id: 4, name: "BBC One", logo: "/mVn7xESaTNmjBUyUtGNvDQd3CT1.png" },
    Studio { id: 56, name: "Cartoon Network", logo: "/c5OC6oVCg6QP4eqzW6XIq17CQjI.png" },
    Studio { id: 80, name: "Adult Swim", logo: "/9AKyspxVzywuaMuZ1Bvilu8sXly.png" },
    Studio { id: 13, name: "Nickelodeon", logo: "/ikZXxg6GnwpzqiZbRPhJGaZapqB.png" },
    Studio { id: 3353, name: "Peacock", logo: "/gIAcGTjKKr0KOHL5s4O36roJ8p7.png" },
];

/// One slider from the server's discover layout, already resolved to what it shows.
#[derive(Clone)]
enum Row {
    /// `keep`: false for rows about the account or library, never saved on the phone.
    Tiles { key: String, title: String, tiles: Vec<Tile>, more: Option<Spec>, keep: bool },
    Genres { key: String, title: String, tv: bool, genres: Vec<Value> },
    Logos { key: String, title: String, tv: bool },
    Requests { requests: Vec<Value> },
}

fn filter_available(tiles: Vec<Tile>, hide_available: bool) -> Vec<Tile> {
    let pubv = session::public();
    tiles
        .into_iter()
        .filter(|t| !(hide_available || pubv.b("hideAvailable")) || (t.status != MediaStatus::Available && t.status != MediaStatus::Partial))
        .filter(|t| !pubv.b("hideBlocklisted") || t.status != MediaStatus::Blocklisted)
        .collect()
}

fn today() -> String {
    gtk::glib::DateTime::now_local().ok().and_then(|d| d.format("%Y-%m-%d").ok()).map(|s| s.to_string()).unwrap_or_default()
}

async fn build_row(slider: Value, hide_available: bool, recent_ok: bool) -> anyhow::Result<Option<Row>> {
    let kind = slider.i("type");
    let id = slider.i("id");
    let title = slider.s("title");
    let data = slider.s("data").unwrap_or_default();
    let key = format!("s{id}");
    let region = data.split(',').next().unwrap_or("").to_string();
    let providers = data.split_once(',').map(|x| x.1.to_string()).unwrap_or_default();
    let tiles = |t_: String, path: String, params: Vec<(String, String)>| {
        let key = key.clone();
        async move {
            let (list, _) = browse::page_tiles(&path, &params, 1).await?;
            anyhow::Ok(Some(Row::Tiles { key, title: t_.clone(), tiles: filter_available(list, hide_available), more: Some(Spec { title: t_, path, params }), keep: true }))
        }
    };
    let p = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
    let or = |o: Option<String>, d: &str| o.unwrap_or_else(|| d.to_string());
    Ok(match kind {
        1 => {
            if !recent_ok {
                return Ok(None);
            }
            let media = api::get("/media", &crate::q!["filter" => "allavailable", "take" => 20, "sort" => "mediaAdded"]).await?;
            let pairs = media.a("results").iter().map(|m| (m.s("mediaType").unwrap_or_else(|| "movie".into()), m.i("tmdbId"))).collect();
            Some(Row::Tiles { key, title: t("Recently added").into(), tiles: cache::tiles_for(pairs).await, more: None, keep: false })
        }
        2 => Some(Row::Requests { requests: api::get("/request", &crate::q!["filter" => "all", "take" => 10, "sort" => "added"]).await?.a("results").to_vec() }),
        3 => match tiles(t("Your watchlist").into(), "/discover/watchlist".into(), vec![]).await? {
            Some(Row::Tiles { key, title, tiles, more, .. }) => Some(Row::Tiles { key, title, tiles, more, keep: false }),
            r => r,
        },
        4 => tiles(t("Trending").into(), "/discover/trending".into(), vec![]).await?,
        5 => tiles(t("Popular movies").into(), "/discover/movies".into(), vec![]).await?,
        6 => Some(Row::Genres { key, title: t("Movie genres").into(), tv: false, genres: json::arr(&api::get("/discover/genreslider/movie", &[]).await?).to_vec() }),
        7 => tiles(t("Upcoming movies").into(), "/discover/movies".into(), p("primaryReleaseDateGte", &today())).await?,
        8 => Some(Row::Logos { key, title: t("Studios").into(), tv: false }),
        9 => tiles(t("Popular series").into(), "/discover/tv".into(), vec![]).await?,
        10 => Some(Row::Genres { key, title: t("Series genres").into(), tv: true, genres: json::arr(&api::get("/discover/genreslider/tv", &[]).await?).to_vec() }),
        11 => tiles(t("Upcoming series").into(), "/discover/tv".into(), p("firstAirDateGte", &today())).await?,
        12 => Some(Row::Logos { key, title: t("Networks").into(), tv: true }),
        13 => tiles(or(title, t("Movies")), "/discover/movies".into(), p("keywords", &data)).await?,
        14 => tiles(or(title, t("Movies")), "/discover/movies".into(), p("genre", &data)).await?,
        15 => tiles(or(title, t("Series")), "/discover/tv".into(), p("keywords", &data)).await?,
        16 => tiles(or(title, t("Series")), "/discover/tv".into(), p("genre", &data)).await?,
        17 => tiles(or(title, t("Search")), "/search".into(), p("query", &data)).await?,
        18 => tiles(or(title, t("Studio")), format!("/discover/movies/studio/{data}"), vec![]).await?,
        19 => tiles(or(title, t("Network")), format!("/discover/tv/network/{data}"), vec![]).await?,
        20 => tiles(or(title, t("Streaming")), "/discover/movies".into(), vec![("watchRegion".into(), region), ("watchProviders".into(), providers)]).await?,
        21 => tiles(or(title, t("Streaming")), "/discover/tv".into(), vec![("watchRegion".into(), region), ("watchProviders".into(), providers)]).await?,
        _ => None,
    })
}

fn to_saved(rows: &[Row]) -> Vec<SavedRow> {
    rows.iter()
        .filter_map(|r| match r {
            Row::Tiles { key, title, tiles, more, keep: true } => Some(SavedRow { key: key.clone(), kind: "tiles".into(), title: title.clone(), tv: false, tiles: tiles.clone(), more_path: more.as_ref().map(|m| m.path.clone()), more_params: more.as_ref().map(|m| m.params.clone()).unwrap_or_default(), genres: vec![] }),
            Row::Genres { key, title, tv, genres } => Some(SavedRow { key: key.clone(), kind: "genres".into(), title: title.clone(), tv: *tv, tiles: vec![], more_path: None, more_params: vec![], genres: genres.clone() }),
            Row::Logos { key, title, tv } => Some(SavedRow { key: key.clone(), kind: "logos".into(), title: title.clone(), tv: *tv, tiles: vec![], more_path: None, more_params: vec![], genres: vec![] }),
            _ => None,
        })
        .collect()
}

fn from_saved(saved: Vec<SavedRow>) -> Vec<Row> {
    saved
        .into_iter()
        .filter_map(|r| match r.kind.as_str() {
            "tiles" => Some(Row::Tiles { key: r.key, more: r.more_path.map(|p| Spec { title: r.title.clone(), path: p, params: r.more_params }), title: r.title, tiles: r.tiles, keep: true }),
            "genres" => Some(Row::Genres { key: r.key, title: r.title, tv: r.tv, genres: r.genres }),
            "logos" => Some(Row::Logos { key: r.key, title: r.title, tv: r.tv }),
            _ => None,
        })
        .collect()
}

fn genre_row(win: &Window, title: &str, tv: bool, genres: &[Value]) -> Option<gtk::Widget> {
    if genres.is_empty() {
        return None;
    }
    let b = util::vbox(0);
    b.append(&util::section_header(title, None));
    let cards: Vec<gtk::Widget> = genres
        .iter()
        .map(|g| {
            let name = g.s("name").unwrap_or_default();
            let ov = gtk::Overlay::new();
            ov.add_css_class("genre-card");
            ov.set_overflow(gtk::Overflow::Hidden);
            ov.set_size_request(180, 96);
            let backdrop = g.a("backdrops").first().and_then(|v| v.as_str()).map(str::to_string);
            let pic = crate::ui::img::fill(session::tmdb(backdrop.as_deref(), "w780"), 96);
            ov.set_child(Some(&pic));
            let shade = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            shade.add_css_class("genre-shade");
            ov.add_overlay(&shade);
            let l = gtk::Label::new(Some(&name));
            l.add_css_class("title-4");
            l.add_css_class("on-image");
            ov.add_overlay(&l);
            let (w, gid) = (win.clone(), g.i("id"));
            util::clickable(&ov, move || browse::open(&w, Spec { title: name.clone(), path: if tv { "/discover/tv" } else { "/discover/movies" }.into(), params: vec![("genre".into(), gid.to_string())] }));
            ov.upcast()
        })
        .collect();
    b.append(&util::hrow(&cards, 10));
    Some(b.upcast())
}

fn logo_row(win: &Window, title: &str, tv: bool) -> gtk::Widget {
    let b = util::vbox(0);
    b.append(&util::section_header(title, None));
    let list: &[Studio] = if tv { &NETWORKS } else { &STUDIOS };
    let cards: Vec<gtk::Widget> = list
        .iter()
        .map(|s| {
            // The logos are white, so their tiles stay dark in light mode too.
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 0);
            bx.add_css_class("logo-card");
            bx.set_size_request(150, 80);
            let pic = gtk::Picture::new();
            pic.set_content_fit(gtk::ContentFit::Contain);
            pic.set_size_request(122, 52);
            pic.set_can_shrink(true);
            pic.set_alternative_text(Some(s.name));
            crate::ui::img::load_into(&pic, session::tmdb(Some(s.logo), LOGO_SIZE));
            // The name stands in until the logo is there, and when it can't be loaded.
            let name = gtk::Label::builder().label(s.name).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).justify(gtk::Justification::Center).css_classes(["logo-name"]).build();
            let nm = name.clone();
            pic.connect_paintable_notify(move |p| nm.set_visible(p.paintable().is_none()));
            name.set_visible(pic.paintable().is_none());
            let over = gtk::Overlay::builder().child(&pic).build();
            over.add_overlay(&name);
            bx.append(&over);
            let (w, id, name) = (win.clone(), s.id, s.name);
            util::clickable(&bx, move || browse::open(&w, Spec { title: name.into(), path: if tv { format!("/discover/tv/network/{id}") } else { format!("/discover/movies/studio/{id}") }, params: vec![] }));
            bx.upcast()
        })
        .collect();
    b.append(&util::hrow(&cards, 10));
    b.upcast()
}

fn request_row(win: &Window, reqs: &[Value]) -> Option<gtk::Widget> {
    if reqs.is_empty() {
        return None;
    }
    let b = util::vbox(0);
    let w = win.clone();
    b.append(&util::section_header(t("Recent requests"), Some(Rc::new(move || w.select_tab("requests")))));
    let cards: Vec<gtk::Widget> = reqs.iter().map(|r| requests::mini_card(win, r)).collect();
    b.append(&util::hrow(&cards, 12));
    Some(b.upcast())
}

/// CtrlHeroCard (Pulse, Tonal): no box, a strong mono label row over the big number and a mono line.
fn hero(win: &Window, n: i64, manager: bool) -> gtk::Widget {
    let card = util::vbox(14);
    card.add_css_class("hero-card");
    util::margins(&card, 6, 20, 6);
    let top = util::hbox(8);
    let l = util::line(&if manager { t("Waiting for approval") } else { t("Your requests") }.to_uppercase(), &["ctrl-label", "strong"]);
    l.set_hexpand(true);
    top.append(&l);
    top.append(&util::line(&session::app_title().to_uppercase(), &["ctrl-label", "strong"]));
    card.append(&top);
    card.append(&util::label(&n.to_string(), &["big-number"]));
    let line = if manager {
        pf(n, "{n} request to approve or decline", "{n} requests to approve or decline", &[("n", &n as &dyn std::fmt::Display)])
    } else {
        pf(n, "{n} request made from your account", "{n} requests made from your account", &[("n", &n as &dyn std::fmt::Display)])
    };
    card.append(&util::label(&line, &["mono", "hero-line"]));
    let w = win.clone();
    util::clickable(&card, move || w.select_tab("requests"));
    card.upcast()
}

pub fn view(win: &Window) -> gtk::Widget {
    let col = util::vbox(0);
    col.set_margin_bottom(104);
    let note = util::hbox(6);
    util::margins(&note, 4, 20, 4);
    let nl = util::label(t("Couldn't reach your server. This is the Discover page saved on your phone."), &["caption", "dim-label"]);
    nl.set_hexpand(true);
    note.append(&nl);
    let retry = util::button(t("Try again"), &["flat"]);
    note.append(&retry);
    note.set_visible(false);
    let hero_slot = util::vbox(0);
    let rows_box = util::vbox(0);
    col.append(&note);
    col.append(&hero_slot);
    col.append(&rows_box);
    let slot = util::Slot::new();
    let scroll = util::scroll(&util::clamp(&col));
    let draw = {
        let (w, rows_box) = (win.clone(), rows_box.clone());
        Rc::new(move |rows: &[Row]| {
            while let Some(c) = rows_box.first_child() {
                rows_box.remove(&c);
                crate::ui::release::removed(&c);
            }
            for r in rows {
                let wd = match r {
                    Row::Tiles { title, tiles, more, .. } => {
                        let more = more.clone().map(|m| {
                            let w = w.clone();
                            Rc::new(move || browse::open(&w, m.clone())) as Rc<dyn Fn()>
                        });
                        util::tile_row(title, tiles, more)
                    }
                    Row::Genres { title, tv, genres, .. } => genre_row(&w, title, *tv, genres),
                    Row::Logos { title, tv, .. } => Some(logo_row(&w, title, *tv)),
                    Row::Requests { requests } => request_row(&w, requests),
                };
                if let Some(wd) = wd {
                    rows_box.append(&wd);
                }
            }
        })
    };
    // The saved page first: it's there before the server has answered anything.
    let server = api::api().base();
    let saved = from_saved(cache::read_discover(&server));
    let has_saved = !saved.is_empty();
    if has_saved {
        draw(&saved);
        slot.set(&scroll);
    } else {
        slot.loading();
    }
    let me_load: Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(std::cell::RefCell::new(None));
    let load: Rc<dyn Fn()> = {
        let (slot, scroll, draw, note) = (slot.clone(), scroll.clone(), draw.clone(), note.clone());
        let me_load = me_load.clone();
        let showing = std::cell::Cell::new(has_saved);
        let showing = Rc::new(showing);
        Rc::new(move || {
            let hide = prefs::load().hide_available;
            let recent_ok = session::can_any(&[perm::MANAGE_REQUESTS, perm::RECENT_VIEW]);
            let (slot, scroll, draw, note, showing) = (slot.clone(), scroll.clone(), draw.clone(), note.clone(), showing.clone());
            let retry = me_load.borrow().clone();
            rt::spawn_local(async move {
                let server = api::api().base();
                let r = rt::run(async move {
                    let mut sliders: Vec<Value> = json::arr(&api::get("/settings/discover", &[]).await?).iter().filter(|s| s.bo("enabled", true)).cloned().collect();
                    sliders.sort_by_key(|s| s.i("order"));
                    let built = futures_util::future::join_all(sliders.into_iter().map(|s| build_row(s, hide, recent_ok))).await;
                    let rows: Vec<Row> = built.into_iter().filter_map(|r| r.ok().flatten()).collect();
                    cache::write_discover(&server, &to_saved(&rows));
                    anyhow::Ok(rows)
                })
                .await;
                match r {
                    Ok(rows) => {
                        note.set_visible(false);
                        draw(&rows);
                        slot.set(&scroll);
                        showing.set(true);
                    }
                    Err(e) if showing.get() => {
                        note.set_visible(true);
                        let _ = e;
                    }
                    Err(e) => slot.error(&util::err_text(&e), retry),
                }
            });
        })
    };
    // The hero card: requests waiting for approval for managers, your own requests otherwise.
    let load_hero: Rc<dyn Fn()> = {
        let (w, hero_slot) = (win.clone(), hero_slot.clone());
        Rc::new(move || {
            let (w, hero_slot) = (w.clone(), hero_slot.clone());
            rt::spawn_local(async move {
                let manager = session::can(&[perm::MANAGE_REQUESTS]);
                let uid = session::user_id();
                if !session::has_me() {
                    return;
                }
                let n = rt::run(async move {
                    if manager {
                        api::get("/request/count", &[]).await.map(|v| v.i("pending"))
                    } else {
                        api::get("/request", &crate::q!["take" => 1, "skip" => 0, "filter" => "all", "requestedBy" => uid]).await.map(|v| v.o("pageInfo").i("results"))
                    }
                })
                .await;
                while let Some(c) = hero_slot.first_child() {
                    hero_slot.remove(&c);
                    crate::ui::release::removed(&c);
                }
                if let Ok(n) = n {
                    hero_slot.append(&hero(&w, n, manager));
                }
            });
        })
    };
    me_load.replace(Some(load.clone()));
    // The closure holds itself through me_load: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&rows_box, { let c = me_load.clone(); move || drop(c.take()) });
    load();
    load_hero();
    win.add_refresher(load_hero.clone());
    {
        let (l, h) = (load.clone(), load_hero.clone());
        retry.connect_clicked(move |_| {
            l();
            h();
        });
    }
    let (l, h) = (load.clone(), load_hero.clone());
    crate::ui::pull::on_pull(&scroll, move || {
        l();
        h();
    });
    slot.widget().clone().upcast()
}
