use super::SaveDatabaseStatus;
use crate::error::{ColdShelfError, Result};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const BUNDLED_REVISION: &str = "df2356f7b0e9f252d512059eb17feb3babdc5901";
const BUNDLED: &[u8] = include_bytes!("../../data/ludusavi-manifest/manifest.yaml.gz");
const UPDATE_URL: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/refs/heads/data/data/manifest.yaml";
const MAX_BYTES: u64 = 32 * 1024 * 1024;
static LOADED: Mutex<Option<(PathBuf, Arc<Database>)>> = Mutex::new(None);

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Game {
    pub files: BTreeMap<String, FileRule>,
    pub registry: BTreeMap<String, FileRule>,
    pub install_dir: BTreeMap<String, serde::de::IgnoredAny>,
    pub cloud: BTreeMap<String, bool>,
    pub steam: StoreId,
    pub gog: StoreId,
    pub id: ExtraIds,
    pub alias: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct StoreId {
    pub id: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct ExtraIds {
    pub steam_extra: Vec<u64>,
    pub gog_extra: Vec<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct FileRule {
    pub tags: Vec<String>,
    pub when: Vec<Constraint>,
}

impl FileRule {
    pub fn includes_saves(&self) -> bool {
        self.tags.is_empty() || self.tags.iter().any(|tag| tag == "save")
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Constraint {
    pub os: Option<String>,
    pub store: Option<String>,
    #[serde(flatten)]
    pub unknown: BTreeMap<String, serde::de::IgnoredAny>,
}

pub(super) struct Database {
    pub games: BTreeMap<String, Game>,
    pub status: SaveDatabaseStatus,
}

fn invalid(message: impl Into<String>) -> ColdShelfError {
    ColdShelfError::InvalidInput(format!("Save-location database: {}", message.into()))
}

pub(super) fn parse(bytes: &[u8], status: SaveDatabaseStatus) -> Result<Database> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("download exceeds 32 MiB"));
    }
    let games: BTreeMap<String, Game> =
        serde_yaml_ng::from_slice(bytes).map_err(|error| invalid(error.to_string()))?;
    if games.is_empty() || games.len() > 100_000 {
        return Err(invalid("unexpected number of game entries"));
    }
    if games.iter().any(|(title, game)| {
        title.len() > 4096
            || game.files.len() > 2048
            || game.files.keys().any(|path| path.len() > 4096)
    }) {
        return Err(invalid("entry exceeds supported limits"));
    }
    Ok(Database {
        status: SaveDatabaseStatus {
            game_count: games.len(),
            ..status
        },
        games,
    })
}

fn read_limited(reader: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("file exceeds 32 MiB"));
    }
    Ok(bytes)
}

fn cache_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("save-locations").join("manifest.yaml.gz")
}

pub(super) fn load(cache_dir: &Path) -> Result<Arc<Database>> {
    let path = cache_path(cache_dir);
    let mut loaded = LOADED
        .lock()
        .map_err(|_| invalid("cache lock is poisoned"))?;
    if let Some((cached_path, database)) = loaded.as_ref() {
        if cached_path == &path {
            return Ok(Arc::clone(database));
        }
    }
    let database = match fs::File::open(&path) {
        Ok(file) => {
            let modified = file.metadata()?.modified()?;
            let bytes = read_limited(GzDecoder::new(file))?;
            let status = SaveDatabaseStatus {
                origin: "updated".into(),
                revision: blake3::hash(&bytes).to_hex().to_string(),
                game_count: 0,
                updated_at: Some(chrono::DateTime::<chrono::Utc>::from(modified).to_rfc3339()),
            };
            parse(&bytes, status)?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let bytes = read_limited(GzDecoder::new(BUNDLED))?;
            parse(
                &bytes,
                SaveDatabaseStatus {
                    origin: "bundled".into(),
                    revision: BUNDLED_REVISION.into(),
                    game_count: 0,
                    updated_at: None,
                },
            )?
        }
        Err(error) => return Err(error.into()),
    };
    let database = Arc::new(database);
    *loaded = Some((path, Arc::clone(&database)));
    Ok(database)
}

