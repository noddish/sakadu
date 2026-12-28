//! 새 버전 확인과 설치의 규칙 (sakadu::update)을 맥 앱에 잇는다. 인터넷에 묻고 받는 일과 앱을 바꿔 넣는 일은 Swift(Updater.swift)가 한다.

use super::{SakaduRect, give_string, str_of};
use sakadu::ui::toolbar;
use sakadu::update::{self, ByHand, Platform, Prefs, Stage, Trouble, Version};
use std::ffi::c_char;
use std::ptr;

/// 버전 번호 셋 (0.29.0)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl From<Version> for SakaduVersion {
    fn from(Version([major, minor, patch]): Version) -> SakaduVersion {
        SakaduVersion { major, minor, patch }
    }
}

impl From<SakaduVersion> for Version {
    fn from(v: SakaduVersion) -> Version {
        Version([v.major, v.minor, v.patch])
    }
}

/// 언제 묻고 얼마까지 받을지. `test`면 이 맥 안의 시험용 서버를 쓴다 (SAKADU_UPDATE_BASE)
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SakaduUpdateRules {
    pub first_secs: u64,
    pub every_secs: u64,
    pub back_secs: u64,
    pub max_zip: u64,
    pub test: bool,
}

/// 알림의 단계: kind 1 새 버전이 있다(version), 2 받는 중(percent), 3 바꾸는 중, 그 밖은 하지 못했다
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SakaduUpdateStage {
    pub kind: u8,
    pub percent: u8,
    pub version: SakaduVersion,
}

impl From<SakaduUpdateStage> for Stage {
    fn from(s: SakaduUpdateStage) -> Stage {
        match s.kind {
            1 => Stage::Ready(s.version.into()),
            2 => Stage::Getting(s.percent),
            3 => Stage::Installing,
            _ => Stage::Failed,
        }
    }
}

/// 작업 막대의 새 버전 칩 자리 (ui::toolbar::UpdateChip). close 폭 0은 닫기 단추가 없는 것
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduUpdateChip {
    pub chip: SakaduRect,
    pub text: SakaduRect,
    pub close: SakaduRect,
    pub short_text: bool,
}

#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_rules() -> SakaduUpdateRules {
    let test = update::test_base().is_some();
    SakaduUpdateRules {
        first_secs: if test { 1 } else { update::FIRST_CHECK_SECS },
        every_secs: update::CHECK_EVERY_SECS,
        back_secs: update::back_secs(),
        max_zip: update::MAX_ZIP,
        test,
    }
}

/// 최신 릴리스로 넘겨주는 주소 (직접 받을 때 여는 곳). sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_latest_url() -> *mut c_char {
    give_string(&update::latest_url())
}

/// 요청에 붙이는 앱 이름과 버전. sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_user_agent() -> *mut c_char {
    give_string(&update::user_agent())
}

/// latest_url이 넘겨준 주소에서 버전을 읽어, 지금보다 새것이면 `out`에 적고 true
///
/// # Safety
/// `url`은 null이거나 NUL로 끝나는 문자열, `out`은 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_update_newer(url: *const c_char, out: *mut SakaduVersion) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(v) = unsafe { str_of(url) }.and_then(update::version_in_url).filter(|v| v.is_newer()) else { return false };
    if !out.is_null() {
        // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
        unsafe { *out = v.into() };
    }
    true
}

/// latest_url이 넘겨준 주소에서 버전을 읽을 수 있는지 (읽을 수 없으면 최신인지 알 수 없다)
///
/// # Safety
/// `url`은 null이거나 NUL로 끝나는 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_update_is_release(url: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    unsafe { str_of(url) }.and_then(update::version_in_url).is_some()
}

/// "0.29.0". sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_version_text(v: SakaduVersion) -> *mut c_char {
    give_string(&Version::from(v).to_string())
}

/// 그 버전의 맥용 압축 파일 주소. sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_zip_url(v: SakaduVersion) -> *mut c_char {
    give_string(&Platform::Mac.zip_url(v.into()))
}

/// 압축 파일의 검사값이 적힌 파일의 주소. sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_sum_url(v: SakaduVersion) -> *mut c_char {
    give_string(&Platform::Mac.sum_url(v.into()))
}

/// 검사값 파일의 내용에서 그 버전 맥용 압축 파일의 검사값 (소문자 16진수). 없으면 null. sakadu_string_free로 푼다
///
/// # Safety
/// `text`는 null이거나 NUL로 끝나는 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_update_sum(text: *const c_char, v: SakaduVersion) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let sum = unsafe { str_of(text) }.and_then(|t| update::sum_in(t, &Platform::Mac.zip_name(v.into())));
    sum.map_or(ptr::null_mut(), |s| give_string(&s))
}

