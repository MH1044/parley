//! Acceptance tests of module 12 in the core (docs/modules/12-photo-vocabulary-and-your-media.md,
//! Acceptance tests 1 to 12 and 14 to 23; test 13, the chunk plan of a decoded 23-minute file, is
//! in the audio crate's test of the same name, and the screens are in app/src/test/m12): photo
//! preparation, the P9 request and rules V1 to V6, saving words, the media import and its batch
//! confirmation, chunked transcription that stops and resumes, sentence times, translation (P11)
//! with rules T1 to T3 and Translate all, saving a sentence, Play from here and the backup.
//!
//! References: the spec, docs/PUBLIK-INTEGRATION.md §6.11 to §6.13 (the prompts, the example
//! bodies, rules V1 to V6 and T1 to T3), §7 (photos) and §8 (the estimates and the batch
//! confirmation), and the hand-written answers of tests/fixtures/ai/P9, P10 and P11. No test
//! reaches the network: answers come from a scripted client, and the one request body that is a
//! golden file is tests/fixtures/ai/P11/first-request.json.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use parley_core::ai::{
    AiClient, AiError, AiStatus, AudioReply, ChatReply, ChatRequest, MAX_REQUEST_BYTES,
    ProviderKind, SpeechRequest, TranscribeRequest, TranscriptReply, bundled_voices,
    chunk_sentences, split_sentences,
};
use parley_core::api::{PhotoWordIn, Transcript};
use parley_core::app::{AiAccess, Config, CourseFiles, Env, Parley};
use parley_core::audio::{
    Audio, AudioDecoder, AudioError, LocalTranscriber, MediaError, MediaFile, MediaOpener,
    NoVoices, Player, Speaking, WavDecoder,
};
use parley_core::content::Lang;
use parley_core::env::{Clock, FailingNet, Fs, FsError, SplitMix64};
use parley_core::error::{AppError, ErrorCode};
use parley_core::image_prep::{ImageError, PHOTO_LIMIT_BYTES, prepare_photo};
use parley_core::speech::bundled_models;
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

fn course(lang: &str) -> CourseFiles {
    CourseFiles {
        syllabus_yaml: read(&format!("content/{lang}/syllabus.yaml")),
        forms_tsv: read(&format!("content/{lang}/forms.tsv")),
        numbers_yaml: Some(read(&format!("content/{lang}/numbers.yaml"))),
        stories_yaml: None,
        dialogues_yaml: None,
    }
}

// ---------------------------------------------------------------------------------------------
// Fakes.
// ---------------------------------------------------------------------------------------------

const TEN: i64 = 20_770 * 86_400_000 + 9 * 3_600_000;
const CHUNK_CHARGE: i64 = 3_000;

struct SharedClock(Arc<AtomicI64>);

