//! 칸 하나 그리기: Windows와 맥이 함께 쓴다.
//! 앱은 자기 상태로 `PaneScene`(무엇을 그릴지)을 채우고, 여기서 그린다(어떻게 그릴지).
//! 아이콘·썸네일·유형 이름처럼 OS마다 다른 것만 `EntryArt`로 받는다

use super::glyph::*;
use super::sections::Sectioned;
use super::start::{drive_used, paint_gauge};
use super::toolbar::draw_view_icon;
use super::*;
use crate::listing::{Entry, Kind, drive_type_label, format_size, format_time_short};
use crate::palette::{R_CTRL, R_ROW, alpha};
use crate::pane::{OrderKey, Sort, Tab};

/// 칸 안에서 마우스가 올라간 곳 (앱의 Hit을 그리기 직전에 바꿔 넘긴다)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PaneHover {
    None,
    Tab(usize),
    TabClose(usize),
    TabAdd,
    /// 가려진 탭이 있다는 표시 (true: 앞쪽 ‹, false: 뒤쪽 ›)
    TabMore(bool),
    Star,
    /// 경로 줄 왼쪽의 이동 단추
    Back,
    Fwd,
    Up,
    Refresh,
    /// 경로 줄의 경로 복사 단추
    CopyPath,
    /// 보기 방식 단추 (아래쪽 줄, 없으면 경로 줄)
    ViewPick,
    Crumb(usize),
    CrumbEmpty,
    Header(SortKey),
    Row(usize),
    /// 스크롤 막대(손잡이나 길)
    Scroll,
    /// 자세히 보기의 가로 스크롤 막대
    HScroll,
    FilterClear,
    NetFix,
    /// Link 구역 머리글의 이름 (구역 번호): 누르면 그 자리에서 고친다
    ZoneName(u8),
}

/// 구역 머리글 h에서 이름이 시작하는 자리. Link면 그 앞에 아이콘이 있다
pub fn zone_name_l(h: R, link: bool) -> f32 {
    h.l + SP_S + if link { ICON + SP_S } else { 0.0 }
}

/// 구역 머리글 h에서 이름 글자의 폭: 이름 길이(name_w)대로, 다만 보이는 오른쪽 끝(view_r) 안에서 뒤의 개수(count_w)가 놓일 자리는 남긴다.
/// 이름이 길면 "…"로 줄고 개수는 늘 보인다
pub fn zone_name_w(h: R, link: bool, name_w: f32, count_w: f32, view_r: f32) -> f32 {
    // 잰 폭에 꼭 맞추면 다 들어가는 이름도 줄여지기도 해서 올림하고 1을 더 둔다
    (name_w.ceil() + 1.0).min((h.r.min(view_r) - zone_name_l(h, link) - SP_S - count_w).max(SP_XL))
}

/// 자세히 보기에서 줄과 머리글이 보이는 가로 자리. 옆으로 넘기는 넓은 목록도 열 머리글과 같은 자리에서 잘린다
/// (줄만 세로 스크롤 막대 밑까지 이어지지 않게)
pub fn list_span(list: R, view: ViewMode, cols: [f32; 3], wide: bool) -> R {
    if view.has_columns() && details_overflow(list, cols, wide).is_some() { R::new(list.l + SP_S, list.t, list.r - LIST_R_INSET, list.b) } else { list }
}

/// 구역 머리글 h에서 Link 이름을 눌러 고칠 수 있는 자리 (w: 이름의 너비)
pub fn zone_name_area(h: R, w: f32) -> R {
    let l = zone_name_l(h, true) - SP_XS;
    R::new(l, h.t + SP_XS, (l + w + SP_S).min(h.r), h.b)
}

/// 칩 줄 오른쪽의 필터 칩 (필터 글자가 있을 때)
pub struct FilterChip {
    pub chip: R,
    /// 입력 상자 자리, 개수 글자 자리, × 단추
    pub edit: R,
    pub count: R,
    pub clear: R,
    pub count_text: String,
    /// 필터 글자를 직접 그린다 (입력 상자가 그 자리에 없을 때)
    pub draw_text: bool,
}

/// 칸 하나를 그리는 데 필요한 것 (앱이 자기 상태로 채운다)
pub struct PaneScene<'a> {
    pub r: R,
    /// 칸의 탭들과 지금 탭, 정렬, 열 너비(수정한 날짜·유형·크기), 보기 방식
    pub tabs: &'a [Tab],
    pub current: usize,
    pub sort: Sort,
    pub cols: [f32; 3],
    pub view: ViewMode,
    /// 좁은 자세히 보기에서 열을 숨기지 않고 옆으로 넘긴다 (ui::details_list, 넘긴 양은 탭의 hscroll)
    pub wide: bool,
    /// 지금 칸, 칸이 여럿인지
    pub active: bool,
    pub multi: bool,
    /// 키보드 포커스가 이 칸 목록에 있다 (포커스 테두리)
    pub keyboard_here: bool,
    pub hover: PaneHover,
    /// 탭 칩 자리와 새 탭(+) 자리
    pub chips: Vec<R>,
    pub add: R,
    /// 가려진 탭이 있는 쪽 끝의 표시 (ui::tab_more). 탭을 끄는 동안에는 없다
    pub more: [Option<R>; 2],
    /// 항목 수·고른 개수 글. hot이면 진하게 (잠깐 뜨는 알림 글).
    /// 아래쪽 줄이 있는 짜임(geom의 foot)이면 그 왼쪽(geom의 status)에 그리고, count_rect는 칩 줄 오른쪽에 남긴 자리(탭 칩을 자르는 선)일 뿐이다.
    /// 아래쪽 줄이 없으면 칩 줄 오른쪽 count_rect에 그린다
    pub count_text: String,
    pub count_rect: R,
    pub count_hot: bool,
    pub filter: Option<FilterChip>,
    /// 경로 오른쪽 즐겨찾기 별 (폴더일 때만): 켜짐 여부
    pub starred: Option<bool>,
    /// 보기 방식 단추 (시작 화면에는 없다): 이 칸의 보기 메뉴가 열려 있는지
    pub view_button: Option<bool>,
    /// 경로 줄 왼쪽 이동 단추를 쓸 수 있는지: (뒤로, 앞으로, 위로). 새로 고침은 늘 쓸 수 있다.
    /// None이면 그리지 않는다 (자리는 geom의 back·fwd·up·refresh, 폭 0이면 없다)
    pub nav: Option<(bool, bool, bool)>,
    /// 경로 맨 앞 이름 (Windows "내 PC")
    pub root: Option<&'a str>,
    /// 경로 입력 중. 입력 상자가 없으면(그림 시험) 그 글자를 직접 그린다
    pub address: bool,
    pub address_text: Option<&'a str>,
    /// 이름 바꾸는 중이면 커서 줄 이름 상자의 테두리 자리. 긴 이름이면 이웃 칸·열 위로 넓어져서 목록을 다 그린 뒤 그린다
    pub rename_box: Option<R>,
    /// 이 칸에서 끌고 있는 탭, 이 칸에 탭을 놓을 자리
    pub dragged_tab: Option<usize>,
    pub tab_drop: Option<usize>,
    /// 탭 줄에서 여러 개 고른 탭 번호 (지금 탭 말고도 고른 것이 있을 때만 그린다, #159)
    pub picked_tabs: Vec<usize>,
    /// 끌어 온 것(파일, 다른 칸의 탭)을 이 칸에 놓는다 / 이 줄(폴더)에 놓는다
    pub drop_on_pane: bool,
    pub drop_row: Option<usize>,
    /// 끌어 온 파일을 이 공유 구역(#145, 구역 번호)에 놓는다: 칸 테두리 대신 그 구역 머리글을 강조한다
    pub drop_zone: Option<u8>,
    /// 네모 상자 고르기 (화면 좌표)
    pub marquee: Option<R>,
    /// 스크롤 막대를 잡고 끄는 중
    pub scroll_drag: bool,
    /// 목록 자리 안내 글 (빈 폴더, 불러오는 중, 열 수 없음)
    pub hint: Option<String>,
    /// 로그인·다시 연결 단추
    pub net_button: Option<(R, &'a str)>,
    /// 늦게 읽히는 폴더의 오가는 막대: 위치(0~1)
    pub loading: Option<f32>,
    /// 수정한 날짜를 짧게(오늘·어제) 쓸지와 그 기준 시각
    pub short_dates: bool,
    pub now: u64,
}

impl PaneScene<'_> {
    /// 지금 탭
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }
}

/// OS마다 다른 그림: 항목 아이콘, 썸네일, 유형 이름
pub trait EntryArt<G> {
    fn icon(&mut self, g: &mut G, tab: &Tab, e: &Entry, r: R);
    /// 썸네일을 bx 안에 그린다 (size는 DIP 크기). 아직 없으면 false
    fn thumbnail(&mut self, g: &mut G, tab: &Tab, e: &Entry, bx: R, size: f32, opacity: f32) -> bool;
    fn type_name(&mut self, tab: &Tab, e: &Entry) -> String;
}

/// 함께 고른 탭의 바탕 (#159): 지금 탭 바탕(accent_soft)을 칸 면 쪽으로 반만큼. 회색인 올림(hover)과 달리 강조 색을 품는다
pub fn picked_fill(t: &Theme) -> Color {
    mix(t.pane, t.accent_soft, 0.5)
}

/// 탭 사이 구분선의 높이와 진하기 (dim 색에 겹치는 양. 트리 가지 선과 같다)
pub const TAB_SEP_H: f32 = 14.0;
pub const TAB_SEP_ALPHA: f32 = 0.45;

/// 지금 칸 테두리에 섞는 강조 색(공간 색)의 양: 카드 면에서 강조 색 쪽으로. 선택 바탕보다 진하고 강조 색보다는 옅게
pub const ACTIVE_BORDER_MIX: f32 = 0.45;

/// 칸 테두리 두께와 색: 칸이 여럿이면 지금 칸에만 강조 색(공간 색)의 옅은 1px 선, 나머지는 같은 옅은 선
/// (밝은 테마는 선 없음). 끌어 놓을 대상일 때는 강조 색 2px.
/// 고대비에서는 모든 칸을 2px로 두고 활성 칸만 포커스 색으로 바꿔 두께는 그대로 둔다.
/// 선은 카드 위에 덧그려서 두께가 달라도 칸 안의 자리는 움직이지 않는다
fn border(t: &Theme, s: &PaneScene) -> (f32, Color) {
    let dropping = s.drop_on_pane;
    let current = s.active && s.multi;
    let border_w = if t.high_contrast || dropping { 2.0 } else if t.dark || current { 1.0 } else { 0.0 };
    let border_c = match () {
        _ if dropping => t.accent,
        _ if t.high_contrast && current => t.focus,
        _ if current && !t.high_contrast => mix(t.pane, t.accent, ACTIVE_BORDER_MIX),
        _ => t.pane_border,
    };
    (border_w, border_c)
}

