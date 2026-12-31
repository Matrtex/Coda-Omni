// 发行版从 WPF 的本机资料创建独立索引，沿用插件服务目录，测试通道持续隔离。
use crate::shell::Prefs;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const LAB: bool = cfg!(feature = "native-lab");
pub const BRIDGE_DATA: &str = if LAB { "bridge" } else { "bridge-data" };
pub const VERSION: &str = env!("APP_VERSION");

pub struct Paths {
    pub local: PathBuf,
    pub bridge: Option<PathBuf>,
    pub legacy: Option<PathBuf>,
}

impl Paths {
    pub fn current() -> Option<Self> {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
        Some(Self::new(&base, roaming, LAB))
    }
    fn new(base: &Path, roaming: Option<PathBuf>, lab: bool) -> Self {
        if lab {
            let local = base.join("CodaNativeLab");
            return Self {
                bridge: Some(local.join("Bridge")),
                local,
                legacy: None,
            };
        }
        let old = base.join("CodaOmni");
        Self {
            local: old.join("Windows"),
            bridge: roaming.map(|p| p.join("CodaOmni")),
            legacy: Some(old),
        }
    }

    pub fn preferences(&self) -> Prefs {
        if let Ok(bytes) = std::fs::read(self.local.join("preferences.json")) {
            return parse_preferences_tolerant(&bytes);
        }
        self.legacy
            .as_ref()
            .and_then(|old| read_settings(&old.join("settings.json")))
            .map(|s| sanitize_prefs(s.convert(&self.local)))
            .unwrap_or_default()
    }
}

/// 钳制数值型偏好字段，避免手改或异常配置导致越界偏移或非有限数。
fn sanitize_prefs(mut prefs: Prefs) -> Prefs {
    prefs.ui_scale = crate::ui_scale::normalize(prefs.ui_scale);
    prefs.offset = prefs.offset.clamp(-120, 120);
    if !prefs.seconds.is_finite() || prefs.seconds < 0.0 {
        prefs.seconds = 0.0;
    }
    prefs.audio_cache_max_mb = crate::media::audio_cache::normalize_cap_mb(prefs.audio_cache_max_mb);
    prefs.desktop_font_scale = crate::shell::normalize_desktop_font_scale(prefs.desktop_font_scale);
    prefs.desktop_fisheye_size = crate::shell::normalize_fisheye_size(prefs.desktop_fisheye_size);
    prefs
}

