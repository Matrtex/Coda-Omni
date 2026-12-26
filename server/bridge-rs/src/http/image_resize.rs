// 跨平台封面缩略图 URL 规范化与安全按需缩放重写：兼容主流音乐 CDN 模板并严格保护签名 URL。

use url::Url;

pub const MIN_IMAGE_SIZE: u32 = 64;
pub const MAX_IMAGE_SIZE: u32 = 1200;

pub fn clamp_image_size(size: u32) -> u32 {
    size.clamp(MIN_IMAGE_SIZE, MAX_IMAGE_SIZE)
}

fn kugou_bucket(size: u32) -> u32 {
    if size <= 150 {
        150
    } else if size <= 240 {
        240
    } else {
        400
    }
}

fn qq_bucket(size: u32) -> u32 {
    if size <= 150 {
        150
    } else if size <= 300 {
        300
    } else if size <= 500 {
        500
    } else {
        800
    }
}

fn is_signed_param(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "sign"
            | "sig"
            | "signature"
            | "token"
            | "auth_key"
            | "auth"
            | "expires"
            | "expire"
            | "wssecret"
            | "wstime"
            | "hdntl"
            | "policy"
            | "key-pair-id"
            | "x-oss-signature"
            | "x-oss-security-token"
            | "q-signature"
            | "q-sign-time"
            | "x-amz-signature"
            | "x-amz-credential"
            | "x-cos-security-token"
            | "vkey"
    )
}

fn has_signed_query(parsed: &Url) -> bool {
    parsed.query_pairs().any(|(k, _)| is_signed_param(&k))
}

fn looks_like_kugou(url_lower: &str) -> bool {
    url_lower.contains(".kugou.com")
        || url_lower.contains(".kgimg.com")
        || url_lower.contains("/stdmusic/")
        || url_lower.contains("/softhead/")
}

fn rewrite_kugou_path(path: &str, host: &str, bucket: u32) -> Option<String> {
    let is_kugou_host = host.ends_with(".kugou.com") || host.ends_with(".kgimg.com");
    let markers: &[&str] = if is_kugou_host {
        &["/stdmusic/", "/softhead/", "/album/"]
    } else {
        &["/stdmusic/", "/softhead/"]
    };
    for marker in markers {
        if let Some(pos) = path.find(marker) {
            let start = pos + marker.len();
            let rest = &path[start..];
            if let Some(slash) = rest.find('/') {
                let seg = &rest[..slash];
                if !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()) {
                    let mut out = String::with_capacity(path.len());
                    out.push_str(&path[..start]);
                    out.push_str(&bucket.to_string());
                    out.push_str(&rest[slash..]);
                    return Some(out);
                }
            }
        }
    }
    None
}

fn rewrite_apple_path(path: &str, target: u32) -> Option<String> {
    let slash = path.rfind('/')?;
    let file = &path[slash + 1..];
    let dot = file.rfind('.')?;
    let ext = &file[dot + 1..];
    if !matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp") {
        return None;
    }
    let stem = &file[..dot];
    let x_pos = stem.find('x')?;
    let w_part = &stem[..x_pos];
    if w_part.is_empty() || !w_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let after_x = &stem[x_pos + 1..];
    let h_len = after_x.bytes().take_while(u8::is_ascii_digit).count();
    if h_len == 0 {
        return None;
    }
    let suffix = &after_x[h_len..];
    if suffix.len() > 6 || !suffix.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
        return None;
    }
    Some(format!(
        "{}/{}x{}{}.{}",
        &path[..slash],
        target,
        target,
        suffix,
        ext
    ))
}

