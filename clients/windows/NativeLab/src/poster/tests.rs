// 智能海报艺术字与封面情绪引擎单测：覆盖 30 套模板、7 类情绪、FNV-1a 确定性、克制点缀联动、9 套 OFL 内嵌字面与真实 Direct2D 样张渲染。
use super::{
    build_detail_tone_palette, build_tone_palette_from_analysis,
    catalog::{
        wordmark_spec, AccentLinkagePolicy, ArtisticWordmarkId, WordmarkLayout,
        ARTISTIC_WORDMARK_CATALOG,
    },
    fonts::PosterFontBank,
    mood::{
        analyze_cover_pixels, analyze_title_text, compute_contrast_ratio, fnv1a64, CoverGrid,
        CoverVisualMood, DetailEntityKind, TitleScript,
    },
    render::{draw_wordmark, RenderCtx, WordmarkRenderPalette},
    resolver::should_trigger_accent_linkage,
    resolve_artistic_wordmark, ResolvedWordmarkPlan,
};
use std::collections::HashSet;
use windows::Win32::{
    Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        Imaging::*,
    },
    System::Com::*,
};
use windows_numerics::Vector2;

fn solid_grid(rgb: [u8; 3]) -> Vec<[u8; 3]> {
    vec![rgb; 24 * 24]
}

fn split_grid(a: [u8; 3], b: [u8; 3]) -> Vec<[u8; 3]> {
    let mut out = Vec::with_capacity(24 * 24);
    for y in 0..24 {
        for x in 0..24 {
            out.push(if (x + y) % 2 == 0 { a } else { b });
        }
    }
    out
}

#[test]
fn catalog_has_30_unique_templates_covering_all_7_moods() {
    assert_eq!(ARTISTIC_WORDMARK_CATALOG.len(), 30);
    let ids: HashSet<_> = ARTISTIC_WORDMARK_CATALOG.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 30);

    let mut covered = 0u8;
    for spec in &ARTISTIC_WORDMARK_CATALOG {
        assert!(!spec.display_name.is_empty());
        assert_eq!(wordmark_spec(spec.id).id, spec.id);
        covered |= spec.preferred_moods;
    }
    for mood in CoverVisualMood::ALL {
        assert_ne!(covered & mood.bit(), 0, "情绪 {mood:?} 必须至少有模板覆盖");
    }
}

#[test]
fn cover_mood_engine_classifies_all_seven_visual_moods_accurately() {
    let mono_hi = analyze_cover_pixels(&split_grid([12, 12, 12], [238, 238, 238]), 24, 24, "nirvana", false);
    assert_eq!(mono_hi.mood, CoverVisualMood::MonochromeHighContrast);

    let mono_soft = analyze_cover_pixels(&solid_grid([128, 128, 130]), 24, 24, "soft", true);
    assert_eq!(mono_soft.mood, CoverVisualMood::MonochromeSoft);

    let warm = analyze_cover_pixels(&solid_grid([176, 114, 72]), 24, 24, "greenday", false);
    assert_eq!(warm.mood, CoverVisualMood::WarmRetro);

    let neon = analyze_cover_pixels(&split_grid([14, 8, 30], [0, 240, 255]), 24, 24, "cyber", false);
    assert_eq!(neon.mood, CoverVisualMood::NeonCyber);

    let cool = analyze_cover_pixels(&solid_grid([64, 128, 168]), 24, 24, "serene", false);
    assert_eq!(cool.mood, CoverVisualMood::CoolSerene);

    let dark = analyze_cover_pixels(&solid_grid([18, 22, 34]), 24, 24, "dark", false);
    assert_eq!(dark.mood, CoverVisualMood::DarkDramatic);

    let pop = analyze_cover_pixels(&split_grid([245, 76, 138], [66, 224, 148]), 24, 24, "pop", true);
    assert_eq!(pop.mood, CoverVisualMood::VibrantPop);
}

