// SPDX-License-Identifier: GPL-3.0-only
//! Seerr's permissions, statuses and the tiles the grids show (Models.kt).

use serde_json::Value;

use super::J;
use crate::i18n::t;

/// Seerr permission bits (server/lib/permissions.ts).
pub mod perm {
    pub const ADMIN: i64 = 2;
    pub const MANAGE_SETTINGS: i64 = 4;
    pub const MANAGE_USERS: i64 = 8;
    pub const MANAGE_REQUESTS: i64 = 16;
    pub const REQUEST: i64 = 32;
    pub const AUTO_APPROVE: i64 = 128;
    pub const AUTO_APPROVE_MOVIE: i64 = 256;
    pub const AUTO_APPROVE_TV: i64 = 512;
    pub const REQUEST_4K: i64 = 1024;
    pub const REQUEST_4K_MOVIE: i64 = 2048;
    pub const REQUEST_4K_TV: i64 = 4096;
    pub const REQUEST_ADVANCED: i64 = 8192;
    pub const REQUEST_VIEW: i64 = 16384;
    pub const AUTO_APPROVE_4K: i64 = 32768;
    pub const AUTO_APPROVE_4K_MOVIE: i64 = 65536;
    pub const AUTO_APPROVE_4K_TV: i64 = 131072;
    pub const REQUEST_MOVIE: i64 = 262144;
    pub const REQUEST_TV: i64 = 524288;
    pub const MANAGE_ISSUES: i64 = 1048576;
    pub const VIEW_ISSUES: i64 = 2097152;
    pub const CREATE_ISSUES: i64 = 4194304;
    pub const AUTO_REQUEST: i64 = 8388608;
    pub const AUTO_REQUEST_MOVIE: i64 = 16777216;
    pub const AUTO_REQUEST_TV: i64 = 33554432;
    pub const RECENT_VIEW: i64 = 67108864;
    pub const WATCHLIST_VIEW: i64 = 134217728;
    pub const MANAGE_BLOCKLIST: i64 = 268435456;
    pub const VIEW_BLOCKLIST: i64 = 1073741824;

    /// All of `perms` (or any of them), always true for admins.
    pub fn has(value: i64, perms: &[i64], any: bool) -> bool {
        if value & ADMIN != 0 || perms.is_empty() {
            return true;
        }
        if any { perms.iter().any(|p| value & p != 0) } else { perms.iter().all(|p| value & p != 0) }
    }

    /// What several users all have now, or None when they differ (or one isn't known).
    pub fn shared(each: &[Option<i64>]) -> Option<i64> {
        let first = (*each.first()?)?;
        each.iter().all(|e| *e == Some(first)).then_some(first)
    }

    #[cfg(test)]
    mod tests {
        /// "Permissions for several users" writes the whole value to each of them: it starts from what they all have.
        #[test]
        fn several_users_start_from_what_they_all_have() {
            use super::{shared, ADMIN};
            assert_eq!(shared(&[Some(96), Some(96), Some(96)]), Some(96));
            assert_eq!(shared(&[Some(0), Some(0)]), Some(0));
            assert_eq!(shared(&[Some(32), Some(96)]), None);
            assert_eq!(shared(&[Some(ADMIN), Some(32)]), None);
            assert_eq!(shared(&[Some(32), None]), None);
            assert_eq!(shared(&[None, None]), None);
            assert_eq!(shared(&[]), None);
        }
    }
}

/// One editable permission with the ones nested under it (the web UI's tree).
pub struct PermNode {
    pub bit: i64,
    pub name: &'static str,
    pub desc: &'static str,
    pub children: Vec<PermNode>,
}

fn node(bit: i64, name: &'static str, desc: &'static str, children: Vec<PermNode>) -> PermNode {
    PermNode { bit, name, desc, children }
}

