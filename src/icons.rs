//! 사카두가 그린 아이콘 (docs/design-rules.md 5장).
//! 아이콘은 16 × 16 판 위의 SVG 경로 글이다. 여기서 선·곡선 목록으로 읽고, 그리는 쪽(Windows는 gfx.rs의 Direct2D)이
//! 그 목록으로 도형을 만들어 화면 배율에 맞춰 그린다. 선 굵기는 `stroke_width` (16에서 `STROKE`, 크기에 비례, 1 아래로는 안 내려간다).
//!
//! 아이콘 번호는 예전 아이콘 글꼴(Segoe Fluent Icons)의 번호(`ui::glyph::G_*`)를 그대로 이름으로 쓴다.
//! 표에 없는 번호는 그리는 쪽이 글꼴로 그린다 (세트를 다 옮기기 전까지).

/// 아이콘 판의 크기 (경로 좌표의 단위)
pub const VIEW: f32 = 16.0;
/// 크기 16에서의 선 굵기 (DIP)
pub const STROKE: f32 = 1.5;
/// 가장 가는 선 (DIP). 작게 그릴 때 이보다 가늘면 흐려진다
pub const MIN_STROKE: f32 = 1.0;

/// size × size로 그릴 때의 선 굵기 (DIP). 크기에 비례해 작은 아이콘이 뭉치지 않게 하고, MIN_STROKE 아래로는 내리지 않는다
pub fn stroke_width(size: f32) -> f32 {
    (STROKE * size / VIEW).max(MIN_STROKE)
}

/// 경로 하나를 어떻게 칠하는지
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paint {
    /// 선만 (둥근 끝·둥근 이음)
    Stroke,
    /// 안을 칠하고 같은 선도 긋는다: 켜진 아이콘이 선만 그린 것과 같은 크기로 보이게
    FillStroke,
    /// 안만 칠한다 (점처럼 선이 없는 작은 모양)
    Fill,
}

/// 아이콘 하나: 칠하는 방법과 SVG 경로 글의 짝들
pub struct Icon {
    pub code: u16,
    pub name: &'static str,
    pub paths: &'static [(Paint, &'static str)],
}

use crate::ui::glyph::*;

// Windows 앱 코드가 제 파일에 두고 쓰는 번호 (예전 아이콘 글꼴의 번호 그대로)
const G_OPEN: u16 = 0xE8A7; // app/preview.rs
const G_COLLAPSE: u16 = 0xE8A0; // app/sidebar.rs
const G_COLLAPSE_RIGHT: u16 = 0xE89F;
const G_COMPUTER: u16 = 0xEC4E; // app/start.rs, app/sidebar.rs
const G_COLOR: u16 = 0xE790; // app/settings_ui.rs
const G_LINK: u16 = 0xE71B;
const G_KEYBOARD: u16 = 0xE765;
const G_HELP: u16 = 0xE897;
const G_INFO: u16 = 0xE946;
const G_PLAY: u16 = 0xE768; // app/media.rs
const G_PAUSE: u16 = 0xE769;
const G_VOLUME: u16 = 0xE767;
const G_MUTE: u16 = 0xE74F;

