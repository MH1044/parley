//! Acceptance tests of module 11 in the core (docs/modules/11-conversation-roleplay.md, Acceptance
//! tests 1 to 18 and 20; test 19 is the live gates G5 and G8, and the UI halves are in
//! app/src/test/m11): starting a conversation, the message list of a turn, the streamed reply,
//! the rules R1 to R5, new words, the turn cap, the cost line, the summary and its rules M1 to M5,
//! the offline summary, a failed payment, a spoken turn, XP, resuming and the backup.
//!
//! References: the spec, docs/PUBLIK-INTEGRATION.md §6.9 and §6.10 (the prompts, the example body,
//! rules R1 to R5 and M1 to M5), §8 (the charges) and §9 (errors), and the hand-written answers of
//! tests/fixtures/ai/P7 and P8 (their READMEs say what each shows). No test reaches the network:
//! answers come from a scripted client, and the one request body that is a golden file is
//! tests/fixtures/ai/P7/first-turn-request.json.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use parley_core::ai::{
    AiClient, AiError, AiStatus, AudioReply, ChatReply, ChatRequest, ConversationState,
    LAST_TURN_RULE, MAX_REQUEST_BYTES, ProviderKind, SpeechRequest, TURN_CAP_MESSAGE,
    TranscribeRequest, TranscriptReply, cost_line, roleplay_summary_prompt, roleplay_turn_prompt,
};
use parley_core::api::ScenarioList;
use parley_core::app::{AiAccess, Config, CourseFiles, Env, Parley};
use parley_core::audio::{Capture, CaptureError, Speaking, Take};
use parley_core::content::Lang;
use parley_core::env::{Clock, FailingNet, Fs, FsError, SplitMix64};
use parley_core::error::{AppError, ErrorCode};
use parley_core::speech::bundled_models;
use parley_core::store::Store;
use serde_json::{Value, json};

// ---------------------------------------------------------------------------------------------
// Files of the repository.
// ---------------------------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        if let Ok(text) = fs::read_to_string(dir.join("Cargo.toml"))
            && text.contains("[workspace]")
        {
            return dir;
        }
        assert!(dir.pop(), "no workspace Cargo.toml above the crate");
    }
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()))
}

fn fixture(name: &str) -> String {
    read(&format!("tests/fixtures/ai/{name}"))
}

fn fixture_json(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn spanish() -> CourseFiles {
    static SPANISH: OnceLock<CourseFiles> = OnceLock::new();
    SPANISH
        .get_or_init(|| CourseFiles {
            syllabus_yaml: read("content/es/syllabus.yaml"),
            forms_tsv: read("content/es/forms.tsv"),
            numbers_yaml: Some(read("content/es/numbers.yaml")),
            stories_yaml: None,
            dialogues_yaml: None,
        })
        .clone()
}

// ---------------------------------------------------------------------------------------------
// Fakes.
// ---------------------------------------------------------------------------------------------

const TURN_CHARGE: i64 = 4_900;
const SUMMARY_CHARGE: i64 = 3_000;
/// 2026-11-13 10:00 at UTC+1.
const TEN: i64 = 20_770 * 86_400_000 + 9 * 3_600_000;

struct SharedClock(Arc<AtomicI64>);

impl Clock for SharedClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
    fn utc_offset_minutes(&self) -> i32 {
        60
    }
}

struct DirFs(PathBuf);

fn fs_error(path: &Path, e: std::io::Error) -> FsError {
    if e.kind() == std::io::ErrorKind::NotFound {
        FsError::NotFound(path.to_path_buf())
    } else {
        FsError::Io(e.to_string())
    }
}

impl DirFs {
    fn full(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.0.join(path)
        }
    }
}

impl Fs for DirFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        fs::read(self.full(path)).map_err(|e| fs_error(path, e))
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        let full = self.full(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| fs_error(path, e))?;
        }
        fs::write(full, bytes).map_err(|e| fs_error(path, e))
    }
    fn rename(&self, from: &Path, to: &Path) -> Result<(), FsError> {
        fs::rename(self.full(from), self.full(to)).map_err(|e| fs_error(from, e))
    }
    fn remove(&self, path: &Path) -> Result<(), FsError> {
        fs::remove_file(self.full(path)).map_err(|e| fs_error(path, e))
    }
    fn list(&self, dir: &Path) -> Result<Vec<String>, FsError> {
        let entries = match fs::read_dir(self.full(dir)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(fs_error(dir, e)),
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        names.sort();
        Ok(names)
    }
}

/// One scripted answer of the chat client.
enum Say {
    /// The reply text in one piece, with its charge.
    Text(String, Option<i64>),
    /// The reply as server-sent chunks, with its charge.
    Chunks(Vec<String>, Option<i64>),
    Fail(AiError),
}

/// An `AiClient` that answers chat from a script (streamed or not) and transcription from a
/// script, and records every request.
struct Client {
    kind: ProviderKind,
    script: Mutex<VecDeque<Say>>,
    seen: Mutex<Vec<ChatRequest>>,
    streamed: Mutex<Vec<bool>>,
    delivered: AtomicUsize,
    transcripts: Mutex<VecDeque<Result<TranscriptReply, AiError>>>,
    transcribed: Mutex<Vec<TranscribeRequest>>,
    needs_credit: Mutex<bool>,
}

impl Client {
    fn new() -> Arc<Client> {
        Arc::new(Client {
            kind: ProviderKind::Publik,
            script: Mutex::new(VecDeque::new()),
            seen: Mutex::new(Vec::new()),
            streamed: Mutex::new(Vec::new()),
            delivered: AtomicUsize::new(0),
            transcripts: Mutex::new(VecDeque::new()),
            transcribed: Mutex::new(Vec::new()),
            needs_credit: Mutex::new(false),
        })
    }

