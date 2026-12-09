use std::collections::HashMap;

use crate::domain::AssetId;
use crate::image_pipeline::DerivativeKind;

pub type QueueKey = (AssetId, DerivativeKind);

#[derive(Debug, Clone)]
struct QueuedEntry {
    key: QueueKey,
    arrival: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyWantedResult {
    pub applied: bool,
    pub dropped: Vec<QueueKey>,
}

/// Pure priority scheduler for derivative generation (TASK-2B A2 f-h).
///
/// Contains no tokio, clocks, or filesystem I/O.
///
/// Priority order (highest first):
/// 1. `Preview` requests (newest arrival first).
/// 2. `ThumbGrid` requests that arrived **after** the latest wanted set and are not in it yet
///    ("unknown", newest arrival first).
/// 3. `ThumbGrid` requests that are in the latest wanted set, ordered by their position in that
///    list (ties broken by newest arrival).
#[derive(Debug, Default)]
pub struct GenerationQueue {
    arrival_seq: u64,
    last_wanted_seq: Option<u64>,
    wanted_watermark: u64,
    wanted_positions: HashMap<AssetId, usize>,
    entries: HashMap<QueueKey, QueuedEntry>,
}

impl GenerationQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, key: &QueueKey) -> bool {
        self.entries.contains_key(key)
    }

    pub fn last_wanted_seq(&self) -> Option<u64> {
        self.last_wanted_seq
    }

    /// Enqueues `key` at the next monotonic arrival sequence and returns that arrival sequence.
    pub fn enqueue(&mut self, key: QueueKey) -> u64 {
        self.arrival_seq += 1;
        let arrival = self.arrival_seq;
        self.enqueue_with_arrival(key, arrival);
        arrival
    }

    /// Enqueues `key` with an explicit `arrival` timestamp/sequence (useful in deterministic tests
    /// that exercise races between arrivals and wanted sets).
    pub fn enqueue_with_arrival(&mut self, key: QueueKey, arrival: u64) {
        self.arrival_seq = self.arrival_seq.max(arrival);
        self.entries
            .insert(key.clone(), QueuedEntry { key, arrival });
    }

    /// Removes an unstarted item from the queue (e.g. when all waiters aborted).
    pub fn remove(&mut self, key: &QueueKey) -> bool {
        self.entries.remove(key).is_some()
    }

    /// Applies a new wanted set at the current arrival watermark.
    /// Calls with `seq <= last_wanted_seq` are ignored (`applied = false`, nothing dropped).
    pub fn apply_wanted(&mut self, seq: u64, ids: &[AssetId]) -> ApplyWantedResult {
        self.apply_wanted_at(seq, ids, self.arrival_seq)
    }

    /// Applies a wanted set with an explicit arrival watermark: only unstarted `ThumbGrid` items
    /// with `arrival <= watermark` that are missing from `ids` are dropped.
    /// `Preview` items and items with `arrival > watermark` are never dropped.
    pub fn apply_wanted_at(
        &mut self,
        seq: u64,
        ids: &[AssetId],
        watermark: u64,
    ) -> ApplyWantedResult {
        if self.last_wanted_seq.is_some_and(|last| seq <= last) {
            return ApplyWantedResult {
                applied: false,
                dropped: Vec::new(),
            };
        }

        self.last_wanted_seq = Some(seq);
        self.wanted_watermark = self.wanted_watermark.max(watermark);
        self.wanted_positions.clear();
        for (idx, id) in ids.iter().enumerate() {
            // Preserve the first (highest-priority) index if an ID appears more than once.
            self.wanted_positions.entry(id.clone()).or_insert(idx);
        }

        let to_drop: Vec<QueueKey> = self
            .entries
            .values()
            .filter(|entry| {
                entry.key.1 == DerivativeKind::ThumbGrid
                    && entry.arrival <= self.wanted_watermark
                    && !self.wanted_positions.contains_key(&entry.key.0)
            })
            .map(|entry| entry.key.clone())
            .collect();

        for key in &to_drop {
            self.entries.remove(key);
        }

        ApplyWantedResult {
            applied: true,
            dropped: to_drop,
        }
    }

    /// Pops and returns the highest-priority pending key.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<QueueKey> {
        let best_key = self
            .entries
            .values()
            .min_by(|a, b| self.rank(a).cmp(&self.rank(b)))
            .map(|entry| entry.key.clone())?;
        self.entries.remove(&best_key);
        Some(best_key)
    }

    /// Computes a sortable priority tuple `(tier, position, reverse_arrival)` where smaller wins.
    fn rank(&self, entry: &QueuedEntry) -> (u8, usize, std::cmp::Reverse<u64>) {
        match entry.key.1 {
            DerivativeKind::Preview | DerivativeKind::RawPreview => {
                (0, 0, std::cmp::Reverse(entry.arrival))
            }
            DerivativeKind::ThumbGrid => match self.wanted_positions.get(&entry.key.0) {
                Some(&pos) => (2, pos, std::cmp::Reverse(entry.arrival)),
                None => (1, 0, std::cmp::Reverse(entry.arrival)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u32) -> AssetId {
        AssetId::from(format!("00000000-0000-4000-8000-{n:012}"))
    }

    #[test]
    fn queue_serves_preview_before_everything() {
        let mut q = GenerationQueue::new();
        q.enqueue((id(1), DerivativeKind::ThumbGrid));
        q.apply_wanted(1, &[id(1)]);
        // Unknown thumb arriving after wanted set (Tier 2)
        q.enqueue((id(2), DerivativeKind::ThumbGrid));
        // Preview arriving earliest or latest still beats both Tier 2 and Tier 3
        q.enqueue((id(3), DerivativeKind::Preview));
        q.enqueue((id(4), DerivativeKind::ThumbGrid));

        assert_eq!(q.next(), Some((id(3), DerivativeKind::Preview)));
        assert_eq!(q.next(), Some((id(4), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(2), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(1), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), None);
    }

    #[test]
    fn queue_serves_unknown_newest_first() {
        let mut q = GenerationQueue::new();
        q.enqueue((id(1), DerivativeKind::ThumbGrid));
        q.enqueue((id(2), DerivativeKind::ThumbGrid));
        q.enqueue((id(3), DerivativeKind::ThumbGrid));

        assert_eq!(q.next(), Some((id(3), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(2), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(1), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), None);
    }

    #[test]
    fn queue_serves_wanted_in_list_order() {
        let mut q = GenerationQueue::new();
        // Enqueued in reverse of wanted list order
        q.enqueue((id(30), DerivativeKind::ThumbGrid));
        q.enqueue((id(10), DerivativeKind::ThumbGrid));
        q.enqueue((id(20), DerivativeKind::ThumbGrid));

        let res = q.apply_wanted(1, &[id(10), id(20), id(30)]);
        assert!(res.applied);
        assert!(res.dropped.is_empty());

        assert_eq!(q.next(), Some((id(10), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(20), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(30), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), None);
    }

    #[test]
    fn queue_drops_unstarted_item_missing_from_a_later_set() {
        let mut q = GenerationQueue::new();
        q.enqueue((id(1), DerivativeKind::ThumbGrid));
        q.enqueue((id(2), DerivativeKind::ThumbGrid));
        q.enqueue((id(3), DerivativeKind::ThumbGrid));

        let res = q.apply_wanted(1, &[id(2)]);
        assert!(res.applied);
        let mut dropped = res.dropped;
        dropped.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
        assert_eq!(
            dropped,
            vec![
                (id(1), DerivativeKind::ThumbGrid),
                (id(3), DerivativeKind::ThumbGrid),
            ]
        );
        assert_eq!(q.len(), 1);
        assert_eq!(q.next(), Some((id(2), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), None);
    }

    #[test]
    fn queue_never_drops_item_by_an_older_set() {
        let mut q = GenerationQueue::new();
        // Wanted set at watermark 10 lists only id(1)
        q.enqueue_with_arrival((id(1), DerivativeKind::ThumbGrid), 5);
        // Item id(2) arrived at 15 (AFTER the wanted set's watermark 10)
        q.enqueue_with_arrival((id(2), DerivativeKind::ThumbGrid), 15);

        let res = q.apply_wanted_at(1, &[id(1)], 10);
        assert!(res.applied);
        assert!(
            res.dropped.is_empty(),
            "item arriving after wanted set must never be dropped"
        );
        // Unknown newer item id(2) (Tier 2) is served before wanted id(1) (Tier 3)
        assert_eq!(q.next(), Some((id(2), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(1), DerivativeKind::ThumbGrid)));
    }

    #[test]
    fn queue_never_drops_a_preview() {
        let mut q = GenerationQueue::new();
        q.enqueue((id(1), DerivativeKind::Preview));
        q.enqueue((id(2), DerivativeKind::ThumbGrid));

        // Empty wanted set drops ThumbGrid id(2) but never Preview id(1)
        let res = q.apply_wanted(1, &[]);
        assert!(res.applied);
        assert_eq!(res.dropped, vec![(id(2), DerivativeKind::ThumbGrid)]);
        assert_eq!(q.next(), Some((id(1), DerivativeKind::Preview)));
        assert_eq!(q.next(), None);
    }

    #[test]
    fn queue_ignores_set_with_old_seq() {
        let mut q = GenerationQueue::new();
        q.enqueue((id(1), DerivativeKind::ThumbGrid));
        q.enqueue((id(2), DerivativeKind::ThumbGrid));

        let first = q.apply_wanted(5, &[id(1), id(2)]);
        assert!(first.applied);
        assert!(first.dropped.is_empty());

        // Equal or smaller seq must be ignored and drop nothing
        let dup = q.apply_wanted(5, &[id(1)]);
        assert!(!dup.applied);
        assert!(dup.dropped.is_empty());

        let stale = q.apply_wanted(3, &[]);
        assert!(!stale.applied);
        assert!(stale.dropped.is_empty());

        assert_eq!(q.next(), Some((id(1), DerivativeKind::ThumbGrid)));
        assert_eq!(q.next(), Some((id(2), DerivativeKind::ThumbGrid)));
    }
}
