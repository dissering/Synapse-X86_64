// Build-specific offsets for Roblox Android x86-64 2.750.0.2046 (version code 25104).
// Layout constants are shared with the 0.750 client structures; addresses are for
// C:\Users\user\Downloads\Synapse-X-source\libroblox.so (SHA1 19894f469d9e54000c51954a76a05439fcccacad).

pub const BUILD_HASH: &str = "19894f469d9e54000c51954a76a05439fcccacad";
pub const BUILD_VERSION: &str = "2.750.0.2046";
pub const IMAGE_NAME: &str = "libroblox.so";

pub const RVA_VISUAL_ENGINE_POINTER: usize = 0x7A7_7A38;
pub const VISUAL_ENGINE_FAKE_DATA_MODEL: usize = 0x0D90;
pub const FAKE_DATA_MODEL_REAL_DATA_MODEL: usize = 0x01F0;

pub const DATA_MODEL_WORKSPACE: usize = 0x0150;
pub const DATA_MODEL_PLACE_ID: usize = 0x0190;
pub const DATA_MODEL_GAME_ID: usize = 0x0188;
pub const DATA_MODEL_CREATOR_ID: usize = 0x0180;
pub const DATA_MODEL_SERVICE_VECTOR: usize = 0x0098;

pub const WORKSPACE_CURRENT_CAMERA: usize = 0x0468;
pub const WORKSPACE_WORLD: usize = 0x03D0;
pub const WORLD_GRAVITY: usize = 0x0290;

pub const CAMERA_CFRAME: usize = 0x00B8;
pub const CAMERA_FOV: usize = 0x0120;

pub const PLAYERS_LOCAL_PLAYER: usize = 0x0108;
pub const PLAYER_CHARACTER: usize = 0x0288;
pub const PLAYER_DISPLAY_NAME: usize = 0x0108;
pub const PLAYER_USER_ID: usize = 0x00B8;
pub const PLAYER_TEAM_COLOR: usize = 0x03A4;

pub const INSTANCE_NAME_CONTAINER: usize = 0x68;
pub const INSTANCE_CLASS_DESCRIPTOR: usize = 0x18;
pub const INSTANCE_PARENT: usize = 0x60;
pub const INSTANCE_CHILDREN_HOLDER: usize = 0x70;
pub const HOLDER_BEGIN: usize = 0x00;
pub const HOLDER_END: usize = 0x08;
pub const INSTANCE_SELF_REF: usize = 0x08;
pub const INSTANCE_PRIMITIVE: usize = 0x168;
pub const DESCRIPTOR_CLASS_NAME: usize = 0x08;
pub const CHILD_SLOT_STRIDE: usize = 16;

pub const PRIMITIVE_CFRAME: usize = 0x00B0;
pub const PRIMITIVE_POSITION: usize = 0x00D4;
pub const PRIMITIVE_SIZE: usize = 0x01C4;

pub const HUMANOID_HEALTH: usize = 0x0174;
pub const HUMANOID_MAX_HEALTH: usize = 0x0190;
pub const HUMANOID_WALK_SPEED: usize = 0x01B8;
pub const HUMANOID_JUMP_POWER: usize = 0x018C;
pub const HUMANOID_JUMP_HEIGHT: usize = 0x0188;

pub const USER_MIN_ADDRESS: usize = 0x1_0000;
pub const USER_MAX_ADDRESS: usize = 0x7FFF_FFFF_FFFF;
pub const WALK_MAX_CHILDREN: usize = 512;
pub const NAME_MAX_LENGTH: usize = 512;
pub const MAX_CHILD_SLOTS: usize = 8192;

pub const TVALUE_STRIDE: usize = 0x10;
pub const TVALUE_TAG: usize = 0x0C;

