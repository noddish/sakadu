//! 새 버전 확인·받기·바꿔 넣기 (Windows). 버전·주소·검사값의 규칙과 화면의 말은 공용 코드 `sakadu::update`에 있다.
//!
//! 차례: check(최신 릴리스 확인) → fetch(압축 파일을 받아 검사값과 견주고 임시 폴더에 풀기) → install(지금 실행 중인 파일을
//! 비켜 두고 새것을 넣기) → restart(새것을 띄우고 이쪽은 끝낸다. 새것은 이쪽이 끝나기를 기다렸다가 시작한다).
//!
//! - 요청은 Windows에 든 WinHTTP로 한다 (시스템 프록시와 인증서를 그대로 쓴다). 모두 뒤 스레드에서 부른다
//! - 압축은 Windows에 든 tar.exe로 푼다 (Windows 10 1803부터 있고 zip도 푼다)
//! - 인터넷에서 받은 파일이라는 표시(Mark of the Web)는 브라우저가 붙이는 것이라 여기서 받은 파일에는 없다
//! - 검색 서비스(Program Files)는 관리자 승인이 필요해 바꾸지 않는다: 설정에서 다시 설치하면 바뀐다

use crate::defaultfm;
use sakadu::diag;
use sakadu::update::{self, Platform, Prefs, Trouble, Version};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::core::{HSTRING, PCWSTR};

/// 새로 띄운 쪽에 "이 번호의 프로세스가 끝나면 시작하라"고 알리는 실행 옵션 (--after-update=번호)
const AFTER: &str = "--after-update=";

/// 받을 수 있는 새 버전
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub version: Version,
    /// 압축 파일의 SHA-256 (소문자 16진수)
    sum: String,
}

