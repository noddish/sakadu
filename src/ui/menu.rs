//! 사카두 메뉴: 단추 메뉴(칸 나누기, 보기 방식)와 오른쪽 단추 메뉴를 운영 체제 기본 메뉴 대신 같은 모양으로 직접 그린다.
//! 흰 카드(떠 있는 다른 것과 같은 그림자와 둥근 모서리)에 줄을 놓고, 고른 것은 강조 색 체크, 가리킨 줄은 창 바탕과 같은 빛의 회색이다.
//! 자리 정하기(붙인 자리 아래, 모자라면 위, 창 밖으로 나가지 않게), 누른 줄 찾기, 키로 줄 옮기기도 여기서 한다.
//! Windows와 맥이 같이 쓴다

use super::glyph::*;
use super::{Canvas, Layout, divider, draw_layout_icon, floating_card, toolbar::draw_view_icon, well};
use crate::draw::{Color, Font, R};
use crate::palette::{R_PANE, R_ROW, Theme, alpha, ink_on};
use crate::pane::ViewMode;

/// 줄 높이, 카드 안쪽 여백, 구분선이 차지하는 높이, 가장 좁은 폭
pub const MENU_ROW_H: f32 = 28.0;
pub const MENU_PAD: f32 = 6.0;
pub const MENU_SEP_H: f32 = 9.0;
pub const MENU_MIN_W: f32 = 180.0;
/// 체크 자리, 그림 자리, 줄 오른쪽 여백
const CHECK_W: f32 = 26.0;
const ICON_W: f32 = 26.0;
const RIGHT_PAD: f32 = 14.0;
/// 여러 열로 놓는 줄(MenuLine::cols)이 있는 메뉴의 가장 큰 높이. 넘는 만큼은 스크롤한다
pub const MENU_COLS_MAX_H: f32 = 460.0;
/// 여러 열로 놓는 줄의 이름 오른쪽 여백
const COL_PAD: f32 = 10.0;

/// 줄 이름 앞의 그림
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum MenuIcon {
    #[default]
    None,
    /// 아이콘 글꼴의 그림
    Glyph(u16),
    /// 칸 나누기 모양
    Layout(Layout),
    /// 보기 방식 모양
    View(ViewMode),
    /// 색 동그라미 (작업 공간 색)
    Swatch(Color),
    /// 부르는 쪽이 그리는 그림 (그 번호). 자리만 비워 둔다 (Windows 탐색기 메뉴의 아이콘)
    Image(u32),
    /// 작업 공간 타일: 공간 색으로 채운 둥근 판 위에 공간 그림 (바꾸기 판). 사용자가 고른 그림이 있으면
    /// glyph는 None이고 image에 그 그림 번호 (판 안쪽에 부르는 쪽이 그린다. Image와 같은 번호 목록)
    Space { color: Color, glyph: Option<u16>, image: Option<u32> },
}

/// 작업 공간 타일의 한 변 (줄 28 안에 위아래 4씩)
pub const MENU_TILE: f32 = 20.0;

/// 메뉴 줄 하나
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MenuLine {
    pub label: String,
    pub icon: MenuIcon,
    /// 지금 것 (강조 색 체크)
    pub checked: bool,
    /// 쓸 수 없는 줄은 흐리게 그리고 고를 수 없다
    pub disabled: bool,
    /// 오른쪽 끝의 흐린 글 (단축키)
    pub hint: String,
    /// 이 줄 앞에 구분선
    pub sep_before: bool,
    /// 하위 메뉴가 있다 (오른쪽 끝에 화살표)
    pub sub: bool,
    /// 2 이상이면 이어지는 같은 값의 줄들과 한 줄을 그 수의 열로 나눠 쓴다 (아이콘 고르기처럼 짧은 것이 많을 때)
    pub cols: u8,
    /// 메뉴가 열린 동안 이 글자를 누르면 이 줄을 고른다 (영문 대문자나 숫자). 이름 뒤에 "(C)"로 보인다
    pub key: Option<char>,
    /// 고르는 글자를 이름 뒤 괄호 대신 오른쪽 끝(단축키 자리)에 보인다 (바꾸기 판의 1~9)
    pub key_right: bool,
    /// 지금 것: 체크 대신 줄 전체에 선택 바탕을 깐다 (바꾸기 판의 지금 공간). 이런 줄이 있는 메뉴는 체크 자리를 두지 않는다
    pub current: bool,
}