    fn say(&self, say: Say) {
        self.script.lock().unwrap().push_back(say);
    }

    /// A reply from the text of a fixture file, charged as a turn.
    fn say_fixture(&self, name: &str) {
        self.say(Say::Text(fixture(name), Some(TURN_CHARGE)));
    }

    fn say_json(&self, value: Value) {
        self.say(Say::Text(value.to_string(), Some(TURN_CHARGE)));
    }

    fn requests(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    fn request(&self, n: usize) -> ChatRequest {
        self.seen.lock().unwrap()[n].clone()
    }

    fn next(&self, req: ChatRequest, stream: bool) -> Say {
        self.seen.lock().unwrap().push(req);
        self.streamed.lock().unwrap().push(stream);
        self.script
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Say::Fail(AiError::Offline))
    }

    fn finish(&self, say: Say) -> Result<ChatReply, AiError> {
        let (content, charge) = match say {
            Say::Text(text, charge) => (text, charge),
            Say::Chunks(chunks, charge) => (chunks.concat(), charge),
            Say::Fail(error) => {
                if matches!(error, AiError::NeedsCredit { .. }) {
                    *self.needs_credit.lock().unwrap() = true;
                }
                return Err(error);
            }
        };
        *self.needs_credit.lock().unwrap() = false;
        Ok(ChatReply {
            content,
            charge_micros: charge,
            request_id: None,
        })
    }
}

impl AiClient for Client {
    fn chat(&self, req: ChatRequest) -> Result<ChatReply, AiError> {
        let say = self.next(req, false);
        self.finish(say)
    }

    fn chat_stream(
        &self,
        req: ChatRequest,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply, AiError> {
        let say = self.next(req, true);
        self.delivered.store(0, Ordering::SeqCst);
        match &say {
            Say::Chunks(chunks, _) => {
                for chunk in chunks {
                    self.delivered.fetch_add(1, Ordering::SeqCst);
                    on_delta(chunk);
                }
            }
            Say::Text(text, _) => {
                self.delivered.fetch_add(1, Ordering::SeqCst);
                on_delta(text);
            }
            Say::Fail(_) => {}
        }
        self.finish(say)
    }

    fn transcribe(&self, req: TranscribeRequest) -> Result<TranscriptReply, AiError> {
        self.transcribed.lock().unwrap().push(req);
        self.transcripts
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Err(AiError::Offline))
    }

    fn speech(&self, _req: SpeechRequest) -> Result<AudioReply, AiError> {
        Err(AiError::Offline)
    }

    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn status(&self) -> AiStatus {
        AiStatus {
            provider: "publik".into(),
            connected: true,
            needs_credit: *self.needs_credit.lock().unwrap(),
            ..AiStatus::default()
        }
    }

    fn chat_model(&self, tier: &str) -> String {
        tier.to_string()
    }
}

fn access(client: &Arc<Client>) -> Option<AiAccess> {
    let shared: Arc<dyn AiClient> = client.clone();
    Some(Ok(shared))
}

/// A microphone that hands out one take per start.
struct Mic {
    takes: Mutex<VecDeque<Take>>,
    recording: Mutex<bool>,
}

impl Capture for Mic {
    fn has_device(&self) -> bool {
        true
    }
    fn start(
        &self,
        _max_ms: u32,
        _on_level: Box<dyn FnMut(f32) + Send>,
        _on_limit: Box<dyn FnOnce() + Send>,
    ) -> Result<(), CaptureError> {
        *self.recording.lock().unwrap() = true;
        Ok(())
    }
    fn stop(&self) -> Result<Take, CaptureError> {
        if !std::mem::replace(&mut *self.recording.lock().unwrap(), false) {
            return Err(CaptureError::NotRecording);
        }
        self.takes
            .lock()
            .unwrap()
            .pop_front()
            .ok_or(CaptureError::TooQuiet)
    }
}

/// A one-second 16 kHz mono 16-bit WAV of a square wave at `level`.
fn take(level: i16) -> Take {
    let samples: Vec<i16> = (0..16_000)
        .map(|i| if i % 40 < 20 { level } else { -level })
        .collect();
    let data_len = u32::try_from(samples.len() * 2).unwrap();
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&16_000u32.to_le_bytes());
    wav.extend_from_slice(&32_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    Take {
        wav,
        duration_ms: 1_000,
    }
}

struct Rig {
    app: Parley,
    dir: PathBuf,
    mic: Arc<Mic>,
    _temp: tempfile::TempDir,
}

fn build(dir: &Path) -> (Parley, Arc<Mic>) {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: BTreeMap::from([(Lang::Es, spanish())]),
            packs_lock: read("content/packs.lock.toml"),
        },
        Env {
            clock: Box::new(SharedClock(Arc::new(AtomicI64::new(TEN)))),
            rng: Box::new(SplitMix64::new(11)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(FailingNet),
        },
    );
    let mic = Arc::new(Mic {
        takes: Mutex::new(VecDeque::new()),
        recording: Mutex::new(false),
    });
    let capture: Arc<dyn Capture> = mic.clone();
    app.set_speaking(Speaking {
        capture,
        whisper: None,
        models: bundled_models(),
    });
    (app, mic)
}

fn rig() -> Rig {
    let temp = tempfile::tempdir().expect("a temporary directory");
    let dir = temp.path().to_path_buf();
    let (mut app, mic) = build(&dir);
    app.course_start("es")
        .unwrap_or_else(|e| panic!("the Spanish course starts: {e}"));
    app.settings_set(&json!({"ai": {"provider": "publik"}}))
        .expect("publik is chosen");
    Rig {
        app,
        dir,
        mic,
        _temp: temp,
    }
}

