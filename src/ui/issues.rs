// SPDX-License-Identifier: GPL-3.0-only
//! Issues (Issues.kt): the list with filters, and one issue with its comments. Managers (and the
//! reporter) can resolve, reopen or delete it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use serde_json::{Value, json};

use crate::api::models::{issue_type_name, perm};
use crate::api::{self, J, json as js};
use crate::data::{cache, session};
use crate::i18n::{f, pf, t};
use crate::rt;
use crate::ui::window::Window;
use crate::ui::{img, util};

fn where_(i: &Value) -> Option<String> {
    let (s, e) = (i.i("problemSeason"), i.i("problemEpisode"));
    if s > 0 && e > 0 {
        Some(f("Season {a0}, episode {a1}", &[("a0", &s as &dyn std::fmt::Display), ("a1", &e as &dyn std::fmt::Display)]))
    } else if s > 0 {
        Some(f("Season {a0}", &[("a0", &s as &dyn std::fmt::Display)]))
    } else {
        None
    }
}

/// Title and poster of the issue's title, filled in when they arrive.
fn fill_media(i: &Value, title: gtk::Label, poster: gtk::Box, w: i32, h: i32) {
    let m = i.o("media");
    let kind = m.s("mediaType").unwrap_or_else(|| "movie".into());
    let id = m.i("tmdbId");
    rt::spawn_local(async move {
        if let Ok(d) = rt::run(async move { cache::media(&kind, id).await }).await {
            title.set_text(&d.s("title").or_else(|| d.s("name")).unwrap_or_default());
            while let Some(c) = poster.first_child() {
                poster.remove(&c);
                crate::ui::release::removed(&c);
            }
            poster.append(&img::framed(session::tmdb(d.s("posterPath").as_deref(), "w185"), w, h, "video-x-generic-symbolic", "poster"));
        }
    });
}

fn issue_card(win: &Window, i: &Value) -> gtk::Widget {
    let open = i.i("status") == 1;
    let b = util::hbox(12);
    b.add_css_class("card");
    b.add_css_class("padded-card");
    let poster = util::vbox(0);
    poster.append(&img::framed(None, 64, 96, "video-x-generic-symbolic", "poster"));
    b.append(&poster);
    let col = util::vbox(4);
    col.set_hexpand(true);
    let title = util::line("…", &["heading"]);
    col.append(&title);
    let pills = util::hbox(12);
    pills.append(&util::pill(issue_type_name(i.i("issueType")), "st-muted"));
    pills.append(&util::pill(if open { t("Open") } else { t("Resolved") }, if open { "st-open" } else { "st-inactive" }));
    col.append(&pills);
    if let Some(w) = where_(i) {
        col.append(&util::label(&w, &["caption"]));
    }
    if let Some(m) = i.a("comments").first().and_then(|c| c.s("message")) {
        let l = util::label(&m, &["caption"]);
        l.set_lines(2);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        col.append(&l);
    }
    let n = i.a("comments").len() as i64;
    let who = i.o("createdBy").s("displayName").unwrap_or_else(|| t("Someone").into());
    let when = js::time_ago(i.s("createdAt").as_deref()).unwrap_or_default();
    col.append(&util::label(&pf(n, "{who} · {when} · {n} comment", "{who} · {when} · {n} comments", &[("n", &n as &dyn std::fmt::Display), ("who", &who as &dyn std::fmt::Display), ("when", &when as &dyn std::fmt::Display)]), &["caption", "dim-label"]));
    b.append(&col);
    fill_media(i, title, poster, 64, 96);
    let (w, id) = (win.clone(), i.i("id"));
    util::clickable(&b, move || w.open_route(&format!("issue/{id}")));
    b.upcast()
}

