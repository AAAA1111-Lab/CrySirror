//! Runtime ownership, host calls and managed invocation.
use crate::heap::{GcStats, Heap, ObjectData, RootedObject};
use crate::metadata::*;
use crate::value::*;
use crate::{Assembly, Error, Result};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
mod app_context;
mod arrays;
mod assembly_resources;
mod big_integer;
pub mod binding;
mod bit_converter;
mod base64;
mod builtins;
mod collections_extra;
mod concurrent_collections;
mod core_identity;
mod cryptography;
pub(crate) use cryptography::{strong_name_rsa_sha1, strong_name_sha1};
pub use big_integer::BigIntegerFloatMode;
mod decimal;
mod dictionary;
mod encoding;
mod bit_array;
mod bcl_metadata;
mod execution_context;
mod finalization;
mod memory_views;
mod native_memory;
mod unsafe_memory;
mod typed_references;
mod type_initialization;
mod symbols;
pub use symbols::{DiagnosticError, ManagedExceptionRecord, ManagedStackFrame, SymbolLimits};
mod reflection_types;
mod safe_handles;
pub use finalization::FinalizerMode;
mod custom_attributes;
mod gc_handles;
mod gc_control;
mod generic_constraints;
mod globalization;
mod guid;
pub use binding::{AssemblyBinding, IntrinsicAssemblyProfile};
mod immutable_collections;
mod interfaces;
mod interpreter;
mod intrinsic_modifiers;
mod io;
mod json;
mod linked_priority;
mod linq;
mod list;
mod loader;
mod managed_loading;
mod legacy_policy;
mod modern;
mod reference_tuple;
mod uri;
mod string_normalization;
mod comparers;
mod native_library;
mod numeric;
mod numeric_types;
mod ordered_collections;
mod ordinal_string_comparer;
mod pinvoke;
mod reflection_completion;
mod regex;
mod random;
mod resource_limits;
mod resource_manager;
mod scalar_contracts;
mod scalar_il;
mod enums;
mod semaphore_slim;
mod serialization_info;
mod synchronization;
mod synchronization_slim;
mod tasks;
mod text_primitives;
mod thread_local;
mod threading;
mod time;
mod wait_handles;
mod weak_references;
mod xml;
mod compression;
mod zip;
pub use threading::SharedRuntime;

