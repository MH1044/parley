// publik.rs — Sign in with publik, usage counting, and publik API as one provider option.
// Resolution order: the user's own key > PUBLIK_API_KEY / PUBLIK_API_BASE_URL env > this app's
// credential file > provision on first launch (after the user accepts DISCLOSURE) > the user's own
// key again if provisioning fails.
//
// The reference module from https://publikhq.com/sdk/publik.rs.md (fetched 2026-11-06, read again
// 2026-11-26 for Sign in with publik and usage counting), copied verbatim except APP_SLUG,
// APP_VERSION and the adaptations marked `ADAPTATION n` (1 to 9: docs/modules/06-publik-and-providers.md;
// 10 onwards: docs/modules/21-publik-sign-in.md, Design notes). Keep it close to the reference so
// publik's later versions merge easily; rustfmt leaves this file as it is (see lib.rs).
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Duration;
// ADAPTATION 3: `std::process` is gone with curl: http.rs (reqwest with rustls) carries every
// request, and the key rides only in the Authorization header. `std::io::Write` stays for
// telemetry.json.

pub const APP_SLUG: &str = "parley";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// publik's origin. ADAPTATION 10: the reference reads PUBLIK_ORIGIN (tests only); Parley's tests
/// set PUBLIK_API_BASE_URL instead (see url_in).
pub const ORIGIN: &str = "https://publikhq.com";
pub const DEFAULT_BASE_URL: &str = "https://publikhq.com/api/v1";
/// Ask for a tier, never a vendor model name.
pub const MODELS: [&str; 3] = ["publik-fast", "publik-balanced", "publik-smart"];
/// Show this and get a yes BEFORE provision().
pub const DISCLOSURE: &str = "This app can use publik API for its AI features: no key to paste, priced per use in dollars from a publik balance that starts at $0.00. Linking this computer to a publik account gives $0.05 of free use, once. Your prompts go through publik's servers to the model; you can switch to your own key at any time.";
// Public by design: it can only mint capped keys attributed to this app, and
// every user who builds from source needs it, so it lives in the repo.
const APP_TOKEN: &str = match option_env!("PUBLIK_APP_TOKEN") {
    Some(t) => t,
    None => include_str!("../publik-app-token.txt"),
};
const OS: &str = if cfg!(target_os = "macos") { "macos" } else if cfg!(windows) { "windows" } else { "linux" };
/// "arm64" or "x64", as publik names them; None for any other chip.
fn arch() -> Option<&'static str> { match std::env::consts::ARCH { "aarch64" => Some("arm64"), "x86_64" => Some("x64"), _ => None } }
/// What a request that got no answer says: the reference's own words.
pub const NOT_REACHABLE: &str = "publik is not reachable. Check your connection.";
/// What provisioning says when publik API did not answer (contract §5).
pub const SETUP_UNREACHABLE: &str = "publik API is unreachable right now. Use your own key for now.";

// ADAPTATION 1: the key never reaches the web view. A Provider stays inside this crate's client
// (providers.rs); the interface only ever receives AiStatus, which has no key field, and the debug
// form below names the variant and base URL but never the key.
pub enum Provider {
    Own { base_url: String, api_key: String },
    Publik { base_url: String, api_key: String, credential: Option<Value> },
    NeedsConsent,
}

impl std::fmt::Debug for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Provider::Own { base_url, .. } => f.debug_struct("Own").field("base_url", base_url).finish_non_exhaustive(),
            Provider::Publik { base_url, .. } => f.debug_struct("Publik").field("base_url", base_url).finish_non_exhaustive(),
            Provider::NeedsConsent => f.write_str("NeedsConsent"),
        }
    }
}

