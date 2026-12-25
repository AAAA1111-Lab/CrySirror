// SPDX-License-Identifier: MPL-2.0
use crate::*;
use std::sync::{Arc, Mutex};

struct NoFiles;
impl Files for NoFiles {
    fn read(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        (path == "a/b.txt").then(|| Arc::new(b"text".to_vec()))
    }
    fn stat(&self, _: &str) -> Option<Stat> {
        None
    }
}

fn machine(jit: bool, code: &[u8]) -> (Machine, u64) {
    let mut m = Machine::new(Box::new(NoFiles), jit).unwrap();
    let at = 0x1_8000_0000;
    m.map(at, 0x1000).unwrap();
    m.write(at, code).unwrap();
    m.executable(at, 0x1000).unwrap();
    m.start().unwrap();
    (m, at)
}

#[test]
fn guest_code_returns_the_same_result_with_and_without_the_jit() {
    // xor eax,eax; L: add rax,rcx; dec rcx; jnz L; ret
    let code = [
        0x31, 0xc0, 0x48, 0x01, 0xc8, 0x48, 0xff, 0xc9, 0x75, 0xf8, 0xc3,
    ];
    for jit in [false, true] {
        let (mut m, at) = machine(jit, &code);
        assert_eq!(m.call(at, &[100_000]).unwrap(), 5_000_050_000);
    }
}

#[test]
fn provided_imports_receive_arguments_and_may_call_back() {
    // sub rsp,0x28; call [rip+7]; add rsp,0x28; ret
    let mut code = vec![
        0x48, 0x83, 0xec, 0x28, 0xff, 0x15, 0x06, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0xcc,
    ];
    code.extend([0; 8]);
    code.extend([0x48, 0x8d, 0x04, 0x11, 0xc3]); // lea rax,[rcx+rdx]; ret
    let (mut m, at) = machine(false, &code);
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let stub = m.provide(
        "Test::Import",
        Arc::new(move |m| {
            let args = [m.arg(0)?, m.arg(1)?, m.arg(2)?, m.arg(3)?, m.arg(4)?];
            log.lock().unwrap().push(args);
            Ok(Out::Ret(m.call(at + 24, &[args[0], args[1]])? * 2))
        }),
    );
    m.w64(at + 16, stub).unwrap();
    // The guest's own stack slot, not the outer caller's, holds argument 4.
    assert_eq!(m.call(at, &[3, 4, 5, 6]).unwrap(), 14);
    assert_eq!(seen.lock().unwrap()[0][..4], [3, 4, 5, 6]);
}

#[test]
fn unknown_imports_stop_with_their_name() {
    let (mut m, _) = machine(false, &[0xc3]);
    let stub = m.stub("NoSuchFunction");
    let error = m.call(stub, &[]).unwrap_err().to_string();
    assert!(
        error.contains("NoSuchFunction") && error.contains("not implemented"),
        "{error}"
    );
}

#[test]
fn waiting_threads_let_the_signalling_thread_run() {
    // Worker: sub rsp,0x28; call [rip+..]=SetEvent; add rsp,0x28; ret
    let mut code = vec![
        0x48, 0x83, 0xec, 0x28, 0xff, 0x15, 0x06, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0xcc,
    ];
    code.extend([0; 8]);
    let (mut m, at) = machine(false, &code);
    let set = m.stub("SetEvent");
    m.w64(at + 16, set).unwrap();
    let event = m.handle(Object::Event {
        manual: false,
        set: false,
    });
    m.spawn(at, event, 1 << 20, false).unwrap();
    let wait = m.stub("WaitForSingleObjectEx");
    assert_eq!(m.call(wait, &[event, 0xffff_ffff]).unwrap(), 0);
    assert_eq!(m.call(wait, &[event, 0]).unwrap(), 0x102);
}

#[test]
fn files_stay_inside_the_game_directory() {
    let (mut m, _) = machine(false, &[0xc3]);
    let open = m.stub("CreateFileW");
    for (path, found) in [
        ("C:\\game\\a\\b.txt", true),
        ("a/x/../b.txt", true),
        ("..\\a\\b.txt", false),
        ("C:\\Windows\\a\\b.txt", false),
    ] {
        let p = m.new_wstr(path).unwrap();
        let handle = m.call(open, &[p, 0x8000_0000, 0, 0, 3, 0, 0]).unwrap();
        assert_eq!(handle != u64::MAX, found, "{path}");
    }
}

#[test]
fn truncated_images_are_errors() {
    let (mut m, _) = machine(false, &[0xc3]);
    assert!(m.load(b"MZ", "short.dll").is_err());
    let mut image = vec![0; 0x80];
    image[0x3c] = 0x70;
    assert!(m.load(&image, "short.dll").is_err());
}
