use super::*;

fn long_options(candidates: usize) -> EncodeOptions {
    EncodeOptions::new(candidates)
        .with_lazy_matching(true)
        .with_lazy_lookahead(1)
        .with_nice_match_length(128)
        .with_long_chains(true)
}

/// The tokens the long-chain parse chooses for `input[start..]`, with
/// `input[..start]` in the chains as history.
fn tokens(input: &[u8], start: usize, options: EncodeOptions) -> Vec<EncodeToken> {
    let allowance = Allowance::default();
    let mut finder = LongChainFinder::new(input, start, options, &allowance).unwrap();
    tokens_from(input, start, &mut finder, options)
}

fn tokens_from(
    input: &[u8],
    start: usize,
    finder: &mut LongChainFinder,
    options: EncodeOptions,
) -> Vec<EncodeToken> {
    let tokens: Buffer<EncodeToken> = long_chain_tokens(
        input,
        start..input.len(),
        finder,
        options,
        DISTANCE_TABLE_SIZE_50,
        None,
        &Allowance::default(),
    )
    .unwrap();
    tokens.to_vec()
}

/// Replays `tokens` the way a decoder would.
fn replay(tokens: &[EncodeToken]) -> Vec<u8> {
    let mut out = Vec::new();
    for token in tokens {
        match *token {
            EncodeToken::Literal(byte) => out.push(byte),
            EncodeToken::Match { length, distance } => {
                assert!(
                    distance >= 1 && distance <= out.len(),
                    "{distance} past {}",
                    out.len()
                );
                for _ in 0..length {
                    out.push(out[out.len() - distance]);
                }
            }
            ref other => panic!("unexpected token {other:?}"),
        }
    }
    out
}

/// A deterministic stream of pseudo-random bytes.
fn noise(len: usize, mut seed: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        })
        .collect()
}

/// Words from a small vocabulary in a pseudo-random order, the shape of the
/// #403 text bench.
fn words(len: usize, seed: u64) -> Vec<u8> {
    const VOCABULARY: [&str; 24] = [
        "archive", "member", "header", "volume", "window", "filter", "table", "solid", "length",
        "offset", "repair", "stream", "and", "the", "of", "a", "is", "in", "for", "to", "block",
        "token", "match", "distance",
    ];
    let picks = noise(len, seed);
    let mut out = Vec::with_capacity(len + 16);
    let mut index = 0;
    while out.len() < len {
        out.extend_from_slice(VOCABULARY[picks[index] as usize % VOCABULARY.len()].as_bytes());
        out.push(if picks[index].is_multiple_of(11) {
            b'\n'
        } else {
            b' '
        });
        index += 1;
    }
    out.truncate(len);
    out
}

fn round_trip(input: &[u8], options: EncodeOptions) -> usize {
    let packed = encode_lz_member_with_options(input, 0, options).unwrap();
    let unpacked = Unpack50Decoder::new()
        .decode_member_with_dictionary(
            &packed,
            0,
            input.len(),
            input.len().next_power_of_two().max(256 << 10),
            false,
            DecodeMode::Lz,
        )
        .unwrap();
    assert!(
        unpacked == input,
        "round trip of {} bytes differs",
        input.len()
    );
    packed.len()
}

#[test]
fn log2_16_rounds_down_to_the_sixteenth() {
    assert_eq!(log2_16(1), 0);
    assert_eq!(log2_16(2), 16);
    assert_eq!(log2_16(3), 25);
    assert_eq!(log2_16(4), 32);
    assert_eq!(log2_16(1 << 20), 320);
    assert_eq!(log2_16(u32::MAX), 31 * 16 + 15);
    let mut previous = 0;
    for value in 1..70_000 {
        let price = log2_16(value);
        assert!(price >= previous, "log2_16({value}) fell");
        let exact = (f64::from(value).log2() * 16.0).floor() as Price;
        assert!(
            (exact - price).abs() <= 1,
            "log2_16({value}) = {price}, {exact}"
        );
        previous = price;
    }
}

