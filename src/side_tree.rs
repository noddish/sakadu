//! 사이드바의 폴더 트리 규칙 (Windows #149, 맥 앱이 함께 쓴다): 내 PC(맥은 '이 Mac') 줄과 늘 보이는 곳 줄을 뿌리로, 디스크 › 폴더를 접고 펼친다.
//! 펼친 상태와 읽은 하위 폴더는 앱이 켜 있는 동안만 기억한다 (저장하지 않는다: 꺼진 NAS를 시작할 때 읽지 않게).
//! 같은 폴더를 내 PC 아래와 늘 보이는 곳 아래에서 따로 펼칠 수 있게, 펼침은 (뿌리, 경로)로 기억한다. 읽은 하위 폴더는 경로마다 하나다.
//! 하위 폴더를 읽는 일(디스크)은 화면이 뒷줄에서 한다: Windows는 `src/app/side_tree.rs`, 맥·리눅스는 여기의 `read_kids`.

use crate::listing::Entry;
use crate::util;
use std::collections::{HashMap, HashSet};

/// 내 PC 뿌리의 경로 자리 (하위는 드라이브·디스크 목록)
pub const COMPUTER: &str = "::computer";
/// 한 폴더에서 하위 폴더가 있는지 미리 볼 수 (넘는 것은 펼칠 때까지 모른다)
pub const PEEK_MAX: usize = 400;

/// 읽은 하위 폴더 하나
#[derive(Clone, Debug)]
pub struct Kid {
    pub name: String,
    pub path: String,
    pub hidden: bool,
    /// 하위 폴더가 있는가: (숨기지 않은 것이 있는가, 숨긴 것까지 치면 있는가). 미리 보지 않았으면(네트워크·너무 많음) None
    pub sub: Option<(bool, bool)>,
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

#[derive(Clone, Debug)]
pub enum Kids {
    Ready(Vec<Kid>),
    /// 읽지 못했다 (권한, 꺼진 드라이브)
    Failed,
}

/// 줄 앞의 접기 표시
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Twisty {
    /// 하위 폴더가 없다
    None,
    Closed,
    Open,
}

/// 보이는 트리 줄 하나 (뿌리 줄인 내 PC·늘 보이는 곳은 빼고 그 아래의 줄)
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    /// 이 줄이 매달린 뿌리 (root_key_of)
    pub root: String,
    pub path: String,
    pub name: String,
    /// 뿌리 바로 아래가 1
    pub depth: usize,
    /// 드라이브 줄이면 부르는 쪽이 준 아이콘 번호 (Windows는 시스템 아이콘 번호, 맥은 디스크 차례). -1이면 폴더 아이콘
    pub icon: i32,
    pub twisty: Twisty,
    /// 폴더가 아니라 안내 줄 ('읽는 중', '열 수 없어요')
    pub note: Option<&'static str>,
}

/// 안내 줄의 말
pub const READING: &str = "읽는 중…";
pub const FAILED: &str = "열 수 없어요";

/// 펼친 상태와 읽은 하위 폴더
#[derive(Default)]
pub struct Tree {
    /// 펼친 것: "뿌리|경로" (key)
    open: HashSet<String>,
    /// 경로(key)마다 읽은 하위 폴더
    kids: HashMap<String, Kids>,
    /// 뒤에서 읽는 중인 경로 (key)
    reading: HashSet<String>,
}

/// 경로의 열쇠: Windows 경로는 대소문자를 가리지 않아 소문자로, 맥·리눅스 경로('/')는 그대로.
/// 맥에는 대소문자를 가리는 디스크가 있어 `A`와 `a`가 다른 폴더일 수 있다 (합치면 한쪽의 하위 폴더가 다른 쪽에 보인다).
/// 가리지 않는 기본 디스크에서도 맥이 주는 경로는 늘 같은 꼴이라 그대로 맞는다
fn key(path: &str) -> String {
    if case_sensitive(path) { path.to_string() } else { path.to_lowercase() }
}

