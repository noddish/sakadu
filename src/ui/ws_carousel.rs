//! 작업 공간 회전판 (#181 PR ③-2): 사이드바 맨 위에 지금 공간 타일(40)을 가운데 두고 양옆으로 30·24 타일을 늘어놓는다.
//! 옆 타일은 겹치지 않고 옅어지지 않는다 (무엇인지 알아보게). 아래에 공간 이름(누르면 바꾸기 판)과 몇 번째인지 보이는 점, 양 끝에 ‹ › 단추.
//! 여기에는 자리 계산과 그리기만 있다. 누르면 무엇을 할지, 미끄러지는 시간은 각 앱이 정한다 (Windows: app/ws_carousel.rs)

use super::glyph::*;
use super::rail::RailSpace;
use super::*;
use crate::palette::{ink_on, mix};

/// 타일 한 변: 가운데, 첫째 옆, 둘째 옆
pub const TILE: [f32; 3] = [40.0, 30.0, 24.0];
/// 한쪽에 놓는 옆 타일의 최대 수
const SIDE_MAX: usize = 2;
/// 타일 사이 간격
const TILE_GAP: f32 = SP_S;
/// 타일 모서리: 레일 아이콘(32에 10)과 같은 비율
pub const TILE_R: [f32; 3] = [12.0, 9.0, 8.0];
/// ‹ › 단추 한 변
pub const ARROW: f32 = 20.0;
/// 이름 줄 높이
const NAME_H: f32 = 22.0;
/// 이름 뒤 꺾쇠 자리 (누르면 바꾸기 판이 뜬다는 표시)
const CHEVRON_W: f32 = 12.0;
/// 점 지름과 점 사이 거리
const DOT: f32 = 4.0;
const DOT_PITCH: f32 = 9.0;
/// 회전판 전체 높이: 위 여백, 타일 줄, 이름 줄, 점 줄, 아래 여백
pub const CAROUSEL_H: f32 = SP_S + TILE[0] + SP_XS + NAME_H + SP_XS + DOT + SP_S;

/// 회전판의 자리. 그리기·누르기·이름 입력 상자가 이 값 하나를 쓴다
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarouselGeom {
    /// 보이는 타일 (공간 번호, 자리). 바깥 것부터 가운데 것 차례 (가운데가 맨 위에 그려진다)
    pub tiles: Vec<(usize, R)>,
    /// 타일이 놓이는 띠: 이 밖으로 나간 타일은 잘라 그린다 (미끄러지는 동안)
    pub band: R,
    /// ‹ › 단추 (공간이 하나면 없다)
    pub prev: Option<R>,
    pub next: Option<R>,
    /// 누를 수 있는 이름 단추 전체 (이름과 꺾쇠)
    pub name_button: R,
    /// 이름 글자 자리
    pub name: R,
    pub chevron: R,
    /// 점 (공간 번호 차례). 공간이 하나거나 자리가 모자라면 비어 있다
    pub dots: Vec<R>,
}

/// 눌린 곳
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarouselHit {
    /// 타일 (공간 번호)
    Tile(usize),
    Prev,
    Next,
    Name,
}

impl CarouselGeom {
    pub fn hit(&self, x: f32, y: f32) -> Option<CarouselHit> {
        if self.prev.is_some_and(|r| r.contains(x, y)) {
            return Some(CarouselHit::Prev);
        }
        if self.next.is_some_and(|r| r.contains(x, y)) {
            return Some(CarouselHit::Next);
        }
        if self.name_button.contains(x, y) {
            return Some(CarouselHit::Name);
        }
        // 가운데 것이 위에 그려지므로 뒤에서부터 찾는다
        self.tiles.iter().rev().find(|(_, r)| self.band.contains(x, y) && r.contains(x, y)).map(|(i, _)| CarouselHit::Tile(*i))
    }
}

/// 가운데에서 몇 칸 떨어졌는지(d, 소수도 된다)에 따른 타일 한 변: 0이면 40, 1이면 30, 2부터 24. 사이는 이어서
fn tile_size(d: f32) -> f32 {
    let a = d.abs();
    if a >= 2.0 {
        TILE[2]
    } else if a >= 1.0 {
        TILE[1] + (TILE[2] - TILE[1]) * (a - 1.0)
    } else {
        TILE[0] + (TILE[1] - TILE[0]) * a
    }
}

