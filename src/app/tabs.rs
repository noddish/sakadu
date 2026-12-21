//! 탭과 칸(패널) 다루기

use super::*;

impl App {
    // ---------- 탭·패널 ----------

    /// 위치 없이 여는 새 탭(Ctrl+T·+·탭 줄 더블클릭)의 위치: 설정에 따라 내 PC, 정해 둔 폴더, 지금 탭과 같은 폴더
    pub(super) fn new_tab_location(&self, p: usize) -> Location {
        if self.new_tab_home == session::NEW_TAB_SAME { self.panes[p].tab().loc.clone() } else { Location::from_session(&self.new_tab_home) }
    }

    pub fn new_tab(&mut self, p: usize, loc: Option<Location>, activate: bool) {
        let loc = loc.unwrap_or_else(|| self.new_tab_location(p));
        // 뒤에 여는 탭(가운데 클릭)은 넣지 않는다: 그대로 보이는 시작 화면의 줄이 마우스 아래에서 밀리지 않게
        if activate {
            self.note_recent(&loc);
        }
        let id = self.next_tab_id();
        let pane = &mut self.panes[p];
        let idx = pane.active + 1;
        pane.tabs.insert(idx, Tab::new(id, loc));
        if activate {
            pane.active = idx;
            self.after_tab_switch(p);
        } else {
            self.load_at(p, idx, false);
        }
        self.invalidate();
    }

    pub(super) fn close_tab(&mut self, p: usize, t: usize) {
        let pane = &mut self.panes[p];
        if pane.tabs.len() <= 1 || t >= pane.tabs.len() {
            return;
        }
        let was_active = pane.active == t;
        self.forget_tab(p, t);
        if was_active {
            self.after_tab_switch(p);
        }
        self.invalidate();
    }

    /// 탭 t를 닫는다. t가 함께 고른 탭이면 고른 탭을 모두 닫는다 (#159: Ctrl+W·가운데 단추·×)
    pub(super) fn close_tab_or_picked(&mut self, p: usize, t: usize) {
        let picked = self.picked_tabs(p);
        if picked.len() > 1 && picked.contains(&t) {
            self.close_picked(p);
        } else {
            self.close_tab(p, t);
        }
    }

    /// 고른 탭을 함께 닫는다 (#159). 지금 탭도 닫히니 그 자리 뒤의 첫 남은 탭이 지금 탭이 된다.
    /// 칸의 모든 탭이면 모두 닫기처럼 시작 화면 탭 하나를 남긴다. 닫은 탭은 하나씩 Ctrl+Shift+T로 다시 연다
    pub(super) fn close_picked(&mut self, p: usize) {
        let picked = self.picked_tabs(p);
        let (n, active) = (self.panes[p].tabs.len(), self.panes[p].active);
        let Some(next) = active_after_close(n, active, &picked) else {
            self.close_tabs(p, active, CloseSet::All);
            return;
        };
        // 뒤에서부터 빼야 앞의 번호가 그대로다
        for &i in picked.iter().rev() {
            self.forget_tab(p, i);
        }
        self.panes[p].active = next;
        self.after_tab_switch(p);
        self.invalidate();
    }

    /// 고른 탭만 남기고 칸의 나머지 탭을 닫는다 (#159, 탭 메뉴의 "나머지 탭 닫기"). 지금 탭은 고른 것에 들어 있어 그대로다
    pub(super) fn close_unpicked(&mut self, p: usize) {
        let picked = self.picked_tabs(p);
        // 뒤에서부터 빼야 앞의 번호가 그대로다 (remove_tab이 지금 탭을 같은 탭에 맞춰 둔다)
        for i in (0..self.panes[p].tabs.len()).rev().filter(|i| !picked.contains(i)) {
            self.forget_tab(p, i);
        }
        self.invalidate();
    }

