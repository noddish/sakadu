//! 설정 창: 왼쪽에 분류, 오른쪽에 "이름 + 조작" 줄을 카드로 묶어 보여 준다. 설명은 줄에 마우스를 올리면 말풍선으로 보인다.
//! 창 전체를 덮고 Esc나 ←로 닫는다. F1은 도움말 쪽을 바로 연다

use super::*;
use crate::keys::{ACTIONS, Action, Combo, Keymap};
use crate::theme::ACCENTS;
use sakadu::ui::rail::RailSide;
use sakadu::ui::ws_switch::WsView;

const SIDE_W: f32 = 220.0;
/// 창이 좁으면(크기 150% 등) 분류를 아이콘만으로 줄인다
const SIDE_W_COMPACT: f32 = 60.0;
const CONTENT_W: f32 = 680.0;
/// 줄 제목에 남겨 둘 최소 폭. 조작이 이보다 넓게 차지하면 조작을 제목 아래로 내린다
const LABEL_MIN_W: f32 = 140.0;
/// 왼쪽 분류가 시작하는 높이: 창 위쪽 빈 자리(앱 아이콘) 아래. 기본 화면의 사이드바와 같은 높이다
const NAV_TOP: f32 = WORKBAR_H;
/// 카드 안 줄 높이: 한 줄(이름과 조작), 두 줄(이름과 본문)
const SET_ROW_H: f32 = 44.0;
const SET_ROW_H2: f32 = 60.0;
/// 조작(단추, 고르기 판, 키 칩)의 높이
const CTL_H: f32 = 28.0;
/// 스위치
const TOGGLE_W: f32 = 36.0;
const TOGGLE_H: f32 = 20.0;
/// 화면 크기(%): − + 단추로 5%씩, 세션 파일이 받는 범위 안에서 (session.rs의 zoom)
const ZOOM_STEP: u32 = 5;
const ZOOM_RANGE: (u32, u32) = (80, 200);
/// − 숫자 + 조작: 단추 폭, 숫자 자리 폭
const STEP_BTN_W: f32 = 32.0;
const STEP_VALUE_W: f32 = 64.0;
/// 나란한 단추 사이
const BTN_GAP: f32 = 8.0;
/// 글자 입력 칸의 폭
const TEXT_W: f32 = 240.0;
const THEMES: [(&str, &str); 3] = [("system", "시스템"), ("light", "밝게"), ("dark", "어둡게")];
const DATE_STYLES: [(&str, &str); 2] = [("relative", "오늘·어제"), ("full", "날짜와 시각")];
/// 좁은 칸에서 자세히 보기의 열: 가로 스크롤(켜짐) 또는 열 숨기기
const WIDE_COLS: [(bool, &str); 2] = [(true, "가로 스크롤"), (false, "열 숨기기")];
/// 작업 공간 아이콘 모음(레일)을 두는 변
/// 작업 공간 표시 방식 (화면 설정의 '작업 공간 표시')
const WS_VIEWS: [(WsView, &str); 3] = [(WsView::Rail, "아이콘 나열"), (WsView::Carousel, "회전판"), (WsView::Dropdown, "목록")];
const RAIL_SIDES: [(RailSide, &str); 4] = [(RailSide::Left, "왼쪽"), (RailSide::Right, "오른쪽"), (RailSide::Top, "위"), (RailSide::Bottom, "아래")];
/// 사이드바에서 위에 둘 묶음 (session::Look::side_common_first)
const SIDE_ORDERS: [(bool, &str); 2] = [(false, "고정한 곳 먼저"), (true, "즐겨찾기 먼저")];
/// 기본 보기 줄의 설명 (#177)
const DEF_DESC: &str = "‘모든 칸에 적용’과 새 작업 공간이 쓰는 값 · 칸에서 바꾼 정렬·보기는 그 칸에 그대로 남아요";

/// 기본 정렬 단추의 글: "이름 · 오름차순"
fn def_sort_label(sort: Arrange) -> String {
    format!("{} · {}", sort.key.label(), if sort.desc { "내림차순" } else { "오름차순" })
}

/// 선택지 표(값, 이름)에서 값이 key인 자리. 없으면 or
fn opt_index<K: PartialEq<Q>, Q: ?Sized>(table: &[(K, &str)], key: &Q, or: usize) -> usize {
    table.iter().position(|o| o.0 == *key).unwrap_or(or)
}

/// 선택지 표의 이름들 (단추에 보일 글)
fn opt_labels<K>(table: &[(K, &str)]) -> Vec<String> {
    table.iter().map(|o| o.1.to_string()).collect()
}

/// 선택지 표의 i번째 값 (넘으면 마지막)
fn opt_at<K: Copy>(table: &[(K, &str)], i: usize) -> K {
    table[i.min(table.len() - 1)].0
}
const G_GEAR: u16 = 0xE713;
const G_COLOR: u16 = 0xE790;
const G_KEYBOARD: u16 = 0xE765;
const G_HELP: u16 = 0xE897;
const G_INFO: u16 = 0xE946;
const G_LINK: u16 = 0xE71B;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    General,
    Look,
    Search,
    Spaces,
    Keys,
    Help,
    About,
}

const PAGES: [(Page, &str, u16); 7] = [
    (Page::General, "일반", G_GEAR),
    (Page::Look, "화면", G_COLOR),
    (Page::Search, "검색", G_SEARCH),
    (Page::Spaces, "폴더 묶기", G_LINK),
    (Page::Keys, "단축키", G_KEYBOARD),
    (Page::Help, "도움말", G_HELP),
    (Page::About, "정보", G_INFO),
];