pub fn perm_tree() -> Vec<PermNode> {
    use perm::*;
    vec![
        node(ADMIN, t("Admin"), t("Full administrator access. Bypasses all other permission checks."), vec![]),
        node(MANAGE_SETTINGS, t("Manage settings"), t("Modify Seerr's settings. Users need this to grant it to others."), vec![]),
        node(MANAGE_USERS, t("Manage users"), t("Manage users. Users with this can't change users with Admin, or grant it."), vec![]),
        node(MANAGE_REQUESTS, t("Manage requests"), t("Approve, decline and edit media requests."), vec![
            node(REQUEST_ADVANCED, t("Advanced requests"), t("Pick server, quality profile and folder when requesting."), vec![]),
            node(REQUEST_VIEW, t("View requests"), t("See requests made by other users."), vec![]),
            node(RECENT_VIEW, t("View recently added"), t("See the list of recently added media."), vec![]),
            node(WATCHLIST_VIEW, t("View watchlists"), t("See other users' watchlists."), vec![]),
        ]),
        node(REQUEST, t("Request"), t("Request non-4K media."), vec![
            node(REQUEST_MOVIE, t("Request movies"), t("Request non-4K movies."), vec![]),
            node(REQUEST_TV, t("Request series"), t("Request non-4K series."), vec![]),
        ]),
        node(AUTO_APPROVE, t("Auto-approve"), t("Approve all non-4K requests automatically."), vec![
            node(AUTO_APPROVE_MOVIE, t("Auto-approve movies"), t("Approve non-4K movie requests automatically."), vec![]),
            node(AUTO_APPROVE_TV, t("Auto-approve series"), t("Approve non-4K series requests automatically."), vec![]),
        ]),
        node(AUTO_REQUEST, t("Auto-request"), t("Request non-4K media on the user's watchlist automatically."), vec![
            node(AUTO_REQUEST_MOVIE, t("Auto-request movies"), t("Request watchlisted movies automatically."), vec![]),
            node(AUTO_REQUEST_TV, t("Auto-request series"), t("Request watchlisted series automatically."), vec![]),
        ]),
        node(REQUEST_4K, t("Request 4K"), t("Request 4K media."), vec![
            node(REQUEST_4K_MOVIE, t("Request 4K movies"), t("Request 4K movies."), vec![]),
            node(REQUEST_4K_TV, t("Request 4K series"), t("Request 4K series."), vec![]),
        ]),
        node(AUTO_APPROVE_4K, t("Auto-approve 4K"), t("Approve all 4K requests automatically."), vec![
            node(AUTO_APPROVE_4K_MOVIE, t("Auto-approve 4K movies"), t("Approve 4K movie requests automatically."), vec![]),
            node(AUTO_APPROVE_4K_TV, t("Auto-approve 4K series"), t("Approve 4K series requests automatically."), vec![]),
        ]),
        node(MANAGE_ISSUES, t("Manage issues"), t("Manage media issues."), vec![
            node(CREATE_ISSUES, t("Report issues"), t("Report media issues."), vec![]),
            node(VIEW_ISSUES, t("View issues"), t("See issues reported by other users."), vec![]),
        ]),
        node(MANAGE_BLOCKLIST, t("Manage blocklist"), t("Add and remove blocklisted media."), vec![
            node(VIEW_BLOCKLIST, t("View blocklist"), t("See blocklisted media."), vec![]),
        ]),
    ]
}

/// Media availability (MediaStatus).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaStatus {
    Unknown = 1,
    Pending = 2,
    Processing = 3,
    Partial = 4,
    Available = 5,
    Blocklisted = 6,
    Deleted = 7,
}

impl MediaStatus {
    pub fn of(code: Option<i64>) -> Self {
        match code {
            Some(2) => Self::Pending,
            Some(3) => Self::Processing,
            Some(4) => Self::Partial,
            Some(5) => Self::Available,
            Some(6) => Self::Blocklisted,
            Some(7) => Self::Deleted,
            _ => Self::Unknown,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => t("Not requested"),
            Self::Pending => t("Pending"),
            Self::Processing => t("Requested"),
            Self::Partial => t("Partially available"),
            Self::Available => t("Available"),
            Self::Blocklisted => t("Blocklisted"),
            Self::Deleted => t("Deleted"),
        }
    }
    /// The CSS class of its colour dot, or None for "not requested".
    pub fn css(self) -> Option<&'static str> {
        match self {
            Self::Available => Some("st-available"),
            Self::Partial => Some("st-partial"),
            Self::Processing => Some("st-processing"),
            Self::Pending => Some("st-pending"),
            Self::Blocklisted | Self::Deleted => Some("st-declined"),
            Self::Unknown => None,
        }
    }
}

