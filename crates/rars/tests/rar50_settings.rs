#![cfg(feature = "write")]

use rars::{ArchiveReader, ArchiveVersion, Builder, ErrorKind, Rar50Settings};

/// Text, x86-like code that the filter search gives an E8 filter, noise
/// that is stored, and small files.
fn members() -> Vec<(&'static [u8], Vec<u8>)> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let words: [&[u8]; 8] = [
        b"archive ",
        b"member ",
        b"window ",
        b"level ",
        b"match ",
        b"filter ",
        b"solid ",
        b"header\n",
    ];
    let mut text = Vec::new();
    while text.len() < 192 * 1024 {
        text.extend_from_slice(words[(next() % words.len() as u64) as usize]);
    }
    let mut code = Vec::new();
    while code.len() < 96 * 1024 {
        match next() % 4 {
            0 => {
                code.push(0xe8);
                let target = (next() % 64) as i32 * 64 - code.len() as i32;
                code.extend_from_slice(&target.to_le_bytes());
            }
            1 => code.extend_from_slice(&[0x48, 0x89, 0xc7, 0x48, 0x83, 0xc4, 0x08]),
            2 => code.extend_from_slice(&[0x55, 0x48, 0x89, 0xe5]),
            _ => code.extend_from_slice(&[0x5d, 0xc3, 0x90, 0x90]),
        }
    }
    let noise: Vec<u8> = (0..32 * 1024).map(|_| next() as u8).collect();
    let small = b"a short line that repeats\n".repeat(60);
    vec![
        (b"text/words.txt", text),
        (b"bin/code.bin", code),
        (b"bin/noise.bin", noise),
        (b"small/a.txt", small),
    ]
}

fn write(builder: Builder, solid: bool) -> Vec<u8> {
    let mut builder = builder.solid(solid);
    for (name, data) in members() {
        builder.add_bytes(name.to_vec(), data, None, None).unwrap();
    }
    builder.to_bytes().unwrap()
}

fn with_settings(format: ArchiveVersion, solid: bool, settings: Rar50Settings) -> Vec<u8> {
    write(Builder::new(format).rar50_settings(settings), solid)
}

fn read_back(bytes: Vec<u8>) {
    let archive = ArchiveReader::read_owned(bytes).unwrap();
    for (name, data) in members() {
        assert_eq!(archive.read_member(name, None).unwrap().unwrap(), data);
    }
}

/// A caller that takes a level's settings and changes nothing writes what
/// the level writes.
#[test]
fn the_settings_of_a_level_write_what_the_level_writes() {
    for (format, levels) in [
        (ArchiveVersion::Rar50, [1, 2, 3, 4, 5].as_slice()),
        (ArchiveVersion::Rar70, [1, 5].as_slice()),
    ] {
        for &level in levels {
            for solid in [false, true] {
                let settings = Rar50Settings::for_level(level).unwrap();
                let by_level = Builder::new(format).compression_level(Some(level));
                assert!(
                    with_settings(format, solid, settings) == write(by_level, solid),
                    "{format:?} level {level} solid {solid}"
                );
            }
        }
    }
}

#[test]
fn settings_replace_the_level() {
    let settings = Rar50Settings::for_level(3).unwrap();
    let plain = with_settings(ArchiveVersion::Rar50, false, settings);
    for level in 1..=5 {
        let builder = Builder::new(ArchiveVersion::Rar50)
            .compression_level(Some(level))
            .rar50_settings(settings);
        assert!(write(builder, false) == plain, "level {level}");
    }
}

#[test]
fn storing_still_stores_with_settings() {
    let settings = Rar50Settings::for_level(5).unwrap();
    let stored = write(
        Builder::new(ArchiveVersion::Rar50).compression_level(Some(0)),
        false,
    );
    for builder in [
        Builder::new(ArchiveVersion::Rar50).store(true),
        Builder::new(ArchiveVersion::Rar50).compression_level(Some(0)),
    ] {
        assert!(write(builder.rar50_settings(settings), false) == stored);
    }
}

#[test]
fn members_record_the_method_the_settings_name() {
    for method in 1..=5 {
        let settings = Rar50Settings::for_level(2).unwrap().with_method(method);
        let bytes = with_settings(ArchiveVersion::Rar50, false, settings);
        let archive = ArchiveReader::read(&bytes).unwrap();
        for file in archive.as_rar50().unwrap().files() {
            let info = file.decoded_compression_info().unwrap();
            if !file.is_directory() && info.method != 0 {
                assert_eq!(info.method, method);
            }
        }
        read_back(bytes);
    }
}

#[test]
fn a_changed_setting_changes_what_is_written() {
    let level = Rar50Settings::for_level(3).unwrap();
    let changed = level
        .with_shortest_path(false)
        .with_lazy_lookahead(1)
        .with_match_candidates(4);
    let bytes = with_settings(ArchiveVersion::Rar50, false, changed);
    assert!(bytes != with_settings(ArchiveVersion::Rar50, false, level));
    read_back(bytes);
}

