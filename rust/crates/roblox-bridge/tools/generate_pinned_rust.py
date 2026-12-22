#!/usr/bin/env python3
"""Generate the Rust pinned mirror from the C++ pinned headers.

The C++ headers under RobloxBridge/detail are generated data mirrors of the
Roblox 2.750.0.2046 dumper output.  This script translates them one-to-one:

  pinned_internal_2750.hpp     -> src/pinned/internal.rs
  pinned_external_2750.hpp  \\
  pinned_offsets_all_2750.hpp -> src/pinned/offsets.rs
  pinned_structs_2750.hpp      -> src/pinned/structs.rs

Every C++ static_assert becomes a Rust const assertion.  Structs are emitted
with the same explicit padding and ``#[repr(C, packed(1))]`` because the C++
headers use ``#pragma pack(push, 1)``; anonymous unions/structs become named
Rust union/struct types and their member offsets are asserted through the
cumulative offset path.

Run from this directory:
    python tools/generate_pinned_rust.py ../../../../RobloxBridge/detail
"""

from __future__ import annotations

import os
import re
import sys

RUST_KEYWORDS = {
    "as", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop",
    "match", "mod", "move", "mut", "pub", "ref", "return", "static",
    "struct", "trait", "true", "type", "unsafe", "use", "where", "while",
    "async", "await", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
    "gen", "self", "super", "Self",
}

# Rust primitives that the generated mirror relies on.
CPP_TO_RUST = {
    "std::byte": "u8",
    "std::uintptr_t": "usize",
    "std::uint8_t": "u8",
    "std::int8_t": "i8",
    "std::uint16_t": "u16",
    "std::int16_t": "i16",
    "std::uint32_t": "u32",
    "std::int32_t": "i32",
    "std::uint64_t": "u64",
    "std::int64_t": "i64",
    "float": "f32",
    "double": "f64",
    "bool": "bool",
    "char": "u8",
}


def raw_ident(name: str) -> str:
    """Escape Rust keywords as raw identifiers (self/Self cannot be escaped)."""
    if name in ("self", "Self", "super", "crate"):
        return name + "_"
    if name in RUST_KEYWORDS:
        return "r#" + name
    return name


def raw_path(path: str) -> str:
    return "::".join(raw_ident(part) for part in path.split("::"))


def strip_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    return text


# ---------------------------------------------------------------------------
# Offset namespaces
# ---------------------------------------------------------------------------

NS_RE = re.compile(r"^\s*namespace\s+([A-Za-z_][\w:]*(?:::[A-Za-z_]\w*)*)\s*\{")
NS_HEAD_RE = re.compile(r"^\s*namespace\s+([A-Za-z_][\w:]*(?:::[A-Za-z_]\w*)*)\s*$")
CONST_RE = re.compile(
    r"^\s*inline\s+constexpr\s+\w+\s+([A-Za-z_]\w*)\s*=\s*([^;]+);")


class OffsetsNode:
    def __init__(self):
        self.children: dict[str, OffsetsNode] = {}
        self.consts: dict[str, str] = {}

    def child(self, name: str) -> "OffsetsNode":
        if name not in self.children:
            self.children[name] = OffsetsNode()
        return self.children[name]


def parse_offsets(path: str, strip_prefix: list[str]) -> OffsetsNode:
    root = OffsetsNode()
    stack = [root]
    pending_namespace: str | None = None
    with open(path, "r", encoding="utf-8") as handle:
        for line in strip_comments(handle.read()).splitlines():
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            if pending_namespace is not None:
                if line.strip() != "{":
                    raise SystemExit(f"{path}: expected '{{' after namespace {pending_namespace}")
                node = stack[-1]
                for segment in pending_namespace.split("::"):
                    node = node.child(segment)
                stack.append(node)
                pending_namespace = None
                continue
            match = NS_RE.match(line)
            if match:
                node = stack[-1]
                for segment in match.group(1).split("::"):
                    node = node.child(segment)
                stack.append(node)
                continue
            match = NS_HEAD_RE.match(line)
            if match:
                pending_namespace = match.group(1)
                continue
            if line.strip() == "}":
                if len(stack) <= 1:
                    raise SystemExit(f"{path}: unbalanced namespace close")
                stack.pop()
                continue
            match = CONST_RE.match(line)
            if match:
                name, value = match.group(1), match.group(2).strip()
                value = re.sub(r"[uUlL]+$", "", value)
                node = stack[-1]
                if name in node.consts and node.consts[name] != value:
                    raise SystemExit(
                        f"{path}: conflicting value for {name}: "
                        f"{node.consts[name]} vs {value}")
                node.consts[name] = value
                continue
            raise SystemExit(f"{path}: unhandled line: {line!r}")
    if len(stack) != 1:
        raise SystemExit(f"{path}: unclosed namespace")
    # The dumped headers wrap everything in their own C++ namespace; the Rust
    # modules are already named after the leaf.
    node = root
    for segment in strip_prefix:
        if segment not in node.children:
            return root
        node = node.children[segment]
    return node


