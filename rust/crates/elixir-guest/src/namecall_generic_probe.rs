                                                                              
   
                                                                         
                                                                            
                                                                            
                                                                           

use crate::bytecode::has_aux_word;
use crate::capability_probe::{game_mask_witness, loaded_proto_details, LoadedProto,
    LoadedProtoWalker, ProgressiveGameMaskWitness};
use crate::layout::{lua::OPCODE_CANONICAL_COUNT, TAG_STRING, TVALUE_STRIDE, TVALUE_TAG};
use crate::memory::{plausible_ptr, read_raw, read_u32, read_u8, target, write_raw};
use std::time::{Duration, Instant};

const WIRE_TO_RUNTIME_RVA: usize = 0x7A6_228;
const RUNTIME_TO_CANONICAL_RVA: usize = 0x7A6_328;
const RUNTIME_MAP_FNV64: u64 = 0xc310_c52d_17d7_50f1;
const MAX_CODE_WORDS: usize = 16_777_216;
const MAX_TOTAL_CODE_WORDS: usize = 16_777_216;
const MAX_CHANGES: usize = 4_194_304;
const MAX_CONSTANTS: usize = 16_777_216;
const MAX_CONSTANT_SPAN_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParsedCall {
    word: u32,
    original_instruction: u32,
    original_aux: u32,
}

struct ProtoPatch {
    code_address: usize,
    calls: Vec<ParsedCall>,
    applied: usize,
}

fn fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64,
        |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3))
}

fn current_build_map(image_base: usize) -> Result<[u8; 256], String> {
    let mut map = [0u8; 256];
    if !read_raw(image_base + RUNTIME_TO_CANONICAL_RVA, &mut map)
        || fnv64(&map) != RUNTIME_MAP_FNV64
        || map[0x6f] != 85 || map[0x55] != 20
        || map[0xa3] != 21 || map[0x96] != 87
        || read_u8(image_base + WIRE_TO_RUNTIME_RVA + 0xbc) != Some(0x55) {
        return Err("current-build NAMECALL opcode mapping changed".into());
    }
    Ok(map)
}

fn parse_direct_namecalls(code: &[u8], map: &[u8; 256]) -> Result<Vec<ParsedCall>, String> {
    if code.is_empty() || code.len() % 4 != 0 || code.len() / 4 > MAX_CODE_WORDS {
        return Err("Proto instruction array is outside diagnostic bounds".into());
    }
    let words = code.len() / 4;
    let mut at = 0usize;
    let mut result = Vec::new();
    while at < words {
        let start = at * 4;
        let opcode = code[start];
        let canonical = map[opcode as usize];
        if u16::from(canonical) >= OPCODE_CANONICAL_COUNT {
            return Err(format!("Proto contains invalid runtime opcode {opcode:#x}"));
        }
        let width = if has_aux_word(canonical) { 2 } else { 1 };
        if at + width > words { return Err("Proto instruction has no AUX word".into()); }
        if opcode == 0x6f {
            if at + 2 >= words || !matches!(code[(at + 2) * 4], 0xa3 | 0x96) {
                return Err("direct NAMECALL is not followed by a verified CALL".into());
            }
            let word = u32::try_from(at).map_err(|_| "Proto instruction offset is outside bounds")?;
            result.push(ParsedCall {
                word,
                original_instruction: u32::from_le_bytes(code[start..start + 4].try_into().unwrap()),
                original_aux: u32::from_le_bytes(code[start + 4..start + 8].try_into().unwrap()),
            });
            if result.len() > MAX_CHANGES { return Err("too many direct NAMECALLs".into()); }
        }
        at += width;
    }
    Ok(result)
}

fn call_bytes(instruction: u32, aux: u32) -> [u8; 8] {
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&instruction.to_le_bytes());
    bytes[4..].copy_from_slice(&aux.to_le_bytes());
    bytes
}

