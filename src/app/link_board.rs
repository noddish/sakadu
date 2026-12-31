//! 설정 › 링크: 폴더 그림을 끌어 서로 잇는 판. 위에는 '폴더'(열어 둔 탭, 고정한 곳, 즐겨찾기 …), 그 아래에 링크마다 이은 그림 하나.
//! 폴더를 다른 폴더에 놓으면 그 자리에서 링크가 생기고, 링크에 놓으면 그 링크에 더해진다. 끌지 않고 누르면 골라 두었다가
//! 한꺼번에 잇는다 (키보드도 같다). 자리·그리기·놓는 규칙은 sakadu::ui::link_board

use super::settings_ui::{Ctl, Item, Row, SET_TOP, SetHit, Widget, button_w, row, row_status};
use super::*;
use sakadu::ui::link_board::{self as board, Drop, Look};

/// 그림판 카드의 안쪽 여백, 링크 이름 줄의 높이
const PAD: f32 = 16.0;
const HEAD_H: f32 = 44.0;
const CTL_H: f32 = 28.0;
const BTN_GAP: f32 = 8.0;
/// 끌고 있는 그림 옆에 뜨는 링크 단추
const BADGE: f32 = 24.0;
/// 끌고 있을 때 내용이 보이는 자리의 위아래 끝에서 이만큼 안이면 쪽을 민다
const EDGE: f32 = 36.0;

impl App {
    /// '폴더' 판에 보일 폴더들: 보이던 것 다음에 열어 둔 탭, 고정한 곳, 즐겨찾기, 지금 보는 폴더 안의 폴더, 사용자 폴더 차례로 (디스크에 묻지 않는다)
    pub(super) fn board_tray(&self, kept: &[String]) -> Vec<String> {
        let order = std::iter::once(self.active).chain((0..self.layout.count()).filter(|p| *p != self.active));
        let tabs = order.flat_map(|p| self.panes[p].tabs.iter()).filter_map(|t| t.loc.dir().map(String::from));
        let dirs = |list: &[crate::favorites::Favorite]| list.iter().filter(|f| f.is_dir).map(|f| f.path.clone()).collect::<Vec<_>>();
        let pins = dirs(self.pins());
        let favs = std::iter::once(dirs(&self.favs.items)).chain(self.favs.groups.iter().map(|g| dirs(&g.items))).flatten();
        // 지금 보는 폴더 안의 폴더들: 나란히 있는 폴더를 잇는 일이 가장 많다 (읽어 둔 목록에서. 링크 구역의 것은 뺀다)
        let here = self.panes[self.active].tab();
        let inside = (0..here.view.len()).filter_map(|vi| here.entry_at(vi)).filter(|e| e.is_dir() && e.zone == 0).filter_map(|e| here.path_of(e));
        let known = self.places.known.iter().map(|(_, d)| d.path.clone());
        board::tray_dirs(kept, tabs.chain(pins).chain(favs).chain(inside).chain(known), self.space_marks.list(), &self.spaces)
    }

    /// 그림판 전체를 y부터 l..r에 놓는다. 아래 끝을 돌려준다
    pub(super) fn board_items(&self, items: &mut Vec<Item>, index: &mut usize, l: f32, r: f32, mut y: f32) -> f32 {
        let Some(s) = &self.settings else { return y };
        // 폴더 판. 둘 이상 골라 두었으면 머리 오른쪽에 한꺼번에 잇는 단추
        items.push(Item::Header(R::new(l + 4.0, y, r, y + CTL_H), "폴더".into()));
        let picked = self.space_marks.len();
        if picked >= 2 {
            let label = format!("{picked}개 연결하기");
            items.push(Item::Button { r: R::new(r - button_w(&self.gfx, &label), y, r, y + CTL_H), label, chevron: false, hit: SetHit::Ctl(Ctl::MarksMake, 0) });
        }
        y += CTL_H + 4.0;
        let (tiles, add) = board::tray(l + PAD, y + 12.0, r - l - 2.0 * PAD, s.board_dirs.len());
        items.push(Item::Card(R::new(l, y, r, add.b + 12.0)));
        for (i, (dir, tile)) in s.board_dirs.iter().zip(tiles).enumerate().take(u8::MAX as usize) {
            items.push(Item::Folder { r: tile, path: dir.clone(), on: self.space_marks.contains(dir), hit: SetHit::Ctl(Ctl::BoardPick(i as u8), 0) });
        }
        items.push(Item::AddFolder { r: add, hit: SetHit::Ctl(Ctl::MarkAdd, 0) });
        y = add.b + 12.0 + 20.0;
        for k in 0..self.spaces.list().len().min(u8::MAX as usize) {
            y = self.link_items(items, index, k, l, r, y) + 20.0;
        }
        y
    }

