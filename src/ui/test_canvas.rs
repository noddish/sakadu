//! 시험용 가짜 그림판: 그린 것을 적어 두기만 한다 (글자 폭은 한 글자에 7)

use super::Canvas;
use crate::draw::{Color, Font, R};
use std::cell::RefCell;

#[derive(Default)]
pub(crate) struct Rec {
    pub texts: RefCell<Vec<String>>,
    /// 글자마다 받은 자리 (texts와 같은 순서)
    pub text_rects: RefCell<Vec<R>>,
    /// 글자마다 받은 색 (texts와 같은 순서)
    pub text_colors: RefCell<Vec<Color>>,
    /// 글자마다 그때 그릴 수 있던 자리 (texts와 같은 순서). 자르지 않았으면 None
    pub text_clips: RefCell<Vec<Option<R>>>,
    clips: RefCell<Vec<R>>,
    /// 아이콘 (번호, 자리, 색)
    pub glyphs: RefCell<Vec<(u16, R, Color)>>,
    /// 둥근 면 (자리, 색)
    pub rounds: RefCell<Vec<(R, Color)>>,
    /// 둥근 테두리
    pub strokes: RefCell<Vec<R>>,
    /// 둥글지 않은 면 (칸 나누기 모양은 이것으로 그린다)
    pub flats: RefCell<Vec<R>>,
}

impl Canvas for Rec {
    fn fill(&self, r: R, _: Color) {
        self.flats.borrow_mut().push(r);
    }
    fn fill_round(&self, r: R, _: f32, c: Color) {
        self.rounds.borrow_mut().push((r, c));
    }
    fn stroke_round(&self, r: R, _: f32, _: Color, _: f32) {
        self.strokes.borrow_mut().push(r);
    }
    fn text(&self, s: &str, r: R, _: Font, c: Color) {
        self.texts.borrow_mut().push(s.to_string());
        self.text_rects.borrow_mut().push(r);
        self.text_colors.borrow_mut().push(c);
        self.text_clips.borrow_mut().push(self.clips.borrow().last().copied());
    }
    fn measure(&self, s: &str, _: Font) -> f32 {
        s.chars().count() as f32 * 7.0
    }
    fn glyph(&self, g: u16, r: R, _: bool, c: Color) {
        self.glyphs.borrow_mut().push((g, r, c));
    }
    fn glyph_font(&self, g: u16, r: R, _: Font, c: Color) {
        self.glyphs.borrow_mut().push((g, r, c));
    }
    fn clip(&self, r: R) {
        self.clips.borrow_mut().push(r);
    }
    fn unclip(&self) {
        self.clips.borrow_mut().pop();
    }
}
