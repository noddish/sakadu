//! 작업 공간: 바꾸고, 새로 만들고, 이름·색·아이콘을 바꾸고, 차례를 옮기고, 지운다. 작업 공간 메뉴의 줄과 그 실행도 여기 있다.
//! 표시 방식(아이콘 나열 ws_rail.rs, 드롭박스 ws_drop.rs, 회전판 ws_carousel.rs)과 상관없는 것만 둔다: 각 방식은 여기 것을 부르고,
//! 서로는 부르지 않는다 (회전판형은 레일 없는 방식끼리 접힌 단추와 바꾸기 판을 드롭박스형과 함께 쓴다).
//! 바꿀 때 지금 작업 공간은 그 순간의 화면으로 저장해 두고(save_session도 늘 지금 작업 공간을 함께 저장한다),
//! 고른 작업 공간의 칸 나누기·칸·탭, 사이드 패널, 미리 보기와 고정한 파일, 검색어를 되살린다. 강조 색도 그 공간의 색으로 바뀐다.
//! 떠나는 공간의 칸·탭(읽어 둔 목록, 선택, 스크롤)은 메모리에 두었다가, 돌아오면 바로 보여 주고 뒤에서 새로 읽는다.
//! 패널의 자리와 그리기는 sidebar.rs, 고정한 것의 동작은 fav_ui.rs, 저장 형식은 workspaces.rs

use super::*;
use crate::workspaces::{self, Workspace};
use sakadu::ui::rail::{RAIL_ITEM, rail_image_rect};
use sakadu::ws_icon::{self, IconError};
use std::path::Path;

/// 아이콘 그림을 긴 변이 px를 넘지 않게 푼다 (WIC. 미리 곱한 BGRA).
/// WIC는 그림 자료가 깨진 PNG도 오류 없이 빈 그림(전부 투명)으로 푼다: 보이는 점이 하나도 없으면 풀지 못한 것으로 본다
fn decode_icon(path: &Path, px: u32) -> Option<(u32, u32, Vec<u8>)> {
    crate::thumbs::image_file(&path.to_string_lossy(), px).filter(|(_, _, pixels)| pixels.iter().skip(3).step_by(4).any(|alpha| *alpha != 0))
}

impl App {
    /// 시작할 때: 세션이 다른 작업 공간(또는 작업 공간 없는 예전 빌드)의 화면이면 지금 작업 공간의 화면으로 연다.
    /// 그러지 않으면 그 화면이 지금 작업 공간에 덮어써진다
    pub(super) fn restore_workspace_if_needed(&mut self) {
        if !std::mem::take(&mut self.ws_restore) {
            return;
        }
        if let Some(state) = self.workspaces.current.and_then(|c| self.workspaces.list.get(c)).map(|w| w.state.clone()) {
            self.apply_screen(&state, None);
        }
    }

    /// 작업 공간이 하나도 없으면 지금 화면으로 '기본' 공간을 만든다 (레일에는 늘 지금 공간이 있다)
    pub(super) fn ensure_workspace(&mut self) {
        if self.workspaces.list.is_empty() {
            let state = self.screen_state();
            self.workspaces.ensure_one(|| state);
            self.save_workspaces();
        }
    }

    /// 지금 쓸 강조 색의 키: 지금 작업 공간의 색, 정하지 않았으면 설정의 강조 색
    fn accent_key(&self) -> &str {
        self.workspaces.current().map(|w| w.color.as_str()).filter(|c| !c.is_empty()).unwrap_or(&self.look.accent)
    }

    /// 지금 설정과 작업 공간 색에 맞춘 테마 (설정·시스템 색·작업 공간이 바뀐 뒤 다시 정한다)
    pub(super) fn resolve_theme(&self) -> crate::theme::Theme {
        crate::theme::resolve(&self.look.theme, self.accent_key())
    }

    /// 작업 공간이나 그 색이 바뀐 뒤: 강조 색을 그 공간의 색으로
    fn apply_space_color(&mut self) {
        self.theme = self.resolve_theme();
        self.apply_window_theme();
    }

    /// 지금 작업 공간이 바뀐 뒤: 사이드바 목록을 맨 위로. 고정한 것이 다른 목록이라,
    /// 앞 공간에서 내려 둔 스크롤이 남으면 새 공간의 줄이 보이는 곳 위로 밀려 올라간다
    fn reset_side_scroll(&mut self) {
        self.side_scroll_memo[Panel::Main as usize] = 0.0;
        if self.side_panel() == Some(Panel::Main) {
            self.side_scroll = 0.0;
        }
        // 키보드 자리도 처음부터: 다음에 사이드바로 오면 이 공간의 맨 위 줄에서 시작한다
        self.top_sel = None;
        self.side_kb_seen = false;
        self.refresh_hover();
    }