/// 가운데 타일의 가운데에서 d칸 떨어진 타일의 가운데까지 거리 (양수: 오른쪽). 타일 끼리 TILE_GAP만큼 떨어진다
fn tile_offset(d: f32) -> f32 {
    // 정수 칸의 거리: 1칸 = 20+8+15, 2칸 = 그 + 15+8+12, 그 뒤로는 24 타일 하나씩
    let step = |k: usize| -> f32 {
        let size = |j: usize| TILE[j.min(2)];
        (1..=k).map(|j| size(j - 1) / 2.0 + TILE_GAP + size(j) / 2.0).sum()
    };
    let a = d.abs();
    let k = a.floor() as usize;
    let frac = a - k as f32;
    let at = step(k) + (step(k + 1) - step(k)) * frac;
    at * d.signum()
}

/// 지금 공간에서 i번 공간까지 몇 칸인가: 오른쪽(+)에 반을 올림, 왼쪽(-)에 반을 내림해서 나눈다 (n=2면 다른 하나는 오른쪽)
pub fn ring_offset(i: usize, current: usize, n: usize) -> i64 {
    if n == 0 {
        return 0;
    }
    let off = ((i as i64 - current as i64) % n as i64 + n as i64) % n as i64;
    if off * 2 > n as i64 { off - n as i64 } else { off }
}

/// 이름 줄 (머리 자리 너비 전체): 앱은 이 줄 오른쪽 끝에 고정 핀을 둔다
pub fn carousel_name_row(area: R) -> R {
    let t = area.t + SP_S + TILE[0] + SP_XS;
    R::new(area.l, t, area.r, t + NAME_H)
}

/// 한쪽에 몇 개의 옆 타일이 들어가는가: half는 띠 가운데에서 띠 끝까지의 거리
fn side_fit(half: f32) -> usize {
    (0..=SIDE_MAX).rev().find(|&k| k == 0 || tile_offset(k as f32) + TILE[k.min(2)] / 2.0 <= half).unwrap_or(0)
}

