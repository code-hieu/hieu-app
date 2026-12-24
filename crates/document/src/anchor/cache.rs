//! Generic, document-local caching around an injected anchor resolver.
//!
//! - One cache belongs to one document and resolver; keys are canonical anchors.
//! - `get` caches both successful values and per-anchor errors (as `Arc`).
//! - `preload` deduplicates input, skips cached entries, and caches individual
//!   failures without aborting the batch.
//! - A `BatchError` means no per-anchor results were produced; cache contents
//!   are unchanged.
//! - The cache is derived, device-local state. It is not persisted or synced and
//!   must be rebuilt when the document extraction or resolver version changes.

use std::{collections::HashMap, hash::Hash, sync::Arc};

/// Resolves one anchor or a batch of anchors into document-local locations.
pub trait AnchorResolver<K, V> {
    /// Why one anchor could not be resolved.
    type Error;

    /// Why a batch could not produce per-anchor results.
    type BatchError;

    /// Resolves one anchor.
    fn resolve(&mut self, anchor: &K) -> Result<V, Self::Error>;

    /// Resolves a batch, returning one result in the same order as `anchors`.
    fn resolve_many(
        &mut self,
        anchors: &[K],
    ) -> Result<Vec<Result<V, Self::Error>>, Self::BatchError> {
        Ok(anchors.iter().map(|anchor| self.resolve(anchor)).collect())
    }
}

/// Caches anchor resolutions for one document and resolver.
pub struct AnchorCache<K, V, R: AnchorResolver<K, V>> {
    resolver: R,
    entries: HashMap<K, Result<V, Arc<R::Error>>>,
}

impl<K, V, R> AnchorCache<K, V, R>
where
    K: Eq + Hash + Clone,
    R: AnchorResolver<K, V>,
{
    /// Creates an empty cache using the supplied resolver.
    pub fn new(resolver: R) -> Self {
        Self {
            resolver,
            entries: HashMap::new(),
        }
    }

    /// Returns a cached resolution, resolving and storing the anchor on a miss.
    pub fn get(&mut self, anchor: &K) -> Result<&V, Arc<R::Error>> {
        if !self.entries.contains_key(anchor) {
            let result = self.resolver.resolve(anchor).map_err(Arc::new);
            self.entries.insert(anchor.clone(), result);
        }
        match self.entries.get(anchor).expect("entry was inserted") {
            Ok(value) => Ok(value),
            Err(error) => Err(Arc::clone(error)),
        }
    }

    /// Resolves and caches anchors not already present, ignoring duplicates.
    ///
    /// Per-anchor failures are cached. The error result is reserved for a
    /// resolver batch failure that prevents per-anchor results from being
    /// produced; no entries are changed in that case.
    pub fn preload(&mut self, anchors: impl IntoIterator<Item = K>) -> Result<(), R::BatchError> {
        let mut seen = std::collections::HashSet::new();
        let missing: Vec<K> = anchors
            .into_iter()
            .filter(|anchor| !self.entries.contains_key(anchor) && seen.insert(anchor.clone()))
            .collect();
        if missing.is_empty() {
            return Ok(());
        }

        let results = self.resolver.resolve_many(&missing)?;
        assert_eq!(
            results.len(),
            missing.len(),
            "resolver returned a different number of results than anchors"
        );
        for (anchor, result) in missing.into_iter().zip(results) {
            self.entries.insert(anchor, result.map_err(Arc::new));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::AnchorCache;
    use super::AnchorResolver;

    #[derive(Debug, PartialEq, Eq)]
    struct TestError(u32);

    #[derive(Debug, PartialEq, Eq)]
    struct BatchError;

    struct MockResolver {
        calls: Rc<RefCell<Vec<u32>>>,
    }

    impl AnchorResolver<u32, u32> for MockResolver {
        type Error = TestError;
        type BatchError = BatchError;

        fn resolve(&mut self, anchor: &u32) -> Result<u32, Self::Error> {
            self.calls.borrow_mut().push(*anchor);
            if *anchor == 13 {
                Err(TestError(*anchor))
            } else {
                Ok(*anchor * 10)
            }
        }
    }

    struct BatchFailingResolver {
        calls: Rc<RefCell<Vec<u32>>>,
    }

    impl AnchorResolver<u32, u32> for BatchFailingResolver {
        type Error = TestError;
        type BatchError = BatchError;

        fn resolve(&mut self, anchor: &u32) -> Result<u32, Self::Error> {
            self.calls.borrow_mut().push(*anchor);
            Ok(*anchor * 10)
        }

        fn resolve_many(
            &mut self,
            _anchors: &[u32],
        ) -> Result<Vec<Result<u32, Self::Error>>, Self::BatchError> {
            Err(BatchError)
        }
    }

    #[test]
    fn get_caches_successes_and_failures() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut cache = AnchorCache::new(MockResolver {
            calls: Rc::clone(&calls),
        });

        assert_eq!(cache.get(&2).unwrap(), &20);
        assert_eq!(cache.get(&2).unwrap(), &20);
        let error = cache.get(&13).unwrap_err();
        assert_eq!(error.as_ref(), &TestError(13));
        assert_eq!(cache.get(&13).unwrap_err().as_ref(), &TestError(13));
        assert_eq!(&*calls.borrow(), &[2, 13]);
    }

    #[test]
    fn preload_deduplicates_and_skips_cached_entries() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut cache = AnchorCache::new(MockResolver {
            calls: Rc::clone(&calls),
        });

        assert_eq!(cache.get(&1).unwrap(), &10);
        calls.borrow_mut().clear();
        cache.preload([1, 2, 2, 3, 2]).unwrap();

        assert_eq!(&*calls.borrow(), &[2, 3]);
        assert_eq!(cache.get(&2).unwrap(), &20);
        assert_eq!(cache.get(&3).unwrap(), &30);
        assert_eq!(&*calls.borrow(), &[2, 3]);
    }

    #[test]
    fn preload_caches_each_per_anchor_failure() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut cache = AnchorCache::new(MockResolver {
            calls: Rc::clone(&calls),
        });

        cache.preload([1, 13, 2, 13]).unwrap();

        assert_eq!(&*calls.borrow(), &[1, 13, 2]);
        assert_eq!(cache.get(&1).unwrap(), &10);
        assert_eq!(cache.get(&2).unwrap(), &20);
        assert_eq!(cache.get(&13).unwrap_err().as_ref(), &TestError(13));
        assert_eq!(&*calls.borrow(), &[1, 13, 2]);
    }

    #[test]
    fn batch_failure_leaves_the_cache_unchanged() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut cache = AnchorCache::new(BatchFailingResolver {
            calls: Rc::clone(&calls),
        });

        assert_eq!(cache.preload([1, 2]), Err(BatchError));
        assert!(calls.borrow().is_empty());
        assert_eq!(cache.get(&1).unwrap(), &10);
        assert_eq!(&*calls.borrow(), &[1]);
    }
}
