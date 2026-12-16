// SPDX-License-Identifier: MPL-2.0
//! Static delegates published by an IL2CPP/Burst initializer. The player uses
//! the managed fallback of CompileFunctionPointer and keeps the original
//! MethodDef as the callable identity, rather than an executable pointer.
use crate::{
    Metadata,
    code::{Architecture, Pointers, method_body},
    types::{Primitive, RegisteredTypes, StaticSignature},
};
use anyhow::{Context, Result, ensure};
use crysirror_resource::pe::PeData;
use std::collections::{HashMap, HashSet};
#[path = "burst_compiler_profile.rs"]
mod compiler_profile;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StaticDelegate {
    pub image: String,
    pub token: u32,
    pub method: String,
    pub delegate_class: u32,
}

#[derive(Default)]
pub(crate) struct Bindings {
    plans: HashMap<(String, u32), (Plan, crate::clr::MethodHandle)>,
    metadata: RuntimeMetadata,
    compiler: Option<CompilerState>,
    initialized_fields: HashSet<(u32, u32)>,
    delegates: HashMap<(u32, u32), usize>,
    // GCHandle.Alloc in the managed fallback roots each original delegate
    // even if a later initializer overwrites its public static field.
    rooted_delegates: Vec<StaticDelegate>,
}

#[derive(Clone)]
struct Plan {
    owner: u32,
    flag: u32,
    delegates: Vec<(u32, StaticDelegate)>,
    dummy_method: u32,
    metadata_guard: u32,
}

pub(crate) struct Reader<'a> {
    pub(crate) base: u32,
    pub(crate) bytes: &'a [u8],
    pub(crate) pc: usize,
}

impl Reader<'_> {
    pub(crate) fn starts(&self, prefix: &[u8]) -> bool {
        self.bytes
            .get(self.pc..)
            .is_some_and(|bytes| bytes.starts_with(prefix))
    }

    pub(crate) fn take(&mut self, prefix: &[u8]) -> Result<()> {
        ensure!(
            self.starts(prefix),
            "unsupported delegate initializer instruction at RVA {:#x}",
            self.base + self.pc as u32
        );
        self.pc += prefix.len();
        Ok(())
    }

    pub(crate) fn byte(&mut self) -> Result<u8> {
        let value = *self.bytes.get(self.pc).context("truncated initializer")?;
        self.pc += 1;
        Ok(value)
    }

    pub(crate) fn rel(&mut self, prefix: &[u8], suffix: &[u8]) -> Result<u32> {
        self.take(prefix)?;
        let word = self
            .bytes
            .get(self.pc..self.pc + 4)
            .context("truncated initializer displacement")?;
        let offset = i32::from_le_bytes(word.try_into()?);
        self.pc += 4;
        self.take(suffix)?;
        Ok((i64::from(self.base) + self.pc as i64 + i64::from(offset)).try_into()?)
    }

    pub(crate) fn ip(&self) -> u32 {
        self.base + self.pc as u32
    }

    pub(crate) fn call(&mut self) -> Result<u32> {
        self.rel(&[0xe8], &[])
    }
    pub(crate) fn slot(&mut self, reg: u8) -> Result<u32> {
        self.rel(&[0x48, 0x8b, reg], &[])
    }
}

pub(crate) fn executable<'a>(pe: &PeData<'a>, rva: u32, length: usize) -> Result<&'a [u8]> {
    ensure!(
        pe.sections()
            .iter()
            .any(|s| s.characteristics & 0x20000000 != 0
                && crate::code::within_section(s, rva, length)),
        "Burst helper not in executable section"
    );
    pe.rva_slice(rva, length)
}

pub(crate) fn helper_target(pe: &PeData<'_>, rva: u32, prefix: &[u8]) -> Result<u32> {
    let mut reader = Reader {
        base: rva,
        bytes: executable(pe, rva, prefix.len() + 4)?,
        pc: 0,
    };
    reader.rel(prefix, &[])
}

struct NativePlan {
    slots: Vec<u32>,
    init_byte: u32,
    owner: u32,
    compiler: u32,
    delegates: Vec<Publication>,
}

