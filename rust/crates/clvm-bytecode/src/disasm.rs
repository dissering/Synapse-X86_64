//! Bytecode disassembler, mirroring `BytecodeCompiler::disassemble`.

use clvm_core::{opcode_name, GCProto, GcRef};

fn write_proto<'a, F>(out: &mut String, proto: &GCProto, recursive: bool, resolve: &F)
where
    F: Fn(GcRef) -> Option<&'a GCProto>,
{
    let name = if proto.debug_name.is_empty() {
        "[anon]"
    } else {
        proto.debug_name.as_str()
    };
    out.push_str(&format!(
        "=== Proto {} (line {}, params={}, vararg={}, maxStack={}, upvals={}, consts={}) ===\n",
        name,
        proto.line_defined,
        proto.num_params,
        if proto.is_vararg { "true" } else { "false" },
        proto.max_stack_size,
        proto.upvals.len(),
        proto.k.len()
    ));
    for (pc, ins) in proto.code.iter().enumerate() {
        out.push_str(&format!(
            "{pc:>4} [L{line:>3}] {op:<13} A={a:>3} B={b:>4} C={c:>4}\n",
            line = ins.line,
            op = opcode_name(ins.op),
            a = ins.a,
            b = ins.b,
            c = ins.c
        ));
    }
    if recursive {
        for child in &proto.protos {
            out.push('\n');
            if let Some(child_proto) = resolve(*child) {
                write_proto(out, child_proto, true, resolve);
            }
        }
    }
}

/// Disassemble a prototype, optionally recursing into children.
///
/// `resolve` maps child handles to prototypes; the VM passes a closure over
/// its heap, and a standalone caller can pass `|_| None`.
pub fn disassemble<'a>(
    proto: &GCProto,
    recursive: bool,
    resolve: impl Fn(GcRef) -> Option<&'a GCProto>,
) -> String {
    let mut out = String::new();
    write_proto(&mut out, proto, recursive, &resolve);
    out
}
