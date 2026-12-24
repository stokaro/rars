//! The newest positions of each four-byte chain, kept together.
//!
//! [`ChainLinks`] leads a search from each candidate to the one before it.
//! Every step is a load from wherever the window put that position, and the
//! links of a wave's window are filled before the parse reads them, so by
//! then few of them are still in the cache. A search of a few candidates
//! needs only the newest positions of its bucket. A row keeps
//! [`ROW_POSITIONS`] of them in half a cache line, each with four more bits
//! of its hash, which drop fifteen in sixteen of the candidates that share
//! only the bucket without reading their bytes.
//!
//! The parse fills the rows as it goes, so each needs rows of its own, with
//! the history it reaches back to put in first. That costs less than linking
//! the same bytes, and the rows take the same room for any window.

use super::match_finder::mixed;
use super::workspace::{Allowance, Buffer};
use super::Result;

/// How many buckets there are, as many as [`ChainLinks`] has, so that a row
/// holds what a walk of the bucket's chain visits first.
///
/// [`ChainLinks`]: super::chain_links::ChainLinks
const HASH_BITS: u32 = super::chain_links::HASH_BITS;

/// How many of a bucket's newest positions a row keeps.
pub(crate) const ROW_POSITIONS: usize = 8;

/// The shortest window rows are used for: a shorter one costs less to link
/// than the rows' buckets cost to touch.
const LEAST_WINDOW: usize = 1 << 20;

/// Where a position's four tag bits, the ones of its hash below the
/// bucket's, are in the product.
const TAG_SHIFT: u32 = 32 - HASH_BITS - 4;

/// A slot holds its position plus one, so that zero is empty, below the
/// position's four tag bits.
const SLOT_POSITION: u32 = (1 << 28) - 1;

/// `POSITIONS` of each bucket. A search of fewer candidates needs no more, and
/// narrower rows cost less to fill and stay in the cache.
#[derive(Debug)]
pub(crate) struct MatchRows<const POSITIONS: usize = ROW_POSITIONS> {
    /// Each bucket's newest slots, newest first.
    rows: Buffer<[u32; POSITIONS]>,
    /// The first position not put in.
    next: usize,
}

impl MatchRows {
    /// Whether rows are worth their room for a window of `window` bytes, and
    /// can name every position in it.
    pub(crate) fn fit(window: usize) -> bool {
        (LEAST_WINDOW..=SLOT_POSITION as usize).contains(&window)
    }
}

impl<const POSITIONS: usize> MatchRows<POSITIONS> {
    /// Rows for a parse of `input` from `start`, with what it reaches back
    /// to, from `from` on, put in.
    pub(crate) fn new(
        input: &[u8],
        from: usize,
        start: usize,
        allowance: &Allowance,
    ) -> Result<Self> {
        debug_assert!(input.len() <= SLOT_POSITION as usize);
        // Zero is empty, so the rows are not touched until they are filled.
        let mut rows = Self {
            rows: Buffer::filled(1 << HASH_BITS, [0; POSITIONS], allowance)?,
            next: from,
        };
        rows.catch_up(input, start);
        Ok(rows)
    }

    /// What [`Self::new`] allocates.
    pub(crate) const fn bytes() -> u64 {
        (size_of::<[u32; POSITIONS]>() as u64) << HASH_BITS
    }

    /// The bucket of the four bytes `word`, and their tag where a slot holds
    /// it.
    #[inline(always)]
    fn key(word: u32) -> (usize, u32) {
        let product = mixed(word);
        (
            (product >> (32 - HASH_BITS)) as usize,
            (product >> TAG_SHIFT) << 28,
        )
    }

    /// Puts in the positions before `pos` that are not in yet. One without
    /// four bytes after it is no candidate.
    #[inline(always)]
    pub(crate) fn catch_up(&mut self, input: &[u8], pos: usize) {
        while self.next < pos {
            let at = self.next;
            self.next += 1;
            let Some(word) = input.get(at..at + 4) else {
                continue;
            };
            let (bucket, tag) = Self::key(u32::from_le_bytes(word.try_into().unwrap()));
            let row = &mut self.rows[bucket];
            row.copy_within(..POSITIONS - 1, 1);
            row[0] = tag | (at as u32 + 1);
        }
    }

    /// Goes on to `next` with only the positions before `until` of those not
    /// put in yet: the rest are never candidates.
    #[inline(always)]
    pub(crate) fn step_over(&mut self, input: &[u8], until: usize, next: usize) {
        self.catch_up(input, until.min(next));
        self.next = next;
    }

