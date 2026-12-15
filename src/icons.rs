//! 사카두가 그린 아이콘 (docs/design-rules.md 5장).
//! 아이콘은 16 × 16 판 위의 SVG 경로 글이다. 여기서 선·곡선 목록으로 읽고, 그리는 쪽(Windows는 gfx.rs의 Direct2D)이
//! 그 목록으로 도형을 만들어 화면 배율에 맞춰 그린다. 선 굵기는 크기와 상관없이 `STROKE`.
//!
//! 아이콘 번호는 예전 아이콘 글꼴(Segoe Fluent Icons)의 번호(`ui::glyph::G_*`)를 그대로 이름으로 쓴다.
//! 표에 없는 번호는 그리는 쪽이 글꼴로 그린다 (세트를 다 옮기기 전까지).

/// 아이콘 판의 크기 (경로 좌표의 단위)
pub const VIEW: f32 = 16.0;
/// 선 굵기 (DIP). 작게 그려도 같은 굵기
pub const STROKE: f32 = 1.5;

/// 경로 하나를 어떻게 칠하는지
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paint {
    /// 선만 (둥근 끝·둥근 이음)
    Stroke,
    /// 안을 칠하고 같은 선도 긋는다: 켜진 아이콘이 선만 그린 것과 같은 크기로 보이게
    FillStroke,
    /// 안만 칠한다 (점처럼 선이 없는 작은 모양)
    Fill,
}

/// 아이콘 하나: 칠하는 방법과 SVG 경로 글의 짝들
pub struct Icon {
    pub code: u16,
    pub name: &'static str,
    pub paths: &'static [(Paint, &'static str)],
}

use crate::ui::glyph::*;

/// 아이콘 표. 번호가 같으면 앞의 것을 쓴다
pub static ICONS: &[Icon] = &[
    Icon { code: G_BOOKMARK, name: "bookmark", paths: &[(Paint::Stroke, BOOKMARK)] },
    Icon { code: G_BOOKMARK_FILL, name: "bookmark-fill", paths: &[(Paint::FillStroke, BOOKMARK)] },
];

/// 책갈피: 세로로 긴 띠, 아래가 V로 파였다
const BOOKMARK: &str = "M4.75 2.25h6.5a1 1 0 0 1 1 1v10.5L8 10.5l-4.25 3.25V3.25a1 1 0 0 1 1-1z";

/// 그 번호의 사카두 아이콘. 없으면 None (그리는 쪽이 글꼴로 그린다)
pub fn icon(code: u16) -> Option<&'static Icon> {
    ICONS.iter().find(|i| i.code == code)
}

/// 판 위의 점
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

/// 경로 조각. 곡선은 모두 3차 베지어로 바꿔 둔다 (2차 곡선, 원호 포함)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seg {
    Move(Pt),
    Line(Pt),
    Cubic(Pt, Pt, Pt),
    Close,
}

