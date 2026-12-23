// 本地曲库的版本化 JSON 接口，隔离原生异常与跨语言内存所有权。

mod index;
mod metadata;

use std::ffi::{c_char, CStr, CString};
use std::panic::catch_unwind;

use index::Library;
use serde::Deserialize;

#[derive(Deserialize)]
struct Request {
    db: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum Action {
    Import { files: Vec<Input> },
    Page { cursor: Option<i64> },
    Refresh { cursor: Option<i64> },
    Search { query: String },
}

#[derive(Deserialize)]
struct Input {
    path: String,
    id: Option<String>,
}

fn execute(request: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let Request { db, action } = serde_json::from_slice(request)?;
    let mut library = Library::open(&db)?;
    let batch = match action {
        Action::Import { files } => library.import(files)?,
        Action::Page { cursor } => library.page(cursor)?,
        Action::Refresh { cursor } => library.refresh(cursor)?,
        Action::Search { query } => library.search(&query)?,
    };
    Ok(serde_json::to_vec(&batch)?)
}

/// 接收以零结尾的 UTF-8 请求，失败时返回空指针。
///
/// # Safety
/// 非空请求指针必须在调用期间可读，返回值由调用方交给 coda_library_free 释放。
#[no_mangle]
pub unsafe extern "C" fn coda_library_v1(request: *const c_char) -> *mut c_char {
    if request.is_null() {
        return std::ptr::null_mut();
    }
    catch_unwind(|| {
        let input = unsafe { CStr::from_ptr(request) };
        execute(input.to_bytes())
            .ok()
            .and_then(|json| CString::new(json).ok())
            .map(CString::into_raw)
    })
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

/// 释放一次原生返回的 JSON。
///
/// # Safety
/// 参数须为空指针或本库分配且未释放的返回值。
#[no_mangle]
pub unsafe extern "C" fn coda_library_free(response: *mut c_char) {
    if !response.is_null() {
        drop(unsafe { CString::from_raw(response) });
    }
}

#[cfg(test)]
mod tests;