pub fn view(win: &Window) -> gtk::Widget {
    let filter = Rc::new(RefCell::new("open".to_string()));
    let sort = Rc::new(RefCell::new("added".to_string()));
    let col = util::vbox(0);
    let list = util::vbox(10);
    util::margins(&list, 10, 16, 104);
    let scroll = util::scroll(&util::clamp(&list));
    let items: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(vec![]));
    let total = Rc::new(Cell::new(-1i64));
    let loading = Rc::new(Cell::new(false));
    let gn = Rc::new(Cell::new(0u32));
    let more: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let load_more: Rc<dyn Fn()> = {
        let (w, filter, sort, list, items, total, loading, gn, more) = (win.clone(), filter.clone(), sort.clone(), list.clone(), items.clone(), total.clone(), loading.clone(), gn.clone(), more.clone());
        Rc::new(move || {
            if loading.get() || (total.get() >= 0 && items.borrow().len() as i64 >= total.get()) {
                return;
            }
            loading.set(true);
            let spin = util::spinner();
            list.append(&spin);
            let q = crate::q!["take" => 20, "skip" => items.borrow().len(), "filter" => filter.borrow(), "sort" => sort.borrow()];
            let (w, list, items, total, loading, g, gn, filter, more) = (w.clone(), list.clone(), items.clone(), total.clone(), loading.clone(), gn.get(), gn.clone(), filter.clone(), more.clone());
            rt::spawn_local(async move {
                let r = rt::run(async move { api::get("/issue", &q).await }).await;
                if gn.get() != g {
                    return;
                }
                loading.set(false);
                list.remove(&spin);
                match r {
                    Ok(j) => {
                        for x in j.a("results") {
                            if !items.borrow().iter().any(|i| i.i("id") == x.i("id")) {
                                items.borrow_mut().push(x.clone());
                                list.append(&issue_card(&w, x));
                            }
                        }
                        total.set(j.o("pageInfo").io("results").unwrap_or(items.borrow().len() as i64));
                        if items.borrow().is_empty() {
                            list.append(&util::empty("object-select-symbolic", if filter.borrow().as_str() == "open" { t("No open issues") } else { t("No issues") }));
                        }
                    }
                    Err(e) if items.borrow().is_empty() => list.append(&util::error_box(&util::err_text(&e), more.borrow().clone())),
                    Err(e) => util::toast(&util::err_text(&e)),
                }
            });
        })
    };
    more.replace(Some(load_more.clone()));
    // The closure holds itself through more: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&list, { let c = more.clone(); move || drop(c.take()) });
    let reset: Rc<dyn Fn()> = {
        let (list, items, total, loading, gn, lm) = (list.clone(), items.clone(), total.clone(), loading.clone(), gn.clone(), load_more.clone());
        Rc::new(move || {
            gn.set(gn.get() + 1);
            items.borrow_mut().clear();
            total.set(-1);
            loading.set(false);
            while let Some(c) = list.first_child() {
                list.remove(&c);
                crate::ui::release::removed(&c);
            }
            lm();
        })
    };
    let (r, f2) = (reset.clone(), filter.clone());
    let mut chips = util::radio_chips(&[("open", t("Open")), ("resolved", t("Resolved")), ("all", t("All"))], "open", move |k| {
        f2.replace(k);
        r();
    });
    let changed = util::chip(t("Recently changed"), false);
    let (r, s2) = (reset.clone(), sort.clone());
    changed.connect_toggled(move |c| {
        s2.replace(if c.is_active() { "modified".into() } else { "added".into() });
        r();
    });
    chips.push(changed.upcast());
    col.append(&util::chip_row(&chips));
    let lm = load_more.clone();
    util::on_near_end(&scroll, move || lm());
    let r = reset.clone();
    crate::ui::pull::on_pull(&scroll, move || r());
    load_more();
    crate::ui::fold::Fold::new(&col, &scroll).upcast()
}

