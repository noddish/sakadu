//! 사카두 맥 앱(Swift 화면)과 Rust 공용 코드(`sakadu`) 사이의 얇은 C 연결부.
//!
//! 원칙
//! - 화면은 Swift가, 판단과 저장 형식은 Rust가 맡는다. 여기는 둘을 잇기만 하고 규칙을 새로 두지 않는다.
//! - 큰 목록(폴더 항목)은 Rust 메모리에 둔 채로 C 배열을 빌려준다: Swift는 보이는 줄만 읽고, 이름을 복사해 두지 않는다.
//! - Rust가 만든 것은 Rust가 푼다: `*_free` 함수로 돌려받는다. 빌려준 포인터는 그 묶음을 풀기 전까지만 쓴다.
//! - 글자는 모두 UTF-8, 끝에 NUL. 맥 파일 이름은 디스크에 적힌 그대로(NFD일 수 있다) 넘긴다: 경로로 다시 쓰기 때문이다.
//!
//! 머리 파일: `mac-app/Sources/SakaduBridge/include/sakadu_bridge.h` (함수를 더하거나 바꾸면 함께 고친다)

mod links;
mod update;

use sakadu::favorites::{self, Favorite, Row};
use sakadu::listing::Entry;
use sakadu::palette;
use sakadu::pane::{self, Arrange};
use sakadu::search;
use sakadu::session::{self, Session};
use sakadu::workspaces;
use sakadu::ws_icon;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::sync::{Arc, Mutex};

/// 항목 표시: 폴더
pub const SAKADU_ENTRY_DIR: u32 = 1;
/// 항목 표시: 숨김 (점으로 시작하거나 Finder 숨김 표시)
pub const SAKADU_ENTRY_HIDDEN: u32 = 2;
/// 항목 표시: 이 폴더에서 맨 위에 고정한 항목
pub const SAKADU_ENTRY_TOP: u32 = 4;

/// 폴더 항목 하나 (C 배열의 한 칸)
#[repr(C)]
pub struct SakaduEntry {
    /// 디스크에 적힌 이름 그대로 (묶음을 풀 때까지 유효)
    pub name: *const c_char,
    /// 바이트 (폴더는 0)
    pub size: u64,
    /// 고친 시각, 1970-01-01 UTC부터 초. 모르면 0
    pub modified: i64,
    /// 만든 시각, 1970-01-01 UTC부터 초. 모르면 0 (압축 파일 안)
    pub created: i64,
    /// 항목 자체의 파일 번호 (inode). 모르면 0
    pub file_id: u64,
    /// SAKADU_ENTRY_* 비트
    pub flags: u32,
    /// 트리에서 펼친 하위 항목의 전체 경로. 보는 폴더의 항목이면 null
    pub target: *const c_char,
    pub depth: u8,
    pub expanded: bool,
}

/// 한 폴더와 펼친 하위 폴더들. 고정·분류·정렬·거르기와 트리 순서는 Windows와 같은 Tab이 정한다
pub struct SakaduListing {
    tab: pane::Tab,
    /// tab.entries와 같은 차례의 이름과 하위 항목의 경로. 하위 목록을 이어 붙일 때만 늘어난다
    strings: Vec<(CString, Option<CString>)>,
    view: Vec<SakaduEntry>,
    /// 분류 묶음: view에서 시작하는 자리, 개수, 머리글 (분류를 끄면 비어 있다)
    sections: Vec<(usize, usize, CString)>,
    /// 숨김이라 목록에서 뺀 항목들의 이름 (pane::top_key 꼴): 고정을 손댈 때 '지금 있는 이름'에 함께 넣는다
    hidden: Vec<String>,
    /// 숨김이라 목록에서 뺀 폴더들: 사이드바 폴더 트리가 이 폴더의 하위 폴더를 고칠 때(sakadu_tree_observe) 함께 본다
    hidden_dirs: Vec<Entry>,
    /// 트리 보기에서 펼친 폴더마다 숨김이라 뺀 하위 항목의 이름 (pane::tree_key(폴더) → pane::top_key 꼴):
    /// 그 폴더의 고정을 손댈 때 '지금 있는 이름'에 함께 넣는다 (#180)
    sub_hidden: std::collections::HashMap<String, Vec<String>>,
    /// 묶인 폴더에서 본 Link 파일 목록에 섞은 범위 폴더들 (#168, Entry.part = 번호 + 1): 경로와 이름표
    parts: Vec<(CString, Option<CString>)>,
}

impl SakaduListing {
    /// path를 읽은 항목들로 만든다. 숨김을 보이지 않으면 숨김 항목을 뺀다. 그 폴더의 고정을 읽어 표시한다
    fn new(path: &str, items: Vec<Entry>, show_hidden: bool) -> SakaduListing {
        let (items, gone): (Vec<Entry>, Vec<Entry>) = items.into_iter().partition(|e| show_hidden || !e.is_hidden());
        let mut tab = pane::Tab::new(0, pane::Location::Dir(path.to_owned()));
        tab.in_archive = sakadu::archive_path::archive_of(path).is_some();
        tab.entries = items;
        let mut l = SakaduListing {
            tab,
            strings: Vec::new(),
            view: Vec::new(),
            sections: Vec::new(),
            hidden: gone.iter().map(|e| pane::top_key(&e.name_string())).collect(),
            hidden_dirs: gone.iter().filter(|e| e.is_dir()).cloned().collect(),
            sub_hidden: std::collections::HashMap::new(),
            parts: Vec::new(),
        };
        l.read_tops();
        l
    }

    /// 압축 파일 안의 가상 폴더는 고정하거나 트리에 넣지 않는다
    fn dir(&self) -> Option<&str> {
        if self.tab.in_archive { None } else { self.tab.loc.dir() }
    }

    /// 이 폴더와 펼쳐 둔 하위 폴더들의 고정을 파일에서 읽어 표시한다 (하위 폴더: #180). 다시 늘어놓아야 차례에 보인다
    fn read_tops(&mut self) {
        let Some(d) = self.dir() else {
            self.tab.set_tops(Default::default());
            self.tab.set_sub_tops(Default::default());
            return;
        };
        let all = sakadu::tops::Tops::load();
        self.tab.set_tops(all.keys(d));
        self.tab.set_sub_tops(sub_tops(&all, &self.tab, None));
    }

    /// 펼쳐 읽어 둔 하위 폴더 dir에 지금 있는 이름들 (숨김이라 뺀 것도). 읽지 않은 폴더면 None
    fn sub_present(&self, dir: &str) -> Option<std::collections::HashSet<String>> {
        let mut names = self.tab.children_names(dir)?;
        names.extend(self.sub_hidden.get(&pane::tree_key(dir)).into_iter().flatten().cloned());
        Some(names)
    }

    /// 지금 이 폴더에 있는 이름들 (숨김이라 뺀 것도): 고정을 손댈 때 없어진 이름을 치우는 데 쓴다
    fn present(&self) -> std::collections::HashSet<String> {
        self.tab.entries.iter().filter(|e| e.depth == 0 && e.zone == 0).map(|e| pane::top_key(&e.name_string())).chain(self.hidden.iter().cloned()).collect()
    }

    fn sort(&mut self, arrange: Arrange) {
        // 숨긴 항목은 폴더를 읽을 때 이미 뺐다
        self.tab.rebuild_view(arrange, true);
        self.sync_view();
    }

    fn sync_view(&mut self) {
        let tab = &self.tab;
        self.strings.extend(tab.entries[self.strings.len()..].iter().map(|e| (c_string(&e.name_string()), e.target.as_deref().map(c_string))));
        // 글자를 칠 때마다 다시 늘어놓으므로 표시 항목 배열은 비워서 다시 쓴다.
        self.view.clear();
        self.view.extend(tab.view.iter().enumerate().map(|(row, &i)| {
            let (name, target) = &self.strings[i as usize];
            let expanded = tab.tree_rows.get(row).is_some_and(|r| r.open);
            c_entry(&tab.entries[i as usize], name, target.as_ref(), expanded)
        }));
        self.sections = tab.sections.iter().map(|s| (s.start, s.len, c_string(&s.label))).collect();
    }
}

/// 탭이 펼쳐 둔 폴더마다 고정한 이름 (Tab::set_sub_tops에 넣는다, #180. Windows의 sub_tops_for와 같다).
/// extra는 곧 펼칠 폴더: 하위 항목이 들어오며 그 단계 맨 위에 놓이게 먼저 넣는다. 고정이 없는 폴더는 넣지 않는다
fn sub_tops(all: &sakadu::tops::Tops, tab: &pane::Tab, extra: Option<&str>) -> std::collections::HashMap<String, std::collections::HashSet<String>> {
    if tab.in_archive {
        return Default::default();
    }
    let dirs = tab.expanded.iter().map(|(k, d)| (k.clone(), d.as_str())).chain(extra.map(|d| (pane::tree_key(d), d)));
    dirs.map(|(k, d)| (k, all.keys(d))).filter(|(_, names)| !names.is_empty()).collect()
}

fn c_entry(e: &Entry, name: &CString, target: Option<&CString>, expanded: bool) -> SakaduEntry {
    let mut flags = 0;
    if e.is_dir() {
        flags |= SAKADU_ENTRY_DIR;
    }
    if e.is_hidden() {
        flags |= SAKADU_ENTRY_HIDDEN;
    }
    if e.top {
        flags |= SAKADU_ENTRY_TOP;
    }
    SakaduEntry {
        name: name.as_ptr(), size: e.size, modified: unix_secs(e.modified), created: unix_secs(e.created), file_id: e.file_id, flags,
        target: target.map_or(ptr::null(), |s| s.as_ptr()), depth: e.depth, expanded,
    }
}

/// FILETIME(1601년부터 100ns) → 유닉스 초
fn unix_secs(ft: u64) -> i64 {
    if ft == 0 { 0 } else { (ft / 10_000_000) as i64 - 11_644_473_600 }
}

/// 세션 파일의 정렬 값 그대로: 아래 네 비트는 정렬 기준(pane::OrderKey), 위 네 비트는 분류 방법(group::GroupKey)
fn sort_of(code: u8, desc: bool) -> Arrange {
    Arrange::from_code(code, desc)
}

/// C 문자열을 빌려 읽는다. null이거나 UTF-8이 아니면 None
///
/// # Safety
/// `s`는 null이거나 NUL로 끝나는 유효한 C 문자열이어야 한다
unsafe fn str_of<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    // SAFETY: 부르는 쪽이 NUL로 끝나는 유효한 문자열을 넘긴다
    unsafe { CStr::from_ptr(s) }.to_str().ok()
}

/// 문자열 `n`개 (읽지 못한 것은 뺀다)
///
/// # Safety
/// `list`는 null이거나 `n`개의 null 또는 NUL로 끝나는 문자열
unsafe fn texts(list: *const *const c_char, n: usize) -> Vec<String> {
    if list.is_null() {
        return Vec::new();
    }
    // SAFETY: 부르는 쪽이 n개의 유효한 포인터를 넘긴다
    (0..n).filter_map(|i| unsafe { str_of(*list.add(i)) }.map(str::to_string)).collect()
}

/// 즐겨찾기와 고정에 쓸 (경로, 폴더 여부). 한 경로라도 못 읽으면 번호가 어긋나지 않게 전체를 거절한다.
///
/// # Safety
/// `paths`와 `is_dirs`는 null이거나 각 n개, 각 경로는 null이거나 NUL로 끝나는 문자열
unsafe fn path_items(paths: *const *const c_char, is_dirs: *const bool, n: usize) -> Option<Vec<(String, bool)>> {
    if is_dirs.is_null() || (n > 0 && paths.is_null()) {
        return None;
    }
    (0..n)
        .map(|i| {
            // SAFETY: 위에서 null을 거르고 부르는 쪽이 두 배열을 n개씩 넘긴다
            let path = unsafe { str_of(*paths.add(i)) }?;
            Some((path.to_string(), unsafe { *is_dirs.add(i) }))
        })
        .collect()
}

/// NUL이 든 글자는 NUL 앞까지만 (맥 파일 이름·경로에는 NUL이 없다)
fn c_string(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|e| {
        let end = e.nul_position();
        CString::new(&s[..end]).unwrap_or_default()
    })
}

fn give_string(s: &str) -> *mut c_char {
    c_string(s).into_raw()
}

// ── 판 ─────────────────────────────────────────────────

/// Rust 공용 코드의 판 ("0.13.0"). 앱이 끝날 때까지 유효하다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_core_version() -> *const c_char {
    static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");
    VERSION.as_ptr().cast()
}

/// 이 연결부가 돌려준 글자를 푼다 (null이면 아무것도 하지 않는다)
///
/// # Safety
/// `s`는 이 라이브러리가 돌려준 글자여야 하고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: give_string이 into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { CString::from_raw(s) });
    }
}

// ── 디자인 (색·크기·글자·아이콘) ─────────────────────────
// 값의 단일 출처는 공용 코드다 (docs/design-rules.md): 색 palette, 크기 ui, 글자 단계 typo, 아이콘 icons.
// Windows와 같은 값을 맥 화면이 쓰게 꺼내 주기만 한다.

/// 색 하나 (sRGB, 0~1)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl From<palette::Color> for SakaduRgba {
    fn from(c: palette::Color) -> Self {
        SakaduRgba { r: c.r, g: c.g, b: c.b, a: c.a }
    }
}

/// 테마의 색 역할 (palette::Theme과 같은 이름. sunk는 palette::sunk: 칸이 여럿일 때 지금 칸이 아닌 칸의 면)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SakaduTheme {
    pub window: SakaduRgba,
    pub pane: SakaduRgba,
    pub sunk: SakaduRgba,
    pub strip: SakaduRgba,
    pub field: SakaduRgba,
    pub text: SakaduRgba,
    pub dim: SakaduRgba,
    pub faint: SakaduRgba,
    pub border: SakaduRgba,
    pub hover: SakaduRgba,
    pub sel: SakaduRgba,
    pub sel_text: SakaduRgba,
    pub sel_inactive: SakaduRgba,
    pub accent: SakaduRgba,
    pub accent_soft: SakaduRgba,
    pub thumb: SakaduRgba,
    pub pane_border: SakaduRgba,
    pub chip_text: SakaduRgba,
    pub focus: SakaduRgba,
    pub control: SakaduRgba,
    /// 함께 고른 탭의 바탕 (#159, `ui::paint::picked_fill`)
    pub picked: SakaduRgba,
}

fn theme_of(t: &palette::Theme) -> SakaduTheme {
    SakaduTheme {
        window: t.window.into(),
        pane: t.pane.into(),
        sunk: palette::sunk(t).into(),
        strip: t.strip.into(),
        field: t.field.into(),
        text: t.text.into(),
        dim: t.dim.into(),
        faint: t.faint.into(),
        border: t.border.into(),
        hover: t.hover.into(),
        sel: t.sel.into(),
        sel_text: t.sel_text.into(),
        sel_inactive: t.sel_inactive.into(),
        accent: t.accent.into(),
        accent_soft: t.accent_soft.into(),
        thumb: t.thumb.into(),
        pane_border: t.pane_border.into(),
        chip_text: t.chip_text.into(),
        focus: t.focus.into(),
        control: t.control.into(),
        picked: sakadu::ui::paint::picked_fill(t).into(),
    }
}

/// 맥이 테마에 알려 주는 것. 고대비 색은 넘기지 않는다: Windows 고대비 모드는 시스템 색으로 테마 전체를 바꾸지만,
/// 맥의 '대비 높이기'에는 그런 색 묶음이 없어 화면(Swift)이 글자·선만 더 진하게 한다
struct MacSystem {
    dark: bool,
    accent: Option<palette::Color>,
}

impl palette::System for MacSystem {
    fn prefers_dark(&self) -> bool {
        self.dark
    }
    fn high_contrast(&self) -> Option<[palette::Color; 7]> {
        None
    }
    fn accent(&self, _dark: bool) -> Option<palette::Color> {
        self.accent
    }
}

/// 밝게(dark false)·어둡게 테마의 색을 out에 적는다 (palette::Theme::resolve, Windows와 같은 규칙).
/// accent: 강조 색 키 (palette::ACCENTS: "blue", "green" …, "system"). null이면 기본 파랑, 모르는 키도 파랑.
/// system_accent: 맥의 강조 색. accent가 "system"일 때 쓴다 (a가 0이면 없는 것으로 본다)
///
/// # Safety
/// `accent`는 null이거나 NUL로 끝나는 문자열, `out`은 null이거나 쓸 수 있는 SakaduTheme 하나
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_theme(dark: bool, accent: *const c_char, system_accent: SakaduRgba, out: *mut SakaduTheme) {
    // SAFETY: 부르는 쪽이 null이거나 쓸 수 있는 자리를 넘긴다
    let Some(out) = (unsafe { out.as_mut() }) else { return };
    let key = unsafe { str_of(accent) }.unwrap_or("blue");
    let s = system_accent;
    let sys = MacSystem { dark, accent: (s.a > 0.0).then_some(palette::Color { r: s.r, g: s.g, b: s.b, a: 1.0 }) };
    *out = theme_of(&palette::Theme::resolve(if dark { "dark" } else { "light" }, key, &sys));
}

/// 강조 색 키(작업 공간 색)의 색 (palette::ACCENTS). "system"과 모르는 키는 false
///
/// # Safety
/// `key`는 null이거나 NUL로 끝나는 문자열, `out`은 null이거나 쓸 수 있는 SakaduRgba 하나
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_accent_color(key: *const c_char, dark: bool, out: *mut SakaduRgba) -> bool {
    let Some(key) = (unsafe { str_of(key) }) else { return false };
    let Some(c) = palette::accent_color(key, dark, &MacSystem { dark, accent: None }) else { return false };
    if let Some(out) = unsafe { out.as_mut() } {
        *out = c.into();
    }
    true
}

/// 색 면(작업 공간 타일) 위에 올릴 그림 색: 흰색과 검정 가운데 더 또렷한 쪽 (palette::ink_on)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_ink_on(bg: SakaduRgba) -> SakaduRgba {
    palette::ink_on(palette::Color { r: bg.r, g: bg.g, b: bg.b, a: 1.0 }).into()
}

/// 칸·막대·줄의 크기와 간격, 둥글기, 투명도 (DIP = 맥의 point). 이름은 공용 코드의 상수 그대로
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SakaduMetrics {
    pub sp_hair: f32,
    pub sp_xs: f32,
    pub sp_s: f32,
    pub sp_m: f32,
    pub sp_l: f32,
    pub sp_xl: f32,
    pub icon: f32,
    pub logo_size: f32,
    pub workbar_h: f32,
    pub margin: f32,
    pub gap: f32,
    pub head_h: f32,
    pub path_h: f32,
    pub header_h: f32,
    pub row_h: f32,
    pub foot_h: f32,
    pub nav_w: f32,
    pub scroll_w: f32,
    pub list_r_inset: f32,
    pub radius: f32,
    pub r_pane: f32,
    pub r_ctrl: f32,
    pub r_row: f32,
    pub focus_w: f32,
    pub a_hover: f32,
    pub a_press: f32,
    pub a_disabled: f32,
    pub bar_w: f32,
    pub side_row_h: f32,
    pub side_header_h: f32,
    pub side_label_h: f32,
    pub indent: f32,
    pub tool_h: f32,
    pub tool_w: f32,
    pub rail_item: f32,
    pub rail_pitch: f32,
    pub card_w: f32,
    pub menu_row_h: f32,
    pub menu_pad: f32,
    pub menu_sep_h: f32,
    pub menu_min_w: f32,
    pub shadow_s_depth: f32,
    pub shadow_s_strength: f32,
    pub shadow_m_depth: f32,
    pub shadow_m_strength: f32,
    pub active_border_mix: f32,
    pub tab_sep_alpha: f32,
    pub tab_sep_h: f32,
    pub chev_w: f32,
    pub crumb_pad: f32,
    pub view_w: f32,
    pub find_w: f32,
    pub tool_r: f32,
    pub side_label_l: f32,
    pub side_row_pad: f32,
    pub side_hint_h: f32,
    pub side_divider_h: f32,
    pub side_gauge_w: f32,
    pub side_gauge_h: f32,
    /// 작업 공간 레일 (ui::rail. 띠 두께·아이콘 한 변·사이 거리는 위의 bar_w·rail_item·rail_pitch): 모서리, 지금 공간 고리까지 거리, 고른 그림을 들이는 폭
    pub rail_r: f32,
    pub rail_ring_gap: f32,
    pub rail_image_inset: f32,
    /// 회전판 (ui::ws_carousel): 전체 높이, 타일 한 변(가운데·첫째 옆·둘째 옆)과 모서리, ‹ › 단추 한 변
    pub carousel_h: f32,
    pub carousel_tile: [f32; 3],
    pub carousel_tile_r: [f32; 3],
    pub carousel_arrow: f32,
    /// 목록(드롭박스) 단추 안의 공간 아이콘 한 변, 사이드바를 접었을 때 남는 지금 공간 단추 한 변 (ui::ws_switch)
    pub switch_icon: f32,
    pub ws_compact: f32,
    /// 좁은 칸을 옆으로 밀어 볼 때(세션의 widecols) 이름 열에 남기는 폭 (ui::NAME_SCROLL_MIN)
    pub name_scroll_min: f32,
}

/// 크기 값들 (공용 코드 ui·palette·ui::toolbar·ui::rail·ui::menu·ui::preview_card의 상수)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_metrics() -> SakaduMetrics {
    use sakadu::ui::{self, menu, preview_card, rail, toolbar};
    SakaduMetrics {
        sp_hair: ui::SP_HAIR,
        sp_xs: ui::SP_XS,
        sp_s: ui::SP_S,
        sp_m: ui::SP_M,
        sp_l: ui::SP_L,
        sp_xl: ui::SP_XL,
        icon: ui::ICON,
        logo_size: ui::LOGO_SIZE,
        workbar_h: ui::WORKBAR_H,
        margin: ui::MARGIN,
        gap: ui::GAP,
        head_h: ui::HEAD_H,
        path_h: ui::PATH_H,
        header_h: ui::HEADER_H,
        row_h: ui::ROW_H,
        foot_h: ui::FOOT_H,
        nav_w: ui::NAV_W,
        scroll_w: ui::SCROLL_W,
        list_r_inset: ui::LIST_R_INSET,
        radius: ui::RADIUS,
        r_pane: palette::R_PANE,
        r_ctrl: palette::R_CTRL,
        r_row: palette::R_ROW,
        focus_w: palette::FOCUS_W,
        a_hover: ui::A_HOVER,
        a_press: ui::A_PRESS,
        a_disabled: ui::A_DISABLED,
        bar_w: ui::BAR_W,
        side_row_h: ui::SIDE_ROW_H,
        side_header_h: ui::SIDE_HEADER_H,
        side_label_h: ui::SIDE_LABEL_H,
        indent: ui::INDENT,
        tool_h: toolbar::TOOL_H,
        tool_w: toolbar::TOOL_W,
        rail_item: rail::RAIL_ITEM,
        rail_pitch: rail::RAIL_PITCH,
        card_w: preview_card::CARD_W,
        menu_row_h: menu::MENU_ROW_H,
        menu_pad: menu::MENU_PAD,
        menu_sep_h: menu::MENU_SEP_H,
        menu_min_w: menu::MENU_MIN_W,
        shadow_s_depth: ui::SHADOW_S.0,
        shadow_s_strength: ui::SHADOW_S.1,
        shadow_m_depth: ui::SHADOW_M.0,
        shadow_m_strength: ui::SHADOW_M.1,
        active_border_mix: ui::paint::ACTIVE_BORDER_MIX,
        tab_sep_alpha: ui::paint::TAB_SEP_ALPHA,
        tab_sep_h: ui::paint::TAB_SEP_H,
        chev_w: ui::CHEV_W,
        crumb_pad: ui::CRUMB_PAD,
        view_w: ui::VIEW_W,
        find_w: ui::FIND_W,
        tool_r: toolbar::TOOL_R,
        side_label_l: ui::SIDE_LABEL_L,
        side_row_pad: ui::SIDE_ROW_PAD,
        side_hint_h: ui::SIDE_HINT_H,
        side_divider_h: ui::SIDE_DIVIDER_H,
        side_gauge_w: ui::SIDE_GAUGE_W,
        side_gauge_h: ui::SIDE_GAUGE_H,
        rail_r: ui::rail::RAIL_R,
        rail_ring_gap: ui::rail::RING_GAP,
        rail_image_inset: ui::rail::IMAGE_INSET,
        carousel_h: ui::ws_carousel::CAROUSEL_H,
        carousel_tile: ui::ws_carousel::TILE,
        carousel_tile_r: ui::ws_carousel::TILE_R,
        carousel_arrow: ui::ws_carousel::ARROW,
        switch_icon: ui::ws_switch::SWITCH_ICON,
        ws_compact: ui::ws_switch::COMPACT,
        name_scroll_min: ui::NAME_SCROLL_MIN,
    }
}

/// 사이드바에서 아래 묶음(구분선부터)이 시작하는 y (`ui::side_common_top`): 위 묶음이 짧으면 목록 아래 끝에 붙고,
/// 길면 위 묶음 바로 아래(사이 gap)에 이어진다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_side_common_top(upper_h: f32, lower_h: f32, list_h: f32, gap: f32) -> f32 {
    sakadu::ui::side_common_top(upper_h, lower_h, list_h, gap)
}

/// 글자 단계 하나 (typo::TypeStyle). weight는 400·600, tnum은 고정폭 숫자, align은 0 왼쪽·1 오른쪽·2 가운데
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduTypeStyle {
    pub size: f32,
    pub weight: u32,
    pub tnum: bool,
    pub align: u32,
}

/// 글자 단계의 번호 차례 (sakadu_type_style의 which)
const TYPE_STYLES: [sakadu::typo::TypeStyle; 7] = {
    use sakadu::typo::style as T;
    [T::TITLE, T::NORMAL, T::STRONG, T::META, T::SMALL, T::CAPTION, T::LABEL]
};

/// 글자 단계: which 0 제목, 1 본문, 2 굵은 본문, 3 날짜·크기 열, 4 작은 글, 5 썸네일 이름, 6 구역 이름. 모르는 번호는 false
///
/// # Safety
/// `out`은 null이거나 쓸 수 있는 SakaduTypeStyle 하나
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_type_style(which: u32, out: *mut SakaduTypeStyle) -> bool {
    use sakadu::typo::Align;
    let Some(t) = TYPE_STYLES.get(which as usize) else { return false };
    if let Some(out) = unsafe { out.as_mut() } {
        let align = match t.align {
            Align::Left => 0,
            Align::Right => 1,
            Align::Center => 2,
        };
        *out = SakaduTypeStyle { size: t.size, weight: t.weight as u32, tnum: t.tnum, align };
    }
    true
}

/// 아이콘 경로 조각: kind 0 옮기기(점 하나), 1 선(점 하나), 2 3차 곡선(조절점 둘과 끝점), 3 닫기. 좌표는 판(16 × 16) 위
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduSeg {
    pub kind: u32,
    pub pts: [f32; 6],
}

/// 아이콘 경로 하나: paint 0 선만(둥근 끝·이음), 1 칠하고 같은 선도 긋기, 2 칠하기만 (icons::Paint)
#[repr(C)]
pub struct SakaduIconPath {
    pub paint: u32,
    pub segs: *const SakaduSeg,
    pub count: usize,
}

/// 사카두 아이콘 하나 (icons::Icon). 판의 크기는 view
#[repr(C)]
pub struct SakaduIcon {
    pub paths: *const SakaduIconPath,
    pub count: usize,
    pub view: f32,
}

/// 읽어 둔 아이콘 하나. 포인터는 제 Vec들의 힙을 가리키고, 만든 뒤에는 고치지 않는다
struct BuiltIcon {
    name: &'static str,
    _segs: Vec<Vec<SakaduSeg>>,
    _paths: Vec<SakaduIconPath>,
    head: SakaduIcon,
}

// SAFETY: 만든 뒤 고치지 않는 읽기 전용 자료다 (포인터는 같은 값 안의 힙을 가리킨다)
unsafe impl Send for BuiltIcon {}
unsafe impl Sync for BuiltIcon {}

fn seg_of(s: &sakadu::icons::Seg) -> SakaduSeg {
    use sakadu::icons::Seg;
    match *s {
        Seg::Move(p) => SakaduSeg { kind: 0, pts: [p.x, p.y, 0.0, 0.0, 0.0, 0.0] },
        Seg::Line(p) => SakaduSeg { kind: 1, pts: [p.x, p.y, 0.0, 0.0, 0.0, 0.0] },
        Seg::Cubic(a, b, e) => SakaduSeg { kind: 2, pts: [a.x, a.y, b.x, b.y, e.x, e.y] },
        Seg::Close => SakaduSeg { kind: 3, pts: [0.0; 6] },
    }
}

/// 경로들을 읽어 둔다. 읽지 못하는 경로는 빼고 둔다 (공용 시험이 막는다). view는 판의 폭
fn build_icon(name: &'static str, paths: &[(sakadu::icons::Paint, &str)], view: f32) -> BuiltIcon {
    use sakadu::icons::{Paint, parse};
    let (paints, segs): (Vec<u32>, Vec<Vec<SakaduSeg>>) = paths
        .iter()
        .filter_map(|(paint, d)| {
            let p = match paint {
                Paint::Stroke => 0,
                Paint::FillStroke => 1,
                Paint::Fill => 2,
            };
            parse(d).ok().map(|s| (p, s.iter().map(seg_of).collect()))
        })
        .unzip();
    let paths: Vec<SakaduIconPath> = paints.iter().zip(&segs).map(|(&paint, s)| SakaduIconPath { paint, segs: s.as_ptr(), count: s.len() }).collect();
    let head = SakaduIcon { paths: paths.as_ptr(), count: paths.len(), view };
    BuiltIcon { name, _segs: segs, _paths: paths, head }
}

/// 아이콘 표를 모두 읽어 둔 것 (처음 부를 때 한 번)
fn built_icons() -> &'static [BuiltIcon] {
    use sakadu::icons;
    static ICONS: std::sync::OnceLock<Vec<BuiltIcon>> = std::sync::OnceLock::new();
    ICONS.get_or_init(|| icons::ICONS.iter().map(|i| build_icon(i.name, i.paths, icons::VIEW)).collect())
}

/// 그 이름의 사카두 아이콘 ("chevron-left", "ws-day" …. docs/design-rules.md 5장). 없으면 null.
/// 돌려준 것은 앱이 끝날 때까지 유효하다 (풀지 않는다)
///
/// # Safety
/// `name`은 null이거나 NUL로 끝나는 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_icon(name: *const c_char) -> *const SakaduIcon {
    let Some(name) = (unsafe { str_of(name) }) else { return ptr::null() };
    built_icons().iter().find(|b| b.name == name).map_or(ptr::null(), |b| &b.head as *const SakaduIcon)
}

/// 아이콘 표의 개수와 i번째 이름 (아이콘 판 그림과 시험용). 넘는 번호는 null. 이름은 앱이 끝날 때까지 유효하다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_icon_count() -> usize {
    built_icons().len()
}

#[unsafe(no_mangle)]
pub extern "C" fn sakadu_icon_name(i: usize) -> *const c_char {
    static NAMES: std::sync::OnceLock<Vec<CString>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| built_icons().iter().map(|b| c_string(b.name)).collect());
    names.get(i).map_or(ptr::null(), |n| n.as_ptr())
}

/// size × size로 그릴 때의 선 굵기 (icons::stroke_width: 16에서 1.5, 크기에 비례, 1 아래로는 안 내려간다)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_icon_stroke(size: f32) -> f32 {
    sakadu::icons::stroke_width(size)
}

// ── 자리 계산 (칸 배치, 칸 안 짜임, 탭 칩, 작업 막대) ──
// 모두 Windows와 같은 공용 계산(sakadu::ui)이다. 좌표는 위가 0이고 아래로 커진다

/// 네모 자리 (왼쪽·위·오른쪽·아래)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduRect {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl From<sakadu::draw::R> for SakaduRect {
    fn from(r: sakadu::draw::R) -> Self {
        SakaduRect { l: r.l, t: r.t, r: r.r, b: r.b }
    }
}

impl SakaduRect {
    fn r(self) -> sakadu::draw::R {
        sakadu::draw::R::new(self.l, self.t, self.r, self.b)
    }
}

fn layout_of(saved: u8) -> sakadu::ui::Layout {
    sakadu::ui::Layout::ALL.get(saved as usize).copied().unwrap_or(sakadu::ui::Layout::One)
}

/// 칸 배치 (ui::pane_rects): `area` 안에 화면 나누기 `layout`(저장 번호, ui::Layout::ALL)의 칸 자리를 칸 번호 차례로 `out`에 적는다.
/// 나눔 비율은 세로 줄 `split_x`, 가로 줄 `split_y` (세 칸은 오른쪽 위아래를 나누는 줄). 칸 수를 돌려준다
///
/// # Safety
/// `out`은 값 `cap`개를 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_pane_rects(area: SakaduRect, split_x: f32, split_y: f32, layout: u8, out: *mut SakaduRect, cap: usize) -> usize {
    let rects = sakadu::ui::pane_rects(area.r(), (split_x, split_y), layout_of(layout));
    if out.is_null() {
        return rects.len();
    }
    // SAFETY: 부르는 쪽이 값 cap개를 쓸 수 있는 곳을 넘긴다
    let out = unsafe { std::slice::from_raw_parts_mut(out, cap) };
    for (i, r) in rects.iter() {
        if let Some(slot) = out.get_mut(*i) {
            *slot = (*r).into();
        }
    }
    rects.len()
}

/// 칸 사이 틈 (ui::splitters): 세로 틈을 `vertical`에, 가로 틈을 `horizontal`에 적는다.
/// 있는 것을 비트로 돌려준다 (1 세로, 2 가로). 두 줄이 만나는 곳(ui::split_cross)은 `cross`에 (있으면 4)
///
/// # Safety
/// 셋 모두 값 하나를 쓸 수 있는 곳이거나 null
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_splitters(
    area: SakaduRect,
    split_x: f32,
    split_y: f32,
    layout: u8,
    vertical: *mut SakaduRect,
    horizontal: *mut SakaduRect,
    cross: *mut SakaduRect,
) -> u8 {
    let layout = layout_of(layout);
    let (v, h) = sakadu::ui::splitters(area.r(), (split_x, split_y), layout);
    let c = sakadu::ui::split_cross(area.r(), (split_x, split_y), layout);
    let mut bits = 0;
    for (bit, found, out) in [(1, v, vertical), (2, h, horizontal), (4, c, cross)] {
        if let Some(r) = found {
            bits |= bit;
            if !out.is_null() {
                // SAFETY: 부르는 쪽이 값 하나를 쓸 수 있는 곳을 넘긴다
                unsafe { *out = r.into() };
            }
        }
    }
    bits
}

/// 나눔 비율이 놓일 수 있는 범위 (workspaces::SPLIT_RANGE: 끌 때도, 저장할 때도)
///
/// # Safety
/// `min`·`max`는 값 하나씩을 쓸 수 있는 곳이거나 null
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_split_range(min: *mut f32, max: *mut f32) {
    let (lo, hi) = workspaces::SPLIT_RANGE;
    if !min.is_null() && !max.is_null() {
        // SAFETY: 부르는 쪽이 값 하나씩을 쓸 수 있는 곳을 넘긴다
        unsafe {
            *min = lo;
            *max = hi;
        }
    }
}

/// 칸 안 자리 (ui::geom_with, Windows 짜임 Chrome::WINDOWS): 위에서부터 탭 줄, 경로 줄(이동 단추 넷·경로·경로 복사), 열 머리, 목록, 아래쪽 줄.
/// 폭이 0인 것은 없는 것이다 (좁은 칸에서 경로 복사 → 새로 고침 → 위로 차례로 빠진다)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduPaneGeom {
    pub head: SakaduRect,
    pub back: SakaduRect,
    pub fwd: SakaduRect,
    pub up: SakaduRect,
    pub refresh: SakaduRect,
    pub crumb: SakaduRect,
    pub copy: SakaduRect,
    pub view: SakaduRect,
    pub header: SakaduRect,
    pub list: SakaduRect,
    pub foot: SakaduRect,
    pub status: SakaduRect,
    /// 경로 입력 상자 자리 (ui::addr_rect)
    pub address: SakaduRect,
    /// 걸러 보는 중의 필터 칩 자리 (ui::filter_chip)
    pub filter: SakaduRect,
}

/// 칸 `pane` 안의 자리
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_pane_geom(pane: SakaduRect) -> SakaduPaneGeom {
    let g = sakadu::ui::geom_with(pane.r(), sakadu::ui::Chrome::WINDOWS);
    SakaduPaneGeom {
        head: g.head.into(),
        back: g.back.into(),
        fwd: g.fwd.into(),
        up: g.up.into(),
        refresh: g.refresh.into(),
        crumb: g.crumb.into(),
        copy: g.copy.into(),
        view: g.view.into(),
        header: g.header.into(),
        list: g.list.into(),
        foot: g.foot.into(),
        status: g.status.into(),
        address: sakadu::ui::addr_rect(&g).into(),
        filter: sakadu::ui::filter_chip(&g).into(),
    }
}

/// 탭 줄에서 탭 칩과 새 탭(+)이 놓일 곳 (ui::chip_strip): 칸 `pane`의 탭 줄에서 오른쪽 `right` 폭(필터 칩·돋보기 자리)을 뺀 곳
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_chip_strip(pane: SakaduRect, right: f32) -> SakaduRect {
    sakadu::ui::chip_strip(&sakadu::ui::geom_with(pane.r(), sakadu::ui::Chrome::WINDOWS), right).into()
}

/// 칩 줄의 돋보기 자리 (ui::find_button): 오른쪽 자리 `right`(필터 칩, 없으면 오른쪽 끝의 폭 0 자리) 바로 왼쪽.
/// 칸이 좁아 둘 자리가 없으면 폭 0
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_find_button(pane: SakaduRect, right: SakaduRect) -> SakaduRect {
    let g = sakadu::ui::geom_with(pane.r(), sakadu::ui::Chrome::WINDOWS);
    sakadu::ui::find_button(&g, right.r()).map_or(SakaduRect::default(), Into::into)
}

/// 탭 칩의 이름에 맞춘 폭 (ui::tab_natural_w): 이름 글자 폭 `text_w`, 칸의 탭 수 `tabs`
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_tab_natural_w(text_w: f32, tabs: usize) -> f32 {
    sakadu::ui::tab_natural_w(text_w, tabs)
}

/// 탭 칩 자리 (ui::tab_rects): 이름에 맞춘 폭 `natural` `n`개를 `strip`에 놓아 `out`에 적는다 (가려진 칩은 폭 0).
/// 새 탭(+) 자리(ui::add_rect)를 돌려준다
///
/// # Safety
/// `natural`은 값 `n`개, `out`은 값 `n`개를 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tab_rects(strip: SakaduRect, natural: *const f32, n: usize, active: usize, out: *mut SakaduRect) -> SakaduRect {
    if natural.is_null() || out.is_null() || n == 0 {
        return sakadu::ui::add_rect(strip.r(), &[]).into();
    }
    // SAFETY: 부르는 쪽이 값 n개를 넘긴다
    let natural = unsafe { std::slice::from_raw_parts(natural, n) };
    let rects = sakadu::ui::tab_rects(strip.r(), natural, active);
    // SAFETY: 부르는 쪽이 값 n개를 쓸 수 있는 곳을 넘긴다
    let out = unsafe { std::slice::from_raw_parts_mut(out, n) };
    for (slot, r) in out.iter_mut().zip(&rects) {
        *slot = (*r).into();
    }
    sakadu::ui::add_rect(strip.r(), &rects).into()
}

/// 가려진 탭이 있는 쪽 끝의 표시 자리 (ui::tab_more): `chips`는 sakadu_tab_rects가 적은 칩 `n`개, `back`이면 앞쪽. 없으면 폭 0
///
/// # Safety
/// `chips`는 값 `n`개
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tab_more(chips: *const SakaduRect, n: usize, back: bool) -> SakaduRect {
    if chips.is_null() || n == 0 {
        return SakaduRect::default();
    }
    // SAFETY: 부르는 쪽이 값 n개를 넘긴다
    let trs: Vec<_> = unsafe { std::slice::from_raw_parts(chips, n) }.iter().map(|r| r.r()).collect();
    sakadu::ui::tab_more(&trs)[usize::from(!back)].map_or(SakaduRect::default(), Into::into)
}

/// 탭 칩 안 오른쪽 끝의 닫기 단추 (ui::close_rect)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_tab_close_rect(chip: SakaduRect) -> SakaduRect {
    sakadu::ui::close_rect(chip.r()).into()
}

/// 경로 조각 자리 (ui::crumb_layout): widths는 조각마다 글자 폭 + CRUMB_PAD 양쪽. 자리(x0, x1)를 out에 둘씩 적고 그 수를 돌려준다.
/// first에 보이는 첫 조각의 번호, ellipsis에 맨 앞이 "…" 자리인지를 적는다
///
/// # Safety
/// `widths`는 `n`개, `out`은 `cap * 2`개의 float를 가리키고, `first`·`ellipsis`는 쓸 수 있는 자리여야 한다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_crumb_layout(widths: *const f32, n: usize, area: SakaduRect, out: *mut f32, cap: usize, first: *mut usize, ellipsis: *mut bool) -> usize {
    let widths = if n == 0 || widths.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(widths, n) } };
    let lay = sakadu::ui::crumb_layout(widths, area.r());
    unsafe {
        *first = lay.first;
        *ellipsis = lay.ellipsis;
    }
    let count = lay.spans.len().min(cap);
    for (i, (x0, x1)) in lay.spans.into_iter().take(count).enumerate() {
        unsafe {
            *out.add(i * 2) = x0;
            *out.add(i * 2 + 1) = x1;
        }
    }
    count
}

/// 작업 막대에 둘 것 (ui::toolbar::ToolbarSpec). `left`·`right`는 쓸 수 있는 양 끝
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SakaduToolbarSpec {
    pub left: f32,
    pub right: f32,
    pub nav: bool,
    pub up: bool,
    pub refresh: bool,
    pub new_folder: bool,
    pub hidden: bool,
    pub preview: bool,
    pub search: bool,
    pub search_w: f32,
}

/// 작업 막대 단추 자리 (ui::toolbar::ToolbarGeom). 위가 0인 막대 안의 좌표 (높이 WORKBAR_H). 폭 0은 없는 단추
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduToolbarGeom {
    pub nav: SakaduRect,
    pub back: SakaduRect,
    pub fwd: SakaduRect,
    pub up: SakaduRect,
    pub refresh: SakaduRect,
    pub layout: SakaduRect,
    pub tools: SakaduRect,
    pub new_folder: SakaduRect,
    pub hidden: SakaduRect,
    pub preview: SakaduRect,
    pub search: SakaduRect,
}

/// 작업 막대 단추 자리 (ui::toolbar::toolbar_geom): 자리가 모자라면 Windows와 같은 차례로 단추를 덜어 낸다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_toolbar_geom(spec: SakaduToolbarSpec) -> SakaduToolbarGeom {
    use sakadu::ui::toolbar::{ToolbarSpec, toolbar_geom};
    let s = ToolbarSpec {
        left: spec.left,
        right: spec.right,
        nav: spec.nav,
        up: spec.up,
        refresh: spec.refresh,
        new_folder: spec.new_folder,
        hidden: spec.hidden,
        preview: spec.preview,
        search: spec.search,
        search_w: spec.search_w,
    };
    let g = toolbar_geom(&s);
    SakaduToolbarGeom {
        nav: g.nav.into(),
        back: g.back.into(),
        fwd: g.fwd.into(),
        up: g.up.into(),
        refresh: g.refresh.into(),
        layout: g.layout.into(),
        tools: g.tools.into(),
        new_folder: g.new_folder.into(),
        hidden: g.hidden.into(),
        preview: g.preview.into(),
        search: g.search.into(),
    }
}

// ── 폴더 읽기 ──────────────────────────────────────────

/// 폴더를 읽어 정렬한 묶음. 경로가 압축 파일 자체나 그 안이면 압축 파일 안을 읽는다 (sakadu::archive_mac::list_dir).
/// 읽지 못하면 null이고, `error`가 null이 아니면 까닭을 담는다 (sakadu_string_free로 푼다).
/// 오래 걸릴 수 있다 (네트워크 폴더): 메인 줄이 아닌 곳에서 부른다
///
/// # Safety
/// `path`는 NUL로 끝나는 UTF-8 경로, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_list_dir(path: *const c_char, show_hidden: bool, sort_key: u8, sort_desc: bool, error: *mut *mut c_char) -> *mut SakaduListing {
    let fail = |msg: &str| {
        if !error.is_null() {
            // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
            unsafe { *error = give_string(msg) };
        }
        ptr::null_mut()
    };
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return fail("경로가 올바르지 않아요") };
    match sakadu::archive_mac::list_dir(path) {
        Ok(items) => {
            let mut l = SakaduListing::new(path, items, show_hidden);
            l.sort(sort_of(sort_key, sort_desc));
            Box::into_raw(Box::new(l))
        }
        // 화면에 보일 말로 푼다 (시스템의 영어 글 대신. 규칙은 공용 코드 listing::explain)
        Err(e) => fail(&sakadu::listing::explain(&e)),
    }
}

/// 읽은 목록을 늘어놓아 넘긴다. 못 읽었으면 null이고 error에 까닭
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
unsafe fn give_listing(made: Result<SakaduListing, String>, sort: Arrange, error: *mut *mut c_char) -> *mut SakaduListing {
    match made {
        Ok(mut l) => {
            l.sort(sort);
            Box::into_raw(Box::new(l))
        }
        Err(e) => {
            // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
            if let Some(error) = unsafe { error.as_mut() } {
                *error = give_string(&e);
            }
            ptr::null_mut()
        }
    }
}

/// id의 Link 파일을 묶인 폴더 member에서 본 목록 (#168): 이 폴더가 함께 보는 좁힌 파일을 섞고(이름표는 sakadu_listing_tag),
/// 범위 폴더의 줄은 감춘다. 섞은 파일의 target은 전체 경로다. 오래 걸릴 수 있어 메인 줄이 아닌 곳에서 부른다
///
/// # Safety
/// `id`와 `member`는 NUL로 끝나는 UTF-8, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_listing(id: *const c_char, member: *const c_char, show_hidden: bool, sort_key: u8, sort_desc: bool, error: *mut *mut c_char) -> *mut SakaduListing {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let made = match unsafe { (str_of(id), str_of(member)) } {
        (Some(id), Some(member)) => links::scopes::zone(id, member).map(|z| {
            let mut l = SakaduListing::new(&z.folder, z.items, show_hidden);
            l.parts = z.parts.iter().map(|(path, tag)| (c_string(path), tag.as_deref().map(c_string))).collect();
            l
        }),
        _ => Err("경로가 올바르지 않아요".to_string()),
    };
    // SAFETY: 위와 같다
    unsafe { give_listing(made, sort_of(sort_key, sort_desc), error) }
}

/// id의 Link에 묶인 폴더 member의 목록 (Link 폴더를 열었을 때 그 아래에 보인다, #168). 묶이지 않은 폴더이거나
/// 심볼릭 링크로 바뀌었으면 읽지 않는다. 오래 걸릴 수 있어 메인 줄이 아닌 곳에서 부른다
///
/// # Safety
/// `id`와 `member`는 NUL로 끝나는 UTF-8 (member는 sakadu_link_at의 members 그대로), `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_link_member_listing(id: *const c_char, member: *const c_char, show_hidden: bool, sort_key: u8, sort_desc: bool, error: *mut *mut c_char) -> *mut SakaduListing {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let made = match unsafe { (str_of(id), str_of(member)) } {
        (Some(id), Some(member)) => links::scopes::member_items(id, member).map(|items| SakaduListing::new(member, items, show_hidden)),
        _ => Err("경로가 올바르지 않아요".to_string()),
    };
    // SAFETY: 위와 같다
    unsafe { give_listing(made, sort_of(sort_key, sort_desc), error) }
}

/// i번째 줄의 이름표: 몇 폴더에서만 보이는 Link 파일이면 누구와 함께 보는지 ("봄과"). 없으면 null. 묶음을 풀 때까지 유효
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_tag(l: *const SakaduListing, i: usize) -> *const c_char {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    let Some(l) = (unsafe { l.as_ref() }) else { return ptr::null() };
    let part = l.tab.view.get(i).and_then(|&e| (l.tab.entries[e as usize].part as usize).checked_sub(1));
    part.and_then(|p| l.parts.get(p)?.1.as_ref()).map_or(ptr::null(), |t| t.as_ptr())
}

/// 섞은 범위 폴더의 경로 (폴더 감시에 넣는다). 번호가 넘치면 null. 묶음을 풀 때까지 유효
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_part(l: *const SakaduListing, i: usize) -> *const c_char {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.and_then(|l| l.parts.get(i)).map_or(ptr::null(), |p| p.0.as_ptr())
}

/// 트리 보기에서 폴더 dir을 펴고 이미 읽은 하위 목록을 복사한다. 디스크를 다시 읽지 않는다.
/// 압축 파일 안이거나, 경로가 다르거나, 펼칠 폴더가 없거나 이미 펼쳤거나, 32단계를 넘으면 false.
/// 성공하면 앞서 빌린 항목 배열과 묶음 머리글을 다시 받는다.
///
/// # Safety
/// `l`과 `children`은 null이거나 풀지 않은 묶음, `dir`은 null이거나 NUL로 끝나는 UTF-8 경로
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_expand(l: *mut SakaduListing, dir: *const c_char, children: *const SakaduListing, sort: u8, desc: bool) -> bool {
    if ptr::eq(l, children) {
        return false;
    }
    // SAFETY: 두 묶음은 서로 다르다. dir이 l에서 빌린 경로여도 비교를 마친 뒤에는 children의 경로만 쓴다
    let Some(children) = (unsafe { children.as_ref() }) else { return false };
    let Some(path) = children.dir() else { return false };
    if unsafe { str_of(dir) } != Some(path) {
        return false;
    }
    let Some(l) = (unsafe { l.as_mut() }) else { return false };
    // 그 폴더에 고정한 것을 먼저 넣어 두면 하위 항목이 들어오며 그 단계 맨 위에 놓인다 (#180)
    let all = sakadu::tops::Tops::load();
    l.tab.set_sub_tops(sub_tops(&all, &l.tab, Some(path)));
    if !l.tab.expand_loaded(path, &children.tab.entries, sort_of(sort, desc)) {
        l.tab.set_sub_tops(sub_tops(&all, &l.tab, None));
        return false;
    }
    l.sub_hidden.insert(pane::tree_key(path), children.hidden.clone());
    l.sync_view();
    true
}

/// 이 목록이 폴더 dir을 보이고 있는지: 보는 폴더이거나 트리 보기에서 펼쳐 둔 폴더. 그 폴더의 고정이 바뀌면 sakadu_listing_retop을 부른다 (#180)
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음, `dir`은 null이거나 NUL로 끝나는 UTF-8 경로
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_shows_dir(l: *const SakaduListing, dir: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 묶음과 경로를 넘긴다
    let (Some(l), Some(dir)) = (unsafe { l.as_ref() }, unsafe { str_of(dir) }) else { return false };
    let Some(root) = l.dir() else { return false };
    sakadu::tops::dir_key(root) == sakadu::tops::dir_key(dir) || l.tab.expanded.contains_key(&pane::tree_key(dir))
}

/// 묶음을 다시 정렬한다. 앞서 빌린 항목 배열 포인터는 더 쓰지 않는다 (sakadu_listing_entries로 다시 받는다)
///
/// # Safety
/// `l`은 sakadu_list_dir가 돌려준 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_sort(l: *mut SakaduListing, sort_key: u8, sort_desc: bool) {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    if let Some(l) = unsafe { l.as_mut() } {
        l.sort(sort_of(sort_key, sort_desc));
    }
}

/// 걸러 보기 (이 폴더에서 거르기): 이름에 text가 든 것만 남기고 다시 늘어놓는다. 빈 글자나 null이면 거르기를 푼다.
/// 대소문자를 가리지 않고 한글은 합친 꼴로 맞춘다 (sakadu::pane::filter_matches. Windows와 같은 규칙).
/// 앞서 빌린 항목 배열 포인터는 더 쓰지 않는다
///
/// # Safety
/// `l`은 sakadu_list_dir가 돌려준 풀지 않은 묶음, `text`는 null이거나 NUL로 끝나는 UTF-8 글자
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_filter(l: *mut SakaduListing, text: *const c_char, sort_key: u8, sort_desc: bool) {
    // SAFETY: 부르는 쪽이 유효한 묶음과 글자를 넘긴다
    if let Some(l) = unsafe { l.as_mut() } {
        l.tab.filter = unsafe { str_of(text) }.unwrap_or("").to_string();
        l.sort(sort_of(sort_key, sort_desc));
    }
}

/// 거르기 전의 항목 수 (숨김이라 뺀 것은 세지 않는다)
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_total(l: *const SakaduListing) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.map_or(0, |l| l.tab.entries.len())
}

/// 숨김이라 목록에서 뺀 항목 수 (숨김 항목 보기를 켜고 읽었으면 0). 숨김 항목만 든 폴더를 알리는 데 쓴다
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_hidden(l: *const SakaduListing) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.map_or(0, |l| l.hidden.len())
}

/// 이 폴더의 고정을 다시 읽고 다시 늘어놓는다 (고정이 바뀐 뒤 같은 폴더를 보이는 목록마다 부른다).
/// 앞서 빌린 항목 배열 포인터는 더 쓰지 않는다
///
/// # Safety
/// `l`은 sakadu_list_dir가 돌려준 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_retop(l: *mut SakaduListing, sort_key: u8, sort_desc: bool) {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    if let Some(l) = unsafe { l.as_mut() } {
        l.read_tops();
        l.sort(sort_of(sort_key, sort_desc));
    }
}

/// 목록 위에서부터 `band`만큼 차지하는 고정한 줄들이 스크롤해도 목록 위에 남을지 (`list_h`: 목록 높이).
/// 많이 고정해 목록 높이의 절반을 넘으면 함께 스크롤한다 (Windows와 같은 규칙: `ui::sections::freezes`)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_pin_band_freezes(band: f32, list_h: f32) -> bool {
    sakadu::ui::sections::freezes(band, list_h)
}

/// 트리 보기에서 목록 위에 붙는 폴더 줄은 많아야 이만큼 (sakadu_listing_stuck이 채우는 배열의 크기)
pub const SAKADU_STUCK_MAX: usize = sakadu::ui::sections::STUCK_MAX;

/// 목록 위에 붙은 폴더 줄 하나 (#225). 자리는 목록이 보이는 위 끝(열 머리 아래)에서 잰다
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SakaduStuckRow {
    /// 항목 배열에서의 번호
    pub row: usize,
    /// 줄의 위 끝. 밀려나는 중이면 seen_top보다 위다
    pub top: f32,
    /// 그 가운데 보이는 부분
    pub seen_top: f32,
    pub seen_bottom: f32,
}

/// 붙은 폴더 줄 계산에 쓸 배치. 트리로 펼친 것이 없으면 None
fn tree_rows_layout(l: &SakaduListing, row_h: f32, head_h: f32, list_h: f32) -> Option<(sakadu::ui::sections::Sectioned, sakadu::draw::R)> {
    let t = &l.tab;
    let sized = row_h > 0.0 && head_h >= 0.0 && list_h > 0.0;
    (sized && !t.tree_rows.is_empty()).then(|| sakadu::ui::sections::Sectioned::of_rows(&t.sections, t.pinned(), t.view.len(), row_h, head_h, list_h))
}

/// 트리 보기에서 scroll만큼 내렸을 때 목록 위(따라오는 고정한 줄이 있으면 그 아래)에 붙는 폴더 줄들을 위에서부터 out에 적고 개수를 돌려준다.
/// row_h: 줄 높이, head_h: 분류 머리글 높이, list_h: 목록이 보이는 높이. Windows와 같은 규칙이다 (`ui::sections::Sectioned::stuck`)
///
/// # Safety
/// `l`은 유효한 묶음이거나 null, `out`은 `cap`개를 쓸 수 있는 포인터여야 한다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_stuck(l: *const SakaduListing, row_h: f32, head_h: f32, list_h: f32, scroll: f32, out: *mut SakaduStuckRow, cap: usize) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    let Some(l) = (unsafe { l.as_ref() }) else { return 0 };
    let Some((s, list)) = tree_rows_layout(l, row_h, head_h, list_h) else { return 0 };
    if out.is_null() {
        return 0;
    }
    let found = s.stuck(&l.tab.tree_rows, list, scroll);
    let n = found.len().min(cap);
    for (i, k) in found[..n].iter().enumerate() {
        // SAFETY: i < cap이고 부르는 쪽이 cap개를 쓸 수 있는 포인터를 넘긴다
        unsafe { out.add(i).write(SakaduStuckRow { row: k.vi, top: k.r.t, seen_top: k.seen.t, seen_bottom: k.seen.b }) };
    }
    n
}

/// 그 줄로 스크롤할 때 위에 비워 둘 높이: 그 줄이 든 폴더들이 거기에 붙는다 (따라오는 고정한 줄의 높이는 빼고)
///
/// # Safety
/// `l`은 유효한 묶음이거나 null이어야 한다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_stuck_room(l: *const SakaduListing, row: usize, row_h: f32, head_h: f32, list_h: f32) -> f32 {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    let Some(l) = (unsafe { l.as_ref() }) else { return 0.0 };
    tree_rows_layout(l, row_h, head_h, list_h).map_or(0.0, |(s, list)| s.stuck_room(&l.tab.tree_rows, row, list))
}

/// 붙은 폴더 줄이 가릴 수 있는 가장 큰 높이: 한 화면 넘길 때 이만큼 덜 넘긴다
///
/// # Safety
/// `l`은 유효한 묶음이거나 null이어야 한다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_stuck_max(l: *const SakaduListing, row_h: f32, head_h: f32, list_h: f32) -> f32 {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    let Some(l) = (unsafe { l.as_ref() }) else { return 0.0 };
    tree_rows_layout(l, row_h, head_h, list_h).map_or(0.0, |(s, list)| s.stuck_max(&l.tab.tree_rows, list))
}

/// 폴더별 '맨 위에 고정'을 바꾼다 (sakadu::tops): 묶음 l의 항목 paths(전체 경로)를 고정하거나(on) 풀고 바로 저장한다.
/// 보는 폴더의 항목은 그 폴더에, 트리 보기에서 펼쳐 읽어 둔 폴더의 하위 항목은 그 폴더에 적는다 (#180, Windows와 같다).
/// 여러 폴더의 항목이면 폴더마다 나눠 바꾸고 한 번에 저장한다. 한 폴더라도 자리가 모자라면 아무것도 바꾸지 않는다.
/// 바뀌었으면 true. `note`가 null이 아니면 알릴 말을 담는다 (없으면 null. sakadu_string_free로 푼다):
/// 고정했거나 풀었다는 말, 자리가 모자라거나 저장하지 못했다는 말 (그때 `failed`가 true).
/// 압축 파일 안이거나 적을 폴더를 찾지 못한 경로가 섞였으면 아무것도 하지 않는다.
/// 목록 자체는 바꾸지 않는다: 그 폴더를 보이는 목록마다(sakadu_listing_shows_dir) sakadu_listing_retop을 부른다
///
/// # Safety
/// `l`은 풀지 않은 묶음, `paths`는 n개의 NUL로 끝나는 UTF-8 경로, `note`·`failed`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tops_change(l: *const SakaduListing, paths: *const *const c_char, n: usize, on: bool, note: *mut *mut c_char, failed: *mut bool) -> bool {
    use sakadu::tops;
    let tell = |msg: Option<String>, fail: bool| {
        // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
        unsafe {
            if !note.is_null() {
                *note = msg.map_or(ptr::null_mut(), |m| give_string(&m));
            }
            if !failed.is_null() {
                *failed = fail;
            }
        }
    };
    tell(None, false);
    // SAFETY: 부르는 쪽이 유효한 묶음과 n개의 글자를 넘긴다
    let Some(l) = (unsafe { l.as_ref() }) else { return false };
    let Some(root) = l.dir() else { return false };
    let root_key = tops::dir_key(root);
    // (폴더, 그 폴더의 이름들, 그 폴더에 지금 있는 이름들): 고른 차례대로. 지금 없는 이름은 뺀다
    let mut groups: Vec<(String, Vec<String>, Option<std::collections::HashSet<String>>)> = Vec::new();
    // SAFETY: 위와 같다
    for path in unsafe { texts(paths, n) } {
        let Some(parent) = sakadu::util::parent(&path) else { return false };
        let key = tops::dir_key(&parent);
        let at = match groups.iter().position(|(d, _, _)| tops::dir_key(d) == key) {
            Some(at) => at,
            None => {
                let (dir, present) = if key == root_key {
                    (root.to_string(), l.present())
                } else {
                    let Some(dir) = l.tab.open_dir_of(&path) else { return false };
                    let Some(present) = l.sub_present(&dir) else { return false };
                    (dir, present)
                };
                groups.push((dir, Vec::new(), Some(present)));
                groups.len() - 1
            }
        };
        let name = sakadu::util::file_name(&path).to_string();
        if groups[at].2.as_ref().is_some_and(|p| p.contains(&pane::top_key(&name))) {
            groups[at].1.push(name);
        }
    }
    groups.retain(|(_, names, _)| !names.is_empty());
    let count: usize = groups.iter().map(|(_, names, _)| names.len()).sum();
    if count == 0 {
        return false;
    }
    let _one = tops_lock();
    let mut all = tops::Tops::load();
    match all.change_many(&groups, on) {
        Err(tops::Refused::Full) => tell(Some(tops::full_note()), true),
        Ok(false) => {}
        Ok(true) => match all.save() {
            Ok(()) => {
                tell(Some(tops::note(on, count)), false);
                return true;
            }
            Err(e) => tell(Some(format!("고정을 저장하지 못했어요: {}", sakadu::fileops::reason(&e))), true),
        },
    }
    false
}

/// 분류 묶음의 수 (분류를 끄면 0). 고정한 항목들은 '고정됨' 한 묶음이다
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_section_count(l: *const SakaduListing) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.map_or(0, |l| l.sections.len())
}

/// i번째 분류 묶음의 머리글. null이 아닌 곳에 항목 배열에서 시작하는 자리와 개수를 담는다.
/// 글은 묶음을 풀거나 다시 정렬할 때까지 유효하다. 없는 번호면 null
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음, `start`·`len`은 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_section(l: *const SakaduListing, i: usize, start: *mut usize, len: *mut usize) -> *const c_char {
    // SAFETY: 부르는 쪽이 유효한 묶음과 쓸 수 있는 포인터를 넘긴다
    unsafe {
        let Some((s, n, label)) = l.as_ref().and_then(|l| l.sections.get(i)) else { return ptr::null() };
        if !start.is_null() {
            *start = *s;
        }
        if !len.is_null() {
            *len = *n;
        }
        label.as_ptr()
    }
}

/// 항목 수
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_count(l: *const SakaduListing) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.map_or(0, |l| l.view.len())
}

/// 항목 배열 (정렬된 차례). 묶음을 풀거나 다시 정렬할 때까지 유효하다
///
/// # Safety
/// `l`은 null이거나 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_entries(l: *const SakaduListing) -> *const SakaduEntry {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { l.as_ref() }.map_or(ptr::null(), |l| l.view.as_ptr())
}

/// 묶음을 푼다
///
/// # Safety
/// `l`은 null이거나 sakadu_list_dir가 돌려준 묶음이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_listing_free(l: *mut SakaduListing) {
    if !l.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(l) });
    }
}

// ── 압축 파일 ──────────────────────────────────────────

/// 경로가 압축 파일 자체이거나 그 안이면 그 압축 파일의 경로 (sakadu_string_free로 푼다), 아니면 null.
/// 압축 확장자로 끝나는 조각만 디스크에 묻는다
///
/// # Safety
/// `path`는 NUL로 끝나는 UTF-8 경로
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_archive_of(path: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let found = unsafe { str_of(path) }.and_then(sakadu::archive_path::archive_of);
    found.map_or(ptr::null_mut(), |a| give_string(&a))
}

/// 이름이 압축 파일의 것인지 (확장자만 본다: 디스크를 읽지 않는다)
///
/// # Safety
/// `name`은 NUL로 끝나는 UTF-8 이름이나 경로
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_archive_name(name: *const c_char) -> bool {
    // SAFETY: 위와 같다
    unsafe { str_of(name) }.is_some_and(|n| sakadu::archive_path::is_archive_name(sakadu::util::file_name(n)))
}

/// 열 때 폴더처럼 들어갈 압축 파일인지 (압축 파일 이름의 파일이고, 다른 압축 파일 안이 아니고, 읽을 수 있다).
/// 파일의 앞부분을 읽는다: 메인 줄이 아닌 곳에서 부른다
///
/// # Safety
/// `path`는 NUL로 끝나는 UTF-8 경로
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_archive_enterable(path: *const c_char) -> bool {
    // SAFETY: 위와 같다
    unsafe { str_of(path) }.is_some_and(sakadu::archive_mac::enterable)
}

/// 압축 파일 archive 안의 항목들(전체 경로)을 새 임시 폴더에 꺼낸다. 꺼낸 것들의 전체 경로를 같은 차례로 줄 묶음에 담는다
/// (줄의 path, 이름은 name). 실패하면 null이고, `error`가 null이 아니면 알릴 말을 담는다 (sakadu_string_free).
/// 오래 걸릴 수 있다: 메인 줄이 아닌 곳에서 부른다
///
/// # Safety
/// `archive`는 NUL로 끝나는 UTF-8, `paths`는 n개의 그런 글자, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_archive_extract(archive: *const c_char, paths: *const *const c_char, n: usize, error: *mut *mut c_char) -> *mut SakaduRows {
    let fail = |msg: &str| {
        if !error.is_null() {
            // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
            unsafe { *error = give_string(msg) };
        }
        ptr::null_mut()
    };
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(archive) = (unsafe { str_of(archive) }) else { return fail("경로가 올바르지 않아요") };
    // SAFETY: 위와 같다
    let paths = unsafe { texts(paths, n) };
    match sakadu::archive_mac::extract(archive, &paths) {
        Ok(out) => {
            let mut b = SakaduRows::default();
            for p in &out {
                let is_dir = std::fs::metadata(p).is_ok_and(|m| m.is_dir());
                b.push(0, false, is_dir, sakadu::util::file_name(p), p);
            }
            b.finish()
        }
        Err(e) => fail(&e),
    }
}

/// 지금 꺼내는 것과 기다리는 꺼내기를 모두 그만두게 한다 (Esc). 그만둔 꺼내기는 '그만뒀어요'(sakadu_archive_note 3)로 실패한다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_archive_cancel() {
    sakadu::archive_mac::cancel();
}

/// 그만두라는 표시를 내린다: 앱이 맡긴 꺼내기가 다 끝났을 때 부른다 (다음 꺼내기는 그대로 한다)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_archive_reset_cancel() {
    sakadu::archive_mac::reset_cancel();
}

/// 앞서 끈 사카두가 꺼내 두고 간 임시 폴더를 치운다 (그 프로세스가 없고 하루 지난 것만). 디스크를 본다: 뒷줄에서 부른다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_archive_clean_old() {
    sakadu::archive_mac::clean_old();
}

/// 압축 파일 안의 알림 (공용 코드의 말): 0 읽기만 해요, 1 꺼내는 중, 2 훑어볼 수 없어요, 3 꺼내기를 그만뒀어요. 앱이 끝날 때까지 유효하다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_archive_note(which: u32) -> *const c_char {
    use sakadu::archive_mac::{CANCELLED, EXTRACTING, NO_LOOK, READ_ONLY};
    static NOTES: std::sync::OnceLock<[CString; 4]> = std::sync::OnceLock::new();
    let notes = NOTES.get_or_init(|| [READ_ONLY, EXTRACTING, NO_LOOK, CANCELLED].map(c_string));
    notes.get(which as usize).map_or(ptr::null(), |s| s.as_ptr())
}

// ── 줄 묶음 (작업 공간·즐겨찾기) ─────────────────────────

/// 사이드바 같은 곳에 보일 한 줄
#[repr(C)]
pub struct SakaduRow {
    /// 0 항목, 1 묶음 머리(즐겨찾기 그룹)
    pub kind: u32,
    /// 묶음 머리면 접혀 있는지
    pub collapsed: bool,
    pub is_dir: bool,
    /// 보일 이름
    pub name: *const c_char,
    /// 경로 (묶음 머리는 빈 글자)
    pub path: *const c_char,
}

/// 줄 묶음. 줄 안의 글자는 묶음을 풀 때까지 유효하다
#[derive(Default)]
pub struct SakaduRows {
    strings: Vec<CString>,
    rows: Vec<SakaduRow>,
}

impl SakaduRows {
    /// 최근 위치, 검색 대상, 접근이 필요한 폴더는 모두 마지막 이름과 전체 경로를 넘긴다.
    fn folders(dirs: &[String]) -> *mut SakaduRows {
        let mut rows = Self::default();
        for dir in dirs {
            rows.push(0, false, true, sakadu::util::file_name(dir), dir);
        }
        rows.finish()
    }

    fn push(&mut self, kind: u32, collapsed: bool, is_dir: bool, name: &str, path: &str) {
        let name = c_string(name);
        let path = c_string(path);
        self.rows.push(SakaduRow { kind, collapsed, is_dir, name: name.as_ptr(), path: path.as_ptr() });
        self.strings.push(name);
        self.strings.push(path);
    }

    fn item(&mut self, f: &Favorite) {
        self.push(0, false, f.is_dir, &f.name, &f.path);
    }

    fn finish(self) -> *mut SakaduRows {
        Box::into_raw(Box::new(self))
    }
}

/// 줄 수
///
/// # Safety
/// `r`은 null이거나 풀지 않은 줄 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_rows_count(r: *const SakaduRows) -> usize {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { r.as_ref() }.map_or(0, |r| r.rows.len())
}

/// 줄 배열
///
/// # Safety
/// `r`은 null이거나 풀지 않은 줄 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_rows_items(r: *const SakaduRows) -> *const SakaduRow {
    // SAFETY: 부르는 쪽이 유효한 묶음을 넘긴다
    unsafe { r.as_ref() }.map_or(ptr::null(), |r| r.rows.as_ptr())
}

/// 줄 묶음을 푼다
///
/// # Safety
/// `r`은 null이거나 이 라이브러리가 돌려준 줄 묶음이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_rows_free(r: *mut SakaduRows) {
    if !r.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(r) });
    }
}

// ── 즐겨찾기 ───────────────────────────────────────────

/// 즐겨찾기 (어느 작업 공간에서나 보이는 것). 사이드바에 보일 차례대로: 그룹 없는 항목, 그다음 그룹 머리와 (펼친 그룹이면) 그 안 항목.
/// 설정 폴더(~/Library/Application Support/Sakadu/favorites.txt)를 읽는다. 없으면 빈 묶음.
/// 줄의 차례: 그룹 없는 항목들, 그다음 그룹마다 머리 줄(kind 1)과 그 안의 항목들 (접힌 그룹도). 그룹 번호는 머리 줄의 차례다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_favorites_load() -> *mut SakaduRows {
    let favs = favorites::load();
    let mut b = SakaduRows::default();
    // 접힌 그룹 안의 것도 넘긴다 (화면이 접고 펼친다. 명령 메뉴는 접힌 그룹 안의 것도 찾는다)
    for row in favs.all_rows() {
        match row {
            Row::Group(g) => {
                let group = &favs.groups[g];
                b.push(1, group.collapsed, false, &group.name, "");
            }
            Row::Item { group: None, index } => b.item(&favs.items[index]),
            Row::Item { group: Some(g), index } => b.item(&favs.groups[g].items[index]),
        }
    }
    b.finish()
}

/// 즐겨찾기 파일이 있는지 (없을 때만 앱이 맥의 기본 폴더들을 보인다)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_favorites_exist() -> bool {
    favorites::exists()
}

fn give_error(error: *mut *mut c_char, e: &std::io::Error) {
    if !error.is_null() {
        // SAFETY: 부르는 쪽이 null이거나 쓸 수 있는 포인터를 넘긴다
        unsafe { *error = give_string(&e.to_string()) };
    }
}

/// 즐겨찾기에 넣고 저장한다 (그룹 없는 자리 끝에, 이미 있는 것은 그대로). 새로 넣은 개수, 저장하지 못했으면 -1이고 `error`에 까닭
///
/// # Safety
/// `paths`는 `n`개의 NUL로 끝나는 UTF-8 문자열, `is_dirs`는 `n`개의 값, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_add(paths: *const *const c_char, is_dirs: *const bool, n: usize, error: *mut *mut c_char) -> isize {
    // SAFETY: 부르는 쪽이 n개의 값들을 넘긴다
    let Some(items) = (unsafe { path_items(paths, is_dirs, n) }) else { return 0 };
    let mut added = 0;
    let done = favorites::update(|f| {
        added = items.iter().filter(|(p, d)| f.add(p, *d)).count();
        // 파일이 아직 없으면 넣은 것이 없어도 쓴다 (보이던 기본 폴더들을 그대로 적어 둘 때)
        added > 0 || !favorites::exists()
    });
    match done {
        Ok(_) => added as isize,
        Err(e) => {
            give_error(error, &e);
            -1
        }
    }
}

/// 그 경로를 즐겨찾기에서 빼고 저장한다. 뺐으면 true. 저장하지 못했으면 false이고 `error`에 까닭
///
/// # Safety
/// `path`는 null이거나 NUL로 끝나는 UTF-8 문자열, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_remove(path: *const c_char, error: *mut *mut c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return false };
    favorites_change(error, |f| f.remove_path(path))
}

/// 즐겨찾기를 읽어 change로 고치고, 바뀌었으면 저장한다. 바뀌어 저장했으면 true. 저장하지 못했으면 false이고 `error`에 까닭
fn favorites_change(error: *mut *mut c_char, change: impl FnOnce(&mut favorites::Favorites) -> bool) -> bool {
    match favorites::update(change) {
        Ok(done) => done,
        Err(e) => {
            give_error(error, &e);
            false
        }
    }
}

/// 그룹 번호: 음수면 그룹 없음
fn group_of(g: isize) -> Option<usize> {
    usize::try_from(g).ok()
}

/// 그 경로의 즐겨찾기에 표시 이름을 붙이고 저장한다 (빈 이름이면 경로의 끝 이름으로 되돌린다). 바뀌었으면 true
///
/// # Safety
/// `path`·`name`은 null이거나 NUL로 끝나는 UTF-8 문자열, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_name(path: *const c_char, name: *const c_char, error: *mut *mut c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let (Some(path), Some(name)) = (unsafe { str_of(path) }, unsafe { str_of(name) }) else { return false };
    favorites_change(error, |f| f.name_item(path, name))
}

/// 그 경로의 즐겨찾기를 그룹 `group`(음수면 그룹 없음)의 `index`번째 자리로 옮기고 저장한다.
/// `index`는 그 항목을 빼낸 뒤의 자리다 (끝을 넘으면 끝). 자리가 바뀌었으면 true
///
/// # Safety
/// `path`는 null이거나 NUL로 끝나는 UTF-8 문자열, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_move(path: *const c_char, group: isize, index: usize, error: *mut *mut c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return false };
    favorites_change(error, |f| {
        let Some(from) = f.find(path) else { return false };
        f.move_item_to(from, group_of(group), index).is_some_and(|to| to != from)
    })
}

/// 그 경로의 즐겨찾기를 보이는 줄들 사이 `gap`번째 틈에 끌어 놓고 저장한다 (sakadu::favorites::drop_item.
/// 틈은 즐겨찾기 구역의 보이는 줄을 끄는 줄까지 센 번호: 0이면 맨 위). 자리가 바뀌었으면 true
///
/// # Safety
/// `path`는 null이거나 NUL로 끝나는 UTF-8 문자열, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_drop(path: *const c_char, gap: usize, error: *mut *mut c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return false };
    favorites_change(error, |f| f.drop_item(path, gap))
}

/// 그룹 g를 보이는 줄들 사이 `gap`번째 틈에 끌어 놓고 저장한다 (drop_group: 그룹은 그룹끼리만 자리를 바꾼다). 자리가 바뀌었으면 true
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_group_drop(g: usize, gap: usize, error: *mut *mut c_char) -> bool {
    favorites_change(error, |f| f.drop_group(g, gap))
}

/// 새 그룹을 맨 끝에 만들고 저장한다 (이름은 '새 그룹': 만들자마자 화면이 이름을 고치게 한다). 그 그룹의 번호, 저장하지 못했으면 -1
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_group_add(error: *mut *mut c_char) -> isize {
    let mut at = 0;
    if favorites_change(error, |f| {
        at = f.add_group(favorites::NEW_GROUP.to_string());
        true
    }) {
        at as isize
    } else {
        -1
    }
}

/// 그룹 g의 이름을 고치고 저장한다 (빈 이름이면 그대로). 바뀌었으면 true
///
/// # Safety
/// `name`은 null이거나 NUL로 끝나는 UTF-8 문자열, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_group_name(g: usize, name: *const c_char, error: *mut *mut c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(name) = (unsafe { str_of(name) }) else { return false };
    favorites_change(error, |f| f.name_group(g, name))
}

/// 그룹 g를 접거나 펼치고 저장한다. 바뀌었으면 true
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_group_collapse(g: usize, collapsed: bool, error: *mut *mut c_char) -> bool {
    favorites_change(error, |f| f.set_collapsed(g, collapsed))
}

/// 그룹 from을 자리 to로 옮기고 저장한다 (to는 옮긴 뒤의 자리, 끝을 넘으면 끝). 자리가 바뀌었으면 true
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_group_move(from: usize, to: usize, error: *mut *mut c_char) -> bool {
    favorites_change(error, |f| f.move_group(from, to).is_some_and(|at| at != from))
}

/// 그룹 g를 없애고 저장한다: `keep_items`면 안의 항목은 그룹 없는 자리 끝으로 옮기고(그룹 풀기), 아니면 함께 지운다. 없앴으면 true
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_favorites_group_remove(g: usize, keep_items: bool, error: *mut *mut c_char) -> bool {
    favorites_change(error, |f| {
        if g >= f.groups.len() {
            return false;
        }
        if keep_items { f.ungroup(g) } else { f.delete_group(g) }
        true
    })
}

// ── 작업 공간 ──────────────────────────────────────────

/// 확인용: 설정 폴더를 `dir`로 돌린다 (앱의 자체 시험과 그림 찍기가 사용자의 설정 파일을 읽거나 쓰지 않게). null이면 원래 폴더로
///
/// # Safety
/// `dir`은 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_config_dir_testing(dir: *const c_char) {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    sakadu::util::set_config_dir(unsafe { str_of(dir) }.map(std::path::PathBuf::from));
}

/// 작업 공간 목록 (workspaces.txt). 지금 작업 공간 번호는 sakadu_workspaces_current.
/// 앱이 켜 있는 동안 하나를 들고 고쳐 쓴다 (화면 줄에서만 부른다)
pub struct SakaduWorkspaces {
    list: workspaces::Workspaces,
    /// 시작할 때 읽은 세션: 작업 공간과 상관없는 값(모양, 최근 위치)을 저장할 때 그대로 돌려 쓴다
    base: Option<Session>,
    names: Vec<CString>,
    colors: Vec<CString>,
}

impl SakaduWorkspaces {
    fn new(list: workspaces::Workspaces, base: Option<Session>) -> SakaduWorkspaces {
        let mut w = SakaduWorkspaces { list, base, names: Vec::new(), colors: Vec::new() };
        w.refresh();
        w
    }

    /// 세션에만 적는 설정이나 최근 위치를 바꿀 때, 세션 파일이 없었으면 지금 화면에서 한번 만든다.
    fn session_mut(&mut self) -> Option<&mut Session> {
        if self.base.is_none() {
            self.base = self.list.session(None);
        }
        self.base.as_mut()
    }

    /// 목록을 고친 뒤: 빌려주는 이름·색 글자를 다시 만든다
    fn refresh(&mut self) {
        self.names = self.list.list.iter().map(|w| c_string(&w.name)).collect();
        self.colors = self.list.list.iter().map(|w| c_string(&w.color)).collect();
    }
}

/// 작업 공간과 지난번 화면을 읽는다 (~/Library/Application Support/Sakadu/workspaces.txt, session.txt). 없으면 빈 목록.
/// 지난번 화면이 지금 공간의 것이면 그 화면이 지금 공간의 화면이 된다 (workspaces::opening).
/// 세션 파일이 없으면 새로 설치한 것으로 보고 설정은 session::mac_first_run
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_workspaces_load() -> *mut SakaduWorkspaces {
    let mut list = workspaces::load();
    let base = session::load();
    list.opening(base.as_ref());
    Box::into_raw(Box::new(SakaduWorkspaces::new(list, Some(base.unwrap_or_else(session::mac_first_run)))))
}

/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_count(w: *const SakaduWorkspaces) -> usize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.map_or(0, |w| w.list.list.len())
}

/// 지금 작업 공간 번호. 목록이 비었으면 -1
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_current(w: *const SakaduWorkspaces) -> isize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.list.current).map_or(-1, |c| c as isize)
}

/// i번 작업 공간 이름. 목록을 풀 때까지 유효하다 (없는 번호면 null)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_name(w: *const SakaduWorkspaces, i: usize) -> *const c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.names.get(i)).map_or(ptr::null(), |s| s.as_ptr())
}

/// i번 작업 공간 색 이름 ("blue"·"purple"·…, 빈 글자면 강조 색을 따른다)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_color(w: *const SakaduWorkspaces, i: usize) -> *const c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.colors.get(i)).map_or(ptr::null(), |s| s.as_ptr())
}

/// i번 작업 공간에 고정한 폴더·파일 (사이드바 맨 위 구역). 없는 번호면 빈 묶음
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_pins(w: *const SakaduWorkspaces, i: usize) -> *mut SakaduRows {
    let mut b = SakaduRows::default();
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    if let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) {
        for f in &ws.pins {
            b.item(f);
        }
    }
    b.finish()
}

/// i번 작업 공간의 화면 나누기 (0 한 칸, 1 좌우 두 칸, 2 위아래 두 칸, 3 세 칸, 4 네 칸). 없는 번호면 0
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_layout(w: *const SakaduWorkspaces, i: usize) -> u8 {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)).map_or(0, |ws| ws.state.layout.min(4))
}

/// i번 작업 공간의 지금 칸 번호
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_active_pane(w: *const SakaduWorkspaces, i: usize) -> usize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)).map_or(0, |ws| ws.state.active)
}

/// i번 작업 공간에 적힌 숨김 항목 보기
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_hidden(w: *const SakaduWorkspaces, i: usize) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)).is_some_and(|ws| ws.state.show_hidden)
}

/// i번 작업 공간에 적힌 칸 수 (화면 나누기의 칸 수보다 많을 수 있다: 접어 둔 칸도 적혀 있다)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_pane_count(w: *const SakaduWorkspaces, i: usize) -> usize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)).map_or(0, |ws| ws.state.panes.len())
}

/// i번 작업 공간의 p번 칸에 열려 있던 탭들 (경로. 시작 화면은 "::start", 내 PC는 "::computer").
/// null이 아닌 곳에 그 칸의 지금 탭 번호, 정렬 열(pane::SortKey의 번호)과 내림차순, 보기(pane::ViewMode의 번호)를 담는다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, 나머지는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_pane(w: *const SakaduWorkspaces, i: usize, p: usize, active: *mut usize, sort_key: *mut u8, sort_desc: *mut bool, view: *mut u8) -> *mut SakaduRows {
    let mut b = SakaduRows::default();
    let (mut a, mut key, mut desc, mut v) = (0, 0, false, 0);
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    if let Some(pane) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)).and_then(|ws| ws.state.panes.get(p)) {
        for t in &pane.tabs {
            b.push(0, false, true, t, t);
        }
        (a, key, desc, v) = (pane.active.min(pane.tabs.len().saturating_sub(1)), pane.sort_key, pane.sort_desc, pane.view);
    }
    // SAFETY: 부르는 쪽이 null이거나 쓸 수 있는 포인터를 넘긴다
    unsafe {
        if !active.is_null() {
            *active = a;
        }
        if !sort_key.is_null() {
            *sort_key = key;
        }
        if !sort_desc.is_null() {
            *sort_desc = desc;
        }
        if !view.is_null() {
            *view = v;
        }
    }
    b.finish()
}

/// 지금 화면 (작업 공간이 따라갈 부분). sakadu_screen_pane으로 칸을 차례로 넣는다
pub struct SakaduScreen(workspaces::Screen);

/// `layout`은 sakadu_workspace_layout과 같은 번호, `active`는 지금 칸
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_screen_new(layout: u8, active: usize, show_hidden: bool) -> *mut SakaduScreen {
    Box::into_raw(Box::new(SakaduScreen(workspaces::Screen { layout, active, show_hidden, split: None, cols: Vec::new(), preview: None, panes: Vec::new() })))
}

/// 칸 하나를 넣는다: 탭 경로 `n`개, 지금 탭, 정렬, 보기 (sakadu_workspace_pane과 같은 번호)
///
/// # Safety
/// `s`는 null이거나 풀지 않은 화면, `tabs`는 `n`개의 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_screen_pane(s: *mut SakaduScreen, tabs: *const *const c_char, n: usize, active: usize, sort_key: u8, sort_desc: bool, view: u8) {
    // SAFETY: 부르는 쪽이 유효한 화면과 문자열들을 넘긴다
    let (Some(s), tabs) = (unsafe { s.as_mut() }, unsafe { texts(tabs, n) }) else { return };
    s.0.panes.push(session::PaneState { tabs, active, cols: sakadu::pane::DEFAULT_COLS, sort_key, sort_desc, view });
}

/// 방금 넣은 칸의 열 너비를 넣는다 (날짜, 종류, 크기 열. 세션의 cols와 같은 차례).
/// 넣지 않은 칸은 그 공간에 있던 너비를 그대로 둔다
///
/// # Safety
/// `s`는 null이거나 풀지 않은 화면
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_screen_cols(s: *mut SakaduScreen, date: f32, kind: f32, size: f32) {
    // SAFETY: 부르는 쪽이 유효한 화면을 넘긴다
    let Some(s) = (unsafe { s.as_mut() }) else { return };
    let n = s.0.panes.len();
    if n > 0 {
        s.0.cols.resize(n, None);
        s.0.cols[n - 1] = Some([date, kind, size]);
    }
}

/// i번 작업 공간의 p번 칸에 적힌 열 너비를 `out`의 세 자리(날짜, 종류, 크기)에 담는다.
/// 고친 적이 없으면(기본값 그대로면) false. 날짜 자리의 0은 '알아서'(Windows의 자동 너비)다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `out`은 null이거나 f32 셋을 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_pane_cols(w: *const SakaduWorkspaces, i: usize, p: usize, out: *mut f32) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(cols) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)).and_then(|ws| ws.state.panes.get(p)).map(|pane| pane.cols) else { return false };
    if out.is_null() || cols == sakadu::pane::DEFAULT_COLS {
        return false;
    }
    let date = if cols[0] == sakadu::pane::DATE_AUTO { 0.0 } else { cols[0] };
    // SAFETY: 부르는 쪽이 f32 셋을 쓸 수 있는 곳을 넘긴다
    unsafe { std::slice::from_raw_parts_mut(out, 3) }.copy_from_slice(&[date, cols[1], cols[2]]);
    true
}

/// 칸 사이 나눔 자리를 넣는다 (0~1의 비율: `x`는 세로 줄의 자리, `y`는 가로 줄의 자리. 나란히 세 칸이면 `y`가 둘째 세로 줄).
/// 넣지 않으면 그 공간에 있던 자리를 그대로 둔다
///
/// # Safety
/// `s`는 null이거나 풀지 않은 화면
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_screen_split(s: *mut SakaduScreen, x: f32, y: f32) {
    // SAFETY: 부르는 쪽이 유효한 화면을 넘긴다
    if let Some(s) = unsafe { s.as_mut() } {
        s.0.split = Some((x, y));
    }
}

/// 미리 보기 창(⌥P)이 열려 있는지와 고정한 파일(`pin`, null이면 고정 없음)을 넣는다 (세션의 preview·pin. Windows와 같은 자리).
/// 넣지 않으면 그 공간에 있던 값을 그대로 둔다
///
/// # Safety
/// `s`는 null이거나 풀지 않은 화면, `pin`은 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_screen_preview(s: *mut SakaduScreen, on: bool, pin: *const c_char) {
    // SAFETY: 부르는 쪽이 유효한 화면과 문자열을 넘긴다
    let pin = unsafe { str_of(pin) }.map(str::to_string);
    if let Some(s) = unsafe { s.as_mut() } {
        s.0.preview = Some((on, pin));
    }
}

/// # Safety
/// `s`는 null이거나 sakadu_screen_new가 돌려준 화면이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_screen_free(s: *mut SakaduScreen) {
    if !s.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(s) });
    }
}

/// 지금 작업 공간에 지금 화면을 적는다 (파일에는 쓰지 않는다). 공간이 하나도 없으면 '기본'이 생긴다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `screen`은 null이거나 풀지 않은 화면
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_follow(w: *mut SakaduWorkspaces, screen: *const SakaduScreen) {
    // SAFETY: 부르는 쪽이 유효한 목록과 화면을 넘긴다
    let (Some(w), Some(screen)) = (unsafe { w.as_mut() }, unsafe { screen.as_ref() }) else { return };
    w.list.follow(&screen.0);
    w.refresh();
}

/// i번 작업 공간으로 바꾼다 (지금 화면은 먼저 sakadu_workspaces_follow로 적어 둔다). 바꿨으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_switch(w: *mut SakaduWorkspaces, i: usize) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_mut() }.is_some_and(|w| w.list.switch(i))
}

/// 지금 화면으로 새 작업 공간을 만들어 그리로 옮긴다. 이름은 `title`에서 (비면 "작업 공간 N", 겹치면 번호를 붙인다). 그 공간의 번호
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `title`은 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_add(w: *mut SakaduWorkspaces, title: *const c_char) -> isize {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), title) = (unsafe { w.as_mut() }, unsafe { str_of(title) }.unwrap_or("")) else { return -1 };
    // 색을 정하지 않은 공간은 맥 설정의 강조 색을 쓴다 (예전 시제품과 같다)
    let i = w.list.add(title, "system");
    w.refresh();
    i as isize
}

/// 지금 작업 공간의 고정한 줄에 이름을 붙인다 (빈 이름이면 경로의 끝 이름). 바뀌었으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, 나머지는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_name_pin(w: *mut SakaduWorkspaces, path: *const c_char, name: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(path), Some(name)) = (unsafe { w.as_mut() }, unsafe { str_of(path) }, unsafe { str_of(name) }) else { return false };
    w.list.current_mut().is_some_and(|ws| ws.name_pin(path, name))
}

/// 지금 작업 공간의 고정한 줄을 gap번째 틈에 끌어 놓는다 (틈은 끄는 줄도 센 번호). 자리가 바뀌었으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `path`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_drop_pin(w: *mut SakaduWorkspaces, path: *const c_char, gap: usize) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(path)) = (unsafe { w.as_mut() }, unsafe { str_of(path) }) else { return false };
    w.list.current_mut().is_some_and(|ws| ws.drop_pin(path, gap))
}

/// 지금 작업 공간의 고정을 켜고 끈다: 모두 이미 고정돼 있으면 풀고, 아니면 고정한다. 1 고정했다, 0 풀었다, -1 한 일이 없다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `paths`는 `n`개의 NUL로 끝나는 UTF-8 문자열, `is_dirs`는 `n`개의 값
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_toggle_pins(w: *mut SakaduWorkspaces, paths: *const *const c_char, is_dirs: *const bool, n: usize) -> i32 {
    // SAFETY: 부르는 쪽이 유효한 목록과 n개의 값들을 넘긴다
    let (Some(w), Some(items)) = (unsafe { w.as_mut() }, unsafe { path_items(paths, is_dirs, n) }) else { return -1 };
    match w.list.current_mut().and_then(|ws| ws.toggle_pins(&items)) {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    }
}

/// 지금 작업 공간에 그 경로가 고정돼 있는지
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `path`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_pinned(w: *const SakaduWorkspaces, path: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(path)) = (unsafe { w.as_ref() }, unsafe { str_of(path) }) else { return false };
    w.list.current().is_some_and(|ws| ws.pin_index(path).is_some())
}

/// i번 작업 공간의 이름을 고친다. 비었거나 그대로면 두고, 다른 공간과 겹치면 번호를 붙인다. 고쳤으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `name`은 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_rename(w: *mut SakaduWorkspaces, i: usize, name: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(name)) = (unsafe { w.as_mut() }, unsafe { str_of(name) }) else { return false };
    let done = w.list.rename(i, name);
    w.refresh();
    done
}

/// i번 작업 공간의 색을 고른다 ("blue"·"purple"·"orange"·"green"·"pink"·"teal", 빈 글자면 강조 색을 따른다). 바꿨으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `color`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_color(w: *mut SakaduWorkspaces, i: usize, color: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(color)) = (unsafe { w.as_mut() }, unsafe { str_of(color) }) else { return false };
    let done = w.list.set_color(i, color);
    w.refresh();
    done
}

/// 고를 수 있는 색의 개수와 n번째 색 이름 (풀지 않는다. 없는 번호면 null)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_workspace_color_choice(n: usize) -> *const c_char {
    static NAMES: std::sync::OnceLock<[CString; workspaces::COLORS.len()]> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| workspaces::COLORS.map(c_string)).get(n).map_or(ptr::null(), |c| c.as_ptr())
}

/// 작업 공간 from을 자리 to로 옮긴다 (to는 옮긴 뒤의 자리). 지금 공간은 같은 공간을 따라간다. 옮겼으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_move(w: *mut SakaduWorkspaces, from: usize, to: usize) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    let done = w.list.move_space(from, to);
    w.refresh();
    done
}

/// i번 작업 공간의 미리 보기 창: 열려 있는지(`on`)와 고정한 파일 (없으면 null. 받은 문자열은 sakadu_string_free로 푼다)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `on`은 null이거나 쓸 수 있는 자리
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_preview(w: *const SakaduWorkspaces, i: usize, on: *mut bool) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록과 자리를 넘긴다
    let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) else { return ptr::null_mut() };
    // SAFETY: 위와 같다
    if let Some(on) = unsafe { on.as_mut() } {
        *on = ws.state.preview;
    }
    ws.state.pin.as_deref().filter(|_| ws.state.preview).map_or(ptr::null_mut(), give_string)
}

/// i번 작업 공간의 칸 사이 나눔 자리 (sakadu_screen_split과 같은 비율). 없는 번호면 false
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `x`·`y`는 null이거나 쓸 수 있는 자리
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_split(w: *const SakaduWorkspaces, i: usize, x: *mut f32, y: *mut f32) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 자리를 넘긴다
    let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) else { return false };
    let (lo, hi) = workspaces::SPLIT_RANGE;
    // SAFETY: 위와 같다
    unsafe {
        if let Some(x) = x.as_mut() {
            *x = ws.state.split.0.clamp(lo, hi);
        }
        if let Some(y) = y.as_mut() {
            *y = ws.state.split.1.clamp(lo, hi);
        }
    }
    true
}

/// i번 작업 공간의 고른 아이콘: 설정 폴더에 넣어 둔 PNG 사본의 경로 (sakadu_string_free로 푼다).
/// 고르지 않았거나 사본이 없으면 null (기본 그림으로 보인다)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_icon(w: *const SakaduWorkspaces, i: usize) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) else { return ptr::null_mut() };
    ws_icon::dir()
        .and_then(|dir| ws_icon::path_in(&dir, &ws.icon))
        .filter(|p| p.is_file())
        .and_then(|p| p.to_str().map(give_string))
        .unwrap_or(ptr::null_mut())
}

/// i번 작업 공간의 아이콘을 PNG 파일 `src`로 바꾼다 (sakadu::ws_icon::assign: 사본을 설정 폴더에 넣고 식별자만 적는다).
/// `decode`는 그 그림이 풀리는지 앱이 보는 함수다 (맥의 그림 풀기). 넣지 못하면 false이고 `error`에 알릴 말 (sakadu_string_free로 푼다).
/// 파일에는 sakadu_workspaces_save로 적는다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `src`는 null이거나 NUL로 끝나는 UTF-8 문자열, `error`는 null이거나 쓸 수 있는 자리.
/// `decode`는 넘긴 경로를 부르는 동안만 읽는다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_icon(w: *mut SakaduWorkspaces, i: usize, src: *const c_char, decode: Option<extern "C" fn(*const c_char) -> bool>, error: *mut *mut c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(src), Some(decode)) = (unsafe { w.as_mut() }, unsafe { str_of(src) }, decode) else { return false };
    let Some(dir) = ws_icon::dir() else { return false };
    if i >= w.list.list.len() {
        return false;
    }
    let decode = |p: &std::path::Path| p.to_str().map(c_string).filter(|c| decode(c.as_ptr())).map(|_| ());
    match ws_icon::assign(&mut w.list, i, &dir, std::path::Path::new(src), decode) {
        Ok(_) => {
            ws_icon::prune(&dir, &w.list);
            true
        }
        Err(e) => {
            if !error.is_null() {
                // SAFETY: 부르는 쪽이 쓸 수 있는 자리를 넘긴다
                unsafe { *error = give_string(&e.message()) };
            }
            false
        }
    }
}

/// 고를 수 있는 기본 아이콘의 k번째 (sakadu::ws_icon::BUILTIN의 차례): wsicon=에 적는 이름을 돌려주고 `name`에 보이는 이름을 넣는다
/// (둘 다 sakadu_string_free로 푼다). `group_start`에는 여기서 새 묶음이 시작하는지 (메뉴의 구분선). 끝을 넘으면 null.
/// 그림은 앱이 이름에 맞춰 그린다 (공용 코드의 글자 번호는 Windows 글꼴의 것이다)
///
/// # Safety
/// `name`과 `group_start`는 null이거나 쓸 수 있는 자리
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_builtin_icon(k: usize, name: *mut *mut c_char, group_start: *mut bool) -> *mut c_char {
    let Some(b) = ws_icon::BUILTIN.get(k) else { return ptr::null_mut() };
    // SAFETY: 부르는 쪽이 쓸 수 있는 자리를 넘긴다
    unsafe {
        if !name.is_null() {
            *name = give_string(b.1);
        }
        if !group_start.is_null() {
            *group_start = ws_icon::GROUP_STARTS.contains(&k);
        }
    }
    give_string(b.0)
}

/// i번 작업 공간이 고른 기본 아이콘의 이름 (sakadu_string_free로 푼다). 기본 아이콘을 고르지 않았으면 null
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_builtin_icon(w: *const SakaduWorkspaces, i: usize) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) else { return ptr::null_mut() };
    if ws_icon::builtin(&ws.icon).is_some() { give_string(&ws.icon) } else { ptr::null_mut() }
}

/// i번 작업 공간의 한 줄 요약 (sakadu::workspaces::summary. Windows의 Workspace 목록 메뉴와 같은 말: "두 칸 · 리뉴얼").
/// 없으면 null. 돌려준 글자는 sakadu_string_free로 푼다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspace_summary(w: *const SakaduWorkspaces, i: usize) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(ws) = unsafe { w.as_ref() }.and_then(|w| w.list.list.get(i)) else { return ptr::null_mut() };
    give_string(&workspaces::summary(&ws.state))
}

/// i번 작업 공간의 아이콘을 기본 아이콘 `id`로 바꾼다 (sakadu::ws_icon::assign_builtin. 쓰지 않게 된 사본은 지운다).
/// 모르는 이름이거나 이미 그 아이콘이면 false
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `id`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_builtin_icon(w: *mut SakaduWorkspaces, i: usize, id: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(id)) = (unsafe { w.as_mut() }, unsafe { str_of(id) }) else { return false };
    let done = ws_icon::assign_builtin(&mut w.list, i, id);
    if done && let Some(dir) = ws_icon::dir() {
        ws_icon::prune(&dir, &w.list);
    }
    done
}

/// i번 작업 공간을 기본 그림으로 되돌린다 (쓰지 않게 된 사본은 지운다). 바뀌었으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_reset_icon(w: *mut SakaduWorkspaces, i: usize) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    let done = ws_icon::reset(&mut w.list, i);
    if done && let Some(dir) = ws_icon::dir() {
        ws_icon::prune(&dir, &w.list);
    }
    done
}

/// i번 작업 공간을 지운다 (마지막 하나는 지우지 않는다). 지웠으면 true. 지금 공간이 바뀌었는지는 sakadu_workspaces_current로 본다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_remove(w: *mut SakaduWorkspaces, i: usize) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    let n = w.list.list.len();
    w.list.remove(i);
    w.refresh();
    w.list.list.len() < n
}

/// 다녀간 폴더를 최근 위치 맨 앞에 둔다 (sakadu::ui::start::note_recent: 같은 폴더는 한 번만, 20개까지). 세션 파일에는 저장할 때 적힌다.
/// 맨 앞이 이미 그 폴더면 그대로 두고 false
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `path`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_note_recent(w: *mut SakaduWorkspaces, path: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(path)) = (unsafe { w.as_mut() }, unsafe { str_of(path) }) else { return false };
    let Some(base) = w.session_mut() else { return false };
    if base.recent.first().map(String::as_str) == Some(path) {
        return false;
    }
    sakadu::ui::start::note_recent(&mut base.recent, &sakadu::pane::Location::Dir(path.to_string()))
}

/// 사이드바 설정 (세션 파일의 것. Windows와 같은 값): 0 폴더를 새 탭에서 열기(sidenewtab), 1 이미 열린 탭으로 가기(reusetab),
/// 2 즐겨찾기·위치를 고정한 곳보다 위에 두기(sidefirst=common), 4 시작 화면에 최근 위치 보이기(startrecent), 5 폴더 따라가기(treefollow),
/// 6 Link 함께 보기(linkzones, #168: 끄면 모든 칸에서 Link 구역을 숨긴다), 7 좁은 칸을 옆으로 밀어 보기(widecols: 끄면 뒤쪽 열을 숨긴다),
/// 9 시작 화면의 기능 카드(tips).
/// 세션 파일이 아직 없으면 session::mac_first_run (새 탭 켬, 열린 탭 켬, Global이 위, 최근 위치 켬, 폴더 따라가기 끔, Link 함께 보기 켬, 옆으로 밀어 보기 켬)
fn side_flag(look: &mut session::Look, which: u32) -> Option<&mut bool> {
    match which {
        0 => Some(&mut look.side_new_tab),
        1 => Some(&mut look.reuse_tab),
        2 => Some(&mut look.side_common_first),
        4 => Some(&mut look.start_recent),
        5 => Some(&mut look.tree_follow),
        6 => Some(&mut look.link_zones),
        7 => Some(&mut look.wide_cols),
        9 => Some(&mut look.tips),
        _ => None,
    }
}

/// 세션의 켜고 끄는 설정: 사이드바의 것(side_flag)에 더해 3 미리 보기 카드(autopreview. 맥 앱의 값: 끄지 않았으면 켜져 있다)
fn session_flag(s: &mut Session, which: u32) -> Option<&mut bool> {
    match which {
        3 => Some(&mut s.auto_preview),
        _ => side_flag(&mut s.look, which),
    }
}

/// 사이드바의 Link 구역을 접었는지 (세션의 fold=links, #168. Windows와 같은 자리)
const FOLD_LINKS: &str = "links";

/// 세션의 설정 하나를 읽는다 (which는 session_flag의 번호, 8은 사이드바의 Link 구역을 접었는지). 모르는 번호면 false
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_side(w: *const SakaduWorkspaces, which: u32) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let base = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref());
    if which == 3 {
        // 세션 파일이 아직 없으면 켜져 있다
        return base.is_none_or(|b| b.auto_preview);
    }
    if which == 8 {
        return base.is_some_and(|b| b.folded.iter().any(|f| f == FOLD_LINKS));
    }
    let mut look = base.map(|b| b.look.clone()).unwrap_or_default();
    side_flag(&mut look, which).is_some_and(|f| *f)
}

/// 사이드바 설정 하나를 바꾼다. 세션 파일에는 저장할 때 적힌다. 바뀌었으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_side(w: *mut SakaduWorkspaces, which: u32, on: bool) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    if which == 8 {
        let Some(b) = w.session_mut() else { return false };
        let was = b.folded.iter().any(|f| f == FOLD_LINKS);
        b.folded.retain(|f| f != FOLD_LINKS);
        if on {
            b.folded.push(FOLD_LINKS.to_string());
        }
        return was != on;
    }
    let Some(flag) = w.session_mut().and_then(|b| session_flag(b, which)) else { return false };
    let changed = *flag != on;
    *flag = on;
    changed
}

/// 세션의 고르는 화면 설정 (Windows와 같은 값, 같은 자리): 0 테마(theme: system·light·dark), 1 날짜 꼴(dates: relative·full)
/// 고르는 화면 설정의 값들 (차례가 번호다): 0 테마, 1 날짜 꼴, 2 작업 공간 보기(ui::ws_switch::WsView), 3 레일을 둘 변(ui::rail::RailSide)
fn look_keys(which: u32) -> Option<Vec<&'static str>> {
    use sakadu::ui::{rail::RailSide, ws_switch::WsView};
    match which {
        0 => Some(vec!["system", "light", "dark"]),
        1 => Some(vec!["relative", "full"]),
        2 => Some(WsView::ALL.iter().map(|v| v.key()).collect()),
        3 => Some(RailSide::ALL.into_iter().map(|s| s.key()).collect()),
        _ => None,
    }
}

fn look_text(look: &mut session::Look, which: u32) -> Option<&mut String> {
    match which {
        0 => Some(&mut look.theme),
        1 => Some(&mut look.dates),
        2 => Some(&mut look.spaces),
        3 => Some(&mut look.rail),
        _ => None,
    }
}

/// 고르는 화면 설정 하나를 번호로 읽는다 (look_keys의 차례). 세션 파일이 없거나 모르는 값이면 0 (기본값)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_look(w: *const SakaduWorkspaces, which: u32) -> u32 {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let mut look = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).map(|b| b.look.clone()).unwrap_or_default();
    let (Some(keys), Some(text)) = (look_keys(which), look_text(&mut look, which)) else { return 0 };
    keys.iter().position(|k| k == text).unwrap_or(0) as u32
}

/// 고르는 화면 설정 하나를 바꾼다. 세션 파일에는 저장할 때 적힌다. 바뀌었으면 true (모르는 번호면 그대로 두고 false)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_look(w: *mut SakaduWorkspaces, which: u32, value: u32) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    let Some(key) = look_keys(which).and_then(|keys| keys.get(value as usize).copied()) else { return false };
    let Some(text) = w.session_mut().and_then(|b| look_text(&mut b.look, which)) else { return false };
    let changed = text != key;
    *text = key.to_string();
    changed
}

/// 기본 보기 (#177, 세션의 defsort·defview): 정렬 값(pane::Arrange::code), 내림차순, 보기 번호(pane::ViewMode::code).
/// 세션 파일이 없거나 줄이 없으면 이름 오름차순·분류 없음, 자세히(0)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, 나머지는 null이거나 쓸 수 있는 자리
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_default_view(w: *const SakaduWorkspaces, sort_key: *mut u8, sort_desc: *mut bool, view: *mut u8) {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let look = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).map(|b| b.look.clone()).unwrap_or_default();
    // SAFETY: 부르는 쪽이 쓸 수 있는 자리를 넘긴다 (null이면 건너뛴다)
    unsafe {
        if let Some(k) = sort_key.as_mut() {
            *k = look.def_sort.code();
        }
        if let Some(d) = sort_desc.as_mut() {
            *d = look.def_sort.desc;
        }
        if let Some(v) = view.as_mut() {
            *v = look.def_view.code();
        }
    }
}

/// 기본 보기를 바꾼다 (칸들은 그대로: 칸에 거는 것은 sakadu_workspaces_apply_view). 세션 파일에는 저장할 때 적힌다. 바뀌었으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_default_view(w: *mut SakaduWorkspaces, sort_key: u8, sort_desc: bool, view: u8) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(look) = (unsafe { w.as_mut() }).and_then(|w| w.session_mut()).map(|b| &mut b.look) else { return false };
    // 모르는 값은 공용 규칙대로 기본값으로 읽힌다 (파일을 다시 읽은 것과 같은 값을 둔다)
    let (sort, mode) = (sort_of(sort_key, sort_desc), sakadu::pane::ViewMode::from_code(view));
    let changed = (look.def_sort, look.def_view) != (sort, mode);
    (look.def_sort, look.def_view) = (sort, mode);
    changed
}

/// 모든 작업 공간에 저장된 칸에 같은 정렬·분류와 보기를 건다 (설정의 '모든 칸에 적용', workspaces::Workspaces::apply_view).
/// 탭·열 너비·지금 칸은 그대로. 바뀐 칸의 수. 파일에는 저장할 때 적힌다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_apply_view(w: *mut SakaduWorkspaces, sort_key: u8, sort_desc: bool, view: u8) -> usize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return 0 };
    w.list.apply_view(sort_of(sort_key, sort_desc), sakadu::pane::ViewMode::from_code(view))
}

/// 설정의 강조 색 키 (세션의 accent: Windows와 같은 값 "blue"·"green" …·"system". palette::ACCENTS).
/// 세션 파일이 없으면 기본값 "blue". 돌려준 글자는 sakadu_string_free로 푼다.
/// 화면의 강조 색은 Windows와 같게 지금 작업 공간의 색이고, 색을 고르지 않은 공간이면 이 값이다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_accent(w: *const SakaduWorkspaces) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let look = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).map(|b| b.look.clone()).unwrap_or_default();
    give_string(&look.accent)
}

/// 설정의 글꼴 (세션의 font: Windows와 같은 자리. 글꼴 무리 이름, 빈 글자면 기본 글꼴 = 맥은 시스템 글꼴).
/// 세션 파일이 없으면 빈 글자. 돌려준 글자는 sakadu_string_free로 푼다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_font(w: *const SakaduWorkspaces) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let look = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).map(|b| b.look.clone()).unwrap_or_default();
    give_string(&look.font)
}

/// 설정의 글꼴을 바꾼다 (빈 글자는 기본 글꼴). 세션 파일에는 저장할 때 적힌다.
/// 바뀌었으면 true. 제어 문자가 든 이름(세션 파일의 줄을 깬다)이나 너무 긴 이름은 받지 않는다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `name`은 null이거나 NUL로 끝나는 UTF-8 글자
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_font(w: *mut SakaduWorkspaces, name: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록과 글자를 넘긴다
    let (Some(w), Some(name)) = (unsafe { w.as_mut() }, unsafe { str_of(name) }) else { return false };
    let name = name.trim();
    if name.chars().any(char::is_control) || name.chars().count() > 128 {
        return false;
    }
    let Some(base) = w.session_mut() else { return false };
    if base.look.font == name {
        return false;
    }
    base.look.font = name.to_string();
    true
}

/// 사이드바의 늘 보일 곳 (세션의 places: Windows와 같은 값. 이름 desktop·downloads·documents·pictures·music·videos와 디스크 경로).
/// 한 줄에 하나. 세션 파일이 없으면 빈 글자. 돌려준 글자는 sakadu_string_free로 푼다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_places(w: *const SakaduWorkspaces) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let places = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).map(|b| b.look.places.join("\n")).unwrap_or_default();
    give_string(&places)
}

/// # Safety
/// w는 유효한 작업 공간, keys는 count개의 NUL로 끝나는 문자열 배열이다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_places(w: *mut SakaduWorkspaces, keys: *const *const c_char, count: usize) -> bool {
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    let places = unsafe { texts(keys, count) };
    // places=는 쉼표로 나누고 양끝 공백을 뺀다. 읽었을 때 달라지는 값은 적지 않는다.
    if places.len() != count || places.iter().any(|p| p.is_empty() || p.trim() != p || p.contains(',') || p.chars().any(char::is_control)) {
        return false;
    }
    if w.base.is_none() {
        w.base = w.list.session(None);
    }
    let Some(base) = w.base.as_mut() else { return false };
    if base.look.places == places {
        return false;
    }
    base.look.places = places;
    true
}

/// # Safety
/// w는 유효한 작업 공간, path는 NUL로 끝나는 새 탭 위치다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_new_tab(w: *mut SakaduWorkspaces, path: *const c_char) -> bool {
    let (Some(w), Some(path)) = (unsafe { w.as_mut() }, unsafe { str_of(path) }) else { return false };
    if !(matches!(path, session::NEW_TAB_START | session::NEW_TAB_SAME) || path.starts_with('/')) || path.chars().any(char::is_control) {
        return false;
    }
    if w.base.is_none() {
        w.base = w.list.session(None);
    }
    let Some(base) = w.base.as_mut() else { return false };
    if base.new_tab == path {
        return false;
    }
    base.new_tab = path.to_string();
    true
}

/// 사이드바 패널을 열어 두었는가 (세션의 side: Windows와 같은 값. `session::side_open`). 세션 파일이 없으면 연다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_panel_open(w: *const SakaduWorkspaces) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).is_none_or(|b| session::side_open(&b.side))
}

/// 사이드바 패널을 열고 접는다 (side=main·none). 세션 파일에는 저장할 때 적힌다. 바뀌었으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_panel_open(w: *mut SakaduWorkspaces, open: bool) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    let Some(b) = w.session_mut() else { return false };
    // 이미 그쪽이면 적힌 이름 그대로 둔다 (Windows가 적은 찾기 패널 search를 main으로 바꾸지 않게)
    if session::side_open(&b.side) == open {
        return false;
    }
    b.side = (if open { session::SIDE_MAIN } else { session::SIDE_NONE }).to_string();
    true
}

/// 사이드바 너비 (세션의 sidew: Windows와 같은 값, 같은 범위 `session::SIDE_W_RANGE`).
/// 세션 파일이 없거나 Windows의 기본 너비(`session::SIDE_W_DEFAULT`) 그대로면 0: 고친 적이 없다 (화면이 제 기본 너비를 쓴다)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_side_width(w: *const SakaduWorkspaces) -> f32 {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    match unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()) {
        Some(b) if b.side_w != session::SIDE_W_DEFAULT => b.side_w,
        _ => 0.0,
    }
}

/// 사이드바 너비를 바꾼다 (`session::SIDE_W_RANGE`로 묶는다. 숫자가 아니면 그대로 두고 false).
/// 세션 파일에는 저장할 때 적힌다. 바뀌었으면 true
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_set_side_width(w: *mut SakaduWorkspaces, width: f32) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    if !width.is_finite() {
        return false;
    }
    let Some(b) = w.session_mut() else { return false };
    let width = width.clamp(session::SIDE_W_RANGE.0, session::SIDE_W_RANGE.1);
    let changed = b.side_w != width;
    b.side_w = width;
    changed
}

/// 최근 위치에서 뺀다 (없어진 폴더)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `path`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_forget_recent(w: *mut SakaduWorkspaces, path: *const c_char) {
    // SAFETY: 부르는 쪽이 유효한 목록과 문자열을 넘긴다
    let (Some(w), Some(path)) = (unsafe { w.as_mut() }, unsafe { str_of(path) }) else { return };
    if let Some(base) = w.base.as_mut() {
        sakadu::ui::start::forget_recent(&mut base.recent, path);
    }
}

/// 최근 위치를 모두 지운다 (설정 › 일반 › 최근 위치 비우기, Windows와 같다). 세션 파일에는 저장할 때 적힌다. 지운 수를 돌려준다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_clear_recent(w: *mut SakaduWorkspaces) -> usize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(base) = (unsafe { w.as_mut() }).and_then(|w| w.base.as_mut()) else { return 0 };
    std::mem::take(&mut base.recent).len()
}

/// 최근 위치들 (최근 것이 앞. 줄마다 이름과 경로). sakadu_rows_free로 푼다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_recent(w: *const SakaduWorkspaces) -> *mut SakaduRows {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let recent = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).map(|base| base.recent.as_slice()).unwrap_or_default();
    SakaduRows::folders(recent)
}

/// 새 탭(⌘T·+)을 열 곳 (세션의 newtab2. Windows와 같은 값): "::start" 시작 화면, "::same" 지금 탭과 같은 폴더, 또는 폴더 경로.
/// 세션 파일이 없으면 시작 화면. `sakadu_string_free`로 푼다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_new_tab(w: *const SakaduWorkspaces) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let base = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref());
    give_string(base.map_or(session::NEW_TAB_START, |b| b.new_tab.as_str()))
}

// ── 새 탭 시작 화면 (sakadu::ui::start: Windows와 같은 자리 계산. 그리기는 앱이) ──

/// 시작 화면에 놓을 곳 하나 (고정한 것·Global): 보이는 이름, 경로, 폴더인지
#[repr(C)]
pub struct SakaduPlace {
    pub name: *const c_char,
    pub path: *const c_char,
    pub is_dir: bool,
}

/// 위치(디스크) 칸 하나: 이름과 남은·전체 바이트 (모르면 total 0: 막대 없이)
#[repr(C)]
pub struct SakaduStartDrive {
    pub name: *const c_char,
    pub free: u64,
    pub total: u64,
}

/// 시작 화면의 항목 하나. kind 0 고정한 폴더(이 공간에 고정·즐겨찾기), 1 최근 위치, 3 위치(drive번 디스크),
/// 4 기능 카드(drive번 기능. name은 카드 제목, path는 설명). name·path는 시작 화면을 풀 때까지 빌려준다 (위치는 path가 빈 글자)
#[repr(C)]
pub struct SakaduStartItem {
    pub kind: u32,
    pub drive: usize,
    pub rect: SakaduRect,
    pub name: *const c_char,
    pub path: *const c_char,
}

/// 시작 화면의 글자 한 줄 (구역 이름, 안내)
#[repr(C)]
pub struct SakaduStartText {
    pub text: *const c_char,
    pub rect: SakaduRect,
}

/// 계산한 시작 화면 (sakadu_start_free로 푼다)
pub struct SakaduStart {
    items: Vec<(u32, usize, SakaduRect, CString, CString)>,
    heads: Vec<(CString, SakaduRect)>,
    notes: Vec<(CString, SakaduRect)>,
    title: SakaduRect,
    height: f32,
}

unsafe fn places(list: *const SakaduPlace, n: usize) -> Vec<favorites::Favorite> {
    if list.is_null() {
        return Vec::new();
    }
    // SAFETY: 부르는 쪽이 n개의 값을 넘긴다
    let list = unsafe { std::slice::from_raw_parts(list, n) };
    list.iter()
        // SAFETY: 이름·경로는 null이거나 NUL로 끝나는 문자열
        .filter_map(|p| unsafe { Some(favorites::Favorite { name: str_of(p.name)?.to_string(), path: str_of(p.path)?.to_string(), is_dir: p.is_dir }) })
        .collect()
}

/// 시작 화면 자리 (ui::start::start_layout): area는 칸 안의 시작 화면 자리(위가 0), filter는 거르는 글자, scroll은 내린 만큼.
/// pins: 이 Workspace에 고정한 것, favs: Global, recent: 최근 위치(최근 것이 앞. 보이지 않게 했으면 0개), drives: 위치(디스크),
/// tips: 권할 기능의 번호들(sakadu_workspaces_tips. 앞의 몇 개만 놓인다).
/// 칸 아래쪽 줄이 있는 짜임이다 (새 맥 앱)
///
/// # Safety
/// 목록마다 그 개수만큼의 유효한 값, 글자는 null이거나 NUL로 끝나는 문자열
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sakadu_start_layout(
    area: SakaduRect,
    filter: *const c_char,
    scroll: f32,
    pins: *const SakaduPlace,
    n_pins: usize,
    favs: *const SakaduPlace,
    n_favs: usize,
    recent: *const *const c_char,
    n_recent: usize,
    drives: *const SakaduStartDrive,
    n_drives: usize,
    tips: *const u32,
    n_tips: usize,
) -> *mut SakaduStart {
    use sakadu::ui::start::{StartData, StartDrive, StartItem, start_layout};
    // SAFETY: 위와 같다
    let (pins, favs, recent) = unsafe { (places(pins, n_pins), places(favs, n_favs), texts(recent, n_recent)) };
    let favs = favorites::Favorites { items: favs, groups: Vec::new() };
    let names: Vec<String> = if drives.is_null() {
        Vec::new()
    } else {
        // SAFETY: 부르는 쪽이 n_drives개의 값을 넘긴다
        unsafe { std::slice::from_raw_parts(drives, n_drives) }.iter().map(|d| unsafe { str_of(d.name) }.unwrap_or("").to_string()).collect()
    };
    let list: Vec<StartDrive> = if drives.is_null() {
        Vec::new()
    } else {
        // SAFETY: 위와 같다
        unsafe { std::slice::from_raw_parts(drives, n_drives) }.iter().zip(&names).map(|(d, name)| StartDrive { name, free: d.free, total: d.total }).collect()
    };
    // SAFETY: null이거나 NUL로 끝나는 문자열
    let filter = unsafe { str_of(filter) }.unwrap_or("");
    let tips: Vec<Tip> = if tips.is_null() {
        Vec::new()
    } else {
        // SAFETY: 부르는 쪽이 n_tips개의 값을 넘긴다
        unsafe { std::slice::from_raw_parts(tips, n_tips) }.iter().filter_map(|&t| tip_of(t)).collect()
    };
    let d = StartData { pins: &pins, favs: &favs, recent: &recent, computer: false, drives: &list, drives_label: "위치", foot_row: true, tips: &tips };
    let v = start_layout(area.r(), filter, scroll, &d);
    let items = v
        .items
        .into_iter()
        .map(|(it, r)| match it {
            StartItem::Fav { name, path } => (0, 0, r.into(), c_string(&name), c_string(&path)),
            StartItem::Recent(path) => (1, 0, r.into(), c_string(sakadu::ui::start::recent_label(&path)), c_string(&path)),
            StartItem::Computer => (2, 0, r.into(), c_string("이 Mac"), c_string("")),
            StartItem::Drive(i) => (3, i, r.into(), c_string(names.get(i).map_or("", String::as_str)), c_string("")),
            StartItem::Tip(t) => (4, tip_no(t) as usize, r.into(), c_string(t.title()), c_string(t.desc())),
        })
        .collect();
    let heads = v.heads.into_iter().map(|(s, r)| (c_string(s), r.into())).collect();
    let notes = v.notes.into_iter().map(|(s, r)| (c_string(&s), r.into())).collect();
    Box::into_raw(Box::new(SakaduStart { items, heads, notes, title: v.title.into(), height: v.height }))
}

/// 항목 수
///
/// # Safety
/// `s`는 null이거나 풀지 않은 시작 화면
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_start_count(s: *const SakaduStart) -> usize {
    // SAFETY: 위와 같다
    unsafe { s.as_ref() }.map_or(0, |s| s.items.len())
}

/// i번 항목 (없으면 false)
///
/// # Safety
/// `s`는 null이거나 풀지 않은 시작 화면, `out`은 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_start_item(s: *const SakaduStart, i: usize, out: *mut SakaduStartItem) -> bool {
    // SAFETY: 위와 같다
    let (Some(s), Some(out)) = (unsafe { s.as_ref() }, unsafe { out.as_mut() }) else { return false };
    let Some((kind, drive, rect, name, path)) = s.items.get(i) else { return false };
    *out = SakaduStartItem { kind: *kind, drive: *drive, rect: *rect, name: name.as_ptr(), path: path.as_ptr() };
    true
}

/// 글자 줄: which 0 구역 이름, 1 안내. i번 (없으면 false)
///
/// # Safety
/// `s`는 null이거나 풀지 않은 시작 화면, `out`은 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_start_text(s: *const SakaduStart, which: u32, i: usize, out: *mut SakaduStartText) -> bool {
    // SAFETY: 위와 같다
    let (Some(s), Some(out)) = (unsafe { s.as_ref() }, unsafe { out.as_mut() }) else { return false };
    let list = if which == 0 { &s.heads } else { &s.notes };
    let Some((text, rect)) = list.get(i) else { return false };
    *out = SakaduStartText { text: text.as_ptr(), rect: *rect };
    true
}

/// 제목 자리 (높이 0이면 그리지 않는다: 칸이 낮다)와 스크롤과 상관없는 내용 전체 높이
///
/// # Safety
/// `s`는 null이거나 풀지 않은 시작 화면, `title`은 null이거나 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_start_frame(s: *const SakaduStart, title: *mut SakaduRect) -> f32 {
    // SAFETY: 위와 같다
    let Some(s) = (unsafe { s.as_ref() }) else { return 0.0 };
    // SAFETY: null이거나 쓸 수 있는 곳
    if let Some(t) = unsafe { title.as_mut() } {
        *t = s.title;
    }
    s.height
}

/// # Safety
/// `s`는 null이거나 sakadu_start_layout이 돌려준 것 (한 번만)
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_start_free(s: *mut SakaduStart) {
    if !s.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(s) });
    }
}

/// 화살표 방향의 다음 항목 (ui::start::neighbor): nav 0 ← 1 → 2 ↑ 3 ↓ 4 Home 5 End. rects는 항목 자리 n개
///
/// # Safety
/// `rects`는 null이거나 n개의 값
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_start_neighbor(rects: *const SakaduRect, n: usize, from: usize, nav: u32) -> usize {
    use sakadu::ui::start::Nav;
    if rects.is_null() || n == 0 {
        return 0;
    }
    // SAFETY: 부르는 쪽이 n개의 값을 넘긴다
    let rs: Vec<sakadu::draw::R> = unsafe { std::slice::from_raw_parts(rects, n) }.iter().map(|r| r.r()).collect();
    let nav = match nav {
        0 => Nav::Left,
        1 => Nav::Right,
        2 => Nav::Up,
        3 => Nav::Down,
        4 => Nav::Home,
        _ => Nav::End,
    };
    sakadu::ui::start::neighbor(&rs, from, nav)
}

/// 디스크를 쓴 비율 0~1 (ui::start::drive_used): 전체를 모르면 -1. 90%를 넘으면 막대를 빨갛게 그린다 (paint_gauge)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_drive_used(free: u64, total: u64) -> f32 {
    sakadu::ui::start::drive_used(free, total).unwrap_or(-1.0)
}

// ── 기능 카드 (sakadu::ui::tips: '이런 것도 돼요'. 기능의 번호는 Tip::ALL의 차례다) ──

use sakadu::ui::tips::{self, Tip};

fn tip_of(n: u32) -> Option<Tip> {
    Tip::ALL.get(n as usize).copied()
}

fn tip_no(t: Tip) -> u32 {
    Tip::ALL.iter().position(|x| *x == t).unwrap_or(0) as u32
}

/// 시작 화면에 권할 기능의 번호들을 `out`에 적고 그 수를 돌려준다: 아직 써 보지 않은 것을 권하는 차례로. 카드를 껐으면 0
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `out`은 null이거나 값 cap개를 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_tips(w: *const SakaduWorkspaces, out: *mut u32, cap: usize) -> usize {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let look = unsafe { w.as_ref() }.and_then(|w| w.base.as_ref()).map(|b| b.look.clone()).unwrap_or_default();
    if !look.tips || out.is_null() {
        return 0;
    }
    // SAFETY: 부르는 쪽이 값 cap개를 쓸 수 있는 곳을 넘긴다
    let out = unsafe { std::slice::from_raw_parts_mut(out, cap) };
    let mut n = 0;
    for (slot, t) in out.iter_mut().zip(tips::left(&look.tried)) {
        *slot = tip_no(t);
        n += 1;
    }
    n
}

/// 그 기능을 써 봤다고 적는다 (세션의 tried. 카드에서 빠진다). 처음이면 true. 저장할 때 세션 파일에 적힌다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_tip_tried(w: *mut SakaduWorkspaces, tip: u32) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let (Some(w), Some(tip)) = (unsafe { w.as_mut() }, tip_of(tip)) else { return false };
    w.session_mut().is_some_and(|b| tips::mark(&mut b.look.tried, tip))
}

/// 켤 때: 이미 쓰고 있는 기능은 써 봤다고 적는다 (칸을 나눈 공간, 둘 이상의 공간, 맨 위에 고정한 것). 바뀌었으면 true.
/// 폴더 묶음은 앱이 뒤에서 목록을 읽었을 때 sakadu_workspaces_tip_tried로 적는다
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_tips_infer(w: *mut SakaduWorkspaces) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_mut() }) else { return false };
    let using = tips::Using {
        split: w.list.list.iter().any(|x| x.state.layout != 0),
        spaces: w.list.list.len() > 1,
        tops: !sakadu::tops::Tops::load().is_empty(),
        links: false,
    };
    // 쓰는 것이 없으면 세션을 새로 만들 까닭도 없다
    if !(using.split || using.spaces || using.tops) {
        return false;
    }
    w.session_mut().is_some_and(|b| tips::infer(&mut b.look.tried, using))
}

/// 카드 그림: layer 0 회색 선, 1 강조 색. 판의 폭은 view, 선 굵기는 그 판에서 `*line`. 모르는 번호면 null.
/// 돌려준 것은 앱이 끝날 때까지 유효하다 (풀지 않는다)
///
/// # Safety
/// `line`은 null이거나 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tip_art(tip: u32, layer: u32, line: *mut f32) -> *const SakaduIcon {
    static ARTS: std::sync::OnceLock<Vec<[BuiltIcon; 2]>> = std::sync::OnceLock::new();
    let arts = ARTS.get_or_init(|| {
        let build = |t: Tip| [build_icon(t.key(), t.art().line, tips::ART_W), build_icon(t.key(), t.art().on, tips::ART_W)];
        Tip::ALL.into_iter().map(build).collect()
    });
    // SAFETY: null이거나 쓸 수 있는 곳
    if let Some(l) = unsafe { line.as_mut() } {
        *l = tips::ART_LINE;
    }
    arts.get(tip as usize).and_then(|a| a.get(layer as usize)).map_or(ptr::null(), |b| &b.head as *const SakaduIcon)
}

/// 카드 안의 자리 (tips::parts): 그림, 제목, 설명, '해 보기' 단추
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduTipParts {
    pub art: SakaduRect,
    pub title: SakaduRect,
    pub desc: SakaduRect,
    pub go: SakaduRect,
}

#[unsafe(no_mangle)]
pub extern "C" fn sakadu_tip_parts(card: SakaduRect) -> SakaduTipParts {
    let p = tips::parts(card.r());
    SakaduTipParts { art: p.art.into(), title: p.title.into(), desc: p.desc.into(), go: p.go.into() }
}

/// 단추 글자 ("해 보기"). 풀지 않는다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_tip_go() -> *const c_char {
    static GO: std::sync::OnceLock<CString> = std::sync::OnceLock::new();
    GO.get_or_init(|| c_string(tips::GO)).as_ptr()
}

/// 작업 공간 파일과 세션 파일에 저장한다 (workspaces::save_with_session). 못 했으면 false이고 `error`에 까닭 (sakadu_string_free로 푼다)
///
/// # Safety
/// `w`는 null이거나 풀지 않은 작업 공간 목록, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_save(w: *const SakaduWorkspaces, error: *mut *mut c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 목록을 넘긴다
    let Some(w) = (unsafe { w.as_ref() }) else { return false };
    match workspaces::save_with_session(&w.list, w.base.as_ref()) {
        Ok(()) => true,
        Err(e) => {
            give_error(error, &e);
            false
        }
    }
}

/// 작업 공간 목록을 푼다
///
/// # Safety
/// `w`는 null이거나 sakadu_workspaces_load가 돌려준 목록이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_workspaces_free(w: *mut SakaduWorkspaces) {
    if !w.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(w) });
    }
}

// ── 이름 검색 ──────────────────────────────────────────

/// 색인이 바뀌었다는 알림 (색인의 주인 줄에서 불린다. 메인 줄이 아니다). ctx는 시작할 때 준 그대로
pub type SakaduSearchChanged = Option<unsafe extern "C" fn(ctx: *mut c_void)>;

/// 알림을 받을 곳. 풀 때 비운다: 푼 뒤에는 부르지 않는다 (부르는 동안에는 풀기가 기다린다)
struct Notify {
    call: SakaduSearchChanged,
    ctx: *mut c_void,
}

// SAFETY: ctx는 부르는 쪽(Swift)이 넘긴 손잡이로, 알림 줄에서는 그대로 돌려줄 뿐 읽지 않는다.
// 푼 뒤에 부르지 않는 것은 Mutex가 지킨다
unsafe impl Send for Notify {}

/// 이름 검색 색인 (sakadu::search). 찾기·상태는 어느 줄에서나, 기다리기·풀기는 만든 줄에서
pub struct SakaduSearch {
    search: Option<search::Search>,
    finder: search::Finder,
    roots: Vec<CString>,
    /// 맥이 접근을 묻는 폴더 (읽지 못한 것 가운데 이것만 알린다)
    asking: Vec<String>,
    notify: Arc<Mutex<Notify>>,
}

impl SakaduSearch {
    /// 읽지 못한 폴더 가운데 맥이 접근을 묻는 것
    fn denied(&self) -> Vec<String> {
        search::asks_access(&self.finder.status().denied, &self.asking)
    }
}

/// 색인의 지금 상태
#[repr(C)]
pub struct SakaduSearchStatus {
    /// 처음 훑기를 마쳤다 (그 뒤로는 디스크가 바뀐 것을 따라간다)
    pub ready: bool,
    /// 색인에 든 이름 수
    pub entries: u64,
    /// 읽지 못한 폴더 가운데 맥이 접근을 묻는 것의 수 (맥의 설정에서 허용할 수 있다)
    pub denied: u64,
}

/// 찾은 결과 하나
#[repr(C)]
pub struct SakaduHit {
    /// 전체 경로 (한글은 합친 꼴. 맥 디스크는 이 경로로도 연다)
    pub path: *const c_char,
    /// 경로에서 이름이 시작하는 바이트 자리 (마지막 '/' 뒤)
    pub name_at: u32,
    pub is_dir: bool,
}

/// 한 번 찾은 결과 묶음
pub struct SakaduFound {
    /// 결과의 경로 포인터가 가리키는 글자 (묶음을 풀 때까지 살려 두기만 한다)
    #[allow(dead_code)]
    paths: Vec<CString>,
    hits: Vec<SakaduHit>,
    total: u64,
    micros: u64,
}

/// 앱이 시작할 때 미리 훑어 둘까: 전에 검색을 쓴 적이 있다 (설정 폴더의 search.txt)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_wanted() -> bool {
    search::Setting::load().on
}

/// 검색을 처음 썼다고 적는다 (다음 실행부터 시작할 때 훑는다). 설정 창에서 끈 뒤에는 다시 켜지 않는다. 적지 못해도 검색은 된다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_remember() {
    if let Err(e) = search::Setting::remember_first_use() {
        sakadu::diag::log(|| format!("search: the setting could not be saved: {e}"));
    }
}

/// 설정 창: 앱이 시작할 때 미리 훑을지를 적는다. 적지 못하면 false
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_set_wanted(on: bool) -> bool {
    match search::Setting::set_on(on) {
        Ok(()) => true,
        Err(e) => {
            sakadu::diag::log(|| format!("search: the setting could not be saved: {e}"));
            false
        }
    }
}

// ── 명령 메뉴 ──────────────────────────────────────────

/// 명령 메뉴에서 이름이 친 글자에 맞는 정도 (sakadu::ui::commands): 0 앞부분, 1 가운데, 2 초성, 맞지 않으면 -1.
/// 친 글자가 비면 0
///
/// # Safety
/// `name`, `typed`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_cmd_score(name: *const c_char, typed: *const c_char) -> i32 {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let (Some(name), Some(typed)) = (unsafe { str_of(name) }, unsafe { str_of(typed) }) else { return -1 };
    sakadu::ui::commands::score_typed(name, typed).map_or(-1, i32::from)
}

/// 명령 메뉴의 이름에서 친 글자에 맞은 곳 (굵게 보일 곳. sakadu::ui::commands::match_span): UTF-16 단위의 시작과 길이를 담고 true.
/// 맞은 곳이 없으면 false. 이름은 합친 꼴(NFC)로 넘긴다
///
/// # Safety
/// `name`, `typed`는 null이거나 NUL로 끝나는 UTF-8 문자열, `start`·`len`은 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_cmd_match(name: *const c_char, typed: *const c_char, start: *mut u32, len: *mut u32) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let (Some(name), Some(typed)) = (unsafe { str_of(name) }, unsafe { str_of(typed) }) else { return false };
    if start.is_null() || len.is_null() {
        return false;
    }
    let Some((at, n)) = sakadu::ui::commands::match_span(name, typed) else { return false };
    let units = |from: usize, count: usize| name.chars().skip(from).take(count).map(char::len_utf16).sum::<usize>() as u32;
    // SAFETY: 위에서 null이 아님을 보았다
    unsafe {
        *start = units(0, at);
        *len = units(at, n);
    }
    true
}

/// 친 글자가 경로처럼 보이는가 (/…, ~, ~/…, smb:// 같은 공유 주소)
///
/// # Safety
/// `typed`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_cmd_looks_like_path(typed: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    unsafe { str_of(typed) }.is_some_and(|t| sakadu::ui::commands::looks_like_path(t.trim()))
}

// ── 미리 보기 카드 ─────────────────────────────────────

/// 미리 보기 카드로 볼 수 있는 파일인지 (sakadu::ui::preview_card의 확장자 목록. Windows판과 같다): 1 그림, 2 글, 0 아니다.
/// `ext`는 점 없는 확장자 (대소문자는 가리지 않는다)
///
/// # Safety
/// `ext`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_card_kind(ext: *const c_char) -> i32 {
    use sakadu::ui::preview_card::{IMAGE_EXTS, TEXT_EXTS};
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(ext) = (unsafe { str_of(ext) }) else { return 0 };
    let ext = ext.to_lowercase();
    if IMAGE_EXTS.contains(&ext.as_str()) {
        1
    } else if TEXT_EXTS.contains(&ext.as_str()) {
        2
    } else {
        0
    }
}

/// 카드를 놓을 자리 (sakadu::ui::preview_card::card_geom): 지금 칸이 아닌 칸의 오른쪽 아래, 칸이 하나면 넓을 때만 그 칸에.
/// `rects`는 보이는 칸의 본문 자리 `n`개 (칸마다 왼쪽·위·오른쪽·아래, 위가 0인 좌표), `active`는 지금 칸의 번호.
/// `large`면 크게 보기: 놓인 칸을 채운다 (지금 칸이면 왼쪽의 이름 자리는 남긴다).
/// 놓을 수 있으면 놓인 칸의 번호를 돌려주고 `out`에 카드 자리(왼쪽·위·오른쪽·아래)를 적는다. 놓을 곳이 없으면 -1
///
/// # Safety
/// `rects`는 `n * 4`개의 값, `out`은 값 4개를 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_card_place(rects: *const f32, n: usize, active: usize, large: bool, out: *mut f32) -> isize {
    if rects.is_null() || out.is_null() {
        return -1;
    }
    // SAFETY: 부르는 쪽이 n * 4개의 값을 넘긴다
    let v = unsafe { std::slice::from_raw_parts(rects, n * 4) };
    let panes: Vec<(usize, sakadu::draw::R)> = v.as_chunks::<4>().0.iter().enumerate().map(|(i, c)| (i, sakadu::draw::R::new(c[0], c[1], c[2], c[3]))).collect();
    match sakadu::ui::preview_card::card_geom(&panes, active, large) {
        Some(g) => {
            // SAFETY: 부르는 쪽이 값 4개를 쓸 수 있는 곳을 넘긴다
            unsafe { std::slice::from_raw_parts_mut(out, 4) }.copy_from_slice(&[g.card.l, g.card.t, g.card.r, g.card.b]);
            g.host as isize
        }
        None => -1,
    }
}

/// 작업 공간 레일 띠 (ui::rail::RailSide::strip): bounds의 그 변(0 왼쪽, 1 오른쪽, 2 위, 3 아래. 세션 rail의 차례)에 붙은 두께 BAR_W의 띠.
/// `rest`면 띠를 뺀 나머지 (사이드바와 칸이 쓰는 자리)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_rail_strip(bounds: SakaduRect, side: u8, rest: bool) -> SakaduRect {
    let s = rail_side(side);
    if rest { s.rest(bounds.r()).into() } else { s.strip(bounds.r()).into() }
}

fn rail_side(side: u8) -> sakadu::ui::rail::RailSide {
    sakadu::ui::rail::RailSide::ALL.into_iter().nth(side as usize).unwrap_or_default()
}

/// 레일의 자리 (ui::rail::rail_geom) 가운데 공간 아이콘 말고의 것
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduRail {
    /// 새 공간(+) 단추
    pub add: SakaduRect,
    /// 설정 단추 (`has_settings`일 때만)
    pub settings: SakaduRect,
    pub has_settings: bool,
    /// 보이는 첫 공간의 번호와 보이는 수: 띠가 짧아 다 들어가지 않으면 지금 공간이 보이는 범위만 남는다
    pub first: usize,
    pub shown: usize,
}

/// 레일의 자리 (Windows와 같은 계산: `ui::rail::rail_geom`). strip: 레일 띠, side: 변(sakadu_rail_strip과 같은 번호),
/// n: 공간 수, current: 지금 공간, settings: 끝에 설정 단추를 둘지.
/// `spaces`에 보이는 공간 아이콘의 자리를 차례로(첫 것이 `out.first`번 공간) `cap`개까지 적고, 보이는 수를 돌려준다
///
/// # Safety
/// `spaces`는 값 `cap`개를 쓸 수 있는 곳이거나 null, `out`은 값 하나를 쓸 수 있는 곳이거나 null
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_rail_geom(strip: SakaduRect, side: u8, n: usize, current: usize, settings: bool, spaces: *mut SakaduRect, cap: usize, out: *mut SakaduRail) -> usize {
    let g = sakadu::ui::rail::rail_geom(strip.r(), rail_side(side), n, current, settings);
    if !spaces.is_null() {
        // SAFETY: 부르는 쪽이 값 cap개를 쓸 수 있는 곳을 넘긴다
        let slots = unsafe { std::slice::from_raw_parts_mut(spaces, cap) };
        for (slot, (_, r)) in slots.iter_mut().zip(&g.spaces) {
            *slot = (*r).into();
        }
    }
    // SAFETY: 부르는 쪽이 값 하나를 쓸 수 있는 곳이거나 null을 넘긴다
    if let Some(out) = unsafe { out.as_mut() } {
        *out = SakaduRail {
            add: g.add.into(),
            settings: g.settings.map(Into::into).unwrap_or_default(),
            has_settings: g.settings.is_some(),
            first: g.spaces.first().map_or(0, |(i, _)| *i),
            shown: g.spaces.len(),
        };
    }
    g.spaces.len()
}

/// 회전판의 자리 (ui::ws_carousel::carousel_geom) 가운데 타일과 점 말고의 것
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SakaduCarousel {
    /// 타일이 놓이는 띠: 이 밖으로 나간 타일은 잘라 그린다 (미끄러지는 동안)
    pub band: SakaduRect,
    /// ‹ › 단추 (`has_arrows`일 때만: 공간이 하나면 없다)
    pub prev: SakaduRect,
    pub next: SakaduRect,
    pub has_arrows: bool,
    /// 누를 수 있는 이름 단추 전체, 이름 글자 자리, 꺾쇠 자리
    pub name_button: SakaduRect,
    pub name: SakaduRect,
    pub chevron: SakaduRect,
    /// 타일 수와 점 수 (적은 수가 아니라 모두의 수. 넘긴 자리보다 많으면 앞의 것만 적혔다)
    pub tiles: usize,
    pub dots: usize,
}

/// 회전판의 자리 (Windows와 같은 계산: `ui::ws_carousel::carousel_geom`). area: 사이드바 머리 자리(높이 CAROUSEL_H), n: 공간 수,
/// current: 지금 공간, shift: 미끄러지는 중이면 남은 거리(오른쪽 공간으로 바꿨으면 1에서 0으로), name_w: 이름 글자 폭,
/// reserve: 이름 줄 오른쪽 끝에 앱이 두는 단추의 폭.
/// 타일은 바깥 것부터 가운데 것 차례로 `tiles`(자리)와 `ids`(공간 번호)에, 점은 공간 번호 차례로 `dots`에 적는다
///
/// # Safety
/// `tiles`·`ids`는 값 `tiles_cap`개, `dots`는 값 `dots_cap`개를 쓸 수 있는 곳이거나 null. `out`은 값 하나를 쓸 수 있는 곳이거나 null
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sakadu_carousel_geom(
    area: SakaduRect,
    n: usize,
    current: usize,
    shift: f32,
    name_w: f32,
    reserve: f32,
    tiles: *mut SakaduRect,
    ids: *mut usize,
    tiles_cap: usize,
    dots: *mut SakaduRect,
    dots_cap: usize,
    out: *mut SakaduCarousel,
) {
    let g = sakadu::ui::ws_carousel::carousel_geom(area.r(), n, current, shift, name_w, reserve);
    if !tiles.is_null() && !ids.is_null() {
        // SAFETY: 부르는 쪽이 값 tiles_cap개씩을 쓸 수 있는 곳을 넘긴다
        let (slots, nums) = unsafe { (std::slice::from_raw_parts_mut(tiles, tiles_cap), std::slice::from_raw_parts_mut(ids, tiles_cap)) };
        for ((slot, num), (i, r)) in slots.iter_mut().zip(nums.iter_mut()).zip(&g.tiles) {
            *slot = (*r).into();
            *num = *i;
        }
    }
    if !dots.is_null() {
        // SAFETY: 부르는 쪽이 값 dots_cap개를 쓸 수 있는 곳을 넘긴다
        let slots = unsafe { std::slice::from_raw_parts_mut(dots, dots_cap) };
        for (slot, r) in slots.iter_mut().zip(&g.dots) {
            *slot = (*r).into();
        }
    }
    // SAFETY: 부르는 쪽이 값 하나를 쓸 수 있는 곳이거나 null을 넘긴다
    if let Some(out) = unsafe { out.as_mut() } {
        *out = SakaduCarousel {
            band: g.band.into(),
            prev: g.prev.map(Into::into).unwrap_or_default(),
            next: g.next.map(Into::into).unwrap_or_default(),
            has_arrows: g.prev.is_some() && g.next.is_some(),
            name_button: g.name_button.into(),
            name: g.name.into(),
            chevron: g.chevron.into(),
            tiles: g.tiles.len(),
            dots: g.dots.len(),
        };
    }
}

/// 회전판에서 i번 공간이 지금 공간에서 몇 칸인가 (ui::ws_carousel::ring_offset: 오른쪽이 +, 둘이면 다른 하나는 오른쪽)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_carousel_offset(i: usize, current: usize, n: usize) -> i64 {
    sakadu::ui::ws_carousel::ring_offset(i, current, n)
}

/// 한 줄로 늘어선 탭을 끌 때 보일 자리 (Windows와 같은 계산: `ui::side_flow::strip_plan`).
/// `sizes`: 차례대로 각 너비, `origin`: 첫 것의 자리, `gap`: 사이 간격.
/// `skip`: 이 줄에서 끌어낸 것의 번호 (없으면 -1). `drop`이면 이 줄에 놓으려는 것: 카드 가운데 `center`와 너비 `width`만큼 빈다.
/// `targets`에 각 자리의 시작을 적고 (끌어낸 것은 NaN), `end`에 마지막 것 다음 자리를 적는다.
/// 놓을 자리(원래 차례의 번호: 그 앞에 넣는다. 끝이면 n)를 돌려준다
///
/// # Safety
/// `sizes`는 값 `n`개, `targets`는 값 `n`개를 쓸 수 있는 곳, `end`는 값 하나를 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_strip_plan(
    sizes: *const f32,
    n: usize,
    origin: f32,
    gap: f32,
    skip: isize,
    drop: bool,
    center: f32,
    width: f32,
    targets: *mut f32,
    end: *mut f32,
) -> usize {
    if sizes.is_null() || targets.is_null() || end.is_null() {
        return n;
    }
    // SAFETY: 부르는 쪽이 값 n개를 넘긴다
    let sizes = unsafe { std::slice::from_raw_parts(sizes, n) };
    let skip = usize::try_from(skip).ok();
    let plan = sakadu::ui::side_flow::strip_plan(sizes, origin, gap, skip, drop.then_some((center, width)));
    // SAFETY: 부르는 쪽이 값 n개를 쓸 수 있는 곳을 넘긴다
    let out = unsafe { std::slice::from_raw_parts_mut(targets, n) };
    for (o, t) in out.iter_mut().zip(&plan.targets) {
        *o = t.unwrap_or(f32::NAN);
    }
    // SAFETY: 부르는 쪽이 값 하나를 쓸 수 있는 곳을 넘긴다
    unsafe { *end = plan.end };
    plan.insert
}

// ── 확장자별 우클릭 메뉴 줄 (#179, Windows와 같은 파일 menus.txt: `sakadu::menus`) ──
// 부를 때마다 설정 폴더의 menus.txt를 읽는다 (작은 파일이고, 메뉴를 열거나 고칠 때만 부른다).
// 줄 목록은 "확장자\t보일 이름\t찾을 이름" 줄들로 돌려준다 (칸에는 탭·줄바꿈이 없다: 공용 코드가 빈칸으로 바꿔 둔다)

fn menu_lines<'a>(apps: impl Iterator<Item = &'a sakadu::menus::OpenApp>) -> *mut c_char {
    let text: String = apps.map(|a| format!("{}\t{}\t{}\n", a.ext, a.name, a.id)).collect();
    give_string(&text)
}

/// 둔 줄 모두, 메뉴의 차례대로 (sakadu_string_free로 푼다)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_menus_list() -> *mut c_char {
    let m = sakadu::menus::Menus::load();
    menu_lines(m.entries())
}

/// 고른 파일들 모두에 둔 앱들 (`Menus::for_files`: 파일마다 그 확장자에 같은 앱을 두었을 때만). 폴더는 부르는 쪽이 뺀다
///
/// # Safety
/// `paths`는 null이거나 `n`개의 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_menus_for_files(paths: *const *const c_char, n: usize) -> *mut c_char {
    // SAFETY: 부르는 쪽이 n개의 유효한 문자열을 넘긴다
    let paths = unsafe { texts(paths, n) };
    if paths.len() != n {
        return give_string("");
    }
    let m = sakadu::menus::Menus::load();
    menu_lines(m.for_files(&paths).into_iter())
}

/// 경로의 확장자 (작은 글자, 점 없이). 없으면 null
///
/// # Safety
/// `path`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_menus_ext_of(path: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return ptr::null_mut() };
    sakadu::menus::ext_of(path).map_or(ptr::null_mut(), |e| give_string(&e))
}

/// 그 확장자에 그 앱을 두거나 이미 두었으면 빼고 저장한다. 1: 두었다, 0: 뺐다,
/// -1: 더 둘 수 없다(`error`에 알릴 말), -2: 확장자나 앱 이름을 모른다, -3: 저장하지 못했다(`error`에 까닭)
///
/// # Safety
/// 글자는 null이거나 NUL로 끝나는 UTF-8 문자열, `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_menus_toggle(ext: *const c_char, name: *const c_char, id: *const c_char, error: *mut *mut c_char) -> i32 {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let (Some(ext), Some(name), Some(id)) = (unsafe { str_of(ext) }, unsafe { str_of(name) }, unsafe { str_of(id) }) else { return -2 };
    let mut m = sakadu::menus::Menus::load();
    match m.toggle(ext, name, id) {
        Err(sakadu::menus::Refused::Full) => {
            if !error.is_null() {
                // SAFETY: 부르는 쪽이 쓸 수 있는 포인터를 넘긴다
                unsafe { *error = give_string(&sakadu::menus::full_note()) };
            }
            -1
        }
        Err(sakadu::menus::Refused::Unknown) => -2,
        Ok(on) => match m.save() {
            Ok(()) => i32::from(on),
            Err(e) => {
                give_error(error, &e);
                -3
            }
        },
    }
}

/// k번째 줄을 한 칸 위(up)나 아래로 옮기고 저장한다. 옮겨 저장했으면 true. 저장하지 못했으면 false이고 `error`에 까닭
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_menus_move(k: usize, up: bool, error: *mut *mut c_char) -> bool {
    let mut m = sakadu::menus::Menus::load();
    if !m.move_by(k, up) {
        return false;
    }
    m.save().map_err(|e| give_error(error, &e)).is_ok()
}

/// k번째 줄을 빼고 저장한다. 빼서 저장했으면 true. 저장하지 못했으면 false이고 `error`에 까닭
///
/// # Safety
/// `error`는 null이거나 쓸 수 있는 포인터
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_menus_remove(k: usize, error: *mut *mut c_char) -> bool {
    let mut m = sakadu::menus::Menus::load();
    if m.remove(k).is_none() {
        return false;
    }
    m.save().map_err(|e| give_error(error, &e)).is_ok()
}

// ── 탭 여러 개 고르기 (#159, Windows와 같은 규칙: `ui::tab_pick`) ──

/// 탭을 ⌘·⇧+클릭했을 때 새로 고른 탭 번호를 `out`에 작은 것부터 적고 그 수를 돌려준다 (지금 탭은 늘 든다).
/// `add`는 Windows의 Ctrl(맥 ⌘: 넣고 빼기), `range`는 Shift(지금 탭부터 누른 탭까지)
///
/// # Safety
/// `picked`는 값 `len`개, `out`은 값 `n`개를 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tab_pick_click(n: usize, active: usize, picked: *const usize, len: usize, t: usize, add: bool, range: bool, out: *mut usize) -> usize {
    if out.is_null() || (picked.is_null() && len > 0) || active >= n {
        return 0;
    }
    // SAFETY: 부르는 쪽이 값 len개를 넘긴다
    let picked = if len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(picked, len) } };
    let got = sakadu::ui::tab_pick::pick_click(n, active, picked, t, add, range);
    // SAFETY: 부르는 쪽이 값 n개를 쓸 수 있는 곳을 넘긴다 (고른 번호는 모두 n보다 작고 겹치지 않는다)
    let dst = unsafe { std::slice::from_raw_parts_mut(out, n) };
    let k = got.len().min(n);
    dst[..k].copy_from_slice(&got[..k]);
    k
}

/// 탭이 n개인 칸에서 `closing`(작은 것부터)을 닫은 뒤의 지금 탭 (남은 탭 차례의 번호). 남는 탭이 없으면 -1
///
/// # Safety
/// `closing`은 값 `len`개
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tab_active_after_close(n: usize, active: usize, closing: *const usize, len: usize) -> isize {
    if closing.is_null() && len > 0 {
        return -1;
    }
    // SAFETY: 부르는 쪽이 값 len개를 넘긴다
    let closing = if len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(closing, len) } };
    sakadu::ui::tab_pick::active_after_close(n, active, closing).map_or(-1, |k| k as isize)
}

/// 탭이 n개인 칸에서 `picked`(작은 것부터)를 원래 차례의 `at` 앞으로 한 덩어리로 옮긴 차례(옛 번호들)를 `out`에 적는다 (n개)
///
/// # Safety
/// `picked`는 값 `len`개, `out`은 값 `n`개를 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tab_moved_order(n: usize, picked: *const usize, len: usize, at: usize, out: *mut usize) -> usize {
    if out.is_null() || (picked.is_null() && len > 0) {
        return 0;
    }
    // SAFETY: 부르는 쪽이 값 len개를 넘긴다
    let picked = if len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(picked, len) } };
    let order = sakadu::ui::tab_pick::moved_order(n, picked, at);
    // SAFETY: 부르는 쪽이 값 n개를 쓸 수 있는 곳을 넘긴다 (차례는 늘 n개다)
    let dst = unsafe { std::slice::from_raw_parts_mut(out, n) };
    let k = order.len().min(n);
    dst[..k].copy_from_slice(&order[..k]);
    k
}

fn search_setting(change: impl FnOnce(&mut search::Setting) -> bool) -> bool {
    let mut changed = false;
    match search::Setting::update(|s| changed = change(s)) {
        Ok(_) => changed,
        Err(e) => {
            sakadu::diag::log(|| format!("search: the setting could not be saved: {e}"));
            false
        }
    }
}

/// 설정 창: iCloud Drive도 찾는가 (search.txt)
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_icloud() -> bool {
    search::Setting::load().icloud
}

/// 설정 창: iCloud Drive도 찾을지를 적는다. 적지 못하면 false
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_set_icloud(on: bool) -> bool {
    search_setting(|s| {
        s.icloud = on;
        true
    })
}

/// 설정 창: 더 찾을 폴더들 (줄마다 보일 이름과 경로). sakadu_rows_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_folders() -> *mut SakaduRows {
    SakaduRows::folders(&search::Setting::load().folders)
}

/// 설정 창: 더 찾을 폴더에 넣고 적는다. 이미 있거나 적지 못하면 false
///
/// # Safety
/// `path`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_folder_add(path: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return false };
    search_setting(|s| s.add_folder(path))
}

/// 설정 창: 더 찾을 폴더에서 빼고 적는다. 없었거나 적지 못하면 false
///
/// # Safety
/// `path`는 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_folder_remove(path: *const c_char) -> bool {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let Some(path) = (unsafe { str_of(path) }) else { return false };
    search_setting(|s| s.remove_folder(path))
}

/// 훑기를 시작한다 (바로 돌아온다). `n`이 0이면 앱의 범위(홈·응용 프로그램, 설정에서 더한 폴더)를, 아니면 `roots`의 폴더만 훑는다.
/// `roots`를 줄 때는 그 가운데 맥이 접근을 묻는 폴더로 칠 것도 `asking`에 준다 (시험. 앱의 범위에서는 공용 코드가 정한다).
/// 색인이 바뀔 때마다(훑는 동안은 0.25초마다) 다른 줄에서 `on_change(ctx)`를 부른다. sakadu_search_free로 멈춘다
///
/// # Safety
/// `roots`는 `n`개의, `asking`은 `n_asking`개의 NUL로 끝나는 UTF-8 경로를 가리키거나 (개수가 0이면) null.
/// `ctx`는 sakadu_search_free를 부를 때까지 유효해야 한다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_start(
    roots: *const *const c_char,
    n: usize,
    asking: *const *const c_char,
    n_asking: usize,
    on_change: SakaduSearchChanged,
    ctx: *mut c_void,
) -> *mut SakaduSearch {
    let home = std::env::var("HOME").map(|h| sakadu::util::normalize(&h)).unwrap_or_default();
    // SAFETY: 부르는 쪽이 n개의 유효한 문자열을 넘긴다
    let given = (n > 0 && !roots.is_null()).then(|| unsafe { texts(roots, n) });
    let mut opts = search::app_options(&home, &search::Setting::load(), given);
    if n > 0 && n_asking > 0 && !asking.is_null() {
        // SAFETY: 부르는 쪽이 n_asking개의 유효한 문자열을 넘긴다
        opts.protected = unsafe { texts(asking, n_asking) };
    }
    let asking = opts.protected.clone();
    let names = opts.roots.iter().map(|r| c_string(r)).collect();
    let notify = Arc::new(Mutex::new(Notify { call: on_change, ctx }));
    let n2 = notify.clone();
    let s = search::Search::start(opts, move || {
        let n = n2.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(call) = n.call {
            // SAFETY: 부르는 쪽이 준 함수와 손잡이. 풀면 call이 비어 여기 오지 않는다
            unsafe { call(n.ctx) };
        }
    });
    let finder = s.finder();
    Box::into_raw(Box::new(SakaduSearch { search: Some(s), finder, roots: names, asking, notify }))
}

/// 훑는 맨 위 폴더 수 (찾는 곳을 보여 줄 때)
///
/// # Safety
/// `s`는 sakadu_search_start가 돌려준, 아직 풀지 않은 색인
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_root_count(s: *const SakaduSearch) -> usize {
    // SAFETY: 위와 같다
    unsafe { s.as_ref() }.map_or(0, |s| s.roots.len())
}

/// 훑는 맨 위 폴더 하나 (색인을 풀 때까지 유효). 범위 밖이면 null
///
/// # Safety
/// `s`는 sakadu_search_start가 돌려준, 아직 풀지 않은 색인
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_root(s: *const SakaduSearch, i: usize) -> *const c_char {
    // SAFETY: 위와 같다
    unsafe { s.as_ref() }.and_then(|s| s.roots.get(i)).map_or(ptr::null(), |r| r.as_ptr())
}

/// 색인의 지금 상태 (어느 줄에서나)
///
/// # Safety
/// `s`는 sakadu_search_start가 돌려준, 아직 풀지 않은 색인
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_status(s: *const SakaduSearch) -> SakaduSearchStatus {
    // SAFETY: 위와 같다
    let Some(s) = (unsafe { s.as_ref() }) else { return SakaduSearchStatus { ready: false, entries: 0, denied: 0 } };
    let st = s.finder.status();
    SakaduSearchStatus { ready: st.ready, entries: st.entries as u64, denied: search::asks_access(&st.denied, &s.asking).len() as u64 }
}

/// 읽지 못한 폴더 가운데 맥이 접근을 묻는 것들 (줄마다 이름과 경로. 어느 줄에서나). sakadu_rows_free로 푼다
///
/// # Safety
/// `s`는 sakadu_search_start가 돌려준, 아직 풀지 않은 색인
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_denied(s: *const SakaduSearch) -> *mut SakaduRows {
    // SAFETY: 위와 같다
    let denied = unsafe { s.as_ref() }.map(SakaduSearch::denied).unwrap_or_default();
    SakaduRows::folders(&denied)
}

/// `dir`이 훑는 범위 안인가 (밖이면 그 폴더로 좁혀 찾아도 나오지 않는다: 홈의 라이브러리, 패키지 안, 다른 디스크)
///
/// # Safety
/// `s`는 sakadu_search_start가 돌려준, 아직 풀지 않은 색인. `dir`은 null이거나 NUL로 끝나는 UTF-8 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_covers(s: *const SakaduSearch, dir: *const c_char) -> bool {
    // SAFETY: 위와 같다
    let (Some(s), Some(dir)) = (unsafe { s.as_ref() }, unsafe { str_of(dir) }) else { return false };
    s.finder.covers(dir)
}

/// 할 일(읽을 폴더, 반영할 변경)이 없어질 때까지 `ms`밀리초까지 기다린다. 없어졌으면 true (시험·창 그림에서 쓴다)
///
/// # Safety
/// `s`는 sakadu_search_start가 돌려준, 아직 풀지 않은 색인. 만든 줄에서 부른다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_settle(s: *const SakaduSearch, ms: u64) -> bool {
    // SAFETY: 위와 같다
    unsafe { s.as_ref() }.and_then(|s| s.search.as_ref()).is_some_and(|s| s.settle(std::time::Duration::from_millis(ms)))
}

/// 거르기 메뉴의 줄들 (sakadu::search): 종류(kind 0, 번호는 순서대로 0부터)와 수정한 날짜(kind 1, 줄의 path가 날 수).
/// sakadu_rows_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_filters() -> *mut SakaduRows {
    let mut b = SakaduRows::default();
    for k in search::Kind::ALL {
        b.push(0, false, false, k.name(), "");
    }
    for (days, name) in search::WITHIN {
        b.push(1, false, false, name, &days.to_string());
    }
    b.finish()
}

/// 걸러 보는 것을 한 줄로 ("그림 · 7일 안"). 거르지 않으면 빈 글자. sakadu_string_free로 푼다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_search_filter_label(kind: u32, within_days: u32) -> *mut c_char {
    c_string(&search::Filter { kind: search::Kind::from_code(kind), within_days }.label()).into_raw()
}

/// 이름으로 찾는다 (검색어 규칙: sakadu::query). `scope`가 null이 아니면 그 폴더 아래만. 위에서부터 `limit`개.
/// `kind`(sakadu_search_filters의 종류 번호)와 `within_days`(수정한 지 며칠 안. 0이면 언제든)로 거른다.
/// 어느 줄에서나 부를 수 있다 (색인을 읽기만 한다). sakadu_found_free로 푼다
///
/// # Safety
/// `s`는 sakadu_search_start가 돌려준, 아직 풀지 않은 색인. `text`는 NUL로 끝나는 UTF-8, `scope`는 null이거나 그렇다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_find(s: *const SakaduSearch, text: *const c_char, scope: *const c_char, limit: usize, kind: u32, within_days: u32) -> *mut SakaduFound {
    // SAFETY: 위와 같다
    let (Some(s), Some(text)) = (unsafe { s.as_ref() }, unsafe { str_of(text) }) else { return ptr::null_mut() };
    // SAFETY: 위와 같다
    let filter = search::Filter { kind: search::Kind::from_code(kind), within_days };
    // SAFETY: 위와 같다
    let found = s.finder.find_filtered(text, unsafe { str_of(scope) }, limit, filter, std::time::SystemTime::now());
    let paths: Vec<CString> = found.hits.iter().map(|(_, p)| c_string(p)).collect();
    let hits = found
        .hits
        .iter()
        .zip(&paths)
        .map(|((is_dir, p), c)| SakaduHit { path: c.as_ptr(), name_at: p.rfind('/').map_or(0, |k| k + 1) as u32, is_dir: *is_dir })
        .collect();
    Box::into_raw(Box::new(SakaduFound { paths, hits, total: found.total as u64, micros: found.took.as_micros() as u64 }))
}

/// # Safety
/// `f`는 null이거나 sakadu_search_find가 돌려준, 아직 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_found_count(f: *const SakaduFound) -> usize {
    // SAFETY: 위와 같다
    unsafe { f.as_ref() }.map_or(0, |f| f.hits.len())
}

/// 결과 배열 (묶음을 풀 때까지 유효)
///
/// # Safety
/// `f`는 null이거나 sakadu_search_find가 돌려준, 아직 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_found_hits(f: *const SakaduFound) -> *const SakaduHit {
    // SAFETY: 위와 같다
    unsafe { f.as_ref() }.map_or(ptr::null(), |f| f.hits.as_ptr())
}

/// 맞는 것 전체 수 (돌려준 것보다 많을 수 있다)
///
/// # Safety
/// `f`는 null이거나 sakadu_search_find가 돌려준, 아직 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_found_total(f: *const SakaduFound) -> u64 {
    // SAFETY: 위와 같다
    unsafe { f.as_ref() }.map_or(0, |f| f.total)
}

/// 찾는 데 걸린 시간 (마이크로초)
///
/// # Safety
/// `f`는 null이거나 sakadu_search_find가 돌려준, 아직 풀지 않은 묶음
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_found_micros(f: *const SakaduFound) -> u64 {
    // SAFETY: 위와 같다
    unsafe { f.as_ref() }.map_or(0, |f| f.micros)
}

/// # Safety
/// `f`는 null이거나 sakadu_search_find가 돌려준 묶음이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_found_free(f: *mut SakaduFound) {
    if !f.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(f) });
    }
}

/// 이름에서 검색어와 맞은 곳 (굵게 보일 곳, sakadu::query::name_marks). `out`에 (시작, 길이)를 UTF-16 단위로 차례로 채운다
/// (NSString의 범위와 같다). 채운 범위 수를 돌려준다 (`max`개까지)
///
/// # Safety
/// `query`, `name`은 NUL로 끝나는 UTF-8. `out`은 `max * 2`칸을 쓸 수 있다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_name_marks(query: *const c_char, name: *const c_char, out: *mut u32, max: usize) -> usize {
    // SAFETY: 위와 같다
    let (Some(q), Some(name)) = (unsafe { str_of(query) }, unsafe { str_of(name) }) else { return 0 };
    let marks = sakadu::query::name_marks(q, name, '/');
    let utf16 = |byte: usize| name[..byte].encode_utf16().count() as u32;
    let mut n = 0;
    for (s, e) in marks.into_iter().take(max) {
        let (a, b) = (utf16(s), utf16(e));
        // SAFETY: n < max이고 out은 max * 2칸
        unsafe {
            *out.add(n * 2) = a;
            *out.add(n * 2 + 1) = b - a;
        }
        n += 1;
    }
    n
}

/// 색인을 멈추고 푼다. 돌아온 뒤로는 알림을 부르지 않는다
///
/// # Safety
/// `s`는 null이거나 sakadu_search_start가 돌려준 색인이고, 한 번만 푼다. 만든 줄에서 부른다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_search_free(s: *mut SakaduSearch) {
    if s.is_null() {
        return;
    }
    // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
    let mut s = unsafe { Box::from_raw(s) };
    // 알림부터 끊는다 (지금 부르는 중이면 끝나기를 기다린다)
    s.notify.lock().unwrap_or_else(|e| e.into_inner()).call = None;
    drop(s.search.take());
}

// ── 폴더 감시 ──────────────────────────────────────────

/// 감시하는 폴더 하나가 바뀌었다는 알림 (감시하는 줄에서 불린다. 메인 줄이 아니다). dir은 sakadu_watch_set으로 준 경로 그대로이고,
/// 부르는 동안만 유효하다
pub type SakaduWatchChanged = Option<unsafe extern "C" fn(ctx: *mut c_void, dir: *const c_char)>;

/// 알림을 받을 곳. 풀 때 비운다 (Notify와 같다)
struct WatchNotify {
    call: SakaduWatchChanged,
    ctx: *mut c_void,
}

// SAFETY: Notify와 같다
unsafe impl Send for WatchNotify {}

/// 폴더 감시 (sakadu::watch). 감시할 폴더 맞추기·기다리기는 어느 줄에서나, 풀기는 만든 줄에서
pub struct SakaduWatch {
    watcher: Option<sakadu::watch::Watcher>,
    handle: sakadu::watch::Handle,
    notify: Arc<Mutex<WatchNotify>>,
}

/// 감시를 시작한다. 감시하는 폴더에 항목이 생기거나 없어지거나 이름이 바뀌면 (모아서) 다른 줄에서 on_change(ctx, 폴더)를 부른다.
/// 시작하지 못하면 null (그때 앱은 감시 없이 돈다)
///
/// # Safety
/// `ctx`는 sakadu_watch_free를 부를 때까지 유효해야 한다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_watch_start(on_change: SakaduWatchChanged, ctx: *mut c_void) -> *mut SakaduWatch {
    let notify = Arc::new(Mutex::new(WatchNotify { call: on_change, ctx }));
    let n2 = notify.clone();
    let Some(watcher) = sakadu::watch::Watcher::start(move |dir| {
        let n = n2.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(call) = n.call {
            let dir = c_string(&dir);
            // SAFETY: 부르는 쪽이 준 함수와 손잡이. 풀면 call이 비어 여기 오지 않는다
            unsafe { call(n.ctx, dir.as_ptr()) };
        }
    }) else {
        return ptr::null_mut();
    };
    let handle = watcher.handle();
    Box::into_raw(Box::new(SakaduWatch { watcher: Some(watcher), handle, notify }))
}

/// 감시할 폴더를 이 n개로 맞춘다 (빠진 것은 그만 보고, 새로 든 것은 보기 시작한다)
///
/// # Safety
/// `w`는 sakadu_watch_start가 돌려준, 아직 풀지 않은 감시. `dirs`는 n개의 NUL로 끝나는 UTF-8 경로 (n이 0이면 null이어도 된다)
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_watch_set(w: *const SakaduWatch, dirs: *const *const c_char, n: usize) {
    // SAFETY: 위와 같다
    let Some(w) = (unsafe { w.as_ref() }) else { return };
    if let Some(watcher) = &w.watcher {
        // SAFETY: 부르는 쪽이 n개의 유효한 문자열을 넘긴다
        watcher.set(unsafe { texts(dirs, n) });
    }
}

/// 폴더 dir의 감시가 걸릴 때까지 기다린다 (길어도 ms 밀리초). 폴더는 이 뒤에 읽는다: 그래야 읽는 사이의 변화도 알림으로 온다.
/// 뒷줄에서 부른다
///
/// # Safety
/// `w`는 sakadu_watch_start가 돌려준, 아직 풀지 않은 감시. `dir`은 NUL로 끝나는 UTF-8 경로
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_watch_wait(w: *const SakaduWatch, dir: *const c_char, ms: u64) {
    // SAFETY: 위와 같다
    let (Some(w), Some(dir)) = (unsafe { w.as_ref() }, unsafe { str_of(dir) }) else { return };
    w.handle.wait_watched(dir, std::time::Duration::from_millis(ms));
}

/// 감시를 멈추고 푼다. 돌아온 뒤로는 알림이 오지 않는다
///
/// # Safety
/// `w`는 null이거나 sakadu_watch_start가 돌려준 감시이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_watch_free(w: *mut SakaduWatch) {
    if w.is_null() {
        return;
    }
    // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
    let mut w = unsafe { Box::from_raw(w) };
    w.notify.lock().unwrap_or_else(|e| e.into_inner()).call = None;
    drop(w.watcher.take());
}

// ── 파일 작업 ──────────────────────────────────────────

/// 파일 작업 창구 (sakadu::jobs::desk). 되돌리기 기록을 지닌다. 화면은 뒷줄 하나에서 한 번에 하나씩 부른다
pub struct SakaduDesk {
    desk: Mutex<sakadu::jobs::desk::Desk>,
    /// 진행을 읽고 그만두게 하는 손잡이: 창구가 일하느라 잠겨 있는 동안에도 다른 줄에서 쓴다
    progress: std::sync::Arc<sakadu::jobs::desk::Progress>,
}

/// 한 일의 결과: 알릴 말, 고를 이름들, 이름 고치기를 시작할 이름
pub struct SakaduOutcome {
    note: Option<CString>,
    select: Vec<CString>,
    rename: Option<CString>,
    failed: bool,
    links_changed: bool,
}

fn give_outcome(mut o: sakadu::jobs::desk::Outcome) -> *mut SakaduOutcome {
    tops_follow(&o.moved);
    let links_changed = match links::follow(&o.moved) {
        Ok(changed) => changed,
        Err(e) => {
            let warning = format!("링크의 새 위치를 저장하지 못했어요. {}", sakadu::errtext::io(&e));
            o.note = Some(match o.note {
                Some(note) => format!("{note}\n{warning}"),
                None => warning,
            });
            o.failed = true;
            false
        }
    };
    Box::into_raw(Box::new(SakaduOutcome {
        note: o.note.as_deref().map(c_string),
        select: o.select.iter().map(|n| c_string(n)).collect(),
        rename: o.rename.as_deref().map(c_string),
        failed: o.failed,
        links_changed,
    }))
}

/// 창구로 일을 한다 (창구가 없거나 경로가 글자가 아니면 null)
///
/// # Safety
/// `d`는 null이거나 sakadu_desk_new가 돌려준, 아직 풀지 않은 창구
unsafe fn with_desk(d: *const SakaduDesk, f: impl FnOnce(&mut sakadu::jobs::desk::Desk) -> Option<sakadu::jobs::desk::Outcome>) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    let Some(d) = (unsafe { d.as_ref() }) else { return ptr::null_mut() };
    let mut desk = d.desk.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut desk).map_or(ptr::null_mut(), give_outcome)
}

/// '맨 위에 고정' 파일을 읽어 고치고 쓰는 동안 잡는 자물쇠: 화면 줄의 고정·풀기와 파일 작업 줄의 따라가기가
/// 겹치면 한쪽이 쓴 것을 다른 쪽이 덮어쓴다 (둘 다 파일 전체를 다시 쓴다)
static TOPS: Mutex<()> = Mutex::new(());

fn tops_lock() -> std::sync::MutexGuard<'static, ()> {
    TOPS.lock().unwrap_or_else(|e| e.into_inner())
}

/// 사카두가 옮기거나 이름을 바꾼 항목들을 '맨 위에 고정'이 따라간다 (sakadu::tops::Tops::moved). 고정이 하나도 없으면 파일을 쓰지 않는다
fn tops_follow(moved: &[(String, String)]) {
    if moved.is_empty() {
        return;
    }
    let _one = tops_lock();
    let mut tops = sakadu::tops::Tops::load();
    let mut changed = false;
    for (from, to) in moved {
        changed |= tops.moved(from, to);
    }
    if changed {
        // 저장하지 못해도 파일 작업의 결과는 그대로 알린다 (고정만 따라가지 못한다)
        let _ = tops.save();
    }
}

/// n개의 (경로 또는 이름, 파일 번호). ids가 null이면 번호는 모두 0
///
/// # Safety
/// `names`는 n개의 NUL로 끝나는 UTF-8 글자, `ids`는 null이거나 n개의 수
unsafe fn pairs(names: *const *const c_char, ids: *const u64, n: usize) -> Vec<(String, u64)> {
    if names.is_null() {
        return Vec::new();
    }
    (0..n)
        .filter_map(|k| {
            // SAFETY: 부르는 쪽이 n개를 넘긴다
            let name = unsafe { str_of(*names.add(k)) }?;
            // SAFETY: 위와 같다
            let id = if ids.is_null() { 0 } else { unsafe { *ids.add(k) } };
            Some((name.to_string(), id))
        })
        .collect()
}

#[unsafe(no_mangle)]
pub extern "C" fn sakadu_desk_new() -> *mut SakaduDesk {
    let desk = sakadu::jobs::desk::Desk::new();
    let progress = desk.progress();
    Box::into_raw(Box::new(SakaduDesk { desk: Mutex::new(desk), progress }))
}

/// 여러 개를 하는 일(붙여넣기·끌어 놓기·복제)의 진행: 하고 있으면 true이고 한 개수와 전체 개수를 적는다.
/// 창구가 일하는 동안 다른 줄에서 불러도 된다
///
/// # Safety
/// `d`는 null이거나 아직 풀지 않은 창구, `done`·`total`은 null이거나 쓸 수 있는 곳
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_progress(d: *const SakaduDesk, done: *mut usize, total: *mut usize) -> bool {
    // SAFETY: 위와 같다
    let Some((n, of)) = unsafe { d.as_ref() }.and_then(|d| d.progress.get()) else { return false };
    // SAFETY: 위와 같다
    unsafe {
        if let Some(done) = done.as_mut() {
            *done = n;
        }
        if let Some(total) = total.as_mut() {
            *total = of;
        }
    }
    true
}

/// 지금 하는 일의 진행이 개수가 아니라 백분율인지 (압축하기·압축 풀기: sakadu_desk_progress의 전체가 100이다)
///
/// # Safety
/// `d`는 null이거나 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_progress_percent(d: *const SakaduDesk) -> bool {
    // SAFETY: 위와 같다
    unsafe { d.as_ref() }.is_some_and(|d| d.progress.is_percent())
}

/// 지금 하는 일을 그만두라고 알린다 (하던 하나까지만 한다). 하는 일이 없으면 아무 일도 없다
///
/// # Safety
/// `d`는 null이거나 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_cancel(d: *const SakaduDesk) {
    // SAFETY: 위와 같다
    if let Some(d) = unsafe { d.as_ref() } {
        d.progress.cancel();
    }
}

/// # Safety
/// `d`는 null이거나 sakadu_desk_new가 돌려준 창구이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_free(d: *mut SakaduDesk) {
    if !d.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(d) });
    }
}

/// 되돌릴 작업이 있는지
///
/// # Safety
/// `d`는 null이거나 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_can_undo(d: *const SakaduDesk) -> bool {
    // SAFETY: 위와 같다
    unsafe { d.as_ref() }.is_some_and(|d| d.desk.lock().unwrap_or_else(|e| e.into_inner()).can_undo())
}

/// 되돌리기 기록의 판: 새 일을 기록하거나 되돌릴 때마다 는다 (알림의 되돌리기 단추가 그 뒤로 다른 일이 없었는지 본다)
///
/// # Safety
/// `d`는 null이거나 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_rev(d: *const SakaduDesk) -> u64 {
    // SAFETY: 위와 같다
    unsafe { d.as_ref() }.map_or(0, |d| d.desk.lock().unwrap_or_else(|e| e.into_inner()).rev())
}

/// 다음에 되돌릴 일의 이름 ("휴지통으로 이동"). 되돌릴 것이 없으면 null. `sakadu_string_free`로 푼다
///
/// # Safety
/// `d`는 null이거나 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_undo_name(d: *const SakaduDesk) -> *mut c_char {
    // SAFETY: 위와 같다
    let name = unsafe { d.as_ref() }.and_then(|d| d.desk.lock().unwrap_or_else(|e| e.into_inner()).undo_name());
    name.map_or(ptr::null_mut(), |n| c_string(n).into_raw())
}

/// 다음에 다시 실행할 일의 이름 ("휴지통으로 이동"). 다시 실행할 것이 없으면 null. `sakadu_string_free`로 푼다
///
/// # Safety
/// `d`는 null이거나 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_redo_name(d: *const SakaduDesk) -> *mut c_char {
    // SAFETY: 위와 같다
    let name = unsafe { d.as_ref() }.and_then(|d| d.desk.lock().unwrap_or_else(|e| e.into_inner()).redo_name());
    name.map_or(ptr::null_mut(), |n| c_string(n).into_raw())
}

/// 가장 나중에 되돌린 작업을 다시 한다
///
/// # Safety
/// `d`는 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_redo(d: *const SakaduDesk) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.redo())) }
}

/// dir 안에 새 폴더를 만든다
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `dir`은 NUL로 끝나는 UTF-8 경로
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_new_folder(d: *const SakaduDesk, dir: *const c_char) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.new_folder(str_of(dir)?))) }
}

/// dir 안의 from을 to로 이름을 바꾼다 (file_id는 목록에서 본 번호)
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, 글자는 NUL로 끝나는 UTF-8
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_rename(d: *const SakaduDesk, dir: *const c_char, from: *const c_char, to: *const c_char, file_id: u64, show_hidden: bool) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.rename(str_of(dir)?, str_of(from)?, str_of(to)?, file_id, show_hidden))) }
}

/// dir 안의 n개 항목(이름, 번호)을 휴지통으로 보낸다
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `dir`은 NUL로 끝나는 UTF-8, `names`는 n개, `ids`는 null이거나 n개
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_trash(d: *const SakaduDesk, dir: *const c_char, names: *const *const c_char, ids: *const u64, n: usize) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.trash(str_of(dir)?, pairs(names, ids, n)))) }
}

/// dir 안의 n개 항목(이름, 번호)을 숨기거나(hide) 숨김을 푼다 (#191). show_hidden은 그 칸이 숨김 항목을 보이는지
/// (숨겼는데 보이지 않으면 알림에 다시 보는 법을 덧붙인다). 진행은 sakadu_desk_progress로 읽는다
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `dir`은 NUL로 끝나는 UTF-8, `names`는 n개, `ids`는 null이거나 n개
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_hide(d: *const SakaduDesk, dir: *const c_char, names: *const *const c_char, ids: *const u64, n: usize, hide: bool, show_hidden: bool) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.hide(str_of(dir)?, pairs(names, ids, n), hide, show_hidden))) }
}

/// n개 항목(전체 경로, 번호. 모르면 0)을 dir로 복사하거나 (move면) 옮긴다
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `dir`은 NUL로 끝나는 UTF-8, `paths`는 n개, `ids`는 null이거나 n개
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_paste(d: *const SakaduDesk, dir: *const c_char, paths: *const *const c_char, ids: *const u64, n: usize, move_items: bool) -> *mut SakaduOutcome {
    use sakadu::jobs::desk::Paste;
    let how = if move_items { Paste::Move } else { Paste::Copy };
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.paste(str_of(dir)?, pairs(paths, ids, n), how))) }
}

/// 끌어다 놓아 옮기기: n개 항목(전체 경로, 번호. 모르면 0)을 dir로 옮기되, 다른 디스크의 것은 복사만 한다 (원본은 그대로 둔다)
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `dir`은 NUL로 끝나는 UTF-8, `paths`는 n개, `ids`는 null이거나 n개
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_drop(d: *const SakaduDesk, dir: *const c_char, paths: *const *const c_char, ids: *const u64, n: usize) -> *mut SakaduOutcome {
    use sakadu::jobs::desk::Paste;
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.paste(str_of(dir)?, pairs(paths, ids, n), Paste::Drop))) }
}

/// id의 Link 파일 n개(전체 경로)를 묶인 폴더 dirs(sakadu_link_at의 members 그대로)에서만 보이게 옮긴다 (#168. 모두면 Link 폴더
/// 바로 아래로, 아니면 범위 폴더로). 다 옮기면 누구와 보는지 알린다. here는 지금 보는 묶인 폴더 (Link 폴더를 직접 열었으면 null)
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `id`는 NUL로 끝나는 UTF-8, `paths`는 n개, `dirs`는 count개, `here`는 null이거나 NUL로 끝나는 UTF-8
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_link_scope(d: *const SakaduDesk, id: *const c_char, paths: *const *const c_char, n: usize, dirs: *const *const c_char, count: usize, here: *const c_char) -> *mut SakaduOutcome {
    use sakadu::jobs::desk::{Outcome, Paste};
    // SAFETY: 위와 같다
    let (id, paths, dirs, here) = unsafe { (str_of(id), texts(paths, n), texts(dirs, count), str_of(here)) };
    let place = match id {
        Some(id) if paths.len() == n && dirs.len() == count => links::scopes::prepare(id, &paths, &dirs, here),
        _ => Err("경로가 올바르지 않아요".to_string()),
    };
    // SAFETY: 위와 같다
    unsafe {
        with_desk(d, |desk| {
            let place = match place {
                Ok(place) => place,
                Err(why) => return Some(Outcome { note: Some(why), failed: true, ..Outcome::default() }),
            };
            if place.items.is_empty() {
                return Some(Outcome::default());
            }
            let n = place.items.len();
            let mut o = desk.paste(&place.dest, place.items.clone(), Paste::Move);
            // 다 옮겼고 번호를 붙인 것도 없으면 '옮겼어요' 대신 누구와 보는지를. 하지 못한 것이 있으면 그 까닭을 그대로 둔다
            let kept_names = place.items.iter().zip(&o.moved).all(|((from, _), (_, to))| sakadu::util::file_name(from) == sakadu::util::file_name(to));
            if !o.failed && o.moved.len() == n && kept_names {
                o.note = Some(place.note(n));
            }
            Some(o)
        })
    }
}

/// dir 안의 n개 항목(이름, 번호)을 그 폴더에 복제한다 (번호를 붙인 이름으로)
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `dir`은 NUL로 끝나는 UTF-8, `names`는 n개, `ids`는 null이거나 n개
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_duplicate(d: *const SakaduDesk, dir: *const c_char, names: *const *const c_char, ids: *const u64, n: usize) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.duplicate(str_of(dir)?, pairs(names, ids, n)))) }
}

/// n개 항목(전체 경로)을 zip 하나로 압축한다: 모두 한 폴더에 있으면 그 폴더에, 아니면 보고 있는 폴더 dir에
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `dir`은 NUL로 끝나는 UTF-8, `paths`는 n개의 그런 글자
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_zip(d: *const SakaduDesk, dir: *const c_char, paths: *const *const c_char, n: usize) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.pack(sakadu::pack::Work::zip(texts(paths, n), str_of(dir)?)))) }
}

/// 압축 파일 n개(전체 경로)를 저마다 있는 폴더에 푼다
///
/// # Safety
/// `d`는 아직 풀지 않은 창구, `paths`는 n개의 NUL로 끝나는 UTF-8
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_unzip(d: *const SakaduDesk, paths: *const *const c_char, n: usize) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.pack(sakadu::pack::Work::Unzip { archives: texts(paths, n) }))) }
}

/// 가장 나중에 한 작업을 되돌린다
///
/// # Safety
/// `d`는 아직 풀지 않은 창구
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_desk_undo(d: *const SakaduDesk) -> *mut SakaduOutcome {
    // SAFETY: 위와 같다
    unsafe { with_desk(d, |desk| Some(desk.undo())) }
}

/// 이름을 고칠 때 미리 골라 둘 앞부분의 길이 (UTF-16 단위). 파일은 확장자 앞까지, 폴더와 확장자 없는 이름은 전체
///
/// # Safety
/// `name`은 NUL로 끝나는 UTF-8
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_stem_units(name: *const c_char, is_dir: bool) -> usize {
    // SAFETY: 위와 같다
    unsafe { str_of(name) }.map_or(0, |n| sakadu::fileops::stem_units(n, is_dir))
}

/// 시험 모드를 켠다 (앱의 --selftest만): 휴지통 대신 임시 폴더 안의 가짜 휴지통으로 보내고, 임시 폴더 밖을 건드리려 하면 멈춘다
#[unsafe(no_mangle)]
pub extern "C" fn sakadu_jobs_testing() {
    sakadu::jobs::testing::enable();
}

/// 알릴 말 (없으면 null). 결과를 풀 때까지 유효
///
/// # Safety
/// `o`는 null이거나 아직 풀지 않은 결과
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_outcome_note(o: *const SakaduOutcome) -> *const c_char {
    // SAFETY: 위와 같다
    unsafe { o.as_ref() }.and_then(|o| o.note.as_ref()).map_or(ptr::null(), |s| s.as_ptr())
}

/// 하지 못한 것이 있는지 (알림을 닫을 때까지 남긴다)
///
/// # Safety
/// `o`는 null이거나 아직 풀지 않은 결과
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_outcome_failed(o: *const SakaduOutcome) -> bool {
    // SAFETY: 위와 같다
    unsafe { o.as_ref() }.is_some_and(|o| o.failed)
}

/// # Safety
/// `o`는 null이거나 아직 풀지 않은 결과
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_outcome_links_changed(o: *const SakaduOutcome) -> bool {
    // SAFETY: 위와 같다
    unsafe { o.as_ref() }.is_some_and(|o| o.links_changed)
}

/// 고를 이름 수
///
/// # Safety
/// `o`는 null이거나 아직 풀지 않은 결과
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_outcome_select_count(o: *const SakaduOutcome) -> usize {
    // SAFETY: 위와 같다
    unsafe { o.as_ref() }.map_or(0, |o| o.select.len())
}

/// 고를 이름 하나 (범위 밖이면 null). 결과를 풀 때까지 유효
///
/// # Safety
/// `o`는 null이거나 아직 풀지 않은 결과
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_outcome_select(o: *const SakaduOutcome, i: usize) -> *const c_char {
    // SAFETY: 위와 같다
    unsafe { o.as_ref() }.and_then(|o| o.select.get(i)).map_or(ptr::null(), |s| s.as_ptr())
}

/// 이름 고치기를 시작할 이름 (없으면 null). 결과를 풀 때까지 유효
///
/// # Safety
/// `o`는 null이거나 아직 풀지 않은 결과
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_outcome_rename(o: *const SakaduOutcome) -> *const c_char {
    // SAFETY: 위와 같다
    unsafe { o.as_ref() }.and_then(|o| o.rename.as_ref()).map_or(ptr::null(), |s| s.as_ptr())
}

/// # Safety
/// `o`는 null이거나 돌려받은 결과이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_outcome_free(o: *mut SakaduOutcome) {
    if !o.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(o) });
    }
}

// ── 사이드바 폴더 트리 ─────────────────────────────────
// 규칙은 공용 코드 sakadu::side_tree (Windows와 같다). 하위 폴더 읽기는 화면이 뒷줄에서 sakadu_tree_read로 하고 sakadu_tree_finish로 넘긴다.
// 뿌리는 경로로 받는다: null이면 '이 Mac'(Windows의 내 PC), 아니면 늘 보이는 곳의 경로

/// 펼친 상태·읽은 하위 폴더와 마지막으로 모은 줄
pub struct SakaduTree {
    tree: sakadu::side_tree::Tree,
    rows: Vec<SakaduTreeRow>,
    _strings: Vec<CString>,
}

/// 보이는 트리 줄 하나 (뿌리 줄인 이 Mac·늘 보이는 곳은 빼고 그 아래의 줄). 글자는 다음 sakadu_tree_rebuild까지 유효하다
#[repr(C)]
pub struct SakaduTreeRow {
    /// 매달린 뿌리: -1 이 Mac, 아니면 sakadu_tree_rebuild에 넘긴 늘 보이는 곳의 차례
    pub root: i32,
    pub path: *const c_char,
    pub name: *const c_char,
    /// 뿌리 바로 아래가 1
    pub depth: u32,
    /// 이 Mac 아래 디스크 줄이면 넘긴 디스크의 차례, 아니면 -1
    pub icon: i32,
    /// 0 하위 폴더 없음, 1 접힘, 2 펼침
    pub twisty: u8,
    /// 0 폴더, 1 읽는 중, 2 열 수 없음 (안내 줄. path는 그 부모, name은 보일 말)
    pub note: u8,
}

/// 뒷줄에서 읽은 하위 폴더 (sakadu_tree_finish가 받아 푼다)
pub struct SakaduTreeKids(sakadu::side_tree::Kids);

fn twisty_code(t: sakadu::side_tree::Twisty) -> u8 {
    use sakadu::side_tree::Twisty;
    match t {
        Twisty::None => 0,
        Twisty::Closed => 1,
        Twisty::Open => 2,
    }
}

/// 뿌리 경로 (null이면 이 Mac)
unsafe fn tree_root(root: *const c_char) -> String {
    // SAFETY: 부르는 쪽이 null이거나 유효한 문자열을 넘긴다
    unsafe { str_of(root) }.map_or_else(|| sakadu::side_tree::COMPUTER.to_string(), str::to_string)
}

#[unsafe(no_mangle)]
pub extern "C" fn sakadu_tree_new() -> *mut SakaduTree {
    Box::into_raw(Box::new(SakaduTree { tree: Default::default(), rows: Vec::new(), _strings: Vec::new() }))
}

/// # Safety
/// `t`는 null이거나 sakadu_tree_new가 준 것이고, 한 번만 푼다
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_free(t: *mut SakaduTree) {
    if !t.is_null() {
        // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
        drop(unsafe { Box::from_raw(t) });
    }
}

/// 뿌리 root 아래의 path 줄(null이면 뿌리 줄 자신)을 펼치거나 접는다.
/// 새로 읽어야 하면 true를 돌려주고 읽는 중으로 적는다: 화면이 뒷줄에서 sakadu_tree_read(path)를 부른다 (뿌리 줄 자신이면 그 경로)
///
/// # Safety
/// `t`는 유효한 트리, `root`·`path`는 null이거나 유효한 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_set_open(t: *mut SakaduTree, root: *const c_char, path: *const c_char, open: bool) -> bool {
    // SAFETY: 부르는 쪽이 유효한 트리와 문자열을 넘긴다
    let (Some(t), root) = (unsafe { t.as_mut() }, unsafe { tree_root(root) }) else { return false };
    let path = unsafe { str_of(path) }.map_or_else(|| root.clone(), str::to_string);
    let read = t.tree.set_open(&sakadu::side_tree::root_key_of(&root), &path, open);
    if read {
        t.tree.begin_read(&path);
    }
    read
}

/// 뿌리 줄(이 Mac·늘 보이는 곳)의 접기 표시: 0 없음, 1 접힘, 2 펼침. keep: 지금 보는 폴더 (null이면 없음)
///
/// # Safety
/// `t`는 유효한 트리, 문자열은 null이거나 유효한 것
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_root_twisty(t: *const SakaduTree, root: *const c_char, show_hidden: bool, keep: *const c_char) -> u8 {
    // SAFETY: 부르는 쪽이 유효한 트리와 문자열을 넘긴다
    let Some(t) = (unsafe { t.as_ref() }) else { return 0 };
    let root = unsafe { tree_root(root) };
    twisty_code(t.tree.root_twisty(&root, show_hidden, unsafe { str_of(keep) }))
}

/// 보이는 줄을 다시 모은다: 이 Mac 아래(디스크 이름·경로 nd개), 그다음 늘 보이는 곳 np개 아래 차례로. 줄 수를 돌려준다
///
/// # Safety
/// `t`는 유효한 트리, 목록은 null이거나 그 수만큼의 문자열, `keep`은 null이거나 유효한 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_rebuild(
    t: *mut SakaduTree,
    disk_names: *const *const c_char,
    disk_paths: *const *const c_char,
    nd: usize,
    places: *const *const c_char,
    np: usize,
    show_hidden: bool,
    keep: *const c_char,
) -> usize {
    use sakadu::side_tree::{COMPUTER, TreeRow};
    // SAFETY: 부르는 쪽이 유효한 트리와 목록을 넘긴다
    let Some(t) = (unsafe { t.as_mut() }) else { return 0 };
    let (names, paths, places) = unsafe { (texts(disk_names, nd), texts(disk_paths, nd), texts(places, np)) };
    let keep = unsafe { str_of(keep) };
    let drives: Vec<(String, String, i32)> = names.into_iter().zip(paths).enumerate().map(|(i, (n, p))| (n, p, i as i32)).collect();
    let mut grown: Vec<(i32, TreeRow)> = Vec::new();
    let mut grow = |root: &str, index: i32| {
        let mut out = Vec::new();
        t.tree.grow(root, &drives, show_hidden, keep, &mut out);
        grown.extend(out.into_iter().map(|r| (index, r)));
    };
    grow(COMPUTER, -1);
    for (i, p) in places.iter().enumerate() {
        grow(p, i as i32);
    }
    let mut strings = Vec::with_capacity(grown.len() * 2);
    t.rows = grown
        .into_iter()
        .map(|(root, r)| {
            // 안내 줄은 이름 자리에 그 말 (공용 코드의 말: 읽는 중…, 열 수 없어요)
            let (path, name) = (c_string(&r.path), c_string(r.note.unwrap_or(&r.name)));
            let row = SakaduTreeRow {
                root,
                path: path.as_ptr(),
                name: name.as_ptr(),
                depth: r.depth as u32,
                icon: r.icon,
                twisty: twisty_code(r.twisty),
                note: match r.note {
                    None => 0,
                    Some(sakadu::side_tree::READING) => 1,
                    Some(_) => 2,
                },
            };
            strings.push(path);
            strings.push(name);
            row
        })
        .collect();
    t._strings = strings;
    t.rows.len()
}

/// 마지막으로 모은 줄 (sakadu_tree_rebuild가 돌려준 수만큼)
///
/// # Safety
/// `t`는 null이거나 유효한 트리
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_rows(t: *const SakaduTree) -> *const SakaduTreeRow {
    // SAFETY: 부르는 쪽이 유효한 트리를 넘긴다
    unsafe { t.as_ref() }.map_or(ptr::null(), |t| t.rows.as_ptr())
}

/// 폴더 path의 하위 폴더를 읽는다 (디스크를 읽으니 뒷줄에서 부른다). 트리를 건드리지 않는다
///
/// # Safety
/// `path`는 유효한 문자열
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_read(path: *const c_char) -> *mut SakaduTreeKids {
    // SAFETY: 부르는 쪽이 유효한 문자열을 넘긴다
    let kids = unsafe { str_of(path) }.map_or(sakadu::side_tree::Kids::Failed, sakadu::side_tree::read_kids);
    Box::into_raw(Box::new(SakaduTreeKids(kids)))
}

/// 뒷줄에서 읽은 것을 트리에 넣는다 (kids는 여기서 푼다). 줄은 sakadu_tree_rebuild로 다시 모은다
///
/// # Safety
/// `t`는 유효한 트리, `path`는 유효한 문자열, `kids`는 sakadu_tree_read가 준 것 (한 번만 넘긴다)
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_finish(t: *mut SakaduTree, path: *const c_char, kids: *mut SakaduTreeKids) {
    if kids.is_null() {
        return;
    }
    // SAFETY: Box::into_raw로 넘긴 것을 그대로 돌려받는다
    let kids = unsafe { Box::from_raw(kids) }.0;
    if let (Some(t), Some(path)) = (unsafe { t.as_mut() }, unsafe { str_of(path) }) {
        t.tree.finish_read(path, kids);
    }
}

/// 칸이 폴더를 읽었다: 트리가 그 폴더의 하위 폴더를 읽어 두었으면 고친다 (숨김이라 목록에서 뺀 폴더도 함께 본다). 바뀌었으면 true
///
/// # Safety
/// `t`는 유효한 트리, `l`은 null이거나 풀지 않은 목록
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_observe(t: *mut SakaduTree, l: *const SakaduListing) -> bool {
    // SAFETY: 부르는 쪽이 유효한 트리와 목록을 넘긴다
    let (Some(t), Some(l)) = (unsafe { t.as_mut() }, unsafe { l.as_ref() }) else { return false };
    let Some(dir) = l.dir() else { return false };
    if !matches!(t.tree.kids(dir), Some(sakadu::side_tree::Kids::Ready(_))) {
        return false;
    }
    // 하위 폴더를 펼친 줄은 이 폴더에 직접 속하지 않는다
    let all: Vec<Entry> = l.tab.entries.iter().filter(|e| e.is_dir() && e.depth == 0 && e.zone == 0).chain(&l.hidden_dirs).cloned().collect();
    t.tree.observe(dir, &all)
}

/// 지금 폴더 dir까지 펼친다 (Windows의 '지금 폴더 따라가기'): 늘 보이는 곳 가운데 dir을 담은 가장 깊은 것 아래에서, 없으면 이 Mac › 디스크 아래에서.
/// 펼칠 곳이 없으면 null. 있으면 새로 읽어야 할 경로들(줄의 path)을 돌려주고 읽는 중으로 적는다. root_out: 펼친 뿌리 (-1 이 Mac, 아니면 places의 차례)
///
/// # Safety
/// `t`는 유효한 트리, 목록은 null이거나 그 수만큼의 문자열, `dir`은 유효한 문자열, `root_out`은 null이거나 쓸 수 있는 자리
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sakadu_tree_follow(
    t: *mut SakaduTree,
    places: *const *const c_char,
    np: usize,
    disk_paths: *const *const c_char,
    nd: usize,
    dir: *const c_char,
    root_out: *mut i32,
) -> *mut SakaduRows {
    use sakadu::side_tree::{COMPUTER, follow_plan, root_key_of};
    // SAFETY: 부르는 쪽이 유효한 트리·목록·문자열을 넘긴다
    let (Some(t), Some(dir)) = (unsafe { t.as_mut() }, unsafe { str_of(dir) }) else { return ptr::null_mut() };
    let (places, disks) = unsafe { (texts(places, np), texts(disk_paths, nd)) };
    let Some((root, steps)) = follow_plan(&places, Some(&disks), dir) else { return ptr::null_mut() };
    if !root_out.is_null() {
        let index = if root == COMPUTER { -1 } else { places.iter().position(|p| *p == root).map_or(-1, |i| i as i32) };
        // SAFETY: 부르는 쪽이 쓸 수 있는 자리를 넘긴다
        unsafe { *root_out = index };
    }
    let mut b = SakaduRows::default();
    for p in t.tree.open_along(&root_key_of(&root), &steps) {
        b.push(0, false, true, "", &p);
    }
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 트리에서 같은 이름의 파일은 전체 경로로 구별한다. 하위 목록을 풀어도 경로와 이름을 빌릴 수 있다.
    #[test]
    fn listing_tree_owns_nested_rows_and_groups_them_under_the_root() {
        use sakadu::listing::{ATTR_HIDDEN, Kind};
        let dir = |s| Entry::from_str(s, Kind::Dir);
        let file = |s| Entry::from_str(s, Kind::File);
        let mut root = SakaduListing::new("/test", vec![dir("z"), dir("a"), file("same.txt")], false);
        root.tab.set_tops([pane::top_key("z")].into_iter().collect());
        root.sort(Arrange::default());
        let mut hidden = file(".hide");
        hidden.attrs = ATTR_HIDDEN;
        let mut child = SakaduListing::new("/test/z", vec![file("same.txt"), dir("b"), hidden], false);
        child.tab.set_tops([pane::top_key("same.txt")].into_iter().collect());
        let grand = SakaduListing::new("/test/z/b", vec![file("2.txt"), file("10.txt")], false);
        // SAFETY: 시험에서 만든 두 묶음의 수명 안에서만 넘기고 다시 늘어놓은 뒤에는 배열을 새로 받는다
        unsafe {
            assert!(!sakadu_listing_expand(&mut root, c"/test/a".as_ptr(), &child, 0, false));
            assert!(sakadu_listing_expand(&mut root, c"/test/z".as_ptr(), &child, 0, false));
            drop(child);
            let b = root.view[1].target;
            assert!(sakadu_listing_expand(&mut root, b, &grand, 0x30, true));
            drop(grand);
            assert_eq!(sakadu_listing_total(&root), 7);
            assert_eq!(root.sections[0].1, 5);
            assert!(root.view[0].target.is_null() && root.view[0].expanded && root.view[1].expanded);
            assert_eq!(root.view[4].flags & SAKADU_ENTRY_TOP, 0);
            assert_eq!(CStr::from_ptr(root.view[4].target), c"/test/z/same.txt");
            assert_eq!(CStr::from_ptr(root.view[2].name), c"10.txt");
            assert!(!root.present().contains(&pane::top_key("b")));
            sakadu_listing_filter(&mut root, c"2.txt".as_ptr(), 0, false);
            assert_eq!(root.view.iter().map(|e| e.depth).collect::<Vec<_>>(), [0, 1, 2]);
            assert_eq!(CStr::from_ptr(root.view[2].target), c"/test/z/b/2.txt");
            sakadu_listing_filter(&mut root, c"same".as_ptr(), 0, false);
            assert_eq!(root.view.iter().map(|e| e.depth).collect::<Vec<_>>(), [0, 1, 0]);
            assert!(root.view[2].target.is_null());
        }
    }

    /// 자리 계산은 공용 코드(Windows) 그대로 나온다: 칸 배치·틈, 칸 안 짜임, 탭 칩, 작업 막대

    /// 사이드바 폴더 트리: 늘 보이는 곳 펼치기·읽기, 지금 폴더 따라가기, 칸이 읽은 목록으로 고치기(숨긴 폴더도), 이 Mac › 디스크
    #[test]
    fn folder_tree_reads_follows_and_observes() {
        let root = std::env::temp_dir().join(format!("sakadu-bridge-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::create_dir_all(root.join(".h")).unwrap();
        let path = root.to_string_lossy().into_owned();
        let place = c_string(&path);
        let places = [place.as_ptr()];
        let rows = |t: *mut SakaduTree, hidden: bool| -> Vec<(i32, String, u32, u8, u8)> {
            unsafe {
                let n = sakadu_tree_rebuild(t, ptr::null(), ptr::null(), 0, places.as_ptr(), 1, hidden, ptr::null());
                std::slice::from_raw_parts(sakadu_tree_rows(t), n).iter().map(|r| (r.root, CStr::from_ptr(r.name).to_string_lossy().into_owned(), r.depth, r.twisty, r.note)).collect()
            }
        };
        unsafe {
            let t = sakadu_tree_new();
            assert_eq!(sakadu_tree_root_twisty(t, place.as_ptr(), false, ptr::null()), 1, "모르면 펼칠 수 있다고 본다");
            assert!(sakadu_tree_set_open(t, place.as_ptr(), ptr::null(), true));
            assert_eq!(rows(t, false), [(0, "읽는 중…".to_string(), 1, 0, 1)], "읽는 중");
            sakadu_tree_finish(t, place.as_ptr(), sakadu_tree_read(place.as_ptr()));
            assert_eq!(rows(t, false), [(0, "a".to_string(), 1, 1, 0)], "숨긴 .h는 빼고");
            assert_eq!(sakadu_tree_root_twisty(t, place.as_ptr(), false, ptr::null()), 2);

            // 지금 폴더 a/b를 따라간다: a를 펼치고 읽는다
            let dir = c_string(&format!("{path}/a/b"));
            let mut at = 9;
            let r = sakadu_tree_follow(t, places.as_ptr(), 1, ptr::null(), 0, dir.as_ptr(), &mut at);
            assert!(!r.is_null());
            let read: Vec<String> = std::slice::from_raw_parts(sakadu_rows_items(r), sakadu_rows_count(r)).iter().map(|x| CStr::from_ptr(x.path).to_string_lossy().into_owned()).collect();
            sakadu_rows_free(r);
            assert_eq!((at, read.clone()), (0, vec![format!("{path}/a")]));
            let a = c_string(&read[0]);
            sakadu_tree_finish(t, a.as_ptr(), sakadu_tree_read(a.as_ptr()));
            assert_eq!(rows(t, false), [(0, "a".to_string(), 1, 2, 0), (0, "b".to_string(), 2, 0, 0)]);
            let outside = c_string("/nowhere/at/all");
            assert!(sakadu_tree_follow(t, places.as_ptr(), 1, ptr::null(), 0, outside.as_ptr(), &mut at).is_null(), "디스크를 모르면 따라갈 곳이 없다");

            // 칸이 이 폴더를 읽었다 (숨김을 보지 않는 목록): 새 폴더 c가 생기고, 숨긴 .h는 그대로 남는다
            std::fs::create_dir(root.join("c")).unwrap();
            let l = SakaduListing::new(&path, sakadu::listing::list_dir(&path).unwrap(), false);
            assert!(sakadu_tree_observe(t, &l));
            assert!(!sakadu_tree_observe(t, &l), "같으면 바뀐 것이 없다 (숨겨 뺀 폴더도 친다)");
            assert_eq!(rows(t, true).iter().filter(|r| r.2 == 1).map(|r| r.1.as_str()).collect::<Vec<_>>(), [".h", "a", "c"]);

            // 이 Mac: 넘긴 디스크가 그 아래 줄이 된다 (아이콘은 디스크 차례)
            assert!(!sakadu_tree_set_open(t, ptr::null(), ptr::null(), true), "이 Mac 자신은 읽을 것이 없다");
            let (names, disks) = ([c"Macintosh HD".as_ptr()], [c"/".as_ptr()]);
            let n = sakadu_tree_rebuild(t, names.as_ptr(), disks.as_ptr(), 1, places.as_ptr(), 1, false, ptr::null());
            let first = &*sakadu_tree_rows(t);
            assert_eq!((n, first.root, first.icon, first.depth, first.twisty), (4, -1, 0, 1, 1));
            assert_eq!(CStr::from_ptr(first.name).to_str(), Ok("Macintosh HD"));
            assert_eq!(sakadu_tree_root_twisty(t, ptr::null(), false, ptr::null()), 2);
            sakadu_tree_free(t);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn layout_values_come_from_the_shared_code() {
        use sakadu::ui;
        let area = SakaduRect { l: 8.0, t: 52.0, r: 1208.0, b: 792.0 };
        // 칸 배치: 다섯 나누기 모두 공용 계산과 같다. 세 칸은 왼쪽 하나와 오른쪽 위아래 (Windows 꼴)
        for (saved, layout) in ui::Layout::ALL.iter().enumerate() {
            let mut out = [SakaduRect::default(); 4];
            // SAFETY: 값 4개를 쓸 수 있는 곳
            let n = unsafe { sakadu_pane_rects(area, 0.4, 0.6, saved as u8, out.as_mut_ptr(), 4) };
            let want = ui::pane_rects(area.r(), (0.4, 0.6), *layout);
            assert_eq!(n, want.len());
            for (i, r) in want {
                assert_eq!(out[i], r.into(), "나누기 {saved} 칸 {i}");
            }
        }
        let mut three = [SakaduRect::default(); 4];
        // SAFETY: 값 4개를 쓸 수 있는 곳
        unsafe { sakadu_pane_rects(area, 0.5, 0.5, 3, three.as_mut_ptr(), 4) };
        assert!(three[0].b == area.b && three[1].l == three[2].l && three[1].b < three[2].t, "세 칸: 왼쪽 하나, 오른쪽 위아래");
        // SAFETY: 모르는 번호는 한 칸, null이면 칸 수만
        assert_eq!(unsafe { sakadu_pane_rects(area, 0.5, 0.5, 99, ptr::null_mut(), 0) }, 1);
        // 칸 사이 틈
        let (mut v, mut h, mut c) = (SakaduRect::default(), SakaduRect::default(), SakaduRect::default());
        // SAFETY: 값 하나씩을 쓸 수 있는 곳
        let bits = unsafe { sakadu_splitters(area, 0.4, 0.6, 3, &mut v, &mut h, &mut c) };
        let (wv, wh) = ui::splitters(area.r(), (0.4, 0.6), ui::Layout::Three);
        assert_eq!((bits, v, h, c), (7, wv.unwrap().into(), wh.unwrap().into(), ui::split_cross(area.r(), (0.4, 0.6), ui::Layout::Three).unwrap().into()));
        // SAFETY: null을 받는다
        assert_eq!(unsafe { sakadu_splitters(area, 0.4, 0.6, 0, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) }, 0);
        let (mut lo, mut hi) = (0.0, 0.0);
        // SAFETY: 값 하나씩을 쓸 수 있는 곳
        unsafe { sakadu_split_range(&mut lo, &mut hi) };
        assert_eq!((lo, hi), workspaces::SPLIT_RANGE);
        // 칸 안 자리: Windows 짜임
        for w in [900.0, 300.0, 180.0] {
            let pane = SakaduRect { l: 10.0, t: 60.0, r: 10.0 + w, b: 700.0 };
            let g = sakadu_pane_geom(pane);
            let want = ui::geom_with(pane.r(), ui::Chrome::WINDOWS);
            assert_eq!((g.head, g.back, g.fwd, g.up, g.refresh), (want.head.into(), want.back.into(), want.fwd.into(), want.up.into(), want.refresh.into()));
            assert_eq!((g.crumb, g.copy, g.view, g.header, g.list, g.foot, g.status), (want.crumb.into(), want.copy.into(), want.view.into(), want.header.into(), want.list.into(), want.foot.into(), want.status.into()));
            assert_eq!((g.address, g.filter), (ui::addr_rect(&want).into(), ui::filter_chip(&want).into()));
            assert_eq!(sakadu_chip_strip(pane, 28.0), ui::chip_strip(&want, 28.0).into());
        }
        let wide = sakadu_pane_geom(SakaduRect { l: 0.0, t: 0.0, r: 900.0, b: 700.0 });
        assert!(wide.head.b - wide.head.t == ui::HEAD_H && wide.foot.b - wide.foot.t == ui::FOOT_H && wide.back.r - wide.back.l == ui::NAV_W);
        assert!(wide.copy.r > wide.copy.l && wide.refresh.r > wide.refresh.l, "넓은 칸: 경로 복사·새로 고침이 있다");
        let narrow = sakadu_pane_geom(SakaduRect { l: 0.0, t: 0.0, r: 180.0, b: 700.0 });
        assert!(narrow.copy.r == narrow.copy.l && narrow.back.r > narrow.back.l, "좁은 칸: 경로 복사가 먼저 빠지고 뒤로는 남는다");
        // 탭 칩
        let strip = SakaduRect { l: 8.0, t: 8.0, r: 408.0, b: 36.0 };
        let natural = [sakadu_tab_natural_w(40.0, 3), sakadu_tab_natural_w(200.0, 3), sakadu_tab_natural_w(30.0, 3)];
        assert_eq!(natural[0], ui::tab_natural_w(40.0, 3));
        let mut chips = [SakaduRect::default(); 3];
        // SAFETY: 값 3개씩
        let add = unsafe { sakadu_tab_rects(strip, natural.as_ptr(), 3, 1, chips.as_mut_ptr()) };
        let want = ui::tab_rects(strip.r(), &natural, 1);
        assert_eq!(chips.to_vec(), want.iter().map(|r| SakaduRect::from(*r)).collect::<Vec<_>>());
        assert_eq!(add, ui::add_rect(strip.r(), &want).into());
        assert_eq!(sakadu_tab_close_rect(chips[1]), ui::close_rect(want[1]).into());
        // 가려진 탭 표시: 다 보이면 폭 0, 넘치면 그쪽 끝에
        let mut two = [SakaduRect::default(); 2];
        // SAFETY: 값 2개씩
        unsafe { sakadu_tab_rects(strip, [100.0f32; 2].as_ptr(), 2, 0, two.as_mut_ptr()) };
        for back in [true, false] {
            // SAFETY: 값 2개
            assert_eq!(unsafe { sakadu_tab_more(two.as_ptr(), 2, back) }, SakaduRect::default());
        }
        let mut many = [SakaduRect::default(); 12];
        // SAFETY: 값 12개씩
        unsafe { sakadu_tab_rects(strip, [120.0f32; 12].as_ptr(), 12, 6, many.as_mut_ptr()) };
        let more = ui::tab_more(&ui::tab_rects(strip.r(), &[120.0; 12], 6));
        for (back, want) in [(true, more[0]), (false, more[1])] {
            // SAFETY: 값 12개
            assert_eq!(unsafe { sakadu_tab_more(many.as_ptr(), 12, back) }, want.expect("both sides hide tabs").into());
        }
        // SAFETY: null이면 없다
        assert_eq!(unsafe { sakadu_tab_more(ptr::null(), 0, true) }, SakaduRect::default());
        // 돋보기: 넓은 칸은 오른쪽 끝 바로 왼쪽, 좁은 칸은 없다
        let wide_r = SakaduRect { l: 0.0, t: 0.0, r: 900.0, b: 700.0 };
        let wg = ui::geom_with(wide_r.r(), ui::Chrome::WINDOWS);
        let edge = SakaduRect { l: wg.head.r - ui::SP_S, t: wg.head.t + ui::SP_S, r: wg.head.r - ui::SP_S, b: wg.head.b - ui::SP_S };
        let find = sakadu_find_button(wide_r, edge);
        assert!(find.r == edge.l - ui::SP_XS && find.r - find.l == ui::FIND_W);
        let narrow_r = SakaduRect { l: 0.0, t: 0.0, r: 120.0, b: 700.0 };
        let narrow_edge = SakaduRect { l: 120.0 - ui::SP_S, r: 120.0 - ui::SP_S, ..edge };
        assert_eq!(sakadu_find_button(narrow_r, narrow_edge), SakaduRect::default());
        // SAFETY: null이면 탭 없이 새 탭 자리만
        assert_eq!(unsafe { sakadu_tab_rects(strip, ptr::null(), 0, 0, ptr::null_mut()) }, ui::add_rect(strip.r(), &[]).into());
        // 경로 조각: 넓으면 모두, 좁으면 앞을 "…" 하나로
        for w in [600.0, 200.0, 90.0] {
            let area = SakaduRect { l: 120.0, t: 0.0, r: 120.0 + w, b: 28.0 };
            let widths = [60.0, 80.0, 70.0, 90.0, 66.0];
            let (mut out, mut first, mut ellipsis) = ([0.0f32; 12], 0usize, false);
            // SAFETY: widths 5개, out은 6쌍, first·ellipsis는 값 하나씩
            let count = unsafe { sakadu_crumb_layout(widths.as_ptr(), widths.len(), area, out.as_mut_ptr(), 6, &mut first, &mut ellipsis) };
            let want = ui::crumb_layout(&widths, area.r());
            assert_eq!((first, ellipsis), (want.first, want.ellipsis));
            assert_eq!(out[..count * 2].chunks(2).map(|c| (c[0], c[1])).collect::<Vec<_>>(), want.spans);
        }
        // 작업 막대: 넓으면 모두, 좁으면 Windows와 같은 차례로 덜어 낸다
        for right in [1200.0, 400.0, 200.0] {
            let spec = SakaduToolbarSpec { left: 260.0, right, new_folder: true, hidden: true, search: true, ..Default::default() };
            let g = sakadu_toolbar_geom(spec);
            let want = ui::toolbar::toolbar_geom(&ui::toolbar::ToolbarSpec {
                left: 260.0,
                right,
                nav: false,
                up: false,
                refresh: false,
                new_folder: true,
                hidden: true,
                preview: false,
                search: true,
                search_w: 0.0,
            });
            assert_eq!((g.layout, g.tools, g.new_folder, g.hidden, g.search), (want.layout.into(), want.tools.into(), want.new_folder.into(), want.hidden.into(), want.search.into()));
            assert_eq!(g.back.r - g.back.l, 0.0, "뒤로·앞으로는 칸의 경로 줄에 있다");
        }
    }

    /// 디자인 값은 공용 코드 그대로 나온다: 테마 색(기본 파랑·이름 있는 강조 색·맥 강조 색), 크기, 글자 단계, 아이콘
    #[test]
    fn workspace_rail_and_carousel_come_from_the_shared_code() {
        use sakadu::ui::{rail, ws_carousel};
        let bounds = SakaduRect { l: 0.0, t: 0.0, r: 1000.0, b: 700.0 };
        // 띠와 나머지: 네 변 모두 공용 계산 그대로 (번호는 세션 rail의 차례)
        for (i, side) in rail::RailSide::ALL.into_iter().enumerate() {
            let (strip, rest) = (sakadu_rail_strip(bounds, i as u8, false), sakadu_rail_strip(bounds, i as u8, true));
            let side2 = rail::RailSide::ALL.into_iter().nth(i).unwrap();
            assert_eq!((strip, rest), (side.strip(bounds.r()).into(), side2.rest(bounds.r()).into()), "변 {i}");
        }
        assert_eq!(sakadu_rail_strip(bounds, 9, false), sakadu_rail_strip(bounds, 0, false), "모르는 번호는 왼쪽");
        // 레일: 공간 셋이면 셋 다, 띠가 짧으면 지금 공간이 보이는 범위만
        let strip = sakadu_rail_strip(bounds, 0, false);
        for (n, current, h) in [(3, 1, 700.0), (12, 10, 300.0), (1, 0, 80.0)] {
            let strip = SakaduRect { b: h, ..strip };
            let want = rail::rail_geom(strip.r(), rail::RailSide::Left, n, current, false);
            let mut spaces = [SakaduRect::default(); 16];
            let mut out = SakaduRail::default();
            // SAFETY: 값 16개와 하나를 쓸 수 있는 곳
            let shown = unsafe { sakadu_rail_geom(strip, 0, n, current, false, spaces.as_mut_ptr(), 16, &mut out) };
            assert_eq!((shown, out.shown, out.first, out.add, out.has_settings), (want.spaces.len(), want.spaces.len(), want.spaces[0].0, want.add.into(), false));
            for (k, (i, r)) in want.spaces.iter().enumerate() {
                assert_eq!((spaces[k], out.first + k), ((*r).into(), *i));
            }
            assert!(want.spaces.iter().any(|(i, _)| *i == current), "지금 공간은 늘 보인다");
        }
        // SAFETY: null을 받는다
        assert_eq!(unsafe { sakadu_rail_geom(strip, 0, 3, 0, false, ptr::null_mut(), 0, ptr::null_mut()) }, 3);
        // 회전판: 멈춘 것과 미끄러지는 것 모두 공용 계산 그대로
        let area = SakaduRect { l: 0.0, t: 52.0, r: 252.0, b: 52.0 + ws_carousel::CAROUSEL_H };
        for (n, current, shift) in [(1, 0, 0.0), (5, 2, 0.0), (5, 3, 0.6), (2, 1, -0.3)] {
            let want = ws_carousel::carousel_geom(area.r(), n, current, shift, 60.0, 24.0);
            let (mut tiles, mut ids, mut dots) = ([SakaduRect::default(); 16], [0usize; 16], [SakaduRect::default(); 16]);
            let mut out = SakaduCarousel::default();
            // SAFETY: 값 16개씩과 하나를 쓸 수 있는 곳
            unsafe { sakadu_carousel_geom(area, n, current, shift, 60.0, 24.0, tiles.as_mut_ptr(), ids.as_mut_ptr(), 16, dots.as_mut_ptr(), 16, &mut out) };
            assert_eq!((out.tiles, out.dots, out.band, out.name_button, out.has_arrows), (want.tiles.len(), want.dots.len(), want.band.into(), want.name_button.into(), n > 1));
            for (k, (i, r)) in want.tiles.iter().enumerate() {
                assert_eq!((tiles[k], ids[k]), ((*r).into(), *i));
            }
            if shift == 0.0 {
                assert_eq!(want.tiles.last().map(|t| t.0), Some(current), "멈춰 있으면 지금 공간이 맨 끝(가운데, 맨 위에 그린다)");
            }
        }
        assert_eq!((sakadu_carousel_offset(4, 0, 5), sakadu_carousel_offset(1, 0, 2)), (-1, 1));
        let m = sakadu_metrics();
        assert_eq!((m.carousel_h, m.carousel_tile, m.rail_r, m.switch_icon), (ws_carousel::CAROUSEL_H, [40.0, 30.0, 24.0], 10.0, 20.0));
    }

    #[test]
    fn design_values_come_from_the_shared_code() {
        let none = SakaduRgba::default();
        let theme = |dark: bool, key: Option<&str>, sys: SakaduRgba| {
            let k = key.map(c_string);
            let mut t = SakaduTheme::default();
            // SAFETY: 시험에서 만든 유효한 문자열과 자리
            unsafe { sakadu_theme(dark, k.as_ref().map_or(ptr::null(), |k| k.as_ptr()), sys, &mut t) };
            t
        };
        for dark in [false, true] {
            let base = if dark { palette::Theme::DARK } else { palette::Theme::LIGHT };
            let t = theme(dark, None, none);
            assert_eq!((t.window, t.pane, t.text, t.dim, t.faint), (base.window.into(), base.pane.into(), base.text.into(), base.dim.into(), base.faint.into()));
            assert_eq!((t.accent, t.sel, t.sunk), (base.accent.into(), base.sel.into(), palette::sunk(&base).into()), "기본은 파랑");
            // 이름 있는 강조 색: 공용 규칙(resolve)이 강조 색과 선택·옅은 강조를 그 색으로 만든다
            let g = theme(dark, Some("green"), none);
            let mut green = SakaduRgba::default();
            // SAFETY: 시험에서 만든 유효한 문자열과 자리
            assert!(unsafe { sakadu_accent_color(c_string("green").as_ptr(), dark, &mut green) });
            assert_eq!(g.accent, green);
            assert_ne!(g.sel, t.sel);
            assert_eq!((g.window, g.border, g.hover), (t.window, t.border, t.hover), "회색은 강조 색을 품지 않는다");
            // 맥 강조 색: "system"이면 넘긴 색, 없으면 파랑
            let sys = SakaduRgba { r: 0.5, g: 0.2, b: 0.9, a: 1.0 };
            assert_eq!(theme(dark, Some("system"), sys).accent, sys);
            assert_eq!(theme(dark, Some("system"), none).accent, t.accent);
            assert_eq!(theme(dark, Some("없는 색"), sys).accent, t.accent, "모르는 키는 파랑");
        }
        // SAFETY: 시험에서 만든 유효한 문자열
        assert!(!unsafe { sakadu_accent_color(c_string("system").as_ptr(), false, ptr::null_mut()) });
        // 타일 위 그림 색: 진한 파랑 위는 흰색, 아주 밝은 면 위는 검정 쪽
        assert_eq!(sakadu_ink_on(SakaduRgba { r: 0.18, g: 0.44, b: 0.92, a: 1.0 }), SakaduRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
        assert!(sakadu_ink_on(SakaduRgba { r: 0.95, g: 0.95, b: 0.9, a: 1.0 }).r < 0.5);

        let m = sakadu_metrics();
        assert_eq!((m.row_h, m.head_h, m.path_h, m.foot_h, m.nav_w), (sakadu::ui::ROW_H, sakadu::ui::HEAD_H, sakadu::ui::PATH_H, 24.0, 28.0));
        assert_eq!((m.radius, m.r_ctrl, m.r_row, m.workbar_h), (sakadu::ui::RADIUS, palette::R_CTRL, palette::R_ROW, sakadu::ui::WORKBAR_H));
        // 사이드바 짜임 (Windows side_slots와 같은 값): 줄 여백 8, 안내 줄 40, 구분선 줄 8+1+8, 디스크 막대 40×4
        assert_eq!((m.side_row_pad, m.side_hint_h, m.side_divider_h), (8.0, 40.0, 17.0));
        assert_eq!((m.side_gauge_w, m.side_gauge_h, m.side_label_l), (40.0, 4.0, sakadu::ui::SIDE_LABEL_L));
        // 아래 묶음 바닥 붙이기: 짧으면 목록 아래 끝에, 길면 위 묶음 바로 아래(틈만큼)
        assert_eq!(sakadu_side_common_top(100.0, 200.0, 700.0, 8.0), 500.0);
        assert_eq!(sakadu_side_common_top(600.0, 200.0, 700.0, 8.0), 608.0);
        assert_eq!(sakadu_side_common_top(100.0, 200.0, 700.0, 8.0), sakadu::ui::side_common_top(100.0, 200.0, 700.0, 8.0));

        let style = |i: u32| {
            let mut s = SakaduTypeStyle::default();
            // SAFETY: 시험에서 만든 자리
            unsafe { sakadu_type_style(i, &mut s) }.then_some(s)
        };
        let title = sakadu::typo::style::TITLE;
        assert_eq!(style(0), Some(SakaduTypeStyle { size: title.size, weight: u32::from(title.weight), tnum: false, align: 0 }), "제목");
        assert!(title.size > sakadu::typo::style::NORMAL.size, "제목은 본문보다 크다");
        let label = sakadu::typo::style::LABEL;
        assert_eq!(style(6).map(|s| (s.size, s.weight)), Some((label.size, 600)), "구역 이름");
        assert_eq!(style(3).map(|s| s.tnum), Some(true), "날짜 열은 고정폭 숫자");
        assert_eq!(style(7), None);

        // 아이콘: 표의 모든 아이콘이 이름으로 나오고, 경로마다 옮기기로 시작한다. 판 밖으로 나가지 않는다
        assert_eq!(sakadu_icon_count(), sakadu::icons::ICONS.len());
        for i in 0..sakadu_icon_count() {
            let name = sakadu_icon_name(i);
            // SAFETY: 연결부가 돌려준 이름과 아이콘 (앱이 끝날 때까지 유효)
            let icon = unsafe { sakadu_icon(name).as_ref() }.expect("이름으로 찾는다");
            assert!(icon.count > 0 && icon.view == 16.0);
            // SAFETY: 위와 같다
            let paths = unsafe { std::slice::from_raw_parts(icon.paths, icon.count) };
            for p in paths {
                let segs = unsafe { std::slice::from_raw_parts(p.segs, p.count) };
                assert_eq!(segs.first().map(|s| s.kind), Some(0), "{}", unsafe { CStr::from_ptr(name) }.to_string_lossy());
                assert!(p.paint <= 2 && segs.iter().all(|s| s.pts.iter().all(|v| (-0.01..=16.01).contains(v))));
            }
        }
        // SAFETY: 시험에서 만든 유효한 문자열
        assert!(!unsafe { sakadu_icon(c_string("ws-day").as_ptr()) }.is_null());
        assert!(unsafe { sakadu_icon(c_string("없는 그림").as_ptr()) }.is_null() && unsafe { sakadu_icon(ptr::null()) }.is_null());
        assert!(sakadu_icon_name(sakadu_icon_count()).is_null());
        assert_eq!((sakadu_icon_stroke(16.0), sakadu_icon_stroke(8.0)), (1.5, 1.0));
    }

    #[test]
    fn command_menu_matching() {
        let s = |name: &str, typed: &str| {
            let (n, t) = (c_string(name), c_string(typed));
            // SAFETY: 시험에서 만든 유효한 문자열
            unsafe { sakadu_cmd_score(n.as_ptr(), t.as_ptr()) }
        };
        assert_eq!((s("화면 나누기", "ㅎㅁ"), s("화면 나누기", "화면"), s("화면 나누기", "나누"), s("화면 나누기", "찾기"), s("화면 나누기", "")), (2, 0, 1, -1, 0));
        let span = |name: &str, typed: &str| {
            let (n, t) = (c_string(name), c_string(typed));
            let (mut at, mut len) = (0u32, 0u32);
            // SAFETY: 시험에서 만든 유효한 문자열과 포인터
            unsafe { sakadu_cmd_match(n.as_ptr(), t.as_ptr(), &mut at, &mut len) }.then_some((at, len))
        };
        // 번호는 UTF-16 단위다 (😀은 두 칸)
        assert_eq!((span("😀 화면 나누기", "나누"), span("화면 나누기", "ㅎㅁ"), span("화면", "찾기"), span("화면", "")), (Some((6, 2)), Some((0, 2)), None, None));
        let path = |t: &str| {
            let t = c_string(t);
            // SAFETY: 위와 같다
            unsafe { sakadu_cmd_looks_like_path(t.as_ptr()) }
        };
        assert!(path("/usr") && path(" ~/문서") && path("smb://nas/share") && !path("문서") && !path(""));
        // SAFETY: null은 맞지 않는 것으로 친다
        assert!(unsafe { sakadu_cmd_score(ptr::null(), ptr::null()) } == -1 && !unsafe { sakadu_cmd_looks_like_path(ptr::null()) });
    }

    /// 시작 화면: 공용 자리 계산 그대로 (고정한 폴더 카드, 최근 위치, 위치 칸), 글자 줄, 화살표 이웃, 디스크 막대
    #[test]
    fn start_screen_comes_from_the_shared_layout() {
        let (work, work_p) = (c"업무", c"/w/업무");
        let (photo, photo_p) = (c"사진", c"/w/사진");
        let (down, home) = (c"/w/다운로드", c"홈");
        let pins = [SakaduPlace { name: work.as_ptr(), path: work_p.as_ptr(), is_dir: true }];
        let favs = [SakaduPlace { name: photo.as_ptr(), path: photo_p.as_ptr(), is_dir: true }];
        let recent = [work_p.as_ptr(), down.as_ptr()];
        let drives = [SakaduStartDrive { name: home.as_ptr(), free: 1, total: 4 }];
        let area = SakaduRect { l: 0.0, t: 0.0, r: 700.0, b: 600.0 };
        // SAFETY: 모두 위에 둔 값들이다
        unsafe {
            let s = sakadu_start_layout(area, std::ptr::null(), 0.0, pins.as_ptr(), 1, favs.as_ptr(), 1, recent.as_ptr(), 2, drives.as_ptr(), 1, std::ptr::null(), 0);
            let n = sakadu_start_count(s);
            let mut items = Vec::new();
            for i in 0..n {
                let mut it = std::mem::zeroed::<SakaduStartItem>();
                assert!(sakadu_start_item(s, i, &mut it));
                items.push((it.kind, CStr::from_ptr(it.name).to_str().unwrap().to_string(), CStr::from_ptr(it.path).to_str().unwrap().to_string(), it.rect));
            }
            let kinds: Vec<(u32, &str, &str)> = items.iter().map(|(k, n, p, _)| (*k, n.as_str(), p.as_str())).collect();
            // 고정한 폴더는 최근 위치에 또 보이지 않는다
            assert_eq!(kinds, [(0, "업무", "/w/업무"), (0, "사진", "/w/사진"), (1, "다운로드", "/w/다운로드"), (3, "홈", "")]);
            let mut t = std::mem::zeroed::<SakaduStartText>();
            let heads: Vec<String> = (0..).map_while(|i| sakadu_start_text(s, 0, i, &mut t).then(|| CStr::from_ptr(t.text).to_str().unwrap().to_string())).collect();
            assert_eq!(heads, ["이 공간에 고정", "최근 위치", "위치"]);
            let mut title = SakaduRect::default();
            let h = sakadu_start_frame(s, &mut title);
            assert!(h > 0.0 && title.b > title.t);
            // 화살표: 첫 카드에서 →는 옆 카드, ↓는 아래 줄, End는 마지막
            let rects: Vec<SakaduRect> = items.iter().map(|it| it.3).collect();
            assert_eq!(sakadu_start_neighbor(rects.as_ptr(), n, 0, 1), 1);
            assert_eq!(sakadu_start_neighbor(rects.as_ptr(), n, 0, 3), 2);
            assert_eq!(sakadu_start_neighbor(rects.as_ptr(), n, 0, 5), n - 1);
            sakadu_start_free(s);
            // 거르기와 안내 (아래쪽 줄이 있는 짜임의 말)
            let f = c"없는 이름";
            let s = sakadu_start_layout(area, f.as_ptr(), 0.0, pins.as_ptr(), 1, favs.as_ptr(), 1, recent.as_ptr(), 2, drives.as_ptr(), 1, std::ptr::null(), 0);
            assert_eq!(sakadu_start_count(s), 0);
            assert!(sakadu_start_text(s, 1, 0, &mut t));
            sakadu_start_free(s);
            let s = sakadu_start_layout(area, std::ptr::null(), 0.0, std::ptr::null(), 0, std::ptr::null(), 0, std::ptr::null(), 0, std::ptr::null(), 0, std::ptr::null(), 0);
            assert!(sakadu_start_text(s, 1, 0, &mut t));
            assert_eq!(CStr::from_ptr(t.text).to_str().unwrap(), "끌어 놓거나 우클릭해서 고정한 폴더가 여기에 보여요");
            sakadu_start_free(s);
            // 기능 카드: 맨 위에 보이지만 차례는 맨 뒤 (첫 화살표는 늘 가던 곳에). 모르는 번호는 뺀다
            let tips = [1u32, 99, 4];
            let s = sakadu_start_layout(area, std::ptr::null(), 0.0, pins.as_ptr(), 1, favs.as_ptr(), 1, recent.as_ptr(), 2, drives.as_ptr(), 1, tips.as_ptr(), 3);
            assert_eq!(sakadu_start_count(s), n + 2);
            let mut it = std::mem::zeroed::<SakaduStartItem>();
            assert!(sakadu_start_item(s, n + 1, &mut it));
            assert_eq!((it.kind, it.drive, CStr::from_ptr(it.name).to_str().unwrap()), (4, 4, "파일을 맨 위에 두기"));
            let mut title = SakaduRect::default();
            sakadu_start_frame(s, &mut title);
            assert!(it.rect.b < title.t);
            assert!(sakadu_start_text(s, 0, 0, &mut t));
            assert_eq!(CStr::from_ptr(t.text).to_str().unwrap(), "이런 것도 돼요");
            // 카드 안의 자리와 그림
            let p = sakadu_tip_parts(it.rect);
            assert!(p.art.b < p.title.t && p.go.b < it.rect.b);
            let mut line = 0.0f32;
            let art = sakadu_tip_art(4, 1, &mut line).as_ref().unwrap();
            assert!(art.count > 0 && art.view > line && line > 0.0);
            assert!(sakadu_tip_art(4, 2, std::ptr::null_mut()).is_null() && sakadu_tip_art(6, 0, std::ptr::null_mut()).is_null());
            sakadu_start_free(s);
        }
        assert_eq!(sakadu_drive_used(1, 4), 0.75);
        assert_eq!(sakadu_drive_used(0, 0), -1.0);
    }

    #[test]
    fn preview_card_rules() {
        let kind = |e: &str| {
            let e = c_string(e);
            // SAFETY: 시험에서 만든 유효한 문자열
            unsafe { sakadu_card_kind(e.as_ptr()) }
        };
        assert_eq!((kind("JPG"), kind("heic"), kind("md"), kind("zip"), kind("")), (1, 1, 2, 0, 0));
        // 두 칸 좌우: 지금 칸(0)이 아닌 오른쪽 칸의 오른쪽 아래에
        let two = [0.0f32, 0.0, 500.0, 600.0, 500.0, 0.0, 1000.0, 600.0];
        let mut out = [0.0f32; 4];
        // SAFETY: 값 8개와 쓸 곳 4개
        let host = unsafe { sakadu_card_place(two.as_ptr(), 2, 0, false, out.as_mut_ptr()) };
        assert_eq!(host, 1);
        assert_eq!((out[2], out[3]), (1000.0 - 24.0, 600.0 - 24.0));
        assert!(out[0] >= 500.0 && out[2] - out[0] == 288.0 && out[3] - out[1] == 240.0, "{out:?}");
        // 칸 하나: 넓으면 그 칸에, 좁으면 놓지 않는다
        let wide = [0.0f32, 0.0, 900.0, 600.0];
        let narrow = [0.0f32, 0.0, 400.0, 600.0];
        // SAFETY: 위와 같다
        unsafe {
            assert_eq!(sakadu_card_place(wide.as_ptr(), 1, 0, false, out.as_mut_ptr()), 0);
            // 크게 보기: 놓인 칸을 채운다 (다른 칸이면 가장자리 24만 남기고, 지금 칸이면 이름 자리 200도 남긴다)
            assert_eq!(sakadu_card_place(two.as_ptr(), 2, 0, true, out.as_mut_ptr()), 1);
            assert_eq!(out, [524.0, 24.0, 976.0, 576.0]);
            assert_eq!(sakadu_card_place(wide.as_ptr(), 1, 0, true, out.as_mut_ptr()), 0);
            assert_eq!(out, [224.0, 24.0, 876.0, 576.0]);
            assert_eq!(sakadu_card_place(narrow.as_ptr(), 1, 0, false, out.as_mut_ptr()), -1);
            assert_eq!(sakadu_card_place(ptr::null(), 1, 0, false, out.as_mut_ptr()), -1);
        }
    }

    /// 확장자별 메뉴 줄 (#179): 두고 빼기, 고른 파일 모두에 둔 앱, 옮기기·빼기가 menus.txt에 적힌다
    #[test]
    fn menu_apps_come_through() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-menus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = c_string(dir.to_str().unwrap());
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        let text = |s: *mut c_char| -> String {
            // SAFETY: 연결부가 돌려준 글자
            let t = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_string();
            unsafe { sakadu_string_free(s) };
            t
        };
        // SAFETY: 시험에서 만든 유효한 값들
        unsafe {
            sakadu_config_dir_testing(config.as_ptr());
            let (psd, txt) = (c_string("psd"), c_string("txt"));
            let (ps, ps_id, code, code_id) = (c_string("Photoshop"), c_string("com.adobe.Photoshop"), c_string("Code"), c_string("com.microsoft.VSCode"));
            assert_eq!(text(sakadu_menus_list()), "");
            assert_eq!(sakadu_menus_toggle(psd.as_ptr(), ps.as_ptr(), ps_id.as_ptr(), ptr::null_mut()), 1);
            assert_eq!(sakadu_menus_toggle(txt.as_ptr(), code.as_ptr(), code_id.as_ptr(), ptr::null_mut()), 1);
            assert_eq!(sakadu_menus_toggle(psd.as_ptr(), code.as_ptr(), code_id.as_ptr(), ptr::null_mut()), 1);
            assert_eq!(text(sakadu_menus_list()), "psd\tPhotoshop\tcom.adobe.Photoshop\ntxt\tCode\tcom.microsoft.VSCode\npsd\tCode\tcom.microsoft.VSCode\n");
            let files = [c_string("/a/그림.PSD"), c_string("/a/메모.txt")];
            let ptrs: Vec<*const c_char> = files.iter().map(|c| c.as_ptr()).collect();
            assert_eq!(text(sakadu_menus_for_files(ptrs.as_ptr(), 1)), "psd\tPhotoshop\tcom.adobe.Photoshop\npsd\tCode\tcom.microsoft.VSCode\n");
            assert_eq!(text(sakadu_menus_for_files(ptrs.as_ptr(), 2)), "psd\tCode\tcom.microsoft.VSCode\n", "an app set for every kind");
            assert_eq!(text(sakadu_menus_ext_of(ptrs[0])), "psd");
            assert!(sakadu_menus_ext_of(c_string("/a/README").as_ptr()).is_null());
            assert!(sakadu_menus_move(2, true, ptr::null_mut()) && !sakadu_menus_move(0, true, ptr::null_mut()));
            assert!(sakadu_menus_remove(0, ptr::null_mut()) && !sakadu_menus_remove(9, ptr::null_mut()));
            assert_eq!(text(sakadu_menus_list()), "psd\tCode\tcom.microsoft.VSCode\ntxt\tCode\tcom.microsoft.VSCode\n");
            assert_eq!(sakadu_menus_toggle(psd.as_ptr(), code.as_ptr(), code_id.as_ptr(), ptr::null_mut()), 0, "a second toggle takes it away");
            assert_eq!(sakadu_menus_toggle(c_string("").as_ptr(), code.as_ptr(), code_id.as_ptr(), ptr::null_mut()), -2);
            let saved = std::fs::read_to_string(dir.join("menus.txt")).unwrap();
            assert_eq!(saved, "sakadu-menus 1\nopen\ttxt\tCode\tcom.microsoft.VSCode\n");
            sakadu_config_dir_testing(ptr::null());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 탭 여러 개 고르기 규칙을 그대로 넘긴다 (#159)
    #[test]
    fn tab_picking_comes_through() {
        // SAFETY: 시험에서 만든 유효한 값들
        unsafe {
            let mut out = [0usize; 5];
            // 탭 5개, 지금 탭 1번: ⌘로 3번을 넣고, ⇧로 1~3번
            let k = sakadu_tab_pick_click(5, 1, [1usize].as_ptr(), 1, 3, true, false, out.as_mut_ptr());
            assert_eq!(&out[..k], &[1, 3]);
            let k = sakadu_tab_pick_click(5, 1, [1usize, 4].as_ptr(), 2, 3, false, true, out.as_mut_ptr());
            assert_eq!(&out[..k], &[1, 2, 3]);
            assert_eq!(sakadu_tab_pick_click(5, 1, ptr::null(), 0, 4, true, false, out.as_mut_ptr()), 2);
            assert_eq!(sakadu_tab_active_after_close(5, 1, [1usize, 2, 3].as_ptr(), 3), 1);
            assert_eq!(sakadu_tab_active_after_close(3, 0, [0usize, 1, 2].as_ptr(), 3), -1);
            assert_eq!(sakadu_tab_moved_order(5, [1usize, 3].as_ptr(), 2, 5, out.as_mut_ptr()), 5);
            assert_eq!(out, [0, 2, 4, 1, 3]);
        }
    }

    /// 탭 줄의 빈자리 계산을 그대로 넘긴다
    #[test]
    fn the_strip_plan_comes_through() {
        let sizes = [100.0f32, 100.0, 100.0];
        let mut targets = [0.0f32; 3];
        let mut end = 0.0f32;
        // SAFETY: 값 3개와 쓸 곳 3개, 1개
        unsafe {
            // 끌지 않을 때: 제자리
            assert_eq!(sakadu_strip_plan(sizes.as_ptr(), 3, 0.0, 0.0, -1, false, 0.0, 0.0, targets.as_mut_ptr(), &mut end), 3);
            assert_eq!((targets, end), ([0.0, 100.0, 200.0], 300.0));
            // 첫 탭을 끌어 맨 뒤 위에: 나머지가 당겨지고 맨 뒤가 빈다
            assert_eq!(sakadu_strip_plan(sizes.as_ptr(), 3, 0.0, 0.0, 0, true, 250.0, 100.0, targets.as_mut_ptr(), &mut end), 3);
            assert!(targets[0].is_nan());
            assert_eq!((targets[1], targets[2], end), (0.0, 100.0, 300.0));
            // 다른 줄에서 온 탭을 가운데에: 그 자리가 빈다
            assert_eq!(sakadu_strip_plan(sizes.as_ptr(), 3, 0.0, 0.0, -1, true, 140.0, 80.0, targets.as_mut_ptr(), &mut end), 1);
            assert_eq!((targets, end), ([0.0, 180.0, 280.0], 380.0));
            assert_eq!(sakadu_strip_plan(ptr::null(), 3, 0.0, 0.0, -1, false, 0.0, 0.0, targets.as_mut_ptr(), &mut end), 3);
        }
    }

    /// 설정 폴더를 바꾸거나 읽는 시험은 하나씩 돈다 (설정 폴더는 프로세스에 하나다)
    static CONFIG: Mutex<()> = Mutex::new(());

    #[test]
    fn file_operations_update_link_members_and_notify_on_undo() {
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-link-desk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for member in ["first", "second"] {
            std::fs::create_dir_all(dir.join(member)).unwrap();
        }
        let dir = dir.canonicalize().unwrap();
        let path = |name: &str| c_string(dir.join(name).to_str().unwrap());
        let root = c_string(dir.to_str().unwrap());
        let (first, second, renamed) = (path("first"), path("second"), path("renamed"));
        let id = sakadu::fileops::inode(first.to_str().unwrap()).unwrap();
        // SAFETY: 시험용 폴더의 유효한 경로와 창구만 쓰고 결과는 읽은 뒤 한 번씩 푼다.
        unsafe {
            sakadu_config_dir_testing(root.as_ptr());
            let folder = links::sakadu_link_create(c"demo".as_ptr(), root.as_ptr(), [first.as_ptr(), second.as_ptr()].as_ptr(), 2, false, ptr::null_mut());
            assert!(!folder.is_null());
            sakadu_string_free(folder);
            let desk = sakadu_desk_new();
            let changed = sakadu_desk_rename(desk, root.as_ptr(), c"first".as_ptr(), c"renamed".as_ptr(), id, false);
            assert!(sakadu_outcome_links_changed(changed) && !sakadu_outcome_failed(changed));
            sakadu_outcome_free(changed);
            let list = links::sakadu_links(renamed.as_ptr());
            assert_eq!(links::sakadu_links_count(list), 1);
            links::sakadu_links_free(list);
            let undone = sakadu_desk_undo(desk);
            assert!(sakadu_outcome_links_changed(undone) && !sakadu_outcome_failed(undone));
            sakadu_outcome_free(undone);
            let list = links::sakadu_links(first.as_ptr());
            assert_eq!(links::sakadu_links_count(list), 1);
            links::sakadu_links_free(list);
            sakadu_desk_free(desk);
            sakadu_config_dir_testing(ptr::null());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 기본 보기 (#177): 없을 때의 값, 바꾸면 Windows와 같은 줄로 남고, '모든 칸에 적용'은 모든 공간의 칸만 바꾼다
    #[test]
    fn the_default_view_is_saved_and_applied_to_every_pane() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-defview-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dir_c = c_string(dir.to_str().unwrap());
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        let read = |w: *const SakaduWorkspaces| {
            let (mut key, mut desc, mut view) = (9u8, true, 9u8);
            // SAFETY: 시험에서 만든 목록과 쓸 자리
            unsafe { sakadu_workspaces_default_view(w, &mut key, &mut desc, &mut view) };
            (key, desc, view)
        };
        let pane = |w: *const SakaduWorkspaces, i: usize, p: usize| {
            let (mut active, mut key, mut desc, mut view) = (0, 0u8, false, 0u8);
            // SAFETY: 시험에서 만든 목록과 쓸 자리
            unsafe {
                let r = sakadu_workspace_pane(w, i, p, &mut active, &mut key, &mut desc, &mut view);
                let n = sakadu_rows_count(r);
                sakadu_rows_free(r);
                (n, active, key, desc, view)
            }
        };
        // SAFETY: 시험에서 만든 유효한 값들
        unsafe {
            sakadu_config_dir_testing(dir_c.as_ptr());
            let w = sakadu_workspaces_load();
            assert_eq!(read(w), (0, false, 0), "처음엔 이름 오름차순·자세히");
            sakadu_workspaces_default_view(ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            // 두 공간: 첫 공간은 칸 둘(탭 둘·하나), 둘째 공간은 칸 하나
            let (a, b, c) = (c_string("/tmp/가"), c_string("/tmp/나"), c_string("/tmp/다"));
            let s = sakadu_screen_new(1, 0, false);
            sakadu_screen_pane(s, [a.as_ptr(), b.as_ptr()].as_ptr(), 2, 1, 1, true, 5);
            sakadu_screen_pane(s, [c.as_ptr()].as_ptr(), 1, 0, 3, false, 2);
            sakadu_workspaces_follow(w, s);
            sakadu_screen_free(s);
            assert_eq!(sakadu_workspaces_add(w, c"둘째".as_ptr()), 1);
            let s = sakadu_screen_new(0, 0, false);
            sakadu_screen_pane(s, [a.as_ptr()].as_ptr(), 1, 0, 0, false, 0);
            sakadu_workspaces_follow(w, s);
            sakadu_screen_free(s);
            // 크기 내림차순, 종류로 분류 (위 네 비트 3), 트리
            let code = 2 | 3 << 4;
            assert!(sakadu_workspaces_set_default_view(w, code, true, 6) && !sakadu_workspaces_set_default_view(w, code, true, 6));
            assert_eq!(read(w), (code, true, 6));
            assert!(!sakadu_workspaces_set_default_view(ptr::null_mut(), 0, false, 0));
            // 모르는 보기 번호는 자세히로 읽는다 (파일을 다시 읽은 것과 같다)
            assert!(sakadu_workspaces_set_default_view(w, code, true, 99) && read(w) == (code, true, 0));
            assert!(sakadu_workspaces_set_default_view(w, code, true, 6));
            assert_eq!(sakadu_workspaces_apply_view(w, code, true, 6), 3, "모든 공간의 칸 셋");
            assert_eq!(sakadu_workspaces_apply_view(w, code, true, 6), 0, "이미 같으면 바뀐 칸이 없다");
            assert_eq!(sakadu_workspaces_apply_view(ptr::null_mut(), code, true, 6), 0);
            assert_eq!(pane(w, 0, 0), (2, 1, code, true, 6), "탭과 지금 탭은 그대로");
            assert_eq!(pane(w, 0, 1), (1, 0, code, true, 6));
            assert_eq!(pane(w, 1, 0), (1, 0, code, true, 6));
            let mut error = ptr::null_mut();
            assert!(sakadu_workspaces_save(w, &mut error) && error.is_null());
            sakadu_workspaces_free(w);
            let text = std::fs::read_to_string(dir.join("session.txt")).unwrap();
            assert!(text.contains(&format!("defsort={code},1\n")) && text.contains("defview=6\n"), "Windows와 같은 줄: {text}");
            let w = sakadu_workspaces_load();
            assert_eq!(read(w), (code, true, 6), "기본 보기는 세션 파일에 남는다");
            assert_eq!((pane(w, 0, 1), pane(w, 1, 0)), ((1, 0, code, true, 6), (1, 0, code, true, 6)), "칸에 건 보기도 남는다");
            sakadu_workspaces_free(w);
            sakadu_config_dir_testing(ptr::null());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 새로 설치한 맥(세션 파일 없음)은 2026-12-23에 정한 기본값으로 열고, 저장해도 그대로 남는다. 이미 쓰던 파일의 값은 바꾸지 않는다
    #[test]
    fn a_new_install_opens_with_the_mac_defaults_and_old_files_keep_theirs() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-first-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dir_c = c_string(dir.to_str().unwrap());
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        let settings = |w: *const SakaduWorkspaces| {
            // SAFETY: 시험에서 만든 목록
            unsafe {
                let place = sakadu_workspaces_new_tab(w);
                let new_tab = CStr::from_ptr(place).to_str().unwrap().to_string();
                sakadu_string_free(place);
                // 새 탭에서 열기, 열린 탭으로, Global 먼저, 미리 보기 카드, 최근 위치, 트리 펼치기 / Workspace 표시 (0 아이콘 나열, 1 목록, 2 회전판)
                (new_tab, [0, 1, 2, 3, 4, 5].map(|k| sakadu_workspaces_side(w, k)), sakadu_workspaces_look(w, 2))
            }
        };
        let mac = ("::start".to_string(), [true, true, true, true, true, false], 2);
        // SAFETY: 시험에서 만든 유효한 값들
        unsafe {
            sakadu_config_dir_testing(dir_c.as_ptr());
            let w = sakadu_workspaces_load();
            assert_eq!(settings(w), mac);
            let s = sakadu_screen_new(0, 0, false);
            sakadu_screen_pane(s, [c"/tmp".as_ptr()].as_ptr(), 1, 0, 0, false, 0);
            sakadu_workspaces_follow(w, s);
            sakadu_screen_free(s);
            assert_eq!(settings(w), mac, "화면을 적은 뒤에도 그대로");
            let mut error = ptr::null_mut();
            assert!(sakadu_workspaces_save(w, &mut error) && error.is_null());
            sakadu_workspaces_free(w);
            let w = sakadu_workspaces_load();
            assert_eq!(settings(w), mac, "저장하고 다시 켜도 그대로");
            sakadu_workspaces_free(w);

            // 이미 쓰던 사람: 적힌 값 그대로, 줄이 빠진 예전 파일도 예전 기본값 그대로 연다
            let old = ("::start".to_string(), [true, true, false, true, true, true], 0);
            for text in ["sakadu-session 1\nlayout=0\nspaces=rail\nsidefirst=pins\ntreefollow=1\n", "sakadu-session 1\nlayout=0\n"] {
                std::fs::write(dir.join("session.txt"), text).unwrap();
                let w = sakadu_workspaces_load();
                assert_eq!(settings(w), old, "{text}");
                sakadu_workspaces_free(w);
            }
            sakadu_config_dir_testing(ptr::null());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 화면을 적어 저장하고 다시 읽으면 같다. 설정 폴더는 임시 폴더로 돌린다 (사용자의 파일을 건드리지 않는다)
    #[test]
    fn the_screen_is_saved_and_read_back() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dir_c = c_string(dir.to_str().unwrap());
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: 시험에서 만든 유효한 값들
        unsafe {
            sakadu_config_dir_testing(dir_c.as_ptr());
            let w = sakadu_workspaces_load();
            assert_eq!((sakadu_workspaces_count(w), sakadu_workspaces_current(w)), (0, -1));
            let s = sakadu_screen_new(1, 1, true);
            let (a, b, c) = (c_string("/tmp/가"), c_string("/tmp/나"), c_string("/tmp/다"));
            let left = [a.as_ptr(), b.as_ptr()];
            sakadu_screen_pane(s, left.as_ptr(), 2, 1, 1, true, 5);
            let right = [c.as_ptr()];
            sakadu_screen_pane(s, right.as_ptr(), 1, 0, 3, false, 2);
            // 열 너비: 둘째 칸만 넘긴다 (첫 칸은 기본값 그대로라 '고친 적 없음')
            sakadu_screen_cols(s, 150.0, 200.0, 90.0);
            sakadu_workspaces_follow(w, s);
            sakadu_screen_free(s);
            let mut cols = [0f32; 3];
            assert!(!sakadu_workspace_pane_cols(w, 0, 0, cols.as_mut_ptr()) && !sakadu_workspace_pane_cols(w, 0, 9, cols.as_mut_ptr()));
            assert!(sakadu_workspace_pane_cols(w, 0, 1, cols.as_mut_ptr()) && cols == [150.0, 200.0, 90.0]);
            assert_eq!(CStr::from_ptr(sakadu_workspace_name(w, 0)).to_str().unwrap(), "기본");
            // 최근 위치: 세션 파일이 없어도 적히고, 같은 폴더는 한 번만, 최근 것이 앞
            let recent = |w: *const SakaduWorkspaces| {
                let r = sakadu_workspaces_recent(w);
                let v: Vec<String> = std::slice::from_raw_parts(sakadu_rows_items(r), sakadu_rows_count(r)).iter().map(|t| CStr::from_ptr(t.path).to_str().unwrap().to_string()).collect();
                sakadu_rows_free(r);
                v
            };
            assert!(recent(w).is_empty());
            assert!(sakadu_workspaces_note_recent(w, a.as_ptr()) && sakadu_workspaces_note_recent(w, b.as_ptr()) && sakadu_workspaces_note_recent(w, c.as_ptr()));
            assert!(!sakadu_workspaces_note_recent(w, c.as_ptr()) && sakadu_workspaces_note_recent(w, a.as_ptr()));
            assert_eq!(recent(w), ["/tmp/가", "/tmp/다", "/tmp/나"]);
            sakadu_workspaces_forget_recent(w, c.as_ptr());
            assert_eq!(recent(w), ["/tmp/가", "/tmp/나"]);
            // 최근 위치 비우기: 지운 수를 돌려주고, 다시 적은 것은 남는다 (아래에서 세션 파일에 남는지 본다)
            assert_eq!((sakadu_workspaces_clear_recent(w), sakadu_workspaces_clear_recent(w), sakadu_workspaces_clear_recent(ptr::null_mut())), (2, 0, 0));
            assert!(recent(w).is_empty());
            assert!(sakadu_workspaces_note_recent(w, b.as_ptr()) && sakadu_workspaces_note_recent(w, a.as_ptr()));
            // 사이드바 설정: 세션 파일이 없을 때의 기본값, 바꾸면 세션 파일에 적힌다
            let side = |w: *const SakaduWorkspaces| [sakadu_workspaces_side(w, 0), sakadu_workspaces_side(w, 1), sakadu_workspaces_side(w, 2), sakadu_workspaces_side(w, 99)];
            assert_eq!(side(w), [true, true, true, false]);
            // 테마와 날짜 꼴: 기본값은 0, 바꾸면 세션 파일에 Windows와 같은 말로 적힌다
            assert_eq!((sakadu_workspaces_look(w, 0), sakadu_workspaces_look(w, 1), sakadu_workspaces_look(w, 9)), (0, 0, 0));
            assert!(sakadu_workspaces_set_look(w, 0, 2) && !sakadu_workspaces_set_look(w, 0, 2) && sakadu_workspaces_set_look(w, 1, 1));
            assert!(!sakadu_workspaces_set_look(w, 0, 3) && !sakadu_workspaces_set_look(w, 9, 0), "모르는 번호는 받지 않는다");
            // 설정의 강조 색: 세션 파일이 없으면 기본 파랑
            let accent = sakadu_workspaces_accent(w);
            assert_eq!(CStr::from_ptr(accent).to_str(), Ok("blue"));
            sakadu_string_free(accent);
            // 설정의 글꼴: 세션 파일이 없으면 빈 글자(기본), 바꾸면 적히고, 줄을 깨는 이름은 받지 않는다
            let font = |w: *const SakaduWorkspaces| {
                let s = sakadu_workspaces_font(w);
                let v = CStr::from_ptr(s).to_str().unwrap().to_string();
                sakadu_string_free(s);
                v
            };
            assert_eq!(font(w), "");
            assert!(sakadu_workspaces_set_font(w, c"Apple SD Gothic Neo".as_ptr()) && !sakadu_workspaces_set_font(w, c" Apple SD Gothic Neo ".as_ptr()));
            assert_eq!(font(w), "Apple SD Gothic Neo");
            assert!(!sakadu_workspaces_set_font(w, c"Bad\nzoom=200".as_ptr()) && !sakadu_workspaces_set_font(w, std::ptr::null()));
            assert!(sakadu_workspaces_set_font(w, c"".as_ptr()) && font(w).is_empty());
            // 늘 보일 곳: 세션 파일이 없으면 비어 있다
            let places = sakadu_workspaces_places(w);
            assert_eq!(CStr::from_ptr(places).to_str(), Ok(""));
            sakadu_string_free(places);
            assert!(sakadu_workspaces_set_side(w, 0, false) && !sakadu_workspaces_set_side(w, 0, false) && sakadu_workspaces_set_side(w, 2, false) && !sakadu_workspaces_set_side(w, 99, true));
            assert!(sakadu_workspaces_set_new_tab(w, c"::same".as_ptr()));
            assert!(!sakadu_workspaces_set_new_tab(w, c"/bad\nside=none".as_ptr()));
            assert!(sakadu_workspaces_set_side(w, 5, true));
            // Link 함께 보기 (#168): 세션 파일이 없으면 켜져 있고, 끄면 Windows와 같은 linkzones=0으로 적힌다
            assert!(sakadu_workspaces_side(w, 6));
            assert!(sakadu_workspaces_set_side(w, 6, false) && !sakadu_workspaces_set_side(w, 6, false));
            // 좁은 칸: 세션 파일이 없으면 옆으로 밀어 보기(Windows의 기본), 끄면 widecols=0 (열 숨기기)
            assert!(sakadu_workspaces_side(w, 7));
            assert!(sakadu_workspaces_set_side(w, 7, false) && !sakadu_workspaces_set_side(w, 7, false));
            // 사이드바의 Link 구역: 처음엔 펼쳐져 있고, 접으면 Windows와 같은 fold=links
            assert!(!sakadu_workspaces_side(w, 8) && !sakadu_workspaces_set_side(w, 8, false));
            assert!(sakadu_workspaces_set_side(w, 8, true) && !sakadu_workspaces_set_side(w, 8, true));
            // 기능 카드: 처음엔 모두 권하고, 써 본 것은 한 번 적히면 빠진다. 끄면 없다 (tips=0)
            let tips = |w: *const SakaduWorkspaces| {
                let mut out = [0u32; 8];
                let n = sakadu_workspaces_tips(w, out.as_mut_ptr(), out.len());
                out[..n].to_vec()
            };
            assert_eq!(tips(w), [0, 1, 2, 3, 4, 5]);
            assert!(sakadu_workspaces_tip_tried(w, 1) && !sakadu_workspaces_tip_tried(w, 1) && !sakadu_workspaces_tip_tried(w, 99));
            // 이미 쓰고 있는 것(여기서는 나눈 칸)도 켤 때 빠진다. 한 번만 적는다
            assert!(sakadu_workspaces_tips_infer(w) && !sakadu_workspaces_tips_infer(w));
            assert_eq!(tips(w), [2, 3, 4, 5]);
            assert!(sakadu_workspaces_side(w, 9) && sakadu_workspaces_set_side(w, 9, false) && tips(w).is_empty());
            let keys = [c"documents".as_ptr(), c"/Volumes/Disk".as_ptr()];
            assert!(sakadu_workspaces_set_places(w, keys.as_ptr(), keys.len()));
            assert!(!sakadu_workspaces_set_places(w, [c"bad,key".as_ptr()].as_ptr(), 1));
            // 사이드바 너비: Windows의 기본 너비는 '고친 적 없음'(0), 범위 밖은 묶고, 숫자가 아니면 받지 않는다
            assert_eq!(sakadu_workspaces_side_width(w), 0.0);
            assert!(!sakadu_workspaces_set_side_width(w, session::SIDE_W_DEFAULT) && sakadu_workspaces_side_width(w) == 0.0);
            assert!(sakadu_workspaces_set_side_width(w, 9999.0) && sakadu_workspaces_side_width(w) == session::SIDE_W_RANGE.1);
            assert!(!sakadu_workspaces_set_side_width(w, f32::NAN) && sakadu_workspaces_set_side_width(w, 300.0) && !sakadu_workspaces_set_side_width(w, 300.0));
            // 사이드바 패널: 처음엔 열려 있고, 접으면 side=none (Windows와 같은 말)
            assert!(sakadu_workspaces_panel_open(w));
            assert!(!sakadu_workspaces_set_panel_open(w, true), "이미 열려 있으면 적힌 이름 그대로");
            assert!(sakadu_workspaces_set_panel_open(w, false) && !sakadu_workspaces_panel_open(w) && !sakadu_workspaces_set_panel_open(w, false));
            let mut error = ptr::null_mut();
            assert!(sakadu_workspaces_save(w, &mut error), "저장");
            assert!(error.is_null());
            sakadu_workspaces_free(w);
            assert!(dir.join("workspaces.txt").exists() && dir.join("session.txt").exists());
            let text = std::fs::read_to_string(dir.join("session.txt")).unwrap();
            assert!(text.contains("sidenewtab=0\nreusetab=1\n") && text.contains("sidefirst=pins"), "{text}");
            assert!(!dir.join("workspaces.before-mac-app.txt").exists(), "전에 없던 파일은 사본도 없다");

            let w = sakadu_workspaces_load();
            assert_eq!(recent(w), ["/tmp/가", "/tmp/나"], "최근 위치는 세션 파일에 남는다");
            assert_eq!(side(w), [false, true, false, false], "사이드바 설정도 세션 파일에 남는다");
            assert!(text.contains("theme=dark\n") && text.contains("dates=full\n"), "{text}");
            assert_eq!((sakadu_workspaces_look(w, 0), sakadu_workspaces_look(w, 1)), (2, 1), "테마와 날짜 꼴도 남는다");
            assert!(text.contains("sidew=300\n") && text.contains("places=documents,/Volumes/Disk\n"), "{text}");
            assert!(sakadu_workspaces_side(w, 5));
            assert!(text.contains("linkzones=0\n") && !sakadu_workspaces_side(w, 6), "묶인 폴더 함께 보기도 남는다: {text}");
            assert!(text.contains("fold=links\n") && sakadu_workspaces_side(w, 8), "접은 묶음 구역도 남는다: {text}");
            assert!(text.contains("widecols=0\n") && !sakadu_workspaces_side(w, 7), "좁은 칸도 남는다: {text}");
            assert!(text.contains("tips=0\n") && !sakadu_workspaces_side(w, 9), "끈 기능 카드도 남는다: {text}");
            assert!(sakadu_workspaces_set_side(w, 9, true) && tips(w) == [2, 3, 4, 5], "써 본 기록도 남는다: {text}");
            let new_tab = sakadu_workspaces_new_tab(w);
            assert_eq!(CStr::from_ptr(new_tab).to_str(), Ok("::same"));
            sakadu_string_free(new_tab);
            assert!(sakadu_workspaces_set_places(w, ptr::null(), 0));
            assert!(sakadu_workspaces_set_new_tab(w, c"::start".as_ptr()));
            assert!(sakadu_workspaces_set_side(w, 5, false));
            assert_eq!(sakadu_workspaces_side_width(w), 300.0, "사이드바 너비도 남는다");
            assert!(text.contains("side=none\n") && !sakadu_workspaces_panel_open(w), "접은 사이드바도 남는다");
            assert!(sakadu_workspaces_set_panel_open(w, true) && sakadu_workspaces_panel_open(w));
            assert!(sakadu_workspaces_save(w, &mut error));
            sakadu_workspaces_free(w);
            let text = std::fs::read_to_string(dir.join("session.txt")).unwrap();
            assert!(text.contains("places=\n") && text.contains("newtab2=::start\n") && text.contains("treefollow=0\n"));
            // 늘 보일 곳 (Windows가 적은 세션의 places=): 적힌 차례 그대로 줄마다 하나
            std::fs::write(dir.join("session.txt"), text.replace("places=\n", "places=downloads,documents,/Volumes/백업\n")).unwrap();
            let w = sakadu_workspaces_load();
            let places = sakadu_workspaces_places(w);
            assert_eq!(CStr::from_ptr(places).to_str(), Ok("downloads\ndocuments\n/Volumes/백업"));
            sakadu_string_free(places);
            assert_eq!((sakadu_workspaces_count(w), sakadu_workspaces_current(w)), (1, 0));
            assert_eq!((sakadu_workspace_layout(w, 0), sakadu_workspace_active_pane(w, 0), sakadu_workspace_hidden(w, 0), sakadu_workspace_pane_count(w, 0)), (1, 1, true, 2));
            let (mut active, mut key, mut desc, mut view) = (9, 9, false, 9);
            let r = sakadu_workspace_pane(w, 0, 0, &mut active, &mut key, &mut desc, &mut view);
            let tabs: Vec<&str> = std::slice::from_raw_parts(sakadu_rows_items(r), sakadu_rows_count(r)).iter().map(|t| CStr::from_ptr(t.path).to_str().unwrap()).collect();
            assert_eq!((tabs.as_slice(), active, key, desc, view), (["/tmp/가", "/tmp/나"].as_slice(), 1, 1, true, 5));
            sakadu_rows_free(r);
            let r = sakadu_workspace_pane(w, 0, 1, &mut active, &mut key, &mut desc, &mut view);
            assert_eq!((sakadu_rows_count(r), active, key, desc, view), (1, 0, 3, false, 2));
            sakadu_rows_free(r);
            let r = sakadu_workspace_pane(w, 0, 7, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            assert_eq!(sakadu_rows_count(r), 0);
            sakadu_rows_free(r);
            // 새 공간을 만들면 그리로 옮기고, 지우면 남은 공간이 지금 것이 된다
            let name = c_string("기본");
            assert_eq!((sakadu_workspaces_add(w, name.as_ptr()), sakadu_workspaces_current(w)), (1, 1));
            assert_eq!(CStr::from_ptr(sakadu_workspace_name(w, 1)).to_str().unwrap(), "기본 2");
            assert!(sakadu_workspaces_switch(w, 0) && !sakadu_workspaces_switch(w, 0) && !sakadu_workspaces_switch(w, 5));
            // 고정: 켜고 끄기 (지금 공간에)
            let (folder, file) = (c_string("/tmp/가"), c_string("/tmp/가/메모.txt"));
            let (pins, dirs) = ([folder.as_ptr(), file.as_ptr()], [true, false]);
            assert_eq!(sakadu_workspaces_toggle_pins(w, pins.as_ptr(), dirs.as_ptr(), 2), 1);
            assert!(sakadu_workspaces_pinned(w, file.as_ptr()));
            let r = sakadu_workspace_pins(w, 0);
            assert_eq!(sakadu_rows_count(r), 2);
            sakadu_rows_free(r);
            // 고정한 줄: 이름 붙이기와 순서 (파일이 폴더 위로)
            let label = c_string("메모장");
            assert!(sakadu_workspaces_name_pin(w, file.as_ptr(), label.as_ptr()) && !sakadu_workspaces_name_pin(w, file.as_ptr(), label.as_ptr()));
            assert!(sakadu_workspaces_drop_pin(w, file.as_ptr(), 0) && !sakadu_workspaces_drop_pin(w, file.as_ptr(), 0));
            assert_eq!(sakadu_workspaces_toggle_pins(w, pins.as_ptr(), dirs.as_ptr(), 2), 0);
            assert!(!sakadu_workspaces_pinned(w, file.as_ptr()));
            assert_eq!(sakadu_workspaces_toggle_pins(w, pins.as_ptr(), dirs.as_ptr(), 0), -1);
            let new_name = c_string(" 일 ");
            assert!(sakadu_workspaces_rename(w, 1, new_name.as_ptr()) && !sakadu_workspaces_rename(w, 1, new_name.as_ptr()));
            assert_eq!(CStr::from_ptr(sakadu_workspace_name(w, 1)).to_str().unwrap(), "일");
            // 색, 순서, 나눔 자리
            let (green, red) = (c_string("green"), c_string("red"));
            assert!(sakadu_workspaces_set_color(w, 1, green.as_ptr()) && !sakadu_workspaces_set_color(w, 1, red.as_ptr()));
            assert_eq!(CStr::from_ptr(sakadu_workspace_color(w, 1)).to_str().unwrap(), "green");
            assert_eq!(CStr::from_ptr(sakadu_workspace_color_choice(3)).to_str().unwrap(), "green");
            assert!(sakadu_workspace_color_choice(6).is_null());
            assert!(sakadu_workspaces_move(w, 1, 0) && !sakadu_workspaces_move(w, 0, 0) && !sakadu_workspaces_move(w, 0, 2));
            assert_eq!((CStr::from_ptr(sakadu_workspace_name(w, 0)).to_str().unwrap(), sakadu_workspaces_current(w)), ("일", 1), "지금 공간은 같은 공간을 따라간다");
            assert!(sakadu_workspaces_move(w, 0, 1));
            let s = sakadu_screen_new(1, 0, false);
            sakadu_screen_pane(s, right.as_ptr(), 1, 0, 0, false, 0);
            sakadu_screen_split(s, 0.3, 0.99);
            let pin = CString::new("/x/p.pdf").unwrap();
            sakadu_screen_preview(s, true, pin.as_ptr());
            sakadu_workspaces_follow(w, s);
            sakadu_screen_free(s);
            let (mut x, mut y) = (0f32, 0f32);
            assert!(sakadu_workspace_split(w, 0, &mut x, &mut y) && !sakadu_workspace_split(w, 9, &mut x, &mut y));
            assert_eq!((x, y), (0.3, 0.85));
            // 미리 보기 창: 열림과 고정한 파일 (닫으면 고정도 없다)
            let mut on = false;
            let got = sakadu_workspace_preview(w, 0, &mut on);
            assert!(on && CStr::from_ptr(got).to_str().unwrap() == "/x/p.pdf");
            sakadu_string_free(got);
            let s = sakadu_screen_new(1, 0, false);
            sakadu_screen_pane(s, right.as_ptr(), 1, 0, 0, false, 0);
            sakadu_screen_preview(s, false, pin.as_ptr());
            sakadu_workspaces_follow(w, s);
            sakadu_screen_free(s);
            assert!(sakadu_workspace_preview(w, 0, &mut on).is_null() && !on);
            assert!(sakadu_workspace_preview(w, 9, &mut on).is_null());
            // 아이콘: PNG만, 풀리는 것만 넣고 사본의 경로를 준다. 되돌리면 사본도 지운다
            extern "C" fn opens(_: *const c_char) -> bool {
                true
            }
            extern "C" fn broken(_: *const c_char) -> bool {
                false
            }
            let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
            png.extend_from_slice(b"IHDR");
            png.extend_from_slice(&[0, 0, 0, 16, 0, 0, 0, 16, 8, 6, 0, 0, 0]);
            let (good, text) = (dir.join("그림.png"), dir.join("글.png"));
            std::fs::write(&good, &png).unwrap();
            std::fs::write(&text, "그림이 아니다").unwrap();
            let (good_c, text_c) = (c_string(good.to_str().unwrap()), c_string(text.to_str().unwrap()));
            assert!(sakadu_workspace_icon(w, 1).is_null());
            let mut why: *mut c_char = ptr::null_mut();
            assert!(!sakadu_workspaces_set_icon(w, 1, text_c.as_ptr(), Some(opens), &mut why));
            assert!(CStr::from_ptr(why).to_str().unwrap().contains("PNG"));
            sakadu_string_free(why);
            assert!(!sakadu_workspaces_set_icon(w, 1, good_c.as_ptr(), Some(broken), ptr::null_mut()) && sakadu_workspace_icon(w, 1).is_null());
            assert!(!sakadu_workspaces_set_icon(w, 9, good_c.as_ptr(), Some(opens), ptr::null_mut()));
            assert!(sakadu_workspaces_set_icon(w, 1, good_c.as_ptr(), Some(opens), ptr::null_mut()));
            let icon = sakadu_workspace_icon(w, 1);
            let copy = std::path::PathBuf::from(CStr::from_ptr(icon).to_str().unwrap());
            sakadu_string_free(icon);
            assert!(copy.starts_with(dir.join("icons")) && std::fs::read(&copy).unwrap() == png);
            assert!(sakadu_workspaces_reset_icon(w, 1) && !sakadu_workspaces_reset_icon(w, 1));
            assert!(sakadu_workspace_icon(w, 1).is_null() && !copy.exists());
            // 기본 아이콘: 목록은 공용 코드의 차례 그대로, 고르면 이름만 적히고 넣어 둔 사본은 치운다
            let builtin = |w: *const SakaduWorkspaces, i| {
                let c = sakadu_workspace_builtin_icon(w, i);
                let s = (!c.is_null()).then(|| CStr::from_ptr(c).to_str().unwrap().to_string());
                sakadu_string_free(c);
                s
            };
            let mut listed = Vec::new();
            for k in 0.. {
                let (mut name, mut start) = (ptr::null_mut(), false);
                let id = sakadu_builtin_icon(k, &mut name, &mut start);
                if id.is_null() {
                    break;
                }
                listed.push((CStr::from_ptr(id).to_str().unwrap().to_string(), CStr::from_ptr(name).to_str().unwrap().to_string(), start));
                sakadu_string_free(id);
                sakadu_string_free(name);
            }
            assert_eq!(listed.len(), ws_icon::BUILTIN.len());
            assert_eq!((listed[0].clone(), listed[3].clone()), (("day".to_string(), "일간".to_string(), false), ("project".to_string(), "프로젝트".to_string(), true)));
            assert_eq!(listed.iter().filter(|l| l.2).count(), ws_icon::GROUP_STARTS.len());
            assert!(sakadu_workspaces_set_icon(w, 1, good_c.as_ptr(), Some(opens), ptr::null_mut()) && copy.exists() && builtin(w, 1).is_none());
            let (team, nope) = (c_string("team"), c_string("nope"));
            assert!(!sakadu_workspaces_set_builtin_icon(w, 1, nope.as_ptr()) && !sakadu_workspaces_set_builtin_icon(w, 9, team.as_ptr()));
            assert!(sakadu_workspaces_set_builtin_icon(w, 1, team.as_ptr()) && !sakadu_workspaces_set_builtin_icon(w, 1, team.as_ptr()));
            assert_eq!(builtin(w, 1).as_deref(), Some("team"));
            assert!(sakadu_workspace_icon(w, 1).is_null() && !copy.exists(), "고른 그림의 사본은 치운다");
            assert!(sakadu_workspaces_save(w, ptr::null_mut()));
            assert!(std::fs::read_to_string(dir.join("workspaces.txt")).unwrap().contains("wsicon=team"));
            assert!(sakadu_workspaces_reset_icon(w, 1) && builtin(w, 1).is_none());
            assert!(sakadu_workspaces_remove(w, 1) && !sakadu_workspaces_remove(w, 0));
            assert_eq!((sakadu_workspaces_count(w), sakadu_workspaces_current(w)), (1, 0));
            // 두 번째 저장: 처음 고쳐 쓰기 전의 모습이 한 번 남는다
            assert!(sakadu_workspaces_save(w, ptr::null_mut()));
            assert!(dir.join("workspaces.before-mac-app.txt").exists() && dir.join("session.before-mac-app.txt").exists());
            sakadu_workspaces_free(w);
            // 즐겨찾기: 넣고 빼면 파일에 남는다
            assert!(!sakadu_favorites_exist());
            assert_eq!(sakadu_favorites_add(pins.as_ptr(), dirs.as_ptr(), 2, ptr::null_mut()), 2);
            assert_eq!(sakadu_favorites_add(pins.as_ptr(), dirs.as_ptr(), 2, ptr::null_mut()), 0);
            assert!(sakadu_favorites_exist());
            let r = sakadu_favorites_load();
            assert_eq!(sakadu_rows_count(r), 2);
            sakadu_rows_free(r);
            assert!(sakadu_favorites_remove(folder.as_ptr(), ptr::null_mut()) && !sakadu_favorites_remove(folder.as_ptr(), ptr::null_mut()));
            let r = sakadu_favorites_load();
            assert_eq!(sakadu_rows_count(r), 1);
            sakadu_rows_free(r);
            // 그룹과 순서, 이름: 줄은 접힌 그룹 안의 것도 넘긴다
            let listing = || {
                let r = sakadu_favorites_load();
                let rows = std::slice::from_raw_parts(sakadu_rows_items(r), sakadu_rows_count(r));
                let out: Vec<String> = rows.iter().map(|x| format!("{}{}{}", if x.kind == 1 { "#" } else { "" }, CStr::from_ptr(x.name).to_str().unwrap(), if x.collapsed { "-" } else { "" })).collect();
                sakadu_rows_free(r);
                out.join(" ")
            };
            let none = ptr::null_mut();
            assert_eq!(sakadu_favorites_add(pins.as_ptr(), dirs.as_ptr(), 2, none), 1);
            let (kept, back) = (CStr::from_ptr(pins[1]).to_str().unwrap().rsplit('/').next().unwrap().to_string(), CStr::from_ptr(pins[0]).to_str().unwrap().rsplit('/').next().unwrap().to_string());
            assert_eq!(listing(), format!("{kept} {back}"));
            assert_eq!((sakadu_favorites_group_add(none), sakadu_favorites_group_add(none)), (0, 1));
            let (work, blank, label) = (c_string("업무"), c_string("  "), c_string("서류"));
            assert!(sakadu_favorites_group_name(0, work.as_ptr(), none) && !sakadu_favorites_group_name(0, blank.as_ptr(), none) && !sakadu_favorites_group_name(7, work.as_ptr(), none));
            assert!(sakadu_favorites_move(pins[0], 0, 0, none) && !sakadu_favorites_move(pins[0], 0, 0, none) && !sakadu_favorites_move(pins[0], 5, 0, none));
            assert!(sakadu_favorites_name(pins[0], label.as_ptr(), none) && !sakadu_favorites_name(pins[0], label.as_ptr(), none));
            assert!(sakadu_favorites_group_collapse(0, true, none) && !sakadu_favorites_group_collapse(0, true, none));
            assert_eq!(listing(), format!("{kept} #업무- 서류 #새 그룹"));
            assert!(sakadu_favorites_group_move(1, 0, none) && !sakadu_favorites_group_move(0, 0, none));
            assert_eq!(listing(), format!("{kept} #새 그룹 #업무- 서류"));
            assert!(sakadu_favorites_move(pins[1], 1, usize::MAX, none));
            assert_eq!(listing(), "#새 그룹 #업무 서류 ".to_string() + &kept, "그룹에 넣으면 펼친다");
            assert!(sakadu_favorites_name(pins[0], blank.as_ptr(), none));
            assert!(sakadu_favorites_group_remove(1, true, none) && !sakadu_favorites_group_remove(1, true, none));
            assert_eq!(listing(), format!("{back} {kept} #새 그룹"), "그룹을 풀면 안의 것은 그룹 없는 자리 끝으로");
            // 끌어 놓기: 보이는 줄 사이의 틈으로
            assert!(sakadu_favorites_drop(pins[1], 0, none) && !sakadu_favorites_drop(pins[1], 0, none));
            assert_eq!(listing(), format!("{kept} {back} #새 그룹"));
            assert_eq!(sakadu_favorites_group_add(none), 1);
            assert!(sakadu_favorites_group_drop(1, 0, none) && !sakadu_favorites_group_drop(0, 0, none) && sakadu_favorites_group_remove(0, true, none));
            assert!(sakadu_favorites_drop(pins[0], 0, none));
            assert!(sakadu_favorites_move(pins[0], 0, 0, none) && sakadu_favorites_group_remove(0, false, none));
            assert_eq!(listing(), kept, "그룹을 지우면 안의 것도");
            // 찾을 곳 설정: 켜 둔 값은 그대로 두고 iCloud와 더 찾을 폴더만 고친다
            assert!(sakadu_search_set_wanted(true) && !sakadu_search_icloud());
            assert!(sakadu_search_set_icloud(true) && sakadu_search_icloud() && sakadu_search_wanted());
            let (usb, nas) = (c_string("/Volumes/USB 메모리"), c_string("/Volumes/NAS/사진"));
            assert!(sakadu_search_folder_add(usb.as_ptr()) && sakadu_search_folder_add(nas.as_ptr()));
            assert!(!sakadu_search_folder_add(usb.as_ptr()) && !sakadu_search_folder_add(ptr::null()));
            assert!(sakadu_search_folder_remove(usb.as_ptr()) && !sakadu_search_folder_remove(usb.as_ptr()));
            let r = sakadu_search_folders();
            assert_eq!(sakadu_rows_count(r), 1);
            let row = &*sakadu_rows_items(r);
            assert_eq!((CStr::from_ptr(row.name).to_str().unwrap(), CStr::from_ptr(row.path).to_str().unwrap()), ("사진", "/Volumes/NAS/사진"));
            sakadu_rows_free(r);
            assert!(sakadu_search_wanted() && sakadu_search_icloud());

            // 새 버전 알리기: 처음엔 켜져 있다. '나중에'는 그 버전만 하루 미루고, 껐다 켜면 풀린다
            let (v, newer) = (update::SakaduVersion { major: 999, minor: 0, patch: 0 }, update::SakaduVersion { major: 999, minor: 0, patch: 1 });
            assert!(update::sakadu_update_check() && update::sakadu_update_may_tell(v));
            assert!(update::sakadu_update_put_off(v) && !update::sakadu_update_may_tell(v) && update::sakadu_update_may_tell(newer));
            assert!(update::sakadu_update_set_check(false) && !update::sakadu_update_check() && !update::sakadu_update_may_tell(newer));
            assert!(update::sakadu_update_set_check(true) && update::sakadu_update_may_tell(v));

            // 걸러 보기: 이름에 든 글자로 (대소문자·풀린 한글을 가리지 않는다), 고정·분류는 남은 것끼리, 풀면 그대로
            let sift = dir.join("sift");
            std::fs::create_dir_all(sift.join("Report")).unwrap();
            // "주간" 을 자모로 푼 이름 (맥의 디스크에 적히는 꼴)
            for name in ["report-1.TXT", "notes.md", "\u{110c}\u{116e}\u{1100}\u{1161}\u{11ab} report.txt", "기타.md"] {
                std::fs::write(sift.join(name), b"x").unwrap();
            }
            let sift_c = c_string(sift.to_str().unwrap());
            let l = sakadu_list_dir(sift_c.as_ptr(), false, 0, false, ptr::null_mut());
            let listed = |l: *const SakaduListing| -> Vec<String> {
                std::slice::from_raw_parts(sakadu_listing_entries(l), sakadu_listing_count(l))
                    .iter()
                    .map(|e| sakadu::hangul::compose(CStr::from_ptr(e.name).to_str().unwrap()).into_owned())
                    .collect()
            };
            assert_eq!((sakadu_listing_count(l), sakadu_listing_total(l)), (5, 5));
            let typed = c_string("REPORT");
            sakadu_listing_filter(l, typed.as_ptr(), 0, false);
            assert_eq!(listed(l), ["Report", "report-1.TXT", "주간 report.txt"]);
            assert_eq!((sakadu_listing_count(l), sakadu_listing_total(l)), (3, 5), "the total stays");
            let typed = c_string("주간");
            sakadu_listing_filter(l, typed.as_ptr(), 0, false);
            assert_eq!(listed(l), ["주간 report.txt"], "a composed needle finds the decomposed name");
            // 정렬을 바꿔도 거른 채로, 분류 묶음은 남은 것만 센다 (종류별: 0x30)
            let typed = c_string("report");
            sakadu_listing_filter(l, typed.as_ptr(), 0, false);
            sakadu_listing_sort(l, 0, true);
            assert_eq!(listed(l), ["Report", "주간 report.txt", "report-1.TXT"]);
            sakadu_listing_sort(l, 0x30, false);
            let in_sections: usize = (0..sakadu_listing_section_count(l))
                .map(|i| {
                    let mut len = 0;
                    sakadu_listing_section(l, i, ptr::null_mut(), &mut len);
                    len
                })
                .sum();
            assert_eq!((sakadu_listing_count(l), in_sections), (3, 3));
            let none = c_string("없는 이름");
            sakadu_listing_filter(l, none.as_ptr(), 0, false);
            assert_eq!((sakadu_listing_count(l), sakadu_listing_section_count(l)), (0, 0));
            sakadu_listing_filter(l, ptr::null(), 0, false);
            assert_eq!(sakadu_listing_count(l), 5, "clearing shows everything again");
            sakadu_listing_free(l);

            // 맨 위에 고정: 폴더에 붙고(folder-tops.txt), 어떤 정렬에서도 위, 이름을 바꾸면 따라간다
            let work = dir.join("work");
            std::fs::create_dir_all(work.join("z-folder")).unwrap();
            for name in ["a.txt", "b.txt", ".hidden"] {
                std::fs::write(work.join(name), b"x").unwrap();
            }
            let work_c = c_string(work.to_str().unwrap());
            let shown = |l: *const SakaduListing| -> String {
                let items = std::slice::from_raw_parts(sakadu_listing_entries(l), sakadu_listing_count(l));
                let mark = |e: &SakaduEntry| format!("{}{}", if e.flags & SAKADU_ENTRY_TOP != 0 { "*" } else { "" }, CStr::from_ptr(e.name).to_str().unwrap());
                items.iter().map(mark).collect::<Vec<_>>().join(" ")
            };
            let l = sakadu_list_dir(work_c.as_ptr(), false, 0, false, ptr::null_mut());
            assert_eq!(shown(l), "z-folder a.txt b.txt");
            let (b, hidden) = (c_string("b.txt"), c_string(work.join(".hidden").to_str().unwrap()));
            let bp = c_string(work.join("b.txt").to_str().unwrap());
            let (mut note, mut failed) = (ptr::null_mut(), true);
            assert!(sakadu_tops_change(l, [bp.as_ptr(), hidden.as_ptr()].as_ptr(), 2, true, &mut note, &mut failed) && !failed);
            assert_eq!(CStr::from_ptr(note).to_str().unwrap(), "2개를 맨 위에 고정했어요");
            sakadu_string_free(note);
            assert_eq!(shown(l), "z-folder a.txt b.txt", "the list changes when it is told to read the tops again");
            sakadu_listing_retop(l, 0, false);
            assert_eq!(shown(l), "*b.txt z-folder a.txt");
            sakadu_listing_sort(l, 0, true);
            assert_eq!(shown(l), "*b.txt z-folder a.txt", "pinned stays on top in any order");
            // 분류를 켜면 고정한 것은 '고정됨' 한 묶음
            sakadu_listing_sort(l, 3 << 4, false);
            assert_eq!(CStr::from_ptr(sakadu_listing_section(l, 0, ptr::null_mut(), ptr::null_mut())).to_str().unwrap(), "고정됨");
            assert!(!sakadu_tops_change(l, [bp.as_ptr()].as_ptr(), 1, true, &mut note, &mut failed) && note.is_null(), "already pinned: nothing to say");
            sakadu_listing_free(l);
            // 이름을 바꾸면 고정이 새 이름을 따라가고, 되돌리면 돌아온다. 숨김이라 안 보이는 것의 고정도 남아 있다
            let desk = sakadu_desk_new();
            let c = c_string("c.txt");
            let id = sakadu::fileops::inode(work.join("b.txt").to_str().unwrap()).unwrap();
            sakadu_outcome_free(sakadu_desk_rename(desk, work_c.as_ptr(), b.as_ptr(), c.as_ptr(), id, false));
            let l = sakadu_list_dir(work_c.as_ptr(), true, 0, false, ptr::null_mut());
            assert_eq!(shown(l), "*.hidden *c.txt z-folder a.txt");
            sakadu_outcome_free(sakadu_desk_undo(desk));
            sakadu_listing_retop(l, 0, false);
            assert_eq!(shown(l), "*.hidden z-folder a.txt c.txt", "the list is stale until it is read again, but the pin went back to b.txt");
            sakadu_listing_free(l);
            let l = sakadu_list_dir(work_c.as_ptr(), false, 0, false, ptr::null_mut());
            assert_eq!(shown(l), "*b.txt z-folder a.txt");
            assert!(sakadu_tops_change(l, [bp.as_ptr()].as_ptr(), 1, false, &mut note, &mut failed));
            assert_eq!(CStr::from_ptr(note).to_str().unwrap(), "맨 위 고정을 풀었어요");
            sakadu_string_free(note);
            sakadu_listing_free(l);
            let text = std::fs::read_to_string(dir.join("folder-tops.txt")).unwrap();
            assert!(text.contains("top=.hidden") && !text.contains("b.txt"), "{text}");
            sakadu_desk_free(desk);
            sakadu_config_dir_testing(ptr::null());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 트리 보기에서 붙은 폴더 줄 (#225, Windows와 같은 규칙): 스크롤에 따라 붙는 줄, 그 줄을 가리지 않을 자리, 트리가 아니면 없음
    #[test]
    fn open_folders_stick_to_the_top_of_the_tree() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-stuck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work = dir.join("work");
        std::fs::create_dir_all(work.join("a/b")).unwrap();
        for i in 0..30 {
            std::fs::write(work.join(format!("a/b/f{i:02}.txt")), b"x").unwrap();
            std::fs::write(work.join(format!("z{i:02}.txt")), b"x").unwrap();
        }
        let path = |p: &std::path::Path| c_string(p.to_str().unwrap());
        let config = path(&dir.join("config"));
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: 시험에서 만든 유효한 값들
        unsafe {
            sakadu_config_dir_testing(config.as_ptr());
            let l = sakadu_list_dir(path(&work).as_ptr(), false, 0, false, ptr::null_mut());
            // 줄 32, 머리글 28, 목록 높이 400
            let stuck = |l: *const SakaduListing, list_h: f32, scroll: f32| -> Vec<(usize, f32, f32, f32)> {
                let mut out = [SakaduStuckRow::default(); SAKADU_STUCK_MAX];
                let n = sakadu_listing_stuck(l, 32.0, 28.0, list_h, scroll, out.as_mut_ptr(), out.len());
                out[..n].iter().map(|s| (s.row, s.top, s.seen_top, s.seen_bottom)).collect()
            };
            assert_eq!(stuck(l, 400.0, 100.0), [], "a plain list has nothing to stick");
            for sub in ["a", "a/b"] {
                let c = path(&work.join(sub));
                let kids = sakadu_list_dir(c.as_ptr(), false, 0, false, ptr::null_mut());
                assert!(sakadu_listing_expand(l, c.as_ptr(), kids, 0, false));
                sakadu_listing_free(kids);
            }
            assert_eq!(stuck(l, 400.0, 0.0), []);
            assert_eq!(stuck(l, 400.0, 320.0), [(0, 0.0, 0.0, 32.0), (1, 32.0, 32.0, 64.0)]);
            // 0 a, 1 a/b, 2..=31 파일, 32 z00: a/b의 마지막 줄이 둘째 자리를 반쯤 지나면 그만큼 밀려 올라간다
            assert_eq!(stuck(l, 400.0, 32.0 * 32.0 - 48.0), [(0, 0.0, 0.0, 32.0), (1, 16.0, 32.0, 48.0)]);
            assert_eq!(stuck(l, 100.0, 320.0).len(), 1, "a short list keeps half for the files");
            assert_eq!(sakadu_listing_stuck_room(l, 5, 32.0, 28.0, 400.0), 64.0);
            assert_eq!(sakadu_listing_stuck_room(l, 0, 32.0, 28.0, 400.0), 0.0);
            assert_eq!(sakadu_listing_stuck_room(l, 999, 32.0, 28.0, 400.0), 0.0);
            assert_eq!(sakadu_listing_stuck_max(l, 32.0, 28.0, 400.0), 64.0);
            // 받을 자리가 모자라면 넘치지 않게
            let mut one = [SakaduStuckRow::default(); 1];
            assert_eq!(sakadu_listing_stuck(l, 32.0, 28.0, 400.0, 320.0, one.as_mut_ptr(), 1), 1);
            assert_eq!(sakadu_listing_stuck(ptr::null(), 32.0, 28.0, 400.0, 320.0, one.as_mut_ptr(), 1), 0);
            sakadu_listing_free(l);
            sakadu_config_dir_testing(ptr::null());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 트리 보기의 펼친 하위 폴더에도 맨 위에 고정 (#180, Windows와 같다): 그 폴더에 적고, 그 단계 맨 위에 핀과 함께
    #[test]
    fn expanded_folders_show_and_change_their_own_pins() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-subtops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work = dir.join("work");
        for (folder, names) in [("sub", &["a.txt", "b.txt", "c.txt", ".secret"][..]), ("y-folder", &["m.txt", "n.txt"][..]), ("", &["x.txt"][..])] {
            std::fs::create_dir_all(work.join(folder)).unwrap();
            for name in names {
                std::fs::write(work.join(folder).join(name), b"x").unwrap();
            }
        }
        let big = dir.join("big");
        std::fs::create_dir_all(big.join("many")).unwrap();
        std::fs::create_dir_all(big.join("s")).unwrap();
        std::fs::write(big.join("s/q.txt"), b"x").unwrap();
        for i in 0..=sakadu::tops::MAX_PER_FOLDER {
            std::fs::write(big.join(format!("many/f{i:03}.txt")), b"x").unwrap();
        }
        let config = c_string(dir.join("config").to_str().unwrap());
        let path = |p: &std::path::Path| c_string(p.to_str().unwrap());
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: 시험에서 만든 유효한 값들
        unsafe {
            sakadu_config_dir_testing(config.as_ptr());
            // 하위 항목은 '>'를 붙이고 고정한 것은 '*'
            let shown = |l: *const SakaduListing| -> String {
                let items = std::slice::from_raw_parts(sakadu_listing_entries(l), sakadu_listing_count(l));
                let mark = |e: &SakaduEntry| {
                    format!("{}{}{}", ">".repeat(e.depth as usize), if e.flags & SAKADU_ENTRY_TOP != 0 { "*" } else { "" }, CStr::from_ptr(e.name).to_str().unwrap())
                };
                items.iter().map(mark).collect::<Vec<_>>().join(" ")
            };
            let change = |l: *const SakaduListing, paths: &[&std::path::Path], on: bool| -> (bool, Option<String>, bool) {
                let owned: Vec<CString> = paths.iter().map(|p| path(p)).collect();
                let ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
                let (mut note, mut failed) = (ptr::null_mut(), false);
                let changed = sakadu_tops_change(l, ptrs.as_ptr(), ptrs.len(), on, &mut note, &mut failed);
                let text = (!note.is_null()).then(|| CStr::from_ptr(note).to_str().unwrap().to_string());
                sakadu_string_free(note);
                (changed, text, failed)
            };
            let (work_c, sub_c, y_c) = (path(&work), path(&work.join("sub")), path(&work.join("y-folder")));
            // 하위 폴더를 직접 열어 숨김 항목을 고정해 둔다 (트리에서 다른 것을 고치거나 풀어도 지우지 않아야 한다)
            let sub = sakadu_list_dir(sub_c.as_ptr(), false, 0, false, ptr::null_mut());
            assert!(change(sub, &[&work.join("sub/.secret")], true).0);

            // 펼치기: 그 폴더의 고정이 그 단계 맨 위에 (다시 늘어놓지 않아도)
            let open = |l: *mut SakaduListing| {
                for (c, folder) in [(&sub_c, "sub"), (&y_c, "y-folder")] {
                    let child = sakadu_list_dir(c.as_ptr(), false, 0, false, ptr::null_mut());
                    assert!(sakadu_listing_expand(l, c.as_ptr(), child, 0, false), "{folder}");
                    sakadu_listing_free(child);
                }
            };
            let l = sakadu_list_dir(work_c.as_ptr(), false, 0, false, ptr::null_mut());
            open(l);
            assert_eq!(shown(l), "sub >a.txt >b.txt >c.txt y-folder >m.txt >n.txt x.txt");
            assert!(sakadu_listing_shows_dir(l, work_c.as_ptr()) && sakadu_listing_shows_dir(l, sub_c.as_ptr()) && sakadu_listing_shows_dir(l, y_c.as_ptr()));
            assert!(!sakadu_listing_shows_dir(sub, y_c.as_ptr()) && !sakadu_listing_shows_dir(l, path(&dir).as_ptr()));

            // 하위 항목 하나: 그 폴더에 적고, 다시 읽으면 그 단계 맨 위
            assert_eq!(change(l, &[&work.join("sub/c.txt")], true), (true, Some("맨 위에 고정했어요".into()), false));
            sakadu_listing_retop(l, 0, false);
            assert_eq!(shown(l), "sub >*c.txt >a.txt >b.txt y-folder >m.txt >n.txt x.txt");
            sakadu_listing_retop(sub, 0, false);
            assert_eq!(shown(sub), "*c.txt a.txt b.txt", "the folder itself sees the same pin");

            // 여러 폴더의 항목을 함께: 폴더마다 나눠 적고 한 번에 저장
            assert_eq!(
                change(l, &[&work.join("y-folder/n.txt"), &work.join("x.txt"), &work.join("sub/a.txt")], true),
                (true, Some("3개를 맨 위에 고정했어요".into()), false)
            );
            sakadu_listing_retop(l, 0, false);
            assert_eq!(shown(l), "*x.txt sub >*a.txt >*c.txt >b.txt y-folder >*n.txt >m.txt");
            sakadu_listing_free(l);
            let l = sakadu_list_dir(work_c.as_ptr(), false, 0, false, ptr::null_mut());
            open(l);
            assert_eq!(shown(l), "*x.txt sub >*a.txt >*c.txt >b.txt y-folder >*n.txt >m.txt", "read again from the file");

            // 적을 폴더를 찾지 못한 경로가 섞이면 아무것도 하지 않는다
            assert_eq!(change(l, &[&work.join("sub/b.txt"), &dir.join("elsewhere/q.txt")], true), (false, None, false));
            assert_eq!(change(l, &[&work.join("sub/gone.txt")], true), (false, None, false), "a name that is not there");

            // 풀기: 하위 항목만 풀고, 숨김이라 안 보이는 고정은 남는다
            assert_eq!(change(l, &[&work.join("sub/a.txt"), &work.join("sub/c.txt")], false), (true, Some("맨 위 고정을 풀었어요".into()), false));
            sakadu_listing_retop(l, 0, false);
            assert_eq!(shown(l), "*x.txt sub >a.txt >b.txt >c.txt y-folder >*n.txt >m.txt");
            let text = std::fs::read_to_string(dir.join("config/folder-tops.txt")).unwrap();
            assert!(text.contains("top=.secret") && text.contains("top=n.txt") && !text.contains("top=c.txt"), "{text}");
            sakadu_listing_free(l);
            sakadu_listing_free(sub);

            // 한 폴더라도 꽉 차면 아무것도 바꾸지 않는다
            let many = sakadu_list_dir(path(&big.join("many")).as_ptr(), false, 0, false, ptr::null_mut());
            let full: Vec<std::path::PathBuf> = (0..sakadu::tops::MAX_PER_FOLDER).map(|i| big.join(format!("many/f{i:03}.txt"))).collect();
            assert!(change(many, &full.iter().map(|p| p.as_path()).collect::<Vec<_>>(), true).0);
            sakadu_listing_free(many);
            let b = sakadu_list_dir(path(&big).as_ptr(), false, 0, false, ptr::null_mut());
            for folder in ["many", "s"] {
                let c = path(&big.join(folder));
                let child = sakadu_list_dir(c.as_ptr(), false, 0, false, ptr::null_mut());
                assert!(sakadu_listing_expand(b, c.as_ptr(), child, 0, false));
                sakadu_listing_free(child);
            }
            let last = big.join(format!("many/f{:03}.txt", sakadu::tops::MAX_PER_FOLDER));
            assert_eq!(change(b, &[&big.join("s/q.txt"), &last], true), (false, Some(sakadu::tops::full_note()), true));
            sakadu_listing_retop(b, 0, false);
            assert!(shown(b).contains(">q.txt") && !shown(b).contains("*q.txt"), "the other folder did not change either");
            sakadu_listing_free(b);
            sakadu_config_dir_testing(ptr::null());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 압축하기·압축 풀기: 전체 경로로 맡기고, 알릴 말과 고를 이름을 받는다
    #[test]
    fn packs_and_unpacks_through_the_desk() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        std::fs::write(dir.join("메모.txt"), b"memo").unwrap();
        let at = |name: &str| c_string(dir.join(name).to_str().unwrap());
        let (dir_c, memo, zip) = (c_string(dir.to_str().unwrap()), at("메모.txt"), at("메모.zip"));
        // SAFETY: 시험에서 만든 유효한 창구와 글자
        unsafe {
            let desk = sakadu_desk_new();
            let told = |o: *mut SakaduOutcome| {
                let text = |p: *const c_char| CStr::from_ptr(p).to_str().unwrap().to_string();
                let out = (text(sakadu_outcome_note(o)), text(sakadu_outcome_select(o, 0)));
                sakadu_outcome_free(o);
                out
            };
            assert_eq!(told(sakadu_desk_zip(desk, dir_c.as_ptr(), [memo.as_ptr()].as_ptr(), 1)), ("압축했어요 · 메모.zip".into(), "메모.zip".into()));
            assert_eq!(told(sakadu_desk_unzip(desk, [zip.as_ptr()].as_ptr(), 1)), ("압축을 풀었어요 · 메모 2.txt".into(), "메모 2.txt".into()));
            assert_eq!(std::fs::read(dir.join("메모 2.txt")).unwrap(), b"memo");
            assert!(!sakadu_desk_progress_percent(desk), "끝나면 하는 일이 없다");
            assert!(sakadu_archive_name(zip.as_ptr()) && !sakadu_archive_name(memo.as_ptr()) && !sakadu_archive_name(ptr::null()));
            sakadu_desk_free(desk);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 숨기기 (#191): 창구가 숨김 표시를 바꾸고 알릴 말을 돌려준다. 되돌리면 다시 보인다
    #[test]
    fn hides_and_undoes_through_the_desk() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-hide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let a = dir.join("a.txt");
        std::fs::write(&a, b"a").unwrap();
        let (dir_c, name) = (c_string(dir.to_str().unwrap()), c_string("a.txt"));
        let id = sakadu::fileops::inode(a.to_str().unwrap()).unwrap();
        let hidden = || sakadu::fileops::finder_hidden(a.to_str().unwrap()).unwrap();
        // SAFETY: 시험에서 만든 유효한 창구와 글자
        unsafe {
            let desk = sakadu_desk_new();
            let note = |o: *mut SakaduOutcome| {
                let s = CStr::from_ptr(sakadu_outcome_note(o)).to_str().unwrap().to_string();
                sakadu_outcome_free(o);
                s
            };
            assert_eq!(note(sakadu_desk_hide(desk, dir_c.as_ptr(), [name.as_ptr()].as_ptr(), &id, 1, true, false)), "1개를 숨겼어요 · ⇧⌘.로 보기");
            assert!(hidden() && sakadu_desk_can_undo(desk));
            assert_eq!(note(sakadu_desk_undo(desk)), "숨기기 1개 되돌림");
            assert!(!hidden());
            assert_eq!(note(sakadu_desk_hide(desk, dir_c.as_ptr(), [name.as_ptr()].as_ptr(), &id, 1, false, true)), "이미 보이는 항목이에요");
            sakadu_desk_free(desk);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_and_extracts_inside_a_zip() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("src").join("자료");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("메모.txt"), b"memo").unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let zip = dir.join("자료.zip");
        let ok = std::process::Command::new("/usr/bin/ditto").args(["-c", "-k", "--norsrc", "--keepParent"]).arg(dir.join("src").join("자료")).arg(&zip).status().unwrap().success();
        assert!(ok);
        let zip_s = zip.to_str().unwrap().to_string();
        let inner = c_string(&format!("{zip_s}/자료"));
        let memo = c_string(&format!("{zip_s}/자료/메모.txt"));
        // SAFETY: 시험에서 만든 유효한 경로와 묶음
        unsafe {
            let a = sakadu_archive_of(inner.as_ptr());
            assert_eq!(CStr::from_ptr(a).to_str().unwrap(), zip_s);
            sakadu_string_free(a);
            assert!(sakadu_archive_of(c_string(dir.to_str().unwrap()).as_ptr()).is_null());
            assert!(sakadu_archive_enterable(c_string(&zip_s).as_ptr()));
            assert!(!sakadu_archive_enterable(inner.as_ptr()));
            let l = sakadu_list_dir(inner.as_ptr(), false, 0, false, ptr::null_mut());
            assert_eq!(sakadu_listing_count(l), 1);
            assert_eq!(CStr::from_ptr((*sakadu_listing_entries(l)).name).to_str().unwrap(), "메모.txt");
            sakadu_listing_free(l);
            let list = [memo.as_ptr()];
            let r = sakadu_archive_extract(c_string(&zip_s).as_ptr(), list.as_ptr(), 1, ptr::null_mut());
            assert_eq!(sakadu_rows_count(r), 1);
            let out = CStr::from_ptr((*sakadu_rows_items(r)).path).to_str().unwrap().to_string();
            assert_eq!(std::fs::read(&out).unwrap(), b"memo");
            sakadu_rows_free(r);
            let _ = std::fs::remove_dir_all(std::path::Path::new(&out).parent().unwrap());
            assert!(!sakadu_archive_note(0).is_null() && sakadu_archive_note(4).is_null());
            assert_eq!(CStr::from_ptr(sakadu_archive_note(3)).to_str().unwrap(), sakadu::archive_mac::CANCELLED);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn path_lists_preserve_their_index_rules() {
        let invalid = c"\xff";
        let paths = [c"/먼저".as_ptr(), invalid.as_ptr(), c"/나중".as_ptr()];
        let dirs = [false, true, true];
        // SAFETY: 배열은 같은 길이이며 UTF-8이 아닌 문자열도 NUL로 끝난다
        unsafe {
            assert_eq!(texts(paths.as_ptr(), paths.len()), ["/먼저", "/나중"]);
            assert!(path_items(paths.as_ptr(), dirs.as_ptr(), paths.len()).is_none());
            assert!(path_items(paths.as_ptr(), ptr::null(), 1).is_none());
            assert!(path_items(ptr::null(), dirs.as_ptr(), 1).is_none());
            assert_eq!(path_items(ptr::null(), dirs.as_ptr(), 0), Some(Vec::new()));
            assert_eq!(path_items(paths.as_ptr(), dirs.as_ptr(), 1), Some(vec![("/먼저".to_string(), false)]));
        }
    }

    #[test]
    fn lists_sorted_with_dirs_first() {
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b-folder")).unwrap();
        for name in ["file10.txt", "file2.txt", ".hidden"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let path = c_string(dir.to_str().unwrap());
        // SAFETY: 시험에서 만든 유효한 경로와 묶음
        unsafe {
            let l = sakadu_list_dir(path.as_ptr(), false, 0, false, ptr::null_mut());
            assert!(!l.is_null());
            let n = sakadu_listing_count(l);
            let items = std::slice::from_raw_parts(sakadu_listing_entries(l), n);
            let names: Vec<&str> = items.iter().map(|e| CStr::from_ptr(e.name).to_str().unwrap()).collect();
            assert_eq!(names, ["b-folder", "file2.txt", "file10.txt"]);
            assert_eq!(items[0].flags & SAKADU_ENTRY_DIR, SAKADU_ENTRY_DIR);
            assert!(items[1].modified > 1_600_000_000);

            assert!(items.iter().all(|e| e.created > 1_600_000_000), "the Mac gives the time of creation");
            assert_eq!(sakadu_listing_section_count(l), 0, "no grouping, no sections");
            assert_eq!((sakadu_listing_total(l), sakadu_listing_hidden(l)), (3, 1), "the hidden file is counted apart");

            sakadu_listing_sort(l, 0, true);
            let items = std::slice::from_raw_parts(sakadu_listing_entries(l), n);
            assert_eq!(CStr::from_ptr(items[1].name).to_str().unwrap(), "file10.txt");

            // 분류 방법: 정렬 값의 위 네 비트 (3 = 유형). 묶음마다 시작 자리·개수·머리글
            sakadu_listing_sort(l, 3 << 4, false);
            let sections: Vec<(usize, usize, String)> = (0..sakadu_listing_section_count(l))
                .map(|i| {
                    let (mut start, mut len) = (0, 0);
                    let label = sakadu_listing_section(l, i, &mut start, &mut len);
                    (start, len, CStr::from_ptr(label).to_str().unwrap().to_string())
                })
                .collect();
            assert_eq!(sections, [(0, 1, "폴더".to_string()), (1, 2, "TXT 파일".to_string())]);
            assert!(sakadu_listing_section(l, 9, ptr::null_mut(), ptr::null_mut()).is_null());

            // 거르기를 바꿀 때 앞선 순서·묶음이 남지 않고, 풀면 원래 항목을 모두 보인다.
            sakadu_listing_filter(l, c"FILE2".as_ptr(), 3 << 4, false);
            assert_eq!((sakadu_listing_count(l), sakadu_listing_section_count(l)), (1, 1));
            assert_eq!(CStr::from_ptr((*sakadu_listing_entries(l)).name), c"file2.txt");
            sakadu_listing_filter(l, c"none".as_ptr(), 3 << 4, false);
            assert_eq!((sakadu_listing_count(l), sakadu_listing_section_count(l)), (0, 0));
            sakadu_listing_filter(l, ptr::null(), 0, false);
            assert_eq!((sakadu_listing_count(l), sakadu_listing_section_count(l)), (3, 0));
            assert_eq!(CStr::from_ptr((*sakadu_listing_entries(l)).name), c"b-folder");
            sakadu_listing_free(l);

            let l = sakadu_list_dir(path.as_ptr(), true, 0, false, ptr::null_mut());
            assert_eq!(sakadu_listing_count(l), 4);
            assert_eq!(sakadu_listing_hidden(l), 0, "nothing is set apart when hidden items are shown");
            sakadu_listing_free(l);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 이름 검색: 정해 준 폴더를 훑고, 나뉜 꼴로 저장된 한글 이름을 합친 꼴로 찾고, 맞은 곳을 UTF-16으로 알려 준다.
    /// 디스크가 바뀌면 알림이 오고, 푼 뒤에는 오지 않는다
    #[test]
    fn search_finds_names_and_notifies_until_freed() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn changed(ctx: *mut c_void) {
            assert_eq!(ctx as usize, 7);
            CALLS.fetch_add(1, Ordering::SeqCst);
        }
        let dir = std::env::temp_dir().join(format!("sakadu-bridge-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("문서")).unwrap();
        // 읽지 못하는 폴더
        std::fs::create_dir_all(dir.join("잠김")).unwrap();
        std::fs::set_permissions(dir.join("잠김"), std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
        let _config = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
        // 주간보고 (맥이 저장하는 나뉜 꼴)
        std::fs::write(dir.join("문서/2026 \u{110C}\u{116E}\u{1100}\u{1161}\u{11AB}\u{1107}\u{1169}\u{1100}\u{1169}.xlsx"), b"x").unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let root = c_string(dir.to_str().unwrap());
        let roots = [root.as_ptr()];
        // SAFETY: 시험에서 만든 유효한 경로와 묶음
        unsafe {
            // 파일 권한으로 막힌 폴더는 맥이 접근을 묻는 폴더가 아니라 알리지 않는다
            let s = sakadu_search_start(roots.as_ptr(), 1, ptr::null(), 0, Some(changed), 7 as *mut c_void);
            assert!(sakadu_search_settle(s, 20_000));
            let r = sakadu_search_denied(s);
            assert_eq!((sakadu_rows_count(r), sakadu_search_status(s).denied), (0, 0));
            sakadu_rows_free(r);
            sakadu_search_free(s);
            let locked = c_string(dir.join("잠김").to_str().unwrap());
            let asking = [locked.as_ptr()];
            let s = sakadu_search_start(roots.as_ptr(), 1, asking.as_ptr(), 1, Some(changed), 7 as *mut c_void);
            assert!(sakadu_search_settle(s, 20_000));
            assert!(sakadu_search_status(s).ready);
            assert_eq!(sakadu_search_root_count(s), 1 + search::Setting::load().folders.len());
            assert_eq!(CStr::from_ptr(sakadu_search_root(s, 0)), root.as_c_str());
            assert!(CALLS.load(Ordering::SeqCst) > 0);
            let q = c_string("보고 2026");
            let f = sakadu_search_find(s, q.as_ptr(), ptr::null(), 10, 0, 0);
            assert_eq!((sakadu_found_count(f), sakadu_found_total(f)), (1, 1));
            let hit = &*sakadu_found_hits(f);
            let path = CStr::from_ptr(hit.path).to_str().unwrap();
            assert!(path.ends_with("/문서/2026 주간보고.xlsx") && !hit.is_dir, "{path}");
            let name = c_string(&path[hit.name_at as usize..]);
            let mut marks = [0u32; 8];
            assert_eq!(sakadu_name_marks(q.as_ptr(), name.as_ptr(), marks.as_mut_ptr(), 4), 2);
            assert_eq!(&marks[..4], [0, 4, 7, 2]);
            sakadu_found_free(f);
            // 종류로 거르기: 문서면 그대로, 그림이면 없다
            let f = sakadu_search_find(s, q.as_ptr(), ptr::null(), 10, 5, 0);
            assert_eq!(sakadu_found_count(f), 1);
            sakadu_found_free(f);
            let f = sakadu_search_find(s, q.as_ptr(), ptr::null(), 10, 2, 0);
            assert_eq!((sakadu_found_count(f), sakadu_found_total(f)), (0, 0));
            sakadu_found_free(f);
            let rows = sakadu_search_filters();
            assert_eq!(sakadu_rows_count(rows), 12);
            let items = std::slice::from_raw_parts(sakadu_rows_items(rows), 12);
            assert_eq!((CStr::from_ptr(items[2].name).to_str().unwrap(), items[2].kind), ("그림", 0));
            assert_eq!((CStr::from_ptr(items[9].name).to_str().unwrap(), CStr::from_ptr(items[9].path).to_str().unwrap(), items[9].kind), ("7일 안", "7", 1));
            sakadu_rows_free(rows);
            let label = sakadu_search_filter_label(2, 7);
            assert_eq!(CStr::from_ptr(label).to_str().unwrap(), "그림 · 7일 안");
            sakadu_string_free(label);
            // 범위 밖 폴더로 좁히면 없다
            let other = c_string("/no/such/folder");
            let f = sakadu_search_find(s, q.as_ptr(), other.as_ptr(), 10, 0, 0);
            assert_eq!(sakadu_found_count(f), 0);
            sakadu_found_free(f);
            // 범위 안팎, 읽지 못한 폴더
            let inside = c_string(dir.join("문서").to_str().unwrap());
            assert!(sakadu_search_covers(s, inside.as_ptr()) && !sakadu_search_covers(s, other.as_ptr()) && !sakadu_search_covers(s, ptr::null()));
            let r = sakadu_search_denied(s);
            assert_eq!((sakadu_rows_count(r), sakadu_search_status(s).denied), (1, 1));
            let row = &*sakadu_rows_items(r);
            assert_eq!(CStr::from_ptr(row.name).to_str().unwrap(), "잠김");
            assert!(CStr::from_ptr(row.path).to_str().unwrap().ends_with("/잠김"));
            sakadu_rows_free(r);
            sakadu_search_free(s);
        }
        std::fs::set_permissions(dir.join("잠김"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let after = CALLS.load(Ordering::SeqCst);
        std::fs::write(dir.join("푼 뒤.txt"), b"x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(800));
        assert_eq!(CALLS.load(Ordering::SeqCst), after, "no notice after free");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_folder_reports_error() {
        let path = c_string("/no/such/folder/sakadu");
        let mut err: *mut c_char = ptr::null_mut();
        // SAFETY: 시험에서 만든 유효한 경로와 포인터
        unsafe {
            let l = sakadu_list_dir(path.as_ptr(), false, 0, false, &mut err);
            assert!(l.is_null());
            assert!(!err.is_null());
            sakadu_string_free(err);
        }
    }
}
