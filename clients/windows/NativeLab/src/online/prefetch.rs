// 仅在实际起播后预热下一首控制面，队列改变时撤销旧连接，不投递界面事件。
use super::{engine::Group, Online, Song};
use serde_json::json;

impl Online {
    pub(crate) fn prefetch(&mut self, next: Option<((usize, usize), &Song, &str)>) {
        let key = next.map(|v| v.0);
        if self.warm == key {
            return;
        }
        self.cancel(Group::Prefetch);
        self.warm = key;
        let Some((_, song, quality)) = next else {
            return;
        };
        let req = json!({"song": song.request(), "quality": quality});
        self.submit(Group::Prefetch, move |task| {
            let _ = task.http.post("/api/playback/prefetch", &req);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, net::TcpListener, time::Duration};

    #[test]
    fn warm_once_cancel_and_leave_no_render_or_loading_work() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut online = Online::default();
        online.attach_mock_client(
            server.local_addr().unwrap().port(),
            Default::default(),
            "mock".into(),
        );
        let song = Song {
            source: "demo".into(),
            id: "next".into(),
            ..Default::default()
        };
        for _ in 0..4 {
            online.prefetch(Some(((0, 1), &song, "standard")));
        }
        let (mut connection, _) = server.accept().unwrap();
        connection
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut buffer = [0u8; 4096];
        let n = connection.read(&mut buffer).unwrap();
        assert!(buffer[..n].starts_with(b"POST /api/playback/prefetch "));
        assert!(!online.busy());
        online.prefetch(None);
        let mut rest = Vec::new();
        let _ = connection.read_to_end(&mut rest);
        server.set_nonblocking(true).unwrap();
        assert!(server.accept().is_err());
        assert!(!online.poll());
        assert!(!online.busy());
    }
}
