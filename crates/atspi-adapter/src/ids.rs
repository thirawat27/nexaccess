// Copyright 2026 The nexaccess contributors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! Maps and sets of nodes. The ids come from the application itself, so their hashes needn't be
//! hard to guess, and the default hasher took longer than what the maps save.

use accesskit_consumer::FullNodeId;
use std::{
    collections::{HashMap, HashSet},
    hash::{BuildHasherDefault, Hasher},
};

pub(crate) type IdMap<V> = HashMap<FullNodeId, V, BuildHasherDefault<IdHasher>>;
pub(crate) type IdSet = HashSet<FullNodeId, BuildHasherDefault<IdHasher>>;

#[derive(Default)]
pub(crate) struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64((*byte).into());
        }
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(value.into());
    }

    /// Both halves of the product, so that ids that only differ in their high or low bits get
    /// different hashes too.
    fn write_u64(&mut self, value: u64) {
        let product = u128::from(self.0 ^ value ^ 0x9e37_79b9_7f4a_7c15) * 0xa076_1d64_78bd_642f;
        self.0 = (product as u64) ^ ((product >> 64) as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::IdHasher;
    use std::{collections::HashSet, hash::Hasher};

    #[test]
    fn regular_ids_are_spread_over_a_table() {
        for shift in [0, 1, 4, 16, 32, 48] {
            let buckets: HashSet<_> = (0..1024u64)
                .map(|id| {
                    let mut hasher = IdHasher::default();
                    hasher.write_u32(0);
                    hasher.write_u64(id << shift);
                    hasher.finish() % 2048
                })
                .collect();
            // Random hashes would fill about 800 of them.
            assert!(buckets.len() > 700, "{} for a shift of {shift}", buckets.len());
        }
    }
}
