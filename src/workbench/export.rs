use serde::Deserialize;
#[cfg(any(test, feature = "cef-runtime"))]
use serde_json::Value;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportKind {
    Collection,
    ThorCollection,
    Environment,
}

#[cfg(feature = "cef-runtime")]
impl ExportKind {
    pub(crate) fn file_name(&self) -> &'static str {
        match self {
            Self::Collection => "thor-collection.json",
            Self::ThorCollection => "thor-api-collection.json",
            Self::Environment => "thor-environment.json",
        }
    }
}

#[cfg(any(test, feature = "cef-runtime"))]
pub(crate) fn prepare(document: &Value) -> Result<Vec<u8>, String> {
    if !document.is_object() {
        return Err("An API export must be a JSON object.".into());
    }
    let mut bytes = serde_json::to_vec_pretty(document).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    if bytes.len() > 6 * 1024 * 1024 {
        return Err("The API export exceeds 6 MiB.".into());
    }
    Ok(bytes)
}

#[cfg(any(test, feature = "cef-runtime"))]
pub(crate) fn save(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::fs::{self, OpenOptions};
    use std::io::{self, Write};

    if !path.is_absolute() || path.file_name().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "No valid save location",
        ));
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select a regular file",
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce)
        .map_err(|_| io::Error::other("Export temporary file unavailable"))?;
    let temporary = path.with_file_name(format!(
        ".thor-export-{:032x}.tmp",
        u128::from_ne_bytes(nonce)
    ));
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn saves_parseable_json_at_the_selected_path() {
        let folder = std::env::temp_dir().join(format!("thor-api-export-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("fixture.json");
        let document = json!({"values":[{"key":"theme","value":"dark"}]});
        save(&path, &prepare(&document).unwrap()).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap(),
            document
        );
        assert!(save(&folder, b"invalid").is_err());
        #[cfg(unix)]
        {
            let symlink = folder.join("alias");
            std::os::unix::fs::symlink(&path, &symlink).unwrap();
            assert!(save(&symlink, b"invalid").is_err());
        }
        let changed = json!({"values":[]});
        save(&path, &prepare(&changed).unwrap()).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap(),
            changed
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
