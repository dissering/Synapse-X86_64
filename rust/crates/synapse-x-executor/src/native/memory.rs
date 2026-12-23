// Executor-owned `memory` namespace: typed reads and writes, pointer chains,
// AOB scanning, allocation, protection and pointer patching.
//
// Every address is checked against committed pages of the game module or of an
// allocation this namespace made. Ranges, hits, lengths and chains are capped
// here so a script cannot walk the whole address space or wedge the client.
// Failures return nil/false; none of these callbacks raise.

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use elixir_win::k32;
use elixir_win::types::{
    Lpcvoid, Lpvoid, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY,
};
use guest::layout::{INSTANCE_CLASS_DESCRIPTOR, LS_TOP, TAG_FUNCTION, TAG_NIL, TAG_NUMBER,
    TAG_STRING, TAG_USERDATA, TSTRING_DATA, TSTRING_LEN};
use guest::memory::{plausible_ptr, read_ptr, read_u32, read_u64, read_u8, write_ptr};
use guest::Guest;

use crate::native::support;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;
const MEM_IMAGE: u32 = 0x0100_0000;
const MEM_MAPPED: u32 = 0x0004_0000;
const MEM_PRIVATE: u32 = 0x0002_0000;

// One module (the game) plus whatever this namespace allocates is the whole
// writable world. Everything else is refused before a byte is touched.
const MAX_SCAN_RANGE: usize = 256 * 1024 * 1024;
const MAX_SCAN_HITS: usize = 4096;
const SCAN_CHUNK: usize = 64 * 1024;
const MAX_PATTERN_BYTES: usize = 256;
const MAX_READ_BYTES: usize = 1024 * 1024;
const MAX_WRITE_BYTES: usize = 1024 * 1024;
const MAX_STRING_BYTES: usize = 4096;
const MAX_ALLOC_BYTES: usize = 64 * 1024 * 1024;
const MAX_OFFSET_CHAIN: usize = 32;
const MAX_REGIONS: usize = 256;
const MAX_NEAR_PROBES: usize = 512;
const MAX_PATCH_TOKENS: usize = 1024;
const MAX_PATCH_BYTES: usize = 4096;
const MAX_HEX_BYTES: usize = 4096;
const MAX_HEXDUMP_BYTES: usize = 4096;
const MAX_ALIGNMENT: usize = 1 << 32;
const MAX_PROPERTY_NAME: usize = 512;
const MAX_CLASS_DEPTH: usize = 64;
const MAX_PROPERTIES: usize = 1024;
const MAX_ACCESSOR_CODE: usize = 256;
const MAX_PROPERTY_OFFSET: usize = 0x10_0000;
const NEAR_DISTANCE: usize = 0x7fff_0000;
const ALLOCATION_GRANULARITY: usize = 0x1_0000;

// 2.750 reflection layout. The class property vector is at +0x40 with a
// 64-bit count at +0x48; each element is an 8-byte descriptor pointer.
const CLASS_PROPERTY_VECTOR: usize = 0x40;
const CLASS_PROPERTY_COUNT: usize = 0x48;
const CLASS_BASE: usize = 0x1b8;
const DESCRIPTOR_NAME: usize = 0x8;
const DESCRIPTOR_TYPE_INFO: usize = 0x70;
const DESCRIPTOR_WRITE: usize = 0x80;
const DESCRIPTOR_ACCESSOR: usize = 0xb8;
const TYPE_INFO_NAME: usize = 0x8;
const TYPE_INFO_TAG: usize = 0x30;
const ACCESSOR_GETTER: usize = 0x8;
const ACCESSOR_GETTER_ADJUST: usize = 0x10;
const VTABLE_GETTER: usize = 0x20;
const VTABLE_SETTER: usize = 0x28;
const UDATA_INSTANCE: usize = 0x10;
const CFG_CALL_TARGET_VALID: usize = 0x1;

type GuestCallback = unsafe extern "sysv64" fn(usize) -> i32;
type PushCClosure = unsafe extern "sysv64" fn(usize, GuestCallback, *const c_char, i32, usize);

// ---------------------------------------------------------------------------
// Values

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { U8, U16, U32, U64, I8, I16, I32, I64, F32, F64 }

impl Kind {
    fn parse(text: &str) -> Option<Self> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "u8" | "byte" => Self::U8,
            "u16" | "word" => Self::U16,
            "u32" | "dword" | "uint" => Self::U32,
            "u64" | "qword" | "ptr" | "pointer" => Self::U64,
            "i8" => Self::I8,
            "i16" => Self::I16,
            "i32" | "int" => Self::I32,
            "i64" => Self::I64,
            "f32" | "float" => Self::F32,
            "f64" | "double" => Self::F64,
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 | Self::F32 => 4,
            Self::U64 | Self::I64 | Self::F64 => 8,
        }
    }

    // Fractions truncate, then the low bits of the two's complement value are
    // stored, so -1 written as u8 is 0xff and 0x1ff as u8 is 0xff.
    fn encode(self, value: f64) -> [u8; 8] {
        let mut out = [0u8; 8];
        match self {
            Self::F32 => out[..4].copy_from_slice(&(value as f32).to_le_bytes()),
            Self::F64 => out.copy_from_slice(&value.to_le_bytes()),
            _ => {
                let width = self.size() as u32 * 8;
                let mask = if width >= 64 { u128::from(u64::MAX) } else { (1u128 << width) - 1 };
                let bits = ((value.trunc() as i128) as u128 & mask) as u64;
                out[..self.size()].copy_from_slice(&bits.to_le_bytes()[..self.size()]);
            },
        }
        out
    }

    fn decode(self, bytes: &[u8]) -> f64 {
        let mut buffer = [0u8; 8];
        buffer[..self.size()].copy_from_slice(&bytes[..self.size()]);
        match self {
            Self::U8 => f64::from(buffer[0]),
            Self::U16 => f64::from(u16::from_le_bytes(buffer[..2].try_into().unwrap())),
            Self::U32 => f64::from(u32::from_le_bytes(buffer[..4].try_into().unwrap())),
            Self::U64 => u64::from_le_bytes(buffer) as f64,
            Self::I8 => f64::from(buffer[0] as i8),
            Self::I16 => f64::from(i16::from_le_bytes(buffer[..2].try_into().unwrap())),
            Self::I32 => f64::from(i32::from_le_bytes(buffer[..4].try_into().unwrap())),
            Self::I64 => i64::from_le_bytes(buffer) as f64,
            Self::F32 => f64::from(f32::from_le_bytes(buffer[..4].try_into().unwrap())),
            Self::F64 => f64::from_le_bytes(buffer),
        }
    }
}

// ---------------------------------------------------------------------------
// Regions and protection

#[derive(Clone, Copy, PartialEq, Eq)]
struct Region { base: usize, size: usize, protect: u32, state: u32, kind: u32 }

impl Region {
    fn end(self) -> usize { self.base.saturating_add(self.size) }
    fn committed(self) -> bool { self.state == MEM_COMMIT }
    fn guarded(self) -> bool { self.protect & (PAGE_GUARD | PAGE_NOACCESS) != 0 }
    fn readable(self) -> bool {
        if self.guarded() { return false; }
        matches!(self.protect & 0xff,
            PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READ
            | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY)
    }
    fn executable(self) -> bool {
        matches!(self.protect & 0xff,
            PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY)
    }
}

fn protection_text(protect: u32) -> String {
    let mut text = String::new();
    match protect & 0xff {
        PAGE_NOACCESS => text.push('n'),
        PAGE_READONLY => text.push('r'),
        PAGE_READWRITE => text.push_str("rw"),
        PAGE_WRITECOPY => text.push_str("rwc"),
        PAGE_EXECUTE => text.push('x'),
        PAGE_EXECUTE_READ => text.push_str("rx"),
        PAGE_EXECUTE_READWRITE => text.push_str("rwx"),
        PAGE_EXECUTE_WRITECOPY => text.push_str("rwxc"),
        other => return format!("0x{other:x}"),
    }
    if protect & PAGE_GUARD != 0 { text.push('g'); }
    text
}

fn parse_protection(text: &str) -> Option<u32> {
    let lower = text.trim().to_ascii_lowercase();
    let (body, guard) = match lower.strip_suffix('g') {
        Some(body) => (body, true),
        None => (lower.as_str(), false),
    };
    let base = match body {
        "n" => PAGE_NOACCESS,
        "r" => PAGE_READONLY,
        "rw" => PAGE_READWRITE,
        "rwc" => PAGE_WRITECOPY,
        "x" => PAGE_EXECUTE,
        "rx" => PAGE_EXECUTE_READ,
        "rwx" => PAGE_EXECUTE_READWRITE,
        "rwxc" => PAGE_EXECUTE_WRITECOPY,
        _ => return None,
    };
    Some(base | if guard { PAGE_GUARD } else { 0 })
}

fn state_text(state: u32) -> &'static str {
    match state {
        MEM_COMMIT => "commit",
        MEM_RESERVE => "reserve",
        0 => "free",
        _ => "other",
    }
}

fn type_text(kind: u32) -> &'static str {
    match kind {
        MEM_IMAGE => "image",
        MEM_MAPPED => "mapped",
        MEM_PRIVATE => "private",
        0 => "none",
        _ => "other",
    }
}

// ---------------------------------------------------------------------------
// Backend

// The real backend touches the current process; tests use a fake with the same
// contract so bounds checks, scanning and protection restore are exercised for
// real without a Roblox client.
trait Backend {
    fn module(&self) -> Option<(usize, usize)>;
    fn query(&self, address: usize) -> Option<Region>;
    fn read(&self, address: usize, out: &mut [u8]) -> bool;
    fn write(&self, address: usize, data: &[u8]) -> bool;
    fn alloc(&self, address: Option<usize>, size: usize, protect: u32) -> Option<usize>;
    fn free(&self, address: usize) -> bool;
    fn protect(&self, address: usize, size: usize, protect: u32) -> Option<u32>;
    fn flush(&self, address: usize, size: usize) -> bool;
    fn mark_cfg(&self, address: usize) -> bool;
    fn owns(&self, address: usize, size: usize) -> bool;
}

struct Windows;

static ALLOCATIONS: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();

fn allocations() -> &'static Mutex<HashMap<usize, usize>> {
    ALLOCATIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn main_module() -> Option<(usize, usize)> {
    let handle = unsafe { k32::GetModuleHandleW(std::ptr::null()) };
    if handle.is_null() { return None; }
    let base = handle as usize;
    Some((base, image_size(base)?))
}

// SizeOfImage from the PE optional header, so the module range covers every
// mapped section instead of just the header page VirtualQuery reports first.
fn image_size(base: usize) -> Option<usize> {
    let mut header = [0u8; 0x40];
    if !guest::memory::read_raw(base, &mut header) || &header[..2] != b"MZ" { return None; }
    let e_lfanew = u32::from_le_bytes(header[0x3c..0x40].try_into().ok()?) as usize;
    if e_lfanew == 0 || e_lfanew > 0x1000 { return None; }
    let mut signature = [0u8; 4];
    if !guest::memory::read_raw(base.checked_add(e_lfanew)?, &mut signature)
        || &signature != b"PE\0\0" { return None; }
    let mut optional = [0u8; 0x40];
    if !guest::memory::read_raw(base.checked_add(e_lfanew)?.checked_add(0x18)?, &mut optional) {
        return None;
    }
    let magic = u16::from_le_bytes(optional[..2].try_into().ok()?);
    if magic != 0x20b && magic != 0x10b { return None; }
    let size = u32::from_le_bytes(optional[0x38..0x3c].try_into().ok()?) as usize;
    (size > 0).then_some(size)
}

impl Backend for Windows {
    fn module(&self) -> Option<(usize, usize)> { main_module() }

