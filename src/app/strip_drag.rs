//! 탭 칩과 작업 공간 레일 아이콘을 끄는 움직임. 사이드바 줄과 같다: 끄는 것은 떠서 마우스를 따라오고,
//! 다른 것은 놓일 빈자리를 만들며 미끄러진다. 놓으면 보이던 빈자리 그대로 옮기고, 옮긴 것은 카드 자리에서 새 자리로 미끄러져 들어간다.
//! 빈자리 계산(strip_plan)과 움직임 걸음(SideFlow)은 사이드바와 함께 쓰는 공통 코드다.
//! 시스템의 '애니메이션 효과'를 끄면 미끄러지지 않고 바로 옮겨진다

use super::sidebar::motion_on;
use super::*;
use sakadu::ui::rail::{RAIL_ITEM, RAIL_PITCH, RailGeom};
use sakadu::ui::side_flow::{SideFlow, StripPlan, strip_plan};

/// 끄기 시작으로 보는 거리 (DIP)
pub(super) const DRAG_START: f32 = 6.0;

/// 탭을 끄는 동안의 그림과 놓을 곳
pub(super) struct TabDrag {
    pub from: usize,
    pub tab: usize,
    /// 떠서 마우스를 따라오는 칩 (화면 좌표)
    pub card: R,
    /// 놓을 칸과 자리 (그 칸의 원래 탭 차례: 그 앞에 넣는다). 칸 밖이면 None
    pub to: Option<(usize, usize)>,
}

/// 레일 아이콘을 끄는 동안의 그림과 놓을 곳
pub(super) struct RailDrag {
    pub from: usize,
    /// 떠서 마우스를 따라오는 아이콘 (화면 좌표: 레일 방향으로만 움직인다)
    pub card: R,
    /// 놓을 자리 (옮긴 뒤의 공간 번호)
    pub to: usize,
    /// 보이는 공간마다 놓일 시작 (레일 방향 좌표, geom.spaces 차례)
    pub plan: StripPlan,
}

/// 칩 줄에서 보이는 칩들 사이 간격과 첫 칩의 시작
fn strip_origin_gap(trs: &[R]) -> (f32, f32) {
    let shown: Vec<&R> = trs.iter().filter(|r| r.w() > 0.0).collect();
    let origin = shown.first().map_or(0.0, |r| r.l);
    let gap = match shown.as_slice() {
        [a, b, ..] => (b.l - a.r).max(0.0),
        _ => SP_XS,
    };
    (origin, gap)
}

/// 레일 방향의 시작 좌표
fn along(horiz: bool, r: R) -> f32 {
    if horiz { r.l } else { r.t }
}

/// 레일 방향 좌표를 a로 옮긴 같은 크기의 자리
fn at_along(horiz: bool, r: R, a: f32) -> R {
    if horiz { R::new(a, r.t, a + r.w(), r.b) } else { R::new(r.l, a, r.r, a + r.h()) }
}

impl App {
    // ---------- 탭 ----------

    /// 탭을 끄는 동안의 그림과 놓을 곳. 끄는 중이 아니면 None
    pub(super) fn tab_drag(&self) -> Option<TabDrag> {
        let Drag::TabMove { pane, tab, x, y, gx, gy } = self.drag else { return None };
        let rects = self.pane_rects();
        let from_rect = rects.iter().find(|(q, _)| *q == pane)?.1;
        let tr = *self.chips(pane, &geom(from_rect)).0.get(tab)?;
        let card = R::new(x - gx, y - gy, x - gx + tr.w(), y - gy + tr.h());
        let to = rects.iter().find(|(_, r)| r.contains(x, y)).map(|&(q, r)| {
            let g = geom(r);
            if g.head.contains(x, y) {
                let trs = self.chips(q, &g).0;
                let (origin, gap) = strip_origin_gap(&trs);
                let sizes: Vec<f32> = trs.iter().map(R::w).collect();
                let skip = (q == pane).then_some(tab);
                (q, strip_plan(&sizes, origin, gap, skip, Some((card.l + card.w() / 2.0, card.w()))).insert)
            } else if q == pane {
                // 끌어 온 칸의 목록 위: 옮기지 않는다
                (q, tab)
            } else {
                // 다른 칸의 목록 위: 그 칸의 맨 뒤로
                (q, self.panes[q].tabs.len())
            }
        });
        Some(TabDrag { from: pane, tab, card, to })
    }

