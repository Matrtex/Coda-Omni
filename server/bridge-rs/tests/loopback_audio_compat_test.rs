// 验证受控 127.0.0.1 本机解码流白名单放行、SSRF 阻断边界以及 ALAC 置灰保留策略。

use axum::http::HeaderMap;
use coda_bridge::http::proxy::{stream_proxy, ProxyTicketStore};
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::cookie_jar::{
    hosts_allow_loopback_ip, is_controlled_loopback_stream_url, is_safe_plugin_audio_url,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Cursor, Write};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, opts).expect("start_file");
            zip.write_all(content.as_bytes()).expect("write_all");
        }
        zip.finish().expect("finish");
    }
    cursor.into_inner()
}

#[test]
fn loopback_allowlist_checks_are_strict() {
    assert!(hosts_allow_loopback_ip(&["127.0.0.1".into()]));
    assert!(hosts_allow_loopback_ip(&["example.com".into(), " 127.0.0.1 ".into()]));
    assert!(!hosts_allow_loopback_ip(&["*".into()]));
    assert!(!hosts_allow_loopback_ip(&["localhost".into()]));
    assert!(!hosts_allow_loopback_ip(&["127.0.0.2".into()]));

    assert!(is_controlled_loopback_stream_url("http://127.0.0.1:48100/api/local/audio/stream/tok"));
    assert!(!is_controlled_loopback_stream_url("http://127.0.0.1:48100/api/proxy/audio?ticket=abc"));
    assert!(!is_controlled_loopback_stream_url("http://127.0.0.1/no-port"));
    assert!(!is_controlled_loopback_stream_url("http://user@127.0.0.1:48100/stream"));
    assert!(!is_controlled_loopback_stream_url("http://127.0.0.2:48100/stream"));
    assert!(!is_controlled_loopback_stream_url("http://localhost:48100/stream"));
    assert!(!is_controlled_loopback_stream_url("http://169.254.169.254/latest/meta-data/"));

    assert!(is_safe_plugin_audio_url("http://127.0.0.1:48100/stream/1", true));
    assert!(!is_safe_plugin_audio_url("http://127.0.0.1:48100/stream/1", false));
    assert!(!is_safe_plugin_audio_url("http://10.0.0.1:48100/stream/1", true));
}

#[tokio::test]
async fn proxy_allows_only_ticketed_loopback_audio_and_blocks_raw_query_or_image() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 512];
        let _ = sock.read(&mut buf).await;
        let body = b"ftypM4A ";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = sock.write_all(resp.as_bytes()).await;
        let _ = sock.write_all(body).await;
    });

    let url = format!("http://127.0.0.1:{port}/api/local/audio/stream/tok1");
    let tickets = ProxyTicketStore::default();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. 裸 url= 查询必须拦截。
    let raw_res = stream_proxy(&client, &tickets, &HeaderMap::new(), Some(&url), None, None, false).await;
    assert_eq!(raw_res.status().as_u16(), 400);

    // 2. 未授予回环权限的票据必须拦截。
    let denied_ticket = tickets.issue(url.clone(), HashMap::new());
    let denied_res = stream_proxy(&client, &tickets, &HeaderMap::new(), None, None, Some(&denied_ticket), false).await;
    assert_eq!(denied_res.status().as_u16(), 400);

    // 3. 图片代理即使持有回环音频票据也必须拦截。
    let allowed_ticket = tickets.issue_audio_ticket(url.clone(), HashMap::new(), true);
    let img_res = stream_proxy(&client, &tickets, &HeaderMap::new(), None, None, Some(&allowed_ticket), true).await;
    assert_eq!(img_res.status().as_u16(), 400);

    // 4. 受控音频票据放行并返回 audio/mp4 音频流。
    let ok_res = stream_proxy(&client, &tickets, &HeaderMap::new(), None, None, Some(&allowed_ticket), false).await;
    assert_eq!(ok_res.status().as_u16(), 200);
    assert_eq!(ok_res.headers().get("content-type").unwrap().to_str().unwrap(), "audio/mp4");
    let bytes = axum::body::to_bytes(ok_res.into_body(), 1024).await.unwrap();
    assert_eq!(bytes.as_ref(), b"ftypM4A ");
    let _ = server.await;
}

