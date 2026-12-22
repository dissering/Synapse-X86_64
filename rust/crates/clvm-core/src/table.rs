//! Table engine, mirroring `clvm::GCTable` and its array/hash split.

use std::collections::HashMap;
use std::mem::size_of;

use crate::gc::GcRef;
use crate::value::{Value, ValueKey};

/// One hashed table entry, mirroring `clvm::HashEntry`.
#[derive(Clone, Copy, Debug, Default)]
pub struct HashEntry {
    /// Key.
    pub key: Value,
    /// Value.
    pub val: Value,
    /// False once the entry has been deleted.
    pub alive: bool,
}

/// Array-index conversion, mirroring the C++ `isArrayIndex` helper.
///
/// A key is an array index when it is a finite integral number >= 1 that fits
/// comfortably in `size_t`.
fn is_array_index(k: Value) -> Option<usize> {
    let Value::Number(n) = k else { return None };
    if n.is_nan() || n.is_infinite() || n < 1.0 {
        return None;
    }
    let fl = n.floor();
    if fl != n {
        return None;
    }
    // The C++ guard is against SIZE_MAX/2 so the one-based index cannot wrap.
    if fl > (usize::MAX / 2) as f64 {
        return None;
    }
    Some(fl as usize)
}

/// A table, mirroring `clvm::GCTable`.
#[derive(Debug, Default)]
pub struct GCTable {
    /// Dense one-based array part.
    pub array: Vec<Value>,
    /// Hashed part; entries are never physically removed so iterators stay valid.
    pub entries: Vec<HashEntry>,
    /// Live key -> entry index.
    pub index: HashMap<ValueKey, usize>,
    /// Optional metatable.
    pub metatable: Option<GcRef>,
    /// Immutable flag (`table.freeze`).
    pub frozen: bool,
    /// Read-only flag (`table.readonly`).
    pub readonly: bool,
}

impl GCTable {
    /// Empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Table with reserved capacity.
    pub fn with_capacity(narr: usize, nhash: usize) -> Self {
        Self {
            array: Vec::with_capacity(narr),
            entries: Vec::with_capacity(nhash),
            ..Self::default()
        }
    }

    /// Raw read, mirroring `GCTable::rawGet`.
    pub fn raw_get(&self, k: Value) -> Value {
        if k.is_nil() {
            return Value::Nil;
        }
        if let Some(idx1) = is_array_index(k) {
            if idx1 >= 1 && idx1 <= self.array.len() {
                return self.array[idx1 - 1];
            }
        }
        if self.index.is_empty() {
            return Value::Nil;
        }
        if let Some(&entry) = self.index.get(&ValueKey(k)) {
            let he = &self.entries[entry];
            if he.alive {
                return he.val;
            }
        }
        Value::Nil
    }

    /// Raw write, mirroring `GCTable::rawSet` including array/hash migration.
    pub fn raw_set(&mut self, k: Value, v: Value) {
        if k.is_nil() {
            return;
        }
        if let Value::Number(n) = k {
            if n.is_nan() {
                return;
            }
        }

        if let Some(idx1) = is_array_index(k) {
            if idx1 >= 1 && idx1 <= self.array.len() {
                self.array[idx1 - 1] = v;
                if v.is_nil() && idx1 == self.array.len() {
                    while self.array.last().is_some_and(|x| x.is_nil()) {
                        self.array.pop();
                    }
                }
                return;
            }
            if idx1 == self.array.len() + 1 && !v.is_nil() {
                self.array.push(v);
                return;
            }
            if idx1 <= std::cmp::max(64, self.array.len() * 2) && idx1 <= 1_048_576 {
                if v.is_nil() {
                    if self.index.is_empty() {
                        return;
                    }
                    if let Some(entry) = self.index.remove(&ValueKey(k)) {
                        self.entries[entry].val = Value::Nil;
                        self.entries[entry].alive = false;
                    }
                    return;
                }
                let old_size = self.array.len();
                self.array.resize(idx1, Value::Nil);
                self.array[idx1 - 1] = v;
                if !self.index.is_empty() {
                    for m in (old_size + 1)..=idx1 {
                        let mk = Value::Number(m as f64);
                        if let Some(entry) = self.index.remove(&ValueKey(mk)) {
                            let he = &mut self.entries[entry];
                            if m < idx1 && he.alive && !he.val.is_nil() {
                                self.array[m - 1] = he.val;
                            }
                            he.val = Value::Nil;
                            he.alive = false;
                        }
                    }
                }
                // Migrate consecutive integer keys from the hash part.
                loop {
                    let next_key = Value::Number((self.array.len() + 1) as f64);
                    let Some(entry) = self.index.get(&ValueKey(next_key)).copied() else {
                        break;
                    };
                    let he = &mut self.entries[entry];
                    if !he.alive || he.val.is_nil() {
                        self.index.remove(&ValueKey(next_key));
                        break;
                    }
                    let moved = he.val;
                    he.val = Value::Nil;
                    he.alive = false;
                    self.index.remove(&ValueKey(next_key));
                    self.array.push(moved);
                }
                return;
            }
        }

        if v.is_nil() {
            if self.index.is_empty() {
                return;
            }
            if let Some(entry) = self.index.remove(&ValueKey(k)) {
                self.entries[entry].val = Value::Nil;
                self.entries[entry].alive = false;
                if self.index.is_empty() {
                    self.entries.clear();
                }
            }
            return;
        }

        if let Some(&entry) = self.index.get(&ValueKey(k)) {
            self.entries[entry].val = v;
            self.entries[entry].alive = true;
            return;
        }

        let entry_idx = self.entries.len();
        self.entries.push(HashEntry {
            key: k,
            val: v,
            alive: true,
        });
        self.index.insert(ValueKey(k), entry_idx);
    }