impl MenuLine {
    pub fn new(label: impl Into<String>) -> MenuLine {
        MenuLine { label: label.into(), ..MenuLine::default() }
    }

    pub fn checked(mut self, on: bool) -> MenuLine {
        self.checked = on;
        self
    }

    pub fn icon(mut self, icon: MenuIcon) -> MenuLine {
        self.icon = icon;
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> MenuLine {
        self.hint = hint.into();
        self
    }

    pub fn sep(mut self, before: bool) -> MenuLine {
        self.sep_before = before;
        self
    }

    pub fn cols(mut self, n: u8) -> MenuLine {
        self.cols = n;
        self
    }

    pub fn key(mut self, key: Option<char>) -> MenuLine {
        self.key = key;
        self
    }

    /// 고르는 글자를 오른쪽 끝에 보인다 (key_right)
    pub fn key_right(mut self, key: Option<char>) -> MenuLine {
        self.key = key;
        self.key_right = key.is_some();
        self.hint = key.map(String::from).unwrap_or_default();
        self
    }

    pub fn current(mut self, on: bool) -> MenuLine {
        self.current = on;
        self
    }

    /// 화면에 보이는 이름: 고르는 글자가 있으면 뒤에 괄호로 붙인다 ("복사(C)". 탐색기의 한글 메뉴와 같은 꼴)
    pub fn shown(&self) -> std::borrow::Cow<'_, str> {
        match self.key {
            Some(k) if !self.key_right => format!("{}({k})", self.label).into(),
            _ => self.label.as_str().into(),
        }
    }
}

/// 줄마다의 자리: (안쪽 여백 아래에서의 위쪽, 몇째 열, 그 줄의 열 수).
/// 여러 열로 놓는 줄은 같은 열 수의 줄이 이어지는 동안 왼쪽부터 채우고, 구분선이 끼면 새 줄에서 시작한다
fn slots(lines: &[MenuLine]) -> impl Iterator<Item = (f32, usize, usize)> {
    let (mut top, mut col, mut cols) = (0.0, 0, 0);
    lines.iter().map(move |l| {
        let n = l.cols.max(1) as usize;
        if col == cols || n != cols || l.sep_before {
            if cols > 0 {
                top += MENU_ROW_H;
            }
            if l.sep_before {
                top += MENU_SEP_H;
            }
            col = 0;
            cols = n;
        }
        let slot = (top, col, cols);
        col += 1;
        slot
    })
}

/// 줄들을 다 담는 높이 (안쪽 여백 포함)
pub fn menu_height(lines: &[MenuLine]) -> f32 {
    MENU_PAD * 2.0 + slots(lines).last().map_or(0.0, |(top, _, _)| top + MENU_ROW_H)
}

/// 체크 자리의 폭: 지금 것을 바탕으로 보이는 메뉴(바꾸기 판)는 체크가 없으니 여백만
fn check_w(lines: &[MenuLine]) -> f32 {
    if lines.iter().any(|l| l.current) { 6.0 } else { CHECK_W }
}

/// 줄 앞 그림 자리의 가운데 (체크 자리 다음)
fn icon_center(row: R, check: f32) -> (f32, f32) {
    (row.l + check + (ICON_W - 4.0) / 2.0, row.cy())
}

/// 부르는 쪽이 그리는 줄 앞 그림의 자리 (16×16). 작업 공간 타일 안의 고른 그림도 이 자리다 (타일 둘레 2가 공간 색으로 남는다)
pub fn menu_icon_rect(row: R, lines: &[MenuLine]) -> R {
    icon_rect(row, check_w(lines))
}

fn icon_rect(row: R, check: f32) -> R {
    let (cx, cy) = icon_center(row, check);
    R::new(cx - 8.0, cy - 8.0, cx + 8.0, cy + 8.0)
}

