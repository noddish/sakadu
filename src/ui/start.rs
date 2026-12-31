//! 새 탭 시작 화면 ("어디로 이동할까요?"): 써 볼 기능 카드(ui::tips), 고정한 폴더(이 공간에 고정한 것과 즐겨찾기) 칸, 최근 위치, 드라이브(Windows, 내 PC 포함)·위치(맥).
//! 칸과 줄에는 이름만 보인다. 자리(start_layout), 키보드로 옮길 이웃(neighbor), 그리기(paint_start)를 두 앱이 함께 쓴다.
//! 아이콘은 각 앱이 그린다 (StartArt). 최근 위치 목록(세션의 recent)을 고치는 규칙도 여기 있다 (명령 메뉴도 이 목록을 쓴다).
//! 자리는 start_layout 한 곳에서 정해 그리기·누르기·키보드·스크롤이 같이 쓴다

use super::tips::{self, Tip};
use super::{Canvas, PaneGeom, focus_ring, hover_fill, scroll_metrics, seg_track};
use crate::draw::{Color, Font, R};
use crate::favorites::{Favorite, Favorites};
use crate::palette::{R_CTRL, R_ROW, Theme, alpha};
use crate::pane::Location;
use crate::util;

/// 세션에 남기는 최근 위치 수와 시작 화면에 보이는 수
pub const RECENT_KEEP: usize = 20;
pub const RECENT_SHOWN: usize = 8;
/// 내용 좌우 여백과 가장 넓을 때의 폭 (넓은 칸에서 카드가 한없이 늘어나지 않게)
const PAD: f32 = 16.0;
const MAX_W: f32 = 760.0;
const CARD_MIN_W: f32 = 148.0;
/// 칸: 아이콘과 이름 한 줄 (드라이브는 아래에 사용량 막대)
const CARD_H: f32 = 40.0;
const CARD_GAP: f32 = 12.0;
const CARD_R: f32 = R_CTRL;
/// 최근 위치 줄: 파일 목록과 같은 높이
const LINE_H: f32 = 28.0;
const TITLE_H: f32 = 20.0;
/// 시작 화면 영역이 이보다 낮으면 제목과 기능 카드를 그리지 않는다
const TITLE_MIN_AREA_H: f32 = 360.0;
const SECTION_H: f32 = 16.0;
const SECTION_GAP: f32 = 24.0;
const NOTE_H: f32 = 20.0;

/// 시작 화면에서 고를 수 있는 것
#[derive(Clone, PartialEq, Debug)]
pub enum StartItem {
    /// 즐겨찾기 폴더 (보이는 이름, 경로)
    Fav { name: String, path: String },
    Recent(String),
    /// 내 PC (Windows)
    Computer,
    /// StartData::drives의 번호
    Drive(usize),
    /// 써 볼 기능 (누르면 바로 해 준다)
    Tip(Tip),
}

/// 시작 화면 배치. 좌표는 지금 스크롤이 반영된 화면 좌표
pub struct StartView {
    pub title: R,
    pub heads: Vec<(&'static str, R)>,
    pub items: Vec<(StartItem, R)>,
    /// 즐겨찾기가 없을 때·찾는 글자와 맞는 게 없을 때의 안내
    pub notes: Vec<(String, R)>,
    /// 스크롤과 상관없는 내용 전체 높이
    pub height: f32,
    pub scroll: f32,
    pub area: R,
}

impl StartView {
    pub fn max_scroll(&self) -> f32 {
        (self.height - self.area.h()).max(0.0)
    }

    /// Page Up·Down은 카드 한 줄을 남기고 넘긴다
    pub fn page(&self) -> f32 {
        (self.area.h() - CARD_H).max(CARD_H)
    }

    /// 스크롤로 화면 밖에 가려진 부분은 누를 수 없다
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if !self.area.contains(x, y) {
            return None;
        }
        self.items.iter().position(|(_, r)| r.contains(x, y))
    }

    /// 키보드로 고른 항목에 위아래 8씩 여백을 둔다. 첫 항목과 기능 카드면 맨 위까지 보인다.
    /// 목록이 줄어 배치만 끝에 맞춘 경우에도 탭에 저장된 scroll에서 옮기고, 앱에서 마지막에 범위를 맞춘다
    pub fn reveal(&self, cur: usize, scroll: f32) -> Option<f32> {
        let (it, r) = self.items.get(cur)?;
        Some(if cur == 0 || matches!(it, StartItem::Tip(_)) {
            0.0
        } else if r.t - 8.0 < self.area.t {
            scroll - (self.area.t - (r.t - 8.0))
        } else if r.b + 8.0 > self.area.b {
            scroll + (r.b + 8.0 - self.area.b)
        } else {
            scroll
        })
    }
}

