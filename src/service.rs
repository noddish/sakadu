//! 검색 서비스. SYSTEM 권한으로 NTFS 인덱스를 만들어 유지하고, 이름 있는 파이프로 검색 요청에 답한다.
//! 같은 실행 파일을 `--service`(서비스), `--install-service`/`--uninstall-service`(관리자)로 실행한다.
//!
//! 프로토콜(UTF-8, 메시지 모드):
//!   요청 "Q\t<최대 개수>\t<검색어>" → "OK\t<전체 일치>\t<마이크로초>\t<준비됨 0|1>\t<읽지 못한 드라이브>\n" + 줄마다 "D|F\t<경로>"
//!   요청 "S" → "OK\t<준비됨 0|1>\t<항목 수>\t<메모리 MB>\t<읽지 못한 드라이브>\n" + 줄마다 "<드라이브>\t<항목 수>"
//!   요청 "M\t<최대 개수>\t<검색어>\x1f<검색어>…" → "OK\t<검색어 수>\n" + 검색어마다
//!        "R\t<전체 일치>\t<마이크로초>\t<준비됨>\t<읽지 못한 드라이브>\t<줄 수>\n" + 줄마다 "D|F\t<경로>" (여러 줄 검색을 한 번에)
//!   머리줄 뒤쪽 칸과 "M"은 나중에 더한 것이라, 예전 서비스의 응답에 없으면 준비됨·실패 없음으로 보고 "M"은 하나씩 묻는다

use crate::{acl, diag};
use crate::index::{self, Query, Volume, volume_io};
use crate::util::wide;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ, FILE_SHARE_NONE, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, FlushFileBuffers, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Services::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

pub const SERVICE_NAME: &str = "SakaduIndex";
pub const PIPE_NAME: &str = r"\\.\pipe\SakaduIndex";

struct Shared {
    vols: RwLock<Vec<Volume>>,
    /// 모든 드라이브의 첫 목록 만들기가 끝났는지 (성공·실패 상관없이)
    ready: AtomicBool,
    /// 목록을 만들지 못했거나 갱신이 끊긴 드라이브 글자
    failed: RwLock<String>,
    /// 요청한 계정(로그온 세션)마다 볼 수 있는 폴더 판정
    sessions: acl::Sessions,
}

impl Shared {
    fn new(vols: Vec<Volume>, ready: bool) -> Shared {
        Shared { vols: RwLock::new(vols), ready: AtomicBool::new(ready), failed: RwLock::new(String::new()), sessions: acl::Sessions::default() }
    }

    fn mark_failed(&self, letter: char) {
        let mut f = self.failed.write().unwrap();
        if !f.contains(letter) {
            f.push(letter);
        }
    }
}

static STOP: AtomicBool = AtomicBool::new(false);
static STATUS_HANDLE: AtomicUsize = AtomicUsize::new(0);

// ---------- 인덱스 ----------

/// 모든 NTFS 고정 디스크를 병렬로 인덱싱한다. 끝난 볼륨부터 바로 검색에 넣고 저널 감시를 시작해,
/// 큰 드라이브를 기다리는 동안에도 먼저 끝난 드라이브는 찾을 수 있다
fn start_indexing() -> Arc<Shared> {
    let shared = Arc::new(Shared::new(Vec::new(), false));
    let drives = volume_io::ntfs_drives();
    diag::log(|| format!("index: drives {drives:?}"));
    let s = shared.clone();
    std::thread::spawn(move || {
        let t = std::time::Instant::now();
        std::thread::scope(|sc| {
            for &d in &drives {
                let s = s.clone();
                // 기다리는 사람이 없는 긴 읽기라 디스크를 뒤로 양보한다 (#189). 잠금은 다 읽은 뒤에만 쥔다
                sc.spawn(move || match build_quietly(d) {
                    Ok(v) => {
                        {
                            let mut vols = s.vols.write().unwrap();
                            vols.push(v);
                            // 검색 결과 순서가 끝난 순서에 따라 달라지지 않게 드라이브 순으로 둔다
                            vols.sort_by_key(|v| v.letter);
                        }
                        std::thread::spawn(move || watch(s, d));
                    }
                    Err(e) => {
                        diag::log(|| format!("index: build {d}: failed: {e}"));
                        s.mark_failed(d);
                    }
                });
            }
        });
        diag::log(|| format!("index: {} entries in {:?}", s.vols.read().unwrap().iter().map(|v| v.len()).sum::<usize>(), t.elapsed()));
        s.ready.store(true, Ordering::SeqCst);
        // 목록을 만드는 동안 먼저 물어 온 계정(로그인하며 켜진 앱 등)은 다 만든 지금 판정을 채워 둔다
        for session in s.sessions.all() {
            if session.begin_warm() {
                warm(&s, &session);
                session.end_warm();
            }
        }
    });
    shared
}

/// 볼륨 하나의 목록을 디스크를 뒤로 양보하며 만든다: 외장 하드를 꽂은 직후 다시 만드는 동안 사용자의 폴더 열기·복사가 굼떴다 (#189)
fn build_quietly(letter: char) -> windows::core::Result<Volume> {
    let _bg = sakadu::win::BackgroundIo::begin();
    volume_io::build(letter)
}

/// 한 볼륨의 USN 저널을 계속 읽어 인덱스에 반영한다.
/// 감시가 끊기면(저널 오류·볼륨을 열 수 없음) 다시 만들 때까지 그 드라이브를 검색에서 뺀다.
/// 변경을 모르는 채로 예전 목록과 권한 판정으로 답하면, 그사이 거둔 권한이 반영되지 않기 때문이다
fn watch(shared: Arc<Shared>, letter: char) {
    let start = shared.vols.read().unwrap().iter().find(|v| v.letter == letter).map(|v| (v.journal_id, v.next_usn));
    let Some(mut cursor) = start else { return };
    while !STOP.load(Ordering::SeqCst) {
        match volume_io::open(letter) {
            Ok(h) => follow(&shared, letter, &h, &mut cursor),
            Err(e) => diag::log(|| format!("index: open {letter}: {e}")),
        }
        if STOP.load(Ordering::SeqCst) {
            return;
        }
        suspend(&shared, letter);
        // 다시 만들 때까지 잠시마다 시도한다 (처음엔 곧, 실패가 이어지면 1분마다)
        let mut wait = std::time::Duration::from_secs(5);
        loop {
            std::thread::sleep(wait);
            if STOP.load(Ordering::SeqCst) {
                return;
            }
            match build_quietly(letter) {
                Ok(v) => {
                    cursor = (v.journal_id, v.next_usn);
                    resume(&shared, v);
                    break;
                }
                Err(e) => {
                    diag::log(|| format!("index: rebuild {letter}: {e}"));
                    wait = std::time::Duration::from_secs(60);
                }
            }
        }
    }
}

/// 저널을 읽어 반영한다. 오류가 나면 돌아온다
fn follow(shared: &Shared, letter: char, h: &volume_io::VolumeHandle, cursor: &mut (u64, i64)) {
    while !STOP.load(Ordering::SeqCst) {
        let (next, recs) = match volume_io::read_changes(h, cursor.0, cursor.1) {
            Ok(r) => r,
            Err(e) => {
                diag::log(|| format!("index: journal {letter}: {e}"));
                return;
            }
        };
        cursor.1 = next;
        if recs.is_empty() {
            continue;
        }
        let mut vols = shared.vols.write().unwrap();
        let Some(v) = vols.iter_mut().find(|v| v.letter == letter) else { return };
        for r in &recs {
            index::apply(v, r);
        }
        v.next_usn = next;
        v.compact_if_needed();
        // 인덱스를 바꾼 것과 같은 쓰기 잠금 안에서 판정도 지운다. 잠금을 풀고 지우면 그사이 검색이
        // 끼어들어, 아직 지우지 않은 부모의 옛 판정을 바탕으로 자식을 다시 '보임'으로 남길 수 있다
        forget_changed_folders(&shared.sessions, v, &recs);
    }
}

