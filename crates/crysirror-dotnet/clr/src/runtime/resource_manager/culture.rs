use super::*;

// Shared canonical identity; resource fallback retains its own parent walk.
pub(super) fn canonical(name: &str) -> Result<String> {
    super::super::globalization::canonical_culture(name)
}
pub(super) fn parent(name: &str) -> &str {
    match name {
        "zh-CN" | "zh-SG" => "zh-Hans",
        "zh-TW" | "zh-HK" | "zh-MO" => "zh-Hant",
        _ => name.rsplit_once('-').map(|(p, _)| p).unwrap_or(""),
    }
}
impl Runtime {
    pub(super) fn resource_culture_name(&mut self, value: &Value) -> Result<String> {
        if matches!(value, Value::Null) {
            return self.globalization_current_name(true);
        }
        if *value == self.resource_invariant_culture()? {
            return Ok(String::new());
        }
        let object = value.as_object()?;
        let ty = self.value_type(value)?;
        if self.base_type_name(&ty)? != CULTURE {
            return Err(Error::Unsupported(
                "custom CultureInfo implementations".into(),
            ));
        }
        canonical(&self.get_string(self.rm_get(object, CULTURE_NAME)?.as_object()?)?)
    }
    fn resource_culture_object(&mut self, name: &str) -> Result<Value> {
        if name.is_empty() {
            return self.resource_invariant_culture();
        }
        let ty = self.builtin_type(CULTURE);
        let key = field(&ty, CULTURE_CACHE);
        let mut entries = match self.statics.get(&key) {
            Some(value) => self.array_elements(value)?,
            None => vec![],
        };
        for value in &entries {
            if self.get_string(self.rm_get(value.as_object()?, CULTURE_NAME)?.as_object()?)? == name
            {
                return Ok(value.clone());
            }
        }
        let name = Value::Object(self.string(name)?);
        let value = self.rm_instance(CULTURE, &[(CULTURE_NAME, name)])?;
        entries.push(value.clone());
        let array = self.make_array(ty, entries)?;
        self.statics.insert(key, Value::Object(array));
        Ok(value)
    }
    pub(super) fn resource_culture_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        p: &[&str],
        result: &str,
    ) -> VmResult<Option<Value>> {
        if e.signature.has_this && matches!(args.first(), Some(Value::Null)) {
            return Err(managed("System.NullReferenceException", "CultureInfo receiver").into());
        }
        match e.name.as_str() {
            ".ctor"
                if e.signature.has_this
                    && (p == ["System.String"] || p == ["System.String", "System.Boolean"])
                    && result == "System.Void" =>
            {
                if matches!(args[1], Value::Null) {
                    return Err(null("name").into());
                }
                let name = canonical(&self.get_string(args[1].as_object()?)?)?;
                let value = Value::Object(self.string(&name)?);
                self.rm_set(args[0].as_object()?, CULTURE_NAME, value)?;
                Ok(None)
            }
            "GetCultureInfo"
                if !e.signature.has_this && p == ["System.String"] && result == CULTURE =>
            {
                if matches!(args[0], Value::Null) {
                    return Err(null("name").into());
                }
                let name = canonical(&self.get_string(args[0].as_object()?)?)?;
                Ok(Some(self.resource_culture_object(&name)?))
            }
            "get_Name" if e.signature.has_this && p.is_empty() && result == "System.String" => {
                let name = self.resource_culture_name(&args[0])?;
                Ok(Some(Value::Object(self.string(&name)?)))
            }
            "get_Parent" if e.signature.has_this && p.is_empty() && result == CULTURE => {
                let name = self.resource_culture_name(&args[0])?;
                Ok(Some(self.resource_culture_object(parent(&name))?))
            }
            _ => Err(unsupported(e)),
        }
    }
}
