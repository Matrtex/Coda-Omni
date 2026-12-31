// 使用临时曲库验证搜索、推荐和歌单入队后，音质请求仍能携带同一份插件扩展数据。
use super::{content::songs, TempDir};
use crate::{model::Model, shell::Cmd};
use serde_json::{json, Value};
use std::{
    fs,
    time::{Duration, Instant},
};

fn library(dir: &TempDir) -> Model {
    let mut m = Model::new();
    m.media.restore(dir.0.clone());
    finish_restore(&mut m);
    m
}

fn finish_restore(m: &mut Model) {
    let start = Instant::now();
    while m.media.importing {
        m.media.poll();
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    m.update_online();
}

fn temp() -> TempDir {
    let dir = TempDir(
        std::env::temp_dir().join(format!("Coda-queue-{}", super::challenge::nonce().unwrap())),
    );
    fs::create_dir(&dir.0).unwrap();
    dir
}

#[test]
fn data_round_trips_through_queue_and_quality_payload_without_credentials() {
    let dir = temp();
    let mut m = library(&dir);
    let data = json!({"variants":[{"ref":"00042","depth":24},false,null],"unit":{"rank":3}});
    let mut runtime = data.clone();
    runtime["unit"]["ticket"] = json!("runtime-only");
    m.online.songs = songs(
        &json!([
            {"id":"first","title":"测试曲目","data":runtime},
            {"id":"legacy","title":"无扩展的旧曲目"}
        ]),
        "demo",
    );
    m.network_command(Cmd::Remote(0, false));
    let i = m.media.queue[0];
    assert_eq!(m.media.stream_data(i), runtime.as_object());
    assert_eq!(m.shell.streams[&i].request()["data"], runtime);
    // 推荐与搜索可能只返回摘要，重入队时不得把原参数抹掉。
    m.online.recommend = songs(&json!([{"id":"first","title":"摘要","data":{}}]), "demo");
    assert_eq!(m.prepare_remote(0, true), Some(i));
    assert_eq!(m.shell.streams[&i].request()["data"], runtime);
    drop(m);
    let stored = fs::read_to_string(dir.0.join("session.json")).unwrap();
    assert!(!stored.contains("runtime-only"));
    let mut m = library(&dir);
    assert_eq!(m.media.queue.len(), 2);
    let i = m.media.queue[0];
    assert_eq!(m.shell.streams[&i].request()["data"], data);
    assert_eq!(
        m.shell.streams[&m.media.queue[1]].request()["data"],
        Value::Null
    );
    m.shell.current = Some((i, m.shell.streams[&i].clone()));
    m.online.recommend = songs(
        &json!([{"id":"first","title":"新版本","data":{"edition":2}}]),
        "demo",
    );
    assert_eq!(m.prepare_remote(0, true), Some(i));
    assert_eq!(
        m.shell.current.as_ref().unwrap().1.request()["data"],
        json!({"edition":2})
    );
    m.online.suspend("demo");
    m.update_online();
    assert_eq!(m.shell.streams[&i].request()["data"], json!({"edition":2}));
}

#[test]
fn playlist_import_enriches_existing_queue_and_restores_new_items() {
    let dir = temp();
    let mut m = library(&dir);
    m.online.songs = songs(&json!([{"id":"a","title":"摘要"}]), "demo");
    let i = m.prepare_remote(0, false).unwrap();
    m.media.enqueue(i);
    m.shell.current = Some((i, m.shell.streams[&i].clone()));
    let raw = json!({
        "schema":"coda-omni.playlist-exchange", "schemaVersion":1, "kind":"playlist",
        "exportedAt":1735344000000_u64, "playlists":[{
            "id":"list","title":"测试歌单","createdAt":1,"updatedAt":1,"songs":[
                {"sourceId":"demo","id":"a","title":"摘要","data":{"ref":11}},
                {"sourceId":"demo","id":"b","title":"新增","data":{"ref":22}}
            ]
        }]
    });
    m.media.import_playlists_json(&raw.to_string()).unwrap();
    m.update_online();
    let tracks = &m.media.playlists[0].tracks;
    assert_eq!(tracks[0], i);
    assert_eq!(
        m.shell.current.as_ref().unwrap().1.request()["data"]["ref"],
        11
    );
    assert_eq!(m.shell.streams[&tracks[0]].request()["data"]["ref"], 11);
    assert_eq!(m.shell.streams[&tracks[1]].request()["data"]["ref"], 22);
}

#[test]
fn late_session_only_fills_missing_data() {
    let dir = temp();
    let mut m = library(&dir);
    m.online.songs = songs(
        &json!([
            {"id":"a","title":"旧曲目","data":{"edition":1}},
            {"id":"b","title":"旧曲目","data":{"edition":1}}
        ]),
        "demo",
    );
    m.network_command(Cmd::Remote(0, false));
    drop(m);

    let mut m = Model::new();
    m.media.restore(dir.0.clone());
    m.online.songs = songs(
        &json!([
            {"id":"a","title":"新摘要"},
            {"id":"b","title":"新详情","data":{"edition":2}}
        ]),
        "demo",
    );
    let a = m.prepare_remote(0, false).unwrap();
    let b = m.prepare_remote(1, false).unwrap();
    m.shell.current = Some((a, m.shell.streams[&a].clone()));
    finish_restore(&mut m);
    assert_eq!(
        m.shell.current.as_ref().unwrap().1.request()["data"]["edition"],
        1
    );
    assert_eq!(m.shell.streams[&a].title, "新摘要");
    assert_eq!(m.shell.streams[&b].request()["data"]["edition"], 2);
}
