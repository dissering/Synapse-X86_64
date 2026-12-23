                                                                             
                                                                    

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use xxhash_rust::xxh32::xxh32;

use guest::layout::{LS_BASE, LS_BASE_CI, LS_CALL_INFO, LS_STACK, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, write_ptr, write_raw};

use crate::native::support;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const CREATE_TABLE_RVA: usize = 0x236_5184;
const SET_TABLE_RVA: usize = 0x236_4756;
const LUA_GLOBALSINDEX: i32 = -10002;
const CLOSURE_IS_C: usize = 3;
const CLOSURE_NUPS: usize = 5;
const L_UPREFS: usize = 0x20;
                                                                            
                                                                  
const C_UPVALS: usize = 0x30;
                                                                         
const UPVAL_VALUE_PTR: usize = 0x08;
const NEW_LCLOSURE_RVA: usize = 0x245_6960;
const GC_BARRIER_RVA: usize = 0x27b_d181;
const PROTO_CHILDREN: usize = 0x90;
const PROTO_CONSTANTS: usize = 0x60;
const PROTO_CODE: usize = 0x68;
const PROTO_SIZECODE: usize = 0xb4;
                                                                         
const PROTO_SIZEP: usize = 0x9c;
const PROTO_SIZEK: usize = 0xa8;
const PROTO_NUPS: usize = 6;
const TAG_UPVALUE: u32 = 15;
const MAX_PROTO_ITEMS: usize = 4096;
const CALL_INFO_STRIDE: usize = 0x30;
const MAX_STACK_LEVEL: usize = 128;
const MAX_STACK_SLOTS: usize = 256;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);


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

fn argument(lua_state: usize, index: usize) -> Option<(usize, u32)> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let cell = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if cell >= top { return None; }
    Some((cell, read_u32(cell + 12)?))
}

fn closure(lua_state: usize) -> Option<usize> {
    closure_argument(lua_state, 1)
}

fn closure_argument(lua_state: usize, index: usize) -> Option<usize> {
    let (cell, tag) = argument(lua_state, index)?;
    if tag != TAG_FUNCTION { return None; }
    read_ptr(cell).filter(|&ptr| plausible_ptr(ptr))
}

fn proto(lua_state: usize) -> Option<(usize, usize)> {
    let closure = closure(lua_state)?;
    if read_u8(closure + CLOSURE_IS_C)? != 0 { return None; }
    let proto = read_ptr(closure + 0x18).filter(|&ptr| plausible_ptr(ptr))?;
    Some((closure, proto))
}

fn index(lua_state: usize) -> Option<usize> {
    let (cell, tag) = argument(lua_state, 2)?;
    if tag != TAG_NUMBER { return None; }
    let value = f64::from_bits(read_ptr(cell)? as u64);
    if value.is_finite() && value >= 1.0 && value <= MAX_PROTO_ITEMS as f64 && value.fract() == 0.0 {
        Some(value as usize)
    } else { None }
}

fn proto_count(proto: usize, offset: usize) -> Option<usize> {
    let count = read_u32(proto + offset)? as usize;
    (count <= MAX_PROTO_ITEMS).then_some(count)
}

fn replacement(lua_state: usize) -> Option<[u8; TVALUE_STRIDE]> {
    let (address, tag) = argument(lua_state, 3)?;
    if tag > 12 { return None; }
    let mut value = [0u8; TVALUE_STRIDE];
    read_raw(address, &mut value).then_some(value)
}

fn integer_argument(lua_state: usize, argument_index: usize, maximum: usize) -> Option<usize> {
    let (cell, tag) = argument(lua_state, argument_index)?;
    if tag != TAG_NUMBER { return None; }
    let value = f64::from_bits(read_ptr(cell)? as u64);
    (value.is_finite() && value >= 1.0 && value <= maximum as f64 && value.fract() == 0.0)
        .then_some(value as usize)
}

fn stack_frame(lua_state: usize, level: usize) -> Option<(usize, usize)> {
    if level == 0 || level > MAX_STACK_LEVEL { return None; }
    let ci = read_ptr(lua_state + LS_CALL_INFO)?;
    let base_ci = read_ptr(lua_state + LS_BASE_CI)?;
    let distance = ci.checked_sub(base_ci)?;
    if distance % CALL_INFO_STRIDE != 0 || distance / CALL_INFO_STRIDE > MAX_STACK_LEVEL + 16 {
        return None;
    }
    // Executor stack levels count Lua frames; pcall and other native frames
    // have a null Proto and must not change the requested Lua level.
    let mut frame = ci;
    let mut remaining = level;
    while frame > base_ci {
        frame = frame.checked_sub(CALL_INFO_STRIDE)?;
        if read_ptr(frame + 8)? != 0 {
            remaining -= 1;
            if remaining == 0 { break; }
        }
    }
    if remaining != 0 { return None; }
    let base = read_ptr(frame)?;
    let capacity = read_ptr(frame + 0x18)?;
    let live_top = read_ptr(lua_state + LS_TOP)?;
    let child_function = read_ptr(frame.checked_add(CALL_INFO_STRIDE.checked_add(0x10)?)?)?;
    let top = capacity.min(child_function).min(live_top);
    let stack = read_ptr(lua_state + LS_STACK)?;
    let stack_last = read_ptr(lua_state + LS_STACK_LAST)?;
    if base < stack || top < base || top > stack_last + TVALUE_STRIDE { return None; }
    let bytes = top - base;
    if bytes % TVALUE_STRIDE != 0 || bytes / TVALUE_STRIDE > MAX_STACK_SLOTS { return None; }
    let function = read_ptr(frame + 0x10)?;
    if function < stack || function >= base || read_u32(function + 12)? != TAG_FUNCTION { return None; }
    Some((base, bytes / TVALUE_STRIDE))
}

fn upvalue_address(closure: usize, index: usize) -> Option<(usize, usize)> {
    let count = read_u8(closure + CLOSURE_NUPS)? as usize;
    if index == 0 || index > count { return None; }
    let is_c = read_u8(closure + CLOSURE_IS_C)? != 0;
    let offset = if is_c { C_UPVALS } else { L_UPREFS };
    let address = closure.checked_add(offset + (index - 1) * TVALUE_STRIDE)?;
    if is_c { return Some((address, closure)); }
    let tag = read_u32(address + 12)?;
    if tag <= 12 { return Some((address, closure)); }
    let upval = read_ptr(address).filter(|&ptr| plausible_ptr(ptr))?;
    if tag != TAG_UPVALUE || read_u8(upval + 1)? != tag as u8 { return None; }
    read_ptr(upval + UPVAL_VALUE_PTR)
        .filter(|&ptr| plausible_ptr(ptr))
        .map(|address| (address, upval))
}

fn gc_barrier(lua_state: usize, owner: usize, value: &[u8; TVALUE_STRIDE]) {
    let tag = u32::from_le_bytes(value[12..16].try_into().unwrap());
    if !(5..=12).contains(&tag) { return; }
    let gc = usize::from_le_bytes(value[..8].try_into().unwrap());
    if !plausible_ptr(gc) { return; }
    if read_u8(owner + 2).is_none_or(|marked| marked & 4 == 0)
        || read_u8(gc + 2).is_none_or(|marked| marked & 3 == 0) { return; }
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return; }
    let barrier: unsafe extern "sysv64" fn(usize, usize, usize) =
        unsafe { std::mem::transmute(image + GC_BARRIER_RVA) };
    guest::exec::with_guest_fs(|| unsafe { barrier(lua_state, owner, gc) });
}

fn push_value(lua_state: usize, cell: &[u8; TVALUE_STRIDE]) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if write_raw(top, cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn push_number(lua_state: usize, value: usize) -> i32 {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as f64).to_bits().to_le_bytes());
    cell[12..].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    push_value(lua_state, &cell)
}

fn push_signed_number(lua_state: usize, value: i64) -> i32 {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as f64).to_bits().to_le_bytes());
    cell[12..].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    push_value(lua_state, &cell)
}

fn push_nil(lua_state: usize) -> i32 {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[12..].copy_from_slice(&TAG_NIL.to_le_bytes());
    push_value(lua_state, &cell)
}

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    push_value(lua_state, &cell)
}

unsafe extern "sysv64" fn equalproto(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let equal = (|| -> Option<bool> {
        let left = closure_argument(lua_state, 1)?;
        let right = closure_argument(lua_state, 2)?;
        if read_u8(left + CLOSURE_IS_C)? != 0 || read_u8(right + CLOSURE_IS_C)? != 0 {
            return Some(false);
        }
        let left_proto = read_ptr(left + 0x18).filter(|&p| plausible_ptr(p))?;
        let right_proto = read_ptr(right + 0x18).filter(|&p| plausible_ptr(p))?;
        Some(left_proto == right_proto)
    })().unwrap_or(false);
    push_bool(lua_state, equal)
}

