                                                                         
                                                           
use std::{arch::asm, ffi::c_char, sync::atomic::{AtomicI64, AtomicUsize, Ordering}};

use guest::{layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NIL, TAG_NUMBER,
    TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE},
    memory::{plausible_ptr, read_ptr, read_raw, read_u32, read_u8,
        write_ptr, write_raw}, Guest};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const CLICK_VTABLE_RVA: usize = 0x7166190;
const MOUSE_CLICK_RVA: usize = 0x56f197c;
const RIGHT_CLICK_RVA: usize = 0x56f1b0c;
const SHARED_PLAYER_RVA: usize = 0x21a0a65;
const SIGNAL_FIRE_RVA: usize = 0x24105d0;
const WEAK_RELEASE_RVA: usize = 0x2c9ee20;
const MOUSE_CLICK_MEMBER_RVA: usize = 0x73e6188;
const RIGHT_CLICK_MEMBER_RVA: usize = 0x73e6350;
const HOVER_ENTER_MEMBER_RVA: usize = 0x73e6220;
const HOVER_LEAVE_MEMBER_RVA: usize = 0x73e62b8;
const HOVER_ENTER_SIGNAL: usize = 0x100;
const HOVER_LEAVE_SIGNAL: usize = 0x108;
const TAG_USERDATA: u32 = 8;
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);


struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClickEvent { MouseClick, RightMouseClick, MouseHoverEnter, MouseHoverLeave }

impl ClickEvent {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "MouseClick" => Some(Self::MouseClick),
            "RightMouseClick" => Some(Self::RightMouseClick),
            "MouseHoverEnter" => Some(Self::MouseHoverEnter),
            "MouseHoverLeave" => Some(Self::MouseHoverLeave),
            _ => None,
        }
    }

    fn local_hover_member(self) -> Option<usize> {
        match self {
            Self::MouseHoverEnter => Some(HOVER_ENTER_SIGNAL),
            Self::MouseHoverLeave => Some(HOVER_LEAVE_SIGNAL),
            _ => None,
        }
    }
}

fn slot(lua_state: usize, index: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let address = base.checked_add(index.checked_mul(TVALUE_STRIDE)?)?;
    (top >= address + TVALUE_STRIDE).then_some(address)
}

fn event_arg(lua_state: usize) -> Result<ClickEvent, String> {
    let Some(cell) = slot(lua_state, 2) else { return Ok(ClickEvent::MouseClick); };
    let tag = read_u32(cell + 12).ok_or("event argument is unreadable")?;
    if tag == TAG_NIL { return Ok(ClickEvent::MouseClick); }
    if tag != TAG_STRING { return Err("event must be a string".into()); }
    let string = read_ptr(cell).filter(|&p| plausible_ptr(p))
        .ok_or("event string is unreadable")?;
    let len = read_u32(string + TSTRING_LEN).ok_or("event string is unreadable")? as usize;
    if len > 64 { return Err("event name is too long".into()); }
    let mut bytes = vec![0; len];
    if !read_raw(string + TSTRING_DATA, &mut bytes) {
        return Err("event string is unreadable".into());
    }
    let name = String::from_utf8(bytes).map_err(|_| "event name is not UTF-8")?;
    ClickEvent::parse(&name).ok_or_else(|| format!("unsupported ClickDetector event: {name}"))
}

fn distance_arg(lua_state: usize) -> Result<f32, String> {
    let Some(cell) = slot(lua_state, 1) else { return Ok(0.0); };
    let tag = read_u32(cell + 12).ok_or("distance argument is unreadable")?;
    if tag == TAG_NIL { return Ok(0.0); }
    if tag != TAG_NUMBER { return Err("distance must be a number".into()); }
    let mut raw = [0; 8];
    if !read_raw(cell, &mut raw) { return Err("distance is unreadable".into()); }
    let value = f64::from_le_bytes(raw);
    if !value.is_finite() || value < 0.0 || value > f32::MAX as f64 {
        return Err("distance must be a finite nonnegative number".into());
    }
    Ok(value as f32)
}

fn detector_arg(lua_state: usize, image: usize, guest: &Guest) -> Result<usize, String> {
    let cell = slot(lua_state, 0).ok_or("ClickDetector argument is required")?;
    if read_u32(cell + 12) != Some(TAG_USERDATA) {
        return Err("first argument must be a ClickDetector".into());
    }
    let userdata = read_ptr(cell).filter(|&p| plausible_ptr(p))
        .ok_or("ClickDetector userdata is unreadable")?;
    if read_u8(userdata + 1) != Some(TAG_USERDATA as u8) {
        return Err("first argument must be a ClickDetector".into());
    }
    let detector = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))
        .ok_or("ClickDetector instance is unreadable")?;
    let mut class = String::new();
    if !guest.is_instance(detector) || !guest.class_name(detector, &mut class)
        || class != "ClickDetector" || read_ptr(detector) != Some(image + CLICK_VTABLE_RVA) {
        return Err("first argument must be a current-build ClickDetector".into());
    }
    Ok(detector)
}

fn verified_code(image: usize, rva: usize, prologue: &[u8]) -> bool {
    let mut bytes = vec![0; prologue.len()];
    read_raw(image + rva, &mut bytes) && bytes == prologue
}

