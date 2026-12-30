// 用独占数据目录和 Job Object 管理随附桥接进程，后台任务按用途分组取消。
use super::{
    process::Child,
    transport::{CancelToken, Client},
    Online, Result,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader},
    os::windows::{
        fs::OpenOptionsExt,
        io::{FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{core::PCWSTR, Win32::System::JobObjects::*};

pub struct Bridge {
    process: Child,
    _job: OwnedHandle,
    _lock: File,
    live: Arc<AtomicBool>,
    pub client: Arc<Client>,
    paged: bool,
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.live.store(false, Ordering::Release);
        // 仅结束本实例创建的子进程。异常终止时系统也会在关闭 Job 句柄时回收。
        let _ = self.process.kill();
    }
}

impl Bridge {
    fn launch(exe: &Path, dir: &Path) -> Result<Self> {
        if !dir.is_absolute() {
            return Err("无法确定插件目录，本地曲库仍可用");
        }
        if !exe.is_absolute() || !exe.is_file() {
            return Err("缺少 coda-bridge.exe，请解压完整安装包后点击刷新");
        }
        let data = dir.join(crate::product::BRIDGE_DATA);
        fs::create_dir_all(&data).map_err(|_| "无法创建插件目录")?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(data.join("instance.lock"))
            .map_err(|e| match e.raw_os_error() {
                Some(32 | 33) => "插件服务正由另一窗口使用，请关闭该窗口后点击刷新",
                _ => "插件目录不可写，请检查本机权限后点击刷新",
            })?;
        // 在加载插件前先检测手动运行的服务，子进程负责持有此锁。
        let _ = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(data.join("bridge.lock"))
            .map_err(|_| "插件目录已由其他服务使用或无法写入")?;
        let job = job_object().map_err(|_| "创建插件进程组失败")?;
        let session = format!(
            "{}{}",
            super::challenge::nonce()?,
            super::challenge::nonce()?
        );
        let (process, stdout) = super::process::launch(exe, &data, &session, &job)
            .map_err(|_| "无法安全启动本机插件服务")?;
        let (signal, rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("bridge-ready".into())
            .spawn(move || {
                let mut signalled = false;
                for line in BufReader::new(stdout)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if signalled {
                        continue;
                    }
                    if let Some(port) = line
                        .strip_prefix("CODA_BRIDGE_READY ")
                        .and_then(|number| number.parse::<u16>().ok())
                        .filter(|p| *p > 0)
                    {
                        signalled = true;
                        let _ = signal.send(port);
                    }
                }
            })
            .map_err(|_| "插件启动线程不可用")?;
        let port = rx
            .recv_timeout(Duration::from_secs(15))
            .map_err(|_| "插件服务未能就绪")?;
        let live = Arc::new(AtomicBool::new(true));
        let client = Arc::new(Client::new(port, live.clone(), session));
        let mut bridge = Self {
            process,
            _job: job,
            _lock: lock,
            live,
            client,
            paged: false,
        };
        let health = bridge.client.get("/api/health")?;
        if !bridge.alive()
            || health["engine"] != "rust-quickjs"
            || health["builtinPlatformCount"] != 0
            || [
                "pluginOnlyMode",
                "alwaysProxyAudio",
                "recommendStream",
                "strictSourcePlayback",
                "nativeAuthV2",
            ]
            .iter()
            .any(|key| health[*key] != true)
        {
            return Err("插件服务版本不兼容");
        }
        bridge.paged = health["pagedLibrary"] == true && health["strictSourceDetail"] == true;
        Ok(bridge)
    }

    fn alive(&mut self) -> bool {
        self.process.active()
    }
}

fn job_object() -> windows::core::Result<OwnedHandle> {
    unsafe {
        let handle = CreateJobObjectW(None, PCWSTR::null())?;
        let job = OwnedHandle::from_raw_handle(handle.0);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limits) as u32,
        )?;
        Ok(job)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    CardQueue,
    Update,
    Likes,
    Qualities,
    Discovery,
    Snapshot,
    Sources,
    Hub,
    Mutation,
    Home,
    Library,
    Search,
    Playback,
    Prefetch,
    Lyrics,
    Comments,
    PostComment,
    Image,
    PriorityImage,
    Login,
}

pub struct Task {
    pub http: Client,
    ticket: Arc<CancelToken>,
    tx: SyncSender<Event>,
}
impl Task {
    pub fn active(&self) -> bool {
        self.ticket.is_active() && self.http.alive()
    }
    pub fn deliver(&self, f: impl FnOnce(&mut Online) + Send + 'static) -> Result<()> {
        if !self.active() {
            return Err("请求已取消");
        }
        self.tx
            .send(Event::Data(self.ticket.clone(), Box::new(f)))
            .map_err(|_| "窗口已关闭")?;
        crate::window_loop::notify_async_ready();
        Ok(())
    }
}

