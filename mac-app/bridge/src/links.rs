//! 맥 Link. 연결과 저장 형식은 공용 Spaces가 맡고 여기서는 폴더를 확인하고 만든다.

use super::{c_string, give_string, str_of, texts};
use sakadu::spaces::{FolderId, MAX_MEMBERS, Marks, NewSpace, Problem, Space, Spaces};
use sakadu::ui::link_board::{self, Drop};
use sakadu::ui::link_menu::{self, LinkLine, ScopeLine};
use sakadu::{errtext, util};
use std::ffi::{CString, c_char};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::ptr;
use std::sync::{LazyLock, Mutex, MutexGuard};

pub(super) mod scopes;

// 두 창이 동시에 읽고 덮어써서 한쪽의 연결이 사라지지 않게 한다. 둘 다 잡을 때는 EDIT 다음에 MARKS.
static EDIT: Mutex<()> = Mutex::new(());

// 연결할 폴더로 표시한 폴더 (Windows처럼 앱이 켜져 있는 동안만. 모든 창이 함께 쓴다). 실제 경로로 적는다.
// 메뉴를 띄우는 화면 줄도 잡으므로, 잡은 채로 디스크에 묻지 않는다 (실제 경로는 잡기 전에 구한다).
static MARKS: LazyLock<Mutex<Marks>> = LazyLock::new(|| Mutex::new(Marks::default()));

fn marks() -> MutexGuard<'static, Marks> {
    lock(&MARKS)
}

fn lock(marks: &Mutex<Marks>) -> MutexGuard<'_, Marks> {
    marks.lock().unwrap_or_else(|e| e.into_inner())
}

// spaces.prev.txt는 저장할 때마다 바뀐다. 맥 앱이 처음 고치기 전의 파일은 따로 남긴다.
fn save(spaces: &Spaces) -> std::io::Result<()> {
    let path = util::config_file("spaces.txt").ok_or_else(|| std::io::Error::other("설정 폴더를 찾지 못했어요"))?;
    after_backup(&path, || spaces.save())
}

fn after_backup(path: &std::path::Path, write: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    if !util::keep_first(path, "before-mac-app") {
        return Err(std::io::Error::other("전에 쓰던 함께 보는 파일의 사본을 남기지 못했어요"));
    }
    write()
}

fn folder_id(path: &str) -> FolderId {
    if !path.starts_with('/') {
        return None;
    }
    let m = fs::symlink_metadata(path).ok()?;
    m.is_dir().then(|| (m.dev() as u32, m.ino()))
}

// 메뉴를 띄운 사이 앞의 Link가 지워져도 다른 연결을 끊지 않도록 줄 번호를 쓰지 않는다.
fn key(s: &Space) -> String {
    format!("{:?}:{}", s.folder_id, s.folder)
}

fn available(s: &Space) -> bool {
    s.folder_id.is_some() && s.folder_id == folder_id(&s.folder)
}

// 실제 상위 폴더를 기준으로 중첩을 검사한다. 파일 형식에서 원래 이름이 사라지는 경로는 받지 않는다.
fn directory(path: &str) -> Result<String, String> {
    if folder_id(path).is_none() {
        return Err("실제 폴더를 골라 주세요".into());
    }
    let path = fs::canonicalize(path).map_err(|e| errtext::io(&e))?;
    let path = path.to_str().filter(|p| !p.chars().any(char::is_control) && util::normalize(p) == *p);
    path.map(String::from).ok_or_else(|| "링크에 기록할 수 없는 폴더 이름이에요".into())
}

/// 파일 작업이 끝난 뒤에는 원래 폴더가 없다. 그 위까지만 실제 경로로 풀고 마지막 이름은 그대로 둔다.
fn follow_one(spaces: &mut Spaces, from: &str, to: &str) -> bool {
    let (Some(parent), Ok(to)) = (util::parent(from), directory(to)) else { return false };
    let Ok(parent) = fs::canonicalize(parent) else { return false };
    let Some(parent) = parent.to_str() else { return false };
    let source = util::join(parent, util::file_name(from));
    let old: Vec<_> = spaces.list().iter().map(|s| s.folder.clone()).collect();
    let changed = spaces.moved_with(|path| {
        // 같은 이름이나 그 아래만 바꾼다. /A, /a, /Ab는 서로 다른 폴더일 수 있다.
        // 한글 자모는 견줄 때만 합치고 하위 폴더의 실제 이름은 그대로 둔다.
        let mut parts = path.split('/');
        if !source.split('/').all(|s| parts.next().is_some_and(|p| p == s || sakadu::hangul::compose(p) == sakadu::hangul::compose(s))) {
            return false;
        }
        let target = parts.fold(to.clone(), |dir, name| util::join(&dir, name));
        let Ok(next) = directory(&target) else { return false };
        if *path == next || sakadu::hangul::compose(&next) != sakadu::hangul::compose(&target) {
            return false;
        }
        *path = next;
        true
    });
    for (i, before) in old.iter().enumerate() {
        let s = &spaces.list()[i];
        if s.folder == *before {
            continue;
        }
        // 같은 디스크에서 이름만 바꾸면 파일 번호가 같다. 다른 디스크로 실제 옮겼을 때만 새 번호를 믿는다.
        if let (Some((device, _)), Some(now)) = (s.folder_id, folder_id(&s.folder))
            && device != now.0
            && folder_id(parent).is_some_and(|id| id.0 == device)
            && folder_id(&to).is_some_and(|id| id.0 == now.0)
        {
            spaces.set_folder_id(i, Some(now));
            scopes::renumber(spaces, i);
        }
    }
    changed
}

/// 옮기기 전 경로를 위 폴더만 실제 경로로 푼다 (원래 폴더는 이미 없다). 풀지 못하면 그대로
fn real_source(from: &str) -> String {
    let parent = util::parent(from).and_then(|p| fs::canonicalize(p).ok());
    match parent.as_ref().and_then(|p| p.to_str()) {
        Some(parent) => util::join(parent, util::file_name(from)),
        None => from.to_string(),
    }
}

pub(super) fn follow(moved: &[(String, String)]) -> std::io::Result<bool> {
    if moved.is_empty() {
        return Ok(false);
    }
    let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
    {
        // 표시한 폴더도 옮긴 곳을 따라간다 (옮긴 곳의 실제 경로로)
        // 표시는 실제 경로로 적었다: 옮기기 전 경로도 위 폴더를 실제 경로로 풀고 마지막 이름은 그대로 둔다 (follow_one과 같다)
        let real: Vec<_> = moved.iter().map(|(from, to)| (real_source(from), directory(to).unwrap_or_else(|_| to.clone()))).collect();
        let mut marks = marks();
        for (from, to) in real {
            marks.moved(&from, &to);
        }
    }
    let mut spaces = Spaces::load();
    if spaces.is_empty() {
        return Ok(false);
    }
    let mut changed = false;
    for (from, to) in moved {
        changed |= follow_one(&mut spaces, from, to);
    }
    if changed {
        // 옮긴 곳이 다른 Link나 구성 폴더와 겹치면 다시 읽을 때 기록이 빠질 수 있다.
        if !spaces.reads_back() {
            return Err(std::io::Error::other("옮긴 곳이 다른 링크와 겹쳐요"));
        }
        save(&spaces)?;
    }
    Ok(changed)
}

