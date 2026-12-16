// SPDX-License-Identifier: MPL-2.0
//! Initial published FastListCore<IUpdateRunner> value, with a traced backing
//! reference separate from the native count word. Only the verified original
//! readonly FastListCore<T>.Empty source without a class initializer is copied.
use super::*;
use crate::{RuntimeMetadata, burst_delegate::executable, code::Architecture};

const START: u32 = 0x22ec8c6;
const END: u32 = 0x22ec939;
const TEMPLATE: u32 = 0x413fee0;
const DESTINATION: u32 = 0x417a1d8;

#[derive(Clone, Default)]
pub(super) struct InlineList {
    // Do not merge the reference bits with the scalar tail word. The CLR
    // publishes and retains actual roots even if the list payload is copied.
    items: Option<RootedObject>,
    tail: i32,
    padding: u32,
}

fn identity(types: &RegisteredTypes, rva: u32, src: u32, dst: u32) -> Result<Option<(u32, u32)>> {
    if types.arch != Architecture::Amd64
        || types.metadata.version() != 29
        || rva != START
        || src != TEMPLATE
        || dst != DESTINATION
    {
        return Ok(None);
    }
    let m = &types.metadata;
    let list = m.named_type("LitMotion", "LitMotion.Collections", "FastListCore`1")?;
    let runner = m.named_type("LitMotion", "LitMotion", "IUpdateRunner")?;
    let dispatcher = m.named_type("LitMotion", "LitMotion", "MotionDispatcher")?;
    let value = UsageIdentity::GenericClass {
        type_def: list,
        arguments: vec![m.definition_byval(runner)?],
    };
    let layout = types.class_layout(dispatcher)?;
    let dest = layout.static_field_at(0x80)?;
    let next = layout.static_field_at(0x90)?;
    let (_, _, _, declarations) = m.layout_owner(list)?;
    let (empty, empty_ty, empty_token) = m.layout_field(declarations.start + 1)?;
    let (_, storage) = crate::types::type_row(&types.pe, types.table, empty_ty)?;
    ensure!(
        RuntimeMetadata::describe(types, src)? == value
            && RuntimeMetadata::describe(types, dst)?
                == (UsageIdentity::Class {
                    type_def: dispatcher
                })
            && layout.cctor.is_some_and(|i| i.token == 0x060002b8)
            && dest.name == "EmptyList"
            && dest.token == 0x04000134
            && types.class_identity(dest.type_index)? == value
            && next.name == "unhandledException"
            && empty == "Empty"
            && empty_token == 0x04000192
            && storage & 0x30 == 0x30
            && types.field_offset(list, 1)? == 0
            && m.class_initializer_index(list)?.is_none(),
        "unexpected original readonly runner list copy"
    );
    let hash = executable(&types.pe, rva, (END - START) as usize)?
        .iter()
        .fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    ensure!(
        hash == 0x76865e9ef860b699,
        "original runner list copy or write barrier differs"
    );
    Ok(Some((dispatcher, dest.token)))
}

impl ManagedObjects {
    pub(crate) fn copy_v29_runner_default(
        &self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        rva: u32,
        src: u32,
        dst: u32,
    ) -> Result<Option<(MethodHandle, usize)>> {
        let Some(key) = identity(types, rva, src, dst)? else {
            return Ok(None);
        };
        let shared = vm.shared_runtime();
        let mut rt = shared.lock()?;
        self.bind_domain(rt.heap.id(), types)?;
        let store = self.store.clone();
        let call = rt.define_scalar_callback(
            0,
            false,
            Arc::new(move |rt, _| {
                let source = InlineList::default();
                let mut domain = lock(&store)?;
                if domain.heap_id != Some(rt.heap.id()) {
                    return Err(clr::Error::Host("foreign runner static domain".into()));
                }
                domain.runner_lists.try_reserve(1).map_err(limit)?;
                domain.runner_lists.insert(key, source);
                Ok(None)
            }),
        )?;
        Ok(Some((call, (END - START) as usize)))
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_v29_runner_default_copy_publishes_traced_layout() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut metadata =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory = crate::metadata::player_directory::read(&mut metadata, &image)?
        .context("native metadata")?;
    let m = directory.metadata(&metadata)?;
    let types = RegisteredTypes::parse(&m, &image)?;
    let objects = ManagedObjects::default();
    let key = identity(&types, START, TEMPLATE, DESTINATION)?
        .context("registered original runner copy")?;
    assert!(identity(&types, START + 1, TEMPLATE, DESTINATION)?.is_none());
    assert!(identity(&types, START, DESTINATION, TEMPLATE)?.is_none());
    let mut vm = ImageRuntime::new(Default::default());
    let (method, consumed) = objects
        .copy_v29_runner_default(&mut vm, &types, START, TEMPLATE, DESTINATION)?
        .context("typed runner list copy")?;
    assert_eq!(consumed, (END - START) as usize);
    let odd = {
        let shared = vm.shared_runtime();
        let mut rt = shared.lock()?;
        let heap_object = rt.heap.allocate(ObjectData::Array {
            element_type: TypeHandle::builtin(0x1c),
            lengths: vec![0],
            lower_bounds: vec![0],
            elements: Vec::new().into(),
        })?;
        let root = rt.root(heap_object)?;
        lock(&objects.store)?.runner_lists.insert(
            key,
            InlineList {
                items: Some(root),
                tail: 31,
                padding: 123,
            },
        );
        heap_object
    };
    vm.invoke(method, &[])?;
    vm.shared_runtime().lock()?.collect_garbage()?;
    assert!(!vm.shared_runtime().lock()?.heap.is_live(odd));
    let domains = lock(&objects.store)?;
    let list = domains
        .runner_lists
        .get(&key)
        .context("runner array not published")?;
    assert!(list.items.is_none());
    assert_eq!((list.tail, list.padding), (0, 0));
    Ok(())
}
