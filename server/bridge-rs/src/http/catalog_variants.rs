// 扩展目录平台变体解析与安全校验：保留严格 64 位 SHA-256 匹配、相对路径解析、SSRF 边界过滤与安全回退纯 JS 包。

use serde_json::{Map, Value};
use url::Url;

pub(crate) fn valid_sha256_hex(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim().to_ascii_lowercase();
    (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).then_some(s)
}

/// 校验并归一化目录条目的 `variants` 相对下载地址：仅保留通过 scheme 与 SSRF 白名单校验的变体，非法或越界变体移除以安全回退顶层通用包。
pub(crate) fn sanitize_catalog_variants(
    entry: &mut Map<String, Value>,
    base: &Url,
    allow_url: &impl Fn(&str) -> bool,
) {
    let Some(variants) = entry.get_mut("variants").and_then(Value::as_object_mut) else {
        return;
    };
    variants.retain(|_, spec| {
        let Some(vobj) = spec.as_object_mut() else {
            return false;
        };
        let Some(raw_u) = vobj
            .get("url")
            .or_else(|| vobj.get("downloadUrl"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
        else {
            return false;
        };
        let Ok(abs) = base.join(&raw_u) else {
            return false;
        };
        if (abs.scheme() != "http" && abs.scheme() != "https") || !allow_url(abs.as_str()) {
            return false;
        }
        vobj.insert("url".to_string(), Value::String(abs.to_string()));
        true
    });
}

/// 按目标平台候选列表优先匹配目录项中的 `variants[target]`（强制要求合法 64 位十六进制 SHA-256），未命中或摘要缺失/非法时安全回退顶层通用包。
pub(crate) fn select_catalog_package(
    item: &Value,
    targets: &[&str],
    base_url: Option<&str>,
) -> Option<(String, Option<String>, Option<u64>, bool)> {
    let resolve_url = |raw: &str| -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return Some(trimmed.to_string());
        }
        base_url
            .and_then(|b| Url::parse(b).ok())
            .and_then(|base| base.join(trimmed).ok())
            .map(|u| u.to_string())
            .or_else(|| Some(trimmed.to_string()))
    };
    let read_variant_spec = |spec: &Value| -> Option<(String, String, Option<u64>)> {
        let raw_url = spec
            .get("url")
            .or_else(|| spec.get("downloadUrl"))
            .and_then(Value::as_str)?;
        let url = resolve_url(raw_url)?;
        let sha = valid_sha256_hex(spec.get("sha256").and_then(Value::as_str))?;
        let size = spec.get("sizeBytes").and_then(Value::as_u64);
        Some((url, sha, size))
    };
    if let Some(variants) = item.get("variants").and_then(Value::as_object) {
        for &target in targets {
            if let Some((_, spec)) = variants.iter().find(|(k, _)| k.eq_ignore_ascii_case(target)) {
                if let Some((url, sha, size)) = read_variant_spec(spec) {
                    return Some((url, Some(sha), size, true));
                }
            }
        }
        for &target in targets {
            if let Some(spec) = variants.values().find(|v| {
                v.get("targetTriple")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.eq_ignore_ascii_case(target))
            }) {
                if let Some((url, sha, size)) = read_variant_spec(spec) {
                    return Some((url, Some(sha), size, true));
                }
            }
        }
    }
    let raw_url = item
        .get("url")
        .or_else(|| item.get("downloadUrl"))
        .and_then(Value::as_str)?;
    let url = resolve_url(raw_url)?;
    let sha = item
        .get("sha256")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let size = item.get("sizeBytes").and_then(Value::as_u64);
    Some((url, sha, size, false))
}
