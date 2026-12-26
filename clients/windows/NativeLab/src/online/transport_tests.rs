// 回环 HTTP/1.1 传输、分块解码、异步取消中断与 404 不可用原因透传测试。
use super::*;
use serde_json::json;
use std::{io::Read, net::TcpListener};

#[test]
fn split_utf8_bad_source_and_missing_newline() {
    let data = "{\"sourceId\":\"中文\"}\r\nbad\n{\"failed\":true}\n{\"sourceId\":\"late\"}";
    let mut lines = Lines::default();
    let mut received = Vec::new();
    for part in data.as_bytes().chunks(2).chain([b"\n".as_slice()]) {
        lines
            .push(part, &mut |v| {
                received.push(v);
                Ok(())
            })
            .unwrap();
    }
    assert!(lines.failed);
    assert_eq!(received.len(), 2);
    assert_eq!(received[0]["sourceId"], "中文");
    assert_eq!(received[1]["sourceId"], "late");
    assert_eq!(escape("a/中文?&#"), "a%2F%E4%B8%AD%E6%96%87%3F%26%23");
}

#[test]
fn cancel_token_flips_immediately_and_offloads_cleanup_without_blocking() {
    let token = CancelToken::new();
    assert!(token.is_active());
    let start = Instant::now();
    token.cancel();
    assert!(!token.is_active());
    assert!(start.elapsed() < Duration::from_millis(50));
    assert!(cancel_pool().is_some());
}

#[test]
fn http_404_unavailable_preserves_real_reason_while_missing_route_keeps_fallback() {
    let body =
        r#"{"status":"unavailable","reason":"vip_required","message":"网易云音乐 该曲目需要会员"}"#
            .as_bytes();
    assert_eq!(
        map_http_error(404, "/api/playback/resolve", body),
        "该曲目需要平台会员才能播放"
    );
    assert_eq!(
        extract_playback_error_message(body).as_deref(),
        Some("网易云音乐 该曲目需要会员")
    );
    let generic_unavail = r#"{"status":"unavailable","message":"版权受限，暂无法播放"}"#.as_bytes();
    assert_eq!(
        map_http_error(404, "/api/playback/resolve", generic_unavail),
        "该曲目暂无法播放"
    );
    // 曲目不可播放时绝不弹出账号/登录/授权类催促文案。
    let login_unavail =
        r#"{"status":"unavailable","reason":"login_required","message":"请登录账号后播放"}"#
            .as_bytes();
    assert!(extract_playback_error_message(login_unavail).is_none());
    let qq_auth_unavail = r#"{"status":"unavailable","reason":"unavailable","message":"QQ 音乐未为当前账号返回可播放的音频，请检查授权与曲目权限"}"#.as_bytes();
    assert!(extract_playback_error_message(qq_auth_unavail).is_none());
    let mapped_login = map_http_error(404, "/api/playback/resolve", login_unavail);
    assert!(!mapped_login.contains("登录") && !mapped_login.contains("授权") && !mapped_login.contains("当前账号"));
    assert_eq!(mapped_login, "该曲目暂无法播放");
    assert_eq!(map_http_error(401, "/api/playback/resolve", b""), "该曲目暂无法播放");
    assert_eq!(map_http_error(409, "/api/playback/resolve", b""), "该曲目暂无法播放");
    // 传统缺失路由（如旧 Bridge 不支持 liked-songs / recommend/stream）必须保持原回退文案。
    assert_eq!(
        map_http_error(404, "/api/sources/netease/liked-songs", b""),
        "当前音乐源不支持此操作"
    );
    assert_eq!(
        map_http_error(404, "/api/recommend/stream", b"Not Found"),
        "当前音乐源不支持此操作"
    );
}

#[test]
fn loopback_client_reads_chunked_ndjson_404_body_and_cancels_stalled_request_fast() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        // 1. 分块传输 NDJSON 响应。
        if let Ok((mut s, _)) = listener.accept() {
            let mut req = [0u8; 1024];
            let _ = s.read(&mut req);
            let chunk1 = "{\"sourceId\":\"a\"}\n";
            let chunk2 = "{\"sourceId\":\"b\"}\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                chunk1.len(),
                chunk1,
                chunk2.len(),
                chunk2
            );
            let _ = s.write_all(resp.as_bytes());
        }
        // 2. 404 unavailable JSON 响应。
        if let Ok((mut s, _)) = listener.accept() {
            let mut req = [0u8; 1024];
            let _ = s.read(&mut req);
            let body = r#"{"status":"unavailable","reason":"copyright_restricted","message":"该曲目因版权方要求暂不可播放"}"#;
            let resp = format!(
                "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
        }
        // 3. 挂起不回包，验证异步取消在 200ms 内立刻唤醒阻塞读取。
        if let Ok((mut s, _)) = listener.accept() {
            let mut req = [0u8; 1024];
            let _ = s.read(&mut req);
            thread::sleep(Duration::from_secs(3));
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        }
    });

    let live = Arc::new(AtomicBool::new(true));
    let client = Client::new(port, live, "sess".into());

    let mut rows = Vec::new();
    client
        .stream("/api/recommend/stream", None, |v| {
            rows.push(v);
            Ok(())
        })
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["sourceId"], "a");
    assert_eq!(rows[1]["sourceId"], "b");

    let err = client
        .post_with_error_body("/api/playback/resolve", &json!({"song":{}}))
        .unwrap_err();
    assert_eq!(err, "该曲目因版权方要求暂不可播放");

    let token = Arc::new(CancelToken::new());
    let cancellable = client.with_cancel(token.clone());
    let cancel_t = token.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(60));
        cancel_t.cancel();
    });
    let started = Instant::now();
    let res = cancellable.get("/api/slow");
    assert_eq!(res.unwrap_err(), "请求已取消");
    assert!(started.elapsed() < Duration::from_millis(500));

    let _ = server.join();
}
