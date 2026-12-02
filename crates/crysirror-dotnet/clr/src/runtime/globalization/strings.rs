use super::*;

impl Runtime {
    fn global_comparison_kind(&self, kind: i32) -> Result<(String, i32)> {
        Ok(match kind {
            0 | 1 => (self.globalization_current_name(false)?, kind),
            2 | 3 => (String::new(), kind - 2),
            4 => (String::new(), ORDINAL_OPTION),
            5 => (String::new(), IGNORE_ORDINAL_OPTION),
            _ => return Err(argument("comparisonType")),
        })
    }
    pub(super) fn global_string_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        p: &[&str],
        r: &str,
    ) -> VmResult<Option<Value>> {
        if !e.owner.generic_args.is_empty() {
            return Err(unsupported(e));
        }
        if e.name == "Compare" && !e.signature.has_this && r == "System.Int32" {
            let (name, flags) = if p == ["System.String", "System.String"] {
                (self.globalization_current_name(false)?, 0)
            } else if p == ["System.String", "System.String", "System.Boolean"] {
                (
                    self.globalization_current_name(false)?,
                    i32::from(args[2].as_i32()? != 0),
                )
            } else if p == ["System.String", "System.String", "System.StringComparison"] {
                self.global_comparison_kind(args[2].as_i32()?)?
            } else if p == ["System.String", "System.String", "System.Boolean", CULTURE] {
                let name = if matches!(args[3], Value::Null) {
                    self.globalization_current_name(false)?
                } else {
                    self.global_culture_argument(&args[3])?
                };
                (name, i32::from(args[2].as_i32()? != 0))
            } else if p
                == [
                    "System.String",
                    "System.String",
                    CULTURE,
                    "System.Globalization.CompareOptions",
                ]
            {
                let name = if matches!(args[2], Value::Null) {
                    self.globalization_current_name(false)?
                } else {
                    self.global_culture_argument(&args[2])?
                };
                (name, args[3].as_i32()?)
            } else {
                return Err(unsupported(e));
            };
            return Ok(Some(Value::I32(
                self.global_compare_text(&name, flags, &args[0], &args[1])?,
            )));
        }
        if e.name == "CompareTo"
            && e.signature.has_this
            && (p == ["System.String"] || p == ["System.Object"])
            && r == "System.Int32"
        {
            if !matches!(args[1], Value::Null) && !self.global_type(&args[1], "System.String")? {
                return Err(argument("object must be a string").into());
            }
            return Ok(Some(Value::I32(
                self.globalization_compare_current_strings(&args[0], &args[1])?,
            )));
        }
        if e.name == "Equals"
            && r == "System.Boolean"
            && ((!e.signature.has_this
                && p == ["System.String", "System.String", "System.StringComparison"])
                || (e.signature.has_this && p == ["System.String", "System.StringComparison"]))
        {
            let (name, flags) = self.global_comparison_kind(args[2].as_i32()?)?;
            return Ok(Some(Value::I32(i32::from(
                self.global_compare_text(&name, flags, &args[0], &args[1])? == 0,
            ))));
        }
        if e.signature.has_this
            && r == "System.String"
            && matches!(
                e.name.as_str(),
                "ToUpper" | "ToLower" | "ToUpperInvariant" | "ToLowerInvariant"
            )
        {
            let invariant = e.name.ends_with("Invariant");
            if !(p.is_empty() || !invariant && p == [CULTURE]) {
                return Err(unsupported(e));
            }
            let name = if invariant {
                String::new()
            } else if p.is_empty() {
                self.globalization_current_name(false)?
            } else if matches!(args[1], Value::Null) {
                self.globalization_current_name(false)?
            } else {
                self.global_culture_argument(&args[1])?
            };
            let text = self.string_value(&args[0])?;
            self.global_work(text.len())?;
            let transformed = icu::change_case(&text, e.name.starts_with("ToUpper"), &name, false)?;
            return Ok(Some(Value::Object(self.string_utf16(transformed)?)));
        }
        Err(unsupported(e))
    }
}