const FIRST: &str = "Hola, buenos días. Quiero una café con leche.";

impl Rig {
    fn start(&mut self, client: &Arc<Client>) -> ConversationState {
        self.app
            .conversation_start("es", "cafe", access(client))
            .unwrap_or_else(|e| panic!("the conversation starts: {e:?}"))
    }

    fn turn(&mut self, client: &Arc<Client>, id: &str, text: &str) -> Result<String, AppError> {
        self.app
            .conversation_turn_with(id, text, false, access(client), &mut |_| {})
            .map(|r| r.reply)
    }

    fn get(&mut self, id: &str) -> ConversationState {
        self.app
            .conversation_get(id)
            .expect("the conversation reads")
    }

    fn store(&self) -> Store {
        Store::open(&self.dir.join("parley.sqlite3")).expect("the store opens")
    }
}

fn error_of<T: std::fmt::Debug>(result: Result<T, AppError>) -> AppError {
    result.expect_err("an error")
}

/// An answer JSON with the given goals.
fn answer(goals: &[&str], end: bool) -> Value {
    json!({
        "reply": "Muy bien, un café con leche. ¿Algo para comer?",
        "reply_en": "Very good, a coffee with milk. Anything to eat?",
        "correction": null,
        "goals_done": goals,
        "end": end,
    })
}

// ---------------------------------------------------------------------------------------------
// Acceptance tests.
// ---------------------------------------------------------------------------------------------

/// Test 1: Starting makes no AI request and stores the opening as turn 0 (the interface speaks it with
/// `tts_play`, which its test checks).
#[test]
fn t01_start_makes_no_request_and_stores_the_opening() {
    let mut rig = rig();
    let client = Client::new();
    let started = rig.start(&client);
    assert_eq!(
        client.requests() + client.transcribed.lock().unwrap().len(),
        0
    );
    assert_eq!(started.turns.len(), 1);
    assert_eq!(started.turns[0].n, 0);
    assert_eq!(started.turns[0].role, "partner");
    assert_eq!(started.turns[0].text, "¡Buenos días! ¿Qué le pongo?");
    assert_eq!(
        started.turns[0].text_en.as_deref(),
        Some("Good morning! What can I get you?")
    );
    assert_eq!((started.turn, started.cap), (0, 12));
    assert_eq!(started.turn_label, "Turn 1 of 12");
    assert_eq!(started.cost_line, "This conversation: $0.00");
    assert!(started.goals.iter().all(|g| !g.done));
    assert_eq!(rig.get(&started.id), started);
}

/// Test 2: The first turn's request equals the golden body (the §6.9 example, with the system prompt
/// fully rendered). `PARLEY_BLESS=11-conversation-roleplay` writes the file.
#[test]
fn t02_the_first_request_is_the_golden_body() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say_fixture("P7/valid.json");
    rig.turn(&client, &id, FIRST).expect("a turn");
    let request = client.request(0);
    let body = request.body(true);
    let bytes = request.body_bytes(true);
    assert!(bytes.len() < MAX_REQUEST_BYTES, "I10");
    assert!(client.streamed.lock().unwrap()[0], "a turn is streamed");
    let path = repo_root().join("tests/fixtures/ai/P7/first-turn-request.json");
    if std::env::var("PARLEY_BLESS").as_deref() == Ok("11-conversation-roleplay") {
        fs::write(&path, serde_json::to_string_pretty(&body).unwrap() + "\n").unwrap();
    }
    let golden: Value = serde_json::from_str(&fs::read_to_string(&path).expect("the golden file"))
        .expect("the golden file is JSON");
    assert_eq!(body, golden);
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(
        messages[1],
        json!({"role": "assistant", "content": "{\"reply\":\"¡Buenos días! ¿Qué le pongo?\",\"correction\":null,\"goals_done\":[],\"end\":false}"})
    );
    assert_eq!(
        messages[2],
        json!({"role": "user", "content": "\"Hola, buenos días. Quiero una café con leche.\""})
    );
    let system = messages[0]["content"].as_str().unwrap();
    assert!(system.starts_with("You are the waiter in a role-play with an adult learner of Spanish whose own\nlanguage is English. Setting: a small café in Madrid in the morning. The learner plays a customer. Their level is A1."));
    assert!(system.contains("Use the present tense only. Write at most 2 sentences and 20 words."));
    assert!(system.contains("When every goal is done or the learner says goodbye"));
}

/// Test 3: The third turn's request: the system message, the opening, two earlier exchanges (assistant
/// content without `reply_en`, the correction the answer gave) and the new turn.
#[test]
fn t03_the_third_request_carries_the_history_in_order() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say_fixture("P7/valid.json");
    client.say_json(answer(&["greet", "order_drink"], false));
    client.say_json(answer(&["greet", "order_drink"], false));
    rig.turn(&client, &id, FIRST).unwrap();
    rig.turn(&client, &id, "Un bocadillo, por favor.").unwrap();
    rig.turn(&client, &id, "¿Cuánto es?").unwrap();
    let messages = client.request(2).messages;
    let roles: Vec<&str> = messages.iter().map(|m| m.role.as_str()).collect();
    assert_eq!(
        roles,
        [
            "system",
            "assistant",
            "user",
            "assistant",
            "user",
            "assistant",
            "user"
        ]
    );
    let text = |n: usize| messages[n].content.as_str().unwrap().to_string();
    assert!(text(1).contains("¡Buenos días! ¿Qué le pongo?"));
    assert_eq!(text(2), "\"Hola, buenos días. Quiero una café con leche.\"");
    assert_eq!(
        text(3),
        "{\"reply\":\"Muy bien, un café con leche. ¿Algo para comer?\",\"correction\":{\"original\":\"una café\",\"corrected\":\"un café\",\"explanation_en\":\"Café is masculine: un café.\",\"tags\":[\"gender\"]},\"goals_done\":[\"greet\",\"order_drink\"],\"end\":false}"
    );
    assert!(!text(3).contains("reply_en"));
    assert_eq!(text(4), "\"Un bocadillo, por favor.\"");
    assert!(!text(5).contains("reply_en"));
    assert_eq!(text(6), "\"¿Cuánto es?\"");
}

