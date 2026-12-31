//! 시작 화면의 '이런 것도 돼요' 카드: 아직 써 보지 않은 기능을 새 탭 위쪽에서 권하고, 누르면 바로 해 준다.
//! 여기에는 무엇을 어떤 차례로 권할지(Tip, left), 써 봤다는 기록(mark, infer), 카드 안의 자리(parts)와 그림(art)이 있다.
//! 두 앱이 같이 쓴다. 실제로 해 주는 일은 각 앱이 한다 (Windows: app/tips.rs).
//! 기록은 세션의 `tried=`(기능 이름들)에 남고, 끄고 켜는 것은 `tips=`다 (session::Look). 이 PC에만 남는다

use super::{Canvas, hover_fill, seg_on, seg_track};
use crate::draw::{Font, R};
use crate::icons::Paint;
use crate::palette::{R_CTRL, R_ROW, Theme};

/// 권할 기능. 차례가 곧 권하는 차례다
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tip {
    /// 칸 나누기
    Split,
    /// 훑어보기 (Space)
    Look,
    /// 검색
    Find,
    /// 작업 공간
    Space,
    /// 맨 위에 고정
    Top,
    /// 폴더 묶기
    Link,
}

impl Tip {
    pub const ALL: [Tip; 6] = [Tip::Split, Tip::Look, Tip::Find, Tip::Space, Tip::Top, Tip::Link];

    /// 세션에 적는 이름
    pub fn key(self) -> &'static str {
        match self {
            Tip::Split => "split",
            Tip::Look => "look",
            Tip::Find => "find",
            Tip::Space => "space",
            Tip::Top => "top",
            Tip::Link => "link",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tip::Split => "두 폴더 나란히 보기",
            Tip::Look => "열지 않고 크게 보기",
            Tip::Find => "이름만 쳐서 찾기",
            Tip::Space => "지금 화면 저장해 두기",
            Tip::Top => "파일을 맨 위에 두기",
            Tip::Link => "폴더끼리 링크하기",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Tip::Split => "옆으로 끌어서 파일을 옮겨요",
            Tip::Look => "사진과 문서를 바로 확인해요",
            Tip::Find => "어느 폴더에 있든 바로 나와요",
            Tip::Space => "열어 둔 폴더를 통째로 기억해요",
            Tip::Top => "자주 여는 파일이 늘 먼저 보여요",
            Tip::Link => "같은 파일을 여러 폴더에서 봐요",
        }
    }

    /// 카드 그림: 회색 선과 강조 색. 판은 ART_W × ART_H
    pub fn art(self) -> Art {
        use Paint::*;
        match self {
            Tip::Split => Art {
                line: &[(Stroke, "M9 5H33A5 5 0 0 1 38 10V40A5 5 0 0 1 33 45H9A5 5 0 0 1 4 40V10A5 5 0 0 1 9 5Z"), (Stroke, "M51 5H75A5 5 0 0 1 80 10V40A5 5 0 0 1 75 45H51A5 5 0 0 1 46 40V10A5 5 0 0 1 51 5Z")],
                on: &[(FillStroke, "M13 14H27A2 2 0 0 1 29 16V22A2 2 0 0 1 27 24H13A2 2 0 0 1 11 22V16A2 2 0 0 1 13 14Z"), (Stroke, "M31 34H55M49 28L55 34L49 40")],
            },
            Tip::Look => Art {
                line: &[(Stroke, "M9 3H59A5 5 0 0 1 64 8V42A5 5 0 0 1 59 47H9A5 5 0 0 1 4 42V8A5 5 0 0 1 9 3Z"), (Stroke, "M6 42L24 24L36 36L44 29L62 42")],
                on: &[(FillStroke, "M36 18A5 5 0 1 0 46 18A5 5 0 1 0 36 18Z")],
            },
            Tip::Find => Art {
                line: &[(Stroke, "M16 13H68A12 12 0 0 1 68 37H16A12 12 0 0 1 16 13Z"), (Stroke, "M35 25H62")],
                on: &[(Stroke, "M12 24A5 5 0 1 0 22 24A5 5 0 1 0 12 24Z"), (Stroke, "M21 28L25 32")],
            },
            Tip::Space => Art {
                line: &[(Stroke, "M36 8H44A6 6 0 0 1 50 14V22A6 6 0 0 1 44 28H36A6 6 0 0 1 30 22V14A6 6 0 0 1 36 8Z"), (Stroke, "M62 8H70A6 6 0 0 1 76 14V22A6 6 0 0 1 70 28H62A6 6 0 0 1 56 22V14A6 6 0 0 1 62 8Z"), (Stroke, "M6 41H70")],
                on: &[(FillStroke, "M10 8H18A6 6 0 0 1 24 14V22A6 6 0 0 1 18 28H10A6 6 0 0 1 4 22V14A6 6 0 0 1 10 8Z")],
            },
            Tip::Top => Art {
                line: &[(Stroke, "M8 30H68M8 41H68")],
                on: &[(FillStroke, "M8 6H68A4 4 0 0 1 72 10V15A4 4 0 0 1 68 19H8A4 4 0 0 1 4 15V10A4 4 0 0 1 8 6Z")],
            },
            Tip::Link => Art {
                line: &[(Stroke, "M8 12H28A4 4 0 0 1 32 16V32A4 4 0 0 1 28 36H8A4 4 0 0 1 4 32V16A4 4 0 0 1 8 12Z"), (Stroke, "M56 12H76A4 4 0 0 1 80 16V32A4 4 0 0 1 76 36H56A4 4 0 0 1 52 32V16A4 4 0 0 1 56 12Z")],
                on: &[(Stroke, "M24 24H60"), (Fill, "M20 24A4 4 0 1 0 28 24A4 4 0 1 0 20 24Z"), (Fill, "M56 24A4 4 0 1 0 64 24A4 4 0 1 0 56 24Z")],
            },
        }
    }
}

