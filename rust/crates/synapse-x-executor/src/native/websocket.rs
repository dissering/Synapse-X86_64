                                                                                
                                                                            

use std::arch::asm;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{read_ptr, read_u32, read_window, write_ptr, write_raw};

use super::last_winhttp_error;

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;
const SECURE: u32 = 0x0080_0000;
const UPGRADE_TO_WEB_SOCKET: u32 = 114;
const HTTP_QUERY_STATUS_CODE: u32 = 19;
const HTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const BINARY_MESSAGE: u32 = 0;
const UTF8_MESSAGE: u32 = 2;
const MAX_MESSAGE: usize = 1024 * 1024;
const MAX_EVENTS: usize = 64;
const ERROR_WINHTTP_TIMEOUT: u32 = 12002;
// Resolve, connect, send, receive in ms. The receive loop retries on timeout,
// so a long receive window does not delay a requested close.
const TIMEOUT_RESOLVE_MS: i32 = 5_000;
const TIMEOUT_CONNECT_MS: i32 = 15_000;
const TIMEOUT_SEND_MS: i32 = 30_000;
const TIMEOUT_RECEIVE_MS: i32 = 60_000;


#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> usize;
    fn WinHttpConnect(session: usize, host: *const u16, port: u16, reserved: u32) -> usize;
    fn WinHttpOpenRequest(connect: usize, method: *const u16, path: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> usize;
    fn WinHttpSetTimeouts(handle: usize, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpSetOption(handle: usize, option: u32, buffer: *const c_void, length: u32) -> i32;
    fn WinHttpSendRequest(handle: usize, headers: *const u16, headers_len: u32, body: *const c_void, body_len: u32, total_len: u32, context: usize) -> i32;
    fn WinHttpReceiveResponse(handle: usize, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(handle: usize, level: u32, name: *const u16, buffer: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
    fn WinHttpWebSocketCompleteUpgrade(request: usize, context: usize) -> usize;
    fn WinHttpWebSocketSend(socket: usize, kind: u32, buffer: *const c_void, length: u32) -> u32;
    fn WinHttpWebSocketReceive(socket: usize, buffer: *mut c_void, length: u32, read: *mut u32, kind: *mut u32) -> u32;
    fn WinHttpWebSocketShutdown(socket: usize, status: u16, reason: *const c_void, length: u32) -> u32;
    fn WinHttpCloseHandle(handle: usize) -> i32;
}

fn wide(value: &str) -> Vec<u16> { value.encode_utf16().chain(std::iter::once(0)).collect() }
struct Handle(usize);
impl Handle {
    fn new(value: usize) -> Result<Self, String> {
        if value == 0 { Err(last_winhttp_error()) } else { Ok(Self(value)) }
    }
}
impl Drop for Handle { fn drop(&mut self) { unsafe { WinHttpCloseHandle(self.0); } } }
fn check(ok: i32) -> Result<(), String> {
    if ok != 0 { Ok(()) } else { Err(last_winhttp_error()) }
}

#[derive(Debug, PartialEq, Eq)]
struct Url { secure: bool, host: String, port: u16, path: String }
fn parse_url(input: &str) -> Result<Url, String> {
    if input.len() > 8192 || input.bytes().any(|b| b <= 0x20 || b == 0x7f) || input.contains(['#', '\\']) {
        return Err("invalid WebSocket URL".into());
    }
    let (scheme, rest) = input.split_once("://").ok_or("WebSocket URL requires a scheme")?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "wss" => true, "ws" => false, _ => return Err("WebSocket URL must use ws or wss".into()),
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() || authority.contains('@') { return Err("invalid WebSocket host".into()); }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let (host, suffix) = stripped.split_once(']').ok_or("invalid IPv6 host")?;
        host.parse::<std::net::Ipv6Addr>().map_err(|_| "invalid IPv6 host")?;
        let port = if suffix.is_empty() { None } else { Some(suffix.strip_prefix(':').ok_or("invalid port")?) };
        (host, port)
    } else {
        match authority.rsplit_once(':') { Some((host, port)) => (host, Some(port)), None => (authority, None) }
    };
    if host.is_empty() || host.contains(['/', '[', ']']) || host.contains(':') && !authority.starts_with('[') {
        return Err("invalid WebSocket host".into());
    }
    let port = match port {
        Some(value) => value.parse::<u16>().ok().filter(|&p| p != 0).ok_or("invalid WebSocket port")?,
        None if secure => 443, None => 80,
    };
    let suffix = &rest[end..];
    let path = if suffix.is_empty() { "/".to_string() }
        else if suffix.starts_with('?') { format!("/{suffix}") } else { suffix.to_string() };
    Ok(Url { secure, host: host.into(), port, path })
}

enum Event { Message(Vec<u8>), Close }
struct State { events: VecDeque<Event>, closed: bool }
struct Socket {
    websocket: Handle,
    _connection: Handle,
    _session: Handle,
    state: Mutex<State>,
    send_lock: Mutex<()>,
    close_requested: AtomicBool,
}
impl Socket {
    fn enqueue(&self, event: Event) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if state.closed { return false; }
        if state.events.len() >= MAX_EVENTS && matches!(event, Event::Message(_)) {
                                                                         
                                                    
            state.closed = true;
            state.events.push_back(Event::Close);
            return false;
        }
        if matches!(event, Event::Close) { state.closed = true; }
        state.events.push_back(event);
        true
    }
    fn receive(self: Arc<Self>) {
        let mut message = Vec::new();
        loop {
            let mut buffer = [0u8; 16 * 1024];
            let mut count = 0u32;
            let mut kind = 0u32;
            let status = unsafe { WinHttpWebSocketReceive(self.websocket.0, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut count, &mut kind) };
            if status == ERROR_WINHTTP_TIMEOUT && !self.close_requested.load(Ordering::Acquire) { continue; }
            if status != 0 { break; }
            if kind == 4 {
                if !self.close_requested.swap(true, Ordering::AcqRel) {
                    unsafe { WinHttpWebSocketShutdown(self.websocket.0, 1000, null(), 0); }
                }
                break;
            }
            if count as usize > buffer.len() || message.len() + count as usize > MAX_MESSAGE { break; }
            message.extend_from_slice(&buffer[..count as usize]);
            if kind == 0 || kind == 2 {
                if !self.enqueue(Event::Message(std::mem::take(&mut message))) {
                    self.close_requested.store(true, Ordering::Release);
                    unsafe { WinHttpWebSocketShutdown(self.websocket.0, 1009, null(), 0); }
                    break;
                }
            } else if kind != 1 && kind != 3 { break; }
            if self.close_requested.load(Ordering::Acquire) { break; }
        }
        self.enqueue(Event::Close);
    }
}

static SOCKETS: OnceLock<Mutex<HashMap<u64, Arc<Socket>>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static IMAGE_BASE: OnceLock<usize> = OnceLock::new();
fn sockets() -> &'static Mutex<HashMap<u64, Arc<Socket>>> { SOCKETS.get_or_init(|| Mutex::new(HashMap::new())) }

fn connect(url: &str) -> Result<u64, String> {
    let url = parse_url(url)?;
    // Same client agent as the HTTP path so services that whitelist Roblox
    // recognise the WebSocket handshake too.
    let session = Handle::new(unsafe { WinHttpOpen(wide("Roblox/WinInet").as_ptr(), 0, null(), null(), 0) })?;
    check(unsafe { WinHttpSetTimeouts(session.0, TIMEOUT_RESOLVE_MS,
        TIMEOUT_CONNECT_MS, TIMEOUT_SEND_MS, TIMEOUT_RECEIVE_MS) })?;
    let connection = Handle::new(unsafe { WinHttpConnect(session.0, wide(&url.host).as_ptr(), url.port, 0) })?;
    let request = Handle::new(unsafe { WinHttpOpenRequest(connection.0, wide("GET").as_ptr(), wide(&url.path).as_ptr(), null(), null(), null(), if url.secure { SECURE } else { 0 }) })?;
    check(unsafe { WinHttpSetOption(request.0, UPGRADE_TO_WEB_SOCKET, null(), 0) })?;
    check(unsafe { WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) })?;
    check(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;
    let mut status = 0u32;
    let mut size = 4u32;
    check(unsafe { WinHttpQueryHeaders(request.0, HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER, null(), (&mut status as *mut u32).cast(), &mut size, null_mut()) })?;
    if status != 101 { return Err(format!("WebSocket upgrade returned HTTP {status}")); }
    let websocket = Handle::new(unsafe { WinHttpWebSocketCompleteUpgrade(request.0, 0) })?;
    drop(request);
    let socket = Arc::new(Socket {
        websocket, _connection: connection, _session: session,
        state: Mutex::new(State { events: VecDeque::new(), closed: false }),
        send_lock: Mutex::new(()), close_requested: AtomicBool::new(false),
    });
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    sockets().lock().unwrap_or_else(|p| p.into_inner()).insert(id, socket.clone());
    if let Err(error) = std::thread::Builder::new().name(format!("synapse-websocket-{id}")).spawn(move || socket.receive()) {
        sockets().lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
        return Err(format!("cannot start WebSocket receiver: {error}"));
    }
    Ok(id)
}

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
    fn restore(&self) { unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); } }
}
impl Drop for FsRestore {
    fn drop(&mut self) { self.restore(); }
}
fn slot(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let address = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    (address.checked_add(TVALUE_STRIDE)? <= top).then_some(address)
}
fn string_arg(lua_state: usize, index: usize, max: usize) -> Option<Vec<u8>> {
    let slot = slot(lua_state, index)?;
    if read_u32(slot + 12)? != TAG_STRING { return None; }
    let text = read_ptr(slot)?;
    let len = read_u32(text + TSTRING_LEN)? as usize;
    if len > max { return None; }
    let bytes = read_window(text + TSTRING_DATA, len);
    (bytes.len() == len).then_some(bytes)
}
fn id_arg(lua_state: usize) -> Option<u64> {
    let slot = slot(lua_state, 1)?;
    if read_u32(slot + 12)? != TAG_NUMBER { return None; }
    let number = f64::from_bits(read_ptr(slot)? as u64);
    if !number.is_finite() || number < 1.0 || number > (1u64 << 52) as f64 || number.fract() != 0.0 { return None; }
    Some(number as u64)
}
fn bool_arg(lua_state: usize, index: usize) -> bool {
    let Some(slot) = slot(lua_state, index) else { return false; };
    if read_u32(slot + 12) != Some(TAG_BOOLEAN) { return false; }
    read_ptr(slot).unwrap_or(0) != 0
}
fn push_number(lua_state: usize, number: f64) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&number.to_bits().to_le_bytes());
    cell[12..].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}
