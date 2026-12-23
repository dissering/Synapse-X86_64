                                                                            
                                                           
use std::{arch::asm, ffi::c_char, sync::atomic::{AtomicUsize, Ordering}};

use guest::{layout::{LS_BASE, LS_GLOBAL, LS_TOP, TAG_FUNCTION, TAG_NIL, TAG_NUMBER,
    TAG_STRING, TAG_TABLE, TVALUE_STRIDE},
    memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_ptr, write_raw}, Guest};

use crate::native::support::{self, Cell};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const TAG_USERDATA: u32 = 8;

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

fn string_argument(lua_state: usize, index: usize) -> Option<String> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    let slot = base.checked_add(index.checked_sub(1)?.checked_mul(TVALUE_STRIDE)?)?;
    if top < slot + TVALUE_STRIDE || read_u32(slot + 12)? != 5 { return None; }
    let string = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
    let length = read_u32(string + 0x14)? as usize;
    if length == 0 || length > 128 { return None; }
    let mut bytes = vec![0u8; length];
    guest::memory::read_raw(string + 0x18, &mut bytes).then_some(())?;
    String::from_utf8(bytes).ok()
}

fn extract_reference(lua_state: usize, instance: usize, descriptor: usize, adjust: usize) -> Option<u32> {
    let member = read_ptr(descriptor + 0x88)?;
    if !(0x20..=0x1000).contains(&member) || member % 8 != 0 { return None; }
    let base = instance.checked_sub(adjust)?;
    let holder = read_ptr(base.checked_add(member)?.checked_add(0x10)?).filter(|&p| plausible_ptr(p))?;
    let first = read_ptr(holder + 0x20).filter(|&p| plausible_ptr(p))?;
    let live = read_ptr(first + 0x18).filter(|&p| plausible_ptr(p))?;
    let owner_state = read_ptr(live + 0x48).filter(|&p| plausible_ptr(p))?;
    if read_ptr(owner_state + LS_GLOBAL)? != read_ptr(lua_state + LS_GLOBAL)? { return None; }
    let function_ref = read_u32(live + 0x54)?;
    (function_ref > 0 && function_ref < 0x1000000).then_some(function_ref)
}

fn callback_ref(lua_state: usize) -> Option<u32> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    if read_u32(base + 12)? != TAG_USERDATA { return None; }
    let userdata = read_ptr(base).filter(|&p| plausible_ptr(p))?;
    if read_u8(userdata + 1)? != TAG_USERDATA as u8 { return None; }
    let instance = read_ptr(userdata + 0x10).filter(|&p| plausible_ptr(p))?;
    let guest = Guest::new();
    if !guest.is_instance(instance) { return None; }
    let property = string_argument(lua_state, 2).unwrap_or_else(|| "OnInvoke".into());
    let mut class_name = String::new();
    let instance_adjust = if guest.class_name(instance, &mut class_name)
        && class_name == "DataModel" && property == "OnClose" { 0x1f0 } else { 0 };
    let descriptor = guest::reflection::member_descriptor(&guest, instance, &property)?;
    extract_reference(lua_state, instance, descriptor, instance_adjust)
}

unsafe extern "sysv64" fn getcallback_ref(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return 0; };
    let mut value = [0u8; TVALUE_STRIDE];
    if let Some(reference) = callback_ref(lua_state) {
        value[..8].copy_from_slice(&(reference as f64).to_bits().to_le_bytes());
        value[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    }
    if write_raw(top, &value) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE) { 1 } else { 0 }
}


const CALLBACK_NAMES: &[&str] = &["OnInvoke", "OnClientInvoke", "OnServerInvoke",
    "OnClientEvent", "OnServerEvent", "OnClose"];

static TRACKED: AtomicUsize = AtomicUsize::new(0);
static NAMESPACE: AtomicUsize = AtomicUsize::new(0);
static PREVIOUS_GET: AtomicUsize = AtomicUsize::new(0);
static HANDLER_THUNK: AtomicUsize = AtomicUsize::new(0);