/// 감시가 끊긴 드라이브를 검색에서 빼고 실패로 알린다
fn suspend(shared: &Shared, letter: char) {
    let mut vols = shared.vols.write().unwrap();
    vols.retain(|v| v.letter != letter);
    shared.sessions.reset_volume(letter);
    shared.mark_failed(letter);
    diag::log(|| format!("index: {letter} left out of search until rebuilt"));
}

/// 다시 만든 드라이브를 검색에 넣는다. 칸 번호가 새로 매겨졌으니 판정도 모두 지운다
fn resume(shared: &Shared, v: Volume) {
    let letter = v.letter;
    let mut vols = shared.vols.write().unwrap();
    vols.retain(|x| x.letter != letter);
    vols.push(v);
    vols.sort_by_key(|v| v.letter);
    shared.sessions.reset_volume(letter);
    shared.failed.write().unwrap().retain(|c| c != letter);
    diag::log(|| format!("index: {letter} back in search"));
}

/// 폴더가 생기거나 지워지면 그 칸의 계정별 판정을, 폴더가 옮겨지거나 권한이 바뀌면 그 폴더와 그 아래 폴더들의 판정을 지운다.
/// (드라이브 전체를 지우면 그때마다 첫 검색이 몇 초씩 느려진다.)
/// 파일의 권한은 목록에 보이는지와 상관없다 (담은 폴더를 열 수 있으면 이름이 보인다).
/// 인덱스 쓰기 잠금을 쥔 채로 부른다
fn forget_changed_folders(sessions: &acl::Sessions, v: &Volume, recs: &[index::UsnRecord]) {
    if !sessions.any() {
        return;
    }
    let (mut slots, mut moved) = (Vec::new(), Vec::new());
    for r in recs.iter().filter(|r| r.attrs & index::ATTR_DIR != 0) {
        if r.reason & (index::REASON_RENAME_NEW | index::REASON_SECURITY_CHANGE) != 0 {
            moved.push(index::record_of(r.frn));
        } else if r.reason & (index::REASON_CREATE | index::REASON_DELETE) != 0 {
            slots.push(index::record_of(r.frn));
        }
    }
    if !slots.is_empty() {
        sessions.reset_slots(v.letter, &slots);
    }
    if !moved.is_empty() {
        sessions.reset_subtrees(v, &moved);
    }
}

/// 누가 묻는지. 서비스는 늘 파이프 상대 계정으로 걸러 답한다 (시험에서만 거르지 않음)
enum Asker {
    Session(Arc<acl::Session>),
    #[cfg(test)]
    Everyone,
}

/// 요청의 개수 한도: 없거나 숫자가 아니면 100, 많아야 500
fn parse_limit(s: Option<&str>) -> usize {
    s.and_then(|n| n.parse().ok()).unwrap_or(100usize).min(500)
}

fn handle_request(shared: &Shared, req: &str, asker: Asker) -> String {
    let mut parts = req.splitn(3, '\t');
    match parts.next() {
        Some("S") => {
            let vols = shared.vols.read().unwrap();
            let entries: usize = vols.iter().map(|v| v.len()).sum();
            let mem: usize = vols.iter().map(|v| v.memory()).sum();
            let failed = shared.failed.read().unwrap().clone();
            let mut out = format!("OK\t{}\t{}\t{}\t{failed}\n", shared.ready.load(Ordering::SeqCst) as u8, entries, mem >> 20);
            for v in vols.iter() {
                out.push_str(&format!("{}\t{}\n", v.letter, v.len()));
            }
            out
        }
        Some("Q") => {
            let limit = parse_limit(parts.next());
            let q = Query::parse(parts.next().unwrap_or(""));
            let t = std::time::Instant::now();
            let vols = shared.vols.read().unwrap();
            let refs: Vec<&Volume> = vols.iter().collect();
            let viewer = viewer(shared, asker, &refs);
            let (hits, total) = index::search_visible(&refs, &q, limit, &|vi, i| viewer.as_ref().is_none_or(|v| v.visible(&refs, vi, i)));
            let ready = shared.ready.load(Ordering::SeqCst) as u8;
            let failed = shared.failed.read().unwrap().clone();
            let mut out = format!("OK\t{}\t{}\t{ready}\t{failed}\n", total, t.elapsed().as_micros());
            push_hits(&mut out, fit_hits(&hits, MAX_REPLY));
            out
        }
        // 여러 검색어를 한 번에 (엑셀 열을 붙여넣은 여러 줄 검색). 파이프를 한 번만 오가고 인덱스도 한 번만 잠근다
        Some("M") => {
            let limit = parse_limit(parts.next());
            let qs: Vec<&str> = parts.next().unwrap_or("").split('\u{1F}').collect();
            if qs.len() > MAX_BATCH {
                return format!("ERR\t검색어는 한 번에 {MAX_BATCH}개까지예요\n");
            }
            let vols = shared.vols.read().unwrap();
            let refs: Vec<&Volume> = vols.iter().collect();
            let viewer = viewer(shared, asker, &refs);
            let visible = |vi: usize, i: u32| viewer.as_ref().is_none_or(|v| v.visible(&refs, vi, i));
            let ready = shared.ready.load(Ordering::SeqCst) as u8;
            let failed = shared.failed.read().unwrap().clone();
            let mut out = format!("OK\t{}\n", qs.len());
            for q in qs {
                let t = std::time::Instant::now();
                let (hits, total) = index::search_visible(&refs, &Query::parse(q), limit, &visible);
                // 아주 깊은 경로가 잔뜩 맞으면 답이 수 GB가 될 수 있다: 남은 몫만큼만 싣는다 (맞은 수 total은 그대로 알린다)
                let hits = fit_hits(&hits, MAX_REPLY.saturating_sub(out.len()));
                out.push_str(&format!("R\t{total}\t{}\t{ready}\t{failed}\t{}\n", t.elapsed().as_micros(), hits.len()));
                push_hits(&mut out, hits);
            }
            out
        }
        _ => "ERR\tunknown request\n".to_string(),
    }
}

