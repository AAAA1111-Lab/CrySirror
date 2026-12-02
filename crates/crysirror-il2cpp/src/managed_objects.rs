// SPDX-License-Identifier: MPL-2.0
//! Allocations of ordinary v27 managed classes. The original TypeDef and field
//! layout live in the IL2CPP domain. A private CLR Object[] holds the traced
//! reference slots and an RAII GC root retains it. It is never exposed as the
//! allocated object's CLR type. No on-disk or host pointer is a guest reference.
use crate::{
    UsageIdentity,
    class_layout::FieldStorage,
    clr::{self, MethodHandle, Runtime, TypeHandle, Value, heap::RootedObject, value::ObjectData},
    native_image::ImageRuntime,
    types::RegisteredTypes,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{HashMap, HashSet},
    hash::BuildHasher,
    sync::{Arc, LazyLock, Mutex},
};

const MAX_OBJECTS: usize = 16_384;
const MAX_TOTAL: usize = 32 << 20;
const MAX_INSTANCE: usize = 1 << 20;
const MAX_FIELDS: usize = 4096;
const MAX_FACTORIES: usize = 1024;
const MAX_LAYOUT_BYTES: usize = 4 << 20;
const HEADER: u32 = 16;

#[derive(Clone)]
struct Slot {
    owner: u32,
    token: u32,
    offset: u32,
    width: u32,
    reference: Option<usize>,
}
struct Shape {
    owner: u32,
    assignable: HashSet<UsageIdentity>,
    payload: usize,
    charge: usize,
    references: usize,
    fields: Vec<Slot>,
}

impl Shape {
    fn read(types: &RegisteredTypes, owner: u32) -> Result<Self> {
        let (object, object_index) =
            types
                .metadata
                .by_value_type_index("mscorlib.dll", "System", "Object")?;
        let mut seen = HashSet::new();
        let mut class = owner;
        let mut fields = Vec::new();
        let mut references = 0;
        let mut total = 0;
        loop {
            ensure!(
                seen.len() < 128 && seen.insert(class),
                "unsupported or cyclic IL2CPP object ancestry"
            );
            let (flags, features) = types.metadata.object_flags(class)?;
            ensure!(
                flags & (0x20 | 0x1000 | 0x10) == 0 && features & (1 | 2 | 4 | 32) == 0,
                "object needs interface, explicit, value-type, finalizer, or interop semantics"
            );
            if class == owner {
                ensure!(flags & 0x80 == 0, "cannot allocate abstract IL2CPP class")
            }
            let layout = types.class_layout(class)?;
            if class == owner {
                total = layout.instance_size
            }
            ensure!(
                layout.instance_size >= HEADER
                    && layout.instance_size <= total
                    && total as usize <= MAX_INSTANCE,
                "unsupported managed object size"
            );
            ensure!(
                !(layout.image == "mscorlib.dll"
                    && layout.namespace == "System"
                    && matches!(
                        layout.name,
                        "String"
                            | "Array"
                            | "Delegate"
                            | "MulticastDelegate"
                            | "Exception"
                            | "MarshalByRefObject"
                    ))
                    && !(layout.image == "UnityEngine.CoreModule.dll"
                        && layout.namespace == "UnityEngine"
                        && layout.name == "Object"),
                "object requires its specialized runtime allocator"
            );
            for field in layout.fields {
                let FieldStorage::Instance { offset } = field.storage else {
                    continue;
                };
                let width = field
                    .width
                    .context("indeterminate IL2CPP instance field width")?;
                ensure!(
                    field.type_modifiers == 0
                        && offset >= HEADER
                        && offset.checked_add(width).is_some_and(|end| end <= total)
                        && fields.len() < MAX_FIELDS,
                    "invalid or excessive IL2CPP instance field"
                );
                let reference = match field.type_tag {
                    2..=0x0d | 0x18 | 0x19 => None,
                    0x0e | 0x12 | 0x15 | 0x1c | 0x1d => {
                        ensure!(
                            width == 8 && offset.is_multiple_of(8),
                            "misaligned managed reference field"
                        );
                        if matches!(field.type_tag, 0x12 | 0x15 | 0x1d) {
                            types.class_identity(field.type_index)?;
                        }
                        let index = references;
                        references += 1;
                        Some(index)
                    }
                    tag => bail!("unsupported managed instance field tag {tag:#x}"),
                };
                fields.try_reserve(1)?;
                fields.push(Slot {
                    owner: class,
                    token: field.token,
                    offset,
                    width,
                    reference,
                });
            }
            let parent = types.metadata.parent_type(class)?;
            if class == object {
                ensure!(parent == u32::MAX, "invalid System.Object parent");
                break;
            }
            class = if parent == object_index {
                object
            } else {
                types.class_definition(parent)?
            };
        }
        fields.sort_unstable_by_key(|f| f.offset);
        ensure!(
            fields
                .windows(2)
                .all(|p| p[0].offset + p[0].width <= p[1].offset),
            "overlapping instance fields require explicit layout support"
        );
        let payload = (total - HEADER) as usize;
        let charge = total as usize
            + references * std::mem::size_of::<Value>()
            + std::mem::size_of::<Instance>();
        Ok(Self {
            owner,
            assignable: nominal_types(types, types.metadata.definition_byval(owner)?)?,
            payload,
            charge,
            references,
            fields,
        })
    }
}

