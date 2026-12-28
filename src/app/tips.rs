//! 시작 화면의 기능 카드 ('이런 것도 돼요'): 누르면 그 기능을 바로 해 주고, 다음에 여는 법을 한 줄로 알린다.
//! 무엇을 권할지, 카드의 자리와 그림은 맥과 함께 쓰는 sakadu::ui::tips. 여기는 해 주는 일(run_tip)과 써 본 기록이다.
//! 써 본 것은 카드로 했든 평소에 썼든 빠진다: 그 기능이 실제로 일어나는 곳에서 tip_tried를 부른다.
//! 훑어보기와 맨 위에 고정은 파일이 있어야 해서, 볼 파일이 든 폴더를 뒤에서 찾아 열고(Found) 목록이 오면 이어서 한다

use super::*;
use crate::keys::Action;
use sakadu::ui::tips::{self as shared, Using};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Pictures, FOLDERID_Screenshots};
use windows::core::GUID;

/// 카드를 해 볼 폴더를 찾은 결과. at: (폴더, 고를 파일 이름)
pub(super) struct Found {
    tab: u64,
    tip: Tip,
    at: Option<(String, String)>,
}

/// 카드로 연 폴더에서 이어서 할 일: 이 탭에 이 폴더의 목록이 오면 한다
pub(super) struct Next {
    tab: u64,
    dir: String,
    tip: Tip,
}

/// 탭에 목록이 왔다: 이어서 할 일이 그 탭의 것이면 꺼내고, 연 폴더가 그대로 보일 때만 돌려준다.
/// 읽는 사이 다른 폴더나 탭으로 갔거나 열지 못했으면 버린다 (남겨 두면 나중에 엉뚱한 폴더의 파일을 고정한다)
fn due(next: &mut Option<Next>, tab: u64, dir: Option<&str>, shown: bool) -> Option<Tip> {
    let n = next.take_if(|n| n.tab == tab)?;
    (shown && dir == Some(n.dir.as_str())).then_some(n.tip)
}

/// 열기만 해도 내려받기 시작하는 파일 (클라우드에만 있는 것): OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS
const CLOUD_ONLY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;

/// 해 볼 만한 파일: 숨기지 않은, 이 PC에 있는, 빈 것이 아닌 파일
fn usable(e: &Entry) -> bool {
    e.kind == Kind::File && !e.is_hidden() && e.attrs & CLOUD_ONLY == 0 && e.size > 0
}

/// 훑어보기로 보일 파일 하나: 가장 최근의 사진, 없으면 (images가 아니면) 가장 최근의 PDF·글
fn pick_look(entries: &[Entry], images: bool) -> Option<&Entry> {
    entries
        .iter()
        .filter(|e| usable(e))
        .filter(|e| {
            let ext = e.ext_lower();
            if images { preview::IMAGE_EXTS.contains(&ext.as_str()) } else { ext == "pdf" || preview::TEXT_EXTS.contains(&ext.as_str()) }
        })
        .max_by_key(|e| e.modified)
}

/// 맨 위에 올려 볼 줄: 맨 아래의 해 볼 만한 파일 (자리가 옮겨지는 것이 보이게)
fn pick_top<'a>(rows: impl DoubleEndedIterator<Item = (usize, &'a Entry)>) -> Option<usize> {
    rows.rev().find(|(_, e)| usable(e) && e.zone == 0 && !e.top).map(|(vi, _)| vi)
}

/// 기능을 해 볼 폴더와 파일을 찾는다 (뒤 스레드에서. 느린 네트워크 폴더는 건너뛴다)
fn find_place(tip: Tip) -> Option<(String, String)> {
    let dirs = |ids: &[&GUID]| -> Vec<(String, Vec<Entry>)> {
        ids.iter()
            .filter_map(|id| shell::known_folder(id))
            .filter(|d| is_local_path(d))
            .filter_map(|d| list_dir(&d).ok().map(|list| (d, list)))
            .collect()
    };
    let name = |dir: &str, e: &Entry| (dir.to_string(), e.name_string());
    match tip {
        Tip::Look => {
            let dirs = dirs(&[&FOLDERID_Pictures, &FOLDERID_Screenshots, &FOLDERID_Downloads, &FOLDERID_Desktop, &FOLDERID_Documents]);
            [true, false].into_iter().find_map(|images| dirs.iter().find_map(|(d, list)| pick_look(list, images).map(|e| name(d, e))))
        }
        _ => dirs(&[&FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Desktop]).iter().find_map(|(d, list)| list.iter().find(|e| usable(e)).map(|e| name(d, e))),
    }
}

impl App {
    /// 시작 화면에 권할 기능 (껐으면 없다)
    pub(super) fn tips_left(&self) -> Vec<Tip> {
        if self.look.tips { shared::left(&self.look.tried).collect() } else { Vec::new() }
    }

