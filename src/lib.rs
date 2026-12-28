//! Sakadu 공통 코드: 운영 체제와 상관없는 칸·탭 상태, 저장 형식(세션·작업 공간·즐겨찾기·단축키), 이름 검색, 표시용 포맷.
//! 실행 파일(main.rs)이 Windows 화면과 셸 연동을 맡고, 여기 모듈은 `crate::이름`으로 그대로 쓴다.
//! Windows API가 필요한 부분은 `#[cfg(windows)]`로 묶어, 다른 OS(macOS 버전 준비)에서도 빌드·테스트되게 한다.

pub mod archive_path;
pub mod bytes;
pub mod cfb;
pub mod diag;
pub mod draw;
pub mod errtext;
pub mod favorites;
pub mod fileops;
pub mod group;
pub mod hangul;
pub mod icons;
pub mod index;
pub mod keys;
pub mod libarchive;
pub mod link_scopes;
pub mod listing;
pub mod menus;
pub mod nametree;
pub mod natural;
pub mod pack;
pub mod palette;
pub mod pane;
pub mod psd;
pub mod query;
pub mod session;
pub mod side_tree;
pub mod spaces;
pub mod tops;
pub mod typo;
pub mod ui;
pub mod update;
pub mod util;
#[cfg(windows)]
pub mod win;
pub mod workspaces;
pub mod ws_icon;

// 맥 전용: 압축 파일을 폴더처럼 읽기, 붙어 있는 디스크 목록, 이름 검색 색인(폴더 훑기 + FSEvents), 폴더 감시(kqueue), 파일 작업 실행.
// 맥 앱(mac-app/)과 예전 맥 시제품(src/mac/)이 함께 쓴다
#[cfg(target_os = "macos")]
pub mod archive_mac;
#[cfg(target_os = "macos")]
pub mod disks;
#[cfg(target_os = "macos")]
pub mod jobs;
#[cfg(target_os = "macos")]
pub mod search;
#[cfg(target_os = "macos")]
pub mod watch;
