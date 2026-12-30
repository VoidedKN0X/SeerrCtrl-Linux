// SPDX-License-Identifier: GPL-3.0-only
//! Building blocks the screens share (Common.kt, CtrlComponents.kt): loading, errors, actions with
//! a toast, poster cards and rows, status pills, settings-style groups.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::api::models::{MediaStatus, Tile};
use crate::data::{prefs, session};
use crate::i18n::t;
use crate::rt;
use crate::ui::window::Window;

/// An error in words: what the server said, or why it couldn't be reached.
pub fn err_text(e: &anyhow::Error) -> String {
    if let Some(a) = e.downcast_ref::<crate::api::ApiError>() {
        return a.message.clone();
    }
    let s = crate::plain::cause(&format!("{e:#}"));
    if s.is_empty() { t("Something went wrong").into() } else { s }
}

pub fn toast(text: &str) {
    if let Some(w) = Window::current() {
        w.toast(text);
    }
}

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// A name as a heading: at most three lines, then "…".
pub fn heading(text: &str, class: &str) -> gtk::Label {
    let l = label(text, &[class]);
    l.set_lines(3);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l
}

/// One line, cut with "…" when too long.
pub fn line(text: &str, classes: &[&str]) -> gtk::Label {
    let l = label(text, classes);
    l.set_wrap(false);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn margins(w: &impl IsA<gtk::Widget>, top: i32, side: i32, bottom: i32) {
    w.set_margin_top(top);
    w.set_margin_bottom(bottom);
    w.set_margin_start(side);
    w.set_margin_end(side);
}

pub fn button(text: &str, classes: &[&str]) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    crate::ui::fit::button(&b);
    for c in classes {
        b.add_css_class(c);
    }
    b
}

pub fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.set_tooltip_text(Some(tooltip));
    b.add_css_class("flat");
    b
}

/// A button with an icon before its label.
pub fn icon_text_button(icon: &str, text: &str, classes: &[&str]) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_child(Some(&adw::ButtonContent::builder().icon_name(icon).label(text).build()));
    crate::ui::fit::button(&b);
    for c in classes {
        b.add_css_class(c);
    }
    b
}

/// The square button the Ctrl apps use for page actions.
pub fn square(icon: &str, tooltip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.set_tooltip_text(Some(tooltip));
    b.add_css_class("ctrl-square");
    b
}

/// A status word in capitals with a small square dot in its colour.
pub fn pill(text: &str, class: &str) -> gtk::Box {
    let b = hbox(6);
    b.add_css_class("ctrl-pill");
    b.add_css_class(class);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("ctrl-dot");
    dot.set_valign(gtk::Align::Center);
    b.append(&dot);
    // (Large text: more lines instead of a page wider than the screen.)
    b.append(&gtk::Label::builder().label(text.to_uppercase()).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).xalign(0.0).build());
    b.set_halign(gtk::Align::Start);
    b
}

pub fn media_pill(s: MediaStatus, is4k: bool) -> Option<gtk::Box> {
    let c = s.css()?;
    Some(pill(&if is4k { format!("4K {}", s.label()) } else { s.label().to_string() }, c))
}

pub fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let s = gtk::ScrolledWindow::new();
    s.set_hscrollbar_policy(gtk::PolicyType::Never);
    s.set_vexpand(true);
    s.set_child(Some(child));
    s
}

pub fn clamp(child: &impl IsA<gtk::Widget>) -> adw::Clamp {
    adw::Clamp::builder().maximum_size(760).tightening_threshold(600).child(child).build()
}

/// The title of a top bar: up to three lines at large text, two else, then "…". A word that alone is wider than the room
/// the buttons leave gets smaller letters first, and breaks only when they'd be too small. `bar`: what stands in the bar.
pub fn title_fits(title: &gtk::Label, bar: &adw::HeaderBar) {
    fn fit(l: &gtk::Label, room: i32) {
        use gtk::pango::{AttrFloat, AttrList, EllipsizeMode, WrapMode};
        l.set_attributes(None);
        if room <= 0 {
            return;
        }
        l.set_lines(if gtk::Settings::default().is_some_and(|s| s.gtk_xft_dpi() > 98304) { 3 } else { 2 });
        l.set_ellipsize(EllipsizeMode::None);
        l.set_wrap_mode(WrapMode::Word);
        let mut scale = 1.0;
        for _ in 0..3 {
            let word = l.measure(gtk::Orientation::Horizontal, -1).0;
            if word <= room {
                break;
            }
            scale = f64::max(scale * room as f64 / word as f64 * 0.98, 0.65);
            let small = AttrList::new();
            small.insert(AttrFloat::new_scale(scale));
            l.set_attributes(Some(&small));
        }
        l.set_wrap_mode(WrapMode::WordChar);
        l.set_ellipsize(EllipsizeMode::End);
    }
    // (The bar's own padding, and the gaps between what stands in it.)
    fn beside(l: &gtk::Label, bar: &adw::HeaderBar) -> i32 {
        fn walk(w: &gtk::Widget, title: &gtk::Widget) -> i32 {
            if w == title || !w.is_visible() {
                return 0;
            }
            if w.is::<gtk::Button>() || w.is::<gtk::MenuButton>() {
                return w.measure(gtk::Orientation::Horizontal, -1).1 + 7;
            }
            let (mut sum, mut c) = (0, w.first_child());
            while let Some(x) = c {
                sum += walk(&x, title);
                c = x.next_sibling();
            }
            sum
        }
        walk(bar.upcast_ref(), l.upcast_ref()) + 40
    }
    let b = bar.downgrade();
    let again = move |l: &gtk::Label, width: i32| {
        if let Some(b) = b.upgrade().filter(|_| width > 0) {
            fit(l, width - beside(l, &b));
        }
    };
    let b2 = again.clone();
    crate::ui::fit::when_sized(title, move |l, width| again(l, width));
    title.connect_label_notify(move |l| {
        if l.is_mapped() {
            b2(l, l.root().map_or(0, |r| r.width()));
        }
    });
}

