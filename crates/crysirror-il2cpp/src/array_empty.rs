// SPDX-License-Identifier: MPL-2.0
//! v27 Win64 reference-type sharing for Array.Empty<T>. Validate both
//! generated bodies and their open RGCTX operands before substituting T.
use crate::{
    RuntimeMetadata, UsageIdentity,
    burst_delegate::{check_generic_target, executable, generic_table, helper_target},
    code::{Architecture, Pointers, is_data, mapped_bytes, module_table},
    types::{RegisteredTypes, data},
};
use anyhow::{Context, Result, ensure};

fn word(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().unwrap())
}
fn int(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}

pub(crate) fn is_write_barrier(types: &RegisteredTypes<'_, '_>, target_va: u64) -> bool {
    barrier(types, target_va).is_ok()
}
fn barrier(types: &RegisteredTypes<'_, '_>, target: u64) -> Result<()> {
    ensure!(
        types.metadata.version() == 27 && types.arch == Architecture::Amd64,
        "unknown write-barrier ABI"
    );
    let pe = &types.pe;
    let target = u32::try_from(
        target
            .checked_sub(pe.image_base())
            .context("foreign write barrier")?,
    )?;
    // The exported function additionally writes the new reference before it
    // tailcalls the card marker. Only the generated mark-only thunk qualifies.
    let marker = helper_target(
        pe,
        pe.export_rva("il2cpp_gc_wbarrier_set_field")?,
        &[0x48, 0x8b, 0xca, 0x4c, 0x89, 0x02, 0xe9],
    )?;
    ensure!(
        helper_target(pe, target, &[0xe9])? == marker,
        "unexpected generated write barrier"
    );
    let body = executable(pe, helper_target(pe, marker, &[0xe9])?, 0x42)?;
    ensure!(
        body[..2] == [0x83, 0x3d]
            && body[6..16] == [0, 0x4c, 0x8b, 0xc1, 0x74, 0x35, 0x49, 0xc1, 0xe8, 0x0c]
            && body[0x17..]
                == [
                    0x41, 0x81, 0xe0, 0xff, 0xff, 0x1f, 0, 0x41, 0x8b, 0xc0, 0x48, 0xc1, 0xe8, 6,
                    0x41, 0x83, 0xe0, 0x3f, 0x48, 0x8d, 0x14, 0xc1, 0x0f, 0x0d, 0x0a, 0x48, 0x8b,
                    2, 0x48, 0x8b, 0xc8, 0x4c, 0x0f, 0xab, 0xc1, 0xf0, 0x48, 0x0f, 0xb1, 0x0a,
                    0x75, 0xef, 0xc3
                ],
        "unknown incremental GC card marking"
    );
    Ok(())
}

pub(crate) struct ContextTable<'a> {
    ranges: &'a [u8],
    entries: &'a [u8],
    stride: usize,
}
impl<'p> ContextTable<'p> {
    pub(crate) fn v29_entry(&self,types:&RegisteredTypes,token:u32,index:usize)->Result<(u32,u32)> {
        ensure!(self.stride==16,"expected v29 RGCTX entries");
        let mut matches=self.ranges.chunks_exact(12).filter(|r|int(r)==token);
        let range=matches.next().context("missing v29 generic context range")?;
        let (from,count)=(int(&range[4..]) as usize,int(&range[8..]) as usize);
        ensure!(matches.next().is_none() && index<count && from+count<=self.entries.len()/16,
            "invalid v29 generic context entry");
        let entry=&self.entries[(from+index)*16..(from+index+1)*16];
        let rva=u32::try_from(word(&entry[8..]).checked_sub(types.pe.image_base()).context("foreign v29 generic operand")?)?;
        ensure!(rva%4==0 && types.pe.sections().iter().any(|s|is_data(s)&&crate::code::within_section(s,rva,4)),
            "invalid v29 generic operand pointer");
        Ok((u32::try_from(word(entry))?,int(types.pe.rva_slice(rva,4)?)))
    }