pub fn issue_page(win: &Window, id: i64) -> adw::NavigationPage {
    let slot = util::Slot::new();
    let outer = util::vbox(0);
    outer.append(slot.widget());
    // The comment box at the bottom.
    let bar = util::hbox(8);
    bar.add_css_class("comment-bar");
    util::margins(&bar, 8, 12, 8);
    let entry = gtk::Entry::builder().placeholder_text(t("Add a comment")).hexpand(true).build();
    crate::ui::hint::fits(&entry);
    let send = gtk::Button::from_icon_name("mail-send-symbolic");
    send.set_tooltip_text(Some(t("Send")));
    send.add_css_class("suggested-action");
    send.add_css_class("circular");
    send.set_sensitive(false);
    bar.append(&entry);
    bar.append(&send);
    bar.set_visible(false);
    outer.append(&bar);
    let (p, header) = util::page(&f("Issue #{a0}", &[("a0", &id as &dyn std::fmt::Display)]), &outer);
    let del = util::icon_button("user-trash-symbolic", t("Delete issue"));
    del.set_visible(false);
    header.pack_end(&del);
    let reload: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let (w, rl, b2, d2) = (win.clone(), reload.clone(), bar.clone(), del.clone());
    let r = util::load(&slot, move || async move { api::get(&format!("/issue/{id}"), &[]).await }, move |i| {
        b2.set_visible(true);
        let mine = i.o("createdBy").i("id") == session::user_id();
        let can_manage = session::can(&[perm::MANAGE_ISSUES]) || mine;
        d2.set_visible(can_manage);
        let page = render_issue(&w, &i, can_manage, rl.borrow().clone().unwrap_or_else(|| Rc::new(|_| {})));
        // (Or the comment box lies below the window's edge with the keyboard open.)
        crate::ui::room::gives(w.widget(), &page);
        page.upcast()
    });
    reload.replace(Some(r.clone()));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&entry, { let c = reload.clone(); move || drop(c.take()) });
    let s2 = send.clone();
    entry.connect_changed(move |e| s2.set_sensitive(!e.text().trim().is_empty()));
    let post: Rc<dyn Fn()> = {
        let (entry, r) = (entry.clone(), r.clone());
        Rc::new(move || {
            let sent = entry.text();
            let msg = sent.trim().to_string();
            if msg.is_empty() {
                return;
            }
            let (entry, r) = (entry.clone(), r.clone());
            util::act(None, async move { api::post(&format!("/issue/{id}/comment"), json!({"message": msg})).await }, move |_| {
                // What was typed while Seerr answered stays.
                if entry.text() == sent {
                    entry.set_text("");
                }
                r(true);
            });
        })
    };
    let p2 = post.clone();
    send.connect_clicked(move |_| p2());
    entry.connect_activate(move |_| post());
    let w = win.clone();
    del.connect_clicked(move |_| {
        let w = w.clone();
        util::confirm(t("Delete this issue?"), None, t("Delete"), true, move || {
            let w = w.clone();
            util::act(Some(t("Issue deleted").into()), async move { api::delete(&format!("/issue/{id}"), &[]).await }, move |_| w.pop());
        });
    });
    p
}

fn render_issue(win: &Window, i: &Value, can_manage: bool, reload: Rc<dyn Fn(bool)>) -> gtk::ScrolledWindow {
    let id = i.i("id");
    let col = util::vbox(12);
    util::margins(&col, 16, 16, 24);
    let open = i.i("status") == 1;
    let head = util::hbox(12);
    let poster = util::vbox(0);
    poster.append(&img::framed(None, 80, 120, "video-x-generic-symbolic", "poster"));
    head.append(&poster);
    let c = util::vbox(6);
    let title = util::label("…", &["title-3"]);
    c.append(&title);
    let pills = util::hbox(10);
    pills.append(&util::pill(&f("{a0} issue", &[("a0", &issue_type_name(i.i("issueType")) as &dyn std::fmt::Display)]), "st-muted"));
    pills.append(&util::pill(if open { t("Open") } else { t("Resolved") }, if open { "st-pending" } else { "st-available" }));
    c.append(&pills);
    if let Some(w) = where_(i) {
        c.append(&util::label(&w, &[]));
    }
    c.append(&util::label(&f("Reported by {a0} · {a1}", &[("a0", &i.o("createdBy").s("displayName").unwrap_or_else(|| "?".into()) as &dyn std::fmt::Display), ("a1", &js::pretty_datetime(i.s("createdAt").as_deref()).unwrap_or_default() as &dyn std::fmt::Display)]), &["caption", "dim-label"]));
    head.append(&c);
    fill_media(i, title, poster, 80, 120);
    let m = i.o("media");
    let (w, kind, tmdb) = (win.clone(), m.s("mediaType").unwrap_or_else(|| "movie".into()), m.i("tmdbId"));
    util::clickable(&head, move || w.open_media(&kind, tmdb));
    col.append(&head);
    if can_manage {
        let b = if open { util::icon_text_button("object-select-symbolic", t("Resolve"), &["suggested-action"]) } else { util::icon_text_button("edit-undo-symbolic", t("Reopen"), &[]) };
        b.set_halign(gtk::Align::Start);
        let r = reload.clone();
        b.connect_clicked(move |_| {
            let r = r.clone();
            if open {
                util::act(Some(t("Marked as resolved").into()), async move { api::post0(&format!("/issue/{id}/resolved")).await }, move |_| r(true));
            } else {
                util::act(Some(t("Reopened").into()), async move { api::post0(&format!("/issue/{id}/open")).await }, move |_| r(true));
            }
        });
        col.append(&b);
    }
    for c in i.a("comments") {
        col.append(&comment(c, reload.clone()));
    }
    util::scroll(&util::clamp(&col))
}

