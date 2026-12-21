// SPDX-License-Identifier: MPL-2.0

use super::{codes, dispatch_form, prop_access, stage};
use crate::gameexe::GameexeConfig;
use crate::native_vm::runtime::{CommandContext, Value, VmCallMeta};

fn context(cfg: Option<&str>) -> CommandContext {
    let mut ctx = CommandContext::new(std::env::temp_dir());
    ctx.tables.gameexe = cfg.map(GameexeConfig::from_text);
    ctx
}

fn call(ctx: &mut CommandContext, element: &[i32], al_id: i64, ret_form: i64, args: &[Value]) {
    ctx.stack.clear();
    ctx.vm_call = Some(VmCallMeta {
        element: element.to_vec(),
        al_id,
        ret_form,
    });
    assert!(
        dispatch_form(ctx, element[0] as u32, args).unwrap(),
        "{element:?}"
    );
}

fn read(ctx: &mut CommandContext, element: &[i32]) -> i64 {
    call(ctx, element, 0, prop_access::FM_INT, &[]);
    ctx.pop().and_then(|v| v.as_i64()).expect("script integer")
}

fn start_args(value: i64, start: i64) -> [Value; 5] {
    [
        Value::Int(value),
        Value::Int(100),
        Value::Int(0),
        Value::Int(0),
        Value::NamedArg {
            id: 0,
            value: Box::new(Value::Int(start)),
        },
    ]
}

#[test]
fn stock_collection_counts_distinguish_defaults_explicit_zero_and_indexed_entries() {
    use codes::elm_value::*;
    for (cfg, expected) in [
        (None, [16, 16, 4]),
        (Some("#MASK.CNT=5\n#G00BUF.CNT=7\n#EFFECT.CNT=3"), [5, 7, 3]),
        (
            Some("#MASK.CNT=0\n#MASK.002=1\n#G00BUF.CNT=0\n#G00BUF.005=1\n#EFFECT.CNT=0"),
            [0, 0, 0],
        ),
        (Some("#MASK.002=1\n#G00BUF.005=1"), [3, 6, 4]),
    ] {
        let mut ctx = context(cfg);
        let queries = [
            vec![ctx.ids.form_global_mask as i32, MASKLIST_GET_SIZE],
            vec![ctx.ids.form_global_g00buf as i32, G00BUFLIST_GET_SIZE],
            vec![
                ctx.ids.form_global_screen as i32,
                SCREEN_EFFECT,
                EFFECTLIST_GET_SIZE,
            ],
        ];
        assert_eq!(queries.map(|q| read(&mut ctx, &q)), expected);
    }
}