impl Clock for SharedClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
    fn utc_offset_minutes(&self) -> i32 {
        0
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

/// An `AiClient` that answers chat and transcription from scripts and records every request.
struct Client {
    kind: ProviderKind,
    chat: Mutex<VecDeque<Result<ChatReply, AiError>>>,
    seen: Mutex<Vec<ChatRequest>>,
    transcripts: Mutex<VecDeque<Result<TranscriptReply, AiError>>>,
    transcribed: Mutex<Vec<TranscribeRequest>>,
}

impl Client {
    fn new() -> Arc<Client> {
        Client::of(ProviderKind::Publik)
    }

    fn of(kind: ProviderKind) -> Arc<Client> {
        Arc::new(Client {
            kind,
            chat: Mutex::new(VecDeque::new()),
            seen: Mutex::new(Vec::new()),
            transcripts: Mutex::new(VecDeque::new()),
            transcribed: Mutex::new(Vec::new()),
        })
    }

    fn say(&self, content: &str, charge: Option<i64>) {
        self.chat.lock().unwrap().push_back(Ok(ChatReply {
            content: content.to_string(),
            charge_micros: charge,
            request_id: None,
        }));
    }

    fn fail(&self, error: AiError) {
        self.chat.lock().unwrap().push_back(Err(error));
    }

    fn hear(&self, body: Value) {
        self.transcripts
            .lock()
            .unwrap()
            .push_back(Ok(TranscriptReply {
                body,
                charge_micros: Some(CHUNK_CHARGE),
            }));
    }

    fn hear_fail(&self, error: AiError) {
        self.transcripts.lock().unwrap().push_back(Err(error));
    }

    fn requests(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    fn request(&self, n: usize) -> ChatRequest {
        self.seen.lock().unwrap()[n].clone()
    }

    fn transcriptions(&self) -> usize {
        self.transcribed.lock().unwrap().len()
    }
}

impl AiClient for Client {
    fn chat(&self, req: ChatRequest) -> Result<ChatReply, AiError> {
        self.seen.lock().unwrap().push(req);
        self.chat
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Err(AiError::Offline))
    }

    fn chat_stream(
        &self,
        req: ChatRequest,
        _on_delta: &mut dyn FnMut(&str),
    ) -> Result<ChatReply, AiError> {
        self.chat(req)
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
            provider: self.kind.as_str().into(),
            connected: true,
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

/// A 16 kHz mono WAV of 100 ms at a constant `level`, so each chunk's bytes differ.
fn tiny_wav(level: i16) -> Vec<u8> {
    let data_len: u32 = 3_200;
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
    for _ in 0..1_600 {
        wav.extend_from_slice(&level.to_le_bytes());
    }
    wav
}

/// A decoded file with `chunks` equal chunks over `duration_ms`; chunk `i` is `tiny_wav(i + 1)`.
struct FakeFile {
    sha: String,
    duration_ms: u64,
    chunks: u32,
}

impl MediaFile for FakeFile {
    fn duration_ms(&self) -> u64 {
        self.duration_ms
    }
    fn sha256(&self) -> &str {
        &self.sha
    }
    fn chunk_count(&self) -> u32 {
        self.chunks
    }
    fn chunk_span_ms(&self, i: u32) -> (u64, u64) {
        let width = self.duration_ms / u64::from(self.chunks);
        (u64::from(i) * width, u64::from(i + 1) * width)
    }
    fn chunk_wav(&self, i: u32) -> Vec<u8> {
        // The file "episode" has the plain levels 1, 2, 3 …; any other file's chunks differ from
        // it and from each other's, so an answer cached for one is never given for another.
        let salt: i16 = if self.sha == "sha-episode" {
            0
        } else {
            self.sha.bytes().map(i16::from).sum::<i16>() * 3
        };
        tiny_wav(salt + i as i16 + 1)
    }
}

#[derive(Clone)]
struct Spec {
    sha: String,
    duration_ms: u64,
    chunks: u32,
}

/// Opens the files it was told about; any other path is unreadable, a path marked moved is
/// missing.
#[derive(Default)]
struct Opener {
    files: Mutex<HashMap<PathBuf, Spec>>,
    moved: Mutex<HashSet<PathBuf>>,
    clips: Mutex<Vec<(PathBuf, u64, u64)>>,
}

impl Opener {
    fn add(&self, path: &Path, sha: &str, minutes: u64, chunks: u32) {
        self.files.lock().unwrap().insert(
            path.to_path_buf(),
            Spec {
                sha: sha.to_string(),
                duration_ms: minutes * 60_000,
                chunks,
            },
        );
    }
}

impl MediaOpener for Opener {
    fn open(&self, path: &Path) -> Result<Box<dyn MediaFile>, MediaError> {
        if self.moved.lock().unwrap().contains(path) {
            return Err(MediaError::Missing);
        }
        let spec = self
            .files
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .ok_or(MediaError::Unreadable)?;
        Ok(Box::new(FakeFile {
            sha: spec.sha,
            duration_ms: spec.duration_ms,
            chunks: spec.chunks,
        }))
    }

    fn clip(&self, path: &Path, start_ms: u64, max_ms: u64) -> Result<Vec<u8>, MediaError> {
        if self.moved.lock().unwrap().contains(path) {
            return Err(MediaError::Missing);
        }
        self.clips
            .lock()
            .unwrap()
            .push((path.to_path_buf(), start_ms, max_ms));
        Ok(tiny_wav(7))
    }
}

/// Keeps what the speakers were asked to play.
#[derive(Default)]
struct Speakers(Mutex<Vec<Vec<u8>>>);

impl Player for Speakers {
    fn play(&self, audio: &[u8], _stretch: f32) -> Result<(), AudioError> {
        self.0.lock().unwrap().push(audio.to_vec());
        Ok(())
    }
    fn stop(&self) {}
}

/// Local Whisper that gives the same two sentences for every chunk and counts its calls.
#[derive(Default)]
struct Whisper(Mutex<usize>);

impl LocalTranscriber for Whisper {
    fn transcribe(&self, _model: &Path, _wav: &[u8], _lang: Lang) -> Result<String, String> {
        *self.0.lock().unwrap() += 1;
        Ok("Hola amigos. Hasta luego.".to_string())
    }
}

struct Rig {
    app: Parley,
    dir: PathBuf,
    opener: Arc<Opener>,
    speakers: Arc<Speakers>,
    whisper: Arc<Whisper>,
    _temp: tempfile::TempDir,
}

fn build(
    dir: &Path,
    opener: &Arc<Opener>,
    speakers: &Arc<Speakers>,
    whisper: &Arc<Whisper>,
) -> Parley {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: BTreeMap::from([
                (Lang::Es, course("es")),
                (Lang::De, course("de")),
                (Lang::Fr, course("fr")),
            ]),
            packs_lock: read("content/packs.lock.toml"),
        },
        Env {
            clock: Box::new(SharedClock(Arc::new(AtomicI64::new(TEN)))),
            rng: Box::new(SplitMix64::new(12)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(FailingNet),
        },
    );
    let decoder: Arc<dyn AudioDecoder> = Arc::new(WavDecoder);
    let player: Arc<dyn Player> = speakers.clone();
    app.set_audio(Audio {
        os: Arc::new(NoVoices),
        player,
        decoder,
        natural: bundled_voices(),
    });
    let local: Arc<dyn LocalTranscriber> = whisper.clone();
    app.set_speaking(Speaking {
        capture: Arc::new(parley_core::audio::NoCapture),
        whisper: Some(local),
        models: bundled_models(),
    });
    let media: Arc<dyn MediaOpener> = opener.clone();
    app.set_media_opener(media);
    app
}

fn rig() -> Rig {
    let temp = tempfile::tempdir().expect("a temporary directory");
    let dir = temp.path().join("data");
    fs::create_dir_all(&dir).unwrap();
    let opener = Arc::new(Opener::default());
    let speakers = Arc::new(Speakers::default());
    let whisper = Arc::new(Whisper::default());
    let mut app = build(&dir, &opener, &speakers, &whisper);
    for lang in ["es", "de", "fr"] {
        app.course_start(lang)
            .unwrap_or_else(|e| panic!("the {lang} course starts: {e}"));
    }
    app.settings_set(&json!({"ai": {"provider": "publik"}}))
        .expect("publik is chosen");
    Rig {
        app,
        dir,
        opener,
        speakers,
        whisper,
        _temp: temp,
    }
}

impl Rig {
    /// A file outside the data folder.
    fn outside(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.parent().unwrap().join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.dir.join("parley.sqlite3")).expect("the store opens")
    }

    /// Imports a fake file of `minutes` minutes in `chunks` chunks.
    fn import(
        &mut self,
        name: &str,
        minutes: u64,
        chunks: u32,
    ) -> (PathBuf, parley_core::api::MediaPlan) {
        let path = PathBuf::from(format!("/media/{name}.mp3"));
        self.opener
            .add(&path, &format!("sha-{name}"), minutes, chunks);
        let plan = self
            .app
            .media_import("es", &path)
            .expect("the file imports");
        (path, plan)
    }

    fn transcribe(
        &mut self,
        client: &Arc<Client>,
        id: &str,
        confirmed: bool,
    ) -> Result<(), AppError> {
        self.app
            .media_transcribe_with(id, confirmed, false, access(client), &mut |_| {})
            .map(|_| ())
    }

    fn transcript(&mut self, id: &str) -> Transcript {
        self.app.media_get(id).expect("the transcript reads")
    }
}

fn error_of<T: std::fmt::Debug>(result: Result<T, AppError>) -> AppError {
    result.expect_err("an error")
}

// ---------------------------------------------------------------------------------------------
// Photos: generated pictures.
// ---------------------------------------------------------------------------------------------

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(payload.len() + 2).unwrap();
    let mut out = vec![0xff, marker];
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// A JPEG of `width` × `height` with EXIF (orientation 6), XMP, IPTC and an ICC profile.
fn jpeg_with_metadata(image: &RgbImage) -> Vec<u8> {
    let mut plain = Vec::new();
    JpegEncoder::new_with_quality(&mut plain, 80)
        .encode_image(image)
        .expect("the picture encodes");
    // EXIF: a big-endian TIFF with one entry, Orientation (0x0112), SHORT, value 6.
    let mut exif = b"Exif\0\0MM\0*\0\0\0\x08".to_vec();
    exif.extend_from_slice(&[0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
    let mut xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    xmp.extend_from_slice(
        b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><!-- a place and a camera --></x:xmpmeta>",
    );
    let mut iptc = b"Photoshop 3.0\0".to_vec();
    iptc.extend_from_slice(&[0x38, 0x42, 0x49, 0x4d, 4, 4, 0, 0, 0, 0, 0, 8]);
    let mut icc = b"ICC_PROFILE\0\x01\x01".to_vec();
    icc.extend_from_slice(&[7u8; 128]);
    let mut out = vec![0xff, 0xd8];
    out.extend(segment(0xe1, &exif));
    out.extend(segment(0xe1, &xmp));
    out.extend(segment(0xed, &iptc));
    out.extend(segment(0xe2, &icc));
    out.extend_from_slice(&plain[2..]);
    out
}

/// The marker bytes of the segments before the image data.
fn markers(jpeg: &[u8]) -> Vec<u8> {
    assert_eq!(&jpeg[..2], &[0xff, 0xd8], "a JPEG starts with SOI");
    let mut at = 2;
    let mut found = Vec::new();
    while at + 4 <= jpeg.len() && jpeg[at] == 0xff {
        let marker = jpeg[at + 1];
        found.push(marker);
        if marker == 0xda {
            break;
        }
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        at += 2 + length;
    }
    found
}

fn gradient(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            (x * 255 / width) as u8,
            (y * 255 / height) as u8,
            ((x / 8 + y / 8) % 256) as u8,
        ])
    })
}