/// SVG 경로 글(`d`)을 조각 목록으로 읽는다. 명령 M L H V C S Q T A Z (소문자는 상대 좌표).
/// 읽을 수 없는 글이면 몇 번째 글자에서 막혔는지 알린다
pub fn parse(d: &str) -> Result<Vec<Seg>, String> {
    let mut p = Parser { s: d.as_bytes(), i: 0 };
    let mut out = Vec::new();
    let (mut cur, mut start) = (Pt { x: 0.0, y: 0.0 }, Pt { x: 0.0, y: 0.0 });
    // 바로 앞 곡선의 두 번째 조절점 (S, T가 거울로 비춘다)
    let (mut last_c, mut last_q): (Option<Pt>, Option<Pt>) = (None, None);
    let mut cmd = 0u8;
    loop {
        p.skip_sep();
        let Some(&b) = p.s.get(p.i) else { break };
        if b.is_ascii_alphabetic() {
            cmd = b;
            p.i += 1;
        } else if cmd == 0 {
            return Err(format!("{}: 명령이 없다", p.i));
        } else if cmd == b'M' || cmd == b'm' {
            // M 뒤에 이어지는 좌표 쌍은 L로 읽는다
            cmd = if cmd == b'M' { b'L' } else { b'l' };
        } else if cmd == b'Z' || cmd == b'z' {
            return Err(format!("{}: Z 뒤에 숫자", p.i));
        }
        let rel = cmd.is_ascii_lowercase();
        let at = |p: &mut Parser, base: Pt| -> Result<Pt, String> {
            let (x, y) = (p.num()?, p.num()?);
            Ok(if rel { Pt { x: base.x + x, y: base.y + y } } else { Pt { x, y } })
        };
        let (mut c2, mut q1) = (None, None);
        match cmd.to_ascii_uppercase() {
            b'M' => {
                cur = at(&mut p, cur)?;
                start = cur;
                out.push(Seg::Move(cur));
            }
            b'L' => {
                cur = at(&mut p, cur)?;
                out.push(Seg::Line(cur));
            }
            b'H' => {
                let x = p.num()?;
                cur.x = if rel { cur.x + x } else { x };
                out.push(Seg::Line(cur));
            }
            b'V' => {
                let y = p.num()?;
                cur.y = if rel { cur.y + y } else { y };
                out.push(Seg::Line(cur));
            }
            b'C' | b'S' => {
                let a = if cmd.to_ascii_uppercase() == b'C' {
                    at(&mut p, cur)?
                } else {
                    last_c.map_or(cur, |l| Pt { x: 2.0 * cur.x - l.x, y: 2.0 * cur.y - l.y })
                };
                let b2 = at(&mut p, cur)?;
                let e = at(&mut p, cur)?;
                out.push(Seg::Cubic(a, b2, e));
                c2 = Some(b2);
                cur = e;
            }
            b'Q' | b'T' => {
                let q = if cmd.to_ascii_uppercase() == b'Q' {
                    at(&mut p, cur)?
                } else {
                    last_q.map_or(cur, |l| Pt { x: 2.0 * cur.x - l.x, y: 2.0 * cur.y - l.y })
                };
                let e = at(&mut p, cur)?;
                out.push(quad(cur, q, e));
                q1 = Some(q);
                cur = e;
            }
            b'A' => {
                let (rx, ry, rot) = (p.num()?, p.num()?, p.num()?);
                let (large, sweep) = (p.flag()?, p.flag()?);
                let e = at(&mut p, cur)?;
                arc(&mut out, cur, rx, ry, rot, large, sweep, e);
                cur = e;
            }
            b'Z' => {
                out.push(Seg::Close);
                cur = start;
            }
            _ => return Err(format!("{}: 모르는 명령 {}", p.i - 1, cmd as char)),
        }
        last_c = c2;
        last_q = q1;
    }
    match out.first() {
        None => Err("비어 있다".into()),
        Some(Seg::Move(_)) => Ok(out),
        Some(_) => Err("M으로 시작하지 않는다".into()),
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn skip_sep(&mut self) {
        while let Some(&b) = self.s.get(self.i) {
            if b == b',' || b.is_ascii_whitespace() {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    /// 숫자 하나: 부호, 소수점, 지수. "1.5.5"는 1.5와 .5 둘이다 (SVG 규칙)
    fn num(&mut self) -> Result<f32, String> {
        self.skip_sep();
        let from = self.i;
        let s = self.s;
        let mut j = self.i;
        if matches!(s.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let mut dot = false;
        let mut digits = false;
        while let Some(&b) = s.get(j) {
            if b.is_ascii_digit() {
                digits = true;
            } else if b == b'.' && !dot {
                dot = true;
            } else {
                break;
            }
            j += 1;
        }
        if digits && matches!(s.get(j), Some(b'e' | b'E')) {
            let mut k = j + 1;
            if matches!(s.get(k), Some(b'+' | b'-')) {
                k += 1;
            }
            if s.get(k).is_some_and(u8::is_ascii_digit) {
                while s.get(k).is_some_and(u8::is_ascii_digit) {
                    k += 1;
                }
                j = k;
            }
        }
        if !digits {
            return Err(format!("{from}: 숫자가 있어야 한다"));
        }
        self.i = j;
        std::str::from_utf8(&s[from..j]).ok().and_then(|t| t.parse().ok()).ok_or_else(|| format!("{from}: 숫자를 읽지 못했다"))
    }

    /// 원호의 0/1 깃발 (붙여 써도 된다: "a1 1 0 01 1 1")
    fn flag(&mut self) -> Result<bool, String> {
        self.skip_sep();
        let r = match self.s.get(self.i) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(format!("{}: 0이나 1이어야 한다", self.i)),
        };
        self.i += 1;
        Ok(r)
    }
}

/// 2차 곡선을 같은 모양의 3차 곡선으로
fn quad(p0: Pt, q: Pt, e: Pt) -> Seg {
    let k = 2.0 / 3.0;
    Seg::Cubic(Pt { x: p0.x + k * (q.x - p0.x), y: p0.y + k * (q.y - p0.y) }, Pt { x: e.x + k * (q.x - e.x), y: e.y + k * (q.y - e.y) }, e)
}

/// SVG 원호(끝점 표기)를 90도 이하 조각의 3차 곡선들로 (SVG 1.1 부록 F.6의 계산)
#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<Seg>, p0: Pt, rx: f32, ry: f32, rot_deg: f32, large: bool, sweep: bool, p1: Pt) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || (p0.x == p1.x && p0.y == p1.y) {
        if p0 != p1 {
            out.push(Seg::Line(p1));
        }
        return;
    }
    let (sin, cos) = rot_deg.to_radians().sin_cos();
    // 1. 회전을 푼 좌표계에서 두 끝점의 가운데로부터의 거리
    let (dx, dy) = ((p0.x - p1.x) / 2.0, (p0.y - p1.y) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    // 반지름이 모자라면 키운다
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let k = lambda.sqrt();
        rx *= k;
        ry *= k;
    }
    // 2. 중심
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = if den == 0.0 { 0.0 } else { (num / den).sqrt() };
    if large == sweep {
        co = -co;
    }
    let (cx1, cy1) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (cos * cx1 - sin * cy1 + (p0.x + p1.x) / 2.0, sin * cx1 + cos * cy1 + (p0.y + p1.y) / 2.0);
    // 3. 시작 각과 쓸어 가는 각
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_nan() { 0.0 } else { a }
    };
    let (ux, uy) = ((x1 - cx1) / rx, (y1 - cy1) / ry);
    let (vx, vy) = ((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let theta = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    // 4. 90도 이하 조각마다 3차 곡선 하나
    // 꼭 90도인 조각이 부동소수 오차로 둘로 나뉘지 않게 조금 덜어 센다
    let n = (delta.abs() / std::f32::consts::FRAC_PI_2 - 1e-4).ceil().max(1.0) as usize;
    let step = delta / n as f32;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |a: f32| {
        let (s, c) = a.sin_cos();
        let (x, y) = (rx * c, ry * s);
        Pt { x: cx + cos * x - sin * y, y: cy + sin * x + cos * y }
    };
    let tangent = |a: f32| {
        let (s, c) = a.sin_cos();
        let (x, y) = (-rx * s, ry * c);
        (cos * x - sin * y, sin * x + cos * y)
    };
    let mut a0 = theta;
    for i in 0..n {
        let a1 = a0 + step;
        let (s0, s1) = (at(a0), if i + 1 == n { p1 } else { at(a1) });
        let (d0, d1) = (tangent(a0), tangent(a1));
        out.push(Seg::Cubic(Pt { x: s0.x + t * d0.0, y: s0.y + t * d0.1 }, Pt { x: s1.x - t * d1.0, y: s1.y - t * d1.1 }, s1));
        a0 = a1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> Pt {
        Pt { x, y }
    }

    fn near(a: Pt, b: Pt) -> bool {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3
    }

    fn end(s: &Seg) -> Option<Pt> {
        match *s {
            Seg::Move(p) | Seg::Line(p) | Seg::Cubic(_, _, p) => Some(p),
            Seg::Close => None,
        }
    }

    #[test]
    fn reads_lines_absolute_and_relative() {
        let s = parse("M1 2L3 4l1-1H10h-2V7v1z").unwrap();
        assert_eq!(
            s,
            vec![
                Seg::Move(pt(1.0, 2.0)),
                Seg::Line(pt(3.0, 4.0)),
                Seg::Line(pt(4.0, 3.0)),
                Seg::Line(pt(10.0, 3.0)),
                Seg::Line(pt(8.0, 3.0)),
                Seg::Line(pt(8.0, 7.0)),
                Seg::Line(pt(8.0, 8.0)),
                Seg::Close,
            ]
        );
    }

    #[test]
    fn extra_pairs_after_move_are_lines() {
        assert_eq!(parse("m1 1 2 0 0 2").unwrap(), vec![Seg::Move(pt(1.0, 1.0)), Seg::Line(pt(3.0, 1.0)), Seg::Line(pt(3.0, 3.0))]);
    }

    #[test]
    fn reads_packed_numbers() {
        // 부호와 두 번째 소수점이 숫자를 가른다, 지수도 읽는다
        assert_eq!(parse("M.5.5-1-1L1e1,2E-1").unwrap(), vec![Seg::Move(pt(0.5, 0.5)), Seg::Line(pt(-1.0, -1.0)), Seg::Line(pt(10.0, 0.2))]);
    }

    #[test]
    fn subpath_after_close_starts_from_its_start() {
        let s = parse("M2 2h4zm1 1h1").unwrap();
        assert_eq!(s[3], Seg::Move(pt(3.0, 3.0)));
        assert_eq!(s[4], Seg::Line(pt(4.0, 3.0)));
    }

    #[test]
    fn smooth_curves_mirror_the_last_control_point() {
        let s = parse("M0 0C0 1 1 2 2 2S4 3 4 4").unwrap();
        assert_eq!(s[2], Seg::Cubic(pt(3.0, 2.0), pt(4.0, 3.0), pt(4.0, 4.0)));
        // 앞이 곡선이 아니면 S의 첫 조절점은 지금 점
        let s = parse("M0 0L1 1S2 2 3 3").unwrap();
        assert_eq!(s[2], Seg::Cubic(pt(1.0, 1.0), pt(2.0, 2.0), pt(3.0, 3.0)));
    }

    #[test]
    fn quadratics_become_cubics() {
        let s = parse("M0 0Q3 3 6 0T12 0").unwrap();
        assert_eq!(s[1], Seg::Cubic(pt(2.0, 2.0), pt(4.0, 2.0), pt(6.0, 0.0)));
        // T는 앞 조절점(3,3)을 (6,0)에 비춘 (9,-3)
        assert_eq!(s[2], Seg::Cubic(pt(8.0, -2.0), pt(10.0, -2.0), pt(12.0, 0.0)));
    }

    #[test]
    fn half_circle_arc_passes_through_the_far_point() {
        // (0,8)에서 (16,8)까지 반지름 8, 시계 방향(sweep=1, y가 아래로): 위쪽 (8,0)을 지난다
        let s = parse("M0 8A8 8 0 0 1 16 8").unwrap();
        assert_eq!(s.len(), 3, "반원은 90도 조각 둘");
        assert!(near(end(&s[1]).unwrap(), pt(8.0, 0.0)), "{:?}", s[1]);
        assert!(near(end(&s[2]).unwrap(), pt(16.0, 8.0)));
        // 반대 방향이면 아래쪽 (8,16)을 지난다
        let s = parse("M0 8A8 8 0 0 0 16 8").unwrap();
        assert!(near(end(&s[1]).unwrap(), pt(8.0, 16.0)));
    }

    #[test]
    fn small_arc_ends_exactly_at_its_end_point() {
        let s = parse("M4.75 2.25a1 1 0 0 0-1 1").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(end(&s[1]), Some(pt(3.75, 3.25)));
        // 사분원의 조절점은 반지름 × 0.5523 떨어진다
        if let Seg::Cubic(a, b, _) = s[1] {
            assert!(near(a, pt(4.75 - 0.5523, 2.25)), "{a:?}");
            assert!(near(b, pt(3.75, 3.25 - 0.5523)), "{b:?}");
        }
    }

    #[test]
    fn arc_with_too_small_radius_is_scaled_up() {
        // 반지름 1로는 (0,0)~(4,0)을 이을 수 없다: 반지름 2의 반원이 된다
        let s = parse("M0 0A1 1 0 0 1 4 0").unwrap();
        assert!(near(end(&s[1]).unwrap(), pt(2.0, -2.0)), "{:?}", s[1]);
    }

    #[test]
    fn arc_flags_can_be_packed() {
        assert_eq!(parse("M0 0a1 1 0 01 2 0").unwrap().len(), 3);
    }

    #[test]
    fn rejects_broken_paths() {
        assert!(parse("").is_err());
        assert!(parse("L1 1").is_err());
        assert!(parse("1 1").is_err());
        assert!(parse("M1").is_err());
        assert!(parse("M1 1X2").is_err());
        assert!(parse("M0 0A1 1 0 2 0 1 1").is_err());
        assert!(parse("M0 0Z1").is_err());
    }

    /// 표의 모든 아이콘이 읽히고, 판(16 × 16) 안에서 선 굵기의 절반 이상 안쪽에 있다 (선이 잘리지 않게)
    #[test]
    fn every_icon_parses_and_fits_its_board() {
        let half = STROKE / 2.0;
        for i in ICONS {
            assert!(!i.paths.is_empty(), "{}", i.name);
            for (_, d) in i.paths {
                let segs = parse(d).unwrap_or_else(|e| panic!("{}: {e}", i.name));
                for s in &segs {
                    let pts: Vec<Pt> = match *s {
                        Seg::Move(p) | Seg::Line(p) => vec![p],
                        Seg::Cubic(a, b, p) => vec![a, b, p],
                        Seg::Close => vec![],
                    };
                    for p in pts {
                        assert!(p.x >= half && p.x <= VIEW - half && p.y >= half && p.y <= VIEW - half, "{}: {p:?} 판 밖", i.name);
                    }
                }
            }
        }
    }

    #[test]
    fn codes_and_names_are_unique() {
        for (n, a) in ICONS.iter().enumerate() {
            for b in &ICONS[n + 1..] {
                assert!(a.code != b.code, "번호 겹침: {} {}", a.name, b.name);
                assert!(a.name != b.name, "이름 겹침: {}", a.name);
            }
        }
    }
}
