//! Thor-native bookmark store.
//!
//! Persists to the platform application-support / data directory:
//! - macOS: `~/Library/Application Support/Thor/bookmarks.json`
//! - Linux: `~/.local/share/Thor/bookmarks.json`
//! - Windows: `%APPDATA%/Thor/bookmarks.json`
//!
//! Optional import from Chrome Bookmarks JSON via
//! [`crate::dx::cmd_palette::parse_chrome_bookmarks`].

use crate::dx::cmd_palette::{parse_chrome_bookmarks, PaletteItem, PaletteItemType};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Single Thor bookmark entry persisted in `bookmarks.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub created_at: u64,
}

impl Bookmark {
    pub fn new(title: impl Into<String>, url: impl Into<String>) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let url = url.into();
        let title = title.into();
        let id = format!("bm_{}_{}", now, simple_hash(&url));
        Self {
            id,
            title,
            url,
            folder: None,
            created_at: now,
        }
    }

    pub fn with_folder(mut self, folder: impl Into<String>) -> Self {
        self.folder = Some(folder.into());
        self
    }

    pub fn to_palette_item(&self) -> PaletteItem {
        let badge = self.folder.clone().unwrap_or_else(|| "Thor".to_string());
        PaletteItem::new(
            self.id.clone(),
            self.title.clone(),
            PaletteItemType::Bookmark,
            self.url.clone(),
            Some(badge),
            Some(bookmark_icon_for_url(&self.url)),
            "Bookmarks",
            None,
        )
    }
}

#[derive(Deserialize)]
struct BookmarkFile {
    bookmarks: Vec<Bookmark>,
}

/// Durable Thor bookmark store backed by a JSON file.
#[derive(Debug, Clone)]
pub struct BookmarkStore {
    path: PathBuf,
    bookmarks: Vec<Bookmark>,
}

impl BookmarkStore {
    /// Platform data directory for Thor (`…/Thor`).
    pub fn platform_data_dir() -> PathBuf {
        crate::paths::thor_data_dir()
    }

    /// Default bookmarks file path under the platform data dir.
    pub fn default_path() -> PathBuf {
        Self::platform_data_dir().join("bookmarks.json")
    }

    /// Open (or create) the store at the platform default path.
    pub fn open() -> io::Result<Self> {
        Self::open_at(Self::default_path())
    }

    /// Open (or create) the store at an explicit path (useful for tests).
    pub fn open_at(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let bookmarks = read_bookmarks(&path)?;
        Ok(Self { path, bookmarks })
    }

    /// Open under a parent directory (writes `{dir}/bookmarks.json`).
    pub fn open_in(dir: impl AsRef<Path>) -> io::Result<Self> {
        Self::open_at(dir.as_ref().join("bookmarks.json"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn list(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    pub fn add(
        &mut self,
        title: impl Into<String>,
        url: impl Into<String>,
    ) -> io::Result<Bookmark> {
        self.add_bookmark(Bookmark::new(title, url))
    }

    /// Add multiple bookmarks in a single transaction to prevent O(N^2) I/O overhead.
    pub fn add_batch(
        &mut self,
        bookmarks: impl IntoIterator<Item = Bookmark>,
    ) -> io::Result<usize> {
        self.update(|entries| {
            let mut added = 0;
            for bookmark in bookmarks {
                if !entries.iter().any(|b| b.url == bookmark.url) {
                    entries.push(bookmark);
                    added += 1;
                }
            }
            (added, added > 0)
        })
    }

    pub fn add_bookmark(&mut self, bookmark: Bookmark) -> io::Result<Bookmark> {
        self.update(|entries| {
            if let Some(existing) = entries.iter().find(|b| b.url == bookmark.url) {
                return (existing.clone(), false);
            }
            entries.push(bookmark.clone());
            (bookmark, true)
        })
    }

    pub fn rename(&mut self, id: &str, title: &str) -> io::Result<bool> {
        let title = title.trim();
        if title.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Enter a bookmark title",
            ));
        }
        self.update(|entries| {
            let Some(bookmark) = entries.iter_mut().find(|bookmark| bookmark.id == id) else {
                return (false, false);
            };
            let changed = bookmark.title != title;
            if changed {
                bookmark.title = title.to_owned();
            }
            (true, changed)
        })
    }

    pub fn remove(&mut self, id: &str) -> io::Result<bool> {
        self.remove_matching(|bookmark| bookmark.id == id)
    }

    pub fn remove_by_url(&mut self, url: &str) -> io::Result<bool> {
        self.remove_matching(|bookmark| bookmark.url == url)
    }

    fn remove_matching(&mut self, matches: impl Fn(&Bookmark) -> bool) -> io::Result<bool> {
        self.update(|entries| {
            let before = entries.len();
            entries.retain(|bookmark| !matches(bookmark));
            let removed = entries.len() != before;
            (removed, removed)
        })
    }

    /// Import from Chrome Bookmarks JSON (roots/bookmark_bar/…).
    /// Skips URLs already present. Returns count newly added.
    pub fn import_chrome_json(&mut self, chrome_json: &str) -> io::Result<usize> {
        let parsed = parse_chrome_bookmarks(chrome_json)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        self.add_batch(parsed.into_iter().filter_map(|item| {
            if item.item_type != PaletteItemType::Bookmark {
                return None;
            }
            let mut bookmark = Bookmark::new(item.title, item.path_or_url);
            bookmark.folder = item.badge;
            if item.id.starts_with("bm_") {
                bookmark.id = item.id;
            }
            Some(bookmark)
        }))
    }

    /// Import from the user's Chrome profile Bookmarks file when present.
    pub fn import_from_chrome_profile(&mut self) -> io::Result<usize> {
        match crate::dx::cmd_palette::read_chrome_bookmarks_json() {
            Some(json) => self.import_chrome_json(&json),
            None => Ok(0),
        }
    }

    pub fn to_palette_items(&self) -> Vec<PaletteItem> {
        self.bookmarks
            .iter()
            .map(Bookmark::to_palette_item)
            .collect()
    }

    /// Seed with Thor default bookmarks when the store is empty.
    pub fn seed_defaults_if_empty(&mut self) -> io::Result<bool> {
        self.update(|entries| {
            if !entries.is_empty() {
                return (false, false);
            }
            for item in crate::dx::cmd_palette::get_default_bookmarks() {
                let mut bookmark = Bookmark::new(item.title, item.path_or_url);
                bookmark.id = item.id;
                bookmark.folder = item.badge;
                entries.push(bookmark);
            }
            (true, true)
        })
    }

    fn update<T>(&mut self, edit: impl FnOnce(&mut Vec<Bookmark>) -> (T, bool)) -> io::Result<T> {
        let _lock = lock_store(&self.path)?;
        let mut entries = read_bookmarks(&self.path)?;
        let (result, changed) = edit(&mut entries);
        if changed {
            persist(&self.path, &entries)?;
        }
        self.bookmarks = entries;
        Ok(result)
    }
}

fn lock_store(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true);
    #[cfg(unix)]
    options
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let lock = options.open(path.with_extension("lock"))?;
    let metadata = lock.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid bookmark lock",
        ));
    }
    #[cfg(unix)]
    if metadata.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Invalid bookmark lock owner",
        ));
    }

    // The OS releases this lock on close or exit. Keep its inode stable across writers.
    for _ in 0..50 {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "Bookmark store is busy",
    ))
}

fn persist(path: &Path, entries: &[Bookmark]) -> io::Result<()> {
    #[derive(Serialize)]
    struct Snapshot<'a> {
        bookmarks: &'a [Bookmark],
    }
    let json = serde_json::to_string_pretty(&Snapshot { bookmarks: entries })
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let mut random = [0; 16];
    getrandom::fill(&mut random)
        .map_err(|_| io::Error::other("Bookmark temporary filename unavailable"))?;
    let temp_path = path.with_extension(format!("{:032x}.tmp", u128::from_ne_bytes(random)));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut temp_file = options.open(&temp_path)?;
    let written = temp_file
        .write_all(json.as_bytes())
        .and_then(|()| temp_file.sync_all());
    drop(temp_file);
    let result = written.and_then(|()| fs::rename(&temp_path, path));
    if result.is_err() {
        let _ = fs::remove_file(temp_path);
    }
    result
}

fn read_bookmarks(path: &Path) -> io::Result<Vec<Bookmark>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Bookmark store must be a regular file",
        ));
    }
    #[cfg(unix)]
    {
        if metadata.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Bookmark store must be owned by the current user",
            ));
        }
        if metadata.mode() & 0o077 != 0 {
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
    }

    let mut raw = String::new();
    file.read_to_string(&mut raw)?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let file: BookmarkFile = serde_json::from_str(&raw)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(file.bookmarks)
}

fn bookmark_icon_for_url(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    let icon = if lower.contains("github") {
        "🐙"
    } else if lower.contains("google") || lower.contains("gemini") {
        "🔍"
    } else if lower.contains("mozilla") || lower.contains("mdn") {
        "📚"
    } else if lower.contains("stackoverflow") {
        "💬"
    } else if lower.contains("localhost") || lower.contains("127.0.0.1") {
        "⚙️"
    } else if lower.contains("docs.rs") {
        "📄"
    } else {
        "🔖"
    };
    icon.to_string()
}

fn simple_hash(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16777619);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_store_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "thor_bookmarks_test_{}_{}_{}",
            std::process::id(),
            nanos,
            NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_bookmark_store_crud_persistence() {
        let dir = temp_store_dir();
        let path = dir.join("bookmarks.json");

        {
            let mut store = BookmarkStore::open_at(&path).unwrap();
            assert!(store.list().is_empty());

            let a = store.add("Rust", "https://www.rust-lang.org").unwrap();
            let b = store.add("Thor", "https://github.com/thor/thor").unwrap();
            assert_eq!(store.list().len(), 2);
            assert!(a.id.starts_with("bm_"));
            assert_ne!(a.id, b.id);

            // Duplicate URL returns existing, does not grow.
            let dup = store
                .add("Rust Again", "https://www.rust-lang.org")
                .unwrap();
            assert_eq!(dup.id, a.id);
            assert_eq!(store.list().len(), 2);
        }

        #[cfg(unix)]
        {
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        }

        {
            let mut store = BookmarkStore::open_at(&path).unwrap();
            assert_eq!(store.list().len(), 2);
            #[cfg(unix)]
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
            assert!(store.remove(&store.list()[0].id.clone()).unwrap());
            assert_eq!(store.list().len(), 1);
        }

        {
            let store = BookmarkStore::open_at(&path).unwrap();
            assert_eq!(store.list().len(), 1);
            let items = store.to_palette_items();
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].item_type, PaletteItemType::Bookmark);
            assert_eq!(items[0].category, "Bookmarks");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn edits_persist_across_reopen_and_preserve_other_writers() {
        let dir = temp_store_dir();
        let mut first = BookmarkStore::open_in(&dir).unwrap();
        let mut second = BookmarkStore::open_in(&dir).unwrap();
        let saved = first.add("Saved page", "http://localhost/fixture").unwrap();
        let other = second
            .add("Another page", "http://localhost/another")
            .unwrap();

        assert!(first.rename(&saved.id, "  Renamed fixture  ").unwrap());
        let reopened = BookmarkStore::open_in(&dir).unwrap();
        assert_eq!(
            reopened.list(),
            &[
                Bookmark {
                    title: "Renamed fixture".into(),
                    ..saved.clone()
                },
                other.clone(),
            ]
        );
        assert!(second.rename(&saved.id, " ").is_err());
        assert!(second.remove(&saved.id).unwrap());
        assert!(!first.rename(&saved.id, "Do not recreate").unwrap());
        let reopened = BookmarkStore::open_in(&dir).unwrap();
        assert_eq!(reopened.list(), &[other]);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_bookmark_store_import_chrome_json() {
        let dir = temp_store_dir();
        let mut store = BookmarkStore::open_in(&dir).unwrap();

        let chrome = r#"{
            "roots": {
                "bookmark_bar": {
                    "type": "folder",
                    "name": "bookmark_bar",
                    "children": [
                        { "type": "url", "name": "Rust Docs", "url": "https://doc.rust-lang.org" },
                        { "type": "url", "name": "GitHub", "url": "https://github.com" }
                    ]
                }
            }
        }"#;

        let added = store.import_chrome_json(chrome).unwrap();
        assert_eq!(added, 2);
        assert_eq!(store.list().len(), 2);

        // Re-import should add nothing.
        let added2 = store.import_chrome_json(chrome).unwrap();
        assert_eq!(added2, 0);
        assert_eq!(store.list().len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_seed_defaults_if_empty() {
        let dir = temp_store_dir();
        let mut store = BookmarkStore::open_in(&dir).unwrap();
        assert!(store.seed_defaults_if_empty().unwrap());
        assert!(!store.list().is_empty());
        assert!(!store.seed_defaults_if_empty().unwrap());
        let _ = fs::remove_dir_all(&dir);
    }
}