    /// 켤 때: 이미 쓰고 있는 기능은 권하지 않는다
    pub(super) fn tips_infer(&mut self) {
        let using = Using {
            split: self.layout != Layout::One || self.workspaces.list.iter().any(|w| w.state.layout != 0),
            spaces: self.workspaces.list.len() > 1,
            tops: !self.tops.is_empty(),
            links: !self.spaces.is_empty(),
        };
        shared::infer(&mut self.look.tried, using);
    }

    /// 그 기능을 써 봤다: 카드에서 빠지고 다음 것이 들어온다
    pub(super) fn tip_tried(&mut self, tip: Tip) {
        if shared::mark(&mut self.look.tried, tip) {
            self.start_changed();
            self.save_session();
        }
    }

    /// 단축키 이름. 정해 둔 키가 없으면 None
    fn key_of(&self, a: Action) -> Option<String> {
        self.keys.get(a).map(|c| c.label())
    }

    /// 알릴 말 뒤에 다음에 쓸 단축키를 붙인다
    fn tip_note(&mut self, p: usize, done: &str, key: Option<String>) {
        let msg = match key {
            Some(k) => format!("{done} · 다음에는 {k}"),
            None => done.to_string(),
        };
        a11y::say(&msg);
        self.flash(p, msg);
    }

    /// 카드를 눌렀다: 그 기능을 바로 해 준다
    pub(super) fn run_tip(&mut self, p: usize, tip: Tip) {
        self.start_keys = false;
        self.activate_pane(p);
        match tip {
            Tip::Split => {
                self.set_layout(Layout::TwoV);
                // 시작 화면이나 내 PC인 칸은 파일이 든 폴더를 연다: 두 폴더가 나란히 있어야 옆으로 끌어 볼 수 있다
                for (q, id) in [&FOLDERID_Downloads, &FOLDERID_Documents].into_iter().enumerate() {
                    if matches!(self.panes[q].tab().loc, Location::Start | Location::Computer)
                        && let Some(dir) = shell::known_folder(id)
                    {
                        self.navigate(q, Location::Dir(dir), None);
                    }
                }
                let key = self.key_of(Action::Layout2);
                self.tip_note(self.active, "화면을 둘로 나눴어요", key);
            }
            Tip::Find => {
                self.open_palette();
                // 카드는 검색 칸 밖이라 누른 버튼을 뗄 때 닫힐 뻔한다: 방금 연 것은 그대로 둔다
                self.pal_close_on_up = false;
                let key = self.key_of(Action::Search);
                self.tip_note(p, "찾을 이름을 쳐 보세요", key);
            }
            Tip::Space => {
                self.new_workspace();
                self.tip_note(p, "지금 화면을 저장했어요 · 이름을 적어 보세요", None);
            }
            Tip::Link => {
                self.new_link();
                // 만들지 않고 닫아도 빠진다: 무엇이고 어디 있는지는 보았고, 안 쓸 사람에게 마지막 한 장이 늘 남지 않게
                self.tip_tried(Tip::Link);
            }
            Tip::Look | Tip::Top => {
                let tab = self.panes[p].tab().id;
                shell::spawn_post(self.hwnd, crate::WM_APP_TIP, true, move || Some(Found { tab, tip, at: find_place(tip) }));
            }
        }
        self.invalidate();
    }

    /// 카드를 누른 뒤 다른 일로 넘어갔는지: 다른 칸, 설정, 이름이나 경로를 적는 중. 그러면 이어서 하지 않는다
    fn tip_moved_on(&self, p: usize) -> bool {
        p != self.active || self.settings.is_some() || self.edit_mode != EditMode::None
    }

    /// 해 볼 파일을 찾았다: 그 폴더를 열고, 목록이 오면 이어서 한다 (tip_listed)
    pub(super) fn on_tip_found(&mut self, f: Found) {
        // 찾는 사이에 다른 곳으로 갔으면 그만둔다
        let Some((p, t)) = self.find_tab(f.tab) else { return };
        if self.tip_moved_on(p) || self.panes[p].active != t || self.panes[p].tab().loc != Location::Start {
            return;
        }
        let Some((dir, name)) = f.at else {
            let msg = match f.tip {
                Tip::Look => "볼 파일이 없어요 · 파일을 고르고 Space를 눌러요",
                _ => "올려 둘 파일이 없어요 · 파일 우클릭 메뉴에 있어요",
            };
            self.tip_note(p, msg, None);
            return;
        };
        self.tip_next = Some(Next { tab: f.tab, dir: dir.clone(), tip: f.tip });
        self.navigate(p, Location::Dir(dir), (f.tip == Tip::Look).then_some(name));
    }

