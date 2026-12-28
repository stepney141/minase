use super::options::DeviceKind;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Measures one interval using the caller's clock.
pub(super) fn measure_interval<T>(
    now: &impl Fn() -> Instant,
    work: impl FnOnce() -> T,
) -> (T, Duration) {
    let start = now();
    let output = work();
    (output, now().duration_since(start))
}

/// The intervals of one update, in milliseconds. On CPU, backward includes forward.
#[derive(Default)]
pub(super) struct Timing {
    pub(super) forward: f64,
    pub(super) backward: f64,
    pub(super) optimizer: f64,
    pub(super) transfer: f64,
    pub(super) loss: f64,
}

impl Timing {
    pub(super) fn measure_cpu<W, G>(
        now: &impl Fn() -> Instant,
        weights: &mut W,
        backward: impl FnOnce(&W) -> super::train::Result<(f64, G)>,
        update: impl FnOnce(&mut W, &G) -> super::train::Result<()>,
    ) -> super::train::Result<Self> {
        let (result, backward) = measure_interval(now, || backward(weights));
        let (loss, gradient) = result?;
        let (result, optimizer) = measure_interval(now, || update(weights, &gradient));
        result?;
        Ok(Self::cpu(backward, optimizer, loss))
    }

    pub(super) fn cpu(backward: Duration, optimizer: Duration, loss: f64) -> Self {
        Self {
            backward: backward.as_secs_f64() * 1000.0,
            optimizer: optimizer.as_secs_f64() * 1000.0,
            loss,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(super) struct Measurements {
    updates: Timing,
    pub(super) supply: Duration,
    pub(super) elapsed: Duration,
    pub(super) diagnostic_seconds: f64,
}

impl Measurements {
    pub(super) fn record(&mut self, update: Timing) {
        self.updates.forward += update.forward;
        self.updates.backward += update.backward;
        self.updates.optimizer += update.optimizer;
        self.updates.transfer += update.transfer;
        self.updates.loss += update.loss;
    }
}

pub(super) struct ReportInfo {
    pub(super) name: String,
    pub(super) device: DeviceKind,
    pub(super) threads: usize,
    pub(super) steps: usize,
    pub(super) batch: usize,
    pub(super) profile: bool,
    pub(super) transfer_bytes: usize,
    pub(super) device_array_bytes: Option<usize>,
    pub(super) memory: Option<(usize, usize)>,
}

/// Aggregates the measurements for both LayerStack and Simple.
/// Throughput is the number of supplied positions divided by supply time in seconds.
/// `compute_ms` is the mean per-update sum of forward, backward, and optimizer time in milliseconds.
/// `elapsed_seconds` excludes diagnostic time from the total elapsed time.
pub(super) fn aggregate(info: ReportInfo, measurements: Measurements) -> Value {
    let total = measurements.updates;
    let n = info.steps as f64;
    let supply_seconds = measurements.supply.as_secs_f64();
    json!({
        "device": info.name,
        "threads": info.threads,
        "steps": info.steps,
        "batch": info.batch,
        "compute_ms": (total.forward + total.backward + total.optimizer) / n,
        "input_transfer_ms": total.transfer / n,
        "input_transfer_bytes": info.transfer_bytes,
        "device_array_bytes": info.device_array_bytes,
        "gpu_memory_used_bytes": info.memory.map(|(used, _)| used),
        "gpu_memory_total_bytes": info.memory.map(|(_, total)| total),
        "worker_positions_per_second": n * info.batch as f64 / supply_seconds,
        "supply_seconds": supply_seconds,
        "elapsed_seconds": measurements.elapsed.as_secs_f64() - measurements.diagnostic_seconds,
        "loss": total.loss / n,
        "profile": info.profile.then(|| json!({
            "forward_ms": total.forward / n,
            "backward_ms": total.backward / n,
            "optimizer_ms": total.optimizer / n,
            "cpu_backward_includes_forward": info.device == DeviceKind::Cpu,
        })),
    })
}

#[cfg(test)]
mod tests;
