//! 즐겨찾기: 폴더·파일, 실제 이름과 별개인 표시 이름, 사용자가 정한 순서와 그룹.
//! %APPDATA%\Sakadu\favorites.txt 에 줄마다 "item<TAB>표시 이름<TAB>경로<TAB>dir|file" 또는
//! "group<TAB>그룹 이름<TAB>open|closed"로 저장한다. 그룹 줄 아래 항목이 그 그룹에 들고, 첫 그룹 앞은 그룹 없음이다.

use crate::util::{self, wide};
use std::cmp::Ordering;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Favorite {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub collapsed: bool,
    pub items: Vec<Favorite>,
}

/// 그룹 없는 항목이 먼저, 그 뒤에 그룹들
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Favorites {
    pub items: Vec<Favorite>,
    pub groups: Vec<Group>,
}

/// 사이드바에 보이는 한 줄. group이 None이면 그룹 없는 항목
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Item { group: Option<usize>, index: usize },
    Group(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SortBy {
    Name,
    NameDesc,
    Path,
}

/// 새로 만든 그룹의 이름 (만들자마자 이름을 고치게 한다. Windows 앱과 같다)
pub const NEW_GROUP: &str = "새 그룹";

const HEADER_V1: &str = "sakadu-favorites 1";
const HEADER: &str = "sakadu-favorites 2";

impl Favorites {
    /// 사이드바 목록의 줄: 그룹 없는 항목, 그다음 그룹마다 머리 줄과 (펼친 그룹이면) 그 안 항목
    pub fn rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = (0..self.items.len()).map(|index| Row::Item { group: None, index }).collect();
        for (g, group) in self.groups.iter().enumerate() {
            rows.push(Row::Group(g));
            if !group.collapsed {
                rows.extend((0..group.items.len()).map(|index| Row::Item { group: Some(g), index }));
            }
        }
        rows
    }

    /// 그룹을 접거나 펼친다. 바뀌었으면 true
    pub fn set_collapsed(&mut self, g: usize, collapsed: bool) -> bool {
        match self.groups.get_mut(g) {
            Some(group) if group.collapsed != collapsed => {
                group.collapsed = collapsed;
                true
            }
            _ => false,
        }
    }

    pub fn section(&self, group: Option<usize>) -> &[Favorite] {
        match group {
            Some(g) => self.groups.get(g).map(|g| g.items.as_slice()).unwrap_or(&[]),
            None => &self.items,
        }
    }

    fn section_mut(&mut self, group: Option<usize>) -> Option<&mut Vec<Favorite>> {
        match group {
            Some(g) => self.groups.get_mut(g).map(|g| &mut g.items),
            None => Some(&mut self.items),
        }
    }

    pub fn item(&self, group: Option<usize>, index: usize) -> Option<&Favorite> {
        self.section(group).get(index)
    }

    /// 줄의 표시 이름 (항목이면 즐겨찾기 이름, 그룹이면 그룹 이름)
    pub fn row_name(&self, row: Row) -> Option<&str> {
        match row {
            Row::Item { group, index } => self.item(group, index).map(|f| f.name.as_str()),
            Row::Group(g) => self.groups.get(g).map(|g| g.name.as_str()),
        }
    }

    pub fn set_row_name(&mut self, row: Row, name: String) -> bool {
        let slot = match row {
            Row::Item { group, index } => self.section_mut(group).and_then(|s| s.get_mut(index)).map(|f| &mut f.name),
            Row::Group(g) => self.groups.get_mut(g).map(|g| &mut g.name),
        };
        match slot {
            Some(n) if *n != name => {
                *n = name;
                true
            }
            _ => false,
        }
    }

    /// 같은 경로가 이미 있으면 그 위치
    pub fn find(&self, path: &str) -> Option<(Option<usize>, usize)> {
        if let Some(i) = self.items.iter().position(|f| util::eq_path(&f.path, path)) {
            return Some((None, i));
        }
        self.groups.iter().enumerate().find_map(|(g, grp)| grp.items.iter().position(|f| util::eq_path(&f.path, path)).map(|i| (Some(g), i)))
    }

    /// 보이는 줄 가운데 이 항목·그룹의 번호
    pub fn row_index(&self, row: Row) -> Option<usize> {
        self.rows().iter().position(|r| *r == row)
    }

    /// 그 섹션 끝에 넣고 위치를 돌려준다. 접힌 그룹이면 펼친다
    pub fn push(&mut self, group: Option<usize>, fav: Favorite) -> (Option<usize>, usize) {
        let group = group.filter(|&g| g < self.groups.len());
        if let Some(g) = group {
            self.groups[g].collapsed = false;
        }
        let section = self.section_mut(group).expect("checked above");
        section.push(fav);
        (group, section.len() - 1)
    }

    /// 그 경로를 즐겨찾기에 넣는다 (그룹 없는 자리 끝에, 이름은 경로의 끝). 이미 있으면 그대로 두고 false
    pub fn add(&mut self, path: &str, is_dir: bool) -> bool {
        if path.trim().is_empty() || self.find(path).is_some() {
            return false;
        }
        self.push(None, Favorite { name: default_name(path), path: path.to_string(), is_dir });
        true
    }

    /// 그 경로의 항목에 표시 이름을 붙인다 (맥 앱). 빈 이름이면 경로의 끝 이름으로 되돌린다. 바뀌었으면 true
    pub fn name_item(&mut self, path: &str, name: &str) -> bool {
        let Some((group, index)) = self.find(path) else { return false };
        let name = Some(clean_name(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| default_name(path));
        self.set_row_name(Row::Item { group, index }, name)
    }

    /// 그룹 g의 이름을 고친다 (맥 앱). 빈 이름이면 그대로 둔다. 바뀌었으면 true
    pub fn name_group(&mut self, g: usize, name: &str) -> bool {
        let name = clean_name(name);
        !name.is_empty() && self.set_row_name(Row::Group(g), name)
    }

    /// 그 경로의 항목을 보이는 줄들 사이 gap번째 틈에 끌어 놓는다 (맥 앱. 틈은 끄는 줄도 센 번호: 0이면 맨 위).
    /// 들어갈 곳은 item_gap_target이 정한다. 자리가 바뀌었으면 true
    pub fn drop_item(&mut self, path: &str, gap: usize) -> bool {
        let Some(from) = self.find(path) else { return false };
        let rows = self.rows();
        let dragged = rows.iter().position(|r| *r == Row::Item { group: from.0, index: from.1 });
        let remaining: Vec<Row> = rows.iter().copied().filter(|r| *r != Row::Item { group: from.0, index: from.1 }).collect();
        // 끄는 줄보다 아래의 틈은 그 줄을 빼면 하나 당겨진다. 빼낸 뒤의 번호로 고쳐 세어야 그룹 안의 자리가 맞다
        let gap = if dragged.is_some_and(|d| gap > d) { gap - 1 } else { gap };
        let renumbered: Vec<Row> = remaining
            .iter()
            .map(|r| match *r {
                Row::Item { group, index } if group == from.0 && index > from.1 => Row::Item { group, index: index - 1 },
                other => other,
            })
            .collect();
        let (group, index) = self.item_gap_target(&renumbered, gap);
        self.move_item_to(from, group, index).is_some_and(|to| to != from)
    }

    /// 그룹 g를 보이는 줄들 사이 gap번째 틈에 끌어 놓는다 (맥 앱. 틈은 끄는 그룹의 줄들도 센 번호).
    /// 그룹은 그룹끼리만 자리를 바꾼다 (group_gap_target). 자리가 바뀌었으면 true
    pub fn drop_group(&mut self, g: usize, gap: usize) -> bool {
        if g >= self.groups.len() {
            return false;
        }
        let rows = self.rows();
        let mine = |r: &Row| matches!(r, Row::Group(x) if *x == g) || matches!(r, Row::Item { group: Some(x), .. } if *x == g);
        let before = rows.iter().take(gap.min(rows.len())).filter(|r| mine(r)).count();
        let remaining: Vec<Row> = rows.iter().copied().filter(|r| !mine(r)).collect();
        let to = Self::group_gap_target(&remaining, gap.saturating_sub(before));
        self.move_group(g, to).is_some_and(|at| at != g)
    }

    /// 모든 줄 (접힌 그룹 안의 항목도): 그룹 없는 항목, 그다음 그룹마다 머리 줄과 그 안 항목
    pub fn all_rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = (0..self.items.len()).map(|index| Row::Item { group: None, index }).collect();
        for (g, group) in self.groups.iter().enumerate() {
            rows.push(Row::Group(g));
            rows.extend((0..group.items.len()).map(|index| Row::Item { group: Some(g), index }));
        }
        rows
    }

    /// 그 경로를 즐겨찾기에서 뺀다 (그룹 안에 있어도). 뺐으면 true
    pub fn remove_path(&mut self, path: &str) -> bool {
        match self.find(path) {
            Some((group, index)) => self.remove_item(group, index).is_some(),
            None => false,
        }
    }

    pub fn remove_item(&mut self, group: Option<usize>, index: usize) -> Option<Favorite> {
        let section = self.section_mut(group)?;
        (index < section.len()).then(|| section.remove(index))
    }

    /// 항목을 다른 자리로. to_index는 옮기기 전 기준(같은 섹션 안에서 뒤로 옮기면 하나 당겨진다). 새 위치를 돌려준다
    pub fn move_item(&mut self, from: (Option<usize>, usize), to_group: Option<usize>, to_index: usize) -> Option<(Option<usize>, usize)> {
        if to_group.is_some_and(|g| g >= self.groups.len()) {
            return None;
        }
        let fav = self.remove_item(from.0, from.1)?;
        let to_index = if from.0 == to_group && to_index > from.1 { to_index - 1 } else { to_index };
        if let Some(g) = to_group {
            self.groups[g].collapsed = false;
        }
        let section = self.section_mut(to_group)?;
        let at = to_index.min(section.len());
        section.insert(at, fav);
        Some((to_group, at))
    }

    /// 항목을 빼낸 뒤 기준 자리(post_index)에 넣는다: 사이드바에서 끄는 줄을 빼고 보이는 빈자리 그대로. 새 위치를 돌려준다
    pub fn move_item_to(&mut self, from: (Option<usize>, usize), to_group: Option<usize>, post_index: usize) -> Option<(Option<usize>, usize)> {
        if to_group.is_some_and(|g| g >= self.groups.len()) {
            return None;
        }
        let fav = self.remove_item(from.0, from.1)?;
        if let Some(g) = to_group {
            self.groups[g].collapsed = false;
        }
        let section = self.section_mut(to_group)?;
        let at = post_index.min(section.len());
        section.insert(at, fav);
        Some((to_group, at))
    }

    /// 끄는 항목을 빼낸 줄들(remaining, 보이는 차례) 사이 gap번째 틈에 놓으면 들어갈 곳 (그룹, 빼낸 뒤 기준 자리).
    /// 틈 바로 위 줄이 그룹 머리면 그 그룹 맨 앞(접혀 있으면 맨 끝), 그룹 안 항목이면 그 다음, 그룹 없는 항목이면 그 다음,
    /// 맨 위면 그룹 없는 맨 앞. 그룹 사이 틈은 위 그룹의 끝이다 (그룹 없는 항목은 늘 그룹들보다 위에 있다)
    pub fn item_gap_target(&self, remaining: &[Row], gap: usize) -> (Option<usize>, usize) {
        let before = &remaining[..gap.min(remaining.len())];
        let count = |group: Option<usize>| before.iter().filter(|r| matches!(r, Row::Item { group: g, .. } if *g == group)).count();
        match before.last() {
            None => (None, 0),
            Some(Row::Group(g)) if self.groups.get(*g).is_some_and(|gr| gr.collapsed) => (Some(*g), usize::MAX),
            Some(Row::Group(g)) => (Some(*g), 0),
            Some(Row::Item { group, .. }) => (*group, count(*group)),
        }
    }

    /// 끄는 그룹을 빼낸 줄들 사이 boundary번째 틈(그룹 머리 줄 앞이나 맨 끝)에 놓으면 될 그룹 순서 (빼낸 뒤 기준)
    pub fn group_gap_target(remaining: &[Row], boundary: usize) -> usize {
        remaining[..boundary.min(remaining.len())].iter().filter(|r| matches!(r, Row::Group(_))).count()
    }

    pub fn move_group(&mut self, from: usize, to: usize) -> Option<usize> {
        if from >= self.groups.len() {
            return None;
        }
        let g = self.groups.remove(from);
        let to = to.min(self.groups.len());
        self.groups.insert(to, g);
        Some(to)
    }

    pub fn add_group(&mut self, name: String) -> usize {
        self.groups.push(Group { name, collapsed: false, items: Vec::new() });
        self.groups.len() - 1
    }

    /// 그룹만 없애고 안의 항목은 그룹 없음 끝으로 옮긴다
    pub fn ungroup(&mut self, g: usize) {
        if g < self.groups.len() {
            let group = self.groups.remove(g);
            self.items.extend(group.items);
        }
    }

    /// 그룹과 안의 항목을 함께 지운다
    pub fn delete_group(&mut self, g: usize) {
        if g < self.groups.len() {
            self.groups.remove(g);
        }
    }

    /// 항목을 row 줄 위에 놓으면 들어갈 (그룹, 위치). 위치는 옮기기 전 기준.
    /// 그룹 머리 줄 위면 그 그룹 끝으로, 항목 줄이면 그 줄의 위(below가 false)나 아래 자리로
    pub fn item_drop_target(&self, row: Row, below: bool) -> (Option<usize>, usize) {
        match row {
            Row::Group(g) => (Some(g), self.section(Some(g)).len()),
            Row::Item { group, index } => (group, index + usize::from(below)),
        }
    }

    /// 그룹을 row 줄 위에 놓으면 들어갈 그룹 순서 (옮긴 뒤 기준). 그룹은 그룹끼리만 자리를 바꾼다:
    /// 그룹 머리 줄의 위쪽 절반이면 그 그룹 앞, 그 밖에 그 그룹에 속한 줄이면 그 그룹 뒤, 그룹 없는 항목 위면 맨 앞
    pub fn group_drop_target(&self, row: Row, below: bool, dragged: usize) -> usize {
        let slot = self.group_drop_slot(row, below);
        if dragged < slot { slot - 1 } else { slot }
    }

    /// 그룹을 놓을 틈 (옮기기 전 기준 0..=그룹 수, 0이면 첫 그룹 앞)
    pub fn group_drop_slot(&self, row: Row, below: bool) -> usize {
        let slot = match row {
            Row::Item { group: None, .. } => 0,
            Row::Group(g) if !below => g,
            Row::Group(g) | Row::Item { group: Some(g), .. } => g + 1,
        };
        slot.min(self.groups.len())
    }

    /// Ctrl+↑↓: 항목은 섹션 안에서 한 칸, 섹션 끝이면 이웃 섹션으로. 그룹은 이웃 그룹과 자리를 바꾼다
    pub fn nudge(&mut self, row: Row, up: bool) -> Option<Row> {
        match row {
            Row::Group(g) => {
                let to = if up { g.checked_sub(1)? } else { g + 1 };
                (to < self.groups.len()).then(|| Row::Group(self.move_group(g, to).unwrap_or(g)))
            }
            Row::Item { group, index } => {
                let len = self.section(group).len();
                let (to_group, to_index) = match (up, group) {
                    (true, _) if index > 0 => (group, index - 1),
                    (true, None) => return None,
                    (true, Some(0)) => (None, self.items.len()),
                    (true, Some(g)) => (Some(g - 1), self.groups[g - 1].items.len()),
                    (false, _) if index + 1 < len => (group, index + 2),
                    (false, None) if self.groups.is_empty() => return None,
                    (false, None) => (Some(0), 0),
                    (false, Some(g)) if g + 1 < self.groups.len() => (Some(g + 1), 0),
                    (false, Some(_)) => return None,
                };
                let (group, index) = self.move_item((group, index), to_group, to_index)?;
                Some(Row::Item { group, index })
            }
        }
    }

    /// 섹션마다 항목을 정렬하고 그룹도 이름순으로 둔다
    pub fn sort(&mut self, by: SortBy) {
        sort_section(&mut self.items, by);
        for g in &mut self.groups {
            sort_section(&mut g.items, by);
        }
        match by {
            SortBy::NameDesc => self.groups.sort_by(|a, b| natural(&b.name, &a.name)),
            _ => self.groups.sort_by(|a, b| natural(&a.name, &b.name)),
        }
    }
}

