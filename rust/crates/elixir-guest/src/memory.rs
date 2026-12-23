                                          
   
                                                                                
                                                                               
                                                                            
                                        
   
                                                                                
                                                                                
                                                              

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
        None => k32::query_region(address),
    }
}

#[inline]
fn read_bytes<const N: usize>(address: usize) -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    read_raw(address, &mut bytes).then_some(bytes)
}

pub fn read_ptr(address: usize) -> Option<usize> {
    read_u64(address).map(|value| value as usize)
}

pub fn read_ptr_or(address: usize, fallback: usize) -> usize {
    match read_ptr(address) {
        Some(value) if plausible_ptr(value) => value,
        _ => fallback,
    }
}

pub fn read_u8(address: usize) -> Option<u8> {
    read_bytes::<1>(address).map(|bytes| bytes[0])
}

pub fn read_u8_or(address: usize, fallback: u8) -> u8 {
    read_u8(address).unwrap_or(fallback)
}

pub fn read_u32(address: usize) -> Option<u32> {
    read_bytes::<4>(address).map(u32::from_le_bytes)
}

pub fn read_u64(address: usize) -> Option<u64> {
    read_bytes::<8>(address).map(u64::from_le_bytes)
}

pub fn read_xor_ptr(address: usize) -> Option<usize> {
    read_ptr(address).map(|value| value ^ address)
}

pub fn write_xor_ptr(address: usize, value: usize) -> bool {
    write_ptr(address, value ^ address)
}

pub fn read_i64(address: usize) -> Option<i64> {
    read_bytes::<8>(address).map(i64::from_le_bytes)
}

pub fn read_i32(address: usize) -> Option<i32> {
    read_bytes::<4>(address).map(i32::from_le_bytes)
}

pub fn read_f32(address: usize) -> Option<f32> {
    read_bytes::<4>(address).map(f32::from_le_bytes)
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
