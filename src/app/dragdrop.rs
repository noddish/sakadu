//! 드래그 앤 드롭

use super::*;

impl App {
    // ---------- 드래그 앤 드롭 ----------

    /// 드롭 위치의 대상. 폴더 행 위면 그 폴더, 패널 안 다른 곳이면 패널의 현재 폴더.
    /// 사이드바는 위쪽(고정 목록)이면 이 작업 공간에 고정, '모든 공간' 구역이면 즐겨찾기에 넣기
    pub fn drop_dir_at(&mut self, pt: POINTL) -> DropAt {
        let (x, y) = self.screen_dip(POINT { x: pt.x, y: pt.y });
        // 레일 띠 안이면 그 자리의 것 (그리기·누르기와 같은 띠)
        let on_rail = self.bar_hit(x, y);
        let over_side = self.settings.is_none() && (on_rail.is_some() || self.side_panel_rect().is_some_and(|r| r.contains(x, y)));
        if over_side && matches!(self.hover, Hit::Crumb(..)) {
            self.hover = Hit::None;
            self.invalidate();
        }
        // 레일의 지금 공간 아이콘(드롭박스형은 접힌 단추) 위에 놓으면 이 공간에 고정한다 (패널이 닫혀 있어도)
        if let (Some(h), true) = (on_rail, self.settings.is_none()) {
            let side = self.on_space_button(h).then_some(Side::PinEmpty);
            if self.drop_hover.take().is_some() | self.drop_zone.take().is_some() || side != self.side_drop {
                self.side_drop = side;
                self.invalidate();
            }
            return if side.is_some() { DropAt::Pins } else { DropAt::None };
        }
        if self.settings.is_none() && self.side_panel_rect().is_some_and(|r| r.contains(x, y)) {
            let side = self.side_file_drop_at(x, y);
            if self.drop_hover.take().is_some() | self.drop_zone.take().is_some() || side != self.side_drop {
                self.side_drop = side;
                self.invalidate();
            }
            return match side {
                Some(Side::FavEmpty) => DropAt::Favorites,
                Some(Side::Link(i)) => self.spaces.get(i).map_or(DropAt::None, |s| DropAt::Link(s.folder.clone(), s.folder_id)),
                Some(_) => DropAt::Pins,
                None => DropAt::None,
            };
        }
        if self.side_drop.take().is_some() {
            self.invalidate();
        }
        // 공유 구역(#145)에 놓으면 그 구역(칸, 번호): 칸 테두리 대신 구역 머리글을 강조한다
        let mut zone: Option<(usize, u8)> = None;
        let (hover, dir) = match self.hit(x, y) {
            Hit::Row(p, vi) | Hit::TreeToggle(p, vi) => {
                let tab = self.panes[p].tab();
                match tab.entry_at(vi) {
                    Some(e) if e.is_dir() => (Some((p, Some(vi))), tab.path_of(e)),
                    // 공유 구역의 파일 위: 그 공유 폴더로
                    Some(e) if e.zone > 0 => {
                        zone = Some((p, e.zone));
                        (Some((p, None)), tab.zone_folder(e.zone).map(String::from))
                    }
                    _ => (Some((p, None)), tab.loc.dir().map(String::from)),
                }
            }
            Hit::ZoneHead(p, z) => {
                zone = Some((p, z));
                (Some((p, None)), self.panes[p].tab().zone_folder(z).map(String::from))
            }
            // 목록 아래 빈 곳: 마지막 구역이 공유 구역이면 그 아래는 그 구역으로 보인다 → 그 공유 폴더로
            Hit::ListEmpty(p) => match self.zone_at(p, y) {
                Some((z, folder)) => {
                    zone = Some((p, z));
                    (Some((p, None)), folder)
                }
                None => (Some((p, None)), self.panes[p].tab().loc.dir().map(String::from)),
            },
            Hit::Tab(p, t) => (Some((p, None)), self.panes[p].tabs[t].loc.dir().map(String::from)),
            // 경로 조각: 그 단계의 폴더로 놓는다. 칸 테두리 대신 조각을 강조한다 (아래 crumb_drop)
            Hit::Crumb(p, i) => {
                let target = self
                    .pane_rect(p)
                    .and_then(|r| crumbs(&self.gfx, geom(r).crumbs, &self.panes[p].tab().loc, Some("내 PC")).into_iter().nth(i))
                    .and_then(|c| c.target.dir().map(String::from));
                (None, target)
            }
            h => match h.pane() {
                Some(p) => (Some((p, None)), self.panes[p].tab().loc.dir().map(String::from)),
                None => (None, None),
            },
        };
        // 압축 파일 안에는 놓지 않는다 (읽기만 한다)
        let dir = dir.filter(|d| crate::archive::archive_of(d).is_none());
        let hover = if dir.is_some() { hover } else { None };
        // 구역에 놓을 때는 구역 머리글만 강조한다 (칸 테두리는 그리지 않는다). 놓을 수 없으면 아무것도
        let zone = zone.filter(|_| dir.is_some());
        let hover = if zone.is_some() { None } else { hover };
        if zone != self.drop_zone {
            self.drop_zone = zone;
            self.invalidate();
        }
        // 놓을 경로 조각은 마우스를 올린 것처럼 강조한다 (끄는 동안에는 마우스 이동 메시지가 오지 않는다)
        let crumb = match self.hit(x, y) {
            Hit::Crumb(p, i) if dir.is_some() => Some(Hit::Crumb(p, i)),
            _ => None,
        };
        if let Some(h) = crumb {
            if self.hover != h {
                self.hover = h;
                self.invalidate();
            }
        } else if matches!(self.hover, Hit::Crumb(..)) {
            self.hover = Hit::None;
            self.invalidate();
        }
        if hover != self.drop_hover {
            self.drop_hover = hover;
            self.invalidate();
        }
        dir.map_or(DropAt::None, DropAt::Dir)
    }