struct Instance {
    shape: Arc<Shape>,
    bytes: Vec<u8>,
    root: RootedObject,
    _ticket: Ticket,
}

// Numeric transport is limited to I4. Keep active identities disjoint across
// runtimes and from the positive UnityEngine.Object IDs. Only the domain's
// table can authenticate a ticket. No production API casts an I4 to ObjectRef.
static LIVE: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);
struct Ticket(i32);
impl Ticket {
    fn issue(object: clr::ObjectRef) -> clr::Result<Self> {
        let mut live = LIVE
            .lock()
            .map_err(|_| clr::Error::Host("guest identity lock poisoned".into()))?;
        live.try_reserve(1).map_err(limit)?;
        for salt in 0..32u8 {
            let candidate = (live.hasher().hash_one((object, salt)) as u32 | 0x8000_0000) as i32;
            if live.insert(candidate) {
                return Ok(Self(candidate));
            }
        }
        Err(clr::Error::ResourceLimit(
            "managed object identity space exhausted".into(),
        ))
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        LIVE.lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

#[derive(Default)]
struct Store {
    registration: Option<Arc<()>>,
    heap_id: Option<u64>,
    instances: HashMap<i32, Instance>,
    vectors: HashMap<u32, Vector>,
    vector_tickets: HashMap<i32, u32>,
    tickets: HashMap<clr::ObjectRef, i32>,
    statics: HashMap<(u32, u32), RootedObject>,
    pending: usize,
    bytes: usize,
}

fn limit(error: impl std::fmt::Display) -> clr::Error {
    clr::Error::ResourceLimit(error.to_string())
}
fn lock(st: &Mutex<Store>) -> clr::Result<std::sync::MutexGuard<'_, Store>> {
    st.lock()
        .map_err(|_| clr::Error::Host("managed object store poisoned".into()))
}

struct Reservation<'a> {
    store: &'a Mutex<Store>,
    charge: usize,
    published: bool,
}
impl<'a> Reservation<'a> {
    fn new(store: &'a Mutex<Store>, shape: &Shape, heap: u64) -> clr::Result<Self> {
        let mut st = lock(store)?;
        if st.heap_id != Some(heap) {
            return Err(clr::Error::Host("foreign IL2CPP allocation domain".into()));
        }
        if st.instances.len() + st.vectors.len() + st.pending >= MAX_OBJECTS
            || st.bytes + shape.charge > MAX_TOTAL
        {
            return Err(clr::Error::ResourceLimit(
                "IL2CPP managed object budget exhausted".into(),
            ));
        }
        st.bytes += shape.charge;
        st.pending += 1;
        Ok(Self {
            store,
            charge: shape.charge,
            published: false,
        })
    }
    fn publish(
        mut self,
        shape: Arc<Shape>,
        bytes: Vec<u8>,
        root: RootedObject,
    ) -> clr::Result<i32> {
        let mut st = lock(self.store)?;
        st.instances.try_reserve(1).map_err(limit)?;
        st.tickets.try_reserve(1).map_err(limit)?;
        let ticket = Ticket::issue(root.object())?;
        let id = ticket.0;
        st.tickets.insert(root.object(), id);
        st.instances.insert(
            id,
            Instance {
                shape,
                bytes,
                root,
                _ticket: ticket,
            },
        );
        st.pending -= 1;
        self.published = true;
        Ok(id)
    }
}
impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if !self.published {
            let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
            st.pending -= 1;
            st.bytes -= self.charge;
        }
    }
}

fn allocate(
    runtime: &mut Runtime,
    store: &Mutex<Store>,
    shape: &Arc<Shape>,
    guard: &MethodHandle,
) -> clr::Result<i32> {
    let reservation = Reservation::new(store, shape, runtime.heap.id())?;
    let element_type = TypeHandle::builtin(0x1c); // private System.Object[] storage
    runtime.heap.check_array_allocation_for_type(
        &element_type,
        shape.references,
        1,
        &Value::Null,
    )?;
    let mut elements = Vec::new();
    elements
        .try_reserve_exact(shape.references)
        .map_err(limit)?;
    elements.resize(shape.references, Value::Null);
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(shape.payload).map_err(limit)?;
    bytes.resize(shape.payload, 0);
    let object = runtime.heap.allocate(ObjectData::Array {
        element_type,
        lengths: vec![shape.references],
        lower_bounds: vec![0],
        elements,
    })?;
    let root = runtime.root(object)?;
    // object_new allocates before running ClassInit. Reentrancy must not hold
    // the object-table lock; on exception the local root and budget are released.
    if runtime.invoke(guard.clone(), &[])?.is_some() {
        return Err(clr::Error::InvalidProgram(
            "non-void IL2CPP allocation class initializer".into(),
        ));
    }
    reservation.publish(shape.clone(), bytes, root)
}

