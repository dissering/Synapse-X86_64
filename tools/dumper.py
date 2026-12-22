#!/usr/bin/env python3
"""Dump Roblox Android x86-64 offsets from libroblox.so into a C++ header."""

from __future__ import annotations

import argparse
import datetime
import hashlib
import re
import struct
import sys
from pathlib import Path

ELF_HEADER_SIZE = 64
ELFCLASS64 = 2
ELFDATA2LSB = 1
ET_DYN = 3
EM_X86_64 = 62
PT_LOAD = 1
SHT_NOBITS = 8
R_X86_64_RELATIVE = 8
GROUPED_BY_INFO = 1
GROUPED_BY_OFFSET_DELTA = 2
GROUPED_BY_ADDEND = 4
HAS_ADDEND = 8
MAX_PROGRAM_HEADERS = 256
MAX_SECTION_HEADERS = 512
MAX_APS2_RELOCS = 2_000_000
MAX_READ_SIZE = 1 << 20
MASK64 = (1 << 64) - 1
CLASS_NAME_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]{1,63}")
VERSION_RE = re.compile(rb"\x002\.\d+\.\d+\.\d+\x00")
KNOWN_VERSION_CODES = {"2.750.0.2046": 25104}


NAMESPACE_ORDER = ['Engine',
 'RenderStep',
 'ClickDetector',
 'Signal',
 'Capabilities',
 'ScriptContext',
 'Functions::TaskScheduler',
 'Functions::Signals',
 'Descriptor',
 'ClassDescriptor',
 'Module',
 'Functions::Scripts',
 'Functions::ScriptContext',
 'LuaState',
 'Functions::RobloxThread',
 'Functions::Instance',
 'TaskScheduler',
 'TString',
 'Udata',
 'TValue',
 'lua_State',
 'LuauState',
 'Lua',
 'Table',
 'ExtraSpace',
 'Luau',
 'GlobalState',
 'Scheduler',
 'Proto',
 'Reflection',
 'MemberMap',
 'Functions::Capabilities',
 'PropertyDescriptor',
 'Closure',
 'WeakRef',
 'ClassRegistry',
 'CallbackDescriptor',
 'CallInfo',
 'Instance',
 'FunctionDescriptor',
 'SecurityContext',
 'AccessorWrapper',
 'ChildrenHolder',
 'CClosure',
 'LClosure',
 'SignalDescriptor',
 'BindableEventSlot',
 'WaitScriptSlot',
 'LiveThreadRef']

