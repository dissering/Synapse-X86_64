                                                                           
   
                                                                                 
                                                            
   
                                                                                      
                                                                    
                                                                               
                                                                                  
                                                                                  
                                                 

use core::ffi::c_void;

pub type LibraryMemberTypeCallback = Option<extern "C" fn(library: *const u8, member: *const u8) -> i32>;
pub type LibraryMemberConstantCallback =
    Option<extern "C" fn(library: *const u8, member: *const u8, constant: *mut *mut c_void)>;

                                                           
#[repr(C)]
pub struct CompileOptions {
                                      
    pub optimization_level: i32,
                                             
    pub debug_level: i32,
                                       
    pub type_info_level: i32,
                                                          
    pub coverage_level: i32,

    pub vector_lib: *const u8,
    pub vector_ctor: *const u8,
    pub vector_type: *const u8,
                                                      
    pub vector_precision: i32,

    pub mutable_globals: *const *const u8,
    pub userdata_types: *const *const u8,
    pub libraries_with_known_members: *const *const u8,
    pub library_member_type_cb: LibraryMemberTypeCallback,
    pub library_member_constant_cb: LibraryMemberConstantCallback,
    pub disabled_builtins: *const *const u8,
}

impl CompileOptions {
    pub fn zeroed() -> Self {
        unsafe { core::mem::zeroed() }
    }
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self::zeroed()
    }
}

                                                                             
const _: () = assert!(core::mem::size_of::<CompileOptions>() == 96);
const _: () = assert!(core::mem::offset_of!(CompileOptions, vector_lib) == 0x10);
const _: () = assert!(core::mem::offset_of!(CompileOptions, vector_precision) == 0x28);
const _: () = assert!(core::mem::offset_of!(CompileOptions, mutable_globals) == 0x30);
const _: () = assert!(core::mem::offset_of!(CompileOptions, disabled_builtins) == 0x58);

extern "C" {
    #[link_name = "?luau_compile@@YAPEADPEBD_KPEAUlua_CompileOptions@@PEA_K@Z"]
    fn luau_compile(
        source: *const u8,
        size: usize,
        options: *mut CompileOptions,
        out_size: *mut usize,
    ) -> *mut u8;
    fn free(pointer: *mut c_void);
    #[link_name = "?LuauExperimentalIfLocalSyntax@FFlag@@3U?$FValue@_N@Luau@@A"]
    static mut LUAU_EXPERIMENTAL_IF_LOCAL_SYNTAX: u8;
    #[link_name = "?LuauExperimentalWhileLocalSyntax@FFlag@@3U?$FValue@_N@Luau@@A"]
    static mut LUAU_EXPERIMENTAL_WHILE_LOCAL_SYNTAX: u8;
}

fn enable_experimental_syntax() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| unsafe {
        core::ptr::write_volatile(core::ptr::addr_of_mut!(LUAU_EXPERIMENTAL_IF_LOCAL_SYNTAX), 1);
        core::ptr::write_volatile(core::ptr::addr_of_mut!(LUAU_EXPERIMENTAL_WHILE_LOCAL_SYNTAX), 1);
    });
}

                                               
   
                                                                          
                                             
pub fn compile(source: &str) -> Result<Vec<u8>, String> {
    compile_with_options(source, 1, 0)
}

                                                                            
pub fn compile_user(source: &str) -> Result<Vec<u8>, String> {
    compile_with_options(source, 1, 2)
}

fn compile_with_options(source: &str, optimization_level: i32, debug_level: i32) -> Result<Vec<u8>, String> {
    enable_experimental_syntax();
                                                                           
                                                                          
    let mut options = CompileOptions::zeroed();
    options.optimization_level = optimization_level;
    options.debug_level = debug_level;
    options.type_info_level = 0;

    let mut size: usize = 0;
    let pointer = unsafe { luau_compile(source.as_ptr(), source.len(), &mut options, &mut size) };
    if pointer.is_null() || size == 0 {
        return Err("compiler returned no buffer".to_string());
    }

    let bytes = unsafe { core::slice::from_raw_parts(pointer, size) }.to_vec();
    unsafe { free(pointer as *mut c_void) };

                                                                           
    match bytes.first() {
        Some(version) if (3..=14).contains(version) => Ok(bytes),
        _ => Err(String::from_utf8_lossy(&bytes).trim().to_string()),
    }
}

#[cfg(test)]
pub(crate) mod latency_support {
    use std::fmt::Write as _;

    /// A valid, varied Luau module of roughly `target_bytes` bytes.
    pub(crate) fn representative_script(target_bytes: usize) -> String {
        let mut out = String::with_capacity(target_bytes + 512);
        out.push_str("local registry = {}\nlocal cache = {}\n\n");
        let mut index = 0usize;
        while out.len() < target_bytes {
            index += 1;
            let _ = write!(out, r#"
local function handler_{index}(value, options)
    local result = {{ id = {index}, value = value or 0, items = {{}} }}
    for position = 1, #options do
        local item = options[position]
        if type(item) == "table" and item.enabled ~= false then
            result.items[#result.items + 1] = {{
                name = tostring(item.name or "item_{index}"),
                weight = (item.weight or 1) * {index},
            }}
        end
    end
    registry[{index}] = result
    cache[result.id] = result
    return result
end
"#);
        }
        out.push_str("return registry\n");
        out
    }

    pub(crate) fn median_us(samples: &mut [u128]) -> f64 {
        samples.sort_unstable();
        samples[samples.len() / 2] as f64 / 1000.0
    }