#[derive(Default)]
pub(crate) struct ManagedObjects {
    store: Arc<Mutex<Store>>,
    factories: HashMap<u32, (MethodHandle, MethodHandle)>,
    layout_bytes: usize,
    empty_methods: HashMap<u32, MethodHandle>,
    field_methods: HashMap<(u32, u32, bool, bool), MethodHandle>,
}
impl ManagedObjects {
    pub(crate) fn allocator(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        owner: u32,
        ensure_initialized: MethodHandle,
    ) -> Result<MethodHandle> {
        let shared = vm.shared_runtime();
        let mut runtime = shared.lock()?;
        {
            let st = lock(&self.store)?;
            ensure!(
                st.registration
                    .as_ref()
                    .is_none_or(|id| Arc::ptr_eq(id, &types.registration_id))
                    && st.heap_id.is_none_or(|id| id == runtime.heap.id()),
                "foreign IL2CPP object domain"
            );
        }
        if let Some((guard, method)) = self.factories.get(&owner) {
            ensure!(
                *guard == ensure_initialized,
                "conflicting object initializer"
            );
            return Ok(method.clone());
        }
        ensure!(
            self.factories.len() < MAX_FACTORIES,
            "IL2CPP object factory budget exhausted"
        );
        self.factories.try_reserve(1)?;
        let shape = Arc::new(Shape::read(types, owner)?);
        let layout_bytes = self.layout_bytes
            + shape.fields.capacity() * std::mem::size_of::<Slot>()
            + std::mem::size_of::<Shape>();
        ensure!(
            layout_bytes <= MAX_LAYOUT_BYTES,
            "IL2CPP object layout budget exhausted"
        );
        let store = self.store.clone();
        let guard = ensure_initialized.clone();
        let method = runtime
            .define_scalar_factory(move |runtime| allocate(runtime, &store, &shape, &guard))?;
        let mut st = lock(&self.store)?;
        st.registration = Some(types.registration_id.clone());
        st.heap_id = Some(runtime.heap.id());
        self.factories
            .insert(owner, (ensure_initialized, method.clone()));
        self.layout_bytes = layout_bytes;
        Ok(method)
    }
}

// The CLR array is private backing storage. Exact IL2CPP element identity is
// kept alongside the root; CLR corlib TypeHandles from a different metadata
// universe are never synthesized for game classes.
struct Vector {
    root: RootedObject,
    ticket: Ticket,
    length: usize,
    array_bases: Arc<HashSet<UsageIdentity>>,
    element_types: Arc<HashSet<UsageIdentity>>,
}

fn ref_identity(types: &RegisteredTypes, index: u32) -> Result<UsageIdentity> {
    let va = types
        .table
        .get(index as usize)
        .context("missing IL2CPP reference descriptor")?;
    let row = crate::types::data(&types.pe, types.arch, va, 16)?;
    ensure!(row[11] == 0, "modified IL2CPP reference type");
    match row[10] {
        0x0e | 0x1c => {
            let name = if row[10] == 0xe { "String" } else { "Object" };
            let (type_def, _) = types
                .metadata
                .by_value_type_index("mscorlib", "System", name)?;
            ensure!(
                types.arch.word(row) == u64::from(type_def),
                "invalid corlib reference type"
            );
            Ok(UsageIdentity::Class { type_def })
        }
        0x12 | 0x15 | 0x1d => {
            let identity = types.class_identity(index)?;
            if let UsageIdentity::GenericClass { type_def, .. } = &identity {
                let open = types.metadata.definition_byval(*type_def)?;
                let va = types
                    .table
                    .get(open as usize)
                    .context("missing open field type")?;
                ensure!(
                    crate::types::data(&types.pe, types.arch, va, 16)?[10] == 0x12,
                    "generic value type is not a reference"
                );
            }
            Ok(identity)
        }
        tag => bail!("unsupported IL2CPP reference descriptor {tag:#x}"),
    }
}

fn nominal_types(types: &RegisteredTypes, index: u32) -> Result<HashSet<UsageIdentity>> {
    fn visit(
        types: &RegisteredTypes,
        index: u32,
        result: &mut HashSet<UsageIdentity>,
        path: &mut Vec<u32>,
    ) -> Result<()> {
        ensure!(
            result.len() < 256 && path.len() < 64 && !path.contains(&index),
            "invalid managed type hierarchy"
        );
        let id = ref_identity(types, index)?;
        if !result.insert(id.clone()) {
            return Ok(());
        }
        if let UsageIdentity::Class { type_def } = id {
            path.push(index);
            let parent = types.metadata.parent_type(type_def)?;
            if parent != u32::MAX {
                visit(types, parent, result, path)?;
            }
            for interface in types.metadata.object_interfaces(type_def)? {
                visit(types, interface, result, path)?;
            }
            path.pop();
        }
        Ok(())
    }
    let mut result = HashSet::new();
    visit(types, index, &mut result, &mut vec![])?;
    result.insert(UsageIdentity::Class {
        type_def: types.metadata.named_type("mscorlib", "System", "Object")?,
    });
    Ok(result)
}