#[test]
fn fnv1a_resolver_is_deterministic_and_diverse_across_entities() {
    assert_eq!(fnv1a64("ARTIST:nirvana"), fnv1a64("ARTIST:nirvana"));
    let analysis = analyze_cover_pixels(&split_grid([16, 16, 16], [240, 240, 240]), 24, 24, "seed", false);

    let p1 = resolve_artistic_wordmark("Nirvana", "a1", DetailEntityKind::Artist, &analysis, "")
        .unwrap();
    let p2 = resolve_artistic_wordmark("Nirvana", "a1", DetailEntityKind::Artist, &analysis, "")
        .unwrap();
    assert_eq!(p1.template.id, p2.template.id);
    assert_eq!(p1.seed_hash, p2.seed_hash);

    let names = [
        ("Nirvana", "k1"),
        ("Korn", "k2"),
        ("AC/DC", "k3"),
        ("David Bowie", "k4"),
        ("Green Day", "k5"),
        ("Red Hot Chili Peppers", "k6"),
        ("林俊杰", "k7"),
        ("周杰伦", "k8"),
        ("夜半星河", "k9"),
        ("东京夜航", "k10"),
    ];
    let mut chosen = HashSet::new();
    for (name, id) in names {
        let tone = build_detail_tone_palette(None, id, name, DetailEntityKind::Artist, false, "");
        chosen.insert(tone.plan.unwrap().template.id);
    }
    assert!(chosen.len() >= 5, "不同对象应具备千人千面多样性，当前仅命中 {} 种", chosen.len());
}

#[test]
fn restrained_accent_linkage_and_wcag_contrast_guarantees() {
    // 非点缀策略（AC/DC、Bowie、Green Day、Korn、RHCP）在任何情绪下均保持克制中性。
    for id in [
        ArtisticWordmarkId::AcDcWarmBevel3d,
        ArtisticWordmarkId::BowieGeometricStack,
        ArtisticWordmarkId::GreenDayGrungePoster,
        ArtisticWordmarkId::KornScratchDark,
        ArtisticWordmarkId::RhcpCircularEmblem,
    ] {
        let spec = wordmark_spec(id);
        assert_eq!(spec.linkage, AccentLinkagePolicy::RestrainedNeutral);
        for mood in CoverVisualMood::ALL {
            assert!(!should_trigger_accent_linkage(spec.linkage, mood));
        }
    }

    // Nirvana 仅在黑白情绪下联动点缀色，彩色封面不乱联动。
    let nirvana = wordmark_spec(ArtisticWordmarkId::NirvanaTallSerif);
    assert!(should_trigger_accent_linkage(nirvana.linkage, CoverVisualMood::MonochromeHighContrast));
    assert!(!should_trigger_accent_linkage(nirvana.linkage, CoverVisualMood::WarmRetro));
    assert!(!should_trigger_accent_linkage(nirvana.linkage, CoverVisualMood::VibrantPop));

    // 自动反色保障：亮粉/亮米底色自动切换深色墨字，深黑底色保持高反差白字；点缀色对比度 >= 3.4。
    let bright_analysis = analyze_cover_pixels(&solid_grid([244, 226, 198]), 24, 24, "bright", true);
    let bright_tone = build_tone_palette_from_analysis(
        &bright_analysis,
        "al-1",
        "Sunlight",
        DetailEntityKind::Album,
        true,
        "",
    );
    assert!(bright_tone.is_bright_backdrop);
    assert_eq!(bright_tone.ink_primary, 0x141518);
    assert!(compute_contrast_ratio(bright_tone.accent_color, bright_tone.canvas_top) >= 3.2);

    let dark_analysis = analyze_cover_pixels(&solid_grid([14, 15, 20]), 24, 24, "dark", false);
    let dark_tone = build_tone_palette_from_analysis(
        &dark_analysis,
        "al-2",
        "Midnight",
        DetailEntityKind::Album,
        false,
        "",
    );
    assert!(!dark_tone.is_bright_backdrop);
    assert_eq!(dark_tone.ink_primary, 0xFFFFFF);
    assert!(compute_contrast_ratio(dark_tone.accent_color, dark_tone.canvas_top) >= 3.4);
}

