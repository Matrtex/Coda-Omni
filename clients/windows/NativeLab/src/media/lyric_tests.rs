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
fn yrc_verbatim_spans_distinguish_word_timed_from_plain_line_lrc() {
    let yrc = "[1000,1200](1000,300,0)早(1300,300,0)到(1600,300,0)的(1900,300,0)u\n[3000,1600](3000,300,0)沦(3300,300,0)为(3600,100,0) (3700,300,0)说(4000,300,0)拜(4300,300,0)拜";
    let parsed = lyrics::parse(yrc);
    assert_eq!(parsed.rows.len(), 2);
    assert_eq!(parsed.rows[0].1, "早到的u");
    assert_eq!(parsed.rows[1].1, "沦为 说拜拜");

    let mut m = Media::default();
    m.words = parsed.words;
    assert!(m.has_word_timing(0));
    assert!(m.has_word_timing(1));

    // 第 1 句：1.15s 位于首字“早”(utf16 0..1) 中点；2.05s 位于末字母“u”(utf16 3..4) 中点。
    let s0 = m.verbatim_span(0, 1.15).unwrap();
    assert_eq!((s0.utf16_start, s0.utf16_len, s0.completed), (0, 1, false));
    assert!((s0.frac - 0.5).abs() < 0.02);
    let s_u = m.verbatim_span(0, 2.05).unwrap();
    assert_eq!((s_u.utf16_start, s_u.utf16_len, s_u.completed), (3, 1, false));
    assert!((s_u.frac - 0.5).abs() < 0.02);
    let s_done = m.verbatim_span(0, 2.5).unwrap();
    assert!(s_done.completed);

    // 普通行级 LRC 不应产生逐字 span，从而避免虚假匀速扫光。
    let plain = lyrics::parse("[00:01.00]早到的u\n[00:05.00]沦为 说拜拜");
    let mut mp = Media::default();
    mp.words = plain.words;
    assert!(!mp.has_word_timing(0));
    assert_eq!(mp.verbatim_span(0, 2.5), None);
    assert_eq!(mp.word_progress(0, 2.5), None);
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