fn sort_section(favs: &mut [Favorite], by: SortBy) {
    match by {
        SortBy::Name => favs.sort_by(|a, b| natural(&a.name, &b.name)),
        SortBy::NameDesc => favs.sort_by(|a, b| natural(&b.name, &a.name)),
        SortBy::Path => favs.sort_by(|a, b| natural(&a.path, &b.path)),
    }
}

fn file_path() -> Option<PathBuf> {
    crate::util::config_dir().map(|d| d.join("favorites.txt"))
}

pub fn load() -> Favorites {
    let Some(path) = file_path() else { return Favorites::default() };
    let Some(text) = crate::util::read_config(&path) else { return Favorites::default() };
    // 알아보지 못한 형식이면 사본을 남긴다: 빈 즐겨찾기로 시작해 다음 저장 때 덮어쓰기 때문이다
    if !known_format(&text) {
        crate::util::keep_aside(&path);
    }
    parse(&text)
}

/// 빈 파일이거나 아는 머리 줄로 시작하는지
fn known_format(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}');
    text.trim().is_empty() || matches!(text.lines().next().map(str::trim), Some(HEADER | HEADER_V1))
}

pub fn save(favs: &Favorites) -> std::io::Result<()> {
    let path = file_path().ok_or_else(|| std::io::Error::other("APPDATA 없음"))?;
    crate::util::write_config(&path, &serialize(favs))
}

