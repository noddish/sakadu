//! 설정 › 링크의 그림판: 폴더 그림을 끌어 서로 잇는다. 그림의 자리와 그리기, 어디에 놓으면 무엇이 되는지를 정한다.
//! 폴더가 둘인 링크는 가운데 사슬을 두고 나란히, 셋 이상이면 점 셋 단추에서 갈라져 나온 가지로 그린다: 모양만 보고도 갈린다.

use super::link_menu::link_glyph;
use super::{Canvas, glyph};
use crate::archive_path::archive_of_with;
use crate::draw::{Color, Font, R};
use crate::icons::Paint;
use crate::palette::{R_ROW, Theme, alpha, ink_on};
use crate::spaces::{Problem, Spaces, is_root, same_dir};

/// 폴더 그림 한 칸 (그림과 이름)
pub const TILE_W: f32 = 88.0;
pub const TILE_H: f32 = 84.0;
const GAP: f32 = 4.0;
/// 폴더 그림의 판
const PIC: f32 = 48.0;
/// 판 위쪽의 빈 자리 끝부터 폴더가 시작한다 (선은 그림 뒤로 들어가 폴더에 닿는다)
const PIC_TOP: f32 = 4.0;
/// 가운데 링크 단추
pub const HUB: f32 = 32.0;
/// 둘일 때 폴더 칸과 링크 단추 사이
const PAIR_GAP: f32 = 8.0;
/// 셋 이상일 때 가로줄에서 폴더 칸까지, 링크 단추에서 첫 칸까지
const DROP: f32 = 12.0;
const HUB_GAP: f32 = 12.0;
/// 이은 선의 굵기
const WIRE: f32 = 2.0;
/// '폴더' 판에 저절로 넣어 두는 그림의 수: 더하기 칸까지 두세 줄 (표시해 둔 폴더는 넘어도 보인다)
pub const TRAY_MAX: usize = 13;

const FOLDER_BACK: &str = "M4 13a4 4 0 0 1 4-4h10.6a4 4 0 0 1 2.8 1.2L24.7 13.5H40a4 4 0 0 1 4 4V37a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4z";
const FOLDER_FRONT: &str = "M4 22a4 4 0 0 1 4-4h32a4 4 0 0 1 4 4v15a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4z";
/// 폴더 그림의 색 (뒤판, 앞판): 누구나 폴더로 알아보는 노랑. 테마·강조 색을 따르지 않는다
const BACK: Color = rgb(0xE5A93B);
const FRONT: Color = rgb(0xFFD166);

const fn rgb(v: u32) -> Color {
    Color { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 }
}

/// 링크 하나의 그림: 폴더 칸들, 그 뒤의 '더하기' 칸, 가운데 단추, 이은 선, 아래 끝
#[derive(Debug, Default)]
pub struct Group {
    pub hub: R,
    pub tiles: Vec<R>,
    pub add: R,
    pub wires: Vec<R>,
    pub bottom: f32,
}

/// n칸을 폭 w 안에서 줄 바꿔 놓는다
fn flow(l: f32, t: f32, w: f32, n: usize, row_h: f32) -> Vec<R> {
    let cols = (((w + GAP) / (TILE_W + GAP)).floor() as usize).max(1);
    (0..n)
        .map(|i| {
            let (x, y) = (l + (i % cols) as f32 * (TILE_W + GAP), t + (i / cols) as f32 * row_h);
            R::new(x, y, x + TILE_W, y + TILE_H)
        })
        .collect()
}

/// '폴더' 판: 폴더 n개와 맨 뒤의 더하기 칸
pub fn tray(l: f32, t: f32, w: f32, n: usize) -> (Vec<R>, R) {
    let mut cells = flow(l, t, w, n + 1, TILE_H + GAP);
    let add = cells.pop().unwrap_or_default();
    (cells, add)
}

