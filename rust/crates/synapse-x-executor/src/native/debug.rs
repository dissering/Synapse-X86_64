                                                                             
                                                                    

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use xxhash_rust::xxh32::xxh32;

use guest::layout::{LS_BASE, LS_BASE_CI, LS_CALL_INFO, LS_STACK, LS_STACK_LAST, LS_TOP, TAG_BOOLEAN, TAG_FUNCTION, TAG_NIL, TAG_NUMBER, TAG_STRING, TAG_TABLE, TAG_THREAD, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, write_ptr, write_raw};

use crate::native::support;
use crate::native::support::Cell;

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

/// Records a closure produced by the native newcclosure so isnewcclosure keeps
/// recognising it after the wrapper stopped marking results in Lua.
pub(crate) fn mark_new_cclosure(lua_state: usize, function: &Cell) -> bool {
    if support::cell_tag(function) != TAG_FUNCTION { return false; }
    store_weak(lua_state, &MARKED_NEW_CCLOSURES, function, &support::boolean_cell(true))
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

const DEBUG_ALIASES: &[(&str, &str)] = &[
    ("getupvalue", "getupvalue"), ("getupvalues", "getupvalues"),
    ("getconstant", "getconstant"), ("getconstants", "getconstants"),
    ("setconstant", "setconstant"), ("setupvalue", "setupvalue"),
    ("getstack", "getstack"), ("setstack", "setstack"),
    ("getproto", "getproto"), ("getprotos", "getprotos"),
];

const MAX_TABLE_ENTRIES: usize = 1 << 18;

/// Native providers the wrapper used to copy onto the extended debug table.
const EXTENDED_NATIVE_ROWS: &[(&str, &str)] = &[
    ("setinfo", "__synx_debug_setinfo_raw"),
    ("isvalidlevel", "__synx_debug_isvalidlevel_raw"),
    ("getcallstack", "__synx_debug_getcallstack_raw"),
    ("getupvalue", "__synx_debug_getupvalue_impl_raw"),
    ("getupvalues", "__synx_debug_getupvalues_impl_raw"),
    ("getconstant", "__synx_debug_getconstant_impl_raw"),
    ("getconstants", "__synx_debug_getconstants_impl_raw"),
    ("setconstant", "__synx_debug_setconstant_impl_raw"),
    ("setupvalue", "__synx_debug_setupvalue_impl_raw"),
    ("getstack", "__synx_debug_getstack_impl_raw"),
    ("setstack", "__synx_debug_setstack_impl_raw"),
    ("getproto", "__synx_debug_getproto_impl_raw"),
    ("getprotos", "__synx_debug_getprotos_impl_raw"),
];

/// Exported debug functions, created once as C closures and stored in both the
/// extended table and the global that must stay identical to it.
const EXTENDED_EXPORT_ROWS: &[(&str, &str)] = &[
    ("info", "__synx_debug_info_impl_raw"),
    ("traceback", "__synx_debug_traceback_impl_raw"),
    ("getinfo", "__synx_debug_getinfo_impl_raw"),
    ("error", "__synx_debug_error_impl_raw"),
    ("getfenv", "__synx_debug_getfenv_impl_raw"),
];

fn global_or_nil(lua_state: usize, name: &str) -> Cell {
    support::global_value(lua_state, name).unwrap_or_else(support::nil_cell)
}

fn copy_table(lua_state: usize, source: usize) -> Result<Option<usize>, usize> {
    let Some(_source_keep) = support::Keep::store(lua_state, &support::table_cell(source))
        else { return Ok(None); };
    let Some(copy) = support::create_table(lua_state, 0, 0) else { return Ok(None); };
    let copy_cell = support::table_cell(copy);
    let Some(_copy_keep) = support::Keep::store(lua_state, &copy_cell) else { return Ok(None); };
    let mut key = support::nil_cell();
    for _ in 0..MAX_TABLE_ENTRIES {
        let Some((entry_key, value)) = support::next_entry(lua_state, source, &key)?
            else { return Ok(Some(copy)); };
        let Some(key_keep) = support::Keep::store(lua_state, &entry_key) else { return Ok(None); };
        key = key_keep.get().unwrap_or(entry_key);
        if !support::set_table_value(lua_state, &copy_cell, &key, &value) {
            return Ok(None);
        }
    }
    Ok(Some(copy))
}

unsafe extern "sysv64" fn debug_install_native(lua_state: usize) -> i32 {
    support::finish(install_debug_library(lua_state))
}

fn install_debug_library(lua_state: usize) -> Result<usize, usize> {
    let Some(builtin) = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return Ok(0); };
    let Some(globals) = support::executor_globals() else { return Ok(0); };
    let Some(extended) = copy_table(lua_state, support::cell_address(&builtin))? else { return Ok(0); };
    let extended_cell = support::table_cell(extended);
    let Some(_extended_keep) = support::Keep::store(lua_state, &extended_cell) else { return Ok(0); };

    for (name, provider) in EXTENDED_NATIVE_ROWS {
        let value = global_or_nil(lua_state, provider);
        let _ = support::set_field_value(lua_state, extended, name, &value);
    }
    let setinfo = field(extended, "setinfo").unwrap_or_else(support::nil_cell);
    let _ = support::set_field_value(lua_state, extended, "set_info", &setinfo);
    let _ = support::set_field_value(lua_state, globals, "setinfo", &setinfo);
    let _ = support::set_field_value(lua_state, globals, "set_info", &setinfo);

    let isvalidlevel = field(extended, "isvalidlevel").unwrap_or_else(support::nil_cell);
    let _ = support::set_field_value(lua_state, extended, "validlevel", &isvalidlevel);
    let _ = support::set_field_value(lua_state, globals, "isvalidlevel", &isvalidlevel);
    let _ = support::set_field_value(lua_state, globals, "validlevel", &isvalidlevel);

    let getcallstack = field(extended, "getcallstack").unwrap_or_else(support::nil_cell);
    let _ = support::set_field_value(lua_state, globals, "getcallstack", &getcallstack);

    let setstackhidden = global_or_nil(lua_state, "__synx_debug_setstackhidden_raw");
    let isstackhidden = global_or_nil(lua_state, "__synx_debug_isstackhidden_raw");
    let _ = support::set_field_value(lua_state, globals, "setstackhidden", &setstackhidden);
    let _ = support::set_field_value(lua_state, globals, "sethiddenstack", &setstackhidden);
    let _ = support::set_field_value(lua_state, globals, "isstackhidden", &isstackhidden);
    let _ = support::set_field_value(lua_state, globals, "ishiddenstack", &isstackhidden);

    let isnewcclosure = global_or_nil(lua_state, "__synx_debug_isnewcclosure_raw");
    let _ = support::set_field_value(lua_state, globals, "isnewcclosure", &isnewcclosure);
    let _ = support::set_field_value(lua_state, globals, "is_new_cclosure", &isnewcclosure);

    let newcclosure = support::global_function(lua_state, "__synx_newcclosure_raw")
        .or_else(|| support::global_function(lua_state, "newcclosure"));
    let Some(newcclosure) = newcclosure else { return Ok(0); };
    let mut exports: [Option<Cell>; EXTENDED_EXPORT_ROWS.len()] = [None; EXTENDED_EXPORT_ROWS.len()];
    let mut export_keeps = Vec::with_capacity(EXTENDED_EXPORT_ROWS.len());
    for (index, (name, implementation)) in EXTENDED_EXPORT_ROWS.iter().enumerate() {
        let Some(implementation) = support::global_function(lua_state, implementation)
            else { continue; };
        let Some(name_cell) = text_cell(lua_state, name) else { continue; };
        let count = support::call_lua(lua_state, newcclosure,
            &[support::function_cell(implementation), name_cell])?;
        if count < 1 { continue; }
        let Some(exported) = support::result_cell(lua_state, 0) else { continue; };
        // The cell array is not a GC reference; keep each export alive until it
        // is stored in the extended table or a global.
        if let Some(keep) = support::Keep::store(lua_state, &exported) {
            export_keeps.push(keep);
        }
        exports[index] = Some(exported);
    }
    for (index, name) in ["info", "traceback", "getinfo"].into_iter().enumerate() {
        if let Some(exported) = exports[index] {
            let _ = support::set_field_value(lua_state, extended, name, &exported);
        }
    }
    let getinfo_value = exports[2].unwrap_or_else(support::nil_cell);
    let error_value = exports[3].unwrap_or_else(support::nil_cell);
    let getfenv_exported = exports[4].unwrap_or_else(support::nil_cell);

    support::set_field_value(lua_state, globals, "debug", &extended_cell);
    support::set_field_value(lua_state, globals, "error", &error_value);
    support::set_field_value(lua_state, globals, "getinfo", &getinfo_value);
    let provider = support::global_function(lua_state, "__synx_getfenv_raw");
    let bind = support::global_function(lua_state, "__synx_bind_getfenv_trampoline_raw");
    let getfenv = match (provider, bind) {
        (Some(provider), Some(_)) => support::function_cell(provider),
        _ => getfenv_exported,
    };
    support::set_field_value(lua_state, globals, "getfenv", &getfenv);
    for (alias, name) in DEBUG_ALIASES {
        let value = field(extended, name).unwrap_or_else(support::nil_cell);
        support::set_field_value(lua_state, globals, alias, &value);
    }
    if let Some(getreg) = support::global_function(lua_state, "getreg") {
        support::set_field_value(lua_state, extended, "getregistry", &support::function_cell(getreg));
        support::set_field_value(lua_state, globals, "getregistry", &support::function_cell(getreg));
    }
    Ok(0)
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

fn install_helper_tables(lua_state: usize, tables: &[Cell], error: &Cell) -> bool {
    let slots = [&PROTO_PROXIES, &ORIGINAL_ALIASES, &MARKED_NEW_CCLOSURES, &FUNCTION_NAMES,
        &FUNCTION_SOURCES, &FUNCTION_LINES, &HIDDEN_FUNCTIONS];
    if tables.len() != slots.len() { return false; }
    for (slot, cell) in slots.iter().zip(tables) {
        if support::cell_tag(cell) != TAG_TABLE { return false; }
        slot.store(support::cell_address(cell), Ordering::Release);
    }
    if support::cell_tag(error) != TAG_FUNCTION { return false; }
    BUILTIN_ERROR.store(support::cell_address(error), Ordering::Release);
    // Later wrappers may replace the Lua closures that used to capture these
    // tables, so root every init value for the session.
    for cell in tables.iter().chain(std::iter::once(error)) {
        let _ = support::root(lua_state, cell);
    }
    true
}

unsafe extern "sysv64" fn helpers_init_native(lua_state: usize) -> i32 {
    let mut tables = Vec::new();
    for index in 1..=7 {
        let Some(cell) = support::argument_cell(lua_state, index) else { return 0; };
        tables.push(cell);
    }
    let error = argument_or_nil(lua_state, 8);
    let _ = install_helper_tables(lua_state, &tables, &error);
    0
}

// ---------------------------------------------------------------------------
// debug.WRAPPER VM core. The wrapper hands over its live debug library, the
// native getfenv/iscclosure/getgc providers and the trampoline table once; the
// functions below mirror the Lua bodies exactly.
// ---------------------------------------------------------------------------

const MAX_DEBUG_LEVEL: f64 = 1_000_000.0;
const MAX_TRACEBACK_LEVEL: f64 = 4096.0;
const MAX_INFO_RESULTS: usize = 16;

static BUILTIN_INFO: AtomicUsize = AtomicUsize::new(0);
static BUILTIN_TRACEBACK: AtomicUsize = AtomicUsize::new(0);
static NATIVE_GETFENV: AtomicUsize = AtomicUsize::new(0);
static NATIVE_ISCCLOSURE: AtomicUsize = AtomicUsize::new(0);
static NATIVE_GETGC: AtomicUsize = AtomicUsize::new(0);
static TRAMPOLINE_SHARED: AtomicUsize = AtomicUsize::new(0);

fn stored_pointer(slot: &AtomicUsize) -> Option<usize> {
    Some(slot.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn argument_or_nil(lua_state: usize, index: usize) -> Cell {
    support::argument_cell(lua_state, index).unwrap_or_else(support::nil_cell)
}

fn is_nil(cell: &Cell) -> bool { support::cell_tag(cell) == TAG_NIL }

fn non_nil(cell: Option<Cell>) -> Option<Cell> { cell.filter(|cell| !is_nil(cell)) }

fn cell_truthy(cell: &Cell) -> bool {
    let tag = support::cell_tag(cell);
    tag != TAG_NIL && !(tag == TAG_BOOLEAN && cell[0] == 0)
}

fn option_truthy(cell: Option<Cell>) -> bool { cell.is_some_and(|cell| cell_truthy(&cell)) }

fn field(table: usize, name: &str) -> Option<Cell> {
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn field_function(table: usize, name: &str) -> Option<usize> {
    field(table, name).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell))
}

fn table_of(cell: &Cell) -> Option<usize> {
    if support::cell_tag(cell) != TAG_TABLE { return None; }
    let pointer = support::cell_address(cell);
    support::is_table_object(pointer).then_some(pointer)
}

fn text_cell(lua_state: usize, text: &str) -> Option<Cell> {
    support::push_text(lua_state, text)
}

fn raw_equal(left: Option<Cell>, right: Option<Cell>) -> bool {
    match (non_nil(left), non_nil(right)) {
        (None, None) => true,
        (Some(left), Some(right)) => {
            let (left_tag, right_tag) = (support::cell_tag(&left), support::cell_tag(&right));
            if left_tag != right_tag { return false; }
            match left_tag {
                TAG_BOOLEAN => left[0] == right[0],
                TAG_NUMBER => lua_number(&left) == lua_number(&right),
                _ => support::cell_address(&left) == support::cell_address(&right),
            }
        }
        _ => false,
    }
}

fn keep_cell(lua_state: usize, cell: &Cell) -> Option<support::Keep> {
    if is_nil(cell) { None } else { support::Keep::store(lua_state, cell) }
}

fn finish_value(result: Result<i32, usize>) -> i32 {
    match result {
        Ok(value) => value,
        Err(address) => support::finish(Err(address)),
    }
}

fn call_first(lua_state: usize, function: usize, arguments: &[Cell])
    -> Result<Option<Cell>, usize> {
    let count = support::call_lua(lua_state, function, arguments)?;
    Ok(if count >= 1 { support::result_cell(lua_state, 0) } else { None })
}

fn call_truthy(lua_state: usize, function: usize, arguments: &[Cell])
    -> Result<bool, usize> {
    Ok(option_truthy(call_first(lua_state, function, arguments)?))
}

fn call_forward(lua_state: usize, slot: &AtomicUsize, arguments: &[Cell])
    -> Result<i32, usize> {
    let Some(function) = stored_pointer(slot) else { return Ok(0); };
    let count = support::call_lua(lua_state, function, arguments)?;
    Ok(count.min(i32::MAX as usize) as i32)
}

fn call_provider(lua_state: usize, name: &str, arguments: &[Cell])
    -> Result<Vec<Cell>, usize> {
    let Some(function) = support::global_function(lua_state, name) else {
        return Ok(Vec::new());
    };
    let count = support::call_lua(lua_state, function, arguments)?;
    Ok((0..count.min(MAX_INFO_RESULTS))
        .map(|index| support::result_cell(lua_state, index).unwrap_or_else(support::nil_cell))
        .collect())
}

fn builtin_info(lua_state: usize, arguments: &[Cell]) -> Result<Vec<Cell>, usize> {
    let Some(function) = stored_pointer(&BUILTIN_INFO) else { return Ok(Vec::new()); };
    let count = support::call_lua(lua_state, function, arguments)?;
    Ok((0..count.min(MAX_INFO_RESULTS))
        .map(|index| support::result_cell(lua_state, index).unwrap_or_else(support::nil_cell))
        .collect())
}

fn info_at_level(lua_state: usize, level: f64) -> Result<Option<Cell>, usize> {
    let Some(code) = text_cell(lua_state, "f") else { return Ok(None); };
    Ok(non_nil(builtin_info(lua_state, &[support::number_cell(level), code])?
        .into_iter().next()))
}

fn info_at_thread_level(lua_state: usize, thread: Cell, level: f64)
    -> Result<Option<Cell>, usize> {
    let Some(code) = text_cell(lua_state, "f") else { return Ok(None); };
    Ok(non_nil(builtin_info(lua_state, &[thread, support::number_cell(level), code])?
        .into_iter().next()))
}

fn info_of_function(lua_state: usize, function: Cell, code_text: &str)
    -> Result<Option<Cell>, usize> {
    let Some(code) = text_cell(lua_state, code_text) else { return Ok(None); };
    Ok(non_nil(builtin_info(lua_state, &[function, code])?.into_iter().next()))
}

fn info_source_line_name(lua_state: usize, arguments: &[Cell])
    -> Result<[Option<Cell>; 3], usize> {
    let Some(code) = text_cell(lua_state, "sln") else { return Ok([None, None, None]); };
    let mut call_arguments = arguments.to_vec();
    call_arguments.push(code);
    let results = builtin_info(lua_state, &call_arguments)?;
    Ok(std::array::from_fn(|index| non_nil(results.get(index).copied())))
}

fn info_arity(lua_state: usize, function: Cell)
    -> Result<(Option<Cell>, Option<Cell>), usize> {
    let Some(code) = text_cell(lua_state, "a") else { return Ok((None, None)); };
    let results = builtin_info(lua_state, &[function, code])?;
    Ok((non_nil(results.first().copied()), non_nil(results.get(1).copied())))
}

fn info_defined_line(lua_state: usize, function: Cell) -> Result<Option<Cell>, usize> {
    let Some(code) = text_cell(lua_state, "l") else { return Ok(None); };
    Ok(non_nil(builtin_info(lua_state, &[function, code])?.into_iter().next()))
}

fn trampoline_active(lua_state: usize) -> Option<Cell> {
    let shared = stored_pointer(&TRAMPOLINE_SHARED)?;
    let binder = field_function(shared, "active_for_thread")?;
    call_first(lua_state, binder, &[]).ok().flatten().filter(|cell| !is_nil(cell))
}

fn is_c_closure(lua_state: usize, function: &Cell) -> Result<bool, usize> {
    let Some(provider) = stored_pointer(&NATIVE_ISCCLOSURE) else { return Ok(false); };
    call_truthy(lua_state, provider, &[*function])
}

fn numeric_argument_cell(lua_state: usize, value: &Cell) -> Option<Cell> {
    match support::cell_tag(value) {
        TAG_NUMBER => Some(*value),
        5 => {
            let tonumber = support::global_function(lua_state, "tonumber")?;
            match support::call_lua(lua_state, tonumber, &[*value]) {
                Ok(count) if count >= 1 => support::result_cell(lua_state, 0),
                _ => None,
            }
        }
        _ => None,
    }
}

fn validate_options(lua_state: usize, options: Option<Cell>, argument_index: i64,
    supplied: bool) -> Result<String, String> {
    let Some(options) = non_nil(options) else {
        return Err(if supplied {
            format!("invalid argument #{argument_index} to 'info' (string expected, got nil)")
        } else {
            format!("missing argument #{argument_index} to 'info' (string expected)")
        });
    };
    let text = match support::cell_tag(&options) {
        TAG_NUMBER => {
            let failure = || format!(
                "invalid argument #{argument_index} to 'info' (string expected, got number)");
            let Some(tostring) = support::global_function(lua_state, "tostring")
                else { return Err(failure()); };
            match support::call_lua(lua_state, tostring, &[options]) {
                Ok(count) if count >= 1 =>
                    match support::result_cell(lua_state, 0)
                        .and_then(|cell| support::string_value(&cell)) {
                        Some(text) => text,
                        None => return Err(failure()),
                    },
                _ => return Err(failure()),
            }
        }
        5 => support::string_value(&options).ok_or_else(|| format!(
            "invalid argument #{argument_index} to 'info' (string expected, got string)"))?,
        _ => return Err(format!(
            "invalid argument #{argument_index} to 'info' (string expected, got {})",
            type_name(&options))),
    };
    if let Some(error) = option_error(&text) {
        let kind = match error {
            OptionError::Duplicate => "duplicate option",
            OptionError::Invalid => "invalid option",
        };
        return Err(format!("invalid argument #{argument_index} to 'info' ({kind})"));
    }
    Ok(text)
}

fn raise_argument_error(lua_state: usize, message: &str) -> i32 {
    let Some(provider) = support::global_function(
        lua_state, "__synx_debug_raise_argument_error_raw") else {
        return support::fail(lua_state, message);
    };
    let Some(message_cell) = text_cell(lua_state, message) else {
        return support::fail(lua_state, message);
    };
    match support::call_lua(lua_state, provider, &[message_cell]) {
        Ok(_) => 0,
        Err(address) => support::finish(Err(address)),
    }
}

fn option_positions(options: &str, count: usize) -> Vec<(usize, u8)> {
    let mut positions = Vec::new();
    let mut position = 1usize;
    for &code in options.as_bytes() {
        if position <= count { positions.push((position, code)); }
        position = advance_option(code, position);
    }
    positions
}

fn remap_results(lua_state: usize, results: &[Cell], options: &str,
    overrides: [Option<Cell>; 4]) -> i32 {
    let mut values = results.to_vec();
    for (position, code) in option_positions(options, values.len()) {
        let current = values[position - 1];
        let replacement = match code {
            102 => Some(overrides[3].unwrap_or_else(|| resolve_cell(current))),
            110 => overrides[0],
            115 => overrides[1],
            108 => overrides[2],
            _ => None,
        };
        if let Some(replacement) = replacement { values[position - 1] = replacement; }
    }
    let mut pushed = 0i32;
    for value in &values {
        if !support::push_cell(lua_state, value) { break; }
        pushed += 1;
    }
    pushed
}

fn proto_entry_cell(value: &Cell) -> Option<Cell> {
    if support::cell_tag(value) != 8 { return None; }
    let proxies = helper_table(&PROTO_PROXIES)?;
    match helper_cell(proxies, value) {
        Some(entry) if support::cell_tag(&entry) == TAG_TABLE => Some(entry),
        _ => None,
    }
}

fn is_hidden_function_cell(value: &Cell) -> bool {
    if is_nil(value) { return false; }
    let Some(hidden) = helper_table(&HIDDEN_FUNCTIONS) else { return false; };
    helper_truthy(hidden, value) || helper_truthy(hidden, &resolve_cell(*value))
}

fn closure_nups_of(cell: &Cell) -> Option<usize> {
    if support::cell_tag(cell) != TAG_FUNCTION { return None; }
    read_u8(support::cell_address(cell) + CLOSURE_NUPS).map(usize::from)
}

fn closure_proto(closure: usize) -> Option<usize> {
    if read_u8(closure + CLOSURE_IS_C)? != 0 { return None; }
    read_ptr(closure + 0x18).filter(|&ptr| plausible_ptr(ptr))
}

fn constant_cell(proto: usize, index: usize) -> Option<Cell> {
    let count = proto_count(proto, PROTO_SIZEK)?;
    if index > count { return None; }
    let array = read_ptr(proto + PROTO_CONSTANTS).filter(|&ptr| plausible_ptr(ptr))?;
    let address = array.checked_add((index - 1) * TVALUE_STRIDE)?;
    let mut value = [0u8; TVALUE_STRIDE];
    if !read_raw(address, &mut value) { return None; }
    if u32::from_le_bytes(value[12..16].try_into().unwrap()) > 12 { return None; }
    Some(value)
}

fn get_upvalue_cell(closure: usize, index: usize) -> Option<Cell> {
    let count = read_u8(closure + CLOSURE_NUPS)? as usize;
    if index == 0 || index > count { return None; }
    let is_c = read_u8(closure + CLOSURE_IS_C) == Some(1);
    let offset = if is_c { C_UPVALS } else { L_UPREFS };
    let address = closure.checked_add(offset + (index - 1) * TVALUE_STRIDE)?;
    let mut value = [0u8; TVALUE_STRIDE];
    if !read_raw(address, &mut value) { return None; }
    resolved_upref(value, is_c)
}

fn debug_index_check(lua_state: usize, index: &Cell, maximum: f64, operation: &str)
    -> Result<usize, i32> {
    let value = lua_number(index);
    if let Some(error) = debug_index_error(value, Some(maximum)) {
        return Err(support::fail(lua_state, &format!("{operation}: {error}")));
    }
    Ok(value.unwrap_or(0.0) as usize)
}

fn debug_function_value(lua_state: usize, value: Cell, operation: &str)
    -> Result<Cell, i32> {
    let mut value = value;
    if support::cell_tag(&value) == TAG_NUMBER {
        let level = lua_number(&value).unwrap_or(f64::NAN);
        if !((1.0..=128.0).contains(&level) && level.fract() == 0.0) {
            return Err(support::fail(lua_state,
                &format!("{operation}: stack level must be a positive integer")));
        }
        // The Lua helper was a separate frame; the native body is one frame,
        // so the level drops by one.
        value = match info_at_level(lua_state, level + 1.0) {
            Ok(Some(function)) => function,
            Ok(None) => support::nil_cell(),
            Err(address) => return Err(support::finish(Err(address))),
        };
    }
    if let Some(proxy) = proto_entry_cell(&value) {
        value = field(support::cell_address(&proxy), "source")
            .unwrap_or_else(support::nil_cell);
    }
    if support::cell_tag(&value) != TAG_FUNCTION {
        return Err(support::fail(lua_state,
            &format!("{operation}: expected a Luau function or valid stack level")));
    }
    match is_c_closure(lua_state, &value) {
        Ok(true) => Err(support::fail(lua_state,
            &format!("{operation}: C closures are not supported"))),
        Ok(false) => Ok(value),
        Err(address) => Err(support::finish(Err(address))),
    }
}

fn sequence_length(table: usize) -> usize {
    let mut length = 0usize;
    while length < MAX_PROTO_ITEMS {
        if support::lookup_number_field(table, length + 1).is_none() { break; }
        length += 1;
    }
    length
}

fn format_frame_text(source: Option<&str>, line: Option<f64>, name: Option<&str>) -> String {
    let mut text = source.unwrap_or_default().to_string();
    if let Some(line) = line.filter(|line| *line > 0.0) {
        text.push(':');
        text.push_str(&format_g14(line));
    }
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        text.push_str(" function ");
        text.push_str(name);
    }
    text
}

fn push_field_table(lua_state: usize, fields: &[(&str, Option<Cell>)]) -> i32 {
    let Some(table) = support::create_table(lua_state, 0, fields.len() as i32)
        else { return 0; };
    for (name, value) in fields {
        if let Some(value) = value {
            if !support::set_field_value(lua_state, table, name, value) { return 0; }
        }
    }
    1
}

fn push_text_or_zero(lua_state: usize, text: &str) -> i32 {
    if support::push_text(lua_state, text).is_some() { 1 } else { 0 }
}

fn build_entry(lua_state: usize, function: Option<Cell>, currentline: Option<Cell>)
    -> Option<Cell> {
    let table = support::create_table(lua_state, 0, 2)?;
    if let Some(function) = function {
        if !support::set_field_value(lua_state, table, "func", &function) { return None; }
    }
    if let Some(currentline) = currentline {
        if !support::set_field_value(lua_state, table, "currentline", &currentline) {
            return None;
        }
    }
    Some(support::table_cell(table))
}

const MAX_CALLSTACK_DEPTH: usize = 1000;

fn table_length(table: usize) -> usize {
    let mut length = 0usize;
    while length < MAX_CALLSTACK_DEPTH
        && support::lookup_number_field(table, length + 1).is_some() {
        length += 1;
    }
    length
}

fn stack_level_argument(lua_state: usize, message: &str) -> Result<Option<f64>, usize> {
    let value = argument_or_nil(lua_state, 1);
    if is_nil(&value) { return Ok(None); }
    let Some(number) = (support::cell_tag(&value) == TAG_NUMBER).then(||
        f64::from_bits(u64::from_le_bytes(value[..8].try_into().unwrap()))) else {
        return Err(support::fail(lua_state, message) as usize);
    };
    if !number.is_finite() || number < 0.0 || number > 2147483646.0 || number.fract() != 0.0 {
        return Err(support::fail(lua_state, message) as usize);
    }
    Ok(Some(number))
}

unsafe extern "sysv64" fn isvalidlevel_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(level) = stack_level_argument(lua_state,
            "stack level must be a nonnegative integer")? else {
            return Err(support::fail(lua_state,
                "stack level must be a nonnegative integer") as usize);
        };
        let Some(info) = support::global_table(lua_state, "debug")
            .and_then(|table| support::table_field_function(table, "info")) else { return Ok(0); };
        let Some(code) = text_cell(lua_state, "f") else { return Ok(0); };
        let count = support::call_lua(lua_state, info,
            &[support::number_cell(level + 1.0), code])?;
        Ok(if count >= 1 && non_nil(support::result_cell(lua_state, 0)).is_some() { 1 } else { 0 })
    })())
}

