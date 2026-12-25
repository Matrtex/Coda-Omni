// 平台能力与单曲动态音质解析、30 秒缓存、播放优先与切换失败保护。
use super::{
    array, engine::Group, normalize_image_url, string, valid_id, CommentItem, Online, Playback,
    Result, Song,
};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

const QUALITY_CACHE_TTL: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QualityOption {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub badge: String,
    pub available: bool,
    pub selectable: bool,
    pub requires_vip: bool,
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct QualityCatalog {
    pub(super) supports_switch: bool,
    pub(super) options: Vec<QualityOption>,
}

#[derive(Default)]
pub(super) struct QualityState {
    song_key: String,
    context: (u64, u64, String),
    refresh_after: Option<Instant>,
    playback_fallback: Vec<QualityOption>,
    error: Option<String>,
}

impl QualityState {
    pub(super) fn clear(&mut self) {
        self.song_key.clear();
        self.context = (0, 0, String::new());
        self.refresh_after = None;
        self.playback_fallback.clear();
        self.error = None;
    }

    pub(super) fn invalidate_cache(&mut self) {
        self.refresh_after = None;
        self.context = (0, 0, String::new());
    }

    pub(super) fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    fn is_fresh(&self, song_key: &str, context: &(u64, u64, String)) -> bool {
        self.song_key == song_key
            && &self.context == context
            && self.refresh_after.is_some_and(|t| Instant::now() < t)
    }
}

pub(super) fn song_key(song: &Song) -> String {
    format!("{}:{}:{}", song.source.len(), song.source, song.id)
}

/// 仅接受插件声明的档位，按原始顺序去重并保留不可用原因。
pub(super) fn parse_options(parent: &Value, key: &str) -> Vec<QualityOption> {
    let Some(items) = parent.get(key).and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut list = Vec::new();
    for item in items {
        if !item.is_object() {
            continue;
        }
        let id = string(&item["id"]);
        if !valid_id(&id) || !seen.insert(id.clone()) {
            continue;
        }
        let label = string(&item["label"]);
        list.push(QualityOption {
            label: if label.is_empty() { id.clone() } else { label },
            id,
            detail: string(&item["detail"]),
            badge: string(&item["badge"]),
            available: item["available"] != false,
            selectable: item["selectable"] != false,
            requires_vip: item["requiresVip"] == true,
            reason: string(&item["reason"]),
        });
    }
    list
}

/// 优先采用单曲动态档位，缺失时回退至同一音源声明的 profile.qualities。
pub(super) fn parse_catalog(root: &Value) -> QualityCatalog {
    let mut options = parse_options(root, "qualities");
    let profile = &root["profile"];
    if options.is_empty() && profile.is_object() {
        options = parse_options(profile, "qualities");
    }
    let policy = root
        .get("supportsQualitySwitch")
        .or_else(|| profile.get("supportsQualitySwitch"));
    let supports_switch = if let Some(val) = policy {
        val.as_bool() != Some(false) && !options.is_empty()
    } else {
        options.iter().any(|q| q.available && q.selectable)
    };
    if !supports_switch {
        for opt in &mut options {
            opt.selectable = false;
        }
    }
    QualityCatalog {
        supports_switch,
        options,
    }
}

fn selectable_ids(options: &[QualityOption], supports_switch: bool) -> Vec<String> {
    if !supports_switch {
        return Vec::new();
    }
    options
        .iter()
        .filter(|q| q.available && q.selectable)
        .map(|q| q.id.clone())
        .collect()
}

pub(super) fn ticket(root: &Value, port: u16, source: &str, quality: &str) -> Result<String> {
    let audio = &root["audio"];
    if root["sourceId"] != source
        || !matches!(root["status"].as_str(), Some("playable" | "trial_only"))
    {
        return Err("该音乐源暂时无法播放");
    }
    let returned = string(&audio["quality"]);
    if !quality.is_empty()
        && (returned != quality.trim()
            || root["status"] == "trial_only"
            || audio["isTrial"] == true)
    {
        return Err("当前曲目暂不支持所选音质");
    }
    let path = audio["proxiedUrl"].as_str().unwrap_or_default();
    let code = path
        .strip_prefix("/api/proxy/audio?ticket=")
        .unwrap_or_default();
    if code.len() != 32
        || !code
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err("无效的本机播放票据");
    }
    Ok(format!("http://127.0.0.1:{port}{path}"))
}

impl Online {
    pub fn take_quality_error(&mut self) -> Option<String> {
        self.quality_state.take_error()
    }

