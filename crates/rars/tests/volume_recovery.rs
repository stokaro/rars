//! Writing RAR 5 recovery volumes, and checking and rebuilding RAR 3 and
//! RAR 5 sets from theirs, a stripe at a time (`rars::volume_recovery`).
//!
//! `multivol_rev` is a RAR 5 set of five data volumes and two recovery
//! volumes; `rev_newstyle` a RAR 4.20 set of four data volumes and two
//! recovery volumes with trailers; `rev_oldstyle` a RAR 3.00 one, whose
//! recovery volumes have none; `rev_header_encrypted` a RAR 6.24 set with
//! encrypted headers. Damage is applied to copies at test time.
#![cfg(feature = "recovery")]

use std::cell::Cell;
use std::io::{self, Cursor};

use crate::fixtures::fixture;
use rars::rar50::{repair_rev5_volumes_to, Rev5Volume};
use rars::volume_recovery::{
    check_recovery_set, rebuild_volumes, write_rev5_volumes, RecoveryFormat, RecoveryOutput,
    RecoveryProgress, RecoveryVolume, VolumeReader, VolumeState,
};
use rars::{Error, VolumeRepair};

/// Volumes held in memory, read by their place.
struct Files(Vec<Vec<u8>>);

impl VolumeReader for Files {
    fn read_at(&mut self, volume: usize, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let bytes = &self.0[volume];
        let start = usize::try_from(offset).unwrap().min(bytes.len());
        let count = buf.len().min(bytes.len() - start);
        buf[..count].copy_from_slice(&bytes[start..start + count]);
        Ok(count)
    }
}

fn read(path: &str) -> Vec<u8> {
    std::fs::read(fixture(path)).unwrap()
}

fn rar5_volumes() -> Vec<Vec<u8>> {
    (1..=5)
        .map(|part| read(&format!("rar50/multivol_rev.part{part}.rar")))
        .collect()
}

fn rar5_recovery() -> Vec<Vec<u8>> {
    (1..=2)
        .map(|part| read(&format!("rar50/multivol_rev.part{part}.rev")))
        .collect()
}

fn rar3_volumes(set: &str) -> Vec<Vec<u8>> {
    (1..=4)
        .map(|part| read(&format!("rar15_40/rar300/{set}.part{part}.rar")))
        .collect()
}

fn rar3_recovery() -> Vec<Vec<u8>> {
    (1..=2)
        .map(|part| read(&format!("rar15_40/rar300/rev_newstyle.part{part}.rev")))
        .collect()
}

/// Inverts `len` bytes from the middle of `bytes`.
fn damage(bytes: &mut [u8], len: usize) {
    let start = bytes.len() / 2 - len / 2;
    for byte in &mut bytes[start..start + len] {
        *byte = !*byte;
    }
}

fn write(volumes: &[Vec<u8>], rows: usize) -> Vec<Vec<u8>> {
    let sizes: Vec<u64> = volumes.iter().map(|volume| volume.len() as u64).collect();
    let mut outputs: Vec<Cursor<Vec<u8>>> = (0..rows).map(|_| Cursor::new(Vec::new())).collect();
    let mut refs: Vec<&mut dyn RecoveryOutput> = outputs
        .iter_mut()
        .map(|output| output as &mut dyn RecoveryOutput)
        .collect();
    write_rev5_volumes(&mut Files(volumes.to_vec()), &sizes, &mut refs, &()).unwrap();
    outputs.into_iter().map(Cursor::into_inner).collect()
}

/// Reads every recovery volume that checks out.
fn recovery_volumes(files: &mut Files) -> Vec<RecoveryVolume> {
    (0..files.0.len())
        .filter_map(|index| {
            let len = files.0[index].len() as u64;
            RecoveryVolume::read(files, index, len, &()).ok()
        })
        .collect()
}

fn lengths(volumes: &[Option<Vec<u8>>]) -> Vec<Option<u64>> {
    volumes
        .iter()
        .map(|volume| volume.as_ref().map(|bytes| bytes.len() as u64))
        .collect()
}

/// The state of each data volume, and each rebuilt volume by its place.
type Rebuilt = (Vec<VolumeState>, Vec<(usize, Vec<u8>)>);

