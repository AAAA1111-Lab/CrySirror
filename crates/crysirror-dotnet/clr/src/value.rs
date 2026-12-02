//! Managed values and identities shared by the interpreter and future backends.
//!
//! A metadata token is meaningful only in its assembly. Managed object handles
//! additionally carry a heap identity and generation; they are not native
//! addresses. Interior references preserve their owner so the collector can
//! retain it without interpreting an integer as a pointer.

use std::collections::HashMap;

use crate::{Error, Result};

pub type AssemblyId = usize;

/// The identity of a constructed managed type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeHandle {
    pub assembly: AssemblyId,
    pub token: u32,
    pub generic_args: Vec<TypeHandle>,
}

impl TypeHandle {
    pub fn new(assembly: AssemblyId, token: u32) -> Self {
        Self {
            assembly,
            token,
            generic_args: Vec::new(),
        }
    }

    /// Built-in types use their CLI element-type code as the token.
    pub fn builtin(element_type: u32) -> Self {
        Self::new(usize::MAX, element_type)
    }

    pub fn is_builtin(&self) -> bool {
        self.assembly == usize::MAX
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MethodHandle {
    pub assembly: AssemblyId,
    pub token: u32,
    pub type_args: Vec<TypeHandle>,
    pub method_args: Vec<TypeHandle>,
}

impl MethodHandle {
    pub fn new(assembly: AssemblyId, token: u32) -> Self {
        Self {
            assembly,
            token,
            type_args: Vec::new(),
            method_args: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldHandle {
    pub assembly: AssemblyId,
    pub token: u32,
    pub owner: TypeHandle,
}

impl FieldHandle {
    pub fn new(assembly: AssemblyId, token: u32, owner: TypeHandle) -> Self {
        Self {
            assembly,
            token,
            owner,
        }
    }
}

/// An opaque managed identity, checked on every heap access.
///
/// Copying this value does not root the object. Host callers that retain an
/// object across a collection must use [`crate::heap::RootedObject`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectRef {
    pub heap_id: u64,
    pub slot: u32,
    pub generation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RuntimeToken {
    Type(TypeHandle),
    Method(MethodHandle),
    Field(FieldHandle),
}

/// An interior managed reference, separate from ordinary object references.
///
/// Frame ids prevent a reference to a returned frame from accidentally naming
/// a new frame at the same depth. The executor must validate frame liveness
/// and include live frame/static values in the roots passed to the collector.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ManagedByRef {
    Argument {
        frame: u64,
        index: usize,
    },
    Local {
        frame: u64,
        index: usize,
    },
    Field {
        object: ObjectRef,
        field: FieldHandle,
    },
    ArrayElement {
        array: ObjectRef,
        index: usize,
    },
    /// An immutable UTF-16 location used by string-backed `ReadOnlySpan<char>`.
    StringElement {
        string: ObjectRef,
        index: usize,
    },
    /// A typed, native-endian byte view into an existing reference-free array
    /// (or immutable UTF-16 string). The runtime validates both cached layouts
    /// and the owner's identity before every access; this is never a pointer
    /// into Rust's `Value` representation or an independent backing copy.
    MemoryView {
        owner: ObjectRef,
        source_element: TypeHandle,
        target_element: TypeHandle,
        byte_offset: usize,
        read_only: bool,
    },
    /// A byte reinterpretation of a live local, field, box or other managed
    /// location. The source address, not a copied value, owns its lifetime.
    Reinterpreted {
        base: Box<ManagedByRef>,
        source_element: TypeHandle,
        target_element: TypeHandle,
        byte_offset: isize,
        read_only: bool,
    },
    /// A typed location in a checked native allocation or active pin mirror.
    /// Zero represents a null byref and may be compared without dereferencing.
    Native {
        address: usize,
        element: TypeHandle,
        read_only: bool,
    },
    Static(FieldHandle),
    /// A thread-relative static address captures the originating managed thread.
    /// It must not silently retarget another thread after an execution handoff.
    ThreadStatic {
        thread_id: u64,
        field: FieldHandle,
    },
    Boxed(ObjectRef),
    StructField {
        parent: Box<ManagedByRef>,
        field: FieldHandle,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct StructValue {
    pub ty: TypeHandle,
    pub fields: HashMap<FieldHandle, Value>,
}

impl StructValue {
    pub fn new(ty: TypeHandle) -> Self {
        Self {
            ty,
            fields: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    NativeInt(isize),
    Null,
    Object(ObjectRef),
    Struct(Box<StructValue>),
    ByRef(ManagedByRef),
    MethodPtr(MethodHandle),
    Token(RuntimeToken),
}

impl Value {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::I32(_) => "int32",
            Self::I64(_) => "int64",
            Self::F32(_) => "float32",
            Self::F64(_) => "float64",
            Self::NativeInt(_) => "native int",
            Self::Null => "null",
            Self::Object(_) => "object",
            Self::Struct(_) => "value type",
            Self::ByRef(_) => "managed byref",
            Self::MethodPtr(_) => "method pointer",
            Self::Token(_) => "runtime token",
        }
    }

    fn mismatch(&self, expected: &str) -> Error {
        Error::InvalidProgram(format!("expected {expected}, received {}", self.kind()))
    }

    pub fn as_i32(&self) -> Result<i32> {
        match self {
            Self::I32(value) => Ok(*value),
            _ => Err(self.mismatch("int32")),
        }
    }

    pub fn as_i64(&self) -> Result<i64> {
        match self {
            Self::I64(value) => Ok(*value),
            _ => Err(self.mismatch("int64")),
        }
    }

    pub fn as_f32(&self) -> Result<f32> {
        match self {
            Self::F32(value) => Ok(*value),
            _ => Err(self.mismatch("float32")),
        }
    }

    pub fn as_f64(&self) -> Result<f64> {
        match self {
            Self::F64(value) => Ok(*value),
            _ => Err(self.mismatch("float64")),
        }
    }

    pub fn as_native_int(&self) -> Result<isize> {
        match self {
            Self::NativeInt(value) => Ok(*value),
            _ => Err(self.mismatch("native int")),
        }
    }

    pub fn as_object(&self) -> Result<ObjectRef> {
        match self {
            Self::Object(object) => Ok(*object),
            Self::Null => Err(Error::Managed {
                type_name: "System.NullReferenceException".into(),
                message: "Object reference not set to an instance of an object.".into(),
                stack_trace: Vec::new(),
            }),
            _ => Err(self.mismatch("object reference")),
        }
    }

    pub fn object_ref(&self) -> Option<ObjectRef> {
        match self {
            Self::Object(object) => Some(*object),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Visit managed heap owners contained in this value, including nested
    /// value types and interior references. Traversal uses an explicit stack.
    ///
    /// Argument/local/static byrefs are resolved by the executor, whose live
    /// frames and statics must already be among the collector roots.
    pub fn visit_object_refs(&self, mut visitor: impl FnMut(ObjectRef)) {
        enum Part<'a> {
            Value(&'a Value),
            ByRef(&'a ManagedByRef),
        }
        let mut pending = vec![Part::Value(self)];
        while let Some(part) = pending.pop() {
            match part {
                Part::Value(Self::Object(object)) => visitor(*object),
                Part::Value(Self::Struct(value)) => {
                    pending.extend(value.fields.values().map(Part::Value));
                }
                Part::Value(Self::ByRef(byref)) => pending.push(Part::ByRef(byref)),
                Part::ByRef(ManagedByRef::Field { object, .. }) => visitor(*object),
                Part::ByRef(ManagedByRef::ArrayElement { array, .. }) => visitor(*array),
                Part::ByRef(ManagedByRef::StringElement { string, .. }) => visitor(*string),
                Part::ByRef(ManagedByRef::MemoryView { owner, .. }) => visitor(*owner),
                Part::ByRef(ManagedByRef::Boxed(object)) => visitor(*object),
                Part::ByRef(ManagedByRef::StructField { parent, .. })
                | Part::ByRef(ManagedByRef::Reinterpreted { base: parent, .. }) => {
                    pending.push(Part::ByRef(parent));
                }
                _ => {}
            }
        }
    }
}

impl From<i32> for Value {
    fn from(value: i32) -> Self {
        Self::I32(value)
    }
}
impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::I64(value)
    }
}
impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Self::F32(value)
    }
}
impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Self::F64(value)
    }
}
impl From<ObjectRef> for Value {
    fn from(value: ObjectRef) -> Self {
        Self::Object(value)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DelegateTarget {
    pub method: MethodHandle,
    pub target: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ObjectData {
    Instance {
        ty: TypeHandle,
        fields: HashMap<FieldHandle, Value>,
    },
    /// UTF-16 code units are preserved, including unpaired surrogates.
    String(Vec<u16>),
    Array {
        element_type: TypeHandle,
        lengths: Vec<usize>,
        lower_bounds: Vec<isize>,
        elements: Vec<Value>,
    },
    Boxed {
        ty: TypeHandle,
        value: Value,
    },
    Delegate {
        ty: TypeHandle,
        invocations: Vec<DelegateTarget>,
    },
    Exception {
        ty: TypeHandle,
        message: String,
        inner: Option<ObjectRef>,
        stack_trace: Vec<String>,
    },
    Reflection {
        ty: TypeHandle,
        target: RuntimeToken,
    },
}

impl ObjectData {
    pub fn visit_object_refs(&self, mut visitor: impl FnMut(ObjectRef)) {
        match self {
            Self::Instance { fields, .. } => {
                for value in fields.values() {
                    value.visit_object_refs(&mut visitor);
                }
            }
            Self::Array { elements, .. } => {
                for value in elements {
                    value.visit_object_refs(&mut visitor);
                }
            }
            Self::Boxed { value, .. } => value.visit_object_refs(visitor),
            Self::Delegate { invocations, .. } => {
                for target in invocations {
                    target.target.visit_object_refs(&mut visitor);
                }
            }
            Self::Exception {
                inner: Some(object),
                ..
            } => visitor(*object),
            Self::String(_) | Self::Exception { inner: None, .. } | Self::Reflection { .. } => {}
        }
    }
}
