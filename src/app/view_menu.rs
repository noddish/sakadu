//! 펼치는 메뉴: 칸의 경로 줄에 있는 보기 방식 단추나 도구 막대의 칸 나누기 단추를 누르면 그 아래에 뜬다.
//! Windows 기본 메뉴 대신 사카두 메뉴(공통 sakadu::ui::menu, 맥과 같은 모양)로 직접 그린다

use super::*;
use crate::keys::Action;
use sakadu::ui::menu::{MenuIcon, MenuLine, MenuScene, menu_height, menu_hit, menu_place, menu_width, paint_menu};

/// 보기 방식 메뉴 맨 아래의 체크 줄 (#168): 끄면 모든 칸에서 Link 구역을 숨긴다
const LINK_ZONES_LINE: &str = "묶인 폴더 함께 보기";

const LAYOUT_KEYS: [Action; 5] = [Action::Layout1, Action::Layout2, Action::Layout3, Action::Layout4, Action::Layout5];

/// 어느 메뉴인지
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum MenuKind {
    /// 보기 방식 여섯 가지 (ViewMode::ALL 순서). 숨김 항목은 도구 막대의 눈 단추로 켜고 끈다.
    /// Link가 하나라도 있으면 맨 아래에 'Link 함께 보기' 체크 줄 (#168)
    View,
    /// 칸 나누기 다섯 가지 (Layout::ALL 순서)
    Layout,
}

/// 열린 메뉴
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct ViewMenu {
    pub kind: MenuKind,
    /// 보기 방식을 바꿀 칸 (칸 나누기 메뉴에서는 쓰지 않는다)
    pub pane: usize,
    /// 마우스나 ↑↓로 가리킨 줄
    pub sel: usize,
}


impl App {
    /// 사카두 메뉴 창(popup.rs)의 모양: 지금 테마, 글꼴, 크기
    pub(crate) fn menu_style(&self) -> crate::popup::Style {
        crate::popup::Style { theme: self.theme, font: self.look.font.clone(), zoom: self.zoom() }
    }

    /// 메뉴의 줄: 모양 그림, 이름, 지금 것 체크 (단축키는 보이지 않는다)
    fn view_menu_lines(&self, m: ViewMenu) -> Vec<MenuLine> {
        match m.kind {
            MenuKind::View => {
                let current = self.panes[m.pane].view;
                let mut lines: Vec<MenuLine> = ViewMode::ALL.iter().map(|v| MenuLine::new(v.label()).icon(MenuIcon::View(*v)).checked(*v == current)).collect();
                if self.link_zones_line() {
                    lines.push(MenuLine::new(LINK_ZONES_LINE).checked(self.look.link_zones).sep(true));
                }
                lines
            }
            MenuKind::Layout => Layout::ALL.iter().zip(LAYOUT_KEYS).map(|(l, a)| MenuLine::new(crate::keys::name(a)).icon(MenuIcon::Layout(*l)).checked(*l == self.layout)).collect(),
        }
    }

    /// 보기 방식 메뉴에 'Link 함께 보기' 줄을 둘지: Link가 하나라도 있을 때만 (없는 사람에게는 쓸 데 없는 줄이다)
    fn link_zones_line(&self) -> bool {
        !self.spaces.is_empty()
    }

    /// 메뉴 자리: 누른 단추 바로 아래, 오른쪽 끝을 단추에 맞춘다. 창 밖으로 나가지 않게.
    /// 보기 방식 메뉴는 그 칸의 보기 단추에 붙인다: 단추가 칸 아래쪽 줄에 있어 아래에 자리가 없으면 menu_place가 단추 위로 올린다
    /// (단추가 없는 짜임에서 좁아 빠졌으면 경로 줄 오른쪽 끝 아래)
    pub(super) fn view_menu_rect(&self) -> Option<R> {
        let m = self.view_menu?;
        let b = match m.kind {
            MenuKind::View => {
                let g = geom(self.pane_rect(m.pane)?);
                if g.view.w() > 0.0 { g.view } else { R::new(g.star.l, g.star.t, g.star.r.max(g.crumb.r), g.star.b) }
            }
            MenuKind::Layout => self.toolbar().layout,
        };
        let lines = self.view_menu_lines(m);
        let bounds = R::new(MARGIN, MARGIN, (self.w - MARGIN).max(MARGIN + 1.0), (self.h - MARGIN).max(MARGIN + 1.0));
        let w = menu_width(&self.gfx, &lines, bounds.w().min(320.0));
        Some(menu_place(R::new(b.r - w, b.t, b.r, b.b), w, menu_height(&lines), bounds))
    }

    pub(super) fn view_menu_hit(&self, x: f32, y: f32) -> Option<Hit> {
        let r = self.view_menu_rect()?;
        if !r.contains(x, y) {
            return None;
        }
        let lines = self.view_menu_lines(self.view_menu?);
        Some(menu_hit(r, &lines, 0.0, x, y).map_or(Hit::ViewMenuPanel, Hit::ViewMenuItem))
    }

