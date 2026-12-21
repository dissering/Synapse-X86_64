                                   
   
                                                                                   
                                                                                   
                                                                                
                                                                                
                                                                                 
   
                                                                           

const PAGE_SIZE: usize = 0x1000;

pub struct ThunkPage {
    base: usize,
    used: usize,
}

impl ThunkPage {
    pub fn new() -> Option<Self> {
        let base = elixir_win::k32::alloc_exec(&[0u8; 1])?;
        Some(Self { base, used: 0 })
    }

    fn emit(&mut self, code: &[u8]) -> Option<usize> {
        if self.base == 0 {
            return None;
        }
        let aligned = (code.len() + 15) & !15usize;
        if self.used + aligned > PAGE_SIZE {
            return None;
        }
        let target = self.base + self.used;
        if !elixir_win::k32::write_memory(target, code) {
            return None;
        }
        self.used += aligned;
        Some(target)
    }

                                                                         
                                                                           
    fn bridge(&mut self, target: usize, arguments: usize) -> Option<usize> {
        let mut code = vec![0x57, 0x56, 0x48, 0x81, 0xEC, 0xA8, 0, 0, 0];
        for register in 6..16u8 {
            vector_stack(&mut code, register, false);
        }
        code.extend_from_slice(&[0x48, 0x89, 0xCF]);             
        if arguments >= 3 {
            code.extend_from_slice(&[0x48, 0x89, 0xD6, 0x4D, 0x89, 0xC3]);                   
        }
        if arguments >= 4 {
            code.extend_from_slice(&[0x4C, 0x89, 0xC9]);          
        }
        if arguments == 5 {
                                                                          
            code.extend_from_slice(&[0x4C, 0x8B, 0x84, 0x24, 0xE0, 0, 0, 0]);
        }
        if arguments >= 3 {
            code.extend_from_slice(&[0x4C, 0x89, 0xDA]);           
        }
        code.extend_from_slice(&[0x48, 0xB8]);
        code.extend_from_slice(&(target as u64).to_le_bytes());
        code.extend_from_slice(&[0xFF, 0xD0]);            
        for register in 6..16u8 {
            vector_stack(&mut code, register, true);
        }
        code.extend_from_slice(&[0x48, 0x81, 0xC4, 0xA8, 0, 0, 0, 0x5E, 0x5F, 0xC3]);
        self.emit(&code)
    }

    pub fn bridge5(&mut self, target: usize) -> Option<usize> { self.bridge(target, 5) }
    pub fn bridge4(&mut self, target: usize) -> Option<usize> { self.bridge(target, 4) }
    pub fn bridge3(&mut self, target: usize) -> Option<usize> { self.bridge(target, 3) }
    pub fn bridge1(&mut self, target: usize) -> Option<usize> { self.bridge(target, 1) }

                                                                                  
                                                                              
    pub fn synchronous_call(&mut self, target: usize) -> Option<usize> {
        let mut code = vec![
            0x48, 0x8B, 0x06,               
            0x8B, 0x56, 0x08,                 
            0x31, 0xC9,                              
            0x48, 0x89, 0xC6,             
            0x48, 0xB8,
        ];
        code.extend_from_slice(&(target as u64).to_le_bytes());
        code.extend_from_slice(&[0xFF, 0xE0]);                                              
        self.emit(&code)
    }

                                                                        
                                                                             
                                                                            
                                                                             
