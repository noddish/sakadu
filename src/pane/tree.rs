//! 트리 보기 (#150): 목록에서 폴더를 그 자리에서 펼쳐 하위 항목을 들여 써 보인다.
//!
//! 펼친 하위 항목도 Tab::entries에 함께 둔다 (보는 폴더의 항목 뒤에). 하위 항목은 depth가 1 이상이고 target에 전체 경로가 있어,
//! 고르기·복사·이름 바꾸기·미리 보기처럼 경로를 쓰는 곳(Tab::path_of)이 그대로 하위 항목에도 된다.
//!
//! 규칙
//! - 하위 항목은 늘 부모 바로 아래에, 같은 단계끼리만 정렬한다 (pane::order, 묶지 않고).
//! - 분류 묶음과 따라오는 고정 묶음은 맨 위 단계만 나눈다. 하위 항목은 부모의 묶음 안에 따라간다 (group::sections, pinned).
//! - 펼친 하위 폴더에 고정해 둔 항목(folder-tops.txt의 그 폴더 줄)은 그 단계 맨 위로 온다 (#180, Tab::set_sub_tops).
//!   따라오는 고정 묶음에는 들지 않는다. 맥 앱은 고정을 넣지 않아 하위 항목이 고정으로 보이지 않는다.
//! - 걸러 보기는 하위 항목까지 거른다. 맞는 하위 항목이 있으면 그 위의 폴더들은 맞지 않아도 남는다.
//! - 펼친 것은 다른 보기로 바꿔도 남는다 (Tab::tree가 꺼 있으면 하위 항목을 보이지 않을 뿐).

use super::{Location, Tab, order};
use crate::group::Grouping;
use crate::listing::Entry;
use crate::util;
use std::collections::{HashMap, HashSet};

/// 트리 보기의 한 줄: 그리는 쪽이 들여쓰기와 가지 선을 그릴 때 쓴다
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeRow {
    /// 0은 보는 폴더의 항목
    pub depth: u8,
    /// 같은 부모 아래 마지막 줄 (가지 선이 └로 끝난다)
    pub last: bool,
    /// 위 단계의 세로 선: j번째 비트가 켜 있으면 j열에 │를 그린다 (그 단계의 조상 뒤에 형제가 더 있다)
    pub rails: u32,
    /// 펼친 폴더
    pub open: bool,
}

/// Windows는 대소문자를 가리지 않는다. 맥·리눅스의 같은 폴더 안에는 A와 a가 함께 있을 수 있다.
pub fn key(path: &str) -> String {
    if util::sep_of(path) == '/' { path.to_string() } else { path.to_lowercase() }
}

impl Tab {
    /// 트리를 쓸 수 있는 곳인지: 디스크의 폴더 (내 PC·시작 화면은 아니다)
    pub fn tree_on(&self) -> bool {
        self.tree && matches!(self.loc, Location::Dir(_))
    }

    /// 그 폴더를 펼쳐 두었는지
    pub fn is_expanded(&self, path: &str) -> bool {
        self.expanded.contains_key(&key(path))
    }

    /// 펼친 폴더들의 전체 경로 (하위 목록을 다시 읽을 때 쓴다). 위 단계부터
    pub fn expanded_dirs(&self) -> Vec<String> {
        let mut v: Vec<String> = self.expanded.values().cloned().collect();
        v.sort_by_cached_key(|p| (p.matches(['\\', '/']).count(), key(p)));
        v
    }

    /// 폴더를 펼친다. 새로 펼쳤으면 true: 부른 쪽이 그 폴더를 읽어 set_children으로 넣는다
    pub fn expand(&mut self, path: &str) -> bool {
        let k = key(path);
        if self.expanded.contains_key(&k) {
            return false;
        }
        self.expanded.insert(k, path.to_string());
        self.relayout();
        true
    }

    /// 폴더를 접는다: 그 안에서 펼쳐 둔 것과 읽어 둔 하위 항목도 함께 버린다. 접었으면 true
    pub fn collapse(&mut self, path: &str) -> bool {
        let k = key(path);
        if self.expanded.remove(&k).is_none() {
            return false;
        }
        let under = |p: &str| match util::sep_of(path) {
            '/' => p.strip_prefix(path.trim_end_matches('/')).is_some_and(|r| r.starts_with('/')),
            sep => util::rest_under(p, path, sep).is_some_and(|r| !r.is_empty()),
        };
        self.expanded.retain(|_, p| !under(p));
        self.tree_loaded.retain(|l| l != &k && !under(l));
        let keep_cursor = self.cursor_path();
        let before = self.entries.len();
        self.entries.retain(|e| e.depth == 0 || !e.target.as_deref().is_some_and(under));
        if self.entries.len() != before {
            self.rev += 1;
        }
        self.relayout();
        // 커서가 접힌 하위 항목에 있었으면 접은 폴더로 (탐색기 트리와 같다)
        let at = keep_cursor.and_then(|c| self.view_index_of(&c)).or_else(|| self.view_index_of(path));
        if let Some(vi) = at {
            self.cursor = vi;
            self.anchor = vi;
        }
        true
    }

    /// 폴더의 바로 아래 항목들이 놓일 단계. 다른 곳에서 가져온 Link 구역은 펼치지 않는다.
    fn child_depth(&self, k: &str) -> Option<u8> {
        self.entries.iter().find(|e| e.zone == 0 && e.is_dir() && self.path_key(e).as_deref() == Some(k)).map(|e| e.depth.saturating_add(1))
    }