fn stored(slot: &AtomicUsize) -> Option<usize> {
    Some(slot.load(Ordering::Acquire)).filter(|&value| value != 0)
}

fn field(table: usize, name: &str) -> Option<Cell> {
    support::lookup_string_field(table, name).map(|(value, tag)| support::cell_from(value, tag))
}

fn set_field(lua_state: usize, table: usize, name: &str, value: &Cell) -> bool {
    support::set_field_value(lua_state, table, name, value)
}

fn is_callback_property(name: &str) -> bool {
    CALLBACK_NAMES.contains(&name)
}

fn entries_for(lua_state: usize, instance: &Cell) -> Option<Cell> {
    let weak = stored(&TRACKED)?;
    match support::lookup_object_field(weak, support::cell_address(instance),
        support::cell_tag(instance) & support::TAG_MASK) {
        Some((value, tag)) => Some(support::cell_from(value, tag)),
        None => {
            let entries = support::create_table(lua_state, 0, 6)?;
            support::set_table_value(lua_state, &support::table_cell(weak),
                instance, &support::table_cell(entries));
            Some(support::table_cell(entries))
        }
    }
}

fn lookup_entries(instance: &Cell) -> Option<Cell> {
    let weak = stored(&TRACKED)?;
    support::lookup_object_field(weak, support::cell_address(instance),
        support::cell_tag(instance) & support::TAG_MASK)
        .map(|(value, tag)| support::cell_from(value, tag))
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE)
}

fn namespace_entries(lua_state: usize, instance: &Cell) -> Option<Cell> {
    let entries = entries_for(lua_state, instance)?;
    let namespace = stored(&NAMESPACE)?;
    let key = support::table_cell(namespace);
    if let Some((value, tag)) = support::lookup_object_field(support::cell_address(&entries),
        support::cell_address(&key), TAG_TABLE) {
        return Some(support::cell_from(value, tag)).filter(|cell| support::cell_tag(cell) == TAG_TABLE);
    }
    let tracked = support::create_table(lua_state, 0, 8)?;
    support::set_table_value(lua_state, &support::table_cell(support::cell_address(&entries)),
        &key, &support::table_cell(tracked));
    Some(support::table_cell(tracked))
}

fn namespace_lookup(instance: &Cell) -> Option<Cell> {
    let entries = lookup_entries(instance)?;
    let namespace = stored(&NAMESPACE)?;
    support::lookup_object_field(support::cell_address(&entries),
        namespace, TAG_TABLE)
        .map(|(value, tag)| support::cell_from(value, tag))
        .filter(|cell| support::cell_tag(cell) == TAG_TABLE)
}

fn callback_name_known(lua_state: usize, instance: &Cell, property: &str) -> Result<bool, usize> {
    let class = support::index_object(lua_state, instance, "ClassName")?
        .and_then(|cell| support::string_value(&cell)).unwrap_or_default();
    Ok(match class.as_str() {
        "BindableFunction" => property == "OnInvoke",
        "RemoteFunction" => property == "OnClientInvoke" || property == "OnServerInvoke",
        "RemoteEvent" => property == "OnClientEvent" || property == "OnServerEvent",
        "DataModel" => property == "OnClose",
        _ => false,
    })
}

fn resolve_reference(lua_state: usize, instance: &Cell, property: &Cell)
    -> Result<Option<Cell>, usize> {
    let Some(callback_ref) = support::global_function(lua_state, "__synx_getcallback_ref")
        else { return Ok(None); };
    let count = support::call_lua(lua_state, callback_ref, &[*instance, *property])?;
    if count < 1 { return Ok(None); }
    let reference = support::result_cell(lua_state, 0).filter(|cell|
        support::cell_tag(cell) != TAG_NIL);
    let Some(reference) = reference else { return Ok(None); };
    let Some(getreg) = support::global_function(lua_state, "getreg") else { return Ok(None); };
    let count = support::call_lua(lua_state, getreg, &[])?;
    if count < 1 { return Ok(None); }
    let Some(registry) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(None); };
    Ok(table_index(support::cell_address(&registry), &reference))
}


