                                                                          
                                                                       
                                                                        

use std::collections::HashSet;
use std::sync::Mutex;

use elixir_win::guard;

use crate::layout::{CLOSURE_PROTO, EXTRA_CAPABILITIES, EXTRA_IDENTITY, LS_EXTRA_SPACE, LS_GLOBAL, LS_GLOBALS, PROTO_CAPABILITIES};
use crate::memory::{plausible_ptr, read_ptr, read_raw, read_u8, read_u32, read_u64, write_ptr, write_u32, write_u64};

const NORMAL_GAME_MASK: u64 = 0x003f_ffff_ffff_ff00;
const IDENTITY8_MASK: u64 = 0x203f_ffff_ffff_ff3f;
                                                                            
                                                                             
                                                        
const SETTABLE_PROTO_MASK: u64 = 0x703f_ffff_ffff_ff3f;
const IDENTITY_BITS: [u64; 7] = [
    0, 0x3000_0000_0000_000b, 0x2000_0000_0000_0003,
    0x2000_0000_0000_0001, 0x7000_0000_0000_000b,
    0x2000_0000_0000_003f, 0x2000_0000_0000_003f,
];
const TLS_CONTEXT_REGISTRATION_RVA: usize = 0x74b_72a8;
const TLS_CONTEXT_GET_RVA: usize = 0x2c8_8c00;
const TLS_CONTEXT_INIT_RVA: usize = 0x219_a6c4;
const TLS_CONTEXT_FROM_L_RVA: usize = 0x246_0bd4;
const IDENTITY_CAPABILITY_TABLE_RVA: usize = 0x79d_768;
const IDENTITY8_LOW_BITS: u64 = 0x2000_0000_0000_003f;
const TLS_CONTEXT_DEFAULT_MASK: u64 = 0x803f_ffff_ffff_ff00;

fn initial_identity_two_tls_mask(mask: u64) -> bool {
    // A freshly registered engine TLS context can still be zeroed before the
    // first TLS_CONTEXT_FROM_L call; the setter fills it from the Lua state.
    mask == 0 || mask == TLS_CONTEXT_DEFAULT_MASK || mask == NORMAL_GAME_MASK
}
const MAX_PAGES: usize = 8192;
// Luau lmem.cpp gives oversized GCOs a dedicated header + one object page.
// Only headers/prefixes are read, never payload-sized allocations.
const MAX_GC_PAGE_BYTES: usize = 512 * 1024 * 1024;
const MAX_GC_PAGE_BLOCKS: usize = 500_000;
const GC_PAGE_HEADER: usize = 0x40;
const CLOSURE_IS_C: usize = 3;
const CLOSURE_PREFIX: usize = CLOSURE_PROTO + 8;
const WITNESS_BLOCKS_PER_STEP: usize = 64;
                                                                               
                                                                          
                                                                             
const MAX_PROTOS: usize = 131072;
const MAX_CHILDREN: usize = 32768;
const PROTO_CHILDREN: usize = 0x90;
const PROTO_CONSTANTS: usize = 0x60;
const PROTO_CODE: usize = 0x68;
const PROTO_SIZECODE: usize = 0xb4;
const PROTO_SIZEP: usize = 0x9c;
const PROTO_SIZEK: usize = 0xa8;
static PROBE_MASK: u64 = NORMAL_GAME_MASK;
static IDENTITY8_PROBE_MASK: u64 = IDENTITY8_MASK;
static SETTABLE_MASK: u64 = SETTABLE_PROTO_MASK;
static WITNESS_CACHE: Mutex<Option<Witness>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct Witness {
    generation: u64,
    global: usize,
    mask: usize,
    protos: [usize; 2],
}

                                                                             
                                                                               
fn mask_object() -> usize { &PROBE_MASK as *const u64 as usize }
fn identity8_mask_object() -> usize { &IDENTITY8_PROBE_MASK as *const u64 as usize }
pub(crate) fn settable_mask_object() -> usize { &SETTABLE_MASK as *const u64 as usize }

pub(crate) fn valid_settable_mask_object() -> bool {
    read_u64(settable_mask_object()) == Some(SETTABLE_PROTO_MASK)
}

                                                                        
                                                                 
fn live_lua_closure(cell: &[u8], white: u8) -> bool {
    cell.len() >= CLOSURE_PREFIX && cell[1] == 7 && cell[CLOSURE_IS_C] == 0
        && cell[2] & 0x0b != ((white ^ 3) & 3)
}

fn normal_game_mask_pointer(proto: usize) -> Option<usize> {
    if !plausible_ptr(proto) || read_u8(proto + 1) != Some(14) { return None; }
    let mask = read_ptr(proto.checked_add(PROTO_CAPABILITIES)?)?;
    (plausible_ptr(mask) && read_u64(mask) == Some(NORMAL_GAME_MASK)).then_some(mask)
}

pub(crate) fn owns_settable_proto(proto: usize) -> bool {
    plausible_ptr(proto)
        && read_u8(proto + 1) == Some(14)
        && read_u64(settable_mask_object()) == Some(SETTABLE_PROTO_MASK)
        && read_ptr(proto + PROTO_CAPABILITIES) == Some(settable_mask_object())
}

fn valid_witness(w: Witness, generation: u64, global: usize) -> bool {
    if w.generation != generation || w.global != global
        || w.protos[0] == w.protos[1] || !plausible_ptr(w.mask)
        || read_u64(w.mask) != Some(NORMAL_GAME_MASK) { return false; }
    w.protos.iter().all(|&proto| {
        read_u8(proto + 1) == Some(14)
            && read_ptr(proto + PROTO_CAPABILITIES) == Some(w.mask)
    })
}