    fn query(&self, address: usize) -> Option<Region> {
        let info = k32::query_region(address)?;
        Some(Region {
            base: info.base_address as usize,
            size: info.region_size,
            protect: info.protect,
            state: info.state,
            kind: info.region_type,
        })
    }

    fn read(&self, address: usize, out: &mut [u8]) -> bool {
        guest::memory::read_raw(address, out)
    }

    fn write(&self, address: usize, data: &[u8]) -> bool {
        guest::memory::write_raw(address, data)
    }

    fn alloc(&self, address: Option<usize>, size: usize, protect: u32) -> Option<usize> {
        let requested = address.map_or(std::ptr::null_mut(), |address| address as Lpvoid);
        let raw = unsafe {
            k32::VirtualAlloc(requested, size, MEM_COMMIT | MEM_RESERVE, protect)
        };
        if raw.is_null() { return None; }
        let base = raw as usize;
        allocations().lock().unwrap_or_else(|poison| poison.into_inner()).insert(base, size);
        Some(base)
    }

    fn free(&self, address: usize) -> bool {
        let size = match allocations().lock().unwrap_or_else(|poison| poison.into_inner())
            .remove(&address) {
            Some(size) => size,
            None => return false,
        };
        let released = unsafe { k32::VirtualFree(address as Lpvoid, 0, MEM_RELEASE) };
        if released == 0 {
            allocations().lock().unwrap_or_else(|poison| poison.into_inner())
                .insert(address, size);
            return false;
        }
        true
    }

    fn protect(&self, address: usize, size: usize, protect: u32) -> Option<u32> {
        let mut previous = 0u32;
        let changed = unsafe {
            k32::VirtualProtect(address as Lpvoid, size, protect, &mut previous)
        };
        (changed != 0).then_some(previous)
    }

    fn flush(&self, address: usize, size: usize) -> bool {
        unsafe {
            k32::FlushInstructionCache(k32::pseudo_handle(), address as Lpcvoid, size) != 0
        }
    }

    fn mark_cfg(&self, address: usize) -> bool { mark_cfg_target(address) }

    fn owns(&self, address: usize, size: usize) -> bool {
        let Some(end) = address.checked_add(size) else { return false };
        allocations().lock().unwrap_or_else(|poison| poison.into_inner())
            .iter().any(|(&base, &length)| address >= base && end <= base.saturating_add(length))
    }
}

#[repr(C)]
struct CfgCallTargetInfo { offset: usize, flags: usize }

// Control Flow Guard keeps a bitmap of valid indirect call targets. The OS
// owns the bitmap, so ask it to mark this one instead of poking it directly.
fn mark_cfg_target(address: usize) -> bool {
    let Some(region) = k32::query_region(address) else { return false };
    if region.state != MEM_COMMIT { return false; }
    let base = region.base_address as usize;
    let Some(offset) = address.checked_sub(base) else { return false };
    if offset >= region.region_size { return false; }
    let module = k32::module_base("kernelbase.dll");
    if module.is_null() { return false; }
    let procedure = k32::proc_address(module, "SetProcessValidCallTargets");
    if procedure.is_null() { return false; }
    type SetValidCallTargets = unsafe extern "system" fn(
        elixir_win::types::Handle, Lpvoid, usize, u32, *mut CfgCallTargetInfo) -> i32;
    let set: SetValidCallTargets = unsafe { std::mem::transmute(procedure) };
    let mut info = CfgCallTargetInfo { offset, flags: CFG_CALL_TARGET_VALID };
    unsafe {
        set(k32::pseudo_handle(), base as Lpvoid, region.region_size, 1, &mut info) != 0
    }
}

// ---------------------------------------------------------------------------
// Checked access

fn managed_region(backend: &dyn Backend, address: usize, size: usize,
    require_read: bool) -> Option<Region> {
    if size == 0 { return None; }
    let end = address.checked_add(size)?;
    let region = backend.query(address)?;
    if !region.committed() || region.guarded() { return None; }
    if region.base > address || end > region.end() { return None; }
    if require_read && !region.readable() { return None; }
    if backend.owns(address, size) { return Some(region); }
    let (base, module_size) = backend.module()?;
    let module_end = base.checked_add(module_size)?;
    if address < base || end > module_end || region.base < base || region.end() > module_end {
        return None;
    }
    Some(region)
}

fn read_bytes(backend: &dyn Backend, address: usize, out: &mut [u8]) -> bool {
    if out.is_empty() { return managed_region(backend, address, 1, true).is_some(); }
    managed_region(backend, address, out.len(), true).is_some() && backend.read(address, out)
}

fn write_bytes(backend: &dyn Backend, address: usize, data: &[u8]) -> bool {
    if data.is_empty() { return managed_region(backend, address, 1, true).is_some(); }
    let Some(region) = managed_region(backend, address, data.len(), true) else { return false };
    // Code pages are RX, data pages may be R; raise to writable for the copy and
    // put the exact previous protection back on every path.
    let temporary = if region.executable() { PAGE_EXECUTE_READWRITE } else { PAGE_READWRITE };
    let Some(previous) = backend.protect(address, data.len(), temporary) else { return false };
    let written = backend.write(address, data);
    let restored = backend.protect(address, data.len(), previous).is_some();
    written && restored
}

fn read_value(backend: &dyn Backend, address: usize, kind: Kind) -> Option<f64> {
    let mut bytes = [0u8; 8];
    let size = kind.size();
    read_bytes(backend, address, &mut bytes[..size]).then(|| kind.decode(&bytes[..size]))
}

fn write_value(backend: &dyn Backend, address: usize, kind: Kind, value: f64) -> bool {
    let bytes = kind.encode(value);
    write_bytes(backend, address, &bytes[..kind.size()])
}

fn read_boolean(backend: &dyn Backend, address: usize) -> Option<bool> {
    read_value(backend, address, Kind::U8).map(|value| value != 0.0)
}

fn read_float(backend: &dyn Backend, address: usize) -> Option<f32> {
    read_value(backend, address, Kind::F32).map(|value| value as f32)
}

fn read_vector2(backend: &dyn Backend, address: usize) -> Option<(f32, f32)> {
    let mut bytes = [0u8; 8];
    read_bytes(backend, address, &mut bytes).then(|| (
        f32::from_le_bytes(bytes[..4].try_into().unwrap()),
        f32::from_le_bytes(bytes[4..].try_into().unwrap()),
    ))
}

fn read_vector3(backend: &dyn Backend, address: usize) -> Option<(f32, f32, f32)> {
    let mut bytes = [0u8; 12];
    read_bytes(backend, address, &mut bytes).then(|| (
        f32::from_le_bytes(bytes[..4].try_into().unwrap()),
        f32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        f32::from_le_bytes(bytes[8..].try_into().unwrap()),
    ))
}

fn deref_pointer(backend: &dyn Backend, address: usize) -> Option<usize> {
    let mut bytes = [0u8; 8];
    read_bytes(backend, address, &mut bytes).then(|| usize::from_le_bytes(bytes))
}

fn resolve_chain(backend: &dyn Backend, base: usize, offsets: &[usize]) -> Option<usize> {
    if offsets.len() > MAX_OFFSET_CHAIN { return None; }
    let mut pointer = base;
    managed_region(backend, pointer, 1, true)?;
    for offset in offsets {
        let address = pointer.checked_add(*offset)?;
        pointer = deref_pointer(backend, address)?;
        if pointer == 0 { return None; }
    }
    Some(pointer)
}

fn read_string(backend: &dyn Backend, address: usize, length: Option<usize>)
    -> Option<Vec<u8>> {
    if let Some(length) = length {
        if length > MAX_READ_BYTES { return None; }
        let mut out = vec![0u8; length];
        if !read_bytes(backend, address, &mut out) { return None; }
        return Some(out);
    }
    let region = managed_region(backend, address, 1, true)?;
    let limit = region.end().checked_sub(address)?.min(MAX_STRING_BYTES);
    let mut out = Vec::new();
    let mut offset = 0;
    while offset < limit {
        let take = (limit - offset).min(256);
        let mut chunk = [0u8; 256];
        if !backend.read(address + offset, &mut chunk[..take]) { return None; }
        if let Some(nul) = chunk[..take].iter().position(|&byte| byte == 0) {
            out.extend_from_slice(&chunk[..nul]);
            return Some(out);
        }
        out.extend_from_slice(&chunk[..take]);
        offset += take;
    }
    Some(out)
}

fn write_string(backend: &dyn Backend, address: usize, text: &[u8]) -> bool {
    if text.len() > MAX_WRITE_BYTES { return false; }
    write_bytes(backend, address, text)
}

// ---------------------------------------------------------------------------
// Scanning

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PatternByte { Exact(u8), Any }

fn parse_pattern(text: &str) -> Option<Vec<PatternByte>> {
    let mut pattern = Vec::new();
    for token in text.split_whitespace() {
        if pattern.len() >= MAX_PATTERN_BYTES { return None; }
        if token == "?" || token == "??" {
            pattern.push(PatternByte::Any);
            continue;
        }
        if token.len() != 2 { return None; }
        pattern.push(PatternByte::Exact(u8::from_str_radix(token, 16).ok()?));
    }
    (!pattern.is_empty()).then_some(pattern)
}

fn literal_pattern(bytes: &[u8]) -> Option<Vec<PatternByte>> {
    if bytes.is_empty() || bytes.len() > MAX_PATTERN_BYTES { return None; }
    Some(bytes.iter().map(|&byte| PatternByte::Exact(byte)).collect())
}

fn pattern_matches(haystack: &[u8], pattern: &[PatternByte]) -> bool {
    haystack.len() >= pattern.len() && pattern.iter().zip(haystack).all(|(expected, &byte)| {
        match expected {
            PatternByte::Exact(value) => *value == byte,
            PatternByte::Any => true,
        }
    })
}

fn scan_segments(backend: &dyn Backend, start: Option<usize>, size: Option<usize>)
    -> Option<Vec<Region>> {
    match (start, size) {
        (None, None) => {
            let (base, module_size) = backend.module()?;
            let end = base.checked_add(module_size)?;
            let mut segments = Vec::new();
            let mut address = base;
            while address < end && segments.len() < MAX_REGIONS {
                let region = backend.query(address)?;
                let next = region.end();
                if next <= address { return None; }
                if region.committed() && region.readable()
                    && region.base >= base && next <= end {
                    segments.push(region);
                }
                address = next;
            }
            Some(segments)
        },
        (Some(start), Some(size)) => {
            if size == 0 || size > MAX_SCAN_RANGE { return None; }
            let region = managed_region(backend, start, size, true)?;
            Some(vec![Region { base: start, size, ..region }])
        },
        _ => None,
    }
}

fn scan(backend: &dyn Backend, pattern: &[PatternByte], start: Option<usize>,
    size: Option<usize>, limit: usize) -> Option<Vec<usize>> {
    if pattern.is_empty() || pattern.len() > MAX_PATTERN_BYTES { return None; }
    let limit = limit.clamp(1, MAX_SCAN_HITS);
    let segments = scan_segments(backend, start, size)?;
    let mut hits = Vec::new();
    for segment in segments {
        scan_segment(backend, segment, pattern, limit, &mut hits);
        if hits.len() >= limit { break; }
    }
    Some(hits)
}

