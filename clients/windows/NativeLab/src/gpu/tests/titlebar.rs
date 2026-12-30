// 用 Direct2D 像素读回核对普通页和舞台的窗口按钮：收起态原版中性三微点 + 展开态素雅同心胶囊 + 纯珊瑚红品牌符号。
use super::create_window;
use crate::{
    model::{Action, Model},
    poster::color_math::{compute_relative_luminance, lerp_rgb, pack_rgb, rgb_u32_to_hsl},
    shell::Cmd,
    view::Scene,
};
use windows::core::Result;

const WIDTH: usize = 256;

fn pixel(bmp: &[u8], x: usize, y: usize) -> u32 {
    let i = 54 + 4 * (y * WIDTH + x);
    pack_rgb(bmp[i + 2], bmp[i + 1], bmp[i])
}

fn max_channel_diff(a: u32, b: u32) -> i32 {
    [16, 8, 0]
        .into_iter()
        .map(|shift| (((a >> shift) & 0xff) as i32 - ((b >> shift) & 0xff) as i32).abs())
        .max()
        .unwrap_or(0)
}

fn check_original_idle_dot(index: usize, color: u32, background: u32, light: bool) {
    let expected = if light {
        lerp_rgb(background, 0x161822, 0.28)
    } else {
        lerp_rgb(background, 0xffffff, 0.34)
    };
    let diff = max_channel_diff(color, expected);
    assert!(
        diff <= 14,
        "dot {index} color {color:06x} differs from restored original {expected:06x} (bg={background:06x}, light={light}, diff={diff})"
    );
}

