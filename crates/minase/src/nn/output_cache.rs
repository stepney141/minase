//! 符号化済みの入力と、依頼された方策ラベルの列でネットの出力を再利用する。

use std::collections::{HashMap, VecDeque, hash_map::Entry as IndexEntry};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroUsize;

use super::INPUT_SIZE;

/// バッチ内の索引とキャッシュの鍵で共用する、入力全体のハッシュ。
pub(super) fn hash_input(input: &[u8; INPUT_SIZE]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(input);
    hasher.finish()
}

/// 入力のハッシュと、順序を含むラベルの列を合わせてキャッシュの索引を引く。
pub(super) fn hash_key(input_hash: u64, labels: &[usize]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write_u64(input_hash);
    labels.hash(&mut hasher);
    hasher.finish()
}

/// キャッシュを更新するまで有効な、鍵全体が一致した項目の番号。
#[derive(Clone, Copy)]
pub(super) struct CacheHit(usize);

pub(super) enum CacheLookup {
    Hit(CacheHit),
    Miss(u64),
}

struct Entry {
    hash: u64,
    next_with_hash: Option<usize>,
    input: Box<[u8]>,
    labels: Box<[usize]>,
    logits: Box<[f32]>,
    value: f32,
}

const ENTRY_BASE_BYTES: usize = INPUT_SIZE + size_of::<Entry>() + size_of::<(u64, usize)>();

/// バイト数で容量を制限し、古く追加した項目から順に捨てる。当たっても順序は変えない。
///
/// 1項目は入力の`INPUT_SIZE`バイト、ラベルとlogitの配列のバイト数、および
/// `Entry`本体（勝率と管理情報を含む）と索引の`(u64, usize)`の大きさの和で見積もる。
/// アロケータの管理領域や、索引とキューの未使用容量は含めない。
pub(super) struct OutputCache {
    capacity_bytes: NonZeroUsize,
    bytes: usize,
    hash_key: fn(u64, &[usize]) -> u64,
    index: HashMap<u64, usize>,
    entries: VecDeque<Entry>,
    // 追加順の番号を使い、先頭を捨てても残る項目の番号は変えない。
    oldest: usize,
}

impl OutputCache {
    pub(super) fn new(capacity_bytes: NonZeroUsize, hash_key: fn(u64, &[usize]) -> u64) -> Self {
        Self {
            capacity_bytes,
            bytes: 0,
            hash_key,
            index: HashMap::new(),
            entries: VecDeque::new(),
            oldest: 0,
        }
    }

    pub(super) fn capacity_bytes(&self) -> NonZeroUsize {
        self.capacity_bytes
    }

    pub(super) fn lookup(
        &self,
        input_hash: u64,
        input: &[u8; INPUT_SIZE],
        labels: &[usize],
    ) -> CacheLookup {
        let hash = (self.hash_key)(input_hash, labels);
        match self.find(hash, input, labels) {
            Some(hit) => CacheLookup::Hit(hit),
            None => CacheLookup::Miss(hash),
        }
    }

    fn find(&self, hash: u64, input: &[u8; INPUT_SIZE], labels: &[usize]) -> Option<CacheHit> {
        let mut id = *self.index.get(&hash)?;
        loop {
            let entry = &self.entries[id.wrapping_sub(self.oldest)];
            if entry.labels.as_ref() == labels && entry.input.as_ref() == input {
                return Some(CacheHit(id));
            }
            id = entry.next_with_hash?;
        }
    }

    pub(super) fn output(&self, hit: CacheHit) -> (&[f32], f32) {
        let entry = &self.entries[hit.0.wrapping_sub(self.oldest)];
        (&entry.logits, entry.value)
    }

    /// 外れた鍵に、検査済みの出力を追加する。同じ呼び出しですでに足した鍵はそのままにする。
    pub(super) fn insert(
        &mut self,
        hash: u64,
        input: &[u8; INPUT_SIZE],
        labels: &[usize],
        logits: &[f32],
        value: f32,
    ) {
        let Some(bytes) = ENTRY_BASE_BYTES
            .checked_add(size_of_val(labels))
            .and_then(|bytes| bytes.checked_add(size_of_val(logits)))
        else {
            return;
        };
        let Some(available) = self.capacity_bytes.get().checked_sub(bytes) else {
            return;
        };
        if self.find(hash, input, labels).is_some() {
            return;
        }
        while self.bytes > available {
            self.evict_oldest();
        }
        let id = self.oldest.wrapping_add(self.entries.len());
        match self.index.entry(hash) {
            IndexEntry::Vacant(index) => {
                index.insert(id);
            }
            IndexEntry::Occupied(index) => {
                // 衝突した項目だけを追加順に連結する。索引は最古の項目を指す。
                let mut prev = *index.get();
                loop {
                    let entry = &mut self.entries[prev.wrapping_sub(self.oldest)];
                    let Some(next) = entry.next_with_hash else {
                        entry.next_with_hash = Some(id);
                        break;
                    };
                    prev = next;
                }
            }
        }
        self.entries.push_back(Entry {
            hash,
            next_with_hash: None,
            input: Box::from(input.as_slice()),
            labels: Box::from(labels),
            logits: Box::from(logits),
            value,
        });
        self.bytes += bytes;
    }

