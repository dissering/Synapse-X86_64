                                                               
   
                                                                            
                                                                               
use crate::{layout::INSTANCE_CLASS_DESCRIPTOR, memory::{plausible_ptr, read_ptr, read_u8, read_u32, write_u8}, Guest};

const CLASS_PROPERTY_MAP: usize = 0x1e0;
const CLASS_PROPERTY_COUNT: usize = 0x00;
const CLASS_PROPERTY_ENTRIES: usize = 0x20;
const CLASS_BASE: usize = 0x1b8;
const PROPERTY_ENTRY_STRIDE: usize = 0x10;
const PROPERTY_ENTRY_DESCRIPTOR: usize = 0x00;
const PROPERTY_ENTRY_KIND: usize = 0x08;
const PROPERTY_KIND_PROPERTY: u32 = 0;
const PROPERTY_NAME: usize = 0x08;
const PROPERTY_FLAGS: usize = 0xb2;
const SCRIPTABLE_BIT: u8 = 0x10;
const PROPERTY_TYPE_INFO: usize = 0x70;
const TYPE_TAG: usize = 0x30;
const MAX_PROPERTIES: usize = 1024;
const MAX_CLASS_DEPTH: usize = 64;

fn class_descriptors(guest: &Guest, instance: usize) -> Vec<usize> {
    let mut result = Vec::new();
    if !guest.is_instance(instance) { return result; }
    let mut class = match read_ptr(instance + INSTANCE_CLASS_DESCRIPTOR).filter(|&p| plausible_ptr(p)) {
        Some(value) => value,
        None => return result,
    };
    for _ in 0..MAX_CLASS_DEPTH {
        if class == 0 || !plausible_ptr(class) || result.contains(&class) { break; }
        result.push(class);
        class = read_ptr(class + CLASS_BASE).unwrap_or(0);
    }
    result
}

fn property_entries(_guest: &Guest, class: usize) -> Option<(usize, usize)> {
    let map = class.checked_add(CLASS_PROPERTY_MAP)?;
    let count = read_u32(map.checked_add(CLASS_PROPERTY_COUNT)?)? as usize;
    if count == 0 || count > MAX_PROPERTIES { return None; }
    let entries = read_ptr(map.checked_add(CLASS_PROPERTY_ENTRIES)?)
        .filter(|&p| plausible_ptr(p))?;
    // Validate both boundaries before handing out a slice-like cursor.
    let end = entries.checked_add(count.checked_mul(PROPERTY_ENTRY_STRIDE)?)?;
    plausible_ptr(end.checked_sub(1)?).then_some((entries, count))
}

fn entry_descriptor(entry: usize) -> Option<usize> {
    let kind = read_u32(entry + PROPERTY_ENTRY_KIND)?;
    if kind != PROPERTY_KIND_PROPERTY { return None; }
    read_ptr(entry + PROPERTY_ENTRY_DESCRIPTOR).filter(|&p| plausible_ptr(p))
}

fn any_entry_descriptor(entry: usize) -> Option<usize> {
    read_ptr(entry + PROPERTY_ENTRY_DESCRIPTOR).filter(|&p| plausible_ptr(p))
}

fn find_member(guest: &Guest, instance: usize, name: &str, properties_only: bool) -> Option<usize> {
    if !guest.is_instance(instance) || name.is_empty() { return None; }
    for class in class_descriptors(guest, instance) {
        let Some((entries, count)) = property_entries(guest, class) else { continue; };
        for index in 0..count {
            let Some(entry) = entries.checked_add(index * PROPERTY_ENTRY_STRIDE) else { break; };
            let descriptor = if properties_only { entry_descriptor(entry) } else { any_entry_descriptor(entry) };
            let Some(descriptor) = descriptor else { continue; };
            let Some(name_ptr) = read_ptr(descriptor + PROPERTY_NAME).filter(|&p| plausible_ptr(p)) else { continue; };
            let mut actual = String::new();
            if guest.read_std_string(name_ptr, &mut actual) && actual == name { return Some(descriptor); }
        }
    }
    None
}

pub fn property_descriptor(guest: &Guest, instance: usize, name: &str) -> Option<usize> {
    find_member(guest, instance, name, true)
}

pub fn property_kind(guest: &Guest, instance: usize, name: &str) -> Option<u32> {
    let descriptor = property_descriptor(guest, instance, name)?;
    let type_info = read_ptr(descriptor + PROPERTY_TYPE_INFO).filter(|&p| plausible_ptr(p))?;
    read_u32(type_info + TYPE_TAG)
}

pub fn member_descriptor(guest: &Guest, instance: usize, name: &str) -> Option<usize> {
    find_member(guest, instance, name, false)
}

pub fn property_names(guest: &Guest, instance: usize) -> Vec<String> {
    let mut names = Vec::new();
    for class in class_descriptors(guest, instance) {
        let Some((entries, count)) = property_entries(guest, class) else { continue; };
        for index in 0..count {
            let Some(entry) = entries.checked_add(index * PROPERTY_ENTRY_STRIDE) else { break; };
            let Some(descriptor) = entry_descriptor(entry) else { continue; };
            let Some(name_ptr) = read_ptr(descriptor + PROPERTY_NAME).filter(|&p| plausible_ptr(p)) else { continue; };
            let mut name = String::new();
            if guest.read_std_string(name_ptr, &mut name) && !name.is_empty()
                && name.len() <= 128 && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

pub fn is_scriptable(guest: &Guest, instance: usize, name: &str) -> Option<bool> {
    let descriptor = property_descriptor(guest, instance, name)?;
    Some(read_u8(descriptor + PROPERTY_FLAGS)? & SCRIPTABLE_BIT != 0)
}

pub fn set_scriptable(guest: &Guest, instance: usize, name: &str, scriptable: bool) -> Option<()> {
    let descriptor = property_descriptor(guest, instance, name)?;
    let flags = read_u8(descriptor + PROPERTY_FLAGS)?;
    let updated = if scriptable { flags | SCRIPTABLE_BIT } else { flags & !SCRIPTABLE_BIT };
    write_u8(descriptor + PROPERTY_FLAGS, updated).then_some(())
}
