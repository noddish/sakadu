//! 칸·작업 줄·미리 보기 자리 계산 (App 상태에 따라)

use super::*;

/// 도구 막대의 검색 입력 칸이 넉넉할 때의 폭
const SEARCH_FIELD_W: f32 = 240.0;

impl App {
    // ---------- 레이아웃 ----------

    /// 칸이 놓이는 곳: 도구 막대 아래에서 작업 공간 레일(어느 변에 있든)과 고정한 패널을 뺀 자리 (미리 보기가 열려 있으면 그만큼 더 비운다)
    pub(super) fn area(&self) -> R {
        let b = self.body();
        let l = self.panes_left();
        let right = self.panes_right() - if self.preview.is_some() { self.preview_w() + GAP } else { 0.0 };
        // 창이 내준 자리 안에서만 (창의 가장 작은 크기는 WM_GETMINMAXINFO가 지킨다)
        R::new(l, b.t, right.max(l), (b.b - MARGIN).max(b.t))
    }

    /// 도구 막대에 둘 것과 양 끝: 첫 칸의 왼쪽 가장자리부터 창 단추 앞까지 (맥과 같다).
    /// 레일과 고정한 패널 위는 비워 둔다 (앱 아이콘만 있고 나머지는 창을 끄는 자리)
    pub(super) fn toolbar_spec(&self) -> ToolbarSpec {
        // 레일이 왼쪽에 없어도 앱 아이콘 자리(BAR_W)는 비운다. 드롭박스형의 접힌 단추가 있으면 그 오른쪽부터
        let left = self.panes_left().max(BAR_W + MARGIN);
        self.toolbar_spec_at(self.drop_toolbar_left().map_or(left, |l| left.max(l)))
    }

    /// 왼쪽 끝을 left로 놓았을 때의 도구 막대 (패널 너비를 정할 때는 패널 자리를 모르는 채로 필요한 폭만 묻는다)
    pub(super) fn toolbar_spec_at(&self, left: f32) -> ToolbarSpec {
        // 검색이 열려 있으면 돋보기 자리가 입력 칸으로 늘어난다
        let search_w = if self.pal_shown() { SEARCH_FIELD_W } else { 0.0 };
        // 자동 미리 보기 단추는 두지 않는다: 미리 보기는 Space(훑어보기), 자동 카드는 설정에서 켠다.
        // 뒤로·앞으로·위로·새로 고침은 칸마다 경로 줄에 있다 (#181)
        ToolbarSpec { left, right: self.caption_left() - 8.0, nav: false, up: false, refresh: false, new_folder: true, hidden: true, preview: false, search: true, search_w }
    }

    pub(super) fn toolbar(&self) -> ToolbarGeom {
        toolbar_geom(&self.toolbar_spec())
    }

    pub(super) fn pane_rects(&self) -> Vec<(usize, R)> {
        pane_rects(self.area(), self.split, self.layout)
    }

    pub(super) fn pane_rect(&self, p: usize) -> Option<R> {
        self.pane_rects().into_iter().find(|(i, _)| *i == p).map(|(_, r)| r)
    }

    pub(super) fn splitters(&self) -> (Option<R>, Option<R>) {
        splitters(self.area(), self.split, self.layout)
    }

    pub(super) fn list_rect(&self, p: usize) -> Option<R> {
        self.pane_rect(p).map(|r| geom(r).list)
    }

