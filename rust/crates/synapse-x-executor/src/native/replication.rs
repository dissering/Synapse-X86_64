                                                          
                                                                              
                                                                    
use std::{arch::asm, ffi::c_char, sync::atomic::{AtomicUsize, Ordering}};

use guest::{Guest, abi::ThunkPage, layout::{INSTANCE_CLASS_DESCRIPTOR, LS_BASE, LS_GLOBAL,
    LS_STACK, LS_STACK_LAST, LS_TOP, TVALUE_STRIDE}, memory::{plausible_ptr,
    read_i64, read_ptr, read_raw, read_u32, read_u8, write_ptr}};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const RAW_RUN_PROTECTED_RVA: usize = 0x236_391a;
const RAW_RUN_PROTECTED_CATCH_RVA: usize = 0x236_393f;
const CONVERT_RVA: usize = 0x245_eaaa;
const INTEGER_RVA: usize = 0x1c2_347a;
const FLOAT_RVA: usize = 0x1c3_fac6;
const WEAK_LOCK_RVA: usize = 0x2c9_ee50;
const RELEASE_RVA: usize = 0x1bd_8cb0;
const INT64_RVA: usize = 0x1be_fafa;
const INSTANCE_RVA: usize = 0x1bd_8bb2;
const DICTIONARY_RVA: usize = 0x233_e2b4;
const EMPTY_DICTIONARY_RVA: usize = 0x1bb_af33;
const TUPLE_RVA: usize = 0x422_f65e;
const ARRAY_RVA: usize = 0x24d_a7c2;
const VARIANT_TYPE_RVA: usize = 0x1bd_8960;
const MOVE_VARIANT_RVA: usize = 0x230_efbe;
const SIGNAL_TAG_RVA: usize = 0x758_8ba0;
const VARIANT_TYPE_STORAGE_RVA: usize = 0x746_ba08;
const IMAGE_EXTENT: usize = 0x800_0000;
const MAX_ARGUMENTS: usize = 16;
const MAX_STRING_BYTES: usize = 4 * 1024 * 1024;
const MAX_VALUE_BYTES: usize = 16 * 1024 * 1024;
const MAX_VALUE_COUNT: usize = 16384;
const MAX_TABLE_DEPTH: usize = 32;
const MAX_TABLE_SLOTS: usize = 65536;
const TAG_NIL: u32 = 0;
const TAG_BOOLEAN: u32 = 1;
const TAG_NUMBER: u32 = 3;
const TAG_VECTOR: u32 = 4;
const TAG_STRING: u32 = 5;
const TAG_TABLE: u32 = 6;
const TAG_USERDATA: u32 = 8;
const TAG_BUFFER: u32 = 10;
const KIND_NULL: u32 = 0;
const KIND_INSTANCE: u32 = 8;
const KIND_TUPLE: u32 = 35;
const KIND_ARRAY: u32 = 36;
const KIND_DICTIONARY: u32 = 37;
const KIND_VARIANT: u32 = 39;
const KIND_BUFFER: u32 = 86;
const TYPE_KIND: usize = 0x30;
const ARGUMENT_STRIDE: usize = 112;
const USERDATA_TAG_RVAS: [usize; 43] = [
    0x7469e00, 0x758a2e8, 0x758beb0, 0x74e14f0, 0x75889f0,
    0x7588a00, 0x7588a10, 0x7588a30, 0x758a288, 0x75294e8,
    0x7588a20, 0x758a278, 0x758a298, 0x7588a40, 0x75526d8,
    0x758a2a8, 0x758a2b8, 0x7588a50, 0x75889c0, 0x75889d0,
    0x75589b8, 0x75889e0, 0x7588a60, 0x7588a70, 0x754c590,
    0x7588a80, 0x7588a90, 0x7588aa0, 0x7588ab0, 0x758a2d8,
    0x758a258, 0x7588ac0, 0x74e4ab8, 0x74f2b98, 0x758a238,
    0x7588ad0, 0x7588bb0, 0x7588b70, 0x7588ae0, 0x7588af0,
    0x7588b50, 0x7588b60, 0x758a268,
];

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static GLOBAL_STATE: AtomicUsize = AtomicUsize::new(0);
static DATA_MODEL: AtomicUsize = AtomicUsize::new(0);
static PROTECTED_BRIDGE: AtomicUsize = AtomicUsize::new(0);
static PROTECTED_ADAPTER: AtomicUsize = AtomicUsize::new(0);


