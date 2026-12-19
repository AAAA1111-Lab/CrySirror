// SPDX-License-Identifier: MPL-2.0
//! Internal calls of the shipped UnityEngine assemblies. Each binding is
//! registered by owner, name and arity, so the 2017.4 (`INTERNAL_get_x`),
//! 2018.2 and 2019.4 (`get_x_Injected`) spellings share one implementation.
pub(crate) mod animation;
mod binding_spans;
pub(crate) mod assets;
pub(crate) mod audio;
pub(crate) mod auto;
pub(crate) mod camera;
pub(crate) mod commandbuffer;
mod early_wrappers;
mod framework18;
mod tiers;
pub(crate) mod indirect;
pub(crate) mod sprite_data;
pub(crate) mod sprite_shape;
pub(crate) mod core;
pub(crate) mod graphics;
pub(crate) mod graphics_format;
pub(crate) mod imgui;
pub(crate) mod jobs;
pub(crate) mod collections;
pub(crate) mod instrument;
mod managed_utf16;
pub(crate) mod json;
pub(crate) mod material;
pub(crate) mod substance;
pub(crate) mod mesh;
pub(crate) mod msgpack;
pub(crate) mod particles;
pub(crate) mod nav_settings;
pub(crate) mod capture;
pub(crate) mod splash;
pub(crate) mod srp;
pub(crate) mod physics;
pub(crate) mod playerloop;
pub(crate) mod probes;
pub(crate) mod props;
pub(crate) mod quality;
pub(crate) mod format_utility;
pub(crate) mod tilemap;
pub(crate) mod renderer;
pub(crate) mod rendertexture;
pub(crate) mod runtime;
pub(crate) mod scenes;
pub(crate) mod text;
pub(crate) mod ui;
pub(crate) mod values;
pub(crate) mod web;
mod unet;
pub(crate) mod legacy_network;
pub(crate) mod caching;
pub(crate) mod player_stubs;
pub(crate) mod xr;
pub(crate) mod analytics;
pub(crate) mod misc_core;
pub(crate) mod core_rest;
pub(crate) mod font_engine;
pub(crate) mod runtime_services;
pub(crate) mod device_settings;
mod ray_tracing;
pub(crate) mod batch_renderer_group;
pub(crate) mod uir;
pub(crate) mod dsp;
pub(crate) mod devices;
pub(crate) mod readback;
pub(crate) mod sh;
pub(crate) mod light_probes;
pub(crate) mod shader_variants;
pub(crate) mod sorting;
pub(crate) mod components_extra;
pub(crate) mod win32;
pub(crate) mod steam;
pub(crate) mod binary_formatter;
pub(crate) mod extras;
pub(crate) mod legacy_gui;
pub(crate) mod vfx;
pub(crate) mod playables;
pub(crate) mod video;
pub(crate) mod terrain;
pub(crate) mod physics2d;
pub(crate) mod lines;
pub(crate) mod culling;
pub(crate) mod cloth;
pub(crate) mod compute;
pub(crate) mod custom_render_texture;
pub(crate) mod yoga;

use super::{Engine, R, Shared};
use crysirror_dotnet::clr::{
    Runtime, Value,
    metadata::{MethodDef, TypeSig},
};

pub(in crate::native::bind) fn matches_static_icall(method: &MethodDef, params: &[TypeSig], ret: &TypeSig) -> bool {
    const STATIC: u16 = 0x10;
    const ABSTRACT_OR_PINVOKE: u16 = 0x0400 | 0x2000;
    const INTERNAL_CALL: u16 = 0x1000;
    let sig = &method.signature;
    method.body.is_none()
        && method.flags & (STATIC | ABSTRACT_OR_PINVOKE) == STATIC
        && method.impl_flags == INTERNAL_CALL
        && !sig.has_this
        && !sig.explicit_this
        && sig.generic_arity == 0
        && sig.sentinel.is_none()
        && sig.calling_convention == 0
        && sig.params == params
        && sig.return_type == *ret
}

pub(crate) fn on(
    vm: &mut Runtime,
    engine: &Shared,
    ty: &str,
    names: &[&str],
    arity: usize,
    is_static: bool,
    f: impl Fn(&Engine, &mut Runtime, &[Value]) -> R<Option<Value>> + Send + Sync + Clone + 'static,
) {
    for &name in names {
        // Unity 1.6 forwards these public methods through their managed IL
        // into a private InternalCall with the same signature.
        let relay = if is_static && engine.unity_version.starts_with("1.6.") {
            early_wrappers::target(vm, ty, name, arity)
        } else {
            None
        };
        let target = relay.as_deref().unwrap_or(name);
        let label = format!("{ty}::{target}");
        let e = engine.clone();
        let f = f.clone();
        vm.bind_named(ty, target, arity, is_static, move |vm, a| {
            f(&e, vm, a).map_err(|err| match err {
                crysirror_dotnet::clr::Error::InvalidProgram(m) => {
                    crysirror_dotnet::clr::Error::InvalidProgram(format!("{m} (in native {label})"))
                }
                crysirror_dotnet::clr::Error::Host(m) if !m.contains(" (in native ") => {
                    crysirror_dotnet::clr::Error::Host(format!("{m} (in native {label})"))
                }
                crysirror_dotnet::clr::Error::Managed { type_name, message, stack_trace }
                    if stack_trace.is_empty() && type_name.starts_with("UnityEngine.") => {
                    match e.managed_type(vm, &type_name).and_then(|ty| vm.guest_exception(&ty, &message)) {
                        Ok(exception) => exception,
                        Err(error) => error,
                    }
                }
                other => other,
            })
        });
    }
}

