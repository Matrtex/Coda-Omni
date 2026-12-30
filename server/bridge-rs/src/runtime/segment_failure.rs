// 分片失败沿用 502，只通过固定响应头区分超时、时钟校验和普通取片失败。
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reject {
    Fetch,
    Timeout,
    Clock,
}

impl IntoResponse for Reject {
    fn into_response(self) -> Response {
        let reason = match self {
            Self::Clock => "clock",
            Self::Timeout => "timeout",
            Self::Fetch => "fetch",
        };
        (StatusCode::BAD_GATEWAY, [("x-coda-segment-error", reason)]).into_response()
    }
}

pub(super) fn validate(
    result: Result<Value, Error>,
    root: &FilePath,
    id: &str,
    i: usize,
    timeline: &Mutex<Timeline>,
) -> Result<u64, Reject> {
    let v = match result {
        Ok(v) if v["ok"] == true => v,
        Err(("native-timeout", _)) => return Err(Reject::Timeout),
        _ => return Err(Reject::Fetch),
    };
    let path = checked(root, id, Some(i), Some(&v["path"])).map_err(|_| Reject::Fetch)?;
    let bytes = plain(&path, false).map_err(|_| Reject::Fetch)?;
    if v.get("bytes").is_some_and(|n| n.as_u64() != Some(bytes)) {
        return Err(Reject::Fetch);
    }
    let mut timeline = timeline.lock().map_err(|_| Reject::Fetch)?;
    if let Some(clock) = timeline.clock {
        timeline.durations[i] = clock
            .measure(&path, timeline.durations[i])
            .ok_or(Reject::Clock)?;
    }
    Ok(bytes)
}
