// SPDX-License-Identifier: GPL-3.0-only
//! Settings objects from the server shown as forms (JsonForm.kt): every field becomes an input by
//! its type, with labels, help, hidden and read-only fields, choices and order per screen.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Map, Value};

use crate::api::json::humanize;
use crate::i18n::{f, t};

#[derive(Default, Clone)]
pub struct Spec {
    pub labels: HashMap<String, String>,
    pub help: HashMap<String, String>,
    pub hide: HashSet<String>,
    pub read_only: HashSet<String>,
    /// Fields whose value can be null: "int", "string", "bool", "intlist".
    pub types: HashMap<String, String>,
    pub choices: HashMap<String, Vec<(String, String)>>,
    pub multiline: HashSet<String>,
    /// Listed fields come first, in this order.
    pub order: Vec<String>,
    /// Shown also when the answer leaves them out (Seerr does while they aren't set), and only sent with a value.
    pub also: Vec<String>,
}

/// Seerr's settings that are always a whole number: shown as one even when the server holds nothing there.
/// (Numbers that may be left empty are named "int" by their screen.)
const NUMBERS: [&str; 7] = ["port", "smtpPort", "priority", "blocklistedTagsLimit", "apiRequestTimeout", "forceMinTtl", "forceMaxTtl"];

/// Seerr's settings that are a text.
const TEXTS: [&str; 48] = [
    "applicationTitle", "applicationUrl", "discoverRegion", "streamingRegion", "originalLanguage", "blocklistRegion", "blocklistLanguage", "blocklistedTags", "youtubeUrl", "locale",
    "name", "ip", "hostname", "urlBase", "apiKey", "externalUrl", "webAppUrl", "externalHostname", "jellyfinForgotPasswordUrl", "user", "password", "bypassFilter", "baseUrl",
    "activeDirectory", "activeAnimeDirectory", "emailFrom", "senderName", "smtpHost", "authUser", "authPass", "pgpPrivateKey", "pgpPassword", "botUsername", "botAvatarUrl",
    "webhookUrl", "webhookRoleId", "webhookThreadId", "authHeader", "botAPI", "chatId", "messageThreadId", "accessToken", "channelTag", "userToken", "token", "topic", "tags", "username",
];

/// Seerr's settings that are on or off and may hold nothing.
const SWITCHES: [&str; 7] = ["useSsl", "supportVariables", "authMethodUsernamePassword", "authMethodToken", "syncEnabled", "preventSearch", "tagRequests"];

/// What a field is shown as.
#[derive(Debug, PartialEq)]
enum Kind {
    Switch,
    List,
    Number,
    Text,
    /// Nothing there, and not known what Seerr takes: shown, not edited.
    Unset,
}

fn kind(key: &str, raw: &Value, forced: &str) -> Kind {
    match (raw, forced) {
        (Value::Bool(_), _) | (Value::Null, "bool") => Kind::Switch,
        (Value::Array(_), _) | (Value::Null, "intlist") => Kind::List,
        (Value::Number(_), _) | (_, "int" | "number") => Kind::Number,
        (Value::String(_), _) if NUMBERS.contains(&key) => Kind::Number,
        (Value::String(_), _) | (_, "string") => Kind::Text,
        _ if SWITCHES.contains(&key) => Kind::Switch,
        _ if NUMBERS.contains(&key) => Kind::Number,
        _ if TEXTS.contains(&key) => Kind::Text,
        _ => Kind::Unset,
    }
}