/// area: 사이드바 패널의 머리 자리 (넓이는 패널 너비, 높이는 CAROUSEL_H), n: 공간 수, current: 지금 공간,
/// shift: 미끄러지는 중이면 0이 아닌 값 (바로 전 모습에서 남은 거리. 오른쪽 공간으로 바꿨으면 1에서 0으로 줄어든다),
/// name_w: 이름 글자의 폭, reserve: 이름 줄 오른쪽 끝에 앱이 두는 단추(고정 핀)의 자리 폭. 이름이 가운데에 오도록 왼쪽도 같이 비운다
pub fn carousel_geom(area: R, n: usize, current: usize, shift: f32, name_w: f32, reserve: f32) -> CarouselGeom {
    let cx = area.cx();
    let row_t = area.t + SP_S;
    let row = R::new(area.l, row_t, area.r, row_t + TILE[0]);
    let (prev, next) = if n > 1 {
        let t = row.cy() - ARROW / 2.0;
        (Some(R::new(area.l + SP_S, t, area.l + SP_S + ARROW, t + ARROW)), Some(R::new(area.r - SP_S - ARROW, t, area.r - SP_S, t + ARROW)))
    } else {
        (None, None)
    };
    // 띠: ‹ › 사이. 가운데를 두고 좌우로 같은 너비
    let inner = prev.map_or(area.l + SP_S, |p| p.r + SP_XS);
    let half = (cx - inner).max(TILE[0] / 2.0);
    let fit = side_fit(half);
    let right = (n.saturating_sub(1)).div_ceil(2).min(fit);
    let left = (n.saturating_sub(1) / 2).min(fit);
    // 띠는 멈춰 있을 때 보이는 타일 끝까지: 미끄러지며 들어오는 타일이 처음에는 보이지 않다가 띠 끝에서 나타난다
    let edge = |k: usize| tile_offset(k as f32) + TILE[k.min(2)] / 2.0;
    let band = R::new(cx - edge(left), row.t, cx + edge(right), row.b);
    let mut tiles: Vec<(f32, usize, R)> = Vec::new();
    // 멈춰 있을 때 보이는 칸 밖은 두지 않는다. 미끄러지는 동안 한 칸 더 바깥까지 두고 띠에서 자른다
    let (lo, hi) = (-(left as f32), right as f32);
    let slack = if shift != 0.0 { 1.0 } else { 0.0 };
    // 미끄러지는 동안에는 한 바퀴 앞뒤의 자리도 본다: 한쪽 끝에서 빠져나가는 공간이 반대쪽 끝으로 들어오기도 한다 (공간이 다섯이면 모두 보이니까)
    let laps: &[i64] = if shift != 0.0 && n > 1 { &[-1, 0, 1] } else { &[0] };
    for i in 0..n {
        for lap in laps {
            let d = (ring_offset(i, current, n) + lap * n as i64) as f32 + shift;
            if d < lo - slack - 0.001 || d > hi + slack + 0.001 {
                continue;
            }
            let s = tile_size(d);
            let x = cx + tile_offset(d);
            let r = R::new(x - s / 2.0, row.cy() - s / 2.0, x + s / 2.0, row.cy() + s / 2.0);
            tiles.push((d.abs(), i, r));
        }
    }
    tiles.sort_by(|a, b| b.0.total_cmp(&a.0));
    // 이름 줄: 가운데 정렬. 오른쪽 단추 자리를 왼쪽에도 비워 둔다
    let name_t = carousel_name_row(area).t;
    let room = (area.w() / 2.0 - SP_S - reserve).max(0.0);
    let want = name_w.ceil() + SP_XS + CHEVRON_W;
    let w = want.min(room * 2.0);
    let button = R::new(cx - w / 2.0 - SP_XS, name_t, cx + w / 2.0 + SP_XS, name_t + NAME_H);
    let chevron = R::new(button.r - SP_XS - CHEVRON_W, name_t, button.r - SP_XS, name_t + NAME_H);
    let name = R::new(button.l + SP_XS, name_t, (chevron.l - SP_XS).max(button.l + SP_XS), name_t + NAME_H);
    // 점: 이름 줄 아래 가운데. 띠보다 넓으면 두지 않는다
    let dots_w = n as f32 * DOT_PITCH - (DOT_PITCH - DOT);
    let dot_t = button.b + SP_XS;
    let dots = if n > 1 && dots_w <= area.w() - 2.0 * SP_L {
        let l = cx - dots_w / 2.0;
        (0..n).map(|i| {
            let x = l + i as f32 * DOT_PITCH;
            R::new(x, dot_t, x + DOT, dot_t + DOT)
        }).collect()
    } else {
        Vec::new()
    };
    CarouselGeom { tiles: tiles.into_iter().map(|(_, i, r)| (i, r)).collect(), band, prev, next, name_button: button, name, chevron, dots }
}

/// 타일 안에서 사용자가 고른 그림이 놓이는 곳 (그림은 앱이 그린다)
pub fn carousel_image_rect(tile: R) -> R {
    let k = (tile.w() / 8.0).round();
    tile.inset(k, k)
}

/// 그리는 데 필요한 것
pub struct CarouselScene<'a> {
    pub geom: &'a CarouselGeom,
    /// 모든 공간 (번호는 geom.tiles의 공간 번호)
    pub spaces: &'a [RailSpace],
    pub current: usize,
    pub name: &'a str,
    pub hover: Option<CarouselHit>,
    /// 파일을 끌어 올려 둔 공간 (놓으면 그 공간에 고정된다)
    pub drop: Option<usize>,
    /// 이름을 고치는 중: 이름과 꺾쇠를 그리지 않는다 (그 자리에 입력 상자가 온다)
    pub renaming: bool,
}