/// 그림 하나: 회색 선(line)과 그 위의 강조 색(on)
#[derive(Clone, Copy)]
pub struct Art {
    pub line: &'static [(Paint, &'static str)],
    pub on: &'static [(Paint, &'static str)],
}

/// 그림 판의 크기 (경로 좌표의 단위이자 100% 크기)와 선 굵기
pub const ART_W: f32 = 84.0;
pub const ART_H: f32 = 50.0;
pub const ART_LINE: f32 = 2.0;

/// 구역 이름과 단추 글자
pub const HEAD: &str = "이런 것도 돼요";
pub const GO: &str = "해 보기";
/// 한 번에 권하는 수
pub const SHOWN: usize = 3;
/// 카드 크기: 이 폭이 안 되면 한 줄에 놓는 수를 줄인다
pub const CARD_MIN_W: f32 = 184.0;
pub const CARD_H: f32 = 164.0;
const PAD: f32 = 12.0;
const GO_H: f32 = 28.0;

/// 아직 써 보지 않은 기능 (권하는 차례대로). tried는 세션의 `tried=`에 적힌 이름들
pub fn left(tried: &[String]) -> impl Iterator<Item = Tip> + '_ {
    Tip::ALL.into_iter().filter(|t| !tried.iter().any(|k| k == t.key()))
}

/// 써 봤다고 적는다. 처음이면 true
pub fn mark(tried: &mut Vec<String>, tip: Tip) -> bool {
    let new = !tried.iter().any(|k| k == tip.key());
    if new {
        tried.push(tip.key().to_string());
    }
    new
}

/// 이미 쓰고 있는 기능 (앱을 켤 때 지금 상태로 안다): 카드가 생기기 전부터 쓰던 사람에게 아는 것을 권하지 않게
#[derive(Clone, Copy, Default, Debug)]
pub struct Using {
    /// 칸을 나눈 작업 공간이 있다
    pub split: bool,
    /// 작업 공간이 둘 이상 있다
    pub spaces: bool,
    /// 맨 위에 고정한 것이 있다
    pub tops: bool,
    /// 만들어 둔 폴더 묶음이 있다
    pub links: bool,
}

/// 이미 쓰고 있는 기능을 써 봤다고 적는다. 바뀌었으면 true
pub fn infer(tried: &mut Vec<String>, u: Using) -> bool {
    let mut changed = false;
    for (on, tip) in [(u.split, Tip::Split), (u.spaces, Tip::Space), (u.tops, Tip::Top), (u.links, Tip::Link)] {
        changed |= on && mark(tried, tip);
    }
    changed
}

/// 폭 w에 나란히 놓는 카드 수 (1~SHOWN)
pub fn columns(w: f32, gap: f32) -> usize {
    (((w + gap) / (CARD_MIN_W + gap)).floor() as usize).clamp(1, SHOWN)
}

/// 카드 안의 자리
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    pub art: R,
    pub title: R,
    pub desc: R,
    /// '해 보기' (카드 어디를 눌러도 같다: 단추는 누를 수 있다는 표시다)
    pub go: R,
}