/// 카드, 칩 줄(탭·새 탭·개수 또는 필터 칩), 경로 줄(탐색 단추·경로·별·경로 입력 자리)
pub fn paint_pane_head(gfx: &impl Canvas, t: &Theme, s: &PaneScene) {
    let t = *t;
    let (r, p_hover) = (s.r, s.hover);
    let (active, multi) = (s.active, s.multi);
    let tab = s.tab();
    let g = geom(r);
    let (trs, add) = (&s.chips, s.add);

    // 카드: 지금 칸은 흰 면에 진한 그림자로 떠 있고, 다른 칸은 창 바탕 쪽으로 가라앉는다.
    // 칸이 하나뿐이면 옅은 그림자만. 지금 칸의 옅은 강조 색 테두리와 고대비의 테두리는 paint_pane_border가 그린다
    let sunk = multi && !active && !t.high_contrast;
    if active && multi && !t.high_contrast {
        soft_shadow(gfx, r, RADIUS, SHADOW_M.0, SHADOW_M.1, t.dark);
    } else if !multi && !t.high_contrast && !t.dark {
        soft_shadow(gfx, r, RADIUS, SHADOW_S.0, SHADOW_S.1, false);
    }
    gfx.fill_round(r, RADIUS, if sunk { crate::palette::sunk(&t) } else { t.pane });

    // 칩 줄: 탭 칩. 지금 탭은 바탕이 있는 칩(지금 칸이면 옅은 강조 색 바탕에 강조 색 글자), 나머지는 글자만이고 올리면 옅은 바탕.
    // 오른쪽 자리(필터 칩·개수) 앞까지만 그린다 (좁은 칸에서 겹치면 누르기도 오른쪽 자리가 먼저)
    let right = s.filter.as_ref().map_or(s.count_rect, |f| f.chip);
    gfx.clip(R::new(r.l + 1.0, g.head.t, (right.l - SP_XS).max(r.l + 1.0), g.head.b));
    let hovered_tab = match p_hover {
        PaneHover::Tab(ht) | PaneHover::TabClose(ht) => Some(ht),
        _ => None,
    };
    for (i, tr) in trs.iter().enumerate() {
        // 칸이 좁아 가려진 탭 (휠·Ctrl+Tab으로 닿는다)
        if tr.w() <= 0.0 {
            continue;
        }
        let current = i == s.current;
        let hovered = hovered_tab == Some(i);
        // 함께 고른 탭(#159): 지금 탭보다 옅은 강조 색 바탕에 보통 글자 (올려도 그대로)
        let picked = !current && s.picked_tabs.len() > 1 && s.picked_tabs.contains(&i);
        if current {
            gfx.fill_round(*tr, tr.h() / 2.0, if active { t.accent_soft } else { well(&t) });
            // 고대비에서는 바탕색만으로 구분이 어려우니 테두리를 더한다
            if t.high_contrast {
                gfx.stroke_round(tr.inset(0.5, 0.5), tr.h() / 2.0, if active { t.focus } else { t.pane_border }, 1.0);
            }
        } else if picked {
            gfx.fill_round(*tr, tr.h() / 2.0, picked_fill(&t));
            if t.high_contrast {
                gfx.stroke_round(tr.inset(0.5, 0.5), tr.h() / 2.0, t.pane_border, 1.0);
            }
        } else if hovered {
            gfx.fill_round(*tr, tr.h() / 2.0, t.hover);
        }
        let closable = s.tabs.len() > 1 && (current || hovered);
        let label = R::new(tr.l + SP_M, tr.t, if closable { close_rect(*tr).l - SP_HAIR } else { tr.r - SP_M }, tr.b);
        let fg = if current && active { t.chip_text } else { t.text };
        let color = if s.dragged_tab == Some(i) { alpha(fg, 0.5) } else { fg };
        gfx.text(&s.tabs[i].loc.title(), label, Font::Normal, color);
        if closable {
            let cr = close_rect(*tr);
            if p_hover == PaneHover::TabClose(i) {
                gfx.fill_round(cr, cr.h() / 2.0, alpha(t.text, A_PRESS));
            }
            gfx.glyph(G_CLOSE, cr, true, if p_hover == PaneHover::TabClose(i) { t.text } else { t.dim });
        }
    }
    // 탭 사이 구분선: 바탕 없는 탭끼리 붙은 곳에만 짧은 세로선 (어디서 탭이 끝나는지 보이게, #166).
    // 바탕이 있는 탭(지금 탭, 올린 탭) 옆에는 긋지 않는다. 색은 트리 가지 선과 같다
    let tab_line = alpha(t.dim, TAB_SEP_ALPHA);
    for (i, pair) in trs.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let filled = |k: usize| k == s.current || hovered_tab == Some(k) || (s.picked_tabs.len() > 1 && s.picked_tabs.contains(&k));
        if a.w() <= 0.0 || b.w() <= 0.0 || filled(i) || filled(i + 1) {
            continue;
        }
        let (x, mid) = (((a.r + b.l) / 2.0).round(), (a.t + a.b) / 2.0);
        gfx.fill(R::new(x - 0.5, mid - TAB_SEP_H / 2.0, x + 0.5, mid + TAB_SEP_H / 2.0), tab_line);
    }
    // 가려진 탭이 있는 쪽의 ‹ ›: 새 탭(+)과 같은 모양. 이것이 없으면 탭이 더 있는지 보이지 않는다
    for (r, back) in s.more.iter().zip([true, false]).filter_map(|(r, back)| r.map(|r| (r, back))) {
        let hot = p_hover == PaneHover::TabMore(back);
        if hot {
            gfx.fill_round(r, r.w().min(r.h()) / 2.0, t.hover);
        }
        gfx.glyph(if back { G_CHEVRON_LEFT } else { G_CHEVRON }, r, true, if hot { t.text } else { t.dim });
    }
    // 새 탭(+): 평소엔 흐리게, 올리면 옅은 바탕
    if p_hover == PaneHover::TabAdd {
        gfx.fill_round(add, add.h() / 2.0, t.hover);
    }
    gfx.glyph_font(G_ADD, add, Font::GlyphMid, if p_hover == PaneHover::TabAdd { t.text } else { t.dim });
    // 끌어 놓을 자리
    if let Some(at) = s.tab_drop {
        let x = trs.get(at).map(|tr| tr.l - SP_HAIR).or(trs.last().map(|tr| tr.r + SP_HAIR)).unwrap_or(g.head.l + SP_S);
        gfx.fill_round(R::new(x - 1.5, add.t, x + 1.5, add.b), 1.5, t.accent);
    }
    gfx.unclip();

    // 칩 줄 오른쪽: 필터 칩(글자를 치면), 아니면 항목 수·고른 개수 (아래쪽 줄이 있으면 개수는 그쪽에)
    match &s.filter {
        None if g.foot.h() > 0.0 => {}
        None => gfx.text(&s.count_text, s.count_rect, Font::Small, if s.count_hot { t.text } else { t.faint }),
        Some(f) => {
            let fchip = f.chip;
            gfx.fill_round(fchip, fchip.h() / 2.0, t.accent_soft);
            if t.high_contrast {
                gfx.stroke_round(fchip.inset(0.5, 0.5), fchip.h() / 2.0, t.border, 1.0);
            }
            gfx.glyph(G_FILTER, R::new(fchip.l + SP_S, fchip.t, fchip.l + SP_S + ICON, fchip.b), true, t.chip_text);
            // 지금 칸에서는 입력 상자(자식 창)가 이 자리에 글자를 그린다
            if f.draw_text {
                gfx.text(&tab.filter, f.edit, Font::Normal, t.text);
            }
            let cw = gfx.measure(&f.count_text, Font::Small);
            gfx.text(&f.count_text, R::new(f.count.r - cw - 1.0, f.count.t, f.count.r, f.count.b), Font::Small, t.dim);
            if p_hover == PaneHover::FilterClear {
                gfx.fill_round(f.clear, f.clear.h() / 2.0, alpha(t.text, A_PRESS));
            }
            gfx.glyph(G_CLOSE, f.clear, true, t.dim);
        }
    }

    // 이동 단추 (경로 줄 왼쪽): 단추 판 없이 그림만, 올리면 옅은 바탕. 쓸 수 없으면 흐리게. 새로 고침은 늘 쓸 수 있다
    if let Some((can_back, can_fwd, can_up)) = s.nav {
        let off = if t.high_contrast { t.faint } else { alpha(t.dim, 0.45) };
        for (b, glyph, on, h) in [(g.back, G_CHEVRON_LEFT, can_back, PaneHover::Back), (g.fwd, G_CHEVRON, can_fwd, PaneHover::Fwd), (g.up, G_SORT_UP, can_up, PaneHover::Up), (g.refresh, G_REFRESH, true, PaneHover::Refresh)] {
            if b.w() <= 0.0 {
                continue;
            }
            let hot = on && p_hover == h;
            if hot {
                gfx.fill_round(b.inset(SP_HAIR, SP_HAIR), R_CTRL, t.hover);
            }
            gfx.glyph(glyph, b, false, if !on { off } else if hot { t.text } else { t.dim });
        }
    }
    // 보기 방식: 지금 모양 그림과 작은 아래 화살표. 메뉴가 열려 있으면 옅은 강조 색
    let view_button = || {
        let Some(open) = s.view_button.filter(|_| g.view.w() > 0.0) else { return };
        let hot = p_hover == PaneHover::ViewPick;
        if open {
            gfx.fill_round(g.view, R_CTRL, t.accent_soft);
        } else if hot {
            gfx.fill_round(g.view, R_CTRL, t.hover);
        }
        let c = if open { t.chip_text } else if hot { t.text } else { t.dim };
        // 모양 그림 22 + 화살표 14가 단추(44) 안 양쪽 4 사이에 들어간다. 아래 화살표는 무게가 위에 있어 1 내린다 (눈 보정)
        draw_view_icon(gfx, R::new(g.view.l + SP_XS, g.view.t, g.view.l + SP_XS + 22.0, g.view.b), s.view, c);
        gfx.glyph(G_CHEVRON_DOWN, R::new(g.view.r - SP_XS - 14.0, g.view.t + 1.0, g.view.r - SP_XS, g.view.b + 1.0), true, if open { c } else { t.faint });
    };
    // 아래쪽 줄: 왼쪽 개수·고른 크기, 오른쪽 보기 방식 단추. 지금 칸이 아닌 칸은 글자를 한 단계 옅게
    if g.foot.h() > 0.0 {
        let c = if s.count_hot {
            t.text
        } else if active || !multi {
            t.dim
        } else {
            t.faint
        };
        gfx.text(&s.count_text, g.status, Font::Small, c);
        view_button();
    }

    // 경로: 상자 없이 글자만. 경로 위에 올리면 옅은 바탕(빈 곳을 누르면 경로 입력), 조각에 올리면 그 조각이 한 단계 진하게
    if s.address {
        let ar = addr_rect(&g);
        gfx.fill_round(ar, R_CTRL, t.field);
        gfx.stroke_round(ar.inset(0.75, 0.75), R_CTRL, t.accent, 1.5);
        if let Some(text) = s.address_text {
            gfx.text(text, R::new(ar.l + SP_S, ar.t, ar.r - SP_S, ar.b), Font::Path, t.text);
        }
    } else {
        let over_path = matches!(p_hover, PaneHover::CrumbEmpty | PaneHover::Crumb(_));
        if over_path {
            gfx.fill_round(g.crumb, R_CTRL, t.hover);
        }
        let cs = crumbs(gfx, g.crumbs, &tab.loc, s.root);
        let n = cs.len();
        // 책갈피: 이 폴더가 즐겨찾기에 있으면 채운 책갈피(강조 색), 없으면 빈 책갈피
        if let Some(on) = s.starred.filter(|_| g.star.w() > 0.0) {
            let hot = p_hover == PaneHover::Star;
            if hot {
                gfx.fill_round(g.star, R_CTRL, t.hover);
            }
            let c = if !on {
                if hot { t.text } else { t.dim }
            } else if t.high_contrast {
                t.text
            } else {
                t.accent
            };
            gfx.glyph(if on { G_BOOKMARK_FILL } else { G_BOOKMARK }, g.star, false, c);
        }
        // 경로 복사: 폴더를 보고 있을 때만 (내 PC·새 탭에는 복사할 경로가 없다). 평소에는 숨기고 경로 줄에
        // 마우스를 올리면 보인다. 자리는 늘 비워 두어 단추가 나타나도 경로 글자가 밀리지 않는다
        let near = matches!(p_hover, PaneHover::Crumb(_) | PaneHover::CrumbEmpty | PaneHover::CopyPath | PaneHover::Star | PaneHover::ViewPick);
        if g.copy.w() > 0.0 && tab.loc.dir().is_some() && near {
            let hot = p_hover == PaneHover::CopyPath;
            if hot {
                gfx.fill_round(g.copy, R_CTRL, t.hover);
            }
            gfx.glyph(G_COPY, g.copy, false, if hot { t.text } else { t.dim });
        }
        // 아래쪽 줄이 없는 짜임: 보기 방식 단추는 경로 줄 오른쪽 (경로를 입력하는 동안은 숨는다)
        if g.foot.h() <= 0.0 {
            view_button();
        }
        gfx.clip(g.crumbs);
        for (i, c) in cs.iter().enumerate() {
            let last = i + 1 == n;
            if p_hover == PaneHover::Crumb(i) {
                gfx.fill_round(R::new(c.x0, g.crumb.t + SP_HAIR, c.x1, g.crumb.b - SP_HAIR), R_ROW, t.sel_inactive);
            }
            if c.label == "…" && !last {
                gfx.glyph(G_MORE, R::new(c.x0, g.crumb.t, c.x1, g.crumb.b), true, t.dim);
            } else {
                gfx.text(&c.label, R::new(c.x0 + CRUMB_PAD, g.crumb.t, c.x1 - CRUMB_PAD / 2.0, g.crumb.b), Font::Normal, if last { t.text } else { t.dim });
            }
            if !last {
                gfx.glyph(G_CHEVRON, R::new(c.x1, g.crumb.t, c.x1 + CHEV_W, g.crumb.b), true, t.faint);
            }
        }
        gfx.unclip();
    }
}

