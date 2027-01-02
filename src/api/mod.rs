// SPDX-License-Identifier: GPL-3.0-only
//! A thin client for Seerr's /api/v1 (SeerrApi.kt). Answers stay JSON values, so the app keeps
//! working when Seerr adds fields. Sign-in is Seerr's own session cookie (connect.sid), the same
//! one the web UI uses. The cookie only ever goes to the person's own server, never across a
//! redirect, and plain http is only used after the person confirmed it's unencrypted.

pub mod libraries;
pub mod sent_on;
pub mod dial;
pub mod json;
pub mod models;
pub mod tls;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use anyhow::{Result, anyhow};
use reqwest::Method;
use serde_json::Value;

pub use json::J;

pub const USER_AGENT: &str = concat!("SeerrCtrl/", env!("CARGO_PKG_VERSION"), " (Linux)");
const COOKIE: &str = "connect.sid";

/// An error the server answered with, in words a person understands.
#[derive(Debug)]
pub struct ApiError {
    pub code: u16,
    pub message: String,
}
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ApiError {}

struct State {
    base: String,
    cookie: String,
    pin: String,
    http_ok: bool,
    /// While setting up, the cookie stays in memory until sign-in worked.
    persist: bool,
    /// For what is read, and for changes ([sent_on]).
    client: Option<(String, reqwest::Client, reqwest::Client)>,
}

pub struct Api {
    st: RwLock<State>,
    /// The server rejected the session: the UI sends the person to sign in again.
    pub session_expired: AtomicBool,
    /// The server's certificate no longer matches the trusted one: the UI offers to trust it again.
    pub cert_changed: Arc<AtomicBool>,
    /// Bumped whenever the cookie changes, so it's saved.
    cookie_gen: AtomicU64,
}

static API: OnceLock<Api> = OnceLock::new();

pub fn api() -> &'static Api {
    API.get_or_init(|| Api {
        st: RwLock::new(State { base: String::new(), cookie: String::new(), pin: String::new(), http_ok: false, persist: true, client: None }),
        session_expired: AtomicBool::new(false),
        cert_changed: Arc::new(AtomicBool::new(false)),
        cookie_gen: AtomicU64::new(0),
    })
}

/// Third-party hosts (TMDB images, plex.tv, Gravatar, ntfy): normal checks, no cookie, https only.
pub fn other_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            // (No Referer: after a redirect it would give the full address here to the other server.)
            .referer(false)
            .user_agent(USER_AGENT)
            .https_only(true)
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("http client")
    })
}

pub fn has_scheme(input: &str) -> bool {
    let s = input.trim().to_lowercase();
    s.starts_with("http://") || s.starts_with("https://")
}

/// Adds https:// when no scheme was typed. Falling back to http is up to the caller, and only
/// after the person confirms it.
pub fn normalize(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return String::new();
    }
    if has_scheme(s) { s.to_string() } else { format!("https://{s}") }
}

pub fn to_http(base: &str) -> String {
    format!("http://{}", base.split_once("://").map(|x| x.1).unwrap_or(base))
}

/// scheme, host and port of an address.
fn origin(u: &str) -> Option<(String, String, u16)> {
    let p = url::Url::parse(u).ok()?;
    Some((p.scheme().to_string(), p.host_str()?.to_lowercase(), p.port_or_known_default()?))
}

impl Api {
    #[cfg(test)]
    fn for_test(base: &str) -> Api {
        Api {
            st: RwLock::new(State { base: base.into(), cookie: String::new(), pin: String::new(), http_ok: true, persist: false, client: None }),
            session_expired: AtomicBool::new(false),
            cert_changed: Arc::new(AtomicBool::new(false)),
            cookie_gen: AtomicU64::new(0),
        }
    }

    pub fn base(&self) -> String {
        self.st.read().unwrap().base.clone()
    }
    pub fn is_http(&self) -> bool {
        self.base().starts_with("http://")
    }
    pub fn pinned(&self) -> String {
        self.st.read().unwrap().pin.clone()
    }
    pub fn cookie(&self) -> String {
        self.st.read().unwrap().cookie.clone()
    }
    pub fn has_cookie(&self) -> bool {
        !self.st.read().unwrap().cookie.is_empty()
    }

