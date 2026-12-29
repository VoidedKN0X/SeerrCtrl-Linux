// SPDX-License-Identifier: GPL-3.0-only
//! A page's head (title, search field, filter chips) that stands above its list. On a phone held sideways the head took
//! nearly the whole height, so there it scrolls away with the list. Upright it stands still, exactly as in a plain box.
//!
//! Nothing is taken out and put back when the phone is turned: the text and the cursor in the search field, the chosen
//! chips and the place in the list stay. The list keeps its own scrolled window; it only gets room at its top for the head,
//! and the head follows its scrolling. A list that makes its rows as they come into view goes on doing so ([Slide]).
use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene, gsk};
use std::cell::{Cell, RefCell};

/// On its side: wider than high, and not higher than a phone. (The keyboard makes an upright window lower, never wider than
/// high.)
const LOW: i32 = 600;

mod imp {
    use super::*;

    /// Holds the head in a scrolled window of its own that shares the list's position: a finger on the head scrolls too.
    #[derive(Default)]
    pub struct Port {
        pub gone: Cell<i32>,
        adj: RefCell<[Option<gtk::Adjustment>; 2]>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Port {
        const NAME: &'static str = "CtrlFoldPort";
        type Type = super::Port;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Scrollable,);
    }

    /// What a gtk::Scrollable has. Made anew for each class: one that is in a class already can't go into another.
    fn scrolling() -> Vec<glib::ParamSpec> {
        ["hadjustment", "vadjustment", "hscroll-policy", "vscroll-policy"].map(|n| glib::ParamSpecOverride::for_interface::<gtk::Scrollable>(n)).into()
    }

    impl ObjectImpl for Port {
        fn properties() -> &'static [glib::ParamSpec] {
            static P: std::sync::OnceLock<Vec<glib::ParamSpec>> = std::sync::OnceLock::new();
            P.get_or_init(scrolling)
        }
        fn set_property(&self, _: usize, v: &glib::Value, p: &glib::ParamSpec) {
            match p.name() {
                "hadjustment" => self.adj.borrow_mut()[0] = v.get().unwrap_or(None),
                "vadjustment" => self.adj.borrow_mut()[1] = v.get().unwrap_or(None),
                _ => {}
            }
        }
        fn property(&self, _: usize, p: &glib::ParamSpec) -> glib::Value {
            match p.name() {
                "hadjustment" => self.adj.borrow()[0].to_value(),
                "vadjustment" => self.adj.borrow()[1].to_value(),
                _ => gtk::ScrollablePolicy::Minimum.to_value(),
            }
        }
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Port {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }
        fn measure(&self, o: gtk::Orientation, size: i32) -> (i32, i32, i32, i32) {
            let (min, nat, _, _) = self.obj().first_child().map_or((0, 0, -1, -1), |c| c.measure(o, size));
            (min, nat, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(c) = self.obj().first_child() {
                let least = c.measure(gtk::Orientation::Vertical, width).0;
                let gone = self.gone.get();
                c.allocate(width, (height + gone).max(least), -1, Some(gsk::Transform::new().translate(&graphene::Point::new(0.0, -gone as f32))));
            }
        }
    }

    impl ScrollableImpl for Port {}

    /// Between a scrolled window and a list that scrolls by itself (gtk::ListView, gtk::GridView): first the room above the
    /// list scrolls away, then the list. Without a room it is as if it weren't there.
    #[derive(Default)]
    pub struct Slide {
        room: Cell<i32>,
        /// The scrolled window's position, and the list's own.
        outer: RefCell<Option<(gtk::Adjustment, glib::SignalHandlerId)>>,
        across: RefCell<Option<gtk::Adjustment>>,
        inner: gtk::Adjustment,
        busy: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Slide {
        const NAME: &'static str = "CtrlFoldSlide";
        type Type = super::Slide;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Scrollable,);
    }

