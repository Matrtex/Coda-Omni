// 洛雪自定义音源脚本 (globalThis.lx) 沙盒管理器：支持脚本安装、启停、平台码映射与音频流解析。

use crate::domain::models::{extract_artist_text, now_ms, CustomLxSourceRecord, PluginFormat, PluginLogEntry};
use crate::http::network::NetworkProxyManager;
use crate::runtime::cookie_jar::PluginCookieJar;
use crate::runtime::host_ops::SandboxState;
use crate::runtime::js_runtime::{spawn_sandbox_actor, PluginActorHandle, SandboxKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LxScriptMeta {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    enabled: bool,
    installed_at: i64,
    filename: String,
}

#[derive(Clone)]
struct LoadedLxRuntime {
    meta: LxScriptMeta,
    supported_platforms: Vec<String>,
    actor: Option<PluginActorHandle>,
    last_error: Option<String>,
}

pub struct LxSourceManager {
    scripts_dir: PathBuf,
    meta_path: PathBuf,
    network: Arc<NetworkProxyManager>,
    metas: RwLock<Vec<LxScriptMeta>>,
    loaded: RwLock<HashMap<String, LoadedLxRuntime>>,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
}

fn quality_to_lx(q: &str) -> &'static str {
    match q {
        "standard" => "128k",
        "higher" => "192k",
        "exhigh" => "320k",
        "lossless" => "flac",
        "hires" | "jyeffect" | "sky" | "jymaster" => "flac24bit",
        _ => "320k",
    }
}

fn source_to_lx_code<'a>(song: &'a Value, source_id: &'a str) -> &'a str {
    if let Some(explicit) = song.get("lxSource").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        return explicit;
    }
    source_id
}

