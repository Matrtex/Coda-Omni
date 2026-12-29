// 平台内容列表、在线专辑与歌手详情视图及在线曲目交互。
mod album;
mod artist;
mod artist_hero;
mod artist_songs;
pub(in crate::pages) mod detail_hero;
pub(in crate::pages) mod shared;
pub(crate) use detail_hero::is_immersive_detail_page;
use super::*;
impl Scene {
    /// 渲染在线专辑或歌手详情页，接收 y = 40 - scroll 并返回内容绝对底部纵坐标。
    pub(in crate::pages) fn record_detail(&mut self, m: &mut Model, y: f32) -> Result<f32> {
        match m.shell.detail.as_ref().map(|d| d.kind.as_str()) {
            Some("album") => self.album_detail(m, y),
            Some("artist") => self.artist_detail(m, y),
            _ => self.remote_detail(m, y),
        }
    }

    pub(super) fn remote_rows(&self, m: &mut Model, t: f32, recommend: bool) -> Result<f32> {
        let w = self.w - X - 36.;
        let c = ink(m);
        let count = if recommend {
            m.online.recommend.len()
        } else {
            m.online.songs.len()
        };
        self.p.text(
            if recommend { "为你挑选" } else { "歌曲" },
            rect(X, t, 250., 33.),
            20.,
            Bold,
            c,
            0.94,
        )?;
        if !recommend && m.page == Page::Remote {
            if let Some((done, total)) = m.online.page_progress() {
                self.p.text(
                    &format!("已加载 {done} / {total} 首"),
                    rect(X + 135., t, w - 155., 33.),
                    12.,
                    Text,
                    c,
                    0.65,
                )?;
            }
        }
        let start = t + 42.;
        let row = 62.;
        for i in ((-start / row).floor().max(0.) as usize)
            ..count.min(((self.h - start) / row).ceil().max(0.) as usize)
        {
            let song = if recommend {
                &m.online.recommend[i]
            } else {
                &m.online.songs[i]
            }
            .clone();
            let y = start + i as f32 * row;
            let r = rect(X - 6., y, w + 12., row - 1.);
            if inside(r, m.cursor.0, m.cursor.1) {
                self.p.fill(r, 12., c, 0.05);
            }
            self.remote_image(m, &song.cover, rect(X, y + 7., 48., 48.), 8.)?;
            self.p.text(
                &song.title,
                rect(X + 61., y + 10., w * 0.49, 23.),
                13.5,
                Bold,
                c,
                0.94,
            )?;
            let artist_col = rect(X + 61., y + 32., w * 0.49, 20.);
            let album_col = rect(X + w * 0.58, y, (w * 0.42 - 106.).max(42.), row);
            self.p.text(&song.artist, artist_col, 11.5, Text, c, 0.62)?;
            self.p.text(&song.album, album_col, 12., Text, c, 0.61)?;
            self.p.text(
                &time(song.duration as f32),
                rect(X + w - 58., y, 56., row),
                12.,
                Text,
                c,
                0.59,
            )?;
            m.register(r, Action::Do(Cmd::Remote(i, recommend)));
            self.remote_heart(m, i, recommend, rect(X + w - 92., y + 16., 30., 30.))?;
            if song.artist_shelf().is_some() {
                if let Some(hit) = badges::tight_text_rect(&self.p, &song.artist, artist_col, 11.5, Text) {
                    m.register(hit, Action::Do(Cmd::SongDetail(i, recommend, true)));
                }
            }
            if song.album_shelf().is_some() {
                let album_band = rect(
                    album_col.left,
                    y + (row - 22.) * 0.5,
                    album_col.right - album_col.left,
                    22.,
                );
                if let Some(hit) = badges::tight_text_rect(&self.p, &song.album, album_band, 12., Text) {
                    m.register(hit, Action::Do(Cmd::SongDetail(i, recommend, false)));
                }
            }
        }
        Ok(start + row * count as f32 + 14.)
    }

    pub(super) fn remote_heart(
        &self,
        m: &mut Model,
        i: usize,
        recommend: bool,
        area: Rect,
    ) -> Result<()> {
        let liked = m.remote_liked(i, recommend);
        crate::view::button(
            &self.p,
            m,
            Action::Do(Cmd::RemoteFavorite(i, recommend)),
            area,
            if liked { "\u{eb52}" } else { "\u{eb51}" },
            if liked { 0xfa2d48 } else { ink(m) },
            14.,
        )
    }

    pub(super) fn detail_header(&self, m: &mut Model, t: f32) -> Result<f32> {
        let Some(item) = m.shell.detail.clone() else {
            return Ok(t);
        };
        let name = m
            .online
            .plugins
            .iter()
            .find(|p| p.id == item.source)
            .map_or(&item.source, |p| &p.name);
        let kind = match item.kind.as_str() {
            "artist" => "歌手",
            "album" => "专辑",
            "liked" => "喜欢的音乐",
            _ => "歌单",
        };
        let sub = format!("{name} · {kind}  {}", item.artist);
        let c = ink(m);
        self.remote_image(
            m,
            &item.cover,
            rect(X, t, 96., 96.),
            if item.kind == "artist" { 48. } else { 14. },
        )?;
        self.p.text(
            &sub,
            rect(
                X + 116.,
                t + 5.,
                self.w - X - if item.kind == "artist" { 340. } else { 162. },
                26.,
            ),
            14.,
            Bold,
            c,
            0.8,
        )?;
        if !m.online.songs.is_empty() {
            primary(
                &self.p,
                m,
                rect(X + 116., t + 46., 106., 32.),
                "播放全部",
                Cmd::DetailPlay(false),
            )?;
            label(
                &self.p,
                m,
                rect(X + 234., t + 46., 106., 32.),
                "随机播放",
                Cmd::DetailPlay(true),
            )?;
        }
        label(
            &self.p,
            m,
            rect(self.w - 120., t + 46., 84., 32.),
            "刷新",
            Cmd::ReloadDetail,
        )?;
        if item.kind == "artist" {
            let active = m
                .shell
                .followed
                .contains(&(item.source.clone(), item.id.clone()));
            let x = self.w - 214.;
            label(
                &self.p,
                m,
                rect(x, t + 2., 78., 30.),
                "简介",
                Cmd::ArtistInfo,
            )?;
            label(
                &self.p,
                m,
                rect(x + 92., t + 2., 86., 30.),
                if active { "已关注" } else { "关注" },
                Cmd::FollowArtist,
            )?;
            if m.shell.show_bio {
                let description = format!(
                    "{} 首歌曲 · 已加载 {} 张专辑    {}",
                    m.online.page_total.unwrap_or(m.online.songs.len()),
                    m.online.results.len(),
                    item.bio
                );
                let h = (description.chars().count() as f32 * 13. / (self.w - X - 76.).max(160.))
                    .ceil()
                    .clamp(1., 18.)
                    * 20.
                    + 36.;
                let area = rect(X, t + 112., self.w - X - 36., h);
                water_card(&self.p, m, area, 16.)?;
                self.p.wrapped(
                    &description,
                    rect(X + 16., t + 126., self.w - X - 68., h - 28.),
                    13.,
                    c,
                    0.78,
                )?;
                return Ok(t + h + 136.);
            }
        }
        Ok(t + 118.)
    }
}
