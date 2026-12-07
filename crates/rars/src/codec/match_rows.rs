//! The newest positions of each four-byte chain, kept together.
//!
//! A bucket's chain in [`MatchFinder<4>`] is its positions, newest first, so
//! a walk of no more candidates than a row holds visits the row's positions
//! in the same order and stops where the chain would. Each link of the
//! chain is a load from wherever the window put the position before it, and
//! each candidate whose bytes are compared is another; neither is in the
//! cache once several jobs share it. On data that barely matches, such as
//! machine code, most candidates in a bucket share only the hash. A row is
//! half a cache line, and four more bits of each position's hash, kept in
//! the top bits of its slot, drop fifteen in sixteen of those candidates
//! without reading their bytes.

use super::{mix_product, MatchFinder, Result};
use crate::codec::workspace::{Allowance, Buffer};

/// How many of a bucket's newest positions a row keeps.
pub(crate) const ROW_POSITIONS: usize = 8;

/// The narrowest window, filled with as many positions, whose
/// [`MatchFinder<4>`] costs more than rows: 32 bytes a bucket, which a few
/// thousand positions in different buckets touch, against four bytes a
/// position and a bucket, with the window rounded up to a power of two.
pub(crate) const ROWS_MIN_WINDOW: usize = 1 << 20;

/// Four bits of a position's hash below the bucket's, which the multiply
/// mixes as well as it does the bucket's.
const TAG_SHIFT: u32 = 32 - MatchFinder::<4>::HASH_BITS - 4;

/// A slot holds its position plus one, so that zero is empty, below the
/// position's four tag bits.
const SLOT_POSITION: u32 = (1 << 28) - 1;

#[derive(Debug)]
pub(crate) struct MatchRows {
    /// Each bucket's newest slots, newest first.
    rows: Buffer<[u32; ROW_POSITIONS]>,
}

/// One bucket's row as a search at a position reads it.
pub(crate) struct Row {
    slots: [u32; ROW_POSITIONS],
    /// The searched position's tag bits, where a slot holds them.
    tag: u32,
}

impl Row {
    /// The `index`th newest position, or `None` where the bucket held fewer.
    #[inline(always)]
    pub(crate) fn position(&self, index: usize) -> Option<usize> {
        match self.slots[index] & SLOT_POSITION {
            0 => None,
            stored => Some(stored as usize - 1),
        }
    }

    /// Whether the `index`th newest position can share four bytes with the
    /// searched one. A position with other tag bits holds other bytes.
    #[inline(always)]
    pub(crate) fn may_match(&self, index: usize) -> bool {
        self.slots[index] & !SLOT_POSITION == self.tag
    }
}

impl MatchRows {
    /// Whether rows can stand in for the chains of a finder that keeps
    /// `window` positions of an input `input_len` long and is filled with
    /// about as many: they cost no more, and every position fits a row.
    pub(crate) fn fit(window: usize, input_len: usize) -> bool {
        window >= ROWS_MIN_WINDOW
            && input_len >= ROWS_MIN_WINDOW + 3
            && input_len <= SLOT_POSITION as usize
    }

    pub(crate) fn with_allowance(allowance: &Allowance) -> Result<Self> {
        let buckets = 1 << MatchFinder::<4>::HASH_BITS;
        // Zero is empty, so the rows are not touched until they are filled.
        Ok(Self {
            rows: Buffer::filled(buckets, [0; ROW_POSITIONS], allowance)?,
        })
    }

    /// What [`Self::with_allowance`] allocates.
    #[cfg(test)]
    pub(crate) fn bytes() -> u64 {
        (size_of::<[u32; ROW_POSITIONS]>() as u64) << MatchFinder::<4>::HASH_BITS
    }

    /// `pos`'s bucket, and its tag bits where a slot holds them.
    #[inline(always)]
    fn key(input: &[u8], pos: usize) -> (usize, u32) {
        let value = u32::from_le_bytes(input[pos..pos + 4].try_into().unwrap());
        let product = mix_product(value);
        (
            (product >> (32 - MatchFinder::<4>::HASH_BITS)) as usize,
            (product >> TAG_SHIFT) << 28,
        )
    }

    /// Records `pos`, which must be newer than every position recorded so
    /// far, as its bucket's newest. Positions too close to the end of the
    /// input to hold four bytes are ignored, as the chains ignore them.
    #[inline]
    pub(crate) fn insert(&mut self, input: &[u8], pos: usize) {
        if pos + 4 > input.len() {
            return;
        }
        debug_assert!(pos < SLOT_POSITION as usize);
        let (bucket, tag) = Self::key(input, pos);
        let row = &mut self.rows[bucket];
        row.copy_within(..ROW_POSITIONS - 1, 1);
        row[0] = tag | (pos as u32 + 1);
    }

    /// Inserts each of `positions` in order.
    pub(crate) fn insert_run(&mut self, input: &[u8], positions: std::ops::Range<usize>) {
        for pos in positions {
            self.insert(input, pos);
        }
    }

    /// The row of `pos`'s bucket, which must have four bytes readable at it.
    #[inline(always)]
    pub(crate) fn row(&self, input: &[u8], pos: usize) -> Row {
        let (bucket, tag) = Self::key(input, pos);
        Row {
            slots: self.rows[bucket],
            tag,
        }
    }

    #[cfg(test)]
    pub(crate) fn allowance(&self) -> Allowance {
        self.rows.allowance()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(len: usize, seed: u32) -> Vec<u8> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                // Few distinct four-byte values, so buckets fill and chains
                // carry both matches and collisions.
                b"abcdE\x00\x01"[(state >> 16) as usize % 7]
            })
            .collect()
    }

    /// A row's positions are the first a walk of the bucket's chain visits,
    /// and a position with other tag bits never shares four bytes.
    #[test]
    fn rows_hold_the_newest_positions_of_each_chain_in_chain_order() {
        let input = bytes(1 << 16, 7);
        let mut chains = MatchFinder::<4>::new(input.len());
        let mut rows = MatchRows::with_allowance(&Allowance::default()).unwrap();
        for pos in 0..input.len() {
            if pos % 97 == 0 && pos + 4 <= input.len() {
                let row = rows.row(&input, pos);
                let mut candidate = chains.first(&input, pos);
                for index in 0..ROW_POSITIONS {
                    let expected = (candidate != super::super::NO_POSITION).then_some(candidate);
                    assert_eq!(row.position(index), expected, "pos {pos} index {index}");
                    let Some(at) = expected else {
                        break;
                    };
                    if input[at..at + 4] == input[pos..pos + 4] {
                        assert!(row.may_match(index), "pos {pos} index {index}");
                    }
                    candidate = chains.previous(candidate);
                }
            }
            chains.insert(&input, pos);
            rows.insert(&input, pos);
        }
    }

    #[test]
    fn rows_are_charged_what_they_allocate() {
        let allowance = Allowance::limited(u64::MAX);
        let rows = MatchRows::with_allowance(&allowance).unwrap();
        assert_eq!(allowance.used(), MatchRows::bytes());
        drop(rows);
        assert!(MatchRows::bytes() < MatchFinder::<4>::bytes_for_window(ROWS_MIN_WINDOW));
    }
}
