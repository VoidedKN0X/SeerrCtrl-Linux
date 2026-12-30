// SPDX-License-Identifier: GPL-3.0-only
//! Requests (Requests.kt): everyone's for managers, your own otherwise, with filters. Swipe a
//! pending request right to approve, left to decline, or select several and decide them together.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use serde_json::Value;

use crate::api::models::{MediaStatus, RequestStatus, perm};
use crate::api::{self, J, json};
use crate::data::{cache, session};
use crate::i18n::{f, pf, t};
use crate::rt;
use crate::ui::window::Window;
use crate::ui::{img, media, util};

fn filters() -> Vec<(&'static str, &'static str)> {
    vec![
        ("all", t("All")), ("pending", t("Pending")), ("approved", t("Approved")), ("processing", t("Processing")),
        ("available", t("Available")), ("unavailable", t("Unavailable")), ("failed", t("Failed")), ("deleted", t("Deleted")), ("completed", t("Completed")),
    ]
}

/// Fills `title`/`sub`/`poster` from the title's details (shared cache) when they arrive.
fn media_details(r: &Value, then: impl FnOnce(Value) + 'static) {
    let m = r.o("media");
    let kind = m.s("mediaType").or_else(|| r.s("type")).unwrap_or_else(|| "movie".into());
    let id = m.i("tmdbId");
    if let Some(d) = cache::peek(&kind, id) {
        then(d);
        return;
    }
    rt::spawn_local(async move {
        if let Ok(d) = rt::run(async move { cache::media(&kind, id).await }).await {
            then(d);
        }
    });
}

/// Approves or declines one after the other (Seerr has no call for several); returns how many worked.
pub async fn decide(ids: Vec<i64>, approve: bool) -> usize {
    let mut ok = 0;
    for id in ids {
        if api::post0(&format!("/request/{id}/{}", if approve { "approve" } else { "decline" })).await.is_ok() {
            ok += 1;
        }
    }
    ok
}

fn kind_of(r: &Value) -> String {
    r.o("media").s("mediaType").or_else(|| r.s("type")).unwrap_or_else(|| "movie".into())
}

