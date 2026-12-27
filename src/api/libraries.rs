// SPDX-License-Identifier: GPL-3.0-only
//! The libraries of Plex or Jellyfin that Seerr looks at.
//!
//! They come from the media server's settings, which only reads in every version. "/library" doesn't: up to Seerr
//! 3.4 (and in Jellyseerr and Overseerr) asking for it switches every library off that isn't named in "enable".

use anyhow::{Result, anyhow};
use serde_json::{Value, json};

use super::J;
use crate::i18n::t;

/// The older way writes the whole list: one change at a time, each with the list as it is then.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn read(key: &str) -> Result<Vec<Value>> {
    list(&super::get(&format!("/settings/{key}"), &[]).await?)
}

/// No list is not the same as an empty one.
fn list(settings: &Value) -> Result<Vec<Value>> {
    let l = settings.get("libraries").and_then(Value::as_array).filter(|l| l.iter().all(|x| x.s("id").is_some() && x["enabled"].is_boolean()));
    l.cloned().ok_or_else(|| anyhow!(t("Couldn't read the libraries")))
}

/// The ids that are on, with one of them changed.
fn on(list: &[Value], change: Option<(&str, bool)>) -> String {
    let is_on = |l: &&Value| match change {
        Some((id, on)) if l.s("id").as_deref() == Some(id) => on,
        _ => l.b("enabled"),
    };
    list.iter().filter(is_on).filter_map(|l| l.s("id")).collect::<Vec<_>>().join(",")
}

/// Seerr has no such address: a version before 3.5. (A library it can't find is a 404 too, in other words.)
fn older(e: &anyhow::Error) -> bool {
    e.downcast_ref::<super::ApiError>().is_some_and(|a| a.code == 404 && a.message.trim().eq_ignore_ascii_case("not found"))
}

pub async fn set(key: &str, id: &str, enabled: bool) -> Result<()> {
    let _one = ONE_AT_A_TIME.lock().await;
    let e = match super::put(&format!("/settings/{key}/library/{id}"), json!({"enabled": enabled})).await {
        Ok(_) => return Ok(()),
        Err(e) => e,
    };
    if !older(&e) {
        return Err(e);
    }
    let now = read(key).await?;
    if !now.iter().any(|l| l.s("id").as_deref() == Some(id)) {
        return Err(e);
    }
    let after = super::get(&format!("/settings/{key}/library"), &[("enable", on(&now, Some((id, enabled))))]).await?;
    let done = after.as_array().is_some_and(|a| a.iter().any(|l| l.s("id").as_deref() == Some(id) && l.b("enabled") == enabled));
    if done { Ok(()) } else { Err(e) }
}

/// Seerr asks the media server for its libraries; the ones that are on stay on.
pub async fn sync(key: &str) -> Result<()> {
    let _one = ONE_AT_A_TIME.lock().await;
    match super::post0(&format!("/settings/{key}/library/sync")).await {
        Ok(_) => Ok(()),
        Err(e) if older(&e) => {
            let now = read(key).await?;
            super::get(&format!("/settings/{key}/library"), &[("sync", "true".into()), ("enable", on(&now, None))]).await.map(|_| ())
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_change_keeps_the_others() {
        let l = list(&json!({"libraries": [{"id": "1", "enabled": true}, {"id": "2", "enabled": false}, {"id": "3", "enabled": true}]})).unwrap();
        assert_eq!(on(&l, None), "1,3");
        assert_eq!(on(&l, Some(("2", true))), "1,2,3");
        assert_eq!(on(&l, Some(("1", false))), "3");
    }

    #[test]
    fn no_list_is_not_an_empty_list() {
        assert!(list(&json!({"libraries": []})).unwrap().is_empty());
        for bad in [json!({}), json!({"libraries": null}), json!({"libraries": {}}), json!({"libraries": [{"name": "Films", "enabled": true}]}), json!({"libraries": [{"id": "1"}]}), json!({"libraries": [{"id": "1", "enabled": null}]}), Value::Null] {
            assert!(list(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_an_unknown_address_means_an_older_seerr() {
        let e = |code, m: &str| anyhow::Error::from(super::super::ApiError { code, message: m.into() });
        assert!(older(&e(404, "not found")));
        assert!(!older(&e(404, "Library does not exist.")) && !older(&e(404, "SYNC_ERROR_NO_LIBRARIES")) && !older(&e(500, "not found")));
        assert!(!older(&anyhow!("not found")));
    }
}
