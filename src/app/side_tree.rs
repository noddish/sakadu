//! 사이드바의 폴더 트리 (#149): '모든 공간'의 내 PC 줄과 늘 보이는 곳 줄을 뿌리로, 탐색기 탐색 창처럼 디스크 › 폴더를 접고 펼친다.
//! 펼친 상태와 읽은 하위 폴더는 앱이 켜 있는 동안만 기억한다 (저장하지 않는다: 꺼진 NAS를 시작할 때 읽지 않게).
//! 하위 폴더는 펼칠 때 뒤에서 읽고(WM_APP_TREE), 읽는 동안은 '읽는 중' 줄을 보인다. 다시 펼치면 새로 읽는다 (폴더 감시는 하지 않는다).
//! 같은 폴더를 내 PC 아래와 늘 보이는 곳 아래에서 따로 펼칠 수 있게, 펼침은 (뿌리, 경로)로 기억한다. 읽은 하위 폴더는 경로마다 하나다.
//! 보이는 줄은 `rebuild_tree`가 모아 `tree_rows`에 둔다: 줄 배치(sidebar.rs side_slots)와 그리기·누르기는 그 번호(Side::Tree)를 쓴다.

use super::*;
use std::collections::{HashMap, HashSet};

/// 내 PC 뿌리의 경로 자리 (하위는 드라이브 목록)
pub(super) const COMPUTER: &str = "::computer";
/// 한 폴더에서 하위 폴더가 있는지 미리 볼 수 (넘는 것은 펼칠 때까지 모른다)
const PEEK_MAX: usize = 400;

/// 읽은 하위 폴더 하나
#[derive(Clone, Debug)]
pub(super) struct Kid {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) hidden: bool,
    /// 하위 폴더가 있는가: (숨기지 않은 것이 있는가, 숨긴 것까지 치면 있는가). 미리 보지 않았으면(네트워크·너무 많음) None
    pub(super) sub: Option<(bool, bool)>,
}

impl Kid {
    fn from_entry(dir: &str, e: &Entry) -> Kid {
        let name = e.name_string();
        Kid { path: util::join(dir, &name), name, hidden: e.is_hidden(), sub: None }
    }

    fn matches(&self, e: &Entry) -> bool {
        // name_string과 같은 변환. 바뀌지 않은 폴더마다 이름 문자열을 새로 만들지 않는다
        self.hidden == e.is_hidden() && char::decode_utf16(e.name().iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).eq(self.name.chars())
    }
}

/// 정렬할 때 폴더 이름은 항목에서 빌린다. 처음 펼칠 때와 칸이 새로 읽었을 때의 순서가 같다
fn sorted_dirs(entries: &[Entry]) -> Vec<&Entry> {
    let mut dirs: Vec<_> = entries.iter().filter(|e| e.is_dir()).collect();
    dirs.sort_by(|a, b| sakadu::natural::cmp_z(a.name_z(), b.name_z()));
    dirs
}

#[derive(Clone, Debug)]
pub(super) enum Kids {
    Ready(Vec<Kid>),
    /// 읽지 못했다 (권한, 꺼진 드라이브)
    Failed,
}

/// 줄 앞의 접기 표시
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Twisty {
    /// 하위 폴더가 없다
    None,
    Closed,
    Open,
}

/// 보이는 트리 줄 하나 (뿌리 줄인 내 PC·늘 보이는 곳은 빼고 그 아래의 줄)
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TreeRow {
    /// 이 줄이 매달린 뿌리 (root_key)
    pub(super) root: String,
    pub(super) path: String,
    pub(super) name: String,
    /// 뿌리 바로 아래가 1
    pub(super) depth: usize,
    /// 시스템 아이콘 번호 (드라이브). -1이면 폴더 아이콘
    pub(super) icon: i32,
    pub(super) twisty: Twisty,
    /// 폴더가 아니라 안내 줄 ('읽는 중', '열 수 없어요')
    pub(super) note: Option<&'static str>,
}

/// 펼친 상태와 읽은 하위 폴더
#[derive(Default)]
pub(super) struct Tree {
    /// 펼친 것: "뿌리|경로" (소문자)
    open: HashSet<String>,
    /// 경로(소문자)마다 읽은 하위 폴더
    kids: HashMap<String, Kids>,
    /// 뒤에서 읽는 중인 경로 (소문자)
    reading: HashSet<String>,
}

/// 뒤에서 읽어 온 하위 폴더
pub(crate) struct TreeRead {
    path: String,
    kids: Kids,
}