/// 드라이브(맥은 위치) 칸 하나: 이름과 남은·전체 바이트 (모르면 total 0: 막대 없이)
pub struct StartDrive<'a> {
    pub name: &'a str,
    pub free: u64,
    pub total: u64,
}

/// 시작 화면에 놓을 것 (앱이 자기 상태로 채운다)
pub struct StartData<'a> {
    /// 지금 작업 공간에 고정한 것
    pub pins: &'a [Favorite],
    /// 즐겨찾기 ('모든 공간')
    pub favs: &'a Favorites,
    /// 최근 위치 (최근 것이 앞)
    pub recent: &'a [String],
    /// 내 PC 칸을 둘지 (Windows)
    pub computer: bool,
    pub drives: &'a [StartDrive<'a>],
    /// 드라이브 구역의 이름 (Windows "드라이브", 맥 "위치")
    pub drives_label: &'static str,
    /// 권할 기능 (아직 써 보지 않은 것, 권하는 차례대로. 껐으면 비운다)
    pub tips: &'a [Tip],
    /// 칸 아래쪽 줄이 있는 짜임인지 (Windows #181과 새 맥 앱. 고정한 폴더가 없을 때의 안내가 다르다: 책갈피 단추가 없다)
    pub foot_row: bool,
}

/// 키보드로 옮길 쪽
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

/// 칸 안에서 시작 화면이 놓이는 곳 (경로 줄 아래 전부)
pub fn start_area(g: &PaneGeom) -> R {
    R::new(g.list.l, g.header.t, g.list.r, g.list.b)
}

/// 최근 위치의 보이는 이름 (드라이브 뿌리는 "C:")
pub fn recent_label(path: &str) -> &str {
    let n = util::file_name(path);
    if n.is_empty() { path } else { n }
}

/// 최근 위치·시작 화면에서 두 경로를 같은 폴더로 볼 때 대소문자를 가리지 않을지: Windows는 가리지 않는다.
/// 맥은 글자 그대로 본다. 대소문자를 가리는 볼륨에서는 Work와 work가 다른 폴더다 (맥 앱의 다른 경로 비교와 같다)
const FOLD_CASE: bool = cfg!(windows);

/// 두 경로가 같은 폴더인지 (fold_case: 대소문자를 가리지 않는다. 시험이 두 규칙을 다 보려고 따로 받는다)
fn same_dir(fold_case: bool, a: &str, b: &str) -> bool {
    if fold_case { util::eq_path(a, b) } else { a == b }
}

/// 다녀간 폴더를 최근 위치 맨 앞에 둔다 (같은 폴더는 한 번만, RECENT_KEEP개까지). 폴더가 아니면 그대로 두고 false
pub fn note_recent(list: &mut Vec<String>, loc: &Location) -> bool {
    note_recent_in(FOLD_CASE, list, loc)
}

fn note_recent_in(fold_case: bool, list: &mut Vec<String>, loc: &Location) -> bool {
    let Location::Dir(d) = loc else { return false };
    forget_recent_in(fold_case, list, d);
    list.insert(0, d.clone());
    list.truncate(RECENT_KEEP);
    true
}

/// 최근 위치에서 뺀다 (메뉴·지우기 키, 또는 지워진 폴더)
pub fn forget_recent(list: &mut Vec<String>, path: &str) {
    forget_recent_in(FOLD_CASE, list, path);
}

fn forget_recent_in(fold_case: bool, list: &mut Vec<String>, path: &str) {
    list.retain(|r| !same_dir(fold_case, r, path));
}

/// 카드를 cols개씩 줄지어 놓고 y를 마지막 줄 아래로 옮긴다
fn place_cards(list: Vec<StartItem>, x0: f32, y: &mut f32, cols: usize, card_w: f32, out: &mut Vec<(StartItem, R)>) {
    let rows = list.len().div_ceil(cols);
    for (i, it) in list.into_iter().enumerate() {
        let l = x0 + (i % cols) as f32 * (card_w + CARD_GAP);
        let t = *y + (i / cols) as f32 * (CARD_H + CARD_GAP);
        out.push((it, R::new(l, t, l + card_w, t + CARD_H)));
    }
    if rows > 0 {
        *y += rows as f32 * (CARD_H + CARD_GAP) - CARD_GAP;
    }
}

