//! A RAR 5 compression level the caller sets knob by knob.

use crate::codec::rar50::{EncodeOptions, Rar50Screening, ShortestPath};
use crate::error::{Error, Result};

/// What the RAR 5 and RAR 7 writer does to compress, in place of a level of
/// its ladder.
///
/// [`Rar50Settings::for_level`] gives the settings of a level; change what
/// your level should do differently and hand the result to
/// [`crate::Builder::rar50_settings`] or [`super::WriterOptions::with_rar50_settings`].
/// The writer then ignores the compression level, except that level 0,
/// storing, still stores.
///
/// Members record [`method`](Self::method) as their compression method, the
/// number rar's `-m` sets. It tells a reader nothing about how the data is
/// coded; the other settings decide that.
///
/// The fields are private, so a later knob is a new method and not a
/// breaking change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rar50Settings {
    method: u8,
    max_dictionary_size: u64,
    filter_search: bool,
    encode: EncodeOptions,
}

impl Rar50Settings {
    /// The settings of `level`, 1 to 5.
    pub fn for_level(level: u8) -> Result<Self> {
        if !(1..=5).contains(&level) {
            return Err(Error::InvalidArgument(
                "RAR 5 settings describe levels 1 to 5; level 0 stores",
            ));
        }
        super::filter_policy::ladder_settings(level)
    }

    /// The match distance is the writer's to set, from the dictionary it
    /// chooses, so settings hold none and compare equal without it.
    pub(super) const fn from_parts(
        method: u8,
        max_dictionary_size: u64,
        filter_search: bool,
        encode: EncodeOptions,
    ) -> Self {
        Self {
            method,
            max_dictionary_size,
            filter_search,
            encode: encode.with_max_match_distance(0),
        }
    }

    /// The method members record, 1 to 5.
    pub const fn method(&self) -> u8 {
        self.method
    }

    /// Record `method`, 1 to 5, as the members' compression method. The
    /// writer refuses other values.
    pub const fn with_method(mut self, method: u8) -> Self {
        self.method = method;
        self
    }

    /// The largest dictionary the writer fits to the data.
    pub const fn max_dictionary_size(&self) -> u64 {
        self.max_dictionary_size
    }

    /// Fit the dictionary to the data up to `bytes`, a power of two of at
    /// least 128 KiB that the target can declare. The writer still halves a
    /// fitted dictionary to stay within its memory budget, and a dictionary
    /// the caller names wins over this.
    pub const fn with_max_dictionary_size(mut self, bytes: u64) -> Self {
        self.max_dictionary_size = bytes;
        self
    }

    /// Whether [`crate::FilterPolicy::Auto`] looks for a filter.
    pub const fn filter_search(&self) -> bool {
        self.filter_search
    }

    /// Let [`crate::FilterPolicy::Auto`] look for a filter (the default for
    /// levels 2 to 5), or compress every member as it stands (level 1). An
    /// explicit filter is applied either way.
    pub const fn with_filter_search(mut self, enabled: bool) -> Self {
        self.filter_search = enabled;
        self
    }

    /// How many candidates a search visits at most.
    pub const fn match_candidates(&self) -> usize {
        self.encode.max_match_candidates
    }

    /// Visit at most `candidates` positions of a hash chain or binary tree
    /// per search.
    pub const fn with_match_candidates(mut self, candidates: usize) -> Self {
        self.encode.max_match_candidates = candidates;
        self
    }

    /// Whether the parse takes the best match at each position as it comes.
    pub const fn greedy(&self) -> bool {
        self.encode.greedy
    }

    /// Parse greedily. Lazy matching and the shortest-path parse each take
    /// precedence over it.
    pub const fn with_greedy(mut self, enabled: bool) -> Self {
        self.encode = self.encode.with_greedy(enabled);
        self
    }

    /// Whether the parse looks ahead before it takes a match.
    pub const fn lazy_matching(&self) -> bool {
        self.encode.lazy_matching
    }

    /// Look [`lazy_lookahead`](Self::lazy_lookahead) bytes ahead before
    /// taking a match. Levels that parse by shortest path keep it on too:
    /// their filter search screens with a lazy parse.
    pub const fn with_lazy_matching(mut self, enabled: bool) -> Self {
        self.encode = self.encode.with_lazy_matching(enabled);
        self
    }

