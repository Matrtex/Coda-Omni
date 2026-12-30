// 网络代理配置合并、瞬时连接重试、SSRF 拦截与实网变体包下载校验单测。
use super::*;

#[test]
fn merge_saved_password_preserves_password_on_masked_or_empty_input() {
    let prev = NetworkProxyConfig {
        mode: "custom".into(),
        protocol: "http".into(),
        host: "127.0.0.1".into(),
        port: 7890,
        username: "alice".into(),
        password: "Secret#123".into(),
        clear_password: false,
        scope: "overseas".into(),
    };
    let masked = NetworkProxyConfig { password: "********".into(), ..prev.clone() };
    assert_eq!(merge_saved_password(masked, &prev).password, "Secret#123");

    let omitted = NetworkProxyConfig { password: String::new(), ..prev.clone() };
    assert_eq!(merge_saved_password(omitted, &prev).password, "Secret#123");

    let cleared = NetworkProxyConfig { password: String::new(), clear_password: true, ..prev.clone() };
    assert_eq!(merge_saved_password(cleared, &prev).password, "");
}

#[tokio::test]
async fn get_bytes_with_proxy_retry_recovers_after_transient_drop_and_503() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let attempts = Arc::new(AtomicUsize::new(0));
    let server_attempts = attempts.clone();
    let server = tokio::spawn(async move {
        for _ in 0..3 {
            let Ok((mut socket, _)) = listener.accept().await else { break };
            let n = server_attempts.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 512];
            let _ = socket.read(&mut buf).await;
            if n == 0 {
                // 第 1 次模拟瞬时断连（EOF）
                drop(socket);
            } else if n == 1 {
                // 第 2 次模拟上游 503 抖动
                let _ = socket
                    .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            } else {
                // 第 3 次（第 2 次重试）成功返回包体
                let _ = socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nPK\x03\x04TEST")
                    .await;
            }
        }
    });

    let tmp = std::env::temp_dir().join(format!("coda-net-retry-{}", uuid::Uuid::new_v4()));
    let _ = fs::create_dir_all(&tmp);
    let mgr = NetworkProxyManager::new(&tmp).unwrap();
    let url = format!("http://127.0.0.1:{}/pkg.codaplugin", addr.port());
    let (status, _, body) = mgr
        .get_bytes_with_proxy_retry(&url, &[], Duration::from_secs(5))
        .await
        .expect("瞬时断连与 503 应在 ≤2 次重试内恢复");
    assert_eq!(status.as_u16(), 200);
    assert_eq!(body, b"PK\x03\x04TEST");
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    let _ = server.await;
    let _ = fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn get_bytes_with_proxy_retry_blocks_private_ip_without_retry() {
    let tmp = std::env::temp_dir().join(format!("coda-net-ssrf-{}", uuid::Uuid::new_v4()));
    let _ = fs::create_dir_all(&tmp);
    let mgr = NetworkProxyManager::new(&tmp).unwrap();
    let err = mgr
        .get_bytes_with_proxy_retry("http://169.254.169.254/latest/meta-data", &[], Duration::from_secs(3))
        .await
        .unwrap_err();
    assert!(err.contains("SSRF"), "私网地址必须直接拦截: {err}");
    let _ = fs::remove_dir_all(&tmp);
}

#[tokio::test]
#[ignore = "live network check"]
async fn live_github_release_variant_download_and_sha256() {
    let url = "https://github.com/CICDGO/audio-plugin-pack/releases/download/v1.4.9/itunes-windows-x86_64.codaplugin";
    let expected_sha = "0348672ea90918b06e52d83866b0b09668e22838b839849a90b3cca7b274c5b3";
    let tmp = std::env::temp_dir().join(format!("coda-net-live-{}", uuid::Uuid::new_v4()));
    let _ = fs::create_dir_all(&tmp);
    let mgr = NetworkProxyManager::new(&tmp).unwrap();
    let (status, _, bytes) = mgr
        .get_bytes_with_proxy_retry(url, &[], Duration::from_secs(60))
        .await
        .expect("实网应能通过系统代理/回退下载 v1.4.9 变体包");
    assert_eq!(status.as_u16(), 200);
    assert_eq!(crate::runtime::zip_util::sha256_hex(&bytes), expected_sha);

    // 验证死代理配置下自动回退直连仍可成功下载且 SHA-256 一致。
    let _ = mgr.update_config(NetworkProxyConfig {
        mode: "custom".into(),
        protocol: "http".into(),
        host: "127.0.0.1".into(),
        port: 1,
        username: String::new(),
        password: String::new(),
        clear_password: false,
        scope: "overseas".into(),
    });
    let (status2, _, bytes2) = mgr
        .get_bytes_with_proxy_retry(url, &[], Duration::from_secs(60))
        .await
        .expect("不可达代理应自动回退直连并下载成功");
    assert_eq!(status2.as_u16(), 200);
    assert_eq!(crate::runtime::zip_util::sha256_hex(&bytes2), expected_sha);
    let _ = fs::remove_dir_all(&tmp);
}
