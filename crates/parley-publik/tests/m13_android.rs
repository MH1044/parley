//! Module 13 (docs/modules/13-android.md): where the credential and the own key live on Android,
//! and the device name. The platform is a parameter, so these run on the desktop runners; the fake
//! server of `fake.rs` stands in for publik, and no test reaches the network.

mod fake;

use std::path::Path;
use std::time::Duration;

use fake::{Fake, Reply};
use parley_core::audio::Platform;
use parley_core::env::SplitMix64;
use parley_core::settings::AiSettings;
use parley_publik::keychain::{FileKeychain, Keychain};
use parley_publik::platform::{
    credential_location, device_label_for, keychain_for, publik_env_for,
};
use parley_publik::publik::{self, PublikEnv};
use parley_publik::service::{AiService, AiServiceConfig, OwnKeyInput};
use serde_json::Value;

const OWN_KEY: &str = "sk-android-own-key";

/// Acceptance 2: on Android the credential is `<app data>/publik/apps/parley.json`; on a computer
/// it is the contract's `credential_path()`.
#[test]
fn t02_credential_location() {
    let data = Path::new("app-data");
    assert_eq!(
        credential_location(Platform::Android, data),
        data.join("publik").join("apps").join("parley.json")
    );
    for desktop in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        assert_eq!(
            credential_location(desktop, data),
            publik::credential_path()
        );
    }
    let env = publik_env_for(Platform::Android, data);
    assert_eq!(env.publik_dir, data.join("publik"));
    assert_eq!(
        env.credential_path,
        data.join("publik").join("apps").join("parley.json")
    );
}

/// Acceptance 3: with `Platform::Android` the own key is written to `secrets/own-key.json` (mode
/// 0600 where there are modes), and no setting holds it.
#[test]
fn t03_the_own_key_is_kept_in_a_private_file() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().to_path_buf();
    let mut service = AiService::new(AiServiceConfig {
        data_dir: data.clone(),
        publik: PublikEnv::default(),
        keychain: keychain_for(Platform::Android, &data),
        rng: Box::new(SplitMix64::new(13)),
        backoff: [Duration::ZERO; 2],
        app_version: "0.0.0".into(),
    });
    let mut ai = AiSettings::default();
    let status = service
        .set_own_key(
            &mut ai,
            &OwnKeyInput {
                base_url: "https://api.example.invalid/v1".into(),
                key: OWN_KEY.into(),
                chat_model: "model".into(),
                transcribe_model: None,
                speech_model: None,
                speech_voice: None,
            },
        )
        .expect("the key is kept");
    assert!(status.own_key_stored);

    let file = data.join("secrets").join("own-key.json");
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored["own_key"], OWN_KEY);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert!(!serde_json::to_string(&ai).unwrap().contains(OWN_KEY));
    assert!(
        !serde_json::to_string(&parley_core::settings::Settings::default())
            .unwrap()
            .contains(OWN_KEY)
    );
    // The status the interface sees has no key either.
    assert!(!serde_json::to_string(&status).unwrap().contains(OWN_KEY));
}

/// The private file reads back, replaces the key, and goes away with it.
#[test]
fn the_file_keychain_reads_replaces_and_deletes() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = FileKeychain::new(dir.path());
    assert_eq!(keychain.get(), Ok(None));
    keychain.set("a").unwrap();
    keychain.set("b").unwrap();
    assert_eq!(keychain.get(), Ok(Some("b".to_string())));
    assert!(
        !keychain.path().with_extension("json.part").exists(),
        "no half-written file is left"
    );
    keychain.delete().unwrap();
    keychain.delete().unwrap();
    assert_eq!(keychain.get(), Ok(None));
    std::fs::create_dir_all(keychain.path().parent().unwrap()).unwrap();
    std::fs::write(keychain.path(), "{").unwrap();
    let error = keychain.get().unwrap_err();
    assert!(!error.contains('{'));
}

/// Acceptance 4: the provisioning body has no `device_name` unless the learner opted in, and then
/// it is exactly "Android phone"; the credential is written where Android keeps it.
#[test]
fn t04_device_name_is_android_phone_only_on_opt_in() {
    assert_eq!(device_label_for(Platform::Android), "Android phone");
    for share in [false, true] {
        let fake = Fake::start();
        fake.on(
            "POST",
            "/installs",
            Reply::fixture("http/201-installs.json", &fake.url()),
        );
        let dir = tempfile::tempdir().unwrap();
        let env = PublikEnv {
            base_url: Some(fake.url()),
            app_token: Some("pat_parley_test".into()),
            api_key: None,
            ..publik_env_for(Platform::Android, dir.path())
        };
        let label = share.then(|| device_label_for(Platform::Android));
        publik::provision_in(&env, "0.1.0", label).expect("provisions");
        let body = fake.requests_to("POST", "/installs")[0].json();
        assert_eq!(
            body.get("device_name").and_then(Value::as_str),
            label,
            "share = {share}"
        );
        assert!(
            dir.path()
                .join("publik")
                .join("apps")
                .join("parley.json")
                .is_file()
        );
    }
}
