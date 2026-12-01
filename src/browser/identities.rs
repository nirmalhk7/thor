//! Identity metadata contains only names and stable IDs. CEF owns site data.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::session::Identity;

const REGISTRY: &str = "ThorIdentities.json";

pub(super) fn cache_path(root: &Path, id: u64) -> PathBuf {
    root.join("Identities").join(id.to_string())
}

pub(super) fn validate_name(name: &str) -> anyhow::Result<()> {
    anyhow::ensure!(!name.is_empty(), "Enter an identity name");
    anyhow::ensure!(name.chars().count() <= 48, "Use up to 48 characters");
    anyhow::ensure!(
        !name.chars().any(char::is_control),
        "Use a single-line name"
    );
    Ok(())
}

pub(super) fn load(root: &Path) -> anyhow::Result<Vec<Identity>> {
    let bytes = match fs::read(root.join(REGISTRY)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut saved: Vec<Identity> = serde_json::from_slice(&bytes)?;
    saved.sort_unstable_by_key(|entry| entry.id);
    let mut ids = HashSet::new();
    let mut names = HashSet::from(["default".to_owned()]);
    for entry in &saved {
        validate_name(&entry.name)?;
        anyhow::ensure!(
            !entry.disposable
                && entry.id != 0
                && entry.id != u64::MAX
                && entry.name.trim() == entry.name
                && ids.insert(entry.id)
                && names.insert(entry.name.to_lowercase()),
            "Invalid saved browsing identity"
        );
    }
    Ok(saved)
}

pub(super) fn save<'a>(
    root: &Path,
    entries: impl Iterator<Item = &'a Identity>,
) -> anyhow::Result<()> {
    let bytes = serde_json::to_vec(&entries.collect::<Vec<_>>())?;
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("Identity registry is unavailable"))?;
    let temporary = root.join(format!(
        ".ThorIdentities-{:032x}.tmp",
        u128::from_ne_bytes(nonce)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, root.join(REGISTRY)));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::session::BrowserSession;

    #[test]
    fn two_named_identities_reopen_with_distinct_storage_and_no_saved_pages() {
        let root = fixture_dir();
        let mut first = BrowserSession::default();
        let alpha = first.create_persistent_identity(&root, " Alpha ").unwrap();
        let beta = first.create_persistent_identity(&root, "Beta").unwrap();
        let disposable = first.add_identity("Transient", true).unwrap();
        let a_page = first.open_tab(alpha).unwrap();
        let b_page = first.open_tab(beta).unwrap();
        let origin = "http://127.0.0.1:41710/";
        first
            .record_navigation(a_page, origin, "Alpha fixture")
            .unwrap();
        first
            .record_navigation(b_page, origin, "Beta fixture")
            .unwrap();
        assert_eq!(first.most_recent_page(alpha), Some(a_page));
        assert_eq!(first.most_recent_page(beta), Some(b_page));
        assert_ne!(cache_path(&root, alpha), cache_path(&root, beta));
        drop(first);

        let mut restarted = BrowserSession::default();
        restarted.load_identities(&root).unwrap();
        assert_eq!(restarted.identity(alpha).unwrap().name, "Alpha");
        assert_eq!(restarted.identity(beta).unwrap().name, "Beta");
        assert!(!restarted.identity(alpha).unwrap().disposable);
        assert!(!restarted.identity(beta).unwrap().disposable);
        assert!(restarted.identity(disposable).is_err());
        assert!(restarted.summaries().is_empty());
        let reopened = restarted.open_tab(alpha).unwrap();
        assert_eq!(restarted.tab_identity(reopened), Ok(alpha));
        assert!(restarted
            .create_persistent_identity(&root, "alpha")
            .is_err());
        assert!(restarted
            .create_persistent_identity(&root, "Default")
            .is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skips_unclaimed_storage_and_keeps_session_unchanged_on_save_failure() {
        let root = fixture_dir();
        fs::create_dir_all(cache_path(&root, 1)).unwrap();
        fs::create_dir(root.join(REGISTRY)).unwrap();
        let mut session = BrowserSession::default();
        assert!(session.load_identities(&root).is_err());
        assert!(session.create_persistent_identity(&root, "Alpha").is_err());
        assert_eq!(session.identities().len(), 1);
        fs::remove_dir(root.join(REGISTRY)).unwrap();
        assert_eq!(
            session.create_persistent_identity(&root, "Beta").unwrap(),
            2
        );
        fs::remove_dir_all(root).unwrap();
    }

    fn fixture_dir() -> PathBuf {
        let mut nonce = [0; 16];
        getrandom::fill(&mut nonce).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "thor-identities-{:032x}",
            u128::from_ne_bytes(nonce)
        ));
        fs::create_dir(&dir).unwrap();
        dir
    }
}