fn comment(c: &Value, reload: Rc<dyn Fn(bool)>) -> gtk::Widget {
    let user = c.o("user");
    let mine = user.i("id") == session::user_id();
    let name = user.s("displayName").unwrap_or_else(|| t("Someone").into());
    let row = util::hbox(10);
    let av = img::avatar(session::avatar(user.s("avatar").as_deref()), &name, 36);
    av.set_valign(gtk::Align::Start);
    row.append(&av);
    let card = util::vbox(4);
    card.add_css_class("card");
    card.add_css_class("padded-card");
    card.set_hexpand(true);
    let top = util::hbox(6);
    let n = util::line(&name, &["heading"]);
    n.set_hexpand(true);
    top.append(&n);
    top.append(&util::line(&js::time_ago(c.s("createdAt").as_deref()).unwrap_or_default(), &["caption", "dim-label"]));
    let cid = c.i("id");
    let msg = c.s("message").unwrap_or_default();
    if mine || session::can(&[perm::MANAGE_ISSUES]) {
        let menu = gtk::gio::Menu::new();
        let group = gtk::gio::SimpleActionGroup::new();
        if mine {
            menu.append(Some(t("Edit")), Some("c.edit"));
            let a = gtk::gio::SimpleAction::new("edit", None);
            let (msg, r) = (msg.clone(), reload.clone());
            a.connect_activate(move |_, _| {
                let text = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).height_request(90).build();
                text.add_css_class("text-area");
                text.buffer().set_text(&msg);
                let col = util::vbox(10);
                util::follows_cursor(&text);
                col.append(&text);
                let (d, save) = util::save_sheet(t("Edit comment"), &col);
                let (r, d2) = (r.clone(), d.clone());
                save.connect_clicked(move |_| {
                    let b = text.buffer();
                    let m = b.text(&b.start_iter(), &b.end_iter(), false).trim().to_string();
                    let r = r.clone();
                    util::save_in(&d2, &col, None, async move { api::put(&format!("/issueComment/{cid}"), json!({"message": m})).await }, move |_| r(true));
                });
                util::present(&d);
            });
            group.add_action(&a);
        }
        menu.append(Some(t("Delete")), Some("c.delete"));
        let a = gtk::gio::SimpleAction::new("delete", None);
        let r = reload.clone();
        a.connect_activate(move |_, _| {
            let r = r.clone();
            util::act(Some(t("Comment deleted").into()), async move { api::delete(&format!("/issueComment/{cid}"), &[]).await }, move |_| r(true));
        });
        group.add_action(&a);
        let mb = gtk::MenuButton::builder().icon_name("view-more-symbolic").menu_model(&menu).css_classes(["flat"]).tooltip_text(t("More")).build();
        mb.insert_action_group("c", Some(&group));
        // Actions aren't widgets: their closures go with the menu (release.rs).
        crate::ui::release::on_close(&mb, { let m2 = mb.downgrade(); move || if let Some(m) = m2.upgrade() { m.insert_action_group("c", None::<&gtk::gio::ActionGroup>) } });
        top.append(&mb);
    }
    card.append(&top);
    let l = util::label(&msg, &[]);
    l.set_selectable(true);
    card.append(&l);
    row.append(&card);
    row.upcast()
}
