//! 도구 막대: 창 위쪽 한 줄. (뒤로·앞으로·위로·새로 고침,) 칸 나누기 단추, (새 폴더·)숨김 항목·자동 미리 보기, 검색.
//! 보기 방식은 칸마다 있다 (ui::geom의 view). Windows는 이동 단추도 칸마다 경로 줄에 있어 여기에는 두지 않는다 (ui::Chrome). 폴더 이름은 칸의 탭과 경로에 있어 여기에 두지 않는다.
//! 자리 계산과 그리기를 Windows와 맥이 함께 쓴다. 누르면 무엇을 할지는 각 앱이 정한다

use super::glyph::*;
use super::*;
use crate::palette::alpha;

/// 단추 높이와 폭
pub const TOOL_H: f32 = 32.0;
pub const TOOL_W: f32 = 36.0;
/// 단추 묶음 사이 간격
const TOOL_GAP: f32 = 8.0;
/// 고르는 단추(칸 나누기): 지금 모양 그림과 아래 화살표
const PICK_W: f32 = 52.0;
/// 단추 묶음의 모서리
pub const TOOL_R: f32 = 10.0;
/// 검색 입력 칸의 가장 좁은 폭 (자리가 모자라면 다른 단추를 먼저 덜어 낸다)
pub const SEARCH_MIN_W: f32 = 120.0;

/// 무엇을 둘지 (OS마다 다르다)
#[derive(Clone, Copy, Debug)]
pub struct ToolbarSpec {
    /// 쓸 수 있는 왼쪽·오른쪽 끝. 칸 카드의 가장자리와 맞춘다 (Windows는 오른쪽에서 창 단추 자리를 뺀다)
    pub left: f32,
    pub right: f32,
    /// 뒤로·앞으로 묶음 (맥 시제품). Windows는 칸마다 경로 줄에 있어 없다
    pub nav: bool,
    /// 위로 단추 (묶음이 있을 때)
    pub up: bool,
    /// 새로 고침 단추 (묶음이 있을 때). 위로 바로 뒤, 같은 판에 놓인다
    pub refresh: bool,
    /// 지금 칸에 새 폴더 만들기 (Windows). 숨김 항목 단추 앞, 같은 판에 놓인다
    pub new_folder: bool,
    /// 숨김 항목 보이기 켜고 끄기 (눈: 감으면 숨김, 뜨면 보임)
    pub hidden: bool,
    /// 자동 미리 보기 켜고 끄기
    pub preview: bool,
    /// 검색 (누르면 검색 패널이 열린다)
    pub search: bool,
    /// 검색이 열려 있을 때 입력 칸의 바라는 폭. 0이면 돋보기 단추만 둔다.
    /// 입력 칸은 돋보기 자리에서 왼쪽으로 늘어나고, 남는 자리만큼만 넓어진다
    pub search_w: f32,
}

/// 단추 자리. 폭이 0인 것은 없는 단추다 (그리지도 누르지도 않는다)
pub struct ToolbarGeom {
    /// 뒤로·앞으로(·위로·새로 고침)를 담는 판. 묶음이 없으면 폭 0
    pub nav: R,
    pub back: R,
    pub fwd: R,
    pub up: R,
    pub refresh: R,
    pub layout: R,
    /// 새 폴더·숨김 항목·자동 미리 보기를 담는 판
    pub tools: R,
    pub new_folder: R,
    pub hidden: R,
    pub preview: R,
    pub search: R,
}

/// 단추를 모두 놓는 데 필요한 폭
pub fn toolbar_need(s: &ToolbarSpec) -> f32 {
    let nav = if s.nav { TOOL_W * (2 + s.up as u8 + s.refresh as u8) as f32 } else { 0.0 };
    let tools = TOOL_W * (s.new_folder as u8 + s.hidden as u8 + s.preview as u8) as f32;
    let search = if !s.search {
        0.0
    } else if s.search_w > 0.0 {
        SEARCH_MIN_W
    } else {
        TOOL_W
    };
    let gaps = TOOL_GAP * (s.nav as u8 as f32 + (tools > 0.0) as u8 as f32 + s.search as u8 as f32);
    nav + PICK_W + tools + search + gaps
}

