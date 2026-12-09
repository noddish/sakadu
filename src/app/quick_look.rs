//! 훑어보기 (Space): 고른 파일을 따로 뜬 큰 창에서 본다 (맥의 Quick Look처럼).
//! 목록에서 Space를 누르면 뜨고, Space·Esc·닫기 단추로 닫는다. 이 창은 눌러도 본 창의 활성을 빼앗지 않아
//! (WS_EX_NOACTIVATE, WM_MOUSEACTIVATE) 키보드는 목록에 그대로 있다: ↑↓로 다른 파일을 고르면 따라가고,
//! 고른 것이 없어지면(다른 폴더로 가는 등) 닫힌다.
//! 무엇으로 보일지·읽기·그리기는 미리 보기 창과 같다 (preview.rs의 Preview를 하나 더 가진다).
//! 그리기 판(Gfx)은 창마다 따로라서 그림은 이 창의 판에 올리고, 그림 요청은 본 창의 목록 그림과 한 대기열로 보낸다 (tabs.rs).
//! 창은 처음 열 때 만들고, 닫으면 숨기기만 한다 (그리기 판은 놓는다). 자리와 크기는 이번 실행 동안 기억한다.
//! 동영상·소리는 내용 아래의 조작 막대로 틀고 멈추고 옮겨 가고 소리를 끈다 (media.rs). 창이 숨으면(본 창을 내리는 등) 멈춘다.

use super::*;
use super::media::{self, MediaHit};
use super::preview::{BodyCtx, Preview, Spot, paint_body};
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

pub(super) const TIMER_QUICK: usize = 33;
const CLASS: PCWSTR = w!("SakaduQuickLook");
/// 머리: 아이콘, 이름과 그 아래 종류·크기, 오른쪽에 열기·닫기 단추
const HEAD_H: f32 = 56.0;
const BTN: f32 = 32.0;
const OPEN_H: f32 = 28.0;
const PAD: f32 = 20.0;
/// 처음 열 때의 크기: 모니터 작업 영역에 대한 비율
const FIRST_W: f32 = 0.62;
const FIRST_H: f32 = 0.8;
/// 가장 작은 크기 (DIP)
const MIN_W: f32 = 420.0;
const MIN_H: f32 = 320.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum QuickHit {
    None,
    Open,
    Close,
    Media(MediaHit),
}

pub(super) struct QuickLook {
    hwnd: HWND,
    /// 미리 보기 처리기가 그려 넣을 자식 창
    host: HWND,
    pub(super) gfx: Gfx,
    /// 열려 있으면 Some
    pub(super) pv: Option<Preview>,
    hover: QuickHit,
    pressed: QuickHit,
    tracking: bool,
    /// 그리기 판을 맞춘 클라이언트 크기 (픽셀)
    size: (i32, i32),
    /// 이번 실행에서 마지막으로 둔 자리 (옮기거나 크기를 바꾼 것)
    placed: Option<RECT>,
    /// 그리기 판에 맞춰 둔 글꼴·글자 그리기 방식 (본 창의 설정을 따른다)
    font: String,
    text_look: String,
    /// 동영상·소리의 음소거 (이번 실행 동안 다음 파일에도)
    muted: bool,
    /// 진행 막대를 누른 채 끌고 있다 (마우스를 잡아 둔다)
    seeking: bool,
}

/// 내용 자리: 머리 아래, 가장자리에서 PAD만큼 안쪽 (DIP)
fn body_rect(w: f32, h: f32) -> R {
    let t = HEAD_H + 16.0;
    R::new(PAD, t, (w - PAD).max(PAD + 40.0), (h - PAD).max(t + 40.0))
}

/// 클라이언트 크기 (픽셀)
fn client_px(hwnd: HWND) -> (i32, i32) {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    (rc.right, rc.bottom)
}

fn register() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Ordering::Relaxed) {
        return true;
    }
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return false };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            // 크기를 바꾸면 다시 그린다
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(quick_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return false;
        }
    }
    DONE.store(true, Ordering::Relaxed);
    true
}

impl App {
    pub(super) fn quick_open(&self) -> bool {
        self.pv(Spot::Quick).is_some()
    }

    pub(super) fn quick_scale(&self) -> f32 {
        self.quick.as_ref().map_or_else(|| self.scale(), |q| q.gfx.dpi / 96.0)
    }

