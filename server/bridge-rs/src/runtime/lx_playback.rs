// 按声明的平台码与音质请求 LX 播放地址，仅传递歌曲公开元数据。
use super::*;

const TIERS: [(&str, &str, &str); 5] = [
    ("hires", "flac24bit", "Hi-Res"),
    ("lossless", "flac", "无损"),
    ("exhigh", "320k", "极高"),
    ("higher", "192k", "较高"),
    ("standard", "128k", "标准"),
];

fn platform(song: &Value) -> &str {
    if let Some(code) = [&song["data"]["lxSource"], &song["lxSource"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|v| !v.is_empty())
    {
        return code;
    }
    // 只转换插件标识与 LX 平台码，不内置任何商业接口或检索逻辑。
    match song["sourceId"].as_str().unwrap_or("") {
        "netease" => "wy",
        "qqmusic" => "tx",
        "kugou" => "kg",
        "kuwo" => "kw",
        "migu" => "mg",
        source => source,
    }
}

fn music_info(song: &Value) -> Value {
    let id = match &song["id"] {
        Value::Number(n) => n.to_string(),
        other => other.as_str().unwrap_or("").to_owned(),
    };
    let mut data = json!({
        "songmid": id, "id": id,
        "name": song["title"].as_str().unwrap_or(""),
        "singer": extract_artist_text(song),
        "albumName": song["albumName"].as_str().or_else(|| song["album"]["name"].as_str()).unwrap_or(""),
        "interval": (song["durationMs"].as_f64().unwrap_or_default() / 1000.).round() as i64,
    });
    // 插件 data 可能含有鉴权头、临时 URL、账号或其他私有字段，不透传整个对象。
    for key in [
        "songmid",
        "songId",
        "songMid",
        "mid",
        "hash",
        "strMediaMid",
        "mediaMid",
        "albumId",
        "albumMid",
        "albumName",
        "copyrightId",
        "rid",
        "musicId",
        "fileId",
        "songHash",
        "songname",
        "singer",
        "interval",
    ] {
        let field = &song["data"][key];
        if field.is_number() || field.as_str().is_some_and(|s| s.len() <= 512) {
            data[key] = field.clone();
        }
    }
    if data.get("mediaMid").is_some() && data.get("strMediaMid").is_none() {
        data["strMediaMid"] = data["mediaMid"].clone();
    }
    data
}

impl LxSourceManager {
    pub(crate) async fn resolve_url(
        &self,
        song: &Value,
        requested: &str,
        downgrade: bool,
    ) -> Result<Option<(Value, Scope, Vec<Value>)>, &'static str> {
        let source = platform(song);
        let entries = self.snapshot();
        let available = |code: &str| {
            entries.iter().any(|e| {
                e.actor.is_some()
                    && e.platforms
                        .get(source)
                        .is_some_and(|list| list.iter().any(|q| q == code))
            })
        };
        let options: Vec<Value> = TIERS
            .iter()
            .filter(|(_, code, _)| available(code))
            .map(|(id, code, label)| json!({"id":id,"label":label,"detail":code,"badge":"LX"}))
            .collect();
        if options.is_empty() {
            return Ok(None);
        }
        let wanted = match requested {
            "jyeffect" | "sky" | "jymaster" => "hires",
            v => v,
        };
        let start = TIERS
            .iter()
            .position(|(id, code, _)| *id == wanted || *code == wanted);
        if !downgrade && !requested.is_empty() && start.is_none() {
            return Err("LX 不支持所选音质");
        }
        let info = music_info(song);
        let mut failure = "LX 不支持所选音质";
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        for (i, &(id, code, _)) in TIERS.iter().enumerate().skip(start.unwrap_or(0)) {
            if !downgrade && start.is_some_and(|n| i != n) {
                break;
            }
            for entry in &entries {
                let Some(actor) = &entry.actor else { continue };
                if !entry.scope.current()
                    || !entry
                        .platforms
                        .get(source)
                        .is_some_and(|list| list.iter().any(|q| q == code))
                {
                    continue;
                }
                let result =
                    tokio::time::timeout_at(deadline, actor.resolve_lx(source, code, &info)).await;
                let url = match result {
                    Ok(Ok(Some(u))) if super::valid_url(&u) => u,
                    Ok(Ok(_)) => {
                        failure = "LX 未返回有效的公网播放地址";
                        continue;
                    }
                    Ok(Err(_)) => {
                        failure = "LX 解析超时或沙盒已关闭，请重新启用";
                        continue;
                    }
                    Err(_) => return Err("LX 解析超时，请稍后重试"),
                };
                let quality = if start == Some(i) { requested } else { id };
                let audio = json!({"url":url,"quality":quality,"resolvedBy":entry.meta.name,"lxSourceId":entry.meta.id});
                return Ok(Some((audio, entry.scope.clone(), options)));
            }
        }
        Err(failure)
    }
}
