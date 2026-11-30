//! 파일이 어디서 왔는지: 인터넷에서 받은 표시(Mark of the Web)와, 이 PC의 고정 디스크에 있는지.
//! 미리 보기가 파일을 대신 열어 주는 일(html을 Edge로 그리기, 미리 보기 처리기, 바로 가기 대상 읽기)을 믿어도 되는지 가린다.
//! 바깥 서버 경로를 숨긴 파일은 열기만 해도 Windows 로그인 정보(NTLM 해시)가 그 서버로 갈 수 있어서다

use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
use windows::core::HSTRING;

const DRIVE_FIXED: u32 = 3;
/// 볼륨이 이름 붙은 스트림을 지원한다 (인터넷 표시를 붙일 수 있다)
const FILE_NAMED_STREAMS: u32 = 0x0004_0000;

/// Zone.Identifier 내용이 인터넷(3)·제한된 사이트(4) 영역인지
fn zone_is_internet(zone_identifier: &str) -> bool {
    zone_identifier.lines().filter_map(|l| l.trim().trim_matches('\0').strip_prefix("ZoneId=")).any(|z| z.trim().parse::<u32>().is_ok_and(|n| n >= 3))
}

/// Zone.Identifier는 보통 ANSI지만 UTF-16으로 적힌 것도 읽는다
fn zone_text(b: &[u8]) -> String {
    let utf16 = b.starts_with(&[0xFF, 0xFE]) || (b.len() >= 4 && b[1] == 0 && b[3] == 0);
    if utf16 {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units).trim_start_matches('\u{FEFF}').to_string()
    } else {
        String::from_utf8_lossy(b).into_owned()
    }
}

/// 인터넷에서 받은 파일인지 (Mark of the Web). 탐색기는 2025년 10월 보안 업데이트부터 이런 파일의 미리 보기를 막는다.
/// 표시를 읽지 못한 파일(스트림이 없는 NAS·USB 등)은 받은 파일로 보지 않는다: 미리 보기 처리기는 그런 곳의 문서도 탐색기처럼 보여 준다
pub fn from_internet(path: &str) -> bool {
    std::fs::read(format!("{path}:Zone.Identifier")).is_ok_and(|b| zone_is_internet(&zone_text(&b)))
}

/// 이 PC의 고정 디스크에 있고, 그 볼륨이 인터넷 표시를 붙일 수 있는지 (네트워크 경로·연결한 드라이브·USB·FAT은 아니다).
/// 드라이브 문자만 보므로 네트워크를 기다리지 않는다
pub fn on_fixed_disk(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return false;
    }
    let root = HSTRING::from(&path[..3]);
    let mut flags = 0u32;
    unsafe { GetDriveTypeW(&root) == DRIVE_FIXED && GetVolumeInformationW(&root, None, None, None, Some(&mut flags), None).is_ok() && flags & FILE_NAMED_STREAMS != 0 }
}

/// 사카두가 대신 열어도 되는 파일인지: 고정 디스크에 있고 인터넷에서 받은 표시가 없다.
/// 표시가 없는 것이 아니라 읽지 못한 것이면 믿지 않는다
pub fn trusted(path: &str) -> bool {
    if !on_fixed_disk(path) {
        return false;
    }
    match std::fs::read(format!("{path}:Zone.Identifier")) {
        Ok(b) => !zone_is_internet(&zone_text(&b)),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_of_the_web_zones() {
        assert!(zone_is_internet("[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://example.com/\r\n"));
        assert!(zone_is_internet("[ZoneTransfer]\nZoneId=4\n"));
        assert!(!zone_is_internet("[ZoneTransfer]\r\nZoneId=2\r\n"));
        assert!(!zone_is_internet("[ZoneTransfer]\r\nZoneId=1\r\n"));
        assert!(!zone_is_internet(""));
        assert!(!from_internet("C:\\__sakadu_no_such_file__.pdf"));
    }

    /// UTF-16으로 적힌 표시도 읽는다 (BOM이 있든 없든)
    #[test]
    fn reads_a_utf16_mark() {
        let wide = |s: &str, bom: bool| -> Vec<u8> {
            let mut b: Vec<u8> = if bom { vec![0xFF, 0xFE] } else { Vec::new() };
            b.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
            b
        };
        assert!(zone_is_internet(&zone_text(&wide("[ZoneTransfer]\r\nZoneId=3\r\n", true))));
        assert!(zone_is_internet(&zone_text(&wide("[ZoneTransfer]\r\nZoneId=3\r\n", false))));
        assert!(!zone_is_internet(&zone_text(&wide("[ZoneTransfer]\r\nZoneId=2\r\n", true))));
        assert!(zone_is_internet(&zone_text(b"[ZoneTransfer]\r\nZoneId=3\r\n")));
    }

    /// 네트워크 경로와 드라이브 문자가 없는 경로는 고정 디스크가 아니다 (네트워크에 묻지 않고 글자만으로 가린다)
    #[test]
    fn only_drive_letter_paths_can_be_fixed() {
        assert!(!on_fixed_disk("\\\\server\\share\\a.html"));
        assert!(!on_fixed_disk("\\\\?\\UNC\\server\\share\\a.html"));
        assert!(!on_fixed_disk("a.html"));
        assert!(!on_fixed_disk("C:a.html"));
        assert!(!on_fixed_disk(""));
        assert!(!trusted("\\\\server\\share\\a.html"));
    }

    /// 고정 디스크의 파일은 표시가 없으면 믿고, 인터넷 표시가 붙으면 믿지 않는다
    #[test]
    fn a_marked_file_on_a_fixed_disk_is_not_trusted() {
        let f = std::env::temp_dir().join(format!("sakadu-origin-{}.html", std::process::id()));
        std::fs::write(&f, "<p>hi</p>").unwrap();
        let p = f.to_string_lossy().into_owned();
        // 임시 폴더가 고정 NTFS 디스크가 아닌 PC에서는 가릴 것이 없다
        if on_fixed_disk(&p) {
            assert!(trusted(&p));
            std::fs::write(format!("{p}:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
            assert!(!trusted(&p) && from_internet(&p));
        }
        std::fs::remove_file(f).unwrap();
    }
}