LAYOUT_ENTRIES = [
    ('RenderStep', 'EntryStride', '0x48'),
    ('RenderStep', 'EntryWeakFunction', '0x18'),
    ('RenderStep', 'NodeFirst', '0x28'),
    ('RenderStep', 'NodeLast', '0x30'),
    ('RenderStep', 'NodePriority', '0x20'),
    ('ClickDetector', 'MouseClickSignal', '0xf0'),
    ('ClickDetector', 'MouseHoverEnterSignal', '0x100'),
    ('ClickDetector', 'MouseHoverLeaveSignal', '0x108'),
    ('ClickDetector', 'RightMouseClickSignal', '0xf8'),
    ('Signal', 'ArgumentStride', '0x70'),
    ('Signal', 'ArgumentType', '0x8'),
    ('Signal', 'DescriptorArgumentsBegin', '0x60'),
    ('Signal', 'DescriptorArgumentsEnd', '0x68'),
    ('Signal', 'DescriptorFireEventVtable', '0x40'),
    ('Signal', 'DescriptorFlags', '0x38'),
    ('Signal', 'DescriptorMember', '0x90'),
    ('Signal', 'FireEventVtableSlotOffset', '0x40'),
    ('Signal', 'RaiseEventVtable', '0x20'),
    ('Signal', 'SlotData', '0x30'),
    ('Signal', 'SlotDataSecondary', '0x38'),
    ('Signal', 'SlotOnce', '0xb5'),
    ('Signal', 'WaitHolder', '0x38'),
    ('Signal', 'WaitThreadId', '0x30'),
    ('Capabilities', 'CreateInstances', '0x80000'),
    ('Capabilities', 'Identity3GameProtoMask', '0x303fffffffffff0b'),
    ('Capabilities', 'LoadString', '0x20000'),
    ('Capabilities', 'LocalUser', '0x2'),
    ('Capabilities', 'NotAccessible', '0x20'),
    ('Capabilities', 'Players', '0x400000000'),
    ('Capabilities', 'Plugin', '0x1'),
    ('Capabilities', 'RobloxEngine', '0x10'),
    ('Capabilities', 'RobloxScript', '0x8'),
    ('Capabilities', 'RunClientScript', '0x100'),
    ('Capabilities', 'RunServerScript', '0x200'),
    ('Capabilities', 'Script', '0x303fffffffffff0b'),
    ('Capabilities', 'ScriptGlobals', '0x40000'),
    ('Capabilities', 'WritePlayer', '0x4'),
    ('ScriptContext', 'ResumeFacet', '0x9a0'),
    ('ScriptContext', 'StartOwnerFromContext', '0x8a8'),
    ('ScriptContext', 'StateA', '0x180'),
    ('ScriptContext', 'StateB', '0x2f0'),
    ('Descriptor', 'Name', '0x8'),
    ('ClassDescriptor', 'Base', '0x1b8'),
    ('ClassDescriptor', 'ClassName', '0x8'),
    ('ClassDescriptor', 'EventDescriptors', '0x88'),
    ('ClassDescriptor', 'FunctionDescriptors', '0xD0'),
    ('ClassDescriptor', 'Members', '0x1D8'),
    ('ClassDescriptor', 'Metadata', '0x1a8'),
    ('ClassDescriptor', 'PropertyDescriptors', '0x40'),
    ('Module', 'BytecodeAsset', '0x110'),
    ('Module', 'OwnerTag', '0x120'),
    ('Module', 'OwnerTagMask', '0x7'),
    ('Module', 'ProtectedSource', '0x108'),
    ('Module', 'Record', '0x128'),
    ('Module', 'RecordMap', '0x150'),
    ('Module', 'RecordMapTagMask', '0x7'),
    ('LuaState', 'Base', '0x20'),
    ('LuaState', 'BaseCI', '0x50'),
    ('LuaState', 'CallInfo', '0x30'),
    ('LuaState', 'CiLimit', '0x48'),
    ('LuaState', 'ExtraSpace', '0x60'),
    ('LuaState', 'Global', '0x18'),
    ('LuaState', 'Globals', '0x68'),
    ('LuaState', 'Namecall', '0x8'),
    ('LuaState', 'Stack', '0x40'),
    ('LuaState', 'StackLast', '0x28'),
    ('LuaState', 'StackSize', '0x80'),
    ('LuaState', 'Status', '0x3'),
    ('LuaState', 'Top', '0x38'),
    ('LuaState', 'UserData', '0x60'),
    ('TaskScheduler', 'Fps', '0xb8'),
    ('TaskScheduler', 'FrameIntervalSeconds', '0xb8'),
    ('TaskScheduler', 'JobArbiter', '0x1f8'),
    ('TaskScheduler', 'JobEnd', '0xd8'),
    ('TaskScheduler', 'JobStart', '0xd0'),
    ('TaskScheduler', 'Secondary', '0x200'),
    ('TString', 'Atom', '0x6'),
    ('TString', 'Data', '0x18'),
    ('TString', 'Hash', '0x10'),
    ('TString', 'Len', '0x14'),
    ('Udata', 'Data', '0x10'),
    ('Udata', 'Len', '0x4'),
    ('Udata', 'Metatable', '0x8'),
    ('Udata', 'Tag', '0x3'),
    ('TValue', 'Size', '0x10'),
    ('TValue', 'Tag', '0xc'),
    ('lua_State', 'base', '0x20'),
    ('lua_State', 'ci', '0x30'),
    ('lua_State', 'stack_end', '0x28'),
    ('lua_State', 'stack_last', '0x28'),
    ('lua_State', 'top', '0x38'),
    ('lua_State', 'userdata', '0x60'),
    ('LuauState', 'RobloxScriptBit', '0x8'),
    ('LuauState', 'assetId', '0x8'),
    ('LuauState', 'capabilities', '0x40'),
    ('LuauState', 'identity', '0x78'),
    ('LuauState', 'identityRecordSize', '0x18'),
    ('LuauState', 'size', '0xb8'),
    ('LuauState', 'thread', '0x18'),
    ('Table', 'Array', '0x18'),
    ('Table', 'Flags', '0x6'),
    ('Table', 'GcList', '0x28'),
    ('Table', 'LSizeNode', '0x4'),
    ('Table', 'LastFree', '0xC'),
    ('Table', 'Metatable', '0x28'),
    ('Table', 'Node', '0x10'),
    ('Table', 'NodeMask8', '0x6'),
    ('Table', 'ReadOnly', '0x6'),
    ('Table', 'SizeArray', '0x8'),
    ('Table', 'TMCache', '0x7'),
    ('ExtraSpace', 'Capabilities', '0x40'),
    ('ExtraSpace', 'Identity', '0x78'),
    ('ExtraSpace', 'Sandboxed', '0xa9'),
    ('ExtraSpace', 'Script', '0x68'),
    ('Luau', 'FunctionCount', '0x20'),
    ('GlobalState', 'AllGcPages', '0x330'),
    ('GlobalState', 'AllocHook', '0x640'),
    ('GlobalState', 'BuiltinPcall', '0x5478'),
    ('GlobalState', 'BuiltinXpcall', '0x5480'),
    ('GlobalState', 'CurrentWhite', '0x2a'),
    ('GlobalState', 'GcState', '0x2c'),
    ('GlobalState', 'GcThreshold', '0x8'),
    ('GlobalState', 'MainThread', '0xa8'),
    ('GlobalState', 'Metatables', '0x448'),
    ('GlobalState', 'OnThread', '0x668'),
    ('GlobalState', 'PostResume', '0x658'),
    ('GlobalState', 'PreResume', '0x650'),
    ('GlobalState', 'RegistryFree', '0x628'),
    ('GlobalState', 'TotalBytes', '0x10'),
    ('GlobalState', 'UserClose', '0x6d8'),
    ('Scheduler', 'ContextInstance', '0x1b0'),
    ('Scheduler', 'ContextJob', '0xc40'),
    ('Scheduler', 'GuardLock', '0x8'),
    ('Scheduler', 'GuardOwn', '0x20'),
    ('Scheduler', 'GuardSize', '0x28'),
    ('Scheduler', 'JobContext', '0x1b0'),
    ('Scheduler', 'ModelInstance', '0x1f0'),
    ('Scheduler', 'RunServiceRenderSteps', '0x110'),
    ('Scheduler', 'StepSlot', '0x9'),
    ('Scheduler', 'VtableCount', '0xa'),
    ('Proto', 'AbsoluteLines', '0x18'),
    ('Proto', 'Capabilities', '0x28'),
    ('Proto', 'Children', '0x90'),
    ('Proto', 'Code', '0x68'),
    ('Proto', 'CodeEntry', '0x80'),
    ('Proto', 'Constants', '0x60'),
    ('Proto', 'DebugName', '0x60'),
    ('Proto', 'Flags', '0x7'),
    ('Proto', 'IsVarArg', '0x5'),
    ('Proto', 'IsVararg', '0x5'),
    ('Proto', 'LineGapLog2', '0xa0'),
    ('Proto', 'LineInfo', '0x10'),
    ('Proto', 'MaxStackSize', '0x3'),
    ('Proto', 'NumParams', '0x4'),
    ('Proto', 'Nups', '0x6'),
    ('Proto', 'Protos', '0x90'),
    ('Proto', 'SizeCode', '0xb4'),
    ('Proto', 'SizeConstants', '0xa8'),
    ('Proto', 'SizeK', '0xa8'),
    ('Proto', 'SizeLines', '0xA4'),
    ('Proto', 'SizeP', '0x9c'),
    ('Proto', 'SizeProtos', '0x9c'),
    ('Proto', 'Source', '0x30'),
    ('Proto', 'UserData', '0xB0'),
    ('Reflection', 'TypeName', '0x8'),
    ('Reflection', 'TypeTag', '0x30'),
    ('MemberMap', 'EntryDescriptor', '0x0'),
    ('MemberMap', 'EntryKind', '0x8'),
    ('MemberMap', 'Stride', '0x10'),
    ('PropertyDescriptor', 'DescriptorAccessor', '0xb8'),
    ('PropertyDescriptor', 'DescriptorFlags', '0x93'),
    ('PropertyDescriptor', 'DescriptorGetter', '0x98'),
    ('PropertyDescriptor', 'DescriptorName', '0x8'),
    ('PropertyDescriptor', 'DescriptorRead', '0x38'),
    ('PropertyDescriptor', 'DescriptorTypeInfo', '0x70'),
    ('PropertyDescriptor', 'DescriptorWrite', '0x80'),
    ('PropertyDescriptor', 'Flags', '0xb2'),
    ('PropertyDescriptor', 'Owner', '0x30'),
    ('PropertyDescriptor', 'ScriptableMask', '0x10'),
    ('Closure', 'CFunction', '0x28'),
    ('Closure', 'Cont', '0x20'),
    ('Closure', 'DebugNameString', '0x18'),
    ('Closure', 'Env', '0x10'),
    ('Closure', 'Incomplete', '0x6'),
    ('Closure', 'IsC', '0x3'),
    ('Closure', 'NumUpvalues', '0x5'),
    ('Closure', 'Preload', '0x4'),
    ('Closure', 'Proto', '0x18'),
    ('Closure', 'StackSize', '0x4'),
    ('Closure', 'UpvalueValue', '0x8'),
    ('Closure', 'Upvalues', '0x20'),
    ('WeakRef', 'FunctionObjectId', '0x34'),
    ('WeakRef', 'FunctionThreadId', '0x30'),
    ('WeakRef', 'ThreadState', '0x28'),
    ('CallbackDescriptor', 'DescriptorAsync', '0x80'),
    ('CallbackDescriptor', 'DescriptorMember', '0x88'),
    ('CallInfo', 'Base', '0x0'),
    ('CallInfo', 'Closure', '0x10'),
    ('CallInfo', 'Entry', '0x0'),
    ('CallInfo', 'Flags', '0x2c'),
    ('CallInfo', 'Func', '0x10'),
    ('CallInfo', 'NumResults', '0x28'),
    ('CallInfo', 'Proto', '0x8'),
    ('CallInfo', 'SavedPc', '0x20'),
    ('CallInfo', 'Size', '0x30'),
    ('CallInfo', 'Top', '0x18'),
    ('Instance', 'ChildrenEnd', '0x8'),
    ('Instance', 'ChildrenHolder', '0x70'),
    ('Instance', 'ChildrenStart', '0x70'),
    ('Instance', 'ClassDescriptor', '0x18'),
    ('Instance', 'DataModelOnCloseInstanceAdjust', '0x1f0'),
    ('Instance', 'MemberDispatch', '0x18'),
    ('Instance', 'Name', '0x8'),
    ('Instance', 'NameContainer', '0x68'),
    ('Instance', 'Parent', '0x60'),
    ('FunctionDescriptor', 'Function', '0xa8'),
    ('SecurityContext', 'AssetId', '0x8'),
    ('SecurityContext', 'Capabilities', '0x28'),
    ('SecurityContext', 'Filter', '0x30'),
    ('SecurityContext', 'Identity', '0x0'),
    ('SecurityContext', 'LuaState', '0x18'),
    ('AccessorWrapper', 'Getter', '0x8'),
    ('AccessorWrapper', 'GetterAdjustment', '0x10'),
    ('AccessorWrapper', 'GetterSlot', '0x20'),
    ('AccessorWrapper', 'Setter', '0x18'),
    ('AccessorWrapper', 'SetterAdjustment', '0x20'),
    ('AccessorWrapper', 'SetterSlot', '0x28'),
    ('ChildrenHolder', 'Begin', '0x0'),
    ('ChildrenHolder', 'End', '0x8'),
    ('CClosure', 'CFunction', '0x28'),
    ('CClosure', 'Cont', '0x20'),
    ('LClosure', 'Proto', '0x18'),
    ('LClosure', 'Upvalues', '0x20'),
    ('SignalDescriptor', 'DescriptorFlags', '0x38'),
    ('BindableEventSlot', 'SlotData', '0x30'),
    ('WaitScriptSlot', 'WaitHolder', '0x38'),
    ('LiveThreadRef', 'WaitThreadId', '0x30'),
]

