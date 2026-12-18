//! publik's pages inside the app (docs/modules/21-publik-sign-in.md; ADR-0018): Sign in with
//! publik and **Get a plan** show a page of publik's inside the app, as publik's reference module
//! does for a Tauri app. The system browser never opens.
//!
//! On the desktop the page is a child window of the main window: incognito (it keeps nothing),
//! opening no new window, and only navigating to web pages; it holds no capability, so the page
//! cannot call a command. It ends when the page reaches a path under `/embed/done` (once that page
//! has loaded, so publik's work for it is over) or when the learner closes it.
//!
//! Android allows one web view (docs/modules/13-android.md), so there the page loads in the main
//! web view itself. Its origin is not the app's, so it gets no capability and cannot call a
//! command either. While it shows, navigation is limited to web pages. It ends when a page under
//! `/embed/done` has loaded, or when the app's own page loads again (the learner pressed Back);
//! then [`return_to_app`] takes the web view back to the app and the web view's cookies are
//! removed, as the desktop's incognito window keeps none.

use std::sync::mpsc;

use tauri::{AppHandle, Url};

/// How the page ended: `done` once `/embed/done` has loaded, `closed` when the learner closed the
/// window or went back to the app, or when there was nothing to show.
pub const DONE: &str = "done";
pub const CLOSED: &str = "closed";

/// Whether a navigation of publik's page is allowed: web pages and the in-page schemes, never a
/// link to another app.
pub fn allowed_scheme(scheme: &str) -> bool {
    matches!(scheme, "https" | "http" | "about" | "blob" | "data")
}

/// Whether a page is publik's end page: the path starts with `/embed/done`.
pub fn is_done_path(path: &str) -> bool {
    path.starts_with("/embed/done")
}

/// What a finished page load in the main web view means while publik's page shows there (Android):
/// the app's own origin is the learner going back (`closed`), publik's end page is `done`, and any
/// other page is publik's work in progress.
pub fn in_window_outcome(app_origin: &str, loaded: &Url) -> Option<&'static str> {
    if loaded.origin().ascii_serialization() == app_origin {
        Some(CLOSED)
    } else if is_done_path(loaded.path()) {
        Some(DONE)
    } else {
        None
    }
}

/// Shows `page_url` inside the app and blocks until it ends. Call it from a blocking thread, never
/// from the main thread or while a lock is held. On Android, call [`return_to_app`] once the work
/// that follows the page is finished.
pub fn show(app: &AppHandle, page_url: &str) -> &'static str {
    let Ok(url) = page_url.parse::<Url>() else {
        return CLOSED;
    };
    #[cfg(target_os = "android")]
    return in_window::show(app, url);
    #[cfg(not(target_os = "android"))]
    child_window::show(app, url)
}

/// Takes the main web view back to the app after publik's page has ended there, and removes its
/// cookies. Nothing to do on the desktop, whose child window has closed by then.
pub fn return_to_app(app: &AppHandle) {
    #[cfg(target_os = "android")]
    in_window::return_to_app(app);
    #[cfg(not(target_os = "android"))]
    let _ = app;
}

/// The hooks that watch the main web view while publik's page shows in it (Android). An empty
/// plugin elsewhere.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    #[cfg(target_os = "android")]
    return in_window::plugin();
    #[cfg(not(target_os = "android"))]
    tauri::plugin::Builder::new("publik-page").build()
}

#[cfg(not(target_os = "android"))]
mod child_window {
    use super::*;
    use tauri::webview::{NewWindowResponse, PageLoadEvent};
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

    /// The label of the one child window.
    const LABEL: &str = "publik-sign-in";

    pub fn show(app: &AppHandle, url: Url) -> &'static str {
        let Some(main) = app.get_webview_window("main") else {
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
                if matches!(page.event(), PageLoadEvent::Finished)
                    && is_done_path(page.url().path())
                {
                    let _ = done.send(DONE);
                    let _ = window.close();
                }
            });
        // A child of the main window on the desktop; iOS has no child windows and no in-window
        // version yet (ADR-0010), so there it is built on its own.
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
}