// ADAPTATION 6: every function that reads the process environment has an `_in` twin that takes it
// as a PublikEnv, so tests run against a fake server and a temporary credential folder without
// touching the process environment. Provisioning posts to `base_url` when it is set. The default
// is empty values and empty paths, so a literal can end with `..PublikEnv::default()`; with an
// empty `publik_dir` no shared file is read or written.
#[derive(Clone, Default)]
pub struct PublikEnv {
    /// PUBLIK_API_KEY
    pub api_key: Option<String>,
    /// PUBLIK_API_BASE_URL; provisioning, the wallet and usage counting also go there when set
    pub base_url: Option<String>,
    /// PUBLIK_APP_TOKEN at run time (overrides the compiled-in token)
    pub app_token: Option<String>,
    /// credential_path()
    pub credential_path: PathBuf,
    /// publik_dir(): the folder that holds apps/, telemetry.json and consent.json
    pub publik_dir: PathBuf,
    /// DO_NOT_TRACK
    pub do_not_track: Option<String>,
    /// PUBLIK_TELEMETRY
    pub telemetry: Option<String>,
    /// PUBLIK_TELEMETRY_URL (overrides the telemetry URL)
    pub telemetry_url: Option<String>,
    /// PUBLIK_TELEMETRY_INTERVAL_SECONDS: 1 to 86,400, else 1,800 (tests only)
    pub telemetry_interval_seconds: Option<String>,
}

impl PublikEnv {
    pub fn from_process() -> PublikEnv {
        PublikEnv {
            api_key: std::env::var("PUBLIK_API_KEY").ok(),
            base_url: std::env::var("PUBLIK_API_BASE_URL").ok(),
            app_token: std::env::var("PUBLIK_APP_TOKEN").ok(),
            credential_path: credential_path(),
            publik_dir: publik_dir(),
            do_not_track: std::env::var("DO_NOT_TRACK").ok(),
            telemetry: std::env::var("PUBLIK_TELEMETRY").ok(),
            telemetry_url: std::env::var("PUBLIK_TELEMETRY_URL").ok(),
            telemetry_interval_seconds: std::env::var("PUBLIK_TELEMETRY_INTERVAL_SECONDS").ok(),
        }
    }
}

impl std::fmt::Debug for PublikEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PublikEnv")
            .field("api_key", &self.api_key.as_ref().map(|_| "(set)"))
            .field("base_url", &self.base_url)
            .field("app_token", &self.app_token.as_ref().map(|_| "(set)"))
            .field("credential_path", &self.credential_path)
            .field("publik_dir", &self.publik_dir)
            .field("do_not_track", &self.do_not_track)
            .field("telemetry", &self.telemetry)
            .field("telemetry_url", &self.telemetry_url)
            .field("telemetry_interval_seconds", &self.telemetry_interval_seconds)
            .finish()
    }
}

// ADAPTATION 10: the reference builds each publik URL from its origin and a literal path. Parley
// does the same; with PUBLIK_API_BASE_URL set (env.base_url, ADAPTATION 6) the part of the path
// after /api/v1 goes under that base instead, so a test's fake server stands in for publik's API.
fn url_in(env: &PublikEnv, path: &str) -> String {
    match env.base_url.as_deref().map(|b| b.trim_end_matches('/')) {
        Some(base) => format!("{base}{}", path.strip_prefix("/api/v1").unwrap_or(path)),
        None => format!("{ORIGIN}{path}"),
    }
}

/// The origin publik's pages live under: ORIGIN, or PUBLIK_API_BASE_URL without its /api/v1 (ADAPTATION 10).
pub fn origin_in(env: &PublikEnv) -> String {
    match env.base_url.as_deref().map(|b| b.trim_end_matches('/')) {
        Some(base) => base.strip_suffix("/api/v1").unwrap_or(base).to_string(),
        None => ORIGIN.to_string(),
    }
}

/// "Windows PC", "Mac", "Linux PC" or "Android phone": the only device_name ever sent (ADAPTATION 2).
pub fn device_label() -> &'static str {
    if cfg!(target_os = "android") { "Android phone" } else if cfg!(target_os = "macos") { "Mac" } else if cfg!(windows) { "Windows PC" } else { "Linux PC" }
}