    /// How far a lazy parse looks ahead.
    pub const fn lazy_lookahead(&self) -> usize {
        self.encode.lazy_lookahead
    }

    /// Look up to `bytes` positions ahead in a lazy parse.
    pub const fn with_lazy_lookahead(mut self, bytes: usize) -> Self {
        self.encode = self.encode.with_lazy_lookahead(bytes);
        self
    }

    /// Whether blocks are parsed by shortest path over a binary tree.
    pub const fn shortest_path(&self) -> bool {
        self.encode.optimal_parse
    }

    /// Parse each block by shortest path over a binary-tree search.
    pub const fn with_shortest_path(mut self, enabled: bool) -> Self {
        self.encode = self.encode.with_optimal_parse(enabled);
        self
    }

    /// The match length past which a search stops.
    pub const fn nice_match_length(&self) -> usize {
        self.encode.nice_match_length
    }

    /// Take a match of `length` or longer without searching the positions it
    /// covers. The writer holds it between 8 and the longest match it codes.
    pub const fn with_nice_match_length(mut self, length: usize) -> Self {
        self.encode = self.encode.with_nice_match_length(length);
        self
    }

    /// How many times the shortest-path parse prices a block.
    pub const fn parse_passes(&self) -> usize {
        self.encode.parse_passes
    }

    /// Price each block `passes` times, at least once, in the shortest-path
    /// parse.
    pub const fn with_parse_passes(mut self, passes: usize) -> Self {
        self.encode = self.encode.with_parse_passes(passes);
        self
    }

    /// Whether the first pricing pass starts from a quick parse's tables.
    pub const fn seeded_pricing(&self) -> bool {
        self.encode.seeded_pricing
    }

    /// Price the shortest path's first pass against the tables of a quick
    /// parse of the block's own matches rather than a flat guess.
    pub const fn with_seeded_pricing(mut self, enabled: bool) -> Self {
        self.encode = self.encode.with_seeded_pricing(enabled);
        self
    }

    /// How soon a tree search gives up where matches stay short.
    pub const fn tree_impatience(&self) -> u8 {
        self.encode.tree_impatience
    }

    /// Give up a tree search early where matches stay short: 0 never does,
    /// 1 counts a node that does not lengthen a match shorter than six bytes
    /// as four, 2 also stops at a hash collision.
    pub const fn with_tree_impatience(mut self, impatience: u8) -> Self {
        self.encode = self.encode.with_tree_impatience(impatience);
        self
    }

    /// Whether the lazy parse also walks chains keyed on twelve bytes.
    pub const fn long_chains(&self) -> bool {
        self.encode.long_chains
    }

    /// Let the lazy parse walk chains keyed on twelve bytes beside the
    /// four-byte ones and choose by what each choice costs in its block.
    /// Greedy matching and the shortest path ignore it. No level uses it.
    pub const fn with_long_chains(mut self, enabled: bool) -> Self {
        self.encode = self.encode.with_long_chains(enabled);
        self
    }

    /// The shortest path a whole member takes instead of the lazy parse over
    /// long chains, as `(nice_match_length, lazy_lookahead)`.
    pub const fn whole_member_shortest_path(&self) -> Option<(usize, usize)> {
        match self.encode.whole_member_shortest_path {
            Some(path) => Some((path.nice_match_length, path.lazy_lookahead)),
            None => None,
        }
    }

    /// With long chains, parse a whole member of more than 2 KiB and at most
    /// 4 MiB by shortest path where its samples say that does better, with
    /// this nice match length and the lookahead its filter search screens
    /// with. `None` parses every member lazily.
    pub const fn with_whole_member_shortest_path(mut self, path: Option<(usize, usize)>) -> Self {
        let path = match path {
            Some((nice_match_length, lazy_lookahead)) => Some(ShortestPath {
                nice_match_length,
                lazy_lookahead,
            }),
            None => None,
        };
        self.encode = self.encode.with_whole_member_shortest_path(path);
        self
    }

    /// Whether the shortest-path parse searches a block's positions side by
    /// side.
    pub const fn side_by_side(&self) -> bool {
        self.encode.side_by_side
    }

    /// Let the shortest-path parse search a block's positions side by side,
    /// split between threads by hash. The archive is the same at any thread
    /// count.
    pub const fn with_side_by_side(mut self, enabled: bool) -> Self {
        self.encode = self.encode.with_side_by_side(enabled);
        self
    }

