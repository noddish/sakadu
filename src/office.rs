//! 훑어보기의 Office 문서(Word·PowerPoint·Excel): 실행 파일 옆의 도우미 sakadu-office.exe(office/ 폴더)를 띄워 두고
//! 쪽마다의 크기와 쪽 그림을 받는다. 그 뒤는 PDF와 같이 쪽을 늘어놓고 보이는 쪽만 그린다 (preview.rs).
//! 엑셀 시트는 도우미가 쓰인 범위를 쪽 크기로 잘라 그린다 (그림·차트·도형은 빼고).
//!
//! 도우미는 한 번 띄우면 일이 없어도 IDLE 동안 살려 둔다: 처음 그릴 때 시스템 글꼴을 읽느라 1–2초가 걸리고,
//! 그 뒤로는 쪽 하나가 수십 ms다. 그 사이 DOC_IDLE 동안 문서 일이 없으면 읽어 둔 문서만 놓게 한다 (글꼴은 쥔 채로). 도우미가 없으면(직접 빌드했거나 지웠으면) 쓰지 않고 미리 보기 처리기·셸 썸네일로 본다.
//! 도우미와는 표준 입출력으로 한 줄씩 주고받는다 (형식은 office/src/main.rs).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// 도우미가 읽는 형식 (Office Open XML 문서·서식·매크로 문서. 매크로는 읽기만 하고 돌리지 않는다)
const EXTS: &[&str] = &["docx", "docm", "dotx", "dotm", "pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "xlsx", "xlsm", "xltx", "xltm"];
/// 슬라이드 문서 (훑어보기 머리에 'N장'으로 적는다)
const SLIDE_EXTS: &[&str] = &["pptx", "pptm", "ppsx", "ppsm", "potx", "potm"];
/// 엑셀 통합 문서 (쪽은 도우미가 나눈 것이라 머리에 쪽 수를 적지 않는다)
const SHEET_EXTS: &[&str] = &["xlsx", "xlsm", "xltx", "xltm"];
/// 도우미가 요청 하나를 처리하는 상한 (도우미가 그 요청을 받은 때부터). 넘으면 도우미를 끝내고 실패로 친다 (아주 큰 문서 등)
const TIMEOUT: Duration = Duration::from_secs(20);
/// 부른 쪽이 기다리는 상한 (앞 요청들 뒤에 줄 선 시간까지). 넘어도 도우미는 끝내지 않는다
const WAIT_MAX: Duration = Duration::from_secs(60);
/// 이만큼 일이 없으면 도우미를 끝낸다 (메모리를 돌려준다. 다시 띄우면 글꼴을 다시 읽는다)
const IDLE: Duration = Duration::from_secs(30 * 60);
/// 이만큼 문서 일이 없으면 도우미가 읽어 둔 문서를 놓게 한다 (수백 MB일 수 있다. 글꼴은 쥐고 있어 다음 문서도 바로 그린다)
const DOC_IDLE: Duration = Duration::from_secs(300);
/// 이보다 큰 파일은 도우미에 맡기지 않는다 (읽는 데 오래 걸리고 메모리를 많이 쓴다)
const SIZE_MAX: u64 = 100 << 20;
/// 엑셀은 압축된 xlsx가 작아도 풀면 크다. 도우미가 큰 시트의 앞부분만 읽어(office/src/trim.rs) 숫자 위주 27MB는 0.3초지만,
/// 글자 위주면 공유 문자열을 다 읽느라 29MB에 3초 남짓이다: 이보다 크면 미리 보기 처리기로
const SHEET_SIZE_MAX: u64 = 20 << 20;
/// 받는 그림의 긴 변 상한 (도우미와 같다)
const MAX_PX: u32 = 8192;

pub fn is_office_ext(ext: &str) -> bool {
    EXTS.contains(&ext)
}

pub fn is_slide_ext(ext: &str) -> bool {
    SLIDE_EXTS.contains(&ext)
}

pub fn is_sheet_ext(ext: &str) -> bool {
    SHEET_EXTS.contains(&ext)
}

/// 훑어보기에서 이 파일을 도우미에 맡길지: 도우미가 있고, 읽는 형식이고, 너무 크지 않다
pub fn handles(ext: &str, size: u64) -> bool {
    is_office_ext(ext) && available() && size <= if is_sheet_ext(ext) { SHEET_SIZE_MAX } else { SIZE_MAX }
}

/// Office 문서의 겉모양인지: zip(Office Open XML) 또는 OLE 복합 파일(암호를 건 문서)로 시작한다
pub fn looks_like_office(path: &str) -> bool {
    use std::io::Read;
    let mut head = [0u8; 8];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head[..n].starts_with(b"PK\x03\x04") || head[..n].starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])
}