/// 두 색을 섞는다 (k=0이면 a, 1이면 b)
/// 전체 용량을 모르는 드라이브 (조회 실패, 빈 광 드라이브 등)
pub const NO_CAPACITY: &str = "용량 정보 없음";
/// 크기 칸의 사용률 막대: 굵기와 폭 (칸이 넓으면 GAUGE_W까지, 기본 폭에서는 남는 만큼 작게)
const GAUGE_H: f32 = 4.0;
const GAUGE_W: f32 = 64.0;
const GAUGE_MIN_W: f32 = 16.0;
/// 두 수치를 다 적을 때 막대가 이보다 짧아지면 전체 용량만 적는다
const GAUGE_WIDE_MIN_W: f32 = 32.0;

/// 드라이브의 남은 용량과 전체 용량을 뜻과 함께 ("193 GB 사용 가능 / 전체 1.8 TB"). 전체를 모르면 NO_CAPACITY
pub fn drive_capacity(free: u64, total: u64) -> String {
    if total == 0 { NO_CAPACITY.to_string() } else { format!("{} 사용 가능 / 전체 {}", format_size(free), format_size(total)) }
}

/// 자세히 보기 줄(위쪽 y)에서 크기 열의 글자 자리
pub fn size_text_rect(col: (f32, f32), y: f32) -> R {
    R::new(col.0 + SP_S, y, col.1 - SP_S, y + ROW_H)
}

/// 드라이브 줄의 크기 칸에 그릴 것. 모두 칸(cell) 안에 놓인다
#[derive(Debug, PartialEq)]
pub struct DriveCell {
    /// 오른쪽에 붙여 쓰는 글자
    pub text: Option<String>,
    /// 사용률 막대의 자리와 쓴 비율 (0~1). 용량을 모르면 없다
    pub bar: Option<(R, f32)>,
    /// 남은 용량과 전체 용량이 (모르면 모른다는 말이) 다 적혔는지. 아니면 줄의 말풍선이 알려 준다 (drive_tip)
    pub full: bool,
}

/// 드라이브 줄의 크기 칸: 넓으면 두 수치와 막대, 기본 폭에서는 전체 용량과 작은 막대, 더 좁으면 전체 용량만, 그보다 좁으면 막대만.
/// 글자는 칸에 다 들어갈 때만 적는다 (잘린 수치는 읽히지 않는다)
pub fn drive_cell(gfx: &impl Canvas, free: u64, total: u64, cell: R) -> DriveCell {
    let width = |s: &str| gfx.measure(s, Font::Meta);
    let Some(used) = drive_used(free, total) else {
        let text = [NO_CAPACITY, "정보 없음"].into_iter().find(|s| width(s) <= cell.w());
        return DriveCell { text: text.map(str::to_string), bar: None, full: text == Some(NO_CAPACITY) };
    };
    // 막대는 글자 왼쪽에, 줄 가운데 높이로
    let cy = cell.cy();
    let bar_left_of = |text_w: f32| {
        let r = cell.r - text_w - SP_S;
        R::new((r - GAUGE_W).max(cell.l), cy - GAUGE_H / 2.0, r, cy + GAUGE_H / 2.0)
    };
    let (long, short) = (drive_capacity(free, total), format_size(total));
    let (long_w, short_w) = (width(&long), width(&short));
    if long_w + SP_S + GAUGE_WIDE_MIN_W <= cell.w() {
        DriveCell { text: Some(long), bar: Some((bar_left_of(long_w), used)), full: true }
    } else if short_w + SP_S + GAUGE_MIN_W <= cell.w() {
        DriveCell { text: Some(short), bar: Some((bar_left_of(short_w), used)), full: false }
    } else if short_w <= cell.w() {
        DriveCell { text: Some(short), bar: None, full: false }
    } else if cell.w() >= GAUGE_MIN_W {
        DriveCell { text: None, bar: Some((R::new(cell.l, cy - GAUGE_H / 2.0, cell.r, cy + GAUGE_H / 2.0), used)), full: false }
    } else {
        DriveCell { text: None, bar: None, full: false }
    }
}

/// 드라이브 줄의 말풍선에 적을 용량: 크기 칸(size_cell, 열이 숨었거나 자세히 보기가 아니면 None)에 두 수치가 다 보이면 없다
pub fn drive_tip(gfx: &impl Canvas, e: &Entry, size_cell: Option<R>) -> Option<String> {
    if e.kind != Kind::Drive || size_cell.is_some_and(|cell| drive_cell(gfx, e.free, e.size, cell).full) {
        return None;
    }
    Some(drive_capacity(e.free, e.size))
}

/// 줄의 말풍선 글: 줄여 보인 이름의 전체(name)와 드라이브 용량(capacity)을 함께, 둘 다 없으면 말풍선도 없다
pub fn row_tip_text(name: Option<String>, capacity: Option<String>) -> Option<String> {
    match (name, capacity) {
        (Some(n), Some(c)) => Some(format!("{n} · {c}")),
        (n, c) => n.or(c),
    }
}

