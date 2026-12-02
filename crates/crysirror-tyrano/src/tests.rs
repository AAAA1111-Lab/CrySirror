// SPDX-License-Identifier: MPL-2.0
//! VM tests over in-memory game files.
use crate::dom::Kind;
use crate::files::Files;
use crate::profile::Profiles;
use crate::vm::Vm;
use crysirror_core::path::{Mount, VfsPath};
use crysirror_core::service::{ClientStorage, StorageMetadata};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

struct Mem(Mutex<BTreeMap<String, Vec<u8>>>);

fn meta(is_directory: bool) -> StorageMetadata {
    StorageMetadata { is_directory, size: None, created_ms: None, modified_ms: None, accessed_ms: None }
}

impl ClientStorage for Mem {
    fn read(&self, path: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
        self.0.lock().unwrap().get(path.relative()).cloned().ok_or(crysirror_core::Error::NotFound)
    }
    fn write_atomic(&self, path: &VfsPath, data: &[u8]) -> crysirror_core::Result<()> {
        self.0.lock().unwrap().insert(path.relative().to_string(), data.to_vec());
        Ok(())
    }
    fn remove(&self, path: &VfsPath) -> crysirror_core::Result<()> {
        self.0.lock().unwrap().remove(path.relative());
        Ok(())
    }
    fn list(&self, _: Mount, dir: &str) -> crysirror_core::Result<Vec<String>> {
        let m = self.0.lock().unwrap();
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let mut out: Vec<String> = m.keys().filter_map(|k| k.strip_prefix(&prefix)).map(|r| r.split('/').next().unwrap_or("").to_string()).collect();
        out.dedup();
        Ok(out)
    }
    fn metadata(&self, _: Mount, path: &str) -> crysirror_core::Result<Option<StorageMetadata>> {
        let m = self.0.lock().unwrap();
        if m.contains_key(path) {
            return Ok(Some(meta(false)));
        }
        let p = format!("{path}/");
        Ok(m.keys().any(|k| k.starts_with(&p)).then(|| meta(true)))
    }
}

/// A VM over the given files (`data/scenario/first.ks` must be one).
pub fn vm(version: &str, files: &[(&str, &str)]) -> Vm {
    let mut m: BTreeMap<String, Vec<u8>> = files.iter().map(|(k, v)| (k.to_string(), v.as_bytes().to_vec())).collect();
    m.entry("data/system/Config.tjs".into()).or_insert_with(|| b";scWidth = 800;\n;scHeight = 600;\n;chSpeed = 10;\n;numMessageLayers = 2;\n;numCharacterLayers = 3;\n;ml = 0;\n;mt = 400;\n;mw = 800;\n;mh = 200;\n;defaultFontSize = 20;\n;defaultLineSpacing = 4;\n;projectID = test;\n".to_vec());
    let storage: Arc<dyn ClientStorage> = Arc::new(Mem(Mutex::new(m)));
    let files = Arc::new(Files::index(storage, "").unwrap());
    let cfg = crysirror_kag::tyrano::config(&files.read_text("data/system/Config.tjs").unwrap());
    let mut vm = Vm::new(Profiles::builtin().select(version).unwrap(), files, cfg).unwrap();
    vm.load_sheets();
    vm.init_stage().unwrap();
    vm.init_text();
    vm.start("first.ks").unwrap();
    vm
}

/// Advance `ms` in 16 ms frames.
pub fn run(vm: &mut Vm, ms: u64) {
    let end = vm.now + ms;
    while vm.now < end {
        let t = vm.now + 16;
        vm.tick(t).unwrap();
    }
}

