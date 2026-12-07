//! The daily reminder (docs/modules/20-warmth.md, ADR-0017): a thread that asks the core once a
//! minute and shows what comes back as one desktop notification. It is sent from Rust, so the web
//! view needs no notification permission (`capabilities/default.json` stays `core:default`), and it
//! comes only while Parley is running, the window open or minimised. No command.

use std::time::Duration;

use parley_core::app::Parley;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::state::AppState;

/// How often the reminder is checked; its window is ten minutes, so a check a minute never
/// misses it while Parley runs.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// Shows one notification; a fake in tests.
pub trait Notifier {
    fn notify(&self, title: &str, body: &str);
}

/// The desktop's notifications, through tauri-plugin-notification.
pub struct DesktopNotifier(pub AppHandle);

impl Notifier for DesktopNotifier {
    fn notify(&self, title: &str, body: &str) {
        // A notification the system will not show is not tried again: the reminder is a courtesy,
        // never a nag.
        let _ = self
            .0
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show();
    }
}

/// One check: when the core says the reminder is due (`Parley::reminder_check`, which records the
/// day so it comes once), it is shown. Whether one was shown.
pub fn remind(app: &mut Parley, notifier: &dyn Notifier) -> bool {
    match app.reminder_check() {
        Ok(Some(note)) => {
            notifier.notify(&note.title, &note.body);
            true
        }
        _ => false,
    }
}

/// Starts the once-a-minute check for as long as Parley runs.
pub fn start(handle: AppHandle) {
    std::thread::spawn(move || {
        let notifier = DesktopNotifier(handle.clone());
        loop {
            std::thread::sleep(CHECK_EVERY);
            handle
                .state::<AppState>()
                .with(|parley| remind(parley, &notifier));
        }
    });
}