    impl ObjectImpl for Slide {
        fn properties() -> &'static [glib::ParamSpec] {
            static P: std::sync::OnceLock<Vec<glib::ParamSpec>> = std::sync::OnceLock::new();
            P.get_or_init(scrolling)
        }
        fn set_property(&self, _: usize, v: &glib::Value, p: &glib::ParamSpec) {
            let a: Option<gtk::Adjustment> = v.get().unwrap_or(None);
            match p.name() {
                "hadjustment" => {
                    if let Some(l) = self.list() {
                        l.set_hadjustment(a.as_ref());
                    }
                    self.across.replace(a);
                }
                "vadjustment" => {
                    if let Some((old, id)) = self.outer.take() {
                        old.disconnect(id);
                    }
                    if let Some(a) = a {
                        let me = self.obj().downgrade();
                        let id = a.connect_value_changed(move |a| {
                            if let Some(me) = me.upgrade() {
                                me.imp().scrolled(a.value());
                            }
                        });
                        self.outer.replace(Some((a, id)));
                        self.changed();
                    }
                }
                _ => {}
            }
        }
        fn property(&self, _: usize, p: &glib::ParamSpec) -> glib::Value {
            match p.name() {
                "hadjustment" => self.across.borrow().to_value(),
                "vadjustment" => self.outer.borrow().as_ref().map(|(a, _)| a.clone()).to_value(),
                _ => gtk::ScrollablePolicy::Minimum.to_value(),
            }
        }
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Slide {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            self.obj().first_child().map_or(gtk::SizeRequestMode::ConstantSize, |c| c.request_mode())
        }
        fn measure(&self, o: gtk::Orientation, size: i32) -> (i32, i32, i32, i32) {
            let (min, nat, _, _) = self.obj().first_child().map_or((0, 0, -1, -1), |c| c.measure(o, size));
            (min, nat, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let Some(c) = self.obj().first_child() else { return };
            let gone = self.outer.borrow().as_ref().map_or(0.0, |(a, _)| a.value()).clamp(0.0, self.room.get() as f64);
            let down = self.room.get() - gone as i32;
            c.allocate(width, height, -1, (down > 0).then(|| gsk::Transform::new().translate(&graphene::Point::new(0.0, down as f32))));
        }
    }

    impl ScrollableImpl for Slide {}

    impl Slide {
        fn list(&self) -> Option<gtk::Scrollable> {
            self.obj().first_child()?.dynamic_cast().ok()
        }

        pub fn hold(&self, list: &gtk::Widget) {
            list.set_parent(&*self.obj());
            if let Some(l) = self.list() {
                l.set_vadjustment(Some(&self.inner));
            }
            let me = self.obj().downgrade();
            self.inner.connect_changed(move |_| {
                if let Some(me) = me.upgrade() {
                    me.imp().changed();
                }
            });
            let me = self.obj().downgrade();
            self.inner.connect_value_changed(move |_| {
                if let Some(me) = me.upgrade() {
                    me.imp().changed();
                }
            });
        }

        pub fn set_room(&self, room: i32) {
            if self.room.replace(room) != room {
                self.changed();
                self.obj().queue_allocate();
            }
        }

        /// The scrolled window was scrolled.
        fn scrolled(&self, to: f64) {
            if self.busy.replace(true) {
                return;
            }
            self.inner.set_value((to - self.room.get() as f64).max(0.0));
            self.busy.set(false);
            if self.room.get() > 0 {
                self.obj().queue_allocate();
            }
        }

        /// The list has another length or went to another place by itself.
        fn changed(&self) {
            let Some(outer) = self.outer.borrow().as_ref().map(|(a, _)| a.clone()) else { return };
            if self.busy.replace(true) {
                return;
            }
            let (i, room) = (&self.inner, self.room.get() as f64);
            let at = if i.value() > 0.0 { room + i.value() } else { outer.value().min(room) };
            outer.configure(at, 0.0, room + i.upper(), i.step_increment(), i.page_increment(), i.page_size());
            self.busy.set(false);
        }
    }

    /// Where a list was before the window was turned. Other rows fit then (a grid gets three columns for seven), so the place
    /// can't be worked out from the new one; turned back without scrolling, the list goes back to it.
    struct Place {
        list: glib::WeakRef<gtk::ScrolledWindow>,
        before: f64,
        /// Turned back: to there.
        to: Option<f64>,
        /// Where the list came to stand, once it has its new size.
        after: Option<f64>,
    }

