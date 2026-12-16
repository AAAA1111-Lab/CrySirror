// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::player_bindings::string_array;

#[derive(Clone)]
pub(super) struct Property {
    pub name: String,
    pub uid: u32,
    pub kind: i32,
    pub value: sbs::Value,
    pub texture: Option<i32>,
    internal_type: i32,
    label: String,
    group: String,
    condition: String,
    pub cached: bool,
    min: f32,
    max: f32,
    step: f32,
    options: Vec<(i32, String)>,
    components: Vec<String>,
}
fn width(kind: i32) -> usize {
    match kind {
        2 => 2,
        3 | 5 => 3,
        4 | 6 => 4,
        _ => 1,
    }
}
impl Property {
    pub(super) fn read(f: &Fields) -> R<Self> {
        let name = f
            .string("name")
            .ok_or_else(|| host("unnamed Substance input"))?
            .to_owned();
        let kind = f.int("type").unwrap_or(-1) as i32;
        let v = f
            .fields("value")
            .ok_or_else(|| host("missing Substance value"))?;
        let nums = (0..width(kind))
            .map(|i| v.float(&format!("scalar[{i}]")).unwrap_or_default() as f32)
            .collect::<Vec<_>>();
        let value = match kind {
            0 => sbs::Value::Bool(nums[0] != 0.),
            1..=6 => sbs::Value::Float(nums),
            7 => sbs::Value::Int(vec![nums[0] as i32]),
            8 | 9 => sbs::Value::String(v.string("stringvalue").unwrap_or_default().to_owned()),
            _ => return Err(host(format!("unsupported Substance input type {kind}"))),
        };
        let options = f
            .array("enumValues")
            .unwrap_or_default()
            .iter()
            .filter_map(|v| {
                let Field::Struct(f) = v else { return None };
                Some((f.int("value")? as i32, f.string("text")?.to_owned()))
            })
            .collect();
        let components = f
            .array("componentLabels")
            .unwrap_or_default()
            .iter()
            .filter_map(|v| {
                if let Field::String(s) = v {
                    Some(s.clone())
                } else {
                    None
                }
            })
            .collect();
        let s = |k| f.string(k).unwrap_or_default().to_owned();
        let num = |k| f.float(k).unwrap_or_default() as f32;
        Ok(Self {
            name,
            kind,
            value,
            texture: None,
            options,
            components,
            uid: f.int("internalIdentifier").unwrap_or(0) as u32,
            internal_type: f.int("internalType").unwrap_or(0) as i32,
            label: s("label"),
            group: s("group"),
            condition: s("visibleIf"),
            cached: false,
            min: num("minimum"),
            max: num("maximum"),
            step: num("step"),
        })
    }
    fn scalar(&self) -> R<f32> {
        match &self.value {
            sbs::Value::Float(f) => Ok(f[0]),
            sbs::Value::Int(i) => Ok(i[0] as f32),
            sbs::Value::Bool(b) => Ok(u8::from(*b) as f32),
            _ => Err(host("expected numeric Substance property")),
        }
    }
    fn vector(&self) -> R<[f32; 4]> {
        let sbs::Value::Float(f) = &self.value else {
            return Err(host("expected Substance color/vector"));
        };
        let mut v = [0.; 4];
        if self.kind == 5 {
            v[3] = 1.
        }
        v[..f.len()].copy_from_slice(f);
        Ok(v)
    }
}