struct FieldTarget {
    nominal: UsageIdentity,
    array_element: Option<(u32, UsageIdentity, bool)>,
}
impl FieldTarget {
    fn read(types: &RegisteredTypes, index: u32) -> Result<Self> {
        let nominal = ref_identity(types, index)?;
        let special = match &nominal {
            UsageIdentity::VectorClass { element } => Some((*element, true)),
            UsageIdentity::GenericClass {
                type_def,
                arguments,
            } if arguments.len() == 1 => {
                // SZ arrays implement these corlib collection interfaces. Limit
                // mutable-interface assignments to identical element identities.
                let names = [
                    ("IReadOnlyList`1", true),
                    ("IReadOnlyCollection`1", true),
                    ("IEnumerable`1", true),
                    ("IList`1", false),
                    ("ICollection`1", false),
                ];
                let mut found = None;
                for (name, covariant) in names {
                    if types
                        .metadata
                        .named_type("mscorlib", "System.Collections.Generic", name)?
                        == *type_def
                    {
                        found = Some((arguments[0], covariant));
                        break;
                    }
                }
                found
            }
            _ => None,
        };
        let array_element = if let Some((i, covariant)) = special {
            // Value-type elements are outside this reference-vector adapter.
            // The nominal class still accepts a compatible real object or null.
            let va = types
                .table
                .get(i as usize)
                .context("missing generic field argument")?;
            let tag = crate::types::data(&types.pe, types.arch, va, 16)?[10];
            if matches!(tag, 0x0e | 0x12 | 0x15 | 0x1c | 0x1d) {
                Some((i, ref_identity(types, i)?, covariant))
            } else {
                None
            }
        } else {
            None
        };
        Ok(Self {
            nominal,
            array_element,
        })
    }
    fn checked(&self, st: &Store, id: i32) -> clr::Result<Option<clr::ObjectRef>> {
        if id == 0 {
            return Ok(None);
        }
        if let Some(o) = st.instances.get(&id) {
            if o.shape.assignable.contains(&self.nominal) {
                return Ok(Some(o.root.object()));
            }
        } else if let Some(element) = st.vector_tickets.get(&id) {
            let v = st
                .vectors
                .get(element)
                .ok_or_else(|| clr::Error::Host("invalid array identity".into()))?;
            if v.array_bases.contains(&self.nominal)
                || self
                    .array_element
                    .as_ref()
                    .is_some_and(|(expected, class, covariant)| {
                        expected == element || *covariant && v.element_types.contains(class)
                    })
            {
                return Ok(Some(v.root.object()));
            }
        } else {
            return Err(clr::Error::Host(
                "unknown or foreign managed reference".into(),
            ));
        }
        Err(clr::Error::Host(
            "incompatible or unsupported IL2CPP reference assignment".into(),
        ))
    }
}

fn empty_vector(
    runtime: &mut Runtime,
    store: &Mutex<Store>,
    element: u32,
    array_bases: &Arc<HashSet<UsageIdentity>>,
    element_types: &Arc<HashSet<UsageIdentity>>,
) -> clr::Result<i32> {
    let mut st = lock(store)?;
    if st.heap_id != Some(runtime.heap.id()) {
        return Err(clr::Error::Host("foreign array runtime".into()));
    }
    if let Some(v) = st.vectors.get(&element) {
        return Ok(v.ticket.0);
    }
    let charge = std::mem::size_of::<Vector>() + 64;
    if st.instances.len() + st.vectors.len() + st.pending >= MAX_OBJECTS
        || st.bytes + charge > MAX_TOTAL
    {
        return Err(limit("managed empty array budget exhausted"));
    }
    st.vectors.try_reserve(1).map_err(limit)?;
    st.vector_tickets.try_reserve(1).map_err(limit)?;
    st.tickets.try_reserve(1).map_err(limit)?;
    let object = runtime.heap.allocate(ObjectData::Array {
        element_type: TypeHandle::builtin(0x1c),
        lengths: vec![0],
        lower_bounds: vec![0],
        elements: vec![],
    })?;
    let root = runtime.root(object)?;
    let ObjectData::Array { elements, .. } = runtime.heap.get(object)? else {
        return Err(clr::Error::Host("empty vector allocation failed".into()));
    };
    let length = elements.len();
    let ticket = Ticket::issue(object)?;
    let id = ticket.0;
    st.vector_tickets.insert(id, element);
    st.tickets.insert(object, id);
    st.vectors.insert(
        element,
        Vector {
            ticket,
            root,
            length,
            array_bases: array_bases.clone(),
            element_types: element_types.clone(),
        },
    );
    st.bytes += charge;
    Ok(id)
}

