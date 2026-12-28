//! 공유 공간(#145)의 공유 폴더를 읽기 전에 확인한다. 디스크(네트워크)를 보므로 창 줄이 아니라 뒷줄에서 부른다.
//!
//! - 그 자리가 연결(정션·심볼릭 링크)이거나 폴더가 아니면 읽지 않는다: 누가 공유 폴더를 다른 곳을 가리키는 연결로 바꿔 두면
//!   구역에 남의 폴더가 보이고, 구역에 놓은 파일이 엉뚱한 곳(다른 서버 포함)으로 간다
//! - 적어 둔 파일 번호와 다른 폴더면(지우고 같은 이름으로 새로 만든 것) 읽지 않는다. 번호로 옮겨 간 곳을 찾으면 그쪽을 알린다
//! - 휴지통 안으로 옮겨진 것은 "옮겨 간 곳"으로 치지 않는다 (지운 것이다)

use sakadu::spaces::{self, FolderId};
use sakadu::util;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT};

#[derive(Debug, Clone, PartialEq)]
pub enum Probe {
    /// 읽어도 된다. 지금의 파일 번호 (기록에 없으면 적어 둔다)
    Ready(FolderId),
    /// 사카두 밖에서 옮겨지거나 이름이 바뀌었다: 지금 경로
    Moved(String),
    /// 그 자리에 없고 옮겨 간 곳도 찾지 못했다 (지워졌거나, 번호로 찾을 수 없는 디스크)
    Missing,
    /// 드라이브나 네트워크 공유에 닿지 않는다 (빼 둔 USB, 꺼진 NAS): 파일은 그대로일 수 있다
    Unreachable,
    /// 그 자리에 다른 것이 있다 (연결, 파일, 번호가 다른 폴더): 읽지 않는다
    Replaced,
}

/// 그 경로가 연결이 아닌 진짜 폴더면 그 파일 번호
pub fn plain_dir(path: &str) -> Option<(u32, u64)> {
    let (attrs, id) = crate::undo::attrs_and_id(path)?;
    (attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0 && attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0).then_some(id)
}

fn in_trash(path: &str) -> bool {
    let p = path.to_lowercase();
    p.contains("\\$recycle.bin\\") || p.contains("\\$extend\\")
}

/// 번호 want인 폴더가 지금 있는 곳 (hint와 다른 경로일 때만)
fn find(hint: &str, want: (u32, u64)) -> Option<String> {
    let at = crate::undo::path_of_file_id(hint, want)?;
    (!in_trash(&at) && !spaces::same_dir(&at, hint) && plain_dir(&at) == Some(want)).then_some(at)
}

/// 공유 폴더 folder(적어 둔 번호 want)를 읽어도 되는지 본다
pub fn probe(folder: &str, want: FolderId) -> Probe {
    if let Some((attrs, id)) = crate::undo::attrs_and_id(folder) {
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 || attrs & FILE_ATTRIBUTE_DIRECTORY.0 == 0 {
            return Probe::Replaced;
        }
        return match want {
            Some(w) if w != id => find(folder, w).map_or(Probe::Replaced, Probe::Moved),
            _ => Probe::Ready(Some(id)),
        };
    }
    let root = &folder[..util::root_len(folder)];
    if root.is_empty() || !crate::shell::is_dir(root) {
        return Probe::Unreachable;
    }
    want.and_then(|w| find(folder, w)).map_or(Probe::Missing, Probe::Moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(p: &std::path::Path) -> String {
        p.to_string_lossy().into_owned()
    }

    /// 그대로 있으면 읽고, 밖에서 이름을 바꾸면 번호로 찾아 새 경로를 알린다. 지우면 없다고 한다
    #[test]
    fn a_folder_is_found_after_an_outside_rename() {
        let d = crate::testutil::fresh_dir("space-probe-move");
        let shared = d.join("공유 - 봄");
        std::fs::create_dir(&shared).unwrap();
        let id = match probe(&s(&shared), None) {
            Probe::Ready(id) => id,
            other => panic!("{other:?}"),
        };
        assert!(id.is_some());
        assert_eq!(probe(&s(&shared), id), Probe::Ready(id));
        let renamed = d.join("봄 자료");
        std::fs::rename(&shared, &renamed).unwrap();
        match probe(&s(&shared), id) {
            // 시험 폴더가 짧은 이름(RUNNER~1)으로 적혀 있어도 같은 폴더인지 실제 경로로 견준다 (번호로 찾은 경로는 긴 이름이다)
            Probe::Moved(at) => assert_eq!(std::fs::canonicalize(&at).unwrap(), std::fs::canonicalize(&renamed).unwrap(), "{at}"),
            other => panic!("{other:?}"),
        }
        // 같은 이름으로 새 폴더를 만들어 두면 그 폴더는 읽지 않고 옮겨 간 진짜 폴더를 알린다
        std::fs::create_dir(&shared).unwrap();
        assert!(matches!(probe(&s(&shared), id), Probe::Moved(_)));
        std::fs::remove_dir(&renamed).unwrap();
        assert_eq!(probe(&s(&shared), id), Probe::Replaced, "a different folder with the same name");
        std::fs::remove_dir(&shared).unwrap();
        assert_eq!(probe(&s(&shared), id), Probe::Missing);
        assert_eq!(probe(&s(&shared), None), Probe::Missing);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 파일이나 연결(정션)이 그 자리에 있으면 읽지 않는다
    #[test]
    fn files_and_junctions_are_refused() {
        let d = crate::testutil::fresh_dir("space-probe-junction");
        let file = d.join("공유 - 파일");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(probe(&s(&file), None), Probe::Replaced);
        let elsewhere = d.join("다른 곳");
        std::fs::create_dir(&elsewhere).unwrap();
        let link = d.join("공유 - 연결");
        // 정션은 관리자 권한 없이 만들 수 있다
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&elsewhere).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        assert_eq!(probe(&s(&link), None), Probe::Replaced);
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 없는 드라이브는 "닿지 않음"이다 (지워졌다고 하지 않는다)
    #[test]
    fn a_missing_drive_is_unreachable() {
        let free = ('D'..='Z').rev().find(|c| !std::path::Path::new(&format!("{c}:\\")).exists()).expect("a free drive letter");
        assert_eq!(probe(&format!("{free}:\\업무\\공유 - x"), Some((1, 2))), Probe::Unreachable);
    }
}
