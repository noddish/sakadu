//! 그리기

use super::*;
use sakadu::ui::rail::RailSide;
use sakadu::ui::paint::{EntryArt, FilterChip, PaneHover, PaneScene, drive_tip, paint_pane_head, paint_pane_border, paint_pane_list, row_tip_text, size_text_rect};

impl App {
    // ---------- 그리기 ----------

    pub(super) fn paint(&mut self) {
        let _stage = crate::stall::stage("그리기");
        // 목록이 마우스 아래에서 밀리면(휠·키보드 스크롤, 새로 고침) 강조된 줄이 엉뚱한 곳에 남지 않게 지금 자리로 맞춘다
        if matches!(self.drag, Drag::None) && matches!(self.hover, Hit::Row(..)) {
            // 커서 위치를 읽지 못하면 (0, 0) 자리로 본다
            let (x, y) = self.cursor_dip().unwrap_or_else(|| self.screen_dip(POINT::default()));
            let h = self.hit(x, y);
            if h != self.hover {
                self.hover = h;
            }
        }
        self.sync_preview();
        self.sync_quick();
        self.sync_card();
        self.sync_gif();
        self.place_filter_edit(false);
        if !self.gfx.begin(self.hwnd) {
            return;
        }
        self.gfx.clear(self.theme.window);
        // 설정 창은 창 전체를 덮으니 그 아래는 그리지 않는다
        if self.settings.is_some() {
            self.paint_settings();
            self.paint_app_icon();
            self.paint_caption();
            self.paint_tip();
            if self.gfx.end() {
                self.invalidate();
            }
            return;
        }
        self.paint_bar();
        self.paint_workbar();
        self.paint_app_icon();
        self.paint_caption();
        let mut missing = Vec::new();
        for (p, r) in self.pane_rects() {
            self.paint_pane(p, r, &mut missing);
        }
        self.paint_preview(&mut missing);
        self.paint_card(&mut missing);
        // 패널은 칸 다음에: 떠 있을 때 칸 위에 그려진다
        self.paint_sidebar();
        let t = self.theme;
        let (sx, sy) = self.splitters();
        // 가운데(두 선이 만나는 곳)를 끌거나 올리면 두 선을 함께 밝힌다
        let both = matches!(self.drag, Drag::SplitXY) || self.hover == Hit::SplitXY;
        let hot_x = both || matches!(self.drag, Drag::SplitX) || self.hover == Hit::SplitX;
        let hot_y = both || matches!(self.drag, Drag::SplitY) || self.hover == Hit::SplitY;
        if let (Some(r), true) = (sx, hot_x) {
            let cx = r.cx();
            self.gfx.fill_round(R::new(cx - 1.5, r.t + 8.0, cx + 1.5, r.b - 8.0), 1.5, t.focus);
        }
        if let (Some(r), true) = (sy, hot_y) {
            let cy = r.cy();
            self.gfx.fill_round(R::new(r.l + 8.0, cy - 1.5, r.r - 8.0, cy + 1.5), 1.5, t.focus);
        }
        let hot_side = matches!(self.drag, Drag::SideW { .. }) || self.hover == Hit::SideResize;
        if let (Some(r), true) = (self.side_resize_rect(), hot_side) {
            let cx = r.cx();
            self.gfx.fill_round(R::new(cx - 1.5, r.t + 8.0, cx + 1.5, r.b - 8.0), 1.5, t.focus);
        }
        // 끄는 탭 칩은 모든 칸과 패널 위에 떠서 따라온다
        self.paint_tab_card();
        if self.view_menu.is_some() {
            self.paint_view_menu();
        }
        self.paint_toasts();
        self.paint_commands();
        self.paint_tip();
        self.paint_fav_card(&mut missing);
        if self.gfx.end() {
            self.invalidate();
        }
        self.request_thumbs(missing);
    }

