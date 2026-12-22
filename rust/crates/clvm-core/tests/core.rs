//! Unit tests for the core value, table and GC model.

use clvm_core::{
    format_number, opcode_name, value_hash, GCPhase, GcData, Op, UserdataPayload, VMState, ValType,
    Value, ValueKey, Vec3,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::Hash;

fn table_with(vm: &mut VMState, pairs: &[(Value, Value)]) -> clvm_core::GcRef {
    let t = vm.new_table(0, 0);
    for (k, v) in pairs {
        vm.table_mut(t).unwrap().raw_set(*k, *v);
    }
    t
}

#[test]
fn value_tags_and_truthiness() {
    assert_eq!(Value::Nil.val_type(), ValType::Nil);
    assert_eq!(Value::Boolean(true).val_type(), ValType::Boolean);
    assert_eq!(Value::Number(1.0).val_type(), ValType::Number);
    assert!(Value::String(clvm_core::GcRef::new(1, 0)).is_gc_object());
    assert!(!Value::Vector(Vec3::default()).is_gc_object());
    assert!(!Value::Nil.truthy());
    assert!(!Value::Boolean(false).truthy());
    assert!(Value::Boolean(true).truthy());
    assert!(Value::Number(0.0).truthy());
}

#[test]
fn value_raw_equality_matches_cpp() {
    assert!(Value::Nil.raw_equal(Value::Nil));
    assert!(!Value::Nil.raw_equal(Value::Boolean(false)));
    assert!(Value::Number(1.0).raw_equal(Value::Number(1.0)));
    assert!(Value::Number(0.0).raw_equal(Value::Number(-0.0)));
    assert!(!Value::Number(f64::NAN).raw_equal(Value::Number(f64::NAN)));
    assert!(
        Value::Vector(Vec3::new(1.0, 2.0, 3.0)).raw_equal(Value::Vector(Vec3::new(1.0, 2.0, 3.0)))
    );
    let a = Value::Table(clvm_core::GcRef::new(7, 2));
    assert!(a.raw_equal(a));
    assert!(!a.raw_equal(Value::Table(clvm_core::GcRef::new(8, 2))));
}

#[test]
fn value_hashes_agree_with_equality() {
    let pairs = [
        (Value::Nil, Value::Nil),
        (Value::Boolean(true), Value::Boolean(true)),
        (Value::Number(0.0), Value::Number(-0.0)),
        (
            Value::Vector(Vec3::new(1.0, -0.0, 2.0)),
            Value::Vector(Vec3::new(1.0, 0.0, 2.0)),
        ),
    ];
    for (a, b) in pairs {
        assert!(a.raw_equal(b));
        assert_eq!(value_hash(&a), value_hash(&b));
    }
}

#[test]
fn value_key_works_in_hash_map() {
    let mut map = std::collections::HashMap::new();
    map.insert(ValueKey(Value::Number(1.0)), "one");
    map.insert(ValueKey(Value::Number(0.0)), "zero");
    assert_eq!(map.get(&ValueKey(Value::Number(1.0))), Some(&"one"));
    assert_eq!(map.get(&ValueKey(Value::Number(-0.0))), Some(&"zero"));
    let mut h = DefaultHasher::new();
    ValueKey(Value::Number(1.0)).hash(&mut h);
}

#[test]
fn opcode_names_roundtrip() {
    for (i, op) in Op::ALL.iter().enumerate() {
        assert_eq!(op.to_u8() as usize, i);
        assert_eq!(Op::from_u8(i as u8), Some(*op));
        assert_ne!(opcode_name(*op), "UNKNOWN");
    }
    assert_eq!(Op::from_u8(255), None);
}

#[test]
fn table_array_and_hash_parts() {
    let mut vm = VMState::new();
    let a = Value::Number(10.0);
    let b = Value::Number(20.0);
    let t = table_with(&mut vm, &[(Value::Number(1.0), a), (Value::Number(2.0), b)]);
    let tab = vm.table_mut(t).unwrap();
    assert_eq!(tab.array, vec![a, b]);
    assert_eq!(tab.length(), 2);
    assert_eq!(tab.raw_get(Value::Number(1.0)), a);
    assert_eq!(tab.raw_get(Value::Number(3.0)), Value::Nil);

    tab.raw_set(Value::Number(5.0), a);
    assert_eq!(tab.array.len(), 5);
    assert_eq!(tab.raw_get(Value::Number(5.0)), a);
    // Filling 3 and 4 migrates nothing: they are plain array writes.
    tab.raw_set(Value::Number(3.0), b);
    tab.raw_set(Value::Number(4.0), b);
    assert_eq!(tab.length(), 5);

    // Popping trailing nils.
    tab.raw_set(Value::Number(5.0), Value::Nil);
    assert_eq!(tab.array.len(), 4);

    // String keys go to the hash part.
    let key = vm.intern_str("hello");
    {
        let tab = vm.table_mut(t).unwrap();
        tab.raw_set(Value::String(key), a);
        assert_eq!(tab.raw_get(Value::String(key)), a);
        assert_eq!(tab.entries.len(), 1);
        // Deleting the last hash key clears the entries vector.
        tab.raw_set(Value::String(key), Value::Nil);
        assert!(tab.entries.is_empty());
    }
}

#[test]
fn table_migrates_hash_entries_into_array() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    let v1 = Value::Number(111.0);
    let v2 = Value::Number(222.0);
    {
        let tab = vm.table_mut(t).unwrap();
        // Index 2 with an empty array part resizes the array to two nils.
        tab.raw_set(Value::Number(2.0), v2);
        assert_eq!(tab.array, vec![Value::Nil, v2]);
        // A hash entry at 1 then migrates into the array.
        tab.raw_set(Value::Number(1.0), v1);
        assert_eq!(tab.array, vec![v1, v2]);
    }
}

