// SPDX-License-Identifier: GPL-3.0-only
//! The tabs on the floating pill tab bar (MainScreen.kt): Discover, Search, Requests, Issues and More,
//! with your picture at the top right opening You.

use std::rc::Rc;

use adw::prelude::*;

use crate::ui::fold::Fold;
use crate::api::models::perm;
use crate::api::{self, J};
use crate::data::session;
use crate::i18n::t;
use crate::rt;
use crate::ui::window::Window;
use crate::ui::{discover, issues, more, requests, search, util, you};

/// The wordmark (CtrlWordmark): "SeerrCtrl" in the title-small size, in the muted tone.
fn wordmark() -> gtk::Label {
    let l = gtk::Label::new(Some("SeerrCtrl"));
    l.add_css_class("wordmark");
    l.set_xalign(0.0);
    l
}

/// Your picture (initials until it loads), with an accent dot when connected; opens You.
pub fn profile_button(win: &Window) -> gtk::Button {
    let me = session::me();
    let name = session::display_name();
    let av = crate::ui::img::avatar(session::avatar(me.s("avatar").as_deref()), &name, 44);
    let o = gtk::Overlay::new();
    o.set_child(Some(&av));
    if session::configured() {
        let dot = gtk::Box::builder().css_classes(["profile-dot"]).halign(gtk::Align::End).valign(gtk::Align::End).build();
        o.add_overlay(&dot);
    }
    let b = gtk::Button::builder().child(&o).css_classes(["flat", "circular", "profile-button"]).tooltip_text(t("You")).valign(gtk::Align::Center).build();
    // (Else a screen reader says only the initials.)
    b.update_property(&[gtk::accessible::Property::Label(t("You"))]);
    let w = win.clone();
    b.connect_clicked(move |_| w.push(&you::page(&w)));
    b
}

