//! 새 버전 확인과 설치의 규칙 (Windows·맥이 함께 쓴다). 인터넷에 묻고 받는 일과 파일을 바꿔 넣는 일은 각 앱이 한다.
//!
//! 차례: GitHub의 "최신 릴리스" 주소를 열면 `/releases/tag/v0.29.0`으로 넘겨준다 → 그 주소에서 버전을 읽는다 →
//! 지금보다 새것이면 이 OS용 압축 파일의 검사값(.sha256)을 받는다 → 알린다 → 누르면 압축 파일을 받아 검사값과 견준 뒤 바꿔 넣는다.
//!
//! - 보내는 것은 앱 이름과 버전(User-Agent)뿐이다. 파일 이름·검색어·설정은 보내지 않는다
//! - 이 OS용 파일이 없는 릴리스(검사값을 받을 수 없음)는 새 버전으로 치지 않는다
//! - 믿는 근거는 HTTPS와 GitHub 저장소다: 검사값은 받다가 깨진 파일을 걸러 낸다. 저장소를 빼앗긴 경우는 막지 못한다
//!   (사람이 릴리스 페이지에서 직접 받을 때와 같다). 서명 키는 두지 않았다
//! - 켜고 끄기와 '나중에'는 설정 폴더의 update.txt에 적는다

use crate::util;
use std::fmt;

/// 릴리스가 올라오는 저장소
pub const REPO: &str = "https://github.com/noddish/sakadu";
pub const HEADER: &str = "sakadu-update 1";
const FILE: &str = "update.txt";
/// 켠 뒤 처음 확인할 때까지 (시작을 늦추지 않게)
pub const FIRST_CHECK_SECS: u64 = 10;
/// 켜 둔 동안 다시 확인하는 간격
pub const CHECK_EVERY_SECS: u64 = 10 * 60;
/// 창에 돌아왔을 때는 마지막으로 물은 지 이만큼 지났으면 바로 확인한다 (창을 자주 오가도 잇달아 묻지 않게)
const BACK_SECS: u64 = 60;
/// '나중에'를 누르면 같은 버전을 다시 알리지 않는 동안
pub const LATER_SECS: u64 = 24 * 60 * 60;
/// 받을 압축 파일의 상한. 넘으면 받지 않는다 (지금 릴리스는 수십 MB가 안 된다)
pub const MAX_ZIP: u64 = 300 * 1024 * 1024;

/// 릴리스 번호 (v0.29.0). 시험판 꼬리표(-beta)가 붙은 것은 읽지 않는다
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub [u32; 3]);

impl Version {
    /// "0.29.0"이나 "v0.29.0"
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut one = || {
            let p = parts.next()?;
            (!p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse().ok())?
        };
        let v = Version([one()?, one()?, one()?]);
        parts.next().is_none().then_some(v)
    }

    /// 지금 실행 중인 앱의 버전
    pub fn current() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version([0; 3]))
    }

    pub fn is_newer(self) -> bool {
        self > Version::current()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// 어느 OS의 파일을 받을지. 파일 이름은 .github/workflows/release.yml이 올리는 것과 같아야 한다
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Platform {
    Windows,
    Mac,
}

impl Platform {
    pub fn zip_name(self, v: Version) -> String {
        let tail = match self {
            Platform::Windows => "windows-x64",
            Platform::Mac => "macos-universal",
        };
        format!("Sakadu-v{v}-{tail}.zip")
    }

    pub fn zip_url(self, v: Version) -> String {
        format!("{}/releases/download/v{v}/{}", base(), self.zip_name(v))
    }

    /// 압축 파일의 검사값이 적힌 파일
    pub fn sum_url(self, v: Version) -> String {
        format!("{}.sha256", self.zip_url(v))
    }
}

/// 저장소 주소. 시험할 때만 SAKADU_UPDATE_BASE로 이 컴퓨터 안의 서버(http://127.0.0.1:포트)를 대신 쓴다. 다른 주소는 받지 않는다
pub fn base() -> String {
    test_base().unwrap_or_else(|| REPO.to_string())
}

/// 시험용 서버 주소 (없으면 None)
pub fn test_base() -> Option<String> {
    std::env::var("SAKADU_UPDATE_BASE").ok().and_then(|v| local_base(&v))
}

/// 창에 돌아왔을 때 바로 확인하려면 마지막으로 물은 지 지나야 하는 시간. 시험용 서버를 쓰면 기다리지 않게 짧다
pub fn back_secs() -> u64 {
    if test_base().is_some() { 1 } else { BACK_SECS }
}

fn local_base(v: &str) -> Option<String> {
    let port = v.strip_prefix("http://127.0.0.1:")?;
    (!port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit())).then(|| v.to_string())
}