fn srcs(vm: &Vm, class: &str) -> Vec<String> {
    vm.dom
        .select(class)
        .into_iter()
        .flat_map(|n| std::iter::once(n).chain(vm.dom.descendants(n)))
        .filter_map(|n| match &vm.dom.node(n).kind {
            Kind::Img(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn macros_conditions_and_variables() {
    let mut vm = vm(
        "6.00",
        &[(
            "data/scenario/first.ks",
            "[macro name=m][eval exp=\"f.n = (f.n || 0) + Number(mp.x)\"][endmacro]\n[m x=2][m x=3]\n[if exp=\"f.n == 5\"][eval exp=\"f.ok = 1\"][else][eval exp=\"f.ok = 2\"][endif]\n[iscript]\nf.s = 'a' + f.ok;\n[endscript]\n[jump target=*end]\n[eval exp=\"f.ok = 3\"]\n*end\n[s]\n",
        )],
    );
    run(&mut vm, 100);
    assert_eq!(vm.emb_string("f.n + ':' + f.ok + ':' + f.s"), "5:1:a1");
    assert!(vm.stat.is_strong_stop);
    assert_eq!(vm.errors, 0);
}

#[test]
fn text_waits_for_clicks_and_pages() {
    let mut vm = vm("6.00", &[("data/scenario/first.ks", "Hello[p]World[l][r]Again[s]\n")]);
    run(&mut vm, 200);
    let inner = vm.message_inner(None).unwrap();
    assert_eq!(vm.dom.text(inner), "Hello");
    vm.click_event_layer();
    run(&mut vm, 200);
    assert_eq!(vm.dom.text(inner), "World");
    vm.click_event_layer();
    run(&mut vm, 200);
    assert_eq!(vm.dom.text(inner), "WorldAgain");
}

#[test]
fn character_parts_switch_and_reset() {
    let mut vm = vm(
        "6.00",
        &[(
            "data/scenario/first.ks",
            "[chara_new name=a storage=a.png]\n[chara_layer name=a part=eye id=open storage=eye_open.png zindex=2]\n[chara_layer name=a part=eye id=close storage=eye_close.png]\n[chara_show name=a time=0]\n[chara_part name=a eye=close]\n[eval exp=\"f.step = 1\"]\n[s]\n",
        )],
    );
    run(&mut vm, 300);
    assert_eq!(vm.emb_string("f.step"), "1");
    assert_eq!(srcs(&vm, "tyrano_chara"), ["data/fgimage/a.png", "data/fgimage/eye_close.png"]);
    vm.stat.is_strong_stop = false;
    vm.exec_parts("chara_part_reset", [("name".to_string(), "a".to_string()), ("part".to_string(), String::new())].into_iter().collect()).unwrap();
    assert_eq!(srcs(&vm, "tyrano_chara"), ["data/fgimage/a.png", "data/fgimage/eye_open.png"]);
}

#[test]
fn text_box_takes_typing_and_commit_stores_it() {
    let mut v = vm("6.00", &[("data/scenario/first.ks", "[edit name=f.who left=100 top=100 width=200 height=40 initial=AB maxchars=4]\n[s]\n*go\n[commit]\n[s]\n")]);
    run(&mut v, 100);
    v.draw();
    v.pointer(150., 120., true, false).unwrap();
    v.pointer(150., 120., false, true).unwrap();
    assert!(v.text_area().is_some(), "the box is focused");
    v.text_input("CDE", false);
    v.text_input("", true);
    v.text_input("x", false);
    v.jump_label("go", None).unwrap();
    run(&mut v, 100);
    assert_eq!(v.emb_string("f.who"), "ABCx");
}

#[test]
fn dialog_confirm_waits_and_jumps_by_button() {
    let mut v = vm("6.00", &[("data/scenario/first.ks", "[dialog type=confirm text=Sure? target=*yes target_cancel=*no]\n[eval exp=\"f.r='next'\"][s]\n*yes\n[eval exp=\"f.r='yes'\"][s]\n*no\n[eval exp=\"f.r='no'\"][s]\n")]);
    run(&mut v, 100);
    assert!(v.modal_open());
    assert_eq!(v.emb_string("f.r"), "undefined");
    v.modal_click("modal:cancel").unwrap();
    run(&mut v, 100);
    assert_eq!(v.emb_string("f.r"), "no");
}

#[test]
fn xanim_waits_only_when_asked_and_holds_its_end() {
    let ks = "[ptext layer=0 name=t x=0 y=0 text=A]\n[xanim name=t x=100 time=200 wait=true]\n[eval exp=\"f.a=1\"]\n[xanim name=t keyframe=none time=50]\n[xanim name=t y=50 time=1000 count=infinite]\n[eval exp=\"f.b=1\"]\n[stop_xanim name=t]\n[eval exp=\"f.c=1\"][s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks)]);
    run(&mut v, 100);
    assert_eq!(v.emb_string("f.a"), "undefined", "waits for the finite animation");
    run(&mut v, 300);
    assert_eq!(v.emb_string("f.a"), "1");
    assert_eq!(v.emb_string("f.c"), "1", "infinite ones do not wait; stop ends them");
    let t = v.dom.select("t")[0];
    assert!(v.anim.css.iter().any(|a| a.node == t && a.name == "xanim"), "the element keeps where the animation left it");
}

struct Sizes;
impl crysirror_core::service::ImageMetadata for Sizes {
    fn size(&self, _: &str) -> crysirror_core::Result<[u32; 2]> {
        Ok([200, 400])
    }
}

#[test]
fn speech_bubbles_follow_the_speaker_and_others() {
    let ks = "[chara_config ptext=chara_name_area]\n[chara_new name=a storage=a.png jname=A]\n[s]\n*go\n[position layer=message0 left=0 top=400 width=800 height=200 marginr=10 marginb=10]\n[fuki_start]\n[fuki_chara name=a left=100 top=100 sippo=top color=0xffffff border_size=3 border_color=0xff8888]\n[fuki_chara name=others left=30 top=40 max_width=300]\n[chara_show name=a left=300 top=50 time=0 wait=false]\n#A\nHello[p]\n#\nNarration[p]\n[fuki_stop]\n[s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks), ("data/fgimage/a.png", "x")]);
    v.images = crate::images::Images::new(Some(Arc::new(Sizes)), v.files.clone());
    run(&mut v, 100);
    v.jump_label("go", None).unwrap();
    run(&mut v, 2000);
    let outer = v.message_outer(None).unwrap();
    assert!(v.dom.node(outer).has_class("fuki_box"));
    let st = v.dom.node(outer).style.clone();
    assert_eq!((st.left, st.top), (Some(400.), Some(150.)), "chara left/top plus the fuki offset");
    assert!(v.tmp_style.contains(".fuki_box:after"), "the tail sheet is written");
    let ops = v.draw();
    assert_eq!(ops.iter().filter(|o| o["layer"]["paint"]["kind"] == "projected_mesh").count(), 2, "the tail's two triangles");
    v.click_event_layer();
    run(&mut v, 2000);
    let st = v.dom.node(outer).style.clone();
    assert_eq!((st.left, st.top), (Some(30.), Some(40.)), "no speaker: the others bubble");
    assert!(v.tmp_style.is_empty());
    v.click_event_layer();
    run(&mut v, 200);
    assert!(!v.dom.node(outer).has_class("fuki_box"));
    assert_eq!(v.dom.node(outer).style.top, Some(400.));
}

const THREE_KS: &str = "[3d_init layer=0]\n[3d_box_new name=box color=0x00ff00 width=200 height=200 depth=200]\n[3d_show name=box pos=\"0,0,0\"]\n[3d_event name=box target=*hit]\n[s]\n*hit\n[eval exp=\"f.hit=1\"]\n[s]\n";

#[test]
fn primitives_become_world_entities_under_the_canvas_layer() {
    let mut v = vm("6.00", &[("data/scenario/first.ks", THREE_KS)]);
    run(&mut v, 100);
    assert!(v.three.stat.is_load);
    let ops = v.draw();
    assert!(ops.iter().any(|o| o["layer"]["paint"]["kind"] == "world_view"), "the three_canvas is the World");
    let out = v.three_frame();
    assert_eq!(out.uploads.len(), 1, "the box as GLB");
    assert!(out.world.iter().any(|w| w["op"] == "set_environment" && w["environment"]["output_transfer"] == "srgb"));
    let spawn = out.world.iter().find(|w| w["op"] == "spawn" && w["entity"]["name"] == "box").expect("box spawned");
    assert_eq!(spawn["entity"]["geometry"]["asset"], crate::three_world::upload_ref(out.uploads[0].0));
    assert_eq!(spawn["entity"]["animation"]["opacity"], 1.0);
    let cam = out.world.iter().find(|w| w["op"] == "set_camera").unwrap();
    assert_eq!(cam["camera"]["eye"], serde_json::json!([0., 0., 1000.]));
    // Nothing changed: nothing is sent again.
    assert!(v.three_frame().world.is_empty());
}

#[test]
fn a_press_and_release_on_a_box_fires_its_event() {
    let mut v = vm("6.00", &[("data/scenario/first.ks", THREE_KS)]);
    run(&mut v, 100);
    v.draw();
    let left = crysirror_core::service::buttons::MOUSE_LEFT;
    v.three_pointer(400., 300., left, 0, true).unwrap();
    assert!(v.three.hold.is_some(), "mousedown holds the event");
    run(&mut v, 50);
    v.three_pointer(402., 301., 0, left, true).unwrap();
    run(&mut v, 50);
    assert_eq!(v.emb_string("f.hit"), "1");
    // A miss holds nothing.
    let mut v = vm("6.00", &[("data/scenario/first.ks", THREE_KS)]);
    run(&mut v, 100);
    v.draw();
    v.three_pointer(20., 20., left, 0, true).unwrap();
    assert!(v.three.hold.is_none());
}

#[test]
fn anime_alternate_loops_end_where_they_began() {
    let ks = "[3d_init layer=0]\n[3d_box_new name=box color=0x00ff00]\n[3d_anim name=box pos=\"100,0,0\" time=200 loop=1 effect=easeInOutQuad]\n[eval exp=\"f.done=1\"]\n[s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks)]);
    run(&mut v, 150);
    let x = v.three.objs["box"].pos[0];
    assert!(x > 0. && x < 100., "{x}");
    assert_eq!(v.emb_string("f.done"), "undefined");
    run(&mut v, 400);
    assert_eq!(v.three.objs["box"].pos[0], 0., "forward, then back");
    assert_eq!(v.emb_string("f.done"), "1");
}

#[test]
fn restored_models_follow_each_release_visibility_test() {
    for (version, shown) in [("6.00", false), ("5.20", true)] {
        let ks = "[3d_init layer=0]\n[3d_box_new name=box color=0x00ff00]\n[3d_show name=box time=0]\n[s]\n";
        let mut v = vm(version, &[("data/scenario/first.ks", ks)]);
        run(&mut v, 700);
        assert!(v.three.objs["box"].visible);
        let save = v.three_save();
        v.three = Default::default();
        v.three_restore(&save).unwrap();
        assert_eq!(v.three.objs["box"].visible, shown, "{version}");
        assert!(v.three.canvas.is_some());
        let lights = v.three.directional.is_some();
        assert_eq!(lights, version == "6.00", "5.20 has no directional light");
    }
}

#[test]
fn the_json_placeholder_is_a_textured_block() {
    let json = crate::three_world::placeholder_json();
    let s = crysirror_asset::interchange::three::parse_object_json(&json, &mut |_| anyhow::bail!("no files")).unwrap();
    let doc = s.to_document("t").unwrap();
    assert_eq!(doc.meshes.len(), 1, "{:?}", s.nodes.iter().map(|n| (&n.name, n.children.clone(), n.mesh.is_some())).collect::<Vec<_>>());
    assert_eq!(doc.meshes[0].1.len(), 1, "one material: the whole box");
    doc.to_glb().unwrap();
}

#[test]
fn first_person_keys_move_the_camera_at_eye_height() {
    let ks = "[3d_init layer=0]\n[3d_fps_control]\n[s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks)]);
    run(&mut v, 50);
    let w = crysirror_core::service::buttons::KEY_W;
    v.three_keys(w, 0);
    run(&mut v, 500);
    v.three_keys(0, w);
    let p = v.three.objs["camera"].pos;
    assert_eq!(p[1], 40., "camera_pos_y");
    assert!(p[2] < 1000. - 100., "300 units/s forward: {p:?}");
    let z = p[2];
    run(&mut v, 200);
    assert_eq!(v.three.objs["camera"].pos[2], z, "released");
}

#[test]
fn the_gyro_follows_the_mouse_on_a_pc() {
    let ks = "[3d_init layer=0]\n[3d_gyro max_x=30 max_y=20]\n[s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks)]);
    run(&mut v, 50);
    v.three_pointer(800., 300., 0, 0, true).unwrap();
    run(&mut v, 20);
    let r = v.three.objs["camera"].rot;
    // rotation.y = rotation.x₀ + max_x·p_x (upstream crosses the bases).
    assert!((r[1] - 30f64.to_radians()).abs() < 1e-6, "{r:?}");
    assert!(r[0].abs() < 1e-9);
    v.three_pointer(400., 0., 0, 0, true).unwrap();
    run(&mut v, 20);
    assert!((v.three.objs["camera"].rot[0] + 20f64.to_radians()).abs() < 1e-6);
}

#[test]
fn the_debug_camera_drags_and_continues_when_closed() {
    let ks = "[3d_init layer=0]\n[3d_debug_camera]\n[eval exp=\"f.closed=1\"]\n[s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks)]);
    run(&mut v, 50);
    assert_eq!(v.emb_string("f.closed"), "undefined");
    let left = crysirror_core::service::buttons::MOUSE_LEFT;
    v.three_pointer(400., 300., left, 0, true).unwrap();
    v.three_pointer(300., 300., left, left, true).unwrap();
    v.three_pointer(300., 300., 0, left, false).unwrap();
    assert!((v.three.objs["camera"].rot[1] - 0.5).abs() < 1e-9, "100 px × 0.005");
    v.three_click("three:close").unwrap();
    run(&mut v, 50);
    assert_eq!(v.emb_string("f.closed"), "1");
}

#[test]
fn the_transform_gizmo_drags_along_an_axis_with_snapping() {
    let ks = "[3d_init layer=0]\n[3d_box_new name=b color=0x00ff00 width=100 height=100 depth=100]\n[3d_show name=b]\n[3d_debug name=b]\n[s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks)]);
    run(&mut v, 50);
    v.draw();
    assert!(v.three_frame().world.iter().any(|w| w["op"] == "spawn" && w["entity"]["geometry"]["overlay"] == true), "handles drawn over everything");
    // The x arrow runs right from the centre (400, 300).
    let left = crysirror_core::service::buttons::MOUSE_LEFT;
    v.three_pointer(440., 300., 0, 0, true).unwrap();
    assert_eq!(v.three.gizmo.as_ref().unwrap().hover, Some(0));
    v.three_pointer(440., 300., left, 0, false).unwrap();
    v.three_pointer(520., 300., left, left, true).unwrap();
    v.three_pointer(520., 300., 0, left, false).unwrap();
    let x = v.three.objs["b"].pos[0];
    assert!(x > 0. && x % 20. == 0., "snapped to 20: {x}");
    assert_eq!(v.three.objs["b"].pm.get("pos").map(String::as_str), Some(format!("{x},0,0").as_str()));
}

#[test]
fn an_orthographic_camera_keeps_upstreams_arguments() {
    let ks = "[3d_init layer=0 camera=Orthographic]\n[s]\n";
    let mut v = vm("6.00", &[("data/scenario/first.ks", ks)]);
    run(&mut v, 50);
    let out = v.three_frame();
    let cam = out.world.iter().find(|w| w["op"] == "set_camera").unwrap();
    // OrthographicCamera(45, aspect, near, far): left, right, top, bottom.
    let o: Vec<f64> = cam["camera"]["orthographic"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert_eq!((o[0], o[2], o[3]), (45., 10., 5000.));
    assert!((o[1] - 800. / 600.).abs() < 1e-6);
    assert_eq!(cam["camera"]["near"], 0.1);
}