#[test]
fn twelve_byte_chains_hold_only_strings_that_long() {
    let mut input = noise(4096, 7);
    let phrase = b"0123456789abcdef";
    input[100..116].copy_from_slice(phrase);
    input[2000..2016].copy_from_slice(phrase);
    // The same first eleven bytes, then a different twelfth.
    input[3000..3016].copy_from_slice(phrase);
    input[3011] = b'X';
    let mut chains = LongChains::with_allowance(input.len(), &Allowance::default()).unwrap();
    for pos in 0..input.len() {
        chains.insert(&input, pos);
    }
    assert_eq!(chains.first(&input, 2000), 2000);
    assert_eq!(chains.previous(2000), 100);
    let mut candidate = chains.first(&input, 3000);
    assert_eq!(candidate, 3000);
    candidate = chains.previous(candidate);
    while candidate != match_finder::NO_POSITION {
        assert_ne!(input[candidate..candidate + 12], input[3000..3012]);
        assert!(candidate != 100 && candidate != 2000);
        candidate = chains.previous(candidate);
    }
    // The last eleven positions have no twelve bytes to key on.
    let end = input.len();
    let mut tail = LongChains::with_allowance(end, &Allowance::default()).unwrap();
    tail.insert(&input, end - 12);
    tail.insert(&input, end - 11);
    assert_eq!(tail.first(&input, end - 12), end - 12);
    assert_eq!(tail.previous(end - 12), match_finder::NO_POSITION);
}

#[test]
fn a_finder_is_charged_what_it_allocates() {
    for len in [300, 100_000, 1 << 20, 3 << 20] {
        for dictionary in [128 << 10, 4 << 20] {
            let options = long_options(8).with_max_match_distance(dictionary);
            let allowance = Allowance::limited(u64::MAX);
            let finder = LongChainFinder::new(&vec![0; len], 0, options, &allowance).unwrap();
            assert_eq!(
                allowance.used(),
                LongChainFinder::bytes_for_window(len, options),
                "{len} bytes, dictionary {dictionary}"
            );
            let rows = matches!(finder.short, ShortChains::Rows(_));
            assert_eq!(rows, len.min(dictionary) >= 1 << 20);
        }
    }
}

#[test]
fn match_prices_follow_the_format() {
    let prices = Prices::new(b"some text to price");
    let fresh = EncoderMatchState::default();
    // A new match must be two bytes longer than its distance's bonus.
    assert!(prices
        .of_match(&fresh, 2, 1, DISTANCE_TABLE_SIZE_50)
        .is_some());
    assert!(prices
        .of_match(&fresh, 2, 0x101, DISTANCE_TABLE_SIZE_50)
        .is_none());
    assert!(prices
        .of_match(&fresh, 3, 0x101, DISTANCE_TABLE_SIZE_50)
        .is_some());
    assert!(prices
        .of_match(&fresh, 4, 0x40001, DISTANCE_TABLE_SIZE_50)
        .is_none());
    assert!(prices
        .of_match(&fresh, 5, 0x40001, DISTANCE_TABLE_SIZE_50)
        .is_some());
    assert!(prices
        .of_match(&fresh, 1, 1, DISTANCE_TABLE_SIZE_50)
        .is_none());
    // A distance past the table has no code.
    assert!(prices
        .of_match(&fresh, 64, 1 << 30, DISTANCE_TABLE_SIZE_50)
        .is_some());
    assert!(prices.of_match(&fresh, 64, 1 << 30, 40).is_none());
    // A repeated distance needs no distance code, and the last length
    // again is one symbol.
    let state = EncoderMatchState {
        reps: [5000, 0, 0, 0],
        last_length: 9,
    };
    let repeat = prices
        .of_match(&state, 6, 5000, DISTANCE_TABLE_SIZE_50)
        .unwrap();
    let new = prices
        .of_match(&fresh, 6, 5000, DISTANCE_TABLE_SIZE_50)
        .unwrap();
    assert!(repeat < new);
    assert_eq!(
        prices.of_match(&state, 9, 5000, DISTANCE_TABLE_SIZE_50),
        Some(prices.main_price[257])
    );
}

#[test]
fn the_long_chains_reach_a_match_the_short_ones_bury() {
    // A long phrase, then many strings that share its first eight bytes and
    // nothing more, then the phrase again. Its four-byte chain holds every
    // one of those strings ahead of the first copy.
    let phrase: Vec<u8> = b"pub fn decode_member_with_dictionary(&mut self) -> Result<()>".to_vec();
    let mut input = noise(256, 3);
    input.extend_from_slice(&phrase);
    let filler = noise(64 * 400, 9);
    for (index, chunk) in filler.chunks(64).enumerate() {
        input.extend_from_slice(&phrase[..8]);
        input.extend_from_slice(&chunk[..40]);
        input.extend_from_slice(format!("{index:08}").as_bytes());
    }
    let far = input.len() - 256;
    input.extend_from_slice(&phrase);
    input.extend_from_slice(b"\n}\n");

    let start = input.len() - phrase.len() - 3;
    let long = tokens(&input, start, long_options(8));
    assert_eq!(replay_with_history(&input[..start], &long), input[start..]);
    assert!(
        long.iter().any(|token| matches!(
            *token,
            EncodeToken::Match { length, distance } if length >= phrase.len() && distance == far
        )),
        "{long:?}"
    );
    // The four-byte chains alone see only the most recent strings, which
    // share eight bytes.
    let short = tokens(&input, start, long_options(0));
    assert!(!short.iter().any(
        |token| matches!(*token, EncodeToken::Match { length, .. } if length >= phrase.len())
    ));
}