/// 여러 그림을 그릴 때는 체크 너비를 메뉴 전체에서 한 번만 찾는다
pub fn menu_icon_rects(menu: R, lines: &[MenuLine], scroll: f32) -> impl Iterator<Item = R> {
    let check = check_w(lines);
    menu_row_rects(menu, lines, scroll).map(move |row| icon_rect(row, check))
}

/// 이름이 시작하는 자리 (줄 왼쪽에서): 체크 자리, 그림이 있는 메뉴면 그림 자리까지
fn label_x(lines: &[MenuLine], check: f32) -> f32 {
    check + if lines.iter().any(|l| l.icon != MenuIcon::None) { ICON_W } else { 0.0 } + 4.0
}

/// 가장 긴 줄이 들어가는 폭 (MENU_MIN_W보다 좁지 않게, max_w보다 넓지 않게)
pub fn menu_width(g: &impl Canvas, lines: &[MenuLine], max_w: f32) -> f32 {
    let x0 = label_x(lines, check_w(lines));
    // 여러 열로 놓는 줄은 가장 긴 것이 들어가는 칸을 열 수만큼 놓은 폭
    let cells = lines.iter().filter(|l| l.cols > 1).map(|l| (x0 + g.measure(&l.shown(), Font::Normal).ceil() + COL_PAD) * l.cols as f32 - x0 - RIGHT_PAD).fold(0.0, f32::max);
    let widest = lines
        .iter()
        .filter(|l| l.cols <= 1)
        .map(|l| {
            let hint = if l.hint.is_empty() { 0.0 } else { g.measure(&l.hint, Font::Small) + 16.0 };
            let sub = if l.sub { 16.0 } else { 0.0 };
            g.measure(&l.shown(), Font::Normal) + hint + sub
        })
        .fold(cells, f32::max);
    (MENU_PAD * 2.0 + x0 + widest + RIGHT_PAD).clamp(MENU_MIN_W.min(max_w), max_w.max(MENU_MIN_W.min(max_w)))
}

/// 메뉴 자리: 붙인 자리(anchor) 아래에 왼쪽 끝을 맞춘다. 아래가 모자라면 위로, 위도 모자라면 넓은 쪽에 높이를 줄여 놓는다.
/// 오른쪽으로 넘치면 왼쪽으로 민다. bounds(창 안쪽) 밖으로 나가지 않는다
pub fn menu_place(anchor: R, w: f32, h: f32, bounds: R) -> R {
    let w = w.min(bounds.w());
    let l = anchor.l.min(bounds.r - w).max(bounds.l);
    let below = bounds.b - (anchor.b + 4.0);
    let above = (anchor.t - 4.0) - bounds.t;
    let (t, h) = if h <= below {
        (anchor.b + 4.0, h)
    } else if h <= above {
        (anchor.t - 4.0 - h, h)
    } else if below >= above {
        (anchor.b + 4.0, below.max(MENU_ROW_H + MENU_PAD * 2.0).min(bounds.h()))
    } else {
        let h = above.max(MENU_ROW_H + MENU_PAD * 2.0).min(bounds.h());
        (anchor.t - 4.0 - h, h)
    };
    let t = t.max(bounds.t).min(bounds.b - h);
    R::new(l, t, l + w, t + h)
}

/// 줄마다의 자리. 줄이 메뉴보다 길면 scroll만큼 위로 밀린다 (보이지 않는 줄도 자리는 있다)
pub fn menu_rows(menu: R, lines: &[MenuLine], scroll: f32) -> Vec<R> {
    menu_row_rects(menu, lines, scroll).collect()
}

/// 그리기나 누른 줄 찾기에서는 전체 목록을 따로 만들지 않고 필요한 줄까지 차례로 본다
pub fn menu_row_rects(menu: R, lines: &[MenuLine], scroll: f32) -> impl Iterator<Item = R> {
    let (l, t) = (menu.l + MENU_PAD, menu.t + MENU_PAD - scroll);
    let w = menu.w() - MENU_PAD * 2.0;
    slots(lines).map(move |(y, col, n)| {
        let cw = w / n as f32;
        R::new(l + cw * col as f32, t + y, l + cw * (col + 1) as f32, t + y + MENU_ROW_H)
    })
}

