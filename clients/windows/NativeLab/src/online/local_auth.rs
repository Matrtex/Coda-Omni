// 本机桌面客户端进程安全探测与插件本机快捷登录流程，仅读取标准进程名，绝不触碰任何隐私文件。
use super::{
    access::{plain, post, verify, Body, SecretText},
    array,
    engine::Task,
    string,
    transport::escape,
    valid_id, Plugin,
};
use crate::signin::Method;
use windows::Win32::{
    Foundation::CloseHandle,
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DesktopApps {
    pub qq_running: bool,
    pub wechat_running: bool,
}

/// 仅通过标准 Win32 进程快照枚举检查本机是否运行桌面 QQ/TIM 或微信客户端。
pub(super) fn detect_desktop_apps() -> DesktopApps {
    let mut apps = DesktopApps::default();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return apps;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if name.eq_ignore_ascii_case("QQ.exe") || name.eq_ignore_ascii_case("TIM.exe") {
                    apps.qq_running = true;
                } else if name.eq_ignore_ascii_case("WeChat.exe")
                    || name.eq_ignore_ascii_case("Weixin.exe")
                {
                    apps.wechat_running = true;
                }
                if apps.qq_running && apps.wechat_running {
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    apps
}

pub(super) fn unavailable_reason(hint: &str, apps: DesktopApps) -> String {
    let clean = plain(hint, 160);
    if !clean.is_empty() {
        return clean;
    }
    if apps.qq_running {
        "检测到桌面版 QQ 运行中，但新版 QQNT 已关闭本地端口快捷接口；请改用「QQ 扫码登录」或官方网页。".into()
    } else if apps.wechat_running {
        "微信桌面端出于安全策略不开放免扫码接口，请切换到「微信扫码登录」扫码确认。".into()
    } else {
        "未检测到支持快捷登录的本机桌面客户端，请先启动桌面 QQ 或改用扫码登录。".into()
    }
}

// 仅在用户主动选择快捷登录后查询插件。临时会话留在当前任务内，界面只接收账号标签和下标。
pub(super) fn local_login(
    task: &Task,
    plugin: &Plugin,
    choose: impl FnOnce(&[Method]) -> std::result::Result<usize, &'static str>,
) -> std::result::Result<(), String> {
    if !plugin.methods.contains(&Method::Local) {
        return Err("该插件未声明快捷登录".into());
    }
    verify(task, plugin).map_err(str::to_owned)?;
    let row = task
        .http
        .get(&format!(
            "/api/sources/{}/auth/local-accounts",
            escape(&plugin.id)
        ))
        .map_err(str::to_owned)?;
    let token = SecretText::new(string(&row["sessionToken"]));
    let hint = string(&row["hint"]);
    if row["supported"] != true
        || row["protocolAvailable"] != true
        || token.as_str().is_empty()
        || token.as_str().len() > 8192
    {
        return Err(unavailable_reason(&hint, detect_desktop_apps()));
    }
    let mut ids: Vec<String> = Vec::new();
    let mut options = Vec::new();
    for account in array(&row["accounts"]).take(32) {
        let id = string(&account["uin"]);
        if !valid_id(&id) || ids.contains(&id) {
            continue;
        }
        let name = plain(&string(&account["nickname"]), 36);
        let suffix = id
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<String>();
        options.push(Method::Account(
            ids.len(),
            format!("{name}  ·  尾号 {suffix}"),
        ));
        ids.push(id);
    }
    if !task.active() {
        return Err("已取消登录".into());
    }
    if ids.is_empty() {
        return Err(unavailable_reason(&hint, detect_desktop_apps()));
    }
    let index = choose(&options).map_err(str::to_owned)?;
    let id = ids.get(index).ok_or_else(|| "请选择可用账号".to_owned())?;
    post(
        task,
        plugin,
        "local-quick",
        Body::Local {
            uin: id,
            session_token: token.as_str(),
        },
    )
    .map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_reason_prioritizes_plugin_hint_then_desktop_state() {
        let qq = DesktopApps {
            qq_running: true,
            wechat_running: false,
        };
        assert_eq!(unavailable_reason("自定义提示\n换行", qq), "自定义提示换行");
        assert!(unavailable_reason("", qq).contains("QQNT"));
        let wx = DesktopApps {
            qq_running: false,
            wechat_running: true,
        };
        assert!(unavailable_reason("", wx).contains("微信"));
        let none = DesktopApps::default();
        assert!(unavailable_reason("", none).contains("未检测到"));
    }
}
