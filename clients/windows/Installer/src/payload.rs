// 校验自解包尾部、流式解码 GNU tar.xz，按清单从旧目录补齐增量包。
use crate::{
    manifest::{copy_hash, hash, Manifest, MAX_FILES, MAX_MANIFEST},
    paths::{local, relative, MANIFEST, UNINSTALL},
    transaction::{self, Batch},
};
use anyhow::{ensure, Context, Result};
use lzma_rust2::XzReader;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufReader, Read, Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

const FOOTER: u64 = 48;
const MAX_EXPANDED: u64 = 4 * 1024 * 1024 * 1024;
pub type Progress<'a> = &'a dyn Fn(usize, &str);

struct Meter<'a> {
    source: io::Take<&'a File>,
    total: u64,
    percent: usize,
    progress: Progress<'a>,
}

impl Read for Meter<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.source.read(buf)?;
        let next = 8 + ((self.total - self.source.limit()) * 62 / self.total) as usize;
        if next > self.percent {
            self.percent = next;
            (self.progress)(next, "正在解压并校验程序文件…");
        }
        Ok(n)
    }
}

pub struct Payload {
    source: File,
    stub: u64,
    length: u64,
    expected: [u8; 32],
}

pub struct Staged {
    pub path: PathBuf,
    pub manifest: Manifest,
    pub digest: String,
    pub size: u64,
}

impl Payload {
    pub fn open(path: &Path) -> Result<Self> {
        let mut source = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(path)?;
        let size = source.metadata()?.len();
        ensure!(size > FOOTER, "安装程序文件不完整");
        source.seek(SeekFrom::End(-(FOOTER as i64)))?;
        let mut expected = [0; 32];
        let mut length = [0; 8];
        let mut magic = [0; 8];
        source.read_exact(&mut expected)?;
        source.read_exact(&mut length)?;
        source.read_exact(&mut magic)?;
        let length = u64::from_le_bytes(length);
        ensure!(
            &magic == b"CODAFUL1" && length > 0 && length < size - FOOTER,
            "未找到有效的离线安装包，请重新下载 Windows Full 版。"
        );
        Ok(Self {
            source,
            stub: size - FOOTER - length,
            length,
            expected,
        })
    }

