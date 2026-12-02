use super::*;

impl Runtime {
    fn global_key_bytes(&self, value: &Value) -> Result<Vec<u8>> {
        self.array_elements(&self.global_get(value, KEY_DATA)?)?
            .into_iter()
            .map(|v| Ok(v.as_i32()? as u8))
            .collect()
    }
    pub(super) fn global_compare_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        owner: &str,
        p: &[&str],
        r: &str,
    ) -> VmResult<Option<Value>> {
        if !e.owner.generic_args.is_empty()
            || !matches!(owner, COMPARE | SORT_KEY | "System.Object")
        {
            return Err(unsupported(e));
        }
        if !e.signature.has_this {
            if owner == COMPARE
                && e.name == "GetCompareInfo"
                && p == ["System.String"]
                && r == COMPARE
            {
                if matches!(args[0], Value::Null) {
                    return Err(null("name").into());
                }
                let name = canonical_culture(&self.get_string(args[0].as_object()?)?)?;
                return Ok(Some(self.global_compare_info(&name)?));
            }
            if owner == SORT_KEY
                && e.name == "Compare"
                && p == [SORT_KEY, SORT_KEY]
                && r == "System.Int32"
            {
                for (v, n) in args.iter().zip(["sortkey1", "sortkey2"]) {
                    if matches!(v, Value::Null) {
                        return Err(null(n).into());
                    }
                }
                let a = self.global_key_bytes(&args[0])?;
                let b = self.global_key_bytes(&args[1])?;
                self.global_work(a.len() + b.len())?;
                return Ok(Some(Value::I32(a.cmp(&b) as i32)));
            }
            return Err(unsupported(e));
        }
        if owner == "System.Object"
            && !matches!(e.name.as_str(), "Equals" | "GetHashCode" | "ToString")
        {
            return Err(unsupported(e));
        }
        if self.global_type(&args[0], SORT_KEY)? {
            let value = match e.name.as_str() {
                "get_OriginalString" if p.is_empty() && r == "System.String" => {
                    self.global_get(&args[0], ORIGINAL)?
                }
                "get_KeyData" if p.is_empty() && r == "System.Byte[]" => {
                    let elements = self.array_elements(&self.global_get(&args[0], KEY_DATA)?)?;
                    Value::Object(self.make_array(TypeHandle::builtin(5), elements)?)
                }
                "Equals" if p == ["System.Object"] && r == "System.Boolean" => {
                    Value::I32(i32::from(
                        self.global_type(&args[1], SORT_KEY)?
                            && self.global_key_bytes(&args[0])?
                                == self.global_key_bytes(&args[1])?,
                    ))
                }
                "GetHashCode" if p.is_empty() && r == "System.Int32" => {
                    Value::I32(hash_bytes(self.global_key_bytes(&args[0])?))
                }
                _ => return Err(unsupported(e)),
            };
            return Ok(Some(value));
        }
        if !self.global_type(&args[0], COMPARE)? {
            return Err(unsupported(e));
        }
        let name = self.global_name(&args[0])?;
        if e.name == "Compare" && owner == COMPARE && r == "System.Int32" {
            if p == ["System.String", "System.String"]
                || p == [
                    "System.String",
                    "System.String",
                    "System.Globalization.CompareOptions",
                ]
            {
                let flags = if p.len() == 3 { args[3].as_i32()? } else { 0 };
                return Ok(Some(Value::I32(
                    self.global_compare_text(&name, flags, &args[1], &args[2])?,
                )));
            }
            let long = p
                == [
                    "System.String",
                    "System.Int32",
                    "System.Int32",
                    "System.String",
                    "System.Int32",
                    "System.Int32",
                ]
                || p == [
                    "System.String",
                    "System.Int32",
                    "System.Int32",
                    "System.String",
                    "System.Int32",
                    "System.Int32",
                    "System.Globalization.CompareOptions",
                ];
            let short = p
                == [
                    "System.String",
                    "System.Int32",
                    "System.String",
                    "System.Int32",
                ]
                || p == [
                    "System.String",
                    "System.Int32",
                    "System.String",
                    "System.Int32",
                    "System.Globalization.CompareOptions",
                ];
            if long || short {
                let (a, b) = (&args[1], &args[if long { 4 } else { 3 }]);
                let left = if matches!(a, Value::Null) {
                    vec![]
                } else {
                    self.string_value(a)?
                };
                let right = if matches!(b, Value::Null) {
                    vec![]
                } else {
                    self.string_value(b)?
                };
                let (offset1, offset2) =
                    (args[2].as_i32()?, args[if long { 5 } else { 4 }].as_i32()?);
                let length1 = if long {
                    args[3].as_i32()?
                } else if matches!(a, Value::Null) {
                    0
                } else {
                    (left.len() as i32).wrapping_sub(offset1)
                };
                let length2 = if long {
                    args[6].as_i32()?
                } else if matches!(b, Value::Null) {
                    0
                } else {
                    (right.len() as i32).wrapping_sub(offset2)
                };
                for (n, label) in [
                    (length1, "length1"),
                    (length2, "length2"),
                    (offset1, "offset1"),
                    (offset2, "offset2"),
                ] {
                    if n < 0 {
                        return Err(managed("System.ArgumentOutOfRangeException", label).into());
                    }
                }
                if offset1 as usize > left.len() || length1 as usize > left.len() - offset1 as usize
                {
                    return Err(managed("System.ArgumentOutOfRangeException", "string1").into());
                }
                if offset2 as usize > right.len()
                    || length2 as usize > right.len() - offset2 as usize
                {
                    return Err(managed("System.ArgumentOutOfRangeException", "string2").into());
                }
                let flags = if p.len() == if long { 7 } else { 5 } {
                    args.last().unwrap().as_i32()?
                } else {
                    0
                };
                options(flags, true, true)?;
                let compared = if matches!(a, Value::Null) || matches!(b, Value::Null) {
                    (!matches!(a, Value::Null)).cmp(&!matches!(b, Value::Null)) as i32
                } else {
                    self.global_compare_units(
                        &name,
                        flags,
                        &left[offset1 as usize..(offset1 + length1) as usize],
                        &right[offset2 as usize..(offset2 + length2) as usize],
                    )?
                };
                return Ok(Some(Value::I32(compared)));
            }
            return Err(unsupported(e));
        }
        let value = match e.name.as_str() {
            "get_Name" if p.is_empty() && r == "System.String" => {
                Value::Object(self.string(&name)?)
            }
            "get_LCID" if p.is_empty() && r == "System.Int32" => Value::I32(icu::lcid(&name)?),
            "ToString" if p.is_empty() && r == "System.String" => {
                Value::Object(self.string(&format!("CompareInfo - {name}"))?)
            }
            "Equals" if p == ["System.Object"] && r == "System.Boolean" => Value::I32(i32::from(
                self.global_type(&args[1], COMPARE)? && self.global_name(&args[1])? == name,
            )),
            "GetHashCode" if p.is_empty() && r == "System.Int32" => {
                Value::I32(hash_bytes(name.bytes()))
            }
            "GetHashCode"
                if owner == COMPARE
                    && p == ["System.String", "System.Globalization.CompareOptions"]
                    && r == "System.Int32" =>
            {
                if matches!(args[1], Value::Null) {
                    return Err(null("source").into());
                }
                let flags = args[2].as_i32()?;
                options(flags, true, true)?;
                Value::I32(self.global_string_hash(&name, flags, &args[1])?)
            }
            "GetSortKey"
                if owner == COMPARE
                    && (p == ["System.String"]
                        || p == ["System.String", "System.Globalization.CompareOptions"])
                    && r == SORT_KEY =>
            {
                if matches!(args[1], Value::Null) {
                    return Err(null("source").into());
                }
                let flags = if p.len() == 2 { args[2].as_i32()? } else { 0 };
                options(flags, false, true)?;
                let text = self.string_value(&args[1])?;
                self.global_work(text.len())?;
                let bytes = icu::sort_key(&name, flags, &text)?
                    .into_iter()
                    .map(|b| Value::I32(i32::from(b)))
                    .collect();
                let array = Value::Object(self.make_array(TypeHandle::builtin(5), bytes)?);
                let culture = Value::Object(self.string(&name)?);
                self.global_instance(
                    SORT_KEY,
                    &[
                        (NAME, culture),
                        (OPTIONS, Value::I32(flags)),
                        (ORIGINAL, args[1].clone()),
                        (KEY_DATA, array),
                    ],
                )?
            }
            _ => return Err(unsupported(e)),
        };
        Ok(Some(value))
    }
}