/// Smaller letters when the widest word of `l` is wider than `room`.
pub fn word_fits(l: &gtk::Label, room: i32) {
    l.set_attributes(None);
    l.set_wrap_mode(gtk::pango::WrapMode::Word);
    let mut scale = 1.0;
    for _ in 0..3 {
        let word = l.measure(gtk::Orientation::Horizontal, -1).0;
        if word <= room || room <= 0 {
            break;
        }
        scale = f64::max(scale * room as f64 / word as f64 * 0.98, 0.65);
        let small = gtk::pango::AttrList::new();
        small.insert(gtk::pango::AttrFloat::new_scale(scale));
        l.set_attributes(Some(&small));
    }
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
}

/// A sub screen's top bar (CtrlBackBar / BackBar in Common.kt): a 44 square back button with a thin
/// edge, the title in bold on the left with an optional mono subtitle under it, and the screen's own
/// actions on the right.
#[derive(Clone)]
pub struct BackBar {
    pub hb: adw::HeaderBar,
    pub back: gtk::Button,
    title: gtk::Label,
    subtitle: gtk::Label,
}

impl BackBar {
    pub fn new(title: &str) -> BackBar {
        let hb = adw::HeaderBar::builder().show_back_button(false).show_start_title_buttons(false).show_end_title_buttons(false).css_classes(["ctrl-backbar"]).build();
        hb.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        let back = gtk::Button::builder().icon_name("go-previous-symbolic").tooltip_text(t("Back")).css_classes(["ctrl-square"]).valign(gtk::Align::Center).action_name("navigation.pop").build();
        hb.pack_start(&back);
        let tl = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["back-title"]).build();
        let sl = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["back-sub"]).visible(false).build();
        let tb = vbox(0);
        tb.set_valign(gtk::Align::Center);
        tb.append(&tl);
        tb.append(&sl);
        hb.pack_start(&super::title_slot::Slot::around(&tb));
        title_fits(&tl, &hb);
        let me = BackBar { hb, back, title: tl, subtitle: sl };
        me.set_title(title);
        me
    }

    pub fn set_title(&self, text: &str) {
        self.title.set_label(text);
        self.title.set_visible(!text.is_empty());
    }

    pub fn set_subtitle(&self, text: &str) {
        self.subtitle.set_label(text);
        self.subtitle.set_visible(!text.is_empty());
    }

    /// Hides the title (and subtitle): the screen shows its own.
    pub fn set_show_title(&self, on: bool) {
        if let Some(p) = self.title.parent() {
            p.set_visible(on);
        }
    }

    /// The screen's own actions, on the right (the last one added sits furthest left).
    pub fn pack_end(&self, w: &impl IsA<gtk::Widget>) {
        self.hb.pack_end(w);
    }

    /// Android puts every action on the right; kept for callers that add a leading action.
    pub fn pack_start(&self, w: &impl IsA<gtk::Widget>) {
        self.hb.pack_end(w);
    }
}

/// A page with Android's back bar and `child` under it. The bar's title follows the page's title;
/// the back button shows only when there is a page to go back to.
pub fn page(title: &str, child: &impl IsA<gtk::Widget>) -> (adw::NavigationPage, BackBar) {
    let bar = BackBar::new(title);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&bar.hb);
    tv.set_content(Some(child));
    let p = adw::NavigationPage::builder().title(title).child(&tv).build();
    let b = bar.clone();
    p.connect_title_notify(move |p| b.set_title(&p.title()));
    let b = bar.clone();
    p.connect_showing(move |p| {
        let has_prev = p.parent().and_downcast::<adw::NavigationView>().is_some_and(|nv| nv.previous_page(p).is_some());
        b.back.set_visible(has_prev);
    });
    (p, bar)
}

