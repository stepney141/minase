use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use minase_desktop::kifu::{CanonicalRules, RecordedOutcome};
use minase_desktop::persistence::{
    IndexEntry, IndexFilter, IndexSortKey, PersistenceError, SortOrder, filter_index, load_json,
    save_json,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct IndexTimings {
    pub entries: usize,
    pub matched: usize,
    pub serialized_bytes: u64,
    pub save: Duration,
    pub load: Duration,
    pub filter_and_sort: Duration,
}

fn synthetic_index(count: usize) -> Vec<IndexEntry> {
    let jcsa = CanonicalRules::from(minase_core::Rules::JCSA);
    let lishogi = CanonicalRules::from(minase_core::Rules::LISHOGI);
    (0..count)
        .map(|i| IndexEntry {
            file: PathBuf::from(format!("game-{i}.mchu")),
            played_at_ms: i as u64,
            black: format!("player-{}", i % 10),
            white: format!("player-{}", (i % 10 + 1) % 10),
            rules: if i % 2 == 0 { jcsa } else { lishogi },
            result: match i % 3 {
                0 => RecordedOutcome::BlackWin,
                1 => RecordedOutcome::WhiteWin,
                _ => RecordedOutcome::Draw,
            },
        })
        .collect()
}

#[expect(
    clippy::disallowed_methods,
    reason = "the measurement example records actual save, load and filter durations"
)]
fn benchmark_index(path: &Path, count: usize) -> Result<IndexTimings, PersistenceError> {
    let entries = synthetic_index(count);
    let start = Instant::now();
    save_json(path, &entries)?;
    let save = start.elapsed();
    let serialized_bytes = std::fs::metadata(path)?.len();
    let start = Instant::now();
    let loaded: Vec<IndexEntry> = load_json(path)?;
    let load = start.elapsed();
    let start = Instant::now();
    let selected = filter_index(
        &loaded,
        &IndexFilter {
            player: Some("player-1"),
            result: Some(RecordedOutcome::Draw),
            ..IndexFilter::default()
        },
        IndexSortKey::White,
        SortOrder::Asc,
    );
    let filter_and_sort = start.elapsed();
    Ok(IndexTimings {
        entries: loaded.len(),
        matched: selected.len(),
        serialized_bytes,
        save,
        load,
        filter_and_sort,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let timings = benchmark_index(&directory.path().join("index.json"), 5000)?;
    println!("{}", serde_json::to_string(&timings)?);
    Ok(())
}
