//! 작업 공간 레일(기본은 창 왼쪽, 화면 설정에서 오른쪽·위·아래로 옮긴다)과 그 옆에 여는 패널.
//! 화면 설정에서 작업 공간 표시를 드롭박스로 바꾸면 레일 띠가 없고, 패널 머리의 단추와 메뉴로 공간을 고른다 (`ws_view`, ws_drop.rs).
//! 레일 띠는 `rail` 한 곳에서 정해 그리기·누르기·끌어 놓기·말풍선이 같이 쓰고, 패널·칸·미리 보기는 띠를 뺀 나머지(`body`)를 쓴다.
//! 패널은 레일이 오른쪽이면 나머지의 오른쪽 끝에, 아니면 왼쪽 끝에 열린다.
//! 레일에는 작업 공간마다 아이콘(공간 색, 고른 아이콘. 고르지 않았으면 가방)이 있고, 그 아래 새 공간(+)이 있다 (자리와 그리기는 공통 코드 ui::rail). 설정은 창 왼쪽 위의 앱 아이콘이다 (caption.rs).
//! 패널은 한 번에 하나만 연다: 작업 공간 패널(이 공간에 고정한 것, 가는 선 아래 '모든 공간' = 내 PC와 즐겨찾기)과 검색 패널(palette.rs).
//! 두 묶음은 이름을 적지 않고 가는 선과 간격으로만 가른다 (#125).
//! 검색 패널은 늘 고정으로만 열린다 (떠 있다가 닫히면 입력 중인 검색이 사라지니까).
//! 지금 공간 아이콘에 잠깐 머무르면 패널이 칸 위에 떠서 열리고(마우스가 떠나거나 위치를 고르면 닫힘), 그 아이콘을 누르거나 패널의 핀을 누르면
//! 고정돼 칸을 밀어내며 오른쪽 가장자리를 끌어 너비를 바꿀 수 있다. 다른 공간 아이콘을 누르면 그 공간으로 바꾼다.
//! 패널 가운데 목록의 줄 배치는 `side_slots` 한 곳에서 정해 그리기·누르기·끌어 놓기가 같이 쓴다.
//! 즐겨찾기와 고정한 것의 동작(열기·추가·이름·그룹·키보드·끌어서 옮기기)은 fav_ui.rs, 작업 공간을 바꾸고 만드는 것은 workspace_ui.rs, 레일의 자리·그리기·누르기는 ws_rail.rs

use super::side_flow::{DropPlan, DropTo};
use super::side_tree::{self, Twisty};
use super::*;
use crate::favorites::Row;
use sakadu::ui::rail::RailSide;
use sakadu::ui::ws_switch::WsView;
use sakadu::ui::side_flow::{group_span, paint_drag_card, paint_drop_area, paint_group_plate};
use sakadu::ui::start::{drive_used, paint_gauge};
use sakadu::ui::{SIDE_HEADER_H, SIDE_LABEL_H, SIDE_SECTION_GAP, side_common_top, side_row_bg};

pub(super) use sakadu::ui::{BAR_W, SIDE_ROW_H, draw_pin, hover_fill, seg_on, seg_track, well};
/// 패널 접기 (Segoe 아이콘 글꼴의 OpenPane: 왼쪽으로 밀어 넣는 화살표). 오른쪽에 열린 패널은 거울상(ClosePane)
const G_COLLAPSE: u16 = 0xE8A0;
const G_COLLAPSE_RIGHT: u16 = 0xE89F;
const ROW_L: f32 = SP_S;
/// 줄 안: 왼쪽 여백 → 16px 아이콘 → 간격 → 이름
const ROW_PAD: f32 = sakadu::ui::SIDE_ROW_PAD;
/// 늘 보이는 드라이브 줄의 용량 막대 (오른쪽 끝)
const PLACE_GAUGE_W: f32 = sakadu::ui::SIDE_GAUGE_W;
const PLACE_GAUGE_H: f32 = sakadu::ui::SIDE_GAUGE_H;
const LABEL_L: f32 = SIDE_LABEL_L;
/// 이름 바꾸기 상자: 줄(28)보다 위아래로 3씩 작다. 4면 13px 글자가 입력 상자 안에서 위아래가 빠듯하다 (단계 밖 값)
const EDIT_INSET_Y: f32 = 3.0;
/// 작은 단추 (머리 줄의 접기)
pub(super) const MINI: f32 = 24.0;
/// 패널 머리에서 작업 공간 이름이 놓이는 줄의 높이
const TITLE_H: f32 = 28.0;
/// 고정한 것이 없을 때의 안내 자리
const HINT_H: f32 = sakadu::ui::SIDE_HINT_H;
/// 고정 목록과 '모든 공간' 사이의 구분 줄 (글자는 없다)
const DIVIDER_H: f32 = sakadu::ui::SIDE_DIVIDER_H;
/// 아이콘에 머무른 뒤 패널이 떠서 열리기까지
const HOVER_OPEN_MS: u32 = 300;
/// 떠 있는 패널 밖으로 나간 뒤 닫히기까지
const PEEK_CLOSE_MS: u32 = 400;
pub(super) const TIMER_BAR_HOVER: usize = 46;
pub(super) const TIMER_SIDE_CLOSE: usize = 47;
/// 패널이 열릴 때 펼쳐지는 움직임 (Windows에서 애니메이션을 끄면 하지 않는다)
pub(super) const TIMER_SIDE_ANIM: usize = 48;
const SIDE_ANIM_SECS: f32 = 0.18;
const G_TWIST_OPEN: u16 = 0xE70D;
const G_TWIST_CLOSED: u16 = 0xE76C;
/// Link 구역의 머리글 (#168)
const LINK_HEAD: &str = "링크";

/// 레일 옆에 여는 패널
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    /// 작업 공간 패널: 이 공간에 고정한 것과 '모든 공간'
    Main,
    Search,
}

impl Panel {
    pub const ALL: [Panel; 2] = [Panel::Main, Panel::Search];

    /// 세션에 저장하는 이름
    pub fn key(self) -> &'static str {
        match self {
            Panel::Main => "main",
            Panel::Search => "search",
        }
    }

    /// 예전 세션의 "places"(바로가기)와 "favorites"(즐겨찾기)는 지금의 작업 공간 패널로 연다
    pub fn from_key(key: &str) -> Option<Panel> {
        match key {
            "main" | "places" | "favorites" => Some(Panel::Main),
            "search" => Some(Panel::Search),
            _ => None,
        }
    }
}

/// 패널 안에서 누를 수 있는 것
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    /// 이 공간에 고정한 것 (지금 작업 공간의 pins 번호)
    Pin(usize),
    /// 고정한 것이 없을 때의 안내 자리. 끌어 놓을 때는 고정 목록 쪽 (놓으면 이 공간에 고정)
    PinEmpty,
    /// 고정한 것과 '모든 공간' 사이의 구분 줄 (가는 선뿐이고 누를 것은 없다. 끌어 놓을 때 두 쪽을 가르는 경계다)
    CommonHead,
    Fav(Row),
    /// 끌어 놓을 때의 '모든 공간' 쪽 (놓으면 즐겨찾기에 넣는다)
    FavEmpty,
    Computer,
    /// 내 PC 아래에 늘 보이는 곳 (설정에서 고른 사용자 폴더·드라이브, side_places 번호) (#96)
    Place(usize),
    /// 내 PC·늘 보이는 곳 아래에 펼친 폴더 트리의 줄 (tree_rows 번호) (#149)
    Tree(usize),
    /// Link 구역의 머리글 (누르면 접고 펼친다) (#168)
    LinkHead,
    /// 그 머리글 오른쪽 끝의 +: 새 Link 만들기 (목록의 자리는 머리글과 같다)
    LinkAdd,
    /// Link 하나 (spaces 번호): 누르면 Link 폴더를 연다. 파일을 놓으면 Link 폴더로
    Link(usize),
}

/// 가운데 목록의 한 자리 (스크롤 전, 목록 맨 위·왼쪽이 0인 좌표)
#[derive(Clone, Copy)]
pub(super) enum Slot {
    Item(Side),
}

/// 드라이브 한 개
#[derive(Clone)]
pub(super) struct Drive {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) icon: i32,
    pub(super) free: u64,
    pub(super) total: u64,
}

