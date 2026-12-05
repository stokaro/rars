//! Behind encrypted headers the CRC32 and BLAKE2sp of an encrypted file are
//! written plain, as RAR 7.23 writes them with `-hp`: the encrypted headers
//! already hide them. With readable headers they are MACs keyed by the
//! password, as with `-p` (stokaro/arcforge#505). A fragment that a later
//! volume continues carries the CRC32 of its packed bytes, never keyed, as
//! RAR writes it either way.

#![cfg(all(feature = "write", feature = "encryption"))]

use crate::data::noise;
use crate::scratch;

use rars::rar50::Archive;
use rars::{ArchiveReader, ArchiveVersion, Builder, WriterResources};

const PASSWORD: &[u8] = b"secret";

fn members() -> [(&'static [u8], Vec<u8>); 2] {
    [
        (b"a.bin", noise(505, 40_000)),
        (
            b"b.txt",
            b"plain text, packed again and again\n".repeat(200),
        ),
    ]
}

#[derive(Clone, Copy, Debug)]
struct Case {
    version: ArchiveVersion,
    header_encryption: bool,
    blake2sp: bool,
    solid: bool,
    store: bool,
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for version in [ArchiveVersion::Rar50, ArchiveVersion::Rar70] {
        for header_encryption in [true, false] {
            for (blake2sp, solid, store) in [
                (false, false, false),
                (true, false, false),
                (true, true, false),
                (false, false, true),
            ] {
                cases.push(Case {
                    version,
                    header_encryption,
                    blake2sp,
                    solid,
                    store,
                });
            }
        }
    }
    cases
}

impl Case {
    fn builder(self, password: Option<&[u8]>) -> Builder {
        let mut builder = Builder::new(self.version)
            .store(self.store)
            .solid(self.solid)
            .blake2sp(self.blake2sp)
            .password(password.map(<[u8]>::to_vec))
            .header_encryption(password.is_some() && self.header_encryption);
        for (name, data) in members() {
            builder
                .add_bytes(name.to_vec(), data, None, Some(0o644))
                .unwrap();
        }
        builder
    }
}

/// The plain BLAKE2sp of each member, from an archive without a password,
/// when the case keeps hashes.
fn plain_hashes(case: Case) -> Vec<Vec<u8>> {
    if !case.blake2sp {
        return Vec::new();
    }
    let bytes = case.builder(None).to_bytes().unwrap();
    let archive = Archive::parse_owned_with_password(bytes, None).unwrap();
    archive
        .files()
        .map(|file| file.hash.as_ref().unwrap().data.clone())
        .collect()
}

/// Checks every file header of one archive or volume, and returns how many
/// headers ended a member.
fn check_headers(case: Case, bytes: &[u8], hashes: &[Vec<u8>]) -> usize {
    let archive = Archive::parse_with_password(bytes, Some(PASSWORD)).unwrap();
    let mut ended = 0;
    for file in archive.files() {
        assert!(file.encrypted, "{case:?}");
        let flags = file.encryption.as_ref().unwrap().flags;
        let keyed = flags & 0x0002 != 0;
        if file.is_split_after() {
            assert!(!keyed, "{case:?}: a continued fragment is never keyed");
            continue;
        }
        ended += 1;
        assert_eq!(keyed, !case.header_encryption, "{case:?}: {:?}", file.name);
        let index = members()
            .iter()
            .position(|(name, _)| file.name == *name)
            .unwrap();
        let data = &members()[index].1;
        if let Some(crc32) = file.data_crc32 {
            assert_eq!(
                crc32 == rars::crc32::crc32(data),
                case.header_encryption,
                "{case:?}: the CRC32 of {:?}",
                file.name
            );
        }
        if case.blake2sp {
            let hash = &file.hash.as_ref().unwrap().data;
            assert_eq!(
                hash == &hashes[index],
                case.header_encryption,
                "{case:?}: the BLAKE2sp of {:?}",
                file.name
            );
        }
    }
    ended
}

fn read_back(case: Case, bytes: Vec<u8>) {
    let archive = ArchiveReader::read_owned_with_options(
        bytes,
        rars::ArchiveReadOptions::with_password(PASSWORD),
    )
    .unwrap();
    for (name, data) in members() {
        assert_eq!(
            archive.read_member(name, Some(PASSWORD)).unwrap().unwrap(),
            data,
            "{case:?}"
        );
    }
}

#[test]
fn spooled_archives_key_their_checksums_only_with_readable_headers() {
    for case in cases() {
        let hashes = plain_hashes(case);
        let bytes = case.builder(Some(PASSWORD)).to_bytes().unwrap();
        assert_eq!(check_headers(case, &bytes, &hashes), 2, "{case:?}");
        read_back(case, bytes);
    }
}

/// A file output lets the writer pack members straight into it.
#[test]
fn archives_written_into_a_file_key_their_checksums_only_with_readable_headers() {
    let scratch = scratch::case("encrypted-checksums-file");
    let resources = WriterResources::default().with_temp_dir(&*scratch);
    for case in cases() {
        let hashes = plain_hashes(case);
        let path = scratch.join("out.rar");
        let mut file = std::fs::File::create_new(&path).unwrap();
        case.builder(Some(PASSWORD))
            .write_to_file(&mut file, &resources, None)
            .unwrap();
        drop(file);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(check_headers(case, &bytes, &hashes), 2, "{case:?}");
        read_back(case, bytes);
    }
}

#[test]
fn volume_sets_key_their_last_fragments_only_with_readable_headers() {
    for case in cases() {
        let hashes = plain_hashes(case);
        let volumes = case
            .builder(Some(PASSWORD))
            .volume_size(Some(16 * 1024))
            .build_volumes(None)
            .unwrap();
        assert!(volumes.len() > 1, "{case:?}");
        let ended: usize = volumes
            .iter()
            .map(|volume| check_headers(case, volume, &hashes))
            .sum();
        assert_eq!(ended, 2, "{case:?}");
    }
}
