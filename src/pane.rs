//! 패널·탭 상태: 위치와 방문 기록, 정렬, 필터, 선택

use crate::listing::Entry;
use crate::util;
use std::cmp::Ordering;
use std::sync::RwLock;

/// 운영 체제가 다른 이름으로 보여 주는 폴더: (소문자로 바꾼 경로, 보일 이름). Windows의 사용자 폴더("Downloads" → "다운로드")
static KNOWN_NAMES: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

/// 보일 이름이 따로 있는 폴더들을 알려 준다 (앱이 시작할 때 한 번). 경로 그대로의 이름과 같은 것은 넣지 않아도 된다
pub fn set_known_names(names: impl IntoIterator<Item = (String, String)>) {
    if let Ok(mut known) = KNOWN_NAMES.write() {
        *known = names.into_iter().filter(|(_, name)| !name.is_empty()).map(|(path, name)| (path.to_lowercase(), name)).collect();
    }
}

/// 그 폴더의 보일 이름 (따로 없으면 None). 탭 제목과 경로 줄이 쓴다
pub fn known_name(path: &str) -> Option<String> {
    let known = KNOWN_NAMES.read().ok()?;
    known.iter().find(|(p, _)| p.len() == path.len() && *p == path.to_lowercase()).map(|(_, name)| name.clone())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Location {
    Computer,
    /// 새 탭 시작 화면 ("어디로 이동할까요?": 즐겨찾기 폴더·최근 위치·드라이브)
    Start,
    Dir(String),
}

impl Location {
    pub fn title(&self) -> String {
        match self {
            Location::Computer => "내 PC".to_string(),
            Location::Start => "새 탭".to_string(),
            Location::Dir(p) => known_name(p).unwrap_or_else(|| util::file_name(p).to_string()),
        }
    }

    pub fn dir(&self) -> Option<&str> {
        match self {
            Location::Dir(p) => Some(p),
            Location::Computer | Location::Start => None,
        }
    }

    pub fn to_session(&self) -> String {
        match self {
            Location::Computer => "::computer".to_string(),
            Location::Start => "::start".to_string(),
            Location::Dir(p) => p.clone(),
        }
    }

    pub fn from_session(s: &str) -> Location {
        match s {
            "" | "::computer" => Location::Computer,
            "::start" => Location::Start,
            _ => Location::Dir(util::normalize(s)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Modified,
    Type,
    Size,
}

impl SortKey {
    pub fn from_u8(v: u8) -> SortKey {
        match v {
            1 => SortKey::Modified,
            2 => SortKey::Type,
            3 => SortKey::Size,
            _ => SortKey::Name,
        }
    }

    pub fn to_u8(self) -> u8 {
        self as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sort {
    pub key: SortKey,
    pub desc: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Sort { key: SortKey::Name, desc: false }
    }
}

#[derive(Debug, PartialEq)]
pub enum LoadState {
    Loading,
    Ready,
    Error(String),
}

/// 다시 불러온 뒤 되살릴 선택·커서·스크롤. 항목은 이름(내 PC 항목은 경로)으로 찾는다.
/// 글자 그대로 같은 이름을 먼저 찾고, 없으면 대소문자만 다른 이름이 하나뿐일 때 그것을 받는다:
/// 대소문자를 가리는 볼륨(맥)에서 Photo.JPG를 골랐는데 photo.jpg까지 골라지는 일이 없다
#[derive(Default, Debug, Clone)]
pub struct Restore {
    pub selected: Vec<String>,
    /// selected와 같은 순서의 파일 번호 (모르면 비워 두거나 0). 대소문자만 다른 이름으로 되살릴 때
    /// 같은 파일일 때만 받는다 (고른 파일이 없어지고 대소문자만 다른 딴 파일이 남은 경우를 가린다)
    pub ids: Vec<u64>,
    pub cursor: Option<String>,
    /// 커서 항목의 파일 번호 (모르면 0)
    pub cursor_id: u64,
    pub cursor_index: usize,
    pub scroll: f32,
    /// 커서가 보이도록 스크롤
    pub reveal: bool,
    /// 불러온 뒤 커서 항목 이름 바꾸기 시작
    pub rename: bool,
}

impl Restore {
    pub fn select(name: &str) -> Restore {
        Restore { selected: vec![name.to_string()], cursor: Some(name.to_string()), reveal: true, ..Default::default() }
    }
}

pub struct Tab {
    pub id: u64,
    pub loc: Location,
    pub back: Vec<Location>,
    pub fwd: Vec<Location>,
    pub entries: Vec<Entry>,
    /// entries의 인덱스를 정렬·필터 적용 순서로 담는다 (entries 자체는 열거 순서 유지)
    pub view: Vec<u32>,
    pub cursor: usize,
    pub anchor: usize,
    pub scroll: f32,
    /// 자세히 보기를 옆으로 넘긴 양 (ui::details_list). 다른 위치로 가면 0
    pub hscroll: f32,
    pub filter: String,
    pub state: LoadState,
    /// 0이면 아직 한 번도 불러오지 않음
    pub generation: u64,
    /// entries를 갈아 끼울 때마다 오른다. generation은 읽기를 시작할 때 오르므로, 새 목록이 오기 전까지는 예전 항목이 그대로 있다.
    /// 항목 번호로 줄을 기억하는 쪽(화면 읽기 창구)이 갈아 끼운 뒤 딴 파일을 가리키지 않게 한다
    pub rev: u64,
    /// 고른 항목이 바뀔 때마다 오른다 (사용자가 고르거나 풀 때). 화면 읽기 창구가 목록을 훑지 않고 바뀐 것을 안다
    pub sel_rev: u64,
    /// 보이는 줄(view)을 다시 만들 때마다 오른다 (새 목록·정렬·필터). 화면 읽기 창구가 줄이 바뀐 것을 안다
    pub view_rev: u64,
    pub restore: Option<Restore>,
    pub message: Option<String>,
    /// 읽기(처음 열기·새로 고침)를 시작한 때. 다 읽으면 None. 오래 걸리면 목록 자리에 기다린다는 글을 보인다
    pub loading_since: Option<std::time::Instant>,
    /// 네트워크 폴더를 열지 못했을 때 고칠 방법 (로그인·다시 연결 단추)
    pub net_fix: Option<crate::listing::NetFix>,
    /// 연결이 끊겨 이번 실행에서 마지막으로 본 목록을 보여 주는 중 (흐리게, 다시 연결되면 저절로 새로 고침)
    pub offline: bool,
    /// 압축 파일 안을 셸로 읽은 목록 (목록이 올 때 정한다). 썸네일과 자동 미리 보기 카드를 만들지 않는다
    pub in_archive: bool,
}

fn key_of(e: &Entry) -> String {
    match &e.target {
        Some(t) => t.to_string(),
        None => e.name_string(),
    }
}

/// 다시 읽은 목록에서 되살릴 항목을 이름으로 찾는다 (Restore의 규칙)
struct Lookup<'a> {
    entries: &'a [Entry],
    keys: &'a [String],
    exact: std::collections::HashMap<&'a str, usize>,
    /// 느슨한 이름(한글을 합친 꼴의 소문자) → 그 이름의 항목. 그런 항목이 여럿이면 None. 글자 그대로 찾지 못한 이름이 있을 때만 만든다.
    /// 맥에서 만든 한글 이름은 자모가 나뉜 꼴로 저장된 것이 많고, 검색 결과의 이름은 합친 꼴이라 글자 그대로는 다르다
    loose: Option<std::collections::HashMap<String, Option<usize>>>,
}

/// 대소문자와 한글 자모 나뉨을 가리지 않는 이름
fn loose_key(name: &str) -> String {
    crate::hangul::compose(name).to_lowercase()
}

impl<'a> Lookup<'a> {
    /// keys는 entries와 같은 순서의 이름(key_of)
    fn new(entries: &'a [Entry], keys: &'a [String]) -> Lookup<'a> {
        Lookup { entries, keys, exact: keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect(), loose: None }
    }

    /// 그 이름의 항목 번호. id는 그 이름을 적어 둘 때의 파일 번호 (모르면 0)
    fn find(&mut self, key: &str, id: u64) -> Option<usize> {
        if let Some(&i) = self.exact.get(key) {
            return Some(i);
        }
        let keys = self.keys;
        let loose = self.loose.get_or_insert_with(|| {
            let mut m = std::collections::HashMap::with_capacity(keys.len());
            for (i, k) in keys.iter().enumerate() {
                m.entry(loose_key(k)).and_modify(|v| *v = None).or_insert(Some(i));
            }
            m
        });
        let i = (*loose.get(&loose_key(key))?)?;
        let now = self.entries[i].file_id;
        (id == 0 || now == 0 || now == id).then_some(i)
    }
}

impl Tab {
    pub fn new(id: u64, loc: Location) -> Tab {
        Tab {
            id,
            loc,
            back: Vec::new(),
            fwd: Vec::new(),
            entries: Vec::new(),
            view: Vec::new(),
            cursor: 0,
            anchor: 0,
            scroll: 0.0,
            hscroll: 0.0,
            filter: String::new(),
            state: LoadState::Loading,
            generation: 0,
            rev: 0,
            sel_rev: 0,
            view_rev: 0,
            restore: None,
            message: None,
            loading_since: None,
            net_fix: None,
            offline: false,
            in_archive: false,
        }
    }

    pub fn entry_at(&self, vi: usize) -> Option<&Entry> {
        self.view.get(vi).map(|&i| &self.entries[i as usize])
    }

    pub fn cursor_entry(&self) -> Option<&Entry> {
        self.entry_at(self.cursor)
    }

    pub fn path_of(&self, e: &Entry) -> Option<String> {
        if let Some(t) = &e.target {
            return Some(t.to_string());
        }
        self.loc.dir().map(|d| util::join(d, &e.name_string()))
    }

    pub fn is_selected(&self, vi: usize) -> bool {
        self.entry_at(vi).is_some_and(|e| e.selected)
    }

    fn selected_iter(&self) -> impl Iterator<Item = &Entry> {
        self.view.iter().map(|&i| &self.entries[i as usize]).filter(|e| e.selected)
    }

    /// 선택된 항목의 전체 경로(보이는 순서). 선택이 없으면 커서 항목
    pub fn selected_paths(&self) -> Vec<String> {
        let mut v = self.marked_paths();
        if v.is_empty() {
            if let Some(p) = self.cursor_entry().and_then(|e| self.path_of(e)) {
                v.push(p);
            }
        }
        v
    }

    /// 실제로 고른 항목만(커서로 대신하지 않음). 지우기·잘라내기처럼 대상이 분명해야 하는 작업에 쓴다.
    /// 선택을 푼 뒤에도 커서는 남아 있어, 커서로 대신하면 방금 풀어 둔 파일이 지워질 수 있다
    pub fn marked_paths(&self) -> Vec<String> {
        self.selected_iter().filter_map(|e| self.path_of(e)).collect()
    }

    /// (선택 개수, 선택한 파일 크기 합)
    pub fn selection_stats(&self) -> (usize, u64) {
        self.selected_iter().fold((0, 0), |(n, s), e| (n + 1, if e.is_dir() { s } else { s + e.size }))
    }

    pub fn rebuild_view(&mut self, sort: Sort, show_hidden: bool) {
        let keep = self.view.get(self.cursor).copied();
        let keep_anchor = self.view.get(self.anchor).copied();
        // 맥에서 온 이름은 한글이 자모로 풀려(NFD) 있을 수 있다: 양쪽을 합친 꼴로 맞춰 비교한다 (loose_key와 같은 규칙)
        let needle = crate::hangul::compose(&self.filter.to_lowercase()).into_owned();
        let entries = &self.entries;
        let mut view: Vec<u32> = (0..entries.len() as u32)
            .filter(|&i| {
                let e = &entries[i as usize];
                (show_hidden || !e.is_hidden())
                    && (needle.is_empty() || crate::hangul::compose(&e.name_string().to_lowercase()).contains(&needle))
            })
            .collect();
        // "내 PC"는 사용자 폴더 → 드라이브 순서를 그대로 둔다
        if self.loc != Location::Computer {
            view.sort_by(|&a, &b| compare(&entries[a as usize], &entries[b as usize], sort));
        }
        // 화면에서 사라진 항목은 선택 해제해, 보이지 않는 파일이 지워지거나 옮겨지는 일을 막는다
        let mut visible = vec![false; entries.len()];
        for &i in &view {
            visible[i as usize] = true;
        }
        for (e, v) in self.entries.iter_mut().zip(visible) {
            if !v {
                e.selected = false;
            }
        }
        self.view = view;
        self.view_rev += 1;
        self.cursor = keep.and_then(|k| self.view.iter().position(|&i| i == k)).unwrap_or(0);
        // 범위 고르기(Shift+방향키)의 기준도 같은 항목을 따라간다: 번호만 남기면 정렬·필터 뒤에 엉뚱한 항목부터 고른다
        self.anchor = keep_anchor.and_then(|k| self.view.iter().position(|&i| i == k)).unwrap_or(self.cursor);
    }

    /// 새 목록을 적용하고 restore를 반영한다. 반영한 restore를 돌려준다
    pub fn set_entries(&mut self, entries: Vec<Entry>, sort: Sort, show_hidden: bool) -> Option<Restore> {
        self.entries = entries;
        self.rev += 1;
        self.state = LoadState::Ready;
        self.view.clear();
        self.cursor = 0;
        self.anchor = 0;
        let restore = self.restore.take();
        let mut cursor_entry = None;
        if let Some(r) = restore.as_ref().filter(|r| !r.selected.is_empty() || r.cursor.is_some()) {
            // 모두 고른 채 다시 읽어도(F5) 항목마다 목록 전체를 훑지 않게 이름 표를 한 번만 만든다
            let keys: Vec<String> = self.entries.iter().map(key_of).collect();
            let mut look = Lookup::new(&self.entries, &keys);
            let picked: Vec<usize> = r.selected.iter().enumerate().filter_map(|(k, name)| look.find(name, r.ids.get(k).copied().unwrap_or(0))).collect();
            cursor_entry = r.cursor.as_ref().and_then(|c| look.find(c, r.cursor_id));
            for i in picked {
                self.entries[i].selected = true;
            }
        }
        self.rebuild_view(sort, show_hidden);
        if let Some(r) = &restore {
            let found = cursor_entry.and_then(|i| self.view.iter().position(|&v| v as usize == i));
            self.cursor = found.unwrap_or(r.cursor_index.min(self.view.len().saturating_sub(1)));
            self.anchor = self.cursor;
            self.scroll = r.scroll;
        } else {
            self.scroll = 0.0;
        }
        restore
    }

    pub fn snapshot(&self) -> Restore {
        Restore {
            selected: self.entries.iter().filter(|e| e.selected).map(key_of).collect(),
            ids: self.entries.iter().filter(|e| e.selected).map(|e| e.file_id).collect(),
            cursor: self.cursor_entry().map(key_of),
            cursor_id: self.cursor_entry().map_or(0, |e| e.file_id),
            cursor_index: self.cursor,
            scroll: self.scroll,
            reveal: false,
            rename: false,
        }
    }

    pub fn clear_selection(&mut self) {
        let mut changed = false;
        for e in &mut self.entries {
            changed |= e.selected;
            e.selected = false;
        }
        if changed {
            self.sel_rev += 1;
        }
    }

    fn set_selected(&mut self, vi: usize, v: bool) {
        if let Some(&i) = self.view.get(vi) {
            let e = &mut self.entries[i as usize];
            if e.selected != v {
                e.selected = v;
                self.sel_rev += 1;
            }
        }
    }

    pub fn select_only(&mut self, vi: usize) {
        self.clear_selection();
        self.set_selected(vi, true);
        self.cursor = vi;
        self.anchor = vi;
    }

    pub fn toggle(&mut self, vi: usize) {
        let v = !self.is_selected(vi);
        self.set_selected(vi, v);
        self.cursor = vi;
        self.anchor = vi;
    }

    /// 커서 항목을 고르거나 푼다 (Ctrl+Space)
    pub fn toggle_cursor(&mut self) {
        if self.cursor < self.view.len() {
            self.toggle(self.cursor);
        }
    }

    pub fn select_range(&mut self, to: usize, additive: bool) {
        if !additive {
            self.clear_selection();
        }
        let (a, b) = if self.anchor <= to { (self.anchor, to) } else { (to, self.anchor) };
        for vi in a..=b.min(self.view.len().saturating_sub(1)) {
            self.set_selected(vi, true);
        }
        self.cursor = to;
    }

    /// 보이는 순서대로 선택 여부
    pub fn selection_mask(&self) -> Vec<bool> {
        (0..self.view.len()).map(|vi| self.is_selected(vi)).collect()
    }

    /// 끌어서 고르기: 끌기 전 선택(base)에 네모 상자 안 항목(inside)을 더한다
    pub fn select_marquee(&mut self, base: &[bool], inside: impl Fn(usize) -> bool) {
        for vi in 0..self.view.len() {
            let v = base.get(vi).copied().unwrap_or(false) || inside(vi);
            self.set_selected(vi, v);
        }
    }

    pub fn select_all(&mut self) {
        for k in 0..self.view.len() {
            self.set_selected(k, true);
        }
    }

    /// 키보드 커서 이동: Shift는 범위 선택, Ctrl은 선택을 유지한 채 커서만 이동
    pub fn move_cursor(&mut self, to: usize, shift: bool, ctrl: bool) {
        if self.view.is_empty() {
            return;
        }
        let to = to.min(self.view.len() - 1);
        if shift {
            self.select_range(to, ctrl);
        } else if ctrl {
            self.cursor = to;
        } else {
            self.select_only(to);
        }
    }

    pub fn nav_push(&mut self, loc: Location) {
        if self.loc != loc {
            let old = std::mem::replace(&mut self.loc, loc);
            self.back.push(old);
            if self.back.len() > 100 {
                self.back.remove(0);
            }
            self.fwd.clear();
        }
    }

    pub fn nav_back(&mut self) -> bool {
        match self.back.pop() {
            Some(prev) => {
                let cur = std::mem::replace(&mut self.loc, prev);
                self.fwd.push(cur);
                true
            }
            None => false,
        }
    }

    pub fn nav_forward(&mut self) -> bool {
        match self.fwd.pop() {
            Some(next) => {
                let cur = std::mem::replace(&mut self.loc, next);
                self.back.push(cur);
                true
            }
            None => false,
        }
    }

    /// 다른 위치로 이동할 때 목록 관련 상태를 비운다
    pub fn reset_view_state(&mut self) {
        self.entries.clear();
        self.rev += 1;
        self.view.clear();
        self.cursor = 0;
        self.anchor = 0;
        self.scroll = 0.0;
        self.hscroll = 0.0;
        self.filter.clear();
        self.message = None;
        self.restore = None;
    }
}

/// 상위 위치로 갈 때, 방금 있던 하위 항목을 선택하기 위한 이름(내 PC면 드라이브 경로)
pub fn child_toward(ancestor: &Location, current: &Location) -> Option<String> {
    let Location::Dir(cur) = current else { return None };
    match ancestor {
        Location::Computer => Some(util::segments(cur).first()?.1.clone()),
        Location::Start => None,
        Location::Dir(a) => {
            // 한글처럼 여러 바이트인 글자 가운데를 자르지 않게 글자 경계에서만 비교한다
            let head = cur.get(..a.len()).filter(|h| cur.len() > a.len() && util::eq_path(h, a))?;
            let rest = &cur[head.len()..];
            // "C:\tmp\a"는 "C:\tmp\ab"의 상위 폴더가 아니다 (구분자 바로 앞에서 끝나야 한다). 맥 경로는 '/'
            let sep = if cur.starts_with('/') { '/' } else { '\\' };
            if !a.ends_with(sep) && !rest.starts_with(sep) {
                return None;
            }
            rest.trim_start_matches(sep).split(sep).next().filter(|s| !s.is_empty()).map(String::from)
        }
    }
}

pub fn compare(a: &Entry, b: &Entry, sort: Sort) -> Ordering {
    // 폴더는 정렬 방향과 관계없이 항상 위
    match (a.is_dir(), b.is_dir()) {
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        _ => {}
    }
    let ord = match sort.key {
        SortKey::Name => natural(a, b),
        SortKey::Modified => a.modified.cmp(&b.modified).then_with(|| natural(a, b)),
        SortKey::Size => a.size.cmp(&b.size).then_with(|| natural(a, b)),
        SortKey::Type => cmp_ext(a.ext(), b.ext()).then_with(|| natural(a, b)),
    };
    if sort.desc { ord.reverse() } else { ord }
}

/// 탐색기와 같은 자연 정렬 ("file2" < "file10")
fn natural(a: &Entry, b: &Entry) -> Ordering {
    crate::natural::cmp_z(a.name_z(), b.name_z())
}

fn cmp_ext(a: &[u16], b: &[u16]) -> Ordering {
    let lower = |c: &u16| if (b'A' as u16..=b'Z' as u16).contains(c) { c + 32 } else { *c };
    a.iter().map(lower).cmp(b.iter().map(lower))
}

/// 파일 보기 방식 (탐색기의 보기 메뉴와 같은 순서)
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ViewMode {
    Huge,
    Large,
    Medium,
    Small,
    List,
    #[default]
    Details,
}

impl ViewMode {
    pub const ALL: [ViewMode; 6] = [ViewMode::Huge, ViewMode::Large, ViewMode::Medium, ViewMode::Small, ViewMode::List, ViewMode::Details];

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Huge => "아주 큰 아이콘",
            ViewMode::Large => "큰 아이콘",
            ViewMode::Medium => "보통 아이콘",
            ViewMode::Small => "작은 아이콘",
            ViewMode::List => "목록",
            ViewMode::Details => "자세히",
        }
    }

    /// 세션 파일 값. 0(자세히)과 1(큰 아이콘, 예전 썸네일)은 예전 파일과 같다
    pub fn code(self) -> u8 {
        match self {
            ViewMode::Details => 0,
            ViewMode::Large => 1,
            ViewMode::Huge => 2,
            ViewMode::Medium => 3,
            ViewMode::Small => 4,
            ViewMode::List => 5,
        }
    }

    pub fn from_code(c: u8) -> ViewMode {
        ViewMode::ALL.into_iter().find(|v| v.code() == c).unwrap_or_default()
    }
}

pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub sort: Sort,
    /// 수정한 날짜, 유형, 크기 열 너비(DIP)
    pub cols: [f32; 3],
    pub view: ViewMode,
}

