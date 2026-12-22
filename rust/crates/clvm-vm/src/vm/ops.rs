//! Table access, metamethod operations and arithmetic, mirroring the
//! corresponding `VM` methods in `vm.cpp`.

use clvm_core::{Op, Value, Vec3};

use crate::vm::{VmResult, MAX_META_CHAIN, VM};

/// Vector pseudo-properties, shared by the plain and relay paths.
pub(crate) fn vector_property(vec: Vec3, prop: &[u8]) -> Option<Value> {
    match prop {
        b"x" | b"X" => Some(Value::Number(vec.x as f64)),
        b"y" | b"Y" => Some(Value::Number(vec.y as f64)),
        b"z" | b"Z" => Some(Value::Number(vec.z as f64)),
        b"magnitude" | b"Magnitude" => Some(Value::Number(
            ((vec.x as f64) * vec.x as f64
                + (vec.y as f64) * vec.y as f64
                + (vec.z as f64) * vec.z as f64)
                .sqrt(),
        )),
        b"unit" | b"Unit" => {
            let len = (vec.x * vec.x + vec.y * vec.y + vec.z * vec.z).sqrt();
            if len > 0.0 {
                Some(Value::Vector(Vec3::new(
                    vec.x / len,
                    vec.y / len,
                    vec.z / len,
                )))
            } else {
                Some(Value::Vector(Vec3::new(0.0, 0.0, 0.0)))
            }
        }
        _ => None,
    }
}

/// Luau floor division.
pub(crate) fn floor_div(a: f64, b: f64) -> f64 {
    (a / b).floor()
}

/// Luau modulo (sign follows the divisor).
pub(crate) fn luau_mod(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return f64::NAN;
    }
    let mut r = a % b;
    if (r > 0.0 && b < 0.0) || (r < 0.0 && b > 0.0) {
        r += b;
    }
    r
}