FUNCTION_ENTRIES = [
    ('Engine', 'firetouchinterest', '554889e54157415653504885ff74614889f34885', False),
    ('Engine', 'print', '554889e5534883ec18488b1d1477cb02', True),
    ('Functions::TaskScheduler', 'Accessor', '554889e54157415641554154534883ec484889fb488b055d', False),
    ('Functions::TaskScheduler', 'WaitingHybridScriptsJob', '554889e5415741564154534883ec204989f64889fb4c8b25eaecff04', False),
    ('Functions::Signals', 'Connect', '554889e54157415641554154534881ec880000004889fb4c8b25ecee', False),
    ('Functions::Signals', 'ConnectionDisconnect', '554889e5488b4760488b4018488b4028', False),
    ('Functions::Scripts', 'InvokeServer', '554889e54157415641554154534881ecc80100004989cc4989d54989', False),
    ('Functions::Scripts', 'RenderStepped', '554889e54157415653504189f64889fb488d3d75', False),
    ('Functions::Scripts', 'Spawn', '554889e5415741564154534883ec704889fb4c8b3df3e9e5', False),
    ('Functions::ScriptContext', 'RequireBypass', '554889e54157415641554154534881ecd803000048899528', False),
    ('Functions::RobloxThread', 'Identity', '554889e54157415653504989ff488d3d', False),
    ('Functions::Instance', 'GetProperty', '554889e54156534889fb488dbe580100004889d6e8f72a84', False),
    ('Lua', 'luaB_unpack', '554889e5415741564155415453504889fb41be01000000be01000000ba06000000e89255e5fd488b', True),
    ('Lua', 'luaD_call', '554889e5415741564155415453508955d44989f4', False),
    ('Lua', 'luaD_pcall', '554889e54157415641554154534883ec184d89c54989ce4889fbf20f', False),
    ('Lua', 'luaD_precall', '554889e5415741564155415453504189d64989f44889fb83', True),
    ('Lua', 'luaD_throw', '554889e541565389f34989febf180000', False),
    ('Lua', 'luaF_newLclosure', '554889e5415741564155415453504989ce4989d789f34989fc4c63ee', False),
    ('Lua', 'luaG_runerror', '554889e54156534881ecd00200004989', False),
    ('Lua', 'luaM_toobig', '554889e5488d356912d2fc31c0e8ea74', True),
    ('Lua', 'luaU_Deserialize', '554889e54157415641554154534881ec980000004c894d804189cc48', False),
    ('Lua', 'lua_createtable', '554889e5415741564154534189d64189f74889fb488b4718', False),
    ('Lua', 'lua_error', '554889e5be02000000e8e78a31ff5548', False),
    ('Lua', 'lua_gc', '554889e5415741564154534883ec1083', True),
    ('Lua', 'lua_getmetatable', '554889e54156534189f64889fb8a4702a8047415488b4b1824fb884302488b41204889431048895920488b4330488b4b384883c110483b481876154889dfbe01000000e8db34160085c00f84b20000004585f67e23488b43204489f148c1e104', False),
    ('Lua', 'lua_newthread', '554889e54156534889fb488b4718488b4838483b', False),
    ('Lua', 'lua_newuserdata', '554889e54157415653504189d64989f74889fb488b4718488b4838483b4830720d4889dfbe01000000e8cd10eaff8a43', True),
    ('Lua', 'lua_next', '554889e54156534189f64889fb8a4702a8047415488b4b1824fb884302488b41204889431048895920488b4330488b4b384883c110483b481876154889dfbe01000000e83ef1ffff85c00f84800000004585f67e264489f048c1e004488b4b20', True),
    ('Lua', 'lua_pushcclosurek', '554889e5415741564155415453504d89c4894dd44989d649', False),
    ('Lua', 'lua_pushlstring', '554889e5415741564154534989d64989f74889fb488b4718488b4838', False),
    ('Lua', 'lua_rawequal', '554889e54157415653504189d74989fe', True),
    ('Lua', 'lua_rawset', '554889e54157415653504889fb85f67e22488b43', True),
    ('Lua', 'lua_setfenv', '554889e54156534889fb85f67e22488b', False),
    ('Lua', 'lua_setmetatable', '554889e553504889fb85f67e2589f048', False),
    ('Lua', 'luaopen_base', '554889e54156534889fbbeeed8ffffe8', False),
    ('Lua', 'pseudo2addr', '81feeed8ffff743281feefd8ffff740f', True),
    ('Luau', 'LuaCheckStack', '554889e50fb747783dc8000000740c0f', False),
    ('Luau', 'bytecodeEntry', '554889e54157415641554154534883ec784189cc4989d74989f54889', True),
    ('Luau', 'checkcstack', '554889e50fb747783dc8000000740c0f', False),
    ('Luau', 'getfenv', '554889e553504889fbbe01000000e8b2', False),
    ('Luau', 'getmetatable', '554889e553504889fbbe01000000e851c2e5fd48', False),
    ('Luau', 'hget', '554889e54156534989f68b460c488d1d', True),
    ('Luau', 'hnext', '554889e54157415641554154534883ec184989d2', True),
    ('Luau', 'load', '554889e54157415641554154534881ec980000004c894d804189cc48', False),
    ('Luau', 'loadstring', '554889e54157415641554154534881ecd80000004889fb4c8b35a47b', False),
    ('Luau', 'luaE_newthread', '554889e54156534889fb0fb65706be88', False),
    ('Luau', 'luau_load', '554889e54157415641554154534883ec684989d54989f74889fb488b05d583f1', False),
    ('Luau', 'newthread', '554889e54156534889fb488b4718488b4838483b', False),
    ('Luau', 'next', '554889e54156534889fbbe01000000ba06000000e8dc71fc', True),
    ('Luau', 'objlen', '554889e585f67e22488b472089f148c1e1044801c14883c1f0483b4f38488d05dbbd2dfe480f42c1', True),
    ('Luau', 'pcall', '554889e541574156534883ec1889c848', False),
    ('Luau', 'pcall_protected', '554889e54157415641554154534883ec184d89c54989ce4889fbf20f', False),
    ('Luau', 'rawequal', '554889e553504889fbbe01000000e87c', True),
    ('Luau', 'rawget', '554889e553504889fbbe01000000ba06000000e82d69e5fd', True),
    ('Luau', 'rawset', '554889e553504889fbbe01000000ba06000000e8e268e5fd', True),
    ('Luau', 'resume', '554889e54157415653504889fbbeedd8ffffe860', False),
    ('Luau', 'runerror', '554889e54156534881ecd00200004989', False),
    ('Luau', 'select', '554889e54157415653504889fb488b47204c8b77384929c6', True),
    ('Luau', 'seterrorobj', '554889e54156534889d34989fe8d46fe', False),
    ('Luau', 'setfenv', '554889e54156534889fbbe02000000ba', False),
    ('Luau', 'setmetatable', '554889e54156534889fb488b4720488d', False),
    ('Luau', 'settable', '554889e54157415641554154534883ec3848894da8488955b04989f4', False),
    ('Luau', 'throw_', '554889e541565389f34989febf180000', False),
    ('Luau', 'tonumber', '554889e54157415641554154534883ec184889fb4c8b2d230ed00249', True),
    ('Luau', 'toobig', '554889e5488d356912d2fc31c0e8ea74', True),
    ('Luau', 'tostring', '554889e553504889fbbe01000000e8a5', True),
    ('Luau', 'unpack', '554889e5415741564155415453504889fb41be01000000be01000000ba06000000e89255e5fd488b', True),
    ('Functions::Capabilities', 'Check', '554889e54157415641554154534883ec284189cf4889d34989f44989', False),
]


