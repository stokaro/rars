//! Recovery volumes (`.rev` files) of a volume set: writing RAR 5 ones, and
//! checking a RAR 3 or RAR 5 set against its recovery volumes and rebuilding
//! the volumes that are missing or damaged.
//!
//! [`crate::rar50::repair_rev5_volumes_to`] and
//! [`crate::rar15_40::repair_rev3_volumes_to`] take every volume as bytes in
//! memory. The functions here read the volumes through a [`VolumeReader`] and
//! work through them one stripe of bytes at a time, so a set of any size is
//! protected or rebuilt with memory for one stripe of each recovery row, and
//! each output is written in order as it is made. A check writes nothing. A
//! rebuild checks every volume it makes against what the set records before
//! it returns, and fails if one does not match; the caller publishes the
//! outputs only after that.
//!
//! A RAR 5 recovery volume starts with `Rar!\x1aRev`, the CRC32 of its header
//! and the header's length. The header holds a version (1), the number of
//! data volumes, of recovery volumes and this volume's number among all of
//! them (the data volumes first), the CRC32 of its recovery data, and the
//! length and CRC32 of each data volume. The recovery data follows: one
//! Reed-Solomon row over GF(2^16) of the data volumes, each padded with zeros
//! to the length of the longest rounded up to an even number, with the
//! coefficients of the RAR 5 recovery record. RAR writes recovery volumes for
//! RAR 5 sets this way; `tests/volume_recovery.rs` compares what
//! [`write_rev5_volumes`] writes with the RAR 5 fixtures byte for byte.
//!
//! A RAR 3 recovery volume is a Reed-Solomon row over GF(2^8) of the data
//! volumes, one byte column at a time, followed in RAR 3.10 and later by a
//! 7-byte trailer: the number of data volumes less one, of recovery volumes
//! less one, the volume's place among them from 0, and a CRC32 of every byte
//! before the CRC32. Nothing here writes one: a RAR 3 set gets recovery
//! volumes from RAR.

use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::Arc;

use crate::crc32::Crc32;
use crate::detect::{find_archive_start, RAR15_SIGNATURE, SFX_SCAN_LIMIT};
use crate::error::{Error, Result};
use crate::rar15_40::{self, first_encrypted_header_offset, Block, EndHeader};
use crate::rar50::{Rev5DataVolume, Rev5VolumeMeta, REV5_SIGNATURE};
use crate::recovery::{rar3, rar5};
use crate::version::ArchiveFamily;

/// The trailer of a RAR 3.10 and later recovery volume.
const REV3_TRAILER: u64 = 7;
/// A RAR 3 set's codeword: data and recovery volumes together.
const REV3_MAX_VOLUMES: usize = 255;
/// A RAR 5 set's codeword: data and recovery volumes together, below the
/// size of GF(2^16).
const REV5_MAX_VOLUMES: usize = 65_535;
/// The longest RAR 5 recovery volume header rars reads.
const REV5_MAX_HEADER: usize = 0x10_0000;
/// The memory the stripes of one pass may take together.
const STRIPE_BUDGET: usize = 64 << 20;
const MIN_STRIPE: usize = 64 << 10;
const MAX_STRIPE: usize = 4 << 20;

/// Random access to the files of a set, by their place in it.
pub trait VolumeReader {
    /// Reads from volume `volume` at `offset` into `buf`, and returns how
    /// many bytes it read: 0 only at the volume's end.
    fn read_at(&mut self, volume: usize, offset: u64, buf: &mut [u8]) -> io::Result<usize>;
}

/// Where a recovery volume or a rebuilt volume is written. A rebuild reads
/// a rebuilt RAR 3 volume back to check it, and cuts it to its length.
pub trait RecoveryOutput: Read + Write + Seek {
    fn set_len(&mut self, len: u64) -> io::Result<()>;
}

impl RecoveryOutput for std::fs::File {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        std::fs::File::set_len(self, len)
    }
}

impl RecoveryOutput for io::Cursor<Vec<u8>> {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        let len = usize::try_from(len).map_err(io::Error::other)?;
        self.get_mut().resize(len, 0);
        Ok(())
    }
}

/// Progress and cancellation of a pass over a set. `report` gets the bytes
/// read so far and the bytes the pass reads in all; once `is_cancelled`
/// answers `true`, the pass stops with [`Error::Cancelled`].
pub trait RecoveryProgress {
    fn report(&self, _done: u64, _total: u64) {}
    fn is_cancelled(&self) -> bool {
        false
    }
}

impl RecoveryProgress for () {}

struct Meter<'a> {
    progress: &'a dyn RecoveryProgress,
    done: u64,
    total: u64,
}

impl<'a> Meter<'a> {
    fn new(progress: &'a dyn RecoveryProgress, total: u64) -> Result<Self> {
        let meter = Self {
            progress,
            done: 0,
            total,
        };
        meter.check()?;
        progress.report(0, total);
        Ok(meter)
    }

    fn check(&self) -> Result<()> {
        if self.progress.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    fn add(&mut self, bytes: u64) -> Result<()> {
        self.done = self.done.saturating_add(bytes).min(self.total);
        self.progress.report(self.done, self.total);
        self.check()
    }
}

/// Fills `buf` from `volume` at `offset`; short only at the volume's end.
fn read_full(
    reader: &mut dyn VolumeReader,
    volume: usize,
    offset: u64,
    buf: &mut [u8],
) -> Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let count = reader.read_at(volume, offset + filled as u64, &mut buf[filled..])?;
        if count == 0 {
            break;
        }
        filled += count;
    }
    Ok(filled)
}

/// Fills `buf` from `volume` at `offset`, which must hold that many bytes.
fn read_exact(
    reader: &mut dyn VolumeReader,
    volume: usize,
    offset: u64,
    buf: &mut [u8],
) -> Result<()> {
    if read_full(reader, volume, offset, buf)? == buf.len() {
        Ok(())
    } else {
        Err(Error::TooShort)
    }
}