    /// 알림: 칸 아래쪽 가운데 어두운 알약 (몇 초 뒤 사라진다).
    /// 검색 패널·보기 메뉴보다 위에 그려, 그 위에서 한 일(검색 결과 복사 등)의 결과도 보이게 한다
    pub(super) fn paint_toasts(&self) {
        let t = self.theme;
        let g = &self.gfx;
        for (p, _) in self.pane_rects() {
            let (Some(m), Some(file_ops::ToastRects { pill: tr, undo, scope })) = (&self.panes[p].tab().message, self.toast_rects(p)) else { continue };
            let pushed = anim_progress(self.toast_at, TOAST_FADE_MS).is_some_and(|f| g.push_fade(f, 0.0, (1.0 - f) * 8.0));
            let (bg, fg) = if t.high_contrast {
                (t.sel, t.sel_text)
            } else if t.dark {
                (Color { r: 0.92, g: 0.93, b: 0.94, a: 1.0 }, Color { r: 0.12, g: 0.14, b: 0.16, a: 1.0 })
            } else {
                (Color { r: 0.12, g: 0.14, b: 0.16, a: 1.0 }, Color { r: 0.95, g: 0.95, b: 0.96, a: 1.0 })
            };
            let radius = tr.h() / 2.0;
            if !t.high_contrast {
                soft_shadow(g, tr, radius, 10.0, 0.18, t.dark);
            }
            g.fill_round(tr, radius, bg);
            if t.high_contrast {
                g.stroke_round(tr.inset(0.5, 0.5), radius, t.border, 1.0);
            }
            g.text(m, R::new(tr.l + 16.0, tr.t, scope.or(undo).map_or(tr.r - 14.0, |b| b.l - 8.0), tr.b), Font::Normal, fg);
            for (b, label, hit) in [(scope, TOAST_SCOPE, Hit::ToastScope(p)), (undo, TOAST_UNDO, Hit::ToastUndo(p))] {
                let Some(b) = b else { continue };
                g.fill_round(b, b.h() / 2.0, alpha(fg, if self.hover == hit { 0.26 } else { 0.14 }));
                let w = g.measure(label, Font::Normal);
                g.text(label, R::new(b.l + (b.w() - w) / 2.0, b.t, b.r, b.b), Font::Normal, fg);
            }
            if pushed {
                g.pop_fade();
            }
        }
    }

    /// 칸 영역 위 도구 막대: 칸 나누기, 새 폴더, 숨김 항목(눈), 검색 (이동 단추는 칸마다 경로 줄에 있다).
    /// 창 단추는 paint_caption
    pub(super) fn paint_workbar(&self) {
        let m = self.toolbar();
        let p = self.active;
        let hover = match self.hover {
            Hit::LayoutPick => ToolbarHover::Layout,
            Hit::NewFolderButton => ToolbarHover::NewFolder,
            Hit::HiddenButton => ToolbarHover::Hidden,
            Hit::SearchButton => ToolbarHover::Search,
            Hit::PalClose => ToolbarHover::SearchClose,
            _ => ToolbarHover::None,
        };
        let open = self.view_menu.map(|v| v.kind);
        paint_toolbar(
            &self.gfx,
            &self.theme,
            &ToolbarScene {
                geom: &m,
                layout: self.layout,
                // 도구 막대에는 이동 단추 묶음이 없다
                can_back: false,
                can_fwd: false,
                can_up: false,
                can_new_folder: self.can_new_folder(p),
                hidden_on: self.show_hidden,
                preview_on: false,
                search_on: self.pal_shown(),
                search_focus: self.pal_focus,
                layout_open: open == Some(view_menu::MenuKind::Layout),
                hover,
            },
        );
        self.paint_update();
    }