class DumpError(Exception):
    pass


def require(condition: bool, message: str) -> None:
    if not condition:
        raise DumpError(message)


class ElfImage:
    def __init__(self, path: Path) -> None:
        self.path = path
        try:
            self.data = path.read_bytes()
        except OSError as exc:
            raise DumpError(f"cannot read {path}: {exc}") from exc
        data = self.data
        require(len(data) >= ELF_HEADER_SIZE, "file is too small to be ELF64")
        require(data[:4] == b"\x7fELF", "not an ELF file")
        require(
            data[4] == ELFCLASS64 and data[5] == ELFDATA2LSB,
            "expected 64-bit little-endian ELF",
        )
        require(struct.unpack_from("<H", data, 16)[0] == ET_DYN, "expected a shared object (ET_DYN)")
        require(struct.unpack_from("<H", data, 18)[0] == EM_X86_64, "expected an x86-64 ELF")

        e_phoff = struct.unpack_from("<Q", data, 32)[0]
        e_shoff = struct.unpack_from("<Q", data, 40)[0]
        e_phentsize, e_phnum = struct.unpack_from("<HH", data, 54)
        e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", data, 58)
        require(0 < e_phnum <= MAX_PROGRAM_HEADERS, "invalid program header count")
        require(e_phentsize == 56, "unexpected ELF64 program header size")
        require(
            e_phoff <= len(data) and e_phnum * e_phentsize <= len(data) - e_phoff,
            "program header table is out of bounds",
        )

        self.loads: list[tuple[int, int, int, int, int]] = []
        for index in range(e_phnum):
            offset = e_phoff + index * e_phentsize
            (
                p_type,
                p_flags,
                p_offset,
                p_vaddr,
                _p_paddr,
                p_filesz,
                p_memsz,
                _p_align,
            ) = struct.unpack_from("<IIQQQQQQ", data, offset)
            if p_type != PT_LOAD:
                continue
            require(p_filesz <= p_memsz, "PT_LOAD file size exceeds memory size")
            require(
                p_offset <= len(data) and p_filesz <= len(data) - p_offset,
                "PT_LOAD segment is out of bounds",
            )
            self.loads.append((p_vaddr, p_offset, p_filesz, p_memsz, p_flags))
        require(self.loads, "ELF has no loadable segments")

        require(0 < e_shnum <= MAX_SECTION_HEADERS, "invalid section header count")
        require(e_shentsize == 64, "unexpected ELF64 section header size")
        require(
            e_shoff <= len(data) and e_shnum * e_shentsize <= len(data) - e_shoff,
            "section header table is out of bounds",
        )
        require(e_shstrndx < e_shnum, "invalid section name table index")
        shstr_header = e_shoff + e_shstrndx * e_shentsize
        _name, _type, _flags, _addr, shstr_off, shstr_size = struct.unpack_from(
            "<IIQQQQ", data, shstr_header
        )
        require(
            shstr_off <= len(data) and shstr_size <= len(data) - shstr_off,
            "section name table is out of bounds",
        )
        shstr = data[shstr_off : shstr_off + shstr_size]

        self.sections: dict[str, tuple[int, int, int, int]] = {}
        for index in range(e_shnum):
            offset = e_shoff + index * e_shentsize
            sh_name, sh_type, _flags, sh_addr, sh_offset, sh_size = struct.unpack_from(
                "<IIQQQQ", data, offset
            )
            require(sh_name < len(shstr), "section name offset is out of bounds")
            name_end = shstr.find(b"\0", sh_name)
            require(name_end >= 0, "unterminated section name")
            name = shstr[sh_name:name_end].decode("latin1")
            if sh_type != SHT_NOBITS:
                require(
                    sh_offset <= len(data) and sh_size <= len(data) - sh_offset,
                    f"section {name} is out of bounds",
                )
            self.sections[name] = (sh_addr, sh_offset, sh_size, sh_type)

    def section(self, name: str) -> tuple[int, int, int]:
        require(name in self.sections, f"missing {name} section")
        address, offset, size, section_type = self.sections[name]
        require(section_type != SHT_NOBITS, f"section {name} has no file data")
        return address, offset, size

    def vread(self, address: int, size: int) -> bytes | None:
        require(0 <= size <= MAX_READ_SIZE, "invalid virtual read size")
        for vaddr, offset, filesz, _memsz, _flags in self.loads:
            if vaddr <= address and address + size <= vaddr + filesz:
                start = offset + (address - vaddr)
                return self.data[start : start + size]
        return None


