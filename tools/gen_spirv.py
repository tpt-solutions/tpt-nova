#!/usr/bin/env python3
"""Generate `crates/vendor/spirv/src/lib.rs` from the Khronos SPIR-V grammars.

Inputs (checked in, MIT, see crates/vendor/spirv/grammar/LICENSE):
  spirv.core.grammar.json            core instructions and operand enums
  extinst.glsl.std.450.grammar.json  GLSL.std.450 extended instructions

Run:  python tools/gen_spirv.py
Output is deterministic. Do not edit the generated file by hand.
"""

import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
GRAMMAR = os.path.join(ROOT, "crates", "vendor", "spirv", "grammar")
OUT = os.path.join(ROOT, "crates", "vendor", "spirv", "src", "lib.rs")

RUST_KEYWORDS = {"Self", "Type", "Ref"}


def camel_to_screaming(name):
    """`WorkgroupMemory` -> `WORKGROUP_MEMORY`, `Lod` -> `LOD`, `None` -> `NONE`."""
    words = re.findall(r"[A-Z]+(?=[A-Z][a-z]|\b|[0-9])|[A-Z]?[a-z]+|[0-9]+", name)
    return "_".join(w.upper() for w in words) if words else name.upper()


def variant(name):
    """Rust variant name for a grammar enumerant. Leading digits get a `D` prefix."""
    if name[0].isdigit():
        name = "D" + name
    name = name.replace(".", "_")
    if name in RUST_KEYWORDS:
        name = name + "_"
    return name


def khr_aliases(name, enumerants):
    """Associated constants `XKHR` for enumerants promoted from a KHR extension.

    The spirv crate exposes e.g. `Capability::DotProductKHR`. Grammar names of promoted
    enumerants drop the suffix. Aliases are constants, so they work in expressions.
    """
    out = []
    seen = set()
    for e in enumerants:
        ext = e.get("extensions", [])
        if any("KHR" in x for x in ext) and not e["enumerant"].endswith("KHR"):
            alias = variant(e["enumerant"]) + "KHR"
            if alias in seen:
                continue
            seen.add(alias)
            out.append(f"    pub const {alias}: Self = Self::{variant(e['enumerant'])};")
    if not out:
        return ""
    return f"impl {name} {{\n" + "\n".join(out) + "\n}"


def value_enum(name, enumerants):
    seen = set()
    lines = [
        "#[repr(u32)]",
        "#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]",
        f"pub enum {name} {{",
    ]
    for e in enumerants:
        value = int(e["value"], 0) if isinstance(e["value"], str) else int(e["value"])
        if value in seen:
            continue  # aliases share a discriminant; keep the first name
        seen.add(value)
        vname = variant(e["enumerant"])
        if name == "Dim":
            # The spirv crate names these DimCube, Dim1D, and so on.
            vname = "Dim" + e["enumerant"]
        lines.append(f"    {vname} = {value},")
    lines.append("}")
    aliases = khr_aliases(name, enumerants)
    if aliases:
        lines.append(aliases)
    return "\n".join(lines)


def bit_enum(name, enumerants):
    consts = []
    all_bits = 0
    for e in enumerants:
        value = int(e["value"], 0) if isinstance(e["value"], str) else int(e["value"])
        if value == 0:
            const_name = "NONE"
        else:
            all_bits |= value
            const_name = camel_to_screaming(e["enumerant"])
            if const_name[0].isdigit():
                const_name = "D" + const_name
        consts.append(f"    pub const {const_name}: Self = Self(0x{value:x});")
    body = "\n".join(consts)
    return f"""#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct {name}(u32);

impl {name} {{
{body}

    /// No flags set.
    pub const fn empty() -> Self {{
        Self(0)
    }}

    /// The raw bit pattern.
    pub const fn bits(self) -> u32 {{
        self.0
    }}

    /// Keeps only the bits this enum defines.
    pub const fn from_bits_truncate(bits: u32) -> Self {{
        Self(bits & 0x{all_bits:x})
    }}

    /// True when every bit of `other` is set in `self`.
    pub const fn contains(self, other: Self) -> bool {{
        self.0 & other.0 == other.0
    }}

    /// True when no flags are set.
    pub const fn is_empty(self) -> bool {{
        self.0 == 0
    }}

    /// Adds the bits of `other` to `self`.
    pub fn insert(&mut self, other: Self) {{
        self.0 |= other.0;
    }}

    /// Removes the bits of `other` from `self`.
    pub fn remove(&mut self, other: Self) {{
        self.0 &= !other.0;
    }}

    /// Sets (`value` true) or clears (`value` false) the bits of `other`.
    pub fn set(&mut self, other: Self, value: bool) {{
        if value {{
            self.insert(other);
        }} else {{
            self.remove(other);
        }}
    }}
}}

impl core::ops::BitOr for {name} {{
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {{
        Self(self.0 | rhs.0)
    }}
}}

impl core::ops::BitOrAssign for {name} {{
    fn bitor_assign(&mut self, rhs: Self) {{
        self.0 |= rhs.0;
    }}
}}

impl core::ops::BitAnd for {name} {{
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {{
        Self(self.0 & rhs.0)
    }}
}}"""


def opcode_enum(name, instructions, strip_prefix):
    seen = set()
    lines = [
        "#[repr(u32)]",
        "#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]",
        f"pub enum {name} {{",
    ]
    for ins in instructions:
        value = ins["opcode"]
        if value in seen:
            continue
        seen.add(value)
        opname = ins["opname"]
        if strip_prefix and opname.startswith(strip_prefix):
            opname = opname[len(strip_prefix):]
        lines.append(f"    {variant(opname)} = {value},")
    lines.append("}")
    return "\n".join(lines)


def main():
    core = json.load(open(os.path.join(GRAMMAR, "spirv.core.grammar.json"), encoding="utf-8"))
    glsl = json.load(open(os.path.join(GRAMMAR, "extinst.glsl.std.450.grammar.json"), encoding="utf-8"))

    out = []
    out.append("//! SPIR-V constants and enums, generated from the Khronos grammar by")
    out.append("//! `tools/gen_spirv.py`. Do not edit by hand. Grammar: MIT, see `grammar/LICENSE`.")
    out.append("//! Replaces the Apache-2.0 `spirv` crate (see docs/license-replacement-plan.md).")
    out.append("")
    out.append("#![allow(non_camel_case_types, non_upper_case_globals, clippy::upper_case_acronyms)]")
    out.append("")
    out.append("/// A SPIR-V word.")
    out.append("pub type Word = u32;")
    out.append("")
    out.append("/// The first word of every SPIR-V module.")
    out.append("pub const MAGIC_NUMBER: Word = 0x0723_0203;")
    out.append("")
    out.append(opcode_enum("Op", core["instructions"], "Op"))
    out.append("")
    out.append(opcode_enum("GlslStd450Op", glsl["instructions"], ""))
    out.append("")
    for kind in core["operand_kinds"]:
        if kind["category"] == "ValueEnum":
            out.append(value_enum(kind["kind"], kind["enumerants"]))
            out.append("")
        elif kind["category"] == "BitEnum":
            out.append(bit_enum(kind["kind"], kind["enumerants"]))
            out.append("")
    text = "\n".join(out).rstrip() + "\n"
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"wrote {OUT} ({text.count(chr(10))} lines)")


if __name__ == "__main__":
    main()
