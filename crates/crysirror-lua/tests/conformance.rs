// SPDX-License-Identifier: MPL-2.0
//! Differential conformance: each script under `tests/lua` from source and
//! from reference-compiler bytecode must print what LuaJIT 2.1 / Lua 5.1.5
//! printed (see tests/lua/fixtures/README.md).
use crysirror_lua::{Dialect, Host, Lua, Value};
use std::path::Path;

struct Capture(Vec<u8>);
impl Host for Capture {
    fn call(&mut self, _: &mut Lua, id: u32, _: Vec<Value>) -> anyhow::Result<Vec<Value>> {
        anyhow::bail!("no host function {id}")
    }
    fn print(&mut self, text: &[u8]) {
        self.0.extend_from_slice(text);
        self.0.push(b'\n');
    }
}

fn run(bytes: &[u8], chunkname: &str, dialect: Dialect) -> String {
    let mut lua = Lua::with_dialect(dialect);
    let mut out = Capture(Vec::new());
    let f = lua.load_any(bytes, chunkname).unwrap_or_else(|e| panic!("{chunkname}: {e:#}"));
    lua.call(&f, vec![], &mut out).unwrap_or_else(|e| panic!("{chunkname}: {e:#}"));
    String::from_utf8_lossy(&out.0).into_owned()
}

#[test]
fn scripts_match_reference_interpreters_from_source_and_bytecode() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lua");
    let fixtures = dir.join("fixtures");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("lua") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let source = std::fs::read(&path).unwrap();
        let name = format!("@{stem}.lua");
        let jit = std::fs::read_to_string(fixtures.join(format!("{stem}.jit.out"))).unwrap();
        assert_eq!(run(&source, &name, Dialect::LuaJit), jit, "{stem} LuaJIT source");
        for form in ["lj21gc64", "lj21", "lj20"] {
            let bc = std::fs::read(fixtures.join(format!("{stem}.{form}"))).unwrap();
            assert_eq!(run(&bc, &name, Dialect::LuaJit), jit, "{stem} {form}");
            checked += 1;
        }
        if let Ok(reference) = std::fs::read_to_string(fixtures.join(format!("{stem}.51.out"))) {
            assert_eq!(run(&source, &name, Dialect::Lua51), reference, "{stem} Lua 5.1 source");
            let bc = std::fs::read(fixtures.join(format!("{stem}.luac51"))).unwrap();
            assert_eq!(run(&bc, &name, Dialect::Lua51), reference, "{stem} luac 5.1");
            checked += 2;
        }
        checked += 1;
    }
    assert!(checked >= 40, "only {checked} conformance runs");
}