    /// 그 작업 공간의 색 (레일 아이콘에 쓴다). 색을 정하지 않았으면 설정의 강조 색
    pub(super) fn space_color(&self, w: &Workspace) -> Color {
        let key = if w.color.is_empty() { self.look.accent.as_str() } else { w.color.as_str() };
        crate::theme::accent_color(key, self.theme.dark).unwrap_or(self.theme.accent)
    }

    /// 모든 공간의 모습 (레일·회전판 타일): 색, 칸 나누기 모양, 고른 그림
    pub(super) fn space_looks(&self) -> Vec<sakadu::ui::rail::RailSpace> {
        use sakadu::ui::rail::RailSpace;
        let current = self.workspaces.current.unwrap_or(0);
        self.workspaces
            .list
            .iter()
            .enumerate()
            .map(|(i, w)| {
                // 고른 그림이 풀려 있을 때만 그 그림으로 (없거나 읽지 못했으면 고른 기본 아이콘, 그것도 없으면 가방)
                let custom = self.ws_icons.contains_key(&w.icon);
                let glyph = Some(sakadu::ws_icon::glyph_or_default(&w.icon));
                // 지금 공간은 화면을 따라간다: 저장해 둔 것이 아니라 지금 칸 나누기와 지금 강조 색
                if i == current {
                    RailSpace { color: self.theme.accent, layout: self.layout, custom, glyph }
                } else {
                    RailSpace { color: self.space_color(w), layout: Layout::ALL[(w.state.layout as usize).min(4)], custom, glyph }
                }
            })
            .collect()
    }

    /// 이름 입력 상자의 테두리 자리 (사이드바 패널 머리의 이름 줄. 드롭박스형은 공간 아이콘 오른쪽부터, 회전판형은 타일 아래 이름 줄)
    pub(super) fn workspace_rename_rect(&self) -> R {
        match self.ws_view() {
            sakadu::ui::ws_switch::WsView::Rail => self.side_title_rect().map(|r| R::new(r.l - 4.0, r.t + 3.0, r.r, r.b - 3.0)),
            sakadu::ui::ws_switch::WsView::Dropdown => self.drop_rename_rect(),
            sakadu::ui::ws_switch::WsView::Carousel => self.carousel_rename_rect(),
        }
        .unwrap_or_default()
    }

    /// 지금 화면 (창 위치·화면 설정까지. 작업 공간으로 쓸 때는 바꿀 때 그 부분을 쓰지 않는다)
    pub(super) fn screen_state(&self) -> session::Session {
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        unsafe {
            let _ = GetWindowPlacement(self.hwnd, &mut wp);
        }
        let r = wp.rcNormalPosition;
        session::Session {
            window: Some([r.left, r.top, r.right - r.left, r.bottom - r.top]),
            maximized: wp.showCmd == SW_SHOWMAXIMIZED.0 as u32,
            layout: self.layout.index() as u8,
            split: self.split,
            active: self.active,
            show_hidden: self.show_hidden,
            preview: self.preview.is_some(),
            // 맥 앱의 값이라 Windows에는 없다: 기본값(켜짐)을 그대로 둔다
            auto_preview: true,
            auto_card: self.auto_card,
            new_tab: self.new_tab_home.clone(),
            recent: self.recent.clone(),
            side: self.side_pinned.map_or("none", Panel::key).to_string(),
            side_w: self.side_w,
            pin: self.preview_pin().map(|(p, _)| p),
            pin_id: self.preview_pin().and_then(|(_, id)| id),
            ws: self.workspaces.current_name().map(str::to_string),
            query: edit_text(self.search_edit),
            scope_here: self.pal_here,
            folded: self.links_folded.then(|| link_side::FOLD_KEY.to_string()).into_iter().collect(),
            look: self.look.clone(),
            panes: self
                .panes
                .iter()
                .map(|p| session::PaneState {
                    tabs: p.tabs.iter().map(|t| t.loc.to_session()).collect(),
                    active: p.active,
                    cols: p.cols,
                    sort_key: p.sort.code(),
                    sort_desc: p.sort.desc,
                    view: p.view.code(),
                })
                .collect(),
        }
    }

    /// 지금 작업 공간에 지금 화면을 적어 두고 파일로 저장한다. 저장하지 못했으면 그 오류
    pub(super) fn try_save_workspaces(&mut self) -> std::io::Result<()> {
        if let Some(c) = self.workspaces.current {
            let state = self.screen_state();
            if let Some(w) = self.workspaces.list.get_mut(c) {
                w.state = state;
            }
        }
        workspaces::save(&self.workspaces)
    }

    /// 지금 작업 공간에 지금 화면을 적어 두고 파일로 저장한다 (저장하지 못하면 기록만 남긴다)
    pub(super) fn save_workspaces(&mut self) {
        if let Err(e) = self.try_save_workspaces() {
            crate::diag::log(|| format!("workspaces: save failed: {e}"));
        }
    }

