// SPDX-License-Identifier: MPL-2.0
//! Unity 2017 native classes 184–186. The graph evaluator only sees input
//! snapshots. The player thread owns PPtrs, wrapper identity and publication.
use super::{material, on, props};
use crate::{
    managed::{Fields, Value as Field},
    native::{
        Engine, R, Shared, anyhow_err,
        assets::Source,
        gfx::Pixels,
        host, loader,
        math::{bool_arg, boolean, f32_arg},
        text,
    },
};
use crysirror_dotnet::clr::{Runtime, Value};
use crysirror_substance as sbs;
use crysirror_tasks::{Task, TaskPool};
use std::{collections::HashMap, sync::Arc};

mod cache;
mod properties;
use properties::*;
const MAT: &str = "UnityEngine.ProceduralMaterial";
const TEX: &str = "UnityEngine.ProceduralTexture";

#[derive(Default)]
pub(crate) struct State {
    materials: HashMap<i32, Material>,
    owners: HashMap<i32, i32>,
    queue: Option<TaskPool>,
    processors: Option<(i32, Arc<rayon::ThreadPool>)>,
}
impl State {
    pub(crate) fn forget(&mut self, id: i32) {
        if let Some(m) = self.materials.remove(&id) {
            for t in m.outputs {
                self.owners.remove(&t.id);
            }
        }
        if let Some(owner) = self.owners.remove(&id)
            && let Some(m) = self.materials.get_mut(&owner)
        {
            m.outputs.retain(|o| o.id != id);
            m.job = None;
        }
    }
    fn pool(&mut self, mode: i32) -> R<Arc<rayon::ThreadPool>> {
        if let Some((n, pool)) = &self.processors
            && *n == mode
        {
            return Ok(pool.clone());
        }
        let total = std::thread::available_parallelism().map_or(1, usize::from);
        let n = match mode {
            1 => 1,
            2 => total.div_ceil(2),
            3 => total,
            _ => return Err(host("unsupported Substance processor mode")),
        };
        let pool = Arc::new(
            rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .thread_name(|i| format!("substance-{i}"))
                .build()
                .map_err(|e| host(e.to_string()))?,
        );
        self.processors = Some((mode, pool.clone()));
        Ok(pool)
    }
    fn get(&self, id: i32) -> R<&Material> {
        self.materials
            .get(&id)
            .ok_or_else(|| host("ProceduralMaterial has no loaded source"))
    }
    fn get_mut(&mut self, id: i32) -> R<&mut Material> {
        self.materials
            .get_mut(&id)
            .ok_or_else(|| host("ProceduralMaterial has no loaded source"))
    }
}

#[derive(Clone)]
struct Output {
    id: i32,
    uid: u32,
    name: String,
    kind: i32,
    format: i32,
    alpha: Option<(u32, bool, bool)>,
}
struct Material {
    disk: cache::Disk,
    frozen: bool,
    graph: Option<Arc<sbs::Graph>>,
    outputs: Vec<Output>,
    inputs: Vec<Property>,
    loading: i32,
    rate: i32,
    readable: bool,
    mipmaps: bool,
    cache: i32,
    instance: Option<Cache>,
    job: Option<Task<Rendered>>,
    queued: bool,
    last_time: Option<f64>,
}
type Cache = (sbs::Renderer, sbs::Instance);
struct Rendered {
    cache: Cache,
    images: Vec<(i32, Pixels)>,
}

fn resolve(e: &Engine, vm: &mut Runtime, file: usize, ptr: crate::PPtr) -> R<i32> {
    let value = loader::load_pptr(e, vm, file, ptr)?;
    e.world()?.id(&value)
}

