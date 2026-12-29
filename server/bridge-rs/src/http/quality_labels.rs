// 将播放回执关联至当前来源的声明档位，保留未知扩展键及插件的自定义名称。
use serde_json::Value;

fn declared<'a>(rows: &'a [Value], id: &str) -> Option<&'a Value> {
    if let Some(exact) = rows.iter().find(|q| q["id"] == id) {
        return Some(exact);
    }
    let mut candidates = rows.iter().filter(|q| {
        q["id"].as_str().is_some_and(|key| key.eq_ignore_ascii_case(id))
    });
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

pub(super) fn fill_labels(rows: &mut [Value], profile: &[Value]) {
    for row in rows {
        let Some(id) = row["id"].as_str() else { continue };
        if row["label"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(id)) {
            if let Some(source) = declared(profile, id) {
                row["label"] = source["label"].clone();
            }
        }
    }
}

pub(super) fn align_audio(audio: &mut Value, rows: &[Value]) {
    let Some(id) = audio["quality"].as_str().map(str::trim) else { return };
    let Some(row) = declared(rows, id) else {
        audio["quality"] = Value::from(id);
        return;
    };
    let label = row["label"].as_str().unwrap_or_default().trim();
    if !label.is_empty() && !(label.is_ascii() && label.eq_ignore_ascii_case(id))
        && !label.contains("试听") && !label.to_ascii_lowercase().contains("trial")
        && !label.to_ascii_lowercase().contains("preview")
    {
        audio["qualityLabel"] = Value::from(label);
    }
    audio["quality"] = row["id"].clone();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn response_uses_declared_spelling_and_label_without_inventing_switch_targets() {
        let profile = [json!({"id":"Mix","label":"现场混音"})];
        let mut rows = [json!({"id":"MIX","label":"MIX"})];
        fill_labels(&mut rows, &profile);
        let mut audio = json!({"quality":" mix ","qualityLabel":"旧名称"});
        align_audio(&mut audio, &rows);
        assert_eq!(audio, json!({"quality":"MIX","qualityLabel":"现场混音"}));
        let mut extra = json!({"quality":"bonus","qualityLabel":"附加音轨"});
        let original = extra.clone();
        align_audio(&mut extra, &rows);
        assert_eq!(extra, original);
        let ambiguous = [json!({"id":"Mix"}), json!({"id":"MIX"})];
        assert!(declared(&ambiguous, "mix").is_none());
        assert_eq!(declared(&ambiguous, "Mix"), Some(&ambiguous[0]));
    }
}