/// 실행 파일 옆의 도우미
fn helper() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = std::env::current_exe().ok()?.with_file_name(HELPER_NAME);
        p.is_file().then_some(p)
    })
    .as_ref()
}

pub const HELPER_NAME: &str = "sakadu-office.exe";

/// 도우미가 있어 Office 문서를 직접 그릴 수 있는지
pub fn available() -> bool {
    helper().is_some()
}

/// 도우미를 미리 띄워 둔다 (기다리지 않는다). 떠 있으면 아무 일도 하지 않는다
pub fn warm_up() {
    if helper().is_some() {
        let _ = jobs().lock().unwrap_or_else(|e| e.into_inner()).send(Job::Warm);
    }
}

/// 도우미가 읽은 문서
pub struct Info {
    /// 쪽(슬라이드)마다 가로×세로 (DIP)
    pub sizes: Vec<(f32, f32)>,
    /// 도우미가 그리지 않는 그림·차트·도형이 있다 (엑셀)
    pub drawings: bool,
}

/// 문서를 읽어 쪽 크기를 받는다. 읽지 못하면 None
pub fn pages(path: &str) -> Option<Info> {
    ask(|tx| Job::Info(path.to_string(), tx)).flatten()
}

/// 한 쪽(0부터)을 긴 변 px로 그린 그림 (가로, 세로, BGRA)
pub fn page_image(path: &str, px: u32, page: u32) -> Option<(u32, u32, Vec<u8>)> {
    ask(|tx| Job::Page(path.to_string(), page, px.min(MAX_PX), tx)).flatten()
}

enum Job {
    /// 도우미만 띄운다
    Warm,
    Info(String, Sender<Option<Info>>),
    Page(String, u32, u32, Sender<Option<(u32, u32, Vec<u8>)>>),
}

/// 도우미를 다루는 스레드에 일을 맡기고 기다린다. 요청이 오래 걸리면 지킴이(watchdog)가 도우미를 끝내 실패로 돌아온다.
/// 줄 서서 기다린 시간은 그 요청의 상한에 치지 않는다 (줄 선 요청이 앞 요청을 처리 중인 도우미를 끝내지 않게)
fn ask<T>(job: impl FnOnce(Sender<T>) -> Job) -> Option<T> {
    helper()?;
    let (tx, rx) = channel();
    jobs().lock().unwrap_or_else(|e| e.into_inner()).send(job(tx)).ok()?;
    rx.recv_timeout(WAIT_MAX).ok()
}

/// 도우미를 다루는 스레드에 일을 넘기는 곳 (처음 쓸 때 스레드와 지킴이를 띄운다)
fn jobs() -> &'static Mutex<Sender<Job>> {
    static JOBS: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    JOBS.get_or_init(|| {
        let (tx, rx) = channel();
        let (watch_tx, watch_rx) = channel();
        std::thread::spawn(move || watchdog(watch_rx));
        std::thread::spawn(move || host_thread(rx, watch_tx));
        Mutex::new(tx)
    })
}