/// 받은 양을 0~100으로
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_percent(got: u64, total: u64) -> u8 {
    update::percent(got, total)
}

/// 새 버전을 확인하고 알릴지 (update.txt. 파일이 없으면 켜져 있다)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_check() -> bool {
    Prefs::load().check
}

/// 켜고 끈다. 눌러 둔 '나중에'는 지운다. 적지 못하면 false
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_set_check(on: bool) -> bool {
    saved(Prefs::change(|p| {
        p.check = on;
        p.later = None;
    }))
}

/// 이 버전을 지금 알려도 되는지 (꺼 두었거나 '나중에'를 누른 지 얼마 안 됐으면 아니다)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_may_tell(v: SakaduVersion) -> bool {
    Prefs::load().may_tell(v.into(), update::now())
}

/// '나중에': 이 버전을 하루 동안 알리지 않는다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_put_off(v: SakaduVersion) -> bool {
    saved(Prefs::change(|p| p.put_off(v.into(), update::now())))
}

fn saved(r: std::io::Result<Prefs>) -> bool {
    if let Err(e) = &r {
        sakadu::diag::log(|| format!("update: the setting could not be saved: {e}"));
    }
    r.is_ok()
}

/// 알림의 글자 (short_text면 자리가 좁을 때의 글자). sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_text(stage: SakaduUpdateStage, short_text: bool) -> *mut c_char {
    let s = Stage::from(stage);
    give_string(&if short_text { s.short() } else { s.text() })
}

/// 누르면 무슨 일이 있는지. 누를 수 없는 단계면 null. sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_tip(stage: SakaduUpdateStage) -> *mut c_char {
    Stage::from(stage).tip().map_or(ptr::null_mut(), give_string)
}

/// 알릴 말: 0 받지 못함, 1 받은 것이 온전하지 않음, 2 쓸 수 없는 폴더, 3 하던 파일 작업이 있음, 4 옮긴 뒤 다시 열기, 5 더 새 macOS가 필요함,
/// 6 닫기 단추의 이름표(내일 다시 알리기), 그 밖은 직접 다시 켜 달라는 말. sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_note(which: u8) -> *mut c_char {
    give_string(match which {
        0 => Trouble::Network.text(),
        1 => Trouble::Broken.text(),
        2 => Trouble::NoWrite.text(),
        3 => Trouble::Busy.text(),
        4 => Trouble::Moved.text(),
        5 => Trouble::OldSystem.text(),
        6 => update::LATER_TIP,
        _ => update::RESTART_YOURSELF,
    })
}

/// '지금 확인'을 누른 뒤의 상태: 1 묻는 중, 2 최신, 3 묻지 못함, 그 밖은 아직 누르지 않은 것
fn by_hand(state: u8) -> Option<ByHand> {
    match state {
        1 => Some(ByHand::Asking),
        2 => Some(ByHand::Latest),
        3 => Some(ByHand::Unknown),
        _ => None,
    }
}

/// 설정의 새 버전 줄에 보일 말. sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_by_hand_text(state: u8) -> *mut c_char {
    give_string(&update::by_hand_text(by_hand(state)))
}

/// 진단 로그에 적는다 (Windows와 같은 줄)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_by_hand_log(state: u8) {
    sakadu::diag::log(|| format!("update by hand: {:?}", by_hand(state)));
}

/// 진단 로그에 단계를 적는다 (SAKADU_LOG가 있을 때만. Windows와 같은 줄: scripts/mac-test-update.sh가 읽는다)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_update_log(stage: SakaduUpdateStage) {
    sakadu::diag::log(|| format!("update stage: {:?}", Some(Stage::from(stage))));
}

