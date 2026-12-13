// SPDX-License-Identifier: GPL-3.0-only
//! The tabs on the floating glass bar (MainScreen.kt): Discover, Search, Requests, Issues and More,
//! with your picture at the top right opening You.

use std::rc::Rc;

use adw::prelude::*;

use crate::api::models::perm;
use crate::api::{self, J};
use crate::data::session;
use crate::i18n::t;
use crate::rt;
use crate::ui::window::Window;
use crate::ui::{discover, issues, more, requests, search, util, you};

/// The SEERR/CTRL wordmark of the Ctrl apps.
fn wordmark() -> gtk::Box {
    let b = util::hbox(0);
    let a = gtk::Label::new(Some("SEERR"));
    a.add_css_class("wordmark");
    let c = gtk::Label::new(Some("/CTRL"));
    c.add_css_class("wordmark");
    c.add_css_class("wordmark-accent");
    b.append(&a);
    b.append(&c);
    b
}

/// Your picture (initials until it loads), with a dot when connected; opens You.
pub fn profile_button(win: &Window) -> gtk::Button {
    let me = session::me();
    let name = session::display_name();
    let av = crate::ui::img::avatar(session::avatar(me.s("avatar").as_deref()), &name, 34);
    let b = gtk::Button::builder().child(&av).css_classes(["flat", "circular", "profile-button"]).tooltip_text(t("You")).build();
    let w = win.clone();
    b.connect_clicked(move |_| w.push(&you::page(&w)));
    b
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let stack = adw::ViewStack::new();
    let show_issues = session::can_any(&[perm::MANAGE_ISSUES, perm::VIEW_ISSUES, perm::CREATE_ISSUES]);
    let mut tabs: Vec<(&str, &str, &str, gtk::Widget)> = vec![
        ("discover", t("Discover"), "seerr-compass-symbolic", discover::view(win)),
        ("search", t("Search"), "system-search-symbolic", search::view(win)),
        ("requests", t("Requests"), "seerr-film-symbolic", requests::view(win, None)),
    ];
    if show_issues {
        tabs.push(("issues", t("Issues"), "seerr-issue-symbolic", issues::view(win)));
    }
    tabs.push(("more", t("More"), "view-more-horizontal-symbolic", more::view(win)));
    let mut headers = vec![];
    for (name, title, icon, content) in &tabs {
        let h = adw::HeaderBar::new();
        h.set_title_widget(Some(&adw::WindowTitle::new(title, "")));
        h.pack_start(&wordmark());
        h.pack_end(&profile_button(win));
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&h);
        tv.set_content(Some(content));
        stack.add_titled_with_icon(&tv, Some(name), title, icon);
        headers.push(h);
    }
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Narrow).build();
    let bar = util::hbox(0);
    bar.add_css_class("ctrl-tabbar");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    bar.append(&switcher);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    overlay.add_overlay(&bar);
    // Tablets, foldables and landscape: the tabs move to the header, the floating bar goes.
    let wide = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 700.0, adw::LengthUnit::Sp));
    wide.add_setter(&bar, "visible", Some(&false.to_value()));
    for (h, (_, title, _, _)) in headers.iter().zip(tabs.iter()) {
        let top = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).visible(false).build();
        let name = adw::WindowTitle::new(title, "");
        let tb = util::hbox(0);
        tb.append(&name);
        tb.append(&top);
        h.set_title_widget(Some(&tb));
        wide.add_setter(&top, "visible", Some(&true.to_value()));
        wide.add_setter(&name, "visible", Some(&false.to_value()));
    }
    win.widget().add_breakpoint(wide);
    // Badges: requests to approve, open issues.
    let badges: Rc<dyn Fn()> = {
        let stack = stack.clone();
        Rc::new(move || {
            let st = stack.clone();
            rt::spawn_local(async move {
                let manager = session::can(&[perm::MANAGE_REQUESTS]);
                let issues = session::can(&[perm::MANAGE_ISSUES]);
                let (p, i) = rt::run(async move {
                    let p = if manager { api::get("/request/count", &[]).await.map(|v| v.i("pending")).unwrap_or(0) } else { 0 };
                    let i = if issues { api::get("/issue/count", &[]).await.map(|v| v.i("open")).unwrap_or(0) } else { 0 };
                    (p, i)
                })
                .await;
                if let Some(c) = st.child_by_name("requests") {
                    st.page(&c).set_badge_number(p as u32);
                }
                if let Some(c) = st.child_by_name("issues") {
                    st.page(&c).set_badge_number(i as u32);
                }
            });
        })
    };
    badges();
    win.add_refresher(badges);
    win.set_tabs(Some(stack.clone()));
    // For checking screens on a device: SEERRCTRL_TAB=requests, SEERRCTRL_PAGE=you|settings|…
    if let Ok(tab) = std::env::var("SEERRCTRL_TAB") {
        stack.set_visible_child_name(&tab);
    }
    if let Ok(p) = std::env::var("SEERRCTRL_PAGE") {
        let w = win.clone();
        gtk::glib::idle_add_local_once(move || crate::ui::debug_page(&w, &p));
    }
    // Back on a tab other than Discover goes to Discover first (as on Android).
    adw::NavigationPage::builder().title("SeerrCtrl").tag("home").child(&overlay).build()
}