fn key(path: &str) -> String {
    path.to_lowercase()
}

fn open_key(root: &str, path: &str) -> String {
    format!("{}|{}", key(root), key(path))
}

/// 뿌리 줄의 열쇠: 내 PC는 COMPUTER, 늘 보이는 곳은 그 경로
pub(super) fn root_key_of(path: &str) -> String {
    key(path)
}

impl Tree {
    pub(super) fn is_open(&self, root: &str, path: &str) -> bool {
        self.open.contains(&open_key(root, path))
    }

    /// 펼치거나 접는다. 펼쳐야 해서 새로 읽어야 하면 true (읽는 중이면 false)
    pub(super) fn set_open(&mut self, root: &str, path: &str, open: bool) -> bool {
        let k = open_key(root, path);
        if !open {
            self.open.remove(&k);
            return false;
        }
        self.open.insert(k);
        path != COMPUTER && !self.reading.contains(&key(path))
    }

    /// 뒤에서 읽기 시작했다
    pub(super) fn begin_read(&mut self, path: &str) {
        self.reading.insert(key(path));
    }

    /// 읽기가 끝났다. 접혀 있는 하위 폴더의 예전 결과는 버린다: 새로 미리 본 것(sub)으로 표시를 다시 정하게
    /// (예전에 비어 있던 폴더에 하위 폴더가 생겼으면 다시 펼칠 수 있어야 한다. 펼칠 때는 어차피 새로 읽는다)
    pub(super) fn finish_read(&mut self, path: &str, kids: Kids) {
        self.reading.remove(&key(path));
        if let Kids::Ready(v) = &kids {
            for k in v {
                let kk = key(&k.path);
                if !self.open_anywhere(&kk) && !self.reading.contains(&kk) {
                    self.kids.remove(&kk);
                }
            }
        }
        self.kids.insert(key(path), kids);
    }

    /// 어느 뿌리 아래에서든 펼쳐 있는가 (k: 소문자 경로)
    fn open_anywhere(&self, k: &str) -> bool {
        self.open.iter().any(|o| o.split_once('|').is_some_and(|(_, p)| p == k))
    }

    /// 칸이 폴더 dir을 읽었다: 트리가 dir의 하위 폴더를 읽어 두었으면 그 목록으로 바꾼다 (디스크를 다시 읽지 않는다).
    /// 미리 본 것(sub)은 같은 이름이면 그대로 두고, 새 폴더는 모른다(펼쳐 봐야 안다). 바뀐 것이 있으면 true
    pub(super) fn observe(&mut self, dir: &str, entries: &[Entry]) -> bool {
        let Some(Kids::Ready(old)) = self.kids.get_mut(&key(dir)) else { return false };
        let dirs = sorted_dirs(entries);
        if dirs.len() == old.len() && dirs.iter().zip(old.iter()).all(|(e, k)| k.matches(e)) {
            return false;
        }
        // 달라졌을 때만 미리 본 것과 경로를 다시 모은다
        let subs: HashMap<_, _> = old.iter().map(|k| (k.name.as_str(), k.sub)).collect();
        *old = dirs
            .into_iter()
            .map(|e| {
                let mut k = Kid::from_entry(dir, e);
                k.sub = subs.get(k.name.as_str()).copied().flatten();
                k
            })
            .collect();
        true
    }

    pub(super) fn kids(&self, path: &str) -> Option<&Kids> {
        self.kids.get(&key(path))
    }

    /// 그 폴더 줄의 접기 표시. 읽은 적이 있으면 그 결과로, 아니면 미리 본 것(sub)으로, 그것도 모르면 있다고 본다.
    /// 보이는 하위 줄은 줄을 그릴 때(grow_under)와 같은 기준(v)으로 센다: 지금 보는 폴더로 가는 숨긴 폴더도 친다
    fn twisty(&self, root: &str, path: &str, sub: Option<(bool, bool)>, v: &Visible) -> Twisty {
        let has = match self.kids(path) {
            Some(Kids::Ready(kids)) => kids.iter().any(|k| v.shows(k)),
            // 읽지 못한 폴더도 다시 펼쳐 볼 수 있게 표시를 둔다
            Some(Kids::Failed) => true,
            None => v.below(path) || sub.is_none_or(|(plain, any)| if v.show_hidden { any } else { plain }),
        };
        match (has, self.is_open(root, path)) {
            (false, _) => Twisty::None,
            (true, true) => Twisty::Open,
            (true, false) => Twisty::Closed,
        }
    }

