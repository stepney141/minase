//! 局面の入力と、依頼された合法手の列でネットの出力を再利用する。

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
pub(crate) struct CacheHit(usize);

struct Entry<P: ?Sized, M> {
    hash: u64,
    next_with_hash: Option<usize>,
    input: Box<P>,
    moves: Box<[M]>,
    logits: Box<[f32]>,
    value: f32,
}

/// バイト数で容量を制限し、古く追加した項目から順に捨てる。当たっても順序は変えない。
///
/// 1項目は入力（対局探索では`Position`本体）、合法手またはラベルの配列、logitの配列、
/// 項目本体（勝率と管理情報を含む）、索引の`(u64, usize)`の大きさの和で見積もる。
/// アロケータの管理領域や、索引とキューの未使用容量は含めない。
pub(crate) struct OutputCache<P: ?Sized, M> {
    capacity_bytes: NonZeroUsize,
    bytes: usize,
    index: HashMap<u64, usize>,
    entries: VecDeque<Entry<P, M>>,
    // 追加順の番号を使い、先頭を捨てても残る項目の番号は変えない。
    oldest: usize,
}

impl<P: ?Sized + PartialEq, M: PartialEq> OutputCache<P, M> {
    const ENTRY_BYTES: usize = size_of::<Entry<P, M>>() + size_of::<(u64, usize)>();

    pub(crate) fn new(capacity_bytes: NonZeroUsize) -> Self {
        Self {
            capacity_bytes,
            bytes: 0,
            index: HashMap::new(),
            entries: VecDeque::new(),
            oldest: 0,
        }
    }

    pub(super) fn capacity_bytes(&self) -> NonZeroUsize {
        self.capacity_bytes
    }

    pub(crate) fn find(&self, hash: u64, input: &P, moves: &[M]) -> Option<CacheHit> {
        let mut id = *self.index.get(&hash)?;
        loop {
            let entry = &self.entries[id.wrapping_sub(self.oldest)];
            if entry.moves.as_ref() == moves && entry.input.as_ref() == input {
                return Some(CacheHit(id));
            }
            id = entry.next_with_hash?;
        }
    }

    pub(crate) fn output(&self, hit: CacheHit) -> (&[f32], f32) {
        let entry = &self.entries[hit.0.wrapping_sub(self.oldest)];
        (&entry.logits, entry.value)
    }

    /// 外れた鍵に、検査済みの出力を追加する。同じ呼び出しですでに足した鍵はそのままにする。
    pub(crate) fn insert(
        &mut self,
        hash: u64,
        input: impl AsRef<P> + Into<Box<P>>,
        moves: impl AsRef<[M]> + Into<Box<[M]>>,
        logits: &[f32],
        value: f32,
    ) {
        let Some(bytes) = Self::ENTRY_BYTES
            .checked_add(size_of_val(input.as_ref()))
            .and_then(|bytes| bytes.checked_add(size_of_val(moves.as_ref())))
            .and_then(|bytes| bytes.checked_add(size_of_val(logits)))
        else {
            return;
        };
        let Some(available) = self.capacity_bytes.get().checked_sub(bytes) else {
            return;
        };
        if self.find(hash, input.as_ref(), moves.as_ref()).is_some() {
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
            input: input.into(),
            moves: moves.into(),
            logits: Box::from(logits),
            value,
        });
        self.bytes += bytes;
    }

    fn evict_oldest(&mut self) {
        let entry = self.entries.pop_front().expect("cache must contain bytes");
        self.oldest = self.oldest.wrapping_add(1);
        self.bytes -= Self::ENTRY_BYTES
            + size_of_val(&*entry.input)
            + size_of_val(&*entry.moves)
            + size_of_val(&*entry.logits);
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

    type EncodedCache = OutputCache<[u8], usize>;
    const ENTRY_BASE_BYTES: usize = INPUT_SIZE + EncodedCache::ENTRY_BYTES;

    // 全て同じハッシュにし、鍵全体の照合と衝突鎖からの追い出しを検査する。
    const HASH: u64 = 7;

    fn insert(
        cache: &mut EncodedCache,
        input: &[u8; INPUT_SIZE],
        labels: &[usize],
        logits: &[f32],
        value: f32,
    ) {
        assert!(cache.find(HASH, input, labels).is_none());
        cache.insert(HASH, input.as_slice(), labels, logits, value);
    }

    fn get<'a>(
        cache: &'a EncodedCache,
        input: &[u8; INPUT_SIZE],
        labels: &[usize],
    ) -> Option<(&'a [f32], f32)> {
        cache.find(HASH, input, labels).map(|hit| cache.output(hit))
    }

    #[test]
    fn hash_collisions_keep_full_inputs_and_ordered_labels_distinct() {
        let mut cache = OutputCache::new(NonZeroUsize::new(128 * 1024).unwrap());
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
        let mut cache = OutputCache::new(NonZeroUsize::new(3 * one_label_bytes).unwrap());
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
        let mut cache = OutputCache::new(NonZeroUsize::new(one_label_bytes).unwrap());
        let input = [0; INPUT_SIZE];
        insert(&mut cache, &input, &[10], &[1.0], 0.5);
        insert(&mut cache, &input, &[20, 30], &[2.0, 3.0], 0.75);
        assert_eq!(get(&cache, &input, &[10]), Some((&[1.0][..], 0.5)));
        assert_eq!(get(&cache, &input, &[20, 30]), None);
    }
}