fn resolved_upref(mut value: [u8; TVALUE_STRIDE], is_c: bool) -> Option<[u8; TVALUE_STRIDE]> {
    let tag = u32::from_le_bytes(value[12..16].try_into().ok()?);
                                                                            
                                                              
    if !is_c && tag >= 13 {
        let upval = usize::from_le_bytes(value[..8].try_into().ok()?);
        if tag != TAG_UPVALUE || !plausible_ptr(upval) || read_u8(upval + 1) != Some(tag as u8) { return None; }
        let target = read_ptr(upval + UPVAL_VALUE_PTR).filter(|&ptr| plausible_ptr(ptr))?;
        if !read_raw(target, &mut value) { return None; }
    }
    if u32::from_le_bytes(value[12..16].try_into().ok()?) > 12 { return None; }
    Some(value)
}

unsafe extern "sysv64" fn nups(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let count = closure(lua_state).and_then(|ptr| read_u8(ptr + CLOSURE_NUPS)).unwrap_or(0);
    push_number(lua_state, count as usize)
}

unsafe extern "sysv64" fn getupvalue(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(closure) = closure(lua_state) else { return push_nil(lua_state); };
    let Some(index) = index(lua_state) else { return push_nil(lua_state); };
    let Some(count) = read_u8(closure + CLOSURE_NUPS) else { return push_nil(lua_state); };
    if index > count as usize { return push_nil(lua_state); }
    let is_c = read_u8(closure + CLOSURE_IS_C) == Some(1);
    let offset = if is_c { C_UPVALS } else { L_UPREFS };
    let Some(address) = closure.checked_add(offset + (index - 1) * TVALUE_STRIDE) else { return push_nil(lua_state); };
    let mut value = [0u8; TVALUE_STRIDE];
    if !read_raw(address, &mut value) { return push_nil(lua_state); }
                                                                            
                                                          
    match resolved_upref(value, is_c) {
        Some(value) => push_value(lua_state, &value),
        None => push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn setupvalue(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if let (Some(closure), Some(index), Some(value)) =
        (closure(lua_state), index(lua_state), replacement(lua_state))
    {
        if let Some((address, owner)) = upvalue_address(closure, index) {
            if write_raw(address, &value) { gc_barrier(lua_state, owner, &value); }
        }
    }
    0
}

unsafe extern "sysv64" fn numstack(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let count = integer_argument(lua_state, 1, MAX_STACK_LEVEL)
        .and_then(|level| stack_frame(lua_state, level))
        .map(|(_, count)| count).unwrap_or(0);
    push_number(lua_state, count)
}

unsafe extern "sysv64" fn getstack(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(level) = integer_argument(lua_state, 1, MAX_STACK_LEVEL) else { return push_nil(lua_state); };
    let Some(slot) = integer_argument(lua_state, 2, MAX_STACK_SLOTS) else { return push_nil(lua_state); };
    let Some((base, count)) = stack_frame(lua_state, level) else { return push_nil(lua_state); };
    if slot > count { return push_nil(lua_state); }
    let mut value = [0u8; TVALUE_STRIDE];
    if !read_raw(base + (slot - 1) * TVALUE_STRIDE, &mut value)
        || u32::from_le_bytes(value[12..16].try_into().unwrap()) > 12 { return push_nil(lua_state); }
    push_value(lua_state, &value)
}

unsafe extern "sysv64" fn setstack(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if let (Some(level), Some(slot), Some(value)) =
        (integer_argument(lua_state, 1, MAX_STACK_LEVEL),
         integer_argument(lua_state, 2, MAX_STACK_SLOTS), replacement(lua_state))
    {
        if let Some((base, count)) = stack_frame(lua_state, level) {
            if slot <= count
                && write_raw(base + (slot - 1) * TVALUE_STRIDE, &value) {
                    gc_barrier(lua_state, lua_state, &value);
                }
        }
    }
    0
}

unsafe extern "sysv64" fn numconstants(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let count = proto(lua_state).and_then(|(_, proto)| proto_count(proto, PROTO_SIZEK)).unwrap_or(0);
    push_number(lua_state, count)
}

unsafe extern "sysv64" fn getconstant(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some((_, proto)) = proto(lua_state) else { return push_nil(lua_state); };
    let Some(index) = index(lua_state) else { return push_nil(lua_state); };
    let Some(count) = proto_count(proto, PROTO_SIZEK) else { return push_nil(lua_state); };
    if index > count { return push_nil(lua_state); }
    let Some(array) = read_ptr(proto + PROTO_CONSTANTS).filter(|&ptr| plausible_ptr(ptr)) else { return push_nil(lua_state); };
    let Some(address) = array.checked_add((index - 1) * TVALUE_STRIDE) else { return push_nil(lua_state); };
    let mut value = [0u8; TVALUE_STRIDE];
    if !read_raw(address, &mut value) { return push_nil(lua_state); }
    if u32::from_le_bytes(value[12..16].try_into().unwrap()) > 12 { return push_nil(lua_state); }
    push_value(lua_state, &value)
}

unsafe extern "sysv64" fn setconstant(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if let (Some((_, proto)), Some(index), Some(value)) =
        (proto(lua_state), index(lua_state), replacement(lua_state))
    {
        if let Some(count) = proto_count(proto, PROTO_SIZEK) {
            if index <= count {
                if let Some(array) = read_ptr(proto + PROTO_CONSTANTS).filter(|&ptr| plausible_ptr(ptr)) {
                    if let Some(address) = array.checked_add((index - 1) * TVALUE_STRIDE) {
                        let new_tag = u32::from_le_bytes(value[12..16].try_into().unwrap());
                        let old_tag = read_u32(address + 12).unwrap_or(u32::MAX);
                        if new_tag == old_tag && write_raw(address, &value) {
                            gc_barrier(lua_state, proto, &value);
                        }
                    }
                }
            }
        }
    }
    0
}

unsafe extern "sysv64" fn numprotos(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let count = proto(lua_state).and_then(|(_, proto)| proto_count(proto, PROTO_SIZEP)).unwrap_or(0);
    push_number(lua_state, count)
}

unsafe extern "sysv64" fn codehash(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some((_, proto)) = proto(lua_state) else { return push_nil(lua_state); };
    let Some(count) = proto_count(proto, PROTO_SIZECODE) else { return push_nil(lua_state); };
    if count == 0 || count > MAX_DISASM_CODE_WORDS { return push_nil(lua_state); }
    let Some(code) = read_ptr(proto + PROTO_CODE).filter(|&p| plausible_ptr(p)) else {
        return push_nil(lua_state);
    };
    let Some(bytes) = count.checked_mul(4) else { return push_nil(lua_state); };
    let mut buffer = vec![0u8; bytes];
    if !read_raw(code, &mut buffer) { return push_nil(lua_state); }
    if let Some(constants_count) = proto_count(proto, PROTO_SIZEK) {
        if constants_count > 0 {
            let take = constants_count.min(4096);
            if let Some(pointer) = read_ptr(proto + PROTO_CONSTANTS).filter(|&p| plausible_ptr(p)) {
                let constant_bytes = take.saturating_mul(TVALUE_STRIDE);
                let old_len = buffer.len();
                buffer.resize(old_len + constant_bytes, 0);
                let _ = read_raw(pointer, &mut buffer[old_len..]);
            }
        }
    }
    let hash = xxh32(&buffer, 0) as i32;
    push_signed_number(lua_state, i64::from(hash))
}

unsafe extern "sysv64" fn getproto(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some((parent, proto)) = proto(lua_state) else { return push_nil(lua_state); };
    let Some(index) = index(lua_state) else { return push_nil(lua_state); };
    let Some(count) = proto_count(proto, PROTO_SIZEP) else { return push_nil(lua_state); };
    if index > count { return push_nil(lua_state); }
    let Some(array) = read_ptr(proto + PROTO_CHILDREN).filter(|&ptr| plausible_ptr(ptr)) else { return push_nil(lua_state); };
    let Some(child_ptr) = array.checked_add((index - 1) * 8) else { return push_nil(lua_state); };
    let Some(child) = read_ptr(child_ptr).filter(|&ptr| plausible_ptr(ptr)) else { return push_nil(lua_state); };
    let Some(parent_proto) = read_ptr(parent + 0x18).filter(|&ptr| plausible_ptr(ptr))
        else { return push_nil(lua_state); };
                                                                              
                                                                            
                                                                            
    let Some(sizecode) = read_u32(child + PROTO_SIZECODE) else { return push_nil(lua_state); };
    if sizecode == 0 || sizecode > 1_000_000 { return push_nil(lua_state); }
    let Some(code) = read_ptr(child + PROTO_CODE).filter(|&ptr| plausible_ptr(ptr)) else { return push_nil(lua_state); };
    if read_u32(code).is_none() { return push_nil(lua_state); }
    let Some(nups) = read_u8(child + PROTO_NUPS) else { return push_nil(lua_state); };
    let Some(env) = read_ptr(parent + 0x10).filter(|&ptr| plausible_ptr(ptr)) else { return push_nil(lua_state); };
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return push_nil(lua_state); }
    let allocate: unsafe extern "sysv64" fn(usize, i32, usize, usize) -> usize =
        unsafe { std::mem::transmute(image + NEW_LCLOSURE_RVA) };
    let closure = guest::exec::with_guest_fs(|| unsafe { allocate(lua_state, i32::from(nups), env, child) });
    if !plausible_ptr(closure) { return push_nil(lua_state); }
    if !crate::native::proto_hook::record_inspection(
        lua_state, closure, parent, child, parent_proto, child_ptr) { return push_nil(lua_state); }
    let mut value = [0u8; TVALUE_STRIDE];
    value[..8].copy_from_slice(&closure.to_le_bytes());
    value[12..].copy_from_slice(&TAG_FUNCTION.to_le_bytes());
    push_value(lua_state, &value)
}

fn child_proto(parent: usize, index: usize) -> Option<usize> {
    if index == 0 || read_u8(parent + CLOSURE_IS_C)? != 0 { return None; }
    let proto = read_ptr(parent + 0x18).filter(|&ptr| plausible_ptr(ptr))?;
    let count = proto_count(proto, PROTO_SIZEP)?;
    if index > count { return None; }
    let array = read_ptr(proto + PROTO_CHILDREN).filter(|&ptr| plausible_ptr(ptr))?;
    read_ptr(array.checked_add((index - 1) * 8)?).filter(|&ptr| plausible_ptr(ptr))
}

fn matches_proto(child: usize, candidate: usize) -> bool {
    read_u8(candidate + CLOSURE_IS_C) == Some(0)
        && read_ptr(candidate + 0x18) == Some(child)
}

unsafe extern "sysv64" fn getactiveprotos(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let (Some(parent), Some(index)) = (closure(lua_state), index(lua_state)) else { return 0; };
    let Some(child) = child_proto(parent, index) else { return 0; };
    crate::native::gc::push_matching(lua_state, false, |candidate, tag| {
        tag == TAG_FUNCTION as u8
            && matches_proto(child, candidate)
    })
}

const RUNTIME_TO_CANONICAL_RVA: usize = 0x7A6_328;
const RUNTIME_MAP_FNV64: u64 = 0xc310_c52d_17d7_50f1;
const MAX_DISASM_CODE_WORDS: usize = 1 << 22;
const MAX_DISASM_CONSTANTS: usize = 1 << 20;
const MAX_PRINTED_STRING: usize = 48;
const OPCODE_NAMES: [&str; 95] = [
    "NOP", "BREAK", "LOADNIL", "LOADB", "LOADN", "LOADK", "MOVE", "GETGLOBAL", "SETGLOBAL",
    "GETUPVAL", "SETUPVAL", "CLOSEUPVALS", "GETIMPORT", "GETTABLE", "SETTABLE", "GETTABLEKS",
    "SETTABLEKS", "GETTABLEN", "SETTABLEN", "NEWCLOSURE", "NAMECALL", "CALL", "RETURN",
    "JUMP", "JUMPBACK", "JUMPIF", "JUMPIFNOT", "JUMPIFEQ", "JUMPIFLE", "JUMPIFLT",
    "JUMPIFNOTEQ", "JUMPIFNOTLE", "JUMPIFNOTLT", "ADD", "SUB", "MUL", "DIV", "MOD", "POW",
    "ADDK", "SUBK", "MULK", "DIVK", "MODK", "POWK", "AND", "OR", "ANDK", "ORK", "CONCAT",
    "NOT", "MINUS", "LENGTH", "NEWTABLE", "DUPTABLE", "SETLIST", "FORNPREP", "FORNLOOP",
    "FORGLOOP", "FORGPREP_INEXT", "FASTCALL3", "FORGPREP_NEXT", "NATIVECALL", "GETVARARGS",
    "DUPCLOSURE", "PREPVARARGS", "LOADKX", "JUMPX", "FASTCALL", "COVERAGE", "CAPTURE", "SUBRK",
    "DIVRK", "FASTCALL1", "FASTCALL2", "FASTCALL2K", "FORGPREP", "JUMPXEQKNIL", "JUMPXEQKB",
    "JUMPXEQKN", "JUMPXEQKS", "IDIV", "IDIVK", "GETUDATAKS", "SETUDATAKS", "NAMECALLUDATA",
    "NEWCLASSMEMBER", "CALLFB", "CMPPROTO", "FASTPCALL", "NEWCLASS", "CONSTRUCT",
    "FINCONSTRUCT", "GETPRIVATEFIELD", "SETPRIVATEFIELD",
];

fn disasm_fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64,
        |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3))
}

