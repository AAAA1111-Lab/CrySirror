// Copyright (c) 2026 CrySirror contributors.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. A copy is available at https://mozilla.org/MPL/2.0/.
//! SQLite databases whose file comes from a storage service.
//!
//! Engines open game databases through their own storage layer (archives,
//! patches, search paths) instead of the host filesystem; the Kirikiri
//! `sqlite3_xp3_vfs` registers a read-only `xp3` VFS for this purpose. Here the
//! storage service supplies an image or a random-access capability. Journals
//! remain private to the connection. No host path is exposed to SQLite.
//! A missing storage file gives [`Unopened`], the result an original open
//! reports (`SQLITE_CANTOPEN`, "unable to open database file").
use crysirror_core::service::AssetReader;
use rusqlite::{
    Connection, MAIN_DB,
    hooks::{AuthAction, AuthContext, Authorization},
    limits::Limit::*,
};

/// `SQLITE_CANTOPEN`.
pub const CANTOPEN: i64 = 14;
/// `SQLITE_MISUSE`: what a statement on an unopened connection returns.
pub const MISUSE: i64 = 21;

/// Bounds of one database connection.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Largest database image and largest string or blob value, in bytes.
    pub max_bytes: usize,
    /// Largest page count a writable image may grow to.
    pub max_pages: u32,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: 16 << 20,
            max_pages: 4096,
        }
    }
}

/// An open that found no storage file; scripts observe the SQLite result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unopened {
    pub code: i64,
    pub message: String,
}
impl Default for Unopened {
    fn default() -> Self {
        Self {
            code: CANTOPEN,
            message: "unable to open database file".into(),
        }
    }
}

/// Read a whole database image through a capability reader.
pub fn read_image(reader: &dyn AssetReader, limits: Limits) -> anyhow::Result<Vec<u8>> {
    let len = reader.len().map_err(|e| anyhow::anyhow!("{e}"))?;
    anyhow::ensure!(len <= limits.max_bytes as u64, "SQLite database size limit");
    let mut data = vec![0; len as usize];
    let mut at = 0;
    while at < data.len() {
        let n = reader
            .read_at(at as u64, &mut data[at..])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        anyhow::ensure!(n > 0 && n <= data.len() - at, "short SQLite database read");
        at += n;
    }
    Ok(data)
}

/// A connection over `image` (or an empty database) that reaches no file.
///
/// `readonly` matches `SQLITE_OPEN_READONLY`: every write reports
/// `SQLITE_READONLY`. Attach, pragmas other than the page count read by
/// serialization, virtual tables and extension loading are denied.
pub fn connection(
    image: Option<&[u8]>,
    readonly: bool,
    limits: Limits,
) -> rusqlite::Result<Connection> {
    if image.is_some_and(|b| b.len() > limits.max_bytes) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let mut c = Connection::open_in_memory()?;
    c.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
    if readonly {
        c.execute_batch("PRAGMA query_only=ON;")?;
    }
    if let Some(data) = image {
        c.deserialize_read_exact(MAIN_DB, data, data.len(), readonly)?;
    }
    configure(c, limits)
}

/// Open a private pager over a storage capability. The byte cap applies to
/// writable overlays only. Read-only assets are bounded by SQLite's pager.
pub fn paged(
    reader: std::sync::Arc<dyn AssetReader>,
    readonly: bool,
    limits: Limits,
) -> rusqlite::Result<Connection> {
    let c = crysirror_sqlite_vfs::open(reader, readonly, limits.max_bytes as u64)?;
    c.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
    if readonly {
        c.execute_batch("PRAGMA query_only=ON;")?;
    } else {
        c.execute_batch("PRAGMA journal_mode=MEMORY;")?;
    }
    configure(c, limits)
}