// SubstanceArchive has no public UnityEngine wrapper in the player.
fn source(e: &Engine, file: usize, f: &Fields) -> R<Option<Arc<sbs::Graph>>> {
    let Some(p) = f.pptr("m_SubstancePackage").filter(|p| !p.is_null()) else {
        return Ok(None);
    };
    let data = {
        let mut files = e.files()?;
        let file = files
            .resolve(file, p.file_id)
            .map_err(anyhow_err)?
            .ok_or_else(|| host("missing Substance archive dependency"))?;
        let src = Source {
            file,
            path_id: p.path_id,
        };
        let info = files.info(src).map_err(anyhow_err)?;
        if info.class_id != 184 {
            return Err(host("expected SubstanceArchive"));
        }
        files.decode_live(src, &info).map_err(anyhow_err)?
    };
    let Some(Field::Bytes(bytes)) = data.get("m_PackageData") else {
        return Err(host("missing SubstanceArchive.m_PackageData"));
    };
    let pkg =
        sbs::Package::from_bytes(bytes).map_err(|err| host(format!("SubstanceArchive: {err}")))?;
    let name = f.string("m_PrototypeName").unwrap_or_default();
    let single = pkg.graphs().len() == 1;
    let mut matches = pkg.into_graphs().into_iter().filter(|g| {
        single
            || (!name.is_empty()
                && (g.identifier().as_deref() == Some(name)
                    || g.path()
                        .rsplit('/')
                        .next()
                        .and_then(|s| s.strip_suffix(".sbsasm"))
                        == Some(name)))
    });
    let graph = matches
        .next()
        .ok_or_else(|| host(format!("missing Substance graph {name}")))?;
    if matches.next().is_some() {
        return Err(host(format!("ambiguous Substance graph {name}")));
    }
    Ok(Some(Arc::new(graph)))
}

fn baked(f: &Fields) -> R<Option<Pixels>> {
    let Some(Field::Bytes(data)) = f.get("m_BakedData") else {
        return Ok(None);
    };
    if data.is_empty() {
        return Ok(None);
    }
    let t = f
        .fields("m_BakedParameters")
        .ok_or_else(|| host("missing baked texture parameters"))?;
    let img = crate::texture::decode(&crate::classes::Texture2D {
        name: f.string("m_Name").unwrap_or_default().to_owned(),
        width: t.int("width").unwrap_or(0) as u32,
        height: t.int("height").unwrap_or(0) as u32,
        format: t.int("textureFormat").unwrap_or(0) as i32,
        mipmap: t.int("mipLevels").unwrap_or(1) > 1,
        image_count: 1,
        filter_mode: 1,
        wrap_mode: 0,
        data: data.clone(),
    })
    .map_err(anyhow_err)?;
    Ok(Some(Pixels {
        width: img.width,
        height: img.height,
        rgba: img.rgba.into(),
        revision: 0,
    }))
}

fn describe(id: i32, f: &Fields) -> R<Output> {
    let uid = |key| {
        u32::try_from(f.int(key).unwrap_or(-1))
            .map_err(|_| host(format!("invalid Substance {key}")))
    };
    let alpha = if f.int("m_AlphaSourceUID").is_some_and(|v| v != 0 && v != -1) {
        Some((
            uid("m_AlphaSourceUID")?,
            f.bool("AlphaSourceIsGrayscale").unwrap_or(false),
            f.bool("m_AlphaSourceIsInverted").unwrap_or(false),
        ))
    } else {
        None
    };
    let fmt = ["m_BakedParameters", "m_TextureParameters"]
        .iter()
        .filter_map(|k| f.fields(k)?.int("textureFormat"))
        .find(|v| *v > 0)
        .unwrap_or(4);
    Ok(Output {
        id,
        uid: uid("m_SubstanceTextureUID")?,
        name: f.string("m_Name").unwrap_or_default().to_owned(),
        kind: f.int("Type").unwrap_or_default() as i32,
        format: fmt as i32,
        alpha,
    })
}