/// Blocks of seeded random colour, so the JPEG is large and its size falls as quality does.
fn noise(width: u32, height: u32) -> RgbImage {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let blocks_x = width.div_ceil(4);
    let blocks_y = height.div_ceil(4);
    let colours: Vec<[u8; 3]> = (0..blocks_x * blocks_y)
        .map(|_| {
            let v = next();
            [v as u8, (v >> 8) as u8, (v >> 16) as u8]
        })
        .collect();
    RgbImage::from_fn(width, height, |x, y| {
        Rgb(colours[((y / 4) * blocks_x + x / 4) as usize])
    })
}

fn png(image: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    DynamicImage::ImageRgb8(image.clone())
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .unwrap();
    out
}

fn exif_photo() -> &'static Vec<u8> {
    static PHOTO: OnceLock<Vec<u8>> = OnceLock::new();
    PHOTO.get_or_init(|| jpeg_with_metadata(&gradient(4000, 3000)))
}

fn small_photo() -> Vec<u8> {
    jpeg_with_metadata(&gradient(400, 300))
}

// ---------------------------------------------------------------------------------------------
// Acceptance tests: photos.
// ---------------------------------------------------------------------------------------------

/// Test 1: a 4000 × 3000 photo with EXIF orientation 6 comes out 1176 × 1568, upright, with no
/// APP1 (EXIF, XMP), APP13 (IPTC) or APP2 (ICC) segment, under 2.9 MB.
#[test]
fn t01_a_photo_is_turned_shrunk_and_stripped() {
    let source = exif_photo();
    let marks = markers(source);
    for wanted in [0xe1, 0xe2, 0xed] {
        assert!(marks.contains(&wanted), "the fixture carries {wanted:#x}");
    }
    let prepared = prepare_photo(source, PHOTO_LIMIT_BYTES).expect("the photo is prepared");
    assert_eq!((prepared.width, prepared.height), (1176, 1568));
    assert!(prepared.jpeg.len() < 2_900_000);
    let marks = markers(&prepared.jpeg);
    for banned in [0xe1, 0xe2, 0xed] {
        assert!(!marks.contains(&banned), "no segment {banned:#x} survives");
    }
    assert!(marks.contains(&0xc0), "baseline JPEG");
    let decoded = image::load_from_memory(&prepared.jpeg).expect("the result decodes");
    assert_eq!((decoded.width(), decoded.height()), (1176, 1568));
    assert_eq!(prepared.sha256.len(), 64);
}

/// Test 2: with a limit of 100,000 bytes the quality steps down from 85 until the result fits;
/// when 45 still does not fit: "This photo is too large to send."
#[test]
fn t02_quality_steps_down_until_the_photo_fits() {
    let picture = png(&noise(1200, 900));
    let best = prepare_photo(&picture, usize::MAX).expect("quality 85");
    assert!(
        best.jpeg.len() > 100_000,
        "the picture is big at quality 85"
    );
    let smaller = prepare_photo(&picture, best.jpeg.len()).expect("a lower quality fits");
    assert!(smaller.jpeg.len() < best.jpeg.len());
    let kept = prepare_photo(&picture, best.jpeg.len() + 1).unwrap();
    assert_eq!(
        kept.jpeg, best.jpeg,
        "a limit above the size keeps quality 85"
    );
    let big = png(&noise(2000, 1500));
    let error = prepare_photo(&big, 100_000).unwrap_err();
    assert_eq!(error, ImageError::TooLarge);
    assert_eq!(error.to_string(), "This photo is too large to send.");
}

fn photo_rig() -> (Rig, PathBuf, Arc<Client>) {
    let rig = rig();
    let photo = rig.outside("photo.jpg", &small_photo());
    (rig, photo, Client::new())
}

fn vocab(
    rig: &mut Rig,
    lang: &str,
    photo: &Path,
    client: &Arc<Client>,
) -> Result<Vec<String>, AppError> {
    rig.app
        .photo_vocab(lang, photo, access(client))
        .map(|result| result.words.into_iter().map(|w| w.target).collect())
}

