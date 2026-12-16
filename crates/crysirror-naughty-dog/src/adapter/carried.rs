// SPDX-License-Identifier: MPL-2.0
//! Visible handheld art for the verified right-hand, non-alternate process.
//! It follows an existing animated actor, not the HUD, a drop, or a model
//! guessed from the pickup spawner. No gameplay, ownership or hit logic.
use super::*;
use crate::{
    dc::Dc,
    mesh,
    skeleton::{self, Skeleton},
};
use crysirror_asset::interchange::glb::{Document, Node};
use glam::Mat4;
use serde_json::Value;

// 52996C (player), 1B56B4 (Soldier) register rightHand with an identity
// local transform through 1DA00. 1DFAC evaluates the *posed* alias.
const SOCKET: &str = "r_hand_prop_attachment";

#[derive(Debug, PartialEq)]
struct Look {
    rig: String,
    package: String,
    section: String,
}
#[derive(Default)]
pub(super) struct Props {
    looks: HashMap<u32, Look>,
    // A single uploaded asset per (carrier skeleton, look), and one
    // instance per (carrier entity, look), never one per head/body part.
    assets: HashMap<(u32, u32), Option<VfsPath>>,
    instances: HashMap<(u32, u32), Instance>,
}
struct Instance {
    id: u32,
    visible: bool,
}

impl Props {
    // Only the observed single-visual rig. The render attachment
    // test verifies its carried:root follows SOCKET, not the actor root.
    pub(super) fn previous_root_axis(&self, data: &crate::combat::CombatData, item: u32, leader: u32, axis: Option<glam::Vec3>) -> Option<glam::Vec3> {
        let &art = data.carried_art.get(&item)?;
        let visible = self.instances.get(&(leader, art))?.visible;
        if !visible || !data.carried_root_axis.contains(&item) || sid(&self.looks.get(&art)?.rig) != 0xfa45_dfc0 {
            return None;
        }
        axis?.try_normalize()
    }

    pub(super) fn begin(&mut self) {
        // Host assets are already released by Session::entities in begin().
        self.assets.clear();
        self.instances.clear();
    }

    // C6408: symbol 9DBF0022, linear 24-byte records keyed by +4. F57C0
    // takes the rig at +C. F6778 => 2EEBE8 resolves the sections from +10.
    // 16810 registers the +14 packages. The two one-section/one-package
    // records do not require a policy for multipart or alternate costumes.
    pub(super) fn catalogue(
        &mut self, bytes: &[u8], data: Option<&crate::combat::CombatData>, actors: &ArchiveMount,
    ) -> Result<()> {
        let mut dc = Dc::default();
        let module = dc.load(sid("looks"), bytes)?;
        let root = module
            .entries
            .iter()
            .find(|(k, _)| *k == 0x9dbf_0022)
            .context("ND look catalogue")?
            .1;
        let m = &dc.mem;
        let count = m.u32(root)?;
        ensure!(count <= 4096, "ND look count");
        let table = m.u32(root + 4)?;
        let name = |addr: u32| -> Result<String> {
            ensure!(addr <= u32::MAX - 4, "ND look name offset");
            let text = m.cstr(m.u32(addr)?)?;
            ensure!(
                !text.is_empty()
                    && text.len() <= 256
                    && text
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    && sid(&text) == m.u32(addr + 4)?,
                "ND look name"
            );
            Ok(text)
        };
        let single = |pos| -> Result<Option<String>> {
            let row = m.u32(pos)?;
            if row == 0 || m.u32(row)? != 1 {
                return Ok(None);
            }
            name(m.u32(row.checked_add(4).context("ND look list offset")?)?).map(Some)
        };
        let mut looks = HashMap::new();
        let mut registered = HashSet::new();
        for i in 0..count {
            let row = table
                .checked_add(i * 24)
                .filter(|p| *p <= u32::MAX - 24)
                .context("ND look row offset")?;
            registered.insert(m.u32(row + 4)?);
            // Restrict to the verified controller and attachment domain;
            // don't reinterpret multi-part equipment as this process.
            if m.u32(row + 12)? != 0xfa45_dfc0 {
                continue;
            }
            if let (Some(section), Some(package)) = (single(row + 16)?, single(row + 20)?) {
                let key = m.u32(row + 4)?;
                ensure!(sid(&name(row)?) == key, "ND look identity");
                looks.entry(key).or_insert(Look {
                    rig: name(row + 8)?,
                    package,
                    section,
                });
            }
        }
        // F6778 constructs a one-section list with the requested name
        // when C6408 found no catalogue row. F57C0 then reads the bank
        // from the registered foreground record (+40, payload +8).
        // Here that record is in an identically named actor package.
        // Only admit the existing one-rig domain: model() checks exact
        // section and nonzero palette identity before anything is uploaded.
        // An explicitly registered but unsupported look must not fall back.
        if let (Some(data), Some(rig)) = (data, looks.values().find(|l| l.rig == "pistol-base").map(|l| l.rig.clone())) {
            for (&key, name) in &data.carried_sections {
                if !registered.contains(&key) && actors.exists(&format!("{name}.pak")) {
                    looks.insert(key, Look { rig: rig.clone(), package: name.clone(), section: name.clone() });
                }
            }
        }
        self.looks = looks;
        Ok(())
    }
}