    /// Exact scheme + host + port match with the configured server.
    pub fn same_server(&self, url: &str) -> bool {
        match (origin(url), origin(&self.base())) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    /// The saved server and session (after sign-in, log out, unlocking or start).
    pub fn reload(&self, base: &str, cookie: &str, pin: &str, http_ok: bool) {
        let mut s = self.st.write().unwrap();
        s.base = base.trim_end_matches('/').to_string();
        s.cookie = cookie.to_string();
        s.pin = pin.to_string();
        s.http_ok = http_ok;
        s.persist = true;
        s.client = None;
        self.session_expired.store(false, Ordering::SeqCst);
        self.cert_changed.store(false, Ordering::SeqCst);
    }

    /// The app locked with a sealed sign-in: forget the cookie until it's unlocked again.
    pub fn lock_down(&self) {
        let mut s = self.st.write().unwrap();
        s.cookie.clear();
        s.client = None;
    }

    /// Points the client at a server that isn't saved yet (setup screen).
    pub fn use_candidate(&self, base: &str, pin: &str, allow_http: bool) {
        let mut s = self.st.write().unwrap();
        s.base = base.trim_end_matches('/').to_string();
        s.pin = pin.to_string();
        s.http_ok = allow_http;
        s.cookie.clear();
        s.persist = false;
        s.client = None;
    }

    /// The candidate's settings, to save after sign-in: (base, pin, http_ok, cookie).
    pub fn candidate(&self) -> (String, String, bool, String) {
        let s = self.st.read().unwrap();
        (s.base.clone(), s.pin.clone(), s.http_ok, s.cookie.clone())
    }

    pub fn commit_candidate(&self) {
        self.st.write().unwrap().persist = true;
        self.session_expired.store(false, Ordering::SeqCst);
    }

    pub fn set_pin(&self, pin: &str) {
        let mut s = self.st.write().unwrap();
        s.pin = pin.to_string();
        s.client = None;
        self.cert_changed.store(false, Ordering::SeqCst);
    }

    pub fn set_http_ok(&self) {
        self.st.write().unwrap().http_ok = true;
    }

    pub fn abs(&self, path: &str) -> String {
        if path.starts_with("http") {
            path.to_string()
        } else if path.starts_with('/') {
            format!("{}{}", self.base(), path)
        } else {
            format!("{}/{}", self.base(), path)
        }
    }

    fn client(&self, changes: bool) -> Result<reqwest::Client> {
        {
            let s = self.st.read().unwrap();
            let key = format!("{}|{}", s.base, s.pin);
            if let Some((k, read, change)) = &s.client {
                if *k == key {
                    return Ok(if changes { change.clone() } else { read.clone() });
                }
            }
        }
        let mut s = self.st.write().unwrap();
        let key = format!("{}|{}", s.base, s.pin);
        let build = |changes: bool| -> Result<reqwest::Client> {
            let base_origin = origin(&s.base);
            let mut b = reqwest::Client::builder()
                .referer(false)
                .user_agent(USER_AGENT)
                .connect_timeout(std::time::Duration::from_secs(15))
                .timeout(std::time::Duration::from_secs(45))
                // Requests always start at the person's server: never follow one somewhere else, where
                // a 307/308 would re-send sign-in passwords or settings with API keys.
                .redirect(reqwest::redirect::Policy::custom(move |a| {
                    let host = a.url().host_str().unwrap_or_default().to_string();
                    if origin(a.url().as_str()) == base_origin {
                        match sent_on::refuse(&a).filter(|_| changes) {
                            Some(e) => a.error(e),
                            None => a.follow(),
                        }
                    } else { a.error(anyhow!(crate::i18n::f("Your server redirected this request to {a0}. SeerrCtrl won't send it to another server.", &[("a0", &host as &dyn std::fmt::Display)]))) }
                }));
            if s.base.starts_with("https://") {
                b = b.use_preconfigured_tls(tls::client_config(&s.pin, self.cert_changed.clone()));
            }
            Ok(b.build()?)
        };
        let (read, change) = (build(false)?, build(true)?);
        s.client = Some((key, read.clone(), change.clone()));
        Ok(if changes { change } else { read })
    }

    /// A request to the person's server with the session cookie.
    pub async fn call(&self, method: Method, path: &str, query: &[(&str, String)], body: Option<&Value>) -> Result<Value> {
        let (base, cookie, http_ok, persist) = {
            let s = self.st.read().unwrap();
            (s.base.clone(), s.cookie.clone(), s.http_ok, s.persist)
        };
        if base.is_empty() {
            return Err(ApiError { code: 0, message: crate::i18n::t("Not signed in").into() }.into());
        }
        if base.starts_with("http://") && !http_ok {
            let host = origin(&base).map(|o| o.1).unwrap_or_default();
            return Err(anyhow!(crate::i18n::f("Refusing an unencrypted connection to {a0}", &[("a0", &host as &dyn std::fmt::Display)])));
        }
        let mut url = url::Url::parse(&format!("{base}/api/v1{path}"))?;
        {
            let mut qp = url.query_pairs_mut();
            for (k, v) in query {
                if !v.is_empty() {
                    qp.append_pair(k, v);
                }
            }
        }
        if url.query() == Some("") {
            url.set_query(None);
        }
        let mut r = self.client(method != Method::GET)?.request(method.clone(), url).header("Accept", "application/json");
        if !cookie.is_empty() {
            r = r.header("Cookie", format!("{COOKIE}={cookie}"));
        }
        if let Some(b) = body {
            r = r.json(b);
        } else if method != Method::GET && method != Method::DELETE {
            r = r.json(&serde_json::json!({}));
        }
        let resp = r.send().await.map_err(|e| anyhow!(sent_on::message(&e).unwrap_or_else(|| root_cause(&e))))?;
        let status = resp.status().as_u16();
        // A new session cookie (sign-in, or a rolled session).
        for sc in resp.headers().get_all("set-cookie") {
            if let Ok(sc) = sc.to_str() {
                if let Some(rest) = sc.strip_prefix(&format!("{COOKIE}=")) {
                    let v = rest.split(';').next().unwrap_or("").to_string();
                    if !v.is_empty() && v != cookie {
                        self.st.write().unwrap().cookie = v.clone();
                        if persist {
                            self.cookie_gen.fetch_add(1, Ordering::SeqCst);
                            crate::data::session::save_cookie(v).await;
                        }
                    }
                }
            }
        }
        let text = resp.text().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            if persist && !cookie.is_empty() && no_access(status, &text) && self.cookie() == cookie {
                if path == "/auth/me" {
                    crate::refused::remember(SIGN_IN, &crate::data::session::server().mark());
                    self.session_expired.store(true, Ordering::SeqCst);
                    poke_window();
                } else {
                    ask_who_i_am();
                }
            }
            return Err(ApiError { code: status, message: error_message(status, &text) }.into());
        }
        // ("Reset" of the sliders is a GET too, and answers with nothing.)
        answer(&text, method == Method::GET && path != "/settings/discover/reset").ok_or_else(|| unread(status))
    }

