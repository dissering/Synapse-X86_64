                                                                         
   
                                                                             
                                                             

pub mod hardware;

use core::slice;

const FFI_OK: u32 = 0;
const FFI_ERROR: u32 = 1;
const FFI_BAD_BUFFER: u32 = 2;

                                                                        
unsafe fn write_c_string(buffer: *mut u8, capacity: usize, value: &str) -> bool {
    if buffer.is_null() || capacity <= value.len() {
        return false;
    }
                                                                         
    unsafe {
        core::ptr::copy_nonoverlapping(value.as_ptr(), buffer, value.len());
        *buffer.add(value.len()) = 0;
    }
    true
}

unsafe fn return_uuid(
    result: Result<String, &'static str>,
    value: *mut u8,
    value_capacity: usize,
    error: *mut u8,
    error_capacity: usize,
) -> u32 {
    if value.is_null() || value_capacity < 37 || error.is_null() || error_capacity < 64 {
        return FFI_BAD_BUFFER;
    }
                                                                                        
    unsafe {
        *value = 0;
        *error = 0;
    }
    match result {
        Ok(uuid) => {
                                                                             
            if unsafe { write_c_string(value, value_capacity, &uuid) } {
                FFI_OK
            } else {
                FFI_BAD_BUFFER
            }
        }
        Err(reason) => {
                                                                                    
            if unsafe { write_c_string(error, error_capacity, reason) } {
                FFI_ERROR
            } else {
                FFI_BAD_BUFFER
            }
        }
    }
}

                                                                               
                                                          
   
            
                                                                          
                                                                               
                                         
#[no_mangle]
pub unsafe extern "C" fn synapse_x_rust_parse_system_uuid(
    raw: *const u8,
    raw_length: usize,
    value: *mut u8,
    value_capacity: usize,
    error: *mut u8,
    error_capacity: usize,
) -> u32 {
    if raw.is_null() && raw_length != 0 || raw_length > isize::MAX as usize {
        return FFI_BAD_BUFFER;
    }
    let bytes = if raw_length == 0 {
        &[]
    } else {
                                                                   
        unsafe { slice::from_raw_parts(raw, raw_length) }
    };
                                                                             
    unsafe { return_uuid(hardware::parse_system_uuid(bytes), value, value_capacity, error, error_capacity) }
}

                                                                      
   
            
                                                                        
                    
#[no_mangle]
pub unsafe extern "C" fn synapse_x_rust_system_uuid(
    value: *mut u8,
    value_capacity: usize,
    error: *mut u8,
    error_capacity: usize,
) -> u32 {
                                                                             
    unsafe { return_uuid(hardware::system_uuid(), value, value_capacity, error, error_capacity) }
}

            
           
                 

           
                                                               
                                  
                                   
                                                                            
                                                               
                                                                                                  
            
                                      
                                   
                                                                                 
                                                               
                                                                                        
            
                                           
     
 