fn rewrite_qq_path(path: &str, bucket: u32) -> Option<String> {
    for prefix in ["T002R", "T001R"] {
        if let Some(pos) = path.find(prefix) {
            let start = pos + prefix.len();
            let rest = &path[start..];
            let Some(m_pos) = rest.find("M000") else {
                continue;
            };
            let dims = &rest[..m_pos];
            let Some((w, h)) = dims.split_once('x') else {
                continue;
            };
            if !w.is_empty()
                && !h.is_empty()
                && w.bytes().all(|b| b.is_ascii_digit())
                && h.bytes().all(|b| b.is_ascii_digit())
            {
                let mut out = String::with_capacity(path.len());
                out.push_str(&path[..start]);
                out.push_str(&format!("{bucket}x{bucket}"));
                out.push_str(&rest[m_pos..]);
                return Some(out);
            }
        }
    }
    None
}

fn rewrite_bilibili_path(path: &str, target: u32) -> Option<String> {
    if !path.starts_with("/bfs/") {
        return None;
    }
    let base = path.split_once('@').map_or(path, |(left, _)| left);
    let dot = base.rfind('.')?;
    let ext = &base[dot + 1..];
    let ext_low = ext.to_ascii_lowercase();
    if !matches!(ext_low.as_str(), "jpg" | "jpeg" | "png" | "webp") {
        return None;
    }
    Some(format!("{base}@{target}w_{target}h_1c.{ext_low}"))
}

const HIGH_RES_MIN_SIDE: u32 = 800;

fn parse_netease_param_sides(val: &str) -> Option<(u32, u32)> {
    let low = val.trim().to_ascii_lowercase();
    let (w, h) = low.split_once('y')?;
    Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
}

