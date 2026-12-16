// SPDX-License-Identifier: MPL-2.0
//! Domain-owned, collectible mixed-reference storage for the admitted v29 loop.
//! A flat array element stores the exact five unboxed lanes (40 Win64 bytes):
//! Type and UpdateFunction are managed references, the native lanes are opaque,
//! and the final scalar is the original transitive descendant count. Public
//! projection instead holds the nested value array and uses different lanes.
use super::*;
use crate::{
    clr::value::{FieldHandle, StructValue},
    playerloop_v29::VerifiedPlayerLoopV29,
};

const MAX_ROWS: usize = 1024;
const LANES: usize = 5;
fn bad(error: impl Into<String>) -> clr::Error {
    clr::Error::Unsupported(error.into())
}

#[derive(Clone)]
struct Layout {
    // Only used by the native bridge, not registered as a CLR assembly type.
    // Scope = private scalar assembly + original canonical type index.
    managed: TypeHandle,
    lanes: [FieldHandle; LANES],
}

impl Layout {
    fn new(types: &RegisteredTypes, assembly: usize, def: u32, index: u32) -> Result<Self> {
        let layout = types.class_layout(def)?;
        ensure!(layout.fields.len() == LANES && layout.instance_size == 56);
        let managed = TypeHandle::new(assembly, index);
        let lanes = std::array::from_fn(|i| {
            FieldHandle::new(assembly, layout.fields[i].token, managed.clone())
        });
        Ok(Self { managed, lanes })
    }

    fn value(&self, lanes: [Value; LANES]) -> Value {
        let mut row = StructValue::new(self.managed.clone());
        row.fields.extend(self.lanes.iter().cloned().zip(lanes));
        Value::Struct(Box::new(row))
    }

    fn lanes(&self, value: &Value) -> clr::Result<[Value; LANES]> {
        let Value::Struct(row) = value else {
            return Err(bad("PlayerLoop element is not an inline value"));
        };
        if row.ty != self.managed || row.fields.len() != LANES {
            return Err(bad("wrong nominal inline PlayerLoop value type"));
        }
        let mut result = std::array::from_fn(|_| Value::Null);
        for (i, field) in self.lanes.iter().enumerate() {
            result[i] = row
                .fields
                .get(field)
                .cloned()
                .ok_or_else(|| bad("missing PlayerLoop field lane"))?;
        }
        Ok(result)
    }

    fn new_array(&self, rt: &mut Runtime, elements: Vec<Value>) -> clr::Result<RootedObject> {
        if elements.is_empty() || elements.len() > MAX_ROWS {
            return Err(bad("PlayerLoop array extent outside bridge limits"));
        }
        let object = rt.heap.allocate(ObjectData::Array {
            element_type: self.managed.clone(),
            lengths: vec![elements.len()],
            lower_bounds: vec![0],
            elements: elements.into(),
        })?;
        rt.root(object)
    }

    fn values(&self, rt: &Runtime, root: clr::ObjectRef) -> clr::Result<Vec<Value>> {
        let ObjectData::Array {
            element_type,
            lengths,
            lower_bounds,
            elements,
        } = rt.heap.get(root)?
        else {
            return Err(bad("expected PlayerLoop array"));
        };
        if element_type != &self.managed
            || lengths.as_slice() != [elements.len()]
            || lower_bounds.as_slice() != [0]
            || elements.is_empty()
            || elements.len() > MAX_ROWS
        {
            return Err(bad("wrong PlayerLoop array element identity or dimensions"));
        }
        Ok(elements.iter().collect())
    }
}

/// Engine-visible Current chooses pending custom while the scheduler's
/// committed dispatch tree remains untouched until its own tick boundary.
/// Dispatch itself is not supplied by this bridge.
#[derive(Default)]
struct LiveSnapshots {
    committed: Option<RootedObject>,
    pending: Option<RootedObject>,
}

pub(crate) struct LoopBridge {
    heap: u64,
    flat: Layout,
    public: Layout,
    native_default: Vec<crate::playerloop_v29::DefaultLoopRecord>,
    type_factory: Arc<super::reflection::TypeFactory>,
    state: Mutex<LiveSnapshots>,
    store: Arc<Mutex<Store>>,
    type_def: u32,
    delegate_def: u32,
    update_rvas: HashSet<u32>,
    condition_rvas: HashSet<u32>,
}