/// 열 머리글, 줄·칸, 안내 글, 네트워크 단추, 스크롤 막대, 네모 고르기, 불러오기 막대
pub fn paint_pane_list<G: Canvas>(gfx: &mut G, art: &mut impl EntryArt<G>, t: &Theme, s: &PaneScene) {
    let t = *t;
    let p_hover = s.hover;
    let active = s.active;
    let keyboard_here = s.keyboard_here;
    let tab = s.tab();
    let g = geom(s.r);
    let (short_dates, now) = (s.short_dates, s.now);

    // 경로 줄과 열 머리글 사이 가는 선 (열 머리글 아래 선과 같은 폭)
    gfx.fill(R::new(g.list.l + SP_S, g.header.t, g.list.r - LIST_R_INSET, g.header.t + 1.0), t.border);

    // 열 머리글. 좁은 자세히 보기를 옆으로 넘길 때는 넓은 자리(dl)에 놓고 목록 폭으로 자른다
    let dl = if s.view.has_columns() { details_list(g.list, s.cols, s.wide, tab.hscroll) } else { g.list };
    let cols = if s.view.has_columns() { details_cols(g.list, s.cols, s.wide, tab.hscroll) } else { columns(g.list, s.cols) };
    let header = |gfx: &G, (l, rr): (f32, f32), label: &str, key: SortKey, right: bool| {
        let sorted = s.sort.key == key;
        let color = if sorted || p_hover == PaneHover::Header(key) { t.text } else { t.dim };
        let tr = R::new(l + SP_S, g.header.t, rr - SP_S, g.header.b);
        gfx.text(label, tr, if right { Font::Right } else { Font::Normal }, color);
        if sorted {
            let glyph = if s.sort.desc { G_SORT_DOWN } else { G_SORT_UP };
            let gx = if right { l } else { (tr.l + gfx.measure(label, Font::Normal) + SP_XS).min(rr - ICON - SP_HAIR) };
            gfx.glyph(glyph, R::new(gx, g.header.t, gx + ICON, g.header.b), true, t.dim);
        }
    };
    // 만든 날짜로 늘어놓은 동안에는 날짜 자리(열 머리글·정렬 칩·날짜 칸)가 만든 날짜를 보인다
    let by_created = tab.arranged.key == OrderKey::Created;
    let date_label = if by_created { OrderKey::Created.label() } else { DATE_HEADER };
    if s.view.has_columns() {
        gfx.clip(R::new(g.list.l + SP_S, g.header.t, g.list.r - LIST_R_INSET, g.header.b));
        header(gfx, (cols.name.0 - SP_XS, cols.name.1), "이름", SortKey::Name, false);
        if let Some(c) = cols.modified {
            header(gfx, c, date_label, SortKey::Modified, false);
        }
        if let Some(c) = cols.kind {
            header(gfx, c, "유형", SortKey::Type, false);
        }
        if let Some(c) = cols.size {
            header(gfx, c, "크기", SortKey::Size, true);
        }
        gfx.unclip();
        gfx.fill(R::new(g.list.l + SP_S, g.header.b - 1.0, g.list.r - LIST_R_INSET, g.header.b), t.border);
    } else {
        // 아이콘·목록 보기: 열 대신 정렬 버튼. 지금 기준은 바탕이 있는 버튼으로 보인다
        for (key, label, cr) in sort_chips(gfx, g.header, s.sort.key) {
            let sorted = s.sort.key == key;
            let hot = p_hover == PaneHover::Header(key);
            let label = if key == SortKey::Modified { date_label } else { label };
            if sorted {
                gfx.fill_round(cr, cr.h() / 2.0, well(&t));
                if t.high_contrast {
                    gfx.stroke_round(cr.inset(0.5, 0.5), cr.h() / 2.0, t.border, 1.0);
                }
            } else if hot {
                gfx.fill_round(cr, cr.h() / 2.0, t.hover);
            }
            let tr = R::new(cr.l + SP_M, cr.t, cr.r - if sorted { SP_M + ICON } else { SP_M }, cr.b);
            gfx.text(label, tr, Font::Normal, if sorted || hot { t.text } else { t.dim });
            if sorted {
                let glyph = if s.sort.desc { G_SORT_DOWN } else { G_SORT_UP };
                gfx.glyph(glyph, R::new(cr.r - SP_M - ICON, cr.t, cr.r - SP_M, cr.b), true, t.dim);
            }
        }
    }

    // 행·칸: 보이는 부분만 그린다. 맨 위에 고정한 항목이 따라오면(#122) 그 아래로 지나가는 것을 먼저 묶음 아래로 잘라 그리고,
    // 고정한 항목을 그 위 묶음 자리에 그린다 (스크롤하지 않았으면 두 자리가 겹치지 않아 예전 그대로다).
    // 트리 보기에서 위에 붙은 폴더 줄(#225)도 같다: 다른 줄은 그 아래로 잘라 그리고, 붙은 줄은 저마다 보이는 부분만큼 잘라 그린다
    let sections = tab.shown_sections();
    let grid = Sectioned::of_tab(Grid::of(dl, s.view), tab, g.list);
    let band = grid.band(g.list);
    let stuck = grid.stuck(&tab.tree_rows, g.list, tab.scroll);
    let below = grid.uncovered(&stuck, g.list);
    let span = list_span(g.list, s.view, s.cols, s.wide);
    let within = |r: R| R::new(r.l.max(span.l), r.t, r.r.min(span.r), r.b);
    gfx.clip(within(below));
    // 분류 방법의 묶음 머리글: 이름과 개수, 그 뒤로 가는 선. Link 구역은 이름 앞에 Link 아이콘 (폴더 둘인지 셋 이상인지 갈린다)
    let head = |gfx: &G, k: usize| {
        let (h, section) = (grid.header(k, tab.scroll), &sections[k]);
        let name = tab.heading(section);
        let link = (section.zone as usize).checked_sub(1).and_then(|z| tab.zones.get(z)).filter(|z| !z.member);
        let tr = R::new(zone_name_l(h, link.is_some()), h.t + SP_XS, h.r, h.b);
        // 공유 구역(#145)은 개수 대신 그 상태를 (읽는 중, 접힘, 찾을 수 없음 …)
        let count = tab.zone_status(section.zone, section.len).unwrap_or_else(|| section.len.to_string());
        let cw = gfx.measure(&count, Font::Normal);
        let lw = zone_name_w(h, link.is_some(), gfx.measure(name, Font::Strong), cw, g.list.r - LIST_R_INSET);
        if let Some(z) = link {
            gfx.glyph(crate::ui::link_menu::link_glyph(z.linked), R::new(h.l + SP_S, tr.t, h.l + SP_S + ICON, tr.b), false, t.text);
            if s.hover == PaneHover::ZoneName(section.zone) {
                gfx.fill_round(zone_name_area(h, lw), R_CTRL, t.hover);
            }
        }
        gfx.text(name, R::new(tr.l, tr.t, tr.l + lw, tr.b), Font::Strong, t.text);
        gfx.text(&count, R::new(tr.l + lw + SP_S, tr.t, h.r, h.b), Font::Normal, t.faint);
        let line_l = tr.l + lw + SP_S + cw + SP_M;
        let mid = (tr.t + h.b) / 2.0;
        if line_l < h.r {
            gfx.fill(R::new(line_l, mid - 0.5, h.r, mid + 0.5), t.border);
        }
    };
    for k in grid.visible_headers(dl, tab.scroll).filter(|&k| grid.has_header(k)) {
        head(gfx, k);
    }
    // 여러 개를 골랐으면 그중 포커스가 어느 것인지도 보인다
    let many_selected = tab.selection_stats().0 > 1;
    let frozen = grid.frozen_items();
    let pins = tab.pinned();
    let passing = grid.visible(R::new(dl.l, below.t, dl.r, dl.b), tab.scroll, tab.view.len());
    let rows = passing.map(|vi| (vi, None)).chain(stuck.iter().map(|k| (k.vi, Some(k)))).chain(frozen.clone().map(|vi| (vi, None)));
    for (vi, stuck) in rows {
        if let Some(k) = stuck {
            gfx.unclip();
            gfx.clip(within(R::new(g.list.l, k.seen.t, g.list.r, k.seen.b)));
        }
        if vi == frozen.start
            && let Some(b) = band
        {
            // 따라오는 고정 묶음: 그 자리 안에만 (마지막 고정 줄 아래 선의 반 픽셀까지). '고정됨' 머리글도 여기서
            gfx.unclip();
            gfx.clip(within(R::new(b.l, b.t, b.r, b.b + 1.0)));
            if grid.has_header(0) {
                head(gfx, 0);
            }
        }
        let e = &tab.entries[tab.view[vi] as usize];
        let it = stuck.map_or_else(|| grid.item(vi, tab.scroll), |k| k.r);
        // 선택(바탕)과 키보드 포커스(테두리)는 따로 보인다. 포커스는 활성 칸에만, 선택한 하나와 겹치면 바탕만으로
        let focused = keyboard_here && vi == tab.cursor && (!e.selected || many_selected);
        let fg = if e.selected && active { t.sel_text } else { t.text };
        let renaming_here = s.rename_box.is_some() && vi == tab.cursor;
        // 맨 위에 고정한 항목의 핀 (이름 오른쪽 끝, 타일은 오른쪽 위). 핀 자리만큼 이름이 줄어든다
        let pin_c = if e.selected && active { fg } else { t.dim };
        let pin_w = if e.top { ICON + SP_XS } else { 0.0 };
        // 몇 폴더에서만 보이는 Link 파일의 이름표 (#168): 이름 바로 뒤 (타일은 오른쪽 위). 이름표 자리만큼 이름이 줄어든다
        let tag = tab.scope_tag(e);
        // 항목 바탕과 테두리: 고른 것·마우스가 올라간 것은 바탕, 끌어 놓을 곳이면 강조 테두리, 아니면 키보드 초점 테두리
        let item_bg = |gfx: &G, r: R| {
            if e.selected {
                gfx.fill_round(r, R_ROW, if active { t.sel } else { t.sel_inactive });
            } else if p_hover == PaneHover::Row(vi) {
                gfx.fill_round(r, R_ROW, t.hover);
            }
            if s.drop_row == Some(vi) {
                accent_ring(gfx, &t, r);
            } else if focused {
                focus_ring(gfx, &t, r, R_ROW);
            }
        };
        if grid.cell == CellKind::Icon {
            // 작은 아이콘·목록: 칸 하나에 작은 아이콘과 이름
            let cell = R::new(it.l, it.t + 1.0, it.r - SP_XS, it.b - 1.0);
            item_bg(gfx, cell);
            let iy = it.t + (ROW_H - ICON) / 2.0;
            art.icon(gfx, tab, e, R::new(it.l + ICON_ICON_L, iy, it.l + ICON_ICON_L + ICON, iy + ICON));
            if !renaming_here {
                let fg = if e.is_hidden() && !(e.selected && active) { t.faint } else { fg };
                let nr = icon_name_rect(it);
                name_and_tag(gfx, &t, e, R::new(nr.l, nr.t, nr.r - pin_w, nr.b), tag, fg, pin_c);
            }
            if e.top {
                draw_pin(gfx, R::new(cell.r - SP_XS - ICON, iy, cell.r - SP_XS, iy + ICON), true, pin_c);
            }
            continue;
        }
        if let CellKind::Tile(thumb) = grid.cell {
            let tile = R::new(it.l + SP_XS, it.t + SP_XS, it.r - SP_XS, it.b - SP_XS);
            item_bg(gfx, tile);
            let cx = it.cx();
            let bx = R::new(cx - thumb / 2.0, it.t + SP_S, cx + thumb / 2.0, it.t + SP_S + thumb);
            let opacity = if e.is_hidden() { 0.55 } else { 1.0 };
            if !art.thumbnail(gfx, tab, e, bx, thumb, opacity) {
                // 썸네일이 오기 전까지는 작은 아이콘
                let my = bx.cy();
                art.icon(gfx, tab, e, R::new(cx - ICON, my - ICON, cx + ICON, my + ICON));
            }
            let cap = R::new(tile.l + SP_XS, bx.b + SP_S, tile.r - SP_XS, tile.b);
            if !renaming_here {
                // 그림 아래 두 줄은 글꼴이 글자 덩어리 단위로 끊는다. 자모로 나뉜 한글만 합쳐 보인다
                let name = String::from_utf16_lossy(e.name());
                gfx.text(&crate::typo::display_name(&name), cap, Font::Caption, if e.is_hidden() { t.faint } else { fg });
            }
            if e.top {
                draw_pin(gfx, R::new(tile.r - SP_HAIR - ICON, tile.t + SP_HAIR, tile.r - SP_HAIR, tile.t + SP_HAIR + ICON), true, pin_c);
            }
            if let Some(tag) = tag {
                let w = tag_width(gfx, tag).min(tile.w() - SP_XS * 2.0);
                let at = R::new(tile.r - SP_XS - w, tile.t + SP_XS, tile.r - SP_XS, tile.t + SP_XS + TAG_H);
                // 그림 위에 놓이므로 칸 면을 먼저 깐다
                gfx.fill_round(at, TAG_H / 2.0, t.pane);
                draw_tag(gfx, &t, at, tag, t.dim);
            }
            continue;
        }
        let y = it.t;
        let row = R::new(dl.l + SP_S, y + 1.0, dl.r - LIST_R_INSET, y + ROW_H - 1.0);
        item_bg(gfx, row);
        // 고대비에서는 선택 바탕(Highlight) 위 글자를 모두 HighlightText로.
        // 날짜·유형·크기는 옅은 meta, 바탕이 칠해지는 줄(고른 것, 마우스를 올린 것)에서는 dim (palette::Theme::meta)
        let dim = if e.selected && active && t.high_contrast {
            t.sel_text
        } else if e.selected || p_hover == PaneHover::Row(vi) {
            t.dim
        } else {
            t.meta
        };
        // 트리 보기: 가지 선과 ▸, 그만큼 민 아이콘·이름
        if let Some(&tr) = tab.tree_rows.get(vi) {
            let kids = tab.tree_rows.get(vi + 1).is_some_and(|n| n.depth > tr.depth);
            let mark = if e.selected && active { fg } else { t.dim };
            paint_tree_marks(gfx, &t, cols.name, it, tr, (e.kind == Kind::Dir && e.zone == 0).then_some(kids), mark);
        }
        let ncol = tree_name_col(cols.name, tab, vi);
        art.icon(gfx, tab, e, R::new(ncol.0 + ROW_ICON_L, y + (ROW_H - ICON) / 2.0, ncol.0 + ROW_ICON_L + ICON, y + (ROW_H + ICON) / 2.0));
        let fg = if e.is_hidden() && !(e.selected && active) { t.faint } else { fg };
        let nr = row_name_rect(ncol, it);
        name_and_tag(gfx, &t, e, R::new(nr.l, nr.t, nr.r - pin_w, nr.b), tag, fg, pin_c);
        if e.top {
            draw_pin(gfx, R::new(nr.r - ICON, y + (ROW_H - ICON) / 2.0, nr.r, y + (ROW_H + ICON) / 2.0), true, pin_c);
        }
        // 고정 묶음의 끝: 마지막 고정 줄 아래에 가는 선 (자리를 차지하지 않는다). 따라오는 묶음 아래로 줄이 지나가는 동안에는 pin_line이 긋는다.
        // 묶음은 맨 위 단계의 고정과 그 펼친 하위 항목까지다: 펼친 하위 폴더 안의 고정(#180) 아래에는 긋지 않는다
        if vi + 1 == pins && vi + 1 < tab.view.len() && !grid.grouped() && grid.pin_line(tab.scroll).is_none() {
            gfx.fill(R::new(row.l, y + ROW_H - 0.5, row.r, y + ROW_H + 0.5), t.border);
        }
        if let Some((l, rr)) = cols.modified {
            let avail = rr - l - SP_S * 2.0;
            let when = tab.arranged.date_of(e);
            let fit = |gfx: &G| crate::listing::format_time_fit(when, now, avail, |s| gfx.measure(s, Font::Meta));
            // 드라이브의 날짜 칸은 비워 둔다 (남은 용량은 크기 칸에: drive_cell)
            let s = match e.kind {
                // 만든 때를 모르는 항목(압축 파일 안)은 비워 둔다
                _ if by_created && when == 0 => String::new(),
                // 짧은 꼴도 열보다 넓으면 (앞날짜는 짧은 꼴에서도 긴 꼴로 나온다, 사용자가 열을 좁혔을 때도) 열에 맞춘 짧은 꼴로
                Kind::File | Kind::Dir if short_dates => {
                    let s = format_time_short(when, now);
                    if gfx.measure(&s, Font::Meta) > avail { fit(gfx) } else { s }
                }
                // 긴 꼴은 열이 좁으면 말줄임 대신 더 짧은 꼴로
                Kind::File | Kind::Dir => fit(gfx),
                _ => String::new(),
            };
            if !s.is_empty() {
                gfx.text(&s, R::new(l + SP_S, y, rr - SP_S, y + ROW_H), Font::Meta, dim);
            }
        }
        if let Some((l, rr)) = cols.kind {
            let s = if e.kind == Kind::Drive { drive_type_label(e.drive_type).to_string() } else { art.type_name(tab, e) };
            gfx.text(&s, R::new(l + SP_S, y, rr - SP_S, y + ROW_H), Font::Normal, dim);
        }
        if let Some((l, rr)) = cols.size {
            let cell = size_text_rect((l, rr), y);
            if e.kind == Kind::Drive {
                // 목록을 읽을 때 받아 둔 값으로만 그린다 (그릴 때 디스크에 다시 묻지 않는다)
                let d = drive_cell(gfx, e.free, e.size, cell);
                if let Some((bar, used)) = d.bar {
                    paint_gauge(gfx, &t, bar, used);
                }
                if let Some(s) = &d.text {
                    gfx.text(s, cell, Font::MetaRight, dim);
                }
            } else if e.kind == Kind::File {
                gfx.text(&format_size(e.size), cell, Font::MetaRight, dim);
            }
        }
    }
    // 고정 묶음 아래 경계선: 묶음이 따라오며 그 아래로 다른 항목이 지나갈 때와, 타일·아이콘 보기에서 고정한 항목이 제 줄을 쓸 때.
    // 픽셀에 맞춘 1px (반 픽셀에 걸치면 흐려져 지나가는 줄과 경계가 잘 보이지 않는다). 붙은 폴더 줄 아래에도 같은 선
    gfx.unclip();
    gfx.clip(span);
    for y in grid.pin_line(tab.scroll).into_iter().chain((!stuck.is_empty()).then_some(below.t)) {
        gfx.fill(R::new(dl.l + SP_S, y, dl.r - LIST_R_INSET, y + 1.0), t.border);
    }
    // 공유 구역(#145)에 끌어 놓는 중: 그 구역 머리글에 강조 테두리. 머리글이 스크롤로 가려졌으면 그 구역의 보이는 자리에
    // (구역이 길면 머리글 없이 파일 줄만 보인다). 항목 바탕에 덮이지 않게 항목 뒤에 그린다
    if let Some(k) = s.drop_zone.and_then(|z| sections.iter().position(|sec| sec.zone == z)) {
        let view = below;
        let h = grid.header(k, tab.scroll);
        let ring = if h.t >= view.t - 0.5 && h.b <= view.b + 0.5 {
            h
        } else {
            let items = grid.items(k);
            let bottom = if items.is_empty() { h.b } else { grid.item(items.end - 1, tab.scroll).b };
            R::new(h.l, h.t.max(view.t), h.r, bottom.min(view.b))
        };
        if ring.h() > 2.0 {
            gfx.unclip();
            gfx.clip(within(view));
            accent_ring(gfx, &t, ring);
        }
    }
    gfx.unclip();
    gfx.clip(g.list);
    // 이름 상자 테두리 (글자는 입력 상자가 그린다): 넓어진 상자가 이웃 칸·열을 덮도록 맨 나중에
    if let Some(er) = s.rename_box {
        edit_frame(gfx, &t, er);
    }
    gfx.unclip();

    if let Some(h) = &s.hint {
        // 항목이 없어도 Link 구역의 머리글은 있다: 그 아래에
        let top = match sections.len() {
            n if n > 0 && !tab.zones.is_empty() => grid.header(n - 1, tab.scroll).b,
            _ => g.list.t,
        };
        gfx.text(h, R::new(g.list.l + SP_XL, top + SP_XL, g.list.r - SP_XL, top + 110.0), Font::Hint, t.faint);
    }
    // 로그인·다시 연결: 이 칸의 할 일 하나뿐이라 강조 색 단추
    if let Some((b, label)) = s.net_button {
        let k = if p_hover == PaneHover::NetFix { 0.88 } else { 1.0 };
        gfx.fill_round(b, R_CTRL, Color { r: t.accent.r * k, g: t.accent.g * k, b: t.accent.b * k, a: 1.0 });
        let lw = gfx.measure(label, Font::Normal);
        gfx.text(label, R::new(b.l + (b.w() - lw) / 2.0, b.t, b.r, b.b), Font::Normal, if t.dark { t.window } else { Color::WHITE });
    }
    // 연결이 끊겨 기억한 목록을 보이는 중이면 흐리게
    if tab.offline {
        gfx.fill(g.list, alpha(t.pane, A_DISABLED));
    }

    if let Some((_, thumb)) = grid.bar(g.list, tab.view.len(), tab.scroll) {
        let hot = s.scroll_drag || p_hover == PaneHover::Scroll;
        // 목록 보기는 가로 막대다: 가늘게 하는 쪽과 둥근 반지름은 짧은 변 기준 (긴 변을 쓰면 알약이 아니라 타원이 된다)
        let across = thumb.w() > thumb.h();
        let thumb = if hot { thumb } else if across { thumb.inset(0.0, 1.0) } else { thumb.inset(1.0, 0.0) };
        gfx.fill_round(thumb, thumb.w().min(thumb.h()) / 2.0, if hot { t.dim } else { t.thumb });
    }
    // 자세히 보기를 옆으로 넘길 수 있으면 목록 아래 여백에 가로 막대
    if s.view.has_columns()
        && let Some((_, thumb)) = hbar(g.list, s.cols, s.wide, tab.hscroll)
    {
        let hot = p_hover == PaneHover::HScroll;
        let thumb = if hot { thumb } else { thumb.inset(0.0, 1.0) };
        gfx.fill_round(thumb, thumb.h() / 2.0, if hot { t.dim } else { t.thumb });
    }

    if let Some(m) = s.marquee {
        gfx.clip(g.list);
        gfx.fill(m, alpha(t.accent, A_PRESS));
        gfx.stroke_round(m.inset(0.5, 0.5), 1.0, t.accent, 1.0);
        gfx.unclip();
    }

    // 늦게 읽히는 폴더: 머리글 아래를 오가는 가는 막대 (0.3초 안에 끝나면 보이지 않는다, 애니메이션을 끄면 글자만)
    if let Some(phase) = s.loading {
        let track = R::new(g.list.l + SP_S, g.header.b - SP_HAIR, g.list.r - LIST_R_INSET, g.header.b);
        let seg = track.w() * 0.3;
        let x = track.l - seg + (track.w() + seg) * phase;
        gfx.clip(track);
        gfx.fill_round(R::new(x, track.t, x + seg, track.b), 1.0, t.accent);
        gfx.unclip();
    }
}