pub fn parts(card: R) -> Parts {
    let (l, r) = (card.l + PAD, (card.r - PAD).max(card.l + PAD));
    // 그림은 모두 판의 왼쪽 3에서 시작한다: 보이는 왼쪽 끝이 아래 글자와 맞게 그만큼 당긴다
    let art = R::new(l - 3.0, card.t + PAD, l - 3.0 + ART_W.min(r - l), card.t + PAD + ART_H);
    let title = R::new(l, art.b + 8.0, r, art.b + 28.0);
    let desc = R::new(l, title.b, r, title.b + 18.0);
    let go = R::new(l, card.b - PAD - GO_H, r, card.b - PAD);
    Parts { art, title, desc, go }
}

/// 카드 하나. 강조 색은 그림에만 쓰고 단추는 무채색으로 둔다 (한 화면에 강조 색 덩어리가 여럿 생기지 않게)
pub fn paint_card(g: &impl Canvas, t: &Theme, tip: Tip, r: R, hot: bool) {
    g.fill_round(r, R_CTRL, seg_track(t));
    if t.high_contrast {
        g.stroke_round(r.inset(0.5, 0.5), R_CTRL, t.border, 1.0);
    }
    let p = parts(r);
    let art = tip.art();
    g.line_art(art.line, ART_W, p.art, ART_LINE, t.dim);
    g.line_art(art.on, ART_W, p.art, ART_LINE, t.accent);
    g.text(tip.title(), p.title, Font::Strong, t.text);
    g.text(tip.desc(), p.desc, Font::Small, t.dim);
    seg_on(g, p.go, R_ROW, t);
    if hot {
        g.fill_round(p.go, R_ROW, hover_fill(t));
    }
    g.text(GO, p.go, Font::Hint, t.text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tried_features_drop_out_and_the_next_come_in() {
        let mut tried = vec!["later-version".to_string()];
        assert_eq!(left(&tried).collect::<Vec<_>>(), Tip::ALL);
        assert!(mark(&mut tried, Tip::Look));
        assert!(!mark(&mut tried, Tip::Look), "marked once");
        assert_eq!(left(&tried).take(SHOWN).collect::<Vec<_>>(), [Tip::Split, Tip::Find, Tip::Space]);
        // 이미 쓰던 것은 켤 때 안다
        let using = Using { split: true, links: true, ..Using::default() };
        assert!(infer(&mut tried, using));
        assert!(!infer(&mut tried, using));
        assert_eq!(left(&tried).collect::<Vec<_>>(), [Tip::Find, Tip::Space, Tip::Top]);
        assert_eq!(tried[0], "later-version", "names this version does not know are kept");
        for t in Tip::ALL {
            mark(&mut tried, t);
        }
        assert_eq!(left(&tried).count(), 0);
    }

    /// 그림 경로는 모두 읽히고 판 안에 있다 (선 굵기 절반까지)
    #[test]
    fn art_parses_and_stays_on_its_board() {
        use crate::icons::{Seg, parse};
        for tip in Tip::ALL {
            let art = tip.art();
            assert!(!art.line.is_empty() && !art.on.is_empty(), "{tip:?}");
            for (_, d) in art.line.iter().chain(art.on) {
                for seg in parse(d).unwrap_or_else(|e| panic!("{tip:?}: {e}")) {
                    let (Seg::Move(p) | Seg::Line(p) | Seg::Cubic(_, _, p)) = seg else { continue };
                    let half = ART_LINE / 2.0;
                    assert!(p.x >= half && p.x <= ART_W - half && p.y >= half && p.y <= ART_H - half, "{tip:?}: {p:?}");
                }
            }
        }
    }

    /// 카드 안의 것들은 겹치지 않고 카드 안에 있다. 글자는 화면에 적힌 이름 그대로다
    #[test]
    fn card_parts_stack_inside_the_card() {
        let card = R::new(10.0, 20.0, 10.0 + CARD_MIN_W, 20.0 + CARD_H);
        let p = parts(card);
        assert!(p.art.b < p.title.t && p.title.b <= p.desc.t && p.desc.b < p.go.t && p.go.b < card.b);
        assert!(p.go.l > card.l && p.go.r < card.r);
        let g = crate::ui::test_canvas::Rec::default();
        paint_card(&g, &Theme::LIGHT, Tip::Split, card, true);
        assert_eq!(*g.texts.borrow(), ["두 폴더 나란히 보기", "옆으로 끌어서 파일을 옮겨요", GO]);
        assert!(g.text_rects.borrow().iter().all(|r| r.l >= card.l && r.r <= card.r));
    }
}