/// 뒤에서 읽어 오는 "내 PC"·드라이브 목록
pub struct Places {
    /// 시스템 이미지 목록의 "내 PC" 아이콘. 읽기 전이나 없으면 -1 (글리프로 대신)
    pub(super) computer_icon: i32,
    pub(super) drives: Vec<Drive>,
    /// 내 PC의 주요 사용자 폴더와 그 설정 이름 (용량은 0)
    pub(super) known: Vec<(&'static str, Drive)>,
}

impl Places {
    fn visible(&self, selected: &[String]) -> Vec<&Drive> {
        let on = |key: &str| selected.iter().any(|k| k.eq_ignore_ascii_case(key));
        let known = self.known.iter().filter(|(k, _)| on(k)).map(|(_, d)| d);
        known.chain(self.drives.iter().filter(|d| on(&d.path))).collect()
    }
}

fn current_pins(workspaces: &crate::workspaces::Workspaces) -> &[crate::favorites::Favorite] {
    workspaces.current().map_or(&[], |w| w.pins.as_slice())
}

impl Default for Places {
    fn default() -> Places {
        Places { computer_icon: -1, drives: Vec::new(), known: Vec::new() }
    }
}

/// 드라이브 목록을 뒤에서 읽어 WM_APP_PLACES로 보낸다 (네트워크·광 드라이브가 느릴 수 있어 UI 스레드에서 읽지 않는다)
pub(super) fn spawn_places(hwnd: HWND) {
    shell::spawn_post(hwnd, crate::WM_APP_PLACES, true, move || {
        let drive = |e: crate::listing::Entry| Drive { name: e.name_string(), path: e.target.as_deref().unwrap_or_default().to_string(), icon: e.icon, free: e.free, total: e.size };
        let drives = shell::list_drives().into_iter().map(drive).collect();
        let known = shell::known_places().into_iter().map(|(k, e)| (k, drive(e))).collect();
        Some(Places { computer_icon: shell::computer_icon(), drives, known })
    });
}

/// Windows 설정의 "애니메이션 효과"가 켜져 있는지 (끄면 움직임 없이 바로 보인다)
pub(super) fn motion_on() -> bool {
    let mut on = BOOL(1);
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut BOOL as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    read.is_err() || on.as_bool()
}

impl App {
    // ---------- 상태 ----------

    /// 지금 보이는 패널: 떠 있는 것이 있으면 그것, 아니면 고정한 것
    pub(super) fn side_panel(&self) -> Option<Panel> {
        self.side_peek.or(self.side_pinned)
    }

    /// 패널이 칸 위에 떠 있는가 (고정한 패널 위에 다른 패널이 떠 있는 경우 포함)
    pub(super) fn side_floating(&self) -> bool {
        self.side_peek.is_some_and(|p| Some(p) != self.side_pinned)
    }

    /// 작업 공간을 보이는 방식 (화면 설정): 아이콘 나열(레일, ws_rail.rs), 드롭박스(ws_drop.rs), 회전판(ws_carousel.rs).
    /// 방식에 따라 갈리는 곳은 이 파일의 body·side_on_right·bar_hit·paint_bar·ws_strip_contains·on_space_button과
    /// 패널 머리(paint_side_panel, sidebar_hit), 이름 입력 상자 자리(workspace_rename_rect), 도구 막대의 왼쪽 끝(toolbar_spec)뿐이다
    pub(super) fn ws_view(&self) -> WsView {
        WsView::from_key(&self.look.spaces)
    }

    /// 도구 막대 아래 전부: 레일 띠와 그 나머지가 나눠 쓴다 (도구 막대 줄의 앱 아이콘·창 단추·창을 끄는 자리는 건드리지 않는다)
    pub(super) fn below_toolbar(&self) -> R {
        R::new(0.0, WORKBAR_H, self.w, self.h.max(WORKBAR_H))
    }

    /// 레일 띠를 뺀 나머지: 패널·칸·미리 보기가 놓이는 곳
    pub(super) fn body(&self) -> R {
        match self.ws_view() {
            WsView::Rail => self.rail_side().rest(self.below_toolbar()),
            // 드롭박스형·회전판형에는 레일 띠가 없다
            WsView::Dropdown | WsView::Carousel => self.below_toolbar(),
        }
    }

    /// 패널이 나머지의 오른쪽 끝에 열리는가 (레일이 오른쪽일 때: 패널은 레일 옆에서 열린다)
    pub(super) fn side_on_right(&self) -> bool {
        self.ws_view() == WsView::Rail && self.rail_side() == RailSide::Right
    }

    /// 고정한 패널이 칸에서 가져가는 폭 (right: 오른쪽 끝에서 가져가는 폭을 물으면 true)
    fn pinned_w(&self, right: bool) -> f32 {
        if self.side_pinned.is_some() && self.side_on_right() == right { self.side_w_shown() } else { 0.0 }
    }

    /// 칸 영역의 왼쪽 끝: 레일(왼쪽에 있으면) 오른쪽, 왼쪽에 고정한 패널이 있으면 그 오른쪽
    pub(super) fn panes_left(&self) -> f32 {
        self.body().l + MARGIN + self.pinned_w(false)
    }

    /// 칸 영역과 미리 보기가 쓰는 오른쪽 끝: 레일(오른쪽에 있으면) 왼쪽, 오른쪽에 고정한 패널이 있으면 그 왼쪽
    pub(super) fn panes_right(&self) -> f32 {
        self.body().r - MARGIN - self.pinned_w(true)
    }

    /// 창이 좁을 때 패널이 차지할 수 있는 가장 넓은 너비: 패널 오른쪽에서 시작하는 도구 막대에 단추와 폴더 이름(48) 자리가 남게
    pub(super) fn side_w_max(&self) -> f32 {
        // 패널 자리(panes_left)가 이 값에 달려 있으므로 왼쪽 끝은 묻지 않는다
        let spec = self.toolbar_spec_at(0.0);
        (spec.right - BAR_W - MARGIN - toolbar_need(&spec) - 48.0).clamp(session::SIDE_W_RANGE.0, session::SIDE_W_RANGE.1)
    }

    /// 지금 창에서 실제로 보이는 패널 너비 (저장한 너비는 그대로 두고, 창이 좁으면 줄여 보인다)
    fn side_w_shown(&self) -> f32 {
        self.side_w.min(self.side_w_max())
    }

    // ---------- 배치 ----------

    /// 도구 막대의 검색 단추 (누르면 검색 패널)
    pub(super) fn search_button(&self) -> R {
        self.toolbar().search
    }

    /// 패널 밖에서 작업 공간 표시가 쓰는 자리 위인가: 레일 띠, 드롭박스형은 접힌 단추 (떠 있는 패널을 닫지 않을 곳)
    fn ws_strip_contains(&self, x: f32, y: f32) -> bool {
        match self.ws_view() {
            WsView::Rail => self.rail().rect.contains(x, y),
            WsView::Dropdown | WsView::Carousel => self.drop_compact_rect().is_some_and(|r| r.contains(x, y)),
        }
    }

    /// 지금 공간을 나타내는 단추인가 (레일의 지금 공간 아이콘, 드롭박스형의 접힌 단추):
    /// 머무르면 패널이 뜨고, 누르면 패널을 여닫고, 파일을 끌어 놓으면 이 공간에 고정한다
    pub(super) fn on_space_button(&self, hit: Hit) -> bool {
        match hit {
            Hit::Rail(i) => Some(i) == self.workspaces.current,
            Hit::WsCompact => true,
            _ => false,
        }
    }

    /// 지금 작업 공간에 고정한 것
    pub(super) fn pins(&self) -> &[crate::favorites::Favorite] {
        current_pins(&self.workspaces)
    }

    /// 패널 자리 (떠 있을 때도 같은 자리에 칸 위로 뜬다): 레일을 뺀 나머지의 왼쪽 끝, 레일이 오른쪽이면 오른쪽 끝
    pub(super) fn side_panel_rect(&self) -> Option<R> {
        self.side_panel()?;
        let (b, w) = (self.body(), self.side_w_shown());
        let l = if self.side_on_right() { b.r - w } else { b.l };
        Some(R::new(l, b.t, l + w, (b.b - MARGIN).max(b.t + 100.0)))
    }

    /// 고정한 패널의 칸 쪽 가장자리: 끌어 너비를 바꾼다
    pub(super) fn side_resize_rect(&self) -> Option<R> {
        if self.side_pinned.is_none() || self.side_floating() {
            return None;
        }
        let r = self.side_panel_rect()?;
        Some(if self.side_on_right() { R::new(r.l - GAP + 2.0, r.t, r.l + 2.0, r.b) } else { R::new(r.r - 2.0, r.t, r.r + GAP - 2.0, r.b) })
    }

    /// 패널 머리의 높이: 회전판형의 작업 공간 패널은 회전판만큼 (ws_carousel.rs)
    fn side_header_h(&self) -> f32 {
        if self.carousel_area().is_some() { sakadu::ui::ws_carousel::CAROUSEL_H } else { SIDE_HEADER_H }
    }

    fn side_header(&self) -> Option<R> {
        let r = self.side_panel_rect()?;
        Some(R::new(r.l, r.t, r.r, r.t + self.side_header_h()))
    }

    /// 패널 머리의 접기 단추 (회전판형은 이름 줄 오른쪽 끝)
    pub(super) fn side_pin_rect(&self) -> Option<R> {
        if let Some(r) = self.carousel_pin_rect() {
            return Some(r);
        }
        let h = self.side_header()?;
        let t = h.t + (TITLE_H - MINI) / 2.0;
        Some(R::new(h.r - SP_S - MINI, t, h.r - SP_S, t + MINI))
    }

    /// 패널 머리의 작업 공간 이름 자리 (핀 왼쪽까지)
    pub(super) fn side_title_rect(&self) -> Option<R> {
        let (h, pin) = (self.side_header()?, self.side_pin_rect()?);
        Some(R::new(h.l + ROW_L + ROW_PAD, h.t, pin.l - SP_S, h.t + TITLE_H))
    }

    /// 가운데 목록이 보이는 곳 (머리 줄 아래부터 패널 아래쪽까지). 패널이 없으면 빈 사각형
    pub(super) fn side_list(&self) -> R {
        match self.side_panel_rect() {
            Some(r) => {
                let head = self.side_header_h();
                R::new(r.l, r.t + head, r.r, (r.b - SP_S).max(r.t + head))
            }
            None => R::default(),
        }
    }