impl LoopBridge {
    fn check_heap(&self, rt: &Runtime) -> clr::Result<()> {
        if self.heap != rt.heap.id() {
            return Err(bad("foreign PlayerLoop domain"));
        }
        Ok(())
    }
    fn state(&self) -> clr::Result<std::sync::MutexGuard<'_, LiveSnapshots>> {
        self.state
            .lock()
            .map_err(|_| clr::Error::Host("PlayerLoop state poisoned".into()))
    }
    pub(crate) fn get_default(&self, rt: &mut Runtime) -> clr::Result<RootedObject> {
        self.check_heap(rt)?;
        let mut values = Vec::with_capacity(self.native_default.len());
        for row in &self.native_default {
            let ty = if let Some(ty) = row.type_id {
                Value::Object((self.type_factory)(rt, ty.by_value)?)
            } else {
                Value::Null
            };
            values.push(self.flat.value([
                ty,
                Value::Null,
                Value::I64(row.update_cell.map_or(0, |v| i64::from(v.v29_opaque()))),
                Value::I64(row.condition_entry.map_or(0, |v| i64::from(v.v29_opaque()))),
                Value::I32(i32::from(row.descendants)),
            ]));
        }
        self.flat.new_array(rt, values)
    }
    pub(crate) fn get_current(&self, rt: &mut Runtime) -> clr::Result<RootedObject> {
        self.check_heap(rt)?;
        let selected = {
            let state = self.state()?;
            state.pending.as_ref().or(state.committed.as_ref()).cloned()
        };
        let Some(selected) = selected else {
            return self.get_default(rt);
        };
        let rows = self.flat.values(rt, selected.object())?;
        self.flat.new_array(rt, rows)
    }

    fn check_row(&self, row: &[Value; LANES], store: &Store) -> clr::Result<usize> {
        let instance = |v: &Value, owner: u32| -> clr::Result<()> {
            match v {
                Value::Null => Ok(()),
                Value::Object(ptr)
                    if store
                        .tickets
                        .get(ptr)
                        .and_then(|id| store.instances.get(id))
                        .is_some_and(|entry| {
                            entry
                                .shape
                                .assignable
                                .contains(&UsageIdentity::Class { type_def: owner })
                        }) =>
                {
                    Ok(())
                }
                _ => Err(bad(
                    "incompatible PlayerLoop Type or UpdateFunction reference",
                )),
            }
        };
        instance(&row[0], self.type_def)?;
        instance(&row[1], self.delegate_def)?;
        for (index, known) in [(2, &self.update_rvas), (3, &self.condition_rvas)] {
            let Value::I64(bits) = row[index] else {
                return Err(bad("malformed PlayerLoop native pointer lane"));
            };
            if bits != 0 && !u32::try_from(bits).is_ok_and(|rva| known.contains(&rva)) {
                return Err(bad(
                    "unregistered PlayerLoop native address or wrong address domain",
                ));
            }
        }
        usize::try_from(row[4].as_i32()?).map_err(|_| bad("negative PlayerLoop descendants"))
    }

    /// The native setter copies the managed rows and exposes its new pending
    /// tree to the Current getter. Never publish an alias to the caller's array.
    pub(crate) fn set_current(&self, rt: &mut Runtime, input: clr::ObjectRef) -> clr::Result<()> {
        self.check_heap(rt)?;
        let source = rt.root(input)?;
        let elements = self.flat.values(rt, source.object())?;
        {
            let store = lock(&self.store)?;
            let mut ends = vec![elements.len()];
            for (i, value) in elements.iter().enumerate() {
                while ends.last() == Some(&i) {
                    ends.pop();
                }
                let count = self.check_row(&self.flat.lanes(value)?, &store)?;
                let end = (i + 1)
                    .checked_add(count)
                    .ok_or_else(|| bad("PlayerLoop subtree overflow"))?;
                if ends.last().is_none_or(|&parent_end| end > parent_end)
                    || (i == 0 && end != elements.len())
                {
                    return Err(bad("PlayerLoop subtree outside its parent"));
                }
                if count > 0 {
                    ends.push(end);
                }
            }
        }
        let copy = self.flat.new_array(rt, elements)?;
        self.state()?.pending = Some(copy);
        Ok(())
    }

    /// Public 40-byte sret writes a VALUE, not a pointer to a boxed managed
    /// object. Its nested arrays own/trace the value's managed reference lanes.
    /// A root lease retains the value during transport across scalar IL.
    pub(crate) fn public_sret(
        &self,
        rt: &mut Runtime,
        input: clr::ObjectRef,
        cursor: &mut usize,
    ) -> clr::Result<RootedObject> {
        self.check_heap(rt)?;
        let source = rt.root(input)?;
        let values = self.flat.values(rt, source.object())?;
        // Validate and project against a private cursor. Failed conversion
        // does not expose a partially copied destination.
        let mut next = *cursor;
        let (out, roots) = self.project(rt, &values, &mut next, values.len(), 0)?;
        let rooted = self.public.new_array(rt, vec![out])?;
        drop(roots);
        *cursor = next;
        Ok(rooted)
    }

    /// The verified LitMotion helper selects the first root phase of the
    /// requested Type, removes prior entries of the same injected Type, and
    /// copies the remaining children one position right before writing its leaf.
    fn insert_phase(
        &self,
        rt: &mut Runtime,
        root: &mut Value,
        phase: clr::ObjectRef,
        add: clr::ObjectRef,
        callback: clr::ObjectRef,
        live: &mut Vec<RootedObject>,
    ) -> clr::Result<()> {
        let mut root_fields = self.public.lanes(root)?;
        let Value::Object(phases) = root_fields[1] else {
            return Err(bad(
                "LitMotion initialization requires a nonnull phase array",
            ));
        };
        let mut phases = self.public.values(rt, phases)?;
        let mut changed = false;
        for system in &mut phases {
            let mut fields = self.public.lanes(system)?;
            if fields[0] != Value::Object(phase) {
                continue;
            }
            let Value::Object(phase_children) = fields[1] else {
                return Err(bad("LitMotion phase has no original child array"));
            };
            let before = self.public.values(rt, phase_children)?;
            let mut children = Vec::with_capacity(before.len() + 1);
            children.push(self.public.value([
                Value::Object(add),
                Value::Null,
                Value::Object(callback),
                Value::I64(0),
                Value::I64(0),
            ]));
            for item in before {
                if self.public.lanes(&item)?[0] != Value::Object(add) {
                    children.push(item);
                }
            }
            let next = self.public.new_array(rt, children)?;
            fields[1] = Value::Object(next.object());
            live.push(next);
            *system = self.public.value(fields);
            changed = true;
            break;
        }
        if !changed {
            return Err(bad("LitMotion phase type absent from Current"));
        }
        let phases = self.public.new_array(rt, phases)?;
        root_fields[1] = Value::Object(phases.object());
        live.push(phases);
        *root = self.public.value(root_fields);
        Ok(())
    }

    fn encode(
        &self,
        rt: &Runtime,
        public: &Value,
        flat: &mut Vec<Value>,
        depth: usize,
    ) -> clr::Result<()> {
        if depth >= 32 || flat.len() >= MAX_ROWS {
            return Err(bad("PlayerLoop public tree outside encoding limits"));
        }
        let [ty, children, delegate, update, cond] = self.public.lanes(public)?;
        let slot = flat.len();
        flat.push(Value::Null);
        match children {
            Value::Null => {}
            Value::Object(children) => {
                for child in self.public.values(rt, children)? {
                    self.encode(rt, &child, flat, depth + 1)?;
                }
            }
            _ => return Err(bad("invalid public PlayerLoop subsystem reference")),
        }
        let count = i32::try_from(flat.len() - slot - 1).map_err(limit)?;
        flat[slot] = self
            .flat
            .value([ty, delegate, update, cond, Value::I32(count)]);
        Ok(())
    }

    pub(crate) fn install_litmotion(
        &self,
        rt: &mut Runtime,
        guard: MethodHandle,
        type_guard: MethodHandle,
        cache_subject: MethodHandle,
        allocate: MethodHandle,
        insert: &[NativeInsert],
    ) -> clr::Result<()> {
        let current = self.get_current(rt)?;
        let mut at = 0;
        let public = self.public_sret(rt, current.object(), &mut at)?;
        let mut root = self.public.values(rt, public.object())?.remove(0);
        let mut live = vec![public, current];
        rt.invoke_preserving_exception(guard, &[])?;
        rt.invoke_preserving_exception(type_guard, &[])?;
        for entry in insert {
            let phase = (self.type_factory)(rt, entry.phase_index)?;
            let child = (self.type_factory)(rt, entry.new_index)?;
            let mut delegate = Self::read_handle(rt, entry.read_cache.clone(), &[])?;
            if delegate == 0 {
                let subject = Self::read_handle(rt, cache_subject.clone(), &[])?;
                if subject == 0 {
                    return Err(bad("LitMotion compiler closure singleton absent"));
                }
                rt.invoke_preserving_exception(entry.metadata.clone(), &[])?;
                delegate = Self::read_handle(rt, allocate.clone(), &[])?;
                rt.invoke_preserving_exception(
                    entry.ctor.clone(),
                    &[Value::I32(delegate), Value::I32(subject)],
                )?;
                rt.invoke_preserving_exception(entry.write_cache.clone(), &[Value::I32(delegate)])?;
            }
            let reference = lock(&self.store)?
                .instances
                .get(&delegate)
                .filter(|row| row.shape.owner == self.delegate_def)
                .ok_or_else(|| bad("missing LitMotion UpdateFunction cache reference"))?
                .root
                .object();
            self.insert_phase(rt, &mut root, phase, child, reference, &mut live)?;
        }
        let mut flat = Vec::new();
        self.encode(rt, &root, &mut flat, 0)?;
        let framed = self.flat.new_array(rt, flat)?;
        self.set_current(rt, framed.object())
    }

    /// The actual installed full-mask UniTask bootstrap. It replaces only
    /// its own old children, keeps the incoming (including LitMotion) loop,
    /// publishes exact queue/runner arrays and installs the typed snapshot.
    /// This registers the callbacks; it does not dispatch them.
    pub(crate) fn install_unitask(
        &self,
        rt: &mut Runtime,
        plan: &UniTaskInstall,
    ) -> clr::Result<()> {
        if plan.inserts.len() != 16 {
            return Err(bad("invalid original UniTask full-mask plan"));
        }
        let current = self.get_current(rt)?;
        let mut at = 0;
        let public = self.public_sret(rt, current.object(), &mut at)?;
        let root = self.public.values(rt, public.object())?.remove(0);
        let mut root_fields = self.public.lanes(&root)?;
        let Value::Object(phases) = root_fields[1] else {
            return Err(bad("UniTask needs live root phase array"));
        };
        let mut phases = self.public.values(rt, phases)?;
        let mut live = vec![public, current];
        for method in &plan.metadata {
            rt.invoke_preserving_exception(method.clone(), &[])?;
        }
        let mut arrays = [0; 2];
        for (i, arr) in arrays.iter_mut().enumerate() {
            *arr = Self::read_handle(rt, plan.new_arrays[i].clone(), &[Value::I32(16)])?;
            rt.invoke_preserving_exception(plan.publish_arrays[i].clone(), &[Value::I32(*arr)])?;
        }
        for entry in &plan.inserts {
            let phase = (self.type_factory)(rt, entry.phase)?;
            let roles = [
                (self.type_factory)(rt, entry.yielder)?,
                (self.type_factory)(rt, entry.runner)?,
            ];
            // Find the original phase and its valid child span before
            // allocating either queue. Missing phases are not synthesized.
            let index = self.unitask_phase(&phases, phase)?;
            let mut fields = self.public.lanes(&phases[index])?;
            let Value::Object(children) = fields[1] else {
                return Err(bad("UniTask phase has null original children"));
            };
            let before = self.public.values(rt, children)?;
            let timing = i32::from(entry.timing);
            let mut queues = [0; 2];
            for i in 0..2 {
                let queue = Self::read_handle(rt, plan.allocate_queues[i].clone(), &[])?;
                rt.invoke_preserving_exception(
                    plan.construct_queues[i].clone(),
                    &[Value::I32(queue), Value::I32(timing)],
                )?;
                rt.invoke_preserving_exception(
                    plan.store_vectors[i].clone(),
                    &[Value::I32(arrays[i]), Value::I32(timing), Value::I32(queue)],
                )?;
                queues[i] = queue;
            }
            let mut nodes = Vec::with_capacity(2);
            for i in 0..2 {
                nodes.push(self.unitask_node(
                    rt,
                    roles[i],
                    plan,
                    plan.construct_delegates[i].clone(),
                    queues[i],
                )?);
            }
            let mut retained = Vec::with_capacity(before.len() + 2);
            for item in before {
                let ty = self.public.lanes(&item)?[0].clone();
                if roles.iter().any(|&r| ty == Value::Object(r)) {
                    continue;
                }
                retained.push(item);
            }
            if entry.first {
                retained.splice(0..0, nodes);
            } else {
                retained.extend(nodes);
            }
            let new = self.public.new_array(rt, retained)?;
            fields[1] = Value::Object(new.object());
            live.push(new);
            phases[index] = self.public.value(fields);
        }
        let phase = (self.type_factory)(rt, plan.sync_phase)?;
        let kind = (self.type_factory)(rt, plan.sync_name)?;
        let index = self.unitask_phase(&phases, phase)?;
        let mut fields = self.public.lanes(&phases[index])?;
        let Value::Object(children) = fields[1] else {
            return Err(bad("UniTask Update phase has null children"));
        };
        let sync = self.unitask_node(rt, kind, plan, plan.construct_delegates[2].clone(), 0)?;
        let mut kept = Vec::new();
        for node in self.public.values(rt, children)? {
            if self.public.lanes(&node)?[0] != Value::Object(kind) {
                kept.push(node);
            }
        }
        let find = |candidates: &[u32]| -> clr::Result<Option<usize>> {
            for (i, node) in kept.iter().enumerate() {
                if self.unitask_name_matches(&self.public.lanes(node)?[0], candidates)? {
                    return Ok(Some(i));
                }
            }
            Ok(None)
        };
        let anchor = match find(&plan.sync_primary)? {
            Some(i) => Some(i),
            None => find(&plan.sync_fallback)?,
        };
        kept.insert(anchor.map_or(0, |i| i + 1), sync);
        let update = self.public.new_array(rt, kept)?;
        fields[1] = Value::Object(update.object());
        live.push(update);
        phases[index] = self.public.value(fields);
        let roster = self.public.new_array(rt, phases)?;
        root_fields[1] = Value::Object(roster.object());
        live.push(roster);
        let root = self.public.value(root_fields);
        let mut flat = Vec::new();
        self.encode(rt, &root, &mut flat, 0)?;
        let replacement = self.flat.new_array(rt, flat)?;
        self.set_current(rt, replacement.object())
    }

    fn unitask_name_matches(&self, value: &Value, candidates: &[u32]) -> clr::Result<bool> {
        // The original invokes Type.Name and compares actual string values,
        // so an identically named loaded type is also eligible.
        let Value::Object(object) = value else {
            return Err(bad("UniTask Update child type missing"));
        };
        let st = lock(&self.store)?;
        let id = st
            .tickets
            .get(object)
            .context("untracked UniTask Update child type")
            .map_err(|e| bad(e.to_string()))?;
        Ok(candidates
            .iter()
            .any(|i| st.reflection_types.get(i) == Some(id)))
    }

    fn unitask_phase(&self, phases: &[Value], ty: clr::ObjectRef) -> clr::Result<usize> {
        for (i, row) in phases.iter().enumerate() {
            if self.public.lanes(row)?[0] == Value::Object(ty) {
                return Ok(i);
            }
        }
        Err(bad("original UniTask phase absent from live Current"))
    }

    fn unitask_node(
        &self,
        rt: &mut Runtime,
        kind: clr::ObjectRef,
        plan: &UniTaskInstall,
        ctor: MethodHandle,
        receiver: i32,
    ) -> clr::Result<Value> {
        let delegate = Self::read_handle(rt, plan.allocate_delegate.clone(), &[])?;
        rt.invoke_preserving_exception(ctor, &[Value::I32(delegate), Value::I32(receiver)])?;
        let reference = lock(&self.store)?
            .instances
            .get(&delegate)
            .filter(|d| d.shape.owner == self.delegate_def)
            .ok_or_else(|| bad("missing typed UniTask UpdateFunction"))?
            .root
            .object();
        Ok(self.public.value([
            Value::Object(kind),
            Value::Null,
            Value::Object(reference),
            Value::I64(0),
            Value::I64(0),
        ]))
    }

    fn read_handle(rt: &mut Runtime, method: MethodHandle, args: &[Value]) -> clr::Result<i32> {
        rt.invoke_preserving_exception(method, args)?
            .ok_or_else(|| bad("missing IL2CPP handle result"))?
            .as_i32()
    }

    fn project(
        &self,
        rt: &mut Runtime,
        values: &[Value],
        i: &mut usize,
        parent_end: usize,
        depth: usize,
    ) -> clr::Result<(Value, Vec<RootedObject>)> {
        if depth >= 32 || *i >= parent_end {
            return Err(bad("PlayerLoop projection exceeds subtree limits"));
        }
        let [ty, delegate, update, condition, _count] = self.flat.lanes(&values[*i])?;
        let count = {
            let store = lock(&self.store)?;
            self.check_row(&self.flat.lanes(&values[*i])?, &store)?
        };
        *i += 1;
        let end = i
            .checked_add(count)
            .filter(|&end| end <= parent_end)
            .ok_or_else(|| bad("PlayerLoop subtree escapes its parent"))?;
        let mut children = Vec::new();
        let mut roots = Vec::new();
        while *i < end {
            let (child, child_roots) = self.project(rt, values, i, end, depth + 1)?;
            children.push(child);
            roots.extend(child_roots);
        }
        let children = if children.is_empty() {
            Value::Null
        } else {
            let array = self.public.new_array(rt, children)?;
            let value = Value::Object(array.object());
            roots.push(array);
            value
        };
        Ok((
            self.public
                .value([ty, children, delegate, update, condition]),
            roots,
        ))
    }
}