/// A light haptic tick through feedbackd (Phosh's haptics), like Android's HapticFeedback.
pub fn haptic(event: &'static str) {
    crate::haptic::haptic(crate::app_id(), event);
}

pub fn spinner() -> gtk::Widget {
    let s = adw::Spinner::new();
    s.set_size_request(40, 40);
    s.set_halign(gtk::Align::Center);
    s.set_valign(gtk::Align::Center);
    s.set_vexpand(true);
    s.set_margin_top(24);
    s.set_margin_bottom(24);
    s.upcast()
}

pub fn empty(icon: &str, text: &str) -> gtk::Widget {
    let b = vbox(10);
    b.set_margin_top(48);
    b.set_margin_bottom(48);
    b.set_margin_start(32);
    b.set_margin_end(32);
    let i = gtk::Image::from_icon_name(icon);
    i.set_pixel_size(44);
    i.add_css_class("dim-label");
    b.append(&i);
    let l = gtk::Label::new(Some(text));
    l.set_wrap(true);
    l.set_justify(gtk::Justification::Center);
    l.add_css_class("dim-label");
    b.append(&l);
    b.upcast()
}

pub fn error_box(msg: &str, retry: Option<Rc<dyn Fn()>>) -> gtk::Widget {
    let b = vbox(12);
    b.set_valign(gtk::Align::Center);
    b.set_vexpand(true);
    b.set_margin_start(32);
    b.set_margin_end(32);
    b.set_margin_top(32);
    b.set_margin_bottom(32);
    let i = gtk::Image::from_icon_name("network-offline-symbolic");
    i.set_pixel_size(48);
    i.add_css_class("dim-label");
    b.append(&i);
    let l = gtk::Label::new(Some(msg));
    l.set_wrap(true);
    l.set_justify(gtk::Justification::Center);
    l.add_css_class("dim-label");
    b.append(&l);
    if let Some(r) = retry {
        let btn = button(t("Try again"), &["suggested-action", "pill"]);
        btn.set_halign(gtk::Align::Center);
        btn.connect_clicked(move |_| r());
        b.append(&btn);
    }
    b.upcast()
}

/// A place on screen that shows a spinner, an error with Try again, or the loaded content.
#[derive(Clone)]
pub struct Slot(gtk::Stack);

impl Slot {
    pub fn new() -> Self {
        let s = gtk::Stack::new();
        s.set_vexpand(true);
        s.set_hexpand(true);
        s.set_transition_type(gtk::StackTransitionType::Crossfade);
        Self(s)
    }
    pub fn widget(&self) -> &gtk::Stack {
        &self.0
    }
    fn show(&self, w: &impl IsA<gtk::Widget>) {
        let w = w.as_ref();
        if w.parent().as_ref() != Some(self.0.upcast_ref()) {
            if w.parent().is_some() {
                w.unparent();
            }
            self.0.add_child(w);
        }
        self.0.set_visible_child(w);
        let mut c = self.0.first_child();
        while let Some(o) = c {
            c = o.next_sibling();
            if &o != w {
                self.0.remove(&o);
            }
        }
    }
    pub fn loading(&self) {
        self.show(&spinner());
    }
    pub fn error(&self, msg: &str, retry: Option<Rc<dyn Fn()>>) {
        self.show(&error_box(msg, retry));
    }
    pub fn set(&self, w: &impl IsA<gtk::Widget>) {
        self.show(w);
    }
    pub fn has_content(&self) -> bool {
        self.0.visible_child().map(|c| c.widget_name() == "content").unwrap_or(false)
    }
}

/// Loads with `make` (on Tokio) into `slot`, drawing the result with `render`. Returns the reload
/// function: `reload(true)` keeps what's shown while loading again.
pub fn load<T, F, Fut, R>(slot: &Slot, make: F, render: R) -> Rc<dyn Fn(bool)>
where
    T: Send + 'static,
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = anyhow::Result<T>> + Send + 'static,
    R: Fn(T) -> gtk::Widget + 'static,
{
    let gn = Rc::new(Cell::new(0u64));
    let this: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let slot2 = slot.clone();
    let render = Rc::new(render);
    let this2 = this.clone();
    let reload: Rc<dyn Fn(bool)> = Rc::new(move |silent: bool| {
        let n = gn.get() + 1;
        gn.set(n);
        let silent = silent && slot2.has_content();
        if !silent {
            slot2.loading();
        }
        let fut = make();
        let (slot, render, gn, this) = (slot2.clone(), render.clone(), gn.clone(), this2.clone());
        rt::spawn_local(async move {
            let r = rt::run(fut).await;
            if gn.get() != n {
                return;
            }
            match r {
                Ok(v) => {
                    let w = render(v);
                    w.set_widget_name("content");
                    slot.set(&w);
                }
                Err(e) if silent => toast(&err_text(&e)),
                Err(e) => {
                    let me = this.borrow().clone();
                    slot.error(&err_text(&e), me.map(|m| Rc::new(move || m(false)) as Rc<dyn Fn()>));
                }
            }
        });
    });
    this.replace(Some(reload.clone()));
    // The closure holds itself through this: let go of it when the screen closes (release.rs).
    crate::ui::release::on_close(&*slot.widget(), { let c = this.clone(); move || drop(c.take()) });
    reload(false);
    reload
}

