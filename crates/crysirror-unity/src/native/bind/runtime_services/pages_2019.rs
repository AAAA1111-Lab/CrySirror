// SPDX-License-Identifier: MPL-2.0
//! KKS Unity 2019.4 Baselib page allocations over domain storage.
//!
//! Validation follows the Windows player (E84960/E84B80/E84E50): the only
//! page size is 4096, alignment is a nonzero power of two in pages, a zero
//! page count is InvalidPageCount, ranges of 0x7FFFFFFF0000 bytes or more
//! are InvalidAddressRange and unknown states UnsupportedPageState. The
//! first error recorded in an error state is kept. Pages start zeroed.
//! Domain storage stays readable whatever state is set: Reserved and
//! NoAccess are recorded, not enforced by faults.
use super::*;
use std::sync::{Arc, Mutex};

const OWNER: &str = "Unity.Baselib.LowLevel.Binding";
const PAGE: u64 = 4096;
const OUT_OF_MEMORY: i32 = 0x0100_0000;
const INVALID_ADDRESS_RANGE: i32 = 0x0100_0002;
const UNSUPPORTED_ALIGNMENT: i32 = 0x0200_0000;
const INVALID_PAGE_SIZE: i32 = 0x0200_0001;
const INVALID_PAGE_COUNT: i32 = 0x0200_0002;
const UNSUPPORTED_PAGE_STATE: i32 = 0x0200_0003;
const RANGE_LIMIT: u64 = 0x7FFF_FFFF_0000;

#[derive(Default)]
struct Pages {
    /// Allocation base -> page count and per-page state.
    live: BTreeMap<usize, Vec<i32>>,
}

/// Record `code` unless the error state already holds an error.
fn fail(vm: &mut Runtime, state: isize, code: i32) -> R<()> {
    if state == 0 {
        return Ok(());
    }
    let state = state as usize;
    if vm.read_native(state, 4)? != [0; 4] {
        return Ok(());
    }
    let mut bytes = vec![0u8; 40];
    bytes[..4].copy_from_slice(&code.to_ne_bytes());
    vm.write_native(state, &bytes)
}

fn failed(vm: &mut Runtime, state: isize) -> R<bool> {
    Ok(state != 0 && vm.read_native(state as usize, 4)? != [0; 4])
}

fn validate(vm: &mut Runtime, size: u64, count: u64, align: u64, state: isize) -> R<()> {
    if count == 0 {
        return fail(vm, state, INVALID_PAGE_COUNT);
    }
    if size != PAGE {
        fail(vm, state, INVALID_PAGE_SIZE)?;
    }
    if align == 0 || !align.is_power_of_two() {
        fail(vm, state, UNSUPPORTED_ALIGNMENT)?;
    }
    if u64::MAX / count < size {
        fail(vm, state, OUT_OF_MEMORY)?;
    }
    Ok(())
}

fn page_state(vm: &mut Runtime, value: i32, state: isize) -> R<()> {
    if !matches!(value, 0 | 1 | 2 | 4 | 18 | 20) {
        fail(vm, state, UNSUPPORTED_PAGE_STATE)?;
    }
    Ok(())
}