fn scan_segment(backend: &dyn Backend, segment: Region, pattern: &[PatternByte],
    limit: usize, hits: &mut Vec<usize>) {
    let mut buffer = vec![0u8; SCAN_CHUNK + MAX_PATTERN_BYTES];
    let mut carry = 0usize;
    let mut address = segment.base;
    while address < segment.end() {
        let take = (segment.end() - address).min(SCAN_CHUNK);
        if !backend.read(address, &mut buffer[carry..carry + take]) { return; }
        let total = carry + take;
        if total >= pattern.len() {
            for index in 0..=total - pattern.len() {
                if pattern_matches(&buffer[index..index + pattern.len()], pattern) {
                    hits.push(address - carry + index);
                    if hits.len() >= limit { return; }
                }
            }
        }
        // Keep the tail so a match spanning two chunks is still seen once.
        let keep = (pattern.len() - 1).min(total);
        buffer.copy_within(total - keep..total, 0);
        carry = keep;
        address += take;
    }
}

fn module_regions(backend: &dyn Backend) -> Vec<Region> {
    let Some((base, module_size)) = backend.module() else { return Vec::new() };
    let Some(end) = base.checked_add(module_size) else { return Vec::new() };
    let mut regions = Vec::new();
    let mut address = base;
    while address < end && regions.len() < MAX_REGIONS {
        let Some(region) = backend.query(address) else { break };
        let next = region.end();
        if next <= address { break; }
        if region.committed() {
            let clipped_base = region.base.max(base);
            let clipped_end = next.min(end);
            if clipped_end > clipped_base {
                regions.push(Region { base: clipped_base, size: clipped_end - clipped_base,
                    ..region });
            }
        }
        address = next;
    }
    regions
}

// ---------------------------------------------------------------------------
// Allocation, protection, patching

fn allocate(backend: &dyn Backend, size: usize, protect: u32) -> Option<usize> {
    if size == 0 || size > MAX_ALLOC_BYTES { return None; }
    backend.alloc(None, size, protect)
}

fn alloc_near(backend: &dyn Backend, address: usize, size: usize, protect: u32)
    -> Option<usize> {
    if size == 0 || size > MAX_ALLOC_BYTES { return None; }
    managed_region(backend, address, 1, false)?;
    let low = address.saturating_sub(NEAR_DISTANCE).max(ALLOCATION_GRANULARITY);
    let high = address.checked_add(NEAR_DISTANCE)?;
    // Upward: hop whole regions instead of every 64 KiB page.
    let mut probe = align_down(address, ALLOCATION_GRANULARITY);
    for _ in 0..MAX_NEAR_PROBES {
        if probe > high { break; }
        let Some(region) = backend.query(probe) else { break };
        let next = region.end();
        if next <= probe { break; }
        let candidate = probe.max(region.base);
        if region.state == 0 && probe >= low
            && candidate.checked_add(size).is_some_and(|end| end <= next) {
            if let Some(found) = try_near(backend, candidate, size, protect, address) {
                return Some(found);
            }
        }
        probe = next;
    }
    // Downward: the gap below the anchor may be smaller than the one above.
    let mut probe = align_down(address, ALLOCATION_GRANULARITY);
    for _ in 0..MAX_NEAR_PROBES {
        if probe <= low { break; }
        let Some(region) = backend.query(probe - 1) else { break };
        let base = region.base;
        if base >= probe { break; }
        if region.state == 0 && region.size >= size {
            let candidate = align_down(probe.saturating_sub(size), ALLOCATION_GRANULARITY)
                .max(base);
            if candidate >= low
                && candidate.checked_add(size).is_some_and(|end| end <= region.end()) {
                if let Some(found) = try_near(backend, candidate, size, protect, address) {
                    return Some(found);
                }
            }
        }
        probe = base;
    }
    None
}

fn try_near(backend: &dyn Backend, candidate: usize, size: usize, protect: u32,
    center: usize) -> Option<usize> {
    if candidate.abs_diff(center) > NEAR_DISTANCE { return None; }
    let found = backend.alloc(Some(candidate), size, protect)?;
    if found.abs_diff(center) > NEAR_DISTANCE {
        backend.free(found);
        return None;
    }
    Some(found)
}

fn release(backend: &dyn Backend, address: usize) -> bool {
    backend.free(address)
}

fn change_protection(backend: &dyn Backend, address: usize, size: usize, protect: u32)
    -> Option<u32> {
    if size == 0 { return None; }
    managed_region(backend, address, size, false)?;
    backend.protect(address, size, protect)
}

fn current_protection(backend: &dyn Backend, address: usize) -> Option<u32> {
    managed_region(backend, address, 1, false).map(|region| region.protect)
}

fn query_region_info(backend: &dyn Backend, address: usize) -> Option<Region> {
    managed_region(backend, address, 1, false)
}

fn address_valid(backend: &dyn Backend, address: usize) -> bool {
    managed_region(backend, address, 1, false).is_some()
}

fn flush_range(backend: &dyn Backend, address: usize, size: usize) -> bool {
    if size == 0 || size > MAX_SCAN_RANGE { return false; }
    if managed_region(backend, address, size, false).is_none() { return false; }
    backend.flush(address, size)
}

fn patch_bytes(backend: &dyn Backend, address: usize, data: &[u8]) -> bool {
    if data.is_empty() || data.len() > MAX_PATCH_BYTES { return false; }
    write_bytes(backend, address, data)
}

fn nop_bytes(backend: &dyn Backend, address: usize, count: usize) -> bool {
    if count == 0 || count > MAX_WRITE_BYTES { return false; }
    let fill = vec![0x90u8; count];
    write_bytes(backend, address, &fill)
}

fn mark_cfg(backend: &dyn Backend, address: usize) -> bool {
    managed_region(backend, address, 1, false).is_some() && backend.mark_cfg(address)
}

fn align_value(address: usize, alignment: usize) -> Option<usize> {
    if alignment == 0 || alignment > MAX_ALIGNMENT || !alignment.is_power_of_two() {
        return None;
    }
    Some(address & !(alignment - 1))
}

fn bytes_from_values(values: &[f64]) -> Option<Vec<u8>> {
    if values.is_empty() || values.len() > MAX_PATCH_BYTES { return None; }
    values.iter().map(|&value| {
        if !value.is_finite() || value.fract() != 0.0 || !(0.0..=255.0).contains(&value) {
            return None;
        }
        Some(value as u8)
    }).collect()
}

fn to_hex(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_HEX_BYTES { return None; }
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes { text.push_str(&format!("{byte:02x}")); }
    Some(text)
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let mut digits = Vec::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii_whitespace() { continue; }
        if !character.is_ascii_hexdigit() { return None; }
        digits.push(character);
    }
    if digits.len() % 2 != 0 || digits.len() / 2 > MAX_HEX_BYTES { return None; }
    let mut bytes = Vec::with_capacity(digits.len() / 2);
    for pair in digits.chunks(2) {
        let text: String = pair.iter().collect();
        bytes.push(u8::from_str_radix(&text, 16).ok()?);
    }
    Some(bytes)
}

fn hexdump_text(bytes: &[u8], base: usize) -> String {
    let mut lines = Vec::new();
    for (line, chunk) in bytes.chunks(16).enumerate() {
        let address = base.saturating_add(line * 16);
        let mut text = format!("{address:08x}  ");
        for column in 0..16 {
            match chunk.get(column) {
                Some(byte) => text.push_str(&format!("{byte:02x} ")),
                None => text.push_str("   "),
            }
            if column == 7 { text.push(' '); }
        }
        text.push_str(" |");
        for &byte in chunk {
            text.push(if (0x20..=0x7e).contains(&byte) { byte as char } else { '.' });
        }
        text.push('|');
        lines.push(text);
    }
    lines.join("\n")
}

fn parse_pattern_count(text: &str) -> Option<usize> {
    parse_pattern(text).map(|pattern| pattern.len())
}

#[derive(Clone, Copy)]
struct Patch { slot: usize, original: usize }

fn apply_patch(backend: &dyn Backend, slot: usize, replacement: usize) -> Option<Patch> {
    if slot % std::mem::align_of::<usize>() != 0 { return None; }
    let original = deref_pointer(backend, slot)?;
    if !write_bytes(backend, slot, &replacement.to_le_bytes()) { return None; }
    Some(Patch { slot, original })
}

fn undo_patch(backend: &dyn Backend, patch: Patch) -> bool {
    write_bytes(backend, patch.slot, &patch.original.to_le_bytes())
}

// ---------------------------------------------------------------------------
// Instances

#[derive(Clone)]
struct PropertyLayout {
    address: usize,
    offset: usize,
    size: usize,
    type_name: String,
    writable: bool,
}

fn type_size(kind: u32) -> Option<usize> {
    Some(match kind {
        1 => 1,          // bool
        2 | 4 | 33 => 4, // int, float, enum
        5 => 8,          // double
        6 | 30 => 24,    // string, BinaryString
        12 | 17 => 12,   // Vector3, Color3
        13 => 8,         // Vector2
        16 => 48,        // CFrame
        18 => 4,         // Color3uint8
        27 => 28,        // PhysicalProperties
        51 | 63 => 8,    // Instance, SharedString
        _ => return None,
    })
}

fn fallback_type_name(kind: u32) -> Option<&'static str> {
    Some(match kind {
        1 => "bool",
        2 => "int",
        4 => "float",
        5 => "double",
        6 => "string",
        12 => "Vector3",
        13 => "Vector2",
        16 => "CFrame",
        17 => "Color3",
        18 => "Color3uint8",
        27 => "PhysicalProperties",
        30 => "BinaryString",
        33 => "Enum",
        51 => "Instance",
        63 => "SharedString",
        _ => return None,
    })
}

// The getter thunk adjusts the instance pointer by a per-property base before
// jumping to the typed getter, e.g. `lea rdi, [rsi + 0xa0]`.
fn decode_thunk_base(code: &[u8]) -> Option<usize> {
    let mut index = 0;
    while index + 2 < code.len() {
        if code[index] & 0xf8 == 0x48 && code[index + 1] == 0x8d {
            let modrm = code[index + 2];
            let base = match modrm & 0xc7 {
                0x86 => code.get(index + 3..index + 7)
                    .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()) as usize),
                0x82 => code.get(index + 3..index + 7)
                    .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()) as usize),
                0x46 => code.get(index + 3).map(|&byte| byte as usize),
                0x42 => code.get(index + 3).map(|&byte| byte as usize),
                _ => None,
            };
            if let Some(base) = base {
                if base < MAX_PROPERTY_OFFSET { return Some(base); }
            }
        }
        index += 1;
    }
    None
}

fn opcode_before(code: &[u8], index: usize) -> bool {
    let mut cursor = index;
    for _ in 0..4 {
        if cursor == 0 { return false; }
        cursor -= 1;
        let byte = code[cursor];
        if matches!(byte, 0x48..=0x4f | 0x66 | 0xf2 | 0xf3 | 0x0f) { continue; }
        return matches!(byte,
            0x8b | 0x8a | 0x89 | 0x88 | 0x8d | 0x10 | 0x11 | 0x28 | 0x29 | 0x6f
            | 0x7f | 0x38 | 0x39 | 0x3b | 0x3a | 0xb6 | 0xb7 | 0xbe | 0xbf);
    }
    false
}

// Looks for the first memory operand based on rdi in the typed getter, which
// is where the direct field displacement lives (`movss xmm0, [rdi + 0x4c]`).
fn decode_field_displacement(code: &[u8]) -> Option<usize> {
    let mut index = 0;
    while index < code.len() {
        let modrm = code[index];
        let mode = modrm >> 6;
        if modrm & 7 == 7 && (mode == 1 || mode == 2) && opcode_before(code, index) {
            let displacement = if mode == 1 {
                code.get(index + 1).map(|&byte| byte as usize)
            } else {
                code.get(index + 1..index + 5)
                    .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
            };
            if let Some(displacement) = displacement {
                if displacement < MAX_PROPERTY_OFFSET { return Some(displacement); }
            }
        }
        index += 1;
    }
    None
}

