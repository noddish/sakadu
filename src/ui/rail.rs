//! 작업 공간 레일: 창의 한 변(기본은 왼쪽)에 놓인 공간 아이콘. 공간마다 색과 칸 나누기 모양이 있고, 그 뒤에 새 공간(+)이 온다.
//! Windows는 끝에 설정 단추를 두고, 설정에서 레일을 오른쪽·위·아래로 옮길 수 있다. 자리 계산과 그리기를 Windows와 맥이 함께 쓴다. 누르면 무엇을 할지는 각 앱이 정한다

use super::glyph::*;
use super::*;
use crate::palette::{apca, mix};

/// 공간 아이콘 한 변과 아이콘 사이 간격을 더한 거리
pub const RAIL_ITEM: f32 = 32.0;
pub const RAIL_PITCH: f32 = 40.0;
const RAIL_R: f32 = 10.0;
/// 지금 공간의 테두리 고리: 아이콘에서 떨어진 거리
const RING_GAP: f32 = 3.0;
/// 사용자가 고른 그림은 단추판 안쪽에 이만큼 들여 그린다: 둘레에 남는 판 색과 그 밖의 고리로 지금 공간·놓을 공간을 알아본다
const IMAGE_INSET: f32 = 4.0;

/// 공간 아이콘 자리 안에서 사용자가 고른 그림이 놓이는 곳 (그림은 앱이 그린다)
pub fn rail_image_rect(item: R) -> R {
    item.inset(IMAGE_INSET, IMAGE_INSET)
}

/// 레일을 두는 창의 변. 왼쪽·오른쪽이면 아이콘을 세로로, 위·아래면 가로로 놓는다
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RailSide {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

impl RailSide {
    pub const ALL: [RailSide; 4] = [RailSide::Left, RailSide::Right, RailSide::Top, RailSide::Bottom];

    /// 세션에 저장하는 이름 (session::Look::rail)
    pub fn key(self) -> &'static str {
        match self {
            RailSide::Left => "left",
            RailSide::Right => "right",
            RailSide::Top => "top",
            RailSide::Bottom => "bottom",
        }
    }

    /// 모르는 이름과 이 줄이 없는 예전 설정은 왼쪽
    pub fn from_key(key: &str) -> RailSide {
        RailSide::ALL.into_iter().find(|s| s.key() == key).unwrap_or_default()
    }

    pub fn horizontal(self) -> bool {
        matches!(self, RailSide::Top | RailSide::Bottom)
    }

    /// bounds의 그 변에 붙은 레일 띠 (두께 BAR_W)
    pub fn strip(self, b: R) -> R {
        match self {
            RailSide::Left => R::new(b.l, b.t, b.l + BAR_W, b.b),
            RailSide::Right => R::new(b.r - BAR_W, b.t, b.r, b.b),
            RailSide::Top => R::new(b.l, b.t, b.r, b.t + BAR_W),
            RailSide::Bottom => R::new(b.l, b.b - BAR_W, b.r, b.b),
        }
    }

    /// bounds에서 레일 띠를 뺀 나머지 (패널과 칸이 쓰는 자리)
    pub fn rest(self, b: R) -> R {
        match self {
            RailSide::Left => R::new(b.l + BAR_W, b.t, b.r, b.b),
            RailSide::Right => R::new(b.l, b.t, b.r - BAR_W, b.b),
            RailSide::Top => R::new(b.l, b.t + BAR_W, b.r, b.b),
            RailSide::Bottom => R::new(b.l, b.t, b.r, b.b - BAR_W),
        }
    }
}

/// 레일의 자리. 그리기·누르기·끌어 놓기·말풍선이 모두 이 값 하나를 쓴다
#[derive(Clone, Debug, PartialEq)]
pub struct RailGeom {
    /// 레일 띠 전체 (이 안의 마우스는 레일의 것이다)
    pub rect: R,
    /// 보이는 공간 아이콘 (공간 번호, 자리). 띠가 짧아 다 들어가지 않으면 지금 공간이 보이는 범위만 남는다
    pub spaces: Vec<(usize, R)>,
    /// 새 공간(+)
    pub add: R,
    /// 설정 단추 (Windows)
    pub settings: Option<R>,
}

