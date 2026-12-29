// 在线桥接附加变更操作：云端红心收藏回写、离线诊断日志快照拉取与插件版本诊断摘要同步。
use super::{engine::Group, string, Online, Song};
use serde_json::json;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LikeResult {
    Pending,
    Local,
    Synced,
    Failed,
}

pub(crate) struct LikeFeedback {
    pub track_id: usize,
    pub request: u64,
    pub result: LikeResult,
}

fn like_result(reply: &serde_json::Value, liked: bool) -> LikeResult {
    if reply["supported"] == false {
        LikeResult::Local
    } else if reply["ok"] == true && reply["liked"] == liked {
        LikeResult::Synced
    } else {
        LikeResult::Failed
    }
}

impl Online {
    /// 同步已安装插件的脱敏版本清单至离线诊断日志模块（绝不含账号昵称或凭据）。
    pub(super) fn sync_diag_plugins(&self) {
        let summary = self
            .plugins
            .iter()
            .filter(|p| !p.lx)
            .map(|p| {
                let ver = if p.version.is_empty() {
                    "0"
                } else {
                    p.version.as_str()
                };
                format!("{}@{}({})", p.id, ver, if p.enabled { "on" } else { "off" })
            })
            .collect::<Vec<_>>()
            .join(", ");
        crate::diag_log::update_plugins(summary);
    }

    /// 只有无需回写或插件明确不支持才走本地路径。提交失败不能当作写入成功。
    pub(crate) fn set_track_liked(
        &mut self,
        track_id: usize,
        song: &Song,
        liked: bool,
        request: u64,
    ) -> LikeResult {
        let Some(plugin) = self
            .plugins
            .iter()
            .find(|p| p.id == song.source && p.enabled && p.logged_in && p.has_library && !p.lx)
        else {
            return LikeResult::Local;
        };
        if !self.ready {
            return LikeResult::Failed;
        }
        let (owner, epoch) = (plugin.owner.clone(), plugin.epoch.clone());
        let source = song.source.clone();
        let payload = song.request();
        let queued = self.submit(Group::Mutation, move |task| {
            let reply = task.http.post_with_error_body(
                "/api/library/like",
                &json!({"sourceId": source, "song": payload, "liked": liked}),
            );
            let result = reply
                .as_ref()
                .map_or(LikeResult::Failed, |v| like_result(v, liked));
            if result == LikeResult::Failed {
                crate::diag_log::log_warn(
                    "library-like",
                    &format!("source={source} liked={liked} write failed"),
                );
            }
            task.deliver(move |o| {
                let result = if o.session_matches(&source, &owner, &epoch) {
                    result
                } else {
                    LikeResult::Failed
                };
                o.like_feedback.push_back(LikeFeedback {
                    track_id,
                    request,
                    result,
                });
            })
        });
        if queued {
            LikeResult::Pending
        } else {
            LikeResult::Failed
        }
    }

    pub fn take_like_feedback(&mut self) -> Option<LikeFeedback> {
        self.like_feedback.pop_front()
    }

    /// 异步抓取 bridge-rs 脱敏日志并在后台线程打包导出诊断报告；桥接未就绪时自动降级纯本地导出。
    pub fn export_diagnostics(&mut self) {
        if !self.ready {
            crate::diag_log::export_diagnostics_async(None);
            return;
        }
        let submitted = self.submit(Group::Mutation, |task| {
            let bridge_logs = task.http.get("/api/logs").ok().and_then(|mut v| {
                crate::diag_log::redact_json_value(&mut v);
                serde_json::to_string_pretty(&v).ok()
            });
            let notice = crate::diag_log::export_diagnostics_now(bridge_logs);
            let _ = task.deliver(move |o| {
                o.diag_notice = Some(notice);
            });
            Ok(())
        });
        if !submitted {
            crate::diag_log::export_diagnostics_async(None);
        }
    }

    pub fn take_diag_notice(&mut self) -> Option<String> {
        self.diag_notice
            .take()
            .or_else(crate::diag_log::poll_export_notice)
    }
}