fn runtime_opcode_map(image: usize) -> Option<[u8; 256]> {
    if image == 0 { return None; }
    let mut map = [0u8; 256];
    if !read_raw(image + RUNTIME_TO_CANONICAL_RVA, &mut map) || disasm_fnv64(&map) != RUNTIME_MAP_FNV64
        || map[0x6f] != 85 || map[0x55] != 20 || map[0xa3] != 21 || map[0x96] != 87 {
        return None;
    }
    Some(map)
}

fn opcode_two_word(op: u8) -> bool {
    matches!(op, 7 | 8 | 12 | 15 | 16 | 20 | 27..=32 | 53 | 55 | 58 | 60 | 66 | 74 | 75
        | 77..=80 | 83..=88 | 90 | 91 | 93 | 94)
}

fn format_g14(value: f64) -> String {
    if value == 0.0 { return if value.is_sign_negative() { "-0".into() } else { "0".into() }; }
    if value.is_nan() { return "nan".into(); }
    if value.is_infinite() { return if value > 0.0 { "inf".into() } else { "-inf".into() }; }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let magnitude = value.abs();
    let exponent = magnitude.log10().floor() as i32;
    if !(-4..14).contains(&exponent) {
        let mantissa = magnitude / 10f64.powi(exponent);
        let mut text = format!("{mantissa:.13}");
        if text.contains('.') {
            while text.ends_with('0') { text.pop(); }
            if text.ends_with('.') { text.pop(); }
        }
        let exp_sign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{text}e{exp_sign}{:02}", exponent.abs())
    } else {
        let decimals = (13 - exponent).max(0) as usize;
        let mut text = format!("{magnitude:.decimals$}");
        if text.contains('.') {
            while text.ends_with('0') { text.pop(); }
            if text.ends_with('.') { text.pop(); }
        }
        format!("{sign}{text}")
    }
}

fn quote_disasm_string(data: &[u8], length: usize) -> String {
    let mut out = String::from("'");
    let shown = length.min(MAX_PRINTED_STRING).min(data.len());
    for &byte in &data[..shown] {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'\'' => out.push_str("\\'"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(byte as char),
            other => out.push_str(&format!("\\x{other:02X}")),
        }
    }
    if shown < length { out.push_str("..."); }
    out.push('\'');
    out
}

fn disasm_constant_bytes(k: usize, sizek: usize, index: i32) -> Option<[u8; 16]> {
    if k == 0 || index < 0 || index as usize >= sizek { return None; }
    let address = k.checked_add((index as usize).checked_mul(16)?)?;
    let mut bytes = [0u8; 16];
    read_raw(address, &mut bytes).then_some(bytes)
}

fn disasm_constant_string(k: usize, sizek: usize, index: i32) -> Option<Vec<u8>> {
    let bytes = disasm_constant_bytes(k, sizek, index)?;
    if read_u32_from(&bytes, 12)? != 5 { return None; }
    let pointer = usize::from_le_bytes(bytes[..8].try_into().ok()?);
    if !plausible_ptr(pointer) { return None; }
    let length = read_u32(pointer + 0x14)? as usize;
    if length > 64 * 1024 * 1024 { return None; }
    let take = length.min(1024 * 1024);
    let mut data = vec![0u8; take];
    if take > 0 && !read_raw(pointer + 0x18, &mut data) { return None; }
    Some(data)
}

fn read_u32_from(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes.get(offset..offset + 4).map(|slice| u32::from_le_bytes(slice.try_into().unwrap()))
}

fn disasm_constant_text(k: usize, sizek: usize, index: i32) -> String {
    let Some(bytes) = disasm_constant_bytes(k, sizek, index) else { return "?".into(); };
    let Some(tag) = read_u32_from(&bytes, 12) else { return "?".into(); };
    match tag {
        0 => "nil".into(),
        1 => if bytes[0] != 0 { "true".into() } else { "false".into() },
        3 => format_g14(f64::from_bits(u64::from_le_bytes(bytes[..8].try_into().unwrap()))),
        4 => "vector".into(),
        5 => {
            let pointer = usize::from_le_bytes(bytes[..8].try_into().unwrap());
            if !plausible_ptr(pointer) { return "?".into(); }
            let Some(length) = read_u32(pointer + 0x14).map(|n| n as usize) else { return "?".into(); };
            if length > 64 * 1024 * 1024 { return "?".into(); }
            let take = length.min(MAX_PRINTED_STRING);
            let mut data = vec![0u8; take];
            if take > 0 && !read_raw(pointer + 0x18, &mut data) { return "?".into(); }
            quote_disasm_string(&data, length)
        },
        6 => "table".into(),
        7 => "function".into(),
        8 => "userdata".into(),
        9 => "thread".into(),
        10 => "buffer".into(),
        11 => "class".into(),
        12 => "object".into(),
        _ => "?".into(),
    }
}

