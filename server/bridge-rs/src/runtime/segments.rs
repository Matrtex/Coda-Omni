// 受限分段票据与单槽调度，前台定位优先，后台拉取不占用脚本执行队列。
use super::{host_ops::SandboxState, js_runtime::CallCancel, native_addon};
use crate::{
    domain::session_scope::Scope,
    http::{media_blob::serve_blob_response, BridgeState},
};
use axum::{
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, Method, Request, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path as FilePath, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};
use tokio::sync::Notify;

#[cfg(test)]
#[path = "segment_tests.rs"]
mod tests;
#[path = "fragment_clock.rs"]
mod clock;
use clock::{Clock, Timeline};
#[path = "stream_work.rs"]
mod work;
pub(super) use work::{dispatch, module_id, Opened, Workspace};

const IDLE: Duration = Duration::from_secs(300);
const PREFIX: &str = "/api/proxy/stream/";
const INDEX: &str = "/index.m3u8";
type Error = (&'static str, String);
fn invalid() -> Error {
    ("invalid-stream", "无效的分段描述或文件".into())
}

#[derive(Default)]
pub(crate) struct Streams {
    tickets: Mutex<HashMap<String, Weak<Stream>>>,
    warming: tokio::sync::Mutex<()>,
}

impl Streams {
    fn lookup(&self, ticket: &str) -> Option<Arc<Stream>> {
        let stream = self.tickets.lock().ok()?.get(ticket)?.upgrade()?;
        if stream.cancel.is_cancelled() || stream.scope.get().is_some_and(|s| !s.current()) {
            stream.cancel.trigger();
            return None;
        }
        Some(stream)
    }
    fn by_url(&self, owner: &str, url: &str) -> Option<Arc<Stream>> {
        self.lookup(url.strip_prefix(PREFIX)?.strip_suffix(INDEX)?)
            .filter(|s| s.state.plugin_id == owner)
    }
    pub(crate) fn owns(&self, owner: &str, url: &str) -> bool {
        self.by_url(owner, url).is_some()
    }
    pub(crate) fn bind(&self, owner: &str, url: &str, scope: Scope) -> bool {
        self.by_url(owner, url).is_some_and(|s| {
            if s.scope.set(scope).is_err() {
                return false;
            }
            s.changed.notify_one();
            true
        })
    }
    pub(crate) fn authorized(&self, req: &Request<Body>) -> bool {
        let Some((ticket, part)) = req
            .uri()
            .path()
            .strip_prefix(PREFIX)
            .and_then(|u| u.split_once('/'))
        else {
            return false;
        };
        req.uri().query().is_none()
            && (matches!(*req.method(), Method::GET | Method::HEAD)
                || (*req.method() == Method::DELETE && part == "index.m3u8"))
            && self.lookup(ticket).is_some_and(|s| s.scope.get().is_some())
    }
    pub(crate) fn stop_plugin(&self, id: &str) {
        if let Ok(map) = self.tickets.lock() {
            for s in map
                .values()
                .filter_map(Weak::upgrade)
                .filter(|s| s.state.plugin_id == id)
            {
                s.cancel.trigger();
            }
        }
    }
}

fn plain(path: &FilePath, dir: bool) -> Result<u64, Error> {
    let meta = fs::symlink_metadata(path).map_err(|_| invalid())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(invalid());
        }
    }
    if meta.is_symlink()
        || (if dir {
            !meta.is_dir()
        } else {
            !meta.is_file() || !(1..=64 * 1024 * 1024).contains(&meta.len())
        })
    {
        return Err(invalid());
    }
    Ok(meta.len())
}
fn directory(root: &FilePath, id: &str) -> Result<PathBuf, Error> {
    if !(1..=96).contains(&id.len())
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(invalid());
    }
    plain(root.parent().ok_or_else(invalid)?, true)?;
    plain(root, true)?;
    let dir = root.join(id);
    plain(&dir, true)?;
    if dir.canonicalize().map_err(|_| invalid())? != dir {
        return Err(invalid());
    }
    Ok(dir)
}
fn filename(index: Option<usize>) -> String {
    index
        .map(|i| format!("seg_{i}.m4s"))
        .unwrap_or_else(|| "init.mp4".into())
}
fn checked(
    root: &FilePath,
    id: &str,
    index: Option<usize>,
    reported: Option<&Value>,
) -> Result<PathBuf, Error> {
    let name = filename(index);
    if reported.is_some_and(|p| p != &format!("{id}/{name}")) {
        return Err(invalid());
    }
    let path = directory(root, id)?.join(name);
    plain(&path, false)?;
    if path.canonicalize().map_err(|_| invalid())? != path {
        return Err(invalid());
    }
    Ok(path)
}