/// 고른 자리 parent에 만든다. 만든 폴더
fn create(spaces: Spaces, name: &str, parent: &str, members: &[String], save: impl FnOnce(&Spaces) -> std::io::Result<()>) -> Result<String, String> {
    let parent = directory(parent)?;
    let dirs = directories(members)?;
    let plan = spaces.plan_picked(&dirs, name, &parent, |p| fs::symlink_metadata(p).is_ok()).map_err(|p| p.text())?;
    distinct(&plan, &dirs)?;
    fs::create_dir(&plan.folder).map_err(|e| format!("링크 폴더를 만들지 못했어요: {}", errtext::io(&e)))?;
    record(spaces, plan, save)
}

/// 같은 이름으로 인식되는 폴더가 있어 하나로 합쳐졌으면 만들지 않는다
fn distinct(plan: &NewSpace, dirs: &[String]) -> Result<(), String> {
    if plan.members.len() == dirs.len() { Ok(()) } else { Err("같은 이름으로 인식되는 폴더가 있어요".into()) }
}

/// 방금 만든 Link 폴더를 기록에 넣고 저장한다. 저장하지 못하면 빈 폴더를 되돌린다. 만든 폴더
fn record(mut spaces: Spaces, plan: NewSpace, save: impl FnOnce(&Spaces) -> std::io::Result<()>) -> Result<String, String> {
    let folder = plan.folder.clone();
    let id = folder_id(&folder).ok_or("새 링크 폴더를 확인하지 못했어요")?;
    spaces.add(plan, Some(id));
    if let Err(e) = save(&spaces) {
        // 방금 만든 폴더가 그대로 있고 비어 있을 때만 되돌린다.
        if folder_id(&folder) == Some(id) {
            let _ = fs::remove_dir(&folder);
        }
        return Err(format!("링크를 저장하지 못했어요: {}", errtext::io(&e)));
    }
    Ok(folder)
}

/// 만들지 못한 까닭
#[derive(Debug, PartialEq)]
enum NotMade {
    /// 모아 두는 폴더를 쓸 수 없다: 둘 곳을 골라야 한다
    PickPlace,
    Told(String),
}

/// 모아 두는 폴더 home(홈 폴더의 LINK. 없으면 만든다)에 다음 번호로 만든다 (Windows의 C:\LINK와 같은 규칙: Spaces::plan_home).
/// home 자리에 파일이나 다른 곳을 가리키는 링크가 있거나, 만들 수 없거나, home이나 그 위가 묶여 있으면 PickPlace
fn create_home(spaces: Spaces, name: &str, home: &str, members: &[String], save: impl FnOnce(&Spaces) -> std::io::Result<()>) -> Result<String, NotMade> {
    let dirs = directories(members).map_err(NotMade::Told)?;
    // 홈 폴더가 다른 디스크로 이어져 있을 수 있다: 기록에는 실제 경로를 적는다
    let home = util::parent(home).and_then(|up| directory(&up).ok()).map(|up| util::join(&up, util::file_name(home))).ok_or(NotMade::PickPlace)?;
    let plan = spaces.plan_home(&dirs, name, &home, |p| fs::symlink_metadata(p).is_ok()).map_err(|p| match p {
        Problem::PickPlace => NotMade::PickPlace,
        p => NotMade::Told(p.text()),
    })?;
    distinct(&plan, &dirs).map_err(NotMade::Told)?;
    let _ = fs::create_dir(&home);
    if folder_id(&home).is_none() {
        return Err(NotMade::PickPlace);
    }
    // 처음 쓸 때(비어 있을 때)만 숨긴다: 사용자가 풀어 두었으면 다시 숨기지 않는다
    let first = fs::read_dir(&home).is_ok_and(|mut items| items.next().is_none());
    if fs::create_dir(&plan.folder).is_err() {
        return Err(NotMade::PickPlace);
    }
    if first {
        #[cfg(target_os = "macos")]
        let _ = sakadu::fileops::set_finder_hidden(&home, true);
    }
    record(spaces, plan, save).map_err(NotMade::Told)
}

fn remove(spaces: &mut Spaces, id: &str) -> Result<(), String> {
    let i = spaces.list().iter().position(|s| key(s) == id).ok_or("링크가 바뀌었어요 · 다시 골라 주세요")?;
    spaces.remove(i);
    Ok(())
}

/// 메뉴의 대상 폴더를 실제 경로로. 하나라도 안 되면 그 까닭
fn directories(targets: &[String]) -> Result<Vec<String>, String> {
    let dirs = targets.iter().map(|p| directory(p)).collect::<Result<Vec<_>, _>>()?;
    if dirs.iter().any(|p| p == "/") {
        return Err("디스크 전체는 연결할 수 없어요".into());
    }
    Ok(dirs)
}

/// 표시하거나(on) 푼다. 알림 글
fn mark(marks: &Mutex<Marks>, spaces: &Spaces, targets: &[String], on: bool) -> Result<String, String> {
    if on {
        let dirs = directories(targets)?;
        return link_menu::mark_all(&mut lock(marks), &dirs, spaces).map_err(|p| p.text());
    }
    // 메뉴는 고른 경로 그대로 보았다: 그 경로와 실제 경로 모두 푼다
    let real: Vec<String> = targets.iter().filter_map(|t| directory(t).ok()).collect();
    let mut marks = lock(marks);
    for t in targets.iter().chain(&real) {
        marks.unmark(t);
    }
    Ok(link_menu::unmarked_note(marks.len()))
}

/// 대상 폴더를 id의 Link에 더한다 (모두 되거나 하나도 안 된다). 더했으면 저장하고 표시를 푼다. 알림 글
fn add(spaces: &mut Spaces, marks: &Mutex<Marks>, id: &str, targets: &[String], save: impl FnOnce(&Spaces) -> std::io::Result<()>) -> Result<String, String> {
    let k = spaces.list().iter().position(|s| key(s) == id).ok_or("링크가 바뀌었어요 · 다시 골라 주세요")?;
    let name = spaces.list()[k].name.clone();
    let dirs = directories(targets)?;
    let before = spaces.clone();
    let added = link_menu::add_all(spaces, k, &dirs).map_err(|p| p.text())?;
    if added > 0 {
        if let Err(e) = save(spaces) {
            // 저장하지 못하면 기록도 그대로 (Windows add_to_space와 같다)
            *spaces = before;
            return Err(format!("링크를 저장하지 못했어요: {}", errtext::io(&e)));
        }
        let mut marks = lock(marks);
        for d in &dirs {
            marks.unmark(d);
        }
    }
    let more = if added > 0 { link_menu::joined_note(&spaces.list()[k]) } else { "" };
    Ok(format!("{}{more}", link_menu::added_note(&name, added)))
}

/// id의 Link 이름을 바꾼다 (기록의 이름만. Link 폴더 이름은 그대로). 알림 글
fn rename(spaces: &mut Spaces, id: &str, name: &str) -> Result<String, String> {
    let k = spaces.list().iter().position(|s| key(s) == id).ok_or("링크가 바뀌었어요 · 다시 골라 주세요")?;
    spaces.rename(k, name).map_err(|p| p.text())?;
    Ok(format!("이름을 바꿨어요 · {}", spaces.list()[k].name))
}

/// id의 Link에서 구성 폴더 하나를 뺀다 (마지막 하나는 빼지 않는다). 알림 글
fn remove_member(spaces: &mut Spaces, id: &str, member: &str) -> Result<String, String> {
    let k = spaces.list().iter().position(|s| key(s) == id).ok_or("링크가 바뀌었어요 · 다시 골라 주세요")?;
    if spaces.list()[k].members.len() <= 1 {
        return Err("마지막 폴더는 뺄 수 없어요 · ‘링크 끊기’로 끊어요".into());
    }
    if !spaces.list()[k].members.iter().any(|m| m == member) || !spaces.remove_member(k, member) {
        return Err("링크가 바뀌었어요 · 다시 골라 주세요".into());
    }
    Ok(format!("뺐어요: {member}"))
}