/// 유형 열은 "Microsoft Excel 워크시트"가 잘리지 않는 너비
pub const DEFAULT_COLS: [f32; 3] = [DATE_AUTO, 180.0, 84.0];
/// 날짜 열 폭이 이 값(예전 기본값)이면 '자동': 그리는 쪽이 내용으로 잰 폭을 쓴다 (ui::resolve_cols).
/// 사용자가 끌어 바꾼 폭은 그대로 둔다
pub const DATE_AUTO: f32 = 140.0;

impl Pane {
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{ATTR_HIDDEN, Kind};

    /// 보일 이름이 따로 있는 폴더는 탭 제목이 그 이름이다 (대소문자 무시). 그 안의 폴더와 다른 폴더는 경로의 이름 그대로
    #[test]
    fn known_folders_are_titled_by_their_shown_name() {
        set_known_names([("Q:\\Users\\시험\\Downloads".to_string(), "다운로드".to_string()), ("Q:\\빈 이름".to_string(), String::new())]);
        assert_eq!(Location::Dir("Q:\\users\\시험\\downloads".into()).title(), "다운로드");
        assert_eq!(Location::Dir("Q:\\Users\\시험\\Downloads\\a".into()).title(), "a");
        assert_eq!(Location::Dir("Q:\\Users\\시험".into()).title(), "시험");
        assert_eq!(Location::Dir("Q:\\빈 이름".into()).title(), "빈 이름");
    }

