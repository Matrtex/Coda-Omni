// 正式通道应用更新确认弹窗：展示版本与完整包大小，用户明确确认后才开始下载并安装重启。
use crate::{
    model::Model,
    paint::{Font::*, *},
    shell::Cmd,
    widgets::label,
};
use windows::core::Result;

pub(super) fn render_app_update_body(
    p: &Paint,
    m: &mut Model,
    x: f32,
    w: f32,
    t: f32,
    c: u32,
    light: bool,
) -> Result<()> {
    p.logo(rect(x, t, 38., 38.), light)?;
    let summary = m.online.release.prompt_summary();
    p.text(
        &summary,
        rect(x + 48., t, (w - 48.).max(1.), 38.),
        14.,
        Bold,
        c,
        0.95,
    )?;
    let notes = if !m.online.release.notes.is_empty() {
        m.online.release.notes.as_str()
    } else {
        "确认后将下载并校验官方完整安装包，安装完成后自动重启，保留个人曲库与配置。"
    };
    p.wrapped(notes, rect(x, t + 48., w, 46.), 12.5, c, 0.72)?;
    label(
        p,
        m,
        rect(x + w - 214., t + 106., 94., 34.),
        "暂不更新",
        Cmd::Dismiss,
    )?;
    label(
        p,
        m,
        rect(x + w - 110., t + 106., 110., 34.),
        "更新并重启",
        Cmd::DesktopUpdate(false),
    )?;
    Ok(())
}
