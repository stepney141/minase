use std::fmt;
use std::fs::File;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{
    Deserialize, Serialize,
    de::{self, DeserializeOwned, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Value};

use crate::kifu::{CanonicalRules, RecordedOutcome};
use tempfile::NamedTempFile;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribution {
    WindowsZip,
    MacOsApp,
    LinuxTarGz,
    LinuxAppImage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveMode {
    Normal,
    Portable,
}

#[derive(Debug, Error)]
pub enum PersistenceError {
    #[error("portable mode is unavailable for this distribution")]
    PortableUnsupported,
    #[error("missing parent directory for {0}")]
    MissingParent(PathBuf),
    #[error("file operation: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported schema version {0}")]
    SchemaVersion(u32),
}

pub fn resolve_save_directory(
    distribution: Distribution,
    mode: SaveMode,
    app_data: &Path,
    executable: &Path,
) -> Result<PathBuf, PersistenceError> {
    match (distribution, mode) {
        (_, SaveMode::Normal) => Ok(app_data.to_path_buf()),
        (Distribution::WindowsZip | Distribution::LinuxTarGz, SaveMode::Portable) => {
            Ok(parent(executable)?.to_path_buf())
        }
        (_, SaveMode::Portable) => Err(PersistenceError::PortableUnsupported),
    }
}

fn parent(path: &Path) -> Result<&Path, PersistenceError> {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| PersistenceError::MissingParent(path.to_path_buf()))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Versioned<T> {
    schema_version: u32,
    data: T,
}

pub fn save_json<T: Serialize>(path: &Path, data: &T) -> Result<(), PersistenceError> {
    let directory = parent(path)?;
    let mut temporary = NamedTempFile::new_in(directory)?;
    serde_json::to_writer(
        &mut temporary,
        &Versioned {
            schema_version: 1,
            data,
        },
    )?;
    temporary.flush()?;
    temporary.as_file().sync_all()?;
    // tempfile::persist atomically replaces the destination on Unix and Windows.
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<T, PersistenceError> {
    let reader = BufReader::new(File::open(path)?);
    let document: Versioned<UniqueJson> = serde_json::from_reader(reader)?;
    if document.schema_version != 1 {
        return Err(PersistenceError::SchemaVersion(document.schema_version));
    }
    Ok(serde_json::from_value(document.data.0)?)
}

// Deserialize nested objects before converting to the requested type so duplicate
// keys cannot be overwritten by serde_json::Value.
struct UniqueJson(Value);

impl<'de> Deserialize<'de> for UniqueJson {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct UniqueVisitor;

        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = Value;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("JSON with unique object keys")
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Value, E> {
                Ok(value.into())
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Value, E> {
                Ok(value.into())
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
                Ok(value.into())
            }
            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
                Ok(value.into())
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Value, E> {
                Ok(value.into())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
                let mut items = Vec::new();
                while let Some(UniqueJson(value)) = seq.next_element()? {
                    items.push(value);
                }
                Ok(Value::Array(items))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
                let mut items = Map::new();
                while let Some((key, UniqueJson(value))) = map.next_entry::<String, UniqueJson>()? {
                    if items.contains_key(&key) {
                        return Err(de::Error::custom(format!("duplicate object key: {key}")));
                    }
                    items.insert(key, value);
                }
                Ok(Value::Object(items))
            }
        }

        deserializer.deserialize_any(UniqueVisitor).map(Self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IndexEntry {
    pub file: PathBuf,
    pub played_at_ms: u64,
    pub black: String,
    pub white: String,
    pub rules: CanonicalRules,
    pub result: RecordedOutcome,
}

#[derive(Default)]
pub struct IndexFilter<'a> {
    pub from_ms: Option<u64>,
    pub through_ms: Option<u64>,
    pub player: Option<&'a str>,
    pub rules: Option<CanonicalRules>,
    pub result: Option<RecordedOutcome>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexSortKey {
    PlayedAt,
    Black,
    White,
    Rules,
    Result,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

pub fn filter_index<'a>(
    entries: &'a [IndexEntry],
    filter: &IndexFilter<'_>,
    key: IndexSortKey,
    order: SortOrder,
) -> Vec<&'a IndexEntry> {
    let mut selected: Vec<_> = entries
        .iter()
        .filter(|entry| {
            filter.from_ms.is_none_or(|time| entry.played_at_ms >= time)
                && filter
                    .through_ms
                    .is_none_or(|time| entry.played_at_ms <= time)
                && filter
                    .player
                    .is_none_or(|name| entry.black == name || entry.white == name)
                && filter.rules.is_none_or(|rules| entry.rules == rules)
                && filter.result.is_none_or(|result| entry.result == result)
        })
        .collect();
    selected.sort_by(|a, b| {
        let comparison = match key {
            IndexSortKey::PlayedAt => a.played_at_ms.cmp(&b.played_at_ms),
            IndexSortKey::Black => a.black.cmp(&b.black),
            IndexSortKey::White => a.white.cmp(&b.white),
            IndexSortKey::Rules => String::from(a.rules).cmp(&String::from(b.rules)),
            IndexSortKey::Result => a.result.cmp(&b.result),
        };
        let comparison = match order {
            SortOrder::Asc => comparison,
            SortOrder::Desc => comparison.reverse(),
        };
        comparison.then_with(|| a.file.cmp(&b.file))
    });
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::Rules;

    fn entries() -> Vec<IndexEntry> {
        [
            ("a", 50, "A", "B", Rules::JCSA, RecordedOutcome::Draw),
            ("b", 50, "B", "A", Rules::JCSA, RecordedOutcome::Draw),
            ("c", 20, "A", "C", Rules::JCSA, RecordedOutcome::Draw),
            ("d", 30, "A", "B", Rules::LISHOGI, RecordedOutcome::Draw),
            ("e", 40, "A", "B", Rules::JCSA, RecordedOutcome::BlackWin),
            ("f", 25, "C", "B", Rules::JCSA, RecordedOutcome::Draw),
        ]
        .into_iter()
        .map(|(file, time, black, white, rules, result)| IndexEntry {
            file: PathBuf::from(file),
            played_at_ms: time,
            black: black.into(),
            white: white.into(),
            rules: rules.into(),
            result,
        })
        .collect()
    }

    #[test]
    fn directories_follow_distribution_and_mode() {
        let normal = Path::new("app-data");
        let exe = Path::new("install/minase");
        for distribution in [
            Distribution::WindowsZip,
            Distribution::MacOsApp,
            Distribution::LinuxTarGz,
            Distribution::LinuxAppImage,
        ] {
            assert_eq!(
                resolve_save_directory(distribution, SaveMode::Normal, normal, exe).unwrap(),
                normal
            );
        }
        for distribution in [Distribution::WindowsZip, Distribution::LinuxTarGz] {
            assert_eq!(
                resolve_save_directory(distribution, SaveMode::Portable, normal, exe).unwrap(),
                Path::new("install")
            );
        }
        for distribution in [Distribution::MacOsApp, Distribution::LinuxAppImage] {
            assert!(matches!(
                resolve_save_directory(distribution, SaveMode::Portable, normal, exe),
                Err(PersistenceError::PortableUnsupported)
            ));
        }
    }

    #[test]
    fn saves_replaces_and_rejects_invalid_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.json");
        save_json(&path, &&entries()[..2]).unwrap();
        save_json(&path, &&entries()[..3]).unwrap();
        assert_eq!(load_json::<Vec<IndexEntry>>(&path).unwrap(), entries()[..3]);
        std::fs::write(&path, r#"{"schema_version":2,"data":[]}"#).unwrap();
        assert!(matches!(
            load_json::<Vec<IndexEntry>>(&path),
            Err(PersistenceError::SchemaVersion(2))
        ));
        std::fs::write(&path, "{").unwrap();
        assert!(matches!(
            load_json::<Vec<IndexEntry>>(&path),
            Err(PersistenceError::Json(_))
        ));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
        let missing = dir.path().join("missing/index.json");
        assert!(matches!(
            save_json(&missing, &&entries()[..1]),
            Err(PersistenceError::Io(_))
        ));
    }

    #[test]
    fn rejects_duplicate_keys_at_any_depth() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        for input in [
            r#"{"schema_version":1,"schema_version":1,"data":{}}"#,
            r#"{"schema_version":1,"data":{"x":1,"x":2}}"#,
            r#"{"schema_version":1,"data":[{"x":{"y":1,"y":2}}]}"#,
        ] {
            std::fs::write(&path, input).unwrap();
            assert!(matches!(
                load_json::<Value>(&path),
                Err(PersistenceError::Json(_))
            ));
        }
        let value =
            serde_json::json!([{"x": true, "y": null, "z": [-1, 1, 2.5, "word"]}, {"x": false}]);
        save_json(&path, &value).unwrap();
        assert_eq!(load_json::<Value>(&path).unwrap(), value);
    }

    #[test]
    fn rejects_noncanonical_index_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        for rules in ["JCSA", "invalid"] {
            let mut value = serde_json::to_value(entries()).unwrap();
            value[0]["rules"] = rules.into();
            save_json(&path, &value).unwrap();
            assert!(matches!(
                load_json::<Vec<IndexEntry>>(&path),
                Err(PersistenceError::Json(_))
            ));
        }
    }

    #[test]
    fn sorts_each_key_in_both_directions_with_ascending_file_ties() {
        let mut entries = entries();
        entries.push(IndexEntry {
            file: "g".into(),
            result: RecordedOutcome::WhiteWin,
            ..entries[0].clone()
        });
        entries.reverse();
        for (key, asc, desc) in [
            (IndexSortKey::PlayedAt, "cfdeabg", "abgedfc"),
            (IndexSortKey::Black, "acdegbf", "fbacdeg"),
            (IndexSortKey::White, "badefgc", "cadefgb"),
            (IndexSortKey::Rules, "abcefgd", "dabcefg"),
            (IndexSortKey::Result, "eabcdfg", "gabcdfe"),
        ] {
            for (order, expected) in [(SortOrder::Asc, asc), (SortOrder::Desc, desc)] {
                let actual: Vec<_> = filter_index(&entries, &IndexFilter::default(), key, order)
                    .into_iter()
                    .map(|entry| entry.file.clone())
                    .collect();
                let expected: Vec<_> = expected
                    .chars()
                    .map(|c| PathBuf::from(c.to_string()))
                    .collect();
                assert_eq!(actual, expected, "{key:?} {order:?}");
            }
        }
    }

    #[test]
    fn filters_and_sorts_fixed_entries() {
        let mut entries = entries();
        entries.reverse();
        let selected = filter_index(
            &entries,
            &IndexFilter {
                from_ms: Some(20),
                through_ms: Some(50),
                player: Some("A"),
                rules: Some(Rules::JCSA.into()),
                result: Some(RecordedOutcome::Draw),
            },
            IndexSortKey::PlayedAt,
            SortOrder::Desc,
        );
        let files = |selected: Vec<&IndexEntry>| {
            selected.iter().map(|e| e.file.clone()).collect::<Vec<_>>()
        };
        assert_eq!(files(selected), ["a", "b", "c"].map(PathBuf::from));
        let selected = filter_index(
            &entries,
            &IndexFilter {
                from_ms: Some(21),
                through_ms: Some(49),
                ..IndexFilter::default()
            },
            IndexSortKey::PlayedAt,
            SortOrder::Desc,
        );
        assert_eq!(files(selected), ["e", "d", "f"].map(PathBuf::from));
    }
}