fn table_index(table: usize, key: &Cell) -> Option<Cell> {
    let found = if support::cell_tag(key) == TAG_NUMBER {
        let value = f64::from_bits(u64::from_le_bytes(key[..8].try_into().unwrap()));
        (value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value <= usize::MAX as f64)
            .then_some(value as usize)
            .and_then(|index| support::lookup_number_field(table, index))
    } else {
        support::lookup_object_field(table, support::cell_address(key),
            support::cell_tag(key) & support::TAG_MASK)
    };
    found.map(|(value, tag)| support::cell_from(value, tag))
}

unsafe extern "sysv64" fn callback_get_base_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let property = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        if support::cell_tag(&property) != TAG_STRING {
            return Err(support::fail(lua_state,
                "getcallbackvalue expects an Instance and property name") as usize);
        }
        let property_text = support::string_value(&property).unwrap_or_default();
        if !callback_name_known(lua_state, &instance, &property_text)? {
            return Err(support::fail(lua_state, "getcallbackvalue: property is not a callback") as usize);
        }
        if let Some(entries) = lookup_entries(&instance) {
            if let Some(value) = field(support::cell_address(&entries), &property_text) {
                if support::cell_tag(&value) == TAG_FUNCTION {
                    return Ok(if support::push_cell(lua_state, &value) { 1 } else { 0 });
                }
            }
        }
        match resolve_reference(lua_state, &instance, &property)? {
            Some(callback) if support::cell_tag(&callback) == TAG_FUNCTION =>
                Ok(if support::push_cell(lua_state, &callback) { 1 } else { 0 }),
            _ => Ok(support::push_nil(lua_state) as usize),
        }
    })())
}

unsafe extern "sysv64" fn callback_extension_init_native(lua_state: usize) -> i32 {
    let previous = support::argument_cell(lua_state, 1)
        .filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        .map(|cell| support::cell_address(&cell)).unwrap_or(0);
    PREVIOUS_GET.store(previous, Ordering::Release);
    0
}

unsafe extern "sysv64" fn callback_set_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let property = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        let callback = support::argument_cell(lua_state, 3).unwrap_or_else(support::nil_cell);
        if !is_instance_value(lua_state, &instance)? {
            return Err(support::fail(lua_state, "setcallbackvalue expects an Instance") as usize);
        }
        if support::cell_tag(&property) != TAG_STRING {
            return Err(support::fail(lua_state, "setcallbackvalue expects a property string") as usize);
        }
        if support::cell_tag(&callback) != TAG_FUNCTION {
            return Err(support::fail(lua_state, "setcallbackvalue expects a function") as usize);
        }
        let Some(entries) = namespace_entries(lua_state, &instance) else { return Ok(0); };
        let Some(entry) = support::create_table(lua_state, 0, 2) else { return Ok(0); };
        let _ = set_field(lua_state, entry, "value", &callback);
        let _ = set_field(lua_state, entry, "thread", &support::cell_from(lua_state, 9));
        support::set_table_value(lua_state, &support::table_cell(support::cell_address(&entries)),
            &property, &support::table_cell(entry));
        Ok(0)
    })())
}

