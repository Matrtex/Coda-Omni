// 主页、本地列表、专辑墙和播放胶囊共享同一组绘制与点击区域。
use crate::{
    gpu::Gpu,
    model::{Action, Model, Page},
    paint::{Font::*, *},
    stage,
};
use std::path::Path;
use windows::core::Result;

pub struct Scene {
    pub p: Paint,
    pub gpu: Gpu,
    pub w: f32,
    pub h: f32,
}
pub fn time(seconds: f32) -> String {
    let t = seconds as u32;
    format!("{}:{:02}", t / 60, t % 60)
}
pub fn ink(m: &Model) -> u32 {
    if m.light {
        0x17181d
    } else {
        0xf9f9fc
    }
}

pub fn button(
    p: &Paint,
    m: &mut Model,
    action: Action,
    r: Rect,
    glyph: &str,
    color: u32,
    size: f32,
) -> Result<()> {
    m.register(r, action);
    let hovered = inside(r, m.cursor.0, m.cursor.1);
    if hovered {
        p.fill(r, (r.bottom - r.top) * 0.5, color, 0.11);
    }
    p.text(glyph, r, size, Icon, color, if hovered { 1. } else { 0.92 })
}

impl Scene {
    pub fn frame(&mut self, m: &mut Model, capture: Option<&Path>) -> Result<()> {
        self.p.local_theme = (!m.demo()).then_some(m.light);
        self.p.albums.begin(m.media.revision);
        self.p.queue_cover(m, m.index());
        self.gpu.begin();
        let f = m.stage.frame;
        m.hotspots.clear();
        self.p.matrix(transform(1., 0., 0.));
        if f.opacity < 1. || f.scale < 1. || f.y.abs() > 0.001 {
            self.home(m)?;
            if f.bar_opacity > 0.001 {
                self.bar(m)?;
            }
        }
        if m.stage.open {
            m.hotspots.clear();
        }
        if f.opacity > 0. {
            let bookmark = m.hotspots.len();
            stage::render(self, m)?;
            // 正在退场的图层不再吞掉下层点击；入场/拖动时按实际显示坐标命中。
            if !m.stage.open {
                m.hotspots.truncate(bookmark);
            } else {
                let x = self.w * (1. - f.scale) * 0.5;
                let y = self.h * (1. - f.scale) * 0.5 + f.y;
                for (r, _) in &mut m.hotspots {
                    r.left = r.left * f.scale + x;
                    r.right = r.right * f.scale + x;
                    r.top = r.top * f.scale + y;
                    r.bottom = r.bottom * f.scale + y;
                }
            }
        }
        for (r, a) in m.hotspots.iter().rev() {
            if let Action::Select(i) = a {
                if r.bottom > 0. && r.top < self.h && r.left < self.w && r.right > r.left {
                    self.p.queue_cover(m, *i);
                }
            }
        }
        self.gpu.finish(m.wave, capture, !m.stage.open)
    }
    fn home(&self, m: &mut Model) -> Result<()> {
        let (w, h, p) = (self.w, self.h, &self.p);
        let col = ink(m);
        p.fill(
            rect(0., 0., w, h),
            0.,
            if m.light { 0xf9f9fb } else { 0x0b0b0d },
            1.,
        );
        p.fill(
            rect(0., 0., 240., h),
            0.,
            if m.light { 0xf1f2f5 } else { 0x111114 },
            1.,
        );
        p.fill(rect(21., 18., 32., 32.), 9., col, 0.06);
        p.text("\u{e8d6}", rect(21., 18., 32., 32.), 19., Icon, col, 1.)?;
        p.text("Coda-Omni", rect(65., 13., 156., 40.), 17., Bold, col, 1.)?;
        p.text(
            "音乐资料库",
            rect(23., 76., 180., 23.),
            12.,
            Bold,
            col,
            0.50,
        )?;
        for (i, (glyph, label, action, selected)) in [
            ("\u{e80f}", "主页", Action::Home, m.page == Page::Home),
            ("\u{e8a9}", "封面墙", Action::Wall, m.page == Page::Wall),
            ("\u{e8d6}", "正在播放", Action::Stage, false),
            (
                "\u{e8b7}",
                "本地音乐",
                Action::Library,
                m.page == Page::Library,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 108. + i as f32 * 40.;
            let r = rect(14., y, 212., 34.);
            m.register(r, action);
            if selected {
                p.fill(r, 10., 0xffffff, if m.light { 0.90 } else { 0.10 });
            } else if inside(r, m.cursor.0, m.cursor.1) {
                p.fill(r, 10., col, 0.05);
            }
            p.text(glyph, rect(23., y, 26., 34.), 14., Icon, col, 0.84)?;
            p.text(
                label,
                rect(56., y, 154., 34.),
                14.,
                if selected { Bold } else { Text },
                col,
                0.92,
            )?;
        }
        p.fill(rect(22., 285., 194., 1.), 0., col, 0.07);
        p.text("播放队列", rect(23., 301., 170., 22.), 12., Bold, col, 0.50)?;
        for i in 0..m.count().min(((h - 413.) / 44.).max(0.) as usize) {
            let y = 332. + 44. * i as f32;
            let r = rect(14., y, 212., 41.);
            m.register(r, Action::Select(i));
            if inside(r, m.cursor.0, m.cursor.1) {
                p.fill(r, 9., col, 0.05);
            }
            p.image(i, rect(24., y + 5., 31., 31.), 6., false, 1.)?;
            p.text(m.info(i).0, rect(65., y, 129., 41.), 13., Text, col, 0.87)?;
            if i == m.index() {
                p.text("\u{e995}", rect(194., y, 23., 41.), 12., Icon, col, 0.76)?;
            }
        }
        p.fill(rect(22., h - 70., 194., 1.), 0., col, 0.08);
        if m.media.importing {
            for i in 0..10 {
                let phase = i as f32 * 0.1;
                let (a, b) = (std::f32::consts::TAU * phase).sin_cos();
                p.fill(
                    rect(202. + a * 9., h - 50. - b * 9., 3.5, 3.5),
                    1.75,
                    col,
                    0.15 + 0.85 * (phase - m.loading).rem_euclid(1.),
                );
            }
        }
        p.text(
            "拖入音频文件或文件夹",
            rect(23., h - 59., 207., 23.),
            13.,
            Bold,
            col,
            0.88,
        )?;
        p.text(
            "本地播放  ·  原生实验版",
            rect(23., h - 36., 207., 22.),
            11.,
            Text,
            col,
            0.53,
        )?;
        p.clip(rect(240., 0., w - 240., h));
        if m.page == Page::Wall {
            self.wall(m)?;
        } else {
            self.list(m)?;
        }
        p.unclip();
        let theme = rect(w - 67., 22., 38., 38.);
        p.fill(theme, 19., if m.light { 0xffffff } else { 0x28282c }, 0.90);
        p.edge(theme, 19., col, 0.07);
        button(
            p,
            m,
            Action::Theme,
            theme,
            if m.light { "\u{e708}" } else { "\u{e706}" },
            col,
            17.,
        )
    }
    fn list(&self, m: &mut Model) -> Result<()> {
        let (w, h, p) = (self.w, self.h, &self.p);
        let x = 276.;
        let width = w - x - 36.;
        let top = 40. - m.scroll;
        let col = ink(m);
        let home = m.page == Page::Home;
        p.text(
            if home { "主页" } else { "本地音乐" },
            rect(x, top, width, 46.),
            34.,
            Bold,
            col,
            1.,
        )?;
        let status = if !m.media.status.is_empty() {
            m.media.status.as_str()
        } else if m.demo() {
            "离线预览  ·  静默演示"
        } else {
            "本地曲库"
        };
        p.text(
            status,
            rect(x + 1., top + 48., width, 20.),
            13.,
            Text,
            col,
            0.55,
        )?;
        p.fill(rect(x, top + 82., width, 1.), 0., col, 0.08);
        let mut y = top + 105.;
        if home {
            p.text(
                if m.demo() {
                    "精选封面"
                } else {
                    "本地曲目"
                },
                rect(x, y, width, 36.),
                21.,
                Bold,
                col,
                1.,
            )?;
            y += 49.;
            let n = if width < 810. { 4 } else { 5 };
            let side = ((width + 16.) / n as f32 - 16.).min(210.);
            for i in 0..n.min(m.count()) {
                let left = x + (side + 16.) * i as f32;
                let region = rect(left, y, side, side + 56.);
                m.register(region, Action::Select(i));
                p.image(i, rect(left, y, side, side), 14., false, 1.)?;
                if inside(region, m.cursor.0, m.cursor.1) {
                    let play = rect(left + side - 43., y + side - 43., 32., 32.);
                    p.fill(play, 16., 0xffffff, 0.86);
                    p.text("\u{e768}", play, 15., Icon, 0x151515, 1.)?;
                }
                let (title, artist) = m.info(i);
                p.text(
                    title,
                    rect(left + 2., y + side + 7., side - 3., 23.),
                    14.,
                    Bold,
                    col,
                    0.96,
                )?;
                p.text(
                    artist,
                    rect(left + 2., y + side + 30., side - 3., 20.),
                    12.,
                    Text,
                    col,
                    0.52,
                )?;
            }
            y += side + 75.;
            p.fill(rect(x, y, width, 1.), 0., col, 0.07);
            y += 20.;
            p.text("快速选曲", rect(x, y, width, 32.), 21., Bold, col, 1.)?;
            y += 44.;
        }
        let start = ((-y / 64.).floor().max(0.) as usize).min(m.count());
        for i in start..m.count() {
            let t = y + i as f32 * 64.;
            if t >= h {
                break;
            }
            let r = rect(x - 6., t, width + 12., 62.);
            m.register(r, Action::Select(i));
            if i == m.index() || inside(r, m.cursor.0, m.cursor.1) {
                p.fill(r, 12., col, 0.055);
            }
            p.image(i, rect(x + 4., t + 8., 46., 46.), 8., false, 1.)?;
            let (title, artist) = m.info(i);
            p.text(
                title,
                rect(x + 64., t + 9., width - 173., 23.),
                14.,
                Bold,
                col,
                0.97,
            )?;
            p.text(
                artist,
                rect(x + 64., t + 31., width - 173., 21.),
                12.,
                Text,
                col,
                0.55,
            )?;
            let duration = m
                .media
                .tracks
                .get(i)
                .map_or(m.duration(), |v| v.duration as f32);
            p.text(
                &time(duration),
                rect(w - 108., t, 64., 62.),
                13.,
                Text,
                col,
                0.57,
            )?;
            p.fill(rect(x + 63., t + 63., width - 65., 0.7), 0., col, 0.08);
        }
        Ok(())
    }
    fn wall(&self, m: &mut Model) -> Result<()> {
        m.register(rect(240., 0., self.w - 240., self.h), Action::Pan);
        // 大窗口增大封面尺寸，使可见的墙面瓦片不超过驻留上限。
        let step = 198_f32.max((self.w - 240.) / 5.).max(self.h / 4.);
        let (dx, dy) = m.wall;
        let first_row = (-dy / step).floor() as i32;
        for row in first_row..first_row + (self.h / step).ceil() as i32 + 2 {
            let x = 240. + dx + if row % 2 != 0 { step * 0.5 } else { 0. };
            let first = ((240. - x) / step).floor() as i32;
            for column in first..first + ((self.w - 240.) / step).ceil() as i32 + 2 {
                let i = (row * 3 + column).rem_euclid(m.count() as i32) as usize;
                let r = rect(
                    x + column as f32 * step,
                    dy + row as f32 * step,
                    step - 12.,
                    step - 12.,
                );
                if r.left >= self.w || r.top >= self.h || r.right <= 240. || r.bottom <= 0. {
                    continue;
                }
                self.p.image(i, r, 16., false, 1.)?;
                m.register(
                    Rect {
                        left: r.left.max(240.),
                        ..r
                    },
                    Action::Select(i),
                );
            }
        }
        Ok(())
    }
    fn bar(&mut self, m: &mut Model) -> Result<()> {
        let f = m.stage.frame;
        let p = &self.p;
        let width = (self.w - 304.).min(650.);
        let x = 240. + (self.w - 240. - width) * 0.5;
        let y = self.h - 72. + f.bar_y;
        let r = rect(x, y, width, 56.);
        let col = ink(m);
        m.register(r, Action::Stage);
        for n in 1..8 {
            let s = n as f32;
            p.fill(
                rect(x - s, y + 4. - s, width + 2. * s, 56. + s * 2.),
                28. + s,
                0x05060a,
                0.013 * f.bar_opacity,
            );
        }
        self.gpu.glass(r, 28., m.light, f.bar_opacity)?;
        if f.bar_opacity < 1. {
            p.layer(r, 0., f.bar_opacity)?;
        }
        p.edge(r, 28., 0xffffff, 0.36);
        transport(p, m, x + 65., y + 28., 37., col, 16.)?;
        p.image(m.index(), rect(x + 139., y + 8., 38., 38.), 7., false, 1.)?;
        let (title, artist) = m.info(m.index());
        p.text(
            title,
            rect(x + 188., y + 5., width - 300., 21.),
            13.,
            Bold,
            col,
            0.95,
        )?;
        p.text(
            artist,
            rect(x + 188., y + 24., width - 300., 20.),
            11.,
            Text,
            col,
            0.65,
        )?;
        p.text(
            &time(m.time()),
            rect(r.right - 105., y + 8., 56., 38.),
            12.,
            Text,
            col,
            0.68,
        )?;
        button(
            p,
            m,
            Action::Stage,
            rect(r.right - 49., y + 8., 40., 40.),
            "\u{e70e}",
            col,
            15.,
        )?;
        progress(p, m, x + 188., y + 47., width - 298., col, 2.);
        if f.bar_opacity < 1. {
            p.pop();
        }
        Ok(())
    }
}
pub fn progress(p: &Paint, m: &mut Model, x: f32, y: f32, width: f32, col: u32, height: f32) {
    let t = (m.time() / m.duration().max(0.01)).clamp(0., 1.);
    let r = rect(x, y - 7., width, 16.);
    m.register(r, Action::Seek);
    p.fill(rect(x, y, width, height), height * 0.5, col, 0.18);
    p.fill(rect(x, y, width * t, height), height * 0.5, col, 0.9);
    if inside(r, m.cursor.0, m.cursor.1) {
        p.fill(rect(x + width * t - 5., y - 4., 10., 10.), 5., col, 1.);
    }
}
pub fn transport(
    p: &Paint,
    m: &mut Model,
    x: f32,
    y: f32,
    step: f32,
    col: u32,
    size: f32,
) -> Result<()> {
    let play = if m.playing() { "\u{e769}" } else { "\u{e768}" };
    for (dx, glyph, a) in [
        (-step, "\u{e892}", Action::Step(-1)),
        (0., play, Action::Toggle),
        (step, "\u{e893}", Action::Step(1)),
    ] {
        let side = step.min(46.);
        button(
            p,
            m,
            a,
            rect(x + dx - side * 0.5, y - side * 0.5, side, side),
            glyph,
            col,
            if dx == 0. { size * 1.15 } else { size },
        )?;
    }
    Ok(())
}
