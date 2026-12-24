                                                   
   
                                                                          
                                                                          
                                                                          
                                                                         
                                                                          

use std::arch::asm;
use std::ffi::{c_char, CString};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use guest::layout::{CLOSURE_PROTO, LS_BASE, LS_GLOBALS, LS_TOP, TAG_FUNCTION, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, query_region, read_ptr, read_u8, read_u32, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MODULE_PIN_FLAGS: u32 = 0x0000_0004 | 0x0000_0001;                      
                                                                       
                                                                      
                                                                      
const CLOSURE_C_CALLBACK: usize = 0x28;

static EXECUTOR_GLOBALS: AtomicUsize = AtomicUsize::new(0);
static MODULE_PIN: OnceLock<Result<(), String>> = OnceLock::new();
                                                                            
                                                                            
                                                                                
static CALLBACK_IMAGE: OnceLock<ExecutableImage> = OnceLock::new();

struct ExecutableRange {
    start: usize,
    end: usize,
}

struct ExecutableImage {
    base: usize,
    ranges: Box<[ExecutableRange]>,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut usize) -> i32;
}

fn pin_executor_module() -> Result<(), String> {
    MODULE_PIN.get_or_init(|| {
        let mut module = 0usize;
        let ok = unsafe { GetModuleHandleExW(MODULE_PIN_FLAGS,
            isexecutorclosure as *const () as *const u16, &mut module) };
        if ok != 0 && module != 0 { return Ok(()); }
        // The embedded executor is mapped as private executable memory, not as a
        // loader module, so GetModuleHandleExW cannot return its base. Accept the
        // mapping when the callback address resolves to the executor's own base.
        let mapped = crate::module() as usize;
        if mapped != 0
            && executable_image(isexecutorclosure as *const () as usize) == Some(mapped) {
            return Ok(());
        }
        Err(format!("could not pin callback module: {}", std::io::Error::last_os_error()))
    }).clone()
}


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

fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..].copy_from_slice(&1u32.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn argument_closure(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    if top < base + TVALUE_STRIDE || read_u32(base + 12)? != TAG_FUNCTION { return None; }
    read_ptr(base).filter(|&ptr| plausible_ptr(ptr))
}

fn executor_context(lua_state: usize) -> bool {
    let expected_globals = EXECUTOR_GLOBALS.load(Ordering::Acquire);
    expected_globals != 0
        && read_ptr(lua_state + LS_GLOBALS) == Some(expected_globals)
}

pub(crate) fn is_executor_context(lua_state: usize) -> bool { executor_context(lua_state) }

unsafe extern "sysv64" fn checkcaller(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_bool(lua_state, executor_context(lua_state))
}

unsafe extern "sysv64" fn isexecutorclosure(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let owned = CALLBACK_IMAGE.get().is_some_and(|image| {
        argument_closure(lua_state).is_some_and(|closure| {
            closure_origin(closure, guest::exec::is_executor_source_proto,
                |callback| callback_belongs_to_image(callback, image))
        })
    });
    push_bool(lua_state, owned)
}

fn closure_origin(closure: usize, owns_proto: impl FnOnce(usize) -> bool,
    owns_callback: impl FnOnce(usize) -> bool) -> bool {
    if read_u8(closure + 1) != Some(TAG_FUNCTION as u8) { return false; }
    match read_u8(closure + 3) {
        Some(0) => read_ptr(closure + CLOSURE_PROTO).filter(|&p| plausible_ptr(p)).is_some_and(owns_proto),
        Some(1) => {
            if crate::native::hook::is_console_hooked(closure) { return false; }
            read_ptr(closure + CLOSURE_C_CALLBACK).filter(|&p| plausible_ptr(p)).is_some_and(owns_callback)
        }
        _ => false,
    }
}

fn module_region(region: &elixir_win::types::MemoryBasicInformation) -> bool {
    region.region_type == 0x1000000 || region.region_type == 0x20000
}

fn executable_image(address: usize) -> Option<usize> {
    if !plausible_ptr(address) { return None; }
    let region = query_region(address)?;
    if region.state != 0x1000 || !module_region(&region)
        || region.protect & 0x100 != 0 || region.protect & 0xf0 == 0 {
        return None;
    }
    Some(region.allocation_base as usize).filter(|&p| plausible_ptr(p))
}

fn collect_executable_ranges(base: usize) -> Option<ExecutableImage> {
    let mut address = base;
    let mut ranges = Vec::new();
    while let Some(region) = query_region(address) {
        if region.allocation_base as usize != base { break; }
        let start = region.base_address as usize;
        let end = start.checked_add(region.region_size)?;
        if end <= address { return None; }
        if region.state == 0x1000 && module_region(&region)
            && region.protect & 0x100 == 0 && region.protect & 0xf0 != 0 {
            ranges.push(ExecutableRange { start, end });
        }
        address = end;
    }
    (!ranges.is_empty()).then_some(ExecutableImage { base, ranges: ranges.into_boxed_slice() })
}

fn callback_belongs_to_image(callback: usize, image: &ExecutableImage) -> bool {
    if !plausible_ptr(callback) { return false; }
    let next = image.ranges.partition_point(|range| range.start <= callback);
    next != 0 && callback < image.ranges[next - 1].end
}

pub(crate) fn callback_belongs_to_cached_image(callback: usize, expected_image: usize) -> bool {
    expected_image != 0 && CALLBACK_IMAGE.get().is_some_and(|image|
        image.base == expected_image && callback_belongs_to_image(callback, image))
}

                                                                          
                                                                               
pub(crate) fn prepare_callback_image() -> Result<usize, String> {
    pin_executor_module()?;
    if let Some(image) = CALLBACK_IMAGE.get() { return Ok(image.base); }
    let callback_image = executable_image(isexecutorclosure as *const () as usize)
        .ok_or("executor callback image is unavailable")?;
    let image = collect_executable_ranges(callback_image)
        .filter(|image| callback_belongs_to_image(isexecutorclosure as *const () as usize, image))
        .ok_or("executor executable ranges are unavailable")?;
    let _ = CALLBACK_IMAGE.set(image);
    if CALLBACK_IMAGE.get().is_none_or(|image| image.base != callback_image) {
        return Err("executor callback image changed during registration".into());
    }
    Ok(callback_image)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let globals = read_ptr(snapshot.lua_state + LS_GLOBALS)
        .filter(|&ptr| plausible_ptr(ptr))
        .ok_or("executor global table is unreadable")?;
    prepare_callback_image()?;
    EXECUTOR_GLOBALS.store(globals, Ordering::Release);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            ("checkcaller", checkcaller as unsafe extern "sysv64" fn(usize) -> i32),
            ("isexecutorclosure", isexecutorclosure as unsafe extern "sysv64" fn(usize) -> i32),
            ("checkclosure", isexecutorclosure as unsafe extern "sysv64" fn(usize) -> i32),
            ("isourclosure", isexecutorclosure as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            let name = CString::new(name).map_err(|error| error.to_string())?;
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok::<(), String>(())
    })?;
    crate::run_chunk(crate::runtime_wrapper_bytecode("origin.WRAPPER")?, "synx_origin_wrappers")?;
    Ok(())
}

            
           
                 

           
                                                          
                                
                                                
                                      
                                        
                                                                                          
                                                           
                                                                            
                                                                                            
                                                                                     
         
                       
                                                                                                    
                                                                                        
                                                                                 
                       
                                                                                
     

           
                                                 
                                                          
                                                                                       
                                                        
                                   
                                                                                  
                                                                                                              
                                                                                            
                                          
     

           
                                                                  
                                                          
                                                                            
                                                                                       
                                      
                                        
                       
                                                                 
                                                                
                                                                 
                                                                     
                                                                     
                                                                            
                                    
                                                                
                                                                    
                                                                     
     

           
                                                 
                                                                                                                                                                
                                                                                                    
                                                               
         
     

           
                                                                
                                                           
                                                                           
                                                                                     
                                                                              
     
 

/// Former `-- @wrapper origin.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local native_origin, raw_clone, wrap = isexecutorclosure, clonefunction, newcclosure
local clones = setmetatable({}, { __mode = "k" })
clonefunction = wrap(function(source)
    local result = raw_clone(source)
    if type(result) == "function" then clones[result] = true end
    return result
end)
isexecutorclosure = wrap(function(value)
    return type(value) == "function" and (clones[value] == true or native_origin(value))
end)
checkclosure, isourclosure = isexecutorclosure, isexecutorclosure"#;