// 同一封面 URL 合并为一次请求，临时文件由内核在最后一个文件句柄关闭时回收。
use super::{engine::Group, transport::escape, Online};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Images {
    items: HashMap<String, Entry>,
    serial: u64,
    revision: u64,
    bytes: usize,
    frame_budget: Option<usize>,
    deferred: bool,
}
struct Entry {
    state: State,
    last: Instant,
}
enum State {
    Downloading {
        priority: bool,
    },
    Failed(Instant),
    Ready {
        path: PathBuf,
        size: usize,
        _handle: File,
    },
}

const IMAGE_DOWNLOAD_TIMEOUT_MS: i32 = 12_000;
const IMAGE_RETRY_COOLDOWN: Duration = Duration::from_secs(12);

impl Online {
    pub fn cover(&mut self, url: &str) -> Option<PathBuf> {
        self.fetch_cover(url, false)
    }

    pub fn cover_priority(&mut self, url: &str) -> Option<PathBuf> {
        self.fetch_cover(url, true)
    }

    pub fn cover_failed(&self, url: &str) -> bool {
        matches!(
            self.images.items.get(url).map(|e| &e.state),
            Some(State::Failed(_))
        )
    }

    pub fn cover_ready(&self, url: &str) -> bool {
        matches!(
            self.images.items.get(url).map(|e| &e.state),
            Some(State::Ready { .. })
        )
    }

    pub fn cancel_images(&mut self) {
        self.cancel(Group::Image);
        self.images.clear_downloading();
    }

    /// 设置冷启动期间每帧普通远程封面的最大新发请求数；超出预算的封面留待后续帧切片拉取。
    pub fn begin_cover_budget(&mut self, limit: Option<usize>) {
        self.images.frame_budget = limit;
        self.images.deferred = false;
    }

    pub fn has_deferred_covers(&self) -> bool {
        self.images.deferred
    }

    fn fetch_cover(&mut self, url: &str, priority: bool) -> Option<PathBuf> {
        if !self.ready || url.is_empty() || url.len() > 8192 {
            return None;
        }
        if let Some(entry) = self.images.items.get_mut(url) {
            entry.last = Instant::now();
            match &entry.state {
                State::Ready { path, .. } => return Some(path.clone()),
                State::Downloading { priority: p } if !priority || *p => return None,
                State::Downloading { .. } => (),
                State::Failed(at) if at.elapsed() < IMAGE_RETRY_COOLDOWN => return None,
                State::Failed(_) => (),
            }
        }
        if !priority {
            if let Some(rem) = self.images.frame_budget.as_mut() {
                if *rem == 0 {
                    self.images.deferred = true;
                    return None;
                }
                *rem -= 1;
            }
        }
        let request = route(url)?;
        let key = url.to_string();
        let dir = self.root.join("artwork");
        self.images.serial = self.images.serial.wrapping_add(1);
        let serial = self.images.serial;
        let group = if priority {
            Group::PriorityImage
        } else {
            Group::Image
        };
        if self.submit(group, move |task| {
            let state = task
                .http
                .download_with_timeout("GET", &request, &[], 8 << 20, IMAGE_DOWNLOAD_TIMEOUT_MS)
                .ok()
                .and_then(|data| store(&dir, &data, serial))
                .unwrap_or_else(|| State::Failed(Instant::now()));
            task.deliver(move |o| o.images.update(key, state))
        }) {
            self.images
                .update(url.into(), State::Downloading { priority });
        }
        None
    }
}

impl Images {
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    pub(super) fn clear_downloading(&mut self) {
        self.items
            .retain(|_, e| !matches!(e.state, State::Downloading { priority: false }));
    }

    fn update(&mut self, key: String, state: State) {
        if matches!(state, State::Failed(_))
            && matches!(
                self.items.get(&key),
                Some(Entry {
                    state: State::Ready { .. },
                    ..
                })
            )
        {
            return;
        }
        let completed = !matches!(state, State::Downloading { .. });
        if let State::Ready { size, .. } = &state {
            self.bytes += size;
        }
        if let Some(Entry {
            state: State::Ready { size, .. },
            ..
        }) = self.items.insert(
            key,
            Entry {
                state,
                last: Instant::now(),
            },
        ) {
            self.bytes = self.bytes.saturating_sub(size);
        }
        if completed {
            self.revision = self.revision.wrapping_add(1);
        }
        while self.items.len() > 256 || self.bytes > 64 << 20 {
            let Some(key) = self
                .items
                .iter()
                .filter(|(_, e)| !matches!(e.state, State::Downloading { .. }))
                .min_by_key(|(_, e)| e.last)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(Entry {
                state: State::Ready { size, .. },
                ..
            }) = self.items.remove(&key)
            {
                self.bytes = self.bytes.saturating_sub(size);
            }
        }
    }
}

