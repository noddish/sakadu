//! 사이드바의 폴더 트리 (#149): '모든 공간'의 내 PC 줄과 늘 보이는 곳 줄을 뿌리로, 탐색기 탐색 창처럼 디스크 › 폴더를 접고 펼친다.
//! 펼친 상태와 읽은 하위 폴더는 앱이 켜 있는 동안만 기억한다 (저장하지 않는다: 꺼진 NAS를 시작할 때 읽지 않게).
//! 하위 폴더는 펼칠 때 뒤에서 읽고(WM_APP_TREE), 읽는 동안은 '읽는 중' 줄을 보인다. 다시 펼치면 새로 읽는다 (폴더 감시는 하지 않는다).
//! 같은 폴더를 내 PC 아래와 늘 보이는 곳 아래에서 따로 펼칠 수 있게, 펼침은 (뿌리, 경로)로 기억한다. 읽은 하위 폴더는 경로마다 하나다.
//! 보이는 줄은 `rebuild_tree`가 모아 `tree_rows`에 둔다: 줄 배치(sidebar.rs side_slots)와 그리기·누르기는 그 번호(Side::Tree)를 쓴다.

use super::*;
// 규칙(펼침·줄 모으기·접기 표시·펼칠 길)은 공용 코드에 있다 (맥 앱과 함께 쓴다). 여기는 디스크 읽기와 화면
pub(super) use sakadu::side_tree::{COMPUTER, Kid, Kids, PEEK_MAX, Tree, TreeRow, Twisty, root_key_of};

/// 뒤에서 읽어 온 하위 폴더
pub(crate) struct TreeRead {
    path: String,
    kids: Kids,
}

/// 폴더 path의 하위 폴더를 읽는다 (뒤 스레드에서). 네트워크 드라이브·공유 폴더는 손자를 미리 보지 않는다
fn read_kids(path: &str) -> Kids {
    let Ok(entries) = crate::listing::list_dir(path) else { return Kids::Failed };
    let mut dirs: Vec<(Vec<u16>, Kid)> = entries
        .iter()
        .filter(|e| e.is_dir())
        .map(|e| {
            let name = e.name_string();
            (e.name_z().to_vec(), Kid { path: util::join(path, &name), name, hidden: e.is_hidden(), sub: None })
        })
        .collect();
    dirs.sort_by(|a, b| sakadu::natural::cmp_z(&a.0, &b.0));
    if !is_remote(path) {
        for (_, k) in dirs.iter_mut().take(PEEK_MAX) {
            k.sub = peek_sub(&k.path);
        }
    }
    Kids::Ready(dirs.into_iter().map(|(_, k)| k).collect())
}

/// 네트워크 드라이브나 공유 폴더인가 (느릴 수 있어 손자를 미리 보지 않는다)
fn is_remote(path: &str) -> bool {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_REMOTE: u32 = 4;
    path.starts_with("\\\\") || unsafe { GetDriveTypeW(&HSTRING::from(&path[..util::root_len(path)])) } == DRIVE_REMOTE
}

/// 폴더 안에 하위 폴더가 있는지: (숨기지 않은 것이 있는가, 숨긴 것까지 치면 있는가). 읽지 못하면 None (펼쳐 봐야 안다)
fn peek_sub(dir: &str) -> Option<(bool, bool)> {
    use windows::Win32::Storage::FileSystem::{FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic, FindExSearchLimitToDirectories, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW};
    use crate::listing::{ATTR_DIR, ATTR_HIDDEN};
    let pattern = HSTRING::from(util::join(dir, "*"));
    let mut d = WIN32_FIND_DATAW::default();
    let h = match unsafe { FindFirstFileExW(&pattern, FindExInfoBasic, &mut d as *mut _ as *mut _, FindExSearchLimitToDirectories, None, FIND_FIRST_EX_LARGE_FETCH) } {
        Ok(h) => h,
        // 빈 폴더
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Some((false, false)),
        Err(_) => return None,
    };
    let (mut plain, mut any) = (false, false);
    loop {
        let len = d.cFileName.iter().position(|&c| c == 0).unwrap_or(d.cFileName.len());
        let name = &d.cFileName[..len];
        let dots = name == [b'.' as u16] || name == [b'.' as u16, b'.' as u16];
        // 한계 검색은 파일도 줄 수 있어 속성으로 다시 본다
        if !dots && d.dwFileAttributes & ATTR_DIR != 0 {
            any = true;
            if d.dwFileAttributes & ATTR_HIDDEN == 0 {
                plain = true;
                break;
            }
        }
        if unsafe { FindNextFileW(h, &mut d) }.is_err() {
            break;
        }
    }
    unsafe {
        let _ = FindClose(h);
    }
    Some((plain, any))
}