def emit_offsets(node: OffsetsNode, indent: int, out: list[str]) -> None:
    pad = "    " * indent
    for name in sorted(node.consts):
        out.append(f"{pad}pub const {raw_ident(name)}: usize = {node.consts[name]};")
    for name in sorted(node.children):
        out.append(f"{pad}pub mod {raw_ident(name)} {{")
        emit_offsets(node.children[name], indent + 1, out)
        out.append(f"{pad}}}")


def merge_offsets(dst: OffsetsNode, src: OffsetsNode) -> None:
    for name, value in src.consts.items():
        if name in dst.consts and dst.consts[name] != value:
            raise SystemExit(f"conflicting offset {name}: {dst.consts[name]} vs {value}")
        dst.consts[name] = value
    for name, child in src.children.items():
        merge_offsets(dst.child(name), child)


def generate_offsets(detail_dir: str, out_path: str) -> None:
    merged = OffsetsNode()
    for name in ("pinned_external_2750.hpp", "pinned_offsets_all_2750.hpp"):
        merge_offsets(merged, parse_offsets(
            os.path.join(detail_dir, name), ["RobloxBridge", "pinned", "offsets"]))
    out = [
        "// Generated by tools/generate_pinned_rust.py. Do not edit by hand.",
        "// Mirror of pinned_external_2750.hpp + pinned_offsets_all_2750.hpp.",
        "#![allow(non_snake_case, non_upper_case_globals)]",
        "",
    ]
    emit_offsets(merged, 0, out)
    write(out_path, out)


def generate_internal(detail_dir: str, out_path: str) -> None:
    root = parse_offsets(os.path.join(detail_dir, "pinned_internal_2750.hpp"),
                         ["RobloxBridge", "pinned", "internal"])
    out = [
        "// Generated by tools/generate_pinned_rust.py. Do not edit by hand.",
        "// Mirror of pinned_internal_2750.hpp.",
        "#![allow(non_snake_case, non_upper_case_globals)]",
        "",
    ]
    emit_offsets(root, 0, out)
    write(out_path, out)


# ---------------------------------------------------------------------------
# Structs
# ---------------------------------------------------------------------------

TOKEN_RE = re.compile(
    r"\s*(?:(?P<ident>[A-Za-z_]\w*(?:::[A-Za-z_]\w*)*)"
    r"|(?P<number>0[xX][0-9A-Fa-f]+|\d+)"
    r"|(?P<punct>[{}<>,;\[\]*]))")


def tokenize(text: str) -> list[tuple[str, str]]:
    tokens = []
    pos = 0
    while pos < len(text):
        match = TOKEN_RE.match(text, pos)
        if not match:
            if text[pos:].strip() == "":
                break
            raise SystemExit(f"struct tokenizer stuck at: {text[pos:pos + 40]!r}")
        pos = match.end()
        for kind in ("ident", "number", "punct"):
            value = match.group(kind)
            if value is not None:
                tokens.append((kind, value))
                break
    return tokens


class Type:
    def __init__(self, name: str, elem: "Type | None" = None, count: int = 0,
                 pointer: bool = False):
        self.name = name
        self.elem = elem
        self.count = count
        self.pointer = pointer

    def rust(self) -> str:
        if self.pointer:
            # A raw pointer is address-sized; the mirror only needs its layout.
            return "usize"
        if self.name == "std::array":
            assert self.elem is not None
            return f"[{self.elem.rust()}; {self.count}]"
        return CPP_TO_RUST.get(self.name, self.name)


class Field:
    def __init__(self, name: str, ty: Type, array: int | None = None,
                 aggregate: bool = False):
        self.name = name
        self.ty = ty
        self.array = array
        self.aggregate = aggregate

    def rust_type(self) -> str:
        base = self.ty.rust()
        return f"[{base}; {self.array}]" if self.array is not None else base


class StructDef:
    def __init__(self, name: str, kind: str = "struct"):
        self.name = name
        self.kind = kind
        self.members: list[Field] = []
        self.synthetic: list[StructDef] = []