    /// 링크 k의 카드: 이름과 단추, 그 아래 이은 그림
    fn link_items(&self, items: &mut Vec<Item>, index: &mut usize, k: usize, l: f32, r: f32, y: f32) -> f32 {
        let (Some(s), Some(sp)) = (&self.settings, self.spaces.get(k)) else { return y };
        let id = k as u8;
        let gone = s.space_gone.get(k).copied().unwrap_or(false);
        let g = &self.gfx;
        let mut parts = Vec::new();
        // 오른쪽 단추부터 놓고 남은 폭을 이름에 준다
        let open = if gone { ("다시 고르기…", Ctl::SpacePick(id)) } else { ("열기", Ctl::SpaceOpen(id)) };
        let mid = y + 8.0 + HEAD_H / 2.0;
        let (t, b) = (mid - CTL_H / 2.0, mid + CTL_H / 2.0);
        let mut x = r - PAD;
        for (label, ctl) in [("끊기…", Ctl::SpaceEnd(id)), open] {
            let w = button_w(g, label);
            parts.push(Item::Button { r: R::new(x - w, t, x, b), label: label.into(), chevron: false, hit: SetHit::Ctl(ctl, 0) });
            x -= w + BTN_GAP;
        }
        // 단추는 놓은 차례(오른쪽부터)가 아니라 보이는 차례로 초점이 간다
        parts.reverse();
        let nl = l + PAD - 8.0;
        let editing = self.edit_mode == EditMode::LinkTitle(k);
        let most = (x - BTN_GAP - nl).max(60.0);
        let w = if editing { most.min(320.0) } else { (g.measure(&sp.name, Font::Strong) + 16.0).clamp(40.0, most) };
        let title = R::new(nl, t, nl + w, b);
        parts.insert(0, Item::LinkTitle { r: title, text: sp.name.clone(), editing, hit: SetHit::Ctl(Ctl::SpaceRename(id), 0) });
        if gone && !editing {
            parts.push(Item::Status(R::new(title.r + 8.0, t, x, b), "찾을 수 없어요".into()));
        }
        let pic = board::group(l + PAD, y + 8.0 + HEAD_H, r - l - 2.0 * PAD, sp.members.len());
        parts.extend(pic.wires.iter().map(|w| Item::Wire(*w)));
        parts.push(Item::Hub { r: pic.hub, folders: sp.members.len() });
        for (m, (member, tile)) in sp.members.iter().zip(&pic.tiles).enumerate().take(u8::MAX as usize) {
            parts.push(Item::Folder { r: *tile, path: member.clone(), on: false, hit: SetHit::Ctl(Ctl::SpaceMember(id, m as u8), 0) });
        }
        parts.push(Item::AddFolder { r: pic.add, hit: SetHit::Ctl(Ctl::SpaceAdd(id), 0) });
        let mut bottom = pic.bottom + 12.0;
        // 함께 볼 폴더(#168)가 모두 빠져 구역에서 볼 수 없게 된 파일: 어디 있는지 알려 준다
        if let Some(n) = s.space_unseen.get(k).copied().filter(|n| *n > 0) {
            parts.push(Item::Divider(R::new(l + PAD, bottom, r - PAD, bottom + 1.0)));
            let hidden: Row = row_status(
                format!("어디에도 안 보이는 항목 {n}개"),
                "확인해 주세요",
                "",
                Widget::Button("열기".into(), Ctl::SpaceUnseen(id), 0),
            );
            self.lay_rows(&mut parts, vec![hidden], index, l, r, &mut bottom);
        }
        let card = R::new(l, y, r, bottom);
        items.push(Item::Card(card));
        items.extend(parts);
        items.push(Item::Land { r: card, link: k });
        bottom
    }