pub(crate) struct UniTaskInsert {
    pub phase: u32,
    pub timing: u8,
    pub first: bool,
    pub yielder: u32,
    pub runner: u32,
}

pub(crate) struct UniTaskInstall {
    pub inserts: Vec<UniTaskInsert>,
    pub sync_phase: u32,
    pub sync_name: u32,
    pub sync_primary: Vec<u32>,
    pub sync_fallback: Vec<u32>,
    pub metadata: Vec<MethodHandle>,
    pub new_arrays: [MethodHandle; 2],
    pub publish_arrays: [MethodHandle; 2],
    pub allocate_queues: [MethodHandle; 2],
    pub construct_queues: [MethodHandle; 2],
    pub store_vectors: [MethodHandle; 2],
    pub allocate_delegate: MethodHandle,
    pub construct_delegates: [MethodHandle; 3],
}

pub(crate) struct NativeInsert {
    pub phase_index: u32,
    pub new_index: u32,
    pub metadata: MethodHandle,
    pub ctor: MethodHandle,
    pub read_cache: MethodHandle,
    pub write_cache: MethodHandle,
}

impl ManagedObjects {
    pub(crate) fn v29_player_loop(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        original: &VerifiedPlayerLoopV29,
        initializer: MethodHandle,
    ) -> Result<Arc<LoopBridge>> {
        let abi = original.internal_type();
        let flat = Layout::new(types, initializer.assembly, abi.definition, abi.by_value)?;
        let way = original.public_type();
        let public = Layout::new(types, initializer.assembly, way.definition, way.by_value)?;
        let type_factory = self.runtime_type_factory(vm, types, initializer)?;
        let type_def = types.metadata.named_type("mscorlib", "System", "Type")?;
        let heap = vm.shared_runtime().lock()?.heap.id();
        Ok(Arc::new(LoopBridge {
            heap,
            flat,
            public,
            native_default: original.default_records().to_vec(),
            type_factory,
            state: Mutex::new(Default::default()),
            store: self.store.clone(),
            type_def,
            delegate_def: original.update_delegate_type().definition,
            update_rvas: original
                .default_records()
                .iter()
                .filter_map(|r| r.update_cell.map(|p| p.v29_opaque()))
                .collect(),
            condition_rvas: original
                .default_records()
                .iter()
                .filter_map(|r| r.condition_entry.map(|p| p.v29_opaque()))
                .collect(),
        }))
    }
}

