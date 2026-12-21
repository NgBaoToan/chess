//! Transposition table: a fixed-size, always-allocated hash table of search results.

use crate::types::Move;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Bound {
    None = 0,
    Exact = 1,
    Lower = 2,
    Upper = 3,
}

#[derive(Copy, Clone, Debug)]
pub struct Entry {
    pub key: u64,
    pub mv: Move,
    pub score: i16,
    pub eval: i16,
    pub depth: i8,
    pub bound: Bound,
    pub age: u8,
}

const EMPTY: Entry = Entry { key: 0, mv: Move::NULL, score: 0, eval: 0, depth: 0, bound: Bound::None, age: 0 };

pub struct TranspositionTable {
    entries: Vec<Entry>,
    mask: usize,
    age: u8,
}

impl TranspositionTable {
    /// Creates a table using about `mb` megabytes (rounded down to a power of two entries).
    pub fn new(mb: usize) -> TranspositionTable {
        let bytes = mb.max(1) * 1024 * 1024;
        let n = (bytes / core::mem::size_of::<Entry>()).max(1024);
        let n = 1usize << (usize::BITS - 1 - n.leading_zeros());
        TranspositionTable { entries: vec![EMPTY; n], mask: n - 1, age: 0 }
    }

    pub fn clear(&mut self) {
        self.entries.fill(EMPTY);
        self.age = 0;
    }

    pub fn new_search(&mut self) {
        self.age = self.age.wrapping_add(1);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    pub fn probe(&self, key: u64) -> Option<Entry> {
        let e = self.entries[key as usize & self.mask];
        if e.bound != Bound::None && e.key == key { Some(e) } else { None }
    }

    #[inline]
    pub fn store(&mut self, key: u64, mv: Move, score: i32, eval: i32, depth: i32, bound: Bound) {
        let slot = &mut self.entries[key as usize & self.mask];
        // Replace when: empty, different position from an older search, or the new
        // entry is at least as deep. Keep an existing best move if none is given.
        let replace = slot.bound == Bound::None
            || slot.age != self.age
            || slot.key != key
            || depth as i8 + 2 >= slot.depth
            || bound == Bound::Exact;
        if !replace {
            return;
        }
        let mv = if mv.is_null() && slot.key == key { slot.mv } else { mv };
        *slot = Entry {
            key,
            mv,
            score: score.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            eval: eval.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            depth: depth.clamp(-1, 127) as i8,
            bound,
            age: self.age,
        };
    }

    /// Approximate fill rate in permille (UCI `hashfull`).
    pub fn hashfull(&self) -> u32 {
        let sample = self.entries.len().min(1000);
        let used = self.entries[..sample].iter().filter(|e| e.bound != Bound::None && e.age == self.age).count();
        (used * 1000 / sample) as u32
    }
}