/// Runs a server action; shows `done` (or the error) as a toast, then `on_ok`.
pub fn act<T, Fut>(done: Option<String>, fut: Fut, on_ok: impl FnOnce(T) + 'static)
where
    T: Send + 'static,
    Fut: Future<Output = anyhow::Result<T>> + Send + 'static,
{
    rt::spawn_local(async move {
        match rt::run(fut).await {
            Ok(v) => {
                on_ok(v);
                if let Some(d) = done {
                    toast(&d);
                }
            }
            Err(e) => toast(&err_text(&e)),
        }
    });
}

/// What a sheet saves. It closes once Seerr took it; when Seerr refuses, it stays open with what was typed, and the
/// reason shows on it. `body` is the sheet's content: it rests while Seerr answers.
pub fn save_in<T, Fut>(d: &adw::Dialog, body: &impl IsA<gtk::Widget>, done: Option<String>, fut: Fut, on_ok: impl FnOnce(T) + 'static)
where
    T: Send + 'static,
    Fut: Future<Output = anyhow::Result<T>> + Send + 'static,
{
    let (d, body) = (d.clone(), body.clone().upcast::<gtk::Widget>());
    body.set_sensitive(false);
    rt::spawn_local(async move {
        match rt::run(fut).await {
            Ok(v) => {
                d.close();
                on_ok(v);
                if let Some(m) = done {
                    toast(&m);
                }
            }
            Err(e) => {
                body.set_sensitive(true);
                toast(&err_text(&e));
            }
        }
    });
}

/// The top bar of a sheet: a long title goes over two lines (GTK's own cuts it off with "…").
pub fn sheet_bar(title: &str) -> adw::HeaderBar {
    let l = gtk::Label::builder().label(title).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build();
    adw::HeaderBar::builder().title_widget(&super::title_slot::Slot::around(&l)).build()
}

/// A sheet with a title, `col` in it and Save under that (gives back the sheet and its button).
pub fn save_sheet(title: &str, col: &gtk::Box) -> (adw::Dialog, gtk::Button) {
    margins(col, 6, 16, 16);
    let save = button(t("Save"), &["suggested-action", "pill"]);
    col.append(&save);
    let d = adw::Dialog::builder().title(title).content_width(440).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&sheet_bar(title));
    // As high as what's in it; what doesn't fit scrolls (a long comment pushed Save off the screen).
    let page = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(col).build();
    tv.set_content(Some(&page));
    d.set_child(Some(&tv));
    (d, save)
}

/// A question with Cancel and one answer. `destructive` paints the answer red.
pub fn confirm(heading: &str, body: Option<&str>, answer: &str, destructive: bool, then: impl Fn() + 'static) -> adw::AlertDialog {
    let d = adw::AlertDialog::new(Some(heading), body);
    d.add_responses(&[("cancel", t("Cancel")), ("ok", answer)]);
    d.set_response_appearance("ok", if destructive { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            then();
        }
    });
    if let Some(w) = Window::current() {
        d.present(Some(w.widget()));
    }
    d
}

/// Shows a sheet; a message shows on it while it's open.
pub fn present(d: &impl IsA<adw::Dialog>) {
    if !d.is::<adw::AlertDialog>() {
        crate::ui::says::says(d.upcast_ref());
    }
    if let Some(w) = Window::current() {
        d.present(Some(w.widget()));
    }
}

/// Opens a web link (trailers, ratings, Radarr/Sonarr pages, play links): http and https only.
pub fn open_url(url: &str) {
    let u = url.trim();
    let ok = url::Url::parse(u).map(|p| (p.scheme() == "http" || p.scheme() == "https") && p.host_str().is_some()).unwrap_or(false);
    if !ok {
        return;
    }
    crate::ui::lock::expect_return();
    let parent = Window::current().map(|w| w.widget().clone().upcast::<gtk::Window>());
    gtk::UriLauncher::new(u).launch(parent.as_ref(), gtk::gio::Cancellable::NONE, |_| {});
}

/// Text set clearly larger than normal.
pub fn large_text() -> bool {
    gtk::Settings::default().is_some_and(|s| s.gtk_xft_dpi() > 115 * 1024)
}

/// Poster width for the chosen size: small, medium, large.
pub fn poster_width() -> i32 {
    match prefs::load().poster_size {
        0 => 104,
        2 => 150,
        _ => 124,
    }
}