    fn evict_oldest(&mut self) {
        let entry = self.entries.pop_front().expect("cache must contain bytes");
        self.oldest = self.oldest.wrapping_add(1);
        self.bytes -= ENTRY_BASE_BYTES + size_of_val(&*entry.labels) + size_of_val(&*entry.logits);
        if let Some(next) = entry.next_with_hash {
            self.index.insert(entry.hash, next);
        } else {
            self.index.remove(&entry.hash);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert(
        cache: &mut OutputCache,
        input: &[u8; INPUT_SIZE],
        labels: &[usize],
        logits: &[f32],
        value: f32,
    ) {
        let CacheLookup::Miss(hash) = cache.lookup(hash_input(input), input, labels) else {
            panic!("new cache key must miss");
        };
        cache.insert(hash, input, labels, logits, value);
    }

    fn get<'a>(
        cache: &'a OutputCache,
        input: &[u8; INPUT_SIZE],
        labels: &[usize],
    ) -> Option<(&'a [f32], f32)> {
        match cache.lookup(hash_input(input), input, labels) {
            CacheLookup::Hit(hit) => Some(cache.output(hit)),
            CacheLookup::Miss(_) => None,
        }
    }

    #[test]
    fn hash_collisions_keep_full_inputs_and_ordered_labels_distinct() {
        let mut cache = OutputCache::new(NonZeroUsize::new(128 * 1024).unwrap(), |_, _| 7);
        let input = [0; INPUT_SIZE];
        let mut other_input = input;
        other_input[INPUT_SIZE - 1] = 1;

        insert(&mut cache, &input, &[10, 20], &[1.0, 2.0], 0.25);
        insert(&mut cache, &other_input, &[10, 20], &[3.0, 4.0], 0.5);
        insert(&mut cache, &input, &[20, 10], &[5.0, 6.0], 0.75);

        assert_eq!(
            get(&cache, &input, &[10, 20]),
            Some((&[1.0, 2.0][..], 0.25))
        );
        assert_eq!(
            get(&cache, &other_input, &[10, 20]),
            Some((&[3.0, 4.0][..], 0.5))
        );
        assert_eq!(
            get(&cache, &input, &[20, 10]),
            Some((&[5.0, 6.0][..], 0.75))
        );
        assert_eq!(get(&cache, &other_input, &[20, 10]), None);
        assert_eq!(get(&cache, &input, &[10]), None);
    }

    #[test]
    fn capacity_evicts_oldest_entries_even_after_hits() {
        let one_label_bytes = ENTRY_BASE_BYTES + size_of::<usize>() + size_of::<f32>();
        let mut cache = OutputCache::new(NonZeroUsize::new(3 * one_label_bytes).unwrap(), |_, _| 7);
        let input = [0; INPUT_SIZE];
        insert(&mut cache, &input, &[10], &[1.0], 0.5);
        insert(&mut cache, &input, &[20], &[2.0], 0.5);
        insert(&mut cache, &input, &[30], &[3.0], 0.5);
        assert_eq!(get(&cache, &input, &[10]), Some((&[1.0][..], 0.5)));

        // 1ラベル分だけ大きな項目を足すので、最古の2項目を捨てる必要がある。
        insert(&mut cache, &input, &[40, 50], &[4.0, 5.0], 0.5);
        assert_eq!(get(&cache, &input, &[10]), None);
        assert_eq!(get(&cache, &input, &[20]), None);
        assert_eq!(get(&cache, &input, &[30]), Some((&[3.0][..], 0.5)));
        assert_eq!(get(&cache, &input, &[40, 50]), Some((&[4.0, 5.0][..], 0.5)));
    }

    #[test]
    fn oversized_entry_neither_enters_nor_evicts() {
        let one_label_bytes = ENTRY_BASE_BYTES + size_of::<usize>() + size_of::<f32>();
        let mut cache = OutputCache::new(NonZeroUsize::new(one_label_bytes).unwrap(), hash_key);
        let input = [0; INPUT_SIZE];
        insert(&mut cache, &input, &[10], &[1.0], 0.5);
        insert(&mut cache, &input, &[20, 30], &[2.0, 3.0], 0.75);
        assert_eq!(get(&cache, &input, &[10]), Some((&[1.0][..], 0.5)));
        assert_eq!(get(&cache, &input, &[20, 30]), None);
    }
}
