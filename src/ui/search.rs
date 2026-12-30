// SPDX-License-Identifier: GPL-3.0-only
//! Search (MainScreen.kt SearchTab): titles and people, keywords and studios, with shortcuts to
//! browse while nothing is typed. A TMDB or IMDb link typed or pasted here opens that title.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::api::{self, J};
use crate::i18n::t;
use crate::ui::browse::{self, Spec};
use crate::ui::util;
use crate::ui::window::Window;

fn shortcuts(win: &Window) -> gtk::Widget {
    let g = util::group(Some(t("Browse")));
    let items: [(&str, &str, Option<&str>, &str); 5] = [
        ("video-x-generic-symbolic", t("Movies"), Some(t("Popular movies, with filters")), "/discover/movies"),
        ("tv-symbolic", t("Series"), Some(t("Popular series, with filters")), "/discover/tv"),
        ("seerr-compass-symbolic", t("Trending"), None, "/discover/trending"),
        ("video-x-generic-symbolic", t("Upcoming movies"), None, "/discover/movies/upcoming"),
        ("tv-symbolic", t("Upcoming series"), None, "/discover/tv/upcoming"),
    ];
    for (icon, title, sub, path) in items {
        let w = win.clone();
        g.add(&util::nav_row(Some(icon), title, sub, move || browse::open(&w, Spec { title: title.into(), path: path.into(), params: vec![] })));
    }
    util::margins(&g, 8, 16, 104);
    util::scroll(&util::clamp(&g)).upcast()
}

pub fn view(win: &Window) -> gtk::Widget {
    let col = util::vbox(0);
    let entry = gtk::SearchEntry::builder().placeholder_text(t("Movies, series and people")).hexpand(true).build();
    entry.update_property(&[gtk::accessible::Property::Label(t("Search movies, series and people"))]);
    crate::ui::hint::fits(&entry);
    entry.set_search_delay(400);
    let top = util::vbox(4);
    util::margins(&top, 4, 16, 4);
    top.append(&entry);
    col.append(&util::clamp(&top));
    let kind = Rc::new(RefCell::new("all".to_string()));
    let results = util::vbox(0);
    results.set_vexpand(true);
    let run: Rc<dyn Fn()> = {
        let (w, entry, kind, results) = (win.clone(), entry.clone(), kind.clone(), results.clone());
        let gn = Rc::new(Cell::new(0u32));
        Rc::new(move || {
            while let Some(c) = results.first_child() {
                results.remove(&c);
                crate::ui::release::removed(&c);
            }
            let q = entry.text().trim().to_string();
            if q.is_empty() {
                results.append(&shortcuts(&w));
                return;
            }
            // A link to a title opens it.
            if let Some(link) = crate::data::links::parse(&q) {
                let _ = link;
                w.open_link(&q);
                return;
            }
            let k = kind.borrow().clone();
            if k == "all" {
                results.append(&browse::paged_grid("/search".into(), vec![("query".into(), q)], None));
                return;
            }
            let slot = util::Slot::new();
            results.append(slot.widget());
            gn.set(gn.get() + 1);
            let w = w.clone();
            let keyword = k == "keyword";
            util::load(
                &slot,
                move || {
                    let q = q.clone();
                    async move { api::get(if keyword { "/search/keyword" } else { "/search/company" }, &crate::q!["query" => q]).await }
                },
                move |v| {
                    let list = gtk::ListBox::new();
                    list.add_css_class("boxed-list");
                    list.set_selection_mode(gtk::SelectionMode::None);
                    let items = v.a("results");
                    for r in items {
                        let name = r.s("name").unwrap_or_default();
                        let id = r.i("id");
                        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&name)).activatable(true).build();
                        row.add_prefix(&util::row_tile(if keyword { "seerr-tag-symbolic" } else { "seerr-briefcase-symbolic" }));
                        let lead = util::line(&format!("#{id}"), &["mono", "dim-label", "caption"]);
                        row.add_prefix(&lead);
                        if let Some(c) = r.s("origin_country") {
                            row.add_suffix(&util::line(&c.to_uppercase(), &["ctrl-label"]));
                        }
                        let w = w.clone();
                        row.connect_activated(move |_| {
                            if keyword {
                                browse::open(&w, Spec { title: name.clone(), path: "/discover/movies".into(), params: vec![("keywords".into(), id.to_string())] });
                            } else {
                                browse::open(&w, Spec { title: name.clone(), path: format!("/discover/movies/studio/{id}"), params: vec![] });
                            }
                        });
                        list.append(&row);
                    }
                    let b = util::vbox(0);
                    if items.is_empty() {
                        b.append(&util::empty("system-search-symbolic", t("No matches")));
                    } else {
                        util::margins(&list, 8, 16, 104);
                        b.append(&list);
                    }
                    util::scroll(&util::clamp(&b)).upcast()
                },
            );
        })
    };
    let r = run.clone();
    let chips = util::radio_chips(&[("all", t("All")), ("keyword", t("Keywords")), ("company", t("Studios"))], "all", move |k| {
        kind.replace(k);
        r();
    });
    let chips = util::chip_row(&chips);
    crate::ui::room::only_with(win.widget(), &chips);
    col.append(&chips);
    let r = run.clone();
    entry.connect_search_changed(move |_| r());
    let r = run.clone();
    entry.connect_activate(move |_| r());
    run();
    crate::ui::fold::Fold::new(&col, &results).upcast()
}