impl Spec {
    pub fn labels(mut self, l: &[(&str, &str)]) -> Self {
        for (k, v) in l {
            self.labels.insert((*k).into(), (*v).into());
        }
        self
    }
    pub fn help(mut self, k: &str, v: &str) -> Self {
        self.help.insert(k.into(), v.into());
        self
    }
    pub fn hide(mut self, keys: &[&str]) -> Self {
        self.hide.extend(keys.iter().map(|k| k.to_string()));
        self
    }
    pub fn read_only(mut self, keys: &[&str]) -> Self {
        self.read_only.extend(keys.iter().map(|k| k.to_string()));
        self
    }
    pub fn types(mut self, l: &[(&str, &str)]) -> Self {
        for (k, v) in l {
            self.types.insert((*k).into(), (*v).into());
        }
        self
    }
    pub fn choice(mut self, k: &str, c: Vec<(String, String)>) -> Self {
        self.choices.insert(k.into(), c);
        self
    }
    pub fn multiline(mut self, keys: &[&str]) -> Self {
        self.multiline.extend(keys.iter().map(|k| k.to_string()));
        self
    }
    pub fn order(mut self, keys: &[&str]) -> Self {
        self.order = keys.iter().map(|k| k.to_string()).collect();
        self
    }
    pub fn also(mut self, keys: &[&str]) -> Self {
        self.also.extend(keys.iter().map(|k| k.to_string()));
        self
    }
}

/// An editable copy of a JSON object; changes are reported to the listeners (Save buttons).
pub struct Form {
    pub obj: RefCell<Value>,
    pub dirty: Cell<bool>,
    /// What the server has, as far as known: read, or last saved.
    there: RefCell<Value>,
    /// The fields whose text can't be saved as it stands there.
    wrong: RefCell<HashSet<String>>,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl Form {
    pub fn new(v: Value) -> Rc<Form> {
        Rc::new(Form { there: RefCell::new(v.clone()), obj: RefCell::new(v), dirty: Cell::new(false), wrong: RefCell::default(), listeners: RefCell::new(vec![]) })
    }
    pub fn get(&self, path: &str) -> Value {
        at(&self.obj.borrow(), path).cloned().unwrap_or(Value::Null)
    }
    /// Whether the server has nothing there.
    fn has_nothing(&self, path: &str) -> bool {
        at(&self.there.borrow(), path).is_none_or(Value::is_null)
    }
    /// From a field: what the server left out stays left out while nothing is filled in.
    fn put(&self, path: &str, value: Value) {
        let empty = value.is_null() || value.as_str() == Some("") || value.as_array().is_some_and(|a| a.is_empty());
        if empty && at(&self.there.borrow(), path).is_none() {
            let (parent, key) = path.rsplit_once('.').unwrap_or(("", path));
            let mut o = self.obj.borrow_mut();
            let parent = if parent.is_empty() { Some(&mut *o) } else { o.pointer_mut(&format!("/{}", parent.replace('.', "/"))) };
            if let Some(m) = parent.and_then(|p| p.as_object_mut()) {
                m.remove(key);
            }
        } else {
            self.set(path, value);
            return;
        }
        self.dirty.set(true);
        self.changed();
    }
    pub fn set(&self, path: &str, value: Value) {
        {
            let mut o = self.obj.borrow_mut();
            let parts: Vec<&str> = path.split('.').collect();
            let mut cur = &mut *o;
            for p in &parts[..parts.len() - 1] {
                if !cur.get(*p).map(|v| v.is_object()).unwrap_or(false) {
                    cur[*p] = Value::Object(Map::new());
                }
                cur = cur.get_mut(*p).unwrap();
            }
            cur[*parts.last().unwrap()] = value;
        }
        self.dirty.set(true);
        self.changed();
    }
    /// Whether every field holds something that can be saved.
    pub fn right(&self) -> bool {
        self.wrong.borrow().is_empty()
    }
    /// Marks the field when its text is wrong; nothing of the form can be saved until it's put right.
    pub fn mark(&self, path: &str, e: &impl IsA<gtk::Widget>, right: bool) {
        if right {
            e.remove_css_class("error");
            self.wrong.borrow_mut().remove(path);
        } else {
            e.add_css_class("error");
            self.wrong.borrow_mut().insert(path.into());
        }
        self.changed();
    }
    pub fn saved(&self) {
        self.there.replace(self.value());
        self.dirty.set(false);
        self.changed();
    }
    pub fn on_change(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Rc::new(f));
    }
    fn changed(&self) {
        let l: Vec<Rc<dyn Fn()>> = self.listeners.borrow().clone();
        for f in l {
            f();
        }
    }
    pub fn value(&self) -> Value {
        self.obj.borrow().clone()
    }
    /// The value to send, without what the server keeps itself or doesn't take.
    pub fn value_without(&self, keys: &[&str]) -> Value {
        let mut v = self.value();
        if let Some(o) = v.as_object_mut() {
            o.retain(|k, _| !keys.contains(&k.as_str()));
        }
        v
    }
}