/// 아이콘 표 (docs/design-rules.md 5장). 번호가 같으면 앞의 것을 쓴다.
/// 창 단추(G_WIN_*)는 판 16 안에 10 × 10으로 크게 그려 두고 16으로 그린다 (탭 닫기 ×와 따로)
pub static ICONS: &[Icon] = &[
    // 뒤로(도구 막대)
    Icon { code: G_CHEVRON_LEFT, name: "chevron-left", paths: &[(Paint::Stroke, "M10.25 2.75 5 8l5.25 5.25")] },
    // 앞으로·하위 메뉴·경로 사이
    Icon { code: G_CHEVRON, name: "chevron-right", paths: &[(Paint::Stroke, "M5.75 2.75 11 8l-5.25 5.25")] },
    // 펼침·내림차순·고르기 단추
    Icon { code: G_SORT_DOWN, name: "chevron-down", paths: &[(Paint::Stroke, "M2.75 5.75 8 11l5.25-5.25")] },
    // 위로(도구 막대)·오름차순
    Icon { code: G_SORT_UP, name: "chevron-up", paths: &[(Paint::Stroke, "M2.75 10.25 8 5l5.25 5.25")] },
    // 설정의 뒤로
    Icon { code: G_BACK, name: "arrow-left", paths: &[(Paint::Stroke, "M13.5 8H2.75M7.25 3.5 2.75 8l4.5 4.5")] },
    // 새로 고침
    Icon { code: G_REFRESH, name: "refresh", paths: &[(Paint::Stroke, "M13.25 8A5.25 5.25 0 1 1 10.62 3.45"), (Paint::Stroke, "M10.04 0.99L10.88 3.6 8.19 4.18")] },
    // 새 탭·새 공간
    Icon { code: G_ADD, name: "add", paths: &[(Paint::Stroke, "M8 2.5v11M2.5 8h11")] },
    // 닫기·지우기
    Icon { code: G_CLOSE, name: "close", paths: &[(Paint::Stroke, "M3.25 3.25l9.5 9.5M12.75 3.25l-9.5 9.5")] },
    // 메뉴의 고른 것
    Icon { code: G_CHECK, name: "check", paths: &[(Paint::Stroke, "M2.5 8.5l3.75 3.75L13.5 4.5")] },
    // 더 보기·줄인 경로
    Icon { code: G_MORE, name: "more", paths: &[(Paint::Fill, "M1.75 8A1.25 1.25 0 1 0 4.25 8A1.25 1.25 0 1 0 1.75 8Z"), (Paint::Fill, "M6.75 8A1.25 1.25 0 1 0 9.25 8A1.25 1.25 0 1 0 6.75 8Z"), (Paint::Fill, "M11.75 8A1.25 1.25 0 1 0 14.25 8A1.25 1.25 0 1 0 11.75 8Z")] },
    // 찾기
    Icon { code: G_SEARCH, name: "search", paths: &[(Paint::Stroke, "M2.25 7A4.75 4.75 0 1 0 11.75 7A4.75 4.75 0 1 0 2.25 7Z"), (Paint::Stroke, "M10.5 10.5 13.75 13.75")] },
    // 거르기
    Icon { code: G_FILTER, name: "filter", paths: &[(Paint::Stroke, "M2.25 3.25h11.5L9.5 8.5v4l-3 1.5V8.5z")] },
    // 경로 복사
    Icon { code: G_COPY, name: "copy", paths: &[(Paint::Stroke, "M7.25 5.5H12A1.75 1.75 0 0 1 13.75 7.25V12A1.75 1.75 0 0 1 12 13.75H7.25A1.75 1.75 0 0 1 5.5 12V7.25A1.75 1.75 0 0 1 7.25 5.5Z"), (Paint::Stroke, "M10.5 2.25H4a1.75 1.75 0 0 0-1.75 1.75v6.5")] },
    // 새 폴더
    Icon { code: G_NEW_FOLDER, name: "folder-add", paths: &[(Paint::Stroke, "M2 4.75A1.5 1.5 0 0 1 3.5 3.25h2.75l1.5 1.5h4.75a1.5 1.5 0 0 1 1.5 1.5v5.5a1.5 1.5 0 0 1-1.5 1.5h-9a1.5 1.5 0 0 1-1.5-1.5z"), (Paint::Stroke, "M8 7v4M6 9h4")] },
    // 설정(일반)
    Icon { code: G_SETTINGS, name: "settings", paths: &[(Paint::Stroke, "M6.35 3.71L6.84 2.01 9.16 2.01 9.65 3.71 10.89 4.43 12.6 4 13.77 6.01 12.54 7.28 12.54 8.72 13.77 9.99 12.6 12 10.89 11.57 9.65 12.29 9.16 13.99 6.84 13.99 6.35 12.29 5.11 11.57 3.4 12 2.23 9.99 3.46 8.72 3.46 7.28 2.23 6.01 3.4 4 5.11 4.43Z"), (Paint::Stroke, "M6 8A2 2 0 1 0 10 8A2 2 0 1 0 6 8Z")] },
    // 명령 메뉴의 작업 공간
    Icon { code: G_LIST, name: "workspace-list", paths: &[(Paint::Stroke, "M6 3.75h7.75M6 8h7.75M6 12.25h7.75"), (Paint::Fill, "M1.75 3.75A1 1 0 1 0 3.75 3.75A1 1 0 1 0 1.75 3.75Z"), (Paint::Fill, "M1.75 8A1 1 0 1 0 3.75 8A1 1 0 1 0 1.75 8Z"), (Paint::Fill, "M1.75 12.25A1 1 0 1 0 3.75 12.25A1 1 0 1 0 1.75 12.25Z")] },
    // 숨김 항목 보임
    Icon { code: G_EYE, name: "eye", paths: &[(Paint::Stroke, "M1.75 8C3.25 5.1 5.4 3.5 8 3.5s4.75 1.6 6.25 4.5C12.75 10.9 10.6 12.5 8 12.5S3.25 10.9 1.75 8z"), (Paint::Stroke, "M6 8A2 2 0 1 0 10 8A2 2 0 1 0 6 8Z")] },
    // 숨김 항목 숨김
    Icon { code: G_EYE_OFF, name: "eye-off", paths: &[(Paint::Stroke, "M1.75 8C3.25 5.1 5.4 3.5 8 3.5s4.75 1.6 6.25 4.5C12.75 10.9 10.6 12.5 8 12.5S3.25 10.9 1.75 8z"), (Paint::Stroke, "M6 8A2 2 0 1 0 10 8A2 2 0 1 0 6 8Z"), (Paint::Stroke, "M2.5 2.5l11 11")] },
    // 자동 미리 보기
    Icon { code: G_AUTO_PREVIEW, name: "preview-card", paths: &[(Paint::Stroke, "M3.75 2.75H12.25A2 2 0 0 1 14.25 4.75V11.25A2 2 0 0 1 12.25 13.25H3.75A2 2 0 0 1 1.75 11.25V4.75A2 2 0 0 1 3.75 2.75Z"), (Paint::Stroke, "M8.75 7.25H11A0.75 0.75 0 0 1 11.75 8V10A0.75 0.75 0 0 1 11 10.75H8.75A0.75 0.75 0 0 1 8 10V8A0.75 0.75 0 0 1 8.75 7.25Z")] },
    // 크게 보기
    Icon { code: G_EXPAND, name: "expand", paths: &[(Paint::Stroke, "M9.5 2.25h4.25V6.5M13.75 2.25 9.25 6.75M6.5 13.75H2.25V9.5M2.25 13.75l4.5-4.5")] },
    // 작게 보기
    Icon { code: G_SHRINK, name: "shrink", paths: &[(Paint::Stroke, "M13.5 6.75H9.25V2.5M9.25 6.75l4.5-4.5M2.5 9.25h4.25v4.25M6.75 9.25l-4.5 4.5")] },
    // 다른 앱으로 열기
    Icon { code: G_OPEN, name: "open-out", paths: &[(Paint::Stroke, "M13.25 9.5v2.25a1.5 1.5 0 0 1-1.5 1.5h-7.5a1.5 1.5 0 0 1-1.5-1.5v-7.5a1.5 1.5 0 0 1 1.5-1.5H6.5"), (Paint::Stroke, "M9.25 2.75h4v4M13.25 2.75 7.75 8.25")] },
    // 맨 위에 고정
    Icon { code: G_PIN, name: "pin", paths: &[(Paint::Stroke, "M6.5 2.75h3v3.5l2.25 3H4.25l2.25-3z"), (Paint::Stroke, "M5.5 2.75h5M8 9.25v4.5")] },
    // 고정한 것 (핀 위에 겹침)
    Icon { code: G_PIN_FILL, name: "pin-fill", paths: &[(Paint::FillStroke, "M6.5 2.75h3v3.5l2.25 3H4.25l2.25-3z")] },
    // 이 공간에 고정
    Icon { code: G_BOOKMARK, name: "bookmark", paths: &[(Paint::Stroke, "M4.75 2.25h6.5a1 1 0 0 1 1 1v10.5L8 10.5l-4.25 3.25V3.25a1 1 0 0 1 1-1z")] },
    // 고정됨
    Icon { code: G_BOOKMARK_FILL, name: "bookmark-fill", paths: &[(Paint::FillStroke, "M4.75 2.25h6.5a1 1 0 0 1 1 1v10.5L8 10.5l-4.25 3.25V3.25a1 1 0 0 1 1-1z")] },
    // 사이드바 접기(왼쪽)
    Icon { code: G_COLLAPSE, name: "sidebar-left", paths: &[(Paint::Stroke, "M3.75 2.75H12.25A2 2 0 0 1 14.25 4.75V11.25A2 2 0 0 1 12.25 13.25H3.75A2 2 0 0 1 1.75 11.25V4.75A2 2 0 0 1 3.75 2.75Z"), (Paint::Stroke, "M6 2.75v10.5")] },
    // 사이드바 접기(오른쪽)
    Icon { code: G_COLLAPSE_RIGHT, name: "sidebar-right", paths: &[(Paint::Stroke, "M3.75 2.75H12.25A2 2 0 0 1 14.25 4.75V11.25A2 2 0 0 1 12.25 13.25H3.75A2 2 0 0 1 1.75 11.25V4.75A2 2 0 0 1 3.75 2.75Z"), (Paint::Stroke, "M10 2.75v10.5")] },
    // 내 PC
    Icon { code: G_COMPUTER, name: "computer", paths: &[(Paint::Stroke, "M3.25 2.5H12.75A1.5 1.5 0 0 1 14.25 4V9.25A1.5 1.5 0 0 1 12.75 10.75H3.25A1.5 1.5 0 0 1 1.75 9.25V4A1.5 1.5 0 0 1 3.25 2.5Z"), (Paint::Stroke, "M8 10.75v2.75M5.25 13.5h5.5")] },
    // 설정: 화면
    Icon { code: G_COLOR, name: "color", paths: &[(Paint::Stroke, "M8 2.25c2.6 2.8 4.75 5.15 4.75 7.4a4.75 4.75 0 0 1-9.5 0c0-2.25 2.15-4.6 4.75-7.4z")] },
    // 설정: Link
    Icon { code: G_LINK, name: "link", paths: &[(Paint::Stroke, "M7 5l1.25-1.25a3 3 0 0 1 4.25 4.25L11 9.5"), (Paint::Stroke, "M9 11l-1.25 1.25a3 3 0 0 1-4.25-4.25L5 6.5"), (Paint::Stroke, "M6.25 9.75l3.5-3.5")] },
    // 설정: 단축키
    Icon { code: G_KEYBOARD, name: "keyboard", paths: &[(Paint::Stroke, "M3 3.75H13A1.75 1.75 0 0 1 14.75 5.5V10.5A1.75 1.75 0 0 1 13 12.25H3A1.75 1.75 0 0 1 1.25 10.5V5.5A1.75 1.75 0 0 1 3 3.75Z"), (Paint::Stroke, "M4.25 6.75h.5M7.25 6.75h1.5M11.25 6.75h.5M5 9.5h6")] },
    // 설정: 도움말
    Icon { code: G_HELP, name: "help", paths: &[(Paint::Stroke, "M1.75 8A6.25 6.25 0 1 0 14.25 8A6.25 6.25 0 1 0 1.75 8Z"), (Paint::Stroke, "M6.1 6.4a1.95 1.95 0 1 1 2.75 1.8c-.5.22-.85.65-.85 1.2v.3"), (Paint::Fill, "M7.05 11.6A0.95 0.95 0 1 0 8.95 11.6A0.95 0.95 0 1 0 7.05 11.6Z")] },
    // 설정: 정보
    Icon { code: G_INFO, name: "info", paths: &[(Paint::Stroke, "M1.75 8A6.25 6.25 0 1 0 14.25 8A6.25 6.25 0 1 0 1.75 8Z"), (Paint::Stroke, "M8 7.5v3.75"), (Paint::Fill, "M7.05 5.1A0.95 0.95 0 1 0 8.95 5.1A0.95 0.95 0 1 0 7.05 5.1Z")] },
    // 재생
    Icon { code: G_PLAY, name: "play", paths: &[(Paint::FillStroke, "M5 3.25v9.5L12.75 8z")] },
    // 멈춤
    Icon { code: G_PAUSE, name: "pause", paths: &[(Paint::Stroke, "M5.5 3.5v9M10.5 3.5v9")] },
    // 소리
    Icon { code: G_VOLUME, name: "volume", paths: &[(Paint::Stroke, "M2.25 6.25h2.25L8 3.25v9.5L4.5 9.75H2.25z"), (Paint::Stroke, "M10.75 6a2.8 2.8 0 0 1 0 4M12.75 4.25a5.3 5.3 0 0 1 0 7.5")] },
    // 소리 끔
    Icon { code: G_MUTE, name: "mute", paths: &[(Paint::Stroke, "M2.25 6.25h2.25L8 3.25v9.5L4.5 9.75H2.25z"), (Paint::Stroke, "M10.75 6.25l3.5 3.5M14.25 6.25l-3.5 3.5")] },
    // 최소화
    Icon { code: G_WIN_MINIMIZE, name: "window-minimize", paths: &[(Paint::Stroke, "M3 8h10")] },
    // 최대화
    Icon { code: G_WIN_MAXIMIZE, name: "window-maximize", paths: &[(Paint::Stroke, "M5 3H11A2 2 0 0 1 13 5V11A2 2 0 0 1 11 13H5A2 2 0 0 1 3 11V5A2 2 0 0 1 5 3Z")] },
    // 이전 크기
    Icon { code: G_WIN_RESTORE, name: "window-restore", paths: &[(Paint::Stroke, "M4.75 5.25H9A1.75 1.75 0 0 1 10.75 7V11.25A1.75 1.75 0 0 1 9 13H4.75A1.75 1.75 0 0 1 3 11.25V7A1.75 1.75 0 0 1 4.75 5.25Z"), (Paint::Stroke, "M5.25 3h6a1.75 1.75 0 0 1 1.75 1.75v6")] },
    // 닫기
    Icon { code: G_WIN_CLOSE, name: "window-close", paths: &[(Paint::Stroke, "M3.25 3.25l9.5 9.5M12.75 3.25l-9.5 9.5")] },
    // ---- 작업 공간 그림 (design-rules 5.3). 번호는 ws_icon::BUILTIN의 것 그대로, 이름은 "ws-" + 저장 이름 ----
    // 아이콘을 고르지 않은 공간: 가방 (ws_icon::DEFAULT_GLYPH)
    Icon { code: 0xE821, name: "ws-default", paths: &[(Paint::Stroke, "M3 4.75h10a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5H3a1.5 1.5 0 0 1-1.5-1.5v-6A1.5 1.5 0 0 1 3 4.75z"), (Paint::Stroke, "M5.75 4.75v-1A1.25 1.25 0 0 1 7 2.5h2a1.25 1.25 0 0 1 1.25 1.25v1M1.5 8.75h13")] },
    // 기간: 日·月·年 (글자 모양을 같은 선으로)
    Icon { code: 0x65E5, name: "ws-day", paths: &[(Paint::Stroke, "M4 2.5h8v11H4zM4 8h8")] },
    Icon { code: 0x6708, name: "ws-month", paths: &[(Paint::Stroke, "M5.5 2.5h6v10.25a1 1 0 0 1-1 1h-1"), (Paint::Stroke, "M5.5 2.5v7c0 2-.75 3.25-2.25 4.25M5.5 6h6M5.5 9.25h6")] },
    Icon { code: 0x5E74, name: "ws-year", paths: &[(Paint::Stroke, "M6.25 1.75 4.5 4.75M5.5 4h8M5 7.5h7.5M5 7.5v3.5M2 11h12M8.75 4v10.25")] },
    // 업무
    Icon { code: 0xEADF, name: "ws-project", paths: &[(Paint::Stroke, "M3.25 2.75h9.5a1.5 1.5 0 0 1 1.5 1.5v7.5a1.5 1.5 0 0 1-1.5 1.5h-9.5a1.5 1.5 0 0 1-1.5-1.5v-7.5a1.5 1.5 0 0 1 1.5-1.5z"), (Paint::Stroke, "M4.75 5.75h3.5M6.5 8h4M9 10.25h2.5")] },
    Icon { code: 0xE8EC, name: "ws-coupon", paths: &[(Paint::Stroke, "M2.25 4.25h11.5V6.5a1.5 1.5 0 0 0 0 3v2.25H2.25V9.5a1.5 1.5 0 0 0 0-3z"), (Paint::Stroke, "M9.75 4.75v.5M9.75 7.75v.5M9.75 10.75v.5")] },
    Icon { code: 0xE7C1, name: "ws-campaign", paths: &[(Paint::Stroke, "M2.25 6.25v3.5h2.5L11 13V3L4.75 6.25z"), (Paint::Stroke, "M4.75 9.75 5.5 13h1.75L6.75 10.5M13.5 6.25v3.5")] },
    Icon { code: 0xE789, name: "ws-marketing", paths: &[(Paint::Stroke, "M1.75 8A6.25 6.25 0 1 0 14.25 8A6.25 6.25 0 1 0 1.75 8Z"), (Paint::Stroke, "M5 8A3 3 0 1 0 11 8A3 3 0 1 0 5 8Z"), (Paint::Fill, "M7 8A1 1 0 1 0 9 8A1 1 0 1 0 7 8Z")] },
    Icon { code: 0xE8EF, name: "ws-accounting", paths: &[(Paint::Stroke, "M4 1.75h8a1.5 1.5 0 0 1 1.5 1.5v9.5a1.5 1.5 0 0 1-1.5 1.5H4a1.5 1.5 0 0 1-1.5-1.5v-9.5A1.5 1.5 0 0 1 4 1.75z"), (Paint::Stroke, "M5.25 4.75h5.5M5.5 8h.25M7.875 8h.25M10.25 8h.25M5.5 11h.25M7.875 11h.25M10.25 11h.25")] },
    Icon { code: 0xEAFC, name: "ws-sales", paths: &[(Paint::Stroke, "M2.25 2.25v11.5h11.5"), (Paint::Stroke, "M4.75 10.5 7.5 7.5l2 2 3.75-4.25M10.75 5.25h2.5v2.5")] },
    Icon { code: 0xEB05, name: "ws-analytics", paths: &[(Paint::Stroke, "M7.25 3.25A5.5 5.5 0 1 0 12.75 8.75H7.25z"), (Paint::Stroke, "M9.25 1.75A5 5 0 0 1 14.25 6.75H9.25z")] },
    Icon { code: 0xE9F9, name: "ws-report", paths: &[(Paint::Stroke, "M4 1.75h5l3.5 3.5v7.5a1.5 1.5 0 0 1-1.5 1.5H4a1.5 1.5 0 0 1-1.5-1.5v-9.5A1.5 1.5 0 0 1 4 1.75z"), (Paint::Stroke, "M9 1.75v3.5h3.5M5.5 12v-1.75M8 12V8.5M10.5 12v-2.5")] },
    Icon { code: 0xE9D5, name: "ws-todo", paths: &[(Paint::Stroke, "M2 4.5l1.25 1.25L5.5 3.25M2 10.5l1.25 1.25 2.25-2.5"), (Paint::Stroke, "M8 4.75h6M8 10.75h6")] },
    Icon { code: 0xE8C7, name: "ws-payment", paths: &[(Paint::Stroke, "M3 3.25h10a1.5 1.5 0 0 1 1.5 1.5v6.5a1.5 1.5 0 0 1-1.5 1.5H3a1.5 1.5 0 0 1-1.5-1.5v-6.5A1.5 1.5 0 0 1 3 3.25z"), (Paint::Stroke, "M1.5 6.5h13M4 10h2.5")] },
    Icon { code: 0xE825, name: "ws-finance", paths: &[(Paint::Stroke, "M2 6.25 8 2.5l6 3.75z"), (Paint::Stroke, "M3.75 8.25v3.5M6.5 8.25v3.5M9.5 8.25v3.5M12.25 8.25v3.5M2 13.75h12")] },
    Icon { code: 0xE7BF, name: "ws-order", paths: &[(Paint::Stroke, "M2.25 4.75 8 2l5.75 2.75v6.5L8 14l-5.75-2.75z"), (Paint::Stroke, "M2.25 4.75 8 7.5l5.75-2.75M8 7.5V14")] },
    Icon { code: 0xE7B8, name: "ws-stock", paths: &[(Paint::Stroke, "M1.75 13.75V5.75L8 2.25l6.25 3.5v8"), (Paint::Stroke, "M4.75 13.75v-5.5h6.5v5.5M4.75 11h6.5")] },
    Icon { code: 0xE77B, name: "ws-customer", paths: &[(Paint::Stroke, "M5.25 5A2.75 2.75 0 1 0 10.75 5A2.75 2.75 0 1 0 5.25 5Z"), (Paint::Stroke, "M2.75 14c.5-2.9 2.5-4.5 5.25-4.5s4.75 1.6 5.25 4.5")] },
    Icon { code: 0xE902, name: "ws-team", paths: &[(Paint::Stroke, "M6 5A2 2 0 1 0 10 5A2 2 0 1 0 6 5Z"), (Paint::Stroke, "M2 7A1.5 1.5 0 1 0 5 7A1.5 1.5 0 1 0 2 7ZM11 7A1.5 1.5 0 1 0 14 7A1.5 1.5 0 1 0 11 7Z"), (Paint::Stroke, "M4.5 13.25c.35-2.25 1.6-3.5 3.5-3.5s3.15 1.25 3.5 3.5M1.25 12.5c.2-1.5 1-2.35 2.25-2.5M14.75 12.5c-.2-1.5-1-2.35-2.25-2.5")] },
    Icon { code: 0xE8F2, name: "ws-meeting", paths: &[(Paint::Stroke, "M3.25 2.75h5.5a1.5 1.5 0 0 1 1.5 1.5v3a1.5 1.5 0 0 1-1.5 1.5H6L3.75 10.5V8.75h-.5a1.5 1.5 0 0 1-1.5-1.5v-3a1.5 1.5 0 0 1 1.5-1.5z"), (Paint::Stroke, "M12.25 6h.5a1.5 1.5 0 0 1 1.5 1.5v3a1.5 1.5 0 0 1-1.5 1.5h-.5v1.75L10 12H7.75a1.5 1.5 0 0 1-1.5-1.5")] },
    Icon { code: 0xE8BD, name: "ws-support", paths: &[(Paint::Stroke, "M3 9V7.75a5 5 0 0 1 10 0V9"), (Paint::Stroke, "M2.75 8.75h2v3.75H3.5a.75.75 0 0 1-.75-.75zM13.25 8.75h-2v3.75h1.25a.75.75 0 0 0 .75-.75z"), (Paint::Stroke, "M12.5 12.5c0 .9-.75 1.5-2 1.5H8.75")] },
    Icon { code: 0xEA80, name: "ws-idea", paths: &[(Paint::Stroke, "M5.75 10.75C4.4 9.85 3.5 8.4 3.5 6.75a4.5 4.5 0 0 1 9 0c0 1.65-.9 3.1-2.25 4v1h-4.5z"), (Paint::Stroke, "M6.25 14h3.5")] },
    Icon { code: 0xE823, name: "ws-deadline", paths: &[(Paint::Stroke, "M4 1.75h8M4 14.25h8"), (Paint::Stroke, "M5 1.75v2.5L8 8l3-3.75v-2.5M5 14.25v-2.5L8 8l3 3.75v2.5")] },
    Icon { code: 0xE945, name: "ws-urgent", paths: &[(Paint::Stroke, "M8 2.25 14.25 13.25H1.75z"), (Paint::Stroke, "M8 6.25v3.25"), (Paint::Fill, "M7.15 11.4A0.85 0.85 0 1 0 8.85 11.4A0.85 0.85 0 1 0 7.15 11.4Z")] },
    // 일상
    Icon { code: 0xE80F, name: "ws-home", paths: &[(Paint::Stroke, "M2 7.25 8 2.25l6 5"), (Paint::Stroke, "M3.75 6v7.5h8.5V6M6.75 13.5V10h2.5v3.5")] },
    Icon { code: 0xE8A5, name: "ws-document", paths: &[(Paint::Stroke, "M4 1.75h5l3.5 3.5v7.5a1.5 1.5 0 0 1-1.5 1.5H4a1.5 1.5 0 0 1-1.5-1.5v-9.5A1.5 1.5 0 0 1 4 1.75z"), (Paint::Stroke, "M9 1.75v3.5h3.5M5.25 8.5h5.5M5.25 11.25h4")] },
    Icon { code: 0xE8B9, name: "ws-picture", paths: &[(Paint::Stroke, "M3.25 2.75h9.5a1.5 1.5 0 0 1 1.5 1.5v7.5a1.5 1.5 0 0 1-1.5 1.5h-9.5a1.5 1.5 0 0 1-1.5-1.5v-7.5a1.5 1.5 0 0 1 1.5-1.5z"), (Paint::Stroke, "M1.75 11.25 5.25 8l3 2.75 2-1.75 4 3.25"), (Paint::Stroke, "M9.5 5.75A1.25 1.25 0 1 0 12 5.75A1.25 1.25 0 1 0 9.5 5.75Z")] },
    Icon { code: 0xE8D6, name: "ws-music", paths: &[(Paint::Stroke, "M6 12V3.5L13 2.25v8M6 6l7-1.25"), (Paint::Stroke, "M2.5 12A1.75 1.75 0 1 0 6 12A1.75 1.75 0 1 0 2.5 12ZM9.5 10.25A1.75 1.75 0 1 0 13 10.25A1.75 1.75 0 1 0 9.5 10.25Z")] },
    Icon { code: 0xE714, name: "ws-video", paths: &[(Paint::Stroke, "M3 4h6.5A1.5 1.5 0 0 1 11 5.5v5a1.5 1.5 0 0 1-1.5 1.5H3a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 3 4z"), (Paint::Stroke, "M11 7.25 14.5 5.5v5L11 8.75")] },
    Icon { code: 0xE896, name: "ws-download", paths: &[(Paint::Stroke, "M8 2v8M4.75 6.75 8 10l3.25-3.25M2.75 13.5h10.5")] },
    Icon { code: 0xE943, name: "ws-code", paths: &[(Paint::Stroke, "M5 4.25 1.75 8 5 11.75M11 4.25 14.25 8 11 11.75M9.25 2.75l-2.5 10.5")] },
    Icon { code: 0xE7FC, name: "ws-game", paths: &[(Paint::Stroke, "M5 4.5h6a3.25 3.25 0 0 1 3.2 3.8l-.45 2.4a1.75 1.75 0 0 1-3.05.8L9.75 10.25h-3.5L5.3 11.5a1.75 1.75 0 0 1-3.05-.8L1.8 8.3A3.25 3.25 0 0 1 5 4.5z"), (Paint::Stroke, "M5 6.5v2.5M3.75 7.75h2.5M10.5 7h.25M11.75 8.5H12")] },
    Icon { code: 0xE774, name: "ws-globe", paths: &[(Paint::Stroke, "M1.75 8A6.25 6.25 0 1 0 14.25 8A6.25 6.25 0 1 0 1.75 8Z"), (Paint::Stroke, "M8 1.75C6.25 3.5 5.4 5.6 5.4 8s.85 4.5 2.6 6.25M8 1.75c1.75 1.75 2.6 3.85 2.6 6.25s-.85 4.5-2.6 6.25M1.75 8h12.5")] },
    Icon { code: 0xE716, name: "ws-people", paths: &[(Paint::Stroke, "M3.75 5.5A2.25 2.25 0 1 0 8.25 5.5A2.25 2.25 0 1 0 3.75 5.5Z"), (Paint::Stroke, "M1.75 13.5c.4-2.4 2.1-3.75 4.25-3.75s3.85 1.35 4.25 3.75M10.25 3.4a2.25 2.25 0 1 1 .5 4.4M11.75 9.9c1.3.4 2.15 1.6 2.5 3.6")] },
    Icon { code: 0xE715, name: "ws-mail", paths: &[(Paint::Stroke, "M3 3.5h10a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5H3a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 3 3.5z"), (Paint::Stroke, "M2 4.75 8 9l6-4.25")] },
    Icon { code: 0xE787, name: "ws-calendar", paths: &[(Paint::Stroke, "M3.25 3h9.5a1.5 1.5 0 0 1 1.5 1.5v8.25a1.5 1.5 0 0 1-1.5 1.5h-9.5a1.5 1.5 0 0 1-1.5-1.5V4.5A1.5 1.5 0 0 1 3.25 3z"), (Paint::Stroke, "M1.75 6.5h12.5M5.25 1.75v2.5M10.75 1.75v2.5M5 9.25h.5M7.75 9.25h.5M10.5 9.25h.5M5 11.75h.5M7.75 11.75h.5")] },
    Icon { code: 0xE719, name: "ws-shop", paths: &[(Paint::Stroke, "M1.75 2.5h1.75l1.75 7.75h7.25l1.5-5.5H4.25"), (Paint::Stroke, "M5.25 12.75A1 1 0 1 0 7.25 12.75A1 1 0 1 0 5.25 12.75ZM10.25 12.75A1 1 0 1 0 12.25 12.75A1 1 0 1 0 10.25 12.75Z")] },
    Icon { code: 0xE7BE, name: "ws-study", paths: &[(Paint::Stroke, "M8 4.25C6.5 3 4.5 2.75 1.75 3v9.5c2.75-.25 4.75 0 6.25 1.25 1.5-1.25 3.5-1.5 6.25-1.25V3C11.5 2.75 9.5 3 8 4.25z"), (Paint::Stroke, "M8 4.25v9.5")] },
    Icon { code: 0xEB51, name: "ws-heart", paths: &[(Paint::Stroke, "M8 13.5S2 10 2 6.25a3 3 0 0 1 6-1.25 3 3 0 0 1 6 1.25C14 10 8 13.5 8 13.5z")] },
    Icon { code: 0xE734, name: "ws-star", paths: &[(Paint::Stroke, "M8 2 9.53 6.15 13.94 6.32 10.47 9.05 11.67 13.31 8 10.85 4.33 13.31 5.53 9.05 2.06 6.32 6.47 6.15z")] },
    Icon { code: 0xE753, name: "ws-cloud", paths: &[(Paint::Stroke, "M4.75 12.75h7a2.75 2.75 0 0 0 .1-5.5 4.25 4.25 0 0 0-8.1-.9A3.25 3.25 0 0 0 4.75 12.75z")] },
];

