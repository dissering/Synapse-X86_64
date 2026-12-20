                                                                           
                                                                           
                                                                         

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NIL, TAG_TABLE, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_u32, read_u8};

const LUA_GLOBALSINDEX: i32 = -10002;
const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_VALUE_RVA: usize = 0x236_45cc;
const PUSH_NIL_RVA: usize = 0x236_66d2;
const GET_METATABLE_RVA: usize = 0x236_5ef0;
const SET_METATABLE_RVA: usize = 0x236_5e24;
const SET_READONLY_RVA: usize = 0x236_5b8c;
const TABLE_READONLY_OFFSET: usize = 6;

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

unsafe extern "sysv64" fn getrawmetatable(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if argument(lua_state, 1).is_none() { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let get: unsafe extern "sysv64" fn(usize, i32) -> i32 = unsafe { std::mem::transmute(image + GET_METATABLE_RVA) };
    let nil: unsafe extern "sysv64" fn(usize) = unsafe { std::mem::transmute(image + PUSH_NIL_RVA) };
    guest::exec::with_guest_fs(|| unsafe {
        if get(lua_state, 1) == 0 { nil(lua_state); }
    });
    1
}

unsafe extern "sysv64" fn setreadonly(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some((cell, TAG_TABLE)) = argument(lua_state, 1) else { return 0; };
    let Some((flag_cell, TAG_BOOLEAN)) = argument(lua_state, 2) else { return 0; };
    let Some(table) = read_ptr(cell).filter(|&ptr| plausible_ptr(ptr)) else { return 0; };
    let Some(current) = read_u8(table + TABLE_READONLY_OFFSET) else { return 0; };
    let Some(flag) = read_u8(flag_cell) else { return 0; };
    if current > 3 { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let set: unsafe extern "sysv64" fn(usize, usize, i32) = unsafe { std::mem::transmute(image + SET_READONLY_RVA) };
    guest::exec::with_guest_fs(|| unsafe { set(lua_state, table, i32::from(flag != 0)) });
    0
}

unsafe extern "sysv64" fn setrawmetatable(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if argument(lua_state, 1).is_none() { return 0; }
    let Some((_, tag)) = argument(lua_state, 2) else { return 0; };
    if tag != TAG_TABLE && tag != TAG_NIL { return 0; }
    let image = IMAGE_BASE.load(Ordering::Acquire);
    let push: unsafe extern "sysv64" fn(usize, i32) = unsafe { std::mem::transmute(image + PUSH_VALUE_RVA) };
    let set: unsafe extern "sysv64" fn(usize, i32) -> i32 = unsafe { std::mem::transmute(image + SET_METATABLE_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, 2); set(lua_state, 1); push(lua_state, 1); });
    1
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"getrawmetatable", getrawmetatable as unsafe extern "sysv64" fn(usize) -> i32),
            (c"setreadonly", setreadonly as unsafe extern "sysv64" fn(usize) -> i32),
            (c"setrawmetatable", setrawmetatable as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}