    /// Whether a member coded in runs is searched side by side in one job.
    pub const fn side_by_side_runs(&self) -> bool {
        self.encode.side_by_side_runs
    }

    /// Search a member coded in runs side by side in one job, from three
    /// threads on, rather than a job a run. The archive is the same at any
    /// thread count. No level uses it.
    pub const fn with_side_by_side_runs(mut self, enabled: bool) -> Self {
        self.encode = self.encode.with_side_by_side_runs(enabled);
        self
    }

    /// What the writer measures with where it does not code with these
    /// settings' parse, or `None` to measure as rars's levels do.
    pub const fn screening(&self) -> Option<Rar50Screening> {
        self.encode.screening
    }

    /// Measure the filter search and the store probe with `screening`
    /// instead of the values rars's levels hold, so that these settings
    /// write the same whatever the levels become. `None` follows the
    /// levels.
    pub const fn with_screening(mut self, screening: Option<Rar50Screening>) -> Self {
        self.encode = self.encode.with_screening(screening);
        self
    }

    /// The encoder's options for a dictionary of `dictionary_size` bytes.
    pub(super) fn encode_options(&self, dictionary_size: u64) -> Result<EncodeOptions> {
        let distance = usize::try_from(dictionary_size).map_err(|_| {
            Error::InvalidArgument("RAR 5 dictionary size exceeds this platform's address space")
        })?;
        Ok(self.encode.with_max_match_distance(distance))
    }

    /// A lazy level over long chains that parses most whole members of 2 KiB
    /// to 4 MiB by shortest path: what the tests of those mechanisms write.
    #[cfg(test)]
    pub(super) fn lazy_over_long_chains() -> Self {
        Self::for_level(3)
            .expect("level 3 has settings")
            .with_shortest_path(false)
            .with_lazy_lookahead(1)
            .with_nice_match_length(128)
            .with_parse_passes(1)
            .with_tree_impatience(2)
            .with_long_chains(true)
            .with_whole_member_shortest_path(Some((32, 2)))
    }

    /// A shortest-path level that searches a member coded in runs side by
    /// side, as ArcForge's level 5 does: what the tests of that search write.
    #[cfg(test)]
    pub(super) fn side_by_side_shortest_path() -> Self {
        Self::for_level(5)
            .expect("level 5 has settings")
            .with_max_dictionary_size(8 << 20)
            .with_match_candidates(14)
            .with_nice_match_length(128)
            .with_parse_passes(1)
            .with_seeded_pricing(true)
            .with_tree_impatience(1)
            .with_side_by_side_runs(true)
    }

    /// Refuses settings the writer cannot honour for `target`.
    pub(super) fn validate(&self, target: crate::ArchiveVersion) -> Result<()> {
        if !(1..=5).contains(&self.method) {
            return Err(Error::InvalidArgument(
                "a RAR 5 compression method runs from 1 to 5",
            ));
        }
        if !self.max_dictionary_size.is_power_of_two()
            || self.max_dictionary_size < super::DEFAULT_RAR50_DICTIONARY_SIZE
        {
            return Err(Error::InvalidArgument(
                "a RAR 5 dictionary is a power of two of at least 128 KiB",
            ));
        }
        super::filter_policy::validate_dictionary_size(target, self.max_dictionary_size)
    }
}

#[cfg(test)]
mod tests {
    use super::Rar50Settings;

    /// The shortest path a whole member takes is the parse the lazy
    /// settings stand in for, even the lookahead of the lazy parse that
    /// screens its filters.
    #[test]
    fn the_whole_member_shortest_path_is_the_parse_it_stands_in_for() {
        for dictionary in [128 << 10, 4 << 20, 64 << 20] {
            let lazy = Rar50Settings::lazy_over_long_chains()
                .encode_options(dictionary)
                .unwrap();
            let before = Rar50Settings::lazy_over_long_chains()
                .with_shortest_path(true)
                .with_long_chains(false)
                .with_whole_member_shortest_path(None)
                .with_nice_match_length(32)
                .with_lazy_lookahead(2)
                .encode_options(dictionary)
                .unwrap();
            assert_eq!(lazy.shortest_path(), Some(before), "{dictionary}");
            assert_eq!(lazy.lazy_lookahead, 1);
        }
    }
}