/// Checks the set and rebuilds what it lacks.
fn rebuild(data: &[Option<Vec<u8>>], recovery: &[Vec<u8>]) -> rars::Result<Rebuilt> {
    let mut files = Files(
        data.iter()
            .map(|volume| volume.clone().unwrap_or_default())
            .collect(),
    );
    let mut revs = Files(recovery.to_vec());
    let given = recovery_volumes(&mut revs);
    let set = check_recovery_set(given, &mut files, &lengths(data), &())?;
    let places = set.rebuilt();
    let mut outputs: Vec<Cursor<Vec<u8>>> =
        places.iter().map(|_| Cursor::new(Vec::new())).collect();
    let mut refs: Vec<&mut dyn RecoveryOutput> = outputs
        .iter_mut()
        .map(|output| output as &mut dyn RecoveryOutput)
        .collect();
    let written = rebuild_volumes(&set, &mut files, &mut revs, &mut refs, &())?;
    let rebuilt: Vec<(usize, Vec<u8>)> = places
        .into_iter()
        .zip(outputs)
        .map(|(place, output)| (place, output.into_inner()))
        .collect();
    for ((_, bytes), len) in rebuilt.iter().zip(written) {
        assert_eq!(bytes.len() as u64, len);
    }
    Ok((set.data, rebuilt))
}

fn present(volumes: &[Vec<u8>]) -> Vec<Option<Vec<u8>>> {
    volumes.iter().cloned().map(Some).collect()
}

/// The recovery volumes RAR wrote for `multivol_rev` are what rars writes
/// for its data volumes, byte for byte.
#[test]
fn rar5_recovery_volumes_are_written_as_rar_writes_them() {
    assert_eq!(write(&rar5_volumes(), 2), rar5_recovery());
}

/// rars's own in-memory repair rebuilds a set from the recovery volumes
/// written here, and so does the streaming rebuild, also when the volumes
/// have odd and uneven lengths.
#[test]
fn written_recovery_volumes_rebuild_with_either_repair() {
    let volumes: Vec<Vec<u8>> = [3001, 3001, 3001, 17]
        .iter()
        .enumerate()
        .map(|(seed, &len)| {
            (0..len)
                .map(|index: usize| (index.wrapping_mul(31) ^ (seed * 97)) as u8)
                .collect()
        })
        .collect();
    let recovery = write(&volumes, 2);
    let parsed: Vec<Rev5Volume> = recovery
        .iter()
        .map(|bytes| Rev5Volume::parse(bytes).unwrap())
        .collect();
    assert_eq!(parsed[0].recovery_number, 4);
    assert_eq!(parsed[1].recovery_number, 5);
    assert_eq!(parsed[0].payload.len(), 3002);
    let mut slots: Vec<Option<&[u8]>> = volumes.iter().map(|v| Some(v.as_slice())).collect();
    slots[0] = None;
    slots[3] = None;
    let mut repaired = Vec::new();
    repair_rev5_volumes_to(&slots, &parsed, |_, bytes| {
        repaired.push(bytes.to_vec());
        Ok(())
    })
    .unwrap();
    assert_eq!(repaired, volumes);

    let mut data = present(&volumes);
    data[0] = None;
    data[3] = None;
    let (states, rebuilt) = rebuild(&data, &recovery).unwrap();
    use VolumeState::{Intact, Missing};
    assert_eq!(states, [Missing, Intact, Intact, Missing]);
    assert_eq!(rebuilt, [(0, volumes[0].clone()), (3, volumes[3].clone())]);
}

#[test]
fn a_rar5_set_rebuilds_its_missing_and_damaged_volumes() {
    let volumes = rar5_volumes();
    let recovery = rar5_recovery();
    let mut data = present(&volumes);
    data[1] = None;
    damage(data[3].as_mut().unwrap(), 16);
    let (states, rebuilt) = rebuild(&data, &recovery).unwrap();
    use VolumeState::{Damaged, Intact, Missing};
    assert_eq!(states, [Intact, Missing, Intact, Damaged, Intact]);
    assert_eq!(rebuilt, [(1, volumes[1].clone()), (3, volumes[3].clone())]);

    // A volume cut short is damaged too; the last one is shorter than the
    // rest and comes back at its own length.
    let mut data = present(&volumes);
    data[4].as_mut().unwrap().truncate(1000);
    let (states, rebuilt) = rebuild(&data, &recovery[1..]).unwrap();
    assert_eq!(states[4], Damaged);
    assert_eq!(rebuilt, [(4, volumes[4].clone())]);

    // Nothing to rebuild.
    let (states, rebuilt) = rebuild(&present(&volumes), &recovery).unwrap();
    assert!(states.iter().all(|state| *state == Intact));
    assert!(rebuilt.is_empty());
}

