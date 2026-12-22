//! Bytecode serializer and deserializer, mirroring the C++ `BinaryWriter` and
//! `BinaryReader` in `clvm_api.cpp`.

use clvm_core::{GcRef, Op, VMState, Value, Vec3};

/// Version byte written in front of every valid bytecode blob.
pub const CLVM_BYTECODE_VERSION: u8 = 1;
/// Error blob marker.
pub const CLVM_BYTECODE_ERROR: u8 = 0;
/// Magic following the version byte (`"CLVM"` little-endian).
pub const CLVM_BYTECODE_MAGIC: u32 = 0x4D56_4C43;

/// Maximum number of instructions accepted from a blob.
const MAX_CODE_COUNT: u32 = 1_000_000;
/// Maximum number of constants accepted from a blob.
const MAX_CONST_COUNT: u32 = 1_000_000;
/// Maximum number of upvalues accepted from a blob.
const MAX_UPVAL_COUNT: u32 = 4096;
/// Maximum number of child prototypes accepted from a blob.
const MAX_CHILD_COUNT: u32 = 65_536;
/// Maximum prototype nesting accepted from a blob.
///
/// The C++ reader recurses without a bound and overflows the stack on hostile
/// input; this port fails closed instead.
const MAX_PROTO_DEPTH: usize = 200;

/// Constant tags of the wire format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum WireConstTag {
    Nil = 0,
    Bool = 1,
    Number = 2,
    String = 3,
    Vector = 4,
}

/// An error blob: marker byte followed by the message.
pub fn error_blob(message: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(message.len() + 1);
    out.push(CLVM_BYTECODE_ERROR);
    out.extend_from_slice(message.as_bytes());
    out
}

/// True when `data` starts with the valid bytecode header.
pub fn is_bytecode(data: &[u8]) -> bool {
    data.len() >= 5
        && data[0] == CLVM_BYTECODE_VERSION
        && u32::from_le_bytes([data[1], data[2], data[3], data[4]]) == CLVM_BYTECODE_MAGIC
}

struct BinaryWriter {
    buf: Vec<u8>,
}

impl BinaryWriter {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(32_768),
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn write_i32(&mut self, v: i32) {
        self.write_u32(v as u32);
    }

    fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }

    fn write_f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }

    fn write_string(&mut self, s: &[u8]) {
        self.write_u32(s.len() as u32);
        self.buf.extend_from_slice(s);
    }

    fn write_proto(&mut self, vm: &VMState, proto_ref: GcRef) -> Result<(), String> {
        let Some(p) = vm.proto(proto_ref) else {
            return Err("prototype handle does not resolve".into());
        };
        self.write_string(p.source_name.as_bytes());
        self.write_string(p.debug_name.as_bytes());
        self.write_i32(p.line_defined);
        self.write_i32(p.num_params);
        self.write_u8(u8::from(p.is_vararg));
        self.write_i32(p.max_stack_size);

        self.write_u32(p.code.len() as u32);
        for ins in &p.code {
            self.write_u8(ins.op.to_u8());
            self.write_i32(ins.a);
            self.write_i32(ins.b);
            self.write_i32(ins.c);
            self.write_i32(ins.line);
        }

        self.write_u32(p.k.len() as u32);
        for kv in &p.k {
            match *kv {
                Value::Nil => self.write_u8(WireConstTag::Nil as u8),
                Value::Boolean(b) => {
                    self.write_u8(WireConstTag::Bool as u8);
                    self.write_u8(u8::from(b));
                }
                Value::Number(n) => {
                    self.write_u8(WireConstTag::Number as u8);
                    self.write_f64(n);
                }
                Value::String(s) => {
                    self.write_u8(WireConstTag::String as u8);
                    self.write_string(vm.string_bytes(s).unwrap_or(&[]));
                }
                Value::Vector(v) => {
                    self.write_u8(WireConstTag::Vector as u8);
                    self.write_f32(v.x);
                    self.write_f32(v.y);
                    self.write_f32(v.z);
                }
                // Anything else is written as nil, exactly like the C++ writer.
                _ => self.write_u8(WireConstTag::Nil as u8),
            }
        }

        self.write_u32(p.upvals.len() as u32);
        for uv in &p.upvals {
            self.write_string(uv.name.as_bytes());
            self.write_u8(u8::from(uv.in_stack));
            self.write_i32(uv.index);
        }

        let children = p.protos.clone();
        self.write_u32(children.len() as u32);
        for child in children {
            self.write_proto(vm, child)?;
        }
        Ok(())
    }
}

