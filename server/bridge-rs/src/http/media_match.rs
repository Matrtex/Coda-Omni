// 跨平台原唱严格匹配评分器：过滤翻唱、乐器演奏、变速、AI、伴奏、Live 与错误歌手，保证跨源换源优先命中原唱。

use crate::domain::models::extract_artist_text;
use serde_json::Value;

const COVER_MARKERS: &[&str] = &[
    "原唱", "翻唱", "翻自", "翻弹", "翻奏", "翻录", "cover", "伴奏", "伴唱", "消音",
    "纯音乐", "纯人声", "阿卡贝拉", "acapella", "钢琴", "吉他", "古筝", "二胡", "笛子",
    "唢呐", "小提琴", "大提琴", "萨克斯", "口琴", "架子鼓", "尤克里里", "八音盒", "独奏",
    "指弹", "女声", "男声", "女生版", "男生版", "改词", "填词", "dj", "remix", "mashup",
    "bootleg", "电音", "鬼畜", "加速", "降调", "慢放", "变速", "0.8x", "0.85x", "1.2x",
    "nightcore", "sped up", "slowed", "reverb", "3d", "8d", "环绕", "教学", "弹唱", "铃声",
    "片段", "试听", "高潮", "副歌", "合集", "串烧", "reaction", "卡拉ok", "karaoke", "demo",
    "bgm", "inst", "instrumental", "acoustic", "piano", "guitar", "violin", "ai翻", "ai唱", "ai版",
];
const ARTIST_DERIVATIVE_MARKERS: &[&str] = &["翻唱", "伴奏", "钢琴", "吉他", "纯音乐", "dj", "ai翻", "ai唱"];
const LIVE_MARKERS: &[&str] = &["live", "现场", "演唱会", "音乐会", "巡演", "unplugged"];