/// The floating tab bar (CtrlBottomBar): a pill only as wide as its tabs, centred, in the see-through
/// bar tone with a thin edge and a soft shadow. The selected tab is a soft pill of a deeper accent tone
/// with its icon and name; the others show just their icon. Badges follow the stack's badge numbers.
fn tab_bar(stack: &adw::ViewStack, tabs: &[(&'static str, &'static str, &'static str)]) -> gtk::Box {
    let bar = util::hbox(2);
    bar.add_css_class("ctrl-tabbar");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    let mut parts: Vec<(&'static str, gtk::Button, gtk::Image, gtk::Label)> = vec![];
    for (name, title, icon_name) in tabs {
        let img = gtk::Image::from_icon_name(icon_name);
        let badge = gtk::Label::builder().css_classes(["tab-badge"]).halign(gtk::Align::End).valign(gtk::Align::Start).visible(false).build();
        let io = gtk::Overlay::new();
        io.set_child(Some(&img));
        io.add_overlay(&badge);
        if let Some(page) = stack.child_by_name(name).map(|c| stack.page(&c)) {
            let set = {
                let badge = badge.clone();
                move |p: &adw::ViewStackPage| {
                    let n = p.badge_number();
                    badge.set_label(&if n > 99 { "99+".to_string() } else { n.to_string() });
                    badge.set_visible(n > 0);
                }
            };
            set(&page);
            page.connect_badge_number_notify(set);
        }
        // The selected tab's name shows only when it fits whole (CtrlBottomBar); where it doesn't (Dutch
        // and French with five tabs, large text) the tab shows just its icon, never a cut-off name.
        let label = gtk::Label::builder().label(*title).css_classes(["ctrl-tab-label"]).build();
        let inner = util::hbox(8);
        inner.set_halign(gtk::Align::Center);
        inner.append(&io);
        inner.append(&label);
        let b = gtk::Button::builder().child(&inner).css_classes(["ctrl-tab"]).tooltip_text(*title).build();
        b.update_property(&[gtk::accessible::Property::Label(title)]);
        let (st, n) = (stack.clone(), *name);
        b.connect_clicked(move |_| {
            if st.visible_child_name().as_deref() != Some(n) {
                util::haptic(crate::haptic::TOUCH);
            } else if let Some(page) = st.visible_child() {
                // The tab you are on: back to the top of its list.
                to_top(&page);
            }
            st.set_visible_child_name(n);
        });
        bar.append(&b);
        parts.push((name, b, img, label));
    }
    let parts = std::rc::Rc::new(parts);
    let update = {
        let (parts, bar) = (parts.clone(), bar.downgrade());
        move |st: &adw::ViewStack| {
            let cur = st.visible_child_name();
            for (name, b, img, label) in parts.iter() {
                let sel = cur.as_deref() == Some(*name);
                if sel {
                    b.add_css_class("selected");
                } else {
                    b.remove_css_class("selected");
                }
                img.set_pixel_size(if sel { 18 } else { 21 });
                label.set_visible(sel);
                b.set_has_tooltip(!sel);
            }
            if let Some(bar) = bar.upgrade() {
                fit_selected_label(&bar, &parts);
            }
        }
    };
    update(stack);
    stack.connect_visible_child_name_notify(update);
    // Once the window has its width: the first check above ran before it had one.
    {
        let parts = parts.clone();
        bar.connect_map(move |bar| {
            let (bar, parts) = (bar.downgrade(), parts.clone());
            gtk::glib::idle_add_local_once(move || {
                if let Some(bar) = bar.upgrade() {
                    fit_selected_label(&bar, &parts);
                }
            });
        });
    }
    bar
}

/// Hides the selected tab's name when the bar with it, 20 px gutters (its CSS margins, which measure()
/// counts) included, would be wider than the window.
fn fit_selected_label(bar: &gtk::Box, parts: &[(&'static str, gtk::Button, gtk::Image, gtk::Label)]) {
    let Some(sel) = parts.iter().find(|p| p.1.has_css_class("selected")) else { return };
    // The window's width (the bar's parent is its own blur wrapper, as wide as the bar itself).
    let room = bar.root().map(|r| r.width()).unwrap_or(0);
    if room <= 0 {
        return;
    }
    sel.3.set_visible(true);
    let (_, natural, _, _) = bar.measure(gtk::Orientation::Horizontal, -1);
    if natural > room {
        sel.3.set_visible(false);
    }
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let stack = adw::ViewStack::new();
    stack.set_vhomogeneous(false);
    let show_issues = session::can_any(&[perm::MANAGE_ISSUES, perm::VIEW_ISSUES, perm::CREATE_ISSUES]);
    let mut tabs: Vec<(&'static str, &'static str, &'static str, gtk::Widget)> = vec![
        ("discover", t("Discover"), "seerr-compass-symbolic", discover::view(win)),
        ("search", t("Search"), "system-search-symbolic", search::view(win)),
        ("requests", t("Requests"), "seerr-film-symbolic", requests::view(win, None)),
    ];
    if show_issues {
        tabs.push(("issues", t("Issues"), "seerr-issue-symbolic", issues::view(win)));
    }
    tabs.push(("more", t("More"), "view-more-horizontal-symbolic", more::view(win)));
    let mut switchers = vec![];
    for (name, title, icon, content) in &tabs {
        // TabTitle: the wordmark and your picture on top, then the tab's name in 24 semibold.
        let head = util::vbox(0);
        let top = util::hbox(0);
        top.add_css_class("seerr-top");
        let wm = wordmark();
        wm.set_hexpand(true);
        top.append(&wm);
        // Tablets, foldables and landscape: the tabs move up here, the floating bar goes.
        let sw = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).visible(false).build();
        top.append(&sw);
        top.append(&profile_button(win));
        head.append(&top);
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&head);
        // On its side the title scrolls away with the page.
        let fold = content.downcast_ref::<Fold>().cloned().unwrap_or_else(|| Fold::new(&util::vbox(0), content));
        let big = util::line(title, &["tab-title"]);
        // (With the keyboard open on a phone on its side the search field stands at the top.)
        crate::ui::room::only_with(win.widget(), &big);
        fold.head().prepend(&big);
        tv.set_content(Some(&fold));
        stack.add_titled_with_icon(&tv, Some(name), title, icon);
        switchers.push(sw);
    }
    let bar = tab_bar(&stack, &tabs.iter().map(|(n, t, i, _)| (*n, *t, *i)).collect::<Vec<_>>());
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    // The bar floats over the page with the page blurred behind it (blurbar.rs), as in the other Ctrl
    // apps: unblurred, posters and buttons showed sharp through the bar and its icons were hard to read.
    let bar = crate::ui::blurbar::BlurBar::new(&bar, &stack, 999.0, false);
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    // The open tab's list scrolls under the bar: the bar follows it with the blur it has and blurs
    // again when it stops (blurbar v5 tracker), instead of a GPU round trip every frame.
    {
        let st = stack.clone();
        let cache: std::cell::RefCell<Option<(String, gtk::glib::WeakRef<gtk::ScrolledWindow>)>> = Default::default();
        bar.set_tracker(move || {
            let name = st.visible_child_name()?.to_string();
            let known = cache.borrow().as_ref().filter(|(n, _)| *n == name).and_then(|(_, w)| w.upgrade()).filter(|sw| sw.is_mapped());
            let sw = match known {
                Some(sw) => sw,
                None => {
                    let sw = vertical_scroller(&st.visible_child()?)?;
                    cache.replace(Some((name.clone(), sw.downgrade())));
                    sw
                }
            };
            let key = name.bytes().fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64));
            Some((0.0, -sw.vadjustment().value(), key))
        });
    }
    overlay.add_overlay(&bar);
    crate::ui::room::bar(win.widget(), &bar);
    let wide = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 700.0, adw::LengthUnit::Sp));
    wide.add_setter(&bar, "visible", Some(&false.to_value()));
    for sw in &switchers {
        wide.add_setter(sw, "visible", Some(&true.to_value()));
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
    if let Ok(tab) = crate::hook!("SEERRCTRL_TAB") {
        stack.set_visible_child_name(&tab);
    }
    if let Ok(p) = crate::hook!("SEERRCTRL_PAGE") {
        let w = win.clone();
        gtk::glib::idle_add_local_once(move || crate::ui::debug_page(&w, &p));
    }
    // SEERRCTRL_TEST_SOAK=<secs> (testhooks builds): every few seconds the next tab or screen, for long runs.
    #[cfg(feature = "testhooks")]
    {
        use crate::ui::soak::Step;
        let mut steps: Vec<Step> = vec![];
        for tab in ["discover", "search", "requests", "issues", "more"] {
            let s = stack.clone();
            steps.push((tab, Rc::new(move || s.set_visible_child_name(tab))));
        }
        for p in ["you", "settings", "admin", "users", "blocklist", "usersettings", "admin:jobs", "movie/103", "tv/104",
            "person/1", "collection/9", "issue/1", "user/1", "calendar", "pushsetup", "admin:general", "admin:users", "admin:network", "admin:mediaserver", "admin:metadata", "admin:services",
            "admin:notifications", "admin:discover", "admin:logs", "admin:about", "admin:overrides", "req:movie/103", "req:tv/104", "manage:movie/103", "report:tv/104", "filters:movie", "filters:tv"] {
            let w = win.clone();
            steps.push((p, Rc::new(move || crate::ui::debug_page(&w, p))));
        }
        crate::ui::soak::start(win.widget(), "SEERRCTRL_TEST_SOAK", "SEERRCTRL_TEST_FONT", steps);
    }
    // SEERRCTRL_TEST_FRAMES=12 (testhooks builds): after 12 s, scrolls the open tab's list for 4 s and prints
    // the frame times.
    #[cfg(feature = "testhooks")]
    crate::ui::frametest::schedule(&stack, "SEERRCTRL_TEST_FRAMES");
    // Back on a tab other than Discover goes to Discover first (as on Android).
    no_text_focus(&stack);
    adw::NavigationPage::builder().title("SeerrCtrl").tag("home").child(&overlay).build()
}