    /// 그림판 아래의 줄들: 함께 보기를 켜고 끄기, 기록 되돌리기
    pub(super) fn board_rows(&self, undo: bool) -> Vec<Row> {
        let mut rows = Vec::new();
        // 링크 함께 보기 (#168): 보기 방식 메뉴의 체크 줄과 같은 값. 그 줄처럼 링크가 하나라도 있을 때만
        if !self.spaces.is_empty() {
            rows.push(row("링크 함께 보기", "", Widget::Toggle(self.look.link_zones, Ctl::LinkZones)));
        }
        if undo {
            rows.push(row("전 기록으로 되돌리기", "", Widget::Button("되돌리기…".into(), Ctl::SpacesUndo, 0)));
        }
        rows
    }

    /// 링크 i의 이름 자리. 그 카드가 없거나 보이는 자리 밖으로 밀려났으면 None
    pub(super) fn link_title_rect(&self, i: usize) -> Option<R> {
        let (items, _) = self.settings_items();
        items.iter().find_map(|item| match item {
            Item::LinkTitle { r, hit: SetHit::Ctl(Ctl::SpaceRename(k), _), .. } if *k as usize == i && r.t >= SET_TOP && r.b <= self.h => Some(*r),
            _ => None,
        })
    }

    /// 링크 i의 이름을 그 자리에서 고친다. 카드가 창 밖이면 보이게 민다 (이름 자리가 먼저)
    pub(super) fn begin_link_title(&mut self, i: usize) {
        let Some(name) = self.spaces.get(i).map(|s| s.name.clone()) else { return };
        let (items, _) = self.settings_items();
        let Some(card) = items.iter().find_map(|item| match item {
            Item::Land { r, link } if *link == i => Some(*r),
            _ => None,
        }) else {
            return;
        };
        self.settings_scroll_into_view(board::naming_view(card, self.settings_view_h()));
        self.focus_setting(Ctl::SpaceRename(i.min(u8::MAX as usize) as u8));
        self.edit_label(EditMode::LinkTitle(i), &name);
    }

    /// 그림의 폴더
    fn board_path(&self, ctl: Ctl) -> Option<&String> {
        match ctl {
            Ctl::BoardPick(i) => self.settings.as_ref()?.board_dirs.get(i as usize),
            Ctl::SpaceMember(k, m) => self.spaces.get(k as usize)?.members.get(m as usize),
            _ => None,
        }
    }

    /// 폴더 그림을 눌렀다: 끌지 그대로 뗄지 기다린다
    pub(super) fn board_press(&mut self, ctl: Ctl, x: f32, y: f32) {
        self.drag = Drag::BoardPress { ctl, x, y };
        unsafe { SetCapture(self.hwnd) };
    }

    /// 끌지 않고 뗐다: 판의 폴더는 골라 두거나 풀고, 이은 폴더는 메뉴
    pub(super) fn board_click(&mut self, ctl: Ctl, x: f32, y: f32) {
        self.settings_ctl(ctl, 0, x, y);
    }