unsafe extern "sysv64" fn getcallstack_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let offset = match stack_level_argument(lua_state,
            "stack offset must be a nonnegative integer")? {
            Some(offset) if offset <= 2147483645.0 => offset,
            Some(_) => return Err(support::fail(lua_state,
                "stack offset must be a nonnegative integer") as usize),
            None => 0.0,
        };
        let Some(stack) = support::create_table(lua_state, 0, 0) else { return Ok(0); };
        let Some(_stack_keep) = support::Keep::store(lua_state, &support::table_cell(stack))
            else { return Ok(0); };
        let hidden_function = support::global_function(lua_state, "__synx_debug_is_hidden_function_raw");
        let resolve_function = support::global_function(lua_state, "__synx_debug_resolve_function_raw");
        let mut level = offset + 2.0;
        for _ in 0..MAX_CALLSTACK_DEPTH {
            let saved = read_ptr(lua_state + LS_TOP).unwrap_or(0);
            let Some(function) = info_at_level(lua_state, level)? else { break; };
            let hidden = match hidden_function {
                Some(provider) => call_truthy(lua_state, provider, &[function])?,
                None => false,
            };
            if !hidden {
                let [source, line, name] = info_source_line_name(lua_state,
                    &[support::number_cell(level)])?;
                let c_closure = is_c_closure(lua_state, &function)?;
                let resolved = match resolve_function {
                    Some(provider) => call_first(lua_state, provider, &[function])?.unwrap_or(function),
                    None => function,
                };
                let Some(entry) = support::create_table(lua_state, 0, 7) else { return Ok(0); };
                for (field_name, value) in [("source", source), ("line", line),
                    ("currentline", line), ("name", name)] {
                    if let Some(value) = value {
                        let _ = support::set_field_value(lua_state, entry, field_name, &value);
                    }
                }
                let what = if c_closure { "C" } else { "Lua" };
                if let Some(what) = text_cell(lua_state, what) {
                    let _ = support::set_field_value(lua_state, entry, "what", &what);
                }
                let _ = support::set_field_value(lua_state, entry, "func", &resolved);
                let length = table_length(stack);
                support::set_table_value(lua_state, &support::table_cell(stack),
                    &support::number_cell((length + 1) as f64), &support::table_cell(entry));
                let _ = write_ptr(lua_state + LS_TOP, saved);
            }
            level += 1.0;
        }
        match _stack_keep.get() {
            Some(cell) => Ok(if support::push_cell(lua_state, &cell) { 1 } else { 0 }),
            None => Ok(0),
        }
    })())
}

