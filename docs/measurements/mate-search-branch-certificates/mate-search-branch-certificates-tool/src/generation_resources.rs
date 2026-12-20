use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::io;
use std::mem::size_of;
use std::num::NonZeroUsize;
use std::ops::{Index, IndexMut};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::graph::{PackedKey, Stop, key_bytes};
use crate::resources::{Memory, hash_bytes, process_kib};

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

    pub(crate) fn clear(&mut self) {
        match self {
            Self::Flat(vec) => vec.clear(),
            Self::Segmented { chunks, len } => {
                for chunk in chunks.iter_mut().take(len.div_ceil(N)) {
                    chunk.clear();
                }
                *len = 0;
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

    pub(crate) fn owned(&self, vertex: usize, key: &Option<Rc<K>>) -> Rc<K> {
        match self {
            Self::Boxed(_) => Rc::clone(key.as_ref().expect("boxed vertex key")),
            Self::Packed(keys) => Rc::new(K::unpack(keys.encoding(vertex))),
        }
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

// Unlike boxed vertices, packed vertices need a new key allocation for each
// exported reply. Keep those allocations in the budget until the graph drops.
pub(crate) fn store_packed_reply<K: PackedKey, M>(
    replies: &mut HashMap<Rc<K>, M>,
    memory: &mut Memory,
    key: Cow<'_, K>,
    mv: M,
) -> Result<(), Stop> {
    if !replies.contains_key(key.as_ref()) {
        memory.reserve_map(replies, 1)?;
        let bytes = key_bytes::<K>();
        memory.check(bytes)?;
        replies.insert(Rc::new(key.into_owned()), mv);
        memory.add(bytes);
    }
    Ok(())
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