    pub(crate) fn for_image(
        types: &RegisteredTypes<'_, 'p>,
        module: Pointers<'p>,
        image: &str,
    ) -> Result<Self> {
        let pe = &types.pe;
        let mut found = None;
        for section in pe.sections().iter().filter(|s| is_data(s)) {
            let bytes = pe.rva_slice(section.rva, mapped_bytes(section))?;
            for h in bytes.windows(96).step_by(8) {
                if word(&h[8..]) != module.len() as u64 {
                    continue;
                }
                if !data(pe, types.arch, word(&h[16..]), module.bytes.len())
                    .is_ok_and(|v| v.as_ptr() == module.bytes.as_ptr())
                {
                    continue;
                }
                if !pe.va_slice(word(h), image.len() + 1).is_ok_and(|name| {
                    name.last() == Some(&0) && &name[..image.len()] == image.as_bytes()
                }) {
                    continue;
                }
                let count = usize::try_from(word(&h[64..]))?;
                let n = usize::try_from(word(&h[80..]))?;
                ensure!(
                    (1..=1_000_000).contains(&count) && (1..=4_000_000).contains(&n),
                    "unbounded module RGCTX"
                );
                let stride = if types.metadata.version() == 29 {
                    16
                } else {
                    8
                };
                let rg = Self {
                    stride,
                    ranges: data(pe, types.arch, word(&h[72..]), 12 * count)?,
                    entries: data(pe, types.arch, word(&h[88..]), stride * n)?,
                };
                ensure!(found.replace(rg).is_none(), "ambiguous module RGCTX");
            }
        }
        found.context("missing module RGCTX registration")
    }
    pub(crate) fn entries<const N: usize>(&self, token: u32) -> Result<[(u32, u32); N]> {
        ensure!(self.stride == 8, "expected inline v27 RGCTX entries");
        let mut ranges = self.ranges.chunks_exact(12).filter(|r| int(r) == token);
        let row = ranges.next().context("missing generic context extent")?;
        ensure!(
            ranges.next().is_none() && int(&row[8..]) as usize == N,
            "invalid generic context extent"
        );
        let first = int(&row[4..]) as usize;
        let entries = self
            .entries
            .get(first * 8..(first + N) * 8)
            .context("generic context entries out of range")?;
        let mut out = [(0, 0); N];
        for (dst, e) in out.iter_mut().zip(entries.chunks_exact(8)) {
            *dst = (int(e), int(&e[4..]));
        }
        Ok(out)
    }
    pub(crate) fn first_v29_class(&self, types: &RegisteredTypes, token: u32) -> Result<u32> {
        ensure!(self.stride == 16, "expected v29 RGCTX pointer entries");
        let mut matches = self.ranges.chunks_exact(12).filter(|r| int(r) == token);
        let range = matches.next().context("missing RGCTX extent")?;
        let (start, count) = (int(&range[4..]) as usize, int(&range[8..]) as usize);
        ensure!(
            matches.next().is_none() && count > 0 && start + count <= self.entries.len() / 16,
            "invalid RGCTX range"
        );
        let entry = &self.entries[start * 16..][..16];
        ensure!(word(entry) == 2, "expected RGCTX class");
        let address = word(&entry[8..]);
        let rva = u32::try_from(
            address
                .checked_sub(types.pe.image_base())
                .context("foreign RGCTX operand")?,
        )?;
        ensure!(
            rva % 4 == 0
                && types
                    .pe
                    .sections()
                    .iter()
                    .any(|s| is_data(s) && crate::code::within_section(s, rva, 4)),
            "invalid RGCTX TypeIndex pointer"
        );
        Ok(int(types.pe.rva_slice(rva, 4)?))
    }
    fn v29_classes<const N:usize>(&self,types:&RegisteredTypes, token:u32) -> Result<[u32;N]> {
        ensure!(self.stride==16,"expected v29 RGCTX entries");
        let mut matches=self.ranges.chunks_exact(12).filter(|r|int(r)==token);
        let range=matches.next().context("missing v29 generic context range")?;
        let (from,count)=(int(&range[4..]) as usize,int(&range[8..]) as usize);
        ensure!(matches.next().is_none() && count==N,"wrong v29 generic context extent");
        let entries=self.entries.get(from*16..(from+count)*16).context("v29 generic entries bounds")?;
        let mut out=[0;N];
        for (ty,e) in out.iter_mut().zip(entries.chunks_exact(16)) {
            ensure!(word(e)==2,"expected v29 generic class entry");
            let rva=u32::try_from(word(&e[8..]).checked_sub(types.pe.image_base()).context("foreign v29 generic operand")?)?;
            ensure!(rva%4==0 && types.pe.sections().iter().any(|s|is_data(s)&&crate::code::within_section(s,rva,4)),
                "invalid v29 generic TypeIndex pointer");
            *ty=int(types.pe.rva_slice(rva,4)?);
        }
        Ok(out)
    }
    pub(crate) fn verified_v29_class_prefix<const N: usize>(
        &self, types: &RegisteredTypes, token: u32, total: usize,
    ) -> Result<[u32; N]> {
        ensure!(self.stride == 16 && (1..=total).contains(&N), "wrong v29 context prefix");
        let mut matches = self.ranges.chunks_exact(12).filter(|r| int(r) == token);
        let r = matches.next().context("missing v29 context token")?;
        let (first, len) = (int(&r[4..]) as usize, int(&r[8..]) as usize);
        ensure!(matches.next().is_none() && len == total, "wrong v29 context extent");
        self.entries.get(first * 16..(first + total) * 16).context("v29 context out of range")?;
        let mut values = [0; N];
        for (i, out) in values.iter_mut().enumerate() {
            let e = &self.entries[(first + i) * 16..][..16];
            ensure!(word(e) == 2, "v29 leading operand is not a class");
            let rva = u32::try_from(word(&e[8..]).checked_sub(types.pe.image_base())
                .context("foreign v29 class operand")?)?;
            ensure!(rva % 4 == 0 && types.pe.sections().iter()
                .any(|s| is_data(s) && crate::code::within_section(s, rva, 4)),
                "invalid v29 class operand pointer");
            *out = int(types.pe.rva_slice(rva, 4)?);
        }
        Ok(values)
    }