#[test]
fn title_profile_and_artistic_enable_cover_cjk_latin_and_short_artist_names() {
    let enabled = |name| {
        build_detail_tone_palette(None, "a", name, DetailEntityKind::Artist, false, "")
            .plan
            .is_some()
    };
    let cjk = analyze_title_text("林俊杰");
    assert_eq!(cjk.script, TitleScript::Cjk);
    assert!(cjk.vertical_cjk_friendly);
    assert!(enabled("林俊杰"));
    assert!(enabled("V"));
    assert!(enabled("Red Hot Chili Peppers"));

    let rhcp = analyze_title_text("Red Hot Chili Peppers");
    assert_eq!(rhcp.script, TitleScript::Latin);
    assert!(rhcp.badge_friendly);
    assert!(rhcp.dual_line_friendly);

    let acdc = analyze_title_text("AC/DC");
    assert!(acdc.has_slash_or_symbol);

    let long_title =
        "This Is An Exceptionally Long Classical Symphony Album Title Exceeding Limits";
    assert!(!enabled(long_title));
    for name in [
        "",
        "歌手",
        "Unknown Artist",
        "林A",
        "A周杰伦",
        "歌手（现场版）",
        "Live (Deluxe)",
        "星空下的很长组合名",
        "Title feat. Name",
        "DJ🎧",
        "東京カフェ",
        "한글",
        "A\nB",
        "1234",
    ] {
        assert!(!enabled(name), "{name}");
    }

    // 验证 CoverGrid 从原始 BGRA 像素提取 24×24 且哈希稳定。
    let px = crate::covers::Pixels {
        width: 48,
        height: 48,
        bgra: vec![40, 120, 210, 255].repeat(48 * 48),
    };
    let g1 = CoverGrid::from_pixels(&px).unwrap();
    let g2 = CoverGrid::from_pixels(&px).unwrap();
    assert_eq!(g1.hash, g2.hash);
    assert_eq!(g1.rgb[0], [210, 120, 40]);
}

#[test]
fn only_artists_get_wordmarks_and_strong_styles_need_both_genre_and_artwork() {
    use DetailEntityKind::*;
    let mut art = analyze_cover_pixels(&solid_grid([44, 18, 150]), 24, 24, "seed", false);
    art.mood = CoverVisualMood::NeonCyber;
    for kind in [Album, Playlist] {
        for title in ["V", "电子乐", "Code (Live Edition)", "Electronic"] {
            let tone = build_tone_palette_from_analysis(&art, "id", title, kind, true, "techno");
            assert!(tone.plan.is_none() && !tone.accent_linked);
            assert_eq!(tone.side_orb_icon_tint, tone.ink_primary);
        }
    }
    for i in 0..64 {
        let key = i.to_string();
        let resolve = |name, bio, cover: &super::CoverMoodAnalysis| {
            resolve_artistic_wordmark(name, &key, Artist, cover, bio).unwrap()
        };
        let plain = resolve("Echo", "acoustic folk", &art);
        assert_eq!(plain.template.deform, super::catalog::GlyphDeform::None);
        let neon = resolve("星河", "电子音乐制作人", &art);
        assert_eq!(neon.template.id, ArtisticWordmarkId::CjkNeonTokyoPop);
        let folk = resolve("星河", "民谣", &art);
        assert!(folk.template.cjk_focused && !folk.template.latin_focused);
        assert_ne!(folk.template.id, neon.template.id);
        let mut dark = art;
        dark.mood = CoverVisualMood::DarkDramatic;
        assert_eq!(
            resolve("Echo", "techno", &dark).template.deform,
            super::catalog::GlyphDeform::None
        );
        assert!(matches!(
            resolve("Echo", "metal band", &dark).template.id,
            ArtisticWordmarkId::KornScratchDark
                | ArtisticWordmarkId::ObsidianCarvedEmboss
                | ArtisticWordmarkId::InkBrushSlash
                | ArtisticWordmarkId::MinimalMonolithCaps
        ));
        dark.from_artwork = false;
        let missing = resolve("Echo", "metal band", &dark);
        assert_eq!(missing.template.deform, super::catalog::GlyphDeform::None);
        assert!(!missing.accent_linked);
    }
}

