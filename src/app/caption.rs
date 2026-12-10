//! 제목 표시줄을 작업 줄과 합친다: Windows 기본 제목 줄 대신 칸 영역 위 작업 줄과 사이드바 맨 위가 창 맨 위에 오고,
//! 오른쪽 끝에 최소화·최대화·닫기를 직접 그린다.
//! 그 줄의 빈 곳은 Windows에 제목 줄(HTCAPTION)이라고 알려 끌기·두 번 눌러 최대화·창 메뉴가 그대로 되고,
//! 최대화 버튼은 HTMAXBUTTON으로 알려 Windows 11 스냅 레이아웃이 뜬다

use super::*;

/// 창 조절 버튼 하나의 크기 (Windows 11과 같은 너비). 높이는 작업 줄과 같아서 글리프가 작업 줄의 다른 단추와 같은 줄에 온다
pub(super) const CAPTION_BTN_W: f32 = 46.0;
const CAPTION_BTN_H: f32 = WORKBAR_H;
const G_MINIMIZE: u16 = 0xE921;
const G_MAXIMIZE: u16 = 0xE922;
const G_RESTORE: u16 = 0xE923;
const G_CLOSE_WINDOW: u16 = 0xE8BB;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptionButton {
    Min,
    Max,
    Close,
}

impl CaptionButton {
    const ALL: [CaptionButton; 3] = [CaptionButton::Min, CaptionButton::Max, CaptionButton::Close];

    fn code(self) -> u32 {
        match self {
            CaptionButton::Min => HTMINBUTTON,
            CaptionButton::Max => HTMAXBUTTON,
            CaptionButton::Close => HTCLOSE,
        }
    }

    fn from_code(code: u32) -> Option<CaptionButton> {
        CaptionButton::ALL.into_iter().find(|b| b.code() == code)
    }
}

impl App {
    /// 작업 줄에서 창 조절 버튼이 차지하는 왼쪽 끝 (DIP)
    pub(super) fn caption_left(&self) -> f32 {
        self.w - 3.0 * CAPTION_BTN_W
    }

    /// 왼쪽 위 앱 아이콘: 레일 아이콘과 같은 세로줄, 도구 막대 단추와 같은 높이.
    /// 설정 단추다 (#125): 레일을 어디에 두든, 작업 공간을 드롭박스로 보이든 늘 이 자리에 있다. 누르면 설정을 여닫고, 오른쪽 단추는 창 메뉴
    pub(super) fn app_icon_rect(&self) -> R {
        let (cx, cy) = (BAR_W / 2.0, WORKBAR_H / 2.0);
        R::new(cx - 10.0, cy - 10.0, cx + 10.0, cy + 10.0)
    }

    /// 앱 아이콘(설정 단추)의 누르는 자리: 그림보다 사방으로 4 넓다
    pub(super) fn settings_button(&self) -> R {
        self.app_icon_rect().inset(-4.0, -4.0)
    }

    /// 앱 아이콘 위인가. 명령 메뉴나 보기 메뉴가 떠 있으면 그 밖을 누른 것으로 본다 (메뉴만 닫힌다)
    pub(super) fn on_settings_button(&self, x: f32, y: f32) -> bool {
        self.view_menu.is_none() && self.cmd.is_none() && self.settings_button().contains(x, y)
    }

