// 用隐藏窗口输出可复查的真实交换链帧，验证主题、拖拽与歌词中断。
use crate::{
    model::{Action, Model},
    Scene,
};
use std::{fs, path::Path, time::Instant};
use windows::{
    core::{Error, Result},
    Win32::Foundation::{E_FAIL, HWND},
};

pub fn capture(hwnd: HWND, out: &Path) -> Result<()> {
    fs::create_dir(out)?;
    let mut s = Scene::new(hwnd, 1300, 840, 96)?;
    let mut m = Model::new();
    let save = |scene: &mut Scene, model: &mut Model, name: &str| {
        scene.frame(model, Some(&out.join(name)))
    };
    save(&mut s, &mut m, "home.bmp")?;
    m.cursor = (1252., 41.);
    save(&mut s, &mut m, "hover.bmp")?;
    m.down(1252., 41.);
    m.up(1252., 41., false);
    save(&mut s, &mut m, "first.bmp")?;
    if fs::read(out.join("first.bmp"))? != fs::read(out.join("hover.bmp"))? {
        return Err(Error::new(E_FAIL, "波纹首帧跳变"));
    }
    m.tick(0.12);
    save(&mut s, &mut m, "wave.bmp")?;
    m.tick(0.78);
    save(&mut s, &mut m, "dark.bmp")?;
    m.click(Action::Wall);
    m.tick(0.04);
    save(&mut s, &mut m, "wall.bmp")?;
    m.down(590., 795.);
    m.up(590., 795., false);
    m.tick(0.08);
    save(&mut s, &mut m, "open.bmp")?;
    m.tick(0.38);
    save(&mut s, &mut m, "lyrics.bmp")?;
    m.down(650., 18.);
    m.pointer(650., 93.);
    save(&mut s, &mut m, "drag.bmp")?;
    m.up(650., 93., false);
    m.tick(0.35);
    if !m.stage.open || m.stage.frame.scale != 1. {
        return Err(Error::new(E_FAIL, "抓手未回弹"));
    }
    m.click(Action::Toggle);
    m.wheel(2., 840.);
    m.tick(0.19);
    save(&mut s, &mut m, "browse.bmp")?;
    let mut timings = Vec::new();
    for _ in 0..180 {
        let now = Instant::now();
        m.tick(1. / 60.);
        s.frame(&mut m, None)?;
        timings.push(now.elapsed().as_secs_f64() * 1000.);
    }
    timings.sort_by(f64::total_cmp);
    if m.lyrics.manual {
        return Err(Error::new(E_FAIL, "歌词未恢复跟随"));
    }
    save(&mut s, &mut m, "resume.bmp")?;
    let report = serde_json::json!({"adapter":s.gpu.adapter(),"frames":timings.len(),
        "submit_ms_p50":timings[89],"submit_ms_p95":timings[170],"submit_ms_max":timings[179]});
    drop(s);
    let mut scaled = Scene::new(hwnd, 1500, 990, 144)?;
    save(&mut scaled, &mut m, "scaled.bmp")?;
    fs::write(out.join("probe.json"), report.to_string())?;
    Ok(())
}