/// 설정 줄의 조작
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ctl {
    NewTab,
    SideNewTab,
    ReuseTab,
    TreeFollow,
    /// 최근 위치 기록·보이기, 비우기 (#167)
    StartRecent,
    Tips,
    RecentClear,
    /// '모든 공간'에 늘 보일 곳 하나 (place_choices 번호)
    Place(u8),
    Hidden,
    Preview,
    AutoCard,
    DefaultFm,
    Tray,
    Theme,
    Accent,
    Font,
    Zoom,
    Dates,
    WideCols,
    WsView,
    Rail,
    SideOrder,
    /// 기본 보기 (#177): 정렬 기준·방향, 분류 방법, 보기 형태 (누르면 메뉴)
    DefSort,
    DefGroup,
    DefView,
    /// 기본 보기를 모든 Workspace의 칸에 걸기 (먼저 묻는다)
    DefApply,
    /// Link 함께 보기 (#168: 보기 방식 메뉴의 체크 줄과 같은 값)
    LinkZones,
    Service,
    Global,
    Key(Action),
    KeysReset,
    FolderRemove,
    FolderAdd,
    GitHub,
    Releases,
    /// 새 버전 알리기를 켜고 끄기, 찾아 둔 새 버전으로 업데이트
    UpdateCheck,
    UpdateAsk,
    Update,
    DataFolder,
    /// 공유 공간(#145) 번호마다: 공유 폴더 열기, 이름 바꾸기, 구성 폴더(index: 몇 번째) 메뉴, 폴더 더하기, 공유 끝내기, 사라진 공유 폴더 다시 고르기
    SpaceOpen(u8),
    SpaceRename(u8),
    SpaceMember(u8, u8),
    SpaceAdd(u8),
    SpaceEnd(u8),
    SpacePick(u8),
    /// 어디에도 안 보이는 항목이 든 범위 폴더 열기 (#168)
    SpaceUnseen(u8),
    /// 공유 공간 기록을 바로 앞에 저장했던 것으로 되돌리기
    SpacesUndo,
    /// 새 Link 만들기 판 (#168, link_make): 이름 칸, 묶을 폴더(표시해 둔 것) 더하기와 몇 번째 빼기, 만들기, 모두 빼기
    LinkName,
    MarkAdd,
    MarkRemove(u8),
    MarksMake,
    MarksClear,
    /// 확장자별 우클릭 메뉴 줄 (#179) 번호마다: 위로·아래로 옮기기, 빼기 메뉴
    MenuLine(u8),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SetHit {
    Panel,
    /// 카드 안의 줄 (조작이 아닌 곳). 누르면 아무 일도 없고, 올려 두면 설명이 뜬다
    Row(usize),
    Back,
    Nav(Page),
    /// 조작과 그 안의 몇 번째 칸(테마·색·크기 버튼, 폴더 줄)
    Ctl(Ctl, usize),
}

pub struct Settings {
    pub page: Page,
    scroll: f32,
    /// 단축키를 바꾸는 중인 줄 (다음에 누르는 키를 받는다)
    capture: Option<Ctl>,
    /// 마지막 안내 (겹친 단축키 등)
    note: Option<String>,
    /// '지금 확인'의 결과 (설정을 닫으면 잊는다)
    by_hand: Option<sakadu::update::ByHand>,
    /// 키보드 초점 (Tab·방향키로 옮기고 Enter·Space로 누른다). 마우스로 누르면 지운다
    focus: Option<SetHit>,
    // 레지스트리·서비스 상태와 넣을 수 있는 폴더는 열 때와 바꾼 뒤에만 읽는다
    default_fm: bool,
    tray: bool,
    service: bool,
    candidates: Vec<String>,
    /// 공유 공간마다 공유 폴더가 이 PC 디스크에서 사라졌는지 (네트워크 폴더는 보지 않는다: false)
    space_gone: Vec<bool>,
    /// 공간마다 어느 연결된 폴더에서도 보이지 않는 항목의 수 (#168: 함께 볼 폴더가 모두 그 Link에서 빠졌다)
    space_unseen: Vec<usize>,
    /// 되돌릴 앞 기록(spaces.prev.txt)이 있는지
    space_prev: bool,
}

/// 화면에 놓인 것들. 그리기와 누른 곳 찾기가 같은 배치를 쓴다
enum Item {
    Nav { r: R, label: &'static str, glyph: u16, on: bool, hit: SetHit },
    Back(R),
    Title(R, String),
    Header(R, String),
    Card(R),
    Divider(R),
    /// 줄의 글자. row는 줄 전체 자리(마우스를 올리면 설명이 뜬다), index는 그 쪽에서 몇 번째 줄인지
    Label { title: R, desc: R, t: String, d: String, status: String, body: bool, row: R, index: usize },
    Toggle { r: R, on: bool, hit: SetHit },
    Seg { r: R, label: String, on: bool, hit: SetHit },
    SegFrame(R),
    Swatch { r: R, color: Color, on: bool, hit: SetHit },
    Button { r: R, label: String, chevron: bool, hit: SetHit },
    /// − 숫자 + 조작의 가운데 숫자 (누를 수 없다)
    Value(R, String),
    Key { r: R, label: String, capturing: bool, empty: bool, hit: SetHit },
    /// 글자 입력 칸. 누르면 그 자리에 입력 상자가 열린다 (editing: 열려 있는 동안)
    Text { r: R, text: String, editing: bool, hit: SetHit },
    Note(R, String),
}

/// 줄 오른쪽의 조작
enum Widget {
    None,
    Toggle(bool, Ctl),
    Seg(Vec<String>, usize, Ctl),
    Swatches(Vec<Color>, usize),
    Drop(String, Ctl),
    Button(String, Ctl, usize),
    /// 나란한 단추들
    Buttons(Vec<(String, Ctl)>),
    Key(String, bool, Ctl),
    /// 글자 입력 칸 (지금 글자)
    Text(String, Ctl),
    /// − 숫자 + : 0번은 줄이기, 1번은 늘리기 (키보드 ←→도 같다)
    Stepper(String, Ctl),
}

struct Row {
    title: String,
    /// 설명. 줄에 마우스를 올리면 말풍선으로 보인다 (body면 이름 아래 둘째 줄에 늘 보인다)
    desc: String,
    /// 이름 옆에 늘 보이는 상태 (훑는 중, 연결 안 됨처럼 지금 어떤지)
    status: String,
    body: bool,
    widget: Widget,
}

struct Card {
    header: String,
    rows: Vec<Row>,
}

fn row(title: impl Into<String>, desc: impl Into<String>, widget: Widget) -> Row {
    Row { title: title.into(), desc: desc.into(), status: String::new(), body: false, widget }
}

/// 상태가 이름 옆에 보이는 줄
fn row_status(title: impl Into<String>, status: impl Into<String>, desc: impl Into<String>, widget: Widget) -> Row {
    Row { status: status.into(), ..row(title, desc, widget) }
}

/// 설명이 곧 내용인 줄 (도움말, 정보): 이름 아래 둘째 줄에 늘 보인다
fn row_body(title: impl Into<String>, desc: impl Into<String>, widget: Widget) -> Row {
    Row { body: true, ..row(title, desc, widget) }
}

impl App {
    pub(super) fn toggle_settings(&mut self, page: Page) {
        match &self.settings {
            Some(s) if s.page == page => self.close_settings(),
            _ => self.open_settings(page),
        }
    }

    pub(super) fn open_settings(&mut self, page: Page) {
        self.close_palette();
        self.close_peek();
        self.fav_blur();
        if self.edit_mode != EditMode::None {
            self.cancel_edit();
        }
        let s = Settings {
            page,
            scroll: 0.0,
            capture: None,
            note: None,
            by_hand: None,
            focus: None,
            default_fm: false,
            tray: false,
            service: false,
            candidates: Vec::new(),
            space_gone: Vec::new(),
            space_unseen: Vec::new(),
            space_prev: false,
        };
        self.settings = Some(s);
        self.refresh_settings();
        self.hover = Hit::None;
        self.layout_edits();
        self.focus();
        self.invalidate();
    }

    pub(super) fn close_settings(&mut self) {
        if self.settings.take().is_some() {
            self.layout_edits();
            self.focus();
            self.invalidate();
        }
    }

    /// 레지스트리·서비스 상태, 넣을 수 있는 폴더를 다시 읽는다 (설정을 바꾼 뒤, 창이 다시 활성화될 때)
    pub(super) fn refresh_settings(&mut self) {
        if self.settings.is_none() {
            return;
        }
        let default_fm = crate::defaultfm::is_registered(crate::defaultfm::CLASSES);
        let tray = crate::tray::is_enabled(crate::tray::RUN_KEY);
        let service = crate::service::is_installed();
        let candidates: Vec<String> =
            self.visible_dirs().into_iter().filter(|d| self.folders.covering(d).is_none() && crate::folders::outside_disk_index(d)).collect();
        let space_gone = self.spaces.list().iter().map(|sp| is_local_path(&sp.folder) && !std::path::Path::new(&sp.folder).is_dir()).collect();
        let space_unseen = self.spaces.list().iter().map(scopes::unseen_items).collect();
        let space_prev = sakadu::spaces::Spaces::load_prev().is_some_and(|prev| prev != self.spaces);
        if let Some(s) = &mut self.settings {
            (s.default_fm, s.tray, s.service, s.candidates) = (default_fm, tray, service, candidates);
            (s.space_gone, s.space_unseen, s.space_prev) = (space_gone, space_unseen, space_prev);
        }
        self.invalidate();
    }

    pub(super) fn settings_note(&mut self, note: impl Into<String>) {
        if let Some(s) = &mut self.settings {
            s.note = Some(note.into());
        }
        self.place_link_name();
        self.invalidate();
    }

    pub(super) fn update_by_hand(&self) -> Option<sakadu::update::ByHand> {
        self.settings.as_ref()?.by_hand
    }

    pub(super) fn set_update_by_hand(&mut self, state: Option<sakadu::update::ByHand>) {
        crate::diag::log(|| format!("update by hand: {state:?}"));
        if let Some(s) = &mut self.settings {
            s.by_hand = state;
        }
        self.invalidate();
    }

    pub(super) fn clear_settings_note(&mut self) {
        if let Some(s) = &mut self.settings {
            s.note = None;
        }
        self.place_link_name();
        self.invalidate();
    }

    /// 키보드 초점을 그 조작에 둔다
    pub(super) fn focus_setting(&mut self, ctl: Ctl) {
        if let Some(s) = &mut self.settings {
            s.focus = Some(SetHit::Ctl(ctl, 0));
        }
    }

    /// 새 Link의 이름 칸 자리 (#168). 그 칸이 없거나 창 밖으로 밀려났으면 None
    pub(super) fn link_name_rect(&self) -> Option<R> {
        let (items, _) = self.settings_items();
        items.iter().find_map(|item| match item {
            Item::Text { r, hit: SetHit::Ctl(Ctl::LinkName, _), .. } if r.t >= 0.0 && r.b <= self.h => Some(*r),
            _ => None,
        })
    }

    /// 이름 칸을 쓰는 동안 줄이 밀리면(스크롤, 안내가 뜸) 입력 상자도 따라간다
    fn place_link_name(&mut self) {
        if self.edit_mode == EditMode::LinkName {
            self.layout_edits();
        }
    }

    // ---------- 쪽마다 줄 ----------

    /// 설명 끝에 붙일 단축키 (" · Ctrl+H"). 키를 지웠으면 빈 글
    fn key_hint(&self, a: Action) -> String {
        self.keys.get(a).map(|c| format!(" · {}", c.label())).unwrap_or_default()
    }

    fn key_label(&self, a: Action) -> String {
        self.keys.get(a).map(Combo::label).unwrap_or_else(|| "없음".to_string())
    }

    /// '우클릭 메뉴' 카드의 줄 (#179): 확장자별로 둔 앱마다 한 줄 (관리 메뉴로 옮기고 뺀다). 없으면 넣는 법
    fn menu_rows(&self) -> Vec<Row> {
        if self.menus.is_empty() {
            return vec![row_body(
                "확장자별로 둔 앱이 없어요",
                "파일 우클릭 › 연결 프로그램 › 첫 메뉴에 두기에서 앱을 고르면 열기 아래에 보여요",
                Widget::None,
            )];
        }
        self.menus
            .entries()
            .enumerate()
            .map(|(k, m)| row(format!(".{} · {}", m.ext, m.label()), format!("{} · 이 종류의 파일을 우클릭하면 열기 바로 아래에 보여요", m.id), Widget::Drop("관리".into(), Ctl::MenuLine(k as u8))))
            .collect()
    }

    fn settings_cards(&self, s: &Settings) -> (&'static str, Vec<Card>) {
        match s.page {
            Page::General => {
                let new_tab = match self.new_tab_home.as_str() {
                    session::NEW_TAB_START => "시작 화면".to_string(),
                    "::computer" | "" => "내 PC".to_string(),
                    session::NEW_TAB_SAME => "지금 탭과 같은 폴더".to_string(),
                    p => util::file_name(p).to_string(),
                };
                (
                    "일반",
                    vec![
                        Card {
                            header: "기본".into(),
                            rows: vec![
                                row("새 탭을 열 위치", "새 탭(+)을 열 때 처음 보여 줄 곳", Widget::Drop(new_tab, Ctl::NewTab)),
                                row("써 볼 기능 보이기", "새 탭 위쪽에 아직 써 보지 않은 기능을 카드로 보여요", Widget::Toggle(self.look.tips, Ctl::Tips)),
                                row(
                                    "숨김 항목 보기",
                                    format!("숨김 파일과 폴더도 목록에 보여요 · 도구 막대의 눈 단추와 같아요{}", self.key_hint(Action::Hidden)),
                                    Widget::Toggle(self.show_hidden, Ctl::Hidden),
                                ),
                                row(
                                    "미리 보기 창",
                                    format!("고른 파일을 오른쪽에서 바로 봐요 · 지금 작업 공간에만 걸려요{}", self.key_hint(Action::Preview)),
                                    Widget::Toggle(self.preview.is_some(), Ctl::Preview),
                                ),
                                row("자동 미리 보기 카드", "그림·글 파일을 고르면 다른 칸 아래쪽에 작게 띄워요", Widget::Toggle(self.auto_card, Ctl::AutoCard)),
                            ],
                        },
                        Card {
                            header: "최근 위치".into(),
                            rows: vec![
                                row(
                                    "최근 위치 보이기",
                                    "다녀간 폴더를 시작 화면과 명령 메뉴(Ctrl+K)에 보여요 · 끄면 기록도 멈춰요",
                                    Widget::Toggle(self.look.start_recent, Ctl::StartRecent),
                                ),
                                row(
                                    "최근 위치 비우기",
                                    if self.recent.is_empty() { "남은 최근 위치가 없어요".to_string() } else { format!("남은 최근 위치 {}곳을 지워요", self.recent.len()) },
                                    Widget::Button("비우기".into(), Ctl::RecentClear, 0),
                                ),
                            ],
                        },
                        Card {
                            header: "사이드바".into(),
                            rows: vec![
                                row(
                                    "폴더를 새 탭에서 열기",
                                    "고정한 곳과 즐겨찾기의 폴더를 새 탭으로 열어요 · Ctrl+클릭은 반대로",
                                    Widget::Toggle(self.look.side_new_tab, Ctl::SideNewTab),
                                ),
                                row(
                                    "열려 있는 폴더는 그 탭으로",
                                    "보이는 칸에 이미 열린 폴더면 새로 열지 않고 그 탭으로 가요",
                                    Widget::Toggle(self.look.reuse_tab, Ctl::ReuseTab),
                                ),
                                row("열린 폴더까지 펼치기", "지금 보는 폴더를 내 PC 아래 폴더 트리에서 펼쳐 보여요", Widget::Toggle(self.look.tree_follow, Ctl::TreeFollow)),
                                row(
                                    "사이드바 순서",
                                    "고정한 곳(이 공간에만)과 즐겨찾기(내 PC 포함) 가운데 어느 쪽을 위에 둘지 골라요",
                                    Widget::Seg(opt_labels(&SIDE_ORDERS), opt_index(&SIDE_ORDERS, &self.look.side_common_first, 0), Ctl::SideOrder),
                                ),
                            ],
                        },
                        Card { header: "우클릭 메뉴".into(), rows: self.menu_rows() },
                        Card {
                            header: "즐겨찾기에 늘 보일 곳".into(),
                            rows: self
                                .place_choices()
                                .into_iter()
                                .enumerate()
                                .map(|(i, (key, name, path))| row(&name, &path, Widget::Toggle(self.place_on(&key), Ctl::Place(i as u8))))
                                .collect(),
                        },
                        Card {
                            header: "Windows와 함께".into(),
                            rows: vec![
                                row("기본 파일 관리자로 사용", "폴더를 열 때와 Win+E를 Sakadu로 열어요", Widget::Toggle(s.default_fm, Ctl::DefaultFm)),
                                row(
                                    "트레이에서 대기",
                                    "창을 닫아도 단축키로 바로 검색하고, 로그인할 때 창 없이 시작해요",
                                    Widget::Toggle(s.tray, Ctl::Tray),
                                ),
                            ],
                        },
                    ],
                )
            }
            Page::Look => {
                let theme = opt_index(&THEMES, &self.look.theme, 0);
                let accent = ACCENTS.iter().position(|a| a.0 == self.look.accent).unwrap_or(1);
                let colors = ACCENTS.iter().map(|a| crate::theme::accent_color(a.0, self.theme.dark).unwrap_or(self.theme.accent)).collect();
                let font = if self.look.font.is_empty() { "기본 (맑은 고딕)".to_string() } else { self.look.font.clone() };
                let dates = opt_index(&DATE_STYLES, &self.look.dates, 0);
                let ws_view = opt_index(&WS_VIEWS, &self.ws_view(), 0);
                let rail = opt_index(&RAIL_SIDES, &self.rail_side(), 0);
                let wide = opt_index(&WIDE_COLS, &self.look.wide_cols, 0);
                (
                    "화면",
                    vec![
                        Card {
                            header: "모양".into(),
                            rows: vec![
                                row("테마", "시스템은 Windows의 앱 모드를 따라가요", Widget::Seg(opt_labels(&THEMES), theme, Ctl::Theme)),
                                row_status(
                                    "강조 색",
                                    ACCENTS[accent].1,
                                    "고른 줄·키보드 초점·켜진 단추에 쓰는 색 · 작업 공간에 색을 정했으면 그 색이 먼저예요",
                                    Widget::Swatches(colors, accent),
                                ),
                                row("글꼴", "목록·메뉴·검색 창에 쓰는 글꼴", Widget::Drop(font, Ctl::Font)),
                                row("크기", "화면 전체를 크게 또는 작게 (5%씩)", Widget::Stepper(format!("{}%", self.look.zoom), Ctl::Zoom)),
                            ],
                        },
                        Card {
                            header: "목록".into(),
                            rows: vec![
                                row("날짜", "목록의 수정한 날짜를 짧게(오늘 10:24·11월 3일) 또는 그대로", Widget::Seg(opt_labels(&DATE_STYLES), dates, Ctl::Dates)),
                                row("좁은 칸", "자세히 보기에서 칸이 좁을 때 옆으로 밀어 보거나, 뒤쪽 열을 숨겨요", Widget::Seg(opt_labels(&WIDE_COLS), wide, Ctl::WideCols)),
                                row("기본 정렬", DEF_DESC, Widget::Drop(def_sort_label(self.look.def_sort), Ctl::DefSort)),
                                row("기본 분류", DEF_DESC, Widget::Drop(self.look.def_sort.group.label().to_string(), Ctl::DefGroup)),
                                row("기본 보기 형태", DEF_DESC, Widget::Drop(self.look.def_view.label().to_string(), Ctl::DefView)),
                                row(
                                    "모든 칸에 적용",
                                    "모든 작업 공간의 칸에 기본 정렬·분류·보기 형태를 한 번에 걸어요 · 탭과 열 너비는 그대로예요",
                                    Widget::Button("적용…".into(), Ctl::DefApply, 0),
                                ),
                            ],
                        },
                        Card {
                            header: "작업 공간".into(),
                            rows: [
                                vec![row(
                                    "작업 공간 표시",
                                    "아이콘을 창 가장자리에 늘어놓거나, 사이드바 맨 위에서 돌려 보거나 목록에서 골라요",
                                    Widget::Seg(opt_labels(&WS_VIEWS), ws_view, Ctl::WsView),
                                )],
                                // 레일의 자리는 아이콘 나열일 때만 고른다 (회전판형·드롭박스형에는 레일이 없다)
                                if self.ws_view() == WsView::Rail {
                                    vec![row("작업 공간 아이콘", "작업 공간 아이콘 모음을 창의 어느 쪽에 둘지 골라요", Widget::Seg(opt_labels(&RAIL_SIDES), rail, Ctl::Rail))]
                                } else {
                                    Vec::new()
                                },
                            ]
                            .into_iter()
                            .flatten()
                            .collect(),
                        },
                    ],
                )
            }
            Page::Search => {
                let mut folders: Vec<Row> = self
                    .folders
                    .list()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (path, state))| {
                        // 지금 어떤지(훑는 중, 연결 안 됨)만 이름 옆에 두고, 개수는 말풍선으로
                        let (status, desc) = match state {
                            crate::folders::State::Scanning => ("훑는 중", String::new()),
                            crate::folders::State::Ready(n) => ("", format!("항목 {}개", util::grouped(n as u64))),
                            crate::folders::State::Offline => ("연결 안 됨", "5분마다 다시 시도해요".to_string()),
                        };
                        row_status(path, status, desc, Widget::Button("빼기".into(), Ctl::FolderRemove, i))
                    })
                    .collect();
                folders.extend(s.candidates.iter().enumerate().map(|(i, p)| row_status(p.as_str(), "아직 검색 범위 밖", "열어 둔 폴더", Widget::Button("넣기".into(), Ctl::FolderAdd, i))));
                if folders.is_empty() {
                    folders.push(row_body("넣은 폴더가 없어요", "공유폴더나 USB를 아무 칸에나 열어 두면 여기서 넣을 수 있어요", Widget::None));
                }
                let service = if s.service {
                    row_status("검색 서비스", "설치됨", "이 PC의 NTFS 디스크 전체를 이름으로 바로 찾아요", Widget::Button("제거…".into(), Ctl::Service, 0))
                } else {
                    row("검색 서비스", "설치하면 디스크 전체를 바로 찾아요 · 관리자 승인이 한 번 필요해요", Widget::Button("설치…".into(), Ctl::Service, 0))
                };
                ("검색", vec![Card { header: "디스크 검색".into(), rows: vec![service] }, Card { header: "검색에 넣은 폴더 (공유폴더·USB)".into(), rows: folders }])
            }
            Page::Spaces => ("폴더 묶기", self.space_cards(s)),
            Page::Keys => {
                let capturing = |c: Ctl| s.capture == Some(c);
                // 정한 키라도 Windows에 등록되지 않았으면(다른 프로그램이 먼저 씀) 동작하는 것처럼 보이지 않게 한다
                let (global, global_desc) = match (self.keys.global, &self.hotkey) {
                    (Some(c), Some(_)) => (c.label(), "다른 앱을 쓰다가도 바로 · 트레이 대기를 켜 두면 창을 닫아도 돼요".to_string()),
                    (Some(c), None) => (format!("{} · 등록 안 됨", c.label()), "다른 프로그램이 이 키를 쓰고 있어 지금은 동작하지 않아요 · 눌러서 다른 키로".to_string()),
                    (None, Some(hk)) => (format!("자동 ({hk})"), "다른 앱을 쓰다가도 바로 · 트레이 대기를 켜 두면 창을 닫아도 돼요".to_string()),
                    (None, None) => ("없음".to_string(), "후보 키를 모두 다른 프로그램이 쓰고 있어요 · 눌러서 직접 정하기".to_string()),
                };
                let mut actions: Vec<Row> = ACTIONS
                    .iter()
                    .map(|(a, _, name, _)| row(*name, "누르고 새 키를 누르세요 · Esc 취소 · Backspace 지우기", Widget::Key(self.key_label(*a), capturing(Ctl::Key(*a)), Ctl::Key(*a))))
                    .collect();
                actions.push(row("기본값으로 되돌리기", "바꾼 단축키를 모두 처음대로", Widget::Button("되돌리기".into(), Ctl::KeysReset, 0)));
                (
                    "단축키",
                    vec![
                        Card {
                            header: "어디서든".into(),
                            rows: vec![row("검색 창 띄우기", global_desc, Widget::Key(global, capturing(Ctl::Global), Ctl::Global))],
                        },
                        Card { header: "Sakadu 안에서".into(), rows: actions },
                    ],
                )
            }
            Page::Help => {
                let k = |a: Action| self.keys.get(a).map(Combo::label).unwrap_or_else(|| "단축키 없음".into());
                let tip = |t: &str, d: String| row_body(t, d, Widget::None);
                (
                    "도움말",
                    vec![
                        Card {
                            header: format!("검색 ({})", k(Action::Search)),
                            rows: vec![
                                tip("여러 낱말", "띄어 쓰면 모두 들어간 것만 찾아요 · 견적 2026".into()),
                                tip("또는", "사이에 |를 넣으면 그중 하나라도 · 견적 | 계약서 ·여러 줄을 붙여넣으면 한 번에".into()),
                                tip("경로로 찾기", "끝에 \\를 붙이면 경로에서 찾아요 · 업무\\".into()),
                                tip("고르고 열기", "한 번 누르면 고르고 미리 보기, 두 번 누르거나 Enter로 열어요".into()),
                                tip("여러 개 다루기", "Ctrl·Shift+클릭으로 고르고 Enter 모두 열기 · Ctrl+C 파일 복사".into()),
                                tip("위치 열기", "Ctrl+Enter · 지금 칸에서 그 폴더를 열고 파일을 골라 둬요 · Shift+Enter는 새 탭".into()),
                                tip("패널", "결과는 두고 칸에서 일해요 · Esc는 키보드만 칸으로 · 지금 폴더 칩은 지금 칸 아래만".into()),
                            ],
                        },
                        Card {
                            header: "목록과 탭".into(),
                            rows: vec![
                                tip("걸러 보기", "목록에서 글자를 치면 지금 폴더에서 바로 걸러요 · Esc로 풀기".into()),
                                tip("여러 개 고르기", "빈 곳이나 날짜 칸에서 끌면 네모 상자로 · Ctrl을 누르면 더하기".into()),
                                tip("맨 위에 고정", format!("{} · 고른 파일·폴더를 이 폴더의 목록 맨 위에, 다시 누르면 풀기 · 스크롤해도 위에 남아요 · 우클릭 메뉴로도", k(Action::PinTop))),
                                tip("숨기기", format!("{} · 고른 파일·폴더를 숨겨요, 모두 숨긴 것이면 숨김 풀기 · 폴더는 폴더만 · 숨긴 것은 {}로 보여요 · 우클릭 메뉴로도", k(Action::HideItems), k(Action::Hidden))),
                                tip("압축", "파일·폴더를 우클릭 → 압축하기 · 압축 파일은 우클릭 → 압축 풀기 · 압축 파일을 두 번 누르면 풀지 않고 안을 볼 수 있어요".into()),
                                tip("탭 옮기기", "탭을 끌어 순서를 바꾸거나 다른 칸으로 · Ctrl+Tab 다음 탭".into()),
                                tip("새 탭", format!("{} · 즐겨찾기 폴더·최근 위치·드라이브에서 고르기 · 글자를 치고 Enter로 바로", k(Action::NewTab))),
                                tip("칸 이동", format!("Tab · Shift+Tab, 칸 나누기는 {}", layout_keys(&self.keys))),
                                tip("되돌리기", format!("{} · 이름 바꾸기·이동·복사·휴지통 삭제·숨기기·압축을 마지막 것부터 · 작업 뒤 알림의 되돌리기 단추로도", k(Action::Undo))),
                                tip("명령 메뉴", format!("{} · 열린 탭·즐겨찾기·최근 위치로 가고, 명령을 이름이나 초성으로 찾아 실행해요 · Alt+Enter 옆 칸, Ctrl+Enter 새 탭", k(Action::Commands))),
                                tip(
                                    "작업 공간",
                                    "작업 공간마다 화면(칸·탭·패널·미리 보기·검색어)과 고정한 곳, 색을 따로 기억해요 · 작업 공간 메뉴의 ‘새 작업 공간 만들기’로 지금 화면을 새 작업 공간으로, 우클릭으로 이름·색 바꾸기 · 보이는 방식은 설정 → 화면".into(),
                                ),
                                tip("폴더 묶기", "폴더 둘 이상을 묶어 모음 폴더 하나의 파일을 함께 봐요 · 폴더들을 골라 우클릭 → ‘폴더 묶기’ → ‘고른 폴더 묶기’ · 멀리 있는 폴더는 ‘묶을 폴더로 표시’ 하거나 설정 → 폴더 묶기에서 더해요 · 모음 폴더를 열면 묶인 폴더의 파일도 아래에 보여요 · 함께 보는 파일은 지우면 모든 곳에서 함께 지워져요".into()),
                                tip("훑어보기", "Space · 고른 파일을 큰 창으로 봐요 · ↑↓로 다른 파일, Space·Esc로 닫기".into()),
                                tip("자동 미리 보기 카드", format!("설정 → 일반에서 켜면 그림이나 글 파일을 고를 때 다른 칸 아래쪽에 카드로 보여요 · PDF·Office 문서는 미리 보기 창({})에서", k(Action::Preview))),
                                tip("미리 보기 고정", format!("{}로 연 미리 보기의 핀 · 다른 파일을 골라도 그 파일을 계속 보고, 같은 드라이브 안에서 이름이 바뀌거나 옮겨져도 따라가요", k(Action::Preview))),
                            ],
                        },
                        Card {
                            header: format!("고정한 곳과 즐겨찾기 ({})", k(Action::Favorites)),
                            rows: vec![
                                tip("이 공간에 고정", format!("{} · 고른 폴더·파일, 없으면 지금 폴더 · 탭·폴더의 우클릭 메뉴 · 파일이나 탭을 사이드바 위쪽에 끌어 놓기", k(Action::AddFavorite))),
                                tip("즐겨찾기", "어느 작업 공간에서나 보여요 · 고정한 줄을 우클릭해 ‘즐겨찾기에 두기’ · 파일을 사이드바에서 내 PC가 있는 쪽에 끌어 놓기".into()),
                                tip("키보드", format!("{} · ↑↓로 고정한 곳, 내 PC, 즐겨찾기의 줄을 오가고 Enter로 열어요 · 고정한 곳은 F2로 이름을 바꾸고, Del로 풀고, Ctrl+↑↓로 순서 바꾸기", k(Action::Favorites))),
                                tip("그룹", "그룹 줄을 누르거나 →·←로 펼치고 접어요 · 끌어서 순서를 바꾸거나 그룹에 넣기".into()),
                            ],
                        },
                    ],
                )
            }
            Page::About => (
                "정보",
                vec![Card {
                    header: String::new(),
                    rows: vec![
                        row_body(format!("Sakadu {}", env!("CARGO_PKG_VERSION")), "가볍고 빠른 Windows 멀티뷰 파일 관리자", Widget::Button("GitHub".into(), Ctl::GitHub, 0)),
                        self.update_row(),
                        row_body(
                            "새 버전 알리기",
                            if self.update.check { "창을 볼 때와 10분마다 GitHub에 새 버전을 확인해요 · 파일 이름이나 검색어는 보내지 않아요" } else { "꺼 두어도 위의 ‘지금 확인’으로 직접 확인하고 업데이트할 수 있어요" },
                            Widget::Toggle(self.update.check, Ctl::UpdateCheck),
                        ),
                        row_body("설정 파일", "%APPDATA%\\Sakadu · 세션·즐겨찾기·단축키", Widget::Button("폴더 열기".into(), Ctl::DataFolder, 0)),
                        row_body("라이선스", "GPL-3.0-or-later", Widget::None),
                    ],
                }],
            ),
        }
    }

    /// 정보의 '새 버전' 줄: 찾아 둔 새 버전이 있으면 그 자리에서 업데이트한다 ('나중에'를 눌러 알림이 없을 때도)
    fn update_row(&self) -> Row {
        use sakadu::update::Stage;
        let releases = || Widget::Button("릴리스 열기".into(), Ctl::Releases, 0);
        match self.update_info() {
            (Some(s @ (Stage::Getting(_) | Stage::Installing)), _) => row_body("새 버전", s.text(), Widget::None),
            (Some(Stage::Failed), _) => row_body("새 버전", "업데이트하지 못했어요 · 릴리스 페이지에서 직접 받을 수 있어요", releases()),
            (_, Some(v)) => row_body(format!("새 버전 {v}"), "받아서 바꾸고 다시 켜요 · 화면은 그대로 돌아와요", Widget::Button("업데이트".into(), Ctl::Update, 0)),
            _ => row_body(
                "새 버전",
                sakadu::update::by_hand_text(self.update_by_hand()),
                Widget::Buttons(vec![("릴리스 열기".into(), Ctl::Releases), ("지금 확인".into(), Ctl::UpdateAsk)]),
            ),
        }
    }

    // ---------- 배치 ----------

    /// 왼쪽 분류의 폭 (좁은 창에서는 아이콘만)
    fn side_w(&self) -> f32 {
        if self.w < 640.0 { SIDE_W_COMPACT } else { SIDE_W }
    }

    fn settings_items(&self) -> (Vec<Item>, f32) {
        let mut items = Vec::new();
        let Some(s) = &self.settings else { return (items, 0.0) };
        let g = &self.gfx;
        let side = self.side_w();
        // 왼쪽 분류: 창 위쪽 빈 자리 아래에서 시작한다. 줄은 사이드바와 같은 높이(28)
        items.push(Item::Back(R::new(8.0, NAV_TOP + 2.0, side - 8.0, NAV_TOP + 30.0)));
        for (i, (page, label, glyph)) in PAGES.iter().enumerate() {
            let y = NAV_TOP + 40.0 + i as f32 * 32.0;
            items.push(Item::Nav { r: R::new(8.0, y, side - 8.0, y + 28.0), label, glyph: *glyph, on: s.page == *page, hit: SetHit::Nav(*page) });
        }
        // 오른쪽 내용: 창이 좁아도(크기 150% 등) 오른쪽으로 넘치지 않게 여백부터 줄인다
        let avail = self.w - side;
        let margin = if avail > 480.0 { 24.0 } else { 12.0 };
        let w = CONTENT_W.min(avail - 2.0 * margin).max(200.0);
        let l = side + ((avail - w) / 2.0).max(margin);
        let r = l + w;
        let mut y = 16.0 - s.scroll;
        let (title, cards) = self.settings_cards(s);
        items.push(Item::Title(R::new(l + 4.0, y, r, y + 20.0), title.to_string()));
        y += 32.0;
        if let Some(note) = &s.note {
            items.push(Item::Note(R::new(l, y, r, y + 32.0), note.clone()));
            y += 44.0;
        }
        let mut index = 0;
        for card in cards {
            if !card.header.is_empty() {
                items.push(Item::Header(R::new(l + 4.0, y, r, y + 16.0), card.header));
                y += 20.0;
            }
            let top = y;
            let mut parts = Vec::new();
            for (i, rw) in card.rows.into_iter().enumerate() {
                let two = rw.body && !rw.desc.is_empty();
                let label_h = if two { SET_ROW_H2 } else { SET_ROW_H };
                if i > 0 {
                    parts.push(Item::Divider(R::new(l + 16.0, y, r - 16.0, y + 1.0)));
                }
                let cr = r - 16.0;
                let tl = l + 16.0;
                // 조작이 이름 자리를 너무 많이 먹으면 이름 아래 줄로 내린다
                let (ww, wh) = widget_size(g, &rw.widget);
                let stacked = ww > 0.0 && (cr - tl) - ww - 16.0 < LABEL_MIN_W;
                let h = if stacked { label_h + wh + 8.0 } else { label_h };
                let cy = if stacked { y + label_h + wh / 2.0 - 4.0 } else { y + h / 2.0 };
                let half = CTL_H / 2.0;
                // 오른쪽 조작부터 놓고 남은 폭을 글자에 준다
                let mut wl = cr;
                match rw.widget {
                    Widget::None => {}
                    Widget::Toggle(on, ctl) => {
                        let tr = R::new(cr - ww, cy - wh / 2.0, cr, cy + wh / 2.0);
                        wl = tr.l;
                        parts.push(Item::Toggle { r: tr, on, hit: SetHit::Ctl(ctl, 0) });
                    }
                    Widget::Seg(labels, on, ctl) => {
                        let widths: Vec<f32> = labels.iter().map(|t| g.measure(t, Font::Normal) + 24.0).collect();
                        let mut x = cr - ww;
                        wl = x;
                        parts.push(Item::SegFrame(R::new(x, cy - half, cr, cy + half)));
                        for (k, (label, sw)) in labels.into_iter().zip(widths).enumerate() {
                            parts.push(Item::Seg { r: R::new(x, cy - half, x + sw, cy + half), label, on: k == on, hit: SetHit::Ctl(ctl, k) });
                            x += sw;
                        }
                    }
                    Widget::Swatches(colors, on) => {
                        let mut x = cr - ww;
                        wl = x;
                        for (k, color) in colors.into_iter().enumerate() {
                            parts.push(Item::Swatch { r: R::new(x, cy - 12.0, x + 24.0, cy + 12.0), color, on: k == on, hit: SetHit::Ctl(Ctl::Accent, k) });
                            x += 36.0;
                        }
                    }
                    Widget::Drop(label, ctl) => {
                        let br = R::new(cr - ww, cy - half, cr, cy + half);
                        wl = br.l;
                        parts.push(Item::Button { r: br, label, chevron: true, hit: SetHit::Ctl(ctl, 0) });
                    }
                    Widget::Button(label, ctl, k) => {
                        let br = R::new(cr - ww, cy - half, cr, cy + half);
                        wl = br.l;
                        parts.push(Item::Button { r: br, label, chevron: false, hit: SetHit::Ctl(ctl, k) });
                    }
                    Widget::Buttons(list) => {
                        let mut x = cr - ww;
                        wl = x;
                        for (label, ctl) in list {
                            let bw = button_w(g, &label);
                            parts.push(Item::Button { r: R::new(x, cy - half, x + bw, cy + half), label, chevron: false, hit: SetHit::Ctl(ctl, 0) });
                            x += bw + BTN_GAP;
                        }
                    }
                    Widget::Key(label, capturing, ctl) => {
                        let shown = if capturing { "키를 누르세요…".to_string() } else { label.clone() };
                        let br = R::new(cr - ww, cy - half, cr, cy + half);
                        wl = br.l;
                        parts.push(Item::Key { r: br, label: shown, capturing, empty: label == "없음", hit: SetHit::Ctl(ctl, 0) });
                    }
                    Widget::Text(text, ctl) => {
                        let br = R::new((cr - ww).max(tl), cy - half, cr, cy + half);
                        wl = br.l;
                        parts.push(Item::Text { r: br, text, editing: self.edit_mode == EditMode::LinkName, hit: SetHit::Ctl(ctl, 0) });
                    }
                    Widget::Stepper(value, ctl) => {
                        let l = cr - ww;
                        wl = l;
                        parts.push(Item::Button { r: R::new(l, cy - half, l + STEP_BTN_W, cy + half), label: "−".into(), chevron: false, hit: SetHit::Ctl(ctl, 0) });
                        parts.push(Item::Value(R::new(l + STEP_BTN_W, cy - half, cr - STEP_BTN_W, cy + half), value));
                        parts.push(Item::Button { r: R::new(cr - STEP_BTN_W, cy - half, cr, cy + half), label: "+".into(), chevron: false, hit: SetHit::Ctl(ctl, 1) });
                    }
                }
                let tr = if stacked { cr } else { (wl - 16.0).max(tl + 60.0) };
                let (title, desc) = if two {
                    (R::new(tl, y + 12.0, tr, y + 32.0), R::new(tl, y + 32.0, tr, y + 48.0))
                } else {
                    (R::new(tl, y, tr, y + label_h), R::new(tl, y, tl, y))
                };
                parts.push(Item::Label { title, desc, t: rw.title, d: rw.desc, status: rw.status, body: two, row: R::new(l, y, r, y + h), index });
                index += 1;
                y += h;
            }
            items.push(Item::Card(R::new(l, top, r, y)));
            items.extend(parts);
            y += 20.0;
        }
        (items, y + s.scroll + 20.0)
    }

    pub(super) fn settings_hit(&self, x: f32, y: f32) -> SetHit {
        let (items, _) = self.settings_items();
        let side = self.side_w();
        let content = x >= side;
        for item in items.iter().rev() {
            let (r, hit) = match item {
                Item::Nav { r, hit, .. }
                | Item::Toggle { r, hit, .. }
                | Item::Seg { r, hit, .. }
                | Item::Swatch { r, hit, .. }
                | Item::Button { r, hit, .. }
                | Item::Key { r, hit, .. }
                | Item::Text { r, hit, .. } => (*r, *hit),
                Item::Back(r) => (*r, SetHit::Back),
                _ => continue,
            };
            // 내용 쪽은 스크롤되어 왼쪽 분류 아래로 들어간 것을 누르지 않게
            let in_side = r.r <= side;
            if r.contains(x, y) && in_side != content {
                return hit;
            }
        }
        if content {
            for item in &items {
                if let Item::Label { row, index, .. } = item
                    && row.contains(x, y)
                {
                    return SetHit::Row(*index);
                }
            }
        }
        SetHit::Panel
    }

    /// 줄에 마우스를 올리면(키보드 초점이 그 줄의 조작에 있어도) 보여 줄 설명: (줄 이름 자리, 설명)
    pub(super) fn settings_tip(&self) -> Option<(R, String)> {
        let s = self.settings.as_ref()?;
        // 키를 받거나 이름을 적는 동안에는 말풍선이 아래 줄을 가리지 않게
        if s.capture.is_some() || self.edit_mode == EditMode::LinkName {
            return None;
        }
        let (items, _) = self.settings_items();
        // 마우스가 가리키는 것이 먼저, 없으면 키보드 초점이 있는 조작
        let target = match self.hover {
            Hit::Set(h @ (SetHit::Row(_) | SetHit::Ctl(..))) => h,
            _ => s.focus.filter(|f| matches!(f, SetHit::Ctl(..)))?,
        };
        let at = items.iter().find_map(|item| match item {
            Item::Label { row, index, .. } if target == SetHit::Row(*index) => Some(*row),
            Item::Toggle { r, hit, .. } | Item::Seg { r, hit, .. } | Item::Swatch { r, hit, .. } | Item::Button { r, hit, .. } | Item::Key { r, hit, .. } | Item::Text { r, hit, .. } if *hit == target => Some(*r),
            _ => None,
        })?;
        let (cx, cy) = (at.cx(), at.cy());
        items.iter().find_map(|item| match item {
            Item::Label { title, desc, t: name, d, body, row, .. } if row.contains(cx, cy) && !d.is_empty() => {
                // 본문으로 늘 보이는 설명은 잘렸을 때만 말풍선으로 다 보여 준다
                if *body && self.gfx.measure(d, Font::Small) <= desc.w() {
                    return None;
                }
                let w = self.gfx.measure(name, Font::Normal).min(title.w());
                Some((R::new(title.l, row.t + 8.0, title.l + w, row.b - 8.0), d.clone()))
            }
            _ => None,
        })
    }

    pub(super) fn settings_wheel(&mut self, dy: f32) {
        let (_, total) = self.settings_items();
        let max = (total - self.h).max(0.0);
        if let Some(s) = &mut self.settings {
            s.scroll = (s.scroll + dy).clamp(0.0, max);
        }
        self.place_link_name();
        self.invalidate();
    }

    // ---------- 누르기 ----------

    pub(super) fn settings_click(&mut self, hit: SetHit, x: f32, y: f32) {
        // 이름 칸을 쓰다가 다른 곳을 누르면 그 글자를 받아 둔다
        if self.edit_mode == EditMode::LinkName {
            self.commit_rename();
        }
        let Some(s) = &mut self.settings else { return };
        s.focus = None;
        // 단축키를 받는 중에 다른 곳을 누르면 그만둔다
        if s.capture.is_some() && !matches!(hit, SetHit::Ctl(Ctl::Key(_) | Ctl::Global, _)) {
            s.capture = None;
        }
        match hit {
            SetHit::Back => self.close_settings(),
            SetHit::Nav(page) => {
                s.page = page;
                s.scroll = 0.0;
                s.capture = None;
                s.note = None;
                self.refresh_settings();
            }
            SetHit::Panel | SetHit::Row(_) => {}
            SetHit::Ctl(ctl, i) => self.settings_ctl(ctl, i, x, y),
        }
        self.invalidate();
    }

    /// '모든 공간'에 늘 보이게 할 수 있는 곳: (설정 이름, 보일 이름, 경로). 사용자 폴더, 그다음 지금 있는 드라이브 (#96)
    fn place_choices(&self) -> Vec<(String, String, String)> {
        let known = self.places.known.iter().map(|(k, d)| (k.to_string(), d.name.clone(), d.path.clone()));
        known.chain(self.places.drives.iter().map(|d| (d.path.clone(), d.name.clone(), d.path.clone()))).take(u8::MAX as usize).collect()
    }

    fn place_on(&self, key: &str) -> bool {
        self.look.places.iter().any(|k| k.eq_ignore_ascii_case(key))
    }

    fn settings_ctl(&mut self, ctl: Ctl, i: usize, x: f32, y: f32) {
        match ctl {
            Ctl::Hidden => self.toggle_hidden(),
            Ctl::UpdateCheck => self.set_update_check(!self.update.check),
            Ctl::UpdateAsk => self.update_ask(),
            Ctl::Update => self.update_press(),
            Ctl::LinkZones => {
                let on = !self.look.link_zones;
                self.set_link_zones(on);
            }
            Ctl::Preview => self.toggle_preview(),
            Ctl::AutoCard => self.toggle_auto_card(),
            Ctl::SideNewTab => {
                self.look.side_new_tab = !self.look.side_new_tab;
                self.save_session();
            }
            Ctl::ReuseTab => {
                self.look.reuse_tab = !self.look.reuse_tab;
                self.save_session();
            }
            Ctl::TreeFollow => {
                self.look.tree_follow = !self.look.tree_follow;
                self.tree_followed = None;
                self.tree_follow();
                self.save_session();
            }
            Ctl::StartRecent => {
                self.look.start_recent = !self.look.start_recent;
                self.start_changed();
                self.save_session();
            }
            Ctl::Tips => {
                self.look.tips = !self.look.tips;
                self.start_changed();
                self.save_session();
            }
            Ctl::RecentClear => {
                self.recent.clear();
                self.start_changed();
                self.save_session();
            }
            Ctl::Place(n) => {
                let Some((key, _, _)) = self.place_choices().into_iter().nth(n as usize) else { return };
                if self.place_on(&key) {
                    self.look.places.retain(|k| !k.eq_ignore_ascii_case(&key));
                } else {
                    self.look.places.push(key);
                }
                // 사이드바 줄 수가 바뀐다: 그 아래의 폴더 트리 줄을 다시 모으고 스크롤을 맞춘다
                self.tree_changed();
                self.save_session();
            }
            Ctl::Theme => {
                self.look.theme = opt_at(&THEMES, i).to_string();
                self.apply_look(LookPart::Colors);
            }
            Ctl::Accent => {
                self.look.accent = ACCENTS[i.min(ACCENTS.len() - 1)].0.to_string();
                self.apply_look(LookPart::Colors);
            }
            Ctl::Zoom => {
                let (lo, hi) = ZOOM_RANGE;
                // 5%에 맞지 않는 예전 값(예: 112)은 그 방향의 다음 5% 자리로
                let z = self.look.zoom;
                let next = if i == 0 { (z - 1) / ZOOM_STEP * ZOOM_STEP } else { (z / ZOOM_STEP + 1) * ZOOM_STEP };
                let next = next.clamp(lo, hi);
                if next != z {
                    self.look.zoom = next;
                    self.apply_look(LookPart::Zoom);
                }
            }
            Ctl::Dates => {
                self.look.dates = opt_at(&DATE_STYLES, i).to_string();
                self.save_session();
            }
            Ctl::WideCols => {
                self.look.wide_cols = opt_at(&WIDE_COLS, i);
                // 가로 스크롤을 끄면 밀려 있던 칸을 되돌리고, 이름 상자도 새 자리에 맞춘다
                self.after_resize_drag();
                self.save_session();
            }
            Ctl::WsView => {
                self.look.spaces = opt_at(&WS_VIEWS, i).key().to_string();
                // 레일 띠가 생기거나 없어지면 패널·칸·미리 보기 자리가 함께 바뀐다: 스크롤과 입력 상자를 새 자리에 맞춘다.
                // 설정 줄도 다시 만든다 (레일 자리 줄은 아이콘 나열일 때만 있다)
                self.side_clamp_scroll();
                self.after_resize_drag();
                self.save_session();
                self.refresh_settings();
            }
            Ctl::Rail => {
                self.look.rail = opt_at(&RAIL_SIDES, i).key().to_string();
                // 레일이 옮겨 가면 패널·칸·미리 보기 자리가 함께 바뀐다: 스크롤과 입력 상자를 새 자리에 맞춘다
                self.side_clamp_scroll();
                self.after_resize_drag();
                self.save_session();
            }
            Ctl::SideOrder => {
                self.look.side_common_first = opt_at(&SIDE_ORDERS, i);
                // 두 묶음의 자리가 바뀐다: 스크롤과 이름 입력 상자를 새 자리에 맞춘다
                self.side_scroll = 0.0;
                self.side_clamp_scroll();
                self.after_resize_drag();
                self.save_session();
            }
            Ctl::Tray => {
                let on = self.settings.as_ref().is_some_and(|s| s.tray);
                let msg = self.set_tray_option(!on);
                self.refresh_settings();
                self.settings_note(msg);
            }
            Ctl::FolderAdd => {
                let Some(path) = self.settings.as_ref().and_then(|s| s.candidates.get(i).cloned()) else { return };
                let msg = match self.folders.add(&path) {
                    Ok(()) => format!("검색에 넣었어요: {path}"),
                    Err(e) => crate::folders::save_failed(&e),
                };
                self.refresh_settings();
                self.settings_note(msg);
            }
            Ctl::Key(_) | Ctl::Global => {
                if let Some(s) = &mut self.settings {
                    s.capture = if s.capture == Some(ctl) { None } else { Some(ctl) };
                    s.note = None;
                }
            }
            Ctl::KeysReset => {
                self.keys = Keymap::default();
                let saved = self.keys.save();
                self.register_global_hotkey();
                self.settings_note(match saved {
                    Ok(()) => "단축키를 모두 처음대로 되돌렸어요".to_string(),
                    Err(e) => format!("단축키를 저장하지 못했어요: {}", sakadu::errtext::io(&e)),
                });
            }
            Ctl::SpaceOpen(k) => {
                let Some(folder) = self.spaces.get(k as usize).map(|s| s.folder.clone()) else { return };
                self.close_settings();
                let p = self.active;
                self.open_loc(p, Location::Dir(folder), true, true);
            }
            Ctl::SpaceUnseen(k) => self.open_unseen(k as usize),
            Ctl::SpaceRename(k) => self.rename_space_from_settings(k as usize),
            Ctl::MarkRemove(m) => {
                let Some(dir) = self.space_marks.list().get(m as usize).cloned() else { return };
                self.space_marks.unmark(&dir);
                self.refresh_settings();
                self.settings_note(format!("뺐어요: {dir}"));
            }
            Ctl::MarksClear => {
                self.space_marks.clear();
                self.refresh_settings();
                self.settings_note("폴더를 모두 뺐어요");
            }
            Ctl::LinkName => self.begin_link_name(),
            // 메뉴·확인 창·다른 프로그램을 띄우는 것은 App 빌림 밖에서
            Ctl::SpaceMember(..) | Ctl::SpaceAdd(_) | Ctl::SpaceEnd(_) | Ctl::SpacePick(_) | Ctl::SpacesUndo | Ctl::MarkAdd | Ctl::MarksMake | Ctl::MenuLine(_) => {
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::Settings { ctl, index: i, pt });
            }
            Ctl::NewTab | Ctl::Font | Ctl::DefSort | Ctl::DefGroup | Ctl::DefView | Ctl::DefApply | Ctl::DefaultFm | Ctl::Service | Ctl::FolderRemove | Ctl::GitHub | Ctl::Releases | Ctl::DataFolder => {
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::Settings { ctl, index: i, pt });
            }
        }
    }

    /// 트레이 대기를 켜거나 끈다. 결과 안내 문구를 돌려준다
    pub(super) fn set_tray_option(&mut self, on: bool) -> String {
        if !on {
            crate::tray::disable(crate::tray::RUN_KEY);
            self.set_tray(false);
            return "트레이 대기를 껐어요. 이제 창을 닫으면 Sakadu가 끝나요".to_string();
        }
        // 기본 파일 관리자와 같은 위치에 복사해 두고 그 파일을 로그인할 때 실행한다
        let r = crate::defaultfm::copy_self().and_then(|exe| crate::tray::enable(crate::tray::RUN_KEY, &exe));
        crate::diag::log(|| format!("tray: enable -> {r:?}"));
        match r {
            Ok(()) => {
                self.set_tray(true);
                "이제 창을 닫아도 트레이에서 기다리고, 로그인할 때도 창 없이 시작해요".to_string()
            }
            Err(e) => format!("시작 프로그램에 등록하지 못했어요: {e}"),
        }
    }

    /// 설정 창이 열려 있을 때의 키. 단축키를 받는 중이면 그 키를 새 단축키로
    pub(super) fn settings_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        let Some(s) = &self.settings else { return false };
        if let Some(target) = s.capture {
            // 수정 키만 누른 동안은 기다린다
            if matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN | VK_LCONTROL | VK_RCONTROL | VK_LSHIFT | VK_RSHIFT | VK_LMENU | VK_RMENU) {
                return true;
            }
            let combo = Combo::now(vk.0);
            let plain = !combo.ctrl && !combo.alt && !combo.shift;
            if vk == VK_ESCAPE && plain {
                self.settings.as_mut().unwrap().capture = None;
            } else if matches!(vk, VK_BACK | VK_DELETE) && plain {
                self.assign_key(target, None);
            } else if !combo.usable() || (target == Ctl::Global && !combo.ctrl && !combo.alt) {
                self.settings_note("Ctrl이나 Alt와 함께 누르거나, F1~F12 같은 기능 키를 써 주세요 (어디서든 검색은 Ctrl·Alt 조합만)");
            } else {
                self.assign_key(target, Some(combo));
            }
            self.invalidate();
            return true;
        }
        // Alt+F4는 창 닫기 (처리하지 않고 넘겨야 Windows가 닫는다)
        if vk == VK_F4 && key_down(VK_MENU) {
            return false;
        }
        // 바꿀 수 있는 단축키(설정·도움말)를 먼저 본다: Ctrl+Tab 같은 조합으로 정해 둘 수도 있다
        if let Some(a @ (Action::Settings | Action::Help)) = self.keys.find(Combo::now(vk.0)) {
            self.run_action(a);
            return true;
        }
        match vk {
            VK_ESCAPE => self.close_settings(),
            VK_RETURN | VK_SPACE => {
                self.settings_press_focus();
            }
            VK_TAB | VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT => {
                self.settings_nav_key(vk);
            }
            // 도움말처럼 긴 쪽을 키보드로 끝까지 읽을 수 있게
            VK_PRIOR => self.settings_wheel(-(self.h - 80.0).max(40.0)),
            VK_NEXT => self.settings_wheel((self.h - 80.0).max(40.0)),
            VK_HOME => self.settings_wheel(-f32::MAX / 2.0),
            VK_END => self.settings_wheel(f32::MAX / 2.0),
            _ => {}
        }
        true
    }

    fn assign_key(&mut self, target: Ctl, combo: Option<Combo>) {
        if let Some(s) = &mut self.settings {
            s.capture = None;
        }
        let note = match target {
            Ctl::Global => {
                let before = self.keys.global;
                self.keys.global = combo;
                match combo {
                    None => {
                        self.register_global_hotkey();
                        None
                    }
                    Some(c) if self.register_global_hotkey() => {
                        // 어디서든 키는 Windows가 먼저 가로채, 같은 키의 Sakadu 안 동작은 키로 부를 수 없게 된다.
                        // 겹친 동작을 알려 주고 그쪽 단축키는 비운다 (Sakadu 안에서 키를 겹쳐 정할 때와 같은 방식)
                        self.keys.find(c).map(|a| {
                            self.keys.set(a, None);
                            format!("{}는 ‘{}’에 쓰던 키예요. 이제 어디서든 검색 창을 띄우고, ‘{1}’ 단축키는 비웠어요", c.label(), crate::keys::name(a))
                        })
                    }
                    Some(c) => {
                        // 다른 프로그램이 이미 쓰는 키: 예전 키로 되돌린다
                        self.keys.global = before;
                        self.register_global_hotkey();
                        Some(format!("{}는 다른 프로그램이 이미 쓰고 있어 등록하지 못했어요", c.label()))
                    }
                }
            }
            // 어디서든 검색 키와 같은 키는 Sakadu 안에 들어오지 않으므로 받지 않는다
            Ctl::Key(_) if combo.is_some_and(|c| self.keys.global == Some(c) || self.hotkey.as_deref() == Some(c.label().as_str())) => {
                Some(format!("{}는 어디서든 검색 창을 띄우는 키라서 여기에 쓸 수 없어요", combo.map(Combo::label).unwrap_or_default()))
            }
            Ctl::Key(a) => self.keys.set(a, combo).map(|other| format!("‘{}’에 쓰던 키라서 그쪽 단축키는 비웠어요", crate::keys::name(other))),
            _ => None,
        };
        if let Err(e) = self.keys.save() {
            self.settings_note(format!("단축키를 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
            return;
        }
        if let Some(n) = note {
            self.settings_note(n);
        } else if let Some(s) = &mut self.settings {
            s.note = None;
        }
    }

    // ---------- 그리기 ----------

    pub(super) fn paint_settings(&self) {
        let t = self.theme;
        let g = &self.gfx;
        let hover = self.hover;
        let hot = |h: SetHit| hover == Hit::Set(h);
        let (items, _) = self.settings_items();
        g.fill(R::new(0.0, 0.0, self.w, self.h), t.window);
        let side = self.side_w();
        // 왼쪽 분류는 기본 화면의 사이드바처럼 창 바탕 위에 그대로 놓는다 (고대비에서만 선으로 가른다)
        if t.high_contrast {
            g.fill(R::new(side - 1.0, 0.0, side, self.h), t.border);
        }
        let track = super::sidebar::seg_track(&t);
        let hover_bg = super::sidebar::hover_fill(&t);
        // 내용 먼저(스크롤되어 위로 넘어가도 분류를 가리지 않게 잘라서), 분류는 그 위에
        g.clip(R::new(side, 0.0, self.w, self.h));
        for item in &items {
            match item {
                Item::Title(r, text) => g.text(text, *r, Font::Title, t.text),
                Item::Header(r, text) => g.text(text, *r, Font::Label, t.faint),
                Item::Value(r, text) => {
                    g.text(text, *r, Font::Hint, t.text);
                }
                Item::Note(r, text) => {
                    g.fill_round(*r, R_CTRL, super::sidebar::well(&t));
                    g.text(text, R::new(r.l + 12.0, r.t, r.r - 12.0, r.b), Font::Normal, t.text);
                }
                Item::Card(r) => {
                    if !t.high_contrast && !t.dark {
                        super::soft_shadow(g, *r, RADIUS, 6.0, 0.06, false);
                    }
                    g.fill_round(*r, RADIUS, t.pane);
                    if t.high_contrast || t.dark {
                        g.stroke_round(r.inset(0.5, 0.5), RADIUS, t.border, 1.0);
                    }
                }
                Item::Divider(r) => g.fill(*r, divider(&t)),
                Item::Label { title, desc, t: tt, d, status, body, .. } => {
                    g.text(tt, *title, Font::Normal, t.text);
                    // 상태는 이름 바로 옆에 (자리가 없으면 그리지 않는다)
                    if !status.is_empty() {
                        let x = title.l + g.measure(tt, Font::Normal) + 12.0;
                        if x + 24.0 < title.r {
                            g.text(status, R::new(x, title.t, title.r, title.b), Font::Small, t.dim);
                        }
                    }
                    if *body && !d.is_empty() {
                        g.text(d, *desc, Font::Small, t.dim);
                    }
                }
                Item::Toggle { r, on, hit } => {
                    let h = hot(*hit);
                    let knob = |x: f32, c: Color| g.fill_round(R::new(x - 8.0, r.t + 2.0, x + 8.0, r.b - 2.0), 8.0, c);
                    let radius = r.h() / 2.0;
                    if t.high_contrast {
                        // 고대비: 켠 것은 강조 색 면, 끈 것은 테두리
                        if *on {
                            g.fill_round(*r, radius, t.accent);
                            knob(r.r - radius, t.sel_text);
                        } else {
                            g.fill_round(*r, radius, if h { t.hover } else { t.field });
                            g.stroke_round(r.inset(0.5, 0.5), radius, t.border, 1.0);
                            knob(r.l + radius, t.text);
                        }
                    } else if *on {
                        // 켠 것: 옅은 강조 색 바탕에 강조 색 손잡이 (진하게 채우지 않는다)
                        g.fill_round(*r, radius, t.accent_soft);
                        if h {
                            g.fill_round(*r, radius, alpha(t.accent, 0.14));
                        }
                        knob(r.r - radius, t.accent);
                    } else {
                        // 끈 것: 옅은 면만으로는 바탕과 잘 구분되지 않아 테두리를 두른다
                        g.fill_round(*r, radius, alpha(t.text, if h { 0.16 } else { 0.10 }));
                        g.stroke_round(r.inset(0.5, 0.5), radius, t.faint, 1.0);
                        knob(r.l + radius, if t.dark { t.dim } else { Color::WHITE });
                    }
                }
                // 칸 나누기 판과 같은 모양: 들어간 판 위에 고른 것만 흰 면
                Item::SegFrame(r) => {
                    g.fill_round(*r, R_CTRL, track);
                    if t.high_contrast {
                        g.stroke_round(r.inset(0.5, 0.5), R_CTRL, t.border, 1.0);
                    }
                }
                Item::Seg { r, label, on, hit } => {
                    let sr = r.inset(2.0, 2.0);
                    if *on {
                        super::sidebar::seg_on(g, sr, R_CTRL - 2.0, &t);
                    } else if hot(*hit) {
                        g.fill_round(sr, R_CTRL - 2.0, hover_bg);
                    }
                    g.text(label, *r, Font::Hint, if *on { t.text } else { t.dim });
                }
                Item::Swatch { r, color, on, hit } => {
                    if *on || hot(*hit) {
                        g.stroke_round(r.inset(-3.0, -3.0), 15.0, if *on { t.text } else { t.thumb }, 2.0);
                    }
                    g.fill_round(*r, 12.0, *color);
                }
                // 단추: 테두리 없이 옅은 바탕 (고대비에서는 테두리)
                Item::Button { r, label, chevron, hit } => {
                    g.fill_round(*r, R_CTRL, if t.high_contrast { t.pane } else { track });
                    if hot(*hit) {
                        g.fill_round(*r, R_CTRL, hover_bg);
                    }
                    if t.high_contrast {
                        g.stroke_round(r.inset(0.5, 0.5), R_CTRL, t.border, 1.0);
                    }
                    if *chevron {
                        g.text(label, R::new(r.l + 12.0, r.t, r.r - 24.0, r.b), Font::Normal, t.text);
                        g.glyph(G_CHEVRON_DOWN, R::new(r.r - 24.0, r.t, r.r - 8.0, r.b), true, t.dim);
                    } else {
                        g.text(label, *r, Font::Hint, t.text);
                    }
                }
                Item::Key { r, label, capturing, empty, hit } => {
                    g.fill_round(*r, R_CTRL, if t.high_contrast { t.field } else { track });
                    if hot(*hit) {
                        g.fill_round(*r, R_CTRL, hover_bg);
                    }
                    if *capturing {
                        g.stroke_round(r.inset(0.75, 0.75), R_CTRL, t.accent, 1.5);
                    } else if t.high_contrast {
                        g.stroke_round(r.inset(0.5, 0.5), R_CTRL, t.border, 1.0);
                    }
                    g.text(label, *r, Font::Hint, if *capturing { t.accent } else if *empty { t.faint } else { t.text });
                }
                // 입력 칸: 들어간 바탕. 입력 상자가 열려 있으면 그 상자와 같은 바탕에 글자는 상자가 그린다
                Item::Text { r, text, editing, hit } => {
                    g.fill_round(*r, R_CTRL, if *editing { t.pane } else { t.field });
                    if hot(*hit) && !*editing {
                        g.fill_round(*r, R_CTRL, hover_bg);
                    }
                    g.stroke_round(r.inset(0.5, 0.5), R_CTRL, t.border, 1.0);
                    if !*editing {
                        g.text(text, R::new(r.l + 12.0, r.t, r.r - 12.0, r.b), Font::Normal, t.text);
                    }
                }
                Item::Nav { .. } | Item::Back(_) => {}
            }
        }
        g.unclip();
        // 좁은 창에서는 분류를 아이콘만 (글자는 마우스를 올리지 않아도 제목에 보인다)
        let compact = self.side_w() < SIDE_W;
        for item in &items {
            match item {
                Item::Back(r) => {
                    if hot(SetHit::Back) {
                        g.fill_round(*r, sakadu::ui::R_SIDE_ROW, hover_bg);
                    }
                    if compact {
                        g.glyph(G_BACK, *r, false, t.text);
                    } else {
                        g.glyph(G_BACK, R::new(r.l + 8.0, r.t, r.l + 28.0, r.b), false, t.text);
                        g.text("설정", R::new(r.l + 36.0, r.t, r.r, r.b), Font::Strong, t.text);
                    }
                }
                // 분류 줄은 사이드바 줄과 같은 모습: 지금 쪽은 떠 있는 흰 줄
                Item::Nav { r, label, glyph, on, hit } => {
                    sakadu::ui::side_row_bg(g, &t, *r, *on, hot(*hit));
                    let fg = if !*on {
                        t.dim
                    } else if t.high_contrast {
                        t.text
                    } else {
                        t.chip_text
                    };
                    if compact {
                        g.glyph(*glyph, *r, false, fg);
                    } else {
                        g.glyph(*glyph, R::new(r.l + 8.0, r.t, r.l + 28.0, r.b), false, fg);
                        g.text(label, R::new(r.l + 36.0, r.t, r.r - 8.0, r.b), Font::Normal, t.text);
                    }
                }
                _ => {}
            }
        }
        // 키보드 초점 테두리
        if let Some(r) = self.settings.as_ref().and_then(|s| s.focus).and_then(|f| self.focus_stops().into_iter().find(|(h, _)| *h == f)).map(|(_, r)| r) {
            let (pad, radius) = if (r.w() - r.h()).abs() < 1.0 && r.h() >= 20.0 {
                (6.0, r.h() / 2.0 + 6.0)
            } else if r.h() <= 24.0 && r.w() > r.h() {
                (3.0, r.h() / 2.0 + 3.0)
            } else {
                (3.0, R_CTRL + 3.0)
            };
            g.stroke_round(r.inset(-pad, -pad), radius, t.focus, 2.0);
        }
    }

    // ---------- 키보드로 옮겨 다니기 ----------

    /// Tab으로 멈추는 자리(그리는 순서). 테마·색·크기처럼 묶인 버튼은 한 자리로 치고,
    /// 초점이 그 묶음 안에 있으면 그 칸, 아니면 지금 고른 칸에 멈춘다
    fn focus_stops(&self) -> Vec<(SetHit, R)> {
        let (items, _) = self.settings_items();
        let focus = self.settings.as_ref().and_then(|s| s.focus);
        let group = |item: &Item| match item {
            Item::Seg { r, on, hit: h @ SetHit::Ctl(c, _), .. } | Item::Swatch { r, on, hit: h @ SetHit::Ctl(c, _), .. } => Some((*c, *h, *r, *on)),
            _ => None,
        };
        let mut stops = Vec::new();
        let mut seen: Vec<Ctl> = Vec::new();
        for item in &items {
            match item {
                Item::Back(r) => stops.push((SetHit::Back, *r)),
                Item::Nav { r, hit, .. } | Item::Toggle { r, hit, .. } | Item::Button { r, hit, .. } | Item::Key { r, hit, .. } | Item::Text { r, hit, .. } => stops.push((*hit, *r)),
                _ => {
                    let Some((ctl, ..)) = group(item) else { continue };
                    if seen.contains(&ctl) {
                        continue;
                    }
                    seen.push(ctl);
                    let members: Vec<(SetHit, R, bool)> = items.iter().filter_map(group).filter(|(c, ..)| *c == ctl).map(|(_, h, r, on)| (h, r, on)).collect();
                    let pick = members
                        .iter()
                        .find(|(h, ..)| Some(*h) == focus)
                        .or_else(|| members.iter().find(|(.., on)| *on))
                        .or(members.first());
                    if let Some((h, r, _)) = pick {
                        stops.push((*h, *r));
                    }
                }
            }
        }
        // 누를 것이 없는 쪽(도움말)은 내용 전체를 한 자리로 둔다. 여기서 ↑↓로 내용을 읽어 내려간다
        let side = self.side_w();
        if !stops.iter().any(|(_, r)| r.r > side) {
            stops.push((SetHit::Panel, R::new(side + 12.0, 16.0, self.w - 12.0, self.h - 16.0)));
        }
        stops
    }

    /// 방향키·Tab 처리. 처리했으면 true
    fn settings_nav_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        let shift = key_down(VK_SHIFT);
        let stops = self.focus_stops();
        let side = self.side_w();
        let Some(s) = &self.settings else { return false };
        let page = s.page;
        let at = s.focus.and_then(|f| stops.iter().position(|(h, _)| *h == f));
        let in_side = |i: usize| stops[i].1.r <= side;
        let first_content = stops.iter().position(|(_, r)| r.r > side);
        let next = match (vk, at) {
            (VK_TAB, None) => if shift { stops.len().checked_sub(1) } else { first_content },
            (VK_TAB, Some(i)) => Some(if shift { (i + stops.len() - 1) % stops.len() } else { (i + 1) % stops.len() }),
            // 분류에서 위아래는 쪽을 바로 바꾼다
            (VK_UP | VK_DOWN, None) => stops.iter().position(|(h, _)| *h == SetHit::Nav(page)),
            (VK_UP | VK_DOWN, Some(i)) if matches!(stops[i].0, SetHit::Nav(_)) => {
                let k = PAGES.iter().position(|(p, ..)| *p == page).unwrap_or(0);
                let k = if vk == VK_UP { k.saturating_sub(1) } else { (k + 1).min(PAGES.len() - 1) };
                self.settings_click(SetHit::Nav(PAGES[k].0), 0.0, 0.0);
                if let Some(s) = &mut self.settings {
                    s.focus = Some(SetHit::Nav(PAGES[k].0));
                }
                self.invalidate();
                return true;
            }
            (VK_UP | VK_DOWN, Some(i)) if stops[i].0 == SetHit::Panel => {
                self.settings_wheel(if vk == VK_UP { -48.0 } else { 48.0 });
                return true;
            }
            (VK_UP, Some(i)) => (i > 0 && !in_side(i - 1)).then(|| i - 1).or(Some(i)),
            (VK_DOWN, Some(i)) => Some((i + 1).min(stops.len() - 1)),
            // 묶음 안에서는 옆 칸으로, 내용에서 ←는 분류로, 분류에서 →는 내용으로
            // 크기의 − + 에서는 ←→가 바로 줄이고 늘린다 (초점은 그 단추에 남는다)
            (VK_LEFT | VK_RIGHT, Some(i)) if matches!(stops[i].0, SetHit::Ctl(Ctl::Zoom, _)) => {
                let r = stops[i].1;
                self.settings_ctl(Ctl::Zoom, usize::from(vk == VK_RIGHT), r.cx(), r.b);
                self.invalidate();
                return true;
            }
            (VK_LEFT | VK_RIGHT, Some(i)) if matches!(stops[i].0, SetHit::Ctl(Ctl::Theme | Ctl::Accent | Ctl::Dates | Ctl::WideCols | Ctl::WsView | Ctl::Rail | Ctl::SideOrder, _)) => {
                let SetHit::Ctl(ctl, k) = stops[i].0 else { return true };
                let n = match ctl {
                    Ctl::Theme => THEMES.len(),
                    Ctl::Accent => ACCENTS.len(),
                    Ctl::Dates => DATE_STYLES.len(),
                    Ctl::WideCols => WIDE_COLS.len(),
                    Ctl::WsView => WS_VIEWS.len(),
                    Ctl::Rail => RAIL_SIDES.len(),
                    _ => SIDE_ORDERS.len(),
                };
                let k = if vk == VK_LEFT { k.checked_sub(1) } else { (k + 1 < n).then_some(k + 1) };
                match k {
                    Some(k) => {
                        if let Some(s) = &mut self.settings {
                            s.focus = Some(SetHit::Ctl(ctl, k));
                        }
                        self.invalidate();
                        return true;
                    }
                    None if vk == VK_LEFT => stops.iter().position(|(h, _)| *h == SetHit::Nav(page)),
                    None => Some(i),
                }
            }
            (VK_LEFT, _) => stops.iter().position(|(h, _)| *h == SetHit::Nav(page)),
            (VK_RIGHT, Some(i)) if in_side(i) => first_content,
            (VK_RIGHT, _) => at,
            _ => return false,
        };
        if let Some((hit, r)) = next.and_then(|i| stops.get(i).copied()) {
            if let Some(s) = &mut self.settings {
                s.focus = Some(hit);
            }
            if r.r > side {
                self.settings_scroll_into_view(r);
            }
        }
        self.update_tip();
        self.invalidate();
        true
    }

    fn settings_scroll_into_view(&mut self, r: R) {
        let (_, total) = self.settings_items();
        let max = (total - self.h).max(0.0);
        let h = self.h;
        if let Some(s) = &mut self.settings {
            if r.t < 16.0 {
                s.scroll = (s.scroll - (16.0 - r.t)).clamp(0.0, max);
            } else if r.b > h - 16.0 {
                s.scroll = (s.scroll + (r.b - (h - 16.0))).clamp(0.0, max);
            }
        }
    }

    /// Enter·Space: 초점이 있는 조작을 누른다
    fn settings_press_focus(&mut self) -> bool {
        let Some(f) = self.settings.as_ref().and_then(|s| s.focus) else { return false };
        let Some((_, r)) = self.focus_stops().into_iter().find(|(h, _)| *h == f) else { return false };
        let (x, y) = (r.cx(), r.b);
        match f {
            SetHit::Ctl(ctl, i) => {
                if let Some(s) = &mut self.settings {
                    s.capture = None;
                }
                self.settings_ctl(ctl, i, x, y);
            }
            other => self.settings_click(other, x, y),
        }
        // 누른 뒤에도 초점은 그 자리에 (쪽을 바꿨으면 그 쪽 분류에)
        if let Some(s) = &mut self.settings {
            s.focus = Some(match f {
                SetHit::Nav(_) => SetHit::Nav(s.page),
                other => other,
            });
        }
        self.invalidate();
        true
    }
}

