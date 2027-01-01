//! Desktop settings and atomic JSON file persistence.
//!
//! Settings live at `net.stepney141.minase/settings.json` under the OS standard
//! application data directory. Portable mode is unsupported. The settings file has
//! the envelope `{"schema_version": 1, "data": ...}`. Its `data` object stores
//! `window_width` and `window_height`, `language` (`ja` or `en`), `rules` (the
//! canonical `minase_core::Rules::to_string()` value), `sound_enabled`,
//! `human_vs_ai` settings (human side, time limit, ponder, and engine options),
//! and `ai_vs_ai` settings (independent Black and White engine seats). Loading
//! rejects duplicate JSON keys at every depth, unknown fields, JSON arrays,
//! and unknown schema versions.
//!
//! Writes use a temporary file in the destination directory, followed by `flush`,
//! `sync_all`, and an atomic rename to the destination. A missing settings file
//! initializes defaults. Recovery from a corrupted file requires an explicit reset
//! that preserves the existing file as `settings.json.<timestamp>.bak` by creating
//! a hard link before atomically replacing the original with defaults. An existing
//! backup is never overwritten, and a failed backup prevents the reset.

use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};

use minase_core::Rules;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

use crate::bundle::{DEFAULT_USI_HASH_MIB, default_threads_for_logical_cores};
use crate::kifu::CanonicalRules;

// The ranges match the spin options advertised by the USI engine.
macro_rules! engine_option {
    ($name:ident, $max:literal) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "u32", into = "u32")]
        pub struct $name(u32);

        impl $name {
            pub const MIN: Self = Self(1);
            pub const MAX: Self = Self($max);

            pub const fn new(value: u32) -> Option<Self> {
                if value >= Self::MIN.0 && value <= Self::MAX.0 {
                    Some(Self(value))
                } else {
                    None
                }
            }

            pub const fn get(self) -> u32 {
                self.0
            }
        }

        impl TryFrom<u32> for $name {
            type Error = &'static str;

            fn try_from(value: u32) -> Result<Self, Self::Error> {
                Self::new(value).ok_or(concat!(stringify!($name), " out of range"))
            }
        }

        impl From<$name> for u32 {
            fn from(value: $name) -> Self {
                value.get()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                std::fmt::Display::fmt(&self.0, f)
            }
        }
    };
}