    /// Bytes of an image on the person's own server (Seerr's image cache, avatars), with the cookie.
    pub async fn image_bytes(&self, url: &str) -> Result<Vec<u8>> {
        if self.same_server(url) {
            if url.starts_with("http://") && !self.st.read().unwrap().http_ok {
                anyhow::bail!("http not confirmed");
            }
            let cookie = self.cookie();
            let mut r = self.client(false)?.get(url);
            if !cookie.is_empty() {
                r = r.header("Cookie", format!("{COOKIE}={cookie}"));
            }
            let resp = r.send().await?.error_for_status()?;
            return Ok(resp.bytes().await?.to_vec());
        }
        let resp = other_client().get(url).send().await?.error_for_status()?;
        Ok(resp.bytes().await?.to_vec())
    }
}

/// Why a request failed, in plain words (never the system's own text).
pub fn root_cause(e: &dyn std::error::Error) -> String {
    crate::plain::error(e)
}

/// The saved session, in refused.rs.
pub const SIGN_IN: &str = "seerr";

/// The JSON in a good answer. What was asked for (`read`) must be in it: an empty answer or a page of something else in
/// between isn't "no permissions" or "no settings", which would then be saved like that. A change may answer with nothing.
fn answer(text: &str, read: bool) -> Option<Value> {
    let t = text.trim();
    match serde_json::from_str(t) {
        Ok(Value::Null) | Err(_) if read => None,
        Ok(v) => Some(v),
        Err(_) if t.is_empty() => Some(Value::Null),
        Err(_) => Some(Value::String(t.to_string())),
    }
}

/// Seerr said yes, but what was asked for isn't in the answer.
pub fn unread(code: u16) -> anyhow::Error {
    ApiError { code, message: crate::i18n::t("The server's answer couldn't be read").into() }.into()
}