fn disasm_constant_ref(k: usize, sizek: usize, index: i32) -> String {
    format!("K{index} ({})", disasm_constant_text(k, sizek, index))
}

fn disasm_import_path(k: usize, sizek: usize, aux: u32) -> String {
    let count = (aux >> 30) as i32;
    let mut out = String::new();
    for slot in 0..count.min(3) {
        let shift = 20 - slot * 10;
        let index = ((aux >> shift) & 1023) as i32;
        let Some(bytes) = disasm_constant_string(k, sizek, index) else { continue; };
        if !out.is_empty() { out.push('.'); }
        out.push_str(&String::from_utf8_lossy(&bytes));
    }
    if out.is_empty() { "?".into() } else { out }
}

fn disasm_capture_name(kind: i32) -> &'static str {
    match kind {
        0 => "VAL",
        1 => "REF",
        2 => "UPVAL",
        _ => "?",
    }
}

fn disasm_reg(index: i32) -> String { format!("R{index}") }
fn disasm_upval(index: i32) -> String { format!("U{index}") }

fn describe_disasm_op(name: &str, k: usize, sizek: usize, pc: usize, insn: u32,
    aux: u32, has_aux: bool) -> String {
    let a = ((insn >> 8) & 0xff) as i32;
    let b = ((insn >> 16) & 0xff) as i32;
    let c = ((insn >> 24) & 0xff) as i32;
    let d = (insn as i32) >> 16;
    let e = (insn as i32) >> 8;
    let aux_int = aux as i32;
    let not_flag = if has_aux { (aux >> 31) as i32 } else { 0 };
    let jump_target = pc as i32 + d + 2;
    let fast_target = pc as i32 + c + 3;
    match name {
        "NOP" | "BREAK" | "NATIVECALL" => "-".into(),
        "LOADNIL" | "CLOSEUPVALS" => disasm_reg(a),
        "LOADB" => {
            let mut out = format!("{}{}", disasm_reg(a), if b != 0 { " true" } else { " false" });
            if c != 0 { out.push_str(&format!(" +{c}")); }
            out
        },
        "LOADN" => format!("{} {d}", disasm_reg(a)),
        "LOADK" | "DUPTABLE" | "DUPCLOSURE" =>
            format!("{} {}", disasm_reg(a), disasm_constant_ref(k, sizek, d)),
        "LOADKX" => format!("{} {}", disasm_reg(a),
            disasm_constant_ref(k, sizek, if has_aux { aux_int } else { 0 })),
        "MOVE" | "NOT" | "MINUS" | "LENGTH" => format!("{} {}", disasm_reg(a), disasm_reg(b)),
        "GETGLOBAL" | "SETGLOBAL" =>
            format!("{} {}", disasm_reg(a), disasm_constant_ref(k, sizek, aux_int)),
        "GETUPVAL" | "SETUPVAL" => format!("{} {}", disasm_reg(a), disasm_upval(b)),
        "GETIMPORT" => format!("{} {} ({})", disasm_reg(a),
            disasm_constant_ref(k, sizek, d), disasm_import_path(k, sizek, aux)),
        "GETTABLE" | "SETTABLE" | "ADD" | "SUB" | "MUL" | "DIV" | "MOD" | "POW" | "AND"
        | "OR" | "IDIV" => format!("{} {} {}", disasm_reg(a), disasm_reg(b), disasm_reg(c)),
        "GETTABLEKS" | "SETTABLEKS" | "NAMECALL" =>
            format!("{} {} {}", disasm_reg(a), disasm_reg(b), disasm_constant_ref(k, sizek, aux_int)),
        "GETTABLEN" | "SETTABLEN" =>
            format!("{} {} [{}]", disasm_reg(a), disasm_reg(b), c + 1),
        "NEWCLOSURE" => format!("{} P{d}", disasm_reg(a)),
        "CALL" => format!("{} nargs={} nresults={}", disasm_reg(a),
            if b != 0 { (b - 1).to_string() } else { "all".into() },
            if c != 0 { (c - 1).to_string() } else { "all".into() }),
        "RETURN" => format!("{} count={}", disasm_reg(a),
            if b != 0 { (b - 1).to_string() } else { "all".into() }),
        "JUMP" | "JUMPBACK" => format!("-> {jump_target}"),
        "JUMPIF" | "JUMPIFNOT" => format!("{} -> {jump_target}", disasm_reg(a)),
        "JUMPIFEQ" | "JUMPIFLE" | "JUMPIFLT" | "JUMPIFNOTEQ" | "JUMPIFNOTLE"
        | "JUMPIFNOTLT" => format!("{} {} -> {jump_target}", disasm_reg(a),
            if has_aux { disasm_reg(aux_int) } else { "R?".into() }),
        "ADDK" | "SUBK" | "MULK" | "DIVK" | "MODK" | "POWK" | "ANDK" | "ORK" | "IDIVK" =>
            format!("{} {} {}", disasm_reg(a), disasm_reg(b), disasm_constant_ref(k, sizek, c)),
        "SUBRK" | "DIVRK" =>
            format!("{} {} {}", disasm_reg(a), disasm_constant_ref(k, sizek, b), disasm_reg(c)),
        "CONCAT" => format!("{} {}..{}", disasm_reg(a), disasm_reg(b), disasm_reg(c)),
        "NEWTABLE" => {
            let hash_size = if (1..=30).contains(&b) { 1i32 << (b - 1) } else { 0 };
            format!("{} hash={} array={}", disasm_reg(a), hash_size,
                if has_aux { aux_int } else { 0 })
        },
        "SETLIST" => format!("{} {} count={} index={}", disasm_reg(a), disasm_reg(b),
            if c != 0 { (c - 1).to_string() } else { "all".into() },
            if has_aux { aux_int } else { 0 }),
        "FORNPREP" | "FORNLOOP" | "FORGPREP" | "FORGPREP_INEXT" | "FORGPREP_NEXT" =>
            format!("{} -> {jump_target}", disasm_reg(a)),
        "FORGLOOP" => {
            let variables = if has_aux { aux_int & 0xff } else { 0 };
            let ipairs = has_aux && (aux & 0x8000_0000) != 0;
            format!("{} vars={}{} -> {jump_target}", disasm_reg(a), variables,
                if ipairs { " ipairs" } else { "" })
        },
        "FASTCALL3" => {
            let reg2 = if has_aux { (aux & 0xff) as i32 } else { 0 };
            let reg3 = if has_aux { ((aux >> 8) & 0xff) as i32 } else { 0 };
            format!("builtin={} {} {} {} -> {fast_target}", a, disasm_reg(b),
                disasm_reg(reg2), disasm_reg(reg3))
        },
        "GETVARARGS" => format!("{} count={}", disasm_reg(a),
            if b != 0 { (b - 1).to_string() } else { "all".into() }),
        "PREPVARARGS" => format!("{a}"),
        "JUMPX" => format!("-> {}", pc as i32 + e + 2),
        "FASTCALL" => format!("builtin={a} -> {fast_target}"),
        "FASTCALL1" => format!("builtin={a} {} -> {fast_target}", disasm_reg(b)),
        "FASTCALL2" => format!("builtin={a} {} {} -> {fast_target}", disasm_reg(b),
            disasm_reg(if has_aux { aux_int } else { 0 })),
        "FASTCALL2K" => format!("builtin={a} {} {} -> {fast_target}", disasm_reg(b),
            disasm_constant_ref(k, sizek, if has_aux { aux_int } else { 0 })),
        "COVERAGE" => format!("{e}"),
        "CAPTURE" => format!("{} {b}", disasm_capture_name(a)),
        "JUMPXEQKNIL" => format!("{} not={} -> {jump_target}", disasm_reg(a), not_flag),
        "JUMPXEQKB" => format!("{}{} not={} -> {jump_target}", disasm_reg(a),
            if has_aux && (aux & 1) != 0 { " true" } else { " false" }, not_flag),
        "JUMPXEQKN" | "JUMPXEQKS" => format!("{} {} not={} -> {jump_target}", disasm_reg(a),
            disasm_constant_ref(k, sizek, if has_aux { (aux & 0xff_ffff) as i32 } else { 0 }), not_flag),
        "GETUDATAKS" | "SETUDATAKS" | "NAMECALLUDATA" =>
            format!("{} {} {}", disasm_reg(a), disasm_reg(b),
                disasm_constant_ref(k, sizek, if has_aux { (aux & 0xffff) as i32 } else { 0 })),
        "NEWCLASSMEMBER" => {
            let is_private = (b & 1) != 0;
            let mut out = format!("{}{}{}", disasm_reg(a),
                if is_private { " private " } else { " public " }, disasm_reg(c));
            if !is_private && has_aux {
                out.push(' ');
                out.push_str(&disasm_constant_ref(k, sizek, aux_int));
            }
            out
        },
        "CALLFB" => format!("{} nargs={} nresults={} fb={}", disasm_reg(a),
            if b != 0 { (b - 1).to_string() } else { "all".into() },
            if c != 0 { (c - 1).to_string() } else { "all".into() },
            if has_aux { aux_int.to_string() } else { "?".into() }),
        "CMPPROTO" => format!("{} proto={} -> {jump_target}", disasm_reg(a),
            if has_aux { aux_int } else { 0 }),
        "FASTPCALL" => format!("pcall={a} nargs={b} -> {fast_target}"),
        "NEWCLASS" => {
            let mut out = format!("{} super={}{}", disasm_reg(a),
                if b == 0xff { "none".into() } else { disasm_reg(b) },
                if (c & 1) != 0 { " open" } else { "" });
            if has_aux {
                out.push(' ');
                out.push_str(&disasm_constant_ref(k, sizek, aux_int));
            }
            out
        },
        "CONSTRUCT" => format!("{} {} fb={}", disasm_reg(a), disasm_reg(b),
            if has_aux { aux_int } else { 0 }),
        "FINCONSTRUCT" => format!("{} -> {fast_target}", disasm_reg(a)),
        "GETPRIVATEFIELD" => format!("{} {} {} offset={} static={} namecall={}",
            disasm_reg(a), disasm_reg(b), disasm_upval(c),
            if has_aux { aux_int & 0xff } else { 0 },
            if has_aux { ((aux >> 8) & 1) as i32 } else { 0 },
            if has_aux { ((aux >> 9) & 1) as i32 } else { 0 }),
        "SETPRIVATEFIELD" => format!("{} {} {} offset={}", disasm_reg(a), disasm_reg(b),
            disasm_upval(c), if has_aux { aux_int & 0xff } else { 0 }),
        _ => {
            let mut out = format!("A={a} B={b} C={c}");
            if has_aux { out.push_str(&format!(" AUX={aux}")); }
            out
        },
    }
}