struct Publication {
    delegate: u32,
    target: u32,
    compile: u32,
    compile_rva: u32,
    get: u32,
    get_rva: u32,
    field_offset: u8,
}

fn decode(pe: &PeData<'_>, rva: u32, bytes: &[u8]) -> Result<Option<NativePlan>> {
    let mut d = Reader {
        base: rva,
        bytes,
        pc: 0,
    };
    if !d.starts(&[0x48, 0x83, 0xec, 0x28, 0x80, 0x3d]) {
        return Ok(None);
    }
    d.take(&[0x48, 0x83, 0xec, 0x28])?;
    let init_byte = d.rel(&[0x80, 0x3d], &[0])?;
    if !d.starts(&[0x75]) {
        return Ok(None);
    }
    d.take(&[0x75])?;
    let skip = d.byte()?;
    let Some(skip_end) = d.pc.checked_add(usize::from(skip)) else {
        return Ok(None);
    };
    // Once-resolved TypeInfo -> klass.static_fields -> bool, followed by the
    // compiler-generated static delegate constructor. Other initializers use
    // the general translator.
    if !bytes.get(skip_end..).is_some_and(|b| {
        b.starts_with(&[0x48, 0x8b, 0x05])
            && b.get(7..17) == Some(&[0x48, 0x8b, 0x88, 0xb8, 0, 0, 0, 0x80, 0x39, 0])
    }) {
        return Ok(None);
    }
    let mut slots = Vec::new();
    let mut init_call = None;
    while d.starts(&[0x48, 0x8d, 0x0d]) {
        slots.push(d.rel(&[0x48, 0x8d, 0x0d], &[])?);
        let call = d.call()?;
        ensure!(
            init_call.is_none_or(|old| old == call),
            "different metadata initialization helpers"
        );
        init_call = Some(call);
    }
    ensure!(
        d.rel(&[0xc6, 0x05], &[1])? == init_byte && d.pc == skip_end,
        "invalid metadata cache guard"
    );
    let shim = helper_target(
        pe,
        init_call.context("missing metadata initialization")?,
        &[0xe9],
    )?;
    let resolver = helper_target(pe, shim, &[0xb2, 1, 0xe9])?;
    let resolver = executable(pe, resolver, 46)?;
    ensure!(
        resolver[19..35]
            == [
                0xf0, 0x4c, 0x0f, 0xc1, 0x11, 0x45, 0x0f, 0xb6, 0xc2, 0x41, 0xf6, 0xd0, 0x41, 0xf6,
                0xc0, 1
            ],
        "unknown runtime metadata initialization helper"
    );
    let owner = d.slot(0x05)?;
    d.take(&[0x48, 0x8b, 0x88, 0xb8, 0, 0, 0, 0x80, 0x39, 0])?;
    let ret = d.rel(&[0x0f, 0x85], &[])?;
    d.take(&[0x48, 0x89, 0x5c, 0x24, 0x20, 0xc6, 0x01, 1])?; // preserve RBX, set guard
    let new_obj = helper_target(
        pe,
        pe.export_rva("il2cpp_object_new")?,
        &[0x48, 0x83, 0xec, 0x28, 0xe8],
    )?;
    let barrier = helper_target(
        pe,
        pe.export_rva("il2cpp_gc_wbarrier_set_field")?,
        &[0x48, 0x8b, 0xca, 0x4c, 0x89, 0x02, 0xe9],
    )?;
    let mut compiler = None;
    let mut delegates = vec![];
    while d.starts(&[0x48, 0x8b, 0x0d]) {
        ensure!(delegates.len() < 16, "too many delegate publications");
        let delegate = d.slot(0x0d)?;
        ensure!(
            helper_target(pe, d.call()?, &[0xe9])? == new_obj,
            "unidentified object allocator"
        );
        let target = d.slot(0x15)?;
        // Allocate a fresh delegate, set method_ptr and MethodInfo, clear target.
        d.take(&[
            0x48, 0x8b, 0xd8, 0x48, 0x8b, 0x0a, 0x48, 0x89, 0x48, 0x10, 0x48, 0x8d, 0x48, 0x20,
            0x48, 0x89, 0x50, 0x28, 0x33, 0xd2, 0x48, 0xc7, 1, 0, 0, 0, 0,
        ])?;
        ensure!(
            helper_target(pe, d.call()?, &[0xe9])? == barrier,
            "unidentified delegate write barrier"
        );
        if d.starts(&[0x48, 0x8b, 0x0d]) {
            let class = d.slot(0x0d)?;
            ensure!(
                compiler.is_none_or(|old| old == class),
                "different compiler classes"
            );
            compiler = Some(class);
            d.take(&[
                0xf6, 0x81, 0x33, 1, 0, 0, 4, 0x74, 0x0e, 0x83, 0xb9, 0xe0, 0, 0, 0, 0, 0x75, 5,
            ])?;
            ensure!(
                d.call()? == pe.export_rva("il2cpp_runtime_class_init")?,
                "unidentified runtime class initialization"
            );
        }
        let compile = d.slot(0x15)?;
        d.take(&[0x48, 0x8b, 0xcb])?;
        let compile_rva = d.call()?;
        let get = d.slot(0x15)?;
        d.take(&[0x48, 0x8d, 0x4c, 0x24])?;
        let spill = d.byte()?;
        d.take(&[0x48, 0x89, 0x44, 0x24, spill])?;
        ensure!(
            matches!(spill, 0x38 | 0x40 | 0x48),
            "invalid delegate temporary spill"
        );
        let get_rva = d.call()?;
        ensure!(d.slot(0x0d)? == owner, "static field uses another owner");
        d.take(&[
            0x48, 0x8b, 0xd0, 0x48, 0x8b, 0x89, 0xb8, 0, 0, 0, 0x48, 0x83, 0xc1,
        ])?;
        let field_offset = d.byte()?;
        d.take(&[0x48, 0x89, 1])?;
        ensure!(
            helper_target(pe, d.call()?, &[0xe9])? == barrier,
            "unidentified static write barrier"
        );
        delegates.push(Publication {
            delegate,
            target,
            compile,
            compile_rva,
            get,
            get_rva,
            field_offset,
        });
    }
    d.take(&[0x48, 0x8b, 0x5c, 0x24, 0x20])?;
    ensure!(d.ip() == ret, "invalid static initializer return");
    d.take(&[0x48, 0x83, 0xc4, 0x28, 0xc3])?;
    let compiler = compiler.context("missing compiler class guard")?;
    ensure!(!delegates.is_empty(), "empty delegate initializer");
    Ok(Some(NativePlan {
        slots,
        init_byte,
        owner,
        compiler,
        delegates,
    }))
}