/// Explicit integer Enumerable.Sum evaluation order, independent of TFM and CPU flags.
/// Vector modes emulate the CoreCLR 8 lane algorithm without executing SIMD instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinqIntegerSumMode {
    /// Sequential checked accumulation, as with disabled hardware intrinsics.
    Scalar,
    /// CoreCLR 8 with 128-bit vectors; long falls back to scalar because it has two lanes.
    CoreClr8Vector128,
    /// CoreCLR 8 with 256-bit vectors: eight int lanes or four long lanes.
    CoreClr8Vector256,
}
impl LinqIntegerSumMode {
    /// Stable name used by the CLI and read-only compatibility report.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::CoreClr8Vector128 => "coreclr8-vector128",
            Self::CoreClr8Vector256 => "coreclr8-vector256",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RuntimeConfig {
    /// Optional execution-work budget (IL instructions and metered native arithmetic).
    /// Applied per outermost invocation; no default fuel limit.
    pub max_steps: Option<u64>,
    /// Host-selected limit on the number of active managed frames.
    pub max_frames: usize,
    pub gc_threshold: usize,
    pub gc_stress: bool,
    /// Explicit BigInteger floating-point conversion policy; independent of TFM metadata.
    pub big_integer_float_mode: BigIntegerFloatMode,
    /// Explicit checked integer LINQ Sum order; does not infer a runtime from TFM metadata.
    pub linq_integer_sum_mode: LinqIntegerSumMode,
    /// Select explicit host pumping or a dedicated background finalizer thread.
    pub finalizer_mode: FinalizerMode,
    /// Explicit strong-name admission policy; token matching is not verification.
    pub strong_name_policy: crate::metadata::strong_name::StrongNamePolicy,
    /// Maximum metered work for one strong-name RSA verification.
    pub strong_name_max_work: u64,
}
impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            max_steps: None,
            max_frames: 512,
            gc_threshold: 4096,
            gc_stress: false,
            big_integer_float_mode: BigIntegerFloatMode::LegacyTruncate,
            linq_integer_sum_mode: LinqIntegerSumMode::CoreClr8Vector256,
            finalizer_mode: FinalizerMode::HostPump,
            strong_name_policy: crate::metadata::strong_name::StrongNamePolicy::Skip,
            strong_name_max_work: crate::metadata::strong_name::DEFAULT_MAX_WORK,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MethodKey {
    pub type_name: String,
    pub name: String,
    pub parameter_types: Vec<String>,
    pub is_static: bool,
}
impl MethodKey {
    pub fn new(
        ty: impl Into<String>,
        name: impl Into<String>,
        parameters: &[&str],
        is_static: bool,
    ) -> Self {
        Self {
            type_name: ty.into(),
            name: name.into(),
            parameter_types: parameters.iter().map(|x| x.to_string()).collect(),
            is_static,
        }
    }
}
pub type HostCallback = Arc<dyn Fn(&mut Runtime, &[Value]) -> Result<Option<Value>> + Send + Sync>;
#[derive(Clone, Debug)]
pub(crate) struct ExternalMethod {
    pub owner: TypeHandle,
    pub name: String,
    pub signature: MethodSig,
    pub assembly: usize,
    pub method_args: Vec<TypeHandle>,
    /// MethodDef token when this external call originates from a concrete
    /// method definition. MemberRef-only and synthetic runtime calls leave it
    /// unset. P/Invoke uses this identity to locate the ECMA-335 ImplMap row.
    pub method_token: Option<u32>,
}
#[derive(Clone, Debug)]
pub(crate) enum CallTarget {
    Managed(MethodHandle),
    External(ExternalMethod),
}
#[derive(Clone, Debug)]
pub(crate) enum Trap {
    Error(Error),
    Exception(ObjectRef),
}
impl From<Error> for Trap {
    fn from(e: Error) -> Self {
        Self::Error(e)
    }
}
pub(crate) type VmResult<T> = std::result::Result<T, Trap>;
#[derive(Clone, Debug)]
pub(crate) enum TypeInit {
    Running(u64),
    Ready,
    Failed(Trap),
}
#[derive(Clone, Debug)]
pub(crate) enum CallContinuation {
    ReturnValue(bool),
    ConstructReference(ObjectRef),
    ConstructValue(usize),
}
#[derive(Debug)]
pub(crate) enum ManagedStart {
    Immediate(Option<Value>),
    Frame(u64),
}
#[derive(Clone, Debug)]
pub(crate) struct Frame {
    id: u64,
    method: MethodHandle,
    body: Arc<MethodBody>,
    pc: usize,
    last_pc: usize,
    args: Vec<Value>,
    locals: Vec<Value>,
    stack: Vec<Value>,
    exception: Option<ObjectRef>,
    prefixes: Prefixes,
    boundaries: Arc<HashSet<usize>>,
    continuation: Option<CallContinuation>,
}
#[derive(Clone, Debug)]
pub(crate) struct ExceptionPlan {
    object: ObjectRef,
    target: Option<(u64, usize)>,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Prefixes {
    constrained: Option<u32>,
    volatile: bool,
    readonly: bool,
    tail: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CompoundTypeKind {
    Vector,
    Array(usize),
    ByRef,
    Pointer,
}

/// Shared managed state temporarily owned by one execution context.
///
/// `Runtime` dereferences to this state while it owns the managed execution
/// permit. The whole value moves between OS threads; its heap is never aliased.
pub struct RuntimeDomain {
    // Fixed at domain creation and shared by every managed thread.
    game_host: bool,
    pub config: RuntimeConfig,
    pub heap: Heap,
    resources: resource_limits::ResourceState,
    pub(crate) assemblies: Vec<Arc<Assembly>>,
    scalar_il: scalar_il::Storage,
    assembly_identities: HashMap<AssemblyIdentity, usize>,
    assembly_redirects: HashMap<AssemblyIdentity, AssemblyIdentity>,
    managed_framework_assemblies: HashSet<AssemblyIdentity>,
    assembly_resource_registry: assembly_resources::AssemblyResourceRegistry,
    managed_loading: managed_loading::State,
    app_context_host: app_context::HostState,
    time_zone_state: time::zone::State,
    memory_view_layouts: HashMap<TypeHandle, Arc<memory_views::MemoryViewLayout>>,
    native_memory: native_memory::NativeMemoryState,
    native_import_paths: HashMap<String, String>,
    symbols: symbols::SymbolState,
    span_covariant_elements: HashSet<(TypeHandle, TypeHandle)>,
    binding_frozen: bool,
    pub(crate) builtins: HashMap<String, u32>,
    builtin_names: HashMap<u32, String>,
    next_builtin: u32,
    pub(crate) statics: HashMap<FieldHandle, Value>,
    pub(crate) type_init: HashMap<TypeHandle, TypeInit>,
    next_frame: u64,
    pub(crate) bindings: HashMap<MethodKey, HostCallback>,
    pub(crate) interned: HashMap<Vec<u16>, ObjectRef>,
    reflection_types: HashMap<TypeHandle, ObjectRef>,
    generic_constraints: generic_constraints::GenericConstraintState,
    regex_cache: regex::EngineCache,
    pub(crate) output: String,
    pub(crate) bodies: HashMap<(usize, u32), Arc<MethodBody>>,
    pub(crate) array_types: HashMap<TypeHandle, (TypeHandle, usize)>,
    compound_types: HashMap<(TypeHandle, CompoundTypeKind), TypeHandle>,
    compound_elements: HashMap<TypeHandle, (TypeHandle, CompoundTypeKind)>,
    task_scheduler: tasks::TaskScheduler,
    io_state: io::IoState,
    compression_state: compression::CompressionState,
    finalization: finalization::FinalizationState,
    pub(crate) thread_statics: HashMap<u64, HashMap<FieldHandle, Value>>,
    pub(crate) thread_static_defaults: HashMap<FieldHandle, Value>,
    pub(crate) type_init_waits: HashMap<u64, (TypeHandle, u64)>,
    threading: threading::ThreadingState,
    synchronization: synchronization::SynchronizationState,
    wait_handles: wait_handles::WaitHandleState,
    thread_local: thread_local::ThreadLocalState,
    host_contexts: HashMap<u64, (Value, Value)>,
}

/// A managed execution context holding exclusive access to its shared domain.
/// Use `into_shared` for an embedding handle that permits background progress
/// between scoped host calls.
///
/// A context is bound to its current native thread. Share a [`SharedRuntime`]
/// and acquire a context on each host thread instead of moving an active context.
///
/// ```compile_fail
/// let shared = unity_clr::Runtime::new().into_shared();
/// let context = shared.lock().unwrap();
/// std::thread::spawn(move || drop(context));
/// ```
pub struct Runtime {
    thread_affinity: std::marker::PhantomData<std::rc::Rc<()>>,
    domain: Option<RuntimeDomain>,
    thread_gate: Arc<threading::DomainGate>,
    pub(crate) thread_id: u64,
    thread_owner: bool,
    thread_worker: bool,
    thread_pool_worker: bool,
    thread_quantum: u16,
    pub(crate) task_inline_depth: usize,
    pub(crate) execution_context: Value,
    pub(crate) synchronization_context: Value,
    pub(crate) frames: Vec<Frame>,
    pub(crate) steps: u64,
    pub(crate) transient_roots: Vec<Value>,
    pub(crate) pending_exception: Option<ExceptionPlan>,
    pub(crate) filter_boundaries: Vec<(usize, usize)>,
    pub(crate) interpreted_handlers: Vec<reflection_completion::InterpretedHandlerScope>,
}
impl std::ops::Deref for Runtime {
    type Target = RuntimeDomain;
    fn deref(&self) -> &Self::Target {
        self.domain.as_ref().expect("managed domain is parked")
    }
}
impl std::ops::DerefMut for Runtime {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.domain.as_mut().expect("managed domain is parked")
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}
impl Runtime {
    pub fn new() -> Self {
        Self::with_config(RuntimeConfig::default())
    }
    pub fn with_config(config: RuntimeConfig) -> Self {
        Self::create_domain(config, false)
    }
    /// Run game IL with host-registered bindings and a small, in-memory CLR
    /// intrinsic surface. Other external methods, including P/Invoke, are denied.
    pub fn with_game_config(config: RuntimeConfig) -> Self {
        Self::create_domain(config, true)
    }
    fn create_domain(config: RuntimeConfig, game_host: bool) -> Self {
        let mut r = Self {
            thread_affinity: std::marker::PhantomData,
            domain: Some(RuntimeDomain {
                game_host,
                config,
                heap: Heap::new(),
                resources: resource_limits::ResourceState::default(),
                assemblies: Vec::new(),
                scalar_il: scalar_il::Storage::default(),
                assembly_identities: HashMap::new(),
                assembly_redirects: HashMap::new(),
                managed_framework_assemblies: HashSet::new(),
                assembly_resource_registry: assembly_resources::AssemblyResourceRegistry::default(),
                managed_loading: managed_loading::State::default(),
                app_context_host: app_context::HostState::default(),
                time_zone_state: time::zone::State::default(),
                memory_view_layouts: HashMap::new(),
                native_memory: native_memory::NativeMemoryState::default(),
                native_import_paths: HashMap::new(),
                symbols: symbols::SymbolState::default(),
                span_covariant_elements: HashSet::new(),
                binding_frozen: false,
                builtins: HashMap::new(),
                builtin_names: HashMap::new(),
                next_builtin: 0x100,
                statics: HashMap::new(),
                type_init: HashMap::new(),
                next_frame: 1,
                bindings: HashMap::new(),
                interned: HashMap::new(),
                reflection_types: HashMap::new(),
                generic_constraints: generic_constraints::GenericConstraintState::default(),
                regex_cache: regex::EngineCache::default(),
                output: String::new(),
                bodies: HashMap::new(),
                array_types: HashMap::new(),
                compound_types: HashMap::new(),
                compound_elements: HashMap::new(),
                task_scheduler: tasks::TaskScheduler::default(),
                io_state: io::IoState::default(),
                compression_state: compression::CompressionState::default(),
                finalization: finalization::FinalizationState::default(),
                thread_statics: HashMap::new(),
                thread_static_defaults: HashMap::new(),
                type_init_waits: HashMap::new(),
                threading: threading::ThreadingState::default(),
                synchronization: synchronization::SynchronizationState::default(),
                wait_handles: wait_handles::WaitHandleState::default(),
                thread_local: thread_local::ThreadLocalState::default(),
                host_contexts: HashMap::new(),
            }),
            thread_gate: Arc::new(threading::DomainGate::new()),
            thread_id: 1,
            thread_owner: true,
            thread_worker: false,
            thread_pool_worker: false,
            thread_quantum: 0,
            task_inline_depth: 0,
            execution_context: Value::Null,
            synchronization_context: Value::Null,
            frames: Vec::new(),
            steps: 0,
            transient_roots: Vec::new(),
            pending_exception: None,
            filter_boundaries: Vec::new(),
            interpreted_handlers: Vec::new(),
        };
        for (name, token) in [
            ("System.Void", 1),
            ("System.Boolean", 2),
            ("System.Char", 3),
            ("System.SByte", 4),
            ("System.Byte", 5),
            ("System.Int16", 6),
            ("System.UInt16", 7),
            ("System.Int32", 8),
            ("System.UInt32", 9),
            ("System.Int64", 10),
            ("System.UInt64", 11),
            ("System.Single", 12),
            ("System.Double", 13),
            ("System.String", 14),
            ("System.IntPtr", 24),
            ("System.UIntPtr", 25),
            ("System.Object", 28),
        ] {
            r.builtins.insert(name.into(), token);
            r.builtin_names.insert(token, name.into());
        }
        r
    }
    pub fn load_assembly(&mut self, bytes: &[u8]) -> Result<usize> {
        let id = self.admit_assembly(bytes)?;
        self.notify_host_assembly_loaded(id)?;
        Ok(id)
    }
    fn admit_assembly(&mut self, bytes: &[u8]) -> Result<usize> {
        self.check_metadata_admission(bytes.len())?;
        let mut a = Assembly::parse_for_execution(bytes)?;
        a.enforce_strong_name_policy(
            self.config.strong_name_policy,
            self.config.strong_name_max_work,
        )?;
        let identity = a.identity()?;
        if let Some(&id) = self.assembly_identities.get(&identity) {
            return Err(Error::TypeLoad(format!("assembly '{identity}' already loaded at index {id}; duplicate full identities are not silently merged")));
        }
        let id = self.assemblies.len();
        self.assemblies
            .try_reserve(1)
            .map_err(|error| Error::ResourceLimit(error.to_string()))?;
        self.assembly_identities
            .try_reserve(1)
            .map_err(|error| Error::ResourceLimit(error.to_string()))?;
        self.reserve_metadata_admission()?;
        self.assembly_identities.insert(identity, id);
        self.assemblies.push(Arc::new(a));
        self.commit_metadata_admission(bytes.len());
        Ok(id)
    }
    pub fn load_file(&mut self, path: impl AsRef<std::path::Path>) -> Result<usize> {
        use std::io::Read;
        self.check_metadata_admission(0)?;
        let origin = std::fs::canonicalize(path)?;
        let file = std::fs::File::open(&origin)?;
        let declared = usize::try_from(file.metadata()?.len())
            .map_err(|_| Error::ResourceLimit("metadata file exceeds host address space".into()))?;
        self.check_metadata_admission(declared)?;
        let limit = self.metadata_read_limit();
        let mut reader =
            file.take(limit.map_or(u64::MAX, |limit| (limit as u64).saturating_add(1)));
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let count = reader.read(&mut chunk)?;
            if count == 0 {
                break;
            }
            let length = bytes
                .len()
                .checked_add(count)
                .ok_or_else(|| Error::ResourceLimit("metadata input size overflow".into()))?;
            self.check_metadata_admission(length)?;
            bytes
                .try_reserve(count)
                .map_err(|error| Error::ResourceLimit(error.to_string()))?;
            bytes.extend_from_slice(&chunk[..count]);
        }
        self.load_assembly_at_origin(&bytes, origin)
    }
    pub fn assembly(&self, id: usize) -> Result<&Assembly> {
        if id == scalar_il::ASSEMBLY {
            return self.scalar_il.image.as_deref().ok_or_else(|| Error::TypeLoad("no scalar IL methods defined".into()));
        }
        if self.managed_loading.retired.contains(&id) {
            return Err(Error::TypeLoad(format!("assembly index {id} has been unloaded")));
        }
        self.assemblies
            .get(id)
            .map(|a| a.as_ref())
            .ok_or_else(|| Error::TypeLoad(format!("invalid assembly index {id}")))
    }
    pub fn assemblies(&self) -> impl Iterator<Item = (usize, &Assembly)> {
        self.assemblies
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.managed_loading.retired.contains(i))
            .map(|(i, a)| (i, a.as_ref()))
    }
    pub fn bind(
        &mut self,
        key: MethodKey,
        callback: impl Fn(&mut Runtime, &[Value]) -> Result<Option<Value>> + Send + Sync + 'static,
    ) {
        self.bindings.insert(key, Arc::new(callback));
    }
    pub fn output(&self) -> &str {
        &self.output
    }
    pub fn take_output(&mut self) -> String {
        std::mem::take(&mut self.output)
    }
    pub fn root(&self, object: ObjectRef) -> Result<RootedObject> {
        self.heap.root(object)
    }
    /// Executed IL instructions plus charged work from metered numeric intrinsics.
    pub fn steps_executed(&self) -> u64 {
        self.steps
    }
    pub fn string(&mut self, s: &str) -> Result<ObjectRef> {
        let count = s.encode_utf16().count();
        self.heap.check_string_allocation(count)?;
        let mut text = Vec::new();
        text.try_reserve_exact(count)
            .map_err(|error| Error::ResourceLimit(error.to_string()))?;
        text.extend(s.encode_utf16());
        self.string_utf16(text)
    }
    pub fn string_utf16(&mut self, s: Vec<u16>) -> Result<ObjectRef> {
        self.heap.allocate(ObjectData::String(s))
    }
    pub fn string_value(&self, value: &Value) -> Result<Vec<u16>> {
        match value {
            Value::Object(o) => match self.heap.get(*o)? {
                ObjectData::String(s) => Ok(s.clone()),
                _ => Err(Error::InvalidProgram("expected System.String".into())),
            },
            Value::Null => Err(managed("System.NullReferenceException", "null string")),
            _ => Err(Error::InvalidProgram("expected string reference".into())),
        }
    }
    pub fn get_string(&self, o: ObjectRef) -> Result<String> {
        match self.heap.get(o)? {
            ObjectData::String(s) => Ok(String::from_utf16_lossy(s)),
            _ => Err(Error::InvalidProgram("not a string".into())),
        }
    }
    pub fn collect_garbage(&mut self) -> Result<GcStats> {
        self.retire_exited_host_threads()?;
        let mut roots = self.thread_roots();
        self.thread_gate.add_parked_roots(&mut roots);
        self.synchronization.roots(&mut roots);
        self.wait_handles.roots(&mut roots);
        self.thread_local.roots(&mut roots);
        for (execution, synchronization) in self.host_contexts.values() {
            roots.push(execution.clone());
            roots.push(synchronization.clone());
        }
        roots.extend(self.interned.values().copied().map(Value::Object));
        let metadata = self.metadata_gc_roots(&mut roots)?;
        let result = self.collect_with_finalization(&mut roots, &metadata)?;
        self.reclaim_loader_allocations(&metadata);
        self.task_release_unreachable_timers()?;
        let domain = self.domain.as_mut().expect("active managed domain");
        domain.threading.prune(&domain.heap);
        domain.wait_handles.release_unreachable(&domain.heap);
        domain.thread_local.release_unreachable(&domain.heap);
        domain.time_zone_state.prune(&domain.heap);
        self.prune_resource_admission();
        Ok(result)
    }
    pub fn invoke(&mut self, method: MethodHandle, args: &[Value]) -> Result<Option<Value>> {
        self.thread_status_check()?;
        let top = self.frames.is_empty();
        if top {
            self.steps = 0;
        }
        let result = self.invoke_managed(method, args.to_vec());
        let result = result.map_err(|e| self.public_error(e));
        if top {
            self.pending_exception = None;
        }
        result
    }
    pub fn invoke_static(
        &mut self,
        assembly: usize,
        type_name: &str,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>> {
        let method = self.find_method(assembly, type_name, name, args.len())?;
        self.invoke(method, args)
    }
    pub fn invoke_entry_point(&mut self, assembly: usize, args: &[String]) -> Result<i32> {
        let token = self.assembly(assembly)?.entry_point;
        if token == 0 {
            return Err(Error::MissingMethod(
                "assembly has no managed entry point".into(),
            ));
        }
        let m = MethodHandle::new(assembly, token);
        let n = self
            .assembly(assembly)?
            .method(token)?
            .signature
            .params
            .len();
        let values = if n == 0 {
            Vec::new()
        } else if n == 1 {
            let values = args
                .iter()
                .map(|s| self.string(s).map(Value::Object))
                .collect::<Result<Vec<_>>>()?;
            let o = self.heap.allocate(ObjectData::Array {
                element_type: TypeHandle::builtin(14),
                lengths: vec![values.len()],
                lower_bounds: vec![0],
                elements: values,
            })?;
            vec![Value::Object(o)]
        } else {
            return Err(Error::InvalidProgram(
                "unsupported entry point signature".into(),
            ));
        };
        self.select_entry_for_invocation(assembly)?;
        Ok(match self.invoke(m, &values)? {
            None => 0,
            Some(Value::I32(n)) => n,
            _ => {
                return Err(Error::InvalidProgram(
                    "entry point return type must be void/int32".into(),
                ))
            }
        })
    }
    pub(crate) fn public_error(&self, e: Trap) -> Error {
        match e {
            Trap::Error(Error::ManagedObject(exception)) => {
                // Flatten only at a host boundary. While the live object is
                // inspected the owned error continues to hold its RAII root.
                self.public_error(Trap::Exception(exception.object()))
            }
            Trap::Error(e) => e,
            Trap::Exception(o) => match self.exception_details(o) {
                Ok((ty, message, _, stack_trace)) => Error::Managed {
                    type_name: self
                        .type_name(&ty)
                        .unwrap_or_else(|_| "System.Exception".into()),
                    message,
                    stack_trace,
                },
                Err(e) => e,
            },
        }
    }
    pub(crate) fn transport_error(&self, e: Trap) -> Error {
        match e {
            Trap::Error(error) => error,
            Trap::Exception(object) => {
                let captured = (|| {
                    let root = self.heap.root(object)?;
                    let (ty, message, _, stack_trace) = self.exception_details(object)?;
                    let type_name = self.type_name(&ty)?;
                    Ok(Error::rooted_managed(root, type_name, message, stack_trace))
                })();
                match captured { Ok(error) | Err(error) => error }
            }
        }
    }
    pub(crate) fn record_exception_trace(&mut self, object: ObjectRef, reset: bool) -> Result<()> {
        if !reset && !self.exception_details(object)?.3.is_empty() {
            return Ok(());
        }
        let trace = self.capture_exception_frames(object, reset)?;
        self.replace_exception_trace(object, Vec::new())?;
        for line in trace {
            self.append_exception_trace(object, line)?;
        }
        Ok(())
    }
    pub(crate) fn normalize_trap(&mut self, e: Trap) -> Trap {
        match e {
            Trap::Error(Error::ManagedObject(exception)) => {
                let object = exception.object();
                // ObjectRef includes the heap identity. Reject foreign or
                // retired objects before exposing them to managed unwinding.
                match self.exception_details(object) {
                    Ok(_) => Trap::Exception(object),
                    Err(error) => Trap::Error(error),
                }
            }
            Trap::Error(Error::Managed {
                type_name,
                message,
                stack_trace,
            }) => {
                let ty = self.builtin_type(&type_name);
                match self.heap.allocate(ObjectData::Exception {
                    ty,
                    message,
                    inner: None,
                    stack_trace,
                }) {
                    Ok(o) => Trap::Exception(o),
                    Err(e) => Trap::Error(e),
                }
            }
            x => x,
        }
    }
    pub(crate) fn call_host_binding(
        &mut self,
        callback: &HostCallback,
        args: &[Value],
    ) -> Result<Option<Value>> {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(self, args))) {
            Ok(result) => result,
            Err(_) => {
                let message = "host callback panicked; managed domain is closed".to_string();
                self.poison_domain(message.clone());
                Err(Error::Host(message))
            }
        }
    }
    pub(crate) fn invoke_managed(
        &mut self,
        method: MethodHandle,
        args: Vec<Value>,
    ) -> VmResult<Option<Value>> {
        match self.begin_managed(method, args)? {
            ManagedStart::Immediate(value) => Ok(value),
            ManagedStart::Frame(id) => self.execute_frame(id),
        }
    }
    /// Run managed cleanup after an intrinsic operation with CLI two-pass EH.
    /// Callers include any returned managed values and captured cleanup objects
    /// in `roots`: generic Rust results are not implicitly traced by the heap.
    pub(crate) fn complete_with_cleanup<T>(
        &mut self,
        outcome: VmResult<T>,
        roots: &[Value],
        cleanup: impl FnOnce(&mut Runtime) -> VmResult<()>,
    ) -> VmResult<T> {
        let mark = self.transient_roots.len();
        self.transient_roots.extend_from_slice(roots);
        let outcome = outcome.map_err(|error| self.prepare_unwind(error));
        let original_plan = self.pending_exception.take();
        let original_root = original_plan
            .as_ref()
            .map(|plan| self.heap.root(plan.object))
            .transpose();
        let original_root = match original_root {
            Ok(root) => root,
            Err(error) => {
                self.pending_exception = original_plan;
                self.transient_roots.truncate(mark);
                return Err(error.into());
            }
        };
        let cleaned = cleanup(self);
        self.transient_roots.truncate(mark);
        match cleaned {
            Ok(()) => {
                self.pending_exception = original_plan;
                drop(original_root);
                outcome
            }
            Err(replacement) => {
                // A cleanup failure replaces the original exception and its plan.
                drop(original_root);
                Err(replacement)
            }
        }
    }

