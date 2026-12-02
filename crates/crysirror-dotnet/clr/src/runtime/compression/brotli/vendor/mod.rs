//! Private RFC 7932 decoder core. See ../UPSTREAM.json for exact provenance.
#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports, unused_parens, unused_mut, unexpected_cfgs)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
pub(super) mod alloc;
#[macro_use] mod memory;
#[macro_use] mod bit_reader;
mod dictionary;
mod huffman;
mod state;
mod prefix;
mod context;
mod shared_dictionary;
mod transform;
mod decode;
pub(super) use decode::{BrotliDecompressStream, BrotliResult};
pub(super) use huffman::HuffmanCode;
pub(super) use state::BrotliState;
