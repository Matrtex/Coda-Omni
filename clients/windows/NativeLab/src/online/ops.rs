// 在线桥接附加变更操作：云端红心收藏回写、离线诊断日志快照拉取与插件版本诊断摘要同步。
use super::{engine::Group, string, Online, Song};
use serde_json::json;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LikeFeedback {
    pub track_id: usize,
    pub attempted_liked: bool,
    pub message: String,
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

    /// 异步执行云端红心收藏写入（Group::Mutation，零 UI 阻塞）；插件显式拒绝时返回回滚提示，不支持则静默保留本地状态。
    pub fn set_track_liked(&mut self, track_id: usize, song: Song, liked: bool) -> bool {
        if !self.ready
            || !self
                .plugins
                .iter()
                .any(|p| p.id == song.source && p.enabled && p.logged_in && !p.lx)
        {
            return false;
        }
        let source_id = song.source.clone();
        let payload = song.request();
        self.submit(Group::Mutation, move |task| {
            let resp = task.http.post_with_error_body(
                "/api/library/like",
                &json!({
                    "sourceId": source_id,
                    "song": payload,
                    "liked": liked,
                }),
            );
            let (cloud_ok, feedback) = match resp {
                Ok(val) => {
                    let ok = val["ok"] == true;
                    let supported = val["supported"] != false;
                    if ok || !supported {
                        (ok, None)
                    } else {
                        let msg = string(&val["message"]);
                        let err = string(&val["error"]);
                        let detail = if !msg.is_empty() {
                            msg
                        } else if !err.is_empty() {
                            err
                        } else {
                            "云端收藏同步失败".into()
                        };
                        (
                            false,
                            Some(LikeFeedback {
                                track_id,
                                attempted_liked: liked,
                                message: detail,
                            }),
                        )
                    }
                }
                Err(err) => (
                    false,
                    Some(LikeFeedback {
                        track_id,
                        attempted_liked: liked,
                        message: err,
                    }),
                ),
            };
            if cloud_ok {
                let _ = task.deliver(move |o| o.adjust_likes_summary(liked));
            }
            if let Some(fb) = feedback {
                crate::diag_log::log_warn(
                    "library-like",
                    &format!("source={source_id} liked={liked} rejected: {}", fb.message),
                );
                let _ = task.deliver(move |o| {
                    o.like_feedback.push_back(fb);
                });
            }
            Ok(())
        })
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

fn looks_verbatim(text: &str) -> bool {
    let trimmed = text.trim_start();
    if trimmed.starts_with('<') {
        return true;
    }
    trimmed.lines().take(24).any(|line| {
        let l = line.trim();
        let Some((head, body)) = l.strip_prefix('[').and_then(|s| s.split_once(']')) else {
            return false;
        };
        (head.contains(',') && (body.contains('(') || body.contains('<')))
            || (body.contains('<') && body.contains('>'))
    })
}

fn pick_str(v: &serde_json::Value) -> String {
    let direct = string(v);
    if !direct.is_empty() {
        return direct;
    }
    string(&v["text"])
}

/// 从 `/api/lyrics/resolve` 载荷提取歌词，严格优先保留逐字格式（YRC/QRC/KRC/TTML/LRCX），避免被降级为纯行级 LRC。
pub(super) fn extract_lyrics_payload(root: &serde_json::Value) -> Option<String> {
    let lyrics = &root["lyrics"];
    if lyrics.is_null() {
        return None;
    }
    let main_text = pick_str(&lyrics["main"]);
    let main_fmt = string(&lyrics["main"]["format"]).to_ascii_lowercase();
    let main_is_verbatim = !main_text.is_empty()
        && (matches!(
            main_fmt.as_str(),
            "yrc" | "qrc" | "krc" | "ttml" | "lrcx" | "enhanced" | "verbatim"
        ) || looks_verbatim(&main_text));

    let verbatim_field = ["yrc", "qrc", "krc", "ttml", "lrcx", "verbatim"]
        .into_iter()
        .map(|k| pick_str(&lyrics[k]))
        .find(|s| !s.is_empty());

    let mut chosen = if main_is_verbatim {
        main_text
    } else if let Some(v) = verbatim_field {
        v
    } else if !main_text.is_empty() {
        main_text
    } else {
        pick_str(&lyrics["lrc"])
    };
    if chosen.is_empty() || chosen.len() > 2 << 20 {
        return None;
    }
    let translation = ["translation", "tlyric", "trans"]
        .into_iter()
        .map(|k| pick_str(&lyrics[k]))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let romanization = ["romanization", "romalrc", "roma"]
        .into_iter()
        .map(|k| pick_str(&lyrics[k]))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    if !translation.is_empty() || !romanization.is_empty() {
        chosen = json!({
            "main": chosen,
            "translation": translation,
            "romanization": romanization
        })
        .to_string();
    }
    Some(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn parse_popularity_preserves_0_to_100_and_omits_absent() {
        assert_eq!(parse_popularity(&json!(98)), Some(98));
        assert_eq!(parse_popularity(&json!(0)), Some(0));
        assert_eq!(parse_popularity(&json!(74.6)), Some(75));
        assert_eq!(parse_popularity(&json!(101)), None);
        assert_eq!(parse_popularity(&json!(-5)), None);
        assert_eq!(parse_popularity(&serde_json::Value::Null), None);
    }
}