/// 고치는 일 하나: 잠그고 읽어 고친 뒤 저장한다
fn edit_saved(change: impl FnOnce(&mut Spaces) -> Result<String, String>) -> Result<String, String> {
    let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
    let mut spaces = Spaces::load();
    let note = change(&mut spaces)?;
    save(&spaces).map_err(|e| format!("링크를 저장하지 못했어요: {}", errtext::io(&e)))?;
    Ok(note)
}

/// # Safety
/// id와 name은 NUL로 끝나는 글자. error는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_rename(id: *const c_char, name: *const c_char, error: *mut *mut c_char) -> *mut c_char {
    let result = match unsafe { (str_of(id), str_of(name)) } {
        (Some(id), Some(name)) => edit_saved(|s| rename(s, id, name)),
        _ => Err("이름을 확인해 주세요".into()),
    };
    unsafe { note_result(result, error) }
}

/// # Safety
/// id와 member는 NUL로 끝나는 글자 (member는 sakadu_links가 준 구성 폴더 그대로). error는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_remove_member(id: *const c_char, member: *const c_char, error: *mut *mut c_char) -> *mut c_char {
    let result = match unsafe { (str_of(id), str_of(member)) } {
        (Some(id), Some(member)) => edit_saved(|s| remove_member(s, id, member)),
        _ => Err("폴더 경로를 확인해 주세요".into()),
    };
    unsafe { note_result(result, error) }
}

/// 연결할 폴더로 표시한 폴더들, 줄마다 하나 (경로에는 줄바꿈이 없다: directory가 받지 않는다). sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_link_marks() -> *mut c_char {
    give_string(&marks().list().join("\n"))
}

/// 표시를 모두 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_link_marks_clear() {
    marks().clear();
}

/// 바로 전 Link 기록이 있는지 (설정의 '전 기록으로 되돌리기')
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_link_has_prev() -> bool {
    Spaces::load_prev().is_some()
}

/// Link 기록을 바로 전 것으로 되돌린다. 지금 기록이 다시 전 기록이 되어 한 번 더 하면 돌아온다. 파일과 폴더는 건드리지 않는다
///
/// # Safety
/// error는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_undo(error: *mut *mut c_char) -> *mut c_char {
    let result = edit_saved(|s| {
        *s = Spaces::load_prev().ok_or("되돌릴 기록이 없어요")?;
        Ok("전 기록으로 되돌렸어요".to_string())
    });
    unsafe { note_result(result, error) }
}

/// 찾을 수 없게 된 Link 폴더를 옮긴 곳으로 다시 잇는다 (Windows 설정 › Link의 '다시 고르기'). dir은 directory()로 푼 실제 경로.
/// 같은 자리에 새로 만든 폴더를 고르면 파일 번호만 새로 적는다. 알림 글
fn relocate(spaces: &mut Spaces, id: &str, dir: &str, dir_id: FolderId) -> Result<String, String> {
    let k = spaces.list().iter().position(|s| key(s) == id).ok_or("링크가 바뀌었어요 · 다시 골라 주세요")?;
    if available(&spaces.list()[k]) {
        return Err("링크 폴더가 제자리에 있어요 · 다시 고를 필요가 없어요".into());
    }
    let old = spaces.list()[k].folder.clone();
    if sakadu::spaces::same_dir(&old, dir) {
        // 같은 자리이거나 대소문자만 바뀌었다 (대소문자를 가리는 디스크). 겹침은 전과 같으니 경로 글자만 바꾼다
        spaces.moved_with(|p| *p == old && p != dir && {
            *p = dir.to_string();
            true
        });
    } else if !spaces.relocate(k, dir) {
        return Err("그 폴더는 쓸 수 없어요 · 다른 링크와 겹쳐요".into());
    }
    spaces.set_folder_id(k, dir_id);
    scopes::renumber(spaces, k);
    Ok(format!("다시 이었어요: {dir}"))
}

/// # Safety
/// id와 folder는 NUL로 끝나는 글자. error는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_relocate(id: *const c_char, folder: *const c_char, error: *mut *mut c_char) -> *mut c_char {
    let result = match unsafe { (str_of(id), str_of(folder)) } {
        (Some(id), Some(folder)) => directory(folder).and_then(|dir| {
            let dir_id = folder_id(&dir);
            edit_saved(|s| relocate(s, id, &dir, dir_id))
        }),
        _ => Err("폴더 경로를 확인해 주세요".into()),
    };
    unsafe { note_result(result, error) }
}

/// 'Link' 하위 메뉴의 줄 하나. kind: 0 고른 폴더로 만들기, 1 표시, 2 표시 풀기, 3 표시한 폴더와 만들기, 4 구분선, 5 있는 Link에 더하기.
/// count는 만들기 줄의 구성 폴더 수, id는 더하기 줄의 Link
#[repr(C)]
pub struct SakaduLinkLine {
    pub kind: u8,
    pub label: *const c_char,
    pub id: *const c_char,
    pub count: usize,
    pub checked: bool,
    pub enabled: bool,
}

#[derive(Default)]
pub struct SakaduLinkLines {
    strings: Vec<CString>,
    rows: Vec<SakaduLinkLine>,
}

impl SakaduLinkLines {
    fn keep(&mut self, s: &str) -> *const c_char {
        let s = c_string(s);
        let p = s.as_ptr();
        self.strings.push(s);
        p
    }

    // 디스크에 묻지 않는다: 고른 경로 그대로 Link 기록과 견준다
    fn read(targets: &[String], siblings: bool, marks: &Marks, spaces: &Spaces) -> Self {
        let mut out = Self::default();
        for line in link_menu::lines(targets, siblings, marks, spaces, usize::MAX) {
            let (kind, id, count, checked, enabled) = match &line {
                LinkLine::NewFromPicked => (0, None, targets.len(), false, true),
                LinkLine::Mark => (1, None, 0, false, true),
                LinkLine::Unmark => (2, None, 0, false, true),
                LinkLine::FromMarks { .. } => (3, None, marks.with(targets).len(), false, true),
                LinkLine::Sep => (4, None, 0, false, true),
                LinkLine::Add { k, joined, can, .. } => (5, Some(key(&spaces.list()[*k])), 0, *joined, *can),
            };
            let row = SakaduLinkLine {
                kind,
                label: out.keep(&line.label()),
                id: id.map_or(ptr::null(), |id| out.keep(&id)),
                count,
                checked,
                enabled,
            };
            out.rows.push(row);
        }
        out
    }
}

/// # Safety
/// error는 null이거나 쓸 수 있는 자리.
unsafe fn note_result(result: Result<String, String>, error: *mut *mut c_char) -> *mut c_char {
    if let Some(e) = unsafe { error.as_mut() } {
        *e = result.as_ref().err().map_or(ptr::null_mut(), |s| give_string(s));
    }
    result.map_or(ptr::null_mut(), |s| give_string(&s))
}

/// # Safety
/// targets에는 NUL로 끝나는 경로가 n개 있다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_lines(targets: *const *const c_char, n: usize, siblings: bool) -> *mut SakaduLinkLines {
    let targets = unsafe { texts(targets, n) };
    let lines = if targets.len() == n {
        let spaces = Spaces::load();
        let marks = marks().clone();
        SakaduLinkLines::read(&targets, siblings, &marks, &spaces)
    } else {
        SakaduLinkLines::default()
    };
    Box::into_raw(Box::new(lines))
}

