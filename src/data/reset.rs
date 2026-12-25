// SPDX-License-Identifier: GPL-3.0-only
//! "Forgot PIN?": everything behind the lock goes first, the app lock last.
//!
//! That a reset has started is written down first, in a file that survives SeerrCtrl being killed, and
//! SeerrCtrl starts again: nothing of the old run (open connections, copies in memory) can write anything
//! back. The erasing happens at that start, before a window shows, and is done again at the next one
//! if it was cut off. The lock is only taken off when everything is gone. Only SeerrCtrl's own files and
//! keyring items are touched.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::data::{guard, keyring, lock, prefs};

const MARKER: &str = "reset-started";
/// The last try left something behind (the lock screen says so).
static FAILED: AtomicBool = AtomicBool::new(false);
/// The server couldn't be told; said once in the window.
static NOTICE: AtomicBool = AtomicBool::new(false);
/// What the marker says once the server ended the session.
const LOGGED_OUT: &[u8] = b"logged out";

/// Where the lock's own state is.
fn dir() -> PathBuf {
    prefs::data_dir()
}

/// Makes a new or removed file in [dir] survive a power cut.
fn sync_dir(dir: &Path) {
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

/// Test builds: CTRL_TEST_RESET_KILL=<step> ends the app at that step, with no chance to tidy up.
fn test_kill(step: &str) {
    if crate::hook!("CTRL_TEST_RESET_KILL").as_deref() == Ok(step) {
        std::process::abort();
    }
}

/// This program, also while an update is replacing its file.
fn exe() -> String {
    let own = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    own.strip_suffix(" (deleted)").map(str::to_string).unwrap_or(own)
}

/// Writes down that everything has to go, and starts SeerrCtrl again to do it. Only returns when that
/// didn't work; nothing has been erased then.
pub async fn start() {
    if guard::write_private(&dir().join(MARKER), b"1").is_err() {
        return;
    }
    sync_dir(&dir());
    let out = crate::rt::run(async { tokio::time::timeout(std::time::Duration::from_secs(5), crate::api::post0("/auth/logout")).await }).await;
    if matches!(out, Ok(Ok(_))) {
        let _ = guard::write_private(&dir().join(MARKER), LOGGED_OUT);
    }
    test_kill("started");
    use std::os::unix::process::CommandExt;
    let _ = std::process::Command::new(exe()).exec();
    let _ = std::fs::remove_file(dir().join(MARKER));
}

/// The right PIN (or finger) was given after all: what's left stays.
pub fn cancel() {
    let m = dir().join(MARKER);
    if m.exists() {
        let _ = std::fs::remove_file(m);
    }
    FAILED.store(false, Ordering::SeqCst);
}

pub fn failed() -> bool {
    FAILED.load(Ordering::SeqCst)
}

/// True once after a reset that couldn't log out at the server.
pub fn take_notice() -> bool {
    NOTICE.swap(false, Ordering::SeqCst)
}

/// At the start, before anything else: finishes a reset that was started. Without one, nothing.
pub fn finish() {
    let Ok(said) = std::fs::read(dir().join(MARKER)) else { return };
    if !crate::rt::rt().block_on(erase()) {
        FAILED.store(true, Ordering::SeqCst);
        return;
    }
    test_kill("erased");
    if !crate::rt::rt().block_on(lock::disable()) {
        FAILED.store(true, Ordering::SeqCst);
        return;
    }
    lock::forget();
    crate::notify::drop_push();
    NOTICE.store(said != LOGGED_OUT, Ordering::SeqCst);
    test_kill("unlocked");
    let _ = std::fs::remove_file(dir().join(MARKER));
    sync_dir(&dir());
}

/// Deletes what is in [dir] except [keep]. True when nothing else is left.
fn empty(dir: &Path, keep: &[&str]) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return !dir.exists() };
    let mut ok = true;
    for e in rd.flatten() {
        if keep.iter().any(|k| e.file_name() == *k) {
            continue;
        }
        // (A link is removed itself, not what it points to.)
        let r = if e.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
        ok &= r.is_ok();
    }
    sync_dir(dir);
    ok
}

/// The sign-in and what was kept from the server. The settings and the server's address stay, for signing in again.
async fn erase() -> bool {
    keyring::delete("session").await;
    // (Only when the keyring answers that the sign-in is really gone may the lock go.)
    if keyring::read("session").await != Ok(None) {
        return false;
    }
    // The server's address goes too: signing in starts from nothing.
    let server = prefs::config_dir().join("server.json");
    // (With the copies of files that couldn't be read.)
    let server_gone = (std::fs::remove_file(&server).is_ok() || !server.exists()) && crate::intact::forget(&prefs::config_dir());
    server_gone & empty(&dir(), &["lock.json", "lock.json.copy", "lock.json.tries", "lock.json.writer", "test-keyring.json", MARKER]) & empty(&prefs::cache_dir(), &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empties_but_keeps() {
        let d = std::env::temp_dir().join(format!("seerrctrl-reset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("own/art")).unwrap();
        std::fs::create_dir_all(d.join("other")).unwrap();
        for f in ["own/lock.json", "own/art/a.bin", "own/x.json", "other/kept.txt"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        std::os::unix::fs::symlink(d.join("other"), d.join("own/link")).unwrap();
        assert!(empty(&d.join("own"), &["lock.json"]));
        assert_eq!(std::fs::read_dir(d.join("own")).unwrap().count(), 1);
        assert!(d.join("other/kept.txt").exists(), "what a link points to stays");
        assert!(empty(&d.join("not-there"), &[]));
        let _ = std::fs::remove_dir_all(&d);
    }
}