    /// 고른 탭을 한 덩어리로 옮긴다 (#159): 같은 칸이면 원래 차례 at 앞으로, 다른 칸이면 그 칸의 at 자리로.
    /// 다른 칸으로 옮기면 그 칸이 지금 칸이 되고 옮긴 탭은 고른 채로 남는다. 칸의 모든 탭을 옮기면 시작 화면 탭 하나를 남긴다
    pub(super) fn move_picked(&mut self, p: usize, q: usize, at: usize) {
        let picked = self.picked_tabs(p);
        if picked.len() <= 1 {
            self.move_tab(p, self.panes[p].active, q, at);
            return;
        }
        let active_id = self.panes[p].tab().id;
        let ids: Vec<u64> = picked.iter().map(|&i| self.panes[p].tabs[i].id).collect();
        if p == q {
            let pane = &mut self.panes[p];
            let mut old: Vec<Option<Tab>> = std::mem::take(&mut pane.tabs).into_iter().map(Some).collect();
            pane.tabs = moved_order(old.len(), &picked, at).into_iter().filter_map(|i| old[i].take()).collect();
            pane.active = pane.tabs.iter().position(|t| t.id == active_id).unwrap_or(0);
            self.tab_pick = TabPick { pane: p, ids };
            self.invalidate();
            return;
        }
        let (n, active) = (self.panes[p].tabs.len(), self.panes[p].active);
        let next = active_after_close(n, active, &picked);
        let mut moved: Vec<Tab> = picked.iter().rev().map(|&i| self.panes[p].tabs.remove(i)).collect();
        moved.reverse();
        match next {
            Some(k) => self.panes[p].active = k,
            None => {
                let id = self.next_tab_id();
                self.panes[p].tabs.push(Tab::new(id, Location::Start));
                self.panes[p].active = 0;
            }
        }
        self.after_tab_switch(p);
        let dst = &mut self.panes[q];
        let at = at.min(dst.tabs.len());
        let k = moved.iter().position(|t| t.id == active_id).unwrap_or(0);
        dst.tabs.splice(at..at, moved);
        dst.active = at + k;
        self.activate_pane(q);
        self.after_tab_switch(q);
        self.tab_pick = TabPick { pane: q, ids };
    }

    /// 탭 하나를 빼고, Ctrl+Shift+T로 다시 열 수 있게 위치와 뒤로·앞으로 기록을 남긴다 (다시 읽기는 부르는 쪽이)
    fn forget_tab(&mut self, p: usize, t: usize) {
        let closed = self.panes[p].remove_tab(t);
        self.closed_tabs.push((p, closed.loc, closed.back, closed.fwd));
        if self.closed_tabs.len() > CLOSED_TABS_KEEP {
            self.closed_tabs.remove(0);
        }
    }

    /// 탭 메뉴의 여러 탭 닫기 (#164): 누른 탭(t) 말고 모두, 그 오른쪽 모두, 또는 모두.
    /// 모두 닫으면 칸을 비울 수 없으니 시작 화면 탭 하나를 남긴다. 닫은 탭은 하나씩 Ctrl+Shift+T로 다시 연다
    pub(super) fn close_tabs(&mut self, p: usize, t: usize, set: CloseSet) {
        let n = self.panes[p].tabs.len();
        if t >= n {
            return;
        }
        let before = self.panes[p].tab().id;
        if set == CloseSet::All {
            if n == 1 && self.panes[p].tabs[0].loc == Location::Start {
                return;
            }
            let id = self.next_tab_id();
            self.panes[p].tabs.push(Tab::new(id, Location::Start));
        }
        // 뒤에서부터 빼야 앞의 번호가 그대로다
        for i in close_targets(set, t, n).into_iter().rev() {
            self.forget_tab(p, i);
        }
        let pane = &mut self.panes[p];
        pane.active = match set {
            // 누른 탭이 남는다 (그 앞의 탭을 뺐으니 0번)
            CloseSet::Others => 0,
            CloseSet::Right => pane.active.min(t),
            CloseSet::All => 0,
        };
        if self.panes[p].tab().id != before {
            self.after_tab_switch(p);
        }
        self.invalidate();
    }

    /// 마지막에 닫은 탭을 닫았던 칸(이제 없으면 지금 칸)에 다시 연다
    pub(super) fn reopen_closed_tab(&mut self) {
        let Some((p, loc, back, fwd)) = self.closed_tabs.pop() else {
            self.flash(self.active, "다시 열 탭이 없어요");
            return;
        };
        let p = if p < self.layout.count() { p } else { self.active };
        self.activate_pane(p);
        let id = self.next_tab_id();
        let pane = &mut self.panes[p];
        let idx = pane.active + 1;
        let mut tab = Tab::new(id, loc);
        tab.back = back;
        tab.fwd = fwd;
        pane.tabs.insert(idx, tab);
        pane.active = idx;
        self.after_tab_switch(p);
        self.invalidate();
    }


    /// 탭을 같은 칸 안에서 옮기거나 다른 칸으로 보낸다.
    /// 칸에 하나뿐인 탭은 그 칸을 비울 수 없으니 남겨 두고, 대상 칸에 같은 위치를 새 탭으로 연다
    pub(super) fn move_tab(&mut self, p: usize, t: usize, q: usize, at: usize) {
        if t >= self.panes[p].tabs.len() {
            return;
        }
        if p == q {
            let pane = &mut self.panes[p];
            let to = (if at > t { at - 1 } else { at }).min(pane.tabs.len() - 1);
            if to != t {
                let tab = pane.tabs.remove(t);
                pane.tabs.insert(to, tab);
                pane.active = to;
            }
            self.invalidate();
            return;
        }
        let tab = if self.panes[p].tabs.len() > 1 {
            let tab = self.panes[p].remove_tab(t);
            self.after_tab_switch(p);
            tab
        } else {
            let loc = self.panes[p].tab().loc.clone();
            Tab::new(self.next_tab_id(), loc)
        };
        let dst = &mut self.panes[q];
        let at = at.min(dst.tabs.len());
        dst.tabs.insert(at, tab);
        dst.active = at;
        self.activate_pane(q);
        self.after_tab_switch(q);
    }

