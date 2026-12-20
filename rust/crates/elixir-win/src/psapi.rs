                                                                               
                                                           

use crate::k32::ProcessMemoryCounters;
use crate::types::*;

#[link(name = "psapi")]
extern "system" {
    pub fn GetProcessMemoryInfo(
        process: Handle,
        counters: *mut ProcessMemoryCounters,
        size: Dword,
    ) -> Bool;
}

pub fn working_set(process: Handle) -> Option<usize> {
    let mut counters = ProcessMemoryCounters::zeroed();
    let ok = unsafe {
        GetProcessMemoryInfo(
            process,
            &mut counters,
            core::mem::size_of::<ProcessMemoryCounters>() as Dword,
        )
    };
    if ok == 0 {
        None
    } else {
        Some(counters.working_set_size)
    }
}
