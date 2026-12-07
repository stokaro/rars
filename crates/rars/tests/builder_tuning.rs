#![cfg(feature = "write")]

use rars::{ArchiveReader, ArchiveVersion, Builder, CompressionTuning, ErrorKind, Rar50Settings};

fn sample() -> Vec<u8> {
    let mut x = 0x1234_5678u32;
    let words: [&[u8]; 6] = [
        b"alpha ", b"beta ", b"gamma ", b"delta ", b"rar ", b"tuning ",
    ];
    let mut data = Vec::new();
    while data.len() < 256 * 1024 {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        data.extend_from_slice(words[(x >> 16) as usize % words.len()]);
    }
    data
}

fn write(format: ArchiveVersion, level: u8, tuning: CompressionTuning) -> Vec<u8> {
    let mut builder = Builder::new(format)
        .compression_level(Some(level))
        .compression_tuning(tuning);
    builder
        .add_bytes(b"sample.txt".to_vec(), sample(), None, None)
        .unwrap();
    builder.to_bytes().unwrap()
}

#[test]
fn archives_read_back_at_every_level_in_both_tunings() {
    for tuning in [CompressionTuning::RarLike, CompressionTuning::Rars] {
        for format in [ArchiveVersion::Rar50, ArchiveVersion::Rar70] {
            for level in 0..=5 {
                let bytes = write(format, level, tuning);
                let archive = ArchiveReader::read_owned(bytes).unwrap();
                let data = archive.read_member(b"sample.txt", None).unwrap().unwrap();
                assert_eq!(data, sample(), "{tuning:?} {format:?} level {level}");
            }
        }
    }
}

#[test]
fn the_tunings_differ_only_above_level_two() {
    for level in 0..=2 {
        assert_eq!(
            write(ArchiveVersion::Rar50, level, CompressionTuning::RarLike),
            write(ArchiveVersion::Rar50, level, CompressionTuning::Rars),
            "level {level}"
        );
    }
    for level in 3..=5 {
        assert_ne!(
            write(ArchiveVersion::Rar50, level, CompressionTuning::RarLike),
            write(ArchiveVersion::Rar50, level, CompressionTuning::Rars),
            "level {level}"
        );
    }
    assert_eq!(
        write(ArchiveVersion::Rar50, 3, CompressionTuning::default()),
        write(ArchiveVersion::Rar50, 3, CompressionTuning::RarLike)
    );
}

#[test]
fn older_formats_ignore_the_tuning() {
    for level in [1, 3, 5] {
        assert_eq!(
            write(ArchiveVersion::Rar29, level, CompressionTuning::RarLike),
            write(ArchiveVersion::Rar29, level, CompressionTuning::Rars),
            "level {level}"
        );
    }
}

/// The members of the ladder check below: text, x86-like code that the
/// filter search gives an E8 filter, noise that is stored, and small files.
fn ladder_members() -> Vec<(&'static [u8], Vec<u8>)> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let words: [&[u8]; 12] = [
        b"archive ",
        b"member ",
        b"window ",
        b"ladder ",
        b"level ",
        b"match ",
        b"literal ",
        b"distance ",
        b"filter ",
        b"solid ",
        b"stream ",
        b"header\n",
    ];
    let mut text = Vec::new();
    while text.len() < 384 * 1024 {
        text.extend_from_slice(words[(next() % words.len() as u64) as usize]);
    }
    // Calls and jumps among plain instructions, so x86 targets repeat once
    // the filter makes them absolute.
    let mut code = Vec::new();
    while code.len() < 192 * 1024 {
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
    let noise: Vec<u8> = (0..64 * 1024).map(|_| next() as u8).collect();
    let mut members: Vec<(&'static [u8], Vec<u8>)> = vec![
        (b"text/words.txt", text),
        (b"bin/code.bin", code),
        (b"bin/noise.bin", noise),
    ];
    let small: [&'static [u8]; 4] = [
        b"small/a.txt",
        b"small/b.txt",
        b"small/c.txt",
        b"small/d.txt",
    ];
    for (index, name) in small.into_iter().enumerate() {
        let line = format!("small file {index}: the same short line again\n");
        members.push((name, line.repeat(40 + index * 13).into_bytes()));
    }
    members
}

