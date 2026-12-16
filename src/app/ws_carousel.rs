//! 회전판형만의 것 (#181 PR ③-2): 사이드바 머리의 공간 타일·‹ ›·이름의 자리, 눌린 곳, 그리기, 공간을 바꿀 때 미끄러지기.
//! 레일은 이 방식에서 보이지 않고, 사이드바를 접었을 때 도구 막대 왼쪽에 남는 지금 공간 단추와 이름·타일을 눌러 뜨는 바꾸기 판은
//! 드롭박스형의 것을 그대로 쓴다 (ws_drop.rs). 자리 계산과 그리기의 공통 코드는 ui::ws_carousel.
//! 작업 공간을 바꾸고 만들고 지우는 일은 workspace_ui.rs의 것을 부른다

use super::*;
use sakadu::ui::ws_carousel::{CAROUSEL_H, CarouselGeom, CarouselHit, CarouselScene, carousel_geom, carousel_image_rect, carousel_name_row, paint_carousel, ring_offset};
use sakadu::ui::ws_switch::WsView;

/// 미끄러지는 시간
const SLIDE_MS: f32 = 220.0;
/// 이보다 멀리 건너뛰면(목록·Ctrl+숫자로) 미끄러지지 않고 바로 바꾼다: 보이는 타일 밖에서 들어오는 길이 길어 어지럽다
const SLIDE_MAX: i64 = 2;
/// 이름 줄 오른쪽 끝의 고정 핀이 쓰는 폭 (이름이 가운데에 오도록 왼쪽도 같이 비운다)
const PIN_RESERVE: f32 = sidebar::MINI + SP_S;

impl App {
    fn carousel_view(&self) -> bool {
        self.ws_view() == WsView::Carousel
    }

    /// 회전판이 놓이는 패널 머리 자리. 회전판형이 아니거나 작업 공간 패널이 보이지 않으면 None
    pub(super) fn carousel_area(&self) -> Option<R> {
        if !self.carousel_view() || self.side_panel() != Some(Panel::Main) {
            return None;
        }
        let r = self.side_panel_rect()?;
        Some(R::new(r.l, r.t, r.r, r.t + CAROUSEL_H))
    }

    /// 미끄러지는 중이면 바로 전 모습에서 남은 거리 (멈춰 있으면 0)
    fn carousel_shift(&self) -> f32 {
        anim_progress(self.carousel_at, SLIDE_MS).map_or(0.0, |p| self.carousel_from * (1.0 - p))
    }

    pub(super) fn carousel_moving(&self) -> bool {
        anim_progress(self.carousel_at, SLIDE_MS).is_some()
    }

    /// 회전판 자리 (moving: 미끄러지는 중이면 그 걸음의 모습. 누르기는 멈춘 자리로 본다)
    fn carousel_at_step(&self, moving: bool) -> Option<CarouselGeom> {
        let area = self.carousel_area()?;
        let name_w = self.gfx.measure(self.workspaces.current_name().unwrap_or_default(), Font::Strong);
        let shift = if moving { self.carousel_shift() } else { 0.0 };
        Some(carousel_geom(area, self.workspaces.list.len(), self.workspaces.current.unwrap_or(0), shift, name_w, PIN_RESERVE))
    }

    /// 고정 핀의 자리: 이름 줄 오른쪽 끝
    pub(super) fn carousel_pin_rect(&self) -> Option<R> {
        let row = carousel_name_row(self.carousel_area()?);
        let t = row.cy() - sidebar::MINI / 2.0;
        Some(R::new(row.r - SP_S - sidebar::MINI, t, row.r - SP_S, t + sidebar::MINI))
    }

    /// 이름 입력 상자의 테두리 자리: 이름 줄 가운데 (핀 자리와 그만큼의 왼쪽을 비운다)
    pub(super) fn carousel_rename_rect(&self) -> Option<R> {
        let row = carousel_name_row(self.carousel_area()?);
        Some(R::new(row.l + PIN_RESERVE + SP_S, row.t, row.r - PIN_RESERVE - SP_S, row.b))
    }

