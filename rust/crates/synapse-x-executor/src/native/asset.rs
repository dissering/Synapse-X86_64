                                                                           

use std::arch::asm;
use std::collections::HashMap;
use std::ffi::c_char;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use sha3::{Digest, Sha3_256};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CACHED_ASSETS: usize = 256;
const ASSET_NAMESPACE: &str = "synapse_x_executor";
static ASSET_ROOT: OnceLock<PathBuf> = OnceLock::new();
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
static ASSET_CACHE: OnceLock<Mutex<HashMap<(PathBuf, PathBuf), CachedAsset>>> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: SystemTime,
}

impl FileStamp {
    fn read(metadata: &fs::Metadata) -> Option<Self> {
        Some(Self { len: metadata.len(), modified: metadata.modified().ok()? })
    }
}

#[derive(Clone)]
struct CachedAsset {
    source_stamp: FileStamp,
    destination_stamp: FileStamp,
    destination: PathBuf,
    uri: String,
}

fn asset_cache() -> &'static Mutex<HashMap<(PathBuf, PathBuf), CachedAsset>> {
    ASSET_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for FsRestore {
    fn drop(&mut self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

fn asset_root_for_app(app_dir: &Path) -> Option<PathBuf> {
    if !app_dir.join("lib").join("libroblox.so").is_file() { return None; }
    let root = app_dir.join("assets").join("ExtraContent");
    root.is_dir().then_some(root)
}

fn app_dir_from_args(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--app-dir" { return args.next().map(PathBuf::from); }
    }
    None
}

fn extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    (ext.len() <= 12 && !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(ext)
}

fn content_name(bytes: &[u8], extension: &str) -> String {
    let digest = Sha3_256::digest(bytes);
    let mut hex = String::with_capacity(64 + extension.len() + 1);
    for byte in digest { hex.push_str(&format!("{byte:02x}")); }
    format!("{hex}.{extension}")
}

fn stage_asset(source: &Path, workspace: &Path, root: &Path) -> Option<String> {
    let workspace = fs::canonicalize(workspace).ok()?;
    let source = fs::canonicalize(source).ok()?;
    if !source.starts_with(&workspace) { return None; }
    let source_metadata = source.metadata().ok()?;
    if !source_metadata.is_file() || source_metadata.len() > MAX_ASSET_BYTES { return None; }
    let extension = extension(&source)?;
    let root = fs::canonicalize(root).ok()?;
    let destination_dir = root.join(ASSET_NAMESPACE);
    let cache_key = (source.clone(), root.clone());
    let source_stamp = FileStamp::read(&source_metadata);
    if let Some(stamp) = source_stamp {
        let cached = asset_cache().lock().unwrap_or_else(|poison| poison.into_inner())
            .get(&cache_key).filter(|item| item.source_stamp == stamp).cloned();
        if let Some(cached) = cached {
            let destination_valid = fs::canonicalize(&destination_dir).ok()
                .is_some_and(|dir| dir.starts_with(&root))
                && fs::symlink_metadata(&cached.destination).ok().is_some_and(|metadata|
                    metadata.is_file() && !metadata.file_type().is_symlink()
                        && FileStamp::read(&metadata) == Some(cached.destination_stamp));
            if destination_valid { return Some(cached.uri); }
        }
    }
    let bytes = fs::read(&source).ok()?;
    if bytes.len() as u64 > MAX_ASSET_BYTES { return None; }
    let name = content_name(&bytes, &extension);
    fs::create_dir_all(&destination_dir).ok()?;
                                                                             
                                                    
    if !fs::canonicalize(&destination_dir).ok()?.starts_with(&root) { return None; }
    let destination = destination_dir.join(&name);
    if destination.exists() {
        if fs::symlink_metadata(&destination).ok()?.file_type().is_symlink()
            || fs::read(&destination).ok()? != bytes { return None; }
    } else {
        let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temporary = destination_dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), serial));
        if fs::write(&temporary, &bytes).is_err() { return None; }
        if fs::rename(&temporary, &destination).is_err() {
            let _ = fs::remove_file(&temporary);
            if fs::symlink_metadata(&destination).ok()?.file_type().is_symlink()
                || fs::read(&destination).ok()? != bytes { return None; }
        }
    }
    let uri = format!("rbxasset://{ASSET_NAMESPACE}/{name}");
    let unchanged_source = source_stamp.filter(|stamp|
        source.metadata().ok().and_then(|metadata| FileStamp::read(&metadata)) == Some(*stamp));
    if let (Some(source_stamp), Some(destination_metadata)) =
        (unchanged_source, fs::symlink_metadata(&destination).ok()) {
        if destination_metadata.is_file() && !destination_metadata.file_type().is_symlink() {
            if let Some(destination_stamp) = FileStamp::read(&destination_metadata) {
                let mut cache = asset_cache().lock().unwrap_or_else(|poison| poison.into_inner());
                if cache.len() >= MAX_CACHED_ASSETS && !cache.contains_key(&cache_key) {
                    cache.clear();
                }
                cache.insert(cache_key, CachedAsset {
                    source_stamp, destination_stamp, destination, uri: uri.clone(),
                });
            }
        }
    }
    Some(uri)
}

unsafe extern "sysv64" fn getcustomasset(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let uri = crate::native::fs::path_arg(lua_state, 1)
        .and_then(|source| ASSET_ROOT.get().and_then(|root| stage_asset(&source, crate::native::fs::workspace(), root)));
    match uri {
        Some(uri) => crate::native::fs::push_bytes(lua_state, uri.as_bytes()),
        None => 0,
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let app_dir = app_dir_from_args(std::env::args_os()).ok_or("Synapse X runtime has no --app-dir argument")?;
    let root = asset_root_for_app(&app_dir).ok_or("app package content root is unavailable")?;
    ASSET_ROOT.get_or_init(|| root);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for name in [c"getcustomasset", c"getsynasset"] {
            push(snapshot.lua_state, getcustomasset, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

            
           
                 

           
                                           
                                                                                                              
                                                                                  
                                                                         
                                                               
                                                                              
                                                                          
                                                                 
     

           
                                                                         
                                                        
                                                               
                                                     
           
                                                  
                                                   
                                                
                                              
                                                   
                                                     
                                           
                                                                      
                                                                   
                                                                               
                                                                                            
                                                                          

                                                  
                                            
                                                                       
                                             
     
 

/// InsertService asset loading.
///
/// Startup stage `getobjects_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"function getobjects(asset)
    assert(type(asset) == "string", "getobjects expects an asset string")
    local service = game:GetService("InsertService")
    local ok, container = pcall(function() return service:LoadLocalAsset(asset) end)
    if not ok or typeof(container) ~= "Instance" then
        local id = tonumber(string.match(asset, "%d+"))
        assert(id, "getobjects expects an asset id")
        container = service:LoadAsset(id)
    end
    if container.ClassName == "Tool" then
        container.Parent = nil
        return { container }
    end
    local result = {}
    for _, child in ipairs(container:GetChildren()) do
        child.Parent = nil
        result[#result + 1] = child
    end
    container:Destroy()
    return result
end
get_objects = getobjects"#;