/// 화살표 방향의 다음 항목: ←→는 앞뒤, ↑↓는 바로 위·아래 줄에서 가로 가운데가 가장 가까운 것, Home은 첫 항목, End는 맨 아래 줄의 마지막.
/// 기능 카드는 맨 위에 보이지만 차례는 맨 뒤다 (새 탭에서 ↓·Enter로 폴더를 여는 손버릇이 그대로 통하게). ←→는 그 사이를 건너뛰지 않는다
pub fn neighbor(rects: &[R], from: usize, nav: Nav) -> usize {
    let Some(cur) = rects.get(from) else { return 0 };
    match nav {
        Nav::Left => from.checked_sub(1).filter(|&i| rects[i].t <= cur.t + 1.0).unwrap_or(from),
        Nav::Right => Some(from + 1).filter(|&i| rects.get(i).is_some_and(|r| r.t >= cur.t - 1.0)).unwrap_or(from),
        Nav::Home => 0,
        Nav::End => (0..rects.len()).reduce(|a, b| if rects[b].t >= rects[a].t - 1.0 { b } else { a }).unwrap_or(from),
        Nav::Up | Nav::Down => {
            let down = nav == Nav::Down;
            // 지금 줄과 겹치지 않는 것 중 가장 가까운 줄
            let row_t = rects
                .iter()
                .filter(|r| if down { r.t >= cur.b - 1.0 } else { r.b <= cur.t + 1.0 })
                .map(|r| r.t)
                .reduce(|a, b| if down { a.min(b) } else { a.max(b) });
            let Some(row_t) = row_t else { return from };
            let cx = cur.cx();
            let off = |r: &R| (r.cx() - cx).abs();
            rects
                .iter()
                .enumerate()
                .filter(|(_, r)| (r.t - row_t).abs() < 1.0)
                .min_by(|(_, a), (_, b)| off(a).total_cmp(&off(b)))
                .map_or(from, |(i, _)| i)
        }
    }
}

/// 기능 카드 → 제목 → 고정한 폴더 카드 → 최근 위치 줄 → 드라이브(위치) 카드. 필터 글자가 있으면 이름에 그 글자가 든 것만 (기능 카드는 숨긴다).
/// area는 시작 화면 자리(start_area), scroll은 탭의 스크롤
pub fn start_layout(area: R, filter: &str, scroll: f32, d: &StartData) -> StartView {
    // 맥에서 온 이름은 한글이 자모로 풀려(NFD) 있을 수 있어 양쪽을 합친 꼴로 맞춘다
    let needle = crate::hangul::fold(filter);
    let fits = |label: &str| needle.is_empty() || crate::hangul::fold(label).contains(&needle);
    let w = (area.w() - PAD * 2.0).clamp(0.0, MAX_W);
    let x0 = area.l + PAD;
    let top = area.t - scroll;
    let mut y = top + 16.0;
    let mut heads = Vec::new();
    // 기능 카드: 칸이 낮거나 글자로 거르는 중이면 없다 (갈 곳을 고르는 일이 먼저다)
    let mut tip_cards = Vec::new();
    if !d.tips.is_empty() && needle.is_empty() && area.h() >= TITLE_MIN_AREA_H {
        heads.push((tips::HEAD, R::new(x0, y, x0 + w, y + SECTION_H)));
        y += SECTION_H + 8.0;
        let cols = tips::columns(w, CARD_GAP);
        // 권할 것이 줄어도 카드 폭은 그대로 (하나 남은 카드가 옆으로 길어지지 않게)
        let card_w = ((w - CARD_GAP * (cols - 1) as f32) / cols as f32).max(0.0);
        for (i, tip) in d.tips.iter().take(cols).enumerate() {
            let l = x0 + i as f32 * (card_w + CARD_GAP);
            tip_cards.push((StartItem::Tip(*tip), R::new(l, y, l + card_w, y + tips::CARD_H)));
        }
        y += tips::CARD_H + SECTION_GAP;
    }
    let title = if area.h() >= TITLE_MIN_AREA_H { R::new(x0, y, x0 + w, y + TITLE_H) } else { R::new(x0, y, x0 + w, y) };
    if title.h() > 0.0 {
        y += TITLE_H + 12.0;
    }
    let cols = (((w + CARD_GAP) / (CARD_MIN_W + CARD_GAP)).floor() as usize).clamp(1, 4);
    let card_w = ((w - CARD_GAP * (cols - 1) as f32) / cols as f32).max(0.0);
    let mut items = Vec::new();
    let mut notes = Vec::new();
    // 이 공간에 고정한 폴더가 먼저, 그 뒤에 '모든 공간'(즐겨찾기)의 폴더. 둘 다에 있으면 한 번만
    let pins = d.pins;
    let common = d.favs.items.iter().chain(d.favs.groups.iter().flat_map(|g| &g.items))
        .filter(|f| f.is_dir && !pins.iter().any(|p| same_dir(FOLD_CASE, &p.path, &f.path)));
    // 최근 위치마다 고정 목록과 즐겨찾기를 다시 대조하지 않도록, 이름으로 거르기 전의 폴더를 한 번 모은다
    let fav_dirs: Vec<_> = pins.iter().filter(|f| f.is_dir).chain(common).collect();
    let favs: Vec<StartItem> = fav_dirs.iter().filter(|f| fits(&f.name)).map(|f| StartItem::Fav { name: f.name.clone(), path: f.path.clone() }).collect();
    if !favs.is_empty() || needle.is_empty() {
        heads.push(("이 공간에 고정", R::new(x0, y, x0 + w, y + SECTION_H)));
        y += SECTION_H + 4.0;
        if favs.is_empty() {
            // 칸 아래쪽 줄이 있는 짜임(Windows, #181)에는 책갈피 단추가 없다
            let note = if d.foot_row { "끌어 놓거나 우클릭해서 고정한 폴더가 여기에 보여요" } else { "경로 오른쪽 책갈피로 고정한 폴더가 여기에 카드로 보여요" };
            notes.push((note.to_string(), R::new(x0, y, x0 + w, y + NOTE_H)));
            y += NOTE_H;
        }
        place_cards(favs, x0, &mut y, cols, card_w, &mut items);
        y += SECTION_GAP;
    }

    // 즐겨찾기에 있는 폴더는 위 카드로 이미 보이니 빼고
    let recent: Vec<StartItem> = d
        .recent
        .iter()
        .filter(|r| !fav_dirs.iter().any(|f| same_dir(FOLD_CASE, &f.path, r)))
        .filter(|r| fits(recent_label(r)))
        .take(RECENT_SHOWN)
        .map(|r| StartItem::Recent(r.clone()))
        .collect();
    if !recent.is_empty() {
        heads.push(("최근 위치", R::new(x0, y, x0 + w, y + SECTION_H)));
        y += SECTION_H + 4.0;
        for it in recent {
            items.push((it, R::new(x0, y, x0 + w, y + LINE_H)));
            y += LINE_H;
        }
        y += SECTION_GAP;
    }

    let mut drives = Vec::new();
    if d.computer && fits("내 PC") {
        drives.push(StartItem::Computer);
    }
    drives.extend(d.drives.iter().enumerate().filter(|(_, dr)| fits(dr.name)).map(|(i, _)| StartItem::Drive(i)));
    if !drives.is_empty() {
        heads.push((d.drives_label, R::new(x0, y, x0 + w, y + SECTION_H)));
        y += SECTION_H + 4.0;
        place_cards(drives, x0, &mut y, cols, card_w, &mut items);
        y += SECTION_GAP;
    }

    if items.is_empty() && !needle.is_empty() {
        notes.push((format!("필터 ‘{filter}’에 맞는 위치가 없어요"), R::new(x0, y, x0 + w, y + NOTE_H)));
        y += NOTE_H;
    }
    items.extend(tip_cards);
    StartView { title, heads, items, notes, height: y - top, scroll, area }
}

