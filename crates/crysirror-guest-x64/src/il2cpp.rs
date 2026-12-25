// SPDX-License-Identifier: MPL-2.0
//! The IL2CPP embedding interface a loaded GameAssembly.dll exports.
use crate::machine::{Import, Machine, Res, bad};

/// How a managed call ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Returned(u64),
    Threw { class: String, message: String },
}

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
        let text = m.alloc(2048)?;
        export(m, "il2cpp_format_exception", &[exception, text, 2048])?;
        let message = m.cstr(text)?;
        m.dealloc(text);
        Ok(Outcome::Threw { class, message })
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
