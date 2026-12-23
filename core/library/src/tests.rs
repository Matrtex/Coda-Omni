// 在独立临时目录验证跨语言调用、元数据缓存、增量更新和短词检索。

use super::*;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "coda-library-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn request(&self, mut request: Value) -> Value {
        request["db"] = json!(self.0.join("曲库.sqlite3"));
        let input = CString::new(request.to_string()).unwrap();
        let ptr = unsafe { coda_library_v1(input.as_ptr()) };
        assert!(!ptr.is_null(), "{request}");
        let output = unsafe { CStr::from_ptr(ptr).to_bytes() };
        let response = serde_json::from_slice(output).unwrap();
        unsafe { coda_library_free(ptr) };
        response
    }

    fn search(&self, query: &str) -> Vec<Value> {
        self.request(json!({"op": "search", "query": query}))["tracks"]
            .as_array()
            .unwrap()
            .clone()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn chunk(name: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut bytes = name.to_vec();
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        bytes.push(0);
    }
    bytes
}

fn wav(title: &str) -> Vec<u8> {
    let mut body = b"WAVE".to_vec();
    body.extend(chunk(
        b"fmt ",
        &[1, 0, 1, 0, 64, 31, 0, 0, 64, 31, 0, 0, 1, 0, 8, 0],
    ));
    let mut info = b"INFO".to_vec();
    info.extend(chunk(b"INAM", format!("{title}\0").as_bytes()));
    info.extend(chunk(b"IART", b"Coda Artist\0"));
    info.extend(chunk(b"IPRD", b"Glass Album\0"));
    body.extend(chunk(b"LIST", &info));
    body.extend(chunk(b"data", &[128; 8000]));
    chunk(b"RIFF", &body)
}

#[test]
fn tags_and_index_change_only_when_needed() {
    let dir = Fixture::new();
    let path = dir.0.join("原文件.WAV");
    fs::write(&path, wav("Signal")).unwrap();
    let request = json!({"op":"import", "files":[{"path":path, "id":"win-legacy"}, {"path":path}]});
    let first = dir.request(request.clone());
    assert_eq!(first["unchanged"], 1);
    assert_eq!(first["newItems"], json!([0]));
    let track = &first["tracks"][0];
    assert_eq!(track["title"], "Signal");
    assert_eq!(track["artistText"], "Coda Artist");
    assert_eq!(track["albumName"], "Glass Album");
    assert_eq!(track["durationMs"], 1000);
    assert_eq!(track["id"], "win-legacy");
    assert_eq!(dir.search("GLASS ALb").len(), 1);
    assert_eq!(dir.search("Da Ar").len(), 1);

    let repeat = dir.request(request);
    assert_eq!(repeat["unchanged"], 2);
    assert_eq!(repeat["tracks"], json!([]));
    let previous = path.metadata().unwrap().modified().unwrap();
    fs::write(&path, wav("Sunset")).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(previous + std::time::Duration::from_secs(5))
        .unwrap();
    let same_size = dir.request(json!({"op":"refresh"}));
    assert_eq!(same_size["tracks"][0]["title"], "Sunset");
    assert!(dir.search("Signal").is_empty());
    let lrc = path.with_extension("lrc");
    fs::write(&lrc, "[00:01]歌词").unwrap();
    let changed = dir.request(json!({"op":"refresh"}));
    assert_eq!(changed["newItems"], json!([]));
    assert_eq!(changed["tracks"][0]["localLrcPath"], json!(lrc));
    assert_eq!(changed["tracks"][0]["id"], "win-legacy");
    fs::remove_file(lrc).unwrap();
    let changed = dir.request(json!({"op":"refresh"}));
    assert!(changed["tracks"][0]["localLrcPath"].is_null());

    fs::write(&path, wav("Second title")).unwrap();
    let changed = dir.request(json!({"op":"refresh"}));
    assert_eq!(changed["tracks"][0]["id"], "win-legacy");
    assert!(dir.search("Sunset").is_empty());
    assert_eq!(dir.search("econd t").len(), 1);
    fs::remove_file(path).unwrap();
    assert_eq!(dir.request(json!({"op":"refresh"}))["skipped"], 1);
    assert_eq!(dir.search("second").len(), 1);
}

#[test]
fn filename_fallback_and_literal_search() {
    let dir = Fixture::new();
    let path = dir.0.join("蓝鲸 - 夜色里的100%_Live.FLAC");
    fs::write(&path, b"").unwrap();
    let invalid = dir.0.join("不能导入.txt");
    fs::write(&invalid, b"").unwrap();
    let batch = dir.request(json!({"op":"import","files":[
        {"path":path}, {"path":invalid}, {"path":dir.0.join("不存在.mp3")}
    ]}));
    assert_eq!(batch["skipped"], 2);
    assert_eq!(batch["tracks"][0]["title"], "夜色里的100%_Live");
    assert_eq!(batch["tracks"][0]["artistText"], "蓝鲸");
    for needle in ["鲸", "夜色", "夜色里", "100%_", "%_", "lIVE"] {
        assert_eq!(dir.search(needle).len(), 1, "{needle}");
    }
    for needle in [" ", "abc", "%a", "x\" OR *", "1' OR '1'='1"] {
        assert!(dir.search(needle).is_empty(), "{needle}");
    }
}

#[test]
fn keyset_paging_is_stable_during_additions() {
    let dir = Fixture::new();
    let mut files = vec![];
    for n in 0..257 {
        let path = dir.0.join(format!("曲目{n}.mp3"));
        fs::write(&path, b"").unwrap();
        files.push(json!({"path":path}));
    }
    dir.request(json!({"op":"import","files":files}));
    let page = dir.request(json!({"op":"page"}));
    assert_eq!(page["tracks"].as_array().unwrap().len(), 256);
    let extra = dir.0.join("曲目-extra.ogg");
    fs::write(&extra, b"").unwrap();
    dir.request(json!({"op":"import", "files":[{"path":extra}]}));
    let last = dir.request(json!({"op":"page","cursor":page["cursor"]}));
    assert_eq!(last["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(last["tracks"][0]["title"], "曲目0");
    assert!(last["cursor"].is_null());
    let check = dir.request(json!({"op":"refresh"}));
    assert_eq!(check["unchanged"], 256);
    let rest = dir.request(json!({"op":"refresh","cursor":check["cursor"]}));
    assert_eq!(rest["unchanged"], 2);
    assert_eq!(dir.search("曲目").len(), 200);
}

#[test]
fn invalid_ffi_input_never_crosses_the_boundary() {
    assert!(unsafe { coda_library_v1(std::ptr::null()) }.is_null());
    let invalid = CString::new("{").unwrap();
    assert!(unsafe { coda_library_v1(invalid.as_ptr()) }.is_null());
    unsafe { coda_library_free(std::ptr::null_mut()) };
}
