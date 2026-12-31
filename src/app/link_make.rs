//! 새 Link 만들기 판 (#168): 설정 › Link의 '새 Link 만들기' 카드. 이름 칸, 묶을 폴더(표시해 둔 폴더와 같은 목록), 폴더 더하기, 만들기.
//! 사이드바 Link 머리글의 +가 이 판을 연다. 폴더 우클릭 메뉴는 판을 거치지 않고 바로 만든다 (link_now). 만드는 일은 zones::make_space

use super::settings_ui::{Ctl, Page};
use super::*;

pub(super) use sakadu::spaces::NEW_NAME;

/// 적은 이름을 받아 둘 이름과, 쓸 수 없는 이름이면 그 까닭. 빈 이름이면 처음 이름으로.
/// 쓸 수 없는 이름도 적은 그대로 둔다: 앞의 이름으로 몰래 바꾸면 바로 '만들기'를 눌렀을 때 딴 이름으로 만들어진다 (만들 때 다시 막는다)
fn draft_name(typed: &str) -> (String, Option<sakadu::spaces::Problem>) {
    match sakadu::spaces::clean_name(typed) {
        _ if typed.trim().is_empty() => (NEW_NAME.to_string(), None),
        Ok(name) => (name, None),
        Err(problem) => (typed.trim().to_string(), Some(problem)),
    }
}

impl App {
    /// 새 Link 만들기 판을 열고 이름 칸에 커서를 둔다
    pub(super) fn new_link(&mut self) {
        self.open_settings(Page::Spaces);
        self.begin_link_name();
    }

    /// 이름 칸에 입력 상자를 연다
    pub(super) fn begin_link_name(&mut self) {
        self.focus_setting(Ctl::LinkName);
        let name = self.link_name.clone();
        self.edit_label(EditMode::LinkName, &name);
    }

    /// 이름 칸의 글자를 받아 둔다. 쓸 수 없는 이름이면 까닭을 알린다
    pub(super) fn commit_link_name(&mut self) {
        let text = edit_text(self.rename_edit);
        self.close_edit();
        let (name, problem) = draft_name(&text);
        self.link_name = name;
        if let Some(problem) = problem {
            self.settings_note(problem.text());
        }
    }

    /// 만들지 못했다: 만들기 판이 열려 있으면 판에, 아니면 칸에 까닭을 알린다
    pub(super) fn make_failed(&mut self, pane: usize, why: impl Into<String>) {
        if self.settings.is_some() {
            self.refresh_settings();
            self.settings_note(why);
        } else {
            self.flash(pane, why);
        }
    }
}

/// 폴더 우클릭 메뉴에서 바로 잇기: 만들기 판을 거치지 않고 그 자리에서 만들고 이름 상자를 연다.
/// marked면 표시해 둔 폴더들과 이 메뉴의 대상, 아니면 고른 폴더들만 (App 빌림 밖에서)
pub(super) fn link_now(hwnd: HWND, pane: usize, paths: &[String], marked: bool) {
    let members = with_app(|a| {
        let targets = a.space_targets(pane, paths);
        if marked { a.space_marks.with(&targets) } else { targets }
    });
    if let Some(members) = members {
        zones::make_space(hwnd, pane, members, NEW_NAME, true);
    }
}

/// 폴더 더하기…: 고른 폴더를 묶을 폴더로 넣는다
pub(super) fn add_folder(hwnd: HWND) {
    let start = with_app(|a| {
        let last = a.space_marks.list().last().and_then(|m| util::parent(m));
        last.or_else(|| a.panes[a.active].tab().loc.dir().map(String::from))
    })
    .flatten();
    let Some(dir) = shell::pick_folder(hwnd, "연결할 폴더 고르기", start.as_deref()) else { return };
    with_app(|a| match a.space_marks.mark(&dir, &a.spaces) {
        Ok(true) => a.clear_settings_note(),
        Ok(false) => a.settings_note(format!("이미 넣은 폴더예요: {dir}")),
        Err(problem) => a.settings_note(problem.text()),
    });
}

/// 만들기: 이름 칸의 이름과 넣은 폴더로 만든다
pub(super) fn make(hwnd: HWND) {
    if let Some((pane, members, name)) = with_app(|a| (a.active, a.space_marks.list().to_vec(), a.link_name.clone())) {
        zones::make_space(hwnd, pane, members, &name, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_name_is_kept_and_an_empty_one_goes_back_to_the_first() {
        assert_eq!(draft_name("  "), (NEW_NAME.to_string(), None));
        assert_eq!(draft_name(" 봄   행사 "), ("봄 행사".to_string(), None));
        let (name, problem) = draft_name(" 봄/여름 ");
        assert_eq!(name, "봄/여름", "never swapped for another name behind the user's back");
        assert!(problem.is_some(), "a name that cannot be a folder name");
    }

}
