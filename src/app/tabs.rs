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

    pub(super) fn cycle_tab(&mut self, p: usize, back: bool) {
        let n = self.panes[p].tabs.len();
        let a = self.panes[p].active;
        self.activate_tab(p, util::wrap_step(a, n, back));
    }

    /// 탭을 바꾸면 그 탭을 다시 읽는다(보이지 않는 동안 바뀐 내용 반영)
    pub(super) fn after_tab_switch(&mut self, p: usize) {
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
}

/// 탭 메뉴를 만들 때 보는 것
pub(super) struct TabMenuState {
    /// 칸의 탭 수
    pub n: usize,
    /// 누른 탭 번호
    pub t: usize,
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
    let close_lines = [
        // 마지막 탭은 닫지 않는다 (Ctrl+W와 같다). 탭 여러 개 고르기(#159)가 들어오면 "고른 탭 닫기"는 이 줄 아래에 둔다
        many.then(|| (CLOSE, with_key("닫기(&C)", &s.close_key))),
        many.then(|| (OTHERS, "다른 탭 모두 닫기(&O)".to_string())),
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
    let Some(state) = with_app(|a| {
        let pane = a.panes.get(p)?;
        let tab = pane.tabs.get(t)?;
        Some(TabMenuState {
            n: pane.tabs.len(),
            t,
            only_start: pane.tabs.len() == 1 && tab.loc == Location::Start,
            can_reopen: !a.closed_tabs.is_empty(),
            has_dir: tab.loc.dir().is_some(),
            can_pin: tab.loc.dir().is_some_and(|d| crate::archive::archive_of(d).is_none()),
            close_key: a.keys.get(Action::CloseTab).map(Combo::label),
            reopen_key: a.keys.get(Action::ReopenTab).map(Combo::label),
        })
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
        match cmd {
            tab_cmd::CLOSE => a.close_tab(p, t),
            tab_cmd::OTHERS => a.close_tabs(p, t, CloseSet::Others),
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
        TabMenuState { n, t, only_start: false, can_reopen: true, has_dir: true, can_pin: true, close_key: Some("Ctrl+W".into()), reopen_key: Some("Ctrl+Shift+T".into()) }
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
    fn close_targets_by_set() {
        assert_eq!(close_targets(CloseSet::Others, 1, 4), vec![0, 2, 3]);
        assert_eq!(close_targets(CloseSet::Right, 1, 4), vec![2, 3]);
        assert_eq!(close_targets(CloseSet::Right, 3, 4), Vec::<usize>::new());
        assert_eq!(close_targets(CloseSet::All, 0, 3), vec![0, 1, 2]);
        assert_eq!(close_targets(CloseSet::Others, 0, 1), Vec::<usize>::new());
    }
}