    pub(super) fn activate_tab(&mut self, p: usize, t: usize) {
        if t < self.panes[p].tabs.len() && t != self.panes[p].active {
            self.panes[p].active = t;
            self.after_tab_switch(p);
        }
    }

    /// 칸 p에서 고른 탭 번호 (작은 것부터, #159). 지금 탭은 늘 들어 있고, 고른 칸이 아니면 지금 탭 하나뿐이다.
    /// 닫히거나 옮겨져 이 칸에 없는 id는 건너뛴다 (고른 탭을 읽는 곳은 모두 이것을 쓴다)
    pub(super) fn picked_tabs(&self, p: usize) -> Vec<usize> {
        let pane = &self.panes[p];
        let ids: &[u64] = if self.tab_pick.pane == p { &self.tab_pick.ids } else { &[] };
        picked_indices(&pane.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), pane.active, ids)
    }

    /// 칸 p의 이 탭 번호들을 고른 것으로 둔다 (지금 탭은 따로 더하지 않아도 들어 있다)
    pub(super) fn set_tab_pick(&mut self, p: usize, picked: &[usize]) {
        let ids = picked.iter().filter_map(|&i| self.panes[p].tabs.get(i).map(|t| t.id)).collect();
        self.tab_pick = TabPick { pane: p, ids };
    }

    pub(super) fn cycle_tab(&mut self, p: usize, back: bool) {
        let n = self.panes[p].tabs.len();
        let a = self.panes[p].active;
        self.activate_tab(p, util::wrap_step(a, n, back));
    }

    /// 탭을 바꾸면 그 탭을 다시 읽는다(보이지 않는 동안 바뀐 내용 반영)
    pub(super) fn after_tab_switch(&mut self, p: usize) {
        // 지금 탭이 바뀌면 그 칸에서 고른 탭은 풀린다 (#159. 여러 탭을 다루는 쪽은 뒤에 다시 고른다)
        if self.tab_pick.pane == p {
            self.tab_pick.ids.clear();
        }
        if matches!(self.edit_mode, EditMode::Rename(e) | EditMode::Address(e) if e == p) {
            self.cancel_edit();
        }
        self.start_keys = false;
        let t = self.panes[p].active;
        let fresh = self.panes[p].tab().generation == 0;
        // 다른 칸에서 옮겨 온 탭은 이 칸의 보기를 따른다 (트리 보기)
        let tree = self.panes[p].view == ViewMode::Tree;
        if self.panes[p].tab().tree != tree && !self.panes[p].tab().in_archive {
            let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
            let tab = self.panes[p].tab_mut();
            tab.tree = tree;
            tab.rebuild_view(sort, hidden);
        }
        self.load_at(p, t, !fresh);
        if p == self.active {
            let f = self.panes[p].tab().filter.clone();
            self.set_filter_edit_text(&f);
            // "현재 폴더" 범위로 찾는 중이면 이 탭의 폴더로 다시 찾는다
            self.pal_follow_scope();
        }
        self.sync_watches();
        self.update_title();
        self.tree_follow();
        self.layout_edits();
        self.invalidate();
    }

    pub(super) fn activate_pane(&mut self, p: usize) {
        if p == self.active || p >= self.layout.count() {
            return;
        }
        match self.edit_mode {
            EditMode::None => {}
            // 이름(파일·즐겨찾기·작업 공간)은 확정하고, 경로 입력은 취소한다 (탐색기와 같음)
            EditMode::Rename(_) | EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::SpaceName(..) | EditMode::WorkspaceRename => self.commit_rename(),
            EditMode::Address(_) => self.cancel_edit(),
        }
        self.active = p;
        // 고르기는 지금 칸에서만 (#159): 다른 칸으로 가면 앞 칸에서 고른 탭은 풀린다
        self.tab_pick.ids.clear();
        self.start_keys = false;
        let f = self.panes[p].tab().filter.clone();
        self.set_filter_edit_text(&f);
        // "현재 폴더" 범위로 찾는 중이면 이 칸의 폴더로 다시 찾는다
        self.pal_follow_scope();
        self.layout_edits();
        self.update_title();
        self.tree_follow();
        self.invalidate();
    }

    pub(super) fn cycle_pane(&mut self, back: bool) {
        let n = self.layout.count();
        let next = util::wrap_step(self.active, n, back);
        self.activate_pane(next);
    }

    pub(super) fn set_layout(&mut self, l: Layout) {
        if self.edit_mode != EditMode::None {
            self.cancel_edit();
        }
        self.close_view_menu();
        self.tab_pick.ids.clear();
        let before = self.layout.count();
        self.layout = l;
        if self.active >= l.count() {
            self.active = 0;
            let f = self.panes[0].tab().filter.clone();
            self.set_filter_edit_text(&f);
        }
        for p in 0..l.count() {
            if self.panes[p].tab().generation == 0 {
                self.load(p, false);
            } else if p >= before {
                // 숨어 있는 동안에는 감시하지 않았으니, 다시 보일 때 선택·스크롤을 지키며 새로 읽는다
                self.load(p, true);
            }
            self.clamp_scroll(p);
        }
        // 지금 칸이 바뀌었으면(칸을 줄여 지금 칸이 사라짐) "현재 폴더" 범위 검색도 따라간다
        self.pal_follow_scope();
        self.sync_watches();
        self.layout_edits();
        self.update_title();
        self.tree_follow();
        self.invalidate();
    }

    pub(super) fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        // 사이드바 폴더 트리도 숨긴 폴더를 보이거나 숨긴다
        self.tree_changed();
        let hidden = self.show_hidden;
        for pane in &mut self.panes {
            let sort = pane.sort;
            for tab in &mut pane.tabs {
                tab.rebuild_view(sort, hidden);
            }
        }
        self.clamp_all();
        self.layout_edits();
        self.invalidate();
    }

    pub(super) fn set_view(&mut self, p: usize, v: ViewMode) {
        if self.panes[p].view == v {
            return;
        }
        if self.edit_mode == EditMode::Rename(p) {
            self.cancel_edit();
        }
        self.panes[p].view = v;
        // 트리 보기로 오가면 펼친 하위 항목을 보이거나 숨긴다 (줄 수가 바뀌니 커서가 보이게 맞추기 전에)
        self.sync_tree(p);
        self.ensure_visible(p);
        self.invalidate();
    }

    pub(super) fn on_thumb(&mut self, img: crate::thumbs::Image) {
        self.thumb_wanted.remove(&img.key);
        // 훑어보기 창이 기다리던 그림이면 그 창의 그리기 판에 올린다 (본 창의 판과 따로다)
        let for_quick = match self.quick_missing.iter().position(|r| r.key == img.key) {
            Some(i) => {
                self.quick_missing.remove(i);
                true
            }
            None => false,
        };
        if img.pixels.is_empty() {
            if self.thumb_failed.len() > 4096 {
                self.thumb_failed.clear();
            }
            // html 화면을 찍지 못했으면 미리 보기 창은 코드로 돌아간다 (카드는 다음 그리기에서 글 카드로 바뀐다)
            self.page_shot_failed(&img.key);
            self.thumb_failed.insert(img.key);
            // 미리 보기가 이 그림을 기다리고 있으면 "미리 볼 수 없습니다"로 바꿔 그린다
            self.invalidate();
            self.invalidate_quick();
            return;
        }
        if for_quick {
            if self.quick_add_thumb(&img) {
                self.invalidate_quick();
            }
            return;
        }
        if self.gfx.add_thumb(img.key, img.w, img.h, &img.pixels) {
            self.invalidate();
        }
    }

    /// 본 창을 그린 뒤: 화면에 필요한데 없는 그림만 요청한다
    pub(super) fn request_thumbs(&mut self, missing: Vec<crate::thumbs::Request>) {
        self.list_missing = missing;
        self.send_thumbs();
    }

    /// 본 창과 훑어보기 창에 필요한 그림을 한 대기열로 요청한다 (대기열은 통째로 바뀐다). 같은 목록을 다시 보내지 않는다
    pub(super) fn send_thumbs(&mut self) {
        let mut keys = HashSet::new();
        let all: Vec<crate::thumbs::Request> = self.quick_missing.iter().chain(&self.list_missing).filter(|r| keys.insert(r.key.clone())).cloned().collect();
        if keys != self.thumb_wanted {
            self.thumb_wanted = keys;
            crate::thumbs::request(self.hwnd, all);
        }
    }

    /// 열 머리글·정렬 칩을 눌렀다: 같은 기준이면 방향을 뒤집고, 다른 기준이면 그 기준의 처음 방향으로
    pub(super) fn toggle_sort(&mut self, p: usize, key: OrderKey) {
        let sort = self.panes[p].sort.toggled(key);
        self.set_sort(p, sort);
    }

    /// 칸 p의 정렬을 바꾸고 그 칸의 모든 탭을 다시 늘어놓는다
    pub(super) fn set_sort(&mut self, p: usize, sort: Arrange) {
        let pane = &mut self.panes[p];
        pane.sort = sort;
        for tab in &mut pane.tabs {
            tab.rebuild_view(sort, self.show_hidden);
        }
        self.ensure_visible(p);
    }
}