fn normalize_match_text(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn strip_title_suffix(raw: &str) -> &str {
    let trimmed = raw.trim();
    for sep in ['(', '（', '[', '【', '|', '｜'] {
        if let Some(idx) = trimmed.find(sep) {
            let head = trimmed[..idx].trim();
            if !head.is_empty() {
                return head;
            }
        }
    }
    trimmed
}

fn parse_artist_tokens(song: &Value) -> Vec<String> {
    extract_artist_text(song)
        .split(['/', '、', ',', '&'])
        .map(normalize_match_text)
        .filter(|s| !s.is_empty() && s != "未知歌手")
        .collect()
}

/// 严格校验跨平台候选曲目与原曲的匹配度，过滤翻唱/乐器/变速/伴奏/Live/串烧与不同歌手错配，返回可信度分值。
pub(crate) fn score_cross_match_candidate(
    target_song: &Value,
    cand_source_id: &str,
    hit: &Value,
    allow_ugc: bool,
) -> Option<i32> {
    let t_title_raw = target_song.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let h_title_raw = hit.get("title").and_then(Value::as_str).unwrap_or("").trim();
    if t_title_raw.is_empty() || h_title_raw.is_empty() {
        return None;
    }

    let t_lower = t_title_raw.to_lowercase();
    let h_lower = h_title_raw.to_lowercase();
    for &marker in COVER_MARKERS {
        if h_lower.contains(marker) && !t_lower.contains(marker) {
            return None;
        }
    }
    for &marker in LIVE_MARKERS {
        if h_lower.contains(marker) && !t_lower.contains(marker) {
            return None;
        }
    }
    if h_lower.contains('+') && !t_lower.contains('+') {
        return None;
    }

    let t_dur = target_song.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    let h_dur = hit.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    if h_dur > 0 && (h_dur < 60_000 || h_dur > 600_000) {
        return None;
    }
    if t_dur > 30_000 && h_dur > 0 && (h_dur - t_dur).abs() > 25_000 {
        return None;
    }

    let t_base = normalize_match_text(strip_title_suffix(t_title_raw));
    let h_base = normalize_match_text(strip_title_suffix(h_title_raw));
    let h_full = normalize_match_text(h_title_raw);
    if t_base.is_empty() || h_full.is_empty() {
        return None;
    }

    let t_artists = parse_artist_tokens(target_song);
    let h_artists = parse_artist_tokens(hit);
    let t_artist_raw = extract_artist_text(target_song).to_lowercase();
    let h_artist_raw = extract_artist_text(hit).to_lowercase();
    for &marker in ARTIST_DERIVATIVE_MARKERS {
        if h_artist_raw.contains(marker) && !t_artist_raw.contains(marker) {
            return None;
        }
    }
    let is_ugc = cand_source_id.eq_ignore_ascii_case("bilibili");

    let mut score = if is_ugc {
        if !allow_ugc || t_artists.is_empty() {
            return None;
        }
        if !h_full.contains(&t_base) {
            return None;
        }
        if let Some(primary) = t_artists.first() {
            if !h_full.contains(primary) {
                return None;
            }
        }
        if t_dur > 30_000 && h_dur > 0 && (h_dur - t_dur).abs() > 15_000 {
            return None;
        }
        if t_dur == 0 && h_dur > 0 && (h_dur < 90_000 || h_dur > 420_000) {
            return None;
        }
        let mut s = 80;
        if h_lower.contains("无损") || h_lower.contains("hi-res") || h_lower.contains("flac") {
            s += 20;
        }
        if h_lower.contains("mv") {
            s -= 25;
        }
        s
    } else {
        let title_exact = !h_base.is_empty() && t_base == h_base;
        let t_len = t_base.chars().count();
        let h_len = h_base.chars().count();
        let title_near = t_len >= 2
            && h_len >= 2
            && (h_base.contains(&t_base) || t_base.contains(&h_base))
            && h_len.abs_diff(t_len) <= 8;
        if !title_exact && !title_near {
            return None;
        }
        if !t_artists.is_empty() {
            let artist_matched = t_artists.iter().any(|ta| {
                h_artists.iter().any(|ha| {
                    ha == ta
                        || (ta.chars().count() >= 2
                            && ha.chars().count() >= 2
                            && (ha.contains(ta) || ta.contains(ha)))
                })
            });
            if !artist_matched {
                return None;
            }
        }
        200 + if title_exact { 40 } else { 0 }
    };

    if t_dur > 30_000 && h_dur > 0 {
        let diff = (h_dur - t_dur).abs();
        if diff <= 6_000 {
            score += 30;
        } else if diff <= 14_000 {
            score += 15;
        }
    }
    Some(score)
}

/// 音频物理体积校验：拦截「当前音乐仅在某平台播放」等 5~15 秒版权语音提示（如 181KB MP3）及未标注 isTrial 的短试听片段。
pub(crate) fn is_suspiciously_short_audio_bytes(content_length: u64, target_duration_ms: i64) -> bool {
    if content_length == 0 {
        return false;
    }
    if target_duration_ms > 0 && target_duration_ms < 60_000 {
        return false;
    }
    if content_length < 280_000 {
        return true;
    }
    if target_duration_ms >= 90_000 {
        let min_full_bytes = ((target_duration_ms / 1000) as u64).saturating_mul(3_500);
        if content_length < min_full_bytes {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_short_copyright_voice_prompts_and_unflagged_trials() {
        assert!(is_suspiciously_short_audio_bytes(181_521, 247_000));
        assert!(is_suspiciously_short_audio_bytes(181_521, 0));
        assert!(is_suspiciously_short_audio_bytes(480_000, 247_000));
        assert!(!is_suspiciously_short_audio_bytes(4_257_925, 247_000));
        assert!(!is_suspiciously_short_audio_bytes(180_000, 35_000));
    }

    #[test]
    fn rejects_covers_female_voice_ai_and_wrong_singer() {
        let target = json!({
            "title": "晴天",
            "artists": ["周杰伦"],
            "durationMs": 269000
        });
        assert!(score_cross_match_candidate(
            &target,
            "bilibili",
            &json!({"title": "周杰伦 晴天 女声版 温柔治愈", "artists": ["某UP"], "durationMs": 268000}),
            true
        ).is_none());
        assert!(score_cross_match_candidate(
            &target,
            "bilibili",
            &json!({"title": "晴天 - 周杰伦 (指弹吉他)", "artists": ["吉他手"], "durationMs": 268000}),
            true
        ).is_none());
        assert!(score_cross_match_candidate(
            &target,
            "netease",
            &json!({"title": "晴天", "artists": ["某翻唱歌手"], "durationMs": 269000}),
            true
        ).is_none());
        let official = score_cross_match_candidate(
            &target,
            "netease",
            &json!({"title": "晴天", "artists": ["周杰伦"], "durationMs": 269000}),
            true
        );
        assert!(official.unwrap_or(0) >= 240);
    }
}