/// 최신 릴리스로 넘겨주는 주소. 사람이 직접 받을 때 여는 곳이기도 하다
pub fn latest_url() -> String {
    format!("{}/releases/latest", base())
}

/// 요청에 붙이는 앱 이름과 버전
pub fn user_agent() -> String {
    format!("Sakadu/{}", Version::current())
}

/// latest_url이 넘겨준 주소에서 버전을 읽는다
pub fn version_in_url(url: &str) -> Option<Version> {
    let (_, tag) = url.trim().split_once("/releases/tag/")?;
    Version::parse(tag.split(['?', '#', '/']).next()?)
}

/// .sha256 파일의 내용("검사값  파일 이름")에서 그 파일의 검사값을 소문자로. 이름이 다르거나 꼴이 틀리면 None
pub fn sum_in(text: &str, zip_name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let (sum, name) = (words.next()?, words.next()?);
        (name.trim_start_matches('*') == zip_name && is_sum(sum)).then(|| sum.to_ascii_lowercase())
    })
}

fn is_sum(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 바이트를 소문자 16진수로 (검사값과 견줄 꼴)
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// update.txt에 적는 것
#[derive(Debug, Clone, PartialEq)]
pub struct Prefs {
    /// 새 버전이 있는지 확인하고 알린다
    pub check: bool,
    /// '나중에'를 누른 버전과 다시 알릴 때 (유닉스 초)
    pub later: Option<(Version, u64)>,
    /// Windows: 사용자가 직접 실행한 원래 파일. 설치 사본으로 떠 있을 때도 함께 새 버전으로 바꾼다
    /// (예전 파일을 다시 실행하면 사본이 예전 버전으로 돌아가므로)
    pub home: Option<String>,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs { check: true, later: None, home: None }
    }
}

impl Prefs {
    /// 파일이 없으면 기본값 (확인 켬)
    pub fn load() -> Prefs {
        util::load_config(FILE, Prefs::parse).unwrap_or_default()
    }

    /// 읽고 고쳐 저장한다. 바뀐 것이 없으면 쓰지 않는다
    pub fn change(f: impl FnOnce(&mut Prefs)) -> std::io::Result<Prefs> {
        let was = Prefs::load();
        let mut p = was.clone();
        f(&mut p);
        if p != was {
            util::save_config(FILE, &p.serialize())?;
        }
        Ok(p)
    }

    pub fn serialize(&self) -> String {
        let mut out = format!("{HEADER}\ncheck={}\n", self.check as u8);
        if let Some((v, until)) = self.later {
            out.push_str(&format!("later={v} {until}\n"));
        }
        if let Some(h) = &self.home {
            out.push_str(&format!("home={h}\n"));
        }
        out
    }

    /// 머리 줄이 다르면 None. 모르는 줄과 읽을 수 없는 값은 건너뛴다
    pub fn parse(text: &str) -> Option<Prefs> {
        let mut p = Prefs::default();
        for line in util::config_lines(text, HEADER)? {
            match line.trim_end_matches('\r').split_once('=') {
                Some(("check", v)) => p.check = v.trim() != "0",
                Some(("later", v)) => p.later = v.split_once(' ').and_then(|(v, t)| Some((Version::parse(v)?, t.trim().parse().ok()?))),
                Some(("home", v)) if !v.is_empty() => p.home = Some(v.to_string()),
                _ => {}
            }
        }
        Some(p)
    }