    /// 단추에 잠시 올려 두면 보여 줄 (버튼 자리, 이름과 단축키)
    pub(super) fn tip(&self) -> Option<(R, String)> {
        if self.view_menu.is_some() || !matches!(self.drag, Drag::None) {
            return None;
        }
        // 명령 메뉴에는 말풍선을 띄우지 않는다
        if self.cmd.is_some() {
            return None;
        }
        // 앱 아이콘(설정 단추): 설정 창이 열려 있을 때도 같은 자리에 있다
        if self.hover == Hit::SettingsButton {
            return Some((self.settings_button(), (if self.settings.is_some() { "설정 닫기" } else { "설정" }).to_string()));
        }
        // 설정 창: 줄의 설명
        if self.settings.is_some() {
            return self.settings_tip();
        }
        Some(match self.hover {
            Hit::LayoutPick => (self.toolbar().layout, "칸 나누기".to_string()),
            // 말풍선에는 이름만 (단축키는 보이지 않는다)
            Hit::View(p) => (geom(self.pane_rect(p)?).view, "보기 방식".to_string()),
            Hit::CopyPath(p) => (geom(self.pane_rect(p)?).copy, "경로 복사".to_string()),
            Hit::FindButton(p) => (self.find_button_rect(p, &geom(self.pane_rect(p)?))?, "이 폴더에서 찾기 · 목록에서 바로 글자를 쳐도 돼요".to_string()),
            Hit::HiddenButton => (self.toolbar().hidden, (if self.show_hidden { "숨김 항목 감추기" } else { "숨김 항목 보기" }).to_string()),
            Hit::NewFolderButton => (self.toolbar().new_folder, "새 폴더".to_string()),
            Hit::Update => return self.update_chip_tip(false),
            Hit::UpdateClose => return self.update_chip_tip(true),
            Hit::Back(p) => (geom(self.pane_rect(p)?).back, "뒤로".to_string()),
            Hit::Fwd(p) => (geom(self.pane_rect(p)?).fwd, "앞으로".to_string()),
            Hit::Up(p) => (geom(self.pane_rect(p)?).up, "위로".to_string()),
            // 새로 고침은 단축키도 함께 (keys.txt에서 바꾼 키를 따른다. 키를 지웠으면 이름만)
            Hit::Refresh(p) => (
                geom(self.pane_rect(p)?).refresh,
                match self.keys.get(crate::keys::Action::Refresh) {
                    Some(k) => format!("새로 고침  {}", k.label()),
                    None => "새로 고침".to_string(),
                },
            ),
            Hit::Side(s) => return self.side_tip(s),
            Hit::SearchButton => (self.search_button(), "검색".to_string()),
            // 레일의 공간 아이콘: 이름. 패널이 열려 있는 지금 공간에는 붙이지 않는다 (이름이 패널 머리에 보인다)
            Hit::Rail(i) if Some(i) == self.workspaces.current && self.side_panel() == Some(Panel::Main) => return None,
            Hit::Rail(i) => (self.rail().spaces.iter().find(|(k, _)| *k == i)?.1, self.workspaces.list.get(i)?.name.clone()),
            Hit::RailAdd => (self.rail().add, "새 작업 공간 (지금 화면으로)".to_string()),
            // 드롭박스형의 접힌 단추: 지금 공간의 이름 (패널이 떠 있으면 머리에 보이니 붙이지 않는다)
            Hit::WsCompact if self.side_panel() == Some(Panel::Main) => return None,
            Hit::WsCompact => (self.drop_compact_rect()?, self.workspaces.current_name()?.to_string()),
            Hit::WsCarousel(h) => return self.carousel_tip(h),
            Hit::SidePin => (self.side_pin_rect()?, "접기".to_string()),
            Hit::PalClose => (self.pal_close_rect(), "검색 닫기".to_string()),
            // 검색 입력 칸: 찾는 방법 (전에는 빈 패널에 늘 적혀 있었다)
            Hit::SearchField => (self.toolbar().search, "띄어 쓰면 모두 포함 · | 는 또는 · 끝에 \\ 는 경로".to_string()),
            Hit::PalScope(_) => return self.pal_count_tip(),
            Hit::Start(p, i) => return self.start_tip(p, i),
            Hit::PreviewPin | Hit::PreviewOpen | Hit::PreviewHead => return self.preview_tip(),
            Hit::CardExpand | Hit::CardClose => return self.card_tip(),
            Hit::Row(p, vi) => return self.name_tip(p, vi),
            Hit::Tab(p, i) => return self.tab_tip(p, i),
            Hit::TabMore(p, back) => {
                let trs = self.chips(p, &geom(self.pane_rect(p)?)).0;
                let (n, _) = tab_more_target(&trs, back)?;
                (tab_more(&trs)[usize::from(!back)]?, format!("{}에 탭 {n}개 더", if back { "앞" } else { "뒤" }))
            }
            Hit::ZoneHead(p, z) | Hit::ZoneName(p, z) => return self.zone_name_tip(p, z),
            _ => return None,
        })
    }

