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
            return serde_json::from_slice(&bytes).unwrap_or_default();
        }
        self.legacy
            .as_ref()
            .and_then(|old| read_settings(&old.join("settings.json")))
            .map(|s| s.convert(&self.local))
            .unwrap_or_default()
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Legacy {
    is_light_theme: bool,
    close_behavior: String,
    preferred_quality: String,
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
        if valid(&self.preferred_quality) {
            prefs.quality = self.preferred_quality;
        }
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
        assert_eq!(
            (p.quality.as_str(), p.source.as_str()),
            ("lossless.plus", "sample")
        );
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
}