class SlebReader:
    def __init__(self, data: bytes, position: int, end: int) -> None:
        self.data = data
        self.position = position
        self.end = end

    def sleb(self) -> int:
        result = 0
        shift = 0
        for _ in range(10):
            require(self.position < self.end, "truncated APS2 relocation table")
            byte = self.data[self.position]
            self.position += 1
            result |= (byte & 0x7F) << shift
            shift += 7
            if not (byte & 0x80):
                if shift < 64 and (byte & 0x40):
                    result |= -(1 << shift)
                return result
        raise DumpError("overlong APS2 relocation value")


def parse_aps2_relocations(elf: ElfImage) -> dict[int, int]:
    _rela_addr, rela_offset, rela_size = elf.section(".rela.dyn")
    region_end = rela_offset + rela_size
    start = elf.data.find(b"APS2", rela_offset, region_end)
    require(start >= 0, "packed APS2 relocation table not found")
    reader = SlebReader(elf.data, start + 4, region_end)
    num_relocs = reader.sleb()
    require(0 < num_relocs <= MAX_APS2_RELOCS, "invalid APS2 relocation count")
    r_offset = reader.sleb()
    r_addend = 0
    relocs: dict[int, int] = {}
    index = 0
    while index < num_relocs:
        group_size = reader.sleb()
        require(0 < group_size <= num_relocs - index, "invalid APS2 relocation group size")
        group_flags = reader.sleb()
        require((group_flags & ~0xF) == 0, "unsupported APS2 relocation group flags")
        group_delta = 0
        if group_flags & GROUPED_BY_OFFSET_DELTA:
            group_delta = reader.sleb()
        r_info = 0
        if group_flags & GROUPED_BY_INFO:
            r_info = reader.sleb()
        addend_mode = group_flags & (HAS_ADDEND | GROUPED_BY_ADDEND)
        if addend_mode == (HAS_ADDEND | GROUPED_BY_ADDEND):
            r_addend += reader.sleb()
        elif addend_mode != HAS_ADDEND:
            r_addend = 0
        for _ in range(group_size):
            if group_flags & GROUPED_BY_OFFSET_DELTA:
                r_offset += group_delta
            else:
                r_offset += reader.sleb()
            if not (group_flags & GROUPED_BY_INFO):
                r_info = reader.sleb()
            if addend_mode == HAS_ADDEND:
                r_addend += reader.sleb()
            if (r_info & 0xFFFFFFFF) == R_X86_64_RELATIVE and (r_info >> 32) == 0:
                relocs[r_offset & MASK64] = r_addend & MASK64
        index += group_size
    return relocs