/// One request with its poster, status, who asked, and what you may do with it.
pub fn card(win: &Window, r: &Value, changed: Rc<dyn Fn()>) -> gtk::Widget {
    let s_me = session::user_id();
    let m = r.o("media");
    let kind = kind_of(r);
    let tmdb = m.i("tmdbId");
    let status = RequestStatus::of(r.i("status"));
    let is4k = r.b("is4k");
    let avail = MediaStatus::of(m.io(if is4k { "status4k" } else { "status" }));
    let by = r.o("requestedBy").clone();
    let mine = by.i("id") == s_me;
    let manage = session::can(&[perm::MANAGE_REQUESTS]);
    let outer = util::vbox(8);
    outer.add_css_class("card");
    outer.add_css_class("request-card");
    let row = util::hbox(12);
    util::margins(&row, 14, 14, 0);
    let poster_slot = util::vbox(0);
    poster_slot.append(&img::framed(None, 76, 114, "video-x-generic-symbolic", "poster"));
    row.append(&poster_slot);
    let info = util::vbox(4);
    info.set_hexpand(true);
    let title = util::label(t("Loading…"), &["heading"]);
    title.set_lines(2);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    info.append(&title);
    let sub = util::line(if kind == "tv" { t("Series") } else { t("Movie") }, &["caption", "dim-label", "mono"]);
    info.append(&sub);
    let pills = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(12).row_spacing(4).max_children_per_line(4).build();
    if is4k {
        pills.append(&util::pill("4K", "st-4k"));
    }
    pills.append(&util::pill(status.label(), status.css()));
    if matches!(status, RequestStatus::Approved | RequestStatus::Completed) {
        if let Some(p) = util::media_pill(avail, false) {
            pills.append(&p);
        }
    }
    info.append(&pills);
    let mut seasons: Vec<i64> = r.a("seasons").iter().map(|s| s.i("seasonNumber")).collect();
    seasons.sort();
    if kind == "tv" && !seasons.is_empty() {
        let l = util::label(&f("Seasons {a0}", &[("a0", &seasons.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ") as &dyn std::fmt::Display)]), &["caption"]);
        l.set_lines(2);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        info.append(&l);
    }
    let who = util::hbox(6);
    let name = by.s("displayName").unwrap_or_else(|| t("Someone").into());
    who.append(&img::avatar(session::avatar(by.s("avatar").as_deref()), &name, 20));
    let wl = util::line(&f("{a0} · {a1}", &[("a0", &name as &dyn std::fmt::Display), ("a1", &json::time_ago(r.s("createdAt").as_deref()).unwrap_or_default() as &dyn std::fmt::Display)]), &["caption"]);
    who.append(&wl);
    {
        let (w, uid) = (win.clone(), by.i("id"));
        util::clickable(&who, move || w.open_route(&format!("user/{uid}")));
    }
    info.append(&who);
    if status != RequestStatus::Pending {
        if let Some(mb) = r.get("modifiedBy").filter(|v| v.is_object()) {
            let args = [("a0", &mb.s("displayName").unwrap_or_else(|| "?".into()) as &dyn std::fmt::Display), ("a1", &json::time_ago(r.s("updatedAt").as_deref()).unwrap_or_default() as &dyn std::fmt::Display)];
            info.append(&util::label(&if status == RequestStatus::Declined { f("Declined by {a0} · {a1}", &args) } else { f("Approved by {a0} · {a1}", &args) }, &["caption", "dim-label"]));
        }
    }
    row.append(&info);
    outer.append(&row);
    let details: Rc<RefCell<Option<Value>>> = Rc::new(RefCell::new(None));
    {
        let (title, sub, poster_slot, details, kind) = (title.clone(), sub.clone(), poster_slot.clone(), details.clone(), kind.clone());
        media_details(r, move |d| {
            title.set_text(&d.s("title").or_else(|| d.s("name")).unwrap_or_default());
            let y = json::year(d.s("releaseDate").or_else(|| d.s("firstAirDate")).as_deref());
            sub.set_text(&[y, Some(if kind == "tv" { t("Series").to_string() } else { t("Movie").to_string() })].into_iter().flatten().collect::<Vec<_>>().join(" · "));
            while let Some(c) = poster_slot.first_child() {
                poster_slot.remove(&c);
                crate::ui::release::removed(&c);
            }
            poster_slot.append(&img::framed(session::tmdb(d.s("posterPath").as_deref(), "w185"), 76, 114, "video-x-generic-symbolic", "poster"));
            details.replace(Some(d));
        });
    }
    let can_edit = status == RequestStatus::Pending && (manage || mine);
    let can_delete = manage || (mine && status == RequestStatus::Pending);
    if (manage && matches!(status, RequestStatus::Pending | RequestStatus::Failed)) || can_edit || can_delete {
        let btns = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(8).max_children_per_line(4).build();
        util::margins(&btns, 0, 14, 14);
        let id = r.i("id");
        if manage && status == RequestStatus::Pending {
            let a = util::icon_text_button("object-select-symbolic", t("Approve"), &["suggested-action"]);
            let c = changed.clone();
            a.connect_clicked(move |_| {
                let c = c.clone();
                util::act(Some(t("Approved").into()), async move { api::post0(&format!("/request/{id}/approve")).await }, move |_| c());
            });
            btns.append(&a);
            let d = util::icon_text_button("window-close-symbolic", t("Decline"), &[]);
            let c = changed.clone();
            d.connect_clicked(move |_| {
                let c = c.clone();
                util::act(Some(t("Declined").into()), async move { api::post0(&format!("/request/{id}/decline")).await }, move |_| c());
            });
            btns.append(&d);
        }
        if manage && status == RequestStatus::Failed {
            let b = util::icon_text_button("view-refresh-symbolic", t("Retry"), &["suggested-action"]);
            let c = changed.clone();
            b.connect_clicked(move |_| {
                let c = c.clone();
                util::act(Some(t("Retrying").into()), async move { api::post0(&format!("/request/{id}/retry")).await }, move |_| c());
            });
            btns.append(&b);
        }
        if can_edit {
            let b = util::icon_text_button("document-edit-symbolic", t("Edit"), &[]);
            let (w, d, r2, c, kind) = (win.clone(), details.clone(), r.clone(), changed.clone(), kind.clone());
            b.connect_clicked(move |_| {
                if let Some(det) = d.borrow().clone() {
                    let c = c.clone();
                    media::request_dialog(&w, &kind, &det, r2.b("is4k"), Some(r2.clone()), Rc::new(move || c()));
                }
            });
            btns.append(&b);
        }
        if can_delete {
            let label = if mine && status == RequestStatus::Pending && !manage { t("Cancel request") } else { t("Delete") };
            let b = util::icon_text_button("user-trash-symbolic", label, &["flat"]);
            let (c, kind2) = (changed.clone(), kind.clone());
            b.connect_clicked(move |_| {
                let (c, kind2) = (c.clone(), kind2.clone());
                let d = util::confirm(t("Delete this request?"), Some(t("The request is removed from Seerr. Anything already downloaded stays.")), t("Delete"), true, move || {
                    let (c, kind2) = (c.clone(), kind2.clone());
                    util::act(Some(t("Request deleted").into()), async move { api::delete(&format!("/request/{id}"), &[]).await }, move |_| {
                        cache::invalidate(&kind2, tmdb);
                        c();
                    });
                });
                d.set_response_label("cancel", t("Keep"));
            });
            btns.append(&b);
        }
        outer.append(&btns);
    } else {
        outer.set_margin_bottom(0);
        row.set_margin_bottom(14);
    }
    let w = win.clone();
    util::clickable(&row, move || w.open_media(&kind, tmdb));
    outer.upcast()
}

/// Pending requests swipe: right approves, left declines. Other cards don't move.
fn swipeable(card: gtk::Widget, r: &Value, on_decided: Rc<dyn Fn(bool)>, on_failed: Rc<dyn Fn()>) -> gtk::Widget {
    let can = session::can(&[perm::MANAGE_REQUESTS]) && RequestStatus::of(r.i("status")) == RequestStatus::Pending;
    if !can {
        return card;
    }
    let ov = gtk::Overlay::new();
    let bg = util::hbox(8);
    bg.add_css_class("swipe-bg");
    let icon = gtk::Image::new();
    let lbl = gtk::Label::new(None);
    lbl.add_css_class("ctrl-label");
    bg.append(&icon);
    bg.append(&lbl);
    bg.set_opacity(0.0);
    ov.set_child(Some(&bg));
    ov.add_overlay(&card);
    ov.set_measure_overlay(&card, true);
    ov.set_overflow(gtk::Overflow::Hidden);
    // How far the card is pushed aside. It keeps its size, so its text and the cards below stay as they are. (Also at rest it gets
    // its place from here: by itself it would be higher than that and cover the gap to the next card.)
    let aside = Rc::new(Cell::new(0));
    {
        let (card, aside) = (card.clone(), aside.clone());
        ov.connect_get_child_position(move |ov, w| (*w == card).then(|| gtk::gdk::Rectangle::new(aside.get(), 0, ov.width(), ov.height())));
    }
    let push = {
        let ov = ov.downgrade();
        move |x: i32| {
            if let Some(ov) = ov.upgrade().filter(|_| aside.replace(x) != x) {
                ov.queue_allocate();
            }
        }
    };
    let drag = gtk::GestureDrag::new();
    drag.set_touch_only(false);
    let id = r.i("id");
    let decided = Rc::new(Cell::new(false));
    // A touch that was taken away (the lock page, another window) ends the drag too, but no finger was lifted there.
    let cancelled = Rc::new(Cell::new(false));
    let c = cancelled.clone();
    drag.connect_drag_begin(move |_, _, _| c.set(false));
    let c = cancelled.clone();
    let back = push.clone();
    drag.connect_cancel(move |_, _| {
        c.set(true);
        back(0);
    });
    {
        let (push, bg, icon, lbl) = (push.clone(), bg.clone(), icon.clone(), lbl.clone());
        drag.connect_drag_update(move |g, dx, dy| {
            if dx.abs() > 14.0 && dx.abs() > dy.abs() * 1.5 {
                g.set_state(gtk::EventSequenceState::Claimed);
            } else if dy.abs() > 14.0 && dy.abs() > dx.abs() {
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            push(dx as i32);
            let approve = dx > 0.0;
            bg.set_opacity((dx.abs() / 80.0).min(1.0));
            bg.set_halign(if approve { gtk::Align::Start } else { gtk::Align::End });
            bg.remove_css_class(if approve { "decline" } else { "approve" });
            bg.add_css_class(if approve { "approve" } else { "decline" });
            icon.set_icon_name(Some(if approve { "object-select-symbolic" } else { "window-close-symbolic" }));
            lbl.set_text(&if approve { t("Approve") } else { t("Decline") }.to_uppercase());
        });
    }
    {
        let bg = bg.clone();
        drag.connect_drag_end(move |g, dx, _| {
            push(0);
            bg.set_opacity(0.0);
            let width = g.widget().map(|w| w.width()).unwrap_or(360) as f64;
            if dx.abs() < width * 0.35 || decided.get() || cancelled.get() {
                return;
            }
            decided.set(true);
            let approve = dx > 0.0;
            let (ok, fail, d) = (on_decided.clone(), on_failed.clone(), decided.clone());
            rt::spawn_local(async move {
                let r = rt::run(async move { api::post0(&format!("/request/{id}/{}", if approve { "approve" } else { "decline" })).await }).await;
                match r {
                    Ok(_) => {
                        util::toast(if approve { t("Approved") } else { t("Declined") });
                        ok(approve);
                    }
                    Err(e) => {
                        d.set(false);
                        util::toast(&util::err_text(&e));
                        fail();
                    }
                }
            });
        });
    }
    ov.add_controller(drag);
    ov.upcast()
}

pub fn view(win: &Window, user_id: Option<i64>) -> gtk::Widget {
    let manager = session::can(&[perm::MANAGE_REQUESTS]);
    let filter = Rc::new(RefCell::new(if manager && user_id.is_none() { "pending".to_string() } else { "all".to_string() }));
    let sort = Rc::new(RefCell::new("added".to_string()));
    let mtype = Rc::new(RefCell::new("all".to_string()));
    let col = util::vbox(0);
    let list = util::vbox(10);
    util::margins(&list, 10, 16, 104);
    let scroll = util::scroll(&util::clamp(&list));
    struct St {
        items: RefCell<Vec<Value>>,
        total: Cell<i64>,
        loading: Cell<bool>,
        gn: Cell<u32>,
        selecting: Cell<bool>,
        picked: RefCell<Vec<i64>>,
    }
    let st = Rc::new(St { items: RefCell::new(vec![]), total: Cell::new(-1), loading: Cell::new(false), gn: Cell::new(0), selecting: Cell::new(false), picked: RefCell::new(vec![]) });
    let sel_bar = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(4).max_children_per_line(4).build();
    util::margins(&sel_bar, 4, 16, 4);
    sel_bar.set_visible(false);
    let sel_count = util::label("", &["caption", "dim-label", "mono"]);
    let sel_all = util::button(t("Select all"), &["flat"]);
    let sel_ok = util::icon_text_button("object-select-symbolic", t("Approve"), &["suggested-action"]);
    let sel_no = util::icon_text_button("window-close-symbolic", t("Decline"), &[]);
    sel_bar.append(&sel_count);
    sel_bar.append(&sel_all);
    sel_bar.append(&sel_ok);
    sel_bar.append(&sel_no);
    let select_chip = util::chip(t("Select several"), false);
    select_chip.set_visible(false);
    let more: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let redraw: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let reset: Rc<dyn Fn()> = {
        let (st, more) = (st.clone(), more.clone());
        Rc::new(move || {
            st.items.borrow_mut().clear();
            st.total.set(-1);
            st.loading.set(false);
            st.gn.set(st.gn.get() + 1);
            st.picked.borrow_mut().clear();
            if let Some(m) = more.borrow().clone() {
                m();
            }
        })
    };
    // After a change to one request: the requests shown are read again in one go, and the page stays where it was.
    let again: Rc<dyn Fn()> = {
        let (st, redraw, filter, sort, mtype) = (st.clone(), redraw.clone(), filter.clone(), sort.clone(), mtype.clone());
        Rc::new(move || {
            st.gn.set(st.gn.get() + 1);
            st.loading.set(true);
            st.picked.borrow_mut().clear();
            let q: Vec<(&'static str, String)> = crate::q!["take" => st.items.borrow().len().max(20), "skip" => 0, "filter" => filter.borrow(), "sort" => sort.borrow(), "mediaType" => mtype.borrow(), "requestedBy" => user_id.map(|u| u.to_string()).unwrap_or_default()];
            let (st, redraw, g) = (st.clone(), redraw.clone(), st.gn.get());
            rt::spawn_local(async move {
                let r = rt::run(async move { api::get("/request", &q).await }).await;
                if st.gn.get() != g {
                    return;
                }
                st.loading.set(false);
                match r {
                    Ok(j) => {
                        let items: Vec<Value> = j.a("results").to_vec();
                        st.total.set(j.o("pageInfo").io("results").unwrap_or(items.len() as i64));
                        st.items.replace(items);
                    }
                    Err(e) => util::toast(&util::err_text(&e)),
                }
                let draw = redraw.borrow().clone();
                if let Some(d) = draw {
                    d();
                }
            });
        })
    };
    let pending_ids = {
        let st = st.clone();
        move || st.items.borrow().iter().filter(|r| RequestStatus::of(r.i("status")) == RequestStatus::Pending).map(|r| r.i("id")).collect::<Vec<i64>>()
    };
    let update_sel: Rc<dyn Fn()> = {
        let (st, sel_count, sel_all, sel_ok, sel_no, pending_ids, select_chip) = (st.clone(), sel_count.clone(), sel_all.clone(), sel_ok.clone(), sel_no.clone(), pending_ids.clone(), select_chip.clone());
        Rc::new(move || {
            let pend = pending_ids();
            let chosen: Vec<i64> = st.picked.borrow().iter().filter(|i| pend.contains(i)).cloned().collect();
            sel_count.set_text(&pf(chosen.len() as i64, "{n} selected", "{n} selected", &[("n", &chosen.len() as &dyn std::fmt::Display)]));
            sel_all.set_label(if chosen.len() == pend.len() && !pend.is_empty() { t("Select none") } else { t("Select all") });
            sel_all.set_sensitive(!pend.is_empty());
            sel_ok.set_sensitive(!chosen.is_empty());
            sel_no.set_sensitive(!chosen.is_empty());
            select_chip.set_visible(manager && (st.selecting.get() || !pend.is_empty()));
        })
    };
    let draw: Rc<dyn Fn()> = {
        let (w, st, list, again, filter, update_sel) = (win.clone(), st.clone(), list.clone(), again.clone(), filter.clone(), update_sel.clone());
        let redraw2 = redraw.clone();
        Rc::new(move || {
            util::let_go(&list);
            while let Some(c) = list.first_child() {
                list.remove(&c);
                crate::ui::release::removed(&c);
            }
            let items = st.items.borrow().clone();
            if !st.selecting.get() && manager && items.iter().any(|r| RequestStatus::of(r.i("status")) == RequestStatus::Pending) {
                list.append(&util::label(t("Swipe a pending request right to approve, left to decline"), &["caption", "dim-label"]));
            }
            for r in &items {
                let changed = again.clone();
                let c = card(&w, r, changed.clone());
                if st.selecting.get() {
                    let row = util::hbox(6);
                    if RequestStatus::of(r.i("status")) == RequestStatus::Pending {
                        let id = r.i("id");
                        let cb = gtk::CheckButton::new();
                        cb.set_active(st.picked.borrow().contains(&id));
                        cb.set_valign(gtk::Align::Center);
                        let (st, u) = (st.clone(), update_sel.clone());
                        cb.connect_toggled(move |cb| {
                            st.picked.borrow_mut().retain(|x| *x != id);
                            if cb.is_active() {
                                st.picked.borrow_mut().push(id);
                            }
                            u();
                        });
                        row.append(&cb);
                    }
                    c.set_hexpand(true);
                    row.append(&c);
                    list.append(&row);
                } else {
                    let rid = r.i("id");
                    let (st2, f2, rd) = (st.clone(), filter.clone(), redraw2.clone());
                    let ch = changed.clone();
                    let on_decided: Rc<dyn Fn(bool)> = Rc::new(move |_| {
                        // Gone straight away from the pending list; elsewhere refresh to show the new status.
                        if f2.borrow().as_str() == "pending" {
                            st2.items.borrow_mut().retain(|x| x.i("id") != rid);
                            st2.total.set((st2.total.get() - 1).max(0));
                            if let Some(r) = rd.borrow().clone() {
                                r();
                            }
                            if let Some(w) = Window::current() {
                                w.refresh_all();
                            }
                        } else {
                            ch();
                        }
                    });
                    list.append(&swipeable(c, r, on_decided, changed));
                }
            }
            if items.is_empty() && !st.loading.get() {
                list.append(&util::empty("video-x-generic-symbolic", t("No requests here")));
            }
            update_sel();
        })
    };
    redraw.replace(Some(draw.clone()));
    // The closure holds itself through redraw: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&select_chip, { let c = redraw.clone(); move || drop(c.take()) });
    let load_more: Rc<dyn Fn()> = {
        let (st, filter, sort, mtype, list, draw) = (st.clone(), filter.clone(), sort.clone(), mtype.clone(), list.clone(), draw.clone());
        let more2 = more.clone();
        Rc::new(move || {
            if st.loading.get() || (st.total.get() >= 0 && st.items.borrow().len() as i64 >= st.total.get()) {
                return;
            }
            st.loading.set(true);
            if st.items.borrow().is_empty() {
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                    crate::ui::release::removed(&c);
                }
            }
            list.append(&util::spinner());
            let q = crate::q!["take" => 20, "skip" => st.items.borrow().len(), "filter" => filter.borrow(), "sort" => sort.borrow(), "mediaType" => mtype.borrow(), "requestedBy" => user_id.map(|u| u.to_string()).unwrap_or_default()];
            let q: Vec<(&'static str, String)> = q;
            let (st, draw, list, more2) = (st.clone(), draw.clone(), list.clone(), more2.clone());
            let g = st.gn.get();
            rt::spawn_local(async move {
                let r = rt::run(async move { api::get("/request", &q).await }).await;
                if st.gn.get() != g {
                    return;
                }
                st.loading.set(false);
                match r {
                    Ok(j) => {
                        {
                            let mut items = st.items.borrow_mut();
                            for x in j.a("results") {
                                if !items.iter().any(|i| i.i("id") == x.i("id")) {
                                    items.push(x.clone());
                                }
                            }
                            st.total.set(j.o("pageInfo").io("results").unwrap_or(items.len() as i64));
                        }
                        draw();
                    }
                    Err(e) => {
                        if st.items.borrow().is_empty() {
                            while let Some(c) = list.first_child() {
                                list.remove(&c);
                                crate::ui::release::removed(&c);
                            }
                            list.append(&util::error_box(&util::err_text(&e), more2.borrow().clone()));
                        } else {
                            draw();
                            util::toast(&util::err_text(&e));
                        }
                    }
                }
            });
        })
    };
    more.replace(Some(load_more.clone()));
    // The closure holds itself through more: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&select_chip, { let c = more.clone(); move || drop(c.take()) });
    // Chips: status, type, recently changed, select several.
    let r = reset.clone();
    let f2 = filter.clone();
    let chips = util::radio_chips(&filters(), &filter.borrow(), move |k| {
        f2.replace(k);
        r();
    });
    col.append(&util::chip_row(&chips));
    let r = reset.clone();
    let m2 = mtype.clone();
    let mut row2 = util::radio_chips(&[("all", t("Movies & series")), ("movie", t("Movies")), ("tv", t("Series"))], "all", move |k| {
        m2.replace(k);
        r();
    });
    let changed_chip = util::chip(t("Recently changed"), false);
    let (r, s2) = (reset.clone(), sort.clone());
    changed_chip.connect_toggled(move |c| {
        s2.replace(if c.is_active() { "modified".into() } else { "added".into() });
        r();
    });
    row2.push(changed_chip.upcast());
    row2.push(select_chip.clone().upcast());
    col.append(&util::chip_row(&row2));
    col.append(&sel_bar);
    {
        let (st, sb, d) = (st.clone(), sel_bar.clone(), draw.clone());
        select_chip.connect_toggled(move |c| {
            st.selecting.set(c.is_active());
            st.picked.borrow_mut().clear();
            sb.set_visible(c.is_active());
            d();
        });
    }
    {
        let (st, d, pending_ids) = (st.clone(), draw.clone(), pending_ids.clone());
        sel_all.connect_clicked(move |_| {
            let pend = pending_ids();
            let all = st.picked.borrow().iter().filter(|i| pend.contains(i)).count() == pend.len();
            *st.picked.borrow_mut() = if all { vec![] } else { pend };
            d();
        });
    }
    for (btn, approve) in [(sel_ok.clone(), true), (sel_no.clone(), false)] {
        let (st, reset, sc, pending_ids) = (st.clone(), reset.clone(), select_chip.clone(), pending_ids.clone());
        btn.connect_clicked(move |_| {
            let pend = pending_ids();
            let ids: Vec<i64> = st.picked.borrow().iter().filter(|i| pend.contains(i)).cloned().collect();
            let n = ids.len() as i64;
            let title = if approve { pf(n, "Approve {n} request?", "Approve {n} requests?", &[("n", &n as &dyn std::fmt::Display)]) } else { pf(n, "Decline {n} request?", "Decline {n} requests?", &[("n", &n as &dyn std::fmt::Display)]) };
            let body = if approve { t("Each one is approved as it was requested and sent to Radarr or Sonarr.") } else { t("The people who asked are told their request was declined. This can't be undone from here; they would have to request again.") };
            let (reset, sc) = (reset.clone(), sc.clone());
            util::confirm(&title, Some(body), if approve { t("Approve") } else { t("Decline") }, !approve, move || {
                let (ids, reset, sc) = (ids.clone(), reset.clone(), sc.clone());
                rt::spawn_local(async move {
                    let total = ids.len();
                    let ok = rt::run(decide(ids, approve)).await;
                    let failed = total - ok;
                    let msg = if failed == 0 {
                        if approve { pf(ok as i64, "{n} request approved", "{n} requests approved", &[("n", &ok as &dyn std::fmt::Display)]) } else { pf(ok as i64, "{n} request declined", "{n} requests declined", &[("n", &ok as &dyn std::fmt::Display)]) }
                    } else {
                        let a = [("a0", &ok as &dyn std::fmt::Display), ("a1", &failed as &dyn std::fmt::Display)];
                        if approve { f("{a0} approved, {a1} failed", &a) } else { f("{a0} declined, {a1} failed", &a) }
                    };
                    util::toast(&msg);
                    sc.set_active(false);
                    reset();
                    if let Some(w) = Window::current() {
                        w.refresh_all();
                    }
                });
            });
        });
    }
    let lm = load_more.clone();
    util::on_near_end(&scroll, move || lm());
    let r = reset.clone();
    crate::ui::pull::on_pull(&scroll, move || r());
    load_more();
    crate::ui::fold::Fold::new(&col, &scroll).upcast()
}

/// Compact request row on a title's page (no poster).
pub fn inline(win: &Window, r: &Value, details: &Value, kind: &str, changed: Rc<dyn Fn()>) -> gtk::Widget {
    let status = RequestStatus::of(r.i("status"));
    let by = r.o("requestedBy");
    let manage = session::can(&[perm::MANAGE_REQUESTS]);
    let mine = by.i("id") == session::user_id();
    let b = util::vbox(6);
    b.add_css_class("card");
    b.add_css_class("padded-card");
    let top = util::hbox(8);
    let name = by.s("displayName").unwrap_or_else(|| t("Someone").into());
    top.append(&img::avatar(session::avatar(by.s("avatar").as_deref()), &name, 28));
    let who = util::vbox(0);
    who.set_hexpand(true);
    who.append(&util::line(&name, &["heading"]));
    who.append(&util::line(&json::time_ago(r.s("createdAt").as_deref()).unwrap_or_default(), &["caption", "dim-label"]));
    top.append(&who);
    if r.b("is4k") {
        top.append(&util::pill("4K", "st-4k"));
    }
    top.append(&util::pill(status.label(), status.css()));
    b.append(&top);
    let mut seasons: Vec<i64> = r.a("seasons").iter().map(|s| s.i("seasonNumber")).collect();
    seasons.sort();
    if !seasons.is_empty() {
        b.append(&util::label(&f("Seasons {a0}", &[("a0", &seasons.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ") as &dyn std::fmt::Display)]), &["caption"]));
    }
    if (status == RequestStatus::Pending && (manage || mine)) || (manage && status == RequestStatus::Failed) {
        // (Large text: under each other instead of broken words.)
        let row = adw::WrapBox::builder().child_spacing(8).line_spacing(8).build();
        let id = r.i("id");
        if manage && status == RequestStatus::Pending {
            for (label, verb, done, class) in [(t("Approve"), "approve", t("Approved"), "suggested-action"), (t("Decline"), "decline", t("Declined"), "flat")] {
                let btn = util::button(label, &[class]);
                let c = changed.clone();
                btn.connect_clicked(move |_| {
                    let c = c.clone();
                    util::act(Some(done.into()), async move { api::post0(&format!("/request/{id}/{verb}")).await }, move |_| c());
                });
                row.append(&btn);
            }
        }
        if manage && status == RequestStatus::Failed {
            let btn = util::button(t("Retry"), &["suggested-action"]);
            let c = changed.clone();
            btn.connect_clicked(move |_| {
                let c = c.clone();
                util::act(Some(t("Retrying").into()), async move { api::post0(&format!("/request/{id}/retry")).await }, move |_| c());
            });
            row.append(&btn);
        }
        if status == RequestStatus::Pending {
            let btn = util::button(t("Edit"), &["flat"]);
            let (w, d, r2, c, k) = (win.clone(), details.clone(), r.clone(), changed.clone(), kind.to_string());
            btn.connect_clicked(move |_| media::request_dialog(&w, &k, &d, r2.b("is4k"), Some(r2.clone()), c.clone()));
            row.append(&btn);
        }
        b.append(&row);
    }
    b.upcast()
}

/// A small card for the "Recent requests" row on Discover.
pub fn mini_card(win: &Window, r: &Value) -> gtk::Widget {
    let b = util::hbox(10);
    b.add_css_class("card");
    b.add_css_class("padded-card");
    b.set_size_request(280, -1);
    let poster = util::vbox(0);
    poster.append(&img::framed(None, 56, 84, "video-x-generic-symbolic", "poster-small"));
    b.append(&poster);
    let col = util::vbox(4);
    col.set_hexpand(true);
    let title = util::line("…", &["heading"]);
    title.set_max_width_chars(18);
    if util::large_text() {
        title.set_wrap(true);
        title.set_lines(3);
    }
    col.append(&title);
    col.append(&util::line(&r.o("requestedBy").s("displayName").unwrap_or_default(), &["caption", "dim-label", "mono"]));
    let st = RequestStatus::of(r.i("status"));
    col.append(&util::pill(st.label(), st.css()));
    b.append(&col);
    let kind = kind_of(r);
    let id = r.o("media").i("tmdbId");
    media_details(r, move |d| {
        title.set_text(&d.s("title").or_else(|| d.s("name")).unwrap_or_default());
        if let Some(card) = title.parent().and_then(|c| c.parent()) {
            util::whole_height(&card);
        }
        while let Some(c) = poster.first_child() {
            poster.remove(&c);
            crate::ui::release::removed(&c);
        }
        poster.append(&img::framed(session::tmdb(d.s("posterPath").as_deref(), "w154"), 56, 84, "video-x-generic-symbolic", "poster-small"));
    });
    let w = win.clone();
    util::clickable(&b, move || w.open_media(&kind, id));
    b.upcast()
}
