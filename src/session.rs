//! 세션(창 위치·레이아웃·탭) 저장과 복원. 외부 의존성 없이 줄 단위 텍스트 형식을 쓴다.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct PaneState {
    pub tabs: Vec<String>,
    pub active: usize,
    pub cols: [f32; 3],
    pub sort_key: u8,
    pub sort_desc: bool,
    /// 0 자세히, 1 썸네일
    pub view: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
    pub layout: u8,
    pub split: (f32, f32),
    pub active: usize,
    pub show_hidden: bool,
    pub preview: bool,
    /// 맥 앱의 자동 미리 보기 카드: 끄지 않았으면 켜져 있다 (Windows는 쓰지 않고 auto_card를 쓴다)
    pub auto_preview: bool,
    /// Windows의 자동 미리 보기 카드: 미리 볼 수 있는 파일을 고르면 저절로 뜬다.
    /// 새로 설치하면 켜져 있고(FIRST_RUN_AUTO_CARD), 이 줄이 없는 예전 파일은 꺼진 채로 연다
    pub auto_card: bool,
    /// 새 탭(Ctrl+T·+)을 열 위치: NEW_TAB_SAME이면 지금 탭과 같은 폴더, 아니면 탭 경로 형식("::start"·"::computer" 또는 폴더)
    pub new_tab: String,
    /// 시작 화면에 보일 최근 위치 (최근 것이 앞)
    pub recent: Vec<String>,
    /// 고정해 둔 왼쪽 패널: "places"(바로가기)·"favorites"(즐겨찾기)·"none"
    pub side: String,
    /// 왼쪽 패널 너비 (DIP)
    pub side_w: f32,
    /// 미리 보기에 고정해 둔 파일과 그 파일 번호 (꺼져 있는 동안 이름이 바뀌어도 찾게)
    pub pin: Option<String>,
    pub pin_id: Option<(u32, u64)>,
    /// 이 화면이 어느 작업 공간의 것인지 (workspaces.txt와 어긋나면 그 작업 공간을 덮어쓰지 않는다)
    pub ws: Option<String>,
    /// 검색 패널의 검색어와 범위 (true: 현재 폴더)
    pub query: String,
    pub scope_here: bool,
    /// 접어 둔 바로가기 패널 구역 ("drives"·"folders")
    pub folded: Vec<String>,
    pub look: Look,
    pub panes: Vec<PaneState>,
}

/// 고정해 둔 패널이 없다는 side 값 (사이드바를 접었다)
pub const SIDE_NONE: &str = "none";
/// 작업 공간 패널을 고정해 열었다는 side 값
pub const SIDE_MAIN: &str = "main";

/// side 값이 패널을 열어 둔 것인가 (Windows `Panel::from_key`와 같은 이름들: 예전의 바로가기·즐겨찾기, 찾기 패널도 연 것).
/// 모르는 값은 접은 것으로 본다 (Windows와 같다)
pub fn side_open(side: &str) -> bool {
    matches!(side, "main" | "places" | "favorites" | "search")
}

/// 왼쪽 패널 너비의 기본값과 범위
pub const SIDE_W_DEFAULT: f32 = 220.0;
pub const SIDE_W_RANGE: (f32, f32) = (210.0, 420.0);

