// D3D11 硬件时间戳环形采样器，按帧与子阶段采集真实 GPU 微秒耗时与提交统计。
#![allow(dead_code)]
use super::FrameStats;
use std::{cell::RefCell, mem::size_of, time::Instant};
use windows::{
    core::{Error, Interface, Result},
    Win32::{
        Foundation::{S_FALSE, S_OK},
        Graphics::{Direct2D::ID2D1DeviceContext, Direct3D11::*},
    },
};

const RING_SIZE: usize = 4;
const INITIAL_QUERIES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum GpuStage {
    FrameTotal = 0,
    ClearCanvas = 1,
    WorkspacePage = 2,
    RowCacheBuild = 3,
    RowCacheBlit = 4,
    SidebarDraw = 5,
    SidebarRetainBlit = 6,
    GlassPrepare = 7,
    GlassBlurH = 8,
    GlassBlurV = 9,
    GlassFinalBlend = 10,
    OverlayAndBar = 11,
    LatestCopy = 12,
    ChromeComposite = 13,
    Present = 14,
}

pub const STAGE_COUNT: usize = 15;

pub const ALL_STAGES: [GpuStage; STAGE_COUNT] = [
    GpuStage::FrameTotal,
    GpuStage::ClearCanvas,
    GpuStage::WorkspacePage,
    GpuStage::RowCacheBuild,
    GpuStage::RowCacheBlit,
    GpuStage::SidebarDraw,
    GpuStage::SidebarRetainBlit,
    GpuStage::GlassPrepare,
    GpuStage::GlassBlurH,
    GpuStage::GlassBlurV,
    GpuStage::GlassFinalBlend,
    GpuStage::OverlayAndBar,
    GpuStage::LatestCopy,
    GpuStage::ChromeComposite,
    GpuStage::Present,
];