#[tokio::test]
async fn end_to_end_plugin_loopback_probe_proxy_and_disabled_alac_preservation() {
    // 模拟本机 Hub 音频流服务：HEAD 立即 200（无 Content-Length），GET 返回 M4A 字节。
    let hub_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hub_port = hub_listener.local_addr().unwrap().port();
    let hub_task = tokio::spawn(async move {
        for _ in 0..4 {
            let Ok((mut sock, _)) = hub_listener.accept().await else { break };
            let mut buf = [0u8; 1024];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            if req.starts_with("HEAD ") {
                let resp = "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nConnection: close\r\n\r\n";
                let _ = sock.write_all(resp.as_bytes()).await;
            } else {
                let payload = b"0123456789abcdef";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.write_all(payload).await;
            }
        }
    });

    let dir = std::env::temp_dir().join(format!("coda-loopback-e2e-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. 声明 127.0.0.1 的插件：动态目录省略 alac 但 profile 含置灰 alac，播放流指向本机 Hub。
    let allowed_manifest = json!({
        "coda": 1, "id": "localhub-ok", "name": "本机测试源", "version": "1.4.0", "main": "main.js",
        "hosts": ["127.0.0.1"],
        "sources": [{
            "id": "localhub-ok", "name": "本机测试源",
            "profile": {
                "defaultQuality": "aac-256",
                "supportsQualitySwitch": true,
                "qualities": [
                    { "id": "alac", "label": "无损 ALAC", "badge": "暂停", "requiresVip": true, "available": false, "selectable": false },
                    { "id": "aac-256", "label": "会员整曲 AAC 256K", "badge": "VIP", "requiresVip": false, "available": true, "selectable": true },
                    { "id": "higher", "label": "官方试听预览", "badge": "预览", "requiresVip": false, "available": true, "selectable": true }
                ]
            }
        }]
    }).to_string();
    let allowed_js = format!(
        r#"module.exports.activate = coda => coda.sources.register({{
            id: 'localhub-ok',
            capabilities: {{ 'playback.audio@1': {{
                getTrackQualities: () => ({{ qualities: [
                    {{ id: 'aac-256', label: '会员整曲 AAC 256K', badge: 'VIP', available: true, selectable: true }},
                    {{ id: 'higher', label: '官方试听预览', badge: '预览', available: true, selectable: true }}
                ], defaultQuality: 'aac-256', supportsQualitySwitch: true }}),
                getAudioSource: (_s, q) => ({{ url: 'http://127.0.0.1:{hub_port}/api/local/audio/stream/ok', quality: q }})
            }} }}
        }});"#
    );
    assert!(client.post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &allowed_manifest), ("main.js", &allowed_js)]))
        .send().await.unwrap().status().is_success());

    // 校验 /api/playback/qualities 保留置灰 ALAC 且 reason 为「暂不可用」。
    let q_res: Value = client.post(format!("{base}/api/playback/qualities"))
        .json(&json!({ "song": { "id": "1", "sourceId": "localhub-ok", "title": "测试曲" } }))
        .send().await.unwrap().json().await.unwrap();
    let qs = q_res["qualities"].as_array().unwrap();
    assert_eq!(qs[0]["id"], "alac");
    assert_eq!(qs[0]["available"], false);
    assert_eq!(qs[0]["selectable"], false);
    assert_eq!(qs[0]["reason"], "暂不可用");
    assert_eq!(qs[1]["id"], "aac-256");
    assert_eq!(q_res["defaultQuality"], "aac-256");

    // 校验 /api/playback/resolve 探针放行并签发可消费的代理票据。
    let p_res: Value = client.post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "1", "sourceId": "localhub-ok", "title": "测试曲", "durationMs": 200000 },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(p_res["status"], "playable");
    let proxied = p_res["audio"]["proxiedUrl"].as_str().unwrap();
    let stream_resp = client.get(format!("{base}{proxied}")).send().await.unwrap();
    assert_eq!(stream_resp.status().as_u16(), 200);
    assert_eq!(stream_resp.bytes().await.unwrap().as_ref(), b"0123456789abcdef");

    // 2. 未声明 127.0.0.1 的插件（即使声明 "*"）返回本机流时必须被探针拒绝。
    let denied_manifest = json!({
        "coda": 1, "id": "localhub-no", "name": "未授权源", "version": "1.0.0", "main": "main.js",
        "hosts": ["*"],
        "sources": [{ "id": "localhub-no", "name": "未授权源" }]
    }).to_string();
    let denied_js = format!(
        r#"module.exports.activate = coda => coda.sources.register({{
            id: 'localhub-no',
            capabilities: {{ 'playback.audio@1': {{
                getAudioSource: (_s, q) => ({{ url: 'http://127.0.0.1:{hub_port}/api/local/audio/stream/no', quality: q }})
            }} }}
        }});"#
    );
    assert!(client.post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &denied_manifest), ("main.js", &denied_js)]))
        .send().await.unwrap().status().is_success());
    let denied_resolve = client.post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "2", "sourceId": "localhub-no", "title": "拦截曲" },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send().await.unwrap();
    assert_eq!(denied_resolve.status().as_u16(), 404);

    server.abort();
    hub_task.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
