//! 아이콘 나열형(레일)만의 것: 레일의 자리, 눌린 곳, 그리기, 아이콘을 눌렀을 때, 레일의 메뉴.
//! 레일 아이콘을 끌어 차례를 바꾸는 것은 strip_drag.rs, 자리 계산과 그리기의 공통 코드는 ui::rail.
//! 작업 공간을 바꾸고 만들고 지우는 일과 메뉴 줄은 workspace_ui.rs의 것을 부른다. 드롭박스형(ws_drop.rs)의 것은 부르지 않는다

use super::*;
use crate::workspaces;
use sakadu::ui::rail::{RailGeom, RailHover, RailScene, RailSide, RailSpace, paint_rail, paint_rail_lifted, rail_geom, rail_image_rect};

impl App {
    /// 작업 공간 레일을 두는 변 (화면 설정)
    pub(super) fn rail_side(&self) -> RailSide {
        RailSide::from_key(&self.look.rail)
    }

    /// 작업 공간 레일의 자리: 띠, 공간 아이콘, 새 공간(+). 도구 막대 아래에서 시작한다 (그 위는 앱 아이콘 = 설정 단추 자리다).
    /// 레일 끝의 설정 단추는 두지 않는다 (#125): 레일을 옮기면 자리가 바뀌던 것을 앱 아이콘 한곳으로 모았다
    pub(super) fn rail(&self) -> RailGeom {
        let side = self.rail_side();
        rail_geom(side.strip(self.below_toolbar()), side, self.workspaces.list.len(), self.workspaces.current.unwrap_or(0), false)
    }

    /// 레일의 공간 아이콘을 눌렀다: 지금 공간이면 패널을 여닫고, 다른 공간이면 그 공간으로 바꾼다
    pub(super) fn rail_click(&mut self, i: usize) {
        if self.workspaces.current == Some(i) {
            self.bar_click(Panel::Main);
        } else {
            self.switch_workspace(i);
        }
    }

    /// 레일 띠 안에서 누를 수 있는 것. 띠 밖이면 None (그 자리는 패널·칸의 것이다)
    pub(super) fn rail_hit(&self, x: f32, y: f32) -> Option<Hit> {
        let m = self.rail();
        m.rect.contains(x, y).then(|| match m.hit(x, y) {
            RailHover::Space(i) => Hit::Rail(i),
            RailHover::Add => Hit::RailAdd,
            RailHover::Settings | RailHover::None => Hit::None,
        })
    }

    /// 작업 공간 레일: 공간 아이콘(지금 공간은 공간 색으로 채운다. 고른 그림이 있으면 그 그림), 새 공간(+)
    pub(super) fn paint_rail_strip(&mut self) {
        let t = self.theme;
        // 끄는 동안 빈자리를 만들고 자리가 바뀐 아이콘은 미끄러져 간다. 끄는 아이콘은 따로 떠서 그린다 (strip_drag.rs)
        let layout_geom = self.rail();
        let (rail, rail_drag) = self.shown_rail(&layout_geom);
        let g = &self.gfx;
        if t.high_contrast {
            // 레일과 나머지 사이의 경계선 (왼쪽 레일은 앱 아이콘 옆까지 올라간다)
            let s = rail.rect;
            let line = match self.rail_side() {
                RailSide::Left => R::new(s.r - 1.0, 0.0, s.r, s.b),
                RailSide::Right => R::new(s.l, s.t, s.l + 1.0, s.b),
                RailSide::Top => R::new(s.l, s.b - 1.0, s.r, s.b),
                RailSide::Bottom => R::new(s.l, s.t, s.r, s.t + 1.0),
            };
            g.fill(line, t.border);
        }
        let current = self.workspaces.current.unwrap_or(0);
        let spaces: Vec<RailSpace> = self
            .workspaces
            .list
            .iter()
            .enumerate()
            .map(|(i, w)| {
                // 고른 그림이 풀려 있을 때만 그 그림으로 (없거나 읽지 못했으면 고른 기본 아이콘, 그것도 없으면 가방)
                let custom = self.ws_icons.contains_key(&w.icon);
                let glyph = Some(sakadu::ws_icon::glyph_or_default(&w.icon));
                // 지금 공간은 화면을 따라간다: 저장해 둔 것이 아니라 지금 칸 나누기와 지금 강조 색
                if i == current {
                    RailSpace { color: t.accent, layout: self.layout, custom, glyph }
                } else {
                    RailSpace { color: self.space_color(w), layout: Layout::ALL[(w.state.layout as usize).min(4)], custom, glyph }
                }
            })
            .collect();
        let hover = match self.hover {
            Hit::Rail(i) => RailHover::Space(i),
            Hit::RailAdd => RailHover::Add,
            _ => RailHover::None,
        };
        // 파일을 끌어 지금 공간 아이콘 위에 올리면(패널이 닫혀 있을 때) 이 공간에 고정할 수 있다고 켜 보인다
        let drop = (self.side_drop_shown() == Some(Side::PinEmpty) && self.side_panel() != Some(Panel::Main)).then_some(current);
        let scene = RailScene { geom: &rail, spaces: &spaces, current, hover, drop };
        paint_rail(g, &t, &scene);
        // 고른 그림은 단추판 위, 판 둘레가 남는 자리에 (미리 풀어 둔 픽셀로 그린다)
        for (i, r) in &rail.spaces {
            self.paint_ws_image(*i, rail_image_rect(*r));
        }
        // 끄는 아이콘: 그림자를 깔고 다른 아이콘 위에
        if let Some(d) = &rail_drag {
            paint_rail_lifted(&self.gfx, &t, &scene, d.from, d.card);
            self.paint_ws_image(d.from, rail_image_rect(d.card));
        }
    }
}

