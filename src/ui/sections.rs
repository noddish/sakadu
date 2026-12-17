//! 분류 방법 (#120)의 목록 배치: 묶음마다 머리글 줄이 있고 그 아래에 그 묶음의 칸이 놓인다.
//!
//! Grid(같은 크기의 칸)를 감싼다: 묶음이 없으면 모든 계산이 Grid와 똑같고(시험으로 지킨다),
//! 묶음이 있으면 머리글 높이만큼 밀리고 묶음마다 새 줄에서 시작한다.
//! 목록 보기(가로로 넘어가는 보기)는 묶음을 순서로만 보이고 머리글은 두지 않는다.
//!
//! 맨 위 고정 (#122): 고정한 항목은 보이는 목록 맨 앞에 모인다 (pane::order).
//! - 분류를 켜지 않은 여러 칸 보기(타일·아이콘)에서는 고정한 항목이 제 줄을 쓰고, 나머지는 새 줄에서 시작한다 (머리글 없는 두 묶음)
//! - 고정한 항목(분류를 켰으면 '고정됨' 머리글까지)은 스크롤해도 목록 위에 남고 다른 항목이 그 아래로 지나간다 (엑셀의 틀 고정).
//!   그 묶음이 목록 높이의 FREEZE_MAX보다 크면 따라오지 않고 함께 스크롤한다. 스크롤하지 않았을 때의 자리는 따라오든 않든 같다

use super::{Grid, scroll_metrics};
use crate::draw::R;
use crate::group::Section;
use crate::pane::Tab;
use std::ops::Range;

/// 묶음 머리글 줄의 높이
pub const GROUP_HEAD_H: f32 = 32.0;

/// 따라오는 고정 묶음은 목록 높이의 이만큼까지: 넘으면 함께 스크롤한다 (많이 고정하면 나머지를 볼 자리가 없다)
pub const FREEZE_MAX: f32 = 0.5;

/// 목록 위에서부터 `band`만큼 차지하는 고정 묶음이 따라올지 (`list_h`: 목록 높이). 맥 앱도 이 규칙을 쓴다
pub fn freezes(band: f32, list_h: f32) -> bool {
    band <= list_h * FREEZE_MAX
}

struct Sec {
    start: usize,
    len: usize,
    /// 머리글의 위 끝 (첫 머리글이 0, 스크롤하지 않은 자리)
    top: f32,
    /// 머리글 높이. 고정한 항목만 제 줄을 쓰는 묶음(분류를 켜지 않은 여러 칸 보기)은 머리글이 없어 0
    head: f32,
}

/// 목록에서 가리킨 곳
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// 보이는 목록의 그 번째 항목
    Item(usize),
    /// 그 번째 묶음의 머리글
    Header(usize),
}

pub struct Sectioned {
    pub grid: Grid,
    secs: Vec<Sec>,
    /// 보이는 목록 맨 앞의 고정한 항목 수 (맨 위 고정)
    pins: usize,
    /// 고정 묶음이 따라오면 그 아래 끝의 y: 이 위는 스크롤과 상관없이 고정한 항목의 자리다. 따라오지 않으면 None
    band: Option<f32>,
}

/// 칸 크기·방향처럼 묶음과 상관없는 것은 Grid 그대로 쓴다 (자리를 묻는 것은 아래의 같은 이름이 가린다)
impl std::ops::Deref for Sectioned {
    type Target = Grid;
    fn deref(&self) -> &Grid {
        &self.grid
    }
}

impl Sectioned {
    pub fn new(grid: Grid, sections: &[Section]) -> Sectioned {
        let mut secs = Vec::new();
        if !grid.horiz {
            let mut top = 0.0;
            for s in sections {
                let head = if s.head { GROUP_HEAD_H } else { 0.0 };
                secs.push(Sec { start: s.start, len: s.len, top, head });
                top += head + s.len.div_ceil(grid.cols.max(1)) as f32 * grid.cell_h;
            }
        }
        Sectioned { grid, secs, pins: 0, band: None }
    }

    /// 탭의 목록 배치: 분류 묶음과 맨 위 고정까지 넣는다. 그리기·누른 곳 찾기·스크롤이 모두 이것을 쓴다 (list: 목록 자리)
    pub fn of_tab(grid: Grid, tab: &Tab, list: R) -> Sectioned {
        // 목록 보기(가로로 넘기는 열)에는 머리글 자리가 없다. 공유 구역(#145)이 있으면 위에서 아래로 늘어놓아
        // 구역 머리글(펼치기·접기, 다른 서버의 '눌러서 열기')이 보이고 눌리게 한다
        let grid = if grid.horiz && !tab.zones.is_empty() { Grid::of(list, crate::pane::ViewMode::Small) } else { grid };
        Sectioned::with_pins(grid, tab.shown_sections(), tab.pinned(), tab.view.len(), list)
    }

