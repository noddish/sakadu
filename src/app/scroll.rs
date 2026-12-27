//! 목록 스크롤

use super::*;

impl App {
    // ---------- 스크롤 ----------

    /// (목록 자리, 칸 배치). 자세히 보기를 옆으로 넘길 때 배치는 넓은 자리(dlist)에 놓이고, 목록 자리는 칸 안 그대로다
    /// (세로 스크롤·막대·보이는 범위는 목록 자리로 잰다)
    /// 분류 방법을 켠 탭이면 묶음 머리글만큼 자리가 밀리고, 맨 위에 고정한 항목은 스크롤해도 목록 위에 남는다 (ui::sections)
    pub(super) fn grid(&self, p: usize) -> Option<(R, Sectioned)> {
        self.list_rect(p).map(|l| (l, Sectioned::of_tab(Grid::of(self.dlist(p, l), self.panes[p].view), self.panes[p].tab(), l)))
    }

    /// 칸 p의 목록 위에 지금 붙어 있는 폴더 줄들 (트리 보기, #225)
    pub(super) fn stuck(&self, p: usize) -> Vec<Stuck> {
        let tab = self.panes[p].tab();
        self.grid(p).map_or_else(Vec::new, |(list, grid)| grid.stuck(&tab.tree_rows, list, tab.scroll))
    }

    /// 줄 vi가 제자리가 아니라 목록 위에 붙어 보이는지
    pub(super) fn is_stuck(&self, p: usize, vi: usize) -> bool {
        self.stuck(p).iter().any(|k| k.vi == vi)
    }

    /// 고른 것과 커서는 그대로 두고 줄 vi가 보이게 스크롤한다 (붙은 폴더 줄에서 그 폴더의 원래 줄로)
    pub(super) fn show_row(&mut self, p: usize, vi: usize) {
        let Some((list, grid)) = self.grid(p) else { return };
        let tab = self.panes[p].tab();
        if vi < tab.view.len() {
            let dy = scroll_to_show(&grid, &tab.tree_rows, list, vi, tab.scroll) - tab.scroll;
            self.scroll_by(p, dy);
        }
    }

    /// 줄 vi가 위로 지나가 있을 때만 그 줄로 간다 (아래쪽에 걸친 줄 때문에 목록을 움직이지 않는다)
    pub(super) fn show_row_above(&mut self, p: usize, vi: usize) {
        let Some((list, grid)) = self.grid(p) else { return };
        let tab = self.panes[p].tab_mut();
        tab.scroll = tab.scroll.min(scroll_to_show(&grid, &tab.tree_rows, list, vi, tab.scroll));
    }

    /// 칸 p의 자세히 보기 열·줄을 놓을 자리: 좁은 칸에서 열을 숨기지 않으면(설정) 내용 폭만큼 넓은 자리를 넘긴 만큼 민 것.
    /// 다른 보기나 다 들어갈 때는 list 그대로
    pub(super) fn dlist(&self, p: usize, list: R) -> R {
        if !self.panes[p].view.has_columns() || self.panes[p].tab().loc == Location::Start {
            return list;
        }
        details_list(list, self.cols(p), self.look.wide_cols, self.panes[p].tab().hscroll)
    }

    /// 칸 p의 자세히 보기 열 자리 (list는 칸 안의 목록 자리 그대로). 가로 스크롤이면 유형 열을 먼저 줄인 폭으로 놓인다
    pub(super) fn dcols(&self, p: usize, list: R) -> Cols {
        if !self.panes[p].view.has_columns() || self.panes[p].tab().loc == Location::Start {
            return columns(list, self.cols(p));
        }
        details_cols(list, self.cols(p), self.look.wide_cols, self.panes[p].tab().hscroll)
    }