    fn tab_with(names: &[(&str, Kind)]) -> Tab {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        let entries = names.iter().map(|(n, k)| Entry::from_str(n, *k)).collect();
        t.set_entries(entries, Sort::default(), false);
        t
    }

    fn names(t: &Tab) -> Vec<String> {
        t.view.iter().map(|&i| t.entries[i as usize].name_string()).collect()
    }

    /// Ctrl+화살표는 커서만 옮기고, Ctrl+Space가 커서 항목을 고르거나 풀어 여러 개를 모은다 (그 뒤 지우기·복사가 이 목록을 쓴다)
    #[test]
    fn ctrl_arrows_and_ctrl_space_collect_a_selection() {
        let mut t = tab_with(&[("a.txt", Kind::File), ("b.txt", Kind::File), ("c.txt", Kind::File), ("d.txt", Kind::File)]);
        t.move_cursor(0, false, false);
        t.move_cursor(2, false, true);
        let names = |t: &Tab| t.marked_paths().iter().map(|p| util::file_name(p).to_string()).collect::<Vec<_>>();
        assert_eq!(names(&t), ["a.txt"], "Ctrl+arrow moves the cursor only");
        t.toggle_cursor();
        t.move_cursor(3, false, true);
        t.toggle_cursor();
        assert_eq!(names(&t), ["a.txt", "c.txt", "d.txt"]);
        t.toggle_cursor();
        assert_eq!(names(&t), ["a.txt", "c.txt"], "Ctrl+Space again unselects");
    }