pub fn paint_carousel(g: &impl Canvas, t: &Theme, s: &CarouselScene) {
    let m = s.geom;
    g.clip(m.band);
    for (i, r) in &m.tiles {
        paint_tile(g, t, s, *i, *r);
    }
    g.unclip();
    let arrow = |r: Option<R>, glyph: u16, hit: CarouselHit| {
        let Some(r) = r else { return };
        let hovered = s.hover == Some(hit);
        if hovered {
            g.fill_round(r, R_SIDE_ROW, hover_fill(t));
        }
        g.glyph_sized(glyph, r, 12.0, if hovered { t.text } else { t.dim });
    };
    arrow(m.prev, G_CHEVRON_LEFT, CarouselHit::Prev);
    arrow(m.next, G_CHEVRON, CarouselHit::Next);
    if !s.renaming {
        let hovered = s.hover == Some(CarouselHit::Name);
        if hovered {
            g.fill_round(m.name_button, R_SIDE_ROW, hover_fill(t));
        }
        g.text(s.name, m.name, Font::Strong, t.text);
        g.glyph_sized(G_CHEVRON_DOWN, m.chevron, 10.0, if hovered { t.text } else { t.dim });
    }
    for (i, r) in m.dots.iter().enumerate() {
        // 지금 공간의 점은 공간 색 (고대비는 강조 색: 다른 점의 회색 글자 색과 다른 빛으로 알아보게)
        let c = match (i == s.current, t.high_contrast) {
            (true, true) => t.accent,
            (true, false) => s.spaces.get(i).map_or(t.text, |sp| sp.color),
            (false, _) => t.faint,
        };
        g.fill_round(*r, DOT / 2.0, c);
    }
}

