// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore = "Generate a synthetic player with tools/lifecycle_smoke/quit_fixture.py; set UNITY_QUIT_FIXTURE"]
fn native_guest_quit_broadcasts_before_halt() -> Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_QUIT_FIXTURE").context("UNITY_QUIT_FIXTURE")?);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.join("fixture-manifest.json"))?)?;
    let version = manifest["version"].as_str().context("fixture version")?;
    let state = fixture.join("quit-adapter-state");
    fs::create_dir(&state).context("fresh fixture state required")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-quit", "content_revision":"1", "assets":"game",
        "canvas":[320,180],
        "clients":[{"name":"game","adapter":"unity","game":"quit-fixture",
                    "config":{"data_dir":"CrySirrorLifecycleSmoke_Data","backend":"mono"}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut runtime =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    let until = Instant::now() + Duration::from_secs(15);
    while runtime.poll_vm_preparations()? {
        ensure!(Instant::now() < until, "quit fixture boot timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
    for _ in 0..32 {
        runtime.tick_control(16, InputFrame::default())?;
        if runtime.vm_sessions_halted() {
            break;
        }
    }
    let logs = runtime.host.log_snapshot(ClientId(1))?;
    let trace: Vec<_> = logs
        .records
        .iter()
        .flat_map(|r| r.message.lines())
        .collect();
    let markers: Vec<_> = trace
        .iter()
        .filter_map(|s| s.strip_prefix("CRYSQUIT:"))
        .collect();
    ensure!(
        runtime.vm_sessions_halted(),
        "expected a real Halted result; logs {trace:#?}"
    );
    let position = |name: &str| -> Result<usize> {
        let mut found = markers.iter().enumerate().filter(|(_, m)| **m == name);
        let (i, _) = found
            .next()
            .with_context(|| format!("missing {name}: {trace:#?}"))?;
        ensure!(found.next().is_none(), "duplicate {name}: {trace:#?}");
        Ok(i)
    };
    let order = |a: &str, b: &str| -> Result<()> {
        ensure!(
            position(a)? < position(b)?,
            "wrong order {a}, {b}: {trace:#?}"
        );
        Ok(())
    };
    let modern = matches!(version, "2018.2.21f1" | "2019.4.9f1");
    let terminal = if modern { "quitting" } else { "second.disable" };
    order("first.unloaded.normally", "first.reloaded.disabled")?;
    order("first.reloaded.disabled", "request.1.returned")?;
    for scene in ["first", "second"] {
        let first = format!("{scene}.quit.1");
        let second = format!("{scene}.quit.2");
        order("request.1.returned", &first)?;
        order(&first, "continued.after.veto")?;
        order("continued.after.veto", "request.2.returned")?;
        order("request.2.returned", &second)?;
        order(&second, terminal)?;
    }
    if modern {
        for scene in ["first", "second"] {
            order(&format!("{scene}.quit.1"), "wants.veto")?;
            order(&format!("{scene}.quit.2"), "wants.allow")?;
        }
        order("wants.veto", "continued.after.veto")?;
        order("wants.allow", "quitting")?;
        order("quitting", "second.disable")?;
        order("quitting", "first.destroy")?;
    } else {
        order("second.quit.1", "legacy.cancel")?;
        order("legacy.cancel", "continued.after.veto")?;
    }
    order("second.disable", "second.destroy")?;
    position("first.destroy")?;
    ensure!(
        !markers.iter().any(|m| m.starts_with("FAIL.")),
        "{trace:#?}"
    );
    ensure!(
        markers.len() == if modern { 15 } else { 13 },
        "unexpected markers: {trace:#?}"
    );
    ensure!(
        trace
            .iter()
            .filter(|entry| entry.contains("expected quit callback exception"))
            .count()
            == 1,
        "{trace:#?}"
    );
    let state = runtime.inspect();
    let native = &state["sessions"][0]["native"];
    ensure!(
        native["requested_exit_code"] == if version.starts_with("2019.") { 7 } else { 0 },
        "{native}"
    );
    let frame = native["frame"].as_i64().context("halted player frame")?;
    ensure!((1..32).contains(&frame), "expected early player halt");
    // Runtime must neither tick a halted vm nor replay its messages.
    for _ in 0..3 {
        runtime.tick_control(16, InputFrame::default())?;
    }
    ensure!(runtime.inspect()["sessions"][0]["native"] == *native);
    ensure!(runtime.host.log_snapshot(ClientId(1))?.records.len() == logs.records.len());
    println!(
        "{version}: stopped at frame {frame}, guest requested {}; {}",
        native["requested_exit_code"],
        markers.join(" → ")
    );
    Ok(())
}

/// Exercise the actual standalone bootstrap and bounded control ticks, not
/// a pre-created Engine. Scratch output is separate from oracle inputs.
fn early17_run(
    root: &std::path::Path,
    state: &std::path::Path,
    prefix: &str,
) -> Result<(Vec<String>, bool)> {
    fs::create_dir(state).context("a fresh test-state directory is required")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-early172-lifecycle", "content_revision":"1", "assets":"game",
        "canvas":[320,180],
        "clients":[{"name":"game","adapter":"unity","game":"early172-lifecycle",
                    "config":{"data_dir":"EarlyGate_Data","backend":"mono"}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut runtime =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, root, state, registry)?;
    let until = Instant::now() + Duration::from_secs(15);
    while runtime.poll_vm_preparations()? {
        ensure!(Instant::now() < until, "2017.2 fixture boot timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
    for _ in 0..48 {
        runtime.tick_control(16, InputFrame::default())?;
        if runtime.vm_sessions_halted() {
            break;
        }
    }
    let logs = runtime.host.log_snapshot(ClientId(1))?;
    let markers: Vec<String> = logs
        .records
        .iter()
        .flat_map(|r| r.message.lines())
        .filter_map(|line| line.split_once(prefix).map(|(_, marker)| marker.trim().to_owned()))
        .collect();
    println!("{}", markers.join("\n"));
    let halted = runtime.vm_sessions_halted();
    if halted {
        let snapshot = runtime.inspect();
        let native = &snapshot["sessions"][0]["native"];
        ensure!(native["requested_exit_code"] == 0, "{native}");
        for _ in 0..3 {
            runtime.tick_control(16, InputFrame::default())?;
        }
        ensure!(runtime.inspect()["sessions"][0]["native"] == *native);
        ensure!(runtime.host.log_snapshot(ClientId(1))?.records.len() == logs.records.len());
    } else {
        eprintln!("2017.2 fixture has not halted; logs: {:#?}", logs.records);
    }
    Ok((markers, halted))
}

#[test]
#[ignore = "set UNITY_EARLY172_PLAYER_LIFE to the original-Player stripped fixture and UNITY_EARLY172_TEST_STATE to a new path"]
fn native_win64_2017_2_stripped_bootstrap_crosses_first_update() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY172_PLAYER_LIFE")?);
    let state = PathBuf::from(std::env::var("UNITY_EARLY172_TEST_STATE")?);
    let (markers, _) = early17_run(&fixture.join("complete-fixture"), &state, "CRYSQUIT172:")?;
    let expected: Vec<String> = fs::read_to_string(fixture.join("original-complete-a.txt"))?
        .lines()
        .take_while(|line| *line != "request.1.returned")
        .map(str::to_owned)
        .collect();
    ensure!(expected.len() == 10 && markers.starts_with(&expected), "markers {markers:?}");
    Ok(())
}

#[test]
#[ignore = "set UNITY_EARLY172_PLAYER_LIFE and UNITY_EARLY172_TEST_STATE to the stripped fixture and fresh state roots"]
fn native_win64_2017_2_full_cpu_scene_lifecycle_matches_original() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY172_PLAYER_LIFE")?);
    let state = PathBuf::from(std::env::var("UNITY_EARLY172_TEST_STATE")?);
    fs::create_dir(&state)?;
    for selector in ["name", "index"] {
        let (markers, halted) = early17_run(
            &fixture.join(format!("scene-{selector}-v2")),
            &state.join(selector),
            "CRYSLIFE172:",
        )?;
        let expected =
            fs::read_to_string(fixture.join(format!("stock-exact-{selector}.txt")))?;
        let expected: Vec<&str> = expected.lines().collect();
        ensure!(halted, "{selector}: the adapter must really halt");
        ensure!(expected.len() == 25, "{selector}: malformed stock trace");
        ensure!(markers == expected, "{selector} stock-vs-host lifecycle: {markers:?}");
    }
    Ok(())
}

#[test]
#[ignore = "set UNITY_EARLY172_PLAYER_LIFE and UNITY_EARLY172_TEST_STATE to the stripped fixture and fresh state roots"]
fn native_win64_2017_2_quit_veto_includes_disabled_not_never_awoken() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY172_PLAYER_LIFE")?);
    let state = PathBuf::from(std::env::var("UNITY_EARLY172_TEST_STATE")?);
    fs::create_dir(&state)?;
    for (dir, stock) in [
        ("complete-fixture", "original-complete-a.txt"),
        ("quit-reverse-exact", "stock-exact-reverse.txt"),
        ("quit-third-before-exact", "stock-exact-third-before.txt"),
        ("quit-third-after-exact", "stock-exact-third-after.txt"),
    ] {
        let (markers, halted) = early17_run(&fixture.join(dir), &state.join(dir), "CRYSQUIT172:")?;
        let stock = fs::read_to_string(fixture.join(stock))?;
        let stock: Vec<String> = stock.lines().map(str::to_owned).collect();
        ensure!(halted, "{dir}: quit did not halt");
        ensure!(stock.len() == if dir.contains("third") { 28 } else { 21 }, "{dir}: malformed original trace");
        // Different peer objects have no portable total message order.
        // Preserve exact event counts, per-object order and operation fences.
        let mut host_events = markers.clone();
        let mut stock_events = stock.clone();
        host_events.sort();
        stock_events.sort();
        ensure!(host_events == stock_events, "{dir}: {markers:?}");
        let at = |s: &str| markers.iter().position(|v| v == s).with_context(|| s.to_owned());
        let request1 = at("request.1.returned")?;
        let resumed = at("veto.resumed")?;
        let request2 = at("request.2.returned")?;
        ensure!(at("request.pre.cancelled")? < at("update.first")?);
        ensure!(request1 < at("veto.cancelled")? && at("veto.cancelled")? < resumed);
        ensure!(resumed < request2);
        let mut last_notice = request2;
        let mut first_teardown = markers.len();
        for (name, enabled) in [("Active", true), ("Disabled", false), ("Peer", true)] {
            if name == "Peer" && !dir.contains("third") {
                continue;
            }
            let enabled = if enabled { "True" } else { "False" };
            let quit1 = at(&format!("{name}.quit.1:sceneCount=1:enabled={enabled}"))?;
            let quit2 = at(&format!("{name}.quit.2:sceneCount=1:enabled={enabled}"))?;
            let destroy = at(&format!("{name}.destroy.2"))?;
            ensure!(request1 < quit1 && quit1 < resumed && request2 < quit2 && quit2 < destroy);
            last_notice = last_notice.max(quit2);
            first_teardown = first_teardown.min(destroy);
            if enabled == "True" {
                let disable = at(&format!("{name}.disable.2"))?;
                ensure!(quit2 < disable && disable < destroy);
                first_teardown = first_teardown.min(disable);
            }
        }
        ensure!(last_notice < first_teardown, "{dir}: teardown before quit broadcast done");
    }
    Ok(())
}

#[test]
#[ignore = "set UNITY_EARLY172_PLAYER_LIFE to the original Win64 Player fixture"]
fn native_win64_2017_2_profile_and_exception_identity_are_exact() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY172_PLAYER_LIFE")?);
    let managed = fixture.join("scene-name-v2/EarlyGate_Data/Managed");
    let mut vm = crysirror_dotnet::clr::Runtime::with_game_config(Default::default());
    fn active(vm: &crysirror_dotnet::clr::Runtime, version: &str, target: i32) -> Option<usize> {
        crate::player_objects::win64_mono_scene17(vm, version, target).map(|profile| profile.module)
    }
    assert!(active(&vm, "2017.2.5f1", 19).is_none());
    vm.load_assembly(&fs::read(managed.join("mscorlib.dll"))?)?;
    assert!(active(&vm, "2017.2.5f1", 19).is_none());
    let core = vm.load_assembly(&fs::read(managed.join("UnityEngine.CoreModule.dll"))?)?;
    let script = vm.load_assembly(&fs::read(managed.join("Assembly-CSharp.dll"))?)?;
    assert_eq!(active(&vm, "2017.2.5f1", 19), Some(core));
    for version in ["2017.1.5f1", "2017.2.5f2", "2017.3.1f1"] {
        assert!(active(&vm, version, 19).is_none());
    }
    for target in [-1, 5, 24] {
        assert!(active(&vm, "2017.2.5f1", target).is_none());
    }
    let caller_catch = vm.resolve_type(script, 0x0100_0010, &[], &[])?;
    let binding_error = vm.resolve_type(core, 0x0100_002c, &[], &[])?;
    assert_eq!(caller_catch, binding_error);
    assert_eq!(vm.type_name(&binding_error)?, "System.ArgumentException");
    assert!(binding_error.is_builtin());
    Ok(())
}

#[test]
#[ignore = "set UNITY_EARLY172_SCENE_STATE and UNITY_EARLY172_TEST_STATE to the original scene-state fixture and a fresh state path"]
fn native_win64_2017_2_scene_selectors_match_original() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY172_SCENE_STATE")?);
    let state = PathBuf::from(std::env::var("UNITY_EARLY172_TEST_STATE")?);
    let stock = fs::read_to_string(fixture.join("stock-a.txt"))?;
    ensure!(stock == fs::read_to_string(fixture.join("stock-b.txt"))?);
    let (markers, halted) = early17_run(&fixture.join("scene-name-v2"), &state, "CRYSLIFE172:")?;
    let expected: Vec<&str> = stock.lines().collect();
    ensure!(expected.len() == 46 && halted);
    ensure!(markers == expected, "stock-vs-host selectors: {markers:?}");
    Ok(())
}

#[test]
#[ignore = "set UNITY_EARLY172_SINGLE_LIFE and UNITY_EARLY172_TEST_STATE to original Single-load control fixtures and a fresh state path"]
fn native_win64_2017_2_single_scene_and_persistence_match_original() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY172_SINGLE_LIFE")?);
    let state = PathBuf::from(std::env::var("UNITY_EARLY172_TEST_STATE")?);
    fs::create_dir(&state)?;
    for variant in ["name", "index", "explicit"] {
        let expected = fs::read_to_string(fixture.join(format!("stock-{variant}-a.txt")))?;
        ensure!(expected == fs::read_to_string(fixture.join(format!("stock-{variant}-b.txt")))?);
        let (mut markers, halted) = early17_run(
            &fixture.join(format!("scene-{variant}-v2")),
            &state.join(variant),
            "CRYSLIFE172:",
        )?;
        let mut expected: Vec<String> = expected.lines().map(str::to_owned).collect();
        ensure!(expected.len() == 26 && halted, "{variant}: missing trace or halt");
        if variant != "explicit" {
            // The relative order of these independent quit recipients is
            // not required; both notifications must precede any teardown.
            let normalize = |trace: &mut [String]| -> Result<()> {
                let request = trace.iter().position(|e| e == "quit.returned").context("quit request")?;
                let notices = trace.get_mut(request + 1..request + 3).context("the two quit notices")?;
                notices.sort();
                ensure!(notices.iter().map(String::as_str).eq(["quit.2:1", "survivor.quit"]));
                Ok(())
            };
            normalize(&mut markers)?;
            normalize(&mut expected)?;
        }
        ensure!(markers == expected, "{variant} stock-vs-host Single lifecycle: {markers:?}");
    }
    Ok(())
}