    /// 칸 p의 가로 스크롤 막대 (트랙, 손잡이). 넘치지 않으면 None
    pub(super) fn hbar(&self, p: usize) -> Option<(R, R)> {
        let pane = &self.panes[p];
        if !pane.view.has_columns() || pane.tab().loc == Location::Start {
            return None;
        }
        hbar(self.list_rect(p)?, self.cols(p), self.look.wide_cols, pane.tab().hscroll)
    }

    /// 옆으로 넘길 수 있는 가장 큰 값
    fn max_hscroll(&self, p: usize) -> f32 {
        if !self.panes[p].view.has_columns() {
            return 0.0;
        }
        self.list_rect(p).map_or(0.0, |l| max_hscroll(l, self.cols(p), self.look.wide_cols))
    }

    /// 자세히 보기를 옆으로 dx만큼 넘긴다 (Shift+휠, 터치패드 좌우, 가로 막대)
    pub(super) fn scroll_x_by(&mut self, p: usize, dx: f32) {
        let max = self.max_hscroll(p);
        let tab = self.panes[p].tab_mut();
        let next = (tab.hscroll + dx).clamp(0.0, max);
        if next == tab.hscroll {
            return;
        }
        tab.hscroll = next;
        if self.edit_mode == EditMode::Rename(p) {
            self.layout_edits();
        }
        self.invalidate();
    }

    /// 가로로 넘길 수 있는지 (넘치는 자세히 보기)
    pub(super) fn can_scroll_x(&self, p: usize) -> bool {
        self.max_hscroll(p) > 0.0
    }

    /// 보이는 모든 칸의 스크롤을 범위 안으로
    pub(super) fn clamp_all(&mut self) {
        for p in 0..self.layout.count() {
            self.clamp_scroll(p);
        }
    }

    pub(super) fn clamp_scroll(&mut self, p: usize) {
        // 칸이 넓어지거나 열이 좁아지면 넘긴 양도 줄인다
        let max_x = self.max_hscroll(p);
        let tab = self.panes[p].tab_mut();
        tab.hscroll = tab.hscroll.clamp(0.0, max_x);
        if let Some(max) = self.start_max_scroll(p) {
            let tab = self.panes[p].tab_mut();
            tab.scroll = tab.scroll.clamp(0.0, max);
            return;
        }
        let Some((list, grid)) = self.grid(p) else { return };
        let tab = self.panes[p].tab_mut();
        let max = (grid.content(tab.view.len()) - grid.page(list)).max(0.0);
        tab.scroll = tab.scroll.clamp(0.0, max);
    }

    pub(super) fn ensure_visible(&mut self, p: usize) {
        self.ensure_visible_in(p, self.grid(p));
    }

    pub(super) fn ensure_visible_in(&mut self, p: usize, layout: Option<(R, Sectioned)>) {
        if self.panes[p].tab().loc == Location::Start {
            self.clamp_scroll(p);
            return;
        }
        let Some((list, grid)) = layout else { return };
        let tab = self.panes[p].tab_mut();
        tab.scroll = scroll_to_show(&grid, &tab.tree_rows, list, tab.cursor, tab.scroll);
        self.clamp_scroll(p);
    }

    pub(super) fn scroll_by(&mut self, p: usize, dy: f32) {
        self.panes[p].tab_mut().scroll += dy;
        self.clamp_scroll(p);
        if self.edit_mode == EditMode::Rename(p) {
            self.layout_edits();
        }
        self.invalidate();
    }
}

/// 줄 vi가 다 보이게 하는 스크롤 (지금 scroll에서 가장 조금 움직인다)
fn scroll_to_show(grid: &Sectioned, rows: &[TreeRow], list: R, vi: usize, scroll: f32) -> f32 {
    // 따라오는 고정 묶음의 항목은 늘 보인다. 다른 항목은 묶음 아래에 가려지지 않게 (보이는 자리가 묶음 아래부터다)
    if grid.is_frozen(vi) {
        return scroll;
    }
    // 스크롤 0 기준 위치 (스크롤 방향으로). 트리 보기에서는 그 줄이 든 폴더들이 위에 붙을 자리도 비운다 (#225)
    let it = grid.item(vi, 0.0);
    let above = grid.lead(vi) + grid.band_h(list) + grid.stuck_room(rows, vi, list);
    let (top, bottom) = if grid.horiz { (it.l - list.l, it.r - list.l + 4.0) } else { (it.t - list.t - above, it.b - list.t) };
    let page = grid.page(list);
    if top < scroll {
        top
    } else if bottom > scroll + page {
        bottom - page
    } else {
        scroll
    }
}