/// 이 계정이 모든 폴더를 볼 수 있는지 미리 판정해 둔다. 인덱스 갱신을 오래 막지 않게 조금씩 끊어서 한다
fn warm(shared: &Shared, session: &Arc<acl::Session>) {
    const CHUNK: usize = 20_000;
    let t = std::time::Instant::now();
    let letters: Vec<char> = shared.vols.read().unwrap().iter().map(|v| v.letter).collect();
    for letter in letters {
        let mut start = 0;
        loop {
            if STOP.load(Ordering::SeqCst) {
                return;
            }
            let (end, slots) = {
                let vols = shared.vols.read().unwrap();
                let Some(v) = vols.iter().find(|v| v.letter == letter) else { break };
                let viewer = shared.sessions.viewer(session, &[v]);
                let end = (start + CHUNK).min(v.slots());
                for i in start..end {
                    if v.is_dir_slot(i) {
                        viewer.listable(&[v], 0, i as u32);
                    }
                }
                (end, v.slots())
            };
            if end >= slots {
                break;
            }
            start = end;
            // 인덱스 갱신(쓰기 잠금)이 끼어들 틈을 준다. 읽기 잠금을 곧바로 다시 잡으면
            // Windows의 잠금은 쓰는 쪽을 먼저 들여보내지 않아 새 파일 반영이 몇 초씩 밀린다
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    diag::log(|| format!("acl: warmed in {:?}", t.elapsed()));
}

/// 이 요청의 판정기 (시험용 전체 보기면 None)
fn viewer(shared: &Shared, asker: Asker, vols: &[&Volume]) -> Option<acl::Viewer> {
    match asker {
        Asker::Session(s) => Some(shared.sessions.viewer(&s, vols)),
        #[cfg(test)]
        Asker::Everyone => None,
    }
}

/// 한 번의 답에 싣는 결과 글자 수 상한 (바이트). 보통 검색은 수십 KB다
const MAX_REPLY: usize = 16 << 20;

/// 앞에서부터 room 바이트 안에 드는 결과만
fn fit_hits(hits: &[index::Hit], room: usize) -> &[index::Hit] {
    let mut used = 0;
    let n = hits
        .iter()
        .take_while(|h| {
            used += h.path.len() + 3;
            used <= room
        })
        .count();
    &hits[..n]
}

fn push_hits(out: &mut String, hits: &[index::Hit]) {
    for h in hits {
        out.push(if h.is_dir { 'D' } else { 'F' });
        out.push('\t');
        out.push_str(&h.path);
        out.push('\n');
    }
}

// ---------- 파이프 서버 ----------

/// 시스템·관리자는 전체, 로그인한(대화형) 사용자는 읽기/쓰기만 허용
/// 로그인한 사용자(IU)에게 주는 통로 권한: 읽기 전부 + 데이터·속성·확장 속성 쓰기 (FILE_GENERIC_READ | FILE_WRITE_DATA |
/// FILE_WRITE_EA | FILE_WRITE_ATTRIBUTES). GENERIC_WRITE를 주면 FILE_APPEND_DATA(= FILE_CREATE_PIPE_INSTANCE)도 따라가,
/// 같은 PC에 로그인한 다른 사용자가 같은 이름의 가짜 통로를 열어 검색어를 엿보거나 가짜 결과를 줄 수 있다
const IU_PIPE_ACCESS: u32 = 0x0012_019B;
/// 앱이 통로를 열 때 청하는 권한 (IU_PIPE_ACCESS 안에서): 읽기, 요청 쓰기, 메시지 모드로 바꾸기(속성 쓰기)
const CLIENT_PIPE_ACCESS: u32 = FILE_GENERIC_READ.0 | FILE_WRITE_DATA.0 | FILE_WRITE_ATTRIBUTES.0;

fn pipe_sddl() -> String {
    format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;{IU_PIPE_ACCESS:#x};;;IU)")
}

/// 통로의 보안 속성. 보안 설명자는 시스템이 LocalAlloc으로 받아 준 메모리라 다 쓰면 LocalFree로 돌려준다
struct PipeSecurity(SECURITY_ATTRIBUTES);

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        let _ = unsafe { LocalFree(Some(HLOCAL(self.0.lpSecurityDescriptor))) };
    }
}

fn pipe_security() -> Option<PipeSecurity> {
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(pipe_sddl()), 1, &mut sd, None).ok()? };
    Some(PipeSecurity(SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() }))
}

/// 한 앱이 통로를 붙잡아 다른 앱(다른 사용자 포함)의 검색을 막지 못하게 하는 시간 한도
#[derive(Clone, Copy)]
struct Limits {
    /// 붙은 앱이 요청을 보내기까지
    read: std::time::Duration,
    /// 답을 다 읽어 가기까지
    write: std::time::Duration,
}

const LIMITS: Limits = Limits { read: std::time::Duration::from_secs(2), write: std::time::Duration::from_secs(5) };

/// 한 번에 묻는 검색어 수의 상한 ("M"). 앱은 16개씩 묻는다
const MAX_BATCH: usize = 64;

/// 통로 일꾼이 한 단계에서 너무 오래 기다리면 그 기다림을 끊는 감시꾼. 일꾼이 기다리는 I/O(연결 기다리기·읽기·답 내보내기)를
/// 통로 핸들의 CancelIoEx로 끊는다. 멈추라고 하면(stop) 연결 기다리기도 끊는다.
/// 통로가 겹친(overlapped) 핸들이라 끊기는 기다리지 않고 돌아온다. 예전의 동기 핸들에서는 끊긴 일꾼이 곧바로 다음 기다림
/// (연결 기다리기)에 들어가면 그 기다림이 끝날 때까지 감시꾼이 끊기 호출에서 돌아오지 못해, 그 뒤로는 한도도 멈춤도 걸리지 않았다
struct Watch {
    /// 끊을 통로 (일꾼의 핸들을 복제해 쥔다: 일꾼이 닫은 핸들 번호가 다른 파일에 다시 쓰여도 엉뚱한 것을 끊지 않게)
    pipe: std::sync::Mutex<Option<PipeHandle>>,
    /// 지금 단계를 끊을 때 (Instant 기준 ms). 0이면 한도 없음
    deadline: AtomicU64,
    born: std::time::Instant,
}

impl Watch {
    fn start(stop: &'static AtomicBool) -> Arc<Watch> {
        let w = Arc::new(Watch { pipe: std::sync::Mutex::new(None), deadline: AtomicU64::new(0), born: std::time::Instant::now() });
        let me = w.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(50));
                let due = me.deadline.load(Ordering::SeqCst);
                let late = due != 0 && me.born.elapsed().as_millis() as u64 >= due;
                if late || stop.load(Ordering::SeqCst) {
                    // 기다리지 않고 돌아온다. 그때 걸린 I/O가 없으면 아무 일도 없고, 다음 틱에 다시 끊는다
                    if let Some(p) = me.pipe.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                        unsafe {
                            let _ = windows::Win32::System::IO::CancelIoEx(p.0, None);
                        }
                    }
                }
                if stop.load(Ordering::SeqCst) && Arc::strong_count(&me) == 1 {
                    return;
                }
            }
        });
        w
    }

    /// 지켜볼 통로 (None이면 놓는다: 통로를 닫고 다시 만들기 전에. 복제가 남아 있으면 첫 인스턴스를 다시 만들지 못한다)
    fn watch_pipe(&self, pipe: Option<HANDLE>) {
        use windows::Win32::System::Threading::GetCurrentProcess;
        let dup = pipe.and_then(|h| {
            let mut out = HANDLE::default();
            unsafe { DuplicateHandle(GetCurrentProcess(), h, GetCurrentProcess(), &mut out, 0, false, DUPLICATE_SAME_ACCESS) }.ok().map(|_| PipeHandle(out))
        });
        *self.pipe.lock().unwrap_or_else(|e| e.into_inner()) = dup;
    }

    /// 다음 기다림의 한도 (None이면 한도 없이: 다음 앱이 붙기를 기다릴 때)
    fn limit(&self, d: Option<std::time::Duration>) {
        let due = d.map_or(0, |d| (self.born.elapsed() + d).as_millis().max(1) as u64);
        self.deadline.store(due, Ordering::SeqCst);
    }
}

fn serve(shared: Arc<Shared>) {
    serve_on(PIPE_NAME, shared, &STOP, LIMITS);
}

