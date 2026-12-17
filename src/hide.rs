//! 숨기기·숨김 풀기 (#191). 항목마다 한 번만 열어 속성과 파일 번호를 읽고 '숨김'만 바꿔 쓴다.
//! 탐색기 속성 창보다 빠르게: 셸을 거치지 않고, 항목마다 셸에 바뀌었다고 알리지도 않는다
//! (폴더를 보고 있는 창은 파일 시스템의 변경 알림으로 스스로 안다).
//! 폴더는 폴더 자신만 바꾼다 (안의 항목은 그대로: 폴더가 숨으면 안의 것도 보이지 않는다)

use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::core::{Error, HSTRING, Result};

/// 파일 번호 (볼륨 번호, 파일 번호): 되돌릴 때 같은 항목인지 본다
pub type FileId = (u32, u64);

const HIDDEN: u32 = FILE_ATTRIBUTE_HIDDEN.0;
const NORMAL: u32 = FILE_ATTRIBUTE_NORMAL.0;

/// attrs에서 '숨김'만 바꾼 값. FILE_ATTRIBUTE_NORMAL은 홀로만 쓰는 값이라, 다른 속성이 생기면 빼고 아무것도 남지 않으면 넣는다
/// (0을 쓰면 '바꾸지 않음'으로 읽힌다). 다른 속성(읽기 전용, 시스템, OneDrive의 고정 …)은 읽은 그대로 돌려준다
pub fn with_hidden(attrs: u32, hide: bool) -> u32 {
    let v = if hide { (attrs & !NORMAL) | HIDDEN } else { attrs & !HIDDEN };
    if v == 0 { NORMAL } else { v }
}

/// 숨김을 바꾼 결과
#[derive(Debug, Default)]
pub struct Outcome {
    /// 실제로 바꾼 항목 (경로, 파일 번호): 되돌리기 기록이 된다
    pub changed: Vec<(String, FileId)>,
    /// 이미 그렇게 돼 있어 그대로 둔 항목 수 (일부만 숨긴 선택에서 숨기기)
    pub already: usize,
    /// 되돌리기: 그사이 없어졌거나, 다른 항목으로 바뀌었거나, 숨김이 다시 바뀌어 건드리지 않은 항목
    pub changed_since: Vec<String>,
    /// 바꾸지 못한 항목 (경로, 까닭)
    pub failed: Vec<(String, Error)>,
}

/// 한 항목의 결과
enum Step {
    Changed(FileId),
    /// 이미 바라는 대로였다
    Already,
    /// 되돌리기: 기록한 파일 번호와 다르다
    Other,
}

/// items의 숨김을 hide로 바꾼다. 항목마다 (경로, 기록한 파일 번호): 번호가 있으면(되돌리기) 그 번호의 항목이고
/// 아직 반대쪽일 때만 바꾼다. 하나 끝날 때마다 step(끝낸 수)
pub fn apply(items: &[(String, Option<FileId>)], hide: bool, step: &mut dyn FnMut(usize)) -> Outcome {
    let mut out = Outcome::default();
    for (k, (path, expect)) in items.iter().enumerate() {
        let undoing = expect.is_some();
        match set_one(path, hide, *expect) {
            Ok(Step::Changed(id)) => out.changed.push((path.clone(), id)),
            // 되돌리는데 이미 원래대로면 그사이 누가 바꾼 것이다: 그대로 두고 알린다
            Ok(Step::Already) if undoing => out.changed_since.push(path.clone()),
            Ok(Step::Already) => out.already += 1,
            Ok(Step::Other) => out.changed_since.push(path.clone()),
            Err(e) if undoing && is_gone(&e) => out.changed_since.push(path.clone()),
            Err(e) => out.failed.push((path.clone(), e)),
        }
        step(k + 1);
    }
    out
}

/// 바꾸지 못한 항목을 알림에 덧붙일 말 (없으면 None). 까닭은 첫 항목의 것 (여럿이 다르면 '등')
pub fn failed_text(failed: &[(String, Error)]) -> Option<String> {
    let (path, e) = failed.first()?;
    let why = sakadu::errtext::win(e);
    let mixed = failed.iter().any(|(_, x)| x.code() != e.code());
    Some(match failed.len() {
        1 => format!("‘{}’ 항목은 바꾸지 못했어요: {why}", crate::util::file_name(path)),
        n if mixed => format!("{}개는 바꾸지 못했어요: {why} 등", crate::util::grouped(n as u64)),
        n => format!("{}개는 바꾸지 못했어요: {why}", crate::util::grouped(n as u64)),
    })
}

