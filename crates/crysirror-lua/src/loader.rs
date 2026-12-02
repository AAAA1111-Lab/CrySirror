// SPDX-License-Identifier: MPL-2.0
//! Chunk format detection: Lua 5.3 and 5.1 binary chunks, LuaJIT 2.0/2.1
//! bytecode dumps and source text all become interpreter prototypes.
use crate::chunk::Proto;
use crate::value::Dialect;
use anyhow::Result;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Lua51,
    Lua53,
    LuaJit,
    Source,
}

pub fn detect(bytes: &[u8]) -> Format {
    if bytes.starts_with(b"\x1bLua") {
        return match bytes.get(4) {
            Some(0x51) => Format::Lua51,
            _ => Format::Lua53,
        };
    }
    if bytes.starts_with(b"\x1bLJ") {
        return Format::LuaJit;
    }
    Format::Source
}

/// Load any supported chunk; source compiles in `dialect`.
pub fn load_any(bytes: &[u8], chunkname: &str, dialect: Dialect) -> Result<Arc<Proto>> {
    match detect(bytes) {
        Format::Lua53 => crate::chunk::load(bytes),
        Format::Lua51 => crate::lua51::load(bytes),
        Format::LuaJit => crate::luajit::load(bytes, chunkname),
        Format::Source => crate::compile::compile(bytes, chunkname, dialect),
    }
}
