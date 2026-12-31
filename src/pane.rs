//! 패널·탭 상태: 위치와 방문 기록, 정렬, 필터, 선택

use crate::group::{GroupKey, Grouping, Section};
use crate::listing::Entry;
use crate::util;
use std::cmp::Ordering;
use std::sync::RwLock;

mod tree;
pub use tree::{TreeRow, key as tree_key, outermost};

/// 운영 체제가 다른 이름으로 보여 주는 폴더: (소문자로 바꾼 경로, 보일 이름). Windows의 사용자 폴더("Downloads" → "다운로드")
static KNOWN_NAMES: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());
/// 번호로만 된 Link 폴더들: (소문자로 바꾼 경로, Link 이름)
static LINK_NAMES: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

/// 보일 이름이 따로 있는 폴더들을 알려 준다 (앱이 시작할 때 한 번). 경로 그대로의 이름과 같은 것은 넣지 않아도 된다
pub fn set_known_names(names: impl IntoIterator<Item = (String, String)>) {
    if let Ok(mut known) = KNOWN_NAMES.write() {
        *known = names.into_iter().filter(|(_, name)| !name.is_empty()).map(|(path, name)| (path.to_lowercase(), name)).collect();
    }
}

/// 번호로만 된 Link 폴더(C:\LINK\01)의 보일 이름을 알려 준다 (Spaces::shown_names). Link 기록이 바뀔 때마다 부른다
pub fn set_link_names(names: Vec<(String, String)>) {
    if let Ok(mut links) = LINK_NAMES.write() {
        *links = names.into_iter().map(|(path, name)| (path.to_lowercase(), name)).collect();
    }
}

/// 그 폴더의 보일 이름 (따로 없으면 None). 탭 제목과 경로 줄이 쓴다
pub fn known_name(path: &str) -> Option<String> {
    let lower = std::cell::OnceCell::new();
    [&KNOWN_NAMES, &LINK_NAMES].into_iter().find_map(|names| {
        let names = names.read().ok()?;
        names.iter().find(|(p, _)| p.len() == path.len() && p == lower.get_or_init(|| path.to_lowercase())).map(|(_, name)| name.clone())
    })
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

/// 정렬 메뉴의 기준. SortKey(열 머리글의 네 기준)와 같은 값을 쓰고 그 뒤에 메뉴로만 고르는 기준이 붙는다.
/// SortKey에 값을 더하지 않고 따로 둔 까닭: 맥 앱이 SortKey를 빠짐없이 가려 쓰고 있어, 더하면 맥 빌드가 깨진다
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum OrderKey {
    #[default]
    Name,
    Modified,
    Type,
    Size,
    /// 만든 날짜. 열 머리글에는 없고 정렬 메뉴로 고른다. 고르면 날짜 열이 만든 날짜를 보인다
    Created,
}

impl OrderKey {
    /// 정렬 메뉴에 보이는 순서 (탐색기와 같다)
    pub const ALL: [OrderKey; 5] = [OrderKey::Name, OrderKey::Modified, OrderKey::Type, OrderKey::Size, OrderKey::Created];

    /// 세션 파일 값 (SortKey와 같은 숫자). 모르는 값은 이름
    pub fn from_u8(v: u8) -> OrderKey {
        OrderKey::ALL.into_iter().find(|k| k.to_u8() == v).unwrap_or_default()
    }

    pub fn to_u8(self) -> u8 {
        self as u8
    }

    pub fn label(self) -> &'static str {
        match self {
            OrderKey::Name => "이름",
            OrderKey::Modified => "수정한 날짜",
            OrderKey::Type => "유형",
            OrderKey::Size => "크기",
            OrderKey::Created => "만든 날짜",
        }
    }

    /// 처음 고를 때의 방향: 날짜·크기는 큰 값(최신·큰 파일)부터 보는 경우가 많다
    pub fn starts_desc(self) -> bool {
        matches!(self, OrderKey::Modified | OrderKey::Size | OrderKey::Created)
    }

    /// 열 머리글·정렬 칩에서 이 기준을 나타내는 자리. 만든 날짜는 날짜 열에 보인다
    pub fn column(self) -> SortKey {
        match self {
            OrderKey::Name => SortKey::Name,
            OrderKey::Modified | OrderKey::Created => SortKey::Modified,
            OrderKey::Type => SortKey::Type,
            OrderKey::Size => SortKey::Size,
        }
    }
}

impl From<SortKey> for OrderKey {
    fn from(k: SortKey) -> OrderKey {
        match k {
            SortKey::Name => OrderKey::Name,
            SortKey::Modified => OrderKey::Modified,
            SortKey::Type => OrderKey::Type,
            SortKey::Size => OrderKey::Size,
        }
    }
}

/// 목록 순서를 정하는 설정 (칸마다 하나). 순서의 층은 order에 있다
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Arrange {
    pub key: OrderKey,
    pub desc: bool,
    /// 분류 방법 (묶음). 묶음 안의 순서는 key·desc가 정한다
    pub group: GroupKey,
}

impl Arrange {
    /// 세션 파일의 정렬 값(sort_key)에서: 아래 네 비트는 정렬 기준, 위 네 비트는 분류 방법.
    /// 분류를 모르는 버전(맥 앱 포함)은 16 이상을 모르는 기준으로 읽어 이름순으로 연다
    pub fn from_code(code: u8, desc: bool) -> Arrange {
        Arrange { key: OrderKey::from_u8(code & 15), desc, group: GroupKey::from_u8(code >> 4) }
    }

    /// 세션 파일에 적을 정렬 값 (from_code의 거꾸로)
    pub fn code(self) -> u8 {
        self.key.to_u8() | (self.group.to_u8() << 4)
    }

    /// 열 머리글·정렬 칩의 자리(col)를 누르면 고르는 기준: 만든 날짜로 보는 동안에는 날짜 자리가 만든 날짜다
    pub fn key_at(self, col: SortKey) -> OrderKey {
        if col == SortKey::Modified && self.key == OrderKey::Created { OrderKey::Created } else { col.into() }
    }

    /// 날짜 열에 보일 때: 만든 날짜로 보는 동안에는 만든 때 (모르면 0), 아니면 수정한 때
    pub fn date_of(self, e: &Entry) -> u64 {
        if self.key == OrderKey::Created { e.created } else { e.modified }
    }

    /// 기준을 고른다 (열 머리글·정렬 칩·정렬 메뉴): 같은 기준이면 방향을 뒤집고, 다른 기준이면 그 기준의 처음 방향으로
    pub fn toggled(self, key: OrderKey) -> Arrange {
        if self.key == key { Arrange { desc: !self.desc, ..self } } else { Arrange { key, desc: key.starts_desc(), ..self } }
    }

    /// 열 머리글에 표시할 정렬 (화살표가 붙는 열과 방향)
    pub fn header(self) -> Sort {
        Sort { key: self.key.column(), desc: self.desc }
    }
}

impl From<Sort> for Arrange {
    fn from(s: Sort) -> Arrange {
        Arrange { key: s.key.into(), desc: s.desc, group: GroupKey::None }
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
    /// 이 폴더에서 맨 위에 고정한 이름들 (top_key 꼴). 앱이 목록을 적용하기 전에 넣어 두면 set_entries가 항목에 표시한다
    pub tops: std::collections::HashSet<String>,
    /// 트리 보기의 펼친 폴더마다 고정한 이름들 (tree::key(폴더) → top_key 꼴, #180). Windows 앱이 set_sub_tops로 넣는다.
    /// 비어 있으면 하위 항목은 고정으로 보이지 않는다 (맥 앱은 넣지 않는다)
    sub_tops: std::collections::HashMap<String, std::collections::HashSet<String>>,
    /// 지금 view를 만든 순서 설정 (rebuild_view가 적는다). 그리는 쪽이 어느 기준으로 늘어놓았는지 볼 때 쓴다
    pub arranged: Arrange,
    /// 분류 방법을 켰을 때의 묶음들 (view의 구간과 머리글 이름). 끄면 비어 있다. rebuild_view가 만든다
    pub sections: Vec<Section>,
    /// 트리 보기 (#150): 켜 있으면 펼친 폴더의 하위 항목을 view에 넣는다. 앱이 칸의 보기에 맞춰 둔다
    pub tree: bool,
    /// 펼친 폴더 (tree::key → 전체 경로). 다른 보기로 바꿔도 남는다
    pub expanded: std::collections::HashMap<String, String>,
    /// tree가 켜 있을 때 view와 같은 길이: 줄마다 단계와 가지 선 (그리는 쪽이 쓴다). 꺼 있으면 비어 있다
    pub tree_rows: Vec<TreeRow>,
    /// 폴더마다 펼쳐 둔 것 (tree::key(폴더) → 펼친 폴더의 전체 경로). 다른 폴더에 갔다가 돌아오면 다시 편다. 앱이 켜 있는 동안만
    pub tree_memory: std::collections::HashMap<String, Vec<String>>,
    /// 트리 보기: 펼친 폴더를 다시 읽어 이 경로가 보이면 고른다 (하위 항목의 이름을 바꾼 뒤)
    pub select_later: Option<String>,
    /// 하위 항목을 읽어 넣은 펼친 폴더 (tree::key). 아직 읽지 않은 펼친 폴더는 그 안에서 펼쳐 둔 것을 버리지 않는다
    tree_loaded: std::collections::HashSet<String>,
    /// 마지막으로 view를 만들 때 숨김 항목을 보였는지 (트리를 펴고 접을 때 같은 설정으로 다시 늘어놓는다)
    shown_hidden: bool,
    /// 이 폴더가 묶인 공유 공간(#145)의 구역들 (Entry.zone = 번호 + 1). 구역 항목은 entries 뒤쪽에 있다
    pub zones: Vec<Zone>,
    /// 폴더 목록을 반영할 때 찾지 못한 공유 구역 항목의 되살리기 (이름을 바꾼 공유 파일). 그 구역을 다시 읽을 때 쓴다
    pub zone_restore: Option<Restore>,
}

/// 공유 구역 하나: 공유 폴더를 목록 맨 아래 머리글 아래에 보여 준다.
/// Link 폴더를 직접 열었을 때는 거꾸로, 그 Link에 묶인 폴더마다 구역 하나다 (member, #168)
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    /// 공유 공간 이름 (member면 묶인 폴더의 이름)
    pub name: String,
    /// 공유 폴더 (읽은 경로. member면 묶인 폴더)
    pub folder: String,
    /// 그 Link가 이은 폴더 수: 머리글의 아이콘이 둘인지 셋 이상인지 알린다 (member면 0)
    pub linked: usize,
    /// 묶인 폴더를 보이는 구역인지 (Link 폴더를 연 탭)
    pub member: bool,
    pub state: ZoneState,
    /// 접어 두면 항목을 보이지 않고 머리글만 둔다 (탭이 열려 있는 동안 기억한다)
    pub collapsed: bool,
    /// 너무 많아 보이지 않은 항목 수 (ZONE_SHOW를 넘은 것. rebuild_view가 적는다)
    pub cut: usize,
    /// 함께 읽어 섞어 보이는 범위 폴더들 (#168: 몇 폴더에서만 보이는 파일. Entry.part = 번호 + 1)
    pub parts: Vec<ZonePart>,
}

