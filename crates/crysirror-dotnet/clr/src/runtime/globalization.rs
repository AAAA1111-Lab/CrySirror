//! Explicit system-ICU globalization. Managed culture/comparer state is traced;
//! only immutable native collation handles live outside the managed heap.
use super::*;
mod compare;
mod comparer;
mod culture;
mod dates;
use dates::DATE_INFO;
mod numbers;
mod numbers_data;
use numbers::NUMBER_INFO;
pub(crate) use numbers::NumberFormatTarget;
mod icu;
mod rules_data;
mod search;
mod strings;
#[cfg(test)]
mod tests;
mod unicode15;

const CULTURE: &str = "System.Globalization.CultureInfo";
const COMPARE: &str = "System.Globalization.CompareInfo";
const SORT_KEY: &str = "System.Globalization.SortKey";
const STRING_COMPARER: &str = "System.StringComparer";
const ORDINAL: &str = "System.OrdinalStringComparer";
const CULTURAL: &str = "System.CultureAwareStringComparer";
const NAME: u32 = 0xf9a0_0020;
const READ_ONLY: u32 = 0xfb70_0001;
const USER_OVERRIDE: u32 = 0xfb70_0002;
const OPTIONS: u32 = 0xfb70_0003;
const ORIGINAL: u32 = 0xfb70_0004;
const KEY_DATA: u32 = 0xfb70_0005;
const CULTURE_CACHE: u32 = 0xfb70_0010;
const PARENT: u32 = 0xfb70_0006;
const COMPARE_INFO: u32 = 0xfb70_0007;
const CURRENT_KEY: u32 = 0xfb70_0012;
const UI_KEY: u32 = 0xfb70_0013;
const DEFAULT_CURRENT: u32 = 0xfb70_0014;
const DEFAULT_UI: u32 = 0xfb70_0015;
const INVARIANT: u32 = 0xfa30_00ff;
const ORDINAL_FACTORY: u32 = 0xfa30_0001;
const IGNORE_FACTORY: u32 = 0xfb70_0020;
const INVARIANT_FACTORY: u32 = 0xfb70_0021;
const INVARIANT_IGNORE_FACTORY: u32 = 0xfb70_0022;
const ORDINAL_OPTION: i32 = 0x4000_0000;
const IGNORE_ORDINAL_OPTION: i32 = 0x1000_0000;
const STRING_SORT: i32 = 0x2000_0000;

pub(crate) fn canonical_culture(name: &str) -> Result<String> {
    icu::canonical(name)
}
pub(crate) fn provider_description() -> String {
    icu::description()
}
fn argument(message: &str) -> Error {
    managed("System.ArgumentException", message)
}
fn null(message: &str) -> Error {
    managed("System.ArgumentNullException", message)
}
fn field(ty: &TypeHandle, token: u32) -> FieldHandle {
    FieldHandle::new(usize::MAX, token, ty.clone())
}
fn unsupported(e: &ExternalMethod) -> Trap {
    Error::Unsupported(format!(
        "globalization {}::{}, signature {:?}",
        e.owner.token, e.name, e.signature
    ))
    .into()
}
fn options(value: i32, allow_ordinal: bool, allow_sort: bool) -> Result<()> {
    if allow_ordinal && matches!(value, ORDINAL_OPTION | IGNORE_ORDINAL_OPTION) {
        return Ok(());
    }
    let mask = 31 | if allow_sort { STRING_SORT } else { 0 };
    if value & !mask != 0 {
        Err(argument("invalid CompareOptions"))
    } else {
        Ok(())
    }
}
fn hash_bytes(bytes: impl IntoIterator<Item = u8>) -> i32 {
    bytes.into_iter().fold(2166136261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    }) as i32
}