    /// 칸 p의 아래쪽 줄 글자: 불러오는 중이거나, 항목 수와 고른 개수·크기
    pub(super) fn foot_text(&self, p: usize) -> String {
        let tab = self.panes[p].tab();
        if tab.loc == Location::Start {
            return String::new();
        }
        match &tab.state {
            LoadState::Loading => "불러오는 중…".to_string(),
            LoadState::Error(_) => "열 수 없음".to_string(),
            LoadState::Ready if tab.offline => "연결 끊김 · 마지막으로 본 목록".to_string(),
            LoadState::Ready if tab.loading_since.is_some_and(|s| s.elapsed().as_millis() >= LOADING_SHOW_MS * 2) => "새로 고치는 중…".to_string(),
            LoadState::Ready => {
                let (sel, bytes) = tab.selection_stats();
                // 공유 구역(#145)의 항목은 이 폴더의 개수에 넣지 않는다. 그 가운데서도 골랐으면 따로 적는다
                let n = tab.own_len();
                let shared = tab.selected_shared();
                match (sel, bytes) {
                    (0, _) => format!("{}개", util::grouped(n as u64)),
                    (s, b) if shared > 0 => {
                        let size = if b > 0 { format!(" · {}", format_size(b)) } else { String::new() };
                        format!("{}개 선택 ({} {}개 포함){size}", util::grouped(s as u64), tab.shared_word(), util::grouped(shared as u64))
                    }
                    (s, 0) => format!("{}개 중 {}개 선택", util::grouped(n as u64), util::grouped(s as u64)),
                    (s, b) => format!("{}개 중 {}개 선택 · {}", util::grouped(n as u64), util::grouped(s as u64), format_size(b)),
                }
            }
        }
    }

    /// 칸 p에 필터 칩이 보이는지: 필터 글자가 있거나, 돋보기로 빈 칩을 열어 둔 지금 칸 (연 그 탭·그 위치에서만.
    /// 다른 폴더로 가거나 탭·칸을 바꾸면 저절로 닫힌다)
    pub(super) fn filter_shown(&self, p: usize) -> bool {
        let tab = self.panes[p].tab();
        !tab.filter.is_empty() || (p == self.active && self.find_open.as_ref().is_some_and(|(q, id, loc)| *q == p && *id == tab.id && *loc == tab.loc))
    }

    /// 칩 줄의 돋보기 (이 폴더에서 찾기): 칩 줄 오른쪽 끝. 필터 칩이 보이거나, 칸이 좁아
    /// 탭 칩 하나와 새 탭(+) 자리가 남지 않으면 없다 (글자를 치면 바로 걸러지는 것은 그대로)
    pub(super) fn find_button_rect(&self, p: usize, g: &PaneGeom) -> Option<R> {
        if self.filter_shown(p) {
            return None;
        }
        find_button(g, self.head_right_rect(p, g))
    }

    /// 칩 줄 오른쪽 자리의 폭: 필터 칩, 아니면 0 (항목 수는 아래쪽 줄에 있다)
    pub(super) fn head_right_w(&self, p: usize, g: &PaneGeom) -> f32 {
        if self.filter_shown(p) { filter_chip(g).w() } else { 0.0 }
    }

    /// 날짜 열 내용 폭 (ui::date_col_width). 배율·날짜 꼴·글꼴이 같으면 기억해 둔 값
    pub(super) fn date_col_w(&self) -> f32 {
        let key = (self.gfx.dpi.to_bits(), self.look.dates != "full", self.look.font.clone());
        if let Some((k, w)) = &*self.date_w.borrow()
            && *k == key
        {
            return *w;
        }
        let w = date_col_width(&self.gfx, key.1);
        *self.date_w.borrow_mut() = Some((key, w));
        w
    }

    /// 칸 p의 열 폭: '자동' 날짜 열(pane::DATE_AUTO)은 내용 폭으로. 그리기·누르기·열 끌기가 모두 이것을 쓴다
    pub(super) fn cols(&self, p: usize) -> [f32; 3] {
        resolve_cols(self.panes[p].cols, self.date_col_w())
    }

    /// 칩 줄 오른쪽 자리: 필터 칩, 아니면 오른쪽 끝의 폭 0 자리. 좁은 칸에서 탭 칩과 겹치면 이쪽이 위에 그려지고 먼저 눌린다
    pub(super) fn head_right_rect(&self, p: usize, g: &PaneGeom) -> R {
        if self.filter_shown(p) {
            return filter_chip(g);
        }
        let w = self.head_right_w(p, g);
        R::new(g.head.r - SP_S - w, g.head.t + SP_S, g.head.r - SP_S, g.head.b - SP_S)
    }

