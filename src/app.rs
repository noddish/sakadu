//! 메인 창: 레이아웃, 패널·탭 동작, 입력 처리, 그리기.
//!
//! 재진입 규칙: App은 RefCell 안에 있으므로, 모달 루프를 돌리는 호출(우클릭 메뉴, 드래그, ShellExecute)은
//! 처리 중에 직접 하지 않고 `pending`에 넣어 빌림이 풀린 뒤 `execute`에서 실행한다.

use crate::gfx::{Font, Gfx, R};
use sakadu::ui::tips::Tip;
pub(crate) use sakadu::ui::glyph::*;
pub(crate) use sakadu::group::GroupKey;
pub(crate) use sakadu::ui::sections::{Sectioned, Stuck};
pub(crate) use sakadu::ui::*;
pub(crate) use sakadu::ui::toolbar::{ToolbarGeom, ToolbarHover, ToolbarScene, ToolbarSpec, can_go_up, paint_toolbar, search_field_parts, toolbar_geom, toolbar_need};
use crate::listing::{Entry, Kind, drive_type_label, format_size, format_time, list_dir};
use crate::pane::*;
use crate::shell::{self, FileOp, key_down, list_computer};
use crate::theme::{Color, R_CTRL, R_ROW, Theme, alpha, colorref};
use crate::{WM_APP_ICONS, WM_APP_LISTED, WM_APP_NOTIFY, WM_APP_SEARCH, session, util, with_app};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Ole::{IDropTarget, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Controls::{EM_CHARFROMPOS, EM_GETSEL, EM_REPLACESEL, EM_SETCUEBANNER, EM_SETMARGINS, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{
    DefSubclassProc, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Profile, IsUserAnAdmin, SHACF_AUTOAPPEND_FORCE_OFF,
    SHACF_AUTOSUGGEST_FORCE_ON, SHACF_FILESYS_DIRS, SHAutoComplete, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

pub(crate) mod a11y;
mod fav_ui;
mod palette;
mod gif;
mod media;
mod preview;
mod preview_card;
mod quick_look;
mod settings_ui;
mod view_menu;
mod caption;
mod sidebar;
mod side_flow;
mod side_tree;
mod link_make;
mod link_side;
mod strip_drag;
mod start;
mod tips;
mod workspace_ui;
mod ws_rail;
mod ws_drop;
mod ws_carousel;
mod commands;
mod layout;
mod link_board;
mod load;
mod nav;
mod tabs;
mod scroll;
mod edits;
mod window;
mod file_ops;
mod dragdrop;
mod messages;
mod paint;
mod modal;
mod zones;
mod scopes;
mod update_ui;
use palette::{G_SEARCH, PalGate, PalStatus, TIMER_SEARCH, TIMER_SEARCH_READY};
use sidebar::{BAR_W, Panel, Side, TIMER_BAR_HOVER, TIMER_SIDE_ANIM, TIMER_SIDE_CLOSE};
use preview::{Preview, TIMER_PREVIEW, thumb_key};
pub use palette::SearchDone;
pub use preview::{PreviewMsg, unload_handler};
pub use modal::{edit_ctl_color, execute};
pub(crate) use link_side::drop_ready;
use modal::*;


pub const ID_FILTER: i32 = 100;
pub const ID_RENAME: i32 = 101;
pub const ID_ADDR: i32 = 102;
pub const ID_SEARCH: i32 = 103;
/// 명령 메뉴(Ctrl+K)의 입력 상자
pub const ID_CMD: i32 = 104;
/// 전역 단축키 (Ctrl+Alt+Space): 어디서든 검색 패널
pub const HOTKEY_SEARCH: i32 = 1;
/// 다른 Sakadu 프로세스가 WM_COPYDATA로 넘기는 "이 경로를 열어 달라" 요청
pub const COPYDATA_OPEN: usize = 0x5150_0001;
/// 다른 버전의 Sakadu가 이어받으려고 보내는 "끝내 달라" 요청. 0.5.1까지는 모르는 요청이라 0을 돌려준다
pub const COPYDATA_QUIT: usize = 0x5150_0002;
/// COPYDATA_QUIT 응답: 끝내는 중 / 작업 중이라 거절
pub const QUIT_OK: isize = 1;
pub const QUIT_BUSY: isize = 2;
const ID_OPEN_TAB: u32 = shell::MENU_CUSTOM;
const ID_ADD_FAV: u32 = shell::MENU_CUSTOM + 1;
/// 항목 메뉴의 '맨 위에 고정' / '맨 위 고정 풀기'
const ID_TOP_ON: u32 = shell::MENU_CUSTOM + 2;
const ID_TOP_OFF: u32 = shell::MENU_CUSTOM + 3;
/// 공유 공간 만들기 (#145)
const ID_NEW_SPACE: u32 = shell::MENU_CUSTOM + 4;
/// '공유 공간' 하위 메뉴와 그 줄: 묶을 폴더로 표시·표시 풀기, 표시한 폴더와 묶어 만들기, 있는 공간에 더하기(ID_SPACE_ADD + 공간 번호)
const ID_SPACE_MENU: u32 = shell::MENU_CUSTOM + 5;
const ID_SPACE_MARK: u32 = shell::MENU_CUSTOM + 6;
const ID_SPACE_UNMARK: u32 = shell::MENU_CUSTOM + 7;
const ID_SPACE_FROM_MARKS: u32 = shell::MENU_CUSTOM + 8;
/// Link 구역 항목의 'Link 폴더에서 보기' (#168)
const ID_SHOW_IN_LINK: u32 = shell::MENU_CUSTOM + 9;
/// 폴더 줄·빈 곳 메뉴의 '이 공간에 고정' (#181, 책갈피 단추 대신)
const ID_PIN_HERE: u32 = shell::MENU_CUSTOM + 10;
/// 항목 메뉴의 '숨기기' / '숨김 풀기' (#191)
const ID_HIDE_ON: u32 = shell::MENU_CUSTOM + 11;
const ID_HIDE_OFF: u32 = shell::MENU_CUSTOM + 12;
/// Link 파일의 '함께 볼 폴더' 하위 메뉴와 그 줄 (#168. ID_SCOPE + scopes::ScopeMenu의 줄 차례)
const ID_SCOPE_MENU: u32 = shell::MENU_CUSTOM + 13;
const ID_SCOPE: u32 = shell::MENU_CUSTOM + 0x140;
const ID_SPACE_ADD: u32 = shell::MENU_CUSTOM + 0x100;
/// '공유 공간' 하위 메뉴에 보일 있는 공간의 수 (넘으면 설정에서 더한다)
const SPACE_MENU_MAX: usize = 30;
/// 빈 곳 메뉴의 '정렬 기준' 하위 메뉴와 그 줄: 기준(ID_SORT_KEY + OrderKey 값), 오름차순, 내림차순
const ID_SORT_MENU: u32 = shell::MENU_CUSTOM + 0x0F;
const ID_SORT_KEY: u32 = shell::MENU_CUSTOM + 0x10;
const ID_SORT_ASC: u32 = shell::MENU_CUSTOM + 0x20;
const ID_SORT_DESC: u32 = shell::MENU_CUSTOM + 0x21;
/// 빈 곳 메뉴의 '분류 방법' 하위 메뉴와 그 줄 (ID_GROUP_KEY + GroupKey 값)
const ID_GROUP_MENU: u32 = shell::MENU_CUSTOM + 0x2F;
const ID_GROUP_KEY: u32 = shell::MENU_CUSTOM + 0x30;
/// 사카두가 띄우는 항목 메뉴(#179, #188. 많이 골랐을 때의 메뉴 #190도 같다)의 줄: 잘라내기, 복사, 삭제, 속성, 탐색기 메뉴 불러오기,
/// 열기, 고른 폴더에 붙여넣기, 경로 복사, 이름 바꾸기. 빈 곳 메뉴는 붙여넣기·경로 복사·속성을 그 폴더에 하고, 새로 고침·새 폴더가 더 있다
const ID_ITEM_CUT: u32 = shell::MENU_CUSTOM + 0x40;
const ID_ITEM_COPY: u32 = shell::MENU_CUSTOM + 0x41;
const ID_ITEM_DELETE: u32 = shell::MENU_CUSTOM + 0x42;
const ID_ITEM_PROPERTIES: u32 = shell::MENU_CUSTOM + 0x43;
const ID_ITEM_SHELL: u32 = shell::MENU_CUSTOM + 0x44;
const ID_ITEM_OPEN: u32 = shell::MENU_CUSTOM + 0x45;
const ID_ITEM_PASTE: u32 = shell::MENU_CUSTOM + 0x46;
const ID_ITEM_COPY_PATH: u32 = shell::MENU_CUSTOM + 0x47;
const ID_ITEM_RENAME: u32 = shell::MENU_CUSTOM + 0x48;
const ID_ITEM_REFRESH: u32 = shell::MENU_CUSTOM + 0x49;
const ID_ITEM_NEW_FOLDER: u32 = shell::MENU_CUSTOM + 0x4A;
/// 압축하기 · 압축 풀기 (항목 메뉴), 이 압축 파일 풀기 (압축 파일 안의 빈 곳)
const ID_ITEM_ZIP: u32 = shell::MENU_CUSTOM + 0x4C;
const ID_ITEM_UNZIP: u32 = shell::MENU_CUSTOM + 0x4D;
/// '연결 프로그램' 하위 메뉴의 줄: 다른 앱 선택, 앱들(ID_ITEM_OPEN_WITH_APP + 목록 차례, shell::OPEN_WITH_MAX개까지)
const ID_ITEM_OPEN_WITH_OTHER: u32 = shell::MENU_CUSTOM + 0x4B;
const ID_ITEM_OPEN_WITH_APP: u32 = shell::MENU_CUSTOM + 0x80;
/// '연결 프로그램 › 첫 메뉴에 두기'의 앱들 (#179. ID_ITEM_PIN_APP + 연결 프로그램 목록의 차례, shell::OPEN_WITH_MAX개까지)
const ID_ITEM_PIN_APP: u32 = shell::MENU_CUSTOM + 0xA0;
/// 확장자별 메뉴 줄 (#179. ID_ITEM_MENU_APP + MenuState::apps의 차례, sakadu::menus::MAX개까지)
const ID_ITEM_MENU_APP: u32 = shell::MENU_CUSTOM + 0x200;
const TIMER_REFRESH: usize = 10;
/// 짧은 날짜(방금·오늘·어제)를 시간이 흐르는 대로 다시 그린다
const TIMER_DATES: usize = 49;
/// 작업 줄·사이드바 단추 말풍선을 띄우기까지
const TIMER_TIP: usize = 42;
/// 칸 아래 알림(flash)을 지우기까지
const TIMER_FLASH: usize = 44;
const FLASH_MS: u32 = 5000;
/// 되돌리기 단추가 달린 알림은 조금 더 오래 (누를 시간)
const UNDO_TOAST_MS: u32 = 7000;
const TOAST_UNDO: &str = "되돌리기";
/// Link 폴더에 넣은 뒤 알림의 둘째 단추 (#168): 넣은 파일을 몇 폴더에서만 보게 좁힌다
const TOAST_SCOPE: &str = "범위 바꾸기";
/// 이미 있는 즐겨찾기를 다시 넣으려 할 때 그 줄을 잠깐 강조하는 시간
const TIMER_FAV_FLASH: usize = 45;
/// 휠 한 칸에 자세히 보기를 옆으로 넘기는 양 (DIP)
const H_WHEEL_STEP: f32 = 80.0;



#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    None,
    /// 도구 막대의 칸 나누기 단추 (누르면 칸 나누기 메뉴)
    LayoutPick,
    /// 도구 막대의 숨김 항목 단추 (눈)
    HiddenButton,
    /// 도구 막대의 새 폴더 단추 (지금 칸에 만든다)
    NewFolderButton,
    /// 도구 막대의 새 버전 알림과 그 닫기 단추
    Update,
    UpdateClose,
    SplitX,
    SplitY,
    /// 두 나눔선이 만나는 곳 (4칸 가운데, 3칸 T자): 두 선을 함께 끈다
    SplitXY,
    Tab(usize, usize),
    TabClose(usize, usize),
    TabAdd(usize),
    /// 가려진 탭이 있다는 표시 ‹ › (칸, 앞쪽인지): 누르면 그쪽의 가장 가까운 탭으로
    TabMore(usize, bool),
    TabStrip(usize),
    Back(usize),
    Fwd(usize),
    Up(usize),
    /// 도구 막대의 새로 고침 (지금 칸)
    Refresh(usize),
    Crumb(usize, usize),
    CrumbEmpty(usize),
    /// 도구 막대의 보기 방식 단추 (누르면 보기 메뉴. 지금 칸의 보기를 바꾼다)
    View(usize),
    /// 열린 메뉴(보기 방식·칸 나누기)의 줄
    ViewMenuItem(usize),
    /// 열린 메뉴 안의 빈 곳
    ViewMenuPanel,
    /// 창 조절 버튼 (최소화·최대화·닫기). 비클라이언트 메시지로만 정해진다
    Caption(caption::CaptionButton),
    Header(usize, OrderKey),
    /// 공유 구역(#145)의 머리글: 칸, 구역 번호 (Entry.zone)
    ZoneHead(usize, u8),
    /// 그 머리글의 Link 이름: 누르면 그 자리에서 고친다
    ZoneName(usize, u8),
    HeaderResize(usize, usize),
    Row(usize, usize),
    /// 트리 보기에서 폴더 줄의 ▸ (칸, 줄): 누르면 펴거나 접는다 (#150)
    TreeToggle(usize, usize),
    ListEmpty(usize),
    Thumb(usize),
    Track(usize),
    /// 자세히 보기의 가로 막대: 손잡이, 길
    HThumb(usize),
    HTrack(usize),
    /// 칩 줄 필터 칩의 × (필터 지우기)
    FilterClear(usize),
    /// 칩 줄의 돋보기: 이 폴더에서 찾기 (빈 필터 칩을 연다)
    FindButton(usize),
    /// 칸 아래쪽 알림 (누르면 아무 일도 없다: 그 아래 줄을 누르지 않게)
    Toast(usize),
    /// 열지 못한 네트워크 폴더의 로그인·다시 연결 단추
    NetFix(usize),
    /// 명령 메뉴의 줄, 메뉴 안 빈 곳, 메뉴 밖(누르면 닫는다)
    CmdRow(usize),
    CmdPanel,
    CmdScrim,
    /// 알림의 되돌리기 단추
    ToastUndo(usize),
    /// 알림의 '범위 바꾸기' (#168)
    ToastScope(usize),
    Pane(usize),
    /// 왼쪽 패널 안의 줄·단추 (고정한 것·내 PC·즐겨찾기)
    Side(Side),
    /// 작업 공간 레일의 공간 아이콘 (작업 공간 번호)
    Rail(usize),
    /// 레일의 새 공간(+)
    RailAdd,
    /// 드롭박스형: 패널 머리의 작업 공간 단추 (누르면 작업 공간 메뉴)
    WsSwitch,
    /// 드롭박스형: 사이드바를 접었을 때 도구 막대 왼쪽에 남는 지금 공간 단추 (누르면 패널을 여닫는다)
    WsCompact,
    /// 회전판형: 패널 머리의 공간 타일·‹ ›·이름 (ws_carousel.rs)
    WsCarousel(sakadu::ui::ws_carousel::CarouselHit),
    /// 패널 머리의 핀 (고정·풀기)
    SidePin,
    /// 패널 안의 빈 곳 (떠 있는 패널 아래 칸을 누르지 않게)
    SidePanel,
    /// 고정한 패널의 오른쪽 가장자리 (너비 조절)
    SideResize,
    /// 검색 패널의 "이 폴더도 검색하기" 버튼
    PalAddFolder,
    /// 도구 막대의 검색 단추
    SearchButton,
    /// 도구 막대에서 입력 칸으로 늘어난 검색의 돋보기와 둘레 (누르면 키보드를 입력 상자로. 글자 자리는 입력 상자가 직접 받는다)
    SearchField,
    PalRow(usize),
    PalInstall,
    /// 검색 패널 머리의 닫기
    PalClose,
    /// 검색 범위 칩 (false: PC 전체, true: 현재 폴더)
    PalScope(bool),
    SettingsButton,
    /// 설정 창 안
    Set(settings_ui::SetHit),
    /// 경로 바로 오른쪽의 경로 복사 단추
    CopyPath(usize),
    /// 새 탭 시작 화면의 카드·줄 (칸, 항목)
    Start(usize, usize),
    /// 미리 보기 머리의 핀 (파일 고정·풀기)
    PreviewPin,
    /// 미리 보기 머리의 열기 (기본 앱으로)
    PreviewOpen,
    /// 미리 보기 머리의 이름 자리 (누르면 아무 일도 없고, 올려 두면 그림 크기·날짜·위치가 뜬다)
    PreviewHead,
    /// 자동 미리 보기 카드: 크게 보기 단추, 닫기 단추, 카드의 그 밖의 곳 (아래 칸을 누르지 않게 잡는다. 누르면 크게·작게)
    CardExpand,
    CardClose,
    Card,
}

impl Hit {
    fn pane(self) -> Option<usize> {
        use Hit::*;
        match self {
            Tab(p, _) | TabClose(p, _) | TabAdd(p) | TabMore(p, _) | TabStrip(p) | Back(p) | Fwd(p) | Up(p) | Refresh(p) | Crumb(p, _) | CrumbEmpty(p) | CopyPath(p) | View(p)
            | Header(p, _) | HeaderResize(p, _) | Row(p, _) | ListEmpty(p) | Thumb(p) | Track(p) | HThumb(p) | HTrack(p) | FilterClear(p) | FindButton(p) | Pane(p)
            | Start(p, _) => Some(p),
            _ => Option::None,
        }
    }
}

enum Drag {
    None,
    SplitX,
    SplitY,
    SplitXY,
    /// 열 경계를 끄는 중: col은 선 오른쪽 열, prev는 선 왼쪽 열(없으면 이름 칸). start는 누를 때의 세 열 너비
    Col { pane: usize, col: usize, prev: Option<usize>, start_x: f32, start: [f32; 3] },
    Thumb { pane: usize, grab: f32 },
    /// 자세히 보기의 가로 막대 손잡이를 끄는 중 (grab: 손잡이 왼쪽 끝에서 누른 곳까지)
    HThumb { pane: usize, grab: f32 },
    /// jump: 목록 위에 붙은 폴더 줄(#225)을 눌렀다. 끌지 않고 떼면 그 폴더의 원래 줄로 간다
    Press { pane: usize, vi: usize, x: f32, y: f32, select_on_up: bool, jump: bool },
    /// 사이드바 즐겨찾기 줄을 눌렀다. 조금 움직이면 FavMove
    FavPress { row: crate::favorites::Row, y: f32 },
    /// 즐겨찾기 줄을 끄는 중. grab은 카드(줄)에서 잡은 자리 (위에서부터)
    FavMove { from: crate::favorites::Row, y: f32, grab: f32 },
    /// 사이드바의 고정한 줄을 눌렀다 (pins 번호). 조금 움직이면 PinMove, 그대로 떼면 연다
    PinPress { index: usize, y: f32 },
    /// 고정한 줄을 끌어 순서를 바꾸는 중
    PinMove { from: usize, y: f32, grab: f32 },
    /// 고정한 패널의 오른쪽 가장자리를 끌어 너비를 바꾸는 중
    SideW { start_x: f32, start_w: f32 },
    /// 탭을 눌렀다. 조금 움직이면 TabMove
    TabPress { pane: usize, tab: usize, x: f32, y: f32 },
    /// 탭을 끄는 중. (x, y)는 지금 포인터 위치, (gx, gy)는 칩에서 잡은 자리 (칩 왼쪽 위에서)
    TabMove { pane: usize, tab: usize, x: f32, y: f32, gx: f32, gy: f32 },
    /// 레일의 공간 아이콘을 눌렀다. 조금 움직이면 RailMove, 그대로 떼면 누른 것 (공간 바꾸기·패널 여닫기)
    RailPress { index: usize, x: f32, y: f32 },
    /// 레일의 공간 아이콘을 끌어 순서를 바꾸는 중. grab은 아이콘에서 잡은 자리 (레일 방향)
    RailMove { from: usize, x: f32, y: f32, grab: f32 },
    /// 설정 › 링크의 폴더 그림을 눌렀다. 조금 움직이면 BoardMove, 그대로 떼면 누른 것 (고르기·메뉴)
    BoardPress { ctl: settings_ui::Ctl, x: f32, y: f32 },
    /// 폴더 그림을 끄는 중. (x, y)는 지금 포인터 위치, (gx, gy)는 그림 칸에서 잡은 자리
    BoardMove { ctl: settings_ui::Ctl, x: f32, y: f32, gx: f32, gy: f32 },
    /// 빈 곳이나 자세히 보기의 이름 칸 밖을 눌렀다. 조금 움직이면 Marquee. additive는 Ctrl
    MarqueeArm { pane: usize, x: f32, y: f32, additive: bool },
    /// 네모 상자로 고르는 중. (x0, y0)는 시작점(스크롤 방향 좌표는 스크롤 0 기준), (x, y)는 지금 포인터
    Marquee { pane: usize, x0: f32, y0: f32, x: f32, y: f32 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum EditMode {
    None,
    Address(usize),
    Rename(usize),
    /// 즐겨찾기 표시 이름 바꾸기
    FavRename(crate::favorites::Row),
    /// 이 공간에 고정한 줄의 표시 이름 바꾸기 (pins 번호)
    PinRename(usize),
    /// 사이드바 Link 줄의 이름 바꾸기 (spaces 번호) (#168)
    LinkRename(usize),
    /// 설정 › 링크의 그림판에서 링크 이름 (spaces 번호)
    LinkTitle(usize),
    /// 사이드바 패널 머리의 작업 공간 이름
    WorkspaceRename,
    /// 공유 공간(#145)의 이름: 칸, 공간 번호 (구역 머리글 위에 상자를 둔다)
    SpaceName(usize, usize),
}

struct RenameCtx {
    pane: usize,
    tab: u64,
    path: String,
    old: String,
    /// 폴더면 확장자 경고를 하지 않는다
    dir: bool,
}

/// 진행 중인 잘라내기 붙여넣기. 작업마다 번호를 매겨, 먼저 끝난 작업이 다른 작업의 표시까지 지우지 않게 한다
#[derive(Default)]
struct Moving {
    next: u64,
    /// (작업 번호, 옮기는 파일)
    ops: Vec<(u64, Vec<String>)>,
}

impl Moving {
    /// paths 가운데 하나라도 이미 옮기는 중인가
    fn busy(&self, paths: &[String]) -> bool {
        self.ops.iter().any(|(_, moving)| moving.iter().any(|m| paths.iter().any(|p| util::eq_path(m, p))))
    }

    fn begin(&mut self, paths: &[String]) -> u64 {
        self.next += 1;
        self.ops.push((self.next, paths.to_vec()));
        self.next
    }

    fn end(&mut self, id: u64) {
        self.ops.retain(|(i, _)| *i != id);
    }
}

/// 화면 설정에서 바뀐 부분 (apply_look이 그만큼만 다시 만든다)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LookPart {
    /// 테마·강조 색
    Colors,
    Font,
    Zoom,
}

pub enum Deferred {
    Close,
    Open { pane: usize, paths: Vec<String>, dir: Option<String> },
    /// 압축 파일 안의 파일을 셸의 '열기'로 (뒤 스레드에서 압축 파일 안인 것을 알아낸 뒤)
    OpenInArchive { pane: usize, path: String },
    /// 칸의 우클릭 메뉴. shift: Shift를 누른 채 오른쪽 단추로 열었다 (사카두 메뉴 대신 탐색기 메뉴를 바로)
    Menu { pane: usize, paths: Vec<String>, dir: Option<String>, pt: POINT, shift: bool },
    FavMenu { row: crate::favorites::Row, pt: POINT },
    /// 사이드바의 내 PC 줄 메뉴
    SideMenu { side: Side, pt: POINT },
    /// 사이드바에서 이 공간에 고정한 줄의 메뉴
    PinMenu { index: usize, pt: POINT },
    /// 레일의 작업 공간 아이콘 메뉴 (바꾸기·이름·색·지우기)
    RailMenu { index: usize, pt: POINT },
    /// 탭의 오른쪽 버튼 메뉴 (닫기 묶음, 닫은 탭 다시 열기, 경로 복사. #164)
    TabMenu { pane: usize, tab: usize, pt: POINT },
    /// 드롭박스형의 작업 공간 메뉴 (pt: 화면 좌표의 메뉴 왼쪽 위)
    WsDropMenu { pt: POINT },
    /// Link 구역 머리글의 메뉴 (#168). folder: 그 구역의 Link 폴더 (메뉴가 떠 있는 사이 구역이 바뀌어도 이 폴더를 연다)
    ZoneMenu { pane: usize, folder: String, pt: POINT },
    /// 옮긴 뒤 알림의 '범위 바꾸기' (#168): 방금 Link 폴더에 넣은 것들의 '함께 볼 폴더' 메뉴
    ScopeMenu { pane: usize, paths: Vec<String>, pt: POINT },
    /// 설정 › 링크에서 폴더 그림을 다른 폴더에 끌어 놓았다: 그 폴더들로 링크를 만든다
    MakeLink(Vec<String>),
    /// 끌어 내보내기. 둘째 값: 공유 폴더의 파일이 있어 기본을 복사로 한다 (#145)
    DragOut(Vec<String>, bool),
    /// pane: 복사·잘라내기 결과를 알릴 칸
    Verb { paths: Vec<String>, verb: &'static str, pane: usize },
    Paste { pane: usize, dest: String },
    /// 뒤 스레드에서 클립보드에 올린 뒤: 못 올렸으면 메뉴의 동사로 다시 하고 알린다 (#189)
    Clipped { paths: Vec<String>, verb: &'static str, pane: usize, ok: bool },
    /// 왼쪽 위 앱 아이콘을 눌렀을 때의 창 메뉴 (복원·이동·크기·닫기). pt는 화면 좌표
    WindowMenu { pt: POINT },
    /// 트레이 대기 중에 창을 닫으면 끝내지 않고 숨긴다
    HideToTray,
    /// 미리 보기 처리기를 지금 상태에 맞춘다 (열기·닫기·크기)
    PreviewSync,
    /// 설정 창에서 메뉴·확인 창·다른 프로그램을 띄우는 조작
    Settings { ctl: settings_ui::Ctl, index: usize, pt: POINT },
    /// 검색 결과 오른쪽 버튼 메뉴
    PalMenu { pt: POINT },
    /// 검색창의 "검색 서비스 설치": 등록돼 있지만 멈춘 서비스도 다시 설치한다 (설정의 설치·제거 단추와 달리 지우지 않는다)
    InstallService,
    /// 새 탭 시작 화면 항목의 메뉴. 위치는 메뉴를 열 때 정해 둔다
    StartMenu { pane: usize, item: start::StartItem, loc: Location, pt: POINT },
    /// 작업 공간 목록 메뉴 (레일의 + 를 우클릭: 모든 작업 공간·새로 만들기·이름 바꾸기·지우기)
    WorkspaceMenu { pt: POINT },
    /// 네트워크 공유에 Windows 로그인 창으로 연결한 뒤 그 탭을 다시 읽는다
    NetFix { tab: u64, share: String, ask: bool },
    /// 확장자를 바꾸는 이름 바꾸기: 묻고 나서 바꾸거나, 친 이름 그대로 상자를 다시 연다
    ConfirmRename { tab: u64, path: String, old: String, new: String },
    /// 파일을 많이 고르고 열 때: 묻고 나서 연다 (작업 폴더는 파일마다 그 폴더)
    ConfirmOpen { pane: usize, paths: Vec<String> },
    /// 묻고 나서 한다 (공유 파일을 섞어 지우거나 잘라낼 때, #145). 예라고 하면 then을 실행한다
    AskThen { text: String, then: Box<Deferred> },
    /// 고른 것을 지운다 (AskThen 뒤에)
    Delete { paths: Vec<String>, permanent: bool },
}

/// 끌어 놓을 곳 (drop_dir_at)
pub enum DropAt {
    None,
    Dir(String),
    /// 사이드바의 Link 줄 (#168): Link 폴더와 적어 둔 폴더 번호. 그 폴더가 그대로인지 확인한 뒤에 넣는다
    Link(String, sakadu::spaces::FolderId),
    /// 사이드바의 '모든 공간': 놓으면 즐겨찾기에 넣는다
    Favorites,
    /// 사이드바의 고정 목록이나 레일의 지금 공간 아이콘: 놓으면 이 작업 공간에 고정한다
    Pins,
}

/// 트리 보기에서 펼친 폴더 하나를 읽은 결과 (#150)
pub struct ChildListed {
    tab: u64,
    dir: String,
    result: Result<Vec<Entry>, String>,
}

pub struct Listed {
    tab: u64,
    generation: u64,
    result: Result<Vec<Entry>, String>,
    /// 열지 못한 폴더가 지워졌거나 옮겨진 것 (그 위 폴더는 있다). 네트워크가 끊겼거나 USB를 뽑아 잠깐 못 연 것과 가른다
    gone: bool,
    /// 네트워크 폴더를 열지 못한 까닭에 맞는 고칠 방법
    net: Option<crate::listing::NetFix>,
    /// 압축 파일 안을 셸로 읽었다 (검색 인덱스와 맞춰 보지 않는다)
    archive: bool,
}

pub struct IconsReady {
    tab: u64,
    generation: u64,
    icons: Vec<(u32, i32)>,
}

pub struct App {
    hwnd: HWND,
    gfx: Gfx,
    theme: Theme,
    panes: Vec<Pane>,
    layout: Layout,
    split: (f32, f32),
    active: usize,
    show_hidden: bool,
    w: f32,
    h: f32,
    hover: Hit,
    drag: Drag,
    tracking: bool,
    /// 창 조절 버튼 위에서 비클라이언트 마우스 떠남을 기다리는 중
    nc_tracking: bool,
    /// 앱 아이콘의 창 메뉴가 닫힌 때. 메뉴를 접으려고 아이콘을 다시 누른 것이 메뉴를 또 열지 않게 한다
    window_menu_closed: Option<std::time::Instant>,
    /// 누르고 있는 창 조절 버튼 (떼면 실행)
    caption_pressed: Option<caption::CaptionButton>,
    /// 창이 활성인가 (아니면 창 조절 버튼을 흐리게)
    window_active: bool,
    filter_edit: HWND,
    rename_edit: HWND,
    addr_edit: HWND,
    edit_mode: EditMode,
    rename: Option<RenameCtx>,
    edit_font: HFONT,
    pub pending: Vec<Deferred>,
    /// 감시할 폴더와 그 안까지 볼지 (트리 보기에서 펼친 폴더가 있으면). 0..4는 칸의 폴더, 그 뒤는 공유 폴더 (shell::WATCH_SLOTS)
    watches: [Option<(String, bool)>; shell::WATCH_SLOTS],
    /// 읽는 중인 펼친 폴더 (탭 번호, tree::key): 같은 폴더를 겹쳐 읽지 않는다
    tree_pending: std::collections::HashSet<(u64, String)>,
    /// F5로 감시 등록을 다시 시도할 칸 (지난번에 실패했으면)
    watch_retry: [bool; 4],
    drop_hover: Option<(usize, Option<usize>)>,
    /// 끌어 온 파일을 놓을 공유 구역(#145): 칸, 구역 번호. 이때는 drop_hover 대신 그 구역 머리글을 강조한다
    drop_zone: Option<(usize, u8)>,
    next_id: u64,
    types: FileTypes,
    favs: crate::favorites::Favorites,
    /// 열린 보기 방식 메뉴
    view_menu: Option<view_menu::ViewMenu>,
    /// 키보드가 사이드바 즐겨찾기에 있는가 (Ctrl+B)
    fav_focus: bool,
    /// 사이드바 즐겨찾기에서 고른 줄 (favs.rows() 번호)
    fav_sel: usize,
    /// 키보드가 즐겨찾기 줄이 아니라 그 위의 줄(고정한 곳, 내 PC)에 있으면 그 줄. None이면 fav_sel의 즐겨찾기 줄
    top_sel: Option<fav_ui::TopSel>,
    /// 이 작업 공간에서 키보드가 사이드바에 들어온 적이 있는가 (처음에는 맨 위 줄에서 시작한다)
    side_kb_seen: bool,
    /// 보이는 패널 가운데 목록의 스크롤
    side_scroll: f32,
    /// 패널마다 기억해 둔 스크롤 (Panel 순서). 다른 패널이 떴다 닫혀도 자리를 잃지 않게
    side_scroll_memo: [f32; Panel::ALL.len()],
    /// 고정한 패널 (칸을 밀어낸다). 세션에 저장
    side_pinned: Option<Panel>,
    /// 사이드바의 Link 구역을 접어 두었는지 (#168)
    links_folded: bool,
    /// 아이콘에 머물러 칸 위에 떠 있는 패널 (마우스가 떠나거나 위치를 고르면 닫힌다)
    side_peek: Option<Panel>,
    /// 패널 너비 (DIP)
    side_w: f32,
    /// 머무르면 패널을 띄울 아이콘 (TIMER_BAR_HOVER를 기다리는 중)
    bar_arm: Option<Panel>,
    /// 떠 있는 패널 밖으로 나가 닫기(TIMER_SIDE_CLOSE)를 기다리는 중
    peek_leaving: bool,
    /// 패널·작업 줄에서 연 팝업 메뉴가 떠 있는 동안 (그 위로 간 마우스를 패널 밖으로 보지 않게)
    menu_open: bool,
    /// 파일을 끌어 사이드바에 놓으려는 자리 (이 공간에 고정하는 쪽이면 Side::PinEmpty, '모든 공간' 쪽이면 Side::FavEmpty)
    side_drop: Option<Side>,
    /// 사이드바의 내 PC·드라이브 (뒤에서 읽어 온다)
    places: sidebar::Places,
    places_busy: bool,
    places_again: bool,
    /// 사이드바 폴더 트리의 펼친 상태와 읽은 하위 폴더 (#149, 앱이 켜 있는 동안만)
    tree: side_tree::Tree,
    /// 보이는 트리 줄 (rebuild_tree가 모은다. Side::Tree 번호)
    tree_rows: Vec<side_tree::TreeRow>,
    /// 폴더 트리에서 마지막으로 따라간 지금 폴더 (같은 폴더면 다시 펼치지 않는다)
    tree_followed: Option<String>,
    /// 따라가서 펼친 줄이 다 읽히면 보이게 스크롤할 (뿌리, 경로)
    tree_reveal: Option<(String, String)>,
    /// 앞 누름이 팝업을 열거나 닫았다: 이어지는 두 번 클릭 누름은 무시한다
    swallow_dbl: bool,
    /// 앞 누름이 이 칸의 붙은 폴더 줄(#225)에서 원래 줄로 옮겼다: 목록이 움직였으니 두 번 클릭의 두 번째 누름은
    /// 그 자리에 새로 온 줄이 아니라 앞에서 누른 폴더의 것이다
    jumped: Option<usize>,
    /// 검색 칸·검색 패널 밖을 눌렀다: 버튼을 떼면 검색을 닫는다 (X와 같다)
    pal_close_on_up: bool,
    /// 필터 상자를 마지막으로 둔 자리 (픽셀 x, y, 너비, 높이)
    filter_placed: Cell<(i32, i32, i32, i32)>,
    /// 칩 줄의 돋보기로 연 빈 필터 칩 (칸, 탭 id, 위치). 그 칸이 지금 칸이고 같은 탭·같은 위치일 때만 보인다
    find_open: Option<(usize, u64, Location)>,
    /// 잠깐 강조할 즐겨찾기 줄 (이미 있는 것을 다시 넣으려 할 때. 키보드는 옮기지 않는다)
    fav_flash: Option<crate::favorites::Row>,
    search_edit: HWND,
    /// 명령 메뉴 (Ctrl+K)
    cmd_edit: HWND,
    cmd: Option<commands::CmdMenu>,
    cmd_at: Option<std::time::Instant>,
    /// 키보드가 검색 상자에 있는가 (검색 패널이 보일 때)
    pal_focus: bool,
    /// 검색 범위: 지금 칸의 폴더 아래만
    pal_here: bool,
    /// 검색 패널을 열기 전에 고정해 두었던 패널 (검색을 닫으면 돌아간다)
    side_before_search: Option<Panel>,
    pal_results: Vec<(bool, String)>,
    /// 같은 이름이 있어 상위 폴더를 함께 보여 줄 줄 (결과와 같은 순서)
    pal_repeated: Vec<bool>,
    pal_sel: usize,
    /// 검색 결과 중 골라 둔 것 (Ctrl·Shift+클릭, Shift+↑↓). 결과와 같은 순서
    pal_picked: Vec<bool>,
    /// Shift로 범위를 고를 때의 시작 줄
    pal_anchor: usize,
    pal_scroll: f32,
    pal_status: PalStatus,
    /// 검색 결과 경로 → (수정한 때, 크기). 읽지 못했으면 None. 보이는 줄만 뒤에서 읽는다
    pal_meta: HashMap<String, Option<(u64, u64)>>,
    /// 지금 결과가 온 뒤에 읽은 경로 (여기 없는 보이는 줄은 다시 읽는다)
    pal_meta_fresh: HashSet<String>,
    pal_meta_busy: bool,
    /// 결과가 새로 올 때마다 늘린다: 그 전에 보낸 날짜·크기 읽기가 늦게 와도 새 결과를 막거나 "최신"으로 적지 않게
    pal_meta_round: u64,
    /// 늦게 도착한 이전 검색 결과를 버리기 위한 순번
    pal_seq: u64,
    /// 보이는 결과가 지금 검색어의 것인지, 결과보다 먼저 누른 Enter
    pal_gate: PalGate,
    /// Ctrl+Z로 되돌릴 작업 (마지막이 가장 최근)
    undo: Vec<crate::undo::Undo>,
    /// 진행 중인 잘라내기 붙여넣기 (끝나기 전에 같은 파일을 또 붙여넣지 않게)
    moving: Moving,
    /// 뒤 스레드에서 클립보드에 올리는 중인 복사·잘라내기 수 (#189)
    clip_jobs: usize,
    /// 클립보드에 올리는 동안 누른 붙여넣기: 다 올린 뒤에 한다 (그 전에 하면 앞의 클립보드를 붙여 넣는다)
    paste_after_clip: Option<(usize, String)>,
    /// 실제로 등록된 전역 검색 단축키
    hotkey: Option<String>,
    /// 화면 설정 (테마·강조 색·글꼴·크기)
    look: session::Look,
    /// 날짜 열 내용 폭과 그것을 잴 때의 (배율, 짧은 꼴, 글꼴). 같으면 다시 재지 않는다
    date_w: RefCell<Option<((u32, bool, String), f32)>>,
    /// 바꿀 수 있는 단축키
    keys: crate::keys::Keymap,
    /// 요청했지만 아직 오지 않은 썸네일 키
    thumb_wanted: HashSet<String>,
    /// 셸이 그림을 주지 못한 키 (다시 요청하지 않는다)
    thumb_failed: HashSet<String>,
    /// 미리 보기 창. 닫혀 있으면 None
    preview: Option<Preview>,
    /// 훑어보기 창 (Space). 처음 열 때 만들고 닫아도 숨겨 둔다 (quick_look.rs)
    quick: Option<quick_look::QuickLook>,
    /// 마지막으로 그릴 때 없던 그림: 본 창(목록·카드·미리 보기 창)과 훑어보기 창. 한 대기열로 함께 요청한다 (훑어보기가 먼저)
    list_missing: Vec<crate::thumbs::Request>,
    quick_missing: Vec<crate::thumbs::Request>,
    /// 자동 미리 보기 카드 (그림·글 파일을 고르면 저절로 뜬다)
    card: preview_card::Card,
    /// 카드나 미리 보기 창에서 움직이는 gif (gif.rs)
    gif: Option<gif::GifPlay>,
    /// 마지막 누름(두 번 클릭의 첫 누름)이 미리 보기 카드 위였는가. 그랬으면 이어지는 둘째 누름은 버리고, 아니었으면 카드 아래 것이 받는다
    press_on_card: bool,
    /// 자동 미리 보기 카드를 띄우는가 (설정 → 일반, 처음에는 꺼져 있다). 세션에 저장
    auto_card: bool,
    /// 미리 보기 처리기(PDF 등)가 그려 넣을 자식 창
    preview_host: HWND,
    window_icons: crate::tray::WindowIcons,
    /// 트레이 대기 중이면 알림 영역 아이콘. 이때 창을 닫으면 끝내지 않고 숨긴다
    tray: Option<crate::tray::TrayIcon>,
    /// 창을 숨긴 동안 폴더가 바뀐 패널. 다시 보일 때 한 번만 읽는다
    stale: [bool; 4],
    /// 사이드바 줄이 미끄러지는 움직임 (side_flow.rs)
    side_flow: side_flow::SideFlow,
    /// 칸마다 탭 칩의 움직임, 레일 아이콘의 움직임 (strip_drag.rs)
    tab_flows: Vec<side_flow::SideFlow>,
    rail_flow: side_flow::SideFlow,
    /// 떠난 작업 공간(번호)의 칸·탭. 돌아오면 읽어 둔 목록을 바로 보인다 (앱을 닫으면 사라진다)
    ws_panes: HashMap<usize, Vec<Pane>>,
    /// 폴더 변경 알림으로 다시 읽기를 걸어 둔 칸, 마지막으로 알림 때문에 다시 읽은 때 (첫 알림은 바로, 이어지는 알림은 묶는다)
    notify_pending: [bool; 4],
    notify_read: [Option<std::time::Instant>; 4],
    /// 숨기기(#191)가 도는 동안 폴더 변경 알림으로 다시 읽지 않는 폴더 (작업마다 shell::held_dirs를 더하고, 끝나면 뺀다)
    reload_held: Vec<String>,
    /// 도는 압축하기·압축 풀기 (한 번에 하나)
    packing: Option<file_ops::Packing>,
    /// 네모 상자로 고르기 시작할 때의 선택 (보이는 순서)
    marquee_base: Vec<bool>,
    /// 네모 고르기를 시작한 곳 (0 = 그 폴더 자신, n = 공유 구역 n, #145): 그 안의 항목만 고른다
    marquee_area: u8,
    /// 새 탭을 열 위치 (세션 형식, session::NEW_TAB_SAME이면 지금 탭과 같은 폴더)
    new_tab_home: String,
    /// 시작 화면의 최근 위치 (최근 것이 앞, 세션에 저장)
    recent: Vec<String>,
    /// 시작 화면에서 키보드를 쓰기 시작했는지 (초점 테두리를 보일지)
    start_keys: bool,
    /// 이름 붙여 저장해 둔 화면들과 지금 작업 공간
    workspaces: crate::workspaces::Workspaces,
    /// 시작할 때 세션 대신 지금 작업 공간의 화면으로 열지 (세션이 다른 작업 공간·예전 빌드의 것이면)
    ws_restore: bool,
    /// 작업 공간이 고른 아이콘 (식별자 → 가로, 세로, 미리 곱한 BGRA). 설정 폴더의 사본에서 미리 풀어 둔 것 (workspace_ui::load_ws_icons)
    ws_icons: HashMap<String, (u32, u32, Vec<u8>)>,
    /// 닫은 탭 (칸, 위치, 뒤로 기록, 앞으로 기록). 마지막 것부터 Ctrl+Shift+T로 다시 연다
    closed_tabs: Vec<(usize, Location, Vec<Location>, Vec<Location>)>,
    /// 탭 줄에서 여러 개 고른 탭 (#159): 지금 칸 하나에서만, 탭 id로 기억한다 (picked_tabs로 읽는다)
    tab_pick: tabs::TabPick,
    /// 빈 곳 메뉴의 셸 확장 줄을 실행한 뒤 잠깐: 그 탭에 새로 생긴 항목을 골라 보여 준다 (load::MenuWatch)
    menu_watch: Option<load::MenuWatch>,
    /// 뒤에서 확인 중인 경로 (번호, 칸, 경로)와 다음 번호
    probes: Vec<(u64, usize, String)>,
    probe_next: u64,
    /// 칸마다 요청 번호 (경로 입력·이름 바꾸기·경로 확인을 시작하면 오른다)
    probe_seq: [u64; 4],
    /// "여는 중…"으로 띄운 알림 (탭 번호, 글): 확인이 끝나면 이것만 지운다
    probe_shown: Option<(u64, String)>,
    /// 휠 한 칸의 줄 수 (시스템 설정, 바뀌면 다시 읽는다)
    wheel_lines: f32,
    /// 지금 처리하는 키가 누르고 있어 반복된 것인지 (Enter·Delete·Backspace는 반복을 무시한다)
    key_repeat: bool,
    /// 패널이 펼쳐지기 시작한 때 (움직이는 중일 때만)
    side_anim: Option<std::time::Instant>,
    /// 되돌리기 단추가 달린 알림: (칸, 알릴 때의 기록 번호). 그 뒤로 기록이 바뀌면 단추를 감춘다
    toast_undo: Option<(usize, u64)>,
    /// 되돌리기 알림에 '범위 바꾸기'를 함께 보일 때, 방금 Link 폴더에 넣은 항목들 (#168)
    toast_scope: Vec<String>,
    /// 옮겨 넣을 범위 폴더를 뒤 스레드가 준비하는 중인 Link 폴더들 (#168, scopes)
    scope_busy: Vec<String>,
    /// 새 버전 알림 (update_ui.rs)
    update: update_ui::UpdateState,
    /// 되돌리기 기록이 바뀔 때마다(넣기·꺼내기) 하나씩 오른다
    undo_rev: u64,
    wheel: Option<Wheel>,
    /// 네트워크 폴더(소문자 경로) → 이번 실행에서 마지막으로 읽은 목록. 연결이 끊기면 흐리게 보여 준다
    net_cache: HashMap<String, Vec<Entry>>,
    /// 페이드가 시작된 때: 말풍선·정보 카드, 알림, 보기 메뉴
    tip_at: Option<std::time::Instant>,
    toast_at: Option<std::time::Instant>,
    view_menu_at: Option<std::time::Instant>,
    /// 회전판이 미끄러지기 시작한 때와 그때 남은 거리 (ws_carousel.rs). 움직이는 중일 때만
    carousel_at: Option<std::time::Instant>,
    carousel_from: f32,
    /// 단추 말풍선이 떠 있는지
    tip_shown: bool,
    /// 설정 창 (열려 있으면 창 전체를 덮는다)
    settings: Option<settings_ui::Settings>,
    /// Ctrl+F 검색에 넣은 폴더(공유폴더 등 디스크 인덱스 밖)
    folders: crate::folders::Folders,
    /// 폴더별 '맨 위에 고정' (folder-tops.txt). 작업 공간과 상관없이 폴더에 붙는다
    tops: sakadu::tops::Tops,
    /// 확장자별 우클릭 메뉴 줄 (#179, menus.txt)
    menus: sakadu::menus::Menus,
    /// 검색 패널을 열 때 보이는 칸에 열려 있던, 아직 검색에 넣지 않은 공유폴더·USB 폴더 (결과가 없으면 넣기 버튼)
    pal_outside: Option<String>,
    /// 공유 공간 (#145, spaces.txt)
    spaces: sakadu::spaces::Spaces,
    /// 설정에서 이름을 바꾸려는 공유 공간의 공유 폴더: 그 구역이 보이면 이름 상자를 연다
    space_naming: Option<String>,
    /// 공유 공간에 묶으려고 표시해 둔 폴더들 (앱이 켜 있는 동안만)
    space_marks: sakadu::spaces::Marks,
    /// 기능 카드로 연 폴더: 그 목록이 오면 그 기능을 해 준다 (tips.rs)
    tip_next: Option<tips::Next>,
    /// 훑어보기를 기능 카드로 열었다: 닫을 때 다음에 여는 법을 알린다
    quick_from_tip: bool,
}

// ---------- 기하 (공통 코드 sakadu::ui) ----------

/// 말풍선 "이름 (단축키)"를 이름과 단축키로. 경로(‘\’가 든 글)나 단축키가 아닌 괄호는 그대로 둔다
fn split_tip_key(text: &str) -> (&str, Option<&str>) {
    if text.contains('\\') || !text.ends_with(')') {
        return (text, None);
    }
    let Some(i) = text.rfind(" (") else { return (text, None) };
    let key = &text[i + 2..text.len() - 1];
    let f_key = key.strip_prefix('F').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if key.contains('+') || f_key || matches!(key, "Del" | "Esc" | "Enter") { (&text[..i], Some(key)) } else { (text, None) }
}

/// 폴더·파일 형식마다 한 번만 Windows에 이름과 아이콘을 묻는다. 아이콘만 그릴 때는 이름을 복사하지 않는다
#[derive(Default)]
struct FileTypes {
    folder: Option<(String, i32)>,
    files: HashMap<String, (String, i32)>,
}

impl FileTypes {
    fn folder(&mut self) -> &(String, i32) {
        self.folder.get_or_insert_with(|| shell::type_info("", true))
    }

    fn file(&mut self, ext: String) -> &(String, i32) {
        self.files.entry(ext).or_insert_with_key(|k| shell::type_info(k, false))
    }

    fn for_entry(&mut self, e: &Entry) -> &(String, i32) {
        if e.is_dir() { self.folder() } else { self.file(e.ext_lower()) }
    }

    fn for_path(&mut self, path: &str, dir: bool) -> &(String, i32) {
        if dir { self.folder() } else { self.file(util::ext_lower(path)) }
    }
}

fn loword(v: usize) -> u16 {
    (v & 0xFFFF) as u16
}

fn hiword(v: usize) -> u16 {
    ((v >> 16) & 0xFFFF) as u16
}

/// 창에 타이머를 건다 (같은 id가 이미 있으면 새 간격으로 다시 건다)
fn set_timer(hwnd: HWND, id: usize, ms: u32) {
    unsafe { SetTimer(Some(hwnd), id, ms, None) };
}

/// 창의 타이머를 끈다 (걸려 있지 않으면 아무 일도 없다)
fn kill_timer(hwnd: HWND, id: usize) {
    unsafe {
        let _ = KillTimer(Some(hwnd), id);
    }
}

/// 예·아니요로 묻는 확인 창. 예를 누르면 true
fn ask_yes(hwnd: HWND, text: &str) -> bool {
    (unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(text), w!("Sakadu"), MB_YESNO | MB_ICONQUESTION) }) == IDYES
}

fn edit_text(h: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(h).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(h, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

/// 입력 상자의 글자를 바꾼다
fn set_edit_text(h: HWND, text: &str) {
    unsafe {
        let _ = SetWindowTextW(h, &HSTRING::from(text));
    }
}

/// 입력 상자에서 글자 범위를 고른다 (to가 -1이면 끝까지, from과 같으면 캐럿만 둔다)
fn set_edit_sel(h: HWND, from: usize, to: isize) {
    unsafe {
        SendMessageW(h, EM_SETSEL, Some(WPARAM(from)), Some(LPARAM(to)));
    }
}

/// 입력 상자가 비어 있을 때 흐리게 보이는 안내 글 (초점이 있어도 보인다)
fn set_cue(h: HWND, cue: &str) {
    let cue = HSTRING::from(cue);
    unsafe {
        SendMessageW(h, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
    }
}

/// 입력 상자에서 고른 부분을 s로 바꾼다 (되돌리기로 취소할 수 있게)
fn replace_sel(h: HWND, s: &str) {
    let s = HSTRING::from(s);
    unsafe {
        SendMessageW(h, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(s.as_ptr() as isize)));
    }
}

fn expand_env(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let mut buf = vec![0u16; 4096];
    let n = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() { s.to_string() } else { util::from_wide(&buf) }
}

/// 주소창 입력 해석: 경로, 환경 변수, "shell:" 이름, 파일 경로(→ 상위 폴더에서 선택)
fn resolve_input(text: &str) -> Result<(Location, Option<String>), String> {
    let t = text.trim();
    if t.is_empty() || t == "::computer" || t.eq_ignore_ascii_case("this pc") || t.eq_ignore_ascii_case("내 pc") {
        return Ok((Location::Computer, None));
    }
    let path = util::normalize(&expand_env(t));
    if shell::is_dir(&path) {
        return Ok((Location::Dir(path), None));
    }
    if shell::exists(&path) {
        if let Some(parent) = util::parent(&path) {
            return Ok((Location::Dir(parent), Some(util::file_name(&path).to_string())));
        }
    }
    if let Some(p) = shell::resolve_shell_path(t) {
        if shell::is_dir(&p) {
            return Ok((Location::Dir(util::normalize(&p)), None));
        }
    }
    // 압축 파일 안의 경로: 폴더면 열고, 파일이면 그 폴더에서 고른다
    if crate::archive::archive_of(&path).is_some() {
        match crate::archive::is_folder(&path) {
            Some(true) => return Ok((Location::Dir(path), None)),
            Some(false) => {
                if let Some(parent) = util::parent(&path) {
                    return Ok((Location::Dir(parent), Some(util::file_name(&path).to_string())));
                }
            }
            None => {}
        }
    }
    Err(format!("경로를 찾을 수 없어요: {t}"))
}

/// 뒤 스레드에서 경로를 확인한 뒤 할 일. 꺼진 NAS를 확인하는 동안(수십 초) 창이 멈추지 않게 한다
enum ProbeThen {
    /// 경로 입력: 기다리는 동안 그 탭이 다른 곳으로 옮기지 않았으면 연다
    Address { tab: u64, from: Location },
    /// 다른 앱에서 넘어온 경로: 새 탭에서 연다 (지금 탭이 이미 그 폴더면 그대로)
    External,
    /// 즐겨찾기: 폴더는 열고 파일은 연다 (새 탭이면 그 폴더를 열어 파일을 고른다).
    /// is_dir: 즐겨찾기·최근 위치가 아는 종류 (모르면 None, 폴더로 본다). 확인하지 못한 네트워크 경로를 열 때 쓴다
    Favorite { tab: u64, from: Location, new_tab: bool, is_dir: Option<bool> },
}

pub struct Probed {
    /// 기다리는 목록(App::probes)의 번호
    id: u64,
    /// 그 칸의 요청 번호. 그사이 칸에서 경로 입력·이름 바꾸기·다른 확인을 시작했으면 이 결과는 버린다
    seq: u64,
    pane: usize,
    then: ProbeThen,
    shown: String,
    result: Result<(Location, Option<String>), String>,
}

fn spawn_probe(hwnd: HWND, id: u64, seq: u64, pane: usize, text: String, then: ProbeThen) {
    shell::spawn_post(hwnd, crate::WM_APP_PROBED, true, move || {
        let result = resolve_input(&text);
        Some(Probed { id, seq, pane, then, shown: text, result })
    });
}

/// 공유(\\서버\…)나 연결 드라이브의 경로로 보이는 입력
fn net_text(text: &str) -> bool {
    let s = text.trim();
    s.starts_with("\\\\") || (s.len() >= 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic() && !is_local_path(s))
}

/// 네트워크 드라이브·공유가 아닌 경로 (감시 등록이 네트워크를 기다리지 않는다)
fn is_local_path(path: &str) -> bool {
    if path.starts_with("\\\\") {
        return false;
    }
    let root: String = path.chars().take(3).collect();
    const DRIVE_REMOTE: u32 = 4;
    unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(&HSTRING::from(root)) != DRIVE_REMOTE }
}

/// 경로 확인이 이보다 오래 걸리면 "여는 중…"을 알린다
const TIMER_PROBE: usize = 50;
/// 오래 걸리는 폴더 읽기: 목록 자리의 "불러오는 중…"을 띄우고 지운다
const TIMER_LOADING: usize = 51;
/// 폴더 읽기가 이보다 오래 걸리면 목록 자리에 기다린다는 글을 보인다
const LOADING_SHOW_MS: u128 = 300;
/// 잠시 뒤 한 번 다시 그린다 (빨리 끝나면 보이지 않을 '불러오는 중…'·흐림을 늦게 보일 때)
const TIMER_REDRAW: usize = 52;
/// 휠 스크롤을 목표 자리까지 부드럽게 옮긴다
const TIMER_WHEEL: usize = 53;
/// 페이드가 도는 동안 다시 그린다
const TIMER_ANIM: usize = 54;
/// 연결이 끊긴 네트워크 폴더를 10초마다 다시 읽어 본다
const TIMER_OFFLINE: usize = 55;
/// 네트워크 폴더의 마지막 목록을 기억해 두는 항목 수의 합 (한 항목 약 150바이트: 약 8MB)
const NET_CACHE_ITEMS: usize = 50_000;
/// 파일 작업 중에 닫아서 창만 숨겨 둔 동안: 작업이 끝났는지 본다
const TIMER_CLOSE_WAIT: usize = 56;
const TIP_FADE_MS: f32 = 140.0;
/// 말풍선의 줄 간격 (창보다 긴 글은 줄을 바꾼다)
const TIP_LINE_H: f32 = 20.0;
const TOAST_FADE_MS: f32 = 200.0;
const MENU_FADE_MS: f32 = 160.0;

/// 휠로 움직이는 중인 목록: 칸, 탭, 목표 스크롤, 마지막으로 놓은 스크롤 (다른 곳에서 스크롤을 바꾸면 멈춘다)
#[derive(Clone, Copy)]
struct Wheel {
    pane: usize,
    tab: u64,
    target: f32,
    last: f32,
}

/// 페이드 진행 (0→1, 빠르게 시작해 천천히 멈춘다). 시작하지 않았거나 끝났으면 None
fn anim_progress(at: Option<std::time::Instant>, ms: f32) -> Option<f32> {
    let p = at?.elapsed().as_secs_f32() * 1000.0 / ms;
    (p < 1.0).then(|| 1.0 - (1.0 - p).powi(3))
}

/// 앱 시작과 작업 공간 전환에서 같은 형식의 칸을 복원한다. 저장하지 않은 칸만 Windows에 기본 위치를 묻는다.
/// 작업 공간을 바꿀 때는 저장하지 않은 칸의 정렬·열 너비·보기를 이어받고, 빈 탭 목록은 시작 화면으로 연다.
/// 이어받을 칸도 없으면 설정의 기본 보기(look.def_sort·def_view, #177)
fn restore_panes(saved: &[session::PaneState], previous: &[Pane], look: &session::Look, mut next_id: impl FnMut() -> u64) -> Vec<Pane> {
    let defaults = [Some(&FOLDERID_Profile), None, Some(&FOLDERID_Downloads), Some(&FOLDERID_Documents)];
    let mut panes = Vec::with_capacity(defaults.len());
    for (i, folder) in defaults.into_iter().enumerate() {
        let old = previous.get(i);
        let Some(p) = saved.get(i) else {
            let loc = folder.and_then(shell::known_folder).map(Location::Dir).unwrap_or(Location::Computer);
            panes.push(Pane {
                tabs: vec![Tab::new(next_id(), loc)],
                active: 0,
                sort: old.map_or(look.def_sort, |p| p.sort),
                cols: old.map_or(DEFAULT_COLS, |p| p.cols),
                view: old.map_or(look.def_view, |p| p.view),
            });
            continue;
        };
        let mut tabs: Vec<_> = p.tabs.iter().map(|t| Tab::new(next_id(), Location::from_session(t))).collect();
        if tabs.is_empty() {
            tabs.push(Tab::new(next_id(), if old.is_some() { Location::Start } else { Location::Computer }));
        }
        panes.push(Pane {
            active: p.active.min(tabs.len() - 1),
            tabs,
            sort: Arrange::from_code(p.sort_key, p.sort_desc),
            cols: p.cols.map(|c| c.clamp(COL_MIN, COL_MAX)),
            view: ViewMode::from_code(p.view),
        });
    }
    panes
}

/// 파일마다 아이콘이 다른 형식. 나머지는 확장자별 아이콘을 쓴다
fn needs_own_icon(e: &Entry) -> bool {
    e.kind == Kind::File && matches!(e.ext_lower().as_str(), "exe" | "lnk" | "ico" | "url" | "cur" | "ani" | "scr" | "cpl" | "msc" | "appref-ms")
}

/// 입력 상자에서 고른 글자 범위 (시작, 끝). 고른 게 없으면 둘이 같다(캐럿 위치)
fn edit_sel(edit: HWND) -> (u32, u32) {
    let (mut start, mut end) = (0u32, 0u32);
    unsafe {
        SendMessageW(edit, EM_GETSEL, Some(WPARAM(&mut start as *mut u32 as usize)), Some(LPARAM(&mut end as *mut u32 as isize)));
    }
    (start, end)
}

/// 이름의 확장자 (소문자). 점으로 시작하는 이름이나 확장자가 없으면 빈 문자열
/// 폴더 변경 알림 뒤 다시 읽기까지 기다릴 ms. 한동안 조용했으면 거의 바로(같은 순간의 알림만 묶는다),
/// 방금 읽었으면(복사 중처럼 알림이 이어지면) 조금 모아서
fn notify_delay(since_last_read: Option<std::time::Duration>) -> u32 {
    match since_last_read {
        Some(d) if d.as_millis() < 300 => 250,
        _ => 30,
    }
}

/// 이름 상자에 넣지 않는 문자
/// 휠 한 칸에 움직일 줄 수 (마우스 설정의 "한 번에 스크롤할 줄 수", 한 화면씩이면 10줄)
fn wheel_lines() -> f32 {
    let mut n = 3u32;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut n as *mut u32 as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    match n {
        0 => 3.0,
        u32::MAX => 10.0,
        n => n.min(20) as f32,
    }
}

/// 다시 열 수 있게 기억하는 닫은 탭 수
const CLOSED_TABS_KEEP: usize = 20;

/// 한꺼번에 열 때 묻는 파일 수
const OPEN_ASK_OVER: usize = 15;

/// 백그라운드에서 폴더를 읽고 결과를 창 메시지로 보낸다. 개별 아이콘은 목록을 먼저 보낸 뒤 채운다
fn spawn_listing(hwnd: HWND, tab: u64, generation: u64, loc: Location) {
    let owner = shell::SendHwnd(hwnd);
    std::thread::spawn(move || {
        let _com = shell::ComInit::sta();
        // 압축 파일 안은 셸(압축 폴더)로 읽는다
        let archive = loc.dir().and_then(crate::archive::archive_of);
        let result = match (&loc, &archive) {
            (Location::Computer, _) => Ok(list_computer()),
            // 시작 화면은 읽을 것이 없다 (즐겨찾기·최근 위치·드라이브는 앱이 이미 들고 있다)
            (Location::Start, _) => Ok(Vec::new()),
            (Location::Dir(d), Some(a)) => crate::archive::list(d, a),
            (Location::Dir(d), None) => list_dir(d),
        };
        let special: Vec<(u32, String)> = match (&result, &loc) {
            (Ok(entries), Location::Dir(d)) if archive.is_none() => entries
                .iter()
                .enumerate()
                .filter(|(_, e)| needs_own_icon(e))
                .map(|(i, e)| (i as u32, util::join(d, &e.name_string())))
                .collect(),
            _ => Vec::new(),
        };
        let net = match (&result, &loc) {
            (Err(_), Location::Dir(d)) if !is_local_path(d) => crate::listing::net_fix(d, crate::listing::last_list_error()),
            _ => None,
        };
        let gone = match (&result, &loc) {
            (Err(_), Location::Dir(d)) if archive.is_none() => !shell::exists(d) && util::parent(d).is_some_and(|p| shell::is_dir(&p)),
            _ => false,
        };
        let archive = archive.is_some();
        shell::post_box(owner.get(), WM_APP_LISTED, Box::new(Listed { tab, generation, result, gone, net, archive }));
        if !special.is_empty() {
            let icons = special.into_iter().map(|(i, p)| (i, shell::icon_for_path(&p))).collect();
            shell::post_box(owner.get(), WM_APP_ICONS, Box::new(IconsReady { tab, generation, icons }));
        }
    });
}

/// 트리 보기에서 펼친 폴더 dir을 뒤에서 읽는다 (#150). 실행 파일·바로 가기처럼 제 아이콘이 있는 항목은 여기서 아이콘까지 구한다
fn spawn_child_listing(hwnd: HWND, tab: u64, dir: String) {
    shell::spawn_post(hwnd, crate::WM_APP_CHILDREN, true, move || {
        let result = list_dir(&dir).map(|mut entries| {
            for e in entries.iter_mut().filter(|e| needs_own_icon(e)) {
                e.icon = shell::icon_for_path(&util::join(&dir, &e.name_string()));
            }
            entries
        });
        Some(ChildListed { tab, dir, result })
    });
}

unsafe fn create_edit(parent: HWND, id: i32) -> HWND {
    unsafe {
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            PCWSTR::null(),
            WS_CHILD | WS_CLIPSIBLINGS | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(id as isize as *mut c_void)),
            None,
            None,
        )
        .unwrap_or_default();
        let _ = SetWindowSubclass(h, Some(edit_proc), id as usize, 0);
        h
    }
}

/// 입력 상자 글꼴. family가 비어 있으면 맑은 고딕
fn make_edit_font(dpi: f32, family: &str) -> HFONT {
    // 기본은 화면과 같은 맑은 고딕 (gfx::ui_family)
    let face = HSTRING::from(if family.is_empty() { "Malgun Gothic" } else { family });
    unsafe {
        CreateFontW(
            // 목록의 파일 이름(Name)과 같은 크기
            -((14.0 * dpi / 96.0).round() as i32),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            &face,
        )
    }
}

impl App {
    pub fn new(hwnd: HWND, sess: Option<session::Session>) -> windows::core::Result<App> {
        // 설정 파일이 없으면(새로 설치) #186의 기본값으로 연다
        let look = session::look_or_first_run(sess.as_ref());
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 * look.zoom as f32 / 100.0;
        let gfx = Gfx::new(dpi, shell::system_imagelist(), &look.font)?;
        let mut next_id = 1u64;
        let saved = sess.as_ref().map_or(&[][..], |s| s.panes.as_slice());
        let mut panes = restore_panes(saved, &[], &look, || {
            let id = next_id;
            next_id += 1;
            id
        });
        // 처음 쓰면 한 칸에 시작 화면: 어디로 갈지와 무엇을 할 수 있는지(기능 카드)가 먼저 보인다
        if sess.is_none() {
            panes[0].tabs[0].loc = Location::Start;
        }
        let layout = sess.as_ref().map(|s| Layout::ALL[(s.layout as usize).min(4)]).unwrap_or(Layout::One);
        // 처음 쓰면(세션 없음) 작업 공간 패널을 고정해 둔다. 예전 세션의 바로가기·즐겨찾기 패널도 이 패널로 연다
        let (side_pinned, side_w) = match &sess {
            Some(s) => (Panel::from_key(&s.side), s.side_w),
            None => (Some(Panel::Main), session::SIDE_W_DEFAULT),
        };
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let (filter_edit, rename_edit, addr_edit, search_edit) =
            unsafe { (create_edit(hwnd, ID_FILTER), create_edit(hwnd, ID_RENAME), create_edit(hwnd, ID_ADDR), create_edit(hwnd, ID_SEARCH)) };
        let cmd_edit = unsafe { create_edit(hwnd, ID_CMD) };
        let preview_host = sakadu::win::create_host(hwnd);
        // 강조 색은 지금 작업 공간의 색을 따른다 (정하지 않았으면 설정의 강조 색)
        let workspaces = crate::workspaces::load();
        let accent = workspaces.current().map(|w| w.color.clone()).filter(|c| !c.is_empty()).unwrap_or_else(|| look.accent.clone());
        let mut app = App {
            hwnd,
            gfx,
            theme: crate::theme::resolve(&look.theme, &accent),
            panes,
            layout,
            split: sess.as_ref().map(|s| (s.split.0.clamp(0.15, 0.85), s.split.1.clamp(0.15, 0.85))).unwrap_or((0.5, 0.5)),
            active: sess.as_ref().map(|s| s.active.min(layout.count() - 1)).unwrap_or(0),
            show_hidden: sess.as_ref().is_some_and(|s| s.show_hidden),
            w: rc.right as f32 * 96.0 / dpi,
            h: rc.bottom as f32 * 96.0 / dpi,
            hover: Hit::None,
            drag: Drag::None,
            tracking: false,
            nc_tracking: false,
            window_menu_closed: None,
            caption_pressed: None,
            window_active: true,
            filter_edit,
            rename_edit,
            addr_edit,
            edit_mode: EditMode::None,
            rename: None,
            edit_font: HFONT::default(),
            pending: Vec::new(),
            watches: [const { None }; shell::WATCH_SLOTS],
            tree_pending: Default::default(),
            watch_retry: [false; 4],
            drop_hover: None,
            drop_zone: None,
            next_id,
            types: FileTypes::default(),
            favs: crate::favorites::load(),
            view_menu: None,
            fav_focus: false,
            fav_sel: 0,
            top_sel: None,
            side_kb_seen: false,
            side_scroll: 0.0,
            side_scroll_memo: [0.0; Panel::ALL.len()],
            side_pinned,
            links_folded: sess.as_ref().is_some_and(|s| s.folded.iter().any(|f| f == link_side::FOLD_KEY)),
            side_peek: None,
            side_w,
            bar_arm: None,
            peek_leaving: false,
            menu_open: false,
            side_drop: None,
            places: sidebar::Places::default(),
            places_busy: false,
            places_again: false,
            tree: side_tree::Tree::default(),
            tree_rows: Vec::new(),
            tree_followed: None,
            tree_reveal: None,
            swallow_dbl: false,
            jumped: None,
            pal_close_on_up: false,
            filter_placed: Cell::new((0, 0, 0, 0)),
            find_open: None,
            fav_flash: None,
            search_edit,
            cmd_edit,
            cmd: None,
            cmd_at: None,
            pal_focus: false,
            pal_here: false,
            side_before_search: None,
            pal_results: Vec::new(),
            pal_repeated: Vec::new(),
            pal_sel: 0,
            pal_picked: Vec::new(),
            pal_anchor: 0,
            pal_scroll: 0.0,
            pal_status: PalStatus::Idle,
            pal_meta: HashMap::new(),
            pal_meta_fresh: HashSet::new(),
            pal_meta_busy: false,
            pal_meta_round: 0,
            pal_seq: 0,
            pal_gate: PalGate::default(),
            undo: Vec::new(),
            moving: Moving::default(),
            clip_jobs: 0,
            paste_after_clip: None,
            hotkey: None,
            look,
            date_w: RefCell::new(None),
            keys: crate::keys::Keymap::load(),
            thumb_wanted: HashSet::new(),
            thumb_failed: HashSet::new(),
            preview: sess.as_ref().is_some_and(|s| s.preview).then(Preview::new),
            quick: None,
            list_missing: Vec::new(),
            quick_missing: Vec::new(),
            card: preview_card::Card::new(),
            gif: None,
            press_on_card: false,
            auto_card: session::auto_card_or_first_run(sess.as_ref()),
            preview_host,
            window_icons: Default::default(),
            tray: None,
            stale: [false; 4],
            side_flow: Default::default(),
            tab_flows: Vec::new(),
            rail_flow: Default::default(),
            ws_panes: HashMap::new(),
            notify_pending: [false; 4],
            notify_read: [None; 4],
            reload_held: Vec::new(),
            packing: None,
            marquee_base: Vec::new(),
            marquee_area: 0,
            new_tab_home: sess.as_ref().map_or_else(|| session::NEW_TAB_START.to_string(), |s| s.new_tab.clone()),
            recent: sess.as_ref().map(|s| s.recent.clone()).unwrap_or_default(),
            start_keys: false,
            workspaces,
            side_anim: None,
            toast_undo: None,
            toast_scope: Vec::new(),
            scope_busy: Vec::new(),
            update: update_ui::UpdateState::load(),
            undo_rev: 0,
            wheel: None,
            net_cache: HashMap::new(),
            tip_at: None,
            toast_at: None,
            view_menu_at: None,
            carousel_at: None,
            carousel_from: 0.0,
            ws_restore: false,
            ws_icons: HashMap::new(),
            closed_tabs: Vec::new(),
            tab_pick: tabs::TabPick::default(),
            menu_watch: None,
            probes: Vec::new(),
            probe_next: 0,
            probe_seq: [0; 4],
            probe_shown: None,
            wheel_lines: wheel_lines(),
            key_repeat: false,
            tip_shown: false,
            settings: None,
            folders: crate::folders::Folders::start(),
            tops: sakadu::tops::Tops::load(),
            menus: sakadu::menus::Menus::load(),
            pal_outside: None,
            spaces: sakadu::spaces::Spaces::load(),
            space_naming: None,
            space_marks: Default::default(),
            tip_next: None,
            quick_from_tip: false,
        };
        set_cue(filter_edit, "이 폴더에서 찾기");
        set_cue(search_edit, "파일·폴더 이름");
        set_cue(cmd_edit, "폴더·탭·명령 이름");
        app.apply_edit_font();
        app.apply_window_theme();
        app.load_ws_icons();
        app.refresh_places();
        // 지난번 검색어·범위와 미리 보기에 고정해 둔 파일
        if let Some(s) = &sess {
            app.set_search_text(&s.query);
            app.pal_here = s.scope_here;
            app.preview_restore_pin(s.pin.as_deref(), s.pin_id);
        }
        app.ws_restore = app.workspaces.current.is_some() && sess.as_ref().and_then(|s| s.ws.as_deref()) != app.workspaces.current_name();
        Ok(app)
    }

    /// 메인 창을 표시한 뒤에 할 초기화: 자동 완성, 드롭 대상, 첫 목록 불러오기, 변경 알림
    pub fn init(&mut self) {
        self.restore_workspace_if_needed();
        self.ensure_workspace();
        self.tips_infer();
        set_timer(self.hwnd, TIMER_DATES, 60_000);
        unsafe {
            let _ = SHAutoComplete(self.addr_edit, SHACF_FILESYS_DIRS | SHACF_AUTOSUGGEST_FORCE_ON | SHACF_AUTOAPPEND_FORCE_OFF);
            let target: IDropTarget = crate::droptarget::DropTarget::new(self.hwnd).into();
            let r = RegisterDragDrop(self.hwnd, &target);
            crate::diag::log(|| format!("RegisterDragDrop -> {r:?}, elevated={}", IsUserAnAdmin().as_bool()));
        }
        // 검색 서비스에 상태를 한 번 물어, 이 계정이 볼 수 있는 폴더 판정을 미리 채우게 한다 (로그인 직후 첫 검색이 느리지 않게)
        std::thread::spawn(|| {
            let _ = crate::service::status();
        });
        self.register_global_hotkey();
        self.update_start();
        for p in 0..self.layout.count() {
            self.load(p, false);
        }
        self.sync_watches();
        let filter = self.panes[self.active].tab().filter.clone();
        self.set_filter_edit_text(&filter);
        self.layout_edits();
        self.update_title();
        // 지난번에 검색 패널을 열어 둔 채 끝냈으면 서비스 상태부터 확인하고, 남은 검색어로 다시 찾는다
        self.pal_check_status();
        if self.pal_shown() && !edit_text(self.search_edit).trim().is_empty() {
            self.pal_run_query();
        }
    }

    /// 어디서든 검색(전역 단축키)을 등록한다. 설정에서 정한 키가 없으면 비어 있는 첫 후보를 쓴다.
    /// 정한 키를 다른 프로그램이 쓰고 있으면 false
    pub(super) fn register_global_hotkey(&mut self) -> bool {
        // 시험용으로 따로 띄운 창은 사용자가 쓰는 Sakadu의 단축키를 가져가지 않는다
        if crate::isolated() {
            self.hotkey = None;
            return false;
        }
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_SEARCH);
            let mods = |c: crate::keys::Combo| {
                let mut m = MOD_NOREPEAT;
                if c.ctrl {
                    m |= MOD_CONTROL;
                }
                if c.shift {
                    m |= MOD_SHIFT;
                }
                if c.alt {
                    m |= MOD_ALT;
                }
                m
            };
            self.hotkey = match self.keys.global {
                Some(c) => RegisterHotKey(Some(self.hwnd), HOTKEY_SEARCH, mods(c), c.vk as u32).is_ok().then(|| c.label()),
                None => {
                    let candidates = [
                        (MOD_CONTROL | MOD_ALT, VK_SPACE.0 as u32, "Ctrl+Alt+Space"),
                        (MOD_WIN | MOD_SHIFT, b'F' as u32, "Win+Shift+F"),
                        (MOD_CONTROL | MOD_ALT, b'F' as u32, "Ctrl+Alt+F"),
                    ];
                    // Sakadu 안 단축키로 정해 둔 키는 고르지 않는다 (어디서든 키가 먼저 가로채 그 동작을 키로 부를 수 없게 된다)
                    let taken = |m: HOT_KEY_MODIFIERS, vk: u32| {
                        let c = crate::keys::Combo { ctrl: m.contains(MOD_CONTROL), shift: m.contains(MOD_SHIFT), alt: m.contains(MOD_ALT), cmd: false, vk: vk as u16 };
                        !m.contains(MOD_WIN) && self.keys.find(c).is_some()
                    };
                    candidates
                        .iter()
                        .filter(|(m, vk, _)| !taken(*m, *vk))
                        .find(|(m, vk, _)| RegisterHotKey(Some(self.hwnd), HOTKEY_SEARCH, *m | MOD_NOREPEAT, *vk).is_ok())
                        .map(|c| c.2.to_string())
                }
            };
        }
        crate::diag::log(|| format!("hotkey -> {:?}", self.hotkey));
        let tip = self.tray_tip();
        if let Some(t) = &mut self.tray {
            t.update(false, &tip);
        }
        self.hotkey.is_some()
    }

    pub fn focus(&self) {
        unsafe {
            // 비활성 창에 SetFocus를 하면 창이 활성화돼 다른 앱에서 포커스를 빼앗는다.
            // 나중에 창이 활성화되면 WM_SETFOCUS에서 다시 불린다
            if GetActiveWindow() != self.hwnd {
                return;
            }
            let _ = SetFocus(Some(self.focus_target()));
        }
    }

    fn focus_target(&self) -> HWND {
        // 설정 창에서는 글자가 필터 상자로 들어가지 않게 메인 창이 키를 받는다. 링크 이름을 고치는 동안만 입력 상자가 받는다
        if self.settings.is_some() {
            return if matches!(self.edit_mode, EditMode::LinkTitle(_)) { self.rename_edit } else { self.hwnd };
        }
        if self.cmd.is_some() {
            return self.cmd_edit;
        }
        match self.edit_mode {
            EditMode::Address(_) => self.addr_edit,
            EditMode::Rename(_) | EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::LinkRename(_) | EditMode::SpaceName(..) | EditMode::LinkTitle(_) | EditMode::WorkspaceRename => self.rename_edit,
            EditMode::None if self.pal_focus && self.pal_shown() => self.search_edit,
            // 즐겨찾기에 키보드가 있으면 메인 창이 키를 받는다 (필터 상자에 커서가 깜박이지 않게)
            EditMode::None if self.fav_focus => self.hwnd,
            EditMode::None => self.filter_edit,
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn next_tab_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn scale(&self) -> f32 {
        self.gfx.dpi / 96.0
    }

    fn dip(&self, lp: LPARAM) -> (f32, f32) {
        let x = loword(lp.0 as usize) as i16 as f32;
        let y = hiword(lp.0 as usize) as i16 as f32;
        (x / self.scale(), y / self.scale())
    }

    /// 화면 좌표(픽셀)를 창 안 논리 좌표(DIP)로
    fn screen_dip(&self, mut pt: POINT) -> (f32, f32) {
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        (pt.x as f32 / self.scale(), pt.y as f32 / self.scale())
    }

    /// lParam에 담긴 화면 좌표(휠 메시지 등)를 DIP로
    fn screen_dip_lp(&self, lp: LPARAM) -> (f32, f32) {
        self.screen_dip(sakadu::win::point_of(lp))
    }

    /// 마우스 커서 자리의 DIP. 커서 위치를 읽지 못하면 None
    fn cursor_dip(&self) -> Option<(f32, f32)> {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) }.ok()?;
        Some(self.screen_dip(pt))
    }

    /// 커서가 이 창 위에 있을 때만 그 자리의 DIP (겹친 다른 창 위면 None: 그 아래 좌표를 우리 것으로 착각하지 않게)
    fn cursor_dip_over_me(&self) -> Option<(f32, f32)> {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() || unsafe { WindowFromPoint(pt) } != self.hwnd {
            return None;
        }
        Some(self.screen_dip(pt))
    }

    fn to_screen(&self, x: f32, y: f32) -> POINT {
        let mut pt = POINT { x: (x * self.scale()) as i32, y: (y * self.scale()) as i32 };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        pt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_keeps_the_empty_tab_defaults_and_clamps_saved_values() {
        let mut saved = vec![session::PaneState { tabs: vec![], active: 9, cols: [1.0, 200.0, 900.0], sort_key: 0, sort_desc: false, view: 0 }; 4];
        saved[2].tabs = vec!["::computer".into(), "::start".into()];
        let mut ids = 1..;
        let start = restore_panes(&saved, &[], &session::Look::default(), || ids.next().unwrap());
        assert_eq!(start[0].tab().loc, Location::Computer);
        assert_eq!(start[2].active, 1);
        assert_eq!(start[2].tab().id, 4);
        assert_eq!(start[2].cols, [60.0, 200.0, 400.0]);
        let switched = restore_panes(&saved, &start, &session::Look::default(), || ids.next().unwrap());
        // 저장된 칸도 이어받을 칸도 없으면 설정의 기본 보기로 연다 (#177)
        let look = session::Look { def_sort: Arrange { key: OrderKey::Size, desc: true, group: GroupKey::Type }, def_view: ViewMode::Tree, ..session::Look::default() };
        let fresh = restore_panes(&saved[..1], &[], &look, || ids.next().unwrap());
        assert_eq!((fresh[0].sort, fresh[0].view), (Arrange::default(), ViewMode::Details), "a saved pane keeps its own view");
        assert!(fresh[1..].iter().all(|p| (p.sort, p.view) == (look.def_sort, look.def_view)), "new panes use the default view");
        assert_eq!(switched[0].tab().loc, Location::Start);
        assert_eq!(switched[0].tab().id, 6);
    }

    #[test]
    fn icons_use_the_same_type_for_entries_and_paths() {
        let mut types = FileTypes {
            folder: Some(("폴더".into(), 1)),
            files: HashMap::from([("".into(), ("파일".into(), 2)), ("jpg".into(), ("사진".into(), 3))]),
        };
        for (name, kind, icon) in [("a.jpg", Kind::Dir, 1), ("a", Kind::File, 2), ("a.JPG", Kind::File, 3)] {
            let e = Entry::from_str(name, kind);
            assert_eq!(types.for_entry(&e).1, icon);
            assert_eq!(types.for_path(&format!("C:\\a.b\\{name}"), e.is_dir()).1, icon);
        }
    }

    /// 말풍선은 "이름 (단축키)"의 단축키만 키캡으로 떼고, 폴더 이름의 괄호나 경로는 그대로 둔다
    #[test]
    fn tip_splits_only_shortcuts() {
        assert_eq!(split_tip_key("새 폴더 (Ctrl+Shift+N)"), ("새 폴더", Some("Ctrl+Shift+N")));
        assert_eq!(split_tip_key("이름 바꾸기 (F2)"), ("이름 바꾸기", Some("F2")));
        assert_eq!(split_tip_key("뒤로 (Alt+←)"), ("뒤로", Some("Alt+←")));
        assert_eq!(split_tip_key("사진 (2024)"), ("사진 (2024)", None));
        assert_eq!(split_tip_key("C:\\자료\\보고서 (Ctrl+1)"), ("C:\\자료\\보고서 (Ctrl+1)", None));
        assert_eq!(split_tip_key("검색 (Ctrl+F) · 다른 앱에서는 Win+Alt+F"), ("검색 (Ctrl+F) · 다른 앱에서는 Win+Alt+F", None));
        assert_eq!(split_tip_key("설정"), ("설정", None));
    }

    /// 회귀: 이동 작업이 겹쳐도 먼저 끝난 작업이 다른 작업의 '옮기는 중' 표시를 지우지 않는다
    #[test]
    fn overlapping_moves_keep_each_other_busy() {
        let (a, b) = (vec!["C:\\s\\a.txt".to_string()], vec!["C:\\s\\b.txt".to_string()]);
        let mut m = Moving::default();
        let ida = m.begin(&a);
        let idb = m.begin(&b);
        m.end(ida);
        assert!(!m.busy(&a), "A finished");
        assert!(m.busy(&b), "B still moving");
        assert!(m.busy(&["c:\\S\\B.TXT".to_string(), "C:\\s\\c.txt".to_string()]), "any overlapping file counts");
        m.end(idb);
        assert!(!m.busy(&b));
    }

}