    /// 앱 아이콘을 오른쪽 단추로: 창 메뉴 (복원·이동·크기·닫기)를 아이콘 아래에 연다.
    /// 메뉴를 접으려고 다시 누른 것이면 또 열지 않는다
    pub(super) fn open_window_menu(&mut self) {
        if self.window_menu_closed.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(350)) {
            return;
        }
        let r = self.app_icon_rect();
        let pt = self.to_screen(r.l, r.b + 6.0);
        self.pending.push(Deferred::WindowMenu { pt });
    }

    pub(super) fn paint_app_icon(&mut self) {
        let (r, t) = (self.app_icon_rect(), self.theme);
        // 누를 수 있는 것임을 알 수 있게: 올리면 도구 막대 단추와 같은 옅은 판
        if self.hover == Hit::SettingsButton {
            self.gfx.fill_round(self.settings_button(), R_CTRL, sidebar::hover_fill(&t));
        }
        self.gfx.app_icon(r, t.text);
    }

    fn caption_rect(&self, b: CaptionButton) -> R {
        let i = CaptionButton::ALL.iter().position(|x| *x == b).unwrap_or(0) as f32;
        let l = self.caption_left() + i * CAPTION_BTN_W;
        R::new(l, 0.0, l + CAPTION_BTN_W, CAPTION_BTN_H)
    }

    fn caption_at(&self, x: f32, y: f32) -> Option<CaptionButton> {
        CaptionButton::ALL.into_iter().find(|b| self.caption_rect(*b).contains(x, y))
    }

    /// WM_NCHITTEST에서 DefWindowProc가 HTCLIENT라고 한 곳을 다시 나눈다. None이면 그대로 HTCLIENT
    pub fn nc_hit(&self, lp: LPARAM) -> Option<u32> {
        let mut pt = POINT { x: loword(lp.0 as usize) as i16 as i32, y: hiword(lp.0 as usize) as i16 as i32 };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        let s = self.scale();
        let (x, y) = (pt.x as f32 / s, pt.y as f32 / s);
        if let Some(b) = self.caption_at(x, y) {
            return Some(b.code());
        }
        // 위 가장자리: 창 크기 조절 (최대화했으면 없음). 양쪽 끝은 모서리 조절
        if !unsafe { IsZoomed(self.hwnd) }.as_bool() {
            let edge = crate::resize_border(self.hwnd);
            if pt.y < edge {
                let w = (self.w * s) as i32;
                return Some(if pt.x < edge * 2 {
                    HTTOPLEFT
                } else if pt.x >= w - edge * 2 {
                    HTTOPRIGHT
                } else {
                    HTTOP
                });
            }
        }
        if y >= WORKBAR_H {
            return None;
        }
        // 앱 아이콘은 설정 단추다: 창의 것(HTCLIENT)으로 두어 누름·올림을 직접 받는다 (hit의 SettingsButton).
        // 창 메뉴 자리(HTSYSMENU)라고 알리면 Windows가 두 번 누를 때 창을 닫는다
        // 팝업이 열려 있으면 빈 곳을 눌러 닫을 수 있게 그대로 둔다
        if self.view_menu.is_some() {
            return None;
        }
        match self.hit(x, y) {
            // 설정 창의 줄(Row)은 끄는 자리가 아니다: 마우스가 올라간 줄을 알아야 설명을 띄운다
            Hit::None | Hit::Set(settings_ui::SetHit::Panel) => Some(HTCAPTION),
            _ => None,
        }
    }

    /// 창 조절 버튼 위의 비클라이언트 마우스 메시지. Some이면 처리를 마쳤다(DefWindowProc를 부르지 않는다:
    /// 부르면 Windows가 예전 모양 버튼을 그 위에 그린다)
    pub fn on_nc_mouse(&mut self, msg: u32, wp: WPARAM) -> Option<LRESULT> {
        let over = CaptionButton::from_code(wp.0 as u32);
        match msg {
            WM_NCMOUSEMOVE => {
                let hover = over.map_or(Hit::None, Hit::Caption);
                if hover != self.hover {
                    self.hover = hover;
                    self.invalidate();
                }
                if !self.nc_tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    self.nc_tracking = unsafe { TrackMouseEvent(&mut tme) }.is_ok();
                }
                None
            }
            WM_NCMOUSELEAVE => {
                self.nc_tracking = false;
                if matches!(self.hover, Hit::Caption(_)) {
                    self.hover = Hit::None;
                }
                self.caption_pressed = None;
                self.invalidate();
                None
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                // 도구 막대의 빈 곳(창을 끄는 자리)을 눌러도 검색 칸 밖을 누른 것이다: 검색을 닫는다
                if wp.0 as u32 == HTCAPTION && self.pal_shown() {
                    self.close_palette();
                }
                let b = over?;
                self.caption_pressed = Some(b);
                self.invalidate();
                Some(LRESULT(0))
            }
            WM_NCLBUTTONUP => {
                let b = over?;
                let pressed = self.caption_pressed.take();
                self.invalidate();
                if pressed == Some(b) {
                    let cmd = match b {
                        CaptionButton::Min => SC_MINIMIZE,
                        CaptionButton::Max if unsafe { IsZoomed(self.hwnd) }.as_bool() => SC_RESTORE,
                        CaptionButton::Max => SC_MAXIMIZE,
                        CaptionButton::Close => SC_CLOSE,
                    };
                    unsafe {
                        let _ = PostMessageW(Some(self.hwnd), WM_SYSCOMMAND, WPARAM(cmd as usize), LPARAM(0));
                    }
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    /// 창 조절 버튼: 마우스를 올리면 옅은 바탕, 닫기는 빨간 바탕. 창이 비활성이면 흐리게
    pub(super) fn paint_caption(&self) {
        let t = self.theme;
        let g = &self.gfx;
        let zoomed = unsafe { IsZoomed(self.hwnd) }.as_bool();
        for b in CaptionButton::ALL {
            let r = self.caption_rect(b);
            let hovered = self.hover == Hit::Caption(b);
            let pressed = hovered && self.caption_pressed == Some(b);
            let mut fg = if self.window_active { t.text } else { t.dim };
            if t.high_contrast {
                if hovered {
                    g.fill(r, t.sel);
                    fg = t.sel_text;
                }
            } else if b == CaptionButton::Close && hovered {
                let red = Color { r: 0.769, g: 0.169, b: 0.110, a: if pressed { 0.85 } else { 1.0 } };
                g.fill(r, red);
                fg = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
            } else if hovered {
                let a = match (t.dark, pressed) {
                    (false, false) => 0.06,
                    (false, true) => 0.10,
                    (true, false) => 0.09,
                    (true, true) => 0.14,
                };
                g.fill(r, Color { r: if t.dark { 1.0 } else { 0.0 }, g: if t.dark { 1.0 } else { 0.0 }, b: if t.dark { 1.0 } else { 0.0 }, a });
            }
            let glyph = match b {
                CaptionButton::Min => G_MINIMIZE,
                CaptionButton::Max if zoomed => G_RESTORE,
                CaptionButton::Max => G_MAXIMIZE,
                CaptionButton::Close => G_CLOSE_WINDOW,
            };
            g.glyph(glyph, r, true, fg);
        }
    }
}