/// 탭 줄에서 여러 개 고른 탭 (#159). 고르기는 한 칸에서만이고, 지금 탭은 늘 고른 것에 든다 (ids에 없어도)
#[derive(Default)]
pub(super) struct TabPick {
    pub pane: usize,
    pub ids: Vec<u64>,
}

/// 탭 id가 tab_ids 차례로 늘어선 칸에서 고른 탭 번호: pick에 든 것과 지금 탭 (작은 것부터)
pub(super) fn picked_indices(tab_ids: &[u64], active: usize, pick: &[u64]) -> Vec<usize> {
    (0..tab_ids.len()).filter(|&i| i == active || pick.contains(&tab_ids[i])).collect()
}

/// 탭을 Ctrl·Shift+클릭했을 때 새로 고른 탭 번호 (#159. 지금 탭은 바뀌지 않는다).
/// Shift: 지금 탭부터 누른 탭까지 (Ctrl도 누르면 고른 것에 더한다). Ctrl: 누른 탭을 넣거나 뺀다 (지금 탭은 뺄 수 없다)
pub(super) fn pick_click(n: usize, active: usize, picked: &[usize], t: usize, ctrl: bool, shift: bool) -> Vec<usize> {
    if t >= n {
        return picked.to_vec();
    }
    let mut out: Vec<usize> = if shift {
        let range = active.min(t)..=active.max(t);
        if ctrl { picked.iter().copied().chain(range).collect() } else { range.collect() }
    } else if ctrl && t != active {
        if picked.contains(&t) { picked.iter().copied().filter(|&i| i != t).collect() } else { picked.iter().copied().chain([t]).collect() }
    } else {
        picked.to_vec()
    };
    out.push(active);
    out.sort_unstable();
    out.dedup();
    out
}