/// 검색 입력 칸의 부분: (돋보기, 글자 자리, 닫기 단추). 돋보기 단추만 있을 때는 None
pub fn search_field_parts(m: &ToolbarGeom) -> Option<(R, R, R)> {
    let r = m.search;
    (r.w() > TOOL_W).then(|| (R::new(r.l + 4.0, r.t, r.l + 32.0, r.b), R::new(r.l + 32.0, r.t, r.r - 32.0, r.b), R::new(r.r - 30.0, r.t + 2.0, r.r - 2.0, r.b - 2.0)))
}

/// 좁아서 다 들어가지 않으면 미리 보기, 숨김 항목, 새 폴더, 새로 고침, 검색, 위로 순으로 덜어 낸다 (모두 단축키나 메뉴로 된다).
/// (있으면) 뒤로·앞으로와 칸 나누기는 늘 남는다. 입력 칸으로 열려 있는 검색도 덜어 내지 않는다 (치던 글자가 사라지지 않게)
pub fn toolbar_geom(spec: &ToolbarSpec) -> ToolbarGeom {
    let mut s = *spec;
    for drop in 0..6 {
        if toolbar_need(&s) <= s.right - s.left {
            break;
        }
        match drop {
            0 => s.preview = false,
            1 => s.hidden = false,
            2 => s.new_folder = false,
            3 => s.refresh = false,
            4 => s.search = s.search_w > 0.0,
            _ => s.up = false,
        }
    }
    let (t, b) = ((WORKBAR_H - TOOL_H) / 2.0, (WORKBAR_H + TOOL_H) / 2.0);
    let w = |on: bool| if s.nav && on { TOOL_W } else { 0.0 };
    let back = R::new(s.left, t, s.left + w(true), b);
    let fwd = R::new(back.r, t, back.r + w(true), b);
    let up = R::new(fwd.r, t, fwd.r + w(s.up), b);
    let refresh = R::new(up.r, t, up.r + w(s.refresh), b);
    let nav = R::new(back.l, t, refresh.r, b);
    // 오른쪽 끝부터 왼쪽으로 놓는다
    let mut x = s.right;
    // 입력 칸은 다른 단추를 놓고 남는 자리만큼, 바라는 폭까지 늘어난다
    let search_w = if !s.search {
        0.0
    } else if s.search_w > 0.0 {
        (SEARCH_MIN_W + (s.right - s.left - toolbar_need(&s)).max(0.0)).min(s.search_w.max(SEARCH_MIN_W))
    } else {
        TOOL_W
    };
    let search = R::new(x - search_w, t, x, b);
    if s.search {
        x = search.l - TOOL_GAP;
    }
    let preview = R::new(x - if s.preview { TOOL_W } else { 0.0 }, t, x, b);
    let hidden = R::new(preview.l - if s.hidden { TOOL_W } else { 0.0 }, t, preview.l, b);
    let new_folder = R::new(hidden.l - if s.new_folder { TOOL_W } else { 0.0 }, t, hidden.l, b);
    let tools = R::new(new_folder.l, t, preview.r, b);
    if tools.w() > 0.0 {
        x = tools.l - TOOL_GAP;
    }
    let layout = R::new(x - PICK_W, t, x, b);
    ToolbarGeom { nav, back, fwd, up, refresh, layout, tools, new_folder, hidden, preview, search }
}

/// 도구 막대에서 마우스가 올라간 곳 (앱의 Hit을 그리기 직전에 바꿔 넘긴다)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ToolbarHover {
    None,
    Back,
    Fwd,
    Up,
    Refresh,
    Layout,
    NewFolder,
    Hidden,
    Preview,
    Search,
    /// 검색 입력 칸의 닫기 단추
    SearchClose,
}

/// 도구 막대를 그리는 데 필요한 것 (앱이 자기 상태로 채운다)
pub struct ToolbarScene<'a> {
    pub geom: &'a ToolbarGeom,
    pub layout: Layout,
    pub can_back: bool,
    pub can_fwd: bool,
    pub can_up: bool,
    /// 지금 칸에 새 폴더를 만들 수 있다 (폴더를 보고 있고, 압축 파일 안이나 끊긴 네트워크 폴더가 아니다)
    pub can_new_folder: bool,
    /// 숨김 항목이 보인다 (뜬 눈)
    pub hidden_on: bool,
    /// 자동 미리 보기가 켜져 있다
    pub preview_on: bool,
    /// 검색 패널이 열려 있다
    pub search_on: bool,
    /// 키보드가 검색 입력 칸에 있다 (테두리를 옅은 강조 색으로)
    pub search_focus: bool,
    /// 칸 나누기 메뉴가 열려 있다
    pub layout_open: bool,
    pub hover: ToolbarHover,
}