pub(crate) fn game_mask_witness(witness_state: usize, generation: u64) -> Result<(), String> {
    let _global = read_ptr(witness_state + LS_GLOBAL).filter(|&p| plausible_ptr(p))
        .ok_or("global state is unavailable")?;
    {
        let cache = WITNESS_CACHE.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(witness) = *cache {
            // The witness only proves the capability mask object shared by the
            // current build. A valid witness from another Lua VM (the root VM
            // when executing on an actor child) is still authoritative.
            if witness.generation == generation
                && valid_witness(witness, generation, witness.global) {
                return Ok(());
            }
        }
    }
    let mut scan = ProgressiveGameMaskWitness::new(witness_state, generation)?;
    while !scan.step()? {}
    Ok(())
}

struct WitnessCandidate {
    proto: usize,
    page: usize,
    prior: usize,
    cell: usize,
    original: [u8; CLOSURE_PREFIX],
}

struct WitnessPage {
    address: usize,
    prior: usize,
    next: usize,
    header: [u8; GC_PAGE_HEADER],
    block: usize,
    count: usize,
    busy: usize,
    next_block: usize,
    occupied: usize,
}

impl WitnessPage {
    fn from_header(address: usize, prior: usize,
        header: [u8; GC_PAGE_HEADER]) -> Result<Self, String> {
        let p = |at: usize| usize::from_le_bytes(header[at..at + 8].try_into().unwrap());
        let n = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap()) as usize;
        let size = n(0x20);
        let block = n(0x24);
        let free_next = i32::from_le_bytes(header[0x30..0x34].try_into().unwrap()) as isize;
        let busy = n(0x34);
        if !plausible_ptr(address) || p(0) != prior
            || (p(8) != 0 && !plausible_ptr(p(8)))
            || !(GC_PAGE_HEADER..=MAX_GC_PAGE_BYTES).contains(&size)
            || !(0x10..=size - GC_PAGE_HEADER).contains(&block)
            || address.checked_add(size - 1).filter(|&end| plausible_ptr(end)).is_none()
            || free_next < -(block as isize)
            || free_next % block as isize != 0 {
            return Err("GC page layout changed".into());
        }
        let count = (size - GC_PAGE_HEADER) / block;
        let first = ((free_next + block as isize) / block as isize) as usize;
        if count > MAX_GC_PAGE_BLOCKS || first > count || busy > count - first {
            return Err("GC page occupancy is invalid".into());
        }
        Ok(Self { address, prior, next: p(8), header, block, count, busy,
            next_block: first, occupied: 0 })
    }

    fn unchanged(&self) -> bool {
        let mut header = [0u8; GC_PAGE_HEADER];
        read_raw(self.address, &mut header) && header[..0x38] == self.header[..0x38]
            && (self.prior == 0 || read_ptr(self.prior + 8) == Some(self.address))
    }
}

                                                                            
                                                                              
                                                                          
pub(crate) struct ProgressiveGameMaskWitness {
    lua_state: usize,
    generation: u64,
    global: usize,
    white: u8,
    head: usize,
    page: usize,
    prior: usize,
    pages: HashSet<usize>,
    seen_protos: HashSet<usize>,
    mask: usize,
    candidates: Vec<WitnessCandidate>,
    active_page: Option<WitnessPage>,
    restarts: u8,
    done: bool,
}

impl ProgressiveGameMaskWitness {
    pub(crate) fn new(lua_state: usize, generation: u64) -> Result<Self, String> {
        let global = read_ptr(lua_state + LS_GLOBAL).filter(|&p| plausible_ptr(p))
            .ok_or("global state is unavailable")?;
        if generation == 0 { return Err("DataModel generation is unavailable".into()); }
        let done = {
            let mut cache = WITNESS_CACHE.lock().unwrap_or_else(|poison| poison.into_inner());
            let valid = cache.is_some_and(|w| valid_witness(w, generation, global));
            if !valid { *cache = None; }
            valid
        };
        let (white, head) = if done {
                                                                 
            (0, 0)
        } else {
            (read_u8(global + 0x2a).ok_or("GC white marker is unreadable")? & 3,
                read_ptr(global + 0x330).ok_or("GC page list is unreadable")?)
        };
        Ok(Self { lua_state, generation, global, white, head,
            page: head, prior: 0, pages: HashSet::new(),
            seen_protos: HashSet::new(), mask: 0, candidates: Vec::new(),
            active_page: None, restarts: 0, done })
    }

    fn restart(&mut self, white: u8, head: usize) -> Result<(), String> {
        if self.restarts >= 3 {
            return Err("GC page list changed repeatedly during witness scan".into());
        }
        self.restarts += 1;
        self.white = white;
        self.head = head;
        self.page = head;
        self.prior = 0;
        self.pages.clear();
        self.seen_protos.clear();
        self.mask = 0;
        self.candidates.clear();
        self.active_page = None;
        Ok(())
    }

    fn load_page(&mut self) -> Result<(), String> {
        let page = self.page;
        if !plausible_ptr(page) || self.pages.len() >= MAX_PAGES || !self.pages.insert(page) {
            return Err("GC page list is invalid".into());
        }
        let mut header = [0u8; GC_PAGE_HEADER];
        if !read_raw(page, &mut header) { return Err("GC page header is unreadable".into()); }
        self.active_page = Some(WitnessPage::from_header(page, self.prior, header)?);
        Ok(())
    }

    fn candidate_still_live(&self, candidate: &WitnessCandidate) -> bool {
        let mut current = [0u8; CLOSURE_PREFIX];
        read_raw(candidate.cell, &mut current) && current == candidate.original
            && read_ptr(candidate.page) == Some(candidate.prior)
            && (candidate.prior != 0
                || read_ptr(self.global + 0x330) == Some(candidate.page))
            && (candidate.prior == 0
                || read_ptr(candidate.prior + 8) == Some(candidate.page))
    }

    fn finish(&mut self) -> Result<bool, String> {
        let witness = Witness { generation: self.generation, global: self.global,
            mask: self.mask, protos: [self.candidates[0].proto, self.candidates[1].proto] };
        if read_ptr(self.lua_state + LS_GLOBAL) != Some(self.global)
            || read_u8(self.global + 0x2a).map(|white| white & 3) != Some(self.white)
            || read_ptr(self.global + 0x330) != Some(self.head)
            || !self.candidates.iter().all(|candidate| self.candidate_still_live(candidate))
            || !valid_witness(witness, self.generation, self.global) {
            self.restart(self.white, self.head)?;
            return Ok(false);
        }
        *WITNESS_CACHE.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(witness);
        self.done = true;
        Ok(true)
    }

