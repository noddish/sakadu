//! Windows 전용 공통 도우미 (Win32 핸들 등). Windows에서만 빌드된다

use windows::Win32::Foundation::{CloseHandle, HANDLE};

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