fn case_sensitive(path: &str) -> bool {
    util::sep_of(path) == '/'
}

/// 같은 경로인가: key와 같은 규칙
fn same_path(a: &str, b: &str) -> bool {
    if case_sensitive(a) || case_sensitive(b) { a == b } else { util::eq_path(a, b) }
}

fn open_key(root: &str, path: &str) -> String {
    format!("{}|{}", key(root), key(path))
}

/// 뿌리 줄의 열쇠: 내 PC는 COMPUTER, 늘 보이는 곳은 그 경로
pub fn root_key_of(path: &str) -> String {
    key(path)
}

impl Tree {
    pub fn is_open(&self, root: &str, path: &str) -> bool {
        self.open.contains(&open_key(root, path))
    }

    /// 펼치거나 접는다. 펼쳐야 해서 새로 읽어야 하면 true (읽는 중이면 false)
    pub fn set_open(&mut self, root: &str, path: &str, open: bool) -> bool {
        let k = open_key(root, path);
        if !open {
            self.open.remove(&k);
            return false;
        }
        self.open.insert(k);
        path != COMPUTER && !self.reading.contains(&key(path))
    }

    /// 뒤에서 읽기 시작했다
    pub fn begin_read(&mut self, path: &str) {
        self.reading.insert(key(path));
    }

    /// 읽는 중인가
    pub fn is_reading(&self, path: &str) -> bool {
        self.reading.contains(&key(path))
    }

