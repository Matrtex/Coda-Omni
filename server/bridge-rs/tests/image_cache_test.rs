// 本地图片源验证并发合并、缓存隔离和音频及超大图片的流式透传。

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use bytes::Bytes;
use coda_bridge::http::proxy::{stream_proxy, ProxyTicketStore};
use futures_util::stream;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

struct Images {
    client: reqwest::Client,
    tickets: ProxyTicketStore,
    hits: Arc<AtomicUsize>,
    url: String,
}

impl Images {
    async fn setup() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        let app = Router::new().route(
            "/{path}",
            get(move |uri: Uri, headers: HeaderMap| {
                let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
                async move {
                    let mut res = match uri.path() {
                        "/large" => {
                            let chunks = stream::iter((0..3).map(|i| Ok::<_, std::io::Error>(vec![i; 1024 * 1024])));
                            Response::new(Body::from_stream(chunks))
                        }
                        "/error" if n == 1 => (StatusCode::BAD_GATEWAY, "upstream failure").into_response(),
                        "/range" if headers.contains_key(header::RANGE) => {
                            (StatusCode::PARTIAL_CONTENT, "abc").into_response()
                        }
                        _ => n.to_string().into_response(),
                    };
                    let cache_control = match uri.path() {
                        "/private" => "private, max-age=300",
                        "/uncached" => "no-store",
                        "/stale" => "max-age=0",
                        _ => "public, max-age=300",
                    };
                    res.headers_mut()
                        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache_control));
                    res.headers_mut()
                        .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
                    if uri.path() == "/cookies" {
                        res.headers_mut()
                            .insert(header::SET_COOKIE, HeaderValue::from_static("test=true"));
                    }
                    res
                }
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve("images.test", addr)
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        Self {
            client,
            hits,
            tickets: Default::default(),
            url: format!("http://images.test:{}", addr.port()),
        }
    }

    async fn read(&self, path: &str, referer: Option<&str>) -> Bytes {
        let url = format!("{}/{path}", self.url);
        let res = stream_proxy(
            &self.client,
            &self.tickets,
            &HeaderMap::new(),
            Some(&url),
            referer,
            None,
            true,
        )
        .await;
        to_bytes(res.into_body(), 4 * 1024 * 1024).await.unwrap()
    }

    fn count(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }
}

#[tokio::test]
async fn one_fetch_per_referer_under_concurrency() {
    let images = Images::setup().await;
    let tasks = (0..16).map(|_| images.read("shared", None));
    for result in futures_util::future::join_all(tasks).await {
        assert_eq!(result, "1");
    }
    assert_eq!(images.count(), 1);
    assert_eq!(images.read("shared", Some("https://images.test/a")).await, "2");
    assert_eq!(images.read("shared", Some("https://images.test/b")).await, "3");
    assert_eq!(images.read("shared", Some("https://images.test/a")).await, "2");
    assert_eq!(images.count(), 3);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(301)).await;
    tokio::time::resume();
    assert_eq!(images.read("shared", None).await, "4");
}

#[tokio::test]
async fn private_errors_and_large_images_are_not_reused() {
    let images = Images::setup().await;
    assert_eq!(images.read("error", None).await, "upstream failure");
    assert_eq!(images.read("error", None).await, "2");
    for path in ["private", "uncached", "stale", "cookies"] {
        let first = images.read(path, None).await;
        assert_ne!(first, images.read(path, None).await);
    }
    let before = images.count();
    for _ in 0..2 {
        let bytes = images.read("large", None).await;
        assert_eq!(bytes.len(), 3 * 1024 * 1024);
        for (i, chunk) in bytes.chunks(1024 * 1024).enumerate() {
            assert!(chunk.iter().all(|b| *b == i as u8));
        }
    }
    assert_eq!(images.count(), before + 2);
}

#[tokio::test]
async fn range_audio_and_tickets_never_use_or_pollute_the_image_cache() {
    let images = Images::setup().await;
    assert_eq!(images.read("range", None).await, "1");
    let url = format!("{}/range", images.url);
    let ticket = images.tickets.issue(url.clone(), HashMap::new());
    let mut range = HeaderMap::new();
    range.insert(header::RANGE, HeaderValue::from_static("bytes=0-2"));
    let empty = HeaderMap::new();
    for (headers, ticket, image) in [
        (&range, None, true),
        (&empty, Some(ticket.as_str()), true),
        (&empty, None, false),
    ] {
        let response = stream_proxy(
            &images.client,
            &images.tickets,
            headers,
            Some(&url),
            None,
            ticket,
            image,
        )
        .await;
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        if headers.contains_key(header::RANGE) {
            assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        }
    }
    assert_eq!(images.read("range", None).await, "1");
    assert_eq!(images.count(), 4);
}
