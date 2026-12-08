//! 사카두 맥 앱(Swift 화면)과 Rust 공용 코드(`sakadu`) 사이의 얇은 C 연결부.
//!
//! 원칙
//! - 화면은 Swift가, 판단과 저장 형식은 Rust가 맡는다. 여기는 둘을 잇기만 하고 규칙을 새로 두지 않는다.
//! - 큰 목록(폴더 항목)은 Rust 메모리에 둔 채로 C 배열을 빌려준다: Swift는 보이는 줄만 읽고, 이름을 복사해 두지 않는다.
//! - Rust가 만든 것은 Rust가 푼다: `*_free` 함수로 돌려받는다. 빌려준 포인터는 그 묶음을 풀기 전까지만 쓴다.
//! - 글자는 모두 UTF-8, 끝에 NUL. 맥 파일 이름은 디스크에 적힌 그대로(NFD일 수 있다) 넘긴다: 경로로 다시 쓰기 때문이다.
//!
//! 머리 파일: `mac-app/Sources/SakaduBridge/include/sakadu_bridge.h` (함수를 더하거나 바꾸면 함께 고친다)

use sakadu::favorites::{self, Favorite, Row};
use sakadu::listing::{self, Entry};
use sakadu::pane::{self, Sort, SortKey};
use sakadu::workspaces;
use std::ffi::{CStr, CString, c_char};
use std::ptr;

/// 항목 표시: 폴더
pub const SAKADU_ENTRY_DIR: u32 = 1;
/// 항목 표시: 숨김 (점으로 시작하거나 Finder 숨김 표시)
pub const SAKADU_ENTRY_HIDDEN: u32 = 2;

/// 폴더 항목 하나 (C 배열의 한 칸)
#[repr(C)]
pub struct SakaduEntry {
    /// 디스크에 적힌 이름 그대로 (묶음을 풀 때까지 유효)
    pub name: *const c_char,
    /// 바이트 (폴더는 0)
    pub size: u64,
    /// 고친 시각, 1970-01-01 UTC부터 초. 모르면 0
    pub modified: i64,
    /// 항목 자체의 파일 번호 (inode). 모르면 0
    pub file_id: u64,
    /// SAKADU_ENTRY_* 비트
    pub flags: u32,
}

/// 한 폴더를 읽은 결과. 정렬은 Rust 규칙(폴더 먼저, 자연 정렬)을 그대로 쓴다
pub struct SakaduListing {
    entries: Vec<(Entry, CString)>,
    view: Vec<SakaduEntry>,
}

impl SakaduListing {
    fn sort(&mut self, sort: Sort) {
        self.entries.sort_by(|a, b| pane::compare(&a.0, &b.0, sort));
        self.view = self.entries.iter().map(|(e, name)| c_entry(e, name)).collect();
    }
}

fn c_entry(e: &Entry, name: &CString) -> SakaduEntry {
    let mut flags = 0;
    if e.is_dir() {
        flags |= SAKADU_ENTRY_DIR;
    }
    if e.is_hidden() {
        flags |= SAKADU_ENTRY_HIDDEN;
    }
    SakaduEntry { name: name.as_ptr(), size: e.size, modified: unix_secs(e.modified), file_id: e.file_id, flags }
}

/// FILETIME(1601년부터 100ns) → 유닉스 초
fn unix_secs(ft: u64) -> i64 {
    if ft == 0 { 0 } else { (ft / 10_000_000) as i64 - 11_644_473_600 }
}

fn sort_of(key: u8, desc: bool) -> Sort {
    Sort { key: SortKey::from_u8(key), desc }
}

/// C 문자열을 빌려 읽는다. null이거나 UTF-8이 아니면 None
///
/// # Safety
/// `s`는 null이거나 NUL로 끝나는 유효한 C 문자열이어야 한다
unsafe fn str_of<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    // SAFETY: 부르는 쪽이 NUL로 끝나는 유효한 문자열을 넘긴다
    unsafe { CStr::from_ptr(s) }.to_str().ok()
}

/// NUL이 든 글자는 NUL 앞까지만 (맥 파일 이름·경로에는 NUL이 없다)
fn c_string(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|e| {
        let end = e.nul_position();
        CString::new(&s[..end]).unwrap_or_default()
    })
}

fn give_string(s: &str) -> *mut c_char {
    c_string(s).into_raw()
}

// ── 판 ─────────────────────────────────────────────────

/// Rust 공용 코드의 판 ("0.13.0"). 앱이 끝날 때까지 유효하다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_core_version() -> *const c_char {
    static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");
    VERSION.as_ptr().cast()
}

/// 이 연결부가 돌려준 글자를 푼다 (null이면 아무것도 하지 않는다)
///
/// # Safety
/// `s`는 이 라이브러리가 돌려준 글자여야 하고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: give_string이 into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { CString::from_raw(s) });
    }
}

// ── 폴더 읽기 ──────────────────────────────────────────

