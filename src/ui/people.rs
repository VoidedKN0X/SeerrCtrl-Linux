// SPDX-License-Identifier: GPL-3.0-only
//! A person with their films and series, and a collection that can be requested in one go
//! (People.kt).

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use adw::prelude::*;
use serde_json::{Value, json};

use crate::api::models::{MediaStatus, Tile, perm};
use crate::api::{self, J, json as js};
use crate::data::session;
use crate::i18n::{f, pf, t};
use crate::rt;
use crate::ui::window::Window;
use crate::ui::{img, util};

fn sorted_tiles(list: &[Value]) -> Vec<Tile> {
    let mut seen = HashSet::new();
    let mut v: Vec<&Value> = list.iter().filter(|x| seen.insert(format!("{}{}", x.s("mediaType").unwrap_or_default(), x.i("id")))).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.s("releaseDate").or_else(|| x.s("firstAirDate")).unwrap_or_default()));
    v.into_iter().filter_map(Tile::from).collect()
}

pub fn person(_win: &Window, id: i64) -> adw::NavigationPage {
    let slot = util::Slot::new();
    let (p, _) = util::page(t("Loading…"), slot.widget());
    let pg = p.clone();
    util::load(
        &slot,
        move || async move {
            let (p1, p2) = (format!("/person/{id}"), format!("/person/{id}/combined_credits"));
            let (a, b) = futures_util::join!(api::get(&p1, &[]), api::get(&p2, &[]));
            Ok((a?, b?))
        },
        move |(person, credits)| {
            pg.set_title(&person.s("name").unwrap_or_default());
            let cast = sorted_tiles(credits.a("cast"));
            let crew = sorted_tiles(credits.a("crew"));
            let col = util::vbox(12);
            util::margins(&col, 12, 16, 0);
            let head = util::hbox(14);
            head.append(&img::framed(session::tmdb(person.s("profilePath").as_deref(), "w342"), 110, 165, "avatar-default-symbolic", "poster"));
            let c = util::vbox(4);
            c.append(&util::heading(&person.s("name").unwrap_or_default(), "title-2"));
            if let Some(k) = person.s("knownForDepartment") {
                c.append(&util::label(&k, &["accent"]));
            }
            let born = js::pretty_date(person.s("birthday").as_deref());
            let died = js::pretty_date(person.s("deathday").as_deref());
            if let Some(b) = born {
                c.append(&util::label(&match person.s("placeOfBirth") {
                    Some(pl) => f("Born {a0} in {a1}", &[("a0", &b as &dyn std::fmt::Display), ("a1", &pl as &dyn std::fmt::Display)]),
                    None => f("Born {a0}", &[("a0", &b as &dyn std::fmt::Display)]),
                }, &["caption"]));
            }
            if let Some(d) = died {
                c.append(&util::label(&f("Died {a0}", &[("a0", &d as &dyn std::fmt::Display)]), &["caption"]));
            }
            let aka: Vec<String> = person.a("alsoKnownAs").iter().filter_map(|x| x.as_str().map(str::to_string)).take(3).collect();
            if !aka.is_empty() {
                c.append(&util::label(&f("Also known as {a0}", &[("a0", &aka.join(", ") as &dyn std::fmt::Display)]), &["caption", "dim-label"]));
            }
            head.append(&c);
            col.append(&head);
            if let Some(bio) = person.s("biography") {
                let l = util::label(&bio, &[]);
                l.set_lines(6);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                let open = Cell::new(false);
                let l2 = l.clone();
                util::clickable(&l, move || {
                    open.set(!open.get());
                    l2.set_lines(if open.get() { -1 } else { 6 });
                    l2.set_ellipsize(if open.get() { gtk::pango::EllipsizeMode::None } else { gtk::pango::EllipsizeMode::End });
                });
                col.append(&l);
            }
            let grid = util::poster_grid();
            let width = util::poster_width();
            let fill = {
                let grid = grid.clone();
                move |list: &[Tile]| {
                    grid.remove_all();
                    for tile in list {
                        grid.append(&util::poster_card(tile, width));
                    }
                }
            };
            if !cast.is_empty() && !crew.is_empty() {
                let (fc, cast2, crew2) = (Rc::new(fill.clone()), cast.clone(), crew.clone());
                let f2 = fc.clone();
                let chips = util::radio_chips(
                    &[("cast", &f("Appearances ({a0})", &[("a0", &cast.len() as &dyn std::fmt::Display)])), ("crew", &f("Crew ({a0})", &[("a0", &crew.len() as &dyn std::fmt::Display)]))],
                    "cast",
                    move |k| if k == "crew" { f2(&crew2) } else { fc(&cast2) },
                );
                // (Large text: under each other instead of a page wider than the screen.)
                let row = adw::WrapBox::builder().child_spacing(8).line_spacing(8).build();
                for ch in chips {
                    row.append(&ch);
                }
                col.append(&row);
            }
            fill(if cast.is_empty() { &crew } else { &cast });
            col.append(&grid);
            util::scroll(&util::clamp(&col)).upcast()
        },
    );
    p
}