#[test]
#[ignore = "set UNITY_EARLY_2017_LIFECYCLE and UNITY_EARLY172_TEST_STATE to the original neighboring Win64 fixtures and fresh state"]
fn native_win64_neighboring_early_2017_scene_and_quit_match_original() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY_2017_LIFECYCLE")?);
    let state = PathBuf::from(std::env::var("UNITY_EARLY172_TEST_STATE")?);
    fs::create_dir(&state)?;
    for version in ["2017.1.5f1", "2017.3.1f1"] {
        for scenario in ["selectors", "single", "quit-primary", "quit-reverse"] {
            let id = format!("{version}-{scenario}");
            let root = fixture.join(format!("closed-{id}"));
            let stock = fs::read_to_string(fixture.join(format!("{id}.txt")))?;
            let mut expected: Vec<String> = stock.lines().map(str::to_owned).collect();
            let is_quit_veto = scenario.starts_with("quit");
            let data = if is_quit_veto { root } else { root.join("scene-name-v2") };
            let (mut markers, halted) = early17_run(
                &data, &state.join(&id), if is_quit_veto { "CRYSQUIT172:" } else { "CRYSLIFE172:" },
            )?;
            ensure!(halted, "{id}: adapter did not halt");
            if is_quit_veto {
                ensure!(expected.len() == 21);
                let verify_causal_quit = |events: &mut [String]| -> Result<()> {
                    let at = |name: &str| -> Result<usize> {
                        events.iter().position(|x| x == name).with_context(|| name.to_owned())
                    };
                    let before = at("request.1.returned")?;
                    let resumed = at("veto.resumed")?;
                    let second = at("request.2.returned")?;
                    let first_active = at("Active.quit.1:sceneCount=1:enabled=True")?;
                    let first_disabled = at("Disabled.quit.1:sceneCount=1:enabled=False")?;
                    let last_active = at("Active.quit.2:sceneCount=1:enabled=True")?;
                    let last_disabled = at("Disabled.quit.2:sceneCount=1:enabled=False")?;
                    ensure!(before < first_active.min(first_disabled));
                    ensure!(first_active.max(first_disabled) < resumed && resumed < second);
                    ensure!(second < last_active.min(last_disabled));
                    let last_quit = last_active.max(last_disabled);
                    let active_disable = at("Active.disable.2")?;
                    ensure!(last_quit < active_disable && active_disable < at("Active.destroy.2")?);
                    ensure!(last_quit < at("Disabled.destroy.2")?);
                    events.sort();
                    Ok(())
                };
                verify_causal_quit(&mut markers)?;
                verify_causal_quit(&mut expected)?;
            } else if scenario == "single" {
                ensure!(expected.len() == 26);
                for trace in [&mut markers, &mut expected] {
                    let requested = trace.iter().position(|e| e == "quit.returned").context("quit request")?;
                    let notices = trace.get_mut(requested + 1..requested + 3).context("two quit recipients")?;
                    notices.sort();
                    ensure!(notices.iter().map(String::as_str).eq(["quit.2:1", "survivor.quit"]));
                }
            } else {
                ensure!(expected.len() == 46);
            }
            ensure!(markers == expected, "{id} stock-vs-host trace: {markers:?}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "set UNITY_EARLY17_RESOURCES and UNITY_EARLY172_TEST_STATE to original resource controls and a fresh state path"]
fn native_win64_early_2017_local_resource_operations_match_original() -> Result<()> {
    let fixture = PathBuf::from(std::env::var("UNITY_EARLY17_RESOURCES")?);
    let state = PathBuf::from(std::env::var("UNITY_EARLY172_TEST_STATE")?);
    fs::create_dir(&state)?;
    for version in ["2017.1.5f1", "2017.2.5f1", "2017.3.1f1"] {
        for (scenario, expected_len, data_dir) in [
            ("stock", if version == "2017.1.5f1" { 21 } else { 24 }, "scene-name-v2"),
            ("cold", if version == "2017.1.5f1" { 26 } else { 29 }, "scene-cold-v3"),
        ] {
            let stock = fs::read_to_string(fixture.join(format!("{version}-{scenario}-a.txt")))?;
            ensure!(stock == fs::read_to_string(fixture.join(format!("{version}-{scenario}-b.txt")))?);
            let expected: Vec<&str> = stock.lines().collect();
            let (markers, halted) = early17_run(
                &fixture.join(format!("host-{version}")).join(data_dir),
                &state.join(format!("{version}-{scenario}")), "CRYSLIFE172:",
            )?;
            ensure!(expected.len() == expected_len && halted, "{version} {scenario}: missing trace or halt");
            ensure!(markers == expected, "{version} {scenario} resource trace: {markers:?}");
        }
    }
    Ok(())
}
