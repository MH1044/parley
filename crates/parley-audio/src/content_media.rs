//! Media the system picker returns on Android (docs/modules/13-android.md): a `content://` address
//! has no file path, so the file is copied into the app's `cache/` folder, decoded, and the copy is
//! deleted straight away, whether decoding worked or not. An ordinary path is passed to
//! [`FileMedia`] untouched.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use parley_core::audio::{MediaError, MediaFile, MediaOpener};

use crate::media_decode::FileMedia;

/// The scheme of an address the Android system picker hands out.
const CONTENT_SCHEME: &str = "content://";

/// Copies what a `content://` address names into a file. On Android this is the activity's content
/// resolver; tests use a fake.
pub trait ContentCopier: Send + Sync {
    /// Writes the content of `uri` to `dest` (a file in the cache folder).
    fn copy_to(&self, uri: &str, dest: &Path) -> Result<(), MediaError>;
}

/// [`MediaOpener`] that resolves `content://` addresses through a [`ContentCopier`].
pub struct ContentMedia {
    copier: Box<dyn ContentCopier>,
    cache_dir: PathBuf,
    next: AtomicU64,
}

impl std::fmt::Debug for ContentMedia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentMedia").finish_non_exhaustive()
    }
}

/// Deletes the copy when it goes out of scope, so no way out of `with_local` leaves it behind.
struct Copy(PathBuf);

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl ContentMedia {
    /// Copies are made in `cache_dir` (the app's `cache/` folder).
    pub fn new(copier: Box<dyn ContentCopier>, cache_dir: PathBuf) -> ContentMedia {
        ContentMedia {
            copier,
            cache_dir,
            next: AtomicU64::new(0),
        }
    }

    /// Runs `f` on a file path for `path`: the path itself, or a temporary copy of the content.
    fn with_local<T>(
        &self,
        path: &Path,
        f: impl FnOnce(&Path) -> Result<T, MediaError>,
    ) -> Result<T, MediaError> {
        let Some(uri) = path.to_str().filter(|p| p.starts_with(CONTENT_SCHEME)) else {
            return f(path);
        };
        std::fs::create_dir_all(&self.cache_dir).map_err(|_| MediaError::Unreadable)?;
        // The extension helps the decoder choose a container; the address may carry none.
        let ext = uri
            .rsplit('/')
            .next()
            .and_then(|name| name.rsplit_once('.'))
            .map(|(_, e)| e)
            .filter(|e| (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("bin");
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let copy = Copy(self.cache_dir.join(format!("import-{n}.{ext}")));
        self.copier.copy_to(uri, &copy.0)?;
        f(&copy.0)
    }
}

impl MediaOpener for ContentMedia {
    fn open(&self, path: &Path) -> Result<Box<dyn MediaFile>, MediaError> {
        // The decoded file holds its samples, not the path, so the copy can go once it is built.
        self.with_local(path, |local| FileMedia.open(local))
    }

    fn clip(&self, path: &Path, start_ms: u64, max_ms: u64) -> Result<Vec<u8>, MediaError> {
        self.with_local(path, |local| FileMedia.clip(local, start_ms, max_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::wav;

    struct Fake(Vec<u8>);

    impl ContentCopier for Fake {
        fn copy_to(&self, uri: &str, dest: &Path) -> Result<(), MediaError> {
            if uri.contains("gone") {
                return Err(MediaError::Missing);
            }
            std::fs::write(dest, &self.0).map_err(|_| MediaError::Unreadable)
        }
    }

    fn cache_is_empty(dir: &Path) -> bool {
        std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
    }

    #[test]
    fn a_content_file_leaves_no_copy_after_decoding() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let media = ContentMedia::new(
            Box::new(Fake(wav(&vec![1000i16; 16_000], 1, 16_000))),
            cache.clone(),
        );
        let uri = Path::new("content://media/external/audio/42.wav");
        let file = media.open(uri).expect("opens");
        assert!(file.duration_ms() > 0);
        assert!(cache_is_empty(&cache));
        media.clip(uri, 0, 500).expect("clips");
        assert!(cache_is_empty(&cache));
    }

    #[test]
    fn a_copy_is_removed_when_decoding_fails_too() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let media = ContentMedia::new(Box::new(Fake(b"not audio".to_vec())), cache.clone());
        assert_eq!(
            media.open(Path::new("content://x/doc")).err(),
            Some(MediaError::Unreadable)
        );
        assert!(cache_is_empty(&cache));
        assert_eq!(
            media.open(Path::new("content://x/gone")).err(),
            Some(MediaError::Missing)
        );
    }
}