/// ~/Library/Application Support/publik, %LOCALAPPDATA%\publik, ~/.config/publik: shared by every publik app.
pub fn publik_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    let base = if cfg!(target_os = "macos") { home.join("Library/Application Support") }
        else if cfg!(windows) { std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or(home.join("AppData/Local")) }
        else { std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or(home.join(".config")) };
    base.join("publik")
}
/// ~/Library/Application Support/publik/apps/<slug>.json, %LOCALAPPDATA%\publik\apps\<slug>.json, ~/.config/publik/apps/<slug>.json
pub fn credential_path() -> PathBuf { publik_dir().join("apps").join(format!("{APP_SLUG}.json")) }

/// A file in the shared publik folder; None when the PublikEnv names no folder (ADAPTATION 6).
fn publik_file(env: &PublikEnv, name: &str) -> Option<PathBuf> {
    (!env.publik_dir.as_os_str().is_empty()).then(|| env.publik_dir.join(name))
}

pub fn read_credential() -> Option<Value> {
    read_credential_in(&PublikEnv::from_process()) // ADAPTATION 6
}

pub fn read_credential_in(env: &PublikEnv) -> Option<Value> {
    // ADAPTATION 6: the credential path comes from the PublikEnv.
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&env.credential_path).ok()?).ok()?;
    v["key"].as_str().filter(|k| k.starts_with("pk_"))?;
    Some(v)
}