struct Queue {
    ready: Vec<bool>,
    urgent: VecDeque<usize>,
    failed: Vec<bool>,
    touched: Instant,
    bytes: u64,
}
struct Stream {
    state: Arc<SandboxState>,
    scope: OnceLock<Scope>,
    cancel: Arc<CallCancel>,
    work: Arc<Workspace>,
    id: String,
    module: String,
    timeline: Mutex<Timeline>,
    trial: bool,
    queue: Mutex<Queue>,
    changed: Notify,
}

fn playlist(d: &Value, root: &FilePath, id: &str) -> Result<(Timeline, Vec<bool>), Error> {
    if d["ok"] != true || d["format"] != "fmp4-hls" || d["mimeType"] != "audio/mp4" {
        return Err(invalid());
    }
    let rows = d["segments"]
        .as_array()
        .filter(|r| (1..=4096).contains(&r.len()))
        .ok_or_else(invalid)?;
    for field in ["quality", "actualQuality", "codec"] {
        if d.get(field).is_some_and(|v| !v.is_string()) {
            return Err(invalid());
        }
    }
    for field in ["sampleRateHz", "bitDepth"] {
        if d.get(field).is_some_and(|v| v.as_u64().unwrap_or(0) == 0) {
            return Err(invalid());
        }
    }
    if d.get("bitrateKbps")
        .is_some_and(|v| v.as_f64().unwrap_or(0.) <= 0.)
        || d.get("isTrial").is_some_and(|v| !v.is_boolean())
    {
        return Err(invalid());
    }
    let clock = Clock::read(&checked(root, id, None, Some(&d["initPath"]))?);
    let mut ready = Vec::new();
    let mut durations = Vec::new();
    let mut total = 0.0;
    for (i, row) in rows.iter().enumerate() {
        let t = row["durationSec"]
            .as_f64()
            .filter(|t| *t > 0. && *t <= 600.)
            .ok_or_else(invalid)?;
        let done = row["ready"].as_bool().ok_or_else(invalid)?;
        if row["index"] != i || (i == 0 && !done) || (!done && row.get("path").is_some()) {
            return Err(invalid());
        }
        let mut value = t;
        if done {
            let path = checked(root, id, Some(i), Some(&row["path"]))?;
            if let Some(c) = clock {
                value = c.measure(&path, t).ok_or_else(invalid)?;
            }
        }
        ready.push(done);
        total += t;
        durations.push(value);
    }
    let duration = d["totalDurationSec"].as_f64().ok_or_else(invalid)?;
    if duration <= 0. || (duration - total).abs() > 0.001 {
        return Err(invalid());
    }
    Ok((Timeline { clock, durations }, ready))
}

pub(super) async fn publish(
    state: Arc<SandboxState>,
    args: Value,
    cancel: Option<Arc<CallCancel>>,
) -> Result<Value, Error> {
    native_addon::resolve_and_verify_addon(&state, true)?;
    let store = state.media_blobs.as_ref().ok_or_else(invalid)?;
    let token = cancel.ok_or_else(invalid)?;
    let d = &args["descriptor"];
    let id = d["streamId"].as_str().ok_or_else(invalid)?.to_owned();
    let module = module_id(&args)?.to_owned();
    let workspace = {
        let pending = token.pending.lock().map_err(|_| invalid())?;
        let opened = pending.as_ref().ok_or_else(invalid)?;
        if opened.id != id
            || opened.module != module
            || !Arc::ptr_eq(&opened.state, &state)
            || opened.trial && d["isTrial"] != true
        {
            return Err(invalid());
        }
        opened.work.clone()
    };
    let root = workspace.path.clone();
    let (timeline, ready) = playlist(d, &root, &id)?;
    let mut bytes = plain(&checked(&root, &id, None, None)?, false)?;
    for (index, done) in ready.iter().enumerate() {
        if *done {
            bytes += plain(&checked(&root, &id, Some(index), None)?, false)?;
        }
    }
    if bytes > crate::http::media_blob::MAX_SINGLE_BLOB_BYTES {
        return Err(invalid());
    }
    let ticket = uuid::Uuid::new_v4().simple().to_string();
    let url = format!("{PREFIX}{ticket}{INDEX}");
    let mut receipt = json!({"url":url,"format":"fmp4-hls","mimeType":"audio/mp4","totalDurationSec":d["totalDurationSec"]});
    for field in [
        "quality",
        "actualQuality",
        "bitrateKbps",
        "sampleRateHz",
        "bitDepth",
        "codec",
        "isTrial",
    ] {
        if let Some(v) = d.get(field) {
            receipt[field] = v.clone();
        }
    }
    let s = Arc::new(Stream {
        state: state.clone(),
        scope: OnceLock::new(),
        cancel: Arc::new(CallCancel::new()),
        work: workspace,
        id,
        module,
        timeline: Mutex::new(timeline),
        trial: d["isTrial"] == true,
        queue: Mutex::new(Queue {
            failed: vec![false; ready.len()],
            ready,
            urgent: VecDeque::new(),
            touched: Instant::now(),
            bytes,
        }),
        changed: Notify::new(),
    });
    {
        let mut map = store.streams.tickets.lock().map_err(|_| invalid())?;
        if map
            .values()
            .filter_map(Weak::upgrade)
            .any(|other| other.state.plugin_id == state.plugin_id && other.id == s.id)
            || map.len() >= 64
        {
            return Err(invalid());
        }
        let mut opened = token
            .pending
            .lock()
            .map_err(|_| invalid())?
            .take()
            .ok_or_else(invalid)?;
        if !Arc::ptr_eq(&s.work, &opened.work) || token.is_cancelled() {
            return Err(invalid());
        }
        opened.transferred = true;
        map.insert(ticket.clone(), Arc::downgrade(&s));
    }
    state
        .network
        .run_io(async move {
            tokio::spawn(s.run(ticket));
        })
        .await
        .map_err(|_| invalid())?;
    Ok(receipt)
}