/// 즐겨찾기 파일이 있는지 (맥 앱은 없을 때만 맥의 기본 폴더들을 보인다)
pub fn exists() -> bool {
    file_path().is_some_and(|p| p.exists())
}

/// 맥 앱의 고쳐 쓰기: 읽어서 change로 고치고, 바뀌었으면(true를 돌려주면) 저장한다. 바뀌었는지를 돌려준다.
/// 이 앱이 처음 고쳐 쓰기 전의 파일은 한 번만 옆에 남긴다 ("favorites.before-mac-app.txt")
pub fn update(change: impl FnOnce(&mut Favorites) -> bool) -> std::io::Result<bool> {
    let path = file_path().ok_or_else(|| std::io::Error::other("APPDATA 없음"))?;
    let mut favs = load();
    if !change(&mut favs) {
        return Ok(false);
    }
    if !crate::util::keep_first(&path, "before-mac-app") {
        return Err(std::io::Error::other("전에 쓰던 즐겨찾기 파일의 사본을 남기지 못했어요"));
    }
    crate::util::write_config(&path, &serialize(&favs))?;
    Ok(true)
}

/// 표시 이름에 저장 형식을 깨는 문자(탭·줄바꿈)가 들어가지 않게 정리
pub fn clean_name(name: &str) -> String {
    name.chars().map(|c| if c == '\t' || c == '\r' || c == '\n' { ' ' } else { c }).collect::<String>().trim().to_string()
}

