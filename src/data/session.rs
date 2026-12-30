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
    /// A random number of this sign-in, new with each: what refused.rs knows it by (the session is only in the keyring).
    pub login_id: String,
    /// The keyring had this sign-in, and nobody logged out: when it has none any more, the sign-in page says so.
    pub kept: bool,
}

impl Server {
    /// (Sign-ins from before 1.0.23 have no number.)
    pub fn mark(&self) -> String {
        format!("sign-in {}", self.login_id)
    }
}

pub fn path() -> std::path::PathBuf {
    prefs::config_dir().join("server.json")
}

pub fn server() -> Server {
    crate::intact::load(&path())
}

/// False: it couldn't be saved.
pub fn save_server(s: &Server) -> bool {
    prefs::write_json(&path(), s)
}

pub fn plex_client_id() -> String {
    let mut s = server();
    if s.plex_client_id.is_empty() {
        let b: Vec<u8> = (0..16).map(|_| rand_byte()).collect();
        s.plex_client_id = format!("{}-{}-{}-{}-{}", hex::encode(&b[0..4]), hex::encode(&b[4..6]), hex::encode(&b[6..8]), hex::encode(&b[8..10]), hex::encode(&b[10..16]));
        let _ = save_server(&s);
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

/// There is a saved sign-in, but the lock's key doesn't open it: only a new one helps.
static DAMAGED: AtomicBool = AtomicBool::new(false);

pub fn damaged() -> bool {
    DAMAGED.load(Ordering::SeqCst)
}

/// The sign-in should be sealed with the app lock: the lock is on and nothing needs it in the
/// background (notifications off).
pub fn seal_wanted() -> bool {
    lock::enabled() && !prefs::load().notify_enabled
}

/// The keyring hasn't said (yet) whether there's a saved sign-in: never shown as signed out.
static SILENT: AtomicBool = AtomicBool::new(false);
static AGAIN: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// One read or change of the saved sign-in at a time.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn silent() -> bool {
    SILENT.load(Ordering::SeqCst)
}

/// "Try again", or SeerrCtrl came back in front.
pub fn try_now() {
    if silent() {
        super::guard::ask_again();
        AGAIN.notify_one();
    }
}

/// The pause before the keyring is asked again; [try_now] ends it.
pub async fn pause(secs: u64) {
    let _ = tokio::time::timeout(std::time::Duration::from_secs(secs), AGAIN.notified()).await;
}

/// Exists while the keyring still has a sign-in that was logged out (it didn't answer then). That one
/// is never used again.
fn stale() -> std::path::PathBuf {
    prefs::config_dir().join("sign-in-stale")
}

/// What the keyring has ("" when it has none). Err: it didn't answer.
async fn stored() -> Result<String, ()> {
    Ok(keyring::read("session").await?.and_then(|b| String::from_utf8(b).ok()).unwrap_or_default())
}

/// Reads the saved state at start, and again after unlocking. False: the keyring didn't answer, so
/// whether you're signed in isn't known ([silent]); what the client has stays.
pub async fn load() -> bool {
    let _one = ONE.lock().await;
    let s = server();
    let raw = if stale().exists() {
        if keyring::delete("session").await {
            let _ = std::fs::remove_file(stale());
        }
        String::new()
    } else {
        match stored().await {
            Ok(raw) => raw,
            Err(()) => {
                SILENT.store(!s.base_url.is_empty(), Ordering::SeqCst);
                CONFIGURED.store(!s.base_url.is_empty(), Ordering::SeqCst);
                return s.base_url.is_empty();
            }
        }
    };
    SILENT.store(false, Ordering::SeqCst);
    SEALED.store(lock::is_sealed(&raw), Ordering::SeqCst);
    let (at, was_open) = (lock::locks(), lock::is_open());
    let cookie = if lock::is_sealed(&raw) { lock::open(&raw) } else { Some(raw.clone()) };
    // (Locked meanwhile: then it's only not to be read now.)
    let gone = raw.is_empty() && s.kept;
    let damaged = !s.base_url.is_empty() && (gone || cookie.is_none() && was_open && lock::is_open() && lock::locks() == at);
    if !raw.is_empty() {
        note_kept(true);
    }
    DAMAGED.store(damaged, Ordering::SeqCst);
    CONFIGURED.store(!s.base_url.is_empty() && !raw.is_empty() && !damaged, Ordering::SeqCst);
    let cookie = cookie.unwrap_or_default();
    api::api().reload(&s.base_url, &cookie, &s.pinned_cert, s.http_ack);
    true
}

/// Whether the keyring keeps a sign-in for the server ([Server::kept]).
fn note_kept(on: bool) {
    let mut s = server();
    if s.kept != on && !s.base_url.is_empty() {
        s.kept = on;
        // (Not saved: then the sign-in page only doesn't say why.)
        let _ = save_server(&s);
    }
}

/// Writes [v], sealed or not. False: not saved; what was there stays.
async fn store(v: &str, seal: bool) -> bool {
    let stored = if seal {
        let Some(s) = lock::seal(v) else { return false };
        s
    } else {
        v.to_string()
    };
    let ok = keyring::set("session", "SeerrCtrl sign-in", stored.as_bytes()).await;
    if ok {
        SEALED.store(seal, Ordering::SeqCst);
        let _ = std::fs::remove_file(stale());
        note_kept(true);
    }
    ok
}

/// Saves a (new) session cookie: sealed when wanted, and never unprotected while locked. When the
/// keyring doesn't take it, again a few times, as long as it's still the cookie in use.
pub async fn save_cookie(v: String) {
    if v.is_empty() {
        return;
    }
    async fn once(v: &str) -> bool {
        let _one = ONE.lock().await;
        api::api().cookie() != v || store(v, seal_wanted()).await
    }
    if !once(&v).await {
        tokio::spawn(async move {
            for wait in [5, 30, 120, 600] {
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                if once(&v).await {
                    break;
                }
            }
        });
    }
}

/// Seals or unseals the saved cookie. False: the keyring didn't answer, or it can't be opened now.
async fn rewrite(seal: bool) -> bool {
    if stale().exists() {
        return true;
    }
    let Ok(raw) = stored().await else { return false };
    if raw.is_empty() || lock::is_sealed(&raw) == seal {
        return true;
    }
    let plain = if lock::is_sealed(&raw) {
        match lock::open(&raw) {
            Some(p) => p,
            // Sealed by a lock that is gone: nothing opens it any more.
            None => return lock::is_open(),
        }
    } else {
        raw
    };
    store(&plain, seal).await && stored().await.is_ok_and(|r| lock::is_sealed(&r) == seal && !r.is_empty())
}

/// Seals or unseals the saved cookie to match [seal_wanted] (needs the app unlocked if sealed now).
/// False: not now; the next unlock does it.
pub async fn reseal() -> bool {
    let _one = ONE.lock().await;
    rewrite(seal_wanted()).await
}

/// Turning the app lock off (while unlocked): the sign-in goes back to keyring-only protection, then
/// the lock's key goes. False: the keyring didn't answer and the lock is still on.
/// Asked for when the app had been locked `at` times: when the lock came on meanwhile, it stays on.
pub async fn disable_lock(at: u32) -> bool {
    let _one = ONE.lock().await;
    if lock::locks() != at || !rewrite(false).await {
        return false;
    }
    if !lock::disable_since(at).await {
        let _ = rewrite(seal_wanted()).await;
        return false;
    }
    true
}

/// Saves the server the setup screen just signed in to. False: it can't be saved, so nothing changed (a
/// sign-in without its server would later go to the one from before).
#[must_use]
pub async fn commit_candidate() -> bool {
    let (base, pin, http_ok, cookie) = api::api().candidate();
    let mut s = server();
    s.base_url = base;
    s.pinned_cert = pin.clone();
    s.allow_insecure = !pin.is_empty();
    s.http_ack = http_ok;
    s.login_id = gtk::glib::uuid_string_random().to_string();
    // Until the new one is saved, what the keyring has is an earlier sign-in.
    if super::guard::write_private(&stale(), b"1").is_err() {
        return false;
    }
    if !save_server(&s) {
        let _ = std::fs::remove_file(stale());
        return false;
    }
    api::api().commit_candidate();
    crate::refused::forget(api::SIGN_IN);
    DAMAGED.store(false, Ordering::SeqCst);
    SILENT.store(false, Ordering::SeqCst);
    CONFIGURED.store(true, Ordering::SeqCst);
    super::guard::ask_again();
    save_cookie(cookie).await;
    true
}

/// Trusts `fingerprint` for the saved server from now on.
pub fn pin_saved_server(fingerprint: &str) {
    let mut s = server();
    s.pinned_cert = fingerprint.to_string();
    s.allow_insecure = true;
    // (Not saved: asked again at the next start.)
    let _ = save_server(&s);
    api::api().set_pin(fingerprint);
}

pub fn acknowledge_http() {
    let mut s = server();
    s.http_ack = true;
    // (Not saved: asked again at the next start.)
    let _ = save_server(&s);
    api::api().set_http_ok();
}

/// Logging out, first: from now on the saved sign-in is never used again, also not after a restart. False:
/// that couldn't be written down and the keyring didn't let go of it either, so nobody is logged out.
#[must_use]
pub async fn let_go() -> bool {
    let _one = ONE.lock().await;
    super::guard::write_private(&stale(), b"1").is_ok() || keyring::delete("session").await
}

/// Forgets the session here (the server is kept, for signing in again).
pub async fn clear_session() {
    let _one = ONE.lock().await;
    // Noted first: one the keyring doesn't let go of now is never used again.
    let _ = super::guard::write_private(&stale(), b"1");
    note_kept(false);
    if keyring::delete("session").await {
        let _ = std::fs::remove_file(stale());
    }
    SILENT.store(false, Ordering::SeqCst);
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

#[cfg(test)]
mod tests {
    use super::super::keyring::fake::with;
    use super::*;

    fn item(kind: &str) -> String {
        with(|k| k.items.get(kind).cloned()).map(|v| String::from_utf8(v).unwrap()).unwrap_or_default()
    }

    /// What can't be saved or read never costs or mixes up a sign-in.
    #[tokio::test]
    async fn what_cannot_be_saved_changes_nothing() {
        with(|k| *k = Default::default());
        let _ = std::fs::remove_dir_all(path());
        let _ = std::fs::remove_file(path());
        assert!(save_server(&Server { base_url: "https://seerr.example.org".into(), ..Default::default() }));
        with(|k| k.items.insert("session".into(), b"cookie-1".to_vec()));
        assert!(load().await && configured() && !cookie_sealed());
        // The new server can't be written: the sign-in stays the old server's.
        std::fs::remove_file(path()).unwrap();
        std::fs::create_dir_all(path().join("in-the-way")).unwrap();
        assert!(!commit_candidate().await);
        assert_eq!(item("session"), "cookie-1");
        assert!(!stale().exists());
        std::fs::remove_dir_all(path()).unwrap();
        assert!(crate::intact::forget(&prefs::config_dir()));
        // Logging out while neither the disk nor the keyring takes it: nobody is logged out.
        std::fs::create_dir_all(stale().join("in-the-way")).unwrap();
        with(|k| k.silent = true);
        assert!(!let_go().await);
        std::fs::remove_dir_all(stale()).unwrap();
        // Written down: the saved sign-in isn't used again, though the keyring still has it.
        assert!(let_go().await);
        clear_session().await;
        with(|k| k.silent = false);
        assert_eq!(item("session"), "cookie-1");
        assert!(load().await && !configured() && !damaged());
        assert_eq!(item("session"), "");
        // A sign-in that went from the keyring without logging out isn't the same as none.
        assert!(save_server(&Server { base_url: "https://seerr.example.org".into(), ..Default::default() }));
        with(|k| k.items.insert("session".into(), b"cookie-2".to_vec()));
        assert!(load().await && configured() && server().kept);
        with(|k| k.items.remove("session"));
        assert!(load().await && !configured() && damaged());
        clear_session().await;
        assert!(load().await && !damaged() && !server().kept);
        // A damaged file: what can still be read is used, and the file as it was is kept.
        std::fs::write(path(), r#"{"base_url":"https://seerr.example.org","http_ack":"?"}"#).unwrap();
        assert_eq!((server().base_url.as_str(), server().http_ack), ("https://seerr.example.org", false));
        assert!(!crate::intact::complete(&path()));
        std::fs::remove_file(path()).unwrap();
        crate::intact::forget(&prefs::config_dir());
    }
}
