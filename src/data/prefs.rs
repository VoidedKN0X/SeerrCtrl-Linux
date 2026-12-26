// SPDX-License-Identifier: GPL-3.0-only
//! The app's own settings (Settings.kt, LockSettings.kt): a JSON file in ~/.config/seerrctrl.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// "system", "light", "dark" or "black".
    pub theme: String,
    /// "Colour from wallpaper" (on by default since Ctrl Island): the tones come from the phone's
    /// accent colour instead of SeerrCtrl's sky blue. A new key, so the old switch (off by default
    /// before) doesn't carry over, as on Android.
    pub wallpaper_colour: bool,
    /// A solid tab bar instead of a see-through one.
    pub reduce_transparency: bool,
    /// Poster size in grids: 0 small, 1 medium, 2 large.
    pub poster_size: u32,
    /// Leave out titles that are already available from discover rows.
    pub hide_available: bool,
    /// Profile pictures from Gravatar and Plex (off: they'd see the phone's IP address).
    pub external_avatars: bool,
    // Notifications
    pub notify_enabled: bool,
    /// "Run in the background": SeerrCtrl keeps running after its window closes and starts at login
    /// while notifications are on. Off: nothing runs while it's closed.
    pub run_in_background: bool,
    pub notify_mine: bool,
    pub notify_pending: bool,
    pub notify_issues: bool,
    /// Minutes between background checks: 15, 30 or 60.
    pub notify_every: u32,
    /// Instant notifications through ntfy: Seerr's webhook posts to the push address.
    pub push_enabled: bool,
    /// The ntfy server the push address lives on.
    pub push_server: String,
    /// The push address (an unguessable topic on the ntfy server).
    pub push_endpoint: Option<String>,
    /// When the last push arrived (seconds since 1970, 0 = never).
    pub push_last: i64,
    // App lock
    /// "immediately", "1m", "5m", "15m", "1h" or "restart".
    pub lock_again: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            wallpaper_colour: true,
            reduce_transparency: false,
            poster_size: 1,
            hide_available: false,
            external_avatars: false,
            notify_enabled: true,
            run_in_background: true,
            notify_mine: true,
            notify_pending: true,
            notify_issues: true,
            notify_every: 15,
            push_enabled: false,
            // No server until you enter one: nothing goes to someone else's service unasked.
            push_server: String::new(),
            push_endpoint: None,
            push_last: 0,
            lock_again: "immediately".into(),
        }
    }
}

pub const LOCK_AGAIN: [(&str, &str, i64); 6] = [
    ("immediately", "As soon as you leave the app", 0),
    ("1m", "After 1 minute away", 60),
    ("5m", "After 5 minutes away", 300),
    ("15m", "After 15 minutes away", 900),
    ("1h", "After 1 hour away", 3600),
    ("restart", "Only when the app restarts", -1),
];

impl Prefs {
    /// Seconds away before the lock asks again (-1: only on restart).
    pub fn lock_after(&self) -> i64 {
        LOCK_AGAIN.iter().find(|x| x.0 == self.lock_again).map(|x| x.2).unwrap_or(0)
    }
}

pub fn config_dir() -> PathBuf {
    gtk::glib::user_config_dir().join("seerrctrl")
}

pub fn data_dir() -> PathBuf {
    gtk::glib::user_data_dir().join("seerrctrl")
}

pub fn cache_dir() -> PathBuf {
    gtk::glib::user_cache_dir().join("seerrctrl")
}

pub fn path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn load() -> Prefs {
    let raw = std::fs::read(path()).ok();
    let (mut p, state) = crate::intact::load_checked::<Prefs>(&path());
    // With notifications off, the app lock seals the sign-in. When it can't be read whether they were off,
    // they are: the seal never comes off by itself.
    let said = || raw.and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|v| v["notify_enabled"].is_boolean());
    if state.suspect() && crate::data::lock::enabled() && !said() {
        p.notify_enabled = false;
    }
    p
}

/// False: it couldn't be saved, which is said (saved.rs).
pub fn save(p: &Prefs) -> bool {
    let ok = crate::saved::json(p, |b| crate::intact::write(&path(), b));
    set_autostart(p.notify_enabled && p.run_in_background && crate::data::session::configured() && !crate::ntfyctrl::in_use());
    ok
}

pub fn update(f: impl FnOnce(&mut Prefs)) -> Prefs {
    let mut p = load();
    f(&mut p);
    save(&p);
    p
}

/// Writes in one step, private to this user, and never over a file that couldn't be read (intact.rs).
/// False: nothing was written.
#[must_use]
pub fn write_json<T: Serialize>(path: &std::path::Path, v: &T) -> bool {
    serde_json::to_vec_pretty(v).is_ok_and(|j| crate::intact::write(path, &j).is_ok())
}

/// Starts SeerrCtrl hidden at login, so background checks and instant notifications run
/// (Android's WorkManager job).
pub fn set_autostart(on: bool) {
    let dir = gtk::glib::user_config_dir().join("autostart");
    let file = dir.join("com.vknxworks.SeerrCtrl.Background.desktop");
    if !on {
        let _ = std::fs::remove_file(file);
        return;
    }
    // Written again when it differs (a path that changed, or one with " (deleted)" from an update).
    let exe = installed_exe();
    let _ = std::fs::create_dir_all(&dir);
    let text = format!("[Desktop Entry]\nType=Application\nName=SeerrCtrl (notifications)\nComment=Checks your Seerr server for news\nExec={exe} --background\nIcon=com.vknxworks.SeerrCtrl\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        let _ = std::fs::write(file, text);
    }
}

/// The path to start SeerrCtrl by (autostart): the running binary's, without the " (deleted)" Linux
/// adds to /proc/self/exe while an update replaces the file; if that file is gone, the installed one in
/// ~/.local/bin, or just the program's name.
fn installed_exe() -> String {
    let exe = std::env::current_exe().ok().map(|p| p.display().to_string()).unwrap_or_default();
    let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe).to_string();
    let name = std::path::Path::new(&exe).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "seerrctrl".into());
    let local = gtk::glib::home_dir().join(".local/bin").join(&name);
    if !exe.is_empty() && std::path::Path::new(&exe).is_file() {
        exe
    } else if local.is_file() {
        local.display().to_string()
    } else {
        name
    }
}