/// 시작 화면의 아이콘을 그리는 쪽 (Windows: 시스템 아이콘 목록, 맥: Finder 아이콘)
pub trait StartArt<G: Canvas> {
    /// 항목의 16×16 아이콘
    fn icon(&mut self, g: &mut G, t: &Theme, item: &StartItem, r: R);
}

/// 그리기. drives: 배치할 때 쓴 드라이브(위치), hovered: 마우스가 올라간 항목, focus: 키보드 초점 테두리를 그릴 항목
pub fn paint_start<G: Canvas>(g: &mut G, art: &mut impl StartArt<G>, t: &Theme, v: &StartView, drives: &[StartDrive], hovered: Option<usize>, focus: Option<usize>) {
    g.clip(v.area);
    if v.title.h() > 0.0 {
        g.text("어디로 이동할까요?", v.title, Font::Title, t.text);
    }
    for (label, r) in &v.heads {
        g.text(label, *r, Font::Label, t.faint);
    }
    for (s, r) in &v.notes {
        g.text(s, *r, Font::Small, t.faint);
    }
    let focus = focus.map(|f| f.min(v.items.len().saturating_sub(1)));
    for (i, (it, r)) in v.items.iter().enumerate() {
        let r = *r;
        if r.b < v.area.t || r.t > v.area.b {
            continue;
        }
        let hot = hovered == Some(i);
        let iy = r.t + (r.h() - 16.0) / 2.0;
        let ic = R::new(r.l + 12.0, iy, r.l + 28.0, iy + 16.0);
        let radius = if let StartItem::Tip(tip) = it {
            tips::paint_card(g, t, *tip, r, hot);
            CARD_R
        } else if let StartItem::Recent(path) = it {
            if hot {
                g.fill_round(r, R_ROW, hover_fill(t));
            }
            art.icon(g, t, it, ic);
            let name = recent_label(path);
            // 이름이 먼저다: 위치가 짧으면 남는 폭을 이름이 다 쓴다 (위치가 길 때만 6:4). 위치가 뜰 때 이름이 줄지 않게 늘 위치만큼 빼고 잰다
            let room = r.w() - 36.0 - 8.0;
            let parent_w = util::parent(path).map_or(0.0, |p| g.measure(&p, Font::Path).ceil() + 1.0 + 12.0);
            let nw = (g.measure(name, Font::Normal) + 4.0).min((room - parent_w).max(room * 0.6));
            g.text(name, R::new(r.l + 36.0, r.t, r.l + 36.0 + nw, r.b), Font::Normal, t.text);
            // 어디 있는 폴더인지는 마우스를 올리거나 키보드로 고른 줄에만 (길면 가운데를 줄인다)
            if (hot || focus == Some(i))
                && let Some(parent) = util::parent(path)
            {
                g.text(&parent, R::new(r.l + 36.0 + nw + 12.0, r.t, r.r - 8.0, r.b), Font::Path, t.faint);
            }
            R_ROW
        } else {
            // 칸: 옅은 면에 아이콘과 이름 한 줄, 올리면 한 단계 진한 면 (고대비에서는 테두리)
            g.fill_round(r, CARD_R, seg_track(t));
            if hot {
                g.fill_round(r, CARD_R, hover_fill(t));
            }
            if t.high_contrast {
                g.stroke_round(r.inset(0.5, 0.5), CARD_R, t.border, 1.0);
            }
            let name_r = R::new(r.l + 36.0, r.t, r.r - 12.0, r.b);
            match it {
                StartItem::Fav { name, .. } => {
                    art.icon(g, t, it, ic);
                    g.text(name, name_r, Font::Normal, t.text);
                }
                StartItem::Computer => {
                    art.icon(g, t, it, ic);
                    g.text("내 PC", name_r, Font::Normal, t.text);
                }
                StartItem::Drive(di) => {
                    if let Some(d) = drives.get(*di) {
                        art.icon(g, t, it, ic);
                        g.text(d.name, name_r, Font::Normal, t.text);
                        if let Some(used) = drive_used(d.free, d.total) {
                            paint_gauge(g, t, R::new(r.l + 12.0, r.b - 8.0, r.r - 12.0, r.b - 4.0), used);
                        }
                    }
                }
                StartItem::Recent(_) | StartItem::Tip(_) => {}
            }
            CARD_R
        };
        if focus == Some(i) {
            focus_ring(g, t, r, radius);
        }
    }
    g.unclip();
    // 넘치면 목록처럼 오른쪽에 스크롤 손잡이 (보이기만 한다. 휠·Page Up/Down으로 움직인다)
    if let Some((_, thumb)) = scroll_metrics(v.area, v.height, v.scroll) {
        g.fill_round(thumb, 3.0, t.thumb);
    }
}