    /// 칸 p에 그릴 칩 자리: 끄는 동안 빈자리를 만들고, 자리가 바뀐 칩은 미끄러져 간다. 끄는 칩은 폭 0(그리지 않는다)
    pub(super) fn shown_chips(&mut self, p: usize, trs: &[R], add: R, drag: Option<&TabDrag>) -> (Vec<R>, R) {
        let (origin, gap) = strip_origin_gap(trs);
        let sizes: Vec<f32> = trs.iter().map(R::w).collect();
        let skip = drag.filter(|d| d.from == p).map(|d| d.tab);
        // 이 칸에 놓으려 하면 그만큼 빈자리를 만든다 (카드 가운데, 폭)
        let drop = drag.and_then(|d| match d.to {
            Some((q, _)) if q != p => None,
            None => None,
            // 탭 줄 위: 카드가 있는 자리에
            Some(_) if self.drag_in_head(p) => Some((d.card.l + d.card.w() / 2.0, d.card.w())),
            // 끌어 온 칸의 목록 위(옮기지 않음): 원래 자리를 비워 둔다
            Some(_) if d.from == p => trs.get(d.tab).map(|r| (r.l + r.w() / 2.0, r.w())),
            // 다른 칸의 목록 위(맨 뒤로): 맨 뒤를 비운다
            Some(_) => Some((f32::INFINITY, d.card.w())),
        });
        let plan = strip_plan(&sizes, origin, gap, skip, drop);
        let mut keys: Vec<String> = self.panes[p].tabs.iter().map(|t| format!("t{}", t.id)).collect();
        keys.push("+".to_string());
        let mut targets = plan.targets.clone();
        targets.push(Some(if drag.is_some() { plan.end } else { add.l }));
        if self.tab_flows.len() <= p {
            self.tab_flows.resize_with(p + 1, SideFlow::default);
        }
        // 미끄러지는 것은 끄는 동안과 놓은 뒤뿐: 창 크기를 바꿔 칩 자리가 바뀌면 바로 따라간다 (늦게 따라오면 끌리는 것처럼 보인다)
        let motion = motion_on() && (drag.is_some() || self.tab_flows[p].moving);
        let shown = self.tab_flows[p].step(&keys, &targets, std::time::Instant::now(), motion);
        if self.tab_flows[p].moving {
            set_timer(self.hwnd, TIMER_ANIM, 15);
        }
        let chips = trs
            .iter()
            .enumerate()
            .map(|(i, r)| match shown.get(i).copied().flatten() {
                Some(l) if Some(i) != skip => R::new(l, r.t, l + r.w(), r.b),
                _ => R::new(r.l, r.t, r.l, r.b),
            })
            .collect();
        let add = shown.last().copied().flatten().map_or(add, |l| R::new(l, add.t, l + add.w(), add.b));
        (chips, add)
    }

    /// 끄는 마우스가 칸 p의 머리 줄(탭 줄) 위에 있는지
    fn drag_in_head(&self, p: usize) -> bool {
        let Drag::TabMove { x, y, .. } = self.drag else { return false };
        self.pane_rects().into_iter().find(|(q, _)| *q == p).is_some_and(|(_, r)| geom(r).head.contains(x, y))
    }