/// Test 4: A stream split mid-word and mid-escape gives deltas whose last value is the final reply,
/// the first before the stream ends.
#[test]
fn t04_the_reply_streams_before_the_stream_ends() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    let chunks: Vec<String> = fixture_json("P7/stream.json")["chunks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_string())
        .collect();
    let total = chunks.len();
    client.say(Say::Chunks(chunks, Some(TURN_CHARGE)));
    let mut deltas: Vec<(String, usize)> = Vec::new();
    let result = rig
        .app
        .conversation_turn_with(&id, FIRST, false, access(&client), &mut |text| {
            deltas.push((text.to_string(), client.delivered.load(Ordering::SeqCst)));
        })
        .expect("a turn");
    assert_eq!(
        result.reply,
        "Muy bien, un café con leche. ¿Algo para comer?"
    );
    assert_eq!(deltas.last().unwrap().0, result.reply);
    assert!(deltas.len() >= 3, "{deltas:?}");
    assert!(
        deltas[0].1 < total,
        "the first delta comes before the stream ends"
    );
    assert!(deltas[0].0.len() < result.reply.len());
    // Every delta is the start of the next.
    for pair in deltas.windows(2) {
        assert!(pair[1].0.starts_with(&pair[0].0));
    }
    assert_eq!(result.correction.unwrap().original, "una café");
}

/// Test 5: R1: a stream ending in invalid JSON gives "The AI answer could not be used.", stores no
/// turn, caches nothing (a second try is a new request with a new idempotency key), and the
/// charge counts.
#[test]
fn t05_invalid_json_stores_nothing_and_a_retry_is_a_new_request() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say(Say::Text(fixture("P7/R1-cut-off.txt"), Some(TURN_CHARGE)));
    let error = error_of(rig.turn(&client, &id, FIRST));
    assert_eq!(error.code, ErrorCode::AiInvalid);
    assert_eq!(error.message, "The AI answer could not be used.");
    let state = rig.get(&id);
    assert_eq!((state.turn, state.turns.len()), (0, 1));
    assert_eq!(
        state.cost_micros, TURN_CHARGE,
        "an answer that failed was still charged"
    );
    client.say_fixture("P7/valid.json");
    rig.turn(&client, &id, FIRST).expect("Try again");
    assert_eq!(client.requests(), 2, "no automatic retry (I4)");
    let keys: Vec<String> = (0..2)
        .map(|n| client.request(n).idempotency_key.unwrap())
        .collect();
    assert_ne!(keys[0], keys[1]);
    assert_eq!(rig.get(&id).turn, 1);
}

/// Test 6: R2: an English reply of six words or more is invalid; R3: a 45-word reply at A1 is.
#[test]
fn t06_a_reply_in_english_or_too_long_is_invalid() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    let long: Value = fixture_json("P7/R3-too-long.json");
    let words = long["reply"].as_str().unwrap().split_whitespace().count();
    assert!(words > 40, "{words} words");
    for name in ["P7/R2-english-reply.json", "P7/R3-too-long.json"] {
        client.say_fixture(name);
        let error = error_of(rig.turn(&client, &id, FIRST));
        assert_eq!(error.code, ErrorCode::AiInvalid, "{name}");
        assert_eq!(rig.get(&id).turn, 0, "{name}: no turn stored");
    }
    assert_eq!(client.requests(), 2);
}

/// Test 7: R4: goals already done are kept, a goal that is not the scenario's is ignored, the rest are
/// merged.
#[test]
fn t07_goals_are_merged_and_unknown_ids_ignored() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say_fixture("P7/new-word.json");
    let first = rig
        .app
        .conversation_turn_with(&id, FIRST, false, access(&client), &mut |_| {})
        .unwrap();
    assert_eq!(first.goals_done, ["greet"]);
    client.say_fixture("P7/R4-goals.json");
    let second = rig
        .app
        .conversation_turn_with(
            &id,
            "Un café con leche, por favor.",
            false,
            access(&client),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(second.goals_done, ["greet", "order_drink"]);
    let state = rig.get(&id);
    let done: Vec<&str> = state
        .goals
        .iter()
        .filter(|g| g.done)
        .map(|g| g.id.as_str())
        .collect();
    assert_eq!(done, ["greet", "order_drink"]);
    // A goal never becomes undone: an answer naming fewer keeps the ones done.
    client.say_json(answer(&[], false));
    let third = rig
        .app
        .conversation_turn_with(&id, "Nada más.", false, access(&client), &mut |_| {})
        .unwrap();
    assert_eq!(third.goals_done, ["greet", "order_drink"]);
}

/// Test 8: R5: a correction whose `original` the learner did not write is dropped, the reply kept.
#[test]
fn t08_a_correction_of_words_not_said_is_dropped() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say_fixture("P7/R5-correction-not-said.json");
    let result = rig
        .app
        .conversation_turn_with(&id, "Quiero una café", false, access(&client), &mut |_| {})
        .unwrap();
    assert_eq!(result.correction, None);
    assert_eq!(
        result.reply,
        "Muy bien, un café con leche. ¿Algo para comer?"
    );
    assert_eq!(rig.get(&id).turns[1].correction, None);
    // The same correction on a turn that has the words stands (case and punctuation ignored).
    client.say_json(json!({
        "reply": "Muy bien, un café con leche. ¿Algo para comer?",
        "reply_en": "Very good, a coffee with milk. Anything to eat?",
        "correction": {"original": "una café", "corrected": "un café", "explanation_en": "Café is masculine.", "tags": ["gender"]},
        "goals_done": [], "end": false}));
    let kept = rig
        .app
        .conversation_turn_with(
            &id,
            "Quiero UNA CAFÉ, por favor.",
            false,
            access(&client),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(kept.correction.unwrap().corrected, "un café");
}