    /// 읽기가 끝났다. 접혀 있는 하위 폴더의 예전 결과는 버린다: 새로 미리 본 것(sub)으로 표시를 다시 정하게
    /// (예전에 비어 있던 폴더에 하위 폴더가 생겼으면 다시 펼칠 수 있어야 한다. 펼칠 때는 어차피 새로 읽는다)
    pub fn finish_read(&mut self, path: &str, kids: Kids) {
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
    pub fn observe(&mut self, dir: &str, entries: &[Entry]) -> bool {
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

    pub fn kids(&self, path: &str) -> Option<&Kids> {
        self.kids.get(&key(path))
    }

    /// 지금 폴더까지 펼친다 (follow_plan이 준 뿌리 열쇠와 펼칠 것들). 새로 읽어야 하는 것들을 돌려준다 (읽기를 시작한 것으로 적는다)
    pub fn open_along(&mut self, root: &str, steps: &[String]) -> Vec<String> {
        let mut read = Vec::new();
        for p in steps {
            if !self.is_open(root, p) && self.set_open(root, p, true) && p != COMPUTER && self.kids(p).is_none() {
                self.begin_read(p);
                read.push(p.clone());
            }
        }
        read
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
    pub fn root_twisty(&self, root_path: &str, show_hidden: bool, keep: Option<&str>) -> Twisty {
        let root = root_key_of(root_path);
        if root_path == COMPUTER {
            return if self.is_open(&root, COMPUTER) { Twisty::Open } else { Twisty::Closed };
        }
        self.twisty(&root, root_path, None, &Visible { show_hidden, keep })
    }

    /// 뿌리 하나 아래의 보이는 줄을 out 끝에 더한다. drives: 내 PC 아래에 둘 드라이브 (이름, 경로, 아이콘).
    /// keep: 지금 보는 폴더. 숨김을 보지 않아도 거기로 가는 길의 숨긴 폴더는 보인다 (탐색기와 같다)
    pub fn grow(&self, root_path: &str, drives: &[(String, String, i32)], show_hidden: bool, keep: Option<&str>, out: &mut Vec<TreeRow>) {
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
            None => out.push(note(READING)),
            Some(Kids::Failed) => out.push(note(FAILED)),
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
        self.show_hidden || !k.hidden || self.keep.is_some_and(|d| util::rest_under(d, &k.path, util::sep_of(d)).is_some())
    }

    /// 지금 보는 폴더가 path 아래(자신 제외)에 있는가: 그러면 path에는 보이는 하위 줄이 있다
    fn below(&self, path: &str) -> bool {
        self.keep.is_some_and(|d| {
            let sep = util::sep_of(d);
            util::rest_under(d, path, sep).is_some_and(|r| !r.trim_matches(sep).is_empty())
        })
    }
}

/// 정렬할 때 폴더 이름은 항목에서 빌린다. 처음 펼칠 때와 칸이 새로 읽었을 때의 순서가 같다
fn sorted_dirs(entries: &[Entry]) -> Vec<&Entry> {
    let mut dirs: Vec<_> = entries.iter().filter(|e| e.is_dir()).collect();
    // 맥 패키지는 확장자로 판정하므로 점이 있는 이름만 문자열로 바꿔 본다
    #[cfg(target_os = "macos")]
    dirs.retain(|e| !e.name().contains(&(b'.' as u16)) || !is_package_dir(&e.name_string()));
    dirs.sort_by(|a, b| crate::natural::cmp_z(a.name_z(), b.name_z()));
    dirs
}

/// 각 운영 체제가 하위 폴더 유무를 미리 확인하기 전의 목록
pub fn kids_from_entries(path: &str, entries: &[Entry]) -> Vec<Kid> {
    sorted_dirs(entries).into_iter().map(|e| Kid::from_entry(path, e)).collect()
}

/// 트리에 폴더로 넣지 않는 것: 맥의 앱 같은 패키지 (Finder처럼 파일로 본다). Windows에는 없다
#[cfg(not(windows))]
fn is_package_dir(name: &str) -> bool {
    cfg!(target_os = "macos") && crate::nametree::is_package(name)
}

/// path가 뿌리 root_path 아래(자신 제외)에 있으면 펼쳐야 할 것들 (뿌리부터 path의 부모까지). 아니면 None.
/// 내 PC(COMPUTER) 아래는 드라이브 문자가 있는 경로만 (공유 폴더 \\server\share는 드라이브가 아니다). 맥은 chain_in_disks
pub fn chain(root_path: &str, path: &str) -> Option<Vec<String>> {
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
            let sep = util::sep_of(&p);
            let done = same_path(&p, root_path) || same_path(p.trim_end_matches(sep), root_path.trim_end_matches(sep));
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

/// 내 PC 아래에서 path까지 펼칠 것들 (COMPUTER, 디스크, …, path의 부모). 디스크가 드라이브 문자가 아니라 붙은 자리인 맥에서 쓴다:
/// path를 담은 디스크 가운데 가장 깊은 것 아래로 (외장 디스크 /Volumes/X는 시동 디스크 / 아래가 아니라 제 줄 아래). 어느 디스크에도 없으면 None
pub fn chain_in_disks(disks: &[String], path: &str) -> Option<Vec<String>> {
    let sep = util::sep_of(path);
    let disk = disks.iter().filter(|d| util::rest_under(path, d, sep).is_some()).max_by_key(|d| d.trim_end_matches(sep).len())?;
    let mut up = Vec::new();
    if util::rest_under(path, disk, sep).is_some_and(|r| !r.trim_matches(sep).is_empty()) {
        let mut cur = util::parent(path);
        while let Some(p) = cur {
            let done = same_path(p.trim_end_matches(sep), disk.trim_end_matches(sep));
            cur = util::parent(&p);
            up.push(p);
            if done {
                break;
            }
        }
    }
    up.push(COMPUTER.to_string());
    up.reverse();
    Some(up)
}

/// 지금 폴더 dir까지 트리를 펼칠 곳: (뿌리 경로, 펼칠 것들). dir을 담은 늘 보이는 곳 가운데 가장 깊은 것 아래에서, 없으면 내 PC 아래에서.
/// disks: 맥은 내 PC 아래의 디스크 경로들(chain_in_disks), Windows는 None(드라이브 문자). 펼칠 곳이 없으면 None
pub fn follow_plan(places: &[String], disks: Option<&[String]>, dir: &str) -> Option<(String, Vec<String>)> {
    let inside = places.iter().filter(|p| same_path(p, dir) || chain(p, dir).is_some()).max_by_key(|p| p.len());
    match inside {
        Some(p) => Some((p.clone(), chain(p, dir).unwrap_or_default())),
        None => {
            let steps = match disks {
                Some(d) => chain_in_disks(d, dir)?,
                None => chain(COMPUTER, dir)?,
            };
            Some((COMPUTER.to_string(), steps))
        }
    }
}

/// 폴더 path의 하위 폴더를 읽는다 (맥·리눅스. 뒷줄에서 부른다). 네트워크 디스크는 손자를 미리 보지 않는다.
/// 맥에서는 미리 보지 않는 것이 더 있다 (no_peek): 펼치지도 않았는데 권한 창이 뜨거나 느린 디스크를 기다리지 않게 (펼치면 그때 읽는다)
#[cfg(not(windows))]
pub fn read_kids(path: &str) -> Kids {
    read_kids_skipping(path, &no_peek())
}

/// read_kids와 같고, skip에 든 폴더는 손자를 미리 보지 않는다 (모른다: 있다고 본다)
#[cfg(not(windows))]
fn read_kids_skipping(path: &str, skip: &[String]) -> Kids {
    let Ok(entries) = crate::listing::list_dir(path) else { return Kids::Failed };
    let mut kids = kids_from_entries(path, &entries);
    if !is_remote(path) {
        for k in kids.iter_mut().take(PEEK_MAX).filter(|k| !skip.iter().any(|s| same_path(s, &k.path))) {
            k.sub = peek_sub(&k.path);
        }
    }
    Kids::Ready(kids)
}

/// 손자를 미리 보지 않을 폴더들 (맥): 읽기 전에 맥이 접근을 묻는 폴더(데스크탑·문서·다운로드, iCloud Drive. 찾기 색인과 같은 목록)와
/// 다른 디스크가 붙은 자리(/Volumes/USB, 네트워크 디스크: 바깥 디스크도 접근을 묻고, 네트워크는 느릴 수 있다. 이 Mac 아래에 제 줄이 있다)
#[cfg(target_os = "macos")]
fn no_peek() -> Vec<String> {
    let mut out = std::env::var("HOME").map(|home| crate::search::default_scope(&home, true).1).unwrap_or_default();
    out.extend(crate::disks::mounts().into_iter().map(|m| m.on).filter(|on| on != "/"));
    out
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn no_peek() -> Vec<String> {
    Vec::new()
}

#[cfg(target_os = "macos")]
fn is_remote(path: &str) -> bool {
    crate::disks::on_network(path)
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn is_remote(_path: &str) -> bool {
    false
}

/// 폴더 안에 하위 폴더가 있는지: (숨기지 않은 것이 있는가, 숨긴 것까지 치면 있는가). 읽지 못하면 None (펼쳐 봐야 안다)
/// 링크는 미리 보지 않고 따라가지도 않는다: 가리키는 곳이 자동 마운트(맥의 /home)나 네트워크면 열 때 한참 멈춘다
#[cfg(not(windows))]
fn peek_sub(dir: &str) -> Option<(bool, bool)> {
    if std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return None;
    }
    let items = std::fs::read_dir(dir).ok()?;
    let (mut plain, mut any) = (false, false);
    for item in items.flatten() {
        let Ok(ft) = item.file_type() else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if !ft.is_dir() || is_package_dir(&name) {
            continue;
        }
        any = true;
        let hidden = name.starts_with('.') || std::fs::metadata(item.path()).is_ok_and(|m| crate::listing::finder_hidden(&m));
        if !hidden {
            plain = true;
            break;
        }
    }
    Some((plain, any))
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
        use crate::listing::Kind;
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

        let package = [Entry::from_str("Sakadu.app", Kind::Dir)];
        let kids = kids_from_entries(dir, &package);
        assert_eq!(kids.is_empty(), cfg!(target_os = "macos"));
        t.finish_read(dir, Kids::Ready(kids));
        assert!(!t.observe(dir, &package));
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

    /// 맥·리눅스 경로 ('/'): 늘 보이는 곳 아래, 붙은 디스크 아래 (가장 깊은 디스크), 숨긴 폴더로 가는 길
    /// 맥의 대소문자를 가리는 디스크: `A`와 `a`는 다른 폴더다 (펼침도 읽은 하위 폴더도 따로)
    #[cfg(not(windows))]
    #[test]
    fn unix_paths_keep_case() {
        let mut t = Tree::default();
        let disk = "/Volumes/Data";
        let kid = |p: &str, n: &str| Kid { name: n.into(), path: format!("{p}/{n}"), hidden: false, sub: Some((false, false)) };
        assert!(t.set_open(&root_key_of(disk), disk, true));
        t.finish_read(disk, Kids::Ready(vec![kid(disk, "A"), kid(disk, "a")]));
        let (big, small) = ("/Volumes/Data/A", "/Volumes/Data/a");
        assert!(t.set_open(&root_key_of(disk), big, true));
        t.finish_read(big, Kids::Ready(vec![kid(big, "큰")]));
        assert!(t.set_open(&root_key_of(disk), small, true));
        t.finish_read(small, Kids::Ready(vec![kid(small, "작은")]));
        let mut out = Vec::new();
        t.grow(disk, &[], false, None, &mut out);
        let paths: Vec<_> = out.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, [big, "/Volumes/Data/A/큰", small, "/Volumes/Data/a/작은"]);
        // 하나를 접어도 다른 하나는 펼친 채
        t.set_open(&root_key_of(disk), small, false);
        assert!(t.is_open(&root_key_of(disk), big) && !t.is_open(&root_key_of(disk), small));
        // 따라가기도 대소문자를 가린다: a 아래의 폴더는 A가 아니라 a를 펼친다
        assert_eq!(chain_in_disks(&[disk.to_string()], "/Volumes/Data/a/작은"), Some(vec![COMPUTER.to_string(), disk.to_string(), small.to_string()]));
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_paths_follow_the_deepest_disk() {
        let disks = vec!["/".to_string(), "/Volumes/백업".to_string()];
        assert_eq!(chain_in_disks(&disks, "/Users/me/문서").unwrap(), [COMPUTER, "/", "/Users", "/Users/me"]);
        assert_eq!(chain_in_disks(&disks, "/Volumes/백업/사진/2026").unwrap(), [COMPUTER, "/Volumes/백업", "/Volumes/백업/사진"]);
        assert_eq!(chain_in_disks(&disks, "/Volumes/백업").unwrap(), [COMPUTER], "디스크 자신은 내 PC만 펼친다");
        assert_eq!(chain_in_disks(&disks, "/").unwrap(), [COMPUTER]);
        assert_eq!(chain_in_disks(&["/Volumes/X".to_string()], "/Users/me"), None);
        assert_eq!(chain("/Users/me/Downloads", "/Users/me/Downloads/a/b").unwrap(), ["/Users/me/Downloads", "/Users/me/Downloads/a"]);

        let places = vec!["/Users/me".to_string(), "/Users/me/Downloads".to_string()];
        assert_eq!(follow_plan(&places, Some(&disks), "/Users/me/Downloads/a/b").unwrap(), ("/Users/me/Downloads".to_string(), vec!["/Users/me/Downloads".to_string(), "/Users/me/Downloads/a".to_string()]));
        assert_eq!(follow_plan(&places, Some(&disks), "/Users/me/Downloads").unwrap(), ("/Users/me/Downloads".to_string(), Vec::new()), "늘 보이는 곳 자신");
        assert_eq!(follow_plan(&places, Some(&disks), "/Applications").unwrap().0, COMPUTER);
        assert_eq!(follow_plan(&places, Some(&[]), "/Applications"), None);

        let mut t = Tree::default();
        let read = t.open_along(COMPUTER, &chain_in_disks(&disks, "/Users/me/.h").unwrap());
        assert_eq!(read, ["/", "/Users", "/Users/me"], "내 PC 자신은 읽지 않는다");
        assert!(t.open_along(COMPUTER, &["/".to_string()]).is_empty(), "펼친 것은 다시 읽지 않는다");
        assert!(t.is_reading("/Users") && !t.is_reading("/users"), "맥·리눅스 경로는 대소문자를 가린다");
        t.finish_read("/", Kids::Ready(vec![kid("/", "Users", false, None)]));
        t.finish_read("/Users", Kids::Ready(vec![kid("/Users", "me", false, None)]));
        t.finish_read("/Users/me", Kids::Ready(vec![kid("/Users/me", ".h", true, Some((true, true))), kid("/Users/me", "문서", false, Some((false, false)))]));
        let drives = [("Macintosh HD".to_string(), "/".to_string(), 0)];
        let mut out = Vec::new();
        t.grow(COMPUTER, &drives, false, Some("/Users/me/.h/x"), &mut out);
        assert_eq!(names(&out), ["  Macintosh HD", "    Users", "      me", "        .h", "        문서"]);
        let mut out = Vec::new();
        t.grow(COMPUTER, &drives, false, None, &mut out);
        assert_eq!(names(&out), ["  Macintosh HD", "    Users", "      me", "        문서"], "숨긴 폴더는 지금 보는 폴더로 가는 길일 때만");
    }

    /// 실제 폴더를 읽는다: 폴더만, 이름 차례, 숨긴 것 표시, 손자 미리 보기, 맥은 앱 같은 패키지를 뺀다
    #[cfg(not(windows))]
    #[test]
    fn read_kids_lists_folders_with_a_peek() {
        let root = std::env::temp_dir().join(format!("sakadu-side-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["b10", "b2/c", "b2/.d", ".h/e", "빈", "앱.app/Contents"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("file.txt"), "x").unwrap();
        std::fs::write(root.join("빈/file.txt"), "x").unwrap();
        // 폴더를 가리키는 링크: 목록처럼 폴더로 보이지만 미리 보지 않는다 (모른다), 링크만 든 폴더는 하위 폴더가 없는 것으로 본다
        std::os::unix::fs::symlink(root.join("b2"), root.join("링크")).unwrap();
        std::os::unix::fs::symlink(root.join("b2"), root.join("b10/링크")).unwrap();
        let path = root.to_string_lossy().into_owned();
        let Kids::Ready(kids) = read_kids(&path) else { panic!("읽지 못함") };
        let got: Vec<(String, bool, Option<(bool, bool)>)> = kids.iter().map(|k| (k.name.clone(), k.hidden, k.sub)).collect();
        let mut want = vec![(".h".to_string(), true, Some((true, true))), ("b2".to_string(), false, Some((true, true))), ("b10".to_string(), false, Some((false, false))), ("링크".to_string(), false, None), ("빈".to_string(), false, Some((false, false)))];
        if !cfg!(target_os = "macos") {
            want.push(("앱.app".to_string(), false, Some((true, true))));
        }
        assert_eq!(got, want);
        assert_eq!(kids[1].path, format!("{path}/b2"));
        // 미리 보지 않을 폴더(접근을 묻는 폴더, 다른 디스크)는 모른다로 둔다
        let Kids::Ready(kids) = read_kids_skipping(&path, &[format!("{path}/b2")]) else { panic!("읽지 못함") };
        assert_eq!(kids.iter().map(|k| k.sub).collect::<Vec<_>>()[..3], [Some((true, true)), None, Some((false, false))]);
        assert!(matches!(read_kids(&format!("{path}/없음")), Kids::Failed));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
