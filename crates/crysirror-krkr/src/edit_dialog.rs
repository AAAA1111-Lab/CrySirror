// SPDX-License-Identifier: MPL-2.0
//! WIN32Dialog templates (wtnbgo/win32dialog d2c94f61) over engine-owned modal widgets.
//! The script handles native command IDs and constructs its own result.
use crate::natives::{Rt, this_of};
use crysirror_core::{
    service::{EngineQuery, HostServices},
    state::ClientId,
};
use crysirror_scene::ui::{UiEvent, WidgetSpec, WidgetTextAction, WidgetTextActionKind};
use crysirror_tjs2::{
    Result, TjsError,
    runtime::{ObjectHandle, Variant},
};
use serde_json::json;

struct Control {
    id: i64,
    widget: u32,
    rect: [f32; 4],
    field: bool,
    interactive: bool,
    slider: bool,
    readonly: bool,
    enabled: bool,
    radio: bool,
    group: i32,
    choice: bool,
    items: Vec<String>,
    selected: i64,
    checked: i64,
    serial: u32,
}
pub(crate) struct Prompt {
    root: u32,
    pub owner: ObjectHandle,
    controls: Vec<Control>,
    default: i64,
    phase: Phase,
    closed: Option<i64>,
}
enum Phase {
    Init,
    Waiting,
    Callback,
}