fn replay_with_history(history: &[u8], tokens: &[EncodeToken]) -> Vec<u8> {
    let mut all = history.to_vec();
    let mut out = Vec::new();
    for token in tokens {
        match *token {
            EncodeToken::Literal(byte) => {
                all.push(byte);
                out.push(byte);
            }
            EncodeToken::Match { length, distance } => {
                for _ in 0..length {
                    let byte = all[all.len() - distance];
                    all.push(byte);
                    out.push(byte);
                }
            }
            ref other => panic!("unexpected token {other:?}"),
        }
    }
    out
}

#[test]
fn the_parse_replays_to_its_input() {
    let mut mixed = words(150_000, 1);
    mixed.extend(noise(40_000, 2));
    mixed.extend(std::iter::repeat_n(0u8, 20_000));
    mixed.extend(words(60_000, 1));
    for input in [
        words(100_000, 5),
        noise(70_000, 6),
        calls(50_000, 4),
        mixed,
        Vec::new(),
        vec![7],
    ] {
        let parsed = tokens(&input, 0, long_options(8));
        assert_eq!(replay(&parsed), input);
    }
}

#[test]
fn members_round_trip_through_the_decoder() {
    let text = words(300_000, 11);
    let window = long_options(8).with_max_match_distance(64 * 1024);
    let small = round_trip(&text, window);
    let wide = round_trip(&text, long_options(8));
    // A wider window finds more.
    assert!(wide < small, "{wide} >= {small}");
    assert!(wide < text.len() / 3, "{wide}");
    round_trip(&noise(200_000, 12), long_options(8));
    round_trip(&vec![b'a'; 300_000], long_options(8));
    let mut source = Vec::new();
    for line in 0..6000 {
        source.extend_from_slice(
            format!(
                "    let value_{} = table[{}].offset + {};\n",
                line % 97,
                line % 13,
                line
            )
            .as_bytes(),
        );
    }
    round_trip(&source, long_options(8));
}

#[test]
fn the_long_chains_pack_word_text_smaller() {
    let text = words(400_000, 21);
    let without = round_trip(&text, long_options(8).with_long_chains(false));
    let with = round_trip(&text, long_options(8));
    assert!(with < without, "{with} >= {without}");
}

#[test]
fn a_member_parses_the_same_whole_or_from_history() {
    // What a run of a member sees: the same bytes, its start in the chains
    // as history rather than parsed.
    let text = words(200_000, 31);
    let start = 120_000;
    let whole = {
        let allowance = Allowance::default();
        let options = long_options(8);
        let mut finder = LongChainFinder::new(&text, 0, options, &allowance).unwrap();
        let _: Buffer<EncodeToken> = long_chain_tokens(
            &text,
            0..start,
            &mut finder,
            options,
            DISTANCE_TABLE_SIZE_50,
            None,
            &allowance,
        )
        .unwrap();
        let rest: Buffer<EncodeToken> = long_chain_tokens(
            &text,
            start..text.len(),
            &mut finder,
            options,
            DISTANCE_TABLE_SIZE_50,
            None,
            &allowance,
        )
        .unwrap();
        rest.to_vec()
    };
    assert_eq!(tokens(&text, start, long_options(8)), whole);
}

#[test]
fn near_uniform_blocks_walk_no_long_chains() {
    assert!(Prices::new(&noise(64 * 1024, 41)).literal_average >= NEAR_UNIFORM_LITERAL);
    assert!(Prices::new(&words(64 * 1024, 42)).literal_average < NEAR_UNIFORM_LITERAL);
}

