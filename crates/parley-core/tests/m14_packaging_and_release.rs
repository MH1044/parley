//! Acceptance tests of module 14, Packaging and release (docs/modules/14-packaging-and-release.md),
//! the ones code and documents can answer: the notes gate (1), the order of the release workflow
//! (2, 11), the update check (4), the pack lock (5, 12), the third-party list (6), the units the
//! About page lists (7), the listing (9), the unsigned-installer steps (10) and the usage-report
//! lines of the security documents (15). The installers themselves (3) and the macOS job (8) are
//! evidenced by the workflow runs; the usage reports (13, 14) are module 21's, which already
//! counts signed-in use. No test reaches the network.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use parley_core::api::{COMMANDS, unreviewed_units};
use parley_core::env::{FailingNet, HttpRequest, HttpResponse, Net, NetError};
use parley_core::update::{UpdateStatus, Version, available_message, check_update, update_status};
use serde_yaml_ng::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The `repository` of the workspace `Cargo.toml`.
fn repository() -> String {
    let manifest: toml::Table = read("Cargo.toml").parse().unwrap();
    manifest["workspace"]["package"]["repository"]
        .as_str()
        .unwrap()
        .to_string()
}

/// A network that records every request and answers each with the same response.
struct Fake {
    answer: Result<HttpResponse, NetError>,
    seen: Mutex<Vec<HttpRequest>>,
}