    /// 지금 화면을 새 작업 공간으로 저장하고, 패널 머리에서 이름을 바로 고칠 수 있게 한다.
    /// 색은 다른 공간이 쓰지 않는 것을 주고, 고정한 것은 비운 채로 시작한다
    pub(super) fn new_workspace(&mut self) {
        // 지금 작업 공간은 지금 화면으로 저장해 둔다 (새 작업 공간도 같은 화면에서 시작한다)
        self.save_workspaces();
        // 탭·칸 나누기는 그대로 가져가고, 정렬·분류·보기 형태는 설정의 기본 보기로 시작한다 (#177)
        self.set_panes_to_default_view();
        let title = self.panes[self.active].tab().loc.title();
        let base = match self.panes[self.active].tab().loc {
            Location::Dir(_) => title,
            _ => format!("작업 공간 {}", self.workspaces.list.len() + 1),
        };
        let name = self.workspaces.unique_name(&workspaces::clean_name(&base), None);
        let mut ws = Workspace::new(name, self.screen_state());
        ws.color = self.workspaces.next_color(&self.look.accent).to_string();
        self.workspaces.list.push(ws);
        self.workspaces.current = Some(self.workspaces.list.len() - 1);
        self.reset_side_scroll();
        self.save_workspaces();
        self.apply_space_color();
        self.begin_workspace_rename();
        self.tip_tried(Tip::Space);
    }

    /// 지금 화면의 칸 넷(숨은 칸 포함)에 설정의 기본 보기를 건다 (#177). 바뀐 칸이 있으면 true
    pub(super) fn set_panes_to_default_view(&mut self) -> bool {
        let (sort, view) = (self.look.def_sort, self.look.def_view);
        let mut changed = false;
        for p in 0..self.panes.len() {
            if self.panes[p].sort != sort {
                self.set_sort(p, sort);
                changed = true;
            }
            if self.panes[p].view != view {
                self.set_view(p, view);
                changed = true;
            }
        }
        if changed {
            self.invalidate();
        }
        changed
    }

    /// 설정의 '모든 칸에 적용' (#177): 지금 화면의 칸, 모든 Workspace에 저장된 칸에 기본 보기를 걸고 저장한다.
    /// 다른 공간을 떠날 때 메모리에 둔 칸은 버린다: 돌아가면 바뀐 저장값으로 다시 읽는다. 바뀐 칸이 있으면 true
    pub(super) fn apply_default_view_everywhere(&mut self) -> bool {
        let live = self.set_panes_to_default_view();
        let saved = self.workspaces.apply_view(self.look.def_sort, self.look.def_view) > 0;
        self.ws_panes.clear();
        self.save_workspaces();
        self.save_session();
        live || saved
    }

    pub(super) fn begin_workspace_rename(&mut self) {
        let Some(name) = self.workspaces.current_name().map(str::to_string) else { return };
        if self.edit_mode != EditMode::None {
            self.cancel_edit();
        }
        self.show_rename_panel();
        self.edit_mode = EditMode::WorkspaceRename;
        // 자리에 먼저 놓고 글자를 넣는다 (좁은 상자에서 통째로 고르면 앞부분이 밀린 채 남는다)
        self.layout_edits();
        set_edit_text(self.rename_edit, &name);
        set_edit_sel(self.rename_edit, 0, -1);
        self.focus();
        self.invalidate();
    }

    pub(super) fn commit_workspace_rename(&mut self) {
        let text = workspaces::clean_name(&edit_text(self.rename_edit));
        self.close_edit();
        let Some(c) = self.workspaces.current else { return };
        if text.is_empty() || self.workspaces.list[c].name == text {
            return;
        }
        let name = self.workspaces.unique_name(&text, Some(c));
        self.workspaces.list[c].name = name;
        self.save_workspaces();
    }

    /// 저장한 작업 공간 i로 바꾼다. 지금 작업 공간은 지금 화면으로 저장해 둔다
    pub(super) fn switch_workspace(&mut self, i: usize) {
        if self.workspaces.current == Some(i) || i >= self.workspaces.list.len() {
            return;
        }
        // 멈춤 기록(slow.txt)에 어느 걸음에서 멈췄는지 남게 걸음마다 이름을 바꾼다
        let _stage = crate::stall::stage("작업 공간 바꾸기: 떠나는 공간 저장");
        self.save_workspaces();
        let leaving = self.workspaces.current;
        self.workspaces.current = Some(i);
        crate::stall::step("작업 공간 바꾸기: 색·테마");
        self.reset_side_scroll();
        self.apply_space_color();
        let state = self.workspaces.list[i].state.clone();
        let kept = self.ws_panes.remove(&i);
        let mut left = self.apply_screen(&state, kept);
        crate::stall::step("작업 공간 바꾸기: 떠난 공간 정리");
        if let Some(o) = leaving {
            // 칸마다 보이던 탭의 목록만 남긴다 (돌아오면 바로 보이게). 뒤 탭은 고른 것·스크롤만 적어 두고 목록을 놓는다:
            // 뒤 탭은 고를 때 어차피 다시 읽으므로(after_tab_switch) 목록을 들고 있을 까닭이 없다
            for pane in &mut left {
                let active = pane.active;
                for (_, tab) in pane.tabs.iter_mut().enumerate().filter(|(t, _)| *t != active) {
                    release_listing(tab);
                }
            }
            self.ws_panes.insert(o, left);
        }
        crate::stall::step("작업 공간 바꾸기: 마무리 저장");
        self.save_workspaces();
        self.save_session();
        self.carousel_switched(leaving, i);
    }

