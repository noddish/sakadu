//! Windows 전용 공통 도우미 (Win32 핸들 등). Windows에서만 빌드된다

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::UI::WindowsAndMessaging::{WNDCLASS_STYLES, WNDPROC};
use windows::core::PCWSTR;

/// 버릴 때 CloseHandle로 닫는 핸들 (토큰·통로·작업 개체·프로세스·볼륨 등)
pub struct OwnedHandle(pub HANDLE);

// 핸들은 어느 스레드에서 쓰고 닫아도 된다
unsafe impl Send for OwnedHandle {}
unsafe impl Sync for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// 그 모니터의 작업 영역 (픽셀, 작업 표시줄을 뺀 자리). 모니터가 없거나 읽지 못하면 None
pub fn work_area(mon: windows::Win32::Graphics::Gdi::HMONITOR) -> Option<windows::Win32::Foundation::RECT> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    if mon.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(mon, &mut info) }.as_bool().then_some(info.rcWork)
}

/// 창의 DWM 속성 하나를 바꾼다 (어두운 제목 줄, 둥근 모서리, 테두리 색 등). 값의 크기는 T에서 센다. 실패는 무시한다
pub fn dwm_set<T>(hwnd: HWND, attr: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE, value: &T) {
    unsafe {
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(hwnd, attr, value as *const T as *const core::ffi::c_void, size_of::<T>() as u32);
    }
}

/// Windows 11에서 창 모서리를 둥글게 (Windows 10은 그대로 네모)
pub fn round_corners(hwnd: HWND) {
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    dwm_set(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND);
}

/// 화살표 커서를 쓰는 창 클래스를 등록한다. 실패하면 false
pub fn register_class(name: PCWSTR, proc: WNDPROC, style: WNDCLASS_STYLES) -> bool {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{IDC_ARROW, LoadCursorW, RegisterClassExW, WNDCLASSEXW};
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return false };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style,
            lpfnWndProc: proc,
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassExW(&wc) != 0
    }
}

/// 다른 창(미리 보기 처리기 등)을 붙일 빈 자식 창. 만들지 못하면 빈 핸들
pub fn create_host(parent: HWND) -> HWND {
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS};
    unsafe { CreateWindowExW(WINDOW_EX_STYLE::default(), windows::core::w!("STATIC"), PCWSTR::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 0, 0, Some(parent), None, None, None) }.unwrap_or_default()
}

/// GetDriveTypeW의 고정 디스크
pub const DRIVE_FIXED: u32 = 3;

/// 드라이브 뿌리("C:\")의 파일 시스템 이름 ("NTFS" 등). 읽지 못하면 None
pub fn fs_name(root: &windows::core::HSTRING) -> Option<String> {
    let mut fs = [0u16; 32];
    unsafe { windows::Win32::Storage::FileSystem::GetVolumeInformationW(root, None, None, None, None, Some(&mut fs)) }.ok()?;
    Some(crate::util::from_wide(&fs))
}

/// 마우스 메시지의 LPARAM에 든 좌표 (음수일 수 있다: 여러 모니터, 창 밖으로 끌 때)
pub fn point_of(lp: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::POINT {
    windows::Win32::Foundation::POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 }
}

/// 마우스가 창을 떠날 때 알림을 받게 한다 (flags: TME_LEAVE, 테두리 영역이면 TME_LEAVE | TME_NONCLIENT). 걸었으면 true
pub fn track_leave(hwnd: HWND, flags: windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT_FLAGS) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{TRACKMOUSEEVENT, TrackMouseEvent};
    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe { TrackMouseEvent(&mut tme) }.is_ok()
}