fn u64_arg(v: &Value) -> R<u64> {
    Ok(match v {
        Value::I64(n) => *n as u64,
        other => other.as_native_int()? as u64,
    })
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version != "2019.4.9f1" {
        return;
    }
    let pages = Arc::new(Mutex::new(Pages::default()));
    on(vm, e, OWNER, &["Baselib_Memory_GetPageSizeInfo"], 1, true, |_, vm, a| {
        let out = a[0].as_native_int()?;
        if out != 0 {
            let words = [PAGE, PAGE, 0, 0, 0, 0, 0, 1];
            vm.write_native(out as usize, &words.iter().flat_map(|w| w.to_ne_bytes()).collect::<Vec<_>>())?;
        }
        Ok(None)
    });
    let service = pages.clone();
    on(vm, e, OWNER, &["Baselib_Memory_AllocatePages_Injected"], 6, true, move |e, vm, a| {
        let (size, count, align) = (u64_arg(&a[0])?, u64_arg(&a[1])?, u64_arg(&a[2])?);
        let state = a[3].as_i32()?;
        let err = a[4].as_native_int()?;
        validate(vm, size, count, align, err)?;
        page_state(vm, state, err)?;
        if !failed(vm, err)? && count * size >= RANGE_LIMIT {
            fail(vm, err, INVALID_ADDRESS_RANGE)?;
        }
        let ptr = if failed(vm, err)? {
            0
        } else {
            let alignment = usize::try_from(size * align).map_err(|_| host("page alignment"))?;
            let ptr = vm.allocate_domain_storage((count * size) as usize, alignment)?;
            crate::native::lock(&service, "Baselib pages")?.live.insert(ptr, vec![state; count as usize]);
            ptr
        };
        let (size, count) = if ptr == 0 { (0, 0) } else { (size, count) };
        let fields = [
            ("ptr", Value::NativeInt(ptr as isize)),
            ("pageSize", Value::I64(size as i64)),
            ("pageCount", Value::I64(count as i64)),
        ];
        let value = super::super::physics::named(e, vm, "Unity.Baselib.LowLevel.Binding+Baselib_Memory_PageAllocation", &fields)?;
        put(vm, &a[5], value)?;
        Ok(None)
    });
    let service = pages.clone();
    on(vm, e, OWNER, &["Baselib_Memory_ReleasePages_Injected"], 2, true, move |_, vm, a| {
        let alloc = crate::native::math::deref(vm, &a[0])?;
        let ptr = super::super::physics::member(vm, &alloc, "ptr")?.as_native_int()? as usize;
        let size = u64_arg(&super::super::physics::member(vm, &alloc, "pageSize")?)?;
        let count = u64_arg(&super::super::physics::member(vm, &alloc, "pageCount")?)?;
        let err = a[1].as_native_int()?;
        if ptr == 0 || count == 0 {
            return Ok(None);
        }
        validate(vm, size, count, 1, err)?;
        if failed(vm, err)? {
            return Ok(None);
        }
        let mut live = crate::native::lock(&service, "Baselib pages")?;
        if live.live.get(&ptr).is_none_or(|p| p.len() as u64 != count) {
            return fail(vm, err, INVALID_ADDRESS_RANGE).map(|_| None);
        }
        live.live.remove(&ptr);
        vm.release_domain_storage(ptr)?;
        Ok(None)
    });
    let service = pages;
    on(vm, e, OWNER, &["Baselib_Memory_SetPageState"], 5, true, move |_, vm, a| {
        let addr = a[0].as_native_int()? as usize;
        let (size, count) = (u64_arg(&a[1])?, u64_arg(&a[2])?);
        let state = a[3].as_i32()?;
        let err = a[4].as_native_int()?;
        if addr == 0 || count == 0 {
            return Ok(None);
        }
        validate(vm, size, count, 1, err)?;
        page_state(vm, state, err)?;
        if count * size >= RANGE_LIMIT {
            fail(vm, err, INVALID_ADDRESS_RANGE)?;
        }
        if failed(vm, err)? {
            return Ok(None);
        }
        let mut live = crate::native::lock(&service, "Baselib pages")?;
        let owner = live.live.range_mut(..=addr).next_back().filter(|(base, p)| {
            addr >= **base && (addr - **base) as u64 % PAGE == 0 && (addr - **base) as u64 / PAGE + count <= p.len() as u64
        });
        let Some((base, states)) = owner else {
            return fail(vm, err, INVALID_ADDRESS_RANGE).map(|_| None);
        };
        let first = (addr - *base) / PAGE as usize;
        states[first..first + count as usize].fill(state);
        Ok(None)
    });
}

