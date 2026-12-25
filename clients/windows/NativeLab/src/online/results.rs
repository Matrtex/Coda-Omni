// 同一个搜索响应中持续追加新条目，已显示的歌曲、歌手和专辑不因迟到结果改变位置。
use super::{Online, Shelf, Song};
use std::collections::HashSet;

impl Online {
    pub(super) fn append_results(&mut self, initial: bool, tracks: Vec<Song>, results: Vec<Shelf>) {
        if initial {
            self.songs.clear();
            self.results.clear();
        }
        let song_key = |s: &Song| (s.source.to_lowercase(), s.id.to_lowercase());
        let mut songs: HashSet<_> = self.songs.iter().map(song_key).collect();
        self.songs
            .extend(tracks.into_iter().filter(|t| songs.insert(song_key(t))));
        let key = |s: &Shelf| {
            (
                s.kind.clone(),
                s.source.to_lowercase(),
                s.id.to_lowercase(),
                if s.kind == "artist" {
                    s.name.to_lowercase()
                } else {
                    String::new()
                },
            )
        };
        let mut seen: HashSet<_> = self.results.iter().map(key).collect();
        let mut artists = self.results.iter().filter(|s| s.kind == "artist").count();
        let mut albums = self.results.iter().filter(|s| s.kind == "album").count();
        for row in results {
            if !seen.insert(key(&row)) {
                continue;
            }
            match row.kind.as_str() {
                "artist" if artists < 28 => artists += 1,
                "album" if albums < 30 => albums += 1,
                "playlist" => {}
                _ => continue,
            }
            self.results.push(row);
        }
    }
}

#[test]
fn late_and_overlapping_sources_only_append() {
    let song = |source: &str, id: &str| Song {
        source: source.into(),
        id: id.into(),
        ..Default::default()
    };
    let mut o = Online::default();
    o.append_results(true, vec![song("x", "1"), song("x", "1")], vec![]);
    o.append_results(false, vec![song("y", "2")], vec![]);
    o.append_results(false, vec![song("x", "1"), song("x", "3")], vec![]);
    assert_eq!(
        o.songs.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["1", "2", "3"]
    );
    o.append_results(true, vec![song("x", "4")], vec![]);
    assert_eq!(o.songs.len(), 1);
    assert_eq!(o.songs[0].id, "4");
}