struct ReferenceField {
    key: (u32, u32),
    target: FieldTarget,
    receiver: Option<UsageIdentity>,
}
impl ReferenceField {
    fn access(
        &self,
        runtime: &mut Runtime,
        store: &Mutex<Store>,
        args: &[Value],
        write: bool,
    ) -> clr::Result<Option<Value>> {
        let mut st = lock(store)?;
        if st.heap_id != Some(runtime.heap.id()) {
            return Err(clr::Error::Host("foreign reference field runtime".into()));
        }
        if args.len() != usize::from(self.receiver.is_some()) + usize::from(write) {
            return Err(clr::Error::InvalidProgram(
                "invalid IL2CPP reference accessor arity".into(),
            ));
        }
        let source = if let Some(expected) = &self.receiver {
            let id = args[0].as_i32()?;
            if id == 0 {
                return Err(clr::Error::Managed {
                    type_name: "System.NullReferenceException".into(),
                    message: "null IL2CPP field receiver".into(),
                    stack_trace: vec![],
                });
            }
            let o = st
                .instances
                .get(&id)
                .ok_or_else(|| clr::Error::Host("unknown IL2CPP field receiver".into()))?;
            if !o.shape.assignable.contains(expected) {
                return Err(clr::Error::Host(
                    "incompatible IL2CPP field receiver".into(),
                ));
            }
            let slot = o
                .shape
                .fields
                .iter()
                .find(|f| (f.owner, f.token) == self.key)
                .and_then(|f| f.reference)
                .ok_or_else(|| clr::Error::Host("unmapped IL2CPP reference field".into()))?;
            Some((o.root.object(), slot))
        } else {
            None
        };
        if write {
            let target = self.target.checked(&st, args[args.len() - 1].as_i32()?)?;
            if let Some((object, slot)) = source {
                let ObjectData::Array { elements, .. } = runtime.heap.get_mut(object)? else {
                    return Err(clr::Error::Host("invalid object reference storage".into()));
                };
                let field = elements
                    .get_mut(slot)
                    .ok_or_else(|| clr::Error::Host("invalid object reference slot".into()))?;
                *field = target.map_or(Value::Null, Value::Object);
            } else if let Some(obj) = target {
                let root = runtime.root(obj)?;
                st.statics.try_reserve(1).map_err(limit)?;
                st.statics.insert(self.key, root);
            } else {
                st.statics.remove(&self.key);
            }
            Ok(None)
        } else {
            let object = if let Some((object, slot)) = source {
                let ObjectData::Array { elements, .. } = runtime.heap.get(object)? else {
                    return Err(clr::Error::Host("invalid object reference storage".into()));
                };
                match elements.get(slot) {
                    Some(Value::Null) => None,
                    Some(Value::Object(o)) => Some(*o),
                    _ => return Err(clr::Error::Host("invalid object reference slot".into())),
                }
            } else {
                st.statics.get(&self.key).map(|r| r.object())
            };
            let id = object
                .map(|o| {
                    st.tickets
                        .get(&o)
                        .copied()
                        .ok_or_else(|| clr::Error::Host("untracked managed reference".into()))
                })
                .transpose()?
                .unwrap_or(0);
            Ok(Some(Value::I32(id)))
        }
    }
}