    /// 칸 p의 탭 칩 자리와 새 탭(+) 자리
    pub(super) fn chips(&self, p: usize, g: &PaneGeom) -> (Vec<R>, R) {
        let pane = &self.panes[p];
        let n = pane.tabs.len();
        let natural: Vec<f32> = pane
            .tabs
            .iter()
            .enumerate()
            .map(|(_, tab)| {
                // 지금 탭만 굵게 그리지만 폭은 모두 굵은 글자로 잰다: 탭을 누를 때마다 옆 탭이 밀리지 않게
                tab_natural_w(self.gfx.measure(&tab.loc.title(), Font::Normal), n)
            })
            .collect();
        // 돋보기가 있으면 그 자리도 남긴다
        let find = self.find_button_rect(p, g).map_or(0.0, |r| r.w() + SP_XS);
        let strip = chip_strip(g, self.head_right_w(p, g) + find);
        let trs = tab_rects(strip, &natural, pane.active);
        let add = add_rect(strip, &trs);
        (trs, add)
    }

    /// 필터 칩 안의 개수: 고른 게 있으면 "고른/전체개"
    pub(super) fn filter_count_text(&self, p: usize) -> String {
        if let Some(n) = self.start_count(p) {
            return format!("{n}개");
        }
        let tab = self.panes[p].tab();
        match tab.selection_stats().0 {
            0 => format!("{}개", util::grouped(tab.own_len() as u64)),
            s => format!("{}/{}개", util::grouped(s as u64), util::grouped(tab.view.len() as u64)),
        }
    }

    /// 필터 칩 안: (입력 상자 자리, 개수 글자 자리, × 단추).
    /// 개수 자리는 "0,000개"만큼은 늘 잡아 둬, 개수가 바뀌어도 입력 상자(자식 창)가 개수를 덮지 않게 한다
    pub(super) fn filter_parts(&self, p: usize, chip: R) -> (R, R, R) {
        let n = self.filter_count_text(p);
        let nw = self.gfx.measure(&n, Font::Small).max(self.gfx.measure("0,000개", Font::Small));
        let clear = R::new(chip.r - 24.0, chip.t + 4.0, chip.r - 4.0, chip.b - 4.0);
        let count = R::new(clear.l - 4.0 - nw, chip.t, clear.l - 4.0, chip.b);
        let edit = R::new(chip.l + 28.0, chip.t, (count.l - 6.0).max(chip.l + 60.0), chip.b);
        (edit, count, clear)
    }

    pub(super) fn hit(&self, x: f32, y: f32) -> Hit {
        self.hit_with(x, y, true)
    }

