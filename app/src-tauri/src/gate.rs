//! publik's pages inside the app (docs/modules/21-publik-sign-in.md; ADR-0018): Sign in with
//! publik and **Get a plan** show a page of publik's in a child window of the main window, as
//! publik's reference module does for a Tauri app. The system browser never opens.
//!
//! The window is incognito (it keeps nothing), opens no new window, and may only navigate to web
//! pages; it holds no capability, so the page cannot call a command. It ends when the page reaches
//! a path under `/embed/done` (once that page has loaded, so publik's work for it is over) or when
//! the learner closes it.

use std::sync::mpsc;

use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// The label of the one child window.
const LABEL: &str = "publik-sign-in";

/// How the page ended: `done` once `/embed/done` has loaded, `closed` when the learner closed the
/// window, or when there was nothing to show.
pub const DONE: &str = "done";
pub const CLOSED: &str = "closed";

/// Whether a navigation of the child window is allowed: web pages and the in-page schemes, never
/// a link to another app.
pub fn allowed_scheme(scheme: &str) -> bool {
    matches!(scheme, "https" | "http" | "about" | "blob" | "data")
}

/// Whether a page is publik's end page: the path starts with `/embed/done`.
pub fn is_done_path(path: &str) -> bool {
    path.starts_with("/embed/done")
}

/// Shows `page_url` in a child window of "main" and blocks until it ends. Call it from a
/// blocking thread, never from the main thread or while a lock is held.
pub fn show(app: &AppHandle, page_url: &str) -> &'static str {
    let (Some(main), Ok(url)) = (app.get_webview_window("main"), page_url.parse::<Url>()) else {
        return CLOSED;
    };
    let (tx, rx) = mpsc::channel();
    let done = tx.clone();
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("Sign in with publik")
        .inner_size(480.0, 720.0)
        .incognito(true)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_navigation(|url| allowed_scheme(url.scheme()))
        .on_page_load(move |window, page| {
            if matches!(page.event(), PageLoadEvent::Finished) && is_done_path(page.url().path()) {
                let _ = done.send(DONE);
                let _ = window.close();
            }
        });
    // A child of the main window on the desktop. Android and iOS have no child windows (one web
    // view per activity), so there it is built on its own; an in-window sign-in for phones is
    // later work (docs/modules/13-android.md).
    #[cfg(desktop)]
    let built = builder.parent(&main).and_then(|builder| builder.build());
    #[cfg(mobile)]
    let built = {
        let _ = &main;
        builder.build()
    };
    let Ok(window) = built else { return CLOSED };
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            let _ = tx.send(CLOSED);
        }
    });
    rx.recv().unwrap_or(CLOSED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_and_in_page_schemes_may_load() {
        for scheme in ["https", "http", "about", "blob", "data"] {
            assert!(allowed_scheme(scheme), "{scheme}");
        }
        for scheme in ["file", "tauri", "mailto", "parley", "javascript"] {
            assert!(!allowed_scheme(scheme), "{scheme}");
        }
    }

    #[test]
    fn the_end_page_is_any_path_under_embed_done() {
        assert!(is_done_path("/embed/done"));
        assert!(is_done_path("/embed/done/ok"));
        assert!(!is_done_path("/embed/plan/t1"));
        assert!(!is_done_path("/embed/claim/t1"));
    }
}