    /// 가운데를 줄여 보인 파일 이름 위에 올리면 전체 이름 (자모로 나뉜 한글은 합쳐서). 다 보이는 이름에는 말풍선이 없다.
    /// 드라이브는 크기 칸에 남은·전체 용량이 다 보이지 않으면 (칸이 좁거나 열이 숨었으면) 그 수치도 알려 준다
    fn name_tip(&self, p: usize, vi: usize) -> Option<(R, String)> {
        let pane = &self.panes[p];
        let tab = pane.tab();
        let e = tab.entry_at(vi)?;
        let raw = geom(self.pane_rect(p)?).list;
        let cols = self.dcols(p, raw);
        // 그리기와 같은 배치로 (분류 방법의 묶음 머리글만큼 밀린 자리)
        let (_, grid) = self.grid(p)?;
        let nr = name_rect_in(grid.cell, tree_name_col(cols.name, tab, vi), grid.place(&self.stuck(p), vi, tab.scroll))?;
        let (_, cut) = self.gfx.fit_name(e.name(), sakadu::ui::paint::name_room(&self.gfx, nr, tab.scope_tag(e)));
        let name = cut.then(|| sakadu::typo::display_name(&e.name_string()).into_owned());
        let size_cell = if pane.view.has_columns() { cols.size.map(|c| size_text_rect(c, nr.t)) } else { None };
        row_tip_text(name, drive_tip(&self.gfx, e, size_cell)).map(|text| (nr, text))
    }

    /// 이름이 잘린 탭에 올리면 전체 이름. 다 보이는 탭에는 말풍선이 없다
    fn tab_tip(&self, p: usize, i: usize) -> Option<(R, String)> {
        let tr = *self.chips(p, &geom(self.pane_rect(p)?)).0.get(i)?;
        let title = self.panes[p].tabs.get(i)?.loc.title();
        let room = tr.w() - SP_M - if self.panes[p].tabs.len() > 1 { SP_XL + SP_HAIR } else { SP_M };
        (self.gfx.measure(&title, Font::Normal) > room).then(|| (tr, title.to_string()))
    }

    /// 버튼 위에 마우스가 바뀌면 말풍선을 숨기고, 잠시 머무르면 보이게 한다
    pub(super) fn update_tip(&mut self) {
        // 말풍선이 떠 있던 채로 옆 단추로 옮기면 곧바로 보인다 (Windows 말풍선의 다시 보이기와 같다)
        let follow = std::mem::replace(&mut self.tip_shown, false);
        if self.tip().is_some() {
            set_timer(self.hwnd, TIMER_TIP, if follow { 100 } else { 600 });
        } else {
            kill_timer(self.hwnd, TIMER_TIP);
        }
    }