#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Variant { ty: usize, policy: usize, value: [u8; 64] }
impl Default for Variant {
    fn default() -> Self { Self { ty: 0, policy: 0, value: [0; 64] } }
}
#[repr(C)]
struct ProtectedArgs { target: usize, arguments: [usize; 6] }
type Cell = [u8; TVALUE_STRIDE];

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for FsRestore {
    fn drop(&mut self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

fn in_image(image: usize, address: usize, bytes: usize) -> bool {
    plausible_ptr(image) && address >= image && bytes <= IMAGE_EXTENT
        && address - image <= IMAGE_EXTENT - bytes
}
fn verified_code(image: usize, rva: usize, expected: &[u8]) -> bool {
    let mut actual = vec![0u8; expected.len()];
    image.checked_add(rva).is_some_and(|address| read_raw(address, &mut actual))
        && actual == expected
}
fn build_verified(image: usize) -> bool {
    const ENTRY: [u8; 13] = [0x55,0x48,0x89,0xe5,0x41,0x57,0x41,0x56,
        0x41,0x54,0x53,0x48,0x89];
    const CATCH: [u8; 26] = [0x49,0x89,0xd6,0x49,0x89,0xc7,0x41,0x83,
        0xfe,0x02,0x75,0x0e,0x4c,0x89,0xff,0xe8,0x0d,0x9b,0x98,0x00,
        0x44,0x8b,0x78,0x10,0xeb,0x38];
    verified_code(image, RAW_RUN_PROTECTED_RVA, &ENTRY)
        && verified_code(image, RAW_RUN_PROTECTED_CATCH_RVA, &CATCH)
        && in_image(image, image + CONVERT_RVA, 1)
}
fn cell_tag(cell: &Cell) -> u32 { u32::from_le_bytes(cell[12..16].try_into().unwrap()) }
fn cell_ptr(cell: &Cell) -> usize { usize::from_le_bytes(cell[0..8].try_into().unwrap()) }
fn cell_number(cell: &Cell) -> f64 { f64::from_le_bytes(cell[0..8].try_into().unwrap()) }
fn read_cell(address: usize) -> Option<Cell> {
    let mut cell = [0; TVALUE_STRIDE];
    read_raw(address, &mut cell).then_some(cell)
}
fn read_u64_pair(address: usize) -> Option<[usize; 2]> {
    let mut bytes = [0u8; 16];
    read_raw(address, &mut bytes).then(|| [
        usize::from_le_bytes(bytes[..8].try_into().unwrap()),
        usize::from_le_bytes(bytes[8..].try_into().unwrap()),
    ])
}
fn read_u64_triple(address: usize) -> Option<[usize; 3]> {
    let mut bytes = [0u8; 24];
    read_raw(address, &mut bytes).then(|| [
        usize::from_le_bytes(bytes[..8].try_into().unwrap()),
        usize::from_le_bytes(bytes[8..16].try_into().unwrap()),
        usize::from_le_bytes(bytes[16..].try_into().unwrap()),
    ])
}

struct ValueCheck {
    image: usize,
    values: usize,
    slots: usize,
    bytes: usize,
    path: [usize; MAX_TABLE_DEPTH],
    tags_loaded: bool,
    userdata_tags: [bool; 256],
}
impl ValueCheck {
    fn new(image: usize) -> Self {
        Self { image, values: 0, slots: 0, bytes: 0, path: [0; MAX_TABLE_DEPTH],
            tags_loaded: false, userdata_tags: [false; 256] }
    }
    fn object_is(&self, object: usize, tag: u32) -> bool {
        plausible_ptr(object) && read_u8(object + 1) == Some(tag as u8)
    }
    fn check(&mut self, cell: &Cell, depth: usize) -> Result<(), &'static str> {
        self.values += 1;
        if self.values > MAX_VALUE_COUNT {
            return Err("replicatesignal: value count exceeds the conversion bound");
        }
        let tag = cell_tag(cell);
        let object = cell_ptr(cell);
        match tag {
            TAG_NIL | TAG_BOOLEAN => Ok(()),
            TAG_NUMBER => if cell_number(cell).is_finite() { Ok(()) } else {
                Err("replicatesignal: numeric arguments must be finite") },
            TAG_VECTOR => if cell[..12].chunks_exact(4).all(|bytes|
                f32::from_le_bytes(bytes.try_into().unwrap()).is_finite()) { Ok(()) } else {
                Err("replicatesignal: vector components must be finite") },
            TAG_STRING | TAG_BUFFER => {
                if !self.object_is(object, tag) {
                    return Err("replicatesignal: string or buffer is unreadable");
                }
                let length = read_u32(object + if tag == TAG_STRING { 0x14 } else { 4 })
                    .ok_or("replicatesignal: string or buffer exceeds the conversion bound")?
                    as usize;
                if length > MAX_STRING_BYTES || length > MAX_VALUE_BYTES - self.bytes {
                    return Err("replicatesignal: string or buffer exceeds the conversion bound");
                }
                self.bytes += length;
                Ok(())
            }
            TAG_USERDATA => {
                if !self.object_is(object, tag) {
                    return Err("replicatesignal: userdata is unreadable");
                }
                if !self.tags_loaded {
                    for rva in USERDATA_TAG_RVAS {
                        if let Some(kind) = read_u32(self.image + rva) {
                            if kind > 0 && kind < 256 { self.userdata_tags[kind as usize] = true; }
                        }
                    }
                    self.tags_loaded = true;
                }
                let length = read_u32(object + 4).unwrap_or(0);
                let kind = read_u8(object + 3).unwrap_or(0) as usize;
                if (4..=4096).contains(&length) && self.userdata_tags[kind] { Ok(()) } else {
                    Err("replicatesignal: userdata has no native value conversion")
                }
            }
            TAG_TABLE => self.check_table(object, depth),
            _ => Err("replicatesignal: functions, threads and opaque values cannot be replicated"),
        }
    }
    fn check_table(&mut self, object: usize, depth: usize) -> Result<(), &'static str> {
        if depth == MAX_TABLE_DEPTH || !self.object_is(object, TAG_TABLE) {
            return Err("replicatesignal: table is unreadable or nesting is too deep");
        }
        if self.path[..depth].contains(&object) {
            return Err("replicatesignal: tables cannot be cyclic");
        }
        self.path[depth] = object;
        let count = read_u32(object + 8).ok_or("replicatesignal: table storage exceeds the conversion bound")? as usize;
        let log = read_u8(object + 4).ok_or("replicatesignal: table storage exceeds the conversion bound")?;
        let array = read_ptr(object + 0x18).ok_or("replicatesignal: table storage exceeds the conversion bound")?;
        let nodes = read_ptr(object + 0x10).ok_or("replicatesignal: table storage exceeds the conversion bound")?;
        if log == 0 || log > 16 || count > MAX_TABLE_SLOTS - self.slots {
            return Err("replicatesignal: table storage exceeds the conversion bound");
        }
        self.slots += count;
        let node_count = 1usize << log;
        if node_count > MAX_TABLE_SLOTS - self.slots {
            return Err("replicatesignal: table storage exceeds the conversion bound");
        }
        self.slots += node_count;
        let mut elements = vec![0u8; count * TVALUE_STRIDE];
        let mut entries = vec![0u8; node_count * TVALUE_STRIDE * 2];
        if count > 0 && (!plausible_ptr(array) || !read_raw(array, &mut elements))
            || !plausible_ptr(nodes) || !read_raw(nodes, &mut entries) {
            return Err("replicatesignal: table storage is unreadable");
        }
        let mut numeric_count = 0;
        let mut largest_index = 0;
        let mut string_count = 0;
        for (i, bytes) in elements.chunks_exact(TVALUE_STRIDE).enumerate() {
            let value: &Cell = bytes.try_into().unwrap();
            if cell_tag(value) == TAG_NIL { continue; }
            numeric_count += 1;
            largest_index = i + 1;
            self.check(value, depth + 1)?;
        }
        for bytes in entries.chunks_exact(TVALUE_STRIDE * 2) {
            let value: &Cell = bytes[..TVALUE_STRIDE].try_into().unwrap();
            if cell_tag(value) == TAG_NIL { continue; }
            let mut key: Cell = bytes[TVALUE_STRIDE..].try_into().unwrap();
            let key_tag = cell_tag(&key) & 0xf;
            key[12..16].copy_from_slice(&key_tag.to_le_bytes());
            if key_tag == TAG_NUMBER {
                let index = cell_number(&key);
                if !index.is_finite() || index < 1.0 || index > MAX_VALUE_COUNT as f64
                    || index != index.trunc() {
                    return Err("replicatesignal: array indices must be contiguous positive integers");
                }
                numeric_count += 1;
                largest_index = largest_index.max(index as usize);
            } else if key_tag == TAG_STRING {
                string_count += 1;
                self.check(&key, depth + 1)?;
            } else {
                return Err("replicatesignal: dictionary keys must be strings");
            }
            self.check(value, depth + 1)?;
        }
        if numeric_count > 0 && string_count > 0 || numeric_count != largest_index {
            return Err("replicatesignal: mixed or sparse tables would lose values during conversion");
        }
        Ok(())
    }
}

