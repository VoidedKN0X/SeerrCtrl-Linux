// SPDX-License-Identifier: GPL-3.0-only
//! Notifications (CheckWorker.kt, Notifier.kt, PushReceiver.kt, UnifiedPush.kt). Every 15, 30 or 60
//! minutes (and straight away when a push from Seerr's webhook arrives through ntfy) SeerrCtrl asks
//! the server what changed and notifies about the differences. The first check only records the
//! current state, so there's no flood of old news. The app keeps running hidden for this, started
//! at login, as Android's WorkManager job does.
//!
//! Instant notifications: SeerrCtrl subscribes to its own unguessable topic on an ntfy server over
//! one long HTTP connection. Seerr's webhook posts to it; a push is only a hint, nothing in it is
//! shown: SeerrCtrl then asks the Seerr server itself, exactly like the background check.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use adw::prelude::*;
use gtk::{gio, glib};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::models::{MediaStatus, RequestStatus, issue_type_name, perm};
use crate::api::{self, J};
use crate::data::{cache, lock, prefs, session};
use crate::i18n::{f, pf, t};
use crate::{ntfyctrl, rt};

pub const CH_MINE: &str = "mine";
pub const CH_PENDING: &str = "pending";
pub const CH_ISSUES: &str = "issues";

const MAX_SEEN: usize = 400;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    who: String,
    primed: bool,
    mine: BTreeMap<String, String>,
    pending: BTreeSet<String>,
    issues: BTreeSet<String>,
    myissues: BTreeMap<String, String>,
    /// The secret Approve/Decline buttons carry; replaced on sign-out.
    action_token: String,
    /// The secret notification taps carry.
    route_token: String,
}

pub fn state_path() -> PathBuf {
    prefs::data_dir().join("notify_state.json")
}

fn read_state() -> State {
    let (mut s, state) = crate::intact::load_checked::<State>(&state_path());
    // Not everything it knew: the next check only records what there is, or old news would come again.
    s.primed &= !state.suspect();
    s
}

fn write_state(s: &State) {
    let _ = prefs::write_json(&state_path(), s);
}

fn new_token() -> String {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 32];
    ring::rand::SystemRandom::new().fill(&mut b).ok();
    hex::encode(b)
}