    /// 공유 공간의 공유 폴더인지 (그 공간 이름). 놓기·붙여넣기 알림과 끌어 내보낼 때의 기본 동작에 쓴다
    pub fn shared_space_of(&self, dir: &str) -> Option<String> {
        self.spaces.of_folder(dir).and_then(|i| self.spaces.get(i)).map(|s| s.name.clone())
    }

    /// 그 경로가 공유 폴더 안에 있는지 (공유 파일). 범위 폴더(#168) 안의 파일도 친다
    pub fn in_shared_folder(&self, path: &str) -> bool {
        util::parent(path).is_some_and(|d| self.spaces.part_at(&d).is_some())
    }

    /// 공유 폴더에 놓았다: 어느 폴더에 들어갔는지 알린다 (구역에서는 폴더가 보이지 않아 어디에 갔는지 모를 수 있다)
    pub fn note_shared_drop(&mut self, dest: &str) {
        if let Some(name) = self.shared_space_of(dest) {
            let folder = util::file_name(dest).to_string();
            self.flash(self.active, format!("Link 폴더 ‘{folder}’에 넣었어요 · ‘{name}’에 연결된 폴더에서 모두 보여요"));
            return;
        }
        // Link 폴더를 연 탭의 연결된 폴더 구역(#168): Link가 아니라 그 폴더 하나에만 들어간다. 그 폴더를 그대로 연 칸이 있으면 알리지 않는다 (보인다)
        let same = |d: &str| sakadu::spaces::same_dir(d, dest);
        let tabs = || (0..self.layout.count()).map(|p| self.panes[p].tab());
        if tabs().any(|t| t.zones.iter().any(|z| z.member && same(&z.folder))) && !tabs().any(|t| t.loc.dir().is_some_and(same)) {
            self.flash(self.active, format!("‘{}’ 폴더에만 넣었어요", util::file_name(dest)));
        }
    }

    pub fn clear_drop_hover(&mut self) {
        if self.drop_hover.take().is_some() | self.side_drop.take().is_some() | self.drop_zone.take().is_some() {
            self.invalidate();
        }
        if matches!(self.hover, Hit::Crumb(..)) {
            self.hover = Hit::None;
            self.invalidate();
        }
    }
}