fn derives_from(mut class: usize, declaring: usize) -> bool {
    if !plausible_ptr(declaring) { return false; }
    let mut seen = [0usize; 64];
    for i in 0..seen.len() {
        if !plausible_ptr(class) || seen[..i].contains(&class) { return false; }
        if class == declaring { return true; }
        seen[i] = class;
        class = match read_ptr(class + 0x1b8) { Some(value) => value, None => return false };
    }
    false
}
fn event_descriptor_type(image: usize, descriptor: usize) -> bool {
    let Some(vtable) = read_ptr(descriptor).filter(|&p| in_image(image, p, 32)) else {
        return false;
    };
    if vtable < image + 8 { return false; }
    let Some(typeinfo) = read_ptr(vtable - 8).filter(|&p| in_image(image, p, 16)) else {
        return false;
    };
    let Some(name_ptr) = read_ptr(typeinfo + 8).filter(|&p| in_image(image, p, 768)) else {
        return false;
    };
    let mut bytes = [0u8; 768];
    if !read_raw(name_ptr, &mut bytes) { return false; }
    let Some(length) = bytes.iter().position(|&b| b == 0) else { return false; };
    if !bytes[..length].iter().all(|&b| (0x20..=0x7e).contains(&b)) { return false; }
    bytes[..length].starts_with(b"N3RBX10Reflection9EventDescI")
        || bytes[..length].starts_with(b"N3RBX10Reflection15RemoteEventDescI")
}

