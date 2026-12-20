                           
  
                                                                                
                                                                               
                                                                             
                                                                           
                                                                              
  
                                                                              
                                                      

use core::cell::Cell;
use std::sync::Once;

use crate::ntdll;
use crate::types::*;

const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
                                                                             
                                                                               
                                                                             
                                                                         
                                                       
const MAX_TOTAL_FS_RECOVERIES: usize = 512;

                                                                                      
const FAULT_CODES: [u32; 6] = [
    0xC000_0005,                              
    0xC000_0006,                           
    0xC000_00FD,                            
    0xC000_001D,                                 
    0xC000_0094,                                
    0xC000_0095,                          
];

thread_local! {
    static RESUME_POINT: Cell<usize> = const { Cell::new(0) };
    static RESUMED: Cell<bool> = const { Cell::new(false) };
    static LAST_FAULT: Cell<u32> = const { Cell::new(0) };
    static FAULT_ADDRESS: Cell<usize> = const { Cell::new(0) };
    static FAULT_INSTRUCTION: Cell<usize> = const { Cell::new(0) };
    static FAULT_FS_BASE: Cell<usize> = const { Cell::new(0) };
    static EXPECTED_GUEST_FS: Cell<usize> = const { Cell::new(0) };
    static FS_RECOVERIES: Cell<usize> = const { Cell::new(0) };
}

                                                             
pub fn swap_expected_guest_fs(base: usize) -> usize {
    EXPECTED_GUEST_FS.with(|slot| slot.replace(base))
}

                                                             
pub fn expected_guest_fs() -> usize {
    EXPECTED_GUEST_FS.with(|slot| slot.get())
}

pub fn last_fs_recoveries() -> usize {
    FS_RECOVERIES.with(|slot| slot.get())
}

                                                                              
pub fn last_fault_fs_base() -> usize {
    FAULT_FS_BASE.with(|slot| slot.get())
}

                                                                               
pub fn last_fault_detail() -> (u32, usize, usize) {
    (
        LAST_FAULT.with(|cell| cell.get()),
        FAULT_ADDRESS.with(|cell| cell.get()),
        FAULT_INSTRUCTION.with(|cell| cell.get()),
    )
}

core::arch::global_asm!(
    ".globl elixir_guarded_copy",
    ".seh_proc elixir_guarded_copy",
    "elixir_guarded_copy:",
    "push rdi",
    ".seh_pushreg rdi",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "cld",
    ".globl elixir_local_copy_begin",
    "elixir_local_copy_begin:",
    "rep movsb",
    ".globl elixir_local_copy_end",
    "elixir_local_copy_end:",
    "mov eax, 1",
    "pop rsi",
    "pop rdi",
    "ret",
    ".globl elixir_local_copy_fault",
    "elixir_local_copy_fault:",
    "xor eax, eax",
    "pop rsi",
    "pop rdi",
    "ret",
    ".seh_endproc",
);

extern "C" {
    fn elixir_guarded_copy(dst: *mut u8, src: *const u8, len: usize) -> u8;
    fn elixir_local_copy_begin();
    fn elixir_local_copy_end();
    fn elixir_local_copy_fault();
}

static INSTALL: Once = Once::new();

