use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::io;
use std::mem::size_of;
use std::num::NonZeroUsize;
use std::ops::{Index, IndexMut};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::graph::{PackedKey, Stop, Visits, key_bytes};
use crate::resources::{Memory, hash_bytes, process_kib};
use crate::retro::{PnReplyOrder, SearchStats};

pub(crate) fn visit_counts(
    visits: &Visits,
    stats: &SearchStats,
    earlier_reply_order_visits: u64,
    probe_evasion_candidates: u64,
    reply_order: PnReplyOrder,
) -> Value {
    let reply_order_visits = earlier_reply_order_visits + stats.reply_order_visits;
    let mut counts = json!({
        "generation_entries": visits.search - reply_order_visits,
        "reply_probes_in_generation": stats.reply_probes,
        "evasion_candidates_not_charged": stats.evasion_candidates + probe_evasion_candidates,
        "short_mate_probe_entries": visits.probe,
        "timed_repair_entries_in_generation": stats.repair_entries,
        "propagation_parents": visits.propagation,
        "verification_entries": visits.check,
        "total": visits.search + visits.probe + visits.propagation + visits.check,
    });
    if reply_order == PnReplyOrder::Closing {
        counts["reply_order_entries"] = json!(reply_order_visits);
    }
    counts
}

pub(crate) struct Checkpoint {
    target: NonZeroUsize,
    earlier_vertices: usize,
    earlier_peak: usize,
    earlier_reply_order_visits: u64,
    sample: Option<io::Result<Value>>,
}

impl Checkpoint {
    pub(crate) fn new(target: NonZeroUsize) -> Self {
        Self {
            target,
            earlier_vertices: 0,
            earlier_peak: 0,
            earlier_reply_order_visits: 0,
            sample: None,
        }
    }

    pub(crate) fn discarded_graph(&mut self, stats: &SearchStats) {
        self.earlier_vertices += stats.vertices;
        self.earlier_peak = self.earlier_peak.max(stats.resources.peak_bytes);
        self.earlier_reply_order_visits += stats.reply_order_visits;
    }

    pub(crate) fn after_insert(
        &mut self,
        stats: &SearchStats,
        visits: &Visits,
        memory: &Memory,
        probe_evasion_candidates: u64,
        reply_order: PnReplyOrder,
    ) {
        let vertices = self.earlier_vertices + stats.vertices;
        if self.sample.is_none() && vertices == self.target.get() {
            self.sample = Some((|| {
                let status = std::fs::read_to_string("/proc/self/status")?;
                Ok(json!({
                    "vertices": vertices,
                    "visits": visit_counts(
                        visits, stats, self.earlier_reply_order_visits,
                        probe_evasion_candidates, reply_order,
                    ),
                    "counted_bytes": memory.counted_bytes(),
                    "counted_peak_bytes": memory.peak.max(self.earlier_peak),
                    "vm_rss_kib": process_kib(&status, "VmRSS:")?,
                    "vm_hwm_kib": process_kib(&status, "VmHWM:")?,
                }))
            })());
        }
    }

    pub(crate) fn finish(self) -> io::Result<Value> {
        self.sample.unwrap_or(Ok(Value::Null))
    }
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

/// Segments of 4096 vertices or edges keep allocation calls infrequent while
/// limiting the unused tail to a few hundred KiB in each large graph array.
pub(crate) enum Array<T, const N: usize = 4096> {
    Flat(Vec<T>),
    Segmented { chunks: Vec<Vec<T>>, len: usize },
}

impl<T, const N: usize> Array<T, N> {
    pub(crate) fn new(segmented: bool) -> Self {
        if segmented {
            Self::Segmented { chunks: Vec::new(), len: 0 }
        } else {
            Self::Flat(Vec::new())
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Flat(vec) => vec.len(),
            Self::Segmented { len, .. } => *len,
        }
    }

