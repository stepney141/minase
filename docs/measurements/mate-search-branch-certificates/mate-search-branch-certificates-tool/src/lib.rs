pub mod bounded_check;
pub mod certificate;
pub mod checker;
pub mod chu;
pub mod dump;
pub mod graph;
pub mod profile;
pub mod puzzle;
pub mod resources;
pub mod upper;
pub mod verify;

use std::time::Instant;

#[expect(clippy::disallowed_methods, reason = "Measure proof checking and bound legacy retries")]
pub fn now() -> Instant { Instant::now() }

#[expect(clippy::disallowed_methods, reason = "Report elapsed time without using it for proof decisions")]
pub fn elapsed(start: Instant) -> f64 { start.elapsed().as_secs_f64() }