    /// Model a catch boundary implemented by a Rust intrinsic rather than an
    /// IL frame. First-pass searches must not run the caller's filters before
    /// the intrinsic has wrapped/captured the inner exception. Preserve an
    /// existing unwind plan across reentrant managed execution and collection.
    pub(crate) fn with_exception_boundary<T>(
        &mut self,
        action: impl FnOnce(&mut Runtime) -> VmResult<T>,
    ) -> VmResult<T> {
        let saved_plan = self.pending_exception.clone();
        let _saved_root = saved_plan
            .as_ref()
            .map(|plan| self.heap.root(plan.object))
            .transpose()?;
        let boundary_count = self.filter_boundaries.len();
        self.pending_exception = None;
        self.filter_boundaries
            .push((self.frames.len(), self.interpreted_handlers.len()));
        let result = action(self);
        self.filter_boundaries.truncate(boundary_count);
        self.pending_exception = saved_plan;
        result
    }
    /// Prepare a managed frame without recursively executing its IL. The driver
    /// uses Runtime.frames as its call stack, independently of the native stack.
    pub(crate) fn begin_managed(
        &mut self,
        method: MethodHandle,
        args: Vec<Value>,
    ) -> VmResult<ManagedStart> {
        if method.assembly == scalar_il::ASSEMBLY && !args.iter().all(|v| matches!(v, Value::I32(_))) {
            return Err(invalid("scalar IL requires Int32 arguments").into());
        }
        if self.frames.len() >= self.config.max_frames {
            return Err(Error::ResourceLimit("maximum managed call depth reached".into()).into());
        }
        let mark = self.transient_roots.len();
        self.transient_roots.push(Value::MethodPtr(method.clone()));
        self.transient_roots.extend(args.iter().cloned());
        let result = (|| {
        let definition = self
            .assembly(method.assembly)?
            .method(method.token)?
            .clone();
        self.validate_method_constraints(&method)?;
        let owner = TypeHandle {
            assembly: method.assembly,
            token: definition.owner,
            generic_args: method.type_args.clone(),
        };
        self.validate_runtime_instantiation(&owner)?;
        for argument in &method.method_args {
            self.validate_runtime_instantiation(argument)?;
        }
        let expected =
            definition.signature.params.len() + usize::from(definition.signature.has_this);
        if args.len() != expected {
            return Err(Error::InvalidProgram(format!(
                "{} needs {expected} arguments, received {}",
                definition.name,
                args.len()
            ))
            .into());
        }
        let image = self.assembly(method.assembly)?;
        if image.has_custom_attribute(
            0x2000_0001,
            "System.Runtime.CompilerServices.ReferenceAssemblyAttribute",
        )? {
            return Err(Error::Unsupported(format!(
                "'{}' is a reference assembly for metadata inspection, not executable code",
                image.name
            ))
            .into());
        }
        if image.cli_flags & 0x0000_0002 != 0 && usize::BITS != 32 {
            return Err(Error::Unsupported(format!(
                "'{}' requires a 32-bit process; this interpreter has {}-bit native integers",
                image.name,
                usize::BITS
            ))
            .into());
        }
        if image.pe_magic == 0x020b && usize::BITS != 64 {
            return Err(Error::Unsupported(format!(
                "'{}' is PE32+ and requires a 64-bit process",
                image.name
            ))
            .into());
        }
        // Existing managed values must not change type identity halfway through
        // execution because a host edits the version redirect policy.
        self.binding_frozen = true;
            let owner = TypeHandle {
                assembly: method.assembly,
                token: definition.owner,
                generic_args: method.type_args.clone(),
            };
            self.ensure_method_initialized(&owner, &definition)?;
            let ext = ExternalMethod {
                owner: owner.clone(),
                name: definition.name.clone(),
                signature: definition.signature.clone(),
                assembly: method.assembly,
                method_args: method.method_args.clone(),
                method_token: Some(definition.token),
            };
            if method.assembly == scalar_il::ASSEMBLY {
                if let Some(action) = self.scalar_il.intrinsics.get(&method.token).cloned() {
                    return self.call_host_binding(&action, &args)
                        .map(ManagedStart::Immediate)
                        .map_err(Trap::from);
                }
            }
            let key = self.external_key(&ext)?;
            if let Some(callback) = self.bindings.get(&key).cloned() {
                return self
                    .call_host_binding(&callback, &args)
                    .map(ManagedStart::Immediate)
                    .map_err(Trap::from);
            }
            // A valid vararg MethodDef is metadata, not an executable fixed-
            // arity method. Optional argument lists require their own ABI.
            // Explicit host bindings above may implement an embedding policy.
            if definition.signature.calling_convention == 5
                || definition.signature.sentinel.is_some()
            {
                return Err(Error::Unsupported(
                    "managed vararg invocation requires an explicit host binding".into(),
                )
                .into());
            }
            if definition.body.is_none() {
                return self.call_external(&ext, &args).map(ManagedStart::Immediate);
            }
            let body = if let Some(b) = self.bodies.get(&(method.assembly, method.token)) {
                b.clone()
            } else {
                let b = Arc::new(
                    definition
                        .body
                        .clone()
                        .ok_or_else(|| Error::MissingMethod(definition.name.clone()))?,
                );
                self.bodies
                    .insert((method.assembly, method.token), b.clone());
                b
            };
            let mut locals = Vec::with_capacity(body.locals.len());
            for sig in &body.locals {
                locals.push(self.default_for_sig(
                    method.assembly,
                    sig,
                    &method.type_args,
                    &method.method_args,
                )?);
            }
            let id = self.next_frame;
            self.next_frame = self
                .next_frame
                .checked_add(1)
                .ok_or_else(|| Error::ResourceLimit("frame id exhausted".into()))?;
            let boundaries = Arc::new(interpreter::validate_code(&body)?);
            self.frames.push(Frame {
                id,
                method,
                body,
                pc: 0,
                last_pc: 0,
                args,
                locals,
                stack: Vec::new(),
                exception: None,
                prefixes: Prefixes::default(),
                boundaries,
                continuation: None,
            });
            Ok(ManagedStart::Frame(id))
        })();
        self.transient_roots.truncate(mark);
        result
    }
    pub(crate) fn finish_frame(
        &mut self,
        id: u64,
        outcome: VmResult<Option<Value>>,
    ) -> VmResult<Option<Value>> {
        let outcome = outcome.map_err(|e| self.normalize_trap(e));
        if let Err(Trap::Exception(object)) = &outcome {
            let _ = self.record_exception_trace(*object, false);
        }
        let frame = self
            .frames
            .pop()
            .ok_or_else(|| invalid("lost interpreter frame"))?;
        if frame.id != id {
            return Err(invalid("interpreter frame ordering corrupted").into());
        }
        self.release_native_frame(id)?;
        outcome
    }
    pub(crate) fn begin_target(
        &mut self,
        target: CallTarget,
        args: Vec<Value>,
    ) -> VmResult<ManagedStart> {
        match target {
            CallTarget::Managed(m) => self.begin_managed(m, args),
            CallTarget::External(e) => {
                let mark = self.transient_roots.len();
                self.transient_roots.extend(args.iter().cloned());
                let result = self.call_external(&e, &args).map(ManagedStart::Immediate);
                self.transient_roots.truncate(mark);
                result
            }
        }
    }
    pub(crate) fn invoke_target(
        &mut self,
        target: CallTarget,
        args: Vec<Value>,
    ) -> VmResult<Option<Value>> {
        match self.begin_target(target, args)? {
            ManagedStart::Immediate(value) => Ok(value),
            ManagedStart::Frame(id) => self.execute_frame(id),
        }
    }
    pub(crate) fn ensure_initialized(&mut self, ty: &TypeHandle) -> VmResult<()> {
        self.validate_runtime_instantiation(ty)?;
        if ty.is_builtin() {
            return regex::ensure_initialized(self, ty);
        }
        // C# module initializers are emitted as <Module>..cctor. They run once
        // before user methods or static fields in this module are accessed.
        // The ordinary Running/Failed states also cover recursive initialization
        // and cache a module-initializer failure without re-executing its IL.
        if ty.token != 0x0200_0001 {
            let module = TypeHandle {
                assembly: ty.assembly,
                token: 0x0200_0001,
                generic_args: vec![],
            };
            self.ensure_initialized(&module)?;
        }
        self.binding_frozen = true;
        let thread_id = self.thread_id;
        loop {
            match self.type_init.get(ty).cloned() {
                Some(TypeInit::Ready) => return Ok(()),
                Some(TypeInit::Running(owner)) if owner == thread_id => return Ok(()),
                Some(TypeInit::Failed(error)) => return Err(error),
                Some(TypeInit::Running(owner)) => {
                    // Waiting on a foreign initializer is required, except when
                    // the implicit cctor locks themselves form a cycle. CLI
                    // permits observing already-zeroed storage to break that
                    // cycle; do not invent a second initializer invocation.
                    let mut at = owner;
                    let mut seen = HashSet::new();
                    while seen.insert(at) {
                        if at == thread_id {
                            return Ok(());
                        }
                        let Some((waiting_type, next)) = self.type_init_waits.get(&at).cloned()
                        else {
                            break;
                        };
                        // A notified waiter may not yet have reacquired the
                        // domain. Its old edge is no longer a dependency once
                        // that exact initializer has completed. Comparing only
                        // the owner would invent cycles after nested cctors.
                        if !matches!(self.type_init.get(&waiting_type), Some(TypeInit::Running(owner)) if *owner == next)
                        {
                            break;
                        }
                        at = next;
                    }
                    self.type_init_waits.insert(thread_id, (ty.clone(), owner));
                    // The OS thread parks with all its frames and native roots
                    // published. A short timed wait also handles completion
                    // without making type initialization depend on a task pump.
                    let waited = self.thread_park(Some(std::time::Duration::from_millis(1)));
                    self.type_init_waits.remove(&thread_id);
                    waited?;
                }
                None => break,
            }
        }
        self.type_init
            .insert(ty.clone(), TypeInit::Running(thread_id));
        let result = (|| {
            let def = self.assembly(ty.assembly)?.type_def(ty.token)?.clone();
            for token in &def.fields {
                let f = self.assembly(ty.assembly)?.field(*token)?.clone();
                if f.flags & 0x10 != 0 {
                    let key = FieldHandle::new(ty.assembly, *token, ty.clone());
                    let mut v = if let Some(c) = f.constant {
                        self.constant_value(c)?
                    } else {
                        self.default_for_sig(ty.assembly, &f.ty, &ty.generic_args, &[])?
                    };
                    if let Some(rva) = f.rva {
                        let field_type=self.resolve_sig(ty.assembly,&f.ty,&ty.generic_args,&[])?;
                        let layout=self.reference_free_value_layout(&field_type)?;
                        let bytes=self.assembly(ty.assembly)?.rva_bytes(rva,layout.size)?;
                        crate::heap::decode_native_value(&layout,bytes,&mut v)?;
                    }
                    if self.field_is_thread_static(&key)? {
                        self.thread_static_defaults
                            .entry(key.clone())
                            .or_insert(v.clone());
                        self.thread_statics
                            .entry(thread_id)
                            .or_default()
                            .entry(key)
                            .or_insert(v);
                    } else {
                        self.statics.entry(key).or_insert(v);
                    }
                }
            }
            let ctor = def.methods.iter().copied().find(|t| {
                self.assembly(ty.assembly)
                    .and_then(|a| a.method(*t))
                    .is_ok_and(|m| m.name == ".cctor")
            });
            if let Some(token) = ctor {
                if let Err(e) = self.with_exception_boundary(|runtime| {
                    runtime.invoke_managed(
                        MethodHandle {
                            assembly: ty.assembly,
                            token,
                            type_args: ty.generic_args.clone(),
                            method_args: Vec::new(),
                        },
                        Vec::new(),
                    )
                }) {
                    return match self.normalize_trap(e) {
                        Trap::Exception(inner) => {
                            let object = self.new_type_initialization_exception(ty, inner)?;
                            Err(Trap::Exception(object))
                        }
                        other => Err(other),
                    };
                }
            }
            Ok(())
        })();
        self.type_init.insert(
            ty.clone(),
            match &result {
                Ok(()) => TypeInit::Ready,
                Err(e) => TypeInit::Failed(e.clone()),
            },
        );
        // Remove only dependencies on this initializer. The same thread can
        // still own an outer initializer whose waiters must remain visible.
        self.type_init_waits
            .retain(|_, (waiting_type, _)| waiting_type != ty);
        self.thread_notify();
        result
    }
    pub(crate) fn constant_value(&mut self, c: Constant) -> Result<Value> {
        Ok(match c {
            Constant::Bool(v) => Value::I32(i32::from(v)),
            Constant::Char(v) => Value::I32(v as i32),
            Constant::I1(v) => Value::I32(v as i32),
            Constant::U1(v) => Value::I32(v as i32),
            Constant::I2(v) => Value::I32(v as i32),
            Constant::U2(v) => Value::I32(v as i32),
            Constant::I4(v) => Value::I32(v),
            Constant::U4(v) => Value::I32(v as i32),
            Constant::I8(v) => Value::I64(v),
            Constant::U8(v) => Value::I64(v as i64),
            Constant::R4(v) => Value::F32(v),
            Constant::R8(v) => Value::F64(v),
            Constant::String(v) => Value::Object(self.string_utf16(v)?),
            Constant::Null => Value::Null,
        })
    }
    pub(crate) fn frame(&self, id: u64) -> Result<&Frame> {
        self.frames
            .iter()
            .find(|f| f.id == id)
            .ok_or_else(|| Error::InvalidProgram("reference to expired stack frame".into()))
    }
    pub(crate) fn frame_mut(&mut self, id: u64) -> Result<&mut Frame> {
        self.frames
            .iter_mut()
            .find(|f| f.id == id)
            .ok_or_else(|| Error::InvalidProgram("reference to expired stack frame".into()))
    }
    /// Read a managed reference; expired frames and stale object handles are errors.
    pub fn read_byref(&self, r: &ManagedByRef) -> Result<Value> {
        if matches!(r, ManagedByRef::Reinterpreted { .. } | ManagedByRef::Native { .. }) {
            return self.extended_address_read(r);
        }
        if matches!(r, ManagedByRef::MemoryView { .. }) {
            return self.memory_view_read(r);
        }
        match r {
            ManagedByRef::Argument { frame, index } => {
                self.frame(*frame)?.args.get(*index).cloned()
            }
            ManagedByRef::Local { frame, index } => self.frame(*frame)?.locals.get(*index).cloned(),
            ManagedByRef::Static(f) => self.statics.get(f).cloned(),
            ManagedByRef::ThreadStatic { thread_id, field } => self
                .thread_statics
                .get(thread_id)
                .and_then(|fields| fields.get(field))
                .cloned(),
            ManagedByRef::Field { object, field } => match self.heap.get(*object)? {
                ObjectData::Instance { fields, .. } => fields.get(field).cloned(),
                _ => None,
            },
            ManagedByRef::ArrayElement { array, index } => match self.heap.get(*array)? {
                ObjectData::Array { elements, .. } => elements.get(*index).cloned(),
                _ => None,
            },
            ManagedByRef::StringElement { string, index } => match self.heap.get(*string)? {
                ObjectData::String(chars) => chars.get(*index).map(|c| Value::I32(i32::from(*c))),
                _ => None,
            },
            ManagedByRef::MemoryView { .. } => unreachable!("handled byte view"),
            ManagedByRef::Reinterpreted { .. } | ManagedByRef::Native { .. } => unreachable!("handled extended address"),
            ManagedByRef::Boxed(o) => match self.heap.get(*o)? {
                ObjectData::Boxed { value, .. } => Some(value.clone()),
                _ => None,
            },
            ManagedByRef::StructField { parent, field } => match self.read_byref(parent)? {
                Value::Struct(v) => v.fields.get(field).cloned(),
                _ => None,
            },
        }
        .ok_or_else(|| Error::InvalidProgram("invalid managed interior reference".into()))
    }
    /// Write through a managed reference. The host must supply a value matching its declared type.
    pub fn write_byref(&mut self, r: &ManagedByRef, v: Value) -> Result<()> {
        // CLI arithmetic uses an internal floating-point stack type. A field,
        // array or box store commits its declared R4/R8 storage precision.
        let v = if matches!(v,Value::F32(_)|Value::F64(_))
            && !matches!(r,ManagedByRef::Local {..}|ManagedByRef::Argument {..}) {
            match (self.address_element_type(r)?,v) {
                (ty,Value::F64(value)) if ty==TypeHandle::builtin(12)=>Value::F32(value as f32),
                (ty,Value::F32(value)) if ty==TypeHandle::builtin(13)=>Value::F64(f64::from(value)),
                (_,value)=>value,
            }
        } else {v};
        if matches!(r, ManagedByRef::Reinterpreted { .. } | ManagedByRef::Native { .. }) {
            return self.extended_address_write(r, v);
        }
        if matches!(r, ManagedByRef::MemoryView { .. }) {
            return self.memory_view_write(r, v);
        }
        if matches!(r, ManagedByRef::Static(field) if field.owner.is_builtin()) {
            return Err(invalid("core readonly static field cannot be written"));
        }
        if let ManagedByRef::ArrayElement {array,index}=r {
            self.heap.admit_array_value_update(*array,*index,std::slice::from_ref(&v))?;
        }
        if let ManagedByRef::Field {object,..} | ManagedByRef::Boxed(object) = r {
            let previous=self.read_byref(r)?;
            self.heap.admit_value_update(*object,&previous,&v)?;
        }
        let slot = match r {
            ManagedByRef::Argument { frame, index } => self.frame_mut(*frame)?.args.get_mut(*index),
            ManagedByRef::Local { frame, index } => self.frame_mut(*frame)?.locals.get_mut(*index),
            ManagedByRef::Static(f) => self.statics.get_mut(f),
            ManagedByRef::ThreadStatic { thread_id, field } => self
                .thread_statics
                .get_mut(thread_id)
                .and_then(|fields| fields.get_mut(field)),
            ManagedByRef::Field { object, field } => match self.heap.get_mut(*object)? {
                ObjectData::Instance { fields, .. } => fields.get_mut(field),
                _ => None,
            },
            ManagedByRef::ArrayElement { array, index } => match self.heap.get_mut(*array)? {
                ObjectData::Array { elements, .. } => elements.get_mut(*index),
                _ => None,
            },
            ManagedByRef::StringElement { .. } => {
                return Err(invalid("string elements are readonly"))
            }
            ManagedByRef::MemoryView { .. } => unreachable!("handled byte view"),
            ManagedByRef::Reinterpreted { .. } | ManagedByRef::Native { .. } => unreachable!("handled extended address"),
            ManagedByRef::Boxed(o) => match self.heap.get_mut(*o)? {
                ObjectData::Boxed { value, .. } => Some(value),
                _ => None,
            },
            ManagedByRef::StructField { parent, field } => {
                let mut whole = self.read_byref(parent)?;
                if let Value::Struct(s) = &mut whole {
                    if s.fields.contains_key(field) {
                        self.write_struct_field(s,field,v)?;
                        return self.write_byref(parent, whole);
                    }
                }
                return Err(Error::InvalidProgram(
                    "struct interior field not found".into(),
                ));
            }
        }
        .ok_or_else(|| Error::InvalidProgram("invalid managed write reference".into()))?;
        *slot = v;
        Ok(())
    }
    pub(crate) fn deref(&self, v: &Value) -> Result<Value> {
        if let Value::ByRef(r) = v {
            self.read_byref(r)
        } else {
            Ok(v.clone())
        }
    }
}
pub(crate) fn managed(ty: &str, message: &str) -> Error {
    Error::Managed {
        type_name: ty.into(),
        message: message.into(),
        stack_trace: Vec::new(),
    }
}
pub(crate) fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidProgram(message.into())
}