#[test]
fn a_damaged_recovery_volume_is_refused_when_read() {
    for (format, mut bytes) in [
        (RecoveryFormat::Rar5, rar5_recovery().remove(0)),
        (RecoveryFormat::Rar3, rar3_recovery().remove(0)),
    ] {
        let len = bytes.len() as u64;
        let whole = RecoveryVolume::read(&mut Files(vec![bytes.clone()]), 0, len, &()).unwrap();
        assert_eq!(whole.format, format);
        damage(&mut bytes, 32);
        let error = RecoveryVolume::read(&mut Files(vec![bytes]), 0, len, &()).unwrap_err();
        assert!(
            matches!(error, Error::Crc32Mismatch { .. }),
            "{format:?}: {error:?}"
        );
    }
    // The RAR 5 header has its own CRC32.
    let mut bytes = rar5_recovery().remove(0);
    bytes[20] ^= 1;
    let len = bytes.len() as u64;
    assert!(matches!(
        RecoveryVolume::read(&mut Files(vec![bytes]), 0, len, &()),
        Err(Error::Crc32Mismatch { .. })
    ));
}

#[test]
fn more_volumes_to_rebuild_than_recovery_volumes_are_refused_before_writing() {
    let volumes = rar5_volumes();
    let recovery = rar5_recovery();
    let mut data = present(&volumes);
    data[0] = None;
    data[2] = None;
    data[4] = None;
    let mut files = Files(
        data.iter()
            .map(|volume| volume.clone().unwrap_or_default())
            .collect(),
    );
    let mut revs = Files(recovery);
    let set = check_recovery_set(
        recovery_volumes(&mut revs),
        &mut files,
        &lengths(&data),
        &(),
    )
    .unwrap();
    assert!(!set.can_rebuild());
    let mut outputs = [
        Cursor::new(Vec::new()),
        Cursor::new(Vec::new()),
        Cursor::new(Vec::new()),
    ];
    let [a, b, c] = &mut outputs;
    let error = rebuild_volumes(&set, &mut files, &mut revs, &mut [a, b, c], &()).unwrap_err();
    assert!(error.to_string().contains("cannot repair"), "{error}");
    assert!(outputs.iter().all(|output| output.get_ref().is_empty()));
}

