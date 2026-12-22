//! Port of bridge_smoke.cpp: the same 136 checks, inputs and expected values.

use std::cell::Cell;

use clvm_core::Value;
use roblox_bridge::pinned;
use roblox_bridge::{Bridge, BridgeMode, ReflectionVariant, VariantKind};

thread_local! {
    static CHECKS: Cell<usize> = const { Cell::new(0) };
}

fn check(condition: bool, label: &str) {
    CHECKS.with(|checks| checks.set(checks.get() + 1));
    assert!(condition, "check failed: {label}");
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4
}

fn eval_text(bridge: &mut Bridge, expression: &str) -> String {
    let source = format!("return tostring({expression})");
    let result = bridge.run_script(&source, "=smoke_eval", true);
    if !result.ok {
        return format!("<error:{}>", result.error_message);
    }
    let Some(first) = result.values.first() else {
        return "<no-value>".into();
    };
    if first.kind == VariantKind::String {
        first.string_value.clone()
    } else {
        "<non-string>".into()
    }
}

fn logs_contain(bridge: &Bridge, needle: &str) -> bool {
    bridge.logs().iter().any(|line| line.contains(needle))
}

#[test]
fn smoke_suite() {
    let mut bridge = Bridge::new(BridgeMode::Standalone);
    check(
        bridge.is_standalone() && !bridge.is_attached(),
        "bridge starts in standalone mode",
    );
    check(
        pinned::kExternalOffsets == 1481 && pinned::kAllOffsets == 12631,
        "pinned offset mirror counts match 2.750.0.2046",
    );
    check(
        pinned::internal::Instance::Parent == pinned::offsets::instance::parent,
        "2.750.0.2046.h and offsets_all.hpp agree on Instance::Parent",
    );
    check(
        pinned::internal::Signal::SlotOnce == 0xb5 && pinned::internal::LuauState::size == 0xb8,
        "signal and LuauState pinned offsets are present",
    );

    // ---- game / workspace / Instance ----------------------------------------
    let game = bridge.game();
    let workspace = bridge.workspace();
    check(
        game.is_some() && workspace.is_some(),
        "game and workspace exist",
    );
    let game = game.expect("game");
    let workspace = workspace.expect("workspace");
    check(
        game.class_name() == "DataModel" && game.name() == "Game",
        "game is a DataModel named Game",
    );
    check(
        workspace.class_name() == "Workspace" && workspace.name() == "Workspace",
        "workspace is a Workspace named Workspace",
    );
    check(
        workspace.parent().as_ref() == Some(&game),
        "workspace is parented to game",
    );
    check(
        eval_text(&mut bridge, "game == workspace.Parent") == "true",
        "Lua game equals workspace.Parent",
    );
    check(
        eval_text(&mut bridge, "workspace.ClassName") == "Workspace",
        "Lua sees workspace.ClassName",
    );
    check(
        eval_text(&mut bridge, "game.Workspace == workspace") == "true",
        "DataModel.Workspace points to workspace",
    );

    // ---- C++ property get/set and hierarchy --------------------------------
    let cpp_part = bridge.create_instance("Part", Some(&workspace), "CppPart");
    check(cpp_part.is_ok(), "createInstance(Part) from C++ succeeds");
    let cpp_part = cpp_part.expect("cpp part");
    check(
        cpp_part.parent().as_ref() == Some(&workspace)
            && workspace.children().last() == Some(&cpp_part),
        "C++-created Part is attached to workspace",
    );
    let prop = bridge.get_property(&cpp_part, "Transparency");
    check(
        prop.as_ref()
            .is_some_and(|p| p.kind == VariantKind::Number && approx(p.number_value, 0.0)),
        "default BasePart.Transparency is 0",
    );
    let prop = bridge.get_property(&cpp_part, "Size");
    check(
        prop.as_ref().is_some_and(|p| {
            p.kind == VariantKind::Vector3
                && approx(p.vector3.x as f64, 4.0)
                && approx(p.vector3.y as f64, 1.0)
                && approx(p.vector3.z as f64, 2.0)
        }),
        "default BasePart.Size is Vector3(4,1,2)",
    );
    check(
        bridge
            .set_property(
                &cpp_part,
                "Transparency",
                &ReflectionVariant::make_number(0.4),
            )
            .is_ok(),
        "C++ setProperty(Transparency, 0.4) succeeds",
    );
    let prop = bridge.get_property(&cpp_part, "Transparency");
    check(
        prop.as_ref().is_some_and(|p| approx(p.number_value, 0.4)),
        "C++ getProperty reads Transparency 0.4 back",
    );
    check(
        bridge
            .set_property(
                &cpp_part,
                "Name",
                &ReflectionVariant::make_string("CppRenamed"),
            )
            .is_ok()
            && cpp_part.name() == "CppRenamed",
        "C++ setProperty(Name) updates the instance",
    );
    let prop = bridge.get_property(&cpp_part, "Parent");
    check(
        prop.as_ref().is_some_and(|p| {
            p.kind == VariantKind::Object && p.object.as_ref() == Some(&workspace)
        }),
        "C++ getProperty(Parent) returns workspace",
    );
    check(
        bridge
            .set_property(
                &cpp_part,
                "ClassName",
                &ReflectionVariant::make_string("Folder"),
            )
            .is_err(),
        "ClassName is read-only for setProperty",
    );
    check(
        cpp_part.is_a("Part")
            && cpp_part.is_a("BasePart")
            && cpp_part.is_a("PVInstance")
            && cpp_part.is_a("Instance")
            && !cpp_part.is_a("Folder"),
        "C++ IsA follows Part -> BasePart -> PVInstance -> Instance",
    );
    check(
        eval_text(
            &mut bridge,
            "workspace:FindFirstChild('CppRenamed') == workspace.CppRenamed",
        ) == "true",
        "Lua FindFirstChild resolves the C++-created Part",
    );
    check(
        bridge.destroy_instance(&cpp_part).is_ok()
            && cpp_part.is_destroyed()
            && workspace.children().is_empty(),
        "C++ destroyInstance removes the Part from workspace",
    );

    // ---- Core Lua script: Instance creation, properties, namecall, cloning ---
    const CORE_SCRIPT: &str = r#"print("bridge-smoke-print")
local part = Instance.new("Part")
local folder = Instance.new("Folder")
folder.Name = "SmokeFolder"
folder.Parent = workspace
assert(part.ClassName == "Part")
assert(part.Name == "Part")
assert(part:IsA("Instance") and part:IsA("BasePart") and part:IsA("PVInstance"))
assert(not part:IsA("Folder"))
part.Name = "BridgePart"
part.Transparency = 0.25
part.Anchored = true
part.Size = Vector3.new(4, 2, 1)
part.Parent = folder
assert(part.Parent == folder)
assert(part.Anchored == true)
assert(math.abs(part.Transparency - 0.25) < 0.0001)
assert(part.Size.X == 4 and part.Size.Y == 2 and part.Size.Z == 1)
assert(part.Size.Magnitude > 4.5)
assert(#workspace:GetChildren() == 1)
assert(workspace:FindFirstChild("SmokeFolder") == folder)
assert(folder:FindFirstChild("BridgePart") == part)
assert(workspace:FindFirstChild("BridgePart", true) == part)
assert(folder:GetFullName() == "Game.Workspace.SmokeFolder")
assert(part:IsDescendantOf(workspace))
assert(workspace:IsAncestorOf(part))
assert(typeof(part) == "Part")
assert(typeof(folder) == "Folder")
assert(tostring(part) == "BridgePart")
local desc = workspace:GetDescendants()
assert(#desc == 2 and desc[1] == folder and desc[2] == part)
part:SetAttribute("Tag", "alpha")
assert(part:GetAttribute("Tag") == "alpha")
part:SetAttribute("Level", 7)
assert(part:GetAttribute("Level") == 7)
local attrs = part:GetAttributes()
assert(attrs.Tag == "alpha" and attrs.Level == 7)
local clone = folder:Clone()
clone.Name = "SmokeClone"
clone.Parent = workspace
local clonedPart = clone:FindFirstChild("BridgePart")
assert(clonedPart ~= nil and clonedPart.Name == "BridgePart" and clonedPart.Transparency == 0.25)
assert(clonedPart.Anchored == true)
assert(clonedPart.Size.X == 4)
assert(clonedPart:GetAttribute("Tag") == "alpha")
assert(clonedPart ~= part)
workspace.SmokeFolder:Destroy()
assert(folder.Parent == nil)
assert(workspace:FindFirstChild("SmokeFolder") == nil)
assert(part.Parent == nil)
clone:Destroy()
assert(#workspace:GetChildren() == 0)
_G.S1 = part.ClassName .. ":" .. tostring(part.Anchored) .. ":ok"
return "SCRIPT1_DONE"
"#;
    let core = bridge.run_script(CORE_SCRIPT, "=smoke_core", true);
    check(
        core.ok && core.completed,
        "core Luau script compiles and completes",
    );
    if !core.ok {
        eprintln!("  core error: {}\n{}", core.error_message, core.traceback);
    }
    check(
        core.values.len() == 1
            && core.values[0].kind == VariantKind::String
            && core.values[0].string_value == "SCRIPT1_DONE",
        "core script return value is converted back to C++",
    );
    check(
        eval_text(&mut bridge, "_G.S1") == "Part:true:ok",
        "Lua property mutation result matches expectations",
    );
    check(
        eval_text(&mut bridge, "#workspace:GetChildren()") == "0",
        "workspace is empty after core script cleanup",
    );
    check(
        logs_contain(&bridge, "bridge-smoke-print"),
        "CLVM print output is captured in bridge logs",
    );

    // ---- task scheduler: spawn/defer/delay/wait yield-resume ----------------
    const TASK_SCRIPT: &str = r#"local order = {}
task.spawn(function() table.insert(order, "spawn") end)
table.insert(order, "after_spawn")
task.defer(function() table.insert(order, "defer") end)
table.insert(order, "after_defer")
local w0 = task.wait()
local w1 = task.wait(0.03)
_G.WAIT_W0 = w0
_G.WAIT_W1 = w1
task.delay(0.02, function()
    _G.DELAYED = "yes"
end)
local w2 = task.wait(0.04)
_G.TASK_ORDER = table.concat(order, ",")
_G.WAIT_W2 = w2
task.delay(0.01, function()
    _G.LATE = "late"
    task.wait(0.01)
    _G.LATE2 = "late2"
end)
local w3 = task.wait(0.05)
_G.WAIT_W3 = w3
return "TASK_DONE"
"#;
    let task_result = bridge.run_script(TASK_SCRIPT, "=smoke_tasks", true);
    check(
        task_result.ok && task_result.completed,
        "task scheduler script compiles and completes",
    );
    if !task_result.ok {
        eprintln!(
            "  task error: {}\n{}",
            task_result.error_message, task_result.traceback
        );
    }
    check(
        eval_text(&mut bridge, "_G.TASK_ORDER") == "spawn,after_spawn,after_defer,defer",
        "task.spawn runs inline; task.defer runs after the yielding script",
    );
    let w1: f64 = eval_text(&mut bridge, "_G.WAIT_W1").parse().expect("w1");
    let w2: f64 = eval_text(&mut bridge, "_G.WAIT_W2").parse().expect("w2");
    let w3: f64 = eval_text(&mut bridge, "_G.WAIT_W3").parse().expect("w3");
    check(
        w1 >= 0.025 && w2 >= 0.035 && w3 >= 0.045,
        "task.wait returns elapsed time after resuming",
    );
    check(
        task_result.elapsed_seconds >= 0.095,
        "scheduler wall time covers all task.wait durations",
    );
    check(
        eval_text(&mut bridge, "_G.DELAYED") == "yes",
        "task.delay callback ran",
    );
    check(
        eval_text(&mut bridge, "_G.LATE2") == "late2",
        "task.delay callback can itself yield with task.wait",
    );
    check(
        eval_text(&mut bridge, "type(task.spawn)") == "function"
            && eval_text(&mut bridge, "spawn == task.spawn") == "true",
        "task library and legacy spawn alias share the native function",
    );

    // ---- signals: Connect/Once/Fire/Wait/Disconnect, property + child events
    const SIGNAL_SCRIPT: &str = r#"local sig = workspace.Changed
local log = {}
local c1 = sig:Connect(function(v) table.insert(log, "a:" .. tostring(v)) end)
local c2 = sig:Once(function(v) table.insert(log, "once:" .. tostring(v)) end)
_G.CONN_CONNECTED = c1.Connected
task.defer(function()
    sig:Fire("one")
    task.wait(0.02)
    sig:Fire("two")
end)
local waited = sig:Wait()
_G.SIGNAL_WAIT = tostring(waited)
task.wait(0.05)
c1:Disconnect()
c1:Disconnect()
_G.CONN_AFTER = c1.Connected
_G.CONN_ONCE = c2.Connected
_G.SIGNAL_LOG = table.concat(log, ",")
local pcs = workspace:GetPropertyChangedSignal("Name")
local propLog = ""
pcs:Connect(function(prop) propLog = tostring(prop) end)
workspace.Name = "WorkspaceRenamed"
workspace.Name = "Workspace"
_G.PROP_CHANGE = propLog
local changedLog = ""
workspace.Changed:Connect(function(prop) if prop == "Name" then changedLog = changedLog .. prop end end)
workspace.Name = "Workspace2"
workspace.Name = "Workspace"
_G.CHANGED_LOG = changedLog
local childLog = ""
local childConn = workspace.ChildAdded:Connect(function(child)
    childLog = childLog .. child.Name
    child:Destroy()
end)
local temp = Instance.new("Folder")
temp.Name = "TempChild"
temp.Parent = workspace
childConn:Disconnect()
_G.CHILD_LOG = childLog
_G.CHILD_LOG_CONN = childConn.Connected
_G.WORKSPACE_NAME = workspace.Name
return "SIGNAL_DONE"
"#;
    let signal_result = bridge.run_script(SIGNAL_SCRIPT, "=smoke_signals", true);
    check(
        signal_result.ok && signal_result.completed,
        "signal script compiles and completes",
    );
    if !signal_result.ok {
        eprintln!(
            "  signal error: {}\n{}",
            signal_result.error_message, signal_result.traceback
        );
    }
    check(
        eval_text(&mut bridge, "_G.CONN_CONNECTED") == "true"
            && eval_text(&mut bridge, "_G.CONN_AFTER") == "false"
            && eval_text(&mut bridge, "_G.CONN_ONCE") == "false",
        "connection Connected state updates and Once detaches",
    );
    check(
        eval_text(&mut bridge, "_G.SIGNAL_WAIT") == "one",
        "Signal:Wait resumed with the Fire argument",
    );
    check(
        eval_text(&mut bridge, "_G.SIGNAL_LOG") == "a:one,once:one,a:two",
        "Connect/Once/Fire ordering is correct",
    );
    check(
        eval_text(&mut bridge, "_G.PROP_CHANGE") == "Name",
        "GetPropertyChangedSignal(Name) fired",
    );
    check(
        eval_text(&mut bridge, "_G.CHANGED_LOG") == "NameName",
        "Changed fired for each Name write",
    );
    check(
        eval_text(&mut bridge, "_G.CHILD_LOG") == "TempChild"
            && eval_text(&mut bridge, "_G.CHILD_LOG_CONN") == "false",
        "ChildAdded fired on Parent assignment and its connection disconnected",
    );
    check(
        eval_text(&mut bridge, "_G.WORKSPACE_NAME") == "Workspace"
            && workspace.name() == "Workspace",
        "workspace name is restored after event tests",
    );

    // ---- host-fired signal and suspended script resumed by scheduler --------
    const CPP_SIGNAL_SCRIPT: &str = r#"local ev = workspace.Changed
ev:Connect(function(v) _G.CPP_SIGNAL = v end)
local got = ev:Wait()
_G.CPP_WAIT = got
return "CPP_SIGNAL_DONE"
"#;
    let pending_signal = bridge.run_script(CPP_SIGNAL_SCRIPT, "=smoke_cpp_signal", false);
    check(
        pending_signal.ok && !pending_signal.completed && pending_signal.script_id != 0,
        "signal script is queued without running to completion",
    );
    bridge.pump();
    check(
        eval_text(&mut bridge, "_G.CPP_SIGNAL") == "nil",
        "script is now suspended in Signal:Wait before host fire",
    );
    let host_fired = bridge.fire_signal(
        &workspace,
        "Changed",
        &[ReflectionVariant::make_string("from-cpp")],
    );
    check(
        host_fired && eval_text(&mut bridge, "_G.CPP_SIGNAL") == "from-cpp",
        "C++ fireSignal synchronously runs connected callback",
    );
    check(
        bridge.run_until_idle_with(2.0, 1_000_000),
        "scheduler resumes script waiting on host-fired signal",
    );
    check(
        eval_text(&mut bridge, "_G.CPP_WAIT") == "from-cpp",
        "Signal:Wait received arguments from C++ fire",
    );
    check(
        eval_text(&mut bridge, "_G.WORKSPACE_NAME") == "Workspace",
        "workspace name unchanged by signal test",
    );

    // ---- reflection variants ------------------------------------------------
    const VARIANT_SCRIPT: &str = r#"local v3 = Vector3.new(1, 2, 3)
local v2 = Vector2.new(10, 20)
local c = Color3.fromRGB(255, 128, 0)
local cf = CFrame.new(5, 6, 7)
local u = UDim2.new(0.5, 10, 0.25, -20)
local nr = NumberRange.new(1, 9)
local item = Enum.Material.Plastic
assert(typeof(v3) == "Vector3")
assert(v3.X == 1 and v3.Y == 2 and v3.Z == 3)
assert(v3.Magnitude > 3.7)
assert(typeof(v2) == "Vector2" and v2.X == 10 and v2.Y == 20)
assert(typeof(c) == "Color3" and math.abs(c.R - 1) < 0.001 and math.abs(c.G - 128/255) < 0.001)
assert(typeof(cf) == "CFrame" and cf.X == 5 and cf.Y == 6 and cf.Z == 7)
assert(cf.Position.X == 5 and cf.R00 == 1 and cf.R11 == 1)
assert(typeof(u) == "UDim2" and u.ScaleX == 0.5 and u.OffsetX == 10 and u.ScaleY == 0.25 and u.OffsetY == -20)
assert(u.X.Scale == 0.5 and u.Y.Offset == -20)
assert(typeof(nr) == "NumberRange" and nr.Min == 1 and nr.Max == 9)
assert(typeof(item) == "EnumItem" and item.EnumType == "Material" and item.Name == "Plastic")
assert(tostring(item) == "Enum.Material.Plastic")
assert(Enum.PartType.Ball.EnumType == "PartType")
assert(typeof(CFrame.identity) == "CFrame" and CFrame.identity.X == 0)
local fromOffset = UDim2.fromOffset(12, -8)
assert(fromOffset.ScaleX == 0 and fromOffset.OffsetX == 12 and fromOffset.ScaleY == 0 and fromOffset.OffsetY == -8)
_G.REFLECT_OK = "yes"
return "REFLECT_DONE"
"#;
    let variant_result = bridge.run_script(VARIANT_SCRIPT, "=smoke_variants", true);
    check(
        variant_result.ok && variant_result.completed,
        "reflection variant script compiles and completes",
    );
    if !variant_result.ok {
        eprintln!(
            "  variant error: {}\n{}",
            variant_result.error_message, variant_result.traceback
        );
    }
    check(
        eval_text(&mut bridge, "_G.REFLECT_OK") == "yes",
        "Lua-side variant assertions passed",
    );

    {
        let v2 = ReflectionVariant::make_vector2(1.5, -2.5);
        let lua = bridge.to_lua(&v2);
        let back = bridge.from_lua(lua);
        check(
            back.kind == VariantKind::Vector2
                && approx(back.vector2.x as f64, 1.5)
                && approx(back.vector2.y as f64, -2.5),
            "C++ -> Lua -> C++ Vector2 round trip",
        );
        let cf = ReflectionVariant::make_identity_coordinate_frame(9.0, 8.0, 7.0);
        let lua = bridge.to_lua(&cf);
        let cf_back = bridge.from_lua(lua);
        let rotation = cf_back.cframe.rotation;
        check(
            cf_back.kind == VariantKind::CoordinateFrame
                && approx(cf_back.cframe.position.x as f64, 9.0)
                && approx(cf_back.cframe.position.y as f64, 8.0)
                && approx(cf_back.cframe.position.z as f64, 7.0)
                && approx(rotation[0] as f64, 1.0)
                && approx(rotation[4] as f64, 1.0)
                && approx(rotation[8] as f64, 1.0),
            "C++ -> Lua -> C++ CoordinateFrame round trip",
        );
        let u = ReflectionVariant::make_udim2(0.25, 7, 0.75, -3);
        let lua = bridge.to_lua(&u);
        let u_back = bridge.from_lua(lua);
        check(
            u_back.kind == VariantKind::UDim2
                && approx(u_back.udim2.first.scale as f64, 0.25)
                && u_back.udim2.first.offset == 7
                && approx(u_back.udim2.second.scale as f64, 0.75)
                && u_back.udim2.second.offset == -3,
            "C++ -> Lua -> C++ UDim2 round trip",
        );
        let object = bridge
            .create_instance("Folder", None, "VariantObject")
            .expect("variant object");
        let lua = bridge.to_lua(&ReflectionVariant::make_object(object.clone()));
        let object_back = bridge.from_lua(lua);
        check(
            object_back.kind == VariantKind::Object && object_back.object.as_ref() == Some(&object),
            "Object variant resolves through Instance userdata codec",
        );
        bridge
            .destroy_instance(&object)
            .expect("destroy variant object");
    }
    {
        let vector_return =
            bridge.run_script("return Vector3.new(7, 54, 9)", "=smoke_vector_return", true);
        check(
            vector_return.ok
                && vector_return.values.len() == 1
                && vector_return.values[0].kind == VariantKind::Vector3
                && approx(vector_return.values[0].vector3.x as f64, 7.0)
                && approx(vector_return.values[0].vector3.y as f64, 54.0)
                && approx(vector_return.values[0].vector3.z as f64, 9.0),
            "Lua native vector return converts to Vector3 variant",
        );
        let enum_return =
            bridge.run_script("return Enum.Material.Plastic", "=smoke_enum_return", true);
        check(
            enum_return.ok
                && enum_return.values.len() == 1
                && enum_return.values[0].kind == VariantKind::EnumItem
                && enum_return.values[0].enum_type_name == "Material"
                && enum_return.values[0].enum_item_name == "Plastic",
            "Lua EnumItem return converts to EnumItem variant",
        );
    }

    // ---- Drawing API and hooks ----------------------------------------------
    const DRAWING_SCRIPT: &str = r#"local events = {}
local hidCreated = Drawing.addHook("created", function(d, shape) table.insert(events, "created:" .. tostring(shape)) end)
local hidUpdated = Drawing.addHook("updated", function(d, prop, value)
    if prop == "Thickness" then table.insert(events, "updated:" .. prop .. ":" .. tostring(value)) end
end)
local hidRender = Drawing.addHook("render", function(list) table.insert(events, "render:" .. tostring(#list)) end)
local hidRemoved = Drawing.addHook("removed", function(d) table.insert(events, "removed") end)
local sq = Drawing.new("Square")
assert(typeof(sq) == "Drawing")
sq.Size = Vector2.new(120, 40)
sq.Position = Vector2.new(5, 6)
sq.Color = Color3.fromRGB(255, 128, 0)
sq.Thickness = 3
sq.Visible = true
assert(#Drawing.getdrawings() == 1)
Drawing.render()
sq:Remove()
assert(#Drawing.getdrawings() == 0)
_G.DRAWING_EVENTS = table.concat(events, "|")
local extra = 0
local hidDead = Drawing.addHook("created", function() extra += 1 end)
local removedHook = Drawing.removeHook(hidDead)
local line = Drawing.new("Line")
line:Remove()
_G.DRAWING_EXTRA = tostring(extra) .. ":" .. tostring(removedHook)
_G.HOOK_REMOVALS = tostring(Drawing.removeHook(hidCreated)) .. "," .. tostring(Drawing.removeHook(hidUpdated)) .. "," .. tostring(Drawing.removeHook(hidRender)) .. "," .. tostring(Drawing.removeHook(hidRemoved))
return "DRAWING_DONE"
"#;
    let drawing_result = bridge.run_script(DRAWING_SCRIPT, "=smoke_drawing", true);
    check(
        drawing_result.ok && drawing_result.completed,
        "Drawing script compiles and completes",
    );
    if !drawing_result.ok {
        eprintln!(
            "  drawing error: {}\n{}",
            drawing_result.error_message, drawing_result.traceback
        );
    }
    check(
        eval_text(&mut bridge, "_G.DRAWING_EVENTS")
            == "created:Square|updated:Thickness:3|render:1|removed",
        "Drawing created/updated/render/removed hooks fire in order",
    );
    check(
        eval_text(&mut bridge, "_G.DRAWING_EXTRA") == "0:true",
        "Drawing.removeHook stops future hook dispatch",
    );
    check(
        eval_text(&mut bridge, "_G.HOOK_REMOVALS") == "true,true,true,true",
        "all four Drawing hooks removed successfully",
    );
    let drawing_clean = {
        let drawing = bridge.drawing();
        drawing.hook_count() == 0 && drawing.active_count() == 0
    };
    check(
        drawing_clean,
        "Drawing manager has no active hooks or objects left",
    );

    // ---- GC stress and script-side rooting ----------------------------------
    const GC_SCRIPT: &str = r#"local anchor = workspace
local f = Instance.new("Folder")
f.Name = "GcFolder"
f.Parent = anchor
local sig = f.Changed
local hits = 0
local conn = sig:Connect(function() hits += 1 end)
for i = 1, 250 do
    local t = {i, tostring(i) .. "-payload", Vector2.new(i, i)}
    local p = Instance.new("Part")
    p.Name = "Temp" .. tostring(i)
    p.Parent = f
    p:Destroy()
    if i % 25 == 0 then collectgarbage("collect") end
end
collectgarbage("collect")
f.Name = "GcFolderRenamed"
assert(hits == 1)
assert(anchor:FindFirstChild("GcFolderRenamed") == f)
assert(f.Name == "GcFolderRenamed")
local kids = f:GetChildren()
assert(#kids == 0)
conn:Disconnect()
f:Destroy()
collectgarbage("collect")
_G.GC_OK = tostring(hits) .. ":" .. anchor.Name
return "GC_DONE"
"#;
    let gc_result = bridge.run_script(GC_SCRIPT, "=smoke_gc", true);
    check(
        gc_result.ok && gc_result.completed,
        "GC stress script survives automatic and explicit collections",
    );
    if !gc_result.ok {
        eprintln!(
            "  gc error: {}\n{}",
            gc_result.error_message, gc_result.traceback
        );
    }
    check(
        eval_text(&mut bridge, "_G.GC_OK") == "1:Workspace",
        "signals and instance references survive GC stress",
    );

    // ---- explicit Bridge root API -------------------------------------------
    {
        let raw =
            bridge
                .host_mut()
                .eval_string("return { x = 42, s = 'kept' }", "=smoke_root", &[]);
        check(
            raw.ok && raw.values.len() == 1 && raw.values[0].is_tab(),
            "raw CLVM call produced a rooted-table candidate",
        );
        let before = bridge.root_count();
        let key = bridge.root_value(raw.values[0]);
        bridge.collect_garbage();
        bridge.collect_garbage();
        let held = bridge.get_root(key);
        check(
            bridge.has_root(key) && held.is_tab() && bridge.root_count() == before + 1,
            "rootValue keeps a GC table alive across collectGarbage",
        );
        let raw2 = bridge
            .host_mut()
            .eval_string("return { replaced = true }", "=smoke_root2", &[]);
        bridge.update_root(key, raw2.values[0]);
        bridge.collect_garbage();
        let replaced = bridge.get_root(key);
        let replaced_table = match replaced {
            Value::Table(table) => table,
            _ => panic!("rooted value is not a table"),
        };
        let replaced_key = bridge.host_mut().state_mut().intern_str("replaced");
        check(
            bridge
                .state()
                .table_get(replaced_table, Value::String(replaced_key))
                .truthy(),
            "updateRoot swaps the rooted value",
        );
        bridge.release_root(key);
        bridge.collect_garbage();
        check(
            !bridge.has_root(key) && bridge.root_count() == before,
            "releaseRoot drops the GC root",
        );
    }

    // ---- script errors and typed arguments -----------------------------------
    {
        let syntax = bridge.run_script("local =", "=smoke_syntax", true);
        check(
            !syntax.ok && syntax.completed && !syntax.error_message.is_empty(),
            "compile error is returned as a failed ScriptResult",
        );
        let runtime_error = bridge.run_script("error('smoke boom')", "=smoke_runtime", true);
        check(
            !runtime_error.ok
                && runtime_error.completed
                && runtime_error.error_message.contains("smoke boom"),
            "runtime error is returned with message",
        );
        let args = bridge.run_script_with_args(
            "local a, b = ...; return a + b",
            "=smoke_args",
            &[
                ReflectionVariant::make_number(20.0),
                ReflectionVariant::make_number(22.0),
            ],
            true,
        );
        check(
            args.ok
                && args.completed
                && args.values.len() == 1
                && args.values[0].kind == VariantKind::Number
                && approx(args.values[0].number_value, 42.0),
            "runScriptWithArgs passes values into the chunk varargs",
        );
        check(
            eval_text(&mut bridge, "type(loadstring('return 6 * 7'))") == "function",
            "loadstring still works in the bridge environment",
        );
    }

    // ---- virtual <-> real address mapping and closed attachment backend ------
    {
        let mapped = bridge.create_instance("Folder", None, "MappedFolder");
        check(mapped.is_ok(), "mapping folder created");
        let mapped = mapped.expect("mapped folder");
        let fake_real = 0x7FF6_0000_1000usize;
        check(
            bridge.bind_real_address(&mapped, fake_real).is_ok(),
            "bindRealAddress maps a virtual instance to a real address",
        );
        check(
            bridge.resolve_real(fake_real) == Some(mapped.clone()),
            "resolveReal returns the virtual instance",
        );
        check(
            bridge.resolve_virtual(&mapped) == fake_real,
            "resolveVirtual returns the bound real address",
        );
        let duplicate = bridge
            .create_instance("Folder", None, "DuplicateFolder")
            .expect("duplicate folder created");
        check(
            bridge.bind_real_address(&duplicate, fake_real).is_err(),
            "duplicate real address mapping is rejected",
        );
        bridge.destroy_instance(&mapped).expect("destroy mapped");
        check(
            bridge.resolve_real(fake_real).is_none(),
            "destroying a mapped instance clears resolveReal",
        );
        bridge
            .destroy_instance(&duplicate)
            .expect("destroy duplicate");

        bridge.detach();
        check(
            bridge.is_standalone() && !bridge.is_attached() && bridge.module_base() == 0,
            "detach leaves standalone mode",
        );
    }

    // ---- optional Windows process attachment failure path --------------------
    {
        let attached = bridge.attach(0, "libroblox.so");
        check(
            attached.is_err()
                && !attached.as_ref().unwrap_err().to_string().is_empty()
                && !bridge.is_attached(),
            "attach(0) fails cleanly as a value",
        );
        let mirror = bridge.mirror_real_instance(0x1000, "Instance");
        check(
            mirror.is_err()
                && mirror
                    .as_ref()
                    .unwrap_err()
                    .to_string()
                    .contains("not attached"),
            "mirrorRealInstance fails closed while not attached",
        );
        let mut probe = 0u32;
        let address = std::ptr::addr_of_mut!(probe) as usize;
        let mut buffer = [0u8; 4];
        check(
            !bridge.process().is_attached() && !bridge.process().read(address, &mut buffer),
            "ProcessMemory stays closed in standalone mode",
        );
    }

    // ---- WaitForChild semantics, yield safety, scheduler and input ----------
    let roots_before_waiter_tests = bridge.root_count();
    const WAIT_FOR_CHILD_SCRIPT: &str = r#"local folder = Instance.new("Folder")
folder.Name = "WaitFolder"
folder.Parent = workspace
local ready = Instance.new("Folder")
ready.Name = "Ready"
ready.Parent = folder
_G.WFC_IMMEDIATE = tostring(folder:WaitForChild("Ready") == ready)
_G.WFC_TIMEOUT_NIL = tostring(folder:WaitForChild("Absent", 0.03) == nil)
local results = {}
task.spawn(function()
    results[1] = folder:WaitForChild("Late")
end)
task.delay(0.02, function()
    task.spawn(function() results[3] = folder:WaitForChild("Late") end)
end)
task.delay(0.04, function()
    local late = Instance.new("Folder")
    late.Name = "Late"
    late.Parent = folder
end)
local mainDirect = folder:WaitForChild("Late")
results[2] = mainDirect
task.wait(0.08)
_G.WFC_MULTI = tostring(results[1] == mainDirect and results[3] == mainDirect and mainDirect ~= nil)
local outer = Instance.new("Folder")
outer.Name = "Outer"
outer.Parent = folder
local inner = Instance.new("Folder")
inner.Name = "Inner"
inner.Parent = outer
local grand = Instance.new("Folder")
grand.Name = "Grand"
grand.Parent = inner
_G.WFC_NESTED = tostring(outer:WaitForChild("Inner"):WaitForChild("Grand") == grand)
local deep = Instance.new("Folder")
deep.Name = "Deep"
deep.Parent = inner
_G.WFC_RECURSIVE_IMMEDIATE = tostring(folder:WaitForChild("Deep", true) == deep)
task.delay(0.03, function()
    local holder = Instance.new("Folder")
    holder.Name = "Holder"
    holder.Parent = outer
    local leaf = Instance.new("Folder")
    leaf.Name = "RecursiveLeaf"
    leaf.Parent = holder
end)
local leaf = folder:WaitForChild("RecursiveLeaf", true)
_G.WFC_RECURSIVE_WAIT = tostring(leaf ~= nil and leaf.Name == "RecursiveLeaf")
local renamed = Instance.new("Folder")
renamed.Name = "OldName"
renamed.Parent = folder
task.delay(0.02, function()
    renamed.Name = "RenamedChild"
end)
_G.WFC_RENAME = tostring(folder:WaitForChild("RenamedChild") == renamed)
local badTimeout = pcall(function() return folder:WaitForChild("X", "bad") end)
_G.WFC_BAD_TIMEOUT = tostring(badTimeout)
folder:Destroy()
_G.WFC_CLEAN = tostring(workspace:FindFirstChild("WaitFolder") == nil)
return "WFC_DONE"
"#;
    let wfc_result = bridge.run_script(WAIT_FOR_CHILD_SCRIPT, "=smoke_waitforchild", true);
    check(
        wfc_result.ok && wfc_result.completed,
        "WaitForChild script compiles and completes",
    );
    if !wfc_result.ok {
        eprintln!(
            "  wfc error: {}\n{}",
            wfc_result.error_message, wfc_result.traceback
        );
    }
    check(
        eval_text(&mut bridge, "_G.WFC_IMMEDIATE") == "true",
        "WaitForChild returns an existing child immediately",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_TIMEOUT_NIL") == "true",
        "WaitForChild returns nil after timeout",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_MULTI") == "true",
        "multiple concurrent WaitForChild waiters resume with the same child",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_NESTED") == "true",
        "nested WaitForChild calls resolve across immediate and yielded layers",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_RECURSIVE_IMMEDIATE") == "true",
        "recursive WaitForChild finds an existing descendant immediately",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_RECURSIVE_WAIT") == "true",
        "recursive WaitForChild yields for a descendant and resumes with it",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_RENAME") == "true",
        "WaitForChild resumes when a child is renamed into place",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_BAD_TIMEOUT") == "false",
        "WaitForChild rejects a non-number timeout",
    );
    check(
        eval_text(&mut bridge, "_G.WFC_CLEAN") == "true" && bridge.child_waiter_count() == 0,
        "WaitForChild waiters are removed after resolution and teardown",
    );
    check(
        wfc_result.elapsed_seconds >= 0.1,
        "WaitForChild waits use real scheduler time",
    );

    {
        let invalid_parent = bridge.run_script(
            "local ok = pcall(function() return ('x'):WaitForChild('a') end)\n_G.WFC_INVALID_PARENT = tostring(ok)\nreturn 'ok'",
            "=smoke_wfc_invalid",
            true,
        );
        check(
            invalid_parent.ok && eval_text(&mut bridge, "_G.WFC_INVALID_PARENT") == "false",
            "WaitForChild on a non-Instance parent raises an error",
        );
        let main_wait = bridge.host_mut().eval_string(
            "return workspace:WaitForChild('NeverMain')",
            "=smoke_wfc_main",
            &[],
        );
        check(
            !main_wait.ok && main_wait.error_message.contains("yield"),
            "WaitForChild refuses to yield on a non-yieldable main thread",
        );
    }

    // Warning threshold and timeout lifecycle.
    {
        bridge.set_wait_for_child_warn_time(0.03);
        let warn_folder = bridge.create_instance("Folder", Some(&workspace), "WarnFolder");
        check(warn_folder.is_ok(), "warning WaitForChild folder created");
        let warn_folder = warn_folder.expect("warn folder");
        let pending = bridge.run_script(
            r#"local folder = workspace.WarnFolder
_G.WARN_STARTED = true
local child = folder:WaitForChild("Never")
_G.WARN_GOT = child and child.Name or "nil"
return "WARN_DONE"
"#,
            "=smoke_wfc_warn",
            false,
        );
        check(
            pending.ok && !pending.completed,
            "no-timeout WaitForChild script suspends without completing",
        );
        bridge.pump();
        let warning_count = |bridge: &Bridge| -> usize {
            let needle =
                "Infinite yield possible on 'Game.Workspace.WarnFolder:WaitForChild(\"Never\")'";
            bridge
                .logs()
                .iter()
                .filter(|line| line.contains(needle))
                .count()
        };
        check(
            eval_text(&mut bridge, "_G.WARN_STARTED") == "true" && bridge.child_waiter_count() == 1,
            "WaitForChild waiter is registered while suspended",
        );
        check(
            warning_count(&bridge) == 0,
            "WaitForChild emits no warning before the long-wait threshold",
        );
        std::thread::sleep(std::time::Duration::from_millis(45));
        bridge.pump();
        check(
            warning_count(&bridge) == 1,
            "WaitForChild emits the Roblox-style warning after the threshold",
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        bridge.pump();
        check(
            warning_count(&bridge) == 1,
            "WaitForChild warning is emitted once per waiter",
        );
        let never = bridge
            .create_instance("Folder", Some(&warn_folder), "Never")
            .expect("awaited child");
        check(
            !never.is_destroyed() && bridge.child_waiter_count() == 0,
            "parenting the awaited child removes the waiter before the next pump",
        );
        check(
            bridge.run_until_idle_with(2.0, 1_000_000),
            "scheduler completes the waiting script after the child appears",
        );
        check(
            eval_text(&mut bridge, "_G.WARN_GOT") == "Never",
            "WaitForChild returned the parented child",
        );
        bridge
            .destroy_instance(&warn_folder)
            .expect("destroy warn folder");
    }
    {
        bridge.set_wait_for_child_warn_time(0.02);
        let pending = bridge.run_script(
            r#"local folder = Instance.new("Folder")
folder.Name = "TimeoutFolder"
folder.Parent = workspace
local child = folder:WaitForChild("NoWarn", 0.06)
_G.TIMEOUT_NIL = tostring(child == nil)
folder:Destroy()
return "TIMEOUT_DONE"
"#,
            "=smoke_wfc_timeout",
            false,
        );
        check(
            pending.ok && !pending.completed,
            "timed WaitForChild script suspends initially",
        );
        bridge.pump();
        std::thread::sleep(std::time::Duration::from_millis(35));
        bridge.pump();
        let warned = bridge
            .logs()
            .iter()
            .any(|line| line.contains("TimeoutFolder:WaitForChild"));
        check(
            !warned,
            "timed WaitForChild never emits the infinite-yield warning",
        );
        check(
            bridge.run_until_idle_with(2.0, 1_000_000),
            "timed WaitForChild timeout resumes the script",
        );
        check(
            eval_text(&mut bridge, "_G.TIMEOUT_NIL") == "true",
            "timed WaitForChild returned nil",
        );
        check(
            bridge.child_waiter_count() == 0,
            "timed-out WaitForChild waiter is cleaned up",
        );
    }
    {
        let destroy_folder = bridge
            .create_instance("Folder", Some(&workspace), "DestroyFolder")
            .expect("destroy folder");
        let pending = bridge.run_script(
            r#"local folder = workspace.DestroyFolder
local child = folder:WaitForChild("Gone")
_G.DESTROY_GOT = child == nil and "nil" or "child"
return "DESTROY_DONE"
"#,
            "=smoke_wfc_destroy",
            false,
        );
        check(
            pending.ok && !pending.completed,
            "destroy-waiter script suspends",
        );
        bridge.pump();
        check(
            bridge.child_waiter_count() == 1,
            "destroy-waiter waiter registered",
        );
        let before_destroy = bridge.root_count();
        bridge
            .destroy_instance(&destroy_folder)
            .expect("destroy waiter parent");
        check(
            bridge.child_waiter_count() == 0,
            "destroying the parent removes its WaitForChild waiters",
        );
        check(
            bridge.root_count() <= before_destroy,
            "destroying a parent releases waiter and instance roots",
        );
        check(
            bridge.run_until_idle_with(2.0, 1_000_000),
            "destroying the parent resumes the waiting script with nil",
        );
        check(
            eval_text(&mut bridge, "_G.DESTROY_GOT") == "nil",
            "WaitForChild returns nil after parent destruction",
        );
    }

    // Yield-safe signal callbacks, drawing hooks and deterministic timers.
    {
        let signal_yield = bridge.run_script(
            r#"local folder = Instance.new("Folder")
folder.Name = "YieldSignal"
folder.Parent = workspace
local order = ""
local conn = folder.ChildAdded:Connect(function(child)
    order ..= "start:"
    local elapsed = task.wait(0.02)
    order ..= "done:" .. tostring(elapsed >= 0.01)
end)
local errConn = folder.ChildAdded:Connect(function() error("callback boom") end)
local third = false
local thirdConn = folder.ChildAdded:Connect(function() third = true end)
local child = Instance.new("Folder")
child.Name = "Child"
child.Parent = folder
_G.SIG_YIELD_AFTER = order
_G.SIG_THIRD = tostring(third)
task.wait(0.04)
_G.SIG_YIELD_FINAL = order
_G.SIG_THIRD_FINAL = tostring(third)
conn:Disconnect()
errConn:Disconnect()
thirdConn:Disconnect()
child:Destroy()
folder:Destroy()
return "SIG_YIELD_DONE"
"#,
            "=smoke_signal_yield",
            true,
        );
        check(
            signal_yield.ok && signal_yield.completed,
            "signal yield script completes",
        );
        if !signal_yield.ok {
            eprintln!(
                "  signal yield error: {}\n{}",
                signal_yield.error_message, signal_yield.traceback
            );
        }
        check(
            eval_text(&mut bridge, "_G.SIG_YIELD_AFTER") == "start:",
            "yielding signal callback suspends without blocking the firing thread",
        );
        check(
            eval_text(&mut bridge, "_G.SIG_THIRD") == "true"
                && eval_text(&mut bridge, "_G.SIG_THIRD_FINAL") == "true",
            "later signal callbacks run after an earlier callback yields or errors",
        );
        check(
            eval_text(&mut bridge, "_G.SIG_YIELD_FINAL") == "start:done:true",
            "yielded signal callback resumes and completes its work",
        );
        check(
            logs_contain(&bridge, "callback boom"),
            "signal callback errors are reported",
        );
    }
    {
        let drawing_yield = bridge.run_script(
            r#"local order = ""
local hook = Drawing.addHook("created", function(d, shape)
    order ..= "start:"
    task.wait(0.02)
    order ..= "done:" .. tostring(shape)
end)
local badHook = Drawing.addHook("created", function() error("drawing boom") end)
local line = Drawing.new("Line")
_G.DRAW_YIELD_AFTER = order
_G.DRAW_YIELD_COUNT = tostring(#Drawing.getdrawings())
task.wait(0.04)
_G.DRAW_YIELD_FINAL = order
line:Remove()
Drawing.removeHook(hook)
Drawing.removeHook(badHook)
return "DRAW_YIELD_DONE"
"#,
            "=smoke_drawing_yield",
            true,
        );
        check(
            drawing_yield.ok && drawing_yield.completed,
            "drawing hook yield script completes",
        );
        check(
            eval_text(&mut bridge, "_G.DRAW_YIELD_AFTER") == "start:"
                && eval_text(&mut bridge, "_G.DRAW_YIELD_COUNT") == "1",
            "yielding drawing hook does not block Drawing.new",
        );
        check(
            eval_text(&mut bridge, "_G.DRAW_YIELD_FINAL") == "start:done:Line",
            "yielding drawing hook resumes with its arguments",
        );
        check(
            logs_contain(&bridge, "drawing boom"),
            "drawing hook errors are reported",
        );
        let drawing_clean = {
            let drawing = bridge.drawing();
            drawing.hook_count() == 0 && drawing.active_count() == 0
        };
        check(
            drawing_clean,
            "drawing yield test leaves no hooks or drawings",
        );
    }
    {
        let timer_order = bridge.run_script(
            r#"local order = {}
task.delay(0.01, function() order[#order + 1] = "a" end)
task.delay(0.01, function() order[#order + 1] = "b" end)
task.delay(0.01, function() order[#order + 1] = "c" end)
task.wait(0.03)
_G.DET_TIMER_ORDER = table.concat(order)
return "TIMER_ORDER_DONE"
"#,
            "=smoke_timer_order",
            true,
        );
        check(
            timer_order.ok
                && timer_order.completed
                && eval_text(&mut bridge, "_G.DET_TIMER_ORDER") == "abc",
            "equal-deadline timers resume in deterministic FIFO order",
        );
    }

    // Input state methods.
    {
        bridge.set_key_down("W", true);
        bridge.set_key_down("A", true);
        bridge.set_key_down("A", false);
        bridge.set_mouse_button_pressed(1, true);
        bridge.set_mouse_button_pressed(2, false);
        bridge.set_focused(true);
        let input_result = bridge.run_script(
            r#"local input = game:GetService("UserInputService")
assert(input.ClassName == "UserInputService")
_G.INPUT_W = tostring(input:IsKeyDown(Enum.KeyCode.W))
_G.INPUT_A = tostring(input:IsKeyDown(Enum.KeyCode.A))
_G.INPUT_M1 = tostring(input:IsMouseButtonPressed(Enum.UserInputType.MouseButton1))
_G.INPUT_M2 = tostring(input:IsMouseButtonPressed(Enum.UserInputType.MouseButton2))
_G.INPUT_FOCUS = tostring(input:IsFocused())
local keys = input:GetKeysPressed()
_G.INPUT_KEYS = tostring(#keys == 1 and keys[1].KeyCode.Name == "W" and keys[1].UserInputType.Name == "Keyboard")
return "INPUT_DONE"
"#,
            "=smoke_input",
            true,
        );
        check(
            input_result.ok && input_result.completed,
            "input state script completes",
        );
        if !input_result.ok {
            eprintln!(
                "  input error: {}\n{}",
                input_result.error_message, input_result.traceback
            );
        }
        check(
            eval_text(&mut bridge, "_G.INPUT_W") == "true"
                && eval_text(&mut bridge, "_G.INPUT_A") == "false",
            "IsKeyDown tracks pressed key state and KeyCode enums",
        );
        check(
            eval_text(&mut bridge, "_G.INPUT_M1") == "true"
                && eval_text(&mut bridge, "_G.INPUT_M2") == "false",
            "IsMouseButtonPressed tracks mouse button state",
        );
        check(
            eval_text(&mut bridge, "_G.INPUT_FOCUS") == "true",
            "IsFocused tracks window focus state",
        );
        check(
            eval_text(&mut bridge, "_G.INPUT_KEYS") == "true",
            "GetKeysPressed lists pressed keys with input metadata",
        );
        bridge.clear_keys_pressed();
        bridge.set_mouse_button_pressed(1, false);
        bridge.set_focused(false);
        check(
            bridge.keys_pressed().is_empty()
                && !bridge.is_mouse_button_pressed(1)
                && !bridge.is_focused(),
            "input state clears deterministically",
        );
        let input_service = bridge
            .game()
            .expect("game")
            .children()
            .into_iter()
            .find(|child| child.class_name() == "UserInputService");
        if let Some(input_service) = input_service {
            bridge
                .destroy_instance(&input_service)
                .expect("destroy input service");
        }
    }

    bridge.set_wait_for_child_warn_time(5.0);
    check(
        bridge.child_waiter_count() == 0,
        "no WaitForChild waiters leak after all tests",
    );
    check(
        !bridge.has_pending_work(),
        "scheduler has no pending work after yield tests",
    );
    check(
        eval_text(&mut bridge, "#workspace:GetChildren()") == "0",
        "workspace is clean after waiter and yield tests",
    );
    check(
        bridge.root_count() == roots_before_waiter_tests,
        "waiter and yield tests leave no leaked GC roots",
    );

    let total = CHECKS.with(|checks| checks.get());
    assert_eq!(total, 136, "ported check count");
}