    /// 작업 공간 i를 지운다 (마지막 하나는 지우지 않는다). 지금 공간을 지웠으면 그 자리의 다음 공간으로 바꾼다
    pub(super) fn delete_workspace_at(&mut self, i: usize) {
        if self.edit_mode == EditMode::WorkspaceRename {
            self.cancel_edit();
        }
        // 다른 공간을 지울 때는 지금 화면을 지금 공간에 먼저 적어 둔다
        if self.workspaces.current != Some(i) {
            self.save_workspaces();
        }
        let before = self.workspaces.list.len();
        let switched = self.workspaces.remove(i);
        if self.workspaces.list.len() < before {
            // 지운 공간 뒤의 번호가 하나씩 당겨지므로, 메모리에 둔 칸·탭도 같은 번호로 옮긴다.
            // 지금 공간이 아닌 것을 지워도 해야 한다: 안 하면 지운 공간의 칸이 다음 공간 번호에 남아 그 공간을 덮어쓴다
            self.ws_panes = renumber_after_removal(std::mem::take(&mut self.ws_panes), i);
        }
        if switched {
            self.ws_panes.clear();
            self.reset_side_scroll();
            self.apply_space_color();
            if let Some(state) = self.workspaces.current().map(|w| w.state.clone()) {
                self.apply_screen(&state, None);
            }
        }
        self.side_clamp_scroll();
        self.save_workspaces();
        self.save_session();
        // 지운 공간만 쓰던 아이콘 사본도 지운다
        if let Some(dir) = ws_icon::dir() {
            ws_icon::prune(&dir, &self.workspaces);
        }
        self.invalidate();
    }

    /// 작업 공간 i의 색을 바꾼다 (빈 글자면 설정의 강조 색을 따른다)
    pub(super) fn set_workspace_color(&mut self, i: usize, color: &str) {
        let Some(w) = self.workspaces.list.get_mut(i) else { return };
        w.color = color.to_string();
        if self.workspaces.current == Some(i) {
            self.apply_space_color();
        }
        self.save_workspaces();
        self.invalidate();
    }

    /// 공간 from을 자리 to로 옮긴다 (to는 옮긴 뒤의 자리). 메모리에 둔 칸·탭도 같은 공간을 따라 번호를 옮기고 저장한다. 옮겼으면 true
    pub(super) fn move_workspace(&mut self, from: usize, to: usize) -> bool {
        if !self.workspaces.move_space(from, to) {
            return false;
        }
        self.ws_panes = std::mem::take(&mut self.ws_panes).into_iter().map(|(k, v)| (workspaces::moved_index(k, from, to), v)).collect();
        self.save_workspaces();
        self.save_session();
        self.invalidate();
        true
    }

    /// 공간 i가 고른 그림을 at에 그린다 (있으면. 미리 풀어 둔 픽셀로). 자리는 표시 방식이 정한다
    pub(super) fn paint_ws_image(&mut self, i: usize, at: R) {
        if let Some((id, (w, h, pixels))) = self.workspaces.list.get(i).and_then(|ws| self.ws_icons.get_key_value(&ws.icon)) {
            self.gfx.image(&format!("wsicon:{id}:{w}x{h}"), *w, *h, pixels, at);
        }
    }

    /// 레일의 그림 자리를 지금 배율로 그릴 때의 픽셀 수 (드롭박스 단추의 더 작은 자리에도 이 그림을 줄여 쓴다)
    fn ws_icon_px(&self) -> u32 {
        (rail_image_rect(R::new(0.0, 0.0, RAIL_ITEM, RAIL_ITEM)).w() * self.scale()).round().max(1.0) as u32
    }

    /// 작업 공간들이 고른 아이콘을 설정 폴더의 사본에서 풀어 둔다 (시작할 때, 배율이 바뀔 때). 그릴 때는 이 그림만 쓴다.
    /// 사본이 없거나 풀리지 않는 아이콘은 빠진다: 그 공간은 기본 그림(가방)으로 보인다
    pub(super) fn load_ws_icons(&mut self) {
        self.ws_icons.clear();
        let Some(dir) = ws_icon::dir() else { return };
        let px = self.ws_icon_px();
        for w in &self.workspaces.list {
            if w.icon.is_empty() || self.ws_icons.contains_key(&w.icon) {
                continue;
            }
            if let Some(image) = ws_icon::load(&dir, &w.icon, |p| decode_icon(p, px)) {
                self.ws_icons.insert(w.icon.clone(), image);
            }
        }
    }