    /// 끄는 탭을 놓으면 그 탭의 폴더를 넣을 사이드바 자리 (#181, 책갈피 단추 대신): 레일의 지금 공간 아이콘(드롭박스형은 접힌 단추)이나
    /// 고정 구역이면 이 공간에 고정(PinEmpty), '모든 공간' 구역이면 즐겨찾기(FavEmpty). 폴더 파일을 끌어 놓을 때(drop_dir_at)와 같은 자리다.
    /// 폴더 탭이 아니면(내 PC·시작 화면·압축 파일 안) None
    pub(super) fn tab_pin_target(&self) -> Option<Side> {
        let Drag::TabMove { pane, tab, x, y, .. } = self.drag else { return None };
        let dir = self.panes.get(pane)?.tabs.get(tab)?.loc.dir()?;
        if self.settings.is_some() || crate::archive::archive_of(dir).is_some() {
            return None;
        }
        if let Some(h) = self.bar_hit(x, y) {
            return self.on_space_button(h).then_some(Side::PinEmpty);
        }
        self.side_drop_at(x, y)
    }

    /// 사이드바에 놓을 자리로 강조할 곳: 끌어 오는 파일(드롭 대상)이나 끄는 탭
    pub(super) fn side_drop_shown(&self) -> Option<Side> {
        self.side_drop.or_else(|| self.tab_pin_target())
    }

    /// 탭을 놓았다: 사이드바 위면 그 폴더를 고정하거나 즐겨찾기에 넣고(탭은 그대로), 아니면 보이던 빈자리 그대로 옮기고
    /// 옮긴 칩은 카드 자리에서 새 자리로 미끄러져 들어가게 한다
    pub(super) fn drop_tab(&mut self) {
        if let (Some(side), &Drag::TabMove { pane, tab, .. }) = (self.tab_pin_target(), &self.drag) {
            let Some(dir) = self.panes[pane].tabs.get(tab).and_then(|t| t.loc.dir().map(String::from)) else { return };
            if side == Side::FavEmpty {
                self.add_favorite_paths(&[dir]);
            } else {
                self.pin_one(pane, &dir, None);
            }
            return;
        }
        let Some(d) = self.tab_drag() else { return };
        let Some((q, at)) = d.to else { return };
        if q == d.from && (at == d.tab || at == d.tab + 1) {
            return;
        }
        let id = self.panes[d.from].tabs.get(d.tab).map(|t| t.id);
        self.move_tab(d.from, d.tab, q, at);
        if let Some(id) = id {
            if self.tab_flows.len() <= q {
                self.tab_flows.resize_with(q + 1, SideFlow::default);
            }
            self.tab_flows[q].start_at(format!("t{id}"), d.card.l);
        }
    }

    /// 떠서 따라오는 탭 칩 (모든 칸을 그린 뒤 그 위에)
    pub(super) fn paint_tab_card(&self) {
        let Some(d) = self.tab_drag() else { return };
        let Some(tab) = self.panes[d.from].tabs.get(d.tab) else { return };
        let t = self.theme;
        let g = &self.gfx;
        let r = d.card;
        if !t.high_contrast {
            soft_shadow(g, r, r.h() / 2.0, SHADOW_M.0, SHADOW_M.1, t.dark);
        }
        g.fill_round(r, r.h() / 2.0, t.pane);
        g.stroke_round(r.inset(0.5, 0.5), r.h() / 2.0, if t.high_contrast { t.focus } else { t.border }, 1.0);
        g.text(&tab.loc.title(), R::new(r.l + SP_M, r.t, r.r - SP_M, r.b), Font::Normal, t.text);
    }

    // ---------- 작업 공간 레일 ----------