/// 탭이 n개인 칸에서 closing(작은 것부터)을 닫은 뒤의 지금 탭: 남은 탭 차례의 번호.
/// 지금 탭이 남으면 그 탭, 닫히면 그 자리 뒤의 첫 남은 탭(없으면 마지막 남은 탭). 남는 탭이 없으면 None
pub(super) fn active_after_close(n: usize, active: usize, closing: &[usize]) -> Option<usize> {
    let left: Vec<usize> = (0..n).filter(|i| !closing.contains(i)).collect();
    if left.is_empty() {
        return None;
    }
    Some(match left.iter().position(|&i| i == active) {
        Some(k) => k,
        None => left.iter().position(|&i| i > active).unwrap_or(left.len() - 1),
    })
}

/// 탭이 n개인 칸에서 picked(작은 것부터)를 원래 차례의 at 앞으로 한 덩어리로 옮긴 차례 (옛 번호들. at은 0..=n)
pub(super) fn moved_order(n: usize, picked: &[usize], at: usize) -> Vec<usize> {
    let mut out: Vec<usize> = (0..at.min(n)).filter(|i| !picked.contains(i)).collect();
    out.extend(picked.iter().copied().filter(|&i| i < n));
    out.extend((at.min(n)..n).filter(|i| !picked.contains(i)));
    out
}

/// 탭 메뉴에서 한꺼번에 닫는 묶음 (#164)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CloseSet {
    /// 누른 탭만 남긴다
    Others,
    /// 누른 탭의 오른쪽 모두
    Right,
    /// 모두 (시작 화면 탭 하나를 새로 남긴다)
    All,
}

/// 탭이 n개인 칸에서 t번을 눌러 그 묶음을 닫을 때 닫는 탭 번호 (작은 것부터)
pub(super) fn close_targets(set: CloseSet, t: usize, n: usize) -> Vec<usize> {
    match set {
        CloseSet::Others => (0..n).filter(|&i| i != t).collect(),
        CloseSet::Right => (t + 1..n).collect(),
        CloseSet::All => (0..n).collect(),
    }
}

/// 탭 메뉴의 명령 번호 (#164)
mod tab_cmd {
    pub const CLOSE: u32 = 1;
    pub const OTHERS: u32 = 2;
    pub const RIGHT: u32 = 3;
    pub const ALL: u32 = 4;
    pub const REOPEN: u32 = 5;
    pub const COPY_PATH: u32 = 6;
    pub const PIN: u32 = 7;
    /// 다른 칸으로 옮기기 (#159): MOVE + 칸 번호
    pub const MOVE: u32 = 100;
}

/// 탭 메뉴를 만들 때 보는 것
pub(super) struct TabMenuState {
    /// 칸의 탭 수
    pub n: usize,
    /// 누른 탭 번호
    pub t: usize,
    /// 누른 탭이 함께 고른 탭이면 고른 탭 수, 아니면 0 (#159)
    pub picked: usize,
    /// 이 칸의 번호와 보이는 칸 수 (다른 칸으로 옮기기 줄)
    pub pane: usize,
    pub panes: usize,
    /// 칸에 시작 화면 탭 하나만 있다 (모두 닫아도 그대로)
    pub only_start: bool,
    /// 닫은 탭 기록이 있다
    pub can_reopen: bool,
    /// 누른 탭이 폴더를 보인다 (내 PC·시작 화면에는 경로가 없다)
    pub has_dir: bool,
    /// 누른 탭의 폴더를 이 공간에 고정할 수 있다 (폴더이고 압축 파일 안이 아니다, #181)
    pub can_pin: bool,
    /// 바꿀 수 있는 단축키의 이름 (keys.txt에서 뺐으면 None)
    pub close_key: Option<String>,
    pub reopen_key: Option<String>,
}

