// SPDX-License-Identifier: GPL-3.0-only
//! Profiles, watchlists, the blocklist, users and their settings (Users.kt).

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use crate::api::models::{MediaServer, perm, perm_tree, user_type_name};
use crate::api::{self, J, json as js};
use crate::data::session;
use crate::i18n::{f, pf, t};
use crate::rt;
use crate::ui::jsonform::{self, Form, Spec};
use crate::ui::window::Window;
use crate::ui::{browse, img, requests, util};

pub fn role_of(u: &Value) -> Option<&'static str> {
    if u.i("id") == 1 {
        Some(t("Owner"))
    } else if perm::has(u.i("permissions"), &[perm::ADMIN], false) {
        Some(t("Admin"))
    } else {
        None
    }
}

fn stat(label: &str, value: &str, sub: Option<&str>) -> gtk::Widget {
    let b = util::vbox(2);
    b.add_css_class("card");
    b.add_css_class("padded-card");
    b.set_hexpand(true);
    b.append(&util::line(label, &["caption", "dim-label"]));
    b.append(&util::line(value, &["title-3", "mono"]));
    if let Some(s) = sub {
        b.append(&util::line(s, &["caption", "dim-label"]));
    }
    b.upcast()
}

pub fn profile(win: &Window, id: i64) -> adw::NavigationPage {
    let me = id == session::user_id();
    let slot = util::Slot::new();
    let (p, header) = util::page(if me { t("Your profile") } else { t("User") }, slot.widget());
    let w = win.clone();
    let wl = util::icon_button("user-bookmarks-symbolic", t("Watchlist"));
    wl.connect_clicked(move |_| w.push(&watchlist(&w, id)));
    header.pack_end(&wl);
    if me || session::can(&[perm::MANAGE_USERS]) {
        let b = util::icon_button("emblem-system-symbolic", t("Settings"));
        let w = win.clone();
        b.connect_clicked(move |_| w.push(&user_settings(&w, id)));
        header.pack_end(&b);
    }
    if !me && session::can(&[perm::MANAGE_USERS]) && id != 1 {
        let b = util::icon_button("user-trash-symbolic", t("Delete user"));
        let w = win.clone();
        b.connect_clicked(move |_| {
            let w = w.clone();
            util::confirm(t("Delete this user?"), Some(t("Their requests are removed too. This can't be undone.")), t("Delete"), true, move || {
                let w = w.clone();
                util::act(Some(t("User deleted").into()), async move { api::delete(&format!("/user/{id}"), &[]).await }, move |_| w.pop());
            });
        });
        header.pack_end(&b);
    }
    let (w, pg) = (win.clone(), p.clone());
    util::load(
        &slot,
        move || async move {
            let u = api::get(&format!("/user/{id}"), &[]).await?;
            let q = api::get(&format!("/user/{id}/quota"), &[]).await.ok();
            Ok((u, q))
        },
        move |(u, q)| {
            if !me {
                pg.set_title(&u.s("displayName").unwrap_or_else(|| t("User").into()));
            }
            let col = util::vbox(12);
            let head = util::hbox(16);
            util::margins(&head, 16, 16, 0);
            let name = u.s("displayName").unwrap_or_default();
            head.append(&img::avatar(session::avatar(u.s("avatar").as_deref()), &name, 64));
            let c = util::vbox(2);
            c.append(&util::heading(&name, "title-2"));
            c.append(&util::label(&[Some(user_type_name(u.i("userType"))), role_of(&u)].into_iter().flatten().collect::<Vec<_>>().join(" · "), &["dim-label"]));
            if let Some(e) = u.s("email") {
                c.append(&util::label(&e, &["caption"]));
            }
            if let Some(d) = js::pretty_date(u.s("createdAt").as_deref()) {
                c.append(&util::label(&f("Joined {a0}", &[("a0", &d as &dyn std::fmt::Display)]), &["caption", "dim-label"]));
            }
            head.append(&c);
            col.append(&head);
            // (Large text: under each other instead of "Reque…".)
            let stats = adw::WrapBox::builder().child_spacing(10).line_spacing(10).justify(adw::JustifyMode::Fill).justify_last_line(true).build();
            util::margins(&stats, 0, 16, 0);
            stats.append(&stat(t("Requests"), &u.i("requestCount").to_string(), None));
            let q = q.unwrap_or(Value::Null);
            for (k, label) in [("movie", t("Movie quota")), ("tv", t("Season quota"))] {
                let part = q.o(k);
                if part.i("limit") > 0 {
                    stats.append(&stat(label, &format!("{}/{}", part.i("used"), part.i("limit")), Some(&f("per {a0} days", &[("a0", &part.i("days") as &dyn std::fmt::Display)]))));
                }
            }
            col.append(&stats);
            if me || session::can_any(&[perm::MANAGE_REQUESTS, perm::REQUEST_VIEW]) {
                let r = requests::view(&w, Some(id));
                r.set_vexpand(true);
                if let Some(fold) = r.downcast_ref::<crate::ui::fold::Fold>() {
                    // On its side who it is and the numbers scroll along with the requests.
                    col.set_margin_bottom(12);
                    fold.head().prepend(&col);
                    return r;
                }
                col.append(&r);
            }
            col.upcast()
        },
    );
    p
}

pub fn watchlist(_win: &Window, user: i64) -> adw::NavigationPage {
    let me = user == session::user_id();
    let path = if me { "/discover/watchlist".to_string() } else { format!("/user/{user}/watchlist") };
    util::page(if me { t("Your watchlist") } else { t("Watchlist") }, &browse::paged_grid(path, vec![], None)).0
}