/// 경로가 가리키는 항목이 없다는 오류인가
fn is_gone(e: &Error) -> bool {
    e.code() == ERROR_FILE_NOT_FOUND.to_hresult() || e.code() == ERROR_PATH_NOT_FOUND.to_hresult()
}

/// 한 항목: 속성만 읽고 쓸 수 있게 연다 (다른 프로그램이 쓰고 있어도 열린다). 연결(정션 등)은 따라가지 않고 연결 자신을 바꾼다
fn set_one(path: &str, hide: bool, expect: Option<FileId>) -> Result<Step> {
    unsafe {
        let h = CreateFileW(
            &HSTRING::from(path),
            FILE_READ_ATTRIBUTES.0 | FILE_WRITE_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )?;
        let r = set_open(h, hide, expect);
        let _ = CloseHandle(h);
        r
    }
}

fn set_open(h: HANDLE, hide: bool, expect: Option<FileId>) -> Result<Step> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(h, &mut info)? };
    let id = (info.dwVolumeSerialNumber, (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64);
    if expect.is_some_and(|e| e != id) {
        return Ok(Step::Other);
    }
    if (info.dwFileAttributes & HIDDEN != 0) == hide {
        return Ok(Step::Already);
    }
    // 시각은 0이면 바꾸지 않는다: 수정한 날짜가 그대로 남는다
    let basic = FILE_BASIC_INFO { FileAttributes: with_hidden(info.dwFileAttributes, hide), ..Default::default() };
    unsafe { SetFileInformationByHandle(h, FileBasicInfo, &basic as *const FILE_BASIC_INFO as *const _, size_of::<FILE_BASIC_INFO>() as u32)? };
    Ok(Step::Changed(id))
}

