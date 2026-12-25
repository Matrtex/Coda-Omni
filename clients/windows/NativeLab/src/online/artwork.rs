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
    bytes: usize,
}
struct Entry {
    state: State,
    last: Instant,
}
enum State {
    Downloading,
    Failed(Instant),
    Ready {
        path: PathBuf,
        size: usize,
        _handle: File,
    },
}

impl Online {
    pub fn cover(&mut self, url: &str) -> Option<PathBuf> {
        if !self.ready || url.is_empty() || url.len() > 8192 {
            return None;
        }
        if let Some(entry) = self.images.items.get_mut(url) {
            entry.last = Instant::now();
            match &entry.state {
                State::Ready { path, .. } => return Some(path.clone()),
                State::Downloading => return None,
                State::Failed(at) if at.elapsed() < Duration::from_secs(90) => return None,
                State::Failed(_) => (),
            }
        }
        let request = route(url)?;
        let key = url.to_string();
        let dir = self.root.join("artwork");
        self.images.serial = self.images.serial.wrapping_add(1);
        let serial = self.images.serial;
        if self.submit(Group::Image, move |task| {
            let state = task
                .http
                .download("GET", &request, &[], 8 << 20)
                .ok()
                .and_then(|data| store(&dir, &data, serial))
                .unwrap_or_else(|| State::Failed(Instant::now()));
            task.deliver(move |o| o.images.update(key, state))
        }) {
            self.images.update(url.into(), State::Downloading);
        }
        None
    }
}

impl Images {
    fn update(&mut self, key: String, state: State) {
        if let State::Ready { size, .. } = &state {
            self.bytes += size;
        }
        self.items.insert(
            key,
            Entry {
                state,
                last: Instant::now(),
            },
        );
        while self.items.len() > 256 || self.bytes > 64 << 20 {
            let Some(key) = self
                .items
                .iter()
                .filter(|(_, e)| !matches!(e.state, State::Downloading))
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
                self.bytes -= size;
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
}