    pub(crate) fn step(&mut self) -> Result<bool, String> {
        if self.done { return Ok(true); }
        if read_ptr(self.lua_state + LS_GLOBAL) != Some(self.global) {
            return Err("global state changed during witness scan".into());
        }
        let white = read_u8(self.global + 0x2a)
            .ok_or("GC white marker is unreadable")? & 3;
        let head = read_ptr(self.global + 0x330).ok_or("GC page list is unreadable")?;
        if white != self.white || head != self.head {
            self.restart(white, head)?;
            return Ok(false);
        }
        if self.active_page.is_none() {
            if self.page == 0 {
                return Err("no two distinct live game Protos share the normal capability mask".into());
            }
            self.load_page()?;
            return Ok(false);
        }
        let mut page = self.active_page.take().unwrap();
        if !page.unchanged() {
            self.restart(white, head)?;
            return Ok(false);
        }
        // Read at most 64 object prefixes per scheduler tick. Even a 512 MiB
        // single-object page costs only a page header and a closure-sized prefix.
        for _ in 0..WITNESS_BLOCKS_PER_STEP {
            if page.next_block == page.count { break; }
            let cell = page.address + GC_PAGE_HEADER + page.next_block * page.block;
            page.next_block += 1;
            let mut original = [0u8; CLOSURE_PREFIX];
            let length = page.block.min(CLOSURE_PREFIX);
            if !read_raw(cell, &mut original[..length]) {
                return Err("GC page data is unreadable".into());
            }
            if original[1] == 0 { continue; }
            page.occupied += 1;
            if self.candidates.len() >= 2 || !live_lua_closure(&original[..length], white) {
                continue;
            }
            let proto = usize::from_le_bytes(original[CLOSURE_PROTO..CLOSURE_PROTO + 8].try_into().unwrap());
            if !plausible_ptr(proto) || !self.seen_protos.insert(proto) { continue; }
            let Some(mask_ptr) = normal_game_mask_pointer(proto) else { continue; };
            if self.mask == 0 { self.mask = mask_ptr; }
            if self.mask == mask_ptr {
                self.candidates.push(WitnessCandidate { proto, page: page.address,
                    prior: page.prior, cell, original });
            }
        }
        if !page.unchanged() {
            self.restart(white, head)?;
            return Ok(false);
        }
        if page.next_block != page.count {
            self.active_page = Some(page);
            return Ok(false);
        }
        if page.occupied != page.busy {
            return Err("GC page occupancy changed during scan".into());
        }
        self.prior = page.address;
        self.page = page.next;
        if self.candidates.len() >= 2 { return self.finish(); }
        Ok(false)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LoadedProto {
    pub(crate) address: usize,
    pub(crate) constants: usize,
    pub(crate) code: usize,
    pub(crate) sizecode: usize,
    pub(crate) sizek: usize,
}

                                                                          
                                                                      
pub(crate) struct LoadedProtoWalker {
    pending: Vec<usize>,
    seen: HashSet<usize>,
    details: Vec<LoadedProto>,
}

impl LoadedProtoWalker {
pub(crate) fn new(lua_state: usize, function_slot: usize,
    owned_only: bool) -> Result<Self, String> {
    let closure = read_ptr(function_slot).filter(|&p| plausible_ptr(p))
        .ok_or("loaded closure is unreadable")?;
                                                                           
                                                                             
    let mut closure_head = [0u8; 0x20];
    if !read_raw(closure, &mut closure_head) {
        return Err("loaded closure is unreadable".into());
    }
    if closure_head[1] != 7 || closure_head[3] != 0 {
        return Err("loaded object is not a Luau closure".into());
    }
    if owned_only {
        let executor_env = read_ptr(lua_state + LS_GLOBALS).filter(|&p| plausible_ptr(p))
            .ok_or("executor global table is unreadable")?;
        let owner = usize::from_le_bytes(closure_head[0x10..0x18].try_into().unwrap());
        if owner != executor_env && !crate::env_native::is_executor_environment(owner) {
            return Err("freshly loaded closure is not owned by the executor environment".into());
        }
    }
    let root = usize::from_le_bytes(closure_head[0x18..0x20].try_into().unwrap());
    let root = Some(root).filter(|&p| plausible_ptr(p))
        .ok_or("loaded Proto is unreadable")?;
    Ok(Self { pending: vec![root], seen: HashSet::new(), details: Vec::new() })
}

                                                                             
pub(crate) fn step(&mut self, max_protos: usize) -> Result<bool, String> {
    for _ in 0..max_protos {
        let Some(proto) = self.pending.pop() else { return Ok(true); };
        // Optimized Luau can share an identical child Proto between parents or
        // sibling slots. A repeated node is a DAG edge, not a cycle; the seen
        // set still guarantees bounded traversal and single tagging.
        if !self.seen.insert(proto) { continue; }
        let mut head = [0u8; PROTO_SIZECODE + 4];
        if self.seen.len() > MAX_PROTOS || !read_raw(proto, &mut head)
            || head[1] != 14
            || usize::from_le_bytes(head[PROTO_CAPABILITIES..PROTO_CAPABILITIES + 8]
                .try_into().unwrap()) != 0 {
            return Err("loaded Proto graph is invalid or already security-tagged".into());
        }
        self.details.push(LoadedProto {
            address: proto,
            constants: usize::from_le_bytes(head[PROTO_CONSTANTS..PROTO_CONSTANTS + 8]
                .try_into().unwrap()),
            code: usize::from_le_bytes(head[PROTO_CODE..PROTO_CODE + 8]
                .try_into().unwrap()),
            sizecode: u32::from_le_bytes(head[PROTO_SIZECODE..PROTO_SIZECODE + 4]
                .try_into().unwrap()) as usize,
            sizek: u32::from_le_bytes(head[PROTO_SIZEK..PROTO_SIZEK + 4]
                .try_into().unwrap()) as usize,
        });
        let count = u32::from_le_bytes(head[PROTO_SIZEP..PROTO_SIZEP + 4]
            .try_into().unwrap()) as usize;
        if count > MAX_CHILDREN || count + self.seen.len() + self.pending.len() > MAX_PROTOS {
            return Err("loaded Proto graph exceeds probe bounds".into());
        }
        if count == 0 { continue; }
        let array = usize::from_le_bytes(head[PROTO_CHILDREN..PROTO_CHILDREN + 8]
            .try_into().unwrap());
        let array = Some(array).filter(|&p| plausible_ptr(p))
            .ok_or("Proto child array is unreadable")?;
        let length = count * 8;
        if array.checked_add(length - 1).filter(|&end| plausible_ptr(end)).is_none() {
            return Err("Proto child array is unreadable".into());
        }
        let mut children = vec![0u8; length];
        if !read_raw(array, &mut children) {
            return Err("Proto child pointer is unreadable".into());
        }
        for cell in children.chunks_exact(8) {
            let child = usize::from_le_bytes(cell.try_into().unwrap());
            let child = Some(child).filter(|&p| plausible_ptr(p))
                .ok_or("Proto child pointer is unreadable")?;
            self.pending.push(child);
        }
    }
    Ok(self.pending.is_empty())
}

pub(crate) fn into_details(self) -> Result<Vec<LoadedProto>, String> {
    if !self.pending.is_empty() { return Err("loaded Proto graph is incomplete".into()); }
    Ok(self.details)
}
}

pub(crate) fn loaded_proto_details(lua_state: usize, function_slot: usize,
    owned_only: bool) -> Result<Vec<LoadedProto>, String> {
    let mut walker = LoadedProtoWalker::new(lua_state, function_slot, owned_only)?;
    while !walker.step(MAX_PROTOS)? {}
    walker.into_details()
}

pub(crate) fn loaded_protos(lua_state: usize, function_slot: usize,
    owned_only: bool) -> Result<Vec<usize>, String> {
    Ok(loaded_proto_details(lua_state, function_slot, owned_only)?
        .into_iter().map(|proto| proto.address).collect())
}

                                                                        
                                                                               
                                                                             
                                                                           
pub(crate) fn tag_owned_loaded_protos(lua_state: usize, generation: u64,
    protos: &[usize]) -> Result<(), String> {
    if !valid_settable_mask_object() {
        return Err("DLL capability-mask object is invalid".into());
    }
    game_mask_witness(lua_state, generation)?;
    let mut changed = Vec::with_capacity(protos.len());
    for &proto in protos {
        changed.push(proto);
                                                                          
                                                                           
                                                                          
        if !write_ptr(proto + PROTO_CAPABILITIES, settable_mask_object()) {
            let mut restored = true;
            for address in changed.iter().rev() {
                restored &= write_ptr(address + PROTO_CAPABILITIES, 0);
            }
            return Err(if restored {
                "could not tag loaded source Proto".into()
            } else {
                "could not tag loaded source Proto or roll back its tags".into()
            });
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Temporary { identity_two: bool },
    TemporaryTlsIdentity8,
    PersistentBootstrap,
    PersistentUser,
}

impl Kind {
    fn owned_only(self) -> bool {
        !matches!(self, Self::Temporary { .. } | Self::TemporaryTlsIdentity8)
    }
}

pub(crate) struct Scope {
    extra_identity_address: usize,
    original_identity: u32,
    identity_changed: bool,
    extra_mask_address: usize,
    original_thread_mask: u64,
    thread_changed: bool,
    context_restored: bool,
    changed_protos: Vec<usize>,
    active: bool,
}

impl Scope {
    pub(crate) fn begin(lua_state: usize, extra: usize,
        generation: u64, function_slot: usize, kind: Kind,
        witness_state: usize) -> Result<Self, String> {
        if read_ptr(lua_state + LS_EXTRA_SPACE) != Some(extra) || !plausible_ptr(extra) {
            return Err("guest extra space changed".into());
        }
        let original_identity = read_u32(extra + EXTRA_IDENTITY)
            .ok_or("thread identity is unreadable")?;
        if original_identity != 0 && identity_mask(original_identity).is_none() {
            return Err("guest identity is invalid".into());
        }
        let original_thread_mask = read_u64(extra + EXTRA_CAPABILITIES).ok_or("thread mask is unreadable")?;
        let selected_mask = if matches!(kind, Kind::TemporaryTlsIdentity8) {
            identity8_mask_object()
        } else if matches!(kind, Kind::PersistentBootstrap | Kind::PersistentUser) {
            settable_mask_object()
        } else { mask_object() };
        let selected_value = if matches!(kind, Kind::TemporaryTlsIdentity8) {
            IDENTITY8_MASK
        } else if matches!(kind, Kind::PersistentBootstrap | Kind::PersistentUser) {
            SETTABLE_PROTO_MASK
        } else { NORMAL_GAME_MASK };
        if read_u64(selected_mask) != Some(selected_value) {
            return Err("DLL capability-mask object is invalid".into());
        }
        game_mask_witness(witness_state, generation)?;
        let protos = loaded_protos(lua_state, function_slot, kind.owned_only())?;
        let mut scope = Self {
            extra_identity_address: extra + EXTRA_IDENTITY,
            original_identity,
            identity_changed: false,
            extra_mask_address: extra + EXTRA_CAPABILITIES,
            original_thread_mask,
            thread_changed: false,
            context_restored: false,
            changed_protos: Vec::new(),
            active: true,
        };
        for proto in protos {
            scope.changed_protos.push(proto);
                                                                            
                                                                               
                                                                      
            if !write_ptr(proto + PROTO_CAPABILITIES, selected_mask)
                || (!matches!(kind, Kind::PersistentBootstrap)
                    && read_ptr(proto + PROTO_CAPABILITIES) != Some(selected_mask)) {
                let rollback = scope.restore().err().unwrap_or_default();
                return Err(format!("could not tag loaded Proto; {rollback}"));
            }
        }
        if !matches!(kind, Kind::PersistentBootstrap) {
            scope.thread_changed = true;
            let thread_value = if matches!(kind, Kind::PersistentUser) {
                NORMAL_GAME_MASK
            } else { selected_value };
            if !write_u64(scope.extra_mask_address, thread_value)
                || read_u64(scope.extra_mask_address) != Some(thread_value) {
                let rollback = scope.restore().err().unwrap_or_default();
                return Err(format!("could not set the temporary thread mask; {rollback}"));
            }
        }
        if matches!(kind, Kind::Temporary { identity_two: true }
            | Kind::PersistentUser | Kind::TemporaryTlsIdentity8) {
                                                                            
                                                                          
                                                      
            let identity = if matches!(kind, Kind::TemporaryTlsIdentity8) { 8 } else { 2 };
            scope.identity_changed = true;
            if !write_u32(scope.extra_identity_address, identity)
                || read_u32(scope.extra_identity_address) != Some(identity) {
                let rollback = scope.restore().err().unwrap_or_default();
                return Err(format!("could not set temporary identity {identity}; {rollback}"));
            }
        }
        Ok(scope)
    }

    pub(crate) fn restore_context(&mut self) -> Result<(), String> {
        if self.context_restored { return Ok(()); }
        let mut good = true;
        if self.identity_changed {
            good &= write_u32(self.extra_identity_address, self.original_identity);
            good &= read_u32(self.extra_identity_address) == Some(self.original_identity);
        }
        if self.thread_changed {
            good &= write_u64(self.extra_mask_address, self.original_thread_mask);
        }
        good &= read_u64(self.extra_mask_address) == Some(self.original_thread_mask);
        if good {
            self.context_restored = true;
            Ok(())
        } else {
            Err("temporary thread identity or mask could not be restored".into())
        }
    }

    pub(crate) fn commit_protos(&mut self) -> Result<(), String> {
        self.restore_context()?;
        self.active = false;
        Ok(())
    }

    pub(crate) fn restore(&mut self) -> Result<(), String> {
        if !self.active { return Ok(()); }
        let mut good = self.restore_context().is_ok();
        for proto in self.changed_protos.iter().rev() {
            good &= write_ptr(proto + PROTO_CAPABILITIES, 0);
            good &= read_ptr(proto + PROTO_CAPABILITIES) == Some(0);
        }
        if good {
            self.active = false;
            Ok(())
        } else {
            Err("temporary capability fields could not all be restored".into())
        }
    }
}

impl Drop for Scope {
    fn drop(&mut self) { let _ = self.restore(); }
}

                                                                        
                                                                           
                                                                       
                                                                       
                                                                     
pub(crate) struct TlsIdentity8Scope {
    context: usize,
    saved: [u8; 0x38],
    active: bool,
}

impl TlsIdentity8Scope {
    pub(crate) fn begin(lua_state: usize, extra: usize, image_base: usize) -> Result<Self, String> {
        Self::begin_expected_tls(lua_state, extra, image_base, TLS_CONTEXT_DEFAULT_MASK)
    }

    fn begin_expected_tls(lua_state: usize, extra: usize, image_base: usize,
        expected_prior_mask: u64) -> Result<Self, String> {
        if crate::memory::target() != -1 { return Err("TLS probe requires a local runtime".into()); }
        if read_ptr(lua_state + LS_EXTRA_SPACE) != Some(extra)
            || read_u32(extra + EXTRA_IDENTITY) != Some(8)
            || read_u64(extra + EXTRA_CAPABILITIES) != Some(IDENTITY8_MASK) {
            return Err("identity-8 Lua context is not active".into());
        }
        let registration = image_base + TLS_CONTEXT_REGISTRATION_RVA;
        if read_ptr(registration) != Some(image_base + TLS_CONTEXT_INIT_RVA) {
            return Err("current-build TLS context registration changed".into());
        }
        for (index, expected) in IDENTITY_BITS.iter().enumerate() {
            if read_u64(image_base + IDENTITY_CAPABILITY_TABLE_RVA + (index + 1) * 8)
                != Some(*expected) {
                return Err("current-build identity-8 capability mapping changed".into());
            }
        }
        let _ = IDENTITY8_LOW_BITS;
        let mut prologue = [0u8; 5];
        if !read_raw(image_base + TLS_CONTEXT_FROM_L_RVA, &mut prologue)
            || prologue != [0x55, 0x48, 0x89, 0xe5, 0x53] {
            return Err("current-build TLS context setter changed".into());
        }
        if !read_raw(image_base + TLS_CONTEXT_GET_RVA, &mut prologue)
            || prologue != [0x55, 0x48, 0x89, 0xe5, 0x41] {
            return Err("current-build TLS context getter changed".into());
        }
        let context = crate::exec::with_guest_fs(|| {
            guard::guarded(|| unsafe {
                let get: unsafe extern "sysv64" fn(usize, i32) -> usize =
                    core::mem::transmute(image_base + TLS_CONTEXT_GET_RVA);
                get(registration, 1)
            }, |_| 0usize)
        });
        if !plausible_ptr(context) { return Err("TLS context is unavailable".into()); }
        let mut saved = [0u8; 0x38];
        if !read_raw(context, &mut saved) { return Err("TLS context snapshot failed".into()); }
        if u64::from_le_bytes(saved[0x28..0x30].try_into().unwrap()) != expected_prior_mask
            || u64::from_le_bytes(saved[0x30..0x38].try_into().unwrap()) != 0 {
            return Err(format!("TLS context has an unexpected prior mask (expected {expected_prior_mask:#018x})"));
        }
        let mut engine_save = [0u8; 0x38];
        let called = crate::exec::with_guest_fs(|| {
            guard::guarded(|| unsafe {
                let set: unsafe extern "sysv64" fn(*mut u8, usize) =
                    core::mem::transmute(image_base + TLS_CONTEXT_FROM_L_RVA);
                set(engine_save.as_mut_ptr(), lua_state);
                true
            }, |_| false)
        });
        let mut scope = Self { context, saved, active: true };
        if !called {
            let rollback = scope.restore().err().unwrap_or_default();
            return Err(format!("engine TLS setter faulted; {rollback}"));
        }
        if usize::from_le_bytes(engine_save[..8].try_into().unwrap()) != context
            || engine_save[8..0x18] != saved[..0x10]
            || engine_save[0x18..0x20] != saved[0x10..0x18]
            || engine_save[0x20..0x28] != saved[0x28..0x30]
            || engine_save[0x28..0x30] != saved[0x18..0x20]
            || engine_save[0x30] != saved[0x20]
            || read_u64(context + 0x28) != Some(IDENTITY8_MASK)
            || read_u64(context + 0x30) != Some(0) {
            let rollback = scope.restore().err().unwrap_or_default();
            return Err(format!("engine TLS context did not match identity 8; {rollback}"));
        }
        Ok(scope)
    }

    pub(crate) fn restore(&mut self) -> Result<(), String> {
        if !self.active { return Ok(()); }
        let context = self.context;
        let saved = &self.saved;
        let mut good = crate::memory::write_raw(context, &saved[..0x20]);
        good &= crate::memory::write_raw(context + 0x20, &saved[0x20..0x21]);
        good &= write_u64(context + 0x28,
            u64::from_le_bytes(saved[0x28..0x30].try_into().unwrap()));
        good &= write_u64(context + 0x30, 0);
        if !good { return Err("engine TLS context restoration failed".into()); }
        let mut readback = [0u8; 0x38];
        if !read_raw(context, &mut readback)
            || readback[..0x21] != saved[..0x21]
            || readback[0x28..0x38] != saved[0x28..0x38] {
            return Err("engine TLS context restoration readback failed".into());
        }
        self.active = false;
        Ok(())
    }
}

impl Drop for TlsIdentity8Scope {
    fn drop(&mut self) { let _ = self.restore(); }
}

                                                                                
                                                                               
                                                                               
                                                                           
                                                                              
pub(crate) struct DeferredIdentity8Scope {
    extra: usize,
    original_identity: u32,
    original_mask: u64,
    tls: Option<TlsIdentity8Scope>,
    active: bool,
}

impl DeferredIdentity8Scope {
    pub(crate) fn begin(lua_state: usize, extra: usize, image_base: usize) -> Result<Self, String> {
        if read_ptr(lua_state + LS_EXTRA_SPACE) != Some(extra) || !plausible_ptr(extra) {
            return Err("deferred callback extra space changed".into());
        }
        let original_identity = read_u32(extra + EXTRA_IDENTITY)
            .ok_or("deferred callback identity is unreadable")?;
        let original_mask = read_u64(extra + EXTRA_CAPABILITIES)
            .ok_or("deferred callback mask is unreadable")?;
        if original_identity != 0
            || !matches!(original_mask, 0 | NORMAL_GAME_MASK | TLS_CONTEXT_DEFAULT_MASK) {
            return Err("deferred callback is not in the expected identity-0 context".into());
        }
        let mut scope = Self {
            extra, original_identity, original_mask, tls: None, active: true,
        };
        if !write_u32(extra + EXTRA_IDENTITY, 8)
            || !write_u64(extra + EXTRA_CAPABILITIES, IDENTITY8_MASK)
            || read_u32(extra + EXTRA_IDENTITY) != Some(8)
            || read_u64(extra + EXTRA_CAPABILITIES) != Some(IDENTITY8_MASK) {
            let rollback = scope.restore().err().unwrap_or_default();
            return Err(format!("deferred callback identity fields could not be set; {rollback}"));
        }
                                                                         
                                                                          
                                                                            
        let expected_tls = original_mask & !0xff;
        match TlsIdentity8Scope::begin_expected_tls(lua_state, extra, image_base, expected_tls) {
            Ok(tls) => scope.tls = Some(tls),
            Err(reason) => {
                let rollback = scope.restore().err().unwrap_or_default();
                return Err(format!("deferred callback TLS context could not be set: {reason}; {rollback}"));
            }
        }
        Ok(scope)
    }

    pub(crate) fn restore(&mut self) -> Result<(), String> {
        if !self.active { return Ok(()); }
        let tls = self.tls.as_mut().map(|scope| scope.restore());
        let fields = write_u32(self.extra + EXTRA_IDENTITY, self.original_identity)
            && write_u64(self.extra + EXTRA_CAPABILITIES, self.original_mask)
            && read_u32(self.extra + EXTRA_IDENTITY) == Some(self.original_identity)
            && read_u64(self.extra + EXTRA_CAPABILITIES) == Some(self.original_mask);
        if !fields || tls.is_some_and(|result| result.is_err()) {
            return Err("deferred callback identity or TLS restoration failed".into());
        }
        self.active = false;
        Ok(())
    }
}

impl Drop for DeferredIdentity8Scope {
    fn drop(&mut self) { let _ = self.restore(); }
}

                                                                             
                                                                               
                                                                              
                                                                  
pub(crate) struct IdentitySetScope {
    lua_state: usize,
    extra: usize,
    image_base: usize,
    generation: u64,
    original_tls: Option<(usize, [u8; 0x38])>,
}

impl IdentitySetScope {
    pub(crate) fn new(lua_state: usize, extra: usize, image_base: usize,
        generation: u64) -> Self {
        Self { lua_state, extra, image_base, generation, original_tls: None }
    }

    pub(crate) fn lua_state(&self) -> usize { self.lua_state }

    pub(crate) fn tag_loaded_source(&self, lua_state: usize,
        protos: &[usize]) -> Result<(), String> {
        if lua_state != self.lua_state
            || read_ptr(lua_state + LS_EXTRA_SPACE) != Some(self.extra) {
            return Err("loaded source is not on the active executor thread".into());
        }
        tag_owned_loaded_protos(lua_state, self.generation, protos)
    }

    fn verify_build(&self) -> Result<(), String> {
        if crate::memory::target() != -1 { return Err("identity setter requires a local runtime".into()); }
        let image = self.image_base;
        if read_ptr(image + TLS_CONTEXT_REGISTRATION_RVA) != Some(image + TLS_CONTEXT_INIT_RVA) {
            return Err("current-build TLS context registration changed".into());
        }
        for (index, bits) in IDENTITY_BITS.iter().enumerate() {
            if read_u64(image + IDENTITY_CAPABILITY_TABLE_RVA + (index + 1) * 8) != Some(*bits) {
                return Err("current-build identity capability table changed".into());
            }
        }
        let mut actual = [0u8; 5];
        if !read_raw(image + TLS_CONTEXT_GET_RVA, &mut actual)
            || actual != [0x55, 0x48, 0x89, 0xe5, 0x41] {
            return Err("current-build TLS context getter changed".into());
        }
        if !read_raw(image + TLS_CONTEXT_FROM_L_RVA, &mut actual)
            || actual != [0x55, 0x48, 0x89, 0xe5, 0x53] {
            return Err("current-build TLS context setter changed".into());
        }
        Ok(())
    }

    fn current_tls(&self) -> Result<(usize, [u8; 0x38]), String> {
        let image = self.image_base;
        let registration = image + TLS_CONTEXT_REGISTRATION_RVA;
        let context = crate::exec::with_guest_fs(|| {
            guard::guarded(|| unsafe {
                let get: unsafe extern "sysv64" fn(usize, i32) -> usize =
                    core::mem::transmute(image + TLS_CONTEXT_GET_RVA);
                get(registration, 1)
            }, |_| 0usize)
        });
        if !plausible_ptr(context) { return Err("engine TLS identity context is unavailable".into()); }
        let mut saved = [0u8; 0x38];
        if !read_raw(context, &mut saved) { return Err("engine TLS context is unreadable".into()); }
        Ok((context, saved))
    }

    fn restore_tls(context: usize, saved: &[u8; 0x38]) -> Result<(), String> {
        let mut good = crate::memory::write_raw(context, &saved[..0x20]);
        good &= crate::memory::write_raw(context + 0x20, &saved[0x20..0x21]);
        good &= write_u64(context + 0x28,
            u64::from_le_bytes(saved[0x28..0x30].try_into().unwrap()));
        good &= write_u64(context + 0x30,
            u64::from_le_bytes(saved[0x30..0x38].try_into().unwrap()));
        let mut actual = [0u8; 0x38];
        good &= read_raw(context, &mut actual)
            && actual[..0x21] == saved[..0x21]
            && actual[0x28..0x38] == saved[0x28..0x38];
        if good { Ok(()) } else { Err("engine TLS identity context could not be restored".into()) }
    }

    pub(crate) fn set(&mut self, lua_state: usize, identity: u32) -> Result<(), String> {
        let Some(target_mask) = identity_mask(identity) else {
            return Err("identity must be 0 or an integer from 2 to 8".into());
        };
        if lua_state != self.lua_state {
            return Err("identity setter requires the active executor thread".into());
        }
        self.verify_build()?;
        if read_ptr(lua_state + LS_EXTRA_SPACE) != Some(self.extra) {
            return Err("guest extra space changed during identity setter".into());
        }
        let prior_identity = read_u32(self.extra + EXTRA_IDENTITY)
            .ok_or("guest identity is unreadable")?;
        let prior_mask = read_u64(self.extra + EXTRA_CAPABILITIES)
            .ok_or("guest capability mask is unreadable")?;
        if identity_mask(prior_identity) != Some(prior_mask) {
            return Err("active guest identity context is inconsistent".into());
        }
        let (context, previous_tls) = self.current_tls()?;
        if let Some((original_context, _)) = &self.original_tls {
            if *original_context != context { return Err("engine TLS context changed during pcall".into()); }
        } else {
            let observed = u64::from_le_bytes(previous_tls[0x28..0x30].try_into().unwrap());
            if prior_identity != 2 || !initial_identity_two_tls_mask(observed) {
                return Err(format!(
                    "engine TLS identity-2 context has unexpected mask {observed:#018x} \
                     (expected 0x0000000000000000, {NORMAL_GAME_MASK:#018x}, or {TLS_CONTEXT_DEFAULT_MASK:#018x})"
                ));
            }
        }
                                                                                 
                                                                                 
        if self.original_tls.is_none() {
            self.original_tls = Some((context, previous_tls));
        }
        let result = (|| -> Result<(), String> {
            if !write_u32(self.extra + EXTRA_IDENTITY, identity)
                || !write_u64(self.extra + EXTRA_CAPABILITIES, target_mask)
                || read_u32(self.extra + EXTRA_IDENTITY) != Some(identity)
                || read_u64(self.extra + EXTRA_CAPABILITIES) != Some(target_mask) {
                return Err("guest identity fields could not be updated".into());
            }
            let mut engine_save = [0u8; 0x38];
            let image = self.image_base;
            let called = crate::exec::with_guest_fs(|| {
                guard::guarded(|| unsafe {
                    let set: unsafe extern "sysv64" fn(*mut u8, usize) =
                        core::mem::transmute(image + TLS_CONTEXT_FROM_L_RVA);
                    set(engine_save.as_mut_ptr(), lua_state);
                    true
                }, |_| false)
            });
            if !called { return Err("engine TLS identity setter faulted".into()); }
            let resulting_tls_mask = read_u64(context + 0x28);
            let tls_mask_matches = resulting_tls_mask == Some(target_mask)
                || ((identity == 0 || identity == 2)
                    && resulting_tls_mask == Some(TLS_CONTEXT_DEFAULT_MASK));
            if usize::from_le_bytes(engine_save[..8].try_into().unwrap()) != context
                || engine_save[8..0x18] != previous_tls[..0x10]
                || engine_save[0x18..0x20] != previous_tls[0x10..0x18]
                || engine_save[0x20..0x28] != previous_tls[0x28..0x30]
                || engine_save[0x28..0x30] != previous_tls[0x18..0x20]
                || engine_save[0x30] != previous_tls[0x20]
                || !tls_mask_matches
                || read_u64(context + 0x30) != Some(0) {
                return Err("engine TLS identity readback did not match".into());
            }
            Ok(())
        })();
        if let Err(reason) = result {
            let tls_rollback = Self::restore_tls(context, &previous_tls);
            let fields_rollback = write_u32(self.extra + EXTRA_IDENTITY, prior_identity)
                && write_u64(self.extra + EXTRA_CAPABILITIES, prior_mask)
                && read_u32(self.extra + EXTRA_IDENTITY) == Some(prior_identity)
                && read_u64(self.extra + EXTRA_CAPABILITIES) == Some(prior_mask);
            if tls_rollback.is_err() || !fields_rollback {
                return Err(format!("{reason}; identity rollback failed"));
            }
            return Err(reason);
        }
        Ok(())
    }

    pub(crate) fn restore(&mut self) -> Result<(), String> {
        let Some((context, saved)) = &self.original_tls else { return Ok(()); };
        Self::restore_tls(*context, saved)?;
        self.original_tls = None;
        Ok(())
    }
}

impl Drop for IdentitySetScope {
    fn drop(&mut self) { let _ = self.restore(); }
}

fn identity_mask(identity: u32) -> Option<u64> {
    if identity == 0 { return Some(NORMAL_GAME_MASK); }
    if (2..=8).contains(&identity) {
        return Some(NORMAL_GAME_MASK | IDENTITY_BITS[(identity - 2) as usize]);
    }
    None
}

pub(crate) fn set_current_identity(lua_state: usize, image_base: usize, identity: u32) -> Result<(), String> {
    let Some(target_mask) = identity_mask(identity) else {
        return Err("identity must be 0 or an integer from 2 to 8".into());
    };
    let extra = read_ptr(lua_state + LS_EXTRA_SPACE).filter(|&p| plausible_ptr(p))
        .ok_or("guest extra space is unreadable")?;
    let scope = IdentitySetScope {
        lua_state, extra, image_base, generation: 0, original_tls: None,
    };
    scope.verify_build()?;
    let prior_identity = read_u32(extra + EXTRA_IDENTITY).ok_or("guest identity is unreadable")?;
    let prior_mask = read_u64(extra + EXTRA_CAPABILITIES).ok_or("guest capability mask is unreadable")?;
    if identity_mask(prior_identity) != Some(prior_mask) {
        return Err("active guest identity context is inconsistent".into());
    }
    let (context, previous_tls) = scope.current_tls()?;
    let _observed = u64::from_le_bytes(previous_tls[0x28..0x30].try_into().unwrap());
    let result = (|| -> Result<(), String> {
        if !write_u32(extra + EXTRA_IDENTITY, identity)
            || !write_u64(extra + EXTRA_CAPABILITIES, target_mask)
            || read_u32(extra + EXTRA_IDENTITY) != Some(identity)
            || read_u64(extra + EXTRA_CAPABILITIES) != Some(target_mask) {
            return Err("guest identity fields could not be updated".into());
        }
        let mut engine_save = [0u8; 0x38];
        let called = crate::exec::with_guest_fs(|| {
            guard::guarded(|| unsafe {
                let set: unsafe extern "sysv64" fn(*mut u8, usize) =
                    core::mem::transmute(image_base + TLS_CONTEXT_FROM_L_RVA);
                set(engine_save.as_mut_ptr(), lua_state);
                true
            }, |_| false)
        });
        if !called { return Err("engine TLS identity setter faulted".into()); }
        let resulting_tls_mask = read_u64(context + 0x28);
        let tls_mask_matches = resulting_tls_mask == Some(target_mask)
            || ((identity == 0 || identity == 2)
                && resulting_tls_mask == Some(TLS_CONTEXT_DEFAULT_MASK));
        if usize::from_le_bytes(engine_save[..8].try_into().unwrap()) != context
            || engine_save[8..0x18] != previous_tls[..0x10]
            || engine_save[0x18..0x20] != previous_tls[0x10..0x18]
            || engine_save[0x20..0x28] != previous_tls[0x28..0x30]
            || engine_save[0x28..0x30] != previous_tls[0x18..0x20]
            || engine_save[0x30] != previous_tls[0x20]
            || !tls_mask_matches
            || read_u64(context + 0x30) != Some(0) {
            return Err("engine TLS identity readback did not match".into());
        }
        Ok(())
    })();
    if let Err(reason) = result {
        let tls_rollback = IdentitySetScope::restore_tls(context, &previous_tls);
        let fields_rollback = write_u32(extra + EXTRA_IDENTITY, prior_identity)
            && write_u64(extra + EXTRA_CAPABILITIES, prior_mask)
            && read_u32(extra + EXTRA_IDENTITY) == Some(prior_identity)
            && read_u64(extra + EXTRA_CAPABILITIES) == Some(prior_mask);
        if tls_rollback.is_err() || !fields_rollback {
            return Err(format!("{reason}; identity rollback failed"));
        }
        return Err(reason);
    }
    Ok(())
}

            
                            
                 

           
                                                         
                                   
                                                                            
         
                                        
                                                                        
     

           
                                                     
                                                                 
                                                                         
                                                                
                                                          
     

           
                                                                  
                                                        
                                                         
                                                          
                                                                            
                                                                                     
                                                
                                                                          
                                                                                
                                                
                       
                                                                                     
                                                       
                                                                                                    
                                          
                                            
                                          
                                         
                                                     
                                     
                                                               
     

           
                                                            
                                              
                                               
                                                
                          
                                                             
                                                               
         
                                             
                                                                 
                                                                 
                                                                    
                                                              
                                                                                    
                                         
                         
                             
                                      
                                                                   
         
                                                
                                                                                      
                                                       
                                       
                                                                        
                                      
                                                                                  
                                 
                               
                                                                            
                                               
                         
                                                                                        
                                               
                                        
                         
                                          
                                                                             
                                                                         
                                                
                                                                           
                                                                       
                                                                                                
                                                                        
     
 