#[test]
fn table_hash_migration_loop() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    let later = Value::Number(66.0);
    let marker = Value::Number(7.0);
    {
        let tab = vm.table_mut(t).unwrap();
        // Key 66 exceeds max(64, 0) so it lands in the hash part.
        tab.raw_set(later, marker);
        assert_eq!(tab.entries.len(), 1);
        for i in 1..=65 {
            tab.raw_set(Value::Number(i as f64), Value::Number(i as f64));
        }
        assert_eq!(tab.array.len(), 65);
        // Growing to 67 resizes the array over key 66, which migrates out of
        // the hash part in the resize loop.
        tab.raw_set(Value::Number(67.0), Value::Number(67.0));
    }
    let tab = vm.table_mut(t).unwrap();
    assert_eq!(tab.array.len(), 67);
    assert_eq!(tab.array[65], marker);
    assert!(tab.index.is_empty());
}

#[test]
fn table_length_with_holes() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    let tab = vm.table_mut(t).unwrap();
    tab.raw_set(Value::Number(1.0), Value::Number(1.0));
    tab.raw_set(Value::Number(2.0), Value::Number(2.0));
    tab.raw_set(Value::Number(4.0), Value::Number(4.0));
    // The C++ length() trusts a non-nil array back, so a hole before it is
    // not observed.
    assert_eq!(tab.length(), 4);
    tab.raw_set(Value::Number(3.0), Value::Number(3.0));
    assert_eq!(tab.length(), 4);
    // A trailing nil shortens the array, then the boundary search runs.
    tab.raw_set(Value::Number(4.0), Value::Nil);
    assert_eq!(tab.length(), 3);
}

#[test]
fn table_next_key_iterates_array_then_hash() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    let k = vm.intern_str("k");
    {
        let tab = vm.table_mut(t).unwrap();
        tab.raw_set(Value::Number(1.0), Value::Number(10.0));
        tab.raw_set(Value::Number(2.0), Value::Number(20.0));
        tab.raw_set(Value::String(k), Value::Number(30.0));
    }
    let tab = vm.table(t).unwrap();
    let (k1, v1) = tab.next_key(Value::Nil).unwrap();
    assert_eq!((k1, v1), (Value::Number(1.0), Value::Number(10.0)));
    let (k2, v2) = tab.next_key(k1).unwrap();
    assert_eq!((k2, v2), (Value::Number(2.0), Value::Number(20.0)));
    let (k3, v3) = tab.next_key(k2).unwrap();
    assert_eq!((k3, v3), (Value::String(k), Value::Number(30.0)));
    assert!(tab.next_key(k3).is_none());
}

