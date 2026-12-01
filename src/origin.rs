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
    // 브라우저가 적는 꼴은 "ZoneId=3"이지만, 대소문자·띄어쓰기가 달라도 같은 뜻으로 읽는다
    zone_identifier.lines().filter_map(|l| l.trim().trim_matches('\0').split_once('=')).filter(|(k, _)| k.trim().eq_ignore_ascii_case("zoneid")).any(|(_, z)| z.trim().parse::<u32>().is_ok_and(|n| n >= 3))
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
    let fixed = unsafe { GetDriveTypeW(&root) == DRIVE_FIXED && GetVolumeInformationW(&root, None, None, None, Some(&mut flags), None).is_ok() && flags & FILE_NAMED_STREAMS != 0 };
    // 드라이브 문자만 보면, 고정 디스크 안의 연결(심볼릭 링크·정션·마운트 지점)을 거쳐 USB나 네트워크 공유에 닿는 경로도
    // 고정 디스크로 보인다. 경로의 폴더·파일 가운데 연결이 하나라도 있으면 믿지 않는다 (고정 디스크라 기다리지 않는다)
    fixed && !through_reparse_point(path)
}

/// 경로의 어느 단계(드라이브 뒤의 폴더들과 파일)가 연결(reparse point)인지. 읽지 못한 단계도 연결로 본다
fn through_reparse_point(path: &str) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    let mut at = std::path::PathBuf::from(&path[..3]);
    for part in path[3..].split('\\').filter(|p| !p.is_empty()) {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => {}
            // 아직 없는 파일(지운 직후 등)은 연결이 아니다
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
            _ => return true,
        }
    }
    false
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
        // 대소문자·띄어쓰기가 다른 꼴도 같은 뜻
        assert!(zone_is_internet("[ZoneTransfer]\r\nzoneid = 3\r\n"));
        assert!(!zone_is_internet("[ZoneTransfer]\r\nReferrerUrl=https://x/?ZoneId=3\r\n"));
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

    /// 고정 디스크 안의 연결(정션)을 거친 경로는 믿지 않는다: 연결 너머가 USB나 네트워크일 수 있다
    #[test]
    fn a_path_through_a_junction_is_not_trusted() {
        let base = std::env::temp_dir().join(format!("sakadu-origin-junction-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (real, link) = (base.join("real"), base.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("page.html"), "<p>hi</p>").unwrap();
        let p = |d: &std::path::Path| d.join("page.html").to_string_lossy().into_owned();
        if !on_fixed_disk(&p(&real)) {
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        // 정션은 관리자 권한 없이 만들 수 있다
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&real).output().is_ok_and(|o| o.status.success());
        if made {
            assert!(trusted(&p(&real)));
            assert!(!on_fixed_disk(&p(&link)) && !trusted(&p(&link)), "through the junction");
            let _ = std::fs::remove_dir(&link);
        }
        // 아직 없는 파일은 연결이 아니다
        assert!(!through_reparse_point(&base.join("없음.html").to_string_lossy()));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