pub fn clickable(w: &impl IsA<gtk::Widget>, f: impl Fn() + 'static) {
    let g = gtk::GestureClick::new();
    g.connect_released(move |g, _, _, _| {
        g.set_state(gtk::EventSequenceState::Claimed);
        f();
    });
    w.add_controller(g);
    w.set_cursor_from_name(Some("pointer"));
}

/// A poster with its type and availability badges and the title underneath.
pub fn poster_card(tile: &Tile, width: i32) -> gtk::Widget {
    let b = vbox(4);
    b.set_size_request(width, -1);
    b.set_valign(gtk::Align::Start);
    b.add_css_class("poster-card");
    let h = width * 3 / 2;
    let icon = if tile.kind == "person" { "avatar-default-symbolic" } else { "video-x-generic-symbolic" };
    let pic = crate::ui::img::framed(session::tmdb(tile.image.as_deref(), "w342"), width, h, icon, "poster");
    let ov = gtk::Overlay::new();
    // (As wide as the poster, not as its column: the status dot belongs on the poster.)
    ov.set_halign(gtk::Align::Start);
    ov.set_child(Some(&pic));
    if tile.kind == "movie" || tile.kind == "tv" {
        let badge = gtk::Label::new(Some(if tile.kind == "tv" { t("SERIES") } else { t("MOVIE") }));
        badge.add_css_class("type-badge");
        badge.set_halign(gtk::Align::Start);
        badge.set_valign(gtk::Align::Start);
        ov.add_overlay(&badge);
        if let Some(c) = tile.status.css() {
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("status-corner");
            dot.add_css_class(c);
            dot.set_halign(gtk::Align::End);
            dot.set_valign(gtk::Align::Start);
            dot.set_tooltip_text(Some(tile.status.label()));
            ov.add_overlay(&dot);
        }
    }
    b.append(&ov);
    let title = label(&tile.title, &["poster-title"]);
    // (Large text: "The Lighthouse Keeper" needs a third line.)
    title.set_lines(if large_text() { 3 } else { 2 });
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(1);
    title.set_hexpand(false);
    if large_text() {
        word_fits(&title, width);
    }
    b.append(&title);
    if let Some(sub) = tile.subtitle.as_ref().or(tile.year.as_ref()) {
        let s = line(sub, &["caption", "dim-label", "mono"]);
        s.set_max_width_chars(1);
        b.append(&s);
    }
    let tile = tile.clone();
    clickable(&b, move || {
        if let Some(w) = Window::current() {
            w.open_tile(&tile);
        }
    });
    b.upcast()
}

/// A title over a row, with "See all" when there's more.
pub fn section_header(title: &str, on_more: Option<Rc<dyn Fn()>>) -> gtk::Box {
    let b = hbox(6);
    b.add_css_class("section-header");
    let l = label(title, &["heading"]);
    l.set_hexpand(true);
    b.append(&l);
    // (Large text: it goes on below, and a word that is still too wide beside "See all" gets smaller letters.)
    crate::ui::fit::when_sized(&l, |l, width| {
        let beside = l.next_sibling().map_or(0, |n| n.measure(gtk::Orientation::Horizontal, -1).1 + 6);
        word_fits(l, width - 28 - beside);
    });
    if let Some(m) = on_more {
        let btn = gtk::Button::new();
        let c = hbox(4);
        c.append(&gtk::Label::new(Some(&t("See all").to_uppercase())));
        c.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        btn.set_child(Some(&c));
        btn.add_css_class("flat");
        btn.add_css_class("see-all");
        btn.connect_clicked(move |_| m());
        b.append(&btn);
    }
    b
}

/// A horizontal row of something (posters, cards, logos) that scrolls sideways.
pub fn hrow(items: &[gtk::Widget], spacing: i32) -> gtk::ScrolledWindow {
    let b = hbox(spacing);
    b.set_margin_start(20);
    b.set_margin_end(20);
    for i in items {
        b.append(i);
    }
    let s = gtk::ScrolledWindow::new();
    s.set_vscrollbar_policy(gtk::PolicyType::Never);
    s.set_hscrollbar_policy(gtk::PolicyType::External);
    s.set_propagate_natural_height(true);
    s.set_child(Some(&b));
    // (The row asks how high its cards are without telling them how wide they get: a name in two lines pushed the line
    // below it out of the row.)
    b.connect_map(|b| {
        let mut c = b.first_child();
        while let Some(w) = c {
            whole_height(&w);
            c = w.next_sibling();
        }
    });
    s
}

/// Asks for the height `w` needs at its own width.
pub fn whole_height(w: &gtk::Widget) {
    w.set_height_request(-1);
    // (What scrolls sideways gets no more than it needs.)
    let width = w.measure(gtk::Orientation::Horizontal, -1).0;
    w.set_height_request(w.measure(gtk::Orientation::Vertical, width).1);
}