/// 위로 갈 곳이 있는지: 폴더면 위가 있다 (드라이브 맨 위는 '내 PC', 맥의 / 는 위가 없다)
pub fn can_go_up(loc: &Location) -> bool {
    match loc {
        Location::Dir(d) => !(d.starts_with('/') && util::parent(d).is_none()),
        _ => false,
    }
}

pub fn paint_toolbar(g: &impl Canvas, t: &Theme, s: &ToolbarScene) {
    let t = *t;
    let m = s.geom;
    let off = if t.high_contrast { t.faint } else { alpha(t.dim, 0.45) };
    let track = seg_track(&t);
    // 단추 하나: 올리면 판 안쪽에 옅은 바탕. 쓸 수 없으면 흐리게
    let button = |r: R, enabled: bool, hovered: bool| -> Color {
        if hovered && enabled {
            g.fill_round(r.inset(3.0, 3.0), TOOL_R - 3.0, hover_fill(&t));
        }
        if !enabled {
            off
        } else if hovered {
            t.text
        } else {
            t.dim
        }
    };

    // 뒤로·앞으로(·위로·새로 고침): 같은 판, 사이에 가는 선. 새로 고침은 언제나 쓸 수 있다 (읽는 중에도 돌지 않는다)
    if m.nav.w() > 0.0 {
        g.fill_round(m.nav, TOOL_R, track);
    }
    let rule = if t.high_contrast { t.border } else { alpha(t.text, 0.12) };
    for (r, glyph, enabled, h) in [(m.back, G_CHEVRON_LEFT, s.can_back, ToolbarHover::Back), (m.fwd, G_CHEVRON, s.can_fwd, ToolbarHover::Fwd), (m.up, G_SORT_UP, s.can_up, ToolbarHover::Up), (m.refresh, G_REFRESH, true, ToolbarHover::Refresh)] {
        if r.w() > 0.0 {
            let c = button(r, enabled, s.hover == h);
            g.glyph_font(glyph, r, Font::GlyphMid, c);
            if r.l > m.nav.l {
                g.fill(R::new(r.l - 0.5, r.t + 8.0, r.l + 0.5, r.b - 8.0), rule);
            }
        }
    }
    // 고르는 단추: 지금 모양 그림과 아래 화살표. 메뉴가 열려 있으면 옅은 강조 색
    let pick = |r: R, open: bool, enabled: bool, hovered: bool| -> Color {
        g.fill_round(r, TOOL_R, if open { t.accent_soft } else { track });
        let c = if open { t.chip_text } else { button(r, enabled, hovered) };
        g.glyph(G_CHEVRON_DOWN, R::new(r.r - 20.0, r.t + 1.0, r.r - 6.0, r.b + 1.0), true, if open { c } else if enabled { t.faint } else { off });
        c
    };
    let c = pick(m.layout, s.layout_open, true, s.hover == ToolbarHover::Layout);
    draw_layout_icon(g, R::new(m.layout.l + 8.0, m.layout.t, m.layout.l + 32.0, m.layout.b), s.layout, c);

    // 새 폴더·숨김 항목(눈: 감으면 숨김, 뜨면 보임)·자동 미리 보기. 켜져 있으면 옅은 강조 색 바탕
    if m.tools.w() > 0.0 {
        g.fill_round(m.tools, TOOL_R, track);
    }
    if m.new_folder.w() > 0.0 {
        let c = button(m.new_folder, s.can_new_folder, s.hover == ToolbarHover::NewFolder);
        g.glyph(G_NEW_FOLDER, m.new_folder, false, c);
    }
    let toggle = |r: R, on: bool, glyph: u16, h: ToolbarHover| {
        if r.w() <= 0.0 {
            return;
        }
        if on {
            // 켠 것: 옅은 강조 색 바탕만으로는 회색 묶음 위에서 잘 드러나지 않아 강조 색을 섞은 테두리를 두른다
            let on_r = r.inset(3.0, 3.0);
            g.fill_round(on_r, TOOL_R - 3.0, t.accent_soft);
            if !t.high_contrast {
                g.stroke_round(on_r.inset(0.5, 0.5), TOOL_R - 3.5, crate::palette::mix(t.accent_soft, t.accent, 0.45), 1.0);
            }
            g.glyph(glyph, r, false, t.chip_text);
        } else {
            let c = button(r, true, s.hover == h);
            g.glyph(glyph, r, false, c);
        }
    };
    toggle(m.hidden, s.hidden_on, if s.hidden_on { G_EYE } else { G_EYE_OFF }, ToolbarHover::Hidden);
    toggle(m.preview, s.preview_on, G_AUTO_PREVIEW, ToolbarHover::Preview);
    if let Some((icon, _, close)) = search_field_parts(m) {
        // 입력 칸으로 늘어난 검색: 들어간 상자에 돋보기와 닫기. 글자는 앱이 그 자리에 입력 상자를 놓는다
        g.fill_round(m.search, TOOL_R, if t.high_contrast { t.window } else { t.field });
        let (c, w) = if !s.search_focus {
            (t.border, 1.0)
        } else if t.high_contrast {
            (t.focus, 1.5)
        } else {
            (alpha(t.accent, 0.55), 1.5)
        };
        g.stroke_round(m.search.inset(w / 2.0, w / 2.0), TOOL_R, c, w);
        g.glyph(G_SEARCH, icon, false, t.dim);
        let c = button(close, true, s.hover == ToolbarHover::SearchClose);
        g.glyph(G_CLOSE, close, true, c);
    } else if m.search.w() > 0.0 {
        // 검색 패널이 열려 있으면 옅은 강조 색 바탕
        g.fill_round(m.search, TOOL_R, if s.search_on { t.accent_soft } else { track });
        let c = if s.search_on { t.chip_text } else { button(m.search, true, s.hover == ToolbarHover::Search) };
        g.glyph(G_SEARCH, m.search, false, c);
    }
}