/// The CRC32 of `len` bytes of `volume` from `offset`.
fn crc_of(
    reader: &mut dyn VolumeReader,
    volume: usize,
    offset: u64,
    len: u64,
    meter: &mut Meter<'_>,
) -> Result<u32> {
    let mut buffer = vec![0; usize::try_from(len).unwrap_or(usize::MAX).min(MAX_STRIPE)];
    let mut crc = Crc32::new();
    let mut done = 0;
    while done < len {
        let want = usize::try_from(len - done)
            .unwrap_or(usize::MAX)
            .min(buffer.len());
        read_exact(reader, volume, offset + done, &mut buffer[..want])?;
        crc.update(&buffer[..want]);
        done += want as u64;
        meter.add(want as u64)?;
    }
    Ok(crc.finish())
}

/// The stripe a pass uses with `rows` buffers of it besides the one it
/// reads into: even, as GF(2^16) works on words, and no longer than `len`
/// rounded up to an even number.
fn stripe_len(rows: usize, len: u64) -> usize {
    let budget = STRIPE_BUDGET / rows.saturating_add(1).max(1);
    let stripe = budget.clamp(MIN_STRIPE, MAX_STRIPE) & !1;
    let whole = usize::try_from(len.saturating_add(len & 1)).unwrap_or(usize::MAX);
    stripe.min(whole).max(2)
}

/// The kind of set a recovery volume belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum RecoveryFormat {
    /// RAR 3 recovery volumes, for RAR 2.9 to 4 sets.
    Rar3,
    /// RAR 5 recovery volumes, for RAR 5 and later sets.
    Rar5,
}

/// A recovery volume whose own checksum was found to match: what set it
/// belongs to, its place among the recovery volumes and where its recovery
/// data is. A damaged one is refused when it is read; leave it out.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct RecoveryVolume {
    pub format: RecoveryFormat,
    /// The data volumes of the set.
    pub data_count: usize,
    /// The recovery volumes of the set.
    pub recovery_count: usize,
    /// This volume's place among the recovery volumes, from 0.
    pub recovery_index: usize,
    /// The index the caller's [`VolumeReader`] reads this volume under.
    pub source: usize,
    /// The file's length.
    pub len: u64,
    /// Where its recovery data starts, and how long it is.
    pub payload_offset: u64,
    pub payload_len: u64,
    /// The CRC32 the volume records and matched: of its recovery data for
    /// RAR 5, of every byte before the CRC32 for a RAR 3.10 trailer, and
    /// `None` for a RAR 3.0 volume, which records none.
    pub crc32: Option<u32>,
    /// RAR 5: the length and CRC32 of each data volume. Empty for RAR 3,
    /// whose recovery volumes record neither.
    pub data_volumes: Vec<Rev5DataVolume>,
}

impl RecoveryVolume {
    /// Reads the recovery volume `source` of `len` bytes: a RAR 5 one by its
    /// signature, or a RAR 3 one that RAR 3.10 or later wrote, by its
    /// trailer. Its checksum is checked, which reads it whole; a volume that
    /// does not match is refused with [`Error::Crc32Mismatch`]. A RAR 3.0
    /// volume has neither a signature nor a trailer; read it with
    /// [`Self::old_style`].
    pub fn read(
        reader: &mut dyn VolumeReader,
        source: usize,
        len: u64,
        progress: &dyn RecoveryProgress,
    ) -> Result<Self> {
        let mut meter = Meter::new(progress, len)?;
        let mut prefix = [0u8; 16];
        let got = read_full(reader, source, 0, &mut prefix)?;
        if got >= REV5_SIGNATURE.len() && prefix.starts_with(REV5_SIGNATURE) {
            if got < prefix.len() {
                return Err(Error::TooShort);
            }
            let header_size =
                u32::from_le_bytes([prefix[12], prefix[13], prefix[14], prefix[15]]) as usize;
            if header_size <= 5 || header_size > REV5_MAX_HEADER {
                return Err(Error::InvalidHeader("RAR 5 REV header size is invalid"));
            }
            let mut head = vec![0; prefix.len() + header_size];
            if read_full(reader, source, 0, &mut head)? < head.len() {
                return Err(Error::TooShort);
            }
            let (meta, header_end) = Rev5VolumeMeta::parse_header(&head, len)?;
            let payload_offset = header_end as u64;
            let payload_len = len - payload_offset;
            meter.add(payload_offset)?;
            let actual = crc_of(reader, source, payload_offset, payload_len, &mut meter)?;
            if actual != meta.payload_crc32 {
                return Err(Error::Crc32Mismatch {
                    expected: meta.payload_crc32,
                    actual,
                });
            }
            let data_count = usize::from(meta.data_count);
            return Ok(Self {
                format: RecoveryFormat::Rar5,
                data_count,
                recovery_count: usize::from(meta.recovery_count),
                recovery_index: usize::from(meta.recovery_number) - data_count,
                source,
                len,
                payload_offset,
                payload_len,
                crc32: Some(meta.payload_crc32),
                data_volumes: meta.data_volumes,
            });
        }
        if len <= REV3_TRAILER {
            return Err(Error::TooShort);
        }
        let mut trailer = [0u8; REV3_TRAILER as usize];
        read_exact(reader, source, len - REV3_TRAILER, &mut trailer)?;
        let expected = u32::from_le_bytes([trailer[3], trailer[4], trailer[5], trailer[6]]);
        let actual = crc_of(reader, source, 0, len - 4, &mut meter)?;
        if actual != expected {
            return Err(Error::Crc32Mismatch { expected, actual });
        }
        Self::rev3(
            source,
            len,
            usize::from(trailer[0]) + 1,
            usize::from(trailer[1]) + 1,
            usize::from(trailer[2]),
            Some(expected),
        )
    }

