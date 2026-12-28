//! Ctrl+Z 되돌리기. 이 앱이 실행한 파일 작업의 실제 결과를 셸 진행 알림(IFileOperationProgressSink)으로
//! 기록해 두고 반대로 실행한다. 탐색기의 되돌리기 기록은 탐색기 프로세스 안에만 있어 쓸 수 없다.

use crate::util;
use sakadu::win::{FileId, OwnedHandle, entry_info, id_of, open_entry};
use std::cell::RefCell;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use windows::Win32::Storage::FileSystem::*;
use crate::shell::display_name as name_of;
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement};

/// 셸이 알려 준 작업 결과 하나
#[derive(Debug, Clone, PartialEq)]
pub enum Done {
    Renamed { from: String, to: String },
    Moved { from: String, to: String },
    Copied { to: String },
    /// 휴지통으로 보냄. item은 $Recycle.Bin 안 실제 파일 경로 (복원할 때 휴지통 항목을 찾는 데 씀)
    Recycled { from: String, item: String },
    /// 같은 이름 폴더가 이미 있던 자리로 복사·이동해 합쳐진 폴더. 그 폴더에는 원래 있던 항목도 들어 있으므로
    /// 되돌릴 때 폴더째 다루지 않는다 (안에 새로 들어간 항목은 따로 알려 온다). from은 이동한 원본 폴더 (복사는 None)
    Merged { from: Option<String>, to: String },
    /// 휴지통 없이 지움 (NAS·USB). 되돌릴 수 없지만 처리는 된 것이다 (되돌리기를 하다 지운 것을 실패로 세지 않게)
    Deleted { from: String },
}

impl Done {
    /// 작업한 원래 항목 경로 (복사는 만들어진 쪽)
    pub fn source(&self) -> &str {
        match self {
            Done::Renamed { from, .. } | Done::Moved { from, .. } | Done::Recycled { from, .. } | Done::Deleted { from } => from,
            Done::Copied { to } => to,
            Done::Merged { from, to } => from.as_deref().unwrap_or(to),
        }
    }

    /// 기록 기준 경로. 폴더 안 항목까지 하나씩 알려 오면 맨 위 항목만 남기는 데 쓴다
    fn key(&self) -> &str {
        match self {
            Done::Renamed { to, .. } | Done::Moved { to, .. } | Done::Copied { to } | Done::Merged { to, .. } => to,
            Done::Recycled { from, .. } | Done::Deleted { from } => from,
        }
    }
}

/// 되돌릴 때 "작업 직후의 바로 그 항목인지" 확인하는 표식.
/// id는 볼륨·파일 번호라 같은 이름의 다른 파일로 바뀌면 달라지고,
/// tree는 내용(폴더면 안에 든 모든 항목의 이름·크기·시각)이라 새 자료가 들어오면 달라진다
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stamp {
    id: FileId,
    tree: u64,
}

/// 파일·폴더를 열지 않고(속성만) 볼륨·파일 번호와 크기·시각을 읽는다. 연결(정션 등)은 따라가지 않는다
fn file_info(path: &str) -> Option<BY_HANDLE_FILE_INFORMATION> {
    entry_info(&open_entry(path, FILE_READ_ATTRIBUTES).ok()?).ok()
}

/// 속성(FILE_ATTRIBUTE_*)과 (볼륨 번호, 파일 번호). 연결(정션 등)은 따라가지 않고 연결 자신의 것을 읽는다
pub fn attrs_and_id(path: &str) -> Option<(u32, FileId)> {
    file_info(path).map(|i| (i.dwFileAttributes, id_of(&i)))
}

/// (볼륨 번호, 파일 번호). 같은 볼륨 안에서는 이름을 바꾸거나 다른 폴더로 옮겨도 그대로다
pub fn file_id(path: &str) -> Option<FileId> {
    file_info(path).map(|i| id_of(&i))
}

/// 파일 번호로 그 파일의 지금 경로를 찾는다 (NTFS·ReFS처럼 번호로 열 수 있는 볼륨만). hint는 그 볼륨에 있던 경로.
/// 지워졌거나 번호로 열 수 없는 볼륨(공유 폴더 등)이면 None
pub fn path_of_file_id(hint: &str, id: FileId) -> Option<String> {
    let root = &hint[..util::root_len(hint)];
    if root.is_empty() {
        return None;
    }
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let volume = OwnedHandle(CreateFileW(&HSTRING::from(root), FILE_READ_ATTRIBUTES.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None).ok()?);
        let desc = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id.1 as i64 } };
        let h = OwnedHandle(OpenFileById(volume.0, &desc, FILE_READ_ATTRIBUTES.0, share, None, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).ok()?);
        drop(volume);
        if id_of(&entry_info(&h).ok()?) != id {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut n = GetFinalPathNameByHandleW(h.0, &mut buf, FILE_NAME_NORMALIZED) as usize;
        if n > buf.len() {
            buf = vec![0u16; n + 1];
            n = GetFinalPathNameByHandleW(h.0, &mut buf, FILE_NAME_NORMALIZED) as usize;
        }
        if n == 0 || n > buf.len() {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..n]);
        Some(match full.strip_prefix("\\\\?\\UNC\\") {
            Some(rest) => format!("\\\\{rest}"),
            None => full.strip_prefix("\\\\?\\").unwrap_or(&full).to_string(),
        })
    }
}