fn find_property_descriptor(guest: &Guest, instance: usize, name: &str) -> Option<usize> {
    if name.is_empty() || name.len() > MAX_PROPERTY_NAME { return None; }
    if !guest.is_instance(instance) { return None; }
    let mut class = read_ptr(instance + INSTANCE_CLASS_DESCRIPTOR)?;
    for _ in 0..MAX_CLASS_DEPTH {
        if class == 0 || !plausible_ptr(class) { break; }
        let count = read_u64(class + CLASS_PROPERTY_COUNT)? as usize;
        if count > MAX_PROPERTIES { return None; }
        if count > 0 {
            let entries = read_ptr(class + CLASS_PROPERTY_VECTOR)?;
            if !plausible_ptr(entries) { return None; }
            for index in 0..count {
                let entry = entries.checked_add(index.checked_mul(8)?)?;
                let Some(descriptor) = read_ptr(entry).filter(|&value| plausible_ptr(value))
                    else { continue; };
                let Some(name_object) = read_ptr(descriptor + DESCRIPTOR_NAME) else { continue; };
                let mut actual = String::new();
                if guest.read_std_string(name_object, &mut actual) && actual == name {
                    return Some(descriptor);
                }
            }
        }
        class = match read_ptr(class + CLASS_BASE) {
            Some(base) if base != 0 => base,
            _ => break,
        };
    }
    None
}

fn property_layout(instance: usize, name: &str) -> Option<PropertyLayout> {
    let guest = Guest::new();
    let descriptor = find_property_descriptor(&guest, instance, name)?;
    let type_info = read_ptr(descriptor + DESCRIPTOR_TYPE_INFO)
        .filter(|&value| plausible_ptr(value))?;
    let kind = read_u32(type_info + TYPE_INFO_TAG)?;
    let size = type_size(kind)?;
    let mut type_name = String::new();
    if let Some(name_object) = read_ptr(type_info + TYPE_INFO_NAME) {
        let _ = guest.read_std_string(name_object, &mut type_name);
    }
    if type_name.is_empty() {
        type_name = fallback_type_name(kind)?.to_string();
    }
    if type_name.len() > 128 { return None; }
    let accessor = read_ptr(descriptor + DESCRIPTOR_ACCESSOR)
        .filter(|&value| plausible_ptr(value))?;
    let vtable = read_ptr(accessor).filter(|&value| plausible_ptr(value))?;
    let thunk = read_ptr(vtable + VTABLE_GETTER).filter(|&value| plausible_ptr(value))?;
    let target = read_ptr(accessor + ACCESSOR_GETTER)
        .filter(|&value| plausible_ptr(value) && value & 1 == 0)?;
    let image = support::image();
    let image_end = image.checked_add(0x8000000)?;
    if image == 0 || !(image..image_end).contains(&thunk)
        || !(image..image_end).contains(&target) {
        return None;
    }
    let adjustment = read_ptr(accessor + ACCESSOR_GETTER_ADJUST).unwrap_or(0);
    if adjustment >= MAX_PROPERTY_OFFSET { return None; }
    let mut thunk_code = [0u8; 64];
    if !guest::memory::read_raw(thunk, &mut thunk_code) { return None; }
    let base = decode_thunk_base(&thunk_code)?;
    let mut target_code = [0u8; MAX_ACCESSOR_CODE];
    if !guest::memory::read_raw(target, &mut target_code) { return None; }
    let inner = decode_field_displacement(&target_code)?;
    let offset = base.checked_add(adjustment)?.checked_add(inner)?;
    if offset >= MAX_PROPERTY_OFFSET { return None; }
    let address = instance.checked_add(offset)?;
    let setter = read_ptr(vtable + VTABLE_SETTER).unwrap_or(0);
    let writable = setter != 0
        || read_ptr(descriptor + DESCRIPTOR_WRITE).is_some_and(|value| value != 0);
    Some(PropertyLayout { address, offset, size, type_name, writable })
}

fn class_of(address: usize) -> Option<String> {
    let guest = Guest::new();
    if !guest.is_instance(address) { return None; }
    let mut class = String::new();
    if !guest.class_name(address, &mut class) || class.is_empty() || class.len() > 128 {
        return None;
    }
    Some(class)
}

fn parent_of(address: usize) -> Option<usize> {
    let guest = Guest::new();
    if !guest.is_instance(address) { return None; }
    let parent = guest.parent(address);
    (parent != 0 && plausible_ptr(parent)).then_some(parent)
}

// ---------------------------------------------------------------------------
// Lua surface

fn align_down(value: usize, alignment: usize) -> usize {
    value & !(alignment - 1)
}

fn number_to_address(value: f64) -> Option<usize> {
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 { return None; }
    if value >= usize::MAX as f64 { return None; }
    Some(value as usize)
}

fn number_arg(lua_state: usize, index: usize) -> Option<f64> {
    let cell = support::argument_cell(lua_state, index)?;
    if support::cell_tag(&cell) != TAG_NUMBER { return None; }
    Some(f64::from_bits(support::cell_address(&cell) as u64))
}

fn optional_number_arg(lua_state: usize, index: usize) -> Option<Option<f64>> {
    match support::argument_cell(lua_state, index) {
        None => Some(None),
        Some(cell) if support::cell_tag(&cell) == TAG_NIL => Some(None),
        Some(_) => number_arg(lua_state, index).map(Some),
    }
}

fn address_arg(lua_state: usize, index: usize) -> Option<usize> {
    number_to_address(number_arg(lua_state, index)?)
}

fn optional_address_arg(lua_state: usize, index: usize) -> Option<Option<usize>> {
    match optional_number_arg(lua_state, index)? {
        Some(value) => number_to_address(value).map(Some),
        None => Some(None),
    }
}

// Scans take the legacy (start, size) pair or an explicit (start, size, end)
// where a fourth argument turns the third one into the exclusive end.
fn scan_range_args(lua_state: usize, index: usize) -> Option<(Option<usize>, Option<usize>)> {
    range_pair(optional_address_arg(lua_state, index)?,
        optional_address_arg(lua_state, index + 1)?,
        optional_address_arg(lua_state, index + 2)?)
}

fn range_pair(start: Option<usize>, size: Option<usize>, end: Option<usize>)
    -> Option<(Option<usize>, Option<usize>)> {
    match end {
        Some(end) => {
            let start = start?;
            if end <= start { return None; }
            Some((Some(start), Some(end - start)))
        },
        None => Some((start, size)),
    }
}

fn string_bytes_arg(lua_state: usize, index: usize, limit: usize) -> Option<Vec<u8>> {
    let cell = support::argument_cell(lua_state, index)?;
    if support::cell_tag(&cell) != TAG_STRING { return None; }
    let string = support::cell_address(&cell);
    if !plausible_ptr(string) { return None; }
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > limit { return None; }
    if length == 0 { return Some(Vec::new()); }
    let mut out = vec![0u8; length];
    guest::memory::read_raw(string + TSTRING_DATA, &mut out).then_some(out)
}

fn text_arg(lua_state: usize, index: usize, limit: usize) -> Option<String> {
    String::from_utf8(string_bytes_arg(lua_state, index, limit)?).ok()
}

fn kind_arg(lua_state: usize, index: usize) -> Option<Kind> {
    Kind::parse(&text_arg(lua_state, index, 16)?)
}

fn protection_arg(lua_state: usize, index: usize) -> Option<u32> {
    parse_protection(&text_arg(lua_state, index, 8)?)
}

fn offsets_arg(lua_state: usize, index: usize) -> Option<Vec<usize>> {
    let cell = support::argument_cell(lua_state, index)?;
    if support::cell_tag(&cell) != guest::layout::TAG_TABLE { return None; }
    let table = support::cell_address(&cell);
    if !support::is_table_object(table) { return None; }
    let count = read_u32(table + support::TABLE_ARRAY_COUNT_OFFSET)? as usize;
    if count > MAX_OFFSET_CHAIN { return None; }
    let mut offsets = Vec::with_capacity(count);
    for position in 1..=count {
        let (bits, tag) = support::lookup_number_field(table, position)?;
        if tag & support::TAG_MASK != TAG_NUMBER { return None; }
        offsets.push(number_to_address(f64::from_bits(bits as u64))?);
    }
    Some(offsets)
}

fn byte_table_arg(lua_state: usize, index: usize) -> Option<Vec<u8>> {
    let cell = support::argument_cell(lua_state, index)?;
    if support::cell_tag(&cell) != guest::layout::TAG_TABLE { return None; }
    let table = support::cell_address(&cell);
    if !support::is_table_object(table) { return None; }
    let count = read_u32(table + support::TABLE_ARRAY_COUNT_OFFSET)? as usize;
    if count == 0 || count > MAX_PATCH_BYTES { return None; }
    let mut values = Vec::with_capacity(count);
    for position in 1..=count {
        let (bits, tag) = support::lookup_number_field(table, position)?;
        if tag & support::TAG_MASK != TAG_NUMBER { return None; }
        values.push(f64::from_bits(bits as u64));
    }
    bytes_from_values(&values)
}

fn instance_arg(lua_state: usize, index: usize) -> Option<usize> {
    let cell = support::argument_cell(lua_state, index)?;
    if support::cell_tag(&cell) != TAG_USERDATA { return None; }
    let userdata = support::cell_address(&cell);
    if !plausible_ptr(userdata) || read_u8(userdata + 1)? != TAG_USERDATA as u8 {
        return None;
    }
    read_ptr(userdata + UDATA_INSTANCE).filter(|&value| plausible_ptr(value))
}

fn length_arg(lua_state: usize, index: usize, max: usize) -> Option<Option<usize>> {
    match optional_number_arg(lua_state, index)? {
        Some(value) if value.is_finite() && value >= 0.0 && value.fract() == 0.0
            && value <= max as f64 => Some(Some(value as usize)),
        Some(_) => None,
        None => Some(None),
    }
}

struct FsRestore(usize);

impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { std::arch::asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}