    /// A recovery volume that RAR 3.0 wrote, which records nothing about
    /// itself: its name, `name_V_R_F.rev`, gives the number of data volumes
    /// `V`, of recovery volumes `R`, and its place `F` counting from 1, so
    /// `recovery_index` is `F - 1`. Nothing in it can show that it is
    /// damaged. A volume that [`Self::read`] accepts is refused, since its
    /// trailer or header would be taken for recovery data.
    pub fn old_style(
        reader: &mut dyn VolumeReader,
        source: usize,
        len: u64,
        numbers: (usize, usize, usize),
        progress: &dyn RecoveryProgress,
    ) -> Result<Self> {
        match Self::read(reader, source, len, progress) {
            Ok(_) => {
                return Err(Error::InvalidArgument(
                    "the recovery volume records its numbers; read it with RecoveryVolume::read",
                ))
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => {}
        }
        let (data_count, recovery_count, recovery_index) = numbers;
        Self::rev3(
            source,
            len,
            data_count,
            recovery_count,
            recovery_index,
            None,
        )
    }

    fn rev3(
        source: usize,
        len: u64,
        data_count: usize,
        recovery_count: usize,
        recovery_index: usize,
        crc32: Option<u32>,
    ) -> Result<Self> {
        let trailer = if crc32.is_some() { REV3_TRAILER } else { 0 };
        let volume = Self {
            format: RecoveryFormat::Rar3,
            data_count,
            recovery_count,
            recovery_index,
            source,
            len,
            payload_offset: 0,
            payload_len: len.saturating_sub(trailer),
            crc32,
            data_volumes: Vec::new(),
        };
        if volume.payload_len == 0 {
            return Err(Error::TooShort);
        }
        if !volume.numbers_valid() {
            return Err(invalid_numbers());
        }
        Ok(volume)
    }

    /// Whether the set has a data volume, this volume a place among the
    /// recovery volumes, and the whole set no more volumes than its code
    /// counts.
    fn numbers_valid(&self) -> bool {
        let most = match self.format {
            RecoveryFormat::Rar3 => REV3_MAX_VOLUMES,
            RecoveryFormat::Rar5 => REV5_MAX_VOLUMES,
        };
        self.data_count > 0
            && self.recovery_index < self.recovery_count
            && self
                .data_count
                .checked_add(self.recovery_count)
                .is_some_and(|volumes| volumes <= most)
    }

    fn same_set(&self, other: &Self) -> bool {
        self.format == other.format
            && self.data_count == other.data_count
            && self.recovery_count == other.recovery_count
            && self.payload_len == other.payload_len
            && self.crc32.is_some() == other.crc32.is_some()
            && self.data_volumes == other.data_volumes
    }
}

fn invalid_numbers() -> Error {
    Error::InvalidHeader("recovery volume numbers are invalid")
}

/// What a check found a data volume of a set to be.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum VolumeState {
    /// Given, and as the set records it.
    Intact,
    /// Not given.
    Missing,
    /// Given, but not as the set records it: its length, its CRC32, its end
    /// block or its headers differ.
    Damaged,
}

/// A set checked against its recovery volumes: the state of each data
/// volume, and the recovery volumes a rebuild can use.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct RecoverySet {
    pub format: RecoveryFormat,
    pub data_count: usize,
    pub recovery_count: usize,
    /// The state of each data volume, in order.
    pub data: Vec<VolumeState>,
    /// The length of each data volume as given, `None` for a missing one.
    pub data_lengths: Vec<Option<u64>>,
    /// The recovery volumes given, by their place among the recovery
    /// volumes.
    pub recovery: Vec<RecoveryVolume>,
    /// RAR 5: the length and CRC32 of each data volume.
    pub data_volumes: Vec<Rev5DataVolume>,
    /// The length of one recovery row.
    shard_len: u64,
    /// A RAR 3 set whose recovery volumes end in a trailer, and whose data
    /// volumes end in an end block recording their number and CRC32.
    trailers: bool,
}

impl RecoverySet {
    /// The data volumes a rebuild makes: the missing and the damaged ones.
    pub fn rebuilt(&self) -> Vec<usize> {
        self.data
            .iter()
            .enumerate()
            .filter(|(_, state)| **state != VolumeState::Intact)
            .map(|(index, _)| index)
            .collect()
    }

    /// Whether the recovery volumes given can rebuild every missing and
    /// damaged data volume: one recovery volume for each.
    pub fn can_rebuild(&self) -> bool {
        self.rebuilt().len() <= self.recovery.len()
    }

    /// How long the rebuilt volume `index` is at most: exactly its recorded
    /// length in a RAR 5 set, and in a RAR 3 set one recovery row and the
    /// end block's reserved bytes, from which the last volume is cut back.
    pub fn rebuilt_len(&self, index: usize) -> u64 {
        match self.format {
            RecoveryFormat::Rar5 => self
                .data_volumes
                .get(index)
                .map_or(0, |volume| volume.file_size),
            RecoveryFormat::Rar3 => self.shard_len + self.reserved(),
        }
    }

    fn reserved(&self) -> u64 {
        if self.trailers {
            REV3_TRAILER
        } else {
            0
        }
    }
}

