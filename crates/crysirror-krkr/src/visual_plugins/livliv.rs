// SPDX-License-Identifier: MPL-2.0
//! wamsoft/krkrlivliv 167b98e4, LivLivPlayer.cpp. Character image data
//! remains immutable across clones. Pose and visibility belong to each player.
use super::*;
use crysirror_puppet::livliv::{ACTIONS, Model, Player};
fn properties(rt: &mut Rt, h: H, k: &str) -> Result<V> {
    let Some(p) = rt.host().visuals.livliv.get(&h.0) else {
        return Ok(match k {
            "name" | "author" | "license" | "licenseText" | "expression" => {
                V::String(String::new())
            }
            "layers" | "toggles" | "expressions" | "actions" => array(rt, []),
            _ => V::Integer(0),
        });
    };
    let m = p.model.clone();
    Ok(match k {
        "loaded" => V::Integer(1),
        "name" => V::String(m.name.clone()),
        "author" => V::String(m.author.clone()),
        "license" => V::String(m.license.clone()),
        "licenseText" => V::String(m.terms.clone()),
        "width" => V::Integer(m.size[0] as i64),
        "height" => V::Integer(m.size[1] as i64),
        "expression" => V::String(p.expression.clone()),
        "acting" => V::Integer(p.acting().into()),
        "actions" => array(rt, ACTIONS.map(|s| V::String(s.into()))),
        "expressions" | "layers" | "toggles" => {
            let mut rows = Vec::new();
            match k {
                "expressions" => {
                    for (id, label) in &m.expressions {
                        rows.push(vec![
                            ("id", V::String(id.clone())),
                            ("label", V::String(label.clone())),
                        ]);
                    }
                }
                "layers" => {
                    for l in &m.layers {
                        rows.push(vec![
                            ("id", V::String(l.id.clone())),
                            ("name", V::String(l.name.clone())),
                            ("visible", V::Integer((!p.hidden.contains(&l.id)).into())),
                        ]);
                    }
                }
                _ => {
                    for (id, group, label, _) in &m.toggles {
                        rows.push(vec![
                            ("id", V::String(id.clone())),
                            ("label", V::String(label.clone())),
                            ("group", V::String(group.clone())),
                            ("on", V::Integer(p.toggles[id].into())),
                        ]);
                    }
                }
            }
            let values = rows.iter().map(|f| dict(rt, f)).collect::<Vec<_>>();
            array(rt, values)
        }
        _ => return Err(err("unknown LivLiv property")),
    })
}
fn call(rt: &mut Rt, h: H, a: &[V], op: &str) -> Result<V> {
    let n = |i| -> Result<f32> { Ok(num(a, i)? as f32) };
    let opt = |i, d| {
        if matches!(a.get(i), None | Some(V::Void)) {
            Ok(d)
        } else {
            n(i)
        }
    };
    let mode = |i: usize| -> Result<bool> {
        match a.get(i) {
            None | Some(V::Void) => Ok(false),
            Some(v) => match v.to_tjs_string()?.as_str() {
                "whole" => Ok(true),
                "frame" => Ok(false),
                _ => Err(err("unsupported LivLiv fit mode")),
            },
        }
    };
    match op {
        "available" => {
            return Ok(V::Integer(
                rt.host().loaded_plugins.contains("krkrgles.dll").into(),
            ));
        }
        "load" => {
            let path = text(a, 0)?;
            let source = rt.host().storage()?.model_source(&path).map_err(err)?;
            let lang = rt.object_member(h, "language").to_tjs_string()?;
            return submit(rt, h, move |cancel| {
                let (mut files, bytes) = Files::open(source, "model.json", cancel)?;
                let model = Arc::new(Model::load(&bytes, &lang, |name| files.texture(name))?);
                Ok(Box::new(move |rt: &mut Rt, h: H| {
                    let players = &mut rt.host_mut().visuals.livliv;
                    if players.len() >= 32 && !players.contains_key(&h.0) {
                        return Err(err("LivLiv player limit"));
                    }
                    players.insert(h.0, Player::new(model));
                    rt.set_object_member(h, "storage", V::String(path));
                    Ok(())
                }))
            });
        }
        "clear" => {
            rt.host_mut().visuals.livliv.remove(&h.0);
            rt.set_object_member(h, "storage", V::String(String::new()));
            return Ok(V::Void);
        }
        "clone" => {
            let players = &rt.host().visuals.livliv;
            if players.len() >= 32 {
                return Err(err("LivLiv player limit"));
            }
            let src = players.get(&h.0).ok_or_else(|| err("no model"))?;
            let (model, tuning, scale) = (src.model.clone(), src.tuning.clone(), src.physics_scale);
            let result = rt.construct(rt.global_member("LivLivPlayer"), vec![])?;
            let dest = result
                .object_handle()
                .ok_or_else(|| err("LivLiv clone failed"))?;
            rt.host_mut()
                .visuals
                .livliv
                .insert(dest.0, {
                    // The original copies the tuning to the clone.
                    let mut p = Player::new(model);
                    (p.tuning, p.physics_scale) = (tuning, scale);
                    p
                });
            for k in ["storage", "language"] {
                rt.set_object_member(dest, k, rt.object_member(h, k));
            }
            return Ok(result);
        }
        "render" => {
            let Some((_, size)) = crate::gles::active(rt) else {
                return Ok(V::Integer(0));
            };
            let Some(p) = rt.host().visuals.livliv.get(&h.0) else {
                return Ok(V::Integer(0));
            };
            let frame = p.frame(size).map_err(err)?;
            let textures = p.model.textures.clone();
            publish(rt, frame, textures)?;
            return Ok(V::Integer(1));
        }
        _ => (),
    }
    let Some(p) = rt.host_mut().visuals.livliv.get_mut(&h.0) else {
        return if op == "progress" || op == "resetPhysics" {
            Ok(V::Void)
        } else {
            Err(err("LivLiv model not loaded"))
        };
    };
    match op {
        "getFrame" => {
            let [l, t, r, b] = p.bounds(mode(0)?);
            let fields = [("left", l), ("top", t), ("width", r - l), ("height", b - t)]
                .map(|(k, v)| (k, V::Real(v.into())));
            return Ok(dict(rt, &fields));
        }
        "fit" => p.fit([n(0)?, n(1)?, n(2)?, n(3)?], mode(4)?).map_err(err)?,
        "setMove" => p.movement = [n(0)?, n(1)?, opt(2, 1.)?],
        "setMatrix" => p.matrix = [n(0)?, n(3)?, n(1)?, n(4)?, n(2)?, n(5)?],
        "progress" => p.advance(n(0)?),
        "setParameter" | "getParameter" | "getShownParameter" => {
            let key = text(a, 0)?;
            if !p.params.contains_key(&key) {
                return Err(err("unknown LivLiv parameter"));
            }
            if op == "setParameter" {
                p.params.insert(key, n(1)?);
            } else {
                return Ok(V::Real(if op == "getParameter" {
                    p.params[&key]
                } else {
                    p.shown(&key)
                } as f64));
            }
        }
        "setMouth" => {
            p.params.insert("mouthOpen".into(), n(0)?.clamp(0., 1.));
            p.params.insert("vowel".into(), opt(1, 0.)?.clamp(-1., 1.));
        }
        "lookAt" | "lookAway" => {
            let [x, y] = if op == "lookAt" {
                [n(0)?, n(1)?]
            } else {
                [0., 0.]
            };
            p.params.insert("eyeBallX".into(), x.clamp(-1., 1.));
            p.params.insert("eyeBallY".into(), y.clamp(-1., 1.));
        }
        "setExpression" => {
            let id = if matches!(a.first(), None | Some(V::Void)) {
                String::new()
            } else {
                text(a, 0)?
            };
            if !id.is_empty() && !p.model.expressions.iter().any(|e| e.0 == id) {
                return Ok(V::Integer(0));
            }
            p.expression = id;
            p.weight = opt(1, 1.)?.clamp(0., 1.);
            if a.get(3).is_some_and(V::is_truthy) {
                p.blink();
            }
            return Ok(V::Integer(1));
        }
        "setToggle" => {
            return Ok(V::Integer(
                p.set_toggle(&text(a, 0)?, arg(a, 1)?.is_truthy()).into(),
            ));
        }
        "setLayerVisible" => {
            let id = text(a, 0)?;
            if !p.model.layers.iter().any(|l| l.id == id) {
                return Err(err("unknown LivLiv layer"));
            }
            if arg(a, 1)?.is_truthy() {
                p.hidden.remove(&id);
            } else {
                p.hidden.insert(id);
            }
        }
        "act" => return Ok(V::Integer(p.act(&text(a, 0)?, opt(1, 1.)?).into())),
        "resetPhysics" => p.reset_physics(),
        "setTuning" => {
            let v = match a.get(1) {
                None | Some(V::Void) => f64::NAN,
                Some(v) => v.to_real()?,
            };
            return Ok(V::Integer(p.set_tuning(&text(a, 0)?, v).into()));
        }
        "getTuning" => {
            return Ok(match p.tuning(&text(a, 0)?) {
                Some(v) if v >= 0. => V::Real(v),
                _ => V::Void,
            });
        }
        "blink" => p.blink(),
        "hitTest" => {
            let ids = p.hits([n(0)?, n(1)?]);
            return Ok(array(rt, ids.into_iter().map(V::String)));
        }
        "prepare" | "restoreTextures" => {
            for t in &p.model.textures {
                t.validate().map_err(err)?;
            }
            p.frame([1, 1]).and_then(|f| f.validate()).map_err(err)?;
        }
        _ => return Err(err("unknown LivLiv operation")),
    }
    Ok(V::Void)
}
pub(crate) fn install(rt: &mut Rt) {
    let class = rt.alloc_native_constructor(|rt: &mut Rt, t: Option<H>, _| {
        let h = instance(rt, t, "LivLivPlayer");
        rt.set_object_member(h, "language", V::String("ja".into()));
        rt.set_object_member(h, "storage", V::String(String::new()));
        for k in [
            "loaded",
            "name",
            "author",
            "license",
            "licenseText",
            "width",
            "height",
            "expression",
            "acting",
            "actions",
            "expressions",
            "layers",
            "toggles",
        ] {
            rt.register_object_native_property(
                h,
                k,
                move |rt, t| {
                    let h = this_of(rt, t, k)?;
                    properties(rt, h, k)
                },
                |_, _, _| Err(err("read-only LivLiv property")),
            );
        }
        rt.register_object_native_property(
            h,
            "physicsScale",
            |rt, t| {
                let h = this_of(rt, t, "physicsScale")?;
                Ok(rt.host().visuals.livliv.get(&h.0).map_or(V::Real(0.), |p| V::Real(p.physics_scale)))
            },
            |rt, t, v| {
                let h = this_of(rt, t, "physicsScale")?;
                let v = v.to_real()?;
                let p = rt.host_mut().visuals.livliv.get_mut(&h.0).ok_or_else(|| err("no LivLiv model"))?;
                p.physics_scale = v;
                Ok(())
            },
        );
        for k in ["idle", "away"] {
            rt.register_object_native_property(
                h,
                k,
                move |rt, t| {
                    let h = this_of(rt, t, k)?;
                    Ok(V::Integer(
                        rt.host()
                            .visuals
                            .livliv
                            .get(&h.0)
                            .is_some_and(|p| if k == "idle" { p.idle } else { p.away })
                            .into(),
                    ))
                },
                move |rt, t, v| {
                    let h = this_of(rt, t, k)?;
                    let p = rt
                        .host_mut()
                        .visuals
                        .livliv
                        .get_mut(&h.0)
                        .ok_or_else(|| err("no LivLiv model"))?;
                    if k == "idle" {
                        p.idle = v.is_truthy();
                    } else {
                        p.away = v.is_truthy();
                    }
                    Ok(())
                },
            );
        }
        for op in [
            "available",
            "load",
            "clear",
            "clone",
            "getFrame",
            "fit",
            "setMove",
            "setMatrix",
            "progress",
            "render",
            "setParameter",
            "getParameter",
            "getShownParameter",
            "setMouth",
            "lookAt",
            "lookAway",
            "setExpression",
            "setToggle",
            "setLayerVisible",
            "act",
            "blink",
            "hitTest",
            "prepare",
            "restoreTextures",
            "resetPhysics",
            "setTuning",
            "getTuning",
        ] {
            rt.register_object_native(h, op, move |rt: &mut Rt, t, a: Vec<V>| {
                let h = this_of(rt, t, op)?;
                call(rt, h, &a, op)
            });
        }
        Ok(V::Object(h))
    });
    rt.add_object_class_info(class, "LivLivPlayer");
    rt.set_global_member("LivLivPlayer", V::Object(class));
}
