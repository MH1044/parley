//! Files the system picker hands out (docs/modules/13-android.md). On the desktop the picker gives
//! a path and nothing here does any work. On Android it gives a `content://` address, which has no
//! path:
//!
//! - a backup, a course pack or a photo is copied into `cache/picked/` when it is picked, and the
//!   copy's path is what the web view gets (one copy at a time: the next pick replaces it);
//! - a learner's own audio or video keeps its address, and `ContentMedia` (parley-audio) copies it
//!   for each read and deletes the copy straight after;
//! - a backup or course pack being saved is written to `cache/picked/` and then copied to the
//!   address the learner chose, and the cache copy is removed.
//!
//! The copying goes through the fs plugin's Rust side, which opens the address with the activity's
//! content resolver; the web view is granted none of its commands.

use std::path::Path;

use parley_core::error::{AppError, ErrorCode};
use tauri::AppHandle;

/// The scheme of an address the Android picker hands out.
pub const CONTENT_SCHEME: &str = "content://";

/// The name of a picked file's copy in `cache/picked/`: the kind, and the address's extension
/// when it has a short plain one (the photo reader and the decoders look at it), else `bin`.
pub fn picked_name(kind: &str, uri: &str) -> String {
    let ext = uri
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, e)| e)
        .filter(|e| (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or(if kind == "photo" { "jpg" } else { "json" });
    format!("{kind}.{}", ext.to_ascii_lowercase())
}

fn unreadable() -> AppError {
    AppError::new(ErrorCode::Storage, "Parley could not read that file.")
}

fn unwritable() -> AppError {
    AppError::new(ErrorCode::Storage, "Parley could not save that file.")
}

/// Runs `write` on a path for `dest`: `dest` itself, or, for a `content://` address on Android, a
/// file in `cache/picked/` that is then copied to the address and removed.
pub fn write_to<T>(
    app: &AppHandle,
    dest: &str,
    write: impl FnOnce(&Path) -> Result<T, AppError>,
) -> Result<T, AppError> {
    if !dest.starts_with(CONTENT_SCHEME) {
        return write(Path::new(dest));
    }
    #[cfg(target_os = "android")]
    return android::write_through(app, dest, write);
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Err(unwritable())
    }
}

/// The path the web view gets for a file the picker returned: a path as it is; on Android a
/// `content://` address is kept for `media` and copied into `cache/picked/` for every other open
/// kind, while a save keeps its address for [`write_to`].
pub fn picked_path(
    app: &AppHandle,
    kind: &str,
    picked: tauri_plugin_dialog::FilePath,
) -> Result<Option<String>, AppError> {
    let url = match picked {
        tauri_plugin_dialog::FilePath::Path(path) => return Ok(Some(path.display().to_string())),
        tauri_plugin_dialog::FilePath::Url(url) => url,
    };
    if url.scheme() == "file" {
        return Ok(url.to_file_path().ok().map(|p| p.display().to_string()));
    }
    let uri = url.to_string();
    if !uri.starts_with(CONTENT_SCHEME) {
        return Ok(None);
    }
    if matches!(kind, "media" | "backup_export" | "course_pack_export") {
        return Ok(Some(uri));
    }
    #[cfg(target_os = "android")]
    return android::copy_in(app, kind, &uri).map(Some);
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Err(unreadable())
    }
}

#[cfg(target_os = "android")]
pub mod android {
    use std::io;
    use std::path::{Path, PathBuf};

    use parley_audio::ContentCopier;
    use parley_core::audio::MediaError;
    use tauri::{AppHandle, Manager};
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    use super::*;

    fn picked_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|_| unreadable())?
            .join("cache")
            .join("picked");
        std::fs::create_dir_all(&dir).map_err(|_| unreadable())?;
        Ok(dir)
    }

    fn content_url(uri: &str) -> io::Result<FilePath> {
        uri.parse::<tauri::Url>()
            .map(FilePath::Url)
            .map_err(io::Error::other)
    }

    /// Copies what `uri` names into `dest`.
    pub fn read(app: &AppHandle, uri: &str, dest: &Path) -> io::Result<()> {
        let mut from = app
            .fs()
            .open(content_url(uri)?, OpenOptions::new().read(true).clone())?;
        let mut to = std::fs::File::create(dest)?;
        io::copy(&mut from, &mut to).map(|_| ())
    }

    pub fn copy_in(app: &AppHandle, kind: &str, uri: &str) -> Result<String, AppError> {
        let dir = picked_dir(app)?;
        // One picked file at a time: an earlier one is never needed again.
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let dest = dir.join(picked_name(kind, uri));
        read(app, uri, &dest).map_err(|_| {
            let _ = std::fs::remove_file(&dest);
            unreadable()
        })?;
        Ok(dest.display().to_string())
    }

    pub fn write_through<T>(
        app: &AppHandle,
        dest: &str,
        write: impl FnOnce(&Path) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let local = picked_dir(app)?.join("saving.json");
        let result = write(&local).and_then(|value| {
            let copied = (|| -> io::Result<()> {
                let mut from = std::fs::File::open(&local)?;
                let mut to = app.fs().open(
                    content_url(dest)?,
                    OpenOptions::new().write(true).truncate(true).clone(),
                )?;
                io::copy(&mut from, &mut to).map(|_| ())
            })();
            copied.map(|_| value).map_err(|_| unwritable())
        });
        let _ = std::fs::remove_file(&local);
        result
    }

    /// `ContentMedia`'s copier on Android: the fs plugin's content resolver.
    pub struct Copier(pub AppHandle);

    impl ContentCopier for Copier {
        fn copy_to(&self, uri: &str, dest: &Path) -> Result<(), MediaError> {
            read(&self.0, uri, dest).map_err(|_| MediaError::Unreadable)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_copy_is_named_by_kind_and_extension() {
        assert_eq!(
            picked_name("photo", "content://media/external/images/media/12.JPG"),
            "photo.jpg"
        );
        assert_eq!(
            picked_name(
                "backup_import",
                "content://com.android.providers.downloads/doc/parley-backup-2026-12-18.json"
            ),
            "backup_import.json"
        );
        // An address with no extension takes the kind's usual one.
        assert_eq!(
            picked_name("photo", "content://media/external/images/media/12"),
            "photo.jpg"
        );
        assert_eq!(
            picked_name("course_pack_import", "content://x/document/msf%3A31"),
            "course_pack_import.json"
        );
    }
}