engine_option!(EngineThreads, 256);
engine_option!(EngineHashMib, 65_536);
engine_option!(MultiPvCount, 35_856);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ja,
    En,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PlayerSideSelection {
    Black,
    White,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PersistedTimeLimit {
    FixedMovetime {
        movetime_ms: NonZeroU64,
    },
    Byoyomi {
        main_time_ms: u64,
        byoyomi_seconds: NonZeroU32,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EngineSeatSettings {
    pub time_limit: PersistedTimeLimit,
    pub threads: EngineThreads,
    pub usi_hash_mib: EngineHashMib,
    pub multipv: MultiPvCount,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HumanVsAiSettings {
    pub human_side: PlayerSideSelection,
    pub time_limit: PersistedTimeLimit,
    pub ponder: bool,
    pub engine_threads: EngineThreads,
    pub usi_hash_mib: EngineHashMib,
    pub multipv: MultiPvCount,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AiVsAiSettings {
    pub black: EngineSeatSettings,
    pub white: EngineSeatSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DesktopSettings {
    pub window_width: NonZeroU32,
    pub window_height: NonZeroU32,
    pub language: Language,
    pub rules: CanonicalRules,
    pub sound_enabled: bool,
    pub human_vs_ai: HumanVsAiSettings,
    pub ai_vs_ai: AiVsAiSettings,
}

impl DesktopSettings {
    pub fn default_for_cores(logical_cores: Option<NonZeroUsize>) -> Self {
        let threads = default_threads_for_logical_cores(logical_cores);
        let usi_hash_mib = EngineHashMib::new(DEFAULT_USI_HASH_MIB).expect("default hash in range");
        let default_time = PersistedTimeLimit::Byoyomi {
            main_time_ms: 600_000,
            byoyomi_seconds: NonZeroU32::new(10).expect("non-zero default byoyomi"),
        };
        let seat = EngineSeatSettings {
            time_limit: default_time,
            threads,
            usi_hash_mib,
            multipv: MultiPvCount::MIN,
        };
        Self {
            window_width: NonZeroU32::new(1240).expect("non-zero width"),
            window_height: NonZeroU32::new(820).expect("non-zero height"),
            language: Language::Ja,
            rules: Rules::JCSA.into(),
            sound_enabled: true,
            human_vs_ai: HumanVsAiSettings {
                human_side: PlayerSideSelection::Black,
                time_limit: default_time,
                ponder: false,
                engine_threads: threads,
                usi_hash_mib,
                multipv: MultiPvCount::MIN,
            },
            ai_vs_ai: AiVsAiSettings {
                black: seat.clone(),
                white: seat,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsLoadOutcome {
    Loaded(DesktopSettings),
    InitializedDefault(DesktopSettings),
}

#[derive(Debug, Error)]
pub enum PersistenceError {
    #[error("missing parent directory for {0}")]
    MissingParent(PathBuf),
    #[error("backup file already exists: {0}")]
    BackupExists(PathBuf),
    #[error("invalid backup stamp: {0}")]
    InvalidBackupStamp(String),
    #[error("file operation: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported schema version {0}")]
    SchemaVersion(u32),
}

pub fn default_app_data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("net.stepney141.minase"))
}

// Deserialize every map before converting to the target type, so duplicate
// keys are rejected even within arbitrary JSON values and tagged enums.
pub(crate) fn unique_json(input: &str) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::from_str::<UniqueJson>(input).map(|value| value.0)
}

struct UniqueJson(serde_json::Value);

impl<'de> Deserialize<'de> for UniqueJson {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::{Error, MapAccess, SeqAccess, Visitor};
        use serde_json::Value;
        struct UniqueVisitor;
        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = UniqueJson;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON without duplicate object keys")
            }
            fn visit_bool<E: Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(UniqueJson(Value::Bool(v)))
            }
            fn visit_i64<E: Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_u64<E: Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_f64<E: Error>(self, v: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| UniqueJson(Value::Number(n)))
                    .ok_or_else(|| E::custom("non-finite JSON number"))
            }
            fn visit_str<E: Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueJson(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(UniqueJson(value)) = seq.next_element()? {
                    values.push(value);
                }
                Ok(UniqueJson(Value::Array(values)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut values = serde_json::Map::new();
                while let Some((key, UniqueJson(value))) = map.next_entry::<String, UniqueJson>()? {
                    if values.contains_key(&key) {
                        return Err(A::Error::custom(format!("duplicate JSON key {key}")));
                    }
                    values.insert(key, value);
                }
                Ok(UniqueJson(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(UniqueVisitor)
    }
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), PersistenceError> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or_else(|| PersistenceError::MissingParent(path.to_path_buf()))?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = match std::fs::metadata(path) {
            Ok(metadata) => metadata.permissions(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::Permissions::from_mode(0o644)
            }
            Err(error) => return Err(error.into()),
        };
        temp.as_file().set_permissions(permissions)?;
    }
    temp.write_all(bytes)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Versioned<T> {
    schema_version: u32,
    data: T,
}

pub fn save_versioned_json<T: Serialize>(path: &Path, data: &T) -> Result<(), PersistenceError> {
    atomic_write(
        path,
        &serde_json::to_vec_pretty(&Versioned {
            schema_version: 1,
            data,
        })?,
    )
}

fn contains_json_array(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Array(_) => true,
        serde_json::Value::Object(fields) => fields.values().any(contains_json_array),
        _ => false,
    }
}

pub fn load_versioned_json<T: DeserializeOwned>(path: &Path) -> Result<T, PersistenceError> {
    let value = unique_json(&std::fs::read_to_string(path)?)?;
    if contains_json_array(&value) {
        return Err(PersistenceError::Json(serde::de::Error::custom(
            "unexpected JSON array in settings",
        )));
    }
    if !value.is_object() {
        return Err(PersistenceError::Json(serde::de::Error::custom(
            "expected JSON object",
        )));
    }
    let envelope: Versioned<serde_json::Value> = serde_json::from_value(value)?;
    if envelope.schema_version != 1 {
        return Err(PersistenceError::SchemaVersion(envelope.schema_version));
    }
    Ok(serde_json::from_value(envelope.data)?)
}

pub fn load_or_init_settings(
    path: &Path,
    logical_cores: Option<NonZeroUsize>,
) -> Result<SettingsLoadOutcome, PersistenceError> {
    match load_versioned_json(path) {
        Ok(settings) => Ok(SettingsLoadOutcome::Loaded(settings)),
        Err(PersistenceError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(SettingsLoadOutcome::InitializedDefault(
                DesktopSettings::default_for_cores(logical_cores),
            ))
        }
        Err(e) => Err(e),
    }
}

pub fn save_settings(path: &Path, settings: &DesktopSettings) -> Result<(), PersistenceError> {
    save_versioned_json(path, settings)
}

pub fn backup_and_reset_settings(
    path: &Path,
    stamp: &str,
    logical_cores: Option<NonZeroUsize>,
) -> Result<(PathBuf, DesktopSettings), PersistenceError> {
    if stamp.is_empty() || stamp.contains(['/', '\\', '\0']) || stamp.contains("..") {
        return Err(PersistenceError::InvalidBackupStamp(stamp.to_owned()));
    }
    let name = path
        .file_name()
        .ok_or_else(|| PersistenceError::MissingParent(path.to_path_buf()))?;
    let mut name = name.to_os_string();
    name.push(format!(".{stamp}.bak"));
    let backup = path.with_file_name(name);
    std::fs::hard_link(path, &backup).map_err(|err| {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            PersistenceError::BackupExists(backup.clone())
        } else {
            PersistenceError::Io(err)
        }
    })?;
    let defaults = DesktopSettings::default_for_cores(logical_cores);
    save_settings(path, &defaults)?;
    Ok((backup, defaults))
}