/// 폴더 칸에서 그림의 자리
pub fn pic(tile: R) -> R {
    R::new(tile.cx() - PIC / 2.0, tile.t + PIC_TOP, tile.cx() + PIC / 2.0, tile.t + PIC_TOP + PIC)
}

/// 폴더 n개를 이은 링크를 (l, t)에서 폭 w 안에 놓는다
pub fn group(l: f32, t: f32, w: f32, n: usize) -> Group {
    let pair_w = 2.0 * (TILE_W + PAIR_GAP) + HUB;
    let wire = |l: f32, t: f32, r: f32, b: f32| R::new(l, t, r, b);
    let half = WIRE / 2.0;
    if n <= 2 && w >= pair_w {
        let cell = |x: f32, y: f32| R::new(x, y, x + TILE_W, y + TILE_H);
        let (a, b) = (cell(l, t), cell(l + TILE_W + 2.0 * PAIR_GAP + HUB, t));
        let cy = pic(a).cy() + 2.0;
        let hx = l + TILE_W + PAIR_GAP;
        // 셋째 자리는 옆에, 모자라면 아랫줄에
        let next = b.r + GAP;
        let third = if next + TILE_W <= l + w { cell(next, t) } else { cell(l, t + TILE_H + GAP) };
        let mut spots = vec![a, b, third];
        let tiles: Vec<R> = spots.drain(..n).collect();
        let add = spots[0];
        let end = if n == 2 { b.cx() } else { hx + HUB / 2.0 };
        let wires = if n == 0 { Vec::new() } else { vec![wire(a.cx(), cy - half, end, cy + half)] };
        return Group { hub: R::new(hx, cy - HUB / 2.0, hx + HUB, cy + HUB / 2.0), bottom: tiles.iter().chain([&add]).fold(t, |b, r| b.max(r.b)), tiles, add, wires };
    }
    let hub = R::new(l, t, l + HUB, t + HUB);
    let row_h = DROP + TILE_H + GAP;
    let x = l + HUB + HUB_GAP;
    let mut tiles = flow(x, hub.cy() + DROP, w - HUB - HUB_GAP, n + 1, row_h);
    let add = tiles.pop().unwrap_or_default();
    // 줄마다 가로줄 하나와 폴더로 내려가는 짧은 선, 줄이 여럿이면 단추에서 내려가는 기둥
    let mut wires = Vec::new();
    let mut rail = hub.cy();
    for (i, c) in tiles.iter().enumerate() {
        let y = c.t - DROP;
        if tiles.get(i + 1).is_none_or(|next| next.t > c.t) {
            wires.push(wire(hub.cx(), y - half, c.cx() + half, y + half));
        }
        wires.push(wire(c.cx() - half, y, c.cx() + half, pic(*c).t + PIC / 2.0));
        rail = y;
    }
    if rail > hub.cy() {
        wires.push(wire(hub.cx() - half, hub.cy(), hub.cx() + half, rail + half));
    }
    Group { hub, bottom: add.b, tiles, add, wires }
}

/// 이미 이어진 폴더를 또 놓았을 때 알리는 말
pub const LINKED: &str = "이미 연결된 폴더예요";

/// 끌어 온 폴더를 놓으면 되는 일
#[derive(Debug, Clone, PartialEq)]
pub enum Drop {
    /// 두 폴더로 새 링크를 만든다
    Make(String, String),
    /// 그 링크(번호)에 더한다
    Join(usize),
    /// 이미 이어져 있다
    Linked,
    /// 이을 수 없다
    Not(Problem),
}

/// 폴더 dragged를 폴더 target 위에 놓으면. 저 자신 위면 아무 일도 없다
pub fn onto_folder(spaces: &Spaces, dragged: &str, target: &str) -> Option<Drop> {
    if same_dir(dragged, target) {
        return None;
    }
    // 이 둘만 이은 링크가 있으면 같은 것을 또 만들지 않는다
    let both = |s: &crate::spaces::Space| s.members.len() == 2 && [dragged, target].iter().all(|d| s.members.iter().any(|m| same_dir(m, d)));
    if spaces.list().iter().any(both) {
        return Some(Drop::Linked);
    }
    let pair = [target.to_string(), dragged.to_string()];
    Some(match spaces.can_link(&pair) {
        Ok(()) => Drop::Make(pair[0].clone(), pair[1].clone()),
        Err(problem) => Drop::Not(problem),
    })
}