    /// 이 버전을 지금 알려도 되는지: 꺼 두었거나 '나중에'를 누른 지 얼마 안 됐으면 아니다. 더 새 버전이 나오면 다시 알린다.
    /// 컴퓨터 시계를 뒤로 돌려 기다릴 때가 너무 멀어졌으면 '나중에'는 없던 것으로 친다
    pub fn may_tell(&self, v: Version, now: u64) -> bool {
        self.check && !self.later.is_some_and(|(l, until)| v <= l && now < until && until - now <= LATER_SECS)
    }

    pub fn put_off(&mut self, v: Version, now: u64) {
        self.later = Some((v, now + LATER_SECS));
    }
}

/// 지금 (유닉스 초)
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// 알림이 보이는 동안의 단계
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// 새 버전이 있다. 누르면 받기 시작한다
    Ready(Version),
    /// 받는 중 (0~100)
    Getting(u8),
    /// 받은 것을 바꿔 넣는 중
    Installing,
    /// 하지 못했다. 누르면 받는 곳을 연다
    Failed,
}

impl Stage {
    /// 알림의 글자: 자리가 넉넉할 때
    pub fn text(self) -> String {
        match self {
            Stage::Ready(v) => format!("새 버전 {v} · 업데이트"),
            Stage::Getting(p) => format!("새 버전 받는 중 {p}%"),
            Stage::Installing => "새 버전으로 바꾸는 중".to_string(),
            Stage::Failed => "업데이트하지 못했어요 · 직접 받기".to_string(),
        }
    }

    /// 자리가 좁을 때
    pub fn short(self) -> String {
        match self {
            Stage::Ready(_) => "업데이트".to_string(),
            Stage::Getting(p) => format!("{p}%"),
            Stage::Installing => "바꾸는 중".to_string(),
            Stage::Failed => "직접 받기".to_string(),
        }
    }

    /// 누르면 무슨 일이 있는지 (말풍선). 누를 수 없는 동안은 없다
    pub fn tip(self) -> Option<&'static str> {
        match self {
            Stage::Ready(_) => Some("눌러서 새 버전을 받고 다시 켜요"),
            Stage::Failed => Some("새 버전을 받는 곳을 열어요"),
            Stage::Getting(_) | Stage::Installing => None,
        }
    }

    /// 누르거나 닫을 수 있는지 (받고 바꾸는 동안은 아니다)
    pub fn is_idle(self) -> bool {
        matches!(self, Stage::Ready(_) | Stage::Failed)
    }
}

/// 설정의 '지금 확인'을 누른 뒤에 보이는 것 (알리기를 꺼 두었어도 누를 수 있다).
/// 새 버전을 찾은 것은 여기 없다: 그때는 그 버전의 '업데이트' 단추가 대신 보인다
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ByHand {
    /// 묻는 중
    Asking,
    /// 지금 쓰는 것이 최신이다
    Latest,
    /// 묻지 못했다 (인터넷, 막힌 네트워크, 뜻밖의 답)
    Unknown,
}

/// 설정의 새 버전 줄에 보일 말 (None은 아직 누르지 않은 것)
pub fn by_hand_text(state: Option<ByHand>) -> String {
    match state {
        None => "새 버전이 나왔는지 바로 확인해요".to_string(),
        Some(ByHand::Asking) => "새 버전이 있는지 확인하는 중".to_string(),
        Some(ByHand::Latest) => format!("최신 버전이에요 ({})", Version::current()),
        Some(ByHand::Unknown) => "확인하지 못했어요 · 인터넷 연결을 확인하고 다시 눌러 주세요".to_string(),
    }
}