unsafe extern "sysv64" fn callback_get_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let property = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        let return_raw = support::argument_cell(lua_state, 3);
        if !is_instance_value(lua_state, &instance)? {
            return Err(support::fail(lua_state, "getcallbackvalue expects an Instance") as usize);
        }
        if support::cell_tag(&property) != TAG_STRING {
            return Err(support::fail(lua_state, "getcallbackvalue expects a property string") as usize);
        }
        if let Some(entries) = namespace_lookup(&instance) {
            if let Some(entry) = support::index_object(lua_state, &entries,
                &support::string_value(&property).unwrap_or_default())? {
                if support::truthy(return_raw) || support::cell_tag(&entry) == TAG_FUNCTION {
                    return Ok(if support::push_cell(lua_state, &entry) { 1 } else { 0 });
                }
                return Ok(support::push_nil(lua_state) as usize);
            }
        }
        if let Some(previous) = stored(&PREVIOUS_GET) {
            if let Some(pcall) = support::global_function(lua_state, "pcall") {
                let count = support::call_lua(lua_state, pcall,
                    &[support::function_cell(previous), instance, property])?;
                if count >= 2 && support::result_boolean(lua_state, 0) {
                    let value = support::result_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
                    if support::truthy(return_raw) || support::cell_tag(&value) == TAG_FUNCTION {
                        return Ok(if support::push_cell(lua_state, &value) { 1 } else { 0 });
                    }
                    return Ok(support::push_nil(lua_state) as usize);
                }
            }
        }
        if let Some(callback) = resolve_reference(lua_state, &instance, &property)? {
            if support::truthy(return_raw) || support::cell_tag(&callback) == TAG_FUNCTION {
                return Ok(if support::push_cell(lua_state, &callback) { 1 } else { 0 });
            }
        }
        Ok(support::push_nil(lua_state) as usize)
    })())
}

unsafe extern "sysv64" fn callback_thread_native(lua_state: usize) -> i32 {
    support::finish((|| -> Result<usize, usize> {
        let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
        let property = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
        if !is_instance_value(lua_state, &instance)? {
            return Err(support::fail(lua_state, "getcallbackthread expects an Instance") as usize);
        }
        if support::cell_tag(&property) != TAG_STRING {
            return Err(support::fail(lua_state, "getcallbackthread expects a property string") as usize);
        }
        let Some(entries) = namespace_lookup(&instance) else {
            return Ok(support::push_nil(lua_state) as usize);
        };
        match support::index_object(lua_state, &entries,
            &support::string_value(&property).unwrap_or_default())? {
            Some(entry) => match field(support::cell_address(&entry), "thread") {
                Some(thread) => Ok(if support::push_cell(lua_state, &thread) { 1 } else { 0 }),
                None => Ok(support::push_nil(lua_state) as usize),
            },
            None => Ok(support::push_nil(lua_state) as usize),
        }
    })())
}

fn is_instance_value(lua_state: usize, cell: &Cell) -> Result<bool, usize> {
    let Some(type_of) = support::global_function(lua_state, "typeof") else { return Ok(false); };
    let count = support::call_lua(lua_state, type_of, &[*cell])?;
    Ok(count >= 1 && support::result_cell(lua_state, 0)
        .and_then(|cell| support::string_value(&cell)).as_deref() == Some("Instance"))
}

unsafe extern "sysv64" fn newindex_handler_native(lua_state: usize) -> i32 {
    match newindex_handler(lua_state) {
        Ok(count) => count,
        Err(address) => support::finish(Err(address)),
    }
}