/// 가로 띠에서 첫 아이콘 앞에 두는 여백: 세로 띠의 좌우 여백과 같다
const RAIL_PAD: f32 = (BAR_W - RAIL_ITEM) / 2.0;

/// strip: 레일 띠 (RailSide::strip), n: 공간 수, current: 지금 공간.
/// 세로 띠는 위에서 아래로, 가로 띠는 왼쪽에서 오른쪽으로 공간 아이콘과 +를 놓고, 끝에 설정을 둔다
pub fn rail_geom(strip: R, side: RailSide, n: usize, current: usize, settings: bool) -> RailGeom {
    let horiz = side.horizontal();
    // 아이콘이 늘어서는 방향의 시작과 끝, 그 방향의 자리 a에 놓인 아이콘
    let (start, far) = if horiz { (strip.l + RAIL_PAD, strip.r) } else { (strip.t, strip.b) };
    let item = |a: f32| {
        if horiz {
            let t = (strip.t + strip.b - RAIL_ITEM) / 2.0;
            R::new(a, t, a + RAIL_ITEM, t + RAIL_ITEM)
        } else {
            let l = (strip.l + strip.r - RAIL_ITEM) / 2.0;
            R::new(l, a, l + RAIL_ITEM, a + RAIL_ITEM)
        }
    };
    let settings_at = settings.then_some(far - 8.0 - RAIL_ITEM);
    let end = settings_at.map_or(far - 8.0, |s| s - 8.0);
    // + 단추 자리를 뺀 나머지에 들어가는 공간 수 (적어도 하나: 지금 공간)
    let room = (((end - start) / RAIL_PITCH).floor() as usize).saturating_sub(1).max(1);
    let first = if n <= room { 0 } else { (current + 1).saturating_sub(room).min(n - room) };
    let shown = n.min(room);
    let spaces = (0..shown).map(|k| (first + k, item(start + k as f32 * RAIL_PITCH))).collect();
    RailGeom { rect: strip, spaces, add: item(start + shown as f32 * RAIL_PITCH), settings: settings_at.map(item) }
}

impl RailGeom {
    /// (x, y)에서 누를 수 있는 것. 그리는 자리와 같은 사각형으로 가린다
    pub fn hit(&self, x: f32, y: f32) -> RailHover {
        if let Some((i, _)) = self.spaces.iter().find(|(_, r)| r.contains(x, y)) {
            return RailHover::Space(*i);
        }
        if self.add.contains(x, y) {
            return RailHover::Add;
        }
        if self.settings.is_some_and(|r| r.contains(x, y)) {
            return RailHover::Settings;
        }
        RailHover::None
    }
}

/// 공간 하나의 모습
#[derive(Clone, Copy, Debug)]
pub struct RailSpace {
    pub color: Color,
    pub layout: Layout,
    /// 사용자가 고른 그림이 있다: 칸 나누기 모양은 그리지 않고 자리(rail_image_rect)를 비워 둔다. 단추판·고리·놓기 표시는 그대로 그린다
    pub custom: bool,
    /// 고른 기본 아이콘(아이콘 글꼴 번호)이 있다: 칸 나누기 모양 대신 그린다
    pub glyph: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RailHover {
    None,
    Space(usize),
    Add,
    Settings,
}

pub struct RailScene<'a> {
    pub geom: &'a RailGeom,
    /// 모든 공간 (번호는 geom.spaces의 공간 번호)
    pub spaces: &'a [RailSpace],
    pub current: usize,
    pub hover: RailHover,
    /// 파일을 끌어 올려 둔 공간 (놓으면 그 공간에 고정된다)
    pub drop: Option<usize>,
}

/// 색 면 위에 올릴 그림 색: 흰색과 검정 가운데 더 또렷한 쪽
fn ink_on(bg: Color) -> Color {
    let white = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let black = Color { r: 0.07, g: 0.08, b: 0.10, a: 1.0 };
    if apca(white, bg) >= apca(black, bg) { white } else { black }
}

pub fn paint_rail(g: &impl Canvas, t: &Theme, s: &RailScene) {
    for (i, r) in &s.geom.spaces {
        paint_rail_space(g, t, s, *i, *r);
    }
    paint_rail_buttons(g, t, s);
}

