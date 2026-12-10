//! 분류 방법 (#120)의 목록 배치: 묶음마다 머리글 줄이 있고 그 아래에 그 묶음의 칸이 놓인다.
//!
//! Grid(같은 크기의 칸)를 감싼다: 묶음이 없으면 모든 계산이 Grid와 똑같고(시험으로 지킨다),
//! 묶음이 있으면 머리글 높이만큼 밀리고 묶음마다 새 줄에서 시작한다.
//! 목록 보기(가로로 넘어가는 보기)는 묶음을 순서로만 보이고 머리글은 두지 않는다.

use super::{Grid, scroll_metrics};
use crate::draw::R;
use crate::group::Section;

/// 묶음 머리글 줄의 높이
pub const GROUP_HEAD_H: f32 = 32.0;

struct Sec {
    start: usize,
    len: usize,
    /// 머리글의 위 끝 (첫 머리글이 0, 스크롤하지 않은 자리)
    top: f32,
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
                secs.push(Sec { start: s.start, len: s.len, top });
                top += GROUP_HEAD_H + s.len.div_ceil(grid.cols.max(1)) as f32 * grid.cell_h;
            }
        }
        Sectioned { grid, secs }
    }

    /// 머리글 줄이 있는지 (분류를 켰고 세로로 스크롤하는 보기)
    pub fn grouped(&self) -> bool {
        !self.secs.is_empty()
    }

    pub fn headers(&self) -> usize {
        self.secs.len()
    }

    fn cols(&self) -> usize {
        self.grid.cols.max(1)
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
        if !self.grouped() {
            return self.grid.item(vi, scroll);
        }
        let s = &self.secs[self.sec_of(vi)];
        let local = vi.saturating_sub(s.start);
        let g = &self.grid;
        let x = g.ox + (local % self.cols()) as f32 * g.cell_w;
        let y = g.oy + s.top + GROUP_HEAD_H + (local / self.cols()) as f32 * g.cell_h - scroll;
        R::new(x, y, x + g.cell_w, y + g.cell_h)
    }

    /// 그 번째 묶음의 머리글 줄 (칸들이 놓이는 폭 전체)
    pub fn header(&self, k: usize, scroll: f32) -> R {
        let g = &self.grid;
        let y = g.oy + self.secs[k].top - scroll;
        R::new(g.ox, y, g.ox + self.cols() as f32 * g.cell_w, y + GROUP_HEAD_H)
    }

    /// 그 묶음의 항목들 (보이는 목록의 구간)
    pub fn items(&self, k: usize) -> std::ops::Range<usize> {
        self.secs[k].start..self.secs[k].start + self.secs[k].len
    }

    pub fn spot(&self, x: f32, y: f32, scroll: f32, n: usize) -> Option<Spot> {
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
        let below = fy - s.top - GROUP_HEAD_H;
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
            Some(s) => s.top + GROUP_HEAD_H + self.rows(s) as f32 * self.grid.cell_h + self.grid.content(0),
            None => self.grid.content(n),
        }
    }

    /// 화면에 보이는 항목 범위 (넉넉하게)
    pub fn visible(&self, list: R, scroll: f32, n: usize) -> std::ops::Range<usize> {
        if !self.grouped() {
            return self.grid.visible(list, scroll, n);
        }
        let g = &self.grid;
        let top = scroll - (g.oy - list.t);
        let edge = |y: f32, round_up: bool| {
            let s = &self.secs[self.sec_at(y)];
            let rows = (y - s.top - GROUP_HEAD_H) / g.cell_h;
            let rows = if round_up { rows.ceil() + 1.0 } else { rows.floor() }.max(0.0) as usize;
            (s.start + rows * self.cols()).min(s.start + s.len)
        };
        edge(top, false).min(n)..edge(top + list.h(), true).min(n)
    }

    /// 화면에 걸친 머리글들
    pub fn visible_headers(&self, list: R, scroll: f32) -> std::ops::Range<usize> {
        if !self.grouped() {
            return 0..0;
        }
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
        if vi - s.start < self.cols() { GROUP_HEAD_H } else { 0.0 }
    }

    /// 위 키: 같은 열의 윗줄. 묶음의 첫 줄이면 앞 묶음의 마지막 줄로 (그 열이 비었으면 마지막 항목)
    pub fn up(&self, vi: usize) -> usize {
        let k = self.sec_of(vi);
        let s = &self.secs[k];
        let (cols, local) = (self.cols(), vi - s.start);
        if local >= cols {
            return vi - cols;
        }
        if k == 0 {
            return vi;
        }
        let p = &self.secs[k - 1];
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
        match self.secs.get(k + 1) {
            Some(next) => next.start + (local % cols).min(next.len - 1),
            None => vi,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::ViewMode;

    fn list() -> R {
        R::new(10.0, 50.0, 710.0, 450.0)
    }

    fn secs(lens: &[usize]) -> Vec<Section> {
        let mut start = 0;
        lens.iter()
            .map(|&len| {
                start += len;
                Section { start: start - len, len, label: String::new() }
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

    /// 자세히 보기: 머리글 32 + 줄 28. 묶음 [2, 3]이면 머리글·줄·줄·머리글·줄·줄·줄
    #[test]
    fn rows_sit_under_their_headers() {
        let grid = Grid::of(list(), ViewMode::Details);
        let s = Sectioned::new(grid, &secs(&[2, 3]));
        let top = grid.oy;
        assert_eq!(s.header(0, 0.0).t, top);
        assert_eq!(s.item(0, 0.0).t, top + 32.0);
        assert_eq!(s.item(1, 0.0).t, top + 60.0);
        assert_eq!(s.header(1, 0.0).t, top + 88.0);
        assert_eq!(s.item(2, 0.0).t, top + 120.0);
        assert_eq!(s.item(4, 10.0).t, top + 176.0 - 10.0);
        assert_eq!(s.content(5), 2.0 * 32.0 + 5.0 * 28.0);
        assert_eq!((s.item(0, 0.0).l, s.item(0, 0.0).r), (grid.item(0, 0.0).l, grid.item(0, 0.0).r));
        assert_eq!((s.header(1, 0.0).l, s.header(1, 0.0).r), (grid.item(0, 0.0).l, grid.item(0, 0.0).r));
        assert_eq!(s.items(1), 2..5);
        // 가리킨 곳: 머리글, 그 아래 줄, 목록 끝 아래는 빈 곳
        let x = 100.0;
        assert_eq!(s.spot(x, top + 5.0, 0.0, 5), Some(Spot::Header(0)));
        assert_eq!(s.spot(x, top + 33.0, 0.0, 5), Some(Spot::Item(0)));
        assert_eq!(s.spot(x, top + 87.0, 0.0, 5), Some(Spot::Item(1)));
        assert_eq!(s.spot(x, top + 90.0, 0.0, 5), Some(Spot::Header(1)));
        assert_eq!(s.spot(x, top + 30.0, 60.0, 5), Some(Spot::Header(1)), "scrolled");
        assert_eq!(s.at(x, top + 90.0, 0.0, 5), None);
        assert_eq!(s.at(x, top + 121.0, 0.0, 5), Some(2));
        assert_eq!(s.spot(x, top + 300.0, 0.0, 5), None);
        assert_eq!(s.spot(x, top - 3.0, 0.0, 5), None);
        // 위·아래 키는 묶음을 넘는다
        assert_eq!((s.up(0), s.down(0), s.down(1), s.up(2), s.down(4)), (0, 1, 2, 1, 4));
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
}