struct Replication<'a> {
    guest: &'a Guest,
    image: usize,
    state: usize,
    bridge: usize,
    adapter: usize,
}
impl Replication<'_> {
    fn protected(&self, target: usize, arguments: [usize; 6]) -> bool {
        if !in_image(self.image, target, 1) { return false; }
        let Some(stack) = read_ptr(self.state + LS_STACK).filter(|&p| plausible_ptr(p)) else {
            return false;
        };
        let Some(top) = read_ptr(self.state + LS_TOP) else { return false; };
        if top < stack || (top - stack) % TVALUE_STRIDE != 0 { return false; }
        let offset = top - stack;
        let record = ProtectedArgs { target, arguments };
        let status: Result<i32, u32> = guest::exec::with_guest_fs(||
            elixir_win::guard::guarded(|| unsafe {
                let call: unsafe extern "system" fn(usize, usize, *const ProtectedArgs) -> i32 =
                    std::mem::transmute(self.bridge);
                Ok(call(self.state, self.adapter, &record))
            }, Err));
        let Some(relocated) = read_ptr(self.state + LS_STACK).filter(|&p| plausible_ptr(p)) else {
            return false;
        };
        let Some(last) = read_ptr(self.state + LS_STACK_LAST) else { return false; };
        if last < relocated || offset > last - relocated
            || !write_ptr(self.state + LS_TOP, relocated + offset) { return false; }
        status == Ok(0)
    }
    fn unary(&self, target: usize, argument: usize) -> Option<usize> {
        if !in_image(self.image, target, 1) { return None; }
        let status: Result<usize, u32> = guest::exec::with_guest_fs(||
            elixir_win::guard::guarded(|| unsafe {
                let call: unsafe extern "sysv64" fn(usize) -> usize =
                    std::mem::transmute(target);
                Ok(call(argument))
            }, Err));
        status.ok()
    }
    fn destroy(&self, value: &mut Variant) -> bool {
        if value.policy == 0 { return true; }
        let policy = value.policy;
        value.policy = 0;
        if !in_image(self.image, policy, 24) { return false; }
        let Some(destructor) = read_ptr(policy + 16) else { return false; };
        self.unary(destructor, value.value.as_mut_ptr() as usize).is_some()
    }
    fn convert(&self, index: usize, expected_type: usize, expected_class: usize,
        result: &mut Variant) -> Result<(), String> {
        let base = read_ptr(self.state + LS_BASE).filter(|&p| plausible_ptr(p))
            .ok_or("replicatesignal: argument metadata or stack is unreadable")?;
        let top = read_ptr(self.state + LS_TOP)
            .ok_or("replicatesignal: argument metadata or stack is unreadable")?;
        if index == 0 || index > MAX_ARGUMENTS + 1 || top < base
            || top - base < index * TVALUE_STRIDE
            || !in_image(self.image, expected_type, TYPE_KIND + 4) {
            return Err("replicatesignal: argument metadata or stack is unreadable".into());
        }
        let kind = read_u32(expected_type + TYPE_KIND)
            .ok_or("replicatesignal: argument metadata or value is unreadable")?;
        let cell = read_cell(base + (index - 1) * TVALUE_STRIDE)
            .ok_or("replicatesignal: argument metadata or value is unreadable")?;
        let tag = cell_tag(&cell);
        let any = kind == KIND_VARIANT;
        if tag == TAG_NIL && kind == KIND_INSTANCE {
            let empty = [0usize; 2];
            result.ty = expected_type;
            if self.protected(self.image + INSTANCE_RVA,
                [&mut result.policy as *mut usize as usize, empty.as_ptr() as usize, 0, 0, 0, 0])
                && result.policy != 0 { return Ok(()); }
            return Err("replicatesignal: nil Instance conversion failed".into());
        }
        match tag {
            TAG_NUMBER => {
                let value = cell_number(&cell);
                if !value.is_finite() {
                    return Err("replicatesignal: numeric arguments must be finite".into());
                }
                if kind == 2 {
                    if value != value.trunc() || value < i32::MIN as f64
                        || value > i32::MAX as f64 {
                        return Err("replicatesignal: this signal argument requires an int32".into());
                    }
                    let integer = value as i32;
                    result.ty = expected_type;
                    if !self.protected(self.image + INTEGER_RVA,
                        [&mut result.policy as *mut usize as usize, &integer as *const i32 as usize,
                         0, 0, 0, 0]) {
                        return Err("replicatesignal: integer argument conversion faulted".into());
                    }
                    return if result.policy != 0 { Ok(()) } else {
                        Err("replicatesignal: integer argument conversion did not produce a value".into())
                    };
                }
                if kind == 4 {
                    if value.abs() > f32::MAX as f64 {
                        return Err("replicatesignal: float argument is out of range".into());
                    }
                    let number = value as f32;
                    result.ty = expected_type;
                    if !self.protected(self.image + FLOAT_RVA,
                        [&mut result.policy as *mut usize as usize, &number as *const f32 as usize,
                         0, 0, 0, 0]) {
                        return Err("replicatesignal: float argument conversion faulted".into());
                    }
                    return if result.policy != 0 { Ok(()) } else {
                        Err("replicatesignal: float argument conversion did not produce a value".into())
                    };
                }
                if kind == 3 {
                    if value != value.trunc() || value < -9_223_372_036_854_775_808.0
                        || value >= 9_223_372_036_854_775_808.0 {
                        return Err("replicatesignal: this signal argument requires an in-range int64".into());
                    }
                    let integer = value as i64;
                    result.ty = expected_type;
                    if self.protected(self.image + INT64_RVA,
                        [&mut result.policy as *mut usize as usize, &integer as *const i64 as usize,
                         0, 0, 0, 0]) && result.policy != 0 { return Ok(()); }
                    return Err("replicatesignal: int64 argument conversion failed".into());
                }
                if kind != 5 && !any {
                    return Err("replicatesignal: numeric argument does not match the signal signature".into());
                }
            }
            TAG_BOOLEAN if kind != 1 && !any =>
                return Err("replicatesignal: boolean argument type mismatch".into()),
            TAG_STRING if kind != 6 && !any =>
                return Err("replicatesignal: string argument type or length is invalid".into()),
            TAG_VECTOR if kind != 12 && !any =>
                return Err("replicatesignal: Vector3 argument type mismatch".into()),
            TAG_USERDATA => {
                let userdata = cell_ptr(&cell);
                let length = read_u32(userdata + 4).unwrap_or(0);
                if !plausible_ptr(userdata) || length > 4096
                    || read_u8(userdata + 1) != Some(TAG_USERDATA as u8) {
                    return Err("replicatesignal: userdata argument is unreadable".into());
                }
            }
            TAG_TABLE if kind != KIND_ARRAY && kind != KIND_DICTIONARY && !any =>
                return Err("replicatesignal: table argument type mismatch".into()),
            TAG_BUFFER if kind != KIND_BUFFER && !any =>
                return Err("replicatesignal: buffer argument type mismatch".into()),
            TAG_NIL if kind != KIND_NULL && !any =>
                return Err("replicatesignal: nil does not match the signal signature".into()),
            TAG_NIL | TAG_BOOLEAN | TAG_STRING | TAG_VECTOR | TAG_TABLE | TAG_BUFFER => {},
            _ => return Err("replicatesignal: this argument kind has no verified replication conversion".into()),
        }
        if !self.protected(self.image + CONVERT_RVA,
            [self.state, index, result as *mut Variant as usize, 0, 0, 0]) {
            return Err("replicatesignal: native value conversion failed".into());
        }
        if tag == TAG_TABLE && kind == KIND_DICTIONARY
            && in_image(self.image, result.ty, TYPE_KIND + 4)
            && read_u32(result.ty + TYPE_KIND) == Some(KIND_ARRAY) {
            let array = usize::from_le_bytes(result.value[..8].try_into().unwrap());
            let range = read_u64_pair(array);
            if plausible_ptr(array) && range.is_some_and(|[begin, end]| begin == end) {
                if !self.destroy(result) {
                    return Err("replicatesignal: empty table cleanup failed".into());
                }
                let mut empty = [0usize; 2];
                let created = self.protected(self.image + EMPTY_DICTIONARY_RVA,
                    [empty.as_mut_ptr() as usize, 0, 0, 0, 0, 0]);
                result.ty = expected_type;
                let assigned = created && empty[0] != 0 && empty[1] != 0
                    && self.protected(self.image + DICTIONARY_RVA,
                        [&mut result.policy as *mut usize as usize,
                         empty.as_ptr() as usize, 0, 0, 0, 0]);
                let released = self.unary(self.image + RELEASE_RVA, empty.as_mut_ptr() as usize)
                    .is_some();
                if !assigned || !released || result.policy == 0 {
                    return Err("replicatesignal: empty Dictionary conversion failed".into());
                }
            }
        }
        let actual_kind = if in_image(self.image, result.ty, TYPE_KIND + 4) {
            read_u32(result.ty + TYPE_KIND)
        } else { None };
        if actual_kind.is_none() || !any && result.ty != expected_type
            || result.policy == 0 && actual_kind != Some(KIND_NULL) {
            return Err("replicatesignal: argument does not match the signal's declared type".into());
        }
        if kind == KIND_INSTANCE && expected_class != 0 {
            let instance = usize::from_le_bytes(result.value[..8].try_into().unwrap());
            let class = read_ptr(instance + INSTANCE_CLASS_DESCRIPTOR).unwrap_or(0);
            if !self.guest.is_instance(instance) || !derives_from(class, expected_class) {
                return Err("replicatesignal: Instance argument has the wrong class".into());
            }
        }
        Ok(())
    }

    fn pack_tuple(&self, first: usize, count: usize, ty: usize,
        result: &mut Variant) -> Result<(), String> {
        if count > MAX_ARGUMENTS {
            return Err("replicatesignal: Tuple construction failed".into());
        }
        let any_type = self.image + VARIANT_TYPE_STORAGE_RVA;
        if !self.protected(self.image + VARIANT_TYPE_RVA, [0; 6])
            || read_u32(any_type + TYPE_KIND) != Some(KIND_VARIANT) {
            return Err("replicatesignal: Tuple value type is unavailable".into());
        }
        let mut shared = [0usize; 2];
        let length = count as i32;
        let created = self.protected(self.image + ARRAY_RVA,
            [shared.as_mut_ptr() as usize, &length as *const i32 as usize, 0, 0, 0, 0]);
        let mut temporary = Variant::default();
        let outcome = (|| -> Result<(), String> {
            if !created || shared[0] == 0 || shared[1] == 0 {
                return Err("replicatesignal: Tuple construction failed".into());
            }
            let range = read_u64_pair(shared[0])
                .ok_or("replicatesignal: Tuple construction failed")?;
            let [begin, end] = range;
            if end < begin || end - begin != count * std::mem::size_of::<Variant>()
                || count > 0 && !plausible_ptr(begin) {
                return Err("replicatesignal: Tuple construction failed".into());
            }
            for i in 0..count {
                temporary = Variant::default();
                let converted = self.convert(first + i, any_type, 0, &mut temporary);
                converted?;
                let destination = begin + i * std::mem::size_of::<Variant>();
                if read_ptr(destination + 8) != Some(0)
                    || !write_ptr(destination, temporary.ty) {
                    return Err("replicatesignal: Tuple preparation failed".into());
                }
                if !self.protected(self.image + MOVE_VARIANT_RVA,
                    [destination + 8, &mut temporary.policy as *mut usize as usize, 0, 0, 0, 0])
                    || temporary.policy != 0 {
                    return Err("replicatesignal: Tuple preparation failed".into());
                }
            }
            result.ty = ty;
            if !self.protected(self.image + TUPLE_RVA,
                [&mut result.policy as *mut usize as usize,
                 shared.as_ptr() as usize, 0, 0, 0, 0]) || result.policy == 0 {
                return Err("replicatesignal: Tuple construction failed".into());
            }
            Ok(())
        })();
        let temporary_clean = self.destroy(&mut temporary);
        let shared_clean = self.unary(self.image + RELEASE_RVA,
            shared.as_mut_ptr() as usize).is_some();
        if !temporary_clean || !shared_clean {
            return Err("replicatesignal: Tuple preparation failed".into());
        }
        outcome
    }

    fn replicate(&self) -> Result<(), String> {
        let invalid = "replicatesignal: invalid or unreadable signal";
        let base = read_ptr(self.state + LS_BASE).filter(|&p| plausible_ptr(p))
            .ok_or(invalid)?;
        let top = read_ptr(self.state + LS_TOP).ok_or(invalid)?;
        if top < base || (top - base) % TVALUE_STRIDE != 0 { return Err(invalid.into()); }
        let count = (top - base) / TVALUE_STRIDE;
        if count == 0 || count > MAX_ARGUMENTS + 1
            || read_u8(self.state + 1) != Some(9)
            || read_ptr(self.state + LS_GLOBAL) != Some(GLOBAL_STATE.load(Ordering::Acquire))
            || read_u32(base + 12) != Some(TAG_USERDATA) {
            return Err(invalid.into());
        }
        let userdata = read_ptr(base).filter(|&p| plausible_ptr(p)).ok_or(invalid)?;
        let signal_tag = read_u32(self.image + SIGNAL_TAG_RVA).ok_or(invalid)?;
        if signal_tag >= 128 || read_u8(userdata + 3) != Some(signal_tag as u8)
            || read_u8(userdata + 1) != Some(TAG_USERDATA as u8)
            || read_u32(userdata + 4) != Some(40) {
            return Err(invalid.into());
        }
        let event = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p)).ok_or(invalid)?;
        let descriptor = read_ptr(event).filter(|&p| plausible_ptr(p)).ok_or(invalid)?;
        let mut owner = read_u64_pair(event + 0x18).ok_or(invalid)?;
        if !plausible_ptr(owner[0]) || !plausible_ptr(owner[1])
            || read_u32(descriptor + 0x20) != Some(1)
            || !event_descriptor_type(self.image, descriptor) {
            return Err(invalid.into());
        }
        let strong = read_i64(owner[1] + 8)
            .ok_or("replicatesignal: signal owner has expired")?;
        if strong < 0 || strong == i64::MAX {
            return Err("replicatesignal: signal owner has expired".into());
        }
        if self.unary(self.image + WEAK_LOCK_RVA, owner[1]) != Some(owner[1]) {
            return Err("replicatesignal: signal owner could not be retained".into());
        }
        let mut values = [Variant::default(); MAX_ARGUMENTS];
        let outcome = (|| -> Result<(), String> {
            let class = read_ptr(owner[0] + INSTANCE_CLASS_DESCRIPTOR).unwrap_or(0);
            let declaring = read_ptr(descriptor + 0x30).unwrap_or(0);
            if !self.guest.is_instance(owner[0]) || !derives_from(class, declaring)
                || read_u64_pair(event + 0x18) != Some(owner) {
                return Err("replicatesignal: signal owner changed during retention".into());
            }
            let [begin, end, capacity] = read_u64_triple(descriptor + 0x60)
                .ok_or("replicatesignal: signal signature is unreadable or exceeds the supported bound")?;
            if end < begin || capacity < end || (end - begin) % ARGUMENT_STRIDE != 0
                || (end - begin) / ARGUMENT_STRIDE > MAX_ARGUMENTS
                || [begin, end, capacity].iter().any(|&p| p != 0 && !plausible_ptr(p)) {
                return Err("replicatesignal: signal signature is unreadable or exceeds the supported bound".into());
            }
            let signature_count = (end - begin) / ARGUMENT_STRIDE;
            let value_count = count - 1;
            let mut metadata = [(0usize, 0usize, 0u32); MAX_ARGUMENTS];
            for (i, item) in metadata.iter_mut().enumerate().take(signature_count) {
                let address = begin + i * ARGUMENT_STRIDE;
                let ty = read_ptr(address + 8);
                let class = read_ptr(address + 24);
                let kind = ty.filter(|&p| in_image(self.image, p, TYPE_KIND + 4))
                    .and_then(|p| read_u32(p + TYPE_KIND));
                let (Some(ty), Some(class), Some(kind)) = (ty, class, kind) else {
                    return Err("replicatesignal: argument signature is unreadable or has a nonterminal Tuple".into());
                };
                if kind == KIND_TUPLE && i + 1 != signature_count {
                    return Err("replicatesignal: argument signature is unreadable or has a nonterminal Tuple".into());
                }
                *item = (ty, class, kind);
            }
            let trailing_tuple = signature_count > 0 && metadata[signature_count - 1].2 == KIND_TUPLE;
            if trailing_tuple && value_count < signature_count - 1
                || !trailing_tuple && value_count != signature_count {
                return Err("replicatesignal: argument count does not match the signal signature".into());
            }
            let mut check = ValueCheck::new(self.image);
            for i in 0..value_count {
                let value = read_cell(base + (i + 1) * TVALUE_STRIDE)
                    .ok_or("replicatesignal: argument is unreadable")?;
                check.check(&value, 0).map_err(str::to_owned)?;
            }
            for (i, &(ty, class, kind)) in metadata.iter().enumerate().take(signature_count) {
                if kind == KIND_TUPLE {
                    self.pack_tuple(i + 2, value_count - i, ty, &mut values[i])?;
                } else {
                    self.convert(i + 2, ty, class, &mut values[i])?;
                }
            }
            let vtable = read_ptr(owner[0]).unwrap_or(0);
            let target = read_ptr(vtable + 0x20).unwrap_or(0);
            if !in_image(self.image, vtable, 0x28) || !in_image(self.image, target, 1) {
                return Err("replicatesignal: replication dispatch is unavailable".into());
            }
            let start = values.as_ptr() as usize;
            let finish = start + signature_count * std::mem::size_of::<Variant>();
            let arguments = [start, finish, finish];
            let address = [0u64; 2];
            if !self.protected(target, [owner[0], descriptor,
                arguments.as_ptr() as usize, address.as_ptr() as usize, 0, 0]) {
                return Err("replicatesignal: engine replication dispatch faulted".into());
            }
            Ok(())
        })();
        let mut cleaned = true;
        for value in &mut values { if !self.destroy(value) { cleaned = false; } }
        if self.unary(self.image + RELEASE_RVA, owner.as_mut_ptr() as usize).is_none() {
            cleaned = false;
        }
        if !cleaned {
            return Err("replicatesignal: temporary argument ownership cleanup failed".into());
        }
        outcome
    }
}

