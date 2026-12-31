//! 화면 계산과 그리기 도우미: Windows와 맥이 함께 쓴다 (치수·규칙이 한 벌이라 두 화면이 어긋나지 않는다).
//! 그리는 방법은 `Canvas`로 받는다 (Windows Direct2D `gfx.rs`, 맥 Core Graphics `mac/gfx.rs`)

use crate::draw::{Color, Font, R};
use crate::pane::{Location, SortKey, ViewMode};
use crate::palette::{FOCUS_W, R_ROW, Theme, alpha, mix};
use crate::util;

pub mod commands;
pub mod menu;
pub mod paint;
pub mod preview_card;
pub mod preview_pane;
pub mod rail;
pub mod sections;
pub mod side_flow;
pub mod start;
pub mod link_board;
pub mod link_menu;
pub mod tab_pick;
pub mod tips;
#[cfg(test)]
pub(crate) mod test_canvas;
pub mod toolbar;
pub mod ws_carousel;
pub mod ws_switch;

/// 공통 화면 코드가 쓰는 그리기 (각 OS의 Gfx가 같은 이름의 메서드로 구현한다)
pub trait Canvas {
    fn fill(&self, r: R, c: Color);
    fn fill_round(&self, r: R, radius: f32, c: Color);
    fn stroke_round(&self, r: R, radius: f32, c: Color, width: f32);
    fn text(&self, s: &str, r: R, f: Font, c: Color);
    /// 파일 이름처럼 UTF-16으로 가진 글자 (Windows는 바꾸지 않고 바로 그린다)
    fn text_w(&self, s: &[u16], r: R, f: Font, c: Color) {
        self.text(&String::from_utf16_lossy(s), r, f, c)
    }
    fn measure(&self, s: &str, f: Font) -> f32;
    /// 파일 이름을 폭 max_w에 맞춘 글자와 줄였는지: 자모로 나뉜 한글은 합쳐 보이고(typo::display_name),
    /// 넘치면 가운데를 줄여 확장자를 남긴다(typo::middle_ellipsis). 그리는 쪽이 결과를 캐시해도 된다
    fn fit_name(&self, name: &[u16], max_w: f32) -> (String, bool) {
        let raw = String::from_utf16_lossy(name);
        let shown = crate::typo::display_name(&raw);
        crate::typo::fit_name(&shown, max_w, |s| self.measure(s, Font::Name))
    }
    /// 아이콘 글자 (Segoe 번호, 맥은 SF Symbols로 바꿔 그린다). small은 10px, 아니면 16px
    fn glyph(&self, code: u16, r: R, small: bool, c: Color);
    fn glyph_font(&self, code: u16, r: R, f: Font, c: Color);
    /// 크기(한 변 px)를 직접 준 아이콘 (작업 공간 회전판의 타일처럼 정해진 세 크기에 맞지 않는 곳).
    /// 도형으로 그리는 쪽(Windows)은 그 크기로 그리고, 아니면 가까운 크기의 아이콘 글자로 그린다
    fn glyph_sized(&self, code: u16, r: R, size: f32, c: Color) {
        self.glyph_font(code, r, if size < 11.0 { Font::GlyphSmall } else if size < 14.0 { Font::GlyphMid } else { Font::Glyph }, c)
    }
    /// SVG 경로 그림 (시작 화면의 기능 카드): 폭 view짜리 판을 r의 왼쪽 위에 맞춰 r의 폭만큼 키워 그린다. width는 판 좌표의 선 굵기.
    /// 도형을 그리지 못하는 쪽은 비워 둔다
    fn line_art(&self, _paths: &[(crate::icons::Paint, &'static str)], _view: f32, _r: R, _width: f32, _c: Color) {}
    /// r 밖에는 그리지 않는다 (unclip까지)
    fn clip(&self, r: R);
    fn unclip(&self);
}

/// 아이콘 글자 번호 (Segoe Fluent Icons / Segoe MDL2 Assets)
pub mod glyph {
    pub const G_BACK: u16 = 0xE72B;
    pub const G_FWD: u16 = 0xE72A;
    pub const G_UP: u16 = 0xE74A;
    /// 도구 막대의 새로 고침 (둥근 화살표)
    pub const G_REFRESH: u16 = 0xE72C;
    /// 도구 막대의 뒤로: 왼쪽 꺾쇠 (앞으로는 G_CHEVRON, 위로는 G_SORT_UP)
    pub const G_CHEVRON_LEFT: u16 = 0xE76B;
    pub const G_ADD: u16 = 0xE710;
    pub const G_CLOSE: u16 = 0xE8BB;
    pub const G_CHEVRON: u16 = 0xE76C;
    pub const G_CHECK: u16 = 0xE73E;
    pub const G_STAR_FILL: u16 = 0xE735;
    pub const G_SORT_UP: u16 = 0xE70E;
    pub const G_SORT_DOWN: u16 = 0xE70D;
    pub const G_NEW_FOLDER: u16 = 0xE8F4;
    pub const G_HIDDEN: u16 = 0xE7B3;
    pub const G_FILTER: u16 = 0xE71C;
    pub const G_LIST: u16 = 0xE8FD;
    pub const G_GRID: u16 = 0xF0E2;
    pub const G_CHEVRON_DOWN: u16 = G_SORT_DOWN;
    pub const G_SETTINGS: u16 = 0xE713;
    pub const G_MORE: u16 = 0xE712;
    pub const G_STAR: u16 = 0xE734;
    pub const G_SEARCH: u16 = 0xE721;
    pub const G_PREVIEW: u16 = 0xE90D;
    pub const G_PLACES: u16 = 0xE8B7;
    pub const G_PIN: u16 = 0xE718;
    /// 채운 핀의 안쪽 (바늘이 없어 G_PIN을 겹쳐 그린다: draw_pin)
    pub const G_PIN_FILL: u16 = 0xE841;
    /// 책갈피(즐겨찾기), 빈 것과 채운 것. Segoe 아이콘 글꼴에 없는 모양이라 글꼴에 없는 번호를 쓴다:
    /// Windows는 이 번호를 받으면 직접 그리고, 맥은 SF Symbols로 그린다
    pub const G_BOOKMARK: u16 = 0xFFF0;
    pub const G_BOOKMARK_FILL: u16 = 0xFFF1;
    /// 눈 (자동 미리 보기)
    pub const G_EYE: u16 = 0xE890;
    /// 감은 눈 (숨김 항목을 숨겨 둔 상태)
    pub const G_EYE_OFF: u16 = 0xED1A;
    /// 자동 미리 보기 단추 (Segoe의 '미리 보기')
    pub const G_AUTO_PREVIEW: u16 = 0xE8A1;
    /// 크게 보기·작게 보기 (미리 보기 카드)
    pub const G_EXPAND: u16 = 0xE740;
    pub const G_SHRINK: u16 = 0xE73F;
    /// 복사 (경로 줄의 경로 복사 단추)
    pub const G_COPY: u16 = 0xE8C8;
    /// 창 단추: 최소화·최대화·이전 크기·닫기. 사카두 아이콘(icons.rs)으로만 그리는 번호 (아이콘 글꼴 밖)
    pub const G_WIN_MINIMIZE: u16 = 0xFFE0;
    pub const G_WIN_MAXIMIZE: u16 = 0xFFE1;
    pub const G_WIN_RESTORE: u16 = 0xFFE2;
    pub const G_WIN_CLOSE: u16 = 0xFFE3;
    /// 링크 (폴더 둘을 이은 링크, 메뉴·설정의 링크)
    pub const G_LINK: u16 = 0xE71B;
    /// 폴더 셋 이상을 이은 링크 (link_menu::link_glyph)
    pub const G_LINK_MANY: u16 = 0xFFE4;
}
use glyph::*;

// ---------- 디자인 단계 (docs/design-rules.md 4장). 그리기 코드는 숫자 대신 이 이름을 쓴다 ----------

/// 간격: 붙어 있는 것 사이 (선택 줄 틈, 둥근 판의 바깥 띠)
pub const SP_HAIR: f32 = 2.0;
/// 간격: 한 덩어리 안
pub const SP_XS: f32 = 4.0;
/// 간격: 같은 묶음의 이웃 (아이콘과 글자, 줄 안쪽 여백)
pub const SP_S: f32 = 8.0;
/// 간격: 줄·카드 안 글 시작
pub const SP_M: f32 = 12.0;
/// 간격: 서로 다른 묶음 사이
pub const SP_L: f32 = 16.0;
/// 간격: 큰 묶음 사이 (구역 이름 위)
pub const SP_XL: f32 = 24.0;
/// 기본 아이콘 크기
pub const ICON: f32 = 16.0;
/// 창 왼쪽 위 앱 로고(설정 단추)의 크기
pub const LOGO_SIZE: f32 = 24.0;
/// 투명도: 마우스를 올린 겹침
pub const A_HOVER: f32 = 0.06;
/// 투명도: 누르는 중·끌어 놓을 자리
pub const A_PRESS: f32 = 0.10;
/// 투명도: 꺼진 것, 연결이 끊긴 목록 덮개
pub const A_DISABLED: f32 = 0.40;
/// 칸 안 목록의 오른쪽 여백: 스크롤 막대(10)와 틈 6. 줄 바탕·구분선·열이 여기서 끝난다
pub const LIST_R_INSET: f32 = SP_L;
/// 그림자: 칸·카드 (깊이, 세기)
pub const SHADOW_S: (f32, f32) = (6.0, 0.06);
/// 그림자: 떠 있는 판 (메뉴, 끄는 카드, 떠 있는 사이드바)
pub const SHADOW_M: (f32, f32) = (16.0, 0.12);

/// 칸 영역 위 작업 줄 (칸 나누기·숨김·미리 보기·창 단추). 빈 곳은 창을 끄는 제목 줄 역할도 한다
/// 창 위쪽 도구 막대 높이 (ui::toolbar)
pub const WORKBAR_H: f32 = 52.0;
pub const MARGIN: f32 = 8.0;
pub const GAP: f32 = 8.0;
/// 칸 맨 위 칩 줄 (탭 칩, 새 탭, 오른쪽에 항목 수 또는 필터 칩)
pub const HEAD_H: f32 = 44.0;
/// 칩 줄 아래 경로 줄 (경로, 책갈피)
pub const PATH_H: f32 = 28.0;
pub const HEADER_H: f32 = 28.0;
/// 목록 줄 (2026-12-17: 28 → 32. 글자를 14로 키우며 줄 사이를 넉넉하게)
pub const ROW_H: f32 = 32.0;
pub const SCROLL_W: f32 = 10.0;
/// 칸 카드의 모서리
pub const RADIUS: f32 = 14.0;
pub const CHEV_W: f32 = 16.0;
pub const CRUMB_PAD: f32 = 8.0;

// 사이드바의 치수
/// 작업 공간 레일 너비. 패널이나 칸 영역은 그 오른쪽부터
pub const BAR_W: f32 = 44.0;
pub const SIDE_ROW_H: f32 = 32.0;
/// 사이드바 줄: 줄 왼쪽에서 이름이 시작하는 x (여백 8 + 아이콘 16 + 간격 8)
pub const SIDE_LABEL_L: f32 = SP_S + ICON + SP_S;
/// 사이드바 줄의 모서리
pub const R_SIDE_ROW: f32 = crate::palette::R_ROW;
/// 그룹 안 항목의 들여쓰기
pub const INDENT: f32 = 20.0;
/// 사이드바 패널 머리 줄 (작업 공간 이름, 핀). 이름 줄 28에 아래 여백 4
pub const SIDE_HEADER_H: f32 = 32.0;
/// 사이드바 구역 이름 줄 ("모든 공간")
pub const SIDE_LABEL_H: f32 = 28.0;
/// 사이드바 줄 안의 왼쪽 여백 (줄 왼쪽 → 16px 아이콘)
pub const SIDE_ROW_PAD: f32 = SP_S;
/// 이 공간에 고정한 것이 없을 때의 안내 자리 (작은 글 두 줄)
pub const SIDE_HINT_H: f32 = 40.0;
/// 고정 목록과 '모든 공간' 사이의 구분 줄: 위아래 간격(8)과 그 가운데의 가는 선(1). 글자는 없다
pub const SIDE_DIVIDER_H: f32 = SP_S + 1.0 + SP_S;
/// 사이드바 Link 구역(#168)의 머리글 위 간격: 바로 위 즐겨찾기 줄과 떨어뜨린다
pub const SIDE_SECTION_GAP: f32 = SP_S;
/// 늘 보이는 드라이브 줄의 용량 막대 (오른쪽 끝)
pub const SIDE_GAUGE_W: f32 = 40.0;
pub const SIDE_GAUGE_H: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    One,
    TwoV,
    TwoH,
    Three,
    Four,
}

impl Layout {
    pub const ALL: [Layout; 5] = [Layout::One, Layout::TwoV, Layout::TwoH, Layout::Three, Layout::Four];

    pub fn count(self) -> usize {
        match self {
            Layout::One => 1,
            Layout::TwoV | Layout::TwoH => 2,
            Layout::Three => 3,
            Layout::Four => 4,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&l| l == self).unwrap_or(0)
    }
}

pub fn split_points(a: R, split: (f32, f32)) -> (f32, f32) {
    (a.l + (a.w() - GAP) * split.0, a.t + (a.h() - GAP) * split.1)
}

pub fn pane_rects(a: R, split: (f32, f32), layout: Layout) -> Vec<(usize, R)> {
    let (xm, ym) = split_points(a, split);
    match layout {
        Layout::One => vec![(0, a)],
        Layout::TwoV => vec![(0, R::new(a.l, a.t, xm, a.b)), (1, R::new(xm + GAP, a.t, a.r, a.b))],
        Layout::TwoH => vec![(0, R::new(a.l, a.t, a.r, ym)), (1, R::new(a.l, ym + GAP, a.r, a.b))],
        Layout::Three => vec![
            (0, R::new(a.l, a.t, xm, a.b)),
            (1, R::new(xm + GAP, a.t, a.r, ym)),
            (2, R::new(xm + GAP, ym + GAP, a.r, a.b)),
        ],
        Layout::Four => vec![
            (0, R::new(a.l, a.t, xm, ym)),
            (1, R::new(xm + GAP, a.t, a.r, ym)),
            (2, R::new(a.l, ym + GAP, xm, a.b)),
            (3, R::new(xm + GAP, ym + GAP, a.r, a.b)),
        ],
    }
}

pub fn splitters(a: R, split: (f32, f32), layout: Layout) -> (Option<R>, Option<R>) {
    let (xm, ym) = split_points(a, split);
    let sx = matches!(layout, Layout::TwoV | Layout::Three | Layout::Four).then(|| R::new(xm, a.t, xm + GAP, a.b));
    let sy = match layout {
        Layout::TwoH | Layout::Four => Some(R::new(a.l, ym, a.r, ym + GAP)),
        Layout::Three => Some(R::new(xm + GAP, ym, a.r, ym + GAP)),
        _ => None,
    };
    (sx, sy)
}

/// 가로·세로 나눔선이 만나는 곳 (4칸은 가운데, 3칸은 T자). 여기를 끌면 두 선이 함께 움직인다.
/// 잡기 쉽게 둘레를 4씩 넓힌다 (칸 카드의 둥근 모서리 바깥이라 칸의 것을 가리지 않는다)
pub fn split_cross(a: R, split: (f32, f32), layout: Layout) -> Option<R> {
    matches!(layout, Layout::Three | Layout::Four).then(|| {
        let (xm, ym) = split_points(a, split);
        R::new(xm - 4.0, ym - 4.0, xm + GAP + 4.0, ym + GAP + 4.0)
    })
}

/// 열 너비의 범위
pub const COL_MIN: f32 = 60.0;
pub const COL_MAX: f32 = 400.0;

/// 열 머리글의 경계를 d만큼 왼쪽으로 끌었다 (오른쪽이면 음수). 열은 오른쪽 끝에 붙어 있어(columns), 끄는 선만 따라가고
/// 다른 선은 그대로 두려면 선 오른쪽 열(col)이 넓어지는 만큼 왼쪽 열(prev)이 좁아져야 한다 (탐색기처럼 그 선만 움직인다).
/// 왼쪽에 다른 열이 없으면(이름과 사이의 선) 이름 칸이 받는다. 열은 COL_MIN~COL_MAX
pub fn drag_column(start: [f32; 3], col: usize, prev: Option<usize>, d: f32) -> [f32; 3] {
    let mut w = start;
    match prev {
        None => w[col] = (start[col] + d).clamp(COL_MIN, COL_MAX),
        Some(p) => {
            let lo = (COL_MIN - start[col]).max(start[p] - COL_MAX);
            let hi = (COL_MAX - start[col]).min(start[p] - COL_MIN);
            let d = d.clamp(lo, hi.max(lo));
            w[col] = start[col] + d;
            w[p] = start[p] - d;
        }
    }
    w
}

pub struct PaneGeom {
    /// 칩 줄 (탭 칩, 새 탭, 오른쪽 항목 수·필터 칩)
    pub head: R,
    /// 경로 줄 왼쪽의 이동 단추 (Chrome::nav). 폭 0이면 없다 (좁은 칸에서는 새로 고침, 위로 순서로 빠진다)
    pub back: R,
    pub fwd: R,
    pub up: R,
    pub refresh: R,
    /// 경로 글자 자리 (주소 입력 상자도 여기에 놓인다)
    pub crumb: R,
    /// 경로 조각을 그리는 곳 (오른쪽 끝 책갈피를 뺀 자리)
    pub crumbs: R,
    /// 경로 오른쪽 끝: 즐겨찾기 책갈피. 폭 0이면 없다 (아래쪽 줄이 있는 짜임에는 없다)
    pub star: R,
    /// 보기 방식 단추 (모양 그림과 작은 아래 화살표): 아래쪽 줄 오른쪽, 없으면 경로 줄의 책갈피 앞. 폭 0이면 없다
    pub view: R,
    /// 경로 바로 오른쪽: 경로 복사 단추 (Chrome::copy). 폭 0이면 없다
    pub copy: R,
    pub header: R,
    pub list: R,
    /// 칸 아래쪽 줄 (Chrome::foot): 개수·선택 크기와 보기 방식 단추. 없으면 높이 0 (칸 아래 끝)
    pub foot: R,
    /// 아래쪽 줄의 글자 자리 (보기 방식 단추 앞까지)
    pub status: R,
}

/// 칸 짜임의 차이. Windows는 #181 짜임(경로 왼쪽 이동 단추, 아래쪽 줄)이고,
/// 예전 맥 시제품(src/mac)은 그 전 짜임(경로 오른쪽 보기 단추·책갈피, 이동 단추는 도구 막대)을 그대로 쓴다
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chrome {
    /// 경로 바로 오른쪽 경로 복사 단추
    pub copy: bool,
    /// 경로 줄 왼쪽의 뒤로·앞으로·위로·새로 고침
    pub nav: bool,
    /// 칸 아래쪽 줄 (개수·선택 크기·보기 단추). 이때 경로 줄의 보기 단추·책갈피는 없다
    pub foot: bool,
}

impl Chrome {
    pub const WINDOWS: Chrome = Chrome { copy: true, nav: true, foot: true };
    /// #181 전 짜임 (맥 시제품)
    pub const LEGACY: Chrome = Chrome { copy: false, nav: false, foot: false };
    /// 이 OS에서 쓰는 짜임
    pub const PLATFORM: Chrome = if cfg!(windows) { Chrome::WINDOWS } else { Chrome::LEGACY };
}

/// 경로 줄에 경로 복사 단추를 둘지. Windows만 (맥 앱은 따로 간다)
pub const PATH_COPY: bool = Chrome::PLATFORM.copy;
/// 경로 줄 이동 단추 하나의 폭 (높이는 경로 줄 그대로: 누르는 자리 28 × 28)
pub const NAV_W: f32 = 28.0;
/// 칸 아래쪽 줄의 높이
pub const FOOT_H: f32 = 24.0;

/// 이 OS의 짜임으로 칸 안 자리 (geom_with)
pub fn geom(r: R) -> PaneGeom {
    geom_with(r, Chrome::PLATFORM)
}

/// 칸 안 자리. 위에서부터 칩 줄, 경로 줄, 열 머리, 목록, (아래쪽 줄).
/// 경로 줄: (이동 단추,) 경로 조각, (경로 복사 단추,) (아래쪽 줄이 없으면 보기 방식 단추, 책갈피)
pub fn geom_with(r: R, c: Chrome) -> PaneGeom {
    let head = R::new(r.l, r.t, r.r, r.t + HEAD_H);
    let path = R::new(r.l, head.b, r.r, head.b + PATH_H);
    let (t, b) = (path.t + SP_HAIR, path.b - SP_HAIR);
    let zero = |x: f32| R::new(x, t, x, b);
    // 이동 단추: 줄 바탕과 같은 선(8)에서 붙여 놓는다
    let nav = |i: f32| R::new(path.l + SP_S + i * NAV_W, path.t, path.l + SP_S + (i + 1.0) * NAV_W, path.b);
    let none = R::new(path.l, path.t, path.l, path.b);
    let (back, fwd) = if c.nav { (nav(0.0), nav(1.0)) } else { (none, none) };
    let (mut up, mut refresh) = if c.nav { (nav(2.0), nav(3.0)) } else { (none, none) };
    // 책갈피: 24×24 단추. 그림의 오른쪽 끝이 목록의 오른쪽 여백(16)과 맞는다. 아래쪽 줄이 있으면 경로 줄에는 보기 단추·책갈피가 없다
    let end = path.r - SP_M;
    let (mut star, mut view) = if c.foot {
        (zero(end), zero(end))
    } else {
        let star = R::new(end - SP_XL, t, end, b);
        (star, R::new(star.l - SP_XS - VIEW_W, t, star.l - SP_XS, b))
    };
    // 경로 복사: 책갈피와 같은 24×24 단추를 경로 바로 오른쪽에
    let anchor = if c.foot { end + SP_XS } else { view.l };
    let mut copy = if c.copy { R::new(anchor - SP_XS - SP_XL, t, anchor - SP_XS, b) } else { zero(anchor) };
    // 경로 글자가 시작하는 곳: 이동 단추 뒤, 없으면 목록의 아이콘과 같은 선(16) (조각 바탕은 그보다 CRUMB_PAD 앞)
    let crumb_l = |up: R, refresh: R| [refresh, up, fwd].into_iter().find(|b| b.w() > 0.0).map_or(path.l + SP_L - CRUMB_PAD, |b| b.r + SP_XS);
    let crumb_r = |copy: R, view: R, star: R| [copy, view, star].into_iter().find(|r| r.w() > 0.0).map_or(star.l, |r| r.l) - SP_XS;
    let narrow = |copy: R, view: R, star: R, up: R, refresh: R| crumb_r(copy, view, star) - crumb_l(up, refresh) < PATH_MIN_W;
    // 좁은 칸: 경로가 PATH_MIN_W보다 좁아지면 경로 복사, (새로 고침, 위로,) (보기 방식 단추, 책갈피) 순서로 뺀다.
    // 뒤로·앞으로는 늘 남는다. 폭 0이면 그리지도 누르지도 않는다 (단축키로는 된다)
    if narrow(copy, view, star, up, refresh) {
        copy = zero(copy.r);
    }
    if c.nav && narrow(copy, view, star, up, refresh) {
        refresh = R::new(refresh.l, path.t, refresh.l, path.b);
    }
    if c.nav && narrow(copy, view, star, up, refresh) {
        up = R::new(up.l, path.t, up.l, path.b);
    }
    if !c.foot && narrow(copy, view, star, up, refresh) {
        view = zero(star.l);
    }
    if !c.foot && narrow(copy, view, star, up, refresh) {
        star = zero(end);
        view = zero(star.l);
    }
    let l = crumb_l(up, refresh);
    let crumb = R::new(l, t, crumb_r(copy, view, star).max(l), b);
    let crumbs = crumb;
    let header = R::new(r.l, path.b, r.r, path.b + HEADER_H);
    let foot = if c.foot { R::new(r.l, (r.b - FOOT_H).max(header.b), r.r, r.b) } else { R::new(r.l, r.b, r.r, r.b) };
    if c.foot {
        view = R::new(foot.r - SP_M - VIEW_W, foot.t + SP_HAIR, foot.r - SP_M, foot.b - SP_HAIR);
    }
    let status = R::new(foot.l + SP_L, foot.t, (view.l - SP_S).max(foot.l + SP_L), foot.b);
    // 목록 아래 8: 둥근 모서리(아래쪽 줄이 없을 때)나 아래쪽 줄에 항목이 닿지 않게 띄우고, 자세히 보기의 가로 스크롤 막대가 놓인다 (hbar)
    let list = R::new(r.l, header.b, r.r, (foot.t - SP_S).max(header.b));
    PaneGeom { head, back, fwd, up, refresh, crumb, crumbs, star, view, copy, header, list, foot, status }
}

/// 경로 줄의 보기 방식 단추 폭
pub const VIEW_W: f32 = 44.0;

/// 경로 입력 상자 자리: 경로 자리가 너무 좁으면 책갈피 자리까지 덮는다
pub fn addr_rect(g: &PaneGeom) -> R {
    if g.crumb.w() >= ADDR_MIN_W { g.crumb } else { R::new(g.crumb.l, g.crumb.t, g.star.r.max(g.crumb.r), g.crumb.b) }
}

/// 경로 입력 상자의 가장 좁은 폭
pub const ADDR_MIN_W: f32 = 80.0;

/// 경로 조각에 남길 가장 좁은 폭. 이보다 좁아지면 책갈피를 덜어 낸다
pub const PATH_MIN_W: f32 = 96.0;

/// 필터 칩 자리 (칩 줄 오른쪽 끝)
pub fn filter_chip(g: &PaneGeom) -> R {
    let w = (g.head.w() * 0.4).clamp(150.0, 240.0).min((g.head.w() - 22.0).max(0.0));
    R::new(g.head.r - SP_S - w, g.head.t + SP_S, g.head.r - SP_S, g.head.b - SP_S)
}

/// 칩 줄의 돋보기(이 폴더에서 찾기) 폭
pub const FIND_W: f32 = 28.0;

/// 칩 줄의 돋보기 자리: 오른쪽 자리(right: 필터 칩, 없으면 오른쪽 끝의 폭 0 자리) 바로 왼쪽.
/// 칸이 좁아 탭 칩 하나와 새 탭(+) 자리가 남지 않으면 없다
pub fn find_button(g: &PaneGeom, right: R) -> Option<R> {
    let r = R::new(right.l - SP_XS - FIND_W, g.head.t + SP_S, right.l - SP_XS, g.head.b - SP_S);
    (r.l - SP_S >= g.head.l + SP_S + CHIP_MIN + 32.0).then_some(r)
}

/// 칩 줄에서 탭 칩과 새 탭(+)이 놓일 곳: 왼쪽 여백 8, 오른쪽은 항목 수·필터 칩 자리(right)를 뺀 곳
pub fn chip_strip(g: &PaneGeom, right: f32) -> R {
    let l = g.head.l + SP_S;
    // 칸이 내준 폭 안에서만: 좁으면 폭 0까지 줄어든다 (예전에는 100을 고집해 항목 수·필터 자리와 겹쳤다)
    R::new(l, g.head.t + SP_S, (g.head.r - SP_S - right - SP_S).max(l), g.head.b - SP_S)
}

pub struct Cols {
    pub name: (f32, f32),
    pub modified: Option<(f32, f32)>,
    pub kind: Option<(f32, f32)>,
    pub size: Option<(f32, f32)>,
}

impl Cols {
    /// 지금 보이는 열 폭 (날짜, 유형, 크기). 숨은 열은 정해 둔 폭(saved) 그대로.
    /// 열 경계 끌기는 여기서 시작한다: 칸에 맞춰 줄어든 열을 정해 둔 폭에서 끌기 시작하면 한참 끌어도 선이 움직이지 않는다
    pub fn widths(&self, saved: [f32; 3]) -> [f32; 3] {
        let shown = self.resizable();
        std::array::from_fn(|i| shown[i].map_or(saved[i], |(l, r)| r - l))
    }

    /// 너비 조절 가능한 열(수정한 날짜, 유형, 크기)의 범위
    pub fn resizable(&self) -> [Option<(f32, f32)>; 3] {
        [self.modified, self.kind, self.size]
    }
}

/// 이름 열에 남겨 둘 가장 좁은 폭 (아이콘과 몇 글자)
pub const NAME_COL_MIN: f32 = 124.0;
/// 줄어든 날짜·유형·크기 열의 가장 좁은 폭 (끌어서 줄일 수 있는 가장 좁은 폭과 같다)
pub const COL_FIT_MIN: f32 = COL_MIN;

/// 좁은 칸에서는 유형 → 크기 → 날짜 순으로 열을 숨긴다 (보고서는 날짜로 찾으니 날짜를 가장 오래 남긴다).
/// w는 사용자가 정해 둔 폭(날짜, 유형, 크기)이고, 여기서 정하는 것은 이 칸에 지금 적용할 폭이다:
/// 보이는 열을 다 놓으면 이름 열이 NAME_COL_MIN보다 좁아질 때는 같은 비율로 줄이고, 그래도 모자라면 같은 순서로 더 숨긴다.
/// 정해 둔 폭은 건드리지 않으므로 칸을 다시 넓히면 그대로 돌아온다. 머리글·줄·열 경계 끌기가 모두 이 결과를 쓴다
pub fn columns(list: R, w: [f32; 3]) -> Cols {
    let right = list.r - LIST_R_INSET;
    let width = list.w();
    // 보이는 열 (날짜, 유형, 크기)
    let mut on = [width >= 300.0, width >= 590.0, width >= 460.0];
    let room = (right - (list.l + NAME_COL_MIN)).max(0.0);
    let mut fit = w;
    // 숨기는 순서: 유형, 크기, 날짜
    for hide in [None, Some(1), Some(2), Some(0)] {
        if let Some(i) = hide {
            on[i] = false;
        }
        let want: f32 = (0..3).filter(|&i| on[i]).map(|i| w[i]).sum();
        fit = w;
        if want <= room {
            break;
        }
        let k = room / want;
        let shrunk = w.map(|width| (width * k).max(COL_FIT_MIN.min(width)));
        if (0..3).filter(|&i| on[i]).map(|i| shrunk[i]).sum::<f32>() <= room + 0.01 {
            fit = shrunk;
            break;
        }
    }
    let mut x = right;
    let mut take = |i: usize| {
        on[i].then(|| {
            let c = (x - fit[i], x);
            x -= fit[i];
            c
        })
    };
    let size = take(2);
    let kind = take(1);
    let modified = take(0);
    // 이름 열: 아이콘(줄 바탕 8 + 안쪽 여백 8 = 16)보다 4 앞. 머리글 '이름'은 이 열의 8 안쪽, 곧 아이콘과 같은 16에서 시작한다
    Cols { name: (list.l + SP_M, x.max(list.l + SP_M)), modified, kind, size }
}

/// 가로 스크롤(wide)일 때 이름 열에 남기는 폭: 이보다 좁아지면 열을 숨기지 않고 옆으로 넘긴다
pub const NAME_SCROLL_MIN: f32 = 200.0;
/// 가로 스크롤 막대의 두께
pub const HBAR_H: f32 = 8.0;

/// 가로 스크롤(wide)에서 이 칸에 지금 적용할 열 폭: 넘치기 전에 유형 열을 먼저 줄인다 (COL_FIT_MIN까지).
/// 유형은 아이콘·확장자로도 알 수 있지만 크기는 끝이 잘리면 단위를 잃어 틀린 값으로 읽힌다 ("66 B" → "66").
/// 정해 둔 폭은 건드리지 않으므로 칸을 넓히면 그대로 돌아온다
pub fn wide_fit(list: R, w: [f32; 3], wide: bool) -> [f32; 3] {
    let over = SP_M + NAME_SCROLL_MIN + w.iter().sum::<f32>() + LIST_R_INSET - list.w();
    if !wide || over <= 0.0 {
        return w;
    }
    [w[0], (w[1] - over).max(COL_FIT_MIN.min(w[1])), w[2]]
}

/// 자세히 보기를 가로로 넘겨야 할 때 내용 전체 폭. wide가 아니거나(좁으면 열을 숨긴다) 다 들어가면 None.
/// w는 지금 쓰는 열 폭(날짜, 유형, 크기). 유형 열을 끝까지 줄여도(wide_fit) 모자랄 때만 넘긴다
pub fn details_overflow(list: R, w: [f32; 3], wide: bool) -> Option<f32> {
    if !wide {
        return None;
    }
    let need = SP_M + NAME_SCROLL_MIN + wide_fit(list, w, true).iter().sum::<f32>() + LIST_R_INSET;
    (need > list.w() + 0.5).then_some(need)
}

/// 자세히 보기의 열 자리 (머리글·줄·열 경계 끌기가 모두 이 결과를 쓴다). 가로 스크롤(wide)이면 열을 숨기지 않고
/// wide_fit 폭으로 넓은 자리(details_list)에 놓고, 아니면 columns(좁으면 숨긴다)
pub fn details_cols(list: R, w: [f32; 3], wide: bool, hscroll: f32) -> Cols {
    if !wide {
        return columns(list, w);
    }
    let fit = wide_fit(list, w, true);
    let dl = details_list(list, w, true, hscroll);
    let right = dl.r - LIST_R_INSET;
    let size = (right - fit[2], right);
    let kind = (size.0 - fit[1], size.0);
    let modified = (kind.0 - fit[0], kind.0);
    Cols { name: (dl.l + SP_M, modified.0.max(dl.l + SP_M)), modified: Some(modified), kind: Some(kind), size: Some(size) }
}

/// 자세히 보기의 열과 줄을 놓을 자리. 넘치면 내용 폭만큼 넓은 자리를 hscroll만큼 왼쪽으로 민 것 (그리기는 list로 자른다),
/// 아니면 list 그대로. 위·아래는 list와 같아 세로 스크롤 계산은 바뀌지 않는다
pub fn details_list(list: R, w: [f32; 3], wide: bool, hscroll: f32) -> R {
    match details_overflow(list, w, wide) {
        Some(cw) => {
            let x = hscroll.clamp(0.0, cw - list.w());
            R::new(list.l - x, list.t, list.l - x + cw, list.b)
        }
        None => list,
    }
}

/// 가로로 넘길 수 있는 가장 큰 값 (넘치지 않으면 0)
pub fn max_hscroll(list: R, w: [f32; 3], wide: bool) -> f32 {
    details_overflow(list, w, wide).map_or(0.0, |cw| cw - list.w())
}

/// 자세히 보기의 가로 스크롤 막대 (트랙, 손잡이): 목록 아래 여백(칸 테두리 안 8)에 놓는다. 넘치지 않으면 None
pub fn hbar(list: R, w: [f32; 3], wide: bool, hscroll: f32) -> Option<(R, R)> {
    let cw = details_overflow(list, w, wide)?;
    let track = R::new(list.l + SP_M, list.b + 1.0, list.r - LIST_R_INSET, list.b + 1.0 + HBAR_H - 2.0);
    if track.w() <= 0.0 {
        return None;
    }
    let (x, tw) = thumb_span(track.l, track.w(), list.w(), cw, hscroll);
    Some((track, R::new(x, track.t, x + tw, track.b)))
}

/// 자세히 보기가 아닌 보기의 정렬 버튼 (기준, 이름, 자리). 머리글 줄 왼쪽부터 나란히 둔다.
/// 열이 없는 격자 위에 자세히 보기의 열 머리글이 떠 있지 않게 한다. 지금 기준에만 화살표 자리가 붙는다
pub fn sort_chips(gfx: &impl Canvas, header: R, current: SortKey) -> Vec<(SortKey, &'static str, R)> {
    const KEYS: [(SortKey, &str); 4] = [(SortKey::Name, "이름"), (SortKey::Modified, "수정한 날짜"), (SortKey::Type, "유형"), (SortKey::Size, "크기")];
    let mut x = header.l + SP_S;
    KEYS.iter()
        .map(|&(key, label)| {
            let w = gfx.measure(label, Font::Normal) + if key == current { SP_M * 2.0 + ICON } else { SP_M * 2.0 };
            let r = R::new(x, header.t + SP_XS, x + w, header.b - SP_XS);
            x = r.r + SP_XS;
            (key, label, r)
        })
        // 좁은 칸에서는 다 들어가는 칩만 (끝에서 잘린 칩은 무엇인지 읽히지 않는다)
        .take_while(|(_, _, r)| r.r <= header.r - SP_S)
        .collect()
}

/// 줄어든 탭 칩의 가장 좁은 폭
pub const CHIP_MIN: f32 = 64.0;

/// 탭 칩 자리. 다 들어가면 칩마다 이름 길이(natural)대로 둔다. 넘치면 지금 탭(active)은 제 폭을 지키고
/// 나머지가 남는 폭을 고르게 나눈다(짧은 이름은 늘리지 않는다). 그래도 넘치면 지금 탭이 보이는 만큼만 보이고
/// 나머지는 폭 0으로 양 끝에 둔다(그리기·누르기에서 빠짐). 가려진 칩이 있는 쪽 끝에는 그 표시(tab_more)가 놓일 자리를 비운다.
/// 새 탭(+)은 늘 보이는 칩(과 그 표시) 바로 뒤
pub fn tab_rects(strip: R, natural: &[f32], active: usize) -> Vec<R> {
    let n = natural.len();
    if n == 0 {
        return Vec::new();
    }
    let avail = strip.w() - 32.0;
    let total = natural.iter().sum::<f32>() + CHIP_GAP * (n - 1) as f32;
    let place = |widths: &mut dyn Iterator<Item = (usize, f32)>, l: f32, end_pad: f32, first: usize, shown: usize| -> Vec<R> {
        let mut out = vec![R::new(strip.l, strip.t, strip.l, strip.b); n];
        let mut x = l;
        for (i, w) in widths {
            out[i] = R::new(x, strip.t, x + w, strip.b);
            x += w + CHIP_GAP;
        }
        // 가려진 칩: 앞쪽은 칩 줄 왼쪽 끝, 뒤쪽은 마지막 칩(과 표시) 오른쪽 끝에 폭 0으로
        let end = (x - CHIP_GAP).max(l) + end_pad;
        for (i, r) in out.iter_mut().enumerate() {
            if i >= first + shown {
                *r = R::new(end, strip.t, end, strip.b);
            }
        }
        out
    };
    if total <= avail {
        return place(&mut natural.iter().copied().enumerate(), strip.l, 0.0, 0, n);
    }
    let active = active.min(n - 1);
    // 가려진 칩이 있는 쪽의 표시 자리를 빼면 보이는 칩이 줄어 다른 쪽에도 가려진 칩이 생길 수 있다: 자리가 정해질 때까지 다시 센다
    // (빼는 자리는 늘기만 하므로 많아야 세 번)
    let more = TAB_MORE_W + CHIP_GAP;
    let (mut left, mut right) = (0.0, 0.0);
    loop {
        let avail = avail - left - right;
        // 지금 탭은 제 폭 (다른 탭이 있으면 칩 하나 놓을 자리는 남기고, 하나뿐이면 남는 폭을 다 쓴다)
        let keep = if n > 1 { CHIP_MIN + CHIP_GAP } else { 0.0 };
        let cur_w = natural[active].min((avail - keep).max(CHIP_MIN)).min(avail.max(0.0));
        let rest = avail - cur_w - CHIP_GAP;
        // 나머지 칩을 가장 좁게 줄였을 때 몇 개 들어가나 (나눗셈 오차로 하나 덜 들어간다고 보지 않게 조금 여유를 둔다)
        let others = (((rest + CHIP_GAP) / (CHIP_MIN + CHIP_GAP) + 0.001).floor().max(0.0) as usize).min(n - 1);
        // 다른 칩이 들어갈 자리가 없으면 그 자리까지 지금 탭이 쓴다
        let cur_w = if others == 0 { natural[active].min(avail.max(0.0)) } else { cur_w };
        let shown = others + 1;
        let first = (active + 1).saturating_sub(shown).min(n - shown);
        // 표시까지 놓으면 지금 탭이 가장 좁은 폭보다 좁아지는 칸에서는 표시를 두지 않는다
        let room = strip.w() - 32.0 - 2.0 * more >= CHIP_MIN;
        let want = (if room && first > 0 { more } else { left }, if room && first + shown < n { more } else { right });
        if want != (left, right) {
            (left, right) = want;
            continue;
        }
        let w_other = if others > 0 { ((rest + CHIP_GAP) / others as f32 - CHIP_GAP).min(180.0) } else { 0.0 };
        let mut widths = (first..first + shown).map(|i| (i, if i == active { cur_w } else { natural[i].min(w_other) }));
        return place(&mut widths, strip.l + left, right, first, shown);
    }
}

/// 가려진 탭이 있다는 표시(‹ ›)의 폭. 탭의 닫기 단추와 같다
pub const TAB_MORE_W: f32 = 20.0;
/// 탭 칩 사이
const CHIP_GAP: f32 = 2.0;

/// 칩 줄에서 보이지 않는 탭이 있는 쪽 끝의 표시 자리: [앞쪽, 뒤쪽]. trs는 tab_rects의 결과. 누르면 tab_more_target으로 간다
pub fn tab_more(trs: &[R]) -> [Option<R>; 2] {
    let shown = |r: &&R| r.w() > 0.0;
    let (Some(first), Some(last)) = (trs.iter().find(shown), trs.iter().rev().find(shown)) else { return [None, None] };
    let (head, tail) = (trs[0], trs[trs.len() - 1]);
    [
        (first.l - head.l >= TAB_MORE_W).then(|| R::new(head.l, first.t, head.l + TAB_MORE_W, first.b)),
        (tail.l - last.r >= TAB_MORE_W).then(|| R::new(tail.l - TAB_MORE_W, last.t, tail.l, last.b)),
    ]
}

/// 그쪽(back: 앞쪽)에 가려진 탭의 수와 그 가운데 가장 가까운 탭
pub fn tab_more_target(trs: &[R], back: bool) -> Option<(usize, usize)> {
    let first = trs.iter().position(|r| r.w() > 0.0)?;
    let last = trs.iter().rposition(|r| r.w() > 0.0)?;
    if back { first.checked_sub(1).map(|i| (first, i)) } else { (last + 1 < trs.len()).then(|| (trs.len() - 1 - last, last + 1)) }
}

/// 탭 줄의 x에 놓았을 때 들어갈 자리. 보이는 탭만 보고 정한다:
/// 가려진 탭(폭 0)까지 세면 마지막으로 보이는 탭 바로 뒤에 놓아도 맨 끝으로 가 버린다
pub fn drop_index(trs: &[R], x: f32) -> usize {
    let mut first = 0;
    for (i, r) in trs.iter().enumerate().rev().filter(|(_, r)| r.w() > 0.0) {
        if r.cx() < x {
            return i + 1;
        }
        first = i;
    }
    first
}

/// 탭 칩의 이름에 맞춘 폭: 글자 + 양쪽 안쪽 여백 12 (+ 탭이 여럿이면 닫기 단추 자리 20). 그리기(paint_pane_head)의 글자 자리와 같다.
/// 위로는 막지 않는다: 긴 이름도 자리가 있으면 다 보이고, 모자랄 때 tab_rects가 줄인다
pub fn tab_natural_w(text_w: f32, tabs: usize) -> f32 {
    // 잰 폭 그대로면 소수점 오차로 이름이 다 들어가는데도 "새…"처럼 줄여진다 (150% 같은 배율에서 잦다): 올림하고 1을 더 둔다
    (text_w.ceil() + 1.0 + SP_M * 2.0 + if tabs > 1 { 20.0 } else { 0.0 }).max(52.0)
}

/// 탭 칩 안 오른쪽 끝의 닫기 단추
pub fn close_rect(tr: R) -> R {
    R::new(tr.r - SP_XL, tr.t + SP_XS, tr.r - SP_XS, tr.b - SP_XS)
}

pub fn add_rect(strip: R, tabs: &[R]) -> R {
    let l = tabs.iter().map(|r| r.r + SP_XS).fold(strip.l, f32::max);
    R::new(l, strip.t, l + 28.0, strip.b)
}

/// 큰 아이콘 보기의 그림 영역(DIP). 보통·아주 큰 아이콘은 VIEW_THUMBS
pub const THUMB: f32 = 96.0;
/// 타일 높이에서 그림을 뺀 나머지: 위 8 + 그림 아래 8 + 이름 두 줄(Caption 13px 맑은 고딕 줄 18 × 2) + 아래 4
pub const TILE_EXTRA: f32 = SP_S + SP_S + 36.0 + SP_XS;
/// 자세히 보기 줄: 이름 열 왼쪽에서 아이콘(4)·이름(4 + 16 + 8)까지. 줄 바탕(8)에서 보면 아이콘 8, 이름 32
pub const ROW_ICON_L: f32 = SP_XS;
pub const ROW_LABEL_L: f32 = SP_XS + ICON + SP_S;
/// 작은 아이콘·목록 칸: 칸 왼쪽(=줄 바탕)에서 아이콘 8, 이름 32 (자세히 보기와 같은 선)
pub const ICON_ICON_L: f32 = SP_S;
pub const ICON_LABEL_L: f32 = SP_S + ICON + SP_S;
/// 작은 아이콘 보기 칸 너비(남는 폭은 칸에 나눈다), 목록 보기 열 너비
pub const SMALL_W: f32 = 240.0;
pub const LIST_W: f32 = 260.0;

/// 한 칸에 무엇을 그리나
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CellKind {
    /// 자세히: 한 줄에 이름·날짜·유형·크기
    Row,
    /// 아이콘 보기: 그림(이 크기의 정사각형, DIP) 아래 이름 두 줄
    Tile(f32),
    /// 작은 아이콘·목록: 작은 아이콘 옆에 이름
    Icon,
}

/// 목록 배치. 그리기·클릭·스크롤·키 이동·네모 고르기가 모두 이것을 쓴다.
/// 목록 보기(horiz)만 위에서 아래로 채운 뒤 옆 열로 넘어가고 가로로 스크롤한다. 나머지는 왼쪽에서 오른쪽으로 채우고 세로로 스크롤
#[derive(Clone, Copy)]
pub struct Grid {
    pub ox: f32,
    pub oy: f32,
    /// 한 줄의 칸 수 (세로 스크롤)
    pub cols: usize,
    /// 한 열의 칸 수 (가로 스크롤)
    pub rows: usize,
    pub cell_w: f32,
    pub cell_h: f32,
    pub cell: CellKind,
    pub horiz: bool,
}

impl Grid {
    pub fn of(list: R, view: ViewMode) -> Grid {
        let tile = |thumb: f32, min_w: f32| {
            let usable = (list.w() - SP_S - LIST_R_INSET + SP_XS * 2.0).max(min_w);
            let cols = ((usable / min_w).floor() as usize).max(1);
            // 남는 폭을 칸에 고르게 나눠 오른쪽이 비지 않게
            // 타일 바탕은 칸 안쪽 4에서 시작해 줄 바탕과 같은 선(8)에 놓인다. 높이: 위 8 + 그림 + 8 + 이름 두 줄(16×2) + 4
            Grid { ox: list.l + SP_XS, oy: list.t + SP_XS, cols, rows: 0, cell_w: usable / cols as f32, cell_h: thumb + TILE_EXTRA, cell: CellKind::Tile(thumb), horiz: false }
        };
        match view {
            // 줄 바탕은 머리글 구분선과 같은 8px 안쪽에서 시작한다 (칸 테두리에 붙어 보이지 않게)
            ViewMode::Details | ViewMode::Tree => Grid { ox: list.l + SP_S, oy: list.t, cols: 1, rows: 0, cell_w: list.w() - SP_S - LIST_R_INSET, cell_h: ROW_H, cell: CellKind::Row, horiz: false },
            ViewMode::Huge => tile(256.0, 280.0),
            ViewMode::Large => tile(THUMB, 124.0),
            ViewMode::Medium => tile(48.0, 88.0),
            ViewMode::Small => {
                // 칸 사이 틈(4)까지 칸 폭에 넣는다: 마지막 칸의 바탕이 줄 바탕과 같은 오른쪽 끝(16)에서 끝난다
                let usable = (list.w() - SP_S - LIST_R_INSET + SP_XS).max(SMALL_W);
                let cols = ((usable / SMALL_W).floor() as usize).max(1);
                Grid { ox: list.l + SP_S, oy: list.t + SP_HAIR, cols, rows: 0, cell_w: usable / cols as f32, cell_h: ROW_H, cell: CellKind::Icon, horiz: false }
            }
            ViewMode::List => {
                // 아래에 가로 스크롤 막대 자리를 남긴다
                let rows = (((list.h() - 6.0 - SCROLL_W - 4.0) / ROW_H).floor() as usize).max(1);
                Grid { ox: list.l + SP_S, oy: list.t + SP_HAIR, cols: 0, rows, cell_w: LIST_W, cell_h: ROW_H, cell: CellKind::Icon, horiz: true }
            }
        }
    }

    /// 스크롤 방향으로 잰 전체 내용 길이
    pub fn content(&self, n: usize) -> f32 {
        let pad = if matches!(self.cell, CellKind::Tile(_)) { 12.0 } else if self.cell == CellKind::Icon { 4.0 } else { 0.0 };
        if self.horiz { n.div_ceil(self.rows) as f32 * self.cell_w + pad + 8.0 } else { n.div_ceil(self.cols) as f32 * self.cell_h + pad }
    }

    /// 스크롤 방향으로 잰 보이는 길이
    pub fn page(&self, list: R) -> f32 {
        if self.horiz { list.w() } else { list.h() }
    }

    /// 칸 위치 (열, 줄)
    pub fn pos(&self, vi: usize) -> (usize, usize) {
        if self.horiz { (vi / self.rows, vi % self.rows) } else { (vi % self.cols, vi / self.cols) }
    }

    pub fn item(&self, vi: usize, scroll: f32) -> R {
        let (c, r) = self.pos(vi);
        let (sx, sy) = if self.horiz { (scroll, 0.0) } else { (0.0, scroll) };
        let x = self.ox + c as f32 * self.cell_w - sx;
        let y = self.oy + r as f32 * self.cell_h - sy;
        R::new(x, y, x + self.cell_w, y + self.cell_h)
    }

    pub fn at(&self, x: f32, y: f32, scroll: f32, n: usize) -> Option<usize> {
        let (sx, sy) = if self.horiz { (scroll, 0.0) } else { (0.0, scroll) };
        let (fx, fy) = ((x - self.ox + sx) / self.cell_w, (y - self.oy + sy) / self.cell_h);
        if fx < 0.0 || fy < 0.0 {
            return None;
        }
        let (c, r) = (fx as usize, fy as usize);
        let vi = if self.horiz {
            if r >= self.rows {
                return None;
            }
            c * self.rows + r
        } else {
            if c >= self.cols {
                return None;
            }
            r * self.cols + c
        };
        (vi < n).then_some(vi)
    }

    /// 화면에 보이는 항목 범위
    pub fn visible(&self, list: R, scroll: f32, n: usize) -> std::ops::Range<usize> {
        if self.horiz {
            let first = ((scroll - (self.ox - list.l)) / self.cell_w).floor().max(0.0) as usize;
            let cols = (list.w() / self.cell_w).ceil() as usize + 1;
            return (first * self.rows).min(n)..((first + cols) * self.rows).min(n);
        }
        let first_row = ((scroll - (self.oy - list.t)) / self.cell_h).floor().max(0.0) as usize;
        let rows = (list.h() / self.cell_h).ceil() as usize + 1;
        (first_row * self.cols).min(n)..((first_row + rows) * self.cols).min(n)
    }

    /// 스크롤 막대 (트랙, 손잡이). 넘치지 않으면 None
    pub fn bar(&self, list: R, n: usize, scroll: f32) -> Option<(R, R)> {
        let content = self.content(n);
        if !self.horiz {
            return scroll_metrics(list, content, scroll);
        }
        let view = list.w();
        if content <= view || view <= 0.0 {
            return None;
        }
        let track = R::new(list.l + 2.0, list.b - SCROLL_W - 2.0, list.r - 2.0, list.b - 2.0);
        let (x, tw) = thumb_span(track.l, track.w(), view, content, scroll);
        Some((track, R::new(x, track.t + 2.0, x + tw, track.b - 2.0)))
    }

    /// 스크롤 방향 좌표 (가로 스크롤이면 x)
    pub fn along(&self, x: f32, y: f32) -> f32 {
        if self.horiz { x } else { y }
    }

    /// 손잡이의 스크롤 방향 시작·길이, 트랙의 시작·길이
    pub fn bar_span(&self, track: R, thumb: R) -> (f32, f32, f32, f32) {
        if self.horiz { (thumb.l, thumb.w(), track.l, track.w()) } else { (thumb.t, thumb.h(), track.t, track.h()) }
    }
}

/// 날짜 열 머리글
pub const DATE_HEADER: &str = "수정한 날짜";

/// 날짜 열의 내용 폭: 글자(날짜 단계 Meta, 고정폭 숫자) + 양쪽 여백. 숫자 폭이 모두 같아 0으로 채운 꼴만 재면 된다.
/// 짧은 꼴(short)은 그 후보 가운데 가장 넓은 것으로 ('오늘 00:00', '00월 00일', '0000-00-00' 등).
/// 머리글(정렬 화살표 자리 포함)보다 좁게 하지는 않는다 (탐색기의 열 자동 맞춤과 같다)
pub fn date_col_width(g: &impl Canvas, short: bool) -> f32 {
    let measure = |s: &str| g.measure(s, Font::Meta);
    let pad = SP_S * 2.0;
    let content = if short {
        (["방금", "오늘 00:00", "어제 00:00", "00월 00일", "0000-00-00"].iter().map(|s| measure(s)).fold(0.0, f32::max) + pad).ceil()
    } else {
        crate::typo::date_col_width(measure, pad)
    };
    let header = (g.measure(DATE_HEADER, Font::Normal) + SP_XS + ICON + pad).ceil();
    content.max(header).clamp(COL_MIN, COL_MAX)
}

/// 저장된 열 폭에서 '자동' 날짜 열(pane::DATE_AUTO)을 내용 폭(date_w)으로 바꾼다
pub fn resolve_cols(cols: [f32; 3], date_w: f32) -> [f32; 3] {
    if cols[0] == crate::pane::DATE_AUTO { [date_w, cols[1], cols[2]] } else { cols }
}

/// 자세히 보기 줄에서 파일 이름 글자의 자리 (이름 열, 줄 it)
pub fn row_name_rect(name_col: (f32, f32), it: R) -> R {
    R::new(name_col.0 + ROW_LABEL_L, it.t, name_col.1 - SP_S, it.b)
}

/// 트리 보기 (#150): 폴더를 펴고 접는 ▸ 자리의 폭과 한 단계의 들여쓰기
pub const TREE_CHEVRON: f32 = 16.0;
pub const TREE_STEP: f32 = 20.0;

/// 트리 보기의 줄 vi에서 아이콘·이름이 놓이는 이름 열: ▸ 자리와 단계만큼 오른쪽으로 민다. 다른 보기는 그대로
pub fn tree_name_col(name: (f32, f32), tab: &crate::pane::Tab, vi: usize) -> (f32, f32) {
    match tab.tree_rows.get(vi) {
        Some(r) => ((name.0 + TREE_CHEVRON + r.depth as f32 * TREE_STEP).min(name.1), name.1),
        None => name,
    }
}

/// 트리 보기에서 depth 단계 줄의 ▸ 자리 (name은 밀기 전의 이름 열). 아이콘 바로 왼쪽이다
pub fn tree_chevron_rect(name: (f32, f32), depth: u8, it: R) -> R {
    let l = name.0 + ROW_ICON_L + depth as f32 * TREE_STEP;
    R::new(l, it.t, l + TREE_CHEVRON, it.b)
}

/// 트리 보기의 j열 세로 가지 선의 가운데 x (그 단계 폴더의 ▸ 가운데 아래)
pub fn tree_rail_x(name: (f32, f32), j: u32) -> f32 {
    name.0 + ROW_ICON_L + j as f32 * TREE_STEP + TREE_CHEVRON / 2.0
}

/// 작은 아이콘·목록 보기 칸에서 파일 이름 글자의 자리
pub fn icon_name_rect(it: R) -> R {
    R::new(it.l + ICON_LABEL_L, it.t, it.r - SP_S - SP_XS, it.b)
}

/// 목록의 줄 vi에서 파일 이름 글자의 자리 (그리기와 같은 자리). 큰 아이콘 보기(그림 아래 두 줄)는 None
pub fn name_rect(list: R, view: ViewMode, cols: [f32; 3], vi: usize, scroll: f32) -> Option<R> {
    name_rect_at(list, view, columns(list, cols).name, vi, scroll)
}

/// name_rect와 같되 이름 열의 범위를 받는다 (가로 스크롤의 details_cols처럼 columns와 다르게 놓인 열)
pub fn name_rect_at(list: R, view: ViewMode, name: (f32, f32), vi: usize, scroll: f32) -> Option<R> {
    let grid = Grid::of(list, view);
    name_rect_in(grid.cell, name, grid.item(vi, scroll))
}

/// name_rect_at과 같되 그 항목의 칸(it)을 받는다: 분류 방법으로 묶은 목록은 칸의 자리가 다르다 (sections::Sectioned::item)
pub fn name_rect_in(cell: CellKind, name: (f32, f32), it: R) -> Option<R> {
    match cell {
        CellKind::Row => Some(row_name_rect(name, it)),
        CellKind::Icon => Some(icon_name_rect(it)),
        CellKind::Tile(_) => None,
    }
}

/// GDI식 글자 그리기는 글자 상자의 양 끝을 픽셀에 맞추며 1px까지 좁아질 수 있다: 이름은 그만큼 덜 넓다고 보고 맞춘다
pub const NAME_FIT_SLACK: f32 = 1.0;

/// 목록의 줄 vi에서 이름을 고치는 상자의 자리 (paint_pane_list가 이름 상자를 그리는 자리와 같다).
/// 그 줄이 목록 안에 다 보이지 않으면 None
pub fn name_edit_rect(list: R, view: ViewMode, cols: [f32; 3], vi: usize, scroll: f32) -> Option<R> {
    name_edit_rect_at(list, view, columns(list, cols).name, vi, scroll)
}

/// name_edit_rect와 같되 이름 열의 범위를 받는다 (name_rect_at과 같은 까닭)
pub fn name_edit_rect_at(list: R, view: ViewMode, name: (f32, f32), vi: usize, scroll: f32) -> Option<R> {
    let grid = Grid::of(list, view);
    name_edit_rect_in(list, grid.cell, name, grid.item(vi, scroll))
}

/// name_edit_rect_at과 같되 그 항목의 칸(it)을 받는다 (name_rect_in과 같은 까닭)
pub fn name_edit_rect_in(list: R, cell: CellKind, name: (f32, f32), it: R) -> Option<R> {
    // 그림 아래 이름 자리: 이름 줄만 보이면 된다. 칸 전체(아주 큰 아이콘은 300px 넘음)가 보이기를 바라면
    // 작은 칸에서는 늘 보이지 않는 것으로 쳐서, 이름 바꾸기를 시작하자마자 끝내 버린다
    if let CellKind::Tile(thumb) = cell {
        let y = it.t + SP_S + thumb + SP_S;
        let label = R::new((it.l + SP_XS).max(list.l), y, (it.r - SP_S).min(list.r), y + SP_XL);
        let shown = label.t >= list.t - 1.0 && label.b <= list.b + 1.0 && label.r - label.l >= SP_XL;
        return shown.then_some(label);
    }
    if it.t < list.t - 1.0 || it.b > list.b + 1.0 || it.l < list.l - 1.0 || it.r > list.r + 1.0 {
        return None;
    }
    Some(match cell {
        CellKind::Tile(_) => return None, // 위에서 다뤘다
        CellKind::Icon => R::new(it.l + ICON_LABEL_L - SP_XS, it.t + SP_HAIR, it.r - SP_S, it.b - SP_HAIR),
        CellKind::Row => R::new(name.0 + ROW_LABEL_L - SP_XS, it.t + SP_HAIR, name.1 - SP_XS, it.b - SP_HAIR),
    })
}

/// 이름 상자(name_edit_rect 자리)를 고치는 이름이 다 보이게 넓힌다. need는 이름 전체를 담는 상자 폭.
/// 줄 보기는 이름이 시작하는 자리를 그대로 두고 오른쪽으로, 그림 아래 이름은 가운데를 두고 양쪽으로 넓힌다.
/// 목록 밖으로는 나가지 않는다 (그보다 긴 이름은 상자 안에서 흘러간다)
pub fn widen_name_edit(slot: R, list: R, view: ViewMode, need: f32) -> R {
    if need <= slot.w() {
        return slot;
    }
    let (min_l, max_r) = (list.l + SP_XS, list.r - SP_XS);
    match Grid::of(list, view).cell {
        CellKind::Tile(_) => {
            let w = need.min(max_r - min_l).max(slot.w());
            let l = ((slot.l + slot.r - w) / 2.0).min(max_r - w).max(min_l);
            R::new(l, slot.t, l + w, slot.b)
        }
        CellKind::Icon | CellKind::Row => R::new(slot.l, slot.t, (slot.l + need).min(max_r).max(slot.r), slot.b),
    }
}

/// 가로·세로 스크롤 손잡이의 시작과 길이. 목록이 넘칠 때만 계산하며 손잡이는 트랙 안에서 24 이상을 지킨다
fn thumb_span(start: f32, track: f32, view: f32, content: f32, scroll: f32) -> (f32, f32) {
    let len = (view / content * track).max(24.0).min(track);
    let pos = start + (track - len) * (scroll / (content - view)).clamp(0.0, 1.0);
    (pos, len)
}

/// 보기만 하는 스크롤 표시(누르지 않는다)의 굵기
pub const PASSIVE_THUMB_W: f32 = 4.0;

/// 목록(view)보다 내용(content)이 길 때 지금 위치를 알려 주는 가는 막대의 자리. 왼쪽 끝이 x다. 다 보이면 None.
/// 막대가 없으면 창 끝에서 잘린 내용이 더 있는지 알 수 없다
pub fn passive_thumb(view: R, x: f32, content: f32, scroll: f32) -> Option<R> {
    if content <= view.h() + 0.5 {
        return None;
    }
    let h = (view.h() * view.h() / content).max(SP_XL).min(view.h());
    let t = view.t + (scroll / (content - view.h())).clamp(0.0, 1.0) * (view.h() - h);
    Some(R::new(x, t, x + PASSIVE_THUMB_W, t + h))
}

/// 보기만 하는 스크롤 표시를 그린다 (passive_thumb의 자리)
pub fn paint_passive_thumb(g: &impl Canvas, t: &Theme, view: R, x: f32, content: f32, scroll: f32) {
    if let Some(r) = passive_thumb(view, x, content, scroll) {
        g.fill_round(r, PASSIVE_THUMB_W / 2.0, t.thumb);
    }
}

/// 목록이 넘칠 때 (트랙, 손잡이). content는 전체 내용 높이
pub fn scroll_metrics(list: R, content: f32, scroll: f32) -> Option<(R, R)> {
    let view = list.h();
    if content <= view || view <= 0.0 {
        return None;
    }
    let track = R::new(list.r - SCROLL_W - 2.0, list.t + 2.0, list.r - 2.0, list.b - 2.0);
    let (y, th) = thumb_span(track.t, track.h(), view, content, scroll);
    Some((track, R::new(track.l + 2.0, y, track.r - 2.0, y + th)))
}

pub struct Crumb {
    pub x0: f32,
    pub x1: f32,
    pub label: String,
    pub target: Location,
}

/// 경로 표시줄 조각. 공간이 모자라면 앞쪽을 "…"로 접는다. root는 맨 앞 조각 이름 (Windows "내 PC", 맥은 없음)
pub fn crumbs(gfx: &impl Canvas, area: R, loc: &Location, root: Option<&str>) -> Vec<Crumb> {
    // 시작 화면은 조각이 없다: 탭에 이미 "새 탭"이라고 적혀 있고 바로 아래에 화면의 제목이 있다
    let mut items = match loc {
        Location::Start => Vec::new(),
        _ => root.map(|r| vec![(r.to_string(), Location::Computer)]).unwrap_or_default(),
    };
    if let Location::Dir(path) = loc {
        for (label, full) in util::segments(path) {
            // 운영 체제가 다른 이름으로 보여 주는 폴더는 그 이름으로 ("Downloads" → "다운로드")
            let label = crate::pane::known_name(&full).unwrap_or(label);
            items.push((label, Location::Dir(full)));
        }
    }
    if items.is_empty() {
        return Vec::new();
    }
    let widths: Vec<f32> = items.iter().map(|(l, _)| gfx.measure(l, Font::Normal) + CRUMB_PAD * 2.0).collect();
    let lay = crumb_layout(&widths, area);
    let mut spans = lay.spans.into_iter();
    let mut out = Vec::new();
    if lay.ellipsis
        && let Some((x0, x1)) = spans.next()
    {
        out.push(Crumb { x0, x1, label: "…".into(), target: items[lay.first - 1].1.clone() });
    }
    for ((label, target), (x0, x1)) in items.into_iter().skip(lay.first).zip(spans) {
        out.push(Crumb { x0, x1, label, target });
    }
    out
}

/// 경로 조각을 놓을 자리 (crumb_layout)
#[derive(Debug, PartialEq)]
pub struct CrumbLayout {
    /// 보이는 첫 조각의 번호 (앞의 것은 뺐다)
    pub first: usize,
    /// 뺀 조각이 있어 맨 앞에 "…"(그 바로 앞 조각으로 간다)을 둔다
    pub ellipsis: bool,
    /// 놓을 자리 (x0, x1): "…"이 있으면 그것부터, 그다음 first부터의 조각들
    pub spans: Vec<(f32, f32)>,
}

/// 경로 조각 자리: 조각마다의 폭(글자 + CRUMB_PAD 양쪽)만으로 정한다 (Windows의 crumbs와 맥 앱이 함께 쓴다).
/// 자리가 모자라면 뒤에서부터 들어가는 만큼 두고 앞은 "…" 하나로 줄인다
pub fn crumb_layout(widths: &[f32], area: R) -> CrumbLayout {
    let Some(last) = widths.len().checked_sub(1) else {
        return CrumbLayout { first: 0, ellipsis: false, spans: Vec::new() };
    };
    let avail = area.w() - SP_XS;
    let mut start = last;
    let mut total = widths[start];
    // "…"까지 넣으면 지금 폴더 이름이 60보다 좁아지는 칸이면 "…" 없이 지금 폴더만 (잘려도 이름이 보이게)
    let room_with_ellipsis = avail - (24.0 + CHEV_W);
    if start > 0 && room_with_ellipsis < widths[start].min(60.0) {
        let w = widths[start].min(avail.max(0.0));
        return CrumbLayout { first: start, ellipsis: false, spans: vec![(area.l, area.l + w)] };
    }
    while start > 0 {
        let ellipsis = if start - 1 > 0 { 24.0 + CHEV_W } else { 0.0 };
        if total + CHEV_W + widths[start - 1] + ellipsis > avail {
            break;
        }
        start -= 1;
        total += CHEV_W + widths[start];
    }
    let mut spans = Vec::new();
    let mut x = area.l;
    if start > 0 {
        spans.push((x, x + 24.0));
        x += 24.0 + CHEV_W;
    }
    for &width in &widths[start..] {
        let w = width.min((area.r - SP_XS - x).max(0.0));
        spans.push((x, x + w));
        x += w + CHEV_W;
    }
    CrumbLayout { first: start, ellipsis: start > 0, spans }
}

/// 얇은 구분선 색: 고대비면 테두리 색, 아니면 글자색을 8%만
pub fn divider(t: &Theme) -> Color {
    if t.high_contrast { t.border } else { alpha(t.text, 0.08) }
}

/// 키보드 초점 테두리: r 안쪽에 FOCUS_W 굵기로
pub fn focus_ring(g: &impl Canvas, t: &Theme, r: R, radius: f32) {
    g.stroke_round(r.inset(FOCUS_W / 2.0, FOCUS_W / 2.0), radius, t.focus, FOCUS_W);
}

/// 강조 색 테두리 (끌어 놓을 곳, 이름 고치기 상자)
pub fn accent_ring(g: &impl Canvas, t: &Theme, r: R) {
    g.stroke_round(r.inset(0.75, 0.75), R_ROW, t.accent, 1.5);
}

/// 이름 고치기 상자의 바탕과 테두리 (글자는 입력 상자가 그린다)
pub fn edit_frame(g: &impl Canvas, t: &Theme, r: R) {
    g.fill_round(r, R_ROW, t.pane);
    accent_ring(g, t, r);
}

/// 떠 있는 카드의 바탕. 고대비에서는 그림자를 빼고, 테두리 유무와 색은 카드마다 정한다
pub fn floating_card(g: &impl Canvas, t: &Theme, r: R, radius: f32, shadow: (f32, f32), border: Option<Color>) {
    if !t.high_contrast {
        soft_shadow(g, r, radius, shadow.0, shadow.1, t.dark);
    }
    g.fill_round(r, radius, t.pane);
    if let Some(color) = border {
        g.stroke_round(r.inset(0.5, 0.5), radius, color, 1.0);
    }
}

/// 아래로 부드럽게 번지는 그림자. 흐림 효과 대신 조금씩 내려가며 커지는 아주 옅은 둥근 사각형을 겹쳐,
/// 카드 가장자리에서 멀어질수록 옅어지게 한다. depth: 아래로 번지는 길이(DIP), strength: 가장자리 바로 밑의 진하기
pub fn soft_shadow(g: &impl Canvas, r: R, radius: f32, depth: f32, strength: f32, dark: bool) {
    const LAYERS: usize = 8;
    let (base, k) = if dark { ((0.0, 0.0, 0.0), 2.5) } else { ((0.06, 0.09, 0.16), 1.0) };
    let ink = Color { r: base.0, g: base.1, b: base.2, a: (strength * k).min(0.7) / LAYERS as f32 };
    for i in 1..=LAYERS {
        let f = i as f32 / LAYERS as f32;
        let spread = depth * (f * 0.5 - 0.25);
        let dy = depth * f * 0.6;
        g.fill_round(R::new(r.l - spread, r.t + dy - spread, r.r + spread, r.b + dy + spread), radius + spread.max(0.0), ink);
    }
    // 가장자리에 붙은 얇은 그림자 (카드가 바닥에 닿은 곳)
    g.fill_round(R::new(r.l - 0.5, r.t + 0.5, r.r + 0.5, r.b + 1.5), radius + 0.5, Color { a: if dark { 0.25 } else { 0.05 }, ..ink });
}

pub fn draw_layout_icon(g: &impl Canvas, r: R, layout: Layout, c: Color) {
    let (cx, cy) = (r.cx(), r.cy());
    let ic = R::new(cx - 9.0, cy - 7.0, cx + 9.0, cy + 7.0);
    g.stroke_round(ic, 2.0, c, 1.3);
    let v = |x: f32, t: f32, b: f32| g.fill(R::new(x - 0.65, t, x + 0.65, b), c);
    let h = |y: f32, l: f32, rr: f32| g.fill(R::new(l, y - 0.65, rr, y + 0.65), c);
    match layout {
        Layout::One => {}
        Layout::TwoV => v(cx, ic.t, ic.b),
        Layout::TwoH => h(cy, ic.l, ic.r),
        Layout::Three => {
            v(cx, ic.t, ic.b);
            h(cy, cx, ic.r);
        }
        Layout::Four => {
            v(cx, ic.t, ic.b);
            h(cy, ic.l, ic.r);
        }
    }
}

/// 창 바탕 위에 한 단계 들어간 면 (칸 나누기 판, 지금 위치 줄)
pub fn well(t: &Theme) -> Color {
    if t.high_contrast { t.window } else { t.sel_inactive }
}

/// 단추판과 고르기 판(도구 막대 단추, 칸 나누기, 검색 범위, 설정의 고르기)의 바탕: 창 바탕과 같은 빛에서 한 단계 진하게
/// (어두운 테마는 밝게). 그래서 바탕에 묻히지도, 다른 빛으로 떠 보이지도 않는다
pub fn seg_track(t: &Theme) -> Color {
    if t.high_contrast { t.window } else { t.control }
}

/// 고르기 판에서 고른 칸·켜진 단추: 밝은 테마는 흰 면 + 아주 작은 그림자, 어두운 테마는 한 단계 밝은 면 + 위쪽 빛 선 (떠 보이게)
pub fn seg_on(g: &impl Canvas, r: R, radius: f32, t: &Theme) {
    if t.high_contrast {
        g.fill_round(r, radius, t.pane);
        g.stroke_round(r.inset(0.5, 0.5), radius, t.border, 1.0);
    } else if t.dark {
        g.fill_round(r, radius, mix(t.control, t.text, 0.12));
        g.fill(R::new(r.l + radius, r.t + 0.5, r.r - radius, r.t + 1.5), Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 });
    } else {
        soft_shadow(g, r, radius, 3.0, 0.12, false);
        g.fill_round(r, radius, t.pane);
    }
}

/// 사이드바 줄의 바탕: 지금 위치는 떠 있는 카드(고르기 판의 고른 칸과 같은 모습), 마우스를 올리면 옅은 면
pub fn side_row_bg(g: &impl Canvas, t: &Theme, r: R, current: bool, hovered: bool) {
    if current {
        seg_on(g, r, R_SIDE_ROW, t);
    } else if hovered {
        g.fill_round(r, R_SIDE_ROW, hover_fill(t));
    }
}

/// 사이드바에서 '모든 공간' 구역이 시작하는 y (목록 좌표). 위쪽 고정 목록이 짧으면 구역을 목록 아래 끝에 붙이고,
/// 길어서 넘치면 고정 목록 바로 아래(사이 간격 gap)에 이어 놓아 함께 스크롤한다
pub fn side_common_top(pins_h: f32, common_h: f32, list_h: f32, gap: f32) -> f32 {
    (pins_h + gap).max(list_h - common_h)
}

/// 줄의 마우스 올림 바탕: 창 바탕에서도 보이도록 반투명으로 겹친다
pub fn hover_fill(t: &Theme) -> Color {
    if t.high_contrast {
        t.hover
    } else if t.dark {
        Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }
    } else {
        // 글자 색을 옅게 겹친다: 어느 공간 색 위에서도 빛을 바꾸지 않고 한 단계만 진해진다
        alpha(t.text, 0.06)
    }
}