impl App {
    /// 트리 줄의 보이는 차례를 다시 모은다 (펼침·읽은 것·드라이브·늘 보이는 곳·숨김 보기가 바뀐 뒤)
    /// 키보드가 트리 줄에 있으면 번호가 밀려도 같은 폴더에 남는다 (없어졌으면 그 뿌리 줄로)
    pub(super) fn rebuild_tree(&mut self) {
        let kept = match self.top_sel {
            Some(fav_ui::TopSel::Tree(i)) => self.tree_rows.get(i).map(|r| (r.root.clone(), r.path.clone())),
            _ => None,
        };
        let drives: Vec<(String, String, i32)> = self.places.drives.iter().map(|d| (d.name.clone(), d.path.clone(), d.icon)).collect();
        let mut rows = Vec::new();
        let keep = self.panes[self.active].tab().loc.dir().map(str::to_string);
        self.tree.grow(COMPUTER, &drives, self.show_hidden, keep.as_deref(), &mut rows);
        for d in self.side_places() {
            self.tree.grow(&d.path, &drives, self.show_hidden, keep.as_deref(), &mut rows);
        }
        self.tree_rows = rows;
        if let Some((root, path)) = kept {
            let at = self.tree_rows.iter().position(|r| r.note.is_none() && r.root == root && util::eq_path(&r.path, &path));
            self.top_sel = Some(match at {
                Some(i) => fav_ui::TopSel::Tree(i),
                None => self.side_places().iter().position(|d| root_key_of(&d.path) == root).map_or(fav_ui::TopSel::Computer, fav_ui::TopSel::Place),
            });
        }
    }

    /// 펼치거나 접는다 (root_path: 그 줄이 매달린 뿌리의 경로, 내 PC는 COMPUTER). 펼칠 때는 하위 폴더를 뒤에서 다시 읽는다
    pub(super) fn tree_set_open(&mut self, root_path: &str, path: &str, open: bool) {
        if self.tree.set_open(&root_key_of(root_path), path, open) {
            self.tree_read(path);
        }
        self.tree_changed();
    }

    /// 하위 폴더를 뒤에서 읽는다 (이미 읽는 중이면 그대로 둔다)
    fn tree_read(&mut self, path: &str) {
        self.tree.begin_read(path);
        let path = path.to_string();
        shell::spawn_post(self.hwnd, crate::WM_APP_TREE, false, move || {
            let kids = read_kids(&path);
            Some(TreeRead { path, kids })
        });
    }

    /// 지금 칸의 폴더가 바뀌었다: 강조는 그리기가 하고, 설정이 켜져 있으면 트리를 거기까지 펼친다.
    /// 그 폴더를 담은 늘 보이는 곳 가운데 가장 깊은 것 아래에서, 없으면 내 PC 아래에서 펼친다. 접은 것을 따로 다시 접지는 않는다
    pub(super) fn tree_follow(&mut self) {
        let Some(dir) = self.panes[self.active].tab().loc.dir().map(str::to_string) else { return };
        if self.tree_followed.as_deref().is_some_and(|d| util::eq_path(d, &dir)) {
            return;
        }
        self.tree_followed = Some(dir.clone());
        if !self.look.tree_follow {
            // 펼치지는 않아도, 전 폴더로 가는 길이라 보이던 숨긴 폴더는 숨긴다
            return self.tree_changed();
        }
        let places: Vec<String> = self.side_places().iter().map(|d| d.path.clone()).collect();
        let Some((root, steps)) = sakadu::side_tree::follow_plan(&places, None, &dir) else { return };
        let rk = root_key_of(&root);
        for p in self.tree.open_along(&rk, &steps) {
            self.tree_read(&p);
        }
        self.tree_reveal = Some((rk, dir));
        self.tree_changed();
    }

    /// 따라간 폴더의 줄이 생겼으면 보이게 스크롤한다 (아직 읽는 중이면 다음에)
    fn tree_try_reveal(&mut self) {
        let Some((root, path)) = self.tree_reveal.clone() else { return };
        let side = match self.tree_rows.iter().position(|r| r.note.is_none() && r.root == root && util::eq_path(&r.path, &path)) {
            Some(i) => Some(Side::Tree(i)),
            // 늘 보이는 곳 자신이나 드라이브 루트를 내 PC 아래에서 볼 때는 줄이 뿌리 줄이거나 바로 생긴다
            None => self.side_places().iter().position(|d| root_key_of(&d.path) == root && util::eq_path(&d.path, &path)).map(Side::Place),
        };
        let Some(s) = side else { return };
        if let Some(r) = self.side_item_rect(s) {
            self.side_reveal(r);
        }
        self.tree_reveal = None;
    }