/// 겹친(overlapped) I/O 하나를 걸고 끝날 때까지 기다린다. 옮긴 바이트 수를 돌려준다.
/// 감시꾼이 CancelIoEx로 끊으면 ERROR_OPERATION_ABORTED로 끝난다. 끝날 때까지 기다리므로 ov는 이 안에서만 쓰인다
fn finish_io(pipe: HANDLE, event: HANDLE, issue: impl FnOnce(&mut OVERLAPPED) -> windows::core::Result<()>) -> windows::core::Result<u32> {
    let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
    match issue(&mut ov) {
        Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => return Err(e),
        _ => {}
    }
    let mut n = 0u32;
    unsafe { GetOverlappedResult(pipe, &ov, &mut n, true) }.map(|_| n)
}

/// 통로 name으로 요청을 받는다. stop이 켜지면 끝난다
fn serve_on(name: &str, shared: Arc<Shared>, stop: &'static AtomicBool, limits: Limits) {
    let sa = pipe_security();
    let name = HSTRING::from(name);
    let mut req = vec![0u8; 64 * 1024];
    let Ok(event) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
        diag::log(|| "pipe: CreateEvent failed".to_string());
        return;
    };
    let event = PipeHandle(event);
    let watch = Watch::start(stop);
    // 통로는 처음 한 번만 첫 인스턴스(최대 1개)로 만들고, 요청마다 끊고 다시 받으며 계속 쓴다.
    // 다른 프로세스가 이 이름을 먼저 잡고 있으면 만들기가 실패해 남이 만든 통로에 끼지 않고(앱도 서버를 확인한다),
    // 최대 1개라 누구도 두 번째 인스턴스를 만들지 못한다. 요청마다 닫고 다시 만들면 앱이 아직 핸들을 쥐고 있는 동안
    // 첫 인스턴스를 만들지 못해 검색이 멈췄다.
    // 통로는 겹친(overlapped) I/O로 연다: 동기 핸들은 그 핸들의 I/O를 한 줄로 세워, 감시꾼의 끊기가 일꾼의 다음 기다림
    // (다음 앱을 기다리는 연결)이 끝날 때까지 돌아오지 못했다. 그러면 그 뒤로는 한도도 멈춤도 걸리지 않았다
    let mut owned: Option<PipeHandle> = None;
    while !stop.load(Ordering::SeqCst) {
        let pipe = match &owned {
            Some(p) => p.0,
            None => {
                let h = unsafe {
                    CreateNamedPipeW(
                        &name,
                        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                        PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                        1,
                        4 << 20,
                        64 * 1024,
                        0,
                        sa.as_ref().map(|s| &s.0 as *const _),
                    )
                };
                if h.is_invalid() {
                    diag::log(|| "pipe: CreateNamedPipe failed".to_string());
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    continue;
                }
                owned = Some(PipeHandle(h));
                watch.watch_pipe(Some(h));
                h
            }
        };
        watch.limit(None);
        let connected = finish_io(pipe, event.0, |ov| unsafe { ConnectNamedPipe(pipe, Some(ov)) });
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let gone = connected.as_ref().err().is_some_and(|e| e.code() == ERROR_NO_DATA.to_hresult());
        let aborted = connected.as_ref().err().is_some_and(|e| e.code() == ERROR_OPERATION_ABORTED.to_hresult());
        if aborted {
            // 감시꾼이 늦게 끊은 것 (앞 단계의 한도가 이 기다림에 걸렸다): 다시 기다린다
            continue;
        }
        if !gone && connected.as_ref().err().is_some_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
            // 통로가 망가졌다: 닫고 다시 만든다
            diag::log(|| format!("pipe: ConnectNamedPipe failed ({:?}), recreating", connected.as_ref().err()));
            watch.watch_pipe(None);
            owned = None;
            continue;
        }
        if !gone {
            // 붙고서 요청을 보내지 않는 앱은 한도가 지나면 끊는다
            watch.limit(Some(limits.read));
            let read = finish_io(pipe, event.0, |ov| unsafe { ReadFile(pipe, Some(&mut req), None, Some(ov)) });
            watch.limit(None);
            if let Some(got) = read.ok().filter(|_| !stop.load(Ordering::SeqCst)) {
                let text = String::from_utf8_lossy(&req[..got as usize]).into_owned();
                // 요청한 계정이 볼 수 있는 것만 답한다. 계정을 알 수 없으면 답하지 않는다
                let session = acl::Client::of_pipe(pipe).map(|c| shared.sessions.session(c));
                let resp = match &session {
                    Some(s) => handle_request(&shared, &text, Asker::Session(s.clone())),
                    None => "ERR\t요청한 계정을 확인하지 못했어요\n".to_string(),
                };
                // 답을 읽어 가지 않는 앱도 한도가 지나면 끊는다
                watch.limit(Some(limits.write));
                if finish_io(pipe, event.0, |ov| unsafe { WriteFile(pipe, Some(resp.as_bytes()), None, Some(ov)) }).is_ok() {
                    // 앱이 답을 다 읽을 때까지 (끊으면 읽지 않은 답이 버려진다)
                    unsafe {
                        let _ = FlushFileBuffers(pipe);
                    }
                }
                watch.limit(None);
                // 검색 창을 열면 먼저 상태를 묻는다: 그때 이 계정의 폴더 판정을 미리 채워, 첫 검색이 느리지 않게 한다.
                // 한 번에 한 계정만 (계정을 바꿔 가며 물어 SYSTEM이 디스크 전체를 여러 번 훑게 하지 못하게)
                if let Some(s) = session.filter(|s| text.starts_with('S') && begin_warm_any() && (s.begin_warm() || end_warm_any())) {
                    let shared = shared.clone();
                    std::thread::spawn(move || {
                        warm(&shared, &s);
                        s.end_warm();
                        end_warm_any();
                    });
                }
            }
        }
        // 앱이 아직 핸들을 쥐고 있어도 끊으면 다음 앱을 받을 수 있다
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
        }
    }
}

/// 미리 판정이 지금 도는 계정이 있는지 (한 번에 하나)
static WARMING: AtomicBool = AtomicBool::new(false);

fn begin_warm_any() -> bool {
    WARMING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).is_ok()
}

/// 미리 판정을 마쳤다. 언제나 false (조건식 안에서 시작을 되돌릴 때도 쓴다)
fn end_warm_any() -> bool {
    WARMING.store(false, Ordering::Release);
    false
}

/// 관리자 창에서 콘솔 없이 바로 돌리는 개발용 모드 (`--serve`)
pub fn run_foreground() {
    let shared = start_indexing();
    serve(shared);
}

// ---------- Windows 서비스 ----------

fn set_status(state: SERVICE_STATUS_CURRENT_STATE, accept: u32) {
    let h = STATUS_HANDLE.load(Ordering::SeqCst);
    if h == 0 {
        return;
    }
    let st = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: accept,
        dwWin32ExitCode: 0,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: 5000,
    };
    unsafe {
        let _ = SetServiceStatus(SERVICE_STATUS_HANDLE(h as *mut c_void), &st);
    }
}

unsafe extern "system" fn control_handler(control: u32, _event: u32, _data: *mut c_void, _ctx: *mut c_void) -> u32 {
    match control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            STOP.store(true, Ordering::SeqCst);
            set_status(SERVICE_STOP_PENDING, 0);
            // 연결을 기다리는 통로 일꾼은 감시꾼(Watch)이 STOP을 보고 끊는다. 예전처럼 자기 통로에 붙어 깨우면,
            // 다른 앱이 통로를 붙잡고 있을 때 깨우지 못해 멈추기·다시 설치가 막혔다
            NO_ERROR.0
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR.0,
        _ => ERROR_CALL_NOT_IMPLEMENTED.0,
    }
}

