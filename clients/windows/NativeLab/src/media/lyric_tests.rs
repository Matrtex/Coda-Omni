// 验证歌词格式、声部、字级游标与多轨对齐，全部输入为合成测试文本。

use super::*;

#[test]
fn timed_formats_keep_token_positions_mid_word_and_in_silence() {
    for raw in [
        "[1000,2000](1000,500,0)甲(2000,1000,0)乙",
        "[1000,2000]甲(1000,500)乙(2000,1000)",
        "[1000,2000]<0,500,0>甲<1000,1000,0>乙",
        "[00:01.00]甲<0,500>乙<1000,1000>",
        r#"<tt><body><p begin="1s" end="3s"><span begin="1s" end="1.5s">甲</span><span begin="00:02" end="00:00:03">乙</span></p></body></tt>"#,
    ] {
        let lines = lyrics::parse(raw);
        assert_eq!(lines.rows, vec![(1., "甲乙".into())], "{raw}");
        assert_eq!(lines.ends, vec![3.]);
        let mut m = Media::default();
        m.words = lines.words;
        assert_eq!(m.word_progress(0, 0.), Some(0.));
        assert_eq!(m.word_progress(0, 1.25), Some(0.25));
        assert_eq!(m.word_progress(0, 1.75), Some(0.5));
        assert_eq!(m.word_progress(0, 2.5), Some(0.75));
        assert_eq!(m.word_progress(0, 3.5), Some(1.));
        assert_eq!(m.word_progress(0, f64::NAN), None);
    }
    let enhanced = lyrics::parse("[00:01]<00:01>甲<00:02>乙<00:03>");
    assert_eq!(enhanced.rows[0].1, "甲乙");
    assert_eq!(enhanced.words[0].len(), 2);
}

#[test]
fn ttml_filters_backing_vocals_preserves_entities_and_secondary_voice() {
    let raw = r#"<tt><body><p begin="0s" end="6000ms" ttm:agent="v2"><span begin="1s">A</span> <span begin="2s">B&amp;C</span><span ttm:role="x-bg"><span begin="3s">和声</span></span><span ttm:role="x-translation">译文</span><span ttm:role="x-roman">abc</span></p></body></tt>"#;
    let lines = lyrics::parse(raw);
    assert_eq!(lines.rows, vec![(0., "A B&C".into())]);
    assert_eq!(lines.ends, vec![6.]);
    assert_eq!(lines.translations, vec!["译文"]);
    assert_eq!(lines.romanizations, vec!["abc"]);
    assert_eq!(lines.secondary, vec![true]);
    let unsafe_text =
        r#"<!DOCTYPE tt [<!ENTITY untrusted "外部">]><tt><p begin="1s">&untrusted;</p></tt>"#;
    assert!(lyrics::parse(unsafe_text).rows.is_empty());
}

#[test]
fn translation_exact_hits_win_over_nearby_rows_and_legacy_encoding_is_read() {
    let data = serde_json::json!({
        "main":"[00:01]甲\n[00:01.4]乙",
        "translation":"[00:01.2]译一\n[00:01.4]译二",
        "romanization":"[00:01.39]yi"
    });
    let parsed = lyrics::parse(&data.to_string());
    assert_eq!(parsed.translations, ["译一", "译二"]);
    assert_eq!(parsed.romanizations, ["", "yi"]);
    let dir = Fixture::new();
    let track = dir.wav("编码");
    let (encoded, _, _) = encoding_rs::GBK.encode("[00:02]简体");
    fs::write(track.with_extension("lrc"), encoded).unwrap();
    let mut m = Media::default();
    m.import(vec![track]);
    wait(&mut m, |m| !m.importing && m.lyrics_task.is_none());
    assert_eq!(m.lyrics, [(2., "简体".into())]);
}

#[test]
fn stream_refuses_local_path_and_non_ticket_sources() {
    let mut m = Media::default();
    for url in [
        "file:///C:/music.wav",
        "https://invalid/audio",
        "http://127.0.0.1:1/api/proxy/audio?ticket=bad",
    ] {
        let track = Track {
            path: PathBuf::new(),
            title: "测试".into(),
            artist: String::new(),
            album: String::new(),
            duration: 0.,
        };
        assert!(m.play_stream("abc", track, url, "").is_none());
    }
    assert!(m.tracks.is_empty() && !m.playing);
}
