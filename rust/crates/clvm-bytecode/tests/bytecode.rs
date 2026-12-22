//! Unit tests for the bytecode wire format and disassembler.

use clvm_bytecode::{
    deserialize, disassemble, error_blob, is_bytecode, serialize, CLVM_BYTECODE_MAGIC,
    CLVM_BYTECODE_VERSION,
};
use clvm_core::{Instruction, Op, UpvalDesc, VMState, Value, Vec3};

fn sample_vm() -> (VMState, clvm_core::GcRef) {
    let mut vm = VMState::new();
    let child = vm.new_proto();
    {
        let p = vm.proto_mut(child).unwrap();
        p.debug_name = "child".into();
        p.code.push(Instruction::new(Op::Return, 0, 1, 0, 9));
    }
    let proto = vm.new_proto();
    let s = vm.intern_str("constant");
    {
        let p = vm.proto_mut(proto).unwrap();
        p.debug_name = "main".into();
        p.source_name = "=unit".into();
        p.line_defined = 3;
        p.num_params = 2;
        p.max_stack_size = 7;
        p.is_vararg = true;
        p.code.push(Instruction::new(Op::LoadInt, 0, 42, 0, 3));
        p.code.push(Instruction::new(Op::Return, 0, 2, 0, 4));
        p.k = vec![
            Value::Nil,
            Value::Boolean(true),
            Value::Number(1.5),
            Value::String(s),
            Value::Vector(Vec3::new(1.0, 2.0, 3.0)),
        ];
        p.upvals.push(UpvalDesc {
            name: "uv".into(),
            in_stack: true,
            index: 2,
        });
        p.protos.push(child);
    }
    (vm, proto)
}

#[test]
fn wire_roundtrip_preserves_every_field() {
    let (vm, proto) = sample_vm();
    let blob = serialize(&vm, Some(proto));
    assert_eq!(blob[0], CLVM_BYTECODE_VERSION);
    assert_eq!(
        u32::from_le_bytes([blob[1], blob[2], blob[3], blob[4]]),
        CLVM_BYTECODE_MAGIC
    );
    assert!(is_bytecode(&blob));

    let mut vm2 = VMState::new();
    let decoded = deserialize(&mut vm2, &blob).expect("roundtrip");
    let original = vm.proto(proto).unwrap();
    let p = vm2.proto(decoded).unwrap();
    assert_eq!(p.debug_name, original.debug_name);
    assert_eq!(p.source_name, original.source_name);
    assert_eq!(p.line_defined, original.line_defined);
    assert_eq!(p.num_params, original.num_params);
    assert_eq!(p.max_stack_size, original.max_stack_size);
    assert_eq!(p.is_vararg, original.is_vararg);
    assert_eq!(p.code, original.code);
    assert_eq!(p.k.len(), original.k.len());
    assert!(matches!(p.k[0], Value::Nil));
    assert!(matches!(p.k[1], Value::Boolean(true)));
    assert!(matches!(p.k[2], Value::Number(n) if n == 1.5));
    assert_eq!(
        vm2.string_bytes(p.k[3].as_gc().unwrap()).unwrap(),
        b"constant"
    );
    assert!(matches!(p.k[4], Value::Vector(v) if v == Vec3::new(1.0, 2.0, 3.0)));
    assert_eq!(p.upvals, original.upvals);
    assert_eq!(p.protos.len(), 1);
    let child = vm2.proto(p.protos[0]).unwrap();
    assert_eq!(child.debug_name, "child");
    assert_eq!(child.code.len(), 1);
}

#[test]
fn error_blob_decodes_to_message() {
    let blob = error_blob("=unit:1: boom");
    assert_eq!(blob[0], 0);
    let mut vm = VMState::new();
    let err = deserialize(&mut vm, &blob).unwrap_err();
    assert_eq!(err, "=unit:1: boom");
}

#[test]
fn null_proto_serializes_to_error_blob() {
    let vm = VMState::new();
    let blob = serialize(&vm, None);
    assert_eq!(blob, error_blob("null prototype"));
}