/// A titled row of posters (nothing when empty).
pub fn tile_row(title: &str, tiles: &[Tile], on_more: Option<Rc<dyn Fn()>>) -> Option<gtk::Widget> {
    if tiles.is_empty() {
        return None;
    }
    let b = vbox(0);
    b.append(&section_header(title, on_more));
    let mut seen = std::collections::HashSet::new();
    let w = poster_width();
    let cards: Vec<gtk::Widget> = tiles.iter().filter(|t| seen.insert(t.key())).map(|t| poster_card(t, w)).collect();
    b.append(&hrow(&cards, 12));
    Some(b.upcast())
}

/// A grid of posters that wraps to the window's width.
pub fn poster_grid() -> gtk::FlowBox {
    let f = gtk::FlowBox::new();
    f.set_selection_mode(gtk::SelectionMode::None);
    f.set_homogeneous(true);
    f.set_column_spacing(12);
    f.set_row_spacing(16);
    f.set_max_children_per_line(12);
    f.set_min_children_per_line(2);
    f.set_valign(gtk::Align::Start);
    margins(&f, 8, 16, 104);
    f
}

/// Loads more when a scrolled list nears its end.
pub fn on_near_end(s: &gtk::ScrolledWindow, f: impl Fn() + 'static) {
    let f = Rc::new(f);
    let f2 = f.clone();
    s.vadjustment().connect_value_changed(move |a| {
        if a.value() + a.page_size() >= a.upper() - 600.0 {
            f2();
        }
    });
    s.connect_edge_reached(move |_, pos| {
        if pos == gtk::PositionType::Bottom {
            f();
        }
    });
}

/// A titled group of rows, as in the settings of every Ctrl app (SettingsKit.Group): a 28px block
/// in the card tone with the mono, upper-case label above it.
pub fn group(title: Option<&str>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    g.add_css_class("ctrl-group");
    if let Some(t) = title {
        g.set_title(&glib::markup_escape_text(&t.to_uppercase()));
        // (It has the whole width: a long one goes on in a second line in large text.)
        fn wrap(w: &gtk::Widget) {
            if let Some(l) = w.downcast_ref::<gtk::Label>() {
                l.set_ellipsize(gtk::pango::EllipsizeMode::None);
                l.set_wrap(true);
                l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            }
            let mut c = w.first_child();
            while let Some(x) = c {
                wrap(&x);
                c = x.next_sibling();
            }
        }
        wrap(g.upcast_ref());
    }
    g
}

/// A row's icon in its small rounded tile (GroupRow: 36, corners 12, the raised tone).
pub fn row_tile(name: &str) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.add_css_class("row-tile");
    i.set_valign(gtk::Align::Center);
    i
}

/// A row that opens something: icon, title, subtitle, chevron.
pub fn nav_row(icon: Option<&str>, title: &str, subtitle: Option<&str>, f: impl Fn() + 'static) -> adw::ActionRow {
    let r = adw::ActionRow::builder().title(glib::markup_escape_text(title)).activatable(true).build();
    if let Some(s) = subtitle {
        r.set_subtitle(&glib::markup_escape_text(s));
    }
    if let Some(i) = icon {
        r.add_prefix(&row_tile(i));
    }
    r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    r.connect_activated(move |_| f());
    r
}

/// A row that only shows something.
pub fn info_row(icon: Option<&str>, title: &str, subtitle: Option<&str>) -> adw::ActionRow {
    let r = adw::ActionRow::builder().title(glib::markup_escape_text(title)).build();
    if let Some(s) = subtitle {
        r.set_subtitle(&glib::markup_escape_text(s));
        r.set_subtitle_selectable(true);
    }
    if let Some(i) = icon {
        r.add_prefix(&row_tile(i));
    }
    r
}

/// A switch row (CtrlSwitch): the accent when on with a white knob, and a light tick when flipped.
pub fn switch_row(icon: Option<&str>, title: &str, subtitle: Option<&str>, on: bool, f: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let r = adw::SwitchRow::builder().title(glib::markup_escape_text(title)).active(on).build();
    if let Some(s) = subtitle {
        r.set_subtitle(&glib::markup_escape_text(s));
    }
    if let Some(i) = icon {
        r.add_prefix(&row_tile(i));
    }
    r.connect_active_notify(move |r| {
        // A tick (on) or a click (off), like the system switches (islandToggle).
        haptic(if r.is_active() { crate::haptic::ON } else { crate::haptic::OFF });
        f(r.is_active())
    });
    r
}