#[test]
fn table_next_key_after_deletion_scans_linearly() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    let a = vm.intern_str("a");
    let b = vm.intern_str("b");
    {
        let tab = vm.table_mut(t).unwrap();
        tab.raw_set(Value::String(a), Value::Number(1.0));
        tab.raw_set(Value::String(b), Value::Number(2.0));
        tab.raw_set(Value::String(a), Value::Nil);
    }
    let tab = vm.table(t).unwrap();
    let (k, v) = tab.next_key(Value::String(a)).unwrap();
    assert_eq!((k, v), (Value::String(b), Value::Number(2.0)));
}

#[test]
fn table_rejects_nil_and_nan_keys() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    let tab = vm.table_mut(t).unwrap();
    tab.raw_set(Value::Nil, Value::Number(1.0));
    tab.raw_set(Value::Number(f64::NAN), Value::Number(1.0));
    assert!(tab.entries.is_empty());
    assert!(tab.array.is_empty());
    assert_eq!(tab.raw_get(Value::Nil), Value::Nil);
}

#[test]
fn string_interning_is_identity() {
    let mut vm = VMState::new();
    let a = vm.intern_str("shared_identifier_string");
    let b = vm.intern_str("shared_identifier_string");
    assert_eq!(a, b);
    let c = vm.intern_str("other");
    assert_ne!(a, c);
    assert_eq!(vm.string_bytes(a).unwrap(), b"shared_identifier_string");
}

#[test]
fn interning_survives_sweep_phase() {
    let mut vm = VMState::new();
    let a = vm.intern_str("resurrect_me");
    vm.push_temp_root(a);
    // Drive the collector into the sweep phase one work unit at a time so a
    // whole cycle cannot pass between observations.
    let mut guard = 0u32;
    while vm.gc_phase != GCPhase::Sweep && guard < 1_000_000 {
        vm.step_gc(1);
        guard += 1;
    }
    assert_eq!(vm.gc_phase, GCPhase::Sweep);
    let again = vm.intern_str("resurrect_me");
    assert_eq!(a, again);
    vm.pop_temp_root(1);
    vm.collect_garbage();
}

#[test]
fn gc_drops_unreachable_tables_and_keeps_rooted_ones() {
    let mut vm = VMState::new();
    let unrooted = vm.new_table(0, 0);
    vm.collect_garbage();
    assert!(!vm.is_alive(unrooted));

    let rooted = vm.new_table(0, 0);
    vm.push_temp_root(rooted);
    vm.collect_garbage();
    assert!(vm.is_alive(rooted));
    vm.pop_temp_root(1);
    vm.collect_garbage();
    assert!(!vm.is_alive(rooted));
}

#[test]
fn gc_weak_values_are_cleared() {
    let mut vm = VMState::new();
    let weak = vm.new_table(0, 0);
    let mt = vm.new_table(0, 0);
    let mode_key = vm.tm_mode.unwrap();
    let v_mode = vm.intern_str("v");
    vm.table_mut(mt)
        .unwrap()
        .raw_set(Value::String(mode_key), Value::String(v_mode));
    vm.table_mut(weak).unwrap().metatable = Some(mt);
    vm.push_temp_root(weak);
    vm.push_temp_root(mt);
    let temp = vm.new_table(0, 0);
    vm.table_mut(weak)
        .unwrap()
        .raw_set(Value::Number(1.0), Value::Table(temp));
    vm.collect_garbage();
    assert_eq!(
        vm.table(weak).unwrap().raw_get(Value::Number(1.0)),
        Value::Nil
    );
    vm.pop_temp_root(2);
}

