//! 새 Link 만들기 판 (#168): 설정 › Link의 '새 Link 만들기' 카드. 이름 칸, 묶을 폴더(표시해 둔 폴더와 같은 목록), 폴더 더하기, 만들기.
//! 사이드바 Link 머리글의 +와 폴더 우클릭 메뉴가 이 판을 연다. 만드는 일은 zones::make_space

use super::settings_ui::{Ctl, Page};
use super::*;

/// 이름 칸에 처음 들어 있는 이름. 그대로 두고 만들면 같은 이름의 폴더가 있을 때 뒤에 번호를 붙인다
pub(super) const NEW_NAME: &str = "새 Link";

/// 적은 이름을 받아 둘 이름과, 쓸 수 없는 이름이면 그 까닭. 빈 이름이면 처음 이름으로.
/// 쓸 수 없는 이름도 적은 그대로 둔다: 앞의 이름으로 몰래 바꾸면 바로 '만들기'를 눌렀을 때 딴 이름으로 만들어진다 (만들 때 다시 막는다)
fn draft_name(typed: &str) -> (String, Option<sakadu::spaces::Problem>) {
    match sakadu::spaces::clean_name(typed) {
        _ if typed.trim().is_empty() => (NEW_NAME.to_string(), None),
        Ok(name) => (name, None),
        Err(problem) => (typed.trim().to_string(), Some(problem)),
    }
}

/// 이 메뉴의 대상이 아닌데 전에 표시해 둔 폴더의 수
fn others(marks: &[String], targets: &[String]) -> usize {
    marks.iter().filter(|m| !targets.iter().any(|t| sakadu::spaces::same_dir(t, m))).count()
}

impl App {
    /// 새 Link 만들기 판을 열고 이름 칸에 커서를 둔다
    pub(super) fn new_link(&mut self) {
        self.open_settings(Page::Spaces);
        self.begin_link_name();
    }

    /// 폴더 우클릭 메뉴의 '새 Link 만들기…': 대상 폴더를 묶을 폴더로 넣고 만들기 판을 연다.
    /// picked: 고른 폴더로 만드는 줄이었다. 전에 표시해 둔 폴더가 있으면 함께 묶이니 알린다
    pub(super) fn new_link_with(&mut self, pane: usize, targets: &[String], picked: bool) {
        let more = others(self.space_marks.list(), targets);
        if let Err(problem) = sakadu::ui::link_menu::mark_all(&mut self.space_marks, targets, &self.spaces) {
            return self.flash(pane, problem.text());
        }
        self.new_link();
        if picked && more > 0 {
            self.settings_note(format!("전에 표시해 둔 폴더 {more}개도 아래에 있어요 · 함께 연결하지 않으려면 빼세요"));
        }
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

/// 폴더 더하기…: 고른 폴더를 묶을 폴더로 넣는다
pub(super) fn add_folder(hwnd: HWND) {
    let start = with_app(|a| {
        let last = a.space_marks.list().last().and_then(|m| util::parent(m));
        last.or_else(|| a.panes[a.active].tab().loc.dir().map(String::from))
    })
    .flatten();
    let Some(dir) = shell::pick_folder(hwnd, "새 Link에 연결할 폴더 고르기", start.as_deref()) else { return };
    with_app(|a| match a.space_marks.mark(&dir, &a.spaces) {
        Ok(true) => a.clear_settings_note(),
        Ok(false) => a.settings_note(format!("이미 넣은 폴더예요: {dir}")),
        Err(problem) => a.settings_note(problem.text()),
    });
}

/// 만들기: 이름 칸의 이름과 넣은 폴더로 만든다
pub(super) fn make(hwnd: HWND) {
    if let Some((pane, members, name)) = with_app(|a| (a.active, a.space_marks.list().to_vec(), a.link_name.clone())) {
        zones::make_space(hwnd, pane, members, &name);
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

    #[test]
    fn folders_marked_before_are_counted_apart() {
        let dirs = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(others(&dirs(&["D:\\a", "D:\\b"]), &dirs(&["d:\\A\\"])), 1);
        assert_eq!(others(&dirs(&["D:\\a"]), &dirs(&["D:\\a", "D:\\b"])), 0);
    }
}