    /// 보이는 패널의 가운데 목록 자리들과 전체 높이. 좌표는 스크롤 전, 목록 맨 위·왼쪽이 0
    pub(super) fn side_slots(&self) -> (Vec<(R, Slot)>, f32) {
        let mut out: Vec<(R, Slot)> = Vec::new();
        // 검색 패널의 결과 목록은 palette.rs가 따로 둔다
        if self.side_panel() != Some(Panel::Main) {
            return (out, 0.0);
        }
        let rr = self.side_w_shown() - 8.0;
        let row = |y: f32, h: f32| R::new(ROW_L, y, rr, y + h);
        // 이 공간에 고정한 것 (없으면 안내 자리)
        let mut pins: Vec<(f32, Side)> = (0..self.pins().len()).map(|i| (SIDE_ROW_H, Side::Pin(i))).collect();
        if pins.is_empty() {
            pins.push((HINT_H, Side::PinEmpty));
        }
        // '모든 공간': 내 PC와 늘 보이는 곳, 즐겨찾기
        // 펼친 뿌리 줄 아래에는 그 트리 줄들 (#149)
        let tree_of = |root: &str| -> Vec<(f32, Side)> { self.tree_rows.iter().enumerate().filter(|(_, r)| r.root == root).map(|(i, _)| (SIDE_ROW_H, Side::Tree(i))).collect() };
        let mut common = vec![(SIDE_ROW_H, Side::Computer)];
        common.extend(tree_of(side_tree::COMPUTER));
        for (i, d) in self.side_places().into_iter().enumerate() {
            common.push((SIDE_ROW_H, Side::Place(i)));
            common.extend(tree_of(&side_tree::root_key_of(&d.path)));
        }
        common.extend(self.favs.rows().into_iter().map(|r| (SIDE_ROW_H, Side::Fav(r))));
        common.extend(self.link_rows().into_iter().map(|s| (if s == Side::LinkHead { SIDE_LABEL_H } else { SIDE_ROW_H }, s)));
        // Link 머리글 위에는 간격을 둔다
        let gap = |s: Side| if s == Side::LinkHead { SIDE_SECTION_GAP } else { 0.0 };
        // 어느 묶음이 위인지는 화면 설정 (기본은 고정한 것이 위). 둘 사이에는 구분 줄.
        // 위 묶음이 짧으면 아래 묶음은 목록 아래 끝에 붙고, 길면 그 아래에 이어져 함께 스크롤된다
        let (upper, lower) = if self.look.side_common_first { (common, pins) } else { (pins, common) };
        let mut y = 0.0;
        for (h, s) in upper {
            y += gap(s);
            out.push((row(y, h), Slot::Item(s)));
            y += h;
        }
        let lower_h = DIVIDER_H + lower.iter().map(|(h, s)| h + gap(*s)).sum::<f32>() + 4.0;
        y = side_common_top(y, lower_h, self.side_list().h(), 0.0);
        out.push((row(y, DIVIDER_H), Slot::Item(Side::CommonHead)));
        y += DIVIDER_H;
        for (h, s) in lower {
            y += gap(s);
            out.push((row(y, h), Slot::Item(s)));
            y += h;
        }
        (out, y + 4.0)
    }

    /// 화면 y가 구분선보다 위인가. 작업 공간 패널이 아니면 None
    fn side_above_divider(&self, y: f32) -> Option<bool> {
        let head = self.side_item_rect(Side::CommonHead)?;
        Some(y < head.cy())
    }

    /// 목록 좌표를 화면 좌표로 옮기는 양 (패널 왼쪽, 목록 위에서 스크롤만큼 뺀 것)
    fn side_offset(&self) -> (f32, f32) {
        let list = self.side_list();
        (list.l, list.t - self.side_scroll)
    }

    /// 화면 좌표로 옮긴 자리
    fn side_at(&self, r: R) -> R {
        let (dx, dy) = self.side_offset();
        R::new(r.l + dx, r.t + dy, r.r + dx, r.b + dy)
    }

    /// 그 즐겨찾기 줄의 화면 자리 (목록 밖으로 스크롤돼 있어도). 즐겨찾기 패널이 보이지 않으면 None
    pub(super) fn fav_row_rect(&self, row: Row) -> Option<R> {
        let (slots, _) = self.side_slots();
        slots.into_iter().find(|(_, s)| matches!(s, Slot::Item(Side::Fav(r)) if *r == row)).map(|(r, _)| self.side_at(r))
    }

    pub(super) fn side_clamp_scroll(&mut self) {
        let (_, content) = self.side_slots();
        let max = (content - self.side_list().h()).max(0.0);
        self.side_scroll = self.side_scroll.clamp(0.0, max);
    }

    /// 화면 위치 t..b가 목록 안에 보이도록 스크롤한다
    pub(super) fn side_reveal(&mut self, r: R) {
        let list = self.side_list();
        if r.t < list.t {
            self.side_scroll -= list.t - r.t;
        } else if r.b > list.b {
            self.side_scroll += r.b - list.b;
        }
        self.side_clamp_scroll();
    }

    pub(super) fn side_wheel(&mut self, dy: f32) {
        self.side_scroll += dy;
        self.side_clamp_scroll();
        if matches!(self.edit_mode, EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::LinkRename(_)) {
            self.layout_edits();
        }
        // 줄이 밀렸으니 강조·말풍선은 마우스 아래 새 줄로
        self.refresh_hover();
        self.update_tip();
        self.invalidate();
    }

    /// 이름 바꾸기 입력 상자 자리 (그 줄의 이름 칸). 줄이 목록 밖이면 None
    pub(super) fn fav_rename_rect(&self, row: Row) -> Option<R> {
        let r = self.fav_row_rect(row)?;
        let list = self.side_list();
        if r.t < list.t - 1.0 || r.b > list.b + 1.0 {
            return None;
        }
        Some(rename_box(r, r.l + label_x(row)))
    }

    /// 고정한 줄·Link 줄(side)의 이름 바꾸기 입력 상자 자리 (그 줄의 이름 칸). 줄이 목록 밖이면 None
    pub(super) fn row_rename_rect(&self, side: Side) -> Option<R> {
        let r = self.side_item_rect(side)?;
        let list = self.side_list();
        if r.t < list.t - 1.0 || r.b > list.b + 1.0 {
            return None;
        }
        Some(rename_box(r, r.l + LABEL_L))
    }

    /// 끄는 위치 y가 이 공간에 고정한 쪽(true)인지 '모든 공간' 쪽(false)인지: 구분선의 어느 쪽인가로 가른다. 목록 밖이면 None
    pub(super) fn side_drop_to_pins(&self, y: f32) -> Option<bool> {
        let list = self.side_list();
        if y < list.t || y > list.b {
            return None;
        }
        // 고정한 것이 위(기본)면 구분선 위가 고정한 쪽, '모든 공간'이 위면 그 반대
        Some(self.side_above_divider(y)? != self.look.side_common_first)
    }

    // ---------- 열고 닫기 ----------

    /// 패널을 연다. pin이면 고정(칸을 밀어냄), 아니면 떠서(마우스가 떠나거나 위치를 고르면 닫힘)
    pub(super) fn show_side(&mut self, p: Panel, pin: bool) {
        let (before, pinned_before) = (self.side_panel(), self.side_pinned);
        if pin {
            self.side_pinned = Some(p);
            self.side_peek = None;
        } else if self.side_pinned == Some(p) {
            self.side_peek = None;
        } else {
            self.side_peek = Some(p);
        }
        self.side_changed(before, pinned_before);
    }

    /// 고정한 것까지 모두 닫는다
    pub(super) fn close_side(&mut self) {
        let (before, pinned_before) = (self.side_panel(), self.side_pinned);
        self.side_pinned = None;
        self.side_peek = None;
        self.side_changed(before, pinned_before);
    }

    /// 떠 있는 패널만 닫는다 (고정한 패널은 그대로)
    pub(super) fn close_peek(&mut self) {
        if self.side_peek.is_some() {
            let (before, pinned_before) = (self.side_panel(), self.side_pinned);
            self.side_peek = None;
            self.side_changed(before, pinned_before);
        }
    }

    /// 막대 아이콘을 눌렀다: 고정한 패널이면 닫고, 아니면(안 보이거나 떠 있으면) 고정해서 연다
    pub(super) fn bar_click(&mut self, p: Panel) {
        if self.side_floating() && self.side_pinned == Some(p) {
            self.close_peek();
        } else if self.side_pinned == Some(p) {
            self.close_side();
        } else {
            self.show_side(p, true);
        }
    }

    /// 패널 머리의 접기 단추: 고정한 패널이든 잠시 띄운 패널이든 한 번에 닫는다.
    /// 다시 펼칠 때는 레일의 지금 공간 아이콘을 누른다. 닫은 직후 머무름 타이머가 패널을 다시 띄우지 않게 타이머도 끈다
    pub(super) fn side_collapse(&mut self) {
        kill_timer(self.hwnd, TIMER_BAR_HOVER);
        self.close_side();
    }