#[test]
fn gc_weak_keys_are_cleared() {
    let mut vm = VMState::new();
    let weak = vm.new_table(0, 0);
    let mt = vm.new_table(0, 0);
    let mode_key = vm.tm_mode.unwrap();
    let k_mode = vm.intern_str("k");
    vm.table_mut(mt)
        .unwrap()
        .raw_set(Value::String(mode_key), Value::String(k_mode));
    vm.table_mut(weak).unwrap().metatable = Some(mt);
    vm.push_temp_root(weak);
    vm.push_temp_root(mt);
    let temp = vm.new_table(0, 0);
    vm.table_mut(weak)
        .unwrap()
        .raw_set(Value::Table(temp), Value::Number(9.0));
    vm.collect_garbage();
    // The dead entry stays in the entries vector (C++ keeps it too) but the
    // index is empty and iteration yields nothing.
    assert!(vm.table(weak).unwrap().index.is_empty());
    assert!(vm.table(weak).unwrap().next_key(Value::Nil).is_none());
    vm.pop_temp_root(2);
}

#[test]
fn gc_fixed_objects_survive() {
    let mut vm = VMState::new();
    let tm = vm.tm_index.unwrap();
    vm.collect_garbage();
    assert!(vm.is_alive(tm));
}

#[test]
fn temp_roots_keep_objects_alive() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    vm.push_temp_root(t);
    vm.collect_garbage();
    assert!(vm.is_alive(t));
    vm.pop_temp_root(1);
    vm.collect_garbage();
    assert!(!vm.is_alive(t));
}

#[test]
fn memory_limit_records_pending_error() {
    let mut vm = VMState::new();
    vm.sandbox.memory_limit_bytes = 1024;
    let mut last = None;
    for _ in 0..1000 {
        last = Some(vm.new_table(16, 16));
    }
    assert!(last.is_some());
    let err = vm.take_pending_error().expect("memory error recorded");
    assert!(err.message.contains("memory"));
}

#[test]
fn coroutine_stack_grows_and_upvalues_follow() {
    let mut vm = VMState::new();
    let co = vm.new_coroutine();
    vm.co_ensure_stack(co, 10);
    assert!(vm.co_stack(co).unwrap().len() >= 10);
    vm.co_set(co, 3, Value::Number(42.0));
    let uv = vm.capture_upval(co, 3);
    assert_eq!(vm.upval_get(uv), Value::Number(42.0));
    vm.co_set(co, 3, Value::Number(43.0));
    assert_eq!(vm.upval_get(uv), Value::Number(43.0));
    vm.upval_set(uv, Value::Number(44.0));
    assert_eq!(vm.co_get(co, 3), Value::Number(44.0));
    // Capturing the same slot returns the same upvalue.
    assert_eq!(vm.capture_upval(co, 3), uv);
    vm.close_upvals(co, 0);
    assert!(!vm.upval(uv).unwrap().is_open());
    assert_eq!(vm.upval_get(uv), Value::Number(44.0));
    vm.co_set(co, 3, Value::Number(1.0));
    assert_eq!(vm.upval_get(uv), Value::Number(44.0));
}

#[test]
fn coroutine_list_tracks_lifecycle() {
    let mut vm = VMState::new();
    let co = vm.new_coroutine();
    assert!(vm.coroutines.contains(&co));
    vm.coroutine_mut(co).unwrap().status = clvm_core::CoStatus::Dead;
    vm.collect_garbage();
    assert!(!vm.coroutines.contains(&co));
}

#[test]
fn metatable_lookup_by_type() {
    let mut vm = VMState::new();
    let smt = vm.new_table(0, 0);
    vm.string_metatable = Some(smt);
    let s = Value::String(vm.intern_str("x"));
    assert_eq!(vm.get_metatable(s), Some(smt));
    assert_eq!(vm.get_metatable(Value::Nil), None);
    let mt_key = vm.intern_str("__index");
    vm.table_mut(smt)
        .unwrap()
        .raw_set(Value::String(mt_key), Value::Number(7.0));
    assert_eq!(vm.get_metamethod(s, mt_key), Value::Number(7.0));
}

#[test]
fn type_names_match_cpp() {
    let vm = VMState::new();
    assert_eq!(vm.type_name(Value::Nil), "nil");
    assert_eq!(vm.type_name(Value::Boolean(true)), "boolean");
    assert_eq!(vm.type_name(Value::Number(1.0)), "number");
    assert_eq!(vm.type_name(Value::Vector(Vec3::default())), "vector");
    assert_eq!(
        vm.type_name(Value::String(clvm_core::GcRef::new(1, 0))),
        "string"
    );
    assert_eq!(
        vm.type_name(Value::Table(clvm_core::GcRef::new(1, 0))),
        "table"
    );
    assert_eq!(
        vm.type_name(Value::Native(clvm_core::GcRef::new(1, 0))),
        "function"
    );
}