fn at<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |v, p| v.get(p))
}

fn is_secret(key: &str) -> bool {
    let k = key.to_lowercase();
    let hit = ["pass", "password", "secret", "token", "apikey", "api_key", "botapi", "webhookurl", "webhook_url", "authheader", "authuser", "privatekey"].iter().any(|s| k.contains(s)) || k.ends_with("key");
    // ("bypassFilter" and the address of a "forgot password" page aren't secrets.)
    hit && !key.contains("Enabled") && !key.ends_with("Id") && !k.starts_with("bypass") && !k.ends_with("passwordurl")
}

fn help_row(text: &str) -> gtk::Widget {
    let l = gtk::Label::new(Some(text));
    l.set_wrap(true);
    l.set_xalign(0.0);
    l.add_css_class("caption");
    l.add_css_class("dim-label");
    l.set_margin_start(12);
    l.set_margin_end(12);
    l.set_margin_top(6);
    l.set_margin_bottom(6);
    l.upcast()
}

/// The number typed: null for an empty field, None when the text is no number ("1,5" is one, unless it has to be `whole`).
fn number(text: &str, whole: bool) -> Option<Value> {
    let t = text.trim();
    if t.is_empty() {
        return Some(Value::Null);
    }
    if let Ok(i) = t.parse::<i64>() {
        return Some(Value::from(i));
    }
    t.replace(',', ".").parse::<f64>().ok().filter(|x| !whole && x.is_finite()).map(Value::from)
}

/// A port field takes 1 to 65535 only (whether it may be empty is up to the field).
fn port_right(key: &str, v: &Value) -> bool {
    !(key == "port" || key.ends_with("Port")) || v.is_null() || v.as_i64().is_some_and(|n| (1..=65535).contains(&n))
}

/// Every field of the form (or of the object at `prefix`) as inputs, grouped like settings.
pub fn fields(form: &Rc<Form>, spec: &Spec, prefix: &str) -> gtk::Box {
    let out = gtk::Box::new(gtk::Orientation::Vertical, 18);
    if prefix.is_empty() {
        // (New fields, with what is in the form.)
        form.wrong.borrow_mut().clear();
    }
    let obj = if prefix.is_empty() { form.value() } else { form.get(prefix) };
    let Some(mut map) = obj.as_object().cloned() else { return out };
    for k in &spec.also {
        let (parent, k) = k.rsplit_once('.').unwrap_or(("", k));
        if parent == prefix && !map.contains_key(k) {
            map.insert(k.into(), Value::Null);
        }
    }
    let keys: Vec<String> = map.keys().cloned().collect();
    let full = |k: &str| if prefix.is_empty() { k.to_string() } else { format!("{prefix}.{k}") };
    let mut ordered: Vec<String> = spec.order.iter().filter_map(|o| {
        let k = if prefix.is_empty() { o.clone() } else { o.strip_prefix(&format!("{prefix}."))?.to_string() };
        (keys.contains(&k) && !k.contains('.')).then_some(k)
    }).collect();
    for k in &keys {
        if !spec.order.contains(&full(k)) && !ordered.contains(k) {
            ordered.push(k.clone());
        }
    }
    let group = adw::PreferencesGroup::new();
    group.add_css_class("ctrl-group");
    let mut nested = vec![];
    for k in ordered {
        let path = full(&k);
        if spec.hide.contains(&path) || spec.hide.contains(&k) {
            continue;
        }
        let raw = map.get(&k).cloned().unwrap_or(Value::Null);
        if raw.is_object() && !spec.choices.contains_key(&path) && !spec.choices.contains_key(&k) {
            nested.push((k.clone(), path.clone()));
            continue;
        }
        field(form, spec, &group, &path, &k, raw);
    }
    out.append(&group);
    for (k, path) in nested {
        let label = spec.labels.get(&path).or_else(|| spec.labels.get(&k)).cloned().unwrap_or_else(|| humanize(&k));
        let g = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let h = gtk::Label::new(Some(&label));
        h.set_xalign(0.0);
        h.set_wrap(true);
        h.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        h.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        h.add_css_class("heading");
        h.add_css_class("accent");
        g.append(&h);
        g.append(&fields(form, spec, &path));
        out.append(&g);
    }
    out
}