impl ManagedObjects {
    fn bind_domain(&self, heap: u64, types: &RegisteredTypes) -> Result<()> {
        let mut st = lock(&self.store)?;
        ensure!(
            st.registration
                .as_ref()
                .is_none_or(|old| Arc::ptr_eq(old, &types.registration_id))
                && st.heap_id.is_none_or(|old| old == heap),
            "foreign managed object domain"
        );
        st.registration
            .get_or_insert_with(|| types.registration_id.clone());
        st.heap_id = Some(heap);
        Ok(())
    }
    pub(crate) fn link_empty(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        element: u32,
    ) -> Result<MethodHandle> {
        let shared = vm.shared_runtime();
        let mut runtime = shared.lock()?;
        self.bind_domain(runtime.heap.id(), types)?;
        if let Some(m) = self.empty_methods.get(&element) {
            return Ok(m.clone());
        }
        ensure!(
            self.empty_methods.len() < 1024,
            "managed empty-array link limit"
        );
        let va = types
            .table
            .get(element as usize)
            .context("invalid empty array element index")?;
        let row = crate::types::data(&types.pe, types.arch, va, 16)?;
        ensure!(
            row[8..10] == [0, 0] && types.registered_index(3, va)? == element,
            "expected canonical vector element descriptor"
        );
        let elements = Arc::new(nominal_types(types, element)?);
        let array = types
            .metadata
            .by_value_type_index("mscorlib", "System", "Array")?
            .1;
        let bases = Arc::new(nominal_types(types, array)?);
        self.empty_methods.try_reserve(1)?;
        let store = self.store.clone();
        let method = runtime.define_scalar_factory(move |rt| {
            empty_vector(rt, &store, element, &bases, &elements)
        })?;
        self.empty_methods.insert(element, method.clone());
        Ok(method)
    }
    pub(crate) fn link_ref_field(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        owner: u32,
        offset: u32,
        static_field: bool,
        write: bool,
    ) -> Result<MethodHandle> {
        let shared = vm.shared_runtime();
        let mut runtime = shared.lock()?;
        self.bind_domain(runtime.heap.id(), types)?;
        let key = (owner, offset, static_field, write);
        if let Some(m) = self.field_methods.get(&key) {
            return Ok(m.clone());
        }
        ensure!(
            self.field_methods.len() < 4096,
            "managed reference field link limit"
        );
        let field = if static_field {
            types.class_layout(owner)?.static_field_at(offset)?.clone()
        } else {
            let (object, object_index) = types
                .metadata
                .by_value_type_index("mscorlib", "System", "Object")?;
            let mut current = owner;
            let mut seen = HashSet::new();
            let mut found = None;
            loop {
                ensure!(
                    seen.len() < 128 && seen.insert(current),
                    "invalid instance field ancestry"
                );
                for f in types.class_layout(current)?.fields {
                    if f.storage == (FieldStorage::Instance { offset }) {
                        ensure!(
                            found.replace(f).is_none(),
                            "ambiguous instance field offset"
                        );
                    }
                }
                if current == object {
                    break;
                }
                let parent = types.metadata.parent_type(current)?;
                current = if parent == object_index {
                    object
                } else {
                    types.class_definition(parent)?
                };
            }
            found.context("unknown instance field offset")?
        };
        ensure!(
            field.width == Some(8) && field.type_modifiers == 0 && field.attributes & 0x100 == 0,
            "unsupported managed reference field storage"
        );
        let access = ReferenceField {
            key: (field.owner, field.token),
            target: FieldTarget::read(types, field.type_index)?,
            receiver: (!static_field).then_some(UsageIdentity::Class { type_def: owner }),
        };
        self.field_methods.try_reserve(1)?;
        let store = self.store.clone();
        let callback = Arc::new(move |rt: &mut Runtime, args: &[Value]| {
            access.access(rt, &store, args, write)
        });
        let m = runtime.define_scalar_callback(
            usize::from(!static_field) + usize::from(write),
            !write,
            callback,
        )?;
        self.field_methods.insert(key, m.clone());
        Ok(m)
    }
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FieldValue {
    Scalar(Vec<u8>),
    Reference(Option<clr::ObjectRef>),
}
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct InstanceField {
    pub token: u32,
    pub owner: u32,
    pub offset: u32,
    pub value: FieldValue,
}
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct InstanceSnapshot {
    pub type_def: u32,
    pub fields: Vec<InstanceField>,
}
#[cfg(test)]
impl ManagedObjects {
    pub(crate) fn static_reference(&self, owner: u32, field_token: u32) -> Result<Option<i32>> {
        let st = lock(&self.store)?;
        st.statics
            .get(&(owner, field_token))
            .map(|r| {
                st.tickets
                    .get(&r.object())
                    .copied()
                    .context("untracked static reference")
            })
            .transpose()
    }
    pub(crate) fn vector(&self, reference: clr::ObjectRef) -> Result<(u32, usize)> {
        let st = lock(&self.store)?;
        let id = st
            .tickets
            .get(&reference)
            .context("foreign or unknown vector")?;
        let element = *st.vector_tickets.get(id).context("expected empty array")?;
        Ok((
            element,
            st.vectors.get(&element).context("missing array")?.length,
        ))
    }
    pub(crate) fn instances(&self, owner: u32) -> Result<Vec<i32>> {
        let st = lock(&self.store)?;
        let mut ids = st
            .instances
            .iter()
            .filter(|(_, o)| o.shape.owner == owner)
            .map(|(k, _)| *k)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        Ok(ids)
    }
    pub(crate) fn inspect(&self, runtime: &Runtime, handle: i32) -> Result<InstanceSnapshot> {
        let st = lock(&self.store)?;
        ensure!(
            st.heap_id == Some(runtime.heap.id()),
            "foreign IL2CPP object domain"
        );
        let instance = st
            .instances
            .get(&handle)
            .context("unknown IL2CPP managed object")?;
        let ObjectData::Array { elements, .. } = runtime.heap.get(instance.root.object())? else {
            bail!("invalid guest reference storage")
        };
        let mut fields = Vec::new();
        for f in &instance.shape.fields {
            let value = if let Some(i) = f.reference {
                let value = elements.get(i).context("invalid reference slot")?;
                FieldValue::Reference(match value {
                    Value::Null => None,
                    Value::Object(o) => Some(*o),
                    _ => bail!("invalid reference field value"),
                })
            } else {
                let offset = (f.offset - HEADER) as usize;
                FieldValue::Scalar(instance.bytes[offset..offset + f.width as usize].to_vec())
            };
            fields.push(InstanceField {
                owner: f.owner,
                token: f.token,
                offset: f.offset,
                value,
            });
        }
        Ok(InstanceSnapshot {
            type_def: instance.shape.owner,
            fields,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Metadata;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn collection_during_initializer_and_failed_publication_keep_root_counts_correct() -> Result<()>
    {
        let vm = ImageRuntime::new(Default::default());
        let shared = vm.shared_runtime();
        let mut clr = shared.lock()?;
        let store = Arc::new(Mutex::new(Store {
            heap_id: Some(clr.heap.id()),
            ..Default::default()
        }));
        let shape = Arc::new(Shape {
            owner: 7,
            assignable: Default::default(),
            payload: 0,
            charge: 32,
            references: 0,
            fields: vec![],
        });
        let called = Arc::new(AtomicUsize::new(0));
        let saved = called.clone();
        let success = clr.define_scalar_runtime_action(move |rt| {
            assert_eq!(rt.heap.stats().rooted_objects, 1);
            rt.collect_garbage()?;
            saved.fetch_add(1, Ordering::Relaxed);
            Ok(())
        })?;
        let id = allocate(&mut clr, &store, &shape, &success)?;
        assert!(id < 0);
        assert_eq!(called.load(Ordering::Relaxed), 1);
        clr.collect_garbage()?;
        let root = lock(&store)?.instances.get(&id).unwrap().root.object();
        assert!(clr.heap.is_live(root));
        let failure = clr.define_scalar_runtime_action(|rt| {
            assert_eq!(rt.heap.stats().rooted_objects, 2);
            rt.collect_garbage()?;
            Err(clr::Error::Host("initializer failed".into()))
        })?;
        assert!(allocate(&mut clr, &store, &shape, &failure).is_err());
        assert_eq!(clr.heap.stats().rooted_objects, 1);
        assert_eq!(lock(&store)?.instances.len(), 1);
        assert_eq!(lock(&store)?.pending, 0);
        assert_eq!(lock(&store)?.bytes, 32);
        {
            let mut st = lock(&store)?;
            st.bytes = MAX_TOTAL;
        }
        assert!(allocate(&mut clr, &store, &shape, &success).is_err());
        assert_eq!(called.load(Ordering::Relaxed), 1);
        drop(store);
        clr.collect_garbage()?;
        assert!(!clr.heap.is_live(root));
        Ok(())
    }

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn original_resolver_allocation_has_the_exact_type_defaults_and_domain_ownership() -> Result<()>
    {
        let dir = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let original = fs::read(dir.join("GameAssembly.dll"))?;
        let bytes = fs::read(dir.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let md = Metadata::parse(&bytes)?;
        let types = RegisteredTypes::parse(&md, &original)?;
        let owner = md
            .by_value_type_index(
                "MessagePack.dll",
                "MessagePack.Resolvers",
                "StaticCompositeResolver",
            )?
            .0;
        let mut vm = ImageRuntime::new(Default::default());
        let shared = vm.shared_runtime();
        let guard = shared.lock()?.define_scalar_action(|| Ok(()))?;
        let mut objects = ManagedObjects::default();
        let factory = objects.allocator(&mut vm, &types, owner, guard.clone())?;
        assert_eq!(
            objects.allocator(&mut vm, &types, owner, guard.clone())?,
            factory
        );
        let a = vm.invoke(factory.clone(), &[])?.unwrap().as_i32()?;
        let b = vm.invoke(factory, &[])?.unwrap().as_i32()?;
        assert_ne!(a, b);
        assert_eq!(objects.instances(owner)?.len(), 2);
        shared.lock()?.collect_garbage()?;
        let a = objects.inspect(&shared.lock()?, a)?;
        assert_eq!((a.type_def, a.fields.len()), (6148, 3));
        assert_eq!(
            a.fields
                .iter()
                .map(|f| (f.owner, f.token, f.offset))
                .collect::<Vec<_>>(),
            [
                (6148, 0x0400018e, 16),
                (6148, 0x0400018f, 24),
                (6148, 0x04000190, 32)
            ]
        );
        assert_eq!(a.fields[0].value, FieldValue::Scalar(vec![0]));
        assert_eq!(a.fields[1].value, FieldValue::Reference(None));
        assert_eq!(a.fields[2].value, FieldValue::Reference(None));
        assert!(objects.inspect(&shared.lock()?, 0).is_err());
        let mut other = ImageRuntime::new(Default::default());
        assert!(objects.inspect(&other.shared_runtime().lock()?, b).is_err());
        assert!(
            objects
                .allocator(&mut other, &types, owner, guard.clone())
                .is_err()
        );
        let other_runtime = other.shared_runtime();
        let other_guard = other_runtime.lock()?.define_scalar_action(|| Ok(()))?;
        let mut other_objects = ManagedObjects::default();
        let other_factory = other_objects.allocator(&mut other, &types, owner, other_guard)?;
        let foreign = other.invoke(other_factory, &[])?.unwrap().as_i32()?;
        assert_ne!(foreign, b);
        assert!(objects.inspect(&shared.lock()?, foreign).is_err());
        assert!(other_objects.inspect(&other_runtime.lock()?, b).is_err());
        // Interface, primitive value and specialized CLR string storage.
        for bad in [
            5986,
            md.by_value_type_index("mscorlib.dll", "System", "Int32")?.0,
            md.by_value_type_index("mscorlib.dll", "System", "String")?
                .0,
        ] {
            assert!(
                objects
                    .allocator(&mut vm, &types, bad, guard.clone())
                    .is_err()
            );
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn original_empty_vectors_reference_field_roundtrips_reject_invalid_assignments() -> Result<()>
    {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let pe = fs::read(root.join("GameAssembly.dll"))?;
        let bytes = fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let md = Metadata::parse(&bytes)?;
        let ty = RegisteredTypes::parse(&md, &pe)?;
        let (mut vm, mut objects) = (
            ImageRuntime::new(Default::default()),
            ManagedObjects::default(),
        );
        let call = |vm: &mut ImageRuntime, m: &MethodHandle, ids: &[i32]| -> Result<Option<i32>> {
            Ok(vm
                .invoke(
                    m.clone(),
                    &ids.iter().copied().map(Value::I32).collect::<Vec<_>>(),
                )?
                .map(|v| v.as_i32())
                .transpose()?)
        };
        let guard = vm
            .shared_runtime()
            .lock()?
            .define_scalar_action(|| Ok(()))?;
        let factory = objects.allocator(&mut vm, &ty, 6148, guard.clone())?;
        let generated = objects.allocator(&mut vm, &ty, 13004, guard)?;
        let resolver = call(&mut vm, &factory, &[])?.unwrap();
        let generated = call(&mut vm, &generated, &[])?.unwrap();
        let formatter_arr = objects.link_empty(&mut vm, &ty, 29643)?;
        let resolver_arr = objects.link_empty(&mut vm, &ty, 29522)?;
        let generated_element = md.definition_byval(13004)?;
        let generated_arr = objects.link_empty(&mut vm, &ty, generated_element)?;
        let formatters = call(&mut vm, &formatter_arr, &[])?.unwrap();
        assert_eq!(call(&mut vm, &formatter_arr, &[])?, Some(formatters));
        let resolvers = call(&mut vm, &resolver_arr, &[])?.unwrap();
        let generated_array = call(&mut vm, &generated_arr, &[])?.unwrap();
        assert_ne!(formatters, resolvers);
        let get_instance = objects.link_ref_field(&mut vm, &ty, 6148, 0, true, false)?;
        let set_instance = objects.link_ref_field(&mut vm, &ty, 6148, 0, true, true)?;
        let get_formatters = objects.link_ref_field(&mut vm, &ty, 6148, 24, false, false)?;
        let set_formatters = objects.link_ref_field(&mut vm, &ty, 6148, 24, false, true)?;
        let get_resolvers = objects.link_ref_field(&mut vm, &ty, 6148, 32, false, false)?;
        let set_resolvers = objects.link_ref_field(&mut vm, &ty, 6148, 32, false, true)?;
        let set_generated = objects.link_ref_field(&mut vm, &ty, 13004, 0, true, true)?;
        let get_generated = objects.link_ref_field(&mut vm, &ty, 13004, 0, true, false)?;
        assert_eq!(call(&mut vm, &get_instance, &[])?, Some(0));
        assert_eq!(call(&mut vm, &get_formatters, &[resolver])?, Some(0));
        assert_eq!(call(&mut vm, &set_instance, &[resolver])?, None);
        assert_eq!(call(&mut vm, &set_generated, &[generated])?, None); // IFormatterResolver interface
        assert_eq!(
            call(&mut vm, &set_formatters, &[resolver, formatters])?,
            None
        );
        assert_eq!(call(&mut vm, &set_resolvers, &[resolver, resolvers])?, None);
        vm.shared_runtime().lock()?.collect_garbage()?;
        assert_eq!(call(&mut vm, &get_instance, &[])?, Some(resolver));
        assert_eq!(call(&mut vm, &get_generated, &[])?, Some(generated));
        assert_eq!(
            call(&mut vm, &get_formatters, &[resolver])?,
            Some(formatters)
        );
        assert_eq!(call(&mut vm, &get_resolvers, &[resolver])?, Some(resolvers));
        for bad in [resolvers, resolver, i32::MAX] {
            assert!(call(&mut vm, &set_formatters, &[resolver, bad]).is_err());
            assert_eq!(
                call(&mut vm, &get_formatters, &[resolver])?,
                Some(formatters)
            );
        }
        // GeneratedResolver[] -> IReadOnlyList<IFormatterResolver> (reference covariance).
        assert_eq!(
            call(&mut vm, &set_resolvers, &[resolver, generated_array])?,
            None
        );
        assert_eq!(
            call(&mut vm, &get_resolvers, &[resolver])?,
            Some(generated_array)
        );
        assert!(call(&mut vm, &set_instance, &[generated]).is_err());
        assert_eq!(call(&mut vm, &get_instance, &[])?, Some(resolver));
        assert!(call(&mut vm, &set_formatters, &[generated, formatters]).is_err());
        assert!(call(&mut vm, &get_formatters, &[0]).is_err());
        let snapshot = objects.inspect(&vm.shared_runtime().lock()?, resolver)?;
        let FieldValue::Reference(Some(ref_slot)) = snapshot.fields[1].value else {
            bail!("missing stored array")
        };
        assert_eq!(objects.vector(ref_slot)?, (29643, 0));
        let other = ImageRuntime::new(Default::default());
        let mut other_vm = other;
        let mut other_store = ManagedObjects::default();
        let other_empty = other_store.link_empty(&mut other_vm, &ty, 29643)?;
        let foreign = call(&mut other_vm, &other_empty, &[])?.unwrap();
        assert_ne!(foreign, formatters);
        assert!(call(&mut vm, &set_formatters, &[resolver, foreign]).is_err());
        assert_eq!(
            call(&mut vm, &get_formatters, &[resolver])?,
            Some(formatters)
        );
        assert_eq!(call(&mut vm, &set_formatters, &[resolver, 0])?, None);
        assert_eq!(call(&mut vm, &get_formatters, &[resolver])?, Some(0));
        assert_eq!(call(&mut vm, &set_instance, &[0])?, None);
        assert_eq!(call(&mut vm, &get_instance, &[])?, Some(0));
        Ok(())
    }
}
