// 锁存主题切换前的画面，并按波纹进度合成新旧帧。
use super::*;

impl Gpu {
    /// 带外壳独立画布在 Present 后持久保留上一帧，仅在波纹启动首帧按需锁存，省去每帧全屏复制。
    pub fn prepare_wave(&mut self, wave: Option<(f32, f32, f32)>) {
        if self.chrome.is_some() && self.ready && wave.is_some() && self.transition.is_none() {
            unsafe {
                self.commands.CopyResource(&self.latest.pixels, &self.back);
            }
        }
    }

    pub(super) fn composite_wave(&mut self, x: f32, y: f32, progress: f32) -> Result<()> {
        let k = progress.clamp(0.0, 1.0);
        // 首帧锁存上次真正提交的图像，连点时直接以当前混合帧为新起点。
        if self
            .transition
            .is_none_or(|(light, center, last)| self.light != light || center != [x, y] || k < last)
        {
            if self.frozen.is_none() {
                self.frozen = Some(Snapshot::new(&self.device, self.width, self.height)?);
            }
            if let Some(old) = &mut self.frozen {
                std::mem::swap(old, &mut self.latest);
            }
        }
        self.transition = Some((self.light, [x, y], k));
        let frozen = self.frozen.as_ref().ok_or_else(Error::empty)?;
        unsafe {
            if k <= 0.0 {
                self.commands.CopyResource(&self.back, &frozen.pixels);
            } else if k < 1.0 {
                self.commands.CopyResource(&self.scene.pixels, &self.back);
                let params = Effect::wave(self.extent(), 1.0 / self.scale, [x, y], k, self.light);
                let viewport = D3D11_VIEWPORT {
                    Width: self.width as f32,
                    Height: self.height as f32,
                    MaxDepth: 1.0,
                    ..Default::default()
                };
                self.effects.draw(
                    &self.commands,
                    &self.target,
                    Some(&self.scene.view),
                    Pass::Wave(frozen),
                    viewport,
                    &params,
                )?;
            }
        }
        Ok(())
    }
}