/// # Safety
/// lines는 null이거나 아직 풀지 않은 묶음.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_lines_count(lines: *const SakaduLinkLines) -> usize {
    unsafe { lines.as_ref() }.map_or(0, |l| l.rows.len())
}

/// # Safety
/// lines는 null이거나 아직 풀지 않은 묶음. 돌려준 줄은 묶음과 수명이 같다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_line_at(lines: *const SakaduLinkLines, i: usize) -> *const SakaduLinkLine {
    unsafe { lines.as_ref() }.and_then(|l| l.rows.get(i)).map_or(ptr::null(), ptr::from_ref)
}

/// # Safety
/// lines는 null이거나 sakadu_link_lines의 결과를 한 번만 넘긴다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_lines_free(lines: *mut SakaduLinkLines) {
    if !lines.is_null() {
        drop(unsafe { Box::from_raw(lines) });
    }
}

/// # Safety
/// targets에는 NUL로 끝나는 경로가 n개 있다. error는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_mark(targets: *const *const c_char, n: usize, on: bool, error: *mut *mut c_char) -> *mut c_char {
    let targets = unsafe { texts(targets, n) };
    let result = if targets.len() == n && n > 0 {
        let spaces = Spaces::load();
        mark(&MARKS, &spaces, &targets, on)
    } else {
        Err("폴더 경로를 확인해 주세요".into())
    };
    unsafe { note_result(result, error) }
}

/// # Safety
/// id는 NUL로 끝나는 글자, targets에는 NUL로 끝나는 경로가 n개 있다. error는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_add(id: *const c_char, targets: *const *const c_char, n: usize, error: *mut *mut c_char) -> *mut c_char {
    let targets = unsafe { texts(targets, n) };
    let result = match unsafe { str_of(id) } {
        Some(id) if targets.len() == n && n > 0 => {
            let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
            add(&mut Spaces::load(), &MARKS, id, &targets, save)
        }
        _ => Err("폴더 경로를 확인해 주세요".into()),
    };
    unsafe { note_result(result, error) }
}

/// 설정 › 링크의 '폴더' 판에 놓을 폴더들, 줄마다 하나 (공용 link_board::tray_dirs). kept는 보이던 것(자리를 지킨다),
/// near는 가까이 둘 폴더들. 표시해 둔 폴더는 늘 들어간다. 폴더에는 묻지 않는다. sakadu_string_free로 푼다
///
/// # Safety
/// kept와 near에는 NUL로 끝나는 경로가 각각 k개, n개 있다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_board_tray(kept: *const *const c_char, k: usize, near: *const *const c_char, n: usize) -> *mut c_char {
    let (kept, near) = unsafe { (texts(kept, k), texts(near, n)) };
    let spaces = Spaces::load();
    let marked = marks().list().to_vec();
    give_string(&link_board::tray_dirs(&kept, near, &marked, &spaces).join("\n"))
}

/// 끌어 온 폴더 dir을 놓으면 되는 일: 0 없음, 1 folder와 새 링크, 2 id의 링크에 더하기, 3 이미 이어져 있음, 4 이을 수 없음
fn board_drop(spaces: &Spaces, dir: &str, folder: Option<&str>, id: Option<&str>) -> (u8, String) {
    let drop = match (folder, id) {
        (Some(folder), _) => link_board::onto_folder(spaces, dir, folder),
        (None, Some(id)) => spaces.list().iter().position(|s| key(s) == id).map(|k| link_board::onto_link(spaces, dir, k)),
        _ => None,
    };
    match drop {
        None => (0, String::new()),
        Some(Drop::Make(..)) => (1, String::new()),
        Some(Drop::Join(_)) => (2, String::new()),
        Some(Drop::Linked) => (3, link_board::LINKED.into()),
        Some(Drop::Not(problem)) => (4, problem.text()),
    }
}

/// 끌고 있는 폴더 dir을 폴더 folder나 id의 링크(folder가 NULL일 때) 위에 놓으면 되는 일 (board_drop의 번호). 폴더에는 묻지 않는다.
/// 3과 4면 text에 알릴 말을 준다 (sakadu_string_free로 푼다)
///
/// # Safety
/// dir은 NUL로 끝나는 글자, folder와 id는 null이거나 NUL로 끝나는 글자. text는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_board_drop(dir: *const c_char, folder: *const c_char, id: *const c_char, text: *mut *mut c_char) -> u8 {
    let (Some(dir), folder, id) = (unsafe { (str_of(dir), str_of(folder), str_of(id)) }) else { return 0 };
    let (kind, note) = board_drop(&Spaces::load(), dir, folder, id);
    if !text.is_null() && !note.is_empty() {
        unsafe { *text = give_string(&note) };
    }
    kind
}

/// '함께 볼 폴더' 하위 메뉴의 줄 하나 (#168). kind: 0 모두, 1 그 폴더들에서만, 2 여럿 고르기.
/// dirs는 그 줄을 고르면 함께 볼 묶인 폴더들 (줄바꿈으로 나눈다. 여럿 고르기는 빈 글자)
#[repr(C)]
pub struct SakaduScopeLine {
    pub kind: u8,
    pub label: *const c_char,
    pub dirs: *const c_char,
    pub checked: bool,
}

pub struct SakaduScopeMenu {
    /// 줄이 가리키는 글자들 (줄마다 이름과 폴더들)
    _strings: Vec<CString>,
    rows: Vec<SakaduScopeLine>,
    id: CString,
    members: CString,
    names: CString,
    here: isize,
}

impl SakaduScopeMenu {
    fn new(menu: scopes::ScopeMenu) -> Self {
        let mut strings = Vec::new();
        let mut keep = |s: &str| {
            strings.push(c_string(s));
            strings.last().map_or(ptr::null(), |s| s.as_ptr())
        };
        let dirs = |seen: &[usize]| seen.iter().filter_map(|&i| menu.members.get(i)).map(String::as_str).collect::<Vec<_>>().join("\n");
        let all: Vec<usize> = (0..menu.members.len()).collect();
        let rows = menu.lines.iter().map(|l| {
            let (kind, seen, checked) = match l {
                ScopeLine::All { on } => (0, all.as_slice(), *on),
                ScopeLine::Only { seen, on, .. } => (1, seen.as_slice(), *on),
                ScopeLine::Pick => (2, &[][..], false),
            };
            SakaduScopeLine { kind, label: keep(l.label()), dirs: keep(&dirs(seen)), checked }
        }).collect();
        Self {
            rows,
            id: c_string(&menu.id),
            members: c_string(&menu.members.join("\n")),
            names: c_string(&menu.names.join("\n")),
            here: menu.here.map_or(-1, |h| h as isize),
            _strings: strings,
        }
    }
}

/// 고른 파일들의 '함께 볼 폴더' 메뉴. 고를 것이 없으면(한 Link의 파일이 아니거나 묶인 폴더가 둘) null. 디스크에 묻지 않는다.
/// here는 지금 보는 묶인 폴더 (sakadu_link_at의 members 그대로. Link 폴더를 직접 열었으면 null)
///
/// # Safety
/// paths에는 NUL로 끝나는 경로가 n개 있다. here는 null이거나 NUL로 끝나는 경로.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_scope_menu(paths: *const *const c_char, n: usize, here: *const c_char) -> *mut SakaduScopeMenu {
    let (paths, here) = unsafe { (texts(paths, n), str_of(here)) };
    if paths.len() != n || n == 0 {
        return ptr::null_mut();
    }
    scopes::menu(&Spaces::load(), &paths, here).map_or(ptr::null_mut(), |m| Box::into_raw(Box::new(SakaduScopeMenu::new(m))))
}