class StructParser:
    def __init__(self, tokens: list[tuple[str, str]]):
        self.tokens = tokens
        self.pos = 0
        self.structs: list[StructDef] = []
        self.classes: list[StructDef] = []
        self.registry_top: dict[str, StructDef] = {}
        self.registry_classes: dict[str, StructDef] = {}

    def peek(self, ahead: int = 0):
        idx = self.pos + ahead
        return self.tokens[idx] if idx < len(self.tokens) else (None, None)

    def take(self, expected: str | None = None):
        token = self.peek()
        if token[0] is None:
            raise SystemExit("unexpected end of structs header")
        if expected is not None and token[1] != expected:
            raise SystemExit(f"expected {expected!r}, got {token[1]!r}")
        self.pos += 1
        return token[1]

    def parse(self) -> None:
        self.parse_scope(self.structs, self.registry_top)

    def parse_scope(self, target: list[StructDef],
                    registry: dict[str, StructDef]) -> None:
        while self.pos < len(self.tokens) and self.peek()[1] != "}":
            if self.peek()[1] == "namespace":
                self.take()
                name = self.take()
                self.take("{")
                if name == "classes":
                    self.parse_scope(self.classes, self.registry_classes)
                else:
                    self.parse_scope(target, registry)
                self.take("}")
                continue
            self.take("struct")
            name = self.take()
            self.take("{")
            struct = StructDef(name)
            struct.members = self.parse_members(struct, registry)
            self.take("}")
            self.take(";")
            target.append(struct)
            registry[name] = struct

    def parse_members(self, owner: StructDef,
                      registry: dict[str, StructDef]) -> list[Field]:
        members: list[Field] = []
        while True:
            if self.peek()[1] == "}":
                return members
            if self.peek()[1] in ("union", "struct") and self.peek(1)[1] == "{":
                agg_kind = self.take()
                self.take("{")
                synthetic = StructDef(
                    f"{owner.name}_{agg_kind}_{len(owner.synthetic)}", agg_kind)
                synthetic.members = self.parse_members(synthetic, registry)
                self.take("}")
                self.take(";")
                owner.synthetic.append(synthetic)
                registry[synthetic.name] = synthetic
                index = sum(1 for m in members if m.aggregate)
                members.append(Field(f"anon_{index}", Type(synthetic.name), aggregate=True))
                continue
            ty = self.parse_type()
            while True:
                name = self.take()
                array = None
                if self.peek()[1] == "[":
                    self.take("[")
                    array = int(self.take(), 0)
                    self.take("]")
                members.append(Field(name, ty, array))
                if self.peek()[1] == ",":
                    self.take(",")
                    continue
                self.take(";")
                break

    def parse_type(self) -> Type:
        name = self.take()
        if name == "std::array":
            self.take("<")
            elem = self.parse_type()
            self.take(",")
            count = int(self.take(), 0)
            self.take(">")
            return Type(name, elem, count)
        pointer = False
        if self.peek()[1] == "*":
            self.take("*")
            pointer = True
        return Type(name, pointer=pointer)


def collect_leaf_paths(members: list[Field], container: str,
                       prefix: list[tuple[str, str]],
                       registry: dict[str, StructDef],
                       out: dict[str, list[tuple[str, str]]]) -> None:
    for member in members:
        if member.aggregate:
            child = registry[member.ty.name]
            collect_leaf_paths(child.members, child.name,
                               prefix + [(container, member.name)], registry, out)
        else:
            if member.name in out:
                raise SystemExit(f"duplicate promoted member {member.name}")
            out[member.name] = prefix + [(container, member.name)]


def offset_expr(path: list[tuple[str, str]], in_classes: bool) -> str:
    prefix = "classes::" if in_classes else ""
    return " + ".join(
        f"std::mem::offset_of!({prefix}{ty}, {raw_ident(field)})" for ty, field in path)


def cpp_type_to_rust(text: str) -> str:
    text = text.strip()
    if text.startswith("std::array<"):
        inner = text[len("std::array<"):-1]
        elem, count = inner.rsplit(",", 1)
        return f"[{cpp_type_to_rust(elem)}; {count.strip()}]"
    return CPP_TO_RUST.get(text, text)


def emit_struct(struct: StructDef, out: list[str]) -> None:
    out.append("#[repr(C, packed(1))]")
    out.append("#[derive(Copy, Clone)]")
    if struct.kind == "union":
        out.append(f"pub union {struct.name} {{")
    else:
        out.append(f"pub struct {struct.name} {{")
    for member in struct.members:
        out.append(f"    pub {raw_ident(member.name)}: {member.rust_type()},")
    out.append("}")
    for synthetic in struct.synthetic:
        emit_struct(synthetic, out)


