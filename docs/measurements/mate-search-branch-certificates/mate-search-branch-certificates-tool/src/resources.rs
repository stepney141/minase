use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::io;
use std::mem::size_of;

use serde_json::{Value, json};

use crate::graph::Stop;

pub(crate) fn fits(counted: usize, request: usize, budget: usize) -> bool {
    counted
        .checked_add(request)
        .is_some_and(|total| total <= budget)
}

pub(crate) struct Memory {
    budget: Option<usize>,
    counted: usize,
    pub(crate) peak: usize,
}

impl Memory {
    pub(crate) fn new(budget: Option<usize>, counted: usize) -> Self {
        Self {
            budget,
            counted,
            peak: counted,
        }
    }

    pub(crate) fn check(&self, request: usize) -> Result<(), Stop> {
        if self
            .budget
            .is_some_and(|limit| !fits(self.counted, request, limit))
        {
            return Err(Stop::MemoryBudget);
        }
        Ok(())
    }

    pub(crate) fn add(&mut self, bytes: usize) {
        self.counted += bytes;
        self.peak = self.peak.max(self.counted);
    }

    pub(crate) fn release(&mut self, bytes: usize) {
        self.counted -= bytes;
    }

    pub(crate) fn reserve_vec<T>(
        &mut self,
        vec: &mut Vec<T>,
        additional: usize,
    ) -> Result<(), Stop> {
        let required = vec.len().checked_add(additional).ok_or(Stop::Allocation)?;
        let old = vec.capacity();
        if required <= old {
            return Ok(());
        }
        self.reserve_vec_exact(vec, grown_capacity::<T>(old, required))
    }

    pub(crate) fn reserve_vec_exact<T>(
        &mut self,
        vec: &mut Vec<T>,
        new: usize,
    ) -> Result<(), Stop> {
        let old_bytes = vec.capacity() * size_of::<T>();
        let new_bytes = new.checked_mul(size_of::<T>()).ok_or(Stop::Allocation)?;
        self.check(new_bytes)?;
        vec.try_reserve_exact(new - vec.len())
            .map_err(|_| Stop::Allocation)?;
        // Account for both allocations at the point where a resize may copy.
        self.add(vec.capacity() * size_of::<T>());
        self.release(old_bytes);
        Ok(())
    }

    pub(crate) fn reserve_deque<T>(&mut self, deque: &mut VecDeque<T>) -> Result<(), Stop> {
        let old = deque.capacity();
        if deque.len() < old {
            return Ok(());
        }
        let required = old.checked_add(1).ok_or(Stop::Allocation)?;
        let new = grown_capacity::<T>(old, required);
        self.check(new.checked_mul(size_of::<T>()).ok_or(Stop::Allocation)?)?;
        deque.try_reserve_exact(new - deque.len())
            .map_err(|_| Stop::Allocation)?;
        self.add(deque.capacity() * size_of::<T>());
        self.release(old * size_of::<T>());
        Ok(())
    }

    pub(crate) fn reserve_map<K: Eq + Hash, V>(
        &mut self,
        map: &mut HashMap<K, V>,
        additional: usize,
    ) -> Result<(), Stop> {
        let required = map.len().checked_add(additional).ok_or(Stop::Allocation)?;
        if required <= map.capacity() {
            return Ok(());
        }
        let old_bytes = hash_bytes::<K, V>(map.capacity());
        // std's SwissTable uses power-of-two buckets, with a maximum load of
        // 7/8 (one empty bucket in tables with fewer than eight buckets).
        let buckets = match required {
            1..=3 => 4,
            4..=7 => 8,
            _ => required
                .saturating_add(required.div_ceil(7))
                .checked_next_power_of_two()
                .ok_or(Stop::Allocation)?,
        };
        self.check(bucket_bytes::<K, V>(buckets))?;
        map.try_reserve(additional).map_err(|_| Stop::Allocation)?;
        self.add(hash_bytes::<K, V>(map.capacity()));
        self.release(old_bytes);
        Ok(())
    }
}

fn grown_capacity<T>(old: usize, required: usize) -> usize {
    // Match Rust's amortized growth, including its minimum nonzero capacity.
    let minimum = match size_of::<T>() {
        1 => 8,
        2..=1024 => 4,
        _ => 1,
    };
    required.max(old.saturating_mul(2)).max(minimum)
}

pub(crate) fn hash_bytes<K, V>(capacity: usize) -> usize {
    if capacity == 0 {
        0
    } else {
        bucket_bytes::<K, V>(capacity.next_power_of_two())
    }
}

fn bucket_bytes<K, V>(buckets: usize) -> usize {
    // One control byte per bucket, plus one 16-byte control group on x86-64.
    // This omits alignment padding and allocator metadata.
    buckets.saturating_mul(size_of::<(K, V)>() + 1).saturating_add(16)
}

#[derive(Default)]
pub(crate) struct GraphResources {
    pub(crate) vertices_len: usize,
    pub(crate) vertices_capacity: usize,
    pub(crate) timed_vertices_capacity: usize,
    pub(crate) edges_len: usize,
    pub(crate) edges_capacity: usize,
    pub(crate) stacked_edges: usize,
    pub(crate) opened_edges: u64,
    pub(crate) index_len: usize,
    pub(crate) index_capacity: usize,
    pub(crate) index_bytes: usize,
    pub(crate) vertex_key_bytes: usize,
    pub(crate) peak_bytes: usize,
}

impl GraphResources {
    pub(crate) fn report(&self) -> Value {
        json!({
            "vertices_len": self.vertices_len,
            "vertices_capacity": self.vertices_capacity,
            "timed_vertices_capacity": self.timed_vertices_capacity,
            "edges_len": self.edges_len,
            "edges_capacity": self.edges_capacity,
            "stacked_edges": self.stacked_edges,
            "opened_edges": self.opened_edges,
            "index_len": self.index_len,
            "index_capacity": self.index_capacity,
            "index_bytes": self.index_bytes,
            "vertex_key_bytes": self.vertex_key_bytes,
            "counted_peak_bytes": self.peak_bytes,
        })
    }
}

pub(crate) fn reset_branch_high_water_marks() -> io::Result<()> {
    const CLEAR_REFS: &str = "/proc/self/clear_refs";
    std::fs::write(CLEAR_REFS, b"5").map_err(|error| {
        io::Error::new(error.kind(), format!("resetting VmHWM via {CLEAR_REFS}: {error}"))
    })?;
    #[cfg(feature = "alloc-diagnostics")]
    crate::alloc_diagnostics::reset_peak();
    Ok(())
}

pub(crate) fn sample_process(row: &mut Value) -> io::Result<()> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let read_kib = |field| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(field))
            .and_then(|value| {
                let mut parts = value.split_whitespace();
                let kib = parts.next()?.parse::<u64>().ok()?;
                (parts.next() == Some("kB") && parts.next().is_none()).then_some(kib)
            })
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("missing or invalid {field} in /proc/self/status"),
                )
            })
    };
    row["vm_size_kib"] = json!(read_kib("VmSize:")?);
    row["vm_rss_kib"] = json!(read_kib("VmRSS:")?);
    row["vm_hwm_kib"] = json!(read_kib("VmHWM:")?);
    #[cfg(feature = "alloc-diagnostics")]
    {
        let (current, peak) = crate::alloc_diagnostics::bytes();
        row["heap_bytes"] = json!(current);
        row["heap_peak_bytes"] = json!(peak);
    }
    Ok(())
}