/// Test 3: the P9 request has a text part and an `image_url` data URL part, and its body is under
/// 4,000,000 bytes.
#[test]
fn t03_the_request_carries_the_picture_as_an_image_part() {
    let (mut rig, photo, client) = photo_rig();
    client.say(&fixture("P9/valid-de.json"), Some(9_300));
    vocab(&mut rig, "de", &photo, &client).expect("words");
    assert_eq!(client.requests(), 1);
    let request = client.request(0);
    assert_eq!(request.model, "publik-balanced");
    assert_eq!((request.max_tokens, request.timeout_s), (800, 45));
    let user = &request.messages[1];
    let parts = user.content.as_array().expect("the user message has parts");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["type"], "text");
    assert_eq!(parts[0]["text"], "Photo for a German vocabulary deck.");
    assert_eq!(parts[1]["type"], "image_url");
    let url = parts[1]["image_url"]["url"].as_str().unwrap();
    assert!(url.starts_with("data:image/jpeg;base64,"));
    assert!(request.body_bytes(false).len() < MAX_REQUEST_BYTES);
    let system = request.messages[0].content.as_str().unwrap();
    assert!(system.contains("adult learner of German (own language English, level A1)"));
    assert!(system.contains("one of m, f, n"));
    // The big photo of test 1 also fits the body limit after preparation.
    let prepared = prepare_photo(exif_photo(), PHOTO_LIMIT_BYTES).unwrap();
    let body = parley_core::ai::image_part(&prepared.jpeg).to_string();
    assert!(body.len() < MAX_REQUEST_BYTES);
}

/// Test 4: the valid German answer gives `die Tasse` (f, plural `die Tassen`) and `der Tisch` (m).
#[test]
fn t04_the_valid_answer_gives_the_two_words() {
    let (mut rig, photo, client) = photo_rig();
    client.say(&fixture("P9/valid-de.json"), Some(9_300));
    let result = rig.app.photo_vocab("de", &photo, access(&client)).unwrap();
    assert_eq!(result.words.len(), 2);
    let cup = &result.words[0];
    assert_eq!(
        (
            cup.target.as_str(),
            cup.article.as_str(),
            cup.gender.as_str()
        ),
        ("die Tasse", "die", "f")
    );
    assert_eq!(
        (cup.en.as_str(), cup.plural.as_str()),
        ("cup", "die Tassen")
    );
    assert!(cup.ticked);
    assert_eq!(result.words[1].target, "der Tisch");
    assert_eq!(result.words[1].gender, "m");
    assert_eq!(result.charge_micros, Some(9_300));
    assert!(!result.cached);
    assert_eq!(
        (result.width, result.height),
        (300, 400),
        "turned upright by its orientation"
    );
}

fn object(target: &str, article: &str, gender: &str) -> Value {
    json!({"en": "thing", "target": target, "article": article, "gender": gender,
           "plural": "", "confidence": 0.9})
}

fn answer_of(objects: Vec<Value>) -> String {
    json!({ "objects": objects }).to_string()
}

/// Test 5: V4 (es `el agua` f kept, `el mesa` f dropped; fr `l'arbre` m kept; de `das Tisch` m
/// dropped), V3 (gender `n` in Spanish dropped) and V1 (not JSON: "The AI answer could not be
/// used.").
#[test]
fn t05_the_rules_v1_to_v5_drop_only_the_failing_object() {
    let (mut rig, photo, client) = photo_rig();
    client.say(
        &answer_of(vec![
            object("el agua", "el", "f"),
            object("el mesa", "el", "f"),
            object("el libro", "el", "n"),
            object("la silla", "la", "f"),
        ]),
        None,
    );
    assert_eq!(
        vocab(&mut rig, "es", &photo, &client).unwrap(),
        ["el agua", "la silla"]
    );
    client.say(
        &answer_of(vec![
            object("l'arbre", "l'", "m"),
            object("le arbre", "le", "m"),
        ]),
        None,
    );
    assert_eq!(vocab(&mut rig, "fr", &photo, &client).unwrap(), ["l'arbre"]);
    client.say(
        &answer_of(vec![
            object("das Tisch", "das", "m"),
            object("der Stuhl", "der", "m"),
        ]),
        None,
    );
    assert_eq!(
        vocab(&mut rig, "de", &photo, &client).unwrap(),
        ["der Stuhl"]
    );
    // V2: a duplicate target is dropped.
    client.say(
        &answer_of(vec![
            object("der Hund", "der", "m"),
            object("der Hund", "der", "m"),
        ]),
        None,
    );
    let another = rig.outside("another.png", &png(&noise(80, 60)));
    assert_eq!(
        vocab(&mut rig, "de", &another, &client).unwrap(),
        ["der Hund"]
    );
    // V1: not JSON, or an object that breaks the schema, rejects everything.
    for bad in [
        "Here are the words: die Tasse".to_string(),
        json!({"objects": []}).to_string(),
        json!({"objects": [{"en": "cup"}]}).to_string(),
        answer_of(vec![object("el libro", "el", "n")]),
    ] {
        let fresh = rig.outside("other.jpg", &png(&noise(64, 48)));
        client.say(&bad, None);
        let error = error_of(rig.app.photo_vocab("es", &fresh, access(&client)));
        assert_eq!(error.code, ErrorCode::AiInvalid);
        assert_eq!(error.message, "The AI answer could not be used.");
    }
}

/// Test 6: V6: the forms table says `Tisch` is masculine, so `die Tisch` (f) is dropped.
#[test]
fn t06_the_forms_table_overrules_the_models_gender() {
    let (mut rig, photo, client) = photo_rig();
    client.say(
        &answer_of(vec![
            object("die Tisch", "die", "f"),
            object("die Tasse", "die", "f"),
        ]),
        None,
    );
    assert_eq!(
        vocab(&mut rig, "de", &photo, &client).unwrap(),
        ["die Tasse"]
    );
}

/// Test 7: an object with confidence 0.4 is returned unticked.
#[test]
fn t07_a_doubtful_object_is_unticked() {
    let (mut rig, photo, client) = photo_rig();
    let mut doubtful = object("der Tisch", "der", "m");
    doubtful["confidence"] = json!(0.4);
    client.say(
        &answer_of(vec![doubtful, object("die Tasse", "die", "f")]),
        None,
    );
    let words = rig
        .app
        .photo_vocab("de", &photo, access(&client))
        .unwrap()
        .words;
    assert_eq!(
        words
            .iter()
            .map(|w| (w.target.as_str(), w.ticked))
            .collect::<Vec<_>>(),
        [("der Tisch", false), ("die Tasse", true)]
    );
}

fn word(en: &str, target: &str, article: &str, gender: &str, plural: &str) -> PhotoWordIn {
    PhotoWordIn {
        en: en.into(),
        target: target.into(),
        article: article.into(),
        gender: gender.into(),
        plural: plural.into(),
    }
}