    pub(super) fn paint_tip(&self) {
        // 즐겨찾기 항목은 말풍선 대신 정보 카드 (sidebar::paint_fav_card)
        if matches!(self.hover, Hit::Side(Side::Fav(crate::favorites::Row::Item { .. }))) {
            return;
        }
        let Some((b, text)) = self.tip().filter(|_| self.tip_shown) else { return };
        let t = self.theme;
        let (label, key) = split_tip_key(&text);
        let key_w = key.map_or(0.0, |k| 8.0 + self.gfx.measure(k, Font::Small) + 10.0);
        // 창보다 긴 글(긴 파일 이름, 설명)은 자르지 않고 줄을 바꾼다: 잘린 것을 다 보여 주려고 뜨는 말풍선이다
        let most = (self.w - MARGIN * 2.0).max(40.0);
        let lines = self.gfx.wrap(label, most - 20.0 - key_w, Font::Normal);
        let w = (lines.iter().map(|s| self.gfx.measure(s, Font::Normal)).fold(0.0, f32::max) + 20.0 + key_w).min(most);
        let h = 28.0 + (lines.len() as f32 - 1.0) * TIP_LINE_H;
        // 세로 레일의 아이콘은 레일 안쪽 옆에(아래쪽 설정이 창 밖으로 나가지 않게), 가로 레일과 작업 줄 단추는 아래에.
        // 창 아래쪽 가까이(아래 레일, 시작 화면 카드, 패널 마지막 줄)에서는 단추 위로 올린다
        let beside = match self.rail_side() {
            side @ (RailSide::Left | RailSide::Right) if self.ws_view() == sakadu::ui::ws_switch::WsView::Rail && self.rail().rect.contains(b.cx(), b.cy()) => Some(side),
            _ => None,
        };
        let r = if let Some(side) = beside {
            let cy = (b.cy()).clamp(MARGIN + h / 2.0, (self.h - MARGIN - h / 2.0).max(MARGIN + h / 2.0));
            let l = if side == RailSide::Left { b.r + 8.0 } else { b.l - 8.0 - w };
            R::new(l, cy - h / 2.0, l + w, cy + h / 2.0)
        } else {
            let l = (b.cx() - w / 2.0).clamp(MARGIN, (self.w - MARGIN - w).max(MARGIN));
            if b.b + 8.0 + h > self.h - MARGIN { R::new(l, b.t - 8.0 - h, l + w, b.t - 8.0) } else { R::new(l, b.b + 8.0, l + w, b.b + 8.0 + h) }
        };
        let (bg, fg) = match () {
            _ if t.high_contrast => (t.pane, t.text),
            _ if t.dark => (Color { r: 0.24, g: 0.25, b: 0.27, a: 1.0 }, t.text),
            _ => (t.text, Color::WHITE),
        };
        let fade = anim_progress(self.tip_at, TIP_FADE_MS);
        let pushed = fade.is_some_and(|f| {
            let off = (1.0 - f) * 4.0;
            match beside {
                Some(RailSide::Left) => self.gfx.push_fade(f, -off, 0.0),
                Some(_) => self.gfx.push_fade(f, off, 0.0),
                None => self.gfx.push_fade(f, 0.0, -off),
            }
        });
        if !t.high_contrast {
            soft_shadow(&self.gfx, r, R_CTRL, 8.0, 0.14, t.dark);
        }
        self.gfx.fill_round(r, R_CTRL, bg);
        if t.high_contrast {
            self.gfx.stroke_round(r.inset(0.5, 0.5), R_CTRL, t.border, 1.0);
        }
        for (i, line) in lines.iter().enumerate() {
            let t = r.t + i as f32 * TIP_LINE_H;
            self.gfx.text(line, R::new(r.l + 10.0, t, r.r - 6.0 - key_w, t + 28.0), Font::Normal, fg);
        }
        if let Some(k) = key {
            let kr = R::new(r.r - 10.0 - (key_w - 8.0), r.t + 4.0, r.r - 10.0, r.b - 4.0);
            self.gfx.fill_round(kr, 4.0, alpha(fg, 0.16));
            self.gfx.text(k, R::new(kr.l + 5.0, kr.t, kr.r, kr.b), Font::Small, fg);
        }
        if pushed {
            self.gfx.pop_fade();
        }
    }