    fn open_menu(&mut self, kind: MenuKind, pane: usize, sel: usize) {
        self.fav_blur();
        // 검색 패널은 두고 키보드만 칸으로 (보기를 바꾸고 결과로 돌아갈 수 있게)
        self.pal_blur();
        self.end_edits_for_click();
        self.view_menu = Some(ViewMenu { kind, pane, sel });
        self.start_anim(|a| &mut a.view_menu_at);
        // 필터 상자(자식 창)가 메뉴를 가리지 않게 비켜 둔다
        self.layout_edits();
        self.invalidate();
    }

    /// 보기 방식 단추: 닫혀 있으면 열고, 보기 메뉴가 열려 있으면 닫는다. 칸 p의 보기를 바꾼다
    pub(super) fn toggle_view_menu(&mut self, p: usize) {
        if self.view_menu.is_some_and(|m| m.kind == MenuKind::View) {
            self.close_view_menu();
            return;
        }
        self.active = p;
        let sel = ViewMode::ALL.iter().position(|v| *v == self.panes[p].view).unwrap_or(0);
        self.open_menu(MenuKind::View, p, sel);
    }

    /// 칸 나누기 단추: 닫혀 있으면 열고, 칸 나누기 메뉴가 열려 있으면 닫는다
    pub(super) fn toggle_layout_menu(&mut self) {
        if self.view_menu.is_some_and(|m| m.kind == MenuKind::Layout) {
            self.close_view_menu();
            return;
        }
        self.open_menu(MenuKind::Layout, self.active, self.layout.index());
    }

    pub(super) fn close_view_menu(&mut self) {
        if self.view_menu.take().is_some() {
            self.layout_edits();
            self.invalidate();
        }
    }

    fn pick_menu_item(&mut self, i: usize) {
        let Some(m) = self.view_menu else { return };
        self.close_view_menu();
        match m.kind {
            MenuKind::View => {
                if let Some(v) = ViewMode::ALL.get(i) {
                    self.set_view(m.pane, *v);
                    self.save_session();
                } else if i == ViewMode::ALL.len() && self.link_zones_line() {
                    let on = !self.look.link_zones;
                    self.set_link_zones(on);
                }
            }
            MenuKind::Layout => {
                if let Some(l) = Layout::ALL.get(i) {
                    self.set_layout(*l);
                }
            }
        }
    }

    /// 메뉴가 열려 있을 때 누른 곳. 메뉴 밖을 누르면 닫기만 하고 그 클릭은 뒤로 넘기지 않는다 (Windows 메뉴와 같게)
    pub(super) fn view_menu_mouse_down(&mut self, hit: Hit) {
        match hit {
            Hit::ViewMenuItem(i) => self.pick_menu_item(i),
            Hit::ViewMenuPanel => {}
            _ => self.close_view_menu(),
        }
    }

    /// 마우스를 올린 줄을 가리킨다 (키보드로 가리킨 줄과 같은 표시)
    pub(super) fn view_menu_hover(&mut self, hit: Hit) {
        if let (Hit::ViewMenuItem(i), Some(m)) = (hit, self.view_menu.as_mut()) {
            m.sel = i;
        }
    }

    /// 메뉴가 열려 있는 동안의 키. 메뉴 조작 밖의 키는 삼킨다
    pub(super) fn view_menu_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        // Alt+F4는 메뉴를 닫고 창 닫기로 넘긴다
        if vk == VK_F4 && key_down(VK_MENU) {
            self.close_view_menu();
            return false;
        }
        if self.view_menu_rect().is_none() {
            self.view_menu = None;
            return false;
        }
        let Some(n) = self.view_menu.map(|m| self.view_menu_lines(m).len()) else { return false };
        let Some(m) = self.view_menu.as_mut() else { return false };
        match vk {
            VK_UP => m.sel = util::wrap_step(m.sel, n, true),
            VK_DOWN => m.sel = util::wrap_step(m.sel, n, false),
            VK_HOME | VK_PRIOR => m.sel = 0,
            VK_END | VK_NEXT => m.sel = n - 1,
            VK_RETURN | VK_SPACE => {
                let i = m.sel;
                self.pick_menu_item(i);
                return true;
            }
            VK_ESCAPE | VK_TAB | VK_LEFT | VK_RIGHT => {
                self.close_view_menu();
                return true;
            }
            _ => return true,
        }
        self.invalidate();
        true
    }

    pub(super) fn paint_view_menu(&mut self) {
        let (Some(r), Some(m)) = (self.view_menu_rect(), self.view_menu) else { return };
        let lines = self.view_menu_lines(m);
        let gfx = &self.gfx;
        // 열릴 때 위에서 4px 내려오며 나타난다
        let pushed = anim_progress(self.view_menu_at, MENU_FADE_MS).is_some_and(|f| gfx.push_fade(f, 0.0, -(1.0 - f) * 4.0));
        paint_menu(gfx, &self.theme, &MenuScene { rect: r, lines: &lines, sel: Some(m.sel), scroll: 0.0, card: true });
        if pushed {
            gfx.pop_fade();
        }
    }
}