enum Event {
    Ready(Result<Bridge>),
    Data(Arc<CancelToken>, Box<dyn FnOnce(&mut Online) + Send>),
    Done(Group, u64),
}

type Work = Box<dyn FnOnce() + Send>;
fn pool(n: usize, size: usize) -> Result<SyncSender<Work>> {
    let (tx, rx) = mpsc::sync_channel::<Work>(size);
    let shared = Arc::new(Mutex::new(rx));
    for _ in 0..n {
        let jobs = shared.clone();
        thread::Builder::new()
            .name("bridge-worker".into())
            .spawn(move || loop {
                let Ok(work) = jobs.lock().unwrap_or_else(|e| e.into_inner()).recv() else {
                    return;
                };
                work();
            })
            .map_err(|_| "无法启动后台服务")?;
    }
    Ok(tx)
}

struct Engine {
    exe: PathBuf,
    tx: SyncSender<Event>,
    rx: Receiver<Event>,
    pools: [SyncSender<Work>; 7],
    pending: usize,
    starting: bool,
    images: usize,
    logins: usize,
    group_pending: std::collections::HashMap<Group, usize>,
    group_gen: std::collections::HashMap<Group, u64>,
    tickets: std::collections::HashMap<Group, Arc<CancelToken>>,
    bridge: Option<Bridge>,
    #[cfg(test)]
    mock_client: Option<Arc<Client>>,
}
impl Drop for Engine {
    fn drop(&mut self) {
        for ticket in self.tickets.values() {
            ticket.cancel();
        }
    }
}
#[derive(Default)]
pub(super) struct Runtime(Option<Engine>);

