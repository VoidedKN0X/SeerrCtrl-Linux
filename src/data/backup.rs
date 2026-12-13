// SPDX-License-Identifier: GPL-3.0-only
//! SeerrCtrl's own settings as a file (SettingsBackup.kt). In it: poster size, the browsing
//! switch, which notifications are wanted and how often the background check runs. Never in it:
//! the server, the sign-in, anything of the app lock, a trusted certificate or the push address.
//! Restoring never touches the app lock and never turns notifications or push on or off.

use serde_json::{Value, json};

use super::prefs::Prefs;
use crate::api::J;

pub const APP: &str = "SeerrCtrl";
pub const FORMAT: i64 = 1;
pub const MAX_BYTES: usize = 64 * 1024;
pub const INTERVALS: [u32; 3] = [15, 30, 60];

#[derive(Debug, Default)]
pub struct Backup {
    pub created_at: String,
    pub poster_size: Option<u32>,
    pub hide_available: Option<bool>,
    pub notify_mine: Option<bool>,
    pub notify_pending: Option<bool>,
    pub notify_issues: Option<bool>,
    pub notify_every: Option<u32>,
}

#[derive(Debug)]
pub enum BackupError {
    NotValid,
    TooNew,
}

pub fn export(p: &Prefs, created_at: &str) -> String {
    serde_json::to_string_pretty(&json!({
        "app": APP,
        "format": FORMAT,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "createdAt": created_at,
        "posterSize": p.poster_size,
        "hideAvailable": p.hide_available,
        "notifyMine": p.notify_mine,
        "notifyPending": p.notify_pending,
        "notifyIssues": p.notify_issues,
        "notifyEveryMinutes": p.notify_every,
    }))
    .unwrap_or_default()
}

pub fn parse(text: &str) -> Result<Backup, BackupError> {
    if text.len() > MAX_BYTES {
        return Err(BackupError::NotValid);
    }
    let j: Value = serde_json::from_str(text).map_err(|_| BackupError::NotValid)?;
    let format = j.i("format");
    if j.s("app").as_deref() != Some(APP) || format < 1 {
        return Err(BackupError::NotValid);
    }
    if format > FORMAT {
        return Err(BackupError::TooNew);
    }
    let flag = |k: &str| j.get(k).and_then(|v| v.as_bool());
    Ok(Backup {
        created_at: j.s("createdAt").unwrap_or_default(),
        poster_size: j.io("posterSize").filter(|v| (0..=2).contains(v)).map(|v| v as u32),
        hide_available: flag("hideAvailable"),
        notify_mine: flag("notifyMine"),
        notify_pending: flag("notifyPending"),
        notify_issues: flag("notifyIssues"),
        notify_every: j.io("notifyEveryMinutes").map(|v| v as u32).filter(|v| INTERVALS.contains(v)),
    })
}

pub fn restore(b: &Backup, p: &mut Prefs) {
    if let Some(v) = b.poster_size {
        p.poster_size = v;
    }
    if let Some(v) = b.hide_available {
        p.hide_available = v;
    }
    if let Some(v) = b.notify_mine {
        p.notify_mine = v;
    }
    if let Some(v) = b.notify_pending {
        p.notify_pending = v;
    }
    if let Some(v) = b.notify_issues {
        p.notify_issues = v;
    }
    if let Some(v) = b.notify_every {
        p.notify_every = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut p = Prefs::default();
        p.poster_size = 2;
        p.notify_every = 30;
        let b = parse(&export(&p, "2026-01-01")).unwrap();
        assert_eq!(b.poster_size, Some(2));
        assert_eq!(b.notify_every, Some(30));
        assert!(matches!(parse("{\"app\":\"SeerrCtrl\",\"format\":9}"), Err(BackupError::TooNew)));
        assert!(matches!(parse("nope"), Err(BackupError::NotValid)));
    }
}