    pub fn play(&mut self, song: Song, quality: &str) {
        self.resolve_song(song, quality, false);
    }

    /// 切歌时优先交付播放地址，音频确认后再顺序拉取歌词，避免串行插件阻塞起播。
    pub fn resolve_song(&mut self, song: Song, quality: &str, switching: bool) {
        if switching {
            self.cancel(Group::Playback);
            self.playback = None;
            self.quality_state.error = None;
        } else {
            self.cancel_playback();
        }
        if !self
            .plugins
            .iter()
            .any(|p| p.id == song.source && p.enabled && !p.lx)
        {
            self.status = "该音源已停用或被移除".into();
            if switching {
                self.quality_state.error = Some(self.status.clone());
            }
            return;
        }
        let source_id = song.source.clone();
        let active_key = song_key(&song);
        self.playing_source.clone_from(&source_id);
        self.quality_state.song_key.clone_from(&active_key);
        let requested = quality.trim().to_string();
        let payload = song.request();
        let lyrics_request = payload.clone();
        let context = (self.plugin_ver, self.account_ver, source_id.clone());
        self.status = if switching {
            "正在切换音质…"
        } else {
            "正在解析播放地址…"
        }
        .into();
        self.submit(Group::Playback, move |task| {
            let automatic = requested.is_empty();
            let root = match task.http.post(
                "/api/playback/resolve",
                &json!({
                    "song": payload,
                    "quality": requested,
                    "preferHighestAvailable": !switching,
                    "allowCrossSourceFallback": false,
                    "allowQualityDowngrade": automatic || !switching
                }),
            ) {
                Ok(v) => v,
                Err(e) => {
                    if switching {
                        let _ = task.deliver(move |o| {
                            if o.quality_state.song_key == active_key {
                                o.quality_state.error = Some(e.to_string());
                            }
                        });
                    }
                    return Err(e);
                }
            };
            let url = match ticket(
                &root,
                task.http.port,
                &song.source,
                if switching { &requested } else { "" },
            ) {
                Ok(u) => u,
                Err(e) => {
                    if switching {
                        let _ = task.deliver(move |o| {
                            if o.quality_state.song_key == active_key {
                                o.quality_state.error = Some(e.to_string());
                            }
                        });
                    }
                    return Err(e);
                }
            };
            let has_qualities = root["availableQualities"].is_array();
            let parsed_options = parse_options(&root, "availableQualities");
            let actual_quality = string(&root["audio"]["quality"]);
            let trial = root["status"] == "trial_only" || root["audio"]["isTrial"] == true;
            let key_for_audio = active_key.clone();
            let ctx_for_audio = context.clone();
            task.deliver(move |o| {
                if o.quality_state.song_key != key_for_audio {
                    return;
                }
                if !switching && !actual_quality.is_empty() {
                    o.current_quality_id = actual_quality;
                }
                if !switching || (has_qualities && !parsed_options.is_empty()) {
                    o.apply_fallback_qualities(parsed_options, ctx_for_audio);
                }
                o.status = if trial {
                    "平台提供的是试听片段"
                } else {
                    ""
                }
                .into();
                o.resolved = true;
                o.playback = Some(Playback {
                    song,
                    url,
                    lrc: o.lyrics.take().unwrap_or_default(),
                });
            })?;
            if switching || !task.active() {
                return Ok(());
            }
            let Ok(root) = task.http.post(
                "/api/lyrics/resolve",
                &json!({
                    "song": lyrics_request,
                    "allowCommunityFallback": true
                }),
            ) else {
                return Ok(());
            };
            let lyrics = &root["lyrics"];
            let mut lrc = string(&lyrics["main"]["text"]);
            if lrc.is_empty() {
                lrc = string(&lyrics["lrc"]);
            }
            if lrc.is_empty() || lrc.len() > 2 << 20 {
                return Ok(());
            }
            let translation = string(&lyrics["translation"]);
            let romanization = string(&lyrics["romanization"]);
            if !translation.is_empty() || !romanization.is_empty() {
                lrc =
                    json!({"main": lrc, "translation": translation, "romanization": romanization})
                        .to_string();
            }
            task.deliver(move |o| {
                if o.quality_state.song_key != active_key {
                    return;
                }
                if let Some(p) = &mut o.playback {
                    p.lrc = lrc;
                } else {
                    o.lyrics = Some(lrc);
                }
            })
        });
    }

