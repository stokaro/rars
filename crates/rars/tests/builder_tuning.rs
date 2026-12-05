#![cfg(feature = "write")]

use rars::{ArchiveReader, ArchiveVersion, Builder, CompressionTuning};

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
            "be726e3d6c743152272658527963d081fa15f856e4664c0e67ebd857130e1331",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            false,
            132549,
            "99bcf415c8f3b6bc99fbc8d2510dc7672f9c42a266dff8ca688365b475d99ab0",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            false,
            132437,
            "07a7f4d48a1d10e7e64a31a2d10be37bba2daf39254a30a8f57e50fa48fb46df",
        ),
        (
            ArchiveVersion::Rar50,
            3,
            true,
            133122,
            "1738002dc4b6dec43fc3a4eb2ea82e4056a2f3461710fcd37ba942e5f91d07f0",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            true,
            132476,
            "3eb15170bc6bde26908809f4cd1d793ee807b1fbd6cdebaa4a7903d0202b7e4c",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            true,
            132364,
            "b0fe2847c0ac8c216359347205c76ed9e76a0f2becbbd8727037cda5454a280a",
        ),
        (
            ArchiveVersion::Rar70,
            3,
            false,
            133195,
            "be726e3d6c743152272658527963d081fa15f856e4664c0e67ebd857130e1331",
        ),
        (
            ArchiveVersion::Rar70,
            5,
            true,
            132364,
            "b0fe2847c0ac8c216359347205c76ed9e76a0f2becbbd8727037cda5454a280a",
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
/// level 4's and 5's when 4 took it with more candidates and 5 a deeper tree
/// search, which keeps each level smaller than the one below. Level 3 moved
/// by a few bytes when the long chains' heads came to follow the
/// dictionary, since these members' dictionaries are under 2 MiB, and level
/// 4 when it went back to the shortest-path parse with a deeper search.
#[test]
fn the_rar_like_levels_write_what_they_wrote_before_the_move_to_upstream() {
    let expected: Expected = &[
        (
            ArchiveVersion::Rar50,
            3,
            false,
            144687,
            "510b3a8e5f73edb4ebee7d013fdae1c078c2ed6f30ae0854db80d29455368a52",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            false,
            137553,
            "c6cbdc06d55845c0911e3ace7981640b6c5a374892575a261f417603ebf12135",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            false,
            135303,
            "e76c307e88d3fbbcde15ae0f60db3f9f69b2aec36512e6c8e33169beb0f38359",
        ),
        (
            ArchiveVersion::Rar50,
            3,
            true,
            144606,
            "fbed4cf42b4ebba939df2a9dc13fcc387d6e5c4b69c9a63231bffde79bd62849",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            true,
            137480,
            "301302a43b3f6a85b644b9f0d419d6caf65a14637ce0650068176b129c203332",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            true,
            135230,
            "d3957a461f65bd56a849b30b6d6ea2fdf7d499bf22a67d87aac90cb62eff4c29",
        ),
    ];
    check_ladder(CompressionTuning::RarLike, expected);
}

/// A mebibyte of words drawn evenly from a vocabulary of 25, as in the word
/// text of ArcForge #403's bench. Its longest matches lie deep in the trees
/// and chains of a four-byte hash.
fn word_text() -> Vec<u8> {
    word_text_from(0x2545_f491_4f6c_dd1d)
}

fn word_text_from(seed: u64) -> Vec<u8> {
    const WORDS: [&[u8]; 25] = [
        b"archive",
        b"member",
        b"header",
        b"volume",
        b"window",
        b"filter",
        b"table",
        b"solid",
        b"length",
        b"offset",
        b"repair",
        b"stream",
        b"parity",
        b"block",
        b"dictionary",
        b"and",
        b"the",
        b"of",
        b"a",
        b"is",
        b"in",
        b"for",
        b"to",
        b"with",
        b"from",
    ];
    let mut state = seed;
    let mut text = Vec::with_capacity(1 << 20);
    let mut on_line = 0;
    while text.len() < 1 << 20 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        text.extend_from_slice(WORDS[(state % WORDS.len() as u64) as usize]);
        on_line += 1;
        text.push(if on_line % 13 == 0 { b'\n' } else { b' ' });
    }
    text.truncate(1 << 20);
    text
}

/// Each rar-like level from 3 up packs no larger than the level below it:
/// [`ladder_members`] solid or not, and [`word_text`], where level 4 once
/// packed larger than level 3 (ArcForge #403).
#[test]
fn the_rar_like_levels_pack_smaller_as_they_go_up() {
    for solid in [false, true] {
        let sizes: Vec<usize> = (3..=5)
            .map(|level| {
                ladder_archive(
                    ArchiveVersion::Rar50,
                    level,
                    solid,
                    CompressionTuning::RarLike,
                )
                .len()
            })
            .collect();
        assert!(
            sizes.windows(2).all(|pair| pair[1] <= pair[0]),
            "solid {solid}: levels 3 to 5 wrote {sizes:?}"
        );
    }
    let text = word_text();
    let sizes: Vec<usize> = (3..=5)
        .map(|level| {
            let mut builder = Builder::new(ArchiveVersion::Rar50)
                .compression_level(Some(level))
                .compression_tuning(CompressionTuning::RarLike);
            builder
                .add_bytes(b"words.txt".to_vec(), text.clone(), None, None)
                .unwrap();
            builder.to_bytes().unwrap().len()
        })
        .collect();
    assert!(
        sizes.windows(2).all(|pair| pair[1] <= pair[0]),
        "word text: levels 3 to 5 wrote {sizes:?}"
    );
}

fn level_5_archive(data: Vec<u8>) -> usize {
    let mut builder = Builder::new(ArchiveVersion::Rar50)
        .compression_level(Some(5))
        .compression_tuning(CompressionTuning::RarLike);
    builder
        .add_bytes(b"member.bin".to_vec(), data, None, None)
        .unwrap();
    builder.to_bytes().unwrap().len()
}

/// The rar-like level 5 reaches a repeat more than 4 MiB back, as RAR's
/// default window does: its dictionary is 8 MiB.
#[test]
fn the_rar_like_level_5_finds_a_repeat_past_4_mib() {
    let text = word_text_from(1)[..256 * 1024].to_vec();
    let other = word_text_from(2)[..256 * 1024].to_vec();
    // Four mebibytes that pack to almost nothing between the two copies.
    let filler: Vec<u8> = (0..4usize << 20).map(|i| (i % 251) as u8).collect();
    let layout = |last: &[u8]| {
        let mut data = text.clone();
        data.extend_from_slice(&filler);
        data.extend_from_slice(last);
        data
    };
    let alone = level_5_archive(text.clone());
    let repeated = level_5_archive(layout(&text));
    let fresh = level_5_archive(layout(&other));
    assert!(
        repeated + alone / 2 < fresh,
        "the repeat packed to {repeated} bytes, fresh text to {fresh}, the text alone to {alone}"
    );
}
