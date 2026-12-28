// 验证平台无关的 coda.media 本地音频分块通道、HTTP Range 206 流式回放、跨插件隔离、RSA-OAEP-SHA256/modPow 原语与通用置灰音质保留。

use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const TEST_RSA_PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\n\
MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAtsQsUV8QpqrygsY+2+JC\n\
Q6Fw8/omM71IM2N/R8pPbzbgOl0p78MZGsgPOQ2HSznjD0FPzsH8oO2B5Uftws04\n\
LHb2HJAYlz25+lN5cqfHAfa3fgmC38FfwBkn7l582UtPWZ/wcBOnyCgb3yLcvJrX\n\
yrt8QxHJgvWO23ITrUVYszImbXQ67YGS0YhMrbixRzmo2tpm3JcIBtnHrEUMsT0N\n\
fFdfsZhTT8YbxBvA8FdODgEwx7u/vf3J9qbi4+Kv8cvqyJuleIRSjVXPsIMnoejI\n\
n04APPKIjpMyQdnWlby7rNyQtE4+CV+jcFjqJbE/Xilcvqxt6DirjFCvYeKYl1uH\n\
LwIDAQAB\n\
-----END PUBLIC KEY-----";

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

#[tokio::test]
async fn media_blob_chunked_range_isolation_crypto_and_generic_disabled_tier() {
    let dir = std::env::temp_dir().join(format!("coda-media-blob-e2e-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 插件 A：测试 coda.media 分块写入、publishAudio、RSA-OAEP-SHA256、modPow 与自定义置灰档位保留。
    let manifest_a = json!({
        "coda": 1, "id": "blob-source-a", "name": "通用测试源 A", "version": "1.0.0", "main": "main.js",
        "sources": [{
            "id": "blob-source-a", "name": "通用测试源 A",
            "profile": {
                "defaultQuality": "aac-256",
                "supportsQualitySwitch": true,
                "qualities": [
                    { "id": "studio-beta", "label": "母带实验档", "available": false, "selectable": false },
                    { "id": "aac-256", "label": "AAC 256K", "available": true, "selectable": true },
                    { "id": "standard", "label": "标准", "available": true, "selectable": true }
                ]
            }
        }]
    }).to_string();
    let pem_json = serde_json::to_string(TEST_RSA_PUB_PEM).unwrap();
    let js_a = format!(
        r#"
        const TEST_PEM = {pem_json};
        module.exports.activate = coda => coda.sources.register({{
          id: 'blob-source-a',
          capabilities: {{
            'playback.audio@1': {{
              getTrackQualities: () => ({{
                qualities: [
                  {{ id: 'aac-256', label: 'AAC 256K', available: true, selectable: true }},
                  {{ id: 'standard', label: '标准', available: true, selectable: true }}
                ],
                defaultQuality: 'aac-256',
                supportsQualitySwitch: true
              }}),
              getAudioSource: (song, q) => {{
                if (song.id === 'chunked') {{
                  const h = coda.media.createAudioBlob({{ mimeType: 'audio/x-m4a', ext: 'm4a' }});
                  coda.media.appendAudioChunk(h, coda.codec.utf8.encode('01234567'));
                  coda.media.appendAudioChunk(h, coda.codec.utf8.encode('89abcdef'));
                  const done = coda.media.finishAudioBlob(h);
                  return {{ url: done.url, mimeType: done.mimeType, quality: q }};
                }}
                if (song.id === 'publish') {{
                  const done = coda.media.publishAudio(coda.codec.utf8.encode('HELLO_AUDIO_BLOB'), {{ ext: 'mp3' }});
                  return {{ url: done.url, mimeType: done.mimeType, quality: q }};
                }}
                if (song.id === 'crypto-check') {{
                  const ct = coda.crypto.rsa.encrypt('coda-generic-payload', TEST_PEM, {{ padding: 'oaep-sha256', output: 'hex' }});
                  const mp = coda.crypto.modPow('04', '0d', '1f1', 4);
                  if (ct.length !== 512) throw new Error('bad oaep256 len: ' + ct.length);
                  if (mp !== '01bd') throw new Error('bad modPow: ' + mp);
                  const done = coda.media.publishAudio(coda.codec.utf8.encode('CRYPTO_OK_' + mp), {{ mimeType: 'audio/mp4' }});
                  return {{ url: done.url, mimeType: done.mimeType, quality: q }};
                }}
                return {{ unavailable: true, reason: 'unavailable' }};
              }}
            }}
          }}
        }});
        "#
    );
    assert!(client.post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &manifest_a), ("main.js", &js_a)]))
        .send().await.unwrap().status().is_success());

    // 1) 验证任意非特定编解码器 ID 的静态置灰档位均可被通用保留且兜底「暂不可用」。
    let q_res: Value = client.post(format!("{base}/api/playback/qualities"))
        .json(&json!({ "song": { "id": "chunked", "sourceId": "blob-source-a", "title": "测试" } }))
        .send().await.unwrap().json().await.unwrap();
    let qs = q_res["qualities"].as_array().unwrap();
    assert_eq!(qs[0]["id"], "studio-beta");
    assert_eq!(qs[0]["available"], false);
    assert_eq!(qs[0]["selectable"], false);
    assert_eq!(qs[0]["reason"], "暂不可用");

    // 2) 验证分块写入 coda-blob:// -> /api/playback/resolve -> HEAD / GET / Range 206。
    let p_res: Value = client.post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "chunked", "sourceId": "blob-source-a", "title": "分块音频", "durationMs": 180000 },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(p_res["status"], "playable");
    let blob_url = p_res["audio"]["url"].as_str().unwrap().to_string();
    assert!(blob_url.starts_with("coda-blob://"));
    let proxied = p_res["audio"]["proxiedUrl"].as_str().unwrap();

    let head_resp = client.head(format!("{base}{proxied}")).send().await.unwrap();
    assert_eq!(head_resp.status().as_u16(), 200);
    assert_eq!(head_resp.headers().get("content-type").unwrap().to_str().unwrap(), "audio/mp4");
    assert_eq!(head_resp.headers().get("accept-ranges").unwrap().to_str().unwrap(), "bytes");
    assert_eq!(head_resp.headers().get("content-length").unwrap().to_str().unwrap(), "16");

    let range_resp = client.get(format!("{base}{proxied}"))
        .header("Range", "bytes=4-11")
        .send().await.unwrap();
    assert_eq!(range_resp.status().as_u16(), 206);
    assert_eq!(range_resp.headers().get("content-range").unwrap().to_str().unwrap(), "bytes 4-11/16");
    assert_eq!(range_resp.bytes().await.unwrap().as_ref(), b"456789ab");

    let full_resp = client.get(format!("{base}{proxied}")).send().await.unwrap();
    assert_eq!(full_resp.status().as_u16(), 200);
    assert_eq!(full_resp.bytes().await.unwrap().as_ref(), b"0123456789abcdef");

    // 3) 验证图片代理拒绝本地音频 Blob 票据。
    let ticket_q = proxied.split("ticket=").nth(1).unwrap();
    let img_resp = client.get(format!("{base}/api/proxy/image?ticket={ticket_q}")).send().await.unwrap();
    assert_eq!(img_resp.status().as_u16(), 400);

    // 4) 验证 publishAudio 与 RSA-OAEP-SHA256 / modPow。
    let crypto_res: Value = client.post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "crypto-check", "sourceId": "blob-source-a", "title": "加密验证" },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(crypto_res["status"], "playable");
    let c_proxied = crypto_res["audio"]["proxiedUrl"].as_str().unwrap();
    let c_bytes = client.get(format!("{base}{c_proxied}")).send().await.unwrap().bytes().await.unwrap();
    assert_eq!(c_bytes.as_ref(), b"CRYPTO_OK_01bd");

    // 5) 跨插件隔离验证：插件 B 试图引用插件 A 的 coda-blob:// URI 必须被拒绝。
    let manifest_b = json!({
        "coda": 1, "id": "blob-source-b", "name": "隔离测试源 B", "version": "1.0.0", "main": "main.js",
        "sources": [{ "id": "blob-source-b", "name": "隔离测试源 B" }]
    }).to_string();
    let js_b = format!(
        r#"module.exports.activate = coda => coda.sources.register({{
          id: 'blob-source-b',
          capabilities: {{ 'playback.audio@1': {{
            getAudioSource: (_s, q) => ({{ url: '{}', quality: q }})
          }} }}
        }});"#,
        blob_url
    );
    assert!(client.post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &manifest_b), ("main.js", &js_b)]))
        .send().await.unwrap().status().is_success());
    let stolen_res = client.post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "steal", "sourceId": "blob-source-b", "title": "越权引用" },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send().await.unwrap();
    assert_eq!(stolen_res.status().as_u16(), 404);

    server.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