/// Test 8: `photo_save` of two words makes two vocabulary items in `de.personal.photo`, targets
/// `die Tasse` and `der Tisch`, English `cup` and `table`, two new cards each.
#[test]
fn t08_saving_two_words_makes_two_items_with_two_new_cards() {
    let (mut rig, _photo, _client) = photo_rig();
    let saved = rig
        .app
        .photo_save(
            "de",
            &[
                word("cup", "die Tasse", "die", "f", "die Tassen"),
                word("table", "der Tisch", "der", "m", "die Tische"),
            ],
        )
        .unwrap();
    assert_eq!((saved.added, saved.already), (2, 0));
    let db = rig.db();
    let mut statement = db
        .prepare(
            "SELECT target, en, skill_id, kind, source_kind FROM items
             WHERE source_kind = 'photo' ORDER BY target",
        )
        .unwrap();
    let rows: Vec<(String, String, String, String, String)> = statement
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "der Tisch");
    assert_eq!(rows[0].1, "[\"table\"]");
    assert_eq!(rows[1].0, "die Tasse");
    assert_eq!(rows[1].1, "[\"cup\"]");
    for row in &rows {
        assert_eq!(
            (row.2.as_str(), row.3.as_str()),
            ("de.personal.photo", "vocab")
        );
    }
    let cards: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM cards c JOIN items i ON i.id = c.item_id
             WHERE i.source_kind = 'photo' AND c.state = 'new'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(cards, 4);
    // The same words again add nothing.
    let again = rig
        .app
        .photo_save("de", &[word("cup", "die Tasse", "die", "f", "die Tassen")])
        .unwrap();
    assert_eq!((again.added, again.already), (0, 1));
    let error = error_of(
        rig.app
            .photo_save("de", &[word("", "die Tasse", "die", "f", "")]),
    );
    assert_eq!(error.code, ErrorCode::InvalidInput);
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            all_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// Test 9: after `photo_vocab` no image file exists anywhere in the data directory.
#[test]
fn t09_the_photo_is_never_stored() {
    let (mut rig, photo, client) = photo_rig();
    client.say(&fixture("P9/valid-de.json"), None);
    vocab(&mut rig, "de", &photo, &client).unwrap();
    let mut files = Vec::new();
    all_files(&rig.dir, &mut files);
    assert!(!files.is_empty(), "the store and the cache are there");
    for file in files {
        let name = file.to_string_lossy().to_lowercase();
        assert!(
            !(name.ends_with(".jpg")
                || name.ends_with(".jpeg")
                || name.ends_with(".png")
                || name.ends_with(".webp")),
            "{name}"
        );
        let bytes = fs::read(&file).unwrap();
        assert!(!bytes.starts_with(&[0xff, 0xd8, 0xff]), "{name} is a JPEG");
    }
}

/// Test 10: the same photo and language again makes no request.
#[test]
fn t10_the_same_photo_is_never_paid_for_twice() {
    let (mut rig, photo, client) = photo_rig();
    client.say(&fixture("P9/valid-de.json"), Some(9_300));
    vocab(&mut rig, "de", &photo, &client).unwrap();
    let second = rig.app.photo_vocab("de", &photo, access(&client)).unwrap();
    assert_eq!(client.requests(), 1);
    assert!(second.cached);
    assert_eq!(second.charge_micros, None);
    assert_eq!(second.words.len(), 2);
}

/// Test 11: a local model that rejects image parts: "This local model can't read images. Choose a
/// vision model in Settings > AI."; offline has its own line, and without a provider the first AI
/// action asks for consent.
#[test]
fn t11_a_local_model_that_cannot_see_says_so() {
    let (mut rig, photo, _client) = photo_rig();
    let local = Client::of(ProviderKind::Local);
    local.fail(AiError::Provider {
        provider: ProviderKind::Local,
        code: 400,
        message: "image input is not supported".into(),
    });
    let error = error_of(rig.app.photo_vocab("de", &photo, access(&local)));
    assert_eq!(
        error.message,
        "This local model can't read images. Choose a vision model in Settings > AI."
    );
    assert_eq!(error.code, ErrorCode::ProviderError);
    let offline = Client::new();
    offline.fail(AiError::Offline);
    let error = error_of(rig.app.photo_vocab("de", &photo, access(&offline)));
    assert_eq!(error.code, ErrorCode::Offline);
    assert_eq!(
        error.message,
        "Photo words need a connection or a local vision model."
    );
    let error = error_of(rig.app.photo_vocab("de", &photo, None));
    assert_eq!(error.code, ErrorCode::NeedsConsent);
    let missing = error_of(
        rig.app
            .photo_vocab("de", &rig.dir.join("gone.jpg"), access(&offline)),
    );
    assert_eq!(missing.message, "Parley could not read that file.");
    let text = rig.outside("note.jpg", b"not a picture");
    let unreadable = error_of(rig.app.photo_vocab("de", &text, access(&offline)));
    assert_eq!(unreadable.code, ErrorCode::UnsupportedMedia);
}

// ---------------------------------------------------------------------------------------------
// Acceptance tests: media.
// ---------------------------------------------------------------------------------------------

/// Test 12: a file Parley cannot read gives the unreadable-audio message, and a file of four hours
/// "This file is longer than 3 hours. Split it first."
#[test]
fn t12_unreadable_and_over_long_files_are_refused() {
    let mut rig = rig();
    let text = PathBuf::from("/media/notes.mp3");
    let error = error_of(rig.app.media_import("es", &text));
    assert_eq!(error.code, ErrorCode::UnsupportedMedia);
    assert_eq!(
        error.message,
        "Parley can't read this file's audio. It reads MP3, AAC or M4A, MP4, FLAC, OGG Vorbis, WAV, and MKV with those codecs."
    );
    let long = PathBuf::from("/media/long.mp3");
    rig.opener.add(&long, "sha-long", 240, 131);
    let error = error_of(rig.app.media_import("es", &long));
    assert_eq!(
        error.message,
        "This file is longer than 3 hours. Split it first."
    );
    assert_eq!(error.code, ErrorCode::FileTooLarge);
    assert!(rig.app.media_list("es").unwrap().is_empty());
}