    /// 작업 공간 i의 아이콘을 고른 PNG로 바꾼다 (지금 공간이 아니어도 그 공간만). 그림이 풀린 뒤에 설정 폴더에 넣고 저장한다.
    /// 쓸 수 없는 파일이면 아무것도 바꾸지 않고 그 까닭을 돌려준다
    pub(super) fn set_workspace_icon(&mut self, i: usize, src: &Path) -> Result<(), IconError> {
        let dir = ws_icon::dir().ok_or_else(|| IconError::Write(std::io::Error::other("APPDATA 없음")))?;
        let px = self.ws_icon_px();
        let (id, image) = ws_icon::assign(&mut self.workspaces, i, &dir, src, |p| decode_icon(p, px))?;
        self.ws_icons.insert(id, image);
        self.ws_icons_changed(&dir);
        Ok(())
    }

    /// 작업 공간 i의 아이콘을 고를 수 있는 기본 아이콘(ws_icon::BUILTIN의 이름)으로 바꾼다
    pub(super) fn set_workspace_builtin_icon(&mut self, i: usize, id: &str) {
        let Some(dir) = ws_icon::dir() else { return };
        if ws_icon::assign_builtin(&mut self.workspaces, i, id) {
            self.ws_icons_changed(&dir);
        }
    }

    /// 작업 공간 i를 기본 그림(가방)으로 되돌린다
    pub(super) fn reset_workspace_icon(&mut self, i: usize) {
        let Some(dir) = ws_icon::dir() else { return };
        if ws_icon::reset(&mut self.workspaces, i) {
            self.ws_icons_changed(&dir);
        }
    }

    /// 아이콘이 바뀐 뒤: 저장하고, 어느 공간도 쓰지 않게 된 사본과 풀어 둔 그림을 버린다
    fn ws_icons_changed(&mut self, dir: &Path) {
        self.save_workspaces();
        ws_icon::prune(dir, &self.workspaces);
        let list = &self.workspaces.list;
        self.ws_icons.retain(|id, _| list.iter().any(|w| w.icon == *id));
        self.invalidate();
    }

    /// 저장해 둔 화면으로 바꾼다: 칸 나누기·칸·탭, 사이드 패널(너비 포함), 미리 보기와 고정한 파일, 검색어·범위.
    /// 창 위치·숨김 항목·화면 설정·최근 위치는 작업 공간과 상관없어 그대로 둔다.
    /// kept는 이 공간을 떠날 때 메모리에 둔 칸·탭: 있으면 그 목록·선택·스크롤을 바로 보이고 뒤에서 새로 읽는다.
    /// 바꾸기 전의 칸·탭을 돌려준다 (떠나는 공간에 두도록)
    fn apply_screen(&mut self, s: &session::Session, kept: Option<Vec<Pane>>) -> Vec<Pane> {
        // 끝나면 앞의 이름으로 돌려놓는다: 시작할 때 되살리기·공간 지우기처럼 바깥에 이름이 없는 곳에서도 불려,
        // 그대로 두면 그 뒤의 다른 멈춤이 작업 공간 바꾸기로 적힌다
        let _stage = crate::stall::stage("작업 공간 바꾸기: 열린 것 닫기");
        if self.edit_mode != EditMode::None {
            self.cancel_edit();
        }
        // 닫은 탭은 그 작업 공간의 것이라 다른 화면에 다시 열지 않는다
        self.closed_tabs.clear();
        self.close_view_menu();
        self.close_settings();
        self.fav_blur();
        self.close_peek();
        self.drag = Drag::None;
        self.start_keys = false;
        crate::stall::step("작업 공간 바꾸기: 칸·탭 바꾸기");
        let kept = kept.filter(|k| k.len() == self.panes.len() && k.iter().all(|p| !p.tabs.is_empty()));
        let restored = kept.is_some();
        let left = std::mem::take(&mut self.panes);
        let look = self.look.clone();
        self.panes = kept.unwrap_or_else(|| restore_panes(&s.panes, &left, &look, || self.next_tab_id()));
        // 다른 공간의 화면: 고른 탭은 풀린다 (#159)
        self.tab_pick = tabs::TabPick::default();
        self.layout = Layout::ALL[(s.layout as usize).min(4)];
        self.split = (s.split.0.clamp(0.15, 0.85), s.split.1.clamp(0.15, 0.85));
        self.active = s.active.min(self.layout.count() - 1);
        self.stale = [false; 4];
        crate::stall::step("작업 공간 바꾸기: 사이드 패널");
        // 사이드 패널: 검색 패널이면 검색어와 범위까지
        self.side_w = s.side_w.clamp(session::SIDE_W_RANGE.0, session::SIDE_W_RANGE.1);
        match Panel::from_key(&s.side) {
            Some(Panel::Search) => self.restore_search(&s.query, s.scope_here),
            other => {
                match other {
                    Some(p) => self.show_side(p, true),
                    None => self.close_side(),
                }
                self.set_search_text(&s.query);
                self.pal_here = s.scope_here;
            }
        }
        crate::stall::step("작업 공간 바꾸기: 미리 보기");
        // 미리 보기: 켜고 끄기, 고정한 파일
        if s.preview != self.preview.is_some() {
            self.toggle_preview();
        }
        self.preview_restore_pin(s.pin.as_deref(), s.pin_id);
        crate::stall::step("작업 공간 바꾸기: 목록 읽기 시작");
        for p in 0..self.layout.count() {
            self.load(p, restored);
        }
        crate::stall::step("작업 공간 바꾸기: 폴더 감시");
        self.sync_watches();
        crate::stall::step("작업 공간 바꾸기: 입력 상자");
        let filter = self.panes[self.active].tab().filter.clone();
        self.set_filter_edit_text(&filter);
        self.clamp_all();
        self.layout_edits();
        crate::stall::step("작업 공간 바꾸기: 창 제목");
        self.update_title();
        self.tree_follow();
        self.refresh_hover();
        crate::stall::step("작업 공간 바꾸기: 키보드 자리");
        self.focus();
        self.invalidate();
        left
    }
}