pub(crate) fn write_credential_in(env: &PublikEnv, v: &Value) -> Result<(), String> {
    let path = &env.credential_path; // ADAPTATION 6
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(path, serde_json::to_string_pretty(v).unwrap()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// The install is signed in: the credential file holds a key and its claim_state is "claimed",
/// read locally (ADAPTATION 13: Parley keeps the reference's claimed() on disk, so a launch knows
/// it without asking publik).
pub fn signed_in_in(env: &PublikEnv) -> bool {
    read_credential_in(env).is_some_and(|c| claimed(&c))
}
fn claimed(w: &Value) -> bool { w["claim_state"] == "claimed" }

pub fn resolve_provider(user_key: Option<(String, String)>) -> Provider {
    resolve_provider_in(&PublikEnv::from_process(), user_key) // ADAPTATION 6
}

pub fn resolve_provider_in(env: &PublikEnv, user_key: Option<(String, String)>) -> Provider {
    if let Some((base_url, api_key)) = user_key.filter(|(_, k)| !k.is_empty()) {
        return Provider::Own { base_url, api_key };
    }
    // ADAPTATION 6: PUBLIK_API_KEY and PUBLIK_API_BASE_URL come from the PublikEnv.
    if let Some(key) = env.api_key.clone() {
        let base_url = env.base_url.clone().unwrap_or_else(|| DEFAULT_BASE_URL.into());
        return Provider::Publik { base_url, api_key: key, credential: None };
    }
    match read_credential_in(env) {
        Some(c) => Provider::Publik {
            base_url: c["base_url"].as_str().unwrap_or(DEFAULT_BASE_URL).into(),
            api_key: c["key"].as_str().unwrap_or_default().into(),
            credential: Some(c),
        },
        None => Provider::NeedsConsent,
    }
}

/// One request through http.rs; the status code arrives with the JSON body. Err: publik is not reachable.
fn send_json(method: &str, url: &str, key: Option<&str>, body: Option<&Value>, limit: Duration) -> Result<(u16, Value), String> {
    // ADAPTATION 3: reqwest with rustls in place of curl, with curl's time limits. No response at
    // all is the reference's "code 0". The key rides only in the Authorization header.
    let mut headers = Vec::new();
    if let Some(key) = key { headers.push(("authorization".to_string(), format!("Bearer {key}"))); }
    if body.is_some() { headers.push(("content-type".to_string(), "application/json".to_string())); }
    let request = parley_core::env::HttpRequest {
        method: method.into(), url: url.into(), headers,
        body: body.map(|b| serde_json::to_vec(b).expect("a JSON value serialises")).unwrap_or_default(),
    };
    let response = crate::http::send(&request, limit).map_err(|_| NOT_REACHABLE.to_string())?;
    Ok((response.status, serde_json::from_slice(&response.body).unwrap_or(json!({}))))
}

/// POST JSON through http.rs; the status code arrives with the body.
fn post_json(url: &str, body: &Value) -> Result<(u16, Value), String> {
    // ADAPTATION 3: reqwest with rustls in place of curl, with curl's 20 s limit. No response at
    // all is the reference's "code 0".
    let (code, payload) = crate::http::post_json(url, body, Duration::from_secs(20))
        .map_err(|_| SETUP_UNREACHABLE.to_string())?;
    Ok((code, serde_json::from_slice(&payload).unwrap_or(json!({}))))
}

/// Call only after the user accepted DISCLOSURE. Err is a readable message; offer the user's own key then.
pub fn provision(app_version: &str) -> Result<Value, String> {
    provision_in(&PublikEnv::from_process(), app_version, None) // ADAPTATION 6
}

pub fn provision_in(env: &PublikEnv, app_version: &str, device_name: Option<&str>) -> Result<Value, String> {
    provision_reply_in(env, app_version, device_name).map(|(c, _)| c)
}

/// provision_in, with the 200 or 201 body the credential came from: its `wallet` holds the
/// top-up link the status shows before any 402 (ADAPTATION 5).
pub fn provision_reply_in(env: &PublikEnv, app_version: &str, device_name: Option<&str>) -> Result<(Value, Value), String> {
    provision_answer_in(env, app_version, device_name).map_err(|e| e.message)
}

/// A provisioning failure: the reference's message, and publik's status and error.message when it
/// answered (ADAPTATION 12: the sign-in screen words a failed answer its own way).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupError {
    pub message: String,
    pub answered: Option<(u16, Option<String>)>,
}

impl From<String> for SetupError {
    fn from(message: String) -> SetupError { SetupError { message, answered: None } }
}

/// A build with a `pat_` app token (the compiled-in one, or PUBLIK_APP_TOKEN at run time).
pub fn has_app_token_in(env: &PublikEnv) -> bool {
    let runtime = env.app_token.clone().unwrap_or_default(); // ADAPTATION 6
    let token = if runtime.trim().is_empty() { APP_TOKEN.trim() } else { runtime.trim() };
    token.starts_with("pat_")
}

/// provision_reply_in with the failure as a SetupError (ADAPTATION 12).
pub fn provision_answer_in(env: &PublikEnv, app_version: &str, device_name: Option<&str>) -> Result<(Value, Value), SetupError> {
    let runtime = env.app_token.clone().unwrap_or_default(); // ADAPTATION 6
    let token = if runtime.trim().is_empty() { APP_TOKEN.trim() } else { runtime.trim() };
    if !token.starts_with("pat_") { return Err("This build has no publik API app token. Use your own key for now.".to_string().into()); }
    // ADAPTATION 9: `prior` is the credential file as it is, with or without a key, so an install
    // whose key was forgotten by Disconnect keeps its install_id (contract §5, Disconnect).
    let mut prior = std::fs::read_to_string(&env.credential_path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(Value::is_object).unwrap_or(json!({}));
    let mut install_id = prior["install_id"].as_str().map(String::from).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let base = env.base_url.clone().unwrap_or_else(|| DEFAULT_BASE_URL.into()); // ADAPTATION 6
    let mut last = None;
    for _ in 0..2 {
        // ADAPTATION 2: no hostname. ADAPTATION 12: the body module 06 sends, with "arch" as Rust
        // names the processor (contract test 2).
        let mut body = json!({
            "app_token": token, "app_slug": APP_SLUG, "app_version": app_version, "os": OS,
            "arch": std::env::consts::ARCH, "install_id": install_id, "disclosure_version": 1,
            "dialects": ["chat_completions"],
        });
        // ADAPTATION 2: device_name only when the learner turned ai.share_device_name on, and then
        // only device_label(), never the hostname.
        if let Some(name) = device_name { body["device_name"] = json!(name); }
        let url = url_in(env, "/api/v1/installs"); // ADAPTATION 10
        let (code, res) = post_json(&url, &body)?;
        let key = res["key"].as_str().or(if code == 200 { prior["key"].as_str() } else { None }).map(String::from);
        if let (200 | 201, Some(key)) = (code, key) {
            let c = json!({
                // ADAPTATION 6: with no base_url in the answer, the base it posted to.
                "key": key, "base_url": res["base_url"].as_str().unwrap_or(&base),
                "install_id": res["install_id"].as_str().unwrap_or(&install_id), "claim_url": res["claim_url"],
                "claim_state": res["claim_state"].as_str().unwrap_or("anonymous"),
                "add_credit_url": res["wallet"]["add_credit_url"], "cost_sentence": res["disclosure"]["cost"],
                "balance_micros": res["balance_micros"],
            });
            write_credential_in(env, &c)?; // the key reaches disk before anything else sees it
            return Ok((c, res));
        }
        let message = res["error"]["message"].as_str().map(String::from);
        if code == 200 || res["error"]["type"] == "install_revoked" {
            install_id = uuid::Uuid::new_v4().to_string();
            prior = json!({});
            last = Some((code, message));
            continue;
        }
        return Err(SetupError {
            message: message.clone().unwrap_or_else(|| format!("publik API could not set up this computer ({code}). Use your own key for now.")),
            answered: Some((code, message)),
        });
    }
    Err(SetupError { message: "publik API could not set up this computer. Use your own key for now.".into(), answered: last })
}

/// GET /api/v1/wallet: (status, wallet or None, message). Err: publik is not reachable.
pub fn read_wallet_in(env: &PublikEnv, key: &str) -> Result<(u16, Option<Value>, Option<String>), String> {
    let url = url_in(env, "/api/v1/wallet"); // ADAPTATION 10
    let (code, mut b) = send_json("GET", &url, Some(key), None, Duration::from_secs(15))?;
    if code != 200 || !b["claim_state"].is_string() { return Ok((code, None, b["error"]["message"].as_str().map(String::from))); }
    if !b["plan"].is_object() { b["plan"] = json!({ "kind": "none", "label": null }); }
    Ok((code, Some(b), None))
}

/// Builder check, run by the BUILT app: start it with PUBLIK_SELF_TEST=1, print this line, exit.
/// It provisions for real; the builder who runs it is the consent.
pub fn self_test(app_version: &str) -> String {
    self_test_in(&PublikEnv::from_process(), app_version) // ADAPTATION 6
}

pub fn self_test_in(env: &PublikEnv, app_version: &str) -> String {
    // ADAPTATION 11: the reference's wallet read after provisioning; the line keeps the install's
    // first 8 characters (contract test 18), and publik's setup skill reads it by its prefix.
    let result = provision_in(env, app_version, None).and_then(|c| read_wallet_in(env, c["key"].as_str().unwrap_or_default()).and_then(|(code, w, message)| match w {
        Some(_) => Ok(c),
        None => Err(message.unwrap_or_else(|| format!("GET /wallet answered {code}"))),
    }));
    match result {
        Ok(c) => format!("publik self-test: ok {APP_SLUG} {app_version} (install {:.8})", c["install_id"].as_str().unwrap_or("")),
        Err(e) => format!("publik self-test: failed: {e}"),
    }
}

/// First-run card, line 1. Then keep it live from the x-publik-balance header. A new install is $0.00 until it is linked.
pub fn balance_line(micros: Option<i64>, claim_state: &str) -> String {
    let Some(m) = micros else { return String::new() };
    // ADAPTATION 7: format_dollars, so a balance under ten cents is not shown as $0.00.
    let dollars = parley_core::ai::format_dollars(m);
    if m == 0 && claim_state == "anonymous" { format!("{dollars} · link this computer for $0.05 of free use") } else { format!("{dollars} of publik balance") }
}

// ---------- usage counting: the reference's send_event, telemetry_install_id, usage_off and start_telemetry ----------
// ADAPTATION 13: Parley counts only a signed-in install and adds the learner's switch (count_use)
// to the opt-outs; the caller starts the counting once (AiService::start_usage_counting) and the
// thread ends when the caller lets go of `go_on`. Nothing is logged (the reference's
// PUBLIK_TELEMETRY_DEBUG line is left out; Parley writes no log line with a request in it).

/// Whether nothing may be counted now: not signed in, the switch off, or a publik opt-out.
pub fn usage_off_in(env: &PublikEnv, count_use: bool) -> bool {
    if !count_use || !signed_in_in(env) { return true; } // ADAPTATION 13
    let var = |v: &Option<String>| v.as_deref().unwrap_or_default().trim().to_lowercase(); // ADAPTATION 6
    if !["", "0", "false"].contains(&var(&env.do_not_track).as_str()) || ["0", "false", "off"].contains(&var(&env.telemetry).as_str()) { return true; }
    publik_file(env, "consent.json").and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| v["usage"] == false).unwrap_or(false)
}
fn is_uuid_v4(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36 && b.iter().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { *c == b'-' } else { c.is_ascii_hexdigit() })
        && b[14] == b'4' && b"89abAB".contains(&b[19])
}
fn utc_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = ((secs / 86_400) as i64 + 719_468, secs % 86_400); // days since 0000-03-01
    let (era, doe) = (days / 146_097, days % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", yoe + era * 400 + i64::from(month <= 2), month, day, rem / 3600, rem % 3600 / 60, rem % 60)
}
/// One random UUID per computer account, shared by every publik app, in <publik dir>/telemetry.json (mode 0600).
fn telemetry_install_id_in(env: &PublikEnv) -> String {
    let Some(file) = publik_file(env, "telemetry.json") else { return uuid::Uuid::new_v4().to_string() }; // ADAPTATION 6
    let saved = || std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["install_id"].as_str().map(str::to_lowercase)).filter(|id| is_uuid_v4(id));
    if let Some(id) = saved() { return id; }
    let fresh = uuid::Uuid::new_v4().to_string(); // if the file cannot be saved, this ID lasts for this run only
    let _ = std::fs::create_dir_all(&env.publik_dir);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true); // never over another app's file
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
    match options.open(&file) {
        Ok(mut f) => { let _ = writeln!(f, "{}", json!({ "install_id": fresh, "created_at": utc_now() })); fresh }
        Err(_) => saved().unwrap_or(fresh), // another publik app saved its ID first
    }
}
/// One POST /api/v1/telemetry with a 5 s limit, never retried: the status, or None when counting is
/// off or nothing answered (ADAPTATION 13: the result is returned instead of printed).
pub fn send_event_in(env: &PublikEnv, event: &str, count_use: bool) -> Option<u16> {
    if usage_off_in(env, count_use) { return None; }
    let install_id = telemetry_install_id_in(env); // after the opt-out check: no telemetry.json when usage counts are off
    // ADAPTATION 13: the install key of the credential file only (PUBLIK_API_KEY is not this install's key).
    let key = read_credential_in(env).and_then(|c| c["key"].as_str().map(String::from)).filter(|k| k.starts_with("pk_"));
    let mut body = json!({ "v": 1, "app": APP_SLUG, "install_id": install_id, "event": event, "app_version": APP_VERSION.trim_start_matches(['v', 'V']), "os": OS });
    if let Some(a) = arch() { body["arch"] = json!(a); }
    let url = env.telemetry_url.clone().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| url_in(env, "/api/v1/telemetry")); // ADAPTATION 6, 10
    send_json("POST", &url, key.as_deref(), Some(&body), Duration::from_secs(5)).ok().map(|(code, _)| code)
}
/// The time between two active_session events: PUBLIK_TELEMETRY_INTERVAL_SECONDS from 1 to 86,400 (tests only), else 30 minutes.
pub fn telemetry_interval_in(env: &PublikEnv) -> Duration {
    let s: u64 = env.telemetry_interval_seconds.as_deref().and_then(|v| v.parse().ok()).unwrap_or(0); // tests only
    Duration::from_secs(if (1..=86_400).contains(&s) { s } else { 1_800 })
}
/// app_opened now, active_session every interval, on a background thread; never fails the app, never blocks.
/// `count_use` is asked before each event; the thread ends once `go_on` is gone (ADAPTATION 13).
pub fn start_telemetry_in(env: PublikEnv, count_use: Arc<dyn Fn() -> bool + Send + Sync>, go_on: Weak<()>) {
    let interval = telemetry_interval_in(&env);
    std::thread::spawn(move || {
        if go_on.upgrade().is_none() { return; }
        send_event_in(&env, "app_opened", count_use());
        loop {
            std::thread::sleep(interval);
            if go_on.upgrade().is_none() { return; }
            send_event_in(&env, "active_session", count_use());
        }
    });
}