pub fn serialize(favs: &Favorites) -> String {
    let mut out = String::from(HEADER);
    out.push('\n');
    let item = |out: &mut String, f: &Favorite| {
        out.push_str(&format!("item\t{}\t{}\t{}\n", clean_name(&f.name), f.path, if f.is_dir { "dir" } else { "file" }));
    };
    for f in &favs.items {
        item(&mut out, f);
    }
    for g in &favs.groups {
        out.push_str(&format!("group\t{}\t{}\n", clean_name(&g.name), if g.collapsed { "closed" } else { "open" }));
        for f in &g.items {
            item(&mut out, f);
        }
    }
    out
}

pub fn parse(text: &str) -> Favorites {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let mut favs = Favorites::default();
    match lines.next().map(str::trim) {
        // 예전 형식: "표시 이름<TAB>경로" 줄, 폴더만 있었다
        Some(HEADER_V1) => {
            favs.items = lines
                .filter_map(|l| l.split_once('\t'))
                .filter(|(_, p)| !p.trim().is_empty())
                .map(|(n, p)| Favorite { name: n.to_string(), path: p.trim().to_string(), is_dir: true })
                .collect();
        }
        Some(HEADER) => {
            for line in lines {
                let parts: Vec<&str> = line.split('\t').collect();
                match parts.as_slice() {
                    ["group", name, state, ..] => {
                        favs.groups.push(Group { name: name.to_string(), collapsed: *state == "closed", items: Vec::new() });
                    }
                    ["item", name, path, kind, ..] if !path.trim().is_empty() => {
                        let f = Favorite { name: name.to_string(), path: path.trim().to_string(), is_dir: *kind != "file" };
                        match favs.groups.last_mut() {
                            Some(g) => g.items.push(f),
                            None => favs.items.push(f),
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    favs
}

/// 새 즐겨찾기의 기본 표시 이름: 폴더·파일 이름(루트면 "C:")
pub fn default_name(path: &str) -> String {
    let n = util::file_name(path);
    if n.is_empty() { path.to_string() } else { n.to_string() }
}

/// 탐색기와 같은 자연 정렬 ("2.주간" < "10.월간")
pub fn natural(a: &str, b: &str) -> Ordering {
    crate::natural::cmp_z(&wide(a), &wide(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 아는 형식(빈 파일 포함)만 그대로 읽고, 모르는 머리 줄은 사본을 남길 대상이다
    /// 넣기는 그룹 없는 자리 끝에 한 번만, 빼기는 그룹 안의 것도
    #[test]
    fn adding_and_removing_by_path() {
        let os = crate::util::test_path;
        let mut f = Favorites::default();
        assert!(f.add(&os("/Users/hong/문서"), true) && f.add(&os("/Users/hong/메모.txt"), false));
        assert!(!f.add(&os("/Users/hong/문서"), true) && !f.add("  ", true));
        assert_eq!(f.items.iter().map(|x| (x.name.as_str(), x.is_dir)).collect::<Vec<_>>(), [("문서", true), ("메모.txt", false)]);
        f.groups.push(Group { name: "일".into(), collapsed: true, items: vec![Favorite { name: "자료".into(), path: os("/자료"), is_dir: true }] });
        assert!(f.remove_path(&os("/자료")) && f.groups[0].items.is_empty());
        assert!(f.remove_path(&os("/Users/hong/문서")) && !f.remove_path(&os("/Users/hong/문서")));
        assert_eq!(f.items.len(), 1);
    }

    /// 이름 붙이기: 빈 이름이면 항목은 경로의 끝 이름으로 돌아가고 그룹은 그대로다. 모든 줄에는 접힌 그룹 안의 것도 든다
    #[test]
    fn naming_items_and_groups() {
        let os = crate::util::test_path;
        let mut f = Favorites::default();
        f.add(&os("/Users/hong/문서"), true);
        let g = f.add_group(NEW_GROUP.into());
        f.push(Some(g), Favorite { name: "자료".into(), path: os("/자료"), is_dir: true });
        f.set_collapsed(g, true);
        assert!(f.name_item(&os("/Users/hong/문서"), " 서류\t함 ") && !f.name_item(&os("/Users/hong/문서"), "서류 함") && !f.name_item(&os("/없음"), "x"));
        assert_eq!(f.items[0].name, "서류 함");
        assert!(f.name_item(&os("/Users/hong/문서"), "  ") && f.items[0].name == "문서");
        assert!(f.name_item(&os("/자료"), "참고") && f.groups[0].items[0].name == "참고", "접힌 그룹 안의 것도");
        assert!(f.name_group(g, "업무") && !f.name_group(g, "업무") && !f.name_group(g, "  ") && !f.name_group(9, "x"));
        assert_eq!(f.groups[0].name, "업무");
        assert_eq!(f.rows().len(), 2);
        assert_eq!(f.all_rows(), [Row::Item { group: None, index: 0 }, Row::Group(0), Row::Item { group: Some(0), index: 0 }]);
    }

    /// 끌어 놓기: 틈은 보이는 줄(끄는 줄도 센다) 사이의 번호. 그룹 머리 바로 아래는 그 그룹 맨 앞, 접힌 그룹 아래는 그 그룹 끝
    #[test]
    fn dropping_into_gaps() {
        let os = crate::util::test_path;
        let names = |f: &Favorites| {
            f.all_rows().iter().map(|r| match *r { Row::Group(g) => format!("#{}", f.groups[g].name), Row::Item { group, index } => f.item(group, index).unwrap().name.clone() }).collect::<Vec<_>>().join(" ")
        };
        let mut f = Favorites::default();
        for p in ["/a", "/b", "/c"] {
            f.add(&os(p), true);
        }
        let (x, y) = (f.add_group("x".into()), f.add_group("y".into()));
        f.push(Some(x), fav("d", &os("/d")));
        f.push(Some(y), fav("e", &os("/e")));
        assert_eq!(names(&f), "a b c #x d #y e");
        assert!(f.drop_item(&os("/a"), 3) && names(&f) == "b c a #x d #y e", "아래로: 그 틈에");
        assert!(!f.drop_item(&os("/a"), 2) && !f.drop_item(&os("/a"), 3), "제 위·아래 틈은 제자리");
        assert!(f.drop_item(&os("/a"), 0) && names(&f) == "a b c #x d #y e");
        assert!(f.drop_item(&os("/b"), 4) && names(&f) == "a c #x b d #y e", "그룹 머리 바로 아래는 그 그룹 맨 앞");
        assert!(f.drop_item(&os("/b"), 5) && names(&f) == "a c #x d b #y e", "같은 그룹 안에서 아래로");
        assert!(f.drop_item(&os("/e"), 2) && names(&f) == "a c e #x d b #y", "그룹 밖으로");
        f.set_collapsed(y, true);
        assert!(f.drop_item(&os("/a"), 7) && names(&f) == "c e #x d b #y a" && !f.groups[y].collapsed, "접힌 그룹 아래는 그 그룹 끝 (펼친다)");
        assert!(!f.drop_item(&os("/없음"), 0));
        assert!(f.drop_group(y, 0) && names(&f) == "c e #y a #x d b", "그룹은 그룹끼리만: 맨 위에 놓아도 첫 그룹");
        // 옮긴 뒤에는 그룹 번호가 바뀐다: y가 0번
        assert!(!f.drop_group(0, 3) && !f.drop_group(0, 4) && !f.drop_group(9, 0), "제 줄들 사이는 제자리");
        assert!(f.drop_group(0, 7) && names(&f) == "c e #x d b #y a");
        assert!(f.drop_group(1, 2) && names(&f) == "c e #y a #x d b", "다른 그룹 머리 줄 위 틈이면 그 앞");
    }

    #[test]
    fn only_known_headers_count_as_a_favorites_file() {
        assert!(known_format(""));
        assert!(known_format("\u{feff}sakadu-favorites 2\r\nitem\ta\tC:\\a\tdir\r\n"));
        assert!(known_format("sakadu-favorites 1\na\tC:\\a\n"));
        assert!(!known_format("sakadu-favorites 3\nitem\ta\tC:\\a\tdir\n"));
        assert!(!known_format("<html>"));
    }

    fn fav(n: &str, p: &str) -> Favorite {
        Favorite { name: n.into(), path: p.into(), is_dir: true }
    }

    fn file(n: &str, p: &str) -> Favorite {
        Favorite { name: n.into(), path: p.into(), is_dir: false }
    }

    /// 보이는 빈자리로 놓을 곳 정하기: 틈 위 줄이 무엇이냐에 따라 그룹과 자리가 정해지고, 그대로 옮기면 그 자리에 들어간다
    #[test]
    fn gaps_map_to_sections_and_positions() {
        let f = Favorites {
            items: vec![fav("a", "C:\\a"), fav("b", "C:\\b")],
            groups: vec![
                Group { name: "G0".into(), collapsed: false, items: vec![fav("x", "C:\\x"), fav("y", "C:\\y")] },
                Group { name: "G1".into(), collapsed: true, items: vec![fav("z", "C:\\z")] },
            ],
        };
        // 'a'를 끈다: 남은 줄 = b, G0, x, y, G1
        let dragged = Row::Item { group: None, index: 0 };
        let rem: Vec<Row> = f.rows().into_iter().filter(|r| *r != dragged).collect();
        assert_eq!(rem.len(), 5);
        assert_eq!(f.item_gap_target(&rem, 0), (None, 0));
        assert_eq!(f.item_gap_target(&rem, 1), (None, 1), "after b");
        assert_eq!(f.item_gap_target(&rem, 2), (Some(0), 0), "right under the G0 header");
        assert_eq!(f.item_gap_target(&rem, 3), (Some(0), 1), "between x and y");
        assert_eq!(f.item_gap_target(&rem, 4), (Some(0), 2), "end of G0 (above G1)");
        assert_eq!(f.item_gap_target(&rem, 5), (Some(1), usize::MAX), "under a collapsed header: its end");
        let mut g = f.clone();
        let (to, at) = g.item_gap_target(&rem, 3);
        assert_eq!(g.move_item_to((None, 0), to, at), Some((Some(0), 1)));
        assert_eq!(g.groups[0].items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["x", "a", "y"]);
        let mut g = f.clone();
        let (to, at) = g.item_gap_target(&rem, 5);
        assert_eq!(g.move_item_to((None, 0), to, at), Some((Some(1), 1)));
        assert!(!g.groups[1].collapsed, "dropping into a collapsed group opens it");
        // 같은 섹션 안: 'x'를 끌어 y 뒤에 놓는다 (빼낸 뒤 기준 1)
        let dragged = Row::Item { group: Some(0), index: 0 };
        let rem: Vec<Row> = f.rows().into_iter().filter(|r| *r != dragged).collect();
        let (to, at) = f.item_gap_target(&rem, 4);
        assert_eq!((to, at), (Some(0), 1));
        let mut g = f.clone();
        g.move_item_to((Some(0), 0), to, at);
        assert_eq!(g.groups[0].items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["y", "x"]);
        // 그룹 끌기: G0(과 그 안 줄)을 빼면 a, b, G1. 맨 끝 틈은 그룹 순서 1
        let rem: Vec<Row> = f.rows().into_iter().filter(|r| !matches!(r, Row::Group(0) | Row::Item { group: Some(0), .. })).collect();
        assert_eq!(Favorites::group_gap_target(&rem, rem.len()), 1);
        assert_eq!(Favorites::group_gap_target(&rem, 2), 0, "before G1");
    }

    fn sample() -> Favorites {
        Favorites {
            items: vec![fav("01.일간 업무", "D:\\업무\\일간 업무"), file("견적서", "D:\\업무\\견적서.xlsx")],
            groups: vec![
                Group { name: "거래처".into(), collapsed: false, items: vec![fav("A사", "D:\\거래처\\A"), fav("B사", "D:\\거래처\\B")] },
                Group { name: "보관".into(), collapsed: true, items: vec![fav("2025", "E:\\2025")] },
            ],
        }
    }

    fn names(f: &Favorites) -> String {
        f.rows().iter().map(|r| f.row_name(*r).unwrap_or("?")).collect::<Vec<_>>().join(",")
    }

    #[test]
    fn roundtrip_keeps_groups_files_and_order() {
        let favs = sample();
        assert_eq!(parse(&serialize(&favs)), favs);
    }

    #[test]
    fn reads_old_format_as_folders() {
        let old = "sakadu-favorites 1\n01.일간 업무\tD:\\업무\\일간 업무\nC:\tC:\\\n";
        let favs = parse(old);
        assert_eq!(favs.items, vec![fav("01.일간 업무", "D:\\업무\\일간 업무"), fav("C:", "C:\\")]);
        assert!(favs.groups.is_empty());
    }

    #[test]
    fn names_cannot_break_the_format() {
        let favs = Favorites { items: vec![fav("탭\t이름\n", "C:\\a")], groups: vec![Group { name: "그\t룹".into(), collapsed: false, items: Vec::new() }] };
        let back = parse(&serialize(&favs));
        assert_eq!(back.items, vec![fav("탭 이름", "C:\\a")]);
        assert_eq!(back.groups[0].name, "그 룹");
    }

    #[test]
    fn rows_open_groups_in_place() {
        // 펼친 그룹은 머리 줄 아래에 항목이 이어지고, 접힌 그룹은 머리 줄만
        assert_eq!(names(&sample()), "01.일간 업무,견적서,거래처,A사,B사,보관");
        let mut f = sample();
        assert!(f.set_collapsed(1, false));
        assert!(!f.set_collapsed(1, false), "no change");
        assert_eq!(names(&f), "01.일간 업무,견적서,거래처,A사,B사,보관,2025");
        assert_eq!(f.row_index(Row::Item { group: Some(1), index: 0 }), Some(6));
    }

    #[test]
    fn drop_targets_follow_the_line_under_the_cursor() {
        let f = sample();
        let item = |group, index| Row::Item { group, index };
        // 항목 줄의 위·아래 절반
        assert_eq!(f.item_drop_target(item(None, 0), false), (None, 0));
        assert_eq!(f.item_drop_target(item(None, 0), true), (None, 1));
        assert_eq!(f.item_drop_target(item(Some(0), 1), true), (Some(0), 2));
        // 그룹 머리 줄 위에 놓으면 그 그룹 끝으로 (접힌 그룹도)
        assert_eq!(f.item_drop_target(Row::Group(0), false), (Some(0), 2));
        assert_eq!(f.item_drop_target(Row::Group(1), true), (Some(1), 1));
        // 그룹은 그룹끼리: 보관을 거래처 앞으로, 거래처를 맨 뒤로
        assert_eq!(f.group_drop_target(Row::Group(0), false, 1), 0);
        assert_eq!(f.group_drop_target(item(None, 1), true, 1), 0, "groups never go above loose items");
        assert_eq!(f.group_drop_target(Row::Group(1), true, 0), 1);
        // 펼친 그룹의 항목 줄 위는 그 그룹 뒤
        assert_eq!(f.group_drop_slot(item(Some(0), 0), false), 1);
    }

    #[test]
    fn moves_between_groups() {
        let mut f = sample();
        // 견적서를 거래처 맨 앞으로
        assert_eq!(f.move_item((None, 1), Some(0), 0), Some((Some(0), 0)));
        assert_eq!(f.groups[0].items[0].name, "견적서");
        // 같은 섹션에서 뒤로: 옮기기 전 기준 위치 3(B사 뒤)
        assert_eq!(f.move_item((Some(0), 0), Some(0), 3), Some((Some(0), 2)));
        let names: Vec<_> = f.groups[0].items.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["A사", "B사", "견적서"]);
        f.move_item((Some(0), 2), Some(1), 0);
        assert_eq!(f.find("D:\\업무\\견적서.xlsx"), Some((Some(1), 0)));
    }

    #[test]
    fn nudge_crosses_section_edges() {
        let mut f = sample();
        f.groups[1].collapsed = false;
        let r = f.nudge(Row::Item { group: None, index: 1 }, false).unwrap();
        assert_eq!(r, Row::Item { group: Some(0), index: 0 });
        let r = f.nudge(r, true).unwrap();
        assert_eq!(r, Row::Item { group: None, index: 1 });
        assert_eq!(f.nudge(Row::Item { group: None, index: 0 }, true), None);
        assert_eq!(f.nudge(Row::Group(0), false), Some(Row::Group(1)));
        assert_eq!(f.groups[0].name, "보관");
    }

    #[test]
    fn ungroup_keeps_items_and_delete_drops_them() {
        let mut f = sample();
        f.ungroup(0);
        assert_eq!(f.items.len(), 4);
        assert_eq!(f.groups.len(), 1);
        f.delete_group(0);
        assert!(f.groups.is_empty(), "the group and its item are gone");
        assert_eq!(f.items.len(), 4);
    }

    #[test]
    fn natural_sort_within_sections() {
        let mut f = Favorites {
            items: vec![fav("10.기타", "a"), fav("2.주간", "b"), fav("01.일간", "c")],
            groups: vec![Group { name: "나".into(), collapsed: false, items: vec![] }, Group { name: "가".into(), collapsed: false, items: vec![] }],
        };
        f.sort(SortBy::Name);
        let names: Vec<_> = f.items.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["01.일간", "2.주간", "10.기타"]);
        assert_eq!(f.groups[0].name, "가");
        f.sort(SortBy::NameDesc);
        assert_eq!(f.items[0].name, "10.기타");
    }

    #[test]
    fn default_names() {
        assert_eq!(default_name("D:\\업무\\일간 업무"), "일간 업무");
        assert_eq!(default_name("D:\\업무\\견적서.xlsx"), "견적서.xlsx");
        assert_eq!(default_name("C:\\"), "C:");
    }
}