// ---------- 인터넷 ----------

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Handle, String> {
        if h.is_null() { Err(windows::core::Error::from_thread().to_string()) } else { Ok(Handle(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// 받은 응답. 핸들은 안쪽부터 닫힌다 (필드 차례)
struct Response {
    request: Handle,
    _connect: Handle,
    _session: Handle,
}

/// "https://호스트/길"이나 시험용 "http://127.0.0.1:포트/길"을 (암호화, 호스트, 포트, 길)로
fn split_url(url: &str) -> Option<(bool, &str, u16, &str)> {
    let (secure, rest) = match url.strip_prefix("https://") {
        Some(r) => (true, r),
        None => (false, url.strip_prefix("http://127.0.0.1:").map(|_| &url["http://".len()..])?),
    };
    let (host, path) = rest.split_at(rest.find('/')?);
    match host.split_once(':') {
        Some((h, port)) => Some((secure, h, port.parse().ok()?, path)),
        None => Some((secure, host, 443, path)),
    }
}

impl Response {
    /// follow가 false면 다른 주소로 넘기는 응답을 따라가지 않고 그대로 돌려준다
    fn open(verb: &str, url: &str, follow: bool) -> Result<Response, String> {
        let (secure, host, port, path) = split_url(url).ok_or("bad url")?;
        let err = |e: windows::core::Error| e.to_string();
        unsafe {
            let session = Handle::new(WinHttpOpen(&HSTRING::from(update::user_agent()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
            // 이름 찾기·연결·보내기·받기 (받기는 조각마다)
            WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000).map_err(err)?;
            let connect = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
            let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let request = Handle::new(WinHttpOpenRequest(connect.0, &HSTRING::from(verb), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
            // 따라가더라도 https에서 http로는 가지 않는다
            let policy = if follow { WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP } else { WINHTTP_OPTION_REDIRECT_POLICY_NEVER };
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&policy.to_ne_bytes())).map_err(err)?;
            // 쿠키를 주고받지 않는다
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&WINHTTP_DISABLE_COOKIES.to_ne_bytes())).map_err(err)?;
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(err)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(err)?;
            Ok(Response { request, _connect: connect, _session: session })
        }
    }

    fn header(&self, which: u32) -> Option<String> {
        let mut len = 0u32;
        unsafe {
            let _ = WinHttpQueryHeaders(self.request.0, which, PCWSTR::null(), None, &mut len, std::ptr::null_mut());
            if len == 0 {
                return None;
            }
            let mut buf = vec![0u16; len as usize / 2 + 1];
            len = (buf.len() * 2) as u32;
            WinHttpQueryHeaders(self.request.0, which, PCWSTR::null(), Some(buf.as_mut_ptr().cast()), &mut len, std::ptr::null_mut()).ok()?;
            Some(sakadu::util::from_wide(&buf))
        }
    }

    fn status(&self) -> u32 {
        self.header(WINHTTP_QUERY_STATUS_CODE).and_then(|s| s.trim().parse().ok()).unwrap_or(0)
    }

    /// 본문을 모두 받는다. 상한을 넘거나, 알려 준 길이보다 덜 받고 끊기면 실패다. step: (받은 양, 전체. 모르면 0)
    fn body(&self, max: u64, mut step: impl FnMut(u64, u64)) -> Result<Vec<u8>, String> {
        let total: u64 = self.header(WINHTTP_QUERY_CONTENT_LENGTH).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        if total > max {
            return Err(format!("too big: {total}"));
        }
        let mut out: Vec<u8> = Vec::with_capacity(total as usize);
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0u32;
            unsafe { WinHttpReadData(self.request.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut n) }.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&chunk[..n as usize]);
            if out.len() as u64 > max {
                return Err("too big".into());
            }
            step(out.len() as u64, total);
        }
        if total > 0 && out.len() as u64 != total {
            return Err(format!("cut off: {} of {total}", out.len()));
        }
        Ok(out)
    }
}

/// 지금보다 새 버전이 있으면 그것, 지금 것이 최신이면 None. 묻지 못했거나 Windows용 파일이 없는 릴리스면 까닭
pub fn check() -> Result<Option<Offer>, String> {
    let found = look();
    diag::log(|| format!("update check -> {found:?}"));
    found
}

fn look() -> Result<Option<Offer>, String> {
    // 최신 릴리스 주소는 그 릴리스의 주소로 넘겨준다. 넘겨주는 곳만 읽고 화면(HTML)은 받지 않는다
    let r = Response::open("HEAD", &update::latest_url(), false)?;
    let to = r.header(WINHTTP_QUERY_LOCATION).ok_or_else(|| format!("no redirect: {}", r.status()))?;
    let version = update::version_in_url(&to).ok_or_else(|| format!("no version in {to}"))?;
    if !version.is_newer() {
        return Ok(None);
    }
    let r = Response::open("GET", &Platform::Windows.sum_url(version), true)?;
    if r.status() != 200 {
        return Err(format!("no checksum for {version}: {}", r.status()));
    }
    let text = String::from_utf8_lossy(&r.body(4096, |_, _| ())?).into_owned();
    let sum = update::sum_in(&text, &Platform::Windows.zip_name(version)).ok_or_else(|| format!("bad checksum file for {version}"))?;
    Ok(Some(Offer { version, sum }))
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.is_ok().then(|| update::hex(&out))
}

/// 새 버전을 받아 임시 폴더에 풀고 그 폴더를 돌려준다. 다 쓴 뒤 지우는 것은 부른 쪽이 한다 (discard). step: 받은 정도 0~100
pub fn fetch(offer: &Offer, mut step: impl FnMut(u8)) -> Result<PathBuf, Trouble> {
    let mut last = 0;
    let got = Response::open("GET", &Platform::Windows.zip_url(offer.version), true)
        .and_then(|r| if r.status() == 200 { Ok(r) } else { Err(format!("status {}", r.status())) })
        .and_then(|r| {
            r.body(update::MAX_ZIP, |got, total| {
                let p = update::percent(got, total);
                if p != last {
                    last = p;
                    step(p);
                }
            })
        });
    let zip = got.map_err(|e| {
        diag::log(|| format!("update download failed: {e}"));
        Trouble::Network
    })?;
    if sha256(&zip).as_deref() != Some(offer.sum.as_str()) {
        diag::log(|| "update download: checksum differs".to_string());
        return Err(Trouble::Broken);
    }
    let dir = std::env::temp_dir().join(format!("sakadu-update-{}-{}", std::process::id(), update::now()));
    let r = unpack(&zip, &dir);
    if let Err(e) = r {
        diag::log(|| format!("update unpack failed: {e}"));
        discard(&dir);
        return Err(Trouble::Broken);
    }
    Ok(dir)
}

/// 압축을 새 폴더 dir에 푼다. 이미 있는 폴더에는 풀지 않는다
fn unpack(zip: &[u8], dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let io = |e: std::io::Error| e.to_string();
    std::fs::create_dir(dir).map_err(io)?;
    // 한글 사용자 이름이 든 경로를 tar에 넘기지 않게, 그 폴더에서 이름만으로 푼다
    std::fs::write(dir.join("update.zip"), zip).map_err(io)?;
    let mut sys = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut sys)) } as usize;
    let tar = PathBuf::from(sakadu::util::from_wide(&sys[..n.min(sys.len())])).join("tar.exe");
    let out = std::process::Command::new(tar).args(["-xf", "update.zip"]).current_dir(dir).creation_flags(CREATE_NO_WINDOW).output().map_err(io)?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let _ = std::fs::remove_file(dir.join("update.zip"));
    let head = std::fs::read(dir.join("sakadu.exe")).map_err(io)?;
    if head.starts_with(b"MZ") { Ok(()) } else { Err("sakadu.exe is not a program".into()) }
}