/// # Safety
/// menu는 null이거나 아직 풀지 않은 메뉴. 줄 번호가 넘치면 null. 돌려준 줄은 메뉴와 수명이 같다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_scope_menu_line(menu: *const SakaduScopeMenu, i: usize) -> *const SakaduScopeLine {
    unsafe { menu.as_ref() }.and_then(|m| m.rows.get(i)).map_or(ptr::null(), ptr::from_ref)
}

/// which: 0 Link의 id, 1 묶인 폴더들, 2 그 폴더들을 짧게 부르는 이름 (1과 2는 줄바꿈으로 나눈다). 메뉴와 수명이 같다
///
/// # Safety
/// menu는 null이거나 아직 풀지 않은 메뉴.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_scope_menu_text(menu: *const SakaduScopeMenu, which: u8) -> *const c_char {
    let Some(m) = (unsafe { menu.as_ref() }) else { return ptr::null() };
    match which {
        0 => m.id.as_ptr(),
        1 => m.members.as_ptr(),
        _ => m.names.as_ptr(),
    }
}

/// 지금 보는 폴더가 묶인 폴더들에서 몇 번째인지 (Link 폴더를 직접 열었으면 -1)
///
/// # Safety
/// menu는 null이거나 아직 풀지 않은 메뉴.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_scope_menu_here(menu: *const SakaduScopeMenu) -> isize {
    unsafe { menu.as_ref() }.map_or(-1, |m| m.here)
}

/// # Safety
/// menu는 null이거나 sakadu_link_scope_menu의 결과를 한 번만 넘긴다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_scope_menu_free(menu: *mut SakaduScopeMenu) {
    if !menu.is_null() {
        drop(unsafe { Box::from_raw(menu) });
    }
}

/// 끌고 있는 파일들을 묶인 폴더 here의 Link 구역(id)에 놓으면: 0 이 Link의 파일이 아니라 보통 놓기,
/// 1 이미 보여 할 일이 없다, 2 모두가 보게 넓힌다 (sakadu_desk_link_scope). 디스크에 묻지 않는다
///
/// # Safety
/// id와 here는 NUL로 끝나는 글자, paths에는 NUL로 끝나는 경로가 n개 있다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_drop_within(id: *const c_char, paths: *const *const c_char, n: usize, here: *const c_char) -> u8 {
    let (paths, id, here) = unsafe { (texts(paths, n), str_of(id), str_of(here)) };
    let (Some(id), Some(here)) = (id, here) else { return 0 };
    if paths.len() != n {
        return 0;
    }
    match scopes::within(&Spaces::load(), id, &paths, here) {
        scopes::Within::No => 0,
        scopes::Within::Seen => 1,
        scopes::Within::Widen => 2,
    }
}

#[repr(C)]
pub struct SakaduLink {
    pub name: *const c_char,
    pub path: *const c_char,
    pub id: *const c_char,
    pub members: *const *const c_char,
    pub count: usize,
    pub available: bool,
    /// 물어본 폴더가 members에서 몇 번째인지 (모두를 물었거나 Link 폴더를 물었으면 -1)
    pub here: isize,
    /// 어느 폴더에도 보이지 않는 항목 수 (함께 볼 폴더가 모두 빠진 범위, #168). 모두를 물었을 때만 센다
    pub unseen: usize,
}

/// 어느 Link를 줄지
#[derive(Clone, Copy)]
enum Which<'a> {
    All,
    /// 이 폴더가 묶인 Link
    Member(&'a str),
    /// 이 폴더가 Link 폴더인 Link
    Folder(&'a str),
}

#[derive(Default)]
pub struct SakaduLinks {
    strings: Vec<CString>,
    members: Vec<Vec<*const c_char>>,
    rows: Vec<SakaduLink>,
}

impl SakaduLinks {
    fn keep(&mut self, s: &str) -> *const c_char {
        let s = c_string(s);
        let p = s.as_ptr();
        self.strings.push(s);
        p
    }

    fn read(spaces: &Spaces, which: Which) -> Self {
        let mut links = Self::default();
        if spaces.is_empty() {
            return links;
        }
        let dir = match which {
            Which::All => None,
            Which::Member(d) | Which::Folder(d) => Some(directory(d)),
        };
        let dir = match dir.transpose() {
            Ok(d) => d,
            Err(_) => return links,
        };
        for s in spaces.list() {
            // 대소문자를 가리는 디스크에서는 /A와 /a가 서로 다른 폴더다.
            let here = dir.as_ref().and_then(|d| s.members.iter().position(|m| m == d));
            let wanted = match which {
                Which::All => true,
                Which::Member(_) => here.is_some(),
                Which::Folder(_) => dir.as_ref() == Some(&s.folder),
            };
            if !wanted {
                continue;
            }
            let members: Vec<_> = s.members.iter().map(|m| links.keep(m)).collect();
            let row = SakaduLink {
                name: links.keep(&s.name),
                path: links.keep(&s.folder),
                id: links.keep(&key(s)),
                members: members.as_ptr(),
                count: members.len(),
                available: available(s),
                here: here.map_or(-1, |h| h as isize),
                unseen: if matches!(which, Which::All) { scopes::unseen_items(s) } else { 0 },
            };
            links.members.push(members);
            links.rows.push(row);
        }
        links
    }
}

/// # Safety
/// member는 null(모두)이거나 NUL로 끝나는 구성 폴더 경로.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_links(member: *const c_char) -> *mut SakaduLinks {
    let which = if member.is_null() { Which::All } else { Which::Member(unsafe { str_of(member) }.unwrap_or("")) };
    Box::into_raw(Box::new(SakaduLinks::read(&Spaces::load(), which)))
}

/// 그 폴더가 Link 폴더인 Link (없으면 빈 묶음, 많아야 하나)
///
/// # Safety
/// folder는 null이거나 NUL로 끝나는 경로.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_links_of_folder(folder: *const c_char) -> *mut SakaduLinks {
    let dir = unsafe { str_of(folder) }.unwrap_or("");
    Box::into_raw(Box::new(SakaduLinks::read(&Spaces::load(), Which::Folder(dir))))
}

/// Link 폴더 folder를 열 때 연결된 폴더 member를 저절로 읽어도 되는지. 다른 서버에 있으면 false: 누를 때만 읽는다 (Windows와 같다). 서버에 묻지 않는다
///
/// # Safety
/// folder와 member는 null이거나 NUL로 끝나는 경로.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_auto_read(folder: *const c_char, member: *const c_char) -> bool {
    match unsafe { (str_of(folder), str_of(member)) } {
        (Some(folder), Some(member)) => sakadu::disks::auto_read(folder, member),
        _ => false,
    }
}

/// 어디에도 안 보이는 항목이 있는 폴더 (설정의 '열기'). Link가 바뀌었으면 null. sakadu_string_free로 푼다
///
/// # Safety
/// id는 null이거나 NUL로 끝나는 글자.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_unseen_folder(id: *const c_char) -> *mut c_char {
    let Some(id) = (unsafe { str_of(id) }) else { return ptr::null_mut() };
    let spaces = Spaces::load();
    let found = spaces.list().iter().find(|s| key(s) == id && available(s));
    found.map_or(ptr::null_mut(), |s| give_string(&scopes::unseen_place(s)))
}