unsafe extern "system" fn handler(pointers: *mut ExceptionPointers) -> i32 {
    if pointers.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let record = unsafe { (*pointers).exception_record };
    if record.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let code = unsafe { (*record).code };
    let fault_ip = unsafe { (*record).address as usize };
    let copy_begin = elixir_local_copy_begin as *const () as usize;
    let copy_end = elixir_local_copy_end as *const () as usize;
    if fault_ip >= copy_begin && fault_ip < copy_end
        && matches!(code, 0xC000_0005 | 0xC000_0006 | 0x8000_0001) {
        let context = unsafe { (*pointers).context_record };
        if !context.is_null() {
            // Win64 CONTEXT.Rip is at byte offset 0xf8 (word 31).
            unsafe { (*context).words[31] = elixir_local_copy_fault as *const () as usize as u64; }
            return -1;
        }
    }
    let resume = RESUME_POINT.with(|slot| slot.get());
    if resume == 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    if !FAULT_CODES.contains(&code) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    if code == 0xC000_0005 && unsafe { (*record).information[1] } == 0 {
        let expected = EXPECTED_GUEST_FS.with(|slot| slot.get());
        let ip = unsafe { (*record).address } as *const u8;
        if expected != 0 && !ip.is_null() && unsafe { *ip } == 0x64 {
            let actual: usize;
            unsafe { core::arch::asm!("rdfsbase {}", out(reg) actual, options(nostack, preserves_flags)); }
            if actual == 0 {
                let total = FS_RECOVERIES.with(|slot| slot.get());
                if total < MAX_TOTAL_FS_RECOVERIES {
                    FS_RECOVERIES.with(|slot| slot.set(total + 1));
                    unsafe { core::arch::asm!("wrfsbase {}", in(reg) expected, options(nostack, preserves_flags)); }
                    return -1;                                
                }
            }
        }
    }
    LAST_FAULT.with(|slot| slot.set(code));
    let info = unsafe { (*record).information };
    FAULT_ADDRESS.with(|slot| slot.set(info[1]));
    FAULT_INSTRUCTION.with(|slot| slot.set(unsafe { (*record).address } as usize));
    let fs_base: usize;
    unsafe { core::arch::asm!("rdfsbase {}", out(reg) fs_base, options(nostack, preserves_flags)); }
    FAULT_FS_BASE.with(|slot| slot.set(fs_base));
    RESUMED.with(|slot| slot.set(true));
    RESUME_POINT.with(|slot| slot.set(0));
    unsafe {
        ntdll::RtlRestoreContext(resume as *mut Context, record);
    }
    EXCEPTION_CONTINUE_SEARCH
}

fn install_once(once: &Once, initialize: impl FnOnce()) {
                                                                           
                                                                            
                                                                            
                                                                              
    struct RestoreFs(usize);
    impl Drop for RestoreFs {
        fn drop(&mut self) {
            unsafe { core::arch::asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
        }
    }
    let entry: usize;
    unsafe { core::arch::asm!("rdfsbase {}", out(reg) entry, options(nostack, preserves_flags)); }
    let _restore = RestoreFs(entry);
    once.call_once(initialize);
}

fn install() {
    install_once(&INSTALL, || unsafe {
        ntdll::RtlAddVectoredExceptionHandler(1, handler);
    });
}

                                                                          
pub fn read_local_memory(address: usize, out: &mut [u8]) -> bool {
    if address == 0 || out.is_empty() {
        return false;
    }
    install();
    unsafe { elixir_guarded_copy(out.as_mut_ptr(), address as *const u8, out.len()) != 0 }
}

pub fn write_local_memory(address: usize, data: &[u8]) -> bool {
    if address == 0 || data.is_empty() {
        return false;
    }
    install();
    unsafe { elixir_guarded_copy(address as *mut u8, data.as_ptr(), data.len()) != 0 }
}

pub fn guarded<R>(body: impl FnOnce() -> R, on_fault: impl FnOnce(u32) -> R) -> R {
    install();
    if RESUME_POINT.with(|slot| slot.get()) != 0 {
                                                                             
                                                      
        return body();
    }

    let mut context = Context::zeroed();
    let slot: *mut Context = &mut context;
    RESUMED.with(|flag| flag.set(false));
    FS_RECOVERIES.with(|slot| slot.set(0));
    unsafe {
        ntdll::RtlCaptureContext(slot);
    }
    if RESUMED.with(|flag| flag.get()) {
        RESUMED.with(|flag| flag.set(false));
        let code = LAST_FAULT.with(|cell| cell.get());
        return on_fault(code);
    }

    RESUME_POINT.with(|cell| cell.set(slot as usize));
    let result = body();
    RESUME_POINT.with(|cell| cell.set(0));
    result
}

                                                             
pub fn armed() -> bool {
    RESUME_POINT.with(|slot| slot.get()) != 0
}

            
           
                 

           
                                                                          
                               
                                        
                                                         
                            
                                                                                                         
                                                                                                          
                                      
                                
                             
                                                                                                          
           
                               
                                                                                                            
                                                                        
                                   
                                                                                                                
                                                                                                        
                              
                                            
                                                
     

           
                                                 
                                               
                       
                                                                     
                                                 
                                                    
              
                
          
                                             
                          
     

           
                                     
                                                     
                               
     

           
                                         
                                           
                          
     
 