#[test]
fn header_validation_fails_closed() {
    let mut vm = VMState::new();
    assert_eq!(
        deserialize(&mut vm, &[]).unwrap_err(),
        "empty bytecode buffer"
    );
    assert_eq!(
        deserialize(&mut vm, &[1]).unwrap_err(),
        "invalid CLVM bytecode header"
    );
    assert_eq!(
        deserialize(&mut vm, &[1, 0, 0, 0, 0]).unwrap_err(),
        "invalid CLVM bytecode header"
    );
    assert_eq!(
        deserialize(&mut vm, &[9, 0x43, 0x4c, 0x56, 0x4d]).unwrap_err(),
        "invalid CLVM bytecode header"
    );
}

#[test]
fn truncated_stream_fails_closed() {
    let (vm, proto) = sample_vm();
    let blob = serialize(&vm, Some(proto));
    for cut in 5..blob.len().min(64) {
        let mut vm2 = VMState::new();
        let res = deserialize(&mut vm2, &blob[..cut]);
        assert!(res.is_err(), "cut {cut} must fail");
    }
}

#[test]
fn hostile_counts_are_rejected() {
    let mut vm = VMState::new();
    let mut blob = vec![CLVM_BYTECODE_VERSION];
    blob.extend_from_slice(&CLVM_BYTECODE_MAGIC.to_le_bytes());
    // source name, debug name, line, params, vararg, max stack
    for _ in 0..2 {
        blob.extend_from_slice(&0u32.to_le_bytes());
    }
    blob.extend_from_slice(&1i32.to_le_bytes());
    blob.extend_from_slice(&0i32.to_le_bytes());
    blob.push(0);
    blob.extend_from_slice(&2i32.to_le_bytes());
    // absurd instruction count
    blob.extend_from_slice(&u32::MAX.to_le_bytes());
    let err = deserialize(&mut vm, &blob).unwrap_err();
    assert_eq!(err, "too many instructions");
}

#[test]
fn unknown_opcode_is_rejected() {
    let mut vm = VMState::new();
    let mut blob = vec![CLVM_BYTECODE_VERSION];
    blob.extend_from_slice(&CLVM_BYTECODE_MAGIC.to_le_bytes());
    for _ in 0..2 {
        blob.extend_from_slice(&0u32.to_le_bytes());
    }
    blob.extend_from_slice(&1i32.to_le_bytes());
    blob.extend_from_slice(&0i32.to_le_bytes());
    blob.push(0);
    blob.extend_from_slice(&2i32.to_le_bytes());
    blob.extend_from_slice(&1u32.to_le_bytes()); // one instruction
    blob.push(255); // invalid opcode
    for _ in 0..4 {
        blob.extend_from_slice(&0i32.to_le_bytes());
    }
    let err = deserialize(&mut vm, &blob).unwrap_err();
    assert_eq!(err, "unknown opcode");
}

#[test]
fn disassembler_matches_cpp_layout() {
    let mut vm = VMState::new();
    let proto = vm.new_proto();
    {
        let p = vm.proto_mut(proto).unwrap();
        p.debug_name = "test".into();
        p.line_defined = 1;
        p.num_params = 2;
        p.max_stack_size = 5;
        p.is_vararg = true;
        p.upvals.push(UpvalDesc {
            name: "u".into(),
            in_stack: false,
            index: 0,
        });
        p.k.push(Value::Number(1.0));
        p.code.push(Instruction::new(Op::Return, 0, 1, 0, 3));
    }
    let text = disassemble(vm.proto(proto).unwrap(), false, |_| None);
    assert_eq!(
        text,
        "=== Proto test (line 1, params=2, vararg=true, maxStack=5, upvals=1, consts=1) ===\n   0 [L  3] RETURN        A=  0 B=   1 C=   0\n"
    );
}

#[test]
fn disassembler_recurses_into_children() {
    let mut vm = VMState::new();
    let child = vm.new_proto();
    vm.proto_mut(child).unwrap().debug_name = "child".into();
    let parent = vm.new_proto();
    {
        let p = vm.proto_mut(parent).unwrap();
        p.debug_name = "parent".into();
        p.protos.push(child);
    }
    let text = disassemble(vm.proto(parent).unwrap(), true, |r| vm.proto(r));
    assert!(text.contains("=== Proto parent"));
    assert!(text.contains("\n=== Proto child"));
    // Anonymous prototypes render as [anon].
    let anon = vm.new_proto();
    let text = disassemble(vm.proto(anon).unwrap(), false, |_| None);
    assert!(text.contains("Proto [anon]"));
}
