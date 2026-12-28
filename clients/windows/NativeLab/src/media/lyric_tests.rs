// 验证歌词格式、声部、字级游标与多轨对齐，全部输入为合成测试文本。

use super::*;

#[test]
#[ignore = "共享输出设备，使用临时全零 PCM 和本地缓存的合成时间轴"]
fn sweep_cached_silent_audio_clock_pauses_resumes_and_seeks() {
    let dir = Fixture::new();
    let path = dir.wav_seconds("小碗", 8);
    let track = || Track {
        title: "小碗".into(),
        artist: String::new(),
        album: String::new(),
        duration: 8.,
        path: PathBuf::new(),
    };
    let mut m = Media::default();
    m.set_volume(0.);
    let id = m.prepare_stream("bowl", track());
    m.select(id);
    m.apply_lyrics(
        &serde_json::json!({
            "main":"[0,8000](0,2000,0)纸(2000,2000,0)碗(4000,2000,0)听(6000,2000,0)风",
            "translation":"[00:00]A paper bowl listens"
        })
        .to_string(),
    );
    wait(&mut m, |m| m.lyrics_settled());
    assert_eq!(
        m.play_cached_stream("bowl", track(), &path, "bowl".into(), ""),
        Some(id)
    );
    wait(&mut m, |m| {
        m.lyrics_settled() && m.is_playback_started() && m.smooth_position() > 0.12
    });
    assert_eq!(m.translations, ["A paper bowl listens"]);
    let progress = |m: &Media| m.word_progress(0, m.smooth_position()).unwrap();
    let start = progress(&m);
    wait(&mut m, |m| progress(m) > start + 0.025);
    m.toggle();
    std::thread::sleep(Duration::from_millis(90));
    m.poll();
    let pause = progress(&m);
    std::thread::sleep(Duration::from_millis(150));
    m.poll();
    assert_eq!(progress(&m), pause);
    m.seek(4.5);
    assert_eq!(
        m.verbatim_span(0, m.smooth_position()).unwrap().utf16_start,
        2
    );
    m.toggle();
    wait(&mut m, |m| progress(m) > 0.59);
    m.toggle();
    eprintln!(
        "静音缓存音轨进度：起播 {start:.4}，暂停 {pause:.4}，跳转恢复 {:.4}",
        progress(&m)
    );
}

#[test]
fn sweep_prefers_real_word_times_over_plain_sidecar_and_keeps_credits() {
    let dir = Fixture::new();
    let track = dir.wav("茶壶");
    fs::write(
        track.with_extension("lrc"),
        "[00:00]作词：小碗\n[00:01]数雨",
    )
    .unwrap();
    fs::write(
        track.with_extension("ttml"),
        "<tt><p begin='1s'>数雨</p></tt>",
    )
    .unwrap();
    fs::write(
        track.with_extension("yrc"),
        "[1000,1000](1000,250,0)数(1250,750,0)雨",
    )
    .unwrap();
    fs::write(track.with_extension("trans.lrc"), "[00:01]Count the rain").unwrap();
    let mut m = Media::default();
    m.import(vec![track]);
    wait(&mut m, |m| !m.importing && m.lyrics_settled());
    assert_eq!(m.lyrics, [(0., "作词：小碗".into()), (1., "数雨".into())]);
    assert_eq!(m.translations, ["", "Count the rain"]);
    assert_eq!(m.word_progress(1, 1.125), Some(0.25));
}

#[test]
fn credits_keep_simultaneous_roles_and_never_take_the_first_word_or_translation() {
    let data = serde_json::json!({
        "main": concat!(
            "{\"t\":0,\"c\":[{\"tx\":\"作词：甲\"}]}\n",
            "{\"t\":0,\"c\":[{\"tx\":\"作曲：乙\"}]}\n",
            "[00:00]作词 : 甲\n",
            "[0,800](0,800,0)正文\n[1000,800](1000,800,0)正文"),
        "translation":"[00:00]译一\n[00:01]译二",
        "romanization":"[00:00.1]pin"
    });
    let parsed = lyrics::parse(&data.to_string());
    assert_eq!(
        parsed.rows,
        [
            (0., "作词：甲".into()),
            (0., "作曲：乙".into()),
            (0., "正文".into()),
            (1., "正文".into())
        ]
    );
    assert_eq!(parsed.translations, ["", "", "译一", "译二"]);
    assert_eq!(parsed.romanizations, ["", "", "pin", ""]);
    assert_eq!(parsed.ends, [0., 0., 0.8, 1.8]);
}

