                                                                                     
   
//! The source is embedded at build time from a byte-for-byte upstream download.
                                                                       
                                                                    

use std::sync::Mutex;

use crate::{logging::trace, run_chunk, scripts::luau};

const SOURCE: &str = include_str!("../../../../vendor/dissering/Drawing.luau");
static PREFLIGHT_RESULT: Mutex<Option<(u64, bool)>> = Mutex::new(None);

// Match the upstream parent lookup and clean up the temporary ScreenGui.
                                                                          
                                                                            
const PREFLIGHT: &str = r#"
local gethui = getgenv().gethui
if type(gethui) ~= "function" then
    gethui = function()
        local success, result = pcall(function()
            return game:GetService("CoreGui")
        end)
        return success and result or game:GetService("Players").LocalPlayer:FindFirstChildOfClass("PlayerGui")
    end
end
local gui
local ok, reason = pcall(function()
    gui = Instance.new("ScreenGui")
    gui.Name = "DrawingLib"
    gui.DisplayOrder = 999999
    gui.IgnoreGuiInset = true
    gui.ResetOnSpawn = false
    gui.Parent = gethui()
end)
if gui then pcall(function() gui:Destroy() end) end
return ok and "DRAWING_GUI_READY" or "DRAWING_GUI_UNAVAILABLE: " .. tostring(reason)
"#;

const PREFIX: &str = r#"
local environment = getgenv()
local previous_gethui = environment.gethui
local previous_drawing = environment.Drawing
local previous_isrenderobj = environment.isrenderobj
local previous_cleardrawcache = environment.cleardrawcache
local previous_getrenderproperty = environment.getrenderproperty
local previous_setrenderproperty = environment.setrenderproperty
local installed, reason = pcall(function()
"#;

const SUFFIX: &str = r#"
end)
if not installed then
    environment.gethui = previous_gethui
    environment.Drawing = previous_drawing
    environment.isrenderobj = previous_isrenderobj
    environment.cleardrawcache = previous_cleardrawcache
    environment.getrenderproperty = previous_getrenderproperty
    environment.setrenderproperty = previous_setrenderproperty
    return "native Drawing retained: " .. tostring(reason)
end
return "upstream Drawing.luau active"
"#;

fn guarded_source() -> String {
    let mut source = String::with_capacity(PREFIX.len() + SOURCE.len() + SUFFIX.len() + 2);
    source.push_str(PREFIX);
    source.push_str(SOURCE);
    source.push_str(SUFFIX);
    source
}

pub fn preflight(generation: u64) -> Result<(), String> {
    let compiled = luau::compile(PREFLIGHT);
    let result = compiled
        .and_then(|bytecode| run_chunk(&bytecode, "synx_drawing_library_preflight"));
    let stored = match &result {
        Ok(preflight) => {
            let ready = preflight.trim_matches('"') == "DRAWING_GUI_READY";
            if !ready {
                trace::info(&format!("upstream Drawing.luau inactive: {preflight}; native renderer retained"));
            }
            Some((generation, ready))
        }
        Err(_) => None,
    };
    *PREFLIGHT_RESULT.lock().unwrap_or_else(|poison| poison.into_inner()) = stored;
    result.map(|_| ())
}

pub fn install_after_preflight(generation: u64) -> Result<(), String> {
    let ready = PREFLIGHT_RESULT.lock().unwrap_or_else(|poison| poison.into_inner())
        .as_ref()
        .filter(|(saved_generation, _)| *saved_generation == generation)
        .map(|(_, ready)| *ready)
        .ok_or("Drawing preflight did not run in this session")?;
    if !ready { return Ok(()); }
    let result = run_chunk(&luau::compile(&guarded_source())?, "synx_drawing_library")?;
    trace::info(&format!("Drawing.luau bootstrap: {result}"));
    Ok(())
}

            
           
           
                                   
                                                             
                                                                
                                                                        
     

           
                                                               
                                                                
                                                                    
                                                                              
     
 