    pub(super) fn quick_host(&self) -> Option<HWND> {
        self.quick.as_ref().map(|q| q.host)
    }

    /// 새로 트는 동영상·소리를 소리 없이 시작할지
    pub(super) fn quick_muted(&self) -> bool {
        self.quick.as_ref().is_some_and(|q| q.muted)
    }

    /// 훑어보기 창이 열려 화면에 보인다 (본 창을 내리면 같이 숨는다)
    pub(super) fn quick_shown(&self) -> bool {
        self.quick.as_ref().is_some_and(|q| q.pv.is_some() && unsafe { IsWindowVisible(q.hwnd) }.as_bool())
    }

    pub(super) fn quick_seeking(&self) -> bool {
        self.quick.as_ref().is_some_and(|q| q.seeking)
    }

    /// 훑어보기에서 트는 동영상·소리
    pub(super) fn quick_player(&self) -> Option<&media::Player> {
        self.quick.as_ref()?.pv.as_ref()?.player()
    }

    /// 훑어보기 창이 숨었다 (본 창을 내렸다 등): 틀던 것을 멈춘다
    pub(super) fn quick_hidden(&mut self) {
        if let Some(p) = self.quick_player() {
            p.send(media::Cmd::Pause);
        }
    }

    /// 내용 자리 (훑어보기 창의 DIP). 닫혀 있으면 None
    pub(super) fn quick_body(&self) -> Option<R> {
        let q = self.quick.as_ref()?;
        q.pv.as_ref()?;
        let (w, h) = client_px(q.hwnd);
        let s = self.quick_scale();
        Some(body_rect(w as f32 / s, h as f32 / s))
    }

    pub(super) fn invalidate_quick(&self) {
        if let Some(q) = self.quick.as_ref().filter(|q| q.pv.is_some()) {
            unsafe {
                let _ = InvalidateRect(Some(q.hwnd), None, false);
            }
        }
    }

    /// 키보드가 열려 있는 훑어보기 창 안(미리 보기 처리기가 만든 창)으로 옮겨 갔는지
    pub(super) fn quick_took_focus(&self, to: HWND) -> bool {
        let Some(q) = self.quick.as_ref().filter(|q| q.pv.is_some()) else { return false };
        !to.is_invalid() && (to == q.hwnd || unsafe { IsChild(q.hwnd, to) }.as_bool())
    }

    /// Space: 열려 있으면 닫고, 아니면 고른 것을 연다
    pub(super) fn toggle_quick(&mut self) {
        if self.quick_open() {
            self.close_quick();
        } else {
            self.open_quick();
        }
    }

    fn open_quick(&mut self) {
        if self.settings.is_some() {
            return;
        }
        // 고른 것이 없으면 열지 않는다 (맥에서도 아무 일이 없다)
        let Some(target) = self.preview_target() else { return };
        if self.quick.is_none() {
            self.quick = self.make_quick();
        }
        let rc = self.quick_place();
        let (font, text, zoom, dark) = (self.look.font.clone(), self.look.text.clone(), self.zoom(), self.theme.dark);
        let Some(q) = self.quick.as_mut() else {
            self.flash(self.active, "훑어보기 창을 열지 못했어요");
            return;
        };
        unsafe {
            // 창 테두리를 밝기에 맞춘다 (Windows 11의 1px 테두리)
            let dark = BOOL::from(dark);
            let _ = DwmSetWindowAttribute(q.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const c_void, 4);
            let _ = SetWindowPos(q.hwnd, None, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW);
        }
        // 놓인 모니터의 배율과 본 창의 글꼴·글자 방식을 따른다 (설정은 훑어보기를 닫은 채로만 바뀐다)
        let dpi = unsafe { GetDpiForWindow(q.hwnd) }.max(96) as f32 * zoom;
        if (q.gfx.dpi - dpi).abs() > 0.01 {
            q.gfx.set_dpi(dpi);
        }
        if q.font != font {
            if let Err(e) = q.gfx.set_font(&font) {
                crate::diag::log(|| format!("quick: font {e}"));
            }
            q.font = font;
        }
        if q.text_look != text {
            q.gfx.set_text_look(crate::gfx::TextLook::from_key(&text));
            q.text_look = text;
        }
        q.pv = Some(Preview::new());
        q.hover = QuickHit::None;
        q.pressed = QuickHit::None;
        crate::diag::log(|| format!("quick: open {}", target.name));
        // 이 폴더에 Word·PowerPoint 문서가 있으면 Office 도우미를 미리 띄운다: 시스템 글꼴을 읽는 1–2초를 옮겨 다니는 사이에 끝내 둔다
        if self.panes[self.active].tab().entries.iter().any(|e| crate::office::is_office_ext(&e.ext_lower())) {
            crate::office::warm_up();
        }
        // 처음 열 때는 기다리지 않고 바로 읽는다 (↑↓로 옮겨 갈 때만 잠깐 기다린다)
        self.retarget(Spot::Quick, Some(target));
        self.start_preview_at(Spot::Quick);
        // 자동 미리 보기 카드는 숨고, 미리 보기 창의 처리기는 내려 둔다
        self.invalidate();
    }

