//! 드롭박스형만의 것: 사이드바 머리의 `[아이콘] 이름 ⌄` 단추, 사이드바를 접었을 때 도구 막대 왼쪽에 남는 지금 공간 단추,
//! 그 둘의 자리·눌린 곳·그리기, 눌렀을 때 뜨는 작업 공간 메뉴. 레일은 이 방식에서 보이지 않는다.
//! 자리 계산과 그리기의 공통 코드는 ui::ws_switch. 작업 공간을 바꾸고 만들고 지우는 일과 메뉴 줄의 실행은 workspace_ui.rs의 것을 부른다.
//! 아이콘 나열형(ws_rail.rs, strip_drag.rs)의 것은 부르지 않는다

use super::*;
use sakadu::ui::ws_switch::{COMPACT, SwitchGeom, SwitchSpace, WsView, paint_ws_compact, paint_ws_switch, switch_geom, switch_image_rect};

/// 단추에 그릴 지금 공간 (그리는 동안 App을 빌리지 않게 값으로 들고 있는다)
pub(super) struct DropSpace {
    name: String,
    color: Color,
    layout: Layout,
    custom: bool,
    glyph: Option<u16>,
}

impl DropSpace {
    pub(super) fn scene(&self) -> SwitchSpace<'_> {
        SwitchSpace { name: &self.name, color: self.color, layout: self.layout, custom: self.custom, glyph: self.glyph }
    }
}

impl App {
    /// 레일 없이 사이드바 머리에서 공간을 고르는 방식인가 (드롭박스형·회전판형): 접힌 단추와 바꾸기 판을 함께 쓴다
    fn drop_view(&self) -> bool {
        !self.ws_view().has_rail()
    }

    /// 지금 공간의 모습: 화면을 따라가므로 저장해 둔 것이 아니라 지금 칸 나누기와 지금 강조 색
    pub(super) fn drop_space(&self) -> Option<DropSpace> {
        let w = self.workspaces.current()?;
        Some(DropSpace { name: w.name.clone(), color: self.theme.accent, layout: self.layout, custom: self.ws_icons.contains_key(&w.icon), glyph: Some(sakadu::ws_icon::glyph_or_default(&w.icon)) })
    }

    /// 사이드바 머리의 드롭박스 단추 자리. 드롭박스형이 아니거나 작업 공간 패널이 보이지 않으면 None
    pub(super) fn drop_switch(&self) -> Option<SwitchGeom> {
        if self.ws_view() != WsView::Dropdown || self.side_panel() != Some(Panel::Main) {
            return None;
        }
        let title = self.side_title_rect()?;
        Some(switch_geom(title, self.gfx.measure(self.workspaces.current_name().unwrap_or_default(), Font::Title)))
    }

    /// 이름 입력 상자의 테두리 자리: 공간 아이콘 오른쪽부터 머리 줄 끝까지
    pub(super) fn drop_rename_rect(&self) -> Option<R> {
        let (m, title) = (self.drop_switch()?, self.side_title_rect()?);
        Some(R::new(m.name.l - SP_XS, title.t + 3.0, title.r, title.b - 3.0))
    }

    /// 접힌 사이드바 대신 도구 막대 왼쪽(앱 아이콘 옆)에 놓는 지금 공간 단추.
    /// 작업 공간 패널을 고정해 두었으면 머리의 단추가 있으니 두지 않는다
    pub(super) fn drop_compact_rect(&self) -> Option<R> {
        if !self.drop_view() || self.side_pinned == Some(Panel::Main) {
            return None;
        }
        let t = (WORKBAR_H - COMPACT) / 2.0;
        Some(R::new(BAR_W, t, BAR_W + COMPACT, t + COMPACT))
    }

    /// 도구 막대가 시작할 수 있는 가장 왼쪽: 접힌 단추가 있으면 그 오른쪽
    pub(super) fn drop_toolbar_left(&self) -> Option<f32> {
        self.drop_compact_rect().map(|r| r.r + SP_S)
    }

