//! 링크 만들기: 폴더 우클릭 메뉴와 설정 › 링크의 그림판(link_board)이 함께 쓴다. 묻지 않고 바로 만들고 이름 상자를 연다.
//! 폴더를 만들고 적는 일은 zones::make_space

use super::settings_ui::Page;
use super::*;
use sakadu::spaces::NEW_NAME;

impl App {
    /// 링크를 만드는 그림판을 연다
    pub(super) fn new_link(&mut self) {
        self.open_settings(Page::Spaces);
    }

    /// 만들지 못했다: 설정이 열려 있으면 거기에, 아니면 칸에 까닭을 알린다
    pub(super) fn make_failed(&mut self, pane: usize, why: impl Into<String>) {
        if self.settings.is_some() {
            self.refresh_settings();
            self.settings_note(why);
        } else {
            self.flash(pane, why);
        }
    }
}

/// 폴더 우클릭 메뉴에서 바로 잇기. marked면 표시해 둔 폴더들과 이 메뉴의 대상, 아니면 고른 폴더들만 (App 빌림 밖에서)
pub(super) fn link_now(hwnd: HWND, pane: usize, paths: &[String], marked: bool) {
    let members = with_app(|a| {
        let targets = a.space_targets(pane, paths);
        if marked { a.space_marks.with(&targets) } else { targets }
    });
    if let Some(members) = members {
        zones::make_space(hwnd, pane, members, NEW_NAME, true);
    }
}

/// 폴더 더하기: 고른 폴더를 그림판에 골라 둔 채로 놓는다
pub(super) fn add_folder(hwnd: HWND) {
    let start = with_app(|a| {
        let last = a.space_marks.list().last().and_then(|m| util::parent(m));
        last.or_else(|| a.panes[a.active].tab().loc.dir().map(String::from))
    })
    .flatten();
    let Some(dir) = shell::pick_folder(hwnd, "연결할 폴더 고르기", start.as_deref()) else { return };
    with_app(|a| match a.space_marks.mark(&dir, &a.spaces) {
        Ok(_) => {
            a.refresh_settings(); // 판에 없던 폴더면 그 그림이 바로 놓이게
            a.clear_settings_note();
        }
        Err(problem) => a.settings_note(problem.text()),
    });
}

/// 그림판에서 만들기: 끌어 놓은 두 폴더나 골라 둔 폴더들
pub(super) fn make(hwnd: HWND, members: Vec<String>) {
    if let Some(pane) = with_app(|a| a.active) {
        zones::make_space(hwnd, pane, members, NEW_NAME, true);
    }
}