unsafe extern "system" fn service_main(_argc: u32, _argv: *mut PWSTR) {
    let name = HSTRING::from(SERVICE_NAME);
    let Ok(h) = (unsafe { RegisterServiceCtrlHandlerExW(&name, Some(control_handler), None) }) else { return };
    STATUS_HANDLE.store(h.0 as usize, Ordering::SeqCst);
    set_status(SERVICE_RUNNING, SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN);
    run_foreground();
    set_status(SERVICE_STOPPED, 0);
}

/// 서비스 제어 관리자가 `--service`로 실행했을 때
pub fn run_as_service() -> windows::core::Result<()> {
    let mut name = wide(SERVICE_NAME);
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: PWSTR(name.as_mut_ptr()), lpServiceProc: Some(service_main) },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }
}

// ---------- 설치·제거 (관리자 권한으로 실행) ----------

struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}

/// 두 경로가 같은 파일인지 (대소문자·짧은 이름·.. 차이를 없애고 비교). 한쪽이 아직 없으면 다른 파일이다
/// SYSTEM으로 실행할 파일을 두는 곳. 환경 변수(ProgramFiles)가 아니라 시스템에 등록된 Program Files 폴더를 쓴다:
/// 관리자 권한으로 띄운 설치에 바뀐 환경 변수가 넘어오면 사용자가 쓸 수 있는 폴더에서 서비스가 돌 수 있었다
fn install_dir() -> PathBuf {
    let known = crate::shell::known_folder(&windows::Win32::UI::Shell::FOLDERID_ProgramFiles);
    PathBuf::from(known.filter(|s| !s.is_empty()).unwrap_or_else(|| "C:\\Program Files".into())).join("Sakadu")
}

/// 실행 중이면 멈추고 지운다 (재설치·제거 공용)
fn remove_existing(scm: &Sc) {
    unsafe {
        let Ok(svc) = OpenServiceW(scm.0, &HSTRING::from(SERVICE_NAME), SERVICE_ALL_ACCESS) else { return };
        let svc = Sc(svc);
        let mut st = SERVICE_STATUS::default();
        let _ = ControlService(svc.0, SERVICE_CONTROL_STOP, &mut st);
        for _ in 0..50 {
            if QueryServiceStatus(svc.0, &mut st).is_err() || st.dwCurrentState == SERVICE_STOPPED {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let _ = DeleteService(svc.0);
    }
}

pub fn install() -> Result<(), String> {
    unsafe {
        let scm = Sc(OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ALL_ACCESS).map_err(|e| format!("서비스 관리자를 열 수 없어요: {}", sakadu::errtext::win(&e)))?);
        remove_existing(&scm);
        // SYSTEM으로 실행할 파일은 관리자만 쓸 수 있는 위치에 둔다
        let dir = install_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), sakadu::errtext::io(&e)))?;
        let target = dir.join("sakadu.exe");
        let me = std::env::current_exe().map_err(|e| sakadu::errtext::io(&e))?;
        // 대소문자·짧은 이름만 다른 같은 파일이면 자기 자신 위로 복사하려다 실패한다 (그때는 옛 서비스를 이미 지운 뒤다)
        if !sakadu::util::same_file(&me, &target) {
            // 이전 파일이 아직 잠겨 있을 수 있어 잠시 재시도
            let mut last = None;
            for _ in 0..20 {
                match std::fs::copy(&me, &target) {
                    Ok(_) => {
                        last = None;
                        break;
                    }
                    Err(e) => last = Some(e),
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            if let Some(e) = last {
                return Err(format!("{}: {}", target.display(), sakadu::errtext::io(&e)));
            }
        }
        let bin = HSTRING::from(format!("\"{}\" --service", target.display()));
        let create = || {
            CreateServiceW(
                scm.0,
                &HSTRING::from(SERVICE_NAME),
                w!("Sakadu 검색 인덱스"),
                SERVICE_ALL_ACCESS,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                &bin,
                PCWSTR::null(),
                None,
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
            )
        };
        // 옛 서비스를 지워도 누가 그 서비스를 열어 두고 있으면(서비스 창 등) 다 닫힐 때까지 "지울 예정"으로 남아 같은 이름으로
        // 만들 수 없다. 잠시 기다리며 다시 해 본다
        let mut made = create();
        for _ in 0..40 {
            match &made {
                Err(e) if e.code() == ERROR_SERVICE_MARKED_FOR_DELETE.to_hresult() => {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    made = create();
                }
                _ => break,
            }
        }
        let svc = Sc(made.map_err(|e| {
            if e.code() == ERROR_SERVICE_MARKED_FOR_DELETE.to_hresult() {
                "이전 서비스가 아직 지워지는 중이에요. 서비스 창을 닫고 다시 설치해 주세요".to_string()
            } else {
                format!("서비스를 만들 수 없어요: {}", sakadu::errtext::win(&e))
            }
        })?);
        let mut desc = wide("Sakadu 파일 관리자의 빠른 파일 이름 검색(NTFS MFT·USN 저널 인덱스)");
        let info = SERVICE_DESCRIPTIONW { lpDescription: PWSTR(desc.as_mut_ptr()) };
        let _ = ChangeServiceConfig2W(svc.0, SERVICE_CONFIG_DESCRIPTION, Some(&info as *const _ as *const c_void));
        // 서비스가 뜻밖에 끝나면 5초 뒤·30초 뒤에 다시 시작한다 (그다음은 그대로 둔다). 하루가 지나면 셈을 다시 한다
        let mut actions = [
            SC_ACTION { Type: SC_ACTION_RESTART, Delay: 5_000 },
            SC_ACTION { Type: SC_ACTION_RESTART, Delay: 30_000 },
            SC_ACTION { Type: SC_ACTION_NONE, Delay: 0 },
        ];
        let failure = SERVICE_FAILURE_ACTIONSW { dwResetPeriod: 86_400, cActions: actions.len() as u32, lpsaActions: actions.as_mut_ptr(), ..Default::default() };
        let _ = ChangeServiceConfig2W(svc.0, SERVICE_CONFIG_FAILURE_ACTIONS, Some(&failure as *const _ as *const c_void));
        StartServiceW(svc.0, None).map_err(|e| format!("서비스를 시작할 수 없어요: {}", sakadu::errtext::win(&e)))?;
    }
    Ok(())
}

/// 서비스가 등록돼 있는지 (관리자 권한 없이 조회). 설정 메뉴 표시용
pub fn is_installed() -> bool {
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else { return false };
        let scm = Sc(scm);
        OpenServiceW(scm.0, &HSTRING::from(SERVICE_NAME), SERVICE_QUERY_STATUS).map(Sc).is_ok()
    }
}

pub fn uninstall() -> Result<(), String> {
    unsafe {
        let scm = Sc(OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ALL_ACCESS).map_err(|e| e.to_string())?);
        remove_existing(&scm);
    }
    let _ = std::fs::remove_dir_all(install_dir());
    Ok(())
}

// ---------- 클라이언트 (앱에서 사용) ----------

#[derive(Debug)]
pub enum SearchError {
    /// 서비스가 설치되지 않았거나 멈춤
    NotRunning,
    Other(String),
}

pub struct SearchResponse {
    pub total: usize,
    pub micros: u64,
    pub hits: Vec<(bool, String)>,
    /// 서비스가 모든 드라이브 목록을 다 만들었는지 (아니면 결과가 일부만일 수 있음)
    pub ready: bool,
    /// 읽지 못한 드라이브 글자 (그 드라이브는 결과에 없음)
    pub failed: String,
}