/// 타일 하나: 가운데(지금 공간)는 공간 색으로 채우고, 옆은 창 바탕에 공간 색을 옅게 섞은 면에 공간 색 그림 (레일과 같은 말)
fn paint_tile(g: &impl Canvas, t: &Theme, s: &CarouselScene, i: usize, r: R) {
    let Some(space) = s.spaces.get(i) else { return };
    let radius = TILE_R[if r.w() >= TILE[0] - 0.5 { 0 } else if r.w() >= TILE[1] - 0.5 { 1 } else { 2 }];
    // 그림은 타일의 반 (40에 20, 30에 15→16, 24에 12)
    let icon = (r.w() / 2.0 / 2.0).round() * 2.0;
    let glyph = |ink: Color| match space.glyph {
        Some(code) if !space.custom => g.glyph_sized(code, r, icon, ink),
        _ if !space.custom => draw_layout_icon(g, r.inset(r.w() / 4.0, r.w() / 4.0), space.layout, ink),
        _ => {}
    };
    let hovered = s.hover == Some(CarouselHit::Tile(i));
    // 가운데 모습의 정도: 40이면 1, 30 이하면 0. 미끄러지는 동안 가운데로 오는 타일이 크기와 함께 차츰 지금 공간의 모습이 된다
    let center = ((r.w() - TILE[1]) / (TILE[0] - TILE[1])).clamp(0.0, 1.0);
    if t.high_contrast {
        if center >= 0.5 {
            g.fill_round(r, radius, t.accent);
        } else {
            g.stroke_round(r.inset(0.5, 0.5), radius, if hovered { t.focus } else { t.border }, 1.0);
        }
        glyph(if center >= 0.5 { t.sel_text } else { t.text });
    } else {
        let side_fill = mix(t.window, space.color, if hovered { 0.30 } else { 0.18 });
        let side_ink = mix(space.color, t.text, if t.dark { 0.0 } else { 0.15 });
        // 멈춰 있을 때는 섞지 않은 색 그대로 (가운데는 공간 색, 옆은 옅은 면)
        let blend = |a: Color, b: Color| if center >= 1.0 { b } else if center <= 0.0 { a } else { mix(a, b, center) };
        g.fill_round(r, radius, blend(side_fill, space.color));
        // 그림 색은 섞지 않고 반을 넘으면 바꾼다: 섞으면 중간에 면과 그림 색이 비슷해져 그림이 흐려진다
        glyph(if center >= 0.5 { ink_on(space.color) } else { side_ink });
    }
    if s.drop == Some(i) {
        g.stroke_round(r.inset(-2.25, -2.25), radius + 2.0, t.accent, 1.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::test_canvas::Rec;

    /// 사이드바 너비 w의 머리 자리
    fn area(w: f32) -> R {
        R::new(0.0, 60.0, w, 60.0 + CAROUSEL_H)
    }

    fn sizes(m: &CarouselGeom) -> Vec<(usize, f32)> {
        let mut v: Vec<(usize, R)> = m.tiles.clone();
        v.sort_by(|a, b| a.1.l.total_cmp(&b.1.l));
        v.into_iter().map(|(i, r)| (i, r.w())).collect()
    }

    #[test]
    fn offsets_split_the_ring_with_the_extra_one_on_the_right() {
        let offs = |n: usize, c: usize| (0..n).map(|i| ring_offset(i, c, n)).collect::<Vec<_>>();
        assert_eq!(offs(1, 0), [0]);
        assert_eq!(offs(2, 0), [0, 1]);
        assert_eq!(offs(2, 1), [1, 0]);
        assert_eq!(offs(4, 0), [0, 1, 2, -1]);
        assert_eq!(offs(5, 1), [-1, 0, 1, 2, -2]);
    }

    /// 넉넉한 사이드바, 공간 다섯: 24·30·40·30·24가 겹치지 않고 가운데에 지금 공간. 가운데 타일이 맨 나중(위)에 그려진다
    #[test]
    fn five_spaces_sit_side_by_side_without_overlap() {
        let a = area(280.0);
        let m = carousel_geom(a, 5, 2, 0.0, 60.0, 28.0);
        assert_eq!(sizes(&m), [(0, 24.0), (1, 30.0), (2, 40.0), (3, 30.0), (4, 24.0)]);
        let mut rs: Vec<R> = m.tiles.iter().map(|(_, r)| *r).collect();
        rs.sort_by(|a, b| a.l.total_cmp(&b.l));
        assert!(rs.windows(2).all(|w| w[0].r + TILE_GAP <= w[1].l + 0.01), "{rs:?}");
        assert!(rs.iter().all(|r| m.band.l <= r.l && r.r <= m.band.r), "{m:?}");
        assert_eq!(m.tiles.last().map(|t| t.0), Some(2));
        let c = m.tiles.last().unwrap().1;
        assert!((c.cx() - a.cx()).abs() < 0.01 && (c.cy() - m.prev.unwrap().cy()).abs() < 0.01);
        // ‹ ›는 띠 밖, 이름은 타일 아래, 점은 이름 아래이고 모두 머리 자리 안
        assert!(m.prev.unwrap().r <= m.band.l && m.band.r <= m.next.unwrap().l);
        assert!(c.b <= m.name_button.t && m.name_button.b <= m.dots[0].t && m.dots[0].b <= a.b);
        assert_eq!(m.dots.len(), 5);
    }

    /// 좁은 사이드바는 바깥 24 타일부터 뺀다. 공간 수가 적으면 있는 만큼만 (둘이면 다른 하나는 오른쪽, 하나면 ‹ ›·점도 없다)
    #[test]
    fn narrow_panels_and_few_spaces_show_fewer_tiles() {
        let m = carousel_geom(area(200.0), 7, 0, 0.0, 60.0, 28.0);
        assert_eq!(sizes(&m), [(6, 30.0), (0, 40.0), (1, 30.0)]);
        let m = carousel_geom(area(280.0), 2, 1, 0.0, 60.0, 28.0);
        assert_eq!(sizes(&m), [(1, 40.0), (0, 30.0)]);
        let m = carousel_geom(area(280.0), 4, 0, 0.0, 60.0, 28.0);
        assert_eq!(sizes(&m), [(3, 30.0), (0, 40.0), (1, 30.0), (2, 24.0)]);
        let one = carousel_geom(area(280.0), 1, 0, 0.0, 60.0, 28.0);
        assert_eq!((sizes(&one), one.prev, one.next, one.dots.len()), (vec![(0, 40.0)], None, None, 0));
        // 아주 좁아도 가운데 타일은 남는다
        assert_eq!(sizes(&carousel_geom(area(90.0), 5, 0, 0.0, 60.0, 28.0)), [(0, 40.0)]);
    }

    /// 미끄러지는 중: 오른쪽 공간으로 바꾼 직후(shift 1)에는 바로 전 모습 그대로다. 반쯤이면 크기도 자리도 그 사이
    #[test]
    fn sliding_starts_from_the_previous_picture() {
        let a = area(280.0);
        let before = carousel_geom(a, 5, 1, 0.0, 60.0, 28.0);
        let start = carousel_geom(a, 5, 2, 1.0, 60.0, 28.0);
        // 멈춘 모습의 타일마다 같은 공간이 같은 자리·크기로 있다 (왼쪽 끝 공간은 오른쪽 끝으로 들어올 몫도 띠 밖에 따로 있다)
        for (i, r) in &before.tiles {
            assert!(start.tiles.iter().any(|(j, s)| j == i && (r.l - s.l).abs() < 0.01 && (r.w() - s.w()).abs() < 0.01), "{i}: {r:?} {start:?}");
        }
        assert!(start.tiles.iter().all(|(_, s)| s.r <= start.band.l + 0.01 || s.l >= start.band.r - 0.01 || before.tiles.iter().any(|(_, r)| (r.l - s.l).abs() < 0.01)));
        let half = carousel_geom(a, 5, 2, 0.5, 60.0, 28.0);
        let w = half.tiles.iter().find(|t| t.0 == 2).unwrap().1.w();
        assert!(w > TILE[1] && w < TILE[0], "{w}");
        // 다 미끄러지면(shift 0) 한 공간에 타일 하나
        let end = carousel_geom(a, 5, 2, 0.0, 60.0, 28.0);
        assert_eq!(end.tiles.len(), 5);
    }

    /// 누르기: ‹ ›, 이름, 타일 (가운데 것과 옆 것)
    #[test]
    fn hits_find_arrows_name_and_tiles() {
        let m = carousel_geom(area(280.0), 5, 2, 0.0, 60.0, 28.0);
        let p = m.prev.unwrap();
        assert_eq!(m.hit(p.cx(), p.cy()), Some(CarouselHit::Prev));
        let n = m.next.unwrap();
        assert_eq!(m.hit(n.cx(), n.cy()), Some(CarouselHit::Next));
        assert_eq!(m.hit(m.name.cx(), m.name.cy()), Some(CarouselHit::Name));
        for (i, r) in &m.tiles {
            assert_eq!(m.hit(r.cx(), r.cy()), Some(CarouselHit::Tile(*i)));
        }
        assert_eq!(m.hit(1.0, 1.0), None);
    }

    /// 긴 이름은 오른쪽 단추 자리와 그만큼의 왼쪽을 남기고 줄어든다. 짧은 이름은 그 폭만큼 가운데에
    #[test]
    fn the_name_stays_centered_and_clear_of_the_pin() {
        let a = area(240.0);
        let short = carousel_geom(a, 3, 0, 0.0, 40.0, 28.0);
        assert!((short.name_button.cx() - a.cx()).abs() < 0.01 && short.name.w() == 40.0);
        let long = carousel_geom(a, 3, 0, 0.0, 900.0, 28.0);
        assert!(long.name_button.r <= a.r - SP_S - 28.0 + SP_XS + 0.01 && long.name.w() > 0.0, "{long:?}");
        assert!((long.name_button.cx() - a.cx()).abs() < 0.01);
    }

    /// 그리기: 이름과 꺾쇠, 점, 지금 공간 타일을 공간 색으로. 이름을 고치는 중이면 이름을 그리지 않는다
    #[test]
    fn paints_tiles_name_and_dots() {
        let m = carousel_geom(area(280.0), 3, 1, 0.0, 30.0, 28.0);
        let red = Color { r: 0.8, g: 0.2, b: 0.2, a: 1.0 };
        let spaces = [RailSpace { color: red, layout: Layout::One, custom: false, glyph: Some(G_ADD) }; 3];
        let t = crate::palette::Theme::LIGHT;
        let scene = |renaming| CarouselScene { geom: &m, spaces: &spaces, current: 1, name: "업무", hover: None, drop: None, renaming };
        let g = Rec::default();
        paint_carousel(&g, &t, &scene(false));
        assert_eq!(g.texts.borrow().as_slice(), ["업무"]);
        let center = m.tiles.last().unwrap().1;
        assert!(g.rounds.borrow().iter().any(|(r, c)| *r == center && *c == red));
        assert!(g.rounds.borrow().iter().any(|(r, _)| *r == m.dots[1]));
        let g = Rec::default();
        paint_carousel(&g, &t, &scene(true));
        assert!(g.texts.borrow().is_empty());
    }
}
