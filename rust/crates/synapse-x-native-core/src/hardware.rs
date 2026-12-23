                                                               
use core::ffi::c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemFirmwareTable(provider: u32, table: u32, out: *mut c_void, size: u32) -> u32;
}

const RSMB: u32 = 0x5253_4D42;                            

pub fn parse_system_uuid(raw: &[u8]) -> Result<String, &'static str> {
    if raw.len() < 8 { return Err("SMBIOS header is truncated"); }
    let table_size = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
    let table = raw.get(8..8usize.saturating_add(table_size))
        .ok_or("SMBIOS table length is invalid")?;
    let mut offset = 0usize;
    while offset + 4 <= table.len() {
        let kind = table[offset];
        let length = table[offset + 1] as usize;
        if length < 4 || offset + length > table.len() {
            return Err("SMBIOS structure length is invalid");
        }
        if kind == 1 {
            if length < 0x19 { return Err("SMBIOS System Information has no UUID field"); }
            let uuid: [u8; 16] = table[offset + 8..offset + 24].try_into().unwrap();
            if uuid.iter().all(|byte| *byte == 0) || uuid.iter().all(|byte| *byte == 0xff) {
                return Err("firmware did not provide a usable System UUID");
            }
            // SMBIOS 2.6+ stores the first three UUID fields little-endian.
            let modern = raw[1] > 2 || (raw[1] == 2 && raw[2] >= 6);
            let (a, b, c) = if modern {
                (
                    u32::from_le_bytes(uuid[0..4].try_into().unwrap()),
                    u16::from_le_bytes(uuid[4..6].try_into().unwrap()),
                    u16::from_le_bytes(uuid[6..8].try_into().unwrap()),
                )
            } else {
                (
                    u32::from_be_bytes(uuid[0..4].try_into().unwrap()),
                    u16::from_be_bytes(uuid[4..6].try_into().unwrap()),
                    u16::from_be_bytes(uuid[6..8].try_into().unwrap()),
                )
            };
            return Ok(format!("{a:08x}-{b:04x}-{c:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                uuid[8], uuid[9], uuid[10], uuid[11], uuid[12], uuid[13], uuid[14], uuid[15]));
        }
        let mut next = offset + length;
        while next + 1 < table.len() && !(table[next] == 0 && table[next + 1] == 0) {
            next += 1;
        }
        if next + 1 >= table.len() { return Err("SMBIOS string set is unterminated"); }
        offset = next + 2;
        if kind == 127 { break; }
    }
    Err("SMBIOS System Information structure was not found")
}

pub fn system_uuid() -> Result<String, &'static str> {
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, core::ptr::null_mut(), 0) } as usize;
    if !(8..=1024 * 1024).contains(&size) {
        return Err("GetSystemFirmwareTable could not read SMBIOS");
    }
    let mut buffer = vec![0u8; size];
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, buffer.as_mut_ptr().cast(), size as u32) } as usize;
    if written != size { return Err("SMBIOS read was incomplete"); }
    parse_system_uuid(&buffer)
}

            
           
                 

           
                               
                                       
                                                        
                                                                                 
                                                             
                      
                                         
                                                                   
                                      
                                                                                             
     

           
                                              
                                                     
                                                                   
                              
                                                  
     

           
                                                  
                                                                                      
                                   
                                                                    
     
 