fn query_raw(req: &str) -> Result<String, SearchError> {
    transact(PIPE_NAME, req.as_bytes(), true)
}

/// 통로 핸들. 버릴 때 CloseHandle
use sakadu::win::OwnedHandle as PipeHandle;

/// 서비스 관리자가 아는 검색 서비스의 프로세스 번호 (돌고 있지 않으면 None)
fn service_pid() -> Option<u32> {
    unsafe {
        let scm = Sc(OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT).ok()?);
        let svc = Sc(OpenServiceW(scm.0, &HSTRING::from(SERVICE_NAME), SERVICE_QUERY_STATUS).ok()?);
        let mut st = SERVICE_STATUS_PROCESS::default();
        let buf = std::slice::from_raw_parts_mut(&mut st as *mut SERVICE_STATUS_PROCESS as *mut u8, size_of::<SERVICE_STATUS_PROCESS>());
        let mut need = 0u32;
        QueryServiceStatusEx(svc.0, SC_STATUS_PROCESS_INFO, Some(buf), &mut need).ok()?;
        (st.dwProcessId != 0).then_some(st.dwProcessId)
    }
}

/// 통로로 요청 하나를 보내고 답을 받는다.
/// 신원 확인만 허락해(SECURITY_IDENTIFICATION) 상대가 이 계정을 흉내 내지 못하게 하고, check_server면 상대가 정말
/// 검색 서비스(서비스 관리자가 아는 프로세스)인지 확인한 뒤에야 검색어를 보낸다
fn transact(name: &str, req: &[u8], check_server: bool) -> Result<String, SearchError> {
    let name = HSTRING::from(name);
    let open = || unsafe { CreateFileW(&name, CLIENT_PIPE_ACCESS, FILE_SHARE_NONE, None, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) };
    let mut opened = open();
    if opened.as_ref().err().is_some_and(|e| e.code() == ERROR_PIPE_BUSY.to_hresult()) {
        unsafe {
            let _ = WaitNamedPipeW(&name, 3000);
        }
        opened = open();
    }
    let pipe = match opened {
        Ok(h) => PipeHandle(h),
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Err(SearchError::NotRunning),
        Err(e) => return Err(SearchError::Other(sakadu::errtext::win(&e))),
    };
    if check_server {
        let mut pid = 0u32;
        let known = unsafe { GetNamedPipeServerProcessId(pipe.0, &mut pid) }.is_ok() && service_pid() == Some(pid);
        if !known {
            diag::log(|| format!("pipe: server process {pid} is not the search service"));
            return Err(SearchError::Other("검색 서비스를 확인하지 못했어요".to_string()));
        }
    }
    let mode = PIPE_READMODE_MESSAGE;
    unsafe { SetNamedPipeHandleState(pipe.0, Some(&mode), None, None) }.map_err(|e| SearchError::Other(sakadu::errtext::win(&e)))?;
    let mut out = vec![0u8; 4 << 20];
    let mut read = 0u32;
    let sent = unsafe { TransactNamedPipe(pipe.0, Some(req.as_ptr() as *const c_void), req.len() as u32, Some(out.as_mut_ptr() as *mut c_void), out.len() as u32, &mut read, None) };
    let mut total = read as usize;
    match sent {
        Ok(()) => {}
        // 답이 버퍼보다 크면 나머지를 이어 읽는다
        Err(e) if e.code() == ERROR_MORE_DATA.to_hresult() => loop {
            out.resize(total + (1 << 20), 0);
            let mut got = 0u32;
            let more = unsafe { ReadFile(pipe.0, Some(&mut out[total..]), Some(&mut got), None) };
            total += got as usize;
            match more {
                Ok(()) => break,
                Err(e) if e.code() == ERROR_MORE_DATA.to_hresult() => continue,
                Err(e) => return Err(SearchError::Other(sakadu::errtext::win(&e))),
            }
        },
        Err(e) => return Err(SearchError::Other(sakadu::errtext::win(&e))),
    }
    Ok(String::from_utf8_lossy(&out[..total]).into_owned())
}

pub fn query(q: &str, limit: usize) -> Result<SearchResponse, SearchError> {
    let text = query_raw(&format!("Q\t{limit}\t{q}"))?;
    let mut lines = text.lines();
    let head = ok_head(lines.next())?;
    let hits = lines.filter_map(parse_hit).collect();
    Ok(SearchResponse {
        total: head.get(1).and_then(|n| n.parse().ok()).unwrap_or(0),
        micros: head.get(2).and_then(|n| n.parse().ok()).unwrap_or(0),
        hits,
        ready: head.get(3) != Some(&"0"),
        failed: head.get(4).map(|s| s.trim().to_string()).unwrap_or_default(),
    })
}

/// 한 번에 묻는 검색어 수 (응답이 파이프 버퍼를 넘지 않게)
const BATCH: usize = 16;

/// 여러 검색어를 묶어서 묻는다. 결과는 검색어 순서대로.
/// 묶음 요청을 모르는 예전 서비스면 하나씩 묻는다
pub fn query_many(qs: &[&str], limit: usize) -> Vec<Result<SearchResponse, SearchError>> {
    if qs.len() <= 1 {
        return qs.iter().map(|q| query(q, limit)).collect();
    }
    let mut out = Vec::with_capacity(qs.len());
    for chunk in qs.chunks(BATCH) {
        let batch = query_raw(&format!("M\t{limit}\t{}", chunk.join("\u{1F}"))).and_then(|text| parse_batch(&text));
        match batch {
            Ok(rs) if rs.len() == chunk.len() => out.extend(rs.into_iter().map(Ok)),
            Err(SearchError::NotRunning) => out.extend(chunk.iter().map(|_| Err(SearchError::NotRunning))),
            _ => out.extend(chunk.iter().map(|q| query(q, limit))),
        }
    }
    out
}

fn parse_batch(text: &str) -> Result<Vec<SearchResponse>, SearchError> {
    let mut lines = text.lines();
    ok_head(lines.next())?;
    let mut out = Vec::new();
    while let Some(line) = lines.next() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.first() != Some(&"R") || f.len() < 6 {
            return Err(SearchError::Other("응답 오류".to_string()));
        }
        let n: usize = f[5].parse().unwrap_or(0);
        let hits = lines.by_ref().take(n).filter_map(parse_hit).collect();
        out.push(SearchResponse {
            total: f[1].parse().unwrap_or(0),
            micros: f[2].parse().unwrap_or(0),
            hits,
            ready: f[3] != "0",
            failed: f[4].trim().to_string(),
        });
    }
    Ok(out)
}

/// 답의 첫 줄을 칸으로 나눈다. OK가 아니면 그 줄의 오류 글
fn ok_head(first: Option<&str>) -> Result<Vec<&str>, SearchError> {
    let head: Vec<&str> = first.unwrap_or("").split('\t').collect();
    if head.first() != Some(&"OK") {
        return Err(SearchError::Other(head.get(1).unwrap_or(&"응답 오류").to_string()));
    }
    Ok(head)
}

/// 결과 한 줄 "D\t경로" (폴더) 또는 "F\t경로" (파일)
fn parse_hit(line: &str) -> Option<(bool, String)> {
    line.split_once('\t').map(|(k, p)| (k == "D", p.to_string()))
}

/// 관리자 권한(UAC)으로 같은 실행 파일을 서비스 설치(uninstall이면 제거) 모드로 띄운다
pub fn run_elevated(hwnd: windows::Win32::Foundation::HWND, uninstall: bool) {
    use windows::core::{HSTRING, PCWSTR, w};
    let Ok(me) = std::env::current_exe() else { return };
    let arg = if uninstall { w!("--uninstall-service") } else { w!("--install-service") };
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(Some(hwnd), w!("runas"), &HSTRING::from(me.as_os_str()), arg, PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
    }
}