ASSERT_SIZEOF = re.compile(r"^sizeof\((.+?)\)\s*==\s*(\d+)\s*(?:&&\s*(.*))?$", re.S)
ASSERT_OFFSET = re.compile(r"^offsetof\(([^,]+),\s*(\w+)\)\s*==\s*(.+)$", re.S)


def generate_structs(detail_dir: str, out_path: str) -> None:
    with open(os.path.join(detail_dir, "pinned_structs_2750.hpp"), "r", encoding="utf-8") as handle:
        text = handle.read()
    text = strip_comments(text)
    text = "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("#"))
    classes_pos = text.find("namespace classes")
    asserts = [(m.start() > classes_pos, m.group(1))
               for m in re.finditer(r"static_assert\((.*?)\);", text, flags=re.S)]
    text = re.sub(r"static_assert\(.*?\);", "", text, flags=re.S)
    parser = StructParser(tokenize(text))
    parser.parse()

    out = [
        "// Generated by tools/generate_pinned_rust.py. Do not edit by hand.",
        "// Mirror of pinned_structs_2750.hpp.",
        "#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, dead_code)]",
        "",
        "use super::offsets;",
        "",
    ]
    for struct in parser.structs:
        emit_struct(struct, out)
        out.append("")
    out.append("pub mod classes {")
    out.append("    use super::*;")
    for struct in parser.classes:
        emit_struct(struct, out)
        out.append("")
    out.append("}")

    class_registry = dict(parser.registry_top)
    class_registry.update(parser.registry_classes)

    def collect(struct: StructDef, registry: dict[str, StructDef]) -> dict[str, list[tuple[str, str]]]:
        table: dict[str, list[tuple[str, str]]] = {}
        collect_leaf_paths(struct.members, struct.name, [], registry, table)
        return table

    paths_top = {s.name: collect(s, parser.registry_top) for s in parser.structs}
    paths_classes = {s.name: collect(s, class_registry) for s in parser.classes}

    for in_classes, assertion in asserts:
        assertion = " ".join(assertion.split())
        paths = paths_classes if in_classes else paths_top
        match = ASSERT_SIZEOF.match(assertion)
        if match:
            ty, size, rest = match.group(1), match.group(2), match.group(3)
            expr = f"std::mem::size_of::<{cpp_type_to_rust(ty)}>() == {size}"
            if rest:
                expr = f"({expr}) && ({translate_offset_assert(rest, paths, in_classes)})"
            out.append(f"const _: () = assert!({expr});")
            continue
        match = ASSERT_OFFSET.match(assertion)
        if match:
            out.append(
                f"const _: () = assert!({translate_offset_assert(assertion, paths, in_classes)});")
            continue
        raise SystemExit(f"unhandled static_assert: {assertion!r}")
    write(out_path, out)


def translate_offset_assert(text: str, paths: dict[str, dict[str, list[tuple[str, str]]]],
                            in_classes: bool = False) -> str:
    match = ASSERT_OFFSET.match(text.strip())
    if not match:
        raise SystemExit(f"unhandled offsetof expression: {text!r}")
    ty, field, rhs = match.group(1).strip(), match.group(2), match.group(3).strip()
    if ty not in paths or field not in paths[ty]:
        raise SystemExit(f"unknown struct member in assert: {ty}.{field}")
    lhs = offset_expr(paths[ty][field], in_classes)
    if rhs.startswith("offsets::"):
        rhs_rust = "offsets::" + raw_path(rhs[len("offsets::"):])
    elif rhs.startswith("internal::"):
        rhs_rust = "internal::" + raw_path(rhs[len("internal::"):])
    else:
        rhs_rust = rhs
    return f"({lhs}) == {rhs_rust}"


def write(path: str, lines: list[str]) -> None:
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def main() -> None:
    if len(sys.argv) > 1:
        detail_dir = sys.argv[1]
    else:
        detail_dir = os.path.join(
            os.path.dirname(__file__), "..", "..", "..", "..", "RobloxBridge", "detail")
        if not os.path.isdir(detail_dir):
            raise SystemExit(
                "the C++ RobloxBridge tree is retired; pass the archived detail directory")
    out_dir = os.path.join(os.path.dirname(__file__), "..", "src", "pinned")
    generate_internal(detail_dir, os.path.join(out_dir, "internal.rs"))
    generate_offsets(detail_dir, os.path.join(out_dir, "offsets.rs"))
    generate_structs(detail_dir, os.path.join(out_dir, "structs.rs"))


if __name__ == "__main__":
    main()
