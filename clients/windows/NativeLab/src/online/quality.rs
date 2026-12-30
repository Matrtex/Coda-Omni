// 平台能力与单曲动态音质解析、30 秒缓存、播放优先与切换失败保护。
use super::{engine::Group, string, valid_id, Online, Playback, Result, Song};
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
    lx: bool,
    context: (u64, u64, String),
    refresh_after: Option<Instant>,
    playback_fallback: Vec<QualityOption>,
    error: Option<String>,
    playback_error: Option<(String, String)>,
    lyrics_settled_key: Option<String>,
    lyrics_requested_key: Option<String>,
}

impl QualityState {
    pub(super) fn clear(&mut self) {
        self.lx = false;
        self.song_key.clear();
        self.context = (0, 0, String::new());
        self.refresh_after = None;
        self.playback_fallback.clear();
        self.error = None;
        self.playback_error = None;
        self.lyrics_settled_key = None;
        self.lyrics_requested_key = None;
    }

    pub(super) fn invalidate_cache(&mut self) {
        self.refresh_after = None;
        self.context = (0, 0, String::new());
    }

    pub(super) fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    pub(super) fn take_playback_error(&mut self) -> Option<(String, String)> {
        self.playback_error.take()
    }

    pub(super) fn matches_or_empty(&self, active_key: &str) -> bool {
        self.song_key.is_empty() || self.song_key == active_key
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
        let id = if item.is_string() { string(item) } else { string(&item["id"]) };
        if !valid_id(&id) || !seen.insert(id.clone()) {
            continue;
        }
        let label = string(&item["label"]);
        let available = item["available"] != false;
        let selectable = item["selectable"] != false;
        let mut reason = string(&item["reason"]);
        if (!available || !selectable) && reason.is_empty() {
            reason = "暂不可用".to_owned();
        }
        list.push(QualityOption {
            label: if label.is_empty() { id.clone() } else { label },
            id,
            detail: string(&item["detail"]),
            badge: string(&item["badge"]),
            available,
            selectable,
            requires_vip: item["requiresVip"] == true,
            reason,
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
    } else if profile.is_object() {
        // 动态项只有内部编号时仅补同源名称；静态 profile 中显式不可用且不可选的档位被省略时置灰保留。
        let levels = parse_options(profile, "qualities");
        for opt in options.iter_mut().filter(|q| q.label.eq_ignore_ascii_case(&q.id)) {
            if let Some(level) = super::declared_quality(&levels, &opt.id) {
                opt.label.clone_from(&level.label);
            }
        }
        let mut head = Vec::new();
        let mut tail = Vec::new();
        for (idx, level) in levels.iter().enumerate() {
            if level.available || level.selectable
                || options.iter().any(|q| q.id.eq_ignore_ascii_case(&level.id))
            {
                continue;
            }
            let mut disabled = level.clone();
            disabled.available = false;
            disabled.selectable = false;
            if disabled.reason.trim().is_empty() {
                disabled.reason = "暂不可用".to_owned();
            }
            if idx == 0 { head.push(disabled); } else { tail.push(disabled); }
        }
        if !head.is_empty() {
            head.append(&mut options);
            options = head;
        }
        options.append(&mut tail);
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

fn is_preview(root: &Value) -> bool {
    root["status"] == "trial_only"
        || root["audio"]["isTrial"] == true
        || root["audio"]["isPreview"] == true
        || root["isPreview"] == true
}

pub(super) fn ticket(root: &Value, port: u16, source: &str, quality: &str) -> Result<String> {
    let audio = &root["audio"];
    if root["sourceId"] != source
        || !matches!(root["status"].as_str(), Some("playable" | "trial_only"))
    {
        return Err("该音乐源暂时无法播放");
    }
    let returned = string(&audio["quality"]);
    if !quality.is_empty() && is_preview(root) {
        return Err("所选档位仅返回试听，已保留当前播放");
    }
    if !quality.is_empty() && returned != quality.trim() {
        return Err("当前曲目暂不支持所选音质");
    }
    let path = audio["proxiedUrl"].as_str().unwrap_or_default();
    let candidate = format!("http://127.0.0.1:{port}{path}");
    if coda_native::segments::base(&candidate).is_some() { return Ok(candidate); }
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
    pub fn take_quality_error(&mut self) -> Option<String> { self.quality_state.take_error() }
    pub fn take_playback_error(&mut self) -> Option<(String, String)> { self.quality_state.take_playback_error() }
    pub fn has_unapplied_lyrics(&self) -> bool { self.lyrics.is_some() }

    /// 当指定曲目的在线 /api/lyrics/resolve 明确返回（有词或无词/失败）且已消费完毕时返回 true。
    pub fn lyrics_settled_for(&self, song: &Song) -> bool {
        let key = song_key(song);
        self.quality_state.lyrics_settled_key.as_deref() == Some(key.as_str())
            && self.lyrics.is_none()
            && !self.loading_lyrics()
    }

    /// 舞台打开但曲目尚未起播解析时，按曲目键单次触发在线歌词拉取，避免长期停留在加载态。
    pub fn ensure_lyrics(&mut self, song: &Song) {
        if !self.ready || self.loading_lyrics() || self.lyrics_settled_for(song) { return; }
        let key = song_key(song);
        if self.quality_state.lyrics_requested_key.as_deref() == Some(key.as_str()) { return; }
        if !self.plugins.iter().any(|p| p.id == song.source && p.enabled && !p.lx) {
            self.quality_state.lyrics_settled_key = Some(key);
            return;
        }
        self.quality_state.song_key.clone_from(&key);
        self.fetch_lyrics(key, song.request());
    }

    #[cfg(test)]
    pub fn mark_lyrics_settled_for_test(&mut self, song: &Song) {
        self.quality_state.lyrics_settled_key = Some(song_key(song));
    }

    pub fn starting_sources(&self) -> bool {
        self.is_starting() || (self.plugins.is_empty() && self.group_active(Group::Sources))
    }

    pub fn play(&mut self, song: Song, quality: &str) { self.resolve_song(song, quality, false); }

    /// 切歌时优先交付播放地址，音频确认后再顺序拉取歌词，避免串行插件阻塞起播。
    pub fn resolve_song(&mut self, song: Song, quality: &str, switching: bool) {
        if switching {
            self.cancel(Group::Playback);
            self.playback = None;
            self.quality_state.error = None;
        } else {
            self.cancel_playback();
        }
        let active_key = song_key(&song);
        if !self
            .plugins
            .iter()
            .any(|p| p.id == song.source && p.enabled && !p.lx)
        {
            self.status = "该音源已停用或被移除".into();
            if switching {
                self.quality_state.error = Some(self.status.clone());
            } else {
                if !self.ready {
                    self.status = "插件服务尚未就绪，请稍后重试".into();
                }
                self.quality_state.lyrics_settled_key = Some(active_key.clone());
                self.quality_state.playback_error = Some((active_key, self.status.clone()));
            }
            return;
        }
        let source_id = song.source.clone();
        self.playing_source.clone_from(&source_id);
        self.quality_state.song_key.clone_from(&active_key);
        let requested = quality.trim().to_string();
        let has_player = self.player_target(&song).is_some();
        let allow_lx = self.plugins.iter().any(|p| p.lx && p.enabled);
        let payload = song.request();
        let lyrics_request = payload.clone();
        self.status = if switching { "正在切换音质…" } else { "" }.into();
        let submitted = self.submit(Group::Playback, move |task| {
            coda_native::audio::Player::prime_output();
            let automatic = requested.is_empty();
            let root = match task.http.post_with_error_body(
                "/api/playback/resolve",
                &json!({
                    "song": payload,
                    "quality": requested,
                    "preferHighestAvailable": !switching,
                    "allowCrossSourceFallback": false,
                    "allowLxFallback": allow_lx,
                    "allowQualityDowngrade": automatic || !switching
                }),
            ) {
                Ok(v) => v,
                Err(e) => {
                    let e = if has_player {
                        format!("{e}，可在官方播放器中查看")
                    } else {
                        e
                    };
                    crate::diag_log::log_warn(
                        "playback",
                        &format!("resolve failed source={} err={e}", song.source),
                    );
                    let _ = task.deliver(move |o| {
                        if o.quality_state.song_key == active_key {
                            if switching {
                                o.quality_state.error = Some(e);
                            } else {
                                o.quality_state.lyrics_settled_key = Some(active_key.clone());
                                o.quality_state.playback_error = Some((active_key, e));
                            }
                        }
                    });
                    return Ok(());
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
                    let msg = e.to_string();
                    let _ = task.deliver(move |o| {
                        if o.quality_state.song_key == active_key {
                            if switching {
                                o.quality_state.error = Some(msg);
                            } else {
                                o.quality_state.lyrics_settled_key = Some(active_key.clone());
                                o.quality_state.playback_error = Some((active_key, msg));
                            }
                        }
                    });
                    return Ok(());
                }
            };
            let lx = root["audio"]["lxSourceId"].is_string();
            let parsed_options = parse_options(&root, "availableQualities");
            let actual_quality = string(&root["audio"]["quality"]);
            let resolved_actual = string(&root["audio"]["actualQuality"]);
            let quality_label = super::declared_quality(&parsed_options, &actual_quality)
                .filter(|q| !q.label.eq_ignore_ascii_case(&actual_quality))
                .map(|q| q.label.clone())
                .unwrap_or_else(|| string(&root["audio"]["qualityLabel"]));
            let trial = is_preview(&root);
            let resolved_cover = [
                &root["song"]["cover"],
                &root["song"]["coverUrl"],
                &root["song"]["picUrl"],
                &root["cover"],
                &root["coverUrl"],
                &root["audio"]["cover"],
            ]
            .into_iter()
            .map(string)
            .find(|s| !s.is_empty())
            .map(|s| super::normalize_image_url(&s))
            .unwrap_or_default();
            let key_for_audio = active_key.clone();
            task.deliver(move |o| {
                if o.quality_state.song_key != key_for_audio {
                    return;
                }
                let mut song = song;
                if song.cover.is_empty() && !resolved_cover.is_empty() {
                    song.cover = resolved_cover;
                }
                o.playback = Some(Playback {
                    song,
                    url,
                    lrc: o.lyrics.take().unwrap_or_default(),
                    quality: actual_quality,
                    actual_quality: resolved_actual,
                    quality_label,
                    is_preview: trial,
                    lx,
                    switching,
                    options: parsed_options,
                });
                if !switching {
                    o.fetch_lyrics(key_for_audio, lyrics_request);
                }
            })
        });
        if !submitted {
            let error = "无法提交播放请求，请稍后重试".to_owned();
            if switching {
                self.quality_state.error = Some(error);
            } else {
                self.quality_state.playback_error = Some((self.quality_state.song_key.clone(), error));
            }
        }
    }

    /// 歌词解析使用独立 Group::Lyrics 通道，避免慢速歌词上游阻塞起播与切歌；无论有词、空词或失败都显式结算当前曲目键。
    fn fetch_lyrics(&mut self, active_key: String, lyrics_request: Value) {
        self.cancel(Group::Lyrics);
        self.quality_state.lyrics_requested_key = Some(active_key.clone());
        self.quality_state.lyrics_settled_key = None;
        self.submit(Group::Lyrics, move |task| {
            let found = task
                .http
                .post(
                    "/api/lyrics/resolve",
                    &json!({
                        "song": lyrics_request,
                        "allowCommunityFallback": true
                    }),
                )
                .ok()
                .and_then(|root| super::ops::extract_lyrics_payload(&root));
            task.deliver(move |o| {
                if o.quality_state.song_key != active_key {
                    return;
                }
                o.quality_state.lyrics_settled_key = Some(active_key);
                if let Some(lrc) = found {
                    if let Some(p) = &mut o.playback {
                        p.lrc = lrc;
                    } else {
                        o.lyrics = Some(lrc);
                    }
                }
            })
        });
    }

    /// 只有实际接纳的起播回执才能更新音质，切档仍等待播放器确认。
    pub(crate) fn activate_playback(&mut self, p: &mut Playback) {
        self.quality_state.lx = p.lx;
        if p.lx {
            self.cancel(Group::Qualities);
        }
        self.current_quality_id.clone_from(&p.quality);
        self.current_quality_label.clone_from(&p.quality_label);
        self.current_actual_quality_id.clone_from(&p.actual_quality);
        self.current_preview = p.is_preview;
        self.resolved = true;
        let key = song_key(&p.song);
        let context = (self.plugin_ver, self.account_ver, p.song.source.clone());
        let dynamic = self.quality_state.is_fresh(&key, &context);
        if p.lx || !dynamic {
            self.apply_fallback_qualities(std::mem::take(&mut p.options), context);
        }
        self.status = if p.is_preview && self.player_target(&p.song).is_some() {
            "当前仅试听，整曲请在官方播放器中确认订阅与可用性".to_owned()
        } else if p.is_preview {
            self.preview_message().to_owned()
        } else {
            String::new()
        };
    }

    pub(crate) fn bind_cached_song(&mut self, song: &Song, quality: String, actual_quality: String) {
        self.cancel_playback();
        self.playing_source.clone_from(&song.source);
        self.quality_state.song_key = song_key(song);
        self.current_quality_id = quality;
        self.current_actual_quality_id = actual_quality;
        self.current_preview = false;
        self.resolved = true;
        self.status.clear();
    }

    fn apply_fallback_qualities(
        &mut self,
        options: Vec<QualityOption>,
        context: (u64, u64, String),
    ) {
        // 起播响应只有静态档位，固定档位或试听时不得抢在单曲查询前开放音质切换。
        let fixed = !self.quality_state.lx && self.plugins.iter().any(|p| {
            p.id == context.2 && p.enabled && !p.lx && p.fixed_quality
        });
        let supports = !fixed && !self.current_preview && options.iter().any(|q| q.available && q.selectable);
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
        if (self.quality_state.lx && self.quality_state.song_key == key) || self.quality_state.is_fresh(&key, &context) {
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
                        && (o.plugin_ver, o.account_ver, o.playing_source.clone()) == context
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
        self.prefetch(None);
        self.warm_queue = None;
        self.cancel(Group::Playback);
        self.cancel(Group::Lyrics);
        self.cancel(Group::Comments);
        self.cancel(Group::Qualities);
        self.playing_source.clear();
        self.playback = None;
        self.resolved = false;
        self.lyrics = None;
        self.comments.clear();
        self.reset_composer();
        self.comment_total = 0;
        self.comments_has_more = false;
        self.comments_loading_more = false;
        self.comment_cursor = None;
        self.comment_count_requested = None;
        self.qualities.clear();
        self.quality_options.clear();
        self.supports_quality_switch = false;
        self.current_quality_id.clear();
        self.current_quality_label.clear();
        self.pending_quality_label = None;
        self.current_actual_quality_id.clear();
        self.current_preview = false;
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

#[cfg(test)]
#[path = "quality_tests.rs"]
mod tests;