/// 핀 그림. 고정했으면 채운 핀(E841)에 빈 핀(E718)을 겹쳐 바늘까지 그린다 (E841만으로는 바늘 없는 덩어리)
pub fn draw_pin(g: &impl Canvas, r: R, pinned: bool, c: Color) {
    if pinned {
        g.glyph(G_PIN_FILL, r, false, c);
    }
    g.glyph(G_PIN, r, false, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_cards_keep_their_border_and_skip_shadows_in_high_contrast() {
        let r = R::new(20.0, 40.0, 420.0, 240.0);
        let hc = Theme { high_contrast: true, ..Theme::DARK };
        for t in [Theme::LIGHT, Theme::DARK, hc] {
            let g = test_canvas::Rec::default();
            let border = (t.dark || t.high_contrast).then_some(t.pane_border);
            floating_card(&g, &t, r, RADIUS, SHADOW_M, border);
            let fills = g.rounds.borrow();
            assert_eq!(fills.last(), Some(&(r, t.pane)));
            assert_eq!(fills.len() == 1, t.high_contrast);
            assert_eq!(g.strokes.borrow().as_slice(), border.map(|_| r.inset(0.5, 0.5)).as_slice());
        }
    }

    #[test]
    fn scroll_thumbs_stop_at_the_track_ends_and_fit_short_tracks() {
        for view in [ViewMode::List, ViewMode::Details] {
            for size in [20.0, 300.0] {
                let list = R::new(10.0, 20.0, 10.0 + size, 20.0 + size);
                let grid = Grid::of(list, view);
                let (track, start) = grid.bar(list, 10000, -20.0).unwrap();
                let (_, end) = grid.bar(list, 10000, f32::MAX).unwrap();
                let (x, w, t, len) = grid.bar_span(track, start);
                assert_eq!(x, t);
                assert_eq!(w, len.min(24.0));
                assert_eq!(grid.bar_span(track, end).0 + w, t + len);
            }
        }
    }

    /// 경로 조각: 다 들어가면 모두, 모자라면 뒤에서부터 들어가는 만큼과 맨 앞 "…", 아주 좁으면 지금 폴더만
    #[test]
    fn crumb_layout_keeps_the_last_folder_and_folds_the_front() {
        let widths = [60.0, 80.0, 70.0, 90.0];
        let all = crumb_layout(&widths, R::new(0.0, 0.0, 600.0, 28.0));
        assert_eq!((all.first, all.ellipsis, all.spans.len()), (0, false, 4));
        assert_eq!(all.spans[1], (60.0 + CHEV_W, 60.0 + CHEV_W + 80.0));
        let some = crumb_layout(&widths, R::new(0.0, 0.0, 240.0, 28.0));
        assert!(some.first > 0 && some.ellipsis && some.spans.len() == widths.len() - some.first + 1);
        assert_eq!(some.spans[0], (0.0, 24.0));
        assert!(some.spans.last().unwrap().1 <= 240.0 - SP_XS);
        let tight = crumb_layout(&widths, R::new(0.0, 0.0, 90.0, 28.0));
        assert_eq!((tight.first, tight.ellipsis, tight.spans), (3, false, vec![(0.0, 86.0)]));
        assert_eq!(crumb_layout(&[], R::new(0.0, 0.0, 90.0, 28.0)).spans, Vec::new());
    }

    /// 좁은 칸의 자세히 보기: 가로 스크롤이면 내용 폭만큼 넓은 자리를 밀어 열을 다 보이고, 끄면(열 숨기기) 그대로 둔다
    #[test]
    fn narrow_details_scroll_sideways_and_keep_all_columns() {
        let w = [140.0, 120.0, 80.0];
        let list = R::new(100.0, 50.0, 400.0, 500.0);
        // 유형 열(120)이 최소 폭까지 줄어든 뒤에도 모자라야 넘친다
        let need = SP_M + NAME_SCROLL_MIN + 140.0 + COL_FIT_MIN + 80.0 + LIST_R_INSET;
        assert_eq!(details_overflow(list, w, true), Some(need));
        assert_eq!(details_overflow(list, w, false), None);
        assert_eq!(details_list(list, w, false, 50.0), list);
        // 넓은 칸은 넘치지 않는다
        let big = R::new(0.0, 0.0, 1200.0, 500.0);
        assert_eq!((details_overflow(big, w, true), max_hscroll(big, w, true), hbar(big, w, true, 0.0)), (None, 0.0, None));

        let max = max_hscroll(list, w, true);
        assert!((max - (need - list.w())).abs() < 0.01);
        let at0 = details_list(list, w, true, 0.0);
        assert_eq!((at0.l, at0.t, at0.b), (list.l, list.t, list.b));
        // 끝까지 밀면 오른쪽 끝이 칸 끝과 맞고, 그 너머로는 밀리지 않는다
        let end = details_list(list, w, true, max + 500.0);
        assert!((end.r - list.r).abs() < 0.01 && end.w() > list.w());
        // 넓은 자리에서는 열이 숨지 않고 이름 열도 최소 폭을 지킨다
        let c = details_cols(list, w, true, 0.0);
        assert!(c.resizable().iter().all(Option::is_some));
        assert!(c.name.1 - c.name.0 >= NAME_COL_MIN);
        assert_eq!(c.name.0, at0.l + SP_M);

        // 막대: 목록 아래 여백에, 손잡이는 처음엔 왼쪽 끝, 끝까지 밀면 오른쪽 끝
        let (track, t0) = hbar(list, w, true, 0.0).unwrap();
        assert!(track.t > list.b && track.b <= list.b + HBAR_H);
        assert_eq!(t0.l, track.l);
        let (_, t1) = hbar(list, w, true, max).unwrap();
        assert!((t1.r - track.r).abs() < 0.01 && t1.w() < track.w());
    }

    /// 칸이 좁아지면 옆으로 넘기기 전에 유형 열부터 줄인다: 크기·날짜 열은 정해 둔 폭 그대로 다 보인다
    #[test]
    fn narrow_details_shrink_the_type_column_before_scrolling() {
        let w = [140.0, 120.0, 80.0];
        let full = SP_M + NAME_SCROLL_MIN + 340.0 + LIST_R_INSET;
        let at = |width: f32| R::new(100.0, 50.0, 100.0 + width, 500.0);
        let wd = |c: Option<(f32, f32)>| c.map(|(l, r)| r - l).unwrap();

        // 넉넉하면 정해 둔 폭 그대로
        assert_eq!(wide_fit(at(full), w, true), w);
        // 18만큼 모자라면 유형 열만 18 줄고, 넘치지 않으며, 크기 열은 오른쪽 끝에 온전히 있다
        let list = at(full - 18.0);
        assert_eq!(details_overflow(list, w, true), None);
        let c = details_cols(list, w, true, 0.0);
        assert!((wd(c.kind) - 102.0).abs() < 0.01 && (wd(c.size) - 80.0).abs() < 0.01 && (wd(c.modified) - 140.0).abs() < 0.01);
        assert!((c.size.unwrap().1 - (list.r - LIST_R_INSET)).abs() < 0.01);
        assert!((c.name.1 - c.name.0 - NAME_SCROLL_MIN).abs() < 0.01);

        // 유형 열은 최소 폭 아래로는 줄지 않고, 그때부터 옆으로 넘긴다. 넘긴 뒤에도 세 열이 다 있다
        let min = full - (120.0 - COL_FIT_MIN);
        assert_eq!(details_overflow(at(min), w, true), None);
        assert_eq!(wide_fit(at(min - 50.0), w, true), [140.0, COL_FIT_MIN, 80.0]);
        assert_eq!(details_overflow(at(min - 50.0), w, true), Some(min));
        let c = details_cols(at(min - 50.0), w, true, 0.0);
        assert!(c.resizable().iter().all(Option::is_some) && (wd(c.size) - 80.0).abs() < 0.01);

        // 이미 최소보다 좁게 정해 둔 유형 열은 더 넓히지 않는다
        assert_eq!(wide_fit(at(300.0), [140.0, 40.0, 80.0], true), [140.0, 40.0, 80.0]);
        // 설정을 끄면 예전처럼 열을 숨긴다
        assert_eq!(wide_fit(at(300.0), w, false), w);
        let (a, b) = (details_cols(at(300.0), w, false, 0.0), columns(at(300.0), w));
        assert_eq!((a.name, a.resizable()), (b.name, b.resizable()));
    }

    /// 넓혀 둔 열 폭이 칸보다 커도 이름 열과 겹치지 않는다: 줄이거나 숨기고, 칸을 다시 넓히면 정해 둔 폭 그대로 돌아온다
    #[test]
    fn wide_columns_fit_the_pane_and_come_back() {
        let saved = [260.0, 240.0, 300.0];
        let cols = |w: f32| columns(R::new(10.0, 0.0, 10.0 + w, 400.0), saved);
        let full = cols(1400.0);
        let widths = |c: &Cols| c.resizable().map(|r| r.map(|(l, r)| r - l));
        assert_eq!(widths(&full), [Some(260.0), Some(240.0), Some(300.0)]);
        for w in [1400.0, 900.0, 700.0, 600.0, 470.0, 400.0, 310.0, 250.0, 130.0, 40.0] {
            let c = cols(w);
            let lefts: Vec<f32> = c.resizable().into_iter().flatten().map(|r| r.0).collect();
            let left = lefts.iter().copied().fold(f32::MAX, f32::min);
            if !lefts.is_empty() {
                assert!(left >= 10.0 + NAME_COL_MIN - 0.01, "width {w}: columns start at {left}, inside the name column");
                assert_eq!(c.name.1, left, "width {w}: the name column ends where the others begin");
            }
            for (l, r) in c.resizable().into_iter().flatten() {
                assert!(l < r && r <= 10.0 + w - LIST_R_INSET + 0.01, "width {w}: {l}..{r}");
            }
            assert!(c.name.1 >= c.name.0, "width {w}");
        }
        // 줄어든 열을 끌기 시작하는 폭은 보이는 폭이다 (숨은 열은 정해 둔 폭)
        let c = cols(500.0);
        let shown = c.widths(saved);
        assert!(shown[0] < saved[0] && shown[2] < saved[2] && c.kind.is_none() && shown[1] == saved[1], "{shown:?}");
        // 줄였다가 넓힌 것과 처음부터 넓은 것이 같다
        let _ = cols(300.0);
        assert_eq!(widths(&cols(1400.0)), widths(&full));
        // 기본 폭은 지금까지와 같다 (넉넉한 칸에서는 손대지 않는다)
        let d = columns(R::new(0.0, 0.0, 700.0, 400.0), [140.0, 130.0, 84.0]);
        assert_eq!(d.resizable().map(|r| r.map(|(l, r)| r - l)), [Some(140.0), Some(130.0), Some(84.0)]);
    }

    /// 탭이 하나뿐이면 이웃 탭 자리를 남기지 않고, 긴 이름도 자리가 있으면 다 보인다. 탭 줄은 칸이 내준 폭을 넘지 않는다
    #[test]
    fn a_single_tab_uses_the_room_it_has() {
        let strip = R::new(8.0, 8.0, 308.0, 36.0);
        let long = tab_natural_w(230.0, 1);
        assert_eq!(long, 255.0, "no upper limit on the natural width (text, 1 of slack, padding)");
        assert_eq!(tab_rects(strip, &[long], 0)[0].w(), long, "fits: shown whole");
        // 자리가 모자라면 남는 폭을 다 쓴다 (예전에는 없는 이웃 탭 몫 66을 빼고 줄였다)
        let narrow = R::new(8.0, 8.0, 208.0, 36.0);
        assert_eq!(tab_rects(narrow, &[long], 0)[0].w(), 200.0 - 32.0);
        // 탭이 둘이면 이웃 자리를 남긴다
        let two = tab_rects(narrow, &[long, long], 0);
        assert_eq!(two[0].w(), 200.0 - 32.0 - CHIP_MIN - 2.0);
        // 아주 좁은 칸: 탭 줄이 칸 밖으로 나가지 않는다
        let g = geom(R::new(0.0, 0.0, 90.0, 300.0));
        let s = chip_strip(&g, 40.0);
        assert!(s.l <= s.r && s.r <= g.head.r, "{s:?} in {:?}", g.head);
        for r in tab_rects(s, &[long], 0) {
            assert!(r.l >= s.l && r.r <= s.r.max(s.l) + 0.01 && r.w() >= 0.0);
        }
    }

    /// '자동' 날짜 열(예전 기본값)만 내용 폭으로 바뀌고, 사용자가 끌어 정한 폭은 그대로
    #[test]
    fn auto_date_column_takes_the_content_width() {
        assert_eq!(resolve_cols(crate::pane::DEFAULT_COLS, 118.0), [118.0, 180.0, 84.0]);
        assert_eq!(resolve_cols([150.0, 180.0, 84.0], 118.0), [150.0, 180.0, 84.0]);
    }

    /// 이름 상자 자리: 자세히 보기에서는 그 줄의 이름 열 안, 아이콘 보기에서는 칸 안의 그림 아래. 줄이 다 보이지 않으면 없다
    #[test]
    fn name_edit_rect_sits_on_the_row_and_goes_away_when_it_is_cut_off() {
        let list = R::new(0.0, 100.0, 600.0, 400.0);
        let cols = [140.0, 180.0, 84.0];
        let r = name_edit_rect(list, ViewMode::Details, cols, 2, 0.0).unwrap();
        let name = columns(list, cols).name;
        assert_eq!((r.t, r.b), (100.0 + 2.0 * ROW_H + 2.0, 100.0 + 3.0 * ROW_H - 2.0));
        assert_eq!((r.l, r.r), (name.0 + 24.0, name.1 - 4.0));
        // 위로 반쯤 밀려난 줄, 목록 아래로 넘어간 줄
        assert!(name_edit_rect(list, ViewMode::Details, cols, 2, 2.0 * ROW_H + 10.0).is_none());
        assert!(name_edit_rect(list, ViewMode::Details, cols, 50, 0.0).is_none());
        for view in [ViewMode::Medium, ViewMode::Large, ViewMode::Small, ViewMode::List] {
            let it = Grid::of(list, view).item(0, 0.0);
            let r = name_edit_rect(list, view, cols, 0, 0.0).unwrap();
            assert!(r.l >= it.l && r.r <= it.r && r.t > it.t && r.b <= it.b && r.w() > 40.0, "{view:?}: {r:?} in {it:?}");
        }
        // 아주 큰 아이콘: 칸이 목록보다 커도(작은 칸) 이름 줄이 보이면 상자를 둔다. 이름 줄이 잘리면 없다
        let small = R::new(0.0, 100.0, 270.0, 400.0);
        let r = name_edit_rect(small, ViewMode::Huge, cols, 0, 0.0).expect("label visible in a small pane");
        assert!(r.l >= small.l && r.r <= small.r && r.b <= small.b);
        let short = R::new(0.0, 100.0, 600.0, 300.0);
        assert!(name_edit_rect(short, ViewMode::Huge, cols, 0, 0.0).is_none());
    }

    /// 긴 이름은 상자를 넓혀 다 보인다: 줄 보기는 오른쪽으로, 그림 아래 이름은 양쪽으로. 목록 밖으로는 나가지 않는다
    #[test]
    fn name_edit_widens_for_a_long_name_but_stays_in_the_list() {
        let list = R::new(0.0, 100.0, 600.0, 400.0);
        let cols = [140.0, 180.0, 84.0];
        // 이름이 자리에 들어가면 그대로
        let slot = name_edit_rect(list, ViewMode::Details, cols, 0, 0.0).unwrap();
        assert_eq!(widen_name_edit(slot, list, ViewMode::Details, slot.w() - 10.0), slot);
        // 줄 보기: 시작은 그대로, 오른쪽으로 필요한 만큼. 목록 끝을 넘지 않는다
        let wide = widen_name_edit(slot, list, ViewMode::Details, slot.w() + 120.0);
        assert_eq!((wide.l, wide.t, wide.b, wide.w()), (slot.l, slot.t, slot.b, slot.w() + 120.0));
        assert_eq!(widen_name_edit(slot, list, ViewMode::Details, 5000.0).r, list.r - SP_XS);
        // 그림 아래 이름: 가운데를 두고 양쪽으로
        let slot = name_edit_rect(list, ViewMode::Medium, cols, 1, 0.0).unwrap();
        let wide = widen_name_edit(slot, list, ViewMode::Medium, 240.0);
        assert_eq!((wide.w(), wide.t, wide.b), (240.0, slot.t, slot.b));
        assert!(((wide.l + wide.r) - (slot.l + slot.r)).abs() < 0.01, "{wide:?} centered on {slot:?}");
        // 맨 왼쪽 칸은 목록 왼쪽 끝에서 멈추고 오른쪽으로 더 넓힌다. 목록보다 넓어지지는 않는다
        let first = name_edit_rect(list, ViewMode::Medium, cols, 0, 0.0).unwrap();
        let wide = widen_name_edit(first, list, ViewMode::Medium, 240.0);
        assert_eq!((wide.l, wide.w()), (list.l + SP_XS, 240.0));
        let widest = widen_name_edit(first, list, ViewMode::Medium, 5000.0);
        assert_eq!((widest.l, widest.r), (list.l + SP_XS, list.r - SP_XS));
    }

    /// 4칸의 가운데와 3칸의 T자에서 두 나눔선이 만난다. 1·2칸에는 없다
    #[test]
    fn split_cross_sits_where_both_splitters_meet() {
        let a = R::new(0.0, 0.0, 1000.0, 800.0);
        for layout in [Layout::Three, Layout::Four] {
            let c = split_cross(a, (0.5, 0.5), layout).unwrap();
            let (sx, sy) = splitters(a, (0.5, 0.5), layout);
            let (sx, sy) = (sx.unwrap(), sy.unwrap());
            let mid = |r: R| (r.cx(), r.cy());
            let (cx, cy) = mid(c);
            assert!(sx.contains(cx, cy) && (sy.contains(cx, cy) || (layout == Layout::Three && sy.l - cx <= GAP)), "{layout:?}");
            assert!(c.w() <= 20.0 && c.h() <= 20.0, "small target: {c:?}");
        }
        assert!(split_cross(a, (0.5, 0.5), Layout::TwoV).is_none() && split_cross(a, (0.5, 0.5), Layout::One).is_none());
    }

    /// 열 경계를 끌면 그 선만 움직인다: 선 왼쪽 열들의 왼쪽 끝은 그대로다. 열은 60 아래로 줄지 않는다
    #[test]
    fn dragging_a_column_edge_moves_only_that_line() {
        let list = R::new(0.0, 0.0, 900.0, 400.0);
        let start = [140.0, 130.0, 84.0];
        let lefts = |w: [f32; 3]| {
            let c = columns(list, w);
            (c.modified.unwrap().0, c.kind.unwrap().0, c.size.unwrap().0)
        };
        let (m0, k0, s0) = lefts(start);
        // 유형 열의 왼쪽 선(날짜와 사이)을 20 왼쪽으로: 그 선만 20 움직인다
        let w = drag_column(start, 1, Some(0), 20.0);
        assert_eq!(w, [120.0, 150.0, 84.0]);
        assert_eq!(lefts(w), (m0, k0 - 20.0, s0));
        // 크기 열의 왼쪽 선을 오른쪽으로 끝까지: 크기 열은 60에서 멈추고 유형 열이 그만큼 넓어진다
        let w = drag_column(start, 2, Some(1), -500.0);
        assert_eq!(w, [140.0, 154.0, 60.0]);
        assert_eq!(lefts(w).0, m0);
        // 날짜 열의 왼쪽 선(이름과 사이): 날짜 열이 넓어지고 이름 칸이 받는다
        let w = drag_column(start, 0, None, 30.0);
        assert_eq!(w, [170.0, 130.0, 84.0]);
        assert_eq!((lefts(w).1, lefts(w).2), (k0, s0));
    }

    /// #181 전 짜임(맥 시제품, 경로 복사 단추가 있던 Windows): 경로 줄 오른쪽에 (경로 복사,) 보기 방식 단추, 책갈피.
    /// 이동 단추와 아래쪽 줄은 없고 목록은 칸 아래 8 위까지
    #[test]
    fn legacy_path_row_keeps_view_and_bookmark() {
        for c in [Chrome::LEGACY, Chrome { copy: true, ..Chrome::LEGACY }] {
            let g = geom_with(R::new(0.0, 0.0, 700.0, 520.0), c);
            assert!(g.star.w() > 0.0 && g.crumb.r <= g.star.l && g.star.r <= g.head.r);
            // 보기 방식 단추는 경로와 책갈피 사이, 경로 줄 높이 안
            assert!(g.view.w() == VIEW_W && g.crumb.r <= g.view.l && g.view.r <= g.star.l, "{:?} {:?} {:?}", g.crumb, g.view, g.star);
            assert!(g.view.t >= g.head.b && g.view.b <= g.header.t);
            // 경로 복사 단추: 경로 바로 오른쪽, 보기 방식 단추 앞
            if c.copy {
                assert!(g.copy.w() == SP_XL && g.crumb.r <= g.copy.l && g.copy.r <= g.view.l, "{:?} {:?} {:?}", g.crumb, g.copy, g.view);
            } else {
                assert_eq!(g.copy.w(), 0.0);
            }
            assert!([g.back, g.fwd, g.up, g.refresh].iter().all(|b| b.w() == 0.0));
            assert_eq!((g.foot.h(), g.list.b), (0.0, 512.0));
            // 경로 글자와 목록 아이콘이 같은 선에서 시작한다
            assert_eq!(g.crumb.l + CRUMB_PAD, columns(g.list, [140.0, 130.0, 84.0]).name.0 + 4.0);
            // 좁은 칸: (경로 복사,) 보기 방식 단추, 그다음 책갈피가 빠지고, 경로는 칸 밖으로 나가지 않는다
            for w in [100.0, 150.0, 200.0, 240.0, 280.0, 330.0] {
                let g = geom_with(R::new(0.0, 0.0, w, 400.0), c);
                assert!(g.star.w() == 0.0 || g.crumb.r <= g.star.l, "w={w}");
                assert!(g.view.w() == 0.0 || (g.crumb.r <= g.view.l && g.view.r <= g.star.l), "w={w}");
                assert!(g.view.w() == 0.0 || g.star.w() > 0.0, "w={w}: the view button goes before the bookmark");
                assert!(g.copy.w() == 0.0 || (g.crumb.r <= g.copy.l && g.copy.r <= g.view.l && g.view.w() > 0.0), "w={w}: path copy goes first");
                assert!(g.crumb.l >= 0.0 && g.crumb.r <= w, "w={w}");
                assert!(addr_rect(&g).r <= w, "w={w}");
            }
            assert!(geom_with(R::new(0.0, 0.0, 120.0, 400.0), c).star.w() == 0.0);
            let g = geom_with(R::new(0.0, 0.0, 190.0, 400.0), c);
            assert!(g.view.w() == 0.0 && g.star.w() > 0.0, "a narrow pane keeps the bookmark and drops the view button");
        }
    }

    /// #181 짜임(Windows): 경로 줄 왼쪽에 뒤로·앞으로·위로·새로 고침, 오른쪽에 경로 복사. 보기 방식 단추는 아래쪽 줄 오른쪽,
    /// 책갈피는 없다. 좁으면 경로 복사, 새로 고침, 위로 순서로 빠지고 뒤로·앞으로는 남는다
    #[test]
    fn windows_pane_has_nav_buttons_and_a_foot_row() {
        let c = Chrome::WINDOWS;
        let g = geom_with(R::new(0.0, 0.0, 700.0, 520.0), c);
        let nav = [g.back, g.fwd, g.up, g.refresh];
        // 이동 단추: 줄 바탕의 선(8)부터 붙어 있고, 경로 줄 높이 그대로(누르는 자리 28 × 28)
        assert_eq!(g.back.l, SP_S);
        for (i, b) in nav.iter().enumerate() {
            assert!(b.w() == NAV_W && b.h() == PATH_H && b.t == g.head.b, "{i}: {b:?}");
            if i > 0 {
                assert_eq!(b.l, nav[i - 1].r);
            }
        }
        assert!(g.crumb.l > g.refresh.r && g.crumb.r <= g.copy.l && g.copy.r <= g.head.r - SP_M);
        assert_eq!(g.star.w(), 0.0);
        // 아래쪽 줄: 칸 맨 아래 24, 보기 방식 단추는 그 오른쪽, 글자 자리는 그 앞. 목록은 아래쪽 줄 위 8까지 (가로 스크롤 막대 자리)
        assert_eq!((g.foot.t, g.foot.b, g.foot.h()), (496.0, 520.0, FOOT_H));
        assert!(g.view.w() == VIEW_W && g.view.t >= g.foot.t && g.view.b <= g.foot.b && g.view.r == g.foot.r - SP_M);
        assert!(g.status.l == g.foot.l + SP_L && g.status.r <= g.view.l && g.status.t == g.foot.t);
        assert_eq!(g.list.b, g.foot.t - SP_S);
        if let Some((track, _)) = hbar(g.list, [140.0, 130.0, 84.0], true, 0.0).or_else(|| hbar(R::new(0.0, g.list.t, 300.0, g.list.b), [140.0, 130.0, 84.0], true, 0.0)) {
            assert!(track.t >= g.list.b && track.b <= g.foot.t, "{track:?}");
        }
        // 좁은 칸: 빠지는 순서와 경로가 칸 밖으로 나가지 않는 것
        let mut was = (true, true, true);
        for w in (100..=700).rev().step_by(10).map(|w| w as f32) {
            let g = geom_with(R::new(0.0, 0.0, w, 400.0), c);
            let now = (g.copy.w() > 0.0, g.refresh.w() > 0.0, g.up.w() > 0.0);
            assert!(g.back.w() == NAV_W && g.fwd.w() == NAV_W, "w={w}: back and forward always stay");
            assert!(!now.0 || now.1, "w={w}: path copy goes before refresh");
            assert!(!now.1 || now.2, "w={w}: refresh goes before up");
            assert!((!now.0 || was.0) && (!now.1 || was.1) && (!now.2 || was.2), "w={w}: nothing comes back as the pane narrows");
            was = now;
            assert!(g.crumb.l >= g.fwd.r && g.crumb.r <= w && addr_rect(&g).r <= w, "w={w}");
            assert!(g.view.w() == VIEW_W && g.view.r <= w, "w={w}: the view button stays in the foot row");
        }
        assert_eq!(was, (false, false, false), "a 100 wide pane keeps only back and forward");
        // 칸이 아주 낮아도 아래쪽 줄이 머리와 겹치지 않고, 목록 높이는 0 아래로 내려가지 않는다
        let g = geom_with(R::new(0.0, 0.0, 400.0, 110.0), c);
        assert!(g.foot.t >= g.header.b && g.list.h() >= 0.0);
    }

    /// 모든 보기에서 칸 가운데를 누르면 그 항목이 잡히고, 보이는 범위에 들어 있다
    #[test]
    fn every_view_maps_items_and_clicks_consistently() {
        let g = geom(R::new(0.0, 0.0, 190.0, 400.0));
        let cols = |w: f32| columns(R::new(0.0, 0.0, w, 400.0), [140.0, 130.0, 84.0]);
        assert!(cols(420.0).modified.is_some() && cols(420.0).size.is_none(), "date outlives size");
        assert!(cols(600.0).kind.is_some() && cols(600.0).size.is_some());
        assert!(cols(280.0).modified.is_none() && cols(280.0).name.1 > cols(280.0).name.0);
        let n = 137;
        for view in ViewMode::ALL {
            let grid = Grid::of(g.list, view);
            let page = grid.page(g.list);
            let max = (grid.content(n) - page).max(0.0);
            for scroll in [0.0, max / 2.0, max] {
                let shown = grid.visible(g.list, scroll, n);
                for vi in 0..n {
                    let it = grid.item(vi, scroll);
                    let (cx, cy) = (it.cx(), it.cy());
                    if !g.list.contains(cx, cy) {
                        continue;
                    }
                    assert_eq!(grid.at(cx, cy, scroll, n), Some(vi), "{view:?} scroll={scroll} vi={vi}");
                    assert!(shown.contains(&vi), "{view:?} scroll={scroll} vi={vi} not in {shown:?}");
                }
            }
            // 마지막 항목까지 스크롤하면 끝이 보인다
            let last = grid.item(n - 1, max);
            if grid.horiz {
                assert!(last.r <= g.list.r + 0.5 && last.b <= g.list.b - SCROLL_W, "{view:?} {last:?}");
            } else {
                assert!(last.b <= g.list.b + 0.5, "{view:?} {last:?}");
            }
        }
    }

    /// 목록 보기는 위에서 아래로 채운 뒤 옆 열로 넘어간다 (탐색기와 같다)
    #[test]
    fn list_view_fills_columns_top_to_bottom() {
        let g = geom(R::new(0.0, 0.0, 700.0, 520.0));
        let grid = Grid::of(g.list, ViewMode::List);
        assert!(grid.horiz && grid.rows > 1);
        let (a, b, c) = (grid.item(0, 0.0), grid.item(1, 0.0), grid.item(grid.rows, 0.0));
        assert_eq!(a.l, b.l);
        assert!(b.t > a.t);
        assert_eq!(c.t, a.t);
        assert!(c.l > a.l);
        // 가로로 스크롤하면 왼쪽으로 밀린다
        assert_eq!(grid.item(0, 50.0).l, a.l - 50.0);
    }

    /// 좁은 칸에 탭이 많아도 지금 탭과 새 탭(+)은 칩 줄 안(오른쪽 항목 수 자리 앞)에 보이고 누를 수 있다
    #[test]
    fn many_tabs_keep_active_and_add_reachable() {
        let g = geom(R::new(0.0, 0.0, 380.0, 600.0));
        let strip = chip_strip(&g, 60.0);
        for (n, active) in [(3, 1), (12, 0), (12, 6), (12, 11), (40, 39)] {
            let trs = tab_rects(strip, &vec![120.0; n], active);
            let a = trs[active];
            assert!(a.w() > 0.0 && a.l >= strip.l && a.r <= strip.r, "active tab visible: n={n} active={active} {a:?}");
            let add = add_rect(strip, &trs);
            assert!(add.r <= strip.r, "add button inside strip: n={n} {add:?}");
            let (x, y) = (a.cx(), a.cy());
            assert_eq!(trs.iter().filter(|r| r.contains(x, y)).count(), 1, "one tab under the cursor");
        }
        // 다 들어가면 칩마다 이름 길이대로 차례로
        let trs = tab_rects(strip, &[60.0, 90.0], 0);
        assert!(trs.windows(2).all(|w| w[0].r < w[1].l));
        assert_eq!((trs[0].w(), trs[1].w()), (60.0, 90.0));
        // 넘치면 지금 탭은 제 폭을 지키고 (이름이 잘리지 않게), 나머지가 줄어든다
        let natural = [150.0, 150.0, 150.0, 150.0, 150.0, 150.0];
        let trs = tab_rects(strip, &natural, 3);
        assert_eq!(trs[3].w(), 150.0, "{trs:?}");
        assert!(trs.iter().enumerate().all(|(i, r)| i == 3 || r.w() == 0.0 || (r.w() >= CHIP_MIN && r.w() < 150.0)), "{trs:?}");
        assert!(trs.iter().filter(|r| r.w() > 0.0).all(|r| r.r <= strip.r - 32.0 + 0.5), "{trs:?}");
        // 짧은 이름의 칩은 늘리지 않는다
        let trs = tab_rects(strip, &[150.0, 70.0, 150.0, 150.0], 0);
        assert!(trs[1].w() <= 70.0);
        // 필터 칩은 칩 줄 안, 칩 자리와 겹치지 않는다
        let chip = filter_chip(&g);
        assert!(chip.r <= g.head.r && chip_strip(&g, chip.w()).r <= chip.l);
        // 아주 좁은 칸에서도 필터 칩은 칸 왼쪽 여백 밖으로 나가지 않는다
        for w in [60.0, 120.0, 204.0] {
            let g = geom(R::new(100.0, 0.0, 100.0 + w, 600.0));
            let chip = filter_chip(&g);
            assert!(chip.l >= g.head.l + 8.0 - 0.01 && chip.r <= g.head.r, "w={w} {chip:?}");
        }
    }

    /// 보기만 하는 스크롤 표시: 다 보이면 없고, 넘치면 위에서 아래까지 목록 안에서 움직인다
    #[test]
    fn passive_thumb_shows_only_when_there_is_more() {
        let view = R::new(10.0, 100.0, 200.0, 300.0);
        assert!(passive_thumb(view, 202.0, 200.0, 0.0).is_none());
        let top = passive_thumb(view, 202.0, 400.0, 0.0).unwrap();
        assert_eq!((top.l, top.t, top.w(), top.h()), (202.0, 100.0, PASSIVE_THUMB_W, 100.0));
        let end = passive_thumb(view, 202.0, 400.0, 200.0).unwrap();
        assert_eq!(end.b, view.b);
        // 아주 길어도 알아볼 만큼은 크고, 지나치게 밀려도 목록 밖으로 나가지 않는다
        let far = passive_thumb(view, 202.0, 1e6, 2e6).unwrap();
        assert!(far.h() >= SP_XL && far.b <= view.b);
    }

    /// 가려진 탭이 있는 쪽에만 표시가 있고, 표시는 칩·새 탭과 겹치지 않으며 가장 가까운 가려진 탭으로 간다
    #[test]
    fn hidden_tabs_are_marked_on_their_side() {
        for w in [260.0, 380.0, 520.0, 900.0] {
            let strip = chip_strip(&geom(R::new(0.0, 0.0, w, 600.0)), 28.0);
            for (n, active) in [(2, 0), (5, 2), (12, 0), (12, 6), (12, 11), (40, 20)] {
                let trs = tab_rects(strip, &vec![140.0; n], active);
                let shown: Vec<usize> = (0..n).filter(|&i| trs[i].w() > 0.0).collect();
                let (first, last) = (shown[0], *shown.last().unwrap());
                assert!(shown.contains(&active));
                let more = tab_more(&trs);
                assert_eq!((more[0].is_some(), more[1].is_some()), (first > 0, last + 1 < n), "w={w} n={n} active={active} {trs:?}");
                let mut all: Vec<R> = shown.iter().map(|&i| trs[i]).chain(more.into_iter().flatten()).collect();
                all.push(add_rect(strip, &trs));
                all.sort_by(|a, b| a.l.total_cmp(&b.l));
                assert!(all.windows(2).all(|p| p[0].r <= p[1].l), "nothing overlaps: {all:?}");
                assert!(all[0].l >= strip.l && all[all.len() - 1].r <= strip.r + 0.01);
                assert_eq!(tab_more_target(&trs, true), (first > 0).then(|| (first, first - 1)));
                assert_eq!(tab_more_target(&trs, false), (last + 1 < n).then(|| (n - 1 - last, last + 1)));
            }
        }
        // 지금 탭만 들어가는 줄에서는 지금 탭이 남는 폭을 다 쓴다 (빈 곳을 두고 이름을 줄이지 않는다)
        let strip = R::new(0.0, 0.0, 200.0, 28.0);
        let trs = tab_rects(strip, &[300.0; 5], 2);
        assert!(trs.iter().filter(|r| r.w() > 0.0).count() == 1 && add_rect(strip, &trs).r > strip.r - 8.0, "{trs:?}");
        // 표시까지 놓을 자리가 없는 아주 좁은 줄에서는 지금 탭이 먼저다
        let trs = tab_rects(R::new(0.0, 0.0, 110.0, 28.0), &[140.0; 5], 2);
        assert!(trs[2].w() >= CHIP_MIN && tab_more(&trs) == [None, None]);
        assert_eq!(tab_more(&[]), [None, None]);
    }

    /// 회귀: 탭이 가려져 있어도 놓은 자리(보이는 탭 사이)에 들어간다
    #[test]
    fn drop_position_counts_only_visible_tabs() {
        let g = geom(R::new(0.0, 0.0, 380.0, 600.0));
        let strip = chip_strip(&g, 60.0);
        let trs = tab_rects(strip, &[120.0; 12], 6);
        let visible: Vec<usize> = (0..12).filter(|&i| trs[i].w() > 0.0).collect();
        let (first, last) = (visible[0], *visible.last().unwrap());
        assert!(first > 0 && last < 11, "both sides hidden: {visible:?}");
        // 마지막으로 보이는 탭 바로 뒤 → 그 탭 다음 자리 (맨 끝이 아니라)
        assert_eq!(drop_index(&trs, trs[last].r + 1.0), last + 1);
        // 첫 보이는 탭 앞 → 그 탭 자리 (맨 앞이 아니라)
        assert_eq!(drop_index(&trs, trs[first].l + 1.0), first);
        // 보이는 두 탭 사이
        assert_eq!(drop_index(&trs, trs[first + 1].l), first + 1);
        // 다 보일 때는 예전과 같다
        let all = tab_rects(strip, &[60.0; 3], 0);
        assert_eq!((drop_index(&all, 0.0), drop_index(&all, all[2].r + 1.0)), (0, 3));
    }
}