    fn apply_fallback_qualities(
        &mut self,
        options: Vec<QualityOption>,
        context: (u64, u64, String),
    ) {
        let supports = options.iter().any(|q| q.available && q.selectable);
        self.quality_state.playback_fallback = options.clone();
        self.quality_state.context = context;
        self.quality_options = options;
        self.supports_quality_switch = supports;
        self.qualities = selectable_ids(&self.quality_options, supports);
    }

    /// 打开音质面板或歌词页时按需查询单曲音质，30 秒内且上下文未变时直接复用缓存。
    pub fn refresh_qualities(&mut self, song: Song) {
        if !self.ready
            || !self
                .plugins
                .iter()
                .any(|p| p.id == song.source && p.enabled && !p.lx)
        {
            return;
        }
        let key = song_key(&song);
        let context = (self.plugin_ver, self.account_ver, song.source.clone());
        if self.quality_state.is_fresh(&key, &context) {
            return;
        }
        let payload = song.request();
        self.quality_state.song_key.clone_from(&key);
        self.cancel(Group::Qualities);
        self.submit(Group::Qualities, move |task| {
            let Ok(root) = task
                .http
                .post("/api/playback/qualities", &json!({"song": payload}))
            else {
                // 查询失败时仅在当前尚无列表时回退到起播返回的档位。
                return task.deliver(move |o| {
                    if o.quality_state.song_key == key
                        && o.quality_options.is_empty()
                        && !o.quality_state.playback_fallback.is_empty()
                    {
                        let fb = o.quality_state.playback_fallback.clone();
                        o.apply_fallback_qualities(fb, context);
                    }
                });
            };
            let catalog = parse_catalog(&root);
            task.deliver(move |o| {
                if o.quality_state.song_key != key
                    || (o.plugin_ver, o.account_ver, o.playing_source.clone()) != context
                {
                    return;
                }
                o.apply_quality_catalog(catalog, context);
            })
        });
    }

    pub(super) fn apply_quality_catalog(
        &mut self,
        catalog: QualityCatalog,
        context: (u64, u64, String),
    ) {
        self.quality_state.context = context;
        self.quality_state.refresh_after = Some(Instant::now() + QUALITY_CACHE_TTL);
        self.quality_state.playback_fallback.clear();
        self.supports_quality_switch = catalog.supports_switch;
        self.qualities = selectable_ids(&catalog.options, catalog.supports_switch);
        self.quality_options = catalog.options;
    }

    pub fn cancel_playback(&mut self) {
        self.cancel(Group::Playback);
        self.cancel(Group::Comments);
        self.cancel(Group::Qualities);
        self.playing_source.clear();
        self.playback = None;
        self.resolved = false;
        self.lyrics = None;
        self.comments.clear();
        self.local_notes.clear();
        self.comment_total = 0;
        self.qualities.clear();
        self.quality_options.clear();
        self.supports_quality_switch = false;
        self.current_quality_id.clear();
        self.quality_state.clear();
    }

    pub fn take_playback(&mut self) -> Option<Playback> {
        self.playback.take()
    }

    pub fn take_lyrics(&mut self) -> Option<String> {
        if self.resolved && self.playback.is_none() {
            self.lyrics.take()
        } else {
            None
        }
    }
}

pub(super) fn parse_comments(root: &Value) -> Vec<CommentItem> {
    let pick = |vals: &[&Value]| vals.iter().map(|v| string(v)).find(|s| !s.is_empty());
    array(&root["items"])
        .filter_map(|row| {
            let body = pick(&[&row["content"], &row["text"]])?;
            let author = pick(&[
                &row["user"]["nickname"],
                &row["user"]["name"],
                &row["author"],
                &row["nickname"],
            ])
            .unwrap_or_else(|| "听友".into());
            let avatar = [
                &row["user"]["avatarUrl"],
                &row["user"]["avatar"],
                &row["user"]["avatar_url"],
                &row["user"]["picUrl"],
                &row["avatarUrl"],
                &row["avatar"],
                &row["userPic"],
                &row["picUrl"],
            ]
            .into_iter()
            .map(|v| normalize_image_url(&string(v)))
            .find(|s| !s.is_empty())
            .unwrap_or_default();
            Some(CommentItem {
                author,
                avatar,
                body,
            })
        })
        .take(100)
        .collect()
}