#[test]
fn credits_ignore_invalid_headers_and_keep_plain_rows_without_inventing_metadata() {
    let raw = concat!(
        "{\"t\":0,\"c\":[{\"tx\":\"标签\"}]}\n",
        "{\"t\":-1,\"c\":[{\"tx\":\"作词：甲\"}]}\n",
        "{\"t\":0,\"c\":[{\"tx\":\"作曲：\"}]}\n",
        "{\"t\":0,\"c\":null}\n",
        "{\"t\":99999,\"c\":[{\"tx\":\"作曲：乙\"}]}\n",
        "[00:06]正文\n[00:07]正文"
    );
    assert_eq!(
        lyrics::parse(raw).rows,
        [(6., "正文".into()), (7., "正文".into())]
    );
    let raw = "\u{feff}{\"t\":250,\"c\":[{\"tx\":\"编曲：甲\"}]}\n[00:01]作曲：乙\n[00:04]正文";
    assert_eq!(
        lyrics::parse(raw).rows,
        [
            (0.25, "编曲：甲".into()),
            (1., "作曲：乙".into()),
            (4., "正文".into())
        ]
    );
}

#[test]
fn credits_preserve_translated_names_without_stealing_nearby_body_text() {
    let data = serde_json::json!({
        "main":"[00:00]作词：甲\n[00:01]作曲：乙\n[00:01.2]正文",
        "translation":"[00:00]Author A\n[00:01]译文",
        "romanization":"[00:00]jia\n[00:01.2]pin"
    });
    let parsed = lyrics::parse(&data.to_string());
    assert_eq!(parsed.translations, ["Author A", "", "译文"]);
    assert_eq!(parsed.romanizations, ["jia", "", "pin"]);
}