    /// 패널이 바뀌거나 자리가 바뀐 뒤: 스크롤·입력 상자·칸 스크롤·마우스 아래 것을 다시 맞춘다
    fn side_changed(&mut self, before: Option<Panel>, pinned_before: Option<Panel>) {
        // 패널 자리가 비어 있다가 열릴 때만 펼친다: 고정 패널 위로 떠서 열리거나 고정 패널로 돌아올 때 그 패널이 깜빡이지 않게.
        // 검색 패널은 입력 상자(자식 창)가 함께 움직이지 못해 바로 연다 (펼치는 도중에 바뀌어도 그만둔다)
        match self.side_panel() {
            // 떠서 열 때만 펼친다. 고정해 열면 칸이 한 번에 자리를 옮기므로 패널만 펼쳐지면 어긋나 보인다
            Some(p) if before.is_none() && p != Panel::Search && self.side_floating() => self.start_side_anim(),
            Some(Panel::Search) | None => self.side_anim = None,
            Some(_) => {}
        }
        kill_timer(self.hwnd, TIMER_BAR_HOVER);
        kill_timer(self.hwnd, TIMER_SIDE_CLOSE);
        self.bar_arm = None;
        self.peek_leaving = false;
        if self.side_panel() != before {
            if let Some(b) = before {
                self.side_scroll_memo[b as usize] = self.side_scroll;
            }
            self.side_scroll = self.side_panel().map_or(0.0, |p| self.side_scroll_memo[p as usize]);
        }
        if self.side_panel() != Some(Panel::Main) {
            // 즐겨찾기 줄과 작업 공간 이름이 사라지면 그 이름 입력은 확정하고 키보드는 칸으로
            if matches!(self.edit_mode, EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::LinkRename(_) | EditMode::WorkspaceRename) {
                self.commit_rename();
            }
            self.fav_blur();
        }
        // 검색 패널이 닫혔거나 다른 패널로 바뀌었다 (다른 패널이 잠깐 떠 있는 것은 아님: 고정 기준으로 본다)
        if pinned_before == Some(Panel::Search) && self.side_pinned != Some(Panel::Search) {
            self.pal_hidden();
        }
        self.side_clamp_scroll();
        self.after_resize_drag();
        // 가렸던 패널이 닫혀 검색 패널이 다시 보이면 키보드도 검색 상자로 돌아온다
        if self.pal_visible() && self.pal_focus {
            self.focus();
        }
        self.refresh_hover();
        self.update_tip();
    }

    /// 마우스가 움직였다 (끌기 중이 아닐 때): 지금 공간 아이콘에 머무르면 패널을 띄우고, 떠 있는 패널 밖으로 나가면 닫을 준비
    pub(super) fn side_track(&mut self, x: f32, y: f32) {
        // 머물러 떠서 열기는 패널을 고정하지 않았을 때만: 고정한 패널이 있으면 그 위에 다른 패널이 겹쳐 뜨지 않고, 누를 때만 바꾼다
        let over = match self.hover {
            h if self.on_space_button(h) && self.side_pinned.is_none() && self.side_panel() != Some(Panel::Main) && self.settings.is_none() => Some(Panel::Main),
            _ => None,
        };
        if over != self.bar_arm {
            self.bar_arm = over;
            if over.is_some() {
                set_timer(self.hwnd, TIMER_BAR_HOVER, HOVER_OPEN_MS);
            } else {
                kill_timer(self.hwnd, TIMER_BAR_HOVER);
            }
        }
        // 나가는 순간부터 재고, 돌아오면 멈춘다 (밖에서 계속 움직여도 늦춰지지 않게)
        if self.side_floating() {
            let inside = self.side_inside(x, y);
            if inside && self.peek_leaving {
                self.peek_leaving = false;
                kill_timer(self.hwnd, TIMER_SIDE_CLOSE);
            } else if !inside && !self.peek_leaving {
                self.peek_leaving = true;
                set_timer(self.hwnd, TIMER_SIDE_CLOSE, PEEK_CLOSE_MS);
            }
        }
    }

    /// 레일이나 패널 위인가 (떠 있는 패널을 닫지 않을 곳)
    fn side_inside(&self, x: f32, y: f32) -> bool {
        self.ws_strip_contains(x, y) || self.side_panel_rect().is_some_and(|r| r.contains(x, y))
    }

    /// 마우스가 창을 떠났다
    pub(super) fn side_mouse_left(&mut self) {
        self.bar_arm = None;
        kill_timer(self.hwnd, TIMER_BAR_HOVER);
        if self.side_floating() && !self.peek_leaving {
            self.peek_leaving = true;
            set_timer(self.hwnd, TIMER_SIDE_CLOSE, PEEK_CLOSE_MS);
        }
    }

    pub(super) fn on_bar_hover_timer(&mut self) {
        kill_timer(self.hwnd, TIMER_BAR_HOVER);
        let Some(p) = self.bar_arm.take() else { return };
        if self.on_space_button(self.hover) && self.side_pinned.is_none() && self.side_panel() != Some(p) && matches!(self.drag, Drag::None) && self.settings.is_none() && self.edit_mode == EditMode::None {
            self.show_side(p, false);
        }
    }

    pub(super) fn on_side_close_timer(&mut self) {
        kill_timer(self.hwnd, TIMER_SIDE_CLOSE);
        self.peek_leaving = false;
        // 끌거나 이름을 바꾸는 중, 키보드가 즐겨찾기에 있을 때, 패널의 메뉴가 떠 있을 때는 닫지 않는다
        if !self.side_floating() || !matches!(self.drag, Drag::None) || matches!(self.edit_mode, EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::LinkRename(_)) || self.fav_focus || self.menu_open {
            return;
        }
        // 그 사이 돌아왔으면 그대로 둔다
        if let Some((x, y)) = self.cursor_dip_over_me() {
            if self.side_inside(x, y) {
                return;
            }
        }
        self.close_peek();
    }

    // ---------- 누르기 ----------

    /// 작업 공간 표시가 쓰는 자리(레일 띠, 드롭박스형은 접힌 단추) 안에서 누를 수 있는 것. 그 밖이면 None (그 자리는 패널·칸의 것이다)
    pub(super) fn bar_hit(&self, x: f32, y: f32) -> Option<Hit> {
        match self.ws_view() {
            WsView::Rail => self.rail_hit(x, y),
            WsView::Dropdown | WsView::Carousel => self.drop_hit(x, y),
        }
    }

    /// 패널 안에서 누를 수 있는 것 (패널 자리 안이라고 확인한 뒤 부른다). 빈 곳은 SidePanel
    pub(super) fn sidebar_hit(&self, x: f32, y: f32) -> Hit {
        if self.side_panel() == Some(Panel::Search) {
            return self.pal_hit(x, y);
        }
        if self.side_pin_rect().is_some_and(|r| r.contains(x, y)) {
            return Hit::SidePin;
        }
        // 드롭박스형: 머리의 작업 공간 단추
        if self.drop_switch().is_some_and(|m| m.button.contains(x, y)) {
            return Hit::WsSwitch;
        }
        // 회전판형: 머리의 공간 타일·‹ ›·이름
        if let Some(h) = self.carousel_hit(x, y) {
            return h;
        }
        if self.side_list().contains(x, y) {
            let (slots, _) = self.side_slots();
            for (r, Slot::Item(side)) in slots {
                let at = self.side_at(r);
                if at.contains(x, y) {
                    let add = side == Side::LinkHead && link_side::add_rect(at).contains(x, y);
                    return Hit::Side(if add { Side::LinkAdd } else { side });
                }
            }
        }
        Hit::SidePanel
    }

    /// 파일을 끌어 놓을 자리: Link 줄 위면 그 Link(Link 폴더에 넣는다, #168), Link 머리글 위면 없음, 나머지는 side_drop_at
    pub(super) fn side_file_drop_at(&self, x: f32, y: f32) -> Option<Side> {
        match self.sidebar_hit(x, y) {
            Hit::Side(s @ Side::Link(_)) => Some(s),
            Hit::Side(Side::LinkHead | Side::LinkAdd) => None,
            _ => self.side_drop_at(x, y),
        }
    }

    /// 끌어 놓기 대상: 구분선에서 '모든 공간' 쪽이면 즐겨찾기에 넣기(FavEmpty), 고정한 쪽이면 이 공간에 고정(PinEmpty)
    pub(super) fn side_drop_at(&self, x: f32, y: f32) -> Option<Side> {
        if self.side_panel() != Some(Panel::Main) || !self.side_panel_rect().is_some_and(|r| r.contains(x, y)) {
            return None;
        }
        Some(if self.side_above_divider(y)? != self.look.side_common_first { Side::PinEmpty } else { Side::FavEmpty })
    }

    /// '모든 공간'에서 내 PC 아래에 늘 보일 곳: 설정에서 고른 사용자 폴더, 그다음 드라이브 (지금 없는 드라이브는 빠진다) (#96)
    pub(super) fn side_places(&self) -> Vec<&Drive> {
        self.places.visible(&self.look.places)
    }

    /// 내 PC·늘 보이는 곳·Link 줄의 위치
    fn side_path(&self, s: Side) -> Option<Location> {
        match s {
            Side::Computer => Some(Location::Computer),
            Side::Place(i) => self.side_places().get(i).map(|d| Location::Dir(util::normalize(&d.path))),
            Side::Tree(i) => self.tree_rows.get(i).filter(|r| r.note.is_none()).map(|r| Location::Dir(util::normalize(&r.path))),
            Side::Link(i) => self.spaces.get(i).map(|s| Location::Dir(s.folder.clone())),
            _ => None,
        }
    }

