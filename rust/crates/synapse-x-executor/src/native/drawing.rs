                                                                             
                                                                      

use std::arch::asm;
use std::collections::HashMap;
use std::ffi::c_char;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use guest::layout::{LS_BASE, LS_TOP, TAG_BOOLEAN, TAG_NUMBER, TAG_STRING, TSTRING_DATA, TSTRING_LEN, TVALUE_STRIDE};
use guest::memory::{plausible_ptr, read_ptr, read_raw, read_u32, write_ptr, write_raw};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x8;
const WS_EX_TRANSPARENT: u32 = 0x20;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const WS_EX_LAYERED: u32 = 0x80000;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const LWA_COLORKEY: u32 = 1;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SWP_NOACTIVATE: u32 = 0x10;
const SWP_SHOWWINDOW: u32 = 0x40;
const PM_REMOVE: u32 = 1;
const GW_OWNER: u32 = 4;
const PS_SOLID: i32 = 0;
const NULL_BRUSH: i32 = 5;
const TRANSPARENT: i32 = 1;
const TRANSPARENT_KEY: u32 = 0x00ff_00ff;
const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 2048 * 2048;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point { x: i32, y: i32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
#[repr(C)]
#[derive(Default)]
struct Msg { hwnd: isize, message: u32, wparam: usize, lparam: isize, time: u32, point: Point, private: u32 }
#[repr(C)]
struct WindowClass {
    size: u32, style: u32,
    proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cls_extra: i32, wnd_extra: i32, instance: isize, icon: isize, cursor: isize,
    background: isize, menu: *const u16, name: *const u16, icon_small: isize,
}
#[repr(C)]
struct BitmapInfoHeader {
    size: u32, width: i32, height: i32, planes: u16, bit_count: u16,
    compression: u32, image_size: u32, x_pixels_per_meter: i32,
    y_pixels_per_meter: i32, colors_used: u32, colors_important: u32,
}
#[repr(C)]
struct BitmapInfo { header: BitmapInfoHeader, color: u32 }

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(ex_style: u32, class: *const u16, title: *const u16,
        style: u32, x: i32, y: i32, width: i32, height: i32,
        parent: isize, menu: isize, instance: isize, param: *mut u8) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn PeekMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn EnumWindows(callback: unsafe extern "system" fn(isize, isize) -> i32, data: isize) -> i32;
    #[link_name = "GetWindowThreadProcessId"]
    fn DrawingGetWindowThreadProcessId(hwnd: usize, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn GetWindow(hwnd: isize, command: u32) -> isize;
    #[link_name = "GetForegroundWindow"]
    fn DrawingGetForegroundWindow() -> usize;
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: isize, point: *mut Point) -> i32;
    fn SetWindowPos(hwnd: isize, behind: isize, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn ShowWindow(hwnd: isize, command: i32) -> i32;
    fn SetLayeredWindowAttributes(hwnd: isize, color: u32, alpha: u8, flags: u32) -> i32;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateSolidBrush(color: u32) -> isize;
    fn FillRect(dc: isize, rect: *const Rect, brush: isize) -> i32;
    fn CreatePen(style: i32, width: i32, color: u32) -> isize;
    fn SelectObject(dc: isize, object: isize) -> isize;
    fn DeleteObject(object: isize) -> i32;
    fn GetStockObject(index: i32) -> isize;
    fn Rectangle(dc: isize, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    fn Ellipse(dc: isize, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    fn Polygon(dc: isize, points: *const Point, count: i32) -> i32;
    fn MoveToEx(dc: isize, x: i32, y: i32, old: *mut Point) -> i32;
    fn LineTo(dc: isize, x: i32, y: i32) -> i32;
    fn SetBkMode(dc: isize, mode: i32) -> i32;
    fn SetTextColor(dc: isize, color: u32) -> u32;
    fn TextOutW(dc: isize, x: i32, y: i32, text: *const u16, length: i32) -> i32;
    fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32,
        weight: i32, italic: u32, underline: u32, strikeout: u32, charset: u32,
        out_precision: u32, clip_precision: u32, quality: u32,
        pitch_family: u32, face: *const u16) -> isize;
    fn StretchDIBits(dc: isize, x_dest: i32, y_dest: i32, w_dest: i32, h_dest: i32,
        x_src: i32, y_src: i32, w_src: i32, h_src: i32, bits: *const u8,
        info: *const BitmapInfo, usage: u32, rop: u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetCurrentProcessId() -> u32;
}

#[derive(Clone, Copy)]
enum Kind { Square, Line, Circle, Text, Image, Triangle, Quad }
impl Kind {
    fn supports(self, property: &[u8]) -> bool {
        match property {
            b"Visible" | b"Color" | b"Transparency" | b"ZIndex" => true,
            b"Position" => matches!(self, Self::Square | Self::Circle | Self::Text | Self::Image),
            b"Size" => matches!(self, Self::Square | Self::Text | Self::Image),
            b"Filled" => matches!(self, Self::Square | Self::Circle | Self::Triangle | Self::Quad),
            b"Thickness" => matches!(self, Self::Square | Self::Line | Self::Circle | Self::Triangle | Self::Quad),
            b"Radius" | b"NumSides" => matches!(self, Self::Circle),
            b"From" | b"To" => matches!(self, Self::Line),
            b"Text" => matches!(self, Self::Text),
            b"Data" => matches!(self, Self::Image),
            b"PointA" | b"PointB" | b"PointC" => matches!(self, Self::Triangle | Self::Quad),
            b"PointD" => matches!(self, Self::Quad),
            _ => false,
        }
    }
}
struct ImagePixels {
    width: u32,
    height: u32,
    rgba: Arc<[u8]>,
    bgra: Vec<u8>,
}
#[derive(Clone)]
struct Shape {
    kind: Kind, visible: bool, filled: bool, color: u32, transparency: f64,
    x: f64, y: f64, width: f64, height: f64, radius: f64,
    from_x: f64, from_y: f64, to_x: f64, to_y: f64,
    thickness: f64, text: String, text_size: f64, image: Option<Arc<ImagePixels>>, z_index: i32,
    points: [(f64, f64); 4], num_sides: i32,
}
impl Shape {
    fn new(kind: Kind) -> Self {
        Self { kind, visible: false, filled: false, color: 0x00ff_ffff,
            transparency: 1.0, x: 0.0, y: 0.0, width: 0.0, height: 0.0,
            radius: 0.0, from_x: 0.0, from_y: 0.0, to_x: 0.0, to_y: 0.0,
            thickness: 1.0, text: String::new(), text_size: 14.0, image: None, z_index: 1,
            points: [(0.0, 0.0); 4], num_sides: 64 }
    }
}
struct State { shapes: Mutex<HashMap<u64, Shape>>, next: AtomicU64, enabled: AtomicBool }
static STATE: OnceLock<Arc<State>> = OnceLock::new();
static SESSION_GENERATION: AtomicU64 = AtomicU64::new(0);

fn ensure_state() -> &'static Arc<State> {
    STATE.get_or_init(|| {
        let state = Arc::new(State { shapes: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0), enabled: AtomicBool::new(true) });
        let runner = Arc::clone(&state);
        thread::spawn(move || render_thread(runner));
        state
    })
}

fn shapes_in_draw_order(shapes: &HashMap<u64, Shape>) -> Vec<Shape> {
    let mut entries: Vec<_> = shapes.iter().map(|(&id, shape)| (id, shape.clone())).collect();
    entries.sort_by_key(|(id, shape)| (shape.z_index, *id));
    entries.into_iter().map(|(_, shape)| shape).collect()
}

fn clear_shapes(state: &State) -> bool {
    if let Ok(mut shapes) = state.shapes.lock() {
        shapes.clear();
        true
    } else {
        false
    }
}

unsafe extern "system" fn window_proc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
    DefWindowProcW(hwnd, msg, w, l)
}
unsafe extern "system" fn find_window(hwnd: isize, out: isize) -> i32 {
    let slots = &mut *(out as *mut [isize; 2]);
    if hwnd == slots[1] { return 1; }
    let mut pid = 0;
    DrawingGetWindowThreadProcessId(hwnd as usize, &mut pid);
    let mut rect = Rect::default();
    if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0
        && GetWindow(hwnd, GW_OWNER) == 0 && GetClientRect(hwnd, &mut rect) != 0
        && rect.right - rect.left > 100 && rect.bottom - rect.top > 100 {
        slots[0] = hwnd;
        return 0;
    }
    1
}
fn target_window(exclude: isize) -> isize {
    let mut slots = [0isize, exclude];
    unsafe { EnumWindows(find_window, (&mut slots as *mut [isize; 2]) as isize); }
    slots[0]
}
fn draw_one(dc: isize, shape: &Shape) {
    if !shape.visible || shape.transparency <= 0.0 { return; }
    unsafe {
        let pen = CreatePen(PS_SOLID, shape.thickness.max(1.0).round() as i32, shape.color);
        if pen == 0 { return; }
        let old_pen = SelectObject(dc, pen);
        let brush = if shape.filled { CreateSolidBrush(shape.color) } else { GetStockObject(NULL_BRUSH) };
        let old_brush = SelectObject(dc, brush);
        let x = shape.x.round() as i32;
        let y = shape.y.round() as i32;
        match shape.kind {
            Kind::Square => { Rectangle(dc, x, y, x + shape.width.round() as i32, y + shape.height.round() as i32); }
            Kind::Circle => {
                let r = shape.radius.round() as i32;
                Ellipse(dc, x-r, y-r, x+r, y+r);
            }
            Kind::Line => {
                MoveToEx(dc, shape.from_x.round() as i32, shape.from_y.round() as i32, ptr::null_mut());
                LineTo(dc, shape.to_x.round() as i32, shape.to_y.round() as i32);
            }
            Kind::Text => {
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, shape.color);
                let units: Vec<u16> = shape.text.encode_utf16().collect();
                let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
                let font = CreateFontW(-(shape.text_size.round() as i32), 0, 0, 0,
                    400, 0, 0, 0, 1, 0, 0, 0, 0, face.as_ptr());
                let old_font = if font != 0 { SelectObject(dc, font) } else { 0 };
                TextOutW(dc, x, y, units.as_ptr(), units.len() as i32);
                if font != 0 { SelectObject(dc, old_font); DeleteObject(font); }
            }
            Kind::Image => {
                if let Some(image) = &shape.image {
                    let info = BitmapInfo { header: BitmapInfoHeader {
                        size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                        width: image.width as i32, height: -(image.height as i32),
                        planes: 1, bit_count: 32, compression: 0, image_size: 0,
                        x_pixels_per_meter: 0, y_pixels_per_meter: 0,
                        colors_used: 0, colors_important: 0,
                    }, color: 0 };
                    StretchDIBits(dc, x, y, shape.width.round() as i32, shape.height.round() as i32,
                        0, 0, image.width as i32, image.height as i32,
                        image.bgra.as_ptr(), &info, 0, 0x00cc_0020);
                }
            }
            Kind::Triangle | Kind::Quad => {
                let count = if matches!(shape.kind, Kind::Triangle) { 3 } else { 4 };
                let mut points = [Point::default(); 4];
                for (index, (px, py)) in shape.points[..count].iter().enumerate() {
                    points[index] = Point { x: px.round() as i32, y: py.round() as i32 };
                }
                Polygon(dc, points.as_ptr(), count as i32);
            }
        }
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(pen);
        if shape.filled && brush != 0 { DeleteObject(brush); }
    }
}
fn render_thread(state: Arc<State>) {
    unsafe {
        let name: Vec<u16> = format!("SynapseXDrawingOverlay-{:x}\0", Arc::as_ptr(&state) as usize)
            .encode_utf16().collect();
        let instance = GetModuleHandleW(ptr::null());
        let class = WindowClass { size: std::mem::size_of::<WindowClass>() as u32,
            style: 0, proc: Some(window_proc), cls_extra: 0, wnd_extra: 0,
            instance, icon: 0, cursor: 0, background: 0, menu: ptr::null(),
            name: name.as_ptr(), icon_small: 0 };
        if RegisterClassExW(&class) == 0 { return; }
        let overlay = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW
            | WS_EX_LAYERED | WS_EX_NOACTIVATE, name.as_ptr(), name.as_ptr(),
            WS_POPUP, 0, 0, 1, 1, 0, 0, instance, ptr::null_mut());
        if overlay == 0 || SetLayeredWindowAttributes(overlay, TRANSPARENT_KEY, 255, LWA_COLORKEY) == 0 { return; }
        let mut shown = false;
        loop {
            let mut msg = Msg::default();
            while PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !state.enabled.load(Ordering::Relaxed) {
                if shown { ShowWindow(overlay, SW_HIDE); shown = false; }
                thread::sleep(Duration::from_millis(33));
                continue;
            }
            let target = target_window(overlay);
            let foreground = DrawingGetForegroundWindow();
            let mut foreground_pid = 0;
            DrawingGetWindowThreadProcessId(foreground, &mut foreground_pid);
            if target == 0 || foreground_pid != GetCurrentProcessId() {
                if shown { ShowWindow(overlay, SW_HIDE); shown = false; }
                thread::sleep(Duration::from_millis(33));
                continue;
            }
            let mut rect = Rect::default();
            let mut origin = Point::default();
            if GetClientRect(target, &mut rect) == 0 || ClientToScreen(target, &mut origin) == 0 {
                thread::sleep(Duration::from_millis(33));
                continue;
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width < 1 || height < 1 { thread::sleep(Duration::from_millis(33)); continue; }
            SetWindowPos(overlay, -1, origin.x, origin.y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if !shown { ShowWindow(overlay, SW_SHOWNOACTIVATE); shown = true; }
            let dc = GetDC(overlay);
            if dc != 0 {
                let clear = CreateSolidBrush(TRANSPARENT_KEY);
                FillRect(dc, &Rect {left:0, top:0, right:width, bottom:height}, clear);
                DeleteObject(clear);
                let shapes = state.shapes.lock().map(|map| shapes_in_draw_order(&map))
                    .unwrap_or_default();
                for shape in &shapes { draw_one(dc, shape); }
                ReleaseDC(overlay, dc);
            }
            thread::sleep(Duration::from_millis(33));
        }
    }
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
fn slot(lua_state: usize, arg: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE)?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let address = base.checked_add((arg - 1).checked_mul(TVALUE_STRIDE)?)?;
    (plausible_ptr(base) && top >= address + TVALUE_STRIDE).then_some(address)
}
fn string_arg(lua_state: usize, arg: usize) -> Option<Vec<u8>> {
    let cell = slot(lua_state, arg)?;
    if read_u32(cell + 12)? != TAG_STRING { return None; }
    let string = read_ptr(cell)?;
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > MAX_IMAGE_BYTES { return None; }
    let mut data = vec![0; length];
    read_raw(string + TSTRING_DATA, &mut data).then_some(data)
}
fn number_arg(lua_state: usize, arg: usize) -> Option<f64> {
    let cell = slot(lua_state, arg)?;
    if read_u32(cell + 12)? != TAG_NUMBER { return None; }
    let mut bytes = [0;8];
    read_raw(cell, &mut bytes).then(|| f64::from_le_bytes(bytes)).filter(|value| value.is_finite())
}
fn bool_arg(lua_state: usize, arg: usize) -> Option<bool> {
    let cell = slot(lua_state, arg)?;
    if read_u32(cell + 12)? != TAG_BOOLEAN { return None; }
    Some(read_ptr(cell).unwrap_or(0) != 0)
}
fn push_number(lua_state: usize, value: f64) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {1} else {0}
}
fn push_bool(lua_state: usize, value: bool) -> i32 {
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&(value as u64).to_le_bytes());
    cell[12..16].copy_from_slice(&TAG_BOOLEAN.to_le_bytes());
    if write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) {1} else {0}
}
fn tint_pixels(rgba: &[u8], color: u32) -> Vec<u8> {
    let tint_r = color & 0xff;
    let tint_g = (color >> 8) & 0xff;
    let tint_b = (color >> 16) & 0xff;
    let mut bgra = Vec::with_capacity(rgba.len());
    for pixel in rgba.chunks_exact(4) {
        if pixel[3] < 128 {
            bgra.extend_from_slice(&[255, 0, 255, 0]);
        } else {
            let mut r = ((pixel[0] as u32 * tint_r + 127) / 255) as u8;
            let g = ((pixel[1] as u32 * tint_g + 127) / 255) as u8;
            let b = ((pixel[2] as u32 * tint_b + 127) / 255) as u8;
                                                                         
            if r == 255 && g == 0 && b == 255 { r = 254; }
            bgra.extend_from_slice(&[b, g, r, 0]);
        }
    }
    bgra
}
fn decode_image(bytes: &[u8], color: u32) -> Option<ImagePixels> {
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES { return None; }
    let reader = image::io::Reader::new(std::io::Cursor::new(bytes))
        .with_guessed_format().ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0 || height == 0 || (width as u64) * (height as u64) > MAX_IMAGE_PIXELS {
        return None;
    }
    let rgba: Arc<[u8]> = image::load_from_memory(bytes).ok()?.to_rgba8().into_raw().into();
    let bgra = tint_pixels(&rgba, color);
    Some(ImagePixels { width, height, rgba, bgra })
}
fn recolor_image(image: &ImagePixels, color: u32) -> ImagePixels {
    ImagePixels {
        width: image.width,
        height: image.height,
        rgba: Arc::clone(&image.rgba),
        bgra: tint_pixels(&image.rgba, color),
    }
}
unsafe extern "sysv64" fn drawing_new(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(kind) = string_arg(lua_state, 1) else { return 0; };
    let kind = match kind.as_slice() {
        b"Square" | b"Rectangle" => Kind::Square, b"Line" => Kind::Line,
        b"Circle" => Kind::Circle, b"Text" => Kind::Text, b"Image" => Kind::Image,
        b"Triangle" => Kind::Triangle, b"Quad" => Kind::Quad,
        _ => return 0,
    };
    let state = ensure_state();
    state.enabled.store(true, Ordering::Relaxed);
    let id = state.next.fetch_add(1, Ordering::Relaxed) + 1;
    if let Ok(mut shapes) = state.shapes.lock() {
        shapes.insert(id, Shape::new(kind));
        push_number(lua_state, id as f64)
    } else {
        0
    }
}
unsafe extern "sysv64" fn drawing_set(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(id) = number_arg(lua_state, 1) else { return push_bool(lua_state, false); };
    let Some(property) = string_arg(lua_state, 2) else { return push_bool(lua_state, false); };
    let Some(state) = STATE.get() else { return push_bool(lua_state, false); };
    let Ok(mut shapes) = state.shapes.lock() else { return push_bool(lua_state, false); };
    let Some(shape) = shapes.get_mut(&(id as u64)) else { return push_bool(lua_state, false); };
    if !shape.kind.supports(&property) { return push_bool(lua_state, false); }
    let value = number_arg(lua_state, 3);
    let pair = || number_arg(lua_state, 3).zip(number_arg(lua_state, 4));
    let success = match property.as_slice() {
        b"Visible" => bool_arg(lua_state, 3).map(|v| shape.visible = v).is_some(),
        b"ZIndex" => value.filter(|v| *v >= -32768.0 && *v <= 32767.0 && v.fract() == 0.0)
            .map(|v| shape.z_index = v as i32).is_some(),
        b"Filled" => bool_arg(lua_state, 3).map(|v| shape.filled = v).is_some(),
        b"Position" => pair().map(|(x,y)| {shape.x=x;shape.y=y;}).is_some(),
        b"Size" if matches!(shape.kind, Kind::Text) => value.filter(|v| *v > 0.0 && *v <= 256.0)
            .map(|v| shape.text_size=v).is_some(),
        b"Size" => pair().filter(|(x,y)| *x >= 0.0 && *y >= 0.0)
            .map(|(x,y)| {shape.width=x;shape.height=y;}).is_some(),
        b"From" => pair().map(|(x,y)| {shape.from_x=x;shape.from_y=y;}).is_some(),
        b"To" => pair().map(|(x,y)| {shape.to_x=x;shape.to_y=y;}).is_some(),
        b"PointA" => pair().map(|xy| shape.points[0]=xy).is_some(),
        b"PointB" => pair().map(|xy| shape.points[1]=xy).is_some(),
        b"PointC" => pair().map(|xy| shape.points[2]=xy).is_some(),
        b"PointD" => pair().map(|xy| shape.points[3]=xy).is_some(),
        b"Color" => number_arg(lua_state, 3).zip(number_arg(lua_state, 4))
            .zip(number_arg(lua_state, 5)).map(|((r,g),b)| {
                let channel = |v:f64| (v.clamp(0.0,1.0)*255.0).round() as u32;
                shape.color = channel(r) | (channel(g)<<8) | (channel(b)<<16);
                if let Some(image) = shape.image.as_ref() {
                    shape.image = Some(Arc::new(recolor_image(image, shape.color)));
                }
            }).is_some(),
                                                                             
                                                                          
        b"Transparency" => value.filter(|v| *v >= 0.0 && *v <= 1.0)
            .map(|v| shape.transparency=v).is_some(),
        b"Thickness" => value.filter(|v| *v >= 1.0)
            .map(|v| shape.thickness=v).is_some(),
        b"Radius" => value.filter(|v| *v >= 0.0)
            .map(|v| shape.radius=v).is_some(),
        b"NumSides" => value.filter(|v| *v >= 3.0 && *v <= 100.0 && v.fract() == 0.0)
            .map(|v| shape.num_sides=v as i32).is_some(),
        b"Text" => string_arg(lua_state, 3).and_then(|v| String::from_utf8(v).ok())
            .map(|v| shape.text=v).is_some(),
        b"Data" if matches!(shape.kind, Kind::Image) => string_arg(lua_state, 3)
            .and_then(|v| decode_image(&v, shape.color))
            .map(|image| shape.image=Some(Arc::new(image))).is_some(),
        _ => false,
    };
    drop(shapes);
    push_bool(lua_state, success)
}
unsafe extern "sysv64" fn drawing_remove(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let id = number_arg(lua_state, 1).unwrap_or(0.0) as u64;
    let result = STATE.get().and_then(|state| state.shapes.lock().ok().map(|mut shapes| shapes.remove(&id).is_some()))
        .unwrap_or(false);
    push_bool(lua_state, result)
}
unsafe extern "sysv64" fn drawing_clear(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    push_bool(lua_state, STATE.get().is_some_and(|state| clear_shapes(state)))
}


pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let generation = snapshot.data_model_generation;
    let changed = SESSION_GENERATION.swap(generation, Ordering::AcqRel) != generation;
    if let Some(state) = STATE.get() {
        state.enabled.store(true, Ordering::Relaxed);
        if changed {
            if let Ok(mut shapes) = state.shapes.lock() { shapes.clear(); }
        }
    }
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in [
            (c"__synx_drawing_new", drawing_new as unsafe extern "sysv64" fn(usize)->i32),
            (c"__synx_drawing_set", drawing_set),
            (c"__synx_drawing_remove", drawing_remove),
            (c"__synx_drawing_clear", drawing_clear),
        ] {
            push(snapshot.lua_state, callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
    });
    Ok(())
}

pub fn stop() {
    if let Some(state) = STATE.get() {
        state.enabled.store(false, Ordering::Relaxed);
        if let Ok(mut shapes) = state.shapes.lock() { shapes.clear(); }
    }
}

            
           
                       
                                  
                       
                                                   
                         

           
                                             
                                                                                                       
     

           
                                                        
                        
                                                
                                               
                                                 
                                                     
                                               
                                                 
                                                    
                                                     
                                                
                                                 
                                                 
     

           
                                                                    
                                  
                           
                                                                                   
                                                       
                                    
                                           
          
                                             
                                                         
                                                                              
                                                          
                                             
     

           
                                                  
                                 
                                        
                                               
                        
                      
                                                 
                        
                                                
                       
                              
                               
                                
                                                                                                            
                                          
     

           
                                               
                                                           
                                                                                                                           
                      
                                                                    
                                                        
                                                      
                                                               
                                                       
                                                                                
                                                        
                                                        
                                                                  
                                                         
     

           
                                                  
                                                            
                                                              
                                                    
                                                  
     
 