    fn classes<const N: usize>(&self, token: u32) -> Result<[u32; N]> {
        let entries = self.entries::<N>(token)?;
        ensure!(
            entries.iter().all(|(kind, _)| *kind == 2),
            "generic context expected a class"
        );
        Ok(entries.map(|(_, id)| id))
    }
}

fn type_data(types: &RegisteredTypes, va: u64) -> Result<(u32, u64)> {
    types.registered_index(3, va)?;
    let d = data(&types.pe, types.arch, va, 16)?;
    Ok((int(&d[8..]) >> 16, word(d)))
}
fn type_va(types: &RegisteredTypes, i: u32) -> Result<u64> {
    types
        .table
        .get(i as usize)
        .context("invalid generic context type index")
}
// Validate EmptyArray<!!0>/EmptyArray<!0> against registered open types, and
// the corresponding vector operands against the very same VAR/MVAR identity.
pub(crate) fn open_argument(
    types: &RegisteredTypes,
    idx: u32,
    owner: Option<u32>,
    parameter: (u32, u32),
) -> Result<()> {
    let (tag, value) = type_data(types, type_va(types, idx)?)?;
    let arg = if let Some(owner) = owner {
        ensure!(tag == 0x15, "expected EmptyArray generic instance");
        types.registered_index(0, value)?;
        let gc = data(&types.pe, types.arch, value, 32)?;
        let open = types.registered_index(3, word(gc))?;
        ensure!(
            types.class_definition(open)? == owner && word(&gc[16..]) == 0,
            "different generic class definition"
        );
        let gi = word(&gc[8..]);
        types.registered_index(1, gi)?;
        let inst = data(&types.pe, types.arch, gi, 16)?;
        ensure!(word(inst) == 1, "wrong EmptyArray generic arity");
        word(data(&types.pe, types.arch, word(&inst[8..]), 8)?)
    } else {
        ensure!(tag == 0x1d, "expected generic vector");
        value
    };
    ensure!(
        type_data(types, arg)? == (parameter.0, u64::from(parameter.1)),
        "wrong generic variable"
    );
    Ok(())
}

/// Resolve a v27 RGCTX method whose single open argument belongs to the
/// enclosing type (VAR) or method (MVAR).
pub(crate) fn context_method<'m>(
    types: &RegisteredTypes<'m, '_>,
    entry: (u32, u32),
    variable: (u32, u32),
    method_arguments: bool,
) -> Result<crate::runtime_metadata::RuntimeMethod<'m>> {
    use crate::types::data;
    let word = |row: &[u8]| u64::from_le_bytes(row[..8].try_into().unwrap());
    let int = |row: &[u8]| u32::from_le_bytes(row[..4].try_into().unwrap());
    let (n, base) = types.registration_pair(4)?;
    ensure!(
        entry.0 == 3 && u64::from(entry.1) < n,
        "invalid generic context method"
    );
    ensure!(n <= 0x00ff_ffff, "unbounded MethodSpec table");
    let rows = data(&types.pe, types.arch, base, n as usize * 12)?;
    let start = entry.1 as usize * 12;
    let row = &rows[start..start + 12];
    let m = types.method_definition(int(row))?;
    let (open, unused) = if method_arguments {
        (int(&row[8..]), int(&row[4..]))
    } else {
        (int(&row[4..]), int(&row[8..]))
    };
    let (n, va) = types.registration_pair(1)?;
    ensure!(
        unused == u32::MAX && u64::from(open) < n,
        "incorrect generic method argument ownership"
    );
    let list = crate::types::table(&types.pe, types.arch, n, va)?;
    let inst = data(&types.pe, types.arch, list.get(open as usize).unwrap(), 16)?;
    ensure!(word(inst) == 1, "unexpected generic argument count");
    let args = data(&types.pe, types.arch, word(&inst[8..]), 8)?;
    let va = word(args);
    types.registered_index(3, va)?;
    let g = data(&types.pe, types.arch, va, 16)?;
    ensure!(
        word(g) == u64::from(variable.1) && int(&g[8..]) == variable.0 << 16,
        "incorrect open generic context parameter"
    );
    Ok(m)
}

pub(crate) fn shared_reference_method(
    types: &RegisteredTypes,
    table: &[[u8; 8]],
    method_def: u32,
    arg: u32,
) -> Result<u32> {
    shared_reference_class_method(types,table,method_def,&[arg])
}