impl Drop for FsRestore {
    fn drop(&mut self) {
        unsafe { std::arch::asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

fn set_field_at(lua_state: usize, index: i32, name: &CStr) -> bool {
    let image = support::image();
    if image == 0 { return false; }
    let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
        unsafe { std::mem::transmute(image + SET_FIELD_RVA) };
    guest::exec::with_guest_fs(|| unsafe { set(lua_state, index, name.as_ptr()); });
    true
}

fn set_number_field(lua_state: usize, name: &CStr, value: f64) -> bool {
    support::push_number(lua_state, value) == 1 && set_field_at(lua_state, -2, name)
}

fn set_string_field(lua_state: usize, name: &CStr, text: &str) -> bool {
    crate::native::fs::push_bytes(lua_state, text.as_bytes()) == 1 && set_field_at(lua_state, -2, name)
}

fn set_boolean_field(lua_state: usize, name: &CStr, value: bool) -> bool {
    support::push_boolean(lua_state, value) == 1 && set_field_at(lua_state, -2, name)
}

fn push_numbers(lua_state: usize, values: &[usize]) -> i32 {
    let Some(table) = support::create_table(lua_state, values.len() as i32, 0) else { return 0 };
    for (index, value) in values.iter().enumerate() {
        if !support::set_table_value(lua_state, &support::table_cell(table),
            &support::number_cell((index + 1) as f64), &support::number_cell(*value as f64)) {
            return 0;
        }
    }
    1
}

fn push_byte_table(lua_state: usize, bytes: &[u8]) -> i32 {
    let Some(table) = support::create_table(lua_state, bytes.len() as i32, 0) else { return 0 };
    for (index, &byte) in bytes.iter().enumerate() {
        if !support::set_table_value(lua_state, &support::table_cell(table),
            &support::number_cell((index + 1) as f64),
            &support::number_cell(byte as f64)) {
            return 0;
        }
    }
    1
}

fn push_vector(lua_state: usize, class_name: &str, components: &[f64]) -> i32 {
    let Some(class) = support::global_table(lua_state, class_name) else {
        return support::push_nil(lua_state);
    };
    let Some(constructor) = support::table_field_function(class, "new") else {
        return support::push_nil(lua_state);
    };
    let arguments: Vec<support::Cell> = components.iter()
        .map(|&value| support::number_cell(value)).collect();
    match support::call_lua(lua_state, constructor, &arguments) {
        Ok(count) if count >= 1 => 1,
        _ => 0,
    }
}

fn push_property(lua_state: usize, property: &PropertyLayout) -> i32 {
    if support::create_table(lua_state, 0, 5).is_none() { return 0; }
    if !set_number_field(lua_state, c"address", property.address as f64)
        || !set_number_field(lua_state, c"offset", property.offset as f64)
        || !set_number_field(lua_state, c"size", property.size as f64)
        || !set_string_field(lua_state, c"type", &property.type_name)
        || !set_boolean_field(lua_state, c"writable", property.writable) {
        return 0;
    }
    1
}

fn push_region(lua_state: usize, region: Region) -> i32 {
    if support::create_table(lua_state, 0, 5).is_none() { return 0; }
    if !set_number_field(lua_state, c"base", region.base as f64)
        || !set_number_field(lua_state, c"size", region.size as f64)
        || !set_string_field(lua_state, c"protect", &protection_text(region.protect))
        || !set_string_field(lua_state, c"state", state_text(region.state))
        || !set_string_field(lua_state, c"type", type_text(region.kind)) {
        return 0;
    }
    1
}

fn push_regions(lua_state: usize, regions: &[Region]) -> i32 {
    let Some(outer) = support::create_table(lua_state, regions.len() as i32, 0) else { return 0 };
    for (index, region) in regions.iter().enumerate() {
        let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0 };
        let Some(inner) = support::create_table(lua_state, 0, 5) else { return 0 };
        if !set_number_field(lua_state, c"base", region.base as f64)
            || !set_number_field(lua_state, c"size", region.size as f64)
            || !set_string_field(lua_state, c"protect", &protection_text(region.protect))
            || !set_string_field(lua_state, c"state", state_text(region.state))
            || !set_string_field(lua_state, c"type", type_text(region.kind)) {
            return 0;
        }
        if !support::set_table_value(lua_state, &support::table_cell(outer),
            &support::number_cell((index + 1) as f64), &support::table_cell(inner)) {
            return 0;
        }
        if !write_ptr(lua_state + LS_TOP, top) { return 0; }
    }
    1
}

unsafe extern "sysv64" fn lua_read(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let value = address_arg(lua_state, 1).zip(kind_arg(lua_state, 2))
        .and_then(|(address, kind)| read_value(&Windows, address, kind));
    match value {
        Some(value) => support::push_number(lua_state, value),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_write(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let written = (|| {
        let address = address_arg(lua_state, 1)?;
        let value = number_arg(lua_state, 2)?;
        let kind = kind_arg(lua_state, 3)?;
        Some(write_value(&Windows, address, kind, value))
    })().unwrap_or(false);
    support::push_boolean(lua_state, written)
}

unsafe extern "sysv64" fn lua_readstring(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let bytes = (|| {
        let address = address_arg(lua_state, 1)?;
        let length = length_arg(lua_state, 2, MAX_READ_BYTES)?;
        read_string(&Windows, address, length)
    })();
    match bytes {
        Some(bytes) => crate::native::fs::push_bytes(lua_state, &bytes),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_writestring(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let written = (|| {
        let address = address_arg(lua_state, 1)?;
        let text = string_bytes_arg(lua_state, 2, MAX_WRITE_BYTES)?;
        Some(write_string(&Windows, address, &text))
    })().unwrap_or(false);
    support::push_boolean(lua_state, written)
}

unsafe extern "sysv64" fn lua_readbytes(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let bytes = (|| {
        let address = address_arg(lua_state, 1)?;
        let length = length_arg(lua_state, 2, MAX_READ_BYTES)??;
        let mut out = vec![0u8; length];
        read_bytes(&Windows, address, &mut out).then_some(out)
    })();
    match bytes {
        Some(bytes) => crate::native::fs::push_bytes(lua_state, &bytes),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_writebytes(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let written = (|| {
        let address = address_arg(lua_state, 1)?;
        let data = string_bytes_arg(lua_state, 2, MAX_WRITE_BYTES)?;
        Some(write_bytes(&Windows, address, &data))
    })().unwrap_or(false);
    support::push_boolean(lua_state, written)
}

unsafe extern "sysv64" fn lua_readbool(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(|address| read_boolean(&Windows, address)) {
        Some(value) => support::push_boolean(lua_state, value),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_readfloat(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(|address| read_float(&Windows, address)) {
        Some(value) => support::push_number(lua_state, value as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_readvector2(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(|address| read_vector2(&Windows, address)) {
        Some((x, y)) => push_vector(lua_state, "Vector2", &[x as f64, y as f64]),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_readvector3(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(|address| read_vector3(&Windows, address)) {
        Some((x, y, z)) => push_vector(lua_state, "Vector3", &[x as f64, y as f64, z as f64]),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_deref(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(|address| deref_pointer(&Windows, address)) {
        Some(value) => support::push_number(lua_state, value as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_resolve(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let resolved = (|| {
        let base = address_arg(lua_state, 1)?;
        let offsets = offsets_arg(lua_state, 2)?;
        resolve_chain(&Windows, base, &offsets)
    })();
    match resolved {
        Some(value) => support::push_number(lua_state, value as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_scan(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let hits = (|| {
        let pattern = parse_pattern(&text_arg(lua_state, 1, MAX_PATTERN_BYTES * 3)?)?;
        let (start, size) = scan_range_args(lua_state, 2)?;
        scan(&Windows, &pattern, start, size, MAX_SCAN_HITS)
    })();
    match hits {
        Some(hits) => push_numbers(lua_state, &hits),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_scan_one(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let hit = (|| {
        let pattern = parse_pattern(&text_arg(lua_state, 1, MAX_PATTERN_BYTES * 3)?)?;
        let (start, size) = scan_range_args(lua_state, 2)?;
        scan(&Windows, &pattern, start, size, 1)?.first().copied()
    })();
    match hit {
        Some(hit) => support::push_number(lua_state, hit as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_scan_string(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let hits = (|| {
        let text = string_bytes_arg(lua_state, 1, MAX_PATTERN_BYTES)?;
        let pattern = literal_pattern(&text)?;
        let (start, size) = scan_range_args(lua_state, 2)?;
        scan(&Windows, &pattern, start, size, MAX_SCAN_HITS)
    })();
    match hits {
        Some(hits) => push_numbers(lua_state, &hits),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_scan_pointer(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let hits = (|| {
        let value = address_arg(lua_state, 1)?;
        let pattern = literal_pattern(&value.to_le_bytes())?;
        let (start, size) = scan_range_args(lua_state, 2)?;
        scan(&Windows, &pattern, start, size, MAX_SCAN_HITS)
    })();
    match hits {
        Some(hits) => push_numbers(lua_state, &hits),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_parse_pattern(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match text_arg(lua_state, 1, MAX_PATTERN_BYTES * 3)
        .and_then(|text| parse_pattern_count(&text)) {
        Some(count) => support::push_number(lua_state, count as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_regions(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_regions(lua_state, &module_regions(&Windows))
}

fn optional_protection_arg(lua_state: usize, index: usize) -> Option<u32> {
    match support::argument_cell(lua_state, index) {
        None => Some(PAGE_READWRITE),
        Some(cell) if support::cell_tag(&cell) == TAG_NIL => Some(PAGE_READWRITE),
        Some(_) => protection_arg(lua_state, index),
    }
}

unsafe extern "sysv64" fn lua_alloc(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let address = (|| {
        let size = length_arg(lua_state, 1, MAX_ALLOC_BYTES)??;
        let protect = optional_protection_arg(lua_state, 2)?;
        allocate(&Windows, size, protect)
    })();
    match address {
        Some(address) => support::push_number(lua_state, address as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_alloc_near(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let address = (|| {
        let near = address_arg(lua_state, 1)?;
        let size = length_arg(lua_state, 2, MAX_ALLOC_BYTES)??;
        let protect = optional_protection_arg(lua_state, 3)?;
        alloc_near(&Windows, near, size, protect)
    })();
    match address {
        Some(address) => support::push_number(lua_state, address as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_free(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let released = address_arg(lua_state, 1).is_some_and(|address| release(&Windows, address));
    support::push_boolean(lua_state, released)
}

unsafe extern "sysv64" fn lua_protect(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let previous = (|| {
        let address = address_arg(lua_state, 1)?;
        let size = length_arg(lua_state, 2, MAX_SCAN_RANGE)??;
        let protect = protection_arg(lua_state, 3)?;
        change_protection(&Windows, address, size, protect)
    })();
    match previous {
        Some(previous) => push_protection_text(lua_state, previous),
        None => support::push_nil(lua_state),
    }
}

fn push_protection_text(lua_state: usize, protect: u32) -> i32 {
    crate::native::fs::push_bytes(lua_state, protection_text(protect).as_bytes())
}

unsafe extern "sysv64" fn lua_getprotect(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(|address| current_protection(&Windows, address)) {
        Some(protect) => push_protection_text(lua_state, protect),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_query(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(|address| query_region_info(&Windows, address)) {
        Some(region) => push_region(lua_state, region),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_valid(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let valid = address_arg(lua_state, 1).is_some_and(|address| address_valid(&Windows, address));
    support::push_boolean(lua_state, valid)
}

unsafe extern "sysv64" fn lua_flush(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let flushed = (|| {
        let address = address_arg(lua_state, 1)?;
        let size = length_arg(lua_state, 2, MAX_SCAN_RANGE)??;
        Some(flush_range(&Windows, address, size))
    })().unwrap_or(false);
    support::push_boolean(lua_state, flushed)
}

unsafe extern "sysv64" fn lua_getaddress(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match instance_arg(lua_state, 1) {
        Some(address) => support::push_number(lua_state, address as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_getproperty(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let property = (|| {
        let instance = instance_arg(lua_state, 1)?;
        let name = text_arg(lua_state, 2, MAX_PROPERTY_NAME)?;
        property_layout(instance, &name)
    })();
    match property {
        Some(property) => push_property(lua_state, &property),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_classof(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(class_of) {
        Some(class) => crate::native::fs::push_bytes(lua_state, class.as_bytes()),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_parent(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match address_arg(lua_state, 1).and_then(parent_of) {
        Some(parent) => support::push_number(lua_state, parent as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_align(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let aligned = address_arg(lua_state, 1)
        .zip(address_arg(lua_state, 2))
        .and_then(|(address, alignment)| align_value(address, alignment));
    match aligned {
        Some(value) => support::push_number(lua_state, value as f64),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_hexdump(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let dump = (|| {
        let address = address_arg(lua_state, 1)?;
        let length = length_arg(lua_state, 2, MAX_HEXDUMP_BYTES)??;
        if length == 0 { return None; }
        let mut bytes = vec![0u8; length];
        if !read_bytes(&Windows, address, &mut bytes) { return None; }
        Some(hexdump_text(&bytes, address))
    })();
    match dump {
        Some(text) => crate::native::fs::push_bytes(lua_state, text.as_bytes()),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_tohex(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match byte_table_arg(lua_state, 1).and_then(|bytes| to_hex(&bytes)) {
        Some(text) => crate::native::fs::push_bytes(lua_state, text.as_bytes()),
        None => support::push_nil(lua_state),
    }
}

unsafe extern "sysv64" fn lua_fromhex(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    match text_arg(lua_state, 1, MAX_HEX_BYTES * 3).and_then(|text| from_hex(&text)) {
        Some(bytes) => push_byte_table(lua_state, &bytes),
        None => support::push_nil(lua_state),
    }
}

struct PatchEntry { patch: Patch, _keep: support::Keep }

static PATCHES: OnceLock<Mutex<HashMap<u64, PatchEntry>>> = OnceLock::new();
static NEXT_PATCH: AtomicU64 = AtomicU64::new(1);

fn patches() -> &'static Mutex<HashMap<u64, PatchEntry>> {
    PATCHES.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe extern "sysv64" fn lua_patch_pointer(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let token = (|| {
        let slot = address_arg(lua_state, 1)?;
        let cell = support::argument_cell(lua_state, 2)?;
        if support::cell_tag(&cell) != TAG_FUNCTION { return None; }
        let replacement = support::cell_address(&cell);
        let patch = apply_patch(&Windows, slot, replacement)?;
        let keep = support::Keep::store(lua_state, &cell)?;
        let mut registry = patches().lock().unwrap_or_else(|poison| poison.into_inner());
        if registry.len() >= MAX_PATCH_TOKENS {
            drop(registry);
            undo_patch(&Windows, patch);
            return None;
        }
        let token = NEXT_PATCH.fetch_add(1, Ordering::Relaxed);
        registry.insert(token, PatchEntry { patch, _keep: keep });
        Some(token)
    })().unwrap_or(0);
    if token == 0 {
        support::push_nil(lua_state)
    } else {
        support::push_number(lua_state, token as f64)
    }
}

unsafe extern "sysv64" fn lua_restore_pointer(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let restored = (|| {
        let token = number_arg(lua_state, 1)?;
        if !token.is_finite() || token.fract() != 0.0 || token < 1.0 { return None; }
        let entry = patches().lock().unwrap_or_else(|poison| poison.into_inner())
            .remove(&(token as u64))?;
        Some(undo_patch(&Windows, entry.patch))
    })().unwrap_or(false);
    support::push_boolean(lua_state, restored)
}

unsafe extern "sysv64" fn lua_patch_bytes(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let patched = (|| {
        let address = address_arg(lua_state, 1)?;
        let data = byte_table_arg(lua_state, 2)?;
        Some(patch_bytes(&Windows, address, &data))
    })().unwrap_or(false);
    support::push_boolean(lua_state, patched)
}

unsafe extern "sysv64" fn lua_nop(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let patched = (|| {
        let address = address_arg(lua_state, 1)?;
        let count = length_arg(lua_state, 2, MAX_WRITE_BYTES)??;
        Some(nop_bytes(&Windows, address, count))
    })().unwrap_or(false);
    support::push_boolean(lua_state, patched)
}

unsafe extern "sysv64" fn lua_mark_cfg(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let marked = address_arg(lua_state, 1)
        .is_some_and(|address| mark_cfg(&Windows, address));
    support::push_boolean(lua_state, marked)
}

const FUNCTIONS: &[(&str, GuestCallback)] = &[
    ("read", lua_read), ("write", lua_write),
    ("readstring", lua_readstring), ("writestring", lua_writestring),
    ("readbytes", lua_readbytes), ("writebytes", lua_writebytes),
    ("readbool", lua_readbool), ("readfloat", lua_readfloat),
    ("readvector2", lua_readvector2), ("readvector3", lua_readvector3),
    ("deref", lua_deref), ("resolve", lua_resolve),
    ("scan", lua_scan), ("scan_one", lua_scan_one),
    ("scan_string", lua_scan_string), ("scan_pointer", lua_scan_pointer),
    ("parse_pattern", lua_parse_pattern),
    ("regions", lua_regions),
    ("alloc", lua_alloc), ("alloc_near", lua_alloc_near), ("free", lua_free),
    ("protect", lua_protect), ("getprotect", lua_getprotect),
    ("query", lua_query), ("valid", lua_valid), ("flush", lua_flush),
    ("patch_pointer", lua_patch_pointer), ("restore_pointer", lua_restore_pointer),
    ("patch_bytes", lua_patch_bytes), ("nop", lua_nop), ("mark_cfg", lua_mark_cfg),
    ("getaddress", lua_getaddress), ("getproperty", lua_getproperty),
    ("classof", lua_classof), ("parent", lua_parent),
    ("align", lua_align), ("hexdump", lua_hexdump),
    ("tohex", lua_tohex), ("fromhex", lua_fromhex),
];

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let lua_state = snapshot.lua_state;
    let image = snapshot.image_base;
    let saved_top = read_ptr(lua_state + LS_TOP)
        .filter(|&top| plausible_ptr(top))
        .ok_or("memory namespace stack is unreadable")?;
    let table = support::create_table(lua_state, 0, FUNCTIONS.len() as i32)
        .ok_or("memory namespace table could not be created")?;
    for (name, callback) in FUNCTIONS {
        let name = CString::new(*name).map_err(|error| error.to_string())?;
        let slot = read_ptr(lua_state + LS_TOP).ok_or("memory namespace stack is unreadable")?;
        guest::exec::with_guest_fs(|| unsafe {
            let push: PushCClosure = std::mem::transmute(image + PUSH_CCLOSURE_RVA);
            push(lua_state, *callback, name.as_ptr(), 0, 0);
        });
        let closure = read_ptr(slot).filter(|&pointer| plausible_ptr(pointer))
            .ok_or("memory namespace closure could not be created")?;
        if !write_ptr(lua_state + LS_TOP, slot) {
            return Err("memory namespace stack could not be restored".into());
        }
        let field = name.to_str().map_err(|error| error.to_string())?;
        if !support::set_field_value(lua_state, table, field,
            &support::function_cell(closure)) {
            return Err(format!("memory.{field} could not be installed"));
        }
    }
    if !support::publish_value(lua_state, "memory", &support::table_cell(table)) {
        return Err("memory namespace could not be published".into());
    }
    if !support::publish_value(lua_state, "mem", &support::table_cell(table)) {
        return Err("mem alias could not be published".into());
    }
    write_ptr(lua_state + LS_TOP, saved_top);
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests

#[cfg(test)]
mod tests {
    use super::*;

    struct Allocation { data: Vec<u8>, protect: u32 }

    struct FakeMemory {
        base: usize,
        size: usize,
        data: Mutex<Vec<u8>>,
        regions: Mutex<Vec<Region>>,
        allocations: Mutex<HashMap<usize, Allocation>>,
        next_allocation: Mutex<usize>,
        protect_calls: Mutex<Vec<(usize, usize, u32)>>,
        flush_calls: Mutex<Vec<(usize, usize)>>,
        cfg_calls: Mutex<Vec<usize>>,
    }

    impl FakeMemory {
        fn new() -> Self {
            let base = 0x1000_0000usize;
            let size = 0x30000usize;
            Self {
                base, size,
                data: Mutex::new(vec![0u8; size]),
                regions: Mutex::new(vec![
                    Region { base, size: 0x1000, protect: PAGE_READONLY, state: MEM_COMMIT, kind: MEM_IMAGE },
                    Region { base: base + 0x1000, size: 0x8000, protect: PAGE_EXECUTE_READ, state: MEM_COMMIT, kind: MEM_IMAGE },
                    Region { base: base + 0x9000, size: 0x20000, protect: PAGE_READWRITE, state: MEM_COMMIT, kind: MEM_IMAGE },
                    Region { base: base + 0x29000, size: 0x1000, protect: PAGE_READWRITE | PAGE_GUARD, state: MEM_COMMIT, kind: MEM_IMAGE },
                    Region { base: base + 0x2a000, size: 0x6000, protect: PAGE_READWRITE, state: MEM_COMMIT, kind: MEM_IMAGE },
                ]),
                allocations: Mutex::new(HashMap::new()),
                next_allocation: Mutex::new(0x2000_0000),
                protect_calls: Mutex::new(Vec::new()),
                flush_calls: Mutex::new(Vec::new()),
                cfg_calls: Mutex::new(Vec::new()),
            }
        }

        fn data_address(&self) -> usize { self.base + 0x9000 }
        fn guard_address(&self) -> usize { self.base + 0x29000 }

        fn region(&self, address: usize) -> Option<Region> {
            if (self.base..self.base + self.size).contains(&address) {
                return self.regions.lock().unwrap().iter().copied()
                    .find(|region| address >= region.base && address < region.end());
            }
            self.allocations.lock().unwrap().iter()
                .find(|(&base, allocation)| address >= base && address < base + allocation.data.len())
                .map(|(&base, allocation)| Region { base, size: allocation.data.len(),
                    protect: allocation.protect, state: MEM_COMMIT, kind: MEM_PRIVATE })
        }
    }

    impl Backend for FakeMemory {
        fn module(&self) -> Option<(usize, usize)> { Some((self.base, self.size)) }

        fn query(&self, address: usize) -> Option<Region> {
            if let Some(region) = self.region(address) { return Some(region); }
            // Model the free address space beyond the module so alloc_near can
            // walk it like VirtualQuery would.
            Some(Region { base: align_down(address, ALLOCATION_GRANULARITY),
                size: ALLOCATION_GRANULARITY, protect: 0, state: 0, kind: 0 })
        }

        fn read(&self, address: usize, out: &mut [u8]) -> bool {
            if (self.base..self.base + self.size).contains(&address)
                && address + out.len() <= self.base + self.size {
                let data = self.data.lock().unwrap();
                out.copy_from_slice(&data[address - self.base..address - self.base + out.len()]);
                return true;
            }
            for (&base, allocation) in self.allocations.lock().unwrap().iter() {
                if address >= base && address + out.len() <= base + allocation.data.len() {
                    out.copy_from_slice(&allocation.data[address - base..address - base + out.len()]);
                    return true;
                }
            }
            false
        }

        fn write(&self, address: usize, data: &[u8]) -> bool {
            if (self.base..self.base + self.size).contains(&address)
                && address + data.len() <= self.base + self.size {
                let mut memory = self.data.lock().unwrap();
                memory[address - self.base..address - self.base + data.len()].copy_from_slice(data);
                return true;
            }
            for (&base, allocation) in self.allocations.lock().unwrap().iter_mut() {
                if address >= base && address + data.len() <= base + allocation.data.len() {
                    allocation.data[address - base..address - base + data.len()].copy_from_slice(data);
                    return true;
                }
            }
            false
        }

        fn alloc(&self, address: Option<usize>, size: usize, protect: u32) -> Option<usize> {
            let base = match address {
                Some(base) => base,
                None => {
                    let mut next = self.next_allocation.lock().unwrap();
                    let base = *next;
                    *next = (*next).checked_add(ALIGN_UP)?;
                    base
                },
            };
            let mut allocations = self.allocations.lock().unwrap();
            if allocations.iter().any(|(&other, allocation)| {
                base < other + allocation.data.len() && other < base + size
            }) {
                return None;
            }
            if (self.base..self.base + self.size).contains(&base) { return None; }
            allocations.insert(base, Allocation { data: vec![0u8; size], protect });
            Some(base)
        }

        fn free(&self, address: usize) -> bool {
            self.allocations.lock().unwrap().remove(&address).is_some()
        }

        fn protect(&self, address: usize, size: usize, protect: u32) -> Option<u32> {
            self.protect_calls.lock().unwrap().push((address, size, protect));
            let region = self.region(address)?;
            if size > region.size { return None; }
            if (self.base..self.base + self.size).contains(&address) {
                let mut regions = self.regions.lock().unwrap();
                let entry = regions.iter_mut().find(|entry| entry.base == region.base)?;
                let previous = entry.protect;
                entry.protect = protect;
                return Some(previous);
            }
            let mut allocations = self.allocations.lock().unwrap();
            let entry = allocations.get_mut(&region.base)?;
            let previous = entry.protect;
            entry.protect = protect;
            Some(previous)
        }

        fn flush(&self, address: usize, size: usize) -> bool {
            self.flush_calls.lock().unwrap().push((address, size));
            self.region(address).is_some()
        }

        fn mark_cfg(&self, address: usize) -> bool {
            self.cfg_calls.lock().unwrap().push(address);
            self.region(address).is_some()
        }

        fn owns(&self, address: usize, size: usize) -> bool {
            let Some(end) = address.checked_add(size) else { return false };
            self.allocations.lock().unwrap().iter()
                .any(|(&base, allocation)| address >= base && end <= base + allocation.data.len())
        }
    }

    const ALIGN_UP: usize = 0x1_0000;

    #[test]
    fn typed_values_roundtrip() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        let cases: [(Kind, f64, f64); 10] = [
            (Kind::U8, 0x12 as f64, 0x12 as f64),
            (Kind::U16, 0x1234 as f64, 0x1234 as f64),
            (Kind::U32, 0x1234_5678 as f64, 0x1234_5678 as f64),
            (Kind::U64, 0x1234_5678 as f64, 0x1234_5678 as f64),
            (Kind::I8, -1.0, -1.0),
            (Kind::I16, -2.0, -2.0),
            (Kind::I32, -3.0, -3.0),
            (Kind::I64, -4.0, -4.0),
            (Kind::F32, 1.5, 1.5),
            (Kind::F64, -2.25, -2.25),
        ];
        for (kind, write, expected) in cases {
            assert!(write_value(&memory, address, kind, write), "{kind:?}");
            assert_eq!(read_value(&memory, address, kind), Some(expected), "{kind:?}");
        }
        // Integers truncate toward zero and wrap to the target width.
        assert!(write_value(&memory, address, Kind::U8, 0x1ff as f64));
        assert_eq!(read_value(&memory, address, Kind::U8), Some(0xff as f64));
        assert!(write_value(&memory, address, Kind::U8, -1.0));
        assert_eq!(read_value(&memory, address, Kind::U8), Some(0xff as f64));
        assert!(write_value(&memory, address, Kind::I8, 130.0));
        assert_eq!(read_value(&memory, address, Kind::I8), Some(-126.0));
        assert!(write_value(&memory, address, Kind::F32, 0.1));
        let f32_read = read_value(&memory, address, Kind::F32).unwrap();
        assert!((f32_read - 0.1f32 as f64).abs() < 1e-9);
    }

    #[test]
    fn kinds_parse_names_and_aliases() {
        assert_eq!(Kind::parse("U8"), Some(Kind::U8));
        assert_eq!(Kind::parse("qword"), Some(Kind::U64));
        assert_eq!(Kind::parse("f32"), Some(Kind::F32));
        assert_eq!(Kind::parse("double"), Some(Kind::F64));
        assert_eq!(Kind::parse("nope"), None);
        assert_eq!(Kind::parse(""), None);
    }

    #[test]
    fn addresses_must_be_exact_non_negative_integers() {
        assert_eq!(number_to_address(0x1000 as f64), Some(0x1000));
        assert_eq!(number_to_address(0.0), Some(0));
        assert_eq!(number_to_address(-1.0), None);
        assert_eq!(number_to_address(1.5), None);
        assert_eq!(number_to_address(f64::NAN), None);
        assert_eq!(number_to_address(f64::INFINITY), None);
    }

    #[test]
    fn ranges_must_fit_one_committed_region() {
        let memory = FakeMemory::new();
        assert!(read_value(&memory, memory.base + 0x1000, Kind::U32).is_some());
        // Crosses from the data page into the guard page.
        assert!(read_value(&memory, memory.guard_address() - 2, Kind::U32).is_none());
        // Before the module.
        assert!(read_value(&memory, memory.base - 8, Kind::U8).is_none());
        // Guard page.
        assert!(read_value(&memory, memory.guard_address(), Kind::U8).is_none());
        // Read-only header page is still readable.
        assert!(read_value(&memory, memory.base, Kind::U8).is_some());
        // An address past the module is not managed, even though it is mapped.
        assert!(read_value(&memory, memory.base + memory.size + 8, Kind::U8).is_none());
        // Address overflow.
        assert!(!read_bytes(&memory, usize::MAX - 2, &mut [0u8; 8]));
        assert!(read_value(&memory, usize::MAX - 2, Kind::U64).is_none());
    }

    #[test]
    fn writes_raise_and_restore_protection() {
        let memory = FakeMemory::new();
        let code = memory.base + 0x1000;
        assert!(write_bytes(&memory, code, &[0xaa, 0xbb]));
        {
            let calls = memory.protect_calls.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert_eq!(calls[0], (code, 2, PAGE_EXECUTE_READWRITE));
            assert_eq!(calls[1], (code, 2, PAGE_EXECUTE_READ));
        }
        assert_eq!(memory.region(code).unwrap().protect, PAGE_EXECUTE_READ);
        let mut readback = [0u8; 2];
        assert!(memory.read(code, &mut readback));
        assert_eq!(readback, [0xaa, 0xbb]);

        // A read-only data page is raised to RW and restored to R.
        let header = memory.base;
        assert!(write_bytes(&memory, header, &[1, 2, 3]));
        assert_eq!(memory.region(header).unwrap().protect, PAGE_READONLY);

        // Guard pages are refused before any protection change.
        let before = memory.protect_calls.lock().unwrap().len();
        assert!(!write_bytes(&memory, memory.guard_address(), &[1]));
        assert_eq!(memory.protect_calls.lock().unwrap().len(), before);
    }

    #[test]
    fn protection_text_roundtrips() {
        for text in ["n", "r", "rw", "rwc", "x", "rx", "rwx", "rwxc", "rwg"] {
            let protect = parse_protection(text).unwrap();
            assert_eq!(protection_text(protect), text);
        }
        assert_eq!(parse_protection(""), None);
        assert_eq!(parse_protection("q"), None);
        assert_eq!(parse_protection("rwxq"), None);
        assert_eq!(parse_protection(" RW "), Some(PAGE_READWRITE));
    }

    #[test]
    fn readstring_stops_at_nul_or_length_and_is_bounded() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(write_bytes(&memory, address, b"hello\0world"));
        assert_eq!(read_string(&memory, address, None).unwrap(), b"hello");
        assert_eq!(read_string(&memory, address, Some(5)).unwrap(), b"hello");
        assert_eq!(read_string(&memory, address, Some(0)).unwrap(), b"");
        assert!(read_string(&memory, address, Some(MAX_READ_BYTES + 1)).is_none());
        // Without a length the walk is capped at MAX_STRING_BYTES even when no
        // NUL appears.
        let data = memory.data.lock().unwrap();
        let start = address - memory.base;
        let fill = (start + MAX_STRING_BYTES + 16).min(data.len());
        drop(data);
        assert!(write_bytes(&memory, address, &vec![b'a'; fill - start]));
        assert_eq!(read_string(&memory, address, None).unwrap().len(), MAX_STRING_BYTES);
        // A length that runs past the region is refused whole.
        assert!(read_string(&memory, memory.guard_address() - 8, Some(0x20)).is_none());
    }

    #[test]
    fn writestring_and_byte_helpers_move_exact_bytes() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(write_string(&memory, address, b"synapse"));
        let mut out = [0u8; 7];
        assert!(read_bytes(&memory, address, &mut out));
        assert_eq!(&out, b"synapse");
        assert!(write_bytes(&memory, address, &[0, 1, 2, 0xff]));
        assert_eq!(read_string(&memory, address, Some(4)).unwrap(), [0, 1, 2, 0xff]);
        // Empty writes still have to name a real address.
        assert!(write_bytes(&memory, address, &[]));
        assert!(!write_bytes(&memory, memory.base - 1, &[]));
    }

    #[test]
    fn deref_and_pointer_chains_resolve() {
        let memory = FakeMemory::new();
        let base = memory.data_address();
        // A full 64-bit pointer is read exactly; only the Lua double return is
        // lossy above 2^53.
        assert!(write_bytes(&memory, base, &0x1111_2222_3333_4444u64.to_le_bytes()));
        assert_eq!(deref_pointer(&memory, base), Some(0x1111_2222_3333_4444));
        // Chains are built from exactly representable pointers.
        let first = base + 0x100;
        let second = base + 0x200;
        assert!(write_value(&memory, base, Kind::U64, first as f64));
        assert!(write_value(&memory, first + 0x20, Kind::U64, second as f64));
        assert_eq!(resolve_chain(&memory, base, &[0, 0x20]), Some(second));
        assert_eq!(resolve_chain(&memory, base, &[]), Some(base));
        assert_eq!(resolve_chain(&memory, base, &[0x5000]), None);
        assert_eq!(resolve_chain(&memory, base, &vec![0; MAX_OFFSET_CHAIN + 1]), None);
        assert_eq!(resolve_chain(&memory, memory.base - 1, &[]), None);
    }

    #[test]
    fn patterns_parse_and_reject_malformed_text() {
        assert_eq!(parse_pattern("48 8B ?? E8").unwrap().len(), 4);
        assert_eq!(parse_pattern("?").unwrap(), vec![PatternByte::Any]);
        assert!(parse_pattern("").is_none());
        assert!(parse_pattern("4").is_none());
        assert!(parse_pattern("zz").is_none());
        assert!(parse_pattern("488").is_none());
        let long = "00 ".repeat(MAX_PATTERN_BYTES + 1);
        assert!(parse_pattern(&long).is_none());
        let bytes = vec![7u8; MAX_PATTERN_BYTES + 1];
        assert!(literal_pattern(&bytes).is_none());
        assert!(literal_pattern(&[]).is_none());
    }

    #[test]
    fn scanning_covers_default_module_and_wildcards() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(write_bytes(&memory, address, &[0x48, 0x8b, 0x00, 0xe8, 0x48, 0x8b, 0x11, 0xe8]));
        let pattern = parse_pattern("48 8B ?? E8").unwrap();
        assert_eq!(scan(&memory, &pattern, None, None, MAX_SCAN_HITS).unwrap(),
            vec![address, address + 4]);
        assert_eq!(scan(&memory, &pattern, Some(address), Some(8), MAX_SCAN_HITS).unwrap(),
            vec![address, address + 4]);
        // A match spanning the 64 KiB read chunk boundary is still found once.
        let pattern = parse_pattern("AB CD EF").unwrap();
        let boundary = address + SCAN_CHUNK - 1;
        assert!(write_bytes(&memory, boundary, &[0xab, 0xcd, 0xef]));
        let hits = scan(&memory, &pattern, None, None, MAX_SCAN_HITS).unwrap();
        assert_eq!(hits, vec![boundary]);
    }

    #[test]
    fn scanning_is_capped_and_validates_ranges() {
        let memory = FakeMemory::new();
        let pattern = parse_pattern("00").unwrap();
        assert_eq!(scan(&memory, &pattern, None, None, 16).unwrap().len(), 16);
        assert_eq!(scan(&memory, &pattern, None, None, MAX_SCAN_HITS).unwrap().len(),
            MAX_SCAN_HITS);
        // Explicit ranges must be managed, non-empty and capped.
        assert!(scan(&memory, &pattern, Some(memory.base), Some(0x1000), 8).is_some());
        assert!(scan(&memory, &pattern, Some(memory.base - 1), Some(8), 8).is_none());
        assert!(scan(&memory, &pattern, Some(memory.base), Some(0), 8).is_none());
        assert!(scan(&memory, &pattern, Some(memory.base), Some(MAX_SCAN_RANGE + 1), 8).is_none());
        assert!(scan(&memory, &pattern, Some(memory.base), None, 8).is_none());
        assert!(scan(&memory, &[], None, None, 8).is_none());
    }

    #[test]
    fn scan_string_and_scan_pointer_find_literals() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(write_bytes(&memory, address, b"needle"));
        let pattern = literal_pattern(b"needle").unwrap();
        assert_eq!(scan(&memory, &pattern, None, None, MAX_SCAN_HITS).unwrap(), vec![address]);
        let pointer = memory.base + 0x1234;
        assert!(write_value(&memory, address + 0x100, Kind::U64, pointer as f64));
        let pattern = literal_pattern(&pointer.to_le_bytes()).unwrap();
        assert_eq!(scan(&memory, &pattern, None, None, MAX_SCAN_HITS).unwrap(),
            vec![address + 0x100]);
    }

    #[test]
    fn regions_list_the_module_and_respect_caps() {
        let memory = FakeMemory::new();
        let regions = module_regions(&memory);
        assert_eq!(regions.len(), 5);
        assert_eq!(regions[0].base, memory.base);
        assert_eq!(regions[3].protect & PAGE_GUARD, PAGE_GUARD);
        assert!(regions.iter().all(|region| region.committed()));
    }

    #[test]
    fn allocations_are_tracked_and_freed_once() {
        let memory = FakeMemory::new();
        let address = allocate(&memory, 0x100, PAGE_READWRITE).unwrap();
        assert!(memory.owns(address, 0x100));
        assert_eq!(query_region_info(&memory, address).unwrap().state, MEM_COMMIT);
        assert!(address_valid(&memory, address));
        assert!(release(&memory, address));
        assert!(!release(&memory, address));
        assert!(!address_valid(&memory, address));
        assert!(allocate(&memory, 0, PAGE_READWRITE).is_none());
        assert!(allocate(&memory, MAX_ALLOC_BYTES + 1, PAGE_READWRITE).is_none());
    }

    #[test]
    fn alloc_near_stays_within_reach_of_managed_memory() {
        let memory = FakeMemory::new();
        let anchor = memory.data_address();
        let address = alloc_near(&memory, anchor, 0x1000, PAGE_READWRITE).unwrap();
        assert!(address.abs_diff(anchor) <= NEAR_DISTANCE);
        assert!(memory.owns(address, 0x1000));
        assert!(alloc_near(&memory, memory.base - 1, 0x10, PAGE_READWRITE).is_none());
        assert!(alloc_near(&memory, anchor, 0, PAGE_READWRITE).is_none());
    }

    #[test]
    fn protection_changes_report_previous() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert_eq!(current_protection(&memory, address), Some(PAGE_READWRITE));
        let previous = change_protection(&memory, address, 0x1000, PAGE_EXECUTE_READ).unwrap();
        assert_eq!(previous, PAGE_READWRITE);
        assert_eq!(current_protection(&memory, address), Some(PAGE_EXECUTE_READ));
        assert_eq!(change_protection(&memory, memory.base - 1, 1, PAGE_READONLY), None);
        assert_eq!(change_protection(&memory, address, 0, PAGE_READONLY), None);
    }

    #[test]
    fn pointer_patches_apply_and_restore() {
        let memory = FakeMemory::new();
        let slot = memory.data_address();
        let original = memory.base + 0x1234;
        let replacement = memory.base + 0x5678;
        assert!(write_value(&memory, slot, Kind::U64, original as f64));
        let patch = apply_patch(&memory, slot, replacement).unwrap();
        assert_eq!(deref_pointer(&memory, slot), Some(replacement));
        assert!(undo_patch(&memory, patch));
        assert_eq!(deref_pointer(&memory, slot), Some(original));
        assert!(apply_patch(&memory, slot + 1, replacement).is_none());
        assert!(apply_patch(&memory, memory.guard_address(), replacement).is_none());
    }

    #[test]
    fn vector_and_scalar_reads_decode_exactly() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(write_bytes(&memory, address, &[1u8]));
        let mut floats = Vec::new();
        for value in [1.5f32, 2.5, 3.5] { floats.extend_from_slice(&value.to_le_bytes()); }
        assert!(write_bytes(&memory, address + 8, &floats));
        assert_eq!(read_boolean(&memory, address), Some(true));
        assert_eq!(read_boolean(&memory, address + 1), Some(false));
        assert_eq!(read_float(&memory, address + 8), Some(1.5));
        assert_eq!(read_vector2(&memory, address + 8), Some((1.5, 2.5)));
        assert_eq!(read_vector3(&memory, address + 8), Some((1.5, 2.5, 3.5)));
        // Every read goes through the same committed-region check.
        assert!(read_boolean(&memory, memory.guard_address()).is_none());
        assert!(read_float(&memory, memory.base - 1).is_none());
        assert!(read_vector3(&memory, memory.base + memory.size - 4).is_none());
    }

    #[test]
    fn flush_requires_managed_memory() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(flush_range(&memory, address, 16));
        assert_eq!(*memory.flush_calls.lock().unwrap(), vec![(address, 16)]);
        assert!(!flush_range(&memory, memory.guard_address(), 1));
        assert!(!flush_range(&memory, memory.base - 1, 1));
        assert!(!flush_range(&memory, address, 0));
        assert!(!flush_range(&memory, address, MAX_SCAN_RANGE + 1));
        assert_eq!(memory.flush_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn patch_and_nop_write_bounded_bytes() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(patch_bytes(&memory, address, &[0xaa, 0xbb]));
        let mut readback = [0u8; 2];
        assert!(read_bytes(&memory, address, &mut readback));
        assert_eq!(readback, [0xaa, 0xbb]);
        assert!(nop_bytes(&memory, address + 8, 4));
        let mut readback = [0u8; 4];
        assert!(read_bytes(&memory, address + 8, &mut readback));
        assert_eq!(readback, [0x90; 4]);
        assert!(!patch_bytes(&memory, address, &[]));
        assert!(!patch_bytes(&memory, address, &vec![0u8; MAX_PATCH_BYTES + 1]));
        assert!(!patch_bytes(&memory, memory.guard_address(), &[1]));
        assert!(!nop_bytes(&memory, address, 0));
        assert!(!nop_bytes(&memory, address, MAX_WRITE_BYTES + 1));
        assert!(!nop_bytes(&memory, memory.guard_address(), 1));
    }

    #[test]
    fn mark_cfg_only_touches_managed_addresses() {
        let memory = FakeMemory::new();
        let address = memory.data_address();
        assert!(mark_cfg(&memory, address));
        assert_eq!(*memory.cfg_calls.lock().unwrap(), vec![address]);
        assert!(!mark_cfg(&memory, memory.guard_address()));
        assert!(!mark_cfg(&memory, memory.base - 1));
        assert_eq!(memory.cfg_calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn align_rounds_down_to_power_of_two() {
        assert_eq!(align_value(0x1234, 0x1000), Some(0x1000));
        assert_eq!(align_value(0x1000, 0x1000), Some(0x1000));
        assert_eq!(align_value(0, 0x1000), Some(0));
        assert_eq!(align_value(0x1234, 1), Some(0x1234));
        assert_eq!(align_value(0x1234, 0), None);
        assert_eq!(align_value(0x1234, 3), None);
        assert_eq!(align_value(0x1234, MAX_ALIGNMENT * 2), None);
    }

    #[test]
    fn hexdump_formats_offsets_bytes_and_ascii() {
        let text = hexdump_text(b"Hello, world!\x00\x01", 0x1000);
        assert_eq!(text,
            "00001000  48 65 6c 6c 6f 2c 20 77  6f 72 6c 64 21 00 01     |Hello, world!..|");
        let long = hexdump_text(&[0x41; 17], 0);
        assert_eq!(long.lines().count(), 2);
        assert!(long.starts_with("00000000  41 41"));
        assert!(long.contains("\n00000010  41 "));
    }

    #[test]
    fn hex_text_converts_both_ways_with_caps() {
        assert_eq!(to_hex(&[0xde, 0xad, 0xbe, 0xef]).as_deref(), Some("deadbeef"));
        assert_eq!(from_hex("de ad BE ef"), Some(vec![0xde, 0xad, 0xbe, 0xef]));
        assert_eq!(from_hex(""), Some(Vec::new()));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
        assert_eq!(from_hex(&"00".repeat(MAX_HEX_BYTES + 1)), None);
        assert_eq!(to_hex(&vec![0u8; MAX_HEX_BYTES + 1]), None);
    }

    #[test]
    fn patch_values_must_be_whole_bytes() {
        assert_eq!(bytes_from_values(&[0.0, 255.0, 16.0]), Some(vec![0, 255, 16]));
        assert_eq!(bytes_from_values(&[]), None);
        assert_eq!(bytes_from_values(&[-1.0]), None);
        assert_eq!(bytes_from_values(&[256.0]), None);
        assert_eq!(bytes_from_values(&[1.5]), None);
        assert_eq!(bytes_from_values(&[f64::NAN]), None);
        assert_eq!(bytes_from_values(&vec![0.0; MAX_PATCH_BYTES + 1]), None);
    }

    #[test]
    fn pattern_counts_reject_malformed_text() {
        assert_eq!(parse_pattern_count("48 8B ?? E8"), Some(4));
        assert_eq!(parse_pattern_count("?"), Some(1));
        assert_eq!(parse_pattern_count(""), None);
        assert_eq!(parse_pattern_count("4"), None);
        assert_eq!(parse_pattern_count("zz"), None);
    }

    #[test]
    fn scan_ranges_accept_start_size_or_start_end() {
        assert_eq!(range_pair(Some(0x1000), Some(0x20), None), Some((Some(0x1000), Some(0x20))));
        assert_eq!(range_pair(Some(0x1000), None, None), Some((Some(0x1000), None)));
        assert_eq!(range_pair(Some(0x1000), Some(0x20), Some(0x1100)),
            Some((Some(0x1000), Some(0x100))));
        assert_eq!(range_pair(None, None, Some(0x1100)), None);
        assert_eq!(range_pair(Some(0x1000), None, Some(0x1000)), None);
        assert_eq!(range_pair(Some(0x1000), None, Some(0x900)), None);
    }

    #[test]
    fn property_offset_decoder_reads_thunk_and_getter() {
        let thunk = [0x55, 0x48, 0x89, 0xe5, 0x48, 0x8d, 0xbe, 0xa0, 0, 0, 0];
        assert_eq!(decode_thunk_base(&thunk), Some(0xa0));
        assert_eq!(decode_field_displacement(&[0xf3, 0x0f, 0x10, 0x4f, 0x4c]), Some(0x4c));
        assert_eq!(decode_field_displacement(&[0x48, 0x8b, 0x87, 0x34, 0x12, 0, 0]),
            Some(0x1234));
        assert_eq!(decode_thunk_base(&[0x90, 0x90]), None);
        assert_eq!(decode_field_displacement(&[0x90, 0x90]), None);
        assert_eq!(decode_field_displacement(&[0x47, 0x4c]), None);
        assert_eq!(decode_field_displacement(&[0x48, 0x8b, 0x87, 0xff, 0xff, 0xff, 0xff]),
            None);
    }

    #[test]
    fn property_types_map_to_sizes_and_names() {
        assert_eq!(type_size(1), Some(1));
        assert_eq!(type_size(4), Some(4));
        assert_eq!(type_size(12), Some(12));
        assert_eq!(type_size(51), Some(8));
        assert_eq!(type_size(999), None);
        assert_eq!(fallback_type_name(17), Some("Color3"));
        assert_eq!(fallback_type_name(999), None);
    }

    #[test]
    fn instance_helpers_reject_non_instances() {
        let memory = FakeMemory::new();
        assert!(class_of(0).is_none());
        assert!(class_of(memory.data_address()).is_none());
        assert!(parent_of(0).is_none());
        assert!(property_layout(0, "Name").is_none());
        assert!(property_layout(memory.data_address(), "").is_none());
    }
}