impl VM<'_> {
    /// Bytes of a string value, if it is one.
    pub(crate) fn string_value(&self, v: Value) -> Option<Vec<u8>> {
        match v {
            Value::String(s) => self.state.string_bytes(s).map(|b| b.to_vec()),
            _ => None,
        }
    }

    /// `VM::getTable`: index with `__index` chain support.
    pub fn get_table(&mut self, co: clvm_core::GcRef, obj: Value, key: Value) -> VmResult<Value> {
        let mut cur = obj;
        for _ in 0..MAX_META_CHAIN {
            if let Value::Table(t) = cur {
                let v = self.state.table_get(t, key);
                if !v.is_nil() {
                    return Ok(v);
                }
                let Some(mt) = self.state.table(t).and_then(|t| t.metatable) else {
                    return Ok(Value::Nil);
                };
                let idx_mm = self
                    .state
                    .tm_index
                    .map(|tm| self.state.table_get(mt, Value::String(tm)))
                    .unwrap_or(Value::Nil);
                if idx_mm.is_nil() {
                    return Ok(Value::Nil);
                }
                if idx_mm.is_callable() {
                    let res = self.call_value(Some(co), idx_mm, &[cur, key], 1)?;
                    return Ok(res.first().copied().unwrap_or(Value::Nil));
                }
                if idx_mm.is_tab() {
                    cur = idx_mm;
                    continue;
                }
                let res = self.call_value(Some(co), idx_mm, &[cur, key], 1)?;
                return Ok(res.first().copied().unwrap_or(Value::Nil));
            }

            if let Value::Vector(vec) = cur {
                if let Some(prop) = self.string_value(key) {
                    if let Some(v) = vector_property(vec, &prop) {
                        return Ok(v);
                    }
                }
            }

            let idx_mm = self
                .state
                .tm_index
                .map(|tm| self.state.get_metamethod(cur, tm))
                .unwrap_or(Value::Nil);
            if !idx_mm.is_nil() {
                if idx_mm.is_tab() {
                    cur = idx_mm;
                    continue;
                }
                let res = self.call_value(Some(co), idx_mm, &[cur, key], 1)?;
                return Ok(res.first().copied().unwrap_or(Value::Nil));
            }

            let key_text = self.value_to_string_lossy(co, key)?;
            return self.raise(
                Some(co),
                format!(
                    "attempt to index {} with '{}'",
                    self.state.type_name(cur),
                    key_text
                ),
                1,
            );
        }
        self.raise(Some(co), "'__index' chain too long; possible loop", 1)
    }

    /// `VM::setTable`: assign with `__newindex` chain support.
    pub fn set_table(
        &mut self,
        co: clvm_core::GcRef,
        obj: Value,
        key: Value,
        val: Value,
    ) -> VmResult<()> {
        let mut cur = obj;
        for _ in 0..MAX_META_CHAIN {
            if let Value::Table(t) = cur {
                if key.is_nil() {
                    return self.raise(Some(co), "table index is nil", 1);
                }
                if let Value::Number(n) = key {
                    if n.is_nan() {
                        return self.raise(Some(co), "table index is NaN", 1);
                    }
                }

                let existing = self.state.table_get(t, key);
                if !existing.is_nil() {
                    let (frozen, readonly) = self
                        .state
                        .table(t)
                        .map_or((false, false), |t| (t.frozen, t.readonly));
                    if frozen || readonly {
                        return self.raise(Some(co), "attempt to modify a readonly table", 1);
                    }
                    self.state.table_set(t, key, val);
                    self.state.write_barrier_val(t, key);
                    self.state.write_barrier_val(t, val);
                    return Ok(());
                }

                if let Some(mt) = self.state.table(t).and_then(|t| t.metatable) {
                    let new_idx = self
                        .state
                        .tm_new_index
                        .map(|tm| self.state.table_get(mt, Value::String(tm)))
                        .unwrap_or(Value::Nil);
                    if !new_idx.is_nil() {
                        if new_idx.is_tab() {
                            cur = new_idx;
                            continue;
                        }
                        self.call_value(Some(co), new_idx, &[cur, key, val], 0)?;
                        return Ok(());
                    }
                }

                let (frozen, readonly) = self
                    .state
                    .table(t)
                    .map_or((false, false), |t| (t.frozen, t.readonly));
                if frozen || readonly {
                    return self.raise(Some(co), "attempt to modify a readonly table", 1);
                }
                self.state.table_set(t, key, val);
                self.state.write_barrier_val(t, key);
                self.state.write_barrier_val(t, val);
                return Ok(());
            }

            let new_idx = self
                .state
                .tm_new_index
                .map(|tm| self.state.get_metamethod(cur, tm))
                .unwrap_or(Value::Nil);
            if !new_idx.is_nil() {
                if new_idx.is_tab() {
                    cur = new_idx;
                    continue;
                }
                self.call_value(Some(co), new_idx, &[cur, key, val], 0)?;
                return Ok(());
            }

            let key_text = self.value_to_string_lossy(co, key)?;
            return self.raise(
                Some(co),
                format!(
                    "attempt to index {} with '{}'",
                    self.state.type_name(cur),
                    key_text
                ),
                1,
            );
        }
        self.raise(Some(co), "'__newindex' chain too long; possible loop", 1)
    }

    /// `VM::getLength`.
    pub fn get_length(&mut self, co: clvm_core::GcRef, obj: Value) -> VmResult<Value> {
        match obj {
            Value::String(s) => {
                return Ok(Value::Number(
                    self.state.string_bytes(s).map_or(0, |b| b.len()) as f64,
                ))
            }
            Value::Buffer(b) => {
                return Ok(Value::Number(
                    self.state.buffer(b).map_or(0, |b| b.bytes.len()) as f64,
                ))
            }
            _ => {}
        }

        let len_mm = self
            .state
            .tm_len
            .map(|tm| self.state.get_metamethod(obj, tm))
            .unwrap_or(Value::Nil);
        if !len_mm.is_nil() {
            let res = self.call_value(Some(co), len_mm, &[obj], 1)?;
            return Ok(res.first().copied().unwrap_or(Value::Nil));
        }

        if let Value::Table(t) = obj {
            return Ok(Value::Number(
                self.state.table(t).map_or(0, |t| t.length()) as f64
            ));
        }

        self.raise(
            Some(co),
            format!(
                "attempt to get length of a {} value",
                self.state.type_name(obj)
            ),
            1,
        )
    }

    /// `VM::concatRange`: concatenate stack registers with `__concat`.
    pub fn concat_range(
        &mut self,
        co: clvm_core::GcRef,
        first_abs: usize,
        last_abs: usize,
    ) -> VmResult<Value> {
        if first_abs > last_abs {
            let empty = self.state.intern_str("");
            return Ok(Value::String(empty));
        }

        let all_primitive = (first_abs..=last_abs)
            .all(|i| matches!(self.get(co, i), Value::String(_) | Value::Number(_)));

        if all_primitive {
            let mut combined: Vec<u8> = Vec::new();
            for i in first_abs..=last_abs {
                match self.get(co, i) {
                    Value::String(s) => {
                        if let Some(bytes) = self.state.string_bytes(s) {
                            combined.extend_from_slice(bytes);
                        }
                    }
                    Value::Number(n) => {
                        combined.extend_from_slice(Self::format_number(n).as_bytes())
                    }
                    _ => {}
                }
            }
            let s = self.state.intern_string(&combined);
            return Ok(Value::String(s));
        }

        // Right-to-left fold supporting __concat.
        let mut acc = self.get(co, last_abs);
        let mut idx = last_abs;
        while idx > first_abs {
            let lhs = self.get(co, idx - 1);
            let lhs_prim = matches!(lhs, Value::String(_) | Value::Number(_));
            let acc_prim = matches!(acc, Value::String(_) | Value::Number(_));
            if lhs_prim && acc_prim {
                let mut bytes: Vec<u8> = Vec::new();
                match lhs {
                    Value::String(s) => {
                        if let Some(b) = self.state.string_bytes(s) {
                            bytes.extend_from_slice(b);
                        }
                    }
                    Value::Number(n) => bytes.extend_from_slice(Self::format_number(n).as_bytes()),
                    _ => {}
                }
                match acc {
                    Value::String(s) => {
                        if let Some(b) = self.state.string_bytes(s) {
                            bytes.extend_from_slice(b);
                        }
                    }
                    Value::Number(n) => bytes.extend_from_slice(Self::format_number(n).as_bytes()),
                    _ => {}
                }
                let s = self.state.intern_string(&bytes);
                acc = Value::String(s);
                idx -= 1;
                continue;
            }
            let mut mm = self
                .state
                .tm_concat
                .map(|tm| self.state.get_metamethod(lhs, tm))
                .unwrap_or(Value::Nil);
            if mm.is_nil() {
                mm = self
                    .state
                    .tm_concat
                    .map(|tm| self.state.get_metamethod(acc, tm))
                    .unwrap_or(Value::Nil);
            }
            if !mm.is_nil() {
                let res = self.call_value(Some(co), mm, &[lhs, acc], 1)?;
                acc = res.first().copied().unwrap_or(Value::Nil);
                idx -= 1;
                continue;
            }
            return self.raise(
                Some(co),
                format!(
                    "attempt to concatenate {} with {}",
                    self.state.type_name(lhs),
                    self.state.type_name(acc)
                ),
                1,
            );
        }
        Ok(acc)
    }

    /// `VM::equalValues`.
    pub fn equal_values(&mut self, co: clvm_core::GcRef, a: Value, b: Value) -> VmResult<bool> {
        if a.val_type() != b.val_type() {
            return Ok(false);
        }
        if a.raw_equal(b) {
            return Ok(true);
        }
        if a.is_tab() || a.is_udata() {
            let mm1 = self
                .state
                .tm_eq
                .map(|tm| self.state.get_metamethod(a, tm))
                .unwrap_or(Value::Nil);
            let mm2 = self
                .state
                .tm_eq
                .map(|tm| self.state.get_metamethod(b, tm))
                .unwrap_or(Value::Nil);
            let mm = if !mm1.is_nil() { mm1 } else { mm2 };
            if !mm.is_nil() {
                let res = self.call_value(Some(co), mm, &[a, b], 1)?;
                return Ok(res.first().is_some_and(|v| v.truthy()));
            }
        }
        Ok(false)
    }

    /// `VM::lessThan`.
    pub fn less_than(&mut self, co: clvm_core::GcRef, a: Value, b: Value) -> VmResult<bool> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => return Ok(x < y),
            (Value::String(x), Value::String(y)) => {
                let xb = self.state.string_bytes(x).unwrap_or(&[]).to_vec();
                let yb = self.state.string_bytes(y).unwrap_or(&[]).to_vec();
                return Ok(xb < yb);
            }
            _ => {}
        }
        let mut mm = self
            .state
            .tm_lt
            .map(|tm| self.state.get_metamethod(a, tm))
            .unwrap_or(Value::Nil);
        if mm.is_nil() {
            mm = self
                .state
                .tm_lt
                .map(|tm| self.state.get_metamethod(b, tm))
                .unwrap_or(Value::Nil);
        }
        if !mm.is_nil() {
            let res = self.call_value(Some(co), mm, &[a, b], 1)?;
            return Ok(res.first().is_some_and(|v| v.truthy()));
        }
        self.raise(
            Some(co),
            format!(
                "attempt to compare {} < {}",
                self.state.type_name(a),
                self.state.type_name(b)
            ),
            1,
        )
    }

    /// `VM::lessEqual`, with the `not (b < a)` fallback.
    pub fn less_equal(&mut self, co: clvm_core::GcRef, a: Value, b: Value) -> VmResult<bool> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => return Ok(x <= y),
            (Value::String(x), Value::String(y)) => {
                let xb = self.state.string_bytes(x).unwrap_or(&[]).to_vec();
                let yb = self.state.string_bytes(y).unwrap_or(&[]).to_vec();
                return Ok(xb <= yb);
            }
            _ => {}
        }
        let mut mm = self
            .state
            .tm_le
            .map(|tm| self.state.get_metamethod(a, tm))
            .unwrap_or(Value::Nil);
        if mm.is_nil() {
            mm = self
                .state
                .tm_le
                .map(|tm| self.state.get_metamethod(b, tm))
                .unwrap_or(Value::Nil);
        }
        if !mm.is_nil() {
            let res = self.call_value(Some(co), mm, &[a, b], 1)?;
            return Ok(res.first().is_some_and(|v| v.truthy()));
        }
        let mut lt_mm = self
            .state
            .tm_lt
            .map(|tm| self.state.get_metamethod(b, tm))
            .unwrap_or(Value::Nil);
        if lt_mm.is_nil() {
            lt_mm = self
                .state
                .tm_lt
                .map(|tm| self.state.get_metamethod(a, tm))
                .unwrap_or(Value::Nil);
        }
        if !lt_mm.is_nil() {
            let res = self.call_value(Some(co), lt_mm, &[b, a], 1)?;
            return Ok(res.first().is_none_or(|v| !v.truthy()));
        }
        self.raise(
            Some(co),
            format!(
                "attempt to compare {} <= {}",
                self.state.type_name(a),
                self.state.type_name(b)
            ),
            1,
        )
    }

    /// `VM::evalUnaryMinus`.
    pub fn eval_unary_minus(&mut self, co: clvm_core::GcRef, v: Value) -> VmResult<Value> {
        if let Some(n) = self.try_coerce_number(v) {
            return Ok(Value::Number(-n));
        }
        if let Value::Vector(vec) = v {
            return Ok(Value::Vector(Vec3::new(-vec.x, -vec.y, -vec.z)));
        }
        let mm = self
            .state
            .tm_unm
            .map(|tm| self.state.get_metamethod(v, tm))
            .unwrap_or(Value::Nil);
        if !mm.is_nil() {
            let res = self.call_value(Some(co), mm, &[v, v], 1)?;
            return Ok(res.first().copied().unwrap_or(Value::Nil));
        }
        self.raise(
            Some(co),
            format!(
                "attempt to perform arithmetic (unm) on {}",
                self.state.type_name(v)
            ),
            1,
        )
    }

    /// Vector arithmetic shared by the plain and relay paths.
    fn vector_arith(op: Op, lhs: Value, rhs: Value) -> Option<Value> {
        match (lhs, rhs) {
            (Value::Vector(a), Value::Vector(b)) => match op {
                Op::Add => Some(Value::Vector(Vec3::new(a.x + b.x, a.y + b.y, a.z + b.z))),
                Op::Sub => Some(Value::Vector(Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z))),
                Op::Mul => Some(Value::Vector(Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z))),
                Op::Div => Some(Value::Vector(Vec3::new(a.x / b.x, a.y / b.y, a.z / b.z))),
                Op::IDiv => Some(Value::Vector(Vec3::new(
                    (a.x / b.x).floor(),
                    (a.y / b.y).floor(),
                    (a.z / b.z).floor(),
                ))),
                _ => None,
            },
            (Value::Vector(a), Value::Number(n)) => {
                let s = n as f32;
                match op {
                    Op::Mul => Some(Value::Vector(Vec3::new(a.x * s, a.y * s, a.z * s))),
                    Op::Div => Some(Value::Vector(Vec3::new(a.x / s, a.y / s, a.z / s))),
                    Op::IDiv => Some(Value::Vector(Vec3::new(
                        (a.x / s).floor(),
                        (a.y / s).floor(),
                        (a.z / s).floor(),
                    ))),
                    _ => None,
                }
            }
            (Value::Number(n), Value::Vector(b)) => {
                let s = n as f32;
                match op {
                    Op::Mul => Some(Value::Vector(Vec3::new(s * b.x, s * b.y, s * b.z))),
                    Op::Div => Some(Value::Vector(Vec3::new(s / b.x, s / b.y, s / b.z))),
                    Op::IDiv => Some(Value::Vector(Vec3::new(
                        (s / b.x).floor(),
                        (s / b.y).floor(),
                        (s / b.z).floor(),
                    ))),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Metamethod name and description for an arithmetic opcode.
    pub(crate) fn arith_metamethod(&self, op: Op) -> (Option<clvm_core::GcRef>, &'static str) {
        match op {
            Op::Add => (self.state.tm_add, "add"),
            Op::Sub => (self.state.tm_sub, "sub"),
            Op::Mul => (self.state.tm_mul, "mul"),
            Op::Div => (self.state.tm_div, "div"),
            Op::IDiv => (self.state.tm_idiv, "idiv"),
            Op::Mod => (self.state.tm_mod, "mod"),
            Op::Pow => (self.state.tm_pow, "pow"),
            _ => (None, "arithmetic"),
        }
    }

    /// `VM::evalArith`.
    pub fn eval_arith(
        &mut self,
        co: clvm_core::GcRef,
        op: Op,
        lhs: Value,
        rhs: Value,
    ) -> VmResult<Value> {
        if lhs.is_vec() || rhs.is_vec() {
            if let Some(v) = Self::vector_arith(op, lhs, rhs) {
                return Ok(v);
            }
        }

        if let (Some(a), Some(b)) = (self.try_coerce_number(lhs), self.try_coerce_number(rhs)) {
            match op {
                Op::Add => return Ok(Value::Number(a + b)),
                Op::Sub => return Ok(Value::Number(a - b)),
                Op::Mul => return Ok(Value::Number(a * b)),
                Op::Div => return Ok(Value::Number(a / b)),
                Op::IDiv => return Ok(Value::Number(floor_div(a, b))),
                Op::Mod => return Ok(Value::Number(luau_mod(a, b))),
                Op::Pow => return Ok(Value::Number(a.powf(b))),
                _ => {}
            }
        }

        let (tm_name, op_desc) = self.arith_metamethod(op);
        if let Some(tm) = tm_name {
            let mut mm = self.state.get_metamethod(lhs, tm);
            if mm.is_nil() {
                mm = self.state.get_metamethod(rhs, tm);
            }
            if !mm.is_nil() {
                let res = self.call_value(Some(co), mm, &[lhs, rhs], 1)?;
                return Ok(res.first().copied().unwrap_or(Value::Nil));
            }
        }

        self.raise(
            Some(co),
            format!(
                "attempt to perform arithmetic ({}) on {} and {}",
                op_desc,
                self.state.type_name(lhs),
                self.state.type_name(rhs)
            ),
            1,
        )
    }
}