/// Former `-- @wrapper drawing.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local native_new = __synx_drawing_new
local native_set = __synx_drawing_set
local native_remove = __synx_drawing_remove
local native_clear = __synx_drawing_clear
local live = {}
local methods = {}
function methods:Destroy()
    local state = live[self]
    if state then
        assert(native_remove(state.id), "Drawing object could not be removed")
        live[self] = nil
    end
end
methods.Remove = methods.Destroy
local mt = {
    __index = function(self, key)
        if key == "__OBJECT_EXISTS" then return live[self] ~= nil end
        if methods[key] then return methods[key] end
        local state = live[self]
        assert(state, "Drawing object was destroyed")
        local value = state.properties[key]
        assert(value ~= nil, "unsupported Drawing property: " .. tostring(key))
        return value
    end,
    __newindex = function(self, key, value)
        local state = live[self]
        assert(state, "Drawing object was destroyed")
        local t = typeof(value)
        if key == "TextBounds" then
            assert(t == "Vector2", "unsupported Drawing property: TextBounds")
            state.properties.TextBounds = value
            return
        elseif key == "Center" or key == "Outline" then
            assert(t == "boolean", "unsupported Drawing property: " .. tostring(key))
            state.properties[key] = value
            return
        elseif key == "Font" then
            assert(t == "number", "unsupported Drawing property: " .. tostring(key))
            state.properties[key] = value
            return
        elseif key == "OutlineColor" then
            assert(t == "Color3", "unsupported Drawing property: " .. tostring(key))
            state.properties[key] = value
            return
        end
        local ok
        if t == "Vector2" then
            ok = native_set(state.id, key, value.X, value.Y)
        elseif t == "Color3" then
            ok = native_set(state.id, key, value.R, value.G, value.B)
        else
            ok = native_set(state.id, key, value)
        end
        assert(ok, "unsupported Drawing property: " .. tostring(key))
        state.properties[key] = value
    end,
}
Drawing = Drawing or {}
Drawing.Fonts = { UI = 0, System = 1, Plex = 2, Monospace = 3 }
function Drawing.new(kind)
    local id = native_new(kind)
    assert(id, "Drawing kind is not rendered: " .. tostring(kind))
    local object = setmetatable({}, mt)
    local properties = {
        Visible = false, Color = Color3.new(1, 1, 1), Transparency = 1, ZIndex = 1,
    }
    if kind == "Square" or kind == "Rectangle" then
        properties.Position = Vector2.new(0, 0)
        properties.Size = Vector2.new(0, 0)
        properties.Filled = false
        properties.Thickness = 1
    elseif kind == "Line" then
        properties.From = Vector2.new(0, 0)
        properties.To = Vector2.new(0, 0)
        properties.Thickness = 1
    elseif kind == "Circle" then
        properties.Position = Vector2.new(0, 0)
        properties.Radius = 0
        properties.NumSides = 64
        properties.Filled = false
        properties.Thickness = 1
    elseif kind == "Text" then
        properties.Position = Vector2.new(0, 0)
        properties.Text = ""
        properties.TextBounds = Vector2.new(0, 0)
        properties.Size = 14
        properties.Center = false
        properties.Font = 0
        properties.Outline = false
        properties.OutlineColor = Color3.new(0, 0, 0)
    elseif kind == "Image" then
        properties.Position = Vector2.new(0, 0)
        properties.Size = Vector2.new(0, 0)
        properties.Data = ""
    elseif kind == "Triangle" or kind == "Quad" then
        properties.PointA = Vector2.new(0, 0)
        properties.PointB = Vector2.new(0, 0)
        properties.PointC = Vector2.new(0, 0)
        if kind == "Quad" then properties.PointD = Vector2.new(0, 0) end
        properties.Filled = false
        properties.Thickness = 1
    end
    live[object] = { id = id, properties = properties }
    return object
