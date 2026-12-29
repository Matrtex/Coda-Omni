// 单曲评论写入与回执处理。草稿仅在确认发表或切歌后清空。
use super::{
    comments::parse_comments, engine::Group, quality::song_key, transport::escape, Online, Song,
};
use serde_json::{json, Value};

#[derive(Default)]
pub struct Composer {
    pub writable: bool,
    pub sending: bool,
    pub draft: String,
    pub error: Option<&'static str>,
    pub posted: bool,
    pub light: bool,
}

impl Online {
    pub fn reset_composer(&mut self) {
        self.cancel(Group::PostComment);
        self.composer = Composer::default();
    }

    pub fn post_comment(&mut self, song: &Song) {
        if self.composer.sending || !self.composer.writable {
            return;
        }
        let text = self.composer.draft.trim();
        if text.is_empty() || text.chars().count() > 2000 {
            self.composer.error = Some("请输入 1 至 2000 个字符");
            return;
        }
        let payload = json!({"content": text}).to_string();
        let path = format!(
            "/api/tracks/{}/{}/comments",
            escape(&song.source),
            escape(&song.id)
        );
        let key = song_key(song);
        let context = (self.plugin_ver, self.account_ver);
        self.composer.error = None;
        self.composer.sending = self.submit(Group::PostComment, move |task| {
            let result = task
                .http
                .send_with_error_json("POST", &path, payload.as_bytes());
            task.deliver(move |o| {
                o.composer.sending = false;
                if context != (o.plugin_ver, o.account_ver)
                    || !o.quality_state.matches_or_empty(&key)
                {
                    o.composer.error = Some("账号或曲目已变化，请刷新评论");
                    return;
                }
                o.apply_post(&key, result.map_err(|(body, _)| body.unwrap_or_default()));
            })
        });
        if !self.composer.sending {
            self.composer.error = Some("评论服务暂不可用");
        }
    }

    fn apply_post(&mut self, key: &str, response: Result<Value, Value>) {
        let item = response
            .as_ref()
            .ok()
            .filter(|root| root["ok"] == true)
            .and_then(|root| {
                let row = &root["comment"];
                row["id"].as_str().filter(|id| !id.trim().is_empty())?;
                parse_comments(&json!({"items": [row]})).pop()
            });
        if let Some(comment) = item {
            self.comments.insert(0, comment);
            self.comment_total = self
                .comment_total
                .saturating_add(1)
                .max(self.comments.len());
            self.record_comment_count(key, self.comment_total);
            self.composer.draft.clear();
            self.composer.error = None;
            self.composer.posted = true;
        } else {
            let root = response.unwrap_or_else(|body| body);
            self.composer.error = Some(match root["code"].as_str() {
                Some("login_required") => "请先登录该平台账号后再发表评论",
                Some("comment_unsupported") => "当前来源暂不支持发表评论",
                Some("account_changed") => "账号已变化，请刷新评论",
                _ => "未确认发表结果，请刷新评论",
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_confirmed_comments_clear_draft_and_update_count() {
        let mut o = Online::default();
        o.composer.draft = "春风".into();
        o.apply_post("key", Err(json!({"code": "login_required"})));
        assert_eq!(o.composer.error, Some("请先登录该平台账号后再发表评论"));
        o.apply_post("key", Ok(json!({"ok": true})));
        assert_eq!(o.composer.draft, "春风");
        assert!(o.comments.is_empty());
        o.apply_post(
            "key",
            Ok(json!({"ok": true, "comment": {"id":"1", "content":"春风"}})),
        );
        assert_eq!(o.comments[0].body, "春风");
        assert_eq!(o.comment_total, 1);
        assert_eq!(o.comment_count_cache["key"], 1);
        assert!(o.composer.draft.is_empty());
    }
}