#[test]
#[ignore = "requires installed KKS 2019.4.9f1 CoreModule"]
fn installed_kks_2019_baselib_pages() -> anyhow::Result<()> {
    use super::super::physics::member;
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(dir.join("mscorlib.dll"))?)?;
    let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = crate::native::session::empty_engine("2019.4.9f1", [640, 480]);
    crate::native::bind::install(&mut vm, &e);
    let err = vm.allocate_domain_storage(40, 16)?;
    let code = |vm: &mut Runtime| -> anyhow::Result<i32> { Ok(i32::from_ne_bytes(vm.read_native(err, 4)?.try_into().unwrap())) };
    let reset = |vm: &mut Runtime| vm.write_native(err, &[0; 40]);
    let allocate = |vm: &mut Runtime, size: i64, count: i64, align: i64, state: i32| {
        vm.invoke_static(core, OWNER, "Baselib_Memory_AllocatePages", &[
            Value::I64(size), Value::I64(count), Value::I64(align), Value::I32(state), Value::NativeInt(err as isize),
        ])
    };

    let info = vm.allocate_domain_storage(64, 16)?;
    vm.invoke_static(core, OWNER, "Baselib_Memory_GetPageSizeInfo", &[Value::NativeInt(info as isize)])?;
    let words: Vec<u64> = vm.read_native(info, 64)?.chunks_exact(8).map(|c| u64::from_ne_bytes(c.try_into().unwrap())).collect();
    assert_eq!(words, [4096, 4096, 0, 0, 0, 0, 0, 1]);

    let pages = allocate(&mut vm, 4096, 2, 1, 4)?.unwrap();
    assert_eq!(code(&mut vm)?, 0);
    let ptr = member(&vm, &pages, "ptr")?.as_native_int()? as usize;
    assert_ne!(ptr, 0);
    assert_eq!(ptr % 4096, 0);
    assert_eq!(vm.read_native(ptr, 8192)?, vec![0; 8192]);
    vm.write_native(ptr + 4095, &[7, 9])?;

    let set = |vm: &mut Runtime, addr: usize, count: i64, state: i32| {
        vm.invoke_static(core, OWNER, "Baselib_Memory_SetPageState", &[
            Value::NativeInt(addr as isize), Value::I64(4096), Value::I64(count), Value::I32(state), Value::NativeInt(err as isize),
        ])
    };
    set(&mut vm, ptr + 4096, 1, 1)?;
    assert_eq!(code(&mut vm)?, 0);
    set(&mut vm, ptr, 3, 4)?;
    assert_eq!(code(&mut vm)?, INVALID_ADDRESS_RANGE);
    reset(&mut vm)?;
    set(&mut vm, ptr, 1, 3)?;
    assert_eq!(code(&mut vm)?, UNSUPPORTED_PAGE_STATE);
    reset(&mut vm)?;

    let rejected = allocate(&mut vm, 8192, 1, 1, 4)?.unwrap();
    assert_eq!(code(&mut vm)?, INVALID_PAGE_SIZE);
    assert_eq!(member(&vm, &rejected, "ptr")?, Value::NativeInt(0));
    reset(&mut vm)?;
    allocate(&mut vm, 4096, 0, 1, 4)?;
    assert_eq!(code(&mut vm)?, INVALID_PAGE_COUNT);
    reset(&mut vm)?;
    allocate(&mut vm, 4096, 1, 3, 4)?;
    assert_eq!(code(&mut vm)?, UNSUPPORTED_ALIGNMENT);
    reset(&mut vm)?;

    vm.invoke_static(core, OWNER, "Baselib_Memory_ReleasePages", &[pages.clone(), Value::NativeInt(err as isize)])?;
    assert_eq!(code(&mut vm)?, 0);
    assert!(vm.read_native(ptr, 1).is_err());
    vm.invoke_static(core, OWNER, "Baselib_Memory_ReleasePages", &[pages, Value::NativeInt(err as isize)])?;
    assert_eq!(code(&mut vm)?, INVALID_ADDRESS_RANGE);
    Ok(())
}