pub(crate) fn loaded(e: &Engine, vm: &mut Runtime, id: i32, class: i32) -> R<()> {
    let (f, file) = material::asset_fields(e, id)?;
    let file = file.ok_or_else(|| host("Substance asset has no source file"))?;
    if class == 186 {
        if let Some(p) = baked(&f)? {
            let mips = f
                .fields("m_BakedParameters")
                .and_then(|p| p.int("mipLevels"))
                .unwrap_or(1)
                > 1;
            publish(e, vec![(id, p)], false, mips)?;
        }
        if let Some(p) = f.pptr("m_SubstanceMaterial").filter(|p| !p.is_null()) {
            // The loader registers both ends before walking cyclic references.
            resolve(e, vm, file, p)?;
        }
        return Ok(());
    }
    let loading = f.int("m_LoadingBehavior").unwrap_or(0) as i32;
    let graph = if loading == 3 {
        None
    } else {
        source(e, file, &f)?
    };
    let mut outputs = Vec::new();
    for ptr in f.array("m_Textures").unwrap_or_default() {
        let Field::PPtr(p) = ptr else {
            return Err(host("invalid ProceduralTexture reference"));
        };
        if p.is_null() {
            continue;
        }
        let tid = resolve(e, vm, file, *p)?;
        if e.world()?.obj(tid)?.class != 186 {
            return Err(host("invalid Substance output class"));
        }
        outputs.push(props::with_fields(e, tid, |f, _| describe(tid, f))??);
    }
    let mut inputs = Vec::new();
    for field in f.array("m_Inputs").unwrap_or_default() {
        let Field::Struct(row) = field else {
            return Err(host("invalid Substance input"));
        };
        let mut prop = Property::read(row)?;
        if let Some(p) = row
            .fields("value")
            .and_then(|v| v.pptr("texture"))
            .filter(|p| !p.is_null())
        {
            prop.texture = Some(resolve(e, vm, file, p)?);
        }
        inputs.push(prop);
    }
    let mut disk = cache::Disk::key(&f, &inputs, &outputs);
    let mipmaps = f.bool("m_GenerateMipmaps").unwrap_or(false);
    if let Some(images) = disk.read(e, &outputs) {
        disk.available = true;
        if loading == 4 {
            publish(e, images, false, mipmaps)?
        }
    }
    let m = Material {
        disk,
        frozen: loading == 3,
        graph,
        inputs,
        outputs,
        loading,
        rate: f.int("m_AnimationUpdateRate").unwrap_or(0) as i32,
        readable: false,
        mipmaps,
        cache: 1,
        job: None,
        instance: None,
        queued: false,
        last_time: None,
    };
    let missing = {
        let mut g = e.gfx()?;
        for t in &m.outputs {
            g.substance.owners.insert(t.id, id);
        }
        let missing = m.outputs.iter().any(|t| !g.textures.contains_key(&t.id));
        g.substance.materials.insert(id, m);
        missing
    };
    if loading == 1 || (missing && matches!(loading, 2 | 4)) {
        request(e, id, true)?
    } else if loading == 3 && missing {
        return Err(host("missing baked Substance texture after source discard"));
    }
    Ok(())
}

// Renderer.material and Object.Instantiate must not let an edit to a
// private instance overwrite another material's texture.
pub(super) fn clone_material(e: &Engine, vm: &mut Runtime, src: i32, dst: i32) -> R<()> {
    let mut data = material::material(e, vm, src)?;
    let mut copy = {
        let g = e.gfx()?;
        let m = g.substance.get(src)?;
        Material {
            graph: m.graph.clone(),
            disk: m.disk.clone(),
            frozen: m.frozen,
            outputs: m.outputs.clone(),
            inputs: m.inputs.clone(),
            loading: m.loading,
            rate: m.rate,
            readable: m.readable,
            mipmaps: m.mipmaps,
            cache: m.cache,
            instance: None,
            job: None,
            queued: false,
            last_time: None,
        }
    };
    let ty = e.managed_type(vm, TEX)?;
    let mut images = vec![];
    for target in &mut copy.outputs {
        let original = target.id;
        let (mut fields, _) = material::asset_fields(e, original)?;
        fields.0.retain(|(k, _)| k != "m_BakedData");
        let wrapper = e.new_wrapper(vm, &ty)?;
        target.id = material::new_asset(e, vm, wrapper, 186, &target.name, fields)?;
        for env in Arc::make_mut(&mut data).textures.values_mut() {
            if env.texture == Some(original) {
                env.texture = Some(target.id)
            }
        }
        if let Some(p) = e.gfx()?.textures.get(&original).cloned() {
            images.push((target.id, p));
        }
    }
    publish(e, images, copy.readable, copy.mipmaps)?;
    let mut g = e.gfx()?;
    g.materials.insert(dst, data);
    for t in &copy.outputs {
        g.substance.owners.insert(t.id, dst);
    }
    g.substance.materials.insert(dst, copy);
    Ok(())
}