fn tokens() -> (String, String) {
    let mut s = read_state();
    let mut changed = false;
    if s.action_token.is_empty() {
        s.action_token = new_token();
        changed = true;
    }
    if s.route_token.is_empty() {
        s.route_token = new_token();
        changed = true;
    }
    if changed {
        write_state(&s);
    }
    (s.action_token, s.route_token)
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn check_route_token(token: &str) -> bool {
    same(token, &tokens().1)
}

/// The ids seen, trimmed to the newest without dropping any id in this check's list (SeenIds.kt).
fn trim(seen: BTreeSet<String>, current: &BTreeSet<String>) -> BTreeSet<String> {
    if seen.len() <= MAX_SEEN {
        return seen;
    }
    let mut keep: BTreeSet<String> = current.iter().filter(|c| seen.contains(*c)).cloned().collect();
    let mut all: Vec<&String> = seen.iter().collect();
    all.sort_by_key(|id| std::cmp::Reverse(id.parse::<i64>().unwrap_or(i64::MIN)));
    for id in all {
        if keep.len() >= MAX_SEEN {
            break;
        }
        keep.insert(id.clone());
    }
    keep
}

fn merge_capped(now: BTreeMap<String, String>, old: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let current: BTreeSet<String> = now.keys().cloned().collect();
    let all: BTreeSet<String> = old.keys().chain(now.keys()).cloned().collect();
    let keep = trim(all, &current);
    keep.into_iter().filter_map(|k| now.get(&k).or_else(|| old.get(&k)).map(|v| (k, v.clone()))).collect()
}

/// One notification to show.
#[derive(Clone, Debug)]
pub struct Note {
    pub id: String,
    pub channel: &'static str,
    pub title: String,
    pub text: String,
    pub route: String,
    pub poster: Option<Vec<u8>>,
    /// A pending request's id, for Approve/Decline buttons.
    pub request: Option<i64>,
}

/// What a push from Seerr's webhook says (PushEvent): the kind of event, nothing else trusted.
#[derive(Clone, Debug, Default)]
pub struct PushEvent {
    pub kind: String,
}

pub const PUSH_TEST: &str = "TEST_NOTIFICATION";
const REQUEST_TYPES: [&str; 7] = ["MEDIA_PENDING", "MEDIA_APPROVED", "MEDIA_AUTO_APPROVED", "MEDIA_AVAILABLE", "MEDIA_FAILED", "MEDIA_DECLINED", "MEDIA_AUTO_REQUESTED"];
const ISSUE_TYPES: [&str; 4] = ["ISSUE_CREATED", "ISSUE_COMMENT", "ISSUE_RESOLVED", "ISSUE_REOPENED"];
/// Seerr's notification types the webhook is asked to send (bit flags).
pub const WEBHOOK_TYPES: i64 = 2 | 4 | 8 | 16 | 64 | 128 | 256 | 512 | 1024 | 2048 | 4096;
/// The webhook's JSON payload: only the kind of event and numbers, no titles or names.
pub const TEMPLATE: &str = "{\n  \"app\": \"SeerrCtrl\",\n  \"notification_type\": \"{{notification_type}}\",\n  \"media_type\": \"{{media_type}}\",\n  \"media_tmdbid\": \"{{media_tmdbid}}\",\n  \"request_id\": \"{{request_id}}\",\n  \"issue_id\": \"{{issue_id}}\"\n}";

impl PushEvent {
    pub fn parse(text: &str) -> PushEvent {
        let kind = serde_json::from_str::<Value>(text).ok().and_then(|o| o.s("notification_type")).map(|s| s.trim().to_uppercase()).unwrap_or_default();
        PushEvent { kind }
    }
    fn about_request(&self) -> bool {
        REQUEST_TYPES.contains(&self.kind.as_str())
    }
    fn about_issue(&self) -> bool {
        ISSUE_TYPES.contains(&self.kind.as_str())
    }
}

static RUN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn poster_and_title(kind: &str, tmdb: i64) -> (String, Option<Vec<u8>>) {
    let d = cache::media(kind, tmdb).await.ok();
    let title = d.as_ref().and_then(|d| d.s("title").or_else(|| d.s("name"))).unwrap_or_else(|| if kind == "tv" { t("A series").into() } else { t("A movie").into() });
    let poster = match d.as_ref().and_then(|d| session::tmdb(d.s("posterPath").as_deref(), "w185")) {
        // (The phone's shell reads it: only what may go to a reader.)
        Some(url) => api::api().image_bytes(&url).await.ok().filter(|b| crate::picsize::sent_opens(b)),
        None => None,
    };
    (title, poster)
}

fn media_route(kind: &str, tmdb: i64) -> String {
    format!("{}/{tmdb}", if kind == "tv" { "tv" } else { "movie" })
}

/// One check of the server. Returns the notifications to show.
pub async fn check(push: Option<PushEvent>) -> Vec<Note> {
    let _guard = RUN.lock().await;
    if push.is_some() {
        // A push arrives the moment Seerr acts; give it a moment to finish writing.
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    let p = prefs::load();
    if !session::configured() || !p.notify_enabled || !api::api().has_cookie() {
        tracing::info!("check skipped: configured {} notify {} cookie {}", session::configured(), p.notify_enabled, api::api().has_cookie());
        return vec![];
    }
    // The session had ended before: nothing is asked, and it was said.
    let ended = || crate::refused::is(api::SIGN_IN, &session::server().mark());
    if ended() {
        return vec![];
    }
    let me = match api::get("/auth/me", &[]).await {
        Ok(me) => me,
        Err(e) => {
            tracing::info!("check: {e:#}");
            if ended() {
                let text = t("Your session ended, so no notifications arrive. Open SeerrCtrl to sign in again.").to_string();
                return vec![Note { id: "signed-out".into(), channel: CH_MINE, title: t("Signed out of Seerr").into(), text, route: "requests".into(), poster: None, request: None }];
            }
            return vec![];
        }
    };
    if !session::has_public() {
        let _ = session::load_public().await;
    }
    let my_id = me.i("id");
    let perms = me.i("permissions");
    let mut st = read_state();
    let who = format!("{}#{my_id}", api::api().base());
    if st.who != who {
        let (a, r) = (st.action_token.clone(), st.route_token.clone());
        st = State { who, action_token: a, route_token: r, ..Default::default() };
    }
    let first = !st.primed;
    let requests = first || push.as_ref().map(|e| !e.about_issue()).unwrap_or(true);
    let issue_lists = first || push.as_ref().map(|e| !e.about_request()).unwrap_or(true);
    let mut notes = vec![];
    let r: anyhow::Result<()> = async {
        if requests && p.notify_mine {
            my_requests(&mut st, my_id, first, &mut notes).await?;
        }
        if requests && p.notify_pending && perm::has(perms, &[perm::MANAGE_REQUESTS], false) {
            pending_requests(&mut st, my_id, first, &mut notes).await?;
        }
        if issue_lists && p.notify_issues {
            issues(&mut st, my_id, perm::has(perms, &[perm::MANAGE_ISSUES], false), first, &mut notes).await?;
        }
        Ok(())
    }
    .await;
    if let Err(e) = r {
        // Nothing recorded: the next check catches up.
        tracing::info!("check failed: {e:#}");
        return vec![];
    }
    tracing::info!("check done: {} new", notes.len());
    st.primed = true;
    write_state(&st);
    notes
}

async fn my_requests(st: &mut State, my_id: i64, first: bool, notes: &mut Vec<Note>) -> anyhow::Result<()> {
    let list = api::get("/request", &crate::q!["take" => 40, "sort" => "modified", "requestedBy" => my_id, "filter" => "all"]).await?;
    let old = std::mem::take(&mut st.mine);
    let mut now = BTreeMap::new();
    for r in list.a("results") {
        let id = r.i("id").to_string();
        let media = r.o("media");
        let is4k = r.b("is4k");
        let rs = RequestStatus::of(r.i("status"));
        let avail = MediaStatus::of(media.io(if is4k { "status4k" } else { "status" }));
        let sig = format!("{}:{}", rs as i64, avail as i64);
        now.insert(id.clone(), sig.clone());
        let prev = old.get(&id).cloned().unwrap_or_default();
        if first || prev.is_empty() || prev == sig {
            continue;
        }
        let mut parts = prev.split(':').map(|x| x.parse::<i64>().unwrap_or(0));
        let (p_st, p_av) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        let kind = media.s("mediaType").unwrap_or_else(|| "movie".into());
        let tmdb = media.i("tmdbId");
        let (title, poster) = poster_and_title(&kind, tmdb).await;
        let what = if is4k { f("{a0} in 4K", &[("a0", &title as &dyn std::fmt::Display)]) } else { title.clone() };
        let w = [("a0", &what as &dyn std::fmt::Display)];
        let text = if avail == MediaStatus::Available && p_av != MediaStatus::Available as i64 {
            Some(f("{a0} is now available", &w))
        } else if avail == MediaStatus::Partial && p_av != MediaStatus::Partial as i64 {
            Some(f("{a0} is partially available", &w))
        } else if rs != RequestStatus::of(p_st) {
            match rs {
                RequestStatus::Approved => Some(f("Your request for {a0} was approved", &w)),
                RequestStatus::Declined => Some(f("Your request for {a0} was declined", &w)),
                RequestStatus::Failed => Some(f("Your request for {a0} failed to process", &w)),
                RequestStatus::Completed => Some(f("Your request for {a0} is complete", &w)),
                RequestStatus::Pending => None,
            }
        } else {
            None
        };
        let Some(text) = text else { continue };
        notes.push(Note { id: format!("r{}", 10_000 + r.i("id")), channel: CH_MINE, title, text, route: media_route(&kind, tmdb), poster, request: None });
    }
    st.mine = merge_capped(now, old);
    Ok(())
}

async fn pending_requests(st: &mut State, my_id: i64, first: bool, notes: &mut Vec<Note>) -> anyhow::Result<()> {
    let list = api::get("/request", &crate::q!["take" => 30, "sort" => "added", "filter" => "pending"]).await?;
    let mut seen = std::mem::take(&mut st.pending);
    let mut current = BTreeSet::new();
    for r in list.a("results") {
        let id = r.i("id");
        current.insert(id.to_string());
        if !seen.insert(id.to_string()) || first {
            continue;
        }
        let by = r.o("requestedBy");
        if by.i("id") == my_id {
            continue;
        }
        let media = r.o("media");
        let kind = media.s("mediaType").unwrap_or_else(|| "movie".into());
        let tmdb = media.i("tmdbId");
        let (title, poster) = poster_and_title(&kind, tmdb).await;
        let mut seasons: Vec<i64> = r.a("seasons").iter().map(|s| s.i("seasonNumber")).collect();
        seasons.sort();
        let who = by.s("displayName").unwrap_or_else(|| t("Someone").into());
        let list = seasons.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        let what = if kind == "tv" && !seasons.is_empty() {
            pf(seasons.len() as i64, "season {list}", "seasons {list}", &[("list", &list as &dyn std::fmt::Display)])
        } else if kind == "tv" {
            t("this series").into()
        } else {
            t("this movie").into()
        };
        let args = [("a0", &who as &dyn std::fmt::Display), ("a1", &what as &dyn std::fmt::Display)];
        let text = if r.b("is4k") { f("{a0} requested 4K {a1}", &args) } else { f("{a0} requested {a1}", &args) };
        notes.push(Note { id: format!("r{}", 20_000 + id), channel: CH_PENDING, title, text, route: media_route(&kind, tmdb), poster, request: Some(id) });
    }
    st.pending = trim(seen, &current);
    Ok(())
}

async fn issues(st: &mut State, my_id: i64, manager: bool, first: bool, notes: &mut Vec<Note>) -> anyhow::Result<()> {
    if manager {
        let open = api::get("/issue", &crate::q!["take" => 30, "sort" => "added", "filter" => "open"]).await?;
        let mut seen = std::mem::take(&mut st.issues);
        let mut current = BTreeSet::new();
        for i in open.a("results") {
            let id = i.i("id");
            current.insert(id.to_string());
            if !seen.insert(id.to_string()) || first {
                continue;
            }
            if i.o("createdBy").i("id") == my_id {
                continue;
            }
            let media = i.o("media");
            let (title, poster) = poster_and_title(&media.s("mediaType").unwrap_or_else(|| "movie".into()), media.i("tmdbId")).await;
            let msg = i.a("comments").first().and_then(|c| c.s("message")).unwrap_or_else(|| t("reported a problem").into());
            let who = i.o("createdBy").s("displayName").unwrap_or_else(|| t("Someone").into());
            notes.push(Note {
                id: format!("i{}", 30_000 + id),
                channel: CH_ISSUES,
                title: f("{a0} issue: {a1}", &[("a0", &issue_type_name(i.i("issueType")) as &dyn std::fmt::Display), ("a1", &title as &dyn std::fmt::Display)]),
                text: f("{a0}: {a1}", &[("a0", &who as &dyn std::fmt::Display), ("a1", &msg as &dyn std::fmt::Display)]),
                route: format!("issue/{id}"),
                poster,
                request: None,
            });
        }
        st.issues = trim(seen, &current);
    }
    // Issues you reported: replies and status changes.
    // Newer Seerr versions refuse the createdBy filter: then the newest issues, filtered here.
    let mine = match api::get("/issue", &crate::q!["take" => 30, "sort" => "modified", "filter" => "all", "createdBy" => my_id]).await {
        Ok(v) => v,
        Err(e) if api::code_of(&e) == 400 => {
            let all = api::get("/issue", &crate::q!["take" => 100, "sort" => "modified", "filter" => "all"]).await?;
            serde_json::json!({"results": all.a("results").iter().filter(|i| i.o("createdBy").i("id") == my_id).cloned().collect::<Vec<_>>()})
        }
        Err(e) => return Err(e),
    };
    let old = std::mem::take(&mut st.myissues);
    let mut now = BTreeMap::new();
    for i in mine.a("results") {
        let id = i.i("id");
        let comments = i.a("comments").len() as i64;
        let sig = format!("{}:{comments}", i.i("status"));
        now.insert(id.to_string(), sig.clone());
        let prev = old.get(&id.to_string()).cloned().unwrap_or_default();
        if first || prev.is_empty() || prev == sig {
            continue;
        }
        let mut parts = prev.split(':').map(|x| x.parse::<i64>().unwrap_or(0));
        let (p_st, p_count) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        let media = i.o("media");
        let (title, poster) = poster_and_title(&media.s("mediaType").unwrap_or_else(|| "movie".into()), media.i("tmdbId")).await;
        let text = if i.i("status") == 2 && p_st != 2 {
            Some(t("Your issue was marked as resolved").to_string())
        } else if i.i("status") == 1 && p_st == 2 {
            Some(t("Your issue was reopened").to_string())
        } else if comments > p_count {
            // The list doesn't say who wrote a comment; the issue itself does.
            let full = api::get(&format!("/issue/{id}"), &[]).await.ok();
            let last = full.as_ref().and_then(|f| f.a("comments").last().cloned());
            match last {
                Some(l) if l.o("user").i("id") == my_id => None,
                l => {
                    let l = l.unwrap_or(Value::Null);
                    let who = l.o("user").s("displayName").unwrap_or_else(|| t("Someone").into());
                    Some(f("{a0} replied: {a1}", &[("a0", &who as &dyn std::fmt::Display), ("a1", &l.s("message").unwrap_or_default() as &dyn std::fmt::Display)]))
                }
            }
        } else {
            None
        };
        let Some(text) = text else { continue };
        notes.push(Note { id: format!("i{}", 40_000 + id), channel: CH_ISSUES, title, text, route: format!("issue/{id}"), poster, request: None });
    }
    st.myissues = merge_capped(now, old);
    Ok(())
}

// ---------- showing them ----------

thread_local! {
    /// What's in the notification list now: id → (channel, route), to post again without details.
    static POSTED: RefCell<HashMap<String, (&'static str, String)>> = RefCell::new(HashMap::new());
    static LISTENERS: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
    static TIMER: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
    static PUSH: RefCell<Option<rt::TaskGuard>> = const { RefCell::new(None) };
    static PUSH_STATE: std::cell::Cell<PushStatus> = const { std::cell::Cell::new(PushStatus::Idle) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PushStatus {
    Idle,
    Connected,
    Unavailable,
}

pub fn push_status() -> PushStatus {
    if ntfyctrl::in_use() {
        // NtfyCtrl holds the stream: its state, in the same words.
        let p = prefs::load();
        let Some((server, topic)) = p.push_endpoint.as_deref().and_then(ntfyctrl::split_endpoint).filter(|_| p.notify_enabled && p.push_enabled) else { return PushStatus::Idle };
        return match ntfyctrl::stream_state(&server, &topic).as_deref() {
            Some("connected") => PushStatus::Connected,
            Some("waiting") | Some("failed") => PushStatus::Unavailable,
            _ => PushStatus::Idle,
        };
    }
    PUSH_STATE.with(|p| p.get())
}

/// Runs `f` after every check (tab badges refresh).
pub fn on_checked(f: impl Fn() + 'static) {
    LISTENERS.with(|l| l.borrow_mut().push(Box::new(f)));
}

fn checked() {
    LISTENERS.with(|l| l.borrow().iter().for_each(|f| f()));
}

fn app() -> Option<gio::Application> {
    gio::Application::default()
}

pub fn public_title(channel: &str) -> &'static str {
    match channel {
        CH_PENDING => t("New request"),
        CH_ISSUES => t("Issue update"),
        _ => t("Request update"),
    }
}

/// Somebody is looking: the window is in front, or was opened just now.
fn looked_at() -> bool {
    let Some(w) = crate::ui::window::Window::current() else { return false };
    w.widget().is_active() || SHOWN.with(|s| s.get()).is_some_and(|t| t.elapsed().as_secs() < 15)
}

thread_local! {
    static SHOWN: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// The window is being shown.
pub fn window_shown() {
    SHOWN.with(|s| s.set(Some(std::time::Instant::now())));
}

pub fn post(n: &Note) {
    // (The page says so itself.)
    if n.id == "signed-out" && looked_at() {
        return;
    }
    let Some(app) = app() else { return };
    // With the app lock on, no titles, names, comments or posters, and no buttons.
    let locked = lock::enabled();
    let (title, text) = if locked { (public_title(n.channel).to_string(), t("Unlock SeerrCtrl to see details").to_string()) } else { (n.title.clone(), n.text.clone()) };
    let mut notif = ntfyctrl::Note::new(&title);
    notif.set_body(Some(&text));
    let route_token = tokens().1;
    notif.set_default_action_and_target_value("app.open-route", Some(&format!("{}|{route_token}", n.route).to_variant()));
    if let (false, Some(p)) = (locked, &n.poster) {
        notif.set_icon(&gio::BytesIcon::new(&glib::Bytes::from(p)));
    } else {
        notif.set_icon(&gio::ThemedIcon::new(crate::APP_ID));
    }
    notif.set_category(Some(if n.channel == CH_PENDING { "x-seerrctrl.request" } else { "x-seerrctrl.update" }));
    notif.set_priority(if n.channel == CH_PENDING { gio::NotificationPriority::High } else { gio::NotificationPriority::Normal });
    if let (false, Some(rid)) = (locked, n.request) {
        let token = tokens().0;
        let target = (rid, n.id.clone(), n.title.clone(), token).to_variant();
        notif.add_button_with_target_value(t("Approve"), "app.approve", Some(&target));
        notif.add_button_with_target_value(t("Decline"), "app.decline", Some(&target));
    }
    ntfyctrl::send(&app, Some(&n.id), &notif);
    POSTED.with(|p| p.borrow_mut().insert(n.id.clone(), (n.channel, n.route.clone())));
}

/// A short follow-up in place of a notification (after Approve/Decline), gone after 8 seconds.
fn replace(id: &str, channel: &'static str, title: &str, text: &str) {
    let Some(app) = app() else { return };
    let mut notif = ntfyctrl::Note::new(if lock::enabled() { public_title(channel) } else { title });
    notif.set_body(Some(text));
    notif.set_icon(&gio::ThemedIcon::new(crate::APP_ID));
    ntfyctrl::send(&app, Some(id), &notif);
    let id = id.to_string();
    // Kept running until it's gone again (a process woken by NtfyCtrl would end sooner).
    let hold = app.hold();
    glib::timeout_add_seconds_local_once(8, move || {
        if let Some(app) = gio::Application::default() {
            ntfyctrl::withdraw(&app, &id);
        }
        drop(hold);
    });
}

/// The app lock was just turned on: notifications already shown lose their details and buttons.
pub fn hide_details() {
    let posted: Vec<(String, (&'static str, String))> = POSTED.with(|p| p.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    for (id, (channel, route)) in posted {
        post(&Note { id, channel, title: String::new(), text: String::new(), route, poster: None, request: None });
    }
}

/// Approve or Decline tapped on a notification.
pub fn decide_from_notification(rid: i64, nid: String, title: String, token: String, approve: bool) {
    // Signed out since it was posted: never act with whatever account is signed in later.
    if !session::configured() || !same(&token, &tokens().0) {
        if let Some(app) = app() {
            ntfyctrl::withdraw(&app, &nid);
        }
        return;
    }
    // With the app lock on, only while SeerrCtrl is unlocked.
    if lock::enabled() && (!lock::is_open() || crate::ui::lock::expired()) {
        replace(&nid, CH_PENDING, &title, t("Open SeerrCtrl and unlock it to approve or decline"));
        return;
    }
    // Kept running while Seerr is asked (a process NtfyCtrl started for the tap ends soon).
    let hold = app().map(|a| a.hold());
    rt::spawn_local(async move {
        let _hold = hold;
        let path = format!("/request/{rid}/{}", if approve { "approve" } else { "decline" });
        let ok = rt::run(async move { api::post0(&path).await.is_ok() }).await;
        let text = match (ok, approve) {
            (true, true) => t("Approved"),
            (true, false) => t("Declined"),
            (false, true) => t("Couldn't approve — open the app"),
            (false, false) => t("Couldn't decline — open the app"),
        };
        replace(&nid, CH_PENDING, &title, text);
        checked();
    });
}

/// Runs a check now and shows what it found.
pub fn check_now(push: Option<PushEvent>) {
    rt::spawn_local(async move {
        let notes = rt::run(check(push)).await;
        for n in &notes {
            post(n);
        }
        checked();
    });
}

/// (Re)starts the background checks and the push connection to match the settings.
pub fn schedule() {
    let p = prefs::load();
    TIMER.with(|t| {
        if let Some(id) = t.borrow_mut().take() {
            id.remove();
        }
    });
    let on = p.notify_enabled && session::configured();
    if !p.run_in_background {
        // "Run in the background" off: nothing starts SeerrCtrl, and it ends with its window (checks
        // and push only while it's open).
        ntfyctrl::unregister();
        prefs::set_autostart(false);
    } else if ntfyctrl::in_use() {
        // NtfyCtrl listens and keeps the time; SeerrCtrl only checks when it's woken.
        prefs::set_autostart(false);
        start_push(false);
        ntfyctrl::register(&registration(&p, on));
        return;
    }
    ntfyctrl::unregister();
    prefs::set_autostart(on && p.run_in_background);
    if on {
        let every = p.notify_every.max(15);
        let id = glib::timeout_add_seconds_local(every * 60, || {
            check_now(None);
            glib::ControlFlow::Continue
        });
        TIMER.with(|t| t.replace(Some(id)));
    }
    start_push(on && p.push_enabled);
}

/// What NtfyCtrl does for SeerrCtrl: the push topic and the check interval (as `schedule`).
fn registration(p: &prefs::Prefs, on: bool) -> ntfyctrl::Registration {
    let topics = if p.push_enabled { p.push_endpoint.as_deref().and_then(ntfyctrl::split_endpoint).into_iter().collect() } else { vec![] };
    ntfyctrl::Registration {
        name: "SeerrCtrl",
        enabled: on,
        topics,
        check_every_min: p.notify_every.max(15),
        // At login SeerrCtrl checked as soon as it had started.
        first_check_after_s: 20,
        extra_checks: vec![],
        push_min_gap_s: 0,
        resident: false,
        background_args: vec![],
        categories: vec![
            (CH_MINE.into(), t("Request update").into(), p.notify_mine),
            (CH_PENDING.into(), t("New request").into(), p.notify_pending),
            (CH_ISSUES.into(), t("Issue update").into(), p.notify_issues),
        ],
        settings_action: String::new(),
    }
}

/// NtfyCtrl woke SeerrCtrl: a push on its topic (handled as its own stream did) or a background check.
pub fn on_wake(trigger: ntfyctrl::Trigger, work: ntfyctrl::Work) {
    let push = match &trigger {
        ntfyctrl::Trigger::Push { message, .. } => Some(message.clone()),
        ntfyctrl::Trigger::Check | ntfyctrl::Trigger::CheckKind(_) => None,
    };
    rt::spawn_local(async move {
        // Woken without a window (service mode): the sign-in isn't loaded yet (the window loads it).
        if crate::ui::window::Window::current().is_none() {
            rt::run(session::load()).await;
        }
        match push {
            Some(text) => {
                let p = prefs::update(|p| p.push_last = glib::real_time() / 1_000_000);
                if session::configured() && p.notify_enabled && p.push_enabled {
                    let ev = PushEvent::parse(&text);
                    if ev.kind == PUSH_TEST {
                        post(&Note { id: "push-test".into(), channel: CH_MINE, title: t("Push works").into(), text: t("Seerr's webhook can now wake SeerrCtrl through ntfy.").into(), route: "requests".into(), poster: None, request: None });
                    } else {
                        run_check(Some(ev)).await;
                    }
                }
            }
            None => run_check(None).await,
        }
        work.finish();
    });
}

async fn run_check(push: Option<PushEvent>) {
    let notes = rt::run(check(push)).await;
    for n in &notes {
        post(n);
    }
    checked();
}

/// Stops everything and forgets what was seen: signed out, or the session ended.
pub fn sign_out() {
    TIMER.with(|t| {
        if let Some(id) = t.borrow_mut().take() {
            id.remove();
        }
    });
    start_push(false);
    if let Some(app) = app() {
        POSTED.with(|p| {
            for id in p.borrow().keys() {
                ntfyctrl::withdraw(&app, id);
            }
            p.borrow_mut().clear();
        });
    }
    // New tokens: buttons handed out for this sign-in stop working.
    write_state(&State::default());
    prefs::set_autostart(false);
}

/// Signed out on purpose: drop the push address, so a webhook left on Seerr can't wake the app.
pub fn drop_push() {
    prefs::update(|p| {
        p.push_enabled = false;
        p.push_endpoint = None;
        p.push_last = 0;
    });
}

// ---------- ntfy ----------

/// A new push address: an unguessable topic on the chosen ntfy server.
pub fn new_endpoint(server: &str) -> String {
    let alphabet = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut b = [0u8; 24];
    use ring::rand::SecureRandom;
    ring::rand::SystemRandom::new().fill(&mut b).ok();
    let topic: String = b.iter().map(|x| alphabet[*x as usize % alphabet.len()] as char).collect();
    format!("{}/seerrctrl{topic}", server.trim().trim_end_matches('/'))
}

#[derive(Debug)]
enum PushMsg {
    Connected,
    Down,
    Message(String),
}

/// Follows the ntfy topic, for as long as somebody asks.
async fn listen(endpoint: &str, tx: &async_channel::Sender<PushMsg>) {
    let mut backoff = 5u64;
    loop {
        let url = format!("{endpoint}/json");
        let res = reqwest::Client::builder().referer(false).user_agent(api::USER_AGENT).https_only(endpoint.starts_with("https://")).connect_timeout(std::time::Duration::from_secs(20)).build().map(|c| c.get(&url).send());
        let ok = match res {
            Ok(fut) => match fut.await {
                Ok(resp) if resp.status().is_success() => {
                    let _ = tx.send(PushMsg::Connected).await;
                    backoff = 5;
                    use futures_util::StreamExt;
                    let mut stream = resp.bytes_stream();
                    let mut buf = Vec::new();
                    // ntfy sends a keepalive every 45 s; silence for longer means a dead link.
                    loop {
                        match tokio::time::timeout(std::time::Duration::from_secs(120), stream.next()).await {
                            Ok(Some(Ok(chunk))) => {
                                buf.extend_from_slice(&chunk);
                                while let Some(nl) = buf.iter().position(|b| *b == b'\n') {
                                    let line: Vec<u8> = buf.drain(..=nl).collect();
                                    if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                                        if v.s("event").as_deref() == Some("message") {
                                            let _ = tx.send(PushMsg::Message(v.s("message").unwrap_or_default())).await;
                                        }
                                    }
                                }
                            }
                            _ => break,
                        }
                    }
                    true
                }
                _ => false,
            },
            Err(_) => false,
        };
        if !ok {
            let _ = tx.send(PushMsg::Down).await;
            backoff = (backoff * 2).min(300);
        }
        tokio::time::sleep(std::time::Duration::from_secs(backoff)).await;
    }
}

/// What the topic says; its connection goes when nobody listens any more (turned off, or another address).
fn follow(endpoint: String) -> async_channel::Receiver<PushMsg> {
    let (tx, rx) = async_channel::unbounded::<PushMsg>();
    rt::rt().spawn(async move {
        tokio::select! {
            _ = listen(&endpoint, &tx) => {}
            _ = tx.closed() => {}
        }
    });
    rx
}

fn start_push(on: bool) {
    PUSH.with(|p| p.replace(None));
    PUSH_STATE.with(|p| p.set(PushStatus::Idle));
    let endpoint = prefs::load().push_endpoint;
    let (true, Some(endpoint)) = (on, endpoint) else { return };
    let guard = rt::forward(
        move || follow(endpoint),
        |m| match m {
            PushMsg::Connected => PUSH_STATE.with(|p| p.set(PushStatus::Connected)),
            PushMsg::Down => PUSH_STATE.with(|p| p.set(PushStatus::Unavailable)),
            PushMsg::Message(text) => {
                PUSH_STATE.with(|p| p.set(PushStatus::Connected));
                let p = prefs::update(|p| p.push_last = glib::real_time() / 1_000_000);
                if !session::configured() || !p.notify_enabled || !p.push_enabled {
                    return;
                }
                let ev = PushEvent::parse(&text);
                if ev.kind == PUSH_TEST {
                    post(&Note { id: "push-test".into(), channel: CH_MINE, title: t("Push works").into(), text: t("Seerr's webhook can now wake SeerrCtrl through ntfy.").into(), route: "requests".into(), poster: None, request: None });
                } else {
                    check_now(Some(ev));
                }
            }
        },
    );
    PUSH.with(|p| p.replace(Some(guard)));
}

/// Posts a test to the push address, like Seerr's webhook will. True when the ntfy server took it.
pub async fn send_test(endpoint: String) -> bool {
    let body = json!({"app": "SeerrCtrl", "notification_type": PUSH_TEST}).to_string();
    let c = match reqwest::Client::builder().referer(false).user_agent(api::USER_AGENT).timeout(std::time::Duration::from_secs(15)).build() {
        Ok(c) => c,
        Err(_) => return false,
    };
    matches!(c.post(&endpoint).header("Content-Type", "application/json").body(body).send().await, Ok(r) if r.status().is_success())
}

#[cfg(test)]
mod push_tests {
    use std::io::{Read, Write};
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_connection_goes_when_push_is_turned_off() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let rx = follow(format!("http://{}/topic", l.local_addr().unwrap()));
        let (mut c, _) = l.accept().unwrap();
        c.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut b = [0u8; 4096];
        assert!(c.read(&mut b).unwrap() > 0);
        c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\n\r\n{\"event\":\"message\",\"message\":\"hello\"}\n").unwrap();
        assert!(matches!(rx.recv_blocking(), Ok(PushMsg::Connected)));
        assert!(matches!(rx.recv_blocking(), Ok(PushMsg::Message(m)) if m == "hello"));
        drop(rx);
        // (Closed, not still open after a minute.)
        assert!(matches!(c.read(&mut b), Ok(0) | Err(_)) && c.peek(&mut b).is_ok_and(|n| n == 0));
    }
}