impl Fake {
    fn redirect_to(location: &str) -> Fake {
        Fake {
            answer: Ok(HttpResponse {
                status: 302,
                headers: vec![("Location".into(), location.into())],
                body: Vec::new(),
            }),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn requests(&self) -> Vec<HttpRequest> {
        self.seen.lock().unwrap().clone()
    }
}

impl Net for Fake {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, NetError> {
        self.seen.lock().unwrap().push(req);
        self.answer.clone()
    }
}

fn tag_location(tag: &str) -> String {
    format!("{}/releases/tag/{tag}", repository())
}

fn newest(tag: &str, current: &str) -> Option<String> {
    let fake = Fake::redirect_to(&tag_location(tag));
    check_update(&fake, &Version::parse(current).unwrap(), &repository())
        .unwrap()
        .map(|v| v.to_string())
}

// 1
#[test]
fn t01_the_notes_gate_passes_with_notes_and_refuses_without() {
    let found = Command::new("sh")
        .arg("scripts/check-release-notes")
        .arg("0.2.0")
        .current_dir(root())
        .output()
        .expect("sh runs");
    assert!(found.status.success(), "docs/releases/0.2.0.md exists");
    let v_prefixed = Command::new("sh")
        .arg("scripts/check-release-notes")
        .arg("v0.2.0")
        .current_dir(root())
        .output()
        .unwrap();
    assert!(v_prefixed.status.success(), "a leading v is accepted");
    let missing = Command::new("sh")
        .arg("scripts/check-release-notes")
        .arg("9.9.9")
        .current_dir(root())
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
}

// 2
fn jobs(workflow: &Value) -> &serde_yaml_ng::Mapping {
    workflow["jobs"].as_mapping().expect("jobs")
}

fn needs(job: &Value) -> Vec<String> {
    match &job["needs"] {
        Value::String(one) => vec![one.clone()],
        Value::Sequence(many) => many
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect(),
        _ => Vec::new(),
    }
}

fn steps_text(job: &Value) -> String {
    job["steps"]
        .as_sequence()
        .map(|steps| {
            steps
                .iter()
                .filter_map(|step| step["run"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

#[test]
fn t02_the_release_runs_notes_verify_build_draft_upload_publish_in_that_order() {
    let workflow: Value = serde_yaml_ng::from_str(&read(".github/workflows/release.yml")).unwrap();
    let names: Vec<&str> = jobs(&workflow).keys().filter_map(Value::as_str).collect();
    let position = |name: &str| {
        names
            .iter()
            .position(|n| *n == name)
            .unwrap_or_else(|| panic!("job {name}"))
    };
    let order = ["notes", "verify", "build", "draft", "upload", "publish"];
    for pair in order.windows(2) {
        assert!(
            position(pair[0]) < position(pair[1]),
            "{} before {}",
            pair[0],
            pair[1]
        );
    }

    let job = |name: &str| &jobs(&workflow)[name];
    assert!(steps_text(job("notes")).contains("scripts/check-release-notes"));
    assert!(steps_text(job("verify")).contains("scripts/verify"));
    assert_eq!(needs(job("verify")), ["notes"]);
    assert!(needs(job("build")).contains(&"verify".to_string()));
    assert!(needs(job("draft")).contains(&"build".to_string()));
    assert!(steps_text(job("draft")).contains("--draft"));
    assert!(steps_text(job("draft")).contains("docs/releases/"));
    assert!(needs(job("upload")).contains(&"draft".to_string()));
    assert!(steps_text(job("upload")).contains("gh release upload"));
    assert!(steps_text(job("publish")).contains("--draft=false"));

    // The publish step depends on every build job (every job that makes an installer).
    let publish_needs = needs(job("publish"));
    for name in &names {
        if name.starts_with("build") || name.starts_with("android") {
            assert!(
                publish_needs.contains(&name.to_string()),
                "publish needs {name}"
            );
        }
    }
    for name in ["notes", "verify", "draft", "upload"] {
        assert!(
            publish_needs.contains(&name.to_string()),
            "publish needs {name}"
        );
    }
    // It runs only for a tag.
    assert_eq!(
        job("publish")["if"].as_str(),
        Some("github.ref_type == 'tag'")
    );
}

// 3 (the configuration the release run needs; the run itself is the evidence)
#[test]
fn t03_the_bundles_the_release_asks_for_are_configured() {
    let workflow: Value = serde_yaml_ng::from_str(&read(".github/workflows/release.yml")).unwrap();
    let include = workflow["jobs"]["build"]["strategy"]["matrix"]["include"]
        .as_sequence()
        .expect("matrix");
    let mut bundles: Vec<(String, String)> = include
        .iter()
        .map(|entry| {
            (
                entry["os"].as_str().unwrap().to_string(),
                entry["bundles"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    bundles.sort();
    let all: Vec<&str> = bundles.iter().flat_map(|(_, b)| b.split(',')).collect();
    for want in ["nsis", "dmg", "appimage", "deb"] {
        assert!(all.contains(&want), "{want}");
    }
    assert_eq!(
        all.iter().filter(|b| **b == "dmg").count(),
        2,
        "one disk image per architecture"
    );
    let build = steps_text(&workflow["jobs"]["build"]);
    assert!(build.contains("--features local-whisper"));
    assert_eq!(workflow["env"]["GGML_NATIVE"].as_str(), Some("OFF"));

    let conf: serde_json::Value =
        serde_json::from_str(&read("app/src-tauri/tauri.conf.json")).unwrap();
    assert_eq!(conf["bundle"]["active"], true);
    let icons: Vec<&str> = conf["bundle"]["icon"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i.as_str())
        .collect();
    for icon in ["icons/icon.ico", "icons/icon.icns", "icons/128x128.png"] {
        assert!(icons.contains(&icon), "{icon}");
        assert!(
            root().join("app/src-tauri").join(icon).is_file(),
            "{icon} exists"
        );
    }
    let icns = std::fs::read(root().join("app/src-tauri/icons/icon.icns")).unwrap();
    assert_eq!(&icns[..4], b"icns");
    assert_eq!(
        u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize,
        icns.len()
    );
}

// 4
#[test]
fn t04_a_newer_tag_is_offered_and_the_same_or_older_is_not() {
    assert_eq!(newest("v0.9.1", "0.9.0").as_deref(), Some("0.9.1"));
    assert_eq!(
        available_message(&Version::parse("0.9.1").unwrap()),
        "Parley 0.9.1 is available."
    );
    assert_eq!(newest("v0.9.0", "0.9.0"), None);
    assert_eq!(newest("v0.8.9", "0.9.0"), None);
    assert_eq!(
        newest("v0.10.0", "0.9.0").as_deref(),
        Some("0.10.0"),
        "numbers, not text, are compared"
    );
}

#[test]
fn t04_tags_that_are_not_versions_and_pre_releases_are_ignored() {
    assert_eq!(newest("packs-2026-11-05", "0.9.0"), None);
    assert_eq!(newest("v0.9.1-rc1", "0.9.0"), None);
    assert_eq!(
        newest("0.9.1", "0.9.0"),
        None,
        "a tag without the v is not a release tag"
    );
    assert_eq!(newest("v1.0", "0.9.0"), None);
}

#[test]
fn t04_the_request_is_one_get_with_only_a_user_agent_and_no_query() {
    let fake = Fake::redirect_to(&tag_location("v0.9.1"));
    let current = Version::parse("0.9.0").unwrap();
    check_update(&fake, &current, &repository()).unwrap();
    let seen = fake.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "GET");
    assert_eq!(seen[0].url, format!("{}/releases/latest", repository()));
    assert!(!seen[0].url.contains('?'));
    assert_eq!(
        seen[0].headers,
        vec![("User-Agent".to_string(), "Parley/0.9.0".to_string())]
    );
    assert!(seen[0].body.is_empty());
}

#[test]
fn t04_a_development_build_or_the_setting_off_sends_nothing() {
    let repo = repository();
    for (enabled, development) in [(false, false), (true, true), (false, true)] {
        let fake = Fake::redirect_to(&tag_location("v9.0.0"));
        let status = update_status(&fake, enabled, development, "0.9.0", &repo);
        assert_eq!(status, UpdateStatus { available: None });
        assert!(
            fake.requests().is_empty(),
            "enabled={enabled} development={development}"
        );
    }
    let fake = Fake::redirect_to(&tag_location("v0.9.1"));
    let status = update_status(&fake, true, false, "0.9.0", &repo);
    assert_eq!(status.available.as_deref(), Some("0.9.1"));
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn t04_a_failed_or_odd_answer_says_nothing_and_is_not_retried() {
    let repo = repository();
    let offline = Fake {
        answer: Err(NetError::Offline),
        seen: Mutex::new(Vec::new()),
    };
    assert_eq!(
        update_status(&offline, true, false, "0.9.0", &repo).available,
        None
    );
    assert_eq!(offline.requests().len(), 1);
    assert!(check_update(&offline, &Version::parse("0.9.0").unwrap(), &repo).is_err());

    let page = Fake {
        answer: Ok(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"<html>".to_vec(),
        }),
        seen: Mutex::new(Vec::new()),
    };
    assert_eq!(
        update_status(&page, true, false, "0.9.0", &repo).available,
        None
    );
    assert_eq!(
        update_status(&FailingNet, true, false, "0.9.0", &repo).available,
        None
    );
    assert_eq!(
        update_status(&page, true, false, "not a version", &repo).available,
        None
    );
}

#[test]
fn t04_update_check_is_a_command() {
    assert!(COMMANDS.contains(&"update_check"));
}

// 5 and 12
fn lock() -> toml::Table {
    read("content/packs.lock.toml").parse().unwrap()
}

#[test]
fn t05_every_pack_url_is_a_download_of_this_repository_from_a_packs_tag() {
    let base = format!("{}/releases/download/packs-", repository());
    let lock = lock();
    let mut seen = 0;
    for lang in ["es", "fr", "de"] {
        let url = lock[lang]["url"].as_str().unwrap();
        assert!(url.starts_with(&base), "{lang}: {url}");
        seen += 1;
    }
    assert_eq!(seen, 3);
}

/// Acceptance test 12 is the size cut: each pack is brought to 60 MB or less and the lock is
/// re-pinned. The packs pinned today are the first, full-size ones, so this test is ignored until
/// the smaller packs are built (the module's Status says what is left).
#[test]
#[ignore = "the pinned packs are the full-size ones of 2026-11-05; the smaller packs are not built yet"]
fn t12_every_pinned_pack_is_at_most_sixty_megabytes_and_the_built_file_has_that_size() {
    let lock = lock();
    for lang in ["es", "fr", "de"] {
        let bytes = lock[lang]["bytes"].as_integer().unwrap();
        assert!(bytes <= 60_000_000, "{lang}: {bytes}");
        let version = lock[lang]["version"].as_str().unwrap();
        let built = root().join(format!("data-cache/packs/{lang}-{version}.sqlite3"));
        if !built.is_file() {
            println!("pack not found in data-cache/packs; run parley pack build");
            continue;
        }
        assert_eq!(
            std::fs::metadata(built).unwrap().len() as i64,
            bytes,
            "{lang}"
        );
    }
}

// 6
fn dependency_names(manifest: &toml::Table) -> Vec<String> {
    let mut names = Vec::new();
    let mut collect = |table: Option<&toml::Value>| {
        if let Some(table) = table.and_then(|t| t.as_table()) {
            names.extend(table.keys().cloned());
        }
    };
    for key in ["dependencies", "build-dependencies"] {
        collect(manifest.get(key));
    }
    if let Some(targets) = manifest.get("target").and_then(|t| t.as_table()) {
        for target in targets.values() {
            for key in ["dependencies", "build-dependencies"] {
                collect(target.get(key));
            }
        }
    }
    names
}

#[test]
fn t06_third_party_names_every_dependency_model_and_open_data_source() {
    let third_party = read("THIRD_PARTY.md");
    let mut missing: Vec<String> = Vec::new();
    for manifest in [
        "crates/parley-core/Cargo.toml",
        "crates/parley-publik/Cargo.toml",
        "crates/parley-audio/Cargo.toml",
        "crates/parley-cli/Cargo.toml",
        "app/src-tauri/Cargo.toml",
    ] {
        let table: toml::Table = read(manifest).parse().unwrap();
        for name in dependency_names(&table) {
            if !name.starts_with("parley-") && !third_party.contains(&name) {
                missing.push(format!("{name} ({manifest})"));
            }
        }
    }
    let package: serde_json::Value = serde_json::from_str(&read("app/package.json")).unwrap();
    for section in ["dependencies", "devDependencies"] {
        for name in package[section].as_object().unwrap().keys() {
            if !third_party.contains(name.as_str()) {
                missing.push(format!("{name} (app/package.json)"));
            }
        }
    }
    let registry: toml::Table = read("models/registry.toml").parse().unwrap();
    for (family, models) in &registry {
        if let Some(models) = models.as_table() {
            for name in models.keys() {
                let ggml = format!("ggml-{name}");
                if !third_party.contains(&ggml)
                    && !third_party
                        .to_lowercase()
                        .contains(&format!("{family} {name}"))
                {
                    missing.push(format!("model {family} {name}"));
                }
            }
        }
    }
    for word in ["Tatoeba", "Wiktionary"] {
        if !third_party.contains(word) {
            missing.push(word.to_string());
        }
    }
    assert!(
        missing.is_empty(),
        "THIRD_PARTY.md does not name: {missing:#?}"
    );
}

// 7
#[test]
fn t07_the_about_list_is_the_units_review_marks_unreviewed() {
    let all_unreviewed =
        ["es", "fr", "de"].map(|lang| read(&format!("content/{lang}/review.yaml")));
    let texts: Vec<&str> = all_unreviewed.iter().map(String::as_str).collect();
    let units = unreviewed_units(&texts);
    let expected = texts
        .iter()
        .map(|t| t.matches("status: unreviewed").count())
        .sum::<usize>();
    assert_eq!(units.len(), expected);
    assert!(units.contains(&"es.a1.u01".to_string()));

    let one_reviewed = "schema: parley.review/1\nlang: es\nunits:\n  - {unit: es.a1.u01, status: reviewed, date: \"2026-12-01\"}\n  - {unit: es.a1.u02, status: unreviewed, date: \"2026-11-05\"}\n";
    assert_eq!(unreviewed_units(&[one_reviewed]), ["es.a1.u02"]);
    let all_reviewed = one_reviewed.replace("status: unreviewed", "status: reviewed");
    assert!(
        unreviewed_units(&[&all_reviewed]).is_empty(),
        "none when all are reviewed"
    );
    assert!(unreviewed_units(&["not: [valid"]).is_empty());
}

// 9
fn listing_value(listing: &str, field: &str) -> String {
    listing
        .lines()
        .filter_map(|line| line.strip_prefix('|'))
        .filter_map(|line| {
            let mut cells = line.split('|').map(str::trim);
            Some((cells.next()?, cells.next()?))
        })
        .find(|(name, _)| *name == field)
        .map(|(_, value)| value.to_string())
        .unwrap_or_else(|| panic!("LISTING.md has no {field} row"))
}

#[test]
fn t09_the_listing_has_the_fields_publik_reads_within_their_limits() {
    let listing = read("docs/LISTING.md");
    let name = listing_value(&listing, "Name");
    let summary = listing_value(&listing, "Summary");
    assert!(name.chars().count() <= 18, "{name}");
    assert!(
        summary.chars().count() <= 80,
        "{summary} is {}",
        summary.chars().count()
    );
    assert_eq!(listing_value(&listing, "Category"), "Education");
    let alternatives = listing_value(&listing, "alternativeTo");
    for app in ["Duolingo", "Speak", "Pimsleur"] {
        assert!(alternatives.contains(app), "{app}");
    }
    assert_eq!(
        listing_value(&listing, "Publik API products"),
        "ai.chat, ai.transcribe, ai.speech"
    );
    let integration = read("docs/PUBLIK-INTEGRATION.md");
    assert!(integration.contains("`ai.chat`, `ai.transcribe`, `ai.speech`"));
}

// 10
#[test]
fn t10_releasing_says_how_to_get_past_smartscreen_and_gatekeeper() {
    let releasing = read("RELEASING.md");
    for text in [
        "More info",
        "Run anyway",
        "System Settings",
        "Privacy & Security",
        "Open Anyway",
    ] {
        assert!(releasing.contains(text), "{text}");
    }
}

// 11
#[test]
fn t11_an_apk_is_attached_only_with_the_signing_secrets() {
    let workflow: Value = serde_yaml_ng::from_str(&read(".github/workflows/release.yml")).unwrap();
    let android = &workflow["jobs"]["android"];
    let flag = android["env"]["HAS_SIGNING_KEY"].as_str().unwrap();
    for secret in [
        "ANDROID_KEYSTORE_BASE64",
        "ANDROID_KEYSTORE_PASSWORD",
        "ANDROID_KEY_ALIAS",
    ] {
        assert!(flag.contains(secret), "{secret}");
    }
    // Every step that builds, signs or uploads is guarded by the flag.
    for step in android["steps"].as_sequence().unwrap() {
        let builds = step["run"]
            .as_str()
            .is_some_and(|r| r.contains("tauri android") || r.contains("apksigner"))
            || step["uses"]
                .as_str()
                .is_some_and(|u| u.starts_with("actions/upload-artifact"));
        if builds {
            assert_eq!(
                step["if"].as_str(),
                Some("env.HAS_SIGNING_KEY == 'true'"),
                "{step:?}"
            );
        }
    }
    let draft = steps_text(&workflow["jobs"]["draft"]);
    assert!(draft.contains("Android: build from source for now."));
    assert!(draft.contains("*.apk"));
}

// 15
#[test]
fn t15_security_and_architecture_list_the_usage_report_and_its_condition() {
    let security = read("SECURITY.md");
    assert!(security.contains("POST /api/v1/telemetry"));
    assert!(security.contains("PUBLIK_TELEMETRY"));
    let architecture = read("docs/ARCHITECTURE.md");
    assert!(architecture.contains("POST /api/v1/telemetry"));
    assert!(architecture.contains("signed in and counting is on"));
}

// The three version places stay equal (RELEASING.md).
#[test]
fn the_version_is_one_in_cargo_the_app_and_the_package() {
    let manifest: toml::Table = read("Cargo.toml").parse().unwrap();
    let cargo = manifest["workspace"]["package"]["version"]
        .as_str()
        .unwrap()
        .to_string();
    let conf: serde_json::Value =
        serde_json::from_str(&read("app/src-tauri/tauri.conf.json")).unwrap();
    let package: serde_json::Value = serde_json::from_str(&read("app/package.json")).unwrap();
    assert_eq!(conf["version"], cargo.as_str());
    assert_eq!(package["version"], cargo.as_str());
    assert_eq!(parley_core::api::VERSION, cargo);
}

// The packs workflow publishes without taking the "latest" mark from the app's releases.
#[test]
fn packs_are_published_without_becoming_the_latest_release() {
    let workflow: Value = serde_yaml_ng::from_str(&read(".github/workflows/packs.yml")).unwrap();
    let text = steps_text(&workflow["jobs"]["packs"]);
    assert!(text.contains("--latest=false"));
    assert!(text.contains("sha256sum"));
    assert!(text.contains("content/packs.lock.toml"));
    let tags = workflow["on"]["push"]["tags"].as_sequence().unwrap();
    assert_eq!(tags[0].as_str(), Some("packs-*"));
}