#[test]
fn embedded_ofl_fonts_load_in_memory_and_extract_sculpted_glyph_outlines() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let bank = PosterFontBank::new(&factory).unwrap();
            assert_eq!(bank.embedded_count(), 9, "9 套内置 SIL OFL 1.1 展示字体应全部从内存载入");

            for spec in &ARTISTIC_WORDMARK_CATALOG {
                let sample = if spec.cjk_focused { "林俊杰" } else { "Korn" };
                let sculpted = super::geometry::build_sculpted_line(
                    &bank,
                    sample,
                    200.0,
                    60.0,
                    spec,
                    42.0,
                    fnv1a64(sample),
                );
                assert!(
                    !sculpted.contours.is_empty(),
                    "模板 {:?} 未能提取字形矢量轮廓",
                    spec.id
                );
            }
        }
        CoUninitialize();
    }
}

/// 渲染 16 套 Windows Direct2D 艺术字实机对比样张（导出 PNG 至 CODA_POSTER_GALLERY 路径供视觉审查）。
#[test]
#[ignore = "渲染 Direct2D 离屏 16 风格对比样张用于肉眼美学验收"]
fn render_windows_poster_gallery_sheet() {
    let out_path = std::env::var("CODA_POSTER_GALLERY")
        .unwrap_or_else(|_| "win_poster_gallery.png".to_owned());

    let cases: [(&str, ArtisticWordmarkId, u32, u32, bool); 16] = [
        ("NIRVANA", ArtisticWordmarkId::NirvanaTallSerif, 0x5E626A, 0xF4C14B, true),
        ("Korn", ArtisticWordmarkId::KornScratchDark, 0x0B0C10, 0xFFFFFF, false),
        ("AC/DC", ArtisticWordmarkId::AcDcWarmBevel3d, 0x5B6068, 0xFF8C24, false),
        ("DAVID BOWIE", ArtisticWordmarkId::BowieGeometricStack, 0x6F6560, 0xFFFFFF, false),
        ("GREEN DAY", ArtisticWordmarkId::GreenDayGrungePoster, 0x6A4E31, 0xFFFFFF, false),
        ("Red Hot Chili Peppers", ArtisticWordmarkId::RhcpCircularEmblem, 0x0A0A0D, 0xFFFFFF, false),
        ("NEON PULSE 2099", ArtisticWordmarkId::CyberGlitchSplit, 0x120B24, 0x00F0FF, true),
        ("CYBER DRIVE", ArtisticWordmarkId::CyberNeonTube, 0x160B22, 0xFF3FA4, true),
        ("TERMINAL 09", ArtisticWordmarkId::CyberHudTerminal, 0x0B1F1B, 0x45F78A, true),
        ("OUTRUN 1984", ArtisticWordmarkId::SynthwaveChrome, 0x1A0C30, 0xFF4EC2, false),
        ("Midnight Film", ArtisticWordmarkId::VintageFilm35mm, 0x463628, 0xFFE8B0, false),
        ("林俊杰", ArtisticWordmarkId::CjkVerticalSeal, 0x14333C, 0xD1362A, false),
        ("夜半星河", ArtisticWordmarkId::CjkStaggeredPoetic, 0x1B2638, 0xF3CB67, false),
        ("东京夜航", ArtisticWordmarkId::CjkNeonTokyoPop, 0x0D152B, 0x39E6FF, true),
        ("银翼杀手", ArtisticWordmarkId::CjkRetroWoodblock, 0x26211D, 0xE6C68C, false),
        ("LUNA ARCHIVE", ArtisticWordmarkId::VinylArcCrest, 0x2B221D, 0xF2D49B, false),
    ];

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        {
            let dw_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
        let fonts = PosterFontBank::new(&dw_factory).unwrap();
        let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();

        let (cols, rows, cw, ch, gap, pad) = (4u32, 4u32, 420u32, 210u32, 16u32, 20u32);
        let total_w = pad * 2 + cols * cw + (cols - 1) * gap;
        let total_h = pad * 2 + rows * ch + (rows - 1) * gap;

        let wic_bmp = wic
            .CreateBitmap(total_w, total_h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand)
            .unwrap();
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let rt = d2d_factory.CreateWicBitmapRenderTarget(&wic_bmp, &rt_props).unwrap();
        let dc: ID2D1DeviceContext = windows::core::Interface::cast(&rt).unwrap();
        let base_factory: ID2D1Factory = dc.GetFactory().unwrap();

        dc.BeginDraw();
        dc.Clear(Some(&crate::paint::rgba(0x0E0F14, 1.0)));

        let label_fmt = dw_factory
            .CreateTextFormat(
                windows::core::w!("Microsoft YaHei UI"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.0,
                windows::core::w!("zh-CN"),
            )
            .unwrap();

        let ctx = RenderCtx {
            dc: &dc,
            d2d_factory: &base_factory,
            fonts: &fonts,
        };

        for (i, &(title, id, bg_rgb, accent_rgb, linked)) in cases.iter().enumerate() {
            let col = i as u32 % cols;
            let row = i as u32 / cols;
            let x = (pad + col * (cw + gap)) as f32;
            let y = (pad + row * (ch + gap)) as f32;
            let card = crate::paint::rect(x, y, cw as f32, ch as f32);

            let grad = ctx
                .linear_grad(
                    Vector2 { X: x, Y: y },
                    Vector2 { X: x, Y: y + ch as f32 },
                    &[(0.0, bg_rgb, 1.0), (1.0, super::mood::lerp_rgb(bg_rgb, 0x090A0F, 0.45), 1.0)],
                )
                .unwrap();
            let rr = D2D1_ROUNDED_RECT { rect: card, radiusX: 16.0, radiusY: 16.0 };
            dc.FillRoundedRectangle(&rr, &grad);

            let spec = wordmark_spec(id);
            let label = format!("{} · {}", spec.display_name, if linked { "点缀联动" } else { "克制纯白" });
            let utf16: Vec<u16> = label.encode_utf16().collect();
            let lb = ctx.solid(0xFFFFFF, 0.72).unwrap();
            dc.DrawText(&utf16, &label_fmt, &crate::paint::rect(x + 14.0, y + 10.0, cw as f32 - 28.0, 22.0), &lb, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);

            let wm_h = if spec.layout == WordmarkLayout::CircularEmblem || spec.layout == WordmarkLayout::VerticalCjkSeal {
                122.0
            } else {
                104.0
            };
            let plan = ResolvedWordmarkPlan {
                template: spec,
                text_profile: analyze_title_text(title),
                accent_linked: linked,
                seed_hash: fnv1a64(title),
            };
            let pal = WordmarkRenderPalette {
                primary_ink: 0xFFFFFF,
                secondary_ink: 0xD2D8E2,
                accent_color: accent_rgb,
                canvas_backdrop: bg_rgb,
                is_bright_backdrop: false,
                accent_linked: linked,
            };
            ctx.with_transform(super::render::translate_matrix(x + 16.0, y + 40.0), || {
                draw_wordmark(&ctx, cw as f32 - 32.0, wm_h, title, &plan, pal)
            })
            .unwrap();

            // 底部 3 颗控制圆钮示意（检验克制点缀联动）。
            let btn_y = y + ch as f32 - 28.0;
            let cx = x + cw as f32 * 0.5;
            let play_bg = if linked { accent_rgb } else { 0xFFFFFF };
            let side_icon = if linked { accent_rgb } else { 0xFFFFFF };
            let _ = ctx.fill_circle(cx - 52.0, btn_y, 13.0, 0x10121A, 0.50);
            let _ = ctx.fill_circle(cx - 52.0, btn_y, 3.0, side_icon, 0.95);
            let _ = ctx.fill_circle(cx, btn_y, 19.0, play_bg, 0.98);
            let _ = ctx.fill_circle(cx + 52.0, btn_y, 13.0, 0x10121A, 0.50);
            let _ = ctx.fill_circle(cx + 52.0, btn_y, 3.0, side_icon, 0.95);
        }

        dc.EndDraw(None, None).unwrap();

        let stream = wic.CreateStream().unwrap();
        stream
            .InitializeFromFilename(&windows::core::HSTRING::from(out_path.as_str()), 0x40000000)
            .unwrap();
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).unwrap();
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).unwrap();
        let frame = frame.unwrap();
        frame.Initialize(None).unwrap();
        frame.SetSize(total_w, total_h).unwrap();
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).unwrap();
        frame.WriteSource(&wic_bmp, std::ptr::null()).unwrap();
            frame.Commit().unwrap();
            encoder.Commit().unwrap();
        }
        CoUninitialize();
    }
}
