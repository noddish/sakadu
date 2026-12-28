//! 맥 앱(mac-app/)의 파일 작업 창구: 화면이 맡긴 일을 작업(super::Job)으로 바꿔 실행하고, 무엇을 알릴지·무엇을 고를지와
//! 되돌리기 기록을 정한다. 알림 문구와 되돌리기 규칙은 예전 맥 시제품(src/mac/app.rs의 on_op_done, finish_batch)과 같다.
//! 화면은 이 창구를 뒷줄 하나에서 한 번에 하나씩 부르고, 돌려받은 결과(Outcome)대로 알리고 고른다.
//! 목록은 폴더 감시가 다시 읽는다

use super::{Done, Fail, Job, run};
use crate::fileops::{self, Crossed, HiddenItem, UNDO_MAX, Undo};
use crate::pack::{self, Work};
use crate::util;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// 여러 개를 하는 일(붙여넣기·끌어 놓기·복제)의 진행. 일하는 뒷줄이 적고, 화면이 다른 줄에서 읽고 그만두라고 알린다
/// (창구는 일하는 동안 잠겨 있어 따로 둔다). 개수로 센다: 하나를 하는 도중에는 멈추지 않는다
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicUsize,
    /// 0이면 하고 있는 일이 없다
    total: AtomicUsize,
    /// 개수가 아니라 백분율로 센다 (압축하기·압축 풀기. 그만두면 하던 것도 바로 멈춘다)
    percent: AtomicBool,
    stop: AtomicBool,
    /// 시험: 이만큼 하고 나면 그만두라는 신호가 온 것으로 친다 (0이면 쓰지 않는다)
    #[cfg(test)]
    stop_after: AtomicUsize,
}

impl Progress {
    /// 지금 하는 일의 (한 개수, 전체 개수). 하는 일이 없으면 None
    pub fn get(&self) -> Option<(usize, usize)> {
        match self.total.load(Ordering::Relaxed) {
            0 => None,
            total => Some((self.done.load(Ordering::Relaxed).min(total), total)),
        }
    }

    /// 지금 하는 일의 진행이 백분율인지 (압축하기·압축 풀기)
    pub fn is_percent(&self) -> bool {
        self.percent.load(Ordering::Relaxed)
    }