    /// 칸 p의 탭 t에 목록이 왔다 (ok가 아니면 열지 못했다): 기능 카드로 연 폴더면 이어서 해 준다
    pub(super) fn tip_listed(&mut self, p: usize, t: usize, ok: bool) {
        let tab = &self.panes[p].tabs[t];
        let Some(tip) = due(&mut self.tip_next, tab.id, tab.loc.dir(), ok && t == self.panes[p].active) else { return };
        if self.tip_moved_on(p) {
            return;
        }
        match tip {
            Tip::Look => {
                self.open_quick();
                self.quick_from_tip = self.quick_open();
            }
            Tip::Top => {
                let tab = self.panes[p].tab();
                let Some(vi) = pick_top((0..tab.view.len()).filter_map(|vi| Some((vi, tab.entry_at(vi)?)))) else { return };
                self.panes[p].tab_mut().select_only(vi);
                self.toggle_pin_top(p);
                self.ensure_visible(p);
                // 고정하지 못했으면(가득 참 따위) 까닭을 알린 글을 그대로 둔다
                if self.panes[p].tab().cursor_entry().is_some_and(|e| e.top)
                    && let Some(k) = self.key_of(Action::PinTop)
                {
                    self.tip_note(p, &format!("맨 위에 뒀어요 · {k}로 고정하고 풀어요"), None);
                }
            }
            _ => {}
        }
    }

    /// 훑어보기를 닫았다: 카드로 열었던 것이면 다음에 여는 법을 알린다 (떠 있는 동안에는 큰 창에 가려 보이지 않는다)
    pub(super) fn tip_quick_closed(&mut self) {
        if std::mem::take(&mut self.quick_from_tip) {
            self.tip_note(self.active, "파일을 고르고 Space를 누르면 다시 보여요", None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, modified: u64) -> Entry {
        let mut e = Entry::from_str(name, Kind::File);
        (e.size, e.modified) = (1, modified);
        e
    }

    /// 훑어보기로 보일 파일: 가장 최근의 사진. 숨긴 것, 빈 것, 클라우드에만 있는 것(열면 내려받는다)은 고르지 않는다
    #[test]
    fn look_picks_the_latest_local_photo() {
        let mut hidden = file("숨김.jpg", 90);
        hidden.attrs = 0x2;
        let mut cloud = file("구름.jpg", 80);
        cloud.attrs = 0x40_0000;
        let mut empty = file("빈.jpg", 70);
        empty.size = 0;
        let mut dir = Entry::from_str("폴더.jpg", Kind::Dir);
        (dir.size, dir.modified) = (1, 60);
        let list = [file("예전.jpg", 10), hidden, cloud, empty, dir, file("새것.PNG", 20), file("메모.txt", 50)];
        assert_eq!(pick_look(&list, true).unwrap().name_string(), "새것.PNG");
        assert_eq!(pick_look(&list, false).unwrap().name_string(), "메모.txt");
        assert!(pick_look(&[file("설치.exe", 1)], false).is_none());
    }

    /// 맨 위에 둘 파일: 맨 아래 파일이되 숨긴 것, 빈 것, 클라우드에만 있는 것, 이미 올린 것, 다른 구역의 것은 건너뛴다
    #[test]
    fn top_picks_the_last_usable_file() {
        let mut list = vec![file("가.txt", 1), file("나.txt", 1)];
        for (name, change) in [
            ("숨김.txt", (|e| e.attrs = 0x2) as fn(&mut Entry)),
            ("구름.txt", |e| e.attrs = 0x40_0000),
            ("빈.txt", |e| e.size = 0),
            ("폴더", |e| e.kind = Kind::Dir),
            ("올림.txt", |e| e.top = true),
            ("구역.txt", |e| e.zone = 1),
        ] {
            let mut e = file(name, 1);
            change(&mut e);
            list.push(e);
        }
        assert_eq!(pick_top(list.iter().enumerate()), Some(1));
        assert_eq!(pick_top(list[2..].iter().enumerate()), None);
    }

    /// 이어서 할 일은 연 폴더의 목록이 보일 때만 한다. 다른 폴더로 갔거나 가려졌거나 열지 못했으면 버리고, 다른 탭의 목록에는 그대로 둔다
    #[test]
    fn next_runs_only_in_the_folder_it_opened() {
        let next = || Some(Next { tab: 7, dir: r"C:\문서".into(), tip: Tip::Top });
        let mut n = next();
        assert!(due(&mut n, 8, Some(r"C:\문서"), true).is_none() && n.is_some());
        assert!(due(&mut n, 7, Some(r"C:\문서"), true) == Some(Tip::Top) && n.is_none());
        for (dir, shown) in [(Some(r"C:\업무"), true), (None, true), (Some(r"C:\문서"), false)] {
            let mut n = next();
            assert!(due(&mut n, 7, dir, shown).is_none() && n.is_none());
        }
    }
}