fn field(form: &Rc<Form>, spec: &Spec, group: &adw::PreferencesGroup, path: &str, key: &str, raw: Value) {
    let label = spec.labels.get(path).or_else(|| spec.labels.get(key)).cloned().unwrap_or_else(|| humanize(key));
    let label = glib::markup_escape_text(&label).to_string();
    let help = spec.help.get(path).or_else(|| spec.help.get(key)).cloned().filter(|h| !h.is_empty());
    let ro = spec.read_only.contains(path) || spec.read_only.contains(key);
    let forced = spec.types.get(path).or_else(|| spec.types.get(key)).cloned().unwrap_or_default();
    let choices = spec.choices.get(path).or_else(|| spec.choices.get(key)).cloned();
    let p = path.to_string();
    if let Some(ch) = choices {
        let cur = match &raw {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            v => v.to_string(),
        };
        let mut items = ch.clone();
        // Without a chosen entry the row shows the first one by itself, as if the server had that.
        if !items.iter().any(|c| c.0 == cur) {
            items.push((cur.clone(), if cur.is_empty() { t("Not set").to_string() } else { cur.clone() }));
        }
        let labels: Vec<&str> = items.iter().map(|c| c.1.as_str()).collect();
        let row = adw::ComboRow::builder().title(label.as_str()).model(&gtk::StringList::new(&labels)).sensitive(!ro).build();
        row.set_selected(items.iter().position(|c| c.0 == cur).map(|x| x as u32).unwrap_or(gtk::INVALID_LIST_POSITION));
        if let Some(h) = &help {
            // Plain text, like the title: a combo row doesn't read markup.
            row.set_subtitle(h);
        }
        // Large text, or long words: the value goes under the title. Beside it, only "…" was left of it, or "Default (serv…".
        let long = label.chars().count() + labels.iter().map(|l| l.chars().count()).max().unwrap_or(0) > 30;
        if long || gtk::Settings::default().map_or(98304, |s| s.gtk_xft_dpi()) > 126_812 {
            crate::ui::util::wrap_list(&row);
            row.set_factory(Some(&gtk::SignalListItemFactory::new()));
            row.set_subtitle_lines(0);
            let help = help.clone();
            let show = move |r: &adw::ComboRow| {
                let now = r.selected_item().and_downcast::<gtk::StringObject>().map(|s| s.string().to_string()).unwrap_or_default();
                r.set_subtitle(&match &help {
                    Some(h) => format!("{now}\n{h}"),
                    None => now,
                });
            };
            show(&row);
            row.connect_selected_item_notify(show);
        }
        let as_int = raw.is_number() || forced == "int";
        let (form, was) = (form.clone(), raw.clone());
        row.connect_selected_notify(move |r| {
            if let Some((v, _)) = items.get(r.selected() as usize) {
                // Back to what the server has: exactly that, not a text made of it.
                let val = if *v == cur { was.clone() } else if as_int { v.parse::<i64>().map(Value::from).unwrap_or_else(|_| Value::from(v.clone())) } else { Value::from(v.clone()) };
                form.put(&p, val);
            }
        });
        group.add(&row);
        return;
    }
    match kind(key, &raw, &forced) {
        Kind::Switch => {
            let row = adw::SwitchRow::builder().title(label).active(raw.as_bool().unwrap_or(false)).sensitive(!ro).build();
            if let Some(h) = &help {
                row.set_subtitle(&glib::markup_escape_text(h));
            }
            let form = form.clone();
            row.connect_active_notify(move |r| form.set(&p, Value::Bool(r.is_active())));
            group.add(&row);
        }
        Kind::List => {
            let a = raw.as_array().cloned().unwrap_or_default();
            if a.iter().any(|x| x.is_object() || x.is_array()) {
                let row = adw::ActionRow::builder().title(label).subtitle(f("{a0} entries (edit in the web UI)", &[("a0", &a.len() as &dyn std::fmt::Display)])).build();
                group.add(&row);
                return;
            }
            let numeric = a.first().map(|x| x.is_number()).unwrap_or(false) || forced == "intlist";
            let text = a.iter().map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).collect::<Vec<_>>().join(", ");
            let row = adw::EntryRow::builder().title(label).text(text).sensitive(!ro).build();
            crate::ui::hint::fits(&row);
            let form = form.clone();
            row.connect_changed(move |e| {
                let parts: Vec<String> = e.text().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                let v = if numeric { parts.iter().map(|s| s.parse::<i64>().ok()).collect::<Option<Vec<_>>>().map(Value::from) } else { Some(Value::from(parts)) };
                form.mark(&p, e, v.is_some());
                if let Some(v) = v {
                    form.put(&p, v);
                }
            });
            group.add(&row);
            if let Some(h) = &help {
                group.add(&help_row(h));
            }
        }
        Kind::Number => {
            let text = match &raw {
                Value::Number(n) => n.as_f64().filter(|f| f.fract() == 0.0).map(|f| (f as i64).to_string()).unwrap_or_else(|| n.to_string()),
                Value::Null => String::new(),
                v => v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()),
            };
            let row = adw::EntryRow::builder().title(label).text(text).input_purpose(gtk::InputPurpose::Number).sensitive(!ro).build();
            crate::ui::hint::fits(&row);
            let form = form.clone();
            let name = key.to_string();
            let whole = forced == "int" || NUMBERS.contains(&key) || raw.as_f64().is_some_and(|n| n.fract() == 0.0);
            // (A number Seerr can't do without isn't saved empty, unless the server has nothing there either.)
            let may_be_empty = forced == "int" || forced == "number";
            row.connect_changed(move |e| {
                let v = number(&e.text(), whole).filter(|v| port_right(&name, v) && (!v.is_null() || may_be_empty || form.has_nothing(&p)));
                form.mark(&p, e, v.is_some());
                if let Some(v) = v {
                    form.put(&p, v);
                }
            });
            group.add(&row);
            if let Some(h) = &help {
                group.add(&help_row(h));
            }
        }
        Kind::Unset => group.add(&adw::ActionRow::builder().title(label).subtitle(t("Not set")).build()),
        Kind::Text => {
            let text = raw.as_str().map(str::to_string).unwrap_or_default();
            if spec.multiline.contains(path) || spec.multiline.contains(key) {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
                b.set_margin_top(8);
                b.set_margin_bottom(8);
                b.set_margin_start(12);
                b.set_margin_end(12);
                let l = gtk::Label::new(Some(&glib::markup_escape_text(&label)));
                l.set_xalign(0.0);
                l.add_css_class("caption-heading");
                b.append(&l);
                let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::Char).height_request(90).editable(!ro).build();
                tv.add_css_class("text-area");
                tv.add_css_class("monospace");
                tv.buffer().set_text(&text);
                let form = form.clone();
                // The buffer isn't a widget (release.rs doesn't drop its handlers): drop them with the view.
                crate::ui::release::on_close(&tv, { let b: gtk::glib::Object = tv.buffer().upcast(); move || unsafe { gtk::glib::gobject_ffi::g_signal_handlers_destroy(b.as_ptr()) } });
                tv.buffer().connect_changed(move |buf| form.put(&p, Value::from(buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string())));
                crate::ui::util::follows_cursor(&tv);
                b.append(&tv);
                group.add(&b);
            } else if is_secret(key) {
                let row = adw::PasswordEntryRow::builder().title(label).text(text).build();
                crate::ui::hint::fits(&row);
                // (Read-only, but the eye still shows it, and it can be copied.)
                row.set_editable(!ro);
                let form = form.clone();
                row.connect_changed(move |e| form.put(&p, Value::from(e.text().to_string())));
                group.add(&row);
            } else {
                let row = adw::EntryRow::builder().title(label).text(text).build();
                crate::ui::hint::fits(&row);
                row.set_editable(!ro);
                let form = form.clone();
                row.connect_changed(move |e| form.put(&p, Value::from(e.text().to_string())));
                group.add(&row);
            }
            if let Some(h) = &help {
                group.add(&help_row(h));
            }
        }
    }
    let _ = t;
}