#[cfg(target_os = "android")]
mod in_window {
    use std::sync::{Mutex, PoisonError};

    use super::*;
    use tauri::Manager;
    use tauri::webview::PageLoadEvent;

    /// The page showing now: the app's origin and where its end is sent.
    static SHOWING: Mutex<Option<(String, mpsc::Sender<&'static str>)>> = Mutex::new(None);
    /// The app's own page, to go back to once publik's page has ended.
    static RETURN: Mutex<Option<Url>> = Mutex::new(None);

    pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
        tauri::plugin::Builder::new("publik-page")
            .on_navigation(|webview, url| {
                let showing = SHOWING.lock().unwrap_or_else(PoisonError::into_inner);
                webview.label() != "main" || showing.is_none() || allowed_scheme(url.scheme())
            })
            .on_page_load(|webview, page| {
                if webview.label() != "main" || !matches!(page.event(), PageLoadEvent::Finished) {
                    return;
                }
                let mut showing = SHOWING.lock().unwrap_or_else(PoisonError::into_inner);
                let Some((origin, _)) = showing.as_ref() else {
                    return;
                };
                let Some(outcome) = in_window_outcome(origin, page.url()) else {
                    return;
                };
                if outcome == CLOSED {
                    // The learner is back on the app's page already.
                    *RETURN.lock().unwrap_or_else(PoisonError::into_inner) = None;
                }
                if let Some((_, tx)) = showing.take() {
                    let _ = tx.send(outcome);
                }
            })
            .build()
    }

    pub fn show(app: &AppHandle, url: Url) -> &'static str {
        let Some(main) = app.get_webview_window("main") else {
            return CLOSED;
        };
        let Ok(here) = main.url() else { return CLOSED };
        let Ok(home) = here.join("/") else {
            return CLOSED;
        };
        let (tx, rx) = mpsc::channel();
        *SHOWING.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((here.origin().ascii_serialization(), tx));
        *RETURN.lock().unwrap_or_else(PoisonError::into_inner) = Some(home);
        if main.navigate(url).is_err() {
            SHOWING
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            RETURN.lock().unwrap_or_else(PoisonError::into_inner).take();
            return CLOSED;
        }
        rx.recv().unwrap_or(CLOSED)
    }

    pub fn return_to_app(app: &AppHandle) {
        if let Some(android) = tauri_plugin_parley_android::android(app) {
            android.clear_cookies();
        }
        let home = RETURN.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let (Some(home), Some(main)) = (home, app.get_webview_window("main")) {
            let _ = main.navigate(home);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_and_in_page_schemes_may_load() {
        for scheme in ["https", "http", "about", "blob", "data"] {
            assert!(allowed_scheme(scheme), "{scheme}");
        }
        for scheme in ["file", "tauri", "mailto", "parley", "javascript", "intent"] {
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

    fn url(s: &str) -> Url {
        s.parse().unwrap()
    }

    #[test]
    fn in_the_window_the_end_page_is_done_and_the_app_page_is_closed() {
        let app = "http://tauri.localhost";
        let outcome = |s: &str| in_window_outcome(app, &url(s));
        assert_eq!(outcome("https://publikhq.com/embed/done"), Some(DONE));
        assert_eq!(outcome("https://publikhq.com/embed/done?x=1"), Some(DONE));
        assert_eq!(outcome("http://tauri.localhost/"), Some(CLOSED));
        assert_eq!(
            outcome("http://tauri.localhost/index.html#/path"),
            Some(CLOSED)
        );
        assert_eq!(outcome("https://publikhq.com/embed/claim/t1"), None);
        assert_eq!(outcome("https://accounts.example.com/login"), None);
        // Another port or scheme is not the app.
        assert_eq!(outcome("https://tauri.localhost/"), None);
    }
}
