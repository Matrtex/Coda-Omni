// 指针仅跟随客户区命中。缩放边缘、标题栏和原生编辑框保留系统指针。
use super::*;
use windows::core::PCWSTR;
thread_local! {static SHAPE:std::cell::Cell<PCWSTR>=const{std::cell::Cell::new(IDC_ARROW)};}
fn shape(hit: Option<Action>) -> PCWSTR {
    match hit {
        None | Some(Action::Do(Cmd::Block | Cmd::CloseDroplet | Cmd::LyricArea)) => IDC_ARROW,
        Some(Action::Do(Cmd::Input(Edit::Search))) => IDC_IBEAM,
        Some(Action::Do(Cmd::PanelThumb | Cmd::Scrollbar(_)) | Action::Grab) => IDC_SIZENS,
        Some(Action::Pan) => IDC_SIZEALL,
        Some(_) => IDC_HAND,
    }
}
pub fn reset() {
    SHAPE.set(IDC_ARROW);
}
pub fn apply() {
    unsafe {
        if let Ok(icon) = LoadCursorW(None, SHAPE.get()) {
            SetCursor(Some(icon));
        }
    }
}
pub fn update(m: &Model) {
    let next = shape(m.hit(m.cursor.0, m.cursor.1));
    if next != SHAPE.get() {
        SHAPE.set(next);
        apply();
    }
}
#[test]
fn hand_and_edit_cursor_are_local_to_hits() {
    assert_eq!(shape(None), IDC_ARROW);
    assert_eq!(shape(Some(Action::Toggle)), IDC_HAND);
    assert_eq!(shape(Some(Action::Do(Cmd::Input(Edit::Search)))), IDC_IBEAM);
}