/// 탭 메뉴의 줄 (번호, 글). 쓸 수 없는 줄은 뺀다 (메뉴에 흐린 줄이 없어서. 레일 메뉴와 같다).
/// 고르는 글자: 닫기 C, 다른 탭 O, 오른쪽 R, 모두 L, 다시 열기 T, 경로 복사 A(탐색기의 "경로로 복사"), 이 공간에 고정 P
pub(super) fn tab_menu_items(s: &TabMenuState) -> Vec<(u32, String)> {
    use tab_cmd::*;
    let with_key = |label: &str, key: &Option<String>| match key {
        Some(k) => format!("{label}\t{k}"),
        None => label.to_string(),
    };
    let many = s.n > 1;
    // 함께 고른 탭을 눌렀으면 닫기는 고른 탭 모두, "다른 탭"은 고르지 않은 탭이다 (#159)
    let picked = s.picked > 1;
    let close_lines = [
        // 마지막 탭은 닫지 않는다 (Ctrl+W와 같다)
        many.then(|| (CLOSE, if picked { with_key(&format!("고른 탭 {}개 닫기(&C)", s.picked), &s.close_key) } else { with_key("닫기(&C)", &s.close_key) })),
        (many && s.picked < s.n).then(|| (OTHERS, if picked { "나머지 탭 닫기(&O)" } else { "다른 탭 모두 닫기(&O)" }.to_string())),
        (s.t + 1 < s.n).then(|| (RIGHT, "오른쪽 탭 닫기(&R)".to_string())),
        (!s.only_start).then(|| (ALL, "모두 닫기(&L)".to_string())),
    ];
    let mut items: Vec<(u32, String)> = close_lines.into_iter().flatten().collect();
    // 묶음 사이의 구분선 (첫 묶음이 비었으면 넣지 않는다)
    let sep = |items: &mut Vec<(u32, String)>| {
        if !items.is_empty() {
            items.push((0, String::new()));
        }
    };
    // 다른 칸으로 옮기기: 칸 번호는 명령 메뉴의 "N번 칸"과 같다. 고른 탭이면 모두 옮긴다.
    // 칸에 하나뿐인 탭은 옮기면 칸이 비니 두지 않는다 (끌면 같은 위치를 새 탭으로 연다)
    if s.panes > 1 && many {
        sep(&mut items);
        for q in (0..s.panes).filter(|&q| q != s.pane) {
            items.push((MOVE + q as u32, format!("{}번 칸으로 옮기기(&{})", q + 1, q + 1)));
        }
    }
    if s.can_reopen {
        sep(&mut items);
        items.push((REOPEN, with_key("닫은 탭 다시 열기(&T)", &s.reopen_key)));
    }
    if s.has_dir {
        sep(&mut items);
        items.push((COPY_PATH, "경로 복사(&A)".to_string()));
    }
    // 책갈피 단추 대신 (#181). 이미 고정돼 있으면 고를 때 알린다
    if s.can_pin {
        items.push((PIN, "이 공간에 고정(&P)".to_string()));
    }
    items
}