/// 경로의 항목이 숨김인가 (없으면 None)
#[cfg(test)]
fn is_hidden(path: &str) -> Option<bool> {
    let a = unsafe { GetFileAttributesW(&HSTRING::from(path)) };
    (a != INVALID_FILE_ATTRIBUTES).then_some(a & HIDDEN != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sakadu-hide-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fresh(paths: &[String]) -> Vec<(String, Option<FileId>)> {
        paths.iter().map(|p| (p.clone(), None)).collect()
    }

    /// NORMAL은 홀로만 쓴다. 다른 속성은 그대로 남는다
    #[test]
    fn only_the_hidden_bit_changes() {
        let ro = FILE_ATTRIBUTE_READONLY.0;
        let arch = FILE_ATTRIBUTE_ARCHIVE.0;
        let dir = FILE_ATTRIBUTE_DIRECTORY.0;
        assert_eq!(with_hidden(NORMAL, true), HIDDEN);
        assert_eq!(with_hidden(HIDDEN, false), NORMAL);
        assert_eq!(with_hidden(arch | ro, true), arch | ro | HIDDEN);
        assert_eq!(with_hidden(arch | ro | HIDDEN, false), arch | ro);
        assert_eq!(with_hidden(dir | HIDDEN, false), dir);
        // 이미 그런 쪽이면 같은 값
        assert_eq!(with_hidden(arch | HIDDEN, true), arch | HIDDEN);
    }

    /// 파일·폴더·읽기 전용 파일을 숨기고 풀면 다른 속성과 수정한 날짜는 그대로다.
    /// 일부만 숨긴 것을 숨기면 아직 안 숨긴 것만 바꾸고, 바꾼 것만 되돌리기 기록이 된다
    #[test]
    fn hides_and_unhides_files_folders_and_read_only_files() {
        let dir = temp("basic");
        let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
        std::fs::write(dir.join("a.txt"), b"a").unwrap();
        std::fs::write(dir.join("b.txt"), b"b").unwrap();
        std::fs::create_dir(dir.join("폴더")).unwrap();
        std::fs::write(dir.join("폴더\\안.txt"), b"in").unwrap();
        std::fs::write(dir.join("ro.txt"), b"ro").unwrap();
        let mut perm = std::fs::metadata(dir.join("ro.txt")).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(dir.join("ro.txt"), perm).unwrap();
        let modified = std::fs::metadata(dir.join("a.txt")).unwrap().modified().unwrap();

        // b.txt는 먼저 숨겨 둔다 (섞인 선택)
        let o = apply(&fresh(&[p("b.txt")]), true, &mut |_| {});
        assert_eq!(o.changed.len(), 1);
        let all = [p("a.txt"), p("b.txt"), p("폴더"), p("ro.txt")];
        let mut steps = Vec::new();
        let o = apply(&fresh(&all), true, &mut |n| steps.push(n));
        assert_eq!(steps, [1, 2, 3, 4]);
        assert_eq!(o.already, 1, "b.txt was hidden already");
        assert!(o.failed.is_empty() && o.changed_since.is_empty(), "{o:?}");
        let changed: Vec<&str> = o.changed.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(changed, [p("a.txt"), p("폴더"), p("ro.txt")]);
        assert!(all.iter().all(|x| is_hidden(x) == Some(true)));
        // 폴더 안의 항목은 그대로, 읽기 전용은 그대로, 수정한 날짜도 그대로
        assert_eq!(is_hidden(&p("폴더\\안.txt")), Some(false));
        assert!(std::fs::metadata(dir.join("ro.txt")).unwrap().permissions().readonly());
        assert!(std::fs::metadata(dir.join("폴더")).unwrap().is_dir());
        assert_eq!(std::fs::metadata(dir.join("a.txt")).unwrap().modified().unwrap(), modified);

        let o = apply(&fresh(&all), false, &mut |_| {});
        assert_eq!(o.changed.len(), 4);
        assert!(all.iter().all(|x| is_hidden(x) == Some(false)));
        assert!(std::fs::metadata(dir.join("ro.txt")).unwrap().permissions().readonly());

        let mut perm = std::fs::metadata(dir.join("ro.txt")).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(dir.join("ro.txt"), perm).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 되돌리기: 기록한 번호의 항목이 아직 바꾼 그대로일 때만 되돌린다.
    /// 없어졌거나, 같은 이름의 다른 파일로 바뀌었거나, 그사이 숨김을 다시 바꾼 항목은 건드리지 않는다
    #[test]
    fn undo_touches_only_items_left_as_they_were() {
        let dir = temp("undo");
        let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
        for n in ["keep.txt", "gone.txt", "swapped.txt", "shown.txt"] {
            std::fs::write(dir.join(n), n).unwrap();
        }
        let names = [p("keep.txt"), p("gone.txt"), p("swapped.txt"), p("shown.txt")];
        let done = apply(&fresh(&names), true, &mut |_| {}).changed;
        assert_eq!(done.len(), 4);

        std::fs::remove_file(dir.join("gone.txt")).unwrap();
        // 같은 이름의 다른 파일 (숨김으로 만들어 숨김 쪽은 같게)
        std::fs::remove_file(dir.join("swapped.txt")).unwrap();
        std::fs::write(dir.join("swapped.txt"), b"other").unwrap();
        apply(&fresh(&[p("swapped.txt")]), true, &mut |_| {});
        // 누가 그사이 숨김을 풀었다
        apply(&fresh(&[p("shown.txt")]), false, &mut |_| {});

        let back: Vec<(String, Option<FileId>)> = done.iter().map(|(p, id)| (p.clone(), Some(*id))).collect();
        let o = apply(&back, false, &mut |_| {});
        let changed: Vec<&str> = o.changed.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(changed, [p("keep.txt")]);
        assert_eq!(o.changed_since, [p("gone.txt"), p("swapped.txt"), p("shown.txt")]);
        assert!(o.failed.is_empty(), "{o:?}");
        assert_eq!(is_hidden(&p("keep.txt")), Some(false));
        assert_eq!(is_hidden(&p("swapped.txt")), Some(true), "a different file with the same name stays hidden");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 바꾸지 못한 항목의 알림 말: 하나면 이름, 여럿이면 개수. 까닭이 여럿이면 '등'
    #[test]
    fn failures_read_as_one_short_note() {
        use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
        let denied = || Error::from(ERROR_ACCESS_DENIED.to_hresult());
        assert_eq!(failed_text(&[]), None);
        assert_eq!(failed_text(&[("C:\\a\\x.txt".into(), denied())]).as_deref(), Some("‘x.txt’ 항목은 바꾸지 못했어요: 권한이 없어요"));
        let two = [("C:\\a\\x.txt".into(), denied()), ("C:\\a\\y.txt".into(), denied())];
        assert_eq!(failed_text(&two).as_deref(), Some("2개는 바꾸지 못했어요: 권한이 없어요"));
        let mixed = [("C:\\a\\x.txt".into(), denied()), ("C:\\a\\y.txt".into(), Error::from(ERROR_SHARING_VIOLATION.to_hresult()))];
        assert_eq!(failed_text(&mixed).as_deref(), Some("2개는 바꾸지 못했어요: 권한이 없어요 등"));
    }

    /// 없는 항목은 숨기기에서는 바꾸지 못한 것으로 센다 (그사이 지워진 파일)
    #[test]
    fn a_missing_item_fails_when_hiding() {
        let dir = temp("missing");
        let o = apply(&fresh(&[dir.join("없음.txt").to_string_lossy().into_owned()]), true, &mut |_| {});
        assert!(o.changed.is_empty() && o.changed_since.is_empty());
        assert_eq!(o.failed.len(), 1);
        assert!(is_gone(&o.failed[0].1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