pub(super) fn parse_popularity(v: &serde_json::Value) -> Option<u8> {
    v.as_u64()
        .or_else(|| {
            v.as_f64()
                .filter(|f| f.is_finite() && *f >= 0.0)
                .map(|f| f.round() as u64)
        })
        .filter(|&n| n <= 100)
        .map(|n| n as u8)
}

fn pick_str(v: &serde_json::Value) -> String {
    let direct = string(v);
    if !direct.is_empty() {
        return direct;
    }
    let text = string(&v["text"]);
    if text.is_empty() {
        string(&v["lyric"])
    } else {
        text
    }
}

/// 从 `/api/lyrics/resolve` 载荷提取歌词，严格优先保留逐字格式（YRC/QRC/KRC/TTML/LRCX），避免被降级为纯行级 LRC。
pub(super) fn extract_lyrics_payload(root: &serde_json::Value) -> Option<String> {
    let lyrics = &root["lyrics"];
    if lyrics.is_null() {
        return None;
    }
    let main_text = pick_str(&lyrics["main"]);
    let lrc = pick_str(&lyrics["lrc"]);
    // 插件格式声明与实际时间片可能不符。仅在多轨竞争时，用后台解析器验证后再缓存。
    let fields =
        ["yrc", "qrc", "krc", "ttml", "lrcx", "verbatim"].map(|key| pick_str(&lyrics[key]));
    let (chosen, embedded) =
        crate::media::preferred_lyrics(std::iter::once(&main_text).chain(&fields).chain([&lrc]))?;
    let translation = ["translation", "tlyric", "trans"]
        .into_iter()
        .map(|k| pick_str(&lyrics[k]))
        .find(|s| !s.is_empty())
        .unwrap_or(embedded);
    let romanization = ["romanization", "romalrc", "roma"]
        .into_iter()
        .map(|k| pick_str(&lyrics[k]))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let credits: Vec<_> = [&main_text, &lrc]
        .into_iter()
        .filter(|raw| !raw.is_empty() && *raw != chosen)
        .flat_map(|raw| crate::media::credit_headers(raw))
        .collect();
    if credits.is_empty() && translation.is_empty() && romanization.is_empty() {
        return Some(chosen.clone());
    }
    let mut packet = json!({
        "main": chosen,
        "translation": translation,
        "romanization": romanization
    });
    if !credits.is_empty() {
        packet["credits"] = json!(credits);
        let merged = packet.to_string();
        if merged.len() <= crate::media::MAX_LRC {
            return Some(merged);
        }
        packet.as_object_mut()?.remove("credits");
    }
    if !translation.is_empty() || !romanization.is_empty() {
        let bilingual = packet.to_string();
        if bilingual.len() <= crate::media::MAX_LRC {
            return Some(bilingual);
        }
    }
    Some(chosen.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_prefers_actual_timestamps_over_a_format_hint() {
        let yrc = "[1000,1000](1000,250,0)数(1250,750,0)雨";
        let payload = json!({"lyrics":{
            "main":{"format":"yrc","text":"[00:01]数雨"},
            "ttml":"<tt><p begin='1s'>数雨</p></tt>",
            "qrc":"[1000,1000]数雨",
            "yrc":yrc,
            "translation":"[00:01]Count the rain"
        }});
        let raw = extract_lyrics_payload(&payload).unwrap();
        let packet: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(packet["main"], yrc);
        assert_eq!(packet["translation"], "[00:01]Count the rain");
        let mixed = json!({"lyrics":{
            "main":"<tt><p begin='1s'>数雨<span role='x-translation'>Count the rain</span></p></tt>",
            "yrc":yrc
        }});
        let raw = extract_lyrics_payload(&mixed).unwrap();
        let packet: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(packet["main"], yrc);
        assert_eq!(packet["translation"], "[0:01.000]Count the rain\n");
        let plain = json!({"lyrics":{"yrc":"invalid","lrc":"[00:01]数雨"}});
        assert_eq!(
            extract_lyrics_payload(&plain).as_deref(),
            Some("[00:01]数雨")
        );
    }

    #[test]
    fn credits_survive_selection_stream_cache_and_stage_scroll() {
        use crate::{
            media::Track,
            model::{Model, ROW},
        };
        use std::time::{Duration, Instant};
        let payload = json!({"lyrics":{
            "main":{"format":"yrc","text":"{\"t\":0,\"c\":[{\"tx\":\"作词：\"},{\"tx\":\"甲\"}]}\n[5000,1000](5000,500,0)丙(5500,500,0)丁"},
            "lrc":"[00:00]作词 : 甲\n[00:01]作曲：乙\n[00:04.9]不合并普通正文",
            "translation":"[00:05]译文",
            "romanization":"[00:05]pin"
        }});
        let packet = extract_lyrics_payload(&payload).unwrap();
        assert!(!packet.contains("不合并普通正文"));
        let mut m = Model::new();
        m.stage.open = true;
        let i = m.media.prepare_stream(
            "fixture",
            Track {
                path: Default::default(),
                title: "样例".into(),
                artist: String::new(),
                album: String::new(),
                duration: 15.,
            },
        );
        m.media.queue = vec![i];
        m.media.apply_lyrics(&packet);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !m.media.lyrics_settled() {
            m.media.poll();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            m.lines(),
            &[
                (0., "作词：甲".into()),
                (1., "作曲：乙".into()),
                (5., "丙丁".into())
            ]
        );
        assert_eq!(m.media.translations, ["", "", "译文"]);
        assert_eq!(m.media.romanizations, ["", "", "pin"]);
        assert_eq!(m.media.word_progress(2, 5.25), Some(0.25));
        for (at, active) in [(0., 0), (2., 1), (4.999, 1), (5., 2), (0., 0)] {
            m.media.position = at;
            assert_eq!(m.active(), active);
            for _ in 0..120 {
                m.tick(1. / 60.);
            }
            assert!((m.lyrics.offset - active as f32 * ROW).abs() < 0.1);
        }
    }

    #[test]
    fn like_result_requires_matching_confirmation() {
        assert_eq!(
            like_result(&json!({"supported":false}), true),
            LikeResult::Local
        );
        for liked in [true, false] {
            assert_eq!(
                like_result(&json!({"ok": true, "liked": liked}), liked),
                LikeResult::Synced
            );
            for invalid in [
                json!({}),
                json!({"ok": true}),
                json!({"ok": false}),
                json!({"ok": true, "liked": !liked}),
            ] {
                assert_eq!(like_result(&invalid, liked), LikeResult::Failed);
            }
        }
    }

    #[test]
    fn credits_only_supplement_explicit_roles_and_respect_the_stream_budget() {
        let yrc = "[5000,1000](5000,1000,0)甲";
        let mut payload = json!({"lyrics":{
            "main":{"format":"lrc","text":"[00:00]标题\n[00:05]甲"},
            "yrc":{"lyric": yrc},
            "lrc":{"lyric":"[00:00]歌手\n[00:05]甲"}
        }});
        assert_eq!(extract_lyrics_payload(&payload).as_deref(), Some(yrc));
        payload["lyrics"]["main"]["text"] = json!("[00:00]作曲：甲\n[00:05]甲");
        payload["lyrics"]["lrc"]["lyric"] = json!("[00:01]编曲：乙\n[00:05]甲");
        let packet = extract_lyrics_payload(&payload).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&packet).unwrap();
        assert_eq!(
            parsed["credits"],
            json!([[0, "作曲：甲"], [1000, "编曲：乙"]])
        );
        assert_eq!(parsed["main"], yrc);

        let large = "x".repeat(crate::media::MAX_LRC - 128);
        payload["lyrics"]["translation"] = json!(large);
        payload["lyrics"]["lrc"] = json!(format!("[00:01]编曲：{}", "乙".repeat(128)));
        let packet = extract_lyrics_payload(&payload).unwrap();
        assert!(packet.len() <= crate::media::MAX_LRC);
        let parsed: serde_json::Value = serde_json::from_str(&packet).unwrap();
        assert_eq!(
            parsed["translation"].as_str().map(str::len),
            Some(large.len())
        );
        assert_eq!(parsed["main"], yrc);
    }

    #[test]
    fn extract_lyrics_payload_prefers_verbatim_yrc_qrc_krc_over_plain_lrc() {
        let with_yrc = json!({
            "lyrics": {
                "lrc": "[00:01.00]早到的u",
                "yrc": "[1000,1200](1000,300,0)早(1300,300,0)到(1600,300,0)的(1900,300,0)u",
                "tlyric": "[00:01.00]early u"
            }
        });
        let extracted = extract_lyrics_payload(&with_yrc).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&extracted).unwrap();
        assert!(parsed["main"].as_str().unwrap().contains("(1000,300,0)早"));
        assert_eq!(parsed["translation"], "[00:01.00]early u");

        // 若 main.text 为纯行级 LRC 但同载荷存在 qrc，优先使用 qrc。
        let main_plain_with_qrc = json!({
            "lyrics": {
                "main": { "text": "[00:01.00]沦为 说拜拜", "format": "lrc" },
                "qrc": "[1000,2000]沦(1000,400)为(1400,400) (1800,100)说(1900,400)拜(2300,400)拜(2700,300)"
            }
        });
        let extracted2 = extract_lyrics_payload(&main_plain_with_qrc).unwrap();
        assert!(extracted2.contains("沦(1000,400)"));

        // 仅含普通 LRC 时原样返回。
        let plain_only = json!({ "lyrics": { "lrc": "[00:05.00]普通行级歌词" } });
        assert_eq!(
            extract_lyrics_payload(&plain_only).as_deref(),
            Some("[00:05.00]普通行级歌词")
        );
    }

    #[test]
    fn ttml_songwriter_credit_lrc_is_preserved_as_first_line_without_overwrite() {
        use crate::{media::Track, model::Model};
        use std::time::{Duration, Instant};

        for first_begin in ["12.5s", "0.0s"] {
            let ttml = format!(
                "<tt><body><div><p begin=\"{first_begin}\" end=\"16.0s\"><span begin=\"{first_begin}\" end=\"13.0s\">青</span><span begin=\"13.0s\" end=\"16.0s\">花</span></p></div></body></tt>"
            );
            let payload = json!({
                "lyrics": {
                    "main": { "format": "ttml", "text": ttml },
                    "ttml": ttml,
                    "lrc": "[00:00.00]词曲：周杰伦 / 方文山",
                    "provider": "AMLL TTML DB"
                }
            });
            let packet = extract_lyrics_payload(&payload).expect("应提取 TTML 与词曲署名载荷");
            let parsed: serde_json::Value = serde_json::from_str(&packet).unwrap();
            assert_eq!(parsed["credits"], json!([[0, "词曲：周杰伦 / 方文山"]]));

            let mut m = Model::new();
            let i = m.media.prepare_stream(
                "fixture-ttml",
                Track {
                    path: Default::default(),
                    title: "青花瓷".into(),
                    artist: "周杰伦".into(),
                    album: String::new(),
                    duration: 220.,
                },
            );
            m.media.queue = vec![i];
            m.media.apply_lyrics(&packet);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !m.media.lyrics_settled() {
                m.media.poll();
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(m.lines().len(), 2, "first_begin={first_begin}");
            assert_eq!(m.lines()[0], (0.0, "词曲：周杰伦 / 方文山".into()));
            assert_eq!(m.lines()[1].1, "青花");
        }
    }

    #[test]
    fn parse_popularity_preserves_0_to_100_and_omits_absent() {
        assert_eq!(parse_popularity(&json!(98)), Some(98));
        assert_eq!(parse_popularity(&json!(0)), Some(0));
        assert_eq!(parse_popularity(&json!(74.6)), Some(75));
        assert_eq!(parse_popularity(&json!(101)), None);
        assert_eq!(parse_popularity(&json!(-5)), None);
        assert_eq!(parse_popularity(&serde_json::Value::Null), None);
    }
}
