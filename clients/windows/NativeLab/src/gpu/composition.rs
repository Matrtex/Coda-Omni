// 通过系统 DirectComposition 接口连接带透明边缘的交换链，重建前解除绑定。
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::HWND,
        Graphics::{
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
                IDCompositionVisual,
            },
            Dxgi::{IDXGIDevice, IDXGIDevice1, IDXGISwapChain1},
        },
    },
};

pub(super) struct Composition {
    visual: IDCompositionVisual,
    target: IDCompositionTarget,
    device: IDCompositionDevice,
}
impl Composition {
    pub fn attach(dxgi: &IDXGIDevice1, hwnd: HWND, swap: &IDXGISwapChain1) -> Result<Self> {
        unsafe {
            let device: IDCompositionDevice =
                DCompositionCreateDevice(&dxgi.cast::<IDXGIDevice>()?)?;
            let target = device.CreateTargetForHwnd(hwnd, false)?;
            let visual = device.CreateVisual()?;
            visual.SetContent(swap)?;
            target.SetRoot(&visual)?;
            // 延后到首个有效帧 Present 之后再 Commit，避免初始或缩放时向 DWM 提交透明空白帧。
            Ok(Self {
                visual,
                target,
                device,
            })
        }
    }

    pub fn commit(&self) -> Result<()> {
        unsafe { self.device.Commit() }
    }
}
impl Drop for Composition {
    fn drop(&mut self) {
        unsafe {
            let _ = self.visual.SetContent(None::<&windows::core::IUnknown>);
            let _ = self.target.SetRoot(None::<&IDCompositionVisual>);
            let _ = self.device.Commit();
        }
    }
}
