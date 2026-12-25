// 与本机桥接交换收藏快照，不导出账号材料、本机路径、封面签名或播放凭据。
use super::{content::songs, engine::Group, Online, Song};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

fn read_likes(snapshot: &Value) -> super::Result<Vec<Song>> {
    let liked = snapshot["likedSongs"]
        .as_array()
        .ok_or("暂无可合并的收藏快照")?;
    Ok(liked
        .iter()
        .filter_map(|v| {
            let source = v["sourceId"].as_str()?;
            if !super::valid_id(source) || source.eq_ignore_ascii_case("local") {
                return None;
            }
            let mut song = songs(&Value::Array(vec![v.clone()]), source).pop()?;
            song.data = Value::Null;
            song.cover.clear();
            Some(song)
        })
        .collect())
}

fn update_likes(mut snapshot: Value, liked: &[Song]) -> super::Result<Value> {
    if snapshot.is_null() {
        snapshot =
            json!({"version":1,"playlists":[],"history":[],"preferences":{},"pluginSources":[]});
    }
    if snapshot["version"] != 1 {
        return Err("无法识别快照版本，已保留原有快照");
    }
    snapshot["deviceId"] = json!(if crate::product::LAB {
        "windows-native-lab"
    } else {
        "windows"
    });
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    snapshot["updatedAt"] = json!(now.as_millis() as u64);
    snapshot["likedSongs"] = Value::Array(
        liked
            .iter()
            .map(|s| {
                let mut row = json!({
                    "id":s.id,"sourceId":s.source,"title":s.title,"artists":s.artist,
                    "albumName":s.album,"durationMs":(s.duration*1000.) as u64
                });
                if let Some(ts) = s.liked_at.filter(|&t| t > 0) {
                    row["likedAt"] = json!(ts);
                }
                row
            })
            .collect(),
    );
    Ok(snapshot)
}

impl Online {
    pub fn sync(&mut self, push: bool, liked: Vec<Song>) {
        if !self.ready {
            self.status = "桥接尚未就绪".into();
            return;
        }
        self.cancel(Group::Snapshot);
        self.submit(Group::Snapshot, move |task| {
            let mut root = task.http.get("/api/sync")?;
            if !push {
                let merged = read_likes(&root["snapshot"])?;
                return task.deliver(move |o| {
                    o.snapshot = Some(merged);
                    o.status = "已合并收藏快照".into();
                });
            }
            let snapshot = update_likes(root["snapshot"].take(), &liked)?;
            task.http
                .json("PUT", "/api/sync", &json!({"snapshot":snapshot}))?;
            task.deliver(|o| o.status = "已写入本机收藏快照".into())
        });
    }
}

#[test]
fn snapshot_transfers_minimal_fields_and_preserves_unrelated_sections() {
    let value = json!({"version":1,"history":[4],"likedSongs":[
        {"sourceId":"local","title":"文件","id":"a"},
        {"sourceId":"source","title":"收藏","id":"b","coverUrl":"private","extra":"private"}
    ]});
    let songs = read_likes(&value).unwrap();
    assert_eq!(songs.len(), 1);
    assert!(songs[0].cover.is_empty() && songs[0].data.is_null());
    let written = update_likes(value, &songs).unwrap();
    assert_eq!(written["history"], json!([4]));
    assert!(!written.to_string().contains("private"));
    assert!(update_likes(json!({"version":2}), &songs).is_err());
}