/// Checks the data volumes of a set against its recovery volumes.
///
/// `recovery` are the recovery volumes given, as [`RecoveryVolume::read`]
/// or [`RecoveryVolume::old_style`] accepted them; they must belong to one
/// set and none may be given twice. `data` reads the data volumes, by their
/// place in the set, and `data_lengths` gives each one's length, `None` for
/// one that is missing.
///
/// A RAR 5 data volume is intact when its length and CRC32 are those its
/// recovery volumes record. A RAR 3 one is checked against its end block,
/// as versions after RAR 3.00 write it: the CRC32 of the bytes before the
/// block and its number in the set; in a set whose recovery volumes end in
/// a trailer, a volume without such a block is damaged. RAR 3.00 records
/// neither, so its volumes are checked only as far as their headers. A RAR 3
/// set with encrypted headers is refused: its volumes cannot be checked
/// without the password.
pub fn check_recovery_set(
    mut recovery: Vec<RecoveryVolume>,
    data: &mut dyn VolumeReader,
    data_lengths: &[Option<u64>],
    progress: &dyn RecoveryProgress,
) -> Result<RecoverySet> {
    let first = recovery
        .first()
        .ok_or(Error::InvalidHeader("recovery volume set is empty"))?
        .clone();
    if recovery.iter().any(|volume| !volume.numbers_valid()) {
        return Err(invalid_numbers());
    }
    if recovery.iter().any(|volume| !volume.same_set(&first)) {
        return Err(Error::InvalidHeader(
            "the recovery volumes belong to different sets",
        ));
    }
    recovery.sort_by_key(|volume| volume.recovery_index);
    if recovery
        .windows(2)
        .any(|pair| pair[0].recovery_index == pair[1].recovery_index)
    {
        return Err(Error::InvalidHeader(
            "the set contains a recovery volume twice",
        ));
    }
    if data_lengths.len() != first.data_count {
        return Err(Error::InvalidHeader(
            "the recovery volumes cover a different number of data volumes",
        ));
    }
    let shard_len = first.payload_len;
    if first.format == RecoveryFormat::Rar5 {
        if shard_len % 2 != 0 {
            return Err(rar5::Error::OddShardSize.into());
        }
        if first.data_volumes.len() != first.data_count
            || first
                .data_volumes
                .iter()
                .any(|volume| volume.file_size > shard_len)
        {
            return Err(Error::InvalidHeader(
                "a RAR 5 data volume is longer than its recovery data",
            ));
        }
    }
    let trailers = first.format == RecoveryFormat::Rar3 && first.crc32.is_some();
    let reserved = if trailers { REV3_TRAILER } else { 0 };
    let total = data_lengths.iter().flatten().sum();
    let mut meter = Meter::new(progress, total)?;
    let mut states = Vec::with_capacity(data_lengths.len());
    for (index, length) in data_lengths.iter().enumerate() {
        let Some(len) = *length else {
            states.push(VolumeState::Missing);
            continue;
        };
        let state = match first.format {
            RecoveryFormat::Rar5 => {
                let recorded = &first.data_volumes[index];
                if len == recorded.file_size
                    && crc_of(data, index, 0, len, &mut meter)? == recorded.crc32
                {
                    VolumeState::Intact
                } else {
                    VolumeState::Damaged
                }
            }
            RecoveryFormat::Rar3 => {
                if headers_encrypted(data, index, index, len)? {
                    return Err(encrypted_headers());
                }
                if len > shard_len + reserved {
                    VolumeState::Damaged
                } else {
                    match check_rev3_data_volume(data, index, index, len, trailers, &mut meter) {
                        Ok(()) => VolumeState::Intact,
                        Err(Error::Cancelled) => return Err(Error::Cancelled),
                        Err(_) => VolumeState::Damaged,
                    }
                }
            }
        };
        states.push(state);
    }
    Ok(RecoverySet {
        format: first.format,
        data_count: first.data_count,
        recovery_count: first.recovery_count,
        data: states,
        data_lengths: data_lengths.to_vec(),
        recovery,
        data_volumes: first.data_volumes,
        shard_len,
        trailers,
    })
}

/// Rebuilds the data volumes [`RecoverySet::rebuilt`] lists, into one output
/// each, in that order, and returns the length of each. `data` reads the
/// data volumes as for the check, and `recovery` the recovery volumes, by
/// their [`RecoveryVolume::source`].
///
/// The volumes the check found intact are read again; the set must not have
/// changed since. Each rebuilt volume is checked as the check checks a given
/// one: in a RAR 5 set against its recorded length and CRC32, in a RAR 3 set
/// against its end block. One that fails refuses the rebuild with
/// [`Error::InVolume`]; what was written to the outputs then is not a volume
/// of the set. With more volumes to rebuild than recovery volumes given, it
/// is refused before anything is read or written.
pub fn rebuild_volumes(
    set: &RecoverySet,
    data: &mut dyn VolumeReader,
    recovery: &mut dyn VolumeReader,
    outputs: &mut [&mut dyn RecoveryOutput],
    progress: &dyn RecoveryProgress,
) -> Result<Vec<u64>> {
    let rebuilt = set.rebuilt();
    if outputs.len() != rebuilt.len() {
        return Err(Error::InvalidArgument(
            "a rebuild takes one output for each volume it rebuilds",
        ));
    }
    if rebuilt.is_empty() {
        return Ok(Vec::new());
    }
    if !set.can_rebuild() {
        return Err(match set.format {
            RecoveryFormat::Rar3 => rar3::Error::TooManyErasures.into(),
            RecoveryFormat::Rar5 => rar5::Error::TooManyDamagedShards.into(),
        });
    }
    match set.format {
        RecoveryFormat::Rar5 => {
            let stripe = stripe_len(2 * rebuilt.len() + 1, set.shard_len);
            rebuild_rev5(set, &rebuilt, data, recovery, outputs, stripe, progress)
        }
        RecoveryFormat::Rar3 => {
            let stripe = stripe_len(rebuilt.len() + 1, set.shard_len);
            rebuild_rev3(set, &rebuilt, data, recovery, outputs, stripe, progress)
        }
    }
}

/// Reads one stripe of a data volume of `len` bytes, zero past its end.
fn read_stripe(
    reader: &mut dyn VolumeReader,
    volume: usize,
    len: u64,
    offset: u64,
    stripe: &mut [u8],
) -> Result<u64> {
    let have = usize::try_from(len.saturating_sub(offset))
        .unwrap_or(usize::MAX)
        .min(stripe.len());
    read_exact(reader, volume, offset, &mut stripe[..have])?;
    stripe[have..].fill(0);
    Ok(have as u64)
}