/// 새 버전 알림: 도구 막대의 비어 있는 가운데, 칸 나누기 단추 바로 왼쪽에 놓는 칩 (sakadu::update).
/// 도구 막대의 단추 자리는 건드리지 않는다. 자리가 모자라면 짧은 글자로, 그래도 모자라면 두지 않는다 (설정에서는 늘 보인다)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpdateChip {
    pub chip: R,
    pub text: R,
    /// 닫기(×) 단추. 받고 바꾸는 동안은 없다 (폭 0)
    pub close: R,
    /// 짧은 글자로 그린다
    pub short: bool,
}

/// 글자 앞뒤 여백과 닫기 단추의 폭
const CHIP_PAD: f32 = 12.0;
const CHIP_CLOSE_W: f32 = 28.0;

/// left: 쓸 수 있는 왼쪽 끝(ToolbarSpec.left), layout: 칸 나누기 단추(ToolbarGeom.layout), full·short: 두 글자의 폭, closable: 닫기 단추를 둔다
pub fn update_chip(left: f32, layout: R, full: f32, short: f32, closable: bool) -> Option<UpdateChip> {
    let right = layout.l - TOOL_GAP;
    let close_w = if closable { CHIP_CLOSE_W } else { 0.0 };
    // 글자가 끝에서 잘려 보이지 않게 폭은 올림한다
    let width = |text: f32| CHIP_PAD + text.ceil() + if closable { 4.0 + close_w } else { CHIP_PAD };
    let is_short = right - width(full) < left;
    let w = width(if is_short { short } else { full });
    if right - w < left {
        return None;
    }
    let chip = R::new(right - w, layout.t, right, layout.b);
    let close = R::new(chip.r - close_w, chip.t, chip.r, chip.b);
    let text = R::new(chip.l + CHIP_PAD, chip.t, if closable { close.l } else { chip.r - 4.0 }, chip.b);
    Some(UpdateChip { chip, text, close, short: is_short })
}