fn build_verified(image: usize) -> bool {
    let common = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x83, 0xec, 0x30];
    let shared = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xec, 0x18];
    let signal = [0x55, 0x48, 0x89, 0xe5, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x83, 0xec, 0x48];
    let weak_release = [0x48, 0x8b, 0x47, 0x10, 0x48, 0x85, 0xc0, 0x74, 0x13];
    verified_code(image, MOUSE_CLICK_RVA, &common)
        && verified_code(image, RIGHT_CLICK_RVA, &common)
        && verified_code(image, SHARED_PLAYER_RVA, &shared)
        && verified_code(image, SIGNAL_FIRE_RVA, &signal)
        && verified_code(image, WEAK_RELEASE_RVA, &weak_release)
        && read_ptr(image + MOUSE_CLICK_MEMBER_RVA) == Some(0xf0)
        && read_ptr(image + RIGHT_CLICK_MEMBER_RVA) == Some(0xf8)
        && read_ptr(image + HOVER_ENTER_MEMBER_RVA) == Some(HOVER_ENTER_SIGNAL)
        && read_ptr(image + HOVER_LEAVE_MEMBER_RVA) == Some(HOVER_LEAVE_SIGNAL)
}

fn push_cell(lua_state: usize, value: u64, tag: u32) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}

fn result(lua_state: usize, outcome: Result<(), String>) -> i32 {
    match outcome {
        Ok(()) => push_cell(lua_state, 1, TAG_BOOLEAN),
        Err(reason) => {
            if push_cell(lua_state, 0, TAG_NIL) == 0 { return 0; }
            if crate::native::fs::push_bytes(lua_state, reason.as_bytes()) == 1 { 2 } else { 1 }
        }
    }
}

                                                                            
                                                                      
unsafe fn release_shared_player(pair: &[usize; 2]) {
    let control = pair[1];
    if control == 0 { return; }
    let strong = &*((control + 8) as *const AtomicI64);
    if strong.fetch_sub(1, Ordering::AcqRel) == 0 {
        let vtable = *(control as *const usize);
        let dispose: unsafe extern "sysv64" fn(usize) = std::mem::transmute(*((vtable + 0x10) as *const usize));
        dispose(control);
        let weak_release: unsafe extern "sysv64" fn(usize) =
            std::mem::transmute(IMAGE_BASE.load(Ordering::Relaxed) + WEAK_RELEASE_RVA);
        weak_release(control);
    }
}

fn fire(image: usize, detector: usize, player: usize, distance: f32, event: ClickEvent) -> Result<(), String> {
    type Click = unsafe extern "sysv64" fn(usize, usize, f32);
    let call = match event {
        ClickEvent::MouseClick => Some(MOUSE_CLICK_RVA),
        ClickEvent::RightMouseClick => Some(RIGHT_CLICK_RVA),
        ClickEvent::MouseHoverEnter | ClickEvent::MouseHoverLeave => None,
    };
    if let Some(rva) = call {
        let status: Result<(), u32> = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
            || unsafe {
                let dispatch: Click = std::mem::transmute(image + rva);
                dispatch(detector, player, distance);
                Ok(())
            },
            Err,
        ));
        return status.map_err(|code| format!("native ClickDetector dispatch faulted ({code:#x})"));
    }
    let mut pair = [0usize; 2];
    let constructed: Result<(), u32> = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
        || unsafe {
            let construct: unsafe extern "sysv64" fn(*mut usize, usize) =
                std::mem::transmute(image + SHARED_PLAYER_RVA);
            construct(pair.as_mut_ptr(), player);
            Ok(())
        },
        Err,
    ));
    constructed.map_err(|code| format!("native Player ownership faulted ({code:#x})"))?;

    let member = event.local_hover_member()
        .ok_or("ClickDetector event has no local hover signal")?;
    let fired: Result<(), u32> = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
        || unsafe {
            let signal: unsafe extern "sysv64" fn(usize, *const usize) =
                std::mem::transmute(image + SIGNAL_FIRE_RVA);
            signal(detector + member, pair.as_ptr());
            Ok(())
        },
        Err,
    ));
                                                                           
    let released: Result<(), u32> = guest::exec::with_guest_fs(|| elixir_win::guard::guarded(
        || unsafe { release_shared_player(&pair); Ok(()) },
        Err,
    ));
    fired.map_err(|code| format!("native hover dispatch faulted ({code:#x})"))?;
    released.map_err(|code| format!("native Player release faulted ({code:#x})"))
}

unsafe extern "sysv64" fn fireclickdetector_raw(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let outcome = (|| {
        let image = IMAGE_BASE.load(Ordering::Relaxed);
        if image == 0 || !build_verified(image) {
            return Err("ClickDetector dispatch is not verified for this game build".into());
        }
        let mut guest = Guest::new();
        if !guest.attach_at(image) || guest.image_base() != image {
            return Err("game DataModel is unavailable".into());
        }
        let detector = detector_arg(lua_state, image, &guest)?;
        let distance = distance_arg(lua_state)?;
        let event = event_arg(lua_state)?;
        let player = guest.local_player();
        let mut class = String::new();
        if !guest.is_instance(player) || !guest.class_name(player, &mut class) || class != "Player" {
            return Err("local Player is unavailable".into());
        }
        fire(image, detector, player, distance, event)
    })();
    result(lua_state, outcome)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    if !build_verified(snapshot.image_base) {
        return Err("ClickDetector dispatch is not verified for this game build".into());
    }
    IMAGE_BASE.store(snapshot.image_base, Ordering::Relaxed);
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, fireclickdetector_raw,
            c"__synx_fireclickdetector_raw".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_fireclickdetector_raw".as_ptr());
    });
    Ok(())
}

            
           
                 
           
                           
                                                                                                                  
     
           
                                 
                                                                                  
                                                                                            
                                                                                            
                                                               
     
           
                                      
                                                                                                      
                                                                    
     
 

/// Former `-- @wrapper click.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local fire_raw = __synx_fireclickdetector_raw
function fireclickdetector(detector, distance, event)
    local ok, reason = fire_raw(detector, distance, event)
    assert(ok, reason or "fireclickdetector failed")
end"#;