// 热搜条在松手时确认词条，产生横向拖动后不再触发搜索。
use super::Mosaic;

pub(super) struct Press {
    x: f32,
    y: f32,
    base: f32,
    word: Option<usize>,
    dragging: bool,
}

impl Mosaic {
    pub(crate) fn holding_hot(&self) -> bool {
        self.hot_press.is_some()
    }

    pub(crate) fn begin_hot(&mut self, x: f32, y: f32) -> bool {
        if !self.hot_strip_contains(x, y) {
            return false;
        }
        self.hot_press = Some(Press {
            x,
            y,
            base: self.hot_offset,
            word: self.hot_word_at(x, y),
            dragging: false,
        });
        true
    }

    pub(crate) fn move_hot(&mut self, x: f32, y: f32) {
        let Some(p) = &mut self.hot_press else { return };
        let dx = x - p.x;
        p.dragging |= self.hot_max > 1. && dx.abs() > 6. && dx.abs() >= (y - p.y).abs();
        if p.dragging {
            self.hot_offset = (p.base - dx).clamp(0., self.hot_max);
        }
    }

    pub(crate) fn finish_hot(&mut self, x: f32, y: f32) -> Option<usize> {
        self.move_hot(x, y);
        let p = self.hot_press.take()?;
        p.word
            .filter(|&word| !p.dragging && self.hot_word_at(x, y) == Some(word))
    }

    pub(crate) fn cancel_hot(&mut self) {
        self.hot_press = None;
    }
}

#[test]
fn tap_drag_return_and_lost_capture() {
    let strip = super::rect(10., 30., 160., 32.);
    let mut m = Mosaic {
        hot_strip: Some(strip),
        hot_rects: vec![(3, strip)],
        hot_max: 300.,
        hot_offset: 15.,
        ..Default::default()
    };
    assert!(!m.begin_hot(9., 48.));
    assert!(m.begin_hot(100., 48.));
    assert_eq!(m.finish_hot(94., 48.), Some(3));
    assert!(m.begin_hot(100., 48.));
    m.move_hot(89., 47.);
    assert_eq!(m.hot_offset, 26.);
    m.move_hot(-300., 48.);
    assert_eq!(m.hot_offset, 300.);
    assert_eq!(m.finish_hot(100., 48.), None);
    assert_eq!(m.hot_offset, 15.);
    assert!(m.begin_hot(100., 48.));
    m.cancel_hot();
    assert!(!m.holding_hot());
    assert_eq!(m.finish_hot(100., 48.), None);
}

// 搜索框保留原生输入焦点。热词整排同相淡入，网络延迟只影响开始时间。
#[derive(Default)]
pub(crate) struct Reveal {
    pub focus: f32,
    pub words: f32,
}
fn advance(value: f32, show: bool, dt: f32) -> f32 {
    (value + if show { dt / 0.14 } else { -dt / 0.105 }).clamp(0., 1.)
}
impl crate::model::Model {
    fn search_visibility(&self) -> (bool, bool) {
        use crate::{model::Page, shell::Edit};
        let focused = matches!(self.page, Page::Wall | Page::Search)
            && self.shell.edit == Some(Edit::Search)
            && !self.mosaic.search_blurred;
        (
            focused,
            super::hub::should_show_hot_words(
                focused && !self.mosaic.suggest.visible(),
                self.mosaic.is_input_empty(&self.shell.query),
                self.mosaic.library_only,
                self.page == Page::Search && !self.shell.query.trim().is_empty(),
                self.online.hot_words.len(),
            ),
        )
    }
    pub(crate) fn revealing_search(&self) -> bool {
        let (focus, words) = self.search_visibility();
        let r = &self.mosaic.reveal;
        r.focus != u8::from(focus) as f32 || r.words != u8::from(words) as f32
    }
    pub(crate) fn tick_search(&mut self, dt: f32) {
        let (focus, words) = self.search_visibility();
        let r = &mut self.mosaic.reveal;
        r.focus = advance(r.focus, focus, dt);
        r.words = advance(r.words, words, dt);
    }
}
impl Mosaic {
    pub(super) fn word_down(&self, i: usize) -> bool {
        self.hot_press
            .as_ref()
            .is_some_and(|p| p.word == Some(i) && !p.dragging)
    }
}
#[test]
fn focus_and_late_suggestions_fade_without_restarting() {
    use crate::{
        model::{Model, Page},
        shell::Edit,
    };
    let mut m = Model::new();
    m.page = Page::Wall;
    m.shell.edit = Some(Edit::Search);
    assert!(m.revealing_search());
    m.tick_search(0.14);
    assert_eq!(m.mosaic.reveal.focus, 1.);
    assert_eq!(m.mosaic.reveal.words, 0.);
    m.online.hot_words.push("推荐".into());
    m.tick_search(0.07);
    assert!((m.mosaic.reveal.words - 0.5).abs() < 0.001);
    m.mosaic.set_draft_empty(Some(false));
    m.tick_search(0.021);
    assert!((m.mosaic.reveal.words - 0.3).abs() < 0.001);
    m.mosaic.set_draft_empty(Some(true));
    m.tick_search(0.014);
    assert!((m.mosaic.reveal.words - 0.4).abs() < 0.001);
    m.tick_search(0.14);
    assert!(!m.revealing_search());
    m.shell.edit = None;
    m.tick_search(0.11);
    assert_eq!(m.mosaic.reveal.words, 0.);
    assert_eq!(m.mosaic.reveal.focus, 0.);
}
