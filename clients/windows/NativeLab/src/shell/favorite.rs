// 红心即时展示最后一次点击的意图，收藏列表和存档只接收已确认的变更。
use crate::{model::Model, online::LikeResult};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Writes {
    sequence: u64,
    pending: HashMap<usize, Write>,
    // 绑定操作目标和点击时的播放曲目，切歌或其他提示出现后不再占用提示层。
    pub(super) notice: Option<(usize, usize)>,
}

struct Write {
    request: u64,
    sent: bool,
    desired: bool,
}

impl Model {
    pub(crate) fn favorite_checked(&self, id: usize) -> bool {
        self.shell
            .likes
            .pending
            .get(&id)
            .map_or_else(|| self.media.favorites.contains(&id), |write| write.desired)
    }

    fn like_notice(&mut self, id: usize, text: &str) {
        if self.shell.likes.notice == Some((id, self.display_index())) {
            let binding = self.shell.likes.notice;
            self.shell.notice(text);
            self.shell.likes.notice = binding;
        }
    }

    pub(super) fn toggle_like(&mut self, id: usize) {
        self.shell.likes.notice = Some((id, self.display_index()));
        if !self.media.available(id) {
            self.like_notice(id, "曲目不可用，无法更改收藏");
            return;
        }
        let liked = !self.favorite_checked(id);
        self.like_notice(
            id,
            if liked {
                "正在添加收藏…"
            } else {
                "正在取消收藏…"
            },
        );
        if let Some(write) = self.shell.likes.pending.get_mut(&id) {
            write.desired = liked;
        } else {
            self.start_like_write(id, liked);
        }
    }

    fn start_like_write(&mut self, id: usize, liked: bool) {
        self.shell.likes.sequence = self.shell.likes.sequence.wrapping_add(1);
        let request = self.shell.likes.sequence;
        let result = self
            .shell
            .streams
            .get(&id)
            .map_or(LikeResult::Local, |song| {
                self.online.set_track_liked(id, song, liked, request)
            });
        let write = Write {
            request,
            sent: liked,
            desired: liked,
        };
        if result == LikeResult::Pending {
            self.shell.likes.pending.insert(id, write);
        } else {
            self.finish_like_write(id, write, result);
        }
    }

    fn finish_like_write(&mut self, id: usize, write: Write, result: LikeResult) {
        if !self.media.available(id) {
            self.like_notice(id, "曲目不可用，无法更改收藏");
            return;
        }
        let liked = write.desired;
        let confirmed = self.media.favorites.contains(&id);
        if result == LikeResult::Failed {
            let message = match (liked, confirmed) {
                (true, false) => "云端收藏失败，未添加",
                (false, true) => "云端取消失败，已保留收藏",
                (true, true) => "已保留原收藏",
                (false, false) => "未添加收藏",
            };
            self.like_notice(id, message);
            return;
        }
        // 单曲串行写入。反向连点只在前一次真正写入云端后补发，避免失败时误发相反操作。
        let synced = result == LikeResult::Synced;
        let applied = if synced { write.sent } else { liked };
        if confirmed != applied {
            self.media.toggle_favorite(id);
        }
        if synced {
            self.online.adjust_likes_summary(applied);
            if applied != liked {
                self.start_like_write(id, liked);
                return;
            }
        }
        let message = match (liked, synced) {
            (true, true) => "已收藏，已同步到云端",
            (false, true) => "已取消收藏，已同步到云端",
            (true, false) => "已收藏（仅本地）",
            (false, false) => "已取消收藏（仅本地）",
        };
        self.like_notice(id, message);
    }

    pub(crate) fn cancel_like_write(&mut self, id: usize) {
        if let Some(write) = self.shell.likes.pending.remove(&id) {
            self.finish_like_write(id, write, LikeResult::Failed);
        }
    }

    pub(crate) fn poll_like_writes(&mut self) -> bool {
        let mut dirty = false;
        if self
            .shell
            .likes
            .notice
            .is_some_and(|(_, current)| current != self.display_index())
        {
            self.shell.likes.notice = None;
            self.shell.ttl = 0.;
            dirty = true;
        }
        while let Some(fb) = self.online.take_like_feedback() {
            let id = fb.track_id;
            let pending = &mut self.shell.likes.pending;
            if pending.get(&id).is_some_and(|w| w.request == fb.request) {
                let write = pending.remove(&id).unwrap();
                self.finish_like_write(id, write, fb.result);
                dirty = true;
            }
        }
        dirty
    }
}