    #[derive(Default)]
    pub struct Fold {
        pub port: super::Port,
        pub over: gtk::ScrolledWindow,
        pub body: RefCell<Option<gtk::Widget>>,
        /// What the head's scrolled window has while it stands still.
        still: gtk::Adjustment,
        /// The scrolled windows that were seen, and what got the room at its top (with the margin it had).
        seen: RefCell<Vec<glib::WeakRef<gtk::ScrolledWindow>>>,
        roomy: RefCell<Vec<(glib::WeakRef<gtk::Widget>, i32)>>,
        aside: Cell<bool>,
        place: RefCell<Option<Place>>,
        turns: Cell<u32>,
        /// The user did something since the last turn: scrolled, perhaps. Where the list stands then is their own choice.
        pub touched: Cell<bool>,
        focus: RefCell<Option<(glib::WeakRef<gtk::Window>, glib::SignalHandlerId)>>,
        /// What had the focus last.
        was: glib::WeakRef<gtk::Widget>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Fold {
        const NAME: &'static str = "CtrlFold";
        type Type = super::Fold;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Fold {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Fold {
        /// Going to the head's field from something else on the page shows it. Not when the focus only comes back to it, as
        /// after a question or a sheet, or from another app: then the list stays where it was.
        fn root(&self) {
            self.parent_root();
            let Some(win) = self.obj().root().and_downcast::<gtk::Window>() else { return };
            let me = self.obj().downgrade();
            let id = win.connect_focus_widget_notify(move |win| {
                let Some(me) = me.upgrade() else { return };
                let i = me.imp();
                let (was, now) = (i.was.upgrade(), GtkWindowExt::focus(win));
                i.was.set(now.as_ref());
                let (Some(was), Some(now)) = (was, now) else { return };
                let in_head = |w: &gtk::Widget| w.is_ancestor(&i.port);
                if in_head(&now) && !in_head(&was) && was.is_ancestor(&me) {
                    me.show_head();
                }
            });
            self.focus.replace(Some((win.downgrade(), id)));
        }
        fn unroot(&self) {
            if let Some((win, id)) = self.focus.take() {
                if let Some(win) = win.upgrade() {
                    win.disconnect(id);
                }
            }
            self.parent_unroot();
        }
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }
        fn measure(&self, o: gtk::Orientation, size: i32) -> (i32, i32, i32, i32) {
            let Some(body) = self.body.borrow().clone() else { return (0, 0, -1, -1) };
            let (a, b) = (self.port.measure(o, size), body.measure(o, size));
            // (The least height is the one on its side, where the head scrolls away: which way round the phone is held isn't known here.)
            if o == gtk::Orientation::Vertical { (b.0, a.1 + b.1, -1, -1) } else { (a.0.max(b.0), a.1.max(b.1), -1, -1) }
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let Some(body) = self.body.borrow().clone() else { return };
            let (least, head, _, _) = self.port.measure(gtk::Orientation::Vertical, width);
            let aside = self.obj().root().and_then(|r| r.surface()).is_some_and(|s| s.width() > s.height() && s.height() < LOW)
                // (Or a head so high that hardly any of the list would be left.)
                || head * 3 > height * 2;
            let turned = self.aside.replace(aside) != aside;
            if turned {
                // On its side the head lies over the list's empty top.
                if aside {
                    self.over.insert_after(&*self.obj(), Some(&body));
                } else {
                    self.over.insert_before(&*self.obj(), Some(&body));
                }
            }
            if turned {
                self.turned(&body);
            }
            let list = if aside { super::showing(&body) } else { None };
            self.watch(&body);
            self.room(&body, if list.is_some() { head } else { 0 });
            let body_least = body.measure(gtk::Orientation::Vertical, width).0;
            let Some(list) = list else {
                self.over.set_vadjustment(Some(&self.still));
                self.port.imp().gone.set(0);
                let head = head.min((height - body_least).max(least));
                self.over.allocate(width, head, -1, None);
                body.allocate(width, (height - head).max(body_least), -1, Some(gsk::Transform::new().translate(&graphene::Point::new(0.0, head as f32))));
                return;
            };
            let at = list.vadjustment();
            let gone = (at.value() as i32).clamp(0, head);
            if self.over.vadjustment() != at {
                self.over.set_vadjustment(Some(&at));
            }
            if self.port.imp().gone.replace(gone) != gone {
                self.port.queue_allocate();
            }
            body.allocate(width, height.max(body_least), -1, None);
            self.over.allocate(width, head - gone, -1, None);
        }
    }

    impl Fold {
        fn turned(&self, body: &gtk::Widget) {
            let was = self.place.take();
            let touched = self.touched.replace(false);
            let Some(list) = super::showing(body) else { return };
            let now = list.vadjustment().value();
            let (mut before, mut to) = (now, None);
            if let Some(p) = was.filter(|p| p.list.upgrade().as_ref() == Some(&list)) {
                match p.after {
                    Some(after) if (after - now).abs() < 1.0 => to = Some(p.before),
                    Some(_) => {}
                    None if touched => {}
                    // (Turned again before the list had settled.)
                    None => (before, to) = (p.to.unwrap_or(now), Some(p.before)),
                }
            }
            self.place.replace(Some(Place { list: list.downgrade(), before, to, after: None }));
            let turn = self.turns.get() + 1;
            self.turns.set(turn);
            let (me, frames) = (self.obj().downgrade(), Cell::new(0));
            list.add_tick_callback(move |list, _| {
                frames.set(frames.get() + 1);
                let Some(me) = me.upgrade().filter(|m| m.imp().turns.get() == turn) else { return glib::ControlFlow::Break };
                if frames.get() < 3 {
                    return glib::ControlFlow::Continue;
                }
                if let Some(to) = to.filter(|_| !me.imp().touched.get()) {
                    list.vadjustment().set_value(to);
                }
                // (A grid goes on for a moment finding its place.)
                let (me, list) = (me.downgrade(), list.downgrade());
                glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
                    let (Some(me), Some(list)) = (me.upgrade(), list.upgrade()) else { return };
                    let i = me.imp();
                    if i.turns.get() != turn {
                        return;
                    }
                    if i.touched.get() {
                        i.place.replace(None);
                    } else if let Some(p) = i.place.borrow_mut().as_mut() {
                        p.after = Some(list.vadjustment().value());
                    }
                });
                glib::ControlFlow::Break
            });
        }

