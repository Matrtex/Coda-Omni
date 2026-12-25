// 渲染听歌报告页「最近播放记录」空态卡与 54px 液态行微交互、平台徽标和时长列。
use super::X;
use crate::{
    glyphs::draw_wave_indicator,
    interactions::Kind,
    model::{Action, Model},
    pages::badges::estimate_text_width,
    paint::{rect, rgba, Font::*, Rect},
    shell::Cmd,
    view::{ink, time, Scene},
};
use windows::core::Result;

const ROW_H: f32 = 54.;
const ROW_STRIDE: f32 = 56.;
const MAX_RECORDS: usize = 30;

fn record_subtitle(artist: &str, album: &str) -> String {
    let artist = artist.trim();
    let album = album.trim();
    if album.is_empty() || album == artist {
        if artist.is_empty() {
            "未知歌手".to_owned()
        } else {
            artist.to_owned()
        }
    } else if artist.is_empty() {
        album.to_owned()
    } else {
        format!("{artist} · {album}")
    }
}

fn platform_tag(m: &Model, track_id: usize) -> String {
    let Some(song) = m.shell.streams.get(&track_id) else {
        return "本地".to_owned();
    };
    let source = song.source.trim();
    if source.is_empty() || source.eq_ignore_ascii_case("local") {
        return "本地".to_owned();
    }
    m.online
        .plugins
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(source))
        .map(|p| p.name.trim())
        .filter(|n| !n.is_empty())
        .unwrap_or(source)
        .to_owned()
}

impl Scene {
    fn draw_record_cover(
        &self,
        m: &mut Model,
        track_id: usize,
        r: Rect,
        active: bool,
    ) -> Result<()> {
        let plate = if m.light { 0x000000 } else { 0xffffff };
        let plate_a = if m.light { 9. / 255. } else { 18. / 255. };
        self.p.fill(r, 8., plate, plate_a);
        if let Some(url) = m
            .shell
            .covers
            .get(&track_id)
            .cloned()
            .filter(|u| !u.is_empty())
        {
            self.remote_image(m, &url, r, 8.)?;
        } else {
            self.p.queue_cover(m, track_id);
            self.p.image(track_id, r, 8., false, 1.)?;
        }
        if active && m.playing() {
            self.p.fill(r, 8., 0x090a0e, 0.46);
            draw_wave_indicator(&self.p.dc, r, true, m.time(), rgba(0xffffff, 0.96))?;
        }
        Ok(())
    }

