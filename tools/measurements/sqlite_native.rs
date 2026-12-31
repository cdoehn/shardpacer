//! Comparison only. This module is copied into a disposable workspace, never into the release.
use rusqlite::{
    Connection, ffi,
    types::{Value, ValueRef},
};
use std::{cell::RefCell, collections::HashMap, ptr};

// rusqlite 0.44 binds ToSql inputs straight into a private Assign.
// Borrow only the text and integer types used by the measured statements.
pub(super) trait Argument {
    fn value(&self) -> ValueRef<'_>;
}
impl Argument for str {
    fn value(&self) -> ValueRef<'_> {
        ValueRef::Text(self.as_bytes())
    }
}
impl Argument for String {
    fn value(&self) -> ValueRef<'_> {
        self.as_str().value()
    }
}
impl Argument for Value {
    fn value(&self) -> ValueRef<'_> {
        ValueRef::from(self)
    }
}
impl Argument for u8 {
    fn value(&self) -> ValueRef<'_> {
        ValueRef::Integer(i64::from(*self))
    }
}
impl Argument for u64 {
    fn value(&self) -> ValueRef<'_> {
        ValueRef::Integer((*self).try_into().unwrap())
    }
}
impl<T: Argument + ?Sized> Argument for &T {
    fn value(&self) -> ValueRef<'_> {
        T::value(*self)
    }
}
macro_rules! params {
    ($($arg:expr),+ $(,)?) => { &[$(crate::storage::native::Argument::value(&$arg)),+] };
}
pub(super) use params;

struct Statement(*mut ffi::sqlite3_stmt);

impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: this entry exclusively owns one statement from sqlite3_prepare_v2.
        unsafe {
            ffi::sqlite3_finalize(self.0);
        }
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<&'static str, Statement>> = RefCell::default();
}

// One scope on the dedicated single-connection writer thread. Drop before its connection.
pub(super) struct Scope;
impl Drop for Scope {
    fn drop(&mut self) {
        CACHE.with(|cache| cache.borrow_mut().clear());
    }
}

fn run(
    db: &Connection,
    sql: &'static str,
    args: &[ValueRef<'_>],
    select: bool,
) -> (usize, Option<String>) {
    CACHE.with(|cache| {
        let mut statements = cache.borrow_mut();
        // SAFETY: the same connection lives for the entire Scope. The statement remains borrowed
        // exclusively here. All bound strings use TRANSIENT, and column bytes are copied before reset.
        unsafe {
            let handle = db.handle();
            let st = statements
                .entry(sql)
                .or_insert_with(|| {
                    let mut raw = ptr::null_mut();
                    let rc = ffi::sqlite3_prepare_v2(
                        handle,
                        sql.as_ptr().cast(),
                        sql.len().try_into().unwrap(),
                        &mut raw,
                        ptr::null_mut(),
                    );
                    assert_eq!(rc, ffi::SQLITE_OK, "preparing {sql}");
                    assert!(!raw.is_null());
                    Statement(raw)
                })
                .0;
            assert_eq!(ffi::sqlite3_db_handle(st), handle);
            assert_eq!(ffi::sqlite3_bind_parameter_count(st) as usize, args.len());
            for (index, arg) in args.iter().enumerate() {
                let param = (index + 1) as i32;
                let rc = match *arg {
                    ValueRef::Integer(n) => ffi::sqlite3_bind_int64(st, param, n),
                    ValueRef::Text(s) => ffi::sqlite3_bind_text(
                        st,
                        param,
                        s.as_ptr().cast(),
                        s.len().try_into().unwrap(),
                        ffi::SQLITE_TRANSIENT(),
                    ),
                    _ => panic!("unexpected SQLite type"),
                };
                assert_eq!(rc, ffi::SQLITE_OK);
            }
            let rc = ffi::sqlite3_step(st);
            let result = if select && rc == ffi::SQLITE_ROW {
                let ptr = ffi::sqlite3_column_text(st, 0);
                assert!(!ptr.is_null());
                let n = ffi::sqlite3_column_bytes(st, 0);
                let bytes = std::slice::from_raw_parts(ptr, n as usize);
                Some(std::str::from_utf8(bytes).unwrap().to_owned())
            } else {
                assert_eq!(rc, ffi::SQLITE_DONE, "stepping {sql}");
                None
            };
            let changes = ffi::sqlite3_changes(handle) as usize;
            assert_eq!(ffi::sqlite3_reset(st), ffi::SQLITE_OK);
            assert_eq!(ffi::sqlite3_clear_bindings(st), ffi::SQLITE_OK);
            (changes, result)
        }
    })
}

pub(super) fn execute(db: &Connection, sql: &'static str, args: &[ValueRef<'_>]) -> usize {
    run(db, sql, args, false).0
}
pub(super) fn binding(db: &Connection, sql: &'static str, id: &str) -> Option<String> {
    run(db, sql, params![id], true).1
}
