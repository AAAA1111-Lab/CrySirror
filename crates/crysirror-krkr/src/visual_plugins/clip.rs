// SPDX-License-Identifier: MPL-2.0
//! wamsoft/clipfile 9db86ce9f750e0beeffc7538bd063d08047f8b50.
//! Unsupported: storage URI registration, structural and tile edits.
use super::*;
use crysirror_image::clip::Document;
pub(super) struct Open {
    doc: Arc<Document>,
    edits: Vec<(i64, String, String)>,
    preview: Option<([u32; 2], Arc<[u8]>)>,
}
fn mode(c: i64) -> (i64, &'static str) {
    match c {
        1 => (25, "dark"),
        2 => (16, "mul "),
        3 => (23, "idiv"),
        4 | 5 => (15, "lbrn"),
        7 => (24, "lite"),
        8 => (17, "scrn"),
        9 | 10 => (21, "div "),
        11 | 12 => (14, "lddg"),
        14 => (18, "over"),
        15 => (20, "sLit"),
        16 => (19, "hLit"),
        21 => (26, "diff"),
        22 => (28, "smud"),
        _ => (13, "norm"),
    }
}
fn set(rt: &mut Rt, h: H, result: anyhow::Result<Document>) -> Result<()> {
    let ok = result.is_ok();
    let message = match result {
        Ok(d) => {
            let clips = &mut rt.host_mut().visuals.clips;
            if clips.len() >= 8 && !clips.contains_key(&h.0) {
                return Err(err("CLIP document limit"));
            }
            clips.insert(
                h.0,
                Open {
                    doc: Arc::new(d),
                    edits: vec![],
                    preview: None,
                },
            );
            String::new()
        }
        Err(e) => {
            rt.host_mut().visuals.clips.remove(&h.0);
            e.to_string()
        }
    };
    rt.set_object_member(h, "error", V::String(message));
    rt.set_resume_value(V::Integer(ok.into()));
    Ok(())
}
fn call(rt: &mut Rt, h: H, a: Vec<V>, op: &str) -> Result<V> {
    match op {
        "clearData" => {
            rt.host_mut().visuals.clips.remove(&h.0);
            rt.set_object_member(h, "error", V::String(String::new()));
            return Ok(V::Void);
        }
        "load" | "loadOctet" => {
            let data = if op == "load" {
                let path = text(&a, 0)?;
                match rt.read_storage_binary(&path, "") {
                    Ok(b) => b,
                    Err(e) => {
                        rt.host_mut().visuals.clips.remove(&h.0);
                        rt.set_object_member(h, "error", V::String(e.to_string()));
                        return Ok(V::Integer(0));
                    }
                }
            } else {
                let Some(V::Octet(b)) = a.into_iter().next() else {
                    return Err(err("CLIP requires an octet"));
                };
                b
            };
            return submit(rt, h, move |cancel| {
                cancel.check()?;
                let r = Document::parse(data.into());
                Ok(Box::new(move |rt: &mut Rt, h: H| set(rt, h, r)))
            });
        }
        _ => (),
    }
    let open = rt
        .host()
        .visuals
        .clips
        .get(&h.0)
        .ok_or_else(|| err("CLIP document not loaded"))?;
    let d = open.doc.clone();
    if op == "save" {
        let output = text(&a, 0)?;
        let changes = open.edits.clone();
        let preview = open.preview.clone();
        return submit(rt, h, move |cancel| {
            cancel.check()?;
            let png = preview
                .map(|([w, h], pixels)| {
                    crysirror_image::encode_png_pixels(w, h, &pixels).map(|bytes| (bytes, w, h))
                })
                .transpose()?;
            let bytes = d.edit(
                &changes,
                png.as_ref().map(|(b, w, h)| (b.as_slice(), *w, *h)),
            )?;
            Ok(Box::new(move |rt: &mut Rt, _: H| {
                crate::binary_stream::commit(rt, &output, &bytes)?;
                rt.set_resume_value(V::Integer(bytes.len() as i64));
                Ok(())
            }))
        });
    }
    if op == "setCanvasPreview" {
        let image = crate::province_ex::pixels(rt, obj(&a, 0)?, "CLIP preview")?;
        rt.host_mut()
            .visuals
            .clips
            .get_mut(&h.0)
            .ok_or_else(|| err("CLIP closed"))?
            .preview = Some(image);
        return Ok(V::Integer(1));
    }
    if op == "setLayerAttr" {
        let id = arg(&a, 0)?.to_integer()?;
        let attrs = obj(&a, 1)?;
        if !d.layers.iter().any(|l| l.id == id) {
            return Err(err("unknown CLIP layer id"));
        }
        let mut changes = vec![];
        for k in ["name", "visibility", "opacity", "composite", "clipping"] {
            let v = rt.object_member(attrs, k);
            if matches!(v, V::Void) {
                continue;
            }
            let n = if k == "name" {
                v.to_tjs_string()?
            } else {
                v.to_integer()?.to_string()
            };
            if n.len() > 4096 {
                return Err(err("CLIP attribute size"));
            }
            changes.push((id, k.into(), n));
        }
        let f = rt
            .host_mut()
            .visuals
            .clips
            .get_mut(&h.0)
            .ok_or_else(|| err("CLIP closed"))?;
        if changes.is_empty() || changes.len() + f.edits.len() > 4096 {
            return Err(err("unsupported or excessive CLIP edits"));
        }
        f.edits.extend(changes);
        return Ok(V::Integer(1));
    }
    let indices = |rt: &mut Rt, v: &[usize]| array(rt, v.iter().map(|&n| V::Integer(n as i64)));
    if op == "getRoots" {
        return Ok(indices(rt, &d.roots));
    }
    if op == "getPreviewPNG" {
        return Ok(d.preview.clone().map_or(V::Void, V::Octet));
    }
    if op == "getLayerIndexById" {
        let id = arg(&a, 0)?.to_integer()?;
        return Ok(V::Integer(
            d.layers
                .iter()
                .position(|l| l.id == id)
                .map_or(-1, |n| n as i64),
        ));
    }
    let [w, ht] = d.size.map(|n| n as i32);
    if matches!(
        op,
        "getLayerData" | "getLayerDataRaw" | "getLayerDataMask" | "getLayerRegion" | "getBlend"
    ) {
        let dest = obj(&a, 0)?;
        rt.host().layer(dest)?;
        let mut rect = [0, 0, w, ht];
        let mut m = match op {
            "getLayerDataRaw" => 0,
            "getLayerDataMask" => 1,
            _ => 2,
        };
        if op == "getLayerRegion" {
            for (j, n) in rect.iter_mut().enumerate() {
                *n = i32::try_from(arg(&a, 2 + j)?.to_integer()?).map_err(err)?;
            }
            if let Some(v) = a.get(6) {
                m = u8::try_from(v.to_integer()?).map_err(err)?;
            }
        }
        let (index, opacity, kind, visible, name) = if op == "getBlend" {
            (None, 255, 13, true, String::new())
        } else {
            let i = arg(&a, 1)?.to_integer()? as usize;
            let l = d.layers.get(i).ok_or_else(|| err("CLIP layer index"))?;
            (
                Some(i),
                if m == 1 {
                    255
                } else {
                    l.opacity as i64 * 255 / 256
                },
                if m == 1 { 13 } else { mode(l.composite).0 },
                l.visible,
                l.name.clone(),
            )
        };
        return submit(rt, dest, move |cancel| {
            let image = if let Some(i) = index {
                d.region(i, rect, m, &|| cancel.check())?
            } else {
                d.merged(&|| cancel.check())?
            };
            Ok(Box::new(move |rt: &mut Rt, h: H| {
                crate::psbfile_plugin::defer_rgba(rt, h, [image.width, image.height], image.rgba)?;
                let l = rt.host_mut().layer_mut(h)?;
                l.width = image.width.into();
                l.height = image.height.into();
                l.opacity = opacity;
                l.kind = kind;
                l.visible = visible;
                l.left = rect[0].into();
                l.top = rect[1].into();
                l.image_left = 0;
                l.image_top = 0;
                rt.set_object_member(h, "__lp_name", V::String(name));
                if index.is_none() {
                    rt.set_resume_value(V::Integer(1));
                }
                Ok(())
            }))
        });
    }
    let i = arg(&a, 0)?.to_integer()? as usize;
    let l = d.layers.get(i).ok_or_else(|| err("CLIP layer index"))?;
    match op {
        "getLayerName" => Ok(V::String(l.name.clone())),
        "getChildren" => Ok(indices(rt, &l.children)),
        "getLayerAttribute" => {
            let p = if a.get(1).is_some_and(V::is_truthy) {
                &l.mask
            } else {
                &l.image
            };
            let Some(p) = p else { return Ok(V::Void) };
            let fields = [
                ("width", p.size[0]),
                ("height", p.size[1]),
                ("cols", p.cols),
                ("rows", p.rows),
                ("color_mode", p.mode),
                ("num_channels", p.channels),
                ("bit_depth", p.bits),
                ("plane_bytes", p.plane_bytes),
                ("block_width", p.block[0]),
                ("block_height", p.block[1]),
            ]
            .map(|(k, n)| (k, V::Integer(n.into())));
            Ok(dict(rt, &fields))
        }
        "getLayerInfo" => {
            let (kind, key) = mode(l.composite);
            let kids = indices(rt, &l.children);
            let (w, h) = if l.folder & 1 != 0 {
                (0, 0)
            } else {
                (w as i64, ht as i64)
            };
            Ok(dict(
                rt,
                &[
                    ("name", V::String(l.name.clone())),
                    ("layer_id", V::Integer(l.id)),
                    (
                        "parent_index",
                        V::Integer(l.parent.map_or(-1, |n| n as i64)),
                    ),
                    ("children", kids),
                    ("left", V::Integer(0)),
                    ("top", V::Integer(0)),
                    ("width", V::Integer(w)),
                    ("height", V::Integer(h)),
                    ("right", V::Integer(w)),
                    ("bottom", V::Integer(h)),
                    ("opacity", V::Integer(l.opacity as i64 * 255 / 256)),
                    ("opacity_raw", V::Integer(l.opacity.into())),
                    ("visible", V::Integer(l.visible.into())),
                    ("clipping", V::Integer(l.clipping.into())),
                    ("layer_type_raw", V::Integer(l.kind)),
                    ("type", V::Integer(kind)),
                    ("blend_mode_key", V::String(key.into())),
                    ("composite", V::Integer(l.composite)),
                    ("folder", V::Integer(l.folder)),
                    ("is_group", V::Integer(l.folder & 1)),
                    ("collapsed", V::Integer(((l.folder & 16) != 0).into())),
                    ("is_filter", V::Integer(((l.kind & 4096) != 0).into())),
                    ("has_mask", V::Integer(((l.kind & 2) != 0).into())),
                ],
            ))
        }
        _ => Err(err("unsupported CLIP operation")),
    }
}
pub(crate) fn install(rt: &mut Rt) {
    for class in ["CLIP", "CLIPWriter"] {
        let ctor = rt.alloc_native_constructor(move |rt: &mut Rt, t: Option<H>, _| {
            let h = instance(rt, t, class);
            rt.set_object_member(h, "error", V::String(String::new()));
            let ops: &[&'static str] = if class == "CLIP" {
                &[
                    "load",
                    "loadOctet",
                    "clearData",
                    "getLayerName",
                    "getLayerInfo",
                    "getRoots",
                    "getChildren",
                    "getLayerIndexById",
                    "getLayerAttribute",
                    "getLayerData",
                    "getLayerDataRaw",
                    "getLayerDataMask",
                    "getLayerRegion",
                    "getBlend",
                    "getPreviewPNG",
                ]
            } else {
                &[
                    "load",
                    "save",
                    "clearData",
                    "setCanvasPreview",
                    "setLayerAttr",
                ]
            };
            for &op in ops {
                rt.register_object_native(h, op, move |rt: &mut Rt, t, a: Vec<V>| {
                    let h = this_of(rt, t, op)?;
                    call(rt, h, a, op)
                });
            }
            for k in [
                "width",
                "height",
                "resolution",
                "layer_count",
                "root_layer",
                "is_loaded",
                "external_count",
            ] {
                rt.register_object_native_property(
                    h,
                    k,
                    move |rt, t| {
                        let h = this_of(rt, t, k)?;
                        let Some(f) = rt.host().visuals.clips.get(&h.0) else {
                            return Ok(V::Integer(
                                if matches!(k, "is_loaded" | "resolution" | "external_count") {
                                    0
                                } else {
                                    -1
                                },
                            ));
                        };
                        let d = &f.doc;
                        Ok(match k {
                            "width" => V::Integer(d.size[0].into()),
                            "height" => V::Integer(d.size[1].into()),
                            "resolution" => V::Real(d.dpi),
                            "layer_count" => V::Integer(d.layers.len() as i64),
                            "root_layer" => V::Integer(d.root),
                            "external_count" => V::Integer(d.external_count as i64),
                            _ => V::Integer(1),
                        })
                    },
                    |_, _, _| Err(err("read-only CLIP property")),
                );
            }
            Ok(V::Object(h))
        });
        if class == "CLIP" {
            for (i, k) in ["image_mode_image", "image_mode_mask", "image_mode_masked"]
                .into_iter()
                .enumerate()
            {
                rt.set_object_member(ctor, k, V::Integer(i as i64));
            }
        }
        rt.add_object_class_info(ctor, class);
        rt.set_global_member(class, V::Object(ctor));
    }
}