pub(crate) fn store_part(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant> {
    let part = this_of(rt, this, "dialog template part")?;
    let data = args[0]
        .object_handle()
        .ok_or_else(|| TjsError::runtime("dialog template dictionary required"))?;
    let copy = rt.alloc_dictionary_object();
    for name in [
        "windowClass",
        "id",
        "title",
        "style",
        "x",
        "y",
        "cx",
        "cy",
        "exStyle",
        "pointsize",
        "typeface",
    ] {
        rt.set_object_member(copy, name, rt.object_member(data, name));
    }
    rt.set_object_member(part, "__templatePart", Variant::Object(copy));
    Ok(Variant::Void)
}

pub(crate) fn make_template(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant> {
    let owner = this_of(rt, this, "WIN32Dialog.makeTemplate")?;
    let parts = args
        .iter()
        .map(|arg| {
            arg.object_handle()
                .map(|h| rt.object_member(h, "__templatePart"))
                .unwrap_or_default()
        })
        .collect();
    let parts = rt.alloc_array_object(parts);
    rt.set_object_member(owner, "__hasDialogTemplate", Variant::Object(parts));
    Ok(Variant::Void)
}

fn item_key(id: i64) -> String {
    format!("__editText{id}")
}

pub(crate) fn set_item_text(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant> {
    let owner = this_of(rt, this, "WIN32Dialog.setItemText")?;
    let id = args[0].to_integer()?;
    let text = args[1].to_tjs_string()?;
    if let Some(widget) = control(rt, owner, id).map(|c| c.widget) {
        rt.host_mut()
            .ui_op(json!({"op":"set_text","id":widget,"text":text}));
    }
    rt.set_object_member(owner, &item_key(id), Variant::String(text));
    Ok(Variant::Void)
}

fn control(rt: &mut Rt, owner: ObjectHandle, id: i64) -> Option<&mut Control> {
    rt.host_mut()
        .input_prompt
        .as_mut()
        .filter(|p| p.owner == owner)?
        .controls
        .iter_mut()
        .find(|c| c.id == id)
}
pub(crate) fn item(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
    name: &str,
) -> Result<Variant> {
    let owner = this_of(rt, this, "WIN32Dialog")?;
    let id = args[0].to_integer()?;
    if name == "getItemID" {
        return Ok(Variant::Integer(
            rt.host()
                .input_prompt
                .as_ref()
                .filter(|p| p.owner == owner)
                .and_then(|p| p.controls.iter().find(|c| i64::from(c.widget) == id))
                .map_or(0, |c| c.id),
        ));
    }
    if name == "setItemInt" {
        return set_item_text(rt, this, args);
    }
    if name == "getItemInt" {
        return Ok(Variant::Integer(
            rt.object_member(owner, &item_key(id)).to_integer()?,
        ));
    }
    let Some(c) = control(rt, owner, id) else {
        return Ok(Variant::Integer(0));
    };
    let widget = c.widget;
    let op = match name {
        "isExistentItem" => return Ok(Variant::Integer(1)),
        "getItem" => return Ok(Variant::Integer(i64::from(widget))),
        "getItemEnabled" => return Ok(Variant::Integer(i64::from(c.enabled))),
        "setItemFocus" if c.enabled && !c.readonly && c.interactive => {
            json!({"op":"focus","id":widget})
        }
        "setItemEnabled" => {
            c.enabled = args[1].is_truthy();
            json!({"op":"set_enabled","id":widget,"enabled":c.enabled})
        }
        "setItemPos" | "setItemSize" => {
            let at = if name == "setItemPos" { 0 } else { 2 };
            for j in 0..2 {
                c.rect[at + j] = args[j + 1]
                    .to_integer()?
                    .clamp(if at == 0 { -65535 } else { 1 }, 65535)
                    as f32;
            }
            json!({"op":"set_rect","id":widget,"rect":c.rect})
        }
        _ => {
            if let Some(i) = ["getItemLeft", "getItemTop", "getItemWidth", "getItemHeight"]
                .iter()
                .position(|&key| key == name)
            {
                return Ok(Variant::Integer(c.rect[i].round() as i64));
            }
            return Ok(Variant::Void);
        }
    };
    rt.host_mut().ui_op(op);
    Ok(Variant::Void)
}

pub(crate) fn send_item_message(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant> {
    let owner = this_of(rt, this, "WIN32Dialog.sendItemMessage")?;
    let id = args[0].to_integer()?;
    let msg = args[1].to_integer()?;
    let wp = args
        .get(2)
        .map(Variant::to_integer)
        .transpose()?
        .unwrap_or(0);
    let Some(c) = control(rt, owner, id) else {
        return Ok(Variant::Integer(0));
    };
    let widget = c.widget;
    let mut result = 0;
    let op = match msg {
        0xe1 if c.slider => return Ok(Variant::Integer(c.checked)),
        0xe0 if c.slider => {
            result = c.checked;
            c.checked = wp.clamp(0, 100);
            json!({"op":"set_value","id":widget,"value":c.checked as f32/100.})
        }
        0xb1 if c.field && c.enabled && !c.readonly => {
            let end = args
                .get(3)
                .map(Variant::to_integer)
                .transpose()?
                .unwrap_or(0);
            json!({"op":"set_text_selection","id":widget,"start":wp,"end":end})
        }
        0xf0 | 0xf2 => return Ok(Variant::Integer(c.checked)),
        0xf1 => {
            c.checked = wp.clamp(0, 2);
            json!({"op":"set_value","id":widget,"value":if c.checked==0{0}else{1}})
        }
        0x143 | 0x180 if c.choice => {
            if c.items.len() >= 4096 {
                return Err(TjsError::runtime("dialog list limit"));
            }
            let text = args
                .get(3)
                .map(Variant::to_tjs_string)
                .transpose()?
                .unwrap_or_default();
            c.items.push(text);
            return Ok(Variant::Integer(c.items.len() as i64 - 1));
        }
        0x146 | 0x18b => return Ok(Variant::Integer(c.items.len() as i64)),
        0x147 | 0x188 => return Ok(Variant::Integer(c.selected)),
        0x187 => return Ok(Variant::Integer(i64::from(wp == c.selected))),
        0x14e | 0x186 | 0x14b | 0x184 if c.choice => {
            if matches!(msg, 0x14b | 0x184) {
                c.items.clear();
            }
            c.selected = if (0..c.items.len() as i64).contains(&wp) {
                wp
            } else {
                -1
            };
            result = c.selected;
            let text = c.items.get(result as usize).cloned().unwrap_or_default();
            rt.set_object_member(owner, &item_key(id), Variant::String(text.clone()));
            json!({"op":"set_text","id":widget,"text":text})
        }
        _ => return Ok(Variant::Integer(0)),
    };
    rt.host_mut().ui_op(op);
    Ok(Variant::Integer(result))
}

pub(crate) fn get_item_text(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant> {
    let owner = this_of(rt, this, "WIN32Dialog.getItemText")?;
    Ok(Variant::String(
        rt.object_member(owner, &item_key(args[0].to_integer()?))
            .to_tjs_string()?,
    ))
}

pub(crate) fn close_template(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant> {
    let owner = this_of(rt, this, "WIN32Dialog.close")?;
    if let Some(p) = rt
        .host_mut()
        .input_prompt
        .as_mut()
        .filter(|p| p.owner == owner)
    {
        p.closed = Some(args[0].to_integer()?);
    }
    Ok(Variant::Void)
}

pub(crate) fn open_template(rt: &mut Rt, owner: ObjectHandle) -> Result<Variant> {
    if !rt.host().can_suspend || rt.host().input_prompt.is_some() {
        return Err(TjsError::runtime("dialog requires a free modal scope"));
    }
    let parts = rt
        .object_member(owner, "__hasDialogTemplate")
        .object_handle()
        .and_then(|h| rt.array_elements(h))
        .unwrap_or_default();
    let Some(header) = parts.first().and_then(Variant::object_handle) else {
        return Err(TjsError::runtime("missing dialog header"));
    };
    if parts.len() > 257 {
        return Err(TjsError::runtime("dialog control limit"));
    }
    let serial = rt.host().dialog_serial % 16383 + 1;
    let root = 0x6e00_0000 + serial * 512;
    let [cw, ch] = rt.host().canvas.map(|v| v as f32);
    let number = |h, key: &str| {
        rt.object_member(h, key)
            .to_integer()
            .map(|v| v.clamp(-32768, 32767) as f32)
    };
    let units = number(header, "cx")? > 0. && number(header, "cy")? > 0.;
    let [w, h] = if units {
        [number(header, "cx")? * 2., number(header, "cy")? * 2. + 34.]
    } else {
        [640., 204f32.max(40. + parts.len() as f32 * 34.)]
    };
    let scale = (cw / (w + 40.))
        .min(ch / (h + 36.))
        .min((cw / 1280.).clamp(1., 1.5));
    let (x, y) = if units
        && rt.object_member(header, "style").to_integer()? & 0x800 == 0
        && (number(header, "x")? != 0. || number(header, "y")? != 0.)
    {
        (
            (number(header, "x")? * 2. * scale).clamp(0., (cw - w * scale).max(0.)),
            (number(header, "y")? * 2. * scale).clamp(0., (ch - h * scale).max(0.)),
        )
    } else {
        ((cw - w * scale) / 2., (ch - h * scale) / 2.)
    };
    let font = &rt.host().font;
    let size = (18. * scale).round().clamp(8., 32.) as u16;
    let title = rt.object_member(header, "title").to_tjs_string()?;
    let mut ops = vec![
        json!({"op":"put","widget":{"id":root,"rect":[0,0,cw,ch],"color":[0,0,0,115],"modal":true,"z":20000,"keyboard_focusable":false,
        "key_events":[{"buttons":crysirror_core::service::buttons::ESCAPE,"event":"cancel"}]}}),
        json!({"op":"put","widget":{"id":root+1,"parent":root,"rect":[x,y,w*scale,h*scale],"color":[246,247,250,255],"clip_children":true,"keyboard_focusable":false}}),
        json!({"op":"put","widget":{"id":root+2,"parent":root+1,"kind":"label","rect":[0,0,w*scale,30.*scale],"text":title,"font":font,"text_size":size,
            "text_inset":[6,3],"text_color":[255,255,255,255],"color":[44,53,68,255],"keyboard_focusable":false}}),
    ];
    let mut controls = Vec::new();
    let mut group = 0;
    let mut focus = None;
    let mut default = 1;
    let mut initial = Vec::new();
    let mut row = 0;
    for (index, part) in parts[1..].iter().enumerate() {
        let c = part
            .object_handle()
            .ok_or_else(|| TjsError::runtime("missing control"))?;
        let id = rt.object_member(c, "id").to_integer()?;
        let class = rt
            .object_member(c, "windowClass")
            .to_tjs_string()?
            .to_ascii_lowercase();
        let text = rt.object_member(c, "title").to_tjs_string()?;
        let style = rt.object_member(c, "style").to_integer()?;
        if style & 0x20000 != 0 {
            group += 1;
        }
        let button = matches!(class.as_str(), "128" | "button");
        let radio = button && matches!(style & 15, 4 | 9);
        let choice = matches!(class.as_str(), "131" | "listbox" | "133" | "combobox");
        let kind = match class.as_str() {
            "128" | "button" if style & 15 == 7 => "label",
            "128" | "button" if radio || matches!(style & 15, 2 | 3 | 5 | 6) => "toggle",
            "128" | "button" | "131" | "listbox" | "133" | "combobox" => "button",
            "129" | "edit" | "richedit" | "richedit20w" | "richedit50w" => "text_field",
            "130" | "static" | "msctls_progress32" => "label",
            "132" | "scrollbar" | "msctls_trackbar32" => "slider",
            _ => {
                return Err(TjsError::runtime(format!(
                    "unsupported dialog class {class}"
                )));
            }
        };
        if button && style & 15 == 1 {
            default = id;
        }
        let mut rect = if number(c, "cx")? > 0. && number(c, "cy")? > 0. {
            [
                number(c, "x")? * 2.,
                number(c, "y")? * 2. + 32.,
                number(c, "cx")? * 2.,
                number(c, "cy")? * 2.,
            ]
        } else if button && matches!(id, 1 | 2) {
            [if id == 1 { 508. } else { 384. }, h - 56., 114., 38.]
        } else {
            let y = if parts.len() <= 5
                && kind == "text_field"
                && row <= 1
                && !controls.iter().any(|c: &Control| c.field)
            {
                88.
            } else {
                40. + row as f32 * 34.
            };
            row = if y == 88. { 3 } else { row + 1 };
            [18., y, 604., 32.]
        };
        rect = rect.map(|n| n * scale);
        let widget = root + 3 + index as u32;
        let enabled = style & 0x08000000 == 0;
        let field = kind == "text_field";
        let readonly = field && style & 0x800 != 0;
        if enabled
            && !readonly
            && kind != "label"
            && (focus.is_none()
                || field
                    && !controls
                        .iter()
                        .any(|c: &Control| c.field && c.enabled && !c.readonly))
        {
            focus = Some(widget);
        }
        let color = match kind {
            "text_field" => [255, 255, 255, 255],
            "label" => [246, 247, 250, 255],
            _ => [211, 226, 243, 255],
        };
        ops.push(json!({"op":"put","widget":{"id":widget,"parent":root+1,"kind":kind,"rect":rect,
            "font":font,"text":text,"text_color":[24,31,41,255],"text_size":size,"text_inset":[6,3],
            "enabled":enabled,"keyboard_focusable":kind!="label" && !readonly,"keyboard_activation":matches!(kind,"button"|"toggle"),
            "read_only":readonly,"password":field && style&0x20!=0,"multiline":field && style&4!=0,"max_length":65536,
            "color":color,"slider_axis":if kind=="slider" && style&1!=0 {"vertical"}else{"horizontal"}}}));
        initial.push((id, text));
        controls.push(Control {
            id,
            widget,
            rect,
            field,
            interactive: kind != "label",
            slider: kind == "slider",
            readonly,
            enabled,
            radio,
            group,
            choice,
            items: vec![],
            selected: -1,
            checked: 0,
            serial: 0,
        });
    }
    for (id, text) in initial {
        rt.set_object_member(owner, &item_key(id), Variant::String(text));
    }
    let host = rt.host_mut();
    host.dialog_serial = serial;
    for op in ops {
        host.ui_op(op);
    }
    if let Some(id) = focus {
        host.ui_op(json!({"op":"focus","id":id}));
    }
    host.input_prompt = Some(Prompt {
        root,
        owner,
        controls,
        default,
        phase: Phase::Init,
        closed: None,
    });
    rt.request_suspend();
    Ok(Variant::Void)
}

pub(crate) fn poll(
    rt: &mut Rt,
    host: &mut dyn HostServices,
    client: ClientId,
) -> anyhow::Result<bool> {
    let Some(prompt) = &rt.host().input_prompt else {
        return Ok(true);
    };
    let (root, owner, default) = (prompt.root, prompt.owner, prompt.default);
    match prompt.phase {
        Phase::Init => return dispatch(rt, owner, "onInit", 0x110, 0),
        Phase::Callback if rt.is_suspended() => return Ok(true),
        Phase::Callback => return finish_command(rt),
        Phase::Waiting => {}
    }
    let events: Vec<UiEvent> =
        serde_json::from_slice(&host.query_engine(client, EngineQuery::UiSubtreeEvents(root))?)?;
    let mut button = if std::mem::take(&mut rt.host_mut().user_close_pending)
        || events.iter().any(|e| e.kind == "cancel")
    {
        Some(2)
    } else {
        None
    };
    let mut ops = vec![];
    let mut values = vec![];
    let controls = &mut rt.host_mut().input_prompt.as_mut().unwrap().controls;
    let mut radio = None;
    for c in controls.iter_mut() {
        if c.field && !c.readonly && c.enabled {
            let key: Option<WidgetTextAction> = serde_json::from_slice(
                &host.query_engine(client, EngineQuery::UiTextAction(c.widget))?,
            )?;
            if let Some(k) = key.filter(|k| k.serial != c.serial) {
                c.serial = k.serial;
                if k.kind == WidgetTextActionKind::Cancel {
                    button = Some(2);
                }
                if k.kind == WidgetTextActionKind::Submit && button.is_none() {
                    button = Some(default);
                }
            }
        }
        if button.is_none()
            && c.interactive
            && !c.field
            && let Some(e) = events.iter().find(|e| {
                e.widget.id == c.widget && matches!(e.kind.as_str(), "activate" | "change")
            })
        {
            button = Some(c.id);
            if e.kind == "change" {
                c.checked = if c.slider {
                    (e.value * 100.).round() as i64
                } else {
                    i64::from(c.radio || e.value > 0.5)
                };
                if c.radio {
                    radio = Some((c.group, c.widget));
                }
            }
            if c.choice && !c.items.is_empty() {
                c.selected = (c.selected + 1) % c.items.len() as i64;
                let text = c.items[c.selected as usize].clone();
                values.push((c.id, text.clone()));
                ops.push(json!({"op":"set_text","id":c.widget,"text":text}));
                button = Some((c.id & 65535) | (1 << 16));
            }
        }
    }
    let Some(button) = button else {
        return Ok(false);
    };
    for c in controls {
        if let Some((group, id)) = radio
            && c.radio
            && c.group == group
        {
            c.checked = i64::from(c.widget == id);
            ops.push(json!({"op":"set_value","id":c.widget,"value":c.checked}));
        }
        if c.field {
            let field: WidgetSpec = serde_json::from_slice(
                &host.query_engine(client, EngineQuery::UiWidget(c.widget))?,
            )?;
            values.push((c.id, field.text));
        }
    }
    for op in ops {
        rt.host_mut().ui_op(op);
    }
    for (id, value) in values {
        rt.set_object_member(owner, &item_key(id), Variant::String(value));
    }
    dispatch(rt, owner, "onCommand", 0x111, button)
}

fn dispatch(
    rt: &mut Rt,
    owner: ObjectHandle,
    method: &str,
    message: i64,
    wparam: i64,
) -> anyhow::Result<bool> {
    // A script handler may itself call a suspending native. Keep the original
    // open() stack parked until that handler has finished and chosen a result.
    rt.park_suspended_call()?;
    rt.host_mut().input_prompt.as_mut().unwrap().phase = Phase::Callback;
    rt.call_object_method(
        owner,
        method,
        vec![
            Variant::Integer(message),
            Variant::Integer(wparam),
            Variant::Integer(0),
        ],
    )?;
    if rt.is_suspended() {
        return Ok(true);
    }
    finish_command(rt)
}

fn finish_command(rt: &mut Rt) -> anyhow::Result<bool> {
    let prompt = rt.host().input_prompt.as_ref().unwrap();
    let (root, closed) = (prompt.root, prompt.closed);
    if let Some(result) = closed {
        // Shared UI may have consumed the key-down before VM input routing.
        // A still-held Escape must not also back out of the save/load page.
        rt.host_mut().prompt_release_mask |= crysirror_core::service::buttons::ESCAPE
            | crysirror_core::service::buttons::ENTER
            | crysirror_core::service::buttons::SPACE;
        rt.host_mut().ui_op(json!({"op":"remove","id":root}));
        rt.host_mut().input_prompt = None;
        rt.restore_parked_call(Variant::Integer(result))?;
        Ok(true)
    } else {
        rt.host_mut().input_prompt.as_mut().unwrap().phase = Phase::Waiting;
        rt.restore_parked_call(Variant::Void)?;
        Ok(false)
    }
}