fn disassemble_text(lua_state: usize, raw: bool) -> Result<String, String> {
    let closure = closure(lua_state).ok_or("expected function")?;
    if read_u8(closure + CLOSURE_IS_C).unwrap_or(1) != 0 {
        return Err("cannot disassemble a C closure".into());
    }
    let proto = read_ptr(closure + 0x18).filter(|&p| plausible_ptr(p))
        .ok_or("function has no bytecode")?;
    let sizecode = read_u32(proto + PROTO_SIZECODE).unwrap_or(0) as usize;
    if sizecode == 0 { return Err("function has no bytecode".into()); }
    if sizecode > MAX_DISASM_CODE_WORDS { return Err("function bytecode is too large".into()); }
    let code_pointer = read_ptr(proto + PROTO_CODE).filter(|&p| plausible_ptr(p))
        .ok_or("function has no bytecode")?;
    let mut code = vec![0u8; sizecode * 4];
    if !read_raw(code_pointer, &mut code) { return Err("function bytecode is unreadable".into()); }
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    let map = runtime_opcode_map(image).ok_or("opcode mapping is unavailable")?;
    let declared_constants = read_u32(proto + PROTO_SIZEK).unwrap_or(0) as usize;
    let constants = if declared_constants > 0 && declared_constants <= MAX_DISASM_CONSTANTS {
        read_ptr(proto + PROTO_CONSTANTS).filter(|&p| plausible_ptr(p)).unwrap_or(0)
    } else { 0 };
    let sizek = if constants != 0 { declared_constants } else { 0 };
    let mut output = String::new();
    let mut pc = 0usize;
    while pc < sizecode {
        let offset = pc * 4;
        let word = u32::from_le_bytes(code[offset..offset + 4].try_into().unwrap());
        let canonical = map[(word & 0xff) as usize];
        let known = (canonical as usize) < OPCODE_NAMES.len();
        let name = if known { OPCODE_NAMES[canonical as usize] } else { "UNKNOWN" };
        let length = if known && opcode_two_word(canonical) { 2 } else { 1 };
        let has_aux = length == 2 && pc + 1 < sizecode;
        let aux = if has_aux {
            let aux_offset = (pc + 1) * 4;
            u32::from_le_bytes(code[aux_offset..aux_offset + 4].try_into().unwrap())
        } else { 0 };
        let insn = if known { (word & !0xff) | u32::from(canonical) } else { word };
        let a = (insn >> 8) & 0xff;
        let b = (insn >> 16) & 0xff;
        let c = (insn >> 24) & 0xff;
        if raw {
            output.push_str(&format!("{name}\t{a}\t{b}\t{c}\t{}\n",
                if has_aux { (aux as i32).to_string() } else { "-".into() }));
        } else {
            let description = describe_disasm_op(name, constants, sizek, pc, insn, aux, has_aux);
            output.push_str(&format!("{}\t{name}\t{description}\n", pc + 1));
        }
        pc += length;
    }
    Ok(output)
}

unsafe extern "sysv64" fn disassemble_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let raw = argument(lua_state, 2)
        .map(|(cell, tag)| tag == TAG_BOOLEAN && read_u8(cell).unwrap_or(0) != 0)
        .unwrap_or(false);
    match disassemble_text(lua_state, raw) {
        Ok(text) => if crate::native::fs::push_bytes(lua_state, text.as_bytes()) == 1 { 1 } else { 0 },
        Err(message) => {
            if push_nil(lua_state) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, message.as_bytes()) == 1 { 2 } else { 1 }
        },
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum DisassemblyEntry {
    Text(String),
    Raw { op: String, a: Option<f64>, b: Option<f64>, c: Option<f64>, aux: Option<f64> },
}

// Mirrors string.gmatch(payload, "(.-)\n"): every segment terminated by a
// newline, and a trailing remainder without one is dropped.
fn lua_lines(payload: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (index, byte) in payload.bytes().enumerate() {
        if byte == b'\n' {
            lines.push(&payload[start..index]);
            start = index + 1;
        }
    }
    lines
}

fn parse_raw_line(line: &str) -> Option<DisassemblyEntry> {
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() != 5 { return None; }
    let number = |field: &str| crate::native::bit::parse_number(field.as_bytes());
    Some(DisassemblyEntry::Raw {
        op: fields[0].to_string(),
        a: number(fields[1]),
        b: number(fields[2]),
        c: number(fields[3]),
        aux: if fields[4] == "-" { None } else { number(fields[4]) },
    })
}

pub(crate) fn parse_disassembly(payload: &str, raw: bool) -> Vec<DisassemblyEntry> {
    lua_lines(payload).into_iter().filter_map(|line| {
        if raw { parse_raw_line(line) } else { Some(DisassemblyEntry::Text(line.to_string())) }
    }).collect()
}

fn number_cell(value: f64) -> [u8; TVALUE_STRIDE] {
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_bits().to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    cell
}

unsafe fn set_string_field(lua_state: usize, table: usize, key: &str, value: &str,
    set: unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8)) -> bool {
    if crate::native::fs::push_bytes(lua_state, key.as_bytes()) != 1 { return false; }
    let Some(key_slot) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE) else { return false; };
    if crate::native::fs::push_bytes(lua_state, value.as_bytes()) != 1 { return false; }
    let Some(value_slot) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE) else { return false; };
    let restored = write_ptr(lua_state + LS_TOP, key_slot);
    set(lua_state, table as *const u8, key_slot as *const u8, value_slot as *const u8);
    restored
}

unsafe fn set_number_field(lua_state: usize, table: usize, key: &str, value: f64,
    set: unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8)) -> bool {
    if crate::native::fs::push_bytes(lua_state, key.as_bytes()) != 1 { return false; }
    let Some(key_slot) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE) else { return false; };
    let cell = number_cell(value);
    let restored = write_ptr(lua_state + LS_TOP, key_slot);
    set(lua_state, table as *const u8, key_slot as *const u8, cell.as_ptr());
    restored
}