    /// Wraps a Rust SysV callback so an error return can tail-jump to the guest
    /// throw routine after the Rust stack frame has been popped.
    pub fn callback_with_error(&mut self, inner: usize, error_target: usize, sentinel: i32) -> Option<usize> {
        if !(-128..=-1).contains(&sentinel) {
            return None;
        }
        let mut code = vec![0x41, 0x54, 0x49, 0x89, 0xfc, 0x48, 0xb8];
        code.extend_from_slice(&(inner as u64).to_le_bytes());
        code.extend_from_slice(&[
            0xff, 0xd0,                         // call rax
            0x83, 0xf8, (sentinel as i8) as u8, // cmp eax, sentinel
            0x75, 0x11,                         // jne done
            0x4c, 0x89, 0xe7,                   // mov rdi, r12
            0x41, 0x5c,                         // pop r12
            0x48, 0xb8,
        ]);
        code.extend_from_slice(&(error_target as u64).to_le_bytes());
        code.extend_from_slice(&[
            0xff, 0xe0, // jmp rax
            0x41, 0x5c, // done: pop r12
            0xc3,       // ret
        ]);
        self.emit(&code)
    }

    pub fn yieldable_continuation(&mut self, inner: usize, throw_target: usize) -> Option<usize> {
        let mut code = vec![0x41, 0x54, 0x49, 0x89, 0xfc, 0x48, 0xb8];
        code.extend_from_slice(&(inner as u64).to_le_bytes());
        code.extend_from_slice(&[
            0xff, 0xd0,             // call rax
            0x83, 0xf8, 0xfd,       // cmp eax, -3
            0x74, 0x03,             // je throw
            0x41, 0x5c, 0xc3,       // pop r12; ret
            0x4c, 0x89, 0xe7,       // mov rdi, r12
            0x41, 0x5c,             // pop r12
            0x48, 0xb8,
        ]);
        code.extend_from_slice(&(throw_target as u64).to_le_bytes());
        code.extend_from_slice(&[0xff, 0xe0]); // jmp rax
        self.emit(&code)
    }

    pub fn protected_call_adapter(&mut self) -> Option<usize> {
        self.emit(&[
            0x48, 0x8b, 0x06,                                   
            0x49, 0x89, 0xf2,                            
            0x49, 0x8b, 0x7a, 0x08,                          
            0x49, 0x8b, 0x72, 0x10,                          
            0x49, 0x8b, 0x52, 0x18,                          
            0x49, 0x8b, 0x4a, 0x20,                          
            0x4d, 0x8b, 0x42, 0x28,                          
            0x4d, 0x8b, 0x4a, 0x30,                          
            0xff, 0xe0,                             
        ])
    }

    pub fn used(&self) -> usize {
        self.used
    }
}

                                              
fn vector_stack(code: &mut Vec<u8>, register: u8, load: bool) {
    code.push(0xF3);
    if register >= 8 { code.push(0x44); }
    code.extend_from_slice(&[0x0F, if load { 0x6F } else { 0x7F }, 0x84 | ((register & 7) << 3), 0x24]);
    code.extend_from_slice(&(u32::from(register - 6) * 16).to_le_bytes());
}

pub type LoadFn = unsafe extern "system" fn(usize, usize, usize, usize, i32) -> i32;
pub type PcallFn = unsafe extern "system" fn(usize) -> i32;
pub type ProtectedCallFn = unsafe extern "system" fn(usize, i32, i32, i32) -> i32;
pub type ResumeFn = unsafe extern "system" fn(usize, usize, i32) -> i32;
pub type NewThreadFn = unsafe extern "system" fn(usize) -> usize;
pub type CallIntFn = unsafe extern "system" fn(usize, usize, i32, i32);

            
           
                 

                                                              
                                                                                               
                                                                                                                 
                                                                                                                                     

           
                                                   
                                                 
                
                                                                                                                         
                                 
                                                                                                                                       
                                      
                                                                                                                                            
                                         
                                                                                                                                                  
                                            
         
     

                                                                                                                 
                                                                     
           
     

           
                                                         
                                                 
                                                                                   
                                      
                
                                                                                                     
                                                            
         
     

                                                               
                                                
                                                      
     

           
                                                          
                                                 
                                                             
                                                                   
                
                                                                            
                                              
                                                        
         
     

                                                   
                                                                    
                               
                                                                               
                                          
                                                    
         
     

           
                                                                     
                                                 
                                                                                       
                                                             
                                                                   
                
                                                                                      
                                             
                                                                 
         
     
 