    pub(super) fn paint_pane(&mut self, p: usize, r: R, missing: &mut Vec<crate::thumbs::Request>) {
        let t = self.theme;
        let active = p == self.active;
        let multi = self.layout.count() > 1;
        let edit_mode = self.edit_mode;
        // 키보드가 사이드바 즐겨찾기에 있으면 칸의 포커스 테두리는 그리지 않는다 (포커스 표시는 한 곳에만)
        let keyboard_here = active && !self.fav_focus;
        let thumb_drag = matches!(self.drag, Drag::Thumb { pane, .. } if pane == p);
        // 끌고 있는 탭: 떠오른 칩과 놓을 곳 (strip_drag.rs)
        let tab_drag = self.tab_drag();
        // 끌어 놓을 대상: 다른 칸에서 끌어 온 탭이나 파일을 이 칸에, 또는 이 칸의 줄(폴더)에
        let tab_target = tab_drag.as_ref().is_some_and(|d| d.from != p && d.to.is_some_and(|(q, _)| q == p));
        let drop_on_pane = tab_target || matches!(self.drop_hover, Some((dp, None)) if dp == p);
        let drop_row = match self.drop_hover {
            Some((dp, Some(vi))) if dp == p => Some(vi),
            _ => None,
        };
        let drop_zone = self.drop_zone.filter(|(dp, _)| *dp == p).map(|(_, z)| z);
        // 경로 줄 왼쪽 이동 단추: 뒤로·앞으로는 그 탭의 방문 기록, 위로는 폴더일 때 (새로 고침은 늘 쓸 수 있다)
        let nav = {
            let tab = self.panes[p].tab();
            Some((!tab.back.is_empty(), !tab.fwd.is_empty(), can_go_up(&tab.loc)))
        };
        // 네모 상자 고르기 (화면 좌표)
        let marquee = match self.drag {
            Drag::Marquee { pane, x0, y0, x, y } if pane == p => {
                let scroll = self.panes[p].tab().scroll;
                // 시작점은 스크롤 0 기준이다: 지금 화면으로 (따라오는 고정 묶음 아래로 가려진 자리는 묶음의 아래 끝에)
                let (x0, y0) = match self.grid(p) {
                    Some((_, g)) if g.horiz => (x0 - scroll, y0),
                    Some((list, g)) => (x0, g.marquee_y(&self.stuck(p), list, g.scrolled_y(y0, scroll))),
                    None => (x0, y0 - scroll),
                };
                Some(R::new(x0.min(x), y0.min(y), x0.max(x), y0.max(y)))
            }
            _ => None,
        };
        let g = geom(r);
        let (tabs, add) = self.chips(p, &g);
        // 끄는 동안 빈자리를 만들고, 자리가 바뀐 칩은 미끄러져 간다 (끄는 칩은 따로 떠서 그린다)
        // 탭을 끄는 동안에는 칩이 비켜나므로 가려진 탭 표시를 거둔다
        let more = if tab_drag.is_some() { [None, None] } else { tab_more(&tabs) };
        let (tabs, add) = self.shown_chips(p, &tabs, add, tab_drag.as_ref());
        let count_text = self.foot_text(p);
        let count_rect = self.head_right_rect(p, &g);
        // 팝업이 열려 있으면 입력 상자(자식 창)는 화면 밖에 있으니 필터 글자를 직접 그린다
        let edit_in_chip = active && !(self.view_menu.is_some() || self.settings.is_some());
        let filter = self.filter_shown(p).then(|| {
            let chip = filter_chip(&g);
            let (edit, count, clear) = self.filter_parts(p, chip);
            FilterChip { chip, edit, count, clear, count_text: self.filter_count_text(p), draw_text: !edit_in_chip }
        });
        // 시작 화면이면 머리글·목록 대신 그릴 카드와 줄
        let start = self.start_view(p);
        let folder_icon = if start.is_some() { self.types.folder().1 } else { -1 };
        let start_focus = (keyboard_here && self.start_keys).then(|| self.panes[p].tab().cursor);
        let start_hover = match self.hover {
            Hit::Start(hp, i) if hp == p => Some(i),
            _ => None,
        };
        let hint = self.list_hint(p);
        // 늦게 읽히는 폴더의 막대 (0.3초 안에 끝나면 보이지 않는다, 애니메이션을 끄면 글자만)
        let loading = {
            let tab = self.panes[p].tab();
            let motion = sidebar::motion_on();
            tab.loading_since.filter(|_| !tab.offline).map(|s| s.elapsed().as_millis()).filter(|ms| *ms >= LOADING_SHOW_MS && motion).map(|ms| (ms % 1400) as f32 / 1400.0)
        };
        let net_button = self.net_button(p);
        let hover = pane_hover(self.hover, p);
        // 이 칸의 보기 방식 메뉴가 열려 있으면 경로 줄의 단추를 켜진 모양으로
        let view_open = self.view_menu.filter(|m| m.kind == view_menu::MenuKind::View).map(|m| m.pane);
        // 목록의 수정한 날짜를 짧게(오늘·어제) 쓸지와 그 기준 시각
        let (short_dates, now) = (self.look.dates != "full", crate::listing::now_filetime());
        let cols = self.cols(p);
        let rename_box = if edit_mode == EditMode::Rename(p) { self.rename_box(p) } else { None };
        // 머리글에서 고치는 Link 이름의 상자 (다른 이름 상자와 같은 테두리)
        let zone_name_box = match edit_mode {
            EditMode::SpaceName(q, i) if q == p => self.space_name_rect(p, i),
            _ => None,
        };
        let find_button = self.find_button_rect(p, &g);
        let wide = self.look.wide_cols;
        let find_hot = matches!(self.hover, Hit::FindButton(q) if q == p);
        let picked_tabs = self.picked_tabs(p);
        let App { gfx, panes, types, thumb_failed, places, .. } = self;
        let pane = &panes[p];
        let scene = PaneScene {
            r,
            tabs: &pane.tabs,
            current: pane.active,
            sort: pane.sort.header(),
            cols,
            view: pane.view,
            wide,
            active,
            multi,
            keyboard_here,
            hover,
            chips: tabs,
            add,
            more,
            count_text,
            count_rect,
            count_hot: false,
            filter,
            // 책갈피 단추는 없다 (이 공간에 고정은 끌어 놓기·우클릭 메뉴·Ctrl+D, #181)
            starred: None,
            view_button: (pane.tab().loc != Location::Start).then_some(view_open == Some(p)),
            nav,
            root: Some("내 PC"),
            address: edit_mode == EditMode::Address(p),
            address_text: None,
            rename_box,
            dragged_tab: None,
            tab_drop: None,
            picked_tabs,
            drop_on_pane,
            drop_row,
            drop_zone,
            marquee,
            scroll_drag: thumb_drag,
            hint,
            net_button,
            loading,
            short_dates,
            now,
        };
        paint_pane_head(gfx, &t, &scene);
        // 칩 줄의 돋보기 (이 폴더에서 찾기): 새 탭(+)과 같은 모양. 올리면 옅은 바탕
        if let Some(fr) = find_button {
            let hot = find_hot;
            if hot {
                gfx.fill_round(fr, fr.h() / 2.0, t.hover);
            }
            gfx.glyph(G_SEARCH, fr, false, if hot { t.text } else { t.dim });
        }
        // 시작 화면: 머리글·목록 자리에 카드와 줄
        if let Some(sv) = &start {
            start::paint_start_view(gfx, &t, places, folder_icon, sv, start_hover, start_focus);
            paint_pane_border(gfx, &t, &scene);
            return;
        }
        paint_pane_list(gfx, &mut WinArt { types, thumb_failed, missing }, &t, &scene);
        if let Some(b) = zone_name_box {
            edit_frame(gfx, &t, b);
        }
        paint_pane_border(gfx, &t, &scene);
    }