fn ladder_archive(
    format: ArchiveVersion,
    level: u8,
    solid: bool,
    tuning: CompressionTuning,
) -> Vec<u8> {
    let mut builder = Builder::new(format)
        .compression_level(Some(level))
        .compression_tuning(tuning)
        .solid(solid);
    for (name, data) in ladder_members() {
        builder.add_bytes(name.to_vec(), data, None, None).unwrap();
    }
    builder.to_bytes().unwrap()
}

/// Each archive's format, level, solid mode, size and BLAKE2s.
type Expected = &'static [(ArchiveVersion, u8, bool, usize, &'static str)];

/// Write [`ladder_members`] in `tuning` as each row says and compare the
/// archives with the row's size and BLAKE2s; on a difference, list them all.
///
/// Every archive's producer record names this crate's version, so a new
/// version changes every BLAKE2s and no size.
fn check_ladder(tuning: CompressionTuning, expected: Expected) {
    let found: Vec<_> = expected
        .iter()
        .map(|&(format, level, solid, ..)| {
            let bytes = ladder_archive(format, level, solid, tuning);
            let hash = blake2s_simd::blake2s(&bytes).to_hex().to_string();
            (format, level, solid, bytes.len(), hash)
        })
        .collect();
    let matches = found
        .iter()
        .zip(expected)
        .all(|(found, expected)| found.3 == expected.3 && found.4 == expected.4);
    let report: Vec<String> = found
        .iter()
        .map(|(format, level, solid, len, hash)| {
            format!("(ArchiveVersion::{format:?}, {level}, {solid}, {len}, \"{hash}\"),")
        })
        .collect();
    assert!(matches, "{tuning:?} wrote:\n{}", report.join("\n"));
}

/// `rars`'s own ladder, which upstream dropped for its rar-like levels, is
/// kept as `CompressionTuning::Rars`. These are the sizes and BLAKE2s of the
/// archives ArcForge's copy wrote with it before it moved to upstream
/// `52490c6c` (the copy at ArcForge commit `b05f4eb`), so the ladder still
/// writes exactly what it wrote then. The BLAKE2s changed once since, when
/// the main and end headers took the skip-if-unknown flag RAR gives them;
/// the sizes and every other byte did not.
#[test]
fn the_rars_ladder_writes_what_it_wrote_before_the_move_to_upstream() {
    let expected: Expected = &[
        (
            ArchiveVersion::Rar50,
            3,
            false,
            133195,
            "2b7db541b90edd9a706d87affcaf34344630024c1464333420f80a0c559156e7",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            false,
            132549,
            "04a532f36cf9fb21ab97ad95fd00fb34c7446cbf4cae3e4c6cb8de9e7fac9116",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            false,
            132437,
            "eaea65762536a681cfd79b6333c40b42dccb13d96999671b56b707cefac099ea",
        ),
        (
            ArchiveVersion::Rar50,
            3,
            true,
            133122,
            "16325ce942166d41280c4fc6b57a3542e35cd174a78191be5ca86ba8fc9b9d2d",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            true,
            132476,
            "90d3c3910e6ba346e8f640286059ddbcd31d9b0a15489b20af63649450fa098b",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            true,
            132364,
            "240a789eaac79d8a2ea87572b543c54ad1506d051e33ce62d47e48c91d3bcdb8",
        ),
        (
            ArchiveVersion::Rar70,
            3,
            false,
            133195,
            "2b7db541b90edd9a706d87affcaf34344630024c1464333420f80a0c559156e7",
        ),
        (
            ArchiveVersion::Rar70,
            5,
            true,
            132364,
            "240a789eaac79d8a2ea87572b543c54ad1506d051e33ce62d47e48c91d3bcdb8",
        ),
    ];
    check_ladder(CompressionTuning::Rars, expected);
}

