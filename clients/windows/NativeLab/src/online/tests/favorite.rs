// 隐藏舞台点击、离线自制插件写入与异步结果回归，不打开音频设备。
use super::*;
use crate::signin::{Input, Method};

fn login() -> (TempDir, Model) {
    let (temp, mut m) = model();
    let plugin = temp.0.join("favorite.codaplugin");
    fs::write(&plugin, auth_fixture()).unwrap();
    m.online.accept();
    m.online.import(plugin);
    drain(&mut m.online);
    let p = m.online.plugins[0].clone();
    assert!(m.online.submit(engine::Group::Login, move |task| {
        access::submit(
            task,
            &p,
            Input {
                method: Method::Manual,
                secret: "dummy-test".into(),
                account: String::new(),
                country: String::new(),
                send_sms: false,
                pending_token: String::new(),
                two_factor_send: None,
            },
        )?;
        task.deliver(|o| o.sync_plugins())
    }));
    drain(&mut m.online);
    assert!(m.online.can_sync_likes(), "{}", m.online.status);
    for id in ["ok", "reject", "unsupported"] {
        m.online.songs.push(Song {
            source: "simulation".into(),
            id: id.into(),
            title: "山间来信".into(),
            artist: "云岭".into(),
            album: "离线测试".into(),
            duration: 181.,
            ..Default::default()
        });
        let i = m.prepare_remote(m.online.songs.len() - 1, false).unwrap();
        m.media.queue.push(i);
    }
    m.update_online();
    (temp, m)
}

fn settle(m: &mut Model) {
    drain(&mut m.online);
    m.update_online();
}

#[test]
fn favorite_distinguishes_logged_out_from_failed_submission() {
    let mut m = Model::new();
    m.online.songs.push(Song {
        source: "simulation".into(),
        id: "ok".into(),
        ..Default::default()
    });
    m.online.plugins.push(Plugin {
        id: "simulation".into(),
        enabled: true,
        has_library: true,
        ..Default::default()
    });
    m.command(Cmd::RemoteFavorite(0, false));
    assert_eq!(m.shell.toast, "已收藏（仅本地）");
    assert!(m.favorite_checked(0));
    m.online.plugins[0].logged_in = true;
    for ready in [false, true] {
        m.online.ready = ready;
        m.command(Cmd::Favorite(0));
        assert!(m.favorite_checked(0));
        assert_eq!(m.shell.toast, "云端取消失败，已保留收藏");
    }
    assert!(!m.playing());
}

#[test]
#[ignore = "需要配套 Bridge，仅加载临时目录内的合成收藏插件"]
fn favorite_serializes_repeated_clicks_and_ignores_stale_notices() {
    let (_temp, mut m) = login();
    m.command(Cmd::Favorite(0));
    m.command(Cmd::Favorite(0));
    assert!(!m.favorite_checked(0));
    settle(&mut m);
    assert_eq!(m.shell.toast, "正在取消收藏…");
    assert!(!m.favorite_checked(0));
    settle(&mut m);
    assert!(!m.media.favorites.contains(&0));
    assert_eq!(m.shell.toast, "已取消收藏，已同步到云端");

    for _ in 0..3 {
        m.command(Cmd::Favorite(0));
    }
    m.media.current = 1;
    settle(&mut m);
    assert!(m.media.favorites.contains(&0));
    assert!(!m.favorite_checked(1));
    assert_eq!(m.shell.ttl, 0.);

    m.command(Cmd::Favorite(0));
    m.command(Cmd::Favorite(2));
    settle(&mut m);
    assert_eq!(m.media.favorites, [2]);
    assert_eq!(m.shell.toast, "已收藏（仅本地）");
    m.command(Cmd::Favorite(2));
    settle(&mut m);
    assert!(m.media.favorites.is_empty());
    assert_eq!(m.shell.toast, "已取消收藏（仅本地）");

    m.command(Cmd::Favorite(1));
    m.shell.notice("其他操作");
    settle(&mut m);
    assert!(!m.favorite_checked(1));
    assert_eq!(m.shell.toast, "其他操作");
    assert!(!m.playing());
}