/// '이 작업 공간을 지울까요?' 확인. 지우면 어디로 바뀌는지도 알린다 (지금 공간을 지울 때)
pub(super) fn confirm_delete_workspace(hwnd: HWND, index: usize) -> bool {
    let Some((name, next)) = with_app(|a| {
        let list = &a.workspaces.list;
        let name = list.get(index)?.name.clone();
        let next = (a.workspaces.current == Some(index) && list.len() > 1).then(|| list[if index + 1 < list.len() { index + 1 } else { index - 1 }].name.clone());
        Some((name, next))
    })
    .flatten() else {
        return false;
    };
    let after = next.map_or(String::new(), |n| format!("\n지우면 ‘{n}’ 작업 공간으로 바뀌어요."));
    let text = format!("‘{name}’ 작업 공간을 지울까요?\n이 공간에 고정한 것도 함께 지워져요.{after}");
    ask_yes(hwnd, &text)
}

/// 작업 공간 메뉴의 명령 번호. 두 표시 방식의 메뉴(레일 아이콘 메뉴 ws_rail.rs, 드롭박스 메뉴 ws_drop.rs)가
/// 같은 번호로 줄을 만들고, 고른 것은 run_space_cmd 한곳에서 실행한다
pub(super) mod space_cmd {
    pub const SWITCH: u32 = 1;
    pub const RENAME: u32 = 2;
    pub const DELETE: u32 = 3;
    pub const ICON: u32 = 4;
    pub const ICON_RESET: u32 = 5;
    pub const NEW: u32 = 6;
    pub const MOVE_UP: u32 = 7;
    pub const MOVE_DOWN: u32 = 8;
    pub const SETTINGS: u32 = 9;
    pub const COLOR_NONE: u32 = 10;
    /// 이 번호 + workspaces::COLORS의 차례
    pub const COLOR: u32 = 11;
    /// 이 번호 + ws_icon::BUILTIN의 차례
    pub const ICON_BUILTIN: u32 = 100;
    /// 이 번호 + 공간 번호: 그 공간으로 바꾼다
    pub const PICK: u32 = 1000;
}

/// 공간 index의 '색'과 '아이콘' 하위 메뉴 두 줄 (지금 것에 체크). 그 공간이 없으면 None
pub(super) fn space_look_entries(index: usize) -> Option<Vec<crate::popup::Entry>> {
    use crate::popup::Entry;
    use sakadu::ui::menu::{MenuIcon, MenuLine};
    use space_cmd::*;
    let (color, icon, own_image, dark) = with_app(|a| a.workspaces.list.get(index).map(|w| (w.color.clone(), w.icon.clone(), a.ws_icons.contains_key(&w.icon), a.theme.dark))).flatten()?;
    // 색 줄마다 그 색 동그라미
    let mut colors: Vec<Entry> = workspaces::COLORS
        .iter()
        .enumerate()
        .map(|(k, key)| {
            let label = crate::theme::ACCENTS.iter().find(|a| a.0 == *key).map_or(*key, |a| a.1);
            let mut line = MenuLine::new(label).checked(color == *key);
            if let Some(c) = crate::theme::accent_color(key, dark) {
                line = line.icon(MenuIcon::Swatch(c));
            }
            Entry::Item(COLOR + k as u32, line)
        })
        .collect();
    colors.push(Entry::Sep);
    colors.push(Entry::check(COLOR_NONE, "설정의 강조 색 따르기", color.is_empty()));
    // 아이콘: 가방(기본), 고를 수 있는 아이콘들(기간·업무·일상 묶음), 직접 만든 그림. 지금 것에 체크.
    // 그림 규격은 고르기 전에 보이게 그 아래에 누를 수 없는 줄로 적는다. 고르는 아이콘은 세로로 길어지지 않게 네 열로 놓는다
    let chosen = ws_icon::builtin(&icon).is_some();
    let mut icons = vec![Entry::Item(ICON_RESET, MenuLine::new("가방 (기본)").icon(MenuIcon::Glyph(ws_icon::DEFAULT_GLYPH)).checked(!chosen && !own_image)), Entry::Sep];
    for (k, (id, name, glyph)) in ws_icon::BUILTIN.iter().enumerate() {
        if ws_icon::GROUP_STARTS.contains(&k) {
            icons.push(Entry::Sep);
        }
        icons.push(Entry::Item(ICON_BUILTIN + k as u32, MenuLine::new(*name).icon(MenuIcon::Glyph(*glyph)).checked(icon == *id).cols(4)));
    }
    let mut spec = MenuLine::new(ws_icon::CUSTOM_SPEC);
    spec.disabled = true;
    icons.extend([Entry::Sep, Entry::check(ICON, "내 그림 고르기…", own_image), Entry::Item(0, spec)]);
    Some(vec![Entry::sub("색(&C)", colors), Entry::sub("아이콘(&I)", icons)])
}

