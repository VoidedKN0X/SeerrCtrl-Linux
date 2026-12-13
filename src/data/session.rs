// SPDX-License-Identifier: GPL-3.0-only
//! The saved server and sign-in (Prefs.kt, Session.kt). The address, a trusted certificate and the
//! "http is fine" choice are in ~/.config/seerrctrl/server.json; Seerr's session cookie is in the
//! keyring. With the app lock on (and notifications off) the cookie is also sealed with the lock's
//! key, so it can't be read while the app is locked.

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{keyring, lock, prefs};
use crate::api::models::{MediaServer, perm};
use crate::api::{self, J};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub base_url: String,
    /// "Allow self-signed certificate": a certificate is (or should be) pinned.
    pub allow_insecure: bool,
    /// SHA-256 (hex) of the self-signed certificate the person confirmed; "" when none.
    pub pinned_cert: String,
    /// The person confirmed their http:// address is unencrypted.
    pub http_ack: bool,
    /// Stable id this install uses towards plex.tv for Plex sign-in.
    pub plex_client_id: String,
}

fn path() -> std::path::PathBuf {
    prefs::config_dir().join("server.json")
}

pub fn server() -> Server {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_server(s: &Server) {
    prefs::write_json(&path(), s);
}

pub fn plex_client_id() -> String {
    let mut s = server();
    if s.plex_client_id.is_empty() {
        let b: Vec<u8> = (0..16).map(|_| rand_byte()).collect();
        s.plex_client_id = format!("{}-{}-{}-{}-{}", hex::encode(&b[0..4]), hex::encode(&b[4..6]), hex::encode(&b[6..8]), hex::encode(&b[8..10]), hex::encode(&b[10..16]));
        save_server(&s);
    }
    s.plex_client_id
}

fn rand_byte() -> u8 {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 1];
    ring::rand::SystemRandom::new().fill(&mut b).ok();
    b[0]
}

/// Whether a saved sign-in exists (sealed or not). Set at start and on sign-in/out.
static CONFIGURED: AtomicBool = AtomicBool::new(false);
static SEALED: AtomicBool = AtomicBool::new(false);

pub fn configured() -> bool {
    CONFIGURED.load(Ordering::SeqCst)
}

pub fn cookie_sealed() -> bool {
    SEALED.load(Ordering::SeqCst)
}

/// The sign-in should be sealed with the app lock: the lock is on and nothing needs it in the
/// background (notifications off).
pub fn seal_wanted() -> bool {
    lock::enabled() && !prefs::load().notify_enabled
}

/// Reads the saved state at start. Returns the cookie when it can be read now.
pub async fn load() -> String {
    let raw = keyring::get("session").await.and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    let s = server();
    CONFIGURED.store(!s.base_url.is_empty() && !raw.is_empty(), Ordering::SeqCst);
    SEALED.store(lock::is_sealed(&raw), Ordering::SeqCst);
    let cookie = if lock::is_sealed(&raw) { lock::open(&raw).unwrap_or_default() } else { raw };
    api::api().reload(&s.base_url, &cookie, &s.pinned_cert, s.http_ack);
    cookie
}

/// Saves a (new) session cookie: sealed when wanted, and never unprotected while locked.
pub async fn save_cookie(v: String) {
    if v.is_empty() {
        keyring::delete("session").await;
        SEALED.store(false, Ordering::SeqCst);
        return;
    }
    let stored = if seal_wanted() {
        match lock::seal(&v) {
            Some(s) => s,
            None => return,
        }
    } else {
        v
    };
    SEALED.store(lock::is_sealed(&stored), Ordering::SeqCst);
    keyring::set("session", "SeerrCtrl sign-in", stored.as_bytes()).await;
}

/// Seals or unseals the saved cookie to match [seal_wanted] (needs the app unlocked if sealed now).
pub async fn reseal() {
    let raw = keyring::get("session").await.and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    let plain = if lock::is_sealed(&raw) { lock::open(&raw).unwrap_or_default() } else { raw };
    if !plain.is_empty() {
        save_cookie(plain).await;
    }
}

/// Saves the server the setup screen just signed in to.
pub async fn commit_candidate() {
    let (base, pin, http_ok, cookie) = api::api().candidate();
    let mut s = server();
    s.base_url = base;
    s.pinned_cert = pin.clone();
    s.allow_insecure = !pin.is_empty();
    s.http_ack = http_ok;
    save_server(&s);
    api::api().commit_candidate();
    save_cookie(cookie).await;
    CONFIGURED.store(true, Ordering::SeqCst);
}