/// Seerr's own "no access": 403 with its JSON. It says that to everything that needs a sign-in once the session is over
/// (never 401), and to what this user may not do. "Who am I" is open to every user: there it means the session. A proxy's
/// or the Wi-Fi's page never counts. (The same in Overseerr 1.26 and 1.33, Jellyseerr 1.9 and 2.7, and Seerr.)
fn no_access(status: u16, text: &str) -> bool {
    status == 403 && serde_json::from_str::<Value>(text).is_ok_and(|j| j["status"] == 403 && j["error"].is_string())
}

/// After a "no access": is it the session? At most once in ten minutes, for a user may simply not be allowed to.
fn ask_who_i_am() {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed().as_secs() < 600) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    crate::rt::rt().spawn(async {
        let _ = get("/auth/me", &[]).await;
    });
}

fn error_message(code: u16, text: &str) -> String {
    use crate::i18n::t;
    let msg = serde_json::from_str::<Value>(text).ok().and_then(|j| j.s("message").or_else(|| j.s("error")));
    let friendly = msg.map(|m| match m.as_str() {
        "INVALID_CREDENTIALS" => t("Wrong username or password").to_string(),
        "INVALID_AUTH_TOKEN" => t("The sign-in token was rejected").into(),
        "INVALID_EMAIL" => t("That email address isn't valid").into(),
        "INVALID_URL" => t("The media server address is invalid").into(),
        "NOT_ADMIN" => t("Only an admin can do that").into(),
        "NO_ADMIN_USER" => t("This server has no admin user yet").into(),
        "CONNECTION_ERROR" => t("Seerr couldn't reach the media server").into(),
        "UNAUTHORIZED" | "Unauthorized" => t("You don't have access to this server").into(),
        "UNKNOWN" => t("Something went wrong on the server").into(),
        "SYNC_ERROR_GROUPED_FOLDERS" => t("Library sync failed: grouped folders aren't supported").into(),
        "SYNC_ERROR_NO_LIBRARIES" => t("Library sync found no libraries").into(),
        _ => m,
    });
    friendly.unwrap_or_else(|| match code {
        // (Seerr itself says 403, never 401.)
        401 => t("Something else answered instead of Seerr. Is a proxy or this Wi-Fi asking you to sign in?").into(),
        403 => t("You don't have permission to do that").into(),
        404 => t("Not found").into(),
        _ => crate::i18n::f("Server answered HTTP {a0}", &[("a0", &code as &dyn std::fmt::Display)]),
    })
}

/// True when a failure is about the certificate (untrusted, wrong name, changed), not reaching the server.
pub fn is_cert_error(e: &anyhow::Error) -> bool {
    let s = format!("{e:#}").to_lowercase();
    s.contains("certificate") || s.contains("unknownissuer") || s.contains("invalid peer") || s.contains("notvalidforname") || s.contains("trust anchor")
}

/// True when https didn't work because nothing answered over TLS (a plain http server), not a name problem.
pub fn is_no_https(e: &anyhow::Error) -> bool {
    let s = format!("{e:#}").to_lowercase();
    !is_cert_error(e) && !s.contains("dns") && !s.contains("failed to lookup") && e.downcast_ref::<ApiError>().is_none()
}

pub fn code_of(e: &anyhow::Error) -> u16 {
    e.downcast_ref::<ApiError>().map(|a| a.code).unwrap_or(0)
}

// ---------- short forms ----------

pub async fn get(path: &str, query: &[(&str, String)]) -> Result<Value> {
    api().call(Method::GET, path, query, None).await
}
pub async fn post(path: &str, body: Value) -> Result<Value> {
    api().call(Method::POST, path, &[], Some(&body)).await
}
pub async fn post0(path: &str) -> Result<Value> {
    api().call(Method::POST, path, &[], None).await
}
pub async fn put(path: &str, body: Value) -> Result<Value> {
    api().call(Method::PUT, path, &[], Some(&body)).await
}
pub async fn delete(path: &str, query: &[(&str, String)]) -> Result<Value> {
    api().call(Method::DELETE, path, query, None).await
}

/// Query pairs from anything printable; empty values are left out.
#[macro_export]
macro_rules! q {
    ($($k:expr => $v:expr),* $(,)?) => { vec![$(($k, $v.to_string())),*] };
}

