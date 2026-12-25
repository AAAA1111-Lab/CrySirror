// SPDX-License-Identifier: MPL-2.0
//! Bounded, single-owner Squirrel source sessions with an explicit host callback.
/// Explicit call arguments. Ordinary dictionaries never create host bindings.
pub enum Argument<'a> {
    Data(&'a serde_json::Value),
    Owned(serde_json::Value),
    List(Vec<Argument<'a>>),
    Table(Vec<(String, Argument<'a>)>),
    Closure(u32),
    Host(u32),
}

/// A script chunk, named function, or session-local compiled closure.
pub enum Callable<'a> {
    Source(&'a str),
    Global(&'a str),
    Closure(u32),
}

#[cfg(not(target_arch = "wasm32"))]
mod bytecode;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::Interpreter;

/// The browser toolchain has no C++ runtime for this backend yet. Preserve
/// build compatibility and reject the unavailable native interpreter explicitly.
#[cfg(target_arch = "wasm32")]
pub struct Interpreter;
#[cfg(target_arch = "wasm32")]
impl Interpreter {
    pub fn with_bindings(
        _: impl FnMut(u32, Vec<serde_json::Value>) -> anyhow::Result<Argument<'static>> + 'static,
    ) -> anyhow::Result<Self> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn resolve(&mut self, _: &str) -> anyhow::Result<u32> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn bytecode(&mut self, _: &str, _: bool) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn invoke_bound(
        &mut self,
        _: Callable<'_>,
        _: &[Argument<'_>],
        _: u64,
    ) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn fork_bound(&mut self, _: &str, _: &[Argument<'_>]) -> anyhow::Result<u32> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn new(
        _: impl FnMut(Vec<serde_json::Value>) -> anyhow::Result<serde_json::Value> + 'static,
    ) -> anyhow::Result<Self> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn fork(&mut self, _: &str, _: &[serde_json::Value]) -> anyhow::Result<u32> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn step(
        &mut self,
        _: u32,
        _: &serde_json::Value,
        _: u64,
    ) -> anyhow::Result<(bool, serde_json::Value)> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn cancel(&mut self, _: u32) -> anyhow::Result<()> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn compile(&mut self, _: &str) -> anyhow::Result<u32> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn invoke(
        &mut self,
        _: Callable<'_>,
        _: &[serde_json::Value],
        _: u64,
    ) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn eval(&mut self, _: &str, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn call(&mut self, _: &str, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn callback(&mut self, _: u32, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    #[test]
    fn bindings_and_binary_endianness() {
        let mut vm = Interpreter::with_bindings(|ticket, args| {
            assert_eq!(ticket, 9);
            Ok(Argument::Owned(json!(args[0].as_i64().unwrap() * 2)))
        })
        .unwrap();
        let args = [Argument::Host(9)];
        assert_eq!(
            vm.invoke_bound(Callable::Source("return vargv[0](21);"), &args, 10000)
                .unwrap(),
            json!(42)
        );
        let job = vm.fork_bound("return vargv[0](20);", &args).unwrap();
        assert_eq!(
            vm.step(job, &Value::Null, 10000).unwrap(),
            (false, json!(40))
        );
        let src = r#"local n=2;return function(m=3){return "text"+(n+m);};"#;
        let be = vm.bytecode(src, true).unwrap();
        let le = vm.bytecode(src, false).unwrap();
        assert_eq!(&be[2..6], b"SQIR");
        assert_eq!(&le[2..6], b"RIQS");
        assert!(be.windows(4).any(|w| w == b"text"));
        assert_eq!(be.len(), le.len());
    }
    #[test]
    fn suspended_frames_retain_locals_and_share_the_owner_root() {
        let mut vm = Interpreter::new(|_| Ok(Value::Null)).unwrap();
        vm.eval("x <- 10;", 10000).unwrap();
        let id = vm
            .fork(
                "local a=vargv[0]; local b=suspend(a);return x+a+b;",
                &[json!(2)],
            )
            .unwrap();
        assert_eq!(vm.step(id, &Value::Null, 10000).unwrap(), (true, json!(2)));
        vm.eval("x = 20;", 10000).unwrap();
        assert_eq!(vm.step(id, &json!(3), 10000).unwrap(), (false, json!(25)));
        assert!(vm.step(id, &Value::Null, 10000).is_err());
    }
    #[test]
    fn closures_arguments_and_return_values_are_session_local() {
        let mut vm = Interpreter::new(|_| Ok(Value::Null)).unwrap();
        let id = vm.compile("return vargv[0].x + vargv[1];").unwrap();
        assert!(vm.invoke(Callable::Closure(id), &[], 10000).is_err());
        assert_eq!(
            vm.invoke(Callable::Closure(id), &[json!({"x":42}), json!(3)], 10000)
                .unwrap(),
            json!(45)
        );
        vm.eval("function data(x) {return [x, null, true];}", 10000)
            .unwrap();
        assert_eq!(
            vm.invoke(Callable::Global("data"), &[json!("abc")], 10000)
                .unwrap(),
            json!(["abc", null, true])
        );
    }
}
