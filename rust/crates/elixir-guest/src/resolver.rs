                                                                                
                                                   

use elixir_win::k32;
use elixir_win::types::{MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS};

use crate::layout::*;
use crate::memory::*;
const ELF_MACHINE_X86_64: u16 = 62;
const ELF_TYPE_DYN: u16 = 3;

#[derive(Clone, Debug)]
pub struct HumanoidLayout {
    pub health: usize,
    pub max_health: usize,
    pub walk_speed: usize,
    pub jump_power: usize,
    pub jump_height: usize,
    pub source: &'static str,
}

impl Default for HumanoidLayout {
    fn default() -> Self {
        Self {
            health: 0,
            max_health: 0,
            walk_speed: 0,
            jump_power: 0,
            jump_height: 0,
            source: "none",
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ScanResult {
    pub images: usize,
    pub chosen: usize,
}

#[derive(Default)]
pub struct Guest {
    image_base: usize,
    visual_engine: usize,
    fake_data_model: usize,
    data_model: usize,
    session_generation: u64,
    last_scan: Option<ScanResult>,
}

impl Guest {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn image_base(&self) -> usize {
        self.image_base
    }

    pub fn visual_engine(&self) -> usize {
        self.visual_engine
    }

    pub fn fake_data_model(&self) -> usize {
        self.fake_data_model
    }

    pub fn data_model(&self) -> usize {
        self.data_model
    }

    pub fn session_generation(&self) -> u64 {
        self.session_generation
    }

    pub fn valid(&self) -> bool {
        self.data_model != 0
    }

    pub fn last_scan(&self) -> Option<ScanResult> {
        self.last_scan
    }

                                                                        
                                                                           
    pub fn attach(&mut self) -> bool {
        let previous_data_model = self.data_model;
        self.image_base = 0;
        self.visual_engine = 0;
        self.fake_data_model = 0;
        self.data_model = 0;

        let images = self.scan_elf_images();
        let count = images.len();
        let mut chosen = 0usize;
        for base in images {
            if self.resolve_chain(base) {
                chosen = base;
                break;
            }
        }
        self.last_scan = Some(ScanResult {
            images: count,
            chosen,
        });
        if chosen != 0 && self.data_model != previous_data_model {
            self.session_generation += 1;
        }
        chosen != 0
    }

                                                                               
                                                                            
                                                                    
    pub fn attach_at(&mut self, image_base: usize) -> bool {
        let previous_data_model = self.data_model;
        self.image_base = 0;
        self.visual_engine = 0;
        self.fake_data_model = 0;
        self.data_model = 0;
        let chosen = if plausible_ptr(image_base) && self.resolve_chain(image_base) {
            image_base
        } else { 0 };
        self.last_scan = Some(ScanResult { images: 1, chosen });
        if chosen != 0 && self.data_model != previous_data_model {
            self.session_generation += 1;
        }
        chosen != 0
    }

                                                                            
                                                                             
                                                                              
    pub fn attach_known_or_scan(&mut self) -> bool {
        let image = self.image_base;
        if image == 0 { return self.attach(); }
        let prior_data_model = self.data_model;
        let prior_generation = self.session_generation;
        if self.attach_at(image) { return true; }
        if !self.attach() { return false; }
        if self.data_model == prior_data_model {
            self.session_generation = prior_generation;
        }
        true
    }

                                                                               
    pub fn refresh(&mut self) -> bool {
        if self.image_base == 0 {
            return self.attach();
        }
        let invalidate = |this: &mut Self| {
            if this.data_model != 0 {
                this.session_generation += 1;
            }
            this.visual_engine = 0;
            this.fake_data_model = 0;
            this.data_model = 0;
            false
        };

        let ve = read_ptr_or(self.image_base + RVA_VISUAL_ENGINE_POINTER, 0);
        if ve == 0 {
            return invalidate(self);
        }
        let fdm = read_ptr_or(ve + VISUAL_ENGINE_FAKE_DATA_MODEL, 0);
        if fdm == 0 || fdm > USER_MAX_ADDRESS.saturating_sub(FAKE_DATA_MODEL_REAL_DATA_MODEL) {
            return invalidate(self);
        }
        let dm = fdm + FAKE_DATA_MODEL_REAL_DATA_MODEL;
        if dm == 0 || !self.is_instance(dm) {
            return invalidate(self);
        }
        if dm != self.data_model {
            self.session_generation += 1;
        }
        self.visual_engine = ve;
        self.fake_data_model = fdm;
        self.data_model = dm;
        true
    }

    fn scan_elf_images(&self) -> Vec<usize> {
        let mut hits = Vec::new();
        let mut info = elixir_win::types::SystemInfo::zeroed();
        unsafe {
            k32::GetSystemInfo(&mut info);
        }
        let mut address = info.minimum_application_address as usize;
        let limit = info.maximum_application_address as usize;

        while address < limit {
            let region = match query_region(address) {
                Some(value) => value,
                None => break,
            };
            let base = region.base_address as usize;
            let next = base.saturating_add(region.region_size);

            if region.state == MEM_COMMIT
                && region.protect & PAGE_NOACCESS == 0
                && region.protect & PAGE_GUARD == 0
            {
                let mut header = [0u8; 64];
                if read_raw(base, &mut header)
                    && header[0] == 0x7F
                    && header[1] == b'E'
                    && header[2] == b'L'
                    && header[3] == b'F'
                {
                    let is_64 = header[4] == 2;
                    let little_endian = header[5] == 1;
                    let kind = u16::from_le_bytes([header[16], header[17]]);
                    let machine = u16::from_le_bytes([header[18], header[19]]);
                    if is_64 && little_endian && machine == ELF_MACHINE_X86_64 && kind == ELF_TYPE_DYN
                    {
                        hits.push(base);
                    }
                }
            }

            if next <= address {
                break;
            }
            address = next;
        }
        hits
    }

    fn resolve_chain(&mut self, image_base: usize) -> bool {
        let ve = read_ptr_or(image_base + RVA_VISUAL_ENGINE_POINTER, 0);
        if ve == 0 {
            return false;
        }
        let fdm = read_ptr_or(ve + VISUAL_ENGINE_FAKE_DATA_MODEL, 0);
        if fdm == 0 || fdm > USER_MAX_ADDRESS.saturating_sub(FAKE_DATA_MODEL_REAL_DATA_MODEL) {
            return false;
        }
        let dm = fdm + FAKE_DATA_MODEL_REAL_DATA_MODEL;
        if dm == 0 || !self.is_instance(dm) {
            return false;
        }
        let mut dm_name = String::new();
        if !self.name(dm, &mut dm_name) || dm_name.is_empty() || dm_name.len() > NAME_MAX_LENGTH {
            return false;
        }
        self.image_base = image_base;
        self.visual_engine = ve;
        self.fake_data_model = fdm;
        self.data_model = dm;
        true
    }

                                                                       
    pub fn read_std_string(&self, address: usize, out: &mut String) -> bool {
        out.clear();
        if !plausible_ptr(address) {
            return false;
        }
        let mut head = [0u8; 24];
        if !read_raw(address, &mut head) {
            return false;
        }

                                                                       
        let short_length = (head[0] >> 1) as usize;
        if head[0] & 1 == 0 && short_length > 0 && short_length <= 22 {
            let body = &head[1..=short_length];
            if body.iter().all(|&c| c >= 0x20 && c != 0x7F) {
                *out = String::from_utf8_lossy(body).into_owned();
                return true;
            }
        }

                                                                   
        // libc++ long string layout: qword0 = capacity | 1, qword1 = size,
        // qword2 = data pointer. The previous parser treated qword0 as the
        // pointer, so every descriptor name longer than 22 bytes missed.
        let size = u64::from_le_bytes(head[8..16].try_into().unwrap()) as usize;
        let data = u64::from_le_bytes(head[16..24].try_into().unwrap()) as usize;
        if !plausible_ptr(data) || size == 0 || size > NAME_MAX_LENGTH {
            return false;
        }
        let mut buffer = vec![0u8; size];
        if !read_raw(data, &mut buffer) {
            return false;
        }
        *out = String::from_utf8_lossy(&buffer).into_owned();
        true
    }

    pub fn is_instance(&self, instance: usize) -> bool {
        if !plausible_ptr(instance) {
            return false;
        }
        read_ptr_or(instance + INSTANCE_SELF_REF, 0) == instance
    }

    pub fn name(&self, instance: usize, out: &mut String) -> bool {
        out.clear();
        if !plausible_ptr(instance) {
            return false;
        }
        let container = read_ptr_or(instance + INSTANCE_NAME_CONTAINER, 0);
        if container == 0 {
            return false;
        }
        self.read_std_string(container, out)
    }

    pub fn class_name(&self, instance: usize, out: &mut String) -> bool {
        out.clear();
        if !plausible_ptr(instance) {
            return false;
        }
        let descriptor = read_ptr_or(instance + INSTANCE_CLASS_DESCRIPTOR, 0);
        if descriptor == 0 {
            return false;
        }
        for slot in [
            descriptor + DESCRIPTOR_CLASS_NAME,
            descriptor,
            descriptor + 16,
        ] {
            let string_object = read_ptr_or(slot, 0);
            if string_object != 0 && self.read_std_string(string_object, out) {
                return true;
            }
        }
        false
    }

    pub fn parent(&self, instance: usize) -> usize {
        read_ptr_or(instance + INSTANCE_PARENT, 0)
    }

    fn collect_children_from(&self, vector_address: usize, out: &mut Vec<usize>) -> bool {
        let begin = match read_ptr(vector_address + HOLDER_BEGIN) {
            Some(value) => value,
            None => return false,
        };
        let end = match read_ptr(vector_address + HOLDER_END) {
            Some(value) => value,
            None => return false,
        };
        if !plausible_ptr(begin) || !plausible_ptr(end) || end <= begin {
            return false;
        }
        let span = end - begin;
        if span % CHILD_SLOT_STRIDE != 0 {
            return false;
        }
        let count = span / CHILD_SLOT_STRIDE;
        if count == 0 || count > MAX_CHILD_SLOTS {
            return false;
        }

        let mut found = Vec::with_capacity(count.min(WALK_MAX_CHILDREN));
        let mut live = 0usize;
        let mut good = 0usize;
        for index in 0..count {
            let slot = begin + index * CHILD_SLOT_STRIDE;
            let candidate = read_ptr_or(slot, 0);
            if candidate == 0 {
                continue;
            }
            live += 1;
            if self.is_instance(candidate) {
                good += 1;
                if found.len() < WALK_MAX_CHILDREN {
                    found.push(candidate);
                }
            }
        }
                                                                                       
        if live == 0 || good * 10 < live * 9 {
            return false;
        }
        *out = found;
        true
    }

    pub fn children(&self, instance: usize) -> Vec<usize> {
        let mut out = Vec::new();
        if !plausible_ptr(instance) {
            return out;
        }
        let holder = read_ptr_or(instance + INSTANCE_CHILDREN_HOLDER, 0);
        if holder != 0 && self.collect_children_from(holder, &mut out) {
            return out;
        }
        out.clear();
        if self.collect_children_from(instance + DATA_MODEL_SERVICE_VECTOR, &mut out) {
            return out;
        }
        out.clear();
        out
    }

    pub fn find_child(&self, instance: usize, wanted: &str) -> usize {
        let mut current = String::new();
        for child in self.children(instance) {
            if self.name(child, &mut current) && current == wanted {
                return child;
            }
        }
        0
    }

    pub fn find_child_by_class(&self, instance: usize, wanted: &str) -> usize {
        let mut current = String::new();
        for child in self.children(instance) {
            if self.class_name(child, &mut current) && current == wanted {
                return child;
            }
        }
        0
    }

    pub fn workspace(&self) -> usize {
        read_ptr_or(self.data_model + DATA_MODEL_WORKSPACE, 0)
    }

    pub fn world_gravity(&self) -> Option<f32> {
        let world = read_ptr_or(self.workspace() + WORKSPACE_WORLD, 0);
        if world == 0 {
            return None;
        }
        read_f32(world + WORLD_GRAVITY)
    }

    pub fn players(&self) -> usize {
        self.find_child(self.data_model, "Players")
    }

    pub fn local_player(&self) -> usize {
        let service = self.players();
        if service == 0 {
            return 0;
        }
        read_ptr_or(service + PLAYERS_LOCAL_PLAYER, 0)
    }

    pub fn current_camera(&self) -> usize {
        let workspace = self.workspace();
        if workspace == 0 {
            return 0;
        }
        read_ptr_or(workspace + WORKSPACE_CURRENT_CAMERA, 0)
    }

    pub fn place_id(&self) -> Option<i64> {
        read_i64(self.data_model + DATA_MODEL_PLACE_ID)
    }

    pub fn resolve_humanoid(&self, humanoid: usize) -> HumanoidLayout {
        let health = read_f32_or(humanoid + HUMANOID_HEALTH, -1.0);
        let walk_speed = read_f32_or(humanoid + HUMANOID_WALK_SPEED, -1.0);
        let jump_power = read_f32_or(humanoid + HUMANOID_JUMP_POWER, -1.0);
        let sane = |value: f32, limit: f32| value >= 0.0 && value <= limit;
        if !(sane(health, 1_000_000.0) && sane(walk_speed, 10_000.0) && sane(jump_power, 10_000.0)) {
            return HumanoidLayout::default();
        }
        HumanoidLayout {
            health: HUMANOID_HEALTH,
            max_health: HUMANOID_MAX_HEALTH,
            walk_speed: HUMANOID_WALK_SPEED,
            jump_power: HUMANOID_JUMP_POWER,
            jump_height: HUMANOID_JUMP_HEIGHT,
            source: "live",
        }
    }
}