/// A Save button that's only on with changes.
pub fn save_button(form: &Rc<Form>, label: &str) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.add_css_class("suggested-action");
    b.add_css_class("pill");
    b.set_halign(gtk::Align::End);
    crate::ui::fit::button(&b);
    b.set_sensitive(form.dirty.get() && form.right());
    let (b2, f2) = (b.clone(), Rc::downgrade(form));
    form.on_change(move || {
        if let Some(f) = f2.upgrade() {
            b2.set_sensitive(f.dirty.get() && f.right());
        }
    });
    b
}

/// `b` (Test, or a Save that's always on) is off while a field is wrong.
pub fn needs_right(form: &Rc<Form>, b: &gtk::Button) {
    let (b, f) = (b.clone(), Rc::downgrade(form));
    form.on_change(move || {
        if let Some(f) = f.upgrade() {
            b.set_sensitive(f.right());
        }
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_text_that_is_no_number_is_never_another_number() {
        assert_eq!(number(" 12 ", true), Some(json!(12)));
        assert_eq!(number("", true), Some(Value::Null));
        assert_eq!(number("1,5", false), Some(json!(1.5)));
        for wrong in ["12x", "1,5", "1.5", "1 2", "x"] {
            assert_eq!(number(wrong, true), None, "{wrong}");
        }
        for wrong in ["12x", "1,2,3", "inf", "NaN"] {
            assert_eq!(number(wrong, false), None, "{wrong}");
        }
    }

    #[test]
    fn a_null_is_shown_as_what_seerr_takes_there() {
        let null = Value::Null;
        for key in NUMBERS {
            for v in [null.clone(), json!(5), json!("5")] {
                assert_eq!(kind(key, &v, ""), Kind::Number, "{key} {v}");
            }
        }
        for key in TEXTS {
            assert_eq!(kind(key, &null, ""), Kind::Text, "{key}");
        }
        for key in SWITCHES {
            assert_eq!(kind(key, &null, ""), Kind::Switch, "{key}");
        }
        assert_eq!(kind("somethingNew", &null, ""), Kind::Unset);
        assert_eq!(kind("somethingNew", &json!("x"), ""), Kind::Text);
        assert_eq!(kind("somethingNew", &json!(1), ""), Kind::Number);
        assert_eq!(kind("port", &null, "int"), Kind::Number);
        assert_eq!(kind("tags", &null, "intlist"), Kind::List);
        assert_eq!(kind("tags", &null, "string"), Kind::Text);
        assert_eq!(kind("telegramSendSilently", &null, "bool"), Kind::Switch);
    }

    #[test]
    fn what_was_left_out_is_only_sent_with_a_value() {
        let form = Form::new(json!({"a": "x", "options": {"b": "y", "c": null}}));
        form.put("options.new", json!("z"));
        assert_eq!(form.value(), json!({"a": "x", "options": {"b": "y", "c": null, "new": "z"}}));
        form.put("options.new", json!(""));
        form.put("top", Value::Null);
        form.put("options.b", json!(""));
        assert_eq!(form.value(), json!({"a": "x", "options": {"b": "", "c": null}}));
        // Saved with a value, then emptied: the server has to be told.
        form.put("options.new", json!("z"));
        assert!(form.has_nothing("options.new") && form.has_nothing("options.c") && !form.has_nothing("options.b"));
        form.saved();
        assert!(!form.has_nothing("options.new"));
        form.put("options.new", json!(""));
        assert_eq!(form.value(), json!({"a": "x", "options": {"b": "", "c": null, "new": ""}}));
    }

    #[test]
    fn a_port_is_one_to_65535() {
        for (key, v, right) in [("port", json!(1), true), ("smtpPort", json!(65535), true), ("port", json!(65536), false), ("smtpPort", json!(0), false), ("port", json!(-1), false), ("port", Value::Null, true), ("timeout", json!(70000), true)] {
            assert_eq!(port_right(key, &v), right, "{key} {v}");
        }
    }
}