fn route(url: &str) -> Option<String> {
    if url.contains(['\\', '#']) || url.chars().any(char::is_control) {
        return None;
    }
    if let Some(package) = url
        .strip_prefix("/api/plugins/")
        .and_then(|s| s.strip_suffix("/icon"))
    {
        return (super::valid_id(package) && !package.contains(['?', '#', '%']))
            .then(|| format!("/api/plugins/{}/icon", escape(package)));
    }
    let normalized = super::normalize_image_url(url);
    let url = normalized.as_str();
    if url.starts_with("/api/proxy/image?url=") {
        Some(url.to_string())
    } else if url.starts_with("https://") || url.starts_with("http://") {
        Some(format!("/api/proxy/image?url={}", escape(url)))
    } else {
        None
    }
}

fn store(dir: &Path, data: &[u8], serial: u64) -> Option<State> {
    let extension = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if data.starts_with(b"\xff\xd8\xff") {
        "jpg"
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        "webp"
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        "gif"
    } else if data.starts_with(b"BM") {
        "bmp"
    } else {
        return None;
    };
    fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("{}-{serial:016x}.{extension}", std::process::id()));
    let mut handle = OpenOptions::new()
        .create_new(true)
        .write(true)
        .custom_flags(0x04000000)
        .open(&path)
        .ok()?;
    handle.write_all(data).ok()?;
    Some(State::Ready {
        path,
        size: data.len(),
        _handle: handle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_images_reach_the_proxy() {
        assert!(route("/api/auth/summary").is_none());
        assert_eq!(
            route("/api/plugins/local-pack/icon").as_deref(),
            Some("/api/plugins/local-pack/icon")
        );
        for path in [
            "/api/plugins/../icon",
            "/api/plugins/test%2fa/icon",
            "/api/plugins/x/y/icon",
            "/api/plugins/a?q/icon",
        ] {
            assert!(route(path).is_none());
        }
        assert!(route("file:///C:/test.jpg").is_none());
        assert!(route("/api/proxy/image?url=x\r\n").is_none());
        assert_eq!(
            route("https://example.invalid/a?b=1&c=2").unwrap(),
            "/api/proxy/image?url=https%3A%2F%2Fexample.invalid%2Fa%3Fb%3D1%26c%3D2"
        );
        assert_eq!(
            route("//example.invalid/u/{size}/a.jpg").unwrap(),
            "/api/proxy/image?url=https%3A%2F%2Fexample.invalid%2Fu%2F400%2Fa.jpg"
        );
    }
    #[test]
    fn artwork_is_readable_and_removed_when_evicted() {
        let dir = std::env::temp_dir().join(format!("coda-art-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let data = b"\x89PNG\r\n\x1a\n";
        let state = store(&dir, data, 3).unwrap();
        let State::Ready { path, .. } = &state else {
            panic!()
        };
        let path = path.clone();
        assert_eq!(fs::read(&path).unwrap(), data);
        drop(state);
        assert!(!path.exists());
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn image_revision_bumps_on_completion_and_preserves_ready_over_late_failure() {
        let dir = std::env::temp_dir().join(format!("coda-art-rev-{}", std::process::id()));
        let _ = fs::create_dir(&dir);
        let mut images = Images::default();
        assert_eq!(images.revision(), 0);
        images.update("u1".into(), State::Downloading { priority: false });
        assert_eq!(images.revision(), 0);
        let ready = store(&dir, b"\x89PNG\r\n\x1a\n", 7).unwrap();
        images.update("u1".into(), ready);
        assert_eq!(images.revision(), 1);
        // 晚到的失败回调不得覆盖已就绪的封面，也不应多推版本号。
        images.update("u1".into(), State::Failed(Instant::now()));
        assert_eq!(images.revision(), 1);
        assert!(matches!(
            images.items.get("u1").map(|e| &e.state),
            Some(State::Ready { .. })
        ));
        // 页面切换清理仅取消普通下载项，保留当前播放优先下载项与已就绪封面。
        images.update("u2".into(), State::Downloading { priority: false });
        images.update("u3".into(), State::Downloading { priority: true });
        images.clear_downloading();
        assert!(images.items.contains_key("u1"));
        assert!(!images.items.contains_key("u2"));
        assert!(images.items.contains_key("u3"));
        images.items.clear();
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn startup_cover_budget_slices_normal_requests_and_marks_deferred() {
        let mut o = Online {
            ready: true,
            ..Default::default()
        };
        o.begin_cover_budget(Some(0));
        assert!(o.cover("https://example.invalid/a.jpg").is_none());
        assert!(o.has_deferred_covers());
        // 下一帧解除预算后延迟标志复位，避免永久占位或空转。
        o.begin_cover_budget(None);
        assert!(!o.has_deferred_covers());
    }
}