/// Test 14: with publik API `media_import` of a 23-minute file asks for the batch confirmation;
/// `media_transcribe` without `confirmed` is `invalid_input`; with it, 13 sequential requests.
#[test]
fn t14_a_long_file_asks_before_it_spends() {
    let mut rig = rig();
    let (_path, plan) = rig.import("episode", 23, 13);
    assert!(plan.needs_confirmation);
    assert_eq!((plan.chunks_total, plan.calls, plan.minutes), (13, 13, 23));
    assert_eq!(
        plan.message.as_deref(),
        Some(
            "This file is 23 minutes long. Transcribing it with publik API makes 13 calls to ai.transcribe, about $0.14 (estimate)."
        )
    );
    let client = Client::new();
    for i in 0..13 {
        client.hear(json!({"text": format!("Frase {i}. Otra frase {i}.")}));
    }
    let error = error_of(rig.transcribe(&client, &plan.media_id, false));
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(error.message, "Confirm the transcription first.");
    assert_eq!(client.transcriptions(), 0);
    let mut progress = Vec::new();
    rig.app
        .media_transcribe_with(&plan.media_id, true, false, access(&client), &mut |p| {
            progress.push((p.done, p.total, p.cost_line.clone()))
        })
        .expect("confirmed");
    assert_eq!(client.transcriptions(), 13);
    for (i, request) in client.transcribed.lock().unwrap().iter().enumerate() {
        assert_eq!(
            request.audio,
            tiny_wav(i as i16 + 1),
            "chunk {} in order",
            i + 1
        );
        assert_eq!(request.model, "gpt-4o-mini-transcribe");
        assert_eq!(request.language, "es");
        assert_eq!(request.file_name, "chunk.wav");
    }
    assert_eq!(progress.len(), 13);
    assert_eq!(
        progress[0].2.as_deref(),
        Some("about $0.0030 a call (measured)")
    );
    assert_eq!((progress[12].0, progress[12].1), (13, 13));
    let transcript = rig.transcript(&plan.media_id);
    assert_eq!((transcript.chunks_done, transcript.chunks_total), (13, 13));
    assert_eq!(transcript.sentences.len(), 26);
    assert_eq!(
        transcript.timing_label.as_deref(),
        Some("approximate timing")
    );
    // A file of ten chunks or fewer needs no confirmation.
    let (_p, small) = rig.import("short", 5, 3);
    assert!(!small.needs_confirmation);
    assert_eq!(small.message, None);
}

/// Test 15: with the local provider there is no confirmation and no request to any network fake;
/// the local model transcribes, and the transcript is labelled approximate.
#[test]
fn t15_the_local_model_asks_for_nothing_and_sends_nothing() {
    let mut rig = rig();
    rig.app
        .settings_set(&json!({"ai": {"provider": "local"}}))
        .unwrap();
    let model = rig.dir.join("models/whisper/ggml-base.bin");
    fs::create_dir_all(model.parent().unwrap()).unwrap();
    fs::write(&model, b"a ggml model for tests, written by hand").unwrap();
    let (_path, plan) = rig.import("episode", 23, 13);
    assert!(!plan.needs_confirmation);
    assert_eq!(plan.message, None);
    assert!(plan.can_use_local);
    let client = Client::new();
    rig.app
        .media_transcribe_with(&plan.media_id, false, false, None, &mut |_| {})
        .expect("no confirmation is asked");
    assert_eq!(client.transcriptions() + client.requests(), 0);
    assert_eq!(*rig.whisper.0.lock().unwrap(), 13);
    let transcript = rig.transcript(&plan.media_id);
    assert_eq!(transcript.sentences.len(), 26);
    assert_eq!(
        transcript.timing_label.as_deref(),
        Some("approximate timing")
    );
}

/// Test 16: a 402 on chunk 5 leaves four chunks done and stops the job with the message and one
/// link; **Continue** makes the next request chunk 5.
#[test]
fn t16_a_payment_problem_stops_the_job_and_continue_resumes_it() {
    let mut rig = rig();
    let (_path, plan) = rig.import("episode", 23, 13);
    let client = Client::new();
    for i in 0..4 {
        client.hear(json!({"text": format!("Frase {i}.")}));
    }
    client.hear_fail(AiError::NeedsCredit {
        message: "Your publik balance is empty.".into(),
        top_up_url: "https://example.invalid/top-up".into(),
        offer: Default::default(),
    });
    let error = error_of(rig.transcribe(&client, &plan.media_id, true));
    assert_eq!(error.code, ErrorCode::NeedsCredit);
    assert_eq!(error.message, "Your publik balance is empty.");
    assert_eq!(
        error.action,
        Some(json!({"top_up_url": "https://example.invalid/top-up"}))
    );
    let transcript = rig.transcript(&plan.media_id);
    assert_eq!(transcript.chunks_done, 4);
    assert_eq!(transcript.sentences.len(), 4);
    assert_eq!(client.transcriptions(), 5);
    for i in 4..13 {
        client.hear(json!({"text": format!("Frase {i}.")}));
    }
    rig.transcribe(&client, &plan.media_id, true)
        .expect("Continue");
    let seen = client.transcribed.lock().unwrap();
    assert_eq!(seen[5].audio, tiny_wav(5), "the next request is chunk 5");
    assert_eq!(seen.len(), 5 + 9, "no finished chunk is sent again");
    drop(seen);
    assert_eq!(rig.transcript(&plan.media_id).chunks_done, 13);
}

/// Test 17: with `verbose_json` segments the sentence times are the segments' plus the chunk's
/// offset; with plain `json` they are interpolated by characters and labelled approximate.
#[test]
fn t17_sentence_times_follow_the_segments_or_the_characters() {
    let with = chunk_sentences(&fixture_json("P10/verbose-json.json"), 110_000, 110_000).unwrap();
    assert!(!with.approximate);
    assert_eq!(with.sentences.first().unwrap().start_ms, 111_000);
    assert_eq!(with.sentences.last().unwrap().end_ms, 114_000);
    for pair in with.sentences.windows(2) {
        assert_eq!(pair[0].end_ms, pair[1].start_ms);
    }
    let plain = chunk_sentences(&fixture_json("P10/plain.json"), 110_000, 20_000).unwrap();
    assert!(plain.approximate);
    assert_eq!(plain.sentences.first().unwrap().start_ms, 110_000);
    assert_eq!(plain.sentences.last().unwrap().end_ms, 130_000);
    assert_eq!(plain.sentences.len(), 2);
    // "Una frase." is 10 characters of 21: its share of 20 s.
    assert_eq!(plain.sentences[0].end_ms, 110_000 + 20_000 * 10 / 21);
}