    /// 맨 위 고정까지 넣은 배치. pinned: 보이는 목록 맨 앞의 고정한 항목 수, n: 보이는 항목 수,
    /// list: 목록 자리 (고정 묶음이 따라오기에 너무 큰지 그 높이와 견준다)
    pub fn with_pins(grid: Grid, sections: &[Section], pinned: usize, n: usize, list: R) -> Sectioned {
        let mut s = Sectioned::new(grid, sections);
        let pinned = pinned.min(n);
        if grid.horiz || pinned == 0 {
            return s;
        }
        let cols = s.cols();
        // 분류를 켜지 않은 여러 칸 보기: 고정한 항목이 제 줄을 쓰고 나머지는 새 줄에서 (머리글 없는 두 묶음)
        if s.secs.is_empty() && cols > 1 {
            let mut top = 0.0;
            for (start, len) in [(0, pinned), (pinned, n - pinned)] {
                if len > 0 {
                    s.secs.push(Sec { start, len, top, head: 0.0 });
                    top += len.div_ceil(cols) as f32 * grid.cell_h;
                }
            }
        }
        // 고정 묶음의 높이. 분류를 켰으면 첫 묶음('고정됨')이 바로 고정한 항목들이다
        let h = match s.secs.first() {
            None => pinned.div_ceil(cols) as f32 * grid.cell_h,
            Some(f) if f.start == 0 && f.len == pinned => f.head + s.rows(f) as f32 * grid.cell_h,
            Some(_) => return s,
        };
        s.pins = pinned;
        let bottom = grid.oy + h;
        if freezes(bottom - list.t, list.h()) {
            s.band = Some(bottom);
        }
        s
    }

    /// 묶음으로 나눠 놓였는지 (분류를 켰거나, 여러 칸 보기에서 고정한 항목이 제 줄을 쓸 때). 위·아래 키가 묶음을 따라 움직인다
    pub fn grouped(&self) -> bool {
        !self.secs.is_empty()
    }

    pub fn headers(&self) -> usize {
        self.secs.len()
    }

    /// 그 번째 묶음에 머리글 줄이 있는지 (분류 방법의 묶음만 있다)
    pub fn has_header(&self, k: usize) -> bool {
        self.secs.get(k).is_some_and(|s| s.head > 0.0)
    }

    fn cols(&self) -> usize {
        self.grid.cols.max(1)
    }

    /// 따라오는 고정 묶음의 항목 수 (따라오지 않으면 0)
    fn frozen(&self) -> usize {
        if self.band.is_some() { self.pins } else { 0 }
    }

    /// 스크롤해도 제자리에 있는 항목들 (따라오는 고정 묶음). 없으면 빈 범위
    pub fn frozen_items(&self) -> Range<usize> {
        0..self.frozen()
    }

    /// 그 항목이 따라오는 고정 묶음에 있는지
    pub fn is_frozen(&self, vi: usize) -> bool {
        vi < self.frozen()
    }

    /// 따라오는 고정 묶음의 자리 (목록 위 끝부터 묶음 아래 끝까지). 따라오지 않으면 None
    pub fn band(&self, list: R) -> Option<R> {
        self.band.map(|b| R::new(list.l, list.t, list.r, b))
    }

    /// 따라오는 고정 묶음이 가리는 높이: 스크롤해 지나가는 항목은 이만큼 아래부터 보인다. 따라오지 않으면 0
    pub fn band_h(&self, list: R) -> f32 {
        self.band.map_or(0.0, |b| b - list.t)
    }

    /// 스크롤해 지나가는 항목이 보이는 자리: 따라오는 묶음의 아래
    pub fn below_band(&self, list: R) -> R {
        match self.band {
            Some(b) => R::new(list.l, b.max(list.t), list.r, list.b.max(b)),
            None => list,
        }
    }

    /// 고정 묶음 아래 경계선의 y (그 아래 1px에 긋는다): 묶음이 따라오며 그 아래로 다른 항목이 지나갈 때(스크롤했을 때)는 늘,
    /// 여러 칸 보기에서 고정한 항목이 제 줄을 쓰면 스크롤하지 않았어도. 그 밖에는 None:
    /// 스크롤하지 않은 자세히 보기의 선은 마지막 고정 줄이 그리고 (ui::paint), 분류를 켰으면 다음 머리글이 나눈다
    pub fn pin_line(&self, scroll: f32) -> Option<f32> {
        if self.pins == 0 {
            return None;
        }
        if let Some(b) = self.band
            && scroll > 0.0
        {
            return Some(b);
        }
        let first = self.secs.first().filter(|f| f.head == 0.0 && f.len == self.pins && self.secs.len() > 1)?;
        Some(self.band.unwrap_or(self.grid.oy + first.top + self.rows(first) as f32 * self.grid.cell_h - scroll))
    }

    /// 화면의 y를 스크롤하지 않은 자리로 (네모 고르기의 끝점): 따라오는 묶음 위는 그대로, 그 아래는 스크롤만큼 더한다
    pub fn unscrolled_y(&self, y: f32, scroll: f32) -> f32 {
        match self.band {
            Some(b) if y < b => y,
            _ => y + scroll,
        }
    }

    /// unscrolled_y의 반대: 스크롤하지 않은 자리를 지금 화면으로. 묶음 아래로 가려진 자리는 묶음의 아래 끝에 둔다
    pub fn scrolled_y(&self, y: f32, scroll: f32) -> f32 {
        match self.band {
            Some(b) if y < b => y,
            Some(b) => (y - scroll).max(b),
            None => y - scroll,
        }
    }

    /// 그 항목이 든 묶음
    fn sec_of(&self, vi: usize) -> usize {
        self.secs.partition_point(|s| s.start <= vi).saturating_sub(1)
    }

