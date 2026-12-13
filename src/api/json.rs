// SPDX-License-Identifier: GPL-3.0-only
//! Small null-safe helpers over JSON (Json.kt), so screens read like `movie.s("title")`, and the
//! date, size and name formatting the screens share.

use gtk::glib;
use serde_json::Value;

static NULL: Value = Value::Null;
static EMPTY: Vec<Value> = Vec::new();

pub trait J {
    /// A non-empty string (numbers and booleans as text), or None.
    fn s(&self, k: &str) -> Option<String>;
    /// A whole number, 0 when missing.
    fn i(&self, k: &str) -> i64 {
        self.io(k).unwrap_or(0)
    }
    fn io(&self, k: &str) -> Option<i64>;
    fn d(&self, k: &str) -> Option<f64>;
    fn b(&self, k: &str) -> bool {
        self.bo(k, false)
    }
    fn bo(&self, k: &str, def: bool) -> bool;
    /// The object at `k`, or null.
    fn o(&self, k: &str) -> &Value;
    /// The array at `k`, or empty.
    fn a(&self, k: &str) -> &[Value];
    #[allow(dead_code)]
    fn has(&self, k: &str) -> bool;
}

impl J for Value {
    fn s(&self, k: &str) -> Option<String> {
        match self.get(k)? {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            Value::Bool(b) => Some(b.to_string()),
            _ => None,
        }
    }
    fn io(&self, k: &str) -> Option<i64> {
        match self.get(k)? {
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    fn d(&self, k: &str) -> Option<f64> {
        match self.get(k)? {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    fn bo(&self, k: &str, def: bool) -> bool {
        match self.get(k) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => s == "true",
            _ => def,
        }
    }
    fn o(&self, k: &str) -> &Value {
        match self.get(k) {
            Some(v @ Value::Object(_)) => v,
            _ => &NULL,
        }
    }
    fn a(&self, k: &str) -> &[Value] {
        match self.get(k) {
            Some(Value::Array(a)) => a,
            _ => &EMPTY,
        }
    }
    fn has(&self, k: &str) -> bool {
        self.get(k).map(|v| !v.is_null()).unwrap_or(false)
    }
}

/// The list in a JSON array value (or an empty one).
pub fn arr(v: &Value) -> &[Value] {
    match v {
        Value::Array(a) => a,
        _ => &EMPTY,
    }
}


fn local_date(raw: &str) -> Option<glib::DateTime> {
    if raw.len() <= 10 {
        let p: Vec<i32> = raw.split('-').filter_map(|x| x.parse().ok()).collect();
        if p.len() == 3 {
            return glib::DateTime::new(&glib::TimeZone::local(), p[0], p[1], p[2], 0, 0, 0.0).ok();
        }
        return None;
    }
    glib::DateTime::from_iso8601(raw, Some(&glib::TimeZone::utc())).ok().and_then(|d| d.to_local().ok())
}

pub fn parse_day(raw: Option<&str>) -> Option<glib::DateTime> {
    raw.filter(|r| !r.is_empty()).and_then(local_date)
}

/// "2024-05-01" or an ISO timestamp → "1 May 2024".
pub fn pretty_date(raw: Option<&str>) -> Option<String> {
    let raw = raw.filter(|r| !r.trim().is_empty())?;
    Some(local_date(raw).and_then(|d| d.format("%e %b %Y").ok()).map(|s| s.trim().to_string()).unwrap_or_else(|| raw.chars().take(10).collect()))
}

pub fn pretty_datetime(raw: Option<&str>) -> Option<String> {
    let raw = raw.filter(|r| !r.trim().is_empty())?;
    Some(local_date(raw).and_then(|d| d.format("%e %b %Y, %H:%M").ok()).map(|s| s.trim().to_string()).unwrap_or_else(|| raw.to_string()))
}

/// "3 h ago" style text for an ISO timestamp.
pub fn time_ago(raw: Option<&str>) -> Option<String> {
    let raw = raw.filter(|r| !r.trim().is_empty())?;
    let Ok(t) = glib::DateTime::from_iso8601(raw, Some(&glib::TimeZone::utc())) else { return Some(raw.to_string()) };
    let now = glib::DateTime::now_utc().ok()?;
    let s = now.difference(&t).as_seconds();
    use crate::i18n::{f, t as tr};
    Some(match s {
        s if s < 60 => tr("just now").to_string(),
        s if s < 3600 => f("{a0} min ago", &[("a0", &(s / 60) as &dyn std::fmt::Display)]),
        s if s < 86400 => f("{a0} h ago", &[("a0", &(s / 3600) as &dyn std::fmt::Display)]),
        s if s < 86400 * 30 => f("{a0} d ago", &[("a0", &(s / 86400) as &dyn std::fmt::Display)]),
        _ => pretty_date(Some(raw)).unwrap_or_default(),
    })
}

pub fn year(raw: Option<&str>) -> Option<String> {
    let r = raw?;
    let y: String = r.chars().take(4).collect();
    (y.len() == 4 && y.chars().all(|c| c.is_ascii_digit())).then_some(y)
}

pub fn human_bytes(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB", "PB"];
    let mut v = bytes as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", units[i])
}

/// A film's running time in short units: "1h 45m", "50m" ("1 u 45 min" etc. per language).
pub fn runtime(minutes: i64) -> Option<String> {
    if minutes <= 0 {
        return None;
    }
    let (h, m) = match crate::i18n::lang() {
        "nl" => ("u", "min"),
        "fr" => ("h", "min"),
        "de" => ("Std.", "Min."),
        _ => ("h", "m"),
    };
    Some(if minutes < 60 { format!("{minutes}{m}") } else { format!("{}{h} {}{m}", minutes / 60, minutes % 60) })
}

/// "applicationTitle" → "Application title".
pub fn humanize(key: &str) -> String {
    let mut spaced = String::new();
    let chars: Vec<char> = key.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && c.is_ascii_uppercase() && (chars[i - 1].is_ascii_lowercase() || chars[i - 1].is_ascii_digit()) {
            spaced.push(' ');
        }
        spaced.push(if *c == '_' { ' ' } else { *c });
    }
    let fixed: Vec<String> = spaced
        .split(' ')
        .map(|w| match w.to_lowercase().as_str() {
            "url" => "URL".into(),
            "api" => "API".into(),
            "ssl" => "SSL".into(),
            "ip" => "IP".into(),
            "id" => "ID".into(),
            "dns" => "DNS".into(),
            "tmdb" => "TMDB".into(),
            "imdb" => "IMDb".into(),
            "tvdb" => "TVDB".into(),
            "csrf" => "CSRF".into(),
            "smtp" => "SMTP".into(),
            "pgp" => "PGP".into(),
            "4k" => "4K".into(),
            "ipv4" => "IPv4".into(),
            "dnscache" => "DNS cache".into(),
            other => other.to_string(),
        })
        .collect();
    let s = fixed.join(" ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

/// A language code's name in English (Seerr's language list uses English names too).
pub fn language_name(code: &str) -> String {
    let names = [
        ("en", "English"), ("nl", "Dutch"), ("fr", "French"), ("de", "German"), ("es", "Spanish"), ("it", "Italian"), ("ja", "Japanese"), ("ko", "Korean"),
        ("zh", "Chinese"), ("cn", "Cantonese"), ("pt", "Portuguese"), ("ru", "Russian"), ("sv", "Swedish"), ("da", "Danish"), ("no", "Norwegian"), ("fi", "Finnish"),
        ("pl", "Polish"), ("tr", "Turkish"), ("hi", "Hindi"), ("ar", "Arabic"), ("he", "Hebrew"), ("th", "Thai"), ("cs", "Czech"), ("hu", "Hungarian"),
        ("el", "Greek"), ("id", "Indonesian"), ("uk", "Ukrainian"), ("ro", "Romanian"), ("ta", "Tamil"), ("te", "Telugu"), ("ml", "Malayalam"), ("fa", "Persian"),
    ];
    names.iter().find(|(c, _)| *c == code).map(|(_, n)| n.to_string()).unwrap_or_else(|| code.to_string())
}

/// 1234567 → "1,234,567".
pub fn grouped(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}