end
function isrenderobj(object) return live[object] ~= nil end
function getrenderproperty(object, property)
    assert(isrenderobj(object), "not a Drawing object")
    return object[property]
end
function setrenderproperty(object, property, value)
    assert(isrenderobj(object), "not a Drawing object")
    object[property] = value
end
function cleardrawcache()
    assert(native_clear(), "Drawing cache could not be cleared")
    live = {}
end"#;

/// The `Drawing` table and its forwards.
///
/// Startup stage `drawing_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"Drawing = {}
Drawing.Fonts = {
    UI = 0,
    System = 1,
    Plex = 2,
    Monospace = 3,
}
Drawing.new = mark_forwarder(function(kind)
    return synx.native("drawing_new", kind)
end)
publish("cleardrawcache", function()
    return synx.native("cleardrawcache")
end)
publish("isrenderobj", function(object)
    return synx.native("isrenderobj", object)
end)
publish("getrenderproperty", function(object, property)
    return synx.native("getrenderproperty", object, property)
end)
publish("setrenderproperty", function(object, property, value)
    return synx.native("setrenderproperty", object, property, value)
end)"#;

#[cfg(test)]
mod tests {
    use super::WRAPPER_SOURCE;

    #[test]
    fn wrapper_source_keeps_the_drawing_contract() {
        for needle in [
            "Drawing = Drawing or {}",
            "Drawing.Fonts = { UI = 0, System = 1, Plex = 2, Monospace = 3 }",
            "Drawing object was destroyed",
            "unsupported Drawing property: ",
            "Drawing cache could not be cleared",
        ] {
            assert!(WRAPPER_SOURCE.contains(needle), "drawing wrapper lost {needle:?}");
        }
        crate::scripts::luau::compile(WRAPPER_SOURCE).expect("drawing wrapper source compiles");
    }
}