    /// 그 높이(스크롤하지 않은 자리, 첫 머리글의 위가 0)에 걸친 묶음
    fn sec_at(&self, y: f32) -> usize {
        self.secs.partition_point(|s| s.top <= y).saturating_sub(1)
    }

    fn rows(&self, s: &Sec) -> usize {
        s.len.div_ceil(self.cols())
    }

    pub fn item(&self, vi: usize, scroll: f32) -> R {
        // 따라오는 고정 묶음의 항목은 스크롤과 상관없이 제자리
        let scroll = if self.is_frozen(vi) { 0.0 } else { scroll };
        if !self.grouped() {
            return self.grid.item(vi, scroll);
        }
        let s = &self.secs[self.sec_of(vi)];
        let local = vi.saturating_sub(s.start);
        let g = &self.grid;
        let x = g.ox + (local % self.cols()) as f32 * g.cell_w;
        let y = g.oy + s.top + s.head + (local / self.cols()) as f32 * g.cell_h - scroll;
        R::new(x, y, x + g.cell_w, y + g.cell_h)
    }

    /// 그 번째 묶음의 머리글 줄 (칸들이 놓이는 폭 전체). 머리글이 없는 묶음은 높이 0
    pub fn header(&self, k: usize, scroll: f32) -> R {
        let g = &self.grid;
        // 따라오는 고정 묶음의 머리글('고정됨')도 제자리
        let scroll = if k == 0 && self.band.is_some() { 0.0 } else { scroll };
        let y = g.oy + self.secs[k].top - scroll;
        R::new(g.ox, y, g.ox + self.cols() as f32 * g.cell_w, y + self.secs[k].head)
    }

    /// 그 묶음의 항목들 (보이는 목록의 구간)
    pub fn items(&self, k: usize) -> Range<usize> {
        self.secs[k].start..self.secs[k].start + self.secs[k].len
    }

    pub fn spot(&self, x: f32, y: f32, scroll: f32, n: usize) -> Option<Spot> {
        if let Some(b) = self.band
            && y < b
        {
            // 따라오는 고정 묶음 위: 스크롤하지 않은 자리로 찾는다. 그 아래로 지나가 가려진 항목은 누를 수 없다
            let frozen = self.frozen();
            return self.spot_scrolled(x, y, 0.0, n).filter(|s| match *s {
                Spot::Item(vi) => vi < frozen,
                Spot::Header(k) => k == 0,
            });
        }
        self.spot_scrolled(x, y, scroll, n)
    }

    fn spot_scrolled(&self, x: f32, y: f32, scroll: f32, n: usize) -> Option<Spot> {
        if !self.grouped() {
            return self.grid.at(x, y, scroll, n).map(Spot::Item);
        }
        let g = &self.grid;
        let (fx, fy) = ((x - g.ox) / g.cell_w, y - g.oy + scroll);
        if fx < 0.0 || fy < 0.0 || fx as usize >= self.cols() {
            return None;
        }
        let k = self.sec_at(fy);
        let s = &self.secs[k];
        let below = fy - s.top - s.head;
        if below < 0.0 {
            return Some(Spot::Header(k));
        }
        let local = (below / g.cell_h) as usize * self.cols() + fx as usize;
        (local < s.len && s.start + local < n).then_some(Spot::Item(s.start + local))
    }

    /// 그 자리의 항목 (머리글·빈 곳은 None)
    pub fn at(&self, x: f32, y: f32, scroll: f32, n: usize) -> Option<usize> {
        match self.spot(x, y, scroll, n) {
            Some(Spot::Item(vi)) => Some(vi),
            _ => None,
        }
    }

    /// 스크롤 방향으로 잰 전체 내용 길이
    pub fn content(&self, n: usize) -> f32 {
        match self.secs.last() {
            // 아래 여백은 Grid와 같다 (타일 12, 아이콘 4)
            Some(s) => s.top + s.head + self.rows(s) as f32 * self.grid.cell_h + self.grid.content(0),
            None => self.grid.content(n),
        }
    }

    /// 화면에 보이는 항목 범위 (넉넉하게). 고정 묶음이 따라오면 그 아래로 지나가는 항목만 (묶음의 항목은 frozen_items)
    pub fn visible(&self, list: R, scroll: f32, n: usize) -> Range<usize> {
        let list = self.below_band(list);
        let range = if !self.grouped() {
            self.grid.visible(list, scroll, n)
        } else {
            let g = &self.grid;
            let top = scroll - (g.oy - list.t);
            let edge = |y: f32, round_up: bool| {
                let s = &self.secs[self.sec_at(y)];
                let rows = (y - s.top - s.head) / g.cell_h;
                let rows = if round_up { rows.ceil() + 1.0 } else { rows.floor() }.max(0.0) as usize;
                (s.start + rows * self.cols()).min(s.start + s.len)
            };
            edge(top, false).min(n)..edge(top + list.h(), true).min(n)
        };
        range.start.max(self.frozen()).min(range.end)..range.end
    }

    /// 화면에 걸친 머리글들 (따라오는 '고정됨' 머리글은 빼고). 머리글이 없는 묶음도 들어 있다: has_header로 거른다
    pub fn visible_headers(&self, list: R, scroll: f32) -> Range<usize> {
        if !self.grouped() {
            return 0..0;
        }
        let list = self.below_band(list);
        let top = scroll - (self.grid.oy - list.t);
        self.sec_at(top)..self.sec_at(top + list.h()) + 1
    }