/// 작업 공간 메뉴에서 i번째 공간을 고르는 글자: 앞의 아홉 공간은 1~9
pub(super) fn space_key(i: usize) -> Option<char> {
    char::from_digit(i as u32 + 1, 10).filter(|_| i < 9)
}

/// 작업 공간 메뉴에서 고른 명령을 실행한다. index는 메뉴를 연 공간 (PICK은 번호에 든 공간으로 바꾼다).
/// 메뉴가 닫힌 뒤 App을 빌리지 않은 채로 부른다 (확인 상자와 파일 고르기 창을 띄운다)
pub(super) fn run_space_cmd(hwnd: HWND, index: usize, cmd: u32) {
    use space_cmd::*;
    match cmd {
        SWITCH => {
            with_app(|a| a.switch_workspace(index));
        }
        c if c >= PICK => {
            with_app(|a| a.switch_workspace((c - PICK) as usize));
        }
        NEW => {
            with_app(|a| a.new_workspace());
        }
        RENAME => {
            with_app(|a| a.begin_workspace_rename());
        }
        MOVE_UP if index > 0 => {
            with_app(|a| a.move_workspace(index, index - 1));
        }
        MOVE_DOWN => {
            with_app(|a| a.move_workspace(index, index + 1));
        }
        SETTINGS => {
            with_app(|a| a.toggle_settings(settings_ui::Page::General));
        }
        ICON => {
            // 열기 창을 닫으면(취소) 그대로 둔다. 쓸 수 없는 파일이면 까닭을 알린다
            let Some(path) = shell::pick_png(hwnd) else { return };
            if let Some(Err(e)) = with_app(|a| a.set_workspace_icon(index, Path::new(&path))) {
                unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(e.message()), w!("Sakadu"), MB_OK | MB_ICONWARNING) };
            }
        }
        ICON_RESET => {
            with_app(|a| a.reset_workspace_icon(index));
        }
        c if c >= ICON_BUILTIN && ((c - ICON_BUILTIN) as usize) < ws_icon::BUILTIN.len() => {
            with_app(|a| a.set_workspace_builtin_icon(index, ws_icon::BUILTIN[(c - ICON_BUILTIN) as usize].0));
        }
        DELETE => {
            if confirm_delete_workspace(hwnd, index) {
                with_app(|a| a.delete_workspace_at(index));
            }
        }
        COLOR_NONE => {
            with_app(|a| a.set_workspace_color(index, ""));
        }
        c if c >= COLOR && ((c - COLOR) as usize) < workspaces::COLORS.len() => {
            with_app(|a| a.set_workspace_color(index, workspaces::COLORS[(c - COLOR) as usize]));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 떠난 작업 공간의 뒤 탭은 목록을 놓고, 고른 것·스크롤을 적어 두어 다시 읽을 때 되살린다
    #[test]
    fn a_background_tab_lets_go_of_its_listing_but_keeps_the_selection() {
        let mut tab = Tab::new(1, Location::Dir(r"C:\자료".into()));
        let entries = (0..1000).map(|i| crate::listing::Entry::from_str(&format!("파일{i:04}.txt"), crate::listing::Kind::File)).collect();
        tab.set_entries(entries, Sort::default(), false);
        tab.state = LoadState::Ready;
        tab.cursor = 5;
        tab.entries[tab.view[5] as usize].selected = true;
        tab.scroll = 120.0;
        release_listing(&mut tab);
        assert!(tab.entries.is_empty() && tab.entries.capacity() == 0 && tab.view.is_empty());
        assert!(matches!(tab.state, LoadState::Loading));
        let r = tab.restore.as_ref().expect("selection kept for the reload");
        assert_eq!(r.selected, ["파일0005.txt".to_lowercase()]);
        assert_eq!(r.scroll, 120.0);
        // 목록이 없는 탭은 그대로
        let mut empty = Tab::new(2, Location::Start);
        release_listing(&mut empty);
        assert!(empty.restore.is_none());
    }

    /// 공간 [A, B, C]에서 C에 있다가 A(0)를 지우면 B가 0번이 된다. 0번에 남아 있던 A의 칸이 B로 열리면
    /// B의 저장된 탭을 덮어쓰므로, A의 것은 버리고 뒤 번호는 당겨야 한다
    #[test]
    fn deleting_a_space_drops_its_panes_and_shifts_the_later_ones() {
        let by_space: HashMap<usize, &str> = [(0, "A"), (1, "B"), (3, "D")].into();
        let after = renumber_after_removal(by_space, 0);
        assert_eq!(after, [(0, "B"), (2, "D")].into());
        let by_space: HashMap<usize, &str> = [(0, "A"), (2, "C")].into();
        assert_eq!(renumber_after_removal(by_space, 1), [(0, "A"), (1, "C")].into());
    }

    /// 8×8 PNG, 한 색 RGBA(0, 102, 255, 128): 시험용으로 만든 반투명 그림
    const PNG_8X8: [u8; 74] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x08, 0x08, 0x06, 0x00, 0x00, 0x00, 0xC4,
        0x0F, 0xBE, 0x8B, 0x00, 0x00, 0x00, 0x11, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x60, 0x48, 0xFB, 0xDF, 0x80, 0x17, 0x8F, 0x0C, 0x05, 0x00, 0x46, 0x8A, 0x79, 0x41, 0x9C, 0x86,
        0x14, 0x96, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    /// 진짜 풀기(WIC)로: 고른 PNG는 풀린 뒤에 사본이 되고, 원본을 지워도 사본에서 다시 풀린다 (투명도는 그대로).
    /// 머리만 PNG인 깨진 파일은 넣지 않고, 사본이 깨졌으면 기본 그림으로 돌아가게 None이다
    #[test]
    fn a_real_png_is_decoded_before_it_is_stored_and_loads_from_the_copy() {
        let _com = shell::ComInit::sta();
        let root = std::env::temp_dir().join(format!("sakadu-wsicon-wic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (dir, src) = (root.join("icons"), root.join("고른 그림.png"));
        std::fs::write(&src, PNG_8X8).unwrap();
        let (id, (w, h, px)) = ws_icon::store(&dir, &src, |p| decode_icon(p, 24)).unwrap();
        assert_eq!((w, h, px.len()), (8, 8, 8 * 8 * 4), "a small image is not scaled up");
        // 미리 곱한 BGRA: 파랑 255 × 128/255, 빨강 0, 알파 128
        assert!((127..=129).contains(&px[0]) && px[2] == 0 && px[3] == 128, "{:?}", &px[..4]);
        std::fs::remove_file(&src).unwrap();
        assert_eq!(ws_icon::load(&dir, &id, |p| decode_icon(p, 24)).map(|(w, h, _)| (w, h)), Some((8, 8)));
        assert_eq!(ws_icon::load(&dir, &id, |p| decode_icon(p, 4)).map(|(w, h, p)| (w, h, p.len())), Some((4, 4, 64)), "a high zoom or a low one decodes to the pixels it needs");
        // 깨진 파일: PNG 머리(서명과 IHDR)는 맞지만 그림 자료(IDAT)가 엉망이거나, 없는 색 형식이다
        let mut bad = PNG_8X8;
        bad[41..58].fill(0xFF);
        let mut odd = PNG_8X8;
        odd[25] = 9;
        let broken = root.join("broken.png");
        for bytes in [bad, odd] {
            std::fs::write(&broken, bytes).unwrap();
            let stored = ws_icon::store(&dir, &broken, |p| decode_icon(p, 24)).map(|(id, (w, h, _))| (id, w, h));
            assert!(matches!(stored, Err(IconError::Decode)), "{stored:?}");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left behind by the broken file");
        // 사본이 깨졌으면 풀리지 않는다 (레일은 기본 그림으로 그린다)
        std::fs::write(ws_icon::path_in(&dir, &id).unwrap(), bad).unwrap();
        assert!(ws_icon::load(&dir, &id, |p| decode_icon(p, 24)).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// 작업 공간 i를 지운 뒤 번호별로 둔 것을 새 번호로 옮긴다: i는 버리고 뒤 번호는 하나씩 당긴다
fn renumber_after_removal<T>(by_space: HashMap<usize, T>, i: usize) -> HashMap<usize, T> {
    by_space.into_iter().filter(|(k, _)| *k != i).map(|(k, v)| (if k > i { k - 1 } else { k }, v)).collect()
}

/// 탭의 목록을 놓는다. 고른 것·커서·스크롤은 적어 두어 다시 읽을 때 되살린다 (load_at이 keep으로 읽는다)
fn release_listing(tab: &mut Tab) {
    if tab.entries.is_empty() {
        return;
    }
    if tab.restore.is_none() {
        tab.restore = Some(tab.snapshot());
    }
    // 메모리까지 놓는다 (clear는 자리를 쥐고 있다)
    tab.entries = Vec::new();
    tab.rev += 1;
    tab.view = Vec::new();
    tab.sections = Vec::new();
    tab.state = LoadState::Loading;
}
