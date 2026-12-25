// SPDX-License-Identifier: MPL-2.0
//! Linked call sites, field positions, element and address instructions must
//! keep the semantics of the generic interpreter. The programs exercise each
//! kind of site with changing receivers, failures and storage types; Mono
//! with double-precision Single arithmetic is the reference.
use std::{fs, path::PathBuf, process::Command};

#[test]
#[ignore = "child process of the comparisons"]
fn game_domain_child() {
    let Some(program) = std::env::var_os("CRYSIRROR_TEST_PROGRAM") else { return };
    // Game domains start guest threads only under finite budgets.
    let mut config = unity_clr::runtime::RuntimeConfig::default();
    config.max_steps = Some(1 << 32);
    let mut vm = unity_clr::Runtime::with_game_config(config);
    let mut limits = vm.resource_limits().clone();
    limits.max_guest_threads = Some(64);
    vm.set_resource_limits(limits).unwrap();
    let assembly = vm.load_file(PathBuf::from(program)).unwrap();
    vm.invoke_static(assembly, &std::env::var("CRYSIRROR_TEST_ENTRY").unwrap(), "Main", &[]).unwrap();
    assert_eq!(vm.output(), std::env::var("CRYSIRROR_TEST_EXPECTED").unwrap());
}

/// Native compilers are chosen explicitly, never by default.
#[test]
fn interpreter_is_the_default() {
    if std::env::var_os("CRYSIRROR_CLR_LLVM_CACHE").is_none() {
        assert!(unity_clr::Runtime::with_game_config(Default::default()).llvm_stats().is_none());
    }
}

fn run(name: &str, entry: &str, source: &str) {
    let dir: PathBuf = std::env::temp_dir().join(format!("crysirror-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Program.cs"), source).unwrap();
    let compiled = Command::new("mcs").current_dir(&dir).args(["-optimize+", "-unsafe", "Program.cs"]).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let reference = Command::new("mono").current_dir(&dir).args(["-O=-float32", "Program.exe"]).output().unwrap();
    assert!(reference.status.success(), "{}", String::from_utf8_lossy(&reference.stderr));
    for stress in ["0", "1"] {
        let output = Command::new(env!("CARGO_BIN_EXE_crysirror-clr"))
            .current_dir(&dir)
            .args(["run", "Program.exe", "--no-probe"])
            .env("UNITY_CLR_GC_STRESS", stress)
            .output()
            .unwrap();
        assert!(output.status.success(), "stress {stress}: {}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&reference.stdout), "{name}, stress {stress}");
    }
    // Native compilation applies to game domains only.
    for native in ["0", "1"] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "game_domain_child", "--ignored", "--nocapture"])
            .env("CRYSIRROR_TEST_PROGRAM", dir.join("Program.exe"))
            .env("CRYSIRROR_TEST_EXPECTED", String::from_utf8_lossy(&reference.stdout).as_ref())
            .env("CRYSIRROR_TEST_ENTRY", entry)
            .env("CRYSIRROR_CLR_BASELINE", native)
            .env("CRYSIRROR_CLR_LLVM_CACHE", "0")
            .env("CRYSIRROR_CLR_LLVM_REPORT", "1")
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{name}, native {native}: {log}");
        let supported = cfg!(all(
            any(target_arch = "aarch64", target_arch = "x86_64"),
            any(target_os = "macos", target_os = "windows", target_os = "linux")
        ));
        assert_eq!(log.contains("CLR baseline executed_methods="), native == "1" && supported, "{log}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires mcs and mono"]
fn linked_sites_match_mono() {
    run("inline-caches", "InlineCaches", include_str!("harness/InlineCaches.cs"));
}

#[test]
#[ignore = "requires mcs and mono"]
fn indirect_access_matches_mono() {
    run("indirect-access", "Extra", include_str!("harness/IndirectAccess.cs"));
}

/// A pointer to one struct read and written as another of the same shape.
#[test]
#[ignore = "requires mcs and mono"]
fn struct_pointers_viewed_as_another_struct() {
    run("struct-views", "Program", r#"
using System;
struct Pair { public int A; public float B; }
struct Mirror { public int X; public float Y; }
struct Wide { public long Whole; }
struct Outer { public int Head; public Pair Inner; }
unsafe static class Program {
    static float Read(Pair p) { return ((Mirror*)&p)->Y + ((Mirror*)&p)->X; }
    static void Main() {
        Pair p; p.A = 7; p.B = 1.5f;
        Console.WriteLine(Read(p) == 8.5f);
        ((Mirror*)&p)->X = 40;
        Console.WriteLine(p.A);
        Outer o = new Outer(); o.Inner.A = 3; o.Inner.B = 0.25f;
        Console.WriteLine(((Mirror*)&o.Inner)->X);
        ((Mirror*)&o.Inner)->Y = 2f;
        Console.WriteLine(o.Inner.B == 2f);
        Pair[] many = new Pair[3];
        for (int i = 0; i < 3; i++) fixed (Pair* at = &many[i]) { ((Mirror*)at)->X = i * 5; }
        Console.WriteLine(many[0].A + many[1].A + many[2].A);
        Pair bits; bits.A = 1; bits.B = 0f;
        Console.WriteLine(((Wide*)&bits)->Whole);
        long raw = 0x0000000200000009L;
        Console.WriteLine(((Mirror*)&raw)->X);
    }
}
"#);
}