    /// 뿌리 줄(내 PC는 COMPUTER)의 접기 표시. keep: 지금 보는 폴더 (grow와 같다)
    pub(super) fn root_twisty(&self, root_path: &str, show_hidden: bool, keep: Option<&str>) -> Twisty {
        let root = root_key_of(root_path);
        if root_path == COMPUTER {
            return if self.is_open(&root, COMPUTER) { Twisty::Open } else { Twisty::Closed };
        }
        self.twisty(&root, root_path, None, &Visible { show_hidden, keep })
    }

    /// 뿌리 하나 아래의 보이는 줄을 out 끝에 더한다. drives: 내 PC 아래에 둘 드라이브 (이름, 경로, 아이콘).
    /// keep: 지금 보는 폴더. 숨김을 보지 않아도 거기로 가는 길의 숨긴 폴더는 보인다 (탐색기와 같다)
    pub(super) fn grow(&self, root_path: &str, drives: &[(String, String, i32)], show_hidden: bool, keep: Option<&str>, out: &mut Vec<TreeRow>) {
        let v = Visible { show_hidden, keep };
        let root = root_key_of(root_path);
        if !self.is_open(&root, root_path) {
            return;
        }
        if root_path == COMPUTER {
            for (name, path, icon) in drives {
                let twisty = self.twisty(&root, path, None, &v);
                out.push(TreeRow { root: root.clone(), path: path.clone(), name: name.clone(), depth: 1, icon: *icon, twisty, note: None });
                self.grow_under(&root, path, 2, &v, out);
            }
        } else {
            self.grow_under(&root, root_path, 1, &v, out);
        }
    }

    /// 펼친 폴더 path의 하위 줄 (depth: 하위 줄의 깊이)
    fn grow_under(&self, root: &str, path: &str, depth: usize, v: &Visible, out: &mut Vec<TreeRow>) {
        if !self.is_open(root, path) {
            return;
        }
        let note = |text: &'static str| TreeRow { root: root.to_string(), path: path.to_string(), name: String::new(), depth, icon: -1, twisty: Twisty::None, note: Some(text) };
        match self.kids(path) {
            None => out.push(note("읽는 중…")),
            Some(Kids::Failed) => out.push(note("열 수 없어요")),
            Some(Kids::Ready(kids)) => {
                for k in kids.iter().filter(|k| v.shows(k)) {
                    let twisty = self.twisty(root, &k.path, k.sub, v);
                    out.push(TreeRow { root: root.to_string(), path: k.path.clone(), name: k.name.clone(), depth, icon: -1, twisty, note: None });
                    self.grow_under(root, &k.path, depth + 1, v, out);
                }
            }
        }
    }
}

/// 어떤 하위 폴더를 보일지
struct Visible<'a> {
    show_hidden: bool,
    keep: Option<&'a str>,
}

impl Visible<'_> {
    fn shows(&self, k: &Kid) -> bool {
        self.show_hidden || !k.hidden || self.keep.is_some_and(|d| util::rest_under(d, &k.path, '\\').is_some())
    }

    /// 지금 보는 폴더가 path 아래(자신 제외)에 있는가: 그러면 path에는 보이는 하위 줄이 있다
    fn below(&self, path: &str) -> bool {
        self.keep.is_some_and(|d| util::rest_under(d, path, '\\').is_some_and(|r| !r.trim_matches('\\').is_empty()))
    }
}

/// path가 뿌리 root_path 아래(자신 제외)에 있으면 펼쳐야 할 것들 (뿌리부터 path의 부모까지). 아니면 None.
/// 내 PC(COMPUTER) 아래는 드라이브 문자가 있는 경로만 (공유 폴더 \\server\share는 드라이브가 아니다)
pub(super) fn chain(root_path: &str, path: &str) -> Option<Vec<String>> {
    let mut up = Vec::new();
    let mut cur = util::parent(path);
    if root_path == COMPUTER {
        let b = path.as_bytes();
        if !(b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic()) {
            return None;
        }
        while let Some(p) = cur {
            cur = util::parent(&p);
            up.push(p);
        }
        up.push(COMPUTER.to_string());
    } else {
        loop {
            let p = cur?;
            let done = util::eq_path(&p, root_path) || util::eq_path(p.trim_end_matches('\\'), root_path.trim_end_matches('\\'));
            cur = util::parent(&p);
            up.push(p);
            if done {
                break;
            }
        }
    }
    up.reverse();
    Some(up)
}