    pub(crate) fn min_us(samples: &[u128]) -> f64 {
        samples.iter().copied().min().unwrap_or(0) as f64 / 1000.0
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "latency benchmark; run explicitly with --ignored --nocapture"]
    fn latency_compile_user_source() {
        use std::hint::black_box;
        use std::time::Instant;

        const ITERATIONS: usize = 100;
        for target in [5 * 1024usize, 250 * 1024usize] {
            let source = super::latency_support::representative_script(target);
            let _ = super::compile_user(&source);
            let mut samples = Vec::with_capacity(ITERATIONS);
            for _ in 0..ITERATIONS {
                let started = Instant::now();
                let bytecode = super::compile_user(&source).expect("benchmark source compiles");
                samples.push(started.elapsed().as_nanos());
                black_box(bytecode);
            }
            samples.sort_unstable();
            println!(
                "compile_user source_bytes={} bytecode_kind=user median_us={:.2} min_us={:.2} p90_us={:.2}",
                source.len(),
                samples[ITERATIONS / 2] as f64 / 1000.0,
                samples[0] as f64 / 1000.0,
                samples[ITERATIONS * 9 / 10] as f64 / 1000.0,
            );
        }
    }

    #[test]
    #[ignore = "latency benchmark; run explicitly with --ignored --nocapture"]
    fn latency_compile_split_raw_vs_copy() {
        use std::hint::black_box;
        use std::time::Instant;

        const ITERATIONS: usize = 100;
        for target in [5 * 1024usize, 250 * 1024usize] {
            let source = super::latency_support::representative_script(target);
            let _ = super::compile_user(&source);
            let mut options = super::CompileOptions::zeroed();
            options.optimization_level = 1;
            options.debug_level = 2;
            let (mut raw, mut copy) = (Vec::with_capacity(ITERATIONS), Vec::with_capacity(ITERATIONS));
            for _ in 0..ITERATIONS {
                let mut size = 0usize;
                let started = Instant::now();
                let pointer = unsafe {
                    super::luau_compile(source.as_ptr(), source.len(), &mut options, &mut size)
                };
                raw.push(started.elapsed().as_nanos());
                assert!(!pointer.is_null() && size != 0);
                let copy_started = Instant::now();
                let bytes = unsafe { core::slice::from_raw_parts(pointer, size) }.to_vec();
                copy.push(copy_started.elapsed().as_nanos());
                unsafe { super::free(pointer as *mut core::ffi::c_void) };
                black_box(bytes);
            }
            raw.sort_unstable();
            copy.sort_unstable();
            println!(
                "compile split source_bytes={} raw_compile_median_us={:.2} output_copy_median_us={:.2}",
                source.len(),
                raw[ITERATIONS / 2] as f64 / 1000.0,
                copy[ITERATIONS / 2] as f64 / 1000.0,
            );
        }
    }

    #[test]
    fn init_lua_sections_and_wrappers_compile() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../env/init.lua");
        let source = std::fs::read_to_string(path).expect("read env/init.lua")
            .replace("\r\n", "\n").replace('\r', "\n");
        let section = |start: &str, end: &str| -> &str {
            let (_, tail) = source.split_once(start).expect(start);
            let (body, _) = tail.split_once(end).expect(end);
            body.trim()
        };
        super::compile(section("-- @section bootstrap", "-- @section prelude"))
            .expect("bootstrap section compiles");
        super::compile(section("-- @section prelude", "-- @section post-http"))
            .expect("prelude section compiles");
        super::compile(section("-- @section post-http", "-- @section httpget-guard"))
            .expect("post-http section compiles");
        super::compile(section("-- @section httpget-guard", "-- @section runtime-wrappers"))
            .expect("httpget-guard section compiles");
        let (_, mut rest) = source.split_once("-- @section runtime-wrappers\n")
            .expect("runtime wrappers marker");
        let mut count = 0usize;
        while let Some((_, tail)) = rest.split_once("-- @wrapper ") {
            let end = tail.find("\n-- @wrapper ").unwrap_or(tail.len());
            let (name, body) = tail[..end].split_once('\n').expect("wrapper name");
            if name != "actor.SOURCE_PREFIX" && name != "actor.SOURCE_SUFFIX" {
                super::compile(body.trim()).unwrap_or_else(|error| {
                    panic!("runtime wrapper {name} does not compile: {error}")
                });
                count += 1;
            }
            rest = &tail[end..];
            if rest.is_empty() { break; }
        }
        assert_eq!(count, 28, "runtime wrapper count changed");
    }
}

            
           
                 

                       
                                                            
                                           
                                                             
                                              
                                                                 
                                                                                                                          
                                                            
                                                                                         
                                                          
                                                   
                                                                  
                                                                                      
                                                         
                                           
     

                                   
                              
                                                              
     

                                                          
                
                                           
                                        
                                            
                                    
                                                                                                                        
                                                          
                                              
                                      
                                      
                                                                         
                                                  
                            
                          
         
     

           
                                                              
                                                                    
                                                     
                                                                                       
                                                                                  
             
         
     

           
                                                                  
                                                 
                                                            
                                                               
                                                      
         
     

           
                                                                        
                                                                 
                                                                         
                                                            
                                                                                                       
                                                                                             
                                               
                                                           
     

           
                                           
                                                               
                                                                                  
                                                                                 
                                                                                   
     

           
                                
                                                                       
                                 
                                              
     

           
                                           
                                                                                            
                                                                                   
                                       
                                                                                         
                                                        
                                                                                           
                                                        
     

           
                                              
                       
                                                                
                                                                                                                        
                                                                                                                                                                                                                                     
           
                                                          
                                                  
         
     

           
                                
                                                                   
                                   
     
 
