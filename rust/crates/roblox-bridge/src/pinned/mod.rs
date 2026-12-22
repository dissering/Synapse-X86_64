//! Pinned Roblox 2.750.0.2046 layout mirror.
//!
//! The generated modules in this directory are direct translations of the
//! dumper output that used to live in `RobloxBridge/detail/*.hpp`:
//!
//! * [`internal`] - engine addresses and field offsets (`2.750.0.2046.h`)
//! * [`offsets`] - reflected property offsets (`offsets/external.hpp` and
//!   `offsets/offsets_all.hpp`)
//! * [`structs`] - 931 raw structs with 12,080 assertions (`offsets/structs.hpp`)
//!
//! The cross-checks below tie the field offsets, the reflected class layouts
//! and the raw structs together. They fail at compile time if a different dump
//! is dropped in.

#![allow(non_snake_case, non_upper_case_globals)]

// Generated files keep their mechanical formatting; rustfmt must not reflow
// the multi-megabyte mirrors.
#[rustfmt::skip]
pub mod internal;
#[rustfmt::skip]
pub mod offsets;
#[rustfmt::skip]
pub mod structs;

/// Dumped Roblox version.
pub const kVersion: &str = "2.750.0.2046";
/// Dumped Roblox build number.
pub const kBuild: u32 = 25104;
/// GNU build id of the dumped binary.
pub const kBuildId: &str = "13370089d386084707905b264a71676e09fdd532";
/// SHA-1 of the dumped binary.
pub const kSha1: &str = "19894f469d9e54000c51954a76a05439fcccacad";
/// SHA-256 of the dumper source used for the mirror.
pub const kSourceSha256: &str = "a6d8abb3d8fd0867b15973cb529d248f2cdb7d20169a1b42883806ee8ebddea3";
/// Number of internal offsets.
pub const kInternalOffsets: u32 = 1149;
/// Number of reflected property offsets.
pub const kExternalOffsets: u32 = 1481;
/// Number of all reflected offsets.
pub const kAllOffsets: u32 = 12631;
/// Number of raw structs.
pub const kStructs: u32 = 931;
/// Number of translated static assertions.
pub const kStaticAsserts: u32 = 12080;

// 2.750.0.2046.h and offsets_all.hpp describe the same root Instance layout.
const _: () = assert!(internal::Instance::ClassDescriptor == offsets::instance::classdescriptor);
const _: () = assert!(internal::Instance::Parent == offsets::instance::parent);
const _: () = assert!(internal::Instance::NameContainer == offsets::instance::namecontainer);
const _: () = assert!(internal::Instance::ChildrenStart == offsets::instance::childrenstart);
const _: () = assert!(internal::Instance::ChildrenHolder == offsets::instance::childrenholder);

// The raw struct, the per-class struct, and the dumped offsets agree.
const _: () = assert!(
    std::mem::offset_of!(structs::Instance, ClassDescriptor) == internal::Instance::ClassDescriptor
);
const _: () =
    assert!(std::mem::offset_of!(structs::Instance, Parent) == internal::Instance::Parent);
const _: () = assert!(
    std::mem::offset_of!(structs::Instance, NameContainer) == internal::Instance::NameContainer
);
const _: () = assert!(
    std::mem::offset_of!(structs::Instance, ChildrenHolder) == internal::Instance::ChildrenHolder
);
const _: () = assert!(
    std::mem::offset_of!(structs::classes::Instance, classdescriptor)
        == offsets::instance::classdescriptor
);
const _: () =
    assert!(std::mem::offset_of!(structs::classes::Instance, parent) == offsets::instance::parent);