fn newindex_handler(lua_state: usize) -> Result<i32, usize> {
    let Some(closure) = support::current_closure(lua_state) else { return Ok(0); };
    let Some(previous) = support::upvalue(closure, 0).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        else { return Ok(0); };
    let Some(weak) = support::upvalue(closure, 1).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let weak = support::cell_address(&weak);
    let self_cell = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let key = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    let value = support::argument_cell(lua_state, 3).unwrap_or_else(support::nil_cell);
    let count = support::call_lua(lua_state, support::cell_address(&previous),
        &[self_cell, key, value])?;
    let result = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let key_text = support::string_value(&key);
    if let Some(key_text) = key_text.filter(|name| is_callback_property(name)) {
        let entries = match support::lookup_object_field(weak, support::cell_address(&self_cell),
            support::cell_tag(&self_cell) & support::TAG_MASK) {
            Some((value, tag)) => Some(support::cell_from(value, tag)),
            None => support::create_table(lua_state, 0, 6).map(support::table_cell),
        };
        if let Some(entries) = entries {
            support::set_table_value(lua_state, &support::table_cell(weak),
                &self_cell, &entries);
            let entry_table = support::cell_address(&entries);
            if support::cell_tag(&value) == TAG_FUNCTION {
                let _ = set_field(lua_state, entry_table, &key_text, &value);
            } else {
                let _ = set_field(lua_state, entry_table, &key_text, &support::nil_cell());
            }
        }
    }
    match result {
        Some(cell) => Ok(if support::push_cell(lua_state, &cell) { 1 } else { 0 }),
        None => Ok(0),
    }
}

unsafe extern "sysv64" fn callback_init_native(lua_state: usize) -> i32 {
    support::finish(callback_init(lua_state))
}

fn callback_init(lua_state: usize) -> Result<usize, usize> {
    let image = guest::exec::ready_snapshot().map_err(|_| 0usize)?.image_base;
    support::install(image, lua_state).map_err(|_| 0usize)?;
    if stored(&TRACKED).is_none() {
        let tracked = support::global_table(lua_state, "__synapse_callback_tracked")
            .or_else(|| support::create_weak_table(lua_state, "k"))
            .ok_or(0usize)?;
        let _ = support::push_cell(lua_state, &support::table_cell(tracked));
        let _ = support::root(lua_state, &support::table_cell(tracked));
        pop_cells(lua_state, 1);
        TRACKED.store(tracked, Ordering::Release);
        let _ = support::publish_value(lua_state, "__synapse_callback_tracked",
            &support::table_cell(tracked));
        let namespace = support::create_table(lua_state, 0, 8).ok_or(0usize)?;
        let _ = support::push_cell(lua_state, &support::table_cell(namespace));
        let _ = support::root(lua_state, &support::table_cell(namespace));
        pop_cells(lua_state, 1);
        NAMESPACE.store(namespace, Ordering::Release);
    }
    let Some(handler_thunk) = Some(HANDLER_THUNK.load(Ordering::Acquire)).filter(|&thunk| thunk != 0)
        else { return Ok(0); };
    let Some(game) = support::global_value(lua_state, "game") else { return Ok(0); };
    let Some(getrawmetatable) = support::global_function(lua_state, "getrawmetatable")
        else { return Ok(0); };
    let count = support::call_lua(lua_state, getrawmetatable, &[game])?;
    if count < 1 { return Ok(0); }
    let Some(metatable) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_TABLE)
        else { return Ok(0); };
    let metatable = support::cell_address(&metatable);
    let originals = match support::global_table(lua_state, "__synx_instance_metamethods") {
        Some(table) => table,
        None => {
            let table = support::create_table(lua_state, 0, 3).ok_or(0usize)?;
            for (name, source) in [("index", "__index"), ("namecall", "__namecall"),
                ("newindex", "__newindex")] {
                let value = support::lookup_string_field(metatable, source)
                    .map(|(value, tag)| support::cell_from(value, tag)).unwrap_or_else(support::nil_cell);
                let _ = set_field(lua_state, table, name, &value);
            }
            let _ = support::publish_value(lua_state, "__synx_instance_metamethods",
                &support::table_cell(table));
            pop_cells(lua_state, 1);
            table
        }
    };
    let Some(previous) = field(originals, "newindex").filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        else { return Ok(0); };
    let tracked = support::table_cell(stored(&TRACKED).ok_or(0usize)?);
    let Some(handler) = support::push_closure(lua_state, handler_thunk,
        c"callback newindex", &[previous, tracked]) else { return Ok(0); };
    let Some(factory) = support::global_table(lua_state, "__synx_metamethod_guard_raw")
        .filter(|_| true) else { return Ok(0); };
    let _ = factory;
    let Some(factory) = support::global_function(lua_state, "__synx_metamethod_guard_raw")
        else { return Ok(0); };
    let names = CALLBACK_NAMES.join("\0");
    let Some(names_cell) = support::push_text(lua_state, &names) else { return Ok(0); };
    let count = support::call_lua(lua_state, factory,
        &[previous, support::function_cell(handler), names_cell,
            support::number_cell(1.0)])?;
    if count < 1 { return Ok(0); }
    let Some(guard) = support::result_cell(lua_state, 0).filter(|cell| support::cell_tag(cell) == TAG_FUNCTION)
        else { return Ok(0); };
    let (Some(isreadonly), Some(setreadonly), Some(rawset), Some(pcall)) =
        (support::global_function(lua_state, "isreadonly"),
            support::global_function(lua_state, "setreadonly"),
            support::global_function(lua_state, "rawset"),
            support::global_function(lua_state, "pcall")) else { return Ok(0); };
    let count = support::call_lua(lua_state, isreadonly, &[support::table_cell(metatable)])?;
    let readonly = count >= 1 && support::truthy(support::result_cell(lua_state, 0));
    if readonly { let _ = support::call_lua(lua_state, setreadonly,
        &[support::table_cell(metatable), support::boolean_cell(false)]); }
    let count = support::call_lua(lua_state, pcall,
        &[support::function_cell(rawset), support::table_cell(metatable),
            text_cell(lua_state, "__newindex").unwrap_or_else(support::nil_cell), guard])?;
    let ok = count >= 2 && support::result_boolean(lua_state, 0);
    if readonly { let _ = support::call_lua(lua_state, setreadonly,
        &[support::table_cell(metatable), support::boolean_cell(true)]); }
    if !ok {
        let _ = support::call_lua(lua_state, rawset,
            &[support::table_cell(metatable), text_cell(lua_state, "__newindex").unwrap_or_else(support::nil_cell), previous]);
    }
    Ok(0)
}