fn rebuild_rev5(
    set: &RecoverySet,
    missing: &[usize],
    data: &mut dyn VolumeReader,
    recovery: &mut dyn VolumeReader,
    outputs: &mut [&mut dyn RecoveryOutput],
    stripe: usize,
    progress: &dyn RecoveryProgress,
) -> Result<Vec<u64>> {
    let count = set.data_count;
    let rows = &set.recovery[..missing.len()];
    let equations = rows
        .iter()
        .map(|row| {
            missing
                .iter()
                .map(|&column| rar5::rev_coefficient(count, row.recovery_index, column))
                .collect::<std::result::Result<Vec<_>, _>>()
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let inverse = rar5::invert_matrix(&equations)?;
    let intact: Vec<usize> = (0..count)
        .filter(|index| set.data[*index] == VolumeState::Intact)
        .collect();
    let read_total = set.shard_len * rows.len() as u64
        + intact
            .iter()
            .map(|&index| set.data_volumes[index].file_size)
            .sum::<u64>();
    let mut meter = Meter::new(progress, read_total)?;
    let mut rhs = vec![vec![0u8; stripe]; rows.len()];
    let mut input = vec![0u8; stripe];
    let mut output = vec![0u8; stripe];
    let mut crcs = vec![Crc32::new(); missing.len()];
    let mut written = vec![0u64; missing.len()];
    let mut offset = 0u64;
    while offset < set.shard_len {
        let width = usize::try_from(set.shard_len - offset)
            .unwrap_or(usize::MAX)
            .min(stripe);
        for (row, rhs) in rows.iter().zip(&mut rhs) {
            read_exact(
                recovery,
                row.source,
                row.payload_offset + offset,
                &mut rhs[..width],
            )?;
            meter.add(width as u64)?;
        }
        for &column in &intact {
            let len = set.data_volumes[column].file_size;
            let read = read_stripe(data, column, len, offset, &mut input[..width])?;
            for (row, rhs) in rows.iter().zip(&mut rhs) {
                let coefficient = rar5::rev_coefficient(count, row.recovery_index, column)?;
                rar5::accumulate_scaled(&mut rhs[..width], &input[..width], coefficient);
            }
            meter.add(read)?;
        }
        for (place, &index) in missing.iter().enumerate() {
            output[..width].fill(0);
            for (&coefficient, rhs) in inverse[place].iter().zip(&rhs) {
                rar5::accumulate_scaled(&mut output[..width], &rhs[..width], coefficient);
            }
            let len = set.data_volumes[index].file_size;
            let keep = usize::try_from(len.saturating_sub(offset))
                .unwrap_or(usize::MAX)
                .min(width);
            outputs[place].write_all(&output[..keep])?;
            crcs[place].update(&output[..keep]);
            written[place] += keep as u64;
        }
        meter.check()?;
        offset += width as u64;
    }
    for (place, &index) in missing.iter().enumerate() {
        outputs[place].flush()?;
        let recorded = &set.data_volumes[index];
        let actual = crcs[place].finish();
        if written[place] != recorded.file_size || actual != recorded.crc32 {
            return Err(Error::InVolume {
                index,
                source: Box::new(Error::Crc32Mismatch {
                    expected: recorded.crc32,
                    actual,
                }),
            });
        }
    }
    Ok(written)
}

fn rebuild_rev3(
    set: &RecoverySet,
    missing: &[usize],
    data: &mut dyn VolumeReader,
    recovery: &mut dyn VolumeReader,
    outputs: &mut [&mut dyn RecoveryOutput],
    stripe: usize,
    progress: &dyn RecoveryProgress,
) -> Result<Vec<u64>> {
    let count = set.data_count;
    let mut given = vec![None; set.recovery_count];
    for volume in &set.recovery {
        given[volume.recovery_index] = Some(volume);
    }
    let mut erasures = missing.to_vec();
    erasures.extend(
        given
            .iter()
            .enumerate()
            .filter(|(_, volume)| volume.is_none())
            .map(|(index, _)| count + index),
    );
    if erasures.len() > set.recovery_count {
        return Err(rar3::Error::TooManyErasures.into());
    }
    let coder = rar3::RSCoder8::new(set.recovery_count)?;
    // Decoding is one linear map from surviving bytes to missing ones, the
    // same at every offset: a codeword holding a single one gives each
    // survivor's coefficient for every missing volume.
    enum Survivor<'a> {
        Data(usize),
        Recovery(&'a RecoveryVolume),
    }
    let mut survivors = Vec::new();
    let mut codeword = vec![0u8; count + set.recovery_count];
    let mut read_total = 0u64;
    let positions =
        (0..count)
            .filter(|index| set.data[*index] == VolumeState::Intact)
            .map(|index| (index, Survivor::Data(index)))
            .chain(given.iter().enumerate().filter_map(|(index, volume)| {
                Some((count + index, Survivor::Recovery((*volume)?)))
            }));
    for (position, survivor) in positions {
        codeword.fill(0);
        codeword[position] = 1;
        coder.correct_erasures(&mut codeword, &erasures)?;
        let coefficients: Vec<u8> = missing.iter().map(|&index| codeword[index]).collect();
        read_total += match survivor {
            Survivor::Data(index) => set.data_lengths[index].unwrap_or(0).min(set.shard_len),
            Survivor::Recovery(_) => set.shard_len,
        };
        survivors.push((survivor, coefficients));
    }
    let mut meter = Meter::new(progress, read_total)?;
    let mut decoded = vec![vec![0u8; stripe]; missing.len()];
    let mut input = vec![0u8; stripe];
    let mut offset = 0u64;
    while offset < set.shard_len {
        let width = usize::try_from(set.shard_len - offset)
            .unwrap_or(usize::MAX)
            .min(stripe);
        for buffer in &mut decoded {
            buffer[..width].fill(0);
        }
        for (survivor, coefficients) in &survivors {
            let read = match survivor {
                Survivor::Data(index) => {
                    let len = set.data_lengths[*index].unwrap_or(0).min(set.shard_len);
                    read_stripe(data, *index, len, offset, &mut input[..width])?
                }
                Survivor::Recovery(volume) => {
                    read_exact(
                        recovery,
                        volume.source,
                        volume.payload_offset + offset,
                        &mut input[..width],
                    )?;
                    width as u64
                }
            };
            for (buffer, &coefficient) in decoded.iter_mut().zip(coefficients) {
                coder.accumulate_scaled(&mut buffer[..width], &input[..width], coefficient);
            }
            meter.add(read)?;
        }
        for (output, buffer) in outputs.iter_mut().zip(&decoded) {
            output.write_all(&buffer[..width])?;
        }
        meter.check()?;
        offset += width as u64;
    }
    let reserved = set.reserved();
    let volume_len = set.shard_len + reserved;
    let mut lengths = Vec::with_capacity(missing.len());
    for (output, &index) in outputs.iter_mut().zip(missing) {
        output.write_all(&vec![0u8; reserved as usize])?;
        output.flush()?;
        let len = cut_rebuilt_rev3_volume(&mut **output, volume_len)?;
        let mut back = OutputReader(&mut **output);
        let mut quiet = Meter::new(&(), u64::MAX)?;
        check_rev3_data_volume(&mut back, 0, index, len, set.trailers, &mut quiet).map_err(
            |error| Error::InVolume {
                index,
                source: Box::new(error),
            },
        )?;
        lengths.push(len);
    }
    Ok(lengths)
}

/// Reads an output back as volume 0 of its own.
struct OutputReader<'a>(&'a mut dyn RecoveryOutput);

impl VolumeReader for OutputReader<'_> {
    fn read_at(&mut self, _volume: usize, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.read(buf)
    }
}

