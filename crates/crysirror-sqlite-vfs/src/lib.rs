// SPDX-License-Identifier: MPL-2.0
//! A private SQLite file per connection. Only the synchronous main-db open
//! can consume a reader. SQLite never receives a filesystem name or handle.
#![cfg(not(target_arch = "wasm32"))]
use crysirror_core::service::AssetReader;
use rusqlite::ffi::*;
use std::ffi::{CStr, c_char, c_void};
type VfsResult<T> = Result<T, i32>;
use rusqlite::{Connection, OpenFlags};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const NAME: &str = "crysirror_paged_v1";
const MAIN: &str = "client.db";
const PAGE: usize = 4096;
struct File {
    reader: Arc<dyn AssetReader>,
    source_len: u64,
    len: u64,
    writable: bool,
    max_bytes: u64,
    pages: BTreeMap<u64, Box<[u8; PAGE]>>,
    reserved: bool,
}
impl File {
    fn source(&self, mut offset: u64, mut dst: &mut [u8]) -> VfsResult<()> {
        dst.fill(0);
        while offset < self.source_len && !dst.is_empty() {
            let count = (self.source_len - offset).min(dst.len() as u64) as usize;
            let n = catch_unwind(AssertUnwindSafe(|| {
                self.reader.read_at(offset, &mut dst[..count])
            }))
            .ok()
            .and_then(Result::ok)
            .filter(|n| (1..=count).contains(n))
            .ok_or_else(|| SQLITE_IOERR_READ)?;
            dst = &mut dst[n..];
            offset += n as u64;
        }
        Ok(())
    }
    fn check(&self, end: u64) -> VfsResult<()> {
        if !self.writable {
            return Err(SQLITE_READONLY);
        }
        if end > self.max_bytes {
            return Err(SQLITE_FULL);
        }
        Ok(())
    }
}
impl File {
    fn read(&mut self, buf: &mut [u8], offset: u64) -> VfsResult<usize> {
        let count = self.len.saturating_sub(offset).min(buf.len() as u64) as usize;
        let mut done = 0;
        while done < count {
            let pos = offset + done as u64;
            let at = (pos % PAGE as u64) as usize;
            let n = (PAGE - at).min(count - done);
            let dst = &mut buf[done..done + n];
            match self.pages.get(&(pos - at as u64)) {
                Some(page) => dst.copy_from_slice(&page[at..at + n]),
                None => self.source(pos, dst)?,
            }
            done += n;
        }
        Ok(count)
    }
    fn write(&mut self, buf: &[u8], offset: u64) -> VfsResult<()> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| SQLITE_FULL)?;
        self.check(end)?;
        let mut done = 0;
        while done < buf.len() {
            let pos = offset + done as u64;
            let at = (pos % PAGE as u64) as usize;
            let start = pos - at as u64;
            let n = (PAGE - at).min(buf.len() - done);
            if !self.pages.contains_key(&start) {
                let mut page = Box::new([0; PAGE]);
                if n != PAGE {
                    self.source(start, &mut page[..])?;
                }
                self.pages.insert(start, page);
            }
            let page = self
                .pages
                .get_mut(&start)
                .ok_or_else(|| SQLITE_IOERR_WRITE)?;
            page[at..at + n].copy_from_slice(&buf[done..done + n]);
            done += n;
        }
        self.len = self.len.max(end);
        Ok(())
    }
    fn truncate(&mut self, size: u64) -> VfsResult<()> {
        self.check(size)?;
        self.source_len = self.source_len.min(size);
        drop(self.pages.split_off(&size));
        let tail = (size % PAGE as u64) as usize;
        if tail != 0
            && let Some(p) = self.pages.get_mut(&(size - tail as u64))
        {
            p[tail..].fill(0);
        }
        self.len = size;
        Ok(())
    }
}
thread_local! {static PENDING:RefCell<Option<File>>=const{RefCell::new(None)};}
#[repr(C)]
struct Handle {
    base: sqlite3_file,
    file: *mut File,
}