/// path의 표식. deep이면 내용까지 본다 (복사본·새 폴더처럼 되돌릴 때 지우는 항목)
pub fn stamp(path: &str, deep: bool) -> Option<Stamp> {
    let info = file_info(path)?;
    let id = id_of(&info);
    let dir = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let link = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
    let tree = if !deep {
        0
    } else if dir && !link {
        tree_hash(std::path::Path::new(path))?
    } else {
        let mut h = DefaultHasher::new();
        ((info.nFileSizeHigh as u64) << 32 | info.nFileSizeLow as u64).hash(&mut h);
        (info.ftLastWriteTime.dwHighDateTime, info.ftLastWriteTime.dwLowDateTime).hash(&mut h);
        h.finish()
    };
    Some(Stamp { id, tree })
}

/// 폴더 안 모든 항목(이름·크기·만든/고친 시각)을 이름순으로 훑은 값. 연결(정션·심볼릭 링크) 안으로는 들어가지 않는다.
/// 크기와 시각은 항목을 직접 열어 읽는다: 폴더 목록에 적힌 값은 복사 직후 잠시 옛 값일 수 있어, 그것으로 표식을 뜨면
/// 아무것도 바뀌지 않았는데도 되돌릴 때 달라진 것으로 보인다
fn tree_hash(root: &std::path::Path) -> Option<u64> {
    let mut h = DefaultHasher::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // 목록에서는 이름만 남겨 정렬·경로 조립·해시에 함께 쓴다. 속성은 아래에서 새로 읽는다
        let mut names: Vec<_> = std::fs::read_dir(&dir).ok()?.map(|entry| entry.map(|e| e.file_name())).collect::<std::io::Result<_>>().ok()?;
        names.sort();
        for name in names {
            let path = dir.join(&name);
            let info = file_info(&path.to_string_lossy())?;
            name.hash(&mut h);
            ((info.nFileSizeHigh as u64) << 32 | info.nFileSizeLow as u64).hash(&mut h);
            (info.ftLastWriteTime.dwHighDateTime, info.ftLastWriteTime.dwLowDateTime).hash(&mut h);
            (info.ftCreationTime.dwHighDateTime, info.ftCreationTime.dwLowDateTime).hash(&mut h);
            let sub = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0;
            sub.hash(&mut h);
            if sub {
                stack.push(path);
            }
        }
        // 폴더 경계: 항목이 다른 폴더로 옮겨 가도 값이 달라지게
        u8::MAX.hash(&mut h);
    }
    Some(h.finish())
}