/// fetch가 만든 임시 폴더를 지운다
pub fn discard(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

// ---------- 바꿔 넣기 ----------

/// 받은 것(dir)을 지금 실행 중인 파일 자리에 넣고 다시 띄울 파일을 돌려준다.
/// 설치 사본(로그인할 때·폴더를 열 때 실행된 것)으로 떠 있으면 사용자가 내려받아 둔 원래 파일도 함께 바꾼다.
/// 반대로 원래 파일로 떠 있을 때의 설치 사본은, 새로 뜬 쪽이 시작하면서 스스로 맞춘다 (defaultfm::sync_install_copy)
pub fn install(dir: &Path) -> Result<PathBuf, Trouble> {
    let me = std::env::current_exe().map_err(|_| Trouble::NoWrite)?;
    let home = defaultfm::is_install_copy(&me).then(|| Prefs::load().home).flatten().map(PathBuf::from);
    // 그 자리의 파일이 지금 이 버전과 같을 때만 (사용자가 다른 버전을 둔 것이면 건드리지 않는다). 이쪽을 바꾸기 전에 견준다
    let home = home.filter(|h| defaultfm::same_build(h, &me));
    install_both(dir, &me, home.as_deref())?;
    Ok(me)
}

/// 원래 파일(home)을 먼저 바꾼다. 바꾸지 못하면 이쪽(me)도 그대로 두고 실패로 알린다: 이쪽만 바꾸면 예전 원래 파일을
/// 다시 실행할 때 설치 사본이 말없이 예전 버전으로 돌아간다. 원래 파일만 바뀐 것은 괜찮다 (그것을 실행하면 사본이 따라온다)
fn install_both(dir: &Path, me: &Path, home: Option<&Path>) -> Result<(), Trouble> {
    if let Some(h) = home {
        let r = install_at(dir, h);
        diag::log(|| format!("update original at {} -> {r:?}", h.display()));
        r?;
    }
    install_at(dir, me)
}

fn install_at(dir: &Path, exe: &Path) -> Result<(), Trouble> {
    defaultfm::put(&dir.join("sakadu.exe"), exe).map_err(|e| {
        diag::log(|| format!("update install failed: {e}"));
        Trouble::NoWrite
    })?;
    // Office 도우미와 그 고지문. 실패해도 본체는 바꾼 채로 둔다 (도우미가 없거나 예전 것이어도 훑어보기는 된다)
    let (helper, notices) = (crate::office::HELPER_NAME, "sakadu-office-notices.txt");
    if dir.join(helper).is_file() {
        let r = defaultfm::put(&dir.join(helper), &exe.with_file_name(helper));
        diag::log(|| format!("update helper -> {r:?}"));
    }
    if dir.join(notices).is_file() && exe.with_file_name(notices).is_file() {
        let _ = std::fs::copy(dir.join(notices), exe.with_file_name(notices));
    }
    Ok(())
}

/// 새 버전을 띄운다. 그쪽은 이 프로세스가 끝나기를 기다렸다가 창을 만든다 (wait_for_old)
pub fn restart(exe: &Path) -> bool {
    let child = std::process::Command::new(exe).arg(format!("{AFTER}{}", std::process::id())).env_remove(PRESS).spawn();
    diag::log(|| format!("restart {} -> {:?}", exe.display(), child.as_ref().map(|c| c.id())));
    match child {
        Ok(c) => {
            // 새 창이 앞으로 나올 수 있게 이쪽의 권한을 넘긴다
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(c.id()) };
            true
        }
        Err(_) => false,
    }
}

/// 업데이트하고 새로 뜬 것이면 예전 프로세스가 끝나기를 기다리고, 비켜 둔 예전 파일을 지운다
pub fn wait_for_old(args: &[String]) {
    let Some(pid) = args.iter().find_map(|a| a.strip_prefix(AFTER)).and_then(|p| p.parse::<u32>().ok()) else { return };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // 이미 끝났으면 열리지 않는다
    if let Ok(h) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        let h = sakadu::win::OwnedHandle(h);
        let r = unsafe { WaitForSingleObject(h.0, 30_000) };
        diag::log(|| format!("after update: old process {pid} -> {r:?}"));
    }
    let Ok(me) = std::env::current_exe() else { return };
    let _ = std::fs::remove_file(me.with_extension("old.exe"));
    let _ = std::fs::remove_file(me.with_file_name(crate::office::HELPER_NAME).with_extension("old.exe"));
}