#[cfg(test)]
impl LoopBridge {
    pub(crate) fn exercise_original_value_roundtrip(
        &self,
        rt: &mut Runtime,
        delegate_id: i32,
    ) -> Result<()> {
        let first = self.get_current(rt)?;
        let default = self.get_default(rt)?;
        assert_ne!(first.object(), default.object());
        let reference = {
            let store = lock(&self.store)?;
            store
                .instances
                .get(&delegate_id)
                .context("missing UpdateFunction")?
                .root
                .object()
        };
        let original = self.flat.values(rt, first.object())?;
        assert_eq!(original, self.flat.values(rt, default.object())?);
        let mut values = original.clone();
        let mut fields = self.flat.lanes(&values[2])?;
        assert!(matches!(fields[0], Value::Object(_)));
        assert!(matches!(fields[1], Value::Null));
        assert_eq!(fields[3], Value::I64(0));
        fields[1] = Value::Object(reference);
        values[2] = self.flat.value(fields.clone());
        let modified = self.flat.new_array(rt, values.clone())?;
        self.set_current(rt, modified.object())?;
        let mut invalid = values.clone();
        let mut mixed_lanes = fields.clone();
        mixed_lanes[2] = Value::I64(0x4a2780); // executable condition used as update CELL
        invalid[2] = self.flat.value(mixed_lanes);
        let wrong = self.flat.new_array(rt, invalid)?;
        assert!(self.set_current(rt, wrong.object()).is_err());
        let mut invalid = values.clone();
        mixed_lanes = self.flat.lanes(&invalid[1])?;
        mixed_lanes[4] = Value::I32(126); // phase exceeds the root extent
        invalid[1] = self.flat.value(mixed_lanes);
        let wrong = self.flat.new_array(rt, invalid)?;
        assert!(self.set_current(rt, wrong.object()).is_err());
        let ObjectData::Array { elements, .. } = rt.heap.get_mut(modified.object())? else {
            unreachable!()
        };
        elements.set(2, original[2].clone())?;
        let current = self.get_current(rt)?;
        assert_eq!(self.flat.values(rt, current.object())?, values);
        assert_eq!(self.flat.values(rt, default.object())?, original);
        let mut cursor = 0;
        let projected = self.public_sret(rt, current.object(), &mut cursor)?;
        assert_eq!(cursor, 127);
        let value = self
            .public
            .lanes(&self.public.values(rt, projected.object())?[0])?;
        let Value::Object(phases) = value[1] else {
            bail!("missing phase values")
        };
        let phases_values = self.public.values(rt, phases)?;
        assert_eq!(phases_values.len(), 8);
        let Value::Object(first_child) = self.public.lanes(&phases_values[0])?[1] else {
            bail!("missing TimeUpdate child")
        };
        let leaf = self
            .public
            .lanes(&self.public.values(rt, first_child)?[0])?;
        assert_eq!(
            leaf,
            [
                fields[0].clone(),
                Value::Null,
                fields[1].clone(),
                fields[2].clone(),
                fields[3].clone()
            ]
        );
        assert!(
            self.set_current(rt, phases).is_err(),
            "public vs internal arrays are not interchangeable"
        );
        let mut foreign = Runtime::with_game_config(Default::default());
        assert!(self.get_current(&mut foreign).is_err());
        drop(current);
        let dead = modified.object();
        drop(modified);
        rt.collect_garbage()?;
        assert!(!rt.heap.is_live(dead));
        assert!(rt.heap.is_live(first_child) && rt.heap.is_live(reference));
        let mut leaf_start = 2;
        let leaf = self.public_sret(rt, first.object(), &mut leaf_start)?;
        assert_eq!(leaf_start, 3);
        assert_eq!(
            self.public
                .lanes(&self.public.values(rt, leaf.object())?[0])?[1],
            Value::Null
        );
        let mut outside = 127;
        assert!(self.public_sret(rt, first.object(), &mut outside).is_err());
        assert_eq!(outside, 127);
        let old_parent = phases;
        drop(projected);
        rt.collect_garbage()?;
        assert!(
            !rt.heap.is_live(old_parent),
            "sret's nested values leaked after lease release"
        );
        Ok(())
    }
}