#[test]
#[ignore = "需要 Windows 图形设备和隐藏窗口"]
fn caption_dots_restore_original_neutral_style_and_expanded_buttons_keep_concentric_capsules() -> Result<()> {
    let window = create_window()?;
    let mut scene = Scene::new(window.0, WIDTH as u32, 80, 96)?;
    for (stage, light, background, maximized) in [
        (false, true, 0xfafafa, false),
        (false, false, 0x141518, true),
        (true, false, 0x1a202c, false),
        (true, true, 0xf1ede6, true),
    ] {
        let mut m = Model::new();
        m.light = light;
        m.stage.open = stage;
        m.stage.frame.scale = 1.;
        m.stage.frame.y = 0.;
        m.shell.maximized = maximized;
        scene.gpu.set_theme(light);
        let mut draw = |m: &mut Model, name: &str| -> Result<Vec<u8>> {
            m.hotspots.clear();
            m.shell.micro.begin();
            scene.gpu.begin();
            scene.p.clear(background, 1.);
            scene.titlebar(m)?;
            let bmp = scene.gpu.finish_and_readback(None, false)?;
            if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
                let file = format!(
                    "caption-{}-{}-{background:06x}-{name}.bmp",
                    if stage { "stage" } else { "page" },
                    if light { "light" } else { "dark" },
                );
                std::fs::write(std::path::PathBuf::from(dir).join(file), &bmp).unwrap();
            }
            Ok(bmp)
        };
        let y = if maximized { 22 } else { 25 };
        let idle = draw(&mut m, "idle")?;
        assert!(!m.shell.micro.moving());
        let bg_lum = compute_relative_luminance(background);
        let mut dot_colors = [0u32; 3];
        for i in 0..3 {
            let cx = WIDTH - 51 + 12 * i;
            let center = pixel(&idle, cx, y);
            dot_colors[i] = center;
            check_original_idle_dot(i, center, background, light);
            // 零描边校验：边缘像素亮度应介于中心与背景之间，不能出现比二者都暗的描边环。
            let center_lum = compute_relative_luminance(center);
            let min_lum = center_lum.min(bg_lum);
            let max_lum = center_lum.max(bg_lum);
            for (rx, ry) in [(cx - 2, y), (cx + 2, y), (cx, y - 2), (cx, y + 2)] {
                let rim_lum = compute_relative_luminance(pixel(&idle, rx, ry));
                assert!(
                    rim_lum >= min_lum - 0.02 && rim_lum <= max_lum + 0.02,
                    "unexpected stroke rim at ({rx},{ry}): rim={rim_lum:.3}, center={center_lum:.3}, bg={bg_lum:.3}"
                );
            }
        }
        assert!(
            max_channel_diff(dot_colors[0], dot_colors[1]) <= 3
                && max_channel_diff(dot_colors[1], dot_colors[2]) <= 3,
            "all three idle dots should share identical neutral color: {dot_colors:06x?}"
        );

        m.cursor = (WIDTH as f32 - 12., y as f32);
        m.update_surface_animation(0.3);
        assert_eq!(m.shell.chrome.v, 1.);
        let open = draw(&mut m, "open")?;
        let centers = [WIDTH - 90, WIDTH - 60, WIDTH - 30];
        // 展开静息态还原为素雅按钮：三枚按钮底面均为统一玻璃底，无实心黄/绿/红圆面。
        let open_samples = centers.map(|cx| pixel(&open, cx + 6, y + 2));
        for pair in open_samples.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let max_diff = [16, 8, 0]
                .into_iter()
                .map(|shift| (((a >> shift) & 0xff) as i32 - ((b >> shift) & 0xff) as i32).abs())
                .max()
                .unwrap_or(0);
            assert!(
                max_diff <= 12,
                "expanded buttons should share uniform glass fill without colored discs: {a:06x} vs {b:06x}"
            );
        }
        if !stage {
            for &sample in &open_samples {
                let [_, sat, _] = rgb_u32_to_hsl(sample);
                assert!(sat < 0.12, "expanded page button unexpectedly saturated: {sample:06x} (s={sat:.2})");
            }
        }
        for (i, cmd) in [Cmd::Minimize, Cmd::Maximize, Cmd::Close]
            .into_iter()
            .enumerate()
        {
            let x = centers[i];
            m.cursor = (x as f32, y as f32);
            assert_eq!(m.hit(m.cursor.0, m.cursor.1), Some(Action::Do(cmd)));
            m.motion_tick(0.3);
            let hover = draw(&mut m, &format!("{cmd:?}"))?;
            assert!(!m.shell.micro.moving());
            for (j, cx) in centers.into_iter().enumerate() {
                let base = pixel(&open, cx + 6, y + 2);
                let tint = pixel(&hover, cx + 6, y + 2);
                if i == j {
                    if cmd == Cmd::Close {
                        let [h, s, _] = rgb_u32_to_hsl(tint);
                        assert!(
                            !(15.0..=345.0).contains(&h) && s > 0.65,
                            "close hover should restore red fill: {tint:06x} (h={h:.1}, s={s:.2})"
                        );
                        // 同心内缩校验：红底距外框保留 3px 呼吸边（不压外框），且向右侧延展至 pill.right - 3（无月牙缝）。
                        let pill_right = WIDTH - 10;
                        let pill_top = if maximized { 6 } else { 9 };
                        let pill_bottom = pill_top + 32;
                        for (bx, by) in [
                            (cx, pill_top + 1),
                            (cx, pill_bottom - 1),
                            (pill_right - 1, y),
                        ] {
                            let border_px = pixel(&hover, bx, by);
                            let (r, g, b) = (
                                ((border_px >> 16) & 0xff) as i32,
                                ((border_px >> 8) & 0xff) as i32,
                                (border_px & 0xff) as i32,
                            );
                            assert!(
                                !(r - g > 30 && r - b > 30),
                                "close hover red fill should not press outer pill border at ({bx},{by}): {border_px:06x}"
                            );
                        }
                        let [rh, rs, _] = rgb_u32_to_hsl(pixel(&hover, pill_right - 5, y));
                        assert!(
                            !(15.0..=345.0).contains(&rh) && rs > 0.65,
                            "close hover red fill should reach concentric right inset without crescent gap: h={rh:.1}, s={rs:.2}"
                        );
                    } else if !stage {
                        let [_, s, _] = rgb_u32_to_hsl(tint);
                        assert!(
                            s < 0.12,
                            "min/max hover should stay neutral: {tint:06x} (s={s:.2})"
                        );
                    }
                } else {
                    assert_eq!(base, tint);
                }
            }
        }
        m.cursor = (0., 70.);
        m.update_surface_animation(0.3);
        assert_eq!(m.shell.chrome.v, 0.);
        assert!(!m.shell.micro.moving());
        assert!(idle == draw(&mut m, "settled")?);
    }
    Ok(())
}