unsafe extern "sysv64" fn disassemble_parse_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(payload) = crate::native::fs::bytes_arg(lua_state, 1) else { return 0; };
    let Ok(payload) = std::str::from_utf8(&payload) else { return 0; };
    let raw = argument(lua_state, 2)
        .map(|(cell, tag)| tag == TAG_BOOLEAN && read_u8(cell).unwrap_or(0) != 0)
        .unwrap_or(false);
    let entries = parse_disassembly(payload, raw);
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    type Create = unsafe extern "sysv64" fn(usize, i32, i32);
    type Set = unsafe extern "sysv64" fn(usize, *const u8, *const u8, *const u8);
    let create: Create = std::mem::transmute(image + CREATE_TABLE_RVA);
    let set: Set = std::mem::transmute(image + SET_TABLE_RVA);
    guest::exec::with_guest_fs(|| create(lua_state, entries.len() as i32, 0));
    let Some(array_top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let array_slot = array_top - TVALUE_STRIDE;
    if read_u32(array_slot + 12) != Some(TAG_TABLE) { return 0; }
    for (index, entry) in entries.iter().enumerate() {
        let key = number_cell((index + 1) as f64);
        match entry {
            DisassemblyEntry::Text(line) => {
                if crate::native::fs::push_bytes(lua_state, line.as_bytes()) != 1 { return 0; }
                let Some(value_slot) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE)
                    else { return 0; };
                guest::exec::with_guest_fs(|| set(lua_state, array_slot as *const u8, key.as_ptr(),
                    value_slot as *const u8));
                if !write_ptr(lua_state + LS_TOP, value_slot) { return 0; }
            },
            DisassemblyEntry::Raw { op, a, b, c, aux } => {
                guest::exec::with_guest_fs(|| create(lua_state, 0, 6));
                let Some(entry_slot) = read_ptr(lua_state + LS_TOP).map(|top| top - TVALUE_STRIDE)
                    else { return 0; };
                if read_u32(entry_slot + 12) != Some(TAG_TABLE) { return 0; }
                let mut ok = guest::exec::with_guest_fs(|| {
                    set_string_field(lua_state, entry_slot, "op", op, set)
                });
                for (name, value) in [("a", a), ("b", b), ("c", c), ("aux", aux)] {
                    if let Some(value) = value {
                        ok = ok && guest::exec::with_guest_fs(|| {
                            set_number_field(lua_state, entry_slot, name, *value, set)
                        });
                    }
                }
                if !ok { return 0; }
                guest::exec::with_guest_fs(|| set(lua_state, array_slot as *const u8, key.as_ptr(),
                    entry_slot as *const u8));
                if !write_ptr(lua_state + LS_TOP, entry_slot) { return 0; }
            },
        }
    }
    1
}

// ---------------------------------------------------------------------------
// Portable debug.WRAPPER helpers. Every table they need is handed over by the
// wrapper once; the functions below mirror the Lua bodies exactly.
// ---------------------------------------------------------------------------

static PROTO_PROXIES: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_ALIASES: AtomicUsize = AtomicUsize::new(0);
static MARKED_NEW_CCLOSURES: AtomicUsize = AtomicUsize::new(0);
static FUNCTION_NAMES: AtomicUsize = AtomicUsize::new(0);
static FUNCTION_SOURCES: AtomicUsize = AtomicUsize::new(0);
static FUNCTION_LINES: AtomicUsize = AtomicUsize::new(0);
static HIDDEN_FUNCTIONS: AtomicUsize = AtomicUsize::new(0);
static BUILTIN_ERROR: AtomicUsize = AtomicUsize::new(0);

fn helper_table(slot: &AtomicUsize) -> Option<usize> {
    Some(slot.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn helper_cell(table: usize, cell: &[u8; TVALUE_STRIDE]) -> Option<[u8; TVALUE_STRIDE]> {
    support::lookup_object_field(table, support::cell_address(cell), support::cell_tag(cell))
        .map(|(value, tag)| support::cell_from(value, tag))
}

fn helper_truthy(table: usize, cell: &[u8; TVALUE_STRIDE]) -> bool {
    support::truthy(helper_cell(table, cell))
}

fn resolve_cell(cell: [u8; TVALUE_STRIDE]) -> [u8; TVALUE_STRIDE] {
    if support::cell_tag(&cell) != TAG_FUNCTION { return cell; }
    let Some(aliases) = helper_table(&ORIGINAL_ALIASES) else { return cell; };
    match helper_cell(aliases, &cell) {
        Some(mapped) if support::cell_tag(&mapped) != TAG_NIL => mapped,
        _ => cell,
    }
}

fn type_name(cell: &[u8; TVALUE_STRIDE]) -> &'static str {
    match support::cell_tag(cell) {
        TAG_NIL => "nil",
        TAG_BOOLEAN => "boolean",
        TAG_NUMBER => "number",
        5 => "string",
        TAG_TABLE => "table",
        TAG_FUNCTION => "function",
        8 => "userdata",
        9 => "thread",
        _ => "value",
    }
}

fn lua_number(cell: &[u8; TVALUE_STRIDE]) -> Option<f64> {
    (support::cell_tag(cell) == TAG_NUMBER)
        .then(|| f64::from_bits(u64::from_le_bytes(cell[..8].try_into().unwrap())))
}

fn integer_argument_value(value: f64) -> f64 {
    if value.is_nan() { return -2147483648.0; }
    if value >= 2147483648.0 || value < -2147483648.0 { return -2147483648.0; }
    if value >= 0.0 { value.floor() } else { value.ceil() }
}

#[derive(Debug, PartialEq, Eq)]
enum OptionError { Duplicate, Invalid }

fn option_error(text: &str) -> Option<OptionError> {
    let mut seen = [false; 256];
    for &code in text.as_bytes() {
        if code.is_ascii_lowercase() {
            if seen[code as usize] { return Some(OptionError::Duplicate); }
            seen[code as usize] = true;
        }
        if !matches!(code, b's' | b'l' | b'n' | b'f' | b'a') {
            return Some(OptionError::Invalid);
        }
    }
    None
}

fn advance_option(code: u8, position: usize) -> usize {
    if code == b'a' { position + 2 } else { position + 1 }
}

fn debug_index_error(index: Option<f64>, maximum: Option<f64>) -> Option<&'static str> {
    let Some(index) = index.filter(|index| (1.0..=2147483647.0).contains(index)
        && index.fract() == 0.0) else { return Some("index must be a positive integer"); };
    if maximum.is_some_and(|maximum| index > maximum) {
        return Some("index is out of range");
    }
    None
}

unsafe extern "sysv64" fn proto_entry_native(lua_state: usize) -> i32 {
    let Some(value) = support::argument_cell(lua_state, 1) else {
        return support::push_nil(lua_state);
    };
    if support::cell_tag(&value) != 8 { return support::push_nil(lua_state); }
    let Some(proxies) = helper_table(&PROTO_PROXIES) else {
        return support::push_nil(lua_state);
    };
    match helper_cell(proxies, &value) {
        Some(entry) if support::cell_tag(&entry) == TAG_TABLE =>
            if support::push_cell(lua_state, &entry) { 1 } else { 0 },
        _ => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn resolve_function_native(lua_state: usize) -> i32 {
    let argument = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let resolved = resolve_cell(argument);
    if support::push_cell(lua_state, &resolved) { 1 } else { 0 }
}

unsafe extern "sysv64" fn is_hidden_function_native(lua_state: usize) -> i32 {
    let Some(value) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) != TAG_NIL) else {
        return support::push_boolean(lua_state, false);
    };
    let Some(hidden) = helper_table(&HIDDEN_FUNCTIONS) else {
        return support::push_boolean(lua_state, false);
    };
    let found = helper_truthy(hidden, &value)
        || helper_truthy(hidden, &resolve_cell(value));
    support::push_boolean(lua_state, found)
}