fn publish(e: &Engine, images: Vec<(i32, Pixels)>, readable: bool, mipmaps: bool) -> R<()> {
    for (id, p) in &images {
        props::update_fields(e, *id, |f| {
            let levels = if mipmaps {
                p.width.max(p.height).ilog2() + 1
            } else {
                1
            };
            props::set_field(f, "m_MipCount", Field::Int(levels.into()));
            props::set_field(f, "m_Width", Field::Int(p.width.into()));
            props::set_field(f, "m_Height", Field::Int(p.height.into()));
            props::set_field(f, "m_IsReadable", Field::Bool(readable));
        })?;
    }
    let mut g = e.gfx()?;
    for (id, mut p) in images {
        p.revision = g.revision();
        g.texture_edits.remove(&id);
        g.mip_chains.remove(&id);
        if mipmaps {
            g.mip_chains.entry(id).or_default().base = Some(p.clone());
        }
        g.texture_updated(id);
        g.textures.insert(id, p);
    }
    Ok(())
}

fn render(
    graph: &sbs::Graph,
    params: sbs::Parameters,
    outputs: &[Output],
    cache: Option<Cache>,
    budget: usize,
) -> anyhow::Result<Rendered> {
    use anyhow::{Context, ensure};
    let (mut renderer, mut instance) =
        cache.unwrap_or_else(|| (sbs::Renderer::new_cpu(), sbs::Instance::new(graph)));
    instance.set_cache_budget(budget);
    let mut wanted = Vec::new();
    for target in outputs {
        for uid in std::iter::once(target.uid).chain(target.alpha.map(|a| a.0)) {
            let info = graph
                .outputs()
                .iter()
                .find(|o| o.uid == uid && o.is_image)
                .with_context(|| format!("Substance output UID {uid} missing"))?;
            if !wanted.contains(&info.identifier.as_str()) {
                wanted.push(info.identifier.as_str())
            }
        }
    }
    ensure!(
        !wanted.is_empty(),
        "Substance material has no output textures"
    );
    let result = instance.render(&mut renderer, graph, &params, Some(&wanted))?;
    ensure!(
        renderer.warnings.is_empty(),
        "Substance: {}",
        renderer.warnings.join(", ")
    );
    let mut images = Vec::new();
    for t in outputs {
        let out = result
            .iter()
            .find(|o| o.uid == t.uid)
            .context("missing Substance output pixels")?;
        let mut rgba = out.to_rgba8();
        if let Some((uid, gray, invert)) = t.alpha {
            let src = result
                .iter()
                .find(|o| o.uid == uid)
                .context("missing Substance alpha")?;
            ensure!(
                (out.width, out.height) == (src.width, src.height),
                "incompatible Substance alpha dimensions"
            );
            for (p, a) in rgba.chunks_exact_mut(4).zip(src.to_rgba8().chunks_exact(4)) {
                let channel = if gray { a[0] } else { a[3] };
                p[3] = if invert { 255 - channel } else { channel };
            }
        }
        images.push((
            t.id,
            Pixels {
                width: out.width as u32,
                height: out.height as u32,
                rgba: rgba.into(),
                revision: 0,
            },
        ));
    }
    Ok(Rendered {
        cache: (renderer, instance),
        images,
    })
}

