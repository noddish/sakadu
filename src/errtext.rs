//! 오류를 사용자에게 보일 말로: 운영 체제의 원문("지정된 경로를 찾을 수 없습니다.") 대신 까닭별로 정한 짧은 해요체 글.
//! 모르는 오류는 번호만 붙인다 (문의할 때 알려 줄 수 있게). 무엇을 하다 그랬는지는 부르는 쪽이 앞에 붙인다

/// Windows 오류 번호(GetLastError)의 까닭
pub fn win32(code: u32) -> String {
    let known = match code {
        2 | 3 | 15 => "이 위치를 찾을 수 없어요",
        5 | 1920 | 1921 => "권한이 없어요",
        8 | 14 => "메모리가 모자라요",
        19 => "쓰기가 막혀 있는 곳이에요",
        21 => "드라이브가 준비되지 않았어요. 디스크가 들어 있는지 확인해 주세요",
        23 | 1117 => "디스크에서 읽지 못했어요. 장치에 문제가 있을 수 있어요",
        32 | 33 => "다른 프로그램이 쓰고 있어요",
        39 | 112 => "디스크에 남은 공간이 없어요",
        51 | 53 | 59 | 64 | 67 | 121 | 1203 | 1222 | 1231 | 1232 => "네트워크에서 찾을 수 없어요. 연결과 주소를 확인해 주세요",
        55 | 1167 => "장치가 연결되어 있지 않아요",
        80 | 183 => "같은 이름이 이미 있어요",
        86 | 1326 | 1327 | 1330 | 1331 | 1909 => "로그인 정보가 맞지 않거나 쓸 수 없는 계정이에요",
        123 | 161 => "이름이나 경로가 올바르지 않아요",
        145 => "폴더가 비어 있지 않아요",
        206 => "경로가 너무 길어요",
        1219 => "같은 서버에 다른 계정으로 이미 연결되어 있어요",
        1223 => "취소했어요",
        _ => return format!("문제가 생겼어요 (오류 {code})"),
    };
    known.to_string()
}

/// Windows HRESULT의 까닭. Windows 오류 번호를 싼 것(0x8007xxxx)이면 그 번호로
pub fn hresult(hr: i32) -> String {
    let hr = hr as u32;
    if hr >> 16 == 0x8007 { win32(hr & 0xFFFF) } else { format!("문제가 생겼어요 (오류 {hr:#010x})") }
}

/// Windows API 오류의 까닭 (HRESULT로)
#[cfg(windows)]
pub fn win(e: &windows::core::Error) -> String {
    hresult(e.code().0)
}

/// 파일을 읽고 쓰다 난 오류의 까닭
pub fn io(e: &std::io::Error) -> String {
    #[cfg(windows)]
    if let Some(code) = e.raw_os_error() {
        return win32(code as u32);
    }
    use std::io::ErrorKind::*;
    let known = match e.kind() {
        NotFound => "이 위치를 찾을 수 없어요",
        PermissionDenied => "권한이 없어요",
        AlreadyExists => "같은 이름이 이미 있어요",
        OutOfMemory => "메모리가 모자라요",
        _ => return match e.raw_os_error() {
            Some(code) => format!("문제가 생겼어요 (오류 {code})"),
            None => "문제가 생겼어요".to_string(),
        },
    };
    known.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 흔한 까닭은 정한 글로, 모르는 것은 번호만. 운영 체제의 원문은 섞이지 않는다
    #[test]
    fn causes_read_as_short_polite_lines() {
        assert_eq!(win32(3), "이 위치를 찾을 수 없어요");
        assert_eq!(win32(5), "권한이 없어요");
        assert_eq!(win32(53), win32(67));
        assert_eq!(win32(99999), "문제가 생겼어요 (오류 99999)");
        assert_eq!(hresult(0x80070005u32 as i32), win32(5));
        assert_eq!(hresult(0x80004005u32 as i32), "문제가 생겼어요 (오류 0x80004005)");
        for code in 0..2000 {
            let s = win32(code);
            assert!(s.ends_with("요") || s.ends_with(')'), "{code}: {s}");
        }
    }

    #[test]
    fn io_errors_use_the_same_lines() {
        let e = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(io(&e), win32(2));
        #[cfg(windows)]
        assert_eq!(io(&std::io::Error::from_raw_os_error(32)), "다른 프로그램이 쓰고 있어요");
    }
}