/// A rebuilt volume is as long as the longest; RAR wrote nothing past its
/// end block, so zeros after the block go. Returns the volume's length.
fn cut_rebuilt_rev3_volume(output: &mut dyn RecoveryOutput, len: u64) -> Result<u64> {
    let mut back = OutputReader(&mut *output);
    let end_pos = match parse_rev3_volume(&mut back, 0, len) {
        Ok((archive, end)) => {
            let end_size = u64::from(end.block.head_size) + end.block.add_size.unwrap_or(0);
            archive.sfx_offset as u64 + end.block.offset as u64 + end_size
        }
        Err(Error::Cancelled) => return Err(Error::Cancelled),
        Err(_) => return Ok(len),
    };
    if end_pos >= len {
        return Ok(len);
    }
    let mut tail = vec![
        0u8;
        usize::try_from(len - end_pos)
            .unwrap_or(usize::MAX)
            .min(MAX_STRIPE)
    ];
    let mut at = end_pos;
    while at < len {
        let want = usize::try_from(len - at)
            .unwrap_or(usize::MAX)
            .min(tail.len());
        read_exact(&mut back, 0, at, &mut tail[..want])?;
        if tail[..want].iter().any(|&byte| byte != 0) {
            return Ok(len);
        }
        at += want as u64;
    }
    output.set_len(end_pos)?;
    output.seek(SeekFrom::Start(end_pos))?;
    Ok(end_pos)
}

/// The start of the archive in volume `volume` of `len` bytes, as
/// [`rar15_40::Archive::parse`] finds it: after a self-extracting program
/// in its first [`SFX_SCAN_LIMIT`] bytes. `None` when there is none.
fn archive_start(
    reader: &mut dyn VolumeReader,
    volume: usize,
    len: u64,
) -> Result<Option<crate::detect::ArchiveSignature>> {
    let mut head = vec![0u8; usize::try_from(len).unwrap_or(usize::MAX).min(64 << 10)];
    let got = read_full(reader, volume, 0, &mut head)?;
    head.truncate(got);
    if let Some(found) = find_archive_start(&head, SFX_SCAN_LIMIT) {
        if found.family == ArchiveFamily::Rar15To40 || (got as u64) == len {
            return Ok(Some(found));
        }
    } else if (got as u64) == len {
        return Ok(None);
    }
    let mut head = vec![
        0u8;
        usize::try_from(len)
            .unwrap_or(usize::MAX)
            .min(SFX_SCAN_LIMIT + 16)
    ];
    let got = read_full(reader, volume, 0, &mut head)?;
    head.truncate(got);
    Ok(find_archive_start(&head, SFX_SCAN_LIMIT))
}

/// Whether volume `index` is a RAR 1.5 to 4 volume with encrypted headers.
/// Only the first volume of a set can start with a self-extracting program;
/// a later one is looked at from its first byte, so an archive stored inside
/// it is not taken for it.
fn headers_encrypted(
    reader: &mut dyn VolumeReader,
    volume: usize,
    index: usize,
    len: u64,
) -> Result<bool> {
    let start = if index == 0 {
        match archive_start(reader, volume, len)? {
            Some(start) if start.family == ArchiveFamily::Rar15To40 => start.offset as u64,
            _ => return Ok(false),
        }
    } else {
        let mut signature = [0u8; RAR15_SIGNATURE.len()];
        if read_full(reader, volume, 0, &mut signature)? < signature.len()
            || signature != *RAR15_SIGNATURE
        {
            return Ok(false);
        }
        0
    };
    // The marker and a main header of at most 64 KiB.
    let mut head = vec![
        0u8;
        usize::try_from(len - start)
            .unwrap_or(usize::MAX)
            .min(RAR15_SIGNATURE.len() + 0x1_0000)
    ];
    let got = read_full(reader, volume, start, &mut head)?;
    head.truncate(got);
    Ok(matches!(first_encrypted_header_offset(&head), Ok(Some(_))))
}

fn encrypted_headers() -> Error {
    Error::UnsupportedFamilyFeature {
        family: ArchiveFamily::Rar15To40,
        feature: "rebuilding a volume set with encrypted headers without its password",
    }
}

/// A RAR 1.5 to 4 volume read through a reader, and its end block.
fn parse_rev3_volume(
    reader: &mut dyn VolumeReader,
    volume: usize,
    len: u64,
) -> Result<(rar15_40::Archive, EndHeader)> {
    let start = archive_start(reader, volume, len)?
        .filter(|start| start.family == ArchiveFamily::Rar15To40)
        .ok_or(Error::UnsupportedSignature)?;
    let cursor = VolumeCursor {
        reader,
        volume,
        len,
        position: 0,
    };
    let archive = rar15_40::Archive::parse_seekable(
        cursor,
        len,
        start.offset,
        crate::source::ArchiveSource::Memory(Arc::from(Vec::new())),
        crate::ArchiveReadOptions::default(),
    )?;
    let end = archive
        .blocks
        .iter()
        .find_map(|block| match block {
            Block::End(end) => Some(end.clone()),
            _ => None,
        })
        .ok_or(Error::TooShort)?;
    Ok((archive, end))
}