/// 공유 구역에 섞어 보이는 범위 폴더 하나 (#168)
#[derive(Debug, Clone, PartialEq)]
pub struct ZonePart {
    pub folder: String,
    /// 그 안의 줄마다 붙일 이름표: 이 폴더 말고 누구와 함께 보는지 ("봄과"). 모두가 보면 None
    pub tag: Option<String>,
}

/// 한 탭에서 바뀌는 것을 지켜보는 구역 수 (펼친 것 가운데 앞에서부터). 그 뒤의 구역은 새로 고쳐야 바뀐 것이 보인다.
/// 셋이던 때는 폴더를 넷 넘게 이으면 뒤의 폴더에서 바뀐 이름이 F5를 눌러야 보였다
pub const ZONE_WATCH: usize = 16;

/// 공유 구역 하나에 보이는 항목 수 (그보다 많으면 공유 폴더를 열어서 본다)
pub const ZONE_SHOW: usize = 500;

/// 공유 구역을 읽은 결과. Ready가 아니면 머리글에 그 까닭을 보이고 항목은 없다
#[derive(Debug, Clone, PartialEq)]
pub enum ZoneState {
    Loading,
    Ready,
    /// 다른 서버에 있어 저절로 읽지 않았다: 머리글을 누르면 읽는다
    Ask,
    /// 공유 폴더를 찾을 수 없다 (지워졌거나 옮겨졌는데 찾지 못함)
    Missing,
    /// 드라이브·네트워크에 닿지 않는다
    Unreachable,
    /// 그 자리에 다른 것(연결·다른 폴더)이 있어 읽지 않았다
    Replaced,
    /// 읽지 못했다 (까닭)
    Error(String),
}

impl Zone {
    pub fn new(name: &str, folder: &str, state: ZoneState) -> Zone {
        Zone { name: name.to_string(), folder: folder.to_string(), linked: 0, member: false, state, collapsed: false, cut: 0, parts: Vec::new() }
    }

    /// 묶인 폴더를 보이는 구역
    pub fn of_member(name: &str, folder: &str, state: ZoneState) -> Zone {
        Zone { member: true, ..Zone::new(name, folder, state) }
    }

    /// dir이 이 구역이 읽어 보이는 폴더(공유 폴더나 섞어 보이는 범위 폴더)인지
    pub fn shows(&self, dir: &str) -> bool {
        self.state == ZoneState::Ready && (util::eq_path(&self.folder, dir) || self.parts.iter().any(|p| util::eq_path(&p.folder, dir)))
    }

    /// 머리글 이름: Link 이름이나 묶인 폴더의 이름. Link인 것은 글자가 아니라 이름 앞의 아이콘으로 알린다 (ui::paint)
    pub fn title(&self) -> &str {
        &self.name
    }

    /// 머리글 메뉴로 그 폴더를 열어도 되는지 (#168). 찾지 못했거나, Link 폴더 자리에 다른 것(연결·다른 폴더)이 있으면 열지 않는다.
    /// 묶인 폴더는 사용자가 고른 폴더 그대로라, 연결(정션)이어도 눌러서 여는 것은 막지 않는다
    pub fn openable(&self) -> bool {
        match self.state {
            ZoneState::Missing => false,
            ZoneState::Replaced => self.member,
            _ => true,
        }
    }

    /// 머리글의 개수 자리에 보일 말 (n: 그 구역의 항목 수). Ready면 개수만: 비었거나 걸러졌어도 설명을 붙이지 않는다 (사용자가 뺐다).
    /// 접었으면 "접힘", 다 보이지 않으면 "보인 수/모두"
    pub fn status(&self, n: usize) -> String {
        match &self.state {
            ZoneState::Loading => "읽는 중…".to_string(),
            ZoneState::Ready if self.collapsed => format!("{n} · 접힘"),
            ZoneState::Ready if self.cut > 0 => format!("{ZONE_SHOW}/{}", n + self.cut),
            ZoneState::Ready => n.to_string(),
            ZoneState::Ask => "눌러서 열기".to_string(),
            ZoneState::Missing => "폴더를 찾을 수 없어요".to_string(),
            ZoneState::Unreachable => "연결되지 않았어요".to_string(),
            ZoneState::Replaced if self.member => "다른 곳으로 이어진 폴더예요".to_string(),
            ZoneState::Replaced => "그 자리에 다른 폴더가 있어요".to_string(),
            ZoneState::Error(why) => why.clone(),
        }
    }
}

/// 맨 위 고정에서 이름을 견주는 꼴: 대소문자와 한글 자모 나뉨을 가리지 않는다 (되살리기의 느슨한 이름과 같은 규칙)
pub fn top_key(name: &str) -> String {
    loose_key(name)
}