fn text_cell(lua_state: usize, text: &str) -> Option<Cell> {
    support::push_text(lua_state, text)
}

fn pop_cells(lua_state: usize, count: usize) {
    if let Some(top) = guest::memory::read_ptr(lua_state + guest::layout::LS_TOP) {
        let _ = guest::memory::write_ptr(lua_state + guest::layout::LS_TOP,
            top.saturating_sub(count * TVALUE_STRIDE));
    }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char, i32, usize) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(snapshot.lua_state, getcallback_ref, c"__synx_getcallback_ref".as_ptr(), 0, 0);
        set(snapshot.lua_state, LUA_GLOBALSINDEX, c"__synx_getcallback_ref".as_ptr());
    });
    support::install(snapshot.image_base, snapshot.lua_state)?;
    let mut callbacks = support::Callbacks::new()
        .ok_or("callback thunk is unavailable")?;
    HANDLER_THUNK.store(callbacks.thunk(newindex_handler_native)
        .ok_or("callback guard thunk is unavailable")?, Ordering::Release);
    for (name, callback) in [
        ("__synx_callback_init_raw", callback_init_native as unsafe extern "sysv64" fn(usize) -> i32),
        ("__synx_callback_get_base_raw", callback_get_base_native),
        ("__synx_callback_extension_init_raw", callback_extension_init_native),
        ("__synx_callback_set_raw", callback_set_native),
        ("__synx_callback_get_raw", callback_get_native),
        ("__synx_callback_thread_raw", callback_thread_native),
    ] {
        callbacks.publish(snapshot.lua_state, name, callback)
            .ok_or_else(|| format!("callback helper {name} could not be installed"))?;
    }
    Ok(())
}

            
           
           
                                    
                                                                                                                                        
                                      
     
 

/// Former `-- @wrapper callback.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"__synx_callback_init_raw()"#;