def read_version(elf: ElfImage) -> str:
    if ".rodata" in elf.sections:
        _address, offset, size, _section_type = elf.sections[".rodata"]
        blob = elf.data[offset : offset + size]
    else:
        blob = elf.data
    versions = {match.group(0)[1:-1].decode("ascii") for match in VERSION_RE.finditer(blob)}
    require(len(versions) == 1, "could not uniquely identify Roblox version string")
    return versions.pop()


def read_build_id(elf: ElfImage) -> str:
    require(".note.gnu.build-id" in elf.sections, "missing .note.gnu.build-id section")
    _address, offset, size, section_type = elf.sections[".note.gnu.build-id"]
    require(section_type != SHT_NOBITS, "build ID section has no file data")
    notes = elf.data[offset : offset + size]
    position = 0
    while position + 12 <= len(notes):
        namesz, descsz, note_type = struct.unpack_from("<III", notes, position)
        position += 12
        name_end = position + namesz
        require(name_end <= len(notes), "truncated ELF note name")
        name = notes[position:name_end]
        position = (name_end + 3) & ~3
        desc_end = position + descsz
        require(desc_end <= len(notes), "truncated ELF note description")
        description = notes[position:desc_end]
        position = (desc_end + 3) & ~3
        if name.rstrip(b"\0") == b"GNU" and note_type == 3:
            require(description, "empty GNU build ID")
            return description.hex()
    raise DumpError("GNU build ID note not found")


