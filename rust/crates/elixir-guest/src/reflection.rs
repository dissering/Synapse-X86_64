                                                               
   
                                                                            
                                                                               
use crate::{layout::INSTANCE_CLASS_DESCRIPTOR, memory::{plausible_ptr, read_ptr, read_u8, write_u8}, Guest};

const CLASS_PROPERTIES: usize = 0x40;
const CLASS_PROPERTY_COUNT: usize = 0x48;
const CLASS_BASE: usize = 0x1b8;
const PROPERTY_ENTRY_STRIDE: usize = 0x10;
const PROPERTY_NAME: usize = 0x08;
const PROPERTY_FLAGS: usize = 0xb2;
const SCRIPTABLE_BIT: u8 = 0x10;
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

pub fn property_descriptor(guest: &Guest, instance: usize, name: &str) -> Option<usize> {
    if !guest.is_instance(instance) || name.is_empty() { return None; }
    for class in class_descriptors(guest, instance) {
        let Some(entries) = read_ptr(class + CLASS_PROPERTIES).filter(|&p| plausible_ptr(p)) else { continue; };
        let Some(count) = read_ptr(class + CLASS_PROPERTY_COUNT).filter(|&n| n > 0 && n <= MAX_PROPERTIES) else { continue; };
        for index in 0..count {
            let Some(entry) = entries.checked_add(index * PROPERTY_ENTRY_STRIDE) else { break; };
            let Some(descriptor) = read_ptr(entry).filter(|&p| plausible_ptr(p)) else { continue; };
            let Some(name_ptr) = read_ptr(descriptor + PROPERTY_NAME).filter(|&p| plausible_ptr(p)) else { continue; };
            let mut actual = String::new();
            if guest.read_std_string(name_ptr, &mut actual) && actual == name { return Some(descriptor); }
        }
    }
    None
}

pub fn property_names(guest: &Guest, instance: usize) -> Vec<String> {
    let mut names = Vec::new();
    for class in class_descriptors(guest, instance) {
        let Some(entries) = read_ptr(class + CLASS_PROPERTIES).filter(|&p| plausible_ptr(p)) else { continue; };
        let Some(count) = read_ptr(class + CLASS_PROPERTY_COUNT).filter(|&n| n > 0 && n <= MAX_PROPERTIES) else { continue; };
        for index in 0..count {
            let Some(entry) = entries.checked_add(index * PROPERTY_ENTRY_STRIDE) else { break; };
            let Some(descriptor) = read_ptr(entry).filter(|&p| plausible_ptr(p)) else { continue; };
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