/// 이름표(#168)의 높이와 양옆 여백
const TAG_H: f32 = 20.0;
const TAG_PAD: f32 = SP_S;
/// 이름표가 차지할 수 있는 이름 자리의 몫: 좁은 칸에서도 파일 이름이 먼저 보인다
const TAG_SHARE: f32 = 0.5;
/// 이름표 바탕의 진하기
const TAG_FILL: f32 = 0.08;

fn tag_width(gfx: &impl Canvas, tag: &str) -> f32 {
    gfx.measure(tag, Font::Small).ceil() + TAG_PAD * 2.0
}

/// 이름표 하나: 옅은 알약에 작은 글자. 바탕은 글자 색을 비쳐 깔아 고른 줄·마우스를 올린 줄 위에서도 보인다
fn draw_tag(gfx: &impl Canvas, t: &Theme, r: R, tag: &str, fg: Color) {
    if t.high_contrast {
        gfx.stroke_round(r.inset(0.5, 0.5), TAG_H / 2.0, fg, 1.0);
    } else {
        gfx.fill_round(r, TAG_H / 2.0, alpha(t.text, TAG_FILL));
    }
    gfx.text(tag, R::new(r.l + TAG_PAD, r.t, r.r - TAG_PAD + 1.0, r.b), Font::Small, fg);
}

/// 이름 자리 nr에 이름이 들어갈 폭 (이름표가 있으면 그만큼 줄어든다)
pub fn name_room(gfx: &impl Canvas, nr: R, tag: Option<&str>) -> f32 {
    let tag = tag.map_or(0.0, |tag| tag_width(gfx, tag).min(nr.w() * TAG_SHARE) + SP_S);
    nr.w() - NAME_FIT_SLACK - tag
}

/// 파일 이름과 그 바로 뒤의 이름표 (자세히 보기·아이콘 보기의 줄)
fn name_and_tag(gfx: &impl Canvas, t: &Theme, e: &Entry, nr: R, tag: Option<&str>, fg: Color, tag_c: Color) {
    let name = gfx.fit_name(e.name(), name_room(gfx, nr, tag)).0;
    gfx.text(&name, nr, Font::Name, fg);
    if let Some(tag) = tag {
        let l = nr.l + gfx.measure(&name, Font::Name).ceil() + SP_S;
        let w = tag_width(gfx, tag).min(nr.w() * TAG_SHARE);
        let y = nr.cy() - TAG_H / 2.0;
        draw_tag(gfx, t, R::new(l, y, (l + w).min(nr.r), y + TAG_H), tag, tag_c);
    }
}

/// 칸 테두리 (맨 마지막에 그린다)
/// 트리 보기 한 줄의 가지 선과 ▸ (#150). name은 밀기 전의 이름 열, it는 줄의 칸. folder: 폴더 줄이면 Some(바로 아래에 하위 줄이 있는지).
/// 위 단계 세로 선(│), 이 줄로 오는 가지(├·└), 펼친 폴더의 ▸ 아래에서 하위 줄로 이어지는 선
fn paint_tree_marks(gfx: &impl Canvas, t: &Theme, name: (f32, f32), it: R, tr: crate::pane::TreeRow, folder: Option<bool>, mark: Color) {
    let (dir, kids) = (folder.is_some(), folder == Some(true));
    let line = alpha(t.dim, 0.45);
    let mid = (it.t + it.b) / 2.0;
    let vline = |x: f32, t0: f32, t1: f32| gfx.fill(R::new(x - 0.5, t0, x + 0.5, t1), line);
    let d = tr.depth as u32;
    for j in 0..d.saturating_sub(1).min(32) {
        if tr.rails & (1 << j) != 0 {
            vline(tree_rail_x(name, j), it.t, it.b);
        }
    }
    let chev = tree_chevron_rect(name, tr.depth, it);
    if d > 0 {
        let x = tree_rail_x(name, d - 1);
        vline(x, it.t, if tr.last { mid + 0.5 } else { it.b });
        // 가지는 폴더면 ▸ 앞까지, 파일이면 아이콘 앞까지
        let to = if dir { chev.l + 2.0 } else { chev.r - 3.0 };
        gfx.fill(R::new(x - 0.5, mid - 0.5, to, mid + 0.5), line);
    }
    if tr.open && kids {
        vline(tree_rail_x(name, d), mid + 6.0, it.b);
    }
    if dir {
        let glyph = if tr.open { G_CHEVRON_DOWN } else { G_CHEVRON };
        gfx.glyph(glyph, R::new(chev.l, mid - ICON / 2.0, chev.r, mid + ICON / 2.0), true, mark);
    }
}

