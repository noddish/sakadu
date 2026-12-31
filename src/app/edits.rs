//! 입력 상자 (필터·이름 바꾸기·경로 입력 등)

use super::*;

/// 파일 이름 상자를 이름보다 이만큼 넓게 둔다: 테두리에서 입력 상자까지 4px씩, 입력 상자 안 여백 2px씩,
/// 그리고 한 글자를 더 쳐도 상자가 넓어지기 전에 글자가 밀려나지 않을 여유
const RENAME_ROOM: f32 = 8.0 + 4.0 + 16.0;
/// 옆으로 밀린 이름 상자가 이만큼도 안 보이면 가려진 것으로 친다
const RENAME_MIN_VISIBLE: f32 = 48.0;

/// 파일 이름 상자를 확정한 결과
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RenameEnd {
    /// 바꿀 것이 없어 닫았다 (그대로이거나 비웠거나, Enter가 아닐 때 쓸 수 없는 이름)
    Closed,
    /// 이름 바꾸기 작업을 시작했다
    Started,
    /// 쓸 수 없는 이름이라 친 그대로 상자를 열어 두었다 (Enter)
    Stayed,
    /// 확장자를 바꿔 확인 창을 띄운다
    Asked,
    /// 파일 이름 상자가 아니었다 (즐겨찾기·고정·작업 공간 이름)
    Other,
}

impl App {
    // ---------- 입력 상자 ----------