/// 새 버전 알림에서 마우스가 올라간 곳
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ChipHover {
    None,
    Text,
    Close,
}

pub fn paint_update_chip(g: &impl Canvas, t: &Theme, c: &UpdateChip, stage: crate::update::Stage, hover: ChipHover) {
    // 옅은 강조 색 바탕에 강조 색 글자 (지금 탭과 같은 짝). 하지 못했을 때는 단추판의 무채색
    let calm = stage == crate::update::Stage::Failed;
    let (bg, fg) = if calm { (seg_track(t), t.text) } else { (t.accent_soft, t.chip_text) };
    g.fill_round(c.chip, TOOL_R, bg);
    if t.high_contrast {
        g.stroke_round(c.chip.inset(0.5, 0.5), TOOL_R, t.border, 1.0);
    }
    if hover == ChipHover::Text {
        g.fill_round(R::new(c.chip.l, c.chip.t, c.close.l, c.chip.b).inset(3.0, 3.0), TOOL_R - 3.0, hover_fill(t));
    }
    g.text(&if c.short { stage.short() } else { stage.text() }, c.text, Font::Normal, fg);
    if c.close.w() > 0.0 {
        if hover == ChipHover::Close {
            g.fill_round(c.close.inset(3.0, 3.0), TOOL_R - 3.0, hover_fill(t));
        }
        g.glyph(G_CLOSE, c.close, true, fg);
    }
}