pub fn blocklist(win: &Window) -> adw::NavigationPage {
    let col = util::vbox(0);
    let search = gtk::SearchEntry::builder().placeholder_text(t("Search blocklist")).build();
    crate::ui::hint::fits(&search);
    search.set_search_delay(350);
    util::margins(&search, 8, 16, 8);
    col.append(&util::clamp(&search));
    let holder = util::vbox(0);
    holder.set_vexpand(true);
    col.append(&holder);
    let reload: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let run: Rc<dyn Fn()> = {
        let (w, holder, search, rl) = (win.clone(), holder.clone(), search.clone(), reload.clone());
        Rc::new(move || {
            while let Some(c) = holder.first_child() {
                holder.remove(&c);
                crate::ui::release::removed(&c);
            }
            let slot = util::Slot::new();
            holder.append(slot.widget());
            let q = search.text().trim().to_string();
            let (w, rl) = (w.clone(), rl.clone());
            util::load(&slot, move || {
                let q = q.clone();
                async move { api::get("/blocklist", &crate::q!["take" => 100, "search" => q]).await }
            }, move |v| {
                let list = gtk::ListBox::new();
                list.add_css_class("boxed-list");
                list.set_selection_mode(gtk::SelectionMode::None);
                for b in v.a("results") {
                    let kind = b.s("mediaType").unwrap_or_else(|| "movie".into());
                    let tmdb = b.i("tmdbId");
                    let mut parts = vec![if kind == "tv" { t("Series").to_string() } else { t("Movie").to_string() }];
                    if let Some(n) = b.o("user").s("displayName") {
                        parts.push(f("by {a0}", &[("a0", &n as &dyn std::fmt::Display)]));
                    }
                    if let Some(d) = js::pretty_date(b.s("createdAt").as_deref()) {
                        parts.push(d);
                    }
                    if let Some(tg) = b.s("blocklistedTags") {
                        parts.push(f("tags {a0}", &[("a0", &tg as &dyn std::fmt::Display)]));
                    }
                    let title = b.s("title").unwrap_or_else(|| f("TMDB {a0}", &[("a0", &tmdb as &dyn std::fmt::Display)]));
                    let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title)).subtitle(glib::markup_escape_text(&parts.join(" · "))).activatable(true).build();
                    if session::can(&[perm::MANAGE_BLOCKLIST]) {
                        let x = util::icon_button("window-close-symbolic", t("Remove"));
                        x.set_valign(gtk::Align::Center);
                        let (k, rl) = (kind.clone(), rl.clone());
                        x.connect_clicked(move |_| {
                            let (k, rl) = (k.clone(), rl.clone());
                            util::act(Some(t("Removed from blocklist").into()), async move { api::delete(&format!("/blocklist/{tmdb}"), &crate::q!["mediaType" => k]).await }, move |_| {
                                if let Some(r) = rl.borrow().clone() {
                                    r();
                                }
                            });
                        });
                        row.add_suffix(&x);
                    }
                    let w = w.clone();
                    row.connect_activated(move |_| w.open_media(&kind, tmdb));
                    list.append(&row);
                }
                let b = util::vbox(0);
                if v.a("results").is_empty() {
                    b.append(&util::empty("security-high-symbolic", t("Nothing is blocklisted")));
                } else {
                    util::margins(&list, 0, 16, 120);
                    b.append(&list);
                }
                util::scroll(&util::clamp(&b)).upcast()
            });
        })
    };
    reload.replace(Some(run.clone()));
    // The closure holds itself through reload: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&holder, { let c = reload.clone(); move || drop(c.take()) });
    let r = run.clone();
    search.connect_search_changed(move |_| r());
    run();
    util::page(t("Blocklist"), &col).0
}

// ---------- users ----------

/// The permission tree with checkboxes; children of a ticked permission are implied.
pub fn permission_editor(value: Rc<Cell<i64>>, enabled: bool, on_change: Rc<dyn Fn()>) -> gtk::Widget {
    let b = util::vbox(0);
    let draw: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let d: Rc<dyn Fn()> = {
        let (b, value, on_change, draw) = (b.clone(), value.clone(), on_change.clone(), draw.clone());
        Rc::new(move || {
            while let Some(c) = b.first_child() {
                b.remove(&c);
                crate::ui::release::removed(&c);
            }
            let v = value.get();
            let admin = v & perm::ADMIN != 0;
            let Some(redraw) = draw.borrow().clone() else { return };
            let row = |name: &str, desc: &str, bit: i64, checked: bool, sens: bool, depth: i32| {
                let r = util::hbox(8);
                r.set_margin_start(depth * 28);
                r.set_margin_top(2);
                r.set_margin_bottom(2);
                let cb = gtk::CheckButton::new();
                cb.set_active(checked);
                cb.set_sensitive(sens);
                cb.set_valign(gtk::Align::Center);
                r.append(&cb);
                let c = util::vbox(0);
                c.set_hexpand(true);
                c.append(&util::label(name, if depth == 0 { &["heading"] } else { &[] }));
                c.append(&util::label(desc, &["caption", "dim-label"]));
                r.append(&c);
                let (value, oc, rd) = (value.clone(), on_change.clone(), redraw.clone());
                cb.connect_toggled(move |cb| {
                    let v = value.get();
                    value.set(if cb.is_active() { v | bit } else { v & !bit });
                    oc();
                    let rd = rd.clone();
                    glib::idle_add_local_once(move || rd());
                });
                b.append(&r);
            };
            for n in perm_tree() {
                let on = v & n.bit != 0;
                row(n.name, n.desc, n.bit, on || (admin && n.bit != perm::ADMIN), enabled && (!admin || n.bit == perm::ADMIN), 0);
                for c in &n.children {
                    let implied = admin || on;
                    row(c.name, c.desc, c.bit, implied || v & c.bit != 0, enabled && !implied, 1);
                }
            }
        })
    };
    draw.replace(Some(d.clone()));
    // The closure holds itself through draw: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&b, { let c = draw.clone(); move || drop(c.take()) });
    d();
    b.upcast()
}