#[test]
#[ignore = "配套 Bridge、离线插件和隐藏窗口验证舞台红心，按需导出真实帧"]
fn favorite_stage_feedback() -> WinResult<()> {
    run(|hwnd| {
        let (_temp, mut m) = login();
        let mut scene = Scene::new(hwnd, 1280, 820, 96)?;
        m.media.duration = 181.;
        m.media.position = 17.;
        m.media.lyrics = [
            "晨雾停在山谷",
            "水面泛起细纹",
            "穿过松林的小路",
            "从山脚一直蜿蜒",
            "风把远方的来信送到窗前",
            "我听见枝头的回声",
            "一片云停在屋檐",
            "山色渐渐明亮",
        ]
        .iter()
        .enumerate()
        .map(|(i, s)| (i as f64 * 4., s.to_string()))
        .collect();
        m.click(Action::Stage);
        m.tick(0.5);
        let cover = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../CodaOmni.Windows/Assets/logo-dark.png");
        let frame = |scene: &mut Scene, m: &mut Model, name: &str| {
            m.update_surface_animation(0.24);
            let file = std::env::var_os("CODA_QA_FRAMES")
                .map(|p| PathBuf::from(p).join(format!("like-{name}.bmp")));
            scene.frame(m, file.as_deref())
        };
        for (id, add, remove) in [
            (0, "已收藏，已同步到云端", "已取消收藏，已同步到云端"),
            (1, "云端收藏失败，未添加", "云端取消失败，已保留收藏"),
            (2, "已收藏（仅本地）", "已取消收藏（仅本地）"),
        ] {
            m.media.current = id;
            m.update_online();
            scene.p.queue_path(id, &cover);
            let start = Instant::now();
            while scene.p.albums.bitmap(id, true).is_none() {
                scene.p.poll_covers(&mut m)?;
                assert!(start.elapsed() < Duration::from_secs(8));
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(350));
            scene.p.poll_covers(&mut m)?;
            scene.frame(&mut m, None)?;
            assert_eq!(m.hit(423., 586.), Some(Action::Do(Cmd::Favorite(id))));
            let focus = m.shell.focus;
            tap(&mut m, Cmd::Favorite(id));
            assert!(m.favorite_checked(id) && !m.media.favorites.contains(&id));
            assert_eq!(m.shell.toast, "正在添加收藏…");
            if id == 0 {
                frame(&mut scene, &mut m, "pending")?;
            }
            settle(&mut m);
            assert_eq!(m.shell.toast, add);
            assert_eq!(m.media.favorites.contains(&id), id != 1);
            frame(&mut scene, &mut m, &format!("{id}-add"))?;
            if id == 1 {
                m.media.favorites.push(id);
                m.media.cloud_likes.insert(id);
                m.media.record_favorite_meta(id, Some(1234), Some(9), true);
                scene.frame(&mut m, None)?;
            }
            tap(&mut m, Cmd::Favorite(id));
            assert!(!m.favorite_checked(id));
            assert_eq!(m.shell.toast, "正在取消收藏…");
            settle(&mut m);
            assert_eq!(m.shell.toast, remove);
            assert_eq!(m.media.favorites.contains(&id), id == 1);
            if id == 1 {
                assert!(m.media.cloud_likes.contains(&id));
                assert_eq!(m.media.favorite_meta[&id].liked_at, Some(1234));
                assert_eq!(m.media.favorite_meta[&id].source_rank, Some(9));
            }
            frame(&mut scene, &mut m, &format!("{id}-remove"))?;
            assert_eq!(m.shell.focus, focus);
            assert!(!m.captured() && !m.playing());
            assert_eq!(m.time(), 17.);
            m.update_surface_animation(2.5);
            assert_eq!(m.shell.ttl, 0.);
            frame(&mut scene, &mut m, "expired")?;
        }
        Ok(())
    })
}