    /// Hands `offer` the distances from `pos`, whose four bytes are `word`,
    /// to the `most` newest positions of its bucket that may start with the
    /// same bytes, nearest first and none over `reach`, until it returns true.
    #[inline(always)]
    pub(crate) fn walk(
        &self,
        pos: usize,
        word: u32,
        most: usize,
        reach: usize,
        mut offer: impl FnMut(usize) -> bool,
    ) {
        for (distance, may_match) in self.candidates(pos, word).take(most) {
            if distance > reach || may_match && offer(distance) {
                break;
            }
        }
    }

    /// The distances from `pos`, whose four bytes are `word`, to the newest
    /// positions of its bucket before it, nearest first, and whether each may
    /// start with the same bytes.
    #[inline(always)]
    pub(crate) fn candidates(
        &self,
        pos: usize,
        word: u32,
    ) -> impl Iterator<Item = (usize, bool)> + use<POSITIONS> {
        let (bucket, tag) = Self::key(word);
        self.rows[bucket]
            .into_iter()
            .take_while(|&slot| slot & SLOT_POSITION != 0)
            .filter_map(move |slot| {
                // A position searched again after a look ahead is in its own
                // row, and so may be newer ones.
                let distance = (pos + 1).checked_sub((slot & SLOT_POSITION) as usize)?;
                (distance != 0).then_some((distance, slot & !SLOT_POSITION == tag))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::chain_links::ChainLinks;
    use super::*;

    /// Few distinct four-byte values, so buckets fill and hold both matches
    /// and collisions.
    fn bytes(len: usize) -> Vec<u8> {
        let mut state = 7u32;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                b"abcdE\x00\x01"[(state >> 16) as usize % 7]
            })
            .collect()
    }

    /// The candidates of a walk that share four bytes with `pos`.
    fn matching(input: &[u8], pos: usize, distances: &[usize]) -> Vec<usize> {
        let here = &input[pos..pos + 4];
        let same = |&&distance: &&usize| input[pos - distance..][..4] == *here;
        distances.iter().filter(same).copied().collect()
    }

    #[test]
    fn a_row_offers_the_matches_a_walk_of_its_chain_does() {
        let input = bytes(1 << 16);
        for reach in [300, 5000, input.len()] {
            let allowance = Allowance::default();
            let links = ChainLinks::build(&input, 0..input.len(), reach, &allowance).unwrap();
            let mut rows = <MatchRows>::new(&input, 0, 1000, &allowance).unwrap();
            for pos in (1000..input.len() - 4).step_by(13) {
                rows.catch_up(&input, pos);
                let word = u32::from_le_bytes(input[pos..pos + 4].try_into().unwrap());
                for most in [1, 4, ROW_POSITIONS] {
                    let mut chain = Vec::new();
                    links.walk(pos, word, most, reach.min(pos), |distance| {
                        chain.push(distance);
                        false
                    });
                    let mut row = Vec::new();
                    rows.walk(pos, word, most, reach.min(pos), |distance| {
                        row.push(distance);
                        false
                    });
                    assert_eq!(
                        matching(&input, pos, &row),
                        matching(&input, pos, &chain),
                        "at {pos}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_position_in_its_own_row_is_not_offered() {
        let input = b"abcdabcdabcd".repeat(4);
        let mut rows = <MatchRows>::new(&input, 0, 0, &Allowance::default()).unwrap();
        rows.catch_up(&input, 17);
        let word = u32::from_le_bytes(input[16..20].try_into().unwrap());
        let mut found = Vec::new();
        rows.walk(16, word, ROW_POSITIONS, 16, |distance| {
            found.push(distance);
            false
        });
        assert_eq!(found, [4, 8, 12, 16]);
    }

    #[test]
    fn a_position_stepped_over_is_no_candidate() {
        let input = b"abcdabcdabcdabcdabcd";
        let mut rows = MatchRows::<4>::new(input, 0, 0, &Allowance::default()).unwrap();
        rows.catch_up(input, 4);
        rows.step_over(input, 5, 12);
        rows.catch_up(input, 16);
        let word = u32::from_le_bytes(input[16..20].try_into().unwrap());
        let mut found = Vec::new();
        rows.walk(16, word, 4, 16, |distance| {
            found.push(distance);
            false
        });
        // Not the one at 8, which is 8 before.
        assert_eq!(found, [4, 12, 16]);
    }

    #[test]
    fn rows_are_charged_what_they_allocate() {
        let allowance = Allowance::limited(u64::MAX);
        let rows = MatchRows::<ROW_POSITIONS>::new(&[], 0, 0, &allowance).unwrap();
        assert_eq!(allowance.used(), MatchRows::<ROW_POSITIONS>::bytes());
        drop(rows);
        let (links, _) = ChainLinks::bytes_for_window(LEAST_WINDOW);
        assert!(MatchRows::<ROW_POSITIONS>::bytes() <= links);
        let narrow = MatchRows::<4>::new(&[], 0, 0, &allowance).unwrap();
        assert_eq!(allowance.used(), MatchRows::<4>::bytes());
        drop(narrow);
    }
}