/// Find either the registered concrete instantiation or the all-reference
/// canonical body. Callers must separately verify original body semantics.
pub(crate) fn shared_reference_class_method(
    types:&RegisteredTypes,
    table:&[[u8;8]],
    method_def:u32,
    args:&[u32],
)->Result<u32>{
    ensure!(!args.is_empty() && args.len()<=8
        && types.method_definition(method_def)?.class_arity==args.len(),
        "generic class method argument count");
    let (count, va) = types.registration_pair(4)?;
    let (n, ptr) = types.registration_pair(2)?;
    let (ninst, inst) = types.registration_pair(1)?;
    ensure!(
        count <= 0xff_ffff && n <= 0xff_ffff,
        "generic method registration count"
    );
    let specs = data(&types.pe, types.arch, va, count as usize * 12)?;
    let funcs = data(&types.pe, types.arch, ptr, n as usize * 16)?;
    let insts = crate::types::table(&types.pe, types.arch, ninst, inst)?;
    let (_, object) = types
        .metadata
        .by_value_type_index("mscorlib.dll", "System", "Object")?;
    let object = type_va(types, object)?;
    let concrete = args.iter().map(|&a|type_va(types,a)).collect::<Result<Vec<_>>>()?;
    let mut exact = None;
    let mut shared = None;
    for f in funcs.chunks_exact(16) {
        let j = int(f) as usize * 12;
        let spec = specs
            .get(j..j + 12)
            .context("invalid generic MethodSpec index")?;
        if int(spec) != method_def || int(&spec[8..]) != u32::MAX {
            continue;
        }
        let gi = insts
            .get(int(&spec[4..]) as usize)
            .context("invalid closed class instantiation")?;
        let g = data(&types.pe, types.arch, gi, 16)?;
        ensure!(word(g) as usize == args.len(), "invalid closed method class arity");
        let ty=data(&types.pe,types.arch,word(&g[8..]),8*args.len())?;
        let entry = if ty.chunks_exact(8).map(word).eq(concrete.iter().copied()) {
            &mut exact
        } else if ty.chunks_exact(8).all(|t|word(t)==object) {
            &mut shared
        } else {
            continue;
        };
        let code = word(
            table
                .get(int(&f[4..]) as usize)
                .context("invalid shared method index")?,
        );
        ensure!(
            entry.replace(code).is_none(),
            "ambiguous generic method registration"
        );
    }
    u32::try_from(
        exact
            .or(shared)
            .context("missing reference-shared method")?
            .checked_sub(types.pe.image_base())
            .context("foreign shared method")?,
    )
    .map_err(Into::into)
}

fn body(types: &RegisteredTypes, rva: u32, ctor: bool) -> Result<()> {
    let pe = &types.pe;
    rva.checked_add(0xa0)
        .context("EmptyArray function RVA overflow")?;
    let code = executable(pe, rva, if ctor { 0xa1 } else { 0x9c })?;
    let instructions = |at: usize, bytes: &[u8]| -> Result<()> {
        ensure!(
            code.get(at..at + bytes.len()) == Some(bytes),
            "unknown EmptyArray generated instruction +{at:#x}"
        );
        Ok(())
    };
    let mut init = None;
    for at in if ctor {
        [0x16, 0x31, 0x53, 0x6f]
    } else {
        [0x14, 0x35, 0x56, 0x76]
    } {
        instructions(
            at,
            &[0xf6, 0x83, 0x32, 1, 0, 0, 1, 0x75, 8, 0x48, 0x8b, 0xcb],
        )?;
        let target = helper_target(pe, rva + at as u32 + 12, &[0xe8])?;
        ensure!(
            init.replace(target).is_none_or(|i| i == target),
            "inconsistent generic class setup"
        );
    }
    let lazy = init.context("missing lazy IL2CPP class setup")?;
    let lazy_body = executable(pe, lazy, 0x33)?;
    ensure!(
        lazy_body[..9] == [0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0xd9]
            && lazy_body[14..35]
                == [
                    0xf6, 0x83, 0x33, 1, 0, 0, 0x40, 0x75, 6, 0x48, 0x83, 0xc4, 0x20, 0x5b, 0xc3,
                    0x8b, 0x8b, 0xd8, 0, 0, 0
                ]
            && lazy_body[0x32] == 0xcc,
        "unknown lazy generic class initialization or exception path"
    );
    let layout = helper_target(pe, lazy + 9, &[0xe8])?;
    ensure!(
        executable(pe, layout, 20)?[13..] == [0xf6, 0x81, 0x32, 1, 0, 0, 4],
        "unknown IL2CPP generic layout initializer"
    );
    if ctor {
        instructions(
            0,
            &[
                0x48, 0x89, 0x5c, 0x24, 8, 0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48, 0x83, 0xec,
                0x20,
            ],
        )?;
        instructions(0xf, &[0x48, 0x8b, 0x59, 0x18, 0x48, 0x8b, 0xf1])?;
        instructions(0x27, &[0x48, 0x8b, 0x83, 0xc0, 0, 0, 0, 0x48, 0x8b, 0x18])?;
        instructions(0x42, &[0x33, 0xd2, 0x48, 0x8b, 0xcb])?;
        let array = helper_target(pe, rva + 0x47, &[0xe8])?;
        ensure!(
            helper_target(pe, array, &[0x8b, 0xd2, 0xe9])?
                == helper_target(pe, pe.export_rva("il2cpp_array_new_specific")?, &[0xe9])?,
            "unexpected vector allocator"
        );
        instructions(0x4c, &[0x48, 0x8b, 0x5e, 0x18, 0x48, 0x8b, 0xf8])?;
        instructions(
            0x64,
            &[0x48, 0x8b, 0x8b, 0xc0, 0, 0, 0, 0x48, 0x8b, 0x59, 8],
        )?;
        instructions(
            0x80,
            &[
                0x48, 0x8b, 0x8b, 0xb8, 0, 0, 0, 0x48, 0x8b, 0xd7, 0x48, 0x89, 0x39, 0x48, 0x8b,
                0x5c, 0x24, 0x30, 0x48, 0x8b, 0x74, 0x24, 0x38, 0x48, 0x83, 0xc4, 0x20, 0x5f,
            ],
        )?;
        barrier(
            types,
            pe.image_base() + u64::from(helper_target(pe, rva + 0x9c, &[0xe9])?),
        )?;
    } else {
        instructions(
            0,
            &[0x48, 0x89, 0x5c, 0x24, 8, 0x57, 0x48, 0x83, 0xec, 0x20],
        )?;
        instructions(
            0xa,
            &[0x48, 0x8b, 0x41, 0x30, 0x48, 0x8b, 0xf9, 0x48, 0x8b, 0x18],
        )?;
        instructions(0x25, &[0xf6, 0x83, 0x33, 1, 0, 0, 4, 0x74, 0x41])?;
        for at in [0x2e, 0x4f, 0x6f] {
            instructions(at, &[0x48, 0x8b, 0x47, 0x30, 0x48, 0x8b, 0x18])?;
        }
        instructions(0x46, &[0x83, 0xbb, 0xe0, 0, 0, 0, 0, 0x75, 0x20])?;
        instructions(0x67, &[0x48, 0x8b, 0xcb])?;
        ensure!(
            helper_target(pe, rva + 0x6a, &[0xe8])?
                == pe.export_rva("il2cpp_runtime_class_init")?,
            "unexpected EmptyArray initializer"
        );
        instructions(
            0x87,
            &[
                0x48, 0x8b, 0x83, 0xb8, 0, 0, 0, 0x48, 0x8b, 0x5c, 0x24, 0x30, 0x48, 0x8b, 0, 0x48,
                0x83, 0xc4, 0x20, 0x5f, 0xc3,
            ],
        )?;
    }
    Ok(())
}