    /// Length with Luau boundary semantics, mirroring `GCTable::length`.
    pub fn length(&self) -> usize {
        if !self.array.is_empty() && !self.array.last().is_some_and(|v| v.is_nil()) {
            let mut n = self.array.len();
            loop {
                let probe = self.raw_get(Value::Number((n + 1) as f64));
                if probe.is_nil() {
                    break;
                }
                n += 1;
            }
            return n;
        }
        let mut last_non_nil = 0usize;
        for (i, item) in self.array.iter().enumerate() {
            if !item.is_nil() {
                last_non_nil = i + 1;
            } else if last_non_nil > 0 {
                return last_non_nil;
            }
        }
        last_non_nil
    }

    /// Remove every array and hash entry.
    pub fn clear(&mut self) {
        self.array.clear();
        self.entries.clear();
        self.index.clear();
    }

    /// Next key/value pair after `cur_key`, mirroring `GCTable::nextKey`.
    pub fn next_key(&self, cur_key: Value) -> Option<(Value, Value)> {
        if cur_key.is_nil() {
            for (i, item) in self.array.iter().enumerate() {
                if !item.is_nil() {
                    return Some((Value::Number((i + 1) as f64), *item));
                }
            }
            for he in &self.entries {
                if he.alive && !he.val.is_nil() {
                    return Some((he.key, he.val));
                }
            }
            return None;
        }

        if let Some(arr_idx1) = is_array_index(cur_key) {
            if arr_idx1 >= 1 && arr_idx1 <= self.array.len() {
                for (i, item) in self.array.iter().enumerate().skip(arr_idx1) {
                    if !item.is_nil() {
                        return Some((Value::Number((i + 1) as f64), *item));
                    }
                }
                for he in &self.entries {
                    if he.alive && !he.val.is_nil() {
                        return Some((he.key, he.val));
                    }
                }
                return None;
            }
        }

        // Fast path: the key is still in the index.
        if let Some(&entry) = self.index.get(&ValueKey(cur_key)) {
            for he in self.entries.iter().skip(entry + 1) {
                if he.alive && !he.val.is_nil() {
                    return Some((he.key, he.val));
                }
            }
            return None;
        }

        // Fallback linear scan when curKey was deleted mid-iteration.
        for (i, he) in self.entries.iter().enumerate() {
            if he.key.raw_equal(cur_key) {
                for next in self.entries.iter().skip(i + 1) {
                    if next.alive && !next.val.is_nil() {
                        return Some((next.key, next.val));
                    }
                }
                return None;
            }
        }
        None
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<GCTable>()
            + self.array.capacity() * size_of::<Value>()
            + self.entries.capacity() * size_of::<HashEntry>()
            + self.index.capacity() * (size_of::<ValueKey>() + size_of::<usize>())
    }
}