/// 폴더 dragged를 링크 k 위에 놓으면
pub fn onto_link(spaces: &Spaces, dragged: &str, k: usize) -> Drop {
    match spaces.can_add(k, dragged) {
        Ok(()) => Drop::Join(k),
        Err(Problem::AlreadyMember) => Drop::Linked,
        Err(problem) => Drop::Not(problem),
    }
}

/// '폴더' 판에 놓을 폴더들. 보이던 것(kept)은 자리를 지키고, 그 뒤로 near(열어 둔 탭, 고정한 곳, 즐겨찾기 …)에서 TRAY_MAX개까지,
/// 표시해 둔 폴더(marks)는 수와 상관없이 넣는다. 링크 폴더와 드라이브 맨 위, 압축 파일과 그 안은 저절로 넣지 않는다
/// (디스크에 묻지 않고 이름만 본다. 이름이 압축 파일 같은 진짜 폴더는 '폴더 더하기'로 넣는다)
pub fn tray_dirs(kept: &[String], near: impl IntoIterator<Item = String>, marks: &[String], spaces: &Spaces) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let has = |out: &[String], d: &str| out.iter().any(|o| same_dir(o, d));
    for d in kept.iter().cloned().chain(near) {
        let zip = archive_of_with(&d, |_| true).is_some();
        if out.len() < TRAY_MAX && !d.is_empty() && !zip && !is_root(&d) && spaces.linkable(&d) && !has(&out, &d) {
            out.push(d);
        }
    }
    for d in marks {
        if !has(&out, d) {
            out.push(d.clone());
        }
    }
    out
}

/// 이름을 고칠 때 보여야 하는 자리: 카드 전체. 창(높이 h)보다 크면 이름이 있는 위쪽만
pub fn naming_view(card: R, h: f32) -> R {
    R::new(card.l, card.t, card.r, card.b.min(card.t + (h - 48.0).max(48.0)))
}

/// 폴더 칸의 모습
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Look {
    pub hot: bool,
    /// 골라 두었다 (여럿을 골라 한꺼번에 잇는다)
    pub on: bool,
    /// 끄는 동안 제자리에 남은 것
    pub gone: bool,
}

/// 폴더 그림. faint면 자리만 보이는 윤곽
pub fn paint_pic(g: &impl Canvas, t: &Theme, r: R, faint: bool) {
    if faint || t.high_contrast {
        let c = if faint { t.faint } else { t.text };
        return g.line_art(&[(Paint::Stroke, FOLDER_BACK)], PIC, r, 1.5, c);
    }
    g.line_art(&[(Paint::Fill, FOLDER_BACK)], PIC, r, 0.0, BACK);
    g.line_art(&[(Paint::Fill, FOLDER_FRONT)], PIC, r, 0.0, FRONT);
}

/// 폴더 칸: 그림과 그 아래 이름
pub fn paint_tile(g: &impl Canvas, t: &Theme, r: R, name: &str, look: Look) {
    if look.on {
        g.fill_round(r, R_ROW, t.accent_soft);
        g.stroke_round(r.inset(0.75, 0.75), R_ROW, t.accent, 1.5);
    } else if look.hot {
        g.fill_round(r, R_ROW, t.hover);
    }
    paint_pic(g, t, pic(r), look.gone);
    let raw: Vec<u16> = name.encode_utf16().collect();
    let (shown, _) = g.fit_name(&raw, r.w() - 8.0);
    let color = if look.gone { t.faint } else if look.on && !t.high_contrast { t.chip_text } else { t.text };
    g.text(&shown, R::new(r.l + 2.0, r.b - 28.0, r.r - 2.0, r.b - 6.0), Font::Hint, color);
}

