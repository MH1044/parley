//! Acceptance tests of module 20, warmth, in the desktop crate (docs/modules/20-warmth.md): the
//! daily reminder through a fake notifier, on the bundled courses, a data directory of its own, a
//! clock the test moves and a network that fails every call (invariant I3).

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use parley_app::commands::reminder::{Notifier, remind};
use parley_core::app::{Config, Env, Parley};
use parley_core::env::{Clock, FailingNet, LocalDate, SplitMix64};
use serde_json::json;

const DAY_MS: i64 = 86_400_000;
const MINUTE: i64 = 60_000;

/// A clock the test sets, at UTC+1, so the reminder's 19:00 is local time.
#[derive(Clone)]
struct TestClock(Arc<AtomicI64>);

impl Clock for TestClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    fn utc_offset_minutes(&self) -> i32 {
        60
    }
}

impl TestClock {
    /// Local time `hour:minute` on 2026-12-07 plus `days`.
    fn set(&self, days: i64, hour: i64, minute: i64) {
        let date = LocalDate {
            year: 2026,
            month: 12,
            day: 7,
        };
        let local = (date.days() + days) * DAY_MS + hour * 60 * MINUTE + minute * MINUTE;
        self.0.store(local - 60 * MINUTE, Ordering::SeqCst);
    }
}

/// Records every notification.
#[derive(Default)]
struct FakeNotifier(RefCell<Vec<(String, String)>>);

impl Notifier for FakeNotifier {
    fn notify(&self, title: &str, body: &str) {
        self.0
            .borrow_mut()
            .push((title.to_string(), body.to_string()));
    }
}

fn open(dir: &Path, clock: &TestClock) -> Parley {
    Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: parley_app::bundled::courses(),
            packs_lock: parley_app::bundled::PACKS_LOCK.to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
            rng: Box::new(SplitMix64::new(20)),
            fs: Box::new(parley_app::env::DirFs::new(dir.to_path_buf())),
            net: Box::new(FailingNet),
        },
    )
}

/// Acceptance test 10: past 19:00 with 12 of 20 XP, exactly one notification a day, which gives
/// today's figures and never the streak; after a restart the same evening, none; the next day,
/// one again. With the reminder off, none.
#[test]
fn t10_one_reminder_a_day_and_none_after_a_restart_the_same_evening() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock(Arc::new(AtomicI64::new(0)));
    clock.set(0, 9, 0);
    let mut app = open(dir.path(), &clock);
    app.app_start().unwrap();
    app.course_start("fr").unwrap();
    // A lesson in the morning: some XP, below the goal of 20.
    let lesson = app.lesson_start("fr.a1.u01.s01", "learn").unwrap();
    let first = &lesson.exercises[0];
    let answer = match &first.body {
        parley_core::exercise::Body::PickMeaning { answer_index, .. } => {
            parley_core::grading::Answer::Choice(*answer_index)
        }
        other => panic!("the first exercise is a pick_meaning, not {other:?}"),
    };
    app.exercise_submit(&lesson.session_id, &first.id, &answer, Some(3_000), false)
        .unwrap();
    let summary = app.lesson_finish(&lesson.session_id).unwrap();
    let xp = summary.daily_xp;
    assert!(xp > 0 && xp < 20, "{xp} XP");

    let notifier = FakeNotifier::default();
    clock.set(0, 19, 1);
    assert!(
        !remind(&mut app, &notifier),
        "the reminder is off by default"
    );
    app.settings_set(&json!({"reminder": {"enabled": true}}))
        .unwrap();
    clock.set(0, 18, 59);
    assert!(!remind(&mut app, &notifier));
    clock.set(0, 19, 1);
    assert!(remind(&mut app, &notifier));
    clock.set(0, 19, 2);
    assert!(!remind(&mut app, &notifier), "once a day");
    let shown = notifier.0.borrow().clone();
    assert_eq!(
        shown,
        [(
            "Parley".to_string(),
            format!("A few minutes of French today? You're at {xp} of 20 XP.")
        )]
    );
    assert!(!shown[0].1.to_lowercase().contains("streak"));

    // A restart the same evening reminds no more.
    drop(app);
    let mut app = open(dir.path(), &clock);
    app.app_start().unwrap();
    clock.set(0, 19, 5);
    assert!(!remind(&mut app, &notifier));
    // The next day at 19:00, with no XP yet, once again.
    clock.set(1, 19, 0);
    assert!(remind(&mut app, &notifier));
    assert_eq!(notifier.0.borrow().len(), 2);
    assert_eq!(
        notifier.0.borrow()[1].1,
        "A few minutes of French today? You're at 0 of 20 XP."
    );
}

/// Acceptance test 12: the web view still has no permission beyond `core:default`; the
/// notification is sent from Rust.
#[test]
fn t12_the_web_view_gets_no_notification_permission() {
    let text = include_str!("../capabilities/default.json");
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(value["permissions"], json!(["core:default"]));
}