/// 같은 작업에서 폴더와 그 안 항목이 함께 알려 오면 맨 위 항목만 남긴다.
/// 합쳐진 폴더는 빼고, 그 안에 새로 들어간 항목을 맨 위로 본다
fn top_level(done: &[Done]) -> Vec<&Done> {
    let whole = |d: &&Done| !matches!(d, Done::Merged { .. });
    let keys: HashSet<String> = done.iter().filter(whole).map(|d| d.key().to_lowercase()).collect();
    done.iter()
        .filter(whole)
        .filter(|d| {
            let mut p = util::parent(d.key());
            while let Some(dir) = p {
                if keys.contains(&dir.to_lowercase()) {
                    return false;
                }
                p = util::parent(&dir);
            }
            true
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Undo {
    Rename { now: String, name: String, stamp: Stamp },
    /// (지금 위치, 원래 위치, 옮긴 직후 표식)
    Move(Vec<(String, String, Stamp)>),
    /// (만들어진 복사본, 복사 직후 표식)
    Copy(Vec<(String, Stamp)>),
    /// 압축하기·압축 풀기로 만든 것 (만든 직후 표식). name은 "압축"이나 "압축 풀기" (sakadu::pack::Work::name)
    Packed { name: &'static str, items: Vec<(String, Stamp)> },
    /// (휴지통 항목, 원래 경로)
    Recycle(Vec<(String, String)>),
    /// 새 폴더 (만든 직후 표식)
    Create(String, Stamp),
    /// 숨기기(hide)·숨김 풀기 (#191): 실제로 바꾼 항목만 (경로, 파일 번호). 되돌릴 때는 그 번호의 항목이 아직 바꾼 그대로인지
    /// 바꾸면서 본다 (crate::hide::undo). 일부만 숨긴 것을 숨겼으면 원래 숨어 있던 것은 들어 있지 않아 그대로 남는다
    Hidden { hide: bool, items: Vec<(String, FileId)> },
}

/// Ctrl+Z를 실행한 결과
#[derive(Debug, Default)]
pub struct Undone {
    pub done: usize,
    /// 되돌리며 옮긴 항목의 (옮기기 전 경로, 되돌려 놓은 경로): 맨 위 고정이 따라간다
    pub moved: Vec<(String, String)>,
    /// 그사이 바뀌었거나 없어져서 건드리지 않은 항목
    pub changed: Vec<String>,
    /// 실패하거나 취소돼 처리하지 못한 항목. 다시 Ctrl+Z로 시도할 수 있게 기록으로 되돌려 놓는다
    pub retry: Option<Undo>,
}

impl Undone {
    /// 되돌린 항목을 한 번만 모아 고정이 따라갈 경로와 다시 시도할 기록에 함께 쓴다.
    /// 없어진 항목은 다시 시도하지 않지만, 되돌린 수와 옮긴 경로에도 넣지 않는다
    pub fn finish(&mut self, todo: &Undo, handled: &[String], gone: &[String]) {
        self.done = handled.len();
        let mut paths: HashSet<_> = handled.iter().map(|p| p.to_lowercase()).collect();
        self.moved = todo.moves_back(&paths);
        paths.extend(gone.iter().map(|p| p.to_lowercase()));
        self.retry = todo.left_after(&paths);
    }
}

/// 옮기거나 이름을 바꾼 항목의 (원래 경로, 새 경로). 폴더 안 항목까지 하나씩 알려 오면 맨 위 항목만.
/// 맨 위 고정(tops)이 따라가는 데 쓴다.
/// 같은 이름 폴더에 합쳐진 폴더는 넣지 않는다 (그 안에 새로 들어간 항목만): 되돌리기는 그 항목들만 돌려놓으므로,
/// 폴더의 고정을 통째로 옮기면 돌아오지 못하고 받은 폴더에 원래 있던 고정과 섞인다. 고정은 원래 폴더에 남아 되돌리면 그대로 살아난다
/// 되돌리기용 표식을 얻지 못한 항목도 고정은 따라간다. 두 기록에 쓸 맨 위 항목을 한 번만 가린다
pub fn history(done: &[Done], stamp: impl Fn(&str, bool) -> Option<Stamp>) -> (Vec<(String, String)>, Option<Undo>) {
    let top = top_level(done);
    let moved = top
        .iter()
        .filter_map(|d| match d {
            Done::Renamed { from, to } | Done::Moved { from, to } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect();
    (moved, Undo::from_top(top, stamp))
}

impl Undo {
    /// 이 기록을 되돌리면 옮겨지는 항목의 (지금 경로, 되돌린 뒤의 경로). handled는 실제로 되돌린 항목(지금 경로)
    fn moves_back(&self, handled: &HashSet<String>) -> Vec<(String, String)> {
        let did = |now: &str| handled.contains(&now.to_lowercase());
        match self {
            Undo::Rename { now, name, .. } if did(now) => util::parent(now).map(|d| (now.clone(), util::join(&d, name))).into_iter().collect(),
            Undo::Move(moves) => moves.iter().filter(|(now, ..)| did(now)).map(|(now, was, _)| (now.clone(), was.clone())).collect(),
            _ => Vec::new(),
        }
    }

    /// 셸이 알려 준 결과로 되돌리기 기록을 만든다. 작업 직후 표식을 뜨지 못한 항목은 되돌릴 때 확인할 수 없으므로 빼 둔다
    fn from_top(top: Vec<&Done>, stamp: impl Fn(&str, bool) -> Option<Stamp>) -> Option<Undo> {
        let mut moves = Vec::new();
        let mut copies = Vec::new();
        let mut recycled = Vec::new();
        for d in top {
            match d {
                Done::Renamed { from, to } => {
                    return stamp(to, false).map(|s| Undo::Rename { now: to.clone(), name: util::file_name(from).to_string(), stamp: s });
                }
                Done::Moved { from, to } => moves.extend(stamp(to, false).map(|s| (to.clone(), from.clone(), s))),
                Done::Copied { to } => copies.extend(stamp(to, true).map(|s| (to.clone(), s))),
                Done::Recycled { from, item } => recycled.push((item.clone(), from.clone())),
                Done::Merged { .. } | Done::Deleted { .. } => {}
            }
        }
        if !moves.is_empty() {
            Some(Undo::Move(moves))
        } else if !copies.is_empty() {
            Some(Undo::Copy(copies))
        } else if !recycled.is_empty() {
            Some(Undo::Recycle(recycled))
        } else {
            None
        }
    }

    #[cfg(test)]
    pub fn from_done(done: &[Done], stamp: impl Fn(&str, bool) -> Option<Stamp>) -> Option<Undo> {
        history(done, stamp).1
    }

    pub fn describe(&self) -> String {
        match self {
            Undo::Rename { now, name, .. } => format!("이름 바꾸기 되돌림: ‘{}’ → ‘{name}’", util::file_name(now)),
            Undo::Move(v) => format!("이동 {}개 되돌림 (원래 자리로)", v.len()),
            Undo::Copy(v) => format!("복사 {}개 되돌림 (복사본은 휴지통으로)", v.len()),
            Undo::Packed { name, .. } => format!("{name} 되돌림 (만든 것은 휴지통으로)"),
            Undo::Recycle(v) => format!("삭제 {}개 되돌림 (휴지통에서 복원)", v.len()),
            Undo::Create(p, _) => format!("‘{}’ 만들기 되돌림 (휴지통으로)", util::file_name(p)),
            Undo::Hidden { hide: true, items } => format!("숨기기 {}개 되돌림", items.len()),
            Undo::Hidden { hide: false, items } => format!("숨김 풀기 {}개 되돌림", items.len()),
        }
    }

    /// 작업이 끝났을 때 알림에 쓸 말 (되돌리기 단추와 함께). 이름 바꾸기·새 폴더는 결과가 바로 보이니 알리지 않는다.
    /// 압축의 글은 결과(뺀 것, 실패)와 함께 따로 온다 (shell::Packed)
    pub fn done_text(&self) -> Option<String> {
        let n = |len: usize| util::grouped(len as u64);
        match self {
            Undo::Move(v) => Some(format!("{}개를 옮겼어요", n(v.len()))),
            Undo::Copy(v) => Some(format!("{}개를 복사했어요", n(v.len()))),
            Undo::Recycle(v) => Some(format!("{}개를 휴지통으로 옮겼어요", n(v.len()))),
            Undo::Hidden { hide: true, items } => Some(format!("{}개를 숨겼어요", n(items.len()))),
            Undo::Hidden { hide: false, items } => Some(format!("{}개의 숨김을 풀었어요", n(items.len()))),
            Undo::Rename { .. } | Undo::Create(..) | Undo::Packed { .. } => None,
        }
    }

    /// 되돌리면 내용이 바뀌는 폴더들 (지금 자리와 원래 자리의 폴더)
    pub fn dirs(&self) -> Vec<String> {
        let paths: Vec<&str> = match self {
            Undo::Rename { now, .. } | Undo::Create(now, _) => vec![now],
            Undo::Move(v) => v.iter().flat_map(|(now, was, _)| [now.as_str(), was.as_str()]).collect(),
            Undo::Copy(v) | Undo::Packed { items: v, .. } => v.iter().map(|(p, _)| p.as_str()).collect(),
            Undo::Recycle(v) => v.iter().map(|(_, was)| was.as_str()).collect(),
            Undo::Hidden { items, .. } => items.iter().map(|(p, _)| p.as_str()).collect(),
        };
        paths.into_iter().filter_map(util::parent).collect()
    }

    pub fn len(&self) -> usize {
        match self {
            Undo::Rename { .. } | Undo::Create(..) => 1,
            Undo::Move(v) => v.len(),
            Undo::Copy(v) | Undo::Packed { items: v, .. } => v.len(),
            Undo::Recycle(v) => v.len(),
            Undo::Hidden { items, .. } => items.len(),
        }
    }

    /// 작업 직후 그대로인 항목만 남긴 기록과, 그사이 바뀐 항목(경로)으로 나눈다.
    /// 경로만 보고 지우면 다른 앱이 넣어 둔 자료나 같은 이름으로 바뀐 파일까지 휴지통으로 가기 때문이다
    pub fn verified(&self, stamp: impl Fn(&str, bool) -> Option<Stamp>) -> (Option<Undo>, Vec<String>) {
        let mut changed = Vec::new();
        let mut same = |p: &str, deep: bool, s: &Stamp| {
            let ok = stamp(p, deep).as_ref() == Some(s);
            if !ok {
                changed.push(p.to_string());
            }
            ok
        };
        let todo = match self {
            Undo::Rename { now, stamp: s, .. } => same(now, false, s).then(|| self.clone()),
            Undo::Create(p, s) => same(p, true, s).then(|| self.clone()),
            Undo::Move(v) => {
                let keep: Vec<_> = v.iter().filter(|(now, _, s)| same(now, false, s)).cloned().collect();
                (!keep.is_empty()).then_some(Undo::Move(keep))
            }
            Undo::Copy(v) => {
                let keep: Vec<_> = v.iter().filter(|(p, s)| same(p, true, s)).cloned().collect();
                (!keep.is_empty()).then_some(Undo::Copy(keep))
            }
            Undo::Packed { name, items } => {
                let items: Vec<_> = items.iter().filter(|(p, s)| same(p, true, s)).cloned().collect();
                (!items.is_empty()).then_some(Undo::Packed { name, items })
            }
            // 휴지통 복원은 아무것도 지우지 않는다. 원래 자리에 같은 이름이 있으면 셸이 물어본다
            // 숨김은 되돌리면서 항목마다 본다 (같은 번호의 항목이고 숨김이 아직 바꾼 그대로인지: crate::hide::undo)
            Undo::Recycle(_) | Undo::Hidden { .. } => Some(self.clone()),
        };
        (todo, changed)
    }

    /// handled(처리된 항목 경로)에 없는 항목만 남긴 기록
    fn left_after(&self, handled: &HashSet<String>) -> Option<Undo> {
        let done = |p: &str| handled.contains(&p.to_lowercase());
        let left = match self {
            Undo::Rename { now, .. } | Undo::Create(now, _) => (!done(now)).then(|| self.clone()),
            Undo::Move(v) => Some(Undo::Move(v.iter().filter(|(now, ..)| !done(now)).cloned().collect())),
            Undo::Copy(v) => Some(Undo::Copy(v.iter().filter(|(p, _)| !done(p)).cloned().collect())),
            Undo::Packed { name, items } => Some(Undo::Packed { name, items: items.iter().filter(|(p, _)| !done(p)).cloned().collect() }),
            Undo::Recycle(v) => Some(Undo::Recycle(v.iter().filter(|(bin, _)| !done(bin)).cloned().collect())),
            Undo::Hidden { hide, items } => Some(Undo::Hidden { hide: *hide, items: items.iter().filter(|(p, _)| !done(p)).cloned().collect() }),
        };
        left.filter(|u| u.len() > 0)
    }
}

/// 잘라내기 목록 중 실제로 옮겨지지 않은 파일 (클립보드 순서 유지).
/// 같은 폴더라 보내지 않았거나, 취소·실패·건너뛴 파일은 다시 붙여넣을 수 있게 남긴다
pub fn not_moved(clip: &[String], done: &[Done]) -> Vec<String> {
    let moved: HashSet<String> = done.iter().filter(|d| matches!(d, Done::Moved { .. } | Done::Merged { from: Some(_), .. })).map(|d| d.source().to_lowercase()).collect();
    clip.iter().filter(|p| !moved.contains(&p.to_lowercase())).cloned().collect()
}

/// 셸이 알려 온 결과 코드가 "정말 만들었거나 옮겼다"인지. 성공 코드라도 충돌 창에서 건너뛴 것(USER_IGNORED)이나
/// 이미 되어 있던 것(ALREADY_DONE), 하지 않은 것(S_FALSE·NOT_HANDLED)은 아니다: 그때 알려 오는 항목은 원래 있던 것이라
/// 되돌리기 기록에 넣으면 Ctrl+Z가 사용자의 원래 파일을 치운다
fn made(hr: HRESULT) -> bool {
    hr.is_ok() && ![HRESULT(1), COPYENGINE_S_NOT_HANDLED, COPYENGINE_S_USER_IGNORED, COPYENGINE_S_ALREADY_DONE].contains(&hr)
}

/// IFileOperation 진행 알림을 받아 결과만 모은다
#[implement(IFileOperationProgressSink)]
pub struct Sink {
    pub done: RefCell<Vec<Done>>,
    /// 복사·이동하기 전에 이미 있던 대상 폴더들 (소문자 경로). 여기로 들어간 폴더는 합쳐진 것이다
    merging: RefCell<HashSet<String>>,
}

impl Sink {
    pub fn new() -> Sink {
        Sink { done: RefCell::new(Vec::new()), merging: RefCell::new(HashSet::new()) }
    }

    fn record(&self, hr: HRESULT, item: Ref<IShellItem>, created: Ref<IShellItem>, make: impl FnOnce(String, String) -> Done) {
        if !made(hr) {
            return;
        }
        let (Ok(item), Ok(created)) = (item.ok(), created.ok()) else { return };
        if let (Some(from), Some(to)) = (name_of(item, SIGDN_FILESYSPATH), name_of(created, SIGDN_FILESYSPATH)) {
            let d = if self.merged(&to) { Done::Merged { from: Some(from), to } } else { make(from, to) };
            self.done.borrow_mut().push(d);
        }
    }

    /// 복사·이동 직전: 대상 폴더에 같은 이름의 폴더가 이미 있으면 적어 둔다 (셸이 묻지 않고 합친다)
    fn note_existing(&self, item: Ref<IShellItem>, dest: Ref<IShellItem>, new_name: &PCWSTR) {
        let (Ok(item), Ok(dest)) = (item.ok(), dest.ok()) else { return };
        let Some(dir) = name_of(dest, SIGDN_FILESYSPATH) else { return };
        let given = if new_name.is_null() { None } else { unsafe { new_name.to_string() }.ok().filter(|n| !n.is_empty()) };
        // 압축 파일 안의 항목처럼 파일 경로가 없는 원본은 부모 폴더 안에서의 이름을 쓴다 (꺼내면 그 이름으로 생긴다)
        let name = given
            .or_else(|| name_of(item, SIGDN_FILESYSPATH).map(|p| util::file_name(&p).to_string()))
            .or_else(|| name_of(item, SIGDN_PARENTRELATIVEPARSING).filter(|n| !n.is_empty() && !n.contains(['\\', '/'])));
        let Some(name) = name else { return };
        let to = util::join(&dir, &name);
        if std::fs::symlink_metadata(&to).is_ok_and(|m| m.is_dir()) {
            self.merging.borrow_mut().insert(to.to_lowercase());
        }
    }

    fn merged(&self, to: &str) -> bool {
        self.merging.borrow().contains(&to.to_lowercase())
    }
}

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _hr: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _f: u32, _i: Ref<IShellItem>, _n: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _f: u32, item: Ref<IShellItem>, _n: &PCWSTR, hr: HRESULT, created: Ref<IShellItem>) -> Result<()> {
        self.record(hr, item, created, |from, to| Done::Renamed { from, to });
        Ok(())
    }
    fn PreMoveItem(&self, _f: u32, item: Ref<IShellItem>, dest: Ref<IShellItem>, name: &PCWSTR) -> Result<()> {
        self.note_existing(item, dest, name);
        Ok(())
    }
    fn PostMoveItem(&self, _f: u32, item: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR, hr: HRESULT, created: Ref<IShellItem>) -> Result<()> {
        self.record(hr, item, created, |from, to| Done::Moved { from, to });
        Ok(())
    }
    fn PreCopyItem(&self, _f: u32, item: Ref<IShellItem>, dest: Ref<IShellItem>, name: &PCWSTR) -> Result<()> {
        self.note_existing(item, dest, name);
        Ok(())
    }
    fn PostCopyItem(&self, _f: u32, _item: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR, hr: HRESULT, created: Ref<IShellItem>) -> Result<()> {
        // 복사는 만든 사본만 알면 되돌릴 수 있다 (압축 파일 안에서 꺼낸 원본에는 파일 경로가 없다)
        if made(hr)
            && let Ok(created) = created.ok()
            && let Some(to) = name_of(created, SIGDN_FILESYSPATH)
        {
            let d = if self.merged(&to) { Done::Merged { from: None, to } } else { Done::Copied { to } };
            self.done.borrow_mut().push(d);
        }
        Ok(())
    }
    fn PreDeleteItem(&self, _f: u32, _i: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _f: u32, item: Ref<IShellItem>, hr: HRESULT, created: Ref<IShellItem>) -> Result<()> {
        // 휴지통 없이 지운 것(NAS·USB)은 created가 없다: 되돌릴 수는 없지만 지운 것은 맞으니 그렇게 적는다
        if made(hr)
            && let Ok(item) = item.ok()
            && let Some(from) = name_of(item, SIGDN_FILESYSPATH)
        {
            let d = match created.ok().ok().and_then(|c| name_of(c, SIGDN_FILESYSPATH)) {
                Some(bin) => Done::Recycled { from, item: bin },
                None => Done::Deleted { from },
            };
            self.done.borrow_mut().push(d);
        }
        Ok(())
    }
    fn PreNewItem(&self, _f: u32, _d: Ref<IShellItem>, _n: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _f: u32, _d: Ref<IShellItem>, _n: &PCWSTR, _t: &PCWSTR, _a: u32, _hr: HRESULT, _i: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _total: u32, _done: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 충돌 창에서 건너뛰었거나 하지 않은 항목은 "만들었다"로 치지 않는다 (알려 오는 항목이 원래 있던 파일이라서)
    #[test]
    fn skipped_or_untouched_items_do_not_count_as_made() {
        assert!(made(HRESULT(0)));
        assert!(made(COPYENGINE_S_MERGE) && made(COPYENGINE_S_KEEP_BOTH) && made(COPYENGINE_S_COLLISIONRESOLVED));
        assert!(!made(COPYENGINE_S_USER_IGNORED) && !made(COPYENGINE_S_ALREADY_DONE) && !made(COPYENGINE_S_NOT_HANDLED) && !made(HRESULT(1)));
        assert!(!made(HRESULT(0x8007_0005_u32 as i32)));
    }

    fn finished(todo: &Undo, handled: &[String]) -> Undone {
        let mut out = Undone::default();
        out.finish(todo, handled, &[]);
        out
    }

    /// 맨 위 고정이 따라갈 경로: 이름 바꾸기·옮기기의 맨 위 항목. 복사·휴지통·합쳐진 폴더는 아니다.
    /// 되돌리기는 실제로 되돌린 항목만 반대 방향으로
    #[test]
    fn moves_list_what_pins_follow() {
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        let done = [
            Done::Renamed { from: "C:\\a\\초안.txt".into(), to: "C:\\a\\최종.txt".into() },
            Done::Moved { from: "C:\\a\\폴더".into(), to: "D:\\b\\폴더".into() },
            Done::Moved { from: "C:\\a\\폴더\\안.txt".into(), to: "D:\\b\\폴더\\안.txt".into() },
            Done::Copied { to: "D:\\b\\복사.txt".into() },
            Done::Recycled { from: "C:\\a\\버림.txt".into(), item: "C:\\$Recycle.Bin\\x".into() },
            Done::Merged { from: Some("C:\\a\\합침".into()), to: "D:\\b\\합침".into() },
            Done::Merged { from: None, to: "D:\\b\\복사 합침".into() },
            Done::Moved { from: "C:\\a\\합침\\새.txt".into(), to: "D:\\b\\합침\\새.txt".into() },
        ];
        let (moved, undo) = history(&done, |_, _| None);
        assert!(undo.is_none(), "without a stamp only the pins follow");
        assert_eq!(moved, [pair("C:\\a\\초안.txt", "C:\\a\\최종.txt"), pair("C:\\a\\폴더", "D:\\b\\폴더"), pair("C:\\a\\합침\\새.txt", "D:\\b\\합침\\새.txt")]);

        let s = Stamp::default();
        let rename = Undo::Rename { now: "C:\\a\\최종.txt".into(), name: "초안.txt".into(), stamp: s };
        assert_eq!(finished(&rename, &["c:\\A\\최종.txt".to_string()]).moved, [pair("C:\\a\\최종.txt", "C:\\a\\초안.txt")]);
        assert!(finished(&rename, &[]).moved.is_empty(), "nothing was undone");
        let moved = Undo::Move(vec![("D:\\b\\x".into(), "C:\\a\\x".into(), s), ("D:\\b\\y".into(), "C:\\a\\y".into(), s)]);
        assert_eq!(finished(&moved, &["D:\\b\\y".to_string()]).moved, [pair("D:\\b\\y", "C:\\a\\y")]);
        assert!(finished(&Undo::Copy(vec![("D:\\b\\x".into(), s)]), &["D:\\b\\x".to_string()]).moved.is_empty());
    }

    /// 휴지통 없이 지운 것은 처리된 것으로 남지만 되돌리기 기록에는 들어가지 않는다
    #[test]
    fn a_permanent_delete_is_handled_but_not_undoable() {
        let done = [Done::Deleted { from: "\\\\nas\\s\\a.txt".into() }];
        assert_eq!(done[0].source(), "\\\\nas\\s\\a.txt");
        assert!(Undo::from_done(&done, |_, _| Some(Stamp::default())).is_none());
    }

    /// 합쳐진 폴더는 기록하지 않고 그 안에 새로 들어간 항목만 기록한다. 잘라낸 원본은 옮겨진 것으로 친다
    #[test]
    fn a_merged_folder_is_not_recorded_as_a_whole() {
        let d = |from: &str, to: &str| Done::Moved { from: from.into(), to: to.into() };
        let done = [
            Done::Merged { from: Some("C:\\s\\A".into()), to: "D:\\d\\A".into() },
            d("C:\\s\\A\\new.txt", "D:\\d\\A\\new.txt"),
            d("C:\\s\\A\\sub", "D:\\d\\A\\sub"),
            d("C:\\s\\A\\sub\\deep.txt", "D:\\d\\A\\sub\\deep.txt"),
        ];
        let u = Undo::from_done(&done, |_, _| Some(Stamp::default())).unwrap();
        let Undo::Move(v) = &u else { panic!("{u:?}") };
        let now: Vec<&str> = v.iter().map(|(now, ..)| now.as_str()).collect();
        assert_eq!(now, ["D:\\d\\A\\new.txt", "D:\\d\\A\\sub"]);
        assert!(not_moved(&["C:\\s\\A".to_string(), "C:\\s\\B".to_string()], &done) == ["C:\\s\\B"]);
        // 복사로 합쳐진 폴더: 안의 복사본만
        let done = [Done::Merged { from: None, to: "D:\\d\\A".into() }, Done::Copied { to: "D:\\d\\A\\new.txt".into() }];
        assert_eq!(Undo::from_done(&done, |_, _| Some(Stamp::default())).unwrap().len(), 1);
        // 합쳐지기만 하고 새로 들어간 것이 없으면 되돌릴 것도 없다
        assert_eq!(Undo::from_done(&[Done::Merged { from: None, to: "D:\\d\\A".into() }], |_, _| Some(Stamp::default())), None);
    }

    fn any_stamp(_: &str, _: bool) -> Option<Stamp> {
        Some(Stamp::default())
    }

    /// 파일 번호는 이름을 바꾸거나 다른 폴더로 옮겨도 그대로라, 옛 경로를 단서로 새 경로를 찾는다 (임시 폴더가 NTFS인 PC)
    #[test]
    fn finds_a_moved_file_by_its_id() {
        let dir = std::env::temp_dir().join(format!("sakadu-fileid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let a = dir.join("a.txt");
        std::fs::write(&a, b"x").unwrap();
        let old = a.to_string_lossy().to_string();
        let id = file_id(&old).expect("id of a.txt");
        std::fs::rename(&a, dir.join("sub").join("b.txt")).unwrap();
        let found = path_of_file_id(&old, id);
        std::fs::remove_dir_all(&dir).unwrap();
        let found = found.expect("found by id").to_lowercase();
        assert!(found.ends_with("\\sub\\b.txt") && !found.starts_with("\\\\?"), "{found}");
        assert_eq!(path_of_file_id(&old, id), None, "a deleted file is not found");
    }

    #[test]
    fn groups_results_into_one_undo() {
        let s = Stamp::default();
        let d = vec![Done::Moved { from: "C:\\a\\x".into(), to: "D:\\x".into() }, Done::Moved { from: "C:\\a\\y".into(), to: "D:\\y".into() }];
        assert_eq!(Undo::from_done(&d, any_stamp), Some(Undo::Move(vec![("D:\\x".into(), "C:\\a\\x".into(), s), ("D:\\y".into(), "C:\\a\\y".into(), s)])));
        let r = vec![Done::Renamed { from: "C:\\a\\old.txt".into(), to: "C:\\a\\new.txt".into() }];
        assert_eq!(Undo::from_done(&r, any_stamp), Some(Undo::Rename { now: "C:\\a\\new.txt".into(), name: "old.txt".into(), stamp: s }));
        assert_eq!(Undo::from_done(&[], any_stamp), None);
        // 폴더 안 항목까지 알려 와도 폴더 하나만 기록한다
        let nested = vec![Done::Copied { to: "D:\\f".into() }, Done::Copied { to: "D:\\f\\a.txt".into() }, Done::Copied { to: "D:\\g.txt".into() }];
        assert_eq!(Undo::from_done(&nested, any_stamp), Some(Undo::Copy(vec![("D:\\f".into(), s), ("D:\\g.txt".into(), s)])));
        // 표식을 뜨지 못한 복사본은 기록하지 않는다 (나중에 확인할 수 없음)
        assert_eq!(Undo::from_done(&nested, |_, _| None), None);
    }

    /// 숨기기 기록: 알림 말, 되돌리면 바뀌는 폴더, 다시 시도할 항목
    #[test]
    fn a_hide_record_reads_and_retries() {
        let u = Undo::Hidden { hide: true, items: vec![("C:\\a\\x.txt".into(), (1, 2)), ("C:\\a\\y.txt".into(), (1, 3)), ("D:\\b\\z".into(), (4, 5))] };
        assert_eq!(u.len(), 3);
        assert_eq!(u.done_text().as_deref(), Some("3개를 숨겼어요"));
        assert_eq!(u.describe(), "숨기기 3개 되돌림");
        assert_eq!(u.dirs(), ["C:\\a", "C:\\a", "D:\\b"]);
        assert_eq!(u.verified(|_, _| None), (Some(u.clone()), Vec::new()), "checked item by item while undoing");
        assert_eq!(finished(&u, &["c:\\A\\x.txt".into(), "D:\\b\\z".into()]).retry, Some(Undo::Hidden { hide: true, items: vec![("C:\\a\\y.txt".into(), (1, 3))] }));
        assert_eq!(finished(&u, &["C:\\a\\x.txt".into(), "C:\\a\\y.txt".into(), "D:\\b\\z".into()]).retry, None);
        assert!(finished(&u, &["C:\\a\\x.txt".into()]).moved.is_empty());
        let shown = Undo::Hidden { hide: false, items: vec![("C:\\a\\x.txt".into(), (1, 2))] };
        assert_eq!(shown.done_text().as_deref(), Some("1개의 숨김을 풀었어요"));
        assert_eq!(shown.describe(), "숨김 풀기 1개 되돌림");
    }

    #[test]
    fn failed_items_stay_for_retry() {
        let s = Stamp::default();
        let u = Undo::Copy(vec![("D:\\a".into(), s), ("D:\\b".into(), s), ("D:\\c".into(), s)]);
        assert_eq!(finished(&u, &["d:\\A".into(), "D:\\c".into()]).retry, Some(Undo::Copy(vec![("D:\\b".into(), s)])));
        assert_eq!(finished(&u, &["D:\\a".into(), "D:\\b".into(), "D:\\c".into()]).retry, None);
    }

    #[test]
    fn missing_items_do_not_count_as_restored_or_stay_for_retry() {
        let mut out = Undone::default();
        let recycle = Undo::Recycle(vec![("bin-a".into(), "a".into()), ("bin-b".into(), "b".into()), ("bin-c".into(), "c".into())]);
        out.finish(&recycle, &["BIN-A".into()], &["bin-B".into()]);
        assert_eq!(out.done, 1);
        assert!(out.moved.is_empty());
        assert_eq!(out.retry, Some(Undo::Recycle(vec![("bin-c".into(), "c".into())])));
    }

    #[test]
    fn cut_keeps_files_that_did_not_move() {
        let clip: Vec<String> = vec!["C:\\s\\a".into(), "C:\\s\\b".into(), "C:\\s\\c".into()];
        let done = vec![Done::Moved { from: "C:\\S\\A".into(), to: "D:\\a".into() }, Done::Copied { to: "D:\\b".into() }];
        assert_eq!(not_moved(&clip, &done), ["C:\\s\\b", "C:\\s\\c"]);
        assert!(not_moved(&clip[..1], &done).is_empty());
    }

    /// 회귀: 되돌리기는 작업 직후 그대로인 항목만 지운다.
    /// 새 폴더에 다른 앱이 자료를 넣었거나, 복사본이 같은 이름의 다른 파일로 바뀌었으면 건드리지 않는다
    #[test]
    fn undo_leaves_items_changed_since() {
        let base = std::env::temp_dir().join(format!("sakadu-undo-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let p = |n: &str| base.join(n).to_string_lossy().into_owned();
        std::fs::create_dir(base.join("새 폴더")).unwrap();
        std::fs::create_dir(base.join("빈 폴더")).unwrap();
        std::fs::write(base.join("copy1.txt"), b"one").unwrap();
        std::fs::write(base.join("copy2.txt"), b"two").unwrap();
        std::fs::create_dir_all(base.join("copied\\sub")).unwrap();
        std::fs::write(base.join("copied\\sub\\a.txt"), b"a").unwrap();

        let created = Undo::Create(p("새 폴더"), stamp(&p("새 폴더"), true).unwrap());
        let untouched = Undo::Create(p("빈 폴더"), stamp(&p("빈 폴더"), true).unwrap());
        let copies = Undo::Copy(["copy1.txt", "copy2.txt", "copied"].iter().map(|n| (p(n), stamp(&p(n), true).unwrap())).collect());

        // 다른 앱이 새 폴더에 자료를 넣고, 복사본 하나를 같은 이름의 다른 파일로 바꾸고, 복사한 폴더 깊은 곳에 파일을 더한다
        std::fs::write(base.join("새 폴더\\받은 자료.txt"), b"keep me").unwrap();
        std::fs::remove_file(base.join("copy2.txt")).unwrap();
        std::fs::write(base.join("copy2.txt"), b"different").unwrap();
        std::fs::write(base.join("copied\\sub\\new.txt"), b"new").unwrap();

        // 압축하기·압축 풀기로 만든 것도 같다: 그대로인 것만 되돌리고, 되돌린 것은 다시 시도할 기록에서 빠진다
        let packed = Undo::Packed { name: "압축 풀기", items: vec![(p("copy1.txt"), stamp(&p("copy1.txt"), true).unwrap()), (p("copy2.txt"), Stamp::default())] };
        assert_eq!((packed.len(), packed.describe().as_str(), packed.dirs()[0].as_str()), (2, "압축 풀기 되돌림 (만든 것은 휴지통으로)", &*base.to_string_lossy()));
        let (todo, changed) = packed.verified(stamp);
        assert_eq!((todo.map(|u| u.len()), changed), (Some(1), vec![p("copy2.txt")]));
        assert_eq!(finished(&packed, &[p("COPY1.txt")]).retry.map(|u| u.len()), Some(1));

        let (todo, changed) = created.verified(stamp);
        assert_eq!(todo, None);
        assert_eq!(changed, [p("새 폴더")]);
        let (todo, changed) = untouched.verified(stamp);
        assert_eq!(todo, Some(untouched.clone()));
        assert!(changed.is_empty());
        let (todo, changed) = copies.verified(stamp);
        assert_eq!(todo.map(|u| u.len()), Some(1));
        assert_eq!(changed, [p("copy2.txt"), p("copied")]);
        // 없어진 항목도 건드리지 않는다
        std::fs::remove_dir(base.join("빈 폴더")).unwrap();
        assert_eq!(untouched.verified(stamp).0, None);

        let _ = std::fs::remove_dir_all(&base);
    }
}