    /// 사이드바 줄을 펼치고 접을 때의 (뿌리 경로, 그 줄의 경로). 펼칠 수 없는 줄이면 None
    pub(super) fn tree_target(&self, s: Side) -> Option<(String, String)> {
        match s {
            Side::Computer => Some((COMPUTER.to_string(), COMPUTER.to_string())),
            Side::Place(i) => self.side_places().get(i).map(|d| (d.path.clone(), d.path.clone())),
            Side::Tree(i) => self.tree_rows.get(i).filter(|r| r.note.is_none()).map(|r| (r.root.clone(), r.path.clone())),
            _ => None,
        }
    }

    /// 사이드바 줄의 접기 표시 (트리와 상관없는 줄은 None)
    pub(super) fn side_twisty(&self, s: Side) -> Twisty {
        match s {
            Side::Computer | Side::Place(_) => {
                let keep = self.panes[self.active].tab().loc.dir();
                self.tree_target(s).map_or(Twisty::None, |(root, _)| self.tree.root_twisty(&root, self.show_hidden, keep))
            }
            Side::Tree(i) => self.tree_rows.get(i).map_or(Twisty::None, |r| r.twisty),
            _ => Twisty::None,
        }
    }

    /// 화면 x, y가 그 줄의 접기 표시 위인가
    pub(super) fn side_twisty_at(&self, s: Side, x: f32, y: f32) -> bool {
        if self.side_twisty(s) == Twisty::None {
            return false;
        }
        let Some(r) = self.side_item_rect(s) else { return false };
        let tr = match s {
            Side::Tree(i) => {
                let il = r.l + sidebar::tree_icon_l(self.tree_rows[i].depth, r.w());
                R::new(il - INDENT, r.t, il, r.b)
            }
            _ => sidebar::root_twisty_rect(r),
        };
        tr.contains(x, y)
    }

    /// 그 줄을 펼치거나 접는다
    pub(super) fn side_toggle(&mut self, s: Side) {
        let open = match self.side_twisty(s) {
            Twisty::None => return,
            tw => tw == Twisty::Closed,
        };
        if let Some((root, path)) = self.tree_target(s) {
            self.tree_toggle_at(&root, &path, open);
        }
    }

    /// 손으로 펼치고 접는다 (뿌리 경로와 경로로: 메뉴가 떠 있는 사이 줄 번호가 밀려도 같은 폴더에).
    /// 따라가던 스크롤은 그만둔다 (나중에 읽힌 줄로 목록이 튀지 않게)
    pub(super) fn tree_toggle_at(&mut self, root: &str, path: &str, open: bool) {
        self.tree_reveal = None;
        self.tree_set_open(root, path, open);
    }

    /// 키보드 →: 접힌 줄은 펼치고, 펼친 줄은 첫 하위 줄로
    pub(super) fn tree_key_right(&mut self, s: Side) {
        match self.side_twisty(s) {
            Twisty::Closed => self.side_toggle(s),
            Twisty::Open => {
                let depth = |s: Side| match s {
                    Side::Tree(i) => self.tree_rows.get(i).map_or(0, |r| r.depth),
                    _ => 0,
                };
                let rows = self.side_nav_rows();
                let next = rows.iter().position(|r| *r == s).and_then(|p| rows.get(p + 1).copied());
                if let Some(n @ Side::Tree(_)) = next
                    && depth(n) > depth(s)
                {
                    self.side_nav_select(n);
                }
            }
            Twisty::None => {}
        }
    }

    /// 키보드 ←: 펼친 줄은 접고, 아니면 부모 줄로
    pub(super) fn tree_key_left(&mut self, s: Side) {
        if self.side_twisty(s) == Twisty::Open {
            return self.side_toggle(s);
        }
        let Side::Tree(i) = s else { return };
        let Some(row) = self.tree_rows.get(i) else { return };
        let parent = if row.depth > 1 {
            (0..i).rev().find(|&j| self.tree_rows[j].root == row.root && self.tree_rows[j].depth + 1 == row.depth && self.tree_rows[j].note.is_none()).map(Side::Tree)
        } else if row.root == COMPUTER {
            Some(Side::Computer)
        } else {
            self.side_places().iter().position(|d| root_key_of(&d.path) == row.root).map(Side::Place)
        };
        if let Some(p) = parent {
            self.side_nav_select(p);
        }
    }

    pub(super) fn on_tree_read(&mut self, r: TreeRead) {
        self.tree.finish_read(&r.path, r.kids);
        self.tree_changed();
    }

    /// 트리 줄이 바뀐 뒤: 줄을 다시 모으고(키보드가 있던 폴더는 rebuild_tree가 지킨다) 스크롤·이름 입력 상자·마우스 아래 줄을 맞춘다
    pub(super) fn tree_changed(&mut self) {
        self.rebuild_tree();
        self.side_clamp_scroll();
        self.tree_try_reveal();
        if matches!(self.edit_mode, EditMode::FavRename(_) | EditMode::PinRename(_)) {
            self.layout_edits();
        }
        self.refresh_hover();
        self.invalidate();
    }
}