/// 더하기 칸: 폴더 윤곽 안의 +
pub fn paint_add(g: &impl Canvas, t: &Theme, r: R, hot: bool) {
    if hot {
        g.fill_round(r, R_ROW, t.hover);
    }
    let p = pic(r);
    paint_pic(g, t, p, true);
    g.glyph(glyph::G_ADD, R::new(p.l, p.t + 6.0, p.r, p.b + 2.0), false, if hot { t.text } else { t.dim });
}

/// 이은 선
pub fn paint_wire(g: &impl Canvas, t: &Theme, r: R) {
    g.fill(r, wire_color(t));
}

pub fn wire_color(t: &Theme) -> Color {
    if t.high_contrast { t.text } else { alpha(t.accent, 0.55) }
}

/// 가운데 링크 단추: 폴더가 둘이면 사슬, 셋 이상이면 점 셋 (link_glyph)
pub fn paint_hub(g: &impl Canvas, t: &Theme, r: R, folders: usize) {
    let round = r.h() / 2.0;
    // 선이 단추 둘레에서 끊겨 보이게 칸 바탕을 한 겹 두른다
    g.fill_round(r.inset(-2.0, -2.0), round + 2.0, t.pane);
    g.fill_round(r, round, t.accent);
    g.glyph(link_glyph(folders), r, false, if t.high_contrast { t.sel_text } else { ink_on(t.accent) });
}

/// 끌어 놓을 자리
pub fn paint_target(g: &impl Canvas, t: &Theme, r: R, radius: f32) {
    g.fill_round(r, radius, alpha(t.accent, 0.10));
    g.stroke_round(r.inset(0.75, 0.75), radius, t.accent, 1.5);
}

#[cfg(test)]
mod tests {
    use super::super::test_canvas::Rec;
    use super::*;
    use crate::spaces::NewSpace;

    fn made(links: &[(&str, &[&str])]) -> Spaces {
        let mut spaces = Spaces::default();
        for (folder, members) in links {
            spaces.add(NewSpace { name: folder.to_string(), folder: folder.to_string(), members: members.iter().map(|m| m.to_string()).collect() }, None);
        }
        spaces
    }

    #[test]
    fn naming_shows_the_title_even_when_the_card_is_taller_than_the_window() {
        let small = R::new(0.0, 500.0, 400.0, 640.0);
        assert!(naming_view(small, 600.0) == small);
        let tall = naming_view(R::new(0.0, 40.0, 400.0, 1500.0), 600.0);
        assert_eq!((tall.t, tall.h()), (40.0, 552.0)); // 위아래로 16씩 띄워도 창에 다 들어간다
    }

    fn apart(cells: &[R]) -> bool {
        cells.iter().enumerate().all(|(i, a)| cells[i + 1..].iter().all(|b| a.r <= b.l || b.r <= a.l || a.b <= b.t || b.b <= a.t))
    }

    #[test]
    fn two_folders_sit_on_both_sides_of_the_chain() {
        let g = group(10.0, 20.0, 600.0, 2);
        assert!(g.tiles[0].r < g.hub.l && g.hub.r < g.tiles[1].l, "the link is between them");
        assert_eq!(g.wires.len(), 1, "one line");
        assert!(g.wires[0].l < g.hub.l && g.wires[0].r > g.hub.r);
        assert!(g.add.l >= g.tiles[1].r);
        // 좁으면 더하기 칸이 아랫줄로
        let g = group(10.0, 20.0, 240.0, 2);
        assert!(g.add.t >= g.tiles[0].b && g.bottom == g.add.b);
    }

