// 用真实 Windows 渲染帧检查详情页的标题分流与歌手名回退。
use super::create_window;
use crate::{
    media::{Playlist, Track},
    model::{Model, Page},
    online::Shelf,
    view::Scene,
};
use windows::core::Result;

#[test]
#[ignore = "需要 Windows 图形设备和隐藏窗口"]
fn pages_without_portrait_and_genre_do_not_bake_a_wordmark() -> Result<()> {
    let window = create_window()?;
    let mut scene = Scene::new(window.0, 900, 680, 96)?;
    let mut m = Model::new();
    let long = "落日之前的海边散步（城市现场录音特别版 · Expanded Edition with Bonus Tracks and Previously Unreleased Live Recordings）";
    m.media.playlists.push(Playlist::new(long.into(), vec![]));
    m.media.tracks.push(Track {
        path: Default::default(),
        title: "测试曲目".into(),
        artist: "星河".into(),
        album: "日出".into(),
        duration: 120.,
    });
    let dir = std::env::var_os("CODA_QA_FRAMES").map(std::path::PathBuf::from);
    for (page, kind, title, count) in [
        (Page::Album(0), "local-album", "", 0),
        (Page::Playlist(0), "local-playlist", "", 0),
        (Page::Remote, "album", long, 0),
        (Page::Remote, "playlist", "星河", 0),
        (Page::Remote, "artist", "星河 Echo", 0),
        (Page::Remote, "artist", "Echo", 0),
        (Page::Artist(0), "local-artist", "", 0),
    ] {
        m.page = page;
        m.shell.detail = (page == Page::Remote).then(|| {
            let mut item = Shelf::default();
            item.name = title.into();
            item.artist = "星河".into();
            item.kind = kind.into();
            item.id = kind.into();
            item
        });
        let file = dir
            .as_ref()
            .map(|d| d.join(format!("detail-{kind}-{count}.bmp")));
        scene.frame(&mut m, file.as_deref())?;
        assert_eq!(scene.p.poster.bitmap_count(), count, "{kind} {title}");
    }
    Ok(())
}