/// Trusts `fingerprint` for the saved server from now on.
pub fn pin_saved_server(fingerprint: &str) {
    let mut s = server();
    s.pinned_cert = fingerprint.to_string();
    s.allow_insecure = true;
    save_server(&s);
    api::api().set_pin(fingerprint);
}

pub fn acknowledge_http() {
    let mut s = server();
    s.http_ack = true;
    save_server(&s);
    api::api().set_http_ok();
}

/// Forgets the session here (the server is kept, for signing in again).
pub async fn clear_session() {
    keyring::delete("session").await;
    CONFIGURED.store(false, Ordering::SeqCst);
    SEALED.store(false, Ordering::SeqCst);
    set_me(None);
    let s = server();
    api::api().reload(&s.base_url, "", &s.pinned_cert, s.http_ack);
}

// ---------- who's signed in, and the server's public settings ----------

static ME: RwLock<Option<Value>> = RwLock::new(None);
static PUBLIC: RwLock<Option<Value>> = RwLock::new(None);

pub fn me() -> Value {
    ME.read().unwrap().clone().unwrap_or(Value::Null)
}
pub fn has_me() -> bool {
    ME.read().unwrap().is_some()
}
pub fn set_me(v: Option<Value>) {
    *ME.write().unwrap() = v;
}
pub fn public() -> Value {
    PUBLIC.read().unwrap().clone().unwrap_or(Value::Null)
}
pub fn has_public() -> bool {
    PUBLIC.read().unwrap().is_some()
}

pub async fn load_public() -> anyhow::Result<()> {
    let p = api::get("/settings/public", &[]).await?;
    *PUBLIC.write().unwrap() = Some(p);
    Ok(())
}

pub async fn refresh() -> anyhow::Result<()> {
    load_public().await?;
    let me = api::get("/auth/me", &[]).await?;
    set_me(Some(me));
    Ok(())
}

pub fn user_id() -> i64 {
    me().i("id")
}
pub fn permissions() -> i64 {
    me().i("permissions")
}
pub fn display_name() -> String {
    let m = me();
    m.s("displayName").or_else(|| m.s("username")).or_else(|| m.s("email")).unwrap_or_else(|| crate::i18n::t("You").into())
}
pub fn can(p: &[i64]) -> bool {
    perm::has(permissions(), p, false)
}
pub fn can_any(p: &[i64]) -> bool {
    perm::has(permissions(), p, true)
}
pub fn app_title() -> String {
    public().s("applicationTitle").unwrap_or_else(|| crate::i18n::t("Seerr").into())
}
pub fn media_server() -> MediaServer {
    MediaServer::of(public().io("mediaServerType"))
}
pub fn movie4k() -> bool {
    public().b("movie4kEnabled")
}
pub fn series4k() -> bool {
    public().b("series4kEnabled")
}
pub fn partial_requests() -> bool {
    public().bo("partialRequestsEnabled", true)
}
pub fn special_episodes() -> bool {
    public().b("enableSpecialEpisodes")
}
pub fn streaming_region() -> String {
    me().o("settings").s("streamingRegion").or_else(|| public().s("streamingRegion")).unwrap_or_else(|| "US".into())
}

/// A TMDB poster/backdrop/profile path → address, through Seerr's image cache when that's on.
pub fn tmdb(path: Option<&str>, size: &str) -> Option<String> {
    let p = path.filter(|p| !p.trim().is_empty())?;
    if p.starts_with("http") {
        return Some(p.to_string());
    }
    Some(if public().b("cacheImages") { api::api().abs(&format!("/imageproxy/tmdb/t/p/{size}{p}")) } else { format!("https://image.tmdb.org/t/p/{size}{p}") })
}

/// A user's picture: on the Seerr server always; from Gravatar or Plex only when turned on.
pub fn avatar(raw: Option<&str>) -> Option<String> {
    let r = raw.filter(|r| !r.trim().is_empty())?;
    if !r.starts_with("http") {
        return Some(api::api().abs(r));
    }
    (api::api().same_server(r) || prefs::load().external_avatars).then(|| r.to_string())
}