/// Request state (MediaRequestStatus).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestStatus {
    Pending = 1,
    Approved = 2,
    Declined = 3,
    Failed = 4,
    Completed = 5,
}

impl RequestStatus {
    pub fn of(code: i64) -> Self {
        match code {
            2 => Self::Approved,
            3 => Self::Declined,
            4 => Self::Failed,
            5 => Self::Completed,
            _ => Self::Pending,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => t("Pending approval"),
            Self::Approved => t("Approved"),
            Self::Declined => t("Declined"),
            Self::Failed => t("Failed"),
            Self::Completed => t("Completed"),
        }
    }
    pub fn css(self) -> &'static str {
        match self {
            Self::Pending => "st-pending",
            Self::Approved => "st-processing",
            Self::Declined | Self::Failed => "st-declined",
            Self::Completed => "st-available",
        }
    }
}

pub fn issue_types() -> Vec<(i64, &'static str)> {
    vec![(1, t("Video")), (2, t("Audio")), (3, t("Subtitles")), (4, t("Other"))]
}

pub fn issue_type_name(n: i64) -> &'static str {
    issue_types().into_iter().find(|(i, _)| *i == n).map(|(_, s)| s).unwrap_or(t("Other"))
}

pub fn user_type_name(n: i64) -> &'static str {
    match n {
        1 => t("Plex user"),
        2 => t("Local user"),
        3 => t("Jellyfin user"),
        4 => t("Emby user"),
        _ => t("User"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaServer {
    Plex,
    Jellyfin,
    Emby,
    None,
}

impl MediaServer {
    pub fn of(code: Option<i64>) -> Self {
        match code {
            Some(1) => Self::Plex,
            Some(2) => Self::Jellyfin,
            Some(3) => Self::Emby,
            _ => Self::None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Plex => t("Plex"),
            Self::Jellyfin => t("Jellyfin"),
            Self::Emby => t("Emby"),
            Self::None => t("Not configured"),
        }
    }
}

/// A tile in a discover row or grid: movie, series, person or collection.
#[derive(Clone, Debug)]
pub struct Tile {
    pub id: i64,
    /// movie | tv | person | collection
    pub kind: String,
    pub title: String,
    pub image: Option<String>,
    pub year: Option<String>,
    pub status: MediaStatus,
    pub status4k: MediaStatus,
    pub subtitle: Option<String>,
}

impl Tile {
    pub fn from(j: &Value) -> Option<Tile> {
        let kind = j.s("mediaType").unwrap_or_else(|| {
            if j.get("profilePath").is_some() {
                "person".into()
            } else if j.get("firstAirDate").is_some() || (j.get("name").is_some() && j.get("title").is_none()) {
                "tv".into()
            } else {
                "movie".into()
            }
        });
        let id = j.io("id")?;
        let info = j.o("mediaInfo");
        Some(Tile {
            id,
            kind,
            title: j.s("title").or_else(|| j.s("name")).or_else(|| j.s("originalTitle")).or_else(|| j.s("originalName")).unwrap_or_else(|| t("Untitled").into()),
            image: j.s("posterPath").or_else(|| j.s("profilePath")),
            year: super::json::year(j.s("releaseDate").or_else(|| j.s("firstAirDate")).as_deref()),
            status: MediaStatus::of(info.io("status")),
            status4k: MediaStatus::of(info.io("status4k")),
            subtitle: j.s("character").or_else(|| j.s("job")),
        })
    }
    pub fn key(&self) -> String {
        format!("{}{}", self.kind, self.id)
    }
}