/// 보이는 줄(view) 맨 앞의 고정 묶음 길이: 맨 위 단계의 고정한 항목들과 그 사이에 펼친 하위 항목들.
/// 하위 항목은 늘 부모 바로 아래에 있어, 고정한 폴더를 펼치면 그 하위 항목도 묶음에 든다.
/// 펼친 하위 폴더 안에서 고정한 항목(#180)은 그 단계 맨 위로만 오고 이 묶음을 늘리지 않는다
fn pinned_band(entries: &[Entry], view: &[u32]) -> usize {
    let top = |i: u32| entries[i as usize].top && entries[i as usize].depth == 0;
    if !view.first().is_some_and(|&i| top(i)) {
        return 0;
    }
    view.iter().take_while(|&&i| top(i) || entries[i as usize].depth > 0).count()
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
    crate::hangul::fold(name)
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

/// 걸러 보기(이 폴더에서 거르기)에 친 글자를 맞춰 볼 꼴로: 소문자, 한글은 합친 꼴.
/// 맥에서 온 이름은 한글이 자모로 풀려(NFD) 있을 수 있어 양쪽을 합친 꼴로 맞춰 비교한다 (loose_key와 같은 규칙)
pub fn filter_needle(typed: &str) -> String {
    crate::hangul::fold(typed)
}

/// 이름이 걸러 보기에 맞는지 (needle은 filter_needle이 만든 것. 비어 있으면 모두 맞는다)
pub fn filter_matches(name: &str, needle: &str) -> bool {
    needle.is_empty() || crate::hangul::fold(name).contains(needle)
}

impl Entry {
    /// 거르지 않을 때는 모든 항목의 UTF-16 이름을 문자열로 바꿀 필요가 없다
    pub fn matches_filter(&self, needle: &str) -> bool {
        needle.is_empty() || filter_matches(&self.name_string(), needle)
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
            tops: std::collections::HashSet::new(),
            sub_tops: std::collections::HashMap::new(),
            arranged: Arrange::default(),
            sections: Vec::new(),
            zones: Vec::new(),
            zone_restore: None,
            tree: false,
            expanded: std::collections::HashMap::new(),
            tree_rows: Vec::new(),
            tree_memory: std::collections::HashMap::new(),
            tree_loaded: std::collections::HashSet::new(),
            select_later: None,
            shown_hidden: false,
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

    /// 그 경로의 항목이 보이는 목록의 몇 번째인지 (#145: 공유 구역에 같은 이름이 있을 수 있어 이름이 아니라 경로로 찾는다)
    pub fn view_index_of(&self, path: &str) -> Option<usize> {
        let k = tree_key(path);
        self.view.iter().position(|&i| self.path_key(&self.entries[i as usize]).as_ref() == Some(&k))
    }

    /// 하위 항목과 공유 구역에는 전체 경로가 이미 있다. 비교할 때 원문까지 복사하지 않는다
    fn path_key(&self, e: &Entry) -> Option<String> {
        match e.target.as_deref() {
            Some(path) => Some(tree_key(path)),
            None => self.path_of(e).map(|p| tree_key(&p)),
        }
    }

    /// 이름을 바꾼 뒤 그 항목을 고를 때 쓸 이름 (Restore::select에 넘긴다): 이 폴더의 항목은 새 이름,
    /// 공유 구역의 항목은 공유 폴더 안의 전체 경로 (같은 이름의 이 폴더 항목을 고르지 않게)
    pub fn restore_key(&self, path: &str, new_name: &str) -> String {
        match util::parent(path) {
            Some(dir) if !self.loc.dir().is_some_and(|d| util::eq_path(d, &dir)) => util::join(&dir, new_name),
            _ => new_name.to_string(),
        }
    }

    /// 커서가 그 항목에 있는지. key는 restore_key가 만든 것 (이 폴더의 항목은 이름, 공유 구역의 항목은 전체 경로)
    pub fn cursor_is(&self, key: &str) -> bool {
        self.cursor_entry().is_some_and(|e| key_of(e).to_lowercase() == key.to_lowercase())
    }

    /// 그 폴더가 이 탭이 보이는 곳인지: 탭의 폴더나 읽은 공유 구역의 공유 폴더(섞어 보이는 범위 폴더까지)
    pub fn shows_dir(&self, dir: &str) -> bool {
        self.loc.dir().is_some_and(|d| util::eq_path(d, dir)) || self.zones.iter().any(|z| z.shows(dir))
    }

    /// 공유 구역의 항목에 붙일 이름표 (#168): 몇 폴더에서만 보이는 파일이면 누구와 함께 보는지. 없으면 None
    pub fn scope_tag(&self, e: &Entry) -> Option<&str> {
        let z = self.zones.get((e.zone as usize).checked_sub(1)?)?;
        z.parts.get((e.part as usize).checked_sub(1)?)?.tag.as_deref()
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

    /// 고정한 이름(tops)을 항목에 표시한다. 고정이 없는 폴더는 이름을 만들지 않고 지우기만 한다.
    /// 트리 보기의 펼친 하위 항목은 그 부모 폴더에 고정한 이름(sub_tops)으로 표시한다 (#180). 공유 구역의 항목은 고정하지 않는다
    fn mark_tops(&mut self) {
        let (tops, subs) = (&self.tops, &self.sub_tops);
        for e in &mut self.entries {
            e.top = if e.depth == 0 {
                !tops.is_empty() && e.target.is_none() && tops.contains(&top_key(&e.name_string()))
            } else {
                !subs.is_empty() && e.zone == 0 && tree::sub_top(subs, e)
            };
        }
    }

    /// 이 폴더의 고정한 이름을 바꾼다 (고정·풀기, 이름 바꾸기 따라가기). 바뀌었으면 true: 부른 쪽이 rebuild_view를 부른다
    pub fn set_tops(&mut self, tops: std::collections::HashSet<String>) -> bool {
        if self.tops == tops {
            return false;
        }
        self.tops = tops;
        self.mark_tops();
        true
    }

    /// 보이는 목록 맨 앞의 고정한 항목 수 (order가 고정한 항목을 맨 앞에 모은다). 목록 배치가 그만큼을 따라오는 묶음으로 둔다 (ui::sections)
    pub fn pinned(&self) -> usize {
        pinned_band(&self.entries, &self.view)
    }

    /// 걸러 보기·숨김으로 거르고 순서(order)대로 늘어놓는다. 맥 앱은 Sort를, Windows는 Arrange를 넘긴다
    pub fn rebuild_view(&mut self, arrange: impl Into<Arrange>, show_hidden: bool) {
        let arrange = arrange.into();
        self.arranged = arrange;
        self.shown_hidden = show_hidden;
        let keep = self.view.get(self.cursor).copied();
        let keep_anchor = self.view.get(self.anchor).copied();
        let needle = filter_needle(&self.filter);
        let entries = &self.entries;
        // 트리 보기: 펼친 폴더의 하위 항목도 거른다. 맞는 하위 항목을 품은 폴더는 이름이 맞지 않아도 남는다 (tree)
        let shows = |e: &Entry| show_hidden || !e.is_hidden();
        let plan = self.tree_on().then(|| tree::Plan::new(entries, &self.expanded, &needle, shows));
        // 접어 둔 공유 구역(#145)의 항목은 보이지 않는다
        let zones = &self.zones;
        let folded = |z: u8| z > 0 && zones.get(z as usize - 1).is_none_or(|z| z.collapsed);
        // 거르는 글자를 칠 때마다 줄 번호 배열을 새로 만들지 않는다. 훨씬 작은 폴더로 옮기면 큰 배열은 놓는다.
        let mut view = std::mem::take(&mut self.view);
        view.clear();
        if view.capacity() > entries.len().saturating_mul(2).max(1024) {
            view = Vec::new();
        }
        view.extend((0..entries.len() as u32).filter(|&i| {
            let e = &entries[i as usize];
            e.depth == 0
                && shows(e)
                && !folded(e.zone)
                && (e.matches_filter(&needle)
                    || plan.as_ref().is_some_and(|p| e.is_dir() && self.path_of(e).is_some_and(|path| p.holds_match(&path))))
        }));
        // "내 PC"는 사용자 폴더 → 드라이브 순서를 그대로 둔다 (묶지도 않는다)
        let grouping = if self.loc == Location::Computer { Grouping::none() } else { Grouping::now(arrange) };
        if self.loc != Location::Computer {
            view.sort_by(|&a, &b| order(&entries[a as usize], &entries[b as usize], arrange, &grouping));
        }
        // 큰 공유 폴더는 앞의 ZONE_SHOW개만 보인다 (나머지는 공유 폴더를 열어서 본다)
        if !self.zones.is_empty() {
            let mut seen = vec![0usize; self.zones.len() + 1];
            view.retain(|&i| {
                let z = entries[i as usize].zone as usize;
                if z == 0 || z >= seen.len() {
                    return z == 0;
                }
                seen[z] += 1;
                seen[z] <= ZONE_SHOW
            });
            for (z, n) in self.zones.iter_mut().zip(&seen[1..]) {
                z.cut = n.saturating_sub(ZONE_SHOW);
            }
        }
        self.tree_rows = match plan {
            Some(plan) => {
                let (flat, rows) = plan.flatten(self, &view, arrange);
                view = flat;
                rows
            }
            None => Vec::new(),
        };
        self.sections = self.sections_of(&view, &grouping);
        // 화면에서 사라진 항목은 선택 해제해, 보이지 않는 파일이 지워지거나 옮겨지는 일을 막는다.
        // 평면 목록은 항목을 한 번씩만 넣으므로 모두 보이면 확인할 것이 없다.
        if !self.tree_rows.is_empty() || view.len() != self.entries.len() {
            let mut visible = vec![false; self.entries.len()];
            for &i in &view {
                visible[i as usize] = true;
            }
            for (e, v) in self.entries.iter_mut().zip(visible) {
                if !v {
                    e.selected = false;
                }
            }
        }
        self.view = view;
        self.view_rev += 1;
        self.cursor = keep.and_then(|k| self.view.iter().position(|&i| i == k)).unwrap_or(0);
        // 범위 고르기(Shift+방향키)의 기준도 같은 항목을 따라간다: 번호만 남기면 정렬·필터 뒤에 엉뚱한 항목부터 고른다
        self.anchor = keep_anchor.and_then(|k| self.view.iter().position(|&i| i == k)).unwrap_or(self.cursor);
    }

    /// 보이는 목록의 묶음: 분류 묶음, 그리고 공유 구역(#145)이 있으면 폴더 자신의 항목(머리글 없음)과 구역마다 하나씩.
    /// 구역은 항목이 없어도(접음, 읽는 중, 찾을 수 없음) 머리글이 남는다
    fn sections_of(&self, view: &[u32], grouping: &Grouping) -> Vec<Section> {
        let entries = &self.entries;
        let own = view.partition_point(|&i| entries[i as usize].zone == 0);
        let mut out = crate::group::sections(entries, &view[..own], grouping);
        if self.zones.is_empty() {
            return out;
        }
        if out.is_empty() {
            // 분류를 켜지 않았으면 머리글 없는 묶음: 고정한 항목은 따로 (따라오는 고정 묶음이 그대로 되게, ui::sections)
            let pins = pinned_band(entries, &view[..own]);
            for (start, len) in [(0, pins), (pins, own - pins)] {
                if len > 0 {
                    out.push(Section { start, len, label: String::new(), head: false, zone: 0 });
                }
            }
        }
        let mut at = own;
        for k in 0..self.zones.len() {
            let zone = (k + 1) as u8;
            let n = view[at..].iter().take_while(|&&i| entries[i as usize].zone == zone).count();
            out.push(Section { start: at, len: n, label: String::new(), head: true, zone });
            at += n;
        }
        out
    }

    /// 묶음 머리글에 보일 이름. 구역이면 늘 지금 이름을 읽는다: 묶음에 적어 두면 Link 이름을 바꿔도 다시 읽을 때까지 앞 이름이 남는다
    pub fn heading<'a>(&'a self, s: &'a Section) -> &'a str {
        match (s.zone as usize).checked_sub(1).and_then(|k| self.zones.get(k)) {
            Some(z) => z.title(),
            None => &s.label,
        }
    }

    /// Link 이름이 바뀌었다: 그 Link 폴더의 구역 이름을 새 이름으로. 바뀌었으면 true
    pub fn rename_zone(&mut self, folder: &str, name: &str) -> bool {
        let mut changed = false;
        for z in self.zones.iter_mut().filter(|z| !z.member && z.name != name && crate::spaces::same_dir(&z.folder, folder)) {
            z.name = name.to_string();
            changed = true;
        }
        changed
    }

    /// 보이는 목록에서 이 폴더 자신의 항목 수 (공유 구역의 항목은 맨 뒤라 그 앞까지). 칸의 항목 수 글자에 쓴다
    pub fn own_len(&self) -> usize {
        self.view.partition_point(|&i| self.entries[i as usize].zone == 0)
    }

    /// 지우기·잘라내기 전에 물을 말 (#145): 이 폴더의 항목과 공유 구역의 항목을 함께 골랐을 때만.
    /// 공유 파일은 묶인 다른 폴더에서도 사라진다. local: 공유 폴더가 휴지통이 있는 디스크인지 (아니면 바로 지워진다고 알린다)
    pub fn shared_ask(&self, cut: bool, permanent: bool, local: impl Fn(&str) -> bool) -> Option<String> {
        let shared = self.selected_shared();
        let own = self.selection_stats().0 - shared;
        if shared == 0 || own == 0 {
            return None;
        }
        // Link 폴더를 연 탭(#168): 구역의 파일은 Link 파일이 아니라 묶인 폴더에 있는 그 폴더의 파일이다
        let member = self.zones.iter().any(|z| z.member);
        if cut && member {
            return Some(format!("연결된 폴더의 파일 {shared}개도 함께 잘라낼까요?\n\n다른 곳에 붙여 넣으면 원래 있던 폴더에서 빠져요."));
        }
        if cut {
            return Some(format!("링크 파일 {shared}개도 잘라낼까요?\n\n다른 곳에 붙여 넣으면 연결된 다른 폴더에서도 사라져요."));
        }
        let mut text = if member {
            format!("연결된 폴더의 파일 {shared}개도 함께 지울까요?\n\n원래 폴더에서 지워져요.")
        } else {
            format!("링크 파일 {shared}개도 지울까요?\n\n연결된 다른 폴더에서도 사라져요.")
        };
        let away = self.selected_iter().filter(|e| e.zone > 0).filter_map(|e| self.zones.get(e.zone as usize - 1)).any(|z| !local(&z.folder));
        if permanent || away {
            text.push_str("\n휴지통을 거치지 않고 바로 지워져요.");
        }
        Some(text)
    }

    /// 바뀌는 것을 지켜볼 구역들: 읽어서 펼쳐 둔 것 가운데 앞에서부터 ZONE_WATCH개
    pub fn watched_zones(&self) -> impl Iterator<Item = &Zone> {
        self.zones.iter().filter(|z| z.state == ZoneState::Ready && !z.collapsed).take(ZONE_WATCH)
    }

    /// 구역 머리글의 이름 뒤에 보일 말. shown: 보이는 항목 수
    pub fn zone_status(&self, zone: u8, shown: usize) -> Option<String> {
        let z = self.zones.get((zone as usize).checked_sub(1)?)?;
        Some(z.status(if z.collapsed { self.zone_total(zone) } else { shown }))
    }

    /// 읽은 공유 구역의 공유 폴더 (놓기·붙여넣기의 목적지). 읽지 못한 구역은 None
    pub fn zone_folder(&self, zone: u8) -> Option<&str> {
        let z = self.zones.get((zone as usize).wrapping_sub(1))?;
        (z.state == ZoneState::Ready).then_some(z.folder.as_str())
    }

    /// 고른 것 가운데 공유 구역의 항목 수
    pub fn selected_shared(&self) -> usize {
        self.selected_iter().filter(|e| e.zone > 0).count()
    }

    /// 고른 구역 항목을 부르는 말 (칸 아래의 선택 글자): Link 파일이거나, Link 폴더를 연 탭이면 연결된 폴더의 파일
    pub fn shared_word(&self) -> &'static str {
        if self.zones.iter().any(|z| z.member) { "연결된 폴더에서" } else { "링크 파일" }
    }

    /// 공유 구역의 항목 수 (걸러 보기·숨김과 상관없이 읽은 것 모두)
    pub fn zone_total(&self, zone: u8) -> usize {
        self.entries.iter().filter(|e| e.zone == zone).count()
    }

    /// 공유 구역 하나를 새로 읽은 것으로 바꾼다 (폴더 자신의 목록이 온 뒤 따로 온다). 선택·커서·스크롤은 지킨다.
    /// items의 target은 부르는 쪽이 채운다 (공유 폴더 안의 전체 경로). 이 구역을 기다리던 고르기(새 폴더·이름 바꾸기)를 했으면 그것을 돌려준다
    pub fn set_zone(&mut self, zone: u8, state: ZoneState, items: Vec<Entry>, arrange: impl Into<Arrange>, show_hidden: bool) -> Option<Restore> {
        let z = self.zones.get_mut(zone as usize - 1)?;
        z.state = state;
        // 이름을 바꾼 공유 파일을 고르려던 것이 기다리고 있으면 (그 항목이 이번에 온 것에 있을 때) 그것으로
        let waiting = self.zone_restore.as_ref().and_then(|r| r.cursor.as_ref()).is_some_and(|c| items.iter().any(|e| e.target.as_deref().is_some_and(|t| util::eq_path(t, c))));
        let picked = if waiting { self.zone_restore.take() } else { None };
        let keep = picked.clone().unwrap_or_else(|| self.snapshot());
        // 다른 구역을 기다리는 되살리기는 그대로 둔다 (아래 set_entries가 덮지 않게)
        let pending = self.zone_restore.take();
        let mut entries = std::mem::take(&mut self.entries);
        entries.retain(|e| e.zone != zone);
        entries.extend(items.into_iter().map(|mut e| {
            e.zone = zone;
            e.top = false;
            e
        }));
        let restore = self.restore.take();
        self.restore = Some(keep);
        self.set_entries(entries, arrange, show_hidden);
        self.restore = restore;
        self.zone_restore = pending;
        picked
    }

    /// 머리글을 눌러 구역을 접거나 편다. 바뀌었으면 true
    pub fn toggle_zone(&mut self, zone: u8, arrange: impl Into<Arrange>, show_hidden: bool) -> bool {
        let Some(z) = self.zones.get_mut(zone as usize - 1) else { return false };
        if z.state != ZoneState::Ready {
            return false;
        }
        z.collapsed = !z.collapsed;
        self.rebuild_view(arrange, show_hidden);
        true
    }

    /// 새 목록을 적용하고 restore를 반영한다. 반영한 restore를 돌려준다
    pub fn set_entries(&mut self, entries: Vec<Entry>, arrange: impl Into<Arrange>, show_hidden: bool) -> Option<Restore> {
        // 트리 보기에서 펼쳐 읽어 둔 하위 항목은 그대로 둔다: 폴더가 아직 있으면 다시 읽을 때까지 그 자리에 보인다 (tree)
        let previous = std::mem::replace(&mut self.entries, entries);
        self.entries.extend(previous.into_iter().filter(|e| e.depth > 0));
        self.prune();
        self.rev += 1;
        self.mark_tops();
        self.state = LoadState::Ready;
        self.view.clear();
        self.sections.clear();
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
        self.rebuild_view(arrange, show_hidden);
        if let Some(r) = &restore {
            let found = cursor_entry.and_then(|i| self.view.iter().position(|&v| v as usize == i));
            // 고르려던 것이 공유 구역의 항목(전체 경로)인데 아직 없으면, 그 구역을 다시 읽을 때 고른다
            if found.is_none() && !self.zones.is_empty() && r.cursor.as_ref().is_some_and(|c| c.contains('\\')) {
                self.zone_restore = Some(r.clone());
            }
            self.cursor = found.unwrap_or(r.cursor_index.min(self.view.len().saturating_sub(1)));
            self.anchor = self.cursor;
            self.scroll = r.scroll;
        } else {
            self.scroll = 0.0;
        }
        restore
    }

    pub fn snapshot(&self) -> Restore {
        let (selected, ids) = self.entries.iter().filter(|e| e.selected).map(|e| (key_of(e), e.file_id)).unzip();
        let cursor = self.cursor_entry();
        Restore {
            selected,
            ids,
            cursor: cursor.map(key_of),
            cursor_id: cursor.map_or(0, |e| e.file_id),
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
        // 범위는 기준 항목이 있는 곳(이 폴더 자신, 또는 그 공유 구역) 안에서만 (#145): 공유 파일이 함께 골라져 지워지지 않게
        let area = self.entry_at(self.anchor).map_or(0, |e| e.zone);
        for vi in a..=b.min(self.view.len().saturating_sub(1)) {
            if self.entry_at(vi).is_some_and(|e| e.zone == area) {
                self.set_selected(vi, true);
            }
        }
        self.cursor = to;
    }

    /// 보이는 순서대로 선택 여부
    pub fn selection_mask(&self) -> Vec<bool> {
        (0..self.view.len()).map(|vi| self.is_selected(vi)).collect()
    }

    /// 끌어서 고르기: 끌기 전 선택(base)에 네모 상자 안 항목(inside)을 더한다.
    /// area: 네모를 시작한 곳 (0 = 이 폴더 자신, n = 공유 구역 n). 그 안의 항목만 새로 고른다 (#145: 범위 고르기와 같은 규칙.
    /// 공유 파일이 이 폴더의 파일과 함께 골라져 지워지지 않게)
    pub fn select_marquee(&mut self, base: &[bool], area: u8, inside: impl Fn(usize) -> bool) {
        for vi in 0..self.view.len() {
            let here = self.entry_at(vi).is_some_and(|e| e.zone == area);
            let v = base.get(vi).copied().unwrap_or(false) || (here && inside(vi));
            self.set_selected(vi, v);
        }
    }

    /// 모두 고르기: 이 폴더 자신의 항목만 (공유 구역의 항목은 하나씩 고른다, #145)
    pub fn select_all(&mut self) {
        for k in 0..self.own_len() {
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

    /// 다른 위치로: 떠나는 폴더에서 펼쳐 둔 것을 기억하고, 가는 폴더에서 펼쳐 두었던 것을 되살린다 (트리 보기)
    fn go_to(&mut self, loc: Location) -> Location {
        self.remember_tree();
        let old = std::mem::replace(&mut self.loc, loc);
        self.recall_tree();
        old
    }

    pub fn nav_push(&mut self, loc: Location) {
        if self.loc != loc {
            let old = self.go_to(loc);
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
                let cur = self.go_to(prev);
                self.fwd.push(cur);
                true
            }
            None => false,
        }
    }

    pub fn nav_forward(&mut self) -> bool {
        match self.fwd.pop() {
            Some(next) => {
                let cur = self.go_to(next);
                self.back.push(cur);
                true
            }
            None => false,
        }
    }

    /// 다른 위치로 이동할 때 목록 관련 상태를 비운다
    /// 목록을 비운다 (다른 곳으로 가거나 읽지 못했을 때). 묶음도 함께 비운다: 남으면 빈 목록에 앞 폴더의 머리글이 그려진다
    pub fn clear_list(&mut self) {
        self.entries.clear();
        self.zones.clear();
        self.rev += 1;
        self.view.clear();
        self.sections.clear();
    }

    /// 화면에 쓸 묶음들: 보이는 목록(view)을 빈틈없이 나눈 것일 때만 돌려준다.
    /// view를 따로 고친 곳이 있어도 (맥 앱 등) 맞지 않는 머리글을 그리지 않는다
    pub fn shown_sections(&self) -> &[Section] {
        match self.sections.last() {
            Some(s) if s.start + s.len == self.view.len() => &self.sections,
            _ => &[],
        }
    }

    pub fn reset_view_state(&mut self) {
        self.clear_list();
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
            // "C:\tmp\a"는 "C:\tmp\ab"의 상위 폴더가 아니다 (rest_under가 구분자 경계에서만 맞춘다). 맥 경로는 '/'
            let sep = if cur.starts_with('/') { '/' } else { '\\' };
            let rest = util::rest_under(cur, a, sep)?;
            rest.trim_start_matches(sep).split(sep).next().filter(|s| !s.is_empty()).map(String::from)
        }
    }
}

/// 목록의 순서. 순서를 정하는 것은 모두 여기에 층으로 둔다 (위의 층이 같을 때만 아래 층을 본다):
///
/// 1. 맨 위 고정: 고정한 항목이 정렬 기준·방향과 상관없이 위
/// 2. 분류 묶음: 묶음의 차례 (group::Grouping). 고정한 항목은 묶지 않는다 ('고정됨' 한 묶음)
/// 3. 폴더 먼저: 정렬 방향과 상관없이 폴더가 위
/// 4. 정렬 기준과 방향 (유형은 확장자순. 확장자 없는 파일은 방향과 상관없이 맨 뒤)
/// 5. 이름 (기준 값이 같을 때. 방향을 따른다)
///
/// 고정 묶음 안에서도 3–5를 똑같이 쓴다. 걸러 보기·숨김 파일은 순서가 아니라 무엇을 보일지라서 rebuild_view가 먼저 거른다
pub fn order(a: &Entry, b: &Entry, arrange: Arrange, grouping: &Grouping) -> Ordering {
    // 0. 공유 구역(#145): 폴더 자신의 항목 다음에 구역 차례대로. 구역 안은 묶지 않는다 (고정도 없다)
    a.zone.cmp(&b.zone).then_with(|| order_within(a, b, arrange, if a.zone == 0 { grouping } else { &NO_GROUPING }))
}

const NO_GROUPING: Grouping = Grouping::none();

fn order_within(a: &Entry, b: &Entry, arrange: Arrange, grouping: &Grouping) -> Ordering {
    b.top.cmp(&a.top).then_with(|| if a.top { Ordering::Equal } else { grouping.cmp(a, b) }).then_with(|| b.is_dir().cmp(&a.is_dir())).then_with(|| {
        // 엑셀의 빈 칸처럼 뒤집지 않는다 (#187). 폴더도 확장자가 없지만 바로 위의 층에서 이미 갈렸다
        if arrange.key == OrderKey::Type { no_ext_last(a, b) } else { Ordering::Equal }
    }).then_with(|| {
        let ord = match arrange.key {
            OrderKey::Name => Ordering::Equal,
            OrderKey::Modified => a.modified.cmp(&b.modified),
            OrderKey::Size => a.size.cmp(&b.size),
            OrderKey::Type => cmp_ext(a.ext(), b.ext()),
            // 만든 때를 모르는 목록(모두 0)은 이름순이 된다
            OrderKey::Created => a.created.cmp(&b.created),
        }.then_with(|| natural(a, b));
        if arrange.desc { ord.reverse() } else { ord }
    })
}

/// 탐색기와 같은 자연 정렬 ("file2" < "file10")
fn natural(a: &Entry, b: &Entry) -> Ordering {
    crate::natural::cmp_z(a.name_z(), b.name_z())
}

/// 확장자 없는 파일(README 등)을 뒤로. 확장자순 정렬과 유형 묶음이 함께 쓰고, 둘 다 방향을 뒤집기 전에 본다 (#187)
pub(crate) fn no_ext_last(a: &Entry, b: &Entry) -> Ordering {
    a.ext().is_empty().cmp(&b.ext().is_empty())
}

pub(crate) fn cmp_ext(a: &[u16], b: &[u16]) -> Ordering {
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
    /// 자세히 보기와 같은 열에, 폴더를 그 자리에서 펼쳐 하위 항목을 들여 써 보인다 (#150)
    Tree,
}

impl ViewMode {
    pub const ALL: [ViewMode; 7] = [ViewMode::Huge, ViewMode::Large, ViewMode::Medium, ViewMode::Small, ViewMode::List, ViewMode::Details, ViewMode::Tree];

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Huge => "아주 큰 아이콘",
            ViewMode::Large => "큰 아이콘",
            ViewMode::Medium => "보통 아이콘",
            ViewMode::Small => "작은 아이콘",
            ViewMode::List => "목록",
            ViewMode::Details => "자세히",
            ViewMode::Tree => "트리",
        }
    }

    /// 이름·날짜·유형·크기 열이 있는 한 줄짜리 목록인지 (자세히, 트리)
    pub fn has_columns(self) -> bool {
        matches!(self, ViewMode::Details | ViewMode::Tree)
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
            // 새 번호: 이 번호를 모르는 예전 판과 맥 앱은 자세히 보기로 연다 (from_code의 기본값)
            ViewMode::Tree => 6,
        }
    }

    pub fn from_code(c: u8) -> ViewMode {
        ViewMode::ALL.into_iter().find(|v| v.code() == c).unwrap_or_default()
    }
}

pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub sort: Arrange,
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
    /// t번째 탭을 빼서 돌려준다. 지금 탭은 같은 탭을 가리키게 (지금 탭을 뺐으면 그 앞 탭으로) 맞춘다
    pub fn remove_tab(&mut self, t: usize) -> Tab {
        let tab = self.tabs.remove(t);
        if t < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        tab
    }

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
        // 번호로만 된 Link 폴더는 Link 이름으로. 안의 폴더는 그대로
        set_link_names(vec![("Q:\\LINK\\01".to_string(), "봄".to_string())]);
        assert_eq!(Location::Dir("q:\\link\\01".into()).title(), "봄");
        assert_eq!(Location::Dir("Q:\\LINK\\01\\사진".into()).title(), "사진");
        assert_eq!(Location::Dir("Q:\\users\\시험\\downloads".into()).title(), "다운로드", "the other names stay");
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

    fn zone(name: &str) -> Zone {
        Zone::new(name, &format!("C:\\{name}"), ZoneState::Loading)
    }

    #[test]
    fn zone_head_menu_opens_only_the_real_link_folder() {
        let mut z = zone("봄");
        for state in [ZoneState::Loading, ZoneState::Ready, ZoneState::Ask, ZoneState::Unreachable, ZoneState::Error("거부".into())] {
            z.state = state.clone();
            assert!(z.openable(), "{state:?}");
        }
        // 찾지 못한 폴더, 그 자리에 다른 것(연결·다른 폴더)이 있는 폴더는 열지 않는다
        for state in [ZoneState::Missing, ZoneState::Replaced] {
            z.state = state.clone();
            assert!(!z.openable(), "{state:?}");
        }
    }

    /// Link 폴더를 연 탭(#168): 구역은 묶인 폴더다. 머리글은 폴더 이름만, 알림은 Link 파일이 아니라 그 폴더의 파일이라고 한다
    #[test]
    fn linked_folders_show_below_the_link_folder() {
        use Kind::*;
        let mut t = tab_with(&[("포스터.png", File)]);
        t.zones = (1..=ZONE_WATCH + 1).map(|n| Zone::of_member(&format!("폴더 {n}"), &format!("C:\\폴더 {n}"), ZoneState::Loading)).collect();
        let entries = t.entries.clone();
        t.set_entries(entries, Sort::default(), false);
        for z in 1..=t.zones.len() as u8 {
            let folder = t.zones[z as usize - 1].folder.clone();
            t.set_zone(z, ZoneState::Ready, shared(&folder, &[("계약서.pdf", File)]), Sort::default(), false);
        }
        assert_eq!(t.zones[0].title(), "폴더 1");
        assert_eq!((t.own_len(), t.view.len()), (1, ZONE_WATCH + 2));
        // 앞의 ZONE_WATCH개를 지켜본다. 하나를 접으면 다음 구역이 그 자리를 받는다
        let last = t.zones.len() as u8;
        assert_eq!(t.zone_status(1, 1).as_deref(), Some("1"));
        // 머리글에는 개수만 적는다: 비었거나 걸러져 안 보여도 설명을 붙이지 않는다
        assert_eq!(t.zone_status(last, 1).as_deref(), Some("1"));
        assert_eq!(t.zone_status(1, 0).as_deref(), Some("0"));
        assert_eq!(t.watched_zones().count(), ZONE_WATCH);
        assert!(t.toggle_zone(1, Sort::default(), false));
        assert!(t.watched_zones().any(|z| z.folder == t.zones[last as usize - 1].folder), "the next zone takes the place of a folded one");
        assert_eq!(t.zone_status(1, 0).as_deref(), Some("1 · 접힘"));
        assert_eq!(t.zone_status(0, 1), None, "the folder's own items have no zone status");
        // 자기 파일과 묶인 폴더의 파일을 함께 지우면 어느 파일인지 바르게 묻는다
        t.select_only(0);
        for vi in 1..t.view.len() {
            t.toggle(vi);
        }
        assert_eq!(t.shared_word(), "연결된 폴더에서");
        let ask = t.shared_ask(false, false, |_| true).unwrap();
        assert!(ask.contains(&format!("연결된 폴더의 파일 {}개", ZONE_WATCH)) && !ask.contains("링크 파일"), "{ask}");
        assert!(t.shared_ask(true, false, |_| true).unwrap().contains("원래 있던 폴더"));
        // 묶인 폴더가 연결(정션)이면 읽지 않지만, 눌러서 여는 것은 막지 않는다. 없는 폴더는 열지 않는다
        t.zones[0].state = ZoneState::Replaced;
        assert!(t.zones[0].openable());
        t.zones[0].state = ZoneState::Missing;
        assert!(!t.zones[0].openable() && !t.zones[0].status(0).contains("링크"));
    }

    fn shared(folder: &str, names: &[(&str, Kind)]) -> Vec<Entry> {
        names
            .iter()
            .map(|(n, k)| {
                let mut e = Entry::from_str(n, *k);
                e.target = Some(format!("{folder}\\{n}").into());
                e
            })
            .collect()
    }

    fn heads(t: &Tab) -> Vec<(usize, usize, bool, u8)> {
        t.sections.iter().map(|s| (s.start, s.len, s.head, s.zone)).collect()
    }

    /// 공유 구역(#145): 폴더 자신의 항목 뒤에 구역 차례대로 오고, 구역마다 머리글이 있다 (비어도).
    /// 분류를 켜지 않았으면 폴더 자신의 항목은 머리글 없는 묶음이다. 구역 항목은 고정되지 않는다
    #[test]
    fn shared_zones_follow_the_folder_items() {
        use Kind::*;
        let mut t = tab_with(&[("b.txt", File), ("a", Dir), ("c.txt", File)]);
        t.tops = ["c.txt".to_string()].into_iter().collect();
        t.zones = vec![zone("봄"), zone("가을")];
        let entries = t.entries.clone();
        t.set_entries(entries, Sort::default(), false);
        assert_eq!(heads(&t), [(0, 1, false, 0), (1, 2, false, 0), (3, 0, true, 1), (3, 0, true, 2)]);
        assert_eq!(t.shown_sections().len(), 4, "the sections cover the view");
        t.set_zone(2, ZoneState::Ready, shared("C:\\가을", &[("z.txt", File)]), Sort::default(), false);
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("c.txt", File), ("포스터", Dir)]), Sort::default(), false);
        assert_eq!(names(&t), ["c.txt", "a", "b.txt", "포스터", "c.txt", "z.txt"]);
        assert_eq!(heads(&t), [(0, 1, false, 0), (1, 2, false, 0), (3, 2, true, 1), (5, 1, true, 2)]);
        assert!(!t.entry_at(4).unwrap().top, "a shared item with a pinned name is not pinned");
        assert_eq!(t.path_of(t.entry_at(4).unwrap()).as_deref(), Some("C:\\봄\\c.txt"));
        assert_eq!(t.zone_total(1), 2);
        // 접으면 머리글만 남는다. 읽는 중인 구역은 접지 않는다
        assert!(t.toggle_zone(1, Sort::default(), false));
        assert_eq!(names(&t), ["c.txt", "a", "b.txt", "z.txt"]);
        assert_eq!(heads(&t)[2..], [(3, 0, true, 1), (3, 1, true, 2)]);
        assert_eq!(t.zones[0].status(2), "2 · 접힘");
        assert_eq!(t.zones[1].status(1), "1");
        assert_eq!(t.zones[1].status(0), "0");
        assert!(t.toggle_zone(1, Sort::default(), false));
        t.set_zone(2, ZoneState::Loading, Vec::new(), Sort::default(), false);
        assert!(!t.toggle_zone(2, Sort::default(), false));
        // 큰 공유 폴더는 앞의 ZONE_SHOW개만
        let many: Vec<String> = (0..ZONE_SHOW + 7).map(|i| format!("f{i:04}.txt")).collect();
        let many: Vec<(&str, Kind)> = many.iter().map(|n| (n.as_str(), File)).collect();
        t.set_zone(2, ZoneState::Ready, shared("C:\\가을", &many), Sort::default(), false);
        assert_eq!(t.sections.last().map(|s| s.len), Some(ZONE_SHOW));
        assert_eq!(t.zones[1].cut, 7);
        assert_eq!(t.zones[1].status(ZONE_SHOW), format!("{ZONE_SHOW}/{}", ZONE_SHOW + 7));
        // 구역이 없으면 예전처럼 묶음이 없다
        let plain = tab_with(&[("a", File)]);
        assert!(plain.sections.is_empty());
    }

    /// 공유 파일의 이름을 바꾸면: 폴더 목록이 먼저 오고 그 구역은 뒤에 온다. 그때 바꾼 공유 파일을 고른다 (같은 이름의 이 폴더 항목이 아니라)
    #[test]
    fn a_renamed_shared_file_is_picked_when_its_zone_arrives() {
        use Kind::*;
        let mut t = tab_with(&[("a.txt", File), ("새.txt", File)]);
        t.zones = vec![zone("봄")];
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("x.txt", File)]), Sort::default(), false);
        let x = t.view_index_of("C:\\봄\\x.txt").unwrap();
        assert_eq!(t.view_index_of("c:\\t\\A.TXT"), Some(0));
        assert_eq!(t.restore_key("C:\\봄\\x.txt", "새.txt"), "C:\\봄\\새.txt");
        assert_eq!(t.restore_key("C:\\t\\a.txt", "b.txt"), "b.txt");
        assert!(t.shows_dir("C:\\봄") && t.shows_dir("c:\\T") && !t.shows_dir("C:\\여름"));
        t.select_only(x);
        t.restore = Some(Restore::select(&t.restore_key("C:\\봄\\x.txt", "새.txt")));
        // 앱(on_listed)처럼: 새로 읽은 폴더 항목 + 지금 구역 항목 (고른 표시는 되살리기가 다시 정한다)
        let own = t.entries.iter().cloned().map(|mut e| {
            e.selected = false;
            e
        }).collect();
        t.set_entries(own, Sort::default(), false);
        assert!(t.marked_paths().is_empty(), "the folder's own 새.txt is not picked");
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("새.txt", File)]), Sort::default(), false);
        assert_eq!(t.marked_paths(), ["C:\\봄\\새.txt"]);
        assert!(t.zone_restore.is_none());
    }

    /// 모두 고르기와 범위 고르기는 공유 구역을 넘지 않는다 (지울 때 공유 파일이 섞이지 않게)
    #[test]
    fn select_all_and_ranges_stay_out_of_zones() {
        use Kind::*;
        let mut t = tab_with(&[("a.txt", File), ("b.txt", File)]);
        t.zones = vec![zone("봄")];
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("x.txt", File), ("y.txt", File)]), Sort::default(), false);
        t.select_all();
        assert_eq!(t.marked_paths(), ["C:\\t\\a.txt", "C:\\t\\b.txt"]);
        t.select_only(0);
        t.move_cursor(3, true, false);
        assert_eq!(t.marked_paths(), ["C:\\t\\a.txt", "C:\\t\\b.txt"], "a range from the folder stops at the zone");
        t.select_only(3);
        t.move_cursor(0, true, false);
        assert_eq!(t.marked_paths(), ["C:\\봄\\x.txt", "C:\\봄\\y.txt"], "a range from the zone stays in it");
        assert_eq!(t.selected_shared(), 2);
    }

    /// 이 폴더의 항목과 공유 파일을 함께 지우거나 잘라낼 때만 묻는다
    #[test]
    fn mixed_deletes_ask_first() {
        use Kind::*;
        let mut t = tab_with(&[("a.txt", File)]);
        t.zones = vec![zone("봄")];
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("x.txt", File)]), Sort::default(), false);
        let local = |_: &str| true;
        t.select_only(0);
        assert_eq!(t.shared_ask(false, false, local), None, "only the folder's own items");
        t.select_only(1);
        assert_eq!(t.shared_ask(false, false, local), None, "only shared items: deleting in the zone works like anywhere");
        t.toggle(0);
        let ask = t.shared_ask(false, false, local).unwrap();
        assert!(ask.starts_with("링크 파일 1개도 지울까요?") && !ask.contains("바로 지워져요"), "{ask}");
        assert!(t.shared_ask(false, false, |_| false).unwrap().contains("바로 지워져요"), "no recycle bin on the share");
        assert!(t.shared_ask(false, true, local).unwrap().contains("바로 지워져요"), "Shift+Delete");
        assert!(t.shared_ask(true, false, local).unwrap().contains("잘라낼까요"));
    }

    /// 구역을 새로 읽어도 고른 것·커서는 그대로다 (구역 항목은 전체 경로로 찾는다)
    #[test]
    fn rereading_a_zone_keeps_the_selection() {
        use Kind::*;
        let mut t = tab_with(&[("a.txt", File), ("b.txt", File)]);
        t.zones = vec![zone("봄")];
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("a.txt", File), ("x.txt", File)]), Sort::default(), false);
        let vi = t.view.iter().position(|&i| t.entries[i as usize].zone == 1).unwrap();
        t.toggle(0);
        t.toggle(vi);
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("새것.txt", File), ("x.txt", File), ("a.txt", File)]), Sort::default(), false);
        assert_eq!(t.marked_paths(), ["C:\\t\\a.txt", "C:\\봄\\a.txt"]);
        assert_eq!(t.cursor_entry().and_then(|e| e.target.as_deref()), Some("C:\\봄\\a.txt"), "the cursor stays on the shared a.txt, not the folder's own");
    }

    /// Link 폴더에 새 폴더를 만들면 구역을 읽은 때 그 폴더를 고르고, 이름 상자를 열어도 된다고 알린다 (같은 이름의 이 폴더 항목이 아니라)
    #[test]
    fn a_new_folder_in_a_zone_is_picked_when_the_zone_arrives() {
        use Kind::*;
        let mut t = tab_with(&[("새 폴더", Dir)]);
        t.zones = vec![zone("봄")];
        assert!(t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("x.txt", File)]), Sort::default(), false).is_none());
        let key = t.restore_key("C:\\봄\\새 폴더", "새 폴더");
        t.restore = Some(Restore { rename: true, ..Restore::select(&key) });
        let entries = t.entries.clone();
        t.set_entries(entries, Sort::default(), false);
        assert!(!t.cursor_is(&key), "the folder's own 새 폴더 is another one");
        let made = t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("x.txt", File), ("새 폴더", Dir)]), Sort::default(), false);
        assert!(made.is_some_and(|r| r.rename && t.cursor_is(r.cursor.as_deref().unwrap())));
        assert_eq!(t.marked_paths(), ["C:\\봄\\새 폴더"]);
        assert!(t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("새 폴더", Dir)]), Sort::default(), false).is_none(), "only once");
    }

    /// 분류를 켜면 분류 묶음 뒤에 구역 머리글이 온다. 구역 항목은 분류하지 않는다
    #[test]
    fn grouping_stays_out_of_the_zones() {
        use Kind::*;
        let mut t = tab_with(&[("a.txt", File), ("b.png", File)]);
        t.zones = vec![zone("봄")];
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("c.txt", File), ("d.png", File)]), Sort::default(), false);
        let by_type = Arrange { group: GroupKey::Type, ..Arrange::default() };
        t.rebuild_view(by_type, false);
        let labels: Vec<(String, usize)> = t.sections.iter().map(|s| (t.heading(s).to_string(), s.len)).collect();
        assert_eq!(labels.len(), 3, "{labels:?}");
        assert_eq!(labels[2], ("봄".to_string(), 2));
    }

    /// Link 이름을 바꾸면 목록을 다시 읽지 않아도 머리글이 바로 새 이름이다 (예전에는 새로 고칠 때까지 앞 이름이 남았다)
    #[test]
    fn a_renamed_link_shows_its_new_name_at_once() {
        let mut t = tab_with(&[("a.txt", Kind::File)]);
        t.zones = vec![zone("봄"), zone("가을")];
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("c.txt", Kind::File)]), Sort::default(), false);
        let heads = |t: &Tab| t.shown_sections().iter().filter(|s| s.head).map(|s| t.heading(s).to_string()).collect::<Vec<_>>();
        assert_eq!(heads(&t), ["봄", "가을"]);
        assert!(t.rename_zone("c:\\봄\\", "여름"));
        assert_eq!(heads(&t), ["여름", "가을"]);
        assert!(!t.rename_zone("C:\\봄", "여름"), "nothing to change");
        assert!(!t.rename_zone("C:\\없는 곳", "겨울"));
        // Link 폴더를 연 탭의 구역 이름은 연결된 폴더의 이름이다: Link 이름으로 바꾸지 않는다
        t.zones = vec![Zone::of_member("폴더", "C:\\폴더", ZoneState::Loading)];
        assert!(!t.rename_zone("C:\\폴더", "여름"));
    }

    /// 네모로 고르기(#145)는 시작한 곳의 구역 안만 고른다: 공유 구역에서 시작하면 공유 파일만, 폴더 쪽에서 시작하면 폴더의 파일만.
    /// 끌기 전에 고른 것은 그대로 남는다
    #[test]
    fn marquee_selects_inside_the_area_it_started() {
        use Kind::*;
        let mut t = tab_with(&[("a.txt", File), ("b.txt", File)]);
        t.zones = vec![zone("봄")];
        t.set_zone(1, ZoneState::Ready, shared("C:\\봄", &[("c.txt", File), ("d.png", File)]), Sort::default(), false);
        let picked = |t: &Tab| t.marked_paths().iter().map(|p| util::file_name(p).to_string()).collect::<Vec<_>>();
        let none = vec![false; t.view.len()];
        t.select_marquee(&none, 1, |_| true);
        assert_eq!(picked(&t), ["c.txt", "d.png"], "a box started in the zone takes the shared files only");
        t.select_marquee(&none, 0, |_| true);
        assert_eq!(picked(&t), ["a.txt", "b.txt"], "a box started in the folder takes its own files only");
        let base = t.selection_mask();
        t.select_marquee(&base, 1, |vi| vi == 3);
        assert_eq!(picked(&t), ["a.txt", "b.txt", "d.png"], "Ctrl keeps what was picked before");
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

    // ---------- 순서의 층 (order) ----------

    fn tops(names: &[&str]) -> std::collections::HashSet<String> {
        names.iter().map(|n| top_key(n)).collect()
    }

    /// 이름, 종류, 수정한 때, 크기로 만든 항목
    fn item(name: &str, kind: Kind, modified: u64, size: u64) -> Entry {
        let mut e = Entry::from_str(name, kind);
        (e.modified, e.size) = (modified, size);
        e
    }

    fn sample() -> Vec<Entry> {
        vec![
            item("b.txt", Kind::File, 30, 5),
            item("사진", Kind::Dir, 10, 0),
            item("a.png", Kind::File, 40, 1),
            item("c.txt", Kind::File, 20, 9),
            item("자료", Kind::Dir, 50, 0),
        ]
    }

    /// 층의 차례: 고정 → 폴더 먼저 → 기준과 방향 → 이름. 어느 기준·방향이든 고정한 것이 위, 그 안에서도 폴더가 위
    #[test]
    fn pinned_items_stay_on_top_under_every_sort() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["c.txt", "사진"]);
        t.set_entries(sample(), Arrange::default(), false);
        assert_eq!(names(&t), ["사진", "c.txt", "자료", "a.png", "b.txt"]);
        for key in OrderKey::ALL {
            for desc in [false, true] {
                t.rebuild_view(Arrange { key, desc, ..Default::default() }, false);
                let n = names(&t);
                assert_eq!(&n[..2], ["사진", "c.txt"], "{key:?} desc={desc}: pinned first, the folder above the file");
                assert_eq!(n[2], "자료", "{key:?} desc={desc}: then the other folder");
            }
        }
        t.rebuild_view(Arrange { key: OrderKey::Size, desc: true, ..Default::default() }, false);
        assert_eq!(names(&t), ["사진", "c.txt", "자료", "b.txt", "a.png"]);
        t.rebuild_view(Arrange { key: OrderKey::Modified, desc: false, ..Default::default() }, false);
        assert_eq!(names(&t), ["사진", "c.txt", "자료", "b.txt", "a.png"]);
    }

    /// 고정 묶음 안의 차례도 정렬 기준과 방향을 따른다
    #[test]
    fn pinned_items_are_sorted_among_themselves() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["a.png", "b.txt", "c.txt"]);
        t.set_entries(sample(), Arrange::default(), false);
        assert_eq!(names(&t), ["a.png", "b.txt", "c.txt", "사진", "자료"]);
        t.rebuild_view(Arrange { key: OrderKey::Name, desc: true, ..Default::default() }, false);
        assert_eq!(names(&t), ["c.txt", "b.txt", "a.png", "자료", "사진"]);
        t.rebuild_view(Arrange { key: OrderKey::Size, desc: false, ..Default::default() }, false);
        assert_eq!(&names(&t)[..3], ["a.png", "b.txt", "c.txt"]);
    }

    /// 고정이 없으면 예전 순서 그대로다 (맥 앱이 넘기는 Sort도 같은 순서)
    #[test]
    fn without_pins_the_order_is_the_old_one() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(sample(), Sort { key: SortKey::Modified, desc: true }, false);
        assert_eq!(names(&t), ["자료", "사진", "a.png", "b.txt", "c.txt"]);
        assert_eq!(t.arranged, Arrange { key: OrderKey::Modified, desc: true, ..Default::default() });
        assert!(t.entries.iter().all(|e| !e.top));
    }

    /// 걸러 보기·숨김은 고정보다 먼저다: 걸러진 고정 항목은 보이지 않고 선택도 풀린다. 다시 보이면 다시 맨 위
    #[test]
    fn filter_and_hidden_come_before_pins() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["c.txt", ".secret"]);
        let mut entries = sample();
        let mut h = Entry::from_str(".secret", Kind::File);
        h.attrs = ATTR_HIDDEN;
        entries.push(h);
        t.set_entries(entries, Arrange::default(), false);
        assert_eq!(names(&t), ["c.txt", "사진", "자료", "a.png", "b.txt"]);
        t.rebuild_view(Arrange::default(), true);
        assert_eq!(&names(&t)[..2], [".secret", "c.txt"]);
        t.select_all();
        t.filter = "a".into();
        t.rebuild_view(Arrange::default(), true);
        assert_eq!(names(&t), ["a.png"]);
        assert_eq!(t.selection_stats().0, 1);
        t.filter = "txt".into();
        t.rebuild_view(Arrange::default(), true);
        assert_eq!(names(&t), ["c.txt", "b.txt"], "a pinned match leads the filtered list");
    }

    /// 키보드: Home은 첫 고정 항목, Shift 범위는 보이는 순서대로 고정 묶음의 경계를 넘는다
    #[test]
    fn keyboard_moves_across_the_pinned_boundary_in_view_order() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["c.txt"]);
        t.set_entries(sample(), Arrange::default(), false);
        t.move_cursor(3, false, false);
        t.move_cursor(0, false, false);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "c.txt");
        t.move_cursor(2, true, false);
        let picked: Vec<String> = t.marked_paths().iter().map(|p| util::file_name(p).to_string()).collect();
        assert_eq!(picked, ["c.txt", "사진", "자료"]);
        t.move_cursor(usize::MAX, false, false);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "b.txt");
    }

    /// 고정을 바꾸면 항목은 자리를 옮기지만 커서·범위 기준·선택은 같은 항목에 남는다. 같은 고정을 다시 넣으면 바뀐 것이 없다
    #[test]
    fn pinning_keeps_the_cursor_anchor_and_selection_on_their_items() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(sample(), Arrange::default(), false);
        let at = |t: &Tab, n: &str| names(t).iter().position(|x| x == n).unwrap();
        t.select_only(at(&t, "b.txt"));
        t.move_cursor(at(&t, "a.png"), true, false);
        assert!(t.set_tops(tops(&["b.txt"])));
        t.rebuild_view(Arrange::default(), false);
        assert_eq!(names(&t), ["b.txt", "사진", "자료", "a.png", "c.txt"]);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "a.png");
        assert_eq!(t.entry_at(t.anchor).unwrap().name_string(), "b.txt");
        assert_eq!(t.selection_stats().0, 2);
        assert!(!t.set_tops(tops(&["B.TXT"])), "the same names in another case change nothing");
        assert!(t.set_tops(tops(&[])));
        t.rebuild_view(Arrange::default(), false);
        assert_eq!(names(&t), ["사진", "자료", "a.png", "b.txt", "c.txt"]);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "a.png");
    }

    /// 다시 읽기(폴더 감시·F5·되돌리기): 고정한 항목이 없어진 목록에서는 아무것도 고정되지 않고, 같은 이름이 돌아오면 다시 맨 위.
    /// 커서와 선택은 지금처럼 이름으로 되살아난다
    #[test]
    fn pins_survive_a_reload_and_come_back_with_the_name() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["c.txt"]);
        t.set_entries(sample(), Arrange::default(), false);
        t.select_only(3); // a.png
        t.restore = Some(t.snapshot());
        let gone: Vec<Entry> = sample().into_iter().filter(|e| e.name_string() != "c.txt").collect();
        t.set_entries(gone, Arrange::default(), false);
        assert_eq!(names(&t), ["사진", "자료", "a.png", "b.txt"]);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "a.png");
        t.restore = Some(t.snapshot());
        t.set_entries(sample(), Arrange::default(), false);
        assert_eq!(names(&t), ["c.txt", "사진", "자료", "a.png", "b.txt"]);
        assert_eq!(t.cursor_entry().unwrap().name_string(), "a.png");
        assert_eq!(t.selection_stats().0, 1);
    }

    /// 고정한 이름은 대소문자와 한글 자모 나뉨을 가리지 않고 맞춘다
    #[test]
    fn pins_match_names_loosely() {
        let nfd = "\u{110C}\u{116E}\u{1100}\u{1161}\u{11AB}\u{1107}\u{1169}\u{1100}\u{1169}.txt";
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["주간보고.txt", "README.md"]);
        t.set_entries(vec![with_id("a.txt", 1), with_id(nfd, 2), with_id("Readme.MD", 3)], Arrange::default(), false);
        assert_eq!(names(&t), ["Readme.MD", nfd, "a.txt"]);
    }

    /// "내 PC"는 정렬하지 않고, 이름과 경로가 다른 항목(드라이브·사용자 폴더)은 고정되지 않는다
    #[test]
    fn the_computer_list_is_neither_sorted_nor_pinned() {
        let mut t = Tab::new(1, Location::Computer);
        t.tops = tops(&["로컬 디스크 (D:)"]);
        let drive = |name: &str, path: &str| {
            let mut e = Entry::from_str(name, Kind::Drive);
            e.target = Some(path.into());
            e
        };
        t.set_entries(vec![drive("로컬 디스크 (C:)", "C:\\"), drive("로컬 디스크 (D:)", "D:\\")], Arrange { key: OrderKey::Name, desc: true, ..Default::default() }, false);
        assert_eq!(names(&t), ["로컬 디스크 (C:)", "로컬 디스크 (D:)"]);
        assert!(t.entries.iter().all(|e| !e.top));
    }

    /// 열 머리글을 누를 때의 규칙: 같은 기준이면 방향을 뒤집고, 다른 기준이면 그 기준의 처음 방향 (날짜·크기는 큰 값부터)
    #[test]
    fn choosing_a_key_toggles_or_starts_in_its_own_direction() {
        let a = Arrange::default();
        assert_eq!(a.toggled(OrderKey::Name), Arrange { key: OrderKey::Name, desc: true, ..Default::default() });
        assert_eq!(a.toggled(OrderKey::Modified), Arrange { key: OrderKey::Modified, desc: true, ..Default::default() });
        assert_eq!(a.toggled(OrderKey::Type), Arrange { key: OrderKey::Type, desc: false, ..Default::default() });
        for key in OrderKey::ALL {
            assert_eq!(OrderKey::from_u8(key.to_u8()), key);
            // 열 머리글에 있는 네 기준은 SortKey와 같은 값으로 저장된다 (예전 세션 파일·맥과 같은 뜻)
            if key != OrderKey::Created {
                assert_eq!(OrderKey::from(key.column()), key);
                assert_eq!(key.to_u8(), key.column().to_u8(), "{key:?}: the session value is the SortKey value");
            }
        }
        assert_eq!(OrderKey::from_u8(99), OrderKey::Name);
        // 만든 날짜는 SortKey가 모르는 값(4)이라, 이 값을 모르는 쪽(맥·예전 판)은 이름순으로 읽는다
        assert_eq!(OrderKey::Created.to_u8(), 4);
        assert_eq!(SortKey::from_u8(OrderKey::Created.to_u8()), SortKey::Name);
    }

    /// 만든 날짜순: 폴더 먼저, 처음에는 최신부터. 만든 때를 모르는 목록(0)은 이름순이고, 날짜 열은 만든 때를 보인다
    #[test]
    fn sorts_by_created_date() {
        let made = |name: &str, kind: Kind, created: u64| {
            let mut e = item(name, kind, 100, 0);
            e.created = created;
            e
        };
        let by = Arrange::default().toggled(OrderKey::Created);
        assert_eq!(by, Arrange { key: OrderKey::Created, desc: true, ..Default::default() });
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(vec![made("b.txt", Kind::File, 20), made("옛 폴더", Kind::Dir, 5), made("a.txt", Kind::File, 30), made("c.txt", Kind::File, 20)], by, false);
        assert_eq!(names(&t), ["옛 폴더", "a.txt", "c.txt", "b.txt"]);
        t.rebuild_view(by.toggled(OrderKey::Created), false);
        assert_eq!(names(&t), ["옛 폴더", "b.txt", "c.txt", "a.txt"]);
        assert_eq!(by.date_of(&t.entries[0]), 20);
        assert_eq!(Arrange::default().date_of(&t.entries[0]), 100);
        // 날짜 자리를 누르면: 만든 날짜로 보는 동안에는 만든 날짜의 방향을 뒤집고, 아니면 수정한 날짜
        assert_eq!(by.key_at(SortKey::Modified), OrderKey::Created);
        assert_eq!(by.key_at(SortKey::Size), OrderKey::Size);
        assert_eq!(Arrange::default().key_at(SortKey::Modified), OrderKey::Modified);
        assert_eq!(by.header(), Sort { key: SortKey::Modified, desc: true });
        let mut unknown = Tab::new(2, Location::Dir("C:\\t".into()));
        unknown.set_entries(vec![item("b.txt", Kind::File, 1, 0), item("a.txt", Kind::File, 2, 0)], Arrange { key: OrderKey::Created, desc: false, ..Default::default() }, false);
        assert_eq!(names(&unknown), ["a.txt", "b.txt"]);
    }

    /// 성능: 1만 항목 가운데 몇 개를 고정한 폴더의 정렬 (cargo test --release bench_sort_with_pins -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn bench_sort_with_pins() {
        let make = || (0..10_000).map(|i| Entry::from_str(&format!("파일_{i:05}.txt"), Kind::File)).collect::<Vec<_>>();
        for pins in [0usize, 5] {
            let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
            t.tops = (0..pins).map(|i| top_key(&format!("파일_{:05}.txt", i * 1000 + 7))).collect();
            let entries = make();
            let t0 = std::time::Instant::now();
            t.set_entries(entries, Arrange::default(), false);
            println!("{pins} pinned of 10000: set_entries {:?}", t0.elapsed());
        }
    }

    /// 성능: 5만 항목을 분류 방법마다 늘어놓는 시간 (cargo test --release bench_grouped_sort -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn bench_grouped_sort() {
        let exts = ["txt", "png", "xlsx", "md", "pdf", "hwp", "zip", ""];
        let day = 864_000_000_000u64;
        let now = crate::listing::now_filetime();
        let make = || {
            (0..50_000u64)
                .map(|i| {
                    let mut e = Entry::from_str(&format!("파일_{i:05}.{}", exts[i as usize % exts.len()]), Kind::File);
                    (e.modified, e.created, e.size) = (now - (i * 37 % 900) * day, now - (i * 11 % 400) * day, i * 7919 % (3 << 30));
                    e
                })
                .collect::<Vec<_>>()
        };
        // 견줄 값: 묶지 않고 수정한 날짜순 (이름순은 만든 차례와 같아 정렬할 것이 없다)
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        let entries = make();
        let t0 = std::time::Instant::now();
        t.set_entries(entries, Arrange { key: OrderKey::Modified, ..Default::default() }, false);
        println!("no group, by date: set_entries {:?}", t0.elapsed());
        for group in GroupKey::ALL {
            let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
            let entries = make();
            let t0 = std::time::Instant::now();
            t.set_entries(entries, Arrange { group, ..Default::default() }, false);
            println!("{:?}: set_entries {:?}, {} groups", group, t0.elapsed(), t.sections.len());
        }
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
        // 트리 보기는 새 번호 6 (#150): 모르는 판은 99처럼 자세히 보기로 연다
        assert_eq!(ViewMode::Tree.code(), 6);
        assert_eq!(ViewMode::from_code(6), ViewMode::Tree);
        for v in ViewMode::ALL {
            assert_eq!(ViewMode::from_code(v.code()), v);
        }
    }

    /// 묶음 머리글에 쓸 꼴: (이름, 그 묶음의 항목들)
    fn groups(t: &Tab) -> Vec<(String, Vec<String>)> {
        let all = names(t);
        t.sections.iter().map(|s| (s.label.clone(), all[s.start..s.start + s.len].to_vec())).collect()
    }

    fn group(label: &str, items: &[&str]) -> (String, Vec<String>) {
        (label.to_string(), items.iter().map(|s| s.to_string()).collect())
    }

    fn by_type() -> Arrange {
        Arrange { group: GroupKey::Type, ..Default::default() }
    }

    /// 분류 (#120): 순서의 층은 고정 → 묶음 → 폴더 먼저 → 정렬 기준. 묶음은 보이는 목록을 빈틈없이 나눈다
    #[test]
    fn grouping_splits_the_view_into_sections() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(sample(), Arrange::default(), false);
        assert!(t.sections.is_empty(), "no grouping, no sections");
        let plain = names(&t);
        t.rebuild_view(by_type(), false);
        assert_eq!(groups(&t), [group("폴더", &["사진", "자료"]), group("PNG 파일", &["a.png"]), group("TXT 파일", &["b.txt", "c.txt"])]);
        assert_eq!(t.sections.iter().map(|s| s.len).sum::<usize>(), t.view.len());
        // 묶음 안의 순서는 정렬 기준·방향을 따른다 (유형순이 아닌 이름 내림차순)
        t.rebuild_view(Arrange { desc: true, ..by_type() }, false);
        assert_eq!(groups(&t), [group("폴더", &["자료", "사진"]), group("PNG 파일", &["a.png"]), group("TXT 파일", &["c.txt", "b.txt"])]);
        // 유형으로 정렬하면서 유형으로 묶으면 묶음의 차례도 방향을 따른다
        t.rebuild_view(Arrange { key: OrderKey::Type, desc: true, group: GroupKey::Type }, false);
        assert_eq!(groups(&t).iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), ["TXT 파일", "PNG 파일", "폴더"]);
        // 끄면 예전 순서 그대로
        t.rebuild_view(Arrange::default(), false);
        assert!(t.sections.is_empty());
        assert_eq!(names(&t), plain);
    }

    /// 유형(확장자순)에서 확장자 없는 파일은 오름차순·내림차순 모두 파일 가운데 맨 뒤 (엑셀의 빈 칸처럼, #187).
    /// 유형으로 묶어도 '확장자 없음'이 파일 묶음의 끝이다
    #[test]
    fn files_without_extension_come_last_by_type() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        let mut all = sample();
        all.extend([item("README", Kind::File, 60, 2), item("z.zip", Kind::File, 70, 3), item("LICENSE", Kind::File, 80, 4)]);
        t.set_entries(all, Arrange::default(), false);
        assert_eq!(names(&t), ["사진", "자료", "a.png", "b.txt", "c.txt", "LICENSE", "README", "z.zip"], "by name they mix");
        t.rebuild_view(Arrange { key: OrderKey::Type, ..Default::default() }, false);
        assert_eq!(names(&t), ["사진", "자료", "a.png", "b.txt", "c.txt", "z.zip", "LICENSE", "README"]);
        t.rebuild_view(Arrange { key: OrderKey::Type, desc: true, ..Default::default() }, false);
        assert_eq!(names(&t), ["자료", "사진", "z.zip", "c.txt", "b.txt", "a.png", "README", "LICENSE"], "still last, names reversed among them");
        t.rebuild_view(by_type(), false);
        assert_eq!(
            groups(&t),
            [group("폴더", &["사진", "자료"]), group("PNG 파일", &["a.png"]), group("TXT 파일", &["b.txt", "c.txt"]), group("ZIP 파일", &["z.zip"]), group("확장자 없음", &["LICENSE", "README"])]
        );
        // 유형으로 정렬하며 묶어 묶음의 차례가 뒤집혀도 파일 묶음의 끝 (폴더 묶음은 전처럼 방향을 따른다)
        t.rebuild_view(Arrange { key: OrderKey::Type, desc: true, group: GroupKey::Type }, false);
        assert_eq!(groups(&t).iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), ["ZIP 파일", "TXT 파일", "PNG 파일", "확장자 없음", "폴더"]);
    }

    /// 고정한 항목은 묶지 않고 맨 위의 '고정됨' 묶음에 모인다. 고정이 없으면 그 묶음도 없다
    #[test]
    fn pinned_items_form_their_own_group() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["c.txt", "자료"]);
        t.set_entries(sample(), by_type(), false);
        assert_eq!(groups(&t), [group("고정됨", &["자료", "c.txt"]), group("폴더", &["사진"]), group("PNG 파일", &["a.png"]), group("TXT 파일", &["b.txt"])]);
        assert_eq!(t.pinned(), 2, "the pinned group is the head of the view");
        assert!(t.set_tops(Default::default()));
        t.rebuild_view(by_type(), false);
        assert_eq!(groups(&t)[0], group("폴더", &["사진", "자료"]));
        assert_eq!(t.pinned(), 0);
    }

    /// 걸러 보기로 고정한 항목이 빠지면 맨 앞의 고정 수도 준다 (따라오는 묶음은 보이는 것만)
    #[test]
    fn pinned_counts_only_the_shown_head() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.tops = tops(&["c.txt", "a.png"]);
        t.set_entries(sample(), Arrange::default(), false);
        assert_eq!(t.pinned(), 2);
        t.filter = "c.".into();
        t.rebuild_view(Arrange::default(), false);
        assert_eq!(t.pinned(), 1);
        t.filter = "b.".into();
        t.rebuild_view(Arrange::default(), false);
        assert_eq!(t.pinned(), 0);
    }

    /// 걸러 보기·숨김이 먼저다: 항목이 모두 빠진 묶음은 머리글도 없다. 다시 읽어도 묶음이 유지된다
    #[test]
    fn filter_hidden_and_reload_keep_the_groups_consistent() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        let mut entries = sample();
        let mut h = Entry::from_str(".secret.md", Kind::File);
        h.attrs = ATTR_HIDDEN;
        entries.push(h);
        t.set_entries(entries, by_type(), false);
        assert!(groups(&t).iter().all(|g| g.0 != "MD 파일"), "the hidden file's group is not shown");
        t.rebuild_view(by_type(), true);
        assert!(groups(&t).contains(&group("MD 파일", &[".secret.md"])));
        t.filter = "txt".into();
        t.rebuild_view(by_type(), true);
        assert_eq!(groups(&t), [group("TXT 파일", &["b.txt", "c.txt"])]);
        t.filter = "없는 이름".into();
        t.rebuild_view(by_type(), true);
        assert!(t.sections.is_empty() && t.view.is_empty());
        t.filter.clear();
        // 다시 읽기 (폴더 감시): 새 파일이 제 묶음에 들어간다
        let mut again = sample();
        again.push(item("d.png", Kind::File, 1, 1));
        t.set_entries(again, by_type(), false);
        assert_eq!(groups(&t), [group("폴더", &["사진", "자료"]), group("PNG 파일", &["a.png", "d.png"]), group("TXT 파일", &["b.txt", "c.txt"])]);
    }

    /// 분류를 바꿔도 커서·선택·범위 기준은 같은 항목에 남고, 키 이동은 보이는 순서대로 묶음을 넘는다
    #[test]
    fn regrouping_keeps_the_cursor_and_keys_cross_groups() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(sample(), Arrange::default(), false);
        let at = names(&t).iter().position(|n| n == "b.txt").unwrap();
        t.move_cursor(at, false, false);
        t.rebuild_view(by_type(), false);
        assert_eq!(names(&t)[t.cursor], "b.txt");
        assert!(t.entries[t.view[t.cursor] as usize].selected);
        // Shift+위: PNG 묶음의 a.png까지 고른다
        t.move_cursor(t.cursor - 1, true, false);
        assert_eq!(names(&t)[t.cursor], "a.png");
        assert_eq!(t.selection_stats().0, 2);
    }

    /// 내 PC는 묶지 않는다. 기준을 고르거나 방향을 바꿔도 분류는 그대로 남는다
    #[test]
    fn the_computer_list_is_not_grouped_and_sorting_keeps_the_group() {
        let drive = |name: &str, path: &str| {
            let mut e = Entry::from_str(name, Kind::Drive);
            e.target = Some(path.into());
            e
        };
        let mut t = Tab::new(1, Location::Computer);
        t.set_entries(vec![drive("로컬 디스크 (C:)", "C:\\"), drive("로컬 디스크 (D:)", "D:\\")], by_type(), false);
        assert!(t.sections.is_empty());
        let a = by_type();
        assert_eq!(a.toggled(OrderKey::Name).group, GroupKey::Type);
        assert_eq!(a.toggled(OrderKey::Size), Arrange { key: OrderKey::Size, desc: true, group: GroupKey::Type });
        assert_eq!(Arrange::from(Sort::default()).group, GroupKey::None);
    }

    /// 세션 값: 분류가 없으면 예전 숫자 그대로 (0–4), 있으면 위 네 비트에 실린다. 모르는 값은 이름·없음
    #[test]
    fn arrange_codes_round_trip_and_stay_compatible() {
        for key in OrderKey::ALL {
            assert_eq!(Arrange { key, ..Default::default() }.code(), key.to_u8());
            for group in GroupKey::ALL {
                let a = Arrange { key, desc: true, group };
                assert_eq!(Arrange::from_code(a.code(), true), a);
            }
        }
        assert_eq!(Arrange::from_code(4, false), Arrange { key: OrderKey::Created, ..Default::default() });
        assert_eq!(Arrange::from_code(0xF9, false), Arrange::default());
        // 분류를 모르는 쪽(맥, 옛 버전)은 이름순으로 읽는다
        assert_eq!(SortKey::from_u8(Arrange { key: OrderKey::Size, desc: false, group: GroupKey::Type }.code()), SortKey::Name);
    }

    /// 회귀 (PR #129 리뷰): 목록을 비우면 묶음도 비운다. 다른 폴더로 가는 동안이나 읽지 못했을 때 앞 폴더의 머리글이 남지 않는다
    #[test]
    fn clearing_the_list_clears_the_groups() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(sample(), by_type(), false);
        assert_eq!(t.shown_sections().len(), 3);
        t.reset_view_state();
        assert!(t.sections.is_empty() && t.shown_sections().is_empty());
        t.set_entries(sample(), by_type(), false);
        t.clear_list();
        assert!(t.sections.is_empty() && t.entries.is_empty() && t.view.is_empty());
        // 묶음과 맞지 않게 view만 바뀌어 있어도 화면에는 내주지 않는다
        t.set_entries(sample(), by_type(), false);
        t.view.pop();
        assert!(t.shown_sections().is_empty());
        t.view.clear();
        assert!(t.shown_sections().is_empty());
    }
}