def relocated_qword(elf: ElfImage, relocs: dict[int, int], address: int) -> int:
    if address in relocs:
        return relocs[address]
    raw = elf.vread(address, 8)
    return struct.unpack("<Q", raw)[0] if raw is not None else 0


def resolve_class_name(elf: ElfImage, relocs: dict[int, int], metadata: int) -> str | None:
    code = elf.vread(metadata, 320)
    if code is None:
        return None
    for index in range(len(code) - 7):
        if code[index] not in (0x48, 0x4C, 0x49, 0x4D) or code[index + 1] != 0x8D:
            continue
        if (code[index + 2] & 0xC7) != 0x05:
            continue
        displacement = struct.unpack_from("<i", code, index + 3)[0]
        target = metadata + index + 7 + displacement
        for field in (0x18, 0x20, 0x28, 0x10, 0x08, 0x00, 0x30):
            pointer = relocated_qword(elf, relocs, target + field)
            if not pointer:
                continue
            raw = elf.vread(pointer, 80)
            if raw is None:
                continue
            zero = raw.find(b"\0")
            if zero >= 0:
                raw = raw[:zero]
            text = raw.decode("latin1")
            if CLASS_NAME_RE.fullmatch(text):
                return text
    return None


def scan_class_registry(elf: ElfImage, relocs: dict[int, int]) -> dict[str, int]:
    text_addr, text_offset, text_size = elf.section(".text")
    text = elf.data[text_offset : text_offset + text_size]
    prefix = bytes.fromhex("554889e55350488b05")
    registry: dict[str, int] = {}
    position = 0
    while True:
        index = text.find(prefix, position)
        if index < 0:
            break
        position = index + 1
        if index + 0x50 > len(text):
            continue
        code = text[index : index + 0x50]
        if code[13:16] != b"\x48\x85\xc0" or code[16] != 0x75:
            continue
        if code[18:20] != b"\x8a\x05" or code[24:26] != b"\x84\xc0" or code[26] != 0x74:
            continue
        if code[28:31] != b"\x48\x8d\x05" or code[35:38] != b"\x48\x89\x05":
            continue
        displacement = struct.unpack_from("<i", code, 31)[0]
        target = text_addr + index + 35 + displacement
        slot_displacement = struct.unpack_from("<i", code, 38)[0]
        slot = text_addr + index + 42 + slot_displacement
        if target != slot + 8:
            continue
        require(
            code[49:52] == b"\x48\x8d\x3d"
            and code[56] == 0xE8
            and code[61:63] == b"\x85\xc0"
            and code[63] == 0x74
            and code[65] == 0xE8,
            f"unexpected class guard prologue at {text_addr + index:#x}",
        )
        constructor = text_addr + index + 70 + struct.unpack_from("<i", code, 66)[0]
        name = resolve_class_name(elf, relocs, constructor)
        require(name is not None, f"cannot resolve class name at {text_addr + index:#x}")
        require(name not in registry, f"duplicate class descriptor {name}")
        registry[name] = target
    require(registry, "no ClassRegistry descriptors found")
    return registry


