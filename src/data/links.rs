// SPDX-License-Identifier: GPL-3.0-only
//! A title named by a link someone hands to SeerrCtrl (SharedLink.kt): a themoviedb.org page, which
//! carries the TMDB id Seerr uses, or an imdb.com page, whose id Seerr looks up ("imdb:tt…").

use serde_json::Value;

use crate::api::J;

#[derive(Debug, PartialEq, Eq)]
pub enum Shared {
    /// A page in SeerrCtrl: "movie/603", "tv/1399", "person/31" or "collection/2344".
    Tmdb(String),
    /// An IMDb id: tt… for a title, nm… for a person.
    Imdb(String),
}

fn find_after(lower: &str, host: &str) -> Vec<usize> {
    let mut out = vec![];
    let mut from = 0;
    while let Some(i) = lower[from..].find(host) {
        let at = from + i;
        // The host must start the text or follow a space, bracket, quote, "//", "www." or "m.".
        let before = &lower[..at];
        let ok = before.is_empty() || before.ends_with(['\n', ' ', '\t', '(', '<', '"', '\'', '/']) || before.ends_with("www.") || before.ends_with("m.");
        if ok {
            out.push(at + host.len());
        }
        from = at + host.len();
    }
    out
}

fn digits(s: &str) -> &str {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    &s[..end]
}

/// The first TMDB or IMDb link in `text`, or None.
pub fn parse(text: &str) -> Option<Shared> {
    let t: String = text.chars().take(4000).collect();
    let lower = t.to_lowercase();
    let mut best: Option<(usize, Shared)> = None;
    for pos in find_after(&lower, "themoviedb.org/") {
        let rest = &lower[pos..];
        for kind in ["movie", "tv", "person", "collection"] {
            if let Some(r) = rest.strip_prefix(&format!("{kind}/")) {
                let d = digits(r);
                let next = r[d.len()..].chars().next();
                if !d.is_empty() && d.len() <= 9 && next != Some('.') {
                    if let Ok(id) = d.parse::<u64>() {
                        if id > 0 && best.as_ref().map(|b| pos < b.0).unwrap_or(true) {
                            best = Some((pos, Shared::Tmdb(format!("{kind}/{id}"))));
                        }
                    }
                }
            }
        }
    }
    for pos in find_after(&lower, "imdb.com/") {
        let mut rest = &lower[pos..];
        // An optional language part: /de/, /fr-ca/
        if let Some(slash) = rest.find('/') {
            let lang = &rest[..slash];
            if (lang.len() == 2 || (lang.len() == 5 && lang.as_bytes()[2] == b'-')) && lang.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                rest = &rest[slash + 1..];
            }
        }
        for (prefix, id_prefix) in [("title/", "tt"), ("name/", "nm")] {
            if let Some(r) = rest.strip_prefix(prefix).and_then(|r| r.strip_prefix(id_prefix)) {
                let d = digits(r);
                if (5..=10).contains(&d.len()) && best.as_ref().map(|b| pos < b.0).unwrap_or(true) {
                    best = Some((pos, Shared::Imdb(format!("{id_prefix}{d}"))));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// The page for the first usable result of Seerr's search for "imdb:<id>".
pub fn route_from_search(results: &[Value]) -> Option<String> {
    results.iter().find_map(|r| {
        let id = r.io("id").filter(|i| *i > 0)?;
        match r.s("mediaType").as_deref() {
            Some("movie") => Some(format!("movie/{id}")),
            Some("tv") => Some(format!("tv/{id}")),
            Some("person") => Some(format!("person/{id}")),
            _ => None,
        }
    })
}

/// seerrctrl://movie/{tmdbId} and seerrctrl://tv/{tmdbId} (from the other Ctrl apps), plus the
/// pages the desktop actions open.
pub fn app_link(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("seerrctrl://")?;
    let rest = rest.trim_end_matches('/');
    match rest {
        "requests" | "search" | "calendar" => return Some(rest.to_string()),
        _ => {}
    }
    let (kind, id) = rest.split_once('/')?;
    let id: u64 = id.parse().ok()?;
    ((kind == "movie" || kind == "tv") && id > 0).then(|| format!("{kind}/{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links() {
        assert_eq!(parse("Look https://www.themoviedb.org/movie/603-the-matrix"), Some(Shared::Tmdb("movie/603".into())));
        assert_eq!(parse("https://m.imdb.com/title/tt0133093/"), Some(Shared::Imdb("tt0133093".into())));
        assert_eq!(parse("imdb.com/de/name/nm0000206"), Some(Shared::Imdb("nm0000206".into())));
        assert_eq!(parse("nothing here"), None);
        assert_eq!(app_link("seerrctrl://tv/1399"), Some("tv/1399".into()));
        assert_eq!(app_link("seerrctrl://person/1"), None);
    }
}
