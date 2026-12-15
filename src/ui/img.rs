// SPDX-License-Identifier: GPL-3.0-only
//! Posters, backdrops, logos and avatars: fetched once, kept on disk (deleted on sign-out) and a
//! few in memory. Images on the person's own server go with the session; TMDB, Gravatar and Plex
//! get no cookie and https only.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::rt;

const MEMORY: usize = 90;

thread_local! {
    static MEM: RefCell<(HashMap<String, gdk::Texture>, VecDeque<String>)> = RefCell::new((HashMap::new(), VecDeque::new()));
}

fn dir() -> PathBuf {
    crate::data::prefs::cache_dir().join("img")
}

fn file_for(url: &str) -> PathBuf {
    dir().join(hex::encode(ring::digest::digest(&ring::digest::SHA256, url.as_bytes()).as_ref()))
}

fn remember(url: &str, tex: &gdk::Texture) {
    MEM.with(|m| {
        let (map, order) = &mut *m.borrow_mut();
        map.insert(url.to_string(), tex.clone());
        order.retain(|u| u != url);
        order.push_back(url.to_string());
        while order.len() > MEMORY {
            if let Some(old) = order.pop_front() {
                map.remove(&old);
            }
        }
    });
}

/// The picture at `url`, from memory, disk or the network.
pub async fn texture(url: String) -> Option<gdk::Texture> {
    if let Some(t) = MEM.with(|m| m.borrow().0.get(&url).cloned()) {
        return Some(t);
    }
    let u = url.clone();
    let tex = rt::run(async move {
        let path = file_for(&u);
        let bytes = match tokio::fs::read(&path).await {
            Ok(b) if !b.is_empty() => b,
            _ => {
                // At most 6 downloads at a time, however fast a long list scrolls.
                static GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
                let _turn = GATE.acquire().await.ok()?;
                let b = crate::api::api().image_bytes(&u).await.ok()?;
                let _ = tokio::fs::create_dir_all(dir()).await;
                let _ = tokio::fs::write(&path, &b).await;
                b
            }
        };
        gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()
    })
    .await?;
    remember(&url, &tex);
    Some(tex)
}

/// Loads `url` into `pic` when it arrives (if the picture is still around).
pub fn load_into(pic: &gtk::Picture, url: Option<String>) {
    let Some(url) = url else { return };
    if let Some(t) = MEM.with(|m| m.borrow().0.get(&url).cloned()) {
        pic.set_paintable(Some(&t));
        return;
    }
    let weak = pic.downgrade();
    rt::spawn_local(async move {
        if let Some(t) = texture(url).await {
            if let Some(p) = weak.upgrade() {
                p.set_paintable(Some(&t));
            }
        }
    });
}

/// A picture of a fixed size, cropped to fill, with an icon until (or unless) it loads.
pub fn framed(url: Option<String>, w: i32, h: i32, fallback: &str, class: &str) -> gtk::Widget {
    let ov = gtk::Overlay::new();
    ov.set_size_request(w, h);
    ov.set_halign(gtk::Align::Start);
    ov.set_valign(gtk::Align::Start);
    ov.add_css_class(class);
    ov.set_overflow(gtk::Overflow::Hidden);
    let icon = gtk::Image::from_icon_name(fallback);
    icon.set_pixel_size((w.min(h) / 3).clamp(16, 48));
    icon.add_css_class("dim-label");
    ov.set_child(Some(&icon));
    let pic = gtk::Picture::new();
    pic.set_content_fit(gtk::ContentFit::Cover);
    pic.set_size_request(w, h);
    pic.set_can_shrink(true);
    ov.add_overlay(&pic);
    load_into(&pic, url);
    ov.upcast()
}

/// A picture that fills whatever room it's given (backdrops).
pub fn fill(url: Option<String>, h: i32) -> gtk::Picture {
    let pic = gtk::Picture::new();
    pic.set_content_fit(gtk::ContentFit::Cover);
    pic.set_size_request(-1, h);
    pic.set_can_shrink(true);
    pic.set_hexpand(true);
    load_into(&pic, url);
    pic
}

/// A person's picture, or their initials on a rounded square until it loads.
pub fn avatar(url: Option<String>, name: &str, size: i32) -> adw::Avatar {
    let a = adw::Avatar::new(size, Some(name), true);
    if let Some(url) = url {
        let weak = a.downgrade();
        rt::spawn_local(async move {
            if let Some(t) = texture(url).await {
                if let Some(a) = weak.upgrade() {
                    a.set_custom_image(Some(&t));
                }
            }
        });
    }
    a
}

/// Signed out: no pictures of this account stay on the phone.
pub fn clear() {
    MEM.with(|m| {
        let (map, order) = &mut *m.borrow_mut();
        map.clear();
        order.clear();
    });
    let _ = std::fs::remove_dir_all(dir());
}

/// Keeps the disk cache under ~150 MB (oldest out first).
pub fn prune() {
    rt::rt().spawn(async {
        let Ok(rd) = std::fs::read_dir(dir()) else { return };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((m.modified().ok()?, m.len(), e.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by_key(|f| f.0);
        for (_, len, p) in files {
            if total < 150 * 1024 * 1024 {
                break;
            }
            let _ = std::fs::remove_file(p);
            total -= len;
        }
    });
}