/// Raw request to plex.tv during Plex sign-in: https only, also across redirects.
pub async fn external(method: Method, url: &str, headers: &[(&str, String)]) -> Result<Value> {
    if !url.starts_with("https://") {
        anyhow::bail!(crate::i18n::t("Plex sign-in needs https"));
    }
    let mut r = other_client().request(method.clone(), url).header("Accept", "application/json");
    for (k, v) in headers {
        r = r.header(*k, v);
    }
    if method == Method::POST {
        r = r.header("Content-Type", "application/x-www-form-urlencoded").body("");
    }
    let resp = r.send().await?;
    let code = resp.status().as_u16();
    if !(200..300).contains(&code) {
        anyhow::bail!(crate::i18n::f("Plex answered HTTP {a0}", &[("a0", &code as &dyn std::fmt::Display)]));
    }
    Ok(resp.json().await.unwrap_or(Value::Null))
}

/// The session ended or the certificate changed: the window looks at it on the main loop (instead of
/// asking every second).
pub fn poke_window() {
    gtk::glib::MainContext::default().invoke(|| {
        if let Some(w) = crate::ui::window::Window::current() {
            w.watch();
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_answer_without_what_was_asked_for_is_not_nothing() {
        use super::answer;
        for bad in ["", "  ", "null", "<html></html>", "{\"a\":"] {
            assert!(answer(bad, true).is_none(), "{bad}");
            assert!(answer(bad, false).is_some(), "{bad}");
        }
        assert_eq!(answer("{\"permissions\": 32}", true).unwrap()["permissions"], 32);
        assert_eq!(answer("[]", true).unwrap(), serde_json::json!([]));
    }

    #[test]
    fn system_errors_are_said_in_words() {
        assert_eq!(crate::plain::cause("Network is unreachable (os error 101)"), "No network connection");
        assert_eq!(crate::plain::cause("Connection refused (os error 111)"), "The server refused the connection");
        assert_eq!(crate::plain::cause("Operation timed out (os error 110)"), "The server didn't answer");
        assert_eq!(crate::plain::cause("No route to host (os error 113)"), "The server didn't answer");
        // Any other reason keeps its words and loses the number.
        assert_eq!(crate::plain::cause("Connection reset by peer (os error 104)"), "The connection was interrupted");
        assert_eq!(crate::plain::cause("certificate has expired"), "certificate has expired");
    }
}

#[cfg(test)]
mod redirect_tests {
    use super::*;

    async fn send(base: &str, m: Method) -> std::result::Result<(), String> {
        let a = Api::for_test(base);
        a.call(m, "/old", &[], None).await.map(|_| ()).map_err(|e| e.to_string())
    }

    #[tokio::test]
    async fn a_change_that_would_go_on_as_a_get_isnt_done() {
        use reqwest::Method;
        for status in [301, 302, 303] {
            for m in [Method::DELETE, Method::POST, Method::PUT, Method::PATCH] {
                let (base, seen) = sent_on::server(status, "/new", "{}");
                let e = send(&base, m.clone()).await.unwrap_err();
                assert!(e.contains("(127.0.0.1), so it wasn't carried out"), "{status} {m}: {e}");
                // Sent once, and nothing went on.
                let seen = seen.lock().unwrap();
                assert!(seen.len() == 1 && seen[0].ends_with("/old"), "{seen:?}");
            }
        }
        // With 307 and 308 the change itself goes on, and what is only read may always go on.
        for (status, m) in [(307, Method::DELETE), (308, Method::POST), (302, Method::GET)] {
            let (base, seen) = sent_on::server(status, "/new", "{}");
            send(&base, m.clone()).await.unwrap();
            let seen = seen.lock().unwrap();
            assert!(seen.len() == 2 && seen[1] == format!("{m} /new"), "{seen:?}");
        }
        // To another server never, whatever the status.
        for status in [301, 302, 303, 307, 308] {
            let (other, there) = sent_on::server(200, "", "{}");
            let (base, seen) = sent_on::server(status, &format!("{other}/new"), "{}");
            assert!(send(&base, Method::POST).await.is_err());
            assert!(seen.lock().unwrap().len() == 1 && there.lock().unwrap().is_empty());
        }
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn only_seerrs_own_answer_is_about_the_session() {
        let own = r#"{"status":403,"error":"You do not have permission to access this endpoint"}"#;
        assert!(no_access(403, own));
        for (status, text) in [(401, own), (401, "<html>Sign in</html>"), (403, "<html>Sign in</html>"), (403, "{}"), (403, ""), (403, r#"{"error":"access_denied"}"#), (500, r#"{"status":500,"error":"Please sign in."}"#)] {
            assert!(!no_access(status, text), "{status} {text}");
        }
    }
}
