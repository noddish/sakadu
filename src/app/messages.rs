//! 창 메시지 처리: handle, 마우스, 키

use super::*;
use sakadu::ui::ws_carousel::CarouselHit;

impl App {
    // ---------- 메시지 처리 ----------

    pub fn handle(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let hwnd = self.hwnd;
        unsafe {
            match msg {
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    BeginPaint(hwnd, &mut ps);
                    self.paint();
                    let _ = EndPaint(hwnd, &ps);
                }
                WM_ERASEBKGND => return Some(LRESULT(1)),
                WM_SIZE => self.on_size(loword(lp.0 as usize) as u32, hiword(lp.0 as usize) as u32),
                WM_MOUSEMOVE => {
                    let (x, y) = self.dip(lp);
                    self.on_mouse_move(x, y);
                }
                WM_MOUSELEAVE => {
                    self.tracking = false;
                    self.side_mouse_left();
                    if self.hover != Hit::None {
                        self.hover = Hit::None;
                        self.update_tip();
                        self.invalidate();
                    }
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    let (x, y) = self.dip(lp);
                    // 수식키(MK_CONTROL, MK_SHIFT)는 메시지에 실려 온 것을 함께 넘긴다: 누른 그때의 상태다
                    self.on_lbutton_down(x, y, msg == WM_LBUTTONDBLCLK, loword(wp.0) as u32);
                }
                WM_LBUTTONUP => self.on_lbutton_up(),
                WM_RBUTTONDOWN => {
                    let (x, y) = self.dip(lp);
                    self.on_rbutton_down(x, y);
                }
                WM_RBUTTONUP => {
                    let (x, y) = self.dip(lp);
                    // Shift는 메시지에 실려 온 것을 읽는다 (MK_SHIFT): 단추를 뗀 그때의 상태다
                    if !self.on_rbutton_up(x, y, loword(wp.0) & 0x0004 != 0) {
                        return None;
                    }
                }
                WM_MBUTTONUP => {
                    let (x, y) = self.dip(lp);
                    self.on_mbutton_up(x, y);
                }
                WM_XBUTTONUP => {
                    // 설정·명령 메뉴가 덮고 있으면 뒤의 칸을 몰래 옮기지 않는다
                    if self.settings.is_some() || self.cmd.is_some() {
                        return Some(LRESULT(1));
                    }
                    // 경로 줄의 뒤로 단추처럼, 고치던 이름은 먼저 끝낸다 (안 그러면 상자가 다른 폴더에 남아 있다가 반쯤 친 이름으로 바뀐다)
                    self.end_edits_for_click();
                    let (x, y) = self.dip(lp);
                    let p = self.hit(x, y).pane().unwrap_or(self.active);
                    match hiword(wp.0) {
                        XBUTTON1 => self.go_back(p),
                        XBUTTON2 => self.go_forward(p),
                        _ => {}
                    }
                    return Some(LRESULT(1));
                }
                WM_MOUSEWHEEL => self.on_wheel(wp, lp),
                WM_MOUSEHWHEEL => self.on_hwheel(wp, lp),
                WM_CAPTURECHANGED => {
                    if !matches!(self.drag, Drag::None) {
                        self.drag = Drag::None;
                        self.invalidate();
                    }
                }
                WM_SETCURSOR => {
                    // 입력 상자 같은 자식 창 위에서는 그 창이 제 커서(글자 커서)를 정하게 둔다
                    if HWND(wp.0 as *mut c_void) != hwnd {
                        return Some(LRESULT(0));
                    }
                    if loword(lp.0 as usize) as u32 == HTCLIENT && self.on_set_cursor() {
                        return Some(LRESULT(1));
                    }
                    return None;
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    self.key_repeat = lp.0 & (1 << 30) != 0;
                    if !self.on_key(VIRTUAL_KEY(wp.0 as u16)) {
                        return None;
                    }
                }
                WM_SETFOCUS => self.focus(),
                WM_ACTIVATE => {
                    // 다른 창으로 전환하면 보기 메뉴를 닫는다 (WA_INACTIVE).
                    // 검색 패널은 다른 앱에서 무언가 복사해 오는 동안에도 적어 둔 검색어가 그대로 있도록 열어 둔다
                    self.window_active = loword(wp.0) != 0;
                    self.invalidate();
                    if loword(wp.0) == 0 {
                        self.close_view_menu();
                        self.close_peek();
                    } else {
                        // 관리자 승인(검색 서비스 설치) 등을 마치고 돌아오면 설정 창의 상태를 다시 읽는다.
                        // 다른 곳에서 파일을 옮겼을 수 있으니 드라이브 남은 용량도 다시 읽는다
                        self.refresh_settings();
                        self.refresh_places();
                        // 다른 앱에서 고정한 파일의 이름을 바꾸거나 옮겼을 수 있다
                        self.preview_pin_check();
                        self.update_back();
                        // 비활성인 동안 남겨 둔 알림은 이제부터 잠시 뒤 지운다
                        if self.panes.iter().any(|pn| pn.tabs.iter().any(|t| t.message.is_some())) {
                            set_timer(hwnd, TIMER_FLASH, FLASH_MS);
                        }
                    }
                    return None;
                }
                WM_COMMAND => {
                    if hiword(wp.0) as u32 == EN_CHANGE {
                        match loword(wp.0) as i32 {
                            ID_FILTER => self.sync_filter_from_edit(),
                            ID_RENAME => self.rename_changed(),
                            ID_SEARCH => self.pal_query_changed(),
                            ID_CMD => self.cmd_rebuild(),
                            _ => {}
                        }
                    }
                }
                WM_TIMER => {
                    let id = wp.0;
                    if id == TIMER_SEARCH_READY {
                        self.pal_ready_timer();
                    } else if id == TIMER_SEARCH || id == palette::TIMER_SEARCH_AGAIN {
                        kill_timer(hwnd, id);
                        // 패널을 닫은 뒤에 남은 타이머로 찾으면 결과는 버려지면서, 추가 폴더를 읽는 동안 0.3초마다 다시 찾는다
                        if self.pal_shown() {
                            self.pal_run_query();
                        }
                    } else if id == TIMER_PREVIEW {
                        self.start_preview();
                    } else if id == quick_look::TIMER_QUICK {
                        self.start_preview_at(preview::Spot::Quick);
                    } else if id == preview_card::TIMER_CARD {
                        self.start_card();
                    } else if id == gif::TIMER_GIF {
                        self.on_gif_timer();
                    } else if id == update_ui::TIMER_UPDATE {
                        self.on_update_timer();
                    } else if id == TIMER_PROBE {
                        self.on_probe_timer();
                    } else if id == TIMER_REDRAW {
                        kill_timer(hwnd, id);
                        self.invalidate();
                    } else if id == TIMER_LOADING {
                        // 읽는 중인 탭이 남아 있는 동안만 다시 그려 "불러오는 중…"을 띄운다
                        // 끊긴 네트워크 탭은 로딩 막대를 그리지 않는다: 10초마다 다시 읽는 동안 아무것도 안 바뀌는 화면을 초당 31번 그리지 않게 뺀다
                        let busy = (0..self.layout.count()).any(|p| self.panes[p].tab().loading_since.is_some() && !self.panes[p].tab().offline);
                        if !busy {
                            kill_timer(hwnd, id);
                        } else if sidebar::motion_on() {
                            // 로딩 막대가 움직이도록 자주 다시 그린다
                            set_timer(hwnd, id, 32);
                        }
                        self.refresh_cursor();
                        self.invalidate();
                    } else if id == TIMER_FAV_FLASH {
                        kill_timer(hwnd, id);
                        if self.fav_flash.take().is_some() {
                            self.invalidate();
                        }
                    } else if id == TIMER_FLASH {
                        kill_timer(hwnd, id);
                        // 다른 앱을 쓰거나 트레이에 숨어 있는 동안 끝난 작업의 알림은 돌아왔을 때 보이게 남겨 둔다
                        if self.window_active && IsWindowVisible(hwnd).as_bool() {
                            self.clear_flash();
                        }
                    } else if id == TIMER_TIP {
                        kill_timer(hwnd, id);
                        self.start_anim(|a| &mut a.tip_at);
                        self.tip_shown = true;
                        self.invalidate();
                    } else if id == TIMER_CLOSE_WAIT {
                        // 다시 띄웠으면 끝내지 않는다. 작업이 끝났으면 미뤄 둔 끝내기를 한다
                        if IsWindowVisible(hwnd).as_bool() {
                            kill_timer(hwnd, id);
                        } else if !crate::quit_would_lose_work(hwnd) {
                            kill_timer(hwnd, id);
                            self.pending.push(Deferred::Close);
                        }
                    } else if id == TIMER_OFFLINE {
                        let mut any = false;
                        for p in 0..self.layout.count() {
                            let tab = self.panes[p].tab();
                            if tab.offline {
                                any = true;
                                if tab.loading_since.is_none() {
                                    self.load(p, true);
                                }
                            }
                        }
                        if !any {
                            kill_timer(hwnd, id);
                        }
                    } else if id == TIMER_WHEEL {
                        self.on_wheel_timer();
                    } else if id == TIMER_ANIM {
                        if !self.anims_running() {
                            kill_timer(hwnd, id);
                        }
                        self.invalidate();
                    } else if id == TIMER_BAR_HOVER {
                        self.on_bar_hover_timer();
                    } else if id == TIMER_SIDE_CLOSE {
                        self.on_side_close_timer();
                    } else if id == TIMER_SIDE_ANIM {
                        self.on_side_anim_timer();
                    } else if id == TIMER_DATES {
                        if self.look.dates != "full" && IsWindowVisible(hwnd).as_bool() {
                            self.invalidate();
                        }
                    } else if (TIMER_REFRESH..TIMER_REFRESH + 4).contains(&id) {
                        kill_timer(hwnd, id);
                        let p = id - TIMER_REFRESH;
                        self.notify_pending[p] = false;
                        self.notify_read[p] = Some(std::time::Instant::now());
                        if p < self.layout.count() {
                            // 트레이에 숨어 있는 동안에는 읽지 않고, 다시 보일 때 읽는다
                            if IsWindowVisible(hwnd).as_bool() {
                                self.load(p, true);
                                // 파일 작업·이름 바꾸기로 바뀐 것을 검색 결과와 고정한 미리 보기에도 반영한다
                                self.pal_requery();
                                self.preview_pin_check();
                            } else {
                                self.stale[p] = true;
                            }
                        }
                    }
                }
                // 고대비 모드를 켜고 끄면 시스템 색이 바뀐다
                WM_SYSCOLORCHANGE => {
                    self.theme = self.resolve_theme();
                    self.apply_window_theme();
                    return None;
                }
                WM_SETTINGCHANGE => {
                    if wp.0 == SPI_SETWHEELSCROLLLINES.0 as usize {
                        self.wheel_lines = wheel_lines();
                    }
                    let colors = wp.0 == SPI_SETHIGHCONTRAST.0 as usize;
                    if colors || lp.0 != 0 && PCWSTR(lp.0 as *const u16).to_string().is_ok_and(|s| s == "ImmersiveColorSet") {
                        self.theme = self.resolve_theme();
                        self.apply_window_theme();
                        let tip = self.tray_tip();
                        if let Some(t) = &mut self.tray {
                            t.update(false, &tip);
                        }
                    }
                    return None;
                }
                // 시계를 바꾸면 짧은 날짜(오늘·어제)를 다시 그린다
                WM_TIMECHANGE => self.invalidate(),
                // Windows를 끄거나 로그아웃할 때: 트레이에 숨어 있어도 지금 화면을 저장한다
                WM_QUERYENDSESSION => {
                    self.save_session();
                    return Some(LRESULT(1));
                }
                WM_CLOSE => {
                    self.close_quick();
                    self.save_session();
                    let to_tray = self.tray.is_some();
                    crate::diag::log(|| format!("close: {}", if to_tray { "hide to tray" } else { "destroy window" }));
                    self.pending.push(if to_tray { Deferred::HideToTray } else { Deferred::Close });
                }
                // 즐겨찾기에 키보드가 있을 때의 글자: 그 글자로 시작하는 줄로
                WM_CHAR if self.fav_focus => {
                    self.fav_type_char(wp.0 as u16);
                }
                // USB·네트워크 드라이브를 꽂거나 빼면 사이드바 드라이브 목록을 다시 읽는다
                // (DBT_DEVICEARRIVAL 0x8000, DBT_DEVICEREMOVECOMPLETE 0x8004)
                WM_DEVICECHANGE => {
                    if matches!(wp.0, 0x8000 | 0x8004) {
                        self.refresh_places();
                    }
                    return None;
                }
                crate::WM_APP_PLACES => self.on_places(*Box::from_raw(lp.0 as *mut sidebar::Places)),
                WM_APP_LISTED => self.on_listed(*Box::from_raw(lp.0 as *mut Listed)),
                crate::WM_APP_CHILDREN => self.on_child_listed(*Box::from_raw(lp.0 as *mut ChildListed)),
                crate::WM_APP_PROBED => self.on_probed(*Box::from_raw(lp.0 as *mut Probed)),
                crate::WM_APP_PALMETA => self.on_pal_meta(*Box::from_raw(lp.0 as *mut palette::PalMeta)),
                WM_APP_ICONS => self.on_icons(*Box::from_raw(lp.0 as *mut IconsReady)),
                WM_APP_SEARCH => self.on_search_done(*Box::from_raw(lp.0 as *mut SearchDone)),
                crate::WM_APP_FILEOP => self.on_file_op(*Box::from_raw(lp.0 as *mut shell::OpReport)),
                crate::WM_APP_OPSTEP => self.on_op_step(*Box::from_raw(lp.0 as *mut shell::OpStep)),
                crate::WM_APP_THUMB => self.on_thumb(*Box::from_raw(lp.0 as *mut crate::thumbs::Image)),
                crate::WM_APP_PREVIEW => self.on_preview_msg(*Box::from_raw(lp.0 as *mut PreviewMsg)),
                // lparam 1: 훑어보기 창이 숨었다
                crate::WM_APP_MEDIA if lp.0 == 1 => self.quick_hidden(),
                crate::WM_APP_MEDIA => self.on_media(wp.0 as u64),
                crate::WM_APP_REFOCUS => self.focus(),
                crate::WM_APP_TREE => self.on_tree_read(*Box::from_raw(lp.0 as *mut side_tree::TreeRead)),
                crate::WM_APP_ZONE => self.on_zone(*Box::from_raw(lp.0 as *mut zones::ZoneRead)),
                crate::WM_APP_FOLDER_MADE => self.on_folder_made(*Box::from_raw(lp.0 as *mut file_ops::FolderMade)),
                crate::WM_APP_OPENED => self.on_opened(*Box::from_raw(lp.0 as *mut modal::Opened)),
                crate::WM_APP_SCOPE => self.on_scope_ready(*Box::from_raw(lp.0 as *mut scopes::ScopeReady)),
                crate::WM_APP_TIP => self.on_tip_found(*Box::from_raw(lp.0 as *mut tips::Found)),
                crate::WM_APP_LINK_DROP => self.on_link_drop(*Box::from_raw(lp.0 as *mut link_side::LinkDrop)),
                crate::WM_APP_UPDATE => self.on_update(*Box::from_raw(lp.0 as *mut update_ui::UpdateMsg)),
                crate::WM_APP_CLIPPED => self.on_clipped(*Box::from_raw(lp.0 as *mut modal::Clipped)),
                m if (WM_APP_NOTIFY..WM_APP_NOTIFY + shell::WATCH_SLOTS as u32).contains(&m) => {
                    shell::ack_notify(wp, lp);
                    // 공유 폴더(#145)의 변경도 그 칸을 다시 읽는다: 칸의 목록을 읽으면 구역도 다시 읽는다
                    let p = (m - WM_APP_NOTIFY) as usize % 4;
                    // 숨기기가 도는 동안 그 폴더를 보이는 칸은 다시 읽지 않는다: 끝나면 한 번 읽는다 (#191, on_file_op)
                    if self.reload_held(p) {
                        return Some(LRESULT(0));
                    }
                    // 이미 걸어 둔 다시 읽기가 있으면 그것이 이 변경까지 읽는다 (타이머를 늦추지 않아 긴 복사 중에도 목록이 따라온다)
                    if !self.notify_pending[p] {
                        self.notify_pending[p] = true;
                        set_timer(hwnd, TIMER_REFRESH + p, notify_delay(self.notify_read[p].map(|t| t.elapsed())));
                    }
                }
                _ => return None,
            }
        }
        Some(LRESULT(0))
    }

    pub(super) fn on_mouse_move(&mut self, x: f32, y: f32) {
        match self.drag {
            Drag::SplitX | Drag::SplitY | Drag::SplitXY => {
                let a = self.area();
                if matches!(self.drag, Drag::SplitX | Drag::SplitXY) {
                    self.split.0 = ((x - a.l) / (a.w() - GAP)).clamp(0.15, 0.85);
                }
                if matches!(self.drag, Drag::SplitY | Drag::SplitXY) {
                    self.split.1 = ((y - a.t) / (a.h() - GAP)).clamp(0.15, 0.85);
                }
                self.after_resize_drag();
            }
            Drag::Col { pane, col, prev, start_x, start } => {
                self.panes[pane].cols = drag_column(start, col, prev, start_x - x);
                self.invalidate();
            }
            Drag::Thumb { pane, grab } => {
                let Some((list, grid)) = self.grid(pane) else { return };
                let tab = self.panes[pane].tab();
                let content = grid.content(tab.view.len());
                if let Some((track, thumb)) = grid.bar(list, tab.view.len(), tab.scroll) {
                    let max = content - grid.page(list);
                    let (_, thumb_len, track_start, track_len) = grid.bar_span(track, thumb);
                    let ratio = (grid.along(x, y) - grab - track_start) / (track_len - thumb_len).max(1.0);
                    self.panes[pane].tab_mut().scroll = ratio * max;
                    self.scroll_by(pane, 0.0);
                }
            }
            Drag::HThumb { pane, grab } => {
                if let (Some((track, thumb)), Some(list)) = (self.hbar(pane), self.list_rect(pane)) {
                    let max = max_hscroll(list, self.cols(pane), self.look.wide_cols);
                    let ratio = (x - grab - track.l) / (track.w() - thumb.w()).max(1.0);
                    let dx = ratio.clamp(0.0, 1.0) * max - self.panes[pane].tab().hscroll;
                    self.scroll_x_by(pane, dx);
                }
            }
            Drag::Press { pane, x: x0, y: y0, .. } => {
                if (x - x0).abs() > 4.0 || (y - y0).abs() > 4.0 {
                    let paths = sakadu::pane::outermost(self.panes[pane].tab().selected_paths());
                    self.drag = Drag::None;
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    crate::diag::log(|| format!("drag: start with {} item(s)", paths.len()));
                    if !paths.is_empty() && !self.offline_blocked(pane) {
                        let shared = paths.iter().any(|p| self.in_shared_folder(p));
                        self.pending.push(Deferred::DragOut(paths, shared));
                    }
                }
            }
            Drag::FavPress { .. } | Drag::FavMove { .. } | Drag::PinPress { .. } | Drag::PinMove { .. } => self.fav_drag_move(y),
            Drag::SideW { start_x, start_w } => {
                let lo = session::SIDE_W_RANGE.0;
                // 오른쪽에 열린 패널은 왼쪽 가장자리를 끈다
                let dx = if self.side_on_right() { start_x - x } else { x - start_x };
                self.side_w = (start_w + dx).clamp(lo, self.side_w_max());
                self.side_clamp_scroll();
                self.after_resize_drag();
            }
            Drag::TabPress { pane, tab, x: x0, y: y0 } => {
                if (x - x0).abs() > strip_drag::DRAG_START || (y - y0).abs() > strip_drag::DRAG_START {
                    // 칩에서 잡은 자리: 떠오른 칩이 그 자리를 마우스 밑에 두고 따라온다
                    let tr = self.pane_rects().into_iter().find(|(q, _)| *q == pane).and_then(|(_, r)| self.chips(pane, &geom(r)).0.get(tab).copied());
                    let (gx, gy) = tr.map_or((0.0, 0.0), |tr| (x0 - tr.l, y0 - tr.t));
                    self.drag = Drag::TabMove { pane, tab, x, y, gx, gy };
                    self.invalidate();
                }
            }
            Drag::TabMove { pane, tab, gx, gy, .. } => {
                self.drag = Drag::TabMove { pane, tab, x, y, gx, gy };
                self.invalidate();
            }
            Drag::RailPress { index, x: x0, y: y0 } => {
                if (x - x0).abs() > strip_drag::DRAG_START || (y - y0).abs() > strip_drag::DRAG_START {
                    let grab = self.rail_grab(index, x0, y0);
                    self.drag = Drag::RailMove { from: index, x, y, grab };
                    self.invalidate();
                }
            }
            Drag::RailMove { from, grab, .. } => {
                self.drag = Drag::RailMove { from, x, y, grab };
                self.invalidate();
            }
            Drag::BoardPress { .. } | Drag::BoardMove { .. } => self.board_drag(x, y),
            Drag::MarqueeArm { pane, x: x0, y: y0, additive } => {
                if (x - x0).abs() > 4.0 || (y - y0).abs() > 4.0 {
                    self.marquee_area = self.marquee_area_at(pane, x0, y0);
                    let (grid, stuck) = (self.grid(pane), self.stuck(pane));
                    let tab = self.panes[pane].tab_mut();
                    if !additive {
                        tab.clear_selection();
                    }
                    self.marquee_base = tab.selection_mask();
                    // 시작점은 스크롤 0 기준으로 둔다 (목록 보기는 가로 스크롤). 따라오는 고정 묶음 위에서 시작했으면 그 자리 그대로
                    let scroll = tab.scroll;
                    let (x0, y0) = match &grid {
                        Some((_, g)) if g.horiz => (x0 + scroll, y0),
                        Some((list, g)) => (x0, g.unscrolled_y(g.marquee_y(&stuck, *list, y0), scroll)),
                        None => (x0, y0 + scroll),
                    };
                    self.update_marquee(pane, x0, y0, x, y);
                }
            }
            Drag::Marquee { pane, x0, y0, .. } => self.update_marquee(pane, x0, y0, x, y),
            Drag::None => {
                let h = self.hit(x, y);
                if h != self.hover {
                    let on_toast = |h: Hit| matches!(h, Hit::Toast(_) | Hit::ToastUndo(_) | Hit::ToastScope(_));
                    match (on_toast(self.hover), on_toast(h)) {
                        (false, true) => kill_timer(self.hwnd, TIMER_FLASH),
                        (true, false) => set_timer(self.hwnd, TIMER_FLASH, 3000),
                        _ => {}
                    }
                    self.hover = h;
                    self.cmd_hover(h);
                    self.view_menu_hover(h);
                    self.update_tip();
                    self.invalidate();
                }
                self.side_track(x, y);
                if !self.tracking {
                    self.tracking = sakadu::win::track_leave(self.hwnd, TME_LEAVE);
                }
            }
        }
    }

    /// 네모 고르기를 시작한 자리가 어느 구역인지 (#145): 공유 구역의 줄·머리글, 마지막 공유 구역 아래 빈 곳이면 그 구역 번호, 아니면 0
    fn marquee_area_at(&self, p: usize, x: f32, y: f32) -> u8 {
        match self.hit(x, y) {
            Hit::Row(q, vi) if q == p => self.panes[p].tab().entry_at(vi).map_or(0, |e| e.zone),
            Hit::ZoneHead(q, z) | Hit::ZoneName(q, z) if q == p => z,
            Hit::ListEmpty(q) if q == p => self.zone_at(p, y).map_or(0, |(z, _)| z),
            _ => 0,
        }
    }

    /// 자세히 보기에서 이름 칸 밖(날짜·유형·크기)은 끌면 네모 상자로 고른다. 이름 칸은 파일 끌기
    pub(super) fn marquee_column(&self, p: usize, x: f32) -> bool {
        self.panes[p].view.has_columns() && self.list_rect(p).is_some_and(|l| x >= self.dcols(p, l).name.1)
    }

    pub(super) fn update_marquee(&mut self, p: usize, x0: f32, y0: f32, x: f32, y: f32) {
        let Some((list, grid)) = self.grid(p) else { return };
        // 목록 밖으로 벗어나면 그쪽으로 스크롤 (목록 보기는 왼쪽·오른쪽, 나머지는 위·아래)
        let (pos, lo, hi) = if grid.horiz { (x, list.l, list.r) } else { (y, list.t, list.b) };
        if pos < lo {
            self.scroll_by(p, -(lo - pos).min(40.0));
        } else if pos > hi {
            self.scroll_by(p, (pos - hi).min(40.0));
        }
        let y = if grid.horiz { y } else { grid.marquee_y(&self.stuck(p), list, y) };
        self.drag = Drag::Marquee { pane: p, x0, y0, x, y };
        let tab = self.panes[p].tab_mut();
        // 끝점도 스크롤 0 기준으로 (따라오는 고정 묶음 위면 그 자리 그대로: 묶음까지 끌면 그 사이가 모두 들어간다)
        let (cx, cy) = if grid.horiz { (x + tab.scroll, y) } else { (x, grid.unscrolled_y(y, tab.scroll)) };
        let (t, b) = (y0.min(cy), y0.max(cy));
        let (l, r) = (x0.min(cx), x0.max(cx));
        tab.select_marquee(&self.marquee_base, self.marquee_area, |vi| {
            let it = grid.item(vi, 0.0);
            it.l < r && it.r > l && it.t < b && it.b > t
        });
        self.invalidate();
    }

    pub(super) fn after_resize_drag(&mut self) {
        self.clamp_all();
        self.pal_clamp_scroll();
        self.layout_edits();
        self.invalidate();
    }

    /// keys: 메시지에 실려 온 수식키 (MK_CONTROL 0x8, MK_SHIFT 0x4)
    pub(super) fn on_lbutton_down(&mut self, x: f32, y: f32, dbl: bool, keys: u32) {
        // 앞 누름이 검색 패널·보기 메뉴·설정을 열거나 닫았으면, 두 번 클릭의 두 번째 누름은 그 아래 다른 것을 누르지 않게 버린다
        if dbl && std::mem::take(&mut self.swallow_dbl) {
            return;
        }
        let popups = |a: &App| (a.pal_shown(), a.view_menu.is_some(), a.settings.is_some());
        let before = popups(self);
        // 시작 화면 카드를 눌러 옮겨 갔으면 두 번째 누름이 새 목록의 항목을 열지 않게 버린다
        let hit = self.hit(x, y);
        let start = matches!(hit, Hit::Start(..));
        // 위에 붙은 폴더 줄(#225)의 ▾도 같다: 접으면 목록이 움직여 두 번째 누름이 다른 줄에 닿는다
        let fold = matches!(hit, Hit::TreeToggle(p, vi) if self.is_stuck(p, vi));
        self.press(x, y, dbl, keys);
        self.swallow_dbl = popups(self) != before || ((start || fold) && !dbl);
    }

    pub(super) fn press(&mut self, x: f32, y: f32, dbl: bool, keys: u32) {
        let mut hit = self.hit(x, y);
        // 두 번 클릭은 첫 누름이 닿은 쪽의 것이다 (미리 보기 카드는 누름 한 번에 뜨고, 작아지고, 닫혀서 둘째 누름 때는 그 자리에 다른 것이 있다).
        // - 첫 누름이 카드였으면 둘째 누름은 버린다: 카드가 작아지거나 닫혀 드러난 줄을 열지 않는다
        // - 첫 누름이 카드가 아니었으면 둘째 누름은 카드 아래 것이 받는다: 그 누름으로 뜬 카드가 가로채면 파일이 열리지 않는다
        let on_card = matches!(hit, Hit::Card | Hit::CardExpand | Hit::CardClose);
        if !dbl {
            self.press_on_card = on_card;
        } else if self.press_on_card {
            return;
        } else if on_card {
            hit = self.hit_with(x, y, false);
        }
        // 붙은 폴더 줄(#225)을 두 번 누름: 첫 누름에 목록이 그 폴더로 옮겨 갔어도 둘째 누름은 그 폴더를 연다
        if let Some(p) = self.jumped.take()
            && dbl
            && matches!(hit, Hit::Row(q, _) | Hit::TreeToggle(q, _) | Hit::ListEmpty(q) if q == p)
        {
            hit = Hit::Row(p, self.panes[p].tab().cursor);
        }
        if self.cmd.is_some() {
            return self.cmd_click(hit);
        }
        // 이름 상자 테두리 안을 누르면 이름 고치기를 끝내지 않고 누른 자리에 캐럿을 둔다
        if self.rename_box_click(x, y) {
            return;
        }
        // 검색 칸·검색 패널 밖을 누르면 X를 누른 것처럼 검색을 닫는다. 검색 패널은 칸을 밀어내므로, 누르는 순간 닫으면
        // 칸이 옮겨져 다른 것이 눌린다: 누른 일을 먼저 하고 버튼을 뗄 때 닫는다
        self.pal_close_on_up = self.pal_shown() && !self.in_search(hit, x, y);
        // 시작 화면 항목은 누른 순간의 위치를 연다 (아래의 이름 확정 등으로 목록이 바뀌어도)
        let start_target = match hit {
            Hit::Start(p, i) => self.start_target(p, i),
            _ => None,
        };
        let tip = match hit {
            Hit::Start(p, i) => self.start_tip_card(p, i),
            _ => None,
        };
        // 누르면 말풍선을 거두고 기다리던 것도 지운다 (누른 뒤에 말풍선·정보 카드가 뒤늦게 뜨지 않게)
        self.tip_shown = false;
        kill_timer(self.hwnd, TIMER_TIP);
        // 마우스를 쓰면 시작 화면의 키보드 초점 테두리는 감춘다
        self.start_keys = false;
        if let Hit::Set(h) = hit {
            self.settings_click(h, x, y);
            return;
        }
        // 앱 아이콘(설정 단추): 설정을 여닫는다. 두 번 누름의 둘째는 무시한다 (연 것을 바로 닫지 않게)
        if hit == Hit::SettingsButton {
            if !dbl {
                if self.settings.is_some() { self.close_settings() } else { self.open_settings(settings_ui::Page::General) }
            }
            return;
        }
        // 사이드바 단추·드라이브·폴더 줄의 두 번째 누름(두 번 클릭)은 아무것도 하지 않는다.
        // 첫 누름이 시작한 일(새 그룹·추가 뒤 이름 입력 등)을 끝내 버리지 않게
        if dbl && matches!(hit, Hit::Side(s) if !matches!(s, Side::Fav(_))) {
            return;
        }
        // 레일 아이콘·핀·검색 패널 단추도 두 번째 누름은 무시한다 (첫 누름이 연 것을 바로 닫지 않게)
        if dbl
            && matches!(
                hit,
                Hit::Rail(_) | Hit::RailAdd | Hit::WsSwitch | Hit::WsCompact | Hit::WsCarousel(CarouselHit::Tile(_) | CarouselHit::Name) | Hit::SidePin | Hit::SearchButton | Hit::PalClose | Hit::PalScope(_) | Hit::PalInstall | Hit::PalAddFolder
                    | Hit::PreviewPin | Hit::PreviewOpen | Hit::HiddenButton | Hit::NewFolderButton | Hit::Update | Hit::UpdateClose | Hit::FindButton(_) | Hit::CardExpand | Hit::CardClose | Hit::Card
            )
        {
            return;
        }
        // 떠 있는 패널 밖을 누르면 패널은 닫고, 누른 것은 그대로 처리한다
        if self.side_floating() && !matches!(hit, Hit::Side(_) | Hit::SidePin | Hit::SidePanel | Hit::Rail(_) | Hit::RailAdd | Hit::WsSwitch | Hit::WsCompact | Hit::WsCarousel(_) | Hit::SearchButton | Hit::SearchField | Hit::SettingsButton) {
            self.close_peek();
        }
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        // 검색 패널 밖을 누르면 키보드는 검색 상자에서 칸으로 (패널과 결과는 그대로)
        if self.pal_focus && !matches!(hit, Hit::PalRow(_) | Hit::PalScope(_) | Hit::PalInstall | Hit::PalAddFolder | Hit::PalClose | Hit::SidePanel | Hit::SearchButton | Hit::SearchField) {
            self.pal_blur();
        }
        // 메뉴가 열려 있으면 메뉴 밖 클릭은 메뉴를 닫기만 한다 (보기 방식·칸 나누기 단추는 아래에서 닫거나 다른 메뉴로 바꾼다)
        if self.view_menu.is_some() && !matches!(hit, Hit::View(_) | Hit::LayoutPick) {
            self.view_menu_mouse_down(hit);
            self.invalidate();
            return;
        }
        // 즐겨찾기 줄 밖을 누르면 키보드는 칸으로 돌아간다
        if self.fav_focus && !matches!(hit, Hit::Side(Side::Fav(_))) {
            self.fav_blur();
        }
        if let Some(p) = hit.pane() {
            self.activate_pane(p);
        }
        if !matches!(hit, Hit::CrumbEmpty(_)) {
            self.end_edits_for_click();
        }
        let capture = |app: &mut App, d: Drag| {
            app.drag = d;
            unsafe { SetCapture(app.hwnd) };
        };
        match hit {
            Hit::LayoutPick => self.toggle_layout_menu(),
            // 폴더 트리의 접기 표시는 펼치고 접기만 한다 (두 번째 누름은 무시: 펼쳤다 바로 접히지 않게)
            Hit::Side(s) if self.side_twisty_at(s, x, y) => {
                if !dbl {
                    self.side_toggle(s);
                }
            }
            Hit::Side(s) => self.side_mouse_down(s, y, dbl),
            // 도구 막대의 검색 단추: 패널이 보이면 닫고, 아니면 연다
            Hit::SearchButton => {
                if self.pal_shown() {
                    self.close_palette();
                } else {
                    self.open_palette();
                }
            }
            Hit::PalRow(_) | Hit::PalInstall | Hit::PalAddFolder | Hit::PalScope(_) => self.pal_mouse_down(hit, dbl),
            Hit::PalClose => self.close_palette(),
            Hit::SearchField => self.pal_focus_input(),
            Hit::HiddenButton => self.toggle_hidden(),
            // 지금 칸에 만들고 이름 상자를 연다 (Ctrl+Shift+N과 같다)
            Hit::NewFolderButton => self.new_folder(self.active),
            Hit::Update => self.update_press(),
            Hit::UpdateClose => self.update_later(),
            Hit::CardExpand | Hit::Card => self.toggle_card_large(),
            Hit::CardClose => self.close_card(),
            Hit::PreviewPin => self.toggle_preview_pin(),
            Hit::PreviewOpen => self.preview_open(),
            Hit::SettingsButton => {}
            // 떼면 누른 것, 끌면 순서 바꾸기 (release_press)
            Hit::Rail(i) => capture(self, Drag::RailPress { index: i, x, y }),
            Hit::RailAdd => self.new_workspace(),
            // 드롭박스형: 머리의 단추는 작업 공간 메뉴, 접힌 단추는 패널 여닫기 (레일의 지금 공간 아이콘과 같다)
            Hit::WsSwitch => self.drop_switch_click(),
            Hit::WsCompact => self.bar_click(Panel::Main),
            // 회전판형: 옆 타일·‹ ›는 그 공간으로, 가운데 타일·이름은 바꾸기 판
            Hit::WsCarousel(h) => self.carousel_click(h),
            Hit::SidePin => self.side_collapse(),
            Hit::SidePanel => {}
            Hit::SideResize => capture(self, Drag::SideW { start_x: x, start_w: self.side_w }),
            Hit::View(p) => self.toggle_view_menu(p),
            Hit::SplitX => capture(self, Drag::SplitX),
            Hit::SplitY => capture(self, Drag::SplitY),
            Hit::SplitXY => capture(self, Drag::SplitXY),
            // Ctrl·Shift+클릭은 여러 개 고르기 (#159, 지금 탭은 그대로). 그냥 누르면 그 탭으로 바꾸고 고른 것을 푸는데,
            // 고른 탭을 누르면 함께 끌 수 있게 고른 것을 두고 끌지 않고 뗄 때 푼다 (release_press)
            Hit::Tab(p, t) => {
                let (tab_ctrl, tab_shift) = (keys & 0x0008 != 0, keys & 0x0004 != 0);
                if tab_ctrl || tab_shift {
                    let picked = tabs::pick_click(self.panes[p].tabs.len(), self.panes[p].active, &self.picked_tabs(p), t, tab_ctrl, tab_shift);
                    self.set_tab_pick(p, &picked);
                    self.invalidate();
                } else {
                    let picked = self.picked_tabs(p);
                    if !(picked.len() > 1 && picked.contains(&t)) {
                        self.set_tab_pick(p, &[]);
                        self.activate_tab(p, t);
                        self.invalidate();
                    }
                    capture(self, Drag::TabPress { pane: p, tab: t, x, y });
                }
            }
            Hit::TabClose(p, t) => self.close_tab_or_picked(p, t),
            Hit::TabAdd(p) => self.new_tab(p, None, true),
            Hit::TabMore(p, back) => self.show_hidden_tab(p, back),
            Hit::TabStrip(p) if dbl => self.new_tab(p, None, true),
            Hit::Back(p) => self.go_back(p),
            Hit::Fwd(p) => self.go_forward(p),
            Hit::Up(p) => self.go_up(p),
            // F5와 같은 일
            Hit::Refresh(p) => self.refresh(p),
            Hit::Crumb(p, i) => {
                let Some(r) = self.pane_rect(p) else { return };
                let cur = self.panes[p].tab().loc.clone();
                if let Some(c) = crumbs(&self.gfx, geom(r).crumbs, &cur, Some("내 PC")).into_iter().nth(i) {
                    if c.target == cur {
                        self.refresh(p);
                    } else {
                        let select = child_toward(&c.target, &cur);
                        self.navigate(p, c.target, select);
                    }
                }
            }
            Hit::CrumbEmpty(p) => self.begin_address(p),
            Hit::CopyPath(p) => self.copy_folder_path(p),
            Hit::Header(p, key) => self.toggle_sort(p, key),
            Hit::ZoneHead(p, zone) => {
                self.activate_pane(p);
                self.zone_head_click(p, zone);
            }
            Hit::ZoneName(p, zone) => {
                if let Some(space) = self.panes[p].tab().zones.get((zone as usize).wrapping_sub(1)).and_then(|z| self.spaces.of_folder(&z.folder)) {
                    self.begin_space_name(p, space);
                }
            }
            Hit::HeaderResize(p, col) => {
                // 선 왼쪽에 보이는 열 (좁은 칸에서는 숨은 열이 있다). 없으면 이름 칸
                let Some(r) = self.pane_rect(p) else { return };
                let fitted = self.dcols(p, geom(r).list);
                let shown = fitted.resizable();
                let prev = (0..col).rev().find(|&i| shown[i].is_some());
                // 끌기 시작은 보이는 폭에서 ('자동' 날짜 열은 내용 폭, 칸에 맞춰 줄어든 열은 줄어든 폭). 끌고 나면 그 폭으로 정해진다
                capture(self, Drag::Col { pane: p, col, prev, start_x: x, start: fitted.widths(self.cols(p)) });
            }
            Hit::Thumb(p) => {
                let Some((list, grid)) = self.grid(p) else { return };
                let tab = self.panes[p].tab();
                if let Some((track, thumb)) = grid.bar(list, tab.view.len(), tab.scroll) {
                    let (start, ..) = grid.bar_span(track, thumb);
                    capture(self, Drag::Thumb { pane: p, grab: grid.along(x, y) - start });
                }
            }
            Hit::Track(p) => {
                let Some((list, grid)) = self.grid(p) else { return };
                let tab = self.panes[p].tab();
                if let Some((track, thumb)) = grid.bar(list, tab.view.len(), tab.scroll) {
                    let (start, ..) = grid.bar_span(track, thumb);
                    // 따라오는 고정 묶음과 붙은 폴더 줄이 가리는 높이만큼 덜 넘긴다 (넘긴 뒤 그 바로 아래에 앞 화면의 끝 줄이 보이게)
                    let page = grid.page(list) - grid.band_h(list) - grid.stuck_max(&tab.tree_rows, list);
                    self.scroll_by(p, if grid.along(x, y) < start { -page } else { page });
                }
            }
            Hit::HThumb(p) => {
                if let Some((_, thumb)) = self.hbar(p) {
                    capture(self, Drag::HThumb { pane: p, grab: x - thumb.l });
                }
            }
            Hit::HTrack(p) => {
                if let (Some((_, thumb)), Some(list)) = (self.hbar(p), self.list_rect(p)) {
                    self.scroll_x_by(p, if x < thumb.l { -list.w() } else { list.w() });
                }
            }
            // 트리 보기의 ▸: 고른 것은 그대로 두고 펴거나 접는다 (두 번 눌러도 폴더로 들어가지 않는다)
            Hit::TreeToggle(p, vi) => {
                self.drag = Drag::None;
                self.activate_pane(p);
                let open = self.panes[p].tab().tree_rows.get(vi).is_some_and(|tr| tr.open);
                self.toggle_tree(p, vi, !open);
            }
            // 위에 붙은 폴더 줄(#225)은 어느 열을 누르든 폴더 줄이다: 그 아래로 지나간 줄에서 네모를 시작하지 않는다
            Hit::Row(p, vi) if !dbl && self.marquee_column(p, x) && !self.is_stuck(p, vi) => {
                // 누르기만 하면 그 줄을 고르고, 끌면 네모 상자 고르기
                let tab = self.panes[p].tab_mut();
                if ctrl {
                    tab.toggle(vi);
                } else if shift {
                    tab.select_range(vi, false);
                } else {
                    tab.select_only(vi);
                }
                capture(self, Drag::MarqueeArm { pane: p, x, y, additive: ctrl });
            }
            Hit::Row(p, vi) => {
                if dbl {
                    self.drag = Drag::None;
                    self.open_items(p, false);
                    return;
                }
                let jump = !ctrl && !shift && self.is_stuck(p, vi);
                let tab = self.panes[p].tab_mut();
                let was_selected = tab.is_selected(vi);
                if ctrl && shift {
                    tab.select_range(vi, true);
                } else if ctrl {
                    tab.toggle(vi);
                } else if shift {
                    tab.select_range(vi, false);
                } else if !was_selected {
                    tab.select_only(vi);
                } else {
                    tab.cursor = vi;
                }
                // 이미 선택된 여러 항목을 끌 수 있도록, 단일 선택 전환은 버튼을 뗄 때 한다
                capture(self, Drag::Press { pane: p, vi, x, y, select_on_up: !ctrl && !shift && was_selected, jump });
            }
            Hit::ListEmpty(p) => {
                if !ctrl {
                    self.panes[p].tab_mut().clear_selection();
                }
                capture(self, Drag::MarqueeArm { pane: p, x, y, additive: ctrl });
            }
            Hit::FilterClear(_) => self.clear_filter(),
            Hit::FindButton(p) => self.open_find(p),
            Hit::ToastUndo(p) => self.toast_undo_click(p),
            Hit::ToastScope(p) => self.toast_scope_click(p),
            Hit::NetFix(p) => self.net_fix_click(p),
            Hit::Toast(_) => {}
            // 한 번 누르면 연다 (Ctrl이면 새 탭에서)
            Hit::Start(p, _) if !dbl => {
                if let Some(loc) = start_target {
                    self.start_go(p, loc, ctrl, true);
                } else if let Some(tip) = tip {
                    self.run_tip(p, tip);
                }
            }
            _ => {}
        }
        self.invalidate();
    }

    pub(super) fn on_lbutton_up(&mut self) {
        self.release_press();
        if std::mem::take(&mut self.pal_close_on_up) && self.pal_shown() {
            self.close_palette();
            // 칸이 옮겨졌으니 두 번 클릭의 둘째 누름이 그 자리의 다른 것을 누르지 않게 버린다
            self.swallow_dbl = true;
        }
    }

    /// 누른 곳이 검색에 속하는지: 검색 칸·닫기·돋보기, 검색 패널(결과·범위·고정·너비), 설정 창, 작업 공간 바꾸기(화면을 통째로 바꾼다)
    fn in_search(&self, hit: Hit, x: f32, y: f32) -> bool {
        self.pal_rect().contains(x, y)
            || self.toolbar().search.contains(x, y)
            || matches!(
                hit,
                Hit::SearchField
                    | Hit::PalClose
                    | Hit::SearchButton
                    | Hit::PalRow(_)
                    | Hit::PalScope(_)
                    | Hit::PalInstall
                    | Hit::PalAddFolder
                    | Hit::SidePin
                    | Hit::SideResize
                    | Hit::SidePanel
                    | Hit::Set(_)
                    | Hit::Rail(_)
                    | Hit::RailAdd
                    | Hit::WsSwitch
                    | Hit::WsCompact
                    | Hit::WsCarousel(_)
            )
    }

    fn release_press(&mut self) {
        if self.fav_mouse_up(key_down(VK_CONTROL)) {
            return;
        }
        if let Drag::Press { pane, vi, select_on_up, jump, .. } = self.drag {
            if select_on_up {
                self.panes[pane].tab_mut().select_only(vi);
            }
            if jump {
                self.show_row(pane, vi);
                self.jumped = Some(pane);
            }
        }
        match self.drag {
            Drag::TabMove { .. } => self.drop_tab(),
            Drag::RailMove { .. } => self.drop_rail(),
            Drag::BoardMove { .. } => self.board_drop(),
            Drag::BoardPress { ctl, x, y } => self.board_click(ctl, x, y),
            Drag::RailPress { index, .. } => self.rail_click(index),
            // 함께 고른 탭을 끌지 않고 뗐다: 그 탭 하나로 (#159)
            Drag::TabPress { pane, tab, .. } if self.picked_tabs(pane).len() > 1 => {
                self.set_tab_pick(pane, &[]);
                self.activate_tab(pane, tab);
                self.invalidate();
            }
            _ => {}
        }
        if !matches!(self.drag, Drag::None) {
            self.drag = Drag::None;
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        self.invalidate();
    }

    pub(super) fn on_rbutton_down(&mut self, x: f32, y: f32) {
        let hit = self.hit(x, y);
        if self.settings.is_some() || self.cmd.is_some() {
            return;
        }
        // 즐겨찾기 줄 밖을 누르면 키보드는 칸으로 (그 뒤 Delete가 즐겨찾기를 지우지 않게). 검색 상자도 마찬가지
        if self.fav_focus && !matches!(hit, Hit::Side(Side::Fav(_))) {
            self.fav_blur();
        }
        if self.pal_focus && !matches!(hit, Hit::PalRow(_) | Hit::PalScope(_) | Hit::PalInstall | Hit::PalAddFolder | Hit::PalClose | Hit::SidePanel) {
            self.pal_blur();
        }
        if let Hit::PalRow(i) = hit {
            self.pal_right_press(i);
            return;
        }
        if matches!(hit, Hit::PalInstall | Hit::PalAddFolder | Hit::PalScope(_) | Hit::PalClose) {
            return;
        }
        if let Some(p) = hit.pane() {
            self.activate_pane(p);
        }
        self.end_edits_for_click();
        if let Hit::Side(_) = hit {
            self.invalidate();
            return;
        }
        match hit {
            Hit::Row(p, vi) => {
                let tab = self.panes[p].tab_mut();
                if tab.is_selected(vi) {
                    tab.cursor = vi;
                } else {
                    tab.select_only(vi);
                }
            }
            Hit::ListEmpty(p) => self.panes[p].tab_mut().clear_selection(),
            _ => {}
        }
        // 메뉴는 단추를 뗄 때 띄운다 (on_rbutton_up). 누를 때 탐색기 메뉴를 미리 만들지 않는다 (#188): 셸 확장이 느리면
        // 그동안 창이 멈췄고, 사카두 메뉴는 탐색기 메뉴 없이 바로 뜬다
        self.invalidate();
    }

    /// 우클릭 위치의 메뉴 대상: (패널, 선택 항목 경로 — 빈 곳이면 비어 있음, 그 자리의 폴더).
    /// 빈 곳이 Link 구역(#145)이면 그 구역의 폴더다: 거기서 고른 새 폴더·붙여넣기는 그 폴더에 (끌어 놓기와 같은 자리)
    pub(super) fn menu_target(&self, x: f32, y: f32) -> Option<(usize, Vec<String>, Option<String>)> {
        let (p, items) = match self.hit(x, y) {
            Hit::Row(p, _) => (p, true),
            Hit::ListEmpty(p) | Hit::Pane(p) | Hit::Header(p, _) => (p, false),
            _ => return None,
        };
        let tab = self.panes[p].tab();
        // 시작 화면에는 셸 메뉴를 띄울 폴더가 없다 (항목 메뉴는 따로). 연결이 끊긴 목록에는 띄우지 않는다 (끊긴 서버를 기다린다)
        if tab.loc == Location::Start || tab.offline {
            return None;
        }
        if items {
            return Some((p, tab.selected_paths(), tab.loc.dir().map(String::from)));
        }
        let zone = if matches!(self.hit(x, y), Hit::ListEmpty(_)) { self.zone_at(p, y).and_then(|(_, folder)| folder) } else { None };
        Some((p, Vec::new(), zone.or_else(|| tab.loc.dir().map(String::from))))
    }

    /// shift: Shift를 누른 채 뗐다 (항목·빈 곳 메뉴는 탐색기 메뉴를 바로 띄운다)
    pub(super) fn on_rbutton_up(&mut self, x: f32, y: f32, shift: bool) -> bool {
        // 앱 아이콘을 오른쪽 단추로: 창 메뉴 (설정 창이 열려 있어도)
        if self.hit(x, y) == Hit::SettingsButton {
            self.open_window_menu();
            return true;
        }
        if self.settings.is_some() || self.cmd.is_some() {
            return true;
        }
        if let Hit::PalRow(_) = self.hit(x, y) {
            let pt = self.to_screen(x, y);
            self.pending.push(Deferred::PalMenu { pt });
            return true;
        }
        if self.view_menu.is_some() {
            self.close_view_menu();
            return true;
        }
        match self.hit(x, y) {
            Hit::Side(s) => {
                self.side_context_menu(s, x, y);
                return true;
            }
            // 레일: 공간 아이콘은 그 공간의 메뉴, + 는 모든 작업 공간 목록
            Hit::Rail(index) => {
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::RailMenu { index, pt });
                return true;
            }
            Hit::Tab(pane, tab) => {
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::TabMenu { pane, tab, pt });
                return true;
            }
            Hit::RailAdd => {
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::WorkspaceMenu { pt });
                return true;
            }
            // 드롭박스형: 머리의 단추와 접힌 단추 모두 작업 공간 메뉴
            Hit::WsSwitch | Hit::WsCompact => {
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::WsDropMenu { pt });
                return true;
            }
            // 회전판형: 타일은 그 공간의 메뉴(레일 아이콘과 같다), 이름은 지금 공간의 메뉴
            Hit::WsCarousel(h @ (CarouselHit::Tile(_) | CarouselHit::Name)) => {
                let index = match h {
                    CarouselHit::Tile(i) => i,
                    _ => self.workspaces.current.unwrap_or(0),
                };
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::RailMenu { index, pt });
                return true;
            }
            _ => {}
        }
        if let Hit::Start(p, i) = self.hit(x, y) {
            self.start_context_menu(p, i, x, y);
            return true;
        }
        // Link 구역 머리글: Link 폴더를 여는 메뉴 (#168). 찾지 못했거나 그 자리에 다른 것이 있는 구역은 메뉴가 없다
        if let Hit::ZoneHead(p, zone) | Hit::ZoneName(p, zone) = self.hit(x, y) {
            // 왼쪽 클릭과 같이 그 칸을 지금 칸으로 (연 뒤의 키가 다른 칸으로 가지 않게)
            self.activate_pane(p);
            let folder = self.panes[p].tab().zones.get((zone as usize).wrapping_sub(1)).filter(|z| z.openable()).map(|z| z.folder.clone());
            if let Some(folder) = folder {
                let pt = self.to_screen(x, y);
                self.pending.push(Deferred::ZoneMenu { pane: p, folder, pt });
            }
            return true;
        }
        let Some((pane, paths, dir)) = self.menu_target(x, y) else {
            // 연결이 끊긴 목록 위의 우클릭은 왜 메뉴가 없는지 알린다
            if let Hit::Row(p, _) | Hit::ListEmpty(p) | Hit::Pane(p) | Hit::Header(p, _) = self.hit(x, y)
                && self.offline_blocked(p)
            {
                return true;
            }
            return false;
        };
        let pt = self.to_screen(x, y);
        self.pending.push(Deferred::Menu { pane, paths, dir, pt, shift });
        true
    }

    pub(super) fn on_mbutton_up(&mut self, x: f32, y: f32) {
        if self.settings.is_some() || self.cmd.is_some() {
            return;
        }
        let start_target = match self.hit(x, y) {
            Hit::Start(p, i) => self.start_target(p, i).map(|loc| (p, loc)),
            _ => None,
        };
        if self.fav_focus && !matches!(self.hit(x, y), Hit::Side(Side::Fav(_))) {
            self.fav_blur();
        }
        if let Hit::PalRow(i) = self.hit(x, y) {
            self.pal_activate(i, palette::OpenMode::NewTab);
            return;
        }
        if self.view_menu.is_some() {
            self.close_view_menu();
            return;
        }
        match self.hit(x, y) {
            Hit::Side(s @ (Side::Fav(crate::favorites::Row::Item { .. }) | Side::Computer | Side::Place(_) | Side::Tree(_) | Side::Pin(_) | Side::Link(_))) => self.side_open(s, true),
            Hit::Tab(p, t) | Hit::TabClose(p, t) => self.close_tab_or_picked(p, t),
            Hit::Start(..) => {
                if let Some((p, loc)) = start_target {
                    self.start_go(p, loc, true, false);
                }
            }
            Hit::Row(p, vi) => {
                let tab = self.panes[p].tab();
                if let Some(path) = tab.entry_at(vi).filter(|e| e.is_dir()).and_then(|e| tab.path_of(e)) {
                    self.new_tab(p, Some(Location::Dir(path)), false);
                }
            }
            _ => {}
        }
    }

    pub(super) fn on_wheel(&mut self, wp: WPARAM, lp: LPARAM) {
        let delta = hiword(wp.0) as i16 as f32;
        let (x, y) = self.screen_dip_lp(lp);
        if self.settings.is_some() {
            self.settings_wheel(-delta / 120.0 * self.wheel_lines * ROW_H);
            return;
        }
        // 명령 메뉴가 열려 있으면 그 목록만 움직인다
        if self.cmd.is_some() {
            if self.cmd_rect().is_some_and(|r| r.contains(x, y)) {
                self.cmd_wheel(-delta / 120.0 * self.wheel_lines * ROW_H);
            }
            return;
        }
        if self.pal_visible() && self.pal_list().contains(x, y) {
            self.pal_wheel(-delta / 120.0 * self.wheel_lines * ROW_H);
            return;
        }
        // 보기 메뉴가 열려 있으면 휠로 뒤쪽 목록이 움직이지 않게
        if self.view_menu.is_some() {
            return;
        }
        // 회전판 위에서 휠: 옆 공간으로 (목록은 그 아래에서 굴린다)
        if self.carousel_area().is_some_and(|r| r.contains(x, y)) {
            self.carousel_wheel(delta);
            return;
        }
        if self.side_panel_rect().is_some_and(|r| r.contains(x, y)) {
            self.side_wheel(-delta / 120.0 * self.wheel_lines * ROW_H);
            return;
        }
        if self.preview_rect().is_some_and(|r| r.contains(x, y)) {
            self.preview_wheel(-delta / 120.0 * self.wheel_lines * ROW_H);
            return;
        }
        let hit = self.hit(x, y);
        // 탭 줄에서 휠: 옆 탭으로 (탭이 많아 가려진 탭도 닿게)
        if let Hit::Tab(p, _) | Hit::TabClose(p, _) | Hit::TabStrip(p) | Hit::TabAdd(p) | Hit::TabMore(p, _) = hit {
            self.cycle_tab(p, delta > 0.0);
            self.invalidate();
            return;
        }
        let p = hit.pane().unwrap_or(self.active);
        // Shift+휠: 옆으로 넘치는 자세히 보기는 옆으로 (위로 굴리면 왼쪽). 수식키는 메시지에 실려 온다 (MK_SHIFT)
        if loword(wp.0) & 0x0004 != 0 && self.can_scroll_x(p) {
            self.scroll_x_by(p, -delta / 120.0 * H_WHEEL_STEP);
            return;
        }
        // 아이콘 보기는 한 번에 한 줄, 목록 보기는 한 열(가로), 나머지는 세 줄
        let step = match self.grid(p) {
            _ if self.panes[p].tab().loc == Location::Start => self.wheel_lines * ROW_H,
            Some((_, g)) if g.horiz => g.cell_w,
            Some((_, g)) if matches!(g.cell, CellKind::Tile(_)) => g.cell_h,
            _ => self.wheel_lines * ROW_H,
        };
        let dy = -delta / 120.0 * step;
        if !sidebar::motion_on() || self.edit_mode == EditMode::Rename(p) {
            self.wheel = None;
            return self.scroll_by(p, dy);
        }
        let (id, cur) = (self.panes[p].tab().id, self.panes[p].tab().scroll);
        let base = match self.wheel {
            Some(w) if w.pane == p && w.tab == id && (w.last - cur).abs() < 0.5 => w.target,
            _ => cur,
        };
        // 목표도 목록 끝을 넘지 않게 (clamp_scroll로 잰다)
        self.panes[p].tab_mut().scroll = base + dy;
        self.clamp_scroll(p);
        let target = self.panes[p].tab().scroll;
        self.panes[p].tab_mut().scroll = cur;
        self.wheel = Some(Wheel { pane: p, tab: id, target, last: cur });
        set_timer(self.hwnd, TIMER_WHEEL, 15);
        self.on_wheel_timer();
    }

    /// 가로 휠(터치패드 좌우, 기울이는 휠): 넘치는 자세히 보기와 목록 보기를 옆으로. 오른쪽으로 밀면 delta가 양수
    pub(super) fn on_hwheel(&mut self, wp: WPARAM, lp: LPARAM) {
        let delta = hiword(wp.0) as i16 as f32;
        let (x, y) = self.screen_dip_lp(lp);
        if self.settings.is_some() || self.cmd.is_some() || self.view_menu.is_some() {
            return;
        }
        let Some(p) = self.pane_rects().into_iter().find(|(_, r)| r.contains(x, y)).map(|(p, _)| p) else { return };
        if self.can_scroll_x(p) {
            self.scroll_x_by(p, delta / 120.0 * H_WHEEL_STEP);
        } else if self.panes[p].tab().loc != Location::Start
            && let Some((_, g)) = self.grid(p)
            && g.horiz
        {
            self.wheel = None;
            self.scroll_by(p, delta / 120.0 * g.cell_w);
        }
    }

    /// 마우스가 칸 위에 그대로 있을 때도 커서 모양(기다림 표시)을 지금 상태로 맞춘다
    pub(super) fn refresh_cursor(&self) {
        if !matches!(self.drag, Drag::None) || !unsafe { GetCapture() }.is_invalid() {
            return;
        }
        let Some((x, y)) = self.cursor_dip_over_me() else { return };
        if self.pane_rects().iter().any(|(_, r)| r.contains(x, y)) {
            self.on_set_cursor();
        }
    }

    pub(super) fn on_set_cursor(&self) -> bool {
        let id = match self.drag {
            Drag::SplitX | Drag::Col { .. } | Drag::SideW { .. } => IDC_SIZEWE,
            Drag::SplitY => IDC_SIZENS,
            Drag::SplitXY => IDC_SIZEALL,
            _ => {
                // 커서 위치를 읽지 못하면 (0, 0) 자리로 본다
                let (x, y) = self.cursor_dip().unwrap_or_else(|| self.screen_dip(POINT::default()));
                let hit = self.hit(x, y);
                let under = self.pane_rects().into_iter().find(|(_, r)| r.contains(x, y)).map(|(q, _)| q);
                let waiting = !self.probes.is_empty()
                    || under.is_some_and(|q| !self.panes[q].tab().offline && self.panes[q].tab().loading_since.is_some_and(|s| s.elapsed().as_millis() >= LOADING_SHOW_MS));
                // 이름 상자 테두리 안(입력 상자 둘레의 여백)도 상자 안처럼 글자 커서
                let on_rename = matches!(self.edit_mode, EditMode::Rename(p) if self.rename_box(p).is_some_and(|b| b.contains(x, y)));
                match hit {
                    _ if on_rename => IDC_IBEAM,
                    Hit::SplitX | Hit::HeaderResize(..) | Hit::SideResize => IDC_SIZEWE,
                    Hit::SplitY => IDC_SIZENS,
                    Hit::SplitXY => IDC_SIZEALL,
                    Hit::CrumbEmpty(_) | Hit::ZoneName(..) | Hit::Set(settings_ui::SetHit::Ctl(settings_ui::Ctl::SpaceRename(_), _)) => IDC_IBEAM,
                    _ if waiting => IDC_APPSTARTING,
                    _ => IDC_ARROW,
                }
            }
        };
        unsafe {
            SetCursor(LoadCursorW(None, id).ok());
        }
        true
    }

    pub(super) fn move_cursor_key(&mut self, p: usize, vk: VIRTUAL_KEY, shift: bool, ctrl: bool) {
        let layout = self.grid(p);
        let tab = self.panes[p].tab_mut();
        let Some(last) = tab.view.len().checked_sub(1) else { return };
        let to = cursor_target(layout.as_ref(), &tab.tree_rows, tab.cursor, last, vk);
        tab.move_cursor(to, shift, ctrl);
        // Home은 따라오는 고정 묶음이 이미 보여도 맨 위로 올린다 (#122)
        if vk == VK_HOME {
            tab.scroll = 0.0;
        }
        self.ensure_visible_in(p, layout);
    }

    pub(super) fn escape(&mut self, p: usize) {
        if self.stop_packing(p) {
            // 압축하기·압축 풀기를 그만둔다. 고른 것과 필터는 그대로 둔다
        } else if !self.panes[p].tab().filter.is_empty() {
            self.clear_filter();
        } else {
            self.panes[p].tab_mut().clear_selection();
        }
    }

    /// 단축키. 처리했으면 true
    /// 바꿀 수 있는 단축키에 매인 동작
    pub(super) fn run_action(&mut self, a: crate::keys::Action) {
        use crate::keys::Action;
        let p = self.active;
        match a {
            Action::Search => self.toggle_palette(),
            Action::Commands => self.toggle_commands(),
            Action::Favorites => self.toggle_fav_focus(),
            Action::AddFavorite => self.add_pin(),
            Action::PinTop => self.toggle_pin_top(p),
            Action::HideItems => self.toggle_hidden_items(p),
            Action::Zip => self.zip_selected(p),
            Action::Unzip => self.unzip_selected(p),
            Action::NewTab => self.new_tab(p, None, true),
            // 고른 탭이 있으면 모두 닫는다 (#159)
            Action::CloseTab => {
                let t = self.panes[p].active;
                self.close_tab_or_picked(p, t);
            }
            Action::ReopenTab => self.reopen_closed_tab(),
            Action::NewFolder => self.new_folder(p),
            Action::Hidden => self.toggle_hidden(),
            Action::Preview => self.toggle_preview(),
            Action::Undo => self.undo_last(),
            Action::Layout1 => self.set_layout(Layout::ALL[0]),
            Action::Layout2 => self.set_layout(Layout::ALL[1]),
            Action::Layout3 => self.set_layout(Layout::ALL[2]),
            Action::Layout4 => self.set_layout(Layout::ALL[3]),
            Action::Layout5 => self.set_layout(Layout::ALL[4]),
            Action::Thumbs => self.set_view(p, ViewMode::Large),
            Action::Huge => self.set_view(p, ViewMode::Huge),
            Action::Medium => self.set_view(p, ViewMode::Medium),
            Action::SmallIcons => self.set_view(p, ViewMode::Small),
            Action::List => self.set_view(p, ViewMode::List),
            Action::Details => self.set_view(p, ViewMode::Details),
            Action::Tree => self.set_view(p, ViewMode::Tree),
            Action::Address => self.begin_address(p),
            Action::Rename => self.begin_rename(p),
            Action::Refresh => self.refresh(p),
            Action::Settings => self.toggle_settings(settings_ui::Page::General),
            Action::Help => self.toggle_settings(settings_ui::Page::Help),
        }
    }

    pub(super) fn on_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        // 누르고 있어 반복되는 Enter·Delete·Backspace·F2는 한 번만 (폴더를 열자마자 그 안의 첫 항목을 열거나, 여러 단계 위로 가지 않게)
        if self.key_repeat && matches!(vk, VK_RETURN | VK_DELETE | VK_BACK | VK_F2) {
            return true;
        }
        if self.settings.is_some() {
            return self.settings_key(vk);
        }
        if self.view_menu.is_some() {
            return self.view_menu_key(vk);
        }
        if self.fav_focus {
            return self.fav_key(vk);
        }
        if let Some(a) = self.keys.find(crate::keys::Combo::now(vk.0)) {
            self.run_action(a);
            self.invalidate();
            return true;
        }
        // 시작 화면: 화살표는 카드·줄 사이를 옮기고, Enter는 고른 곳을 연다
        if self.panes[self.active].tab().loc == Location::Start && self.start_key(self.active, vk) {
            return true;
        }
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        let alt = key_down(VK_MENU);
        let p = self.active;
        match vk {
            VK_TAB if ctrl => self.cycle_tab(p, shift),
            VK_TAB if !alt => self.cycle_pane(shift),
            VK_LEFT if alt => self.go_back(p),
            VK_RIGHT if alt => self.go_forward(p),
            VK_UP if alt => self.go_up(p),
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END if !alt => self.move_cursor_key(p, vk, shift, ctrl),
            VK_LEFT | VK_RIGHT if !alt && !self.panes[p].view.has_columns() => self.move_cursor_key(p, vk, shift, ctrl),
            // 트리 보기: →는 펼치기(펼쳐 있으면 첫 하위 항목으로), ←는 접기(접혀 있으면 부모 폴더로)
            VK_LEFT | VK_RIGHT if !alt && !ctrl && !shift && self.panes[p].view == ViewMode::Tree && self.panes[p].tab().tree_on() => self.tree_key(p, vk == VK_RIGHT),
            VK_RETURN if alt => self.properties(p),
            VK_RETURN => self.open_items(p, ctrl),
            VK_BACK if !ctrl && !alt => self.go_up(p),
            // 경로 입력은 바꿀 수 있는 단축키 말고도 탐색기와 같은 F4·Alt+D로 늘 된다
            VK_F4 if !alt && !ctrl => self.begin_address(p),
            // Ctrl+F4는 탭 닫기 (탐색기·브라우저와 같음). Alt+F4는 여기서 처리하지 않아야 창이 닫힌다
            VK_F4 if ctrl && !alt => {
                let t = self.panes[p].active;
                self.close_tab(p, t);
            }
            // Ctrl을 누른 채여도 지운다: Ctrl+화살표·Ctrl+Space로 고른 뒤 손을 떼지 않고 누를 때 (탐색기와 같다)
            VK_DELETE if !alt => self.delete(p, shift),
            VK_ESCAPE => self.escape(p),
            VK_APPS => self.context_menu_at_cursor(p),
            VK_F10 if shift => self.context_menu_at_cursor(p),
            _ if ctrl && !alt => {
                let c = vk.0 as u8;
                if vk.0 > 0xFF {
                    return false;
                }
                // 바꿀 수 없는 기본 조작 (나머지 Ctrl 단축키는 keys.rs의 키 맵에서 처리)
                match c {
                    // Ctrl+Space: 커서 항목을 고르거나 푼다 (Ctrl+화살표로 커서만 옮기며 여러 개를 고를 때, 탐색기와 같다)
                    b' ' => self.panes[p].tab_mut().toggle_cursor(),
                    b'A' => self.panes[p].tab_mut().select_all(),
                    b'C' if shift => self.copy_paths(p),
                    b'C' => self.copy(p, false),
                    b'X' => self.copy(p, true),
                    b'V' => self.paste(p),
                    _ => return false,
                }
            }
            _ if alt && vk.0 == b'D' as u16 => self.begin_address(p),
            _ => return false,
        }
        self.invalidate();
        true
    }

    /// 입력 상자에서 누른 키. 필터 상자는 글자 입력만 받고 탐색 키는 목록으로 넘긴다
    pub fn on_edit_key(&mut self, id: i32, vk: VIRTUAL_KEY) -> bool {
        let ctrl = key_down(VK_CONTROL);
        let alt = key_down(VK_MENU);
        match id {
            ID_SEARCH => self.pal_key(vk),
            ID_CMD => self.cmd_key(vk),
            // 보기 메뉴가 열려 있거나 키보드가 즐겨찾기에 있으면 필터 상자의 키는 그쪽 조작에 쓴다
            ID_FILTER if self.view_menu.is_some() => self.view_menu_key(vk),
            ID_FILTER if self.fav_focus => self.fav_key(vk),
            ID_FILTER => {
                let len = unsafe { GetWindowTextLengthW(self.filter_edit) };
                let empty = len == 0;
                let (sel_start, sel_end) = edit_sel(self.filter_edit);
                let text_sel = sel_start != sel_end;
                // 필터 글자가 있어도 목록을 다루는 키: 처음·끝, 아이콘 보기의 좌우, 글자 끝에서 누른 Delete(파일 지우기)
                let list_key = match vk {
                    VK_HOME | VK_END => true,
                    VK_LEFT | VK_RIGHT => !self.panes[self.active].view.has_columns(),
                    VK_DELETE => !text_sel && sel_end as i32 >= len,
                    _ => false,
                };
                let text_key = !list_key && matches!(vk, VK_BACK | VK_DELETE | VK_HOME | VK_END | VK_LEFT | VK_RIGHT);
                let forward = match vk {
                    // 훑어보기가 떠 있으면 Esc는 그것만 닫는다 (고른 것과 필터는 그대로)
                    VK_ESCAPE if self.quick_open() => {
                        self.close_quick();
                        return true;
                    }
                    VK_ESCAPE if !empty => {
                        self.clear_filter();
                        return true;
                    }
                    // 돋보기로 연 빈 칩: Esc는 칩만 닫는다 (고른 것은 그대로)
                    VK_ESCAPE if self.filter_shown(self.active) => {
                        self.close_find();
                        return true;
                    }
                    // 필터가 비어 있으면 Space는 훑어보기를 열고 닫는다 (빈 필터를 공백으로 시작하지 않는다).
                    // 누르고 있어 반복되는 Space는 무시한다 (열렸다 닫혔다 하지 않게)
                    VK_SPACE if empty && !ctrl && !alt => {
                        if !self.key_repeat {
                            self.toggle_quick();
                        }
                        return true;
                    }
                    _ if list_key && !alt => true,
                    _ if text_key && !empty && !alt => false,
                    // 필터를 건 채로도 Ctrl+A·Z는 목록(전체 고르기·되돌리기)에 쓴다. Ctrl+C·X는 필터 글자를 골랐을 때만 글자에,
                    // Ctrl+V는 클립보드에 파일이 있으면 목록(붙여넣기)에 쓴다
                    _ if ctrl && !empty && matches!(vk.0 as u8, b'C' | b'X') => !text_sel,
                    _ if ctrl && !empty && vk.0 as u8 == b'V' => shell::clipboard_has_files(),
                    VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_RETURN | VK_TAB | VK_ESCAPE | VK_APPS => true,
                    _ if (VK_F1.0..=VK_F24.0).contains(&vk.0) => true,
                    _ if text_key || ctrl || alt => true,
                    _ => false,
                };
                forward && self.on_key(vk)
            }
            ID_RENAME => match vk {
                VK_RETURN => {
                    self.commit_rename_with(true);
                    true
                }
                VK_TAB => {
                    // 설정의 링크 이름에서는 다음 조작으로 옮겨 간다
                    let in_settings = matches!(self.edit_mode, EditMode::LinkTitle(_));
                    self.commit_rename();
                    if in_settings {
                        self.settings_key(vk);
                    }
                    true
                }
                // 파일 이름 상자에서 ↑·↓: 저장하고 위·아래 항목의 이름 바꾸기로 (#144)
                VK_UP | VK_DOWN if matches!(self.edit_mode, EditMode::Rename(_)) => {
                    self.rename_step(vk == VK_DOWN);
                    true
                }
                VK_ESCAPE => {
                    self.cancel_edit();
                    true
                }
                _ => false,
            },
            ID_ADDR => match vk {
                VK_RETURN => {
                    self.commit_address();
                    true
                }
                VK_ESCAPE | VK_TAB => {
                    self.cancel_edit();
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// 입력 상자가 포커스를 잃으면: 이름 바꾸기는 확정, 주소 입력은 취소
    pub fn on_edit_blur(&mut self, id: i32) {
        match (id, self.edit_mode) {
            (ID_RENAME, EditMode::Rename(_) | EditMode::FavRename(_) | EditMode::PinRename(_) | EditMode::LinkRename(_) | EditMode::SpaceName(..) | EditMode::LinkTitle(_) | EditMode::WorkspaceRename) => self.commit_rename(),
            (ID_ADDR, EditMode::Address(_)) => self.cancel_edit(),
            _ => {}
        }
    }
}

/// 같은 배치로 방향키·한 화면 이동량·스크롤을 계산한다. 목록 보기는 줄과 열의 역할이 바뀐다
pub(super) fn cursor_target(layout: Option<&(R, Sectioned)>, rows: &[TreeRow], cur: usize, last: usize, vk: VIRTUAL_KEY) -> usize {
    let grid = layout.map(|(_, g)| g);
    if let Some(g) = grid.filter(|g| g.grouped()) {
        // 위·아래는 같은 열을 따라 묶음을 넘는다
        match vk {
            VK_UP => return g.up(cur),
            VK_DOWN => return g.down(cur),
            _ => {}
        }
    }
    let horiz = grid.is_some_and(|g| g.horiz);
    let stride = grid.map_or(1, |g| if horiz { g.rows } else { g.cols });
    let page = || layout.map_or(10, |(list, g)| {
        // 따라오는 고정 묶음과 붙은 폴더 줄(#225)이 가리는 높이는 빼고 잰다
        let cells = if horiz { list.w() / g.cell_w } else { (list.h() - g.band_h(*list) - g.stuck_max(rows, *list)) / g.cell_h };
        (cells.floor() as usize).max(1) * stride
    });
    match (vk, horiz) {
        (VK_LEFT, true) | (VK_UP, false) => cur.checked_sub(stride).unwrap_or(cur),
        // 다음 줄이 덜 찼으면 마지막 항목으로, 이미 마지막 줄이면 그대로
        (VK_RIGHT, true) | (VK_DOWN, false) => if cur / stride == last / stride { cur } else { (cur + stride).min(last) },
        (VK_LEFT | VK_UP, _) => cur.saturating_sub(1),
        (VK_RIGHT | VK_DOWN, _) => (cur + 1).min(last),
        (VK_PRIOR, _) => cur.saturating_sub(page()),
        (VK_NEXT, _) => (cur + page()).min(last),
        (VK_HOME, _) => 0,
        _ => last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_handles_short_last_rows_and_columns() {
        let r = R::new(0.0, 0.0, 600.0, 360.0);
        for (view, back, next) in [(ViewMode::Medium, VK_UP, VK_DOWN), (ViewMode::List, VK_LEFT, VK_RIGHT)] {
            let g = Grid::of(r, view);
            let stride = if g.horiz { g.rows } else { g.cols };
            let last = 2 * stride;
            let layout = (r, Sectioned::new(g, &[]));
            let go = |i, key| cursor_target(Some(&layout), &[], i, last, key);
            assert_eq!(go(1, back), 1);
            assert_eq!(go(1, next), 1 + stride);
            assert_eq!(go(1 + stride, next), last);
            assert_eq!(go(last, next), last);
            assert_eq!(go(last, back), stride);
            assert_eq!(go(1, VK_PRIOR), 0);
            assert_eq!(go(last - 1, VK_NEXT), last);
        }
    }
}
