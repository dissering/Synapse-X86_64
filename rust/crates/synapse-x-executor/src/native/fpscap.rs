                                                                            
   
                                                                              
                                                                  
                                                                           
                                                            

use std::{arch::asm, ffi::c_char, sync::atomic::{AtomicUsize, Ordering}};

use guest::{
    layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NUMBER, TVALUE_STRIDE},
    memory::{plausible_ptr, read_i32, read_ptr, read_raw, read_u32, write_i32, write_ptr, write_raw},
};

const NAME_RVA: usize = 0x2C18DE;
const DESCRIPTOR_RVA: usize = 0x73612E8;
const TARGET_RVA: usize = 0x7423E30;
const PUSH_CCLOSURE_RVA: usize = 0x236_554F;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const NAME: &[u8] = b"TaskSchedulerTargetFps\0";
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

fn target(image: usize) -> Option<usize> {
    let name = image.checked_add(NAME_RVA)?;
    let descriptor = image.checked_add(DESCRIPTOR_RVA)?;
    let target = image.checked_add(TARGET_RVA)?;
    let mut actual = [0u8; NAME.len()];
    if !read_raw(name, &mut actual) || actual != NAME { return None; }
    if read_ptr(descriptor)? != 0x200000002
        || read_ptr(descriptor + 8)? != name
        || read_ptr(descriptor + 0x10)? != NAME.len() - 1
        || read_ptr(descriptor + 0x18)? != target
        || read_ptr(target + 8)? != name
        || read_ptr(target + 0x10)? != NAME.len() - 1
    { return None; }
    Some(target)
}

fn rate_arg(lua_state: usize) -> Option<i32> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12)? != TAG_NUMBER { return None; }
    let value = f64::from_bits(read_ptr(base)? as u64);
    (value.is_finite() && value >= 0.0 && value <= i32::MAX as f64 && value.fract() == 0.0)
        .then_some(value as i32)
}

fn push(lua_state: usize, bits: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&bits.to_le_bytes());
    cell[12..].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

unsafe extern "sysv64" fn set_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let success = rate_arg(lua_state)
        .and_then(|rate| {
            let image = IMAGE_BASE.load(Ordering::Relaxed);
            let location = target(image)?;
            (write_i32(location, rate) && read_i32(location) == Some(rate)).then_some(())
        })
        .is_some();
    push(lua_state, success as u64, TAG_BOOLEAN)
}

unsafe extern "sysv64" fn get_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    let Some(value) = target(image).and_then(read_i32) else { return 0; };
    push(lua_state, (value as f64).to_bits(), TAG_NUMBER)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if target(snapshot.image_base).is_none() {
        return Err("TaskSchedulerTargetFps metadata does not match build 25104".into());
    }
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synapse_setfpscap_raw", set_raw as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synapse_getfpscap_raw", get_raw as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}