    /// 판의 폴더를 골라 두거나 푼다 (우클릭 메뉴의 '연결할 폴더로 표시'와 같은 목록)
    pub(super) fn board_pick(&mut self, i: usize) {
        let Some(dir) = self.settings.as_ref().and_then(|s| s.board_dirs.get(i).cloned()) else { return };
        if !self.space_marks.unmark(&dir)
            && let Err(problem) = self.space_marks.mark(&dir, &self.spaces)
        {
            return self.settings_note(problem.text());
        }
        self.clear_settings_note();
    }

    /// 폴더 그림을 끈다
    pub(super) fn board_drag(&mut self, x: f32, y: f32) {
        let (ctl, gx, gy) = match self.drag {
            Drag::BoardPress { ctl, x: x0, y: y0 } => {
                if (x - x0).abs() <= strip_drag::DRAG_START && (y - y0).abs() <= strip_drag::DRAG_START {
                    return;
                }
                let Some(tile) = self.board_tile(ctl) else { return };
                (ctl, x0 - tile.l, y0 - tile.t)
            }
            Drag::BoardMove { ctl, gx, gy, .. } => (ctl, gx, gy),
            _ => return,
        };
        // 창 끝으로 가져가면 그쪽을 더 보여 준다
        if y < SET_TOP + EDGE {
            self.settings_wheel(-12.0);
        } else if y > self.h - EDGE {
            self.settings_wheel(12.0);
        }
        self.drag = Drag::BoardMove { ctl, x, y, gx, gy };
        self.invalidate();
    }

    /// 그림 칸의 지금 자리
    fn board_tile(&self, ctl: Ctl) -> Option<R> {
        let (items, _) = self.settings_items();
        items.iter().find_map(|item| match item {
            Item::Folder { r, hit, .. } if *hit == SetHit::Ctl(ctl, 0) => Some(*r),
            _ => None,
        })
    }

    /// (x, y)에 놓으면 되는 일과 그 자리. 놓을 곳이 아니면 None
    fn board_target(&self, ctl: Ctl, x: f32, y: f32) -> Option<(R, Drop)> {
        // 쪽 이름 줄 밑으로 밀려 들어간 것 위에는 놓지 못한다
        if y < SET_TOP {
            return None;
        }
        let dir = self.board_path(ctl)?;
        let (items, _) = self.settings_items();
        items.iter().find_map(|item| match item {
            Item::Folder { r, path, hit: SetHit::Ctl(Ctl::BoardPick(_), _), .. } if r.contains(x, y) => Some((*r, board::onto_folder(&self.spaces, dir, path)?)),
            // 제 링크 안에서 놓으면 아무 일도 없다
            Item::Land { r, link } if r.contains(x, y) && !matches!(ctl, Ctl::SpaceMember(k, _) if k as usize == *link) => Some((*r, board::onto_link(&self.spaces, dir, *link))),
            _ => None,
        })
    }

    /// 끌던 그림을 놓았다
    pub(super) fn board_drop(&mut self) {
        let Drag::BoardMove { ctl, x, y, .. } = self.drag else { return };
        let Some((_, drop)) = self.board_target(ctl, x, y) else { return };
        match drop {
            Drop::Make(a, b) => self.pending.push(Deferred::MakeLink(vec![a, b])),
            Drop::Join(k) => {
                if let Some(dir) = self.board_path(ctl).cloned() {
                    self.join_link(k, &dir);
                }
            }
            Drop::Linked => self.settings_note(board::LINKED),
            Drop::Not(problem) => self.settings_note(problem.text()),
        }
    }

    /// 폴더 dir을 링크 k에 더한다. 그림이 바로 바뀌니 알아야 할 것이 있을 때만 알린다
    pub(super) fn join_link(&mut self, k: usize, dir: &str) {
        let before = self.spaces.clone();
        match self.spaces.add_member(k, dir) {
            Ok(true) => {
                self.space_marks.unmark(dir);
                let note = self.spaces.get(k).map(sakadu::ui::link_menu::joined_note).unwrap_or_default();
                self.spaces_changed(before, if note.is_empty() { String::new() } else { format!("연결했어요{note}") });
            }
            Ok(false) => {}
            Err(problem) => self.settings_note(problem.text()),
        }
    }