/// The list of a choice row: long values over more lines instead of cut off.
pub fn wrap_list(r: &adw::ComboRow) {
    let text = |item: &gtk::ListItem| item.item().and_downcast::<gtk::StringObject>().map(|s| s.string()).unwrap_or_default();
    let list = gtk::SignalListItemFactory::new();
    list.connect_setup(|_, i| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        b.append(&gtk::Label::builder().wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).hexpand(true).max_width_chars(22).build());
        b.append(&gtk::Image::from_icon_name("object-select-symbolic"));
        if let Some(i) = i.downcast_ref::<gtk::ListItem>() {
            i.set_child(Some(&b));
            i.connect_selected_notify(|i| {
                if let Some(c) = i.child().and_then(|b| b.last_child()) {
                    c.set_opacity(if i.is_selected() { 1.0 } else { 0.0 });
                }
            });
        }
    });
    list.connect_bind(move |_, i| {
        let Some(i) = i.downcast_ref::<gtk::ListItem>() else { return };
        let Some(b) = i.child() else { return };
        if let Some(l) = b.first_child().and_downcast::<gtk::Label>() {
            l.set_label(&text(i));
        }
        if let Some(c) = b.last_child() {
            c.set_opacity(if i.is_selected() { 1.0 } else { 0.0 });
        }
    });
    r.set_list_factory(Some(&list));
}

/// A row showing the current choice; picking another calls `f` with its position.
pub fn choice_row(icon: Option<&str>, title: &str, options: &[&str], selected: u32, f: impl Fn(u32) + 'static) -> adw::ComboRow {
    // Plain text: a combo row doesn't read its title as markup (an escaped apostrophe would show "&apos;").
    let r = adw::ComboRow::builder().title(title).use_markup(false).model(&gtk::StringList::new(options)).selected(selected).build();
    if let Some(i) = icon {
        r.add_prefix(&row_tile(i));
    }
    // The chosen value under the title, whole (Android's GroupChoice: GroupRow(title, current)), instead
    // of cut short beside it ("Off (backgr…"): the row's own value label hidden, the subtitle kept up to date here.
    let names: Vec<String> = options.iter().map(|s| s.to_string()).collect();
    r.set_use_subtitle(true);
    wrap_list(&r);
    if let Some(n) = names.get(selected as usize) {
        r.set_subtitle(n);
    }
    r.connect_selected_notify(move |r| {
        if let Some(n) = names.get(r.selected() as usize) {
            r.set_subtitle(n);
        }
        f(r.selected())
    });
    r
}

/// A dropdown over (value, label) pairs; `f` gets the value picked.
pub fn dropdown(options: &[(String, String)], selected: &str, f: impl Fn(String) + 'static) -> gtk::DropDown {
    let labels: Vec<&str> = options.iter().map(|o| o.1.as_str()).collect();
    let d = gtk::DropDown::from_strings(&labels);
    let pos = options.iter().position(|o| o.0 == selected).map(|p| p as u32).unwrap_or(gtk::INVALID_LIST_POSITION);
    d.set_selected(pos);
    let values: Vec<String> = options.iter().map(|o| o.0.clone()).collect();
    d.connect_selected_notify(move |d| {
        if let Some(v) = values.get(d.selected() as usize) {
            f(v.clone());
        }
    });
    d
}

/// A labelled dropdown in a column (dialogs and sheets).
pub fn labelled(title: &str, w: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = vbox(4);
    b.append(&label(title, &["caption-heading", "dim-label"]));
    // The field's name for a screen reader.
    w.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(title)]);
    b.append(w);
    b
}

/// A filter chip (a toggle button with the chip look).
pub fn chip(text: &str, active: bool) -> gtk::ToggleButton {
    let c = gtk::ToggleButton::with_label(text);
    c.add_css_class("ctrl-chip");
    c.set_active(active);
    c
}

/// A row of chips that scrolls sideways.
pub fn chip_row(chips: &[gtk::Widget]) -> gtk::ScrolledWindow {
    let s = hrow(chips, 8);
    s.set_margin_top(4);
    s.set_margin_bottom(4);
    s
}

/// Chips where exactly one is on: `f` gets the key picked.
pub fn radio_chips(options: &[(&str, &str)], selected: &str, f: impl Fn(String) + 'static) -> Vec<gtk::Widget> {
    let f = Rc::new(f);
    let mut group: Option<gtk::ToggleButton> = None;
    let mut out = vec![];
    for (k, l) in options {
        let c = chip(l, *k == selected);
        if let Some(g) = &group {
            c.set_group(Some(g));
        } else {
            group = Some(c.clone());
        }
        let (k, f) = (k.to_string(), f.clone());
        c.connect_toggled(move |c| {
            if c.is_active() {
                f(k.clone());
            }
        });
        out.push(c.upcast());
    }
    out
}

/// Copies text without it lingering in clipboard previews longer than needed.
pub fn copy(text: &str) {
    if let Some(d) = gtk::gdk::Display::default() {
        d.clipboard().set_text(text);
        toast(t("Copied"));
    }
}

/// A tick box's words go on in a next line when they don't fit on one: a tick box that can't shrink
/// makes its page or dialog wider than the screen (large text, longer languages).
pub fn wrap_check(c: &gtk::CheckButton) {
    if let Some(l) = c.last_child().and_downcast::<gtk::Label>() {
        l.set_wrap(true);
        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        l.set_xalign(0.0);
    }
}

