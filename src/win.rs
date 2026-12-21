//! Windows 전용 공통 도우미 (Win32 핸들 등). Windows에서만 빌드된다

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, FILE_ACCESS_RIGHTS};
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

/// 항목 자체의 속성·권한을 다룬다. 폴더도 열고, 연결(정션 등)은 따라가지 않는다.
/// 필요한 권한만 요청하며 다른 프로그램의 읽기·쓰기·삭제를 막지 않는다
pub fn open_entry(path: &str, access: FILE_ACCESS_RIGHTS) -> windows::core::Result<OwnedHandle> {
    use windows::Win32::Storage::FileSystem::*;
    unsafe {
        CreateFileW(
            &windows::core::HSTRING::from(path),
            access.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
        .map(OwnedHandle)
    }
}

/// 이미 연 항목에서 읽는다. 숨기기에서는 같은 핸들로 번호를 확인하고 속성을 바꿔야 한다
pub fn entry_info(entry: &OwnedHandle) -> windows::core::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { windows::Win32::Storage::FileSystem::GetFileInformationByHandle(entry.0, &mut info)? };
    Ok(info)
}

/// (볼륨 번호, 파일 번호). 같은 볼륨 안에서 이름이나 위치가 바뀌어도 같다
pub type FileId = (u32, u64);

pub fn id_of(info: &BY_HANDLE_FILE_INFORMATION) -> FileId {
    (info.dwVolumeSerialNumber, (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64)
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

/// 이 스레드가 디스크·CPU를 뒤로 양보하게 한다 (THREAD_MODE_BACKGROUND_BEGIN: 디스크 우선순위 '매우 낮음'). 버릴 때 되돌린다.
/// 검색 색인 만들기·검색 폴더 훑기처럼 기다리는 사람이 없는 긴 읽기에 쓴다: 외장 하드처럼 느린 디스크에서
/// 이 읽기가 사용자가 여는 폴더·파일과 디스크를 나눠 써 전체가 굼떴다 (#189).
/// 잠금을 쥔 채로는 쓰지 않는다 (낮은 우선순위로 오래 쥐면 그 잠금을 기다리는 쪽이 같이 늦는다)
pub struct BackgroundIo(bool);

impl BackgroundIo {
    pub fn begin() -> BackgroundIo {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        BackgroundIo(unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) }.is_ok())
    }
}

impl Drop for BackgroundIo {
    fn drop(&mut self) {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_END};
        if self.0 {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
            }
        }
    }
}