    pub(crate) fn capacity(&self) -> usize {
        match self {
            Self::Flat(vec) => vec.capacity(),
            Self::Segmented { chunks, .. } => chunks.len() * N,
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        self.capacity() * size_of::<T>() + match self {
            Self::Flat(_) => 0,
            Self::Segmented { chunks, .. } => chunks.capacity() * size_of::<Vec<T>>(),
        }
    }

    pub(crate) fn reserve(&mut self, memory: &mut Memory, additional: usize) -> Result<(), Stop> {
        match self {
            Self::Flat(vec) => memory.reserve_vec(vec, additional),
            Self::Segmented { chunks, len } => {
                let required = len.checked_add(additional).ok_or(Stop::Allocation)?.div_ceil(N);
                let additional = required.saturating_sub(chunks.len());
                memory.reserve_vec(chunks, additional)?;
                for _ in 0..additional {
                    let mut chunk = Vec::new();
                    memory.reserve_vec_exact(&mut chunk, N)?;
                    chunks.push(chunk);
                }
                Ok(())
            }
        }
    }

    pub(crate) fn push(&mut self, value: T) {
        match self {
            Self::Flat(vec) => vec.push(value),
            Self::Segmented { chunks, len } => {
                chunks[*len / N].push(value);
                *len += 1;
            }
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        match self {
            Self::Flat(vec) => vec.get(index),
            Self::Segmented { chunks, len } => {
                (index < *len).then(|| &chunks[index / N][index % N])
            }
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &T> {
        (0..self.len()).map(|index| &self[index])
    }
}

impl<T, const N: usize> Index<usize> for Array<T, N> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("assigned graph index")
    }
}

impl<T, const N: usize> IndexMut<usize> for Array<T, N> {
    fn index_mut(&mut self, index: usize) -> &mut T {
        match self {
            Self::Flat(vec) => &mut vec[index],
            Self::Segmented { chunks, .. } => &mut chunks[index / N][index % N],
        }
    }
}

pub(crate) enum Keys<K> {
    Boxed(HashMap<Rc<K>, usize>),
    Packed(PackedKeys),
}

#[derive(Default)]
pub(crate) struct PackedKeys {
    index: HashMap<u64, usize>,
    entries: Vec<(usize, Option<NonZeroUsize>)>,
    bytes: Vec<u8>,
}

impl PackedKeys {
    fn encoding(&self, vertex: usize) -> &[u8] {
        let start = if vertex == 0 { 0 } else { self.entries[vertex - 1].0 };
        &self.bytes[start..self.entries[vertex].0]
    }
}

impl<K: PackedKey> Keys<K> {
    pub(crate) fn new(packed: bool) -> Self {
        if packed { Self::Packed(PackedKeys::default()) } else { Self::Boxed(HashMap::new()) }
    }

    pub(crate) fn find(&self, key: &K) -> Option<usize> {
        match self {
            Self::Boxed(index) => index.get(key).copied(),
            Self::Packed(keys) => {
                let hash = BuildHasherDefault::<DefaultHasher>::default().hash_one(key);
                let mut vertex = *keys.index.get(&hash)?;
                let mut bytes = [0; 182];
                let len = key.pack(&mut bytes);
                loop {
                    if keys.encoding(vertex) == &bytes[..len] {
                        return Some(vertex);
                    }
                    vertex = keys.entries[vertex].1?.get() - 1;
                }
            }
        }
    }

    pub(crate) fn insert(
        &mut self, memory: &mut Memory, key: K, vertex: usize, merge: bool,
    ) -> Result<Option<Rc<K>>, Stop> {
        match self {
            Self::Boxed(index) => {
                if merge { memory.reserve_map(index, 1)?; }
                memory.check(key_bytes::<K>())?;
                let key = Rc::new(key);
                memory.add(key_bytes::<K>());
                if merge { index.insert(Rc::clone(&key), vertex); }
                Ok(Some(key))
            }
            Self::Packed(keys) => {
                let mut bytes = [0; 182];
                let len = key.pack(&mut bytes);
                let hash = merge.then(|| BuildHasherDefault::<DefaultHasher>::default().hash_one(&key));
                let previous = hash.and_then(|hash| keys.index.get(&hash).copied());
                memory.reserve_vec(&mut keys.bytes, len)?;
                memory.reserve_vec(&mut keys.entries, 1)?;
                if merge && previous.is_none() { memory.reserve_map(&mut keys.index, 1)?; }
                keys.bytes.extend_from_slice(&bytes[..len]);
                keys.entries.push((keys.bytes.len(), previous.and_then(|id| NonZeroUsize::new(id + 1))));
                if let Some(hash) = hash { keys.index.insert(hash, vertex); }
                Ok(None)
            }
        }
    }

    pub(crate) fn read<'a>(&self, vertex: usize, key: &'a Option<Rc<K>>) -> Cow<'a, K> {
        match self {
            Self::Boxed(_) => Cow::Borrowed(key.as_deref().expect("boxed vertex key")),
            Self::Packed(keys) => Cow::Owned(K::unpack(keys.encoding(vertex))),
        }
    }

    pub(crate) fn store_reply<M>(
        &self,
        replies: &mut HashMap<Rc<K>, M>,
        memory: &mut Memory,
        vertex: usize,
        boxed_key: &Option<Rc<K>>,
        mv: M,
    ) -> Result<(), Stop> {
        let key = self.read(vertex, boxed_key);
        if replies.contains_key(key.as_ref()) {
            return Ok(());
        }
        memory.reserve_map(replies, 1)?;
        let key = match key {
            Cow::Borrowed(_) => Rc::clone(boxed_key.as_ref().expect("boxed vertex key")),
            Cow::Owned(key) => {
                // Packed vertices need a separate key for the exported reply;
                // boxed vertices share their existing key without allocating.
                let bytes = key_bytes::<K>();
                memory.check(bytes)?;
                let key = Rc::new(key);
                memory.add(bytes);
                key
            }
        };
        replies.insert(key, mv);
        Ok(())
    }

    pub(crate) fn index_resources(&self) -> (usize, usize, usize) {
        match self {
            Self::Boxed(index) => (index.len(), index.capacity(), hash_bytes::<Rc<K>, usize>(index.capacity())),
            Self::Packed(keys) => (keys.index.len(), keys.index.capacity(), hash_bytes::<u64, usize>(keys.index.capacity())),
        }
    }

    pub(crate) fn key_bytes(&self, vertices: usize) -> usize {
        match self {
            Self::Boxed(_) => vertices * key_bytes::<K>(),
            Self::Packed(keys) => keys.bytes.capacity() + keys.entries.capacity() * size_of::<(usize, Option<NonZeroUsize>)>(),
        }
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
    row["vm_size_kib"] = json!(process_kib(&status, "VmSize:")?);
    row["vm_rss_kib"] = json!(process_kib(&status, "VmRSS:")?);
    row["vm_hwm_kib"] = json!(process_kib(&status, "VmHWM:")?);
    #[cfg(feature = "alloc-diagnostics")]
    {
        let (current, peak) = crate::alloc_diagnostics::bytes();
        row["heap_bytes"] = json!(current);
        row["heap_peak_bytes"] = json!(peak);
    }
    Ok(())
}