fn model(actors: &ArchiveMount, owner: &Skeleton, look: &Look, texture: u32) -> Result<Document> {
    let package = actors.open(&format!("{}.pak", look.package))?;
    let part = mesh::Loaded::read(package.as_ref(), PACKAGE_LIMIT)?;
    let mut meshes = scene::section_meshes(&part, &part.directory, &look.section)?;
    ensure!(
        meshes
            .iter()
            .any(|m| m.fragments.iter().any(|f| !f.triangles.is_empty())),
        "empty ND prop section"
    );
    let data = actors.open(&format!("{}.pak", look.rig))?;
    let base = mesh::Loaded::read(data.as_ref(), PACKAGE_LIMIT)?;
    let rig = skeleton::of_package(&base)?.context("ND prop hierarchy")?;
    let section = part
        .directory
        .items
        .iter()
        .find(|i| i.kind == "FOREGROUND_SECTION" && i.name == look.section)
        .context("ND prop section")?;
    ensure!(
        rig.animation_bank != 0 && rig.animation_bank == part.u32(section.payload_offset as usize + 8)?,
        "ND prop/rig palette mismatch"
    );
    scene::place_art_group(&mut meshes);
    let mut doc = scene::document_lit(
        &look.section,
        &meshes,
        package.as_ref(),
        &part.directory,
        texture,
        None,
        Some(&scene::Rig {
            skeleton: &rig,
            clips: &[],
        }),
    )?;
    // As in ProcessJournal, Scene::attach applies the socket DELTA. Bind
    // root to the owner's rest socket once and keep the child's names
    // distinct: follow() must not replace its own 'root' with the carrier.
    let bind = |s: &Skeleton, n: &str| -> Result<Mat4> {
        let i = s.names.iter().position(|x| x == n).context("ND prop socket")?;
        Ok(Mat4::from_cols_array(&s.inverse_bind[i]))
    };
    let local = bind(owner, SOCKET)?.inverse() * bind(&rig, "root")?;
    let (scale, rotation, translation) = local.to_scale_rotation_translation();
    ensure!(
        scale.is_finite() && rotation.is_finite() && translation.is_finite(),
        "invalid ND prop bind"
    );
    for node in &mut doc.nodes {
        node.name.insert_str(0, "carried:");
    }
    let mut carrier = Node::named("carried:mount");
    carrier.translation = translation.to_array();
    carrier.rotation = rotation.normalize().to_array();
    carrier.scale = scale.to_array();
    carrier.children = std::mem::take(&mut doc.roots);
    doc.roots.push(doc.nodes.len());
    doc.nodes.push(carrier);
    Ok(doc)
}

struct Carrier<'a> {
    owner: u32,
    leader: u32,
    rig: &'a Skeleton,
    look: u32,
    root: Value,
}

fn frame(ops: &[Value], leader: u32) -> Option<Value> {
    ops.iter()
        .rev()
        .find(|op| op["id"] == leader && op["op"] == "set_transform")
        .map(|op| op["transform"].clone())
}

fn frame_at(t: [f32; 3], r: [f32; 3]) -> Value {
    json!({"translation":t,"rotation_degrees":r,"scale":[1.,1.,1.]})
}