pub(crate) fn install(vm: &mut Runtime, engine: &Shared) {
    let binding_spans = binding_spans::install(vm, engine);
    core::install(vm, engine, binding_spans.as_ref());
    animation::install(vm, engine);
    if let Some(allocator) = &binding_spans {
        animation::install_modern_queries(vm, engine, allocator.clone());
    }
    runtime::install(vm, engine);
    values::install(vm, engine);
    web::install(vm, engine);
    unet::install(vm, &engine.unity_version);
    legacy_network::install(vm, engine);
    capture::install(vm,engine);
    splash::install(vm,engine);
    srp::install(vm,engine);
    on(vm,engine,"UnityEngine.Networking.NetworkTransport",&["GetAssetId"],1,true,|e,vm,a|{
        let w=e.world()?;
        let go=w.id(&a[0])?;
        let mut guid=String::new();
        for &id in &w.go(go)?.components{
            let o=w.obj(id)?;
            if !matches!(o.kind,crate::native::world::Kind::Script(_)){continue}
            let Ok(hash)=vm.get_field(o.wrapper.object(),"m_AssetId") else{continue};
            if let crysirror_dotnet::clr::Value::Struct(s)=hash{
                let mut bytes=Vec::new();
                for i in 0..16{
                    let name=format!("i{i}");
                    if let Some((_,v))=s.fields.iter().find(|(k,_)|vm.assembly(k.assembly).and_then(|a|a.field(k.token)).is_ok_and(|f|f.name==name)){
                        bytes.push(v.as_i32()? as u8);
                    }
                }
                if bytes.len()==16 {guid=bytes.iter().map(|b|format!("{b:02x}")).collect();break}
            }
        }
        drop(w);
        e.string(vm,&guid)
    });
    caching::install(vm, engine);
    components_extra::install(vm, engine);
    scenes::install(vm, engine, binding_spans.as_ref());
    assets::install(vm, engine);
    json::install(vm, engine);
    camera::install(vm, engine);
    mesh::install(vm, engine);
    material::install(vm, engine);
    ui::install(vm, engine);
    msgpack::install(vm, engine);
    audio::install(vm, engine);
    imgui::install(vm, engine);
    jobs::install(vm, engine);
    collections::install(vm, engine);
    text::install(vm, engine);
    physics::install(vm, engine);
    nav_settings::install(vm, engine);
    probes::install(vm, engine);
    playerloop::install(vm, engine);
    renderer::install(vm, engine);
    rendertexture::install(vm, engine);
    graphics_format::install(vm, engine);
    graphics::install(vm, engine);
    commandbuffer::install(vm, engine);
    particles::install(vm, engine);
    particles::legacy::install(vm, engine);
    instrument::install(vm, engine);
    commandbuffer::install_sky_events_2017(vm, engine);
    win32::install(vm, engine);
    steam::install(vm, engine);
    binary_formatter::install(vm, engine);
    extras::install(vm, engine);
    legacy_gui::install(vm, engine);
    vfx::install(vm, engine);
    playables::install(vm, engine);
    video::install(vm, engine);
    terrain::install(vm, engine);
    physics2d::install(vm, engine);
    lines::install(vm, engine);
    culling::install(vm, engine);
    cloth::install(vm, engine);
    compute::install(vm, engine);
    custom_render_texture::install(vm, engine);
    yoga::install(vm, engine);
    xr::install(vm, engine);
    analytics::install(vm, engine);
    misc_core::install(vm, engine);
    core_rest::install(vm, engine);
    font_engine::install(vm, engine);
    runtime_services::install(vm, engine);
    device_settings::install(vm, engine);
    ray_tracing::install(vm, engine);
    batch_renderer_group::install(vm, engine);
    uir::install(vm, engine);
    dsp::install(vm, engine);
    devices::install(vm, engine);
    readback::install(vm, engine);
    sh::install(vm, engine);
    light_probes::install(vm, engine);
    shader_variants::install(vm, engine);
    sorting::install(vm,engine);
    framework18::install(vm, engine);
    tiers::install(vm,engine);
    indirect::install(vm, engine);
    sprite_data::install(vm, engine);
    sprite_shape::install(vm, engine);
    // Constant-returning player internals no subsystem bound.
    player_stubs::install(vm, engine);
    // Last: only accessors no subsystem bound.
    auto::install(vm, engine);
}
