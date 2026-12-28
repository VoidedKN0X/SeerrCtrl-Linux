// SPDX-License-Identifier: GPL-3.0-only
//! Secrets in the phone's keyring (Secret Service, gnome-keyring): the Linux counterpart of the
//! Android Keystore. Every item is tagged with the app id and a kind. All of it goes through
//! guard::keyring, and "it has none" (Ok(None)) is never mixed up with "it didn't answer" (Err).

use super::guard::Secret;

#[cfg(not(test))]
async fn ask(kind: &str, what: Secret) -> Result<Option<Vec<u8>>, ()> {
    if crate::test_mode() && !test_store::real() {
        return test_store::ask(kind, what);
    }
    super::guard::keyring(crate::app_id(), kind, what).await.inspect_err(|_| tracing::warn!("the keyring didn't answer"))
}

/// Test mode (SEERRCTRL_TEST=1): the items live in a JSON file in the (temporary) data folder instead,
/// unless SEERRCTRL_TEST_KEYRING=1.
#[cfg(not(test))]
mod test_store {
    use super::Secret;
    use std::collections::HashMap;

    pub fn real() -> bool {
        crate::hook!("SEERRCTRL_TEST_KEYRING").is_ok()
    }

    pub fn ask(kind: &str, what: Secret) -> Result<Option<Vec<u8>>, ()> {
        let done = match what {
            Secret::Get | Secret::GetKey => return Ok(get(kind)),
            Secret::PutNew { .. } if get(kind).is_some() => true,
            Secret::Put { value, .. } | Secret::PutNew { value, .. } => set(kind, Some(&value)),
            Secret::Delete => set(kind, None),
        };
        if done { Ok(None) } else { Err(()) }
    }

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

/// Unit tests never touch the real keyring.
#[cfg(test)]
use fake::ask;

/// Ok(None): the keyring answered and has none. Err: it didn't answer (nothing may be concluded).
pub async fn read(kind: &str) -> Result<Option<Vec<u8>>, ()> {
    ask(kind, Secret::Get).await
}

/// Like [read], for a key that is made once: with two, the first one, as it is the one in use.
pub async fn read_key(kind: &str) -> Result<Option<Vec<u8>>, ()> {
    ask(kind, Secret::GetKey).await
}

/// False: not saved.
pub async fn set(kind: &str, label: &str, value: &[u8]) -> bool {
    ask(kind, Secret::Put { label: label.to_string(), value: value.to_vec() }).await.is_ok()
}

/// The first one of its kind: never put in the place of one that is there.
pub async fn set_new(kind: &str, label: &str, value: &[u8]) -> bool {
    ask(kind, Secret::PutNew { label: label.to_string(), value: value.to_vec() }).await.is_ok()
}

/// False: it may still be there.
pub async fn delete(kind: &str) -> bool {
    ask(kind, Secret::Delete).await.is_ok()
}

#[cfg(test)]
pub mod fake {
    use super::Secret;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct Fake {
        pub items: HashMap<String, Vec<u8>>,
        /// It doesn't answer.
        pub silent: bool,
        /// It reads, but takes no changes.
        pub read_only: bool,
        pub writes: u32,
    }

    pub static FAKE: Mutex<Option<Fake>> = Mutex::new(None);

    pub fn with<T>(f: impl FnOnce(&mut Fake) -> T) -> T {
        f(FAKE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
    }

    pub async fn ask(kind: &str, what: Secret) -> Result<Option<Vec<u8>>, ()> {
        with(|k| {
            if k.silent || (k.read_only && !matches!(what, Secret::Get | Secret::GetKey)) {
                return Err(());
            }
            if !matches!(what, Secret::Get | Secret::GetKey) {
                k.writes += 1;
            }
            match what {
                Secret::Get | Secret::GetKey => return Ok(k.items.get(kind).cloned()),
                Secret::Put { value, .. } => drop(k.items.insert(kind.into(), value)),
                Secret::PutNew { value, .. } => drop(k.items.entry(kind.into()).or_insert(value)),
                Secret::Delete => drop(k.items.remove(kind)),
            }
            Ok(None)
        })
    }
}