#[test]
fn the_parse_reports_progress_and_stops_when_cancelled() {
    let text = words(3 << 20, 51);
    let options = long_options(8);
    let allowance = Allowance::default();
    let mut finder = LongChainFinder::new(&text, 0, options, &allowance).unwrap();
    let mut reports = Vec::new();
    let mut report = |done: usize| {
        reports.push(done);
        done < (1 << 20)
    };
    let result: Result<Buffer<EncodeToken>> = long_chain_tokens(
        &text,
        0..text.len(),
        &mut finder,
        options,
        DISTANCE_TABLE_SIZE_50,
        Some(&mut report),
        &allowance,
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(
        reports.len() >= 2 && *reports.last().unwrap() >= 1 << 20,
        "{reports:?}"
    );
}

#[test]
fn a_small_dictionary_fills_few_long_heads() {
    let small = long_options(8).with_max_match_distance(128 * 1024);
    assert_eq!(long_hash_bits(small), 14);
    assert_eq!(
        long_hash_bits(long_options(8).with_max_match_distance(1024)),
        10
    );
    for dictionary in [2 << 20, 4 << 20, 8 << 20, 1 << 30] {
        let options = long_options(8).with_max_match_distance(dictionary);
        assert_eq!(long_hash_bits(options), 18, "{dictionary}");
    }
}

/// A run's window starts a dictionary before it and a whole member's at the
/// member's start.
#[test]
fn a_run_parses_as_its_member_does_on_each_side_of_a_head_size() {
    let text = words(3 << 20, 61);
    let start = 5 << 19;
    for dictionary in [8 << 10, 16 << 10, 32 << 10, 64 << 10, 1 << 20, 2 << 20] {
        let options = long_options(8).with_max_match_distance(dictionary);
        let whole = tokens(&text, start, options);
        let run = tokens(&text[start - dictionary..], dictionary, options);
        assert!(whole == run, "dictionary {dictionary}");
        assert!(replay_with_history(&text[..start], &whole) == text[start..]);
    }
}

/// [`calls`] and noise crowd buckets with positions that share only the hash.
#[test]
fn the_parse_codes_the_same_over_rows_as_over_links() {
    let len = 5 << 18;
    let mut mixed = calls(len / 2, 4);
    mixed.extend(words(len / 4, 5));
    mixed.extend(noise(len / 4, 6));
    for input in [words(len, 1), calls(len, 2), noise(len, 3), mixed] {
        for start in [0, len / 2] {
            let options = long_options(8);
            let allowance = Allowance::default();
            let mut rows = LongChainFinder::new(&input, start, options, &allowance).unwrap();
            assert!(matches!(rows.short, ShortChains::Rows(_)));
            let mut over_links = LongChainFinder::new(&input, start, options, &allowance).unwrap();
            let mut links = Rar50MatchFinder::new(input.len());
            links.insert_run(&input, 0..start);
            over_links.short = ShortChains::Links(links);
            assert!(
                tokens_from(&input, start, &mut rows, options)
                    == tokens_from(&input, start, &mut over_links, options),
                "from {start}"
            );
        }
    }
}

/// Bytes shaped like machine code: call opcodes whose operands differ in
/// their low bytes.
fn calls(len: usize, seed: u64) -> Vec<u8> {
    let mut out = noise(len, seed);
    for pos in (0..len.saturating_sub(5)).step_by(7) {
        out[pos] = 0xE8;
        out[pos + 3] = 0;
        out[pos + 4] = 0;
    }
    out
}

#[test]
fn a_deferred_literal_is_coded_alone_and_is_no_miss() {
    // Past 128 misses a literal step covers more than one byte, but not
    // one before a match the lookahead deferred to, however far ahead.
    assert_eq!(literal_step(0, false, 100), (1, 1));
    assert_eq!(literal_step(127, false, 100), (2, 128));
    assert_eq!(literal_step(300, false, 100), (3, 301));
    assert_eq!(literal_step(300, true, 100), (1, 0));
    // Nor past the block's end.
    assert_eq!(literal_step(5000, false, 2), (2, 5001));
    assert_eq!(literal_step(5000, false, 1), (1, 5001));
    // A lookahead of two still replays.
    let text = words(50_000, 71);
    let parsed = tokens(&text, 0, long_options(8).with_lazy_lookahead(2));
    assert_eq!(replay(&parsed), text);
}

/// Members of a few hundred bytes code too few tokens to reach a pricing
/// made for long blocks, so their parse would run on the priors alone and
/// pack larger than the shortest path over a tree that level 3 used to take.
#[test]
fn short_members_pack_no_larger_than_the_shortest_path() {
    let optimal = EncodeOptions::new(8)
        .with_lazy_matching(true)
        .with_optimal_parse(true)
        .with_nice_match_length(32)
        .with_parse_passes(1)
        .with_tree_impatience(2)
        .with_max_match_distance(128 << 10);
    let text = words(300 * 400, 37);
    let (mut lazy, mut shortest) = (0, 0);
    for member in text.chunks(300) {
        lazy += round_trip(member, long_options(8));
        shortest += round_trip(member, optimal);
    }
    assert!(lazy <= shortest, "{lazy} > {shortest}");
}

#[test]
fn a_short_block_prices_from_its_own_choices_sooner() {
    for (len, first) in [
        (0, 16),
        (300, 16),
        (1024, 32),
        (4096, 128),
        (8192, 256),
        (1 << 20, 256),
    ] {
        let prices = Prices::new(&vec![b'a'; len]);
        assert_eq!(prices.reprice_at, first, "{len} bytes");
    }
}

/// Level 3's lazy parse, and the shortest path it keeps for most whole members.
fn level_three(window: usize) -> (EncodeOptions, EncodeOptions, EncodeOptions) {
    let lazy = long_options(8)
        .with_parse_passes(1)
        .with_tree_impatience(2)
        .with_max_match_distance(window);
    let shortest = lazy
        .with_optimal_parse(true)
        .with_long_chains(false)
        .with_nice_match_length(32)
        .with_lazy_lookahead(2);
    let path = super::ShortestPath {
        nice_match_length: 32,
        lazy_lookahead: 2,
    };
    (
        lazy.with_whole_member_shortest_path(Some(path)),
        lazy,
        shortest,
    )
}

/// Bytes of every value, as machine code has: copies of a few kilobytes of
/// noise, each with a byte in 97 changed.
fn binary(len: usize, seed: u64) -> Vec<u8> {
    let source = noise(4096, seed);
    let mut out = Vec::with_capacity(len);
    let mut copy = 0u8;
    while out.len() < len {
        let start = out.len();
        out.extend_from_slice(&source);
        for byte in out[start..].iter_mut().step_by(97) {
            *byte = byte.wrapping_add(copy | 1);
        }
        copy = copy.wrapping_add(1);
    }
    out.truncate(len);
    out
}

/// The lazy parse packs whole members of text from 2 KiB to 4 MiB larger
/// than the shortest path that level 3 took before it, so it hands them back
/// to that parse, and machine code past 128 KiB too, which it parses slower.
/// Shorter text, and shorter machine code, keep the lazy parse, which packs
/// them smaller.
#[test]
fn whole_members_take_the_shortest_path_from_2_kib_to_4_mib() {
    let (options, lazy, shortest) = level_three(128 << 10);
    let text = words(24 << 10, 41);
    for len in [2049, 24 << 10] {
        let member = &text[..len];
        let chosen = encode_lz_member_with_options(member, 0, options).unwrap();
        let parsed = encode_lz_member_with_options(member, 0, shortest).unwrap();
        assert!(chosen == parsed, "{len} bytes of text");
    }
    let member = &text[..24 << 10];
    assert!(round_trip(member, options) < round_trip(member, lazy));
    let code = binary((128 << 10) + 1, 47);
    let chosen = encode_lz_member_with_options(&code, 0, options).unwrap();
    let parsed = encode_lz_member_with_options(&code, 0, shortest).unwrap();
    assert!(chosen == parsed, "{} bytes of binary", code.len());
    let lazily = [
        (&text[..2048], "text"),
        (&binary(128 << 10, 43)[..], "binary"),
    ];
    for (member, kind) in lazily {
        let chosen = encode_lz_member_with_options(member, 0, options).unwrap();
        let parsed = encode_lz_member_with_options(member, 0, lazy).unwrap();
        assert!(chosen == parsed, "{} bytes of {kind}", member.len());
    }
    // The choice is the member's, made by its length before its bytes.
    for (len, may) in [
        (2048, false),
        (2049, true),
        (4 << 20, true),
        ((4 << 20) + 1, false),
    ] {
        assert_eq!(options.may_parse_by_shortest_path(len), may, "{len}");
        assert!(!lazy.may_parse_by_shortest_path(len));
        assert!(!shortest.may_parse_by_shortest_path(len));
    }
}

/// A member coded against the members before it keeps the lazy parse: only
/// a member coded whole is handed to the shortest path.
#[test]
fn a_member_with_history_keeps_the_lazy_parse() {
    let (options, lazy, _) = level_three(128 << 10);
    let text = words(48 << 10, 47);
    let (first, second) = text.split_at(24 << 10);
    let mut chosen = Unpack50Encoder::with_options(options);
    let mut lazily = Unpack50Encoder::with_options(lazy);
    assert!(
        chosen.encode_member(first, 0).unwrap() != lazily.encode_member(first, 0).unwrap(),
        "the first member is coded whole"
    );
    assert!(chosen.encode_member(second, 0).unwrap() == lazily.encode_member(second, 0).unwrap());
    let history = encode_lz_member_with_history_and_options(second, first, 0, options).unwrap();
    let parsed = encode_lz_member_with_history_and_options(second, first, 0, lazy).unwrap();
    assert!(history == parsed);
}
