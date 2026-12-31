// SPDX-License-Identifier: GPL-3.0-only
//! The window: sign-in or the tabs, pages pushed on top, the app lock over everything, and the
//! prompts about the server's trust (MainActivity.kt, ServerTrust.kt).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;

use adw::prelude::*;
use gtk::glib;

use crate::api::models::Tile;
use crate::api::{self, J};
use crate::data::{cache, lock, prefs, session};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::{home, img, setup, util};

#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    win: adw::ApplicationWindow,
    nav: adw::NavigationView,
    toasts: adw::ToastOverlay,
    /// Over everything: the easter egg's bubble.
    eggs: gtk::Overlay,
    tabs: RefCell<Option<adw::ViewStack>>,
    /// Built once signed in and unlocked.
    signed_in: Cell<bool>,
    /// The saved sign-in has been read at the start.
    loaded: Cell<bool>,
    /// The lock screen was passed at least once in this run, so screens may stay underneath.
    ever_unlocked: Cell<bool>,
    /// A route waiting for the app to be signed in and unlocked.
    pending_route: RefCell<Option<String>>,
    pending_imdb: RefCell<Option<String>>,
    trust_prompt: Cell<bool>,
    refreshers: RefCell<Vec<Rc<dyn Fn()>>>,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
}

impl Window {
    pub fn new(app: &adw::Application) -> Self {
        let nav = adw::NavigationView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&nav));
        let eggs = gtk::Overlay::new();
        eggs.set_child(Some(&toasts));
        let win = adw::ApplicationWindow::builder().application(app).title("SeerrCtrl").default_width(420).default_height(860).width_request(360).height_request(120).build();
        crate::ui::cover::install(&win, &eggs);
        // Typing in a question goes on when the window gets lower or is turned (calm.rs).
        crate::ui::calm::dialogs(&win);
        // A page scrolls by finger from a text that can be marked (touchtext.rs).
        crate::ui::touchtext::install(&win);
        crate::ui::inview::pages(&win);
        crate::ui::release::watch(&win, &nav);
        // With notifications on, closing the window keeps SeerrCtrl checking in the background.
        win.connect_close_request(|w| {
            let p = prefs::load();
            if p.notify_enabled && p.run_in_background && session::configured() {
                w.set_visible(false);
                crate::ui::lock::left_app();
                glib::Propagation::Stop
            } else {
                if let Some(a) = w.application() {
                    a.quit();
                }
                glib::Propagation::Proceed
            }
        });
        // The app lock: note when SeerrCtrl goes to the background, lock again when it's back.
        win.connect_is_active_notify(|w| {
            if let Some(me) = Window::current() {
                if !w.is_active() {
                    crate::ui::lock::left_app();
                } else {
                    session::try_now();
                    crate::ui::lock::returned(&me);
                }
            }
        });
        win.connect_visible_notify(|w| {
            if !w.is_visible() {
                crate::ui::lock::left_app();
            }
        });
        let this = Self(Rc::new(Inner {
            win,
            nav,
            toasts,
            eggs,
            tabs: RefCell::new(None),
            signed_in: Cell::new(false),
            loaded: Cell::new(false),
            ever_unlocked: Cell::new(!lock::enabled()),
            pending_route: RefCell::new(None),
            pending_imdb: RefCell::new(None),
            trust_prompt: Cell::new(false),
            refreshers: RefCell::new(vec![]),
        }));
        CURRENT.with(|c| c.replace(Some(this.clone())));
        // The session ended on the server, or its certificate changed: api::poke_window() calls watch().
        // Keep the app (and its checks) running with the window closed.
        std::mem::forget(app.hold());
        this
    }

    pub fn current() -> Option<Window> {
        CURRENT.with(|c| c.borrow().clone())
    }
    pub fn present(&self) {
        crate::ui::lock::before_showing(self);
        self.0.win.present();
    }
    pub fn widget(&self) -> &adw::ApplicationWindow {
        &self.0.win
    }
    pub fn nav(&self) -> &adw::NavigationView {
        &self.0.nav
    }
    pub fn push(&self, p: &adw::NavigationPage) {
        // A selectable label never selects itself (and shows the keyboard's selection handles) on focus.
        if let Some(st) = gtk::Settings::default() {
            st.set_gtk_label_select_on_focus(false);
        }
        self.0.nav.push(p);
        // AdwNavigationView focuses the new page's first text field: that would pop up the keyboard,
        // which Android doesn't do. Tapping the field still does.
        let page = p.downgrade();
        gtk::glib::idle_add_local_once(move || {
            if let Some(r) = page.upgrade().and_then(|p| p.root())
                && r.downcast_ref::<adw::ApplicationWindow>().is_none_or(|w| w.visible_dialog().is_none())
                && r.focus().is_some_and(|f| f.is::<gtk::Text>() || f.is::<gtk::Label>() || f.is::<gtk::TextView>())
            {
                r.set_focus(None::<&gtk::Widget>);
            }
        });
    }
    pub fn pop(&self) {
        self.0.nav.pop();
    }
    /// An easter egg's note (EasterEgg.kt, EggKind.Note): [text] pops up in a small bubble at the top
    /// with a tick, stays for a moment and fades away by itself. It never changes any data.
    pub fn egg_note(&self, text: &str) {
        let l = gtk::Label::builder().label(text).css_classes(["egg-note"]).halign(gtk::Align::Center).valign(gtk::Align::Start).can_target(false).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).build();
        self.0.eggs.add_overlay(&l);
        crate::ui::util::haptic("button-held");
        let (eggs, l2) = (self.0.eggs.clone(), l.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(2200), move || {
            let target = adw::PropertyAnimationTarget::new(&l2, "opacity");
            let a = adw::TimedAnimation::new(&l2, 1.0, 0.0, 500, target);
            let (eggs, l3) = (eggs.clone(), l2.clone());
            a.connect_done(move |_| eggs.remove_overlay(&l3));
            a.play();
        });
    }
    /// Messages sit above the floating tab bar while the tabs show, not on it.
    fn lift_toasts(&self) {
        if self.0.nav.visible_page().and_then(|p| p.tag()).is_some_and(|t| t == "home") {
            self.0.toasts.add_css_class("above-bar");
        } else {
            self.0.toasts.remove_css_class("above-bar");
        }
    }
    pub fn toast(&self, text: &str) {
        self.lift_toasts();
        let text = text.to_string();
        crate::ui::says::say(&self.0.win, &self.0.toasts, move || message(&text));
    }
    pub fn set_tabs(&self, s: Option<adw::ViewStack>) {
        self.0.tabs.replace(s);
    }
    pub fn select_tab(&self, name: &str) {
        let s = self.0.tabs.borrow().clone();
        if let Some(s) = &s {
            s.set_visible_child_name(name);
        }
        let home = self.0.nav.find_page("home");
        if let Some(h) = home {
            self.0.nav.pop_to_page(&h);
        }
    }
    pub fn is_signed_in(&self) -> bool {
        self.0.signed_in.get()
    }
    /// Something to refresh after a check (tab badges, the hero card).
    pub fn add_refresher(&self, f: Rc<dyn Fn()>) {
        self.0.refreshers.borrow_mut().push(f);
    }
    pub fn refresh_all(&self) {
        let list: Vec<Rc<dyn Fn()>> = self.0.refreshers.borrow().clone();
        for f in list {
            f();
        }
    }

    pub fn start(&self, show: bool) {
        // The lock first: how long the rest takes, or what of it can't be read, makes no difference to it.
        if lock::enabled() {
            crate::ui::lock::show(self);
        }
        let (p, h) = util::page("SeerrCtrl", &util::spinner());
        h.set_show_title(false);
        self.0.nav.replace(&[p]);
        img::prune();
        let this = self.clone();
        crate::saved::on_failure(move || {
            let now = this.widget().is_visible() && !crate::ui::lock::is_locked();
            if now {
                this.toast(t("This couldn't be saved. Is this phone's storage full?"));
            }
            now
        });
        let this = self.clone();
        crate::notify::on_checked(move || this.refresh_all());
        let this = self.clone();
        rt::spawn_local(async move {
            this.load_session().await;
            this.0.loaded.set(true);
            if session::configured() {
                crate::notify::schedule();
                // A first check straight away, as WorkManager does when the job is set up.
                crate::notify::check_now(None);
            }
            if !show {
                // Started at login for notifications: nothing to draw until the window is opened.
                this.0.nav.replace(&[util::page("SeerrCtrl", &gtk::Box::new(gtk::Orientation::Vertical, 0)).0]);
                if crate::ui::lock::is_locked() {
                    this.0.ever_unlocked.set(false);
                }
            }
            // (Locked: unlocking goes on from here.)
            if !crate::ui::lock::is_locked() {
                tell_unreadable(this.widget());
                crate::saved::later();
                // Unlocked before the sign-in was read.
                if session::cookie_sealed() {
                    this.load_session().await;
                }
                this.after_unlock();
            }
        });
    }

    /// Reads the saved sign-in; comes back when the keyring has answered. After two seconds without an
    /// answer the window says so. Asked again after 5 seconds, then ever less often, up to once a minute.
    pub async fn load_session(&self) {
        let answered = Rc::new(Cell::new(false));
        let (w, a) = (self.clone(), answered.clone());
        glib::timeout_add_seconds_local_once(2, move || {
            if !a.get() {
                w.0.nav.replace(&[setup::waiting()]);
            }
        });
        let mut wait = 5;
        while !rt::run(session::load()).await {
            rt::run(session::pause(wait)).await;
            wait = (wait * 2).min(60);
        }
        answered.set(true);
    }

    pub fn show_sign_in(&self) {
        self.0.signed_in.set(false);
        self.set_tabs(None);
        self.0.nav.replace(&[setup::page(self)]);
        // After a reset (reset.rs) that couldn't end the session at the server.
        if crate::data::reset::take_notice() {
            self.toast(t("SeerrCtrl was reset, but couldn't log out at the server. The old sign-in may work there until it expires."));
        }
    }

    /// Signed in (or unlocked for the first time): the server's settings, the tabs.
    pub fn after_unlock(&self) {
        // (Unlocked before the saved sign-in was read: [start] goes on when it was.)
        if self.0.signed_in.get() || !self.0.loaded.get() {
            return;
        }
        if !session::configured() {
            self.show_sign_in();
            return;
        }
        self.0.signed_in.set(true);
        self.0.ever_unlocked.set(true);
        // Anything that happened before signing in (an expired session, a changed certificate).
        {
            let w = self.clone();
            glib::idle_add_local_once(move || w.watch());
        }
        let this = self.clone();
        rt::spawn_local(async move {
            let _ = rt::run(session::refresh()).await;
            // (The session had ended, or you logged out meanwhile: the sign-in page stays.)
            if !this.0.signed_in.get() {
                return;
            }
            this.0.nav.replace(&[home::page(&this)]);
            crate::notify::schedule();
            this.trust_prompts();
            this.take_pending();
        });
    }

    pub fn signed_in(&self) {
        self.0.signed_in.set(false);
        self.after_unlock();
    }

    /// Log out: tell the server, forget everything of this account here.
    pub fn log_out(&self) {
        let w = self.clone();
        rt::spawn_local(async move {
            // On this phone first: otherwise the sign-in would be back at the next start.
            if !rt::run(session::let_go()).await {
                w.toast(t("Couldn't log out, because nothing could be saved. Is this phone's storage full?"));
                return;
            }
            w.0.signed_in.set(false);
            w.show_sign_in();
            rt::run(async {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(4), api::post0("/auth/logout")).await;
                session::clear_session().await;
            })
            .await;
            crate::notify::drop_push();
            forget_account_data();
        });
    }

    /// The server said the session is gone: sign in again.
    fn session_ended(&self) {
        self.0.signed_in.set(false);
        self.show_sign_in();
        self.toast(t("Your session ended. Please sign in again."));
        rt::spawn_local(async {
            rt::run(session::clear_session()).await;
            forget_account_data();
        });
    }

    pub fn watch(&self) {
        let a = api::api();
        if self.0.signed_in.get() && a.session_expired.swap(false, Ordering::SeqCst) {
            self.session_ended();
            return;
        }
        if self.0.signed_in.get() && a.cert_changed.load(Ordering::SeqCst) && !self.0.trust_prompt.get() {
            self.trust_prompts();
        }
    }

    /// Confirm a saved http address once; pin the certificate for a server that had "Allow
    /// self-signed certificate" on; trust it again after it changed.
    pub fn trust_prompts(&self) {
        let s = session::server();
        let a = api::api();
        let host = s.base_url.split_once("://").map(|x| x.1).unwrap_or(&s.base_url).split('/').next().unwrap_or("").to_string();
        if a.is_http() && !s.http_ack {
            self.0.trust_prompt.set(true);
            let this = self.clone();
            setup::http_warning(&host, false, t("Log out"), move |ok| {
                this.0.trust_prompt.set(false);
                if ok {
                    session::acknowledge_http();
                    let w = this.clone();
                    rt::spawn_local(async move {
                        let _ = rt::run(session::refresh()).await;
                        w.refresh_all();
                    });
                } else {
                    this.log_out();
                }
            });
            return;
        }
        let changed = a.cert_changed.load(Ordering::SeqCst);
        let needs_pin = s.allow_insecure && a.pinned().is_empty() && !a.is_http();
        if !(changed || needs_pin) {
            return;
        }
        self.0.trust_prompt.set(true);
        let this = self.clone();
        let base = s.base_url.clone();
        rt::spawn_local(async move {
            let fp = rt::run(async move { api::tls::fetch_fingerprint(&base).await.ok() }).await;
            let Some(fp) = fp else {
                this.0.trust_prompt.set(false);
                return;
            };
            let w = this.clone();
            let fp_show = fp.clone();
            setup::cert_dialog(&host, &fp_show, changed, t("Not now"), move |ok| {
                if ok {
                    session::pin_saved_server(&fp);
                    let w2 = w.clone();
                    rt::spawn_local(async move {
                        let _ = rt::run(session::refresh()).await;
                        w2.refresh_all();
                        w2.0.trust_prompt.set(false);
                    });
                } else {
                    // Asked once per run, like "Not now" on Android.
                    api::api().cert_changed.store(false, Ordering::SeqCst);
                    w.0.trust_prompt.set(false);
                }
            });
        });
    }

    // ---------- opening things ----------

    pub fn open_tile(&self, t: &Tile) {
        self.open_route(&format!("{}/{}", if ["movie", "tv", "person", "collection"].contains(&t.kind.as_str()) { t.kind.as_str() } else { "movie" }, t.id));
    }

    pub fn open_media(&self, kind: &str, id: i64) {
        self.open_route(&format!("{}/{id}", if kind == "tv" { "tv" } else { "movie" }));
    }

    pub fn open_route(&self, route: &str) {
        if !self.0.signed_in.get() || crate::ui::lock::is_locked() {
            self.0.pending_route.replace(Some(route.to_string()));
            return;
        }
        let (kind, id) = route.split_once('/').map(|(k, i)| (k, i.parse::<i64>().unwrap_or(0))).unwrap_or((route, 0));
        use crate::ui::*;
        match kind {
            "movie" | "tv" => self.push(&media::page(self, kind, id)),
            "person" => self.push(&people::person(self, id)),
            "collection" => self.push(&people::collection(self, id)),
            "issue" => self.push(&issues::issue_page(self, id)),
            "user" => self.push(&users::profile(self, id)),
            "requests" => self.select_tab("requests"),
            "search" => self.select_tab("search"),
            "calendar" => self.push(&calendar::page(self)),
            _ => {}
        }
    }

    /// A notification tap: "route|token", only known route shapes with this install's token.
    pub fn open_route_checked(&self, value: &str) {
        let Some((route, token)) = value.rsplit_once('|') else { return };
        if !crate::notify::check_route_token(token) {
            return;
        }
        let ok = route == "requests" || route.split_once('/').map(|(k, id)| ["movie", "tv", "issue"].contains(&k) && !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())).unwrap_or(false);
        if ok {
            self.open_route(route);
        }
    }

    /// seerrctrl:// links and TMDB / IMDb links handed to SeerrCtrl.
    pub fn open_link(&self, uri: &str) {
        if let Some(r) = crate::data::links::app_link(uri) {
            self.open_route(&r);
            return;
        }
        match crate::data::links::parse(uri) {
            Some(crate::data::links::Shared::Tmdb(r)) => self.open_route(&r),
            Some(crate::data::links::Shared::Imdb(id)) => {
                self.0.pending_imdb.replace(Some(id));
                self.take_pending();
            }
            None => self.toast(t("No TMDB or IMDb link in what was shared")),
        }
    }

    /// Opens what waited for sign-in or unlocking.
    pub fn take_pending(&self) {
        if !self.0.signed_in.get() || crate::ui::lock::is_locked() {
            return;
        }
        if let Some(r) = self.0.pending_route.take() {
            self.open_route(&r);
        }
        if let Some(id) = self.0.pending_imdb.take() {
            let this = self.clone();
            rt::spawn_local(async move {
                let q = format!("imdb:{id}");
                let r = rt::run(async move { api::get("/search", &crate::q!["query" => q, "page" => 1]).await }).await;
                match r {
                    Ok(v) => match crate::data::links::route_from_search(v.a("results")) {
                        Some(route) => this.open_route(&route),
                        None => this.toast(&f("Seerr found nothing for IMDb {a0}", &[("a0", &id as &dyn std::fmt::Display)])),
                    },
                    Err(e) => this.toast(&util::err_text(&e)),
                }
            });
        }
    }
}