/// 스크롤할 수 있는 끝 (줄이 메뉴에 다 들어가면 0)
pub fn menu_max_scroll(menu: R, lines: &[MenuLine]) -> f32 {
    (menu_height(lines) - menu.h()).max(0.0)
}

/// 줄 i가 보이도록 맞춘 스크롤
pub fn menu_reveal(menu: R, lines: &[MenuLine], scroll: f32, i: usize) -> f32 {
    let Some(r) = menu_row_rects(menu, lines, scroll).nth(i) else { return scroll };
    let (top, bottom) = (menu.t + MENU_PAD, menu.b - MENU_PAD);
    let s = if r.t < top {
        scroll - (top - r.t)
    } else if r.b > bottom {
        scroll + (r.b - bottom)
    } else {
        scroll
    };
    s.clamp(0.0, menu_max_scroll(menu, lines))
}

/// 그 자리의 고를 수 있는 줄 (구분선·쓸 수 없는 줄·안쪽 여백이면 None)
pub fn menu_hit(menu: R, lines: &[MenuLine], scroll: f32, x: f32, y: f32) -> Option<usize> {
    if !menu.inset(0.0, MENU_PAD).contains(x, y) {
        return None;
    }
    menu_row_rects(menu, lines, scroll).take_while(|r| r.t <= y).position(|r| r.contains(x, y)).filter(|i| !lines[*i].disabled)
}

/// 키로 옮긴 다음 줄: 아래(down)나 위로, 쓸 수 없는 줄은 건너뛰고 끝에서는 반대쪽 끝으로 돈다. 가리킨 줄이 없으면 맨 위나 맨 아래부터
pub fn menu_step(lines: &[MenuLine], from: Option<usize>, down: bool) -> Option<usize> {
    let n = lines.len();
    if n == 0 {
        return None;
    }
    let mut i = match from {
        Some(i) if i < n => i,
        _ => {
            if down {
                n - 1
            } else {
                0
            }
        }
    };
    for _ in 0..n {
        i = crate::util::wrap_step(i, n, !down);
        if !lines[i].disabled {
            return Some(i);
        }
    }
    None
}

/// 글자 키로 고른 줄: 그 글자(MenuLine::key)를 가진 쓸 수 있는 줄 가운데 가리킨 줄 다음 것 (끝에서는 처음으로 돈다)과,
/// 그런 줄이 하나뿐인지. 하나뿐이면 부르는 쪽이 바로 실행하고, 여럿이면 가리키기만 한다 (누를 때마다 다음 줄)
pub fn menu_key(lines: &[MenuLine], from: Option<usize>, key: char) -> Option<(usize, bool)> {
    let mut hits = (0..lines.len()).filter(|i| !lines[*i].disabled && lines[*i].key == Some(key)).peekable();
    let first = hits.next()?;
    let only = hits.peek().is_none();
    let next = match from {
        Some(i) if first <= i => hits.find(|&j| j > i).unwrap_or(first),
        _ => first,
    };
    Some((next, only))
}

/// 그릴 메뉴: 자리, 줄, 가리킨 줄(마우스·키보드), 스크롤.
/// card면 그림자와 흰 카드, 테두리까지 그린다 (창 안의 메뉴). Windows의 메뉴 창은 창이 곧 카드라 바탕만 칠하고 줄만 그린다
pub struct MenuScene<'a> {
    pub rect: R,
    pub lines: &'a [MenuLine],
    pub sel: Option<usize>,
    pub scroll: f32,
    pub card: bool,
}

