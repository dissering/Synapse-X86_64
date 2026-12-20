//! Register/PC indexes for compiler metadata. Original ordinals are retained:
//! overlapping ranges must keep the same ambiguity and first-hint semantics.

#[derive(Clone, Copy)]
struct Range {
    start: usize,
    end: usize,
    ordinal: usize,
}

#[derive(Default)]
struct Register {
    ranges: Vec<Range>,
    // Complete binary tree of maximum exclusive ends. It skips expired
    // subtrees even when a long enclosing range overlaps many short ranges.
    max_end: Vec<usize>,
    leaves: usize,
}

#[derive(Default)]
pub(crate) struct RegisterRanges {
    registers: Vec<Register>,
}

impl RegisterRanges {
    pub fn new(ranges: impl IntoIterator<Item = (u8, usize, usize)>) -> Self {
        let mut index = Self::default();
        for (ordinal, (register, start, end)) in ranges.into_iter().enumerate() {
            let register = usize::from(register);
            index.registers.resize_with(index.registers.len().max(register + 1), Register::default);
            index.registers[register].ranges.push(Range { start, end, ordinal });
        }
        for register in &mut index.registers {
            if register.ranges.is_empty() { continue; }
            register.ranges.sort_unstable_by_key(|range| (range.start, range.ordinal));
            register.leaves = register.ranges.len().next_power_of_two();
            register.max_end = vec![0; register.leaves * 2];
            for (i, range) in register.ranges.iter().enumerate() {
                register.max_end[register.leaves + i] = range.end;
            }
            for i in (1..register.leaves).rev() {
                register.max_end[i] = register.max_end[i * 2].max(register.max_end[i * 2 + 1]);
            }
        }
        index
    }

    pub fn register_count(&self) -> usize { self.registers.len() }

    /// Append the source ordinals of all ranges containing `pc`.
    pub fn covering(&self, register: u8, pc: usize, out: &mut Vec<usize>) {
        let Some(register) = self.registers.get(usize::from(register)) else { return; };
        if register.ranges.is_empty() { return; }
        let prefix = register.ranges.partition_point(|range| range.start <= pc);
        register.covering(1, 0, register.leaves, prefix, pc, out);
    }

    /// An initializer at `after` reaches ranges starting no later than the
    /// next write (or block end); starts equal to the write itself are excluded.
    pub fn starting_after_through(&self, register: u8, after: usize, through: usize, out: &mut Vec<usize>) {
        if after >= through { return; }
        let Some(register) = self.registers.get(usize::from(register)) else { return; };
        let begin = register.ranges.partition_point(|range| range.start <= after);
        let end = register.ranges.partition_point(|range| range.start <= through);
        out.extend(register.ranges[begin..end].iter().map(|range| range.ordinal));
    }
}

impl Register {
    fn covering(&self, node: usize, start: usize, end: usize, prefix: usize, pc: usize, out: &mut Vec<usize>) {
        if start >= prefix || self.max_end[node] <= pc { return; }
        if end - start == 1 {
            out.push(self.ranges[start].ordinal);
        } else {
            let middle = start + (end - start) / 2;
            self.covering(node * 2, start, middle, prefix, pc, out);
            self.covering(node * 2 + 1, middle, end, prefix, pc, out);
        }
    }
}