    /// 지금 하는 일을 그만두라고 알린다: 하던 하나까지만 하고 남은 것은 하지 않는다. 하는 일이 없으면 아무 일도 없다
    pub fn cancel(&self) {
        if self.total.load(Ordering::Relaxed) != 0 {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    fn begin(&self, total: usize) {
        self.stop.store(false, Ordering::Relaxed);
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    fn step(&self) {
        let _done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        #[cfg(test)]
        if _done == self.stop_after.load(Ordering::Relaxed) {
            self.cancel();
        }
    }

    /// 백분율로 세는 일을 시작한다
    fn begin_percent(&self) {
        self.percent.store(true, Ordering::Relaxed);
        self.begin(100);
    }

    fn set_percent(&self, percent: u8) {
        self.done.store(percent.into(), Ordering::Relaxed);
        #[cfg(test)]
        if self.stop_after.load(Ordering::Relaxed) != 0 {
            self.cancel();
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn end(&self) {
        self.total.store(0, Ordering::Relaxed);
        self.percent.store(false, Ordering::Relaxed);
        self.stop.store(false, Ordering::Relaxed);
    }
}

/// 붙여넣기: 복사(⌘V)인지 옮기기(⌥⌘V)인지
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paste {
    Copy,
    Move,
    /// 끌어다 놓아 옮기기: 같은 디스크의 것은 옮기고, 다른 디스크의 것은 복사만 한다 (원본을 휴지통으로 보내지 않는다).
    /// 여러 디스크의 것을 한 번에 끌어 왔을 때도 하나씩 그렇게 한다
    Drop,
}

/// 한 일의 결과: 화면이 할 것
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// 알릴 말 (없으면 조용히)
    pub note: Option<String>,
    /// 다시 읽은 뒤 고를 이름들 (그 폴더 안의 이름)
    pub select: Vec<String>,
    /// 다시 읽은 뒤 이름 고치기를 시작할 이름 (새 폴더)
    pub rename: Option<String>,
    /// 하지 못한 것이 있다 (전부든 일부든): 화면은 이 알림을 사용자가 닫을 때까지 남긴다
    pub failed: bool,
    /// 이 일로 자리가 바뀐 항목들 (원래 전체 경로, 새 전체 경로): 이름 바꾸기, 옮기기, 그 되돌리기.
    /// 폴더별 '맨 위에 고정'이 따라간다 (tops::Tops::moved). 복사·휴지통은 넣지 않는다
    pub moved: Vec<(String, String)>,
}

impl Outcome {
    fn note(note: impl Into<String>) -> Outcome {
        Outcome { note: Some(note.into()), ..Outcome::default() }
    }

    /// 하지 못했다는 알림
    fn fail(note: impl Into<String>) -> Outcome {
        Outcome { note: Some(note.into()), failed: true, ..Outcome::default() }
    }
}

/// 파일 작업 창구. 되돌리기 기록을 지닌다 (앱에 하나)
#[derive(Debug, Default)]
pub struct Desk {
    undos: std::collections::VecDeque<Record>,
    /// 되돌린 일들: 다시 실행할 수 있다 (가장 나중에 되돌린 것부터). 새 일을 하면 비운다
    redos: Vec<Redo>,
    progress: Arc<Progress>,
    /// 되돌리기 기록이 바뀔 때마다 하나씩 는다 (새 일, 되돌리기). 알림의 되돌리기 단추가 그 뒤로 다른 일이 없었는지 본다 (Windows의 undo_rev)
    rev: u64,
}

/// 되돌리기 기록 하나: 되돌릴 것, 메뉴에 붙일 그 일의 이름 ("복제 실행 취소"), 되돌린 뒤 다시 하는 법
#[derive(Debug)]
struct Record {
    undo: Undo,
    name: &'static str,
    again: Again,
}

/// 되돌린 일 하나: 다시 하는 법과 메뉴에 붙일 이름 ("복제 다시 실행")
#[derive(Debug)]
struct Redo {
    again: Again,
    name: &'static str,
    /// 처음 했을 때 생긴 것들 (전체 경로). 다시 했을 때 다른 이름이 생기면 그 위에 쌓인 다시 실행 기록을 버린다:
    /// 그 기록들은 이 이름으로 그 항목을 찾는다
    made: Vec<String>,
}

/// 그 일로 생기거나 자리를 잡은 것들 (전체 경로, 이름 차례): 새 폴더, 바꾼 이름, 복사본, 옮겨 간 자리. 휴지통으로 보낸 일은 없다
fn made(undo: &Undo) -> Vec<String> {
    let mut v = match undo {
        Undo::Rename { dir, to, .. } => vec![util::join(dir, to)],
        Undo::NewFolder { dir, name, .. } => vec![util::join(dir, name)],
        Undo::Trash { .. } => Vec::new(),
        Undo::Copy { dir, items } => items.iter().map(|(name, _)| util::join(dir, name)).collect(),
        Undo::Move { to, items } => items.iter().map(|(_, name, _)| util::join(to, name)).collect(),
        Undo::Across { to, items } => items.iter().map(|c| util::join(to, &c.name)).collect(),
        Undo::Group(parts) => parts.iter().flat_map(made).collect(),
        Undo::Hidden { .. } => Vec::new(),
    };
    v.sort();
    v
}

/// 되돌린 일을 다시 하는 법: 그때 맡은 일을 그대로 다시 한다. 파일 번호는 적어 두지 않고 다시 할 때 그 이름의 것을 읽는다:
/// 되돌리고 다시 하는 사이에 번호가 바뀌는 일이 있다 (되돌려 휴지통에 간 폴더를 다시 만들면 새 폴더다).
/// 다시 실행은 되돌린 바로 뒤에만 할 수 있어 (새 일을 하면 기록을 비운다) 그 이름의 것이 그때 그 항목이다
#[derive(Debug, Clone, PartialEq)]
enum Again {
    NewFolder { dir: String },
    Rename { dir: String, from: String, to: String },
    /// dir 안의 이름들을 휴지통으로
    Trash { dir: String, names: Vec<String> },
    /// 전체 경로들을 dir로 복사하거나 옮긴다 (dup이면 복제)
    Put { dir: String, srcs: Vec<String>, how: Paste, dup: bool },
    /// dir 안의 이름들을 숨기거나(hide) 숨김을 푼다
    Hide { dir: String, names: Vec<String>, hide: bool },
    /// 압축하기·압축 풀기
    Pack(Work),
}

/// 숨겼는데 숨김 항목을 보이지 않을 때 알림에 덧붙여 다시 보는 법을 알린다 (Windows는 그 키의 이름. 맥의 기본 키 keys::MAC_DEFAULTS)
pub const SHOW_HIDDEN_HINT: &str = "⇧⌘.로 보기";

impl Desk {
    pub fn new() -> Desk {
        Desk::default()
    }

    /// 여러 개를 하는 일의 진행을 읽고 그만두게 하는 손잡이 (다른 줄에서 쓴다)
    pub fn progress(&self) -> Arc<Progress> {
        self.progress.clone()
    }

    /// 되돌릴 것이 있는지
    pub fn can_undo(&self) -> bool {
        !self.undos.is_empty()
    }

    /// 다음에 되돌릴 일의 이름 (되돌리기 메뉴에 붙인다: "휴지통으로 이동 실행 취소"). 되돌릴 것이 없으면 None
    pub fn undo_name(&self) -> Option<&'static str> {
        self.undos.back().map(|r| r.name)
    }

    /// 되돌리기 기록의 판: 새 일을 기록하거나 되돌릴 때마다 는다. 어떤 일 뒤에 판이 그대로면 그 일이 기록 맨 위에 있다
    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// 다시 실행할 것이 있는지 (되돌린 바로 뒤에만 있다)
    pub fn can_redo(&self) -> bool {
        !self.redos.is_empty()
    }

    /// 다음에 다시 실행할 일의 이름 (메뉴에 붙인다: "휴지통으로 이동 다시 실행"). 없으면 None
    pub fn redo_name(&self) -> Option<&'static str> {
        self.redos.last().map(|r| r.name)
    }

    /// 한 일을 되돌리기 기록에 남긴다 (넘치면 가장 오래된 것부터 잊는다). 새 일을 했으니 다시 실행할 것은 비운다
    fn remember(&mut self, undo: Undo, name: &'static str, again: Again) {
        self.redos.clear();
        self.rev += 1;
        self.undos.push_back(Record { undo, name, again });
        if self.undos.len() > UNDO_MAX {
            self.undos.pop_front();
        }
    }

    /// 가장 나중에 되돌린 일을 다시 한다: 그때 맡은 일을 그대로 다시 하고, 다시 되돌릴 수 있다.
    /// 하나도 하지 못했으면 남은 다시 실행 기록도 버린다 (그 일 위에 쌓인 것들이다)
    pub fn redo(&mut self) -> Outcome {
        let mut rest = std::mem::take(&mut self.redos);
        let Some(Redo { again, made: first, .. }) = rest.pop() else { return Outcome::note("다시 실행할 작업이 없어요") };
        let before = self.undos.len();
        let out = match again {
            // 다시 만든 폴더는 고르기만 한다 (이름 고치기를 다시 시작하지 않는다)
            Again::NewFolder { dir } => Outcome { rename: None, ..self.new_folder(&dir) },
            Again::Rename { dir, from, to } => match fileops::inode(&util::join(&dir, &from)) {
                // 숨김 파일 이름 규칙은 처음 할 때 이미 봤다
                Ok(id) => self.rename(&dir, &from, &to, id, true),
                Err(_) => Outcome::fail(format!("이름을 바꾸지 못했어요: {}", Fail::Changed.reason())),
            },
            Again::Trash { dir, names } => {
                let items = names.into_iter().filter_map(|n| fileops::inode(&util::join(&dir, &n)).ok().map(|id| (n, id))).collect::<Vec<_>>();
                if items.is_empty() { Outcome::fail(format!("휴지통으로 옮기지 못했어요: {}", Fail::Changed.reason())) } else { self.trash(&dir, items) }
            }
            Again::Put { dir, srcs, how, dup } => self.put(&dir, srcs.into_iter().map(|s| (s, 0)).collect(), how, dup),
            // 숨김 항목을 보이는지는 모른다: 다시 보는 법은 처음 할 때 알렸다
            Again::Hide { dir, names, hide } => {
                let items = names.into_iter().filter_map(|n| fileops::inode(&util::join(&dir, &n)).ok().map(|id| (n, id))).collect();
                self.hide(&dir, items, hide, true)
            }
            Again::Pack(work) => self.pack(work),
        };
        // 한 것이 있으면 (기록이 하나 늘었다) 남은 것을 이어서 다시 실행할 수 있다
        // 다만 처음과 다른 이름이 생겼으면 (되돌린 뒤 그 이름을 다른 항목이 차지했다) 남은 것은 버린다:
        // 남은 기록은 처음의 이름으로 항목을 찾아서, 그대로 이어 가면 상관없는 파일을 건드린다
        if (self.undos.len() > before || (self.undos.len() == UNDO_MAX && !out.failed)) && self.undos.back().is_some_and(|r| made(&r.undo) == first) {
            self.redos = rest;
        }
        out
    }

    /// dir 안에 새 폴더를 만든다 ("새 폴더", 있으면 번호). 만든 폴더를 고르고 이름 고치기를 시작한다
    pub fn new_folder(&mut self, dir: &str) -> Outcome {
        match run(&Job::NewFolder { dir: dir.to_string() }) {
            Ok(Done::NewFolder { name, file_id }) => {
                if file_id != 0 {
                    let undo = Undo::NewFolder { dir: dir.to_string(), name: name.clone(), file_id };
                    self.remember(undo, "새 폴더", Again::NewFolder { dir: dir.to_string() });
                }
                // 번호를 읽지 못하면 이름 고치기를 시작하지 않는다 (고친 이름이 그 폴더인지 알 수 없다)
                let rename = (file_id != 0).then(|| name.clone());
                Outcome { select: vec![name], rename, ..Outcome::default() }
            }
            Ok(_) => Outcome::default(),
            Err(fail) => Outcome::fail(format!("폴더를 만들지 못했어요: {}", fail.reason())),
        }
    }

    /// dir 안의 from을 to로 이름을 바꾼다 (file_id는 목록에서 본 그 항목의 번호). 쓸 수 없는 이름이면 그 까닭을 알린다.
    /// 같은 이름이면 아무것도 하지 않는다
    pub fn rename(&mut self, dir: &str, from: &str, to: &str, file_id: u64, show_hidden: bool) -> Outcome {
        if from == to {
            return Outcome { select: vec![from.to_string()], ..Outcome::default() };
        }
        if let Some(problem) = fileops::mac_name_problem(to, show_hidden) {
            return Outcome { note: Some(problem), select: vec![from.to_string()], failed: true, ..Outcome::default() };
        }
        match run(&Job::Rename { dir: dir.to_string(), from: from.to_string(), to: to.to_string(), file_id }) {
            Ok(_) => {
                let again = Again::Rename { dir: dir.to_string(), from: from.to_string(), to: to.to_string() };
                self.remember(Undo::Rename { dir: dir.to_string(), from: from.to_string(), to: to.to_string(), file_id }, "이름 바꾸기", again);
                Outcome { select: vec![to.to_string()], moved: vec![(util::join(dir, from), util::join(dir, to))], ..Outcome::default() }
            }
            Err(Fail::Exists) => Outcome { note: Some(Fail::Exists.reason()), select: vec![from.to_string()], failed: true, ..Outcome::default() },
            Err(fail) => Outcome::fail(format!("이름을 바꾸지 못했어요: {}", fail.reason())),
        }
    }

    /// dir 안의 항목들(이름, 파일 번호)을 휴지통으로 보낸다
    pub fn trash(&mut self, dir: &str, items: Vec<(String, u64)>) -> Outcome {
        if items.is_empty() {
            return Outcome::default();
        }
        match run(&Job::Trash { dir: dir.to_string(), items }) {
            Ok(Done::Trashed { moved, failed }) => {
                // 되돌릴 수 있다고 약속하지 않는다: 맥의 개인정보 보호 때문에 휴지통에서 꺼내지 못할 수 있다
                let note = match (moved.len(), failed.first()) {
                    (n, None) => format!("{n}개를 휴지통으로 옮겼어요"),
                    (0, Some((name, why))) => format!("휴지통으로 옮기지 못했어요: {name} · {why}"),
                    (n, Some((name, why))) => format!("{n}개를 휴지통으로 옮겼고 {}개는 그대로 뒀어요: {name} · {why}", failed.len()),
                };
                let some_failed = !failed.is_empty();
                if !moved.is_empty() {
                    // 다시 할 때는 보낸 것만 다시 보낸다
                    let again = Again::Trash { dir: dir.to_string(), names: moved.iter().map(|t| t.name.clone()).collect() };
                    self.remember(Undo::Trash { dir: dir.to_string(), items: moved }, "휴지통으로 이동", again);
                }
                Outcome { failed: some_failed, ..Outcome::note(note) }
            }
            Ok(_) => Outcome::default(),
            Err(fail) => Outcome::fail(format!("휴지통으로 옮기지 못했어요: {}", fail.reason())),
        }
    }

    /// 항목들(전체 경로, 파일 번호. 클립보드에서 받아 모르면 0)을 폴더 dir로 복사하거나 옮긴다. 하나씩 하고,
    /// 하나가 안 돼도 나머지는 한다. 같은 이름이 있으면 번호를 붙인다. 다른 디스크로 옮기면 복사한 뒤 원본을 휴지통으로 보낸다.
    /// 되돌리기 기록은 한 번에 하나: 옮긴 것과 복사한 것이 섞였으면 묶어서 함께 되돌린다
    pub fn paste(&mut self, dir: &str, items: Vec<(String, u64)>, how: Paste) -> Outcome {
        if items.is_empty() {
            return Outcome::note("붙여넣을 파일이 클립보드에 없어요");
        }
        self.put(dir, items, how, false)
    }

    /// dir 안의 항목들(이름, 파일 번호)을 그 폴더에 복제한다 (⌘D): 같은 폴더에 붙여넣을 때처럼 번호를 붙인 이름으로
    /// ("사진 2"). 만든 것을 고른다. 되돌리면 복제본만 휴지통으로 간다
    pub fn duplicate(&mut self, dir: &str, items: Vec<(String, u64)>) -> Outcome {
        if items.is_empty() {
            return Outcome::default();
        }
        let items = items.into_iter().map(|(name, id)| (util::join(dir, &name), id)).collect();
        self.put(dir, items, Paste::Copy, true)
    }

    /// dir 안의 항목들(이름, 파일 번호)을 숨기거나(hide) 숨김을 푼다 (#191, Windows와 같은 말). 하나씩 하고 진행을 센다.
    /// 이미 그런 항목은 그대로 두고, 실제로 바꾼 것만 되돌리기에 적는다. 폴더는 폴더 자신만 바꾼다 (안의 것은 그대로).
    /// show_hidden은 그 칸이 숨김 항목을 보이는지: 숨겼는데 보이지 않으면 다시 보는 법을 덧붙인다
    pub fn hide(&mut self, dir: &str, items: Vec<(String, u64)>, hide: bool, show_hidden: bool) -> Outcome {
        if items.is_empty() {
            return Outcome::note("숨길 항목을 먼저 고르세요");
        }
        let names: Vec<String> = items.iter().map(|(n, _)| n.clone()).collect();
        let (mut changed, mut failed) = (Vec::new(), Vec::new());
        let total = items.len();
        self.progress.begin(total);
        let mut rest = 0;
        for (i, (name, file_id)) in items.into_iter().enumerate() {
            if self.progress.stopped() {
                rest = total - i;
                break;
            }
            match run(&Job::Hide { path: util::join(dir, &name), file_id, hide }) {
                Ok(Done::Hidden { changed: true, target }) => changed.push(HiddenItem { name, file_id, target }),
                Ok(_) => {}
                Err(fail) => failed.push((name, fail.item_reason())),
            }
            self.progress.step();
        }
        self.progress.end();
        let n = util::grouped(changed.len() as u64);
        let done = match (changed.len(), hide) {
            (0, _) => None,
            (_, true) => Some(format!("{n}개를 숨겼")),
            (_, false) => Some(format!("{n}개의 숨김을 풀었")),
        };
        let mut note = match (done, failed.first()) {
            (None, None) => if hide { "이미 숨긴 항목이에요" } else { "이미 보이는 항목이에요" }.to_string(),
            (Some(done), None) => format!("{done}어요"),
            (None, Some((name, why))) => format!("{}: {name} · {why}", if hide { "숨기지 못했어요" } else { "숨김을 풀지 못했어요" }),
            (Some(done), Some((name, why))) => format!("{done}고 {}개는 하지 못했어요: {name} · {why}", util::grouped(failed.len() as u64)),
        };
        if hide && !show_hidden && !changed.is_empty() && failed.is_empty() {
            note.push_str(&format!(" · {SHOW_HIDDEN_HINT}"));
        }
        if rest > 0 {
            note.push_str(&format!(" · 그만둬서 남은 {rest}개는 하지 않았어요"));
        }
        if !changed.is_empty() {
            // 다시 할 때는 바꾼 것만 다시 바꾼다
            let again = Again::Hide { dir: dir.to_string(), names: changed.iter().map(|c| c.name.clone()).collect(), hide };
            let undo = Undo::Hidden { dir: dir.to_string(), items: changed, hide };
            let name = undo.action();
            self.remember(undo, name, again);
        }
        Outcome { note: Some(note), select: names, failed: !failed.is_empty(), ..Outcome::default() }
    }

    /// 압축하기·압축 풀기 (crate::pack, 말은 Windows와 같다). 진행은 백분율로 세고, 그만두면 만들던 것을 치운다.
    /// 되돌리면 만든 것만 휴지통으로 간다 (원본과 압축 파일은 처음부터 그대로다)
    pub fn pack(&mut self, work: Work) -> Outcome {
        let sources = match &work {
            Work::Zip { paths, .. } => paths,
            Work::Unzip { archives } => archives,
        };
        if sources.is_empty() {
            return Outcome::default();
        }
        sources.iter().chain(&work.dirs()).for_each(|p| super::guard(p));
        self.progress.begin_percent();
        let progress = self.progress.clone();
        let r = work.run(&progress.stop, &mut |percent| progress.set_percent(percent));
        self.progress.end();
        let failed = r.failed.iter().any(|(_, why)| *why != pack::Fail::Stopped);
        let out = Outcome { note: Some(r.text(&work)), select: r.made.iter().map(|p| util::file_name(p).to_string()).collect(), failed, ..Outcome::default() };
        // 만든 것이 놓인 폴더마다 기록 하나 (번호를 읽지 못한 것은 되돌릴 때 가릴 수 없어 뺀다)
        let mut records: Vec<Undo> = Vec::new();
        for path in &r.made {
            let (Some(at), Ok(id)) = (util::parent(path), fileops::inode(path)) else { continue };
            let item = (util::file_name(path).to_string(), id);
            match records.iter_mut().find_map(|u| if let Undo::Copy { dir, items } = u { (*dir == at).then_some(items) } else { None }) {
                Some(items) => items.push(item),
                None => records.push(Undo::Copy { dir: at, items: vec![item] }),
            }
        }
        if let Some(undo) = if records.len() > 1 { Some(Undo::Group(records)) } else { records.pop() } {
            self.remember(undo, work.name(), Again::Pack(work));
        }
        out
    }

    /// 붙여넣기와 복제의 몸통. dup이면 복제: 말이 "복제"가 되고, 번호를 붙였다는 말은 하지 않는다 (늘 붙는다)
    fn put(&mut self, dir: &str, items: Vec<(String, u64)>, how: Paste, dup: bool) -> Outcome {
        // 옮긴 것(원래 전체 경로, 이름, 파일 번호), 다른 디스크로 옮긴 것, 복사한 것(이름, 파일 번호), 만든 이름.
        // 원본을 휴지통으로 보내지 못한 것은 복사한 것이다 (원래 전체 경로, 까닭)
        let (mut moved, mut crossed, mut copied, mut kept) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut made, mut failed, mut renamed) = (Vec::new(), Vec::new(), 0);
        // 다시 할 때는 한 것만 다시 한다
        let mut did = Vec::new();
        // 그만두라고 하면 하던 하나까지만 하고 남은 것(rest)은 하지 않는다. 한 것은 그대로 두고 함께 되돌릴 수 있다
        let total = items.len();
        self.progress.begin(total);
        let mut rest = 0;
        for (i, (src, file_id)) in items.into_iter().enumerate() {
            if self.progress.stopped() {
                rest = total - i;
                break;
            }
            let job = match how {
                Paste::Copy => Job::Copy { src: src.clone(), dir: dir.to_string(), file_id },
                Paste::Move => Job::Move { src: src.clone(), dir: dir.to_string(), file_id, or_copy: false },
                Paste::Drop => Job::Move { src: src.clone(), dir: dir.to_string(), file_id, or_copy: true },
            };
            let result = run(&job);
            if matches!(result, Ok(Done::Copied { .. } | Done::Moved { .. } | Done::Crossed { .. })) {
                did.push(src.clone());
            }
            match result {
                Ok(Done::Copied { name, file_id, renamed: r }) => {
                    renamed += usize::from(r);
                    copied.push((name.clone(), file_id));
                    made.push(name);
                }
                Ok(Done::Moved { name, file_id, renamed: r }) => {
                    renamed += usize::from(r);
                    moved.push((src, name.clone(), file_id));
                    made.push(name);
                }
                Ok(Done::Crossed { name, file_id, renamed: r, trashed, print }) => {
                    renamed += usize::from(r);
                    match trashed {
                        Ok(t) => crossed.push(Crossed { orig: src, trashed: t, name: name.clone(), file_id, print }),
                        Err(why) => {
                            copied.push((name.clone(), file_id));
                            kept.push((src, why));
                        }
                    }
                    made.push(name);
                }
                Ok(_) => {}
                Err(fail) => failed.push((src, fail.reason())),
            }
            self.progress.step();
        }
        self.progress.end();
        let done = match (moved.len() + crossed.len(), copied.len()) {
            (0, 0) => None,
            (m, 0) => Some(format!("{m}개를 옮겼")),
            (0, c) if dup => Some(format!("{c}개를 복제했")),
            (0, c) => Some(format!("{c}개를 복사했")),
            (m, c) => Some(format!("{m}개를 옮기고 {c}개를 복사했")),
        };
        let copying = how == Paste::Copy;
        let mut note = match (done, failed.first().map(|(src, why)| (util::file_name(src), why))) {
            (None, None) => if copying { "복사한 것이 없어요" } else { "옮긴 것이 없어요" }.to_string(),
            (Some(done), None) => format!("{done}어요"),
            (None, Some((name, why))) if dup => format!("복제하지 못했어요: {name} · {why}"),
            (None, Some((name, why))) => format!("{}: {name} · {why}", if copying { "복사하지 못했어요" } else { "옮기지 못했어요" }),
            (Some(done), Some((name, why))) => format!("{done}고 {}개는 하지 못했어요: {name} · {why}", failed.len()),
        };
        if renamed > 0 && !dup {
            note.push_str(&format!(" · 같은 이름이 있던 {renamed}개에는 번호를 붙였어요"));
        }
        // 다른 디스크로 옮기며 복사는 했는데 원본을 휴지통으로 보내지 못했다: 원본도 그대로 있다
        if let Some((src, why)) = kept.first() {
            note.push_str(&format!(" · 원본 {}개는 휴지통으로 보내지 못해 그대로 뒀어요: {} · {why}", kept.len(), util::file_name(src)));
        }
        if rest > 0 {
            note.push_str(&format!(" · 그만둬서 남은 {rest}개는 하지 않았어요"));
        }
        let went = moved.iter().map(|(src, name, _)| (src.clone(), util::join(dir, name))).chain(crossed.iter().map(|c| (c.orig.clone(), util::join(dir, &c.name)))).collect();
        let mut records = Vec::new();
        if !copied.is_empty() {
            records.push(Undo::Copy { dir: dir.to_string(), items: copied });
        }
        if !moved.is_empty() {
            records.push(Undo::Move { to: dir.to_string(), items: moved });
        }
        if !crossed.is_empty() {
            records.push(Undo::Across { to: dir.to_string(), items: crossed });
        }
        let undo = if records.len() > 1 { Some(Undo::Group(records)) } else { records.pop() };
        if let Some(undo) = undo {
            let name = if dup { "복제" } else { undo.action() };
            self.remember(undo, name, Again::Put { dir: dir.to_string(), srcs: did, how, dup });
        }
        Outcome { note: Some(note), select: made, rename: None, failed: !failed.is_empty() || !kept.is_empty(), moved: went }
    }

    /// 가장 나중에 한 작업을 되돌린다. 되돌리지 못한 것은 그 까닭을 알린다
    pub fn undo(&mut self) -> Outcome {
        let Some(Record { undo, name, again }) = self.undos.pop_back() else { return Outcome::note("되돌릴 작업이 없어요") };
        self.rev += 1;
        let mut failed = true;
        let mut back = Vec::new();
        let note = match super::run_undo(&undo) {
            Ok(left) => {
                // 옮긴 항목마다 실패 목록 전체를 다시 훑지 않도록 원래 경로를 한 번만 모은다.
                let stayed = left.iter().map(|(path, _)| path.as_str()).collect();
                back = returned(&undo, &stayed);
                failed = !left.is_empty();
                match &again {
                    // 만든 것은 복사본이 아니다 (Windows와 같은 말)
                    Again::Pack(_) if !failed => format!("{name} 되돌림 (만든 것은 휴지통으로)"),
                    _ => undo.result_note(&left),
                }
            }
            Err(fail) => {
                let why = match (&undo, fail) {
                    (Undo::Rename { .. }, Fail::Exists) => "원래 이름을 다른 항목이 쓰고 있어요".to_string(),
                    (_, fail) => fail.reason(),
                };
                format!("되돌리지 못했어요: {why}")
            }
        };
        // 되돌린 뒤 고를 것: 이름을 되돌렸으면 원래 이름
        let select = match &undo {
            Undo::Rename { from, .. } => vec![from.clone()],
            _ => Vec::new(),
        };
        // 다 되돌렸을 때만 다시 실행할 수 있다 (일부만 되돌린 것을 다시 하면 남은 것과 겹친다)
        if !failed {
            self.redos.push(Redo { again, name, made: made(&undo) });
        }
        Outcome { note: Some(note), select, rename: None, failed, moved: back }
    }
}

/// 되돌려서 제자리로 돌아간 항목들 (되돌리기 전의 전체 경로, 돌아간 전체 경로). stayed는 되돌리지 못하고 남은 것들이다
fn returned(undo: &Undo, stayed: &HashSet<&str>) -> Vec<(String, String)> {
    // 옮기기의 남은 것은 원래 전체 경로로 온다: 이름만 보면 번호가 붙어 옮겨진 것("사진 2")을 놓치고 다른 폴더의 같은 이름과 섞인다
    match undo {
        Undo::Rename { dir, from, to, .. } if stayed.is_empty() => vec![(util::join(dir, to), util::join(dir, from))],
        Undo::Move { to, items } => items.iter().filter(|(src, _, _)| !stayed.contains(src.as_str())).map(|(src, name, _)| (util::join(to, name), src.clone())).collect(),
        Undo::Across { to, items } => items.iter().filter(|c| !stayed.contains(c.orig.as_str())).map(|c| (util::join(to, &c.name), c.orig.clone())).collect(),
        Undo::Group(parts) => parts.iter().flat_map(|u| returned(u, stayed)).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 원래 폴더가 다른 동명 항목 가운데 실패한 경로만 빼고, 묶음의 차례대로 알린다.
    #[test]
    fn returned_paths_are_matched_by_full_path_across_groups() {
        let undo = Undo::Group(vec![
            Undo::Move { to: "/받는 곳".into(), items: vec![("/A/사진".into(), "사진".into(), 1), ("/B/사진".into(), "사진 2".into(), 2)] },
            Undo::Move { to: "/다른 곳".into(), items: vec![("/C/사진".into(), "사진".into(), 3)] },
        ]);
        let stayed = HashSet::from(["/A/사진", "/C/사진"]);
        assert_eq!(returned(&undo, &stayed), [("/받는 곳/사진 2".to_string(), "/B/사진".to_string())]);
    }

    fn temp(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("sakadu-desk-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        util::normalize(&std::fs::canonicalize(&dir).unwrap().to_string_lossy())
    }

    fn id(path: &str) -> u64 {
        fileops::inode(path).unwrap()
    }

    fn exists(path: &str) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }

    #[test]
    fn new_folder_then_rename_then_undo_both() {
        let dir = temp("folder");
        let mut d = Desk::new();
        let out = d.new_folder(&dir);
        assert_eq!(out, Outcome { select: vec!["새 폴더".to_string()], rename: Some("새 폴더".to_string()), ..Outcome::default() });
        assert_eq!(d.undo_name(), Some("새 폴더"));
        let made = util::join(&dir, "새 폴더");
        let out = d.rename(&dir, "새 폴더", "사진", id(&made), false);
        assert_eq!((out.note, out.select), (None, vec!["사진".to_string()]));
        assert!(exists(&util::join(&dir, "사진")) && !exists(&made));
        // 되돌리기: 이름이 먼저, 그다음 만든 폴더 (휴지통으로)
        let out = d.undo();
        assert_eq!(out.select, vec!["새 폴더".to_string()]);
        assert!(exists(&made));
        d.undo();
        assert!(!exists(&made));
        assert_eq!(d.undo().note.as_deref(), Some("되돌릴 작업이 없어요"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 자리가 바뀐 항목을 알린다 (맨 위 고정이 따라간다): 이름 바꾸기, 옮기기, 그 되돌리기와 다시 실행. 복사와 휴지통은 알리지 않는다
    #[test]
    fn outcomes_tell_what_moved() {
        let (from, to) = (temp("moved-from"), temp("moved-to"));
        let (a, b) = (util::join(&from, "a.txt"), util::join(&from, "b.txt"));
        std::fs::write(&a, b"a").unwrap();
        let mut d = Desk::new();
        let pair = |x: &str, y: &str| vec![(x.to_string(), y.to_string())];
        assert_eq!(d.rename(&from, "a.txt", "b.txt", id(&a), false).moved, pair(&a, &b));
        assert_eq!(d.undo().moved, pair(&b, &a));
        assert_eq!(d.redo().moved, pair(&a, &b));
        assert!(d.paste(&to, vec![(b.clone(), id(&b))], Paste::Copy).moved.is_empty(), "a copy moves nothing");
        std::fs::remove_file(util::join(&to, "b.txt")).unwrap();
        let there = util::join(&to, "b.txt");
        assert_eq!(d.paste(&to, vec![(b.clone(), id(&b))], Paste::Move).moved, pair(&b, &there));
        assert_eq!(d.undo().moved, pair(&there, &b));
        assert!(d.trash(&from, vec![("b.txt".to_string(), id(&b))]).moved.is_empty() && d.undo().moved.is_empty());
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::remove_dir_all(&to).unwrap();
    }

    #[test]
    fn rename_refuses_bad_or_taken_names_without_touching_files() {
        let dir = temp("rename");
        std::fs::write(util::join(&dir, "a.txt"), b"a").unwrap();
        std::fs::write(util::join(&dir, "b.txt"), b"b").unwrap();
        let a = id(&util::join(&dir, "a.txt"));
        let mut d = Desk::new();
        assert_eq!(d.rename(&dir, "a.txt", "x/y", a, false).note.as_deref(), Some("이름에는 / 문자를 쓸 수 없어요"));
        assert_eq!(d.rename(&dir, "a.txt", "b.txt", a, false).note.as_deref(), Some("같은 이름이 이미 있어요"));
        assert!(d.rename(&dir, "a.txt", "b.txt", a, false).failed && d.rename(&dir, "a.txt", "x/y", a, false).failed, "하지 못한 알림은 남긴다");
        assert_eq!(d.undo_name(), None);
        assert_eq!(d.rename(&dir, "a.txt", "a.txt", a, false), Outcome { select: vec!["a.txt".to_string()], ..Outcome::default() });
        assert!(!d.can_undo(), "nothing was done");
        assert_eq!(std::fs::read(util::join(&dir, "b.txt")).unwrap(), b"b");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn trash_and_undo_puts_back() {
        let dir = temp("trash");
        let a = util::join(&dir, "a.txt");
        std::fs::write(&a, b"a").unwrap();
        let mut d = Desk::new();
        assert_eq!(d.trash(&dir, vec![("a.txt".to_string(), id(&a))]).note.as_deref(), Some("1개를 휴지통으로 옮겼어요"));
        assert!(!exists(&a));
        assert_eq!(d.undo_name(), Some("휴지통으로 이동"));
        let sent = d.rev();
        assert!(sent > 0, "기록하면 판이 는다");
        let back = d.undo();
        assert_eq!((back.note.as_deref(), back.failed), (Some("1개를 휴지통에서 되돌려 놓았어요"), false));
        assert!(d.rev() > sent, "되돌려도 판이 는다 (알림의 되돌리기 단추가 쓸모없어진다)");
        let after = d.rev();
        assert!(d.trash(&dir, Vec::new()).note.is_none());
        assert_eq!(d.rev(), after, "아무것도 하지 않으면 그대로");
        assert_eq!(std::fs::read(&a).unwrap(), b"a");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 붙여넣기: 같은 이름이 있으면 번호를 붙이고, 없는 것은 하지 못했다고 알린다. 되돌리면 복사본만 휴지통으로 간다
    #[test]
    fn paste_copies_with_numbers_and_undo_removes_only_copies() {
        let (from, to) = (temp("paste-from"), temp("paste-to"));
        let a = util::join(&from, "a.txt");
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(util::join(&to, "a.txt"), b"old").unwrap();
        let mut d = Desk::new();
        let out = d.paste(&to, vec![(a.clone(), 0), (util::join(&from, "없음.txt"), 0)], Paste::Copy);
        assert_eq!(out.note.as_deref(), Some("1개를 복사했고 1개는 하지 못했어요: 없음.txt · 그 사이 항목이 바뀌었어요 · 같은 이름이 있던 1개에는 번호를 붙였어요"));
        assert_eq!(out.select, vec!["a 2.txt".to_string()]);
        assert_eq!(std::fs::read(util::join(&to, "a.txt")).unwrap(), b"old", "never replaces");
        assert_eq!(std::fs::read(util::join(&to, "a 2.txt")).unwrap(), b"a");
        assert_eq!(d.undo().note.as_deref(), Some("복사본 1개를 휴지통으로 보냈어요"));
        assert!(!exists(&util::join(&to, "a 2.txt")) && exists(&a) && exists(&util::join(&to, "a.txt")));
        assert_eq!(d.paste(&to, Vec::new(), Paste::Copy).note.as_deref(), Some("붙여넣을 파일이 클립보드에 없어요"));
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::remove_dir_all(&to).unwrap();
    }

    /// 복제: 같은 폴더에 번호를 붙인 이름으로, 만든 것을 고른다. 되돌리면 복제본만 휴지통으로 간다
    #[test]
    fn duplicate_numbers_names_and_undo_removes_only_duplicates() {
        let dir = temp("dup");
        let (a, sub) = (util::join(&dir, "a.txt"), util::join(&dir, "묶음"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(util::join(&sub, "in.txt"), b"in").unwrap();
        let mut d = Desk::new();
        assert_eq!(d.duplicate(&dir, Vec::new()), Outcome::default());
        let out = d.duplicate(&dir, vec![("a.txt".to_string(), id(&a)), ("묶음".to_string(), id(&sub))]);
        assert_eq!((out.note.as_deref(), out.failed), (Some("2개를 복제했어요"), false), "번호를 붙였다는 말은 하지 않는다");
        assert_eq!(out.select, vec!["a 2.txt".to_string(), "묶음 2".to_string()]);
        assert_eq!(std::fs::read(util::join(&dir, "a 2.txt")).unwrap(), b"a");
        assert_eq!(std::fs::read(util::join(&util::join(&dir, "묶음 2"), "in.txt")).unwrap(), b"in", "폴더는 속까지");
        assert_eq!(d.undo_name(), Some("복제"));
        // 한 번 더 하면 다음 번호
        assert_eq!(d.duplicate(&dir, vec![("a.txt".to_string(), id(&a))]).select, vec!["a 3.txt".to_string()]);
        d.undo();
        assert_eq!(d.undo().note.as_deref(), Some("복사본 2개를 휴지통으로 보냈어요"));
        assert!(!exists(&util::join(&dir, "a 2.txt")) && !exists(&util::join(&dir, "묶음 2")) && exists(&a) && exists(&sub));
        // 그 사이 바뀐 것은 하지 않는다
        let out = d.duplicate(&dir, vec![("a.txt".to_string(), id(&sub))]);
        assert_eq!((out.note.as_deref(), out.failed), (Some("복제하지 못했어요: a.txt · 그 사이 항목이 바뀌었어요"), true));
        assert!(!d.can_undo());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 다시 실행: 새 폴더 → 이름 바꾸기를 둘 다 되돌린 뒤 둘 다 다시 하고 (폴더는 새 번호가 된다), 다시 되돌릴 수 있다
    #[test]
    fn redo_repeats_undone_work_in_order_and_can_be_undone_again() {
        let dir = temp("redo");
        let mut d = Desk::new();
        assert_eq!(d.redo().note.as_deref(), Some("다시 실행할 작업이 없어요"));
        d.new_folder(&dir);
        let made = util::join(&dir, "새 폴더");
        d.rename(&dir, "새 폴더", "사진", id(&made), false);
        assert!(!d.can_redo());
        d.undo();
        assert_eq!((d.redo_name(), d.undo_name()), (Some("이름 바꾸기"), Some("새 폴더")));
        d.undo();
        assert!(!exists(&made) && !d.can_undo());
        assert_eq!(d.redo_name(), Some("새 폴더"));
        let out = d.redo();
        assert_eq!((out.select, out.rename, out.failed), (vec!["새 폴더".to_string()], None, false), "다시 만든 폴더는 고르기만");
        assert!(exists(&made));
        assert_eq!((d.redo_name(), d.undo_name()), (Some("이름 바꾸기"), Some("새 폴더")));
        let out = d.redo();
        assert_eq!((out.select, out.failed), (vec!["사진".to_string()], false));
        assert!(exists(&util::join(&dir, "사진")) && !exists(&made) && !d.can_redo());
        // 다시 한 것도 되돌린다
        d.undo();
        d.undo();
        assert!(!exists(&made) && !exists(&util::join(&dir, "사진")));
        assert_eq!(d.redo_name(), Some("새 폴더"));
        // 새 일을 하면 다시 실행할 것은 없다
        d.new_folder(&dir);
        assert!(!d.can_redo() && d.redo_name().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 끌어다 놓기: 같은 디스크의 것은 옮기고, 다른 디스크의 것은 복사만 한다 (원본을 휴지통으로 보내지 않는다).
    /// 한 번에 끌어 온 것에 두 디스크의 것이 섞여 있어도 하나씩 그렇게 하고, 함께 되돌린다.
    /// 다른 디스크 쪽은 그 폴더를 CI가 알려 줄 때만 본다 (SAKADU_TEST_OTHER_VOLUME)
    #[test]
    fn dropping_moves_within_a_volume_and_only_copies_across() {
        use std::os::unix::fs::MetadataExt;
        let (dir, to) = (temp("drop-from"), temp("drop-to"));
        let near = util::join(&dir, "가까이.txt");
        std::fs::write(&near, b"near").unwrap();
        let mut d = Desk::new();
        let far_dir = crate::jobs::testing::other_volume().map(|o| util::join(&o, &format!("sakadu-desk-drop-{}", std::process::id())));
        let far_dir = far_dir.filter(|f| {
            let _ = std::fs::remove_dir_all(f);
            std::fs::create_dir_all(f).unwrap();
            std::fs::metadata(f).unwrap().dev() != std::fs::metadata(&to).unwrap().dev()
        });
        let Some(far_dir) = far_dir else {
            // 디스크가 하나뿐: 옮기기만 본다
            assert_eq!(d.paste(&to, vec![(near.clone(), 0)], Paste::Drop).note.as_deref(), Some("1개를 옮겼어요"));
            assert!(!exists(&near) && exists(&util::join(&to, "가까이.txt")));
            d.undo();
            assert!(exists(&near));
            std::fs::remove_dir_all(&dir).unwrap();
            std::fs::remove_dir_all(&to).unwrap();
            return;
        };
        let far = util::join(&far_dir, "멀리.txt");
        std::fs::write(&far, b"far").unwrap();
        let far_id = id(&far);
        // 같은 디스크의 것이 먼저여도 다른 디스크의 원본은 그대로 남는다
        let out = d.paste(&to, vec![(near.clone(), 0), (far.clone(), 0)], Paste::Drop);
        assert_eq!((out.note.as_deref(), out.failed), (Some("1개를 옮기고 1개를 복사했어요"), false));
        assert!(!exists(&near) && exists(&util::join(&to, "가까이.txt")));
        assert_eq!((id(&far), std::fs::read(&far).unwrap(), std::fs::read(util::join(&to, "멀리.txt")).unwrap()), (far_id, b"far".to_vec(), b"far".to_vec()), "원본은 제자리에 그대로");
        // 함께 되돌린다: 옮긴 것은 돌아오고 복사본은 치운다. 다시 해도 원본은 남는다
        assert!(!d.undo().failed);
        assert!(exists(&near) && exists(&far) && !exists(&util::join(&to, "멀리.txt")) && !exists(&util::join(&to, "가까이.txt")));
        assert!(!d.redo().failed);
        assert!(!exists(&near) && exists(&far) && id(&far) == far_id && exists(&util::join(&to, "멀리.txt")));
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&to).unwrap();
        std::fs::remove_dir_all(&far_dir).unwrap();
    }

    /// 번호가 붙어 옮겨진 것의 되돌리기가 막히면 (원래 자리를 다른 것이 차지했다) 돌아갔다고 알리지 않는다:
    /// 알리면 '맨 위에 고정'이 상관없는 폴더로 따라간다
    #[test]
    fn a_failed_undo_of_a_renamed_move_reports_nothing_moved() {
        let (from, to) = (temp("back-from"), temp("back-to"));
        let (src, other) = (util::join(&from, "사진"), util::join(&from, "그림"));
        for d in [&src, &other, &util::join(&to, "사진")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let mut d = Desk::new();
        let out = d.paste(&to, vec![(src.clone(), id(&src)), (other.clone(), id(&other))], Paste::Move);
        let there = util::join(&to, "사진 2");
        assert_eq!(out.moved, vec![(src.clone(), there.clone()), (other.clone(), util::join(&to, "그림"))]);
        // 그 사이 원래 자리에 다른 폴더가 생겼다
        std::fs::create_dir_all(&src).unwrap();
        let back = d.undo();
        assert!(back.failed && exists(&there), "사진 2는 옮긴 자리에 그대로");
        assert_eq!(back.moved, vec![(util::join(&to, "그림"), other.clone())], "돌아간 것만 알린다");
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::remove_dir_all(&to).unwrap();
    }

    /// 되돌린 뒤 그 이름을 다른 항목이 차지하면: 다시 한 일은 다른 이름으로 생기고, 그 위에 쌓인 다시 실행은 버린다
    /// (처음의 이름으로 찾으면 상관없는 파일을 건드린다)
    #[test]
    fn redo_drops_the_rest_when_a_recreated_name_differs() {
        let dir = temp("redo-taken");
        let a = util::join(&dir, "a.txt");
        std::fs::write(&a, b"a").unwrap();
        let mut d = Desk::new();
        d.duplicate(&dir, vec![("a.txt".to_string(), id(&a))]);
        let copy = util::join(&dir, "a 2.txt");
        d.trash(&dir, vec![("a 2.txt".to_string(), id(&copy))]);
        d.undo();
        d.undo();
        // 그 사이 다른 앱이 같은 이름의 다른 파일을 만들었다
        std::fs::write(&copy, b"stranger").unwrap();
        assert_eq!(d.redo().note.as_deref(), Some("1개를 복제했어요"));
        assert!(exists(&util::join(&dir, "a 3.txt")), "복제본은 다른 이름으로 생긴다");
        assert!(!d.can_redo(), "휴지통으로 보내기는 다시 하지 않는다");
        assert_eq!(d.redo().note.as_deref(), Some("다시 실행할 작업이 없어요"));
        assert_eq!(std::fs::read(&copy).unwrap(), b"stranger", "상관없는 파일은 그대로");
        // 다시 한 복제는 되돌릴 수 있다
        d.undo();
        assert!(!exists(&util::join(&dir, "a 3.txt")) && exists(&copy));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 다시 실행: 휴지통·복제·옮기기. 다시 하지 못하면 알리고 남은 기록을 버린다
    #[test]
    fn redo_trash_duplicate_and_move() {
        let (dir, to) = (temp("redo-ops"), temp("redo-to"));
        let a = util::join(&dir, "a.txt");
        std::fs::write(&a, b"a").unwrap();
        let mut d = Desk::new();
        // 복제 → 복제본을 휴지통으로 → 둘 다 되돌리고 둘 다 다시 (복제본은 새 번호다)
        d.duplicate(&dir, vec![("a.txt".to_string(), id(&a))]);
        let copy = util::join(&dir, "a 2.txt");
        d.trash(&dir, vec![("a 2.txt".to_string(), id(&copy))]);
        d.undo();
        d.undo();
        assert!(!exists(&copy));
        assert_eq!(d.redo_name(), Some("복제"));
        assert_eq!(d.redo().note.as_deref(), Some("1개를 복제했어요"));
        assert_eq!(d.redo_name(), Some("휴지통으로 이동"));
        assert_eq!(d.redo().note.as_deref(), Some("1개를 휴지통으로 옮겼어요"));
        assert!(!exists(&copy) && exists(&a) && !d.can_redo());
        // 옮기기
        d.paste(&to, vec![(a.clone(), id(&a))], Paste::Move);
        d.undo();
        assert!(exists(&a));
        assert_eq!(d.redo_name(), Some("옮기기"));
        assert_eq!(d.redo().note.as_deref(), Some("1개를 옮겼어요"));
        assert!(!exists(&a) && exists(&util::join(&to, "a.txt")));
        // 되돌린 뒤 원본이 없어지면 다시 하지 못한다: 알리고, 남은 다시 실행 기록도 버린다
        d.undo();
        d.undo();
        assert_eq!(d.redo_name(), Some("휴지통으로 이동"));
        std::fs::remove_file(&copy).unwrap();
        let out = d.redo();
        assert_eq!((out.note.as_deref(), out.failed), (Some("휴지통으로 옮기지 못했어요: 그 사이 항목이 바뀌었어요"), true));
        assert!(!d.can_redo() && exists(&a), "the move above it is forgotten too");
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&to).unwrap();
    }

    /// 진행과 그만두기: 그만두면 하던 하나까지만 하고, 한 것만 남고, 한 번에 되돌린다
    #[test]
    fn paste_counts_progress_and_stops_when_cancelled() {
        let (from, to) = (temp("stop-from"), temp("stop-to"));
        let items: Vec<(String, u64)> = (1..=5).map(|i| {
            let p = util::join(&from, &format!("{i}.txt"));
            std::fs::write(&p, b"x").unwrap();
            (p, 0)
        }).collect();
        let mut d = Desk::new();
        let progress = d.progress();
        assert_eq!(progress.get(), None);
        progress.cancel();
        // 일하지 않을 때 누른 그만두기는 다음 일에 남지 않는다
        assert_eq!(d.paste(&to, items[..1].to_vec(), Paste::Copy).note.as_deref(), Some("1개를 복사했어요"));
        d.undo();
        // 둘을 하고 나서 그만두라는 신호가 온다
        progress.stop_after.store(2, Ordering::Relaxed);
        let out = d.paste(&to, items.clone(), Paste::Copy);
        assert_eq!((out.note.as_deref(), out.failed), (Some("2개를 복사했어요 · 그만둬서 남은 3개는 하지 않았어요"), false), "그만둔 것은 실패가 아니다");
        assert_eq!(out.select, vec!["1.txt".to_string(), "2.txt".to_string()]);
        assert!(exists(&util::join(&to, "2.txt")) && !exists(&util::join(&to, "3.txt")));
        assert_eq!(progress.get(), None, "끝나면 하는 일이 없다");
        assert_eq!(d.undo().note.as_deref(), Some("복사본 2개를 휴지통으로 보냈어요"));
        assert!(!exists(&util::join(&to, "1.txt")));
        // 다시 실행은 한 것만 다시 한다. 그만두기 신호는 남아 있지 않다
        progress.stop_after.store(0, Ordering::Relaxed);
        assert_eq!(d.redo().note.as_deref(), Some("2개를 복사했어요"));
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::remove_dir_all(&to).unwrap();
    }

    /// 압축하기·압축 풀기: 만든 것을 고르고, 되돌리면 만든 것만 휴지통으로 가고, 다시 할 수 있다. 그만두면 아무것도 남지 않는다
    #[test]
    fn packing_selects_what_it_made_and_can_be_undone() {
        let dir = temp("pack");
        let at = |name: &str| util::join(&dir, name);
        std::fs::create_dir(at("자료")).unwrap();
        std::fs::write(util::join(&at("자료"), "메모.txt"), "안녕").unwrap();
        let mut d = Desk::new();
        let zip = Work::zip(vec![at("자료")], &dir);
        let out = d.pack(zip.clone());
        assert_eq!(out, Outcome { note: Some("압축했어요 · 자료.zip".into()), select: vec!["자료.zip".into()], ..Outcome::default() });
        assert_eq!(d.undo_name(), Some("압축"));
        let out = d.pack(Work::Unzip { archives: vec![at("자료.zip")] });
        assert_eq!((out.note.as_deref(), out.select), (Some("압축을 풀었어요 · 자료 2"), vec!["자료 2".to_string()]));
        assert_eq!(std::fs::read_to_string(util::join(&at("자료 2"), "메모.txt")).unwrap(), "안녕");
        // 되돌리기: 푼 것만, 그다음 만든 압축 파일만
        assert_eq!(d.undo().note.as_deref(), Some("압축 풀기 되돌림 (만든 것은 휴지통으로)"));
        assert!(!exists(&at("자료 2")) && exists(&at("자료.zip")) && exists(&at("자료")));
        assert_eq!(d.undo().note.as_deref(), Some("압축 되돌림 (만든 것은 휴지통으로)"));
        assert!(!exists(&at("자료.zip")) && exists(&at("자료")));
        // 둘 다 다시
        assert_eq!((d.redo_name(), d.redo().failed), (Some("압축"), false));
        assert_eq!((d.redo_name(), d.redo().failed), (Some("압축 풀기"), false));
        assert!(exists(&at("자료 2")) && exists(&at("자료.zip")));
        // 하지 못하면 알림이 남고, 되돌릴 것은 생기지 않는다
        std::fs::write(at("깨진.zip"), b"nope").unwrap();
        let rev = d.rev();
        let out = d.pack(Work::Unzip { archives: vec![at("깨진.zip")] });
        assert!(out.failed && out.select.is_empty() && out.note.unwrap().starts_with("압축을 풀지 못했어요") && d.rev() == rev);
        // 그만두기: 실패가 아니고, 아무것도 남지 않는다
        let progress = d.progress();
        progress.stop_after.store(1, Ordering::Relaxed);
        let before = std::fs::read_dir(&dir).unwrap().count();
        let out = d.pack(zip);
        assert_eq!((out.note.as_deref(), out.failed), (Some("압축하기를 그만뒀어요"), false));
        assert_eq!((std::fs::read_dir(&dir).unwrap().count(), progress.get(), progress.is_percent()), (before, None, false));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 진행은 일하는 동안 다른 줄에서 읽힌다
    #[test]
    fn progress_reads_done_and_total_while_working() {
        let p = Progress::default();
        p.begin(3);
        assert_eq!(p.get(), Some((0, 3)));
        p.step();
        p.cancel();
        assert_eq!((p.get(), p.stopped()), (Some((1, 3)), true));
        p.end();
        assert_eq!((p.get(), p.stopped()), (None, false));
    }

    #[test]
    fn paste_moves_and_undo_moves_back() {
        let (from, to) = (temp("move-from"), temp("move-to"));
        let a = util::join(&from, "a.txt");
        std::fs::write(&a, b"a").unwrap();
        let mut d = Desk::new();
        let out = d.paste(&to, vec![(a.clone(), id(&a))], Paste::Move);
        assert_eq!((out.note.as_deref(), out.select), (Some("1개를 옮겼어요"), vec!["a.txt".to_string()]));
        assert!(!exists(&a) && exists(&util::join(&to, "a.txt")));
        assert_eq!(d.undo().note.as_deref(), Some("1개를 원래 자리로 되돌려 놓았어요"));
        assert!(exists(&a) && !exists(&util::join(&to, "a.txt")));
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::remove_dir_all(&to).unwrap();
    }

    fn hidden(path: &str) -> bool {
        fileops::finder_hidden(path).unwrap()
    }

    fn items(dir: &str, names: &[&str]) -> Vec<(String, u64)> {
        names.iter().map(|n| (n.to_string(), id(&util::join(dir, n)))).collect()
    }

    /// 숨기기 (#191): 폴더는 폴더 자신만, 알림은 Windows와 같은 말, 되돌리고 다시 실행한다
    #[test]
    fn hide_then_undo_then_redo() {
        let dir = temp("hide");
        let (a, f) = (util::join(&dir, "a.txt"), util::join(&dir, "폴더"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::create_dir(&f).unwrap();
        let inner = util::join(&f, "안.txt");
        std::fs::write(&inner, b"x").unwrap();
        let before = std::fs::metadata(&a).unwrap().modified().unwrap();
        let mut d = Desk::new();
        assert_eq!(d.hide(&dir, Vec::new(), true, false).note.as_deref(), Some("숨길 항목을 먼저 고르세요"));
        let out = d.hide(&dir, items(&dir, &["a.txt", "폴더"]), true, false);
        assert_eq!((out.note.as_deref(), out.failed), (Some("2개를 숨겼어요 · ⇧⌘.로 보기"), false));
        assert_eq!(out.select, vec!["a.txt".to_string(), "폴더".to_string()]);
        assert!(hidden(&a) && hidden(&f) && !hidden(&inner), "폴더 안의 것은 그대로");
        assert_eq!(std::fs::metadata(&a).unwrap().modified().unwrap(), before, "수정한 날짜는 그대로");
        assert_eq!(d.undo_name(), Some("숨기기"));
        assert_eq!(d.undo().note.as_deref(), Some("숨기기 2개 되돌림"));
        assert!(!hidden(&a) && !hidden(&f));
        assert_eq!(d.redo_name(), Some("숨기기"));
        assert_eq!(d.redo().note.as_deref(), Some("2개를 숨겼어요"), "다시 실행은 다시 보는 법을 덧붙이지 않는다");
        assert!(hidden(&a) && hidden(&f));
        // 숨김 풀기: 숨김 항목을 보일 때는 다시 보는 법이 없다
        let out = d.hide(&dir, items(&dir, &["a.txt"]), false, true);
        assert_eq!(out.note.as_deref(), Some("1개의 숨김을 풀었어요"));
        assert!(!hidden(&a) && d.undo_name() == Some("숨김 풀기"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 일부만 숨긴 고르기: 안 숨긴 것만 바꾸고, 되돌리기도 그것만 푼다
    #[test]
    fn hide_mixed_changes_only_what_differs() {
        let dir = temp("hide-mixed");
        let (a, b) = (util::join(&dir, "a"), util::join(&dir, "b"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        assert!(fileops::set_finder_hidden(&a, true).unwrap() && !fileops::set_finder_hidden(&a, true).unwrap());
        let mut d = Desk::new();
        assert_eq!(d.hide(&dir, items(&dir, &["a", "b"]), true, true).note.as_deref(), Some("1개를 숨겼어요"));
        d.undo();
        assert!(hidden(&a) && !hidden(&b), "처음부터 숨겼던 것은 숨긴 채");
        // 모두 이미 숨겼으면 바꾸지 않고 기록도 남기지 않는다
        let mut fresh = Desk::new();
        assert_eq!(fresh.hide(&dir, items(&dir, &["a"]), true, false).note.as_deref(), Some("이미 숨긴 항목이에요"));
        assert!(!fresh.can_undo());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 점으로 시작하는 이름은 맥이 늘 숨긴다: 숨기기는 이미 숨은 것으로, 숨김 풀기는 하지 못했다고 알린다
    #[test]
    fn dot_names_stay_hidden() {
        let dir = temp("hide-dot");
        let (dot, b) = (util::join(&dir, ".env"), util::join(&dir, "b"));
        std::fs::write(&dot, b"x").unwrap();
        std::fs::write(&b, b"b").unwrap();
        fileops::set_finder_hidden(&b, true).unwrap();
        let mut d = Desk::new();
        assert_eq!(d.hide(&dir, items(&dir, &[".env"]), true, false).note.as_deref(), Some("이미 숨긴 항목이에요"));
        assert!(!hidden(&dot), "표시를 더하지 않는다");
        let out = d.hide(&dir, items(&dir, &[".env", "b"]), false, false);
        assert_eq!((out.note.as_deref(), out.failed), (Some(format!("1개의 숨김을 풀었고 1개는 하지 못했어요: .env · {}", super::super::DOT_NAME_HIDDEN).as_str()), true));
        assert!(!hidden(&b));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 되돌리기는 그사이 바뀐 항목을 건드리지 않는다: 다른 항목으로 바뀐 것, 숨김을 누가 다시 바꾼 것
    #[test]
    fn hide_undo_skips_changed_items() {
        let dir = temp("hide-changed");
        let (a, b, c) = (util::join(&dir, "a"), util::join(&dir, "b"), util::join(&dir, "c"));
        for p in [&a, &b, &c] {
            std::fs::write(p, b"x").unwrap();
        }
        let mut d = Desk::new();
        d.hide(&dir, items(&dir, &["a", "b", "c"]), true, true);
        // a 자리에 다른 파일이 들어온다, b는 누가 숨김을 풀었다
        let other = util::join(&dir, "다른");
        std::fs::write(&other, b"y").unwrap();
        std::fs::rename(&other, &a).unwrap();
        fileops::set_finder_hidden(&b, false).unwrap();
        let out = d.undo();
        assert_eq!((out.note.as_deref(), out.failed), (Some("2개는 되돌리지 못했어요: a · 그 사이 없어졌거나 다른 것으로 바뀌었어요"), true));
        assert!(!hidden(&c), "바뀌지 않은 것은 되돌린다");
        assert!(!hidden(&b) && !d.can_redo(), "일부만 되돌렸으면 다시 실행하지 않는다");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 링크를 숨기면 가리키는 것의 표시가 바뀐다. 되돌리기 전에 가리키는 것이 다른 파일로 바뀌었으면 (링크는 그대로여도)
    /// 그 파일의 숨김은 풀지 않는다
    #[test]
    fn hide_undo_skips_replaced_link_target() {
        let dir = temp("hide-link");
        let (target, link, kept, kept_link) =
            (util::join(&dir, "원본"), util::join(&dir, "링크"), util::join(&dir, "그대로"), util::join(&dir, "그대로 링크"));
        std::fs::write(&target, b"x").unwrap();
        std::fs::write(&kept, b"x").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        std::os::unix::fs::symlink(&kept, &kept_link).unwrap();
        let mut d = Desk::new();
        assert_eq!(d.hide(&dir, items(&dir, &["링크", "그대로 링크"]), true, true).note.as_deref(), Some("2개를 숨겼어요"));
        assert!(hidden(&target) && hidden(&kept), "링크는 가리키는 것을 숨긴다");
        // 원본 자리에 숨긴 다른 파일이 들어온다: 링크 자신은 그대로다
        let other = util::join(&dir, "다른");
        std::fs::write(&other, b"y").unwrap();
        fileops::set_finder_hidden(&other, true).unwrap();
        std::fs::rename(&other, &target).unwrap();
        let out = d.undo();
        assert_eq!((out.note.as_deref(), out.failed), (Some("1개는 되돌리지 못했어요: 링크 · 그 사이 없어졌거나 다른 것으로 바뀌었어요"), true));
        assert!(hidden(&target), "바뀐 원본의 숨김은 그대로");
        assert!(!hidden(&kept), "그대로인 링크는 되돌린다");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 숨기기도 진행을 세고 그만둘 수 있다
    #[test]
    fn hide_counts_progress_and_stops_when_cancelled() {
        let dir = temp("hide-stop");
        let names: Vec<String> = (1..=4).map(|i| format!("{i}")).collect();
        for n in &names {
            std::fs::write(util::join(&dir, n), b"x").unwrap();
        }
        let mut d = Desk::new();
        d.progress().stop_after.store(1, Ordering::Relaxed);
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let out = d.hide(&dir, items(&dir, &refs), true, true);
        assert_eq!((out.note.as_deref(), out.failed), (Some("1개를 숨겼어요 · 그만둬서 남은 3개는 하지 않았어요"), false));
        assert!(hidden(&util::join(&dir, "1")) && !hidden(&util::join(&dir, "2")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