/// 칸 나누기 단축키들. 처음 그대로면 "Ctrl+1~5"로 줄인다
fn layout_keys(keys: &Keymap) -> String {
    let all: Vec<String> =
        [Action::Layout1, Action::Layout2, Action::Layout3, Action::Layout4, Action::Layout5].iter().map(|a| keys.get(*a).map(Combo::label).unwrap_or_else(|| "없음".into())).collect();
    if all.iter().enumerate().all(|(i, l)| *l == format!("Ctrl+{}", i + 1)) { "Ctrl+1~5".to_string() } else { all.join(" · ") }
}

fn button_w(g: &Gfx, label: &str) -> f32 {
    g.measure(label, Font::Normal) + 32.0
}

/// 줄 오른쪽 조작이 차지하는 (폭, 높이). settings_items가 이 폭으로 조작을 놓는다 (줄을 내릴지 정할 때와 같은 값)
fn widget_size(g: &Gfx, w: &Widget) -> (f32, f32) {
    match w {
        Widget::None => (0.0, 0.0),
        Widget::Toggle(..) => (TOGGLE_W, TOGGLE_H),
        Widget::Seg(labels, ..) => (labels.iter().map(|t| g.measure(t, Font::Normal) + 24.0).sum(), CTL_H),
        Widget::Swatches(colors, _) => {
            let n = colors.len() as f32;
            (n * 24.0 + (n - 1.0).max(0.0) * 12.0, 24.0)
        }
        Widget::Drop(label, _) => ((g.measure(label, Font::Normal) + 44.0).clamp(108.0, 260.0), CTL_H),
        Widget::Button(label, ..) => (button_w(g, label), CTL_H),
        Widget::Buttons(list) => (list.iter().map(|(label, _)| button_w(g, label) + BTN_GAP).sum::<f32>() - BTN_GAP, CTL_H),
        Widget::Key(label, capturing, _) => {
            let shown = if *capturing { "키를 누르세요…" } else { label.as_str() };
            ((g.measure(shown, Font::Normal) + 28.0).max(96.0), CTL_H)
        }
        Widget::Text(..) => (TEXT_W, CTL_H),
        Widget::Stepper(..) => (2.0 * STEP_BTN_W + STEP_VALUE_W, CTL_H),
    }
}