#[test]
fn recovery_volumes_of_different_sets_or_given_twice_are_refused() {
    let mut revs = Files(vec![rar5_recovery().remove(0), rar5_recovery().remove(0)]);
    let given = recovery_volumes(&mut revs);
    let volumes = rar5_volumes();
    let error = check_recovery_set(
        given,
        &mut Files(volumes.clone()),
        &lengths(&present(&volumes)),
        &(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("twice"), "{error}");

    let mut revs = Files(vec![rar5_recovery().remove(0), rar3_recovery().remove(0)]);
    let given = recovery_volumes(&mut revs);
    let error = check_recovery_set(
        given,
        &mut Files(volumes.clone()),
        &lengths(&present(&volumes)),
        &(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("different sets"), "{error}");
}

/// The streaming rebuild of a RAR 3 set gives what the in-memory repair
/// gives: a deleted volume, the short last one included, a damaged one, and
/// two volumes in each other's places.
#[test]
fn a_rar3_set_rebuilds_as_the_in_memory_repair_does() {
    let volumes = rar3_volumes("rev_newstyle");
    let recovery = rar3_recovery();
    use VolumeState::{Damaged, Intact, Missing};
    for gone in [0, 1, 3] {
        let mut data = present(&volumes);
        data[gone] = None;
        let (states, rebuilt) = rebuild(&data, &recovery[1..]).unwrap();
        assert_eq!(states[gone], Missing);
        assert_eq!(rebuilt, [(gone, volumes[gone].clone())]);

        let mut in_memory = VolumeRepair::new();
        for volume in data.into_iter().flatten() {
            in_memory.add(None, volume).unwrap();
        }
        in_memory.add(None, recovery[1].clone()).unwrap();
        let mut repaired = Vec::new();
        in_memory
            .repair_to(|volume| {
                if volume.index == gone {
                    repaired.push(volume.data.to_vec());
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(repaired, [rebuilt[0].1.clone()]);
    }

    let mut data = present(&volumes);
    damage(data[2].as_mut().unwrap(), 64);
    data[0] = None;
    let (states, rebuilt) = rebuild(&data, &recovery).unwrap();
    assert_eq!(states, [Missing, Intact, Damaged, Intact]);
    assert_eq!(rebuilt, [(0, volumes[0].clone()), (2, volumes[2].clone())]);

    let mut data = present(&volumes);
    data.swap(1, 2);
    let (states, rebuilt) = rebuild(&data, &recovery).unwrap();
    assert_eq!(states, [Intact, Damaged, Damaged, Intact]);
    assert_eq!(rebuilt, [(1, volumes[1].clone()), (2, volumes[2].clone())]);
}

/// A RAR 3.0 recovery volume takes its numbers from its name, and one with a
/// trailer is not taken for one.
#[test]
fn a_rar30_set_rebuilds_from_the_numbers_in_its_names() {
    let volumes = rar3_volumes("rev_oldstyle");
    let recovery: Vec<Vec<u8>> = (1..=2)
        .map(|part| read(&format!("rar15_40/rar300/rev_oldstyle.part4_2_{part}.rev")))
        .collect();
    let mut revs = Files(recovery);
    let given: Vec<RecoveryVolume> = (0..2)
        .map(|index| {
            let len = revs.0[index].len() as u64;
            RecoveryVolume::old_style(&mut revs, index, len, (4, 2, index), &()).unwrap()
        })
        .collect();
    let mut data = present(&volumes);
    data[1] = None;
    let mut files = Files(
        data.iter()
            .map(|volume| volume.clone().unwrap_or_default())
            .collect(),
    );
    let set = check_recovery_set(given, &mut files, &lengths(&data), &()).unwrap();
    assert_eq!(set.rebuilt(), [1]);
    let mut output = Cursor::new(Vec::new());
    rebuild_volumes(&set, &mut files, &mut revs, &mut [&mut output], &()).unwrap();
    assert_eq!(output.into_inner(), volumes[1]);

    let mut trailer = Files(rar3_recovery());
    let len = trailer.0[0].len() as u64;
    assert!(RecoveryVolume::old_style(&mut trailer, 0, len, (4, 2, 0), &()).is_err());
}

#[test]
fn a_rar3_set_with_encrypted_headers_is_refused() {
    let data: Vec<Option<Vec<u8>>> = (1..=3)
        .map(|part| {
            Some(read(&format!(
                "rar15_40/encrypted/rev_header_encrypted.part{part}.rar"
            )))
        })
        .collect();
    let recovery: Vec<Vec<u8>> = (1..=2)
        .map(|part| {
            read(&format!(
                "rar15_40/encrypted/rev_header_encrypted.part{part}.rev"
            ))
        })
        .collect();
    let error = rebuild(&data, &recovery).unwrap_err();
    assert!(error.to_string().contains("encrypted headers"), "{error}");
}

struct StopAfter(Cell<u32>);

impl RecoveryProgress for StopAfter {
    fn is_cancelled(&self) -> bool {
        let left = self.0.get();
        self.0.set(left.saturating_sub(1));
        left == 0
    }
}

#[test]
fn writing_checking_and_rebuilding_stop_when_cancelled() {
    let volumes = rar5_volumes();
    let sizes: Vec<u64> = volumes.iter().map(|volume| volume.len() as u64).collect();
    let mut output = Cursor::new(Vec::new());
    let error = write_rev5_volumes(
        &mut Files(volumes.clone()),
        &sizes,
        &mut [&mut output],
        &StopAfter(Cell::new(2)),
    )
    .unwrap_err();
    assert_eq!(error, Error::Cancelled);

    let mut revs = Files(rar5_recovery());
    let given = recovery_volumes(&mut revs);
    let mut data = present(&volumes);
    data[0] = None;
    let mut files = Files(
        data.iter()
            .map(|volume| volume.clone().unwrap_or_default())
            .collect(),
    );
    let error = check_recovery_set(
        given.clone(),
        &mut files,
        &lengths(&data),
        &StopAfter(Cell::new(1)),
    )
    .unwrap_err();
    assert_eq!(error, Error::Cancelled);
    let set = check_recovery_set(given, &mut files, &lengths(&data), &()).unwrap();
    let mut output = Cursor::new(Vec::new());
    let error = rebuild_volumes(
        &set,
        &mut files,
        &mut revs,
        &mut [&mut output],
        &StopAfter(Cell::new(1)),
    )
    .unwrap_err();
    assert_eq!(error, Error::Cancelled);
}

/// A volume that changed between the check and the rebuild gives a rebuilt
/// volume that fails its CRC32, and the rebuild says which.
#[test]
fn a_rebuilt_volume_that_fails_its_crc32_refuses_the_rebuild() {
    let volumes = rar5_volumes();
    let mut revs = Files(rar5_recovery());
    let given = recovery_volumes(&mut revs);
    let mut data = present(&volumes);
    data[0] = None;
    let mut files = Files(
        data.iter()
            .map(|volume| volume.clone().unwrap_or_default())
            .collect(),
    );
    let set = check_recovery_set(given, &mut files, &lengths(&data), &()).unwrap();
    damage(&mut files.0[2], 8);
    let mut output = Cursor::new(Vec::new());
    let error = rebuild_volumes(&set, &mut files, &mut revs, &mut [&mut output], &()).unwrap_err();
    assert!(
        matches!(error, Error::InVolume { index: 0, .. }),
        "{error:?}"
    );
}