    fn append_children(&mut self, dir: &str, depth: u8, kids: impl Iterator<Item = Entry>, picked: &HashSet<String>) {
        // 그 폴더에 고정한 이름 (#180). 맥 앱은 넣지 않는다: 하위 목록이 제 고정을 지니고 와도 여기서 끈다
        let tops = self.sub_tops.get(&key(dir));
        for mut e in kids {
            let name = e.name_string();
            let path = util::join(dir, &name);
            e.selected = !picked.is_empty() && picked.contains(&key(&path));
            e.top = tops.is_some_and(|t| t.contains(&super::top_key(&name)));
            e.target = Some(path.into());
            e.depth = depth;
            self.entries.push(e);
        }
        self.rev += 1;
        self.tree_loaded.insert(key(dir));
    }

    /// 맥은 목록을 새로 만들 때 이미 읽은 폴더를 부모부터 차례로 넣는다. 한 번에 펴고 채워 다시 정렬은 한 번만 한다.
    /// 접거나 새로 고치면 뿌리부터 다시 만들므로 이미 펼친 곳은 건드리지 않는다.
    pub fn expand_loaded(&mut self, dir: &str, children: &[Entry], arrange: super::Arrange) -> bool {
        if self.in_archive || self.loc.dir().is_none() || self.is_expanded(dir) {
            return false;
        }
        let k = key(dir);
        let Some(depth @ 1..=32) = self.child_depth(&k) else { return false };
        self.tree = true;
        self.expanded.insert(k, dir.to_string());
        let kids = children.iter().filter(|e| e.depth == 0 && e.zone == 0).cloned();
        self.append_children(dir, depth, kids, &HashSet::new());
        self.rebuild_view(arrange, self.shown_hidden);
        true
    }

    /// 펼친 폴더 dir을 읽은 하위 항목으로 채운다 (예전 하위 항목은 바꾼다). 그사이 접었거나 폴더가 목록에 없으면 버리고 false.
    /// 같은 이름의 하위 항목은 고른 것을 그대로 둔다 (폴더 감시로 다시 읽어도 고른 것이 풀리지 않게)
    pub fn set_children(&mut self, dir: &str, kids: Vec<Entry>) -> bool {
        let k = key(dir);
        if !self.expanded.contains_key(&k) {
            return false;
        }
        let Some(depth) = self.child_depth(&k) else {
            return false;
        };
        let cursor = self.cursor_path();
        let anchor = self.entry_at(self.anchor).and_then(|e| self.path_of(e));
        let is_kid = |e: &Entry| e.depth > 0 && e.target.as_deref().and_then(util::parent).is_some_and(|p| key(&p) == k);
        let picked: HashSet<String> = self.entries.iter().filter(|e| e.selected && is_kid(e)).filter_map(|e| e.target.as_deref().map(key)).collect();
        self.entries.retain(|e| !is_kid(e));
        self.append_children(dir, depth, kids.into_iter(), &picked);
        self.prune();
        self.relayout();
        if let Some(vi) = cursor.and_then(|c| self.view_index_of(&c)) {
            self.cursor = vi;
        }
        self.anchor = anchor.and_then(|a| self.view_index_of(&a)).unwrap_or(self.cursor);
        if let Some(vi) = self.select_later.as_deref().and_then(|p| self.view_index_of(p)) {
            self.select_later = None;
            self.select_only(vi);
        }
        true
    }

    /// 그 경로의 줄 (보이는 순서). 트리 보기의 하위 항목도 찾는다
    pub fn row_of_path(&self, path: &str) -> Option<usize> {
        self.view_index_of(path)
    }

    /// 읽어야 할 펼친 폴더 (위 단계부터): 목록에 보이는 폴더 가운데 아직 읽지 않은 것. all이면 읽은 것도 (다시 읽기)
    pub fn tree_to_read(&self, all: bool) -> Vec<String> {
        let present = self.present_dirs();
        self.expanded_dirs().into_iter().filter(|d| {
            let k = key(d);
            present.contains(&k) && (all || !self.tree_loaded.contains(&k))
        }).collect()
    }

    fn present_dirs(&self) -> HashSet<String> {
        if self.expanded.is_empty() {
            return HashSet::new();
        }
        self.entries.iter().filter(|e| e.is_dir()).filter_map(|e| self.path_key(e)).collect()
    }

    /// 펼친 폴더마다 고정한 이름을 넣는다 (tree::key(폴더) → top_key 꼴, #180). 바뀌었으면 true: 부른 쪽이 rebuild_view를 부른다
    pub fn set_sub_tops(&mut self, tops: HashMap<String, HashSet<String>>) -> bool {
        if self.sub_tops == tops {
            return false;
        }
        self.sub_tops = tops;
        self.mark_tops();
        true
    }

    /// path가 이 탭에 펼쳐 읽어 둔 폴더의 하위 항목이면 그 폴더의 전체 경로 (트리 보기가 켜 있을 때만).
    /// 하위 항목을 고정할 때 어느 폴더에 적을지 정한다 (#180)
    pub fn open_dir_of(&self, path: &str) -> Option<String> {
        if !self.tree_on() || self.in_archive {
            return None;
        }
        let k = key(&util::parent(path)?);
        if !self.tree_loaded.contains(&k) {
            return None;
        }
        self.expanded.get(&k).cloned()
    }