    pub(super) fn close_quick(&mut self) {
        let main = self.hwnd;
        let Some(q) = self.quick.as_mut() else { return };
        if q.pv.take().is_none() {
            return;
        }
        unsafe {
            let mut r = RECT::default();
            if GetWindowRect(q.hwnd, &mut r).is_ok() {
                q.placed = Some(r);
            }
            let _ = ShowWindow(q.host, SW_HIDE);
            let _ = ShowWindow(q.hwnd, SW_HIDE);
            let _ = KillTimer(Some(main), TIMER_QUICK);
        }
        // 다음에 열 때 새로 만든다 (그림·글자 비트맵을 들고 있지 않게)
        q.gfx.discard();
        q.size = (0, 0);
        q.hover = QuickHit::None;
        q.pressed = QuickHit::None;
        q.tracking = false;
        if std::mem::take(&mut q.seeking) {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        self.quick_missing.clear();
        crate::diag::log(|| "quick: close".to_string());
        // 처리기가 키보드를 쥔 채 숨으면 키가 갈 곳이 없어진다: 목록으로 돌려 둔다
        self.focus();
        // 처리기를 내리고, 내려 두었던 미리 보기 창의 처리기를 다시 띄운다
        self.pending.push(Deferred::PreviewSync);
        self.invalidate();
    }

    /// 창을 만든다 (처음 열 때 한 번). 실패하면 None
    fn make_quick(&self) -> Option<QuickLook> {
        if !register() {
            return None;
        }
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                CLASS,
                w!("훑어보기"),
                WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN,
                0,
                0,
                0,
                0,
                Some(self.hwnd),
                None,
                Some(instance.into()),
                None,
            )
            .ok()?;
            // 제목 줄 없는 틀로 다시 계산하게 한다 (WM_NCCALCSIZE)
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const c_void, size_of_val(&round) as u32);
            let host = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR::null(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                None,
                None,
            )
            .unwrap_or_default();
            let Ok(mut gfx) = Gfx::new(self.gfx.dpi, shell::system_imagelist(), &self.look.font) else {
                let _ = DestroyWindow(hwnd);
                return None;
            };
            gfx.set_text_look(crate::gfx::TextLook::from_key(&self.look.text));
            Some(QuickLook {
                hwnd,
                host,
                gfx,
                pv: None,
                hover: QuickHit::None,
                pressed: QuickHit::None,
                tracking: false,
                size: (0, 0),
                placed: None,
                font: self.look.font.clone(),
                text_look: self.look.text.clone(),
                muted: false,
                seeking: false,
            })
        }
    }

    /// 열 자리 (화면 픽셀): 이번 실행에서 둔 자리가 지금 모니터에 보이면 그대로, 아니면 본 창 가운데에 작업 영역의 큰 부분으로
    fn quick_place(&self) -> RECT {
        let mut main = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut main);
        }
        // 화면 밖에 띄운 시험 창이면 본 창 둘레를 작업 영역으로 본다 (화면 안으로 끌어오지 않는다)
        let area = unsafe {
            let mon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONULL);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !mon.is_invalid() && GetMonitorInfoW(mon, &mut info).as_bool() { info.rcWork } else { main }
        };
        if let Some(r) = self.quick.as_ref().and_then(|q| q.placed)
            && r.left < area.right
            && r.right > area.left
            && r.top < area.bottom
            && r.bottom > area.top
        {
            return r;
        }
        let s = self.scale();
        let (aw, ah) = (area.right - area.left, area.bottom - area.top);
        let w = ((aw as f32 * FIRST_W) as i32).max((MIN_W * s) as i32).min(aw);
        let h = ((ah as f32 * FIRST_H) as i32).max((MIN_H * s) as i32).min(ah);
        let (cx, cy) = ((main.left + main.right) / 2, (main.top + main.bottom) / 2);
        let left = (cx - w / 2).clamp(area.left, area.right - w);
        let top = (cy - h / 2).clamp(area.top, area.bottom - h);
        RECT { left, top, right: left + w, bottom: top + h }
    }

    /// 본 창을 그리기 전에: 고른 것을 따라가고(잠깐 기다렸다 읽는다), 고른 것이 없거나 설정 화면이 덮으면 닫는다
    pub(super) fn sync_quick(&mut self) {
        if !self.quick_open() {
            return;
        }
        if self.settings.is_some() {
            return self.close_quick();
        }
        let Some(target) = self.preview_target() else { return self.close_quick() };
        let changed = self.retarget(Spot::Quick, Some(target));
        if changed {
            self.invalidate_quick();
        }
        self.sync_host(Spot::Quick, false, false, changed);
    }

    /// 처리기 창 자리만 맞춘다 (내용이 정해졌거나 창 크기가 바뀐 뒤)
    pub(super) fn sync_quick_host(&mut self) {
        if self.quick_open() {
            self.sync_host(Spot::Quick, false, false, false);
        }
    }

    /// 머리의 단추: (열기, 닫기). 열기는 글자 단추라 폭을 잰다
    fn quick_buttons(&self, w: f32) -> Option<(R, R)> {
        let q = self.quick.as_ref()?;
        let t = q.pv.as_ref()?.target.as_ref()?;
        let close = R::new(w - 12.0 - BTN, (HEAD_H - BTN) / 2.0, w - 12.0, (HEAD_H + BTN) / 2.0);
        let label_w = q.gfx.measure(open_label(t.kind), Font::Small);
        let open = R::new(close.l - 8.0 - label_w - 28.0, (HEAD_H - OPEN_H) / 2.0, close.l - 8.0, (HEAD_H + OPEN_H) / 2.0);
        Some((open, close))
    }

    fn quick_hit(&self, x: f32, y: f32) -> QuickHit {
        let Some(q) = self.quick.as_ref() else { return QuickHit::None };
        // 그린 뒤의 크기(size)가 아니라 지금 크기: 크기를 바꾼 직후 아직 그리기 전에 눌러도 단추 자리가 맞게
        let w = client_px(q.hwnd).0 as f32 / self.quick_scale();
        let Some((open, close)) = self.quick_buttons(w) else { return QuickHit::None };
        if open.contains(x, y) {
            QuickHit::Open
        } else if close.contains(x, y) {
            QuickHit::Close
        } else if let (Some(body), Some(_)) = (self.quick_body(), self.quick_player()) {
            media::hit(&media::bar(body), x, y).map_or(QuickHit::None, QuickHit::Media)
        } else {
            QuickHit::None
        }
    }

    /// 진행 막대의 x 자리로 옮겨 간다 (길이를 모르면 그대로)
    fn quick_seek(&mut self, x: f32) {
        let (Some(body), Some(p)) = (self.quick_body(), self.quick_player()) else { return };
        let st = p.state();
        if st.duration > 0.0 {
            p.scrub_to(media::time_at(media::bar(body).track, x, st.duration));
            self.invalidate_quick();
        }
    }

    /// 진행 막대 끌기를 마친다
    fn end_quick_seek(&mut self) {
        let Some(q) = self.quick.as_mut() else { return };
        if !std::mem::take(&mut q.seeking) {
            return;
        }
        q.pressed = QuickHit::None;
        unsafe {
            let _ = ReleaseCapture();
        }
        if let Some(p) = self.quick_player() {
            p.release_scrub();
        }
        self.invalidate_quick();
    }

    fn toggle_quick_mute(&mut self) {
        let Some(q) = self.quick.as_mut() else { return };
        q.muted = !q.muted;
        let muted = q.muted;
        if let Some(p) = self.quick_player() {
            p.send(media::Cmd::Mute(muted));
        }
    }

    /// 비클라이언트 판정: 위 가장자리는 크기 조절, 머리의 빈 곳은 끌어 옮기는 자리. 그 밖은 None(기본대로)
    pub(super) fn quick_nc_hit(&self, lp: LPARAM) -> Option<u32> {
        let q = self.quick.as_ref()?;
        let mut pt = POINT { x: loword(lp.0 as usize) as i16 as i32, y: hiword(lp.0 as usize) as i16 as i32 };
        unsafe {
            let _ = ScreenToClient(q.hwnd, &mut pt);
        }
        let edge = crate::resize_border(q.hwnd);
        if pt.y < edge {
            let w = client_px(q.hwnd).0;
            return Some(if pt.x < edge * 2 {
                HTTOPLEFT
            } else if pt.x >= w - edge * 2 {
                HTTOPRIGHT
            } else {
                HTTOP
            });
        }
        let s = self.quick_scale();
        let (x, y) = (pt.x as f32 / s, pt.y as f32 / s);
        if self.quick_hit(x, y) != QuickHit::None {
            return None;
        }
        (y < HEAD_H).then_some(HTCAPTION)
    }

    pub(super) fn quick_mouse(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let Some(q) = self.quick.as_ref().filter(|q| q.pv.is_some()) else { return };
        let hwnd = q.hwnd;
        let s = self.quick_scale();
        let (x, y) = (loword(lp.0 as usize) as i16 as f32 / s, hiword(lp.0 as usize) as i16 as f32 / s);
        match msg {
            WM_MOUSEMOVE if self.quick_seeking() => self.quick_seek(x),
            WM_MOUSEMOVE => {
                let hit = self.quick_hit(x, y);
                let Some(q) = self.quick.as_mut() else { return };
                if !q.tracking {
                    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    q.tracking = unsafe { TrackMouseEvent(&mut tme) }.is_ok();
                }
                if hit != q.hover {
                    q.hover = hit;
                    self.invalidate_quick();
                }
            }
            WM_MOUSELEAVE => {
                let Some(q) = self.quick.as_mut() else { return };
                q.tracking = false;
                if q.hover != QuickHit::None {
                    q.hover = QuickHit::None;
                    self.invalidate_quick();
                }
            }
            WM_LBUTTONDOWN => {
                let hit = self.quick_hit(x, y);
                if let Some(q) = self.quick.as_mut() {
                    q.pressed = hit;
                    // 진행 막대는 누른 자리로 바로 가고, 끌면 따라간다
                    if hit == QuickHit::Media(MediaHit::Seek) {
                        q.seeking = true;
                        unsafe { SetCapture(hwnd) };
                        self.quick_seek(x);
                    }
                }
            }
            WM_LBUTTONUP if self.quick_seeking() => self.end_quick_seek(),
            WM_LBUTTONUP => {
                let hit = self.quick_hit(x, y);
                let pressed = self.quick.as_mut().map_or(QuickHit::None, |q| std::mem::replace(&mut q.pressed, QuickHit::None));
                if hit != pressed {
                    return;
                }
                match hit {
                    // 파일은 기본 앱으로 열고, 폴더는 지금 칸에서 연다. 어느 쪽이든 훑어보기는 닫는다
                    QuickHit::Open => {
                        self.preview_open_at(Spot::Quick);
                        self.close_quick();
                    }
                    QuickHit::Close => self.close_quick(),
                    // 단추나 동영상을 누르면 틀기·멈추기 (끝났으면 처음부터)
                    QuickHit::Media(MediaHit::Play | MediaHit::Stage) => {
                        if let Some(p) = self.quick_player() {
                            p.send(media::Cmd::Toggle);
                        }
                    }
                    QuickHit::Media(MediaHit::Mute) => self.toggle_quick_mute(),
                    QuickHit::Media(MediaHit::Seek) | QuickHit::None => {}
                }
            }
            WM_MOUSEWHEEL => {
                let delta = (wp.0 >> 16) as u16 as i16 as f32;
                self.preview_wheel_at(Spot::Quick, -delta / 120.0 * self.wheel_lines * ROW_H);
            }
            _ => {}
        }
    }

    /// 훑어보기 창이 놓인 모니터의 배율이 바뀌었다
    pub(super) fn quick_dpi(&mut self, dpi: f32) {
        let zoom = self.zoom();
        if let Some(q) = self.quick.as_mut() {
            q.gfx.set_dpi(dpi * zoom);
        }
    }

    /// 훑어보기 창이 기다리던 그림을 올린다. 올렸으면 true
    pub(super) fn quick_add_thumb(&mut self, img: &crate::thumbs::Image) -> bool {
        self.quick.as_mut().filter(|q| q.pv.is_some()).is_some_and(|q| q.gfx.add_thumb(img.key.clone(), img.w, img.h, &img.pixels))
    }

    pub(super) fn paint_quick(&mut self) {
        let Some(body) = self.quick_body() else { return };
        // 고른 gif의 내용이 준비되면 이 창만 다시 그린다 (본 창은 그리지 않을 수 있다): 여기서도 움직임을 맞춘다
        self.sync_gif();
        let t = self.theme;
        let anim = self.gif_now();
        let px = self.px_at(Spot::Quick, body);
        let scale = self.quick_scale();
        let size = client_px(self.quick.as_ref().map_or(HWND::default(), |q| q.hwnd));
        let (w, h) = (size.0 as f32 / scale, size.1 as f32 / scale);
        let buttons = self.quick_buttons(w);
        let App { quick, thumb_failed, .. } = self;
        let Some(q) = quick.as_mut() else { return };
        let Some(pv) = q.pv.as_mut() else { return };
        if size != q.size {
            q.gfx.resize(size.0 as u32, size.1 as u32);
            q.size = size;
        }
        if !q.gfx.begin(q.hwnd) {
            return;
        }
        let hover = q.hover;
        let g = &mut q.gfx;
        g.clear(t.pane);
        if t.high_contrast {
            g.stroke_round(R::new(0.5, 0.5, w - 0.5, h - 0.5), 0.0, t.border, 1.0);
        }
        // 머리: 아이콘, 이름, 그 아래 종류 · 크기 · 그림 크기, 오른쪽에 열기·닫기
        if let (Some(target), Some((open, close))) = (&pv.target, buttons) {
            g.icon(target.icon, R::new(PAD, (HEAD_H - 16.0) / 2.0, PAD + 16.0, (HEAD_H + 16.0) / 2.0));
            let text_r = open.l - 12.0;
            g.text(&target.name, R::new(PAD + 28.0, 9.0, text_r, 29.0), Font::Strong, t.text);
            let mut sub = vec![target.type_name.clone()];
            if target.kind == Kind::File {
                sub.push(format_size(target.size));
            }
            if let Some((iw, ih)) = pv.dims {
                sub.push(format!("{iw} × {ih}"));
            }
            let ext = super::preview::ext_of(&target.name);
            // 엑셀의 쪽은 도우미가 시트를 나눈 것이라 적지 않는다
            if let Some(n) = pv.pdf_page_count().filter(|_| !crate::office::is_sheet_ext(&ext)) {
                sub.push(if crate::office::is_slide_ext(&ext) { format!("{n}장") } else { format!("{n}쪽") });
            }
            if let Some(st) = pv.player().map(|p| p.state()).filter(|st| st.duration > 0.0) {
                sub.push(media::clock(st.duration));
            }
            g.text(&sub.join(" · "), R::new(PAD + 28.0, 29.0, text_r, 46.0), Font::Small, t.dim);
            let hot = |hit: QuickHit| hover == hit;
            for (r, hit) in [(open, QuickHit::Open), (close, QuickHit::Close)] {
                if t.high_contrast {
                    g.stroke_round(r.inset(0.5, 0.5), r.h() / 2.0, if hot(hit) { t.focus } else { t.border }, 1.0);
                } else {
                    g.fill_round(r, r.h() / 2.0, alpha(t.text, if hot(hit) { 0.12 } else { 0.05 }));
                }
            }
            let c = |hit: QuickHit| if hot(hit) { t.text } else { t.dim };
            g.text(open_label(target.kind), R::new(open.l + 14.0, open.t, open.r - 14.0, open.b), Font::Small, c(QuickHit::Open));
            g.glyph_font(G_CLOSE, close, Font::GlyphMid, c(QuickHit::Close));
        }
        g.fill(R::new(0.0, HEAD_H - 1.0, w, HEAD_H), if t.high_contrast { t.border } else { alpha(t.text, 0.08) });
        let mut missing = Vec::new();
        let media_hover = match hover {
            QuickHit::Media(h) => Some(h),
            _ => None,
        };
        let ctx = BodyCtx { t, body, px, scale, redraw: q.hwnd, anim, thumb_failed, large: true, media_hover };
        paint_body(&mut q.gfx, pv, &ctx, &mut missing);
        if q.gfx.end() {
            self.invalidate_quick();
        }
        self.quick_missing = missing;
        self.send_thumbs();
        // 창 크기가 바뀌었으면 처리기 창도 맞춘다
        self.sync_quick_host();
    }
}