/// 새 버전 칩의 자리 (ui::toolbar::update_chip). 둘 자리가 없으면 false
///
/// # Safety
/// `out`은 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_update_chip(left: f32, layout: SakaduRect, full: f32, short: f32, closable: bool, out: *mut SakaduUpdateChip) -> bool {
    let Some(c) = toolbar::update_chip(left, layout.r(), full, short, closable) else { return false };
    if !out.is_null() {
        // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
        unsafe { *out = SakaduUpdateChip { chip: c.chip.into(), text: c.text.into(), close: c.close.into(), short_text: c.short } };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{c_string, sakadu_string_free};
    use std::ffi::CStr;

    fn take(s: *mut c_char) -> Option<String> {
        // SAFETY: 이 파일의 함수가 돌려준 문자열이거나 null
        let text = unsafe { str_of(s) }.map(str::to_string);
        // SAFETY: 위와 같다
        unsafe { sakadu_string_free(s) };
        text
    }

    #[test]
    fn versions_and_addresses_come_from_the_shared_code() {
        let mut v = SakaduVersion::default();
        let url = c_string("https://github.com/noddish/sakadu/releases/tag/v999.1.2");
        // SAFETY: 유효한 문자열과 값
        assert!(unsafe { sakadu_update_newer(url.as_ptr(), &mut v) });
        assert_eq!(v, SakaduVersion { major: 999, minor: 1, patch: 2 });
        // SAFETY: 위와 같다. 지금 버전과 null은 새 버전이 아니다
        unsafe {
            let core = CStr::from_ptr(crate::sakadu_core_version()).to_str().unwrap();
            let now = c_string(&format!("https://github.com/noddish/sakadu/releases/tag/v{core}"));
            assert!(!sakadu_update_newer(now.as_ptr(), &mut v));
            assert!(sakadu_update_is_release(now.as_ptr()) && sakadu_update_is_release(url.as_ptr()));
            assert!(!sakadu_update_is_release(c_string("https://github.com/login").as_ptr()) && !sakadu_update_is_release(ptr::null()));
            assert!(!sakadu_update_newer(c_string("https://github.com/login").as_ptr(), &mut v));
            assert!(!sakadu_update_newer(ptr::null(), &mut v));
        }
        let v = SakaduVersion { major: 999, minor: 1, patch: 2 };
        assert_eq!(take(sakadu_update_version_text(v)).as_deref(), Some("999.1.2"));
        let zip = take(sakadu_update_zip_url(v)).unwrap();
        assert!(zip.ends_with("/releases/download/v999.1.2/Sakadu-v999.1.2-macos-universal.zip"), "{zip}");
        assert_eq!(take(sakadu_update_sum_url(v)), Some(format!("{zip}.sha256")));
        let sum = "ab".repeat(32);
        let text = c_string(&format!("{sum}  Sakadu-v999.1.2-macos-universal.zip\n"));
        // SAFETY: 유효한 문자열. null은 검사값이 없다
        unsafe {
            assert_eq!(take(sakadu_update_sum(text.as_ptr(), v)), Some(sum));
            assert_eq!(take(sakadu_update_sum(ptr::null(), v)), None);
        }
    }

    #[test]
    fn stages_notes_and_the_chip_come_from_the_shared_code() {
        let v = SakaduVersion { major: 1, minor: 2, patch: 3 };
        let stages = [Stage::Ready(Version([1, 2, 3])), Stage::Getting(42), Stage::Installing, Stage::Failed];
        for (k, want) in stages.into_iter().enumerate() {
            let s = SakaduUpdateStage { kind: k as u8 + 1, percent: 42, version: v };
            assert_eq!(take(sakadu_update_text(s, false)), Some(want.text()));
            assert_eq!(take(sakadu_update_text(s, true)), Some(want.short()));
            assert_eq!(take(sakadu_update_tip(s)).as_deref(), want.tip());
        }
        for (k, want) in [None, Some(ByHand::Asking), Some(ByHand::Latest), Some(ByHand::Unknown)].into_iter().enumerate() {
            assert_eq!(take(sakadu_update_by_hand_text(k as u8)), Some(update::by_hand_text(want)));
        }
        let notes: Vec<_> = (0..8).filter_map(|k| take(sakadu_update_note(k))).collect();
        assert_eq!((notes[3].as_str(), notes[6].as_str(), notes[7].as_str()), (Trouble::Busy.text(), update::LATER_TIP, update::RESTART_YOURSELF));
        let layout = SakaduRect { l: 600.0, t: 10.0, r: 652.0, b: 42.0 };
        for (left, closable) in [(100.0, true), (100.0, false), (500.0, true), (595.0, true)] {
            let mut out = SakaduUpdateChip::default();
            // SAFETY: 쓸 수 있는 값
            let some = unsafe { sakadu_update_chip(left, layout, 150.0, 40.0, closable, &mut out) };
            let want = toolbar::update_chip(left, layout.r(), 150.0, 40.0, closable);
            assert_eq!(some, want.is_some());
            if let Some(w) = want {
                assert_eq!((out.chip, out.text, out.close, out.short_text), (w.chip.into(), w.text.into(), w.close.into(), w.short));
            }
        }
    }
}