#[cfg(test)]
impl LoopBridge {
    pub(crate) fn flat_current_for_test(&self, rt: &mut Runtime) -> Result<Vec<Value>> {
        let snapshot = self.get_current(rt)?;
        Ok(self.flat.values(rt, snapshot.object())?)
    }

    pub(crate) fn verify_unitask_for_test(
        &self,
        rt: &mut Runtime,
        before: &[Value],
        queue_ids: &[i32],
        runner_ids: &[i32],
        primary: u32,
        sync_kind: u32,
    ) -> Result<()> {
        let after = self.flat_current_for_test(rt)?;
        let default = self.get_default(rt)?;
        assert_eq!(self.flat.values(rt, default.object())?.len(), 127);
        assert_eq!((before.len(), after.len()), (135, 168));
        assert_eq!(queue_ids.len(), 16);
        assert_eq!(runner_ids.len(), 16);
        assert_eq!(
            queue_ids
                .iter()
                .chain(runner_ids)
                .collect::<HashSet<_>>()
                .len(),
            32
        );
        let root_before = self.flat.lanes(&before[0])?;
        let root_after = self.flat.lanes(&after[0])?;
        assert_eq!(&root_before[..4], &root_after[..4]);
        assert_eq!(root_before[4], Value::I32(134));
        assert_eq!(root_after[4], Value::I32(167));
        // The 32 by-value identities are the original GameAssembly slot
        // reads, with the default loop's physical TimeUpdate-first order.
        let identities = [
            [49060, 49052, 49047, 49039],
            [49056, 49032, 49043, 49035],
            [49054, 49030, 49041, 49033],
            [49055, 49031, 49042, 49034],
            [49059, 49051, 49046, 49038],
            [49061, 49053, 49048, 49040],
            [49058, 49050, 49045, 49037],
            [49057, 49049, 49044, 49036],
        ];
        let leaf = |row: &Value, kind: u32, token, receiver| -> Result<()> {
            let fields = self.flat.lanes(row)?;
            assert!(self.unitask_name_matches(&fields[0], &[kind])?);
            assert_eq!(&fields[2..], &[Value::I64(0), Value::I64(0), Value::I32(0)]);
            let Value::Object(bound) = fields[1] else {
                bail!("missing UniTask UpdateFunction");
            };
            assert!(rt.heap.is_live(bound));
            let store = lock(&self.store)?;
            let bound_id = store
                .tickets
                .get(&bound)
                .context("unknown bound Function")?;
            assert_eq!(
                store.loop_update_methods.get(bound_id),
                Some(&(token, receiver))
            );
            if receiver != 0 {
                let owner = store
                    .instances
                    .get(&receiver)
                    .context("unknown runner/queue")?;
                assert!(rt.heap.is_live(owner.root.object()));
            }
            Ok(())
        };
        let mut i = 1;
        let mut j = 1;
        let mut sync_count = 0;
        for (physical, (count, timing)) in [2usize, 8, 30, 14, 10, 5, 12, 45]
            .into_iter()
            .zip([14, 0, 2, 4, 6, 8, 10, 12])
            .enumerate()
        {
            let p = self.flat.lanes(&before[i])?;
            let q = self.flat.lanes(&after[j])?;
            assert_eq!(&p[..4], &q[..4]);
            assert_eq!(p[4], Value::I32(count as i32));
            let has_sync = timing == 8;
            let extra = usize::from(has_sync);
            assert_eq!(q[4], Value::I32((count + 4 + extra) as i32));
            let n = identities[physical];
            leaf(&after[j + 1], n[0], 0x0600048c, queue_ids[timing])?;
            leaf(&after[j + 2], n[1], 0x0600049d, runner_ids[timing])?;
            let mut next = j + 3;
            for previous in &before[i + 1..i + 1 + count] {
                assert_eq!(&after[next], previous);
                next += 1;
                if has_sync
                    && self.unitask_name_matches(&self.flat.lanes(previous)?[0], &[primary])?
                {
                    leaf(&after[next], sync_kind, 0x060001b6, 0)?;
                    sync_count += 1;
                    next += 1;
                }
            }
            assert_eq!(next, j + 3 + count + extra);
            leaf(&after[next], n[2], 0x0600048c, queue_ids[timing + 1])?;
            leaf(&after[next + 1], n[3], 0x0600049d, runner_ids[timing + 1])?;
            i += count + 1;
            j += count + 5 + extra;
        }
        assert_eq!((i, j, sync_count), (135, 168, 1));
        Ok(())
    }

