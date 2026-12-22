// 网络代理热生效、纯插件原生鉴权与用户歌单分组汇总的专项集成测试。

use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::PathBuf;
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

async fn start_test_bridge(tag: &str) -> (String, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "coda-bridge-net-{}-{}",
        tag,
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let state = BridgeState::new(dir.clone()).unwrap();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://127.0.0.1:{}", addr.port()), dir)
}

#[tokio::test]
async fn test_network_proxy_native_auth_and_playlist_groups() {
    let (base, dir) = start_test_bridge("proxy-groups").await;
    let client = reqwest::Client::new();

    // 1. 健康检查包含纯插件模式、代理、原生鉴权与歌单分组能力声明
    let health: Value = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["pluginOnlyMode"], Value::Bool(true));
    assert_eq!(health["builtinPlatformCount"], json!(0));
    assert_eq!(health["networkProxy"], Value::Bool(true));
    assert_eq!(health["nativeAuthV2"], Value::Bool(true));
    assert_eq!(health["playlistGrouping"], Value::Bool(true));

    // 2. 全局网络与代理设置读写、SOCKS5 自定义与直连切换
    let proxy_init: Value = client
        .get(format!("{base}/api/network/proxy"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(proxy_init["config"]["mode"], "system");
    assert_eq!(proxy_init["config"]["scope"], "overseas");

    let proxy_saved: Value = client
        .put(format!("{base}/api/network/proxy"))
        .json(&json!({
            "mode": "custom",
            "protocol": "socks5",
            "host": "127.0.0.1",
            "port": 10808,
            "scope": "global"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(proxy_saved["ok"], Value::Bool(true));
    assert_eq!(proxy_saved["config"]["protocol"], "socks5");
    assert_eq!(proxy_saved["config"]["port"], 10808);
    assert_eq!(proxy_saved["effectiveProxy"], "socks5h://127.0.0.1:10808");

    let proxy_direct: Value = client
        .put(format!("{base}/api/network/proxy"))
        .json(&json!({ "mode": "direct" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(proxy_direct["effectiveProxy"], "");

    // 3. 安装支持分组歌单与短信校验的模拟插件，验证原生分组输出
    let manifest = json!({
        "coda": 1, "id": "group-src", "name": "分组音乐平台", "version": "1.0.0", "main": "index.js",
        "sources": [{ "id": "group-src", "name": "分组音乐平台", "shortName": "分组平台" }]
    })
    .to_string();
    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'group-src',
    capabilities: {
      'auth@1': {
        async sendSmsCode(req) {
          if (!req.phone || req.phone.length < 7) throw new Error('请输入有效的手机号码');
          return { ok: true };
        },
        restoreSession() {},
        getProfile() { return { id: 'u1', nickname: '测试用户' }; }
      },
      'library@1': {
        async getUserLibrary() {
          return {
            playlists: [
              { id: '2', name: '收藏精选', groupId: 'group-src:subscribed', groupName: '收藏的歌单', groupOrder: 20, isSubscribed: true },
              { id: '1', name: '我喜欢的音乐', groupId: 'group-src:created', groupName: '创建的歌单', groupOrder: 10, isSubscribed: false },
              { id: '3', name: '夜跑歌单', groupId: 'group-src:created', groupName: '创建的歌单', groupOrder: 10, isSubscribed: false }
            ],
            likedSongs: []
          };
        }
      }
    }
  });
};
"#;
    let inst: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &manifest), ("index.js", script)]))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inst["plugin"]["active"], Value::Bool(true));

    let bad_sms = client
        .post(format!("{base}/api/sources/group-src/auth/sms/send"))
        .json(&json!({ "phone": "123" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_sms.status().as_u16(), 400);

    let lib: Value = client
        .get(format!("{base}/api/sources/group-src/library"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let groups = lib["playlistGroups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["id"], "group-src:created");
    assert_eq!(groups[0]["count"], 2);
    assert_eq!(groups[1]["id"], "group-src:subscribed");
    assert_eq!(groups[1]["count"], 1);

    let _ = std::fs::remove_dir_all(&dir);
}