/// v29 loads the shared MethodInfo RGCTX at +0x38 and the closed
/// EmptyArray<T> class from slot 0. Both initialized layout branches
/// read the same static value, after the real class initializer guard.
fn v29_getter_body(types:&RegisteredTypes, rva:u32) -> Result<()> {
    let pe=&types.pe;
    let code=executable(pe,rva,0x67)?;
    ensure!(code[..0x1c] == [0x40,0x53,0x48,0x83,0xec,0x20,0x48,0x8b,0x41,0x38,0x48,0x8b,0xd9,
        0x48,0x8b,0x00,0xf6,0x80,0x32,1,0,0,1,0x75,8,0x48,0x8b,0xc8]
        && code[0x21..0x2d]==[0x83,0xb8,0xe0,0,0,0,0,0x75,8,0x48,0x8b,0xc8]
        && code[0x32..0x52]==[0x48,0x8b,0x43,0x38,0x48,0x8b,0x08,0xf6,0x81,0x32,1,0,0,1,0x74,0x10,
            0x48,0x8b,0x81,0xb8,0,0,0,0x48,0x8b,0x00,0x48,0x83,0xc4,0x20,0x5b,0xc3]
        && code[0x57..]==[0x48,0x8b,0x80,0xb8,0,0,0,0x48,0x8b,0x00,0x48,0x83,0xc4,0x20,0x5b,0xc3],
        "unsupported v29 shared EmptyArray getter");
    let layout=helper_target(pe,rva+0x1c,&[0xe8])?;
    ensure!(helper_target(pe,rva+0x52,&[0xe8])?==layout
        && pe.image_base()+u64::from(helper_target(pe,rva+0x2d,&[0xe8])?)==crate::class_init::helper_va(types)?,
        "unexpected v29 cache initialization helper");
    verify_v29_lazy_layout(types,layout)
}

fn verify_v29_lazy_layout(types:&RegisteredTypes,layout:u32) -> Result<()> {
    let b=executable(&types.pe,layout,0x36)?;
    ensure!(b[..9]==[0x40,0x53,0x48,0x83,0xec,0x20,0x48,0x8b,0xd9]
        && b[0xe..0x20]==[0x83,0xbb,0xd8,0,0,0,0,0x75,9,0x48,0x8b,0xc3,0x48,0x83,0xc4,0x20,0x5b,0xc3]
        && b[0x20..0x27]==[0x8b,0x8b,0xd8,0,0,0,0xe8]
        && b[0x2b..0x31]==[0x48,0x8b,0xc8,0x33,0xd2,0xe8] && b[0x35]==0xcc,
        "unverified v29 lazy kernel layout and error path");
    Ok(())
}

