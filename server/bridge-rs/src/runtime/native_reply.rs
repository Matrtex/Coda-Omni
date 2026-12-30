// 三符号 ABI 先检查缓冲区边界，解析后再核对分段状态码和错误对象。
use super::{PluginBuffer, Value, MAX_STDIN_BYTES};

pub(super) fn stream_method(method: &str) -> bool {
    matches!(
        method,
        "stream_open" | "stream_fetch_segment" | "stream_close"
    )
}

pub(super) fn read(op: &str, rc: i32, buf: &PluginBuffer) -> Result<Value, (&'static str, String)> {
    let bad = || ("invalid-addon-response", "原生模块回执无效".to_owned());
    if buf.data.is_null()
        || buf.len == 0
        || buf.len > buf.capacity
        || buf.capacity > MAX_STDIN_BYTES as usize
    {
        return Err(bad());
    }
    let raw = unsafe { std::slice::from_raw_parts(buf.data, buf.len) };
    let value: Value = serde_json::from_slice(raw).map_err(|_| bad())?;
    if stream_method(op)
        && (value["ok"] != (rc == 0)
            || (rc != 0
                && (value["code"].as_str().is_none_or(str::is_empty)
                    || !value["message"].is_string())))
    {
        return Err(bad());
    }
    Ok(value)
}

// 显式清单须完整。协议也允许同包脚本预知能力，通过 stream_open 再协商。
pub(super) fn available(rc: i32, info: &Value) -> bool {
    if rc != 0 {
        return info["ok"] == false
            && info["code"] == "unsupported_op"
            && info["message"].is_string();
    }
    match info.get("methods") {
        Some(Value::Array(items)) => ["stream_open", "stream_fetch_segment", "stream_close"]
            .iter()
            .all(|m| items.iter().any(|v| v == m)),
        None => info["ok"] == true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_empty_or_partial_capability() {
        use serde_json::json;
        assert!(!available(0, &json!({})));
        assert!(!available(0, &json!({"ok":true,"methods":[]})));
        assert!(!available(0, &json!({"methods":["stream_open"]})));
        assert!(available(
            1,
            &json!({"ok":false,"code":"unsupported_op","message":"unknown"})
        ));
    }

    #[test]
    fn validates_before_borrow_and_requires_consistent_status() {
        let mut data = br#"{"ok":true}"#.to_vec();
        let mut buf = PluginBuffer {
            data: data.as_mut_ptr(),
            len: data.len(),
            capacity: data.len(),
        };
        assert!(read("stream_open", 0, &buf).is_ok());
        assert!(read("stream_open", 1, &buf).is_err());
        buf.capacity -= 1;
        assert!(read("stream_open", 0, &buf).is_err());
        buf.capacity = MAX_STDIN_BYTES as usize + 1;
        assert!(read("stream_open", 0, &buf).is_err());
        buf.capacity = data.len();
        data[2] = 0xff;
        assert!(read("stream_open", 0, &buf).is_err());
    }
}