/// 사용자가 직접 실행한 파일의 자리를 적어 둔다 (install이 설치 사본과 함께 바꾼다)
pub fn remember_home() {
    let Ok(me) = std::env::current_exe() else { return };
    if defaultfm::is_install_copy(&me) {
        return;
    }
    // 설정 파일은 글자로 적는다: 글자로 옮길 수 없는 이름이면 적지 않는다
    if let Some(text) = me.to_str() {
        let _ = Prefs::change(|p| p.home = Some(text.to_string()));
    }
}

/// 새 버전을 확인해도 되는 실행인지: 개발용 빌드와 따로 띄운 시험 창은 묻지 않는다 (시험용 서버를 정해 줬을 때만)
pub fn enabled() -> bool {
    update::test_base().is_some() || !(cfg!(debug_assertions) || crate::isolated())
}

/// 시험: 알림이 뜨면 사람이 누른 것처럼 바로 업데이트한다. 시험용 서버를 쓸 때만
const PRESS: &str = "SAKADU_UPDATE_PRESS";

pub fn press_for_test() -> bool {
    update::test_base().is_some() && std::env::var_os(PRESS).is_some()
}

/// 시험: 켠 뒤 설정을 열고 '지금 확인'도 스스로 누른다 (SAKADU_UPDATE_PRESS=ask)
pub fn ask_for_test() -> bool {
    press_for_test() && std::env::var_os(PRESS).is_some_and(|v| v == "ask")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::windows::process::CommandExt;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sakadu 업데이트 시험 {name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// 길마다 정해 둔 응답을 주는 작은 서버. 주소를 돌려준다
    fn serve(answers: impl Fn(&str, &str) -> Vec<u8> + Send + 'static) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let (mut head, mut b) = (Vec::new(), [0u8; 1]);
                while !head.ends_with(b"\r\n\r\n") && s.read(&mut b).is_ok_and(|n| n == 1) {
                    head.push(b[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let mut words = head.split(' ');
                let (verb, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
                assert!(head.contains(&format!("User-Agent: {}\r\n", update::user_agent())), "{head}");
                let _ = s.write_all(&answers(verb, path));
            }
        });
        base
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        [format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes(), body].concat()
    }

    /// 실제로 묻고, 받고, 검사하고, 풀고, 바꿔 넣는다 (인터넷 대신 이 컴퓨터 안의 서버로)
    #[test]
    fn finds_downloads_checks_and_installs() {
        let dir = temp("서버");
        std::fs::write(dir.join("sakadu.exe"), b"MZ new build").unwrap();
        std::fs::write(dir.join("sakadu-office.exe"), b"MZ new helper").unwrap();
        std::fs::write(dir.join("sakadu-office-notices.txt"), "새 고지").unwrap();
        let tar = r"C:\Windows\System32\tar.exe";
        let made = std::process::Command::new(tar)
            .args(["-a", "-cf", "new.zip", "sakadu.exe", "sakadu-office.exe", "sakadu-office-notices.txt"])
            .current_dir(&dir)
            .creation_flags(0x0800_0000)
            .status()
            .unwrap();
        assert!(made.success());
        let zip = std::fs::read(dir.join("new.zip")).unwrap();
        assert!(zip.starts_with(b"PK"));
        let sum = sha256(&zip).unwrap();
        let version = Version::parse("99.0.0").unwrap();
        let name = Platform::Windows.zip_name(version);
        let (z, n, s) = (zip.clone(), name.clone(), sum.clone());
        let base = serve(move |verb, path| match (verb, path) {
            ("HEAD", "/releases/latest") => b"HTTP/1.1 302 Found\r\nLocation: https://github.com/x/y/releases/tag/v99.0.0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            ("GET", p) if p == format!("/releases/download/v99.0.0/{n}.sha256") => ok(format!("{s}  {n}\n").as_bytes()),
            // GitHub처럼 파일은 다른 주소로 넘겨준다
            ("GET", p) if p == format!("/releases/download/v99.0.0/{n}") => b"HTTP/1.1 302 Found\r\nLocation: /blob\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            ("GET", "/blob") => ok(&z),
            // 알려 준 길이보다 일찍 끊긴다
            ("GET", "/short") => [format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", z.len()).as_bytes(), &z[..z.len() / 2]].concat(),
            _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        });
        // 이 변수를 읽는 시험은 이것뿐이다
        unsafe { std::env::set_var("SAKADU_UPDATE_BASE", &base) };

        let offer = look().unwrap().expect("a newer release is offered");
        assert_eq!(offer, Offer { version, sum });
        let mut steps = Vec::new();
        let stage = fetch(&offer, |p| steps.push(p)).unwrap();
        assert_eq!(steps.last(), Some(&100));
        assert!(!stage.join("update.zip").exists());

        // 이름을 바꿔 쓰는 실행 파일, 옆의 도우미와 고지문까지 바뀌고 다른 파일은 그대로
        let home = temp("앱 폴더");
        let exe = home.join("사카두.exe");
        std::fs::write(&exe, b"MZ old build").unwrap();
        std::fs::write(home.join("sakadu-office-notices.txt"), "옛 고지").unwrap();
        std::fs::write(home.join("README.md"), "내 메모").unwrap();
        install_at(&stage, &exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ new build");
        assert_eq!(std::fs::read(home.join("sakadu-office.exe")).unwrap(), b"MZ new helper");
        assert_eq!(std::fs::read_to_string(home.join("sakadu-office-notices.txt")).unwrap(), "새 고지");
        assert_eq!(std::fs::read_to_string(home.join("README.md")).unwrap(), "내 메모");
        let mut names: Vec<String> = std::fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["README.md", "sakadu-office-notices.txt", "sakadu-office.exe", "사카두.exe"], "no leftovers");
        // 쓸 수 없는 자리 (없는 폴더)
        assert_eq!(install_at(&stage, &home.join("없음").join("sakadu.exe")), Err(Trouble::NoWrite));
        // 설치 사본으로 떠 있을 때: 원래 파일을 바꾸지 못하면 사본도 그대로, 바꾸면 둘 다
        let (me, original) = (home.join("copy.exe"), home.join("original.exe"));
        std::fs::write(&me, b"MZ old build").unwrap();
        std::fs::write(&original, b"MZ old build").unwrap();
        std::fs::create_dir(home.join("original.new.exe")).unwrap();
        assert_eq!(install_both(&stage, &me, Some(&original)), Err(Trouble::NoWrite));
        assert_eq!(std::fs::read(&me).unwrap(), b"MZ old build", "the copy must not get ahead of the original");
        std::fs::remove_dir(home.join("original.new.exe")).unwrap();
        install_both(&stage, &me, Some(&original)).unwrap();
        assert!([&me, &original].iter().all(|p| std::fs::read(p).unwrap() == b"MZ new build"));
        discard(&stage);
        assert!(!stage.exists());

        // 검사값이 다르면 풀지 않는다. 끊기면 받지 못한 것이다
        assert_eq!(fetch(&Offer { version, sum: "0".repeat(64) }, |_| ()), Err(Trouble::Broken));
        assert_eq!(fetch(&Offer { version: Version::parse("98.0.0").unwrap(), sum: "0".repeat(64) }, |_| ()), Err(Trouble::Network));
        assert!(Response::open("GET", &format!("{base}/short"), true).unwrap().body(update::MAX_ZIP, |_, _| ()).is_err());
        assert!(Response::open("GET", &format!("{base}/blob"), true).unwrap().body(10, |_, _| ()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn urls_split_into_host_and_path() {
        assert_eq!(split_url("https://github.com/a/b?c=d"), Some((true, "github.com", 443, "/a/b?c=d")));
        assert_eq!(split_url("http://127.0.0.1:8080/x"), Some((false, "127.0.0.1", 8080, "/x")));
        for bad in ["http://github.com/a", "https://github.com", "ftp://x/y", "http://127.0.0.1:x/y"] {
            assert_eq!(split_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn sha256_matches_a_known_value() {
        assert_eq!(sha256(b"abc").as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(sha256(b"").as_deref(), Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
    }

    /// 진짜 GitHub에 물어본다: 넘겨주는 주소를 읽고, 가장 최근 릴리스의 검사값까지 받는다. 인터넷이 필요해 따로 돌린다
    #[test]
    #[ignore]
    fn asks_github_for_the_latest_release() {
        let r = Response::open("HEAD", &format!("{}/releases/latest", update::REPO), false).unwrap();
        let v = update::version_in_url(&r.header(WINHTTP_QUERY_LOCATION).unwrap()).expect("latest release has a version tag");
        let url = format!("{}/releases/download/v{v}/{}.sha256", update::REPO, Platform::Windows.zip_name(v));
        let r = Response::open("GET", &url, true).unwrap();
        assert_eq!(r.status(), 200);
        let text = String::from_utf8(r.body(4096, |_, _| ()).unwrap()).unwrap();
        assert!(update::sum_in(&text, &Platform::Windows.zip_name(v)).is_some(), "{text}");
    }
}
