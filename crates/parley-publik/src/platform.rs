//! Where the publik credential and the learner's own key are kept on each platform (docs/modules/
//! 13-android.md, contract adaptation 3). Desktop keeps the credential in the folder every publik
//! app shares and the own key in the operating system's keychain. Android has neither a shared
//! folder nor a keychain this app can reach, so both live in the app's private storage, where no
//! other app can read them.

use std::path::{Path, PathBuf};

use parley_core::audio::Platform;

use crate::keychain::{FileKeychain, Keychain};
use crate::publik::{self, PublikEnv};

/// Where the credential file is: `<app data>/publik/apps/parley.json` on Android, the contract's
/// `credential_path()` on a computer.
pub fn credential_location(platform: Platform, data_dir: &Path) -> PathBuf {
    match platform {
        Platform::Android => data_dir
            .join("publik")
            .join("apps")
            .join(format!("{}.json", publik::APP_SLUG)),
        _ => publik::credential_path(),
    }
}

/// The folder the credential's `apps/` folder sits in, which also holds `telemetry.json`.
fn publik_folder(platform: Platform, data_dir: &Path) -> PathBuf {
    match platform {
        Platform::Android => data_dir.join("publik"),
        _ => publik::publik_dir(),
    }
}

/// The process environment, with the credential and the shared folder where `platform` keeps them.
pub fn publik_env_for(platform: Platform, data_dir: &Path) -> PublikEnv {
    PublikEnv {
        credential_path: credential_location(platform, data_dir),
        publik_dir: publik_folder(platform, data_dir),
        ..PublikEnv::from_process()
    }
}

/// The only `device_name` ever sent, and only when the learner opted in.
pub fn device_label_for(platform: Platform) -> &'static str {
    match platform {
        Platform::Android => "Android phone",
        Platform::MacOs => "Mac",
        Platform::Windows => "Windows PC",
        Platform::Linux => "Linux PC",
    }
}

/// The own key's store: a private file on Android, the operating system's keychain elsewhere.
pub fn keychain_for(platform: Platform, data_dir: &Path) -> Box<dyn Keychain> {
    #[cfg(not(target_os = "android"))]
    if platform != Platform::Android {
        return Box::new(crate::keychain::OsKeychain);
    }
    let _ = platform;
    Box::new(FileKeychain::new(data_dir))
}