/// Opening a tab, or the window, never puts the cursor in a search field (that would pop up the
/// keyboard), as on Android; tapping the field does.
fn no_text_focus(stack: &adw::ViewStack) {
    fn clear(w: &impl IsA<gtk::Widget>) {
        if let Some(r) = w.root()
            && r.focus().is_some_and(|f| f.is::<gtk::Text>())
        {
            r.set_focus(None::<&gtk::Widget>);
        }
    }
    stack.connect_visible_child_name_notify(clear);
    stack.connect_map(|s| {
        let w = s.downgrade();
        gtk::glib::idle_add_local_once(move || {
            if let Some(s) = w.upgrade() {
                clear(&s);
            }
        });
    });
}
/// The first list on screen that scrolls up and down in `w`.
fn vertical_scroller(w: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    if let Some(sw) = w.downcast_ref::<gtk::ScrolledWindow>() {
        if sw.is_mapped() && sw.vscrollbar_policy() != gtk::PolicyType::Never {
            return Some(sw.clone());
        }
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        if ch.is_mapped() {
            if let Some(sw) = vertical_scroller(&ch) {
                return Some(sw);
            }
        }
        c = ch.next_sibling();
    }
    None
}

/// Scrolls the tab's main list back to its top (a tap on the tab that is already open): the first
/// scrolled list on screen under `page` that isn't at its top. Animated over a quarter of a second;
/// at once when animations are off or the way is long. At the top already: nothing happens.
///
/// A tab with no scrolled list under it at all says so in the log: either it is one fixed page, or the
/// handler was given a stack that doesn't hold the tabs' pages and does nothing (MapsCtrl 1.0.11).
fn to_top(page: &gtk::Widget) {
    use adw::prelude::*;
    let mut lists = 0;
    let mut queue = std::collections::VecDeque::from([page.clone()]);
    while let Some(w) = queue.pop_front() {
        if !w.is_mapped() {
            continue;
        }
        if let Some(sc) = w.downcast_ref::<gtk::ScrolledWindow>() {
            lists += 1;
            let adj = sc.vadjustment();
            let from = adj.value();
            if from > adj.lower() {
                let animate = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) && from - adj.lower() < 20.0 * adj.page_size().max(1.0);
                if animate {
                    let (a2, to) = (adj.clone(), adj.lower());
                    let target = adw::CallbackAnimationTarget::new(move |v| a2.set_value(v));
                    adw::TimedAnimation::builder().widget(sc).value_from(from).value_to(to).duration(250).easing(adw::Easing::EaseOutCubic).target(&target).build().play();
                } else {
                    adj.set_value(adj.lower());
                }
                return;
            }
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            queue.push_back(x);
        }
    }
    if lists == 0 {
        gtk::glib::g_warning!("tab-to-top", "no scrolled list under the open tab: nothing to scroll");
    }
}