/// 폴더 path의 하위 폴더를 읽는다 (뒤 스레드에서). 네트워크 드라이브·공유 폴더는 손자를 미리 보지 않는다
fn read_kids(path: &str) -> Kids {
    let Ok(entries) = crate::listing::list_dir(path) else { return Kids::Failed };
    let mut dirs: Vec<_> = sorted_dirs(&entries).into_iter().map(|e| Kid::from_entry(path, e)).collect();
    if !is_remote(path) {
        for k in dirs.iter_mut().take(PEEK_MAX) {
            k.sub = peek_sub(&k.path);
        }
    }
    Kids::Ready(dirs)
}

/// 네트워크 드라이브나 공유 폴더인가 (느릴 수 있어 손자를 미리 보지 않는다)
pub(super) fn is_remote(path: &str) -> bool {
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
        let inside = places.iter().filter(|p| util::eq_path(p, &dir) || chain(p, &dir).is_some()).max_by_key(|p| p.len());
        let (root, steps) = match inside {
            Some(p) => (p.clone(), chain(p, &dir).unwrap_or_default()),
            None => match chain(COMPUTER, &dir) {
                Some(c) => (COMPUTER.to_string(), c),
                None => return,
            },
        };
        let rk = root_key_of(&root);
        for p in &steps {
            if !self.tree.is_open(&rk, p) && self.tree.set_open(&rk, p, true) && p != COMPUTER && self.tree.kids(p).is_none() {
                self.tree_read(p);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn kid(parent: &str, name: &str, hidden: bool, sub: Option<(bool, bool)>) -> Kid {
        Kid { name: name.into(), path: util::join(parent, name), hidden, sub }
    }

    fn names(rows: &[TreeRow]) -> Vec<String> {
        rows.iter().map(|r| format!("{}{}", "  ".repeat(r.depth), r.note.map(str::to_string).unwrap_or_else(|| r.name.clone()))).collect()
    }

    #[test]
    fn computer_shows_drives_then_folders() {
        let mut t = Tree::default();
        let drives = vec![("로컬 디스크 (C:)".to_string(), "C:\\".to_string(), 3), ("NAS (Z:)".to_string(), "Z:\\".to_string(), 9)];
        let mut out = Vec::new();
        t.grow(COMPUTER, &drives, false, None, &mut out);
        assert!(out.is_empty(), "접힌 내 PC는 줄이 없다");
        assert_eq!(t.root_twisty(COMPUTER, false, None), Twisty::Closed);

        assert!(!t.set_open(COMPUTER, COMPUTER, true), "내 PC는 읽을 것이 없다");
        assert!(t.set_open(COMPUTER, "C:\\", true));
        t.begin_read("C:\\");
        assert!(!t.set_open(COMPUTER, "C:\\", true), "읽는 중이면 다시 읽지 않는다");
        let mut out = Vec::new();
        t.grow(COMPUTER, &drives, false, None, &mut out);
        assert_eq!(names(&out), ["  로컬 디스크 (C:)", "    읽는 중…", "  NAS (Z:)"]);
        assert_eq!((out[0].twisty, out[0].icon, out[2].twisty), (Twisty::Open, 3, Twisty::Closed));

        t.finish_read("C:\\", Kids::Ready(vec![kid("C:\\", "Users", false, Some((true, true))), kid("C:\\", "$Recycle.Bin", true, Some((false, false))), kid("C:\\", "빈 폴더", false, Some((false, true)))]));
        let mut out = Vec::new();
        t.grow(COMPUTER, &drives, false, None, &mut out);
        assert_eq!(names(&out), ["  로컬 디스크 (C:)", "    Users", "    빈 폴더", "  NAS (Z:)"]);
        assert_eq!((out[1].twisty, out[2].twisty), (Twisty::Closed, Twisty::None), "숨긴 하위 폴더만 있으면 표시가 없다");
        assert_eq!(out[1].path, "C:\\Users");

        let mut out = Vec::new();
        t.grow(COMPUTER, &drives, true, None, &mut out);
        assert_eq!(names(&out), ["  로컬 디스크 (C:)", "    Users", "    $Recycle.Bin", "    빈 폴더", "  NAS (Z:)"]);
        assert_eq!(out[3].twisty, Twisty::Closed, "숨김 보기면 숨긴 하위 폴더도 친다");

        // 지금 보는 폴더로 가는 길의 숨긴 폴더는 숨김을 보지 않아도 보인다
        let mut out = Vec::new();
        t.grow(COMPUTER, &drives, false, Some("c:\\$recycle.bin\\s-1"), &mut out);
        assert_eq!(names(&out), ["  로컬 디스크 (C:)", "    Users", "    $Recycle.Bin", "    빈 폴더", "  NAS (Z:)"]);
    }

    #[test]
    fn open_state_is_per_root_and_failed_shows_note() {
        let mut t = Tree::default();
        t.set_open(COMPUTER, COMPUTER, true);
        t.set_open(COMPUTER, "C:\\", true);
        t.finish_read("C:\\", Kids::Ready(vec![kid("C:\\", "Users", false, None)]));
        // 늘 보이는 곳 C:\는 내 PC 아래의 C:\와 따로 펼친다
        assert_eq!(t.root_twisty("C:\\", false, None), Twisty::Closed);
        let mut out = Vec::new();
        t.grow("C:\\", &[], false, None, &mut out);
        assert!(out.is_empty());
        t.set_open(&root_key_of("C:\\"), "C:\\", true);
        t.grow("C:\\", &[], false, None, &mut out);
        assert_eq!(names(&out), ["  Users"]);
        assert_eq!(out[0].twisty, Twisty::Closed, "모르면 있다고 본다");

        t.set_open(&root_key_of("C:\\"), "c:\\users", true);
        t.finish_read("C:\\Users", Kids::Failed);
        let mut out = Vec::new();
        t.grow("C:\\", &[], false, None, &mut out);
        assert_eq!(names(&out), ["  Users", "    열 수 없어요"]);
        assert_eq!(out[0].twisty, Twisty::Open, "대소문자는 가리지 않는다");

        t.set_open(&root_key_of("C:\\"), "C:\\", false);
        let mut out = Vec::new();
        t.grow("C:\\", &[], false, None, &mut out);
        assert!(out.is_empty(), "뿌리를 접으면 아래가 모두 숨는다");
    }

    /// 비어 있던 폴더에 하위 폴더가 생기면 다시 펼칠 수 있다 (칸이 읽은 목록, 부모를 다시 읽은 결과)
    #[test]
    fn empty_folder_can_grow_again() {
        use crate::listing::{ATTR_DIR, Entry, Kind};
        let dir = |n: &str| {
            let mut e = Entry::from_str(n, Kind::Dir);
            e.attrs = ATTR_DIR;
            e
        };
        let mut t = Tree::default();
        t.set_open(COMPUTER, COMPUTER, true);
        t.set_open(COMPUTER, "C:\\", true);
        t.finish_read("C:\\", Kids::Ready(vec![kid("C:\\", "a", false, Some((false, false)))]));
        t.set_open(COMPUTER, "C:\\a", true);
        t.finish_read("C:\\a", Kids::Ready(Vec::new()));
        t.set_open(COMPUTER, "C:\\a", false);
        let rows = |t: &Tree| {
            let mut out = Vec::new();
            t.grow(COMPUTER, &[("C:".to_string(), "C:\\".to_string(), 3)], false, None, &mut out);
            out
        };
        assert_eq!(rows(&t)[1].twisty, Twisty::None);

        // 칸이 a를 읽어 보니 하위 폴더가 생겼다
        assert!(t.observe("c:\\a", &[dir("new"), Entry::from_str("file.txt", Kind::File)]));
        assert!(!t.observe("c:\\a", &[dir("new")]), "같으면 바뀐 것이 없다");
        assert!(!t.observe("C:\\b", &[dir("x")]), "읽어 두지 않은 폴더는 그대로");
        assert_eq!(rows(&t)[1].twisty, Twisty::Closed);

        // 부모를 다시 읽으면 접힌 하위 폴더의 예전 결과는 버리고 새로 미리 본 것을 쓴다
        t.finish_read("C:\\a", Kids::Ready(Vec::new()));
        assert_eq!(rows(&t)[1].twisty, Twisty::None);
        t.finish_read("C:\\", Kids::Ready(vec![kid("C:\\", "a", false, Some((true, true)))]));
        assert!(t.kids("C:\\a").is_none());
        assert_eq!(rows(&t)[1].twisty, Twisty::Closed);
    }

    #[test]
    fn observed_directories_preserve_order_and_peeks() {
        let mut t = Tree::default();
        let dir = "C:\\";
        let sub = Some((true, true));
        t.finish_read(dir, Kids::Ready(vec![kid(dir, "사진10", false, sub)]));
        let mut entries = [Entry::from_str("사진10", Kind::Dir), Entry::from_str("사진1", Kind::File), Entry::from_str("사진2", Kind::Dir)];
        assert!(t.observe(dir, &entries));
        assert!(!t.observe(dir, &entries));
        entries[0].attrs |= crate::listing::ATTR_HIDDEN;
        assert!(t.observe(dir, &entries));
        let Some(Kids::Ready(v)) = t.kids(dir) else { panic!() };
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].path, "C:\\사진2");
        assert_eq!(v[0].sub, None);
        assert_eq!((v[1].name.as_str(), v[1].hidden, v[1].sub), ("사진10", true, sub));

        // UTF-16에 짝 없는 조각이 있어도 화면의 이름이 같으면 갱신하지 않는다
        let invalid = [Entry::new(&[0xD800], Kind::Dir)];
        assert!(t.observe(dir, &invalid));
        assert!(!t.observe(dir, &invalid));
    }

    /// 숨긴 하위 폴더만 있어도 지금 보는 폴더로 가는 길이면 접기 표시가 있다 (펼친 줄을 접을 수 있게)
    #[test]
    fn path_to_the_current_folder_keeps_the_twisty() {
        let drives = [("C:".to_string(), "C:\\".to_string(), 3)];
        let mut t = Tree::default();
        t.set_open(COMPUTER, COMPUTER, true);
        t.set_open(COMPUTER, "C:\\", true);
        t.finish_read("C:\\", Kids::Ready(vec![kid("C:\\", "a", false, Some((false, true)))]));
        let rows = |t: &Tree, keep: Option<&str>| {
            let mut out = Vec::new();
            t.grow(COMPUTER, &drives, false, keep, &mut out);
            out
        };
        // 아직 읽지 않은 a: 미리 본 것으로는 보이는 하위 폴더가 없지만 지금 보는 폴더가 그 아래에 있다
        assert_eq!(rows(&t, None)[1].twisty, Twisty::None);
        assert_eq!(rows(&t, Some("c:\\a\\.h\\x"))[1].twisty, Twisty::Closed);
        assert_eq!(rows(&t, Some("C:\\a"))[1].twisty, Twisty::None, "자신은 하위 줄이 아니다");

        // 펼쳐 읽은 a: 숨긴 .h뿐이어도 지금 보는 폴더로 가는 길이라 보이고, a는 접을 수 있다
        t.set_open(COMPUTER, "C:\\a", true);
        t.finish_read("C:\\a", Kids::Ready(vec![kid("C:\\a", ".h", true, Some((true, true)))]));
        assert_eq!(names(&rows(&t, None)), ["  C:", "    a"]);
        assert_eq!(rows(&t, None)[1].twisty, Twisty::None, "숨긴 것만 있으면 표시가 없다");
        let out = rows(&t, Some("C:\\a\\.h\\x"));
        assert_eq!(names(&out), ["  C:", "    a", "      .h"]);
        assert_eq!(out[1].twisty, Twisty::Open);

        // 뿌리 줄도 같다: 늘 보이는 곳 D:\의 하위 폴더가 숨긴 것뿐이어도
        t.finish_read("D:\\", Kids::Ready(vec![kid("D:\\", "$h", true, Some((false, false)))]));
        assert_eq!(t.root_twisty("D:\\", false, None), Twisty::None);
        assert_eq!(t.root_twisty("D:\\", false, Some("D:\\$h")), Twisty::Closed);
    }

    #[test]
    fn chain_lists_what_to_open() {
        assert_eq!(chain(COMPUTER, "D:\\a\\b").unwrap(), [COMPUTER, "D:\\", "D:\\a"]);
        assert_eq!(chain(COMPUTER, "D:\\").unwrap(), [COMPUTER]);
        assert_eq!(chain(COMPUTER, "\\\\nas\\share\\a"), None);
        assert_eq!(chain("C:\\Users\\me\\Downloads", "c:\\users\\me\\downloads\\x\\y").unwrap(), ["c:\\users\\me\\downloads", "c:\\users\\me\\downloads\\x"]);
        assert_eq!(chain("C:\\Users\\me\\Downloads", "C:\\Users\\me\\Downloads"), None, "뿌리 자신은 아래가 아니다");
        assert_eq!(chain("C:\\Users\\me\\Downloads", "C:\\Users\\me\\Documents\\x"), None);
        assert_eq!(chain("C:\\", "C:\\a\\b").unwrap(), ["C:\\", "C:\\a"]);
    }
}