/// 드라이브를 쓴 비율 (0~1): 줄이기 전의 바이트로 셈한다. 전체 용량을 모르면(0) None, 남은 용량이 0이면 1
pub fn drive_used(free: u64, total: u64) -> Option<f32> {
    (total > 0).then(|| (1.0 - free as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

/// 쓴 만큼 채운 막대 (시작 화면의 드라이브 칸과 내 PC 목록의 크기 칸이 함께 쓴다). 거의 찼으면(90% 넘게) 빨간색
pub fn paint_gauge(g: &impl Canvas, t: &Theme, bar: R, used: f32) {
    let radius = bar.h() / 2.0;
    g.fill_round(bar, radius, alpha(t.text, 0.10));
    if used > 0.0 {
        let fill = if used > 0.9 { Color { r: 0.80, g: 0.20, b: 0.16, a: 1.0 } } else { t.faint };
        g.fill_round(R::new(bar.l, bar.t, bar.l + bar.w() * used.min(1.0), bar.b), radius, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 카드 세 개짜리 두 줄(마지막 줄은 하나) 아래에 넓은 줄 두 개
    fn sample() -> Vec<R> {
        let card = |c: f32, row: f32| R::new(c * 110.0, row * 70.0, c * 110.0 + 100.0, row * 70.0 + 60.0);
        vec![card(0.0, 0.0), card(1.0, 0.0), card(2.0, 0.0), card(0.0, 1.0), R::new(0.0, 150.0, 320.0, 182.0), R::new(0.0, 182.0, 320.0, 214.0)]
    }

    #[test]
    fn start_hits_and_keyboard_scroll_follow_the_visible_area() {
        let v = StartView {
            title: R::default(), heads: Vec::new(), notes: Vec::new(),
            items: sample().into_iter().map(|r| (StartItem::Computer, r)).collect(),
            height: 240.0, scroll: 80.0, area: R::new(0.0, 40.0, 320.0, 170.0),
        };
        assert_eq!((v.max_scroll(), v.page()), (110.0, 90.0));
        assert_eq!(v.hit(120.0, 39.0), None);
        assert_eq!(v.hit(120.0, 40.0), Some(1));
        assert_eq!(v.hit(105.0, 45.0), None);
        assert_eq!(v.hit(30.0, 169.0), Some(4));
        assert_eq!(v.hit(30.0, 170.0), None);
        assert_eq!(v.reveal(0, v.scroll), Some(0.0));
        assert_eq!(v.reveal(1, v.scroll), Some(32.0));
        assert_eq!(v.reveal(3, v.scroll), Some(80.0));
        assert_eq!(v.reveal(4, v.scroll), Some(100.0));
        assert_eq!(v.reveal(6, v.scroll), None);
    }

    #[test]
    fn arrows_move_between_cards_and_rows() {
        let r = sample();
        assert_eq!(neighbor(&r, 1, Nav::Right), 2);
        assert_eq!(neighbor(&r, 5, Nav::Right), 5, "stops at the end");
        assert_eq!(neighbor(&r, 0, Nav::Left), 0, "stops at the start");
        assert_eq!(neighbor(&r, 1, Nav::Down), 3, "the only card below");
        assert_eq!(neighbor(&r, 2, Nav::Down), 3);
        assert_eq!(neighbor(&r, 3, Nav::Down), 4, "down into the rows");
        assert_eq!(neighbor(&r, 4, Nav::Down), 5);
        assert_eq!(neighbor(&r, 5, Nav::Down), 5, "nothing below the last row");
        assert_eq!(neighbor(&r, 4, Nav::Up), 3);
        assert_eq!(neighbor(&r, 3, Nav::Up), 0, "the card straight above");
        assert_eq!(neighbor(&r, 0, Nav::Up), 0);
        assert_eq!(neighbor(&r, 3, Nav::End), 5);
        assert_eq!(neighbor(&r, 4, Nav::Home), 0);
        assert_eq!(neighbor(&[], 0, Nav::Down), 0, "nothing to move to");
    }

    #[test]
    fn recent_label_keeps_drive_roots_readable() {
        if cfg!(windows) {
            assert_eq!(recent_label("C:\\Users\\a\\문서"), "문서");
            assert_eq!(recent_label("D:\\"), "D:");
        } else {
            assert_eq!(recent_label("/Users/a/문서"), "문서");
            assert_eq!(recent_label("/"), "/");
        }
    }

    /// 최근 위치: 다녀간 폴더가 맨 앞, 같은 폴더는 한 번만, RECENT_KEEP개까지. 폴더가 아니면 남기지 않는다.
    /// Windows 규칙(대소문자만 다르면 같은 폴더)으로 본다
    #[test]
    fn recent_list_keeps_the_latest_once() {
        let mut list = Vec::new();
        for i in 0..RECENT_KEEP + 3 {
            assert!(note_recent_in(true, &mut list, &Location::Dir(format!("/r/{i}"))));
        }
        assert_eq!(list.len(), RECENT_KEEP);
        assert_eq!(list[0], format!("/r/{}", RECENT_KEEP + 2));
        assert!(note_recent_in(true, &mut list, &Location::Dir("/R/5".into())));
        assert_eq!(list[0], "/R/5");
        assert_eq!(list.iter().filter(|p| p.eq_ignore_ascii_case("/r/5")).count(), 1);
        assert!(!note_recent_in(true, &mut list, &Location::Start));
        assert_eq!(list[0], "/R/5");
        forget_recent_in(true, &mut list, "/r/5");
        assert!(!list.iter().any(|p| p.eq_ignore_ascii_case("/r/5")));
    }

    /// 맥 규칙: 대소문자를 가리는 볼륨에서는 Work와 work가 다른 폴더라 둘 다 남고, 빼기도 글자 그대로 맞는 것만 뺀다.
    /// 앱이 쓰는 note_recent·forget_recent는 Windows에서 Windows 규칙, 맥에서 맥 규칙을 따른다
    #[test]
    fn recent_list_case_rule_follows_the_platform() {
        let mut list = Vec::new();
        note_recent_in(false, &mut list, &Location::Dir("/x/Work".into()));
        note_recent_in(false, &mut list, &Location::Dir("/x/work".into()));
        assert_eq!(list, ["/x/work", "/x/Work"]);
        note_recent_in(false, &mut list, &Location::Dir("/x/Work".into()));
        assert_eq!(list, ["/x/Work", "/x/work"], "the same spelling still moves to the front once");
        forget_recent_in(false, &mut list, "/x/WORK");
        assert_eq!(list.len(), 2, "no folder spelled that way");
        forget_recent_in(false, &mut list, "/x/work");
        assert_eq!(list, ["/x/Work"]);

        let mut list = Vec::new();
        note_recent(&mut list, &Location::Dir("/x/Work".into()));
        note_recent(&mut list, &Location::Dir("/x/work".into()));
        assert_eq!(list.len(), if cfg!(windows) { 1 } else { 2 });
        forget_recent(&mut list, "/x/WORK");
        assert_eq!(list.len(), if cfg!(windows) { 0 } else { 2 });
    }

    /// 고정한 폴더는 카드로 한 번만, 최근 위치는 고정한 폴더를 빼고, 드라이브 구역 이름은 앱이 정한다. 필터에 맞는 것만
    #[test]
    fn layout_places_pins_recent_and_drives() {
        let f = |name: &str, path: &str, is_dir: bool| Favorite { name: name.into(), path: path.into(), is_dir };
        let pins = [f("업무", "/w/업무", true), f("메모.md", "/w/메모.md", false)];
        let favs = Favorites { items: vec![f("업무", "/w/업무", true), f("사진", "/w/사진", true)], groups: Vec::new() };
        let recent = ["/w/업무".to_string(), "/w/다운로드".to_string()];
        let drives = [StartDrive { name: "홈", free: 0, total: 0 }, StartDrive { name: "외장 디스크", free: 1, total: 4 }];
        let d = StartData { pins: &pins, favs: &favs, recent: &recent, computer: false, drives: &drives, drives_label: "위치", tips: &[], foot_row: false };
        let area = R::new(0.0, 0.0, 700.0, 600.0);
        let v = start_layout(area, "", 0.0, &d);
        let kinds: Vec<&StartItem> = v.items.iter().map(|(it, _)| it).collect();
        assert_eq!(
            kinds,
            [
                &StartItem::Fav { name: "업무".into(), path: "/w/업무".into() },
                &StartItem::Fav { name: "사진".into(), path: "/w/사진".into() },
                &StartItem::Recent("/w/다운로드".into()),
                &StartItem::Drive(0),
                &StartItem::Drive(1),
            ]
        );
        assert_eq!(v.heads.iter().map(|h| h.0).collect::<Vec<_>>(), ["이 공간에 고정", "최근 위치", "위치"]);
        assert!(v.title.h() > 0.0 && v.height > 0.0 && v.height < area.h());
        // 필터: 이름에 그 글자가 든 것만, 없으면 안내
        let v = start_layout(area, "디스크", 0.0, &d);
        assert_eq!(v.items.iter().map(|(it, _)| it.clone()).collect::<Vec<_>>(), [StartItem::Drive(1)]);
        let v = start_layout(area, "없는 이름", 0.0, &d);
        assert!(v.items.is_empty() && v.notes.len() == 1);
        // 스크롤하면 모두 그만큼 위로
        let a = start_layout(area, "", 0.0, &d);
        let b = start_layout(area, "", 30.0, &d);
        assert_eq!(a.items[2].1.t - 30.0, b.items[2].1.t);
    }

    /// 기능 카드: 제목 위에 폭만큼(셋까지) 놓이고, 차례는 맨 뒤라 새 탭에서 ↓·Enter로 폴더를 여는 손버릇이 그대로다.
    /// 거르는 중이거나 칸이 낮으면 없다
    #[test]
    fn tip_cards_sit_on_top_but_come_last() {
        let pins = [Favorite { name: "업무".into(), path: "/w/업무".into(), is_dir: true }];
        let favs = Favorites::default();
        let drives = [StartDrive { name: "홈", free: 0, total: 0 }];
        let left = [Tip::Split, Tip::Find, Tip::Top, Tip::Link];
        let d = StartData { pins: &pins, favs: &favs, recent: &[], computer: false, drives: &drives, drives_label: "위치", tips: &left, foot_row: true };
        let area = R::new(0.0, 0.0, 700.0, 600.0);
        let v = start_layout(area, "", 0.0, &d);
        assert_eq!(v.heads[0].0, tips::HEAD);
        let shown = |v: &StartView| v.items.iter().filter_map(|(it, _)| if let StartItem::Tip(t) = it { Some(*t) } else { None }).collect::<Vec<_>>();
        assert_eq!(shown(&v), left[..3], "three at most, in order");
        assert!(matches!(v.items[0].0, StartItem::Fav { .. }), "the first arrow key still lands on a folder");
        let rects: Vec<R> = v.items.iter().map(|(_, r)| *r).collect();
        assert!(rects[2].b < v.title.t && rects[2].t == rects[4].t && rects[4].r <= area.r - PAD);
        // 키보드: 첫 폴더에서 ↑로 카드에, ↓로 돌아온다. ←→는 맨 아래와 맨 위를 건너뛰지 않고, End는 맨 아래 줄
        assert_eq!(neighbor(&rects, 0, Nav::Up), 2);
        assert_eq!(neighbor(&rects, 3, Nav::Down), 0);
        assert_eq!((neighbor(&rects, 1, Nav::Right), neighbor(&rects, 2, Nav::Left)), (1, 2));
        assert_eq!((neighbor(&rects, 2, Nav::Right), neighbor(&rects, 4, Nav::End), neighbor(&rects, 4, Nav::Home)), (3, 1, 0));
        assert_eq!(v.reveal(4, 50.0), Some(0.0), "a card shows from the very top");
        // 좁은 칸은 들어가는 만큼
        assert_eq!(shown(&start_layout(R::new(0.0, 0.0, 420.0, 600.0), "", 0.0, &d)).len(), 2);
        assert_eq!(shown(&start_layout(R::new(0.0, 0.0, 200.0, 600.0), "", 0.0, &d)).len(), 1);
        assert!(shown(&start_layout(area, "업", 0.0, &d)).is_empty(), "filtering is about places");
        assert!(shown(&start_layout(R::new(0.0, 0.0, 700.0, 300.0), "", 0.0, &d)).is_empty(), "a low pane keeps the room for places");
        let none = start_layout(area, "", 0.0, &StartData { tips: &[], ..d });
        assert!(shown(&none).is_empty() && none.heads[0].0 == "이 공간에 고정" && none.title.t == 16.0, "nothing left to try: as before");
    }

    #[test]
    fn filtering_out_a_pinned_alias_does_not_restore_it_in_recent() {
        let path = if cfg!(windows) { "C:\\work" } else { "/work" };
        let pins = [Favorite { name: "업무".into(), path: path.into(), is_dir: true }];
        let d = StartData { pins: &pins, favs: &Favorites::default(), recent: &[path.into()], computer: false, drives: &[], drives_label: "위치", tips: &[], foot_row: false };
        let v = start_layout(R::new(0.0, 0.0, 700.0, 600.0), "work", 0.0, &d);
        assert!(v.items.is_empty());
    }

    /// 고정한 폴더가 없을 때의 안내는 짜임을 따른다: 아래쪽 줄이 있는 짜임(Windows, 새 맥 앱)에는 책갈피 단추가 없다
    #[test]
    fn empty_pins_note_follows_the_chrome() {
        let favs = Favorites { items: Vec::new(), groups: Vec::new() };
        let note = |foot_row: bool| {
            let d = StartData { pins: &[], favs: &favs, recent: &[], computer: false, drives: &[], drives_label: "위치", tips: &[], foot_row };
            start_layout(R::new(0.0, 0.0, 700.0, 600.0), "", 0.0, &d).notes.into_iter().map(|(s, _)| s).collect::<Vec<_>>()
        };
        assert_eq!(note(true), ["끌어 놓거나 우클릭해서 고정한 폴더가 여기에 보여요"]);
        assert_eq!(note(false), ["경로 오른쪽 책갈피로 고정한 폴더가 여기에 카드로 보여요"]);
    }

    /// 고정한 폴더와 최근 위치에서 겹친 것 빼기도 같은 폴더 규칙을 따른다: Windows는 대소문자만 다르면 하나로,
    /// 맥은 Work와 work를 다른 폴더로 둘 다 보인다
    #[test]
    fn layout_dedup_follows_the_case_rule() {
        let f = |name: &str, path: &str| Favorite { name: name.into(), path: path.into(), is_dir: true };
        let pins = [f("Work", "/w/Work")];
        let favs = Favorites { items: vec![f("work", "/w/work")], groups: Vec::new() };
        let recent = ["/w/WORK".to_string()];
        let d = StartData { pins: &pins, favs: &favs, recent: &recent, computer: false, drives: &[], drives_label: "위치", tips: &[], foot_row: false };
        let v = start_layout(R::new(0.0, 0.0, 700.0, 600.0), "", 0.0, &d);
        let kinds: Vec<StartItem> = v.items.into_iter().map(|(it, _)| it).collect();
        let work = StartItem::Fav { name: "Work".into(), path: "/w/Work".into() };
        if cfg!(windows) {
            assert_eq!(kinds, [work]);
        } else {
            assert_eq!(kinds, [work, StartItem::Fav { name: "work".into(), path: "/w/work".into() }, StartItem::Recent("/w/WORK".into())]);
        }
    }
}