fn configure(mut c: Connection, limits: Limits) -> rusqlite::Result<Connection> {
    // Keep malformed files open so the first statement reports SQLITE_NOTADB.
    match c.execute_batch(&format!(
        "PRAGMA cache_size=-2048; PRAGMA max_page_count={};",
        limits.max_pages
    )) {
        Err(e) if e.sqlite_error_code() == Some(rusqlite::ErrorCode::NotADatabase) => {}
        r => r?,
    }
    for (kind, n) in [
        (SQLITE_LIMIT_ATTACHED, 0),
        (SQLITE_LIMIT_COLUMN, 256),
        (
            SQLITE_LIMIT_LENGTH,
            i32::try_from(limits.max_bytes).unwrap_or(i32::MAX),
        ),
        (SQLITE_LIMIT_SQL_LENGTH, 1 << 20),
        (SQLITE_LIMIT_VARIABLE_NUMBER, 1024),
        (SQLITE_LIMIT_EXPR_DEPTH, 128),
        (SQLITE_LIMIT_TRIGGER_DEPTH, 32),
    ] {
        c.set_limit(kind, n)?;
    }
    c.authorizer(Some(|ctx: AuthContext<'_>| match ctx.action {
        // sqlite3_serialize uses PRAGMA main.page_count internally.
        AuthAction::Pragma {
            pragma_name,
            pragma_value: None,
        } if pragma_name.eq_ignore_ascii_case("page_count") => Authorization::Allow,
        AuthAction::Attach { .. }
        | AuthAction::Detach { .. }
        | AuthAction::Pragma { .. }
        | AuthAction::CreateVtable { .. }
        | AuthAction::DropVtable { .. } => Authorization::Deny,
        AuthAction::Function { function_name }
            if function_name.eq_ignore_ascii_case("load_extension") =>
        {
            Authorization::Deny
        }
        _ => Authorization::Allow,
    }))?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::MemoryAssetReader;
    use std::sync::Arc;

    fn image() -> Vec<u8> {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("create table t(k text, v integer); insert into t values('a', 7);")
            .unwrap();
        c.serialize(MAIN_DB).unwrap().to_vec()
    }

    #[test]
    fn paged_database_defers_reads_and_keeps_rollback_private() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Sparse(Vec<u8>, Arc<AtomicUsize>);
        impl AssetReader for Sparse {
            fn len(&self) -> crysirror_core::Result<u64> {
                Ok(32 << 20)
            }
            fn read_at(&self, offset: u64, out: &mut [u8]) -> crysirror_core::Result<usize> {
                self.1.fetch_add(out.len(), Ordering::Relaxed);
                out.fill(0);
                if let Some(src) = self.0.get(offset as usize..) {
                    let n = out.len().min(src.len());
                    out[..n].copy_from_slice(&src[..n]);
                }
                Ok(out.len())
            }
        }
        let count = Arc::new(AtomicUsize::new(0));
        let reader = Arc::new(Sparse(image(), count.clone()));
        let c = paged(reader, true, Limits::default()).unwrap();
        assert_eq!(
            c.query_row("SELECT v FROM t", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            7
        );
        assert!(count.load(Ordering::Relaxed) < 1 << 20);
        assert!(c.execute("DELETE FROM t", []).is_err());
        let reader = Arc::new(MemoryAssetReader(image().into()));
        let c = paged(reader.clone(), false, Limits::default()).unwrap();
        c.execute_batch("BEGIN; DELETE FROM t; ROLLBACK; UPDATE t SET v=8")
            .unwrap();
        assert_eq!(
            c.query_row("SELECT v FROM t", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            8
        );
        assert!(c.execute_batch("ATTACH 'other' AS x").is_err());
        let other = paged(reader, true, Limits::default()).unwrap();
        assert_eq!(
            other
                .query_row("SELECT v FROM t", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            7
        );
    }

    #[test]
    fn storage_image_reads_and_refuses_writes_and_files() {
        let bytes = image();
        let read =
            read_image(&MemoryAssetReader(Arc::from(&bytes[..])), Limits::default()).unwrap();
        let c = connection(Some(&read), true, Limits::default()).unwrap();
        let v: i64 = c
            .query_row("select v from t where k='a'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 7);
        let e = c.execute("delete from t", []).unwrap_err();
        assert_eq!(e.sqlite_error_code(), Some(rusqlite::ErrorCode::ReadOnly));
        assert!(c.execute_batch("attach database 'x.db' as x").is_err());
        let small = Limits {
            max_bytes: bytes.len() - 1,
            ..Limits::default()
        };
        assert!(read_image(&MemoryAssetReader(Arc::from(&bytes[..])), small).is_err());
    }

    #[test]
    fn non_database_bytes_report_notadb_at_the_first_statement() {
        let c = connection(Some(&[7u8; 1024]), true, Limits::default()).unwrap();
        let e = c.prepare("select * from sqlite_master").unwrap_err();
        assert_eq!(e.sqlite_error().map(|e| e.extended_code & 255), Some(26));
    }
}