unsafe extern "sysv64" fn numeric_argument_native(lua_state: usize) -> i32 {
    let Some(value) = support::argument_cell(lua_state, 1) else {
        return support::push_nil(lua_state);
    };
    match support::cell_tag(&value) {
        TAG_NUMBER => if support::push_cell(lua_state, &value) { 1 } else { 0 },
        5 => match support::global_function(lua_state, "tonumber") {
            Some(tonumber) => match support::call_lua(lua_state, tonumber, &[value]) {
                Ok(count) if count >= 1 => 1,
                _ => support::push_nil(lua_state),
            },
            None => support::push_nil(lua_state),
        },
        _ => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn integer_argument_native(lua_state: usize) -> i32 {
    let Some(value) = support::argument_cell(lua_state, 1).and_then(|cell| lua_number(&cell))
        else { return support::push_number(lua_state, -2147483648.0); };
    support::push_number(lua_state, integer_argument_value(value))
}

unsafe extern "sysv64" fn raise_argument_error_native(lua_state: usize) -> i32 {
    let message = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let error = BUILTIN_ERROR.load(Ordering::Acquire);
    if error == 0 { return support::fail(lua_state, "argument error"); }
    match support::call_lua(lua_state, error, &[message, support::number_cell(4.0)]) {
        Ok(_) => 0,
        Err(address) => support::finish(Err(address)),
    }
}

unsafe extern "sysv64" fn validate_info_options_native(lua_state: usize) -> i32 {
    let options = support::argument_cell(lua_state, 1);
    let argument_index = support::argument_cell(lua_state, 2).and_then(|cell| lua_number(&cell))
        .map(|value| value as i64).unwrap_or(0);
    let supplied = support::truthy(support::argument_cell(lua_state, 3));
    let none = options.as_ref().is_none_or(|cell| support::cell_tag(cell) == TAG_NIL);
    if none {
        let message = if supplied {
            format!("invalid argument #{argument_index} to 'info' (string expected, got nil)")
        } else {
            format!("missing argument #{argument_index} to 'info' (string expected)")
        };
        return two_values(lua_state, &support::nil_cell(), &message);
    }
    let options = options.unwrap();
    let text = match support::cell_tag(&options) {
        TAG_NUMBER => match support::global_function(lua_state, "tostring") {
            Some(tostring) => match support::call_lua(lua_state, tostring, &[options]) {
                Ok(count) if count >= 1 => match support::result_cell(lua_state, 0)
                    .and_then(|cell| support::string_value(&cell)) {
                    Some(text) => text,
                    None => return two_values(lua_state, &support::nil_cell(),
                        &format!("invalid argument #{argument_index} to 'info' (string expected, got number)")),
                },
                _ => return two_values(lua_state, &support::nil_cell(),
                    &format!("invalid argument #{argument_index} to 'info' (string expected, got number)")),
            },
            None => return two_values(lua_state, &support::nil_cell(),
                &format!("invalid argument #{argument_index} to 'info' (string expected, got number)")),
        },
        5 => match support::string_value(&options) {
            Some(text) => text,
            None => return two_values(lua_state, &support::nil_cell(),
                &format!("invalid argument #{argument_index} to 'info' (string expected, got string)")),
        },
        _ => return two_values(lua_state, &support::nil_cell(),
            &format!("invalid argument #{argument_index} to 'info' (string expected, got {})",
                type_name(&options))),
    };
    if let Some(error) = option_error(&text) {
        let kind = match error { OptionError::Duplicate => "duplicate option", OptionError::Invalid => "invalid option" };
        return two_values(lua_state, &support::nil_cell(),
            &format!("invalid argument #{argument_index} to 'info' ({kind})"));
    }
    match support::push_text(lua_state, &text) {
        Some(_) => 1,
        None => 0,
    }
}

fn two_values(lua_state: usize, first: &[u8; TVALUE_STRIDE], second: &str) -> i32 {
    if !support::push_cell(lua_state, first) { return 0; }
    match support::push_text(lua_state, second) {
        Some(_) => 2,
        None => 1,
    }
}

unsafe extern "sysv64" fn remap_info_results_native(lua_state: usize) -> i32 {
    let Some(packed) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return 0; };
    let packed = support::cell_address(&packed);
    let Some(options) = support::argument_cell(lua_state, 2)
        .and_then(|cell| support::string_value(&cell)) else { return 0; };
    let overrides: Vec<Option<[u8; TVALUE_STRIDE]>> = (3..=6)
        .map(|index| support::argument_cell(lua_state, index)
            .filter(|cell| support::cell_tag(cell) != TAG_NIL)).collect();
    let count = support::lookup_string_field(packed, "n")
        .map(|(value, tag)| support::cell_from(value, tag))
        .as_ref().and_then(lua_number)
        .map(|n| n as usize).unwrap_or(0);
    let count = count.min(MAX_PROTO_ITEMS);
    if count == 0 { return 0; }
    let mut position = 1usize;
    for &code in options.as_bytes() {
        if position <= count {
            let current = support::lookup_number_field(packed, position)
                .map(|(value, tag)| support::cell_from(value, tag))
                .unwrap_or_else(support::nil_cell);
            let replacement = match code {
                102 => Some(overrides[3].unwrap_or_else(|| resolve_cell(current))),
                110 => overrides[0],
                115 => overrides[1],
                108 => overrides[2],
                _ => None,
            };
            if let Some(replacement) = replacement {
                support::set_table_value(lua_state, &support::table_cell(packed),
                    &support::number_cell(position as f64), &replacement);
            }
        }
        position = advance_option(code, position);
    }
    let mut pushed = 0i32;
    for index in 1..=count {
        let cell = support::lookup_number_field(packed, index)
            .map(|(value, tag)| support::cell_from(value, tag))
            .unwrap_or_else(support::nil_cell);
        if !support::push_cell(lua_state, &cell) { break; }
        pushed += 1;
    }
    pushed
}

unsafe extern "sysv64" fn isnewcclosure_native(lua_state: usize) -> i32 {
    let Some(value) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return support::push_boolean(lua_state, false);
    };
    let marked = helper_table(&MARKED_NEW_CCLOSURES)
        .and_then(|table| helper_cell(table, &value))
        .is_some_and(|cell| support::cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
    support::push_boolean(lua_state, marked)
}

fn store_weak(lua_state: usize, slot: &AtomicUsize, key: &[u8; TVALUE_STRIDE],
    value: &[u8; TVALUE_STRIDE]) -> bool {
    let Some(table) = helper_table(slot) else { return false; };
    support::set_table_value(lua_state, &support::table_cell(table), key, value)
}

unsafe extern "sysv64" fn setinfo_native(lua_state: usize) -> i32 {
    let Some(function) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return support::fail(lua_state, "debug.setinfo expects a function");
    };
    let Some(info) = support::argument_cell(lua_state, 2)
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else {
        return support::fail(lua_state, "debug.setinfo expects an info table");
    };
    let info = support::cell_address(&info);
    let field = |name: &str| support::lookup_string_field(info, name)
        .map(|(value, tag)| support::cell_from(value, tag));
    match field("name") {
        None => { let _ = store_weak(lua_state, &FUNCTION_NAMES, &function, &support::nil_cell()); }
        Some(name) if support::cell_tag(&name) == 5 =>
            { let _ = store_weak(lua_state, &FUNCTION_NAMES, &function, &name); }
        Some(_) => return support::fail(lua_state, "debug.setinfo name must be a string"),
    }
    match field("source") {
        None => match field("short_src") {
            None => {}
            Some(source) if support::cell_tag(&source) == TAG_STRING =>
                { let _ = store_weak(lua_state, &FUNCTION_SOURCES, &function, &source); }
            Some(_) => return support::fail(lua_state, "debug.setinfo short_src must be a string"),
        },
        Some(source) if support::cell_tag(&source) == TAG_STRING =>
            { let _ = store_weak(lua_state, &FUNCTION_SOURCES, &function, &source); }
        Some(_) => return support::fail(lua_state, "debug.setinfo source must be a string"),
    }
    match field("line") {
        None => match field("linedefined") {
            None => {}
            Some(line) if support::cell_tag(&line) == TAG_NUMBER =>
                { let _ = store_weak(lua_state, &FUNCTION_LINES, &function, &line); }
            Some(_) => return support::fail(lua_state, "debug.setinfo linedefined must be a number"),
        },
        Some(line) if support::cell_tag(&line) == TAG_NUMBER =>
            { let _ = store_weak(lua_state, &FUNCTION_LINES, &function, &line); }
        Some(_) => return support::fail(lua_state, "debug.setinfo line must be a number"),
    }
    0
}

unsafe extern "sysv64" fn setstackhidden_native(lua_state: usize) -> i32 {
    let Some(target) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return support::fail(lua_state, "setstackhidden expects a function");
    };
    let Some(hidden) = support::argument_cell(lua_state, 2)
        .filter(|cell| support::cell_tag(cell) == TAG_BOOLEAN) else {
        return support::fail(lua_state, "setstackhidden expects a boolean");
    };
    let value = if hidden[0] != 0 { support::boolean_cell(true) } else { support::nil_cell() };
    let _ = store_weak(lua_state, &HIDDEN_FUNCTIONS, &target, &value);
    0
}

unsafe extern "sysv64" fn isstackhidden_native(lua_state: usize) -> i32 {
    let Some(target) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
        return support::fail(lua_state, "isstackhidden expects a function");
    };
    let hidden = helper_table(&HIDDEN_FUNCTIONS)
        .and_then(|table| helper_cell(table, &target))
        .is_some_and(|cell| support::cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
    support::push_boolean(lua_state, hidden)
}

unsafe extern "sysv64" fn debug_index_native(lua_state: usize) -> i32 {
    let index = support::argument_cell(lua_state, 1);
    let maximum = support::argument_cell(lua_state, 2)
        .filter(|cell| support::cell_tag(cell) != TAG_NIL);
    let operation = support::argument_cell(lua_state, 3)
        .and_then(|cell| support::string_value(&cell)).unwrap_or_default();
    let value = index.as_ref().and_then(lua_number);
    let maximum = maximum.as_ref().and_then(lua_number);
    if let Some(error) = debug_index_error(value, maximum) {
        return support::fail(lua_state, &format!("{operation}: {error}"));
    }
    if support::push_cell(lua_state, &index.unwrap()) { 1 } else { 0 }
}

unsafe extern "sysv64" fn disassemble_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(callback) = support::argument_cell(lua_state, 1)
            .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else {
            return Err(support::fail(lua_state, "disassemble expects a function") as usize);
        };
        let mode = support::argument_cell(lua_state, 2);
        let raw_mode = mode.as_ref().and_then(support::string_value).as_deref() == Some("raw");
        let Some(raw) = support::global_function(lua_state, "__synx_disassemble_raw") else {
            return Ok(0);
        };
        let count = support::call_lua(lua_state, raw,
            &[callback, support::boolean_cell(raw_mode)])?;
        let payload = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
        let Some(payload) = payload.filter(|cell| support::cell_tag(cell) != TAG_NIL) else {
            let reason = if count >= 2 { support::result_cell(lua_state, 1)
                .and_then(|cell| support::string_value(&cell)) } else { None };
            return Err(support::fail(lua_state,
                reason.as_deref().unwrap_or("disassemble failed")) as usize);
        };
        let Some(parse) = support::global_function(lua_state, "__synx_disassemble_parse_raw")
            else { return Ok(0); };
        support::call_lua(lua_state, parse, &[payload, support::boolean_cell(raw_mode)])
    })())
}

