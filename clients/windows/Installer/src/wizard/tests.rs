// 使用隐藏的原生对话框验证安装、更新和卸载状态，不启动安装事务。
use super::*;
use windows::Win32::{
    Foundation::RECT,
    UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled},
};

struct HiddenDialog(HWND);

impl Drop for HiddenDialog {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

use crate::{
    health::{allows_relocation, InstallHealth, LocationIssue, RepairReason},
    registration::Digests,
};

fn fixture(uninstall: bool, old: Option<&str>, health: InstallHealth) -> Wizard {
    let target = PathBuf::from(r"C:\Users\ExampleTester\AppData\Local\Programs").join(PRODUCT);
    let entry = old.map(|version| Entry {
        path: target.clone(),
        version: version.to_owned(),
        digests: match health {
            InstallHealth::Legacy => Digests::Legacy,
            InstallHealth::NeedsRepair(RepairReason::IncompleteRegistration) => Digests::Incomplete,
            _ => Digests::Verified {
                manifest: String::new(),
                stub: String::new(),
            },
        },
    });
    let fresh_like = allows_relocation(health);
    Wizard::new(
        Request {
            target,
            interactive: true,
            uninstall,
            restart: !uninstall,
            links: shell::Links {
                menu: true,
                desktop: fresh_like,
            },
        },
        entry.as_ref(),
        health,
    )
}

unsafe fn create(state: &Wizard) -> Result<HiddenDialog> {
    InitCommonControlsEx(&INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_PROGRESS_CLASS,
    })
    .ok()?;
    let hwnd = CreateDialogParamW(
        Some(GetModuleHandleW(None)?.into()),
        PCWSTR(101 as _),
        None,
        Some(dialog),
        LPARAM(state as *const _ as isize),
    )?;
    assert!(!IsWindowVisible(hwnd).as_bool());
    Ok(HiddenDialog(hwnd))
}

unsafe fn shown(win: HWND, id: i32) -> bool {
    GetWindowLongW(GetDlgItem(Some(win), id).unwrap(), GWL_STYLE) as u32 & WS_VISIBLE.0 != 0
}

unsafe fn rect(win: HWND, id: i32) -> Result<RECT> {
    let mut r = RECT::default();
    GetWindowRect(GetDlgItem(Some(win), id)?, &mut r)?;
    Ok(r)
}

#[test]
fn native_dialog_states() -> Result<()> {
    for (uninstall, old, health) in [
        (false, None, InstallHealth::Fresh),
        (false, Some("0.1.17"), InstallHealth::StaleRegistration),
        (false, Some("0.0.1"), InstallHealth::Healthy),
        (false, Some("0.0.1"), InstallHealth::Legacy),
        (false, Some(env!("SETUP_VERSION")), InstallHealth::Healthy),
        (
            false,
            Some("0.1.17"),
            InstallHealth::NeedsRepair(RepairReason::MissingManifest),
        ),
        (
            false,
            Some("0.1.17"),
            InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
        ),
        (
            false,
            Some("0.1.17"),
            InstallHealth::RelocateRequired(LocationIssue::ReparsePoint),
        ),
        (
            false,
            Some("0.1.17"),
            InstallHealth::RelocateRequired(LocationIssue::NotDirectory),
        ),
        (
            false,
            Some("0.1.17"),
            InstallHealth::RelocateRequired(LocationIssue::SameNameDirectory),
        ),
        (
            false,
            Some("0.1.17"),
            InstallHealth::RelocateRequired(LocationIssue::PermissionDenied),
        ),
        (true, Some("0.0.1"), InstallHealth::Healthy),
    ] {
        let wizard = fixture(uninstall, old, health);
        let editable = !uninstall && allows_relocation(health);
        unsafe {
            let window = create(&wizard)?;
            let win = window.0;
            let default = if uninstall { IDCANCEL.0 } else { IDOK.0 };
            assert_eq!(GetFocus(), GetDlgItem(Some(win), default)?);
            assert_eq!(
                SendMessageW(win, DM_GETDEFID, None, None).0 as i32 & 0xffff,
                default
            );
            assert_eq!(shown(win, BROWSE), editable);
            assert_eq!(
                shown(win, REMOVE),
                !uninstall && health == InstallHealth::Healthy
            );
            assert_eq!(shown(win, STATUS), uninstall);
            assert_eq!(shown(win, START), !uninstall);
            assert!(!shown(win, PROGRESS));
            let location = GetDlgItem(Some(win), LOCATION)?;
            let style = GetWindowLongW(location, GWL_STYLE);
            assert_eq!(style & ES_READONLY != 0, !editable);
            assert_eq!(IsDlgButtonChecked(win, MENU), BST_CHECKED.0);
            assert_eq!(
                IsDlgButtonChecked(win, DESKTOP) == BST_CHECKED.0,
                allows_relocation(health)
            );
            assert_eq!(IsDlgButtonChecked(win, START) == BST_CHECKED.0, !uninstall);
            assert!(rect(win, LOGO)?.right < rect(win, HEADING)?.left);
            assert!(rect(win, HEADING)?.bottom <= rect(win, SUBTITLE)?.top);
            let path = rect(win, LOCATION)?;
            let browse = rect(win, BROWSE)?;
            if editable {
                assert_eq!(
                    GetNextDlgTabItem(win, Some(location), false)?,
                    GetDlgItem(Some(win), BROWSE)?
                );
                assert!(path.right < browse.left);
                assert!(path.bottom - path.top <= browse.bottom - browse.top);
            } else {
                assert!(path.right > browse.left && path.right <= browse.right);
            }
            assert!(rect(win, START)?.bottom <= rect(win, IDOK.0)?.top);
            wizard.set_busy(win, true);
            assert!(!shown(win, START));
            assert!(shown(win, STATUS) && shown(win, PROGRESS));
            assert!(!IsWindowEnabled(GetDlgItem(Some(win), IDOK.0)?).as_bool());
            wizard
                .sender
                .send(Update::Progress(37, "正在检查文件…".into()))
                .unwrap();
            wizard.poll(win);
            assert_eq!(
                SendDlgItemMessageW(win, PROGRESS, PBM_GETPOS, WPARAM(0), LPARAM(0)).0,
                37
            );
            wizard.set_busy(win, false);
            assert_eq!(GetFocus(), GetDlgItem(Some(win), default)?);
            assert_eq!(shown(win, START), !uninstall);
            assert_eq!(shown(win, STATUS), uninstall);
            assert!(!shown(win, PROGRESS));
        }
    }
    Ok(())
}

#[test]
fn location_field_round_trips_default_path() -> Result<()> {
    let wizard = fixture(false, None, InstallHealth::Fresh);
    unsafe {
        let window = create(&wizard)?;
        let win = window.0;
        let mut location = vec![0u16; 32768];
        let n = GetDlgItemTextW(win, LOCATION, &mut location) as usize;
        let path = String::from_utf16(&location[..n])?;
        assert_eq!(path, wizard.request.target.to_string_lossy());
        assert!(crate::paths::local(std::path::Path::new(&path)).is_ok());
    }
    Ok(())
}