/// 레일의 작업 공간 아이콘 메뉴: (다른 공간이면) 이 공간으로 바꾸기, (지금 공간이면) 이름 바꾸기, 색, 아이콘, 지우기.
/// 고른 것은 메뉴를 연 그 공간(index)에 적용한다 (줄과 실행은 공통: workspace_ui)
pub(super) fn show_rail_menu(hwnd: HWND, index: usize, pt: POINT) {
    use crate::popup::Entry;
    use workspace_ui::space_cmd::*;
    let Some((is_current, count)) = with_app(|a| (a.workspaces.current == Some(index), a.workspaces.list.len())) else { return };
    let Some(look) = workspace_ui::space_look_entries(index) else { return };
    let mut entries = vec![if is_current { Entry::item(RENAME, "이름 바꾸기(&M)") } else { Entry::item(SWITCH, "이 Workspace로 바꾸기(&O)") }];
    entries.extend(look);
    if count > 1 {
        entries.push(Entry::Sep);
        entries.push(Entry::item(DELETE, "이 Workspace 지우기…(&D)"));
    }
    let cmd = crate::popup::show(hwnd, pt, &entries, false);
    workspace_ui::run_space_cmd(hwnd, index, cmd);
}

/// 작업 공간 목록 메뉴 (레일의 + 를 우클릭): 모든 작업 공간(지금 것에 체크, 이름 옆에 한 줄 요약), 새로 만들기, 이름 바꾸기, 지우기.
/// 창이 낮아 레일에 다 보이지 않는 공간도 여기서 고른다. 줄의 번호와 실행은 다른 작업 공간 메뉴와 같다 (workspace_ui::space_cmd, run_space_cmd)
pub(super) fn show_workspace_menu(hwnd: HWND, pt: POINT) {
    let Some((spaces, current)) = with_app(|a| {
        // 메뉴 글자의 &는 단축 글자 표시가 되니 &&로. 지금 작업 공간의 요약은 저장된 것이 아니라 지금 화면으로
        let menu_text = |s: &str| s.replace('&', "&&");
        let spaces: Vec<(String, bool)> = a
            .workspaces
            .list
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let current = a.workspaces.current == Some(i);
                let summary = if current { workspaces::summary(&a.screen_state()) } else { workspaces::summary(&w.state) };
                // 앞의 아홉 공간은 숫자 키로 고른다
                let key = workspace_ui::space_key(i).map(|k| format!("(&{k})")).unwrap_or_default();
                (format!("{}{key}\t{}", menu_text(&w.name), menu_text(&summary)), current)
            })
            .collect();
        (spaces, a.workspaces.current)
    }) else {
        return;
    };
    let cmd = crate::popup::show(hwnd, pt, &list_menu_entries(spaces), false);
    // 이름 바꾸기·지우기는 지금 공간에. 지금 공간이 없으면 지울 것도 없다
    match current {
        Some(c) => workspace_ui::run_space_cmd(hwnd, c, cmd),
        None if cmd != workspace_ui::space_cmd::DELETE => workspace_ui::run_space_cmd(hwnd, 0, cmd),
        None => {}
    }
}

/// 작업 공간 목록 메뉴의 줄: 공간들(그 공간으로 바꾸기), (구분선), 새로 만들기, 이름 바꾸기, (둘 이상이면) 지우기.
/// spaces는 (줄 글, 지금 공간인지)
fn list_menu_entries(spaces: Vec<(String, bool)>) -> Vec<crate::popup::Entry> {
    use crate::popup::Entry;
    use workspace_ui::space_cmd::*;
    let count = spaces.len();
    let mut entries: Vec<Entry> = spaces.iter().enumerate().map(|(i, (label, current))| Entry::check(PICK + i as u32, label, *current)).collect();
    if count > 0 {
        entries.push(Entry::Sep);
    }
    // 지금 작업 공간은 화면을 따라가니 "다른 이름으로 저장"이 아니라 지금 화면에서 새로 시작하는 것
    entries.push(Entry::item(NEW, "새 Workspace 만들기 (지금 화면으로)(&N)"));
    entries.push(Entry::item(RENAME, "이름 바꾸기(&M)"));
    // 마지막 하나는 지우지 않는다
    if count > 1 {
        entries.push(Entry::item(DELETE, "이 Workspace 지우기…(&D)"));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popup::Entry;
    use workspace_ui::space_cmd::*;

    fn ids(entries: &[Entry]) -> Vec<u32> {
        entries.iter().map(|e| if let Entry::Item(id, _) = e { *id } else { 0 }).collect()
    }

    /// 목록 메뉴의 줄은 레일·드롭박스 메뉴와 같은 명령 번호를 쓴다 (실행은 함께 쓰는 run_space_cmd)
    #[test]
    fn list_menu_uses_the_shared_space_commands() {
        let spaces = vec![("일".to_string(), false), ("둘".to_string(), true), ("셋".to_string(), false)];
        assert_eq!(ids(&list_menu_entries(spaces)), [PICK, PICK + 1, PICK + 2, 0, NEW, RENAME, DELETE]);
        // 하나뿐이면 지우기가 없다
        assert_eq!(ids(&list_menu_entries(vec![("일".to_string(), true)])), [PICK, 0, NEW, RENAME]);
        assert_eq!(ids(&list_menu_entries(Vec::new())), [NEW, RENAME]);
    }

    /// 지금 공간에 체크
    #[test]
    fn list_menu_checks_the_current_space() {
        let entries = list_menu_entries(vec![("일".to_string(), false), ("둘".to_string(), true)]);
        let checked: Vec<bool> = entries.iter().filter_map(|e| if let Entry::Item(id, l) = e { (*id >= PICK).then_some(l.checked) } else { None }).collect();
        assert_eq!(checked, [false, true]);
    }
}