/// Whether RAR 3 data volume `index` of `len` bytes is as it was written, as
/// far as it records: see [`check_recovery_set`].
fn check_rev3_data_volume(
    reader: &mut dyn VolumeReader,
    volume: usize,
    index: usize,
    len: u64,
    end_required: bool,
    meter: &mut Meter<'_>,
) -> Result<()> {
    if headers_encrypted(reader, volume, index, len)? {
        return Err(encrypted_headers());
    }
    let start = archive_start(reader, volume, len)?
        .filter(|start| start.family == ArchiveFamily::Rar15To40)
        .ok_or(Error::UnsupportedSignature)?;
    let cursor = VolumeCursor {
        reader,
        volume,
        len,
        position: 0,
    };
    let archive = rar15_40::Archive::parse_seekable(
        cursor,
        len,
        start.offset,
        crate::source::ArchiveSource::Memory(Arc::from(Vec::new())),
        crate::ArchiveReadOptions::default(),
    )?;
    if archive.truncation().is_some() || !archive.header_damage().is_empty() {
        return Err(Error::TooShort);
    }
    let Some(end) = archive.blocks.iter().find_map(|block| match block {
        Block::End(end) => Some(end),
        _ => None,
    }) else {
        return if end_required {
            Err(Error::TooShort)
        } else {
            Ok(())
        };
    };
    if end_required && (end.volume_number.is_none() || end.data_crc.is_none()) {
        return Err(Error::InvalidHeader(
            "RAR volume end block records no number or CRC32",
        ));
    }
    if end
        .volume_number
        .is_some_and(|number| usize::from(number) != index)
    {
        return Err(Error::VolumeOutOfOrder);
    }
    if let Some(expected) = end.data_crc {
        let before = (archive.sfx_offset + end.block.offset) as u64;
        if before > len {
            return Err(Error::TooShort);
        }
        let actual = crc_of(reader, volume, 0, before, meter)?;
        if actual != expected {
            return Err(Error::Crc32Mismatch { expected, actual });
        }
    }
    Ok(())
}

/// One volume read through a [`VolumeReader`] as a file.
struct VolumeCursor<'a> {
    reader: &'a mut dyn VolumeReader,
    volume: usize,
    len: u64,
    position: u64,
}

impl Read for VolumeCursor<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.len {
            return Ok(0);
        }
        let want = usize::try_from(self.len - self.position)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let count = self
            .reader
            .read_at(self.volume, self.position, &mut buf[..want])?;
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for VolumeCursor<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            SeekFrom::End(delta) => self.len.checked_add_signed(delta),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the volume"))?;
        self.position = target;
        Ok(target)
    }
}

/// Writes one RAR 5 recovery volume into each of `outputs` for the data
/// volumes `data` reads, by their place in the set, each `sizes` long; the
/// first output is recovery volume 1. Every byte of every data volume is
/// read once, a stripe at a time, and each output is written from its start
/// to its end, then its header is filled in. Returns the length and CRC32
/// of each data volume, as the recovery volumes record them.
///
/// The set may have at most 65,535 volumes, data and recovery together.
/// Name the outputs as RAR does: `name.partN.rev` for `name.partN.rar`
/// volumes, numbered from 1 with as many digits as the data volumes have.
pub fn write_rev5_volumes(
    data: &mut dyn VolumeReader,
    sizes: &[u64],
    outputs: &mut [&mut dyn RecoveryOutput],
    progress: &dyn RecoveryProgress,
) -> Result<Vec<Rev5DataVolume>> {
    let stripe = stripe_len(outputs.len(), shard_len(sizes)?);
    write_rev5_volumes_in(data, sizes, outputs, stripe, progress)
}

/// The length of one recovery row: the longest data volume, rounded up to
/// an even number.
fn shard_len(sizes: &[u64]) -> Result<u64> {
    let longest = sizes.iter().copied().max().unwrap_or(0);
    longest
        .checked_add(longest & 1)
        .ok_or(Error::InvalidArgument("a data volume is too long"))
}

fn write_rev5_volumes_in(
    data: &mut dyn VolumeReader,
    sizes: &[u64],
    outputs: &mut [&mut dyn RecoveryOutput],
    stripe: usize,
    progress: &dyn RecoveryProgress,
) -> Result<Vec<Rev5DataVolume>> {
    let count = sizes.len();
    let rows = outputs.len();
    if count == 0 || rows == 0 {
        return Err(Error::InvalidArgument(
            "recovery volumes need at least one data volume and one recovery volume",
        ));
    }
    if count
        .checked_add(rows)
        .is_none_or(|volumes| volumes > REV5_MAX_VOLUMES)
    {
        return Err(Error::InvalidArgument(
            "a set with recovery volumes may have at most 65,535 volumes",
        ));
    }
    let shard_len = shard_len(sizes)?;
    if shard_len == 0 {
        return Err(Error::InvalidArgument(
            "recovery volumes need data volumes that hold data",
        ));
    }
    // The signature, its CRC32 and length, the fixed fields and the table.
    let header_len = 16 + 11 + 12 * count;
    let mut meter = Meter::new(progress, sizes.iter().sum())?;
    // The header is filled in at the end, once the CRC32s are known.
    for output in outputs.iter_mut() {
        output.seek(SeekFrom::Start(0))?;
        output.write_all(&vec![0u8; header_len])?;
    }
    let mut parity = vec![vec![0u8; stripe]; rows];
    let mut input = vec![0u8; stripe];
    let mut data_crcs = vec![Crc32::new(); count];
    let mut payload_crcs = vec![Crc32::new(); rows];
    let mut offset = 0u64;
    while offset < shard_len {
        let width = usize::try_from(shard_len - offset)
            .unwrap_or(usize::MAX)
            .min(stripe);
        for row in &mut parity {
            row[..width].fill(0);
        }
        for (column, &len) in sizes.iter().enumerate() {
            let read = read_stripe(data, column, len, offset, &mut input[..width])?;
            data_crcs[column].update(&input[..read as usize]);
            for (row, parity) in parity.iter_mut().enumerate() {
                let coefficient = rar5::rev_coefficient(count, row, column)?;
                rar5::accumulate_scaled(&mut parity[..width], &input[..width], coefficient);
            }
            meter.add(read)?;
        }
        for ((output, parity), crc) in outputs.iter_mut().zip(&parity).zip(&mut payload_crcs) {
            output.write_all(&parity[..width])?;
            crc.update(&parity[..width]);
        }
        offset += width as u64;
    }
    // A data volume that ends early would have been read as zeros.
    let mut probe = [0u8; 1];
    for (column, &len) in sizes.iter().enumerate() {
        if read_full(data, column, len, &mut probe)? != 0 {
            return Err(Error::SourceChanged("a data volume grew while it was read"));
        }
    }
    let table: Vec<Rev5DataVolume> = sizes
        .iter()
        .zip(&data_crcs)
        .map(|(&file_size, crc)| Rev5DataVolume {
            file_size,
            crc32: crc.finish(),
        })
        .collect();
    for (row, (output, crc)) in outputs.iter_mut().zip(&payload_crcs).enumerate() {
        let header = rev5_header(count, rows, count + row, crc.finish(), &table);
        output.seek(SeekFrom::Start(0))?;
        output.write_all(&header)?;
        output.seek(SeekFrom::End(0))?;
        output.flush()?;
    }
    Ok(table)
}