/// 알림의 닫기(×) 말풍선
pub const LATER_TIP: &str = "내일 다시 알리기";

/// 새 버전을 넣었지만 스스로 다시 켜지 못했을 때
pub const RESTART_YOURSELF: &str = "새 버전을 넣었어요. 사카두를 껐다 켜 주세요";

/// 받은 양을 0~100으로. 전체를 모르면 0
pub fn percent(got: u64, total: u64) -> u8 {
    if total == 0 { 0 } else { (got.min(total) as u128 * 100 / total as u128) as u8 }
}

/// 업데이트하지 못한 까닭
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trouble {
    /// 받지 못했다 (인터넷, 막힌 네트워크)
    Network,
    /// 받은 파일이 검사값과 다르거나 풀리지 않는다
    Broken,
    /// 사카두가 있는 폴더에 쓸 수 없다
    NoWrite,
    /// 하던 파일 작업이 남아 있다 (실패가 아니다: 끝난 뒤 다시 누르면 된다)
    Busy,
    /// 맥: 내려받은 자리에서 바로 열어, 맥이 앱을 바꿀 수 없는 곳에서 돌리고 있다
    Moved,
    /// 맥: 새 버전이 이 맥의 macOS보다 새 판에서만 돈다 (바꾸면 열 수 없게 된다)
    OldSystem,
}