/// Which trampoline slot a call reads. A running thread selects its per-thread
/// entry even when that entry is nil; only a nil thread falls back to the
/// shared active entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlotSource { Threads, Active }

fn slot_source(thread_is_nil: bool) -> SlotSource {
    if thread_is_nil { SlotSource::Active } else { SlotSource::Threads }
}

/// The three pieces `bind_trampoline` may still have to install. The guest
/// binder is always re-run when present; the tables only when missing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct TrampolineBinding {
    call_binder: bool,
    create_threads: bool,
    create_lookup: bool,
}

fn binding_plan(binder: bool, threads: bool, lookup: bool) -> TrampolineBinding {
    TrampolineBinding {
        call_binder: binder,
        create_threads: !threads,
        create_lookup: !lookup,
    }
}

static ACTIVE_FOR_THREAD_THUNK: AtomicUsize = AtomicUsize::new(0);

/// Body of the per-thread trampoline lookup installed on the shared table.
/// Upvalues: 1 = shared table, 2 = the `coroutine.running` captured at init.
unsafe extern "sysv64" fn active_for_thread_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(closure) = support::current_closure(lua_state) else { return Ok(0); };
        let Some(shared) = support::upvalue(closure, 0)
            .filter(|cell| support::cell_tag(cell) == TAG_TABLE)
            .map(|cell| support::cell_address(&cell)) else { return Ok(0); };
        let running = support::upvalue(closure, 1)
            .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
            .map(|cell| support::cell_address(&cell));
        let thread = match running {
            Some(running) => match support::call_lua(lua_state, running, &[]) {
                Ok(count) if count >= 1 => support::result_cell(lua_state, 0),
                Ok(_) => None,
                Err(address) => return Err(address),
            },
            None => None,
        };
        let value = match slot_source(thread.as_ref().is_none_or(is_nil)) {
            SlotSource::Threads => thread.and_then(|thread| field(shared, "threads")
                .and_then(|cell| table_of(&cell))
                .and_then(|threads| support::lookup_object_field(threads,
                    support::cell_address(&thread), support::cell_tag(&thread)))
                .map(|(value, tag)| support::cell_from(value, tag))),
            SlotSource::Active => field(shared, "active"),
        };
        Ok(match value {
            Some(cell) => usize::from(support::push_cell(lua_state, &cell)),
            None => support::push_nil(lua_state) as usize,
        })
    })())
}

/// Binds the trampoline table: records it with the guest binder, installs the
/// weak per-thread map and the lookup closure once.
fn bind_trampoline(lua_state: usize, shared: &Cell) -> Result<(), usize> {
    let binder = support::global_function(lua_state, "__synx_bind_getfenv_trampoline_raw");
    let shared_address = support::cell_address(shared);
    let threads = field(shared_address, "threads").and_then(|cell| table_of(&cell));
    let lookup = field(shared_address, "active_for_thread")
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell));
    let plan = binding_plan(binder.is_some(), threads.is_some(), lookup.is_some());
    if plan.call_binder {
        if let Some(binder) = binder {
            let _ = support::call_lua(lua_state, binder, std::slice::from_ref(shared))?;
        }
    }
    if plan.create_threads {
        let Some(threads) = support::create_weak_key_table(lua_state) else { return Ok(()); };
        if !support::set_field_value(lua_state, shared_address, "threads",
            &support::table_cell(threads)) { return Ok(()); }
    }
    if plan.create_lookup {
        let Some(running) = support::global_table(lua_state, "coroutine")
            .and_then(|coroutine| support::table_field_function(coroutine, "running"))
            else { return Ok(()); };
        let Some(thunk) = stored_pointer(&ACTIVE_FOR_THREAD_THUNK) else { return Ok(()); };
        let Some(closure) = support::push_closure(lua_state, thunk, c"active_for_thread",
            &[*shared, support::function_cell(running)]) else { return Ok(()); };
        let _ = support::set_field_value(lua_state, shared_address, "active_for_thread",
            &support::function_cell(closure));
    }
    Ok(())
}

/// The one shared trampoline binding entry: debug's VM core and the proto
/// wrapper both call it instead of carrying their own copies.
unsafe extern "sysv64" fn bind_trampoline_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(shared) = support::argument_cell(lua_state, 1)
            .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return Ok(0); };
        bind_trampoline(lua_state, &shared)?;
        Ok(0)
    })())
}

/// Records the live debug providers and finishes the trampoline binding.
fn install_vm_providers(lua_state: usize, info: Option<Cell>, traceback: Option<Cell>,
    getfenv: Option<Cell>, iscclosure: Option<Cell>, shared: Option<Cell>,
    getgc: Option<Cell>) -> Result<usize, usize> {
    let slots: [(&AtomicUsize, Option<Cell>); 5] = [
        (&BUILTIN_INFO, info),
        (&BUILTIN_TRACEBACK, traceback),
        (&NATIVE_GETFENV, getfenv),
        (&NATIVE_ISCCLOSURE, iscclosure),
        (&NATIVE_GETGC, getgc),
    ];
    for (slot, cell) in slots {
        let Some(cell) = cell else { continue; };
        if support::cell_tag(&cell) != TAG_FUNCTION { continue; }
        slot.store(support::cell_address(&cell), Ordering::Release);
        let _ = support::root(lua_state, &cell);
    }
    if let Some(shared) = shared.filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
        TRAMPOLINE_SHARED.store(support::cell_address(&shared), Ordering::Release);
        let _ = support::root(lua_state, &shared);
        bind_trampoline(lua_state, &shared)?;
    }
    Ok(0)
}