    /// 사이드바 줄을 누르거나 Enter로 연다 (#97). 폴더가 이미 보이는 칸의 탭에 열려 있으면(설정) 새로 열지 않고 그 탭으로 가고,
    /// 아니면 설정에 따라 새 탭이나 지금 탭에서 연다. Ctrl을 누르고 있으면 반대로. 가운데 클릭과 메뉴의 '새 탭에서 열기'는 여기를 거치지 않는다.
    /// 파일·그룹 줄은 예전대로: 파일은 실행하고 Ctrl+클릭은 담은 폴더를 새 탭에 열어 고른다 (open_favorite의 new_tab), 그룹은 접고 펼친다
    pub(super) fn side_click_open(&mut self, s: Side, ctrl: bool) {
        let Some(loc) = self.side_target(s) else { return self.side_open(s, ctrl) };
        if self.look.reuse_tab && self.focus_open_tab(&loc) {
            self.fav_blur();
            self.close_peek();
            return;
        }
        // 빈 새 탭(시작 화면)에서 고르면 그 탭을 채운다: 빈 탭이 남지 않게 (시작 화면 안에서 고를 때와 같다)
        let blank = self.panes[self.active].tab().loc == Location::Start;
        self.side_open(s, self.look.side_new_tab != ctrl && !blank);
    }

    /// 사이드바 줄이 여는 폴더 (파일·그룹 줄은 None: 파일은 실행하고 그룹은 접고 펼친다)
    fn side_target(&self, s: Side) -> Option<Location> {
        let f = match s {
            Side::Computer | Side::Place(_) | Side::Tree(_) | Side::Link(_) => return self.side_path(s),
            Side::Pin(i) => self.pins().get(i)?,
            Side::Fav(Row::Item { group, index }) => self.favs.item(group, index)?,
            _ => return None,
        };
        f.is_dir.then(|| Location::Dir(util::normalize(&f.path)))
    }

    /// 보이는 칸에서 loc을 연 탭을 찾아 그 칸과 탭으로 간다 (지금 칸을 먼저 본다). 찾았으면 true
    fn focus_open_tab(&mut self, loc: &Location) -> bool {
        let n = self.layout.count().min(self.panes.len());
        let order = std::iter::once(self.active).chain((0..n).filter(|&p| p != self.active));
        let found = order.filter(|&p| p < n).find_map(|p| self.panes[p].tabs.iter().position(|t| same_place(&t.loc, loc)).map(|t| (p, t)));
        let Some((p, t)) = found else { return false };
        // 탭을 먼저 바꾸고 칸을 고른다: 칸을 고를 때 그 칸의 지금 탭으로 걸러 보기 상자를 맞춘다
        self.activate_tab(p, t);
        self.activate_pane(p);
        self.invalidate();
        true
    }

    /// 패널 줄을 연다 (new_tab: 새 탭에서). 떠 있는 패널은 위치를 골랐으니 닫는다
    pub(super) fn side_open(&mut self, s: Side, new_tab: bool) {
        match s {
            Side::Fav(row) => return self.fav_open_row(row, new_tab),
            Side::Pin(i) => return self.pin_open(i, new_tab),
            Side::LinkHead => return self.fold_links(!self.links_folded),
            _ => {}
        }
        let Some(loc) = self.side_path(s) else { return };
        // 키보드가 사이드바에 있었으면 칸으로 돌려준다: 연 곳의 목록을 바로 다닐 수 있게 (고정한 곳·즐겨찾기를 열 때와 같다)
        self.fav_blur();
        let p = self.active;
        self.open_loc(p, loc, new_tab, true);
        self.close_peek();
    }

    pub(super) fn side_mouse_down(&mut self, s: Side, y: f32, dbl: bool) {
        // 즐겨찾기 줄 밖의 두 번째 누름(두 번 클릭)은 무시한다: 첫 누름에서 이미 했다
        if dbl && !matches!(s, Side::Fav(_)) {
            return;
        }
        match s {
            Side::Fav(row) => self.fav_mouse_down(row, y, dbl),
            Side::FavEmpty | Side::PinEmpty | Side::CommonHead => {}
            Side::Pin(i) => self.pin_mouse_down(i, y),
            Side::Computer | Side::Place(_) | Side::Tree(_) | Side::Link(_) | Side::LinkHead => self.side_click_open(s, key_down(VK_CONTROL)),
            Side::LinkAdd => self.new_link(),
        }
    }

    /// 그 줄·단추의 화면 자리
    pub(super) fn side_item_rect(&self, s: Side) -> Option<R> {
        if s == Side::LinkAdd {
            return self.side_item_rect(Side::LinkHead).map(link_side::add_rect);
        }
        let (slots, _) = self.side_slots();
        slots.into_iter().find(|(_, x)| matches!(x, Slot::Item(v) if *v == s)).map(|(r, _)| self.side_at(r))
    }

    /// 오른쪽 버튼: 즐겨찾기는 즐겨찾기 메뉴, 고정한 것은 고정 메뉴, 내 PC·늘 보이는 곳은 열기 메뉴
    pub(super) fn side_context_menu(&mut self, s: Side, x: f32, y: f32) {
        let pt = self.to_screen(x, y);
        match s {
            Side::Fav(row) => {
                if let Some(i) = self.favs.row_index(row) {
                    self.fav_sel = i;
                }
                self.pending.push(Deferred::FavMenu { row, pt });
            }
            Side::Pin(index) => self.pending.push(Deferred::PinMenu { index, pt }),
            Side::Computer | Side::Place(_) | Side::Tree(_) | Side::Link(_) | Side::LinkHead => self.pending.push(Deferred::SideMenu { side: s, pt }),
            Side::LinkAdd => self.pending.push(Deferred::SideMenu { side: Side::LinkHead, pt }),
            _ => {}
        }
        self.invalidate();
    }

    /// 마우스를 올려 두면 보여 줄 말풍선 (자리, 글자)
    pub(super) fn side_tip(&self, s: Side) -> Option<(R, String)> {
        let text = match s {
            Side::Fav(Row::Item { group, index }) => self.favs.item(group, index)?.path.clone(),
            Side::Pin(i) => self.pins().get(i)?.path.clone(),
            // 드라이브는 남은·전체 용량도
            Side::Place(i) => {
                let d = self.side_places().get(i).copied()?;
                if d.total > 0 { format!("{} · {}", d.path, sakadu::ui::paint::drive_capacity(d.free, d.total)) } else { d.path.clone() }
            }
            Side::Tree(i) => self.tree_rows.get(i).filter(|r| r.note.is_none())?.path.clone(),
            Side::Link(i) => self.spaces.get(i)?.folder.clone(),
            Side::LinkAdd => "새 링크".to_string(),
            _ => return None,
        };
        let r = self.side_item_rect(s)?;
        // 목록 밖으로 스크롤된 줄·단추에는 말풍선을 붙이지 않는다
        let list = self.side_list();
        (r.b > list.t && r.t < list.b).then_some((r, text))
    }

    // ---------- 여는 움직임 ----------

    /// 패널이 새로 열렸다: 막대 쪽에서 펼쳐지게 한다 (검색 패널은 입력 상자가 함께 움직이지 못해 바로 연다)
    fn start_side_anim(&mut self) {
        if !motion_on() {
            self.side_anim = None;
            return;
        }
        self.side_anim = Some(std::time::Instant::now());
        set_timer(self.hwnd, TIMER_SIDE_ANIM, 15);
    }

    pub(super) fn on_side_anim_timer(&mut self) {
        if self.side_open_progress().is_none() {
            self.side_anim = None;
            kill_timer(self.hwnd, TIMER_SIDE_ANIM);
        }
        self.invalidate();
    }

    /// 펼쳐지는 중이면 보일 너비의 비율 (빠르게 시작해 천천히 멈춘다). 다 펼쳤으면 None
    fn side_open_progress(&self) -> Option<f32> {
        let p = self.side_anim?.elapsed().as_secs_f32() / SIDE_ANIM_SECS;
        (p < 1.0).then(|| 1.0 - (1.0 - p).powi(4))
    }

