//! Parley's AI client crate (docs/modules/06-publik-and-providers.md; docs/PUBLIK-INTEGRATION.md;
//! docs/PUBLIK-CONTRACT.md).
//!
//! - [`publik`]: the publik API reference module, copied verbatim except the slug, the version and
//!   the marked adaptations; the app token `publik-app-token.txt`, public by design, sits next to
//!   this crate's Cargo.toml.
//! - [`http`]: the transport (reqwest with rustls, server-sent events), and the desktop app's real
//!   network for pack downloads.
//! - [`providers`]: one OpenAI-compatible client for publik API, the learner's own key and a local
//!   model server, implementing `parley_core::ai::AiClient`.
//! - [`status`] and [`errors`]: the status object and the error mapping.
//! - [`keychain`]: the own key in the operating system's keychain.
//! - [`platform`]: where the credential and the own key live on each platform (Android keeps both in
//!   the app's private storage).
//! - [`service`]: everything the desktop app's `ai_*` commands do.
//! - [`proof`]: `parley publik proof`, the maintainer's one real call.
//!
//! No key ever leaves this crate toward the interface: the interface receives `AiStatus`, which has
//! no key field (invariant I1).

pub mod errors;
pub mod http;
pub mod keychain;
pub mod platform;
pub mod proof;
pub mod providers;
// Kept in the reference's own layout, so publik's later versions merge line by line.
#[rustfmt::skip]
pub mod publik;
pub mod service;
pub mod status;

use std::ffi::OsStr;

pub use publik::PublikEnv;

/// The built-app self-test (contract §3): None when `var` is None; otherwise
/// Some(self_test_in(env, version)), the one line
/// "publik self-test: ok parley <version> (install <8 chars>)" or "publik self-test: failed: <message>".
pub fn startup_self_test_in(env: &PublikEnv, var: Option<&OsStr>, version: &str) -> Option<String> {
    var.map(|_| publik::self_test_in(env, version))
}