/// Test 17 through the app: an own key with `whisper-1` is asked for `verbose_json`, and the
/// transcript then carries no approximate label.
#[test]
fn t17_a_model_with_segments_is_asked_for_them() {
    let mut rig = rig();
    rig.app
        .settings_set(&json!({"ai": {"provider": "own_key",
            "own_key": {"transcribe_model": "whisper-1"}}}))
        .unwrap();
    let (_path, plan) = rig.import("talk", 2, 1);
    let client = Client::of(ProviderKind::OwnKey);
    client.hear(fixture_json("P10/verbose-json.json"));
    rig.transcribe(&client, &plan.media_id, false).unwrap();
    assert_eq!(
        client.transcribed.lock().unwrap()[0].response_format,
        "verbose_json"
    );
    let transcript = rig.transcript(&plan.media_id);
    assert_eq!(transcript.timing_label, None);
    assert_eq!(
        transcript
            .sentences
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>(),
        ["Hola.", "¿Qué tal?", "Bien."]
    );
    assert_eq!(transcript.sentences[0].start_ms, 1_000);
}

/// Test 18: a segment `Hola. ¿Qué tal? Bien.` is three sentences.
#[test]
fn t18_a_segment_is_split_into_sentences() {
    assert_eq!(
        split_sentences("Hola. ¿Qué tal? Bien."),
        ["Hola.", "¿Qué tal?", "Bien."]
    );
}

const FIRST_REQUEST: &str = "P11/first-request.json";

/// A file whose one chunk has the sentences `texts`.
fn transcribed(rig: &mut Rig, name: &str, texts: &[String]) -> String {
    let (_path, plan) = rig.import(name, 2, 1);
    let client = Client::new();
    client.hear(json!({ "text": texts.join(" ") }));
    rig.transcribe(&client, &plan.media_id, false).unwrap();
    plan.media_id
}

/// Test 19: `media_translate` makes the §6.13 request (golden); a second tap makes none; T2 and T3
/// give "The AI answer could not be used."
#[test]
fn t19_a_sentence_is_translated_once() {
    let mut rig = rig();
    let id = transcribed(
        &mut rig,
        "food",
        &[
            "Hoy vamos a hablar de comida.".into(),
            "¿Qué desayunas normalmente?".into(),
        ],
    );
    let client = Client::new();
    client.say(&fixture("P11/valid.json"), Some(87));
    let english = rig.app.media_translate(&id, 1, access(&client)).unwrap();
    assert_eq!(english, "What do you usually have for breakfast?");
    let request = client.request(0);
    let body = request.body(false);
    let path = repo_root().join("tests/fixtures/ai").join(FIRST_REQUEST);
    if std::env::var("PARLEY_BLESS").as_deref() == Ok("12-photo-vocabulary-and-your-media") {
        fs::write(&path, serde_json::to_string_pretty(&body).unwrap() + "\n").unwrap();
    }
    let golden: Value = serde_json::from_str(&fs::read_to_string(&path).expect("the golden file"))
        .expect("the golden file is JSON");
    assert_eq!(body, golden);
    assert_eq!(body["model"], "publik-fast");
    assert_eq!(
        (body["max_tokens"].clone(), body["temperature"].clone()),
        (json!(150), json!(0))
    );
    assert_eq!(
        body["messages"][1]["content"],
        "CONTEXT (the sentence before, may be empty): \"Hoy vamos a hablar de comida.\"\nSENTENCE: \"¿Qué desayunas normalmente?\""
    );
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .starts_with("Translate SENTENCE from Spanish into natural English for a learner.")
    );
    // A second tap, also after the transcript is read again, makes no request.
    assert_eq!(
        rig.app.media_translate(&id, 1, access(&client)).unwrap(),
        english
    );
    assert_eq!(client.requests(), 1);
    assert_eq!(
        rig.transcript(&id).sentences[1].translation.as_deref(),
        Some("What do you usually have for breakfast?")
    );
    // T2 and T3.
    for bad in ["P11/too-long.json", "P11/spanish.json"] {
        client.say(&fixture(bad), Some(87));
        let error = error_of(rig.app.media_translate(&id, 0, access(&client)));
        assert_eq!(error.code, ErrorCode::AiInvalid, "{bad}");
        assert_eq!(error.message, "The AI answer could not be used.");
    }
    assert_eq!(rig.transcript(&id).sentences[0].translation, None);
    // Offline and no provider.
    let offline = Client::new();
    offline.fail(AiError::Offline);
    let error = error_of(rig.app.media_translate(&id, 0, access(&offline)));
    assert_eq!(
        error.message,
        "Translations need a connection or a local model."
    );
    assert_eq!(
        error_of(rig.app.media_translate(&id, 0, None)).code,
        ErrorCode::NeedsConsent
    );
    assert_eq!(
        error_of(rig.app.media_translate(&id, 9, access(&client))).message,
        "This sentence is no longer available."
    );
}

fn forty_two() -> Vec<String> {
    let first = ["uno", "dos", "tres", "cuatro", "cinco", "seis", "siete"];
    let second = ["rojo", "azul", "verde", "negro", "blanco", "gris"];
    (0..42)
        .map(|i| format!("Hablo con {} {}.", first[i / 6], second[i % 6]))
        .collect()
}

/// Test 20: **Translate all** with 42 untranslated sentences says "This makes 42 calls to
/// publik-fast, about $0.0037." before any request; confirmed, it makes the 42.
#[test]
fn t20_translate_all_confirms_a_big_batch_first() {
    let mut rig = rig();
    let id = transcribed(&mut rig, "forty", &forty_two());
    let transcript = rig.transcript(&id);
    assert_eq!(transcript.untranslated, 42);
    assert_eq!(
        transcript.translate_all_message.as_deref(),
        Some("This makes 42 calls to publik-fast, about $0.0037.")
    );
    let client = Client::new();
    let error = error_of(
        rig.app
            .media_translate_all(&id, false, access(&client), &mut |_| {}),
    );
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.message,
        "This makes 42 calls to publik-fast, about $0.0037."
    );
    assert_eq!(client.requests(), 0);
    for _ in 0..42 {
        client.say(r#"{"en": "This is a short English sentence."}"#, Some(87));
    }
    let mut last = 0;
    let done = rig
        .app
        .media_translate_all(&id, true, access(&client), &mut |p| last = p.done)
        .unwrap();
    assert_eq!((done.translated, last), (42, 42));
    assert_eq!(client.requests(), 42);
    assert_eq!(rig.transcript(&id).untranslated, 0);
    // Ten or fewer ask for nothing.
    let small = transcribed(&mut rig, "five", &forty_two()[..5]);
    assert_eq!(rig.transcript(&small).translate_all_message, None);
}