unsafe extern "sysv64" fn helpers_init_native(lua_state: usize) -> i32 {
    let slots = [&PROTO_PROXIES, &ORIGINAL_ALIASES, &MARKED_NEW_CCLOSURES, &FUNCTION_NAMES,
        &FUNCTION_SOURCES, &FUNCTION_LINES, &HIDDEN_FUNCTIONS];
    let mut tables = Vec::with_capacity(slots.len());
    for slot in slots {
        let Some(cell) = support::argument_cell(lua_state, tables.len() + 1)
            .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return 0; };
        let table = support::cell_address(&cell);
        slot.store(table, Ordering::Release);
        tables.push(cell);
    }
    let Some(error) = support::argument_cell(lua_state, tables.len() + 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) else { return 0; };
    BUILTIN_ERROR.store(support::cell_address(&error), Ordering::Release);
    // Later wrappers may replace the Lua closures that used to capture these
    // tables, so root every init value for the session.
    for cell in tables.iter().chain(std::iter::once(&error)) {
        let _ = support::root(lua_state, cell);
    }
    0
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_debug_nups", nups as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_getupvalue", getupvalue as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_setupvalue", setupvalue as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_numstack", numstack as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_getstack", getstack as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_setstack", setstack as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_numconstants", numconstants as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_getconstant", getconstant as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_setconstant", setconstant as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_numprotos", numprotos as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_getproto", getproto as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_getactiveprotos", getactiveprotos as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_codehash_raw", codehash as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_debug_equalproto", equalproto as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_disassemble_raw", disassemble_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_disassemble_parse_raw", disassemble_parse_raw),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok::<(), String>(())
    })?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("debug helper thunk is unavailable")?;
    for (name, callback) in [
        ("__synx_debug_proto_entry_raw", proto_entry_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("__synx_debug_resolve_function_raw", resolve_function_native),
        ("__synx_debug_is_hidden_function_raw", is_hidden_function_native),
        ("__synx_debug_numeric_argument_raw", numeric_argument_native),
        ("__synx_debug_integer_argument_raw", integer_argument_native),
        ("__synx_debug_raise_argument_error_raw", raise_argument_error_native),
        ("__synx_debug_validate_info_options_raw", validate_info_options_native),
        ("__synx_debug_remap_info_results_raw", remap_info_results_native),
        ("__synx_debug_isnewcclosure_raw", isnewcclosure_native),
        ("__synx_debug_setinfo_raw", setinfo_native),
        ("__synx_debug_setstackhidden_raw", setstackhidden_native),
        ("__synx_debug_isstackhidden_raw", isstackhidden_native),
        ("__synx_debug_index_raw", debug_index_native),
        ("__synx_debug_helpers_init_raw", helpers_init_native),
        ("disassemble", disassemble_native),
    ] {
        callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("debug helper {name} could not be installed"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_arguments_match_lua_floor_and_range() {
        assert_eq!(integer_argument_value(f64::NAN), -2147483648.0);
        assert_eq!(integer_argument_value(1.9), 1.0);
        assert_eq!(integer_argument_value(-1.9), -1.0);
        assert_eq!(integer_argument_value(0.0), 0.0);
        assert_eq!(integer_argument_value(2147483648.0), -2147483648.0);
        assert_eq!(integer_argument_value(-2147483648.0), -2147483648.0);
        assert_eq!(integer_argument_value(-2147483649.0), -2147483648.0);
    }

    #[test]
    fn info_option_validation_matches_the_lua_loop() {
        assert_eq!(option_error("nslfa"), None);
        assert_eq!(option_error(""), None);
        assert_eq!(option_error("nn"), Some(OptionError::Duplicate));
        assert_eq!(option_error("x"), Some(OptionError::Invalid));
        assert_eq!(option_error("S"), Some(OptionError::Invalid));
        assert_eq!(option_error("s1"), Some(OptionError::Invalid));
    }

    #[test]
    fn info_option_positions_advance_over_arity_pairs() {
        assert_eq!(advance_option(b'n', 1), 2);
        assert_eq!(advance_option(b's', 2), 3);
        assert_eq!(advance_option(b'a', 1), 3);
    }

    #[test]
    fn debug_index_bounds_match_the_lua_asserts() {
        assert_eq!(debug_index_error(Some(1.0), None), None);
        assert_eq!(debug_index_error(Some(1.0), Some(2.0)), None);
        assert_eq!(debug_index_error(Some(3.0), Some(2.0)), Some("index is out of range"));
        assert_eq!(debug_index_error(Some(0.0), None), Some("index must be a positive integer"));
        assert_eq!(debug_index_error(Some(1.5), None), Some("index must be a positive integer"));
        assert_eq!(debug_index_error(None, None), Some("index must be a positive integer"));
    }

    #[test]
    fn type_names_match_lua_type() {
        assert_eq!(type_name(&support::nil_cell()), "nil");
        assert_eq!(type_name(&support::boolean_cell(true)), "boolean");
        assert_eq!(type_name(&support::number_cell(1.0)), "number");
        assert_eq!(type_name(&support::table_cell(1)), "table");
        assert_eq!(type_name(&support::function_cell(1)), "function");
    }

    #[test]
    fn raw_lines_split_into_opcode_fields() {
        let payload = "LOADK\t1\t0\t0\t-\nGETTABLEKS\t2\t1\t3\t7\n";
        let entries = parse_disassembly(payload, true);
        assert_eq!(entries, vec![
            DisassemblyEntry::Raw { op: "LOADK".into(), a: Some(1.0), b: Some(0.0),
                c: Some(0.0), aux: None },
            DisassemblyEntry::Raw { op: "GETTABLEKS".into(), a: Some(2.0), b: Some(1.0),
                c: Some(3.0), aux: Some(7.0) },
        ]);
    }

    #[test]
    fn raw_lines_must_have_exactly_five_tab_fields() {
        assert_eq!(parse_disassembly("LOADK\t1\t0\t0\n", true), Vec::new());
        assert_eq!(parse_disassembly("LOADK\t1\t0\t0\t-\textra\n", true), Vec::new());
        assert_eq!(parse_disassembly("LOADK\t1\t0\t0\t-\n", true).len(), 1);
        let entries = parse_disassembly("OP\tx\t-\t\t0x10\n", true);
        assert_eq!(entries, vec![DisassemblyEntry::Raw { op: "OP".into(), a: None,
            b: None, c: None, aux: Some(16.0) }]);
    }

    #[test]
    fn text_lines_keep_every_terminated_line() {
        let entries = parse_disassembly("1\tLOADK\tR1 K0 (1)\n2\tRETURN\tR1 count=2\n", false);
        assert_eq!(entries, vec![
            DisassemblyEntry::Text("1\tLOADK\tR1 K0 (1)".into()),
            DisassemblyEntry::Text("2\tRETURN\tR1 count=2".into()),
        ]);
        // The unterminated tail is dropped exactly like string.gmatch "(.-)\n".
        assert_eq!(parse_disassembly("line without newline", false), Vec::new());
        assert_eq!(parse_disassembly("", false), Vec::new());
        assert_eq!(parse_disassembly("\n", false), vec![DisassemblyEntry::Text(String::new())]);
    }
}

            
           
           
                                                                
                                      
                                         
                                         
                                       
                                                                                             
                                                              
                                                     
                                                    
                                                                   
                                                                      
                                                   
                                                      
                                                 
                                                                                   
                                                     
                                                                               
     

           
                                                 
                                                     
                                                                    
                                                                       
                                  
                      
                                                                                
                                                    
                                                                             
                                                          
                                   
                             
                                                                          
         
                      
                     
                                                              
                                                             
     

           
                                                         
                                
                                  
                                                 
                                    
                                                               
                                                                          
                                                                                               
                                     
                                                                                     
                                     
                                                                                     
                                                                             
                                                   
                                                                       
                                                                          
                                                                                       
                                                                        
                                        
                                                                                     
                                                                        
     

           
                           
                                                                                                     
     

           
                                               
                                                     
                                                                    
                                                                       
                                  
                      
                                                                                
                                                    
                                                                             
                                                          
                                                                      
     

           
                                             
                                                     
                                  
                      
                                                                                    
                                      
                                         
                                                     
                                                                       
                                                           
                                                   
                                                                        
                                                                              
     

           
                                               
                                                        
                                                                   
                                                                 
                                            
                                                            
                                               
                                                                                                                
                                                                                                           
                                                                                                                
                                    
                                                       
                                                                        
                                                           
                                                                                                      
                                                                                          
                                                             
                                                                                
                                                                  
                                                                
                                                                         
     

 