/// 열기 단추의 글
fn open_label(kind: Kind) -> &'static str {
    if kind == Kind::File { "기본 앱으로 열기" } else { "열기" }
}

/// 훑어보기 창. App을 빌리지 못하면(본 창이 무언가를 처리하는 중) 그리기는 조금 뒤에 다시 한다
unsafe extern "system" fn quick_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let main = GetWindow(h, GW_OWNER).unwrap_or_default();
        // App 처리 뒤 미뤄 둔 일(열기, 처리기 맞추기)은 본 창 쪽에서 한다
        let after = || {
            if !main.is_invalid() {
                crate::run_deferred(main);
            }
        };
        match msg {
            // 눌러도 본 창의 활성(키보드)을 빼앗지 않는다
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => return LRESULT(1),
            // 제목 줄 없애기: 위쪽 비클라이언트 영역을 클라이언트로 돌린다 (양옆·아래 크기 조절 테두리는 그대로. 본 창과 같다)
            WM_NCCALCSIZE if wp.0 != 0 => {
                let rect: *mut RECT = &raw mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = (*rect).top;
                let r = DefWindowProcW(h, msg, wp, lp);
                (*rect).top = top;
                return r;
            }
            WM_NCHITTEST => {
                let def = DefWindowProcW(h, msg, wp, lp);
                if def.0 as u32 != HTCLIENT {
                    return def;
                }
                if let Some(Some(code)) = with_app(|a| a.quick_nc_hit(lp)) {
                    return LRESULT(code as isize);
                }
                return def;
            }
            // 머리를 두 번 눌러도 최대화하지 않는다
            WM_NCLBUTTONDBLCLK => return LRESULT(0),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(h, &mut ps);
                let painted = with_app(|a| a.paint_quick()).is_some();
                let _ = EndPaint(h, &ps);
                if !painted {
                    SetTimer(Some(h), TIMER_REDRAW, 30, None);
                }
                after();
                return LRESULT(0);
            }
            // '불러오는 중…'을 늦게 띄우거나, 그리지 못했던 것을 다시 그린다
            WM_TIMER => {
                let _ = KillTimer(Some(h), wp.0);
                let _ = InvalidateRect(Some(h), None, false);
                return LRESULT(0);
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEWHEEL => {
                with_app(|a| a.quick_mouse(msg, wp, lp));
                after();
                return LRESULT(0);
            }
            // 진행 막대를 끄는 중에 마우스를 빼앗겼다 (다른 창이 떴다 등)
            WM_CAPTURECHANGED => {
                with_app(|a| a.end_quick_seek());
            }
            // 숨으면(본 창을 내리면 같이 숨는다) 틀던 것을 멈춘다. 숨기는 쪽이 App을 쓰는 중일 수 있어 본 창에 맡긴다
            WM_SHOWWINDOW if wp.0 == 0 && !main.is_invalid() => {
                let _ = PostMessageW(Some(main), crate::WM_APP_MEDIA, WPARAM(0), LPARAM(1));
            }
            WM_DPICHANGED => {
                with_app(|a| a.quick_dpi((wp.0 & 0xFFFF) as f32));
                let rc = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, SWP_NOZORDER | SWP_NOACTIVATE);
                return LRESULT(0);
            }
            WM_GETMINMAXINFO => {
                let mmi = &mut *(lp.0 as *mut MINMAXINFO);
                let s = GetDpiForWindow(h).max(96) as f32 / 96.0;
                mmi.ptMinTrackSize = POINT { x: (MIN_W * s) as i32, y: (MIN_H * s) as i32 };
                return LRESULT(0);
            }
            WM_CLOSE => {
                with_app(|a| a.close_quick());
                after();
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}