    /// 접힌 단추 위인가 (패널 밖에서 드롭박스형이 누를 수 있는 것은 이것 하나다)
    pub(super) fn drop_hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.drop_compact_rect().filter(|r| r.contains(x, y)).map(|_| Hit::WsCompact)
    }

    /// 접힌 단추를 그린다 (패널 머리의 단추는 패널과 함께 sidebar.rs가 paint_drop_switch로 그린다)
    pub(super) fn paint_drop_compact(&mut self) {
        let (Some(r), Some(space)) = (self.drop_compact_rect(), self.drop_space()) else { return };
        // 파일을 끌어 이 단추 위에 올리면(패널이 닫혀 있을 때) 이 공간에 고정할 수 있다고 켜 보인다
        let dropping = self.side_drop_shown() == Some(Side::PinEmpty) && self.side_panel() != Some(Panel::Main);
        let t = self.theme;
        paint_ws_compact(&self.gfx, &t, r, &space.scene(), self.hover == Hit::WsCompact || dropping);
        if dropping {
            self.gfx.stroke_round(r.inset(-2.25, -2.25), 12.0, t.accent, 1.5);
        }
        if let Some(c) = self.workspaces.current {
            self.paint_ws_image(c, switch_image_rect(r.inset(SP_XS, SP_XS)));
        }
    }

    /// 패널 머리의 드롭박스 단추 (m: drop_switch의 자리)
    pub(super) fn paint_drop_switch(&mut self, m: &SwitchGeom) {
        let Some(space) = self.drop_space() else { return };
        let t = self.theme;
        let renaming = self.edit_mode == EditMode::WorkspaceRename;
        paint_ws_switch(&self.gfx, &t, m, &space.scene(), self.hover == Hit::WsSwitch, false, renaming);
        if let Some(c) = self.workspaces.current {
            self.paint_ws_image(c, switch_image_rect(m.icon));
        }
    }

    /// 드롭박스 단추를 눌렀다: 단추 바로 아래에 작업 공간 메뉴를 띄운다
    pub(super) fn drop_switch_click(&mut self) {
        let Some(m) = self.drop_switch() else { return };
        let pt = self.to_screen(m.button.l, m.button.b + SP_HAIR);
        self.pending.push(Deferred::WsDropMenu { pt });
    }
}

/// 드롭박스형의 작업 공간 메뉴: 모든 작업 공간(지금 것에 체크, 공간 색 동그라미), 새로 만들기,
/// 지금 공간의 이름 바꾸기·색·아이콘·차례 옮기기·지우기, 설정 (레일 맨 아래에 있던 설정 단추가 이 방식에는 없다).
/// 줄의 번호와 실행은 공통이다 (workspace_ui::space_cmd, run_space_cmd)
pub(super) fn show_drop_menu(hwnd: HWND, pt: POINT) {
    use crate::popup::Entry;
    use sakadu::ui::menu::{MenuIcon, MenuLine};
    use workspace_ui::space_cmd::*;
    let Some((spaces, current)) = with_app(|a| {
        let spaces: Vec<(String, Color)> = a.workspaces.list.iter().map(|w| (w.name.clone(), a.space_color(w))).collect();
        (spaces, a.workspaces.current.unwrap_or(0))
    }) else {
        return;
    };
    let Some(look) = workspace_ui::space_look_entries(current) else { return };
    let count = spaces.len();
    let mut entries: Vec<Entry> =
        spaces.into_iter().enumerate().map(|(i, (name, color))| Entry::Item(PICK + i as u32, MenuLine::new(name).icon(MenuIcon::Swatch(color)).checked(i == current).key(workspace_ui::space_key(i)))).collect();
    entries.extend([Entry::Sep, Entry::item(NEW, "새 Workspace 만들기 (지금 화면으로)(&N)"), Entry::Sep, Entry::item(RENAME, "이름 바꾸기(&M)")]);
    entries.extend(look);
    if count > 1 {
        let mut up = MenuLine::new("위로 옮기기").key(Some('U'));
        up.disabled = current == 0;
        let mut down = MenuLine::new("아래로 옮기기").key(Some('J'));
        down.disabled = current + 1 >= count;
        entries.extend([Entry::Sep, Entry::Item(MOVE_UP, up), Entry::Item(MOVE_DOWN, down), Entry::Sep, Entry::item(DELETE, "이 Workspace 지우기…(&D)")]);
    }
    entries.extend([Entry::Sep, Entry::item(SETTINGS, "설정(&S)")]);
    let cmd = crate::popup::show(hwnd, pt, &entries, false);
    workspace_ui::run_space_cmd(hwnd, current, cmd);
}