fn descriptions(e: &Engine, vm: &mut Runtime, properties: &[Property]) -> R<Value> {
    let ty = e.managed_type(vm, "UnityEngine.ProceduralPropertyDescription")?;
    let mut objects = Vec::new();
    let _scope = e.scope();
    for p in properties {
        let obj = vm.new_object(&ty)?;
        e.keep(vm, &Value::Object(obj))?;
        for (key, s) in [("name", &p.name), ("label", &p.label), ("group", &p.group)] {
            let string = vm.string(s)?;
            vm.set_field(obj, key, Value::Object(string))?;
        }
        vm.set_field(obj, "type", Value::I32(p.kind))?;
        vm.set_field(obj, "hasRange", Value::I32(i32::from(p.max > p.min)))?;
        for (key, val) in [("minimum", p.min), ("maximum", p.max), ("step", p.step)] {
            vm.set_field(obj, key, Value::F32(val))?;
        }
        let options = string_array(vm, p.options.iter().map(|x| x.1.clone()))?;
        vm.set_field(obj, "enumOptions", options)?;
        let labels = string_array(vm, p.components.iter().cloned())?;
        vm.set_field(obj, "componentLabels", labels)?;
        objects.push(Value::Object(obj));
    }
    Ok(Value::Object(vm.new_array(ty, objects)?))
}

// Single scalar references and comparisons. Never treat an unparsed condition as true.
fn visible(inputs: &[Property], expr: &str) -> R<bool> {
    let expr = expr.trim();
    if expr.is_empty() {
        return Ok(true);
    }
    let operand = |s: &str| -> R<f32> {
        let s = s.trim();
        if let Ok(n) = s.parse() {
            return Ok(n);
        }
        let name = s
            .strip_prefix("input[")
            .and_then(|v| v.strip_suffix(']'))
            .unwrap_or(s)
            .trim_matches('"');
        inputs
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| host(format!("unsupported Substance visibleIf: {expr}")))?
            .scalar()
    };
    for op in ["==", "!=", ">=", "<=", ">", "<"] {
        if let Some((l, r)) = expr.split_once(op) {
            let (x, y) = (operand(l)?, operand(r)?);
            return Ok(match op {
                "==" => x == y,
                "!=" => x != y,
                ">=" => x >= y,
                "<=" => x <= y,
                ">" => x > y,
                _ => x < y,
            });
        }
    }
    if let Some(rest) = expr.strip_prefix('!') {
        return Ok(operand(rest)? == 0.);
    }
    Ok(operand(expr)? != 0.)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
        .replace('\t', "&#9;")
}
pub(super) fn preset(properties: &[Property]) -> String {
    use std::fmt::Write;
    let mut xml = String::from("<sbspresets formatversion=\"1.1\" count=\"1\"><sbspreset>");
    for p in properties.iter().filter(|p| p.kind != 8) {
        let v = match &p.value {
            sbs::Value::Bool(b) => i32::from(*b).to_string(),
            sbs::Value::Float(v) => v.iter().map(f32::to_string).collect::<Vec<_>>().join(","),
            sbs::Value::Int(v) => v[0].to_string(),
            sbs::Value::String(s) => escape(s),
        };
        write!(
            xml,
            r#"<presetinput identifier="{}" uid="{}" type="{}" value="{}"/>"#,
            escape(&p.name),
            p.uid,
            p.internal_type,
            v
        )
        .unwrap();
    }
    xml.push_str("</sbspreset></sbspresets>");
    xml
}
fn apply_preset(properties: &mut Vec<Property>, xml: &str) -> R<()> {
    let doc = roxmltree::Document::parse(xml).map_err(|err| host(err.to_string()))?;
    let root = doc
        .descendants()
        .find(|n| n.has_tag_name("sbspreset"))
        .ok_or_else(|| host("missing sbspreset"))?;
    let mut next = properties.clone();
    for row in root.children().filter(|n| n.has_tag_name("presetinput")) {
        let uid = row.attribute("uid").and_then(|s| s.parse::<u32>().ok());
        let p = next
            .iter_mut()
            .find(|p| {
                row.attribute("identifier")
                    .map_or(uid == Some(p.uid), |s| s == p.name)
            })
            .ok_or_else(|| host("unknown Substance preset input"))?;
        let s = row
            .attribute("value")
            .ok_or_else(|| host("missing preset value"))?;
        let bad = || host(format!("bad preset input {}", p.name));
        p.value = match p.kind {
            0 => sbs::Value::Bool(match s {
                "0" | "false" => false,
                "1" | "true" => true,
                _ => return Err(bad()),
            }),
            1..=6 => {
                let v = s
                    .split(',')
                    .map(|s| s.trim().parse::<f32>().map_err(|_| bad()))
                    .collect::<R<Vec<_>>>()?;
                if v.len() != width(p.kind) {
                    return Err(bad());
                }
                sbs::Value::Float(v)
            }
            7 => sbs::Value::Int(vec![s.parse().map_err(|_| bad())?]),
            9 => sbs::Value::String(s.to_owned()),
            _ => return Err(bad()),
        };
    }
    *properties = next;
    Ok(())
}

