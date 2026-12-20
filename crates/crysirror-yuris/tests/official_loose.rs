// SPDX-License-Identifier: MPL-2.0
//! Opt-in verification against an external copy of the stock loose project.
use crysirror_core::{
    service::{HostServices, InputFrame, buttons},
    state::ClientId,
};
use crysirror_runtime::{AdapterRegistry, Project, Runtime};
use crysirror_yuris::{CANVAS, Config, ENGINE_ID};
use serde_json::{Value, json};
use std::path::Path;

fn boot(root: &Path, save: &Path) -> Runtime {
    let paths = std::fs::read_dir(root.join("data/script/UserScript")).unwrap();
    let mut scripts: Vec<String> = paths
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|s| s.to_ascii_lowercase().ends_with(".txt"))
        .map(|s| format!("data/script/UserScript/{s}"))
        .collect();
    scripts.sort();
    let p: Project = serde_json::from_value(
        json!({"schema":2,"name":"ERIS stable sample","content_revision":"1",
        "assets":"game","canvas":CANVAS,
        "clients":[{"name":"game","game":"eris-stable-sample","adapter":ENGINE_ID,
            "config":Config{root:"data".into(),scripts,font:"default".into()}}]}),
    )
    .unwrap();
    let mut registry = AdapterRegistry::default();
    crysirror_yuris::register(&mut registry).unwrap();
    Runtime::with_asset_root(p, root, save, registry).unwrap()
}
fn state(rt: &Runtime) -> Value {
    rt.inspect()["sessions"][0]["native"].clone()
}
fn until(rt: &mut Runtime, check: impl Fn(&Value) -> bool) {
    for _ in 0..800 {
        let s = state(rt);
        if check(&s) {
            return;
        }
        rt.tick(16, InputFrame::default()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("ERIS route did not arrive: {}", state(rt));
}
fn press(rt: &mut Runtime, bit: u64) {
    rt.tick(
        16,
        InputFrame {
            buttons_pressed: bit,
            ..Default::default()
        },
    )
    .unwrap();
}
fn choice_len(v: &Value, n: usize) -> bool {
    v["wait"]["Choice"].as_array().is_some_and(|c| c.len() == n)
}

#[test]
#[ignore = "set CRYSIRROR_YURIS_REFERENCE to the unpacked vendor β4.7 system directory"]
fn official_stable_sample_title_choice_and_restart() {
    let root = std::path::PathBuf::from(std::env::var_os("CRYSIRROR_YURIS_REFERENCE").unwrap());
    if let Some(dir) = std::env::var_os("CRYSIRROR_YURIS_RESTORE_STATE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        let state_expected: Value =
            serde_json::from_slice(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap();
        let mut restored = boot(&root, &dir);
        restored
            .restore(&std::fs::read(dir.join("quick.save")).unwrap())
            .unwrap();
        assert_eq!(state(&restored), state_expected);
        assert!(
            restored.inspect()["engine"]
                .to_string()
                .contains("ＢＧＭを再生しました。")
        );
        press(&mut restored, buttons::ENTER);
        until(&mut restored, |s| s["wait"] == "Text");
        assert_eq!(state(&restored)["dialogue"], "単発ＳＥを再生しました。");
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let mut rt = boot(&root, data.path());
    until(&mut rt, |s| s["wait"]["Title"] == 4001);
    assert!(
        rt.inspect()["engine"]
            .to_string()
            .contains("cgsys/title/back.png")
    );
    press(&mut rt, buttons::DOWN);
    press(&mut rt, buttons::ENTER);
    until(&mut rt, |s| s["wait"] == "Text");
    assert_eq!(state(&rt)["dialogue"], "エピローグ。");
    press(&mut rt, buttons::ENTER);
    until(&mut rt, |s| s["wait"]["Title"] == 4001);
    press(&mut rt, buttons::ENTER);
    until(&mut rt, |s| choice_len(s, 4));
    press(&mut rt, buttons::ENTER);
    until(&mut rt, |s| choice_len(s, 7));
    for _ in 0..5 {
        press(&mut rt, buttons::DOWN);
    }
    assert_eq!(state(&rt)["selected"], 5);
    press(&mut rt, buttons::ENTER);
    until(&mut rt, |s| choice_len(s, 2));
    press(&mut rt, buttons::ENTER);
    until(&mut rt, |s| s["wait"] == "Text");
    let initial = state(&rt);
    assert_eq!(initial["scenario"], "SAMPLE_BASIC");
    assert_eq!(initial["dialogue"], "ＢＧＭを再生しました。");
    assert!(rt.host.audio_playing(ClientId(1), 20).unwrap());
    assert!(
        rt.inspect()["engine"]
            .to_string()
            .contains("ＢＧＭを再生しました。")
    );
    let file = data.path().join("quick.save");
    std::fs::write(&file, rt.snapshot().unwrap()).unwrap();
    std::fs::write(
        data.path().join("expected.json"),
        serde_json::to_vec(&initial).unwrap(),
    )
    .unwrap();
    drop(rt);

    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "official_stable_sample_title_choice_and_restart",
            "--ignored",
            "--nocapture",
        ])
        .env("CRYSIRROR_YURIS_RESTORE_STATE_DIR", data.path())
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "fresh-process ERIS restore failed: {}
{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
}