/// 끌고 있는 공간 아이콘: 그림자를 깔고 떠 있게 그린다 (다른 아이콘 위에)
pub fn paint_rail_lifted(g: &impl Canvas, t: &Theme, s: &RailScene, i: usize, r: R) {
    if !t.high_contrast {
        soft_shadow(g, r, RAIL_R, SHADOW_M.0, SHADOW_M.1, t.dark);
    }
    paint_rail_space(g, t, s, i, r);
}

/// 공간 아이콘 하나
fn paint_rail_space(g: &impl Canvas, t: &Theme, s: &RailScene, i: usize, r: R) {
    let Some(space) = s.spaces.get(i) else { return };
    let glyph = |ink: Color| match space.glyph {
        Some(code) if !space.custom => g.glyph(code, r, false, ink),
        _ if !space.custom => draw_layout_icon(g, r, space.layout, ink),
        _ => {}
    };
    let hovered = s.hover == RailHover::Space(i);
    let ring = R::new(r.l - RING_GAP, r.t - RING_GAP, r.r + RING_GAP, r.b + RING_GAP);
    if t.high_contrast {
        // 고대비: 지금 공간은 강조 색 면, 나머지는 테두리만
        if i == s.current {
            g.fill_round(r, RAIL_R, t.accent);
        } else {
            g.stroke_round(r.inset(0.5, 0.5), RAIL_R, if hovered { t.focus } else { t.border }, 1.0);
        }
        glyph(if i == s.current { t.sel_text } else { t.text });
    } else if i == s.current {
        // 지금 공간: 공간 색으로 채우고 같은 색 고리를 두른다
        g.stroke_round(ring.inset(0.75, 0.75), RAIL_R + RING_GAP, space.color, 1.5);
        g.fill_round(r, RAIL_R, space.color);
        glyph(ink_on(space.color));
    } else {
        // 다른 공간: 창 바탕에 공간 색을 옅게 섞은 면에 공간 색 그림
        g.fill_round(r, RAIL_R, mix(t.window, space.color, if hovered { 0.30 } else { 0.18 }));
        glyph(mix(space.color, t.text, if t.dark { 0.0 } else { 0.15 }));
    }
    if s.drop == Some(i) {
        g.stroke_round(ring.inset(0.75, 0.75), RAIL_R + RING_GAP, t.accent, 1.5);
    }
}