    /// 스크롤 막대 (트랙, 손잡이). 넘치지 않으면 None
    pub fn bar(&self, list: R, n: usize, scroll: f32) -> Option<(R, R)> {
        if self.grouped() { scroll_metrics(list, self.content(n), scroll) } else { self.grid.bar(list, n, scroll) }
    }

    /// 그 항목 위에 함께 보여야 할 머리글의 높이: 묶음의 첫 줄이면 머리글 높이, 아니면 0.
    /// 커서를 따라 스크롤할 때 첫 줄로 올라가면 머리글까지 보인다
    pub fn lead(&self, vi: usize) -> f32 {
        if !self.grouped() {
            return 0.0;
        }
        let s = &self.secs[self.sec_of(vi)];
        if vi - s.start < self.cols() { s.head } else { 0.0 }
    }

    /// 위 키: 같은 열의 윗줄. 묶음의 첫 줄이면 앞 묶음의 마지막 줄로 (그 열이 비었으면 마지막 항목)
    pub fn up(&self, vi: usize) -> usize {
        let k = self.sec_of(vi);
        let s = &self.secs[k];
        let (cols, local) = (self.cols(), vi - s.start);
        if local >= cols {
            return vi - cols;
        }
        // 빈 묶음(항목이 없는 공유 구역의 머리글)은 건너뛴다
        let Some(p) = self.secs[..k].iter().rev().find(|p| p.len > 0) else { return vi };
        (p.start + (self.rows(p) - 1) * cols + local).min(p.start + p.len - 1)
    }

