// 在新建临时目录中启动真实 Bridge，仅安装本地自制的离线元数据插件。
pub(crate) mod platform_ui;
pub(crate) mod lx;
mod queue_data;
use super::*;
use serde_json::json;
use std::{
    fs,
    time::{Duration, Instant},
};

pub(crate) fn drain(o: &mut Online) {
    let start = Instant::now();
    while o.busy() {
        assert!(start.elapsed() < Duration::from_secs(25), "{}", o.status);
        o.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn fixture(qr: bool) -> Vec<u8> {
    fixture_channels(qr, false)
}
fn fixture_channels(qr: bool, multi: bool) -> Vec<u8> {
    let manifest = json!({"coda":1,"id":"test-package","name":"离线测试","version":"1.0.0",
    "main":"index.js","sources":[{"id":"lab-source","name":"离线测试",
    "profile":{"supportsQualitySwitch":true,"qualities":[
        {"id":"master","label":"母带","requiresVip":true},
        {"id":"studio","label":"录音室","requiresVip":true},
        {"id":"hd","label":"高清","requiresVip":true},
        {"id":"plus","label":"增强"},
        {"id":"preview","label":"试听"},
        {"id":"basic","label":"标准"}
    ]}}]})
    .to_string();
    let script = r#"
module.exports.activate = c => {
  const example = { id: 'first', title: '离线测试', artists: [{name: '测试'}], durationMs: 1001 };
  c.sources.register({
    id: 'lab-source',
    capabilities: {
      'recommendations@1': {
        getRecommendations: () => ({songs:[example], playlists:[{id:'list', title:'歌单'}]})
      },
      'search@1': { searchSongs: keyword => ({items:[{...example, title:keyword}], total:1}) },
      'catalog@1': { getPlaylistDetail: info => ({id:info.id, songs:[example]}) },
      'coda.comments@1': { getComments: () => ({comments:[{content:'测试评论'}]}) },
      'lyrics@1': { getLyrics: () => ({lrc:'[00:00]测试行', translation:'[00:00]测试译文'}) },
      'playback.audio@1': {
        getAudioSource: (song, quality) => {
          if (quality === 'plus') return {unavailable:true,reason:'vip_required'};
          if (quality === 'preview') return {url:'https://example.invalid/sample',quality,isTrial:true};
          return {url:'https://example.invalid/test',quality};
        }
      },
      'auth@1': {
        webLoginAuthorizeUrl: 'https://example.invalid/auth',
        validate: () => false,
        restoreSession: () => false
      }
    }
  });
};
"#;
    let script = if qr {
        script.replace("webLoginAuthorizeUrl: 'https://example.invalid/auth',",
            "createQr:()=>({key:'demo',url:'https://example.invalid/demo'}),checkLogin:()=>({status:'waiting'}),cancelQr:()=>true,")
            .replace("restoreSession: () => false", "logout: () => true")
    } else {
        script.to_string()
    };
    let script = if multi {
        script.replace("createQr:()=>", "qrChannels:[{id:'one',label:'移动端扫码'},{id:'two',label:'桌面端扫码'}],passwordLogin:()=>({ok:false}),createQr:()=>")
    } else {
        script
    };
    zip(&[
        ("plugin.json", manifest.as_bytes()),
        ("index.js", script.as_bytes()),
    ])
}

// 测试仅需两个不压缩的 ZIP 条目，避免把打包器引入客户端。
pub(crate) fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb88320 & (crc & 1).wrapping_neg());
            }
        }
        !crc
    }
    let mut buffer = Vec::new();
    let mut central = Vec::new();
    for &(name, data) in files {
        let offset = buffer.len() as u32;
        let size = data.len() as u32;
        let mut fields = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        for value in [crc(data), size, size] {
            fields.extend(value.to_le_bytes());
        }
        fields.extend((name.len() as u16).to_le_bytes());
        fields.extend([0; 2]);
        buffer.extend(*b"PK\x03\x04");
        buffer.extend(&fields);
        buffer.extend(name.as_bytes());
        buffer.extend(data);
        central.extend(*b"PK\x01\x02\x14\x00");
        central.extend(fields);
        central.extend([0; 10]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let offset = buffer.len() as u32;
    let size = central.len() as u32;
    buffer.extend(central);
    buffer.extend(*b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        buffer.extend((files.len() as u16).to_le_bytes());
    }
    buffer.extend(size.to_le_bytes());
    buffer.extend(offset.to_le_bytes());
    buffer.extend([0; 2]);
    buffer
}

pub(crate) struct TempDir(pub(crate) PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

#[test]
#[ignore = "需要本机随附的 Bridge，只检查虚构元数据和代理票据，不读取或播放音频"]
fn isolated_offline_plugin_lifecycle() {
    let exe = PathBuf::from(
        std::env::var_os("TEST_LAB_BRIDGE").expect("请提供与客户端配套构建的 Bridge"),
    );
    let temp = TempDir(std::env::temp_dir().join(format!(
        "CodaNativeLab-{}-online",
        challenge::nonce().unwrap()
    )));
    fs::create_dir(&temp.0).unwrap();
    let mut o = Online::default();
    o.launch(exe.clone(), temp.0.clone());
    drain(&mut o);
    assert!(o.ready, "{}", o.status);
    assert!(o.plugins.is_empty());
    o.verify_isolation();
    // 用可释放的授权等待模拟用户没有关闭登录窗，确认代理与插件变更仍能独立完成。
    let (unblock, wait) = std::sync::mpsc::channel();
    let (notify, received) = std::sync::mpsc::channel();
    assert!(o.submit(engine::Group::Login, move |_| {
        let _ = wait.recv_timeout(Duration::from_secs(5));
        Ok(())
    }));
    assert!(o.submit(engine::Group::Mutation, move |_| {
        let _ = notify.send(());
        Ok(())
    }));
    received.recv_timeout(Duration::from_secs(2)).unwrap();
    unblock.send(()).unwrap();
    drain(&mut o);
    let mut second = Online::default();
    second.launch(exe, temp.0.clone());
    drain(&mut second);
    assert!(!second.ready);
    let path = temp.0.join("fixture.codaplugin");
    fs::write(&path, fixture(false)).unwrap();
    o.accept();
    o.import(path.clone());
    drain(&mut o);
    assert!(o.accepted, "{}", o.status);
    assert_eq!(o.plugins.len(), 1, "{}", o.status);
    assert_eq!(o.plugins[0].id, "lab-source");
    assert_eq!(o.plugins[0].levels.len(), 6);
    assert!(o.plugins[0].can_login, "{}", o.status);
    assert_eq!(o.recommend.len(), 1, "{}", o.status);
    assert_eq!(o.shelves.len(), 1);
    o.select(Some(0));
    o.search("旧结果");
    o.search("新结果");
    drain(&mut o);
    assert_eq!(o.songs.len(), 1, "{}", o.status);
    assert_eq!(o.songs[0].title, "新结果");
    o.selected = "different-active-filter".into();
    o.open(o.shelves[0].clone());
    drain(&mut o);
    assert_eq!(o.songs.len(), 1, "{}", o.status);
    o.selected = "lab-source".to_string();
    let song = o.songs[0].clone();
    assert_eq!(song.title, "离线测试");
    o.sync(true, vec![song.clone()]);
    drain(&mut o);
    o.sync(false, vec![]);
    drain(&mut o);
    let merged = o.snapshot.take().expect("快照读取失败");
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].id, song.id);
    assert_eq!(merged[0].source, song.source);
    o.play(song.clone(), "");
    o.cancel_playback();
    drain(&mut o);
    assert!(o.take_playback().is_none());
    assert!(o.take_lyrics().is_none());
    // 连点切回相同来源、相同曲目时，旧请求即使已入队也不得覆盖最后一次点播。
    let mut old = song.clone();
    old.title = "已取消的点播".into();
    o.play(old, "");
    o.play(song.clone(), "");
    o.comments(song, true);
    drain(&mut o);
    let mut p = o.take_playback().unwrap_or_else(|| panic!("{}", o.status));
    o.activate_playback(&mut p);
    assert_eq!(p.song.title, "离线测试");
    assert_eq!(o.current_quality_id, "basic");
    assert!(p.url.starts_with("http://127.0.0.1:"));
    assert!(p.url.contains("/api/proxy/audio?ticket="));
    assert!(p.lrc.contains("测试译文"));
    assert_eq!(o.comments.len(), 1);
    assert!(o.comments[0].body.contains("测试评论"));
    o.toggle(0);
    drain(&mut o);
    assert!(!o.plugins[0].enabled, "{}", o.status);
    assert!(o.recommend.is_empty());
    o.toggle(0);
    drain(&mut o);
    assert!(o.plugins[0].enabled);
    o.uninstall(0);
    drain(&mut o);
    assert!(o.plugins.is_empty(), "{}", o.status);
    fs::write(&path, fixture(true)).unwrap();
    o.import(path);
    drain(&mut o);
    assert!(o.plugins[0].can_login && o.plugins[0].auth_hint() == "扫码登录");
    o.login(0, false);
    let start = Instant::now();
    while o.qr.is_none() && o.busy() && start.elapsed() < Duration::from_secs(5) {
        o.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    let qr =
        o.qr.as_ref()
            .unwrap_or_else(|| panic!("{}", o.status))
            .1
            .clone();
    assert!(fs::read(&qr).unwrap().starts_with(b"\x89PNG"));
    let first = o.qr.as_ref().unwrap().0;
    o.refresh_qr(first + 1);
    assert!(!o.refreshing_qr());
    o.refresh_qr(first);
    assert!(o.refreshing_qr());
    let t = Instant::now();
    while o.refreshing_qr() && t.elapsed() < Duration::from_secs(5) {
        o.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    let (next, new_path) = o.qr.clone().expect("刷新扫码登录");
    assert_ne!(next, first);
    assert!(!qr.exists() && new_path.exists());
    o.cancel_login();
    drain(&mut o);
    assert!(!new_path.exists());
    assert!(!qr.exists());
    assert!(!o.plugins[0].logged_in);
}
#[test]
fn upgrade_disable_and_session_renewal_never_trigger_persistent_purge() {
    let mut online = Online::default();
    let base = Plugin {
        id: "source".into(),
        package: "pkg".into(),
        enabled: true,
        version: "1".into(),
        ..Default::default()
    };
    let profile = |stamp| {
        json!({"platforms":[{
            "source":{"id":"source","pluginId":"pkg"},
            "auth":{"loggedIn":true,"profile":{"id":"one","nickname":"样本"},"updatedAt":stamp}
        }]})
    };
    online.replace_plugins(vec![base.clone()]);
    online.replace_accounts(&profile(1));
    online.replace_accounts(&json!({"platforms":[]}));
    assert_eq!(online.plugins[0].nickname, "样本");
    online.replace_accounts(&profile(2));
    assert_eq!(online.take_suspended_source().as_deref(), Some("source"));
    let mut v2 = base;
    v2.version = "2".into();
    online.replace_plugins(vec![v2.clone()]);
    assert_eq!(online.plugins[0].nickname, "样本");
    assert_eq!(online.take_suspended_source().as_deref(), Some("source"));
    v2.enabled = false;
    online.replace_plugins(vec![v2.clone()]);
    assert!(online.plugins[0].nickname.is_empty());
    assert_eq!(online.take_suspended_source().as_deref(), Some("source"));
    v2.enabled = true;
    online.replace_plugins(vec![v2]);
    online.replace_accounts(&profile(2));
    assert_eq!(online.plugins[0].nickname, "样本");
    assert!(online.take_invalidated_source().is_none());
}

fn auth_fixture() -> Vec<u8> {
    let manifest = json!({"coda":1,"id":"dummy-auth","name":"认证模拟","version":"1.0.0",
        "main":"index.js","sources":[{"id":"simulation","name":"模拟源"}]})
    .to_string();
    let code = r#"
module.exports.activate = c => {
  let sent = false;
  let starred = false;
  function requireMock(ok) { if (!ok) throw new Error('模拟输入不一致'); }
  function result() { return {ok:true,credentials:{cookie:'dummy-test'}}; }
  c.sources.register({id:'simulation',capabilities:{
    'library@1':{
      getUserPlaylists:()=>[],
      setLiked(song, liked) {
        if (song.id === 'unsupported') return {supported:false};
        if (song.id === 'reject') return {ok:false,message:'拒绝写入'};
        requireMock(song.id === 'ok' && typeof liked === 'boolean');
        if (starred === liked) return {ok:false,message:'重复写入'};
        starred = liked;
        return {ok:true};
      },
      getLikedSongsPage(offset, limit) {
        const total=1051;
        const count=Math.min(47,limit,total-offset);
        const items=Array.from({length:count},(_,i)=>({id:'test-'+(offset+i),title:'模拟歌曲 '+(offset+i)}));
        return {items,offset,limit,total,nextOffset:offset+count,hasMore:offset+count<total};
      }
    },
    'coda.comments@1': {
      getComments: () => ({items: [], total: 0}),
      postComment: ({trackId, content}) => ({id:trackId, content, user:{nickname:'虚构用户'}, time:1})
    },
    'auth@1':{
      detectLocalAccounts:()=>({supported:true,protocolAvailable:true,sessionToken:'temporary',accounts:[{uin:'11111',nickname:'甲'},{uin:'22222',nickname:'乙'}]}),
      localQuickLogin:request=>{requireMock(request.uin==='22222'&&request.sessionToken==='temporary');return result();},
      qrChannels:[{id:'first',label:'一'},{id:'second',label:'二'}],
      createQr: channel => {
        requireMock(channel === 'second');
        return {key:'second-only',url:'https://example.invalid/test'};
      },
      checkLogin: key => { requireMock(key === 'second-only');return {status:'confirmed',...result()}; },
      cancelQr: () => true,
      sendSmsCode: request => {
        requireMock(request.phone==='13800000000' && request.countryCode==='86');
        sent = true;
        return {ok:true};
      },
      smsLogin: request => {
        requireMock(sent && request.code==='1234' && request.phone==='13800000000' && request.countryCode==='86');
        return result();
      },
      passwordLogin: request => {
        requireMock(request.phone==='test' && request.password===' synthetic ' && request.countryCode==='1');
        return result();
      },
      validate: creds => creds.cookie==='dummy-test',
      restoreSession: creds => creds.cookie==='dummy-test',
      getProfile: creds => creds.cookie==='dummy-test' ? {id:'local-1',nickname:'虚构用户',avatarUrl:'https://images.example.test/avatar'} : null,
      getMembership: () => ({label:'模拟会员',isVip:true}),
      logout: () => true
  }}});
};
"#;
    zip(&[
        ("plugin.json", manifest.as_bytes()),
        ("index.js", code.as_bytes()),
    ])
}

#[test]
#[ignore = "需要独立 Bridge，全部响应来自自制插件，无联网、短信、账户或音频访问"]
fn simulated_login_methods_and_interrupted_bridge() {
    use crate::signin::{Input, Method};
    let exe = PathBuf::from(
        std::env::var_os("TEST_LAB_BRIDGE").expect("请提供与客户端配套构建的 Bridge"),
    );
    let temp = TempDir(std::env::temp_dir().join(format!(
        "CodaNativeLab-{}-login",
        challenge::nonce().unwrap()
    )));
    fs::create_dir(&temp.0).unwrap();
    let mut o = Online::default();
    o.launch(exe, temp.0.clone());
    drain(&mut o);
    assert!(o.ready, "{}", o.status);
    let path = temp.0.join("fake.codaplugin");
    fs::write(&path, auth_fixture()).unwrap();
    o.accept();
    o.import(path);
    drain(&mut o);
    assert_eq!(o.plugins.len(), 1, "{}", o.status);
    assert_eq!(
        o.plugins[0].auth_hint(),
        "扫码 · 一 / 扫码 · 二 / 本机快捷登录 / 短信验证 / 账号密码 / 手动凭据"
    );
    let song = Song { source: "simulation".into(), id: "一 首".into(), ..Default::default() };
    o.comments(song.clone(), false);
    drain(&mut o);
    assert!(o.composer.writable);
    o.composer.draft = "第一条评论".into();
    o.post_comment(&song);
    drain(&mut o);
    assert_eq!(o.composer.error, Some("请先登录该平台账号后再发表评论"));
    assert!(o.comments.is_empty());
    for method in [
        Method::Local,
        Method::Sms,
        Method::Password,
        Method::Manual,
        Method::Qr("second".into(), "二".into()),
    ] {
        let p = o.plugins[0].clone();
        assert!(!p.logged_in);
        let dir = temp.0.join("login");
        assert!(o.submit(engine::Group::Login, move |task| {
            let make = |send_sms: bool, account: &str, secret: &str, code: &str| Input {
                method: method.clone(),
                send_sms,
                account: account.into(),
                secret: secret.into(),
                country: code.into(),
                pending_token: String::new(),
                two_factor_send: None,
            };
            match &method {
                Method::Local => access::local_login(task, &p, |methods| {
                    assert_eq!(methods.len(), 2);
                    assert!(!methods[1].label().contains("temporary"));
                    Ok(1)
                })?,
                Method::Sms => {
                    access::submit(task, &p, make(true, "13800000000", "", "86"))?;
                    access::submit(task, &p, make(false, "13800000000", "1234", "86"))?;
                }
                Method::Password => {
                    access::submit(task, &p, make(false, "test", " synthetic ", "1"))?
                }
                Method::Manual => access::submit(task, &p, make(false, "", "dummy-test", ""))?,
                Method::Qr(channel, _) => qr::login(task, &dir, &p, channel)?,
                _ => unreachable!(),
            }
            task.deliver(|o| {
                o.qr = None;
                o.qr_file = None;
                o.sync_plugins();
            })
        }));
        drain(&mut o);
        assert!(o.plugins[0].logged_in, "{}", o.status);
        assert_eq!(o.plugins[0].nickname, "虚构用户");
        assert_eq!(o.plugins[0].membership, "模拟会员");
        assert!(o.plugins[0].vip, "标准会员布尔声明应完整传递到客户端");
        assert_eq!(o.plugins[0].avatar, "https://images.example.test/avatar");
        assert!(o.take_invalidated_source().is_none());
        if o.last_restart.is_none() {
            o.comments(song.clone(), true);
            drain(&mut o);
            o.composer.draft = "第一条评论".into();
            o.post_comment(&song);
            o.post_comment(&song);
            drain(&mut o);
            assert_eq!(o.comment_total, 1, "{:?}", o.composer.error);
            assert_eq!(o.comments[0].body, "第一条评论");
            assert!(o.composer.draft.is_empty());
            // 聚合排序接口在桥接侧按插件 47 条不规则页长拉齐全量 1051 首，再按统一页长 50 稳定切片返回。
            o.load_first_likes();
            drain(&mut o);
            let first = o.take_likes().unwrap();
            assert!(o.likes.server_sorted);
            assert_eq!(first.len(), 50);
            assert_eq!(first[0].id, "test-0");
            assert_eq!(first[49].id, "test-49");
            assert_eq!(o.likes_count(first.len()), 1051);
            assert!(o.take_likes().is_none());
            o.more_likes();
            drain(&mut o);
            let next = o.take_likes().unwrap();
            assert_eq!(next[0].id, "test-50");
            assert_eq!(next.len(), 50);
            assert_eq!(next[49].id, "test-99");
            o.sync_likes();
            drain(&mut o);
            let mut ids = Vec::new();
            while let Some(page) = o.take_likes() {
                ids.extend(page.into_iter().map(|song| song.id));
            }
            assert_eq!(ids.len(), 1051, "{} {}", o.likes.message, o.status);
            assert!(ids
                .iter()
                .enumerate()
                .all(|(i, id)| *id == format!("test-{i}")));
            o.stop_isolated_child();
            assert!(o.poll());
            assert_eq!(o.plugins[0].nickname, "虚构用户");
            assert!(o.take_invalidated_source().is_none());
            assert_eq!(o.take_suspended_source().as_deref(), Some("simulation"));
            drain(&mut o);
            assert!(o.ready && o.plugins[0].logged_in, "{}", o.status);
            assert!(o.take_invalidated_source().is_none());
        }
        o.logout(0);
        drain(&mut o);
        assert!(!o.plugins[0].logged_in);
        assert!(
            o.plugins[0].nickname.is_empty()
                && o.plugins[0].avatar.is_empty()
                && o.plugins[0].membership.is_empty()
        );
        assert_eq!(o.take_invalidated_source().as_deref(), Some("simulation"));
    }
    o.stop_isolated_child();
    assert!(o.poll());
    assert!(!o.ready && !o.busy());
    assert!(o.take_invalidated_source().is_none());
}

#[test]
#[ignore = "需要配套的本机 Bridge，验证退出作业时自动回收，无需杀进程"]
fn close_idle_job_reclaims_child() {
    let exe = PathBuf::from(std::env::var_os("TEST_LAB_BRIDGE").unwrap());
    let temp =
        TempDir(std::env::temp_dir().join(format!("Coda-Job-{}", challenge::nonce().unwrap())));
    fs::create_dir(&temp.0).unwrap();
    engine::check_job_close(&exe, &temp.0);
}

#[test]
fn foreground_loading_scopes_top_bar_away_from_background_discovery_and_images() {
    use crate::model::Page;
    use engine::Group;

    let mut o = Online::default();
    // 后台专辑墙发现、封面下载、定时检查更新等均属于 wake bookkeeping，不得驱动搜索页顶栏进度条。
    o.inject_group_pending(Group::Discovery, 2);
    o.inject_group_pending(Group::Image, 4);
    o.inject_group_pending(Group::Hub, 1);
    o.inject_group_pending(Group::Update, 1);
    assert!(o.busy());
    assert!(!o.loading_foreground(Page::Search, false, false));
    assert!(!o.loading_foreground(Page::Search, false, true));
    assert!(!o.loading_foreground(Page::Wall, false, true));
    assert!(!o.loading_foreground(Page::Home, false, true));
    assert!(o.loading_wall());

    // 仅当用户在搜索页发起真实在线搜索（Group::Search）时才驱动搜索页顶栏加载条。
    o.inject_group_pending(Group::Search, 1);
    assert!(o.loading_foreground(Page::Search, false, false));
    assert!(!o.loading_foreground(Page::Search, true, false));
    assert!(!o.loading_foreground(Page::Search, false, true));
    assert!(!o.loading_foreground(Page::Home, false, false));

    // 取消搜索后即使旧工作线程尚未返回 Done，前台加载状态也应立即归零。
    o.cancel(Group::Search);
    assert!(!o.loading_foreground(Page::Search, false, false));
    assert!(o.busy());
}