/// # Safety
/// links는 null이거나 아직 풀지 않은 묶음.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_links_count(links: *const SakaduLinks) -> usize {
    unsafe { links.as_ref() }.map_or(0, |l| l.rows.len())
}

/// # Safety
/// links는 null이거나 아직 풀지 않은 묶음. 돌려준 줄은 묶음과 수명이 같다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_at(links: *const SakaduLinks, i: usize) -> *const SakaduLink {
    unsafe { links.as_ref() }.and_then(|l| l.rows.get(i)).map_or(ptr::null(), ptr::from_ref)
}

/// # Safety
/// links는 null이거나 sakadu_links의 결과를 한 번만 넘긴다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_links_free(links: *mut SakaduLinks) {
    if !links.is_null() {
        drop(unsafe { Box::from_raw(links) });
    }
}

/// # Safety
/// id는 null이거나 NUL로 끝나는 글자.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_valid(id: *const c_char) -> bool {
    let Some(id) = (unsafe { str_of(id) }) else { return false };
    Spaces::load().list().iter().any(|s| key(s) == id && available(s))
}

fn real_or_given(dirs: &[String]) -> Vec<String> {
    dirs.iter().map(|d| directory(d).unwrap_or_else(|_| d.clone())).collect()
}

/// 표시한 폴더와 이어(marked) 만들고, 만들었으면 구성 폴더의 표시를 푼다
fn create_with(given: &[String], marked: bool, make: impl FnOnce(&[String]) -> Result<String, NotMade>) -> Result<String, NotMade> {
    // 표시한 폴더와 이어 만들기: 고른 폴더의 실제 경로는 표시를 잡기 전에 구한다
    let dirs = if marked { marks().with(&real_or_given(given)) } else { given.to_vec() };
    if dirs.len() > MAX_MEMBERS {
        return Err(NotMade::Told(Problem::TooMany.text()));
    }
    let made = make(&dirs)?;
    let real = real_or_given(&dirs);
    let mut marks = marks();
    for d in &real {
        marks.unmark(d);
    }
    Ok(made)
}

/// # Safety
/// 글자는 NUL로 끝나며 members에는 count개가 있다. error는 null이거나 쓸 수 있는 자리.
/// marked면 표시한 폴더와 이어 만든다. 만들면 구성 폴더의 표시를 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_create(name: *const c_char, parent: *const c_char, members: *const *const c_char, count: usize, marked: bool, error: *mut *mut c_char) -> *mut c_char {
    let (name, parent, given) = unsafe { (str_of(name), str_of(parent), texts(members, count)) };
    let result = match (name, parent) {
        (Some(n), Some(p)) if given.len() == count => {
            let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
            create_with(&given, marked, |dirs| create(Spaces::load(), n, p, dirs, save).map_err(NotMade::Told))
        }
        _ => Err(NotMade::Told("폴더 이름이나 경로를 확인해 주세요".into())),
    };
    unsafe { made_result(result, error) }
}

/// 모아 두는 폴더 home(홈 폴더의 LINK)에 번호로 바로 만든다. 나머지는 sakadu_link_create와 같다.
/// home을 쓸 수 없어 둘 곳을 골라야 하면 null을 돌려주고 error도 null이다
///
/// # Safety
/// sakadu_link_create와 같다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_create_home(name: *const c_char, home: *const c_char, members: *const *const c_char, count: usize, marked: bool, error: *mut *mut c_char) -> *mut c_char {
    let (name, home, given) = unsafe { (str_of(name), str_of(home), texts(members, count)) };
    let result = match (name, home) {
        (Some(n), Some(h)) if given.len() == count => {
            let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
            create_with(&given, marked, |dirs| create_home(Spaces::load(), n, h, dirs, save))
        }
        _ => Err(NotMade::Told("폴더 이름이나 경로를 확인해 주세요".into())),
    };
    unsafe { made_result(result, error) }
}

/// # Safety
/// error는 null이거나 쓸 수 있는 자리.
unsafe fn made_result(result: Result<String, NotMade>, error: *mut *mut c_char) -> *mut c_char {
    match result {
        Err(NotMade::PickPlace) => {
            if let Some(e) = unsafe { error.as_mut() } {
                *e = ptr::null_mut();
            }
            ptr::null_mut()
        }
        Err(NotMade::Told(why)) => unsafe { note_result(Err(why), error) },
        Ok(folder) => unsafe { note_result(Ok(folder), error) },
    }
}