/// 탭의 오른쪽 버튼 메뉴 (#164). 누른 탭으로 바꾸지는 않는다 (브라우저와 같다)
pub(super) fn show_tab_menu(hwnd: HWND, p: usize, t: usize, pt: POINT) {
    use crate::keys::{Action, Combo};
    let Some((picked_ids, state)) = with_app(|a| {
        let pane = a.panes.get(p)?;
        let tab = pane.tabs.get(t)?;
        let picked = a.picked_tabs(p);
        let picked_ids: Vec<u64> = if picked.len() > 1 && picked.contains(&t) { picked.iter().map(|&i| pane.tabs[i].id).collect() } else { Vec::new() };
        Some((picked_ids, TabMenuState {
            n: pane.tabs.len(),
            t,
            picked: if picked.len() > 1 && picked.contains(&t) { picked.len() } else { 0 },
            pane: p,
            panes: a.layout.count(),
            only_start: pane.tabs.len() == 1 && tab.loc == Location::Start,
            can_reopen: !a.closed_tabs.is_empty(),
            has_dir: tab.loc.dir().is_some(),
            can_pin: tab.loc.dir().is_some_and(|d| crate::archive::archive_of(d).is_none()),
            close_key: a.keys.get(Action::CloseTab).map(Combo::label),
            reopen_key: a.keys.get(Action::ReopenTab).map(Combo::label),
        }))
    })
    .flatten() else {
        return;
    };
    let items = tab_menu_items(&state);
    if items.is_empty() {
        return;
    }
    let pairs: Vec<(u32, &str)> = items.iter().map(|(id, l)| (*id, l.as_str())).collect();
    let cmd = fav_ui::popup_menu(hwnd, pt, &pairs);
    with_app(|a| {
        // 메뉴가 떠 있는 동안 탭이 바뀌었으면(파일 작업 끝 등) 하지 않는다
        if a.panes.get(p).is_none_or(|pane| pane.tabs.len() != state.n) {
            return;
        }
        // 메뉴를 열 때 고른 탭으로 한다 (그 사이 고른 것이 바뀌었어도)
        let picked = !picked_ids.is_empty();
        if picked {
            a.tab_pick = TabPick { pane: p, ids: picked_ids.clone() };
        }
        match cmd {
            tab_cmd::CLOSE if picked => a.close_picked(p),
            tab_cmd::CLOSE => a.close_tab(p, t),
            tab_cmd::OTHERS if picked => a.close_unpicked(p),
            tab_cmd::OTHERS => a.close_tabs(p, t, CloseSet::Others),
            c if c >= tab_cmd::MOVE && ((c - tab_cmd::MOVE) as usize) < a.layout.count() => {
                let q = (c - tab_cmd::MOVE) as usize;
                let at = a.panes[q].tabs.len();
                if picked {
                    a.move_picked(p, q, at);
                } else {
                    a.move_tab(p, t, q, at);
                }
            }
            tab_cmd::RIGHT => a.close_tabs(p, t, CloseSet::Right),
            tab_cmd::ALL => a.close_tabs(p, t, CloseSet::All),
            tab_cmd::REOPEN => a.reopen_closed_tab(),
            tab_cmd::COPY_PATH => a.copy_tab_path(p, t),
            tab_cmd::PIN => {
                if let Some(d) = a.panes[p].tabs.get(t).and_then(|tab| tab.loc.dir().map(String::from)) {
                    a.pin_one(p, &d, None);
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(n: usize, t: usize) -> TabMenuState {
        TabMenuState { n, t, picked: 0, pane: 0, panes: 1, only_start: false, can_reopen: true, has_dir: true, can_pin: true, close_key: Some("Ctrl+W".into()), reopen_key: Some("Ctrl+Shift+T".into()) }
    }

    fn ids(items: &[(u32, String)]) -> Vec<u32> {
        items.iter().map(|l| l.0).collect()
    }

    #[test]
    fn tab_menu_full() {
        let items = tab_menu_items(&state(3, 1));
        assert_eq!(ids(&items), vec![1, 2, 3, 4, 0, 5, 0, 6, 7]);
        assert_eq!(items[8].1, "이 공간에 고정(&P)");
        assert_eq!(items[0].1, "닫기(&C)\tCtrl+W");
        assert_eq!(items[5].1, "닫은 탭 다시 열기(&T)\tCtrl+Shift+T");
    }

    #[test]
    fn tab_menu_drops_lines_it_cannot_do() {
        // 마지막 탭: 오른쪽 탭이 없다
        assert_eq!(ids(&tab_menu_items(&state(3, 2))), vec![1, 2, 4, 0, 5, 0, 6, 7]);
        // 탭 하나 (폴더): 모두 닫기만 (시작 화면으로)
        assert_eq!(ids(&tab_menu_items(&state(1, 0))), vec![4, 0, 5, 0, 6, 7]);
        // 압축 파일 안의 폴더: 경로 복사는 되고 고정은 없다
        assert_eq!(ids(&tab_menu_items(&TabMenuState { can_pin: false, ..state(1, 0) })), vec![4, 0, 5, 0, 6]);
        // 시작 화면 탭 하나, 닫은 탭 없음: 메뉴가 비어 띄우지 않는다
        let s = TabMenuState { only_start: true, can_reopen: false, has_dir: false, can_pin: false, ..state(1, 0) };
        assert!(tab_menu_items(&s).is_empty());
        // 시작 화면 탭 하나, 닫은 탭 있음: 구분선 없이 다시 열기만
        let s = TabMenuState { only_start: true, has_dir: false, can_pin: false, ..state(1, 0) };
        assert_eq!(ids(&tab_menu_items(&s)), vec![5]);
        // 단축키를 뺐으면 글자만
        let s = TabMenuState { close_key: None, ..state(2, 0) };
        assert_eq!(tab_menu_items(&s)[0].1, "닫기(&C)");
    }

    #[test]
    fn picked_indices_keep_active_and_skip_gone_ids() {
        // 탭 id 10, 11, 12, 13. 지금 탭은 1번(11)
        assert_eq!(picked_indices(&[10, 11, 12, 13], 1, &[]), vec![1]);
        assert_eq!(picked_indices(&[10, 11, 12, 13], 1, &[13, 10]), vec![0, 1, 3]);
        // 닫히거나 옮겨진 id(99)는 건너뛴다
        assert_eq!(picked_indices(&[10, 11, 12, 13], 1, &[99, 12]), vec![1, 2]);
    }

    #[test]
    fn pick_click_rules() {
        // 탭 5개, 지금 탭 1번
        // Ctrl: 넣고 빼기
        assert_eq!(pick_click(5, 1, &[1], 3, true, false), vec![1, 3]);
        assert_eq!(pick_click(5, 1, &[1, 3], 3, true, false), vec![1]);
        // Ctrl+지금 탭: 뺄 수 없다
        assert_eq!(pick_click(5, 1, &[1, 3], 1, true, false), vec![1, 3]);
        // Shift: 지금 탭부터 누른 탭까지 (앞서 고른 것은 바뀐다)
        assert_eq!(pick_click(5, 1, &[1, 4], 3, false, true), vec![1, 2, 3]);
        assert_eq!(pick_click(5, 3, &[3], 0, false, true), vec![0, 1, 2, 3]);
        // Ctrl+Shift: 고른 것에 그 범위를 더한다
        assert_eq!(pick_click(5, 1, &[1, 4], 2, true, true), vec![1, 2, 4]);
        // 없는 탭 번호: 그대로
        assert_eq!(pick_click(5, 1, &[1, 3], 9, true, false), vec![1, 3]);
    }

    #[test]
    fn active_after_close_picks_next_left_tab() {
        // 지금 탭(2)이 남는다: 앞의 0을 닫았으니 1
        assert_eq!(active_after_close(5, 2, &[0]), Some(1));
        // 지금 탭(1)을 닫는다: 그 뒤의 첫 남은 탭(4) → 남은 차례 [0, 4]의 1
        assert_eq!(active_after_close(5, 1, &[1, 2, 3]), Some(1));
        // 뒤에 남은 탭이 없으면 마지막 남은 탭
        assert_eq!(active_after_close(5, 4, &[3, 4]), Some(2));
        // 다 닫으면 None (부르는 쪽이 시작 화면 탭을 둔다)
        assert_eq!(active_after_close(3, 0, &[0, 1, 2]), None);
    }

    #[test]
    fn moved_order_keeps_block_together() {
        // [0 1 2 3 4]에서 1, 3을 4 앞으로
        assert_eq!(moved_order(5, &[1, 3], 4), vec![0, 2, 1, 3, 4]);
        // 맨 앞으로, 맨 뒤로
        assert_eq!(moved_order(5, &[2, 4], 0), vec![2, 4, 0, 1, 3]);
        assert_eq!(moved_order(5, &[0, 1], 5), vec![2, 3, 4, 0, 1]);
        // 덩어리 안쪽 자리에 놓으면 떨어져 있던 것이 붙는다
        assert_eq!(moved_order(5, &[1, 3], 2), vec![0, 1, 3, 2, 4]);
    }

    #[test]
    fn tab_menu_with_picked_tabs_and_panes() {
        // 고른 탭 3개 중 하나를 눌렀다: 닫기는 고른 탭 모두, 다른 탭은 "나머지"
        let items = tab_menu_items(&TabMenuState { picked: 3, ..state(5, 1) });
        assert_eq!(ids(&items), vec![1, 2, 3, 4, 0, 5, 0, 6, 7]);
        assert_eq!(items[0].1, "고른 탭 3개 닫기(&C)\tCtrl+W");
        assert_eq!(items[1].1, "나머지 탭 닫기(&O)");
        // 칸의 탭을 모두 골랐으면 나머지가 없다
        assert_eq!(ids(&tab_menu_items(&TabMenuState { picked: 3, ..state(3, 2) })), vec![1, 4, 0, 5, 0, 6, 7]);
        // 칸이 셋이고 2번 칸(번호 1)의 탭: 1번·3번 칸으로 옮기기
        let items = tab_menu_items(&TabMenuState { pane: 1, panes: 3, ..state(2, 0) });
        assert_eq!(ids(&items), vec![1, 2, 3, 4, 0, 100, 102, 0, 5, 0, 6, 7]);
        assert_eq!(items[5].1, "1번 칸으로 옮기기(&1)");
        assert_eq!(items[6].1, "3번 칸으로 옮기기(&3)");
        // 칸에 하나뿐인 탭은 옮기기 줄이 없다
        assert_eq!(ids(&tab_menu_items(&TabMenuState { pane: 1, panes: 3, ..state(1, 0) })), vec![4, 0, 5, 0, 6, 7]);
    }

    #[test]
    fn close_targets_by_set() {
        assert_eq!(close_targets(CloseSet::Others, 1, 4), vec![0, 2, 3]);
        assert_eq!(close_targets(CloseSet::Right, 1, 4), vec![2, 3]);
        assert_eq!(close_targets(CloseSet::Right, 3, 4), Vec::<usize>::new());
        assert_eq!(close_targets(CloseSet::All, 0, 3), vec![0, 1, 2]);
        assert_eq!(close_targets(CloseSet::Others, 0, 1), Vec::<usize>::new());
    }
}
