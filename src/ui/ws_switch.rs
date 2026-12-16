//! 작업 공간 표시 방식과 드롭박스형의 단추.
//! 표시 방식은 셋이다: 아이콘 나열(레일, ui::rail), 드롭박스(사이드바 머리의 `[아이콘] 이름 ⌄` 단추를 눌러 메뉴에서 고른다),
//! 회전판(사이드바 머리의 공간 타일, ui::ws_carousel).
//! 여기에는 방식 이름(WsView)과 드롭박스형만의 자리 계산·그리기가 있다. 나열형의 것은 ui::rail에 있고 서로 부르지 않는다.
//! 작업 공간을 바꾸고 만들고 지우는 일은 방식과 상관없이 각 앱의 한곳에 있다 (Windows: app/workspace_ui.rs)

use super::glyph::*;
use super::*;
use crate::palette::{ink_on, mix};

/// 작업 공간을 보이는 방식 (화면 설정. 작업 공간마다가 아니라 창 하나의 설정이다)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WsView {
    /// 아이콘 나열: 창의 한 변에 놓인 레일
    #[default]
    Rail,
    /// 드롭박스: 사이드바 머리의 단추와 메뉴
    Dropdown,
    /// 회전판: 사이드바 머리에 지금 공간 타일을 가운데, 양옆에 다른 공간 타일 (ui::ws_carousel)
    Carousel,
}

impl WsView {
    pub const ALL: [WsView; 3] = [WsView::Rail, WsView::Dropdown, WsView::Carousel];

    /// 세션에 저장하는 이름 (session::Look::spaces)
    pub fn key(self) -> &'static str {
        match self {
            WsView::Rail => "rail",
            WsView::Dropdown => "dropdown",
            WsView::Carousel => "carousel",
        }
    }

    /// 창의 한 변에 레일 띠가 있는가. 없는 방식(드롭박스·회전판)은 사이드바 머리에서 공간을 고르고,
    /// 사이드바를 접으면 도구 막대 왼쪽에 지금 공간 단추가 남는다
    pub fn has_rail(self) -> bool {
        self == WsView::Rail
    }

    /// 모르는 이름과 이 줄이 없는 예전 설정은 아이콘 나열
    pub fn from_key(key: &str) -> WsView {
        WsView::ALL.into_iter().find(|v| v.key() == key).unwrap_or_default()
    }
}

/// 단추 안의 공간 아이콘 한 변 (머리 줄 28 안에 위아래 4씩)
pub const SWITCH_ICON: f32 = 20.0;
const SWITCH_ICON_R: f32 = 6.0;
/// 꺾쇠 자리의 폭
const CHEVRON_W: f32 = 16.0;
/// 접힌 사이드바 대신 도구 막대 왼쪽에 놓는 단추 한 변 (도구 막대 단추와 같은 크기)
pub const COMPACT: f32 = 32.0;
const COMPACT_R: f32 = 10.0;

/// 사이드바 머리의 드롭박스 단추 자리. 그리기·누르기·이름 입력 상자가 이 값 하나를 쓴다
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitchGeom {
    /// 누를 수 있는 단추 전체 (올리면 이 자리에 판이 깔린다)
    pub button: R,
    pub icon: R,
    /// 이름 글자 자리
    pub name: R,
    pub chevron: R,
}

/// title: 머리 줄에서 이름이 쓸 수 있는 자리 (왼쪽 여백부터 접기 단추 앞까지), name_w: 이름 글자의 폭.
/// 단추는 이름 길이만큼만 차지하고, 자리가 모자라면 이름이 줄어든다 (아이콘과 꺾쇠는 늘 남는다)
pub fn switch_geom(title: R, name_w: f32) -> SwitchGeom {
    let cy = title.cy();
    let l = title.l - SP_XS;
    let icon = R::new(l + SP_XS, cy - SWITCH_ICON / 2.0, l + SP_XS + SWITCH_ICON, cy + SWITCH_ICON / 2.0);
    let name_l = icon.r + SP_S;
    let fixed = SP_XS + CHEVRON_W + SP_XS;
    let name_r = (name_l + name_w.ceil()).min(title.r - fixed).max(name_l);
    let chevron = R::new(name_r + SP_XS, title.t, name_r + SP_XS + CHEVRON_W, title.b);
    SwitchGeom { button: R::new(l, title.t + SP_HAIR, chevron.r + SP_XS, title.b - SP_HAIR), icon, name: R::new(name_l, title.t, name_r, title.b), chevron }
}