/// Signed out or the session ended: checks, notifications, cached details, the saved Discover page
/// and cached pictures of this account are removed.
pub fn forget_account_data() {
    crate::notify::sign_out();
    cache::clear();
    cache::clear_discover();
    img::clear();
}

/// Says once what of the app's own files couldn't be read.
pub fn tell_unreadable(win: &impl IsA<gtk::Widget>) {
    // Behind the app lock the note stays where it is: unlocking calls this again.
    if win.as_ref().downcast_ref::<adw::ApplicationWindow>().is_some_and(crate::ui::cover::shown) {
        return;
    }
    crate::ui::unreadable::tell(win, &[
        (session::path(), t("Your Seerr server: its address may be missing. Sign in again if SeerrCtrl asks for it.")),
        (prefs::path(), t("Settings: some are back to what they were at the start. Check them, notifications too.")),
        (crate::notify::state_path(), t("Notifications: what the last check saw may be gone, so a change since then may not be notified.")),
        (lock::lost_file(), t("App lock: what it saved was damaged, so the lock is off now. Set a PIN again.")),
    ]);
}

/// A message: long text on several lines, never wider than the screen.
fn message(text: &str) -> adw::Toast {
    // A long text wraps instead of being cut off at the edge of the message.
    let t = adw::Toast::new("");
    // Fewer characters a line when the text is large, or the message is measured wider than the screen,
    // too low for its lines, and the first and last line are cut off.
    let chars = (30.0 * 98304.0 / gtk::Settings::default().map_or(98304, |s| s.gtk_xft_dpi()).max(98304) as f64) as i32;
    // (But as many as its longest word has, up to 19: a word stays whole where there is room.)
    let chars = text.split_whitespace().map(|w| w.chars().count() as i32).max().unwrap_or(0).min(19).max(chars);
    let label = gtk::Label::builder().label(text).wrap(text.chars().count() as i32 > chars).wrap_mode(gtk::pango::WrapMode::WordChar).max_width_chars(chars).justify(gtk::Justification::Center).build();
    t.set_custom_title(Some(&label));
    t.set_timeout(4);
    t
}