/// 도우미가 요청 하나에 TIMEOUT을 넘기면 끝낸다. `Some(때)`는 그때 요청을 넘겼다, `None`은 답을 받았다.
/// 일이 없으면 받기만 기다린다 (깨어나지 않는다)
fn watchdog(rx: Receiver<Option<std::time::Instant>>) {
    let mut deadline: Option<std::time::Instant> = None;
    loop {
        let msg = match deadline {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(d) => rx.recv_timeout(d.saturating_duration_since(std::time::Instant::now())),
        };
        match msg {
            Ok(started) => deadline = started.map(|t| t + TIMEOUT),
            Err(RecvTimeoutError::Timeout) => {
                crate::diag::log(|| "office: helper took too long, ending it".to_string());
                kill_running();
                deadline = None;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// 지금 떠 있는 도우미의 프로세스 번호 (0이면 없다). 오래 걸리는 요청을 다른 스레드에서 끝낼 때 쓴다
static RUNNING: AtomicU32 = AtomicU32::new(0);

fn kill_running() {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    let pid = RUNNING.load(Ordering::SeqCst);
    if pid == 0 {
        return;
    }
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = windows::Win32::Foundation::CloseHandle(h);
        }
    }
}

/// 쉬는 도우미에 다음으로 할 일과 그때까지 남은 시간: 문서를 아직 쥐고 있으면 마지막 문서 일에서 DOC_IDLE 뒤에 놓게 하고,
/// 놓은 뒤에는 마지막 일(미리 띄우기 포함)에서 IDLE 뒤에 끝낸다
fn idle_step(holds_doc: bool, since_doc: Duration, since_any: Duration) -> (Idle, Duration) {
    if holds_doc { (Idle::DropDoc, DOC_IDLE.saturating_sub(since_doc)) } else { (Idle::End, IDLE.saturating_sub(since_any)) }
}

#[derive(Debug, PartialEq)]
enum Idle {
    DropDoc,
    End,
}

/// 도우미를 띄우고 일을 차례로 넘긴다. DOC_IDLE 동안 문서 일이 없으면 읽어 둔 문서를 놓게 하고, IDLE 동안 일이 없으면 도우미를 끝낸다
fn host_thread(rx: Receiver<Job>, watch: Sender<Option<std::time::Instant>>) {
    let mut host: Option<Host> = None;
    // 도우미가 문서를 쥐고 있을 수 있다 (마지막 문서 일 뒤로 놓으라고 하지 않았다)
    let mut holds_doc = false;
    let (mut last_doc, mut last_any) = (std::time::Instant::now(), std::time::Instant::now());
    loop {
        let received = if host.is_some() {
            let (step, wait) = idle_step(holds_doc, last_doc.elapsed(), last_any.elapsed());
            rx.recv_timeout(wait).map_err(|e| (e, step))
        } else {
            // 도우미가 없으면 받기만 기다린다 (깨어나지 않는다)
            rx.recv().map_err(|_| (RecvTimeoutError::Disconnected, Idle::End))
        };
        let job = match received {
            Ok(job) => job,
            Err((RecvTimeoutError::Timeout, Idle::DropDoc)) => {
                holds_doc = false;
                let _ = watch.send(Some(std::time::Instant::now()));
                let ok = host.as_mut().is_some_and(|h| h.exchange("drop").is_ok());
                let _ = watch.send(None);
                crate::diag::log(|| format!("office: helper asked to let its document go ({})", if ok { "ok" } else { "gone" }));
                if !ok {
                    host = None;
                }
                continue;
            }
            Err((RecvTimeoutError::Timeout, Idle::End)) => {
                crate::diag::log(|| "office: helper idle, ending it".to_string());
                host = None;
                continue;
            }
            Err((RecvTimeoutError::Disconnected, _)) => return,
        };
        if host.is_none() {
            host = Host::start();
            last_doc = std::time::Instant::now();
        }
        last_any = std::time::Instant::now();
        // 미리 띄우기는 문서 일이 아니다: 문서를 놓을 때를 미루지 않는다
        let doc_job = !matches!(job, Job::Warm);
        if doc_job {
            holds_doc = true;
        }
        let Some(h) = host.as_mut() else {
            // 띄우지 못했다: 기다리는 쪽에는 실패로 (보낸 쪽이 버려져 끊긴다)
            continue;
        };
        let t = std::time::Instant::now();
        // 상한은 도우미에 넘기는 지금부터 (앞에서 줄 선 시간은 빼고)
        let _ = watch.send(Some(t));
        let ok = match job {
            Job::Warm => true,
            Job::Info(path, tx) => {
                let r = h.info(&path);
                let ok = r.is_ok();
                crate::diag::log(|| format!("office: info {:?} in {:?}", r.as_ref().map(|r| r.as_ref().map(|i| (i.sizes.len(), i.drawings))), t.elapsed()));
                let _ = tx.send(r.ok().flatten());
                ok
            }
            Job::Page(path, page, px, tx) => {
                let r = h.page(&path, page, px);
                let ok = r.is_ok();
                crate::diag::log(|| format!("office: page {page} at {px}px {} in {:?}", if matches!(r, Ok(Some(_))) { "drawn" } else { "failed" }, t.elapsed()));
                let _ = tx.send(r.ok().flatten());
                ok
            }
        };
        let _ = watch.send(None);
        if doc_job {
            last_doc = std::time::Instant::now();
        }
        // 주고받기가 끊겼으면(도우미가 죽었거나 끝냈다) 다음 일에 새로 띄운다
        if !ok {
            host = None;
            holds_doc = false;
        }
    }
}

/// 떠 있는 도우미 하나
struct Host {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    /// 사카두가 끝나면(핸들이 닫히면) 도우미도 끝난다
    _job: Option<crate::thumbs::KillJob>,
}

impl Host {
    fn start() -> Option<Host> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        let t = std::time::Instant::now();
        let mut child = Command::new(helper()?)
            .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let job = crate::thumbs::KillJob::around(&child);
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        RUNNING.store(child.id(), Ordering::SeqCst);
        crate::diag::log(|| format!("office: helper started in {:?}", t.elapsed()));
        Some(Host { child, stdin, stdout: BufReader::new(stdout), _job: job })
    }

    /// 한 줄 보내고 한 줄 받는다
    fn exchange(&mut self, request: &str) -> std::io::Result<String> {
        writeln!(self.stdin, "{request}")?;
        self.stdin.flush()?;
        let mut line = String::new();
        if self.stdout.read_line(&mut line)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line.trim_end_matches(['\r', '\n']).to_string())
    }

    /// Ok(None)은 도우미가 그 문서를 읽지 못했다는 답, Err는 주고받기가 끊긴 것
    fn info(&mut self, path: &str) -> std::io::Result<Option<Info>> {
        let line = self.exchange(&format!("info\t{path}"))?;
        Ok(parse_info(&line))
    }

    fn page(&mut self, path: &str, page: u32, px: u32) -> std::io::Result<Option<(u32, u32, Vec<u8>)>> {
        let line = self.exchange(&format!("page\t{path}\t{page}\t{px}"))?;
        let Some((w, h)) = line.strip_prefix("img\t").and_then(parse_img_head) else { return Ok(None) };
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        self.stdout.read_exact(&mut pixels)?;
        Ok(Some((w, h, pixels)))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        RUNNING.store(0, Ordering::SeqCst);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `ok<TAB>쪽 크기들[<TAB>표시…]`. 모르는 표시는 넘긴다 (도우미가 새 표시를 더해도 읽게)
fn parse_info(line: &str) -> Option<Info> {
    let mut f = line.strip_prefix("ok\t")?.split('\t');
    let sizes = parse_sizes(f.next()?);
    let drawings = f.any(|flag| flag == "drawings");
    (!sizes.is_empty()).then_some(Info { sizes, drawings })
}

/// `가로 세로;가로 세로;…` (DIP). 숫자가 아니거나 0 이하인 것이 하나라도 있으면 빈 목록 (쪽 번호가 어긋나지 않게)
fn parse_sizes(s: &str) -> Vec<(f32, f32)> {
    let sizes: Option<Vec<(f32, f32)>> = s
        .split(';')
        .map(|p| {
            let (w, h) = p.split_once(' ')?;
            let (w, h): (f32, f32) = (w.parse().ok()?, h.parse().ok()?);
            (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some((w, h))
        })
        .collect();
    sizes.unwrap_or_default()
}

/// `가로<TAB>세로`: 0이거나 상한을 넘으면 None (그만큼 읽지 않는다)
fn parse_img_head(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once('\t')?;
    let (w, h): (u32, u32) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0 && h > 0 && w <= MAX_PX && h <= MAX_PX).then_some((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_page_sizes_all_or_nothing() {
        assert_eq!(parse_sizes("793.7 1122.5;1280 720"), vec![(793.7, 1122.5), (1280.0, 720.0)]);
        assert!(parse_sizes("793 1122;0 720").is_empty());
        assert!(parse_sizes("793 1122;abc").is_empty());
        assert!(parse_sizes("").is_empty());
    }

    #[test]
    fn reads_the_drawings_flag() {
        let i = parse_info("ok\t1032 900;1032 400\tdrawings").unwrap();
        assert_eq!((i.sizes.len(), i.drawings), (2, true));
        let i = parse_info("ok\t800 600").unwrap();
        assert_eq!((i.sizes.len(), i.drawings), (1, false));
        assert!(parse_info("ok\t800 600\tsomething-new").is_some_and(|i| !i.drawings));
        assert!(parse_info("err\tbad").is_none());
        assert!(parse_info("ok\t").is_none());
    }

    #[test]
    fn idle_helper_lets_the_document_go_first_then_ends() {
        let s = Duration::from_secs;
        // 문서를 쥐고 있으면 마지막 문서 일에서 DOC_IDLE 뒤에 놓는다 (그 사이의 미리 띄우기는 미루지 않는다)
        assert_eq!(idle_step(true, s(100), s(0)), (Idle::DropDoc, DOC_IDLE - s(100)));
        assert_eq!(idle_step(true, DOC_IDLE + s(5), s(0)), (Idle::DropDoc, Duration::ZERO));
        // 놓은 뒤에는 마지막 일에서 IDLE 뒤에 끝낸다
        assert_eq!(idle_step(false, s(9999), DOC_IDLE), (Idle::End, IDLE - DOC_IDLE));
        assert_eq!(idle_step(false, s(9999), IDLE + s(1)), (Idle::End, Duration::ZERO));
    }

    #[test]
    fn image_head_is_bounded() {
        assert_eq!(parse_img_head("800\t600"), Some((800, 600)));
        assert_eq!(parse_img_head("0\t600"), None);
        assert_eq!(parse_img_head("9000\t600"), None);
        assert_eq!(parse_img_head("800"), None);
    }

    #[test]
    fn tells_office_containers_from_other_files() {
        let d = std::env::temp_dir().join(format!("sakadu-office-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let p = d.join(name);
            std::fs::write(&p, bytes).unwrap();
            p.to_string_lossy().into_owned()
        };
        assert!(looks_like_office(&write("문서.docx", b"PK\x03\x04rest")));
        assert!(looks_like_office(&write("암호.docx", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0])));
        assert!(!looks_like_office(&write("가짜.docx", "워드 문서가 아닌 글".as_bytes())));
        assert!(!looks_like_office(&write("빈.docx", b"")));
        assert!(!looks_like_office(&d.join("없는.docx").to_string_lossy()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn knows_office_documents() {
        assert!(is_office_ext("docx") && is_office_ext("pptx") && is_office_ext("potm") && is_office_ext("xlsx"));
        assert!(!is_office_ext("xls") && !is_office_ext("xlsb") && !is_office_ext("doc") && !is_office_ext("pdf"));
        assert!(is_slide_ext("ppsx") && !is_slide_ext("docx"));
        assert!(is_sheet_ext("xlsm") && !is_sheet_ext("docx"));
    }
}
