use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::io;
use std::mem::size_of;

use crate::graph::Stop;

pub fn fits(counted: usize, request: usize, budget: usize) -> bool {
    counted
        .checked_add(request)
        .is_some_and(|total| total <= budget)
}

pub struct Memory {
    budget: Option<usize>,
    counted: usize,
    pub peak: usize,
}

impl Memory {
    pub fn new(budget: Option<usize>, counted: usize) -> Self {
        Self {
            budget,
            counted,
            peak: counted,
        }
    }

    pub fn counted_bytes(&self) -> usize {
        self.counted
    }

    pub fn check(&self, request: usize) -> Result<(), Stop> {
        if self
            .budget
            .is_some_and(|limit| !fits(self.counted, request, limit))
        {
            return Err(Stop::MemoryBudget);
        }
        Ok(())
    }

    pub fn add(&mut self, bytes: usize) {
        self.counted += bytes;
        self.peak = self.peak.max(self.counted);
    }

    pub fn release(&mut self, bytes: usize) {
        self.counted -= bytes;
    }

    pub fn reserve_vec<T>(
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

    pub fn vec_growth<T>(vec: &Vec<T>, additional: usize) -> Result<usize, Stop> {
        let required = vec.len().checked_add(additional).ok_or(Stop::Allocation)?;
        if required <= vec.capacity() { return Ok(0); }
        grown_capacity::<T>(vec.capacity(), required).checked_mul(size_of::<T>()).ok_or(Stop::Allocation)
    }

    pub fn reserve_vec_exact<T>(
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

    pub fn reserve_deque<T>(&mut self, deque: &mut VecDeque<T>) -> Result<(), Stop> {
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

    pub fn map_growth<K, V>(map: &HashMap<K, V>, additional: usize) -> Result<usize, Stop> {
        let required = map.len().checked_add(additional).ok_or(Stop::Allocation)?;
        if required <= map.capacity() { return Ok(0); }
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
        Ok(bucket_bytes::<K, V>(buckets))
    }

    pub fn reserve_map<K: Eq + Hash, V>(
        &mut self, map: &mut HashMap<K, V>, additional: usize,
    ) -> Result<(), Stop> {
        let growth = Self::map_growth(map, additional)?;
        if growth == 0 { return Ok(()); }
        let old_bytes = hash_bytes::<K, V>(map.capacity());
        self.check(growth)?;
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

pub fn hash_bytes<K, V>(capacity: usize) -> usize {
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

pub fn process_kib(status: &str, field: &str) -> io::Result<u64> {
    status.lines().find_map(|line| line.strip_prefix(field))
        .and_then(|value| {
            let mut parts = value.split_whitespace();
            let kib = parts.next()?.parse::<u64>().ok()?;
            (parts.next() == Some("kB") && parts.next().is_none()).then_some(kib)
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("missing or invalid {field} in /proc/self/status")))
}