    /// 펼쳐 읽어 둔 폴더 dir에 지금 있는 이름들 (top_key 꼴, 숨김 항목도). 아직 읽지 않았으면 None.
    /// 그 폴더의 고정을 바꿀 때 없어진 이름을 치우는 데 쓴다 (tops::Tops::change의 present)
    pub fn children_names(&self, dir: &str) -> Option<HashSet<String>> {
        let k = key(dir);
        if !self.tree_loaded.contains(&k) {
            return None;
        }
        let names = self
            .entries
            .iter()
            .filter(|e| e.depth > 0 && e.zone == 0 && e.target.as_deref().and_then(util::parent).is_some_and(|p| key(&p) == k))
            .map(|e| super::top_key(&e.name_string()))
            .collect();
        Some(names)
    }

    /// 고른 것(없으면 커서 항목)에 펼친 하위 항목이 있는지: 하위 항목은 맨 위에 고정하지 않는다
    pub fn picks_children(&self) -> bool {
        let mut picked = self.selected_iter().peekable();
        if picked.peek().is_none() {
            return self.cursor_entry().is_some_and(|e| e.depth > 0);
        }
        picked.any(|e| e.depth > 0)
    }

    /// 보이는 줄 vi의 부모 폴더 줄 (맨 위 단계면 None). 트리 보기에서 ←로 부모에 갈 때 쓴다
    pub fn tree_parent(&self, vi: usize) -> Option<usize> {
        let depth = self.entry_at(vi)?.depth;
        if depth == 0 {
            return None;
        }
        (0..vi).rev().find(|&j| self.entry_at(j).is_some_and(|e| e.depth < depth))
    }

    /// 지금 폴더에서 펼쳐 둔 것을 기억한다 (다른 폴더로 가기 전에 부른다)
    pub fn remember_tree(&mut self) {
        let Some(dir) = self.loc.dir().map(key) else { return };
        if self.expanded.is_empty() {
            self.tree_memory.remove(&dir);
        } else {
            self.tree_memory.insert(dir, self.expanded_dirs());
        }
    }

    /// 지금 폴더에서 기억해 둔 펼친 것을 되살린다 (다른 폴더에 온 뒤에 부른다). 하위 항목은 부른 쪽이 다시 읽는다
    pub fn recall_tree(&mut self) {
        self.expanded.clear();
        self.tree_loaded.clear();
        let Some(dir) = self.loc.dir().map(key) else { return };
        if let Some(paths) = self.tree_memory.get(&dir) {
            self.expanded = paths.iter().map(|p| (key(p), p.clone())).collect();
        }
    }

    fn cursor_path(&self) -> Option<String> {
        self.cursor_entry().and_then(|e| self.path_of(e))
    }

    /// 같은 설정으로 다시 늘어놓는다
    fn relayout(&mut self) {
        let (arranged, hidden) = (self.arranged, self.shown_hidden);
        self.rebuild_view(arranged, hidden);
    }

    /// 목록에 없는 폴더의 펼침과, 부모가 목록에 없거나 접힌 하위 항목을 버린다 (지워진 폴더, 다시 읽은 목록)
    pub(super) fn prune(&mut self) {
        loop {
            let present = self.present_dirs();
            let before = (self.expanded.len(), self.entries.len());
            // 부모의 하위 목록을 아직 읽지 않은 펼친 폴더는 그대로 둔다 (되살린 깊은 펼침은 위에서부터 차례로 읽는다)
            let here = self.loc.dir().map(key);
            let (loaded, open) = (&self.tree_loaded, &self.expanded);
            let read = |k: &str| match util::parent(k) {
                Some(p) if Some(&p) == here.as_ref() => true,
                Some(p) => !open.contains_key(&p) || loaded.contains(&p),
                None => true,
            };
            // 부모도 이번에 사라지는지와 무관하게, 걸러 내기 전의 펼침 상태로 판정한다
            let gone: Vec<_> = open.keys().filter(|k| !present.contains(*k) && read(k)).cloned().collect();
            for k in gone {
                self.expanded.remove(&k);
            }
            let expanded = &self.expanded;
            self.tree_loaded.retain(|k| expanded.contains_key(k));
            self.entries.retain(|e| e.depth == 0 || e.target.as_deref().and_then(util::parent).is_some_and(|p| expanded.contains_key(&key(&p))));
            if (self.expanded.len(), self.entries.len()) == before {
                break;
            }
            self.rev += 1;
        }
    }
}

/// 하위 항목 e가 그 부모 폴더에 고정돼 있는지 (subs: Tab::sub_tops)
pub(super) fn sub_top(subs: &HashMap<String, HashSet<String>>, e: &Entry) -> bool {
    let Some(parent) = e.target.as_deref().and_then(util::parent) else { return false };
    subs.get(&key(&parent)).is_some_and(|t| t.contains(&super::top_key(&e.name_string())))
}