fn v29_cache_body(types:&RegisteredTypes,rva:u32) -> Result<()> {
    let pe=&types.pe;
    let b=executable(pe,rva,0x10c)?;
    ensure!(b[..0x11]==[0x48,0x89,0x5c,0x24,0x10,0x57,0x48,0x83,0xec,0x20,0x48,0x8b,0x41,0x20,0x48,0x8b,0xd9],
        "invalid v29 empty-cache constructor prologue");
    let mut layout=None;
    for at in [0x11,0x2c,0x4e,0x6a,0x89,0xa5] {
        ensure!(b[at..at+12]==[0xf6,0x80,0x32,1,0,0,1,0x75,8,0x48,0x8b,0xc8],
            "invalid v29 EmptyArray layout check");
        let helper=helper_target(pe,rva+at as u32+12,&[0xe8])?;
        ensure!(layout.replace(helper).is_none_or(|x|x==helper), "inconsistent EmptyArray layout setup");
    }
    verify_v29_lazy_layout(types,layout.context("missing v29 cache layout helper")?)?;
    ensure!(b[0x22..0x2c]==[0x48,0x8b,0x80,0xc0,0,0,0,0x48,0x8b,0]
        && b[0x3d..0x42]==[0x33,0xd2,0x48,0x8b,0xc8]
        && b[0x47..0x4e]==[0x48,0x8b,0xf8,0x48,0x8b,0x43,0x20]
        && b[0x5f..0x6a]==[0x48,0x8b,0x80,0xc0,0,0,0,0x48,0x8b,0x40,8]
        && b[0x7b..0x89]==[0x48,0x8b,0x80,0xb8,0,0,0,0x48,0x89,0x38,0x48,0x8b,0x43,0x20]
        && b[0x9a..0xa5]==[0x48,0x8b,0x80,0xc0,0,0,0,0x48,0x8b,0x40,8],
        "unverified v29 EmptyArray allocation/publication");
    let alloc=helper_target(pe,rva+0x42,&[0xe8])?;
    ensure!(helper_target(pe,pe.export_rva("il2cpp_array_new_specific")?,&[0xe9])?==alloc,
        "unregistered v29 EmptyArray allocator");
    // This static reference needs ordinary CLR rooting; the original marks
    // its card when the exported shared incremental-GC switch is enabled.
    let (flag,bitmap)=crate::vector_code::v29_card_state(types)?.context("missing v29 GC profile")?;
    ensure!(b[0xbc..0xc6]==[0,0x74,0x42,0x4c,0x8b,0x80,0xb8,0,0,0]
        && helper_target(pe,rva+0xb6,&[0x83,0x3d])?.checked_add(1)==Some(flag)
        && helper_target(pe,rva+0xc6,&[0x48,0x8d,0x0d])?==bitmap
        && b[0xcd..] == [0x49,0xc1,0xe8,0x0c,0x41,0x81,0xe0,0xff,0xff,0x1f,0,0x41,0x8b,0xc0,
            0x48,0xc1,0xe8,6,0x41,0x83,0xe0,0x3f,0x48,0x8d,0x14,0xc1,0x0f,0x0d,0x0a,
            0x66,0x0f,0x1f,0x44,0,0,0x48,0x8b,0x02,0x48,0x8b,0xc8,0x4c,0x0f,0xab,0xc1,
            0xf0,0x48,0x0f,0xb1,0x0a,0x75,0xef,0x48,0x8b,0x5c,0x24,0x38,
            0x48,0x83,0xc4,0x20,0x5f,0xc3],
        "unexpected v29 EmptyArray card update");
    Ok(())
}

pub(crate) fn element(
    types: &RegisteredTypes<'_, '_>,
    slot: u32,
    target_va: u64,
) -> Result<Option<u32>> {
    if !matches!(types.metadata.version(),27|29) || types.arch != Architecture::Amd64 {
        return Ok(None);
    }
    let UsageIdentity::Method {
        method_def,
        class_arguments,
        method_arguments,
    } = RuntimeMetadata::describe(types, slot)?
    else {
        return Ok(None);
    };
    let m = types.method_definition(method_def)?;
    if (m.image, m.namespace, m.class, m.name) != ("mscorlib.dll", "System", "Array", "Empty") {
        return Ok(None);
    }
    let [arg] = method_arguments[..] else {
        anyhow::bail!("invalid Array.Empty generic argument")
    };
    ensure!(
        class_arguments.is_empty()
            && m.flags & 0x10 != 0
            && m.parameters.is_empty()
            && m.method_arity == 1,
        "invalid Array.Empty signature"
    );
    let (tag, _) = type_data(types, type_va(types, arg)?)?;
    ensure!(
        matches!(tag, 0x12 | 0x0e | 0x1c | 0x1d)
            || (tag == 0x15
                && match types.class_identity(arg)? {
                    UsageIdentity::GenericClass { type_def, .. } =>
                        type_data(
                            types,
                            type_va(types, types.metadata.definition_byval(type_def)?)?
                        )?
                        .0 == 0x12,
                    _ => false,
                }),
        "Array.Empty element is not a closed reference type"
    );
    let module = module_table(&types.pe, types.arch, m.image)?;
    let generic = generic_table(&types.metadata, types, module)?;
    let target = u32::try_from(
        target_va
            .checked_sub(types.pe.image_base())
            .context("foreign Array.Empty body")?,
    )?;
    if types.metadata.version()==29 {
        v29_reference_empty_target(types,generic,slot,method_def,target)?;
    } else {
        check_generic_target(types,generic,slot,target)?;
    }
    let owner = types
        .metadata
        .named_type(m.image, "System", "EmptyArray`1")?;
    let rg = ContextTable::for_image(types, module, m.image)?;
    let methodvar = (
        0x1e,
        types.metadata.sole_generic_parameter(method_def, true)?,
    );
    let cache=if types.metadata.version()==29 {rg.v29_classes::<1>(types,m.token)?[0]} else {rg.classes::<1>(m.token)?[0]};
    open_argument(types, cache, Some(owner), methodvar)?;
    open_argument(types, m.return_type, None, methodvar)?;
    if types.metadata.version()==29 {v29_getter_body(types,target)?;} else {body(types,target,false)?;}
    verify_cache(types, owner, arg)?;
    Ok(Some(arg))
}