const _: () = assert!(
    std::mem::offset_of!(structs::classes::Instance, anon_0)
        + std::mem::offset_of!(structs::classes::Instance_union_0, namecontainer)
        == offsets::instance::namecontainer
);
const _: () = assert!(
    std::mem::offset_of!(structs::classes::Instance, anon_0)
        + std::mem::offset_of!(structs::classes::Instance_union_0, anon_0)
        + std::mem::offset_of!(structs::classes::Instance_union_0_struct_0, anon_0)
        + std::mem::offset_of!(
            structs::classes::Instance_union_0_struct_0_union_0,
            childrenstart
        )
        == offsets::instance::childrenstart
);
const _: () = assert!(
    std::mem::offset_of!(structs::classes::Instance, anon_0)
        + std::mem::offset_of!(structs::classes::Instance_union_0, anon_0)
        + std::mem::offset_of!(structs::classes::Instance_union_0_struct_0, anon_0)
        + std::mem::offset_of!(
            structs::classes::Instance_union_0_struct_0_union_0,
            childrenholder
        )
        == offsets::instance::childrenholder
);

// Common gameplay structs used by the bridge's reflection offsets.
const _: () =
    assert!(std::mem::offset_of!(structs::DataModel, Workspace) == offsets::datamodel::workspace);
const _: () =
    assert!(std::mem::offset_of!(structs::DataModel, PlaceId) == offsets::datamodel::placeid);
const _: () =
    assert!(std::mem::offset_of!(structs::DataModel, GameId) == offsets::datamodel::gameid);
const _: () = assert!(std::mem::offset_of!(structs::DataModel, JobId) == offsets::datamodel::jobid);
const _: () = assert!(std::mem::offset_of!(structs::Workspace, World) == offsets::Workspace::World);
const _: () = assert!(
    std::mem::offset_of!(structs::Workspace, CurrentCamera) == offsets::workspace::currentcamera
);
const _: () = assert!(
    std::mem::offset_of!(structs::Workspace, DistributedGameTime)
        == offsets::workspace::distributedgametime
);
const _: () = assert!(std::mem::offset_of!(structs::World, Gravity) == offsets::World::Gravity);
const _: () = assert!(
    std::mem::offset_of!(structs::BasePart, Transparency) == offsets::BasePart::Transparency
);
const _: () =
    assert!(std::mem::offset_of!(structs::BasePart, Reflectance) == offsets::BasePart::Reflectance);
const _: () = assert!(std::mem::offset_of!(structs::Part, Shape) == offsets::Part::Shape);
const _: () =
    assert!(std::mem::offset_of!(structs::Player, Character) == offsets::Player::Character);
const _: () =
    assert!(std::mem::offset_of!(structs::Players, LocalPlayer) == offsets::Players::LocalPlayer);

// Signal / scheduler offsets the native side relies on.
const _: () = assert!(internal::Signal::DescriptorFlags == 0x38);
const _: () = assert!(internal::Signal::DescriptorMember == 0x90);
const _: () = assert!(internal::Signal::FireEventVtableSlotOffset == 0x40);
const _: () = assert!(internal::Signal::ArgumentStride == 0x70);
const _: () = assert!(internal::TaskScheduler::JobArbiter == 0x1f8);
const _: () = assert!(internal::TaskScheduler::FrameIntervalSeconds == 0xb8);
const _: () = assert!(internal::ScriptContext::ResumeFacet == 0x9a0);
const _: () = assert!(internal::LuauState::size == 0xb8);
const _: () = assert!(internal::PropertyDescriptor::Flags == 0xb2);
const _: () = assert!(internal::SignalDescriptor::DescriptorFlags == 0x38);
const _: () = assert!(internal::FunctionDescriptor::Function == 0xa8);
const _: () = assert!(internal::ClassDescriptor::ClassName == 0x8);

// Generator manifest checks.
const _: () = assert!(kBuild == 25104);
const _: () = assert!(kStructs == 931);
const _: () = assert!(kInternalOffsets == 1149);
const _: () = assert!(kExternalOffsets == 1481);
const _: () = assert!(kAllOffsets == 12631);
const _: () = assert!(kStaticAsserts == 12080);