        /// The head follows every scrolled window in the page.
        fn watch(&self, body: &gtk::Widget) {
            let mut all = vec![];
            super::scrollers(body, &mut all);
            let mut seen = self.seen.borrow_mut();
            seen.retain(|w| w.upgrade().is_some());
            for w in all {
                if seen.iter().any(|s| s.upgrade().as_ref() == Some(&w)) {
                    continue;
                }
                seen.push(w.downgrade());
                let me = self.obj().downgrade();
                w.vadjustment().connect_value_changed(move |_| {
                    if let Some(me) = me.upgrade().filter(|m| m.imp().aside.get()) {
                        me.queue_allocate();
                    }
                });
                let me = self.obj().downgrade();
                w.connect_map(move |_| {
                    if let Some(me) = me.upgrade() {
                        me.queue_allocate();
                    }
                });
            }
        }

        /// The room for the head at the top of every list.
        fn room(&self, body: &gtk::Widget, room: i32) {
            let mut all = vec![];
            super::scrollers(body, &mut all);
            let mut roomy = self.roomy.borrow_mut();
            roomy.retain(|(w, _)| w.upgrade().is_some());
            for w in all.iter().filter_map(|s| s.child()) {
                if let Some(s) = w.downcast_ref::<super::Slide>() {
                    s.imp().set_room(room);
                }
                let Some(w) = w.downcast_ref::<gtk::Viewport>().and_then(|v| v.child()) else { continue };
                let known = roomy.iter().find(|(k, _)| k.upgrade().as_ref() == Some(&w)).map(|(_, m)| *m);
                if known.is_none() && room == 0 {
                    continue;
                }
                let own = known.unwrap_or_else(|| {
                    roomy.push((w.downgrade(), w.margin_top()));
                    w.margin_top()
                });
                if w.margin_top() != own + room {
                    w.set_margin_top(own + room);
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct Port(ObjectSubclass<imp::Port>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl Default for Port {
    fn default() -> Self {
        glib::Object::new()
    }
}

glib::wrapper! {
    pub struct Slide(ObjectSubclass<imp::Slide>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

/// A list that makes its rows as they come into view, in its scrolled window.
#[allow(dead_code)]
pub fn long_list(list: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let slide: Slide = glib::Object::new();
    slide.set_overflow(gtk::Overflow::Hidden);
    slide.imp().hold(list.as_ref());
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&slide).build()
}

glib::wrapper! {
    pub struct Fold(ObjectSubclass<imp::Fold>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Fold {
    /// `head` above `body`; `body` is a scrolled window, or a stack or box that begins with one (a list that scrolls by itself
    /// comes from [long_list]).
    pub fn new(head: &impl IsA<gtk::Widget>, body: &impl IsA<gtk::Widget>) -> Self {
        let me: Self = glib::Object::new();
        me.set_overflow(gtk::Overflow::Hidden);
        me.set_vexpand(true);
        let i = me.imp();
        i.port.set_overflow(gtk::Overflow::Hidden);
        head.as_ref().set_parent(&i.port);
        i.over.set_policy(gtk::PolicyType::Never, gtk::PolicyType::External);
        i.over.set_child(Some(&i.port));
        i.over.set_parent(&me);
        body.as_ref().set_parent(&me);
        i.body.replace(Some(body.as_ref().clone()));
        // Only looks on: every event goes on to what it was meant for.
        let hands = gtk::EventControllerLegacy::new();
        hands.set_propagation_phase(gtk::PropagationPhase::Capture);
        let m = me.downgrade();
        hands.connect_event(move |_, e| {
            use gtk::gdk::EventType::*;
            if let Some(me) = m.upgrade().filter(|_| matches!(e.event_type(), TouchBegin | ButtonPress | Scroll | KeyPress)) {
                me.imp().touched.set(true);
            }
            glib::Propagation::Proceed
        });
        me.add_controller(hands);
        // Typing in the head's field, or going to it (see `root` above): the list goes back to its top, where the field is.
        let mut fields = vec![];
        texts(head.as_ref(), &mut fields);
        for f in fields {
            let me = me.downgrade();
            f.connect_changed(move |f| {
                if let Some(me) = me.upgrade().filter(|_| f.has_focus()) {
                    me.show_head();
                }
            });
        }
        me
    }

    /// The head, when it is a box: something can still be put into it.
    #[allow(dead_code)]
    pub fn head(&self) -> gtk::Box {
        self.imp().port.first_child().and_downcast().unwrap_or_default()
    }

    fn show_head(&self) {
        let i = self.imp();
        if i.port.imp().gone.get() > 0 {
            i.over.vadjustment().set_value(0.0);
        }
    }
}

fn children(w: &gtk::Widget) -> impl Iterator<Item = gtk::Widget> + use<> {
    std::iter::successors(w.first_child(), |c| c.next_sibling())
}

fn texts(w: &gtk::Widget, out: &mut Vec<gtk::Text>) {
    match w.downcast_ref::<gtk::Text>() {
        Some(t) => out.push(t.clone()),
        None => children(w).for_each(|c| texts(&c, out)),
    }
}

/// The scrolled windows that scroll up and down, not those inside another one.
fn scrollers(w: &gtk::Widget, out: &mut Vec<gtk::ScrolledWindow>) {
    match w.downcast_ref::<gtk::ScrolledWindow>() {
        Some(s) => {
            if s.vscrollbar_policy() != gtk::PolicyType::Never {
                out.push(s.clone());
            }
        }
        None => children(w).for_each(|c| scrollers(&c, out)),
    }
}

/// The one that is shown now.
fn showing(w: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    if !w.is_visible() {
        return None;
    }
    if let Some(s) = w.downcast_ref::<gtk::ScrolledWindow>() {
        return (s.vscrollbar_policy() != gtk::PolicyType::Never).then(|| s.clone());
    }
    match w.downcast_ref::<gtk::Stack>() {
        Some(s) => s.visible_child().and_then(|c| showing(&c)),
        None => children(w).find_map(|c| showing(&c)),
    }
}

/// An empty page inside a scrolled one is as tall as its text: with a scrolled window of its own it would shrink there to
/// a strip that scrolls by itself, and the head above it would stay.
pub fn whole(s: &adw::StatusPage) {
    s.connect_map(|s| {
        let Some(own) = s.first_child().and_downcast::<gtk::ScrolledWindow>() else { return };
        let mut up = s.parent();
        while let Some(w) = up {
            if w.downcast_ref::<gtk::ScrolledWindow>().is_some_and(|w| w.vscrollbar_policy() != gtk::PolicyType::Never) {
                own.set_vscrollbar_policy(gtk::PolicyType::Never);
                return;
            }
            up = w.parent();
        }
    });
}