/// 宽容解析偏好文件：优先整体反序列化，单字段类型不兼容时逐字段恢复其余有效项。
fn parse_preferences_tolerant(bytes: &[u8]) -> Prefs {
    if let Ok(prefs) = serde_json::from_slice::<Prefs>(bytes) {
        return sanitize_prefs(prefs);
    }
    let Ok(serde_json::Value::Object(map)) = serde_json::from_slice::<serde_json::Value>(bytes)
    else {
        return Prefs::default();
    };
    fn take<T: serde::de::DeserializeOwned>(
        map: &serde_json::Map<String, serde_json::Value>,
        key: &str,
        dst: &mut T,
    ) {
        if let Some(v) = map.get(key) {
            if let Ok(parsed) = serde_json::from_value::<T>(v.clone()) {
                *dst = parsed;
            }
        }
    }
    let mut prefs = Prefs::default();
    take(&map, "offset", &mut prefs.offset);
    take(&map, "dark", &mut prefs.dark);
    take(&map, "tray", &mut prefs.tray);
    take(&map, "exit", &mut prefs.exit);
    take(&map, "pinned", &mut prefs.pinned);
    take(&map, "desktop", &mut prefs.desktop);
    take(&map, "desktop_style", &mut prefs.desktop_style);
    take(&map, "desktop_pair", &mut prefs.desktop_pair);
    take(&map, "desktop_color_preset", &mut prefs.desktop_color_preset);
    take(&map, "desktop_font_scale", &mut prefs.desktop_font_scale);
    take(&map, "desktop_fisheye_size", &mut prefs.desktop_fisheye_size);
    take(&map, "hotkeys", &mut prefs.hotkeys);
    take(&map, "seconds", &mut prefs.seconds);
    take(&map, "platform_qualities", &mut prefs.platform_qualities);
    take(&map, "source", &mut prefs.source);
    take(&map, "primary_source", &mut prefs.primary_source);
    take(&map, "source_order", &mut prefs.source_order);
    take(&map, "compact", &mut prefs.compact);
    take(&map, "show_lyrics", &mut prefs.show_lyrics);
    take(&map, "favorites_sort", &mut prefs.favorites_sort);
    take(&map, "ui_scale", &mut prefs.ui_scale);
    take(&map, "eco_glass", &mut prefs.eco_glass);
    take(&map, "audio_cache_enabled", &mut prefs.audio_cache_enabled);
    take(&map, "audio_cache_max_mb", &mut prefs.audio_cache_max_mb);
    sanitize_prefs(prefs)
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Legacy {
    is_light_theme: bool,
    close_behavior: String,
    selected_platform_id: String,
    #[serde(rename = "DesktopLyricsCenterX")]
    center: Option<f64>,
    #[serde(rename = "DesktopLyricsTop")]
    top: Option<f64>,
}

fn read_settings(path: &Path) -> Option<Legacy> {
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > 1024 * 1024 {
        return None;
    }
    let raw = std::fs::read(path).ok()?;
    serde_json::from_slice(raw.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&raw)).ok()
}

