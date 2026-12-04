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

/// Upstream's rar-like level 5 kept the settings of rars's own, so only
/// levels 3 and 4 differ.
#[test]
fn the_tunings_differ_at_levels_three_and_four() {
    for level in [0, 1, 2, 5] {
        assert_eq!(
            write(ArchiveVersion::Rar50, level, CompressionTuning::RarLike),
            write(ArchiveVersion::Rar50, level, CompressionTuning::Rars),
            "level {level}"
        );
    }
    for level in 3..=4 {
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
/// writes exactly what it wrote then.
#[test]
fn the_rars_ladder_writes_what_it_wrote_before_the_move_to_upstream() {
    let expected: Expected = &[
        (
            ArchiveVersion::Rar50,
            3,
            false,
            133195,
            "02e09ba8318d6d732ab1a7cbc0a60907a47bfd18e39312a29abb4fba8a3906b9",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            false,
            132549,
            "88532deb2e9eb30b70f4922357d09b9ed9d4ca2cae9294f69ea6c90d2bf35295",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            false,
            132437,
            "29d8ae9e5db503ca9a5d32145df148591424c6e635273e3aa53a841e67b81d9a",
        ),
        (
            ArchiveVersion::Rar50,
            3,
            true,
            133122,
            "5936850a87e6828f02e3074a3bd73469b19cdf13c3fd25a6331d9c299b53d313",
        ),
        (
            ArchiveVersion::Rar50,
            4,
            true,
            132476,
            "f70b55c6b046697f8927c30243e0bfe357c7c4fd228da8f952cf2420d3ce5276",
        ),
        (
            ArchiveVersion::Rar50,
            5,
            true,
            132364,
            "65dffed51534cbf2d1aa75c8c3ad5f7d5bbc8c290e7660fe67b4b8942ab33b3b",
        ),
        (
            ArchiveVersion::Rar70,
            3,
            false,
            133195,
            "02e09ba8318d6d732ab1a7cbc0a60907a47bfd18e39312a29abb4fba8a3906b9",
        ),
        (
            ArchiveVersion::Rar70,
            5,
            true,
            132364,
            "65dffed51534cbf2d1aa75c8c3ad5f7d5bbc8c290e7660fe67b4b8942ab33b3b",
        ),
    ];
    check_ladder(CompressionTuning::Rars, expected);
}