/// The header of RAR 5 recovery volume `number` (counting the data volumes
/// first) of a set of `count` data and `rows` recovery volumes.
fn rev5_header(
    count: usize,
    rows: usize,
    number: usize,
    payload_crc32: u32,
    table: &[Rev5DataVolume],
) -> Vec<u8> {
    let mut body = Vec::with_capacity(11 + 12 * table.len());
    body.push(1);
    // The callers keep the counts within u16.
    body.extend_from_slice(&(count as u16).to_le_bytes());
    body.extend_from_slice(&(rows as u16).to_le_bytes());
    body.extend_from_slice(&(number as u16).to_le_bytes());
    body.extend_from_slice(&payload_crc32.to_le_bytes());
    for volume in table {
        body.extend_from_slice(&volume.file_size.to_le_bytes());
        body.extend_from_slice(&volume.crc32.to_le_bytes());
    }
    let mut checked = (body.len() as u32).to_le_bytes().to_vec();
    checked.extend_from_slice(&body);
    let mut header = REV5_SIGNATURE.to_vec();
    header.extend_from_slice(&crate::crc32::crc32(&checked).to_le_bytes());
    header.extend_from_slice(&checked);
    header
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Memory(Vec<Vec<u8>>);

    impl VolumeReader for Memory {
        fn read_at(&mut self, volume: usize, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
            let bytes = &self.0[volume];
            let start = usize::try_from(offset).unwrap().min(bytes.len());
            let count = buf.len().min(bytes.len() - start);
            buf[..count].copy_from_slice(&bytes[start..start + count]);
            Ok(count)
        }
    }

    fn noise(len: usize, seed: u32) -> Vec<u8> {
        let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect()
    }

    fn write(volumes: &[Vec<u8>], rows: usize, stripe: usize) -> Vec<Vec<u8>> {
        let sizes: Vec<u64> = volumes.iter().map(|volume| volume.len() as u64).collect();
        let mut outputs: Vec<io::Cursor<Vec<u8>>> =
            (0..rows).map(|_| io::Cursor::new(Vec::new())).collect();
        let mut refs: Vec<&mut dyn RecoveryOutput> = outputs
            .iter_mut()
            .map(|output| output as &mut dyn RecoveryOutput)
            .collect();
        write_rev5_volumes_in(
            &mut Memory(volumes.to_vec()),
            &sizes,
            &mut refs,
            stripe,
            &(),
        )
        .unwrap();
        outputs.into_iter().map(io::Cursor::into_inner).collect()
    }

    /// A stripe of a few bytes writes what one stripe of the whole set
    /// writes, and both rebuild any two volumes byte for byte, also with
    /// odd and uneven lengths.
    #[test]
    fn stripes_of_any_length_write_and_rebuild_the_same_bytes() {
        let volumes = vec![noise(101, 1), noise(101, 2), noise(57, 3), noise(1, 4)];
        let whole = write(&volumes, 2, 1 << 20);
        for stripe in [2, 6, 64] {
            assert_eq!(write(&volumes, 2, stripe), whole, "stripe {stripe}");
        }
        let mut recovery = Memory(whole.clone());
        let revs: Vec<RecoveryVolume> = (0..2)
            .map(|index| {
                RecoveryVolume::read(&mut recovery, index, whole[index].len() as u64, &()).unwrap()
            })
            .collect();
        assert!(revs.iter().all(|rev| rev.payload_len == 102));
        for gone in [[0, 1], [1, 3], [2, 3]] {
            let lengths: Vec<Option<u64>> = volumes
                .iter()
                .enumerate()
                .map(|(index, volume)| (!gone.contains(&index)).then_some(volume.len() as u64))
                .collect();
            let mut data = Memory(volumes.clone());
            let set = check_recovery_set(revs.clone(), &mut data, &lengths, &()).unwrap();
            assert_eq!(set.rebuilt(), gone.to_vec());
            for stripe in [2, 10, 1 << 20] {
                let mut outputs = [io::Cursor::new(Vec::new()), io::Cursor::new(Vec::new())];
                let [first, second] = &mut outputs;
                let lengths = rebuild_rev5(
                    &set,
                    &gone,
                    &mut data,
                    &mut recovery,
                    &mut [first, second],
                    stripe,
                    &(),
                )
                .unwrap();
                for (place, &index) in gone.iter().enumerate() {
                    assert_eq!(lengths[place], volumes[index].len() as u64);
                    assert_eq!(
                        outputs[place].get_ref(),
                        &volumes[index],
                        "{gone:?} {stripe}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_stripe_is_even_and_fits_the_budget() {
        assert_eq!(stripe_len(1, 10), 10);
        assert_eq!(stripe_len(1, 11), 12);
        assert_eq!(stripe_len(1, 1 << 40), MAX_STRIPE);
        assert_eq!(stripe_len(10_000, 1 << 40), MIN_STRIPE);
        for rows in [1, 3, 31, 1000] {
            assert_eq!(stripe_len(rows, u64::MAX) % 2, 0);
        }
    }
}