/// 고른 경로에서 함께 고른 폴더 안의 것을 뺀다: 폴더와 그 안의 항목을 함께 지우거나 옮기면 폴더가 먼저 가고 안의 것은 없다고 실패한다.
/// 폴더째 가니 안의 것도 함께 간다 (트리 보기에서 부모와 하위 항목을 함께 골랐을 때)
pub fn outermost(paths: Vec<String>) -> Vec<String> {
    if paths.len() < 2 {
        return paths;
    }
    // 경로마다 위 폴더들을 따라 올라가며 고른 것 가운데 있는지 본다. 두 경로씩 견주면 2000개에 7초 걸렸다 (#190).
    // 트리와 같은 규칙으로 견주되 끝의 구분자는 뗀다.
    // 자기 자신 안에는 들지 않는다: 'C:\'처럼 끝에 구분자가 있는 경로의 위 폴더는 끝의 구분자만 뗀 자기 자신이다
    // (예전에는 이것을 안에 든 것으로 보아, 내 PC에서 드라이브를 둘 이상 고르면 모두 빠졌다)
    let key = |p: &str| key(p.trim_end_matches(util::sep_of(p)));
    let picked: HashSet<String> = paths.iter().map(|p| key(p)).collect();
    paths
        .into_iter()
        .filter(|p| {
            let me = key(p);
            let mut up = util::parent(p);
            while let Some(d) = up {
                let k = key(&d);
                if k != me && picked.contains(&k) {
                    return false;
                }
                up = util::parent(&d);
            }
            true
        })
        .collect()
}

/// 트리로 늘어놓을 재료: 펼친 폴더마다 보일 하위 항목, 걸러 보기에 맞는 것을 품은 폴더
pub(super) struct Plan {
    /// 부모 폴더(key) → 보일 하위 항목 (아직 정렬 전)
    kids: HashMap<String, Vec<u32>>,
    /// 걸러 보기에 맞는 하위 항목을 품은 펼친 폴더 (key). 이 폴더는 이름이 맞지 않아도 남는다
    holds_match: HashSet<String>,
}