    fn check_digest(&mut self) -> Result<()> {
        self.source.seek(SeekFrom::Start(self.stub))?;
        let mut reader = (&self.source).take(self.length);
        let mut sha = Sha256::new();
        let mut buf = [0; 64 * 1024];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
        }
        ensure!(
            reader.limit() == 0 && sha.finalize()[..] == self.expected,
            "载荷 SHA-256 不匹配，请重新下载安装包。"
        );
        self.source.seek(SeekFrom::Start(self.stub))?;
        Ok(())
    }

    pub fn stub(&mut self, batch: &mut Batch, stage: &Path) -> Result<String> {
        self.source.rewind()?;
        let dest = batch.create(&stage.join(UNINSTALL))?;
        let (digest, bytes) = copy_hash((&self.source).take(self.stub), dest)?;
        ensure!(bytes == self.stub, "无法生成完整的卸载程序");
        Ok(digest)
    }

    pub fn extract(
        &mut self,
        batch: &mut Batch,
        dest: &Path,
        base: Option<&Path>,
        progress: Progress,
    ) -> Result<Staged> {
        progress(3, "正在验证离线安装包…");
        self.check_digest()?;
        let stage = batch.workspace(dest, ".coda-stage-")?;
        let input = BufReader::with_capacity(
            128 * 1024,
            Meter {
                source: (&self.source).take(self.length),
                total: self.length,
                percent: 0,
                progress,
            },
        );
        let mut decoder = XzReader::new_mem_limit(input, false, 256 * 1024);
        let mut archive = tar::Archive::new(&mut decoder);
        let mut files = BTreeMap::new();
        let mut total = 0u64;
        let mut long = None;
        for item in archive.entries()?.raw(true) {
            let mut entry = item.context("无法读取 tar 文件头")?;
            let kind = entry.header().entry_type();
            let size = entry.size();
            if kind.is_gnu_longname() {
                ensure!(
                    long.is_none() && (2..=4097).contains(&size),
                    "GNU 长文件名无效"
                );
                let mut name = Vec::new();
                entry.read_to_end(&mut name)?;
                ensure!(
                    name.len() as u64 == size && name.pop() == Some(0),
                    "GNU 长文件名不完整"
                );
                long = Some(String::from_utf8(name)?);
                continue;
            }
            ensure!(
                kind.is_file() && files.len() <= MAX_FILES,
                "包中只允许常规文件且数量不能超限"
            );
            let name = match long.take() {
                Some(name) => name,
                None => String::from_utf8(entry.path_bytes().into_owned())?,
            };
            relative(&name)?;
            ensure!(size <= MAX_EXPANDED - total, "解压大小超限");
            ensure!(name != MANIFEST || size <= MAX_MANIFEST, "文件清单过大");
            let out = batch.create(&stage.join(&name))?;
            let (digest, written) = copy_hash(&mut entry, out)?;
            ensure!(written == size, "文件不完整：{name}");
            ensure!(files.insert(name, digest).is_none(), "压缩包中存在重名文件");
            total += size;
        }
        ensure!(long.is_none(), "缺少长文件名对应的文件");
        // tar 遇到结束块即停止，仍须读完 XZ 的索引、校验和及尾部。
        let mut tail = Vec::new();
        (&mut decoder)
            .take(1024 * 1024 + 1)
            .read_to_end(&mut tail)?;
        ensure!(
            (512..=1024 * 1024).contains(&tail.len())
                && tail.len() % 512 == 0
                && tail.iter().all(|b| *b == 0)
                && decoder.inner().buffer().is_empty()
                && decoder.inner().get_ref().source.limit() == 0,
            "压缩包包含异常的尾部数据"
        );
        progress(72, "正在核对文件清单…");
        let digest = files.remove(MANIFEST).context("缺少 coda-manifest.json")?;
        let manifest_path = stage.join(MANIFEST);
        let manifest = Manifest::parse(batch.dirs.required(&manifest_path)?)?;
        ensure!(
            hash(batch.dirs.required(&manifest_path)?)? == digest,
            "清单发生变化"
        );
        for (name, expected) in &manifest.files {
            let actual = if let Some(digest) = files.remove(name) {
                digest
            } else {
                let source = base.context("增量包需要已安装版本作为来源")?.join(name);
                let reader = batch.dirs.required(&source)?;
                ensure!(
                    reader.metadata()?.len() <= MAX_EXPANDED - total,
                    "增量文件大小超限"
                );
                let (digest, bytes) = copy_hash(reader, batch.create(&stage.join(name))?)?;
                total += bytes;
                digest
            };
            ensure!(
                &actual == expected,
                "文件 SHA-256 不匹配：{name}。请使用完整安装包。"
            );
        }
        ensure!(files.is_empty(), "发现清单之外的文件");
        Ok(Staged {
            path: stage,
            manifest,
            digest,
            size: total,
        })
    }
}

pub fn verify(package: &Path, target: &Path, base: Option<&Path>) -> Result<()> {
    let dest = local(target)?;
    let base = base.map(local).transpose()?;
    transaction::run(|batch| {
        ensure!(
            batch.dirs.pin(&dest, false)? && fs::read_dir(&dest)?.next().is_none(),
            "/VERIFY 需要已有空目录"
        );
        let mut payload = Payload::open(package)?;
        let stage = payload.extract(batch, &dest, base.as_deref(), &|_, _| {})?;
        for (name, expected) in stage
            .manifest
            .files
            .iter()
            .map(|(name, digest)| (name.as_str(), digest))
            .chain([(MANIFEST, &stage.digest)])
        {
            let path = dest.join(name);
            batch.relocate(&stage.path.join(name), &path)?;
            ensure!(
                &hash(batch.dirs.required(&path)?)? == expected,
                "输出文件校验失败：{name}"
            );
        }
        Ok(())
    })
}