impl Online {
    pub fn comments(&mut self, song: Song, latest: bool) {
        self.cancel(Group::Comments);
        self.comments.clear();
        let active_key = song_key(&song);
        self.submit(Group::Comments, move |task| {
            let root = task.http.post(
                "/api/comments",
                &json!({
                    "song": song.request(),
                    "sort": if latest { "latest" } else { "hot" },
                    "limit": 25,
                    "offset": 0
                }),
            )?;
            let total = root["total"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or_default();
            let items = parse_comments(&root);
            task.deliver(move |o| {
                if o.quality_state.song_key.is_empty() || o.quality_state.song_key == active_key {
                    o.comment_total = total.max(items.len());
                    o.comments = items;
                }
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_prefers_dynamic_then_profile_and_hides_when_unsupported() {
        let dynamic = json!({
            "sourceName": "模拟源",
            "qualities": [
                {"id": " hires ", "label": "Hi-Res"},
                {"id": "hires", "label": "重复"},
                {"id": "lossless", "label": "无损", "selectable": false}
            ],
            "profile": {"qualities": [{"id": "standard", "label": "标准"}]}
        });
        let c = parse_catalog(&dynamic);
        assert!(c.supports_switch);
        assert_eq!(c.options.len(), 2);
        assert_eq!(c.options[0].id, "hires");
        assert_eq!(selectable_ids(&c.options, c.supports_switch), ["hires"]);

        let profile_only = json!({
            "profile": {"qualities": [{"id": "standard", "label": "标准"}]}
        });
        let c2 = parse_catalog(&profile_only);
        assert!(c2.supports_switch);
        assert_eq!(
            selectable_ids(&c2.options, c2.supports_switch),
            ["standard"]
        );

        let disabled = json!({
            "supportsQualitySwitch": false,
            "qualities": [{"id": "lossless", "label": "无损"}]
        });
        let c3 = parse_catalog(&disabled);
        assert!(!c3.supports_switch);
        assert!(selectable_ids(&c3.options, c3.supports_switch).is_empty());

        let empty = json!({"qualities": []});
        let c4 = parse_catalog(&empty);
        assert!(!c4.supports_switch && c4.options.is_empty());
    }

    #[test]
    fn quality_cache_respects_ttl_and_context_invalidation() {
        let mut o = Online {
            playing_source: "src".into(),
            ..Default::default()
        };
        let song = Song {
            source: "src".into(),
            id: "1".into(),
            ..Default::default()
        };
        let key = song_key(&song);
        let ctx = (o.plugin_ver, o.account_ver, "src".to_string());
        o.quality_state.song_key.clone_from(&key);
        o.apply_quality_catalog(
            parse_catalog(&json!({"qualities":[{"id":"lossless"}]})),
            ctx.clone(),
        );
        assert!(o.quality_state.is_fresh(&key, &ctx));
        assert_eq!(o.qualities, ["lossless"]);
        o.quality_state.invalidate_cache();
        assert!(!o.quality_state.is_fresh(&key, &ctx));
        // 插件明确撤回档位后应清空菜单。
        o.apply_quality_catalog(parse_catalog(&json!({"qualities":[]})), ctx);
        assert!(o.qualities.is_empty() && !o.supports_quality_switch);
    }

    #[test]
    fn proxy_and_quality_must_match_request() {
        let mut row = json!({"sourceId":"test","status":"playable","audio":{
            "quality":" lossless ","proxiedUrl":"/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef"
        }});
        assert!(ticket(&row, 56000, "test", "lossless").is_ok());
        assert!(ticket(&row, 56000, "other", "lossless").is_err());
        assert!(ticket(&row, 56000, "test", "higher").is_err());
        row["status"] = json!("trial_only");
        assert!(ticket(&row, 56000, "test", "lossless").is_err());
        assert!(ticket(&row, 56000, "test", "").is_ok());
        row["audio"]["proxiedUrl"] = json!("http://example.invalid/audio");
        assert!(ticket(&row, 56000, "test", "").is_err());
    }

    #[test]
    fn parse_comments_preserves_user_avatars_and_normalizes_urls() {
        let root = json!({
            "items": [
                {
                    "user": { "nickname": "听友甲", "avatarUrl": "//img.example.test/a.jpg" },
                    "content": "前奏真绝"
                },
                {
                    "author": "听友乙",
                    "userPic": "http://img.example.test/{size}/b.jpg",
                    "content": "单曲循环"
                }
            ]
        });
        let parsed = parse_comments(&root);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].author, "听友甲");
        assert_eq!(parsed[0].avatar, "https://img.example.test/a.jpg");
        assert_eq!(parsed[0].body, "前奏真绝");
        assert_eq!(parsed[1].author, "听友乙");
        assert_eq!(parsed[1].avatar, "http://img.example.test/400/b.jpg");
    }
}