/// Test 21: `media_save_sentence` makes a phrase item in `es.personal.media` with the translation as
/// English; with no translation yet it makes one P11 request first.
#[test]
fn t21_a_saved_sentence_is_a_phrase_item() {
    let mut rig = rig();
    let id = transcribed(
        &mut rig,
        "food",
        &[
            "Hoy vamos a hablar de comida.".into(),
            "¿Qué desayunas normalmente?".into(),
        ],
    );
    let client = Client::new();
    client.say(&fixture("P11/valid.json"), Some(87));
    let added = rig
        .app
        .media_save_sentence(&id, 1, access(&client))
        .unwrap();
    assert!(added.added);
    assert_eq!(client.requests(), 1, "one P11 request first");
    let (kind, target, en, skill, source_ref): (String, String, String, String, String) = rig
        .db()
        .query_row(
            "SELECT kind, target, en, skill_id, source_ref FROM items WHERE id = ?1",
            [&added.item_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(kind, "phrase");
    assert_eq!(target, "¿Qué desayunas normalmente?");
    assert_eq!(en, "[\"What do you usually have for breakfast?\"]");
    assert_eq!(skill, "es.personal.media");
    assert_eq!(source_ref, id);
    assert!(rig.transcript(&id).sentences[1].saved);
    // Saved again: nothing new, no request.
    let again = rig
        .app
        .media_save_sentence(&id, 1, access(&client))
        .unwrap();
    assert!(!again.added);
    assert_eq!(again.item_id, added.item_id);
    assert_eq!(client.requests(), 1);
}

/// Test 22: **Play from here** after the file was moved: "The original file has moved. Import it
/// again to play it."; before, the file plays from the sentence's start.
#[test]
fn t22_play_from_here_needs_the_original_file() {
    let mut rig = rig();
    let id = transcribed(&mut rig, "food", &["Hoy vamos a hablar de comida.".into()]);
    let path = PathBuf::from("/media/food.mp3");
    rig.app.media_play(&id, 0).expect("plays");
    assert_eq!(rig.speakers.0.lock().unwrap().len(), 1);
    assert_eq!(rig.opener.clips.lock().unwrap()[0].1, 0);
    rig.opener.moved.lock().unwrap().insert(path.clone());
    let error = error_of(rig.app.media_play(&id, 0));
    assert_eq!(
        error.message,
        "The original file has moved. Import it again to play it."
    );
    assert_eq!(error.code, ErrorCode::NotFound);
    // Imported again from the new place, the transcript is kept and plays.
    let new_path = PathBuf::from("/media/new/food.mp3");
    rig.opener.add(&new_path, "sha-food", 2, 1);
    let plan = rig.app.media_import("es", &new_path).unwrap();
    assert!(plan.existing);
    assert_eq!(plan.media_id, id);
    assert_eq!(plan.calls, 0);
    rig.app.media_play(&id, 0).expect("plays again");
}

/// Test 23: a backup of a database with media rows has `path` empty in every row, and a file
/// restored from it asks to be imported again.
#[test]
fn t23_the_path_is_never_in_a_backup() {
    let mut rig = rig();
    let id = transcribed(
        &mut rig,
        "food",
        &[
            "Hoy vamos a hablar de comida.".into(),
            "¿Qué desayunas normalmente?".into(),
        ],
    );
    let client = Client::new();
    client.say(&fixture("P11/valid.json"), Some(87));
    rig.app.media_translate(&id, 1, access(&client)).unwrap();
    let before = rig.transcript(&id);
    let backup = rig.dir.join("backup.json");
    rig.app.backup_export(&backup).expect("exported");
    let text = fs::read_to_string(&backup).unwrap();
    let parsed: Value = serde_json::from_str(&text).unwrap();
    let files = parsed["media"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    for file in files {
        assert!(file["path"].is_null(), "path is empty");
    }
    assert!(!text.contains("/media/"), "no path anywhere in the backup");
    assert_eq!(parsed["media_sentences"].as_array().unwrap().len(), 2);

    let temp = tempfile::tempdir().unwrap();
    let mut other = build(
        temp.path(),
        &Arc::new(Opener::default()),
        &Arc::new(Speakers::default()),
        &Arc::new(Whisper::default()),
    );
    other.course_start("es").unwrap();
    fs::write(temp.path().join("in.json"), &text).unwrap();
    other
        .backup_import(&temp.path().join("in.json"))
        .expect("imported");
    assert_eq!(other.media_get(&id).unwrap(), before);
    let error = error_of(other.media_play(&id, 0));
    assert_eq!(
        error.message,
        "The original file has moved. Import it again to play it."
    );
    // A backup made before this module has neither array.
    let mut old = parsed.clone();
    old.as_object_mut().unwrap().remove("media");
    old.as_object_mut().unwrap().remove("media_sentences");
    let temp = tempfile::tempdir().unwrap();
    let mut third = build(
        temp.path(),
        &Arc::new(Opener::default()),
        &Arc::new(Speakers::default()),
        &Arc::new(Whisper::default()),
    );
    third.course_start("es").unwrap();
    fs::write(
        temp.path().join("old.json"),
        serde_json::to_string(&old).unwrap(),
    )
    .unwrap();
    third
        .backup_import(&temp.path().join("old.json"))
        .expect("an old backup imports");
    assert!(third.media_get(&id).is_err());
}

/// The offline lines of transcription, and a file whose transcription needs the local model when no
/// provider is chosen.
#[test]
fn transcription_offline_and_without_a_provider() {
    let mut rig = rig();
    let (_path, plan) = rig.import("talk", 2, 1);
    let offline = Client::new();
    offline.hear_fail(AiError::Offline);
    let error = error_of(rig.transcribe(&offline, &plan.media_id, false));
    assert_eq!(error.code, ErrorCode::Offline);
    assert_eq!(
        error.message,
        "Transcription needs a connection or the local model."
    );
    assert_eq!(rig.transcript(&plan.media_id).chunks_done, 0);
    // The file moved after it was imported.
    rig.opener
        .moved
        .lock()
        .unwrap()
        .insert(PathBuf::from("/media/talk.mp3"));
    let client = Client::new();
    let error = error_of(rig.transcribe(&client, &plan.media_id, false));
    assert_eq!(
        error.message,
        "The original file has moved. Import it again to transcribe it."
    );
    assert_eq!(client.transcriptions(), 0);
    // An unknown file.
    assert_eq!(
        error_of(rig.app.media_get("media-unknown")).code,
        ErrorCode::NotFound
    );
}