impl Online {
    pub fn start(&mut self, dir: PathBuf) {
        let Some(exe) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("coda-bridge.exe")))
        else {
            self.status = "无法定位插件服务".into();
            return;
        };
        self.launch(exe, dir);
    }

    pub(super) fn launch(&mut self, exe: PathBuf, dir: PathBuf) {
        if self.runtime.0.is_some() {
            return;
        }
        self.status = "正在启动插件服务…".into();
        self.root = dir.clone();
        self.start_disk_cache_index();
        let (tx, rx) = mpsc::sync_channel(128);
        let start = || -> Result<Engine> {
            // 精简常驻 bridge-worker 总数至 16 条（浏览2/播放4/变更1/图片4/高优图2/搜索评论音质2/歌词1），登录按需拉起。
            let pools = [
                pool(2, 64)?,
                pool(4, 24)?,
                pool(1, 16)?,
                pool(4, 96)?,
                pool(2, 16)?,
                pool(2, 32)?,
                pool(1, 16)?,
            ];
            let ready = tx.clone();
            let program = exe.clone();
            thread::Builder::new()
                .name("native-bridge".into())
                .spawn(move || {
                    let _ = ready.send(Event::Ready(Bridge::launch(&exe, &dir)));
                    crate::window_loop::notify_async_ready();
                })
                .map_err(|_| "无法启动后台服务")?;
            Ok(Engine {
                exe: program, tx, rx, pools, pending: 1, starting: true, images: 0, logins: 0,
                group_pending: Default::default(), group_gen: Default::default(),
                tickets: Default::default(), bridge: None,
                #[cfg(test)]
                mock_client: None,
            })
        };
        match start() {
            Ok(engine) => self.runtime.0 = Some(engine),
            Err(e) => self.status = e.into(),
        }
    }

    pub(super) fn is_starting(&self) -> bool {
        self.runtime.0.as_ref().is_some_and(|e| e.starting)
    }

    pub(super) fn group_active(&self, group: Group) -> bool {
        self.runtime
            .0
            .as_ref()
            .and_then(|e| e.group_pending.get(&group))
            .copied()
            .unwrap_or(0)
            > 0
    }

    pub fn loading_images(&self) -> bool {
        self.runtime.0.as_ref().is_some_and(|e| e.images > 0)
    }

    pub fn busy(&self) -> bool {
        self.runtime.0.as_ref().is_some_and(|e| e.pending > 0)
    }

    #[cfg(test)]
    pub(super) fn inject_group_pending(&mut self, group: Group, count: usize) {
        if self.runtime.0.is_none() {
            let (tx, rx) = mpsc::sync_channel(4);
            let pools = std::array::from_fn(|_| mpsc::sync_channel(1).0);
            self.runtime.0 = Some(Engine {
                exe: PathBuf::new(), tx, rx, pools, pending: 0, starting: false, images: 0,
                logins: 0, group_pending: Default::default(), group_gen: Default::default(),
                tickets: Default::default(), bridge: None, mock_client: None,
            });
        }
        if let Some(e) = self.runtime.0.as_mut() {
            let prev = e.group_pending.insert(group, count).unwrap_or(0);
            e.pending = e.pending.saturating_sub(prev) + count;
        }
    }

    #[cfg(test)]
    pub(super) fn verify_isolation(&self) {
        let bridge = self.runtime.0.as_ref().unwrap().bridge.as_ref().unwrap();
        assert!(bridge.process.assigned(&bridge._job));
        let stranger = Client::new(
            bridge.client.port,
            Arc::new(AtomicBool::new(true)),
            "0".repeat(64),
        );
        assert!(stranger.get("/api/plugins").is_err());
    }

    #[cfg(test)]
    pub(super) fn stop_isolated_child(&mut self) {
        let child = &mut self
            .runtime
            .0
            .as_mut()
            .unwrap()
            .bridge
            .as_mut()
            .unwrap()
            .process;
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[cfg(test)]
    pub(super) fn attach_mock_client(&mut self, port: u16, root: PathBuf, session: String) {
        let (tx, rx) = mpsc::sync_channel(64);
        let pools = std::array::from_fn(|_| pool(1, 16).unwrap());
        let client = Arc::new(Client::new(port, Arc::new(AtomicBool::new(true)), session));
        self.root = root;
        self.ready = true;
        self.runtime.0 = Some(Engine {
            exe: PathBuf::new(), tx, rx, pools, pending: 0, starting: false, images: 0, logins: 0,
            group_pending: Default::default(), group_gen: Default::default(),
            tickets: Default::default(), bridge: None, mock_client: Some(client),
        });
        self.release.schedule_startup_check();
    }

    #[cfg(test)]
    pub(super) fn simulate_disconnect(&mut self) { self.disconnect(); }

    fn disconnect(&mut self) {
        self.runtime.0 = None;
        for p in self.plugins.iter().filter(|p| p.enabled && !p.lx) {
            if !self.suspended.contains(&p.id) && !self.invalidated.contains(&p.id) {
                self.suspended.push(p.id.clone());
            }
        }
        self.proxy.busy = false;
        self.proxy.probes.clear();
        self.proxy.message = "插件服务已断开，请刷新配置".into();
        *self = Self {
            root: std::mem::take(&mut self.root),
            selected: std::mem::take(&mut self.selected),
            plugins: std::mem::take(&mut self.plugins),
            catalog: std::mem::take(&mut self.catalog),
            accepted: self.accepted,
            hub: std::mem::take(&mut self.hub),
            proxy: std::mem::take(&mut self.proxy),
            release: self.release.after_disconnect(),
            last_restart: self.last_restart,
            invalidated: std::mem::take(&mut self.invalidated),
            suspended: std::mem::take(&mut self.suspended),
            status: "插件服务已退出，请点击刷新重新连接。本地曲库仍可用".into(),
            ..Default::default()
        };
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = self.poll_disk_index();
        if self
            .runtime
            .0
            .as_mut()
            .and_then(|e| e.bridge.as_mut())
            .is_some_and(|b| !b.alive())
        {
            let exe = self.runtime.0.as_ref().map(|e| e.exe.clone());
            crate::diag_log::log_warn("bridge", "coda-bridge process exited unexpectedly");
            self.disconnect();
            if let Some(program) = exe.filter(|_| {
                self.last_restart
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(60))
            }) {
                // 仅对已成功启动过的子进程自动重连一次，连续崩溃等待用户主动刷新。
                crate::diag_log::log_info("bridge", "auto-restarting coda-bridge");
                self.last_restart = Some(Instant::now());
                self.launch(program, self.root.clone());
            }
            return true;
        }
        for _ in 0..48 {
            let Some(engine) = self.runtime.0.as_mut() else {
                break;
            };
            let Ok(event) = engine.rx.try_recv() else {
                break;
            };
            changed = true;
            match event {
                Event::Ready(result) => {
                    engine.pending -= 1;
                    engine.starting = false;
                    match result {
                        Ok(bridge) => {
                            self.paged = bridge.paged;
                            engine.bridge = Some(bridge);
                            self.ready = true;
                            self.status = "插件服务已就绪".into();
                            if self.updates.next_check.is_none() {
                                self.updates.next_check =
                                    Some(Instant::now() + super::updates::STARTUP_CHECK_DELAY);
                            }
                            self.release.schedule_startup_check();
                            if std::mem::take(&mut self.retry_catalog) {
                                self.refresh();
                            } else {
                                self.sync_plugins();
                            }
                        }
                        Err(e) => {
                            crate::diag_log::log_error("bridge", &format!("launch failed: {e}"));
                            self.runtime.0 = None;
                            self.status = e.into();
                        }
                    }
                }
                Event::Data(ticket, f) if ticket.is_active() => f(self),
                Event::Data(_, _) => (),
                Event::Done(group, generation) => {
                    engine.pending -= 1;
                    if group == Group::Login {
                        engine.logins -= 1;
                    }
                    if matches!(group, Group::Image | Group::PriorityImage) {
                        engine.images -= 1;
                    }
                    if engine.group_gen.get(&group).copied().unwrap_or(0) == generation {
                        if let Some(count) = engine.group_pending.get_mut(&group) {
                            *count = count.saturating_sub(1);
                        }
                    }
                }
            }
        }
        changed
    }
    pub(super) fn cancel(&mut self, group: Group) {
        if let Some(engine) = self.runtime.0.as_mut() {
            let next = engine.group_gen.entry(group).or_default();
            *next = next.wrapping_add(1);
            engine.group_pending.insert(group, 0);
            if let Some(ticket) = engine.tickets.remove(&group) {
                ticket.cancel();
            }
        }
    }
    pub(crate) fn submit(
        &mut self,
        group: Group,
        work: impl FnOnce(&Task) -> Result<()> + Send + 'static,
    ) -> bool {
        let Some(engine) = self.runtime.0.as_mut() else {
            return false;
        };
        let client = engine.bridge.as_ref().map(|b| &b.client);
        #[cfg(test)]
        let client = client.or(engine.mock_client.as_ref());
        let Some(client) = client else { return false; };
        let generation = engine.group_gen.get(&group).copied().unwrap_or(0);
        let ticket = engine.tickets.entry(group).or_default().clone();
        let task = Task {
            http: client.with_cancel(ticket.clone()),
            ticket,
            tx: engine.tx.clone(),
        };
        if group == Group::Prefetch {
            return engine.pools[0].try_send(Box::new(move || {
                if task.active() { let _ = work(&task); }
            })).is_ok();
        }
        let job = Box::new(move || {
            if task.active() {
                if let Err(e) = work(&task) {
                    let _ = task.deliver(move |o| o.status = e.to_string());
                }
            }
            let _ = task.tx.send(Event::Done(group, generation));
            crate::window_loop::notify_async_ready();
        });
        if group == Group::Login {
            // 用户授权按需启动独立短生命周期线程，不常驻占位且与变更通道完全隔离。
            if engine.logins >= 4
                || thread::Builder::new()
                    .name("bridge-login".into())
                    .spawn(job)
                    .is_err()
            {
                self.status = "当前登录任务较多，请稍后重试".into();
                return false;
            }
        } else {
            let lane = match group {
                Group::Playback => 1,
                Group::Mutation | Group::PostComment => 2,
                Group::Image => 3,
                Group::PriorityImage => 4,
                // 搜索、详情、评论与音质查询使用独立交互通道，不被后台首页/资料库拖慢。
                Group::Search | Group::Comments | Group::Qualities => 5,
                // 歌词解析独立于起播通道，切歌时永不阻塞音频地址解析。
                Group::Lyrics => 6,
                _ => 0,
            };
            if engine.pools[lane].try_send(job).is_err() {
                if !matches!(group, Group::Image | Group::PriorityImage) {
                    self.status = "当前任务较多，请稍后重试".into();
                }
                return false;
            }
        }
        engine.pending += 1;
        *engine.group_pending.entry(group).or_default() += 1;
        if group == Group::Login {
            engine.logins += 1;
        }
        if matches!(group, Group::Image | Group::PriorityImage) {
            engine.images += 1;
        }
        true
    }
}

#[cfg(test)]
pub(super) fn check_job_close(exe: &Path, dir: &Path) {
    for instant in [true, false] {
        let job = job_object().unwrap();
        let session = "e".repeat(64);
        let (process, mut stdout) = super::process::launch(exe, dir, &session, &job).unwrap();
        assert!(process.assigned(&job));
        if !instant {
            let mut line = String::new();
            BufReader::new(&mut stdout).read_line(&mut line).unwrap();
            assert!(line.starts_with("CODA_BRIDGE_READY "));
        }
        assert!(process.active());
        drop(job);
        process.wait().unwrap();
        assert!(!process.active());
    }
}