pub(super) fn install_properties(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        MAT,
        &["GetProceduralPropertyDescriptions"],
        0,
        false,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let inputs = e.gfx()?.substance.get(id)?.inputs.clone();
            Ok(Some(descriptions(e, vm, &inputs)?))
        },
    );
    on(vm, e, MAT, &["get_preset"], 0, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        e.string(vm, &preset(&e.gfx()?.substance.get(id)?.inputs))
    });
    on(vm, e, MAT, &["set_preset"], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let mut g = e.gfx()?;
        let m = g.substance.get_mut(id)?;
        if m.graph.is_none() {
            return Err(host("frozen Substance material"));
        }
        apply_preset(&mut m.inputs, &text(vm, &a[1])?)?;
        m.disk.changed = true;
        m.instance = None;
        drop(g);
        request(e, id, false)?;
        Ok(None)
    });
    for method in [
        "HasProceduralProperty",
        "IsProceduralPropertyVisible",
        "IsProceduralPropertyCached",
        "CacheProceduralProperty",
        "GetProceduralBoolean",
        "SetProceduralBoolean",
        "GetProceduralFloat",
        "SetProceduralFloat",
        "GetProceduralString",
        "SetProceduralString",
        "GetProceduralEnum",
        "SetProceduralEnum",
        "GetProceduralTexture",
        "SetProceduralTexture",
        "INTERNAL_CALL_GetProceduralColor",
        "INTERNAL_CALL_SetProceduralColor",
        "INTERNAL_CALL_GetProceduralVector",
        "INTERNAL_CALL_SetProceduralVector",
    ] {
        let name = method.trim_start_matches("INTERNAL_CALL_");
        let internal = method != name;
        let set = name.starts_with("Set") || name == "CacheProceduralProperty";
        on(
            vm,
            e,
            MAT,
            &[method],
            if internal {
                3
            } else if set {
                2
            } else {
                1
            },
            internal,
            move |e, vm, a| {
                let id = e.world()?.id(&a[0])?;
                let key = text(vm, &a[1])?;
                let mut g = e.gfx()?;
                let m = g.substance.get_mut(id)?;
                let index = m.inputs.iter().position(|p| p.name == key);
                if name == "HasProceduralProperty" {
                    return Ok(boolean(index.is_some()));
                }
                let index =
                    index.ok_or_else(|| host(format!("unknown Substance property {key}")))?;
                if name == "IsProceduralPropertyVisible" {
                    return Ok(boolean(visible(&m.inputs, &m.inputs[index].condition)?));
                }
                let p = &mut m.inputs[index];
                if name == "IsProceduralPropertyCached" {
                    return Ok(boolean(p.cached));
                }
                if set && m.graph.is_none() {
                    return Err(host("frozen Substance material"));
                }
                if name == "CacheProceduralProperty" {
                    p.cached = bool_arg(&a[2])?;
                    if !p.cached {
                        m.instance = None
                    }
                    return Ok(None);
                }
                if set {
                    m.disk.changed = true;
                }
                if set && !p.cached {
                    m.instance = None
                }
                match (name, p.kind) {
                    ("GetProceduralBoolean", 0) => return Ok(boolean(p.scalar()? != 0.)),
                    ("SetProceduralBoolean", 0) => p.value = sbs::Value::Bool(bool_arg(&a[2])?),
                    ("GetProceduralFloat", 1) => return Ok(Some(Value::F32(p.scalar()?))),
                    ("SetProceduralFloat", 1) => p.value = sbs::Value::Float(vec![f32_arg(&a[2])?]),
                    ("GetProceduralEnum", 7) => {
                        if let sbs::Value::Int(v) = &p.value {
                            return Ok(Some(Value::I32(v[0])));
                        }
                    }
                    ("SetProceduralEnum", 7) => p.value = sbs::Value::Int(vec![a[2].as_i32()?]),
                    ("GetProceduralString", 9) => {
                        if let sbs::Value::String(s) = &p.value {
                            return e.string(vm, s);
                        }
                    }
                    ("SetProceduralString", 9) => p.value = sbs::Value::String(text(vm, &a[2])?),
                    ("GetProceduralTexture", 8) => {
                        return Ok(Some(e.world()?.wrapper_opt(p.texture)));
                    }
                    ("SetProceduralTexture", 8) => {
                        p.texture = if a[2].is_null() {
                            None
                        } else {
                            Some(e.world()?.id(&a[2])?)
                        }
                    }
                    ("GetProceduralColor", 5 | 6) => e.layouts.put_color(vm, &a[2], p.vector()?)?,
                    ("GetProceduralVector", 2..=4) => {
                        e.layouts.put_vec4(vm, &a[2], p.vector()?.into())?
                    }
                    ("SetProceduralColor", 5 | 6) => {
                        p.value =
                            sbs::Value::Float(e.layouts.color(vm, &a[2])?[..width(p.kind)].to_vec())
                    }
                    ("SetProceduralVector", 2..=4) => {
                        p.value = sbs::Value::Float(
                            e.layouts.vec4(vm, &a[2])?.to_array()[..width(p.kind)].to_vec(),
                        )
                    }
                    _ => {
                        return Err(host(format!(
                            "Substance type {} does not match {name} for {key}",
                            p.kind
                        )));
                    }
                }
                Ok(None)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn prop(kind: i32, name: &str) -> Property {
        let mut f = Fields::default();
        props::set_field(&mut f, "type", Field::Int(kind.into()));
        props::set_field(&mut f, "name", Field::String(name.into()));
        props::set_field(&mut f, "value.scalar[0]", Field::Float(1.0));
        props::set_field(
            &mut f,
            "value.stringvalue",
            Field::String("岩&水\n\"edge\"".into()),
        );
        Property::read(&f).unwrap()
    }

    #[test]
    fn typed_preset_rolls_back_bad_vector_and_preserves_escaped_strings() {
        let mut inputs = vec![
            prop(0, "enabled"),
            prop(2, "uv"),
            prop(5, "rgb"),
            prop(7, "select"),
            prop(9, "text"),
        ];
        let xml = preset(&inputs);
        let bad = r#"<sbspreset><presetinput identifier="enabled" value="0"/><presetinput identifier="uv" value="1"/></sbspreset>"#;
        assert!(apply_preset(&mut inputs, bad).is_err());
        assert_eq!(inputs[0].value, sbs::Value::Bool(true));
        for input in &mut inputs {
            input.value = sbs::Value::String(String::new())
        }
        apply_preset(&mut inputs, &xml).unwrap();
        assert_eq!(inputs[1].value, sbs::Value::Float(vec![1., 0.]));
        assert_eq!(inputs[2].vector().unwrap(), [1., 0., 0., 1.]);
        assert_eq!(inputs[3].value, sbs::Value::Int(vec![1]));
        assert_eq!(
            inputs[4].value,
            sbs::Value::String("岩&水\n\"edge\"".into())
        );
        assert!(visible(&inputs, "input[\"select\"] == 1").unwrap());
        inputs[3].value = sbs::Value::Int(vec![4]);
        assert!(!visible(&inputs, "input[\"select\"] == 1").unwrap());
        assert!(visible(&inputs, "missing > 1").is_err());
    }
}