/// 그 번호의 사카두 아이콘. 없으면 None (그리는 쪽이 글꼴로 그린다)
pub fn icon(code: u16) -> Option<&'static Icon> {
    ICONS.iter().find(|i| i.code == code)
}

/// 앱 로고 (docs/design-rules.md 5.3): 채운 폴더를 번개 모양 틈 하나가 가른다. 판은 LOGO_VIEW × LOGO_VIEW.
/// 그리는 쪽은 `LOGO_FOLDER`를 칠하되, `LOGO_GAP` 선을 `LOGO_GAP_W` 굵기(뾰족한 이음, 잘린 끝)로 넓힌 자리를 빼고 칠한다.
/// 틈 선은 폴더 밖에서 시작해 폴더 밖에서 끝난다. 폴더의 가로·세로 변과 틈의 가로 마디는 정수 좌표라,
/// 판의 왼쪽 위를 화소 경계에 맞춰 24로 그리면 그 가장자리가 번지지 않는다
pub const LOGO_VIEW: f32 = 24.0;
/// 로고의 폴더 (채움)
pub const LOGO_FOLDER: &str = "M2 6.5A2.5 2.5 0 0 1 4.5 4H9l2 2h8.5A2.5 2.5 0 0 1 22 8.5v9a2.5 2.5 0 0 1-2.5 2.5h-15A2.5 2.5 0 0 1 2 17.5z";
/// 로고의 번개 틈 (선의 가운데 길)
pub const LOGO_GAP: &str = "M19.5 1.5 10.5 12H13.5L4.5 22.5";
/// 번개 틈의 폭 (판 단위)
pub const LOGO_GAP_W: f32 = 2.0;