/// 화면 설정: 테마("system"·"light"·"dark"), 강조 색(theme::ACCENTS의 키), 글꼴(빈 문자열이면 기본), 크기(%),
/// 날짜 꼴, 작업 공간 레일의 자리. 글자 그리기 방식은 고르지 않는다 (예전 파일의 `text=`는 읽지 않고 적지 않는다)
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub theme: String,
    pub accent: String,
    pub font: String,
    pub zoom: u32,
    /// 목록의 수정한 날짜: "relative"(오늘 10:24·어제·11월 3일) 또는 "full"(2026-11-03 09:12)
    pub dates: String,
    /// 작업 공간 레일을 두는 변: "left"·"right"·"top"·"bottom" (ui::rail::RailSide). 작업 공간마다가 아니라 창 하나의 설정이다
    pub rail: String,
    /// 작업 공간을 보이는 방식: "rail"(아이콘 나열)·"dropdown"(목록, 예전 이름 드롭박스)·"carousel"(회전판) (ui::ws_switch::WsView)
    pub spaces: String,
    /// 사이드바(고정한 곳·모든 공간)에서 누른 폴더를 새 탭에서 연다 (Ctrl+클릭은 반대로). 끄면 지금 탭에서
    pub side_new_tab: bool,
    /// 사이드바에서 연 폴더가 이미 보이는 칸의 탭에 열려 있으면 새로 열지 않고 그 탭으로 간다
    pub reuse_tab: bool,
    /// '모든 공간'에서 내 PC 아래에 늘 보일 곳: 사용자 폴더 이름("desktop"·"downloads"·…)과 드라이브 루트(C:\) (#96)
    pub places: Vec<String>,
    /// 좁은 칸의 자세히 보기: 열을 숨기지 않고 옆으로 넘긴다 (ui::details_list). 끄면 유형·크기·날짜 열을 차례로 숨긴다
    pub wide_cols: bool,
    /// 사이드바에서 '모든 공간'(내 PC와 즐겨찾기)을 위에, 이 공간에 고정한 곳을 아래에 둔다 (#125). 끄면 고정한 곳이 위
    /// (예전 파일의 기본. 새로 설치하면 켬, #186). 작업 공간마다가 아니라 창 하나의 설정이다
    pub side_common_first: bool,
    /// 지금 보는 폴더를 사이드바 폴더 트리(Windows)에서 거기까지 펼쳐 보인다 (#149). 예전 파일의 기본은 켬, 새로 설치하면 끔 (#186)
    pub tree_follow: bool,
    /// 최근 위치: 다녀간 폴더를 기록해 시작 화면과 명령 메뉴(Ctrl+K)에 보인다 (#167). 끄면 기록도 멈추고 둘 다에서 숨긴다. 기본은 켬
    pub start_recent: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            theme: "system".into(),
            accent: "blue".into(),
            font: String::new(),
            zoom: 100,
            dates: "relative".into(),
            rail: "left".into(),
            spaces: "rail".into(),
            side_new_tab: true,
            reuse_tab: true,
            places: Vec::new(),
            wide_cols: true,
            side_common_first: false,
            tree_follow: true,
            start_recent: true,
        }
    }
}

impl Look {
    /// 설정 파일(session.txt)이 아직 없을 때, 곧 새로 설치했을 때의 Windows 화면 설정 (#186).
    /// 이미 쓰는 사람의 파일은 줄이 빠져도 `Default`(예전 기본값)로 읽어 지금 모습 그대로 연다. 맥 앱은 `Default`를 쓴다
    pub fn first_run() -> Look {
        Look {
            theme: "light".into(),
            accent: "orange".into(),
            zoom: 110,
            dates: "full".into(),
            spaces: "dropdown".into(),
            places: vec!["downloads".into()],
            side_common_first: true,
            tree_follow: false,
            ..Look::default()
        }
    }
}

/// 새로 설치했을 때 Windows의 자동 미리 보기 카드: 켬 (#186)
pub const FIRST_RUN_AUTO_CARD: bool = true;

/// 이번에 쓸 화면 설정: 설정 파일이 있으면 그 값, 없으면 새로 설치한 것으로 보고 `Look::first_run`
pub fn look_or_first_run(s: Option<&Session>) -> Look {
    s.map_or_else(Look::first_run, |s| s.look.clone())
}

/// 이번에 쓸 자동 미리 보기 카드(Windows): 설정 파일이 있으면 그 값, 없으면 `FIRST_RUN_AUTO_CARD`
pub fn auto_card_or_first_run(s: Option<&Session>) -> bool {
    s.map_or(FIRST_RUN_AUTO_CARD, |s| s.auto_card)
}

pub const HEADER: &str = "sakadu-session 1";
pub const NEW_TAB_SAME: &str = "::same";
/// 새 탭 기본값: 시작 화면
pub const NEW_TAB_START: &str = "::start";
/// 0.4.0까지의 열 너비 기본값 (수정한 날짜, 유형, 크기)
const OLD_DEFAULT_COLS: [f32; 3] = [140.0, 130.0, 84.0];

const FILE: &str = "session.txt";

pub fn file_path() -> Option<PathBuf> {
    crate::util::config_file(FILE)
}

pub fn load() -> Option<Session> {
    crate::util::load_config(FILE, parse)
}

pub fn save(s: &Session) -> std::io::Result<()> {
    crate::util::save_config(FILE, &serialize(s))
}