/// 새 공간(+)과 설정 단추
fn paint_rail_buttons(g: &impl Canvas, t: &Theme, s: &RailScene) {
    let plain = |r: R, glyph: u16, hovered: bool, filled: bool| {
        if t.high_contrast {
            if hovered {
                g.fill_round(r, RAIL_R, t.hover);
            }
        } else if filled || hovered {
            // 도구 막대 단추와 같은 단추판 (올리면 한 단계 더)
            g.fill_round(r, RAIL_R, if hovered { mix(t.control, t.text, 0.06) } else { t.control });
        }
        g.glyph(glyph, r, false, if hovered { t.text } else { t.dim });
    };
    plain(s.geom.add, G_ADD, s.hover == RailHover::Add, true);
    if let Some(r) = s.geom.settings {
        plain(r, G_SETTINGS, s.hover == RailHover::Settings, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// 왼쪽 레일: top은 첫 아이콘의 위쪽, bottom은 레일의 아래 끝
    fn left(top: f32, bottom: f32, n: usize, current: usize, settings: bool) -> RailGeom {
        rail_geom(R::new(0.0, top, BAR_W, bottom), RailSide::Left, n, current, settings)
    }

    /// 창 (0,0)–(w,h)에서 도구 막대(52) 아래를 bounds로 본 네 방향의 레일
    fn placed(side: RailSide, w: f32, h: f32, n: usize, current: usize) -> RailGeom {
        rail_geom(side.strip(R::new(0.0, 52.0, w, h)), side, n, current, true)
    }

    /// 아이콘이 늘어서는 방향의 (시작, 끝)
    fn along(side: RailSide, r: R) -> (f32, f32) {
        if side.horizontal() { (r.l, r.r) } else { (r.t, r.b) }
    }

    /// 넉넉한 창: 공간이 차례로 놓이고 그 아래 +, 맨 아래 설정. 서로 겹치지 않는다
    #[test]
    fn spaces_stack_above_add_and_settings_stays_at_the_bottom() {
        let m = left(10.0, 600.0, 3, 0, true);
        assert_eq!(m.spaces.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2]);
        let mut order: Vec<R> = m.spaces.iter().map(|(_, r)| *r).collect();
        order.push(m.add);
        order.push(m.settings.unwrap());
        assert!(order.windows(2).all(|w| w[0].b <= w[1].t), "{order:?}");
        assert_eq!((m.spaces[0].1.t, m.settings.unwrap().b), (10.0, 592.0));
        assert!(order.iter().all(|r| r.l >= 0.0 && r.r <= BAR_W && r.w() == RAIL_ITEM));
        assert_eq!(left(52.0, 600.0, 3, 0, false).settings, None);
    }

    /// 낮은 창: 다 들어가지 않으면 지금 공간이 보이는 범위만 남고, +와 설정을 가리지 않는다
    #[test]
    fn a_short_window_keeps_the_current_space_in_view() {
        for current in 0..9 {
            let m = left(10.0, 260.0, 9, current, true);
            let shown: Vec<usize> = m.spaces.iter().map(|(i, _)| *i).collect();
            assert!(shown.contains(&current), "current {current} of {shown:?}");
            assert!(shown.windows(2).all(|w| w[1] == w[0] + 1));
            assert!(m.add.b <= m.settings.unwrap().t, "current {current}");
        }
        // 아주 낮아도 지금 공간 하나는 남는다
        assert_eq!(left(10.0, 60.0, 4, 2, true).spaces.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [2]);
        // 네 방향 모두: 짧은 변(좌우는 낮은 창, 상하는 좁은 창)에서도 지금 공간이 보이고, +와 설정이 가려지지 않으며 띠 밖으로 나가지 않는다
        for side in RailSide::ALL {
            let (w, h) = if side.horizontal() { (260.0, 600.0) } else { (900.0, 300.0) };
            for current in 0..9 {
                let m = placed(side, w, h, 9, current);
                let shown: Vec<usize> = m.spaces.iter().map(|(i, _)| *i).collect();
                assert!(shown.len() < 9 && shown.contains(&current), "{side:?}: current {current} of {shown:?}");
                assert!(shown.windows(2).all(|w| w[1] == w[0] + 1), "{side:?}");
                let mut order: Vec<R> = m.spaces.iter().map(|(_, r)| *r).collect();
                order.push(m.add);
                order.push(m.settings.unwrap());
                assert!(order.windows(2).all(|p| along(side, p[0]).1 <= along(side, p[1]).0), "{side:?}: {order:?}");
                assert!(order.iter().all(|r| r.l >= m.rect.l && r.r <= m.rect.r && r.t >= m.rect.t && r.b <= m.rect.b), "{side:?}: {order:?}");
            }
        }
    }

    /// 네 방향의 띠: 좌우는 세로 한 줄, 상하는 가로 한 줄. 띠와 나머지는 겹치지 않고 합치면 bounds다
    #[test]
    fn each_side_gets_its_own_strip_and_the_rest_is_what_remains() {
        let b = R::new(0.0, 52.0, 900.0, 600.0);
        assert_eq!(RailSide::Left.strip(b), R::new(0.0, 52.0, 44.0, 600.0));
        assert_eq!(RailSide::Right.strip(b), R::new(856.0, 52.0, 900.0, 600.0));
        assert_eq!(RailSide::Top.strip(b), R::new(0.0, 52.0, 900.0, 96.0));
        assert_eq!(RailSide::Bottom.strip(b), R::new(0.0, 556.0, 900.0, 600.0));
        for side in RailSide::ALL {
            let (s, r) = (side.strip(b), side.rest(b));
            assert_eq!(s.w() * s.h() + r.w() * r.h(), b.w() * b.h(), "{side:?}");
            assert!(s.r <= r.l || r.r <= s.l || s.b <= r.t || r.b <= s.t, "{side:?}: {s:?} {r:?}");
            // 아이콘은 띠의 두께 가운데에 놓이고, 좌우는 아래로·상하는 오른쪽으로 RAIL_PITCH씩 간다
            let m = placed(side, 900.0, 600.0, 3, 1);
            assert_eq!((m.rect, m.spaces.len()), (s, 3));
            let (a, c) = (m.spaces[0].1, m.spaces[1].1);
            if side.horizontal() {
                assert_eq!((a.l, c.l - a.l, a.t - s.t, s.b - a.b), (6.0, RAIL_PITCH, 6.0, 6.0), "{side:?}");
                assert_eq!(m.settings.unwrap().r, 892.0);
            } else {
                assert_eq!((a.t, c.t - a.t, a.l - s.l, s.r - a.r), (52.0, RAIL_PITCH, 6.0, 6.0), "{side:?}");
                assert_eq!(m.settings.unwrap().b, 592.0);
            }
            assert_eq!(RailSide::from_key(side.key()), side);
        }
        assert_eq!((RailSide::from_key(""), RailSide::from_key("middle")), (RailSide::Left, RailSide::Left));
    }

    #[derive(Default)]
    struct Rec {
        fills: RefCell<Vec<(R, Color)>>,
        strokes: RefCell<Vec<R>>,
        /// 둥글지 않은 면 (칸 나누기 모양은 이것으로 그린다)
        flats: RefCell<Vec<R>>,
    }

    impl Canvas for Rec {
        fn fill(&self, r: R, _: Color) {
            self.flats.borrow_mut().push(r);
        }
        fn fill_round(&self, r: R, _: f32, c: Color) {
            self.fills.borrow_mut().push((r, c));
        }
        fn stroke_round(&self, r: R, _: f32, _: Color, _: f32) {
            self.strokes.borrow_mut().push(r);
        }
        fn text(&self, _: &str, _: R, _: Font, _: Color) {}
        fn measure(&self, _: &str, _: Font) -> f32 {
            0.0
        }
        fn glyph(&self, _: u16, _: R, _: bool, _: Color) {}
        fn glyph_font(&self, _: u16, _: R, _: Font, _: Color) {}
        fn clip(&self, _: R) {}
        fn unclip(&self) {}
    }

    /// 지금 공간만 공간 색으로 채우고 고리를 두른다. 다른 공간은 옅은 면이다
    #[test]
    fn only_the_current_space_is_filled_with_its_color() {
        let t = Theme::LIGHT;
        let purple = Color { r: 0.48, g: 0.30, b: 0.88, a: 1.0 };
        let orange = Color { r: 0.85, g: 0.45, b: 0.10, a: 1.0 };
        let spaces = [RailSpace { color: purple, layout: Layout::TwoV, custom: false, glyph: None }, RailSpace { color: orange, layout: Layout::Three, custom: false, glyph: None }];
        let m = left(10.0, 600.0, 2, 1, false);
        let g = Rec::default();
        paint_rail(&g, &t, &RailScene { geom: &m, spaces: &spaces, current: 1, hover: RailHover::None, drop: None });
        let fills = g.fills.borrow();
        let fill_of = |r: R| fills.iter().find(|(x, _)| *x == r).map(|(_, c)| *c).unwrap();
        assert_eq!(fill_of(m.spaces[1].1), orange);
        let other = fill_of(m.spaces[0].1);
        assert!(other != purple && other.r > purple.r, "the other space is a soft tint: {other:?}");
        // 고리는 지금 공간 둘레에만
        let rings = g.strokes.borrow();
        assert!(rings.iter().any(|r| r.t < m.spaces[1].1.t && r.b > m.spaces[1].1.b));
        assert!(!rings.iter().any(|r| r.t < m.spaces[0].1.t && r.b > m.spaces[0].1.b && r.b < m.spaces[1].1.t));
    }

    /// 사용자가 고른 그림이 있는 공간: 칸 나누기 모양을 그리지 않고 그림 자리를 비워 둔다.
    /// 단추판은 그림 둘레로 남고, 지금 공간의 고리와 놓기 표시는 그림 자리 밖에 그대로 그려진다
    #[test]
    fn a_custom_image_keeps_the_plate_the_ring_and_the_drop_mark() {
        let color = Color { r: 0.48, g: 0.30, b: 0.88, a: 1.0 };
        let m = left(10.0, 600.0, 2, 0, false);
        let inside = |outer: R, inner: R| outer.l <= inner.l && outer.t <= inner.t && outer.r >= inner.r && outer.b >= inner.b;
        for t in [Theme::LIGHT, Theme { high_contrast: true, ..Theme::LIGHT }] {
            let paint = |custom: bool, drop: Option<usize>| {
                let spaces = [RailSpace { color, layout: Layout::Four, custom, glyph: None }; 2];
                let g = Rec::default();
                paint_rail(&g, &t, &RailScene { geom: &m, spaces: &spaces, current: 0, hover: RailHover::None, drop });
                g
            };
            let (plain, custom, dropping) = (paint(false, None), paint(true, None), paint(true, Some(1)));
            // 기본 그림은 아이콘 자리 안에 무언가(둥근 면·선·면)를 더 그리고, 고른 그림이 있으면 그리지 않는다
            let marks = |g: &Rec| {
                let all: Vec<R> = g.fills.borrow().iter().map(|(r, _)| *r).chain(g.strokes.borrow().iter().copied()).chain(g.flats.borrow().iter().copied()).collect();
                all.into_iter().filter(|r| m.spaces.iter().any(|(_, item)| inside(rail_image_rect(*item), *r))).count()
            };
            assert!(marks(&plain) > 0, "the layout glyph is drawn inside the image place");
            assert_eq!(marks(&custom), 0, "nothing is drawn where the image goes");
            for (_, item) in &m.spaces {
                let image = rail_image_rect(*item);
                assert!(inside(*item, image) && image.w() == 24.0 && image.l - item.l == IMAGE_INSET);
            }
            // 지금 공간(0): 판이나 테두리가 그림 둘레에 있고, 일반 테마에서는 고리가 판 밖에 있다
            let around = |g: &Rec, k: usize| g.strokes.borrow().iter().filter(|r| inside(**r, m.spaces[k].1) && **r != m.spaces[k].1).count();
            if t.high_contrast {
                assert!(custom.fills.borrow().iter().any(|(r, c)| *r == m.spaces[0].1 && *c == t.accent));
            } else {
                assert!(custom.fills.borrow().iter().any(|(r, c)| *r == m.spaces[0].1 && *c == color));
                assert_eq!((around(&custom, 0), around(&custom, 1)), (1, 0), "the ring is around the current space only");
            }
            // 놓기 표시: 놓을 공간(1) 둘레에 고리가 하나 더 생긴다
            assert_eq!(around(&dropping, 1), around(&custom, 1) + 1);
        }
    }

    /// 네 방향 모두: 눌리는 자리는 그려진 단추판과 같다 (띠 안의 어느 점이든 단추판 안일 때만, 그 단추로 눌린다)
    #[test]
    fn what_is_hit_is_what_is_drawn() {
        let t = Theme::LIGHT;
        let color = Color { r: 0.48, g: 0.30, b: 0.88, a: 1.0 };
        let spaces = [RailSpace { color, layout: Layout::One, custom: false, glyph: None }; 3];
        for side in RailSide::ALL {
            let m = placed(side, 900.0, 600.0, 3, 1);
            // 설정 단추판은 마우스를 올렸을 때만 그려진다
            let g = Rec::default();
            paint_rail(&g, &t, &RailScene { geom: &m, spaces: &spaces, current: 1, hover: RailHover::Settings, drop: None });
            let drawn: Vec<R> = g.fills.borrow().iter().map(|(r, _)| *r).collect();
            assert_eq!(drawn.len(), 5, "{side:?}: three spaces, add, settings");
            let expect = [RailHover::Space(0), RailHover::Space(1), RailHover::Space(2), RailHover::Add, RailHover::Settings];
            let (mut x, mut seen) = (m.rect.l + 0.5, [false; 5]);
            while x < m.rect.r {
                let mut y = m.rect.t + 0.5;
                while y < m.rect.b {
                    match drawn.iter().position(|r| r.contains(x, y)) {
                        Some(k) => {
                            assert_eq!(m.hit(x, y), expect[k], "{side:?} at {x},{y}");
                            seen[k] = true;
                        }
                        None => assert_eq!(m.hit(x, y), RailHover::None, "{side:?} at {x},{y}"),
                    }
                    y += 3.0;
                }
                x += 3.0;
            }
            assert_eq!(seen, [true; 5], "{side:?}");
        }
    }
}