// ---------- 메뉴·확인 창·다른 프로그램 (App 빌림 밖) ----------

pub(super) fn run_deferred(hwnd: HWND, ctl: Ctl, index: usize, pt: POINT) {
    match ctl {
        Ctl::NewTab => new_tab_menu(hwnd, pt),
        Ctl::Font => font_menu(hwnd, pt),
        Ctl::DefSort => def_sort_menu(hwnd, pt),
        Ctl::DefGroup => def_group_menu(hwnd, pt),
        Ctl::DefView => def_view_menu(hwnd, pt),
        Ctl::DefApply => apply_default_view(hwnd),
        Ctl::DefaultFm => toggle_default_fm(hwnd),
        Ctl::Service => {
            // 서비스 설치·제거는 관리자 권한이 필요하므로 UAC를 거쳐 따로 실행한다
            let installed = crate::service::is_installed();
            crate::service::run_elevated(hwnd, installed);
        }
        Ctl::FolderRemove => {
            let Some((folders, path)) = with_app(|a| a.folders.list().get(index).map(|(p, _)| (a.folders.clone(), p.clone()))).flatten() else { return };
            remove_search_folder(hwnd, &folders, &path);
        }
        Ctl::SpaceMember(k, m) => space_member_menu(hwnd, pt, k as usize, m as usize),
        Ctl::MenuLine(k) => menu_line_menu(hwnd, pt, k as usize),
        Ctl::SpaceAdd(k) => add_space_member(hwnd, k as usize),
        Ctl::SpaceEnd(k) => end_space(hwnd, k as usize),
        Ctl::SpacePick(k) => repick_space_folder(hwnd, k as usize),
        Ctl::SpacesUndo => undo_spaces(hwnd),
        Ctl::MarkAdd => link_make::add_folder(hwnd),
        Ctl::MarksMake => link_make::make(hwnd),
        Ctl::GitHub => open_url(hwnd, "https://github.com/noddish/sakadu"),
        Ctl::Releases => open_url(hwnd, "https://github.com/noddish/sakadu/releases/latest"),
        Ctl::DataFolder => {
            if let Some(dir) = std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("Sakadu")) {
                let _ = std::fs::create_dir_all(&dir);
                open_url(hwnd, &dir.to_string_lossy());
            }
        }
        _ => {}
    }
    with_app(|a| a.refresh_settings());
}

