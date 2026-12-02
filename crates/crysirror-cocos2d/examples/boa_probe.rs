// Scratch probe: evaluate a script file in a bare Boa context.
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut ctx = boa_engine::Context::default();
    let prelude = std::env::args().nth(2).unwrap_or_default();
    if !prelude.is_empty() {
        println!("prelude: {:?}", ctx.eval(boa_engine::Source::from_bytes(prelude.as_bytes())).map(|_| ()));
    }
    let r = ctx.eval(boa_engine::Source::from_bytes(text.as_bytes()));
    println!("{:?}", r.map(|_| ()).map_err(|e| e.to_string()));
}