fn parse_script_header(code: &str, fallback_name: &str) -> (String, Option<String>, String, Option<String>) {
    let pick = |tag: &str| -> Option<String> {
        let prefix = format!("@{tag}");
        for line in code.lines().take(40) {
            let trimmed = line.trim().trim_start_matches(['/', '*']).trim();
            if let Some(rest) = trimmed.strip_prefix(&prefix) {
                if rest.starts_with(char::is_whitespace) {
                    let val = rest.trim().trim_end_matches("*/").trim();
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
        None
    };
    let name = pick("name").unwrap_or_else(|| fallback_name.to_string());
    let description = pick("description");
    let version = pick("version").unwrap_or_else(|| "1.0.0".to_string());
    let author = pick("author");
    (name, description, version, author)
}

impl LxSourceManager {
    pub fn new(data_dir: &Path, network: Arc<NetworkProxyManager>) -> Result<Self, String> {
        let scripts_dir = data_dir.join("lx-sources");
        let meta_path = data_dir.join("lx-registry.json");
        fs::create_dir_all(&scripts_dir).map_err(|e| format!("初始化洛雪脚本目录失败: {e}"))?;
        let metas: Vec<LxScriptMeta> = fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Ok(Self {
            scripts_dir,
            meta_path,
            network,
            metas: RwLock::new(metas),
            loaded: RwLock::new(HashMap::new()),
            logs: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn save(&self) {
        if let Ok(metas) = self.metas.read() {
            if let Ok(text) = serde_json::to_string_pretty(&*metas) {
                let _ = fs::write(&self.meta_path, text);
            }
        }
    }

    pub async fn initialize(&self) {
        let metas = self.metas.read().map(|m| m.clone()).unwrap_or_default();
        for meta in metas {
            self.load_script(&meta).await;
        }
    }

    pub fn list(&self) -> Vec<CustomLxSourceRecord> {
        let metas = self.metas.read().map(|m| m.clone()).unwrap_or_default();
        let loaded = self.loaded.read().ok();
        metas
            .into_iter()
            .map(|m| {
                let rt = loaded.as_ref().and_then(|map| map.get(&m.id));
                CustomLxSourceRecord {
                    id: m.id,
                    name: m.name,
                    description: m.description,
                    version: m.version,
                    author: m.author,
                    enabled: m.enabled,
                    supported_platforms: rt.map(|r| r.supported_platforms.clone()).unwrap_or_default(),
                    installed_at: m.installed_at,
                    last_error: rt.and_then(|r| r.last_error.clone()),
                }
            })
            .collect()
    }

    pub async fn install_script(
        &self,
        code: &str,
        filename: Option<&str>,
    ) -> Result<CustomLxSourceRecord, String> {
        let fallback = filename
            .unwrap_or("custom-source.js")
            .trim_end_matches(".js");
        let (name, description, version, author) = parse_script_header(code, fallback);
        let mut hasher = Sha1::new();
        hasher.update(format!("{name}{}", now_ms()).as_bytes());
        let short_hash = &hex::encode(hasher.finalize())[..10];
        let id = format!("lx-{short_hash}");
        let saved_file = format!("{id}.js");
        fs::write(self.scripts_dir.join(&saved_file), code)
            .map_err(|e| format!("保存洛雪脚本失败: {e}"))?;

        let meta = LxScriptMeta {
            id: id.clone(),
            name,
            description,
            version: Some(version),
            author,
            enabled: true,
            installed_at: now_ms(),
            filename: saved_file,
        };
        if let Ok(mut metas) = self.metas.write() {
            metas.push(meta.clone());
        }
        self.save();
        self.load_script(&meta).await;
        self.list()
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| "安装洛雪脚本后未能找到记录".to_string())
    }

    pub async fn set_enabled(&self, id: &str, enabled: bool) -> Option<CustomLxSourceRecord> {
        let meta_opt = {
            let mut metas = self.metas.write().ok()?;
            let m = metas.iter_mut().find(|item| item.id == id)?;
            m.enabled = enabled;
            Some(m.clone())
        };
        self.save();
        let meta = meta_opt?;
        if enabled {
            self.load_script(&meta).await;
        } else if let Ok(mut loaded) = self.loaded.write() {
            loaded.remove(id);
        }
        self.list().into_iter().find(|r| r.id == id)
    }

    pub fn remove(&self, id: &str) {
        let removed = self.metas.write().ok().and_then(|mut metas| {
            let idx = metas.iter().position(|m| m.id == id)?;
            Some(metas.remove(idx))
        });
        if let Ok(mut loaded) = self.loaded.write() {
            loaded.remove(id);
        }
        self.save();
        if let Some(m) = removed {
            let p = self.scripts_dir.join(&m.filename);
            if p.exists() {
                let _ = fs::remove_file(p);
            }
        }
    }

    async fn load_script(&self, meta: &LxScriptMeta) {
        if !meta.enabled {
            return;
        }
        let file_path = self.scripts_dir.join(&meta.filename);
        let Ok(code) = fs::read_to_string(&file_path) else {
            return;
        };

        let state = Arc::new(SandboxState {
            plugin_id: meta.id.clone(),
            format: PluginFormat::Coda,
            name: meta.name.clone(),
            version: meta.version.clone().unwrap_or_else(|| "1.0.0".to_string()),
            description: meta.description.clone().unwrap_or_default(),
            author: meta.author.clone().unwrap_or_default(),
            main_entry: meta.filename.clone(),
            raw_script: code.clone(),
            directory: self.scripts_dir.clone(),
            permissions: HashSet::new(),
            hosts: vec!["*".to_string()],
            allowed_secrets: None,
            locales: HashMap::new(),
            storage_file: self.scripts_dir.join(format!("{}.storage.json", meta.id)),
            secrets_file: self.scripts_dir.join(format!("{}.secrets.json", meta.id)),
            cookies_file: self.scripts_dir.join(format!("{}.cookies.json", meta.id)),
            storage: Mutex::new(Map::new()),
            secrets: Mutex::new(HashMap::new()),
            cookie_jar: Mutex::new(PluginCookieJar::default()),
            registered_sources: Mutex::new(Vec::new()),
            lx_platforms: Mutex::new(Vec::new()),
            logs: self.logs.clone(),
            recent_bodies: Mutex::new(VecDeque::new()),
            network: self.network.clone(),
            overseas: false,
            device_id: meta.id.clone(),
        });

        let entry = match spawn_sandbox_actor(SandboxKind::Lx, state.clone(), code).await {
            Ok(actor) => {
                let platforms = state
                    .lx_platforms
                    .lock()
                    .map(|p| p.clone())
                    .unwrap_or_default();
                LoadedLxRuntime {
                    meta: meta.clone(),
                    supported_platforms: platforms,
                    actor: Some(actor),
                    last_error: None,
                }
            }
            Err(err) => LoadedLxRuntime {
                meta: meta.clone(),
                supported_platforms: Vec::new(),
                actor: None,
                last_error: Some(err),
            },
        };

        if let Ok(mut loaded) = self.loaded.write() {
            loaded.insert(meta.id.clone(), entry);
        }
    }

    /// 尝试使用所有已启用的洛雪脚本解析曲目播放链接。
    pub async fn resolve_url(&self, song: &Value, quality: &str) -> Option<Value> {
        let source_id = song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("");
        let lx_source = source_to_lx_code(song, source_id);
        let lx_quality = quality_to_lx(quality);

        let song_id = song
            .get("id")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
            .unwrap_or_default();
        let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let duration_ms = song.get("durationMs").and_then(|v| v.as_i64()).unwrap_or(0);
        let mut music_info = json!({
            "songmid": song_id,
            "id": song_id,
            "name": title,
            "singer": extract_artist_text(song),
            "interval": (duration_ms as f64 / 1000.0).round() as i64,
        });
        if let (Some(dst), Some(extra)) = (music_info.as_object_mut(), song.get("data").and_then(|v| v.as_object())) {
            for (k, v) in extra {
                dst.insert(k.clone(), v.clone());
            }
        }

        let candidates: Vec<LoadedLxRuntime> = self
            .loaded
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();

        for item in candidates {
            if !item.meta.enabled {
                continue;
            }
            if !item.supported_platforms.is_empty()
                && !item.supported_platforms.iter().any(|p| p == lx_source)
            {
                continue;
            }
            let Some(actor) = item.actor else {
                continue;
            };
            if let Ok(Some(url)) = actor.resolve_lx(lx_source, lx_quality, &music_info).await {
                if url.starts_with("http://") || url.starts_with("https://") {
                    return Some(json!({
                        "url": url,
                        "quality": quality,
                        "resolvedBy": item.meta.name,
                    }));
                }
            }
        }
        None
    }
}