// lua_State (security-fork layout, 0.750)
pub const LS_TOP_MEASURED: usize = 0x38;
pub const LS_STATUS: usize = 0x03;
pub const LS_CALL_DEPTH: usize = 0x78;
pub const LS_CI_LIMIT: usize = 0x48;
pub const LS_BASE_CI: usize = 0x50;
pub const LS_EXTRA_SPACE: usize = 0x60;
pub const LS_CALL_INFO: usize = 0x30;
pub const LS_GLOBAL: usize = 0x18;
pub const LS_STACK: usize = 0x40;
pub const LS_TOP: usize = LS_TOP_MEASURED;
pub const LS_BASE: usize = 0x20;
pub const LS_STACK_LAST: usize = 0x28;
pub const LS_STACK_SIZE: usize = 0x80;
pub const LS_GLOBALS: usize = 0x68;
pub const LS_NAMECALL: usize = 0x08;

// Lua ExtraSpace: capabilities/mask at +0x40, identity at +0x78.
pub const EXTRA_CAPABILITIES: usize = 0x40;
pub const EXTRA_IDENTITY: usize = 0x78;
pub const PROTO_CAPABILITIES: usize = 0x28;

pub const TSTRING_HASH: usize = 0x10;
pub const TSTRING_LEN: usize = 0x14;
pub const TSTRING_DATA: usize = 0x18;

pub const CLOSURE_ENV: usize = 0x10;
pub const CLOSURE_PROTO: usize = 0x18;
pub const CLOSURE_IS_C: usize = 3;
pub const CALLINFO_STRIDE: usize = 0x30;

pub const TAG_NIL: u32 = 0;
pub const TAG_BOOLEAN: u32 = 1;
pub const TAG_NUMBER: u32 = 3;
pub const TAG_STRING: u32 = 5;
pub const TAG_TABLE: u32 = 6;
pub const TAG_FUNCTION: u32 = 7;
pub const TAG_THREAD: u32 = 9;

pub const SCRIPT_CONTEXT_STATE_A: usize = 0x180;
pub const SCRIPT_CONTEXT_STATE_B: usize = 0x2F0;
pub const SCRIPT_CONTEXT_STATE: usize = SCRIPT_CONTEXT_STATE_A + SCRIPT_CONTEXT_STATE_B;

pub mod vtables {
    pub const SCRIPT_CONTEXT: usize = 0x6FE_1028;
    pub const DESCRIBED_SCRIPT_CONTEXT: usize = 0x704_3D70;
    pub const DATA_MODEL: usize = 0x6F8_DC30;
    pub const INSTANCE: usize = 0x6F0_7670;
}

pub mod lua {
    pub const GLOBALS_INDEX: i32 = -10002;
    pub const REGISTRY_INDEX: i32 = -10000;
    pub const PUSH_VALUE: usize = 0x236_45cc;
    pub const LUAU_LOAD: usize = 0x245_547A;
    pub const PCALL: usize = 0x24C_876D;
    pub const PCALL_PROTECTED: usize = 0x245_66CD;
    pub const CALL: usize = 0x247_6058;
    pub const LOADSTRING: usize = 0x46B_5CAE;
    pub const LOAD: usize = 0x353_3E15;
    pub const LUA_THROW: usize = 0x284_7C0E;
    pub const SET_ERROR_OBJ: usize = 0x250_443C;
    pub const RUN_ERROR: usize = 0x284_7AA8;
    pub const CHECK_CSTACK: usize = 0x353_7368;
    pub const RESUME: usize = 0x251_5659;
    pub const NEW_THREAD: usize = 0x245_2F1C;
    pub const NEW_THREAD_ALT: usize = 0x245_2FD7;
    pub const GETFENV: usize = 0x466_CC45;
    pub const SETFENV: usize = 0x466_C8A7;
    pub const OPCODE_MULTIPLIER: u8 = 0xCB;
    pub const OPCODE_CANONICAL_COUNT: u16 = 95;
    pub const CONTAINER_VERSION_MIN: u8 = 3;
    pub const CONTAINER_VERSION_MAX: u8 = 14;
    pub const CONTAINER_VERSION_ACCEPTED: u8 = 100;
}

pub mod scheduler {
    pub const TASK_SCHEDULER_ACCESSOR: usize = 0x213_C6F8;
    pub const TASK_SCHEDULER_POINTER: usize = 0x7AB_F738;
    pub const WAITING_HYBRID_SCRIPTS_JOB: usize = 0x236_EB6A;
}
