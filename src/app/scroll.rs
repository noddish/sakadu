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

    /// 칸 p의 자세히 보기 열·줄을 놓을 자리: 좁은 칸에서 열을 숨기지 않으면(설정) 내용 폭만큼 넓은 자리를 넘긴 만큼 민 것.
    /// 다른 보기나 다 들어갈 때는 list 그대로
    pub(super) fn dlist(&self, p: usize, list: R) -> R {
        if self.panes[p].view != ViewMode::Details || self.panes[p].tab().loc == Location::Start {
            return list;
        }
        details_list(list, self.cols(p), self.look.wide_cols, self.panes[p].tab().hscroll)
    }

    /// 칸 p의 자세히 보기 열 자리 (list는 칸 안의 목록 자리 그대로). 가로 스크롤이면 유형 열을 먼저 줄인 폭으로 놓인다
    pub(super) fn dcols(&self, p: usize, list: R) -> Cols {
        if self.panes[p].view != ViewMode::Details || self.panes[p].tab().loc == Location::Start {
            return columns(list, self.cols(p));
        }
        details_cols(list, self.cols(p), self.look.wide_cols, self.panes[p].tab().hscroll)
    }

    /// 칸 p의 가로 스크롤 막대 (트랙, 손잡이). 넘치지 않으면 None
    pub(super) fn hbar(&self, p: usize) -> Option<(R, R)> {
        let pane = &self.panes[p];
        if pane.view != ViewMode::Details || pane.tab().loc == Location::Start {
            return None;
        }
        hbar(self.list_rect(p)?, self.cols(p), self.look.wide_cols, pane.tab().hscroll)
    }

    /// 옆으로 넘길 수 있는 가장 큰 값
    fn max_hscroll(&self, p: usize) -> f32 {
        if self.panes[p].view != ViewMode::Details {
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
        if self.panes[p].tab().loc == Location::Start {
            self.clamp_scroll(p);
            return;
        }
        let Some((list, grid)) = self.grid(p) else { return };
        let tab = self.panes[p].tab_mut();
        // 따라오는 고정 묶음의 항목은 늘 보인다. 다른 항목은 묶음 아래에 가려지지 않게 (보이는 자리가 묶음 아래부터다)
        if !grid.is_frozen(tab.cursor) {
            // 스크롤 0 기준 위치 (스크롤 방향으로)
            let it = grid.item(tab.cursor, 0.0);
            let (top, bottom) = if grid.horiz { (it.l - list.l, it.r - list.l + 4.0) } else { (it.t - list.t - grid.lead(tab.cursor) - grid.band_h(list), it.b - list.t) };
            let page = grid.page(list);
            if top < tab.scroll {
                tab.scroll = top;
            } else if bottom > tab.scroll + page {
                tab.scroll = bottom - page;
            }
        }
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

    /// 한 화면에 들어가는 항목 수 (Page Up/Down 이동량). 따라오는 고정 묶음이 가리는 높이는 빼고 잰다
    pub(super) fn page_rows(&self, p: usize) -> isize {
        self.grid(p)
            .map(|(l, g)| {
                if g.horiz {
                    ((l.w() / g.cell_w).floor() as isize).max(1) * g.rows as isize
                } else {
                    (((l.h() - g.band_h(l)) / g.cell_h).floor() as isize).max(1) * g.cols as isize
                }
            })
            .unwrap_or(10)
    }
}