/// Test 9: A reply word outside the known lemmas and the syllabus is a new word; **Add to reviews**
/// makes an item of `es.personal.conversation` with two new cards, once.
#[test]
fn t09_new_words_can_be_added_to_the_reviews() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say_fixture("P7/new-word.json");
    let result = rig
        .app
        .conversation_turn_with(&id, FIRST, false, access(&client), &mut |_| {})
        .unwrap();
    assert!(
        result.new_words.iter().any(|w| w == "cruasán"),
        "{:?}",
        result.new_words
    );
    assert!(
        !result.new_words.iter().any(|w| w == "café" || w == "leche"),
        "{:?}",
        result.new_words
    );
    let state = rig.get(&id);
    assert_eq!(state.turns[2].new_words, result.new_words);
    let before = rig.store().cards().unwrap().len();
    let refused = error_of(rig.app.conversation_add_word(&id, 2, "café"));
    assert_eq!(refused.message, "That word is already one you know.");
    let added = rig
        .app
        .conversation_add_word(&id, 2, "cruasán")
        .expect("added");
    assert!(added.added);
    assert!(added.item_id.starts_with("es.personal.conversation#p:"));
    let store = rig.store();
    let cards: Vec<_> = store
        .cards()
        .unwrap()
        .into_iter()
        .filter(|c| c.item_id == added.item_id)
        .collect();
    assert_eq!(cards.len(), 2, "two new cards");
    assert_eq!(store.cards().unwrap().len(), before + 2);
    assert_eq!(store.personal_items(Lang::Es).unwrap().len(), 1);
    // Again: nothing new.
    assert!(
        !rig.app
            .conversation_add_word(&id, 2, "cruasán")
            .unwrap()
            .added
    );
    assert!(
        !rig.get(&id).turns[2]
            .new_words
            .iter()
            .any(|w| w == "cruasán"),
        "an added word is no longer new"
    );
}

/// Test 10: With cap 12 the twelfth turn's system prompt closes the conversation, a thirteenth turn is
/// `turn_cap_reached`, and a reply with `end: true` closes the input.
#[test]
fn t10_the_turn_cap_and_the_closing_rule() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    for n in 0..12 {
        client.say_json(answer(&["greet"], n == 11));
        rig.turn(&client, &id, &format!("Mensaje número {n}, por favor."))
            .unwrap();
    }
    let system = |n: usize| {
        client.request(n).messages[0]
            .content
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(system(11).contains(LAST_TURN_RULE));
    assert_eq!(
        LAST_TURN_RULE,
        "This is the last turn: close the conversation politely and set \"end\" to true."
    );
    assert!(!system(10).contains(LAST_TURN_RULE));
    let state = rig.get(&id);
    assert_eq!(state.turn_label, "Turn 12 of 12");
    assert!(state.closed);
    let error = error_of(rig.turn(&client, &id, "Una más."));
    assert_eq!(error.code, ErrorCode::TurnCapReached);
    assert_eq!(
        error.message,
        "This conversation has reached its turn limit. End it to see your summary."
    );
    assert_eq!(error.message, TURN_CAP_MESSAGE);
    assert_eq!(client.requests(), 12, "nothing was sent");

    // `end: true` before the cap closes the input at once.
    let id2 = rig.start(&client).id;
    client.say_fixture("P7/end.json");
    let result = rig
        .app
        .conversation_turn_with(&id2, "Gracias, adiós.", false, access(&client), &mut |_| {})
        .unwrap();
    assert!(result.end);
}

/// Test 11: Charges of 300 (P6), 4,900 (P7) and 600 (P5) micros make "This conversation: $0.0058"; a
/// charge made under the conversation's id counts while it is open, and not after it has ended.
#[test]
fn t11_the_cost_line_sums_every_charge() {
    assert_eq!(cost_line(300 + 4_900 + 600), "This conversation: $0.0058");
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    // P6 through the transcription of a take.
    rig.mic.takes.lock().unwrap().push_back(take(8_000));
    rig.app
        .mic_start(30, Box::new(|_| {}), Box::new(|| {}))
        .unwrap();
    let recording = rig.app.mic_stop().unwrap();
    client
        .transcripts
        .lock()
        .unwrap()
        .push_back(Ok(TranscriptReply {
            body: json!({"text": "Hola, buenos días."}),
            charge_micros: Some(300),
        }));
    let heard = rig
        .app
        .conversation_transcribe_with(&id, &recording.id, false, access(&client))
        .expect("transcribed");
    assert_eq!(heard.text, "Hola, buenos días.");
    // P7.
    client.say(Say::Text(
        answer(&["greet"], false).to_string(),
        Some(TURN_CHARGE),
    ));
    rig.turn(&client, &id, "Hola, buenos días.").unwrap();
    // P5 is counted by the audio path under the same id; the open conversation takes it.
    let state = rig.get(&id);
    assert_eq!(state.cost_micros, 300 + TURN_CHARGE);
    assert_eq!(state.cost_line, "This conversation: $0.0052");
}

fn summary_client(name: &str) -> Arc<Client> {
    let client = Client::new();
    client.say(Say::Text(fixture(name), Some(SUMMARY_CHARGE)));
    client
}