fn original_call_bytes(call: ParsedCall) -> [u8; 8] {
    call_bytes(call.original_instruction, call.original_aux)
}

fn lowered_call_bytes(call: ParsedCall) -> [u8; 8] {
    call_bytes((call.original_instruction & !0xff) | 0x55, call.original_aux & 0xffff)
}

fn call_address(patch: &ProtoPatch, call: ParsedCall) -> Option<usize> {
    let offset = (call.word as usize).checked_mul(4)?;
    let address = patch.code_address.checked_add(offset)?;
    address.checked_add(7).filter(|&end| plausible_ptr(end)).map(|_| address)
}

fn apply_patch(patch: &mut ProtoPatch) -> bool {
    while patch.applied < patch.calls.len() {
        let index = patch.applied;
        let call = patch.calls[index];
        let Some(address) = call_address(patch, call) else { return false; };
        let original = original_call_bytes(call);
        let mut current = [0u8; 8];
        if !read_raw(address, &mut current) || current != original { return false; }
        let lowered = lowered_call_bytes(call);
        patch.applied = index + 1;
        let mut observed = [0u8; 8];
        if !write_raw(address, &lowered) || !read_raw(address, &mut observed)
            || observed != lowered {
            return false;
        }
    }
    true
}

fn restore_patch(patch: &mut ProtoPatch) -> bool {
    let mut good = true;
    while patch.applied > 0 {
        patch.applied -= 1;
        let call = patch.calls[patch.applied];
        let original = original_call_bytes(call);
        let Some(address) = call_address(patch, call) else { good = false; continue; };
        let mut observed = [0u8; 8];
        good &= write_raw(address, &original) && read_raw(address, &mut observed)
            && observed == original;
    }
    good
}

fn validate_method_constants(calls: &[ParsedCall], sizek: usize,
    constants: usize) -> Result<(), String> {
    let invalid = || "direct NAMECALL method constant is invalid".to_string();
    if sizek > MAX_CONSTANTS || !plausible_ptr(constants) { return Err(invalid()); }
    let mut first = usize::MAX;
    let mut last = 0usize;
    for call in calls {
        let index = (call.original_aux & 0xffff) as usize;
        if index >= sizek { return Err(invalid()); }
        first = first.min(index);
        last = last.max(index);
    }
                                                                        
                                                                             
    let span = (last - first + 1) * 16;
    let packed = if calls.len() > 1 && span <= MAX_CONSTANT_SPAN_BYTES {
        constants.checked_add(first * 16).and_then(|start| {
            start.checked_add(span - 1).filter(|&end| plausible_ptr(end))
                .and_then(|_| {
                    let mut bytes = vec![0u8; span];
                    read_raw(start, &mut bytes).then_some(bytes)
                })
        })
    } else { None };
    for call in calls {
        let index = (call.original_aux & 0xffff) as usize;
        let tag = if let Some(bytes) = &packed {
            let offset = (index - first) * TVALUE_STRIDE + TVALUE_TAG;
            Some(u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()))
        } else {
            constants.checked_add(index * TVALUE_STRIDE + TVALUE_TAG).and_then(read_u32)
        };
        if tag != Some(TAG_STRING) { return Err(invalid()); }
    }
    Ok(())
}