    /// 그림판의 것들을 그린다. 그림판의 것이 아니면 false
    pub(super) fn paint_board_item(&self, item: &Item) -> bool {
        let (g, t) = (&self.gfx, &self.theme);
        let hot = |h: &SetHit| self.hover == Hit::Set(*h) && !matches!(self.drag, Drag::BoardMove { .. });
        match item {
            Item::Folder { r, path, on, hit } => {
                let gone = matches!(self.drag, Drag::BoardMove { ctl, .. } if *hit == SetHit::Ctl(ctl, 0));
                board::paint_tile(g, t, *r, util::file_name(path), Look { hot: hot(hit), on: *on, gone });
            }
            Item::AddFolder { r, hit } => board::paint_add(g, t, *r, hot(hit)),
            Item::Wire(r) => board::paint_wire(g, t, *r),
            Item::Hub { r, folders } => board::paint_hub(g, t, *r, *folders),
            Item::Status(r, text) => g.text(text, *r, Font::Small, t.dim),
            Item::LinkTitle { r, text, editing, hit } => {
                if *editing {
                    g.fill_round(*r, R_ROW, t.pane);
                    g.stroke_round(r.inset(0.75, 0.75), R_ROW, t.accent, 1.5);
                } else {
                    if hot(hit) {
                        g.fill_round(*r, R_ROW, super::sidebar::hover_fill(t));
                    }
                    g.text(text, R::new(r.l + 8.0, r.t, r.r - 6.0, r.b), Font::Strong, t.text);
                }
            }
            Item::Land { .. } => {}
            _ => return false,
        }
        true
    }

    /// 끌고 있는 폴더 그림: 놓을 자리, 제자리에서 이어진 선, 마우스를 따라오는 그림과 생길 링크의 모양
    pub(super) fn paint_board_drag(&self) {
        let Drag::BoardMove { ctl, x, y, gx, gy } = self.drag else { return };
        let (Some(home), Some(dir)) = (self.board_tile(ctl), self.board_path(ctl)) else { return };
        let (g, t) = (&self.gfx, &self.theme);
        let folders = match self.board_target(ctl, x, y) {
            Some((r, Drop::Make(..))) => {
                board::paint_target(g, t, r, R_ROW);
                Some(2)
            }
            Some((r, Drop::Join(k))) => {
                board::paint_target(g, t, r, RADIUS);
                self.spaces.get(k).map(|s| s.members.len() + 1)
            }
            _ => None,
        };
        let at = R::new(x - gx, y - gy, x - gx + board::TILE_W, y - gy + board::TILE_H);
        let (from, to) = (board::pic(home), board::pic(at));
        g.line((from.cx(), from.cy()), (to.cx(), to.cy()), 2.0, board::wire_color(t));
        board::paint_pic(g, t, to, false);
        let Some(n) = folders else {
            // 놓을 자리 위에서는 이름표를 거둔다: 받는 폴더의 이름을 가리지 않게
            let name = util::file_name(dir);
            let w = (g.measure(name, Font::Hint) + 16.0).min(200.0);
            let tag = R::new(to.cx() - w / 2.0, to.b, to.cx() + w / 2.0, to.b + 22.0);
            g.fill_round(tag, R_ROW, t.pane);
            g.stroke_round(tag.inset(0.5, 0.5), R_ROW, t.border, 1.0);
            g.text(name, R::new(tag.l + 6.0, tag.t, tag.r - 6.0, tag.b), Font::Hint, t.text);
            return;
        };
        let c = R::new(to.r - BADGE / 2.0 - 4.0, to.t - 4.0, to.r + BADGE / 2.0 - 4.0, to.t - 4.0 + BADGE);
        board::paint_hub(g, t, c, n);
    }
}
