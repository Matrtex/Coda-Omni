// 同一封面只提取一次采样，按需在后台生成播放舞台光幕及其感知亮度。
use super::{upload, Pixels};
use std::{
    sync::{
        mpsc::{self, Receiver, SyncSender, TryRecvError},
        Arc,
    },
    thread,
    time::Instant,
};
use windows::Win32::Graphics::Imaging::*;
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::D2D_RECT_F, *},
};

const W: usize = 128;
const H: usize = 96;
type Pixel = [f32; 3];

pub(crate) struct Sample(Vec<[u8; 3]>);

impl Sample {
    // 复用已解码的同一份预乘像素，在后台用 WIC 的面积滤波缩小并转回直通道。
    pub(crate) fn from_pixels(factory: &IWICImagingFactory, p: &Pixels) -> Option<Self> {
        unsafe {
            let image = factory
                .CreateBitmapFromMemory(
                    p.width,
                    p.height,
                    &GUID_WICPixelFormat32bppPBGRA,
                    p.width * 4,
                    &p.bgra,
                )
                .ok()?;
            let scale = factory.CreateBitmapScaler().ok()?;
            scale
                .Initialize(&image, H as u32, H as u32, WICBitmapInterpolationModeFant)
                .ok()?;
            let converter = factory.CreateFormatConverter().ok()?;
            converter
                .Initialize(
                    &scale,
                    &GUID_WICPixelFormat32bppBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
            let mut data = vec![0; H * H * 4];
            converter
                .CopyPixels(std::ptr::null(), H as u32 * 4, &mut data)
                .ok()?;
            Some(Self(
                data.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| [p[0], p[1], p[2]])
                    .collect(),
            ))
        }
    }

    fn compute(&self) -> (Pixels, f32) {
        let n = self.0.len().isqrt();
        let (mut lum, mut weight) = (0f64, 0f64);
        for (y, row) in self.0.chunks_exact(n).enumerate() {
            let amount = if y * 100 >= n * 35 { 1.35 } else { 0.85 };
            for &[b, g, r] in row {
                lum += (0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64) * amount;
                weight += amount;
            }
        }
        let mut pixels = Vec::with_capacity(W * H);
        let axis = |i: usize, size: usize| {
            let f = ((i as f32 + 0.5) * n as f32 / size as f32 - 0.5).max(0.);
            let lo = f.floor() as usize;
            (lo, (lo + 1).min(n - 1), f.fract())
        };
        for row in 0..H {
            let (y0, y1, dy) = axis(row, H);
            for col in 0..W {
                let (x0, x1, dx) = axis(col, W);
                let lerp = |y: usize, k: usize| {
                    self.0[y * n + x0][k] as f32 * (1. - dx) + self.0[y * n + x1][k] as f32 * dx
                };
                pixels.push(std::array::from_fn(|k| {
                    lerp(y0, k) * (1. - dy) + lerp(y1, k) * dy
                }));
            }
        }
        let mut temp = vec![[0.; 3]; W * H];
        for _ in 0..3 {
            blur(&pixels, &mut temp, 1, W, H);
            blur(&temp, &mut pixels, W, H, W);
        }
        let mut bgra = Vec::with_capacity(W * H * 4);
        for rgb in pixels {
            let gray = 0.2126 * rgb[2] + 0.7152 * rgb[1] + 0.0722 * rgb[0];
            bgra.extend_from_slice(&rgb.map(|x| (gray + (x - gray) * 1.16).clamp(0., 255.) as u8));
            bgra.push(255);
        }
        (
            Pixels {
                width: W as u32,
                height: H as u32,
                bgra,
            },
            (lum / (weight * 255.)) as f32,
        )
    }
}

// 每个方向用半径 13 的滑动窗口，边缘像素向外延伸，三遍与 WPF BuildStageBokehBitmap 对齐。
fn blur(source: &[Pixel], out: &mut [Pixel], step: usize, count: usize, lines: usize) {
    const R: usize = 13;
    const INV: f32 = 1. / 27.;
    for line in 0..lines {
        let start = if step == 1 { line * W } else { line };
        let mut sum = [0.; 3];
        for i in 0..=2 * R {
            let sample = source[start + i.saturating_sub(R) * step];
            for k in 0..3 {
                sum[k] += sample[k];
            }
        }
        for i in 0..count {
            out[start + i * step] = sum.map(|s| s * INV);
            let add = source[start + (i + R + 1).min(count - 1) * step];
            let remove = source[start + i.saturating_sub(R) * step];
            for k in 0..3 {
                sum[k] += add[k] - remove[k];
            }
        }
    }
}

struct Worker {
    input: SyncSender<(usize, Arc<Sample>)>,
    output: Receiver<(usize, Pixels, f32)>,
}

impl Worker {
    fn start() -> Option<Self> {
        let (input, rx) = mpsc::sync_channel::<(usize, Arc<Sample>)>(1);
        let (tx, output) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("coda-stage-art".into())
            .spawn(move || {
                for (id, sample) in rx {
                    let (image, lum) = sample.compute();
                    if tx.send((id, image, lum)).is_err() {
                        break;
                    }
                    crate::window_loop::notify_async_ready();
                }
            })
            .ok()?;
        Some(Self { input, output })
    }
}

struct Surface {
    id: usize,
    image: ID2D1Bitmap1,
    lum: f32,
}

#[derive(Default)]
pub(super) struct Stage {
    worker: Option<Worker>,
    pending: Option<usize>,
    front: Option<Surface>,
    back: Option<Surface>,
    began: Option<Instant>,
    revision: u64,
}