/// (인덱스 준비 완료, 항목 수)
pub fn status() -> Result<(bool, usize), SearchError> {
    parse_status(&query_raw("S")?)
}

/// 상태 답을 읽는다. 오류 답(ERR)을 "아직 준비 중"으로 읽으면 검색창이 영영 준비 중으로 남는다
fn parse_status(text: &str) -> Result<(bool, usize), SearchError> {
    let head = ok_head(text.lines().next())?;
    Ok((head.get(1) == Some(&"1"), head.get(2).and_then(|n| n.parse().ok()).unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 로그인한 사용자에게 통로 인스턴스를 만드는 권한(FILE_CREATE_PIPE_INSTANCE = 4)을 주지 않고, 앱이 청하는 권한은 그 안에 있다
    #[test]
    fn pipe_dacl_withholds_instance_creation() {
        assert_eq!(IU_PIPE_ACCESS & 0x4, 0);
        assert_eq!(CLIENT_PIPE_ACCESS & !IU_PIPE_ACCESS, 0);
        assert!(pipe_sddl().contains("(A;;0x12019b;;;IU)"));
    }

    /// 상태 답: 오류 답은 오류로, 정상 답은 준비 여부와 항목 수로
    #[test]
    fn a_status_error_is_not_read_as_still_preparing() {
        assert!(parse_status("ERR\t요청한 계정을 확인하지 못했어요\n").is_err());
        assert!(matches!(parse_status("OK\t1\t1200\t0\t\n"), Ok((true, 1200))));
        assert!(matches!(parse_status("OK\t0\t5\t0\t\n"), Ok((false, 5))));
    }

    /// 아주 긴 경로가 잔뜩 맞아도 답에는 정한 몫만큼만 싣는다
    #[test]
    fn hits_are_cut_to_the_reply_room() {
        let hit = |n: usize| index::Hit { path: "C:\\".to_string() + &"a".repeat(n), is_dir: false, score: 0 };
        let hits = vec![hit(100), hit(100), hit(100)];
        assert_eq!(fit_hits(&hits, 1000).len(), 3);
        assert_eq!(fit_hits(&hits, 220).len(), 2);
        assert_eq!(fit_hits(&hits, 10).len(), 0);
    }

    /// 새 권한의 통로로 요청 하나를 주고받고, 같은 이름의 첫 인스턴스는 다시 만들 수 없다
    #[test]
    fn pipe_round_trip_with_restricted_dacl() {
        let name = format!("\\\\.\\pipe\\SakaduTest-{}-{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], "");
        let sa = pipe_security().expect("security descriptor");
        let h = HSTRING::from(name.as_str());
        let mode = PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let server = unsafe { CreateNamedPipeW(&h, PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, mode, PIPE_UNLIMITED_INSTANCES, 4096, 4096, 0, Some(&sa.0)) };
        assert!(!server.is_invalid());
        // 남이 이미 잡은 이름에는 첫 인스턴스를 만들 수 없다 (서비스가 가짜 통로에 끼지 않음)
        let squat = unsafe { CreateNamedPipeW(&h, PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, mode, PIPE_UNLIMITED_INSTANCES, 4096, 4096, 0, Some(&sa.0)) };
        assert!(squat.is_invalid());
        let server = PipeHandle(server);
        let raw = server.0.0 as usize;
        let t = std::thread::spawn(move || unsafe {
            let p = HANDLE(raw as *mut c_void);
            let _ = ConnectNamedPipe(p, None);
            let mut buf = [0u8; 64];
            let mut got = 0u32;
            let _ = ReadFile(p, Some(&mut buf), Some(&mut got), None);
            let reply = format!("OK\t{}", String::from_utf8_lossy(&buf[..got as usize]));
            let _ = WriteFile(p, Some(reply.as_bytes()), None, None);
            let _ = FlushFileBuffers(p);
        });
        let resp = transact(&name, b"S", false).expect("transact");
        t.join().unwrap();
        assert_eq!(resp, "OK\tS");
        drop(server);
    }

    /// 서비스가 쓰는 방식: 최대 1개인 첫 인스턴스를 끊고 다시 받으며 쓴다. 앞 앱이 핸들을 쥐고 있어도 다음 앱이 바로 붙고,
    /// 그동안 누구도 같은 이름의 인스턴스를 더 만들지 못한다
    #[test]
    fn single_instance_serves_next_client_while_previous_holds_handle() {
        let name = format!("\\\\.\\pipe\\SakaduTest1-{}", std::process::id());
        let sa = pipe_security().expect("security descriptor");
        let h = HSTRING::from(name.as_str());
        let mode = PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let server = unsafe { CreateNamedPipeW(&h, PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, mode, 1, 4096, 4096, 0, Some(&sa.0)) };
        assert!(!server.is_invalid());
        let extra = unsafe { CreateNamedPipeW(&h, PIPE_ACCESS_DUPLEX, mode, 1, 4096, 4096, 0, Some(&sa.0)) };
        assert!(extra.is_invalid(), "a second instance must not be possible");
        let server = PipeHandle(server);
        let raw = server.0.0 as usize;
        let t = std::thread::spawn(move || unsafe {
            let p = HANDLE(raw as *mut c_void);
            for _ in 0..2 {
                let _ = ConnectNamedPipe(p, None);
                let mut buf = [0u8; 64];
                let mut got = 0u32;
                let _ = ReadFile(p, Some(&mut buf), Some(&mut got), None);
                let _ = WriteFile(p, Some(&buf[..got as usize]), None, None);
                let _ = FlushFileBuffers(p);
                let _ = DisconnectNamedPipe(p);
            }
        });
        // 첫 앱은 답을 받은 뒤에도 핸들을 쥐고 있다
        let first = unsafe { CreateFileW(&h, CLIENT_PIPE_ACCESS, FILE_SHARE_NONE, None, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) }.expect("first client");
        let first = PipeHandle(first);
        let pmode = PIPE_READMODE_MESSAGE;
        unsafe { SetNamedPipeHandleState(first.0, Some(&pmode), None, None) }.unwrap();
        let mut out = [0u8; 64];
        let mut read = 0u32;
        unsafe { TransactNamedPipe(first.0, Some(b"one".as_ptr() as *const c_void), 3, Some(out.as_mut_ptr() as *mut c_void), 64, &mut read, None) }.unwrap();
        assert_eq!(&out[..read as usize], b"one");
        let started = std::time::Instant::now();
        assert_eq!(transact(&name, b"two", false).expect("second client"), "two");
        assert!(started.elapsed() < std::time::Duration::from_millis(900), "second client waited {:?}", started.elapsed());
        t.join().unwrap();
        drop(first);
        drop(server);
    }

    /// 붙고서 아무것도 보내지 않거나 답을 읽어 가지 않는 앱이 있어도, 한도가 지나면 다음 앱이 답을 받는다.
    /// 멈추라고 하면 연결을 기다리던 일꾼도 곧 끝난다
    #[test]
    fn a_silent_client_cannot_hold_the_pipe() {
        // 통로가 걸려 멈춰도 CI가 몇 시간씩 돌지 않게, 본문을 따로 돌리고 한도를 넘으면 어느 단계였는지 알리며 실패한다
        let step = Arc::new(std::sync::Mutex::new("start"));
        let (done, finished) = std::sync::mpsc::channel();
        let body = {
            let step = step.clone();
            std::thread::spawn(move || {
                silent_client_body(&|s| *step.lock().unwrap() = s);
                let _ = done.send(());
            })
        };
        match finished.recv_timeout(std::time::Duration::from_secs(30)) {
            Ok(()) => body.join().unwrap(),
            // 본문이 실패했다: 그 실패를 그대로 보인다
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::panic::resume_unwind(body.join().unwrap_err()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("hung for 30 s at step: {}", step.lock().unwrap()),
        }
    }

    fn silent_client_body(step: &dyn Fn(&'static str)) {
        static STOP_T: AtomicBool = AtomicBool::new(false);
        let name = format!("\\\\.\\pipe\\SakaduTest2-{}", std::process::id());
        let mut v = Volume::new('C');
        v.upsert(100, 5, "Users", true);
        let shared = Arc::new(Shared::new(vec![v], true));
        let limits = Limits { read: std::time::Duration::from_millis(300), write: std::time::Duration::from_millis(300) };
        let server = {
            let name = name.clone();
            std::thread::spawn(move || serve_on(&name, shared, &STOP_T, limits))
        };
        let h = HSTRING::from(name.as_str());
        let open = || {
            for _ in 0..100 {
                if let Ok(p) = unsafe { CreateFileW(&h, CLIENT_PIPE_ACCESS, FILE_SHARE_NONE, None, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) } {
                    return PipeHandle(p);
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("no pipe");
        };
        // 1. 붙고서 아무것도 보내지 않는 앱
        step("1. open the silent client");
        let silent = open();
        let t = std::time::Instant::now();
        step("1. ask while the silent client holds the pipe");
        let resp = transact(&name, b"S", false).expect("served after the silent one");
        assert!(resp.starts_with("OK\t"), "{resp}");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "waited {:?}", t.elapsed());
        drop(silent);
        // 2. 요청은 보내고 답을 읽어 가지 않는 앱
        step("2. open the deaf client");
        let deaf = open();
        let mode = PIPE_READMODE_MESSAGE;
        unsafe { SetNamedPipeHandleState(deaf.0, Some(&mode), None, None) }.unwrap();
        unsafe { WriteFile(deaf.0, Some(b"S"), None, None) }.unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let t = std::time::Instant::now();
        step("2. ask while the deaf client holds the pipe");
        let resp = transact(&name, b"S", false).expect("served after the deaf one");
        assert!(resp.starts_with("OK\t"), "{resp}");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "waited {:?}", t.elapsed());
        drop(deaf);
        // 3. 멈춤: 연결을 기다리던 일꾼이 곧 끝난다
        let t = std::time::Instant::now();
        step("3. wait for the stopped server to end");
        STOP_T.store(true, Ordering::SeqCst);
        server.join().unwrap();
        assert!(t.elapsed() < std::time::Duration::from_secs(1), "stopped after {:?}", t.elapsed());
    }

    /// 한 번에 묻는 검색어 수에는 상한이 있다
    #[test]
    fn a_batch_has_a_limit() {
        let shared = Shared::new(vec![Volume::new('C')], true);
        let ok = vec!["a"; MAX_BATCH].join("\u{1F}");
        assert!(handle_request(&shared, &format!("M\t10\t{ok}"), Asker::Everyone).starts_with(&format!("OK\t{MAX_BATCH}\n")));
        let too_many = vec!["a"; MAX_BATCH + 1].join("\u{1F}");
        assert!(handle_request(&shared, &format!("M\t10\t{too_many}"), Asker::Everyone).starts_with("ERR"));
    }

    #[test]
    fn handles_requests() {
        let mut v = Volume::new('C');
        v.upsert(100, 5, "Users", true);
        v.upsert(101, 100, "보고서.docx", false);
        let shared = Shared::new(vec![v], true);
        let resp = handle_request(&shared, "Q\t10\t보고서", Asker::Everyone);
        let mut lines = resp.lines();
        let head: Vec<&str> = lines.next().unwrap().split('\t').collect();
        assert_eq!((head[0], head[1], head[3], head[4]), ("OK", "1", "1", ""));
        assert_eq!(lines.next(), Some("F\tC:\\Users\\보고서.docx"));
        assert!(handle_request(&shared, "S", Asker::Everyone).starts_with("OK\t1\t2\t"));
        assert!(handle_request(&shared, "nope", Asker::Everyone).starts_with("ERR"));
        // 준비 중이거나 읽지 못한 드라이브가 있으면 머리줄로 알린다 ("결과 없음"과 구분)
        shared.ready.store(false, Ordering::SeqCst);
        shared.mark_failed('D');
        let head = handle_request(&shared, "Q\t10\t없는이름", Asker::Everyone);
        assert!(head.starts_with("OK\t0\t") && head.lines().next().unwrap().ends_with("\t0\tD"), "{head}");
    }

    /// 감시가 끊긴 드라이브는 다시 만들 때까지 검색에서 빠지고 실패로 알린다 (오래된 목록·권한으로 답하지 않게)
    #[test]
    fn suspended_drive_is_left_out_until_rebuilt() {
        let make = |letter: char| {
            let mut v = Volume::new(letter);
            v.upsert(100, 5, "보고서.docx", false);
            v
        };
        let shared = Shared::new(vec![make('C'), make('D')], true);
        let total = |s: &Shared| handle_request(s, "Q\t10\t보고서", Asker::Everyone).split('\t').nth(1).unwrap().to_string();
        assert_eq!(total(&shared), "2");
        suspend(&shared, 'D');
        let head = handle_request(&shared, "Q\t10\t보고서", Asker::Everyone);
        assert!(head.starts_with("OK\t1\t") && head.lines().next().unwrap().ends_with("\tD"), "{head}");
        resume(&shared, make('D'));
        assert_eq!(total(&shared), "2");
        assert!(shared.failed.read().unwrap().is_empty());
    }

    /// 여러 검색어를 한 번에: 검색어마다 하나씩 물은 것과 같은 결과가 같은 순서로
    #[test]
    fn batch_matches_single_queries() {
        let mut v = Volume::new('C');
        v.upsert(100, 5, "업무", true);
        v.upsert(101, 100, "견적서_0420.xlsx", false);
        v.upsert(102, 100, "계약서_0420.pdf", false);
        v.upsert(103, 100, "견적서_0507.xlsx", false);
        let shared = Shared::new(vec![v], true);
        let qs = ["견적서", "없는이름", "0420"];
        let batch = parse_batch(&handle_request(&shared, &format!("M\t10\t{}", qs.join("\u{1F}")), Asker::Everyone)).unwrap();
        assert_eq!(batch.len(), 3);
        for (q, b) in qs.iter().zip(&batch) {
            let one = handle_request(&shared, &format!("Q\t10\t{q}"), Asker::Everyone);
            let hits: Vec<(bool, String)> = one.lines().skip(1).filter_map(parse_hit).collect();
            assert_eq!(b.hits, hits, "{q}");
            assert_eq!(b.total, one.split('\t').nth(1).unwrap().parse::<usize>().unwrap());
            assert!(b.ready && b.failed.is_empty());
        }
        // 예전 서비스는 "M"을 모른다 → 오류로 받아 하나씩 묻게 된다
        assert!(parse_batch("ERR\tunknown request\n").is_err());
    }

    /// 이 PC의 설치 상태와 실제 응답이 맞는지 (설치 여부는 PC마다 달라 무시 테스트)
    #[test]
    #[ignore]
    fn installed_matches_pipe() {
        assert_eq!(is_installed(), status().is_ok());
    }
}