pub(crate) fn verify_cache(types:&RegisteredTypes, owner:u32, arg:u32) -> Result<()> {
    ensure!(matches!(types.metadata.version(),27|29) && types.arch==Architecture::Amd64 && owner==types.metadata.named_type("mscorlib","System","EmptyArray`1")?, "unrecognized closed array storage");
    let module=module_table(&types.pe,types.arch,"mscorlib.dll")?;
    let generic=generic_table(&types.metadata,types,module)?;
    let rg=ContextTable::for_image(types,module,"mscorlib.dll")?;
    let classvar=(0x13,types.metadata.sole_generic_parameter(owner,false)?);
    let token=types.metadata.runtime_class_token(owner)?;
    let [vector,cache] = if types.metadata.version()==29 {rg.v29_classes::<2>(types,token)?} else {rg.classes(token)?};
    open_argument(types, vector, None, classvar)?;
    open_argument(types, cache, Some(owner), classvar)?;
    let (_, _, _, mut fields) = types.metadata.layout_owner(owner)?;
    ensure!(fields.len() == 1, "unexpected EmptyArray field count");
    let (name, ty, _) = types.metadata.layout_field(fields.next().unwrap())?;
    ensure!(
        name == "Value"
            && types.field_offset(owner, 0)? == 0
            && int(&data(&types.pe, types.arch, type_va(types, ty)?, 16)?[8..]) & 0x30 == 0x30,
        "unexpected EmptyArray static field"
    );
    open_argument(types, ty, None, classvar)?;
    let ctor = types
        .metadata
        .class_initializer_index(owner)?
        .context("missing EmptyArray .cctor")?;

    let rva=shared_reference_method(types,generic,ctor,arg)?;
    if types.metadata.version()==29 {v29_cache_body(types,rva)?;} else {body(types,rva,true)?;}
    Ok(())
}