    pub(super) fn apply_edit_font(&mut self) {
        let font = make_edit_font(self.gfx.dpi, &self.look.font);
        for h in [self.filter_edit, self.rename_edit, self.addr_edit, self.search_edit, self.cmd_edit] {
            unsafe {
                SendMessageW(h, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
                // EC_LEFTMARGIN | EC_RIGHTMARGIN, 좌우 2px
                SendMessageW(h, EM_SETMARGINS, Some(WPARAM(3)), Some(LPARAM(2 | (2 << 16))));
            }
        }
        if !self.edit_font.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.edit_font.into());
            }
        }
        self.edit_font = font;
    }

    pub(super) fn rename_rect(&self, p: usize) -> Option<R> {
        let list = self.list_rect(p)?;
        let pane = &self.panes[p];
        let tab = pane.tab();
        // 그리기와 같은 배치로: 분류 방법을 켰으면 묶음 머리글만큼 밀린 자리다.
        // 따라오는 고정 묶음과 위에 붙은 폴더 줄(#225) 아래에 가려진 줄은 보이지 않는 것으로 친다 (묶음의 줄은 늘 보인다).
        // 붙은 폴더 줄의 이름을 고치는 중이면 붙은 자리에 둔다
        let (_, grid) = self.grid(p)?;
        let dl = self.dlist(p, list);
        let stuck = self.stuck(p);
        let shown = match stuck.iter().find(|k| k.vi == tab.cursor) {
            Some(k) => R::new(dl.l, k.seen.t, dl.r, k.seen.b),
            None if grid.is_frozen(tab.cursor) => dl,
            None => grid.uncovered(&stuck, dl),
        };
        let r = name_edit_rect_in(shown, grid.cell, tree_name_col(self.dcols(p, list).name, tab, tab.cursor), grid.place(&stuck, tab.cursor, tab.scroll))?;
        // 옆으로 넘겨 이름 자리가 목록 밖으로 나가면 보이는 만큼만 쓴다. 칸이 이름 열보다 좁아도 이름을 고칠 수 있게 한다.
        // 보이는 폭이 너무 좁으면(밀어서 거의 가려졌으면) 보이지 않는 것으로 친다 (세로로 가려진 줄과 같다)
        let r = R::new(r.l.max(list.l), r.t, r.r.min(list.r), r.b);
        (r.w() >= RENAME_MIN_VISIBLE).then_some(r)
    }

    /// 파일 이름 상자의 테두리 자리: 커서 줄의 이름 자리를 고치는 이름이 다 보이게 넓힌 것 (그리기와 입력 상자 놓기가 같이 쓴다).
    /// 줄이 다 보이지 않으면 None
    pub(super) fn rename_box(&self, p: usize) -> Option<R> {
        let slot = self.rename_rect(p)?;
        let list = self.list_rect(p)?;
        Some(widen_name_edit(slot, list, self.panes[p].view, self.rename_text_w() + RENAME_ROOM))
    }

    /// 이름 상자에 든 글자의 폭 (DIP). 입력 상자 글꼴로 잰다
    fn rename_text_w(&self) -> f32 {
        let text: Vec<u16> = edit_text(self.rename_edit).encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let dc = GetDC(Some(self.rename_edit));
            let old = SelectObject(dc, self.edit_font.into());
            let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            SelectObject(dc, old);
            ReleaseDC(Some(self.rename_edit), dc);
        }
        size.cx as f32 / self.scale()
    }

    /// 창 좌표 x(DIP)에 가장 가까운 이름 상자의 글자 위치 (입력 상자 밖이면 가까운 끝)
    fn rename_char_at(&self, x: f32) -> usize {
        let mut rc = RECT::default();
        let mut pt = [POINT { x: (x * self.scale()).round() as i32, y: 0 }];
        unsafe {
            let _ = GetClientRect(self.rename_edit, &mut rc);
            MapWindowPoints(Some(self.hwnd), Some(self.rename_edit), &mut pt);
        }
        let (ex, ey) = (pt[0].x.clamp(0, (rc.right - 1).max(0)) as u32, (rc.bottom / 2).max(0) as u32);
        let r = unsafe { SendMessageW(self.rename_edit, EM_CHARFROMPOS, None, Some(LPARAM(((ey << 16) | (ex & 0xFFFF)) as isize))) };
        (r.0 as u32 & 0xFFFF) as usize
    }

    /// 마우스가 칸 p의 이름 상자(테두리 안) 위에 있으면 그 자리의 글자 위치
    fn rename_char_at_cursor(&self, p: usize) -> Option<usize> {
        let (x, y) = self.cursor_dip()?;
        self.rename_box(p)?.contains(x, y).then(|| self.rename_char_at(x))
    }

    /// 이름 상자 테두리 안을 눌렀으면(입력 상자 둘레의 여백 포함) 그 자리에 캐럿을 둔다. 눌렀으면 true
    pub(super) fn rename_box_click(&mut self, x: f32, y: f32) -> bool {
        let EditMode::Rename(p) = self.edit_mode else { return false };
        if !self.rename_box(p).is_some_and(|b| b.contains(x, y)) {
            return false;
        }
        let i = self.rename_char_at(x);
        set_edit_sel(self.rename_edit, i, i as isize);
        self.focus();
        true
    }

    /// 이름 상자 글자가 바뀌었다: 파일 이름 상자는 이름이 다 보이게 폭을 다시 맞춘다
    pub(super) fn rename_changed(&mut self) {
        if matches!(self.edit_mode, EditMode::Rename(_)) {
            self.layout_edits();
            self.invalidate();
        }
    }

    /// 실제 Win32 입력 상자(한글 IME 지원)를 그려 둔 자리 위에 맞춘다.
    /// 이름을 바꾸는 줄(파일·즐겨찾기)이 보이는 곳 밖으로 밀려났으면(휠·스크롤 막대·창 크기·칸 나누기 등) 입력을 확정한다:
    /// 입력 상자를 숨기기만 하면 키보드가 메인 창으로 가, 이어서 누른 Enter·Delete가 고른 파일에 먹는다
    pub(super) fn layout_edits(&mut self) {
        let lost = match self.edit_mode {
            EditMode::Rename(p) => self.rename_rect(p).is_none(),
            EditMode::FavRename(row) => self.fav_rename_rect(row).is_none(),
            EditMode::PinRename(i) => self.row_rename_rect(Side::Pin(i)).is_none(),
            EditMode::LinkRename(i) => self.row_rename_rect(Side::Link(i)).is_none(),
            EditMode::SpaceName(p, i) => self.space_name_rect(p, i).is_none(),
            EditMode::LinkName => self.link_name_rect().is_none(),
            _ => false,
        };
        if lost {
            self.commit_rename();
        }
        let s = self.scale();
        let place = |h: HWND, r: Option<R>| unsafe {
            match r {
                Some(r) => {
                    let _ = SetWindowPos(
                        h,
                        None,
                        (r.l * s).round() as i32,
                        (r.t * s).round() as i32,
                        (r.w() * s).round() as i32,
                        (r.h() * s).round() as i32,
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                None => {
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
        };
        let edit_h = 20.0;
        let center = |b: R, lp: f32, rp: f32| R::new(b.l + lp, b.t + (b.h() - edit_h) / 2.0, b.r - rp, b.t + (b.h() + edit_h) / 2.0);
        self.place_filter_edit(true);
        // 검색 상자는 도구 막대의 입력 칸 자리에 둔다. 명령 메뉴가 화면을 덮는 동안은 숨기지 않고 화면 밖에 둔다
        // (그 위로 비쳐 보이지 않게. 숨기면 키보드 포커스가 메인 창으로 가 버린다)
        let search_at = if self.pal_shown() && self.cmd.is_none() {
            Some(center(self.pal_input_rect(), 0.0, 0.0))
        } else if self.pal_shown() {
            Some(R::new(-4000.0, -4000.0, -3800.0, -3980.0))
        } else {
            None
        };
        place(self.search_edit, search_at);
        place(self.cmd_edit, self.cmd_input_rect().map(|r| center(r, 0.0, 0.0)));
        let addr = match self.edit_mode {
            EditMode::Address(p) => self.pane_rect(p).map(|r| center(addr_rect(&geom(r)), 8.0, 8.0)),
            _ => None,
        };
        place(self.addr_edit, addr);
        let ren = match self.edit_mode {
            EditMode::Rename(p) => self.rename_box(p).map(|r| center(r, 4.0, 4.0)),
            EditMode::FavRename(row) => self.fav_rename_rect(row).map(|r| center(r, 4.0, 4.0)),
            EditMode::PinRename(i) => self.row_rename_rect(Side::Pin(i)).map(|r| center(r, 4.0, 4.0)),
            EditMode::LinkRename(i) => self.row_rename_rect(Side::Link(i)).map(|r| center(r, 4.0, 4.0)),
            EditMode::SpaceName(p, i) => self.space_name_rect(p, i).map(|r| center(r, 4.0, 4.0)),
            EditMode::LinkName => self.link_name_rect().map(|r| center(r, 10.0, 10.0)),
            EditMode::WorkspaceRename => Some(center(self.workspace_rename_rect(), 4.0, 4.0)),
            _ => None,
        };
        place(self.rename_edit, ren);
    }

    /// 필터 상자 자리 (DIP). 활성 칸의 필터 칩 안에 둔다. 필터가 비어 있거나 팝업이 열려 있으면 화면 밖에 두되
    /// 포커스는 그대로 둬, 목록에서 바로 글자를 치면 걸러진다 (첫 글자가 들어오면 칩이 생겨 그 안으로 옮긴다)
    pub(super) fn filter_edit_rect(&self) -> R {
        let popup = self.view_menu.is_some() || self.settings.is_some();
        match self.pane_rect(self.active) {
            Some(r) if !popup && self.filter_shown(self.active) => {
                let b = self.filter_parts(self.active, filter_chip(&geom(r))).0;
                // 떠 있는 패널이 그 자리를 덮으면 입력 상자(자식 창은 늘 그림 위에 보인다)도 숨긴다
                if self.side_floating() && self.side_panel_rect().is_some_and(|p| p.l < b.r && p.r > b.l && p.t < b.b && p.b > b.t) {
                    return R::new(-4000.0, -4000.0, -3800.0, -3980.0);
                }
                // 입력 상자 글자는 위쪽에 붙어 그려지므로 칩 안 다른 글자(개수)와 줄이 맞게 2px 내린다
                let t = b.t + (b.h() - 20.0) / 2.0 + 2.0;
                R::new(b.l, t, b.r, t + 20.0)
            }
            _ => R::new(-4000.0, -4000.0, -3800.0, -3980.0),
        }
    }

    /// 필터 상자를 제자리로. force가 아니면 자리가 바뀌었을 때만 옮긴다.
    /// 칩 안 개수 글자(고른 개수 포함)는 고르거나 목록이 바뀔 때마다 폭이 달라지므로 그릴 때마다 맞춘다
    pub(super) fn place_filter_edit(&self, force: bool) {
        let s = self.scale();
        let r = self.filter_edit_rect();
        let px = ((r.l * s).round() as i32, (r.t * s).round() as i32, (r.w() * s).round() as i32, (r.h() * s).round() as i32);
        if !force && self.filter_placed.get() == px {
            return;
        }
        self.filter_placed.set(px);
        unsafe {
            let _ = SetWindowPos(self.filter_edit, None, px.0, px.1, px.2, px.3, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    pub(super) fn set_filter_edit_text(&self, s: &str) {
        if edit_text(self.filter_edit) != s {
            let n = s.encode_utf16().count();
            set_edit_text(self.filter_edit, s);
            // 캐럿은 친 직후처럼 끝에 둔다 (칸·탭을 오간 뒤에도 Delete가 같은 뜻이 되게)
            set_edit_sel(self.filter_edit, n, n as isize);
        }
    }

    pub(super) fn sync_filter_from_edit(&mut self) {
        let text = edit_text(self.filter_edit);
        let p = self.active;
        let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
        let tab = self.panes[p].tab_mut();
        if tab.filter == text {
            // 목록 쪽에서 필터를 이미 비웠어도(다른 위치로 이동 등) 입력 상자 자리는 맞춘다
            self.layout_edits();
            return;
        }
        tab.filter = text;
        tab.rebuild_view(sort, hidden);
        // 입력하는 동안 첫 일치 항목을 선택해 Enter로 바로 열 수 있게 한다
        if !tab.filter.is_empty() && !tab.view.is_empty() {
            tab.select_only(0);
        }
        tab.scroll = 0.0;
        // 시작 화면도 글자를 치면 첫 일치 항목에 초점을 두어 Enter로 바로 연다
        if tab.loc == Location::Start {
            tab.cursor = 0;
            self.start_keys = !tab.filter.is_empty();
        }
        self.ensure_visible(p);
        // 필터 칩이 생기거나 없어지고, 개수 글자 폭이 바뀌니 입력 상자 자리를 다시 잡는다
        self.layout_edits();
        self.invalidate();
    }

    pub(super) fn clear_filter(&mut self) {
        // 돋보기로 연 빈 칩도 함께 닫는다 (× 단추, 글자가 있을 때의 Esc)
        self.find_open = None;
        self.set_filter_edit_text("");
        self.sync_filter_from_edit();
    }

    /// 칩 줄의 돋보기: 지금 칸에 빈 필터 칩을 열고 키보드를 그 입력 상자로 보낸다. 치는 대로 지금 폴더가 걸러진다
    pub(super) fn open_find(&mut self, p: usize) {
        self.activate_pane(p);
        let tab = self.panes[p].tab();
        let cue = if tab.loc.dir().is_some() { "이 폴더에서 찾기" } else { "여기서 찾기" };
        self.find_open = Some((p, tab.id, tab.loc.clone()));
        set_cue(self.filter_edit, cue);
        self.layout_edits();
        self.focus();
        self.invalidate();
    }

    /// 돋보기로 연 빈 칩을 닫는다 (빈 칩에서 Esc)
    pub(super) fn close_find(&mut self) {
        self.find_open = None;
        self.layout_edits();
        self.invalidate();
    }

    /// 작업 공간·고정·즐겨찾기 이름 상자는 패널이 고정돼 있어야 자리가 있다. 움직임 없이 곧바로 연다
    pub(super) fn show_rename_panel(&mut self) {
        if self.side_panel() != Some(Panel::Main) || self.side_floating() {
            self.show_side(Panel::Main, true);
            self.side_anim = None;
        }
    }

    /// 줄의 표시 이름을 통째로 고른다. 파일 이름은 확장자 앞까지만 고르므로 begin_rename에서 따로 다룬다
    pub(super) fn edit_label(&mut self, mode: EditMode, name: &str) {
        self.edit_mode = mode;
        // 자리부터 잡는다: 폭이 없는 상자에 글을 넣고 고르면 글이 왼쪽으로 밀려 끝 글자만 보인다
        self.layout_edits();
        set_edit_text(self.rename_edit, name);
        set_edit_sel(self.rename_edit, 0, -1);
        self.focus();
        self.invalidate();
    }

    pub fn begin_rename(&mut self, p: usize) {
        // 열려 있는 다른 입력을 먼저 끝낸다 (이름은 확정, 경로는 취소). 칸을 바꾸기 전에 해야 앞 이름이 새 항목에 붙지 않는다
        self.end_edits_for_click();
        self.activate_pane(p);
        // 이 칸에서 기다리던 경로 확인은 버린다 (도착해서 이름 상자를 닫지 않게)
        self.bump_probe_seq(p);
        if self.offline_blocked(p) {
            return;
        }
        let tab = self.panes[p].tab();
        if tab.loc == Location::Computer {
            return;
        }
        let Some(e) = tab.cursor_entry() else { return };
        // 고른 것 없이 커서만 남아 있으면 탐색기처럼 아무것도 하지 않는다
        if !e.selected || self.archive_read_only(p) {
            return;
        }
        let tab = self.panes[p].tab();
        let Some(e) = tab.cursor_entry() else { return };
        let Some(path) = tab.path_of(e) else { return };
        let name = e.name_string();
        let dir = e.is_dir();
        // 파일은 확장자를 뺀 부분만 선택 (탐색기와 같음)
        let stem = match name.rfind('.') {
            Some(i) if i > 0 && e.kind == Kind::File => name[..i].encode_utf16().count(),
            _ => name.encode_utf16().count(),
        };
        self.rename = Some(RenameCtx { pane: p, tab: tab.id, path, old: name.clone(), dir });
        // 옆으로 밀려 있으면 이름 상자가 칸 밖에 놓이니 맨 왼쪽으로 되돌린다
        self.panes[p].tab_mut().hscroll = 0.0;
        self.edit_mode = EditMode::Rename(p);
        self.ensure_visible(p);
        set_edit_text(self.rename_edit, &name);
        // 상자를 이름에 맞게 넓힌 뒤에 고른다 (좁은 상자에서 고르면 글자가 밀려 앞부분이 가린 채로 남는다).
        // 마우스가 이름 상자 위에 있으면 가리킨 자리에 캐럿을 둔다. 아니면 탐색기처럼 확장자 앞까지 고른다
        self.layout_edits();
        let (from, to) = self.rename_char_at_cursor(p).map_or((0, stem), |i| (i, i));
        set_edit_sel(self.rename_edit, from, to as isize);
        self.focus();
        self.invalidate();
    }

    pub(super) fn commit_rename(&mut self) {
        self.commit_rename_with(false);
    }

    /// 이름 바꾸기 확정. enter: Enter로 확정했으면 쓸 수 없는 이름일 때 상자를 친 그대로 열어 둔 채 알린다
    pub(super) fn commit_rename_with(&mut self, enter: bool) -> RenameEnd {
        if let EditMode::FavRename(row) = self.edit_mode {
            self.commit_fav_rename(row);
            return RenameEnd::Other;
        }
        if let EditMode::PinRename(i) = self.edit_mode {
            self.commit_pin_rename(i);
            return RenameEnd::Other;
        }
        if let EditMode::SpaceName(p, i) = self.edit_mode {
            self.commit_space_name(p, i);
            return RenameEnd::Other;
        }
        if let EditMode::LinkRename(i) = self.edit_mode {
            self.commit_space_name(self.active, i);
            return RenameEnd::Other;
        }
        if self.edit_mode == EditMode::LinkName {
            self.commit_link_name();
            return RenameEnd::Other;
        }
        if self.edit_mode == EditMode::WorkspaceRename {
            self.commit_workspace_rename();
            return RenameEnd::Other;
        }
        let Some(ctx) = self.rename.take() else { return RenameEnd::Other };
        // 끝의 공백·점은 Windows가 떼어 내므로 미리 뗀다 (탐색기와 같음)
        let new_name = edit_text(self.rename_edit).trim().trim_end_matches(['.', ' ']).to_string();
        if new_name.is_empty() || new_name == ctx.old {
            self.close_edit();
            return RenameEnd::Closed;
        }
        if let Some(msg) = util::name_problem(&new_name) {
            self.flash(ctx.pane, msg);
            if enter {
                self.rename = Some(ctx);
                return RenameEnd::Stayed;
            }
            self.close_edit();
            return RenameEnd::Closed;
        }
        self.close_edit();
        // 확장자를 바꾸거나 지우면 탐색기처럼 한 번 묻는다 (아니요면 친 이름 그대로 상자를 다시 연다)
        if !ctx.dir && util::ext_lower(&ctx.old) != util::ext_lower(&new_name) {
            self.pending.push(Deferred::ConfirmRename { tab: ctx.tab, path: ctx.path, old: ctx.old, new: new_name });
            return RenameEnd::Asked;
        }
        self.start_rename(ctx.tab, ctx.path, new_name);
        RenameEnd::Started
    }

    /// 이름 상자에서 ↑·↓ (#144): 지금 이름을 Enter처럼 확정하고, 목록 순서에서 바로 위·아래 항목의 이름 상자를 연다.
    /// 쓸 수 없는 이름이거나 확장자 확인을 물으면 넘어가지 않는다. 끝 항목이면 확정만 한다.
    /// "바로 아래"는 이름을 바꾸기 전의 순서다 (이름순이면 바꾼 이름은 목록을 다시 읽을 때 자리를 옮긴다)
    pub(super) fn rename_step(&mut self, down: bool) {
        let EditMode::Rename(p) = self.edit_mode else { return };
        let tab = self.panes[p].tab();
        // 바꾸는 항목의 자리: 목록이 다시 와도 상자는 그 항목을 따라가므로 이름으로 찾는다
        // 경로로 찾는다: 공유 구역(#145)에 같은 이름이 있을 수 있다
        let at = self.rename.as_ref().filter(|c| c.tab == tab.id).and_then(|c| tab.view_index_of(&c.path)).unwrap_or(tab.cursor);
        let next = if down { at.checked_add(1) } else { at.checked_sub(1) }.filter(|&vi| vi < tab.view.len());
        // 고를 이름: 공유 구역의 항목은 전체 경로 (Restore가 그렇게 찾는다)
        let target = next.and_then(|vi| tab.entry_at(vi).and_then(|e| tab.path_of(e)).map(|path| (vi, tab.restore_key(&path, util::file_name(&path)))));
        let tab_id = tab.id;
        let end = self.commit_rename_with(true);
        if !matches!(end, RenameEnd::Closed | RenameEnd::Started) {
            return;
        }
        let Some((vi, name)) = target else { return };
        // 확정하는 동안 다른 탭으로 바뀌었으면 넘어가지 않는다
        if self.panes[p].tab().id != tab_id || self.panes[p].tab().view.len() <= vi {
            return;
        }
        self.panes[p].tab_mut().select_only(vi);
        self.begin_rename(p);
        // 앞 항목의 이름 바꾸기가 끝나 목록을 다시 읽으면 바꾼 항목이 아니라 지금 이름을 고치는 항목을 고른다
        // (start_rename은 바꾼 이름을 고르게 해 둔다: 그대로 두면 고른 표시가 앞 항목으로 돌아간다).
        // 이름을 그대로 두고 넘어갈 때도 앞에서 걸어 둔 고르기가 아직 기다리고 있으면 지금 항목으로 바꾼다
        // (A를 바꾸고 B를 건너뛰어 C로 오면 B를 고르게 남아 B·C가 함께 골라졌다)
        if self.edit_mode == EditMode::Rename(p) {
            let tab = self.panes[p].tab_mut();
            if end == RenameEnd::Started || tab.restore.is_some() {
                tab.restore = Some(Restore { scroll: tab.scroll, cursor_index: vi, ..Restore::select(&name) });
            }
        }
    }

    /// 이름 바꾸기 작업을 시작한다. 바뀐 이름을 고르고(스크롤은 그대로), 필터에 걸려 사라질 이름이면 필터를 푼다
    pub(super) fn start_rename(&mut self, tab_id: u64, path: String, new_name: String) {
        // 확인 창을 기다리는 동안 다른 폴더로 옮긴 탭이면 고를 것도 알릴 것도 없다
        if let Some((p, t)) = self.tab_showing(tab_id, &path) {
            let tab = &mut self.panes[p].tabs[t];
            let here = tab.loc.dir().zip(util::parent(&path)).is_some_and(|(d, parent)| util::eq_path(d, &parent));
            if here || util::parent(&path).is_some_and(|parent| tab.shows_dir(&parent)) {
                // 이 폴더의 항목은 새 이름, 공유 구역(#145)의 항목은 전체 경로로 고른다 (restore_key)
                let key = tab.restore_key(&path, &new_name);
                tab.restore = Some(Restore { scroll: tab.scroll, cursor_index: tab.cursor, ..Restore::select(&key) });
            } else if let Some(parent) = util::parent(&path) {
                // 트리 보기에서 펼친 폴더 안의 항목: 그 폴더를 다시 읽을 때 바뀐 이름을 고른다
                tab.select_later = Some(util::join(&parent, &new_name));
            }
            // 필터에 걸리지 않는 이름이면 목록에서 숨는다. 필터는 그대로 두고(클릭 도중에 목록을 바꾸지 않게) 알린다
            let filter = tab.filter.clone();
            if !filter.is_empty() && !new_name.to_lowercase().contains(&filter.to_lowercase()) {
                self.flash(p, format!("‘{new_name}’ · 필터 ‘{filter}’에 맞지 않아 목록에서 숨겨져요"));
            }
        }
        shell::spawn_file_op(self.hwnd, FileOp::Rename { path, name: new_name });
    }

    /// 탭 tab_id가 아직 path가 있는 폴더를 보고 있으면 (칸, 탭). 공유 구역(#145)의 공유 폴더와, 트리 보기에서 펼쳐 둔 폴더도 친다
    pub(super) fn tab_showing(&self, tab_id: u64, path: &str) -> Option<(usize, usize)> {
        let parent = util::parent(path)?;
        self.find_tab(tab_id).filter(|&(p, t)| {
            let tab = &self.panes[p].tabs[t];
            tab.shows_dir(&parent) || (tab.tree_on() && tab.is_expanded(&parent))
        })
    }

    /// 확장자 경고에서 '아니요': 친 이름을 그대로 둔 채 그 항목의 이름 상자를 다시 연다
    pub(super) fn reopen_rename(&mut self, tab_id: u64, path: &str, typed: &str) {
        let Some((p, t)) = self.tab_showing(tab_id, path) else { return };
        if self.panes[p].active != t {
            return;
        }
        // 이름이 아니라 경로로 찾는다: 트리 보기의 펼친 폴더나 공유 구역(#145)에 같은 이름이 있을 수 있다
        let tab = self.panes[p].tab_mut();
        let Some(vi) = tab.view_index_of(path) else { return };
        tab.select_only(vi);
        self.begin_rename(p);
        if self.edit_mode == EditMode::Rename(p) {
            let stem = match typed.rfind('.') {
                Some(i) if i > 0 => typed[..i].encode_utf16().count(),
                _ => typed.encode_utf16().count(),
            };
            set_edit_text(self.rename_edit, &typed);
            self.layout_edits();
            set_edit_sel(self.rename_edit, 0, stem as isize);
        }
    }

    /// 이름 상자에 쓸 수 없는 글자를 치면: 넣지 않고 알린다. 파일·폴더 이름 바꾸기일 때만 (즐겨찾기·작업 공간 이름은 표시용)
    pub fn rename_char_blocked(&mut self) -> bool {
        let EditMode::Rename(p) = self.edit_mode else { return false };
        self.flash(p, "이름에는 \\ / : * ? \" < > | 를 쓸 수 없어요");
        true
    }

    pub(super) fn begin_address(&mut self, p: usize) {
        // 이름 상자가 열려 있으면 친 이름을 확정한 뒤 경로 입력으로 넘어간다
        self.end_edits_for_click();
        self.bump_probe_seq(p);
        self.activate_pane(p);
        let text = self.panes[p].tab().loc.dir().unwrap_or("").to_string();
        self.edit_mode = EditMode::Address(p);
        set_edit_text(self.addr_edit, &text);
        set_edit_sel(self.addr_edit, 0, -1);
        self.layout_edits();
        self.focus();
        self.invalidate();
    }

    pub(super) fn commit_address(&mut self) {
        let EditMode::Address(p) = self.edit_mode else { return };
        let text = edit_text(self.addr_edit);
        self.close_edit();
        let tab = self.panes[p].tab();
        let then = ProbeThen::Address { tab: tab.id, from: tab.loc.clone() };
        self.probe(p, text, then);
    }

    /// 경로를 뒤 스레드에서 확인하고 나서 연다 (on_probed). 꺼진 NAS를 확인하는 동안에도 창은 그대로 쓸 수 있다
    pub(super) fn probe(&mut self, p: usize, text: String, then: ProbeThen) {
        let seq = self.bump_probe_seq(p);
        self.probe_next += 1;
        let id = self.probe_next;
        self.probes.push((id, p, text.trim().to_string()));
        spawn_probe(self.hwnd, id, seq, p, text, then);
        set_timer(self.hwnd, TIMER_PROBE, 400);
    }

    /// 칸 p의 요청 번호를 올린다: 그 칸에서 아직 기다리는 경로 확인의 결과는 버려진다
    pub(super) fn bump_probe_seq(&mut self, p: usize) -> u64 {
        let p = p.min(3);
        self.probe_seq[p] += 1;
        self.probe_seq[p]
    }

    /// 경로 확인이 오래 걸리면 기다리는 중임을 알린다. 기다리는 동안 몇 초마다 다시 띄워 알림이 사라지지 않게 한다
    pub(super) fn on_probe_timer(&mut self) {
        let Some((_, p, text)) = self.probes.first().cloned() else {
            kill_timer(self.hwnd, TIMER_PROBE);
            return;
        };
        let p = p.min(self.layout.count().saturating_sub(1));
        let msg = format!("여는 중… {text}");
        self.flash(p, msg.clone());
        self.probe_shown = Some((self.panes[p].tab().id, msg));
        set_timer(self.hwnd, TIMER_PROBE, 2500);
    }

    /// 경로 확인 중이라고 띄운 알림만 지운다 (다른 알림은 그대로)
    pub(super) fn clear_probe_note(&mut self) {
        let Some((tab, msg)) = self.probe_shown.take() else { return };
        if let Some((p, t)) = self.find_tab(tab) {
            let tab = &mut self.panes[p].tabs[t];
            if tab.message.as_deref() == Some(msg.as_str()) {
                tab.message = None;
                self.invalidate();
            }
        }
    }

    pub(super) fn on_probed(&mut self, pr: Probed) {
        self.probes.retain(|(id, _, _)| *id != pr.id);
        self.clear_probe_note();
        if self.probes.is_empty() {
            kill_timer(self.hwnd, TIMER_PROBE);
        }
        self.refresh_cursor();
        let p = pr.pane.min(self.layout.count().saturating_sub(1));
        // 기다리는 동안 그 칸에서 다른 일을 시작했거나(경로 입력·이름 바꾸기·다른 확인), 탭을 닫거나 옮겼으면 버린다
        let newer = pr.seq != self.probe_seq[pr.pane.min(3)];
        let moved = |a: &App, tab: u64, from: &Location| a.panes[p].tab().id != tab || &a.panes[p].tab().loc != from;
        match pr.then {
            ProbeThen::Address { tab, from } => {
                if newer || moved(self, tab, &from) {
                    return;
                }
                match pr.result {
                    Ok((loc, select)) => self.navigate(p, loc, select),
                    Err(_) if net_text(&pr.shown) => self.navigate(p, Location::Dir(pr.shown.trim().to_string()), None),
                    Err(msg) => self.flash(p, msg),
                }
            }
            ProbeThen::External => match pr.result {
                Ok((loc, select)) => {
                    // 지금 탭이 이미 그 폴더면 그대로 (대소문자는 가리지 않는다)
                    let same = match (&self.panes[p].tab().loc, &loc) {
                        (Location::Dir(a), Location::Dir(b)) => util::eq_path(a, b),
                        (a, b) => a == b,
                    };
                    if select.is_none() && same {
                        return;
                    }
                    self.new_tab(p, Some(loc), true);
                    if let Some(name) = select {
                        self.panes[p].tab_mut().restore = Some(Restore::select(&name));
                    }
                }
                Err(_) => self.flash(p, format!("경로를 찾을 수 없어요: {}", pr.shown)),
            },
            ProbeThen::Favorite { tab, from, new_tab, is_dir } => {
                if !new_tab && (newer || moved(self, tab, &from)) {
                    return;
                }
                match pr.result {
                    Ok((loc, None)) => {
                        self.open_loc(p, loc, new_tab, true);
                    }
                    Ok((Location::Dir(dir), Some(name))) => {
                        if new_tab {
                            self.new_tab(p, Some(Location::Dir(dir)), true);
                            self.panes[p].tab_mut().restore = Some(Restore::select(&name));
                        } else {
                            let path = util::join(&dir, &name);
                            self.pending.push(Deferred::Open { pane: p, paths: vec![path], dir: Some(dir) });
                        }
                    }
                    Ok(_) => {}
                    // 꺼졌거나 로그인이 필요한 공유의 즐겨찾기: 그 폴더(파일이면 담은 폴더)를 열어 단추·기억한 목록을 보인다
                    Err(_) if net_text(&pr.shown) => {
                        let path = pr.shown.trim().to_string();
                        let dir = if is_dir == Some(false) { util::parent(&path).unwrap_or(path.clone()) } else { path.clone() };
                        self.open_loc(p, Location::Dir(dir), new_tab, true);
                    }
                    Err(_) => self.flash(p, format!("즐겨찾기 항목을 찾을 수 없어요: {}", pr.shown)),
                }
            }
        }
    }

    pub(super) fn close_edit(&mut self) {
        self.edit_mode = EditMode::None;
        unsafe {
            let _ = ShowWindow(self.rename_edit, SW_HIDE);
            let _ = ShowWindow(self.addr_edit, SW_HIDE);
        }
        self.focus();
        self.invalidate();
    }

    pub(super) fn cancel_edit(&mut self) {
        self.rename = None;
        self.close_edit();
    }

    /// 목록을 클릭하면 이름 바꾸기는 확정, 주소 입력은 취소 (탐색기와 같음)
    pub(super) fn end_edits_for_click(&mut self) {
        match self.edit_mode {
            EditMode::Rename(_) | EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::LinkRename(_) | EditMode::SpaceName(..) | EditMode::LinkName | EditMode::WorkspaceRename => self.commit_rename(),
            EditMode::Address(_) => self.cancel_edit(),
            EditMode::None => {}
        }
    }

    /// 칸 아래쪽에 잠깐 알림을 띄운다 (몇 초 뒤 사라진다)
    pub(super) fn flash(&mut self, p: usize, msg: impl Into<String>) {
        self.toast_undo = None;
        self.panes[p].tab_mut().message = Some(msg.into());
        self.start_anim(|a| &mut a.toast_at);
        set_timer(self.hwnd, TIMER_FLASH, FLASH_MS);
        self.invalidate();
    }

    /// 페이드를 시작한다 (Windows에서 애니메이션을 끄면 하지 않는다)
    pub(super) fn start_anim(&mut self, at: fn(&mut App) -> &mut Option<std::time::Instant>) {
        *at(self) = sidebar::motion_on().then(std::time::Instant::now);
        if at(self).is_some() {
            set_timer(self.hwnd, TIMER_ANIM, 15);
        }
    }

    pub(super) fn anims_running(&self) -> bool {
        anim_progress(self.tip_at, TIP_FADE_MS).is_some()
            || anim_progress(self.toast_at, TOAST_FADE_MS).is_some()
            || anim_progress(self.view_menu_at, MENU_FADE_MS).is_some()
            || anim_progress(self.cmd_at, commands::CMD_FADE_MS).is_some()
            // 회전판은 작업 공간 패널이 보일 때만 미끄러진다 (패널이 닫히면 carousel_switched가 걸지 않는다)
            || self.carousel_moving()
            // 사이드바 줄 움직임은 사이드바를 그릴 때만 한 걸음씩 간다. 사이드바가 닫혔거나 검색이 덮고 있으면 멈춘 채로
            // 남으므로, 그때 타이머를 계속 돌리면 아무것도 안 바뀌는 창을 15ms마다 다시 그린다
            || (self.side_flow.moving && self.settings.is_none() && self.side_panel().is_some_and(|p| p != Panel::Search))
            // 탭 칩·레일 아이콘은 늘 그려지므로 움직이는 동안 그대로 돈다
            || (self.strip_flows_moving() && self.settings.is_none())
    }

    /// 휠 한 걸음: 목표 자리 쪽으로 남은 거리의 35%씩 (0.2초쯤에 닿는다)
    pub(super) fn on_wheel_timer(&mut self) {
        let Some(w) = self.wheel else {
            kill_timer(self.hwnd, TIMER_WHEEL);
            return;
        };
        let alive = w.pane < self.layout.count() && self.panes[w.pane].tab().id == w.tab && (self.panes[w.pane].tab().scroll - w.last).abs() < 0.5;
        let mut done = !alive;
        if alive {
            let cur = self.panes[w.pane].tab().scroll;
            let next = if (w.target - cur).abs() < 1.0 { w.target } else { cur + (w.target - cur) * 0.35 };
            self.panes[w.pane].tab_mut().scroll = next;
            self.clamp_scroll(w.pane);
            let now = self.panes[w.pane].tab().scroll;
            done = (now - w.target).abs() < 0.5 || (now - cur).abs() < 0.01;
            self.wheel = Some(Wheel { last: now, ..w });
            self.invalidate();
        }
        if done {
            self.wheel = None;
            kill_timer(self.hwnd, TIMER_WHEEL);
        }
    }

    pub(super) fn clear_flash(&mut self) {
        self.toast_undo = None;
        for pane in &mut self.panes {
            for tab in &mut pane.tabs {
                tab.message = None;
            }
        }
        self.invalidate();
    }

    /// 보이는 칸들의 지금 폴더 (활성 칸부터, 같은 폴더는 한 번)
    pub(super) fn visible_dirs(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in std::iter::once(self.active).chain(0..self.layout.count()) {
            if let Some(d) = self.panes[p].tab().loc.dir() {
                if !out.iter().any(|x| util::eq_path(x, d)) {
                    out.push(d.to_string());
                }
            }
        }
        out
    }
}
