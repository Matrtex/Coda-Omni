// 严格解析版本和每个文件的 SHA-256，拒绝路径别名、重复键与清单自引用。
use crate::paths::{relative, APP, MANIFEST};
use anyhow::{ensure, Result};
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
    io::{Read, Write},
};

pub const MAX_MANIFEST: u64 = 8 * 1024 * 1024;
pub const MAX_FILES: usize = 32_768;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: String,
    #[serde(deserialize_with = "unique_files")]
    pub files: BTreeMap<String, String>,
}

pub fn version(s: &str) -> Result<[u16; 3]> {
    let mut parts = s.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next().unwrap_or("");
        ensure!(part.bytes().all(|c| c.is_ascii_digit()), "版本号无效");
        *n = part.parse()?;
    }
    ensure!(parts.next().is_none(), "版本号无效");
    Ok(numbers)
}

impl Manifest {
    pub fn parse(mut source: impl Read) -> Result<Self> {
        let mut bytes = Vec::new();
        source
            .by_ref()
            .take(MAX_MANIFEST + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX_MANIFEST, "文件清单过大");
        let manifest: Self = serde_json::from_slice(&bytes)?;
        version(&manifest.version)?;
        ensure!(manifest.files.contains_key(APP), "清单中缺少 {APP}");
        Ok(manifest)
    }
}

fn unique_files<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    struct Files;
    impl<'de> Visitor<'de> for Files {
        type Value = BTreeMap<String, String>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("文件名与 SHA-256 对照表")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut files = BTreeMap::new();
            let mut names = HashSet::new();
            while let Some((name, hash)) = map.next_entry::<String, String>()? {
                relative(&name).map_err(A::Error::custom)?;
                if name == MANIFEST
                    || !names.insert(name.to_uppercase())
                    || files.len() >= MAX_FILES
                {
                    return Err(A::Error::custom("文件清单包含重复、保留或过多的路径"));
                }
                if hash.len() != 64
                    || !hash
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                {
                    return Err(A::Error::custom("SHA-256 格式无效"));
                }
                files.insert(name, hash);
            }
            Ok(files)
        }
    }
    d.deserialize_map(Files)
}

pub fn copy_hash(mut reader: impl Read, mut writer: impl Write) -> Result<(String, u64)> {
    let mut hash = Sha256::new();
    let mut buf = [0; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
        size += n as u64;
    }
    let mut hex = String::with_capacity(64);
    for byte in hash.finalize() {
        use std::fmt::Write as _;
        write!(&mut hex, "{byte:02x}")?;
    }
    Ok((hex, size))
}

pub fn hash(reader: impl Read) -> Result<String> {
    Ok(copy_hash(reader, std::io::sink())?.0)
}