unsafe extern "sysv64" fn vm_init_native(lua_state: usize) -> i32 {
    support::finish(install_vm_providers(lua_state,
        support::argument_cell(lua_state, 1),
        support::argument_cell(lua_state, 2),
        support::argument_cell(lua_state, 3),
        support::argument_cell(lua_state, 4),
        support::argument_cell(lua_state, 5),
        support::argument_cell(lua_state, 6)))
}

/// Returns the published table under `name`, creating and publishing it when
/// missing, mirroring the wrapper's `rawget`/`rawset` guards.
fn published_table(lua_state: usize, name: &str, weak: bool) -> Option<usize> {
    if let Some(existing) = support::global_table(lua_state, name) { return Some(existing); }
    let table = if weak { support::create_weak_key_table(lua_state)? }
        else { support::create_table(lua_state, 0, 0)? };
    let globals = support::executor_globals()?;
    support::set_field_value(lua_state, globals, name, &support::table_cell(table))
        .then_some(table)
}

/// Builds the helper tables and hands the live providers to the debug core.
unsafe extern "sysv64" fn prepare_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let mut keeps = Vec::new();
        let Some(proto_proxies) = published_table(lua_state, "__synapse_proto_proxies", true)
            else { return Ok(0); };
        let original_aliases = match support::global_table(lua_state, "__synx_original_aliases") {
            Some(table) => table,
            None => match support::create_weak_key_table(lua_state) {
                Some(table) => table,
                None => return Ok(0),
            },
        };
        let Some(trampoline_shared) = published_table(lua_state, "__synx_trampoline_shared", false)
            else { return Ok(0); };
        for table in [proto_proxies, original_aliases, trampoline_shared] {
            if let Some(keep) = support::Keep::store(lua_state, &support::table_cell(table)) {
                keeps.push(keep);
            }
        }
        let mut helper_cells = Vec::with_capacity(5);
        for _ in 0..5 {
            let Some(table) = support::create_weak_key_table(lua_state) else { return Ok(0); };
            let cell = support::table_cell(table);
            let Some(keep) = support::Keep::store(lua_state, &cell) else { return Ok(0); };
            keeps.push(keep);
            helper_cells.push(cell);
        }
        let error = support::global_value(lua_state, "error").unwrap_or_else(support::nil_cell);
        let helper_tables = [
            support::table_cell(proto_proxies),
            support::table_cell(original_aliases),
            helper_cells[0], helper_cells[1], helper_cells[2], helper_cells[3], helper_cells[4],
        ];
        if !install_helper_tables(lua_state, &helper_tables, &error) { return Ok(0); }
        let debug = support::global_table(lua_state, "debug");
        let native_getfenv = support::global_function(lua_state, "__synx_getfenv_raw")
            .or_else(|| support::global_function(lua_state, "getfenv"));
        install_vm_providers(lua_state,
            debug.and_then(|debug| support::table_field_function(debug, "info"))
                .map(support::function_cell),
            debug.and_then(|debug| support::table_field_function(debug, "traceback"))
                .map(support::function_cell),
            native_getfenv.map(support::function_cell),
            support::global_function(lua_state, "iscclosure").map(support::function_cell),
            Some(support::table_cell(trampoline_shared)),
            support::global_function(lua_state, "getgc").map(support::function_cell))?;
        Ok(0)
    })())
}

// ---------------------------------------------------------------------------
// Trampoline call-stack entries: debug.info-shaped results for frames the VM
// cannot report itself.
// ---------------------------------------------------------------------------

fn fake_entry_info_inner(lua_state: usize, entry: &Cell, options: &str)
    -> Result<i32, usize> {
    let entry_table = table_of(entry);
    let target = entry_table.and_then(|table| field(table, "func"))
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION);
    let _target_keep = target.as_ref().and_then(|cell| keep_cell(lua_state, cell));
    let mut base_name: Option<String> = None;
    let mut base_source: Option<String> = None;
    let mut base_arity: Option<f64> = None;
    let mut base_variadic = false;
    if let Some(function) = target {
        base_name = info_of_function(lua_state, function, "n")?
            .and_then(|cell| support::string_value(&cell));
        base_source = info_of_function(lua_state, function, "s")?
            .and_then(|cell| support::string_value(&cell));
        let (arity, variadic) = info_arity(lua_state, function)?;
        base_arity = arity.and_then(|cell| lua_number(&cell));
        base_variadic = variadic
            .is_some_and(|cell| support::cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
    }
    let entry_name = entry_table.and_then(|table| field(table, "name"))
        .and_then(|cell| support::string_value(&cell));
    let entry_source = entry_table.and_then(|table| field(table, "source"))
        .and_then(|cell| support::string_value(&cell));
    let entry_line = entry_table.and_then(|table| field(table, "currentline"))
        .and_then(|cell| lua_number(&cell));
    let entry_numparams = entry_table.and_then(|table| field(table, "numparams"))
        .and_then(|cell| lua_number(&cell));
    let entry_variadic = entry_table.and_then(|table| field(table, "is_vararg"))
        .filter(|cell| support::cell_tag(cell) == TAG_BOOLEAN).map(|cell| cell[0] != 0);
    let empty = text_cell(lua_state, "").unwrap_or_else(support::nil_cell);
    let c_source = text_cell(lua_state, "[C]").unwrap_or_else(support::nil_cell);
    let mut results: Vec<Cell> = Vec::new();
    for &code in options.as_bytes() {
        match code {
            110 => {
                let text = if target.is_some() {
                    base_name.clone()
                } else {
                    entry_name.clone()
                };
                let value = match text {
                    Some(text) => text_cell(lua_state, &text).unwrap_or(empty),
                    None => empty,
                };
                results.push(value);
            }
            108 => results.push(support::number_cell(entry_line.unwrap_or(-1.0))),
            102 => if let Some(function) = target { results.push(function); },
            115 => {
                let text = if target.is_some() {
                    base_source.clone().or_else(|| Some("[C]".into()))
                } else {
                    entry_source.clone().or_else(|| Some("[C]".into()))
                };
                let value = match text {
                    Some(text) => text_cell(lua_state, &text).unwrap_or(c_source),
                    None => c_source,
                };
                results.push(value);
            }
            97 => {
                let (arity, variadic) = if target.is_some() {
                    (base_arity.unwrap_or(0.0), base_variadic)
                } else {
                    (entry_numparams.unwrap_or(0.0), entry_variadic.unwrap_or(false))
                };
                results.push(support::number_cell(arity));
                results.push(support::boolean_cell(variadic));
            }
            _ => {}
        }
    }
    let mut pushed = 0i32;
    for value in &results {
        if !support::push_cell(lua_state, value) { break; }
        pushed += 1;
    }
    Ok(pushed)
}

fn fake_entry_getinfo_inner(lua_state: usize, entry: &Cell) -> Result<i32, usize> {
    let entry_table = table_of(entry);
    let target = entry_table.and_then(|table| field(table, "func"))
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION);
    let _target_keep = target.as_ref().and_then(|cell| keep_cell(lua_state, cell));
    let mut base_source: Option<String> = None;
    let mut base_name: Option<String> = None;
    if let Some(function) = target {
        let values = info_source_line_name(lua_state, &[function])?;
        base_source = values[0].and_then(|cell| support::string_value(&cell));
        base_name = values[2].and_then(|cell| support::string_value(&cell));
    }
    let entry_source = entry_table.and_then(|table| field(table, "source"))
        .and_then(|cell| support::string_value(&cell));
    let entry_name = entry_table.and_then(|table| field(table, "name"))
        .and_then(|cell| support::string_value(&cell));
    let source = if target.is_some() {
        base_source.unwrap_or_else(|| "[C]".into())
    } else {
        entry_source.unwrap_or_else(|| "[C]".into())
    };
    let name = if target.is_some() {
        base_name.unwrap_or_default()
    } else {
        entry_name.unwrap_or_default()
    };
    let currentline = entry_table.and_then(|table| field(table, "currentline"))
        .and_then(|cell| lua_number(&cell)).unwrap_or(-1.0);
    let (arity, variadic) = if let Some(function) = target {
        let (arity, variadic) = info_arity(lua_state, function)?;
        (arity.and_then(|cell| lua_number(&cell)).unwrap_or(0.0),
            variadic.is_some_and(|cell|
                support::cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0))
    } else {
        (entry_table.and_then(|table| field(table, "numparams"))
            .and_then(|cell| lua_number(&cell)).unwrap_or(0.0),
            entry_table.and_then(|table| field(table, "is_vararg"))
                .filter(|cell| support::cell_tag(cell) == TAG_BOOLEAN)
                .map(|cell| cell[0] != 0).unwrap_or(false))
    };
    let defined_line = if let Some(function) = target {
        info_defined_line(lua_state, function)?.and_then(|cell| lua_number(&cell))
            .unwrap_or(-1.0)
    } else {
        -1.0
    };
    let is_c = if let Some(function) = target {
        is_c_closure(lua_state, &function)?
    } else {
        false
    };
    let function_value = match target {
        Some(function) => Some(function),
        None => entry_table.and_then(|table| field(table, "func")),
    };
    let nups = target.and_then(|cell| closure_nups_of(&cell))
        .map(|count| count as f64).unwrap_or(0.0);
    let fields = [
        ("source", text_cell(lua_state, &source)),
        ("short_src", text_cell(lua_state, &source)),
        ("what", text_cell(lua_state, if is_c { "C" } else { "Lua" })),
        ("currentline", Some(support::number_cell(currentline))),
        ("linedefined", Some(support::number_cell(if is_c { -1.0 } else { defined_line }))),
        ("lastlinedefined", Some(support::number_cell(-1.0))),
        ("name", text_cell(lua_state, &name)),
        ("namewhat", text_cell(lua_state, "")),
        ("func", non_nil(function_value)),
        ("nups", Some(support::number_cell(nups))),
        ("nparams", Some(support::number_cell(arity))),
        ("numparams", Some(support::number_cell(arity))),
        ("isvararg", Some(support::boolean_cell(variadic))),
        ("is_vararg", Some(support::number_cell(if variadic { 1.0 } else { 0.0 }))),
    ];
    Ok(push_field_table(lua_state, &fields))
}

unsafe extern "sysv64" fn fake_entry_info_raw(lua_state: usize) -> i32 {
    let entry = argument_or_nil(lua_state, 1);
    let options = support::argument_cell(lua_state, 2)
        .and_then(|cell| support::string_value(&cell)).unwrap_or_default();
    finish_value(fake_entry_info_inner(lua_state, &entry, &options))
}

unsafe extern "sysv64" fn fake_entry_getinfo_raw(lua_state: usize) -> i32 {
    let entry = argument_or_nil(lua_state, 1);
    finish_value(fake_entry_getinfo_inner(lua_state, &entry))
}

// ---------------------------------------------------------------------------
// debug.info / debug.getinfo / debug.traceback / error / getfenv.
// ---------------------------------------------------------------------------