    pub(crate) fn verify_original_inserts(&self, rt: &mut Runtime) -> Result<()> {
        let current = self.get_current(rt)?;
        let default = self.get_default(rt)?;
        let now = self.flat.values(rt, current.object())?;
        let before = self.flat.values(rt, default.object())?;
        assert_eq!(now.len(), 135);
        assert_eq!(before.len(), 127);
        // Walk each original phase, preserve its original children and append
        // exactly one new leaf in front.
        let mut orig = 1;
        let mut curr = 1;
        for (count, method) in [1, 7, 29, 13, 9, 4, 11, 44]
            .into_iter()
            .zip([0x223, 0x21c, 0x21d, 0x21e, 0x21f, 0x220, 0x221, 0x222])
        {
            let prior = self.flat.lanes(&before[orig])?;
            let next = self.flat.lanes(&now[curr])?;
            assert_eq!(&prior[..4], &next[..4]);
            assert_eq!(prior[4], Value::I32(count));
            assert_eq!(next[4], Value::I32(count + 1));
            let injected = self.flat.lanes(&now[curr + 1])?;
            assert!(matches!(injected[0], Value::Object(_)));
            let Value::Object(bound) = injected[1] else {
                bail!("missing injected UpdateFunction reference")
            };
            let store = lock(&self.store)?;
            let ticket = store
                .tickets
                .get(&bound)
                .context("unpublished UpdateFunction")?;
            let (token, receiver) = *store
                .loop_update_methods
                .get(ticket)
                .context("unbound UpdateFunction")?;
            assert_eq!(token, 0x06000000 | method);
            assert_ne!(receiver, 0);
            drop(store);

            assert_eq!(injected[2..], [Value::I64(0), Value::I64(0), Value::I32(0)]);
            assert_eq!(
                &now[curr + 2..curr + 2 + count as usize],
                &before[orig + 1..orig + 1 + count as usize]
            );
            curr += count as usize + 2;
            orig += count as usize + 1;
        }
        assert_eq!((orig, curr), (127, 135));
        Ok(())
    }
}