def locate_function_signatures(elf: ElfImage) -> dict[str, int]:
    text_addr, text_offset, text_size = elf.section(".text")
    text = elf.data[text_offset : text_offset + text_size]
    cache: dict[str, int] = {}
    for namespace, name, signature, _uppercase in FUNCTION_ENTRIES:
        if signature in cache:
            continue
        require(len(signature) >= 8 and len(signature) % 2 == 0, "invalid signature encoding")
        pattern = bytes.fromhex(signature)
        first = text.find(pattern)
        require(first >= 0, f"signature not found for {namespace}::{name}")
        require(
            text.find(pattern, first + 1) < 0,
            f"signature is ambiguous for {namespace}::{name}",
        )
        cache[signature] = text_addr + first
    return cache


def render_header(
    version: str,
    version_code: int,
    build_id: str,
    sha1: str,
    dumped: str,
    classes: dict[str, int],
    function_rvas: dict[str, int],
) -> tuple[str, int]:
    values: dict[str, dict[str, str]] = {namespace: {} for namespace in NAMESPACE_ORDER}

    def put(namespace: str, name: str, value: str) -> None:
        require(namespace in values, f"namespace {namespace} missing from NAMESPACE_ORDER")
        require(name not in values[namespace], f"duplicate offset {namespace}::{name}")
        values[namespace][name] = value

    for namespace, name, value in LAYOUT_ENTRIES:
        put(namespace, name, value)
    for namespace, name, signature, uppercase in FUNCTION_ENTRIES:
        rva = function_rvas[signature]
        put(namespace, name, f"0x{rva:X}" if uppercase else hex(rva))
    for name in sorted(classes):
        put("ClassRegistry", name, hex(classes[name]))

    total = sum(len(entries) for entries in values.values())
    lines = [
        "/*",
        " *  Roblox Android x86-64 offsets",
        f" *  Roblox version: {version} (version code {version_code})",
        f" *  GNU build ID:   {build_id}",
        f" *  SHA-1:          {sha1}",
        f" *  Dumped:         {dumped}",
        f" *  Total offsets:  {total}",
        " */",
        "",
        "#pragma once",
        "#include <cstdint>",
        "",
        "// clang-format off",
        "namespace internal {",
    ]
    for namespace in NAMESPACE_ORDER:
        entries = values[namespace]
        if not entries:
            continue
        lines.append(f"    namespace {namespace} {{")
        for name in sorted(entries):
            lines.append(f"        inline constexpr uintptr_t {name} = {entries[name]};")
        lines.append("    }")
        lines.append("")
    lines.append("} // namespace internal")
    return "\n".join(lines) + "\n", total


def strip_path(raw: str) -> str:
    return raw.strip().strip('"').strip("'")


def prompt_input(prompt: str) -> str:
    try:
        return input(prompt)
    except EOFError as exc:
        raise DumpError("input ended before a path was provided") from exc


def resolve_so_path(argument: Path | None) -> Path:
    if argument is not None:
        require(argument.is_file(), f"file not found: {argument}")
        return argument
    while True:
        raw = strip_path(prompt_input("Path to libroblox.so: "))
        if not raw:
            print("enter a path to libroblox.so")
            continue
        candidate = Path(raw).expanduser()
        if candidate.is_file():
            return candidate
        print(f"file not found: {candidate}")


def resolve_output_path(argument: Path | None, version: str) -> Path:
    default = Path(__file__).resolve().parent / f"{version}.h"
    if argument is not None:
        candidate = argument.expanduser()
    else:
        raw = strip_path(prompt_input(f"Save offsets to [{default}]: "))
        candidate = Path(raw).expanduser() if raw else default
    if candidate.exists() and candidate.is_dir():
        candidate = candidate / f"{version}.h"
    return candidate.resolve()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--so", type=Path, help="path to libroblox.so (skips the path prompt)")
    parser.add_argument("--out", type=Path, help="output header path (skips the save prompt)")
    args = parser.parse_args(argv)
    try:
        so_path = resolve_so_path(args.so)
        elf = ElfImage(so_path)
        version = read_version(elf)
        version_code = KNOWN_VERSION_CODES.get(version)
        require(
            version_code is not None,
            f"unknown version code for Roblox {version}; add it to KNOWN_VERSION_CODES",
        )
        build_id = read_build_id(elf)
        sha1 = hashlib.sha1(elf.data).hexdigest()
        relocs = parse_aps2_relocations(elf)
        classes = scan_class_registry(elf, relocs)
        function_rvas = locate_function_signatures(elf)
        out_path = resolve_output_path(args.out, version)
        dumped = datetime.date.today().isoformat()
        header, total = render_header(
            version,
            version_code,
            build_id,
            sha1,
            dumped,
            classes,
            function_rvas,
        )
        try:
            with out_path.open("w", encoding="utf-8", newline="\n") as handle:
                handle.write(header)
        except OSError as exc:
            raise DumpError(f"cannot write {out_path}: {exc}") from exc
        print(f"Roblox {version} (version code {version_code})")
        print(f"GNU build ID: {build_id}")
        print(f"SHA-1: {sha1}")
        print(f"offsets: {total}")
        print(f"saved: {out_path}")
        return 0
    except DumpError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print(file=sys.stderr)
        return 130


if __name__ == "__main__":
    raise SystemExit(main())