pub fn collection(_win: &Window, id: i64) -> adw::NavigationPage {
    let slot = util::Slot::new();
    let (p, _) = util::page(t("Loading…"), slot.widget());
    let reload: Rc<std::cell::RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(std::cell::RefCell::new(None));
    let (pg, rl) = (p.clone(), reload.clone());
    let r = util::load(&slot, move || async move { api::get(&format!("/collection/{id}"), &[]).await }, move |c| {
        pg.set_title(&c.s("name").unwrap_or_default());
        let reload = rl.borrow().clone().unwrap_or_else(|| Rc::new(|_| {}));
        let mut parts: Vec<Value> = c.a("parts").to_vec();
        parts.sort_by_key(|p| p.s("releaseDate").unwrap_or_else(|| "9999".into()));
        let tiles: Vec<Tile> = parts.iter().filter_map(|p| {
            let mut p = p.clone();
            p["mediaType"] = json!("movie");
            Tile::from(&p)
        }).collect();
        let missing: Vec<Tile> = tiles.iter().filter(|t| matches!(t.status, MediaStatus::Unknown | MediaStatus::Deleted)).cloned().collect();
        let missing4k: Vec<Tile> = tiles.iter().filter(|t| matches!(t.status4k, MediaStatus::Unknown | MediaStatus::Deleted)).cloned().collect();
        let col = util::vbox(10);
        col.append(&img::fill(session::tmdb(c.s("backdropPath").as_deref(), "w1280"), 200));
        let inner = util::vbox(8);
        util::margins(&inner, 0, 16, 0);
        inner.append(&util::heading(&c.s("name").unwrap_or_default(), "title-2"));
        inner.append(&util::label(&pf(tiles.len() as i64, "{n} movie", "{n} movies", &[("n", &tiles.len() as &dyn std::fmt::Display)]), &["dim-label"]));
        if let Some(o) = c.s("overview") {
            inner.append(&util::label(&o, &[]));
        }
        let btns = util::hbox(8);
        let ask = |list: Vec<Tile>, four_k: bool, reload: Rc<dyn Fn(bool)>| {
            let n = list.len() as i64;
            let title = if four_k { pf(n, "Request {n} movie in 4K?", "Request {n} movies in 4K?", &[("n", &n as &dyn std::fmt::Display)]) } else { pf(n, "Request {n} movie?", "Request {n} movies?", &[("n", &n as &dyn std::fmt::Display)]) };
            let body = list.iter().map(|t| format!("• {}{}", t.title, t.year.as_ref().map(|y| format!(" ({y})")).unwrap_or_default())).collect::<Vec<_>>().join("\n");
            let done = pf(n, "Requested {n} movie", "Requested {n} movies", &[("n", &n as &dyn std::fmt::Display)]);
            util::confirm(&title, Some(&body), t("Request"), false, move || {
                let ids: Vec<i64> = list.iter().map(|t| t.id).collect();
                let reload = reload.clone();
                util::act(Some(done.clone()), async move {
                    let total = ids.len();
                    let mut failed = 0;
                    for id in ids {
                        if api::post("/request", json!({"mediaType": "movie", "mediaId": id, "is4k": four_k})).await.is_err() {
                            failed += 1;
                        }
                    }
                    if failed > 0 {
                        anyhow::bail!(f("{a0} of {a1} requests failed", &[("a0", &failed as &dyn std::fmt::Display), ("a1", &total as &dyn std::fmt::Display)]));
                    }
                    Ok(())
                }, move |_| reload(true));
            });
        };
        let ask = Rc::new(ask);
        if !missing.is_empty() && session::can_any(&[perm::REQUEST, perm::REQUEST_MOVIE]) {
            let b = util::icon_text_button("list-add-symbolic", &f("Request {a0}", &[("a0", &missing.len() as &dyn std::fmt::Display)]), &["suggested-action"]);
            let (a, m, r) = (ask.clone(), missing.clone(), reload.clone());
            b.connect_clicked(move |_| a(m.clone(), false, r.clone()));
            btns.append(&b);
        }
        if session::movie4k() && !missing4k.is_empty() && session::can_any(&[perm::REQUEST_4K, perm::REQUEST_4K_MOVIE]) {
            let b = util::button(t("Request in 4K"), &[]);
            let (a, m, r) = (ask.clone(), missing4k.clone(), reload.clone());
            b.connect_clicked(move |_| a(m.clone(), true, r.clone()));
            btns.append(&b);
        }
        if session::can(&[perm::MANAGE_BLOCKLIST]) {
            let b = util::icon_button("action-unavailable-symbolic", t("Add to blocklist"));
            b.remove_css_class("flat");
            let r = reload.clone();
            b.connect_clicked(move |_| {
                let r = r.clone();
                util::act(Some(t("Collection blocklisted").into()), async move { api::post0(&format!("/blocklist/collection/{id}")).await }, move |_| r(true));
            });
            btns.append(&b);
        }
        inner.append(&btns);
        col.append(&inner);
        let grid = util::poster_grid();
        let w = util::poster_width();
        for tile in &tiles {
            grid.append(&util::poster_card(tile, w));
        }
        col.append(&grid);
        util::scroll(&util::clamp(&col)).upcast()
    });
    reload.replace(Some(r));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = reload.clone(); move || drop(c.take()) });
    let _ = rt::rt;
    p
}