/// The same with `PublikEnv::from_process()`, read only when `var` is Some.
pub fn startup_self_test(var: Option<&OsStr>, version: &str) -> Option<String> {
    var.map(|_| publik::self_test_in(&PublikEnv::from_process(), version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::test_server::{Reply, serve};

    fn env(base_url: &str, dir: &std::path::Path, token: &str) -> PublikEnv {
        PublikEnv {
            api_key: None,
            base_url: Some(base_url.into()),
            app_token: Some(token.into()),
            credential_path: dir.join("publik").join("apps").join("parley.json"),
            ..PublikEnv::default()
        }
    }

    const CREATED: &str = r#"{"key":"pk_live_a","base_url":"{BASE}/api/v1","install_id":"5f0c8a52-6e0b-4c55-9a3e-2a3f1d9b7c11","claim_state":"anonymous","balance_micros":0}"#;

    #[test]
    fn the_self_test_prints_one_line_and_runs_only_when_asked() {
        let server = serve(vec![
            Reply::json(201, CREATED),
            Reply::json(
                200,
                r#"{"balance_micros":0,"claim_state":"anonymous","claim_url":"https://example.invalid/c"}"#,
            ),
            Reply::json(503, ""),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let env = env(&server.url("/api/v1"), dir.path(), "pat_parley_test");
        assert_eq!(startup_self_test_in(&env, None, "0.1.0"), None);
        assert!(server.requests().is_empty());
        assert_eq!(
            startup_self_test_in(&env, Some(OsStr::new("1")), "0.1.0").as_deref(),
            Some("publik self-test: ok parley 0.1.0 (install 5f0c8a52)")
        );
        let seen = server.requests();
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("POST", "/api/v1/installs")
        );
        assert_eq!(
            (seen[1].method.as_str(), seen[1].path.as_str()),
            ("GET", "/api/v1/wallet")
        );
        assert_eq!(seen[1].header("authorization"), Some("Bearer pk_live_a"));
        std::fs::remove_file(&env.credential_path).unwrap();
        assert_eq!(
            startup_self_test_in(&env, Some(OsStr::new("1")), "0.1.0").as_deref(),
            Some(
                "publik self-test: failed: publik API could not set up this computer (503). Use your own key for now."
            )
        );
        let no_token = PublikEnv {
            app_token: Some("none".into()),
            ..env
        };
        assert_eq!(
            startup_self_test_in(&no_token, Some(OsStr::new("1")), "0.1.0").as_deref(),
            Some(
                "publik self-test: failed: This build has no publik API app token. Use your own key for now."
            )
        );
        assert_eq!(server.requests().len(), 3);
    }

    #[test]
    fn the_self_test_fails_with_the_wallet_s_message_or_its_status() {
        for (wallet, line) in [
            (
                Reply::json(401, r#"{"error":{"message":"bad key"}}"#),
                "publik self-test: failed: bad key",
            ),
            (
                Reply::json(401, "{}"),
                "publik self-test: failed: GET /wallet answered 401",
            ),
            (
                Reply::json(200, r#"{"balance_micros":0}"#),
                "publik self-test: failed: GET /wallet answered 200",
            ),
        ] {
            let server = serve(vec![Reply::json(201, CREATED), wallet]);
            let dir = tempfile::tempdir().unwrap();
            let env = env(&server.url("/api/v1"), dir.path(), "pat_parley_test");
            assert_eq!(publik::self_test_in(&env, "0.1.0"), line);
        }
        let dir = tempfile::tempdir().unwrap();
        let server = serve(vec![Reply::json(201, CREATED)]);
        let env = env(&server.url("/api/v1"), dir.path(), "pat_parley_test");
        // The server stops listening after its one reply: the wallet read finds nothing.
        assert_eq!(
            publik::self_test_in(&env, "0.1.0"),
            "publik self-test: failed: publik is not reachable. Check your connection."
        );
    }

    /// A signed-in install's environment under `dir`, sending to `base_url`.
    fn counting_env(base_url: &str, dir: &std::path::Path) -> PublikEnv {
        let env = PublikEnv {
            publik_dir: dir.join("publik"),
            ..env(base_url, dir, "pat_parley_test")
        };
        std::fs::create_dir_all(env.credential_path.parent().unwrap()).unwrap();
        std::fs::write(
            &env.credential_path,
            r#"{"key":"pk_live_a","claim_state":"claimed"}"#,
        )
        .unwrap();
        env
    }

    #[test]
    fn counting_is_off_unless_signed_in_switched_on_and_not_opted_out() {
        let dir = tempfile::tempdir().unwrap();
        let env = counting_env("http://127.0.0.1:9/api/v1", dir.path());
        assert!(!publik::usage_off_in(&env, true));
        assert!(publik::usage_off_in(&env, false), "the switch");
        for (value, off) in [
            ("1", true),
            ("true", true),
            ("yes", true),
            ("", false),
            ("0", false),
            ("false", false),
            (" FALSE ", false),
        ] {
            let e = PublikEnv {
                do_not_track: Some(value.into()),
                ..env.clone()
            };
            assert_eq!(
                publik::usage_off_in(&e, true),
                off,
                "DO_NOT_TRACK={value:?}"
            );
        }
        for (value, off) in [("0", true), ("false", true), ("off", true), ("1", false)] {
            let e = PublikEnv {
                telemetry: Some(value.into()),
                ..env.clone()
            };
            assert_eq!(
                publik::usage_off_in(&e, true),
                off,
                "PUBLIK_TELEMETRY={value:?}"
            );
        }
        std::fs::write(env.publik_dir.join("consent.json"), r#"{"usage": false}"#).unwrap();
        assert!(publik::usage_off_in(&env, true), "consent.json");
        std::fs::write(env.publik_dir.join("consent.json"), r#"{"usage": true}"#).unwrap();
        assert!(!publik::usage_off_in(&env, true));
        std::fs::write(
            &env.credential_path,
            r#"{"key":"pk_live_a","claim_state":"anonymous"}"#,
        )
        .unwrap();
        assert!(publik::usage_off_in(&env, true), "not signed in");
        std::fs::write(&env.credential_path, r#"{"claim_state":"claimed"}"#).unwrap();
        assert!(publik::usage_off_in(&env, true), "no key: disconnected");
        assert!(
            publik::send_event_in(&env, "app_opened", true).is_none(),
            "nothing is sent"
        );
        assert!(!env.publik_dir.join("telemetry.json").exists());
        assert_eq!(
            publik::telemetry_interval_in(&env),
            std::time::Duration::from_secs(1800)
        );
        for (value, seconds) in [
            ("1", 1),
            ("86400", 86_400),
            ("0", 1800),
            ("86401", 1800),
            ("x", 1800),
        ] {
            let e = PublikEnv {
                telemetry_interval_seconds: Some(value.into()),
                ..env.clone()
            };
            assert_eq!(
                publik::telemetry_interval_in(&e),
                std::time::Duration::from_secs(seconds),
                "{value}"
            );
        }
    }

    #[test]
    fn an_event_carries_the_reference_fields_and_the_shared_install_id() {
        let server = serve(vec![
            Reply::json(202, "{}"),
            Reply::json(202, "{}"),
            Reply::json(500, "{}"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let env = counting_env(&server.url("/api/v1"), dir.path());
        assert_eq!(publik::send_event_in(&env, "app_opened", true), Some(202));
        let saved: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(env.publik_dir.join("telemetry.json")).unwrap(),
        )
        .unwrap();
        let id = saved["install_id"].as_str().unwrap().to_string();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        let before = std::fs::read(env.publik_dir.join("telemetry.json")).unwrap();
        assert_eq!(
            publik::send_event_in(&env, "active_session", true),
            Some(202)
        );
        assert_eq!(
            std::fs::read(env.publik_dir.join("telemetry.json")).unwrap(),
            before,
            "never rewritten"
        );
        assert_eq!(
            publik::send_event_in(&env, "active_session", true),
            Some(500)
        );
        let seen = server.requests();
        assert_eq!(seen.len(), 3);
        let mut bodies = Vec::new();
        for request in &seen {
            assert_eq!(
                (request.method.as_str(), request.path.as_str()),
                ("POST", "/api/v1/telemetry")
            );
            assert_eq!(request.header("authorization"), Some("Bearer pk_live_a"));
            bodies.push(serde_json::from_slice::<serde_json::Value>(&request.body).unwrap());
        }
        let mut expected = serde_json::json!({
            "v": 1, "app": "parley", "install_id": id, "event": "app_opened",
            "app_version": parley_core::api::VERSION.trim_start_matches('v'),
            "os": if cfg!(target_os = "macos") { "macos" } else if cfg!(windows) { "windows" } else { "linux" },
        });
        match std::env::consts::ARCH {
            "x86_64" => expected["arch"] = serde_json::json!("x64"),
            "aarch64" => expected["arch"] = serde_json::json!("arm64"),
            _ => {}
        }
        assert_eq!(bodies[0], expected);
        expected["event"] = serde_json::json!("active_session");
        assert_eq!(bodies[1], expected);

        // Another app's file with an ID that is not a UUID v4 is not used, and not replaced.
        std::fs::write(
            env.publik_dir.join("telemetry.json"),
            r#"{"install_id":"abc"}"#,
        )
        .unwrap();
        let server = serve(vec![Reply::json(202, "{}")]);
        let other = PublikEnv {
            telemetry_url: Some(server.url("/elsewhere")),
            ..env.clone()
        };
        assert_eq!(publik::send_event_in(&other, "app_opened", true), Some(202));
        let seen = server.requests();
        assert_eq!(seen[0].path, "/elsewhere");
        let body: serde_json::Value = serde_json::from_slice(&seen[0].body).unwrap();
        assert_ne!(body["install_id"], "abc");
        assert_eq!(
            std::fs::read_to_string(env.publik_dir.join("telemetry.json")).unwrap(),
            r#"{"install_id":"abc"}"#
        );
    }

    #[test]
    fn the_credential_is_written_before_provision_returns_and_names_no_device_by_default() {
        let server = serve(vec![Reply::json(
            201,
            r#"{"key":"pk_live_a","install_id":"i-1","claim_url":"https://example.invalid/c","claim_state":"anonymous","balance_micros":0,"wallet":{"add_credit_url":"https://example.invalid/a"},"disclosure":{"cost":"Cheap."}}"#,
        )]);
        let dir = tempfile::tempdir().unwrap();
        let env = env(&server.url("/api/v1"), dir.path(), "pat_parley_test");
        let credential = publik::provision_in(&env, "0.1.0", None).unwrap();
        let on_disk: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&env.credential_path).unwrap()).unwrap();
        assert_eq!(on_disk, credential);
        assert_eq!(credential["base_url"], server.url("/api/v1"));
        assert_eq!(credential["cost_sentence"], "Cheap.");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&env.credential_path)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let body: serde_json::Value = serde_json::from_slice(&server.requests()[0].body).unwrap();
        assert!(body.get("device_name").is_none());
        assert_eq!(body["app_token"], "pat_parley_test");
        assert_eq!(body["dialects"], serde_json::json!(["chat_completions"]));
        assert!(matches!(
            publik::resolve_provider_in(&env, None),
            publik::Provider::Publik { .. }
        ));
        let debug = format!("{:?}", publik::resolve_provider_in(&env, None));
        assert!(!debug.contains("pk_live_a"));
        assert!(matches!(
            publik::resolve_provider_in(
                &env,
                Some(("https://own.example.invalid".into(), "sk".into()))
            ),
            publik::Provider::Own { .. }
        ));
    }

    #[test]
    fn the_balance_line_writes_small_amounts_in_full() {
        assert_eq!(publik::balance_line(None, "anonymous"), "");
        assert_eq!(
            publik::balance_line(Some(0), "anonymous"),
            "$0.00 · link this computer for $0.05 of free use"
        );
        assert_eq!(
            publik::balance_line(Some(0), "claimed"),
            "$0.00 of publik balance"
        );
        assert_eq!(
            publik::balance_line(Some(49_000), "claimed"),
            "$0.049 of publik balance"
        );
        assert_eq!(
            publik::balance_line(Some(3_120_000), "anonymous"),
            "$3.12 of publik balance"
        );
        assert_eq!(
            publik::device_label(),
            if cfg!(windows) {
                "Windows PC"
            } else if cfg!(target_os = "macos") {
                "Mac"
            } else {
                "Linux PC"
            }
        );
    }
}