use crate::runtime_metadata::{RuntimeMetadata, UsageIdentity};
use crate::types::data;

fn word(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[..8].try_into().unwrap())
}
fn uint(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

// v27.1+ Win64 CodeRegistration has an extra generic adjustor thunk table.
// Locate its module-count tail, then require that the array actually contains
// the selected codegen module (same method count AND same method pointer array).
pub(crate) fn generic_table<'p>(
    meta: &Metadata,
    types: &RegisteredTypes<'_, 'p>,
    module: Pointers<'_>,
) -> Result<&'p [[u8; 8]]> {
    let pe = &types.pe;
    let mut found = None;
    for section in pe.sections().iter().filter(|s| crate::code::is_data(s)) {
        let size = crate::code::mapped_bytes(section);
        if size < 120 {
            continue;
        }
        let bytes = pe.rva_slice(section.rva, size)?;
        for header in bytes.windows(120).step_by(8) {
            let n = word(&header[104..]);
            if n != meta.image_count() as u64 {
                continue;
            }
            let Ok(modules) = data(pe, types.arch, word(&header[112..]), 8 * meta.image_count())
            else {
                continue;
            };
            if !modules.chunks_exact(8).any(|p| {
                let Ok(m) = data(pe, types.arch, word(p), 24) else {
                    return false;
                };
                word(&m[8..]) == module.len() as u64
                    && data(pe, types.arch, word(&m[16..]), module.bytes.len())
                        .is_ok_and(|arr| arr.as_ptr() == module.bytes.as_ptr())
            }) {
                continue;
            }
            let count = usize::try_from(word(&header[16..]))?;
            ensure!(
                count > 0 && count <= 0x00ffffff,
                "invalid number of shared generic method pointers"
            );
            let table = data(pe, types.arch, word(&header[24..]), 8 * count)?;
            ensure!(
                found.replace(table.as_chunks::<8>().0).is_none(),
                "ambiguous generic code registration"
            );
        }
    }
    found.context("missing generic code registration")
}