    /// 목록 자리의 안내 글: 불러오는 중(늦을 때만), 열 수 없음, 빈 폴더, 필터에 맞는 것 없음
    fn list_hint(&self, p: usize) -> Option<String> {
        let tab = self.panes[p].tab();
        match &tab.state {
            LoadState::Loading if tab.loading_since.is_some_and(|s| s.elapsed().as_millis() >= LOADING_SHOW_MS) => {
                let slow = tab.loading_since.is_some_and(|s| s.elapsed().as_secs() >= 3);
                let place = tab.loc.dir().unwrap_or_default();
                Some(if slow { format!("불러오는 중… 응답을 기다리고 있어요\n{place}\n다른 칸·탭은 그대로 쓸 수 있어요") } else { format!("불러오는 중…\n{place}") })
            }
            LoadState::Error(msg) => Some(match &tab.net_fix {
                Some(f) if f.ask => format!("로그인이 필요해요\n{}\n로그인하면 이 폴더를 열어요", f.share),
                Some(f) => format!("네트워크 드라이브의 연결이 끊겨 있어요\n{}\n다시 연결하거나 F5로 다시 시도해요", f.share),
                None => format!("폴더를 열 수 없어요\n{msg}\nF5를 누르면 다시 시도해요"),
            }),
            LoadState::Ready if tab.entries.is_empty() => Some("빈 폴더예요".to_string()),
            LoadState::Ready if tab.view.is_empty() && !tab.filter.is_empty() => Some(format!("필터 ‘{}’에 맞는 항목이 없어요", tab.filter)),
            LoadState::Ready if tab.view.is_empty() => Some("숨김 항목만 있어요".to_string()),
            _ => None,
        }
    }
}