    /// 패널 머리의 회전판 안에서 누를 수 있는 것
    pub(super) fn carousel_hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.carousel_at_step(false)?.hit(x, y).map(Hit::WsCarousel)
    }

    /// 말풍선: 옆 타일은 그 공간의 이름, ‹ ›는 하는 일 (가운데 타일과 이름은 이름이 이미 보인다)
    pub(super) fn carousel_tip(&self, h: CarouselHit) -> Option<(R, String)> {
        let m = self.carousel_at_step(false)?;
        match h {
            CarouselHit::Tile(i) if Some(i) != self.workspaces.current => Some((m.tiles.iter().find(|(k, _)| *k == i)?.1, self.workspaces.list.get(i)?.name.clone())),
            CarouselHit::Prev => Some((m.prev?, "이전 Workspace".to_string())),
            CarouselHit::Next => Some((m.next?, "다음 Workspace".to_string())),
            _ => None,
        }
    }

    /// 회전판을 눌렀다: 옆 타일·‹ ›는 그 공간으로, 가운데 타일과 이름은 바꾸기 판을 연다
    pub(super) fn carousel_click(&mut self, h: CarouselHit) {
        match h {
            CarouselHit::Tile(i) if Some(i) != self.workspaces.current => self.switch_workspace(i),
            CarouselHit::Tile(_) | CarouselHit::Name => self.carousel_menu(),
            CarouselHit::Prev => self.carousel_step(-1),
            CarouselHit::Next => self.carousel_step(1),
        }
    }

    /// 회전판 위에서 휠: 위로 굴리면 이전(왼쪽) 공간, 아래로 굴리면 다음 공간. 끝에서 처음으로 돈다
    pub(super) fn carousel_wheel(&mut self, delta: f32) {
        self.carousel_step(if delta > 0.0 { -1 } else { 1 });
    }

    fn carousel_step(&mut self, by: i64) {
        let n = self.workspaces.list.len() as i64;
        if n < 2 {
            return;
        }
        let i = (self.workspaces.current.unwrap_or(0) as i64 + by).rem_euclid(n);
        self.switch_workspace(i as usize);
        self.invalidate();
    }

    /// 이름 아래에 바꾸기 판을 띄운다 (드롭박스형의 메뉴와 같다)
    fn carousel_menu(&mut self) {
        let Some(m) = self.carousel_at_step(false) else { return };
        let pt = self.to_screen(m.name_button.l, m.name_button.b + SP_HAIR);
        self.pending.push(Deferred::WsDropMenu { pt });
    }

    /// 작업 공간을 from에서 to로 바꿨다 (switch_workspace가 부른다): 회전판이 보이면 미끄러지고, 화면 읽기에 몇 번째인지 알린다
    pub(super) fn carousel_switched(&mut self, from: Option<usize>, to: usize) {
        if !self.carousel_view() {
            return;
        }
        let n = self.workspaces.list.len();
        if let Some(w) = self.workspaces.list.get(to) {
            a11y::say(&format!("{} Workspace, {n}개 중 {}번째", w.name, to + 1));
        }
        let d = from.map_or(0, |f| ring_offset(to, f, n));
        if d == 0 || d.abs() > SLIDE_MAX || self.side_panel() != Some(Panel::Main) {
            self.carousel_at = None;
            return;
        }
        // 미끄러지는 도중에 또 바꾸면 지금 보이는 자리에서 이어 간다
        self.carousel_from = d as f32 + self.carousel_shift();
        self.start_anim(|a| &mut a.carousel_at);
    }

    /// 패널 머리의 회전판 (패널과 함께 sidebar.rs가 맨 끝에 부른다)
    pub(super) fn paint_ws_carousel(&mut self) {
        let Some(m) = self.carousel_at_step(true) else { return };
        let t = self.theme;
        let spaces = self.space_looks();
        let current = self.workspaces.current.unwrap_or(0);
        let name = self.workspaces.current_name().unwrap_or_default().to_string();
        let hover = match self.hover {
            Hit::WsCarousel(h) => Some(h),
            _ => None,
        };
        let renaming = self.edit_mode == EditMode::WorkspaceRename;
        let scene = CarouselScene { geom: &m, spaces: &spaces, current, name: &name, hover, drop: None, renaming };
        paint_carousel(&self.gfx, &t, &scene);
        // 고른 그림은 타일 안쪽에 (미리 풀어 둔 픽셀로). 미끄러지는 동안 띠 밖은 자른다
        self.gfx.clip(m.band);
        for (i, r) in &m.tiles {
            self.paint_ws_image(*i, carousel_image_rect(*r));
        }
        self.gfx.unclip();
    }
}