pub(crate) fn check_generic_target(
    types: &RegisteredTypes,
    table: &[[u8; 8]],
    slot: u32,
    call: u32,
) -> Result<()> {
    let encoded = word(types.pe.rva_slice(slot, 8)?);
    ensure!(
        encoded >> 29 == 6 && encoded & 1 == 1,
        "expected generic MethodSpec usage"
    );
    let spec = (encoded >> 1) as u32 & 0x0fff_ffff;
    let (n, addr) = types.registration_pair(2)?;
    ensure!(n <= 0x00ff_ffff, "oversize generic method function table");
    let funcs = data(&types.pe, types.arch, addr, 16 * usize::try_from(n)?)?;
    let mut matching = funcs.chunks_exact(16).filter(|f| uint(f) == spec);
    let f = matching
        .next()
        .context("unregistered generic Burst method")?;
    ensure!(
        matching.next().is_none(),
        "duplicate generic method function mapping"
    );
    let idx = uint(&f[4..]) as usize;
    let va = word(table.get(idx).context("invalid generic function index")?);
    ensure!(
        va == types.pe.image_base() + u64::from(call),
        "call disagrees with generic method registration"
    );
    executable(&types.pe, call, 1)?;
    Ok(())
}

pub(crate) fn class(usage: &RuntimeMetadata, types: &RegisteredTypes, slot: u32) -> Result<u32> {
    match usage.resolve(types, slot)?.identity {
        UsageIdentity::Class { type_def } => Ok(type_def),
        _ => anyhow::bail!("expected Class metadata for delegate initializer"),
    }
}
fn method(
    usage: &RuntimeMetadata,
    types: &RegisteredTypes,
    slot: u32,
) -> Result<(u32, Vec<u32>, Vec<u32>)> {
    match usage.resolve(types, slot)?.identity {
        UsageIdentity::Method {
            method_def,
            class_arguments,
            method_arguments,
        } => Ok((method_def, class_arguments, method_arguments)),
        _ => anyhow::bail!("expected Method metadata for delegate initializer"),
    }
}

fn field(meta: &Metadata, types: &RegisteredTypes, owner: u32, offset: u8, ty: u32) -> Result<u32> {
    let mut result = None;
    for (index, (field_type, token)) in meta.owner_fields(owner)?.enumerate() {
        let va = types
            .table
            .get(field_type as usize)
            .context("invalid static field type")?;
        let desc = data(&types.pe, types.arch, va, 16)?;
        let flags = uint(&desc[8..]);
        // static and directly stored, with a type equal to the resolved class.
        if flags & 0x10 != 0
            && (flags >> 16 == 2 || flags >> 16 == 0x12)
            && word(desc) == u64::from(ty)
            && types.field_offset(owner, index)? == i32::from(offset)
        {
            ensure!(
                result.replace(token).is_none(),
                "ambiguous static field at byte offset {offset}"
            );
        }
    }
    result.context("no typed static field at generated byte offset")
}

pub(crate) fn only_method(
    meta: &Metadata,
    types: &RegisteredTypes,
    owner: u32,
    name: &str,
) -> Result<u32> {
    let mut found = None;
    for idx in meta.owner_methods(owner)? {
        if types.method_definition(idx as u32)?.name == name {
            ensure!(
                found.replace(idx as u32).is_none(),
                "ambiguous {name} method"
            );
        }
    }
    found.with_context(|| format!("missing {name} method"))
}