/// 폴더를 읽어 정렬한 묶음. 읽지 못하면 null이고, `error`가 null이 아니면 까닭을 담는다 (sakadu_string_free로 푼다).
/// 오래 걸릴 수 있다 (네트워크 폴더): 메인 줄이 아닌 곳에서 부른다
///
/// # Safety
/// `path`는 NUL로 끝나는 UTF-8 경로, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_list_dir(path: *const c_char, show_hidden: bool, sort_key: u8, sort_desc: bool, error: *mut *mut c_char) -> *mut SakaduListing {
    let fail = |msg: &str| {
        if !error.is_null() {
            // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
            unsafe { *error = give_string(msg) };
        }
        ptr::null_mut()
    };
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return fail("경로가 올바르지 않아요") };
    match listing::list_dir(path) {
        Ok(items) => {
            let entries = items
                .into_iter()
                .filter(|e| show_hidden || !e.is_hidden())
                .map(|e| {
                    let name = c_string(&e.name_string());
                    (e, name)
                })
                .collect();
            let mut l = SakaduListing { entries, view: Vec::new() };
            l.sort(sort_of(sort_key, sort_desc));
            Box::into_raw(Box::new(l))
        }
        Err(e) => fail(&e),
    }
}

/// 묶음을 다시 정렬한다. 앞서 빌린 항목 배열 포인터는 더 쓰지 않는다 (sakadu_listing_entries로 다시 받는다)
///
/// # Safety
/// `l`은 sakadu_list_dir가 돌려준 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_sort(l: *mut SakaduListing, sort_key: u8, sort_desc: bool) {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    if let Some(l) = unsafe { l.as_mut() } {
        l.sort(sort_of(sort_key, sort_desc));
    }
}

/// 항목 수
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_count(l: *const SakaduListing) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.map_or(0, |l| l.view.len())
}

/// 항목 배열 (정렬된 차례). 묶음을 풀거나 다시 정렬할 때까지 유효하다
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_entries(l: *const SakaduListing) -> *const SakaduEntry {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.map_or(ptr::null(), |l| l.view.as_ptr())
}

/// 묶음을 푼다
///
/// # Safety
/// `l`은 null이거나 sakadu_list_dir가 돌려준 묶음이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_free(l: *mut SakaduListing) {
    if !l.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(l) });
    }
}

// ── 줄 묶음 (작업 공간·즐겨찾기) ─────────────────────────

/// 사이드바 같은 곳에 보일 한 줄
#[repr(C)]
pub struct SakaduRow {
    /// 0 항목, 1 묶음 머리(즐겨찾기 그룹)
    pub kind: u32,
    /// 묶음 머리면 접혀 있는지
    pub collapsed: bool,
    pub is_dir: bool,
    /// 보일 이름
    pub name: *const c_char,
    /// 경로 (묶음 머리는 빈 글자)
    pub path: *const c_char,
}

/// 줄 묶음. 줄 안의 글자는 묶음을 풀 때까지 유효하다
pub struct SakaduRows {
    _strings: Vec<CString>,
    rows: Vec<SakaduRow>,
}

#[derive(Default)]
struct RowsBuilder {
    strings: Vec<CString>,
    rows: Vec<SakaduRow>,
}

impl RowsBuilder {
    fn push(&mut self, kind: u32, collapsed: bool, is_dir: bool, name: &str, path: &str) {
        let name = c_string(name);
        let path = c_string(path);
        self.rows.push(SakaduRow { kind, collapsed, is_dir, name: name.as_ptr(), path: path.as_ptr() });
        self.strings.push(name);
        self.strings.push(path);
    }

    fn item(&mut self, f: &Favorite) {
        self.push(0, false, f.is_dir, &f.name, &f.path);
    }

    fn finish(self) -> *mut SakaduRows {
        Box::into_raw(Box::new(SakaduRows { _strings: self.strings, rows: self.rows }))
    }
}

/// 줄 수
///
/// # Safety
/// `r`은 null이거나 풀지 않은 줄 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_rows_count(r: *const SakaduRows) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { r.as_ref() }.map_or(0, |r| r.rows.len())
}

/// 줄 배열
///
/// # Safety
/// `r`은 null이거나 풀지 않은 줄 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_rows_items(r: *const SakaduRows) -> *const SakaduRow {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { r.as_ref() }.map_or(ptr::null(), |r| r.rows.as_ptr())
}

/// 줄 묶음을 푼다
///
/// # Safety
/// `r`은 null이거나 이 라이브러리가 돌려준 줄 묶음이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_rows_free(r: *mut SakaduRows) {
    if !r.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(r) });
    }
}

// ── 즐겨찾기 ───────────────────────────────────────────

/// 즐겨찾기 (어느 작업 공간에서나 보이는 것). 사이드바에 보일 차례대로: 그룹 없는 항목, 그다음 그룹 머리와 (펼친 그룹이면) 그 안 항목.
/// 설정 폴더(~/Library/Application Support/Sakadu/favorites.txt)를 읽는다. 없으면 빈 묶음
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_favorites_load() -> *mut SakaduRows {
    let favs = favorites::load();
    let mut b = RowsBuilder::default();
    for row in favs.rows() {
        match row {
            Row::Group(g) => {
                let group = &favs.groups[g];
                b.push(1, group.collapsed, false, &group.name, "");
            }
            Row::Item { group: None, index } => b.item(&favs.items[index]),
            Row::Item { group: Some(g), index } => b.item(&favs.groups[g].items[index]),
        }
    }
    b.finish()
}