impl Runtime {
    pub(crate) fn globalization_has_affix(
        &mut self,
        text: &[u16],
        pattern: &[u16],
        comparison: i32,
        culture: Option<&Value>,
        suffix: bool,
    ) -> VmResult<bool> {
        if !(0..=5).contains(&comparison) {
            return Err(
                self.completion_parameter_error("System.ArgumentException", "comparisonType")
            );
        }
        self.global_work(text.len().saturating_add(pattern.len()))?;
        if pattern.is_empty() {
            return Ok(true);
        }
        if comparison >= 4 {
            if pattern.len() > text.len() {
                return Ok(false);
            }
            let slice = if suffix {
                &text[text.len() - pattern.len()..]
            } else {
                &text[..pattern.len()]
            };
            return Ok(if comparison == 4 {
                slice == pattern
            } else {
                icu::compare_ordinal_ignore_case(slice, pattern)? == 0
            });
        }
        let name = if comparison >= 2 {
            String::new()
        } else if let Some(culture) = culture {
            self.global_culture_argument(culture)?
        } else {
            self.globalization_current_name(false)?
        };
        Ok(icu::affix(
            &name,
            comparison & 1 != 0,
            text,
            pattern,
            suffix,
        )?)
    }
    /// Single-code-point casing shares the selected ICU provider and culture
    /// validation with String casing. Isolated UTF-16 surrogates are unchanged.
    pub(crate) fn globalization_change_case_scalar(
        &mut self,
        point: u32,
        upper: bool,
        culture: Option<&Value>,
        invariant: bool,
    ) -> VmResult<u32> {
        let name = if invariant {
            String::new()
        } else if let Some(culture) = culture {
            self.global_culture_argument(culture)?
        } else {
            self.globalization_current_name(false)?
        };
        if (0xd800..=0xdfff).contains(&point) {
            return Ok(point);
        }
        let scalar =
            char::from_u32(point).ok_or_else(|| invalid("invalid Unicode scalar for casing"))?;
        let mut buffer = [0; 2];
        let mapped = icu::change_case(scalar.encode_utf16(&mut buffer), upper, &name, false)?;
        let mut decoded = char::decode_utf16(mapped.iter().copied());
        let value = decoded
            .next()
            .and_then(std::result::Result::ok)
            .ok_or_else(|| invalid("casing returned an invalid scalar"))?;
        if decoded.next().is_some() {
            return Err(invalid("simple scalar casing changed scalar count").into());
        }
        Ok(value as u32)
    }
    /// Describe the explicit host globalization provider, without running guest code.
    pub fn globalization_provider_description(&self) -> String {
        provider_description()
    }
    fn global_get(&self, value: &Value, token: u32) -> Result<Value> {
        match self.heap.get(value.as_object()?)? {
            ObjectData::Instance { ty, fields } => Ok(fields
                .get(&field(ty, token))
                .cloned()
                .unwrap_or(Value::Null)),
            _ => Err(invalid("globalization receiver is not an instance")),
        }
    }
    fn global_put(&mut self, value: &Value, token: u32, contents: Value) -> Result<()> {
        match self.heap.get_mut(value.as_object()?)? {
            ObjectData::Instance { ty, fields } => {
                fields.insert(field(ty, token), contents);
                Ok(())
            }
            _ => Err(invalid("globalization receiver is not an instance")),
        }
    }
    fn global_instance(&mut self, name: &str, data: &[(u32, Value)]) -> Result<Value> {
        let ty = self.builtin_type(name);
        let fields = data
            .iter()
            .map(|(token, value)| (field(&ty, *token), value.clone()))
            .collect();
        Ok(Value::Object(
            self.heap.allocate(ObjectData::Instance { ty, fields })?,
        ))
    }
    fn global_name(&self, value: &Value) -> Result<String> {
        self.get_string(self.global_get(value, NAME)?.as_object()?)
    }
    fn global_flag(&self, value: &Value, token: u32) -> Result<bool> {
        Ok(matches!(self.global_get(value,token)?,Value::I32(n) if n != 0))
    }
    fn global_type(&mut self, value: &Value, name: &str) -> Result<bool> {
        if matches!(value, Value::Null) {
            return Ok(false);
        }
        let ty = self.value_type(value)?;
        Ok(ty.is_builtin() && self.base_type_name(&ty)? == name && ty.generic_args.is_empty())
    }
    fn global_work(&mut self, size: usize) -> VmResult<()> {
        self.steps = self
            .steps
            .checked_add(size as u64)
            .and_then(|steps| steps.checked_add(1))
            .ok_or_else(|| Error::ResourceLimit("globalization work overflow".into()))?;
        if self
            .config
            .max_steps
            .is_some_and(|limit| self.steps > limit)
        {
            return Err(
                Error::ResourceLimit("globalization execution budget exhausted".into()).into(),
            );
        }
        self.thread_safepoint()?;
        Ok(())
    }
    fn global_shape(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<(Vec<String>, String)> {
        if e.signature.explicit_this
            || e.signature.calling_convention != 0
            || e.signature.sentinel.is_some()
            || e.signature.generic_arity != 0
            || !e.method_args.is_empty()
            || e.signature.params.len() + usize::from(e.signature.has_this) != args.len()
            || !self.linq_signature_type_kind(e, &e.signature.return_type, 0)
            || !e
                .signature
                .params
                .iter()
                .all(|s| self.linq_signature_type_kind(e, s, 0))
        {
            return Err(unsupported(e));
        }
        let mut names = Vec::new();
        for sig in &e.signature.params {
            let ty = self.resolve_sig(e.assembly, sig, &e.owner.generic_args, &[])?;
            names.push(self.type_name(&ty)?);
        }
        let ty = self.resolve_sig(
            e.assembly,
            &e.signature.return_type,
            &e.owner.generic_args,
            &[],
        )?;
        let result = self.type_name(&ty)?;
        Ok((names, result))
    }
    pub(crate) fn globalization_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !e.owner.is_builtin() {
            return None;
        }
        let owner = self.base_type_name(&e.owner).ok()?;
        let direct = matches!(
            owner.as_str(),
            CULTURE | COMPARE | SORT_KEY | STRING_COMPARER | ORDINAL | CULTURAL | DATE_INFO | NUMBER_INFO
        );
        let string = owner == "System.String"
            && matches!(
                e.name.as_str(),
                "Compare"
                    | "CompareTo"
                    | "ToUpper"
                    | "ToLower"
                    | "ToUpperInvariant"
                    | "ToLowerInvariant"
            )
            || owner == "System.String"
                && e.name == "Equals"
                && (e.signature.params.len() == 3
                    || e.signature.has_this && e.signature.params.len() == 2);
        let forwarded = matches!(
            owner.as_str(),
            "System.ICloneable"
                | "System.IFormatProvider"
                | "System.Collections.IComparer"
                | "System.Collections.IEqualityComparer"
                | "System.Collections.Generic.IComparer`1"
                | "System.Collections.Generic.IEqualityComparer`1"
        ) || owner == "System.Object"
            && matches!(e.name.as_str(), "Equals" | "GetHashCode" | "ToString");
        let actual = if e.signature.has_this && !direct && !string && forwarded {
            args.first()
                .and_then(|v| self.value_type(v).ok())
                .and_then(|t| self.base_type_name(&t).ok())
        } else {
            None
        };
        if owner == "System.Object" && matches!(actual.as_deref(), Some(DATE_INFO | NUMBER_INFO)) {
            // These format-info classes inherit Object's identity operations.
            return None;
        }
        if !direct
            && !string
            && !actual
                .as_deref()
                .is_some_and(|n| matches!(n, CULTURE | COMPARE | SORT_KEY | ORDINAL | CULTURAL | DATE_INFO | NUMBER_INFO))
        {
            return None;
        }
        let mark = self.transient_roots.len();
        self.transient_roots.extend_from_slice(args);
        let result = (|| {
            let (p, r) = self.global_shape(e, args)?;
            let p = p.iter().map(String::as_str).collect::<Vec<_>>();
            if e.signature.has_this && matches!(args.first(), Some(Value::Null)) {
                return Err(
                    managed("System.NullReferenceException", "globalization receiver").into(),
                );
            }
            if string {
                return self.global_string_call(e, args, &p, &r);
            }
            match if direct {
                owner.as_str()
            } else {
                actual.as_deref().unwrap()
            } {
                CULTURE => self.global_culture_call(e, args, &owner, &p, &r),
                DATE_INFO => self.global_date_call(e, args, &owner, &p, &r),
                NUMBER_INFO => self.global_number_call(e, args, &owner, &p, &r),
                COMPARE | SORT_KEY => self.global_compare_call(e, args, &owner, &p, &r),
                _ => self.global_comparer_call(e, args, &owner, &p, &r),
            }
        })();
        self.transient_roots.truncate(mark);
        Some(result)
    }
    fn global_compare_text(
        &mut self,
        name: &str,
        flags: i32,
        left: &Value,
        right: &Value,
    ) -> VmResult<i32> {
        options(flags, true, true)?;
        if matches!(left, Value::Null) || matches!(right, Value::Null) {
            return Ok((!matches!(left, Value::Null)).cmp(&!matches!(right, Value::Null)) as i32);
        }
        let left = self.string_value(left)?;
        let right = self.string_value(right)?;
        self.global_compare_units(name, flags, &left, &right)
    }
    fn global_compare_units(
        &mut self,
        name: &str,
        flags: i32,
        left: &[u16],
        right: &[u16],
    ) -> VmResult<i32> {
        self.global_work(left.len().saturating_add(right.len()))?;
        Ok(if flags == ORDINAL_OPTION {
            left.cmp(right) as i32
        } else if flags == IGNORE_ORDINAL_OPTION {
            icu::compare_ordinal_ignore_case(left, right)?
        } else {
            icu::compare(name, flags, left, right)?
        })
    }
    pub(crate) fn globalization_compare_current_strings(
        &mut self,
        left: &Value,
        right: &Value,
    ) -> VmResult<i32> {
        let mark = self.transient_roots.len();
        self.transient_roots.extend([left.clone(), right.clone()]);
        let result = (|| {
            let name = self.globalization_current_name(false)?;
            self.global_compare_text(&name, 0, left, right)
        })();
        self.transient_roots.truncate(mark);
        result
    }
    pub(crate) fn globalization_compare_uri_units(
        &mut self, comparison: i32, left: &[u16], right: &[u16],
    ) -> VmResult<i32> {
        if comparison == 5 {
            self.global_work(left.len().saturating_add(right.len()))?;
            return Ok(icu::compare_ordinal_ignore_case_difference(left, right)?);
        }
        if comparison == 4 {
            self.global_work(left.len().saturating_add(right.len()))?;
            for (a, b) in left.iter().zip(right) {
                if a != b { return Ok(i32::from(*a) - i32::from(*b)); }
            }
            return i32::try_from(left.len() as i64 - right.len() as i64)
                .map_err(|_| Error::ResourceLimit("URI comparison length difference overflow".into()).into());
        }
        let (name, flags) = match comparison {
            0 | 1 => (self.globalization_current_name(false)?, comparison),
            2 | 3 => (String::new(), comparison - 2),
            _ => return Err(self.completion_parameter_error("System.ArgumentException", "comparisonType")),
        };
        self.global_compare_units(&name, flags, left, right)
    }
    pub(crate) fn globalization_uri_case_key(&mut self, units:&[u16])->VmResult<Vec<u16>> {
        self.global_work(units.len())?;
        Ok(icu::change_case(units,true,"",true)?)
    }
    pub(crate) fn globalization_compare_named_strings(
        &mut self,
        name: &str,
        left: &Value,
        right: &Value,
    ) -> VmResult<i32> {
        self.global_compare_text(name, 0, left, right)
    }
    pub(crate) fn globalization_compare_named_ignore_case_strings(
        &mut self,
        name: &str,
        left: &Value,
        right: &Value,
    ) -> VmResult<i32> {
        self.global_compare_text(name, 1, left, right)
    }
    pub(crate) fn globalization_hash_named_ignore_case_string(
        &mut self,
        name: &str,
        value: &Value,
    ) -> VmResult<i32> {
        self.global_string_hash(name, 1, value)
    }
    pub(crate) fn globalization_ordinal_ignore_case_units(
        &mut self,
        left: &[u16],
        right: &[u16],
    ) -> VmResult<bool> {
        Ok(self.global_compare_units("", IGNORE_ORDINAL_OPTION, left, right)? == 0)
    }
    /// TimeZoneInfo identifiers share StringComparer.OrdinalIgnoreCase's
    /// Unicode casing and hash contract, including unpaired UTF-16 units.
    pub(crate) fn globalization_hash_ordinal_ignore_case_string(
        &mut self,
        value: &Value,
    ) -> VmResult<i32> {
        self.global_string_hash("", IGNORE_ORDINAL_OPTION, value)
    }
}