pub fn serialize(s: &Session) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    if let Some([x, y, w, h]) = s.window {
        out.push_str(&format!("window={x},{y},{w},{h}\n"));
    }
    out.push_str(&format!("maximized={}\n", s.maximized as u8));
    out.push_str(&format!("layout={}\n", s.layout));
    out.push_str(&format!("split={:.4},{:.4}\n", s.split.0, s.split.1));
    out.push_str(&format!("active={}\n", s.active));
    out.push_str(&format!("hidden={}\n", s.show_hidden as u8));
    out.push_str(&format!("preview={}\n", s.preview as u8));
    out.push_str(&format!("autopreview={}\n", s.auto_preview as u8));
    // Windows 0.13.x까지의 "autopreview"는 처음부터 켜져 있던 값이라 사용자가 고른 것인지 알 수 없어, Windows는 새 이름으로 쓴다
    out.push_str(&format!("autocard={}\n", s.auto_card as u8));
    // 0.5.x까지의 "newtab"은 내 PC가 기본이라 사용자가 고른 값인지 알 수 없어, 새 이름으로 쓴다
    out.push_str(&format!("newtab2={}\n", s.new_tab));
    out.push_str(&format!("side={}\nsidew={}\n", s.side, s.side_w));
    if let Some(p) = &s.pin {
        out.push_str(&format!("pin={p}\n"));
    }
    if let Some((vol, idx)) = s.pin_id {
        out.push_str(&format!("pinid={vol}:{idx}\n"));
    }
    // "workspace="는 workspaces.txt의 구분 줄이라 다른 이름을 쓴다
    if let Some(w) = &s.ws {
        out.push_str(&format!("ws={w}\n"));
    }
    // 검색 상자는 한 줄이지만, 붙여넣은 줄바꿈이 남아도 줄 형식이 깨지지 않게 공백으로
    let query: String = s.query.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    if !query.trim().is_empty() {
        out.push_str(&format!("query={query}\n"));
    }
    if s.scope_here {
        out.push_str("scope=here\n");
    }
    if !s.folded.is_empty() {
        out.push_str(&format!("fold={}\n", s.folded.join(",")));
    }
    out.push_str(&format!("theme={}\naccent={}\nfont={}\nzoom={}\ndates={}\n", s.look.theme, s.look.accent, s.look.font, s.look.zoom, s.look.dates));
    out.push_str(&format!("rail={}\n", s.look.rail));
    out.push_str(&format!("spaces={}\n", s.look.spaces));
    out.push_str(&format!("sidenewtab={}\nreusetab={}\n", s.look.side_new_tab as u8, s.look.reuse_tab as u8));
    out.push_str(&format!("places={}\n", s.look.places.join(",")));
    out.push_str(&format!("widecols={}\n", s.look.wide_cols as u8));
    out.push_str(&format!("sidefirst={}\n", if s.look.side_common_first { "common" } else { "pins" }));
    out.push_str(&format!("treefollow={}\n", s.look.tree_follow as u8));
    out.push_str(&format!("startrecent={}\n", s.look.start_recent as u8));
    for r in &s.recent {
        out.push_str(&format!("recent={r}\n"));
    }
    for p in &s.panes {
        out.push_str(&format!(
            "pane=active:{};cols:{},{},{};sort:{},{};view:{}\n",
            p.active, p.cols[0], p.cols[1], p.cols[2], p.sort_key, p.sort_desc as u8, p.view
        ));
        for t in &p.tabs {
            out.push_str("tab=");
            out.push_str(t);
            out.push('\n');
        }
    }
    out
}