    /// card가 false면 미리 보기 카드는 없는 것으로 보고 그 아래 것을 찾는다 (두 번 클릭의 둘째 누름: messages.rs press)
    pub(super) fn hit_with(&self, x: f32, y: f32, card: bool) -> Hit {
        // 왼쪽 위 앱 아이콘 = 설정 단추. 설정 창이 열려 있어도 같은 자리에서 누른다 (닫힌다)
        if self.on_settings_button(x, y) {
            return Hit::SettingsButton;
        }
        if self.settings.is_some() {
            return Hit::Set(self.settings_hit(x, y));
        }
        // 명령 메뉴는 모든 것 위에 떠 있다 (밖을 누르면 닫힌다)
        if let Some(h) = self.cmd_hit(x, y) {
            return h;
        }
        if let Some(h) = self.bar_hit(x, y) {
            return h;
        }
        if let Some(h) = self.view_menu_hit(x, y) {
            return h;
        }
        for (p, _) in self.pane_rects() {
            if let Some(t) = self.toast_rects(p) {
                if t.undo.is_some_and(|b| b.contains(x, y)) {
                    return Hit::ToastUndo(p);
                }
                if t.scope.is_some_and(|b| b.contains(x, y)) {
                    return Hit::ToastScope(p);
                }
                if t.pill.contains(x, y) {
                    return Hit::Toast(p);
                }
            }
        }
        // 패널은 칸보다 위에 있다 (떠 있을 때 그 아래 칸을 누르지 않게)
        if self.side_panel_rect().is_some_and(|r| r.contains(x, y)) {
            return self.sidebar_hit(x, y);
        }
        if self.side_resize_rect().is_some_and(|r| r.contains(x, y)) {
            return Hit::SideResize;
        }
        for (p, _) in self.pane_rects() {
            if self.net_button(p).is_some_and(|(b, _)| b.contains(x, y)) {
                return Hit::NetFix(p);
            }
        }
        if y < WORKBAR_H {
            // 도구 막대: 칸 나누기·새 폴더·숨김 항목·검색 (이동 단추와 보기 방식은 칸마다 있다). 빈 곳은 창을 끄는 자리
            let m = self.toolbar();
            // 입력 칸으로 늘어난 검색: 닫기 단추, 나머지 둘레는 입력 칸 (빈 곳으로 두면 창을 끄는 자리가 된다)
            if let Some((_, _, close)) = search_field_parts(&m) {
                if close.contains(x, y) {
                    return Hit::PalClose;
                }
                if m.search.contains(x, y) {
                    return Hit::SearchField;
                }
            }
            let hits = [
                (m.layout, Hit::LayoutPick),
                (m.new_folder, Hit::NewFolderButton),
                (m.hidden, Hit::HiddenButton),
                (m.search, Hit::SearchButton),
            ];
            return hits.into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h).or_else(|| self.update_hit(x, y)).unwrap_or(Hit::None);
        }
        // 자동 미리 보기 카드는 칸 위에 떠 있다
        if card
            && let Some(h) = self.card_hit(x, y)
        {
            return h;
        }
        if let Some(h) = self.preview_hit(x, y) {
            return h;
        }
        if split_cross(self.area(), self.split, self.layout).is_some_and(|r| r.contains(x, y)) {
            return Hit::SplitXY;
        }
        let (sx, sy) = self.splitters();
        if sx.is_some_and(|r| r.contains(x, y)) {
            return Hit::SplitX;
        }
        if sy.is_some_and(|r| r.contains(x, y)) {
            return Hit::SplitY;
        }
        for (p, r) in self.pane_rects() {
            if !r.contains(x, y) {
                continue;
            }
            let g = geom(r);
            let pane = &self.panes[p];
            let tab = pane.tab();
            if g.head.contains(x, y) {
                // 오른쪽 자리(필터 칩·개수)는 탭 칩 위에 그려지므로 먼저 본다
                let right = self.head_right_rect(p, &g);
                if self.filter_shown(p) && right.contains(x, y) {
                    if self.filter_parts(p, right).2.contains(x, y) {
                        return Hit::FilterClear(p);
                    }
                    return Hit::Pane(p);
                }
                let find = self.find_button_rect(p, &g);
                if find.is_some_and(|r| r.contains(x, y)) {
                    return Hit::FindButton(p);
                }
                if x >= find.map_or(right.l, |r| r.l) - 4.0 {
                    return Hit::TabStrip(p);
                }
                let (trs, add) = self.chips(p, &g);
                for (i, tr) in trs.iter().enumerate() {
                    if tr.contains(x, y) {
                        if pane.tabs.len() > 1 && close_rect(*tr).contains(x, y) {
                            return Hit::TabClose(p, i);
                        }
                        return Hit::Tab(p, i);
                    }
                }
                if add.contains(x, y) {
                    return Hit::TabAdd(p);
                }
                for (r, back) in tab_more(&trs).into_iter().zip([true, false]) {
                    if r.is_some_and(|r| r.contains(x, y)) {
                        return Hit::TabMore(p, back);
                    }
                }
                return Hit::TabStrip(p);
            }
            let start = tab.loc == Location::Start;
            // 경로 줄 왼쪽 이동 단추 (좁은 칸에서 빠진 것은 폭 0이라 닿지 않는다)
            for (b, h) in [(g.back, Hit::Back(p)), (g.fwd, Hit::Fwd(p)), (g.up, Hit::Up(p)), (g.refresh, Hit::Refresh(p))] {
                if b.contains(x, y) {
                    return h;
                }
            }
            if tab.loc.dir().is_some() && self.edit_mode != EditMode::Address(p) && g.copy.contains(x, y) {
                return Hit::CopyPath(p);
            }
            // 아래쪽 줄의 보기 방식 단추 (시작 화면에는 없다)
            if !start && g.view.contains(x, y) {
                return Hit::View(p);
            }
            if g.crumb.contains(x, y) {
                let cs = crumbs(&self.gfx, g.crumbs, &tab.loc, Some("내 PC"));
                return match cs.iter().position(|c| x >= c.x0 && x < c.x1) {
                    Some(i) => Hit::Crumb(p, i),
                    None => Hit::CrumbEmpty(p),
                };
            }
            if start {
                return self.start_hit(p, x, y);
            }
            if g.header.contains(x, y) {
                if !pane.view.has_columns() {
                    return match sort_chips(&self.gfx, g.header, pane.sort.key.column()).into_iter().find(|(_, _, r)| r.contains(x, y)) {
                        Some((key, _, _)) => Hit::Header(p, pane.sort.key_at(key)),
                        None => Hit::Pane(p),
                    };
                }
                let cols = self.dcols(p, g.list);
                for (ci, c) in cols.resizable().iter().enumerate() {
                    if let Some((l, _)) = c {
                        if (x - l).abs() <= 4.0 {
                            return Hit::HeaderResize(p, ci);
                        }
                    }
                }
                let key = if cols.size.is_some_and(|(l, _)| x >= l) {
                    SortKey::Size
                } else if cols.kind.is_some_and(|(l, _)| x >= l) {
                    SortKey::Type
                } else if cols.modified.is_some_and(|(l, _)| x >= l) {
                    SortKey::Modified
                } else {
                    SortKey::Name
                };
                return Hit::Header(p, pane.sort.key_at(key));
            }
            // 자세히 보기의 가로 막대: 목록 아래 여백. 가늘어서 위아래로 조금 넉넉히 잡는다
            if let Some((track, thumb)) = self.hbar(p) {
                let band = R::new(track.l, track.t - 4.0, track.r, track.b + 2.0);
                if band.contains(x, y) {
                    return if x >= thumb.l && x < thumb.r { Hit::HThumb(p) } else { Hit::HTrack(p) };
                }
            }
            if g.list.contains(x, y) {
                let grid = Sectioned::of_tab(Grid::of(self.dlist(p, g.list), pane.view), tab, g.list);
                if let Some((track, thumb)) = grid.bar(g.list, tab.view.len(), tab.scroll) {
                    if if grid.horiz { y >= track.t } else { x >= track.l } {
                        return if thumb.contains(x, y) { Hit::Thumb(p) } else { Hit::Track(p) };
                    }
                }
                // 위에 붙은 폴더 줄(#225)이 그 아래로 지나간 줄보다 먼저다
                let stuck = grid.stuck(&tab.tree_rows, g.list, tab.scroll);
                let spot = grid.stuck_row_at(&stuck, x, y).map(sakadu::ui::sections::Spot::Item).or_else(|| grid.spot(x, y, tab.scroll, tab.view.len()));
                return match spot {
                    // 트리 보기의 ▸: 누르기 쉽게 양옆으로 조금 넉넉히. 공유 구역(#145)의 폴더는 펼치지 않는다
                    Some(sakadu::ui::sections::Spot::Item(vi))
                        if tab.tree_rows.get(vi).is_some_and(|tr| {
                            let chev = tree_chevron_rect(self.dcols(p, g.list).name, tr.depth, grid.place(&stuck, vi, tab.scroll));
                            tab.entry_at(vi).is_some_and(|e| e.kind == Kind::Dir && e.zone == 0) && x >= chev.l - 2.0 && x < chev.r + 1.0
                        }) =>
                    {
                        Hit::TreeToggle(p, vi)
                    }
                    Some(sakadu::ui::sections::Spot::Item(vi)) => Hit::Row(p, vi),
                    Some(sakadu::ui::sections::Spot::Header(k)) => match tab.shown_sections().get(k).map(|s| s.zone) {
                        Some(z) if z > 0 && self.zone_name_at(p, z, grid.header(k, tab.scroll)).is_some_and(|r| r.contains(x, y)) => Hit::ZoneName(p, z),
                        Some(z) if z > 0 => Hit::ZoneHead(p, z),
                        _ => Hit::ListEmpty(p),
                    },
                    None => Hit::ListEmpty(p),
                };
            }
            return Hit::Pane(p);
        }
        Hit::None
    }
}