impl Trouble {
    pub fn text(self) -> &'static str {
        match self {
            Trouble::Network => "새 버전을 받지 못했어요. 인터넷 연결을 확인해 주세요",
            Trouble::Broken => "받은 새 버전이 온전하지 않아 설치하지 않았어요",
            Trouble::NoWrite => "사카두가 있는 폴더에 쓸 수 없어 업데이트하지 못했어요",
            Trouble::Busy => "하던 파일 작업이 끝나면 다시 눌러 주세요",
            Trouble::Moved => "사카두를 응용 프로그램 폴더로 옮긴 뒤 다시 열면 업데이트할 수 있어요",
            Trouble::OldSystem => "새 버전은 더 새로운 macOS가 필요해 설치하지 않았어요",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(t: &str) -> Version {
        Version::parse(t).unwrap()
    }

    #[test]
    fn asking_by_hand_always_shows_what_happened() {
        let all = [None, Some(ByHand::Asking), Some(ByHand::Latest), Some(ByHand::Unknown)].map(by_hand_text);
        for (i, t) in all.iter().enumerate() {
            assert!(!t.is_empty() && !all[..i].contains(t), "{t}");
        }
        assert!(all[2].contains(&Version::current().to_string()));
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert_eq!(v("v0.29.0"), v("0.29.0"));
        assert!(v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.99") && v("0.28.10") > v("0.28.9"));
        for bad in ["", "v", "0.29", "0.29.0.1", "0.29.0-beta", "0.29.x", "0..1", " 0.29.0", "0.29.+1", "0.29.99999999"] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
        assert_eq!(v("v0.29.0").to_string(), "0.29.0");
        assert!(!Version::current().is_newer());
        assert!(v("999.0.0").is_newer() && !v("0.0.1").is_newer());
        assert_ne!(Version::current(), Version([0; 3]), "Cargo.toml's version must be readable");
    }

    #[test]
    fn latest_release_is_read_from_the_redirect() {
        assert_eq!(version_in_url("https://github.com/noddish/sakadu/releases/tag/v0.29.0"), Some(v("0.29.0")));
        assert_eq!(version_in_url("https://github.com/noddish/sakadu/releases/tag/v0.29.0?x=1\r\n"), Some(v("0.29.0")));
        // 릴리스가 하나도 없거나 로그인으로 넘긴 주소
        assert_eq!(version_in_url("https://github.com/noddish/sakadu/releases"), None);
        assert_eq!(version_in_url("https://github.com/login"), None);
        assert_eq!(version_in_url("https://github.com/noddish/sakadu/releases/tag/nightly"), None);
    }

    /// 릴리스 자동 빌드가 올리는 이름 그대로인지 (이름이 어긋나면 아무도 업데이트를 받지 못한다)
    #[test]
    fn asset_names_match_the_release_workflow() {
        let yml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/.github/workflows/release.yml")).unwrap();
        for (p, tail) in [(Platform::Windows, "windows-x64"), (Platform::Mac, "macos-universal")] {
            let name = p.zip_name(v("0.29.0"));
            assert_eq!(name, format!("Sakadu-v0.29.0-{tail}.zip"));
            assert!(yml.contains(&format!("-{tail}")), "release.yml no longer makes {tail}");
            assert_eq!(p.sum_url(v("0.29.0")), format!("{REPO}/releases/download/v0.29.0/{name}.sha256"));
        }
    }

    #[test]
    fn only_a_server_on_this_computer_can_replace_the_address() {
        assert_eq!(local_base("http://127.0.0.1:8123").as_deref(), Some("http://127.0.0.1:8123"));
        for bad in ["https://example.com", "http://127.0.0.1", "http://127.0.0.1:", "http://127.0.0.1:80@evil.com", "http://127.0.0.1:80/x", "http://127.0.0.1.evil.com:80"] {
            assert_eq!(local_base(bad), None, "{bad}");
        }
    }

    #[test]
    fn checksum_is_taken_only_for_the_right_file() {
        let sum = "AB".repeat(32);
        let name = "Sakadu-v0.29.0-windows-x64.zip";
        assert_eq!(sum_in(&format!("{sum}  {name}\n"), name), Some("ab".repeat(32)));
        assert_eq!(sum_in(&format!("{sum} *{name}\r\n"), name), Some("ab".repeat(32)));
        assert_eq!(sum_in(&format!("{sum}  other.zip\n"), name), None);
        assert_eq!(sum_in(&format!("{}  {name}\n", &sum[1..]), name), None);
        assert_eq!(sum_in("<!DOCTYPE html>", name), None);
        assert_eq!(sum_in("", name), None);
        assert_eq!(hex(&[0, 0x0f, 0xab]), "000fab");
    }

    #[test]
    fn prefs_roundtrip_and_ignore_junk() {
        assert!(Prefs::default().check, "checking is on until turned off");
        let p = Prefs { check: false, later: Some((v("0.29.0"), 1_700_000_000)), home: Some("D:\\앱 모음\\a=b\\sakadu.exe".into()) };
        assert_eq!(Prefs::parse(&p.serialize()), Some(p));
        assert_eq!(Prefs::parse("other 1\ncheck=0\n"), None);
        assert_eq!(Prefs::parse(&format!("{HEADER}\r\ncheck=1\r\nlater=what\r\nhome=\r\nnew=1\r\n")), Some(Prefs::default()));
    }

    #[test]
    fn later_hides_that_version_for_a_day() {
        let mut p = Prefs::default();
        let now = 1_700_000_000;
        assert!(p.may_tell(v("0.29.0"), now));
        p.put_off(v("0.29.0"), now);
        assert!(!p.may_tell(v("0.29.0"), now) && !p.may_tell(v("0.29.0"), now + LATER_SECS - 1));
        assert!(p.may_tell(v("0.29.0"), now + LATER_SECS));
        assert!(p.may_tell(v("0.29.1"), now), "a newer version is told right away");
        assert!(p.may_tell(v("0.29.0"), now - 1000), "a clock set back does not hide it forever");
        p.check = false;
        assert!(!p.may_tell(v("0.30.0"), now + 2 * LATER_SECS));
    }

    #[test]
    fn percent_never_goes_over() {
        assert_eq!((percent(0, 0), percent(5, 10), percent(10, 10), percent(20, 10)), (0, 50, 100, 100));
        assert_eq!(percent(u64::MAX, u64::MAX), 100);
    }
}