pub fn paint_pane_border(gfx: &impl Canvas, t: &Theme, s: &PaneScene) {
    let (border_w, border_c) = border(t, s);
    if border_w > 0.0 {
        gfx.stroke_round(s.r.inset(border_w / 2.0, border_w / 2.0), RADIUS, border_c, border_w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::Kind;
    use crate::pane::{DEFAULT_COLS, LoadState, Sort};
    use crate::ui::test_canvas::Rec;

    /// 유형 이름을 몇 번 물었는지 센다
    #[derive(Default)]
    struct Art {
        type_names: usize,
    }

    impl EntryArt<Rec> for Art {
        fn icon(&mut self, _: &mut Rec, _: &Tab, _: &Entry, _: R) {}
        fn thumbnail(&mut self, _: &mut Rec, _: &Tab, _: &Entry, _: R, _: f32, _: f32) -> bool {
            false
        }
        fn type_name(&mut self, _: &Tab, _: &Entry) -> String {
            self.type_names += 1;
            "유형".to_string()
        }
    }

    /// 파일 n개가 든 폴더 탭 하나와, 이름이 다른 빈 탭 하나
    fn tabs(n: usize) -> Vec<Tab> {
        let mut tab = Tab::new(1, Location::Dir("C:\\자료".to_string()));
        tab.entries = (0..n).map(|i| Entry::from_str(&format!("파일{i:03}.txt"), Kind::File)).collect();
        tab.view = (0..n as u32).collect();
        tab.state = LoadState::Ready;
        let other = Tab::new(2, Location::Dir("C:\\숨은탭".to_string()));
        vec![tab, other]
    }

    fn scene(tabs: &[Tab], r: R, chips: Vec<R>) -> PaneScene<'_> {
        PaneScene {
            r,
            tabs,
            current: 0,
            sort: Sort::default(),
            cols: DEFAULT_COLS,
            view: ViewMode::Details,
            wide: false,
            active: true,
            multi: false,
            keyboard_here: true,
            hover: PaneHover::None,
            chips,
            add: R::new(r.l + 200.0, r.t + 8.0, r.l + 228.0, r.t + 36.0),
            more: [None, None],
            count_text: "10개".to_string(),
            count_rect: R::new(r.r - 60.0, r.t + 8.0, r.r - 8.0, r.t + 36.0),
            count_hot: false,
            filter: None,
            starred: Some(false),
            view_button: Some(false),
            nav: Some((true, false, true)),
            root: None,
            address: false,
            address_text: None,
            rename_box: None,
            dragged_tab: None,
            tab_drop: None,
            picked_tabs: Vec::new(),
            drop_on_pane: false,
            drop_row: None,
            drop_zone: None,
            marquee: None,
            scroll_drag: false,
            hint: None,
            net_button: None,
            loading: None,
            short_dates: true,
            now: 0,
        }
    }

    /// 이름이 긴 구역 머리글: 좁은 칸에서도 이름은 보이는 자리 안에서 줄고, 그 뒤의 개수가 남는다. 짧으면 이름 길이대로
    #[test]
    fn a_long_zone_name_leaves_room_for_its_count() {
        use crate::pane::{Zone, ZoneState};
        for (w, wide) in [(230.0, true), (230.0, false), (800.0, false)] {
            let mut p = tabs(2);
            let long = "해외 협력사 공동 프로젝트 최종 보고서 및 별첨 자료 모음".repeat(4);
            p[0].zones.push(Zone::new(&long, "C:\\봄", ZoneState::Loading));
            let entries = p[0].entries.clone();
            p[0].set_entries(entries, Sort::default(), false);
            let mut e = Entry::from_str("공유.txt", Kind::File);
            e.target = Some("C:\\봄\\공유.txt".into());
            p[0].set_zone(1, ZoneState::Ready, vec![e], Sort::default(), false);
            let r = R::new(0.0, 0.0, w, 600.0);
            let mut g = Rec::default();
            let mut s = scene(&p, r, Vec::new());
            s.wide = wide;
            paint_pane_list(&mut g, &mut Art::default(), &Theme::LIGHT, &s);
            let i = g.texts.borrow().iter().position(|x| *x == long).unwrap();
            let (name, count) = (g.text_rects.borrow()[i], g.text_rects.borrow()[i + 1]);
            let edge = geom(r).list.r - LIST_R_INSET;
            assert!(name.w() < g.measure(&long, Font::Strong) && name.r + SP_S == count.l, "w={w}");
            assert!(count.l + g.measure(&g.texts.borrow()[i + 1], Font::Normal) <= edge + 0.01, "the count stays in view: w={w} {count:?}");
        }
    }

    /// 옆으로 넘기는 넓은 목록의 줄은 열 머리글과 같은 자리에서 잘린다
    #[test]
    fn wide_rows_are_cut_where_the_header_is() {
        let p = tabs(3);
        let r = R::new(0.0, 0.0, 300.0, 600.0);
        let mut g = Rec::default();
        let mut s = scene(&p, r, Vec::new());
        s.wide = true;
        paint_pane_list(&mut g, &mut Art::default(), &Theme::LIGHT, &s);
        let clip = |name: &str| g.text_clips.borrow()[g.texts.borrow().iter().position(|x| x == name).unwrap()].unwrap();
        let (head, row) = (clip("이름"), clip("파일000.txt"));
        assert_eq!((row.l, row.r), (head.l, head.r));
        let list = geom(r).list;
        assert_eq!(list_span(list, ViewMode::Details, DEFAULT_COLS, false), list, "a list that fits is not cut");
    }

    #[test]
    fn hidden_tab_chips_are_not_drawn() {
        let p = tabs(0);
        let r = R::new(0.0, 0.0, 800.0, 600.0);
        // 둘째 탭은 칸이 좁아 가려졌다 (폭 0)
        let chips = vec![R::new(8.0, 8.0, 120.0, 36.0), R::new(120.0, 8.0, 120.0, 36.0)];
        let g = Rec::default();
        paint_pane_head(&g, &Theme::LIGHT, &scene(&p, r, chips));
        let texts = g.texts.borrow();
        assert!(texts.contains(&p[0].loc.title()));
        assert!(!texts.contains(&p[1].loc.title()));
    }

    /// 아래쪽 줄이 있는 짜임(Windows): 개수 글은 아래쪽 줄 왼쪽에 (다른 칸이면 한 단계 옅게), 보기 방식 단추는 그 오른쪽.
    /// 경로 줄 왼쪽에 이동 단추 넷이 그려지고, 쓸 수 없는 것(앞으로)은 흐리다. 아래쪽 줄이 없는 짜임에서는 개수가 칩 줄 오른쪽에 있다
    #[test]
    fn foot_row_holds_the_count_and_the_path_row_the_nav_buttons() {
        let p = tabs(10);
        let r = R::new(0.0, 0.0, 800.0, 600.0);
        let g = geom(r);
        let draw = |active: bool, multi: bool| {
            let rec = Rec::default();
            let mut s = scene(&p, r, Vec::new());
            (s.active, s.multi) = (active, multi);
            let count_rect = s.count_rect;
            paint_pane_head(&rec, &Theme::LIGHT, &s);
            (rec, count_rect)
        };
        let (rec, count_rect) = draw(true, true);
        let at = rec.texts.borrow().iter().position(|t| t == "10개").expect("the count is drawn");
        let place = rec.text_rects.borrow()[at];
        if !Chrome::PLATFORM.foot {
            assert_eq!(place, count_rect);
            return;
        }
        assert_eq!(place, g.status);
        assert_eq!(rec.text_colors.borrow()[at], Theme::LIGHT.dim);
        let (rec, _) = draw(false, true);
        let at = rec.texts.borrow().iter().position(|t| t == "10개").unwrap();
        assert_eq!(rec.text_colors.borrow()[at], Theme::LIGHT.faint, "a pane that is not the current one is one step fainter");
        // 보기 방식 단추의 아래 화살표는 아래쪽 줄 안에
        let (rec, _) = draw(true, true);
        let glyphs = rec.glyphs.borrow();
        assert!(glyphs.iter().any(|(c, q, _)| *c == G_CHEVRON_DOWN && inside(*q, R::new(g.foot.l, g.foot.t, g.foot.r, g.foot.b + 1.0))));
        // 이동 단추: 자리마다 하나, 앞으로(쓸 수 없음)만 흐리다
        for (b, glyph) in [(g.back, G_CHEVRON_LEFT), (g.fwd, G_CHEVRON), (g.up, G_SORT_UP), (g.refresh, G_REFRESH)] {
            let (_, _, c) = glyphs.iter().find(|(k, q, _)| *k == glyph && *q == b).copied().unwrap_or_else(|| panic!("{glyph:x} at {b:?}"));
            assert_eq!(c == Theme::LIGHT.dim, glyph != G_CHEVRON, "{glyph:x}");
        }
    }

    /// 짧은 날짜 꼴에서도 앞날짜는 긴 꼴로 나온다: 열이 좁으면 말줄임 대신 열에 맞춘 짧은 꼴로
    #[test]
    fn future_dates_shrink_to_the_column_in_short_mode() {
        let mut p = tabs(1);
        let now = crate::listing::now_filetime();
        p[0].entries[0].modified = now + 400 * 864_000_000_000;
        let r = R::new(0.0, 0.0, 800.0, 400.0);
        let mut g = Rec::default();
        let mut s = scene(&p, r, Vec::new());
        s.now = now;
        // 날짜 글자 자리 100 - 16 = 84: 긴 꼴(16자 × 7 = 112)도 '26-11-03 15:18'(98)도 넘치고 '26-11-03'(56)은 들어간다
        s.cols = [100.0, 180.0, 84.0];
        paint_pane_list(&mut g, &mut Art::default(), &Theme::LIGHT, &s);
        let texts = g.texts.borrow();
        let short = |t: &&String| t.len() == 8 && t.as_bytes()[2] == b'-' && t.as_bytes()[5] == b'-';
        assert!(texts.iter().any(|t| short(&t)), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains('…')), "{texts:?}");
    }

    #[test]
    fn only_visible_rows_are_drawn_once_with_their_type() {
        let p = tabs(200);
        // 유형 열이 생기는 폭 (590 이상), 목록 높이에 줄 몇 개만 보인다
        let r = R::new(0.0, 0.0, 800.0, 400.0);
        let mut g = Rec::default();
        let mut art = Art::default();
        paint_pane_list(&mut g, &mut art, &Theme::LIGHT, &scene(&p, r, Vec::new()));
        let texts = g.texts.borrow();
        let names: Vec<&String> = texts.iter().filter(|s| s.starts_with("파일")).collect();
        let visible = Grid::of(geom(r).list, ViewMode::Details).visible(geom(r).list, 0.0, 200).count();
        assert!(visible > 0 && visible < 200);
        assert_eq!(names.len(), visible);
        assert!(names.windows(2).all(|w| w[0] != w[1]));
        assert_eq!(art.type_names, visible);
    }

    /// 맨 위에 고정한 줄(#122)은 스크롤해도 같은 자리에 한 번만 그려지고, 다른 줄은 그 아래로 지나간다 (묶음 아래에 다 가려진 줄은 그리지 않는다)
    #[test]
    fn pinned_rows_are_drawn_in_place_while_scrolled() {
        let mut p = tabs(200);
        for e in &mut p[0].entries[..2] {
            e.top = true;
        }
        let r = R::new(0.0, 0.0, 800.0, 400.0);
        let draw = |p: &[Tab]| {
            let mut g = Rec::default();
            paint_pane_list(&mut g, &mut Art::default(), &Theme::LIGHT, &scene(p, r, Vec::new()));
            g.texts.borrow().iter().cloned().zip(g.text_rects.borrow().iter().copied()).filter(|(s, _)| s.starts_with("파일")).collect::<Vec<(String, R)>>()
        };
        let at_rest = draw(&p);
        let place = |rows: &[(String, R)], name: &str| rows.iter().filter(|(s, _)| s == name).map(|(_, r)| *r).collect::<Vec<R>>();
        p[0].scroll = 300.0;
        let scrolled = draw(&p);
        for name in ["파일000.txt", "파일001.txt"] {
            assert_eq!(place(&scrolled, name), place(&at_rest, name), "{name} stays where it was");
        }
        let band = place(&at_rest, "파일001.txt")[0].b;
        let rest: Vec<&(String, R)> = scrolled.iter().filter(|(s, _)| s != "파일000.txt" && s != "파일001.txt").collect();
        assert!(!rest.is_empty() && rest.iter().all(|(_, q)| q.b > band), "only rows that show below the band: {rest:?}");
        assert!(scrolled.iter().filter(|(s, _)| s == "파일000.txt").count() == 1);
    }

    /// 트리 보기에서 펼친 폴더 안을 스크롤하면 폴더 줄이 위에 붙어 그려지고(#225), 파일 줄은 그 아래에만 그려진다
    #[test]
    fn open_folder_rows_are_drawn_over_the_scrolled_tree() {
        let mut t = Tab::new(1, Location::Dir("C:\\자료".into()));
        t.tree = true;
        t.set_entries(vec![Entry::from_str("거래처", Kind::Dir), Entry::from_str("메모.txt", Kind::File)], Sort::default(), false);
        t.state = LoadState::Ready;
        assert!(t.expand("C:\\자료\\거래처"));
        assert!(t.set_children("C:\\자료\\거래처", vec![Entry::from_str("2026", Kind::Dir)]));
        assert!(t.expand("C:\\자료\\거래처\\2026"));
        assert!(t.set_children("C:\\자료\\거래처\\2026", (0..40).map(|i| Entry::from_str(&format!("파일{i:03}.txt"), Kind::File)).collect()));
        let mut p = vec![t];
        let r = R::new(0.0, 0.0, 800.0, 500.0);
        let list = geom(r).list;
        let draw = |p: &[Tab]| {
            let mut g = Rec::default();
            let mut s = scene(p, r, Vec::new());
            s.view = ViewMode::Tree;
            paint_pane_list(&mut g, &mut Art::default(), &Theme::LIGHT, &s);
            g
        };
        // (이름, 자리, 그릴 수 있던 자리)
        let rows = |g: &Rec| -> Vec<(String, R, R)> {
            let (texts, rects, clips) = (g.texts.borrow(), g.text_rects.borrow(), g.text_clips.borrow());
            (0..texts.len()).filter(|&i| texts[i] == "거래처" || texts[i] == "2026" || texts[i].starts_with("파일")).map(|i| (texts[i].clone(), rects[i], clips[i].expect("rows are clipped"))).collect()
        };
        let top = |rows: &[(String, R, R)], name: &str| rows.iter().filter(|q| q.0 == name).map(|q| q.1.t - list.t).collect::<Vec<f32>>();
        let line = |g: &Rec, y: f32| g.flats.borrow().iter().any(|f| f.t == y && f.b == y + 1.0 && f.w() > 300.0);
        // 스크롤하지 않았으면 제자리에 한 번씩만, 선도 없다
        let g = draw(&p);
        let at_rest = rows(&g);
        assert_eq!((top(&at_rest, "거래처"), top(&at_rest, "2026")), (vec![0.0], vec![ROW_H]));
        assert!(!line(&g, list.t + 2.0 * ROW_H));
        // 스크롤하면 두 폴더 줄이 위에, 파일은 그 아래에만
        p[0].scroll = 10.5 * ROW_H;
        let g = draw(&p);
        let scrolled = rows(&g);
        assert_eq!((top(&scrolled, "거래처"), top(&scrolled, "2026")), (vec![0.0], vec![ROW_H]));
        let edge = list.t + 2.0 * ROW_H;
        let files: Vec<_> = scrolled.iter().filter(|q| q.0.starts_with("파일")).collect();
        assert!(!files.is_empty() && files.iter().all(|q| q.1.b > edge && q.2.t == edge), "{files:?}");
        assert!(line(&g, edge), "a crisp line where the rows pass under");
        // 폴더가 끝나 2026이 반 줄 밀리면 거래처 아래로 들어간 부분은 그리지 않는다
        p[0].scroll = 40.5 * ROW_H;
        let pushed = rows(&draw(&p));
        assert_eq!((top(&pushed, "거래처"), top(&pushed, "2026")), (vec![0.0], vec![0.5 * ROW_H]));
        let year = pushed.iter().find(|q| q.0 == "2026").unwrap();
        assert_eq!((year.2.t, year.2.b), (list.t + ROW_H, list.t + 1.5 * ROW_H));
    }

    const GB: u64 = 1 << 30;
    /// 화면에 '193 GB', '1.8 TB'로 적히는 용량
    const FREE: u64 = 193 * GB;
    const TOTAL: u64 = 1843 * GB;

    /// 내 PC 탭: 드라이브 한 줄(남은 용량 free, 전체 total)과 그 아래 파일 한 줄
    fn computer(free: u64, total: u64) -> Vec<Tab> {
        let mut drive = Entry::from_str("로컬 디스크 (C:)", Kind::Drive);
        (drive.free, drive.size, drive.drive_type) = (free, total, 3);
        let mut file = Entry::from_str("메모.txt", Kind::File);
        (file.size, file.modified) = (2048, crate::listing::now_filetime());
        let mut tab = Tab::new(1, Location::Computer);
        tab.entries = vec![drive, file];
        tab.view = vec![0, 1];
        tab.state = LoadState::Ready;
        vec![tab]
    }

    /// 칸 r에 열 폭 cols로 그린 뒤 (그림판, 날짜 칸, 크기 칸): 칸은 드라이브 줄(첫 줄)의 것이고, 열이 숨었으면 None
    fn draw_computer(p: &[Tab], r: R, cols: [f32; 3]) -> (Rec, Option<R>, Option<R>) {
        let mut g = Rec::default();
        let mut s = scene(p, r, Vec::new());
        s.cols = cols;
        s.now = crate::listing::now_filetime();
        paint_pane_list(&mut g, &mut Art::default(), &Theme::LIGHT, &s);
        let list = geom(r).list;
        let y = Grid::of(list, ViewMode::Details).item(0, 0.0).t;
        let c = columns(list, cols);
        (g, c.modified.map(|(l, rr)| R::new(l, y, rr, y + ROW_H)), c.size.map(|(l, rr)| R::new(l, y, rr, y + ROW_H)))
    }

    fn inside(inner: R, outer: R) -> bool {
        inner.l >= outer.l && inner.r <= outer.r && inner.t >= outer.t && inner.b <= outer.b
    }

    /// 사용률 막대로 그린 사각형 (굵기로 가린다: 줄 바탕·스크롤 손잡이는 훨씬 굵다)
    fn gauges(g: &Rec) -> Vec<(R, Color)> {
        g.rounds.borrow().iter().filter(|(q, _)| q.h() == GAUGE_H).copied().collect()
    }

    /// 드라이브 줄: 날짜 칸에는 아무 글자도 그리지 않고 (전에는 남은 용량이 여기 나왔다), 용량 글자와 막대는 크기 칸 안에 놓인다.
    /// 열이 좁든 넓든 같다. 파일 줄에는 날짜와 크기가 그대로 나온다
    #[test]
    fn drive_row_leaves_the_date_cell_empty_and_draws_capacity_inside_the_size_cell() {
        let p = computer(FREE, TOTAL);
        let r = R::new(0.0, 0.0, 900.0, 400.0);
        for cols in [[140.0, 180.0, 84.0], [60.0, 180.0, 60.0], [400.0, 60.0, 300.0], [140.0, 180.0, 400.0]] {
            let (g, date, size) = draw_computer(&p, r, cols);
            let (date, size) = (date.expect("date column"), size.expect("size column"));
            let (texts, rects) = (g.texts.borrow(), g.text_rects.borrow());
            let on_row = |q: &R| q.t < date.b && q.b > date.t;
            for (s, q) in texts.iter().zip(rects.iter()).filter(|(_, q)| on_row(q)) {
                assert!(q.r <= date.l || q.l >= date.r, "{cols:?}: {s:?} is drawn in the drive's date cell");
                if s.contains("GB") || s.contains("TB") || s.contains("용량") {
                    assert!(inside(*q, size), "{cols:?}: {s:?} is outside the size cell");
                    assert!(g.measure(s, Font::Meta) <= q.w(), "{cols:?}: {s:?} does not fit its cell");
                }
            }
            let row: Vec<&String> = texts.iter().zip(rects.iter()).filter(|(_, q)| on_row(q)).map(|(s, _)| s).collect();
            assert!(row.iter().any(|s| s.as_str() == "로컬 디스크"), "{cols:?}: {row:?}");
            assert!(row.iter().any(|s| s.contains("1.8 TB")), "{cols:?}: {row:?}");
            for (q, _) in gauges(&g) {
                assert!(inside(q, size), "{cols:?}: gauge {q:?} is outside the size cell {size:?}");
            }
            // 파일 줄: 크기와 날짜(오늘이라 시각)가 전처럼
            let file = |pick: &dyn Fn(&String, &R) -> bool| texts.iter().zip(rects.iter()).any(|(s, q)| q.t >= date.b && q.b <= date.b + ROW_H && pick(s, q));
            assert!(file(&|s, q| s == "2.0 KB" && q.l >= size.l && q.r <= size.r), "{cols:?}: file size");
            assert!(file(&|s, q| !s.is_empty() && q.l >= date.l && q.r <= date.r), "{cols:?}: file date");
        }
    }

    /// 넓은 크기 칸에는 두 수치와 뜻, 기본 폭에는 전체 용량과 작은 막대. 창이 좁아 크기 열이 숨으면 목록에는 없고 말풍선이 알려 준다.
    /// 다시 넓히면 크기 칸에 돌아온다
    #[test]
    fn drive_capacity_follows_the_size_column_and_falls_back_to_the_tip() {
        let p = computer(FREE, TOTAL);
        let long = "193 GB 사용 가능 / 전체 1.8 TB";
        assert_eq!(drive_capacity(FREE, TOTAL), long);
        let has = |g: &Rec, s: &str| g.texts.borrow().iter().any(|t| t == s);
        let tip = |g: &Rec, size: Option<R>| drive_tip(g, &p[0].entries[0], size.map(|c| size_text_rect((c.l, c.r), c.t)));
        let wide = R::new(0.0, 0.0, 900.0, 400.0);

        let (g, _, size) = draw_computer(&p, wide, [140.0, 180.0, 300.0]);
        assert!(has(&g, long) && gauges(&g).len() == 2, "{:?}", g.texts.borrow());
        assert_eq!(tip(&g, size), None, "both numbers are already in the cell");

        let (g, _, size) = draw_computer(&p, wide, [140.0, 180.0, 84.0]);
        assert!(has(&g, "1.8 TB") && !has(&g, long) && gauges(&g).len() == 2, "{:?}", g.texts.borrow());
        assert_eq!(tip(&g, size).as_deref(), Some(long));

        // 가장 좁은 열(60): 전체 용량만
        let (g, _, size) = draw_computer(&p, wide, [140.0, 180.0, 60.0]);
        assert!(has(&g, "1.8 TB") && gauges(&g).is_empty(), "{:?}", g.texts.borrow());
        assert_eq!(tip(&g, size).as_deref(), Some(long));

        // 크기 열이 숨는 폭 (목록 460 미만)
        let (g, _, size) = draw_computer(&p, R::new(0.0, 0.0, 440.0, 400.0), [140.0, 180.0, 300.0]);
        assert_eq!(size, None);
        assert!(!g.texts.borrow().iter().any(|t| t.contains("TB")) && gauges(&g).is_empty(), "{:?}", g.texts.borrow());
        assert_eq!(tip(&g, size).as_deref(), Some(long));

        let (g, _, _) = draw_computer(&p, wide, [140.0, 180.0, 300.0]);
        assert!(has(&g, long));

        // 파일 줄에는 용량 말풍선이 없다. 줄여 보인 이름이 있으면 이름과 용량을 함께
        assert_eq!(drive_tip(&g, &p[0].entries[1], None), None);
        assert_eq!(row_tip_text(Some("긴 이름 (C:)".to_string()), Some(long.to_string())).as_deref(), Some("긴 이름 (C:) · 193 GB 사용 가능 / 전체 1.8 TB"));
        assert_eq!(row_tip_text(Some("긴 이름".to_string()), None).as_deref(), Some("긴 이름"));
        assert_eq!(row_tip_text(None, Some(long.to_string())).as_deref(), Some(long));
        assert_eq!(row_tip_text(None, None), None);
    }

    /// 남은/전체가 100/100이면 빈 막대, 50/100이면 절반, 0/100이면 가득(빨간색). 용량을 모르면 막대 없이 글자라 셋과 다르다
    #[test]
    fn gauge_shows_empty_half_full_and_unknown_differently() {
        let r = R::new(0.0, 0.0, 900.0, 400.0);
        let cols = [140.0, 180.0, 84.0];
        let fill_of = |free: u64, total: u64| {
            let (g, _, _) = draw_computer(&computer(free, total), r, cols);
            let bars = gauges(&g);
            let track = bars.first().map(|(q, _)| *q);
            (track, bars.get(1).copied(), g.texts.borrow().clone())
        };
        let (track, fill, _) = fill_of(100, 100);
        assert!(track.is_some() && fill.is_none(), "empty: only the track");

        let (track, fill, _) = fill_of(50, 100);
        let (track, (half, half_c)) = (track.unwrap(), fill.expect("half fill"));
        assert_eq!((half.l, half.t, half.b), (track.l, track.t, track.b));
        assert!((half.w() - track.w() / 2.0).abs() < 0.01, "{half:?} in {track:?}");

        let (track, fill, _) = fill_of(0, 100);
        let (full, full_c) = fill.expect("full fill");
        assert_eq!(full, track.unwrap());
        assert_ne!(full_c, half_c, "nearly full drives change color");

        // 조회 실패(전체 0): 남은 용량이 무엇이든 막대가 없고 모른다고 적는다
        for free in [0, 100] {
            let (track, _, texts) = fill_of(free, 0);
            assert!(track.is_none());
            assert!(texts.iter().any(|t| t.contains("정보 없음")), "{texts:?}");
        }
        let unknown = computer(0, 0);
        let (g, _, size) = draw_computer(&unknown, r, [140.0, 180.0, 140.0]);
        assert!(g.texts.borrow().iter().any(|t| t == NO_CAPACITY));
        let e = &unknown[0].entries[0];
        assert_eq!(drive_tip(&g, e, size.map(|c| size_text_rect((c.l, c.r), c.t))), None, "the cell already says it");
        assert_eq!(drive_tip(&g, e, None).as_deref(), Some(NO_CAPACITY));
    }

    /// 비율은 줄이기 전 바이트로 셈하고 0~1을 벗어나지 않는다. 칸이 어떤 폭이어도 글자와 막대는 칸 안에 있다
    #[test]
    fn drive_cell_stays_inside_any_width_and_clamps_the_ratio() {
        assert_eq!(drive_used(100, 100), Some(0.0));
        assert_eq!(drive_used(50, 100), Some(0.5));
        assert_eq!(drive_used(0, 100), Some(1.0));
        assert_eq!(drive_used(200, 100), Some(0.0), "free above total is clamped");
        assert_eq!(drive_used(0, 0), None);
        assert_eq!(drive_used(7, 0), None);
        // 같은 '1.8 TB'로 적혀도 바이트가 다르면 비율이 다르다
        assert_eq!(format_size(TOTAL), format_size(TOTAL + 20 * GB));
        assert!(drive_used(FREE, TOTAL + 20 * GB) > drive_used(FREE, TOTAL));

        let g = Rec::default();
        for w in 0..=400 {
            let cell = R::new(500.0, 100.0, 500.0 + w as f32, 100.0 + ROW_H);
            for (free, total) in [(FREE, TOTAL), (0, TOTAL), (TOTAL, TOTAL), (0, 0)] {
                let d = drive_cell(&g, free, total, cell);
                let text_w = d.text.as_ref().map_or(0.0, |s| g.measure(s, Font::Meta));
                assert!(text_w <= cell.w(), "w {w}: {:?}", d.text);
                if let Some((bar, used)) = d.bar {
                    assert!(inside(bar, cell) && bar.w() >= GAUGE_MIN_W, "w {w}: {bar:?}");
                    assert!((0.0..=1.0).contains(&used));
                    // 막대와 글자가 겹치지 않는다
                    assert!(d.text.is_none() || bar.r <= cell.r - text_w, "w {w}");
                }
                assert!(!d.full || d.text.is_some());
            }
        }
    }

    /// 지금 칸은 원래 카드 색으로 떠 있고 다른 칸은 창 바탕 쪽으로 가라앉는다. 칸 위쪽의 가는 색 선은 그리지 않는다
    #[test]
    fn active_pane_is_raised_and_others_sink_without_a_color_line() {
        let p = tabs(0);
        let r = R::new(0.0, 0.0, 800.0, 600.0);
        let t = Theme::LIGHT;
        let card = |active: bool| {
            let g = Rec::default();
            let mut s = scene(&p, r, Vec::new());
            s.multi = true;
            s.active = active;
            paint_pane_head(&g, &t, &s);
            let rounds = g.rounds.borrow();
            assert!(!rounds.iter().any(|(q, _)| q.h() <= 3.0 && q.w() > 100.0 && q.t < r.t + 4.0), "no accent line on top");
            // 카드 면: 칸과 같은 크기로 칠한 사각형
            let (_, c) = rounds.iter().rev().find(|(q, _)| q.w() == r.w() && q.h() == r.h()).expect("card fill");
            (c.r, c.g, c.b)
        };
        assert_eq!(card(true), (t.pane.r, t.pane.g, t.pane.b));
        assert_ne!(card(false), card(true));
    }

    /// 공유 구역(#145)에 끌어 놓을 때는 그 구역 머리글에만 강조 테두리를 그린다 (다른 구역·칸 테두리는 그대로)
    #[test]
    fn a_drop_on_a_shared_zone_rings_its_header() {
        use crate::pane::{Zone, ZoneState};
        let mut p = tabs(2);
        for name in ["봄", "가을"] {
            p[0].zones.push(Zone::new(name, &format!("C:\\{name}"), ZoneState::Loading));
        }
        let entries = p[0].entries.clone();
        p[0].set_entries(entries, Sort::default(), false);
        let r = R::new(0.0, 0.0, 800.0, 600.0);
        let t = Theme::LIGHT;
        let draw = |zone: Option<u8>| {
            let mut g = Rec::default();
            let mut s = scene(&p, r, Vec::new());
            s.drop_zone = zone;
            paint_pane_list(&mut g, &mut Art::default(), &t, &s);
            let texts = g.texts.borrow();
            let rects = g.text_rects.borrow();
            let head = |label: &str| rects[texts.iter().position(|x| x == label).unwrap_or_else(|| panic!("{label} not in {texts:?}"))];
            let ringed = |label: &str| {
                let h = head(label);
                g.strokes.borrow().iter().any(|q| q.t <= h.t && q.b >= h.t + 1.0 && q.h() < 40.0 && q.w() > 300.0)
            };
            (ringed("봄"), ringed("가을"))
        };
        assert_eq!(draw(None), (false, false));
        assert_eq!(draw(Some(2)), (false, true));
        assert_eq!(draw(Some(1)), (true, false));
    }

    /// Link 구역의 머리글은 글자 대신 Link 아이콘과 이름이다. 폴더 둘을 이은 것과 셋 이상을 이은 것은 그림이 다르고,
    /// Link 폴더를 연 탭의 연결된 폴더 구역에는 아이콘이 없다. 이름 위에 마우스가 오면 고칠 수 있는 자리를 칠한다
    #[test]
    fn a_link_heading_is_an_icon_and_its_name() {
        use crate::pane::{Zone, ZoneState};
        let mut p = tabs(2);
        p[0].zones = vec![
            Zone { linked: 2, ..Zone::new("봄", "C:\\봄", ZoneState::Loading) },
            Zone { linked: 3, ..Zone::new("가을", "C:\\가을", ZoneState::Loading) },
            Zone::of_member("거래처", "C:\\거래처", ZoneState::Loading),
        ];
        let entries = p[0].entries.clone();
        p[0].set_entries(entries, Sort::default(), false);
        let r = R::new(0.0, 0.0, 800.0, 600.0);
        let t = Theme::LIGHT;
        let draw = |hover: PaneHover| {
            let mut g = Rec::default();
            let mut s = scene(&p, r, Vec::new());
            s.hover = hover;
            paint_pane_list(&mut g, &mut Art::default(), &t, &s);
            g
        };
        let g = draw(PaneHover::None);
        let at = |name: &str| g.text_rects.borrow()[g.texts.borrow().iter().position(|x| x == name).unwrap_or_else(|| panic!("{name}"))];
        let glyph = |name: &str| g.glyphs.borrow().iter().find(|(c, q, _)| [G_LINK, G_LINK_MANY].contains(c) && q.t == at(name).t && q.r <= at(name).l).map(|(c, _, _)| *c);
        assert_eq!((glyph("봄"), glyph("가을"), glyph("거래처")), (Some(G_LINK), Some(G_LINK_MANY), None));
        assert!(at("거래처").l < at("봄").l, "no room is kept for an icon that is not there");
        assert!(!g.texts.borrow().iter().any(|x| x.contains("묶음") || x.contains("비어 있어요")));
        let name = zone_name_area(R::new(at("봄").l - SP_S - ICON - SP_S, at("봄").t - SP_XS, r.r, at("봄").b), at("봄").w());
        assert!(draw(PaneHover::ZoneName(1)).rounds.borrow().iter().any(|(q, _)| *q == name), "the name under the mouse is lit");
        assert!(!g.rounds.borrow().iter().any(|(q, _)| *q == name));
    }

    /// 구역이 길어 머리글이 스크롤로 가려졌으면, 그 구역에서 화면에 보이는 자리에 강조 테두리를 그린다 (아무것도 강조되지 않으면 어디에 놓는지 모른다)
    #[test]
    fn a_drop_on_a_long_zone_rings_what_is_seen_of_it() {
        use crate::pane::{Zone, ZoneState};
        let mut p = tabs(2);
        p[0].zones.push(Zone::new("봄", "C:\\봄", ZoneState::Loading));
        let entries = p[0].entries.clone();
        p[0].set_entries(entries, Sort::default(), false);
        let many: Vec<Entry> = (0..200)
            .map(|i| {
                let mut e = Entry::from_str(&format!("공유{i:03}.txt"), Kind::File);
                e.target = Some(format!("C:\\봄\\공유{i:03}.txt").into());
                e
            })
            .collect();
        p[0].set_zone(1, ZoneState::Ready, many, Sort::default(), false);
        p[0].scroll = 2000.0;
        let r = R::new(0.0, 0.0, 800.0, 600.0);
        let t = Theme::LIGHT;
        let mut g = Rec::default();
        let mut s = scene(&p, r, Vec::new());
        s.drop_zone = Some(1);
        paint_pane_list(&mut g, &mut Art::default(), &t, &s);
        // 머리글은 (그려졌더라도) 목록 위로 벗어나 있다
        let texts = g.texts.borrow();
        if let Some(i) = texts.iter().position(|x| x == "봄") {
            assert!(g.text_rects.borrow()[i].b < 60.0, "the header is scrolled away");
        }
        assert!(g.strokes.borrow().iter().any(|q| q.h() > 300.0 && q.w() > 300.0), "the seen part of the zone is ringed: {:?}", g.strokes.borrow());
    }

    /// 칸이 여럿일 때 지금 칸에만 강조 색(공간 색)의 옅은 1px 테두리가 생긴다: 강조 색을 따르지만 강조 색보다 옅다.
    /// 다른 칸과 하나뿐인 칸은 전과 같고, 끌어 놓을 칸은 강조 색 2px, 고대비는 2px에 포커스 색이다
    #[test]
    fn only_the_current_pane_gets_a_soft_accent_border() {
        let p = tabs(0);
        let r = R::new(0.0, 0.0, 800.0, 600.0);
        let of = |t: &Theme, active: bool, multi: bool, dropping: bool| {
            let mut s = scene(&p, r, Vec::new());
            (s.active, s.multi, s.drop_on_pane) = (active, multi, dropping);
            border(t, &s)
        };
        for base in [Theme::LIGHT, Theme::DARK] {
            let plain = if base.dark { 1.0 } else { 0.0 };
            let (w, c) = of(&base, true, true, false);
            assert_eq!(w, 1.0);
            assert_eq!(c, mix(base.pane, base.accent, ACTIVE_BORDER_MIX));
            assert!(c != base.accent && c != base.pane_border && c != base.pane);
            assert_eq!(of(&base, false, true, false), (plain, base.pane_border), "other panes");
            assert_eq!(of(&base, true, false, false), (plain, base.pane_border), "a single pane");
            assert_eq!(of(&base, true, true, true), (2.0, base.accent), "drop target");
            // 공간 색을 바꾸면 테두리도 따라간다
            let mut orange = base;
            orange.accent = Color { r: 0.85, g: 0.45, b: 0.1, a: 1.0 };
            assert_ne!(of(&orange, true, true, false).1, c);
        }
        let mut hc = Theme::DARK;
        hc.high_contrast = true;
        assert_eq!(of(&hc, true, true, false), (2.0, hc.focus));
        assert_eq!(of(&hc, false, true, false), (2.0, hc.pane_border));
    }
}
