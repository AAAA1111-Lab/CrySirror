//! The two .NET 8 marshal operations deliberately expose managed array aliasing.
//! They never manufacture or reinterpret a native pointer.
use super::*;
pub(super) const MARSHAL: &str = "System.Runtime.InteropServices.ImmutableCollectionsMarshal";
pub(super) fn marshal(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
) -> VmResult<Option<Value>> {
    require(
        !e.signature.has_this && e.owner.generic_args.is_empty() && e.method_args.len() == 1,
        e,
    )?;
    let item = &e.method_args[0];
    let array = vector(vm, item)?;
    let immutable = generic(vm, Family::Array.name(), &e.method_args);
    match e.name.as_str() {
        "AsArray" => {
            require(p == [immutable] && *r == array, e)?;
            get(vm, &args[0], DATA).map(Some).map_err(Into::into)
        }
        "AsImmutableArray" => {
            require(p == [array.clone()] && *r == immutable, e)?;
            if matches!(args[0], Value::Null) {
                return default_value(vm, r).map_err(Into::into);
            }
            if !vm.value_fits(&args[0], &array)? {
                return Err(managed("System.InvalidCastException", "array element type").into());
            }
            make_with_data(
                vm,
                r.clone(),
                Family::Array,
                args[0].as_object()?,
                Value::Null,
                Value::Null,
            )
            .map(Some)
        }
        _ => Err(unsupported(e)),
    }
}
