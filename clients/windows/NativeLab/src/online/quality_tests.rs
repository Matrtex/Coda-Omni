// 验证单曲音质、缓存与试听票据约束。
use super::*;

#[test]
fn quality_prefers_dynamic_then_profile_and_hides_when_unsupported() {
    let dynamic = json!({
        "sourceName": "模拟源",
        "qualities": [
            {"id": " hires ", "label": "Hi-Res"},
            {"id": "hires", "label": "重复"},
            {"id": "lossless", "label": "无损", "selectable": false}
        ],
        "profile": {"qualities": [{"id": "standard", "label": "标准"}]}
    });
    let c = parse_catalog(&dynamic);
    assert!(c.supports_switch);
    assert_eq!(c.options.len(), 2);
    assert_eq!(c.options[0].id, "hires");
    assert_eq!(selectable_ids(&c.options, c.supports_switch), ["hires"]);

    let profile_only = json!({
        "profile": {"qualities": [{"id": "standard", "label": "标准"}]}
    });
    let c2 = parse_catalog(&profile_only);
    assert!(c2.supports_switch);
    assert_eq!(
        selectable_ids(&c2.options, c2.supports_switch),
        ["standard"]
    );

    let disabled = json!({
        "supportsQualitySwitch": false,
        "qualities": [{"id": "lossless", "label": "无损"}]
    });
    let c3 = parse_catalog(&disabled);
    assert!(!c3.supports_switch);
    assert!(selectable_ids(&c3.options, c3.supports_switch).is_empty());

    let empty = json!({"qualities": []});
    let c4 = parse_catalog(&empty);
    assert!(!c4.supports_switch && c4.options.is_empty());
}

#[test]
fn quality_cache_respects_ttl_and_context_invalidation() {
    let mut o = Online {
        playing_source: "src".into(),
        ..Default::default()
    };
    let song = Song {
        source: "src".into(),
        id: "1".into(),
        ..Default::default()
    };
    let key = song_key(&song);
    let ctx = (o.plugin_ver, o.account_ver, "src".to_string());
    o.quality_state.song_key.clone_from(&key);
    o.apply_quality_catalog(
        parse_catalog(&json!({"qualities":[{"id":"lossless"}]})),
        ctx.clone(),
    );
    assert!(o.quality_state.is_fresh(&key, &ctx));
    assert_eq!(o.qualities, ["lossless"]);
    o.quality_state.invalidate_cache();
    assert!(!o.quality_state.is_fresh(&key, &ctx));
    // 插件明确撤回档位后应清空菜单。
    o.apply_quality_catalog(parse_catalog(&json!({"qualities":[]})), ctx);
    assert!(o.qualities.is_empty() && !o.supports_quality_switch);
}

#[test]
fn proxy_and_quality_must_match_request() {
    let mut row = json!({"sourceId":"test","status":"playable","audio":{
        "quality":" lossless ","proxiedUrl":"/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef"
    }});
    assert!(ticket(&row, 56000, "test", "lossless").is_ok());
    assert!(ticket(&row, 56000, "other", "lossless").is_err());
    assert!(ticket(&row, 56000, "test", "higher").is_err());
    row["audio"]["isPreview"] = json!(true);
    assert!(ticket(&row, 56000, "test", "lossless").is_err());
    row["audio"]["isPreview"] = json!(false);
    row["status"] = json!("trial_only");
    assert!(ticket(&row, 56000, "test", "lossless").is_err());
    assert!(ticket(&row, 56000, "test", "").is_ok());
    row["audio"]["proxiedUrl"] = json!("http://example.invalid/audio");
    assert!(ticket(&row, 56000, "test", "").is_err());
}

#[test]
fn fixed_profile_stays_locked_until_dynamic_switch_is_confirmed() {
    let mut o = Online::default();
    o.plugins.push(crate::online::Plugin {
        id: "sample".into(),
        enabled: true,
        fixed_quality: true,
        ..Default::default()
    });
    let ctx = (0, 0, "sample".to_owned());
    let raw = json!({"qualities":[{"id":"trial"},{"id":"full","available":false}]});
    o.apply_fallback_qualities(parse_options(&raw, "qualities"), ctx.clone());
    assert!(o.qualities.is_empty() && !o.supports_quality_switch);
    let dynamic = json!({"supportsQualitySwitch":true,"qualities":[{"id":"new"}]});
    o.apply_quality_catalog(parse_catalog(&dynamic), ctx);
    assert_eq!(o.qualities, ["new"]);
    o.current_preview = true;
    o.cancel_playback();
    assert!(!o.current_preview);
}
