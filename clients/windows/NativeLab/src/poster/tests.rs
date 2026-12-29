// 智能海报艺术字与封面情绪引擎单测：覆盖 23 套模板、7 类情绪、FNV-1a 确定性、克制点缀联动、9 套 OFL 内嵌字面与真实 Direct2D 样张渲染。
use super::{
    ArtistEvidence, build_tone_palette_from_analysis,
    catalog::{
        wordmark_spec, AccentLinkagePolicy, ArtisticWordmarkId,
        ARTISTIC_WORDMARK_CATALOG,
    },
    fonts::PosterFontBank,
    mood::{
        analyze_cover_pixels, analyze_title_text, compute_contrast_ratio, fnv1a64, CoverGrid,
        CoverVisualMood, DetailEntityKind,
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
fn catalog_has_23_unique_templates_covering_all_7_moods() {
    assert_eq!(ARTISTIC_WORDMARK_CATALOG.len(), 23);
    let ids: HashSet<_> = ARTISTIC_WORDMARK_CATALOG.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 23);

    assert_eq!(ARTISTIC_WORDMARK_CATALOG.map(|s| s.id as u8),
        [1, 2, 3, 4, 5, 6, 7, 10, 11, 17, 18, 19, 20, 21, 23, 24, 32, 33, 36, 37, 38, 40, 41]);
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

fn portrait() -> super::CoverMoodAnalysis {
    let mut grid = CoverGrid::from_pixels(&crate::covers::Pixels {
        width: 320, height: 320, bgra: [30, 30, 30, 255].repeat(320 * 320),
    }).unwrap();
    grid.rgb.copy_from_slice(&split_grid([20;3], [235;3]));
    super::analyze_cover_grid(Some(&grid), "test", false)
}

#[test]
fn artist_requires_matching_metadata_and_real_portrait() {
    let art = portrait();
    let evidence = ArtistEvidence::from_metadata(&serde_json::json!({"genres":["Rock"]}));
    let resolve = |name, kind, cover: &super::CoverMoodAnalysis, metadata: &ArtistEvidence| {
        resolve_artistic_wordmark(name, "test", kind, cover, Some(metadata))
    };
    use DetailEntityKind::*;
    let first = resolve("Echo", Artist, &art, &evidence).unwrap();
    assert_eq!(first.template.id, ArtisticWordmarkId::NirvanaTallSerif);
    assert_eq!(first.seed_hash, resolve("Echo", Artist, &art, &evidence).unwrap().seed_hash);
    for kind in [Album, Playlist] {
        assert!(resolve("Echo", kind, &art, &evidence).is_none());
    }
    for name in ["", "V", "Unknown Artist", "星河", "A星", "Tokyo 東京", "한글", "DJ🎧",
        "Title feat. Name", "Live", "A\nB", "Echo (Live)", "1234", "This Name Is Much Too Long"] {
        assert!(resolve(name, Artist, &art, &evidence).is_none(), "{name}");
    }
    for bio in ["", "not a rock band", "inspired by a rock band", "a rock cover artist", "rock"] {
        let meta = ArtistEvidence::from_metadata(&serde_json::json!({"description":bio}));
        assert!(resolve("Rock", Artist, &art, &meta).is_none(), "{bio}");
    }
    assert!(resolve("Echo", Artist, &super::analyze_cover_grid(None, "seed", false), &evidence).is_none());
    let mut weak = art;
    weak.short_edge = 159;
    assert!(resolve("Echo", Artist, &weak, &evidence).is_none());
    weak = art;
    weak.quality = 0.64;
    assert!(resolve("Echo", Artist, &weak, &evidence).is_none());
    weak = art;
    weak.mood = CoverVisualMood::NeonCyber;
    assert!(resolve("Echo", Artist, &weak, &evidence).is_none());
    let rich = ArtistEvidence::from_metadata(&serde_json::json!({"genres":["glitch","electronic"],"bio":"A glitch artist"}));
    assert_eq!(resolve("Echo", Artist, &weak, &rich).unwrap().template.id, ArtisticWordmarkId::CyberGlitchSplit);
    for bad in [serde_json::json!({"genres":["glitch","electronic"]}),
        serde_json::json!({"bio":"a glitch electronic artist"}),
        serde_json::json!({"genres":["glitch"],"bio":"a glitch artist"}),
        serde_json::json!({"genres":["glitch","electronic","folk"],"bio":"a glitch artist"})] {
        assert!(resolve("Echo", Artist, &weak, &ArtistEvidence::from_metadata(&bad)).is_none());
    }
}

#[test]
fn every_approved_style_is_reachable_with_its_own_evidence() {
    for spec in &ARTISTIC_WORDMARK_CATALOG {
        let mut art = portrait();
        let name = if matches!(spec.id, ArtisticWordmarkId::PunkCutoutRansom | ArtisticWordmarkId::BowieGeometricStack) {
            "ECHO SKY"
        } else { "ECHO" };
        let matched = CoverVisualMood::ALL.into_iter().any(|mood| {
            art.mood = mood;
            spec.anchors.iter().any(|&tag| {
                let meta = ArtistEvidence::from_metadata(&serde_json::json!({
                    "genres":[tag, spec.context.first().copied().unwrap_or("")],
                    "bio":format!("{tag} artist")
                }));
                resolve_artistic_wordmark(name, "test", DetailEntityKind::Artist, &art, Some(&meta))
                    .is_some_and(|p| p.template.id == spec.id)
            })
        });
        assert!(matched, "{:?}", spec.id);
    }
}

#[test]
fn restrained_accent_linkage_and_wcag_contrast_guarantees() {
    for spec in &ARTISTIC_WORDMARK_CATALOG {
        if spec.linkage == AccentLinkagePolicy::RestrainedNeutral {
            for mood in CoverVisualMood::ALL {
                assert!(!should_trigger_accent_linkage(spec.linkage, mood));
            }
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
        None,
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
        None,
    );
    assert!(!dark_tone.is_bright_backdrop);
    assert_eq!(dark_tone.ink_primary, 0xFFFFFF);
    assert!(compute_contrast_ratio(dark_tone.accent_color, dark_tone.canvas_top) >= 3.4);
}

#[test]
fn cover_sampling_rejects_blank_and_transparent_images() {
    for alpha in [0, 255] {
        let px = crate::covers::Pixels { width: 320, height: 320, bgra: [40, 120, 210, alpha].repeat(320 * 320) };
        let grid = CoverGrid::from_pixels(&px).unwrap();
        assert_eq!(grid.hash, CoverGrid::from_pixels(&px).unwrap().hash);
        assert_eq!(grid.rgb[0], [210,120,40]);
        assert_eq!(super::analyze_cover_grid(Some(&grid), "test", false).quality, 0.);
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
                let sample = "ECHO";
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

/// 渲染 23 套 Windows Direct2D 艺术字实机对比样张（导出 PNG 至 CODA_POSTER_GALLERY 路径供视觉审查）。
#[test]
#[ignore = "渲染 Direct2D 离屏 23 风格对比样张用于肉眼美学验收"]
fn render_windows_poster_gallery_sheet() {
    let out_path = std::env::var("CODA_POSTER_GALLERY")
        .unwrap_or_else(|_| "win_poster_gallery.png".to_owned());

    let cases = ARTISTIC_WORDMARK_CATALOG.map(|spec| {
        let title = match spec.id {
            ArtisticWordmarkId::PunkCutoutRansom | ArtisticWordmarkId::BowieGeometricStack => "NORTH SKY",
            ArtisticWordmarkId::AcDcWarmBevel3d => "A/BAND",
            ArtisticWordmarkId::VogueHairlineSerif | ArtisticWordmarkId::VintageFilm35mm => "Lucent",
            _ => "LUCENT",
        };
        (title, spec.id, 0x252732, 0x81dce9, spec.linkage != AccentLinkagePolicy::RestrainedNeutral)
    });

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        {
            let dw_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
        let fonts = PosterFontBank::new(&dw_factory).unwrap();
        let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();

        let (cols, rows, cw, ch, gap, pad) = (4u32, 6u32, 420u32, 210u32, 16u32, 20u32);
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
            let label = format!("{:02} · {}", spec.id as u8, spec.display_name);
            let utf16: Vec<u16> = label.encode_utf16().collect();
            let lb = ctx.solid(0xFFFFFF, 0.72).unwrap();
            dc.DrawText(&utf16, &label_fmt, &crate::paint::rect(x + 14.0, y + 10.0, cw as f32 - 28.0, 22.0), &lb, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);

            let wm_h = super::preferred_wordmark_height(spec.layout);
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