impl Legacy {
    fn convert(self, local: &Path) -> Prefs {
        if let (Some(x), Some(y)) = (self.center, self.top) {
            let scale =
                unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96) as f64 / 96.;
            if let Ok(mut file) = std::fs::File::create_new(local.join("desktop.json")) {
                let point = ((x * scale).round() as i32, (y * scale).round() as i32);
                let _ = serde_json::to_writer(&mut file, &point);
            }
        }
        let valid = |s: &str| {
            s.len() <= 128
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        };
        let mut prefs = Prefs {
            dark: !self.is_light_theme,
            tray: self.close_behavior == "minimize",
            exit: self.close_behavior == "exit",
            ..Default::default()
        };
        if valid(&self.selected_platform_id) && self.selected_platform_id != "aggregate" {
            prefs.source = self.selected_platform_id;
        }
        prefs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_and_lab_never_share_profile_or_plugin_state() {
        let base = Path::new(r"C:\Local");
        let roaming = PathBuf::from(r"C:\Roaming");
        let app = Paths::new(base, Some(roaming.clone()), false);
        let lab = Paths::new(base, Some(roaming), true);
        assert_eq!(app.local, base.join(r"CodaOmni\Windows"));
        assert_eq!(app.legacy, Some(base.join("CodaOmni")));
        assert_eq!(app.bridge, Some(PathBuf::from(r"C:\Roaming\CodaOmni")));
        assert!(lab.legacy.is_none());
        assert_ne!(app.local, lab.local);
        assert_ne!(app.bridge, lab.bridge);
        assert!(Paths::new(base, None, false).bridge.is_none());
    }
    #[test]
    fn settings_are_adopted_once_without_proxy_secrets() {
        let base = std::env::temp_dir().join(format!("coda-settings-{}", std::process::id()));
        let app = Paths::new(&base, None, false);
        std::fs::create_dir_all(&app.local).unwrap();
        let path = app.legacy.as_ref().unwrap().join("settings.json");
        std::fs::write(&path, r#"{"CloseBehavior":"minimize","PreferredQuality":"lossless.plus","SelectedPlatformId":"sample","ProxyPassword":"ignore-me"}"#).unwrap();
        let p = app.preferences();
        assert!(p.dark && p.tray && !p.exit);
        assert_eq!(p.source, "sample");
        assert!(p.platform_qualities.is_empty());
        assert!(!serde_json::to_string(&p).unwrap().contains("lossless.plus"));
        assert!(!serde_json::to_string(&p).unwrap().contains("ignore-me"));
        let file = app.local.join("preferences.json");
        std::fs::write(&file, r#"{"exit":true}"#).unwrap();
        assert!(app.preferences().exit);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(app.local).unwrap();
        std::fs::remove_dir(app.legacy.unwrap()).unwrap();
        std::fs::remove_dir(base).unwrap();
    }

    #[test]
    fn tolerant_preferences_clamp_numbers_and_preserve_valid_fields_on_downgrade() {
        let raw = br#"{
            "dark": false,
            "offset": 9999,
            "ui_scale": 175,
            "seconds": -42.5,
            "source": "itunes",
            "favorites_sort": "futureSortMode",
            "platform_qualities": {"itunes": "lossless"},
            "tray": "corrupted_not_bool"
        }"#;
        let prefs = parse_preferences_tolerant(raw);
        assert!(!prefs.dark);
        assert_eq!(prefs.offset, 120);
        assert_eq!(prefs.ui_scale, 175);
        assert_eq!(prefs.seconds, 0.0);
        assert_eq!(prefs.source, "itunes");
        assert_eq!(prefs.favorites_sort, crate::media::FavoriteSort::AddedDesc);
        assert_eq!(prefs.platform_qualities.get("itunes").map(String::as_str), Some("lossless"));
        assert!(!prefs.tray);

        let low = parse_preferences_tolerant(br#"{"offset": -500, "seconds": 12.5}"#);
        assert_eq!(low.offset, -120);
        assert_eq!(low.seconds, 12.5);
    }

    #[test]
    fn tolerant_preferences_preserves_or_falls_back_desktop_style_on_mixed_corruption() {
        use crate::shell::{DesktopLyricsPreset, DesktopLyricsStyle};

        // 其他字段损坏时，有效的 desktop_style、配色预设、字号与鱼眼尺寸必须被逐字段回退路径完整保留。
        let mixed_valid_style = br#"{
            "desktop": true,
            "desktop_style": "left_fisheye",
            "desktop_color_preset": "clear_cyan",
            "desktop_font_scale": 1.25,
            "desktop_fisheye_size": [480, 340],
            "tray": "not_a_bool",
            "favorites_sort": "future_mode"
        }"#;
        let parsed = parse_preferences_tolerant(mixed_valid_style);
        assert!(parsed.desktop);
        assert_eq!(parsed.desktop_style, DesktopLyricsStyle::LeftFisheye);
        assert_eq!(parsed.desktop_color_preset, DesktopLyricsPreset::Ocean);
        assert!((parsed.desktop_font_scale - 1.25).abs() < 1e-5);
        assert_eq!(parsed.desktop_fisheye_size, Some((480, 340)));
        assert!(!parsed.tray);

        // desktop_style/配色预设/字号/尺寸越界或损坏时安全回退并钳制，且不影响其他合法字段。
        let corrupted_style = br#"{
            "dark": false,
            "desktop": true,
            "desktop_style": "nonexistent_style",
            "desktop_color_preset": "neon_rainbow",
            "desktop_font_scale": 9.5,
            "desktop_fisheye_size": [100, 9999],
            "source": "itunes"
        }"#;
        let fallback = parse_preferences_tolerant(corrupted_style);
        assert!(!fallback.dark);
        assert!(fallback.desktop);
        assert_eq!(fallback.source, "itunes");
        assert_eq!(fallback.desktop_style, DesktopLyricsStyle::Classic);
        assert_eq!(fallback.desktop_color_preset, DesktopLyricsPreset::Silver);
        assert!((fallback.desktop_font_scale - 1.60).abs() < 1e-5);
        assert_eq!(fallback.desktop_fisheye_size, Some((260, 2400)));
    }
}