/// Before a part is built again: without this GTK gives the focus of a tapped button that goes to the first button of
/// the page, and the page jumps there.
pub fn let_go(part: &impl IsA<gtk::Widget>) {
    if let Some(root) = part.root().filter(|r| r.focus().is_some_and(|w| w.is_ancestor(part))) {
        root.set_focus(None::<&gtk::Widget>);
    }
}

/// A text view without a scroller of its own only knows its own lines: while you type past the edge, its page stays where it
/// is and you no longer see what you write. So after each change you make, the page follows the line with the cursor, if that
/// is out of sight or under the floating tab bar.
pub fn follows_cursor(view: &gtk::TextView) {
    use gtk::prelude::*;
    let (view, asked) = (view.downgrade(), std::rc::Rc::new(std::cell::Cell::new(false)));
    let Some(buffer) = view.upgrade().map(|v| v.buffer()) else { return };
    // (Typing, Enter, deleting and pasting; not a text the app puts in.)
    buffer.connect_end_user_action(move |_| {
        let Some(v) = view.upgrade().filter(|v| v.has_focus() && !asked.replace(true)) else { return };
        // The text, and with it the page, gets its new height in the frames after this.
        let (asked, height, frames) = (asked.clone(), std::cell::Cell::new(-1.0), std::cell::Cell::new(0));
        v.add_tick_callback(move |v, _| {
            frames.set(frames.get() + 1);
            let page = v.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>();
            let upper = page.as_ref().map_or(0.0, |p| p.vadjustment().upper());
            if frames.get() < 3 || (height.replace(upper) != upper && frames.get() < 12) {
                return gtk::glib::ControlFlow::Continue;
            }
            asked.set(false);
            if let Some(page) = page {
                line_in_sight(v, &page);
            }
            gtk::glib::ControlFlow::Break
        });
    });
}

fn line_in_sight(v: &gtk::TextView, page: &gtk::ScrolledWindow) {
    use gtk::prelude::*;
    let line = v.cursor_locations(None).0;
    let (x, y) = v.buffer_to_window_coords(gtk::TextWindowType::Widget, line.x(), line.y());
    let at = |w: &gtk::Widget, x: i32, y: i32| v.compute_point(w, &gtk::graphene::Point::new(x as f32, y as f32));
    let Some(top) = at(page.upcast_ref(), x, y).map(|p| f64::from(p.y())) else { return };
    let (a, bottom) = (page.vadjustment(), top + f64::from(line.height()));
    let room = a.page_size();
    // The tab bar lies over the middle of the end of the page.
    let covered = || {
        let root = v.root()?.upcast::<gtk::Widget>();
        let p = at(&root, v.width() / 2, y + line.height() / 2)?;
        let on = root.pick(f64::from(p.x()), f64::from(p.y()), gtk::PickFlags::INSENSITIVE)?;
        Some(on != *v.upcast_ref::<gtk::Widget>() && !on.is_ancestor(v) && !v.is_ancestor(&on))
    };
    let by = if top < 0.0 {
        top - 8.0
    } else if bottom > room {
        bottom + 8.0 - room
    } else if top > room / 2.0 && covered().unwrap_or(false) {
        (bottom + 96.0 - room).clamp(0.0, top)
    } else {
        return;
    };
    a.set_value(a.value() + by);
}

/// Smaller letters for the lines of a menu that would be wider than the window (large text): their end was off the screen.
pub fn menu_fits(pop: &gtk::Popover) {
    pop.connect_map(|pop| {
        let Some(window) = pop.parent().and_then(|p| p.root()).map(|r| r.width()) else { return };
        let wide = |w: &gtk::Widget| w.measure(gtk::Orientation::Horizontal, -1).1;
        let (mut labels, mut todo) = (Vec::<gtk::Label>::new(), vec![pop.clone().upcast::<gtk::Widget>()]);
        while let Some(w) = todo.pop() {
            let mut c = w.first_child();
            while let Some(x) = c {
                c = x.next_sibling();
                todo.push(x);
            }
            labels.extend(w.downcast::<gtk::Label>());
        }
        labels.iter().for_each(|l| l.set_attributes(None));
        // (What stands beside the longest line: its picture, the edges.)
        let beside = wide(pop.upcast_ref()) - labels.iter().map(|l| wide(l.upcast_ref())).max().unwrap_or(0);
        let room = window - beside - 8;
        for l in labels {
            let w = wide(l.upcast_ref());
            if room > 0 && w > room {
                let small = gtk::pango::AttrList::new();
                small.insert(gtk::pango::AttrFloat::new_scale(f64::max(room as f64 / w as f64 * 0.98, 0.55)));
                l.set_attributes(Some(&small));
            }
        }
    });
}
