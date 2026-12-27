// 使用系统选择器导入本地音乐、目录和用户选定的插件包。
use super::*;
use std::os::windows::ffi::OsStringExt;
pub(super) unsafe fn pick(hwnd: HWND, c: Cmd) -> Result<Vec<PathBuf>> {
    let picker: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    let mut options =
        picker.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_ALLOWMULTISELECT | FOS_DONTADDTORECENT;
    if matches!(c, Cmd::Folder | Cmd::Migrate) {
        options |= FOS_PICKFOLDERS;
    } else {
        let spec = if c == Cmd::LxFile {
            Common::COMDLG_FILTERSPEC {
                pszName: w!("洛雪自定义音源 (LX)"),
                pszSpec: w!("*.js"),
            }
        } else if c == Cmd::PluginFile {
            Common::COMDLG_FILTERSPEC {
                pszName: w!("音乐插件"),
                pszSpec: w!("*.codaplugin;*.qplug;*.js"),
            }
        } else {
            Common::COMDLG_FILTERSPEC {
                pszName: w!("音乐文件"),
                pszSpec: w!("*.wav;*.mp3;*.flac;*.ogg;*.m4a;*.aac;*.wma"),
            }
        };
        picker.SetFileTypes(&[spec])?;
    }
    picker.SetOptions(options)?;
    crate::watchdog::with_modal_pump(hwnd, || picker.Show(Some(hwnd)))?;
    let files = picker.GetResults()?;
    let mut all = vec![];
    for i in 0..files.GetCount()? {
        let path = files.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let name = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.as_ptr().cast()));
        all.push(name.into());
    }
    Ok(all)
}
