//! The lazy parse over long and short hash chains that the rar-like level 3
//! takes (see [`EncodeOptions::long_chains`] and ArcForge #403).
//!
//! The shortest-path parse spends most of its time searching a tree at every
//! position. This parse searches only where it is about to code, as the lazy
//! parse does, so its search has to reach a long match in a few candidates.
//! Four-byte chains in text are crowded with common words and indentation,
//! and their most recent candidates rarely hold the longest match. A second
//! set of chains, keyed on [`LONG_KEY`] bytes, holds only strings that long,
//! and its first few candidates usually do.
//!
//! The parse chooses between a match and literals, and between two matches,
//! by what each is expected to cost in bits. Every block learns its prices
//! from the tokens it has chosen so far, starting from its own byte counts.
//! Nothing but the chains carries from one block to the next, so a member
//! parses the same whole or in runs.

use super::*;

/// How many bytes the long chains key on.
pub(super) const LONG_KEY: usize = 12;

type LongChains = match_finder::MatchFinder<LONG_KEY>;

/// The fewest and most heads of the long chains, as bits.
const LONG_HASH_BITS: std::ops::RangeInclusive<u32> = 10..=18;

/// How many heads the long chains hang off, as bits: one per eight bytes of
/// the dictionary, so that a small member does not fill a megabyte of heads
/// it will never use, and 2^18 from a 2 MiB dictionary up. The dictionary,
/// not the finder's window, decides it: a member's whole finder and a run's
/// seeded one have different windows, and only finders with the same heads
/// hang the same chains.
fn long_hash_bits(options: EncodeOptions) -> u32 {
    let dictionary = options.max_match_distance.max(1).next_power_of_two();
    (dictionary.trailing_zeros().saturating_sub(3))
        .clamp(*LONG_HASH_BITS.start(), *LONG_HASH_BITS.end())
}

/// How many four-byte candidates a search walks.
const SHORT_WALK: usize = 8;

/// What a four-byte candidate that does not share four bytes counts for
/// against [`SHORT_WALK`]. On data that barely matches, such as machine code,
/// most candidates are collisions in their bucket, and each costs a cache
/// miss or two.
const SHORT_MISS_COST: usize = 4;

/// A block whose literals cost this much on average, its bytes close to
/// uniform, walks no long chains. A four-byte key is rare enough there that
/// the short chains' few candidates hold any long match, and the long chains
/// hold mostly collisions: machine code, compressed data, noise. Text costs
/// five or six bits a literal.
const NEAR_UNIFORM_LITERAL: Price = 7 * ONE_BIT;

/// The least block [`NEAR_UNIFORM_LITERAL`] judges. A few dozen bytes of any
/// text count as near uniform.
const NEAR_UNIFORM_MIN_BLOCK: usize = 4096;

/// Each run of `1 << MISS_SHIFT` positions without a match steps over one
/// more literal unsearched, so data that hardly matches is crossed in a
/// fraction of the searches. The greedy parse does the same.
const MISS_SHIFT: u32 = 7;

/// The chains a lazy parse walks: four-byte ones always, and with
/// [`EncodeOptions::long_chains`] chains keyed on [`LONG_KEY`] bytes beside
/// them.
pub(super) struct LazyFinder {
    pub(super) short: ShortSearch,
    long: Option<LongChains>,
}

/// The four-byte search of a [`LazyFinder`].
pub(super) enum ShortSearch {
    Chains(Rar50MatchFinder),
    /// Rows of each chain's newest positions, for the lazy parse over four-byte
    /// chains alone, where they find what the chains find and cost no more
    /// (see [`LazyFinder::for_input`]).
    Rows(match_finder::MatchRows),
}

impl LazyFinder {
    /// A finder over `window` positions of `input`, whose short search is
    /// rows where they serve the parse `options` choose: the lazy parse over
    /// four-byte chains alone, walking no more candidates than a row holds.
    pub(super) fn for_input(
        input: &[u8],
        window: usize,
        options: EncodeOptions,
        allowance: &Allowance,
    ) -> Result<Self> {
        if walks_rows(options) && match_finder::MatchRows::fit(window, input.len()) {
            return Ok(Self {
                short: ShortSearch::Rows(match_finder::MatchRows::with_allowance(allowance)?),
                long: None,
            });
        }
        Self::with_allowance(window, options, allowance)
    }