fn validate(
    meta: &Metadata,
    types: &RegisteredTypes,
    module: Pointers<'_>,
    usage: &RuntimeMetadata,
    p: NativePlan,
) -> Result<Plan> {
    let initialized: HashSet<_> = p.slots.iter().copied().collect();
    for slot in &p.slots {
        usage.resolve(types, *slot)?;
    }
    let owner = class(usage, types, p.owner)?;
    let compiler = class(usage, types, p.compiler)?;
    ensure!(
        initialized.contains(&p.owner) && initialized.contains(&p.compiler),
        "uncached metadata reference"
    );
    ensure!(
        compiler == meta.named_type("Unity.Burst.dll", "Unity.Burst", "BurstCompiler")?,
        "unexpected Burst compiler type"
    );
    let flag = field(
        meta,
        types,
        owner,
        0,
        meta.named_type("mscorlib.dll", "System", "Boolean")?,
    )?;
    let delegate_base = meta.named_type("mscorlib.dll", "System", "MulticastDelegate")?;
    let compile_attribute =
        meta.named_type("Unity.Burst.dll", "Unity.Burst", "BurstCompileAttribute")?;
    let table = generic_table(meta, types, module)?;
    let mut delegates = Vec::new();
    for decl in p.delegates {
        ensure!(
            [decl.delegate, decl.target, decl.compile, decl.get]
                .iter()
                .all(|s| initialized.contains(s)),
            "uncached delegate publication metadata"
        );
        let delegate = class(usage, types, decl.delegate)?;
        ensure!(
            types.class_definition(meta.parent_type(delegate)?)? == delegate_base,
            "not a multicast delegate"
        );
        let (target_id, class_args, method_args) = method(usage, types, decl.target)?;
        let target = types.method_definition(target_id)?;
        ensure!(
            class_args.is_empty()
                && method_args.is_empty()
                && target.class_arity == 0
                && target.method_arity == 0
                && target.flags & 0x2410 == 0x10,
            "unsupported Burst delegate target"
        );
        let invoke = types.method_definition(only_method(meta, types, delegate, "Invoke")?)?;
        ensure!(
            invoke.flags & 0x10 == 0
                && invoke.return_type == target.return_type
                && invoke.parameters == target.parameters,
            "Burst delegate signature mismatch"
        );
        let (compile, ca, ma) = method(usage, types, decl.compile)?;
        let compile = types.method_definition(compile)?;
        ensure!(
            compile.owner == compiler
                && compile.name == "CompileFunctionPointer"
                && compile.flags & 0x10 != 0
                && compile.parameters.len() == 1
                && ca.is_empty()
                && ma.len() == 1
                && types.class_definition(ma[0])? == delegate,
            "wrong Burst compile instantiation"
        );
        check_generic_target(types, table, decl.compile, decl.compile_rva)?;
        let (get, ca, ma) = method(usage, types, decl.get)?;
        let get = types.method_definition(get)?;
        ensure!(
            get.image == "Unity.Burst.dll"
                && get.namespace == "Unity.Burst"
                && get.class == "FunctionPointer`1"
                && get.name == "get_Invoke"
                && get.flags & 0x10 == 0
                && get.parameters.is_empty()
                && ma.is_empty()
                && ca.len() == 1
                && types.class_definition(ca[0])? == delegate,
            "wrong Burst get_Invoke instantiation"
        );
        check_generic_target(types, table, decl.get, decl.get_rva)?;
        let attrs = meta.attributes_v27(target.image, target.token)?;
        let attrs = attrs
            .iter()
            .map(|&ty| types.class_definition(ty))
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            attrs.contains(&compile_attribute),
            "Burst target has no BurstCompileAttribute"
        );
        ensure!(
            attrs.contains(&meta.named_type(
                "UnityEngine.CoreModule.dll",
                "AOT",
                "MonoPInvokeCallbackAttribute"
            )?),
            "Burst target has no AOT callback attribute"
        );
        let static_field = field(meta, types, owner, decl.field_offset, delegate)?;
        ensure!(
            !delegates.iter().any(|(tok, _)| *tok == static_field),
            "duplicate published delegate field"
        );
        let original = if meta.image_types_for_burst(target.image, owner)? {
            module
        } else {
            crate::code::module_table(&types.pe, types.arch, target.image)?
        };
        method_body(&types.pe, original, target.image, target.token)?;
        delegates.push((
            static_field,
            StaticDelegate {
                image: target.image.to_string(),
                token: target.token,
                method: target.name.to_string(),
                delegate_class: delegate,
            },
        ));
    }
    let dummy = types.method_definition(only_method(meta, types, compiler, "DummyMethod")?)?;
    ensure!(
        dummy.flags & 0x17 == 0x11 && dummy.parameters.is_empty(),
        "incompatible private BurstCompiler.DummyMethod"
    );
    Ok(Plan {
        owner,
        flag,
        delegates,
        dummy_method: dummy.token,
        metadata_guard: p.init_byte,
    })
}