fn upgrade_small_cdn_to_high_res(working: String) -> String {
    let Ok(mut parsed) = Url::parse(&working) else {
        return working;
    };
    if !matches!(parsed.scheme(), "http" | "https") || has_signed_query(&parsed) {
        return working;
    }
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return working;
    };

    // 1. 网易云图片 CDN：详情/原图模式剥离小尺寸 ?param=130y130 等参数以返回原始高清图（保留歌手宽幅比例）。
    if host == "music.126.net" || host.ends_with(".music.126.net") {
        let mut has_small_param = false;
        let kept: Vec<(String, String)> = parsed
            .query_pairs()
            .filter_map(|(k, v)| {
                if k.eq_ignore_ascii_case("param") {
                    let small = parse_netease_param_sides(&v)
                        .is_none_or(|(w, h)| w < HIGH_RES_MIN_SIDE || h < HIGH_RES_MIN_SIDE);
                    if small {
                        has_small_param = true;
                        return None;
                    }
                }
                Some((k.into_owned(), v.into_owned()))
            })
            .collect();
        if has_small_param {
            if kept.is_empty() {
                parsed.set_query(None);
            } else {
                let mut qp = parsed.query_pairs_mut();
                qp.clear();
                for (k, v) in kept {
                    qp.append_pair(&k, &v);
                }
            }
            return parsed.into();
        }
        return working;
    }

    // 2. 酷狗 CDN：小图档（< 400）自动升级到 400 高清档。
    if looks_like_kugou(&working.to_ascii_lowercase()) {
        if let Some(next_path) = rewrite_kugou_path(parsed.path(), &host, 400) {
            if next_path != parsed.path() {
                parsed.set_path(&next_path);
                return parsed.into();
            }
        }
    }

    // 3. Apple Music CDN：小于 800px 的缩略图（如 100x100bb）升级为 1000x1000。
    if host.ends_with(".mzstatic.com") {
        let path = parsed.path();
        if let Some(slash) = path.rfind('/') {
            let file = &path[slash + 1..];
            if let Some(dot) = file.rfind('.') {
                let stem = &file[..dot];
                if let Some((w_s, rest)) = stem.split_once('x') {
                    let h_len = rest.bytes().take_while(u8::is_ascii_digit).count();
                    if let (Ok(w), Ok(h)) = (w_s.parse::<u32>(), rest[..h_len].parse::<u32>()) {
                        if w < HIGH_RES_MIN_SIDE || h < HIGH_RES_MIN_SIDE {
                            if let Some(next_path) = rewrite_apple_path(path, 1000) {
                                parsed.set_path(&next_path);
                                return parsed.into();
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. QQ 音乐 CDN：小于 800px 的 T001R/T002R 升级为 800x800。
    if host.ends_with(".gtimg.cn") || host == "y.qq.com" {
        let path = parsed.path();
        for prefix in ["T002R", "T001R"] {
            if let Some(pos) = path.find(prefix) {
                let rest = &path[pos + prefix.len()..];
                if let Some(m_pos) = rest.find("M000") {
                    if let Some((w_s, h_s)) = rest[..m_pos].split_once('x') {
                        if let (Ok(w), Ok(h)) = (w_s.parse::<u32>(), h_s.parse::<u32>()) {
                            if w < HIGH_RES_MIN_SIDE || h < HIGH_RES_MIN_SIDE {
                                if let Some(next_path) = rewrite_qq_path(path, 800) {
                                    parsed.set_path(&next_path);
                                    return parsed.into();
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Bilibili BFS CDN：原图模式剥离 @... 缩放后缀返回高清原图。
    if host.ends_with(".hdslb.com") && parsed.query().is_none() && parsed.path().starts_with("/bfs/") {
        if let Some((base, _)) = parsed.path().split_once('@') {
            let clean = base.to_string();
            parsed.set_path(&clean);
            return parsed.into();
        }
    }

    working
}

/// 规范化图片地址，并在提供目标尺寸且安全的前提下按各平台 CDN 规则重写为合适缩略图；
/// 未指定尺寸（原图/详情 Hero）时自动将已知平台的小缩略图升级为高清地址。
pub fn rewrite_image_url_for_size(raw_url: &str, size: Option<u32>) -> String {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut working = if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_string()
    };

    let target_opt = size.map(clamp_image_size);
    let low = working.to_ascii_lowercase();
    if working.contains("{size}") {
        let rep = match target_opt {
            Some(t) if looks_like_kugou(&low) => kugou_bucket(t).to_string(),
            Some(t) => t.to_string(),
            None => "400".to_string(),
        };
        working = working.replace("{size}", &rep);
    }
    if working.contains("{w}") || working.contains("{h}") {
        let rep = target_opt.unwrap_or(600).to_string();
        working = working.replace("{w}", &rep).replace("{h}", &rep);
    }

    let Some(target) = target_opt else {
        return upgrade_small_cdn_to_high_res(working);
    };

    let Ok(mut parsed) = Url::parse(&working) else {
        return working;
    };
    if !matches!(parsed.scheme(), "http" | "https") || has_signed_query(&parsed) {
        return working;
    }
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return working;
    };

    // 1. 网易云图片 CDN：安全设置或替换 ?param={s}y{s}
    if host == "music.126.net" || host.ends_with(".music.126.net") {
        let kept: Vec<(String, String)> = parsed
            .query_pairs()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("param"))
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        {
            let mut qp = parsed.query_pairs_mut();
            qp.clear();
            for (k, v) in kept {
                qp.append_pair(&k, &v);
            }
            qp.append_pair("param", &format!("{target}y{target}"));
        }
        return parsed.into();
    }

    // 2. 酷狗 CDN：重写 /stdmusic/{n}/、/softhead/{n}/、/album/{n}/ 到安全尺寸档
    if let Some(next_path) = rewrite_kugou_path(parsed.path(), &host, kugou_bucket(target)) {
        parsed.set_path(&next_path);
        return parsed.into();
    }

    // 3. Apple Music CDN：重写末尾 /{w}x{h}bb.{ext}
    if host.ends_with(".mzstatic.com") {
        if let Some(next_path) = rewrite_apple_path(parsed.path(), target) {
            parsed.set_path(&next_path);
            return parsed.into();
        }
    }

    // 4. QQ 音乐静态专辑/歌手封面 CDN：重写 T002R{n}x{n}M000 / T001R{n}x{n}M000 到安全档位
    if host.ends_with(".gtimg.cn") || host == "y.qq.com" {
        if let Some(next_path) = rewrite_qq_path(parsed.path(), qq_bucket(target)) {
            parsed.set_path(&next_path);
            return parsed.into();
        }
    }

    // 5. Bilibili BFS CDN：无查询参数时附加或替换 @{w}w_{h}h_1c.{ext}
    if host.ends_with(".hdslb.com") && parsed.query().is_none() {
        if let Some(next_path) = rewrite_bilibili_path(parsed.path(), target) {
            parsed.set_path(&next_path);
            return parsed.into();
        }
    }

    working
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_netease_cdn_and_clamps_bounds() {
        let u = "https://p2.music.126.net/abc123/10995116.jpg";
        assert_eq!(
            rewrite_image_url_for_size(u, Some(160)),
            "https://p2.music.126.net/abc123/10995116.jpg?param=160y160"
        );
        assert_eq!(
            rewrite_image_url_for_size("https://p1.music.126.net/a.jpg?param=1400y1400", Some(240)),
            "https://p1.music.126.net/a.jpg?param=240y240"
        );
        assert_eq!(
            rewrite_image_url_for_size(u, Some(16)),
            "https://p2.music.126.net/abc123/10995116.jpg?param=64y64"
        );
        assert_eq!(
            rewrite_image_url_for_size(u, Some(4096)),
            "https://p2.music.126.net/abc123/10995116.jpg?param=1200y1200"
        );
        assert_eq!(rewrite_image_url_for_size(u, None), u);
    }

    #[test]
    fn rewrites_kugou_apple_qq_and_bilibili_cdns() {
        // 酷狗占位符与已有尺寸段
        assert_eq!(
            rewrite_image_url_for_size("http://imge.kugou.com/stdmusic/{size}/20240101/x.jpg", Some(160)),
            "http://imge.kugou.com/stdmusic/240/20240101/x.jpg"
        );
        assert_eq!(
            rewrite_image_url_for_size("http://imge.kugou.com/stdmusic/400/20240101/x.jpg", Some(120)),
            "http://imge.kugou.com/stdmusic/150/20240101/x.jpg"
        );
        assert_eq!(
            rewrite_image_url_for_size("http://singerimg.kugou.com/uploadpic/softhead/400/s.jpg", Some(480)),
            "http://singerimg.kugou.com/uploadpic/softhead/400/s.jpg"
        );

        // Apple Music 占位符与固定尺寸
        assert_eq!(
            rewrite_image_url_for_size("https://is1-ssl.mzstatic.com/image/thumb/a/{w}x{h}bb.jpg", Some(240)),
            "https://is1-ssl.mzstatic.com/image/thumb/a/240x240bb.jpg"
        );
        assert_eq!(
            rewrite_image_url_for_size("https://is1-ssl.mzstatic.com/image/thumb/a/1200x1200cc.webp", Some(160)),
            "https://is1-ssl.mzstatic.com/image/thumb/a/160x160cc.webp"
        );

        // QQ 音乐 T002R / T001R
        assert_eq!(
            rewrite_image_url_for_size(
                "https://y.gtimg.cn/music/photo_new/T002R800x800M000001abc.jpg",
                Some(160)
            ),
            "https://y.gtimg.cn/music/photo_new/T002R300x300M000001abc.jpg"
        );
        assert_eq!(
            rewrite_image_url_for_size(
                "//y.gtimg.cn/music/photo_new/T001R500x500M000002xyz.jpg",
                Some(120)
            ),
            "https://y.gtimg.cn/music/photo_new/T001R150x150M000002xyz.jpg"
        );

        // Bilibili BFS
        assert_eq!(
            rewrite_image_url_for_size("https://i0.hdslb.com/bfs/archive/abc.jpg", Some(200)),
            "https://i0.hdslb.com/bfs/archive/abc.jpg@200w_200h_1c.jpg"
        );
        assert_eq!(
            rewrite_image_url_for_size("https://i1.hdslb.com/bfs/face/u.png@600w_600h.png", Some(160)),
            "https://i1.hdslb.com/bfs/face/u.png@160w_160h_1c.png"
        );
    }

    #[test]
    fn preserves_unknown_cdns_and_signed_urls_untouched() {
        let unknown = "https://cdn.example.invalid/covers/album-1.jpg";
        assert_eq!(rewrite_image_url_for_size(unknown, Some(160)), unknown);

        let signed_netease = "https://p1.music.126.net/a.jpg?auth_key=deadbeef&expires=1999999999";
        assert_eq!(
            rewrite_image_url_for_size(signed_netease, Some(160)),
            signed_netease
        );

        let signed_oss = "https://y.gtimg.cn/music/photo_new/T002R800x800M000abc.jpg?sign=abcdef";
        assert_eq!(rewrite_image_url_for_size(signed_oss, Some(160)), signed_oss);

        let signed_bili = "https://i0.hdslb.com/bfs/archive/abc.jpg?token=xyz";
        assert_eq!(
            rewrite_image_url_for_size(signed_bili, Some(160)),
            signed_bili
        );
    }

    #[test]
    fn full_size_upgrades_small_artist_and_album_thumbnails_to_high_res() {
        // 网易云小参数剥离为原图，已有 >=800 大图参数保留。
        assert_eq!(
            rewrite_image_url_for_size("https://p2.music.126.net/abc/1099.jpg?param=130y130", None),
            "https://p2.music.126.net/abc/1099.jpg"
        );
        assert_eq!(
            rewrite_image_url_for_size("https://p1.music.126.net/abc/1099.jpg?param=160y160&foo=1", None),
            "https://p1.music.126.net/abc/1099.jpg?foo=1"
        );
        assert_eq!(
            rewrite_image_url_for_size("https://p1.music.126.net/abc/1099.jpg?param=1080y1080", None),
            "https://p1.music.126.net/abc/1099.jpg?param=1080y1080"
        );
        // 酷狗小头像 150 -> 400
        assert_eq!(
            rewrite_image_url_for_size("http://singerimg.kugou.com/uploadpic/softhead/150/s.jpg", None),
            "http://singerimg.kugou.com/uploadpic/softhead/400/s.jpg"
        );
        // Apple Music 100x100bb -> 1000x1000bb，已有 1200x1200 保留
        assert_eq!(
            rewrite_image_url_for_size("https://is1-ssl.mzstatic.com/image/thumb/a/100x100bb.jpg", None),
            "https://is1-ssl.mzstatic.com/image/thumb/a/1000x1000bb.jpg"
        );
        assert_eq!(
            rewrite_image_url_for_size("https://is1-ssl.mzstatic.com/image/thumb/a/1200x1200bb.jpg", None),
            "https://is1-ssl.mzstatic.com/image/thumb/a/1200x1200bb.jpg"
        );
        // QQ 音乐 T001R150x150M000 / T002R150x150M000 -> 800x800
        assert_eq!(
            rewrite_image_url_for_size("https://y.gtimg.cn/music/photo_new/T001R150x150M000002xyz.jpg", None),
            "https://y.gtimg.cn/music/photo_new/T001R800x800M000002xyz.jpg"
        );
        // Bilibili 剥离缩略图后缀
        assert_eq!(
            rewrite_image_url_for_size("https://i1.hdslb.com/bfs/face/u.png@160w_160h_1c.png", None),
            "https://i1.hdslb.com/bfs/face/u.png"
        );
        // 带签名参数的地址绝不改写
        let signed = "https://p2.music.126.net/abc/1099.jpg?param=130y130&auth_key=deadbeef";
        assert_eq!(rewrite_image_url_for_size(signed, None), signed);
    }
}