#[cfg(test)]
mod tests {
    use super::super::messages::cursor_target;
    use super::*;

    const LIST: R = R { l: 10.0, t: 50.0, r: 710.0, b: 450.0 };

    /// 0 a, 1 a/b, 2..=61 a/b의 파일, 62.. 맨 위 단계의 파일. 맨 앞 pins개는 맨 위에 고정한 파일
    fn tree(pins: usize) -> (Sectioned, Vec<TreeRow>) {
        let depths = [&vec![0; pins][..], &[0, 1], &[2; 60], &[0; 40]].concat();
        let rows: Vec<TreeRow> = (0..depths.len()).map(|i| TreeRow { depth: depths[i], last: false, rails: 0, open: depths.get(i + 1).is_some_and(|&d| d > depths[i]) }).collect();
        (Sectioned::with_pins(Grid::of(LIST, ViewMode::Tree), &[], pins, rows.len(), LIST), rows)
    }

    fn shown(grid: &Sectioned, rows: &[TreeRow], vi: usize, scroll: f32) -> bool {
        let (it, room) = (grid.item(vi, scroll), grid.uncovered(&grid.stuck(rows, LIST, scroll), LIST));
        it.t >= room.t - 0.1 && it.b <= room.b + 0.1
    }

    /// 위로 가면 위에 붙은 폴더 줄(#225)에 가려지지 않는 자리까지 스크롤한다
    #[test]
    fn a_row_is_brought_out_from_under_the_stuck_folders() {
        for pins in [0, 2] {
            let (grid, rows) = tree(pins);
            let mut scroll = 40.0 * ROW_H;
            for vi in (0..45).rev() {
                scroll = scroll_to_show(&grid, &rows, LIST, vi, scroll).max(0.0);
                assert!(shown(&grid, &rows, vi, scroll) || grid.is_frozen(vi), "{pins} pinned: row {vi} is covered @{scroll}");
            }
            assert_eq!(scroll, 0.0);
            // 이미 보이는 줄은 그대로
            let scroll = 20.0 * ROW_H;
            assert_eq!(scroll_to_show(&grid, &rows, LIST, 26, scroll), scroll);
        }
    }

    /// Page Down으로 내려가는 동안 모든 줄이 한 번은 보인다: 붙은 폴더 줄이 가리는 만큼 덜 넘긴다
    #[test]
    fn paging_down_never_skips_a_row() {
        for pins in [0, 2] {
            let (grid, rows) = tree(pins);
            let last = rows.len() - 1;
            let (mut at, mut scroll) = (pins, 0.0);
            let mut seen: Vec<bool> = (0..=last).map(|vi| grid.is_frozen(vi) || shown(&grid, &rows, vi, 0.0)).collect();
            let layout = (LIST, Sectioned::with_pins(Grid::of(LIST, ViewMode::Tree), &[], pins, rows.len(), LIST));
            for _ in 0..100 {
                at = cursor_target(Some(&layout), &rows, at, last, VK_NEXT);
                scroll = scroll_to_show(&grid, &rows, LIST, at, scroll);
                (0..=last).filter(|&vi| shown(&grid, &rows, vi, scroll)).for_each(|vi| seen[vi] = true);
            }
            assert_eq!(at, last);
            let missed: Vec<usize> = (0..=last).filter(|&vi| !seen[vi]).collect();
            assert!(missed.is_empty(), "{pins} pinned: {missed:?}");
        }
    }
}