// The portable player has no native Burst compiler service. Select the
// original player's --burst-disable-compilation option before its first class
// use. The retail static constructors allocate Options and cache the private
// DummyMethod MethodInfo even with compilation disabled (v27 0x282dd30,
// 0x282ecb0). No notification fires: the fresh options object has no subscribers.
#[derive(Debug, PartialEq, Eq)]
pub struct CompilerState {
    pub force_disable_compilation: bool,
    pub enable_compilation: bool,
    pub enable_safety_checks: bool,
    pub is_global: bool,
    pub job_compiler_enabled: bool,
    pub dummy_method_token: u32,
    pub on_compile_ilpp_method: Option<StaticDelegate>,
}

pub(crate) const PORTABLE_BURST_ARGUMENTS: &[&str] = &["--burst-disable-compilation"];

impl CompilerState {
    fn from_options(arguments: &[&str], dummy_method_token: u32) -> Self {
        let force_disable_compilation = arguments.contains(&"--burst-disable-compilation");
        let enable_compilation = !force_disable_compilation;
        Self {
            force_disable_compilation,
            enable_compilation,
            enable_safety_checks: true,
            is_global: true,
            job_compiler_enabled: enable_compilation,
            dummy_method_token,
            on_compile_ilpp_method: None,
        }
    }
}

impl Bindings {
    pub(crate) fn metadata(&self) -> &RuntimeMetadata {
        &self.metadata
    }
    pub(crate) fn initialize_compiler(
        &mut self,
        types: &RegisteredTypes,
    ) -> Result<&CompilerState> {
        if self.compiler.is_none() {
            let compiler =
                types
                    .metadata
                    .named_type("Unity.Burst.dll", "Unity.Burst", "BurstCompiler")?;
            compiler_profile::verify(types, compiler)?;
            let dummy = types.method_definition(only_method(
                &types.metadata,
                types,
                compiler,
                "DummyMethod",
            )?)?;
            ensure!(
                dummy.flags & 0x17 == 0x11 && dummy.parameters.is_empty(),
                "incompatible private BurstCompiler.DummyMethod"
            );
            self.compiler = Some(CompilerState::from_options(
                PORTABLE_BURST_ARGUMENTS,
                dummy.token,
            ));
        }
        Ok(self.compiler.as_ref().expect("initialized Burst compiler"))
    }

    pub(crate) fn plans(&self) -> usize {
        self.plans.len()
    }
    pub(crate) fn compiler(&self) -> Option<&CompilerState> {
        self.compiler.as_ref()
    }
    pub(crate) fn target(&self, owner: u32, field_token: u32) -> Option<&StaticDelegate> {
        self.rooted_delegates
            .get(*self.delegates.get(&(owner, field_token))?)
    }
    pub(crate) fn cached(&self, key: &(String, u32)) -> bool {
        self.plans.contains_key(key)
    }
    pub(crate) fn prepare(
        &mut self,
        key: &(String, u32),
        types: &RegisteredTypes,
        module: Pointers<'_>,
        signature: &StaticSignature,
        entry: u32,
        first: &[u8],
        vm: &mut crate::native_image::ImageRuntime,
    ) -> Result<bool> {
        if types.arch != Architecture::Amd64
            || types.metadata.version() != 27
            || signature.result != Primitive::Void
            || !signature.parameters.is_empty()
            || !first.starts_with(&[0x48, 0x83, 0xec, 0x28, 0x80, 0x3d])
        {
            return Ok(false);
        }
        let pe = &types.pe;
        let section = pe
            .sections()
            .iter()
            .find(|s| {
                s.characteristics & 0x20000000 != 0 && crate::code::within_section(s, entry, 1)
            })
            .context("invalid generated method start")?;
        let section_end = crate::code::mapped_bytes(section) - (entry - section.rva) as usize;
        let distance = module
            .bytes
            .chunks_exact(8)
            .map(word)
            .filter_map(|va| va.checked_sub(pe.image_base() + u64::from(entry)))
            .filter(|d| *d > 0)
            .min()
            .unwrap_or(4096);
        let size = (distance.min(4096) as usize).min(section_end);
        let Some(p) = decode(pe, entry, executable(pe, entry, size)?)? else {
            return Ok(false);
        };
        ensure!(self.plans.len() < 8192, "delegate initializer cache full");
        let plan = validate(&types.metadata, types, module, &self.metadata, p)?;
        ensure!(
            super::domain::module_byte(pe, plan.metadata_guard, true)? == 0,
            "metadata guard not initially clear"
        );
        let guard = vm.set_initialized_byte(plan.metadata_guard, 0)?;
        self.plans.insert(key.clone(), (plan, guard));
        Ok(true)
    }

