// 使用合成插件、临时 Bridge 和隐藏窗口，验证官网独立登录与应用授权的两条路径。
use super::*;
use crate::online::challenge::Challenge;
use crate::signin::Method;

fn login_fixture(callback: bool) -> Vec<u8> {
    let manifest = json!({
        "coda":1, "id":"mock-package", "name":"示例音乐", "main":"main.js",
        "version":if callback {"1.1.0"} else {"1.0.0"},
        "permissions":["ui.web"],"hosts":["player.example.test","login.example.test"],
        "sources":[{"id":"mock","name":"示例音乐","profile":{"playback":{
            "webPlayer":{"openOrigin":"https://player.example.test"}
        }}}]
    })
    .to_string();
    let script = r#"
module.exports.activate = c => c.sources.register({
  id:'mock', capabilities:{'auth@1':{
    webLoginUrl:'https://player.example.test/cn/login',
    webLoginAuthorizeUrl:null,
    validate: v => v.cookie === 'synthetic-test',
    restoreSession: v => v.cookie === 'synthetic-test',
    getProfile: () => ({id:'user', nickname:'离线用户'}),
    getMembership: () => ({label:'已订阅',isVip:true}),
    logout: () => true
  }}
});
"#;
    let code = if callback {
        script.replace(
            "webLoginAuthorizeUrl:null",
            "webLoginAuthorizeUrl:'https://login.example.test/grant'",
        )
    } else {
        script.to_owned()
    };
    zip(&[
        ("plugin.json", manifest.as_bytes()),
        ("main.js", code.as_bytes()),
    ])
}

#[test]
#[ignore = "需要配套 Bridge 和 D2D，使用离线插件，官网点击由测试拦截"]
fn login_site_and_callback_panels() -> WinResult<()> {
    run(|hwnd| {
        let (temp, mut m) = model();
        let path = temp.0.join("login.codaplugin");
        m.online.accept();
        fs::write(&path, login_fixture(false)).unwrap();
        m.online.import(path.clone());
        drain(&mut m.online);
        assert_eq!(
            m.online.plugins[0].methods(),
            &[Method::Manual, Method::Website]
        );
        let mut scene = Scene::new(hwnd, 1300, 840, 96)?;
        scene.frame(&mut m, None)?;
        tap(&mut m, Cmd::Auth(0));
        m.tick(0.3);
        capture(&mut scene, &mut m, "website")?;
        tap(&mut m, Cmd::OpenLoginSite);
        assert_eq!(m.shell.pending.take(), Some(Cmd::OpenLoginSite));
        m.online.open_login_site(|target| {
            assert_eq!(target, "https://player.example.test/cn/login");
            true
        });
        assert!(!m.online.plugins[0].logged_in && !m.online.plugins[0].vip);
        assert!(m.online.sign_in.as_ref().unwrap().site_opened);
        m.light = true;
        capture(&mut scene, &mut m, "website-open")?;
        tap(&mut m, Cmd::LoginMethod(None));
        scene.frame(&mut m, None)?;
        assert!(m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::LoginMethod(Some(0)))));
        tap(&mut m, Cmd::LoginMethod(Some(1)));
        m.escape();
        m.tick(0.3);
        assert!(m.online.sign_in.is_none());

        fs::write(&path, login_fixture(true)).unwrap();
        m.online.import(path);
        drain(&mut m.online);
        assert_eq!(
            m.online.plugins[0].methods(),
            &[Method::Web, Method::Manual]
        );
        m.tick(0.3);
        assert!(m.shell.panel.is_none());
        scene.frame(&mut m, None)?;
        tap(&mut m, Cmd::Auth(0));
        assert!(m.online.sign_in.is_some(), "{}", m.online.status);
        m.tick(0.3);
        capture(&mut scene, &mut m, "web-grant")?;
        let view = m.online.sign_in.as_ref().unwrap();
        assert_eq!(view.method, Some(0));
        let plugin = view.plugin.clone();
        let challenge = Challenge::new(&plugin.entry).unwrap();
        let entry = challenge.launch(&plugin.entry);
        let state = entry
            .split_once("#state=")
            .unwrap()
            .1
            .split('&')
            .next()
            .unwrap();
        let callback = format!("codaomni-auth://complete#state={state}&credential=synthetic-test");
        let result = challenge.complete(&plugin.entry, &callback, false).unwrap();
        assert!(m.online.submit(engine::Group::Login, move |task| {
            access::post(
                task,
                &plugin,
                "cookie",
                access::Body::WebGrant {
                    cookie: &result,
                    authorization_url: &plugin.entry,
                    plugin_id: &plugin.package,
                },
            )?;
            task.deliver(|o| {
                o.sign_in = None;
                o.sync_plugins();
            })
        }));
        drain(&mut m.online);
        assert!(
            m.online.plugins[0].logged_in && m.online.plugins[0].vip,
            "{}",
            m.online.status
        );
        assert_eq!(m.online.plugins[0].nickname, "离线用户");
        m.online.logout(0);
        drain(&mut m.online);
        assert!(!m.online.plugins[0].logged_in && !m.online.plugins[0].vip);
        Ok(())
    })
}