impl Plan {
    /// shows: 숨김 설정으로 보일 수 있는 항목인지
    pub(super) fn new(entries: &[Entry], expanded: &HashMap<String, String>, needle: &str, shows: impl Fn(&Entry) -> bool) -> Plan {
        let parent_key = |e: &Entry| e.target.as_deref().and_then(util::parent).map(|p| key(&p));
        let mut cands: Vec<(u32, String)> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.depth > 0 && shows(e))
            .filter_map(|(i, e)| parent_key(e).filter(|p| expanded.contains_key(p)).map(|p| (i as u32, p)))
            .collect();
        let mut holds_match = HashSet::new();
        let mut kids: HashMap<String, Vec<u32>> = HashMap::new();
        if needle.is_empty() {
            for (i, p) in cands {
                kids.entry(p).or_default().push(i);
            }
            return Plan { kids, holds_match };
        }
        // 깊은 것부터: 하위 항목이 맞으면 그 부모가 남고, 남은 부모가 다시 그 위를 남긴다
        cands.sort_by_key(|(i, _)| std::cmp::Reverse(entries[*i as usize].depth));
        for (i, p) in cands {
            let e = &entries[i as usize];
            let kept = e.matches_filter(needle) || e.target.as_deref().is_some_and(|path| holds_match.contains(&key(path)));
            if kept {
                holds_match.insert(p.clone());
                kids.entry(p).or_default().push(i);
            }
        }
        Plan { kids, holds_match }
    }

    pub(super) fn holds_match(&self, path: &str) -> bool {
        self.holds_match.contains(&key(path))
    }

    /// 맨 위 단계(top, 이미 늘어놓은 것) 사이사이에 펼친 폴더의 하위 항목을 넣는다. (보이는 줄, 줄마다 TreeRow)
    pub(super) fn flatten(mut self, tab: &Tab, top: &[u32], arrange: super::Arrange) -> (Vec<u32>, Vec<TreeRow>) {
        let mut view = Vec::with_capacity(top.len());
        let mut rows = Vec::with_capacity(top.len());
        let none = Grouping::none();
        // (항목, 단계, 마지막, 위 단계의 세로 선)
        let mut stack: Vec<(u32, u8, bool, u32)> = top.iter().rev().map(|&i| (i, 0, false, 0)).collect();
        while let Some((i, depth, last, rails)) = stack.pop() {
            let e = &tab.entries[i as usize];
            // 공유 구역(#145)의 폴더는 펼치지 않는다 (구역은 한 단계만)
            let path = if e.is_dir() && e.zone == 0 { tab.path_key(e) } else { None };
            let open = path.as_ref().is_some_and(|k| tab.expanded.contains_key(k));
            view.push(i);
            rows.push(TreeRow { depth, last, rails, open });
            let Some(kids) = path.filter(|_| open).and_then(|k| self.kids.get_mut(&k)) else { continue };
            kids.sort_by(|&a, &b| order(&tab.entries[a as usize], &tab.entries[b as usize], arrange, &none));
            // 이 줄 아래의 줄들: 이 줄 뒤에 형제가 더 있으면 이 줄의 열에 세로 선이 이어진다
            let child_rails = if depth == 0 || last || depth > 32 { rails } else { rails | 1 << (depth - 1) };
            let n = kids.len();
            for (k, &c) in kids.iter().enumerate().rev() {
                stack.push((c, depth.saturating_add(1), k + 1 == n, child_rails));
            }
        }
        (view, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{ATTR_HIDDEN, Kind};
    use crate::pane::{Arrange, OrderKey, Sort};

    fn kid(name: &str, k: Kind) -> Entry {
        Entry::from_str(name, k)
    }

    /// C:\t 에 a(폴더), b(폴더), z.txt. 트리 보기 켬
    fn tab() -> Tab {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tree = true;
        t.set_entries(vec![kid("z.txt", Kind::File), kid("b", Kind::Dir), kid("a", Kind::Dir)], Sort::default(), false);
        t
    }

    fn lines(t: &Tab) -> Vec<String> {
        t.view
            .iter()
            .zip(&t.tree_rows)
            .map(|(&i, r)| format!("{}{}", "  ".repeat(r.depth as usize), t.entries[i as usize].name_string()))
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn loaded_subtrees_keep_their_own_paths_through_filter_and_collapse() {
        let mut t = Tab::new(1, Location::Dir("/test".into()));
        let a = Arrange::default();
        t.set_entries(vec![kid("A", Kind::Dir), kid("a", Kind::Dir), kid("same", Kind::File)], a, true);
        for dir in ["/test/A", "/test/a"] {
            assert!(t.expand_loaded(dir, &[kid("sub", Kind::Dir), kid("same", Kind::File)], a));
            assert!(t.expand_loaded(&format!("{dir}/sub"), &[kid("deep", Kind::File)], a));
        }
        assert_ne!(t.row_of_path("/test/a/same"), t.row_of_path("/test/A/same"));
        assert!(t.row_of_path("/test/same").is_some());
        assert_eq!(t.view.len(), 9);
        t.filter = "deep".into();
        t.rebuild_view(a, true);
        assert_eq!(t.view.len(), 6);
        assert!(t.collapse("/test/A"));
        assert_eq!(lines(&t), ["a", "  sub", "    deep"]);
        assert_eq!(t.row_of_path("/test/a/sub/deep"), Some(2));
        assert!(!t.is_expanded("/test/A/sub") && t.is_expanded("/test/a/sub"));
        assert_eq!(outermost(vec!["/test/A".into(), "/test/A/same".into(), "/test/a/same".into()]), ["/test/A", "/test/a/same"]);
    }

    #[cfg(unix)]
    #[test]
    fn loaded_children_need_a_real_parent_and_stop_at_depth_32() {
        let mut t = Tab::new(1, Location::Dir("/test".into()));
        let a = Arrange::default();
        t.set_entries(vec![kid("d", Kind::Dir), kid("f", Kind::File)], a, true);
        for path in ["/test/f", "/test/D", "/test/d/d"] {
            assert!(!t.expand_loaded(path, &[], a));
        }
        t.in_archive = true;
        assert!(!t.expand_loaded("/test/d", &[], a));
        t.in_archive = false;
        let mut path = String::from("/test/d");
        for _ in 0..32 {
            assert!(t.expand_loaded(&path, &[kid("d", Kind::Dir)], a));
            assert!(!t.expand_loaded(&path, &[], a));
            path.push_str("/d");
        }
        assert!(!t.expand_loaded(&path, &[], a));
        assert_eq!(t.tree_rows[32].depth, 32);
        assert!(!t.tree_rows[32].open);
    }

    #[test]
    fn expanded_children_sit_right_under_their_parent_sorted_among_themselves() {
        let mut t = tab();
        assert!(t.expand("C:\\t\\a"));
        assert!(!t.expand("C:\\T\\A"), "already open, case ignored");
        assert_eq!(lines(&t), ["a", "b", "z.txt"], "nothing to show until the listing arrives");
        assert!(t.set_children("C:\\t\\a", vec![kid("2.txt", Kind::File), kid("10.txt", Kind::File), kid("sub", Kind::Dir)]));
        assert_eq!(lines(&t), ["a", "  sub", "  2.txt", "  10.txt", "b", "z.txt"]);
        let i = t.view[1] as usize;
        assert_eq!(t.path_of(&t.entries[i]).as_deref(), Some("C:\\t\\a\\sub"));
        assert!(t.tree_rows[0].open && !t.tree_rows[4].open);
        // 이름 내림차순: 같은 단계끼리만 뒤집힌다 (폴더 먼저는 그대로)
        t.rebuild_view(Sort { key: crate::pane::SortKey::Name, desc: true }, false);
        assert_eq!(lines(&t), ["b", "a", "  sub", "  10.txt", "  2.txt", "z.txt"]);
    }

    #[test]
    fn branch_lines_know_last_rows_and_continuing_rails() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("s", Kind::Dir), kid("f.txt", Kind::File)]);
        t.expand("C:\\t\\a\\s");
        t.set_children("C:\\t\\a\\s", vec![kid("deep.txt", Kind::File)]);
        assert_eq!(lines(&t), ["a", "  s", "    deep.txt", "  f.txt", "b", "z.txt"]);
        let r = &t.tree_rows;
        assert_eq!((r[1].depth, r[1].last, r[1].rails), (1, false, 0));
        // s 뒤에 f.txt가 있으니 deep.txt 줄에는 1단계 열(0)의 세로 선이 이어진다
        assert_eq!((r[2].depth, r[2].last, r[2].rails), (2, true, 0b1));
        assert_eq!((r[3].depth, r[3].last), (1, true));
        assert_eq!(t.tree_parent(2), Some(1));
        assert_eq!(t.tree_parent(1), Some(0));
        assert_eq!(t.tree_parent(0), None);
    }

    #[test]
    fn other_views_hide_children_but_keep_them_open() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("x.txt", Kind::File)]);
        t.select_all();
        t.tree = false;
        t.rebuild_view(Sort::default(), false);
        assert_eq!(t.view.len(), 3);
        assert!(t.tree_rows.is_empty());
        assert_eq!(t.selection_stats().0, 3, "hidden children are unselected so nothing unseen gets deleted");
        t.tree = true;
        t.rebuild_view(Sort::default(), false);
        assert_eq!(lines(&t), ["a", "  x.txt", "b", "z.txt"]);
    }

    #[test]
    fn collapse_drops_nested_state_and_moves_the_cursor_to_the_folder() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("s", Kind::Dir)]);
        t.expand("C:\\t\\a\\s");
        t.set_children("C:\\t\\a\\s", vec![kid("deep.txt", Kind::File)]);
        t.select_only(2);
        assert!(t.collapse("C:\\t\\a"));
        assert_eq!(lines(&t), ["a", "b", "z.txt"]);
        assert_eq!(t.cursor, 0);
        assert!(t.expanded.is_empty() && t.entries.len() == 3);
        assert!(!t.collapse("C:\\t\\a"));
    }

    #[test]
    fn filter_keeps_folders_on_the_way_to_a_match() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("s", Kind::Dir), kid("note.txt", Kind::File)]);
        t.expand("C:\\t\\a\\s");
        t.set_children("C:\\t\\a\\s", vec![kid("보고서.docx", Kind::File), kid("x.txt", Kind::File)]);
        t.filter = "보고".into();
        t.rebuild_view(Sort::default(), false);
        assert_eq!(lines(&t), ["a", "  s", "    보고서.docx"]);
        t.filter = "z".into();
        t.rebuild_view(Sort::default(), false);
        assert_eq!(lines(&t), ["z.txt"]);
    }

    #[test]
    fn hidden_children_follow_the_hidden_setting() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        let mut h = kid(".secret", Kind::File);
        h.attrs = ATTR_HIDDEN;
        t.set_children("C:\\t\\a", vec![h, kid("open.txt", Kind::File)]);
        assert_eq!(lines(&t), ["a", "  open.txt", "b", "z.txt"]);
        t.rebuild_view(Sort::default(), true);
        assert_eq!(lines(&t), ["a", "  .secret", "  open.txt", "b", "z.txt"]);
    }

    #[test]
    fn groups_and_pins_carry_children_with_their_parent() {
        let mut t = tab();
        t.set_tops(["b".to_string()].into_iter().collect());
        t.expand("C:\\t\\b");
        t.set_children("C:\\t\\b", vec![kid("k1.txt", Kind::File), kid("k2.txt", Kind::File)]);
        let by_type = Arrange { key: OrderKey::Name, desc: false, group: crate::group::GroupKey::Type };
        t.rebuild_view(by_type, false);
        assert_eq!(lines(&t), ["b", "  k1.txt", "  k2.txt", "a", "z.txt"]);
        assert_eq!(t.pinned(), 3, "the pinned block includes the pinned folder's open children");
        let secs: Vec<(usize, usize)> = t.sections.iter().map(|s| (s.start, s.len)).collect();
        assert_eq!(secs, [(0, 3), (3, 1), (4, 1)], "pinned (with children), folders, files");
        assert!(t.entries.iter().filter(|e| e.depth > 0).all(|e| !e.top), "children are pinned only by their own folder's pins (#180)");
    }

    /// #180: 펼친 하위 폴더에 고정한 항목은 그 단계 맨 위로 온다. 따라오는 고정 묶음은 맨 위 단계의 것 그대로다
    #[test]
    fn pins_of_an_open_folder_rise_within_its_level() {
        let mut t = tab();
        let subs = |names: &[&str]| -> HashMap<String, HashSet<String>> {
            [("c:\\t\\a".to_string(), names.iter().map(|n| crate::pane::top_key(n)).collect())].into_iter().collect()
        };
        assert!(t.set_sub_tops(subs(&["Z.TXT"])), "pins can arrive before the folder is read");
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("m.txt", Kind::File), kid("z.txt", Kind::File), kid("sub", Kind::Dir)]);
        assert_eq!(lines(&t), ["a", "  z.txt", "  sub", "  m.txt", "b", "z.txt"]);
        assert!(t.entries.iter().find(|e| e.target.as_deref() == Some("C:\\t\\a\\z.txt")).is_some_and(|e| e.top));
        assert!(!t.entries.iter().find(|e| e.depth == 0 && e.name_string() == "z.txt").is_some_and(|e| e.top), "same name one level up is not pinned");
        assert_eq!(t.pinned(), 0, "a pin inside an open folder does not make a sticky band");
        assert!(!t.set_sub_tops(subs(&["z.txt"])), "same pins, nothing to do");

        // 맨 위 단계에 고정이 있으면 묶음은 그것과 그 하위 항목까지다
        t.set_tops(["b".to_string()].into_iter().collect());
        t.rebuild_view(Sort::default(), false);
        assert_eq!(lines(&t), ["b", "a", "  z.txt", "  sub", "  m.txt", "z.txt"]);
        assert_eq!(t.pinned(), 1);

        // 분류를 켜도 하위 단계는 머리글 없이 고정한 것이 먼저다
        let by_type = Arrange { key: OrderKey::Name, desc: false, group: crate::group::GroupKey::Type };
        t.rebuild_view(by_type, false);
        assert_eq!(lines(&t), ["b", "a", "  z.txt", "  sub", "  m.txt", "z.txt"]);
        let secs: Vec<(usize, usize)> = t.sections.iter().map(|s| (s.start, s.len)).collect();
        assert_eq!(secs, [(0, 1), (1, 4), (5, 1)], "pinned, folders (with a's children), files");

        // 풀면 제자리로. 다시 읽어도(폴더 감시) 고정이 남는다
        t.set_tops(HashSet::new());
        t.set_sub_tops(subs(&["m.txt"]));
        t.rebuild_view(Sort::default(), false);
        assert_eq!(lines(&t), ["a", "  m.txt", "  sub", "  z.txt", "b", "z.txt"]);
        t.set_children("C:\\t\\a", vec![kid("m.txt", Kind::File), kid("z.txt", Kind::File)]);
        assert_eq!(lines(&t), ["a", "  m.txt", "  z.txt", "b", "z.txt"]);

        // 걸러 보기에도 고정 순서 그대로, 접었다 다시 펴도 그대로
        t.filter = "txt".into();
        t.rebuild_view(Sort::default(), false);
        assert_eq!(lines(&t), ["a", "  m.txt", "  z.txt", "z.txt"]);
        t.filter.clear();
        t.collapse("C:\\t\\a");
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("z.txt", Kind::File), kid("m.txt", Kind::File)]);
        assert_eq!(lines(&t), ["a", "  m.txt", "  z.txt", "b", "z.txt"]);
        t.set_sub_tops(HashMap::new());
        t.rebuild_view(Sort::default(), false);
        assert!(t.entries.iter().all(|e| !e.top));
    }

    /// #180: 고정할 폴더와 그 폴더에 있는 이름 (읽어 둔 펼친 폴더만)
    #[test]
    fn open_folder_of_a_child_and_its_names() {
        let mut t = tab();
        assert_eq!(t.open_dir_of("C:\\t\\a\\x.txt"), None);
        t.expand("C:\\t\\a");
        assert_eq!(t.open_dir_of("C:\\t\\a\\x.txt"), None, "not read yet");
        assert_eq!(t.children_names("C:\\t\\a"), None);
        let mut h = kid(".h", Kind::File);
        h.attrs = ATTR_HIDDEN;
        t.set_children("C:\\t\\a", vec![kid("X.txt", Kind::File), h]);
        assert_eq!(t.open_dir_of("C:\\T\\A\\x.txt").as_deref(), Some("C:\\t\\a"));
        assert_eq!(t.open_dir_of("C:\\t\\z.txt"), None, "the shown folder's own items are not children");
        let names = t.children_names("C:\\T\\a").unwrap();
        assert_eq!(names, [crate::pane::top_key("x.txt"), crate::pane::top_key(".h")].into_iter().collect(), "hidden names count as present");
        t.tree = false;
        assert_eq!(t.open_dir_of("C:\\t\\a\\X.txt"), None, "only in the tree view");
    }

    #[test]
    fn reloading_the_folder_keeps_open_children_and_drops_vanished_ones() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("x.txt", Kind::File)]);
        t.expand("C:\\t\\b");
        t.set_children("C:\\t\\b", vec![kid("y.txt", Kind::File)]);
        let i = t.view.iter().position(|&i| t.entries[i as usize].name_string() == "x.txt").unwrap();
        t.select_only(i);
        t.restore = Some(t.snapshot());
        // b가 지워진 채 다시 읽음
        t.set_entries(vec![kid("a", Kind::Dir), kid("z.txt", Kind::File)], Sort::default(), false);
        assert_eq!(lines(&t), ["a", "  x.txt", "z.txt"]);
        assert!(!t.is_expanded("C:\\t\\b"));
        assert_eq!(t.marked_paths(), ["C:\\t\\a\\x.txt"]);
        assert_eq!(t.cursor, 1);
        // 하위 목록을 다시 읽어도 고른 것은 그대로
        t.set_children("C:\\t\\a", vec![kid("x.txt", Kind::File), kid("new.txt", Kind::File)]);
        assert_eq!(t.marked_paths(), ["C:\\t\\a\\x.txt"]);
    }

    #[test]
    fn late_listing_for_a_collapsed_folder_is_ignored() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.collapse("C:\\t\\a");
        assert!(!t.set_children("C:\\t\\a", vec![kid("x.txt", Kind::File)]));
        assert_eq!(t.entries.len(), 3);
    }

    /// 다른 폴더에 갔다 돌아오면 깊이 펼친 것도 위에서부터 차례로 다시 읽는다
    #[test]
    fn coming_back_reopens_nested_folders_top_down() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("s", Kind::Dir)]);
        t.expand("C:\\t\\a\\s");
        t.set_children("C:\\t\\a\\s", vec![kid("deep.txt", Kind::File)]);
        t.nav_push(Location::Dir("C:\\other".into()));
        t.set_entries(vec![kid("o.txt", Kind::File)], Sort::default(), false);
        assert!(t.expanded.is_empty());
        assert!(t.nav_back());
        assert_eq!(t.loc, Location::Dir("C:\\t".into()));
        t.set_entries(vec![kid("a", Kind::Dir), kid("b", Kind::Dir)], Sort::default(), false);
        assert_eq!(t.tree_to_read(false), ["C:\\t\\a"], "the nested one waits for its parent");
        assert!(t.is_expanded("C:\\t\\a\\s"), "not dropped while its parent is unread");
        t.set_children("C:\\t\\a", vec![kid("s", Kind::Dir)]);
        assert_eq!(t.tree_to_read(false), ["C:\\t\\a\\s"]);
        assert_eq!(t.tree_to_read(true), ["C:\\t\\a", "C:\\t\\a\\s"]);
        t.set_children("C:\\t\\a\\s", vec![kid("deep.txt", Kind::File)]);
        assert_eq!(lines(&t), ["a", "  s", "    deep.txt", "b"]);
        assert!(t.tree_to_read(false).is_empty());
    }

    #[test]
    fn outermost_drops_items_inside_picked_folders() {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(outermost(v(&["C:\\t\\a", "C:\\t\\a\\x.txt", "C:\\t\\ab.txt", "C:\\T\\A\\s\\deep"])), v(&["C:\\t\\a", "C:\\t\\ab.txt"]));
        assert_eq!(outermost(v(&["C:\\t\\a\\x.txt"])), v(&["C:\\t\\a\\x.txt"]));
    }

    /// 두 경로씩 rest_under로 견주는 규칙과 결과가 같다: 대소문자·한글·뿌리·네트워크 경로·맥 경로·끝의 구분자, 순서와 겹친 것까지.
    /// 다만 자기 자신 안에는 들지 않는다 (예전에는 'C:\'가 자기 안에 든 것으로 보아 빠졌다)
    #[test]
    fn outermost_matches_the_pairwise_rule() {
        let pairwise = |paths: &[String]| -> Vec<String> {
            let trim = |p: &str| p.trim_end_matches(util::sep_of(p)).to_string();
            let inside = |p: &str, q: &str| util::rest_under(p, q, util::sep_of(q)).is_some_and(|r| !r.is_empty()) && !util::eq_path(&trim(p), &trim(q));
            paths.iter().filter(|p| !paths.iter().any(|q| inside(p, q))).cloned().collect()
        };
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let cases = [
            v(&["C:\\사진\\여행", "c:\\사진\\여행\\제주.jpg", "C:\\사진\\여행 2\\a.jpg", "C:\\사진\\여행.txt"]),
            v(&["C:\\", "C:\\t\\a", "D:\\x"]),
            v(&["\\\\nas\\공유\\문서", "\\\\NAS\\공유\\문서\\a.txt", "\\\\nas\\공유\\문서함\\b.txt"]),
            v(&["/Users/me/a", "/Users/me/a/b.txt", "/Users/me/ab", "/"]),
            v(&["C:\\t\\a\\", "C:\\t\\a\\x.txt", "C:\\t\\b", "C:\\t\\b\\"]),
            v(&["C:\\t\\a.txt", "C:\\t\\a.txt", "C:\\t\\b.txt"]),
            v(&["C:\\Ⱥ\\x", "C:\\ⱥ"]),
        ];
        for c in cases {
            assert_eq!(outermost(c.clone()), pairwise(&c), "{c:?}");
        }
        // 내 PC에서 드라이브를 둘 고르면 둘 다 남는다
        assert_eq!(outermost(v(&["C:\\", "D:\\"])), v(&["C:\\", "D:\\"]));
    }

    /// 많이 골라도 바로 끝난다 (두 경로씩 견주던 때는 2000개에 7초, 디버그 빌드 14초)
    #[test]
    fn outermost_handles_many_picks() {
        let mut paths: Vec<String> = (0..2000).map(|i| format!("E:\\사진\\2026 여행\\파일 {i:04}.jpg")).collect();
        paths.push("E:\\사진\\2026 여행\\폴더".into());
        paths.push("E:\\사진\\2026 여행\\폴더\\안.jpg".into());
        let t = std::time::Instant::now();
        let out = outermost(paths.clone());
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(out.len(), 2001);
        assert_eq!(out, paths[..2001]);
    }

    #[test]
    fn renamed_child_is_picked_when_its_folder_is_read_again() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("old.txt", Kind::File), kid("z.txt", Kind::File)]);
        t.select_later = Some("C:\\t\\a\\new.txt".into());
        t.set_children("C:\\t\\a", vec![kid("new.txt", Kind::File), kid("z.txt", Kind::File)]);
        assert_eq!(t.marked_paths(), ["C:\\t\\a\\new.txt"]);
        assert_eq!(t.row_of_path("C:\\T\\A\\NEW.TXT"), Some(t.cursor));
        assert!(t.select_later.is_none());
    }

    #[test]
    fn children_cannot_be_pinned() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.set_children("C:\\t\\a", vec![kid("x.txt", Kind::File)]);
        t.select_only(0);
        assert!(!t.picks_children());
        t.select_only(1);
        assert!(t.picks_children());
        t.clear_selection();
        assert!(t.picks_children(), "the cursor stands in when nothing is picked");
    }

    #[test]
    fn each_folder_remembers_what_was_open() {
        let mut t = tab();
        t.expand("C:\\t\\a");
        t.remember_tree();
        t.loc = Location::Dir("C:\\other".into());
        t.recall_tree();
        assert!(t.expanded.is_empty());
        t.loc = Location::Dir("C:\\T".into());
        t.recall_tree();
        assert!(t.is_expanded("C:\\t\\a"));
    }
}
