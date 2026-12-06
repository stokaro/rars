//! Keys derived from passwords, each once per cache, and the caller's view of
//! a derivation while it runs.

#[cfg(feature = "encryption")]
use crate::error::Result;

#[cfg(feature = "encryption")]
use crate::crypto::{rar30::Rar30Cipher, rar50::Rar50Keys};

use std::ops::ControlFlow;
use std::sync::Arc;

/// How far one RAR 5 key derivation has come, in PBKDF2 iterations.
///
/// A derivation reports once before its first iteration, then about every
/// 4096 iterations, then once when it is done. RAR 5 archives declare the
/// count, from 2^0 to 2^24 iterations plus 32; WinRAR writes 2^15.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeyDerivationProgress {
    /// Iterations done.
    pub done: u64,
    /// Iterations in all.
    pub total: u64,
}

type Observer = dyn Fn(KeyDerivationProgress) -> ControlFlow<()> + Send + Sync;

/// Keys per password and salt, each derived once without serializing
/// distinct keys.
///
/// Parsing makes a cache of its own, which the archive keeps for its later
/// reads, unless [`crate::ArchiveReadOptions::keys`] supplies one. Supply the
/// same cache to every parse of one archive, such as each volume of a set
/// whose headers are encrypted, and each distinct key is derived once.
/// A cache holds derived keys and copies of the passwords that made them
/// until it is dropped; never share one between unrelated archives or users.
#[derive(Default)]
pub struct KeyCache {
    #[cfg(feature = "encryption")]
    rar50: Slots<([u8; 16], u8), Rar50Keys>,
    #[cfg(feature = "encryption")]
    rar30: Slots<Option<[u8; 8]>, Rar30Cipher>,
    observer: Option<Arc<Observer>>,
}

impl std::fmt::Debug for KeyCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyCache")
            .field("observed", &self.observer.is_some())
            .finish_non_exhaustive()
    }
}

impl KeyCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Calls `observe` while this cache derives a RAR 5 key, from the thread
    /// that derives it, so a caller can show progress and stop a long
    /// derivation. Returning [`ControlFlow::Break`] stops it within about
    /// 4096 iterations; the call that needed the key then fails with
    /// [`crate::Error::Cancelled`], and the key is derived again if it is
    /// needed later. `observe` must be quick: it runs inside the derivation.
    ///
    /// The archive keeps the cache, so `observe` also sees derivations of its
    /// later reads; a caller that wants reports from parsing only can have it
    /// ignore them after the parse.
    pub fn with_observer(
        mut self,
        observe: impl Fn(KeyDerivationProgress) -> ControlFlow<()> + Send + Sync + 'static,
    ) -> Self {
        self.observer = Some(Arc::new(observe));
        self
    }
}

#[cfg(feature = "encryption")]
impl KeyCache {
    pub(crate) fn rar50(
        &self,
        password: &[u8],
        salt: [u8; 16],
        kdf_count: u8,
    ) -> Result<Rar50Keys> {
        self.rar50.get_or_derive(password, (salt, kdf_count), || {
            let mut observe = |done, total| match &self.observer {
                Some(observer) => observer(KeyDerivationProgress { done, total }),
                None => ControlFlow::Continue(()),
            };
            Rar50Keys::derive_observed(password, salt, kdf_count, &mut observe)
                .map_err(crate::rar50::map_rar50_crypto_error)
        })
    }

    /// A clone, so callers never share a CBC chain.
    pub(crate) fn rar30(&self, password: &[u8], salt: Option<[u8; 8]>) -> Result<Rar30Cipher> {
        self.rar30.get_or_derive(password, salt, || {
            Rar30Cipher::new(password, salt).map_err(crate::Error::from)
        })
    }
}

#[cfg(feature = "encryption")]
type Slot<V> = std::sync::Arc<std::sync::OnceLock<Result<V>>>;

#[cfg(feature = "encryption")]
type PasswordSlots<V> = Vec<(zeroize::Zeroizing<Vec<u8>>, Slot<V>)>;

#[cfg(feature = "encryption")]
struct Slots<K, V> {
    entries: std::sync::Mutex<std::collections::HashMap<K, PasswordSlots<V>>>,
}

#[cfg(feature = "encryption")]
impl<K, V> Default for Slots<K, V> {
    fn default() -> Self {
        Self {
            entries: std::sync::Mutex::default(),
        }
    }
}

#[cfg(feature = "encryption")]
impl<K: std::hash::Hash + Eq, V: Clone> Slots<K, V> {
    fn get_or_derive(
        &self,
        password: &[u8],
        key: K,
        derive: impl FnOnce() -> Result<V>,
    ) -> Result<V> {
        // Only lookup is serialized. Slots stay at fixed addresses, so growing
        // the map moves pointers rather than leaving key copies in old storage.
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| std::io::Error::other("key cache lock poisoned"))?;
        let passwords = entries.entry(key).or_default();
        let slot = match passwords
            .iter()
            .find(|(known, _)| known.as_slice() == password)
        {
            Some((_, slot)) => slot.clone(),
            None => {
                let slot = Slot::default();
                passwords.push((zeroize::Zeroizing::new(password.to_vec()), slot.clone()));
                slot
            }
        };
        drop(entries);
        let result = slot.get_or_init(derive).clone();
        if matches!(result, Err(crate::Error::Cancelled)) {
            // A stopped derivation is not an answer: the next call derives.
            let mut entries = self
                .entries
                .lock()
                .map_err(|_| std::io::Error::other("key cache lock poisoned"))?;
            for passwords in entries.values_mut() {
                passwords.retain(|(_, known)| !Arc::ptr_eq(known, &slot));
            }
        }
        result
    }
}