/// 칸 p 안에서 마우스가 올라간 곳 (공통 칸 그리기에 넘긴다)
fn pane_hover(h: Hit, p: usize) -> PaneHover {
    match h {
        Hit::Tab(q, i) if q == p => PaneHover::Tab(i),
        Hit::TabClose(q, i) if q == p => PaneHover::TabClose(i),
        Hit::TabAdd(q) if q == p => PaneHover::TabAdd,
        Hit::TabMore(q, back) if q == p => PaneHover::TabMore(back),
        Hit::Back(q) if q == p => PaneHover::Back,
        Hit::Fwd(q) if q == p => PaneHover::Fwd,
        Hit::Up(q) if q == p => PaneHover::Up,
        Hit::Refresh(q) if q == p => PaneHover::Refresh,
        Hit::CopyPath(q) if q == p => PaneHover::CopyPath,
        Hit::View(q) if q == p => PaneHover::ViewPick,
        Hit::Crumb(q, i) if q == p => PaneHover::Crumb(i),
        Hit::CrumbEmpty(q) if q == p => PaneHover::CrumbEmpty,
        Hit::Header(q, key) if q == p => PaneHover::Header(key.column()),
        Hit::Row(q, vi) | Hit::TreeToggle(q, vi) if q == p => PaneHover::Row(vi),
        Hit::Thumb(q) | Hit::Track(q) if q == p => PaneHover::Scroll,
        Hit::HThumb(q) | Hit::HTrack(q) if q == p => PaneHover::HScroll,
        Hit::FilterClear(q) if q == p => PaneHover::FilterClear,
        Hit::NetFix(q) if q == p => PaneHover::NetFix,
        Hit::ZoneName(q, z) if q == p => PaneHover::ZoneName(z),
        _ => PaneHover::None,
    }
}

/// 칸 그리기의 Windows 갈고리: 시스템 아이콘·유형 이름, 썸네일 (아직 없는 썸네일은 missing에 모아 나중에 만든다)
struct WinArt<'a> {
    types: &'a mut FileTypes,
    thumb_failed: &'a HashSet<String>,
    missing: &'a mut Vec<crate::thumbs::Request>,
}

impl EntryArt<Gfx> for WinArt<'_> {
    fn icon(&mut self, g: &mut Gfx, _: &Tab, e: &Entry, r: R) {
        g.icon(if e.icon >= 0 { e.icon } else { self.types.for_entry(e).1 }, r);
    }

    fn thumbnail(&mut self, g: &mut Gfx, tab: &Tab, e: &Entry, bx: R, size: f32, opacity: f32) -> bool {
        // 압축 파일 안은 썸네일을 만들지 않는다 (아이콘만)
        if tab.in_archive {
            return false;
        }
        let px = (size * g.dpi / 96.0).round() as u32;
        let Some(path) = tab.path_of(e) else { return false };
        let key = thumb_key(&path, e.modified, px, false);
        let ok = g.thumb(&key, bx, opacity);
        if !ok && !self.thumb_failed.contains(&key) {
            self.missing.push(crate::thumbs::Request { key, path, px, only_thumb: false, page: None });
        }
        ok
    }

    fn type_name(&mut self, _: &Tab, e: &Entry) -> String {
        self.types.for_entry(e).0.clone()
    }
}