    pub(crate) fn execute(
        &mut self,
        key: &(String, u32),
        vm: &mut crate::native_image::ImageRuntime,
        types: &RegisteredTypes,
    ) -> Result<()> {
        let compiler = self.initialize_compiler(types)?;
        let dummy_method_token = compiler.dummy_method_token;
        let (plan, guard) = self
            .plans
            .get(key)
            .context("unprepared delegate initializer")?;
        vm.invoke(guard.clone(), &[])?;
        if self.initialized_fields.contains(&(plan.owner, plan.flag)) {
            return Ok(());
        }
        ensure!(
            dummy_method_token == plan.dummy_method,
            "Burst compiler profile changed"
        );
        self.initialized_fields.try_reserve(1)?;
        let root_count = self
            .rooted_delegates
            .len()
            .checked_add(plan.delegates.len())
            .context("delegate root count overflow")?;
        ensure!(root_count <= 131072, "too many rooted IL2CPP delegates");
        self.rooted_delegates.try_reserve(plan.delegates.len())?;
        self.delegates.try_reserve(plan.delegates.len())?;
        self.initialized_fields.insert((plan.owner, plan.flag));
        // Native fallback: Compile(delegate,true) roots the static delegate;
        // Marshal.GetDelegateForFunctionPointer returns that delegate with its
        // original closed generic type. Strong domain-owned entries represent
        // these roots. No native address enters the guest or the Rust process.
        for (field, target) in &plan.delegates {
            let handle = self.rooted_delegates.len();
            self.rooted_delegates.push(target.clone());
            self.delegates.insert((plan.owner, *field), handle);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LoadedModule;
    use std::{fs, path::PathBuf};
    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn installed_burst_rejects_redirected_generic_and_wrong_field_before_publication() -> Result<()>
    {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let native = fs::read(root.join("GameAssembly.dll"))?;
        let metadata =
            fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let pe = PeData::parse(&native)?;
        // The negative samples change only a borrowed input copy. Preserve
        // method/field names, tokens, and signatures, but redirect either a
        // generic call or the native static field store.
        for (rva, bytes, expected_error) in [
            (
                0x2792b57u32,
                &[0, 0, 0, 0][..],
                "generic method registration",
            ),
            (0x2792b85, &[16][..], "typed static field"),
        ] {
            let mut copy = native.clone();
            let section = pe
                .sections()
                .iter()
                .find(|s| crate::code::within_section(s, rva, bytes.len()))
                .context("test RVA")?;
            let at = (section.file_offset + (rva - section.rva)) as usize;
            copy[at..at + bytes.len()].copy_from_slice(bytes);
            let mut game = LoadedModule::load(metadata.clone(), copy)?;
            let fault = game
                .invoke_static_token("Unity.Collections.dll", 0x060000be, &[])
                .unwrap_err();
            assert!(format!("{fault:#}").contains(expected_error), "{fault:#}");
            assert!(game.burst_compiler().is_none());
            assert!(game.static_delegate(10328, 0x040001f8).is_none());
            assert!(game.static_delegate(10328, 0x040001f9).is_none());
        }
        Ok(())
    }
}