fn push_nil(lua_state: usize) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if write_raw(top, &[0u8; TVALUE_STRIDE]) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}
fn push_string(lua_state: usize, data: &[u8]) -> i32 {
    let Some(base) = IMAGE_BASE.get().copied() else { return 0; };
    let push: unsafe extern "sysv64" fn(usize, *const u8, usize) = unsafe { std::mem::transmute(base + PUSH_LSTRING_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, data.as_ptr(), data.len()); });
    1
}
fn get_socket(id: u64) -> Option<Arc<Socket>> {
    sockets().lock().unwrap_or_else(|p| p.into_inner()).get(&id).cloned()
}
unsafe extern "sysv64" fn connect_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result = string_arg(lua_state, 1, 8192)
        .ok_or_else(|| "WebSocket.connect expects a URL".to_string())
        .and_then(|bytes| String::from_utf8(bytes).map_err(|_| "WebSocket URL is not UTF-8".to_string()))
        .and_then(|url| connect(&url));
    fs.restore();
    match result {
        Ok(id) => push_number(lua_state, id as f64),
        Err(error) => { if push_nil(lua_state) == 0 { 0 } else { push_string(lua_state, error.as_bytes()) + 1 } }
    }
}
unsafe extern "sysv64" fn send_callback(lua_state: usize) -> i32 {
    let fs = FsRestore::new();
    let result: Result<(), String> = (|| {
        let id = id_arg(lua_state).ok_or("invalid WebSocket handle")?;
        let message = string_arg(lua_state, 2, MAX_MESSAGE).ok_or("Send expects a string up to 1 MiB")?;
        let is_binary = bool_arg(lua_state, 3);
        if !is_binary {
            std::str::from_utf8(&message).map_err(|_| "Send expects UTF-8 text")?;
        }
        let socket = get_socket(id).ok_or("WebSocket is closed")?;
        let _send = socket.send_lock.lock().unwrap_or_else(|p| p.into_inner());
        if socket.close_requested.load(Ordering::Acquire)
            || socket.state.lock().unwrap_or_else(|p| p.into_inner()).closed {
            return Err("WebSocket is closed".into());
        }
        let kind = if is_binary { BINARY_MESSAGE } else { UTF8_MESSAGE };
        let status = unsafe { WinHttpWebSocketSend(socket.websocket.0, kind, message.as_ptr().cast(), message.len() as u32) };
        if status == 0 { Ok(()) } else { Err(format!("WebSocket send failed: {status}")) }
    })();
    fs.restore();
    match result {
        Ok(()) => push_number(lua_state, 1.0),
        Err(error) => { if push_nil(lua_state) == 0 { 0 } else { push_string(lua_state, error.as_bytes()) + 1 } }
    }
}
unsafe extern "sysv64" fn close_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    if let Some(socket) = id_arg(lua_state).and_then(get_socket) {
        if !socket.close_requested.swap(true, Ordering::AcqRel) {
            let _send = socket.send_lock.lock().unwrap_or_else(|p| p.into_inner());
            unsafe { WinHttpWebSocketShutdown(socket.websocket.0, 1000, null(), 0); }
            socket.enqueue(Event::Close);
        }
    }
    0
}
unsafe extern "sysv64" fn poll_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(id) = id_arg(lua_state) else { return push_number(lua_state, 2.0); };
    let socket = get_socket(id);
    let Some(socket) = socket else { return push_number(lua_state, 2.0); };
    let event = socket.state.lock().unwrap_or_else(|p| p.into_inner()).events.pop_front();
    match event {
        None => push_number(lua_state, 0.0),
        Some(Event::Message(bytes)) => {
            if push_number(lua_state, 1.0) == 0 { 0 } else { push_string(lua_state, &bytes) + 1 }
        }
        Some(Event::Close) => {
            sockets().lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
            push_number(lua_state, 2.0)
        }
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    IMAGE_BASE.get_or_init(|| snapshot.image_base);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_ws_connect", connect_callback as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_ws_send", send_callback as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_ws_close", close_callback as unsafe extern "sysv64" fn(usize) -> i32),
            (c"__synx_ws_poll", poll_callback as unsafe extern "sysv64" fn(usize) -> i32),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

            
           
                 
                       
                             
                               
                              
                                       
           
                                               
                                                                                                                                                      
                                                                         
                                                                                                              
                                                              
         
                                                                                                         
     
           
                                                                  
                             
                                                                              
                                                                                
                                                                               
          
                                                        
                                     
                                                        
                                                 
                                          
                                                                                    
                                                          
     
           
                                                     
                             
                                                                              
                                                                                
                                                                               
          
                                                                                          
                                                                       
                                                 
                              
                                                       
                                
                                                                                            
         
                                                                   
     
           
                                                      
                                                                 
                                                         
                                                 
                                                             
                                                                           
                                         
                                                   
                                        
                                                      
                                      
                                              
             
                                                           
                                                                                           
                                                                                       
                                                                                                       
                                                                                  
                                                                                                                                                               
                                      
                                                    
                                            
                                            
                                                    
                               
                                    
                                                  
                                             
                                                     
                                                                                             
                                          
                                                                              
                                                  
                                                     
                                                  
                                                     
                                    
                                                           
                                                  
           
                                                                          
                                             
                                                                                                                      
                                                               
                                    
                                         
                                                                        
                         
                                                                                                          
                                            
                                                                      
             
         
                                                                  
                                              
                               
     
 

/// Former `-- @wrapper websocket.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"WebSocket = WebSocket or {}

local function signal()
    local listeners = {}
    local event = {}
    local function connect(callback, once)
        assert(type(callback) == "function", "Connect expects a function")
        local record = { callback = callback, once = once }
        local connection = { Connected = true }
        function connection:Disconnect()
            self.Connected = false
            listeners[record] = nil
        end
        record.connection = connection
        listeners[record] = true
        return connection
    end
    function event:Connect(callback) return connect(callback, false) end
    function event:Once(callback) return connect(callback, true) end
    function event:Wait()
        assert(coroutine.isyieldable(), "Wait requires a yieldable thread")
        local waiting = coroutine.running()
        self:Once(function(...) task.spawn(waiting, ...) end)
        return coroutine.yield()
    end
    return event, function(...)
        local pending = {}
        for record in pairs(listeners) do pending[#pending + 1] = record end
        for _, record in ipairs(pending) do
            if record.connection.Connected then
                                                                              
                                                                                
                if record.once then record.connection:Disconnect() end
                task.spawn(record.callback, ...)
            end
        end
    end
end

function WebSocket.connect(url)
    assert(type(url) == "string", "WebSocket.connect expects a URL")
    local id, err = __synx_ws_connect(url)
    assert(id, err)
    local on_message, fire_message = signal()
    local on_close, fire_close = signal()
    local socket = { OnMessage = on_message, OnClose = on_close }
    local closed = false
    local closing = false
    function socket:Send(message, is_binary)
        assert(not closed and not closing, "WebSocket is closed")
        assert(type(message) == "string", "Send expects a string")
        local ok, reason = __synx_ws_send(id, message, is_binary == true)
        assert(ok, reason)
    end
    function socket:Close()
        if closed or closing then return end
        closing = true
        __synx_ws_close(id)
    end
    task.spawn(function()
        while not closed do
            local kind, payload = __synx_ws_poll(id)
            if kind == 1 then
                fire_message(payload)
            elseif kind == 2 then
                closed = true
                fire_close()
                break
            else
                task.wait(0.03)
            end
        end
    end)
    return socket
end
websocket = WebSocket
rawset(getgenv(), "websocket", WebSocket)"#;

#[cfg(test)]
mod tests {
    use super::WRAPPER_SOURCE;

    #[test]
    fn wrapper_source_keeps_the_websocket_surface() {
        for needle in [
            "WebSocket = WebSocket or {}",
            r#"rawset(getgenv(), "websocket", WebSocket)"#,
            "WebSocket is closed",
            "Wait requires a yieldable thread",
        ] {
            assert!(WRAPPER_SOURCE.contains(needle), "websocket wrapper lost {needle:?}");
        }
        crate::scripts::luau::compile(WRAPPER_SOURCE).expect("websocket wrapper source compiles");
    }
}