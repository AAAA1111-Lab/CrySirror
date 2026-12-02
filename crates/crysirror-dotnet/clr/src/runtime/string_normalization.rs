//! String Unicode normalization for the four fixed .NET8 forms.
use super::*;
const FORM: &str = "System.Text.NormalizationForm";

fn unsupported(e: &ExternalMethod) -> Trap {
    Error::Unsupported(format!("String normalization declaration {} {:?}",e.name,e.signature)).into()
}
fn invalid_argument(vm: &mut Runtime, param: &str) -> Trap {
    vm.reflection_instantiation_error("System.ArgumentException",
        "Invalid Unicode normalization argument.", Some(param))
}
fn work(vm: &mut Runtime, count: usize) -> Result<()> {
    vm.steps =
        vm.steps.checked_add(u64::try_from(count).map_err(|_|
                                Error::ResourceLimit("normalization work overflow".into()))?).ok_or_else(||
                    Error::ResourceLimit("normalization work overflow".into()))?;
    if vm.config.max_steps.is_some_and(|limit| vm.steps > limit) {
        return Err(Error::ResourceLimit("normalization execution budget".into()));
    }
    Ok(())
}
fn charge_non_ascii_runs(vm: &mut Runtime, text: &[u16]) -> Result<()> {
    let mut run = 0usize;
    let mut cost = 0usize;
    for &c in text {
        if c >= 128 {
            run =
                run.checked_add(1).ok_or_else(||
                            Error::ResourceLimit("normalization run overflow".into()))?;
            cost =
                cost.checked_add(run).ok_or_else(||
                            Error::ResourceLimit("normalization work overflow".into()))?;
        } else { run = 0; }
    }
    // Canonical reordering can require quadratic work inside a long run.
    // Charge before the native normalization routine is entered.
    work(vm, cost)
}
pub(crate) fn call(vm: &mut Runtime, e: &ExternalMethod, args: &[Value])
    -> Option<VmResult<Option<Value>>> {
    if !e.owner.is_builtin() ||
                vm.base_type_name(&e.owner).ok()?.as_str() != "System.String"
            || !matches!(e.name.as_str(),"Normalize"|"IsNormalized") {
        return None;
    }
    let mark = vm.transient_roots.len();
    vm.transient_roots.extend_from_slice(args);
    let result =
        (||
                    {
                        if !e.signature.has_this || e.signature.explicit_this ||
                                                        e.signature.calling_convention != 0 ||
                                                    e.signature.sentinel.is_some() ||
                                                e.signature.generic_arity != 0 || !e.method_args.is_empty()
                                        || !e.owner.generic_args.is_empty() ||
                                    args.len() != e.signature.params.len() + 1 ||
                                e.signature.params.len() > 1 {
                            return Err(unsupported(e));
                        }
                        for sig in
                            e.signature.params.iter().chain(std::iter::once(&e.signature.return_type))
                            {
                            if !vm.linq_signature_type_kind(e, sig, 0) {
                                return Err(unsupported(e));
                            }
                        }
                        let returned =
                            vm.resolve_sig(e.assembly, &e.signature.return_type, &[],
                                    &[])?;
                        let expected = if e.name == "Normalize" { 14 } else { 2 };
                        if returned != TypeHandle::builtin(expected) {
                            return Err(unsupported(e));
                        }
                        if let Some(sig) = e.signature.params.first() {
                            let ty = vm.resolve_sig(e.assembly, sig, &[], &[])?;
                            if !ty.is_builtin() || vm.base_type_name(&ty)? != FORM ||
                                    !ty.generic_args.is_empty() {
                                return Err(unsupported(e));
                            }
                        }
                        if matches!(args[0],Value::Null) {
                            return Err(managed("System.NullReferenceException",
                                            "Object reference not set to an instance of an object.").into());
                        }
                        let form =
                            if args.len() == 2 { args[1].as_i32()? } else { 1 };
                        if !matches!(form,1|2|5|6) {
                            return Err(invalid_argument(vm, "normalizationForm"));
                        }
                        let ObjectData::String(source) =
                            vm.heap.get(args[0].as_object()?)? else {
                                return Err(invalid("String normalization receiver").into());
                            };
                        let length = source.len();
                        work(vm,
                                length.checked_mul(64).ok_or_else(||
                                            Error::ResourceLimit("normalization scan work overflow".into()))?)?;
                        let source = vm.string_value(&args[0])?;
                        if source.iter().any(|c| *c == 0xfffe) ||
                                char::decode_utf16(source.iter().copied()).any(|c|
                                        c.is_err()) {
                            return Err(invalid_argument(vm, "strInput"));
                        }
                        let ascii = source.iter().all(|c| *c < 128);
                        if !ascii { charge_non_ascii_runs(vm, &source)?; }
                        let normalized =
                            ascii || uri::idn::is_normalized(&source, form)?;
                        if e.name == "IsNormalized" {
                            return Ok(Some(Value::I32(i32::from(normalized))));
                        }
                        if normalized { return Ok(Some(args[0].clone())); }
                        let count = uri::idn::normalized_size(&source, form)?;
                        vm.heap.check_string_allocation(count)?;
                        work(vm, count)?;
                        let output =
                            uri::idn::normalize_exact(&source, form, count)?;
                        Ok(Some(Value::Object(vm.heap.allocate(ObjectData::String(output))?)))
                    })();
    vm.transient_roots.truncate(mark);
    Some(result)
}

#[cfg(test)]
mod tests;