fn open_url(hwnd: HWND, target: &str) {
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(Some(hwnd), w!("open"), &HSTRING::from(target), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// 확장자별 우클릭 메뉴 줄 k의 관리 메뉴 (#179): 위로 옮기기 · 아래로 옮기기 | 빼기. 끝에서는 그쪽으로 옮기는 줄이 없다
fn menu_line_menu(hwnd: HWND, pt: POINT, k: usize) {
    #[derive(Clone, Copy)]
    enum Act {
        Up,
        Down,
        Remove,
    }
    let Some(count) = with_app(|a| a.menus.len()) else { return };
    if k >= count {
        return;
    }
    let mut acts = Vec::new();
    if k > 0 {
        acts.push(("위로 옮기기".to_string(), Some(Act::Up)));
    }
    if k + 1 < count {
        acts.push(("아래로 옮기기".to_string(), Some(Act::Down)));
    }
    if !acts.is_empty() {
        acts.push((String::new(), None));
    }
    acts.push(("메뉴에서 빼기".to_string(), Some(Act::Remove)));
    let items: Vec<(String, bool)> = acts.iter().map(|(l, _)| (l.clone(), false)).collect();
    let Some(act) = pick_menu(hwnd, pt, &items).checked_sub(1).and_then(|i| acts[i].1) else { return };
    with_app(|a| {
        let note = match act {
            Act::Up | Act::Down => {
                a.menus.move_by(k, matches!(act, Act::Up));
                None
            }
            Act::Remove => a.menus.remove(k).map(|m| format!("‘.{}’ 파일의 첫 메뉴에서 ‘{}’를 뺐어요", m.ext, m.label())),
        };
        let note = match a.menus.save() {
            Err(e) => Some(format!("우클릭 메뉴를 저장하지 못했어요: {}", sakadu::errtext::io(&e))),
            Ok(()) => note,
        };
        a.refresh_settings();
        if let Some(n) = note {
            a.settings_note(n);
        }
    });
}

/// 기본 보기 메뉴 (#177): 정렬 기준들, 구분선, 오름차순·내림차순 (칸의 빈 곳 메뉴 '정렬 기준'과 같은 짜임).
/// 기준을 고르면 그 기준의 처음 방향으로 (지금 기준을 다시 고르면 그대로), 방향을 고르면 방향만
fn def_sort_menu(hwnd: HWND, pt: POINT) {
    let Some(sort) = with_app(|a| a.look.def_sort) else { return };
    let mut items: Vec<(String, bool)> = OrderKey::ALL.iter().map(|k| (k.label().to_string(), *k == sort.key)).collect();
    items.push((String::new(), false));
    items.push(("오름차순".to_string(), !sort.desc));
    items.push(("내림차순".to_string(), sort.desc));
    let Some(picked) = def_sort_pick(sort, pick_menu(hwnd, pt, &items)) else { return };
    set_def_view(picked, None);
}

/// 기본 정렬 메뉴에서 고른 줄 번호(1부터, 0은 고르지 않음)대로 바꾼 정렬. 줄: 기준들, 구분선, 오름차순, 내림차순
fn def_sort_pick(sort: Arrange, n: usize) -> Option<Arrange> {
    let keys = OrderKey::ALL.len();
    match n {
        0 => None,
        n if n <= keys => {
            let key = OrderKey::ALL[n - 1];
            Some(if key == sort.key { sort } else { Arrange { key, desc: key.starts_desc(), ..sort } })
        }
        n if n == keys + 2 => Some(Arrange { desc: false, ..sort }),
        n if n == keys + 3 => Some(Arrange { desc: true, ..sort }),
        _ => None,
    }
}

/// 기본 분류 메뉴의 줄: 없음, 구분선, 나머지 기준들
fn def_group_lines() -> Vec<Option<GroupKey>> {
    let mut lines = vec![Some(GroupKey::None), None];
    lines.extend(GroupKey::ALL.into_iter().filter(|k| *k != GroupKey::None).map(Some));
    lines
}

/// 기본 분류 메뉴에서 고른 줄 번호(1부터)의 분류. 구분선과 0은 None
fn def_group_pick(n: usize) -> Option<GroupKey> {
    def_group_lines().get(n.checked_sub(1)?).copied().flatten()
}

/// 기본 분류 메뉴: 없음, 구분선, 기준들
fn def_group_menu(hwnd: HWND, pt: POINT) {
    let Some(sort) = with_app(|a| a.look.def_sort) else { return };
    let items: Vec<(String, bool)> = def_group_lines().into_iter().map(|k| k.map_or((String::new(), false), |k| (k.label().to_string(), k == sort.group))).collect();
    let Some(group) = def_group_pick(pick_menu(hwnd, pt, &items)) else { return };
    set_def_view(Arrange { group, ..sort }, None);
}

/// 기본 보기 형태 메뉴: 보기 방식 메뉴와 같은 일곱 가지 (트리 보기 포함)
fn def_view_menu(hwnd: HWND, pt: POINT) {
    let Some(view) = with_app(|a| a.look.def_view) else { return };
    let items: Vec<(String, bool)> = ViewMode::ALL.iter().map(|v| (v.label().to_string(), *v == view)).collect();
    let Some(v) = pick_menu(hwnd, pt, &items).checked_sub(1).and_then(|i| ViewMode::ALL.get(i)) else { return };
    set_def_view(with_app(|a| a.look.def_sort).unwrap_or_default(), Some(*v));
}

/// '모든 칸에 적용': 먼저 묻고, 모든 Workspace의 칸에 기본 보기를 건다
fn apply_default_view(hwnd: HWND) {
    let Some((sort, view)) = with_app(|a| (a.look.def_sort, a.look.def_view)) else { return };
    let text = format!(
        "모든 작업 공간의 칸을 기본 보기로 바꿀까요?\n\n정렬: {} · 분류: {} · 보기: {}\n\n칸마다 바꿔 둔 정렬·분류·보기 형태는 되돌릴 수 없어요.\n탭과 열 너비는 그대로예요.",
        def_sort_label(sort),
        sort.group.label(),
        view.label()
    );
    if !ask_yes(hwnd, &text) {
        return;
    }
    with_app(|a| {
        let changed = a.apply_default_view_everywhere();
        a.settings_note(if changed { "모든 작업 공간의 칸에 기본 보기를 걸었어요" } else { "이미 모든 칸이 기본 보기예요" });
    });
}

/// 기본 보기를 바꾸고 저장한다 (칸들은 그대로: 칸에 거는 것은 '모든 칸에 적용')
fn set_def_view(sort: Arrange, view: Option<ViewMode>) {
    with_app(|a| {
        a.look.def_sort = sort;
        if let Some(v) = view {
            a.look.def_view = v;
        }
        a.save_session();
        a.invalidate();
    });
}

/// 항목들을 체크 표시와 함께 사카두 메뉴로 띄우고 고른 번호(1부터, 없으면 0). 빈 글은 구분선
pub(super) fn pick_menu(hwnd: HWND, pt: POINT, items: &[(String, bool)]) -> usize {
    use crate::popup::Entry;
    let entries: Vec<Entry> = items.iter().enumerate().map(|(i, (label, checked))| if label.is_empty() { Entry::Sep } else { Entry::check(i as u32 + 1, label, *checked) }).collect();
    crate::popup::show(hwnd, pt, &entries, false) as usize
}

fn new_tab_menu(hwnd: HWND, pt: POINT) {
    let Some((home, dir)) = with_app(|a| (a.new_tab_home.clone(), a.panes[a.active].tab().loc.dir().map(str::to_string))) else { return };
    let custom = Some(home.as_str()).filter(|h| ![session::NEW_TAB_START, "::computer", session::NEW_TAB_SAME, ""].contains(h)).map(str::to_string);
    let mut items = vec![
        ("시작 화면".to_string(), home == session::NEW_TAB_START),
        ("내 PC".to_string(), home == "::computer" || home.is_empty()),
        ("지금 탭과 같은 폴더".to_string(), home == session::NEW_TAB_SAME),
    ];
    if let Some(c) = &custom {
        items.push((c.clone(), true));
    }
    if let Some(d) = &dir {
        items.push((String::new(), false));
        items.push((format!("지금 폴더로 정하기 ({d})"), false));
    }
    let cmd = pick_menu(hwnd, pt, &items);
    // 정해 둔 폴더 줄은 이미 고른 것이라 바꿀 것이 없다
    let home = match cmd {
        1 => session::NEW_TAB_START.to_string(),
        2 => "::computer".to_string(),
        3 => session::NEW_TAB_SAME.to_string(),
        n if n == items.len() && dir.is_some() => dir.unwrap_or_default(),
        _ => return,
    };
    with_app(|a| {
        a.new_tab_home = home;
        a.save_session();
        a.invalidate();
    });
}

/// 자주 쓰는 한글 글꼴 중 설치된 것 + 설치된 글꼴 전체 하위 메뉴
fn font_menu(hwnd: HWND, pt: POINT) {
    // 맑은 고딕은 기본 줄이 맡는다
    const COMMON: [&str; 8] = ["Pretendard", "Pretendard Variable", "SUIT", "Noto Sans KR", "나눔고딕", "나눔스퀘어", "Spoqa Han Sans Neo", "IBM Plex Sans KR"];
    let Some((current, all)) = with_app(|a| (a.look.font.clone(), a.gfx.installed_fonts())) else { return };
    let common: Vec<&str> = COMMON.iter().copied().filter(|f| all.iter().any(|a| a == f)).collect();
    use crate::popup::Entry;
    let mut entries = vec![Entry::check(1, "기본 (맑은 고딕)", current.is_empty())];
    entries.extend(common.iter().enumerate().map(|(i, f)| Entry::check(100 + i as u32, f, current == *f)));
    // 설치된 글꼴 전체는 하위 메뉴 (길면 화면 높이에 맞춰 스크롤한다)
    entries.push(Entry::Sep);
    entries.push(Entry::sub("설치된 글꼴 전체", all.iter().enumerate().map(|(i, f)| Entry::check(1000 + i as u32, f, current == *f)).collect()));
    let cmd = crate::popup::show(hwnd, pt, &entries, false) as usize;
    let font = match cmd {
        1 => String::new(),
        100..=999 => match common.get(cmd - 100) {
            Some(f) => f.to_string(),
            None => return,
        },
        1000.. => match all.get(cmd - 1000) {
            Some(f) => f.clone(),
            None => return,
        },
        _ => return,
    };
    with_app(|a| {
        a.look.font = font;
        a.apply_look(LookPart::Font);
    });
}

fn toggle_default_fm(hwnd: HWND) {
    use crate::defaultfm;
    if defaultfm::is_registered(defaultfm::CLASSES) {
        defaultfm::unregister(defaultfm::CLASSES);
        with_app(|a| a.settings_note("기본 파일 관리자 설정을 해제했어요. 폴더는 다시 탐색기로 열려요"));
        return;
    }
    let text = "폴더·드라이브를 열 때와 Win+E를 Sakadu로 엽니다.\n\
                바탕 화면·작업 표시줄은 그대로 탐색기가 맡고, 제어판·휴지통 같은 특수 폴더도 탐색기로 열립니다.\n\
                현재 사용자에게만 적용되며, 설정에서 언제든 되돌릴 수 있습니다.\n\
                Win+E는 탐색기가 이전 설정을 기억하고 있어서, 다시 로그인하거나 PC를 다시 시작한 뒤부터 바뀔 수 있습니다.\n\n계속할까요?";
    if !ask_yes(hwnd, text) {
        return;
    }
    let r = defaultfm::copy_self().and_then(|exe| defaultfm::register(defaultfm::CLASSES, &exe));
    crate::diag::log(|| format!("default file manager: register -> {r:?}, folder opens with {:?}", defaultfm::effective_command("Directory")));
    let msg = match r {
        Ok(()) => "이제 폴더가 Sakadu로 열려요. Win+E는 다시 로그인한 뒤부터 바뀔 수 있어요".to_string(),
        Err(e) => format!("기본 파일 관리자로 등록하지 못했어요: {e}"),
    };
    with_app(|a| a.settings_note(msg));
}

// ---------- 공유 공간 (#145) ----------

impl App {
    /// 설정의 '공유 공간' 쪽: 공간마다 카드 하나 (공유 폴더, 이름, 구성 폴더들, 더하기, 끝내기), 맨 아래 기록 되돌리기
    fn space_cards(&self, s: &Settings) -> Vec<Card> {
        let mut cards: Vec<Card> = Vec::new();
        // Link 함께 보기 (#168): 보기 방식 메뉴의 체크 줄과 같은 값. 그 줄처럼 Link가 하나라도 있을 때만
        if !self.spaces.is_empty() {
            cards.push(Card {
                header: String::new(),
                rows: vec![row(
                    "묶인 폴더 함께 보기",
                    "목록 아래에 함께 보는 파일과 묶인 폴더의 파일을 함께 보여요 · 끄면 모든 칸에서 숨겨요 (묶음은 그대로) · 보기 방식 메뉴에서도 바꿔요",
                    Widget::Toggle(self.look.link_zones, Ctl::LinkZones),
                )],
            });
        }
        cards.push(self.make_card());
        for (k, sp) in self.spaces.list().iter().enumerate().take(u8::MAX as usize) {
            let id = k as u8;
            let gone = s.space_gone.get(k).copied().unwrap_or(false);
            let mut rows = vec![if gone {
                row_status(util::file_name(&sp.folder), "찾을 수 없어요", format!("{} · 옮겨졌거나 지워졌어요 · 옮긴 곳을 고르면 다시 이어져요", sp.folder), Widget::Button("다시 고르기…".into(), Ctl::SpacePick(id), 0))
            } else {
                row_status(util::file_name(&sp.folder), "모음 폴더", format!("{} · 파일은 모두 여기 한 곳에 있어요", sp.folder), Widget::Button("열기".into(), Ctl::SpaceOpen(id), 0))
            }];
            // 함께 볼 폴더(#168)가 모두 빠져 구역에서 볼 수 없게 된 파일: 어디 있는지 알려 준다
            if let Some(n) = s.space_unseen.get(k).copied().filter(|n| *n > 0) {
                rows.push(row_status(
                    format!("어디에도 안 보이는 항목 {n}개"),
                    "확인해 주세요",
                    "함께 보던 폴더가 모두 이 묶음에서 빠졌어요 · 그 폴더를 다시 더하면 돌아와요 · 열어서 우클릭 → ‘함께 볼 폴더’로 바꿀 수도 있어요",
                    Widget::Button("열기".into(), Ctl::SpaceUnseen(id), 0),
                ));
            }
            rows.push(row("이름", "구역 머리글에 보이는 이름 · 폴더 이름은 그대로예요", Widget::Button("이름 바꾸기".into(), Ctl::SpaceRename(id), 0)));
            for (m, member) in sp.members.iter().enumerate() {
                let shown = if self.look.link_zones { "이 폴더의 목록 아래에 함께 보는 파일이 보여요" } else { "묶인 폴더 함께 보기를 꺼 두어 목록 아래에 보이지 않아요" };
                rows.push(row_status(util::file_name(member), "묶인 폴더", format!("{member} · {shown}"), Widget::Drop("관리".into(), Ctl::SpaceMember(id, m.min(u8::MAX as usize) as u8))));
            }
            rows.push(row("폴더 더하기", "다른 폴더도 이 묶음에 넣어요", Widget::Button("더하기…".into(), Ctl::SpaceAdd(id), 0)));
            rows.push(row("묶음 풀기", "함께 보기만 그만둬요 · 모음 폴더와 그 안의 파일은 그대로 남아요", Widget::Button("풀기…".into(), Ctl::SpaceEnd(id), 0)));
            cards.push(Card { header: format!("폴더 묶음 · {}", sp.name), rows });
        }
        if s.space_prev {
            cards.push(Card {
                header: "기록".into(),
                rows: vec![row("전 기록으로 되돌리기", "마지막으로 바꾸기 바로 전의 묶음으로 · 파일은 건드리지 않아요", Widget::Button("되돌리기…".into(), Ctl::SpacesUndo, 0))],
            });
        }
        cards
    }

    /// 새 Link 만들기 판 (#168): 이름, 묶을 폴더들(표시해 둔 폴더. 앱이 켜 있는 동안만), 더하기, 만들기
    fn make_card(&self) -> Card {
        let marks = self.space_marks.list();
        let mut rows = vec![row("이름", "구역 머리글과 사이드바, 탭에 보이는 이름", Widget::Text(self.link_name.clone(), Ctl::LinkName))];
        rows.extend(marks.iter().enumerate().take(u8::MAX as usize).map(|(i, m)| row_status(util::file_name(m), "묶을 폴더", m.clone(), Widget::Button("빼기".into(), Ctl::MarkRemove(i as u8), 0))));
        rows.push(row("폴더 더하기", "목록에서 폴더를 우클릭 → ‘폴더 묶기’ → ‘묶을 폴더로 표시’로도 여기에 들어와요", Widget::Button("더하기…".into(), Ctl::MarkAdd, 0)));
        if marks.len() >= 2 {
            rows.push(row("폴더 묶기", format!("숨긴 폴더 {}에 01, 02처럼 번호를 이어서 모음 폴더를 만들어요 · 만들 수 없으면 둘 곳을 골라요", zones::link_home()), Widget::Button("만들기".into(), Ctl::MarksMake, 0)));
        } else {
            rows.push(row_body("폴더 묶기", if marks.is_empty() { "함께 볼 폴더를 둘 이상 더해 주세요" } else { "폴더를 하나 더 더해 주세요" }, Widget::None));
        }
        if !marks.is_empty() {
            rows.push(row("모두 빼기", "이 목록에서만 없어져요 · 폴더는 그대로예요 · 목록은 사카두를 끄면 비워져요", Widget::Button("모두 빼기".into(), Ctl::MarksClear, 0)));
        }
        Card { header: "새 폴더 묶음 만들기".into(), rows }
    }

    /// 공유 공간 기록이 바뀌었다: 저장한다. 저장하지 못하면 before로 되돌리고 알린다.
    /// 공유 구역이 보이거나 생길 수 있는 칸을 다시 읽는다
    pub(super) fn spaces_changed(&mut self, before: sakadu::spaces::Spaces, done: impl Into<String>) {
        if let Err(e) = self.spaces.save() {
            self.spaces = before;
            self.settings_note(format!("묶음 기록을 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
            return;
        }
        for p in 0..self.layout.count() {
            let tab = self.panes[p].tab();
            let touched = !tab.zones.is_empty() || tab.loc.dir().is_some_and(|d| !self.spaces.of_member(d).is_empty() || self.spaces.of_folder(d).is_some());
            if touched && matches!(tab.state, LoadState::Ready) {
                self.load(p, true);
            }
        }
        // 번호뿐인 Link 폴더를 보고 있으면 창 제목도 새 이름으로
        self.update_title();
        // 사이드바의 Link 줄(#168)이 늘거나 줄었을 수 있다
        self.side_rows_moved();
        self.refresh_settings();
        self.settings_note(done);
    }

    /// 설정에서 이름 바꾸기: 설정을 닫고, 그 공간의 구역이 보이는 칸에서 이름 상자를 연다.
    /// 보이는 칸이 없으면 지금 칸의 새 탭에 첫 구성 폴더를 열고, 구역이 다 읽히면 연다.
    /// Link 함께 보기를 꺼 두었으면(#168) 구성 폴더에 구역이 생기지 않으니 Link 폴더가 든 폴더를 열어 그 폴더 줄에서 연다
    fn rename_space_from_settings(&mut self, k: usize) {
        let Some(sp) = self.spaces.get(k).cloned() else { return };
        self.close_settings();
        let shown = (0..self.layout.count()).find(|&p| {
            let tab = self.panes[p].tab();
            tab.zones.iter().any(|z| z.state == ZoneState::Ready && sakadu::spaces::same_dir(&z.folder, &sp.folder))
                || (matches!(tab.state, LoadState::Ready) && tab.view_index_of(&sp.folder).is_some())
        });
        if let Some(p) = shown {
            return self.begin_space_name(p, k);
        }
        let open = if self.look.link_zones { sp.members.first().cloned() } else { util::parent(&sp.folder) };
        let Some(open) = open else { return };
        self.space_naming = Some(sp.folder);
        let p = self.active;
        self.open_loc(p, Location::Dir(open), true, true);
    }
}

/// 공간 k의 m번째 구성 폴더: 열기 / 빼기
fn space_member_menu(hwnd: HWND, pt: POINT, k: usize, m: usize) {
    let Some(member) = with_app(|a| a.spaces.get(k).and_then(|s| s.members.get(m).cloned())).flatten() else { return };
    match pick_menu(hwnd, pt, &[("새 탭에서 열기".into(), false), ("이 묶음에서 빼기".into(), false)]) {
        1 => with_app(|a| {
            a.close_settings();
            let p = a.active;
            a.open_loc(p, Location::Dir(member), true, true);
        }),
        2 => with_app(|a| {
            if a.spaces.get(k).is_some_and(|s| s.members.len() <= 1) {
                return a.settings_note("마지막 폴더는 뺄 수 없어요 · 모두 풀려면 ‘묶음 풀기’");
            }
            let before = a.spaces.clone();
            if a.spaces.remove_member(k, &member) {
                a.spaces_changed(before, format!("뺐어요: {member} · 모음 폴더의 파일은 그대로예요"));
            }
        }),
        _ => None,
    };
}

/// 공간 k에 폴더를 더한다 (폴더 고르기 창)
fn add_space_member(hwnd: HWND, k: usize) {
    let Some(start) = with_app(|a| a.spaces.get(k).map(|s| s.members.first().and_then(|m| util::parent(m)))).flatten() else { return };
    let Some(dir) = crate::shell::pick_folder(hwnd, "묶을 폴더 고르기", start.as_deref()) else { return };
    with_app(|a| {
        let before = a.spaces.clone();
        match a.spaces.add_member(k, &dir) {
            Ok(true) => {
                let note = a.spaces.get(k).map(|s| sakadu::ui::link_menu::joined_note(s)).unwrap_or_default();
                a.spaces_changed(before, format!("묶었어요: {dir}{note}"));
            }
            Ok(false) => {}
            Err(problem) => a.settings_note(problem.text()),
        }
    });
}

/// 공유 끝내기: 먼저 묻는다. 기록만 지우고 공유 폴더와 파일은 그대로 둔다
fn end_space(hwnd: HWND, k: usize) {
    let Some(sp) = with_app(|a| a.spaces.get(k).cloned()).flatten() else { return };
    let text = format!(
        "‘{}’ 묶음을 풀까요?\n\n묶인 폴더들에서 묶음 구역만 없어져요.\n모음 폴더와 그 안의 파일은 그대로 남아요:\n{}",
        sp.name, sp.folder
    );
    if !ask_yes(hwnd, &text) {
        return;
    }
    with_app(|a| {
        let before = a.spaces.clone();
        if a.spaces.get(k).is_some_and(|s| s.folder == sp.folder) && a.spaces.remove(k).is_some() {
            a.spaces_changed(before, format!("‘{}’ 묶음을 풀었어요 · 파일은 {}에 그대로 있어요", sp.name, sp.folder));
        }
    });
}

/// 사라진 공유 폴더를 다시 고른다 (옮긴 곳). 그 폴더의 파일 번호를 새로 적는다
fn repick_space_folder(hwnd: HWND, k: usize) {
    let Some(sp) = with_app(|a| a.spaces.get(k).cloned()).flatten() else { return };
    let start = util::parent(&sp.folder);
    let Some(dir) = crate::shell::pick_folder(hwnd, "옮긴 모음 폴더 고르기", start.as_deref()) else { return };
    let id = crate::undo::attrs_and_id(&dir).map(|(_, id)| id);
    with_app(|a| {
        let before = a.spaces.clone();
        if a.spaces.relocate(k, &dir) {
            a.spaces.set_folder_id(k, id);
            a.renumber_scopes(k);
            a.spaces_changed(before, format!("다시 이었어요: {dir}"));
        } else {
            a.settings_note("그 폴더는 쓸 수 없어요 · 묶인 폴더나 다른 묶음과 겹쳐요");
        }
    });
}

/// 공유 공간 기록을 바로 앞에 저장했던 것으로 되돌린다 (먼저 묻는다). 지금 기록은 다시 앞 기록이 되어, 한 번 더 누르면 돌아온다
fn undo_spaces(hwnd: HWND) {
    let Some(prev) = sakadu::spaces::Spaces::load_prev() else { return };
    if !ask_yes(hwnd, "묶음을 바로 전 기록으로 되돌릴까요?\n\n파일과 폴더는 건드리지 않아요. 한 번 더 되돌리면 지금으로 돌아와요.") {
        return;
    }
    with_app(|a| {
        let before = std::mem::replace(&mut a.spaces, prev);
        a.spaces_changed(before, "전 기록으로 되돌렸어요");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 기본 정렬 메뉴 (#177): 줄 번호가 기준·구분선·방향에 맞고, 다른 기준은 그 기준의 처음 방향으로
    #[test]
    fn default_sort_menu_lines_map_to_arrange() {
        let now = Arrange { key: OrderKey::Name, desc: false, group: GroupKey::Type };
        let keys = OrderKey::ALL.len();
        assert_eq!(def_sort_pick(now, 0), None);
        for (i, k) in OrderKey::ALL.iter().enumerate() {
            let got = def_sort_pick(now, i + 1).unwrap();
            assert_eq!((got.key, got.group), (*k, GroupKey::Type));
            assert_eq!(got.desc, if *k == now.key { now.desc } else { k.starts_desc() });
        }
        assert_eq!(def_sort_pick(now, keys + 1), None, "the separator picks nothing");
        assert_eq!(def_sort_pick(now, keys + 2), Some(Arrange { desc: false, ..now }));
        assert_eq!(def_sort_pick(now, keys + 3), Some(Arrange { desc: true, ..now }));
        assert_eq!(def_sort_pick(now, keys + 4), None);
    }

    /// 기본 분류 메뉴: 없음, 구분선, 나머지 기준들이 하나씩
    #[test]
    fn default_group_menu_lines_map_to_group() {
        assert_eq!(def_group_pick(0), None);
        assert_eq!(def_group_pick(1), Some(GroupKey::None));
        assert_eq!(def_group_pick(2), None, "the separator picks nothing");
        let picked: Vec<GroupKey> = (3..3 + GroupKey::ALL.len() - 1).filter_map(def_group_pick).collect();
        let others: Vec<GroupKey> = GroupKey::ALL.into_iter().filter(|k| *k != GroupKey::None).collect();
        assert_eq!(picked, others);
        assert_eq!(def_group_pick(2 + GroupKey::ALL.len()), None);
    }
}