fn dialog_with(title: &str, child: &impl IsA<gtk::Widget>, height: i32) -> adw::Dialog {
    let d = adw::Dialog::builder().title(title).content_width(480).content_height(height).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&util::sheet_bar(title));
    tv.set_content(Some(&util::scroll(child)));
    d.set_child(Some(&tv));
    d
}

pub fn users_page(win: &Window) -> adw::NavigationPage {
    let col = util::vbox(0);
    let search = gtk::SearchEntry::builder().placeholder_text(t("Search users")).build();
    crate::ui::hint::fits(&search);
    search.set_search_delay(300);
    util::margins(&search, 8, 16, 8);
    col.append(&util::clamp(&search));
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_valign(gtk::Align::Start);
    util::margins(&list, 0, 16, 120);
    let scroll = util::scroll(&util::clamp(&list));
    col.append(&scroll);
    let (p, header) = util::page(t("Users"), &col);
    let title = header.clone();
    struct St {
        sort: RefCell<String>,
        users: RefCell<Vec<Value>>,
        total: Cell<i64>,
        loading: Cell<bool>,
        gn: Cell<u32>,
        selected: RefCell<BTreeSet<i64>>,
        /// What each user listed so far may do: a selected one can be out of the list again after a search.
        perms: RefCell<std::collections::BTreeMap<i64, Option<i64>>>,
    }
    /// Seerr leaves out its owner and yourself without saying so when several users are changed: they can't be selected.
    fn fixed(id: i64) -> bool {
        id == 1 || id == session::user_id()
    }
    let st = Rc::new(St { sort: RefCell::new("displayname".into()), users: RefCell::new(vec![]), total: Cell::new(-1), loading: Cell::new(false), gn: Cell::new(0), selected: RefCell::new(BTreeSet::new()), perms: Default::default() });
    let edit_perms = util::button(t("Edit permissions"), &["suggested-action", "pill"]);
    edit_perms.set_visible(false);
    // Under the list: in the bar at the top it left no room for the title, and with large text it broke up letter by letter.
    util::margins(&edit_perms, 8, 16, 12);
    col.append(&edit_perms);
    let draw_row: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let update_title: Rc<dyn Fn()> = {
        let (st, title, ep) = (st.clone(), title.clone(), edit_perms.clone());
        Rc::new(move || {
            let n = st.selected.borrow().len() as i64;
            ep.set_visible(n > 0);
            if n > 0 {
                title.set_title(&pf(n, "{n} selected", "{n} selected", &[("n", &n as &dyn std::fmt::Display)]));
                title.set_subtitle("");
            } else {
                title.set_title(t("Users"));
                let tot = st.total.get();
                title.set_subtitle(&if tot >= 0 { pf(tot, "{n} user", "{n} users", &[("n", &tot as &dyn std::fmt::Display)]) } else { String::new() });
            }
        })
    };
    let redraw: Rc<dyn Fn()> = {
        let (w, st, list, ut) = (win.clone(), st.clone(), list.clone(), update_title.clone());
        let dr = draw_row.clone();
        Rc::new(move || {
            list.remove_all();
            let selecting = !st.selected.borrow().is_empty();
            for u in st.users.borrow().iter() {
                let id = u.i("id");
                let name = u.s("displayName").or_else(|| u.s("email")).unwrap_or_else(|| f("User {a0}", &[("a0", &id as &dyn std::fmt::Display)]));
                let rc = u.i("requestCount");
                let sub = [Some(user_type_name(u.i("userType")).to_string()), role_of(u).map(str::to_string), Some(pf(rc, "{n} request", "{n} requests", &[("n", &rc as &dyn std::fmt::Display)]))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(&name)).subtitle(glib::markup_escape_text(&sub)).activatable(true).build();
                let sel = st.selected.borrow().contains(&id);
                if selecting {
                    let cb = gtk::CheckButton::new();
                    cb.set_active(sel);
                    cb.set_sensitive(!fixed(id));
                    cb.set_can_target(false);
                    row.add_prefix(&cb);
                } else {
                    row.add_prefix(&img::avatar(session::avatar(u.s("avatar").as_deref()), &name, 40));
                }
                let (w, st2, rd) = (w.clone(), st.clone(), dr.clone());
                row.connect_activated(move |_| {
                    if st2.selected.borrow().is_empty() {
                        w.open_route(&format!("user/{id}"));
                    } else {
                        let has = st2.selected.borrow().contains(&id);
                        if has {
                            st2.selected.borrow_mut().remove(&id);
                        } else if !fixed(id) {
                            st2.selected.borrow_mut().insert(id);
                        }
                        if let Some(r) = rd.borrow().clone() {
                            r();
                        }
                    }
                });
                // Long-press picks users to change permissions together.
                let lp = gtk::GestureLongPress::new();
                let (st2, rd) = (st.clone(), dr.clone());
                lp.connect_pressed(move |g, _, _| {
                    crate::haptic::haptic(crate::app_id(), crate::haptic::FIRM);
                    g.set_state(gtk::EventSequenceState::Claimed);
                    if !fixed(id) {
                        st2.selected.borrow_mut().insert(id);
                        if let Some(r) = rd.borrow().clone() {
                            r();
                        }
                    }
                });
                row.add_controller(lp);
                list.append(&row);
            }
            if st.users.borrow().is_empty() && !st.loading.get() {
                list.append(&util::empty("system-users-symbolic", t("No users found")));
            }
            ut();
        })
    };
    draw_row.replace(Some(redraw.clone()));
    // The closure holds itself through draw_row: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&list, { let c = draw_row.clone(); move || drop(c.take()) });
    let more: Rc<dyn Fn()> = {
        let (st, search, rd) = (st.clone(), search.clone(), redraw.clone());
        Rc::new(move || {
            if st.loading.get() || (st.total.get() >= 0 && st.users.borrow().len() as i64 >= st.total.get()) {
                return;
            }
            st.loading.set(true);
            let q = crate::q!["take" => 25, "skip" => st.users.borrow().len(), "sort" => st.sort.borrow(), "q" => search.text().trim()];
            let (st, rd, g) = (st.clone(), rd.clone(), st.gn.get());
            rt::spawn_local(async move {
                let r = rt::run(async move { api::get("/user", &q).await }).await;
                if st.gn.get() != g {
                    return;
                }
                st.loading.set(false);
                match r {
                    Ok(j) => {
                        for u in j.a("results") {
                            st.perms.borrow_mut().insert(u.i("id"), u.io("permissions"));
                            if !st.users.borrow().iter().any(|x| x.i("id") == u.i("id")) {
                                st.users.borrow_mut().push(u.clone());
                            }
                        }
                        st.total.set(j.o("pageInfo").io("results").unwrap_or(st.users.borrow().len() as i64));
                        rd();
                    }
                    Err(e) => util::toast(&util::err_text(&e)),
                }
            });
        })
    };
    let reset: Rc<dyn Fn()> = {
        let (st, m) = (st.clone(), more.clone());
        Rc::new(move || {
            st.gn.set(st.gn.get() + 1);
            st.users.borrow_mut().clear();
            st.total.set(-1);
            st.loading.set(false);
            m();
        })
    };
    let r = reset.clone();
    search.connect_search_changed(move |_| r());
    let m = more.clone();
    util::on_near_end(&scroll, move || m());
    // Sort menu
    let sort_menu = gtk::gio::Menu::new();
    let group = gtk::gio::SimpleActionGroup::new();
    for (k, l) in [("displayname", t("Name")), ("created", t("Joined")), ("requests", t("Requests")), ("usertype", t("Type")), ("role", t("Role"))] {
        sort_menu.append(Some(l), Some(&format!("u.sort-{k}")));
        let a = gtk::gio::SimpleAction::new(&format!("sort-{k}"), None);
        let (st, r) = (st.clone(), reset.clone());
        a.connect_activate(move |_, _| {
            st.sort.replace(k.into());
            r();
        });
        group.add_action(&a);
    }
    let add_menu = gtk::gio::Menu::new();
    add_menu.append(Some(t("Create local user")), Some("u.create"));
    let ms = session::media_server();
    if ms == MediaServer::Jellyfin || ms == MediaServer::Emby {
        add_menu.append(Some(&f("Import {a0} users", &[("a0", &ms.label() as &dyn std::fmt::Display)])), Some("u.import"));
    }
    if ms == MediaServer::Plex {
        add_menu.append(Some(t("Import Plex users")), Some("u.import"));
    }
    let a = gtk::gio::SimpleAction::new("create", None);
    let r = reset.clone();
    a.connect_activate(move |_, _| create_user(r.clone()));
    group.add_action(&a);
    let a = gtk::gio::SimpleAction::new("import", None);
    let r = reset.clone();
    a.connect_activate(move |_, _| import_users(ms == MediaServer::Plex, r.clone()));
    group.add_action(&a);
    p.insert_action_group("u", Some(&group));
    // Actions aren't widgets: their closures (holding this page) go when it closes (release.rs).
    crate::ui::release::on_close(&p, { let p2 = p.downgrade(); move || if let Some(p) = p2.upgrade() { p.insert_action_group("u", None::<&gtk::gio::ActionGroup>) } });
    let sort_btn = gtk::MenuButton::builder().label(t("Sort")).menu_model(&sort_menu).css_classes(["flat"]).build();
    if util::large_text() {
        // (As a word it left "Users" beside it no room.)
        sort_btn.set_icon_name("view-sort-descending-symbolic");
        sort_btn.set_tooltip_text(Some(t("Sort")));
    }
    let add_btn = gtk::MenuButton::builder().icon_name("list-add-symbolic").menu_model(&add_menu).tooltip_text(t("Add users")).css_classes(["flat"]).build();
    for b in [&sort_btn, &add_btn] {
        if let Some(p) = b.popover() {
            util::menu_fits(&p);
        }
    }
    header.pack_end(&sort_btn);
    header.pack_start(&add_btn);
    {
        let (st, r) = (st.clone(), reset.clone());
        let rd = redraw.clone();
        edit_perms.connect_clicked(move |_| {
            let ids: Vec<i64> = st.selected.borrow().iter().cloned().collect();
            let n = ids.len() as i64;
            // Saving writes the whole value to each of them: start from what they all have, so that one tick changes one thing.
            let before = perm::shared(&ids.iter().map(|id| st.perms.borrow().get(id).copied().flatten()).collect::<Vec<_>>());
            let value = Rc::new(Cell::new(before.unwrap_or(0)));
            let col = util::vbox(10);
            util::margins(&col, 6, 16, 16);
            let save = util::button(t("Save"), &["suggested-action", "pill"]);
            save.set_sensitive(false);
            let changed: Rc<dyn Fn()> = {
                let (save, value) = (save.clone(), value.clone());
                Rc::new(move || if let Some(b) = before { save.set_sensitive(value.get() != b) })
            };
            col.append(&permission_editor(value.clone(), true, changed));
            if before.is_none() {
                let replace = gtk::CheckButton::new();
                replace.set_child(Some(&util::label(t("Their permissions differ now. Replace each user's own with what is ticked here"), &[])));
                let s2 = save.clone();
                replace.connect_toggled(move |c| s2.set_sensitive(c.is_active()));
                col.append(&replace);
            }
            col.append(&save);
            let d = dialog_with(&pf(n, "Permissions for {n} user", "Permissions for {n} users", &[("n", &n as &dyn std::fmt::Display)]), &col, 600);
            let (st, r, d2, rd) = (st.clone(), r.clone(), d.clone(), rd.clone());
            save.connect_clicked(move |_| {
                let ids = ids.clone();
                let v = value.get();
                let (st, r, rd) = (st.clone(), r.clone(), rd.clone());
                util::save_in(&d2, &col, Some(t("Permissions updated").into()), async move { api::put("/user", json!({"ids": ids, "permissions": v})).await }, move |_| {
                    st.selected.borrow_mut().clear();
                    rd();
                    r();
                });
            });
            util::present(&d);
        });
    }
    // Back while picking clears the pick first.
    more();
    p
}