/// A 402 renders its message plus exactly ONE link: this one.
pub fn top_up_url_from_402(body: &Value) -> (String, Option<String>) {
    let e = &body["error"];
    (e["message"].as_str().unwrap_or("Not enough publik API balance.").into(), e["top_up_url"].as_str().map(String::from))
}

// ADAPTATION 15: the reference's inside_url, with the origin passed in (ADAPTATION 6, 10). The page
// to show inside the app, from a 402's `error` or GET /wallet: `plan_embed_url` (the plans, once
// signed in; its ticket lasts 30 minutes, so it is read fresh and never stored), else `embed_url`
// (the sign-in, which offers the plans too). Only a publik page counts: the origin, then the path.
pub fn inside_url_in(origin: &str, e: &Value) -> Option<String> {
    let page = |field: &str, path: &str| {
        e[field]
            .as_str()
            .filter(|u| u.strip_prefix(origin).is_some_and(|rest| rest.starts_with(path)))
            .map(String::from)
    };
    page("plan_embed_url", "/embed/plan/").or_else(|| page("embed_url", "/embed/claim/"))
}

/// The sign-in page of an install, as the reference derives it (ADAPTATION 15): the wallet's
/// `embed_url`, else the credential's, else the claim page with `/claim/` read as `/embed/claim/`.
pub fn embed_url_for_sign_in(wallet: Option<&Value>, credential: &Value) -> Option<String> {
    let text = |v: &Value| v.as_str().map(str::trim).filter(|u| !u.is_empty()).map(String::from);
    wallet
        .and_then(|w| text(&w["embed_url"]))
        .or_else(|| text(&credential["embed_url"]))
        .or_else(|| {
            wallet
                .and_then(|w| text(&w["claim_url"]))
                .or_else(|| text(&credential["claim_url"]))
                .map(|u| u.replacen("/claim/", "/embed/claim/", 1))
        })
}