fn finish(e: &Engine, id: i32, r: Rendered) -> R<()> {
    let (readable, mipmaps, disk) = {
        let mut gfx = e.gfx()?;
        let m = gfx.substance.get_mut(id)?;
        if m.cache != 4 && m.inputs.iter().any(|p| p.cached) {
            m.instance = Some(r.cache);
        }
        (m.readable, m.mipmaps, m.disk.clone())
    };
    if !disk.changed
        && !disk.available
        && let Some(path) = disk.path
        && let Some(bytes) = cache::encode(&r.images)
    {
        match e.storage.write_atomic(&path, &bytes) {
            Ok(()) => e.gfx()?.substance.get_mut(id)?.disk.available = true,
            Err(err) => e.warn(format!("Substance cache write failed: {err}")),
        }
    }
    publish(e, r.images, readable, mipmaps)
}

fn request(e: &Engine, id: i32, immediate: bool) -> R<()> {
    let now = e.clock()?.time;
    let (graph, inputs, outputs, cache, budget, pool, disk, readable, mipmaps) = {
        let mut gfx = e.gfx()?;
        let state = &mut gfx.substance;
        let m = state.get_mut(id)?;
        let graph = m
            .graph
            .clone()
            .ok_or_else(|| host("Substance source is frozen or absent"))?;
        if !immediate && m.job.is_some() {
            m.queued = true;
            return Ok(());
        }
        stop(m);
        let settings = (m.disk.clone(), m.readable, m.mipmaps);
        let budget = match m.cache {
            0 => 4 << 20,
            1 => 16 << 20,
            2 => 64 << 20,
            3 => usize::MAX,
            _ => 0,
        };
        let inputs = m.inputs.clone();
        let outputs = m.outputs.clone();
        let cache = m.instance.take();
        let mode = state.processors.as_ref().map_or(2, |p| p.0);
        (
            graph,
            inputs,
            outputs,
            cache,
            budget,
            state.pool(mode)?,
            settings.0,
            settings.1,
            settings.2,
        )
    };
    if disk.available
        && !disk.changed
        && let Some(images) = disk.read(e, &outputs)
    {
        return publish(e, images, readable, mipmaps);
    }
    let mut params = sbs::Parameters::new();
    for p in inputs {
        let Some(uid) = graph.input_uid(&p.name, p.uid) else {
            return Err(host(format!("unknown Substance input {}", p.name)));
        };
        let key = format!("#uid:{uid}");
        if p.name == "$time" {
            params.set(&key, sbs::Value::Float(vec![now as f32]));
        } else if p.kind == 8 {
            if let Some(tex) = p.texture {
                let px = material::pixels(e, tex)?
                    .ok_or_else(|| host("missing Substance input texture"))?;
                params.set_image(
                    &key,
                    sbs::InputImage {
                        width: px.width as usize,
                        height: px.height as usize,
                        channels: 4,
                        storage: sbs::PixelFormat::U8,
                        data: px.rgba.iter().map(|&b| b as f32 / 255.).collect(),
                    },
                );
            }
        } else {
            params.set(&key, p.value);
        }
    }
    if let Some(info) = graph.inputs().iter().find(|i| i.identifier == "$time") {
        params.set(
            &format!("#uid:{}", info.uid),
            sbs::Value::Float(vec![now as f32]),
        );
    }
    let execute = move || pool.install(move || render(&graph, params, &outputs, cache, budget));
    if immediate {
        finish(e, id, execute().map_err(anyhow_err)?)
    } else {
        let mut gfx = e.gfx()?;
        let st = &mut gfx.substance;
        if st.queue.is_none() {
            st.queue = Some(TaskPool::new("unity-substance", 1, 16).map_err(anyhow_err)?)
        }
        let task = st
            .queue
            .as_ref()
            .unwrap()
            .spawn(move |cancel| {
                cancel.check()?;
                let result = execute()?;
                cancel.check()?;
                Ok(result)
            })
            .map_err(anyhow_err)?;
        st.get_mut(id)?.job = Some(task);
        Ok(())
    }
}