    /// 아래 키: 같은 열의 아랫줄. 아랫줄의 그 열이 비었으면 묶음의 마지막 항목, 묶음의 마지막 줄이면 다음 묶음의 첫 줄로
    pub fn down(&self, vi: usize) -> usize {
        let k = self.sec_of(vi);
        let s = &self.secs[k];
        let (cols, local) = (self.cols(), vi - s.start);
        if local + cols < s.len {
            return vi + cols;
        }
        if local / cols < (s.len - 1) / cols {
            return s.start + s.len - 1;
        }
        match self.secs[k + 1..].iter().find(|n| n.len > 0) {
            Some(next) => next.start + (local % cols).min(next.len - 1),
            None => vi,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::ViewMode;

    /// 목록 보기(가로)에서도 공유 구역(#145)이 있으면 위에서 아래로 늘어놓아 구역 머리글이 남는다
    #[test]
    fn list_view_keeps_shared_zone_headers() {
        use crate::listing::{Entry, Kind};
        use crate::pane::{Location, Sort, Zone, ZoneState};
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.zones = vec![Zone { name: "봄".into(), folder: "C:\\봄".into(), state: ZoneState::Ask, collapsed: false, cut: 0 }];
        t.set_entries(vec![Entry::from_str("a.txt", Kind::File)], Sort::default(), false);
        let grid = Sectioned::of_tab(Grid::of(list(), ViewMode::List), &t, list());
        assert!(!grid.horiz && grid.grouped(), "the zone header has a place");
        t.zones.clear();
        t.set_entries(vec![Entry::from_str("a.txt", Kind::File)], Sort::default(), false);
        assert!(Sectioned::of_tab(Grid::of(list(), ViewMode::List), &t, list()).horiz, "no zones: the list view stays sideways");
    }

    fn list() -> R {
        R::new(10.0, 50.0, 710.0, 450.0)
    }

    fn secs(lens: &[usize]) -> Vec<Section> {
        let mut start = 0;
        lens.iter()
            .map(|&len| {
                start += len;
                Section { start: start - len, len, label: String::new(), head: true, zone: 0 }
            })
            .collect()
    }

    /// 묶음이 없으면 Grid와 한 치도 다르지 않다: 분류를 켜지 않은 목록은 예전 그대로다
    #[test]
    fn without_sections_it_is_the_grid() {
        for view in ViewMode::ALL {
            let grid = Grid::of(list(), view);
            let s = Sectioned::new(grid, &[]);
            assert!(!s.grouped());
            let n = 137;
            for scroll in [0.0, 33.0, 400.0] {
                assert_eq!(s.content(n), grid.content(n));
                assert_eq!(s.visible(list(), scroll, n), grid.visible(list(), scroll, n));
                assert_eq!(s.bar(list(), n, scroll), grid.bar(list(), n, scroll));
                for vi in [0, 1, 7, 64, 136] {
                    assert_eq!(s.item(vi, scroll), grid.item(vi, scroll));
                }
                for (x, y) in [(15.0, 55.0), (200.0, 120.0), (690.0, 440.0), (5.0, 60.0), (300.0, 49.0)] {
                    assert_eq!(s.at(x, y, scroll, n), grid.at(x, y, scroll, n), "{view:?} {x},{y} @{scroll}");
                }
            }
            assert_eq!(s.visible_headers(list(), 0.0), 0..0);
        }
        // 목록 보기(가로)는 묶음이 있어도 머리글을 두지 않는다
        assert!(!Sectioned::new(Grid::of(list(), ViewMode::List), &secs(&[3, 4])).grouped());
    }

    /// 자세히 보기: 머리글 32 + 줄 ROW_H. 묶음 [2, 3]이면 머리글·줄·줄·머리글·줄·줄·줄
    #[test]
    fn rows_sit_under_their_headers() {
        let (head, row) = (GROUP_HEAD_H, crate::ui::ROW_H);
        assert_eq!(head, 32.0);
        let grid = Grid::of(list(), ViewMode::Details);
        let s = Sectioned::new(grid, &secs(&[2, 3]));
        let top = grid.oy;
        assert_eq!(s.header(0, 0.0).t, top);
        assert_eq!(s.item(0, 0.0).t, top + head);
        assert_eq!(s.item(1, 0.0).t, top + head + row);
        assert_eq!(s.header(1, 0.0).t, top + head + 2.0 * row);
        assert_eq!(s.item(2, 0.0).t, top + 2.0 * head + 2.0 * row);
        assert_eq!(s.item(4, 10.0).t, top + 2.0 * head + 4.0 * row - 10.0);
        assert_eq!(s.content(5), 2.0 * head + 5.0 * row);
        assert_eq!((s.item(0, 0.0).l, s.item(0, 0.0).r), (grid.item(0, 0.0).l, grid.item(0, 0.0).r));
        assert_eq!((s.header(1, 0.0).l, s.header(1, 0.0).r), (grid.item(0, 0.0).l, grid.item(0, 0.0).r));
        assert_eq!(s.items(1), 2..5);
        // 가리킨 곳: 머리글, 그 아래 줄, 목록 끝 아래는 빈 곳
        let x = 100.0;
        let h1 = head + 2.0 * row;
        assert_eq!(s.spot(x, top + 5.0, 0.0, 5), Some(Spot::Header(0)));
        assert_eq!(s.spot(x, top + head + 1.0, 0.0, 5), Some(Spot::Item(0)));
        assert_eq!(s.spot(x, top + h1 - 1.0, 0.0, 5), Some(Spot::Item(1)));
        assert_eq!(s.spot(x, top + h1 + 2.0, 0.0, 5), Some(Spot::Header(1)));
        assert_eq!(s.spot(x, top + 30.0, h1 - 28.0, 5), Some(Spot::Header(1)), "scrolled");
        assert_eq!(s.at(x, top + h1 + 2.0, 0.0, 5), None);
        assert_eq!(s.at(x, top + h1 + head + 1.0, 0.0, 5), Some(2));
        assert_eq!(s.spot(x, top + 300.0, 0.0, 5), None);
        assert_eq!(s.spot(x, top - 3.0, 0.0, 5), None);
        // 위·아래 키는 묶음을 넘는다
        assert_eq!((s.up(0), s.down(0), s.down(1), s.up(2), s.down(4)), (0, 1, 2, 1, 4));
        // 빈 묶음(항목이 없는 공유 구역의 머리글)은 건너뛴다. 머리글 없는 묶음은 높이를 차지하지 않는다
        let mut with_empty = secs(&[2, 0, 3]);
        with_empty[0].head = false;
        let e = Sectioned::new(grid, &with_empty);
        assert_eq!((e.down(1), e.up(2)), (2, 1));
        assert_eq!(e.header(0, 0.0).h(), 0.0);
        assert_eq!(e.item(0, 0.0).t, grid.item(0, 0.0).t, "no header above the folder's own items");
        assert_eq!(e.spot(x, e.header(1, 0.0).t + 5.0, 0.0, 5), Some(Spot::Header(1)));
        // 이름 바꾸기 상자와 이름 글자는 밀린 줄 위에 놓인다 (회귀, PR #129 리뷰: 묶지 않은 자리에 놓여 머리글이나 다른 파일을 덮었다)
        let name = (grid.ox, grid.ox + 300.0);
        let it = s.item(2, 0.0);
        let edit = crate::ui::name_edit_rect_in(list(), s.cell, name, it).unwrap();
        assert!(edit.t >= it.t && edit.b <= it.b && edit.t > s.header(1, 0.0).b, "{edit:?} on {it:?}");
        let plain = crate::ui::name_edit_rect_at(list(), ViewMode::Details, name, 2, 0.0).unwrap();
        assert_eq!(edit.t - plain.t, 2.0 * GROUP_HEAD_H);
        assert_eq!(crate::ui::name_rect_in(s.cell, name, it).unwrap().t, it.t);
        // 스크롤해 그 줄이 잘리면 상자가 없고, 다 보이면 있다 (밀린 자리로 따진다)
        assert!(crate::ui::name_edit_rect_in(list(), s.cell, name, s.item(2, 130.0)).is_none());
        assert!(crate::ui::name_edit_rect_in(list(), s.cell, name, s.item(4, 130.0)).is_some());
    }

    /// 타일 보기: 묶음마다 새 줄에서 시작하고, 위·아래 키는 같은 열을 따라 묶음을 넘는다
    #[test]
    fn tiles_start_a_new_row_per_group() {
        let grid = Grid::of(list(), ViewMode::Medium);
        let cols = grid.cols;
        assert!(cols >= 4, "{cols}");
        // 첫 묶음: 한 줄 반, 둘째: 두 칸, 셋째: 한 줄
        let s = Sectioned::new(grid, &secs(&[cols + 2, 2, cols]));
        let (a, b, c) = (0, cols + 2, cols + 4);
        assert_eq!(s.item(a, 0.0), R::new(grid.ox, grid.oy + 32.0, grid.ox + grid.cell_w, grid.oy + 32.0 + grid.cell_h));
        assert_eq!(s.item(cols, 0.0).l, grid.ox, "the second row starts at the left");
        assert_eq!(s.header(1, 0.0).t, grid.oy + 32.0 + 2.0 * grid.cell_h);
        assert_eq!(s.item(b, 0.0).l, grid.ox, "a group starts a new row");
        assert_eq!(s.item(b + 1, 0.0).l, grid.ox + grid.cell_w);
        assert_eq!(s.header(2, 0.0).t, grid.oy + 64.0 + 3.0 * grid.cell_h);
        assert_eq!(s.content(c + cols), 96.0 + 4.0 * grid.cell_h + grid.content(0));
        // 둘째 묶음의 빈 칸은 아무것도 아니다
        let r = s.item(b + 1, 0.0);
        assert_eq!(s.spot(r.l + 5.0, r.t + 5.0, 0.0, 99), Some(Spot::Item(b + 1)));
        assert_eq!(s.spot(r.r + 5.0, r.t + 5.0, 0.0, 99), None);
        // 아래: 첫 줄 3열 → 아랫줄의 3열은 비어 묶음의 마지막 항목, 거기서 다시 아래 → 다음 묶음 (열이 없으면 마지막)
        assert_eq!(s.down(3), cols + 1);
        assert_eq!(s.down(0), cols);
        assert_eq!(s.down(cols + 1), b + 1);
        assert_eq!(s.down(cols), b);
        assert_eq!(s.down(b + 1), c + 1);
        assert_eq!(s.down(c + 1), c + 1, "the last row stays");
        // 위: 묶음의 첫 줄 → 앞 묶음의 마지막 줄 같은 열 (비었으면 마지막 항목)
        assert_eq!(s.up(c + 3), b + 1);
        assert_eq!(s.up(c), b);
        assert_eq!(s.up(b + 1), cols + 1);
        assert_eq!(s.up(cols + 1), 1);
        assert_eq!(s.up(2), 2, "the first row stays");
        // 묶음의 첫 줄만 머리글을 데리고 다닌다
        assert_eq!((s.lead(0), s.lead(cols - 1), s.lead(cols), s.lead(b + 1)), (32.0, 32.0, 0.0, 32.0));
        assert_eq!(Sectioned::new(grid, &[]).lead(0), 0.0);
    }

    /// 보이는 범위는 화면에 걸친 항목을 빠뜨리지 않고, 너무 넓지도 않다
    #[test]
    fn the_visible_range_covers_what_is_on_screen() {
        for (view, lens) in [(ViewMode::Details, vec![1usize, 40, 3, 200, 7]), (ViewMode::Medium, vec![5, 90, 1, 300]), (ViewMode::Small, vec![2, 2, 2, 500])] {
            let grid = Grid::of(list(), view);
            let sections = secs(&lens);
            let s = Sectioned::new(grid, &sections);
            let n: usize = lens.iter().sum();
            let max = (s.content(n) - list().h()).max(0.0);
            for scroll in [0.0, 17.0, max * 0.3, max * 0.77, max] {
                let on = |r: R| r.b > list().t && r.t < list().b;
                let seen: Vec<usize> = (0..n).filter(|&vi| on(s.item(vi, scroll))).collect();
                let range = s.visible(list(), scroll, n);
                assert!(seen.iter().all(|vi| range.contains(vi)), "{view:?} @{scroll}: {range:?} misses some of {:?}..{:?}", seen.first(), seen.last());
                assert!(range.len() <= seen.len() + 3 * grid.cols.max(1), "{view:?} @{scroll}: {range:?} for {} seen", seen.len());
                let heads = s.visible_headers(list(), scroll);
                assert!((0..lens.len()).filter(|&k| on(s.header(k, scroll))).all(|k| heads.contains(&k)));
            }
            // 모든 항목이 제 자리에서 다시 찾아진다
            for vi in (0..n).step_by(7) {
                let r = s.item(vi, 0.0);
                assert_eq!(s.at(r.l + 2.0, r.t + 2.0, 0.0, n), Some(vi));
            }
        }
    }

    /// 자세히 보기의 맨 위 고정 (#122): 스크롤하지 않았을 때는 고정이 없던 배치와 한 치도 다르지 않고,
    /// 스크롤하면 고정한 줄은 제자리에 있고 나머지가 그 아래로 지나간다 (가려진 줄은 누를 수 없다)
    #[test]
    fn pinned_rows_stay_put_while_the_rest_scrolls() {
        let grid = Grid::of(list(), ViewMode::Details);
        let n = 60;
        let s = Sectioned::with_pins(grid, &[], 2, n, list());
        assert!(!s.grouped(), "rows keep their places: no sections in the details view");
        assert_eq!(s.frozen_items(), 0..2);
        assert!(s.is_frozen(1) && !s.is_frozen(2));
        let band = grid.oy + 2.0 * crate::ui::ROW_H;
        assert_eq!(s.band(list()), Some(R::new(list().l, list().t, list().r, band)));
        assert_eq!(s.band_h(list()), band - list().t);
        assert_eq!(s.below_band(list()).t, band);
        assert_eq!(s.pin_line(0.0), None, "the last pinned row draws its own line");
        assert_eq!(s.pin_line(100.0), Some(band), "rows pass under the band: a crisp line at its edge");
        // 스크롤하지 않았을 때: Grid 그대로
        for vi in 0..n {
            assert_eq!(s.item(vi, 0.0), grid.item(vi, 0.0));
        }
        for y in [55.0, 80.0, 110.0, 300.0] {
            assert_eq!(s.at(100.0, y, 0.0, n), grid.at(100.0, y, 0.0, n), "y={y}");
        }
        // 스크롤했을 때: 고정한 줄은 제자리, 나머지는 스크롤만큼
        let scroll = 100.0;
        assert_eq!(s.item(0, scroll), grid.item(0, 0.0));
        assert_eq!(s.item(1, scroll), grid.item(1, 0.0));
        assert_eq!(s.item(10, scroll), grid.item(10, scroll));
        assert_eq!(s.at(100.0, grid.oy + 5.0, scroll, n), Some(0));
        assert_eq!(s.at(100.0, grid.oy + crate::ui::ROW_H + 2.0, scroll, n), Some(1));
        // 묶음 바로 아래는 스크롤한 자리의 줄 (묶음 아래에 가려진 줄이 아니다)
        let under = s.at(100.0, band + 1.0, scroll, n).unwrap();
        assert_eq!(under, grid.at(100.0, band + 1.0, scroll, n).unwrap());
        assert!(s.item(under, scroll).b > band);
        // 보이는 범위: 묶음 아래에 보이는 줄을 모두 담고, 고정한 줄과 다 가려진 줄은 빼고
        for scroll in [0.0, 13.0, 100.0, 777.0] {
            let range = s.visible(list(), scroll, n);
            assert!(range.start >= 2, "{range:?}");
            for vi in 2..n {
                let r = s.item(vi, scroll);
                if r.b > band + 0.5 && r.t < list().b {
                    assert!(range.contains(&vi), "@{scroll}: {vi} is on screen but not in {range:?}");
                }
            }
            assert!(range.len() <= (list().h() / crate::ui::ROW_H) as usize + 3, "@{scroll}: {range:?}");
        }
        // 네모 고르기의 끝점: 묶음 위는 그대로, 아래는 스크롤만큼. 되돌리면 같은 자리
        assert_eq!(s.unscrolled_y(grid.oy + 10.0, scroll), grid.oy + 10.0);
        assert_eq!(s.unscrolled_y(band + 10.0, scroll), band + 10.0 + scroll);
        for y in [grid.oy + 10.0, band + 1.0, 300.0] {
            assert_eq!(s.scrolled_y(s.unscrolled_y(y, scroll), scroll), y);
        }
        assert_eq!(s.scrolled_y(band + 20.0, scroll), band, "a spot hidden under the band sits at its edge");
    }

    /// 고정 묶음이 목록 높이의 절반을 넘으면 따라오지 않는다: 예전처럼 함께 스크롤한다
    #[test]
    fn a_tall_pinned_block_scrolls_with_the_list() {
        let grid = Grid::of(list(), ViewMode::Details);
        let max_rows = (list().h() * FREEZE_MAX / crate::ui::ROW_H).floor() as usize;
        assert!(Sectioned::with_pins(grid, &[], max_rows, 100, list()).band(list()).is_some());
        let s = Sectioned::with_pins(grid, &[], max_rows + 1, 100, list());
        assert_eq!(s.band(list()), None);
        assert_eq!(s.frozen_items(), 0..0);
        assert_eq!(s.band_h(list()), 0.0);
        assert_eq!(s.pin_line(50.0), None, "it scrolls along: the last pinned row draws the line");
        assert_eq!(s.item(0, 50.0), grid.item(0, 50.0));
        assert_eq!(s.visible(list(), 50.0, 100), grid.visible(list(), 50.0, 100));
        // 다 고정했으면 고정 수는 보이는 항목 수까지만
        let all = Sectioned::with_pins(grid, &[], 9, 3, list());
        assert_eq!(all.frozen_items(), 0..3);
        assert_eq!(all.visible(list(), 0.0, 3), 3..3);
        // 맥 앱이 쓰는 같은 규칙: 절반까지는 따라오고 넘으면 함께 스크롤한다
        assert!(freezes(100.0, 200.0));
        assert!(!freezes(100.5, 200.0));
        assert!(freezes(0.0, 0.0));
    }

    /// 타일·아이콘 보기 (분류 없음): 고정한 항목이 제 줄을 쓰고 나머지는 새 줄에서 시작한다. 그 사이에 선, 위·아래 키는 묶음을 넘는다
    #[test]
    fn pinned_tiles_take_their_own_rows() {
        // 작은 아이콘은 칸이 넓어(240) 넓은 목록에서 본다
        for (view, l) in [(ViewMode::Medium, list()), (ViewMode::Small, R::new(10.0, 50.0, 1210.0, 450.0))] {
            let grid = Grid::of(l, view);
            let cols = grid.cols;
            assert!(cols >= 4, "{view:?} {cols}");
            let n = cols * 20;
            let s = Sectioned::with_pins(grid, &[], 2, n, l);
            assert!(s.grouped() && !s.has_header(0) && !s.has_header(1), "{view:?}");
            assert_eq!(s.item(2, 0.0).l, grid.ox, "{view:?}: the rest starts a new row");
            assert_eq!(s.item(2, 0.0).t, grid.oy + grid.cell_h);
            assert_eq!(s.item(0, 0.0), grid.item(0, 0.0));
            assert_eq!(s.lead(2), 0.0, "no header to bring along");
            let band = grid.oy + grid.cell_h;
            assert_eq!(s.band(l).map(|b| b.b), Some(band));
            assert_eq!(s.pin_line(0.0), Some(band), "{view:?}: a line under the pinned row");
            assert_eq!(s.pin_line(80.0), Some(band));
            // 고정 줄의 빈 칸은 아무것도 아니다 (아래 줄의 항목이 아니다)
            let empty = s.item(0, 0.0);
            assert_eq!(s.at(empty.l + 3.0 * grid.cell_w + 4.0, empty.t + 4.0, 0.0, n), None);
            // 스크롤해도 고정한 칸은 제자리, 그 아래 칸은 가려진다
            let scroll = grid.cell_h * 2.5;
            assert_eq!(s.item(1, scroll), s.item(1, 0.0));
            assert_eq!(s.at(s.item(1, 0.0).l + 4.0, s.item(1, 0.0).t + 4.0, scroll, n), Some(1));
            // 위·아래 키
            assert_eq!(s.down(0), 2);
            assert_eq!(s.down(1), 3);
            assert_eq!(s.up(2), 0);
            assert_eq!(s.up(cols + 1), 1, "the column is empty in the pinned row: its last item");
            assert_eq!(s.content(n), grid.cell_h + (n - 2).div_ceil(cols) as f32 * grid.cell_h + grid.content(0));
        }
        // 고정이 한 줄을 꽉 채우면 칸 자리는 예전과 같다
        let grid = Grid::of(list(), ViewMode::Medium);
        let full = Sectioned::with_pins(grid, &[], grid.cols, grid.cols * 5, list());
        for vi in 0..grid.cols * 5 {
            assert_eq!(full.item(vi, 0.0), grid.item(vi, 0.0));
        }
    }

    /// 분류를 켠 목록: '고정됨' 머리글과 그 줄들이 따라오고, 다음 묶음 머리글부터 그 아래로 지나간다. 선은 스크롤했을 때만
    #[test]
    fn the_pinned_group_and_its_header_stay_put() {
        let grid = Grid::of(list(), ViewMode::Details);
        let sections = secs(&[2, 3, 40]);
        let s = Sectioned::with_pins(grid, &sections, 2, 45, list());
        let plain = Sectioned::new(grid, &sections);
        let band = grid.oy + GROUP_HEAD_H + 2.0 * crate::ui::ROW_H;
        assert_eq!(s.band(list()).map(|b| b.b), Some(band));
        // 스크롤하지 않았을 때는 분류만 한 배치와 같다
        for vi in 0..45 {
            assert_eq!(s.item(vi, 0.0), plain.item(vi, 0.0));
        }
        assert_eq!(s.header(1, 0.0), plain.header(1, 0.0));
        assert_eq!(s.pin_line(0.0), None, "the next header separates them");
        let scroll = 120.0;
        assert_eq!(s.header(0, scroll), plain.header(0, 0.0));
        assert_eq!(s.item(1, scroll), plain.item(1, 0.0));
        assert_eq!(s.header(1, scroll), plain.header(1, scroll));
        assert_eq!(s.pin_line(scroll), Some(band));
        assert_eq!(s.spot(100.0, grid.oy + 5.0, scroll, 45), Some(Spot::Header(0)));
        assert_eq!(s.spot(100.0, grid.oy + 40.0, scroll, 45), Some(Spot::Item(0)));
        // 머리글은 묶음 아래에 보이는 것만 (따라오는 '고정됨'은 따로 그린다)
        assert!(!s.visible_headers(list(), 0.0).contains(&0));
        assert!(!s.visible_headers(list(), scroll).contains(&0));
        assert!(s.visible_headers(list(), 0.0).contains(&1));
        // 커서를 따라 스크롤할 때 다음 묶음의 첫 줄은 머리글을 데려온다 (예전과 같다)
        assert_eq!(s.lead(2), 32.0);
    }

    /// 목록 보기(가로)와 고정이 없는 목록은 그대로다
    #[test]
    fn the_list_view_and_unpinned_lists_are_unchanged() {
        let grid = Grid::of(list(), ViewMode::List);
        let s = Sectioned::with_pins(grid, &[], 3, 50, list());
        assert!(!s.grouped() && s.band(list()).is_none() && s.pin_line(0.0).is_none());
        assert_eq!(s.item(1, 40.0), grid.item(1, 40.0));
        for view in ViewMode::ALL {
            let grid = Grid::of(list(), view);
            let s = Sectioned::with_pins(grid, &[], 0, 50, list());
            assert!(!s.grouped() && s.band(list()).is_none(), "{view:?}");
            assert_eq!(s.unscrolled_y(70.0, 30.0), 100.0);
            assert_eq!(s.scrolled_y(100.0, 30.0), 70.0);
        }
    }
}
