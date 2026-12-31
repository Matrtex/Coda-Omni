// 分片失败沿用 502，通过 core/native 共享错误分类和固定响应头区分超时、时钟与取片失败。
use super::*;
use coda_native::failure::{SegmentError, SEGMENT_ERROR_HEADER};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reject(pub SegmentError);

impl IntoResponse for Reject {
    fn into_response(self) -> Response {
        (
            StatusCode::BAD_GATEWAY,
            [(SEGMENT_ERROR_HEADER, self.0.header_value())],
        )
            .into_response()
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
        Err((code, _)) => return Err(Reject(SegmentError::from_native_code(code))),
        _ => return Err(Reject(SegmentError::Fetch)),
    };
    let path = checked(root, id, Some(i), Some(&v["path"]))
        .map_err(|_| Reject(SegmentError::Fetch))?;
    let bytes = plain(&path, false).map_err(|_| Reject(SegmentError::Fetch))?;
    if v.get("bytes").is_some_and(|n| n.as_u64() != Some(bytes)) {
        return Err(Reject(SegmentError::Fetch));
    }
    let mut timeline = timeline.lock().map_err(|_| Reject(SegmentError::Fetch))?;
    if let Some(clock) = timeline.clock {
        let estimate = timeline
            .part_seconds(i)
            .ok_or(Reject(SegmentError::Clock))?;
        let measured = clock
            .measure(&path, estimate)
            .ok_or(Reject(SegmentError::Clock))?;
        if !timeline.replace_part(i, measured) {
            return Err(Reject(SegmentError::Clock));
        }
    }
    Ok(bytes)
}