/// 드롭박스 단추에 그릴 지금 공간
#[derive(Clone, Copy, Debug)]
pub struct SwitchSpace<'a> {
    pub name: &'a str,
    pub color: Color,
    pub layout: Layout,
    /// 사용자가 고른 그림이 있다: 판만 그리고 그림 자리를 비워 둔다 (그림은 앱이 switch_image_rect에 그린다)
    pub custom: bool,
    /// 고른 기본 아이콘 (아이콘 글꼴 번호)
    pub glyph: Option<u16>,
}

/// 공간 아이콘 자리 안에서 사용자가 고른 그림이 놓이는 곳
pub fn switch_image_rect(icon: R) -> R {
    icon.inset(SP_HAIR, SP_HAIR)
}

/// 공간 색으로 채운 판 위의 공간 아이콘 (칸 나누기 모양이나 고른 기본 아이콘)
fn paint_space_icon(g: &impl Canvas, t: &Theme, r: R, radius: f32, s: &SwitchSpace) {
    let color = if t.high_contrast { t.accent } else { s.color };
    g.fill_round(r, radius, color);
    let ink = if t.high_contrast { t.sel_text } else { ink_on(color) };
    match s.glyph {
        _ if s.custom => {}
        // 20px 판에는 작은 아이콘 글자가 맞는다
        Some(code) => g.glyph(code, r, r.w() < 24.0, ink),
        None => draw_layout_icon(g, r, s.layout, ink),
    }
}

/// 사이드바 머리의 드롭박스 단추: 공간 아이콘, 이름, 꺾쇠. renaming이면 이름과 꺾쇠는 그리지 않는다 (그 자리에 입력 상자가 온다)
pub fn paint_ws_switch(g: &impl Canvas, t: &Theme, m: &SwitchGeom, s: &SwitchSpace, hovered: bool, open: bool, renaming: bool) {
    if (hovered || open) && !renaming {
        g.fill_round(m.button, R_SIDE_ROW, hover_fill(t));
    }
    paint_space_icon(g, t, m.icon, SWITCH_ICON_R, s);
    if !renaming {
        g.text(s.name, m.name, Font::Title, t.text);
        g.glyph(G_CHEVRON_DOWN, m.chevron, true, if hovered || open { t.text } else { t.dim });
    }
}

/// 사이드바를 접었을 때 도구 막대 왼쪽에 남는 지금 공간 단추 (누르면 사이드바가 열린다)
pub fn paint_ws_compact(g: &impl Canvas, t: &Theme, r: R, s: &SwitchSpace, hovered: bool) {
    let inner = r.inset(SP_XS, SP_XS);
    if t.high_contrast {
        if hovered {
            g.stroke_round(r.inset(0.5, 0.5), COMPACT_R, t.focus, 1.0);
        }
    } else {
        g.fill_round(r, COMPACT_R, mix(t.window, s.color, if hovered { 0.30 } else { 0.18 }));
    }
    paint_space_icon(g, t, inner, SWITCH_ICON_R, s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_keys_round_trip_and_unknown_names_are_the_rail() {
        for v in WsView::ALL {
            assert_eq!(WsView::from_key(v.key()), v);
        }
        assert_eq!((WsView::from_key(""), WsView::from_key("DROPDOWN"), WsView::from_key("tabs")), (WsView::Rail, WsView::Rail, WsView::Rail));
        assert_eq!(WsView::ALL.map(WsView::has_rail), [true, false, false]);
    }

    /// 단추는 이름만큼만 차지하고 머리 줄을 넘지 않는다. 좁으면 이름이 줄고 아이콘과 꺾쇠는 남는다
    #[test]
    fn the_button_hugs_the_name_and_never_leaves_the_title_place() {
        let title = R::new(16.0, 52.0, 180.0, 80.0);
        let m = switch_geom(title, 40.0);
        assert_eq!((m.icon.w(), m.icon.h(), m.name.w()), (SWITCH_ICON, SWITCH_ICON, 40.0));
        assert!(m.icon.r <= m.name.l && m.name.r <= m.chevron.l && m.chevron.r <= m.button.r && m.button.r < title.r);
        assert!(m.button.l <= m.icon.l && m.button.t >= title.t && m.button.b <= title.b);
        let long = switch_geom(title, 900.0);
        assert!(long.button.r <= title.r && long.name.w() > 0.0 && long.chevron.w() == CHEVRON_W, "{long:?}");
        let narrow = switch_geom(R::new(16.0, 52.0, 50.0, 80.0), 900.0);
        assert!(narrow.name.w() >= 0.0 && narrow.chevron.l >= narrow.icon.r);
    }
}
