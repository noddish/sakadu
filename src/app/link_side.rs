//! 사이드바의 Link 구역 (#168): '모든 공간' 묶음 맨 아래에 머리글(접기, +)과 Link마다 한 줄. Link가 하나도 없으면 구역이 없다.
//! 줄을 누르면 Link 폴더를 열고, 파일을 놓으면 Link 폴더에 넣는다. 줄 배치와 그리기는 sidebar.rs

use super::sidebar::Side;
use super::*;

/// 세션의 접어 둔 구역 이름 (fold=)
pub(super) const FOLD_KEY: &str = "links";
/// 머리글 오른쪽 끝의 + 단추
const ADD_W: f32 = 28.0;

/// 머리글 줄 r에서 +의 자리
pub(super) fn add_rect(r: R) -> R {
    R::new(r.r - ADD_W, r.t, r.r, r.b)
}

/// 사이드바에 보일 Link 줄들: 머리글과, 펼쳐 두었으면 Link마다 한 줄. Link가 없으면 아무것도 없다
pub(super) fn rows(links: usize, folded: bool) -> Vec<Side> {
    if links == 0 {
        return Vec::new();
    }
    let shown = if folded { 0 } else { links };
    std::iter::once(Side::LinkHead).chain((0..shown).map(Side::Link)).collect()
}

/// Link 줄·머리글의 오른쪽 버튼 메뉴
pub(super) fn show_menu(hwnd: HWND, side: Side, pt: POINT) {
    match side {
        Side::Link(i) => {
            // 메뉴가 떠 있는 동안 Link가 바뀌어 번호가 밀릴 수 있다: Link 폴더로 잡아 둔다
            let Some(folder) = with_app(|a| a.spaces.get(i).map(|s| s.folder.clone())).flatten() else { return };
            let cmd = fav_ui::popup_menu(hwnd, pt, &[(1, "열기(&O)"), (2, "새 탭에서 열기(&B)"), (0, ""), (3, "이름 바꾸기(&M)"), (4, "Link 설정(&S)")]);
            with_app(|a| match cmd {
                1 | 2 => {
                    a.fav_blur();
                    a.open_loc(a.active, Location::Dir(folder), cmd == 2, true);
                    a.close_peek();
                }
                3 => {
                    if let Some(i) = a.spaces.of_folder(&folder) {
                        a.begin_link_rename(i);
                    }
                }
                4 => a.open_settings(settings_ui::Page::Spaces),
                _ => {}
            });
        }
        Side::LinkHead => {
            let Some(folded) = with_app(|a| a.links_folded) else { return };
            let cmd = fav_ui::popup_menu(hwnd, pt, &[(1, "새 Link 만들기…(&N)"), (0, ""), (2, if folded { "펼치기(&E)" } else { "접기(&E)" }), (3, "Link 설정(&S)")]);
            with_app(|a| match cmd {
                1 => a.new_link(),
                2 => a.fold_links(!folded),
                3 => a.open_settings(settings_ui::Page::Spaces),
                _ => {}
            });
        }
        _ => {}
    }
}

impl App {
    /// 사이드바의 Link 줄들
    pub(super) fn link_rows(&self) -> Vec<Side> {
        rows(self.spaces.list().len(), self.links_folded)
    }

    /// Link 구역을 접거나 펼친다
    pub(super) fn fold_links(&mut self, folded: bool) {
        if self.links_folded == folded {
            return;
        }
        if matches!(self.edit_mode, EditMode::LinkRename(_)) {
            self.commit_rename();
        }
        // 접는 줄에 키보드가 있었으면 머리글로
        if folded && matches!(self.top_sel, Some(fav_ui::TopSel::Link(_))) {
            self.top_sel = Some(fav_ui::TopSel::LinkHead);
        }
        self.links_folded = folded;
        self.save_session();
        self.side_rows_moved();
    }

    /// Link 줄의 이름을 그 자리에서 고친다
    pub(super) fn begin_link_rename(&mut self, i: usize) {
        let Some(name) = self.spaces.get(i).map(|s| s.name.clone()) else { return };
        self.prepare_row_rename();
        self.set_top(fav_ui::TopSel::Link(i));
        self.edit_label(EditMode::LinkRename(i), &name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Link가 없으면 구역도 없고, 접으면 머리글만 남는다
    #[test]
    fn rows_follow_the_links_and_the_fold() {
        assert!(rows(0, false).is_empty() && rows(0, true).is_empty());
        assert_eq!(rows(2, false), [Side::LinkHead, Side::Link(0), Side::Link(1)]);
        assert_eq!(rows(2, true), [Side::LinkHead]);
    }
}
