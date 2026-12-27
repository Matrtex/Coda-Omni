// 自制 LX 2.0 脚本验证注册边界、宿主隔离、音质映射和播放票据撤销。
use coda_bridge::http::{create_router, BridgeState};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, time::Duration};

struct Fixture {
    path: PathBuf,
    base: String,
    task: tokio::task::JoinHandle<()>,
    client: reqwest::Client,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
        let _ = fs::remove_dir_all(&self.path);
    }
}
impl Fixture {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!("coda-lx-{}", uuid::Uuid::new_v4()));
        let state = BridgeState::new_without_builtins(path.clone()).unwrap();
        let app = create_router(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(14))
            .build()
            .unwrap();
        Self {
            path,
            base,
            task,
            client,
        }
    }
    async fn post(&self, api: &str, body: Value) -> (u16, Value) {
        let r = self
            .client
            .post(format!("{}/api/{api}", self.base))
            .json(&body)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap())
    }
    async fn install(&self, code: &str) -> Value {
        let (status, r) = self.post("lx-sources", json!({"code":code})).await;
        assert_eq!(status, 200, "{r}");
        r["source"].clone()
    }
}

const SCRIPT: &str = r#"/** @name 纯测试 */
const {on, send, EVENT_NAMES, utils} = globalThis.lx;
if (lx.version !== '2.0.0' || lx.env !== 'desktop' || lx.currentScriptInfo.name !== '纯测试') throw Error();
if (utils.buffer.bufToString(utils.buffer.from('hello'), 'hex') !== '68656c6c6f') throw Error();
send(EVENT_NAMES.inited, {sources:{
  tx:{type:'music',actions:['musicUrl'],qualitys:['flac24bit','flac','320k','192k','128k']},
  wrong:{type:'music',actions:['pic'],qualitys:['320k']},
  empty:{actions:['musicUrl'],qualitys:['not-a-tier']}
}});
setTimeout(() => on(EVENT_NAMES.request, async ({source,action,info}) => {
  if (action !== 'musicUrl' || source !== 'tx' || info.musicInfo.token || info.musicInfo.headers) throw Error();
  if (info.musicInfo.id === 'invalid') return 'http://127.0.0.1:4318/api/health';
  if (info.musicInfo.id === 'degrade' && info.type !== '320k') throw Error();
  return {url:'https://audio.invalid/' + info.musicInfo.songmid + '/' + info.type};
}), 5);
"#;

#[tokio::test]
async fn lx_registration_quality_metadata_and_revocation() {
    let f = Fixture::new().await;
    let a = f.install(SCRIPT).await;
    assert_eq!(a["supportedPlatforms"], json!(["tx"]));
    assert_eq!(a["id"], f.install(SCRIPT).await["id"]);
    let mut ticket = String::new();
    for (q, code) in [
        ("hires", "flac24bit"),
        ("lossless", "flac"),
        ("higher", "192k"),
        ("standard", "128k"),
        ("exhigh", "320k"),
        ("flac", "flac"),
    ] {
        let (_, r) = f
            .post(
                "playback/resolve",
                json!({"song":{"sourceId":"unmapped","id":"42","data":{
            "songmid":"mid","lxSource":"tx","token":"private","headers":{"Authorization":"private"}
        }},"quality":q,"allowQualityDowngrade":false}),
            )
            .await;
        assert_eq!(
            r["audio"]["url"],
            format!("https://audio.invalid/mid/{code}"),
            "{r}"
        );
        assert_eq!(r["audio"]["quality"], q);
        ticket = r["audio"]["proxiedUrl"].as_str().unwrap().into();
    }
    let (_, r) = f
        .post(
            "playback/resolve",
            json!({"song":{"sourceId":"qqmusic","id":"degrade"},"quality":"hires"}),
        )
        .await;
    assert_eq!(r["audio"]["quality"], "exhigh");
    for (source, id) in [
        ("wrong", "42"),
        ("empty", "42"),
        ("tx", "invalid"),
        ("tx", "degrade"),
    ] {
        let (status,r) = f.post("playback/resolve",json!({"song":{"sourceId":source,"id":id},"quality":"hires","allowQualityDowngrade":false})).await;
        assert_ne!(status, 200, "{r}");
        assert!(r["audio"].is_null());
    }
    f.client
        .patch(format!(
            "{}/api/lx-sources/{}",
            f.base,
            a["id"].as_str().unwrap()
        ))
        .json(&json!({"enabled":false}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let revoked = f
        .client
        .get(format!("{}{ticket}", f.base))
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), 404);
}