fn info_impl_inner(lua_state: usize) -> Result<i32, usize> {
    let argument_count = support::argument_count(lua_state).unwrap_or(0);
    let first = argument_or_nil(lua_state, 1);
    let second = argument_or_nil(lua_state, 2);
    let third = argument_or_nil(lua_state, 3);
    // Every call below reuses the frame base, so the arguments have to stay
    // rooted in the keepalive table for the length of this call.
    let _keeps = [keep_cell(lua_state, &first), keep_cell(lua_state, &second),
        keep_cell(lua_state, &third)];
    if support::cell_tag(&first) == TAG_THREAD {
        let Some(level_value) = numeric_argument_cell(lua_state, &second) else {
            return Ok(raise_argument_error(lua_state,
                "invalid argument #2 to 'info' (function or level expected)"));
        };
        let level = integer_argument_value(
            lua_number(&level_value).unwrap_or(f64::NAN));
        if level < 0.0 {
            return Ok(raise_argument_error(lua_state,
                "invalid argument #2 to 'info' (level can't be negative)"));
        }
        let options = match validate_options(lua_state, Some(third), 3,
            argument_count >= 3) {
            Ok(options) => options,
            Err(message) => return Ok(raise_argument_error(lua_state, &message)),
        };
        if level > MAX_DEBUG_LEVEL { return Ok(0); }
        let Some(options_cell) = text_cell(lua_state, &options) else { return Ok(0); };
        let results = builtin_info(lua_state,
            &[first, support::number_cell(level), options_cell])?;
        return Ok(remap_results(lua_state, &results, &options, [None, None, None, None]));
    }
    let proxy = proto_entry_cell(&first);
    if support::cell_tag(&first) == TAG_FUNCTION || proxy.is_some() {
        let actual = match proxy {
            Some(entry) => field(support::cell_address(&entry), "source")
                .filter(cell_truthy).unwrap_or(first),
            None => first,
        };
        let _actual_keep = keep_cell(lua_state, &actual);
        let options = match validate_options(lua_state, Some(second), 2,
            argument_count >= 2) {
            Ok(options) => options,
            Err(message) => return Ok(raise_argument_error(lua_state, &message)),
        };
        let mut override_name = helper_table(&FUNCTION_NAMES)
            .and_then(|table| helper_cell(table, &actual));
        if let Some(entry) = proxy {
            if let Some(name) = field(support::cell_address(&entry), "name") {
                if support::cell_tag(&name) == TAG_STRING { override_name = Some(name); }
            }
        }
        let source = helper_table(&FUNCTION_SOURCES)
            .and_then(|table| helper_cell(table, &actual));
        let line = helper_table(&FUNCTION_LINES)
            .and_then(|table| helper_cell(table, &actual));
        let function_override = proxy.map(|_| first);
        let Some(options_cell) = text_cell(lua_state, &options) else { return Ok(0); };
        let results = builtin_info(lua_state, &[actual, options_cell])?;
        return Ok(remap_results(lua_state, &results, &options,
            [override_name, source, line, function_override]));
    }
    let Some(level_value) = numeric_argument_cell(lua_state, &first) else {
        return Ok(raise_argument_error(lua_state,
            "invalid argument #1 to 'info' (function or level expected)"));
    };
    let level = integer_argument_value(lua_number(&level_value).unwrap_or(f64::NAN));
    if level < 0.0 {
        return Ok(raise_argument_error(lua_state,
            "invalid argument #1 to 'info' (level can't be negative)"));
    }
    let options = match validate_options(lua_state, Some(second), 2, argument_count >= 2) {
        Ok(options) => options,
        Err(message) => return Ok(raise_argument_error(lua_state, &message)),
    };
    if level > MAX_DEBUG_LEVEL { return Ok(0); }
    let active = trampoline_active(lua_state);
    let _active_keep = active.as_ref().and_then(|cell| keep_cell(lua_state, cell));
    if let Some(active) = active {
        if let Some(table) = table_of(&active) {
            let frame = info_at_level(lua_state, 3.0)?;
            if raw_equal(field(table, "target"), frame) {
                let line = field(table, "line");
                if level == 1.0 && line.as_ref().is_some_and(|cell| !is_nil(cell)) {
                    if let Some(entry) = build_entry(lua_state, field(table, "target"), line) {
                        let _entry_keep = keep_cell(lua_state, &entry);
                        return fake_entry_info_inner(lua_state, &entry, &options);
                    }
                }
                if level >= 2.0 {
                    let entry = field(table, "callstack")
                        .and_then(|cell| table_of(&cell))
                        .and_then(|callstack| support::index_number_chain(
                            callstack, (level - 1.0) as usize))
                        .map(|(value, tag)| support::cell_from(value, tag));
                    let Some(entry) = entry.filter(|cell|
                        support::cell_tag(cell) == TAG_TABLE) else {
                        return Ok(support::push_nil(lua_state));
                    };
                    let _entry_keep = keep_cell(lua_state, &entry);
                    return fake_entry_getinfo_inner(lua_state, &entry);
                }
            }
        }
    }
    let mut raw = level + 2.0;
    if level > 0.0 {
        while raw <= MAX_DEBUG_LEVEL + 3.0 {
            let Some(candidate) = info_at_level(lua_state, raw)? else { break; };
            if !is_hidden_function_cell(&candidate) { break; }
            raw += 1.0;
        }
    }
    let Some(options_cell) = text_cell(lua_state, &options) else { return Ok(0); };
    let results = builtin_info(lua_state, &[support::number_cell(raw), options_cell])?;
    Ok(remap_results(lua_state, &results, &options, [None, None, None, None]))
}

unsafe extern "sysv64" fn info_impl_raw(lua_state: usize) -> i32 {
    finish_value(info_impl_inner(lua_state))
}

