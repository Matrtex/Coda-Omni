// 真实隔离扩展、脚本注册、抢占和归档的端到端测试，使用同一组五段合成信号。
use serde_json::{json, Value};
use std::{path::Path, time::Duration};
pub const AUDIO: &[u8] = include_bytes!("../../../../core/test/fixtures/segments.mp4");

pub const STUB: &str = r##"
fn stream(op:&str,req:&str,root:&Path)->String {
    let id = if req.contains("candidate") { "candidate" } else if req.contains("unpublished") { "unpublished" } else { "test_stream" };
    let dir=root.join(id);
    let bytes=include_bytes!("segments.mp4");
    let cuts=[0,729,6932,13242,19565,25970,26257];
    match op {
        "stream_open"=>{
            if req.contains("stall_candidate") {
                fs::write(root.join("stall"),b"started").unwrap();
                std::thread::sleep(Duration::from_secs(4));
            }
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("pid"),std::process::id().to_string()).unwrap();
            fs::write(dir.join("init.mp4"),&bytes[..cuts[1]]).unwrap();
            fs::write(dir.join("seg_0.m4s"),&bytes[cuts[1]..cuts[2]]).unwrap();
            r#"{"ok":true,"streamId":"test_stream","format":"fmp4-hls","mimeType":"audio/mp4","sampleRateHz":48000,"actualQuality":"test","totalDurationSec":4.012666667,"initPath":"test_stream/init.mp4","segments":[{"index":0,"durationSec":1.002666667,"ready":true,"path":"test_stream/seg_0.m4s"},{"index":1,"durationSec":1.00,"ready":false},{"index":2,"durationSec":1.00,"ready":false},{"index":3,"durationSec":1.00,"ready":false},{"index":4,"durationSec":0.01,"ready":false}]}"#.replace("test_stream",id)
        }
        "stream_fetch_segment"=>{
            if fs::read_to_string(dir.join("pid")).unwrap()!=std::process::id().to_string() {
                return r#"{"ok":false}"#.into();
            }
            let i=(1..5).find(|i|req.contains(&format!("\"index\":{i}"))).unwrap();
            let mut order=fs::read_to_string(dir.join("order")).unwrap_or_default();
            order.push_str(&i.to_string());
            fs::write(dir.join("order"),order).unwrap();
            if i==1 {std::thread::sleep(Duration::from_millis(650));}
            fs::write(dir.join(format!("seg_{i}.m4s")),&bytes[cuts[i+1]..cuts[i+2]]).unwrap();
            format!(r#"{{"ok":true,"path":"test_stream/seg_{i}.m4s","bytes":{}}}"#,cuts[i+2]-cuts[i+1]).replace("test_stream",id)
        }
        _=>{
            fs::write(root.join("closed"),b"yes").unwrap();
            r#"{"ok":true}"#.into()
        }
    }
}
"##;