// SAFETY contract for all x* callbacks: SQLite allocates szOsFile aligned
// bytes, serializes calls on each private handle, and supplies buffers valid
// for the indicated length. Ownership passes to xOpen once and back to
// xClose once. No reference to a borrowed SQLite buffer escapes a callback.
fn guarded(f: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(SQLITE_IOERR)
}
unsafe extern "C" fn open_file(
    _: *mut sqlite3_vfs,
    path: sqlite3_filename,
    h: *mut sqlite3_file,
    flags: i32,
    out: *mut i32,
) -> i32 {
    unsafe {
        (*h).pMethods = std::ptr::null();
    }
    guarded(|| {
        if flags & SQLITE_OPEN_MAIN_DB == 0
            || path.is_null()
            || unsafe { CStr::from_ptr(path) } != c"client.db"
        {
            return SQLITE_CANTOPEN;
        }
        let Some(file) = PENDING.with(|p| p.take()) else {
            return SQLITE_CANTOPEN;
        };
        if file.writable != (flags & SQLITE_OPEN_READWRITE != 0) {
            return SQLITE_CANTOPEN;
        }
        unsafe {
            h.cast::<Handle>().write(Handle {
                base: sqlite3_file { pMethods: &METHODS },
                file: Box::into_raw(Box::new(file)),
            });
            if !out.is_null() {
                out.write(flags);
            }
        }
        SQLITE_OK
    })
}
unsafe extern "C" fn close(h: *mut sqlite3_file) -> i32 {
    guarded(|| unsafe {
        (*h).pMethods = std::ptr::null();
        drop(Box::from_raw((*h.cast::<Handle>()).file));
        SQLITE_OK
    })
}
unsafe fn file<'a>(h: *mut sqlite3_file) -> &'a mut File {
    unsafe { &mut *(*h.cast::<Handle>()).file }
}
unsafe extern "C" fn read(h: *mut sqlite3_file, dst: *mut c_void, n: i32, off: i64) -> i32 {
    guarded(|| unsafe {
        if off < 0 || n <= 0 {
            return SQLITE_IOERR_READ;
        }
        std::ptr::write_bytes(dst.cast::<u8>(), 0, n as usize);
        let buf = std::slice::from_raw_parts_mut(dst.cast::<u8>(), n as usize);
        match file(h).read(buf, off as u64) {
            Ok(size) if size == buf.len() => SQLITE_OK,
            Ok(_) => SQLITE_IOERR_SHORT_READ,
            Err(code) => code,
        }
    })
}
unsafe extern "C" fn write(h: *mut sqlite3_file, src: *const c_void, n: i32, off: i64) -> i32 {
    guarded(|| unsafe {
        if off < 0 || n <= 0 {
            return SQLITE_IOERR_WRITE;
        }
        let buf = std::slice::from_raw_parts(src.cast::<u8>(), n as usize);
        file(h).write(buf, off as u64).err().unwrap_or(SQLITE_OK)
    })
}
unsafe extern "C" fn truncate(h: *mut sqlite3_file, n: i64) -> i32 {
    guarded(|| unsafe { file(h).truncate(n as u64).err().unwrap_or(SQLITE_OK) })
}
unsafe extern "C" fn size(h: *mut sqlite3_file, out: *mut i64) -> i32 {
    unsafe {
        out.write(file(h).len as i64);
    }
    SQLITE_OK
}
// No second handle shares this overlay. The storage queue publishes only
// complete autocommit transactions, so synchronization here is in memory.
unsafe extern "C" fn sync(_: *mut sqlite3_file, _: i32) -> i32 {
    SQLITE_OK
}
unsafe extern "C" fn lock(h: *mut sqlite3_file, n: i32) -> i32 {
    unsafe {
        file(h).reserved = n >= SQLITE_LOCK_RESERVED;
    }
    SQLITE_OK
}
unsafe extern "C" fn reserved(h: *mut sqlite3_file, out: *mut i32) -> i32 {
    unsafe {
        out.write(i32::from(file(h).reserved));
    }
    SQLITE_OK
}
unsafe extern "C" fn control(_: *mut sqlite3_file, _: i32, _: *mut c_void) -> i32 {
    SQLITE_NOTFOUND
}
unsafe extern "C" fn sector(_: *mut sqlite3_file) -> i32 {
    PAGE as i32
}
unsafe extern "C" fn device(_: *mut sqlite3_file) -> i32 {
    0
}
static METHODS: sqlite3_io_methods = sqlite3_io_methods {
    iVersion: 1,
    xClose: Some(close),
    xRead: Some(read),
    xWrite: Some(write),
    xTruncate: Some(truncate),
    xSync: Some(sync),
    xFileSize: Some(size),
    xLock: Some(lock),
    xUnlock: Some(lock),
    xCheckReservedLock: Some(reserved),
    xFileControl: Some(control),
    xSectorSize: Some(sector),
    xDeviceCharacteristics: Some(device),
    xShmMap: None,
    xShmLock: None,
    xShmBarrier: None,
    xShmUnmap: None,
    xFetch: None,
    xUnfetch: None,
};
unsafe extern "C" fn access(
    _: *mut sqlite3_vfs,
    name: *const c_char,
    _: i32,
    out: *mut i32,
) -> i32 {
    unsafe {
        out.write(i32::from(
            !name.is_null() && CStr::from_ptr(name) == c"client.db",
        ));
    }
    SQLITE_OK
}
unsafe extern "C" fn full_path(
    _: *mut sqlite3_vfs,
    name: *const c_char,
    n: i32,
    out: *mut c_char,
) -> i32 {
    let key = c"client.db";
    if name.is_null() || unsafe { CStr::from_ptr(name) } != key || n <= MAIN.len() as i32 {
        return SQLITE_CANTOPEN;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(key.as_ptr(), out, MAIN.len() + 1);
    }
    SQLITE_OK
}
unsafe extern "C" fn delete(_: *mut sqlite3_vfs, _: *const c_char, _: i32) -> i32 {
    SQLITE_READONLY
}
unsafe extern "C" fn random(_: *mut sqlite3_vfs, n: i32, dst: *mut c_char) -> i32 {
    guarded(|| {
        if n <= 0 {
            return 0;
        }
        let buf = unsafe {
            std::ptr::write_bytes(dst.cast::<u8>(), 0, n as usize);
            std::slice::from_raw_parts_mut(dst.cast::<u8>(), n as usize)
        };
        if getrandom::fill(buf).is_ok() { n } else { 0 }
    })
    .clamp(0, n.max(0))
}
unsafe extern "C" fn sleep(_: *mut sqlite3_vfs, us: i32) -> i32 {
    guarded(|| {
        std::thread::sleep(Duration::from_micros(us.max(0) as u64));
        us
    })
}
unsafe extern "C" fn now(_: *mut sqlite3_vfs, out: *mut f64) -> i32 {
    guarded(|| {
        let Ok(elapsed) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return SQLITE_ERROR;
        };
        unsafe {
            out.write(2440587.5 + elapsed.as_secs_f64() / 86400.);
        }
        SQLITE_OK
    })
}
fn register() -> bool {
    // SAFETY: VFS v1 is integers, raw pointers and nullable callbacks.
    // The registration outlives every connection and never becomes default.
    unsafe {
        let mut v: Box<sqlite3_vfs> = Box::new(std::mem::zeroed());
        v.iVersion = 1;
        v.szOsFile = std::mem::size_of::<Handle>() as i32;
        v.mxPathname = 128;
        v.zName = c"crysirror_paged_v1".as_ptr();
        v.xOpen = Some(open_file);
        v.xDelete = Some(delete);
        v.xAccess = Some(access);
        v.xFullPathname = Some(full_path);
        v.xRandomness = Some(random);
        v.xSleep = Some(sleep);
        v.xCurrentTime = Some(now);
        if !sqlite3_vfs_find(v.zName).is_null() {
            return false;
        }
        let ptr = Box::into_raw(v);
        if sqlite3_vfs_register(ptr, 0) != SQLITE_OK {
            drop(Box::from_raw(ptr));
            return false;
        }
        true
    }
}
pub fn open(
    reader: Arc<dyn AssetReader>,
    readonly: bool,
    max_bytes: u64,
) -> rusqlite::Result<Connection> {
    static READY: OnceLock<bool> = OnceLock::new();
    if !*READY.get_or_init(register) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let len = reader
        .len()
        .map_err(|_| rusqlite::Error::InvalidPath(MAIN.into()))?;
    if len > i64::MAX as u64 || (!readonly && len > max_bytes) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let file = File {
        reader,
        source_len: len,
        len,
        writable: !readonly,
        max_bytes,
        pages: BTreeMap::new(),
        reserved: false,
    };
    PENDING.with(|pending| {
        if pending.borrow().is_some() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        pending.replace(Some(file));
        let access = if readonly {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        };
        let result = Connection::open_with_flags_and_vfs(
            MAIN,
            access | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            NAME,
        );
        pending.take();
        result
    })
}