impl ManagedObjects {
    /// Exact Win64 instance UpdateFunction branch of the common v29 delegate
    /// constructor. Binding stores metadata/native identities and a traced
    /// receiver; it does not pre-link or execute MotionDispatcher.
    pub(crate) fn link_v29_loop_update_ctor(
        &self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        va: u64,
        update: u32,
        closure: u32,
        slot: u32,
    ) -> Result<MethodHandle> {
        use crate::{
            RuntimeMetadata,
            burst_delegate::{executable, helper_target},
        };
        let base = types.pe.image_base();
        let rva = u32::try_from(
            va.checked_sub(base)
                .context("foreign UpdateFunction constructor")?,
        )?;
        let body = executable(&types.pe, rva, 0x113)?;
        ensure!(
            rva == 0x48a710
                && body[0x21..0x25] == [0x49, 0x8b, 0x40, 0x08]
                && body[0x2c..0x38]
                    == [
                        0x48, 0x89, 0x41, 0x10, 0x4c, 0x89, 0x41, 0x28, 0x4c, 0x89, 0x59, 0x20
                    ]
                && body[0xeb..0x100]
                    == [
                        0x4d, 0x85, 0xdb, 0x74, 0x23, 0x49, 0x8b, 0x41, 0x20, 0x4d, 0x8d, 0x41,
                        0x18, 0x49, 0x8b, 0x49, 0x10, 0x49, 0x89, 0x41, 0x40
                    ]
                && body[0x107..0x113]
                    == [
                        0x49, 0x89, 0x08, 0x49, 0x89, 0x41, 0x38, 0x48, 0x83, 0xc4, 0x28, 0xc3
                    ],
            "unverified v29 instance UpdateFunction construction"
        );
        let adapter = helper_target(&types.pe, rva + 0x100, &[0x48, 0x8d, 0x05])?;
        ensure!(adapter == 0x4100, "unexpected UpdateFunction adapter");
        let UsageIdentity::Method {
            method_def,
            class_arguments,
            method_arguments,
        } = RuntimeMetadata::describe(types, slot)?
        else {
            bail!("UpdateFunction method slot not a method");
        };
        let f = types.method_definition(method_def)?;
        let unitask = match slot {
            0x41a00b0 => Some((0x0600048c, 0x2df00f0, "ContinuationQueue", false)),
            0x41a00d8 => Some((0x0600049d, 0x2df0ec0, "PlayerLoopRunner", false)),
            0x419fee8 => Some((0x060001b6, 0x2dda2e0, "UniTaskSynchronizationContext", true)),
            _ => None,
        };
        let is_static = unitask.is_some_and(|(_, _, _, static_call)| static_call);
        ensure!(
            f.owner == closure
                && f.parameters.is_empty()
                && types.primitive(f.return_type)? == crate::types::Primitive::Void
                && class_arguments.is_empty()
                && method_arguments.is_empty()
                && f.flags & (0x40 | 0x400) == 0
                && (f.flags & 0x10 != 0) == is_static,
            "unsupported signature for v29 UpdateFunction"
        );
        let module = crate::code::module_table(&types.pe, types.arch, f.image)?;
        let token = f.token;
        let (entry, _) = crate::code::method_body(&types.pe, module, f.image, f.token)?;
        if let Some((expected_token, expected_entry, owner_name, _)) = unitask {
            ensure!(
                f.image == "UniTask.dll"
                    && f.name == "Run"
                    && f.class == owner_name
                    && token == expected_token
                    && entry == expected_entry,
                "unverified original UniTask UpdateFunction target"
            );
        } else {
            ensure!(
                f.image == "LitMotion.dll"
                    && f.token.checked_sub(0x0600021c).is_some_and(|i| i < 8),
                "unverified original LitMotion UpdateFunction target"
            );
        }
        let static_thunk = if is_static {
            ensure!(
                executable(&types.pe, 0x48a7c3, 9)?
                    == [0x84, 0xd2, 0x75, 9, 0x48, 0x8d, 0x0d, 0x92, 0x99]
                    && helper_target(&types.pe, 0x48a7c7, &[0x48, 0x8d, 0x0d])? == 0x4160,
                "unverified original v29 static no-arg UpdateFunction adapter"
            );
            Some(base + 0x4160)
        } else {
            None
        };
        let delegate = types
            .metadata
            .named_type("mscorlib", "System", "Delegate")?;
        let shape = types.class_layout(delegate)?;
        for (name, offset, tag) in [
            ("method_ptr", 16, 0x18),
            ("invoke_impl", 24, 0x18),
            ("m_target", 32, 0x1c),
            ("method", 40, 0x18),
            ("extra_arg", 56, 0x18),
            ("method_code", 64, 0x18),
        ] {
            ensure!(
                shape.fields.iter().any(|f| f.name == name
                    && f.type_tag == tag
                    && f.width == Some(8)
                    && f.type_modifiers == 0
                    && f.storage == FieldStorage::Instance { offset }),
                "invalid UpdateFunction inherited storage"
            );
        }
        let store = self.store.clone();
        let metadata = vm.metadata.clone();
        let target = if is_static {
            None
        } else {
            Some(FieldTarget::read(
                types,
                types.metadata.definition_byval(closure)?,
            )?)
        };
        Ok(vm.shared_runtime().lock()?.define_scalar_callback(
            2,
            false,
            Arc::new(move |rt, args| {
                let id = args[0].as_i32()?;
                let receiver_id = args[1].as_i32()?;
                let mut st = lock(&store)?;
                if st.heap_id != Some(rt.heap.id()) || st.loop_update_methods.contains_key(&id) {
                    return Err(bad("foreign or already constructed UpdateFunction"));
                }
                let receiver = match &target {
                    Some(target) => Value::Object(
                        target
                            .checked(&st, receiver_id)?
                            .ok_or_else(|| bad("missing UpdateFunction target"))?,
                    ),
                    None if receiver_id == 0 => Value::Null,
                    None => return Err(bad("static UpdateFunction got an instance")),
                };
                let method = metadata
                    .resolved_slot(slot)
                    .ok_or_else(|| bad("uninitialized UpdateFunction MethodInfo"))?;
                st.loop_update_methods.try_reserve(1).map_err(limit)?;
                let instance = st
                    .instances
                    .get_mut(&id)
                    .filter(|obj| obj.shape.owner == update)
                    .ok_or_else(|| bad("incorrect UpdateFunction nominal type"))?;
                let target_slot = instance
                    .shape
                    .fields
                    .iter()
                    .find(|f| f.owner == delegate && f.offset == 32)
                    .and_then(|f| f.reference)
                    .ok_or_else(|| bad("UpdateFunction has no traced target lane"))?;
                let ObjectData::Array { elements, .. } = rt.heap.get_mut(instance.root.object())?
                else {
                    return Err(bad("invalid UpdateFunction backing"));
                };
                elements.set(target_slot, receiver)?;
                let entry = base + u64::from(entry);
                for (offset, bits) in [
                    (16, entry),
                    (24, static_thunk.unwrap_or(entry)),
                    (40, method),
                    (56, base + u64::from(adapter)),
                    (
                        64,
                        u64::from(if is_static { id } else { receiver_id } as u32),
                    ),
                ] {
                    let start = (offset - HEADER) as usize;
                    instance.bytes[start..start + 8].copy_from_slice(&bits.to_le_bytes());
                }
                st.loop_update_methods.insert(id, (token, receiver_id));
                Ok(None)
            }),
        )?)
    }
}