    #[test]
    fn sorts_dirs_first_and_naturally() {
        let t = tab_with(&[("file10.txt", Kind::File), ("b", Kind::Dir), ("file2.txt", Kind::File), ("A", Kind::Dir)]);
        assert_eq!(names(&t), ["A", "b", "file2.txt", "file10.txt"]);
    }

    #[test]
    fn descending_keeps_dirs_first() {
        let mut t = tab_with(&[("a.txt", Kind::File), ("z", Kind::Dir), ("b.txt", Kind::File)]);
        t.rebuild_view(Sort { key: SortKey::Name, desc: true }, false);
        assert_eq!(names(&t), ["z", "b.txt", "a.txt"]);
    }

    #[test]
    fn filter_hides_and_deselects() {
        let mut t = tab_with(&[("보고서.docx", Kind::File), ("사진.jpg", Kind::File), ("Report.pdf", Kind::File)]);
        t.select_all();
        t.filter = "보고".into();
        t.rebuild_view(Sort::default(), false);
        assert_eq!(names(&t), ["보고서.docx"]);
        assert_eq!(t.selection_stats().0, 1);
        assert_eq!(t.selected_paths(), ["C:\\t\\보고서.docx"]);
    }

    #[test]
    fn hidden_items_follow_toggle() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        let mut h = Entry::from_str(".secret", Kind::File);
        h.attrs = ATTR_HIDDEN;
        t.set_entries(vec![h, Entry::from_str("open.txt", Kind::File)], Sort::default(), false);
        assert_eq!(names(&t), ["open.txt"]);
        t.rebuild_view(Sort::default(), true);
        assert_eq!(t.view.len(), 2);
    }

    #[test]
    fn range_selection_with_shift() {
        let mut t = tab_with(&[("1", Kind::File), ("2", Kind::File), ("3", Kind::File), ("4", Kind::File)]);
        t.select_only(1);
        t.move_cursor(3, true, false);
        assert_eq!(t.selection_stats().0, 3);
        t.move_cursor(0, false, false);
        assert_eq!(t.selection_stats().0, 1);
    }

    /// 회귀: 파일을 고른 뒤 빈 곳 클릭·Esc로 선택을 풀면 지우기·잘라내기 대상이 없어야 한다
    #[test]
    fn cleared_selection_leaves_nothing_to_delete() {
        let mut t = tab_with(&[("a.txt", Kind::File), ("b.txt", Kind::File), ("c.txt", Kind::File)]);
        t.select_only(1);
        assert_eq!(t.marked_paths(), ["C:\\t\\b.txt"]);
        t.clear_selection();
        assert!(t.marked_paths().is_empty());
        // 열기·복사처럼 되돌릴 수 있는 작업은 지금처럼 커서 항목을 쓴다
        assert_eq!(t.selected_paths(), ["C:\\t\\b.txt"]);
        // 방향키로 고르면 다시 대상이 된다
        t.move_cursor(2, false, false);
        assert_eq!(t.marked_paths(), ["C:\\t\\c.txt"]);
        // 폴더를 막 연 상태(커서만 첫 줄)도 대상이 없다
        assert!(tab_with(&[("x.txt", Kind::File)]).marked_paths().is_empty());
    }

    #[test]
    fn restore_reselects_by_name_after_reload() {
        let mut t = tab_with(&[("a", Kind::File), ("b", Kind::File), ("c", Kind::File)]);
        t.select_only(1);
        t.restore = Some(t.snapshot());
        let fresh = vec![Entry::from_str("c", Kind::File), Entry::from_str("new", Kind::File), Entry::from_str("b", Kind::File), Entry::from_str("a", Kind::File)];
        t.set_entries(fresh, Sort::default(), false);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "b");
        assert_eq!(t.selection_stats().0, 1);
    }

    /// 이름과 파일 번호로 만든 항목 (맥의 목록처럼)
    fn with_id(name: &str, id: u64) -> Entry {
        let mut e = Entry::from_str(name, Kind::File);
        e.file_id = id;
        e
    }

    /// 회귀: 대소문자만 다른 두 파일(대소문자를 가리는 볼륨) 가운데 하나만 골랐으면 다시 읽은 뒤에도 그 하나만 골라져 있다
    #[test]
    fn restore_matches_the_exact_name_before_other_cases() {
        let pair = || vec![with_id("Photo.JPG", 11), with_id("photo.jpg", 22), with_id("메모.txt", 33)];
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(pair(), Sort::default(), false);
        let vi = names(&t).iter().position(|n| n == "Photo.JPG").unwrap();
        t.select_only(vi);
        t.restore = Some(t.snapshot());
        t.set_entries(pair(), Sort::default(), false);
        let selected: Vec<String> = t.entries.iter().filter(|e| e.selected).map(Entry::name_string).collect();
        assert_eq!(selected, ["Photo.JPG"]);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "Photo.JPG");
    }

    /// 대소문자만 다른 이름으로 되살리기: 하나뿐일 때만, 파일 번호를 알면 같은 파일일 때만
    #[test]
    fn restore_accepts_another_case_only_when_it_is_the_same_item() {
        let load = |entries: Vec<Entry>, restore: Restore| {
            let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
            t.restore = Some(restore);
            t.set_entries(entries, Sort::default(), false);
            (t.selection_stats().0, t.cursor_entry().map(Entry::name_string))
        };
        // 이름만 아는 경우(직접 친 경로, 위로 갈 때 떠난 폴더): 대소문자만 다른 것이 하나면 고르고, 둘이면 어느 것인지 몰라 고르지 않는다
        assert_eq!(load(vec![with_id("a", 1), with_id("Photo.JPG", 2)], Restore::select("PHOTO.jpg")), (1, Some("Photo.JPG".to_string())));
        assert_eq!(load(vec![with_id("a", 1), with_id("Photo.JPG", 2), with_id("photo.jpg", 3)], Restore::select("PHOTO.jpg")).0, 0);
        // 고른 파일이 없어지고 대소문자만 다른 딴 파일이 남았으면 그 파일을 고르지 않는다
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(vec![with_id("Photo.JPG", 11), with_id("photo.jpg", 22)], Sort::default(), false);
        let vi = names(&t).iter().position(|n| n == "Photo.JPG").unwrap();
        t.select_only(vi);
        let snap = t.snapshot();
        assert_eq!((snap.ids.clone(), snap.cursor_id), (vec![11], 11));
        assert_eq!(load(vec![with_id("photo.jpg", 22)], snap.clone()).0, 0);
        // 같은 파일의 대소문자만 바뀌었으면(파일 번호가 같다) 그대로 고른다
        assert_eq!(load(vec![with_id("PHOTO.JPG", 11)], snap.clone()), (1, Some("PHOTO.JPG".to_string())));
        // 파일 번호를 모르는 목록(Windows)은 이름만으로 고른다
        assert_eq!(load(vec![with_id("photo.jpg", 0)], snap).0, 1);
    }

    /// 검색 결과(한글을 합친 꼴의 이름)로 폴더를 열면, 자모가 나뉜 꼴로 저장된 그 항목을 고른다
    #[test]
    fn restore_finds_a_decomposed_hangul_name() {
        // 주간보고.txt (나뉜 꼴)
        let nfd = "\u{110C}\u{116E}\u{1100}\u{1161}\u{11AB}\u{1107}\u{1169}\u{1100}\u{1169}.txt";
        let mut t = Tab::new(1, Location::Dir("/t".into()));
        t.restore = Some(Restore::select("주간보고.txt"));
        t.set_entries(vec![with_id("a.txt", 1), with_id(nfd, 2)], Sort::default(), false);
        assert_eq!(t.cursor_entry().map(Entry::name_string).as_deref(), Some(nfd));
        assert_eq!(t.selection_stats().0, 1);
    }

    /// 빠른 필터: 자모가 나뉜 꼴로 저장된 이름도 합친 꼴로 친 글자로 찾는다
    #[test]
    fn quick_filter_matches_a_decomposed_hangul_name() {
        let nfd = "\u{110C}\u{116E}\u{1100}\u{1161}\u{11AB}\u{1107}\u{1169}\u{1100}\u{1169}.txt";
        let mut t = Tab::new(1, Location::Dir("/t".into()));
        t.set_entries(vec![with_id("a.txt", 1), with_id(nfd, 2)], Sort::default(), false);
        t.filter = "주간".into();
        t.rebuild_view(Sort::default(), false);
        assert_eq!(t.view.len(), 1);
    }

    /// 정렬이 바뀌어도 범위 고르기의 기준은 같은 항목에 남는다
    #[test]
    fn the_range_anchor_follows_its_item_across_a_resort() {
        let mut t = Tab::new(1, Location::Dir("/t".into()));
        t.set_entries(vec![with_id("a.txt", 1), with_id("b.txt", 2), with_id("c.txt", 3)], Sort::default(), false);
        t.anchor = 0; // a.txt
        t.cursor = 2; // c.txt
        let mut desc = Sort::default();
        desc.desc = !desc.desc;
        t.rebuild_view(desc, false);
        assert_eq!(t.entries[t.view[t.anchor] as usize].name_string(), "a.txt");
        assert_eq!(t.entries[t.view[t.cursor] as usize].name_string(), "c.txt");
    }

    /// 성능 측정: QP_BENCH_DIR 폴더를 열거·정렬·필터하는 시간 (cargo test --release -- --ignored --nocapture)
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn bench_list_sort_filter() {
        let Ok(dir) = std::env::var("QP_BENCH_DIR") else { return };
        let t0 = std::time::Instant::now();
        let entries = crate::listing::list_dir(&dir).unwrap();
        let t1 = std::time::Instant::now();
        let n = entries.len();
        let mut t = Tab::new(1, Location::Dir(dir));
        t.set_entries(entries, Sort::default(), false);
        let t2 = std::time::Instant::now();
        t.filter = "_1999".into();
        t.rebuild_view(Sort::default(), false);
        let t3 = std::time::Instant::now();
        println!("{n} entries: list {:?}, sort {:?}, filter {:?} ({} matches)", t1 - t0, t2 - t1, t3 - t2, t.view.len());
    }

    /// 성능: 1만 개를 모두 고른 채 다시 읽을 때(F5) 고른 항목을 이름으로 되살리는 시간
    /// (cargo test --release bench_reload_all_selected -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn bench_reload_all_selected() {
        let names: Vec<String> = (0..10_000).map(|i| format!("파일_{i:05}.txt")).collect();
        let make = || names.iter().map(|n| Entry::from_str(n, Kind::File)).collect::<Vec<_>>();
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(make(), Sort::default(), false);
        t.select_all();
        for round in 1..=3 {
            t.restore = Some(t.snapshot());
            let fresh = make();
            let t0 = std::time::Instant::now();
            t.set_entries(fresh, Sort::default(), false);
            let took = t0.elapsed();
            assert_eq!(t.selection_stats().0, 10_000);
            println!("round {round}: reload with 10000 selected: {took:?}");
        }
    }

    /// 회귀: 한글 이름 폴더 사이를 뒤로 갈 때 글자 가운데를 잘라 꺼지지 않는다. 이름이 겹치는 형제 폴더는 상위가 아니다
    #[test]
    fn child_toward_is_safe_with_korean_names() {
        let d = |s: &str| Location::Dir(s.to_string());
        // "C:\tmp\a"는 8바이트이고 "C:\tmp\한글"의 8바이트째는 '한'의 가운데다
        assert_eq!(child_toward(&d("C:\\tmp\\a"), &d("C:\\tmp\\한글")), None);
        assert_eq!(child_toward(&d("C:\\tmp\\a"), &d("C:\\tmp\\ab")), None);
        assert_eq!(child_toward(&d("C:\\tmp\\a"), &d("C:\\tmp\\ab\\c")), None);
        assert_eq!(child_toward(&d("C:\\tmp"), &d("C:\\tmp\\한글\\사진")).as_deref(), Some("한글"));
        assert_eq!(child_toward(&d("C:\\TMP"), &d("C:\\tmp\\a")).as_deref(), Some("a"));
        assert_eq!(child_toward(&d("C:\\"), &d("C:\\사용자\\hong")).as_deref(), Some("사용자"));
        assert_eq!(child_toward(&d("\\\\서버\\공유"), &d("\\\\서버\\공유\\사진\\2024")).as_deref(), Some("사진"));
        assert_eq!(child_toward(&d("\\\\서버\\공유"), &d("\\\\서버\\공유2\\사진")), None);
    }

    /// 맥 경로: '/' 구분자, 루트 '/'
    #[test]
    fn child_toward_on_mac_paths() {
        let d = |s: &str| Location::Dir(s.to_string());
        assert_eq!(child_toward(&d("/tmp/a"), &d("/tmp/한글")), None);
        assert_eq!(child_toward(&d("/tmp/a"), &d("/tmp/ab/c")), None);
        assert_eq!(child_toward(&d("/tmp"), &d("/tmp/한글/사진")).as_deref(), Some("한글"));
        assert_eq!(child_toward(&d("/"), &d("/Users/hong")).as_deref(), Some("Users"));
    }

    #[test]
    fn history_back_and_forward() {
        let mut t = Tab::new(1, Location::Computer);
        t.nav_push(Location::Dir("C:\\".into()));
        t.nav_push(Location::Dir("C:\\Users".into()));
        assert!(t.nav_back());
        assert_eq!(t.loc, Location::Dir("C:\\".into()));
        assert!(t.nav_forward());
        assert_eq!(t.loc, Location::Dir("C:\\Users".into()));
        assert!(!t.nav_forward());
    }

    /// 탭 위치는 세션 글자로 저장·복원된다 (시작 화면·내 PC·폴더)
    #[test]
    fn locations_round_trip_through_the_session() {
        for loc in [Location::Start, Location::Computer, Location::Dir("C:\\작업\\a=b".into())] {
            assert_eq!(Location::from_session(&loc.to_session()), loc);
        }
        assert_eq!(Location::from_session(""), Location::Computer);
        assert_eq!(Location::Start.dir(), None);
    }

    /// 세션 파일의 보기 값: 예전 파일(0 자세히, 1 썸네일)은 그대로 읽히고, 모든 보기가 저장·복원된다
    #[test]
    fn view_codes_round_trip_and_keep_old_values() {
        assert_eq!(ViewMode::from_code(0), ViewMode::Details);
        assert_eq!(ViewMode::from_code(1), ViewMode::Large);
        assert_eq!(ViewMode::from_code(99), ViewMode::Details);
        for v in ViewMode::ALL {
            assert_eq!(ViewMode::from_code(v.code()), v);
        }
    }
}