fn push_cell(state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if guest::memory::write_raw(top, &cell) && write_ptr(state + LS_TOP, top + TVALUE_STRIDE) {
        1
    } else { 0 }
}
fn push_result(state: usize, outcome: Result<(), String>) -> i32 {
    match outcome {
        Ok(()) => push_cell(state, 1, TAG_BOOLEAN),
        Err(reason) => {
            if push_cell(state, 0, TAG_NIL) == 0 { return 0; }
            if crate::native::fs::push_bytes(state, reason.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}
fn dispatch(state: usize) -> Result<(), String> {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 || !build_verified(image)
        || read_u8(state + 1) != Some(9)
        || read_ptr(state + LS_GLOBAL) != Some(GLOBAL_STATE.load(Ordering::Acquire)) {
        return Err("replicatesignal: caller belongs to an unavailable game session".into());
    }
    let mut guest = Guest::new();
    if !guest.attach_at(image) || guest.image_base() != image
        || guest.data_model() != DATA_MODEL.load(Ordering::Acquire) {
        return Err("replicatesignal: caller belongs to an unavailable game session".into());
    }
    Replication { guest: &guest, image, state,
        bridge: PROTECTED_BRIDGE.load(Ordering::Acquire),
        adapter: PROTECTED_ADAPTER.load(Ordering::Acquire) }.replicate()
}
unsafe extern "sysv64" fn replicatesignal_raw(state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_result(state, dispatch(state))
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let image = snapshot.image_base;
    if !build_verified(image) {
        return Err("signal replication ABI is not verified for this game build".into());
    }
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&p| plausible_ptr(p))
        .ok_or("signal replication guest VM is unavailable")?;
    let mut guest = Guest::new();
    if !guest.attach_at(image) || guest.image_base() != image || guest.data_model() == 0 {
        return Err("signal replication game session is unavailable".into());
    }
    let mut page = ThunkPage::new()
        .ok_or("signal replication ABI bridges are unavailable")?;
    let bridge = page.bridge3(image + RAW_RUN_PROTECTED_RVA)
        .ok_or("signal replication ABI bridges are unavailable")?;
    let adapter = page.protected_call_adapter()
        .ok_or("signal replication ABI bridges are unavailable")?;
                                                                            
                                                            
    IMAGE_BASE.store(0, Ordering::Release);
    GLOBAL_STATE.store(global, Ordering::Release);
    DATA_MODEL.store(guest.data_model(), Ordering::Release);
    PROTECTED_BRIDGE.store(bridge, Ordering::Release);
    PROTECTED_ADAPTER.store(adapter, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(image + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(image + SET_FIELD_RVA);
        let name = c"__synx_replicatesignal_raw";
        push(snapshot.lua_state, replicatesignal_raw, name.as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
    });
    IMAGE_BASE.store(image, Ordering::Release);
    Ok(())
}

            
           
                 
           
                                        
                                                       
                                                        
                                                             
                                                             
                                                                      
     
           
                           
                                                                                                           
     
           
                                                                       
                                           
                                             
                                                            
                                                                 
                                          
                                                                      
                                                        
                                                   
                                                           
                                          
                                                                                               
     
           
                                            
                                    
                                                 
                                             
                                   
                                       
                                                                                    
                                                                              
                                                                
                                                           
                                                                 
                                                                             
                                                                
                                                                           
                                           
                                                                                            
     
 

/// Former `-- @wrapper replication.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local replicate = __synx_replicatesignal_raw
assert(type(replicate) == "function", "signal replication provider is unavailable")
function replicatesignal(signal, ...)
    assert(typeof(signal) == "RBXScriptSignal", "replicatesignal expects an RBXScriptSignal")
    local accepted, reason = replicate(signal, ...)
    if accepted ~= true then error(reason or "replicatesignal: native dispatch failed", 2) end
end"#;