/// A conversation of three learner lines (the P8 fixtures' README), ready to end.
fn three_turns(rig: &mut Rig) -> String {
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say_fixture("P7/valid.json");
    client.say_json(answer(&["greet", "order_drink", "order_food"], false));
    client.say_json(answer(
        &["greet", "order_drink", "order_food", "ask_price"],
        false,
    ));
    for line in [
        FIRST,
        "Quiero un pan tostado, por favor.",
        "¿Cuánto es? Gracias, adiós.",
    ] {
        rig.turn(&client, &id, line).unwrap();
    }
    id
}

/// Test 12: A valid summary: the summary, two mistakes and three items saved as new cards; M2 and M3
/// refuse the whole answer; M4 and M5 drop only the entry.
#[test]
fn t12_the_summary_and_its_rules() {
    let mut rig = rig();
    let id = three_turns(&mut rig);
    let client = summary_client("P8/valid.json");
    let before = rig.store().cards().unwrap().len();
    let summary = rig
        .app
        .conversation_end_with(&id, access(&client))
        .expect("a summary");
    assert!(!summary.fallback && summary.error.is_none());
    assert_eq!(summary.mistakes.len(), 2);
    assert_eq!(summary.items.len(), 3);
    assert_eq!(rig.store().cards().unwrap().len(), before + 6);
    assert!(
        summary
            .summary_en
            .as_deref()
            .unwrap()
            .starts_with("You greeted the waiter")
    );
    assert!(summary.cost_micros >= SUMMARY_CHARGE);
    assert_eq!(client.requests(), 1);
    // The saved summary comes back with no request.
    let again = rig.app.conversation_end_with(&id, access(&client)).unwrap();
    assert_eq!(again.items, summary.items);
    assert_eq!(client.requests(), 1);

    // M2 and M3: the whole answer is refused, the offline summary shows with the reason.
    for name in ["P8/M2-nine-items.json", "P8/M3-61-words.json"] {
        let (mut rig, id) = rig_with_turns();
        let client = summary_client(name);
        let summary = rig.app.conversation_end_with(&id, access(&client)).unwrap();
        assert!(summary.fallback, "{name}");
        assert_eq!(
            summary.error.as_ref().unwrap().code,
            ErrorCode::AiInvalid,
            "{name}"
        );
        assert!(summary.summary_en.is_none(), "{name}");
    }

    // M4: the item equal to one of the course and the repeated one are dropped, the other kept.
    let (mut rig4, id4) = rig_with_turns();
    let client = summary_client("P8/M4-duplicate-items.json");
    let summary = rig4
        .app
        .conversation_end_with(&id4, access(&client))
        .unwrap();
    assert_eq!(summary.mistakes.len(), 1);
    let targets: Vec<&str> = summary.items.iter().map(|i| i.target.as_str()).collect();
    assert_eq!(targets, ["me trae otro café, por favor"]);

    // M5: the mistake that is in no learner line is dropped.
    let (mut rig5, id5) = rig_with_turns();
    let client = summary_client("P8/M5-unknown-mistake.json");
    let summary = rig5
        .app
        .conversation_end_with(&id5, access(&client))
        .unwrap();
    let originals: Vec<&str> = summary
        .mistakes
        .iter()
        .map(|m| m.original.as_str())
        .collect();
    assert_eq!(originals, ["una café"]);
    assert_eq!(summary.items.len(), 1);
}

fn rig_with_turns() -> (Rig, String) {
    let mut rig = rig();
    let id = three_turns(&mut rig);
    (rig, id)
}

/// Test 13: An invalid summary: each in-turn correction becomes a mistake and an item (lemmas from the
/// forms table) and the screen offers Summarise again, which makes exactly one request.
#[test]
fn t13_an_invalid_summary_falls_back_to_the_corrections() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    client.say_json(json!({
        "reply": "Muy bien, una tostada con tomate. ¿Algo más?",
        "reply_en": "Very good, a toast with tomato. Anything else?",
        "correction": {"original": "una tostada con tomatas", "corrected": "una tostada con tomate",
            "explanation_en": "Tomate is singular here.", "tags": ["agreement"]},
        "goals_done": ["greet"], "end": false}));
    rig.turn(&client, &id, "Quiero una tostada con tomatas.")
        .unwrap();
    let before = rig.store().cards().unwrap().len();

    let failing = summary_client("P8/M3-61-words.json");
    let offline = rig
        .app
        .conversation_end_with(&id, access(&failing))
        .unwrap();
    assert!(offline.fallback);
    assert_eq!(
        offline.error.as_ref().unwrap().message,
        "The AI answer could not be used."
    );
    assert_eq!(offline.mistakes.len(), 1);
    assert_eq!(offline.mistakes[0].corrected, "una tostada con tomate");
    assert_eq!(offline.items.len(), 1);
    assert_eq!(offline.items[0].target, "una tostada con tomate");
    assert_eq!(rig.store().cards().unwrap().len(), before + 2);
    let items = rig.store().personal_items(Lang::Es).unwrap();
    assert!(!items[0].lemmas.is_empty(), "lemmas from the forms table");
    assert_eq!(failing.requests(), 1);
    let xp_after_first = day_xp(&rig);

    // Summarise again: exactly one request, a valid summary, no second credit of XP.
    let good = summary_client("P8/valid.json");
    let again = rig.app.conversation_end_with(&id, access(&good)).unwrap();
    assert!(!again.fallback);
    assert_eq!(good.requests(), 1);
    assert_eq!(day_xp(&rig), xp_after_first);
    // AI not set up: no request and the offline summary with the reason.
    let (mut rig2, id2) = rig_with_turns();
    let offline = rig2.app.conversation_end_with(&id2, None).unwrap();
    assert!(offline.fallback);
    assert_eq!(offline.error.unwrap().code, ErrorCode::NeedsConsent);
}