#[test]
fn credits_keep_primary_timing_and_distinct_people_when_reloading_cached_stream() {
    let packet = serde_json::json!({
        "main":"[0,600](0,600,0)作词：甲\n[2000,500](2000,500,0)丙",
        "credits":[[0,"作词 : 甲"],[0,"作词：乙"],[2500,"作曲：丁"]],
        "translation":"[00:02]译文"
    });
    let mut media = Media::default();
    let track = Track {
        path: PathBuf::new(),
        title: "样例".into(),
        artist: String::new(),
        album: String::new(),
        duration: 5.,
    };
    let index = media.prepare_stream("fixture", track);
    media.queue.push(index);
    media.apply_lyrics(&packet.to_string());
    wait(&mut media, |m| m.lyrics_settled());
    let revision = media.lyrics_revision;
    media.request_lyrics();
    wait(&mut media, |m| m.lyrics_settled());
    assert_ne!(media.lyrics_revision, revision);
    assert_eq!(
        media.lyrics,
        [
            (0., "作词：甲".into()),
            (0., "作词：乙".into()),
            (2., "丙".into())
        ]
    );
    assert_eq!(media.word_progress(0, 0.3), Some(0.5));
    assert_eq!(media.lyric_end, [0.6, 2., 2.5]);
    assert_eq!(media.translations, ["", "", "译文"]);
    media.apply_lyrics("[00:02]丙");
    wait(&mut media, |m| m.lyrics_settled());
    assert_eq!(media.lyrics, [(2., "丙".into())]);
    assert!(!media.has_word_timing(0));
}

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
    assert_eq!(
        (s_u.utf16_start, s_u.utf16_len, s_u.completed),
        (3, 1, false)
    );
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
fn ttml_separates_backing_vocals_preserves_entities_and_secondary_voice() {
    let raw = r#"<tt><body><p begin="0s" end="6000ms" ttm:agent="v2"><span begin="1s">A</span> <span begin="2s">B&amp;C</span><span ttm:role="x-bg"><span begin="3s">和声</span></span><span ttm:role="x-translation">译文</span><span ttm:role="x-roman">abc</span></p></body></tt>"#;
    let lines = lyrics::parse(raw);
    assert_eq!(lines.rows, vec![(0., "A B&C".into()), (3., "和声".into())]);
    assert_eq!(lines.ends, vec![6., 3.2]);
    assert_eq!(lines.translations, vec!["译文", ""]);
    assert_eq!(lines.romanizations, vec!["abc", ""]);
    assert_eq!(lines.secondary, vec![true, true]);
    assert_eq!(lines.backing, vec![1]);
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

#[test]
fn lyric_padding_is_not_a_word_and_never_shifts_visible_utf16_offsets() {
    for raw in [
        "[58000,2000](58000,100,0) (58100,100,0)　(58200,800,2)\u{200b} \u{a0}🚀(59000,500,0) A(59500,200,0) (59700,300,0)\t",
        r#"<tt><p begin="58s" end="60s"><span begin="58s"> </span><span begin="58.1s">　</span><span begin="58.2s" end="59s">&#x200B;  🚀</span><span begin="59s" end="59.5s"> A </span><span begin="59.5s"> </span></p></tt>"#,
    ] {
        let timeline = lyrics::parse(raw);
        assert_eq!(timeline.rows, [(58., "🚀 A".into())]);
        assert_eq!(timeline.ends, [60.]);
        assert!(timeline.backing.is_empty());
        let mut m = Media::default();
        m.words = timeline.words;
        assert_eq!(m.word_progress(0, 58.15), Some(0.));
        assert!(!m.sweeping(0,58.15));
        assert_eq!(m.next_word_wake(0,58.15), Some(58.2));
        let first = m.verbatim_span(0, 58.6).unwrap();
        assert_eq!((first.utf16_start, first.utf16_len), (0, 2));
        assert!((first.frac - 0.5).abs() < 0.001);
        let second = m.verbatim_span(0, 59.25).unwrap();
        assert_eq!((second.utf16_start, second.utf16_len), (2, 2));
        assert_eq!(m.verbatim_span(0, 59.6).unwrap().utf16_start, 4);
        assert!(!m.sweeping(0,59.6));
    }
    assert_eq!(
        lyrics::parse("[00:02]\u{feff}\u{200b}　 A B").rows,
        [(2., "A B".into())]
    );
}

#[test]
fn lyric_duet_and_backing_get_independent_timing_without_stealing_focus() {
    let packet = serde_json::json!({
        "main":r#"<tt><p begin="1s" end="5s" ttm:agent="v2">主<span ttm:role="x-bg"><span begin="2s" end="3s">伴</span><span begin="3s" end="4s">唱</span></span>句</p><p begin="5s" end="6s" ttm:agent="v20">（对唱）</p><p begin="6s" end="7s" ttm:role="x-bg">和声</p></tt>"#,
        "translation":"[00:01]主译\n[00:02]不能占位\n[00:05]次译"
    });
    let t = lyrics::parse(&packet.to_string());
    assert_eq!(
        t.rows,
        [
            (1., "主句".into()),
            (2., "伴唱".into()),
            (5., "（对唱）".into()),
            (6., "和声".into())
        ]
    );
    assert_eq!(t.secondary, [true, true, false, false]);
    assert_eq!(t.translations, ["主译", "", "次译", ""]);
    assert_eq!(t.backing, [1, 3]);
    let mut m = Media::default();
    m.lyrics = t.rows;
    m.words = t.words;
    m.lyric_end = t.ends;
    m.backing = t.backing;
    assert_eq!(m.lyric_focus(1, 2.5), 0);
    assert_eq!(m.lyric_focus(1, 4.8), 0);
    assert_eq!(m.lyric_focus(3, 6.5), 3);
    assert!(m.sweeping(0, 2.5));
    assert!(!m.sweeping(0, 4.1));
    let span = m.verbatim_span(1, 3.5).unwrap();
    assert_eq!((span.utf16_start, span.utf16_len, span.frac), (1, 1, 0.5));
}

#[test]
fn offset_monotonic_words_qrc_tail_ttml_dur_krc_language_and_redundant_translation_cleanup() {
    // 1. LRC / Enhanced LRC 与 QRC 全局 [offset:±ms] 偏移
    let lrc = lyrics::parse("[offset:500]\n[00:00.30]开头\n[00:02.00]<00:02.00>星<00:02.60>光<00:03.00>");
    assert_eq!(lrc.rows, [(0., "开头".into()), (1.5, "星光".into())]);
    let mut ml = Media::default();
    ml.words = lrc.words;
    assert_eq!(ml.word_progress(1, 1.8), Some(0.25));

    // 2. QRC XML 外壳解包与末标签后尾随闭括号/标点保留
    let qrc_xml = r#"<QrcInfos><Lyric_1 LyricContent="[offset:-200]&#10;[1000,500](甲(1000,500))&#10;[2000,500]乙(2000,500)！"/></QrcInfos>"#;
    let qrc = lyrics::parse(qrc_xml);
    assert_eq!(qrc.rows, [(1.2, "(甲)".into()), (2.2, "乙！".into())]);

    // 3. 逐字倒挂/重叠时间戳单调修正：保持字序，扫光平滑不回跳
    let inverted = lyrics::parse("[1000,2000](1000,600,-1)你(1500,500,0)好(1400,800,0)呀");
    assert_eq!(inverted.rows, [(1., "你好呀".into())]);
    let mut mi = Media::default();
    mi.words = inverted.words;
    let s0 = mi.verbatim_span(0, 1.25).unwrap();
    let s1 = mi.verbatim_span(0, 1.75).unwrap();
    let s2 = mi.verbatim_span(0, 2.1).unwrap();
    assert_eq!((s0.utf16_start, s1.utf16_start, s2.utf16_start), (0, 1, 2));
    assert!((s0.frac - 0.5).abs() < 0.02);
    assert!((s1.frac - 0.5).abs() < 0.02);
    assert!((s2.frac - 0.5).abs() < 0.02);

    // 4. TTML 支持 dur、缺省 p@begin 回退与 x-romanization 别名
    let ttml = r#"<tt><body><p dur="3s"><span begin="2s" dur="1s">缺省</span><span ttm:role="x-romanization">que sheng</span></p></body></tt>"#;
    let t = lyrics::parse(ttml);
    assert_eq!(t.rows, [(2., "缺省".into())]);
    assert_eq!(t.ends, [5.]);
    assert_eq!(t.romanizations, ["que sheng"]);

    // 5. KRC 内嵌 [language:<base64>] 提取翻译与音译，并抑制冗余译文与 // 占位
    // {"content":[{"type":1,"lyricContent":[["Hello"],["Star River"]]},{"type":0,"lyricContent":[["he"],["xing","he"]]}]}
    let lang_b64 = "eyJjb250ZW50IjpbeyJ0eXBlIjoxLCJseXJpY0NvbnRlbnQiOltbIkhlbGxvIl0sWyJTdGFyIFJpdmVyIl1dfSx7InR5cGUiOjAsImx5cmljQ29udGVudCI6W1siaGUiXSxbInhpbmciLCJoZSJdXX1dfQ==";
    let krc = format!("[language:{lang_b64}]\n[1000,800]<0,800,0>Hello\n[2000,1000]<0,500,0>星<500,500,0>河");
    let kp = lyrics::parse(&krc);
    assert_eq!(kp.rows, [(1., "Hello".into()), (2., "星河".into())]);
    assert_eq!(kp.translations, ["", "Star River"]);
    assert_eq!(kp.romanizations, ["he", "xing he"]);

    // 6. 翻译对齐过滤 //、支持同刻相邻译文容差匹配、抑制与原文一致的冗余翻译
    let aligned = serde_json::json!({
        "main": "[00:01.00]Hello World\n[00:05.00]第一句\n[00:05.10]第二句\n[00:09.00]空译句",
        "translation": "[00:01.00]hello  world\n[00:05.00]译一\n[00:05.00]译二\n[00:09.00]//"
    });
    let ap = lyrics::parse(&aligned.to_string());
    assert_eq!(ap.translations, ["", "译一", "译二", ""]);
}