struct BinaryReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BinaryReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u32(&mut self) -> Option<u32> {
        let end = self.pos.checked_add(4)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        self.read_u32().map(|u| u as i32)
    }

    fn read_f32(&mut self) -> Option<f32> {
        let end = self.pos.checked_add(4)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(f32::from_bits(u32::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3],
        ])))
    }

    fn read_f64(&mut self) -> Option<f64> {
        let end = self.pos.checked_add(8)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        let mut raw = [0u8; 8];
        raw.copy_from_slice(bytes);
        Some(f64::from_bits(u64::from_le_bytes(raw)))
    }

    fn read_string(&mut self) -> Option<Vec<u8>> {
        let len = self.read_u32()? as usize;
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(bytes.to_vec())
    }

    fn read_proto(&mut self, vm: &mut VMState, depth: usize) -> Result<Option<GcRef>, String> {
        if depth > MAX_PROTO_DEPTH {
            return Err("prototype nesting too deep".into());
        }
        let p = vm.new_proto();
        vm.push_temp_root(p);

        let (source_name, debug_name, line_defined, num_params, vararg_flag, max_stack) = {
            let Some(source) = self.read_string() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(debug) = self.read_string() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(line) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(params) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(vararg) = self.read_u8() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(max_stack) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let source = match String::from_utf8(source) {
                Ok(s) => s,
                Err(_) => {
                    vm.pop_temp_root(1);
                    return Err("invalid prototype source name".into());
                }
            };
            let debug = match String::from_utf8(debug) {
                Ok(s) => s,
                Err(_) => {
                    vm.pop_temp_root(1);
                    return Err("invalid prototype debug name".into());
                }
            };
            (source, debug, line, params, vararg, max_stack)
        };
        if let Some(proto) = vm.proto_mut(p) {
            proto.source_name = source_name;
            proto.debug_name = debug_name;
            proto.line_defined = line_defined;
            proto.num_params = num_params;
            proto.is_vararg = vararg_flag != 0;
            proto.max_stack_size = max_stack;
        }

        let Some(code_count) = self.read_u32() else {
            vm.pop_temp_root(1);
            return Ok(None);
        };
        if code_count > MAX_CODE_COUNT {
            vm.pop_temp_root(1);
            return Err("too many instructions".into());
        }
        let mut code = Vec::with_capacity(code_count.min(4096) as usize);
        for _ in 0..code_count {
            let Some(op_byte) = self.read_u8() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(a) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(b) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(c) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(line) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(op) = Op::from_u8(op_byte) else {
                vm.pop_temp_root(1);
                return Err("unknown opcode".into());
            };
            code.push(clvm_core::Instruction::new(op, a, b, c, line));
        }
        if let Some(proto) = vm.proto_mut(p) {
            proto.code = code;
        }

        let Some(const_count) = self.read_u32() else {
            vm.pop_temp_root(1);
            return Ok(None);
        };
        if const_count > MAX_CONST_COUNT {
            vm.pop_temp_root(1);
            return Err("too many constants".into());
        }
        let mut constants = Vec::with_capacity(const_count.min(4096) as usize);
        for _ in 0..const_count {
            let Some(tag) = self.read_u8() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let value = match tag {
                0 => Value::Nil,
                1 => {
                    let Some(b) = self.read_u8() else {
                        vm.pop_temp_root(1);
                        return Ok(None);
                    };
                    Value::Boolean(b != 0)
                }
                2 => {
                    let Some(d) = self.read_f64() else {
                        vm.pop_temp_root(1);
                        return Ok(None);
                    };
                    Value::Number(d)
                }
                3 => {
                    let Some(s) = self.read_string() else {
                        vm.pop_temp_root(1);
                        return Ok(None);
                    };
                    let gs = vm.intern_string(&s);
                    vm.write_barrier(p, gs);
                    Value::String(gs)
                }
                4 => {
                    let Some(vx) = self.read_f32() else {
                        vm.pop_temp_root(1);
                        return Ok(None);
                    };
                    let Some(vy) = self.read_f32() else {
                        vm.pop_temp_root(1);
                        return Ok(None);
                    };
                    let Some(vz) = self.read_f32() else {
                        vm.pop_temp_root(1);
                        return Ok(None);
                    };
                    Value::Vector(Vec3::new(vx, vy, vz))
                }
                _ => {
                    vm.pop_temp_root(1);
                    return Err("unknown constant tag".into());
                }
            };
            constants.push(value);
        }
        if let Some(proto) = vm.proto_mut(p) {
            proto.k = constants;
        }

        let Some(upval_count) = self.read_u32() else {
            vm.pop_temp_root(1);
            return Ok(None);
        };
        if upval_count > MAX_UPVAL_COUNT {
            vm.pop_temp_root(1);
            return Err("too many upvalues".into());
        }
        let mut upvals = Vec::with_capacity(upval_count as usize);
        for _ in 0..upval_count {
            let Some(name) = self.read_string() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(in_stack) = self.read_u8() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let Some(index) = self.read_i32() else {
                vm.pop_temp_root(1);
                return Ok(None);
            };
            let name = match String::from_utf8(name) {
                Ok(s) => s,
                Err(_) => {
                    vm.pop_temp_root(1);
                    return Err("invalid upvalue name".into());
                }
            };
            upvals.push(clvm_core::UpvalDesc {
                name,
                in_stack: in_stack != 0,
                index,
            });
        }
        if let Some(proto) = vm.proto_mut(p) {
            proto.upvals = upvals;
        }

        let Some(child_count) = self.read_u32() else {
            vm.pop_temp_root(1);
            return Ok(None);
        };
        if child_count > MAX_CHILD_COUNT {
            vm.pop_temp_root(1);
            return Err("too many child prototypes".into());
        }
        let mut children = Vec::with_capacity(child_count.min(4096) as usize);
        for _ in 0..child_count {
            match self.read_proto(vm, depth + 1)? {
                Some(child) => {
                    vm.write_barrier(p, child);
                    children.push(child);
                }
                None => {
                    vm.pop_temp_root(1);
                    return Ok(None);
                }
            }
        }
        if let Some(proto) = vm.proto_mut(p) {
            proto.protos = children;
        }

        vm.pop_temp_root(1);
        Ok(Some(p))
    }
}