pub fn paint_menu(g: &impl Canvas, t: &Theme, s: &MenuScene) {
    let r = s.rect;
    // 그림자 + 흰 카드 (떠 있는 다른 것과 같은 그림자). 테두리는 아주 옅게
    if s.card {
        floating_card(g, t, r, R_PANE, (12.0, 0.16), Some(if t.high_contrast { t.border } else { t.pane_border }));
    }
    let check = check_w(s.lines);
    let x0 = label_x(s.lines, check);
    g.clip(r.inset(1.0, MENU_PAD));
    for (i, (line, ir)) in s.lines.iter().zip(menu_row_rects(r, s.lines, s.scroll)).enumerate() {
        if ir.t > r.b {
            break;
        }
        if ir.b < r.t {
            continue;
        }
        if line.sep_before {
            let y = ir.t - MENU_SEP_H / 2.0;
            g.fill(R::new(r.l + MENU_PAD + 8.0, y - 0.5, r.r - MENU_PAD - 8.0, y + 0.5), divider(t));
        }
        let picked = s.sel == Some(i) && !line.disabled;
        // 지금 것(바꾸기 판의 지금 공간): 선택 바탕. 가리킨 줄: 창 바탕과 같은 빛의 회색 (고대비는 둘 다 선택 색)
        let on_sel = line.current || (picked && t.high_contrast);
        if on_sel {
            g.fill_round(ir, R_ROW, t.sel);
            if picked && !t.high_contrast {
                g.fill_round(ir, R_ROW, alpha(t.text, 0.05));
            }
        } else if picked {
            g.fill_round(ir, R_ROW, well(t));
        }
        let ink = if line.disabled {
            t.faint
        } else if on_sel {
            t.sel_text
        } else {
            t.text
        };
        let dim = if on_sel && t.high_contrast { t.sel_text } else { t.dim };
        if line.checked {
            let c = if t.high_contrast { ink } else { t.accent };
            g.glyph(G_CHECK, R::new(ir.l + 2.0, ir.t, ir.l + CHECK_W, ir.b), true, c);
        }
        let icon = R::new(ir.l + check, ir.t, ir.l + check + ICON_W - 4.0, ir.b);
        match line.icon {
            MenuIcon::None | MenuIcon::Image(_) => {}
            MenuIcon::Glyph(code) => g.glyph(code, icon, false, dim),
            MenuIcon::Layout(l) => draw_layout_icon(g, icon, l, dim),
            MenuIcon::View(v) => draw_view_icon(g, icon, v, dim),
            MenuIcon::Swatch(c) => {
                let (cx, cy) = (icon.cx(), icon.cy());
                g.fill_round(R::new(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0), 6.0, c);
            }
            MenuIcon::Space { color, glyph, .. } => {
                let (cx, cy) = icon_center(ir, check);
                let h = MENU_TILE / 2.0;
                let tile = R::new(cx - h, cy - h, cx + h, cy + h);
                if t.high_contrast {
                    g.stroke_round(tile.inset(0.5, 0.5), 6.0, ink, 1.0);
                } else {
                    g.fill_round(tile, 6.0, color);
                }
                if let Some(code) = glyph {
                    g.glyph_sized(code, tile, 12.0, if t.high_contrast { ink } else { ink_on(color) });
                }
            }
        }
        let mut right = ir.r - RIGHT_PAD + 4.0;
        if line.sub {
            g.glyph(G_CHEVRON, R::new(right - 14.0, ir.t, right, ir.b), true, dim);
            right -= 16.0;
        }
        if !line.hint.is_empty() {
            let w = g.measure(&line.hint, Font::Small);
            g.text(&line.hint, R::new(right - w, ir.t, right, ir.b), Font::Small, if line.disabled { t.faint } else { dim });
            right -= w + 16.0;
        }
        g.text(&line.shown(), R::new(ir.l + x0, ir.t, right, ir.b), Font::Normal, ink);
    }
    // 줄이 메뉴보다 길면 오른쪽 끝에 가는 스크롤 막대 (더 있다는 표시)
    let max = menu_max_scroll(r, s.lines);
    if max > 0.0 {
        let track = r.h() - MENU_PAD * 2.0;
        let len = (track * r.h() / (r.h() + max)).max(16.0);
        let top = r.t + MENU_PAD + (track - len) * (s.scroll / max).clamp(0.0, 1.0);
        g.fill_round(R::new(r.r - 5.0, top, r.r - 2.0, top + len), 1.5, alpha(t.text, if t.high_contrast { 0.9 } else { 0.28 }));
    }
    g.unclip();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize) -> Vec<MenuLine> {
        (0..n).map(|i| MenuLine::new(format!("줄 {i}"))).collect()
    }

    /// 붙인 자리 아래에 놓고, 아래가 모자라면 위로, 오른쪽으로 넘치면 왼쪽으로 민다. 둘 다 모자라면 넓은 쪽에 높이를 줄인다
    #[test]
    fn menus_open_below_and_flip_or_shrink_to_stay_inside() {
        let bounds = R::new(8.0, 8.0, 1000.0, 600.0);
        let r = menu_place(R::new(100.0, 40.0, 140.0, 70.0), 200.0, 150.0, bounds);
        assert_eq!((r.l, r.t, r.w(), r.h()), (100.0, 74.0, 200.0, 150.0));
        // 아래가 모자라면 위로
        let r = menu_place(R::new(100.0, 500.0, 100.0, 500.0), 200.0, 150.0, bounds);
        assert_eq!((r.t, r.b), (346.0, 496.0));
        // 오른쪽 끝에서는 왼쪽으로
        let r = menu_place(R::new(950.0, 40.0, 990.0, 70.0), 200.0, 150.0, bounds);
        assert_eq!(r.r, 1000.0);
        // 아주 긴 메뉴는 넓은 쪽(아래)에 높이를 줄여 넣는다
        let r = menu_place(R::new(100.0, 40.0, 140.0, 70.0), 200.0, 2000.0, bounds);
        assert!(r.t >= 74.0 && r.b <= 600.0, "{r:?}");
    }

    /// 구분선은 줄 사이에 자리를 차지하고, 누른 자리의 줄을 찾을 때 구분선과 쓸 수 없는 줄은 고르지 않는다
    #[test]
    fn menu_rows_leave_room_for_separators_and_skip_disabled_lines() {
        let mut l = lines(4);
        l[2].sep_before = true;
        l[3].disabled = true;
        let menu = R::new(0.0, 0.0, 200.0, menu_height(&l));
        assert_eq!(menu.h(), MENU_PAD * 2.0 + MENU_ROW_H * 4.0 + MENU_SEP_H);
        let rows = menu_rows(menu, &l, 0.0);
        assert_eq!(rows[2].t - rows[1].b, MENU_SEP_H);
        assert_eq!(menu_hit(menu, &l, 0.0, 50.0, rows[1].t + 4.0), Some(1));
        assert_eq!(menu_hit(menu, &l, 0.0, 50.0, rows[2].t - 3.0), None, "the separator");
        assert_eq!(menu_hit(menu, &l, 0.0, 50.0, rows[3].t + 4.0), None, "a disabled line");
        assert_eq!(menu_hit(menu, &l, 0.0, 50.0, -5.0), None);
        // 키: 쓸 수 없는 줄은 건너뛰고 끝에서 돈다
        assert_eq!(menu_step(&l, None, true), Some(0));
        assert_eq!(menu_step(&l, Some(2), true), Some(0));
        assert_eq!(menu_step(&l, Some(0), false), Some(2));
        assert_eq!(menu_step(&l, None, false), Some(2));
        assert_eq!(menu_step(&[], None, true), None);
    }

    /// 글자 키: 하나뿐인 줄은 바로 고르고, 같은 글자가 여럿이면 가리킨 줄 다음 것으로 돈다. 쓸 수 없는 줄과 글자가 없는 줄은 건너뛴다
    #[test]
    fn letter_keys_pick_the_only_line_or_cycle_through_several() {
        let mut l = lines(6);
        l[0].key = Some('O');
        l[1].key = Some('C');
        l[3].key = Some('C');
        l[4].key = Some('C');
        l[4].disabled = true;
        l[5].key = Some('D');
        l[5].disabled = true;
        assert_eq!(menu_key(&l, None, 'O'), Some((0, true)));
        assert_eq!(menu_key(&l, Some(0), 'O'), Some((0, true)));
        assert_eq!(menu_key(&l, None, 'C'), Some((1, false)));
        assert_eq!(menu_key(&l, Some(1), 'C'), Some((3, false)));
        assert_eq!(menu_key(&l, Some(3), 'C'), Some((1, false)), "wraps past the disabled line");
        assert_eq!(menu_key(&l, Some(2), 'C'), Some((3, false)));
        assert_eq!(menu_key(&l, None, 'D'), None, "a disabled line");
        assert_eq!(menu_key(&l, None, 'X'), None);
        assert_eq!(l[1].shown(), "줄 1(C)");
        assert_eq!(l[2].shown(), "줄 2");
    }

    /// 여러 열로 놓는 줄은 한 줄을 나눠 쓰고, 그만큼 메뉴가 낮아진다. 구분선 뒤나 열 수가 다른 줄은 새 줄에서 시작한다
    #[test]
    fn column_lines_share_a_row() {
        let mut l = lines(9);
        for line in &mut l[1..8] {
            line.cols = 3;
        }
        l[1].sep_before = true;
        l[8].sep_before = true;
        // 줄 0 / (구분선) 1 2 3 / 4 5 6 / 7 / (구분선) 8
        assert_eq!(menu_height(&l), MENU_PAD * 2.0 + MENU_ROW_H * 5.0 + MENU_SEP_H * 2.0);
        let menu = R::new(0.0, 0.0, 312.0, menu_height(&l));
        let rows = menu_rows(menu, &l, 0.0);
        assert_eq!((rows[0].l, rows[0].r), (MENU_PAD, 312.0 - MENU_PAD));
        assert_eq!((rows[1].t, rows[2].t, rows[3].t), (rows[1].t, rows[1].t, rows[1].t));
        assert_eq!((rows[1].w(), rows[2].l, rows[3].r), (100.0, rows[1].r, rows[0].r));
        assert_eq!((rows[4].t, rows[4].l), (rows[1].b, rows[1].l));
        assert_eq!((rows[7].t, rows[7].l), (rows[4].b, rows[1].l));
        assert_eq!(rows[8].t, rows[7].b + MENU_SEP_H);
        assert_eq!(menu_hit(menu, &l, 0.0, rows[5].l + 4.0, rows[5].t + 4.0), Some(5));
        assert_eq!(menu_reveal(R::new(0.0, 0.0, 312.0, 80.0), &l, 0.0, 6), rows[6].b - (80.0 - MENU_PAD));
    }

    /// 같은 열 수에도 구분선이 끼면 다음 줄이다. 스크롤 뒤에도 그림, 그려진 이름, 누르는 곳은 같은 줄을 따른다
    #[test]
    fn mixed_columns_restart_after_separators_and_scroll_together() {
        let mut l = lines(8);
        for (line, cols) in l.iter_mut().zip([3, 3, 3, 3, 2, 2, 2, 1]) {
            line.cols = cols;
            line.icon = MenuIcon::Image(0);
        }
        l[2].sep_before = true;
        assert_eq!(menu_height(&[]), MENU_PAD * 2.0);
        assert_eq!(menu_height(&l), MENU_PAD * 2.0 + MENU_ROW_H * 5.0 + MENU_SEP_H);
        let menu = R::new(5.0, 10.0, 317.0, 134.0);
        let scroll = MENU_ROW_H + MENU_SEP_H;
        let rows = menu_rows(menu, &l, scroll);
        assert_eq!((rows[2].l, rows[2].t), (menu.l + MENU_PAD, menu.t + MENU_PAD));
        assert_eq!(rows[4].t, rows[3].b);
        let g = crate::ui::test_canvas::Rec::default();
        paint_menu(&g, &Theme::LIGHT, &MenuScene { rect: menu, lines: &l, sel: None, scroll, card: false });
        for (i, icon) in menu_icon_rects(menu, &l, scroll).enumerate().skip(2) {
            assert_eq!(icon, menu_icon_rect(rows[i], &l));
            assert_eq!(icon.cy(), g.text_rects.borrow()[i - 2].cy());
            assert_eq!(menu_hit(menu, &l, scroll, icon.cx(), icon.cy()), Some(i));
        }
    }

    /// 메뉴보다 긴 목록은 스크롤하고, 키로 옮긴 줄이 보이게 맞춘다
    #[test]
    fn long_menus_scroll_to_show_the_picked_line() {
        let l = lines(40);
        let menu = R::new(0.0, 0.0, 200.0, 300.0);
        let max = menu_max_scroll(menu, &l);
        assert!(max > 0.0);
        let s = menu_reveal(menu, &l, 0.0, 39);
        assert_eq!(s, max);
        let rows = menu_rows(menu, &l, s);
        assert!(rows[39].b <= menu.b - MENU_PAD + 0.01);
        assert_eq!(menu_reveal(menu, &l, s, 0), 0.0);
        assert_eq!(menu_hit(menu, &l, s, 50.0, rows[39].t + 4.0), Some(39));
    }

    /// 바꾸기 판: 줄마다 공간 색 타일과 그림, 고르는 숫자는 이름 뒤가 아니라 오른쪽 끝, 지금 공간은 체크 대신 선택 바탕.
    /// 고른 그림이 있는 공간은 그림 글자를 그리지 않고 그 그림 자리(menu_icon_rect)가 타일 안에 든다
    #[test]
    fn switch_list_draws_space_tiles_numbers_on_the_right_and_a_current_background() {
        use crate::ui::test_canvas::Rec;
        let red = Color { r: 0.8, g: 0.2, b: 0.2, a: 1.0 };
        let l = vec![
            MenuLine::new("업무").icon(MenuIcon::Space { color: red, glyph: Some(G_ADD), image: None }).current(true).key_right(Some('1')),
            MenuLine::new("사진").icon(MenuIcon::Space { color: red, glyph: None, image: Some(0) }).key_right(Some('2')),
            MenuLine::new("새 Workspace").key(Some('N')).sep(true),
        ];
        assert_eq!(l[0].shown(), "업무");
        assert_eq!(l[2].shown(), "새 Workspace(N)");
        assert_eq!(menu_key(&l, None, '2'), Some((1, true)), "the number still picks the row");
        let t = Theme::LIGHT;
        let menu = R::new(0.0, 0.0, 220.0, menu_height(&l));
        let rows = menu_rows(menu, &l, 0.0);
        let g = Rec::default();
        paint_menu(&g, &t, &MenuScene { rect: menu, lines: &l, sel: None, scroll: 0.0, card: false });
        assert_eq!(g.texts.borrow().as_slice(), ["1", "업무", "2", "사진", "새 Workspace(N)"]);
        // 숫자는 줄 오른쪽 끝, 이름은 타일 오른쪽
        let rects = g.text_rects.borrow();
        assert!(rects[0].r > rows[0].r - RIGHT_PAD && rects[1].l > rects[0].l - 200.0 && rects[1].l < 60.0, "{rects:?}");
        // 지금 공간 줄에만 선택 바탕, 체크는 없다
        assert!(g.rounds.borrow().iter().any(|(r, c)| *r == rows[0] && *c == t.sel));
        assert!(!g.rounds.borrow().iter().any(|(r, _)| *r == rows[1]));
        assert!(!g.glyphs.borrow().iter().any(|(code, _, _)| *code == G_CHECK));
        // 타일: 두 줄 모두 공간 색, 그림 글자는 첫 줄만. 고른 그림의 자리는 둘째 줄 타일 안
        let tiles: Vec<R> = g.rounds.borrow().iter().filter(|(r, c)| *c == red && r.w() == MENU_TILE).map(|(r, _)| *r).collect();
        assert_eq!(tiles.len(), 2);
        assert_eq!(g.glyphs.borrow().iter().filter(|(code, _, _)| *code == G_ADD).count(), 1);
        let img = menu_icon_rect(rows[1], &l);
        assert!(img.l >= tiles[1].l && img.r <= tiles[1].r && img.t >= tiles[1].t && img.b <= tiles[1].b, "{img:?} {:?}", tiles[1]);
    }
}