    /// 즐겨찾기 항목에 마우스를 잠시 올려 두면 말풍선 대신 뜨는 정보 카드: 아이콘·이름, 종류, 전체 경로, 사진이면 작은 그림.
    /// 디스크를 읽지 않는 정보만 쓰고, 그림은 썸네일 작업(뒤)에서 만든다
    pub(super) fn paint_fav_card(&mut self, missing: &mut Vec<crate::thumbs::Request>) {
        let Hit::Side(s @ Side::Fav(Row::Item { group, index })) = self.hover else { return };
        if !self.tip_shown || self.menu_open || !matches!(self.drag, Drag::None) || self.edit_mode != EditMode::None {
            return;
        }
        let Some(f) = self.favs.item(group, index) else { return };
        let Some(row) = self.side_item_rect(s) else { return };
        let list = self.side_list();
        if row.b <= list.t || row.t >= list.b {
            return;
        }
        let ext = if f.is_dir { String::new() } else { util::ext_lower(&f.path) };
        // 공유 폴더·네트워크 드라이브의 사진은 그림을 건너뛴다 (꺼져 있거나 잠든 NAS면 썸네일 작업이 오래 붙잡힌다)
        let image = !f.is_dir && preview::is_image_ext(&ext) && !side_tree::is_remote(&f.path);
        let t = self.theme;
        let w = 300.0;
        let h = if image { 80.0 + 152.0 } else { 80.0 };
        // 패널의 칸 쪽 옆에 띄운다
        let l = if self.side_on_right() { (row.l - 8.0 - w).max(MARGIN) } else { (row.r + 8.0).min(self.w - MARGIN - w).max(self.body().l) };
        let top = row.t.min(self.h - MARGIN - h).max(WORKBAR_H);
        let r = R::new(l, top, l + w, top + h);
        let scale = self.scale();
        let fade = super::anim_progress(self.tip_at, super::TIP_FADE_MS);
        let (kind, icon) = if f.is_dir { self.types.folder() } else { self.types.file(ext) };
        let App { gfx: g, thumb_failed, .. } = self;
        let pushed = fade.is_some_and(|f| g.push_fade(f, -(1.0 - f) * 6.0, 0.0));
        floating_card(g, &t, r, 10.0, (14.0, 0.14), Some(t.border));
        g.icon(*icon, R::new(l + 16.0, top + 16.0, l + 32.0, top + 32.0));
        g.text(&f.name, R::new(l + 44.0, top + 12.0, r.r - 16.0, top + 34.0), Font::Strong, t.text);
        g.text(kind, R::new(l + 44.0, top + 34.0, r.r - 16.0, top + 52.0), Font::Small, t.dim);
        g.text(&f.path, R::new(l + 16.0, top + 54.0, r.r - 16.0, top + 74.0), Font::Path, t.faint);
        if image {
            let ir = R::new(l + 16.0, top + 80.0, r.r - 16.0, r.b - 16.0);
            let px = ((ir.w() * scale) as u32).clamp(64, 512);
            let key = thumb_key(&f.path, 0, px, false);
            if !g.thumb(&key, ir, 1.0) {
                g.fill_round(ir, 4.0, t.field);
                if !thumb_failed.contains(&key) {
                    missing.push(crate::thumbs::Request { key, path: f.path.clone(), px, only_thumb: false, page: None });
                }
            }
        }
        if pushed {
            g.pop_fade();
        }
    }

    // ---------- 드라이브 ----------

    /// 드라이브 목록을 다시 읽는다 (읽는 중이면 끝난 뒤 한 번 더)
    pub(super) fn refresh_places(&mut self) {
        if self.places_busy {
            self.places_again = true;
            return;
        }
        self.places_busy = true;
        spawn_places(self.hwnd);
    }

    pub(super) fn on_places(&mut self, places: Places) {
        // 사용자 폴더는 탐색기처럼 Windows가 보여 주는 이름으로 (탭 제목과 경로 줄의 "Downloads" → "다운로드").
        // 이름은 뒤에서 읽은 것을 쓴다: 네트워크로 옮겨 둔 문서 폴더가 느리면 화면 스레드에서 읽다가 시작이 멈춘다
        crate::pane::set_known_names(places.known.iter().map(|(_, d)| (d.path.clone(), d.name.clone())));
        self.update_title();
        self.places = places;
        self.places_busy = false;
        if std::mem::take(&mut self.places_again) {
            self.refresh_places();
        }
        // 드라이브 수가 바뀌면 아래 줄들이 밀린다: 이름 바꾸기 상자와 마우스 아래 줄을 다시 맞춘다 (시작 화면의 드라이브 카드도)
        self.rebuild_tree();
        self.side_clamp_scroll();
        // 늘 보이는 곳·드라이브가 바뀌었으니 지금 폴더를 어느 뿌리 아래에서 펼칠지 다시 본다 (처음 읽었을 때 포함)
        self.tree_followed = None;
        self.tree_follow();
        self.start_changed();
        if matches!(self.edit_mode, EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::LinkRename(_)) {
            self.layout_edits();
        }
        self.invalidate();
    }

    // ---------- 그리기 ----------

    /// 작업 공간 표시 (패널 밖에 그리는 것): 레일, 드롭박스형은 접힌 단추
    pub(super) fn paint_bar(&mut self) {
        match self.ws_view() {
            WsView::Rail => self.paint_rail_strip(),
            WsView::Dropdown | WsView::Carousel => self.paint_drop_compact(),
        }
    }

    pub(super) fn paint_sidebar(&mut self) {
        match (self.side_open_progress(), self.side_panel_rect()) {
            (Some(f), Some(_)) => {
                // 레일 쪽 가장자리에서 밀려 나온다 (레일 위로는 그리지 않는다)
                let b = self.body();
                self.gfx.clip(R::new(b.l, 0.0, b.r, b.b));
                let from = if self.side_on_right() { 12.0 } else { -12.0 };
                let pushed = self.gfx.push_fade(f, (1.0 - f) * from, 0.0);
                self.paint_side_panel();
                if pushed {
                    self.gfx.pop_fade();
                }
                self.gfx.unclip();
            }
            _ => self.paint_side_panel(),
        }
    }