fn v29_reference_empty_target(
    types:&RegisteredTypes, table:&[[u8;8]], slot:u32, method_def:u32, target:u32,
) -> Result<()> {
    let pe=&types.pe;
    let encoded=word(pe.rva_slice(slot,8)?);
    ensure!(encoded>>29==6 && encoded&1==1,"empty array requires a registered MethodSpec");
    let slot_spec=(encoded>>1) as usize & 0x0fff_ffff;
    let (ns,sa)=types.registration_pair(4)?;
    let (nf,fa)=types.registration_pair(2)?;
    let (ni,ia)=types.registration_pair(1)?;
    ensure!(ns<=0xff_ffff && nf<=0xff_ffff && ni<=0xff_ffff,"generic sharing registration budget");
    let specs=data(pe,types.arch,sa,ns as usize*12)?;
    let funcs=data(pe,types.arch,fa,nf as usize*16)?;
    let insts=crate::types::table(pe,types.arch,ni,ia)?;
    let exact_spec=specs.get(slot_spec*12..slot_spec*12+12).context("empty-array MethodSpec bounds")?;
    ensure!(int(exact_spec)==method_def && int(&exact_spec[4..])==u32::MAX,"wrong generic method owner");
    let object=type_va(types,types.metadata.by_value_type_index("mscorlib","System","Object")?.1)?;
    let mut exact=None;
    let mut shared=None;
    for record in funcs.chunks_exact(16) {
        let i=int(record) as usize;
        let spec=specs.get(i*12..i*12+12).context("generic MethodSpec index")?;
        if int(spec)!=method_def || int(&spec[4..])!=u32::MAX { continue }
        let entry=if i==slot_spec { &mut exact } else {
            let gi=insts.get(int(&spec[8..]) as usize).context("generic method instantiation")?;
            let row=data(pe,types.arch,gi,16)?;
            if word(row)!=1 || word(data(pe,types.arch,word(&row[8..]),8)?)!=object {continue}
            &mut shared
        };
        let address=word(table.get(int(&record[4..]) as usize).context("function pointer index")?);
        ensure!(entry.replace(address).is_none(),"ambiguous empty array function registration");
    }
    ensure!(exact.or(shared)==Some(pe.image_base()+u64::from(target)),"Array.Empty reference-shared call target mismatch");
    executable(pe,target,1)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    #[test]
    #[ignore = "requires installed SAMABAKE_ROOT"]
    fn installed_v29_type_empty_array_preserves_original_rgctx_and_method() -> Result<()> {
        let root=PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let mut bytes=fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let image=fs::read(root.join("GameAssembly.dll"))?;
        let directory=crate::metadata::player_directory::read(&mut bytes,&image)?.context("v29 metadata directory")?;
        let meta=directory.metadata(&bytes)?;
        let types=RegisteredTypes::parse(&meta,&image)?;
        let slot=0x41bf5e8;
        let UsageIdentity::Method{method_def,class_arguments,method_arguments}=
            RuntimeMetadata::describe(&types,slot)? else {anyhow::bail!("System.Type array input is not a MethodInfo")};
        let method=types.method_definition(method_def)?;
        eprintln!("observed {} {}.{}::{} token={:#x}, classargs={class_arguments:?}, methodargs={method_arguments:?}",method.image,method.namespace,method.class,method.name,method.token);
        assert_eq!((method.image,method.namespace,method.class,method.name),("mscorlib.dll","System","Array","Empty"));
        let [arg]=method_arguments[..] else {anyhow::bail!("expected one reference element")};
        assert!(class_arguments.is_empty());
        assert_eq!(types.class_definition(arg)?,meta.named_type(method.image,"System","Type")?);
        let module=module_table(&types.pe,types.arch,method.image)?;
        let table=generic_table(&meta,&types,module)?;
        assert!(check_generic_target(&types,table,slot,0x45b9e0).is_err());
        v29_reference_empty_target(&types,table,slot,method_def,0x45b9e0)?;
        assert!(v29_reference_empty_target(&types,table,slot,method_def,0x45b9e1).is_err());
        let rg=ContextTable::for_image(&types,module,method.image)?;
        let open_cache=rg.first_v29_class(&types,method.token)?;
        eprintln!("published v29 method token RGCTX cache type index {open_cache}");
        let owner=meta.named_type(method.image,"System","EmptyArray`1")?;
        let methodvar=(0x1e,meta.sole_generic_parameter(method_def,true)?);
        open_argument(&types,open_cache,Some(owner),methodvar)?;
        open_argument(&types,method.return_type,None,methodvar)?;
        let ctor=meta.class_initializer_index(owner)?.context("missing EmptyArray .cctor")?;
        eprintln!("v29 EmptyArray owner {owner}, ctor MethodDef index {ctor}");
        let rva=shared_reference_method(&types,table,ctor,arg)?;
        eprintln!("v29 EmptyArray<System.Type> open cache {open_cache}, TypeDef {owner}, constructor RVA {rva:#x}");
        assert_eq!(element(&types,slot,types.pe.image_base()+0x45b9e0)?,Some(arg));
        assert!(element(&types,slot,types.pe.image_base()+0x45b9e1).is_err());
        // Registered Type[] and String[] empty values each have their own
        // identity. Only repeated use of the same type sees the same cell.
        let mut vm=crate::native_image::ImageRuntime::new(Default::default());
        let mut objects=crate::managed_objects::ManagedObjects::default();
        let ty=objects.link_empty(&mut vm,&types,arg)?;
        let first=vm.invoke(ty.clone(),&[])?.context("missing Type[] singleton")?;
        assert_ne!(first,crate::clr::Value::I32(0));
        vm.shared_runtime().lock()?.collect_garbage()?;
        assert_eq!(vm.invoke(ty,&[])?,Some(first.clone()));
        let string=meta.by_value_type_index("mscorlib","System","String")?.1;
        let strings=objects.link_empty(&mut vm,&types,string)?;
        assert_ne!(vm.invoke(strings,&[])?,Some(first));
        Ok(())
    }

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn installed_reference_array_empty_and_barrier_follow_their_registered_bodies() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let meta = fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let meta = crate::Metadata::parse(&meta)?;
        let mut image = fs::read(root.join("GameAssembly.dll"))?;
        let types = RegisteredTypes::parse(&meta, &image)?;
        let base = types.pe.image_base();
        for (slot, element_type) in [(0x34d8ad8, 29522), (0x34d8ba8, 29643)] {
            assert_eq!(element(&types, slot, base + 0x4eb6b0)?, Some(element_type));
            assert!(element(&types, slot, base + 0x53aa50).is_err());
        }
        assert_eq!(element(&types, 0x3480b28, base + 0x4eb6b0)?, None);
        barrier(&types, base + 0x3844a0)?;
        for wrong in [0x309df0, 0x384a50, 0x384520] {
            assert!(!is_write_barrier(&types, base + wrong));
        }
        let offset = |rva| -> Result<usize> {
            let s = types
                .pe
                .sections()
                .iter()
                .find(|s| crate::code::within_section(s, rva, 1))
                .context("test RVA")?;
            Ok((s.file_offset + rva - s.rva) as usize)
        };
        // Change the open RGCTX argument, cached field read, zero allocation
        // length, or the atomic GC card mark. No installed file is modified.
        let edits = [
            offset(0x29df890 + 361 * 8 + 4)?,
            offset(0x4eb745)?,
            offset(0x53aa93)?,
            offset(0x362e26)?,
        ];
        for at in edits {
            image[at] ^= 1;
            let changed = RegisteredTypes::parse(&meta, &image)?;
            assert!(
                element(&changed, 0x34d8ad8, base + 0x4eb6b0).is_err(),
                "accepted changed EmptyArray at {at:#x}"
            );
            image[at] ^= 1;
        }
        Ok(())
    }
}