    /// 按 WPF ReportPageView 布局绘制「最近播放记录」空态卡片与 54px 液态微交互曲目行。
    pub fn report_records(&self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(260.);
        let c = ink(m);
        if top + 28. > 0. && top < self.h {
            self.p.text(
                "最近播放记录",
                rect(X + 4., top, 240., 28.),
                19.,
                Bold,
                c,
                0.95,
            )?;
        }
        let list_top = top + 40.;
        let count = m.media.records.len().min(MAX_RECORDS);
        if count == 0 {
            let empty = rect(X, list_top, w, 72.);
            if empty.bottom > 0. && empty.top < self.h {
                self.p.water(empty, 16., m.light, 0.7)?;
                self.p.text(
                    "暂无最近播放记录，播放几首歌曲后这里会自动生成统计与足迹。",
                    empty,
                    13.,
                    Center,
                    if m.light { 0x1a1b1f } else { 0xffffff },
                    158. / 255.,
                )?;
            }
            return Ok(list_top + 84.);
        }

        let hover_tint = if m.light { 0x000000 } else { 0xffffff };
        let hover_max = if m.light { 9. / 255. } else { 18. / 255. };
        let badge_a = if m.light { 11. / 255. } else { 22. / 255. };
        let divider_a = if m.light { 10. / 255. } else { 20. / 255. };
        let secondary_col = if m.light { 0x1a1b1f } else { 0xffffff };
        let tertiary_a = if m.light { 102. / 255. } else { 92. / 255. };
        let current = m.display_index();

        let start = ((-list_top / ROW_STRIDE).floor().max(0.) as usize).min(count);
        let end = (((self.h - list_top) / ROW_STRIDE).ceil().max(0.) as usize).min(count);

        for n in start..end {
            let track_id = m.media.records[n].track;
            let y = list_top + n as f32 * ROW_STRIDE;
            let base = rect(X - 6., y, w + 12., ROW_H);
            let action = Action::Do(Cmd::Play(track_id));
            let (face, hover, _) = m.effect(Kind::Row, action, base);
            let active = current == track_id;
            let row_y = y - 1.2 * hover;

            let bg_a = (hover_max * hover).max(if active { hover_max * 0.65 } else { 0. });
            if bg_a > 0.002 {
                self.p.fill(face, 10., hover_tint, bg_a);
            }
            m.register(base, action);

            let cover = rect(X + 4., row_y + 6., 42., 42.);
            self.draw_record_cover(m, track_id, cover, active)?;

            let (title, artist, album, duration) = if let Some(track) = m.media.tracks.get(track_id)
            {
                (
                    track.title.clone(),
                    track.artist.clone(),
                    track.album.clone(),
                    track.duration as f32,
                )
            } else {
                let (t, a) = m.info(track_id);
                (t.to_owned(), a.to_owned(), String::new(), 0.)
            };
            let subtitle = record_subtitle(&artist, &album);
            let tag = platform_tag(m, track_id);
            let tag_w = (estimate_text_width(&tag, 10.) + 12.).clamp(32., 84.);
            let dur_w = 52.;
            let dur_x = X + w - 4. - dur_w;
            let tag_x = dur_x - 10. - tag_w;
            let text_x = X + 56.;
            let text_w = (tag_x - text_x - 12.).max(48.);

            self.p.text(
                &title,
                rect(text_x, row_y + 8., text_w, 20.),
                13.5,
                Bold,
                c,
                if m.light { 242. / 255. } else { 247. / 255. },
            )?;
            self.p.text(
                &subtitle,
                rect(text_x, row_y + 28., text_w, 18.),
                11.5,
                Text,
                secondary_col,
                158. / 255.,
            )?;

            let tag_r = rect(tag_x, row_y + 17., tag_w, 20.);
            self.p.fill(tag_r, 5., hover_tint, badge_a);
            self.p
                .text(&tag, tag_r, 10., Center, secondary_col, 158. / 255.)?;

            let dur_text = if duration > 0. {
                time(duration)
            } else {
                "--:--".to_owned()
            };
            self.p.text(
                &dur_text,
                rect(dur_x, row_y, dur_w, ROW_H),
                11.5,
                Center,
                secondary_col,
                tertiary_a,
            )?;

            self.p.fill(
                rect(
                    text_x,
                    row_y + ROW_H - 0.6,
                    (X + w - 4. - text_x).max(0.),
                    0.6,
                ),
                0.,
                hover_tint,
                divider_a,
            );
        }

        Ok(list_top + count as f32 * ROW_STRIDE + 12.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::{Plugin, Song};

    #[test]
    fn resolves_subtitle_and_platform_tag_from_real_stream_metadata() {
        assert_eq!(record_subtitle("歌手甲", "专辑乙"), "歌手甲 · 专辑乙");
        assert_eq!(record_subtitle("歌手甲", ""), "歌手甲");
        assert_eq!(record_subtitle("", ""), "未知歌手");

        let mut m = Model::new();
        assert_eq!(platform_tag(&m, 0), "本地");

        let mut plugin = Plugin::default();
        plugin.id = "alpha".into();
        plugin.name = "甲声源".into();
        m.online.plugins.push(plugin);

        let mut song = Song::default();
        song.source = "alpha".into();
        m.shell.streams.insert(3, song);
        assert_eq!(platform_tag(&m, 3), "甲声源");
    }
}