impl Stage {
    pub(super) fn has_pending(&self) -> bool {
        self.pending.is_some() || self.began.is_some()
    }
    pub(super) fn is_fading(&self) -> bool {
        self.began.is_some()
    }
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }
    /// 舞台关闭或进入演示态时清理残余淡变并排空后台结果，避免阻塞下次打开或拖住稳态休眠。
    pub(super) fn drain_closed(&mut self) {
        self.back = None;
        self.began = None;
        if let Some(worker) = &self.worker {
            match worker.output.try_recv() {
                Ok(_) => {
                    self.pending = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.worker = None;
                }
            }
        }
    }
    #[cfg(test)]
    pub(super) fn test_set_pending_with_result(
        &mut self,
        id: usize,
        deliver_now: bool,
    ) -> SyncSender<(usize, Pixels, f32)> {
        let (input, _rx) = mpsc::sync_channel(1);
        let (tx, output) = mpsc::sync_channel(1);
        if deliver_now {
            let _ = tx.send((
                id,
                Pixels {
                    width: 1,
                    height: 1,
                    bgra: vec![0, 0, 0, 255],
                },
                0.2,
            ));
        }
        self.worker = Some(Worker { input, output });
        self.pending = Some(id);
        tx
    }
    #[cfg(test)]
    pub(super) fn test_set_began(&mut self) {
        self.began = Some(Instant::now());
    }
    pub(super) fn poll(
        &mut self,
        dc: &ID2D1DeviceContext,
        id: usize,
        sample: Option<&Arc<Sample>>,
        missing: bool,
    ) -> Result<bool> {
        if let Some(worker) = &self.worker {
            match worker.output.try_recv() {
                Ok((key, image, lum)) => {
                    self.pending = None;
                    if key == id {
                        let next = Surface {
                            id,
                            image: upload(dc, &image)?,
                            lum,
                        };
                        self.back = self.front.replace(next);
                        self.began = self.back.as_ref().map(|_| Instant::now());
                        self.revision = self.revision.wrapping_add(1);
                        return Ok(true);
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.worker = None;
                }
            }
        }
        if self.front.as_ref().is_none_or(|s| s.id != id) {
            if missing {
                self.began = None;
                self.back = None;
                let removed = self.front.take().is_some();
                if removed {
                    self.revision = self.revision.wrapping_add(1);
                }
                return Ok(removed);
            }
            if let Some(sample) = sample.filter(|_| self.pending.is_none()) {
                if self.worker.is_none() {
                    self.worker = Worker::start();
                }
                if let Some(w) = &self.worker {
                    if w.input.try_send((id, sample.clone())).is_ok() {
                        self.pending = Some(id);
                    }
                }
            }
        }
        if self.began.is_some() {
            if self.progress() >= 1. {
                self.back = None;
                self.began = None;
                self.revision = self.revision.wrapping_add(1);
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn progress(&self) -> f32 {
        let t = self
            .began
            .map_or(1., |t| (t.elapsed().as_secs_f32() / 0.320).min(1.));
        1. - (1. - t).powi(3)
    }
    pub(super) fn bitmap(&self, id: usize) -> Option<&ID2D1Bitmap1> {
        self.front.as_ref().filter(|s| s.id == id).map(|s| &s.image)
    }
    pub(super) fn luminance(&self, id: usize) -> f32 {
        if id == usize::MAX {
            return 0.16;
        }
        // 新曲光幕就绪前继续用屏幕当前底图的亮度，避免先切字色导致短暂的白底白字。
        self.front.as_ref().map_or(0.16, |s| s.lum)
    }
    pub(super) fn draw(&self, dc: &ID2D1DeviceContext, r: D2D_RECT_F) {
        let Some(front) = &self.front else { return };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let k = (w / W as f32).max(h / H as f32);
        let (x, y) = ((W as f32 - w / k) * 0.5, (H as f32 - h / k) * 0.5);
        let src = D2D_RECT_F {
            left: x,
            top: y,
            right: W as f32 - x,
            bottom: H as f32 - y,
        };
        let draw = |s: &Surface, a| unsafe {
            dc.DrawBitmap(
                &s.image,
                Some(&r),
                a,
                D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&src),
                None,
            )
        };
        if let Some(old) = &self.back {
            draw(old, 0.94);
            draw(front, 0.94 * self.progress());
        } else {
            // 稳态前后层同图，各 0.94 不透明度，合并为一次提交。
            draw(front, 1. - 0.06 * 0.06);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solid_and_weighted_sky_use_source_before_blur() {
        let mut sample = Sample(vec![[156; 3]; 96 * 96]);
        let (bokeh, lum) = sample.compute();
        assert_eq!((bokeh.width, bokeh.height), (128, 96));
        assert!(lum < 0.62);
        assert!(bokeh
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0].abs_diff(156) <= 1 && p[3] == 255));
        for (i, px) in sample.0.iter_mut().enumerate() {
            *px = [if i < 34 * 96 { 0 } else { 255 }; 3];
        }
        let (bokeh, lum) = sample.compute();
        assert!((lum - 62. * 1.35 / (34. * 0.85 + 62. * 1.35)).abs() < 0.0001);
        assert!(bokeh.bgra[0] < 8);
        assert!(bokeh.bgra[4 * 128 * 34] > 100 && bokeh.bgra[4 * 128 * 34] < 155);
        assert!(bokeh.bgra[4 * 128 * 95] > 250);
    }
}
