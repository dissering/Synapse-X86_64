                                          
   
                                                                                
                                                                               
                                                                            
                                        
   
                                                                                
                                                                                
                                                              

use core::sync::atomic::{AtomicIsize, Ordering};

use elixir_win::guard;
use elixir_win::k32;
use elixir_win::types::{Handle, MemoryBasicInformation};

use crate::layout::{USER_MAX_ADDRESS, USER_MIN_ADDRESS};

static TARGET: AtomicIsize = AtomicIsize::new(-1);

                                                               
pub fn set_target(handle: isize) {
    TARGET.store(handle, Ordering::SeqCst);
}

pub fn target() -> isize {
    TARGET.load(Ordering::SeqCst)
}

fn remote() -> Option<Handle> {
    let value = target();
    if value == -1 {
        None
    } else {
        Some(value as Handle)
    }
}

#[inline]
pub fn plausible_ptr(value: usize) -> bool {
    (USER_MIN_ADDRESS..USER_MAX_ADDRESS).contains(&value)
}

pub fn read_raw(address: usize, out: &mut [u8]) -> bool {
    if !plausible_ptr(address) {
        return false;
    }
    match remote() {
        Some(process) => k32::read_memory_in(process, address, out),
        None => guard::read_local_memory(address, out),
    }
}

pub fn write_raw(address: usize, data: &[u8]) -> bool {
    if !plausible_ptr(address) {
        return false;
    }
    match remote() {
        Some(process) => k32::write_memory_in(process, address, data),
        None => guard::write_local_memory(address, data),
    }
}

pub fn region_readable(address: usize) -> bool {
    if !plausible_ptr(address) {
        return false;
    }
    match remote() {
        Some(process) => k32::region_readable_in(process, address),
        None => k32::region_readable(address),
    }
}

pub fn query_region(address: usize) -> Option<MemoryBasicInformation> {
    match remote() {
        Some(process) => k32::query_region_in(process, address),
        None => {
            let mut info = MemoryBasicInformation::zeroed();
            let written = unsafe {
                k32::VirtualQuery(
                    address as *const core::ffi::c_void,
                    &mut info,
                    core::mem::size_of::<MemoryBasicInformation>(),
                )
            };
            if written == 0 {
                None
            } else {
                Some(info)
            }
        }
    }
}

pub fn read_ptr(address: usize) -> Option<usize> {
    let mut bytes = [0u8; 8];
    if !read_raw(address, &mut bytes) {
        return None;
    }
    Some(u64::from_le_bytes(bytes) as usize)
}

pub fn read_ptr_or(address: usize, fallback: usize) -> usize {
    match read_ptr(address) {
        Some(value) if plausible_ptr(value) => value,
        _ => fallback,
    }
}

pub fn read_u8(address: usize) -> Option<u8> {
    let mut bytes = [0u8; 1];
    read_raw(address, &mut bytes).then_some(bytes[0])
}

pub fn read_u8_or(address: usize, fallback: u8) -> u8 {
    read_u8(address).unwrap_or(fallback)
}

pub fn read_u32(address: usize) -> Option<u32> {
    let mut bytes = [0u8; 4];
    read_raw(address, &mut bytes).then(|| u32::from_le_bytes(bytes))
}

pub fn read_u64(address: usize) -> Option<u64> {
    let mut bytes = [0u8; 8];
    read_raw(address, &mut bytes).then(|| u64::from_le_bytes(bytes))
}

pub fn read_xor_ptr(address: usize) -> Option<usize> {
    read_ptr(address).map(|value| value ^ address)
}

pub fn write_xor_ptr(address: usize, value: usize) -> bool {
    write_ptr(address, value ^ address)
}

pub fn read_i64(address: usize) -> Option<i64> {
    let mut bytes = [0u8; 8];
    read_raw(address, &mut bytes).then(|| i64::from_le_bytes(bytes))
}

pub fn read_i32(address: usize) -> Option<i32> {
    let mut bytes = [0u8; 4];
    read_raw(address, &mut bytes).then(|| i32::from_le_bytes(bytes))
}

pub fn read_f32(address: usize) -> Option<f32> {
    let mut bytes = [0u8; 4];
    read_raw(address, &mut bytes).then(|| f32::from_le_bytes(bytes))
}

pub fn read_f32_or(address: usize, fallback: f32) -> f32 {
    read_f32(address).unwrap_or(fallback)
}

                                          
pub fn read_window(address: usize, length: usize) -> Vec<u8> {
    let mut buffer = vec![0u8; length];
    if !read_raw(address, &mut buffer) {
        return Vec::new();
    }
    buffer
}

pub fn write_ptr(address: usize, value: usize) -> bool {
    write_raw(address, &value.to_le_bytes())
}

pub fn write_u8(address: usize, value: u8) -> bool {
    write_raw(address, &[value])
}

pub fn write_u32(address: usize, value: u32) -> bool {
    write_raw(address, &value.to_le_bytes())
}

pub fn write_u64(address: usize, value: u64) -> bool {
    write_raw(address, &value.to_le_bytes())
}

pub fn write_i32(address: usize, value: i32) -> bool {
    write_raw(address, &value.to_le_bytes())
}

pub fn write_f32(address: usize, value: f32) -> bool {
    write_raw(address, &value.to_le_bytes())
}