fn getinfo_impl_inner(lua_state: usize) -> Result<i32, usize> {
    let first = argument_or_nil(lua_state, 1);
    let second = argument_or_nil(lua_state, 2);
    let third = argument_or_nil(lua_state, 3);
    let _keeps = [keep_cell(lua_state, &first), keep_cell(lua_state, &second),
        keep_cell(lua_state, &third)];
    let mut thread: Option<Cell> = None;
    let mut target = first;
    let mut arg_base = 0i64;
    let mut proxy_func = proto_entry_cell(&first).map(|_| first);
    if proxy_func.is_some() {
        target = proto_entry_cell(&first)
            .and_then(|entry| field(support::cell_address(&entry), "source"))
            .unwrap_or_else(support::nil_cell);
    }
    if support::cell_tag(&first) == TAG_THREAD {
        thread = Some(first);
        target = second;
        arg_base = 1;
        proxy_func = proto_entry_cell(&second).map(|_| second);
        if proxy_func.is_some() {
            target = proto_entry_cell(&second)
                .and_then(|entry| field(support::cell_address(&entry), "source"))
                .unwrap_or_else(support::nil_cell);
        }
    }
    let _target_keep = keep_cell(lua_state, &target);
    let active = trampoline_active(lua_state);
    let _active_keep = active.as_ref().and_then(|cell| keep_cell(lua_state, cell));
    let active_table = active.as_ref().and_then(table_of);
    let mut active_frame = false;
    if let (Some(table), None) = (active_table, thread) {
        let frame = info_at_level(lua_state, 3.0)?;
        active_frame = raw_equal(field(table, "target"), frame);
    }
    let function: Option<Cell>;
    let mut is_frame = false;
    let mut frame_raw: Option<f64> = None;
    let mut frame_thread: Option<Cell> = None;
    let mut frame_level: Option<f64> = None;
    let mut spoof_current_line: Option<Cell> = None;
    if support::cell_tag(&target) == TAG_FUNCTION {
        function = Some(target);
    } else {
        let Some(level_value) = numeric_argument_cell(lua_state, &target) else {
            return Ok(raise_argument_error(lua_state, &format!(
                "invalid argument #{} to 'getinfo' (function or level expected)",
                arg_base + 1)));
        };
        let mut level = integer_argument_value(
            lua_number(&level_value).unwrap_or(f64::NAN));
        if level < 0.0 || level > MAX_DEBUG_LEVEL {
            return Ok(support::push_nil(lua_state));
        }
        is_frame = true;
        if active_frame {
            let table = active_table.unwrap_or(0);
            if level >= 2.0 {
                let entry = field(table, "callstack")
                    .and_then(|cell| table_of(&cell))
                    .and_then(|callstack| support::index_number_chain(
                        callstack, (level - 1.0) as usize))
                    .map(|(value, tag)| support::cell_from(value, tag));
                let Some(entry) = entry.filter(|cell|
                    support::cell_tag(cell) == TAG_TABLE) else {
                    return Ok(support::push_nil(lua_state));
                };
                let _entry_keep = keep_cell(lua_state, &entry);
                return fake_entry_getinfo_inner(lua_state, &entry);
            }
            if level == 1.0 {
                if let Some(line) = field(table, "line").filter(|cell| !is_nil(cell)) {
                    spoof_current_line = Some(line);
                }
            }
        }
        if let Some(thread) = thread {
            frame_thread = Some(thread);
            frame_level = Some(level);
            let mut candidate = info_at_thread_level(lua_state, thread, level)?;
            while let Some(current) = candidate {
                if !is_hidden_function_cell(&current) { break; }
                level += 1.0;
                frame_level = Some(level);
                if level > MAX_DEBUG_LEVEL {
                    return Ok(support::push_nil(lua_state));
                }
                candidate = info_at_thread_level(lua_state, thread, level)?;
            }
            let Some(function_value) = candidate else {
                return Ok(support::push_nil(lua_state));
            };
            function = Some(function_value);
        } else {
            let mut raw = level + 2.0;
            let mut candidate = info_at_level(lua_state, raw)?;
            while let Some(current) = candidate {
                if !is_hidden_function_cell(&current) { break; }
                raw += 1.0;
                if raw > MAX_DEBUG_LEVEL + 3.0 {
                    return Ok(support::push_nil(lua_state));
                }
                candidate = info_at_level(lua_state, raw)?;
            }
            let Some(function_value) = candidate else {
                return Ok(support::push_nil(lua_state));
            };
            frame_raw = Some(raw);
            function = Some(function_value);
        }
    }
    let Some(function) = function else { return Ok(support::push_nil(lua_state)); };
    let _function_keep = keep_cell(lua_state, &function);
    let [short_src, active_or_defined_line, frame_name] = if is_frame {
        if let Some(thread) = frame_thread {
            info_source_line_name(lua_state,
                &[thread, support::number_cell(frame_level.unwrap_or(0.0))])?
        } else {
            info_source_line_name(lua_state,
                &[support::number_cell(frame_raw.unwrap_or(0.0))])?
        }
    } else {
        info_source_line_name(lua_state, &[function])?
    };
    let _captured_keeps = [short_src, active_or_defined_line, frame_name]
        .into_iter().flatten().filter_map(|cell| keep_cell(lua_state, &cell))
        .collect::<Vec<_>>();
    let (nparams, isvararg) = info_arity(lua_state, function)?;
    let _arity_keeps = [nparams, isvararg]
        .into_iter().flatten().filter_map(|cell| keep_cell(lua_state, &cell))
        .collect::<Vec<_>>();
    let is_c = is_c_closure(lua_state, &function)?;
    let mut defined_line = helper_table(&FUNCTION_LINES)
        .and_then(|table| helper_cell(table, &function))
        .filter(cell_truthy);
    if defined_line.is_none() {
        defined_line = info_defined_line(lua_state, function)?;
    }
    let short_src = match helper_table(&FUNCTION_SOURCES)
        .and_then(|table| helper_cell(table, &function)) {
        Some(source) if !is_nil(&source) => Some(source),
        _ => short_src,
    };
    let current_line = if is_frame && !is_c {
        active_or_defined_line.filter(cell_truthy)
            .unwrap_or_else(|| support::number_cell(-1.0))
    } else {
        support::number_cell(-1.0)
    };
    let current_line = spoof_current_line.unwrap_or(current_line);
    let linedefined = if is_c {
        support::number_cell(-1.0)
    } else if is_frame {
        defined_line.filter(cell_truthy)
            .unwrap_or_else(|| support::number_cell(-1.0))
    } else {
        active_or_defined_line.filter(cell_truthy)
            .unwrap_or_else(|| support::number_cell(-1.0))
    };
    let proxy = proxy_func.and_then(|cell| proto_entry_cell(&cell));
    let info_name = proxy.and_then(|entry| field(support::cell_address(&entry), "name"))
        .filter(cell_truthy)
        .or_else(|| helper_table(&FUNCTION_NAMES)
            .and_then(|table| helper_cell(table, &function))
            .filter(cell_truthy))
        .or_else(|| frame_name.filter(cell_truthy))
        .unwrap_or_else(|| text_cell(lua_state, "").unwrap_or_else(support::nil_cell));
    let resolved = match proxy_func {
        Some(proxy) => proxy,
        None => resolve_cell(function),
    };
    let nups = closure_nups_of(&function).map(|count| count as f64).unwrap_or(0.0);
    let nparams_value = nparams.and_then(|cell| lua_number(&cell)).unwrap_or(0.0);
    let isvararg_value = isvararg.is_some_and(|cell|
        support::cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
    let source_text = short_src.and_then(|cell| support::string_value(&cell))
        .unwrap_or_default();
    let fields = [
        ("source", text_cell(lua_state, &source_text)),
        ("short_src", text_cell(lua_state, &source_text)),
        ("what", text_cell(lua_state, if is_c { "C" } else { "Lua" })),
        ("currentline", Some(current_line)),
        ("linedefined", Some(linedefined)),
        ("lastlinedefined", Some(support::number_cell(-1.0))),
        ("name", Some(info_name)),
        ("namewhat", text_cell(lua_state, "")),
        ("func", Some(resolved)),
        ("nups", Some(support::number_cell(nups))),
        ("nparams", Some(support::number_cell(nparams_value))),
        ("numparams", Some(support::number_cell(nparams_value))),
        ("isvararg", Some(support::boolean_cell(isvararg_value))),
        ("is_vararg", Some(support::number_cell(if isvararg_value { 1.0 } else { 0.0 }))),
    ];
    Ok(push_field_table(lua_state, &fields))
}

unsafe extern "sysv64" fn getinfo_impl_raw(lua_state: usize) -> i32 {
    finish_value(getinfo_impl_inner(lua_state))
}

fn traceback_impl_inner(lua_state: usize) -> Result<i32, usize> {
    let first = argument_or_nil(lua_state, 1);
    let second = argument_or_nil(lua_state, 2);
    let third = argument_or_nil(lua_state, 3);
    let _keeps = [keep_cell(lua_state, &first), keep_cell(lua_state, &second),
        keep_cell(lua_state, &third)];
    let mut thread: Option<Cell> = None;
    let mut message = first;
    let mut raw_level = second;
    let mut arg_base = 0i64;
    if support::cell_tag(&first) == TAG_THREAD {
        thread = Some(first);
        message = second;
        raw_level = third;
        arg_base = 1;
    }
    if !is_nil(&message) && !matches!(support::cell_tag(&message), 5 | TAG_NUMBER) {
        return Ok(raise_argument_error(lua_state, &format!(
            "invalid argument #{} to 'traceback' (string expected, got {})",
            arg_base + 1, type_name(&message))));
    }
    let mut level = 1.0;
    if thread.is_some() { level = 0.0; }
    if !is_nil(&raw_level) {
        let Some(level_value) = numeric_argument_cell(lua_state, &raw_level) else {
            return Ok(raise_argument_error(lua_state, &format!(
                "invalid argument #{} to 'traceback' (number expected, got {})",
                arg_base + 2, type_name(&raw_level))));
        };
        level = integer_argument_value(lua_number(&level_value).unwrap_or(f64::NAN));
    }
    if level < 0.0 {
        return Ok(raise_argument_error(lua_state, &format!(
            "invalid argument #{} to 'traceback' (level can't be negative)",
            arg_base + 2)));
    }
    let mut normalized_message = message;
    if support::cell_tag(&message) == TAG_NUMBER {
        let tostring = support::global_function(lua_state, "tostring");
        if let Some(tostring) = tostring {
            if let Ok(count) = support::call_lua(lua_state, tostring, &[message]) {
                if count >= 1 {
                    if let Some(text) = support::result_cell(lua_state, 0) {
                        normalized_message = text;
                    }
                }
            }
        }
    }
    if let Some(thread) = thread {
        let mut found_hidden = false;
        for index in 0..=4096i64 {
            let Some(function) = info_at_thread_level(lua_state, thread, index as f64)?
                else { break; };
            if is_hidden_function_cell(&function) { found_hidden = true; break; }
        }
        if !found_hidden {
            let Some(traceback) = stored_pointer(&BUILTIN_TRACEBACK) else { return Ok(0); };
            let count = support::call_lua(lua_state, traceback,
                &[thread, normalized_message, support::number_cell(level)])?;
            return Ok(count.min(i32::MAX as usize) as i32);
        }
        let mut lines: Vec<String> = Vec::new();
        if !is_nil(&normalized_message) {
            if let Some(text) = support::string_value(&normalized_message) {
                lines.push(text);
            }
        }
        let mut raw = level;
        while raw <= MAX_TRACEBACK_LEVEL {
            let Some(function) = info_at_thread_level(lua_state, thread, raw)?
                else { break; };
            if !is_hidden_function_cell(&function) && !is_c_closure(lua_state, &function)? {
                let values = info_source_line_name(lua_state,
                    &[thread, support::number_cell(raw)])?;
                lines.push(format_frame(values));
            }
            raw += 1.0;
        }
        if lines.is_empty() { return Ok(push_text_or_zero(lua_state, "")); }
        return Ok(push_text_or_zero(lua_state, &(lines.join("\n") + "\n")));
    }
    let mut found_hidden = false;
    for raw in 2..=4096i64 {
        let Some(function) = info_at_level(lua_state, raw as f64)? else { break; };
        if is_hidden_function_cell(&function) { found_hidden = true; break; }
    }
    if !found_hidden {
        let Some(traceback) = stored_pointer(&BUILTIN_TRACEBACK) else { return Ok(0); };
        let count = support::call_lua(lua_state, traceback,
            &[normalized_message, support::number_cell(level + 2.0)])?;
        return Ok(count.min(i32::MAX as usize) as i32);
    }
    let mut lines: Vec<String> = Vec::new();
    if !is_nil(&normalized_message) {
        if let Some(text) = support::string_value(&normalized_message) {
            lines.push(text);
        }
    }
    let mut start_raw: Option<f64> = Some(2.0);
    if level > 0.0 {
        let mut remaining = level;
        start_raw = Some(3.0);
        loop {
            let raw = start_raw.unwrap_or(0.0);
            let Some(function) = info_at_level(lua_state, raw)? else {
                start_raw = None;
                break;
            };
            if !is_hidden_function_cell(&function) {
                remaining -= 1.0;
                if remaining == 0.0 { break; }
            }
            let next = raw + 1.0;
            start_raw = Some(next);
            if next > MAX_TRACEBACK_LEVEL {
                start_raw = None;
                break;
            }
        }
    }
    if let Some(mut raw) = start_raw {
        while raw <= MAX_TRACEBACK_LEVEL {
            let Some(function) = info_at_level(lua_state, raw)? else { break; };
            if !is_hidden_function_cell(&function) && !is_c_closure(lua_state, &function)? {
                let values = info_source_line_name(lua_state,
                    &[support::number_cell(raw)])?;
                lines.push(format_frame(values));
            }
            raw += 1.0;
        }
    }
    if lines.is_empty() { return Ok(push_text_or_zero(lua_state, "")); }
    Ok(push_text_or_zero(lua_state, &(lines.join("\n") + "\n")))
}

fn format_frame(values: [Option<Cell>; 3]) -> String {
    let source = values[0].and_then(|cell| support::string_value(&cell));
    let line = values[1].and_then(|cell| lua_number(&cell));
    let name = values[2].and_then(|cell| support::string_value(&cell));
    format_frame_text(source.as_deref(), line, name.as_deref())
}

unsafe extern "sysv64" fn traceback_impl_raw(lua_state: usize) -> i32 {
    finish_value(traceback_impl_inner(lua_state))
}

fn error_impl_inner(lua_state: usize) -> Result<i32, usize> {
    let message = argument_or_nil(lua_state, 1);
    let level = argument_or_nil(lua_state, 2);
    let _keeps = [keep_cell(lua_state, &message), keep_cell(lua_state, &level)];
    let adjusted = if is_nil(&level) {
        let target = info_at_level(lua_state, 3.0)?;
        if target.as_ref().is_some_and(is_hidden_function_cell) { 0.0 } else { 3.0 }
    } else {
        let Some(level_value) = numeric_argument_cell(lua_state, &level) else {
            return Ok(raise_argument_error(lua_state, &format!(
                "invalid argument #2 to 'error' (number expected, got {})",
                type_name(&level))));
        };
        let integer_level = integer_argument_value(
            lua_number(&level_value).unwrap_or(f64::NAN));
        if integer_level <= 0.0 {
            0.0
        } else {
            let raw = integer_level + 2.0;
            if raw > MAX_DEBUG_LEVEL + 3.0 {
                MAX_DEBUG_LEVEL + 3.0
            } else {
                let target = info_at_level(lua_state, raw)?;
                if target.as_ref().is_some_and(is_hidden_function_cell) { 0.0 } else { raw }
            }
        }
    };
    let Some(error) = stored_pointer(&BUILTIN_ERROR) else { return Ok(0); };
    match support::call_lua(lua_state, error,
        &[message, support::number_cell(adjusted)]) {
        Ok(_) => Ok(0),
        Err(address) => Err(address),
    }
}

unsafe extern "sysv64" fn error_impl_raw(lua_state: usize) -> i32 {
    finish_value(error_impl_inner(lua_state))
}

fn getfenv_impl_inner(lua_state: usize) -> Result<i32, usize> {
    let first = argument_or_nil(lua_state, 1);
    let _first_keep = keep_cell(lua_state, &first);
    let active = trampoline_active(lua_state);
    let _active_keep = active.as_ref().and_then(|cell| keep_cell(lua_state, cell));
    let active_table = active.as_ref().and_then(table_of);
    if support::cell_tag(&first) == TAG_FUNCTION {
        if let Some(table) = active_table {
            if let Some(environment) = field(table, "env").filter(|cell| !is_nil(cell)) {
                if raw_equal(Some(first), field(table, "target")) {
                    return Ok(if support::push_cell(lua_state, &environment) { 1 } else { 0 });
                }
            }
        }
        if is_c_closure(lua_state, &first)? {
            return call_forward(lua_state, &NATIVE_GETFENV,
                &[support::number_cell(0.0)]);
        }
        return call_forward(lua_state, &NATIVE_GETFENV, &[first]);
    }
    let mut level = 1.0;
    if !is_nil(&first) {
        let Some(value) = numeric_argument_cell(lua_state, &first) else {
            return Ok(raise_argument_error(lua_state, &format!(
                "invalid argument #1 to 'getfenv' (number expected, got {})",
                type_name(&first))));
        };
        level = integer_argument_value(lua_number(&value).unwrap_or(f64::NAN));
        if level < 0.0 {
            return Ok(raise_argument_error(lua_state,
                "invalid argument #1 to 'getfenv' (level must be non-negative)"));
        }
    }
    if level > MAX_DEBUG_LEVEL {
        return Ok(raise_argument_error(lua_state,
            "invalid argument #1 to 'getfenv' (invalid level)"));
    }
    if let Some(table) = active_table {
        if level >= 2.0 {
            let frame = info_at_level(lua_state, 3.0)?;
            if raw_equal(field(table, "target"), frame) {
                let entry = field(table, "callstack")
                    .and_then(|cell| table_of(&cell))
                    .and_then(|callstack| support::index_number_chain(
                        callstack, (level - 1.0) as usize))
                    .map(|(value, tag)| support::cell_from(value, tag));
                if let Some(entry) = entry.filter(|cell|
                    support::cell_tag(cell) == TAG_TABLE) {
                    let entry_table = support::cell_address(&entry);
                    if let Some(environment) = field(entry_table, "env")
                        .filter(|cell| support::cell_tag(cell) == TAG_TABLE) {
                        return Ok(if support::push_cell(lua_state, &environment) { 1 } else { 0 });
                    }
                    if let Some(function) = field(entry_table, "func")
                        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION) {
                        if is_c_closure(lua_state, &function)? {
                            return call_forward(lua_state, &NATIVE_GETFENV,
                                &[support::number_cell(0.0)]);
                        }
                        let Some(pcall) = support::global_function(lua_state, "pcall")
                            else { return Ok(0); };
                        let Some(provider) = stored_pointer(&NATIVE_GETFENV)
                            else { return Ok(0); };
                        let count = support::call_lua(lua_state, pcall,
                            &[support::function_cell(provider), function])?;
                        let ok = count >= 1 && option_truthy(support::result_cell(lua_state, 0));
                        let environment = if count >= 2 {
                            support::result_cell(lua_state, 1)
                        } else { None };
                        if ok && environment.as_ref()
                            .is_some_and(|cell| support::cell_tag(cell) == TAG_TABLE) {
                            if let Some(environment) = environment {
                                if support::push_cell(lua_state, &environment) {
                                    return Ok(1);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let Some(target) = info_at_level(lua_state, level + 2.0)? else {
        return Ok(raise_argument_error(lua_state,
            "invalid argument #1 to 'getfenv' (invalid level)"));
    };
    if let Some(table) = active_table {
        if let Some(environment) = field(table, "env").filter(|cell| !is_nil(cell)) {
            if raw_equal(Some(target), field(table, "target")) {
                return Ok(if support::push_cell(lua_state, &environment) { 1 } else { 0 });
            }
        }
    }
    if is_c_closure(lua_state, &target)? {
        return call_forward(lua_state, &NATIVE_GETFENV, &[support::number_cell(0.0)]);
    }
    call_forward(lua_state, &NATIVE_GETFENV, &[target])
}

unsafe extern "sysv64" fn getfenv_impl_raw(lua_state: usize) -> i32 {
    finish_value(getfenv_impl_inner(lua_state))
}

// ---------------------------------------------------------------------------
// debug.getupvalue(s), getconstant(s), setconstant, setupvalue, getstack,
// setstack, getproto(s).
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn getupvalue_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.getupvalue") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let maximum = closure_nups_of(&function).unwrap_or(0) as f64;
    let index = match debug_index_check(lua_state, &argument_or_nil(lua_state, 2),
        maximum, "debug.getupvalue") {
        Ok(index) => index,
        Err(code) => return code,
    };
    match get_upvalue_cell(support::cell_address(&function), index) {
        Some(value) => if support::push_cell(lua_state, &value) { 1 } else { 0 },
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn getupvalues_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.getupvalues") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let closure = support::cell_address(&function);
    let count = closure_nups_of(&function).unwrap_or(0);
    let Some(table) = support::create_table(lua_state, count as i32, 0) else { return 0; };
    let table_cell = support::table_cell(table);
    for index in 1..=count {
        if let Some(value) = get_upvalue_cell(closure, index) {
            if !support::set_table_value(lua_state, &table_cell,
                &support::number_cell(index as f64), &value) { return 0; }
        }
    }
    1
}

unsafe extern "sysv64" fn getconstant_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.getconstant") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let proto = closure_proto(support::cell_address(&function));
    let maximum = proto.and_then(|proto| proto_count(proto, PROTO_SIZEK))
        .unwrap_or(0) as f64;
    let index = match debug_index_check(lua_state, &argument_or_nil(lua_state, 2),
        maximum, "debug.getconstant") {
        Ok(index) => index,
        Err(code) => return code,
    };
    match proto.and_then(|proto| constant_cell(proto, index)) {
        Some(value) => if support::push_cell(lua_state, &value) { 1 } else { 0 },
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn getconstants_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.getconstants") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let proto = closure_proto(support::cell_address(&function));
    let count = proto.and_then(|proto| proto_count(proto, PROTO_SIZEK)).unwrap_or(0);
    let Some(table) = support::create_table(lua_state, count as i32, 0) else { return 0; };
    let table_cell = support::table_cell(table);
    if let Some(proto) = proto {
        for index in 1..=count {
            if let Some(value) = constant_cell(proto, index) {
                if !support::set_table_value(lua_state, &table_cell,
                    &support::number_cell(index as f64), &value) { return 0; }
            }
        }
    }
    1
}

unsafe extern "sysv64" fn setconstant_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.setconstant") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let proto = closure_proto(support::cell_address(&function));
    let maximum = proto.and_then(|proto| proto_count(proto, PROTO_SIZEK))
        .unwrap_or(0) as f64;
    let index = match debug_index_check(lua_state, &argument_or_nil(lua_state, 2),
        maximum, "debug.setconstant") {
        Ok(index) => index,
        Err(code) => return code,
    };
    let value = argument_or_nil(lua_state, 3);
    let current = proto.and_then(|proto| constant_cell(proto, index));
    let current_type = current.as_ref().map(type_name).unwrap_or("nil");
    if current_type != type_name(&value) {
        let Some(error) = stored_pointer(&BUILTIN_ERROR) else { return 0; };
        return match support::call_lua(lua_state, error,
            &[text_cell(lua_state, "debug.setconstant: replacement constant type does not match")
                .unwrap_or_else(support::nil_cell),
              support::number_cell(2.0)]) {
            Ok(_) => 0,
            Err(address) => support::finish(Err(address)),
        };
    }
    if let Some(proto) = proto {
        if let Some(count) = proto_count(proto, PROTO_SIZEK) {
            if index <= count {
                if let Some(array) = read_ptr(proto + PROTO_CONSTANTS)
                    .filter(|&ptr| plausible_ptr(ptr)) {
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

unsafe extern "sysv64" fn setupvalue_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.setupvalue") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let maximum = closure_nups_of(&function).unwrap_or(0) as f64;
    let index = match debug_index_check(lua_state, &argument_or_nil(lua_state, 2),
        maximum, "debug.setupvalue") {
        Ok(index) => index,
        Err(code) => return code,
    };
    let value = argument_or_nil(lua_state, 3);
    if support::cell_tag(&value) > 12 { return 0; }
    if let Some((address, owner)) = upvalue_address(support::cell_address(&function), index) {
        if write_raw(address, &value) {
            gc_barrier(lua_state, owner, &value);
        }
    }
    0
}

fn stack_slot(lua_state: usize, level: usize, slot: usize) -> Option<Cell> {
    let (base, count) = stack_frame(lua_state, level)?;
    if slot > count { return None; }
    let mut value = [0u8; TVALUE_STRIDE];
    if !read_raw(base + (slot - 1) * TVALUE_STRIDE, &mut value)
        || u32::from_le_bytes(value[12..16].try_into().unwrap()) > 12 {
        return None;
    }
    Some(value)
}

unsafe extern "sysv64" fn getstack_impl_raw(lua_state: usize) -> i32 {
    let level_cell = argument_or_nil(lua_state, 1);
    let index_cell = support::argument_cell(lua_state, 2);
    if let Some(error) = debug_index_error(lua_number(&level_cell), Some(128.0)) {
        return support::fail(lua_state, &format!("debug.getstack level: {error}"));
    }
    let level = lua_number(&level_cell).unwrap_or(0.0) as usize;
    // The Lua body was a separate frame; the native body is one frame, so the
    // executor stack level drops by one.
    let count = stack_frame(lua_state, level)
        .map(|(_, count)| count).unwrap_or(0) as f64;
    if let Some(index_cell) = index_cell {
        if let Some(error) = debug_index_error(lua_number(&index_cell), Some(count)) {
            return support::fail(lua_state, &format!("debug.getstack: {error}"));
        }
        let index = lua_number(&index_cell).unwrap_or(0.0) as usize;
        return match stack_slot(lua_state, level, index) {
            Some(value) => if support::push_cell(lua_state, &value) { 1 } else { 0 },
            None => support::push_nil(lua_state),
        };
    }
    let Some(table) = support::create_table(lua_state, count as i32, 0) else { return 0; };
    let table_cell = support::table_cell(table);
    for slot in 1..=count as usize {
        if let Some(value) = stack_slot(lua_state, level, slot) {
            if !support::set_table_value(lua_state, &table_cell,
                &support::number_cell(slot as f64), &value) { return 0; }
        }
    }
    1
}

unsafe extern "sysv64" fn setstack_impl_raw(lua_state: usize) -> i32 {
    let level_cell = argument_or_nil(lua_state, 1);
    let index_cell = argument_or_nil(lua_state, 2);
    if let Some(error) = debug_index_error(lua_number(&level_cell), Some(128.0)) {
        return support::fail(lua_state, &format!("debug.setstack level: {error}"));
    }
    let level = lua_number(&level_cell).unwrap_or(0.0) as usize;
    let count = stack_frame(lua_state, level)
        .map(|(_, count)| count).unwrap_or(0) as f64;
    if let Some(error) = debug_index_error(lua_number(&index_cell), Some(count)) {
        return support::fail(lua_state, &format!("debug.setstack: {error}"));
    }
    let index = lua_number(&index_cell).unwrap_or(0.0) as usize;
    let value = argument_or_nil(lua_state, 3);
    if support::cell_tag(&value) > 12 { return 0; }
    if let Some((base, count)) = stack_frame(lua_state, level) {
        if index <= count && write_raw(base + (index - 1) * TVALUE_STRIDE, &value) {
            gc_barrier(lua_state, lua_state, &value);
        }
    }
    0
}

unsafe extern "sysv64" fn getproto_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.getproto") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let proto = closure_proto(support::cell_address(&function));
    let maximum = proto.and_then(|proto| proto_count(proto, PROTO_SIZEP))
        .unwrap_or(0) as f64;
    let index_cell = argument_or_nil(lua_state, 2);
    if let Some(error) = debug_index_error(lua_number(&index_cell), Some(maximum)) {
        return support::fail(lua_state, &format!("debug.getproto: {error}"));
    }
    let active = argument_or_nil(lua_state, 3);
    if !is_nil(&active) && support::cell_tag(&active) != TAG_BOOLEAN {
        return support::fail(lua_state, "debug.getproto: active must be a boolean");
    }
    if support::cell_tag(&active) == TAG_BOOLEAN && active[0] != 0 {
        let values = match call_provider(lua_state, "__synx_debug_getactiveprotos",
            &[function, index_cell]) {
            Ok(values) => values.into_iter().next().unwrap_or_else(support::nil_cell),
            Err(address) => return support::finish(Err(address)),
        };
        if support::cell_tag(&values) != TAG_TABLE {
            return support::fail(lua_state,
                "debug.getproto could not enumerate live closures");
        }
        let _values_keep = keep_cell(lua_state, &values);
        let values_table = support::cell_address(&values);
        if sequence_length(values_table) == 0 {
            let raw = match call_provider(lua_state, "__synx_debug_getproto",
                &[function, index_cell]) {
                Ok(results) => results.into_iter().next().unwrap_or_else(support::nil_cell),
                Err(address) => return support::finish(Err(address)),
            };
            if support::cell_tag(&raw) == TAG_FUNCTION && closure_nups_of(&raw) == Some(0) {
                let _ = support::set_table_value(lua_state, &values,
                    &support::number_cell(1.0), &raw);
            }
        }
        return if support::push_cell(lua_state, &values) { 1 } else { 0 };
    }
    match call_provider(lua_state, "__synx_debug_getproto", &[function, index_cell]) {
        Ok(count) => count.len().min(i32::MAX as usize) as i32,
        Err(address) => support::finish(Err(address)),
    }
}

unsafe extern "sysv64" fn getprotos_impl_raw(lua_state: usize) -> i32 {
    let function = match debug_function_value(lua_state,
        argument_or_nil(lua_state, 1), "debug.getprotos") {
        Ok(value) => value,
        Err(code) => return code,
    };
    let _function_keep = keep_cell(lua_state, &function);
    let proto = closure_proto(support::cell_address(&function));
    let count = proto.and_then(|proto| proto_count(proto, PROTO_SIZEP)).unwrap_or(0);
    let Some(table) = support::create_table(lua_state, count as i32, 0) else { return 0; };
    let table_cell = support::table_cell(table);
    let _table_keep = keep_cell(lua_state, &table_cell);
    for index in 1..=count {
        let value = match call_provider(lua_state, "__synx_debug_getproto",
            &[function, support::number_cell(index as f64)]) {
            Ok(results) => results.into_iter().next().unwrap_or_else(support::nil_cell),
            Err(address) => return support::finish(Err(address)),
        };
        let _ = support::set_table_value(lua_state, &table_cell,
            &support::number_cell(index as f64), &value);
    }
    if support::push_cell(lua_state, &table_cell) { 1 } else { 0 }
}

// ---------------------------------------------------------------------------
// getgc rewrap: the native snapshot stays live only while the VM's GC runs, so
// the weak-value metatable is attached here and nowhere else.
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn getgc_impl_raw(lua_state: usize) -> i32 {
    let include_tables = support::argument_cell(lua_state, 1)
        .is_some_and(|cell| support::cell_tag(&cell) == TAG_BOOLEAN && cell[0] != 0);
    let Some(provider) = stored_pointer(&NATIVE_GETGC) else { return 0; };
    let count = match support::call_lua(lua_state, provider,
        &[support::boolean_cell(include_tables)]) {
        Ok(count) => count,
        Err(address) => return support::finish(Err(address)),
    };
    let result = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let one = i32::from(count >= 1);
    let Some(result) = result.filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return one; };
    let Some(metatable) = support::create_table(lua_state, 0, 1) else { return one; };
    if let Some(mode) = text_cell(lua_state, "v") {
        let _ = support::set_field_value(lua_state, metatable, "__mode", &mode);
    }
    let Some(setmetatable) = support::global_function(lua_state, "setmetatable")
        else { return one; };
    match support::call_lua(lua_state, setmetatable,
        &[result, support::table_cell(metatable)]) {
        Ok(_) => 1,
        Err(address) => support::finish(Err(address)),
    }
}

// ---------------------------------------------------------------------------
// Post-install environment seeding: when the identity environment has no
// _G/shared, borrow them from the first live game script environment.
// ---------------------------------------------------------------------------

fn nil_or_missing(cell: &Option<Cell>) -> bool {
    cell.as_ref().is_none_or(is_nil)
}

/// Which renv fields still need a value.
fn renv_fields(has_globals: bool, has_shared: bool) -> (bool, bool) {
    (!has_globals, !has_shared)
}

unsafe extern "sysv64" fn seed_renv_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let Some(provider) = support::global_function(lua_state, "__synx_gc_environments_raw")
            else { return Ok(0); };
        let Some(pcall) = support::global_function(lua_state, "pcall") else { return Ok(0); };
        let count = support::call_lua(lua_state, pcall, &[support::function_cell(provider)])?;
        if count < 2 || !support::result_boolean(lua_state, 0) { return Ok(0); }
        let Some(environments) = support::result_cell(lua_state, 1)
            .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return Ok(0); };
        let Some(_environments_keep) = keep_cell(lua_state, &environments) else { return Ok(0); };
        let Some(getrenv) = support::global_function(lua_state, "getrenv") else { return Ok(0); };
        let Some(renv) = call_first(lua_state, getrenv, &[])?
            .filter(|cell| support::cell_tag(cell) == TAG_TABLE) else { return Ok(0); };
        let Some(_renv_keep) = keep_cell(lua_state, &renv) else { return Ok(0); };
        let renv_address = support::cell_address(&renv);
        let (fill_globals, fill_shared) = renv_fields(
            !nil_or_missing(&field(renv_address, "_G")),
            !nil_or_missing(&field(renv_address, "shared")));
        if !fill_globals && !fill_shared { return Ok(0); }
        let typeof_fn = support::global_function(lua_state, "typeof");
        let environments_address = support::cell_address(&environments);
        let mut index = 1usize;
        while let Some((value, tag)) = support::lookup_number_field(environments_address, index) {
            index += 1;
            let environment = support::cell_from(value, tag);
            if table_of(&environment).is_none() || raw_equal(Some(environment), Some(renv)) {
                continue;
            }
            let Some(_environment_keep) = keep_cell(lua_state, &environment)
                else { return Ok(0); };
            let script = field(value, "script").unwrap_or_else(support::nil_cell);
            let is_instance = match typeof_fn {
                Some(typeof_fn) => match support::call_lua(lua_state, typeof_fn, &[script]) {
                    Ok(count) if count >= 1 => support::result_cell(lua_state, 0)
                        .and_then(|cell| support::string_value(&cell)).as_deref()
                        == Some("Instance"),
                    Ok(_) => false,
                    Err(address) => return Err(address),
                },
                None => false,
            };
            if !is_instance { continue; }
            let game_globals = field(value, "_G").filter(|cell| table_of(cell).is_some());
            let game_shared = field(value, "shared").filter(|cell| table_of(cell).is_some());
            let (Some(game_globals), Some(game_shared)) = (game_globals, game_shared)
                else { continue; };
            if fill_globals {
                let _ = support::set_field_value(lua_state, renv_address, "_G", &game_globals);
            }
            if fill_shared {
                let _ = support::set_field_value(lua_state, renv_address, "shared", &game_shared);
            }
            break;
        }
        Ok(0)
    })())
}

/// The four-line orchestration that used to be `-- @wrapper debug.WRAPPER`.
/// Rust owns it now and runs it at the same point in the sequence: prepare
/// builds the helper tables, install extends the builtin debug table, and seed
/// fills the identity environment's _G/shared from a live script environment.
const WRAPPER_SOURCE: &str = r#"
local builtin = debug
__synx_debug_prepare_raw()
__synx_debug_install_raw(builtin)
__synx_debug_seed_renv_raw()
"#;

pub fn install_wrapper() -> Result<(), String> {
    let bytecode = crate::scripts::luau::compile(WRAPPER_SOURCE)?;
    crate::run_chunk(&bytecode, "synx_debug_wrappers")?;
    Ok(())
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
    ACTIVE_FOR_THREAD_THUNK.store(callbacks.thunk(active_for_thread_native)
        .ok_or("active-for-thread thunk is unavailable")?, Ordering::Release);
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
        ("__synx_debug_prepare_raw", prepare_native),
        ("__synx_debug_helpers_init_raw", helpers_init_native),
        ("__synx_debug_vm_init_raw", vm_init_native),
        ("__synx_bind_trampoline_raw", bind_trampoline_native),
        ("__synx_debug_fake_entry_info_raw", fake_entry_info_raw),
        ("__synx_debug_fake_entry_getinfo_raw", fake_entry_getinfo_raw),
        ("__synx_debug_info_impl_raw", info_impl_raw),
        ("__synx_debug_getinfo_impl_raw", getinfo_impl_raw),
        ("__synx_debug_traceback_impl_raw", traceback_impl_raw),
        ("__synx_debug_error_impl_raw", error_impl_raw),
        ("__synx_debug_getfenv_impl_raw", getfenv_impl_raw),
        ("__synx_debug_getupvalue_impl_raw", getupvalue_impl_raw),
        ("__synx_debug_getupvalues_impl_raw", getupvalues_impl_raw),
        ("__synx_debug_getconstant_impl_raw", getconstant_impl_raw),
        ("__synx_debug_getconstants_impl_raw", getconstants_impl_raw),
        ("__synx_debug_setconstant_impl_raw", setconstant_impl_raw),
        ("__synx_debug_setupvalue_impl_raw", setupvalue_impl_raw),
        ("__synx_debug_getstack_impl_raw", getstack_impl_raw),
        ("__synx_debug_setstack_impl_raw", setstack_impl_raw),
        ("__synx_debug_getproto_impl_raw", getproto_impl_raw),
        ("__synx_debug_getprotos_impl_raw", getprotos_impl_raw),
        ("__synx_debug_getgc_impl_raw", getgc_impl_raw),
        ("__synx_debug_seed_renv_raw", seed_renv_native),
        ("disassemble", disassemble_native),
        ("__synx_debug_isvalidlevel_raw", isvalidlevel_native),
        ("__synx_debug_getcallstack_raw", getcallstack_native),
        ("__synx_debug_install_raw", debug_install_native),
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
    fn wrapper_source_prepares_installs_then_seeds_in_order() {
        let prepare = WRAPPER_SOURCE.find("__synx_debug_prepare_raw()").expect("prepare");
        let install = WRAPPER_SOURCE.find("__synx_debug_install_raw(builtin)").expect("install");
        let seed = WRAPPER_SOURCE.find("__synx_debug_seed_renv_raw()").expect("seed");
        assert!(prepare < install && install < seed);
        assert!(WRAPPER_SOURCE.contains("local builtin = debug"));
        crate::scripts::luau::compile(WRAPPER_SOURCE).expect("debug wrapper source compiles");
    }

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
    fn debug_alias_rows_are_unique_and_complete() {
        use super::DEBUG_ALIASES;
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for (alias, name) in DEBUG_ALIASES {
            assert!(seen.insert(*alias), "{alias}");
            assert!(!name.is_empty());
        }
        for expected in ["getupvalue", "getupvalues", "getconstant", "getconstants",
            "setconstant", "setupvalue", "getstack", "setstack", "getproto", "getprotos"] {
            assert!(seen.contains(expected), "{expected}");
        }
    }

    #[test]
    fn extended_rows_are_unique_and_complete() {
        use super::{EXTENDED_EXPORT_ROWS, EXTENDED_NATIVE_ROWS};
        use std::collections::HashSet;
        let mut natives = HashSet::new();
        for (name, provider) in EXTENDED_NATIVE_ROWS {
            assert!(natives.insert(*name), "{name}");
            assert!(provider.starts_with("__synx_"), "{provider}");
        }
        let mut exports = HashSet::new();
        for (name, implementation) in EXTENDED_EXPORT_ROWS {
            assert!(exports.insert(*name), "{name}");
            assert!(implementation.starts_with("__synx_"), "{implementation}");
        }
        for expected in ["info", "traceback", "getinfo", "error", "getfenv"] {
            assert!(exports.contains(expected), "{expected}");
        }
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

    #[test]
    fn option_positions_follow_the_lua_remap_walk() {
        // Options past the packed result count still advance the cursor.
        assert_eq!(option_positions("nslfa", 3), vec![(1, b'n'), (2, b's'), (3, b'l')]);
        // 'a' consumes two result slots, so the next code starts at 3.
        assert_eq!(option_positions("an", 4), vec![(1, b'a'), (3, b'n')]);
        assert_eq!(option_positions("", 4), Vec::new());
        assert_eq!(option_positions("f", 0), Vec::new());
    }

    #[test]
    fn frame_text_matches_traceback_formatting() {
        assert_eq!(format_frame_text(Some("game.X"), Some(12.0), Some("update")),
            "game.X:12 function update");
        assert_eq!(format_frame_text(Some("game.X"), Some(-1.0), None), "game.X");
        assert_eq!(format_frame_text(None, Some(0.0), Some("")), "");
        assert_eq!(format_frame_text(Some("src"), Some(1.5), Some("f")),
            "src:1.5 function f");
    }

    #[test]
    fn raw_equality_normalizes_nil_and_compares_by_value() {
        assert!(raw_equal(None, None));
        assert!(raw_equal(Some(support::nil_cell()), None));
        assert!(!raw_equal(Some(support::nil_cell()), Some(support::number_cell(1.0))));
        assert!(raw_equal(Some(support::number_cell(2.5)), Some(support::number_cell(2.5))));
        assert!(!raw_equal(Some(support::number_cell(1.0)), Some(support::number_cell(2.0))));
        assert!(raw_equal(Some(support::boolean_cell(true)), Some(support::boolean_cell(true))));
        assert!(!raw_equal(Some(support::boolean_cell(true)), Some(support::boolean_cell(false))));
        assert!(raw_equal(Some(support::function_cell(0x1000)), Some(support::function_cell(0x1000))));
        assert!(!raw_equal(Some(support::function_cell(0x1000)), Some(support::function_cell(0x2000))));
    }

    #[test]
    fn trampoline_binding_plan_only_fills_the_gaps() {
        assert_eq!(binding_plan(true, true, true),
            TrampolineBinding { call_binder: true, create_threads: false, create_lookup: false });
        assert_eq!(binding_plan(false, false, false),
            TrampolineBinding { call_binder: false, create_threads: true, create_lookup: true });
        assert_eq!(binding_plan(true, false, true),
            TrampolineBinding { call_binder: true, create_threads: true, create_lookup: false });
    }

    #[test]
    fn only_function_cells_are_marked_as_new_cclosures() {
        assert!(!mark_new_cclosure(0, &support::number_cell(1.0)));
        assert!(!mark_new_cclosure(0, &support::table_cell(1)));
        // No helper table is installed outside a live session.
        assert!(!mark_new_cclosure(0, &support::function_cell(1)));
    }

    #[test]
    fn trampoline_slot_falls_back_only_for_a_nil_thread() {
        assert_eq!(slot_source(true), SlotSource::Active);
        assert_eq!(slot_source(false), SlotSource::Threads);
    }

    #[test]
    fn renv_fields_fill_only_the_missing_entries() {
        assert_eq!(renv_fields(true, true), (false, false));
        assert_eq!(renv_fields(false, true), (true, false));
        assert_eq!(renv_fields(true, false), (false, true));
        assert_eq!(renv_fields(false, false), (true, true));
    }
}

            
           
           
                                                                
                                      
                                         
                                         
                                       
                                                                                             
                                                              
                                                     
                                                    
                                                                   
                                                                      
                                                   
                                                      
                                                 
                                                                                   
                                                     
                                                                               
     

           
                                                 
                                                     
                                                                    
                                                                       
                                  
                      
                                                                                
                                                    
                                                                             
                                                          
                                   
                             
                                                                          
         
                      
                     
                                                              
                                                             
     

           
                                                         
                                
                                  
                                                 
                                    
                                                               
                                                                          
                                                                                               
                                     
                                                                                     
                                     
                                                                                     
                                                                             
                                                   
                                                                       
                                                                          
                                                                                       
                                                                        
                                        
                                                                                     
                                                                        
     

           
                           
                                                                                                     
     

           
                                               
                                                     
                                                                    
                                                                       
                                  
                      
                                                                                
                                                    
                                                                             
                                                          
                                                                      
     

           
                                             
                                                     
                                  
                      
                                                                                    
                                      
                                         
                                                     
                                                                       
                                                           
                                                   
                                                                        
                                                                              
     

           
                                               
                                                        
                                                                   
                                                                 
                                            
                                                            
                                               
                                                                                                                
                                                                                                           
                                                                                                                
                                    
                                                       
                                                                        
                                                           
                                                                                                      
                                                                                          
                                                             
                                                                                
                                                                  
                                                                
                                                                         
     

 