/// Serialize a prototype hierarchy into the CLVM wire format.
///
/// A `None` prototype produces the C++ error blob `"null prototype"`.
pub fn serialize(vm: &VMState, proto: Option<GcRef>) -> Vec<u8> {
    let Some(proto) = proto else {
        return error_blob("null prototype");
    };
    let mut w = BinaryWriter::new();
    w.write_u8(CLVM_BYTECODE_VERSION);
    w.write_u32(CLVM_BYTECODE_MAGIC);
    match w.write_proto(vm, proto) {
        Ok(()) => w.buf,
        Err(message) => error_blob(&message),
    }
}

/// Serialize an error message as an error blob.
pub fn serialize_error(message: &str) -> Vec<u8> {
    error_blob(message)
}

/// Deserialize a wire-format prototype hierarchy into `vm`.
///
/// Errors are returned as `Err(message)`; a malformed blob never panics and
/// never reads out of bounds.
pub fn deserialize(vm: &mut VMState, data: &[u8]) -> Result<GcRef, String> {
    if data.is_empty() {
        return Err("empty bytecode buffer".into());
    }
    let mut r = BinaryReader::new(data);
    let Some(ver) = r.read_u8() else {
        return Err("truncated bytecode header".into());
    };
    if ver == CLVM_BYTECODE_ERROR {
        return Err(String::from_utf8_lossy(&data[1..]).into_owned());
    }
    let Some(magic) = r.read_u32() else {
        return Err("invalid CLVM bytecode header".into());
    };
    if ver != CLVM_BYTECODE_VERSION || magic != CLVM_BYTECODE_MAGIC {
        return Err("invalid CLVM bytecode header".into());
    }
    match r.read_proto(vm, 0) {
        Ok(Some(proto)) => Ok(proto),
        Ok(None) => Err("corrupted CLVM bytecode stream".into()),
        Err(message) => Err(message),
    }
}
