// SPDX-License-Identifier: MPL-2.0
//! Pure-Rust Lua 5.3: binary chunk loading and a run-to-completion interpreter
//! whose host functions are dispatched through a caller-supplied `Host`.
#![forbid(unsafe_code)]
pub mod chunk;
pub mod cjson;
pub mod compile;
pub mod interp;
pub mod loader;
pub mod lua51;
pub mod luajit;
pub mod stdlib;
pub mod stdlib_ext;
pub mod value;
pub use interp::{CoStatus, Host, Lua, LuaError, error_value};
pub use value::{Dialect, FuncRef, TableRef, Value};