impl GpuStage {
    pub fn name(self) -> &'static str {
        match self {
            Self::FrameTotal => "frame_total",
            Self::ClearCanvas => "clear_canvas",
            Self::WorkspacePage => "workspace_page",
            Self::RowCacheBuild => "row_cache_build",
            Self::RowCacheBlit => "row_cache_blit",
            Self::SidebarDraw => "sidebar_draw",
            Self::SidebarRetainBlit => "sidebar_retain_blit",
            Self::GlassPrepare => "glass_prepare",
            Self::GlassBlurH => "glass_blur_h",
            Self::GlassBlurV => "glass_blur_v",
            Self::GlassFinalBlend => "glass_final_blend",
            Self::OverlayAndBar => "overlay_and_bar",
            Self::LatestCopy => "latest_copy",
            Self::ChromeComposite => "chrome_composite",
            Self::Present => "present",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct FrameProfile {
    pub disjoint: bool,
    pub gpu_freq_hz: u64,
    pub gpu_us: [f64; STAGE_COUNT],
    pub stage_calls: [u32; STAGE_COUNT],
    pub cpu_total_us: f64,
    pub cpu_present_us: f64,
    pub stats: FrameStats,
    pub push_layers: u32,
}

struct FrameSlot {
    disjoint: ID3D11Query,
    queries: Vec<ID3D11Query>,
    used: usize,
    spans: Vec<(GpuStage, usize, usize)>,
    active_stack: Vec<(GpuStage, usize)>,
    in_flight: bool,
    frame_start: Option<Instant>,
    cpu_total_us: f64,
    cpu_present_us: f64,
    stats: FrameStats,
    push_layers: u32,
}

impl FrameSlot {
    fn new(device: &ID3D11Device) -> Result<Self> {
        let disjoint = create_query(device, D3D11_QUERY_TIMESTAMP_DISJOINT)?;
        let mut queries = Vec::with_capacity(INITIAL_QUERIES);
        for _ in 0..INITIAL_QUERIES {
            queries.push(create_query(device, D3D11_QUERY_TIMESTAMP)?);
        }
        Ok(Self {
            disjoint,
            queries,
            used: 0,
            spans: Vec::with_capacity(32),
            active_stack: Vec::with_capacity(8),
            in_flight: false,
            frame_start: None,
            cpu_total_us: 0.0,
            cpu_present_us: 0.0,
            stats: FrameStats::default(),
            push_layers: 0,
        })
    }

    fn alloc_timestamp(
        &mut self,
        device: &ID3D11Device,
        commands: &ID3D11DeviceContext,
    ) -> Result<usize> {
        if self.used >= self.queries.len() {
            self.queries
                .push(create_query(device, D3D11_QUERY_TIMESTAMP)?);
        }
        let idx = self.used;
        self.used += 1;
        unsafe {
            commands.End(&self.queries[idx]);
        }
        Ok(idx)
    }

    fn resolve(&mut self, commands: &ID3D11DeviceContext) -> FrameProfile {
        let mut disjoint_data = D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default();
        let ok = wait_query_data(commands, &self.disjoint, &mut disjoint_data);
        let disjoint = !ok || disjoint_data.Disjoint.as_bool() || disjoint_data.Frequency == 0;
        let mut profile = FrameProfile {
            disjoint,
            gpu_freq_hz: disjoint_data.Frequency,
            cpu_total_us: self.cpu_total_us,
            cpu_present_us: self.cpu_present_us,
            stats: self.stats,
            push_layers: self.push_layers,
            ..Default::default()
        };
        if !disjoint {
            let mut timestamps = vec![0u64; self.used];
            for (i, ts) in timestamps.iter_mut().enumerate() {
                let _ = wait_query_data(commands, &self.queries[i], ts);
            }
            let freq = disjoint_data.Frequency as f64;
            for &(stage, start_idx, end_idx) in &self.spans {
                if start_idx < timestamps.len() && end_idx < timestamps.len() {
                    let delta = timestamps[end_idx].saturating_sub(timestamps[start_idx]);
                    profile.gpu_us[stage as usize] += (delta as f64) * 1_000_000.0 / freq;
                    profile.stage_calls[stage as usize] += 1;
                }
            }
        }
        self.in_flight = false;
        self.used = 0;
        self.spans.clear();
        self.active_stack.clear();
        profile
    }
}

fn create_query(device: &ID3D11Device, kind: D3D11_QUERY) -> Result<ID3D11Query> {
    let desc = D3D11_QUERY_DESC {
        Query: kind,
        MiscFlags: 0,
    };
    let mut query = None;
    unsafe {
        device.CreateQuery(&desc, Some(&mut query))?;
    }
    query.ok_or_else(Error::empty)
}

fn wait_query_data<T>(
    commands: &ID3D11DeviceContext,
    query: &ID3D11Query,
    out: &mut T,
) -> bool {
    let mut spins = 0u32;
    let async_obj: &ID3D11Asynchronous = query;
    loop {
        let hr = unsafe {
            (Interface::vtable(commands).GetData)(
                Interface::as_raw(commands),
                Interface::as_raw(async_obj),
                std::ptr::from_mut(out).cast(),
                size_of::<T>() as u32,
                0,
            )
        };
        if hr == S_OK {
            return true;
        }
        if hr != S_FALSE {
            return false;
        }
        spins += 1;
        if spins > 200_000 {
            return false;
        }
        if spins > 64 {
            std::thread::yield_now();
        }
    }
}

struct Inner {
    slots: Vec<FrameSlot>,
    cursor: usize,
    in_frame: bool,
    split_d2d: bool,
    history: Vec<FrameProfile>,
}

pub struct GpuProfiler {
    device: ID3D11Device,
    commands: ID3D11DeviceContext,
    dc: ID2D1DeviceContext,
    inner: RefCell<Inner>,
}

impl GpuProfiler {
    pub fn new(
        device: &ID3D11Device,
        commands: &ID3D11DeviceContext,
        dc: &ID2D1DeviceContext,
        split_d2d: bool,
    ) -> Result<Self> {
        let mut slots = Vec::with_capacity(RING_SIZE);
        for _ in 0..RING_SIZE {
            slots.push(FrameSlot::new(device)?);
        }
        Ok(Self {
            device: device.clone(),
            commands: commands.clone(),
            dc: dc.clone(),
            inner: RefCell::new(Inner {
                slots,
                cursor: 0,
                in_frame: false,
                split_d2d,
                history: Vec::new(),
            }),
        })
    }

    pub fn set_split_d2d(&self, split_d2d: bool) {
        self.inner.borrow_mut().split_d2d = split_d2d;
    }

    pub fn begin_frame(&self) {
        let mut inner = self.inner.borrow_mut();
        if inner.in_frame {
            return;
        }
        let idx = inner.cursor % RING_SIZE;
        if inner.slots[idx].in_flight {
            let profile = inner.slots[idx].resolve(&self.commands);
            inner.history.push(profile);
        }
        let slot = &mut inner.slots[idx];
        slot.used = 0;
        slot.spans.clear();
        slot.active_stack.clear();
        slot.frame_start = Some(Instant::now());
        slot.cpu_total_us = 0.0;
        slot.cpu_present_us = 0.0;
        slot.stats = FrameStats::default();
        slot.push_layers = 0;
        unsafe {
            self.commands.Begin(&slot.disjoint);
        }
        if let Ok(ts) = slot.alloc_timestamp(&self.device, &self.commands) {
            slot.active_stack.push((GpuStage::FrameTotal, ts));
        }
        inner.in_frame = true;
    }

    pub fn begin_stage(&self, stage: GpuStage, in_d2d: bool) {
        let mut inner = self.inner.borrow_mut();
        if !inner.in_frame {
            return;
        }
        let split = inner.split_d2d;
        if !split && !matches!(stage, GpuStage::FrameTotal | GpuStage::Present) {
            return;
        }
        if in_d2d && split {
            unsafe {
                let _ = self.dc.Flush(None, None);
            }
        }
        let idx = inner.cursor % RING_SIZE;
        let slot = &mut inner.slots[idx];
        if let Ok(ts) = slot.alloc_timestamp(&self.device, &self.commands) {
            slot.active_stack.push((stage, ts));
        }
    }

    pub fn end_stage(&self, stage: GpuStage, in_d2d: bool) {
        let mut inner = self.inner.borrow_mut();
        if !inner.in_frame {
            return;
        }
        let split = inner.split_d2d;
        if !split && !matches!(stage, GpuStage::FrameTotal | GpuStage::Present) {
            return;
        }
        if in_d2d && split {
            unsafe {
                let _ = self.dc.Flush(None, None);
            }
        }
        let idx = inner.cursor % RING_SIZE;
        let slot = &mut inner.slots[idx];
        let Some(pos) = slot.active_stack.iter().rposition(|&(s, _)| s == stage) else {
            return;
        };
        let (_, start_ts) = slot.active_stack.remove(pos);
        if let Ok(end_ts) = slot.alloc_timestamp(&self.device, &self.commands) {
            slot.spans.push((stage, start_ts, end_ts));
        }
    }

    pub fn end_frame(&self, cpu_present_us: f64, stats: FrameStats, push_layers: u32) {
        let mut inner = self.inner.borrow_mut();
        if !inner.in_frame {
            return;
        }
        let idx = inner.cursor % RING_SIZE;
        let slot = &mut inner.slots[idx];
        slot.cpu_total_us = slot
            .frame_start
            .map_or(0.0, |t| t.elapsed().as_secs_f64() * 1_000_000.0);
        slot.cpu_present_us = cpu_present_us;
        slot.stats = stats;
        slot.push_layers = push_layers;
        unsafe {
            self.commands.End(&slot.disjoint);
        }
        slot.in_flight = true;
        inner.in_frame = false;
        inner.cursor = inner.cursor.wrapping_add(1);
    }

    pub fn drain(&self) -> Vec<FrameProfile> {
        unsafe {
            self.commands.Flush();
        }
        let mut inner = self.inner.borrow_mut();
        let start = inner.cursor % RING_SIZE;
        for step in 0..RING_SIZE {
            let idx = (start + step) % RING_SIZE;
            if inner.slots[idx].in_flight {
                let profile = inner.slots[idx].resolve(&self.commands);
                inner.history.push(profile);
            }
        }
        std::mem::take(&mut inner.history)
    }

    pub fn clear_history(&self) {
        let _ = self.drain();
    }
}

impl super::Gpu {
    pub fn enable_profiler(&mut self, split_d2d: bool) -> Result<()> {
        if let Some(p) = &self.profiler {
            p.set_split_d2d(split_d2d);
        } else {
            self.profiler = Some(Box::new(GpuProfiler::new(
                &self.device,
                &self.commands,
                &self.dc,
                split_d2d,
            )?));
        }
        Ok(())
    }

    pub fn drain_profiler(&self) -> Vec<FrameProfile> {
        self.profiler.as_ref().map_or_else(Vec::new, |p| p.drain())
    }

    pub fn clear_profiler(&self) {
        if let Some(p) = &self.profiler {
            p.clear_history();
        }
    }

    pub fn profile_begin_frame(&self) {
        if let Some(p) = &self.profiler {
            p.begin_frame();
        }
    }

    pub fn profile_begin(&self, stage: GpuStage) {
        if let Some(p) = &self.profiler {
            p.begin_stage(stage, self.in_d2d.get());
        }
    }

    pub fn profile_end(&self, stage: GpuStage) {
        if let Some(p) = &self.profiler {
            p.end_stage(stage, self.in_d2d.get());
        }
    }

    pub fn set_frame_push_layers(&self, count: u32) {
        self.frame_push_layers.set(count);
    }
}
