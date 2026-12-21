                                 
   
                                                                                  
                                                                    
                                                                                    
                                                                                
                                                                    
   
                                                                               
                                                                                   

use crate::layout::lua::{OPCODE_CANONICAL_COUNT, OPCODE_MULTIPLIER};

// Canonical Luau 0.750 opcodes used during remapping. The Elixir VM guards
// LCT_REF capture operands by rejecting a zero high operand byte and clearing
// the global vm-operand integrity bit; stock Luau emits C = 0.
const LOP_CAPTURE: u8 = 70;
const LCT_REF: u8 = 1;

                                                                   
pub const fn wire_to_canonical(wire: u8) -> u8 {
    wire.wrapping_mul(OPCODE_MULTIPLIER)
}

                                                                                     
const CANONICAL_TO_WIRE: [u8; 256] = build_inverse();

const fn build_inverse() -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut wire: usize = 0;
    while wire < 256 {
        let canonical = (wire * (OPCODE_MULTIPLIER as usize)) % 256;
        table[canonical] = wire as u8;
        wire += 1;
    }
    table
}

pub fn canonical_to_wire(canonical: u8) -> u8 {
    CANONICAL_TO_WIRE[canonical as usize]
}

                                                                               
                                                                            
pub(crate) const fn has_aux_word(opcode: u8) -> bool {
    matches!(opcode,
        7 | 8 | 12 | 15 | 16 | 20 | 27..=32 | 53 | 55 | 58 | 60 |
        66 | 74 | 75 | 77..=80 | 83..=88)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemapStats {
    pub version: u8,
    pub types_version: u8,
    pub prototypes: usize,
    pub instructions: usize,
    pub highest_opcode: u8,
}

                                                                                   
                                           
struct Walker {
    position: usize,
    length: usize,
}

impl Walker {
    fn new(length: usize) -> Self {
        Self {
            position: 0,
            length,
        }
    }

    fn remaining(&self) -> usize {
        self.length.saturating_sub(self.position)
    }

    fn byte(&mut self, data: &[u8]) -> Option<u8> {
        let value = *data.get(self.position)?;
        self.position += 1;
        Some(value)
    }

    fn skip(&mut self, count: usize) -> Option<()> {
        if self.remaining() < count {
            return None;
        }
        self.position += count;
        Some(())
    }

    fn varint(&mut self, data: &[u8]) -> Option<u32> {
        let mut value: u32 = 0;
        let mut shift: u32 = 0;
        while self.position < data.len() {
            let byte = self.byte(data)?;
            value |= u32::from(byte & 0x7F) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                return Some(value);
            }
            if shift >= 35 {
                return None;
            }
        }
        None
    }
}

                                                                            
pub fn remap_opcodes(data: &mut [u8]) -> Result<RemapStats, String> {
    if data.len() < 2 {
        return Err("bytecode shorter than a version header".to_string());
    }

    let mut walker = Walker::new(data.len());
    let version = walker.byte(data).ok_or("missing version")?;
    if !(3..=14).contains(&version) && version != 100 {
        return Err(format!("unsupported bytecode version {version}"));
    }

    let mut types_version = 0u8;
    if version >= 4 {
        types_version = walker.byte(data).ok_or("missing types version")?;
    }

    let string_count = walker.varint(data).ok_or("missing string count")?;
    for _ in 0..string_count {
        let length = walker.varint(data).ok_or("truncated string table")? as usize;
        walker.skip(length).ok_or("string table overruns chunk")?;
    }

    if types_version == 3 {
        loop {
            let index = walker.byte(data).ok_or("truncated type table")?;
            if index == 0 {
                break;
            }
            walker.varint(data).ok_or("truncated type entry")?;
        }
    }

    let prototype_count = walker.varint(data).ok_or("missing prototype count")? as usize;
    let mut prototypes = 0usize;
    let mut instructions = 0usize;
    let mut highest_opcode = 0u8;

    for _ in 0..prototype_count {
        let proto_size = if version >= 12 {
            Some(walker.varint(data).ok_or("missing prototype size")? as usize)
        } else {
            None
        };
        let proto_body = walker.position;

        walker.skip(4).ok_or("truncated prototype header")?;
        if version >= 4 {
            walker.byte(data).ok_or("missing prototype flags")?;
            let type_info = walker.varint(data).ok_or("missing type info")? as usize;
            walker.skip(type_info).ok_or("type info overruns chunk")?;
        }

        let code_count = walker.varint(data).ok_or("missing instruction count")? as usize;
        let mut word = 0usize;
        while word < code_count {
            if walker.remaining() < 4 {
                return Err("instruction table overruns chunk".to_string());
            }
            let offset = walker.position;
            let canonical = data[offset];
            if u16::from(canonical) >= OPCODE_CANONICAL_COUNT {
                return Err(format!(
                    "opcode {canonical} is outside the {OPCODE_CANONICAL_COUNT} the guest accepts"
                ));
            }
            highest_opcode = highest_opcode.max(canonical);
            if canonical == LOP_CAPTURE && data[offset + 1] == LCT_REF {
                data[offset + 3] = 1;
            }
            data[offset] = canonical_to_wire(canonical);
            walker.position += 4;
            word += 1;
            if has_aux_word(canonical) {
                if word >= code_count || walker.remaining() < 4 {
                    return Err("instruction is missing its AUX word".to_string());
                }
                walker.position += 4;
                word += 1;
            }
        }
        instructions += code_count;

        match proto_size {
            Some(size) if size > 0 => {
                let end = proto_body
                    .checked_add(size)
                    .ok_or("prototype size overflow")?;
                if end > data.len() {
                    return Err("prototype size overruns chunk".to_string());
                }
                walker.position = end;
            }
            _ => {
                let constant_count = walker.varint(data).ok_or("missing constant count")? as usize;
                for _ in 0..constant_count {
                    let kind = walker.byte(data).ok_or("truncated constant")?;
                    match kind {
                        0 => {}
                        1 => walker.skip(1).ok_or("truncated boolean constant")?,
                        2 => walker.skip(8).ok_or("truncated number constant")?,
                        3 => {
                            walker.varint(data).ok_or("truncated string constant")?;
                        }
                        4 => walker.skip(4).ok_or("truncated import constant")?,
                        5 => {
                            let count = walker.varint(data).ok_or("truncated table constant")?;
                            for _ in 0..count {
                                walker.varint(data).ok_or("truncated table entry")?;
                            }
                        }
                        6 => {
                            walker.varint(data).ok_or("truncated closure constant")?;
                        }
                        7 => walker.skip(16).ok_or("truncated vector constant")?,
                        other => return Err(format!("unknown constant kind {other}")),
                    }
                }

                let child_count = walker.varint(data).ok_or("missing child count")?;
                for _ in 0..child_count {
                    walker.varint(data).ok_or("truncated child prototype")?;
                }
                let line_count = walker.varint(data).ok_or("missing line info count")?;
                if line_count != 0 {
                    return Err("debug line info present; compile with debugLevel 0".to_string());
                }
                walker.varint(data).ok_or("missing debug name")?;
            }
        }

        prototypes += 1;
    }

    Ok(RemapStats {
        version,
        types_version,
        prototypes,
        instructions,
        highest_opcode,
    })
}

            
           
                 

           
                                    
                                                                                      
                                               
                                               
                                               
                                               
                                                  
     

           
                                             
                                    
                                                    
                                                                                         
         
     

                                                                                
                                                                                  
                                
                                  
                     
                     
                     
                     
                                              
                     
                     
                     
                                                          
                     
                     
                     
                     
            
     

           
                                                        
                                     
                                                              
                                          
                                               
                                                       
                                                       
                                    
     

           
                                                               
                                     
                                              
                                                               
                                              
                                                              
                                          
                                                     
                                                     
     

           
                              
                                 
                                                   
     
 