    pub(super) fn with_allowance(
        window: usize,
        options: EncodeOptions,
        allowance: &Allowance,
    ) -> Result<Self> {
        let short = ShortSearch::Chains(Rar50MatchFinder::with_allowance(window, allowance)?);
        let long = if options.long_chains {
            Some(LongChains::with_hash_bits(
                window,
                long_hash_bits(options),
                allowance,
            )?)
        } else {
            None
        };
        Ok(Self { short, long })
    }

    /// What [`Self::with_allowance`] allocates, and at least what
    /// [`Self::for_input`] does.
    pub(super) fn bytes_for_window(window: usize, options: EncodeOptions) -> u64 {
        let long = if options.long_chains {
            LongChains::bytes_with_hash_bits(window, long_hash_bits(options))
        } else {
            0
        };
        Rar50MatchFinder::bytes_for_window(window).saturating_add(long)
    }

    #[inline]
    pub(super) fn insert(&mut self, input: &[u8], pos: usize) {
        match &mut self.short {
            ShortSearch::Chains(short) => short.insert(input, pos),
            ShortSearch::Rows(rows) => rows.insert(input, pos),
        }
        if let Some(long) = &mut self.long {
            long.insert(input, pos);
        }
    }

    /// Inserts `positions` in order, each with four bytes readable at it.
    /// The long chains take only those with [`LONG_KEY`] bytes readable.
    pub(super) fn insert_run(&mut self, input: &[u8], positions: Range<usize>) {
        match &mut self.short {
            ShortSearch::Chains(short) => short.insert_run(input, positions.clone()),
            ShortSearch::Rows(rows) => rows.insert_run(input, positions.clone()),
        }
        if let Some(long) = &mut self.long {
            for pos in positions {
                long.insert(input, pos);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn allowance(&self) -> Allowance {
        match &self.short {
            ShortSearch::Chains(short) => short.allowance(),
            ShortSearch::Rows(rows) => rows.allowance(),
        }
    }
}

/// Whether a lazy parse with `options` walks four-byte chains alone, and no
/// more of their candidates than a row holds.
fn walks_rows(options: EncodeOptions) -> bool {
    options.lazy_matching
        && !options.optimal_parse
        && !options.parses_greedily()
        && !options.long_chains
        && options.max_match_candidates <= match_finder::ROW_POSITIONS
}

/// Prices in sixteenths of a bit.
type Price = i32;

const ONE_BIT: Price = 16;

/// The most a symbol is priced at, and what one never seen costs.
const MAX_SYMBOL_BITS: Price = 15;

/// `16 * log2(value)`, rounded down to the sixteenth, for `value >= 1`.
fn log2_16(value: u32) -> Price {
    // 16 * log2(1 + m / 16) for each fraction m, rounded down.
    const FRACTION: [u8; 16] = [0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15];
    debug_assert!(value >= 1);
    let whole = 31 - value.leading_zeros();
    let mantissa = if whole >= 4 {
        (value >> (whole - 4)) & 15
    } else {
        (value << (4 - whole)) & 15
    };
    (whole as Price) * ONE_BIT + Price::from(FRACTION[mantissa as usize])
}

/// Tokens before a block first prices from its own choices.
const FIRST_REPRICE: u32 = 256;

/// A shorter block first prices sooner, after a token for every this many of
/// its bytes, but not before [`FIRST_REPRICE_SHORT`] tokens. A member of a few
/// hundred bytes codes a hundred tokens or so, and would otherwise be parsed
/// on the priors alone.
const BYTES_PER_FIRST_TOKEN: usize = 32;
const FIRST_REPRICE_SHORT: u32 = 16;

/// The tokens before a block of `len` bytes first prices from its own
/// choices: [`FIRST_REPRICE`] for every block of 8 KiB and longer.
fn first_reprice(len: usize) -> u32 {
    u32::try_from(len / BYTES_PER_FIRST_TOKEN)
        .unwrap_or(u32::MAX)
        .clamp(FIRST_REPRICE_SHORT, FIRST_REPRICE)
}

/// The most tokens between two pricings. In between, the gap doubles from
/// the first.
const MAX_REPRICE_GAP: u32 = 4096;

/// What a byte is taken to cost before a block has chosen anything.
const RATE_PRIOR: Price = 4 * ONE_BIT;

/// The moving averages of [`Prices::spend`] weigh a new token as
/// `1 / 2^RATE_SHIFT` of the total.
const RATE_SHIFT: u32 = 5;

/// The most bytes one token counts for in the rate, so that a few long cheap
/// repeats do not make every byte look free.
const RATE_MAX_BYTES: usize = 64;

/// What each symbol is expected to cost, learned from the tokens the parse
/// has chosen so far in its block.
struct Prices {
    main: [u32; MAIN_TABLE_SIZE],
    distance: [u32; DISTANCE_TABLE_SIZE_70],
    length: [u32; LENGTH_TABLE_SIZE],
    main_price: [Price; MAIN_TABLE_SIZE],
    distance_price: [Price; DISTANCE_TABLE_SIZE_70],
    length_price: [Price; LENGTH_TABLE_SIZE],
    /// The block's bytes, for the average price of a literal.
    bytes: [u32; 256],
    /// What a literal costs, averaged over the block's bytes.
    literal_average: Price,
    /// Moving averages of what the chosen tokens cost and how many bytes they
    /// cover, scaled by 256.
    spent: i64,
    covered: i64,
    /// `spent / covered`: what a byte has cost lately.
    rate: Price,
    tokens: u32,
    reprice_at: u32,
    /// The tokens before the first pricing, and the shortest gap after it.
    first_reprice: u32,
}

impl Prices {
    fn new(block: &[u8]) -> Self {
        let bytes = byte_counts(block);
        let total = block.len().max(1) as u32;
        let mut main_price = [MAX_SYMBOL_BITS * ONE_BIT; MAIN_TABLE_SIZE];
        for (byte, &count) in bytes.iter().enumerate() {
            // A literal shares the main table with the matches, so it costs
            // a bit more than its share of the bytes says.
            if count != 0 {
                main_price[byte] = (log2_16(total) - log2_16(count) + ONE_BIT)
                    .clamp(ONE_BIT, MAX_SYMBOL_BITS * ONE_BIT);
            }
        }
        // Guesses for the first tokens, which the block's own counts replace
        // after [`first_reprice`] of them: matches are rarer than common
        // bytes, the nearer repeats commoner than the further ones, and the
        // longer length slots rarer than the shorter.
        main_price[257] = 5 * ONE_BIT;
        for (index, price) in main_price[258..262].iter_mut().enumerate() {
            *price = (5 + index as Price) * ONE_BIT;
        }
        for (slot, price) in main_price[262..].iter_mut().enumerate() {
            *price = (5 + slot as Price / 4) * ONE_BIT;
        }
        let mut prices = Self {
            main: [0; MAIN_TABLE_SIZE],
            distance: [0; DISTANCE_TABLE_SIZE_70],
            length: [0; LENGTH_TABLE_SIZE],
            main_price,
            distance_price: [5 * ONE_BIT; DISTANCE_TABLE_SIZE_70],
            length_price: std::array::from_fn(|slot| (3 + slot as Price / 4) * ONE_BIT),
            bytes,
            literal_average: 0,
            spent: (i64::from(RATE_PRIOR) * 256) << RATE_SHIFT,
            covered: 256 << RATE_SHIFT,
            rate: RATE_PRIOR,
            tokens: 0,
            reprice_at: first_reprice(block.len()),
            first_reprice: first_reprice(block.len()),
        };
        prices.average_literal();
        prices
    }

    fn average_literal(&mut self) {
        let mut sum = 0i64;
        let mut count = 0i64;
        for (&seen, &price) in self.bytes.iter().zip(&self.main_price) {
            sum += i64::from(seen) * i64::from(price);
            count += i64::from(seen);
        }
        self.literal_average = if count == 0 {
            8 * ONE_BIT
        } else {
            (sum / count) as Price
        };
    }

    /// Prices each symbol at what a code built from `counts` would give it,
    /// near enough: `log2(total / count)` with every count bumped by a half
    /// so that none is free or unpriceable.
    fn reprice<const N: usize>(counts: &[u32; N], prices: &mut [Price; N]) {
        let total: u32 = counts.iter().sum();
        let top = log2_16(total.saturating_mul(2).saturating_add(N as u32));
        for (price, &count) in prices.iter_mut().zip(counts) {
            *price = (top - log2_16(count.saturating_mul(2) + 1))
                .clamp(ONE_BIT, MAX_SYMBOL_BITS * ONE_BIT);
        }
    }

    fn counted(&mut self) {
        self.tokens += 1;
        if self.tokens >= self.reprice_at {
            self.reprice_at = self.tokens + self.tokens.clamp(self.first_reprice, MAX_REPRICE_GAP);
            Self::reprice(&self.main, &mut self.main_price);
            Self::reprice(&self.distance, &mut self.distance_price);
            Self::reprice(&self.length, &mut self.length_price);
            self.average_literal();
        }
    }

    /// Folds a chosen token that costs `price` and covers `bytes` into the
    /// rate.
    fn spend(&mut self, price: Price, bytes: usize) {
        self.spent += i64::from(price) * 256 - (self.spent >> RATE_SHIFT);
        self.covered += (bytes.min(RATE_MAX_BYTES) as i64) * 256 - (self.covered >> RATE_SHIFT);
        self.rate = (self.spent / self.covered.max(1)) as Price;
    }

    fn count_literal(&mut self, byte: u8) {
        self.spend(self.literal(byte), 1);
        self.main[byte as usize] += 1;
        self.counted();
    }

    fn count_match(&mut self, price: Price, bytes: usize, encoded: EncodedMatch) {
        self.spend(price, bytes);
        match encoded {
            EncodedMatch::LastLengthRepeat => self.main[257] += 1,
            EncodedMatch::RepeatDistance {
                index, length_slot, ..
            } => {
                self.main[258 + index] += 1;
                self.length[length_slot] += 1;
            }
            EncodedMatch::New {
                length_slot,
                distance_slot,
                ..
            } => {
                self.main[262 + length_slot] += 1;
                self.distance[distance_slot] += 1;
            }
        }
        self.counted();
    }

    #[inline]
    fn literal(&self, byte: u8) -> Price {
        self.main_price[byte as usize]
    }

    /// What `length` bytes at `distance` cost, coded as `state` codes them,
    /// or `None` where the format has no code for them.
    #[inline]
    fn of_match(
        &self,
        state: &EncoderMatchState,
        length: usize,
        distance: usize,
        distance_size: usize,
    ) -> Option<Price> {
        if length < 2 {
            return None;
        }
        if distance == state.reps[0] && length == state.last_length {
            return Some(self.main_price[257]);
        }
        if let Some(index) = state
            .reps
            .iter()
            .position(|&rep| rep == distance && rep != 0)
        {
            let (slot, _) = length_slot_for_valid_match(length);
            return Some(
                self.main_price[258 + index]
                    + self.length_price[slot]
                    + Price::from(length_slot_extra_bits(slot)) * ONE_BIT,
            );
        }
        let bonus = length_bonus(distance);
        if length < bonus + 2 {
            return None;
        }
        let (distance_slot, _) = distance_slot_for_valid_match(distance);
        if distance_slot >= distance_size {
            return None;
        }
        let (slot, _) = length_slot_for_valid_match(length - bonus);
        let bits = distance_slot_bit_count_valid(distance_slot) as Price;
        Some(
            self.main_price[262 + slot]
                + Price::from(length_slot_extra_bits(slot)) * ONE_BIT
                + self.distance_price[distance_slot]
                + bits * ONE_BIT,
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct Found {
    length: usize,
    distance: usize,
    /// What the match costs.
    price: Price,
    /// What it saves over coding its bytes at the block's recent rate. Two
    /// matches of different lengths compare by this.
    gain: Price,
}

/// One block's search: its input, how far it reaches and how hard it looks.
struct Search<'a> {
    input: &'a [u8],
    end: usize,
    max_distance: usize,
    long_walk: usize,
    nice: usize,
    distance_size: usize,
}

impl Search<'_> {
    #[inline]
    fn consider(
        &self,
        best: &mut Option<Found>,
        prices: &Prices,
        state: &EncoderMatchState,
        length: usize,
        distance: usize,
    ) {
        let Some(price) = prices.of_match(state, length, distance, self.distance_size) else {
            return;
        };
        let gain = length as Price * prices.rate - price;
        if best.is_none_or(|best| gain > best.gain || (gain == best.gain && length > best.length)) {
            *best = Some(Found {
                length,
                distance,
                price,
                gain,
            });
        }
    }

    /// What `input[from..to]` costs as literals. Past sixteen bytes a
    /// literal is taken at the block's average.
    #[inline]
    fn literals(&self, prices: &Prices, from: usize, to: usize) -> Price {
        let near = to.min(from + 16);
        self.input[from..near]
            .iter()
            .map(|&byte| prices.literal(byte))
            .sum::<Price>()
            + (to - near) as Price * prices.literal_average
    }

    /// The best match at `pos`: the repeated distances, then the short
    /// chains, then, where those found four bytes, the long chains. Without
    /// `chains` only the repeated distances are tried.
    fn best(
        &self,
        finder: &LongChainFinder<'_>,
        pos: usize,
        state: &EncoderMatchState,
        prices: &Prices,
        chains: bool,
    ) -> Option<Found> {
        let input = self.input;
        let max_length = (self.end - pos).min(MAX_ENCODER_MATCH_LENGTH);
        let max_distance = pos.min(self.max_distance);
        if max_length < 2 || max_distance == 0 {
            return None;
        }
        let mut best = None;
        let mut longest = 0usize;
        for &distance in &state.reps {
            if distance == 0 || distance > max_distance {
                continue;
            }
            let length = match_length(input, pos, distance, max_length);
            if length < 2 {
                continue;
            }
            self.consider(&mut best, prices, state, length, distance);
            // The last length again is one symbol, however long.
            if distance == state.reps[0] && state.last_length >= 2 && length > state.last_length {
                self.consider(&mut best, prices, state, state.last_length, distance);
            }
            longest = longest.max(length);
        }
        if longest >= self.nice || longest == max_length || !chains || max_length < 4 {
            return best;
        }
        // The short chains first. Where none of their recent candidates
        // shares four bytes, a longer match is too rare to look for.
        let mut shares_four = false;
        let short = &*finder.short;
        let mut candidate = short.first(input, pos);
        // A lookahead may have put this position in already.
        while candidate != match_finder::NO_POSITION && candidate >= pos {
            candidate = short.previous(candidate);
        }
        let mut walked = 0;
        while candidate != match_finder::NO_POSITION && walked < SHORT_WALK {
            let distance = pos - candidate;
            if distance > max_distance {
                break;
            }
            let length = match_length(input, pos, distance, max_length);
            if length < 4 {
                walked += SHORT_MISS_COST;
            } else {
                walked += 1;
                shares_four = true;
                self.consider(&mut best, prices, state, length, distance);
                if length > longest {
                    longest = length;
                    if length >= self.nice || length == max_length {
                        return best;
                    }
                }
            }
            candidate = short.previous(candidate);
        }
        let Some(long) = finder.long.as_deref() else {
            return best;
        };
        if !shares_four || max_length < LONG_KEY {
            return best;
        }
        let mut candidate = long.first(input, pos);
        while candidate != match_finder::NO_POSITION && candidate >= pos {
            candidate = long.previous(candidate);
        }
        let mut walked = 0;
        while candidate != match_finder::NO_POSITION && walked < self.long_walk {
            let distance = pos - candidate;
            if distance > max_distance {
                break;
            }
            walked += 1;
            // Below the key's length every candidate is measured, since a
            // collision in the bucket shares nothing; past it, only one that
            // could be longer.
            if longest < LONG_KEY || input[candidate + longest] == input[pos + longest] {
                let length = match_length(input, pos, distance, max_length);
                if length > longest {
                    self.consider(&mut best, prices, state, length, distance);
                    longest = length;
                    if length >= self.nice || length == max_length {
                        return best;
                    }
                }
            }
            candidate = long.previous(candidate);
        }
        best
    }
}

/// How many literals to code where no match was taken, `left` bytes from
/// the end, and the misses after them. A literal before a match the
/// lookahead deferred to is no miss, and is coded alone so that the parse
/// still reaches that match.
fn literal_step(misses: usize, deferred: bool, left: usize) -> (usize, usize) {
    if deferred {
        return (1, 0);
    }
    let misses = misses + 1;
    (1 + (misses >> MISS_SHIFT).min(left - 1), misses)
}

/// The chains of a [`LazyFinder`] the long-chain parse walks, taken out of it
/// once rather than told apart at every position.
struct LongChainFinder<'a> {
    short: &'a mut Rar50MatchFinder,
    long: Option<&'a mut LongChains>,
}

impl LongChainFinder<'_> {
    #[inline]
    fn insert(&mut self, input: &[u8], pos: usize) {
        self.short.insert(input, pos);
        if let Some(long) = &mut self.long {
            long.insert(input, pos);
        }
    }
}

/// Puts every position from `*inserted` up to `to` into the chains.
#[inline]
fn insert_to(finder: &mut LongChainFinder<'_>, input: &[u8], inserted: &mut usize, to: usize) {
    while *inserted < to {
        finder.insert(input, *inserted);
        *inserted += 1;
    }
}

/// The lazy parse of `block` over long and short chains, priced as it goes.
/// See [`EncodeOptions::long_chains`].
///
/// At each position it takes the best match where that costs less than its
/// bytes as literals, unless one found up to `lazy_lookahead` (1 or 2)
/// positions on saves more than the literals before it cost over the block's
/// recent rate.
pub(super) fn long_chain_tokens<T: From<EncodeToken>>(
    input: &[u8],
    block: Range<usize>,
    finder: &mut LazyFinder,
    options: EncodeOptions,
    distance_size: usize,
    mut progress: Option<&mut dyn FnMut(usize) -> bool>,
    allowance: &Allowance,
) -> Result<Buffer<T>> {
    let LazyFinder {
        short: ShortSearch::Chains(short),
        long,
    } = finder
    else {
        return Err(Error::InvalidData(
            "the long-chain parse searches chains, not rows",
        ));
    };
    let finder = &mut LongChainFinder {
        short,
        long: long.as_mut(),
    };
    let (start, end) = (block.start, block.end);
    let mut tokens = Buffer::new(allowance);
    let mut prices = Prices::new(&input[start..end]);
    let mut state = EncoderMatchState::default();
    let search = Search {
        input,
        end,
        max_distance: options.max_match_distance,
        long_walk: if end - start >= NEAR_UNIFORM_MIN_BLOCK
            && prices.literal_average >= NEAR_UNIFORM_LITERAL
        {
            0
        } else {
            options.max_match_candidates
        },
        nice: options.nice(),
        distance_size,
    };
    let lookahead = options.lazy_lookahead.clamp(1, 2);
    // The scan decides only where the chains are walked; every position
    // still goes into them.
    let mut noise = NoiseScan::with_cells(start);
    let mut inserted = start;
    let mut pos = start;
    let mut pending: Option<Found> = None;
    let mut misses = 0usize;
    let mut next_report = 0usize;
    while pos < end {
        insert_to(finder, input, &mut inserted, pos);
        let current = pending.take().or_else(|| {
            let chains = !noise.skips(input, pos);
            search.best(finder, pos, &state, &prices, chains)
        });
        let mut deferred = false;
        let take = match current {
            Some(current)
                if current.price < search.literals(&prices, pos, pos + current.length) =>
            {
                let mut take = Some(current);
                if current.length < search.nice {
                    // What the literals before a later match cost beyond the
                    // rate the gains are counted at.
                    let mut excess = 0;
                    for ahead in 1..=lookahead {
                        if pos + ahead >= end {
                            break;
                        }
                        excess += prices.literal(input[pos + ahead - 1]) - prices.rate;
                        insert_to(finder, input, &mut inserted, pos + ahead);
                        let chains = !noise.skips(input, pos + ahead);
                        let next = search.best(finder, pos + ahead, &state, &prices, chains);
                        if let Some(next) = next {
                            if next.gain - excess > current.gain {
                                take = None;
                                deferred = true;
                                if ahead == 1 {
                                    pending = Some(next);
                                }
                                break;
                            }
                        }
                    }
                }
                take
            }
            _ => None,
        };
        match take {
            Some(Found {
                length,
                distance,
                price,
                ..
            }) => {
                misses = 0;
                prices.count_match(
                    price,
                    length,
                    state.encode_valid_match(length, distance, distance_size),
                );
                tokens.push(T::from(EncodeToken::Match { length, distance }))?;
                state.remember(length, distance);
                pos += length;
            }
            None => {
                let skipped;
                (skipped, misses) = literal_step(misses, deferred, end - pos);
                for &byte in &input[pos..pos + skipped] {
                    prices.count_literal(byte);
                    tokens.push(T::from(EncodeToken::Literal(byte)))?;
                }
                pos += skipped;
            }
        }
        let consumed = pos - start;
        if consumed >= next_report {
            if progress
                .as_deref_mut()
                .is_some_and(|report| !report(consumed))
            {
                return Err(Error::Cancelled);
            }
            next_report = consumed.saturating_add(1024 * 1024);
        }
    }
    insert_to(finder, input, &mut inserted, end);
    if progress.is_some_and(|report| !report(end - start)) {
        return Err(Error::Cancelled);
    }
    Ok(tokens)
}

#[cfg(test)]
#[path = "long_chains_tests.rs"]
mod tests;
