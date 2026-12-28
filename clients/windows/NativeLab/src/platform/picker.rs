// 使用系统选择器导入本地音乐、目录、插件包、歌单自选封面图片以及歌单 JSON 文件的打开与保存。
use super::*;
use std::os::windows::ffi::OsStringExt;

fn safe_json_filename(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .take(64)
        .collect();
    let stem = cleaned.trim();
    if stem.is_empty() {
        format!("{fallback}.json")
    } else {
        format!("{stem}.json")
    }
}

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
        } else if matches!(c, Cmd::PickDraftCover | Cmd::PickPlaylistCover(_)) {
            options &= !FOS_ALLOWMULTISELECT;
            Common::COMDLG_FILTERSPEC {
                pszName: w!("图片文件"),
                pszSpec: w!("*.jpg;*.jpeg;*.png;*.webp;*.bmp"),
            }
        } else if c == Cmd::ImportPlaylists {
            options &= !FOS_ALLOWMULTISELECT;
            Common::COMDLG_FILTERSPEC {
                pszName: w!("歌单 JSON 文件"),
                pszSpec: w!("*.json"),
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

unsafe fn pick_save_json(hwnd: HWND, default_name: &str) -> Result<PathBuf> {
    let picker: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
    let options = picker.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_DONTADDTORECENT;
    picker.SetOptions(options)?;
    picker.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
        pszName: w!("歌单 JSON 文件"),
        pszSpec: w!("*.json"),
    }])?;
    picker.SetDefaultExtension(w!("json"))?;
    picker.SetFileName(&HSTRING::from(default_name))?;
    crate::watchdog::with_modal_pump(hwnd, || picker.Show(Some(hwnd)))?;
    let item = picker.GetResult()?;
    let path = item.GetDisplayName(SIGDN_FILESYSPATH)?;
    let name = OsString::from_wide(path.as_wide());
    CoTaskMemFree(Some(path.as_ptr().cast()));
    Ok(name.into())
}

pub(super) unsafe fn handle_playlist_cmd(hwnd: HWND, m: &mut Model, c: Cmd) {
    match c {
        Cmd::ImportPlaylists => match pick(hwnd, Cmd::ImportPlaylists) {
            Ok(files) => {
                if let Some(path) = files.into_iter().next() {
                    match m.media.import_playlists_file(&path) {
                        Ok(s) if s.added_playlists == 0 && s.merged_playlists == 0 => {
                            m.shell.notice("文件中没有可新增的本地歌单内容");
                        }
                        Ok(s) => {
                            m.shell.cached = None;
                            m.shell.bump_ui_rev();
                            m.shell.notice(format!(
                                "已导入歌单：新增 {} 个、合并 {} 个、新增 {} 首曲目",
                                s.added_playlists, s.merged_playlists, s.added_songs
                            ));
                        }
                        Err(err) => m.shell.notice(format!("导入失败：{err}")),
                    }
                }
            }
            Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                m.shell.notice("无法打开歌单文件选择器");
            }
            _ => {}
        },
        Cmd::ExportAllPlaylists => {
            if m.media.playlists.is_empty() {
                m.shell.notice("当前没有可导出的本地歌单");
                return;
            }
            match pick_save_json(hwnd, "coda-playlists.json") {
                Ok(path) => match m.media.export_playlists_file(None, &path) {
                    Ok(n) => m.shell.notice(format!("已导出全部 {n} 个歌单 JSON")),
                    Err(err) => m.shell.notice(err),
                },
                Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                    m.shell.notice("无法打开导出文件选择器");
                }
                _ => {}
            }
        }
        Cmd::ExportPlaylist(i) => {
            let Some(pl) = m.media.playlists.get(i) else {
                m.shell.notice("未找到要导出的本地歌单");
                return;
            };
            let default_name = safe_json_filename(&pl.name, "coda-playlist");
            match pick_save_json(hwnd, &default_name) {
                Ok(path) => match m.media.export_playlists_file(Some(i), &path) {
                    Ok(_) => m.shell.notice(format!("已导出歌单「{}」JSON", pl.name)),
                    Err(err) => m.shell.notice(err),
                },
                Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                    m.shell.notice("无法打开导出文件选择器");
                }
                _ => {}
            }
        }
        Cmd::PickDraftCover => match pick(hwnd, Cmd::PickDraftCover) {
            Ok(files) => {
                if let Some(path) = files.into_iter().next() {
                    match crate::media::playlist_cover::process_local_cover_file(&path) {
                        Ok(cover) => {
                            m.shell.draft_playlist_cover = Some(cover);
                            m.shell.bump_ui_rev();
                            m.shell.notice("已选定新建歌单封面预览");
                        }
                        Err(err) => m.shell.notice(format!("封面处理失败，已保留原封面：{err}")),
                    }
                }
            }
            Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                m.shell.notice("无法打开图片选择器");
            }
            _ => {}
        },
        Cmd::PickPlaylistCover(i) => match pick(hwnd, Cmd::PickPlaylistCover(i)) {
            Ok(files) => {
                if let Some(path) = files.into_iter().next() {
                    match crate::media::playlist_cover::process_local_cover_file(&path) {
                        Ok(cover) => match m.media.set_playlist_cover(i, Some(cover)) {
                            Ok(()) => {
                                m.shell.cached = None;
                                m.shell.bump_ui_rev();
                                m.shell.notice("已更新歌单封面（仅离线保存）");
                            }
                            Err(err) => m.shell.notice(err),
                        },
                        Err(err) => m.shell.notice(format!("封面处理失败，已保留原封面：{err}")),
                    }
                }
            }
            Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                m.shell.notice("无法打开图片选择器");
            }
            _ => {}
        },
        _ => {}
    }
}