#[tokio::test]
async fn lx_denies_other_host_ops_and_loopback_without_persisting_bad_sources() {
    let f = Fixture::new().await;
    for body in [
        json!({"code":" "}),
        json!({"code":"1".repeat((2<<20)+1)}),
        json!({"code":"throw Error('sensitive')"}),
        json!({"code":"let = ;"}),
        json!({"code":"lx.on('request',()=>{});lx.send('inited',{sources:{a:{actions:['pic']}}});"}),
        json!({"url":"https://127.0.0.1/x?key=sensitive"}),
        json!({"url":"https://user:sensitive@host.invalid/"}),
        json!({"url":"file:///secret"}),
        json!({"url":"https://[::1]/"}),
        json!({"url":"http://example.invalid/x.js"}),
    ] {
        let (status, r) = f.post("lx-sources", body).await;
        assert_eq!(status, 400);
        assert!(!r.to_string().contains("sensitive"));
    }
    assert_eq!(fs::read_dir(f.path.join("lx-sources")).unwrap().count(), 0);
    let checks = r#"
for (const op of ['read_module','storage_set','secrets_get','cookie_get','register_source','lx_inited']) {
  if (!JSON.parse(__host_sync(op,'{}')).__err) throw Error(op);
}
return (async () => {
  if (!JSON.parse(await __host_async('qplug_http','{}')).__err) throw Error();
  await new Promise((resolve,reject) => lx.request('http://127.0.0.1:1/',{},e => e && e.code==='permission' ? resolve() : reject()));
  lx.send('inited',{sources:{lab:{actions:['musicUrl'],qualities:['flac']}}});
  lx.on('request',()=> 'https://audio.invalid/file');
})();
"#;
    assert_eq!(
        f.install(checks).await["supportedPlatforms"],
        json!(["lab"])
    );
}

#[tokio::test]
async fn lx_interrupts_sync_loops_and_times_out_missing_handler() {
    let a = Fixture::new().await;
    let b = Fixture::new().await;
    let (busy, missing) = tokio::join!(
        a.post("lx-sources", json!({"code":"while(true) {}"})),
        b.post(
            "lx-sources",
            json!({"code":"lx.send('inited',{sources:{}});"})
        )
    );
    for (status, r) in [busy, missing] {
        assert_eq!(status, 400);
        assert!(r["error"].as_str().unwrap().contains("超时"), "{r}");
    }
    a.install(SCRIPT).await;
    b.install(SCRIPT).await;
}

#[tokio::test]
async fn lx_bad_registry_does_not_break_other_plugins_or_overwrite_files() {
    let f = Fixture::new().await;
    let file = f.path.join("lx-registry.json");
    fs::write(&file, b"corrupt").unwrap();
    let state = BridgeState::new_without_builtins(f.path.clone()).unwrap();
    assert!(state.lx_manager.install_script(SCRIPT, None).await.is_err());
    assert_eq!(fs::read(file).unwrap(), b"corrupt");
}

#[tokio::test]
async fn lx_request_timeout_releases_actor_and_allows_reenable() {
    let f = Fixture::new().await;
    let source = f.install("lx.on('request', () => new Promise(() => {})); lx.send('inited',{sources:{lab:{actions:['musicUrl'],qualitys:['320k']}}});").await;
    let (status, r) = f
        .post(
            "playback/resolve",
            json!({"song":{"id":"a","sourceId":"lab"},"quality":"exhigh"}),
        )
        .await;
    assert_eq!(status, 502, "{r}");
    assert!(r["error"].as_str().unwrap().contains("超时"));
    let path = format!(
        "{}/api/lx-sources/{}",
        f.base,
        source["id"].as_str().unwrap()
    );
    for enabled in [false, true] {
        f.client
            .patch(&path)
            .json(&json!({"enabled":enabled}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }
}
