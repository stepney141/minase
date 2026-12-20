#[derive(Clone, Copy)]
pub(crate) enum Work {
    Moves,
    Checks,
    Key,
    Lookup,
    RebuildPosition,
    CreateGame,
    PlayGame,
    OrderReplies,
}

#[cfg(not(feature = "profile"))]
#[inline(always)]
pub(crate) fn time<T>(_: Work, work: impl FnOnce() -> T) -> T {
    work()
}

#[cfg(not(feature = "profile"))]
pub(crate) fn take() -> Option<serde_json::Value> {
    None
}

#[cfg(feature = "profile")]
mod enabled {
    use std::cell::Cell;
    use std::time::Instant;

    use serde_json::{Value, json};

    use super::Work;

    const NAMES: [&str; 8] = [
        "legal_moves",
        "check_filter",
        "make_key",
        "table_lookup",
        "rebuild_position",
        "create_game",
        "play_and_unplay_game",
        "order_evasions",
    ];

    type Totals = [(u64, u64); NAMES.len()];

    thread_local! {
        static TOTALS: Cell<Totals> = const { Cell::new([(0, 0); NAMES.len()]) };
    }

    pub(crate) fn time<T>(kind: Work, work: impl FnOnce() -> T) -> T {
        #[expect(clippy::disallowed_methods, reason = "diagnostic operation timer")]
        let start = Instant::now();
        let result = work();
        #[expect(clippy::disallowed_methods, reason = "diagnostic operation timer")]
        let ns = start.elapsed().as_nanos() as u64;
        TOTALS.with(|cell| {
            let mut totals = cell.get();
            let (time, calls) = &mut totals[kind as usize];
            *time += ns;
            *calls += 1;
            cell.set(totals);
        });
        result
    }

    pub(crate) fn take() -> Option<Value> {
        Some(Value::Object(TOTALS.with(|cell| {
            NAMES
                .into_iter()
                .zip(cell.take())
                .map(|(name, (ns, calls))| (name.to_owned(), json!({ "ns": ns, "calls": calls })))
                .collect()
        })))
    }
}

#[cfg(feature = "profile")]
pub(crate) use enabled::{take, time};
