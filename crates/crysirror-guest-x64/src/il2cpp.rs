// SPDX-License-Identifier: MPL-2.0
//! The IL2CPP embedding interface a loaded GameAssembly.dll exports.
use crate::machine::{Import, Machine, Res, bad};

/// How a managed call ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Returned(u64),
    Threw { class: String, message: String },
}

/// A strong reference to a guest object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handle(u64);

pub struct Il2Cpp {
    images: Vec<(String, u64)>,
}

impl Il2Cpp {
    /// Boots the runtime with the metadata below a guest `Name_Data` directory.
    pub fn start(m: &mut Machine, data: &str) -> Res<Self> {
        let dir = m.new_cstr(&format!("C:\\game\\{data}\\il2cpp_data"))?;
        export(m, "il2cpp_set_data_dir", &[dir])?;
        let name = m.new_cstr("IL2CPP Root Domain")?;
        export(m, "il2cpp_init", &[name])?;
        let domain = export(m, "il2cpp_domain_get", &[])?;
        let count = m.alloc(8)?;
        let list = export(m, "il2cpp_domain_get_assemblies", &[domain, count])?;
        let mut images = vec![];
        for i in 0..m.r64(count)? {
            let assembly = m.r64(list + 8 * i)?;
            let image = export(m, "il2cpp_assembly_get_image", &[assembly])?;
            let name = export(m, "il2cpp_image_get_name", &[image])?;
            images.push((m.cstr(name)?, image));
        }
        Ok(Self { images })
    }
    /// Answers an engine call such as `UnityEngine.Time::get_time`.
    pub fn provide(&self, m: &mut Machine, name: &str, f: Import) -> Res<()> {
        let stub = m.provide(name, f);
        let name = m.new_cstr(name)?;
        export(m, "il2cpp_add_internal_call", &[name, stub]).map(drop)
    }
    /// A method by assembly, type and name; `None` when stripped.
    pub fn method(
        &self,
        m: &mut Machine,
        assembly: &str,
        ns: &str,
        class: &str,
        name: &str,
        arity: u64,
    ) -> Res<Option<u64>> {
        let assembly = assembly.trim_end_matches(".dll");
        let Some(&(_, image)) = self
            .images
            .iter()
            .find(|(n, _)| n.trim_end_matches(".dll") == assembly)
        else {
            return Ok(None);
        };
        let (ns, class, name) = (m.new_cstr(ns)?, m.new_cstr(class)?, m.new_cstr(name)?);
        let class = export(m, "il2cpp_class_from_name", &[image, ns, class])?;
        if class == 0 {
            return Ok(None);
        }
        let method = export(
            m,
            "il2cpp_class_get_method_from_name",
            &[class, name, arity],
        )?;
        Ok((method != 0).then_some(method))
    }
    /// Invokes a method; `args` follow `il2cpp_runtime_invoke`.
    pub fn invoke(&self, m: &mut Machine, method: u64, this: u64, args: &[u64]) -> Res<Outcome> {
        let (list, thrown) = (m.alloc(8 * args.len() as u64 + 8)?, m.alloc(8)?);
        for (i, a) in args.iter().enumerate() {
            m.w64(list + 8 * i as u64, *a)?;
        }
        let value = export(m, "il2cpp_runtime_invoke", &[method, this, list, thrown])?;
        let exception = m.r64(thrown)?;
        m.dealloc(list);
        m.dealloc(thrown);
        if exception == 0 {
            return Ok(Outcome::Returned(value));
        }
        let class = export(m, "il2cpp_object_get_class", &[exception])?;
        let name = export(m, "il2cpp_class_get_name", &[class])?;
        let class = m.cstr(name)?;
        let message = self.exception_text(m, exception)?;
        Ok(Outcome::Threw { class, message })
    }
    /// A class by type name in whichever image defines it.
    pub fn class(&self, m: &mut Machine, ns: &str, name: &str) -> Res<Option<u64>> {
        let (ns, name) = (m.new_cstr(ns)?, m.new_cstr(name)?);
        let mut found = 0;
        for (_, image) in &self.images {
            found = export(m, "il2cpp_class_from_name", &[*image, ns, name])?;
            if found != 0 {
                break;
            }
        }
        m.dealloc(ns);
        m.dealloc(name);
        Ok((found != 0).then_some(found))
    }
    /// Whether a method is static, and the full name of its result type.
    pub fn shape(
        &self,
        m: &mut Machine,
        class: u64,
        name: &str,
        arity: u64,
    ) -> Res<Option<(bool, String)>> {
        let text = m.new_cstr(name)?;
        let method = export(
            m,
            "il2cpp_class_get_method_from_name",
            &[class, text, arity],
        )?;
        m.dealloc(text);
        if method == 0 {
            return Ok(None);
        }
        let flags = export(m, "il2cpp_method_get_flags", &[method, 0])?;
        let result = export(m, "il2cpp_method_get_return_type", &[method])?;
        let name = export(m, "il2cpp_type_get_name", &[result])?;
        let result = m.cstr(name)?;
        export(m, "il2cpp_free", &[name])?;
        Ok(Some((flags & 0x10 != 0, result)))
    }
    pub fn new_object(&self, m: &mut Machine, class: u64) -> Res<u64> {
        export(m, "il2cpp_object_new", &[class])
    }
    /// Nested classes with their simple names, in declaration order.
    pub fn nested(&self, m: &mut Machine, class: u64) -> Res<Vec<(String, u64)>> {
        let cursor = m.alloc(8)?;
        let mut out = vec![];
        loop {
            let nested = export(m, "il2cpp_class_get_nested_types", &[class, cursor])?;
            if nested == 0 {
                break;
            }
            let name = export(m, "il2cpp_class_get_name", &[nested])?;
            out.push((m.cstr(name)?, nested));
        }
        m.dealloc(cursor);
        Ok(out)
    }
    /// The `System.Type` object of a class; the runtime keeps it alive.
    pub fn type_object(&self, m: &mut Machine, class: u64) -> Res<u64> {
        let ty = export(m, "il2cpp_class_get_type", &[class])?;
        export(m, "il2cpp_type_get_object", &[ty])
    }
    pub fn class_of(&self, m: &mut Machine, object: u64) -> Res<u64> {
        export(m, "il2cpp_object_get_class", &[object])
    }
    /// A field's offset from the start of a boxed object.
    pub fn field_offset(&self, m: &mut Machine, class: u64, name: &str) -> Res<u64> {
        let text = m.new_cstr(name)?;
        let field = export(m, "il2cpp_class_get_field_from_name", &[class, text])?;
        m.dealloc(text);
        if field == 0 {
            return bad(format!("guest class has no field {name}"));
        }
        Ok(export(m, "il2cpp_field_get_offset", &[field])? & 0xffff_ffff)
    }
    /// A field's offset within a value type stored without its box.
    pub fn value_offset(&self, m: &mut Machine, class: u64, name: &str) -> Res<u64> {
        let header = export(m, "il2cpp_object_header_size", &[])? & 0xffff_ffff;
        match self.field_offset(m, class, name)?.checked_sub(header) {
            Some(offset) => Ok(offset),
            None => bad(format!("guest field {name} lies in the object header")),
        }
    }
    pub fn new_array(&self, m: &mut Machine, element: u64, length: u64) -> Res<u64> {
        export(m, "il2cpp_array_new", &[element, length])
    }
    /// Address of the first element, element count and element size.
    pub fn array(&self, m: &mut Machine, array: u64) -> Res<(u64, u64, u64)> {
        let class = self.class_of(m, array)?;
        let size = export(m, "il2cpp_array_element_size", &[class])? & 0xffff_ffff;
        let length = export(m, "il2cpp_array_length", &[array])? & 0xffff_ffff;
        let header = export(m, "il2cpp_array_object_header_size", &[])? & 0xffff_ffff;
        Ok((array + header, length, size))
    }
    /// Stores a reference inside `owner` so that the collector sees it.
    pub fn set_reference(&self, m: &mut Machine, owner: u64, slot: u64, value: u64) -> Res<()> {
        export(m, "il2cpp_gc_wbarrier_set_field", &[owner, slot, value]).map(drop)
    }
    /// Keeps an object the host remembers alive: the collector scans guest
    /// stacks, not host variables.
    pub fn retain(&self, m: &mut Machine, object: u64) -> Res<Handle> {
        // 32 bits wide until Unity 2023, a pointer since.
        Ok(Handle(export(m, "il2cpp_gchandle_new", &[object, 0])?))
    }
    pub fn target(&self, m: &mut Machine, handle: Handle) -> Res<u64> {
        export(m, "il2cpp_gchandle_get_target", &[handle.0])
    }
    pub fn release(&self, m: &mut Machine, handle: Handle) -> Res<()> {
        export(m, "il2cpp_gchandle_free", &[handle.0]).map(drop)
    }
    /// Invokes a delegate that takes no arguments.
    pub fn invoke_delegate(&self, m: &mut Machine, delegate: u64) -> Res<Outcome> {
        let class = self.class_of(m, delegate)?;
        let name = m.new_cstr("Invoke")?;
        let method = export(m, "il2cpp_class_get_method_from_name", &[class, name, 0])?;
        m.dealloc(name);
        if method == 0 {
            return bad("guest delegate without a parameterless Invoke");
        }
        self.invoke(m, method, delegate, &[])
    }
    /// The text of an exception, with its stack trace when it has one.
    pub fn exception_text(&self, m: &mut Machine, exception: u64) -> Res<String> {
        let text = m.alloc(4096)?;
        export(m, "il2cpp_format_exception", &[exception, text, 4096])?;
        let out = m.cstr(text)?;
        m.dealloc(text);
        Ok(out)
    }
    pub fn new_string(&self, m: &mut Machine, text: &str) -> Res<u64> {
        let units = m.new_wstr(text)?;
        let s = export(
            m,
            "il2cpp_string_new_utf16",
            &[units, text.encode_utf16().count() as u64],
        )?;
        m.dealloc(units);
        Ok(s)
    }
    pub fn string(&self, m: &mut Machine, s: u64) -> Res<String> {
        let length = export(m, "il2cpp_string_length", &[s])? as u32 as usize;
        let chars = export(m, "il2cpp_string_chars", &[s])?;
        let units: Vec<u16> = m
            .read(chars, 2 * length)?
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }
}

fn export(m: &mut Machine, name: &str, args: &[u64]) -> Res<u64> {
    match m.exports.get(name) {
        Some(&f) => m.call(f, args),
        None => bad(format!("the image does not export {name}")),
    }
}
