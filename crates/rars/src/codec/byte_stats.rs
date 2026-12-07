//! Byte histograms, their entropy and their share of control bytes, which
//! the encoders' store, filter and parse decisions read.

/// How many times each byte value occurs in `bytes`, counted four ways so
/// that a run of one byte value does not wait on its own count.
pub(crate) fn byte_counts(bytes: &[u8]) -> [u32; 256] {
    let mut counts = [[0u32; 256]; 4];
    let (quads, rest) = bytes.as_chunks::<4>();
    for quad in quads {
        for (lane, &byte) in quad.iter().enumerate() {
            counts[lane][usize::from(byte)] += 1;
        }
    }
    for (lane, &byte) in rest.iter().enumerate() {
        counts[lane][usize::from(byte)] += 1;
    }
    std::array::from_fn(|byte| counts.iter().map(|lane| lane[byte]).sum())
}

/// The entropy in bits a symbol of the distribution `counts` describes, 8
/// for an empty one.
///
/// Decisions compare it against thresholds, so the sum runs over the nonzero
/// counts in symbol order, always.
pub(crate) fn counts_entropy(counts: &[u32; 256]) -> f64 {
    let total: u64 = counts.iter().map(|&count| u64::from(count)).sum();
    if total == 0 {
        return 8.0;
    }
    let total = total as f64;
    counts
        .iter()
        .filter(|&&count| count != 0)
        .map(|&count| {
            let p = f64::from(count) / total;
            -p * p.log2()
        })
        .sum()
}

/// Whether the distribution `counts` reads as text: fewer than one byte in a
/// hundred is a control byte other than a tab, a line or page break, or an
/// escape. Text in any ASCII-based encoding holds almost none; executables
/// and libraries hold 9% to 60%, most of them zeros. UTF-16 text reads as
/// binary.
pub(crate) fn reads_as_text(counts: &[u32; 256]) -> bool {
    let total: u64 = counts.iter().map(|&count| u64::from(count)).sum();
    let control: u64 = counts
        .iter()
        .enumerate()
        .filter(|&(byte, _)| is_control(byte))
        .map(|(_, &count)| u64::from(count))
        .sum();
    control.saturating_mul(100) < total
}

fn is_control(byte: usize) -> bool {
    matches!(byte, 0x00..=0x08 | 0x0e..=0x1a | 0x1c..=0x1f | 0x7f)
}