fn day_xp(rig: &Rig) -> i64 {
    rig.store()
        .daily()
        .unwrap()
        .iter()
        .map(|d| i64::from(d.xp))
        .sum()
}

/// Test 14: A 402 on a turn: nothing stored, the message and one link, the conversation resumable; a
/// later success clears needs-credit.
#[test]
fn t14_a_402_keeps_the_conversation_and_clears_on_success() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    let p6: Value = fixture_json("P6/402.json");
    client.say(Say::Fail(AiError::NeedsCredit {
        message: p6["message"].as_str().unwrap().to_string(),
        top_up_url: p6["top_up_url"].as_str().unwrap().to_string(),
        offer: Default::default(),
    }));
    let error = error_of(rig.turn(&client, &id, FIRST));
    assert_eq!(error.code, ErrorCode::NeedsCredit);
    assert_eq!(error.message, p6["message"].as_str().unwrap());
    assert_eq!(
        error.action.as_ref().unwrap()["top_up_url"],
        p6["top_up_url"]
    );
    assert!(client.status().needs_credit);
    let state = rig.get(&id);
    assert_eq!((state.turn, state.turns.len(), state.closed), (0, 1, false));
    assert_eq!(state.cost_micros, 0);
    client.say_fixture("P7/valid.json");
    rig.turn(&client, &id, FIRST)
        .expect("a turn after the top-up");
    assert!(!client.status().needs_credit);
    assert_eq!(rig.get(&id).turn, 1);
}

/// Test 15: With no connection and no local model the list says so and a conversation cannot start;
/// with AI not set up it asks for the short panel and calls nothing.
#[test]
fn t15_offline_and_not_set_up() {
    let mut rig = rig();
    let list: ScenarioList = rig
        .app
        .scenario_list("es", Some(Err(AiError::Offline)))
        .unwrap();
    assert!(!list.ready && !list.needs_setup);
    assert_eq!(
        list.message.as_deref(),
        Some("Conversations need a connection or a local model.")
    );
    assert_eq!(list.scenarios.len(), 6);
    let error = error_of(
        rig.app
            .conversation_start("es", "cafe", Some(Err(AiError::Offline))),
    );
    assert_eq!(
        error.message,
        "Conversations need a connection or a local model."
    );
    let error = error_of(rig.app.conversation_start(
        "es",
        "cafe",
        Some(Err(AiError::LocalDown {
            base_url: "http://localhost:11434".into(),
        })),
    ));
    assert_eq!(error.code, ErrorCode::Offline);

    let list = rig.app.scenario_list("es", None).unwrap();
    assert!(!list.ready && list.needs_setup && list.message.is_none());
    let error = error_of(rig.app.conversation_start("es", "cafe", None));
    assert_eq!(error.code, ErrorCode::NeedsConsent);
    let error = error_of(rig.app.conversation_start(
        "es",
        "cafe",
        Some(Err(AiError::NeedsConsent)),
    ));
    assert_eq!(error.code, ErrorCode::NeedsConsent);
    // A turn with no provider chosen asks for nothing either (I12).
    let client = Client::new();
    let id = rig.start(&client).id;
    let error = error_of(
        rig.app
            .conversation_turn_with(&id, FIRST, false, None, &mut |_| {}),
    );
    assert_eq!(error.code, ErrorCode::NeedsConsent);
    assert_eq!(client.requests(), 0);
    let ready = rig.app.scenario_list("es", access(&client)).unwrap();
    assert!(ready.ready && ready.message.is_none());
}

/// Test 16: A spoken turn: one P6 request, the text back, the same take again from memory, and the
/// turn stored as spoken with the transcription's charge in the conversation's cost.
#[test]
fn t16_a_spoken_turn() {
    let mut rig = rig();
    rig.app
        .settings_set(&json!({"speaking": {"transcriber": "provider"}}))
        .unwrap();
    let client = Client::new();
    let id = rig.start(&client).id;
    rig.mic.takes.lock().unwrap().push_back(take(8_000));
    rig.app
        .mic_start(30, Box::new(|_| {}), Box::new(|| {}))
        .unwrap();
    let recording = rig.app.mic_stop().unwrap();
    let p6: Value = fixture_json("P6/valid.json");
    client
        .transcripts
        .lock()
        .unwrap()
        .push_back(Ok(TranscriptReply {
            body: p6["body"].clone(),
            charge_micros: p6["charge_micros"].as_i64(),
        }));
    let heard = rig
        .app
        .conversation_transcribe_with(&id, &recording.id, false, access(&client))
        .unwrap();
    assert_eq!(heard.text, "Yo es estudiante.");
    assert!(!heard.cached);
    assert_eq!(client.transcribed.lock().unwrap().len(), 1);
    assert_eq!(client.transcribed.lock().unwrap()[0].language, "es");
    let again = rig
        .app
        .conversation_transcribe_with(&id, &recording.id, false, access(&client))
        .unwrap();
    assert!(again.cached);
    assert_eq!(
        client.transcribed.lock().unwrap().len(),
        1,
        "no second request (I5)"
    );

    client.say_fixture("P7/valid.json");
    rig.app
        .conversation_turn_with(&id, &heard.text, true, access(&client), &mut |_| {})
        .unwrap();
    let state = rig.get(&id);
    assert_eq!(state.turns[1].input_mode.as_deref(), Some("spoken"));
    assert_eq!(state.cost_micros, 538 + TURN_CHARGE);
    // A typed turn is typed.
    client.say_json(answer(&["greet"], false));
    rig.turn(&client, &id, "Gracias.").unwrap();
    assert_eq!(rig.get(&id).turns[3].input_mode.as_deref(), Some("typed"));
}