/// A 402's extras (ADAPTATION 15): the inside page, and the app's credit reason (`error.why` and
/// `error.features`), which are shown above the message.
pub fn credit_offer_in(origin: &str, body: &Value) -> parley_core::ai::CreditOffer {
    let e = &body["error"];
    let text = |v: &Value| v.as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    parley_core::ai::CreditOffer {
        inside_url: inside_url_in(origin, e),
        why: text(&e["why"]),
        features: e["features"]
            .as_array()
            .map(|list| list.iter().filter_map(text).collect())
            .unwrap_or_default(),
    }
}

// ADAPTATION 4: chat, transcription and speech go through one OpenAI-compatible client for the
// three providers (providers.rs). ADAPTATION 5: the x-publik-* status and the error mapping live in
// status.rs and errors.rs.
// ADAPTATION 8: the reference's search() is left out: Parley uses no web search, and its token
// does not list `search`.
// ADAPTATION 14: the reference's gate (ensure_signed_in, gate_screen, ask, GateUi, TerminalUi),
// set_choice and the stored "choice" are left out as code: Parley's gate is the web view's SignIn,
// shown at every launch until the install is signed in, with no way past it (ADR-0018); its steps
// run one command at a time (AiService::sign_in_start), the sign-in and **Get a plan** pages open
// inside the app (the reference's GateUi::sign_in), and signing in chooses no AI provider
// (ADR-0016; invariant I12).