/// 판 위의 점
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

/// 경로 조각. 곡선은 모두 3차 베지어로 바꿔 둔다 (2차 곡선, 원호 포함)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seg {
    Move(Pt),
    Line(Pt),
    Cubic(Pt, Pt, Pt),
    Close,
}

/// SVG 경로 글(`d`)을 조각 목록으로 읽는다. 명령 M L H V C S Q T A Z (소문자는 상대 좌표).
/// 읽을 수 없는 글이면 몇 번째 글자에서 막혔는지 알린다
pub fn parse(d: &str) -> Result<Vec<Seg>, String> {
    let mut p = Parser { s: d.as_bytes(), i: 0 };
    let mut out = Vec::new();
    let (mut cur, mut start) = (Pt { x: 0.0, y: 0.0 }, Pt { x: 0.0, y: 0.0 });
    // 바로 앞 곡선의 두 번째 조절점 (S, T가 거울로 비춘다)
    let (mut last_c, mut last_q): (Option<Pt>, Option<Pt>) = (None, None);
    let mut cmd = 0u8;
    loop {
        p.skip_sep();
        let Some(&b) = p.s.get(p.i) else { break };
        if b.is_ascii_alphabetic() {
            cmd = b;
            p.i += 1;
        } else if cmd == 0 {
            return Err(format!("{}: 명령이 없다", p.i));
        } else if cmd == b'M' || cmd == b'm' {
            // M 뒤에 이어지는 좌표 쌍은 L로 읽는다
            cmd = if cmd == b'M' { b'L' } else { b'l' };
        } else if cmd == b'Z' || cmd == b'z' {
            return Err(format!("{}: Z 뒤에 숫자", p.i));
        }
        let rel = cmd.is_ascii_lowercase();
        let at = |p: &mut Parser, base: Pt| -> Result<Pt, String> {
            let (x, y) = (p.num()?, p.num()?);
            Ok(if rel { Pt { x: base.x + x, y: base.y + y } } else { Pt { x, y } })
        };
        let (mut c2, mut q1) = (None, None);
        match cmd.to_ascii_uppercase() {
            b'M' => {
                cur = at(&mut p, cur)?;
                start = cur;
                out.push(Seg::Move(cur));
            }
            b'L' => {
                cur = at(&mut p, cur)?;
                out.push(Seg::Line(cur));
            }
            b'H' => {
                let x = p.num()?;
                cur.x = if rel { cur.x + x } else { x };
                out.push(Seg::Line(cur));
            }
            b'V' => {
                let y = p.num()?;
                cur.y = if rel { cur.y + y } else { y };
                out.push(Seg::Line(cur));
            }
            b'C' | b'S' => {
                let a = if cmd.eq_ignore_ascii_case(&b'C') {
                    at(&mut p, cur)?
                } else {
                    last_c.map_or(cur, |l| Pt { x: 2.0 * cur.x - l.x, y: 2.0 * cur.y - l.y })
                };
                let b2 = at(&mut p, cur)?;
                let e = at(&mut p, cur)?;
                out.push(Seg::Cubic(a, b2, e));
                c2 = Some(b2);
                cur = e;
            }
            b'Q' | b'T' => {
                let q = if cmd.eq_ignore_ascii_case(&b'Q') {
                    at(&mut p, cur)?
                } else {
                    last_q.map_or(cur, |l| Pt { x: 2.0 * cur.x - l.x, y: 2.0 * cur.y - l.y })
                };
                let e = at(&mut p, cur)?;
                out.push(quad(cur, q, e));
                q1 = Some(q);
                cur = e;
            }
            b'A' => {
                let (rx, ry, rot) = (p.num()?, p.num()?, p.num()?);
                let (large, sweep) = (p.flag()?, p.flag()?);
                let e = at(&mut p, cur)?;
                arc(&mut out, cur, rx, ry, rot, large, sweep, e);
                cur = e;
            }
            b'Z' => {
                out.push(Seg::Close);
                cur = start;
            }
            _ => return Err(format!("{}: 모르는 명령 {}", p.i - 1, cmd as char)),
        }
        last_c = c2;
        last_q = q1;
    }
    match out.first() {
        None => Err("비어 있다".into()),
        Some(Seg::Move(_)) => Ok(out),
        Some(_) => Err("M으로 시작하지 않는다".into()),
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn skip_sep(&mut self) {
        while let Some(&b) = self.s.get(self.i) {
            if b == b',' || b.is_ascii_whitespace() {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    /// 숫자 하나: 부호, 소수점, 지수. "1.5.5"는 1.5와 .5 둘이다 (SVG 규칙)
    fn num(&mut self) -> Result<f32, String> {
        self.skip_sep();
        let from = self.i;
        let s = self.s;
        let mut j = self.i;
        if matches!(s.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let mut dot = false;
        let mut digits = false;
        while let Some(&b) = s.get(j) {
            if b.is_ascii_digit() {
                digits = true;
            } else if b == b'.' && !dot {
                dot = true;
            } else {
                break;
            }
            j += 1;
        }
        if digits && matches!(s.get(j), Some(b'e' | b'E')) {
            let mut k = j + 1;
            if matches!(s.get(k), Some(b'+' | b'-')) {
                k += 1;
            }
            if s.get(k).is_some_and(u8::is_ascii_digit) {
                while s.get(k).is_some_and(u8::is_ascii_digit) {
                    k += 1;
                }
                j = k;
            }
        }
        if !digits {
            return Err(format!("{from}: 숫자가 있어야 한다"));
        }
        self.i = j;
        std::str::from_utf8(&s[from..j]).ok().and_then(|t| t.parse().ok()).ok_or_else(|| format!("{from}: 숫자를 읽지 못했다"))
    }

    /// 원호의 0/1 깃발 (붙여 써도 된다: "a1 1 0 01 1 1")
    fn flag(&mut self) -> Result<bool, String> {
        self.skip_sep();
        let r = match self.s.get(self.i) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(format!("{}: 0이나 1이어야 한다", self.i)),
        };
        self.i += 1;
        Ok(r)
    }
}

/// 2차 곡선을 같은 모양의 3차 곡선으로
fn quad(p0: Pt, q: Pt, e: Pt) -> Seg {
    let k = 2.0 / 3.0;
    Seg::Cubic(Pt { x: p0.x + k * (q.x - p0.x), y: p0.y + k * (q.y - p0.y) }, Pt { x: e.x + k * (q.x - e.x), y: e.y + k * (q.y - e.y) }, e)
}

/// SVG 원호(끝점 표기)를 90도 이하 조각의 3차 곡선들로 (SVG 1.1 부록 F.6의 계산)
#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<Seg>, p0: Pt, rx: f32, ry: f32, rot_deg: f32, large: bool, sweep: bool, p1: Pt) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || (p0.x == p1.x && p0.y == p1.y) {
        if p0 != p1 {
            out.push(Seg::Line(p1));
        }
        return;
    }
    let (sin, cos) = rot_deg.to_radians().sin_cos();
    // 1. 회전을 푼 좌표계에서 두 끝점의 가운데로부터의 거리
    let (dx, dy) = ((p0.x - p1.x) / 2.0, (p0.y - p1.y) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    // 반지름이 모자라면 키운다
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let k = lambda.sqrt();
        rx *= k;
        ry *= k;
    }
    // 2. 중심
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = if den == 0.0 { 0.0 } else { (num / den).sqrt() };
    if large == sweep {
        co = -co;
    }
    let (cx1, cy1) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (cos * cx1 - sin * cy1 + (p0.x + p1.x) / 2.0, sin * cx1 + cos * cy1 + (p0.y + p1.y) / 2.0);
    // 3. 시작 각과 쓸어 가는 각
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_nan() { 0.0 } else { a }
    };
    let (ux, uy) = ((x1 - cx1) / rx, (y1 - cy1) / ry);
    let (vx, vy) = ((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let theta = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    // 4. 90도 이하 조각마다 3차 곡선 하나
    // 꼭 90도인 조각이 부동소수 오차로 둘로 나뉘지 않게 조금 덜어 센다
    let n = (delta.abs() / std::f32::consts::FRAC_PI_2 - 1e-4).ceil().max(1.0) as usize;
    let step = delta / n as f32;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |a: f32| {
        let (s, c) = a.sin_cos();
        let (x, y) = (rx * c, ry * s);
        Pt { x: cx + cos * x - sin * y, y: cy + sin * x + cos * y }
    };
    let tangent = |a: f32| {
        let (s, c) = a.sin_cos();
        let (x, y) = (-rx * s, ry * c);
        (cos * x - sin * y, sin * x + cos * y)
    };
    let mut a0 = theta;
    for i in 0..n {
        let a1 = a0 + step;
        let (s0, s1) = (at(a0), if i + 1 == n { p1 } else { at(a1) });
        let (d0, d1) = (tangent(a0), tangent(a1));
        out.push(Seg::Cubic(Pt { x: s0.x + t * d0.0, y: s0.y + t * d0.1 }, Pt { x: s1.x - t * d1.0, y: s1.y - t * d1.1 }, s1));
        a0 = a1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> Pt {
        Pt { x, y }
    }

    fn near(a: Pt, b: Pt) -> bool {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3
    }

    fn end(s: &Seg) -> Option<Pt> {
        match *s {
            Seg::Move(p) | Seg::Line(p) | Seg::Cubic(_, _, p) => Some(p),
            Seg::Close => None,
        }
    }

    #[test]
    fn reads_lines_absolute_and_relative() {
        let s = parse("M1 2L3 4l1-1H10h-2V7v1z").unwrap();
        assert_eq!(
            s,
            vec![
                Seg::Move(pt(1.0, 2.0)),
                Seg::Line(pt(3.0, 4.0)),
                Seg::Line(pt(4.0, 3.0)),
                Seg::Line(pt(10.0, 3.0)),
                Seg::Line(pt(8.0, 3.0)),
                Seg::Line(pt(8.0, 7.0)),
                Seg::Line(pt(8.0, 8.0)),
                Seg::Close,
            ]
        );
    }

    #[test]
    fn extra_pairs_after_move_are_lines() {
        assert_eq!(parse("m1 1 2 0 0 2").unwrap(), vec![Seg::Move(pt(1.0, 1.0)), Seg::Line(pt(3.0, 1.0)), Seg::Line(pt(3.0, 3.0))]);
    }

    #[test]
    fn reads_packed_numbers() {
        // 부호와 두 번째 소수점이 숫자를 가른다, 지수도 읽는다
        assert_eq!(parse("M.5.5-1-1L1e1,2E-1").unwrap(), vec![Seg::Move(pt(0.5, 0.5)), Seg::Line(pt(-1.0, -1.0)), Seg::Line(pt(10.0, 0.2))]);
    }

    #[test]
    fn subpath_after_close_starts_from_its_start() {
        let s = parse("M2 2h4zm1 1h1").unwrap();
        assert_eq!(s[3], Seg::Move(pt(3.0, 3.0)));
        assert_eq!(s[4], Seg::Line(pt(4.0, 3.0)));
    }

    #[test]
    fn smooth_curves_mirror_the_last_control_point() {
        let s = parse("M0 0C0 1 1 2 2 2S4 3 4 4").unwrap();
        assert_eq!(s[2], Seg::Cubic(pt(3.0, 2.0), pt(4.0, 3.0), pt(4.0, 4.0)));
        // 앞이 곡선이 아니면 S의 첫 조절점은 지금 점
        let s = parse("M0 0L1 1S2 2 3 3").unwrap();
        assert_eq!(s[2], Seg::Cubic(pt(1.0, 1.0), pt(2.0, 2.0), pt(3.0, 3.0)));
    }

    #[test]
    fn quadratics_become_cubics() {
        let s = parse("M0 0Q3 3 6 0T12 0").unwrap();
        assert_eq!(s[1], Seg::Cubic(pt(2.0, 2.0), pt(4.0, 2.0), pt(6.0, 0.0)));
        // T는 앞 조절점(3,3)을 (6,0)에 비춘 (9,-3)
        assert_eq!(s[2], Seg::Cubic(pt(8.0, -2.0), pt(10.0, -2.0), pt(12.0, 0.0)));
    }

    #[test]
    fn half_circle_arc_passes_through_the_far_point() {
        // (0,8)에서 (16,8)까지 반지름 8, 시계 방향(sweep=1, y가 아래로): 위쪽 (8,0)을 지난다
        let s = parse("M0 8A8 8 0 0 1 16 8").unwrap();
        assert_eq!(s.len(), 3, "반원은 90도 조각 둘");
        assert!(near(end(&s[1]).unwrap(), pt(8.0, 0.0)), "{:?}", s[1]);
        assert!(near(end(&s[2]).unwrap(), pt(16.0, 8.0)));
        // 반대 방향이면 아래쪽 (8,16)을 지난다
        let s = parse("M0 8A8 8 0 0 0 16 8").unwrap();
        assert!(near(end(&s[1]).unwrap(), pt(8.0, 16.0)));
    }

    #[test]
    fn small_arc_ends_exactly_at_its_end_point() {
        let s = parse("M4.75 2.25a1 1 0 0 0-1 1").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(end(&s[1]), Some(pt(3.75, 3.25)));
        // 사분원의 조절점은 반지름 × 0.5523 떨어진다
        if let Seg::Cubic(a, b, _) = s[1] {
            assert!(near(a, pt(4.75 - 0.5523, 2.25)), "{a:?}");
            assert!(near(b, pt(3.75, 3.25 - 0.5523)), "{b:?}");
        }
    }

    #[test]
    fn arc_with_too_small_radius_is_scaled_up() {
        // 반지름 1로는 (0,0)~(4,0)을 이을 수 없다: 반지름 2의 반원이 된다
        let s = parse("M0 0A1 1 0 0 1 4 0").unwrap();
        assert!(near(end(&s[1]).unwrap(), pt(2.0, -2.0)), "{:?}", s[1]);
    }

    #[test]
    fn arc_flags_can_be_packed() {
        assert_eq!(parse("M0 0a1 1 0 01 2 0").unwrap().len(), 3);
    }

    #[test]
    fn rejects_broken_paths() {
        assert!(parse("").is_err());
        assert!(parse("L1 1").is_err());
        assert!(parse("1 1").is_err());
        assert!(parse("M1").is_err());
        assert!(parse("M1 1X2").is_err());
        assert!(parse("M0 0A1 1 0 2 0 1 1").is_err());
        assert!(parse("M0 0Z1").is_err());
    }

    /// 표의 모든 아이콘이 읽히고, 판(16 × 16) 안에서 선 굵기의 절반 이상 안쪽에 있다 (선이 잘리지 않게)
    #[test]
    fn every_icon_parses_and_fits_its_board() {
        let half = STROKE / 2.0;
        for i in ICONS {
            assert!(!i.paths.is_empty(), "{}", i.name);
            for (_, d) in i.paths {
                let segs = parse(d).unwrap_or_else(|e| panic!("{}: {e}", i.name));
                for s in &segs {
                    let pts: Vec<Pt> = match *s {
                        Seg::Move(p) | Seg::Line(p) => vec![p],
                        Seg::Cubic(a, b, p) => vec![a, b, p],
                        Seg::Close => vec![],
                    };
                    for p in pts {
                        assert!(p.x >= half && p.x <= VIEW - half && p.y >= half && p.y <= VIEW - half, "{}: {p:?} 판 밖", i.name);
                    }
                }
            }
        }
    }

    /// 작업 공간 그림: 고를 수 있는 기본 그림 40개와 가방이 모두 표에 있고, 이름이 저장 이름과 짝이 맞는다 (#181, 5.3)
    #[test]
    fn every_workspace_icon_is_drawn() {
        for (id, label, code) in crate::ws_icon::BUILTIN {
            let i = icon(code).unwrap_or_else(|| panic!("{id}({label}): 그림 없음"));
            assert_eq!(i.name, format!("ws-{id}"), "{label}");
        }
        assert_eq!(icon(crate::ws_icon::DEFAULT_GLYPH).map(|i| i.name), Some("ws-default"));
    }

    #[test]
    fn codes_and_names_are_unique() {
        for (n, a) in ICONS.iter().enumerate() {
            for b in &ICONS[n + 1..] {
                assert!(a.code != b.code, "번호 겹침: {} {}", a.name, b.name);
                assert!(a.name != b.name, "이름 겹침: {}", a.name);
            }
        }
    }

    /// 조각들의 점 (곡선은 끝점만), Close는 그 경로의 시작점으로
    fn corners(segs: &[Seg]) -> Vec<Pt> {
        let mut out = Vec::new();
        let mut start = pt(0.0, 0.0);
        for s in segs {
            match *s {
                Seg::Move(p) => {
                    start = p;
                    out.push(p);
                }
                Seg::Line(p) | Seg::Cubic(_, _, p) => out.push(p),
                Seg::Close => out.push(start),
            }
        }
        out
    }

    /// 로고: 폴더는 판의 사방 1 안쪽에 있고, 번개 틈은 폴더 위 바깥에서 시작해 아래 바깥에서 끝난다 (틈이 폴더를 다 가른다)
    #[test]
    fn logo_fits_its_board_and_the_gap_crosses_the_folder() {
        let folder = parse(LOGO_FOLDER).unwrap();
        let mut all = Vec::new();
        for s in &folder {
            match *s {
                Seg::Move(p) | Seg::Line(p) => all.push(p),
                Seg::Cubic(a, b, p) => all.extend([a, b, p]),
                Seg::Close => {}
            }
        }
        for p in &all {
            assert!(p.x >= 1.0 && p.x <= LOGO_VIEW - 1.0 && p.y >= 1.0 && p.y <= LOGO_VIEW - 1.0, "{p:?} 판 밖");
        }
        let top = all.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let bottom = all.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let gap = corners(&parse(LOGO_GAP).unwrap());
        let (first, last) = (gap[0], gap[gap.len() - 1]);
        assert!(first.y + LOGO_GAP_W / 2.0 < top, "틈이 폴더 위에서 시작하지 않는다: {first:?}");
        assert!(last.y - LOGO_GAP_W / 2.0 > bottom, "틈이 폴더 아래에서 끝나지 않는다: {last:?}");
        assert!(gap.iter().all(|p| p.x >= 0.0 && p.x <= LOGO_VIEW && p.y >= 0.0 && p.y <= LOGO_VIEW), "틈이 판 밖");
    }

    /// 로고의 가로·세로 변은 정수 좌표 위에 있다 (24로 그릴 때 화소 경계에 맞게)
    #[test]
    fn logo_straight_edges_sit_on_whole_numbers() {
        let whole = |v: f32| (v - v.round()).abs() < 1e-4;
        for d in [LOGO_FOLDER, LOGO_GAP] {
            let c = corners(&parse(d).unwrap());
            let mut straight = 0;
            for w in c.windows(2) {
                let (a, b) = (w[0], w[1]);
                if a.y == b.y && a.x != b.x {
                    assert!(whole(a.y), "{d}: 가로 변 y={}", a.y);
                    straight += 1;
                } else if a.x == b.x && a.y != b.y {
                    assert!(whole(a.x), "{d}: 세로 변 x={}", a.x);
                    straight += 1;
                }
            }
            assert!(straight > 0, "{d}: 가로·세로 변이 없다");
        }
    }

    #[test]
    fn stroke_follows_size_but_not_below_the_floor() {
        assert_eq!(stroke_width(16.0), STROKE);
        assert_eq!(stroke_width(12.0), 1.125);
        assert_eq!(stroke_width(10.0), MIN_STROKE);
        assert_eq!(stroke_width(6.0), MIN_STROKE);
        assert_eq!(stroke_width(32.0), 3.0);
    }
}