/// # Safety
/// id는 NUL로 끝나는 글자. error는 null이거나 쓸 수 있는 자리.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_remove(id: *const c_char, error: *mut *mut c_char) -> bool {
    let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
    let mut spaces = Spaces::load();
    let result = remove(&mut spaces, unsafe { str_of(id) }.unwrap_or(""))
        .and_then(|_| save(&spaces).map_err(|e| format!("링크를 저장하지 못했어요: {}", errtext::io(&e))));
    if let Some(e) = unsafe { error.as_mut() } {
        *e = result.as_ref().err().map_or(ptr::null_mut(), |s| give_string(s));
    }
    result.is_ok()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::ffi::CStr;
    use std::os::unix::fs::symlink;

    pub(in crate::links) fn with_dirs(label: &str, test: impl FnOnce(&str, &[String])) {
        let dir = std::env::temp_dir().join(format!("sakadu-links-{}-{label}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let parent = directory(dir.to_str().unwrap()).unwrap();
        let members = ["A", "B"].map(|n| util::join(&parent, n));
        for p in &members {
            fs::create_dir(p).unwrap();
        }
        test(&parent, &members);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn first_backup_survives_later_edits_and_failure_blocks_writes() {
        with_dirs("backup", |parent, _| {
            let path = std::path::Path::new(parent).join("spaces.txt");
            let backup = path.with_file_name("spaces.before-mac-app.txt");
            fs::create_dir(&path).unwrap();
            assert!(after_backup(&path, || panic!("must not write without a backup")).is_err());
            fs::remove_dir(&path).unwrap();
            for text in ["original", "created", "removed"] {
                after_backup(&path, || fs::write(&path, text)).unwrap();
                if text == "original" {
                    assert!(!backup.exists());
                }
            }
            assert_eq!(fs::read_to_string(path).unwrap(), "removed");
            assert_eq!(fs::read_to_string(backup).unwrap(), "original");
        });
    }

    #[test]
    fn the_board_says_what_a_drop_does() {
        let mut spaces = Spaces::default();
        spaces.add(NewSpace { name: "봄".into(), folder: "/LINK/01".into(), members: vec!["/a".into(), "/b".into()] }, Some((1, 2)));
        let id = key(&spaces.list()[0]);
        let kind = |dir: &str, folder: Option<&str>, id: Option<&str>| board_drop(&spaces, dir, folder, id).0;
        assert_eq!(kind("/a", Some("/a"), None), 0, "onto itself");
        assert_eq!(kind("/c", Some("/a"), None), 1);
        assert_eq!(kind("/c", None, Some(&id)), 2);
        assert_eq!(board_drop(&spaces, "/b", Some("/a"), None), (3, link_board::LINKED.to_string()));
        let (no, why) = board_drop(&spaces, "/a/deep", Some("/a"), None);
        assert!(no == 4 && !why.is_empty());
        assert_eq!(kind("/c", None, Some("gone")), 0, "that link is no longer there");
    }

    #[test]
    fn members_see_the_same_folder_and_unlink_keeps_files() {
        with_dirs("create", |parent, members| {
            let mut spaces = Spaces::default();
            let path = create(Spaces::default(), "봄", parent, members, |s| {
                spaces = Spaces::parse(&s.serialize()).unwrap();
                Ok(())
            }).unwrap();
            assert_eq!(path, util::join(parent, "링크 - 봄"));
            let id = key(&spaces.list()[0]);
            assert!(SakaduLinks::read(&spaces, Which::Member(parent)).rows.is_empty());
            for member in members {
                let links = SakaduLinks::read(&spaces, Which::Member(member));
                assert_eq!(links.rows.len(), 1);
                let row = &links.rows[0];
                assert!(row.available);
                assert_eq!(row.count, 2);
                // SAFETY: 줄과 글자를 가진 links가 아직 살아 있다.
                unsafe {
                    assert_eq!(CStr::from_ptr(row.id).to_str().unwrap(), id);
                    assert_eq!(CStr::from_ptr(row.path).to_str().unwrap(), path);
                    assert_eq!(CStr::from_ptr(*row.members.add(1)).to_str().unwrap(), members[1]);
                }
            }
            let file = util::join(&path, "공유.txt");
            fs::write(&file, b"ok").unwrap();
            assert!(remove(&mut spaces, "stale").is_err());
            remove(&mut spaces, &id).unwrap();
            assert!(spaces.is_empty());
            assert_eq!(fs::read(file).unwrap(), b"ok");
        });
    }

    #[test]
    fn links_are_made_at_once_in_the_home_folder() {
        with_dirs("home", |parent, members| {
            let home = util::join(parent, "LINK");
            let mut spaces = Spaces::default();
            for (n, name) in [("01", "새 링크"), ("02", "새 링크 2")] {
                let made = create_home(spaces.clone(), sakadu::spaces::NEW_NAME, &home, members, |s| {
                    spaces = s.clone();
                    Ok(())
                });
                assert_eq!(made, Ok(util::join(&home, n)));
                assert_eq!(spaces.list().last().unwrap().name, name);
                assert!(available(spaces.list().last().unwrap()));
            }
            #[cfg(target_os = "macos")]
            assert!(sakadu::fileops::finder_hidden(&home).unwrap(), "모아 두는 폴더는 숨긴다");
            // 저장하지 못하면 빈 폴더도 남기지 않는다
            assert!(matches!(create_home(spaces.clone(), "여름", &home, members, |_| Err(std::io::Error::other("no"))), Err(NotMade::Told(_))));
            assert!(!std::path::Path::new(&util::join(&home, "03")).exists());
            // 모아 두는 폴더의 위를 연결하거나, 그 자리에 다른 것이 있으면 둘 곳을 고른다
            let up = [parent.to_string(), "/usr".to_string()];
            assert_eq!(create_home(Spaces::default(), "봄", &home, &up, |_| panic!()), Err(NotMade::PickPlace));
            let file = util::join(parent, "파일");
            fs::write(&file, b"x").unwrap();
            assert_eq!(create_home(Spaces::default(), "봄", &file, members, |_| panic!()), Err(NotMade::PickPlace));
            let alias = util::join(parent, "딴 곳");
            symlink(&home, &alias).unwrap();
            assert_eq!(create_home(Spaces::default(), "봄", &alias, members, |_| panic!()), Err(NotMade::PickPlace));
        });
    }

    #[test]
    fn followed_paths_keep_identity_and_only_match_whole_components() {
        with_dirs("follow", |parent, members| {
            let mut spaces = Spaces::default();
            let path = create(Spaces::default(), "가", parent, members, |s| {
                spaces = s.clone();
                Ok(())
            }).unwrap();
            let next = util::join(parent, "new");
            fs::rename(&members[0], &next).unwrap();
            for other in ["a", "Ab"] {
                assert!(!follow_one(&mut spaces, &util::join(parent, other), &next));
            }
            assert!(follow_one(&mut spaces, &members[0], &next));
            assert_eq!(SakaduLinks::read(&spaces, Which::Member(&next)).rows.len(), 1);
            let outer = util::join(parent, "outer");
            let renamed = util::join(parent, "renamed");
            fs::create_dir(&outer).unwrap();
            let moved = util::join(&outer, "nested");
            fs::rename(&path, &moved).unwrap();
            assert!(follow_one(&mut spaces, &util::join(parent, "링크 - 가"), &moved));
            assert!(available(&spaces.list()[0]));
            fs::rename(&outer, &renamed).unwrap();
            assert!(follow_one(&mut spaces, &outer, &renamed));
            fs::rename(&next, &members[0]).unwrap();
            assert!(follow_one(&mut spaces, &next, &members[0]));
            assert_eq!(spaces.list()[0].members, members);
            assert_eq!(Spaces::parse(&spaces.serialize()), Some(spaces.clone()));
            assert!(available(&spaces.list()[0]));
            fs::create_dir(&path).unwrap();
            // 같은 디스크에서 다른 폴더로 바뀌었다. 경로가 따라가도 번호를 새로 믿지 않는다.
            assert!(follow_one(&mut spaces, &util::join(&renamed, "nested"), &path));
            assert!(!available(&spaces.list()[0]));
        });
    }

    #[test]
    fn replaced_folder_or_symlink_is_unavailable() {
        with_dirs("replace", |parent, members| {
            let mut spaces = Spaces::default();
            let path = create(Spaces::default(), "X", parent, members, |s| {
                spaces = s.clone();
                Ok(())
            }).unwrap();
            let old = util::join(parent, "moved");
            fs::rename(&path, &old).unwrap();
            assert!(!available(&spaces.list()[0]));
            symlink(&old, &path).unwrap();
            assert!(!available(&spaces.list()[0]));
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
            assert!(!available(&spaces.list()[0]));
        });
    }

    #[test]
    fn relocate_follows_a_moved_link_folder_only_when_it_is_missing() {
        with_dirs("relocate", |parent, members| {
            let mut spaces = Spaces::default();
            let path = create(Spaces::default(), "옮김", parent, members, |s| {
                spaces = s.clone();
                Ok(())
            }).unwrap();
            let id = key(&spaces.list()[0]);
            let ok = directory(&path).unwrap();
            assert!(relocate(&mut spaces, &id, &ok, folder_id(&ok)).is_err(), "still in place");
            let moved = util::join(parent, "다른 곳");
            fs::rename(&path, &moved).unwrap();
            let moved = directory(&moved).unwrap();
            assert!(relocate(&mut spaces, &id, &members[0], folder_id(&members[0])).is_err(), "a member folder");
            assert_eq!(relocate(&mut spaces, &id, &moved, folder_id(&moved)).unwrap(), format!("다시 이었어요: {moved}"));
            assert!(available(&spaces.list()[0]));
            assert_eq!(spaces.list()[0].folder, moved);
            // 같은 자리에 새로 만든 폴더: 경로는 그대로, 번호만 새로
            let id = key(&spaces.list()[0]);
            fs::rename(&moved, &path).unwrap();
            fs::create_dir(&moved).unwrap();
            assert!(!available(&spaces.list()[0]));
            relocate(&mut spaces, &id, &moved, folder_id(&moved)).unwrap();
            assert!(available(&spaces.list()[0]) && spaces.list()[0].folder == moved);
            assert!(relocate(&mut spaces, "stale", &moved, folder_id(&moved)).is_err());
            // 대소문자를 가리는 디스크에서 밖에서 대소문자만 바꾼 이름: 기록 글자도 그대로 따라간다
            let id = key(&spaces.list()[0]);
            fs::rename(&moved, util::join(parent, "치움")).unwrap();
            let upper = util::join(parent, "Moved");
            let lower = util::join(parent, "moved");
            spaces.moved_with(|p| *p == moved && {
                *p = upper.clone();
                true
            });
            let id_now = key(&spaces.list()[0]);
            assert_ne!(id, id_now);
            relocate(&mut spaces, &id_now, &lower, Some((1, 1))).unwrap();
            assert_eq!(spaces.list()[0].folder, lower);
            assert_eq!(spaces.list()[0].folder_id, Some((1, 1)));
        });
    }

    fn labels(lines: &SakaduLinkLines) -> Vec<String> {
        lines.rows.iter().map(|r| format!("{}{}{}", r.kind, if r.checked { "v" } else { "" }, if r.enabled { "" } else { "x" })).collect()
    }

    /// 표시 → 이어 만들기 줄 → 있는 Link에 더하기. 더하면 저장하고 표시를 풀며, 하나라도 안 되면 그대로다
    #[test]
    fn menu_marks_then_adds_to_a_link() {
        with_dirs("menu", |parent, members| {
            let mut spaces = Spaces::default();
            let marks = Mutex::new(Marks::default());
            let read = |t: &[String], spaces: &Spaces| SakaduLinkLines::read(t, false, &lock(&marks).clone(), spaces);
            let a = vec![members[0].clone()];
            assert_eq!(labels(&read(&a, &spaces)), ["1"]);
            assert_eq!(mark(&marks, &spaces, &a, true).unwrap(), "연결할 폴더로 표시했어요 (1개)");
            assert!(mark(&marks, &spaces, &["/".to_string()], true).is_err(), "디스크 전체는 표시하지 않는다");
            let b = vec![members[1].clone()];
            let lines = read(&b, &spaces);
            assert_eq!(labels(&lines), ["1", "3"]);
            assert_eq!(lines.rows[1].count, 2);
            assert_eq!(labels(&read(&a, &spaces)), ["2"]);
            assert_eq!(mark(&marks, &spaces, &a, false).unwrap(), "연결할 폴더 표시를 풀었어요");
            assert!(lock(&marks).is_empty());

            create(Spaces::default(), "봄", parent, members, |s| {
                spaces = s.clone();
                Ok(())
            }).unwrap();
            let id = key(&spaces.list()[0]);
            let c = util::join(parent, "C");
            fs::create_dir(&c).unwrap();
            let lines = read(std::slice::from_ref(&c), &spaces);
            assert_eq!(labels(&lines), ["1", "4", "5"]);
            // SAFETY: 줄과 글자를 가진 lines가 아직 살아 있다.
            unsafe { assert_eq!(CStr::from_ptr(lines.rows[2].id).to_str().unwrap(), id) };
            assert_eq!(labels(&read(&a, &spaces))[2], "5v");
            let folder = util::join(parent, "링크 - 봄");
            assert_eq!(labels(&read(std::slice::from_ref(&folder), &spaces))[2], "5x");

            mark(&marks, &spaces, std::slice::from_ref(&c), true).unwrap();
            let before = spaces.clone();
            assert!(add(&mut spaces, &marks, &id, &[c.clone(), folder], |_| panic!()).is_err());
            assert_eq!(spaces, before, "하나라도 안 되면 그대로");
            assert!(add(&mut spaces, &marks, "stale", std::slice::from_ref(&c), |_| panic!()).is_err());
            assert!(add(&mut spaces, &marks, &id, std::slice::from_ref(&c), |_| Err(std::io::Error::other("fail"))).is_err());
            assert_eq!((lock(&marks).len(), &spaces), (1, &before), "저장하지 못하면 표시도 기록도 그대로");
            let mut saved = None;
            assert_eq!(add(&mut spaces, &marks, &id, std::slice::from_ref(&c), |s| {
                saved = Some(s.clone());
                Ok(())
            }).unwrap(), "‘봄’에 연결했어요");
            assert_eq!(saved.unwrap().list()[0].members.len(), 3);
            assert!(lock(&marks).is_empty());
            assert_eq!(add(&mut spaces, &marks, &id, &a, |_| panic!()).unwrap(), "이미 ‘봄’에 연결돼 있어요");
        });
    }

    /// 표시한 폴더를 다른 이름의 위 폴더 경로(/tmp와 /private/tmp 같은)로 옮겨도 표시가 따라간다
    #[test]
    fn marks_follow_moves_through_an_aliased_parent() {
        with_dirs("marks-follow", |parent, _| {
            let alias = util::join(parent, "alias");
            let real = util::join(parent, "real");
            fs::create_dir(&real).unwrap();
            symlink(&real, &alias).unwrap();
            let from = util::join(&real, "A");
            fs::create_dir(&from).unwrap();
            let marks = Mutex::new(Marks::default());
            mark(&marks, &Spaces::default(), &[util::join(&alias, "A")], true).unwrap();
            assert_eq!(lock(&marks).list(), std::slice::from_ref(&from));
            fs::rename(&from, util::join(&real, "B")).unwrap();
            let (source, to) = (real_source(&util::join(&alias, "A")), directory(&util::join(&alias, "B")).unwrap());
            assert_eq!(source, from);
            assert!(lock(&marks).moved(&source, &to));
            assert_eq!(lock(&marks).list(), [util::join(&real, "B")]);
        });
    }

    /// 설정의 이름 바꾸기·구성 폴더 빼기: 마지막 하나는 빼지 않고, 바뀐 Link는 거절한다
    #[test]
    fn settings_rename_and_remove_member() {
        with_dirs("settings", |parent, members| {
            let mut spaces = Spaces::default();
            create(Spaces::default(), "봄", parent, members, |s| {
                spaces = s.clone();
                Ok(())
            }).unwrap();
            let id = key(&spaces.list()[0]);
            assert_eq!(rename(&mut spaces, &id, "  여름  ").unwrap(), "이름을 바꿨어요 · 여름");
            assert!(rename(&mut spaces, &id, "  ").is_err());
            assert!(rename(&mut spaces, "stale", "가을").is_err());
            assert_eq!(spaces.list()[0].name, "여름");
            assert!(remove_member(&mut spaces, &id, &util::join(parent, "없음")).is_err());
            assert_eq!(remove_member(&mut spaces, &id, &members[0]).unwrap(), format!("뺐어요: {}", members[0]));
            assert!(remove_member(&mut spaces, &id, &members[1]).unwrap_err().starts_with("마지막 폴더는"));
            assert_eq!(spaces.list()[0].members, [members[1].clone()]);
            assert!(std::path::Path::new(&util::join(parent, "링크 - 봄")).is_dir(), "폴더 이름은 그대로");
        });
    }

    #[test]
    fn invalid_requests_and_failed_save_leave_no_link() {
        with_dirs("invalid", |parent, members| {
            let nested = util::join(&members[0], "nested");
            fs::create_dir(&nested).unwrap();
            let alias = util::join(parent, "alias");
            symlink(&members[0], &alias).unwrap();
            for bad in [nested, alias, members[0].clone(), util::join(parent, "missing")] {
                assert!(create(Spaces::default(), "X", parent, &[members[0].clone(), bad], |_| panic!()).is_err());
            }
            assert!(create(Spaces::default(), "X", &members[0], members, |_| panic!()).is_err());
            assert!(create(Spaces::default(), "X", parent, members, |_| Err(std::io::Error::other("fail"))).is_err());
            assert!(!std::path::Path::new(&util::join(parent, "링크 - X")).exists());
        });
    }
}