    /// 레일 아이콘을 끄는 동안의 그림과 놓을 곳. 끄는 중이 아니면 None
    pub(super) fn rail_drag(&self, geom: &RailGeom) -> Option<RailDrag> {
        let Drag::RailMove { from, x, y, grab } = self.drag else { return None };
        let horiz = self.rail_side().horizontal();
        let k = geom.spaces.iter().position(|(i, _)| *i == from)?;
        let base = geom.spaces[k].1;
        let pos = if horiz { x } else { y } - grab;
        // 레일 안에서만 (맨 앞 아이콘 자리와 + 사이)
        let first = along(horiz, geom.spaces[0].1);
        let last = along(horiz, geom.spaces[geom.spaces.len() - 1].1);
        let card = at_along(horiz, base, pos.clamp(first, last));
        let sizes = vec![RAIL_ITEM; geom.spaces.len()];
        let center = along(horiz, card) + RAIL_ITEM / 2.0;
        let plan = strip_plan(&sizes, first, RAIL_PITCH - RAIL_ITEM, Some(k), Some((center, RAIL_ITEM)));
        // 놓을 곳: 보이는 차례 insert 앞 → 공간 번호. 옮긴 뒤의 번호로 바꾼다
        let before = geom.spaces.get(plan.insert).map_or(geom.spaces[geom.spaces.len() - 1].0 + 1, |(i, _)| *i);
        let to = if before > from { before - 1 } else { before };
        Some(RailDrag { from, card, to, plan })
    }

    /// 그릴 레일: 끄는 동안 빈자리를 만들고, 자리가 바뀐 아이콘은 미끄러져 간다. 끄는 아이콘은 빼고 따로 그린다
    pub(super) fn shown_rail(&mut self, geom: &RailGeom) -> (RailGeom, Option<RailDrag>) {
        let horiz = self.rail_side().horizontal();
        let drag = self.rail_drag(geom);
        let keys: Vec<String> = geom.spaces.iter().map(|(i, _)| self.rail_flow_key(*i)).collect();
        let targets: Vec<Option<f32>> = match &drag {
            Some(d) => d.plan.targets.clone(),
            None => geom.spaces.iter().map(|(_, r)| Some(along(horiz, *r))).collect(),
        };
        let motion = motion_on() && (drag.is_some() || self.rail_flow.moving);
        let shown = self.rail_flow.step(&keys, &targets, std::time::Instant::now(), motion);
        if self.rail_flow.moving {
            set_timer(self.hwnd, TIMER_ANIM, 15);
        }
        let spaces = geom
            .spaces
            .iter()
            .zip(shown)
            .filter_map(|(&(i, r), a)| (drag.as_ref().is_none_or(|d| d.from != i)).then(|| (i, a.map_or(r, |a| at_along(horiz, r, a)))))
            .collect();
        (RailGeom { rect: geom.rect, spaces, add: geom.add, settings: geom.settings }, drag)
    }

    fn rail_flow_key(&self, i: usize) -> String {
        format!("w|{}", self.workspaces.list.get(i).map_or("", |w| w.name.as_str()))
    }

    /// 레일 아이콘을 놓았다: 보이던 빈자리 그대로 공간 차례를 바꾸고, 옮긴 아이콘은 카드 자리에서 새 자리로 미끄러져 들어가게 한다
    pub(super) fn drop_rail(&mut self) {
        let geom = self.rail();
        let Some(d) = self.rail_drag(&geom) else { return };
        let key = self.rail_flow_key(d.from);
        // 차례 바꾸기와 저장은 공통 (workspace_ui::move_workspace)
        if !self.move_workspace(d.from, d.to) {
            return;
        }
        self.rail_flow.start_at(key, along(self.rail_side().horizontal(), d.card));
    }

    /// 레일 아이콘을 누른 자리에서 잡은 거리 (아이콘 시작에서 마우스까지, 레일 방향)
    pub(super) fn rail_grab(&self, i: usize, x: f32, y: f32) -> f32 {
        let horiz = self.rail_side().horizontal();
        let geom = self.rail();
        let r = geom.spaces.iter().find(|(k, _)| *k == i).map_or(R::new(x, y, x, y), |(_, r)| *r);
        (if horiz { x - r.l } else { y - r.t }).clamp(0.0, RAIL_ITEM)
    }

    /// 탭·레일의 움직임이 아직 끝나지 않았다
    pub(super) fn strip_flows_moving(&self) -> bool {
        // 보이는 칸만: 칸 수를 줄여 사라진 칸의 움직임은 그려지지 않아 끝나지 않는다
        self.rail_flow.moving || self.tab_flows.iter().take(self.layout.count()).any(|f| f.moving)
    }
}
