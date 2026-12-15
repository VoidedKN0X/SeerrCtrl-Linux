// SPDX-License-Identifier: GPL-3.0-only
//! Secrets in the phone's keyring (Secret Service, gnome-keyring): the Linux counterpart of the
//! Android Keystore. Every item is tagged with the app id and a kind.

use std::collections::HashMap;

use tokio::sync::OnceCell;

static KR: OnceCell<oo7::Keyring> = OnceCell::const_new();

/// The keyring, unlocked; None when it can't be opened within 15 s (no Secret Service, an unlock prompt
/// nobody answers), so nothing waits on it for ever. Tried again next time.
async fn keyring() -> Option<&'static oo7::Keyring> {
    KR.get_or_try_init(|| async {
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            let k = oo7::Keyring::new().await.map_err(|e| tracing::warn!("keyring unavailable: {e}"))?;
            let _ = k.unlock().await;
            Ok::<_, ()>(k)
        })
        .await
        .map_err(|_| tracing::warn!("the keyring didn't answer within 15 s"))?
    })
    .await
    .ok()
}

fn attrs(kind: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "com.vknxworks.SeerrCtrl"), ("kind", kind)])
}

/// Test mode (SEERRCTRL_TEST=1): the items live in a JSON file in the (temporary) data folder instead.
mod test_store {
    use std::collections::HashMap;

    fn path() -> std::path::PathBuf {
        crate::data::prefs::data_dir().join("test-keyring.json")
    }

    fn all() -> HashMap<String, String> {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn get(kind: &str) -> Option<Vec<u8>> {
        all().get(kind).and_then(|v| hex::decode(v).ok())
    }

    pub fn set(kind: &str, value: Option<&[u8]>) -> bool {
        let mut m = all();
        match value {
            Some(v) => m.insert(kind.to_string(), hex::encode(v)),
            None => m.remove(kind),
        };
        let _ = std::fs::create_dir_all(crate::data::prefs::data_dir());
        std::fs::write(path(), serde_json::to_vec(&m).unwrap_or_default()).is_ok()
    }
}

pub async fn get(kind: &str) -> Option<Vec<u8>> {
    if crate::test_mode() {
        return test_store::get(kind);
    }
    let kr = keyring().await?;
    let items = kr.search_items(&attrs(kind)).await.ok()?;
    let s = items.first()?.secret().await.ok()?;
    Some(s.to_vec())
}

/// Like [get], but tells "the keyring has none" (Ok(None)) apart from "it can't be read" (Err).
pub async fn read(kind: &str) -> Result<Option<Vec<u8>>, ()> {
    if crate::test_mode() {
        return Ok(test_store::get(kind));
    }
    let kr = keyring().await.ok_or(())?;
    let items = kr.search_items(&attrs(kind)).await.map_err(|_| ())?;
    let Some(item) = items.first() else { return Ok(None) };
    item.secret().await.map(|s| Some(s.to_vec())).map_err(|_| ())
}

pub async fn set(kind: &str, label: &str, value: &[u8]) -> bool {
    if crate::test_mode() {
        return test_store::set(kind, Some(value));
    }
    let Some(kr) = keyring().await else { return false };
    kr.create_item(label, &attrs(kind), value.to_vec(), true).await.is_ok()
}

pub async fn delete(kind: &str) {
    if crate::test_mode() {
        test_store::set(kind, None);
        return;
    }
    if let Some(kr) = keyring().await {
        let _ = kr.delete(&attrs(kind)).await;
    }
}