fn plan_proto_patch(proto: &LoadedProto, map: &[u8; 256],
    total_words: &mut usize, total_changes: &mut usize) -> Result<Option<ProtoPatch>, String> {
        let code_ptr = Some(proto.code).filter(|&p| plausible_ptr(p))
            .ok_or("Proto code pointer is unreadable")?;
        let words = proto.sizecode;
        *total_words = total_words.checked_add(words).filter(|&n| n <= MAX_TOTAL_CODE_WORDS)
            .ok_or("Proto graph code exceeds diagnostic bounds")?;
        if words == 0 || words > MAX_CODE_WORDS {
            return Err("Proto code size is outside diagnostic bounds".into());
        }
        let mut code = vec![0u8; words * 4];
        if !read_raw(code_ptr, &mut code) { return Err("Proto code is unreadable".into()); }
                                                                              
                                                                             
                                                            
        if !code.chunks_exact(4).any(|word| word[0] == 0x6f) { return Ok(None); }
        let calls = parse_direct_namecalls(&code, map)?;
        if calls.is_empty() { return Ok(None); }
        *total_changes = total_changes.checked_add(calls.len())
            .filter(|&n| n <= MAX_CHANGES)
            .ok_or("too many direct NAMECALLs")?;
        let sizek = proto.sizek;
        let constants = Some(proto.constants).filter(|&p| plausible_ptr(p))
            .ok_or("Proto constant array is unreadable")?;
        validate_method_constants(&calls, sizek, constants)?;
        Ok(Some(ProtoPatch { code_address: code_ptr, calls, applied: 0 }))
}