pub(crate) fn poll(e: &Engine) -> R<()> {
    if e.gfx()?.substance.materials.is_empty() {
        return Ok(());
    }
    let now = e.clock()?.time;
    let mut ready = Vec::new();
    let mut next = Vec::new();
    {
        let mut gfx = e.gfx()?;
        for (&id, m) in &mut gfx.substance.materials {
            if let Some(job) = &mut m.job {
                match job.try_take() {
                    Ok(None) => continue,
                    Ok(Some(r)) => ready.push((id, r)),
                    Err(err) => {
                        m.job = None;
                        return Err(anyhow_err(err));
                    }
                }
                m.job = None;
            }
            if m.queued
                || (m.rate > 0
                    && m.graph.is_some()
                    && (m.inputs.iter().any(|p| p.name == "$time")
                        || m.graph
                            .as_ref()
                            .is_some_and(|g| g.inputs().iter().any(|p| p.identifier == "$time")))
                    && m.last_time.is_none_or(|t| now - t >= m.rate as f64 / 1000.))
            {
                m.last_time = Some(now);
                next.push(id);
            }
        }
    }
    for (id, result) in ready {
        finish(e, id, result)?
    }
    for id in next {
        request(e, id, false)?
    }
    Ok(())
}

fn stop(m: &mut Material) {
    if let Some(job) = m.job.take() {
        job.cancel()
    }
    m.queued = false;
}