#[test]
fn number_formatting_matches_cpp() {
    assert_eq!(format_number(0.0), "0");
    assert_eq!(format_number(-0.0), "0");
    assert_eq!(format_number(1.0), "1");
    assert_eq!(format_number(-42.0), "-42");
    assert_eq!(format_number(1.5), "1.5");
    assert_eq!(format_number(f64::NAN), "nan");
    assert_eq!(format_number(f64::INFINITY), "inf");
    assert_eq!(format_number(f64::NEG_INFINITY), "-inf");
    assert_eq!(format_number(1e20), "1e+20");
    assert_eq!(format_number(1.2345678901234567), "1.2345678901235");
    assert_eq!(format_number(0.0001), "0.0001");
    assert_eq!(format_number(0.00001), "1e-05");
}

#[test]
fn userdata_payloads() {
    let mut vm = VMState::new();
    let ud = vm.new_userdata(UserdataPayload::Bytes(vec![1, 2, 3]), 3, 7);
    let u = vm.userdata(ud).unwrap();
    assert_eq!(u.tag, 7);
    assert!(u.as_any().is_some());
    let empty = vm.new_userdata(UserdataPayload::Empty, 0, 0);
    assert!(vm.userdata(empty).unwrap().as_any().is_none());
}

#[test]
fn buffers_are_zeroed_and_growable() {
    let mut vm = VMState::new();
    let b = vm.new_buffer(8).unwrap();
    assert_eq!(vm.buffer(b).unwrap().bytes, vec![0u8; 8]);
    vm.buffer_mut(b).unwrap().bytes.extend_from_slice(&[1, 2]);
    assert_eq!(vm.buffer(b).unwrap().bytes.len(), 10);
}

#[test]
fn native_objects_hold_upvalues_and_captures() {
    let mut vm = VMState::new();
    let n = vm.new_native_fn("test", |_, _, _, _| Ok(0));
    vm.native_mut(n).unwrap().upvals.push(Value::Number(1.0));
    vm.native_mut(n).unwrap().captures.push(Value::Number(2.0));
    assert_eq!(vm.native(n).unwrap().name, "test");
    vm.push_temp_root(n);
    vm.collect_garbage();
    assert!(vm.is_alive(n));
    vm.pop_temp_root(1);
}

#[test]
fn proto_roundtrip_fields() {
    let mut vm = VMState::new();
    let p = vm.new_proto();
    vm.proto_mut(p).unwrap().debug_name = "fn".into();
    vm.proto_mut(p)
        .unwrap()
        .code
        .push(clvm_core::Instruction::new(Op::Return, 0, 1, 0, 3));
    assert_eq!(vm.proto(p).unwrap().debug_name, "fn");
    assert_eq!(vm.proto(p).unwrap().code[0].op, Op::Return);
    assert_eq!(vm.proto(p).unwrap().line_defined, 1);
    assert_eq!(vm.proto(p).unwrap().max_stack_size, 2);
}

#[test]
fn closure_allocation_sizes_upvalues() {
    let mut vm = VMState::new();
    let p = vm.new_proto();
    vm.proto_mut(p).unwrap().upvals.push(clvm_core::UpvalDesc {
        name: "x".into(),
        in_stack: true,
        index: 0,
    });
    let c = vm.new_closure(Some(p), None);
    assert_eq!(vm.closure(c).unwrap().upvals.len(), 1);
    assert_eq!(vm.closure(c).unwrap().env, vm.globals);
}

#[test]
fn gc_data_kinds_are_stable() {
    let mut vm = VMState::new();
    let t = vm.new_table(0, 0);
    let s = vm.intern_str("kind");
    assert_eq!(vm.kind_of(t), Some(clvm_core::GcKind::Table));
    assert_eq!(vm.kind_of(s), Some(clvm_core::GcKind::String));
    assert_eq!(
        vm.resolve(s).map(GcData::kind),
        Some(clvm_core::GcKind::String)
    );
}