#[test]
fn g00buf_dispatches_zero_load_and_free_all_separately_from_slot_free() {
    use codes::elm_value::*;
    struct Dir(std::path::PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = Dir(std::env::temp_dir().join(format!(
        "crysirror-siglus-g00buf-{}-{stamp}",
        std::process::id(),
    )));
    std::fs::create_dir(&root.0).unwrap();
    std::fs::create_dir(root.0.join("g00")).unwrap();
    // Self-contained unprotected 1x1 G00 image.
    std::fs::write(
        root.0.join("g00/bg.g00"),
        [0, 1, 0, 1, 0, 12, 0, 0, 0, 4, 0, 0, 0, 1, 10, 20, 30],
    )
    .unwrap();
    let mut ctx = CommandContext::new(root.0.clone());
    ctx.tables.gameexe = Some(GameexeConfig::from_text("#G00BUF.CNT=2"));
    let (form, array) = (ctx.ids.form_global_g00buf as i32, ctx.ids.elm_array);
    assert_eq!(G00BUF_LOAD, 0);
    for idx in [0, 1] {
        call(
            &mut ctx,
            &[form, array, idx, G00BUF_LOAD],
            0,
            0,
            &[Value::Str("bg".into())],
        );
    }
    assert!(ctx.globals.g00buf.iter().all(Option::is_some));
    assert_eq!(ctx.globals.g00buf_names, vec![Some("bg".into()); 2]);
    call(&mut ctx, &[form, array, 0, G00BUF_FREE], 0, 0, &[]);
    assert_eq!(ctx.globals.g00buf_names, vec![None, Some("bg".into())]);
    assert!(ctx.globals.g00buf[0].is_none() && ctx.globals.g00buf[1].is_some());
    assert_eq!(G00BUFLIST_FREE_ALL, 0);
    call(&mut ctx, &[form, G00BUFLIST_FREE_ALL], 0, 0, &[]);
    assert!(ctx.globals.g00buf.iter().all(Option::is_none));
    assert_eq!(ctx.globals.g00buf_names, vec![None, None]);
}

#[test]
fn mask_and_screen_events_keep_named_start_and_expose_stored_scalars() {
    use codes::elm_value::*;
    let mut ctx = context(None);
    let (mask, screen, array) = (
        ctx.ids.form_global_mask as i32,
        ctx.ids.form_global_screen as i32,
        ctx.ids.elm_array,
    );
    for (event, scalar, target, start) in [
        (
            vec![mask, array, 0, MASK_X_EVE, INTEVENT_SET],
            vec![mask, array, 0, MASK_X],
            100,
            20,
        ),
        (
            vec![mask, array, 0, MASK_Y_EVE, INTEVENT_SET],
            vec![mask, array, 0, MASK_Y],
            300,
            100,
        ),
        (
            vec![screen, SCREEN_MONO_EVE, INTEVENT_SET],
            vec![screen, SCREEN_MONO],
            200,
            80,
        ),
    ] {
        call(&mut ctx, &event, 0, 0, &start_args(target, start));
        assert_eq!(read(&mut ctx, &scalar), target);
    }
    assert_eq!(
        read(&mut ctx, &[screen, SCREEN_EFFECT, EFFECTLIST_GET_SIZE]),
        4,
        "the shorthand global effect does not resize the indexed list"
    );
    let list = ctx.globals.mask_lists.get_mut(&(mask as u32)).unwrap();
    let x = &mut list.masks[0].x_event;
    assert_eq!(x.get_total_value(), 20);
    x.tick(50);
    assert_eq!(x.get_total_value(), 60);
    let y = &list.masks[0].y_event;
    assert_eq!(y.get_total_value(), 100);
    let mono = &mut ctx
        .globals
        .screen_forms
        .get_mut(&(screen as u32))
        .unwrap()
        .effect_list[0]
        .mono;
    assert_eq!(SCREEN_MONO, 0);
    assert_eq!(mono.get_total_value(), 80);
    mono.tick(50);
    assert_eq!(mono.get_total_value(), 140);
}

#[test]
fn global_integer_event_named_start_preserves_declared_reset_default() {
    let mut ctx = context(None);
    let form = codes::FM_INTEVENT as u32;
    let mut ev = super::super::int_event::IntEvent::new(11);
    ev.set_value(3);
    ctx.globals.int_event_roots.insert(form, ev);
    ctx.vm_call = Some(VmCallMeta {
        element: vec![form as i32, codes::int_event_op::SET],
        al_id: 0,
        ret_form: 0,
    });
    assert!(super::int_event::dispatch(&mut ctx, form, &start_args(100, 20)).unwrap());
    let ev = ctx.globals.int_event_roots.get_mut(&form).unwrap();
    assert_eq!((ev.get_total_value(), ev.get_value()), (20, 100));
    ev.reinit();
    assert_eq!(ev.get_value(), 11);
}

#[test]
fn stage_effect_zero_x_and_lower_indices_do_not_shrink_sibling_state() {
    use codes::elm_value::*;
    let mut ctx = context(None);
    // The concrete FRONT alias names stage index 1 without an explicit stage list.
    let front = codes::ELM_GLOBAL_FRONT;
    let array = ctx.ids.elm_array;
    let effect = codes::STAGE_ELM_EFFECT;
    let run = |ctx: &mut CommandContext, element: Vec<i32>, al_id, args: &[Value]| {
        ctx.stack.clear();
        ctx.vm_call = Some(VmCallMeta {
            element,
            al_id,
            ret_form: prop_access::FM_INT,
        });
        assert!(stage::dispatch(ctx, args).unwrap());
        ctx.pop().and_then(|v| v.as_i64()).unwrap()
    };
    let read_x = |i| vec![front, effect, array, i, EFFECT_X];
    let size = || vec![front, effect, EFFECTLIST_GET_SIZE];
    assert_eq!(run(&mut ctx, size(), 0, &[]), 4);
    assert_eq!(EFFECT_X, 0);
    run(&mut ctx, read_x(2), 1, &[Value::Int(77)]);
    let start = vec![front, effect, array, 0, EFFECT_X_EVE, INTEVENT_SET];
    run(&mut ctx, start, 0, &start_args(90, 30));
    assert_eq!(run(&mut ctx, read_x(0), 0, &[]), 90);
    let check = vec![front, effect, array, 0, EFFECT_X_EVE, INTEVENT_CHECK];
    assert_eq!(run(&mut ctx, check, 0, &[]), 1);
    assert_eq!(run(&mut ctx, size(), 0, &[]), 4);
    assert_eq!(run(&mut ctx, read_x(2), 0, &[]), 77);
}

#[test]
fn screen_effect_reads_keep_siblings_but_explicit_resize_can_shrink() {
    use codes::elm_value::*;
    let mut ctx = context(None);
    let screen = ctx.ids.form_global_screen as i32;
    let array = ctx.ids.elm_array;
    let op = |i| [screen, SCREEN_EFFECT, array, i, EFFECT_X];
    let size = [screen, SCREEN_EFFECT, EFFECTLIST_GET_SIZE];
    assert_eq!(read(&mut ctx, &size), 4);
    call(&mut ctx, &op(2), 1, 0, &[Value::Int(99)]);
    assert_eq!(read(&mut ctx, &op(0)), 0);
    assert_eq!(read(&mut ctx, &size), 4);
    assert_eq!(read(&mut ctx, &op(2)), 99);
    call(
        &mut ctx,
        &[screen, SCREEN_EFFECT, EFFECTLIST_RESIZE],
        0,
        0,
        &[Value::Int(1)],
    );
    assert_eq!(read(&mut ctx, &size), 1);
}

#[test]
fn mouse_wheel_snapshot_repeats_and_clear_keeps_keyboard_and_joypad_edges() {
    use crate::native_vm::runtime::input::VmKey;

    let mut ctx = context(None);
    let form = ctx.ids.form_global_mouse as i32;
    let (wheel, next, clear) = (
        ctx.ids.mouse_op_wheel,
        ctx.ids.mouse_op_next,
        ctx.ids.mouse_op_clear,
    );

    ctx.input.on_key_down(VmKey::Enter);
    ctx.input.on_joypad_key_down(0);
    ctx.input.on_mouse_wheel(120);
    ctx.sync_script_input_from_runtime();
    assert_eq!(read(&mut ctx, &[form, wheel]), -1);
    assert_eq!(read(&mut ctx, &[form, wheel]), -1);
    call(&mut ctx, &[form, next], 0, 0, &[]);
    assert_eq!(read(&mut ctx, &[form, wheel]), 0);
    ctx.script_input.on_mouse_wheel(-60);
    call(&mut ctx, &[form, next], 0, 0, &[]);
    ctx.script_input.on_mouse_wheel(-180);
    assert_eq!(read(&mut ctx, &[form, wheel]), 2);

    call(&mut ctx, &[form, clear], 0, 0, &[]);
    assert_eq!(read(&mut ctx, &[form, wheel]), 0);
    assert!(ctx.script_input.vk_down_stock(13));
    assert!(ctx.script_input.joypad_down_stock(0));
}

#[test]
fn key_flick_millimetres_use_the_existing_mouse_gesture_distance() {
    use crate::native_vm::runtime::input::VmMouseButton;
    let mut ctx = context(None);
    let (form, array, op) = (
        ctx.ids.form_global_key as i32,
        ctx.ids.elm_array,
        ctx.ids.key_op_flick_mm,
    );
    ctx.input.on_mouse_move(4, 5);
    ctx.input.on_mouse_down(VmMouseButton::Left);
    ctx.input.on_mouse_move(104, 5);
    ctx.input.on_mouse_up(VmMouseButton::Left);
    ctx.sync_script_input_from_runtime();
    let expected = ctx.script_input.vk_flick_mm(1).trunc() as i64;
    assert!(expected > 0 && expected < 100);
    assert_eq!(read(&mut ctx, &[form, array, 1, op]), expected);
}

#[test]
fn excall_copy_from_can_read_its_local_or_main_native_stage() {
    use crate::native_vm::runtime::globals::ObjectState;
    use codes::{STAGE_ELM_OBJECT, elm_value::OBJECT_CREATE_COPY_FROM, excall_op};

    let mut ctx = context(None);
    let (excall, array, main) = (
        ctx.ids.form_global_excall as i32,
        ctx.ids.elm_array,
        ctx.ids.form_global_stage,
    );
    call(&mut ctx, &[excall, array, 1, excall_op::OP_4], 0, 0, &[]);
    let local = super::excall::tick_targets(&ctx).stage_form_id;
    for (owner, slot, name, x) in [
        (local, 39, "local-object", 320),
        (main, 5, "main-object", 640),
    ] {
        let st = ctx.globals.stage_forms.entry(owner).or_default();
        let front = st.object_lists.entry(1).or_default();
        if front.len() <= slot {
            front.resize_with(slot + 1, ObjectState::default);
        }
        let object = &mut front[slot];
        object.used = true;
        object.object_type = 1;
        object.file_name = Some(name.into());
        object.set_int_prop(&ctx.ids, ctx.ids.obj_x, x);
        object.runtime.prop_lists.f = vec![10, 20, 30];
    }

    for (selector, src_slot, dst_slot, name, x) in [
        (1, 39, 39, "local-object", 320),
        (0, 5, 7, "main-object", 640),
    ] {
        let src = Value::Element(vec![
            excall,
            array,
            selector,
            excall_op::FRONT,
            STAGE_ELM_OBJECT,
            array,
            src_slot,
        ]);
        call(
            &mut ctx,
            &[
                excall,
                excall_op::BACK,
                STAGE_ELM_OBJECT,
                array,
                dst_slot,
                OBJECT_CREATE_COPY_FROM,
            ],
            0,
            0,
            &[src],
        );
        let copy = &ctx.globals.stage_forms[&local].object_lists[&0][dst_slot as usize];
        assert_eq!(copy.file_name.as_deref(), Some(name));
        assert_eq!(copy.get_int_prop(&ctx.ids, ctx.ids.obj_x), x);
        assert_eq!(copy.runtime.prop_lists.f, vec![10, 20, 30]);
    }
}
