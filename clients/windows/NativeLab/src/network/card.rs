// 将直接播放的首批曲目提交给引擎，续页始终只追加。
use super::*;
impl Model {
    pub(super) fn consume_card_page(&mut self) -> bool {
        if let Some((first, songs)) = self.online.take_card_page() {
            let ids: Vec<_> = songs
                .into_iter()
                .map(|s| self.prepare_catalog_song(s))
                .collect();
            if first && !ids.is_empty() {
                let start = if self.media.mode == crate::media::PlayMode::Shuffle {
                    ids[self.media.random_index(ids.len())]
                } else {
                    ids[0]
                };
                self.prepare_selection(start);
                self.media.play_list(&ids, start);
            } else {
                for id in ids {
                    self.media.enqueue(id);
                }
            }
            return true;
        }
        false
    }
}