/// The rar-like levels 3 to 5 search with the settings ArcForge measured
/// against RAR 7.23 (#403), on upstream's ladder. These are the sizes and
/// BLAKE2s of the archives the copy at ArcForge commit `b05f4eb` wrote with
/// them, before it moved to upstream `52490c6c`. The BLAKE2s changed once
/// since, when the main and end headers took the skip-if-unknown flag RAR
/// gives them; the sizes and every other byte did not. Level 3's rows
/// changed again when it took the lazy parse over twelve-byte chains, and
/// its archives are 3% smaller, and moved by a few bytes when the long
/// chains' heads came to follow the dictionary, since these members'
/// dictionaries are under 2 MiB. Its archive of members coded apart is back
/// to what it wrote: every member it codes is text or x86-like code of few
/// byte values, from 2 KiB to 4 MiB long, which level 3 parses by shortest
/// path again. Its solid archive keeps the lazy parse. Level 4 still writes
/// what it wrote. Level 5's archives are 1.9% smaller since it took fourteen
/// candidates and one pass priced against a quick parse's tables.
#[test]
fn the_rar_like_levels_write_what_they_wrote_before_the_move_to_upstream() {
    let expected: Expected = &[
        (
            ArchiveVersion::Rar50,
            3,
            false,
            149361,
            "41a984b5254213ab9bdba3374cdc81cb92a3991e7a73fbe28e3d0262e6be0b89",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            false,
            142506,
            "ee47f7bd501ec737e8a13891ef8981f25e13560b3fc3b54eac73c1b764dda37d",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            false,
            137346,
            "89cb14f8432cf05d3889a83503ac630dd0edb0b63d6b61d877db5e8f753be782",
        ),
        (
            ArchiveVersion::Rar50,
            3,
            true,
            144606,
            "f1a395e1bdd2621b517db70f7f0704ab2e0d2c54c1dabb92daae3ba3ec277e08",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            true,
            142433,
            "18771b20accd126e495c5c6ff64cc60c17569ceb54f263c70668198569b1abb1",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            true,
            137273,
            "321de7cb23c95887f334afb227e25ba3713de0833e200a328527276d5d06dd25",
        ),
    ];
    check_ladder(CompressionTuning::RarLike, expected);
}

fn settings_archive(format: ArchiveVersion, solid: bool, settings: Rar50Settings) -> Vec<u8> {
    let mut builder = Builder::new(format).rar50_settings(settings).solid(solid);
    for (name, data) in ladder_members() {
        builder.add_bytes(name.to_vec(), data, None, None).unwrap();
    }
    builder.to_bytes().unwrap()
}

/// The kept ladder's level 5 set knob by knob, from level 1's settings.
fn kept_level_5() -> Rar50Settings {
    Rar50Settings::for_level(1)
        .unwrap()
        .with_method(5)
        .with_max_dictionary_size(16 << 20)
        .with_filter_search(true)
        .with_match_candidates(128)
        .with_greedy(false)
        .with_lazy_matching(true)
        .with_lazy_lookahead(2)
        .with_shortest_path(true)
        .with_nice_match_length(512)
        .with_parse_passes(5)
        .with_seeded_pricing(false)
        .with_tree_impatience(0)
        .with_long_chains(false)
        .with_whole_member_shortest_path(None)
        .with_side_by_side(false)
        .with_side_by_side_runs(false)
}

/// A caller that takes a level's settings and changes nothing writes what
/// the level writes, and one that sets every knob of a level writes what
/// the level writes too, so a level kept outside rars stays byte for byte
/// the same when it moves there.
#[test]
fn the_settings_of_a_level_write_what_the_level_writes() {
    for (format, levels) in [
        (ArchiveVersion::Rar50, [1, 2, 3, 4, 5].as_slice()),
        (ArchiveVersion::Rar70, [1, 5].as_slice()),
    ] {
        for &level in levels {
            for solid in [false, true] {
                let settings = Rar50Settings::for_level(level).unwrap();
                assert_eq!(
                    settings_archive(format, solid, settings),
                    ladder_archive(format, level, solid, CompressionTuning::RarLike),
                    "{format:?} level {level} solid {solid}"
                );
            }
        }
    }
    for solid in [false, true] {
        assert_eq!(
            settings_archive(ArchiveVersion::Rar50, solid, kept_level_5()),
            ladder_archive(ArchiveVersion::Rar50, 5, solid, CompressionTuning::Rars),
            "kept ladder level 5 solid {solid}"
        );
    }
}