impl Stream {
    async fn call(&self, index: Option<usize>) -> Result<Value, Error> {
        let mut params = json!({"streamId":self.id});
        let method = if let Some(i) = index {
            params["index"] = json!(i);
            "stream_fetch_segment"
        } else {
            "stream_close"
        };
        let timeout = if index.is_some() { 15_000 } else { 2_000 };
        let args = json!({
            "moduleId": self.module, "method": method, "params": params, "timeoutMs": timeout
        });
        native_addon::handle_native_call(
            self.state.clone(),
            args,
            index.map(|_| self.cancel.clone()),
            Some(self.work.clone()),
            false,
        )
        .await
    }
    async fn run(self: Arc<Self>, ticket: String) {
        // 发布和会话绑定之间不提前拉片，未交付的候选及时撤销。
        if self.scope.get().is_none() {
            tokio::select! {
                _ = self.cancel.cancelled() => {},
                _ = self.changed.notified() => {},
                _ = tokio::time::sleep(Duration::from_secs(15)) => {}
            }
            if self.scope.get().is_none() {
                self.cancel.trigger();
            }
        }
        let mut next = 0;
        loop {
            let wake = self.changed.notified();
            if self.cancel.is_cancelled() || self.scope.get().is_some_and(|s| !s.current()) {
                break;
            }
            let (job, remaining) = {
                let Ok(mut q) = self.queue.lock() else { break };
                while next < q.ready.len() && (q.ready[next] || q.failed[next]) {
                    next += 1;
                }
                let job = q
                    .urgent
                    .pop_front()
                    .or_else(|| (next < q.ready.len()).then_some(next));
                (job, IDLE.saturating_sub(q.touched.elapsed()))
            };
            if remaining.is_zero() {
                break;
            }
            if let Some(i) = job {
                let result = self.call(Some(i)).await;
                if matches!(result, Err(("native-queue-timeout", _))) {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    continue;
                }
                if self.cancel.is_cancelled() || self.scope.get().is_some_and(|s| !s.current()) {
                    break;
                }
                let size = result.ok().filter(|v| v["ok"] == true).and_then(|v| {
                    let path =
                        checked(&self.work.path, &self.id, Some(i), Some(&v["path"])).ok()?;
                    let bytes = plain(&path, false).ok()?;
                    if v.get("bytes").is_some_and(|n| n.as_u64() != Some(bytes)) { return None; }
                    let mut timeline = self.timeline.lock().ok()?;
                    if let Some(clock) = timeline.clock {
                        timeline.durations[i] = clock.measure(&path, timeline.durations[i])?;
                    }
                    Some(bytes)
                });
                if let Ok(mut q) = self.queue.lock() {
                    q.bytes += size.unwrap_or_default();
                    if q.bytes > crate::http::media_blob::MAX_SINGLE_BLOB_BYTES {
                        break;
                    }
                    let ok = size.is_some();
                    q.ready[i] = ok;
                    q.failed[i] = !ok;
                    q.urgent.retain(|j| *j != i);
                }
                self.changed.notify_waiters();
                tokio::task::yield_now().await;
            } else {
                tokio::select! {_ = self.cancel.cancelled()=>break,_=wake=>{},_=tokio::time::sleep(remaining)=>{}}
            }
        }
        self.cancel.trigger();
        self.changed.notify_waiters();
        let _ = self.call(None).await;
        if let Some(store) = &self.state.media_blobs {
            if let Ok(mut map) = store.streams.tickets.lock() {
                map.remove(&ticket);
            }
        }
    }