fn planned_changes(lua_state: usize, generation: u64, function_slot: usize,
    image_base: usize, witness_state: usize) -> Result<(Vec<ProtoPatch>, Vec<usize>), String> {
    if target() != -1 { return Err("NAMECALL probe requires a local runtime".into()); }
    let map = current_build_map(image_base)?;
    game_mask_witness(witness_state, generation)?;
    let protos = loaded_proto_details(lua_state, function_slot, true)?;
    let mut total_words = 0usize;
    let mut total_changes = 0usize;
    let mut result = Vec::new();
    for proto in &protos {
        if let Some(patch) = plan_proto_patch(proto, &map,
            &mut total_words, &mut total_changes)? { result.push(patch); }
    }
    Ok((result, protos.into_iter().map(|proto| proto.address).collect()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProgressivePhase { Witness, Walk, Scan, Apply, Done }

                                                                                
                                                                             
pub(crate) struct ProgressiveScope {
    witness: Option<ProgressiveGameMaskWitness>,
    walker: Option<LoadedProtoWalker>,
    protos: Vec<LoadedProto>,
    map: [u8; 256],
    patches: Vec<ProtoPatch>,
    next: usize,
    applied: usize,
    total_words: usize,
    total_changes: usize,
    phase: ProgressivePhase,
    active: bool,
}

impl ProgressiveScope {
    pub(crate) fn begin(lua_state: usize, generation: u64, function_slot: usize,
        image_base: usize) -> Result<Self, String> {
        if target() != -1 { return Err("NAMECALL probe requires a local runtime".into()); }
        let map = current_build_map(image_base)?;
        let witness = ProgressiveGameMaskWitness::new(lua_state, generation)?;
        let walker = LoadedProtoWalker::new(lua_state, function_slot, true)?;
        Ok(Self { witness: Some(witness), walker: Some(walker), protos: Vec::new(), map,
            patches: Vec::new(), next: 0, applied: 0,
            total_words: 0, total_changes: 0,
            phase: ProgressivePhase::Witness, active: true })
    }

    pub(crate) fn step(&mut self, budget: Duration) -> Result<bool, String> {
        let started = Instant::now();
        let mut operations = 0usize;
        while operations == 0 || started.elapsed() < budget {
            match self.phase {
                ProgressivePhase::Witness => {
                    let done = self.witness.as_mut().expect("witness phase").step()?;
                    operations += 1;
                    if done {
                        self.witness = None;
                        self.phase = ProgressivePhase::Walk;
                    }
                },
                ProgressivePhase::Walk => {
                    let done = self.walker.as_mut().expect("walker phase").step(1)?;
                    operations += 1;
                    if done {
                        self.protos = self.walker.take().expect("walker phase").into_details()?;
                        self.phase = ProgressivePhase::Scan;
                    }
                },
                ProgressivePhase::Scan if self.next < self.protos.len() => {
                    if let Some(patch) = plan_proto_patch(&self.protos[self.next], &self.map,
                        &mut self.total_words, &mut self.total_changes)? {
                        self.patches.push(patch);
                    }
                    self.next += 1;
                    operations += 1;
                },
                ProgressivePhase::Scan => {
                    self.phase = ProgressivePhase::Apply;
                },
                ProgressivePhase::Apply if self.applied < self.patches.len() => {
                    let patch = &mut self.patches[self.applied];
                    self.applied += 1;
                    if !apply_patch(patch) {
                        let rollback = self.restore().err().unwrap_or_default();
                        return Err(format!("could not lower direct NAMECALL; {rollback}"));
                    }
                    operations += 1;
                },
                ProgressivePhase::Apply => {
                    self.phase = ProgressivePhase::Done;
                },
                ProgressivePhase::Done => return Ok(true),
            }
        }
        Ok(self.phase == ProgressivePhase::Done)
    }

    pub(crate) fn protos(&self) -> Option<&[LoadedProto]> {
        (self.phase == ProgressivePhase::Done).then_some(&self.protos)
    }

    pub(crate) fn commit(&mut self) { self.active = false; }

    pub(crate) fn restore(&mut self) -> Result<(), String> {
        if !self.active { return Ok(()); }
        let mut good = true;
        for patch in self.patches[..self.applied].iter_mut().rev() {
            good &= restore_patch(patch);
        }
        if good { self.active = false; Ok(()) }
        else { Err("lowered NAMECALL words could not all be restored".into()) }
    }
}

pub(crate) struct Scope {
    changed: Vec<ProtoPatch>,
    change_count: usize,
    protos: Vec<usize>,
    active: bool,
}

impl Scope {
    pub(crate) fn begin(lua_state: usize, generation: u64, function_slot: usize,
        image_base: usize, witness_state: usize) -> Result<Self, String> {
        let (plan, protos) = planned_changes(lua_state, generation, function_slot,
            image_base, witness_state)?;
        let mut scope = Self { changed: Vec::new(), change_count: 0, protos, active: true };
        for patch in plan {
            scope.change_count += patch.calls.len();
            scope.changed.push(patch);
            let current = scope.changed.last_mut().unwrap();
            if !apply_patch(current) {
                let rollback = scope.restore().err().unwrap_or_default();
                return Err(format!("could not lower direct NAMECALL; {rollback}"));
            }
        }
        Ok(scope)
    }

    pub(crate) fn changed_count(&self) -> usize { self.change_count }

    pub(crate) fn protos(&self) -> &[usize] { &self.protos }

    pub(crate) fn commit(&mut self) { self.active = false; }

    pub(crate) fn restore(&mut self) -> Result<(), String> {
        if !self.active { return Ok(()); }
        let mut good = true;
        for patch in self.changed.iter_mut().rev() {
            good &= restore_patch(patch);
        }
        if good { self.active = false; Ok(()) }
        else { Err("lowered NAMECALL words could not all be restored".into()) }
    }
}

impl Drop for Scope {
    fn drop(&mut self) { let _ = self.restore(); }
}

            
           
                 

                           
                                    
                          
                          
                          
                          
              
     

           
                                                      
                                                             
                                                                                  
                                                                   
                                                    
                                                                             
     

           
                                                        
                                                                     
                                                                
     

           
                                                             
                                                                 
                                            
                                        
                                                 
                                           
                                                                    
                                                           
                                                        
                                  

                                                                                 
                                                                                  
                                                                
                                             
                                         
                                   
     

           
                                                                         
                                   
                                  
                                           
                                            
                                                                 
                                                                                           
                                          
                                                                           
                                                             
                                                     
                                                                  
                                                         
          
                                                      
                                    
                                      
                                 
                                     
                                      
     

           
                                                                   
                                            
                                             
                                                 
                                                               
          
                                          
                                        
                                                                
                                                         
                                                                    
                                             
                                                        
          
                                                      
                                  
                                                      
                                  
                                                     
                                          
     
 
