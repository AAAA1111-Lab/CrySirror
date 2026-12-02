// SPDX-License-Identifier: MPL-2.0
//! `luarun [--51|--jit|--53] file...`: run source or any supported binary
//! chunk with `print` on stdout (differential testing against reference
//! interpreters).
use crysirror_lua::{Dialect, Host, Lua, Value};
use std::io::Write;

struct Stdout;
impl Host for Stdout {
    fn call(&mut self, _: &mut Lua, id: u32, _: Vec<Value>) -> anyhow::Result<Vec<Value>> {
        anyhow::bail!("no host function {id}")
    }
    fn print(&mut self, text: &[u8]) {
        let mut out = std::io::stdout();
        let _ = out.write_all(text);
        let _ = out.write_all(b"\n");
    }
}

fn main() {
    let mut dialect = Dialect::Lua53;
    let mut files = Vec::new();
    let mut check = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--51" => dialect = Dialect::Lua51,
            "--jit" => dialect = Dialect::LuaJit,
            "--53" => dialect = Dialect::Lua53,
            // Load (compile/translate) only, one line per failure.
            "-p" => check = true,
            _ => files.push(a),
        }
    }
    for file in files {
        let bytes = std::fs::read(&file).expect("read");
        let mut lua = Lua::with_dialect(dialect);
        let name = format!("@{file}");
        if check {
            if let Err(e) = lua.load_any(&bytes, &name) {
                println!("FAIL {file}: {e:#}");
            }
            continue;
        }
        let result = lua.load_any(&bytes, &name).and_then(|f| lua.call(&f, vec![], &mut Stdout));
        if let Err(e) = result {
            println!("ERROR: {e:#}");
            std::process::exit(1);
        }
    }
}
