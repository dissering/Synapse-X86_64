                                                                        
                                                                

use std::arch::asm;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

const LUA_REGISTRYINDEX: i32 = -10000;
const LUA_GLOBALSINDEX: i32 = -10002;
const LUA_PUSHVALUE_RVA: usize = 0x236_45cc;
const LUA_PUSHCLOSUREK_RVA: usize = 0x236_554f;
const LUA_SETFIELD_RVA: usize = 0x236_4694;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base;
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

unsafe extern "sysv64" fn getreg(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let image = IMAGE_BASE.load(Ordering::Relaxed);
    if image == 0 { return 0; }
    let push: unsafe extern "sysv64" fn(usize, i32) =
        std::mem::transmute(image + LUA_PUSHVALUE_RVA);
    guest::exec::with_guest_fs(|| push(lua_state, LUA_REGISTRYINDEX));
    1
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + LUA_PUSHCLOSUREK_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + LUA_SETFIELD_RVA);
        push(snapshot.lua_state, getreg, c"getreg".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"getreg".as_ptr());
    });
    Ok(())
}

/// The public `cache` table forwards.
///
/// Startup stage `cache_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"cache = {}
cache.invalidate = mark_forwarder(function(instance) return synx.native("__synx_cache_invalidate", instance) end)
cache.iscached = mark_forwarder(function(instance) return synx.native("__synx_cache_iscached", instance) end)
cache.replace = mark_forwarder(function(instance, replacement) return synx.native("__synx_cache_replace", instance, replacement) end)"#;