    async fn wait(&self, index: Option<usize>) -> Result<(), StatusCode> {
        loop {
            let wake = self.changed.notified();
            if self.cancel.is_cancelled() || self.scope.get().is_some_and(|s| !s.current()) {
                return Err(StatusCode::GONE);
            }
            {
                let mut q = self
                    .queue
                    .lock()
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if let Some(i) = index {
                    if *q.ready.get(i).ok_or(StatusCode::NOT_FOUND)? {
                        return Ok(());
                    }
                    if q.failed[i] {
                        return Err(StatusCode::BAD_GATEWAY);
                    }
                    if !q.urgent.contains(&i) {
                        q.urgent.push_front(i);
                    }
                } else if q.ready.iter().all(|b| *b) {
                    return Ok(());
                } else if q.failed.contains(&true) {
                    return Err(StatusCode::BAD_GATEWAY);
                }
            }
            wake.await;
        }
    }
}

pub(crate) async fn serve(
    State(st): State<Arc<BridgeState>>,
    Path((ticket, part)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let s = st
        .media_blobs
        .streams
        .lookup(&ticket)
        .filter(|s| s.scope.get().is_some())
        .ok_or(StatusCode::NOT_FOUND)?;
    if let Ok(mut q) = s.queue.lock() {
        q.touched = Instant::now();
    }
    let head = method == Method::HEAD;
    if part == "index.m3u8" {
        return Ok((
            [
                ("content-type", "application/x-mpegURL"),
                ("cache-control", "no-store"),
            ],
            s.timeline.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?.playlist(),
        )
            .into_response());
    }
    if part == "archive.mp4" {
        if s.trial {
            return Err(StatusCode::FORBIDDEN);
        }
        s.wait(None).await?;
        return archive(&s, head);
    }
    let index = if part == "init.mp4" {
        None
    } else {
        let i = part
            .strip_prefix("seg/")
            .and_then(|x| x.strip_suffix(".m4s"))
            .and_then(|x| x.parse::<usize>().ok())
            .ok_or(StatusCode::NOT_FOUND)?;
        s.wait(Some(i)).await?;
        Some(i)
    };
    let path = checked(&s.work.path, &s.id, index, None).map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(serve_blob_response(&path, "audio/mp4", &headers, head).await)
}

fn archive(s: &Stream, head: bool) -> Result<Response, StatusCode> {
    let count = s
        .queue
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ready
        .len();
    let mut paths = VecDeque::new();
    let mut len = 0;
    for index in std::iter::once(None).chain((0..count).map(Some)) {
        let path = checked(&s.work.path, &s.id, index, None).map_err(|_| StatusCode::GONE)?;
        len += plain(&path, false).map_err(|_| StatusCode::GONE)?;
        if len > crate::http::media_blob::MAX_SINGLE_BLOB_BYTES {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        paths.push_back(index);
    }
    let state = (
        paths,
        s.work.clone(),
        s.id.clone(),
        s.cancel.clone(),
        s.scope.get().cloned(),
    );
    let chunks = futures_util::stream::try_unfold(state, |mut state| async move {
        let Some(index) = state.0.pop_front() else {
            return Ok::<_, std::io::Error>(None);
        };
        if state.3.is_cancelled() || !state.4.as_ref().is_some_and(Scope::current) {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        let path = checked(&state.1.path, &state.2, index, None)
            .map_err(|_| std::io::ErrorKind::PermissionDenied)?;
        let bytes = tokio::fs::read(path).await?;
        Ok(Some((bytes, state)))
    });
    Response::builder()
        .header("content-type", "audio/mp4")
        .header("content-length", len)
        .header("cache-control", "no-store")
        .body(if head {
            Body::empty()
        } else {
            Body::from_stream(chunks)
        })
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

pub(crate) async fn close(
    State(st): State<Arc<BridgeState>>,
    Path((ticket, part)): Path<(String, String)>,
) -> StatusCode {
    if part != "index.m3u8" {
        return StatusCode::NOT_FOUND;
    }
    if let Some(s) = st.media_blobs.streams.lookup(&ticket) {
        s.cancel.trigger();
    }
    StatusCode::NO_CONTENT
}

pub(crate) async fn prefetch(
    State(st): State<Arc<BridgeState>>,
    Json(req): Json<Value>,
) -> Json<Value> {
    let Some(id) = req["song"]["sourceId"].as_str() else {
        return Json(json!({"prefetched":false}));
    };
    let Ok(_guard) = st.media_blobs.streams.warming.try_lock() else {
        return Json(json!({"prefetched":false}));
    };
    let call = st.plugin_manager.invoke_capability(
        id,
        "playback.audio@1",
        "prefetchTrack",
        std::slice::from_ref(&req),
    );
    let ok = matches!(tokio::time::timeout(Duration::from_millis(1500),call).await,Ok(Ok(v)) if v == true || v.is_null());
    Json(json!({"prefetched":ok}))
}