// ── 작업 공간 ──────────────────────────────────────────

/// 작업 공간 목록 (workspaces.txt). 지금 작업 공간 번호는 sakadu_workspaces_current
pub struct SakaduWorkspaces {
    list: workspaces::Workspaces,
    names: Vec<CString>,
    colors: Vec<CString>,
}

/// 작업 공간을 읽는다 (~/Library/Application Support/Sakadu/workspaces.txt). 없으면 빈 목록
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_workspaces_load() -> *mut SakaduWorkspaces {
    let list = workspaces::load();
    let names = list.list.iter().map(|w| c_string(&w.name)).collect();
    let colors = list.list.iter().map(|w| c_string(&w.color)).collect();
    Box::into_raw(Box::new(SakaduWorkspaces { list, names, colors }))
}

/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_count(w: *const SakaduWorkspaces) -> usize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.map_or(0, |w| w.list.list.len())
}

/// 지금 작업 공간 번호. 목록이 비었으면 -1
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_current(w: *const SakaduWorkspaces) -> isize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.list.current).map_or(-1, |c| c as isize)
}

/// i번 작업 공간 이름. 목록을 풀 때까지 유효하다 (없는 번호면 null)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_name(w: *const SakaduWorkspaces, i: usize) -> *const c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.names.get(i)).map_or(ptr::null(), |s| s.as_ptr())
}

/// i번 작업 공간 색 이름 ("blue"·"purple"·…, 빈 글자면 강조 색을 따른다)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_color(w: *const SakaduWorkspaces, i: usize) -> *const c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.colors.get(i)).map_or(ptr::null(), |s| s.as_ptr())
}

/// i번 작업 공간에 고정한 폴더·파일 (사이드바 맨 위 구역). 없는 번호면 빈 묶음
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_pins(w: *const SakaduWorkspaces, i: usize) -> *mut SakaduRows {
    let mut b = RowsBuilder::default();
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    if let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) {
        for f in &ws.pins {
            b.item(f);
        }
    }
    b.finish()
}

/// i번 작업 공간의 지금 칸에 열려 있던 탭들 (경로, 시작 화면은 "::start", 내 PC는 "::computer").
/// `active`가 null이 아니면 그 칸의 지금 탭 번호를 담는다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `active`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_tabs(w: *const SakaduWorkspaces, i: usize, active: *mut usize) -> *mut SakaduRows {
    let mut b = RowsBuilder::default();
    let mut current = 0;
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    if let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) {
        let s = &ws.state;
        if let Some(p) = s.panes.get(s.active).or_else(|| s.panes.first()) {
            for t in &p.tabs {
                b.push(0, false, true, t, t);
            }
            current = p.active.min(p.tabs.len().saturating_sub(1));
        }
    }
    if !active.is_null() {
        // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
        unsafe { *active = current };
    }
    b.finish()
}

/// 작업 공간 목록을 푼다
///
/// # Safety
/// `w`는 null이거나 sakadu_workspaces_load가 돌려준 목록이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_free(w: *mut SakaduWorkspaces) {
    if !w.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(w) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_sorted_with_dirs_first() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b-folder")).unwrap();
        for name in ["file10.txt", "file2.txt", ".hidden"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let path = c_string(dir.to_str().unwrap());
        // SAFETY: 시험에서 만든 유효한 경로와 묶음
        unsafe {
            let l = sakadu_list_dir(path.as_ptr(), false, 0, false, ptr::null_mut());
            assert!(!l.is_null());
            let n = sakadu_listing_count(l);
            let items = std::slice::from_raw_parts(sakadu_listing_entries(l), n);
            let names: Vec<&str> = items.iter().map(|e| CStr::from_ptr(e.name).to_str().unwrap()).collect();
            assert_eq!(names, ["b-folder", "file2.txt", "file10.txt"]);
            assert_eq!(items[0].flags & SAKADU_ENTRY_DIR, SAKADU_ENTRY_DIR);
            assert!(items[1].modified > 1_600_000_000);

            sakadu_listing_sort(l, 0, true);
            let items = std::slice::from_raw_parts(sakadu_listing_entries(l), n);
            assert_eq!(CStr::from_ptr(items[1].name).to_str().unwrap(), "file10.txt");
            sakadu_listing_free(l);

            let l = sakadu_list_dir(path.as_ptr(), true, 0, false, ptr::null_mut());
            assert_eq!(sakadu_listing_count(l), 4);
            sakadu_listing_free(l);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_folder_reports_error() {
        let path = c_string("/no/such/folder/sakadu");
        let mut err: *mut c_char = ptr::null_mut();
        // SAFETY: 시험에서 만든 유효한 경로와 포인터
        unsafe {
            let l = sakadu_list_dir(path.as_ptr(), false, 0, false, &mut err);
            assert!(l.is_null());
            assert!(!err.is_null());
            sakadu_string_free(err);
        }
    }
}