fn install_download(cache_dir: &Path, bytes: &[u8]) -> Result<SaveDatabaseStatus> {
    let database = parse(
        bytes,
        SaveDatabaseStatus {
            origin: "updated".into(),
            revision: blake3::hash(bytes).to_hex().to_string(),
            game_count: 0,
            updated_at: Some(chrono::Utc::now().to_rfc3339()),
        },
    )?;
    if database.games.len() < 1000 {
        return Err(invalid(
            "update is unexpectedly small; previous database was not changed",
        ));
    }
    let path = cache_path(cache_dir);
    let directory = path
        .parent()
        .ok_or_else(|| invalid("invalid cache directory"))?;
    fs::create_dir_all(directory)?;
    let mut output = tempfile::NamedTempFile::new_in(directory)?;
    {
        let mut compressor = GzEncoder::new(output.as_file_mut(), Compression::default());
        compressor.write_all(bytes)?;
        compressor.finish()?;
    }
    output.as_file_mut().sync_all()?;
    let mut loaded = LOADED
        .lock()
        .map_err(|_| invalid("cache lock is poisoned"))?;
    output.persist(&path).map_err(|error| error.error)?;
    let status = database.status.clone();
    *loaded = Some((path, Arc::new(database)));
    Ok(status)
}

/// Downloads only the public manifest, never game names, account IDs or local paths.
pub fn update_save_location_database(cache_dir: &Path) -> Result<SaveDatabaseStatus> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("ColdShelf/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| ColdShelfError::Http(error.to_string()))?;
    let response = client
        .get(UPDATE_URL)
        .send()
        .map_err(|error| ColdShelfError::Http(error.to_string()))?;
    if !response.status().is_success() {
        return Err(ColdShelfError::Http(format!(
            "Save-location database returned HTTP {}",
            response.status()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_BYTES)
    {
        return Err(invalid("download exceeds 32 MiB"));
    }
    install_download(cache_dir, &read_limited(response)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_snapshot_contains_the_requested_games() {
        let temp = tempfile::tempdir().unwrap();
        let database = load(temp.path()).unwrap();
        assert!(database.games.len() > 1000);
        assert_eq!(database.status.origin, "bundled");
        assert_eq!(database.games["20XX"].steam.id, Some(322110));
        assert_eq!(database.games["20XX"].cloud.get("steam"), Some(&true));
        assert!(database.games["20XX"]
            .files
            .contains_key("<winDocuments>/20XX"));
        assert!(database.games.contains_key("Dead Cells"));
    }

    #[test]
    fn failed_updates_do_not_replace_the_previous_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let original = load(temp.path()).unwrap().status.revision.clone();
        assert!(install_download(temp.path(), b"broken: [").is_err());
        assert!(install_download(temp.path(), b"One Game: {}").is_err());
        assert_eq!(load(temp.path()).unwrap().status.revision, original);
        assert!(!cache_path(temp.path()).exists());
    }

    #[test]
    fn validated_updates_survive_a_cold_load_and_failed_replacement() {
        let temp = tempfile::tempdir().unwrap();
        let bytes = read_limited(GzDecoder::new(BUNDLED)).unwrap();
        let updated = install_download(temp.path(), &bytes).unwrap();
        assert_eq!(updated.origin, "updated");
        assert_eq!(
            install_download(temp.path(), &bytes).unwrap().revision,
            updated.revision
        );
        assert!(install_download(temp.path(), b"not: [yaml").is_err());
        *LOADED.lock().unwrap() = None;
        let reloaded = load(temp.path()).unwrap();
        assert_eq!(reloaded.status.revision, updated.revision);
        assert_eq!(reloaded.status.origin, "updated");
    }

    #[test]
    fn limits_expanded_input_before_parsing() {
        assert!(read_limited(std::io::repeat(0)).is_err());
        assert!(parse(
            &vec![0; MAX_BYTES as usize + 1],
            SaveDatabaseStatus {
                origin: "updated".into(),
                revision: "invalid".into(),
                game_count: 0,
                updated_at: None,
            }
        )
        .is_err());
    }
}