pub(crate) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, MAT, &["get_isSupported"], 0, true, |_, _, _| {
        Ok(boolean(true))
    });
    on(
        vm,
        e,
        MAT,
        &["get_substanceProcessorUsage"],
        0,
        true,
        |e, _, _| {
            Ok(Some(Value::I32(
                e.gfx()?.substance.processors.as_ref().map_or(2, |p| p.0),
            )))
        },
    );
    on(
        vm,
        e,
        MAT,
        &["set_substanceProcessorUsage"],
        1,
        true,
        |e, _, a| {
            e.gfx()?.substance.pool(a[0].as_i32()?)?;
            Ok(None)
        },
    );
    on(vm, e, MAT, &["StopRebuilds"], 0, true, |e, _, _| {
        for m in e.gfx()?.substance.materials.values_mut() {
            stop(m)
        }
        Ok(None)
    });
    for (name, immediate) in [
        ("RebuildTextures", false),
        ("RebuildTexturesImmediately", true),
    ] {
        on(vm, e, MAT, &[name], 0, false, move |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            request(e, id, immediate)?;
            Ok(None)
        });
    }
    on(
        vm,
        e,
        MAT,
        &["GetGeneratedTextures"],
        0,
        false,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let ids = e.gfx()?.substance.get(id)?.outputs.clone();
            let w = e.world()?;
            let values = ids.iter().map(|t| w.wrapper(t.id)).collect::<R<Vec<_>>>()?;
            drop(w);
            Ok(Some(Value::Object(vm.new_array(
                e.managed_type(vm, "UnityEngine.Texture")?,
                values,
            )?)))
        },
    );
    on(
        vm,
        e,
        MAT,
        &["GetGeneratedTexture"],
        1,
        false,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let name = text(vm, &a[1])?;
            let output = e
                .gfx()?
                .substance
                .get(id)?
                .outputs
                .iter()
                .find(|t| t.name == name)
                .map(|t| t.id);
            Ok(Some(e.world()?.wrapper_opt(output)))
        },
    );
    on(vm, e, MAT, &["set_isReadable"], 1, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        let value = bool_arg(&a[1])?;
        let outputs = {
            let mut gfx = e.gfx()?;
            let m = gfx.substance.get_mut(id)?;
            m.readable = value;
            m.outputs.clone()
        };
        for t in outputs {
            props::update_fields(e, t.id, |f| {
                props::set_field(f, "m_IsReadable", Field::Bool(value))
            })?
        }
        Ok(None)
    });
    for name in [
        "get_cacheSize",
        "get_isReadable",
        "get_animationUpdateRate",
        "get_loadingBehavior",
        "get_isFrozen",
        "get_isProcessing",
        "get_isCachedDataAvailable",
        "get_isLoadTimeGenerated",
        "FreezeAndReleaseSourceData",
        "ClearCache",
        "set_cacheSize",
        "set_animationUpdateRate",
        "set_isLoadTimeGenerated",
    ] {
        on(
            vm,
            e,
            MAT,
            &[name],
            usize::from(name.starts_with("set_")),
            false,
            move |e, _, a| {
                let id = e.world()?.id(&a[0])?;
                let mut gfx = e.gfx()?;
                let m = gfx.substance.get_mut(id)?;
                Ok(match name {
                    "get_cacheSize" => Some(Value::I32(m.cache)),
                    "get_isReadable" => boolean(m.readable),
                    "get_animationUpdateRate" => Some(Value::I32(m.rate)),
                    "get_loadingBehavior" => Some(Value::I32(m.loading)),
                    "get_isFrozen" => boolean(m.frozen),
                    "get_isProcessing" => boolean(m.job.is_some() || m.queued),
                    "get_isCachedDataAvailable" => boolean(m.disk.available),
                    "get_isLoadTimeGenerated" => boolean(matches!(m.loading, 1 | 4)),
                    "FreezeAndReleaseSourceData" => {
                        stop(m);
                        m.graph = None;
                        m.frozen = true;
                        m.instance = None;
                        m.inputs.clear();
                        None
                    }
                    "ClearCache" => {
                        for p in &mut m.inputs {
                            p.cached = false;
                        }
                        m.instance = None;
                        None
                    }
                    "set_cacheSize" => {
                        let mode = a[1].as_i32()?;
                        if !(0..=4).contains(&mode) {
                            return Err(host("invalid Substance cache size"));
                        }
                        m.cache = mode;
                        m.instance = None;
                        None
                    }
                    "set_animationUpdateRate" => {
                        m.rate = a[1].as_i32()?.max(0);
                        None
                    }
                    "set_isLoadTimeGenerated" => {
                        m.loading = match (matches!(m.loading, 4 | 5), bool_arg(&a[1])?) {
                            (true, true) => 4,
                            (true, false) => 5,
                            (false, true) => 1,
                            (false, false) => 0,
                        };
                        None
                    }
                    _ => unreachable!(),
                })
            },
        );
    }
    for name in [
        "get_format",
        "get_hasAlpha",
        "GetProceduralOutputType",
        "GetProceduralMaterial",
        "HasBeenGenerated",
    ] {
        on(vm, e, TEX, &[name], 0, false, move |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            let gfx = e.gfx()?;
            let owner = *gfx
                .substance
                .owners
                .get(&id)
                .ok_or_else(|| host("unlinked ProceduralTexture"))?;
            let out = gfx
                .substance
                .get(owner)?
                .outputs
                .iter()
                .find(|o| o.id == id)
                .ok_or_else(|| host("missing ProceduralTexture"))?;
            Ok(match name {
                "get_format" => Some(Value::I32(out.format)),
                "get_hasAlpha" => boolean(
                    out.alpha.is_some()
                        || matches!(out.format, 1 | 2 | 4 | 5 | 12 | 13 | 14 | 17 | 20),
                ),
                "GetProceduralOutputType" => Some(Value::I32(out.kind)),
                "GetProceduralMaterial" => Some(e.world()?.wrapper(owner)?),
                "HasBeenGenerated" => boolean(gfx.textures.contains_key(&id)),
                _ => unreachable!(),
            })
        });
    }
    on(vm, e, TEX, &["GetPixels32"], 4, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let colors = material::read_block(
            e,
            id,
            0,
            a[1].as_i32()?,
            a[2].as_i32()?,
            a[3].as_i32()?,
            a[4].as_i32()?,
        )?;
        Ok(Some(material::color_array(e, vm, &colors, true)?))
    });
    properties::install_properties(vm, e);
}