// BCAS20097 6C0430 and 1B1400 -> 23FD40 supply rightHand -> root in
// the drawn state. Do not infer other states from the existence of ammo.
// Stowed/left-hand and scripted overrides have different owners.
/// 1E34B0 places property E3DB0E62 at +20 in the birth data.
/// 1E33E8 resolves it before trying the archetype. 1CF7A8 keeps
/// the result at +6220, separately from the class skill at +8472.
/// Only 1B1400's carried visual is consumed here; no AI/shot changes.
pub(super) fn visual_item(
    data: &crate::combat::CombatData, spawn: &scene::SpawnerRecord,
    archetype: u32, has_soldier_birth: bool,
) -> Option<u32> {
    if spawn.properties.iter().any(|(k, _)| *k == 0x5c51_4121) {
        return None;
    }
    // Keep the existing birth gate for other classes. Flynn's initialized
    // +1D0 stance is explicitly overridden by the spawner's gunout record,
    // checked by carriers(), and 1F5A0C calls 1B56B4 for the same socket.
    if !has_soldier_birth && spawn.process_type != sid("Flynn") {
        return None;
    }
    let declared = spawn.properties.iter().find_map(|(key, value)| match (*key, value) {
        (0xe3db_0e62, Property::Sid(v)) => Some(*v),
        (0xe3db_0e62, Property::Str(v)) => Some(sid(v)),
        _ => None,
    });
    let selected = declared.filter(|id| *id != 0).and_then(|id| data.skills.get(&id))
        .or_else(|| data.npc_weapon(archetype)?.1)?;
    (selected.weapon != 0 && data.weapons.contains_key(&selected.weapon)).then_some(selected.weapon)
}

fn carriers<'a>(s: &'a Session, ops: &[Value]) -> Vec<Carrier<'a>> {
    let mut out = Vec::new();
    let Some(data) = s.stage.combat.as_ref() else {
        return out;
    };
    if s.movie_orders.video().is_some() || s.ui.is_some() {
        return out;
    }
    let controlled = |k| {
        !s.stage
            .animations
            .get(&k)
            .is_some_and(|a| a.owns_primary_skill(s.stage.now))
    };
    if let (Some(g), Some(p), Some(Some((rig, _)))) = (&s.game, &s.player, &s.player_rig)
        && !s.player_hidden
        && s.journal.is_none()
        && s.stage.player_health.value > 0.
        && p.controls
        && p.aiming == Some(false)
        && !g.rt.inner.holstered
        && controlled(sid("player"))
        && let (Some(leader), Some(item)) = (p.entity, g.rt.inner.current_weapon)
        && let Some(&look) = data.carried_art.get(&item)
    {
        let root = frame(ops, leader).unwrap_or_else(|| frame_at(p.position, [0., p.yaw.to_degrees(), 0.]));
        out.push(Carrier {
            owner: sid("player"),
            leader,
            rig,
            look,
            root,
        });
    }
    let mut seen = HashSet::new();
    for n in &s.npcs {
        if !n.gunout
            || !s.stage.visible.contains(&n.name)
            || s.stage.npc(n.name) != Some(false)
            || !controlled(n.name)
            || s.stage.rear_terminal.contains_key(&n.name)
            || seen.contains(&n.name)
        {
            continue;
        }
        let Some(agent) = s.stage.agents.get(n.name) else {
            continue;
        };
        if agent.defunct
            || agent.health <= 0.
            || agent.grappled
            || !agent.weapon_visible
            || agent.weapon_lowered
            || agent.anim_gunout == Some(false)
            || agent.bound.is_some()
        {
            continue;
        }
        let Some(spawn) = s.stage.spawners.get(&n.name) else { continue };
        let Some(item) = visual_item(data, spawn, agent.archetype, n.birth.is_some()) else { continue };
        let Some(&look) = data.carried_art.get(&item) else { continue };
        let Some(Some((rig, _))) = s.npc_rigs.get(&n.rig) else {
            continue;
        };
        let root = frame(ops, n.entity).or_else(|| {
            let (t, r) = World::locator(&s.stage, n.name)?;
            let (x, y, z) = glam::Quat::from_array(r).normalize().to_euler(glam::EulerRot::XYZ);
            Some(frame_at(t, [x.to_degrees(), y.to_degrees(), z.to_degrees()]))
        });
        if let Some(root) = root {
            seen.insert(n.name);
            out.push(Carrier {
                owner: n.name,
                leader: n.entity,
                rig,
                look,
                root,
            });
        }
    }
    out
}