#[test]
fn settings_replace_the_level_and_tuning() {
    let settings = Rar50Settings::for_level(3).unwrap();
    let write = |builder: Builder| {
        let mut builder = builder.rar50_settings(settings);
        builder
            .add_bytes(b"sample.txt".to_vec(), sample(), None, None)
            .unwrap();
        builder.to_bytes().unwrap()
    };
    let plain = write(Builder::new(ArchiveVersion::Rar50));
    for level in 1..=5 {
        for tuning in [CompressionTuning::RarLike, CompressionTuning::Rars] {
            let other = Builder::new(ArchiveVersion::Rar50)
                .compression_level(Some(level))
                .compression_tuning(tuning);
            assert_eq!(write(other), plain, "level {level} {tuning:?}");
        }
    }
}

#[test]
fn storing_still_stores_with_settings() {
    let settings = Rar50Settings::for_level(5).unwrap();
    let stored = write(ArchiveVersion::Rar50, 0, CompressionTuning::RarLike);
    for builder in [
        Builder::new(ArchiveVersion::Rar50).store(true),
        Builder::new(ArchiveVersion::Rar50).compression_level(Some(0)),
    ] {
        let mut builder = builder.rar50_settings(settings);
        builder
            .add_bytes(b"sample.txt".to_vec(), sample(), None, None)
            .unwrap();
        assert_eq!(builder.to_bytes().unwrap(), stored);
    }
}

#[test]
fn members_record_the_method_the_settings_name() {
    for method in 1..=5 {
        let settings = Rar50Settings::for_level(2).unwrap().with_method(method);
        let mut builder = Builder::new(ArchiveVersion::Rar50).rar50_settings(settings);
        builder
            .add_bytes(b"sample.txt".to_vec(), sample(), None, None)
            .unwrap();
        let archive = ArchiveReader::read_owned(builder.to_bytes().unwrap()).unwrap();
        let file = archive.as_rar50().unwrap().files().next().unwrap();
        assert_eq!(file.decoded_compression_info().unwrap().method, method);
        assert_eq!(
            archive.read_member(b"sample.txt", None).unwrap().unwrap(),
            sample()
        );
    }
}

#[test]
fn a_changed_setting_changes_what_is_written() {
    let level = Rar50Settings::for_level(3).unwrap();
    let changed = level
        .with_shortest_path(false)
        .with_long_chains(false)
        .with_whole_member_shortest_path(None)
        .with_match_candidates(4);
    assert_ne!(
        settings_archive(ArchiveVersion::Rar50, false, changed),
        settings_archive(ArchiveVersion::Rar50, false, level)
    );
    let bytes = settings_archive(ArchiveVersion::Rar50, false, changed);
    let archive = ArchiveReader::read_owned(bytes).unwrap();
    for (name, data) in ladder_members() {
        assert_eq!(archive.read_member(name, None).unwrap().unwrap(), data);
    }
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
            .add_bytes(b"sample.txt".to_vec(), sample(), None, None)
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
    ] {
        assert_eq!(
            refused(ArchiveVersion::Rar50, settings),
            ErrorKind::InvalidArgument
        );
    }
    // RAR 5 declares at most 4 GiB; RAR 7 goes further.
    assert_eq!(
        refused(
            ArchiveVersion::Rar50,
            level.with_max_dictionary_size(8 << 30)
        ),
        ErrorKind::InvalidArgument
    );
}

/// Every knob has a setter: settings built from another level by setting
/// each one are the level's settings.
#[test]
fn every_setting_can_be_set() {
    for target in [Rar50Settings::for_level(5).unwrap(), kept_level_5()] {
        for level in 1..=4 {
            let base = Rar50Settings::for_level(level).unwrap();
            assert_ne!(base, target);
            let rebuilt = base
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