/// 보기 방식 그림 (16×16, r 가운데). 아이콘 글꼴에 여섯 가지가 한 벌로 없어서 직접 그린다
pub fn draw_view_icon(g: &impl Canvas, r: R, view: ViewMode, c: Color) {
    let (x, y) = (r.cx() - 8.0, r.cy() - 8.0);
    let sq = |dx: f32, dy: f32, s: f32| R::new(x + dx, y + dy, x + dx + s, y + dy + s);
    // 가로 선: (dx0, dx1)을 dy 높이에, 두께 1.5
    let line = |dx0: f32, dx1: f32, dy: f32| g.fill_round(R::new(x + dx0, y + dy - 0.75, x + dx1, y + dy + 0.75), 0.75, c);
    match view {
        ViewMode::Huge => g.stroke_round(sq(2.75, 2.75, 10.5), 2.5, c, 1.5),
        ViewMode::Large => {
            for (dx, dy) in [(2.2, 2.2), (9.2, 2.2), (2.2, 9.2), (9.2, 9.2)] {
                g.stroke_round(sq(dx, dy, 4.6), 1.3, c, 1.4);
            }
        }
        ViewMode::Medium => {
            for dy in [2.0, 6.5, 11.0] {
                for dx in [2.0, 6.5, 11.0] {
                    g.fill_round(sq(dx, dy, 3.0), 0.8, c);
                }
            }
        }
        // 작은 아이콘: 네모와 짧은 이름이 두 줄로
        ViewMode::Small => {
            for dy in [4.0, 8.0, 12.0] {
                for dx in [1.8, 9.0] {
                    g.fill_round(sq(dx, dy - 1.2, 2.4), 0.6, c);
                    line(dx + 3.4, dx + 5.6, dy);
                }
            }
        }
        // 목록: 점과 긴 이름
        ViewMode::List => {
            for dy in [3.5, 8.0, 12.5] {
                g.fill_round(sq(1.7, dy - 1.1, 2.2), 1.1, c);
                line(5.4, 14.3, dy);
            }
        }
        // 자세히: 이름과 다른 열, 그 사이 열 구분선
        ViewMode::Details => {
            for dy in [3.5, 8.0, 12.5] {
                line(1.5, 7.9, dy);
                line(10.1, 14.5, dy);
            }
            g.fill(R::new(x + 8.5, y + 2.0, x + 9.5, y + 14.0), Color { a: c.a * 0.45, ..c });
        }
        // 트리: 맨 위 줄 하나와, 가지 선을 따라 들여 쓴 두 줄
        ViewMode::Tree => {
            line(1.5, 14.5, 3.5);
            line(7.0, 14.5, 8.0);
            line(7.0, 14.5, 12.5);
            let rail = Color { a: c.a * 0.55, ..c };
            g.fill(R::new(x + 3.0, y + 5.0, x + 4.0, y + 13.0), rail);
            g.fill(R::new(x + 4.0, y + 7.5, x + 5.5, y + 8.5), rail);
            g.fill(R::new(x + 4.0, y + 12.0, x + 5.5, y + 13.0), rail);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(left: f32, right: f32) -> ToolbarSpec {
        ToolbarSpec { left, right, nav: true, up: true, refresh: false, new_folder: false, hidden: true, preview: true, search: true, search_w: 0.0 }
    }

    /// Windows 도구 막대: 새 폴더는 숨김 항목 바로 앞, 같은 판 안에 있다. 좁아지면 숨김 항목 다음, 검색보다 먼저 빠진다
    #[test]
    fn new_folder_sits_before_hidden_items_and_drops_after_them() {
        let win = |left: f32, right: f32| ToolbarSpec { new_folder: true, preview: false, ..spec(left, right) };
        let m = toolbar_geom(&win(300.0, 1200.0));
        let order = [m.back, m.fwd, m.up, m.layout, m.new_folder, m.hidden, m.search];
        assert!(order.iter().all(|r| r.w() > 0.0));
        assert!(order.windows(2).all(|w| w[0].r <= w[1].l), "buttons overlap");
        assert_eq!((m.new_folder.r, m.tools.l, m.tools.r), (m.hidden.l, m.new_folder.l, m.hidden.r));
        assert_eq!(m.preview.w(), 0.0);
        // 줄여 가며: 숨김 항목이 먼저, 그다음 새 폴더, 그다음 검색이 빠진다. 남은 단추는 겹치지 않고 범위 안에 있다
        let need = toolbar_need(&win(0.0, 0.0));
        let m = toolbar_geom(&win(0.0, need - 1.0));
        assert!(m.hidden.w() == 0.0 && m.new_folder.w() > 0.0 && m.search.w() > 0.0);
        let m = toolbar_geom(&win(0.0, need - TOOL_W - 1.0));
        assert!(m.new_folder.w() == 0.0 && m.tools.w() == 0.0 && m.search.w() > 0.0);
        for w in [400.0, 340.0, 300.0, 260.0, 220.0, 180.0] {
            let m = toolbar_geom(&win(100.0, 100.0 + w));
            let kept: Vec<R> = [m.back, m.fwd, m.up, m.layout, m.new_folder, m.hidden, m.search].into_iter().filter(|r| r.w() > 0.0).collect();
            assert!(kept.windows(2).all(|p| p[0].r <= p[1].l), "w={w}");
            assert!(kept.iter().all(|r| r.l >= 100.0 && r.r <= 100.0 + w), "w={w}");
        }
    }

    /// Windows 도구 막대: 새로 고침은 위로 바로 뒤, 같은 판 안에 있다. 좁아지면 새 폴더 다음, 검색보다 먼저 빠진다
    #[test]
    fn refresh_sits_after_up_and_drops_after_new_folder() {
        let win = |left: f32, right: f32| ToolbarSpec { refresh: true, new_folder: true, preview: false, ..spec(left, right) };
        let m = toolbar_geom(&win(300.0, 1200.0));
        let order = [m.back, m.fwd, m.up, m.refresh, m.layout, m.new_folder, m.hidden, m.search];
        assert!(order.iter().all(|r| r.w() > 0.0));
        assert!(order.windows(2).all(|w| w[0].r <= w[1].l), "buttons overlap");
        assert_eq!((m.refresh.l, m.refresh.w(), m.nav.l, m.nav.r), (m.up.r, TOOL_W, m.back.l, m.refresh.r));
        // 줄여 가며: 새 폴더가 빠진 다음 새로 고침이 빠지고, 검색과 위로는 남는다
        let need = toolbar_need(&win(0.0, 0.0));
        let m = toolbar_geom(&win(0.0, need - TOOL_W - 1.0));
        assert!(m.new_folder.w() == 0.0 && m.refresh.w() > 0.0);
        let m = toolbar_geom(&win(0.0, need - 2.0 * TOOL_W - TOOL_GAP - 1.0));
        assert!(m.refresh.w() == 0.0 && m.search.w() > 0.0 && m.up.w() > 0.0);
        assert_eq!(m.nav.r, m.up.r);
        for w in [500.0, 400.0, 340.0, 300.0, 260.0, 220.0, 180.0] {
            let m = toolbar_geom(&win(100.0, 100.0 + w));
            let kept: Vec<R> = [m.back, m.fwd, m.up, m.refresh, m.layout, m.new_folder, m.hidden, m.search].into_iter().filter(|r| r.w() > 0.0).collect();
            assert!(kept.windows(2).all(|p| p[0].r <= p[1].l), "w={w}");
            assert!(kept.iter().all(|r| r.l >= 100.0 && r.r <= 100.0 + w), "w={w}");
        }
    }

    /// Windows(#181): 이동 단추는 칸의 경로 줄에 있어 도구 막대에는 묶음이 없다. 그만큼 필요한 폭이 줄고, 왼쪽은 비어 창을 끄는 자리가 된다
    #[test]
    fn toolbar_without_the_nav_group_leaves_the_left_empty() {
        let win = |left: f32, right: f32| ToolbarSpec { nav: false, up: false, refresh: false, new_folder: true, preview: false, ..spec(left, right) };
        let with_nav = ToolbarSpec { nav: true, up: true, refresh: true, ..win(0.0, 0.0) };
        assert_eq!(toolbar_need(&with_nav) - toolbar_need(&win(0.0, 0.0)), 4.0 * TOOL_W + TOOL_GAP);
        let m = toolbar_geom(&win(300.0, 1200.0));
        assert!([m.nav, m.back, m.fwd, m.up, m.refresh].iter().all(|r| r.w() == 0.0));
        let order = [m.layout, m.new_folder, m.hidden, m.search];
        assert!(order.iter().all(|r| r.w() > 0.0) && order.windows(2).all(|w| w[0].r <= w[1].l));
        assert_eq!(m.search.r, 1200.0);
        assert!(m.layout.l - 300.0 > 600.0, "the left is left empty");
        // 다 들어가는 가장 좁은 폭에서도 단추는 범위 안에 있다
        let need = toolbar_need(&win(0.0, 0.0));
        let m = toolbar_geom(&win(100.0, 100.0 + need));
        assert!(order.len() == 4 && [m.layout, m.new_folder, m.hidden, m.search].iter().all(|r| r.w() > 0.0 && r.l >= 100.0));
    }

    /// 넓은 창: 모든 단추가 있고 왼쪽부터 순서대로 겹치지 않는다. 가운데는 비어 있다 (폴더 이름은 칸에 있다)
    #[test]
    fn wide_toolbar_keeps_every_button_in_order() {
        let m = toolbar_geom(&spec(300.0, 1200.0));
        let order = [m.back, m.fwd, m.up, m.layout, m.hidden, m.preview, m.search];
        assert!(order.iter().all(|r| r.w() > 0.0));
        assert!(order.windows(2).all(|w| w[0].r <= w[1].l), "buttons overlap");
        assert_eq!((m.back.l, m.search.r), (300.0, 1200.0));
        assert_eq!((m.tools.l, m.tools.r), (m.hidden.l, m.preview.r));
        assert!(m.layout.l - m.up.r > 400.0, "the middle is left empty");
    }

    /// 좁은 창: 덜 중요한 단추부터 빠지고, 남은 단추는 겹치지 않고 범위 안에 있다
    #[test]
    fn narrow_toolbar_drops_buttons_instead_of_overlapping() {
        for w in [520.0, 400.0, 340.0, 300.0, 260.0, 220.0, 180.0, 150.0] {
            let m = toolbar_geom(&spec(100.0, 100.0 + w));
            let kept: Vec<R> = [m.back, m.fwd, m.up, m.layout, m.hidden, m.preview, m.search].into_iter().filter(|r| r.w() > 0.0).collect();
            assert!(kept.windows(2).all(|p| p[0].r <= p[1].l), "w={w}");
            assert!(kept.iter().all(|r| r.l >= 100.0 && r.r <= 100.0 + w), "w={w}");
            assert!(m.back.w() > 0.0 && m.layout.w() > 0.0, "w={w}");
        }
        // 미리 보기가 가장 먼저 빠지고, 검색은 숨김 항목·미리 보기보다 오래 남는다
        assert_eq!(toolbar_need(&spec(0.0, 0.0)), 292.0);
        let m = toolbar_geom(&spec(0.0, 260.0));
        assert!(m.preview.w() == 0.0 && m.hidden.w() > 0.0 && m.back.w() > 0.0);
        let m = toolbar_geom(&spec(0.0, 215.0));
        assert!(m.tools.w() == 0.0 && m.search.w() > 0.0, "search outlives hidden items and preview");
    }

    /// 검색이 열리면 돋보기 자리에서 입력 칸이 왼쪽으로 늘어난다. 좁으면 줄어들 뿐 사라지지 않는다
    #[test]
    fn open_search_grows_into_a_field_that_is_never_dropped() {
        let open = |left: f32, right: f32| toolbar_geom(&ToolbarSpec { search_w: 240.0, ..spec(left, right) });
        let closed = toolbar_geom(&spec(300.0, 1200.0));
        assert!(search_field_parts(&closed).is_none());
        let m = open(300.0, 1200.0);
        assert_eq!((m.search.w(), m.search.r), (240.0, closed.search.r));
        let (icon, text, close) = search_field_parts(&m).unwrap();
        assert!(icon.l >= m.search.l && icon.r <= text.l && text.r <= close.l && close.r <= m.search.r);
        // 다른 단추는 입력 칸 왼쪽으로 밀리고 겹치지 않는다
        let order = [m.back, m.fwd, m.up, m.layout, m.hidden, m.preview, m.search];
        assert!(order.windows(2).all(|w| w[0].r <= w[1].l));
        for w in [520.0, 440.0, 400.0, 360.0, 330.0, 280.0] {
            let m = open(100.0, 100.0 + w);
            assert!(m.search.w() >= SEARCH_MIN_W, "w={w}: {}", m.search.w());
            let kept: Vec<R> = [m.back, m.fwd, m.up, m.layout, m.hidden, m.preview, m.search].into_iter().filter(|r| r.w() > 0.0).collect();
            assert!(kept.windows(2).all(|p| p[0].r <= p[1].l), "w={w}");
            assert!(kept.iter().all(|r| r.l >= 100.0 && r.r <= 100.0 + w), "w={w}");
        }
    }

    /// 새 버전 알림: 칸 나누기 단추 왼쪽에 붙고, 좁으면 짧은 글자로, 더 좁으면 없다. 도구 막대의 단추와 겹치지 않는다
    #[test]
    fn update_chip_sits_left_of_the_buttons_and_shrinks_before_it_disappears() {
        let win = |left: f32, right: f32| ToolbarSpec { nav: false, up: false, refresh: false, new_folder: true, preview: false, ..spec(left, right) };
        let need = toolbar_need(&win(0.0, 0.0));
        let at = |free: f32, closable: bool| {
            let m = toolbar_geom(&win(100.0, 100.0 + need + free));
            (update_chip(100.0, m.layout, 150.3, 50.0, closable), m.layout.l)
        };
        let (c, layout) = at(600.0, true);
        let c = c.unwrap();
        assert!(!c.short && c.chip.r < layout && c.text.w() >= 150.3 && c.text.r <= c.close.l && c.close.r == c.chip.r);
        assert_eq!((c.chip.h(), c.chip.t), (TOOL_H, (WORKBAR_H - TOOL_H) / 2.0));
        let c = at(120.0, true).0.unwrap();
        assert!(c.short && c.chip.l >= 100.0 && c.text.w() >= 50.0);
        assert_eq!(at(40.0, true).0, None);
        // 받는 동안: 닫기 단추가 없다
        let c = at(600.0, false).0.unwrap();
        assert!(c.close.w() == 0.0 && c.text.w() >= 150.3 && c.text.r <= c.chip.r);
    }

    #[test]
    fn up_is_off_at_the_mac_root_and_on_drive_roots() {
        // 맥 경로(/)는 맥에서만 맨 위로 본다
        #[cfg(not(windows))]
        {
            assert!(!can_go_up(&Location::Dir("/".to_string())));
            assert!(can_go_up(&Location::Dir("/Users".to_string())));
        }
        assert!(can_go_up(&Location::Dir("C:\\".to_string())));
        assert!(!can_go_up(&Location::Computer));
    }
}
