// SPDX-License-Identifier: GPL-3.0-only
//! Title details shared by many small cards (MediaCache), and the Discover page kept on the phone
//! (DiscoverCache.kt): only its public part, rows of TMDB titles with their posters' paths, never
//! requests, the watchlist, "recently added" or availability. Deleted when signing out.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use anyhow::Result;
use serde_json::{Value, json};

use crate::api::models::{MediaStatus, Tile};
use crate::api::{self, J};

struct Lru {
    map: HashMap<String, Value>,
    order: VecDeque<String>,
}

static MEDIA: Mutex<Option<Lru>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Lru) -> T) -> T {
    let mut g = MEDIA.lock().unwrap();
    let l = g.get_or_insert_with(|| Lru { map: HashMap::new(), order: VecDeque::new() });
    f(l)
}

pub fn peek(kind: &str, id: i64) -> Option<Value> {
    with(|l| l.map.get(&format!("{kind}/{id}")).cloned())
}

pub fn invalidate(kind: &str, id: i64) {
    with(|l| {
        l.map.remove(&format!("{kind}/{id}"));
    });
}

/// On sign-out, so the next account never sees this one's request and availability details.
pub fn clear() {
    with(|l| {
        l.map.clear();
        l.order.clear();
    });
}

pub async fn media(kind: &str, id: i64) -> Result<Value> {
    if let Some(v) = peek(kind, id) {
        return Ok(v);
    }
    let v = api::get(&if kind == "tv" { format!("/tv/{id}") } else { format!("/movie/{id}") }, &[]).await?;
    let key = format!("{kind}/{id}");
    with(|l| {
        l.map.insert(key.clone(), v.clone());
        l.order.retain(|k| *k != key);
        l.order.push_back(key);
        while l.order.len() > 300 {
            if let Some(old) = l.order.pop_front() {
                l.map.remove(&old);
            }
        }
    });
    Ok(v)
}

pub async fn tile(kind: &str, id: i64) -> Option<Tile> {
    let mut v = media(kind, id).await.ok()?;
    if v.get("mediaType").is_none() {
        v["mediaType"] = json!(kind);
    }
    Tile::from(&v)
}

/// Tiles for (type, tmdbId) pairs, fetched in order, at most 6 at a time (a long list never opens
/// hundreds of connections at once).
pub async fn tiles_for(items: Vec<(String, i64)>) -> Vec<Tile> {
    use futures_util::StreamExt;
    futures_util::stream::iter(items.into_iter().map(|(k, id)| async move { tile(&k, id).await })).buffered(6).filter_map(|t| async move { t }).collect().await
}

// ---------- the saved Discover page ----------

const VERSION: i64 = 1;
const MAX_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct SavedRow {
    pub key: String,
    /// "tiles", "genres" or "logos"
    pub kind: String,
    pub title: String,
    pub tv: bool,
    pub tiles: Vec<Tile>,
    pub more_path: Option<String>,
    pub more_params: Vec<(String, String)>,
    pub genres: Vec<Value>,
}

fn discover_path() -> std::path::PathBuf {
    super::prefs::data_dir().join("discover.json")
}

pub fn read_discover(server: &str) -> Vec<SavedRow> {
    let p = discover_path();
    if std::fs::metadata(&p).map(|m| m.len() > MAX_BYTES).unwrap_or(true) {
        return vec![];
    }
    let Ok(text) = std::fs::read_to_string(p) else { return vec![] };
    let Ok(j) = serde_json::from_str::<Value>(&text) else { return vec![] };
    if j.i("v") != VERSION || server.is_empty() || j.s("server").as_deref() != Some(server) {
        return vec![];
    }
    j.a("rows")
        .iter()
        .filter_map(|r| {
            Some(SavedRow {
                key: r.s("key")?,
                kind: r.s("kind")?,
                title: r.s("title").unwrap_or_default(),
                tv: r.b("tv"),
                tiles: r
                    .a("tiles")
                    .iter()
                    .filter_map(|t| {
                        Some(Tile { id: t.io("id")?, kind: t.s("type").unwrap_or_else(|| "movie".into()), title: t.s("title").unwrap_or_default(), image: t.s("image"), year: t.s("year"), status: MediaStatus::Unknown, status4k: MediaStatus::Unknown, subtitle: None })
                    })
                    .collect(),
                more_path: r.s("morePath"),
                more_params: r.o("moreParams").as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect()).unwrap_or_default(),
                genres: r.a("genres").to_vec(),
            })
        })
        .collect()
}

pub fn write_discover(server: &str, rows: &[SavedRow]) {
    let j = json!({
        "v": VERSION,
        "server": server,
        "rows": rows.iter().map(|r| {
            let mut o = json!({
                "key": r.key, "kind": r.kind, "title": r.title, "tv": r.tv,
                "tiles": r.tiles.iter().map(|t| json!({"id": t.id, "type": t.kind, "title": t.title, "image": t.image, "year": t.year})).collect::<Vec<_>>(),
                "genres": r.genres,
            });
            if let Some(p) = &r.more_path {
                o["morePath"] = json!(p);
                o["moreParams"] = Value::Object(r.more_params.iter().map(|(k, v)| (k.clone(), json!(v))).collect());
            }
            o
        }).collect::<Vec<_>>(),
    });
    let text = j.to_string();
    if text.len() as u64 > MAX_BYTES {
        return;
    }
    let p = discover_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(tmp, p);
    }
}

pub fn clear_discover() {
    let _ = std::fs::remove_file(discover_path());
    let _ = std::fs::remove_file(discover_path().with_extension("tmp"));
}