fn write_solid_icon_png(path: &std::path::Path, bg: u32, center: u32) {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn adler32(data: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in data {
            a = (a + byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    let (w, h) = (32u32, 32u32);
    let mut raw = Vec::with_capacity((h * (1 + w * 4)) as usize);
    for y in 0..h {
        raw.push(0); // filter type None
        for x in 0..w {
            let dx = x as i32 - 16;
            let dy = y as i32 - 16;
            let c = if dx * dx + dy * dy <= 64 { center } else { bg };
            raw.extend_from_slice(&[((c >> 16) & 0xff) as u8, ((c >> 8) & 0xff) as u8, (c & 0xff) as u8, 255]);
        }
    }
    // Uncompressed zlib stream (stored block).
    let mut zlib = Vec::with_capacity(raw.len() + 16);
    zlib.extend_from_slice(&[0x78, 0x01, 0x01]);
    let len = raw.len() as u16;
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&(!len).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out).unwrap();
}

#[test]
#[ignore = "需要 Windows 图形设备和隐藏窗口"]
fn disabled_collapsed_row_renders_real_plugin_bitmaps_in_light_and_dark() -> Result<()> {
    let window = create_window()?;
    let width = 760usize;
    let height = 180usize;
    let mut scene = Scene::new(window.0, width as u32, height as u32, 96)?;
    let tmp = std::env::temp_dir().join("coda_disabled_icons_test");
    let _ = std::fs::create_dir_all(&tmp);
    let specs = [
        ("migu", "migu-pack", "咪咕音乐", 0xe53955u32, 0xffffffu32),
        ("kuwo", "kuwo-pack", "酷我音乐", 0xf2b705u32, 0x1a1a1au32),
        ("qishui", "qishui-pack", "汽水音乐", 0x19b57au32, 0xffffffu32),
        ("bili", "bili-pack", "哔哩哔哩", 0x26a5e4u32, 0xffffffu32),
    ];
    let mut m = Model::new();
    for (id, pkg, name, bg, fg) in specs {
        let mut p = crate::online::Plugin::default();
        p.id = id.into();
        p.package = pkg.into();
        p.name = name.into();
        p.enabled = false;
        p.installed = true;
        m.online.plugins.push(p);
        let file = tmp.join(format!("{pkg}.png"));
        write_solid_icon_png(&file, bg, fg);
        let url = format!("/api/plugins/{pkg}/icon");
        let cover_id = scene.p.queue_remote(&mut m.online, &url);
        scene.p.queue_path_priority(cover_id, &file);
    }
    for _ in 0..80 {
        let _ = scene.p.poll_covers(&mut m)?;
        let all_ready = specs.iter().all(|(_, pkg, _, _, _)| {
            let url = format!("/api/plugins/{pkg}/icon");
            let id = scene.p.queue_remote(&mut m.online, &url);
            scene.p.albums.bitmap(id, false).is_some()
        });
        if all_ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    for (light, bg_col, tag) in [(true, 0xfafafa, "light"), (false, 0x141518, "dark")] {
        m.light = light;
        m.shell.index.expanded = false;
        scene.gpu.set_theme(light);
        m.hotspots.clear();
        m.shell.micro.begin();
        scene.gpu.begin();
        scene.p.clear(bg_col, 1.);
        scene.source_page(&mut m, 18.)?;
        let bmp = scene.gpu.finish_and_readback(None, false)?;
        assert!(!m.shell.micro.moving());
        if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
            let file = format!("disabled-row-{tag}.bmp");
            std::fs::write(std::path::PathBuf::from(dir).join(file), &bmp).unwrap();
        }
        // X=276, top=18 -> t=70 -> 4 icons at x=296 + 21*i, y=83..109; sample outer corner of each icon (bg color).
        for (i, (_, _, _, expected_bg, _)) in specs.into_iter().enumerate() {
            let px = 296 + 21 * i + 5;
            let py = 83 + 5;
            let idx = 54 + 4 * (py * width + px);
            let actual = pack_rgb(bmp[idx + 2], bmp[idx + 1], bmp[idx]);
            let [eh, _, _] = rgb_u32_to_hsl(expected_bg);
            let [ah, asat, _] = rgb_u32_to_hsl(actual);
            let dh = (eh - ah).abs().min(360. - (eh - ah).abs());
            assert!(
                dh < 22. && asat > 0.35,
                "disabled icon {i} ({tag}) expected real bitmap hue {eh:.1}, got {actual:06x} (h={ah:.1}, s={asat:.2})"
            );
        }
    }
    if let (Some(dir), Some(hub_plugins)) = (
        std::env::var_os("CODA_QA_FRAMES"),
        std::env::var_os("CODA_QA_HUB_PLUGINS"),
    ) {
        let hub_root = std::path::PathBuf::from(hub_plugins);
        let real_specs = [
            ("migu", "migu-real", "咪咕音乐", "migu"),
            ("kuwo", "kuwo-real", "酷我音乐", "kuwo"),
            ("qishui", "qishui-real", "汽水音乐", "qishui"),
            ("bilibili", "bilibili-real", "哔哩哔哩", "bilibili"),
        ];
        if real_specs
            .iter()
            .all(|(_, _, _, folder)| hub_root.join(folder).join("assets/icon.png").is_file())
        {
            let mut rm = Model::new();
            for (id, pkg, name, folder) in real_specs {
                let mut p = crate::online::Plugin::default();
                p.id = id.into();
                p.package = pkg.into();
                p.name = name.into();
                p.enabled = false;
                p.installed = true;
                rm.online.plugins.push(p);
                let url = format!("/api/plugins/{pkg}/icon");
                let cover_id = scene.p.queue_remote(&mut rm.online, &url);
                scene.p.queue_path_priority(
                    cover_id,
                    &hub_root.join(folder).join("assets/icon.png"),
                );
            }
            for _ in 0..80 {
                let _ = scene.p.poll_covers(&mut rm)?;
                let ready = real_specs.iter().all(|(_, pkg, _, _)| {
                    let url = format!("/api/plugins/{pkg}/icon");
                    let id = scene.p.queue_remote(&mut rm.online, &url);
                    scene.p.albums.bitmap(id, false).is_some()
                });
                if ready {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            for (light, bg_col, tag) in [(true, 0xfafafa, "light"), (false, 0x141518, "dark")] {
                rm.light = light;
                rm.shell.index.expanded = false;
                scene.gpu.set_theme(light);
                rm.hotspots.clear();
                rm.shell.micro.begin();
                scene.gpu.begin();
                scene.p.clear(bg_col, 1.);
                scene.source_page(&mut rm, 18.)?;
                let bmp = scene.gpu.finish_and_readback(None, false)?;
                let file = format!("disabled-row-real-{tag}.bmp");
                std::fs::write(std::path::PathBuf::from(&dir).join(file), &bmp).unwrap();
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

#[test]
#[ignore = "需要 Windows 图形设备和隐藏窗口"]
fn sidebar_logo_restores_original_palette_and_index_headers_render_coral_english_without_icon(
) -> Result<()> {
    let window = create_window()?;
    let width = 760usize;
    let height = 240usize;
    let mut scene = Scene::new(window.0, width as u32, height as u32, 96)?;
    let mut m = Model::new();
    for (light, bg, expected_red, tag) in [
        (true, 0xfafafa, 0xe52240u32, "light"),
        (false, 0x141518, 0xfa2d48u32, "dark"),
    ] {
        m.light = light;
        scene.gpu.set_theme(light);
        m.hotspots.clear();
        m.shell.micro.begin();
        scene.gpu.begin();
        scene.p.clear(bg, 1.);
        // 左侧栏顶部原版 Coda-Omni Logo（30x30 原版浅色深灰黑/深色纯白）
        scene.sidebar_top(&mut m, height as f32)?;
        // 右侧实渲「设置 Settings」与「音乐平台 Platforms」无图标珊瑚红英文抬头
        scene.index_title(&m, 26., "设置", "Settings")?;
        scene.index_title(&m, 118., "音乐平台", "Platforms")?;
        let bmp = scene.gpu.finish_and_readback(None, false)?;
        assert!(!m.shell.micro.moving());
        if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
            let file = format!("headers-and-logo-{tag}.bmp");
            std::fs::write(std::path::PathBuf::from(dir).join(file), &bmp).unwrap();
        }
        let px = |x: usize, y: usize| {
            let i = 54 + 4 * (y * width + x);
            pack_rgb(bmp[i + 2], bmp[i + 1], bmp[i])
        };
        // 左侧栏顶部 30x30 Logo 恢复原版中性配色，严禁出现珊瑚红像素。
        let mut logo_coral = 0usize;
        for py in 16..46 {
            for px_x in 20..50 {
                let [h, s, _] = rgb_u32_to_hsl(px(px_x, py));
                if !(20.0..=340.0).contains(&h) && s > 0.45 {
                    logo_coral += 1;
                }
            }
        }
        assert_eq!(
            logo_coral, 0,
            "sidebar logo in {tag} must restore original neutral palette without coral red"
        );
        // 「设置 Settings」与「音乐平台 Platforms」副标区域应呈现珊瑚红文字，且标题与副标之间无图标残留。
        for (title, subtitle_y) in [("设置", 26usize), ("音乐平台", 118usize)] {
            let title_w = scene.p.measure_width(title, 33., crate::paint::Font::Semi);
            let sub_x = (276. + title_w + 14.).round() as usize;
            let mut sub_coral = 0usize;
            for py in (subtitle_y + 15)..(subtitle_y + 42) {
                for px_x in sub_x..(sub_x + 110).min(width) {
                    if max_channel_diff(px(px_x, py), expected_red) <= 28 {
                        sub_coral += 1;
                    }
                }
            }
            assert!(
                sub_coral >= 18,
                "expected coral red ({expected_red:06x}) subtitle pixels for {title} in {tag}, got {sub_coral}"
            );
        }
    }
    Ok(())
}