    #[test]
    fn three_or_more_folders_branch_from_the_link() {
        for (n, w) in [(3, 648.0), (6, 648.0), (32, 648.0), (3, 168.0), (2, 168.0)] {
            let g = group(10.0, 20.0, w, n);
            assert_eq!(g.tiles.len(), n);
            let mut cells = g.tiles.clone();
            cells.extend([g.add, g.hub]);
            assert!(apart(&cells), "{n} folders in {w}");
            assert!(cells.iter().all(|c| c.l >= 10.0 && c.b <= g.bottom));
            // 폴더마다 내려오는 선이 하나씩 있다
            for c in &g.tiles {
                assert!(g.wires.iter().any(|r| r.w() == WIRE && r.contains(c.cx(), c.t + 1.0)), "a line reaches every folder");
            }
        }
    }

    #[test]
    fn dropping_links_joins_or_explains() {
        let spaces = made(&[("C:\\LINK\\01", &["C:\\a", "C:\\b"]), ("C:\\LINK\\02", &["C:\\a", "C:\\b", "C:\\c"])]);
        assert_eq!(onto_folder(&spaces, "C:\\a", "c:\\A"), None, "onto itself");
        assert_eq!(onto_folder(&spaces, "C:\\b", "C:\\a"), Some(Drop::Linked), "these two are linked already");
        // 셋을 이은 링크에 함께 있어도 둘만의 링크는 만들 수 있다
        assert_eq!(onto_folder(&spaces, "C:\\c", "C:\\a"), Some(Drop::Make("C:\\a".into(), "C:\\c".into())));
        assert!(matches!(onto_folder(&spaces, "C:\\a\\deep", "C:\\a"), Some(Drop::Not(Problem::Nested(..)))));
        assert_eq!(onto_link(&spaces, "C:\\c", 0), Drop::Join(0));
        assert_eq!(onto_link(&spaces, "C:\\a", 0), Drop::Linked);
        assert!(matches!(onto_link(&spaces, "C:\\LINK\\02", 0), Drop::Not(_)));
    }

    #[test]
    fn the_tray_keeps_its_order_and_leaves_out_what_cannot_be_linked() {
        let spaces = made(&[("C:\\LINK\\01", &["C:\\a", "C:\\b"])]);
        let near = ["C:\\", "C:\\a", "C:\\LINK\\01", "c:\\A", "C:\\b"].map(String::from);
        let marks = ["D:\\far".to_string(), "C:\\b".to_string()];
        assert_eq!(tray_dirs(&[], near.clone(), &marks, &spaces), ["C:\\a", "C:\\b", "D:\\far"]);
        // 다시 읽어도 보이던 자리 그대로
        assert_eq!(tray_dirs(&["C:\\b".to_string()], near, &marks, &spaces), ["C:\\b", "C:\\a", "D:\\far"]);
        // 압축 파일을 연 탭과 그 안의 폴더는 이을 폴더가 아니다
        let zip = ["C:\\자료.zip", "C:\\자료.zip\\사진", "C:\\자료"].map(String::from);
        assert_eq!(tray_dirs(&[], zip, &[], &spaces), ["C:\\자료"]);
        let many: Vec<String> = (0..40).map(|i| format!("C:\\many{i}")).collect();
        assert_eq!(tray_dirs(&[], many, &marks, &spaces).len(), TRAY_MAX + 2);
    }

    #[test]
    fn the_hub_shows_two_or_more() {
        let g = Rec::default();
        paint_hub(&g, &Theme::LIGHT, R::new(0.0, 0.0, HUB, HUB), 2);
        paint_hub(&g, &Theme::LIGHT, R::new(0.0, 0.0, HUB, HUB), 3);
        let drawn: Vec<u16> = g.glyphs.borrow().iter().map(|(code, ..)| *code).collect();
        assert_eq!(drawn, [glyph::G_LINK, glyph::G_LINK_MANY]);
    }

    #[test]
    fn the_folder_picture_parses() {
        for d in [FOLDER_BACK, FOLDER_FRONT] {
            assert!(crate::icons::parse(d).is_ok());
        }
    }
}