impl NaughtyDogVm {
    pub(super) fn serve_props(&self, host: &mut dyn HostServices, s: &mut Session, w: &mut Vec<Value>) -> Result<()> {
        if s.carried.looks.is_empty() {
            return Ok(());
        }
        // Move the registry, not the rigs or world. Missing/malformed
        // optional art is reported once, never fatal to the game script.
        let mut props = std::mem::take(&mut s.carried);
        let mut next = s.next_model;
        let mut created = vec![];
        let mut notes = vec![];
        let mut visible = HashSet::new();
        for c in carriers(s, w) {
            let Some(look) = props.looks.get(&c.look) else { continue };
            let key = (c.leader, c.look);
            let instance = if let Some(v) = props.instances.get_mut(&key) {
                v
            } else {
                let asset = props.assets.entry((c.rig.hash, c.look)).or_insert_with(|| {
                    let mut upload = || -> Result<VfsPath> {
                        let model = model(&s.actors, c.rig, look, MAX_TEXTURE)?;
                        let bytes = model.to_glb()?;
                        ensure!(bytes.len() <= MODEL_LIMIT, "ND carried GLB too large");
                        next += 1;
                        Ok(host.upload_model(self.client, 0x4e44_0000 + next, &bytes)?)
                    };
                    match upload() {
                        Ok(v) => Some(v),
                        Err(e) => {
                            notes.push(format!("carried {}: {e:#}", look.section));
                            None
                        }
                    }
                });
                let Some(asset) = asset.as_ref() else { continue };
                next += 1;
                let id = 0x100 + next;
                let label = format!("carried:{}:{:08x}", look.section, c.owner);
                w.push(json!({"op":"spawn","entity":{"id":id,"name":label,"transform":c.root,
                    "geometry":{"kind":"scene","asset":asset.relative()}}}));
                w.push(
                    json!({"op":"set_animation","id":id,"animation":{"follow":c.leader,"attach":SOCKET,"layers":[]}}),
                );
                if std::env::var_os("ND_TRACE_CARRIED").is_some() {
                    eprintln!(
                        "nd-carried t={:.3} owner={:08x} leader={} prop={id} art={:08x} rig={:08x}",
                        s.stage.now, c.owner, c.leader, c.look, c.rig.hash
                    );
                }
                created.push((id, asset.clone()));
                props.instances.entry(key).or_insert(Instance { id, visible: true })
            };
            visible.insert(key);
            w.push(json!({"op":"set_transform","id":instance.id,"transform":c.root}));
        }
        for (key, inst) in &mut props.instances {
            let shown = visible.contains(key);
            if inst.visible != shown {
                w.push(json!({"op":"set_visible","id":inst.id,"visible":shown}));
                inst.visible = shown;
            }
        }
        s.carried = props;
        s.next_model = next;
        s.entities.extend(created);
        for note in notes {
            s.stage.log(note);
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "runtime"))]
pub(super) fn check_installed(data: &ArchiveMount, actors: &ArchiveMount) -> Result<()> {
    use crysirror_asset::{anim, pbr::load_geometry};
    let dc = |k: &str| read_all(data.open(k)?.as_ref(), PACKAGE_LIMIT);
    let combat = crate::combat::CombatData::parse(&[("weapons", &dc("weapons.bin")?), ("ai", &dc("ai.bin")?)])?;
    let mut props = Props::default();
    props.catalogue(&dc("looks.bin")?, Some(&combat), actors)?;
    assert!(!combat.carried_art.contains_key(&0x7819_5970));
    let load = |base: &str| mesh::Loaded::read(actors.open(&format!("{base}.pak"))?.as_ref(), PACKAGE_LIMIT);
    let convert = |doc: &Document| load_geometry(&doc.to_glb()?, |_| anyhow::bail!("external path"));
    // Exact two on-screen owner states observed on the boxcar route.
    for (item, art, owner, bank, name, time) in [
        (
            0xfa98_d21c,
            0x0346_43b1,
            "proto",
            "proto",
            "run-gunout-1p1h-aim-target",
            0.176,
        ),
        (
            0xf7db_f4c5,
            0x3960_11bb,
            "npc-normal-base",
            "anim-soldier",
            "sol-run-combat-p-a",
            0.592,
        ),
        (
            0x931b_163f,
            0xb578_f2b2,
            "flynn-base",
            "anim-flynn",
            "fln-gunout-run-fw",
            0.176,
        ),
    ] {
        assert_eq!(combat.carried_art.get(&item), Some(&art));
        if item == 0xf7db_f4c5 {
            assert!(combat.carried_root_axis.contains(&item));
            let axis = Some(glam::Vec3::Z);
            assert_eq!(props.previous_root_axis(&combat, item, 1, axis), None);
            props.instances.insert((1,art), Instance {id: 2, visible:true});
            assert_eq!(props.previous_root_axis(&combat, item, 1, axis), axis);
            assert_eq!(props.previous_root_axis(&combat, item, 3, axis), None);
            props.instances.get_mut(&(1,art)).unwrap().visible = false;
            assert_eq!(props.previous_root_axis(&combat, item, 1, axis), None);
        }
        let look = props.looks.get(&art).context("look registration")?;
        assert_eq!(sid(&look.rig), 0xfa45_dfc0);
        assert_eq!(sid(&look.package), art);
        assert_eq!(sid(&look.section), art);
        let rig = skeleton::of_package(&load(owner)?)?.context("actor rig")?;
        let source = load(bank)?;
        let (_, at) = crate::anim::items(&source)
            .find(|(n, _)| *n == name)
            .context("owner clip")?;
        ensure!(crate::anim::controller_clip_binds(&source, at, &rig)?, "wrong clip rig");
        let clip = crate::anim::decode(&source, at, name, rig.animated)?;
        let lib = scene::animation_library(&scene::Rig {
            skeleton: &rig,
            clips: &[clip],
        });
        let carrier = convert(&lib)?;
        let socket = carrier.nodes.iter().position(|n| n.name == SOCKET).context("alias")?;
        let doc = model(actors, &rig, look, 96)?;
        let textured = doc
            .meshes
            .iter()
            .flat_map(|(_, ps)| ps)
            .filter(|p| {
                !p.indices.is_empty()
                    && !p.joints.is_empty()
                    && p.uvs.len() == p.positions.len()
                    && p.material
                        .and_then(|i| doc.materials.get(i))
                        .and_then(|m| m.base_color_texture)
                        .and_then(|i| doc.images.get(i))
                        .is_some_and(|(b, _)| !b.is_empty())
            })
            .count();
        let prop = convert(&doc)?;
        let root = prop
            .nodes
            .iter()
            .position(|n| n.name == "carried:root")
            .context("carried root")?;
        assert!(
            !prop.skins.is_empty() && textured > 0,
            "no skinned & textured triangles {art:08x}"
        );
        let mut first = None;
        let mut delta = 0.0f32;
        for t in [0., time] {
            let pose = anim::local_pose(&carrier, &[(&carrier.animations[0], t, 1.)]);
            let mut item = anim::local_pose(&prop, &[]);
            anim::follow(&prop, &mut item, &carrier, &pose);
            anim::attach(&prop, &mut item, &carrier, &pose, SOCKET);
            let hand = anim::global_pose(&carrier, &pose)[socket];
            let mounted = anim::global_pose(&prop, &item)[root];
            delta = delta.max(
                (hand - mounted)
                    .to_cols_array()
                    .into_iter()
                    .map(f32::abs)
                    .fold(0., f32::max),
            );
            if let Some(old) = first {
                assert!(!mounted.abs_diff_eq(old, 0.0001), "static attachment");
            }
            first = Some(mounted);
        }
        eprintln!(
            "light carried art={art:08x} skin={} textured={textured} max_matrix_error={delta}",
            prop.skins.len()
        );
        assert!(delta < 0.0001, "{art:08x} socket/child transform mismatch: {delta}");
    }
    Ok(())
}