pub async fn exercise(client: &reqwest::Client, base: &str, data: &Path) {
    let req = json!({"song":{"id":"segmented","sourceId":"resident-demo","title":"分段"},"quality":"aac-256","allowQualityDowngrade":false});
    let warm = client
        .post(format!("{base}/api/playback/prefetch"))
        .json(&req)
        .send()
        .await
        .unwrap();
    assert_eq!(warm.status(), 200);
    assert_eq!(warm.json::<Value>().await.unwrap()["prefetched"], false);
    let parent = data.join("media-blobs/streams");
    for mode in ["normal", "stall", "logout"] {
        let response = client
            .post(format!("{base}/api/playback/resolve"))
            .json(&req)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(response["status"], "playable", "{response}");
        let root = std::fs::read_dir(&parent).unwrap().flatten().map(|f| f.path())
            .find(|p| p.join("test_stream").exists()).unwrap();
        let dir = root.join("test_stream");
        let audio = &response["audio"];
        assert_eq!(audio["sampleRateHz"], 48000);
        assert!(audio.get("initPath").is_none());
        let url = format!("{base}{}", audio["proxiedUrl"].as_str().unwrap());
        let prefix = url.strip_suffix("index.m3u8").unwrap();
        let manifest = client.get(&url).send().await.unwrap().text().await.unwrap();
        assert!(manifest.contains("#EXT-X-MAP:URI=\"init.mp4\""));
        assert_eq!(manifest.matches("#EXTINF:").count(), 5);
        assert!(manifest.contains("#EXTINF:1.002666667,"));
        assert!(manifest.contains("#EXTINF:1.000000000,"));
        let get = |path: &str| client.get(format!("{prefix}{path}")).send();
        tokio::time::timeout(Duration::from_secs(2), async {
            while !dir.join("order").exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        if mode == "logout" {
            let waiting = tokio::spawn(get("seg/1.m4s"));
            let logout = client.post(format!("{base}/api/sources/resident-demo/auth/logout")).send().await.unwrap();
            assert!(logout.status().is_success());
            assert!(!waiting.await.unwrap().unwrap().status().is_success());
            assert!(!client.get(&url).send().await.unwrap().status().is_success());
        }
        if mode == "stall" {
            let mut other = req.clone();
            other["song"]["id"] = json!("stall_candidate");
            let slow = client.post(format!("{base}/api/playback/resolve")).json(&other);
            let task = tokio::spawn(async move { slow.send().await.unwrap().json::<Value>().await.unwrap() });
            tokio::time::timeout(Duration::from_secs(2), async {
                while !std::fs::read_dir(&parent).unwrap().flatten().any(|e| e.path().join("stall").exists()) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }).await.unwrap();
            assert_eq!(get("seg/4.m4s").await.unwrap().bytes().await.unwrap().as_ref(), &AUDIO[25970..]);
            assert!(!task.is_finished(), "候选占槽阻断旧流");
            let failed = task.await.unwrap();
            assert_ne!(failed["status"], "playable");
            assert_eq!(get("seg/2.m4s").await.unwrap().status(), 200);
        }
        if mode == "normal" {
            assert_eq!(
                get("init.mp4")
                    .await
                    .unwrap()
                    .bytes()
                    .await
                    .unwrap()
                    .as_ref(),
                &AUDIO[..729]
            );
            assert_eq!(
                get("seg/0.m4s")
                    .await
                    .unwrap()
                    .bytes()
                    .await
                    .unwrap()
                    .as_ref(),
                &AUDIO[729..6932]
            );
            assert!(!dir.join("seg_1.m4s").exists());
            assert_eq!(
                get("seg/3.m4s")
                    .await
                    .unwrap()
                    .bytes()
                    .await
                    .unwrap()
                    .as_ref(),
                &AUDIO[19565..25970]
            );
            assert_eq!(
                get("archive.mp4")
                    .await
                    .unwrap()
                    .bytes()
                    .await
                    .unwrap()
                    .as_ref(),
                AUDIO
            );
            assert_eq!(std::fs::read_to_string(dir.join("order")).unwrap(), "1324");
            let revised = client.get(&url).send().await.unwrap().text().await.unwrap();
            assert_eq!(revised.matches("#EXTINF:1.002666667,").count(), 4);
            assert!(revised.contains("#EXTINF:0.010666667,"));
            let warm = client.post(format!("{base}/api/playback/prefetch")).json(&req)
                .send().await.unwrap().json::<Value>().await.unwrap();
            assert_eq!(warm["prefetched"], false);
            let mut other = req.clone();
            other["song"]["id"] = json!("unpublished");
            let _ = client.post(format!("{base}/api/playback/resolve")).json(&other)
                .send().await.unwrap().bytes().await.unwrap();
            other["song"]["id"] = json!("candidate");
            let replacement = client.post(format!("{base}/api/playback/resolve")).json(&other)
                .send().await.unwrap().json::<Value>().await.unwrap();
            let candidate = format!("{base}{}", replacement["audio"]["proxiedUrl"].as_str().unwrap());
            assert_ne!(url, candidate);
            assert_eq!(replacement["status"], "trial_only");
            let archive = candidate.replace("index.m3u8", "archive.mp4");
            assert_eq!(client.get(&archive).send().await.unwrap().status(), 403);
            assert_eq!(client.get(&candidate).send().await.unwrap().status(), 200);
            assert_eq!(client.delete(&candidate).send().await.unwrap().status(), 204);
            assert_eq!(client.get(&url).send().await.unwrap().status(), 200);
            tokio::time::timeout(Duration::from_secs(4), async {
                while std::fs::read_dir(&parent).unwrap().count() != 1 {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }).await.unwrap();
        }
        if mode != "logout" {
            assert_eq!(client.delete(&url).send().await.unwrap().status(), 204);
        }
        assert_eq!(get("seg/0.m4s").await.unwrap().status(), 404);
        tokio::time::timeout(Duration::from_secs(3), async {
            while root.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(!root.exists());
    }
}