pub fn parse(text: &str) -> Option<Session> {
    let lines = crate::util::config_lines(text, HEADER)?;
    let mut s = Session {
        window: None,
        maximized: false,
        layout: 1,
        split: (0.5, 0.5),
        active: 0,
        show_hidden: false,
        preview: false,
        // 이 줄이 없는 예전 세션도 켜진 채로 연다 (맥)
        auto_preview: true,
        auto_card: false,
        new_tab: NEW_TAB_START.to_string(),
        recent: Vec::new(),
        // 0.5.x까지는 즐겨찾기 사이드바가 늘 보였으니, 그 세션은 즐겨찾기 패널을 고정한 채로 연다
        side: "favorites".to_string(),
        side_w: SIDE_W_DEFAULT,
        pin: None,
        pin_id: None,
        ws: None,
        query: String::new(),
        scope_here: false,
        folded: Vec::new(),
        look: Look::default(),
        panes: Vec::new(),
    };
    // 새 형식(newtab2)이 있으면 예전 newtab보다 먼저
    let mut new_tab2: Option<String> = None;
    for line in lines {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key {
            "window" => {
                let v: Vec<i32> = value.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if v.len() == 4 {
                    s.window = Some([v[0], v[1], v[2], v[3]]);
                }
            }
            "maximized" => s.maximized = value == "1",
            "layout" => s.layout = value.parse().unwrap_or(1),
            "split" => {
                if let Some((a, b)) = value.split_once(',') {
                    s.split = (a.parse().unwrap_or(0.5), b.parse().unwrap_or(0.5));
                }
            }
            "active" => s.active = value.parse().unwrap_or(0),
            "hidden" => s.show_hidden = value == "1",
            "preview" => s.preview = value == "1",
            "autopreview" => s.auto_preview = value != "0",
            "autocard" => s.auto_card = value == "1",
            // 예전 기본값(내 PC)은 시작 화면으로 옮긴다. 고른 폴더·"지금 탭과 같은 폴더"는 그대로
            "newtab" => s.new_tab = if value == "::computer" { NEW_TAB_START.to_string() } else { value.to_string() },
            "newtab2" => new_tab2 = Some(value.to_string()),
            "recent" if !value.is_empty() => s.recent.push(value.to_string()),
            "side" => s.side = value.to_string(),
            "sidew" => s.side_w = value.parse::<f32>().ok().filter(|w| w.is_finite()).unwrap_or(SIDE_W_DEFAULT).clamp(SIDE_W_RANGE.0, SIDE_W_RANGE.1),
            "pin" if !value.is_empty() => s.pin = Some(value.to_string()),
            "pinid" => s.pin_id = value.split_once(':').and_then(|(v, i)| Some((v.parse().ok()?, i.parse().ok()?))),
            "ws" if !value.is_empty() => s.ws = Some(value.to_string()),
            "query" => s.query = value.to_string(),
            "scope" => s.scope_here = value == "here",
            "fold" => s.folded = value.split(',').map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect(),
            "theme" => s.look.theme = value.to_string(),
            "accent" => s.look.accent = value.to_string(),
            "font" => s.look.font = value.to_string(),
            "zoom" => s.look.zoom = value.parse::<u32>().unwrap_or(100).clamp(80, 200),
            "dates" => s.look.dates = value.to_string(),
            // 모르는 값은 왼쪽으로
            "rail" => s.look.rail = crate::ui::rail::RailSide::from_key(value.trim()).key().to_string(),
            // 모르는 값은 아이콘 나열로
            "spaces" => s.look.spaces = crate::ui::ws_switch::WsView::from_key(value.trim()).key().to_string(),
            "sidenewtab" => s.look.side_new_tab = value != "0",
            "reusetab" => s.look.reuse_tab = value != "0",
            "widecols" => s.look.wide_cols = value != "0",
            "treefollow" => s.look.tree_follow = value != "0",
            "startrecent" => s.look.start_recent = value != "0",
            // 모르는 값은 고정한 곳이 위
            "sidefirst" => s.look.side_common_first = value.trim() == "common",
            "places" => s.look.places = value.split(',').map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect(),
            "pane" => {
                let mut p = PaneState { tabs: Vec::new(), active: 0, cols: crate::pane::DEFAULT_COLS, sort_key: 0, sort_desc: false, view: 0 };
                for part in value.split(';') {
                    let Some((k, v)) = part.split_once(':') else { continue };
                    let nums: Vec<f32> = v.split(',').filter_map(|n| n.parse().ok()).collect();
                    match k {
                        "active" => p.active = v.parse().unwrap_or(0),
                        // 한 번도 너비를 바꾸지 않은 예전 기본값이면 새 기본값으로 (유형 열이 잘리지 않게)
                        "cols" if nums == OLD_DEFAULT_COLS => p.cols = crate::pane::DEFAULT_COLS,
                        "cols" if nums.len() == 3 => p.cols = [nums[0], nums[1], nums[2]],
                        "sort" if nums.len() == 2 => {
                            p.sort_key = nums[0] as u8;
                            p.sort_desc = nums[1] != 0.0;
                        }
                        "view" => p.view = v.parse().unwrap_or(0),
                        _ => {}
                    }
                }
                s.panes.push(p);
            }
            // 경로에 '='나 ','가 있어도 되도록 나머지 전체를 경로로 본다
            "tab" => {
                if let Some(p) = s.panes.last_mut() {
                    p.tabs.push(value.to_string());
                }
            }
            _ => {}
        }
    }
    if let Some(v) = new_tab2 {
        s.new_tab = v;
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let s = Session {
            window: Some([10, 20, 1280, 800]),
            maximized: true,
            layout: 4,
            split: (0.4, 0.6),
            active: 2,
            show_hidden: true,
            preview: true,
            auto_preview: false,
            auto_card: true,
            new_tab: "D:\\업무".into(),
            recent: vec!["C:\\a=b".into(), "\\\\server\\공유".into()],
            side: "places".into(),
            side_w: 260.0,
            pin: Some("D:\\업무\\견적서=최종.pdf".into()),
            pin_id: Some((0x1234_abcd, 42)),
            ws: Some("월말 정산".into()),
            query: "견적 | 계약서".into(),
            scope_here: true,
            folded: vec!["drives".into()],
            look: Look {
                theme: "dark".into(),
                accent: "green".into(),
                font: "맑은 고딕".into(),
                zoom: 125,
                dates: "full".into(),
                rail: "bottom".into(),
                spaces: "dropdown".into(),
                side_new_tab: false,
                reuse_tab: false,
                places: vec!["desktop".into(), "C:\\".into()],
                wide_cols: false,
                side_common_first: true,
                tree_follow: false,
                start_recent: false,
            },
            panes: vec![
                PaneState {
                    tabs: vec!["C:\\a=b,c".into(), "::computer".into()],
                    active: 1,
                    cols: [150.0, 120.0, 90.0],
                    sort_key: 2,
                    sort_desc: true,
                    view: 1,
                },
                PaneState { tabs: vec!["D:\\".into()], active: 0, cols: crate::pane::DEFAULT_COLS, sort_key: 0, sort_desc: false, view: 0 },
            ],
        };
        assert_eq!(parse(&serialize(&s)), Some(s));
    }

    #[test]
    fn old_autopreview_line_does_not_turn_the_windows_card_on() {
        let s = parse("sakadu-session 1\nautopreview=1").unwrap();
        assert!(s.auto_preview && !s.auto_card);
        let s = parse("sakadu-session 1").unwrap();
        assert!(s.auto_preview, "the Mac card stays on unless it was turned off");
        assert!(!s.auto_card, "the Windows card starts off");
    }

    #[test]
    fn untouched_old_column_widths_move_to_new_default() {
        let s = parse("sakadu-session 1\npane=cols:140,130,84\ntab=C:\\\npane=cols:140,131,84\ntab=C:\\\npane=active:0\ntab=C:\\").unwrap();
        assert_eq!(s.panes[0].cols, crate::pane::DEFAULT_COLS);
        assert_eq!(s.panes[1].cols, [140.0, 131.0, 84.0], "a width the user set stays");
        assert_eq!(s.panes[2].cols, crate::pane::DEFAULT_COLS);
    }

    #[test]
    fn side_names_that_keep_the_panel_open() {
        for open in [SIDE_MAIN, "places", "favorites", "search"] {
            assert!(side_open(open), "{open}");
        }
        for closed in [SIDE_NONE, "", "elsewhere"] {
            assert!(!side_open(closed), "{closed}");
        }
        assert!(side_open(&parse("sakadu-session 1\nlayout=2").unwrap().side), "an old session opens the panel");
    }

    #[test]
    fn old_session_keeps_the_favorites_panel_open() {
        let s = parse("sakadu-session 1\nlayout=2").unwrap();
        assert_eq!(s.side, "favorites");
        assert_eq!(s.side_w, SIDE_W_DEFAULT);
        let s = parse("sakadu-session 1\nside=none\nsidew=9999").unwrap();
        assert_eq!(s.side, "none");
        assert_eq!(s.side_w, SIDE_W_RANGE.1, "an out-of-range width is clamped");
        assert_eq!(parse("sakadu-session 1\nsidew=NaN").unwrap().side_w, SIDE_W_DEFAULT, "a non-number falls back to the default");
    }

    /// 사이드바 여는 방식: 이 줄이 없는 예전 파일도 새 탭·열린 탭으로 가기가 켜진 채로 연다 (#97)
    #[test]
    fn side_open_options_default_on_for_old_files() {
        let s = parse("sakadu-session 1\nlayout=2").unwrap();
        assert!(s.look.side_new_tab && s.look.reuse_tab);
        let s = parse("sakadu-session 1\nsidenewtab=0\nreusetab=0").unwrap();
        assert!(!s.look.side_new_tab && !s.look.reuse_tab);
    }

    /// 열린 폴더까지 펼치기: 이 줄이 없는 예전 파일도 켠 채로 연다 (#149)
    #[test]
    fn tree_follow_defaults_on_for_old_files() {
        assert!(parse("sakadu-session 1\nlayout=2").unwrap().look.tree_follow);
        assert!(!parse("sakadu-session 1\ntreefollow=0").unwrap().look.tree_follow);
    }

    /// 최근 위치 켜고 끄기: 이 줄이 없는 예전 파일도 켠 채로 연다 (#167)
    #[test]
    fn start_recent_defaults_on_for_old_files() {
        assert!(parse("sakadu-session 1\nlayout=2").unwrap().look.start_recent);
        assert!(!parse("sakadu-session 1\nstartrecent=0").unwrap().look.start_recent);
    }

    /// 늘 보일 곳: 예전 파일은 하나도 없이, 빈 줄과 빈 칸은 건너뛴다 (#96)
    #[test]
    fn places_are_empty_for_old_files_and_skip_blanks() {
        assert!(parse("sakadu-session 1\nlayout=2").unwrap().look.places.is_empty());
        assert!(parse("sakadu-session 1\nplaces=").unwrap().look.places.is_empty());
        let s = parse("sakadu-session 1\nplaces=downloads,,D:\\ ").unwrap();
        assert_eq!(s.look.places, vec!["downloads".to_string(), "D:\\".to_string()]);
    }

    /// 레일의 자리: 네 값이 그대로 돌아오고, 이 줄이 없는 예전 파일과 모르는 값은 왼쪽으로 연다
    #[test]
    fn rail_side_round_trips_and_old_files_open_on_the_left() {
        let mut s = parse("sakadu-session 1\nlayout=2").unwrap();
        assert_eq!(s.look.rail, "left", "an old file has no rail line");
        for side in ["left", "right", "top", "bottom"] {
            s.look.rail = side.into();
            let text = serialize(&s);
            assert!(text.contains(&format!("\nrail={side}\n")), "{text}");
            assert_eq!(parse(&text).unwrap().look.rail, side);
        }
        assert_eq!(parse("sakadu-session 1\nrail=middle").unwrap().look.rail, "left");
        assert_eq!(parse("sakadu-session 1\nrail=TOP").unwrap().look.rail, "left");
    }

    /// 사이드바 순서: 두 값이 그대로 돌아오고, 이 줄이 없는 예전 파일과 모르는 값은 고정한 곳이 위
    #[test]
    fn side_order_round_trips_and_old_files_keep_pins_on_top() {
        let mut s = parse("sakadu-session 1\nlayout=2").unwrap();
        assert!(!s.look.side_common_first, "an old file has no sidefirst line");
        for (on, key) in [(true, "common"), (false, "pins")] {
            s.look.side_common_first = on;
            let text = serialize(&s);
            assert!(text.contains(&format!("\nsidefirst={key}\n")), "{text}");
            assert_eq!(parse(&text).unwrap().look.side_common_first, on);
        }
        assert!(!parse("sakadu-session 1\nsidefirst=middle").unwrap().look.side_common_first);
    }

    /// 작업 공간 표시 방식: 세 값이 그대로 돌아오고, 이 줄이 없는 예전 파일과 모르는 값은 아이콘 나열로 연다
    #[test]
    fn spaces_view_round_trips_and_old_files_open_as_the_rail() {
        let mut s = parse("sakadu-session 1\nlayout=2").unwrap();
        assert_eq!(s.look.spaces, "rail", "an old file has no spaces line");
        for view in ["rail", "dropdown", "carousel"] {
            s.look.spaces = view.into();
            let text = serialize(&s);
            assert!(text.contains(&format!("\nspaces={view}\n")), "{text}");
            assert_eq!(parse(&text).unwrap().look.spaces, view);
        }
        assert_eq!(parse("sakadu-session 1\nspaces=tabs").unwrap().look.spaces, "rail");
    }

    #[test]
    fn new_tab_defaults_to_the_start_page() {
        assert_eq!(parse("sakadu-session 1\nlayout=2").unwrap().new_tab, NEW_TAB_START);
        // 0.5.x의 기본값(내 PC)은 시작 화면으로, 고른 값은 그대로
        assert_eq!(parse("sakadu-session 1\nnewtab=::computer").unwrap().new_tab, NEW_TAB_START);
        assert_eq!(parse("sakadu-session 1\nnewtab=D:\\업무").unwrap().new_tab, "D:\\업무");
        assert_eq!(parse("sakadu-session 1\nnewtab=::same").unwrap().new_tab, NEW_TAB_SAME);
        // 새 형식에서 내 PC를 고른 것은 그대로
        assert_eq!(parse("sakadu-session 1\nnewtab2=::computer\nnewtab=::same").unwrap().new_tab, "::computer");
    }

    #[test]
    fn rejects_unknown_header() {
        assert_eq!(parse("something else\nlayout=2"), None);
    }

    /// 새로 설치했을 때(설정 파일 없음)의 기본값은 #186의 표와 같다
    #[test]
    fn first_run_matches_issue_186() {
        let look = look_or_first_run(None);
        assert_eq!(look, Look::first_run());
        // 화면: 테마 밝게, 강조 색 주황, 글꼴 기본(맑은 고딕), 크기 110%, 날짜와 시각, 좁은 칸 가로 스크롤, 드롭박스, Global 먼저
        assert_eq!((look.theme.as_str(), look.accent.as_str(), look.font.as_str(), look.zoom), ("light", "orange", "", 110));
        assert_eq!((look.dates.as_str(), look.wide_cols, look.spaces.as_str(), look.side_common_first), ("full", true, "dropdown", true));
        // 최근 위치 켬, 사이드바: 새 탭에서 켬, 그 탭으로 켬, 열린 폴더까지 펼치기 끔
        assert!(look.start_recent && look.side_new_tab && look.reuse_tab && !look.tree_follow);
        // Global에 늘 보일 곳은 다운로드만
        assert_eq!(look.places, vec!["downloads".to_string()]);
        // 기본: 자동 미리 보기 카드 켬 (새 탭 위치·숨김 항목·미리 보기 창은 App::new가 세션이 없을 때 시작 화면·끔·끔으로 연다)
        assert!(auto_card_or_first_run(None));
    }

    /// 이미 쓰는 사람의 파일은 그대로: v0.22.0이 적은 모양(모든 줄이 예전 기본값)을 읽으면 하나도 바뀌지 않는다 (#186)
    #[test]
    fn existing_file_keeps_its_values() {
        let v022 = "sakadu-session 1\nmaximized=0\nlayout=1\nsplit=0.5000,0.5000\nactive=0\nhidden=0\npreview=0\nautopreview=1\nautocard=0\n\
                    newtab2=::start\nside=places\nsidew=220\ntheme=system\naccent=blue\nfont=\nzoom=100\ntext=gray\ndates=relative\nrail=left\n\
                    spaces=rail\nsidenewtab=1\nreusetab=1\nplaces=\nwidecols=1\nsidefirst=pins\ntreefollow=1\nstartrecent=1\n";
        let s = parse(v022).unwrap();
        assert_eq!(look_or_first_run(Some(&s)), Look::default());
        assert!(look_or_first_run(Some(&s)).places.is_empty(), "an empty places= line stays empty");
        assert!(!auto_card_or_first_run(Some(&s)));
        // 줄이 빠진 더 예전 파일도 새 기본값이 아니라 예전 기본값으로 연다
        let old = parse("sakadu-session 1\nlayout=2").unwrap();
        assert_eq!(look_or_first_run(Some(&old)), Look::default());
        assert!(!auto_card_or_first_run(Some(&old)));
        // 사용자가 고른 값은 그대로
        let picked = parse("sakadu-session 1\ntheme=dark\naccent=green\nzoom=125\nautocard=1\nplaces=desktop").unwrap();
        let look = look_or_first_run(Some(&picked));
        assert_eq!((look.theme.as_str(), look.accent.as_str(), look.zoom, look.places.as_slice()), ("dark", "green", 125, ["desktop".to_string()].as_slice()));
        assert!(auto_card_or_first_run(Some(&picked)));
    }
}
