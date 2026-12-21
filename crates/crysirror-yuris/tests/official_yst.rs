// SPDX-License-Identifier: MPL-2.0
//! The original loose fixture is external and is not redistributed.
use crysirror_core::service::{InputFrame, buttons};
use crysirror_runtime::{AdapterRegistry, Project, Runtime};
use crysirror_yuris::{
    YST_ENGINE_ID, YST_PROJECT_CONFIG, YST_SYSTEM_SOURCE, YstConfig, yst_project_settings,
};
use serde_json::{Value, json};
use std::path::Path;

fn boot(root: &Path, save: &Path) -> Runtime {
    let (canvas, sound) = yst_project_settings(
        &std::fs::read(root.join(YST_PROJECT_CONFIG)).unwrap(),
        &std::fs::read(root.join(YST_SYSTEM_SOURCE)).unwrap(),
    )
    .unwrap()
    .unwrap();
    fn gather(root: &Path, relative: &str, out: &mut Vec<String>) {
        for p in std::fs::read_dir(root.join(relative)).unwrap() {
            let p = p.unwrap();
            let name = format!("{relative}/{}", p.file_name().into_string().unwrap());
            if p.file_type().unwrap().is_dir() {
                gather(root, &name, out);
            } else if p.file_type().unwrap().is_file()
                && name.to_ascii_lowercase().ends_with(".yst")
            {
                out.push(name);
            }
        }
    }
    let mut scripts = vec![];
    gather(root, "script", &mut scripts);
    scripts.sort();
    let p: Project = serde_json::from_value(
        json!({"schema":2,"name":"YU-RIS standalone sample","content_revision":"1",
        "assets":"game","canvas":canvas,"clients":[{"name":"game","game":"yst-original",
        "adapter":YST_ENGINE_ID,"config":YstConfig{scripts,canvas,sound}}]}),
    )
    .unwrap();
    let mut registry = AdapterRegistry::default();
    crysirror_yuris::register(&mut registry).unwrap();
    Runtime::with_asset_root(p, root, save, registry).unwrap()
}
fn state(rt: &Runtime) -> Value {
    rt.inspect()["sessions"][0]["native"].clone()
}
fn tick(rt: &mut Runtime, click: bool) {
    rt.tick(
        17,
        InputFrame {
            buttons_pressed: if click { buttons::ENTER } else { 0 },
            ..Default::default()
        },
    )
    .unwrap();
}

#[test]
#[ignore = "set CRYSIRROR_YST_0276_REFERENCE to the original sample_005 directory"]
fn official_standalone_scale_rotate_and_halt() {
    let root = std::path::PathBuf::from(std::env::var_os("CRYSIRROR_YST_0276_REFERENCE").unwrap());
    let save = tempfile::tempdir().unwrap();
    let mut rt = boot(&root, save.path());
    for _ in 0..500 {
        tick(&mut rt, false);
        if state(&rt)["waiting_for_input"] == true {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(state(&rt)["dialogue"], "拡大縮小のサンプルです。\n");
    tick(&mut rt, false);
    assert_eq!(state(&rt)["dialogue"], "拡大縮小のサンプルです。\n");
    tick(&mut rt, true);
    assert_eq!(
        state(&rt)["dialogue"],
        "Ｓｉｎの値を使ってゆらゆら拡大縮小させてみます。\n"
    );
    tick(&mut rt, true);
    assert_eq!(state(&rt)["loops"], 1);
    assert!(rt.inspect()["engine"].to_string().contains("cg/cg.jpg"));
    for _ in 0..35 {
        tick(&mut rt, false);
    }
    assert_eq!(state(&rt)["loops"], 1);
    let mut observed_rotation = false;
    let mut observed_benchmark = false;
    for _ in 0..2200 {
        let s = state(&rt);
        if s["halted"] == true {
            break;
        }
        let dialogue = s["dialogue"].as_str().unwrap();
        observed_rotation |= dialogue.contains("通常の回転");
        observed_benchmark |= dialogue.contains("ミリ秒");
        tick(&mut rt, s["waiting_for_input"] == true);
    }
    let final_state = state(&rt);
    assert!(observed_rotation && observed_benchmark);
    assert_eq!(final_state["halted"], true, "{final_state}");
    assert_eq!(final_state["dialogue"], "ｍ（＿　＿）ｍ\n");
}

#[test]
#[ignore = "set CRYSIRROR_YST_0276_DRAG_REFERENCE to the original sample_006 directory"]
fn official_standalone_drag_obeys_source_alpha_and_release() {
    let root =
        std::path::PathBuf::from(std::env::var_os("CRYSIRROR_YST_0276_DRAG_REFERENCE").unwrap());
    let save = tempfile::tempdir().unwrap();
    let mut rt = boot(&root, save.path());
    let rect = |r: &Runtime| {
        r.inspect()["engine"]["layers"]["clients"]["1"]
            .as_object()
            .into_iter()
            .flat_map(|layers| layers.values())
            .find(|layer| layer["paint"]["asset"] == "cg/tip.png")
            .map(|layer| layer["rect"].clone())
    };
    let sample = |rt: &mut Runtime, [x, y]: [i32; 2], held: bool, pressed: bool| {
        rt.tick(
            17,
            InputFrame {
                pointer_x: x,
                pointer_y: y,
                buttons_down: if held { buttons::MOUSE_LEFT } else { 0 },
                buttons_pressed: if pressed { buttons::MOUSE_LEFT } else { 0 },
            },
        )
        .unwrap();
    };
    for _ in 0..400 {
        sample(&mut rt, [0, 0], false, false);
        if rect(&rt).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(rect(&rt), Some(json!([0., 0., 240., 180.])));
    // Top-left is transparent in the original image. Moving onto an opaque
    // texel without pressing again must not start the drag.
    sample(&mut rt, [0, 0], true, true);
    for _ in 0..400 {
        sample(&mut rt, [0, 0], true, false);
        if state(&rt)["coverage_pending"] == false {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(state(&rt)["coverage_pending"], false);
    sample(&mut rt, [50, 50], true, false);
    assert_eq!(rect(&rt), Some(json!([0., 0., 240., 180.])));
    sample(&mut rt, [50, 50], false, false);
    sample(&mut rt, [50, 50], true, true);
    sample(&mut rt, [90, 80], true, false);
    assert_eq!(rect(&rt), Some(json!([40., 30., 240., 180.])));
    sample(&mut rt, [90, 80], false, false);
    sample(&mut rt, [100, 100], false, false);
    assert_eq!(rect(&rt), Some(json!([40., 30., 240., 180.])));
}

#[test]
#[ignore = "set CRYSIRROR_YST_0276_BUNDLE to the original 11-demo directory"]
fn official_inline_assignments_advance_two_boot_frontiers() {
    let base = std::path::PathBuf::from(std::env::var_os("CRYSIRROR_YST_0276_BUNDLE").unwrap());
    for (sample, path, op) in [
        ("sample_002", "sub_menubar.yst", "MENU"),
        ("sample_007", "sample.yst", "TASK"),
    ] {
        let save = tempfile::tempdir().unwrap();
        let mut rt = boot(&base.join(sample), save.path());
        let mut failure = None;
        for _ in 0..400 {
            if let Err(err) = rt.tick(17, InputFrame::default()) {
                failure = Some(format!("{err:#}"));
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let error = failure.expect("expected an explicit unsupported command");
        assert!(
            error.contains(&format!("unsupported standalone YST command {op}")),
            "{error}"
        );
        assert!(
            state(&rt)["path"].as_str().unwrap().ends_with(path),
            "{}",
            state(&rt)
        );
    }
}
