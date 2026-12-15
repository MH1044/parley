//! Where the learner's own key lives (docs/ARCHITECTURE.md §4): the operating system's keychain on
//! desktop (Windows Credential Manager, macOS Keychain, the Secret Service on Linux), never
//! `settings.json`, a backup, a log or anything the interface receives (invariant I1).
//!
//! Errors are short descriptions without the secret.

use std::sync::{Arc, Mutex, PoisonError};

/// A slot for one secret.
pub trait Keychain: Send {
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, secret: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

/// The keychain entry's service name.
pub const SERVICE: &str = "org.parley.app";
/// The keychain entry's user name.
pub const USER: &str = "own_key";

/// The operating system's keychain: service `org.parley.app`, user `own_key`. Not built for
/// Android, which keeps the key in a private file instead ([`FileKeychain`]).
#[cfg(not(target_os = "android"))]
#[derive(Debug, Default, Clone, Copy)]
pub struct OsKeychain;

#[cfg(not(target_os = "android"))]
fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, USER).map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
impl Keychain for OsKeychain {
    fn get(&self) -> Result<Option<String>, String> {
        match entry()?.get_password() {
            Ok(secret) => Ok(Some(secret).filter(|s| !s.is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, secret: &str) -> Result<(), String> {
        entry()?.set_password(secret).map_err(|e| e.to_string())
    }

    fn delete(&self) -> Result<(), String> {
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Where the own key lives on Android, which has no keychain this app can reach: one JSON file in
/// the app's private storage (`<app data>/secrets/own-key.json`, mode 0600 where the system has
/// modes). Other apps cannot read that folder, and `settings.json`, backups and logs never hold it.
#[derive(Debug, Clone)]
pub struct FileKeychain {
    path: std::path::PathBuf,
}

impl FileKeychain {
    /// The file under `data_dir`.
    pub fn new(data_dir: &std::path::Path) -> FileKeychain {
        FileKeychain {
            path: data_dir.join("secrets").join("own-key.json"),
        }
    }

    /// The file's path.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

fn io_text(e: &std::io::Error) -> String {
    e.kind().to_string()
}

impl Keychain for FileKeychain {
    fn get(&self) -> Result<Option<String>, String> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_text(&e)),
        };
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| "the key file is damaged".to_string())?;
        Ok(value
            .get("own_key")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .filter(|s| !s.is_empty()))
    }

    fn set(&self, secret: &str) -> Result<(), String> {
        use std::io::Write;
        let dir = self.path.parent().ok_or("no folder")?;
        std::fs::create_dir_all(dir).map_err(|e| io_text(&e))?;
        let tmp = self.path.with_extension("json.part");
        let _ = std::fs::remove_file(&tmp);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let body = serde_json::json!({ "own_key": secret }).to_string();
        let written = options.open(&tmp).and_then(|mut file| {
            file.write_all(body.as_bytes())
                .and_then(|()| file.sync_all())
        });
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(io_text(&e));
        }
        std::fs::rename(&tmp, &self.path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            io_text(&e)
        })
    }

    fn delete(&self) -> Result<(), String> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_text(&e)),
        }
    }
}

/// A keychain in memory, for tests; clones share one slot.
#[derive(Clone, Default)]
pub struct MemoryKeychain {
    slot: Arc<Mutex<Option<String>>>,
}

impl MemoryKeychain {
    /// What the slot holds.
    pub fn secret(&self) -> Option<String> {
        self.slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Keychain for MemoryKeychain {
    fn get(&self) -> Result<Option<String>, String> {
        Ok(self.secret())
    }

    fn set(&self, secret: &str) -> Result<(), String> {
        *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(secret.to_string());
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_of_a_memory_keychain_share_one_slot() {
        let keychain = MemoryKeychain::default();
        let view = keychain.clone();
        assert_eq!(keychain.get(), Ok(None));
        keychain.set("pk_live_a").unwrap();
        assert_eq!(view.secret().as_deref(), Some("pk_live_a"));
        view.delete().unwrap();
        assert_eq!(keychain.get(), Ok(None));
    }
}