#[test]
fn settings_are_refused_where_they_cannot_apply() {
    for level in [0, 6] {
        assert!(Rar50Settings::for_level(level).is_err());
    }
    let level = Rar50Settings::for_level(3).unwrap();
    let refused = |format: ArchiveVersion, settings: Rar50Settings| {
        let mut builder = Builder::new(format).rar50_settings(settings);
        builder
            .add_bytes(b"a.txt".to_vec(), b"some text".repeat(100), None, None)
            .unwrap();
        builder.to_bytes().unwrap_err().kind()
    };
    assert_eq!(
        refused(ArchiveVersion::Rar29, level),
        ErrorKind::InvalidArgument
    );
    for settings in [
        level.with_method(0),
        level.with_method(6),
        level.with_max_dictionary_size(64 << 10),
        level.with_max_dictionary_size(3 << 20),
        // RAR 5 declares at most 4 GiB.
        level.with_max_dictionary_size(8 << 30),
    ] {
        assert_eq!(
            refused(ArchiveVersion::Rar50, settings),
            ErrorKind::InvalidArgument
        );
    }
}

/// Every knob has a setter: settings built from another level by setting
/// each one are that level's settings.
#[test]
fn every_setting_can_be_set() {
    for target in 1..=5 {
        let target = Rar50Settings::for_level(target).unwrap();
        for level in 1..=5 {
            let rebuilt = Rar50Settings::for_level(level)
                .unwrap()
                .with_method(target.method())
                .with_max_dictionary_size(target.max_dictionary_size())
                .with_filter_search(target.filter_search())
                .with_match_candidates(target.match_candidates())
                .with_greedy(target.greedy())
                .with_lazy_matching(target.lazy_matching())
                .with_lazy_lookahead(target.lazy_lookahead())
                .with_shortest_path(target.shortest_path())
                .with_nice_match_length(target.nice_match_length())
                .with_parse_passes(target.parse_passes())
                .with_seeded_pricing(target.seeded_pricing())
                .with_tree_impatience(target.tree_impatience())
                .with_long_chains(target.long_chains())
                .with_whole_member_shortest_path(target.whole_member_shortest_path())
                .with_side_by_side(target.side_by_side())
                .with_side_by_side_runs(target.side_by_side_runs());
            assert_eq!(rebuilt, target, "from level {level}");
        }
    }
}

/// A lazy parse over long chains: what no level does, read back.
#[test]
fn a_lazy_parse_over_long_chains_reads_back() {
    let lazy = Rar50Settings::for_level(2)
        .unwrap()
        .with_method(3)
        .with_max_dictionary_size(4 << 20)
        .with_lazy_lookahead(1)
        .with_nice_match_length(128);
    let long = lazy.with_long_chains(true);
    assert!(long.long_chains() && !lazy.long_chains());
    for solid in [false, true] {
        let bytes = with_settings(ArchiveVersion::Rar50, solid, long);
        assert!(bytes != with_settings(ArchiveVersion::Rar50, solid, lazy));
        read_back(bytes);
    }
    // Most members from 2 KiB to 4 MiB by shortest path instead.
    let whole = long.with_whole_member_shortest_path(Some((32, 2)));
    assert_eq!(whole.whole_member_shortest_path(), Some((32, 2)));
    for solid in [false, true] {
        read_back(with_settings(ArchiveVersion::Rar50, solid, whole));
    }
}

/// Searching side by side changes no byte, at any thread count.
#[test]
fn searching_side_by_side_writes_the_same_archive() {
    let level = Rar50Settings::for_level(4).unwrap();
    let plain = with_settings(ArchiveVersion::Rar50, false, level);
    for settings in [
        level.with_side_by_side(true),
        level.with_side_by_side_runs(true),
    ] {
        assert!(settings.side_by_side() || settings.side_by_side_runs());
        assert!(with_settings(ArchiveVersion::Rar50, false, settings) == plain);
    }
}

/// One pricing pass against a quick parse, with an impatient search of
/// fourteen candidates: what no level does, read back.
#[test]
fn seeded_pricing_reads_back() {
    let flat = Rar50Settings::for_level(5)
        .unwrap()
        .with_match_candidates(14)
        .with_nice_match_length(128)
        .with_parse_passes(1)
        .with_tree_impatience(1);
    let seeded = flat.with_seeded_pricing(true);
    assert!(seeded.seeded_pricing() && !flat.seeded_pricing());
    for solid in [false, true] {
        let bytes = with_settings(ArchiveVersion::Rar50, solid, seeded);
        assert!(bytes != with_settings(ArchiveVersion::Rar50, solid, flat));
        read_back(bytes);
    }
}

/// The mechanisms this fork adds are knobs no level of the ladder turns
/// on, so the ladder writes what upstream's writes.
#[test]
fn no_level_turns_on_a_fork_knob() {
    for level in 1..=5 {
        let settings = Rar50Settings::for_level(level).unwrap();
        assert!(!settings.long_chains(), "level {level}");
        assert_eq!(settings.whole_member_shortest_path(), None, "level {level}");
        assert!(!settings.side_by_side(), "level {level}");
        assert!(!settings.side_by_side_runs(), "level {level}");
        assert!(!settings.seeded_pricing(), "level {level}");
        assert_eq!(settings.screening(), None, "level {level}");
    }
}