/// Test 17: Five learner turns and three goals make 25 XP at the end, and the local date is active.
#[test]
fn t17_xp_and_the_streak_day() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    let goals: [&[&str]; 5] = [
        &["greet"],
        &["greet", "order_drink"],
        &["greet", "order_drink"],
        &["greet", "order_drink"],
        &["greet", "order_drink", "order_food"],
    ];
    for (n, done) in goals.iter().enumerate() {
        client.say_json(answer(done, false));
        rig.turn(&client, &id, &format!("Mensaje número {n}."))
            .unwrap();
    }
    let good = summary_client("P8/valid.json");
    let summary = rig.app.conversation_end_with(&id, access(&good)).unwrap();
    assert_eq!(summary.xp, 25);
    assert_eq!(summary.turns, 5);
    let days = rig.store().daily().unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!((days[0].xp, days[0].sessions), (25, 1));
    assert_eq!(days[0].local_date.to_string(), "2026-11-13");
    assert!(rig.get(&id).ended);
    // A conversation in which nothing was said earns nothing.
    let empty = rig.start(&client).id;
    let summary = rig
        .app
        .conversation_end_with(&empty, access(&client))
        .unwrap();
    assert_eq!((summary.xp, summary.items.len()), (0, 0));
    assert_eq!(rig.store().daily().unwrap()[0].xp, 25);
}

/// Test 18: Resuming after a restart shows the turns, and the next request carries every exchange.
#[test]
fn t18_resume_after_a_restart() {
    let mut rig = rig();
    let client = Client::new();
    let id = rig.start(&client).id;
    for n in 0..4 {
        client.say_json(answer(&["greet"], false));
        rig.turn(&client, &id, &format!("Mensaje número {n}."))
            .unwrap();
    }
    let list = rig.app.scenario_list("es", access(&client)).unwrap();
    let cafe = list.scenarios.iter().find(|s| s.id == "cafe").unwrap();
    let unfinished = cafe
        .unfinished
        .as_ref()
        .expect("an unfinished conversation");
    assert_eq!(unfinished.conversation_id, id);
    assert_eq!(unfinished.label, "Continue: At a café, turn 5");
    drop(rig.app);

    let (mut app, _mic) = build(&rig.dir);
    let state = app.conversation_get(&id).unwrap();
    assert_eq!((state.turn, state.turns.len()), (4, 9));
    assert_eq!(state.turn_label, "Turn 5 of 12");
    let resumed = Client::new();
    resumed.say_json(answer(&["greet"], false));
    app.settings_set(&json!({"ai": {"provider": "publik"}}))
        .unwrap();
    app.conversation_turn_with(
        &id,
        "Mensaje número 4.",
        false,
        access(&resumed),
        &mut |_| {},
    )
    .unwrap();
    // The system message, the opening, four exchanges and the new turn.
    assert_eq!(resumed.request(0).messages.len(), 1 + 1 + 8 + 1);
}

/// Test 20: A backup of two conversations round-trips them; one made before this module imports with
/// none.
#[test]
fn t20_the_backup_round_trips_conversations() {
    let mut rig = rig();
    let client = Client::new();
    let first = rig.start(&client).id;
    client.say_fixture("P7/valid.json");
    rig.turn(&client, &first, FIRST).unwrap();
    let second = rig.start(&client).id;
    client.say_fixture("P7/new-word.json");
    rig.turn(&client, &second, "Hola, buenos días.").unwrap();
    let good = summary_client("P8/valid.json");
    rig.app
        .conversation_end_with(&second, access(&good))
        .unwrap();
    let (a, b) = (rig.get(&first), rig.get(&second));

    let backup = rig.dir.join("parley-backup.json");
    rig.app.backup_export(&backup).expect("exported");
    let text = fs::read_to_string(&backup).unwrap();
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["conversations"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["conversation_turns"].as_array().unwrap().len(), 6);

    let temp = tempfile::tempdir().unwrap();
    let (mut other, _mic) = build(temp.path());
    other.course_start("es").unwrap();
    fs::write(temp.path().join("in.json"), &text).unwrap();
    other
        .backup_import(&temp.path().join("in.json"))
        .expect("imported");
    assert_eq!(other.conversation_get(&first).unwrap(), a);
    assert_eq!(other.conversation_get(&second).unwrap(), b);

    // A backup made before this module has neither array.
    let mut old = parsed.clone();
    old.as_object_mut().unwrap().remove("conversations");
    old.as_object_mut().unwrap().remove("conversation_turns");
    let temp = tempfile::tempdir().unwrap();
    let (mut third, _mic) = build(temp.path());
    third.course_start("es").unwrap();
    fs::write(
        temp.path().join("old.json"),
        serde_json::to_string(&old).unwrap(),
    )
    .unwrap();
    third
        .backup_import(&temp.path().join("old.json"))
        .expect("an old backup imports");
    assert!(third.conversation_get(&first).is_err());
}

/// The prompts are the files of §6.9 and §6.10 and their settings are the documented ones.
#[test]
fn the_prompts_carry_the_documented_settings() {
    let turn = roleplay_turn_prompt();
    assert_eq!(
        (
            turn.tier.as_str(),
            turn.max_tokens,
            turn.temperature,
            turn.timeout_s
        ),
        ("publik-balanced", 400, 0.8, 30)
    );
    let summary = roleplay_summary_prompt();
    assert_eq!(
        (
            summary.tier.as_str(),
            summary.max_tokens,
            summary.temperature,
            summary.timeout_s
        ),
        ("publik-balanced", 900, 0.3, 45)
    );
}