    fn paint_side_panel(&mut self) {
        let (Some(panel), Some(pr)) = (self.side_panel(), self.side_panel_rect()) else { return };
        if panel == Panel::Search {
            return self.paint_search_panel();
        }
        let t = self.theme;
        let floating = self.side_floating();
        let (body, on_right) = (self.body(), self.side_on_right());
        let list = self.side_list();
        let (slots, content) = self.side_slots();
        let (dx, dy) = self.side_offset();
        let rr = self.side_w_shown() - 8.0;
        let hover = self.hover;
        // 키보드 포커스: 위쪽 줄(고정한 곳·내 PC)에 있으면 그 줄, 아니면 즐겨찾기 줄
        let sel_top = self.fav_focus.then(|| self.top_sel_now()).flatten();
        let sel_row = (self.fav_focus && sel_top.is_none()).then(|| self.favs.rows().get(self.fav_sel).copied()).flatten();
        let flash_row = self.fav_flash;
        let editing = match self.edit_mode {
            EditMode::FavRename(r) => Some(r),
            _ => None,
        };
        let editing_pin = match self.edit_mode {
            EditMode::PinRename(i) => Some(i),
            _ => None,
        };
        let editing_link = match self.edit_mode {
            EditMode::LinkRename(i) => Some(i),
            _ => None,
        };
        let renaming_space = self.edit_mode == EditMode::WorkspaceRename;
        // 끄는 중: 놓일 빈자리와 줄마다 보일 자리 (side_flow.rs). 줄은 지금 자리에서 그 자리로 미끄러져 간다
        let plan = self.side_drop_plan(&slots);
        let targets: Vec<Option<f32>> = match &plan {
            Some(p) => p.targets.clone(),
            None => slots.iter().map(|(r, _)| Some(r.t)).collect(),
        };
        let keys: Vec<String> = slots.iter().map(|(_, Slot::Item(s))| self.side_flow_key(*s)).collect();
        let shown_y = self.side_flow_step(&keys, &targets);
        // 고정한 곳이 비어 있는데 그쪽으로 끌어 오면 그 자리를 강조한다 (빈자리를 보일 줄이 없다)
        let side_drop = match &plan {
            Some(DropPlan { to: DropTo::Pin(_), .. }) if self.pins().is_empty() => Some(Side::PinEmpty),
            _ => self.side_drop_shown(),
        };
        // 그룹 판: 끌어 온 줄이 들어갈 그룹(진하게), 끄는 중이 아니면 마우스가 올라간 그룹 머리 줄의 그룹(옅게)
        let group_box = match &plan {
            Some(p) => p.gap_group.map(|g| (g, true)),
            None => match hover {
                Hit::Side(Side::Fav(Row::Group(g))) => Some((g, false)),
                _ => None,
            },
        };
        let dragging = plan.as_ref().map(|p| (p.dragged, p.card_t, p.card_h, p.gap_t));
        let pin = self.side_pin_rect();
        let title = self.side_title_rect();
        // 드롭박스형이면 이름 자리에 작업 공간 단추가, 회전판형이면 머리 전체에 회전판이 온다 (목록을 그린 뒤 맨 끝에 그린다: ws_drop.rs, ws_carousel.rs)
        let switch = self.drop_switch();
        let carousel = self.carousel_area().is_some();
        let space_rename_box = self.workspace_rename_rect();
        let computer_tw = self.side_twisty(Side::Computer);
        let tab = self.panes[self.active].tab();
        let cur_dir = tab.loc.dir();
        let at_computer = tab.loc == Location::Computer;
        let is_current = |path: &str| cur_dir.is_some_and(|d| util::eq_path(d, path));
        let App { gfx: g, favs, places, tree_rows, workspaces, types, spaces, .. } = self;
        let name = workspaces.current_name().unwrap_or_default();
        let pins = current_pins(workspaces);
        let side_places = places.visible(&self.look.places);
        // 화면에 보이거나 끄는 줄만, 해당 항목에서 직접 아이콘을 구한다
        let folder_icon = types.folder().1;
        let mut icon = |path: &str, is_dir: bool| types.for_path(path, is_dir).1;
        // 접기 표시 (› 접힘, ⌄ 펼침)
        let twisty = |g: &Gfx, r: R, tw: Twisty| match tw {
            Twisty::None => {}
            Twisty::Closed => g.glyph(G_TWIST_CLOSED, r, true, t.faint),
            Twisty::Open => g.glyph(G_TWIST_OPEN, r, true, t.faint),
        };

        // 패널 바탕: 떠 있으면 그림자 달린 카드, 고정이면 창 바탕 그대로
        if floating {
            // 창 가장자리 쪽 모서리는 둥글리지 않는다 (카드를 그쪽으로 넘겨 자른다). 그림자는 레일 위로 번지지 않게
            let card = if on_right { R::new(pr.l, pr.t, pr.r + SP_M, pr.b) } else { R::new(pr.l - SP_M, pr.t, pr.r, pr.b) };
            let top = if body.t > WORKBAR_H { body.t } else { pr.t - 40.0 };
            g.clip(R::new((pr.l - 40.0).max(body.l), top, (pr.r + 40.0).min(body.r), (pr.b + 40.0).min(body.b)));
            floating_card(g, &t, card, RADIUS, SHADOW_M, Some(t.border));
            g.unclip();
        }
        // 머리 줄: 작업 공간 이름 (고치는 중이면 입력 상자 테두리만), 핀
        if let Some(tr) = title {
            if renaming_space {
                let er = space_rename_box;
                edit_frame(g, &t, er);
            } else if switch.is_none() && !carousel {
                g.text(name, tr, Font::Title, t.text);
            }
        }
        let mini_btn = |g: &Gfx, r: R, glyph: u16, hovered: bool| {
            if hovered {
                g.fill_round(r, R_CTRL, hover_fill(&t));
            }
            g.glyph(glyph, r, false, if hovered { t.text } else { t.dim });
        };
        // 접기 단추: 패널이 열려 있는 동안 늘 보인다 (마우스가 다른 곳에 있어도 어디를 눌러 접는지 알 수 있게)
        if let Some(r) = pin {
            mini_btn(g, r, if on_right { G_COLLAPSE_RIGHT } else { G_COLLAPSE }, hover == Hit::SidePin);
        }

        // 가운데 목록
        g.clip(list);
        // 줄 안의 16px 아이콘 자리
        let icon_at = |r: R, l: f32| R::new(l, r.t + (SIDE_ROW_H - ICON) / 2.0, l + ICON, r.t + (SIDE_ROW_H + ICON) / 2.0);
        // 그룹 판: 머리 줄부터 안의 마지막 줄(끌어 온 빈자리 포함)까지 둥근 판으로 묶는다 (판의 위·아래와 그리기는 공통 코드)
        if let Some((gi, strong)) = group_box {
            let gap = dragging.filter(|_| strong).map(|(_, _, h, gap_t)| (gap_t, h));
            if let Some((top, bot)) = group_span(&super::side_flow::flow_slots(&slots), &shown_y, gi, gap) {
                let box_r = R::new(dx + ROW_L - SP_XS, top + dy - SP_XS, dx + rr + SP_XS, bot + dy + SP_XS);
                paint_group_plate(g, &t, box_r, strong);
            }
        }
        for (k, (r, slot)) in slots.iter().enumerate() {
            // 끄는 줄은 카드로 따로 그린다
            let Some(vy) = shown_y[k] else { continue };
            let r = R::new(r.l + dx, vy + dy, r.r + dx, vy + r.h() + dy);
            if r.b < list.t || r.t > list.b {
                continue;
            }
            let Slot::Item(s) = *slot;
            match s {
                Side::Pin(i) => {
                    let Some(f) = pins.get(i) else { continue };
                    side_row_bg(g, &t, r, f.is_dir && is_current(&f.path), hover == Hit::Side(s));
                    g.icon(icon(&f.path, f.is_dir), icon_at(r, r.l + ROW_PAD));
                    if editing_pin == Some(i) {
                        // 이름을 바꾸는 중: 입력 상자 테두리만 (글자는 입력 상자가 그린다)
                        let er = rename_box(r, r.l + LABEL_L);
                        edit_frame(g, &t, er);
                    } else {
                        g.text(&f.name, R::new(r.l + LABEL_L, r.t, r.r - SP_S, r.b), Font::Normal, t.text);
                        if sel_top == Some(fav_ui::TopSel::Pin(i)) {
                            focus_ring(g, &t, r, R_ROW);
                        }
                    }
                }
                Side::PinEmpty => {
                    // 책갈피 단추는 없다 (#181): 끌어 놓기, 탭·폴더의 우클릭 메뉴, Ctrl+D
                    let how = "끌어 놓거나 우클릭으로 고정해요".to_string();
                    let (l, w) = (r.l + ROW_PAD, r.r - SP_S);
                    g.text("이 공간에 고정한 폴더가 없어요", R::new(l, r.t + SP_XS, w, r.t + SP_XS + 16.0), Font::Small, t.faint);
                    g.text(&how, R::new(l, r.t + SP_XS + 16.0, w, r.t + SP_XS + 32.0), Font::Small, t.faint);
                }
                // 두 묶음을 가르는 가는 선 (이름은 적지 않는다)
                Side::CommonHead => {
                    let ly = r.t + SP_S;
                    g.fill(R::new(r.l + ROW_PAD, ly, r.r - SP_HAIR, ly + 1.0), t.border);
                }
                // FavEmpty는 끌어 놓을 때만 쓴다
                Side::FavEmpty => {}
                Side::Fav(row) => {
                    let fg = t.text;
                    let lx = r.l + label_x(row);
                    match row {
                        Row::Group(gi) => {
                            let Some(group) = favs.groups.get(gi) else { continue };
                            side_row_bg(g, &t, r, false, hover == Hit::Side(s));
                            let tw = R::new(r.l + ROW_PAD, r.t, r.l + ROW_PAD + ICON, r.b);
                            g.glyph(if group.collapsed { G_TWIST_CLOSED } else { G_TWIST_OPEN }, tw, true, t.faint);
                            if editing != Some(row) {
                                // 그룹 머리는 굵게 (안의 항목과 구분). 올리거나 고를 때 굵기는 바뀌지 않는다
                                g.text(&group.name, R::new(lx, r.t, r.r - SP_S, r.b), Font::Strong, fg);
                            }
                        }
                        Row::Item { group, index } => {
                            let Some(f) = favs.item(group, index) else { continue };
                            side_row_bg(g, &t, r, f.is_dir && is_current(&f.path), hover == Hit::Side(s));
                            // 이미 있는 것을 다시 넣으려 했을 때: 그 줄을 잠깐 강조
                            if flash_row == Some(row) {
                                g.fill_round(r, R_ROW, t.accent_soft);
                                accent_ring(g, &t, r);
                            }
                            g.icon(icon(&f.path, f.is_dir), icon_at(r, lx - SP_S - ICON));
                            if editing != Some(row) {
                                g.text(&f.name, R::new(lx, r.t, r.r - SP_S, r.b), Font::Normal, fg);
                            }
                        }
                    }
                    // 키보드 포커스 테두리 (이름을 바꾸는 중이면 입력 상자 테두리만)
                    if sel_row == Some(row) && editing != Some(row) {
                        focus_ring(g, &t, r, R_ROW);
                    }
                    if editing == Some(row) {
                        let er = rename_box(r, lx);
                        edit_frame(g, &t, er);
                    }
                }
                Side::Computer => {
                    side_row_bg(g, &t, r, at_computer, hover == Hit::Side(s));
                    twisty(g, root_twisty_rect(r), computer_tw);
                    let ir = icon_at(r, r.l + ROW_PAD);
                    if places.computer_icon >= 0 {
                        g.icon(places.computer_icon, ir);
                    } else {
                        g.glyph(0xEC4E, R::new(ir.l, r.t, ir.r, r.b), false, t.dim);
                    }
                    g.text("내 PC", R::new(r.l + LABEL_L, r.t, root_twisty_rect(r).l, r.b), Font::Normal, t.text);
                    if sel_top == Some(fav_ui::TopSel::Computer) {
                        focus_ring(g, &t, r, R_ROW);
                    }
                }
                Side::Place(i) => {
                    let Some(d) = side_places.get(i) else { continue };
                    side_row_bg(g, &t, r, is_current(&d.path), hover == Hit::Side(s));
                    g.icon(d.icon, icon_at(r, r.l + ROW_PAD));
                    // 펼칠 수 있으면 오른쪽 끝에 접기 표시 (#149)
                    let tw = self.tree.root_twisty(&d.path, self.show_hidden, cur_dir);
                    let mut name_r = r.r - SP_S;
                    if tw != Twisty::None {
                        let tr = root_twisty_rect(r);
                        twisty(g, tr, tw);
                        name_r = tr.l;
                    }
                    // 드라이브는 쓴 만큼 채운 막대를 오른쪽 끝에 (이름은 그 앞에서 줄인다). 전체 용량을 모르면 막대도 없다
                    if let Some(used) = drive_used(d.free, d.total) {
                        let cy = r.cy();
                        let bar = R::new(name_r - PLACE_GAUGE_W, cy - PLACE_GAUGE_H / 2.0, name_r, cy + PLACE_GAUGE_H / 2.0);
                        paint_gauge(g, &t, bar, used);
                        name_r = bar.l - SP_S;
                    }
                    g.text(&d.name, R::new(r.l + LABEL_L, r.t, name_r, r.b), Font::Normal, t.text);
                    if sel_top == Some(fav_ui::TopSel::Place(i)) {
                        focus_ring(g, &t, r, R_ROW);
                    }
                }
                // 폴더 트리 줄: 깊이마다 들여 쓰고, 아이콘 왼쪽에 접기 표시 (#149)
                Side::Tree(i) => {
                    let Some(tr) = tree_rows.get(i) else { continue };
                    let il = r.l + tree_icon_l(tr.depth, r.w());
                    if let Some(note) = tr.note {
                        g.text(note, R::new(il, r.t, r.r - SP_S, r.b), Font::Small, t.faint);
                        continue;
                    }
                    side_row_bg(g, &t, r, is_current(&tr.path), hover == Hit::Side(s));
                    twisty(g, R::new(il - INDENT, r.t, il, r.b), tr.twisty);
                    g.icon(if tr.icon >= 0 { tr.icon } else { folder_icon }, icon_at(r, il));
                    g.text(&tr.name, R::new(il + ICON + SP_S, r.t, r.r - SP_S, r.b), Font::Normal, t.text);
                    if sel_top == Some(fav_ui::TopSel::Tree(i)) {
                        focus_ring(g, &t, r, R_ROW);
                    }
                }
                // Link 구역 (#168): 옅은 머리글(접기 표시, +)과 Link 줄
                Side::LinkHead => {
                    side_row_bg(g, &t, r, false, hover == Hit::Side(s));
                    let add = link_side::add_rect(r);
                    let l = r.l + ROW_PAD;
                    let w = g.measure(LINK_HEAD, Font::Label).ceil();
                    g.text(LINK_HEAD, R::new(l, r.t, add.l, r.b), Font::Label, t.faint);
                    twisty(g, R::new(l + w + SP_XS, r.t, l + w + SP_XS + ICON, r.b), if self.links_folded { Twisty::Closed } else { Twisty::Open });
                    if hover == Hit::Side(Side::LinkAdd) {
                        g.fill_round(add, R_ROW, hover_fill(&t));
                    }
                    g.glyph(sakadu::ui::glyph::G_ADD, add, true, if hover == Hit::Side(Side::LinkAdd) { t.text } else { t.dim });
                    if sel_top == Some(fav_ui::TopSel::LinkHead) {
                        focus_ring(g, &t, r, R_ROW);
                    }
                }
                Side::Link(i) => {
                    let Some(link) = spaces.get(i) else { continue };
                    side_row_bg(g, &t, r, is_current(&link.folder), hover == Hit::Side(s));
                    g.glyph(sakadu::ui::link_menu::link_glyph(link.members.len()), icon_at(r, r.l + ROW_PAD), false, t.dim);
                    if editing_link == Some(i) {
                        edit_frame(g, &t, rename_box(r, r.l + LABEL_L));
                    } else {
                        g.text(&link.name, R::new(r.l + LABEL_L, r.t, r.r - SP_S, r.b), Font::Normal, t.text);
                        if sel_top == Some(fav_ui::TopSel::Link(i)) {
                            focus_ring(g, &t, r, R_ROW);
                        }
                    }
                }
                // +는 머리글과 함께 그린다
                Side::LinkAdd => {}
            }
        }
        // 파일을 끌어 놓으려 할 때: 놓일 쪽(이 공간에 고정하는 위쪽, 또는 '모든 공간')의 줄 전체를 강조
        let area_of = |want: fn(Side) -> bool| {
            let mut rows = slots.iter().filter(|(_, Slot::Item(s))| want(*s)).map(|(r, _)| *r);
            let first = rows.next()?;
            let last = rows.next_back().unwrap_or(first);
            Some(R::new(dx + ROW_L - SP_HAIR, first.t + dy - SP_HAIR, dx + rr + SP_HAIR, last.b + dy + SP_HAIR))
        };
        let drop_area = match side_drop {
            Some(Side::PinEmpty) => area_of(|s| matches!(s, Side::Pin(_) | Side::PinEmpty)),
            Some(Side::FavEmpty) => area_of(|s| matches!(s, Side::Computer | Side::Place(_) | Side::Tree(_) | Side::Fav(_))),
            // Link 줄: 그 줄만
            Some(link @ Side::Link(_)) => slots.iter().find(|(_, Slot::Item(s))| *s == link).map(|(r, _)| R::new(r.l + dx, r.t + dy, r.r + dx, r.b + dy)),
            _ => None,
        };
        if let Some(area) = drop_area {
            paint_drop_area(g, &t, area);
        }
        // 끄는 줄: 흰 카드로 떠서 마우스를 따라온다 (카드 바탕은 공통 코드)
        if let Some((s, card_t, card_h, _)) = dragging {
            let cr = R::new(dx + ROW_L, card_t + dy, dx + rr, card_t + card_h + dy);
            paint_drag_card(g, &t, cr);
            let text_r = R::new(cr.l + LABEL_L, cr.t, cr.r - SP_S, cr.b);
            if let Side::Fav(Row::Group(gi)) = s {
                g.glyph(G_TWIST_CLOSED, R::new(cr.l + ROW_PAD, cr.t, cr.l + ROW_PAD + ICON, cr.b), true, t.faint);
                if let Some(group) = favs.groups.get(gi) {
                    g.text(&format!("{} · {}", group.name, group.items.len()), text_r, Font::Strong, t.text);
                }
            } else {
                let item = match s {
                    Side::Pin(i) => pins.get(i),
                    Side::Fav(Row::Item { group, index }) => favs.item(group, index),
                    _ => None,
                };
                if let Some(f) = item {
                    g.icon(icon(&f.path, f.is_dir), icon_at(cr, cr.l + ROW_PAD));
                    g.text(&f.name, text_r, Font::Normal, t.text);
                }
            }
        }
        g.unclip();
        // 줄이 목록보다 길면 오른쪽 여백에 지금 위치 (보기만): 창이 낮으면 아래쪽 묶음이 통째로 가려지는데 더 있는지 보이지 않는다
        sakadu::ui::paint_passive_thumb(g, &t, list, list.r - SP_XS - SP_HAIR, content, list.t - dy);
        if let Some(m) = switch {
            self.paint_drop_switch(&m);
        }
        if carousel {
            self.paint_ws_carousel();
        }
    }
}

/// 내 PC·늘 보이는 곳·Link 줄의 오른쪽 버튼 메뉴
pub(super) fn show_side_menu(hwnd: HWND, side: Side, pt: POINT) {
    if matches!(side, Side::Link(_) | Side::LinkHead) {
        return link_side::show_menu(hwnd, side, pt);
    }
    // 메뉴가 떠 있는 동안 뒤에서 읽기가 끝나 줄 번호가 밀릴 수 있다: 대상은 메뉴를 열기 전에 경로로 잡아 둔다
    let Some((loc, tw, target)) = with_app(|a| a.side_path(side).map(|l| (l, a.side_twisty(side), a.tree_target(side)))).flatten() else { return };
    let mut items = vec![(1, "열기(&O)"), (2, "새 탭에서 열기(&B)")];
    // 폴더 트리를 펼치고 접는다 (#149)
    match tw {
        Twisty::Closed => items.extend([(0, ""), (3, "펼치기(&E)")]),
        Twisty::Open => items.extend([(0, ""), (3, "접기(&E)")]),
        Twisty::None => {}
    }
    let cmd = fav_ui::popup_menu(hwnd, pt, &items);
    with_app(|a| match cmd {
        1 | 2 => {
            a.open_loc(a.active, loc, cmd == 2, true);
            a.close_peek();
        }
        3 => {
            if let Some((root, path)) = &target {
                a.tree_toggle_at(root, path, tw == Twisty::Closed);
            }
        }
        _ => {}
    });
}

/// 폴더 트리 줄 안의 아이콘 왼쪽 (줄 바탕 왼쪽에서, row_w: 줄 너비). 깊이마다 들여 쓰고, 그 앞 INDENT 자리에 접기 표시가 온다.
/// 깊은 폴더도 이름이 TREE_NAME_MIN만큼은 보이게, 그보다 깊으면 더 들여 쓰지 않는다
pub(super) fn tree_icon_l(depth: usize, row_w: f32) -> f32 {
    let most = (row_w - ROW_PAD - ICON - SP_S - TREE_NAME_MIN).max(INDENT);
    ROW_PAD + (depth as f32 * INDENT).min(most)
}

/// 폴더 트리 줄에서 이름에 남길 너비 (들여쓰기를 멈추는 기준)
const TREE_NAME_MIN: f32 = 96.0;

/// 뿌리 줄(내 PC·늘 보이는 곳)의 접기 표시 자리: 줄 오른쪽 끝 (아이콘 줄을 고정한 곳·즐겨찾기와 맞추려고 앞에 두지 않는다)
pub(super) fn root_twisty_rect(r: R) -> R {
    R::new(r.r - SP_S - ICON, r.t, r.r - SP_S, r.b)
}

/// 줄 안에서 이름이 시작하는 x (아이콘·접기 표시 다음). 그룹 안 항목은 들여 쓴다
fn label_x(row: Row) -> f32 {
    match row {
        Row::Item { group: Some(_), .. } => LABEL_L + INDENT,
        _ => LABEL_L,
    }
}

/// 줄의 이름 바꾸기 입력 상자 자리: 이름 시작(lx)보다 조금 왼쪽부터 (그리기와 입력 상자 놓기가 같은 자리를 쓴다)
fn rename_box(r: R, lx: f32) -> R {
    R::new(lx - SP_XS, r.t + EDIT_INSET_Y, r.r - SP_S, r.b - EDIT_INSET_Y)
}


/// 사이드바 줄의 폴더와 탭의 위치가 같은 곳인가 (Windows 경로는 대소문자를 가리지 않는다)
fn same_place(a: &Location, b: &Location) -> bool {
    match (a, b) {
        (Location::Dir(x), Location::Dir(y)) => util::eq_path(x, y),
        (Location::Computer, Location::Computer) => true,
        _ => false,
    }
}
