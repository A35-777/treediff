use serde::{Deserialize, Serialize};
use std::fmt;
use xxhash_rust::xxh3::xxh3_64;

/// Compact 32-bit symbol identifier into a [`StringInterner`].
/// `SymbolId::EMPTY` (0) always represents `""`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct SymbolId(pub u32);

impl SymbolId {
    pub const EMPTY: Self = Self(0);

    #[inline]
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Debug for SymbolId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Sym({})", self.0)
    }
}

#[derive(Clone, Copy)]
struct Entry {
    start: u32,
    len: u32,
    hash: u64,
}

/// Cache-friendly contiguous string interner backed by a single UTF-8 arena
/// and an open-addressing Robin-Hood/linear-probing hash index.
#[derive(Clone)]
pub struct StringInterner {
    buf: String,
    entries: Vec<Entry>,
    buckets: Vec<u32>, // u32::MAX means empty
}

impl Default for StringInterner {
    fn default() -> Self {
        Self::new()
    }
}

impl StringInterner {
    const EMPTY_BUCKET: u32 = u32::MAX;

    pub fn new() -> Self {
        Self::with_capacity(256, 2048)
    }

    pub fn with_capacity(symbols: usize, bytes: usize) -> Self {
        let cap = (symbols * 2).next_power_of_two().max(64);
        let mut s = Self {
            buf: String::with_capacity(bytes),
            entries: Vec::with_capacity(symbols),
            buckets: vec![Self::EMPTY_BUCKET; cap],
        };
        // Reserve SymbolId(0) == ""
        let id = s.intern("");
        debug_assert_eq!(id, SymbolId::EMPTY);
        s
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    pub fn resolve(&self, id: SymbolId) -> &str {
        let e = &self.entries[id.0 as usize];
        let start = e.start as usize;
        let end = start + e.len as usize;
        &self.buf[start..end]
    }

    #[inline]
    pub fn hash_of(&self, id: SymbolId) -> u64 {
        self.entries[id.0 as usize].hash
    }

    pub fn intern(&mut self, s: &str) -> SymbolId {
        let hash = xxh3_64(s.as_bytes());
        if (self.entries.len() + 1) * 10 >= self.buckets.len() * 7 {
            self.rehash();
        }
        let mask = self.buckets.len() - 1;
        let mut idx = (hash as usize) & mask;
        loop {
            let slot = self.buckets[idx];
            if slot == Self::EMPTY_BUCKET {
                let id = self.entries.len() as u32;
                let start = self.buf.len() as u32;
                let len = s.len() as u32;
                self.buf.push_str(s);
                self.entries.push(Entry { start, len, hash });
                self.buckets[idx] = id;
                return SymbolId(id);
            }
            let e = &self.entries[slot as usize];
            if e.hash == hash && e.len as usize == s.len() {
                let st = e.start as usize;
                if &self.buf[st..st + e.len as usize] == s {
                    return SymbolId(slot);
                }
            }
            idx = (idx + 1) & mask;
        }
    }

    fn rehash(&mut self) {
        let new_cap = (self.buckets.len() * 2).max(64);
        let mask = new_cap - 1;
        let mut new_buckets = vec![Self::EMPTY_BUCKET; new_cap];
        for (id, e) in self.entries.iter().enumerate() {
            let mut idx = (e.hash as usize) & mask;
            while new_buckets[idx] != Self::EMPTY_BUCKET {
                idx = (idx + 1) & mask;
            }
            new_buckets[idx] = id as u32;
        }
        self.buckets = new_buckets;
    }
}