fn create_user(done: Rc<dyn Fn()>) {
    let email_on = session::public().b("emailEnabled");
    let col = util::vbox(10);
    util::margins(&col, 6, 16, 16);
    let name = gtk::Entry::new();
    col.append(&util::labelled(t("Display name"), &name));
    let email = gtk::Entry::builder().input_purpose(gtk::InputPurpose::Email).build();
    col.append(&util::labelled(t("Email"), &email));
    let pass = gtk::PasswordEntry::builder().show_peek_icon(true).build();
    col.append(&util::labelled(if email_on { t("Password (blank = email them one)") } else { t("Password") }, &pass));
    let err = util::label("", &["error"]);
    err.set_visible(false);
    col.append(&err);
    let go = util::button(t("Create"), &["suggested-action", "pill"]);
    go.set_sensitive(false);
    col.append(&go);
    let check = {
        let (email, pass, go) = (email.clone(), pass.clone(), go.clone());
        move || go.set_sensitive(!email.text().trim().is_empty() && (email_on || pass.text().len() >= 8))
    };
    let c = check.clone();
    email.connect_changed(move |_| c());
    pass.connect_changed(move |_| check());
    let d = dialog_with(t("Create local user"), &col, 420);
    let d2 = d.clone();
    go.connect_clicked(move |_| {
        let n = name.text().trim().to_string();
        let p = pass.text().to_string();
        let body = json!({"email": email.text().trim(), "username": if n.is_empty() { Value::Null } else { Value::from(n) }, "password": if p.is_empty() { Value::Null } else { Value::from(p) }});
        let (err, d2, done) = (err.clone(), d2.clone(), done.clone());
        rt::spawn_local(async move {
            match rt::run(async move { api::post("/user", body).await }).await {
                Ok(_) => {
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

fn import_users(plex: bool, done: Rc<dyn Fn()>) {
    let slot = util::Slot::new();
    let picked: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(BTreeSet::new()));
    let col = util::vbox(10);
    util::margins(&col, 6, 16, 16);
    col.append(slot.widget());
    let err = util::label("", &["error"]);
    err.set_visible(false);
    col.append(&err);
    let go = util::button(&f("Import {a0}", &[("a0", &0 as &dyn std::fmt::Display)]), &["suggested-action", "pill"]);
    go.set_sensitive(false);
    col.append(&go);
    let (pk, g2) = (picked.clone(), go.clone());
    util::load(&slot, move || async move { api::get(if plex { "/settings/plex/users" } else { "/settings/jellyfin/users" }, &[]).await }, move |v| {
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        let users = js::arr(&v);
        for u in users {
            let Some(id) = u.s("id") else { continue };
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(&u.s("username").or_else(|| u.s("title")).or_else(|| u.s("email")).unwrap_or_else(|| id.clone()))).activatable(true).build();
            let cb = gtk::CheckButton::new();
            row.add_prefix(&cb);
            row.set_activatable_widget(Some(&cb));
            let (pk, g2) = (pk.clone(), g2.clone());
            cb.connect_toggled(move |cb| {
                if cb.is_active() {
                    pk.borrow_mut().insert(id.clone());
                } else {
                    pk.borrow_mut().remove(&id);
                }
                let n = pk.borrow().len();
                g2.set_label(&f("Import {a0}", &[("a0", &n as &dyn std::fmt::Display)]));
                g2.set_sensitive(n > 0);
            });
            list.append(&row);
        }
        if users.is_empty() {
            return util::label(t("No users to import"), &["dim-label"]).upcast();
        }
        list.upcast()
    });
    let label = if plex { "Plex".to_string() } else { session::media_server().label().to_string() };
    let d = dialog_with(&f("Import {a0} users", &[("a0", &label as &dyn std::fmt::Display)]), &col, 560);
    let d2 = d.clone();
    go.connect_clicked(move |_| {
        let ids: Vec<String> = picked.borrow().iter().cloned().collect();
        let (err, d2, done) = (err.clone(), d2.clone(), done.clone());
        rt::spawn_local(async move {
            let r = rt::run(async move {
                if plex { api::post("/user/import-from-plex", json!({"plexIds": ids})).await } else { api::post("/user/import-from-jellyfin", json!({"jellyfinUserIds": ids})).await }
            })
            .await;
            match r {
                Ok(_) => {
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

// ---------- user settings ----------

/// Chips that switch the pages of a stack (the tabs of the Android screen).
fn stack_chips(stack: &adw::ViewStack) -> Vec<gtk::Widget> {
    let mut opts = vec![];
    let pages = stack.pages();
    for i in 0..pages.n_items() {
        if let Some(p) = pages.item(i).and_downcast::<adw::ViewStackPage>() {
            opts.push((p.name().map(|n| n.to_string()).unwrap_or_default(), p.title().map(|n| n.to_string()).unwrap_or_default()));
        }
    }
    let first = opts.first().map(|o| o.0.clone()).unwrap_or_default();
    let refs: Vec<(&str, &str)> = opts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let st = stack.clone();
    util::radio_chips(&refs, &first, move |k| st.set_visible_child_name(&k))
}

pub fn user_settings(win: &Window, id: i64) -> adw::NavigationPage {
    let me = id == session::user_id();
    let stack = adw::ViewStack::new();
    // (Only as wide as the tab that shows needs.)
    stack.set_hhomogeneous(false);
    stack.add_titled(&general(win, id), Some("general"), t("General"));
    stack.add_titled(&password(id, me), Some("password"), t("Password"));
    stack.add_titled(&notifications(id), Some("notifications"), t("Notifications"));
    if (!me && session::can(&[perm::MANAGE_USERS]) && id != 1) || me {
        stack.add_titled(&permissions(id, me), Some("permissions"), t("Permissions"));
    }
    let col = util::vbox(0);
    let chips = util::chip_row(&stack_chips(&stack));
    crate::ui::room::only_with(win.widget(), &chips);
    col.append(&chips);
    col.append(&stack);
    util::page(if me { t("Account settings") } else { t("User settings") }, &col).0
}

fn form_page(form: &Rc<Form>, spec: &Spec, intro: Option<&str>, extra: Option<gtk::Widget>, save: gtk::Button) -> gtk::Widget {
    let col = util::vbox(14);
    util::margins(&col, 12, 16, 120);
    if let Some(i) = intro {
        col.append(&util::label(i, &["dim-label"]));
    }
    col.append(&jsonform::fields(form, spec, ""));
    if let Some(e) = extra {
        col.append(&e);
    }
    col.append(&save);
    util::scroll(&util::clamp(&col)).upcast()
}

fn general(_win: &Window, id: i64) -> gtk::Widget {
    let slot = util::Slot::new();
    util::load(
        &slot,
        move || async move {
            let mut main = api::get(&format!("/user/{id}/settings/main"), &[]).await?;
            // Seerr 3 keeps the Discord IDs with the notification settings (a list, edited on that
            // tab) and ignores a "discordId" sent here; older servers have the one ID on this page.
            if main.get("discordId").is_none() {
                let n = api::get(&format!("/user/{id}/settings/notifications"), &[]).await.unwrap_or(Value::Null);
                if n.is_object() && n.get("discordIds").is_none() {
                    main["discordId"] = json!("");
                }
            }
            let regions = api::get("/regions", &[]).await.unwrap_or(Value::Null);
            let langs = api::get("/languages", &[]).await.unwrap_or(Value::Null);
            Ok((main, regions, langs))
        },
        move |(main, regions, langs)| {
            let mut rc: Vec<(String, String)> = js::arr(&regions).iter().map(|r| (r.s("iso_3166_1").unwrap_or_default(), r.s("english_name").unwrap_or_default())).collect();
            rc.sort_by(|a, b| a.1.cmp(&b.1));
            rc.insert(0, (String::new(), t("Default (server setting)").into()));
            let mut lc: Vec<(String, String)> = js::arr(&langs).iter().map(|r| (r.s("iso_639_1").unwrap_or_default(), r.s("english_name").unwrap_or_default())).collect();
            lc.sort_by(|a, b| a.1.cmp(&b.1));
            lc.insert(0, (String::new(), t("Default (server setting)").into()));
            let can_quota = session::can(&[perm::MANAGE_USERS]) && id != session::user_id();
            let mut hide = vec!["globalMovieQuotaDays", "globalMovieQuotaLimit", "globalTvQuotaDays", "globalTvQuotaLimit", "locale"];
            if !can_quota {
                hide.extend(["movieQuotaLimit", "movieQuotaDays", "tvQuotaLimit", "tvQuotaDays"]);
            }
            if session::media_server() != MediaServer::Plex {
                hide.extend(["watchlistSyncMovies", "watchlistSyncTv"]);
            }
            let (gml, gmd, gtl, gtd) = (main.i("globalMovieQuotaLimit"), main.i("globalMovieQuotaDays"), main.i("globalTvQuotaLimit"), main.i("globalTvQuotaDays"));
            let spec = Spec::default()
                .labels(&[
                    ("username", t("Display name")), ("email", t("Email")), ("discordId", t("Discord user ID")), ("discoverRegion", t("Discover region")), ("streamingRegion", t("Streaming region")),
                    ("originalLanguage", t("Discover language")), ("movieQuotaLimit", t("Movie request limit")), ("movieQuotaDays", t("Movie limit period (days)")),
                    ("tvQuotaLimit", t("Season request limit")), ("tvQuotaDays", t("Season limit period (days)")), ("watchlistSyncMovies", t("Auto-request movies on Plex watchlist")),
                    ("watchlistSyncTv", t("Auto-request series on Plex watchlist")),
                ])
                .help("movieQuotaLimit", &f("Leave empty to use the global limit ({a0} per {a1} days)", &[("a0", &gml as &dyn std::fmt::Display), ("a1", &gmd as &dyn std::fmt::Display)]))
                .help("tvQuotaLimit", &f("Leave empty to use the global limit ({a0} per {a1} days)", &[("a0", &gtl as &dyn std::fmt::Display), ("a1", &gtd as &dyn std::fmt::Display)]))
                .help("discoverRegion", t("Filters discover content by regional availability"))
                .help("streamingRegion", t("Shows streaming sites by regional availability"))
                .hide(&hide)
                .types(&[("movieQuotaLimit", "int"), ("movieQuotaDays", "int"), ("tvQuotaLimit", "int"), ("tvQuotaDays", "int"), ("watchlistSyncMovies", "bool"), ("watchlistSyncTv", "bool"), ("username", "string"), ("email", "string"), ("discordId", "string")])
                .choice("discoverRegion", rc.clone())
                .choice("streamingRegion", rc)
                .choice("originalLanguage", lc)
                .order(&["username", "email", "discordId", "discoverRegion", "streamingRegion", "originalLanguage"]);
            // The server leaves out fields a user never set; the web UI still offers them.
            let mut main = main;
            for k in ["discoverRegion", "streamingRegion", "originalLanguage"] {
                if main.get(k).is_none() {
                    main[k] = json!("");
                }
            }
            if can_quota {
                for k in ["movieQuotaLimit", "movieQuotaDays", "tvQuotaLimit", "tvQuotaDays"] {
                    if main.get(k).is_none() {
                        main[k] = Value::Null;
                    }
                }
            }
            if session::media_server() == MediaServer::Plex {
                for k in ["watchlistSyncMovies", "watchlistSyncTv"] {
                    if main.get(k).is_none() {
                        main[k] = json!(false);
                    }
                }
            }
            let form = Form::new(main);
            let save = jsonform::save_button(&form, t("Save changes"));
            let f2 = form.clone();
            save.connect_clicked(move |_| {
                let body = f2.value();
                let f3 = f2.clone();
                util::act(Some(t("Saved").into()), async move { api::post(&format!("/user/{id}/settings/main"), body).await }, move |_| {
                    f3.saved();
                    if id == session::user_id() {
                        rt::spawn_local(async {
                            let _ = rt::run(session::refresh()).await;
                        });
                    }
                });
            });
            form_page(&form, &spec, None, None, save)
        },
    );
    slot.widget().clone().upcast()
}

fn password(id: i64, me: bool) -> gtk::Widget {
    let slot = util::Slot::new();
    util::load(&slot, move || async move { api::get(&format!("/user/{id}/settings/password"), &[]).await.map(|v| v.b("hasPassword")) }, move |has| {
        let col = util::vbox(12);
        util::margins(&col, 16, 16, 120);
        col.append(&util::label(if has { t("Change the password used for signing in with email.") } else { t("This account has no Seerr password yet. Set one to allow email sign-in.") }, &["dim-label"]));
        let current = gtk::PasswordEntry::builder().show_peek_icon(true).build();
        if has && me {
            col.append(&util::labelled(t("Current password"), &current));
        }
        let n1 = gtk::PasswordEntry::builder().show_peek_icon(true).build();
        col.append(&util::labelled(t("New password (8+ characters)"), &n1));
        let n2 = gtk::PasswordEntry::builder().show_peek_icon(true).build();
        col.append(&util::labelled(t("Repeat new password"), &n2));
        let save = util::button(t("Save password"), &["suggested-action", "pill"]);
        save.set_sensitive(false);
        col.append(&save);
        let check = {
            let (n1, n2, save) = (n1.clone(), n2.clone(), save.clone());
            move || {
                let ok = n1.text().len() >= 8 && n1.text() == n2.text();
                save.set_sensitive(ok);
                if !n2.text().is_empty() && n1.text() != n2.text() {
                    n2.add_css_class("error");
                } else {
                    n2.remove_css_class("error");
                }
            }
        };
        let c = check.clone();
        n1.connect_changed(move |_| c());
        n2.connect_changed(move |_| check());
        save.connect_clicked(move |_| {
            let cur = current.text().to_string();
            let body = json!({"currentPassword": if cur.is_empty() { Value::Null } else { Value::from(cur) }, "newPassword": n1.text().as_str(), "confirmPassword": n2.text().as_str()});
            let (a, b, c) = (current.clone(), n1.clone(), n2.clone());
            util::act(Some(t("Password saved").into()), async move { api::post(&format!("/user/{id}/settings/password"), body).await }, move |_| {
                a.set_text("");
                b.set_text("");
                c.set_text("");
            });
        });
        util::scroll(&util::clamp(&col)).upcast()
    });
    slot.widget().clone().upcast()
}

/// Seerr's notification events (bit flags).
pub fn notification_types() -> Vec<(i64, &'static str)> {
    vec![
        (2, t("Request pending approval")), (128, t("Request automatically approved")), (4, t("Request approved")), (64, t("Request declined")), (8, t("Request available")),
        (16, t("Request processing failed")), (4096, t("Request automatically submitted")), (256, t("Issue reported")), (512, t("Issue comment")), (1024, t("Issue resolved")), (2048, t("Issue reopened")),
    ]
}

fn discord_ok(id: &str) -> bool {
    (17..=20).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit())
}

fn notifications(id: i64) -> gtk::Widget {
    let slot = util::Slot::new();
    util::load(&slot, move || async move { api::get(&format!("/user/{id}/settings/notifications"), &[]).await }, move |n| {
        let mut agents: Vec<(&str, &str)> = vec![];
        if n.b("emailEnabled") {
            agents.push(("email", t("Email")));
        }
        if n.b("discordEnabled") {
            agents.push(("discord", t("Discord")));
        }
        agents.push(("pushbullet", t("Pushbullet")));
        agents.push(("pushover", t("Pushover")));
        if n.b("telegramEnabled") {
            agents.push(("telegram", t("Telegram")));
        }
        if n.b("webPushEnabled") {
            agents.push(("webpush", t("Web push")));
        }
        // As Seerr's own page: an agent the server has switched off offers none of its fields.
        let mut hide = vec!["emailEnabled", "discordEnabled", "telegramEnabled", "webPushEnabled", "notificationTypes", "telegramBotUsername", "discordEnabledTypes", "discordIds"];
        if !n.b("emailEnabled") {
            hide.push("pgpKey");
        }
        if !n.b("telegramEnabled") {
            hide.extend(["telegramChatId", "telegramMessageThreadId", "telegramSendSilently"]);
        }
        let spec = Spec::default()
            .hide(&hide)
            .labels(&[("pgpKey", t("PGP public key (email)")), ("telegramChatId", t("Telegram chat ID")), ("telegramMessageThreadId", t("Telegram thread ID")), ("telegramSendSilently", t("Telegram: send silently")), ("pushoverSound", t("Pushover sound")),
                ("pushbulletAccessToken", t("Pushbullet access token")), ("pushoverApplicationToken", t("Pushover application token")), ("pushoverUserKey", t("Pushover user key"))])
            .also(&["pgpKey", "pushbulletAccessToken", "pushoverApplicationToken", "pushoverUserKey", "pushoverSound", "telegramChatId", "telegramMessageThreadId", "telegramSendSilently"])
            .multiline(&["pgpKey"])
            .types(&[("pgpKey", "string"), ("pushbulletAccessToken", "string"), ("pushoverApplicationToken", "string"), ("pushoverUserKey", "string"), ("pushoverSound", "string"), ("telegramChatId", "string"), ("telegramMessageThreadId", "string"), ("telegramSendSilently", "bool")]);
        let form = Form::new(n.clone());
        let save = jsonform::save_button(&form, t("Save changes"));
        let extra = util::vbox(12);
        // Discord user IDs for mentions: 17 to 20 digits each, as Seerr checks them.
        let bad = Rc::new(Cell::new(false));
        if n.b("discordEnabled") && n.get("discordIds").is_some() {
            let ids: Vec<String> = n.a("discordIds").iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect();
            let e = gtk::Entry::builder().text(ids.join(", ")).build();
            extra.append(&util::labelled(t("Discord user IDs"), &e));
            let help = util::label(t("Your Discord user ID, so Seerr can mention you. Separate several with commas."), &["caption", "dim-label"]);
            extra.append(&help);
            let (form, bad, save) = (form.clone(), bad.clone(), save.clone());
            e.connect_changed(move |e| {
                let ids: Vec<String> = e.text().split([',', ' ', '\n']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                let b = ids.iter().any(|i| !discord_ok(i));
                bad.set(b);
                help.set_text(if b { t("Each ID must be a Discord user ID: 17 to 20 digits.") } else { t("Your Discord user ID, so Seerr can mention you. Separate several with commas.") });
                if b {
                    help.add_css_class("error");
                } else {
                    help.remove_css_class("error");
                }
                form.mark("discordIds", e, !b);
                form.set("discordIds", json!(ids));
                save.set_sensitive(form.dirty.get() && !b);
            });
        }
        if let Some(bot) = n.s("telegramBotUsername") {
            extra.append(&util::label(&f("Start a chat with @{a0} on Telegram, then send /my_id to get your chat ID.", &[("a0", &bot as &dyn std::fmt::Display)]), &["caption"]));
        }
        if !agents.is_empty() {
            extra.append(&util::label(t("Notify me about"), &["heading", "accent"]));
            let tabs = adw::ViewStack::new();
            tabs.set_vhomogeneous(false);
            for (key, label) in &agents {
                let b = util::vbox(0);
                let offered: Vec<(i64, &str)> = if *key == "discord" { notification_types().into_iter().filter(|(bit, _)| n.i("discordEnabledTypes") & bit != 0).collect() } else { notification_types() };
                if offered.is_empty() {
                    b.append(&util::label(t("Your server's Discord agent sends no events that can mention you."), &["dim-label"]));
                }
                let path = format!("notificationTypes.{key}");
                for (bit, l) in offered {
                    let cb = gtk::CheckButton::with_label(l);
                    util::wrap_check(&cb);
                    cb.set_active(form.get(&path).as_i64().unwrap_or(0) & bit != 0);
                    let (form, path) = (form.clone(), path.clone());
                    cb.connect_toggled(move |cb| {
                        let cur = form.get(&path).as_i64().unwrap_or(0);
                        form.set(&path, json!(if cb.is_active() { cur | bit } else { cur & !bit }));
                    });
                    b.append(&cb);
                }
                tabs.add_titled(&b, Some(key), label);
            }
            let s = util::chip_row(&stack_chips(&tabs));
            extra.append(&s);
            extra.append(&tabs);
        }
        let (f2, bad2) = (form.clone(), bad.clone());
        save.connect_clicked(move |_| {
            if bad2.get() {
                return;
            }
            let body = f2.value();
            let f3 = f2.clone();
            util::act(Some(t("Saved").into()), async move { api::post(&format!("/user/{id}/settings/notifications"), body).await }, move |_| f3.saved());
        });
        form_page(&form, &spec, Some(t("Agents your server has turned on, and which events reach you through each.")), Some(extra.upcast()), save)
    });
    slot.widget().clone().upcast()
}

fn permissions(id: i64, read_only: bool) -> gtk::Widget {
    let slot = util::Slot::new();
    util::load(&slot, move || async move { api::get(&format!("/user/{id}/settings/permissions"), &[]).await?.io("permissions").ok_or_else(|| api::unread(200)) }, move |initial| {
        let col = util::vbox(10);
        util::margins(&col, 12, 16, 120);
        if read_only {
            col.append(&util::label(t("Only another admin can change your permissions."), &["dim-label"]));
        }
        let value = Rc::new(Cell::new(initial));
        let save = util::button(t("Save permissions"), &["suggested-action", "pill"]);
        save.set_halign(gtk::Align::End);
        save.set_sensitive(false);
        let (v2, s2) = (value.clone(), save.clone());
        let base = Rc::new(Cell::new(initial));
        let b2 = base.clone();
        col.append(&permission_editor(value.clone(), !read_only, Rc::new(move || s2.set_sensitive(v2.get() != b2.get()))));
        if !read_only {
            col.append(&save);
        }
        save.connect_clicked(move |s| {
            let v = value.get();
            let (s, base) = (s.clone(), base.clone());
            util::act(Some(t("Permissions saved").into()), async move { api::post(&format!("/user/{id}/settings/permissions"), json!({"permissions": v})).await }, move |_| {
                base.set(v);
                s.set_sensitive(false);
            });
        });
        util::scroll(&util::clamp(&col)).upcast()
    });
    slot.widget().clone().upcast()
}
