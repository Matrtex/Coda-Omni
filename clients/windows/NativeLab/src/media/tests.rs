// 用临时无声 PCM 文件验证逐批导入、切曲竞态和播放时钟，隔离正式应用曲库。

use super::*;
#[path = "burst_tests.rs"]
mod burst_tests;
#[path = "handoff_tests.rs"]
mod handoff_tests;
#[path = "legacy_likes_tests.rs"]
mod legacy_likes_tests;
#[path = "legacy_tests.rs"]
mod legacy_tests;
#[path = "lyric_tests.rs"]
mod lyric_tests;
#[path = "quality_tests.rs"]
mod quality_tests;
#[path = "restore_tests.rs"]
mod restore_tests;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub(super) struct Fixture(pub(super) PathBuf);

impl Fixture {
    pub(super) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "coda-lab-media-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn wav(&self, stem: &str) -> PathBuf {
        self.wav_seconds(stem, 3)
    }

    fn wav_seconds(&self, stem: &str, seconds: u32) -> PathBuf {
        let path = self.0.join(format!("{stem}.WAV"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut data = b"RIFF".to_vec();
        let size = seconds * 8000u32 * 2;
        data.extend((36 + size).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes());
        data.extend([1, 0, 1, 0]);
        data.extend(8000u32.to_le_bytes());
        data.extend(16000u32.to_le_bytes());
        data.extend([2, 0, 16, 0]);
        data.extend(b"data");
        data.extend(size.to_le_bytes());
        data.resize(size as usize + 44, 0);
        fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
        fs::remove_dir_all(&self.0).unwrap();
    }
}

pub(super) fn wait(media: &mut Media, done: impl Fn(&Media) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        media.poll();
        if done(media) {
            return;
        }
        assert!(Instant::now() < deadline, "{}", media.status);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn streams_batches_without_overwriting_selection_or_starting_playback() {
    let dir = Fixture::new();
    let first = dir.wav("乐手 - 曲目");
    let second = dir.wav("分组/下一首");
    for i in 0..67 {
        dir.wav(&format!("分组/测试{i}"));
    }
    fs::write(dir.0.join("说明.txt"), "跳过").unwrap();
    let mut media = Media::default();
    media.import(vec![first.clone(), second.clone(), dir.0.clone()]);
    media.import(vec![first.clone(), second.clone()]);
    wait(&mut media, |m| !m.tracks.is_empty());
    assert_eq!(media.tracks.len(), 1);
    assert!(media.importing);
    let item = &media.tracks[0];
    assert_eq!(item.path, first);
    assert_eq!(item.title, "曲目");
    assert_eq!(item.artist, "乐手");
    assert!(!item.album.is_empty());
    assert_eq!(media.duration, 3.0);
    wait(&mut media, |m| m.tracks.len() >= 2);
    media.select(1);
    media.seek(1.25);
    wait(&mut media, |m| !m.importing && m.lyrics_task.is_none());
    assert_eq!(media.tracks.len(), 69);
    assert_eq!(media.tracks[media.current].path, second);
    assert_eq!(media.position, 1.25);
    assert!(media.player.is_none() && !media.playing);
}

#[test]
fn keeps_lyrics_for_last_selection_and_clamps_seek() {
    let dir = Fixture::new();
    let first = dir.wav("甲");
    let second = dir.wav("乙");
    let last = dir.wav("丙");
    fs::write(first.with_extension("lrc"), "[00:00]旧歌词").unwrap();
    fs::write(
        last.with_extension("lrc"),
        "\u{feff}[00:00.5][00:01.07]新歌词",
    )
    .unwrap();
    let mut media = Media::default();
    media.import(vec![first, second, last]);
    wait(&mut media, |m| !m.importing);
    media.select(0);
    media.step(1);
    media.step(1);
    media.select(9999);
    wait(&mut media, |m| m.lyrics_task.is_none());
    assert_eq!(
        media.lyrics,
        vec![(0.5, "新歌词".into()), (1.07, "新歌词".into())]
    );
    assert_eq!(media.lyric_end, vec![1.07, 6.07]);
    media.seek(8.0);
    media.seek(f64::NAN);
    assert_eq!(media.position, 3.0);
    media.seek(-1.0);
    assert_eq!(media.position, 0.0);
    media.step(1);
    assert!(media.lyrics.is_empty() && media.lyric_end.is_empty());
    assert_eq!(media.current, 0);
    media.step(-1);
    assert_eq!(media.current, 2);
    media.select(1);
    wait(&mut media, |m| m.lyrics_task.is_none());
    assert!(media.lyrics.is_empty() && !media.playing);
}

#[test]
fn skips_missing_files_and_handles_empty_controls() {
    let dir = Fixture::new();
    let mut media = Media::default();
    media.import(vec![dir.0.join("不存在.wav")]);
    media.toggle();
    media.select(3);
    media.seek(34.0);
    media.step(-1);
    wait(&mut media, |m| !m.importing);
    assert!(media.tracks.is_empty() && !media.playing);
    assert_eq!(media.position, 0.0);
    assert!(!media.status.is_empty());
}

#[test]
fn rejects_oversized_lrc() {
    let dir = Fixture::new();
    let track = dir.wav("无歌词");
    fs::write(track.with_extension("lrc"), vec![b'['; 1024 * 1024 + 1]).unwrap();
    let mut media = Media::default();
    media.import(vec![track]);
    wait(&mut media, |m| !m.importing && m.lyrics_task.is_none());
    assert!(media.lyrics.is_empty());
    assert_eq!(media.tracks.len(), 1);
}

#[test]
#[ignore = "仅用临时全零 WAV 验证真实音频时钟，需可用音频设备"]
fn paused_steps_and_opening_toggles_drive_the_device_clock() {
    use crate::model::{Action, Model};
    let dir = Fixture::new();
    let mut m = Model::new();
    m.media.set_volume(0.);
    m.media.import(vec![dir.wav("甲"), dir.wav("乙")]);
    wait(&mut m.media, |media| !media.importing);
    for delta in [1, -1, 1] {
        m.click(Action::Step(delta));
        assert!(m.playing() && m.media.player.is_some());
        for _ in 0..21 {
            m.click(Action::Toggle);
        }
        assert!(!m.playing());
        wait(&mut m.media, |media| media.position_synced_at.is_some());
        let paused = m.media.position;
        std::thread::sleep(Duration::from_millis(150));
        m.media.poll();
        assert!(!m.playing() && m.media.position == paused);
        m.click(Action::Toggle);
        wait(&mut m.media, |media| media.position > paused + 0.1);
        assert!(m.playing() && m.media.is_playback_started());
        m.click(Action::Toggle);
    }
}

#[test]
#[ignore = "需要可用音频设备，仅使用全零 PCM"]
fn silent_device_pause_seek_and_end() {
    let dir = Fixture::new();
    let mut media = Media::default();
    media.mode = PlayMode::Sequence;
    let path = dir.wav("静音");
    media.import(vec![path.clone()]);
    wait(&mut media, |m| !m.importing);
    media.toggle();
    wait(&mut media, |m| m.position > 0.12);
    let before = media.position;
    media.import(vec![path]);
    wait(&mut media, |m| !m.importing);
    assert!(media.playing && media.position >= before);
    media.toggle();
    media.seek(2.5);
    std::thread::sleep(Duration::from_millis(150));
    media.poll();
    assert!(!media.playing);
    assert_eq!(media.position, 2.5);
    media.toggle();
    wait(&mut media, |m| !m.playing);
    assert_eq!(media.status, "已播放完毕");
}

#[test]
fn reimport_refreshes_current_duration_gap_and_deleted_sidecar_without_switching() {
    let dir = Fixture::new();
    let path = dir.wav("选中");
    let lrc = path.with_extension("lrc");
    fs::write(&lrc, "[00:00]甲\n[00:00]译文\n[00:00.85]\n[00:02]乙").unwrap();
    let mut media = Media::default();
    media.import(vec![path.clone()]);
    wait(&mut media, |m| !m.importing && m.lyrics_task.is_none());
    assert_eq!(media.lyric_end, vec![0.85, 0.85, 7.0]);
    assert_eq!(media.lyric_end.len(), media.lyrics.len());
    media.import(vec![dir.wav("新增")]);
    wait(&mut media, |m| !m.importing);
    assert_eq!(media.revision, 0);
    media.seek(2.5);
    dir.wav_seconds("选中", 2);
    fs::write(&lrc, "[00:00]更新\n[00:01.125]").unwrap();
    media.import(vec![path.clone()]);
    media.import(vec![path.clone()]);
    wait(&mut media, |m| !m.importing && m.lyrics_task.is_none());
    assert_eq!(
        (media.revision, media.current, media.tracks.len()),
        (1, 0, 2)
    );
    assert_eq!((media.duration, media.position), (2.0, 2.0));
    assert_eq!(media.lyric_end, vec![1.125]);
    assert_eq!(media.lyrics, vec![(0.0, "更新".into())]);
    fs::remove_file(lrc).unwrap();
    media.import(vec![path]);
    wait(&mut media, |m| !m.importing && m.lyrics_task.is_none());
    assert!(media.lyrics.is_empty() && media.lyric_end.is_empty());
    assert_eq!(media.revision, 2);
    assert!(!media.playing);
}

#[test]
fn stale_same_index_callback_cannot_replace_pending_reimport() {
    let dir = Fixture::new();
    let path = dir.wav("重读");
    let mut media = Media::default();
    media.import(vec![path.clone()]);
    wait(&mut media, |m| !m.importing && m.lyrics_task.is_none());
    let (requests, jobs) = std::sync::mpsc::sync_channel(1);
    let (tx, result) = std::sync::mpsc::sync_channel(1);
    media.lyrics_worker = Some(LyricsTask { requests, result });
    media.request_lyrics();
    let old_path = jobs.try_recv().unwrap();
    media.import(vec![path]);
    wait(&mut media, |m| !m.importing);
    tx.send(lyrics::parse("[00:00]过期")).unwrap();
    media.poll();
    assert!(media.lyrics.is_empty() && media.lyric_end.is_empty());
    assert_eq!(jobs.try_recv().unwrap(), old_path);
    tx.send(lyrics::parse("[00:01]新行\n[00:02.125]")).unwrap();
    media.poll();
    assert_eq!(media.lyrics, vec![(1.0, "新行".into())]);
    assert_eq!(media.lyric_end, vec![2.125]);
}
