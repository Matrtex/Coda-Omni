// 自制只提供元数据的插件和异步注册脚本，验证独立 Bridge 内的 LX 解析与重启。
use super::*;

pub(super) const SCRIPT: &str = r#"/**
 * @name 星河测试音源
 * @version 1.2.0
 */
const lx = globalThis.lx;
const { EVENT_NAMES, on, send } = lx;
if (lx.env !== 'desktop' || lx.version !== '2.0.0') throw Error();
on(EVENT_NAMES.request, async ({source, action, info}) => {
  const m = info.musicInfo;
  if (source !== 'lab' || action !== 'musicUrl' || m.songmid !== 'mock-mid' ||
      m.name !== '离线测试' || m.interval !== 16 || m.token || m.headers || m.cookie) throw Error();
  const url = 'http://audio.invalid/111102030405060708090a0b0c0d0e0f.wav';
  if (info.type === 'flac') return {url};
  if (info.type === '128k') return url;
  throw Error();
});
setTimeout(() => send(EVENT_NAMES.inited, {sources: {
  lab: {type:'music', actions:['musicUrl'], qualitys:['128k','flac']},
  unsupported: {type:'music', actions:['pic'], qualitys:['320k']}
}}), 10);
"#;

pub(super) fn metadata() -> Vec<u8> {
    let manifest =
        json!({"coda":1,"id":"metadata","name":"离线曲库","version":"1.0.0","main":"index.js",
        "sources":[{"id":"library","name":"离线曲库"}]})
        .to_string();
    let js = r#"module.exports.activate = c => c.sources.register({
      id: 'library', capabilities: {'search@1': {searchSongs: () => ({items:[
        {id:'1',title:'离线测试',artists:['测试'],durationMs:16000,
         data:{lxSource:'lab',songmid:'mock-mid',token:'private',headers:{},cookie:'private'}}
      ], total:1})}}
    });"#;
    zip(&[
        ("plugin.json", manifest.as_bytes()),
        ("index.js", js.as_bytes()),
    ])
}

pub(crate) fn setup(proxy: Option<u16>) -> (TempDir, Online) {
    let temp =
        TempDir(std::env::temp_dir().join(format!("Coda-LX-{}", challenge::nonce().unwrap())));
    fs::create_dir(&temp.0).unwrap();
    if let Some(port) = proxy {
        let data = temp.0.join(crate::product::BRIDGE_DATA);
        fs::create_dir(&data).unwrap();
        fs::write(
            data.join("network-proxy.json"),
            json!({"mode":"custom","host":"127.0.0.1","port":port,"scope":"global"}).to_string(),
        )
        .unwrap();
    }
    let mut o = Online::default();
    restart(&mut o, &temp);
    o.accept();
    let plugin = temp.0.join("metadata.codaplugin");
    fs::write(&plugin, metadata()).unwrap();
    o.import(plugin);
    let path = temp.0.join("test.JS");
    fs::write(&path, SCRIPT).unwrap();
    if let Ok(url) = std::env::var("TEST_LAB_LX_URL") {
        o.import_lx_url(&url);
    } else {
        o.import(path);
    }
    drain(&mut o);
    assert_eq!(o.plugins.len(), 2, "{} / {}", o.status, o.lx_status);
    assert_eq!(o.plugins[1].description, "已启用 · lab");
    (temp, o)
}

fn restart(o: &mut Online, temp: &TempDir) {
    if o.ready {
        o.stop_isolated_child();
        *o = Online::default();
    }
    o.launch(
        std::env::var_os("TEST_LAB_BRIDGE").unwrap().into(),
        temp.0.clone(),
    );
    drain(o);
    assert!(o.ready, "{}", o.status);
}

#[test]
#[ignore = "需要配套 Bridge，使用临时目录与离线元数据插件"]
fn lx_lifecycle_and_quality() {
    let (temp, mut o) = setup(None);
    let id = o.plugins[1].id.clone();
    o.import(temp.0.join("test.JS"));
    drain(&mut o);
    assert_eq!(o.plugins.len(), 2);
    restart(&mut o, &temp);
    assert_eq!(o.plugins[1].id, id);
    assert!(o.plugins[1].enabled);
    o.search("离线测试");
    drain(&mut o);
    let song = o.songs[0].clone();
    o.play(song.clone(), "");
    drain(&mut o);
    let mut playback = o.take_playback().expect("自动选档");
    assert!(playback.lx && playback.url.contains("/api/proxy/audio?ticket="));
    assert_eq!(playback.quality, "lossless");
    o.activate_playback(&mut playback);
    o.refresh_qualities(song.clone());
    drain(&mut o);
    assert_eq!(o.qualities, ["lossless", "standard"]);
    o.resolve_song(song.clone(), "standard", true);
    drain(&mut o);
    assert_eq!(o.take_playback().unwrap().quality, "standard");
    o.resolve_song(song.clone(), "hires", true);
    drain(&mut o);
    assert!(o.take_playback().is_none());
    assert!(o.take_quality_error().unwrap().contains("LX"));
    o.toggle(1);
    drain(&mut o);
    restart(&mut o, &temp);
    assert!(!o.plugins[1].enabled);
    o.play(song.clone(), "");
    drain(&mut o);
    assert!(o.take_playback().is_none());
    o.toggle(1);
    drain(&mut o);
    o.play(song, "");
    drain(&mut o);
    assert!(o.take_playback().unwrap().lx);
    o.uninstall(1);
    drain(&mut o);
    restart(&mut o, &temp);
    assert_eq!(o.plugins.len(), 1);
    assert!(!temp
        .0
        .join(crate::product::BRIDGE_DATA)
        .join("lx-sources")
        .join(format!("{id}.js"))
        .exists());
    let path = temp.0.join("bad.js");
    for (input, hint) in [
        (vec![255], "UTF-8"),
        (vec![], "2 MB"),
        (vec![1; 2097153], "2 MB"),
        (b"let = ;".to_vec(), "语法"),
        (b"throw Error('sensitive')".to_vec(), "初始化"),
    ] {
        fs::write(&path, input).unwrap();
        o.import(path.clone());
        drain(&mut o);
        assert!(
            o.lx_status.contains(hint) && !o.lx_status.contains("sensitive"),
            "{}",
            o.lx_status
        );
    }
    for url in [
        "https://127.0.0.1/bad.js?key=sensitive",
        "http://example.invalid/script.js",
        "file:///c:/bad",
    ] {
        o.import_lx_url(url);
        drain(&mut o);
        assert!(o.lx_status.contains("HTTPS") && !o.lx_status.contains("sensitive"));
    }
    assert_eq!(o.plugins.len(), 1);
}

#[test]
fn lx_errors_do_not_echo_script_or_url() {
    for error in ["语法", "保存", "下载", "初始化超时", "未知错误"] {
        let bytes = json!({"error":format!("{error} secret")}).to_string();
        let message =
            super::super::transport::map_http_error(400, "/api/lx-sources", bytes.as_bytes());
        assert!(!message.contains("secret"));
    }
}
