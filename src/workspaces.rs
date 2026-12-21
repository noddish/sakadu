//! 작업 공간: 이름을 붙여 저장해 둔 화면 (칸 나누기·칸·탭, 사이드 패널, 미리 보기와 고정한 파일, 검색어).
//! 공간마다 색과, 그 공간에만 보이는 고정 목록(폴더·파일)이 있다. 어느 공간에서나 보이는 것은 즐겨찾기(favorites.rs)다.
//! 세션과 같은 줄 형식(session::serialize·parse)을 그대로 써서 %APPDATA%\Sakadu\workspaces.txt 한 파일에 담는다.
//! 색(wscolor=)과 고정(wspin=), 고른 아이콘(wsicon=, ws_icon.rs) 줄은 세션 형식이 모르는 이름이라, 예전 빌드는 건너뛰고 읽는다.
//! 창 위치·화면 설정·최근 위치처럼 작업 공간과 상관없는 값은 들어 있어도 바꿀 때 쓰지 않는다.
//! 작업 공간이 하나라도 있으면 늘 그중 하나가 지금 것이고, 그 작업 공간은 화면을 따라간다:
//! 세션을 저장할 때(창을 닫을 때·설정을 바꿀 때·Windows를 끌 때)와 다른 작업 공간으로 바꿀 때 지금 화면으로 저장된다

use crate::favorites::{self, Favorite};
use crate::pane::Location;
use crate::session::{self, PaneState, Session};
use crate::util;
use std::fmt::Write;
use std::path::PathBuf;

const HEADER: &str = "sakadu-workspaces 1";
/// 이름 길이 (작업 줄 단추에 들어갈 만큼)
const NAME_MAX: usize = 40;

/// 공간에 줄 수 있는 색 (palette::ACCENTS의 키). 새 공간에는 이 순서로 아직 쓰지 않은 색을 준다
pub const COLORS: [&str; 6] = ["blue", "purple", "orange", "green", "pink", "teal"];

/// 칸 사이 나눔 자리의 범위 (Windows 앱이 끌 때 묶는 값과 같다)
pub const SPLIT_RANGE: (f32, f32) = (0.15, 0.85);

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub name: String,
    /// 공간 색 (COLORS 가운데 하나). 비어 있으면 설정의 강조 색을 따른다
    pub color: String,
    /// 사용자가 고른 아이콘의 식별자 (ws_icon.rs). 비어 있으면 기본 그림 (Windows는 가방: ws_icon::DEFAULT_GLYPH)
    pub icon: String,
    /// 이 공간에 고정한 폴더·파일 (사이드바 위쪽에 보인다)
    pub pins: Vec<Favorite>,
    pub state: Session,
}

impl Workspace {
    /// 색과 고른 아이콘, 고정한 것이 없는 새 공간
    pub fn new(name: String, state: Session) -> Workspace {
        Workspace { name, color: String::new(), icon: String::new(), pins: Vec::new(), state }
    }

    /// 고정한 것 가운데 그 경로의 번호
    pub fn pin_index(&self, path: &str) -> Option<usize> {
        self.pins.iter().position(|f| util::eq_path(&f.path, path))
    }

    /// 그 경로를 고정한다 (이미 있으면 그대로). 그 줄의 번호
    pub fn pin(&mut self, path: &str, is_dir: bool) -> usize {
        self.pin_index(path).unwrap_or_else(|| self.append_pin(path, is_dir))
    }

    /// 새로 고정한 줄의 번호. 이미 고정돼 있으면 이름과 순서를 그대로 두고 None
    pub fn pin_new(&mut self, path: &str, is_dir: bool) -> Option<usize> {
        self.pin_index(path).is_none().then(|| self.append_pin(path, is_dir))
    }

    fn append_pin(&mut self, path: &str, is_dir: bool) -> usize {
        self.pins.push(Favorite::new(path, is_dir));
        self.pins.len() - 1
    }

    /// 고정한 줄에 이름을 붙인다 (맥 앱). 빈 이름이면 경로의 끝 이름으로 돌아간다 (즐겨찾기의 name_item과 같다). 바뀌었으면 true
    pub fn name_pin(&mut self, path: &str, name: &str) -> bool {
        let Some(i) = self.pin_index(path) else { return false };
        let name = favorites::display_name(path, name);
        if self.pins[i].name == name {
            return false;
        }
        self.pins[i].name = name;
        true
    }

    /// 고정한 줄을 gap번째 틈에 끌어 놓는다 (맥 앱. 틈은 끄는 줄도 센 번호: gap이 줄 수와 같으면 맨 끝). 자리가 바뀌었으면 true
    pub fn drop_pin(&mut self, path: &str, gap: usize) -> bool {
        let Some(from) = self.pin_index(path) else { return false };
        if gap > self.pins.len() || gap == from || gap == from + 1 {
            return false;
        }
        let f = self.pins.remove(from);
        self.pins.insert(if gap > from { gap - 1 } else { gap }, f);
        true
    }

    /// 고정을 켜고 끈다 (⌃⌘T): 모두 이미 고정돼 있으면 모두 풀고, 아니면 아직 고정하지 않은 것을 고정한다.
    /// 고정했으면 Some(true), 풀었으면 Some(false), 넘긴 것이 없으면 None
    pub fn toggle_pins(&mut self, items: &[(String, bool)]) -> Option<bool> {
        if items.is_empty() {
            return None;
        }
        if items.iter().all(|(p, _)| self.pin_index(p).is_some()) {
            self.pins.retain(|f| !items.iter().any(|(p, _)| util::eq_path(&f.path, p)));
            return Some(false);
        }
        for (path, is_dir) in items {
            self.pin(path, *is_dir);
        }
        Some(true)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Workspaces {
    pub list: Vec<Workspace>,
    /// 지금 작업 공간. 목록이 비어 있지 않으면 늘 Some
    pub current: Option<usize>,
}

/// 화면에서 작업 공간이 따라가는 부분 (맥 앱이 넘긴다): 칸 나누기(ui::Layout::ALL의 번호), 지금 칸, 숨김 항목 보기, 칸마다의 탭·정렬·보기.
/// 칸에 든 열 너비(PaneState.cols)는 보지 않는다: 열 너비는 따로 `cols`로 넘기고, 넘기지 않으면 follow가 있던 값을 그대로 둔다
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub layout: u8,
    pub active: usize,
    pub show_hidden: bool,
    /// 칸 사이 나눔 자리 (세션의 split과 같은 비율). None이면 있던 값을 그대로 둔다
    pub split: Option<(f32, f32)>,
    /// 칸마다의 열 너비 (세션의 cols와 같은 차례: 날짜, 유형, 크기). 그 칸의 것이 없거나 None이면 있던 값을 그대로 둔다
    pub cols: Vec<Option<[f32; 3]>>,
    /// 미리 보기 창 (Alt+P·⌥P): 열려 있는지와 고정한 파일 (세션의 preview·pin과 같다). None이면 있던 값을 그대로 둔다
    pub preview: Option<(bool, Option<String>)>,
    pub panes: Vec<PaneState>,
}

/// follow가 받는 열 너비의 범위 (벗어난 값은 묶는다)
pub const COL_RANGE: (f32, f32) = (40.0, 800.0);

/// 아무것도 열지 않은 화면 (세션 형식의 기본값)
fn blank() -> Session {
    session::parse_body([])
}

impl Workspaces {
    /// 모든 공간의 저장된 칸에 같은 정렬·분류와 보기 형태를 건다 (설정의 '모든 칸에 적용', #177).
    /// 탭·열 너비·지금 칸은 그대로 둔다. 바꾼 칸의 수
    pub fn apply_view(&mut self, sort: crate::pane::Arrange, view: crate::pane::ViewMode) -> usize {
        let mut changed = 0;
        for p in self.list.iter_mut().flat_map(|w| w.state.panes.iter_mut()) {
            let before = (p.sort_key, p.sort_desc, p.view);
            (p.sort_key, p.sort_desc, p.view) = (sort.code(), sort.desc, view.code());
            changed += usize::from(before != (p.sort_key, p.sort_desc, p.view));
        }
        changed
    }

    pub fn current_name(&self) -> Option<&str> {
        self.current().map(|w| w.name.as_str())
    }

    pub fn current(&self) -> Option<&Workspace> {
        self.current.and_then(|c| self.list.get(c))
    }

    pub fn current_mut(&mut self) -> Option<&mut Workspace> {
        self.current.and_then(|c| self.list.get_mut(c))
    }

    /// 새 공간에 줄 색: 아직 쓰지 않은 색. 다 썼으면 가장 적게 쓴 색 (같으면 앞의 것).
    /// 색을 정하지 않은 공간은 설정의 강조 색(default)을 쓰는 것으로 센다 (기본 공간과 같은 색을 주지 않게)
    pub fn next_color(&self, default: &str) -> &'static str {
        let used = |c: &str| self.list.iter().filter(|w| if w.color.is_empty() { default == c } else { w.color == c }).count();
        COLORS.into_iter().min_by_key(|c| used(c)).unwrap_or(COLORS[0])
    }

    /// 공간이 하나도 없으면 지금 화면으로 '기본' 공간을 만든다 (레일에는 늘 지금 공간이 있다).
    /// 색은 비워 둬서 설정의 강조 색을 그대로 따른다. 만들었으면 true
    pub fn ensure_one(&mut self, state: impl FnOnce() -> Session) -> bool {
        if !self.list.is_empty() {
            return false;
        }
        self.list.push(Workspace::new("기본".to_string(), state()));
        self.current = Some(0);
        true
    }

    /// 공간 i를 지운다 (마지막 하나는 지우지 않는다). 지금 공간이 바뀌었으면(지금 것을 지웠으면) true
    pub fn remove(&mut self, i: usize) -> bool {
        if self.list.len() <= 1 || i >= self.list.len() {
            return false;
        }
        self.list.remove(i);
        match self.current {
            Some(c) if c == i => {
                self.current = Some(i.min(self.list.len() - 1));
                true
            }
            Some(c) if c > i => {
                self.current = Some(c - 1);
                false
            }
            _ => false,
        }
    }

    /// 공간 from을 자리 to로 옮긴다 (to는 옮긴 뒤의 자리). 지금 공간은 같은 공간을 따라간다. 옮겼으면 true
    pub fn move_space(&mut self, from: usize, to: usize) -> bool {
        let n = self.list.len();
        if from >= n || to >= n || from == to {
            return false;
        }
        let w = self.list.remove(from);
        self.list.insert(to, w);
        self.current = self.current.map(|c| moved_index(c, from, to));
        true
    }

    /// 지금 공간에 지금 화면을 적는다 (맥 앱. 공간이 하나도 없으면 '기본'을 만든다).
    /// 화면이 넘기지 않는 값(열 너비, 미리 보기, 검색어. 나눔 자리는 넘기지 않았을 때)은 그 공간에 있던 그대로 둔다
    pub fn follow(&mut self, screen: &Screen) {
        self.ensure_one(blank);
        if self.current.is_none_or(|c| c >= self.list.len()) {
            self.current = Some(0);
        }
        let Some(w) = self.current_mut() else { return };
        let s = &mut w.state;
        // 열 너비: 화면이 넘긴 것(숫자가 아니면 받지 않는다)이 먼저, 없으면 있던 값
        let given = |i: usize| screen.cols.get(i).copied().flatten().filter(|c| c.iter().all(|w| w.is_finite())).map(|c| c.map(|w| w.clamp(COL_RANGE.0, COL_RANGE.1)));
        let panes: Vec<PaneState> = screen.panes.iter().enumerate().map(|(i, p)| PaneState { cols: given(i).unwrap_or_else(|| s.panes.get(i).map_or(p.cols, |old| old.cols)), ..p.clone() }).collect();
        s.layout = screen.layout.min(4);
        s.active = screen.active.min(panes.len().saturating_sub(1));
        s.show_hidden = screen.show_hidden;
        if let Some((x, y)) = screen.split.filter(|(x, y)| x.is_finite() && y.is_finite()) {
            s.split = (x.clamp(SPLIT_RANGE.0, SPLIT_RANGE.1), y.clamp(SPLIT_RANGE.0, SPLIT_RANGE.1));
        }
        s.panes = panes;
        if let Some((on, pin)) = &screen.preview {
            // 고정은 열려 있을 때만 (Windows와 같다). 다른 파일이면 파일 번호(Windows의 것)는 버린다
            let pin = pin.clone().filter(|p| *on && !p.is_empty());
            if pin != s.pin {
                s.pin_id = None;
            }
            s.preview = *on;
            s.pin = pin;
        }
    }

    /// 공간 i의 색을 고른다 (COLORS 가운데 하나, 빈 글자면 설정의 강조 색을 따른다). 바꿨으면 true
    pub fn set_color(&mut self, i: usize, color: &str) -> bool {
        if !color.is_empty() && !COLORS.contains(&color) {
            return false;
        }
        match self.list.get_mut(i) {
            Some(w) if w.color != color => {
                w.color = color.to_string();
                true
            }
            _ => false,
        }
    }

    /// 공간 i로 바꾼다 (화면은 부르는 쪽이 먼저 follow로 적어 둔다). 바꿨으면 true
    pub fn switch(&mut self, i: usize) -> bool {
        if i >= self.list.len() || self.current == Some(i) {
            return false;
        }
        self.current = Some(i);
        true
    }

    /// 지금 화면으로 새 공간을 만들어 그리로 옮긴다 (예전 맥 시제품의 new_workspace와 같다). 그 공간의 번호.
    /// 이름은 title(지금 폴더 이름. 비면 "작업 공간 N", 겹치면 번호를 붙인다), 색은 아직 쓰지 않은 색
    pub fn add(&mut self, title: &str, default_color: &str) -> usize {
        let title = clean_name(title);
        let base = if title.is_empty() { format!("Workspace {}", self.list.len() + 1) } else { title };
        let state = self.current().map_or_else(blank, |w| w.state.clone());
        let mut ws = Workspace::new(self.unique_name(&base, None), state);
        ws.color = self.next_color(default_color).to_string();
        self.list.push(ws);
        self.current = Some(self.list.len() - 1);
        self.list.len() - 1
    }

    /// 공간 i의 이름을 고친다 (예전 맥 시제품의 commit_rename과 같다). 비었거나 그대로면 두고, 다른 공간과 겹치면 번호를 붙인다. 고쳤으면 true
    pub fn rename(&mut self, i: usize, text: &str) -> bool {
        let name = clean_name(text);
        if i >= self.list.len() || name.is_empty() || self.list[i].name == name {
            return false;
        }
        self.list[i].name = self.unique_name(&name, Some(i));
        true
    }

    /// 시작할 때 (예전 맥 시제품의 open_saved와 같은 규칙): 지난번 화면(세션)이 지금 공간의 것이면 그 화면이 마지막으로 본 모습이다.
    /// 공간이 하나도 없으면 지난번 화면이 '기본' 공간이 된다. 숨김 항목 보기는 작업 공간과 상관없이 지난번 값을 따른다
    pub fn opening(&mut self, session: Option<&Session>) {
        let Some(s) = session else { return };
        if self.list.is_empty() {
            self.ensure_one(|| s.clone());
            return;
        }
        if self.current.is_none_or(|c| c >= self.list.len()) {
            self.current = Some(0);
        }
        let same = s.ws.as_deref() == self.current_name();
        if let Some(w) = self.current_mut() {
            if same {
                w.state = s.clone();
            } else {
                w.state.show_hidden = s.show_hidden;
            }
        }
    }

    /// 세션 파일에 적을 지금 화면: 지금 공간의 화면에, 작업 공간과 상관없는 값(창 자리, 모양, 새 탭, 최근 위치, 왼쪽 패널)은 base 그대로
    pub fn session(&self, base: Option<&Session>) -> Option<Session> {
        let w = self.current()?;
        let mut s = w.state.clone();
        if let Some(b) = base {
            s.window = b.window;
            s.maximized = b.maximized;
            s.auto_preview = b.auto_preview;
            s.new_tab = b.new_tab.clone();
            s.recent = b.recent.clone();
            s.side = b.side.clone();
            s.side_w = b.side_w;
            s.folded = b.folded.clone();
            s.look = b.look.clone();
        }
        s.ws = Some(w.name.clone());
        Some(s)
    }

    /// 겹치지 않는 이름. 같은 이름이 있으면 뒤에 " 2", " 3"…을 붙인다. skip은 이름을 바꾸는 그 작업 공간
    pub fn unique_name(&self, base: &str, skip: Option<usize>) -> String {
        let taken = |n: &str| self.list.iter().enumerate().any(|(i, w)| Some(i) != skip && w.name.eq_ignore_ascii_case(n));
        if !taken(base) {
            return base.to_string();
        }
        // 번호를 붙여도 길이 제한 안에 들게 앞부분을 줄인다 (저장할 때 잘려 같은 이름이 되지 않게)
        (2..)
            .map(|k| {
                let suffix = format!(" {k}");
                let head: String = base.chars().take(NAME_MAX.saturating_sub(suffix.chars().count())).collect();
                format!("{}{suffix}", head.trim_end())
            })
            .find(|n| !taken(n))
            .unwrap_or_default()
    }
}

/// 이름으로 쓸 수 있게: 앞뒤 공백·줄바꿈을 없애고 길이를 줄인다. 비면 빈 문자열
// 목록에서 from을 빼 to에 넣었을 때 원래 i번이 가는 자리
pub fn moved_index(i: usize, from: usize, to: usize) -> usize {
    if i == from {
        to
    } else if from < i && i <= to {
        i - 1
    } else if to <= i && i < from {
        i + 1
    } else {
        i
    }
}

pub fn clean_name(s: &str) -> String {
    let one_line: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    one_line.trim().chars().take(NAME_MAX).collect::<String>().trim_end().to_string()
}

const FILE: &str = "workspaces.txt";

pub fn file_path() -> Option<PathBuf> {
    crate::util::config_file(FILE)
}

/// 알아보지 못한 파일은 사본을 남긴다: 곧 기본 공간 하나로 새로 쓰기 때문이다
pub fn load() -> Workspaces {
    crate::util::load_config(FILE, parse).unwrap_or_default()
}

pub fn save(w: &Workspaces) -> std::io::Result<()> {
    crate::util::save_config(FILE, &serialize(w))
}

/// 맥 앱의 저장: 작업 공간 파일과, 지금 공간의 화면을 담은 세션 파일을 함께 쓴다 (예전 맥 시제품이 끝낼 때 하던 것과 같다).
/// 이 앱이 처음 고쳐 쓰기 전의 두 파일은 한 번만 옆에 남긴다 ("workspaces.before-mac-app.txt")
pub fn save_with_session(w: &Workspaces, base: Option<&Session>) -> std::io::Result<()> {
    let path = file_path().ok_or_else(|| std::io::Error::other("APPDATA 없음"))?;
    let session_path = session::file_path().ok_or_else(|| std::io::Error::other("APPDATA 없음"))?;
    for p in [&path, &session_path] {
        if !util::keep_first(p, "before-mac-app") {
            return Err(std::io::Error::other("전에 쓰던 설정 파일의 사본을 남기지 못했어요"));
        }
    }
    util::write_config(&path, &serialize(w))?;
    match w.session(base) {
        Some(s) => util::write_config(&session_path, &session::serialize(&s)),
        None => Ok(()),
    }
}

pub fn serialize(w: &Workspaces) -> String {
    let mut out = format!("{HEADER}\n");
    if let Some(c) = w.current {
        writeln!(out, "current={c}").unwrap();
    }
    for ws in &w.list {
        writeln!(out, "workspace={}", clean_name(&ws.name)).unwrap();
        if COLORS.contains(&ws.color.as_str()) {
            writeln!(out, "wscolor={}", ws.color).unwrap();
        }
        if crate::ws_icon::valid_id(&ws.icon) {
            writeln!(out, "wsicon={}", ws.icon).unwrap();
        }
        // 경로를 맨 뒤에 둔다 (경로에 탭이 있어도 되게). 이름의 탭·줄바꿈은 공백으로
        for f in &ws.pins {
            writeln!(out, "wspin={}\t{}\t{}", if f.is_dir { "dir" } else { "file" }, favorites::clean_name(&f.name), f.path).unwrap();
        }
        session::write_body(&mut out, &ws.state);
    }
    out
}

pub fn parse(text: &str) -> Option<Workspaces> {
    let mut lines = crate::util::config_lines(text, HEADER)?.peekable();
    let mut current = None;
    let mut list = Vec::new();
    let mut body = Vec::new();
    // current는 첫 번째 workspace 앞에서만 읽는다
    while let Some(line) = lines.next_if(|l| !l.starts_with("workspace=")) {
        if let Some(v) = line.strip_prefix("current=") {
            current = v.trim().parse::<usize>().ok();
        }
    }
    while let Some(line) = lines.next() {
        let name = clean_name(line.strip_prefix("workspace=")?);
        let mut color = String::new();
        let mut icon = String::new();
        let mut pins = Vec::new();
        body.clear();
        while let Some(line) = lines.next_if(|l| !l.starts_with("workspace=")) {
            if let Some(c) = line.strip_prefix("wscolor=") {
                color = if COLORS.contains(&c.trim()) { c.trim().to_string() } else { String::new() };
            } else if let Some(v) = line.strip_prefix("wsicon=") {
                // 식별자로 쓸 수 없는 값은 버린다 (기본 그림으로 보인다)
                icon = if crate::ws_icon::valid_id(v.trim()) { v.trim().to_string() } else { String::new() };
            } else if let Some(p) = line.strip_prefix("wspin=") {
                let mut parts = p.splitn(3, '\t');
                if let (Some(kind), Some(name), Some(path)) = (parts.next(), parts.next(), parts.next()) {
                    // 같은 경로가 두 번 적혀 있으면 처음 것만
                    if !path.trim().is_empty() && !pins.iter().any(|f: &Favorite| util::eq_path(&f.path, path)) {
                        let name = if name.trim().is_empty() { favorites::default_name(path) } else { name.to_string() };
                        pins.push(Favorite { name, path: path.to_string(), is_dir: kind != "file" });
                    }
                }
            } else {
                body.push(line);
            }
        }
        if !name.is_empty() {
            list.push(Workspace { name, color, icon, pins, state: session::parse_body(body.iter().copied()) });
        }
    }
    let current = if list.is_empty() { None } else { Some(current.filter(|c| *c < list.len()).unwrap_or(0)) };
    Some(Workspaces { list, current })
}

/// 메뉴에 이름과 함께 보일 한 줄 요약: "두 칸 · 리뉴얼 · 검색 ‘견적’ · 고정 미리 보기"
pub fn summary(s: &Session) -> String {
    // session.layout은 app::Layout::ALL의 번호 (한 칸, 좌우 두 칸, 위아래 두 칸, 세 칸, 네 칸)
    let panes = match s.layout {
        0 => "한 칸",
        1 | 2 => "두 칸",
        3 => "세 칸",
        _ => "네 칸",
    };
    let mut parts = vec![panes.to_string()];
    if let Some(p) = s.panes.get(s.active).or(s.panes.first()) {
        if let Some(t) = p.tabs.get(p.active.min(p.tabs.len().saturating_sub(1))) {
            parts.push(Location::from_session(t).title());
        }
    }
    if s.side == "search" && !s.query.trim().is_empty() {
        parts.push(format!("검색 ‘{}’", s.query.trim()));
    }
    if s.preview {
        parts.push(if s.pin.is_some() { "고정 미리 보기" } else { "미리 보기" }.to_string());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 공간을 끌어 옮기면 순서가 바뀌고, 지금 공간은 같은 공간을 따라간다
    #[test]
    fn moving_a_space_keeps_the_current_one() {
        let mut w = Workspaces::default();
        for n in ["A", "B", "C", "D"] {
            w.list.push(Workspace::new(n.to_string(), state(0, &["C:\\"], "", "", None)));
        }
        w.current = Some(1); // B
        assert!(w.move_space(0, 2)); // A를 C 뒤로
        assert_eq!(w.list.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["B", "C", "A", "D"]);
        assert_eq!(w.current_name(), Some("B"));
        assert!(w.move_space(3, 0)); // D를 맨 앞으로
        assert_eq!(w.list.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["D", "B", "C", "A"]);
        assert_eq!(w.current_name(), Some("B"));
        assert!(w.move_space(1, 3)); // 지금 공간(B)을 맨 뒤로
        assert_eq!(w.current_name(), Some("B"));
        assert!(!w.move_space(1, 1) && !w.move_space(9, 0));
        for (from, to) in [(0, 3), (3, 0), (1, 2), (2, 1)] {
            let order: Vec<usize> = (0..4).map(|i| moved_index(i, from, to)).collect();
            let mut sorted = order.clone();
            sorted.sort();
            assert_eq!(sorted, [0, 1, 2, 3], "{from}->{to}: {order:?}");
        }
    }

    fn state(layout: u8, tabs: &[&str], side: &str, query: &str, pin: Option<&str>) -> Session {
        let mut s = session::parse(&format!("{}\nlayout={layout}\npane=active:0\n{}", session::HEADER, tabs.iter().map(|t| format!("tab={t}")).collect::<Vec<_>>().join("\n"))).unwrap();
        s.side = side.into();
        s.query = query.into();
        s.preview = pin.is_some();
        s.pin = pin.map(String::from);
        s
    }

    fn pane(tabs: &[&str], active: usize, sort: (u8, bool), view: u8) -> PaneState {
        PaneState { tabs: tabs.iter().map(|t| t.to_string()).collect(), active, cols: crate::pane::DEFAULT_COLS, sort_key: sort.0, sort_desc: sort.1, view }
    }

    /// 모든 칸에 적용 (#177): 모든 공간의 모든 칸의 정렬·보기만 바뀌고, 탭·열 너비·지금 칸은 그대로
    #[test]
    fn apply_view_sets_every_pane_of_every_space() {
        use crate::group::GroupKey;
        use crate::pane::{Arrange, OrderKey, ViewMode};
        let mut a = state(2, &["C:\\a"], "places", "", None);
        a.panes = vec![pane(&["C:\\a", "C:\\b"], 1, (0, false), 0), pane(&["D:\\"], 0, (3, true), 1)];
        a.panes[0].cols = [111.0, 122.0, 133.0];
        let mut b = state(1, &["E:\\"], "places", "", None);
        b.panes = vec![pane(&["E:\\"], 0, (1, true), 6)];
        let mut ws = Workspaces { list: vec![Workspace::new("A".into(), a), Workspace::new("B".into(), b)], current: Some(0) };
        let sort = Arrange { key: OrderKey::Modified, desc: true, group: GroupKey::Type };
        assert_eq!(ws.apply_view(sort, ViewMode::Tree), 3);
        for p in ws.list.iter().flat_map(|w| w.state.panes.iter()) {
            assert_eq!((Arrange::from_code(p.sort_key, p.sort_desc), ViewMode::from_code(p.view)), (sort, ViewMode::Tree));
        }
        let first = &ws.list[0].state.panes[0];
        assert_eq!((first.tabs.len(), first.active, first.cols), (2, 1, [111.0, 122.0, 133.0]));
        // 이미 같은 값이면 바뀐 칸이 없다
        assert_eq!(ws.apply_view(sort, ViewMode::Tree), 0);
    }

    /// 고정한 줄의 이름과 순서 (맥 앱의 사이드바)
    #[test]
    fn pin_new_preserves_an_existing_label() {
        let mut w = Workspace::new("일".into(), blank());
        assert_eq!(w.pin_new("C:\\Docs", true), Some(0));
        assert!(w.name_pin("C:\\Docs", " 자료 "));
        assert_eq!(w.pin_new("c:\\docs", false), None);
        assert_eq!(w.pins.len(), 1);
        assert!(w.pins[0].is_dir);
        assert_eq!(w.pins[0].name, "자료");
    }

    #[test]
    fn workspace_bodies_are_read_independently() {
        let text = format!("{HEADER}\r\ncurrent=1\r\nworkspace=A\r\npane=cols:90,88,60;sort:3,1\r\ntab=a=b\r\nworkspace=B\r\ncurrent=0\r\npane=cols:4,5,6,7;sort:1,2,3\r\ntab=가,나");
        let w = parse(&text).unwrap();
        assert_eq!(w.current, Some(1));
        let a = &w.list[0].state.panes[0];
        let b = &w.list[1].state.panes[0];
        assert_eq!((a.cols, a.sort_key, a.sort_desc), ([90.0, 88.0, 60.0], 3, true));
        assert_eq!((b.cols, b.sort_key, b.sort_desc), (crate::pane::DEFAULT_COLS, 0, false));
        assert_eq!(a.tabs, ["a=b"]);
        assert_eq!(b.tabs, ["가,나"]);
        assert_eq!(parse(&serialize(&w)), Some(w));
    }

    #[test]
    fn pins_take_names_and_move() {
        let os = crate::util::test_path;
        let mut w = Workspace::new("일".into(), blank());
        for p in ["/a/가", "/a/나", "/a/다"] {
            w.pin(&os(p), true);
        }
        let names = |w: &Workspace| w.pins.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert!(w.name_pin(&os("/a/나"), " 자료\t모음 ") && !w.name_pin(&os("/a/나"), "자료 모음") && !w.name_pin(&os("/a/없음"), "x"));
        assert_eq!(names(&w), ["가", "자료 모음", "다"]);
        assert!(w.name_pin(&os("/a/나"), "  ") && !w.name_pin(&os("/a/나"), ""), "빈 이름이면 경로의 끝 이름");
        assert_eq!(names(&w), ["가", "나", "다"]);
        // 틈은 끄는 줄도 센 번호: 제자리(그 줄의 위·아래 틈)와 없는 틈은 그대로
        assert!(!w.drop_pin(&os("/a/가"), 0) && !w.drop_pin(&os("/a/가"), 1) && !w.drop_pin(&os("/a/가"), 4) && !w.drop_pin(&os("/a/없음"), 0));
        assert!(w.drop_pin(&os("/a/가"), 3));
        assert_eq!(names(&w), ["나", "다", "가"]);
        assert!(w.drop_pin(&os("/a/가"), 1));
        assert_eq!(names(&w), ["나", "가", "다"]);
        assert!(w.drop_pin(&os("/a/다"), 0));
        assert_eq!(names(&w), ["다", "나", "가"]);
    }

    /// 지금 화면을 따라간다: 공간이 없으면 '기본'이 생기고, 화면이 넘기지 않는 값(열 너비, 고정, 미리 보기)과 다른 공간은 그대로다
    #[test]
    fn the_current_space_follows_the_screen() {
        let mut w = Workspaces::default();
        let screen = Screen { layout: 2, active: 1, show_hidden: true, split: None, cols: Vec::new(), preview: None, panes: vec![pane(&["/a", "/b"], 1, (1, true), 5), pane(&["/c"], 0, (0, false), 4)] };
        w.follow(&screen);
        assert_eq!((w.list.len(), w.current_name()), (1, Some("기본")));
        let s = &w.list[0].state;
        assert_eq!((s.layout, s.active, s.show_hidden, &s.panes), (2, 1, true, &screen.panes));
        assert_eq!(parse(&serialize(&w)).unwrap(), w, "저장한 것을 읽으면 같다");

        let mut w = Workspaces { list: vec![Workspace::new("일".into(), state(1, &["/x"], "main", "", Some("/x/p.pdf"))), Workspace::new("집".into(), state(0, &["/y"], "main", "", None))], current: Some(0) };
        w.list[0].state.panes[0].cols = [111.0, 122.0, 133.0];
        w.list[0].state.split = (0.3, 0.6);
        w.list[0].pin("/x/자료", true);
        let home = w.list[1].clone();
        w.follow(&Screen { layout: 9, active: 7, show_hidden: false, split: None, cols: Vec::new(), preview: None, panes: vec![pane(&["/z"], 0, (3, false), 1)] });
        let s = &w.list[0].state;
        assert_eq!((s.layout, s.active), (4, 0), "범위를 벗어난 값은 맞춘다");
        assert_eq!((s.panes[0].tabs.as_slice(), s.panes[0].cols, s.panes[0].sort_key, s.panes[0].view), (["/z".to_string()].as_slice(), [111.0, 122.0, 133.0], 3, 1));
        assert_eq!((s.split, s.preview, s.pin.as_deref(), w.list[0].pins.len()), ((0.3, 0.6), true, Some("/x/p.pdf"), 1));
        assert_eq!(w.list[1], home);
        // 나눔 자리를 넘기면 그것을 적는다 (끝에 너무 붙은 값은 묶는다)
        w.follow(&Screen { layout: 4, active: 0, show_hidden: false, split: Some((0.02, 0.7)), cols: Vec::new(), preview: None, panes: vec![pane(&["/z"], 0, (3, false), 1)] });
        assert_eq!(w.list[0].state.split, (0.15, 0.7));
        w.follow(&Screen { layout: 4, active: 0, show_hidden: false, split: Some((f32::NAN, 0.5)), cols: Vec::new(), preview: None, panes: vec![pane(&["/z"], 0, (3, false), 1)] });
        assert_eq!(w.list[0].state.split, (0.15, 0.7), "숫자가 아닌 값은 받지 않는다");
        // 열 너비를 넘기면 그 칸의 것을 적는다 (벗어난 값은 묶고, 넘기지 않은 칸과 숫자가 아닌 값은 있던 그대로)
        let two = vec![pane(&["/z"], 0, (3, false), 1), pane(&["/y"], 0, (0, false), 0)];
        w.follow(&Screen { layout: 1, active: 0, show_hidden: false, split: None, cols: vec![None, Some([100.0, 5.0, 9000.0])], preview: None, panes: two.clone() });
        assert_eq!((w.list[0].state.panes[0].cols, w.list[0].state.panes[1].cols), ([111.0, 122.0, 133.0], [100.0, COL_RANGE.0, COL_RANGE.1]));
        w.follow(&Screen { layout: 1, active: 0, show_hidden: false, split: None, cols: vec![Some([90.0, 91.0, 92.0]), Some([f32::NAN, 50.0, 50.0])], preview: None, panes: two });
        assert_eq!((w.list[0].state.panes[0].cols, w.list[0].state.panes[1].cols), ([90.0, 91.0, 92.0], [100.0, COL_RANGE.0, COL_RANGE.1]));
        assert_eq!(parse(&serialize(&w)).unwrap(), w, "열 너비도 저장한 것을 읽으면 같다");
        w.follow(&Screen { layout: 4, active: 0, show_hidden: false, split: None, cols: Vec::new(), preview: None, panes: vec![pane(&["/z"], 0, (3, false), 1)] });
        // 색: 정해 둔 색과 빈 글자(강조 색을 따른다)만 받는다
        assert!(w.set_color(1, "green") && !w.set_color(1, "green") && !w.set_color(1, "red") && !w.set_color(9, "blue"));
        assert_eq!(w.list[1].color, "green");
        assert!(w.set_color(1, "") && w.list[1].color.is_empty());
    }

    /// 미리 보기 창: 넘기면 열림과 고정한 파일을 적는다 (닫혀 있으면 고정도 없다. 다른 파일이면 Windows의 파일 번호를 버린다)
    #[test]
    fn the_preview_pane_follows_the_screen_when_given() {
        let mut w = Workspaces { list: vec![Workspace::new("일".into(), state(1, &["/x"], "main", "", Some("/x/p.pdf")))], current: Some(0) };
        w.list[0].state.pin_id = Some((7, 9));
        let at = |preview| Screen { layout: 0, active: 0, show_hidden: false, split: None, cols: Vec::new(), preview, panes: vec![pane(&["/x"], 0, (0, false), 0)] };
        w.follow(&at(Some((true, Some("/x/p.pdf".into())))));
        let s = &w.list[0].state;
        assert_eq!((s.preview, s.pin.as_deref(), s.pin_id), (true, Some("/x/p.pdf"), Some((7, 9))), "같은 파일이면 번호를 둔다");
        w.follow(&at(Some((true, Some("/x/q.png".into())))));
        let s = &w.list[0].state;
        assert_eq!((s.preview, s.pin.as_deref(), s.pin_id), (true, Some("/x/q.png"), None));
        w.follow(&at(Some((false, Some("/x/q.png".into())))));
        let s = &w.list[0].state;
        assert_eq!((s.preview, s.pin.as_deref()), (false, None), "닫혀 있으면 고정도 없다");
        w.follow(&at(Some((true, Some(String::new())))));
        assert_eq!((w.list[0].state.preview, w.list[0].state.pin.as_deref()), (true, None));
        w.follow(&at(None));
        assert_eq!((w.list[0].state.preview, w.list[0].state.pin.as_deref()), (true, None), "넘기지 않으면 그대로");
        assert_eq!(parse(&serialize(&w)).unwrap(), w);
    }

    /// 고정 켜고 끄기: 하나라도 고정하지 않은 것이 있으면 고정하고(이미 있는 것은 그대로), 모두 고정돼 있으면 푼다
    #[test]
    fn pins_toggle_together() {
        let mut w = Workspace::new("일".into(), state(0, &["/x"], "main", "", None));
        let items = |v: &[(&str, bool)]| v.iter().map(|(p, d)| (crate::util::test_path(p), *d)).collect::<Vec<_>>();
        assert_eq!(w.toggle_pins(&[]), None);
        assert_eq!(w.toggle_pins(&items(&[("/x/자료", true)])), Some(true));
        assert_eq!(w.toggle_pins(&items(&[("/x/자료", true), ("/x/견적.pdf", false)])), Some(true));
        assert_eq!(w.pins.iter().map(|f| (f.name.as_str(), f.is_dir)).collect::<Vec<_>>(), [("자료", true), ("견적.pdf", false)]);
        assert_eq!(w.toggle_pins(&items(&[("/x/견적.pdf", false)])), Some(false));
        assert_eq!(w.pins.len(), 1);
        assert_eq!(w.toggle_pins(&items(&[("/x/자료", true)])), Some(false));
        assert!(w.pins.is_empty());
    }

    /// 새 공간은 지금 화면을 들고 생기고 그리로 옮겨 간다. 이름은 겹치지 않게, 색은 아직 쓰지 않은 것
    #[test]
    fn a_new_space_starts_from_the_current_screen() {
        let mut w = Workspaces { list: vec![Workspace::new("일".into(), state(1, &["/x"], "main", "", None))], current: Some(0) };
        assert_eq!(w.add("일", "system"), 1);
        assert_eq!((w.current, w.list[1].name.as_str(), w.list[1].color.as_str()), (Some(1), "일 2", COLORS[0]));
        assert_eq!(w.list[1].state, w.list[0].state);
        assert_eq!(w.add("  ", "system"), 2);
        assert_eq!((w.list[2].name.as_str(), w.list[2].color.as_str()), ("Workspace 3", COLORS[1]));
        assert!(w.switch(0) && !w.switch(0) && !w.switch(9));
        assert_eq!(w.current, Some(0));
        let mut empty = Workspaces::default();
        assert_eq!((empty.add("홈", "system"), empty.current_name()), (0, Some("홈")));
        // 이름 고치기: 비었거나 그대로면 두고, 겹치면 번호를 붙인다
        assert!(w.rename(1, "  사진\n선별 ") && w.list[1].name == "사진 선별");
        assert!(!w.rename(1, "   ") && !w.rename(1, "사진 선별") && !w.rename(9, "가"));
        assert!(w.rename(2, "일") && w.list[2].name == "일 2");
    }

    /// 시작할 때: 세션이 지금 공간의 것이면 그 화면으로, 다른 공간의 것이면 숨김 항목 보기만, 공간이 없으면 세션이 '기본' 공간이 된다
    #[test]
    fn opening_takes_the_last_screen_of_the_same_space() {
        let two = || Workspaces { list: vec![Workspace::new("일".into(), state(1, &["/x"], "main", "", None)), Workspace::new("집".into(), state(0, &["/y"], "main", "", None))], current: Some(1) };
        let mut last = state(3, &["/last"], "main", "", None);
        last.show_hidden = true;
        last.ws = Some("집".into());
        let mut w = two();
        w.opening(Some(&last));
        assert_eq!(w.list[1].state, last);
        assert_eq!(w.list[0], two().list[0]);

        last.ws = Some("일".into());
        let mut w = two();
        w.opening(Some(&last));
        assert_eq!((w.list[1].state.layout, w.list[1].state.panes[0].tabs[0].as_str(), w.list[1].state.show_hidden), (0, "/y", true));

        let mut w = Workspaces::default();
        w.opening(Some(&last));
        assert_eq!((w.current_name(), w.list[0].state.layout), (Some("기본"), 3));
        let mut w = two();
        w.opening(None);
        assert_eq!(w, two());
    }

    /// 세션 파일에 적을 화면: 지금 공간의 화면과 그 이름, 작업 공간과 상관없는 값은 전에 있던 세션 그대로
    #[test]
    fn the_session_carries_the_current_screen_and_keeps_app_wide_values() {
        let w = Workspaces { list: vec![Workspace::new("일".into(), state(1, &["/x"], "main", "", None))], current: Some(0) };
        let mut base = state(4, &["/old"], "favorites", "", None);
        base.window = Some([1, 2, 3, 4]);
        base.recent = vec!["/r".into()];
        base.new_tab = session::NEW_TAB_SAME.into();
        base.look.theme = "dark".into();
        let s = w.session(Some(&base)).unwrap();
        assert_eq!((s.layout, s.panes[0].tabs[0].as_str(), s.ws.as_deref()), (1, "/x", Some("일")));
        assert_eq!((s.window, s.recent.as_slice(), s.new_tab.as_str(), s.look.theme.as_str(), s.side.as_str()), (Some([1, 2, 3, 4]), ["/r".to_string()].as_slice(), session::NEW_TAB_SAME, "dark", "favorites"));
        assert_eq!(w.session(None).unwrap().ws.as_deref(), Some("일"));
        assert_eq!(Workspaces::default().session(None), None);
    }

    #[test]
    fn round_trip_keeps_names_states_and_current() {
        let pin = |name: &str, path: &str, is_dir: bool| Favorite { name: name.into(), path: path.into(), is_dir };
        let w = Workspaces {
            list: vec![
                Workspace {
                    name: "월말 정산".into(),
                    color: "purple".into(),
                    icon: "00a1b2c3d4e5f607".into(),
                    pins: vec![pin("리뉴얼", "D:\\업무\\리뉴얼", true), pin("견적서 = 최종", "D:\\업무\\견적서=최종.pdf", false)],
                    state: state(1, &["D:\\업무\\리뉴얼", "::start"], "search", "견적", Some("D:\\업무\\견적서.pdf")),
                },
                Workspace::new("사진 선별".into(), state(3, &["E:\\사진=2026"], "places", "", None)),
            ],
            current: Some(1),
        };
        let text = serialize(&w);
        assert_eq!(text.matches("wsicon=").count(), 1, "only the space with an icon gets the line: {text}");
        assert_eq!(parse(&text), Some(w));
    }

    /// 아이콘 줄이 없는 예전 파일은 그대로 읽히고(기본 그림), 그대로 다시 쓰인다. 색·탭·고정은 아이콘 줄이 있든 없든 같다
    #[test]
    fn the_icon_line_is_optional_and_leaves_the_rest_alone() {
        let old = "sakadu-workspaces 1\ncurrent=0\nworkspace=하나\nwscolor=orange\nwspin=dir\t자료\tD:\\자료\nlayout=3\npane=active:0\ntab=C:\\\ntab=::start";
        let without = parse(old).unwrap();
        assert_eq!(without.list[0].icon, "");
        assert!(!serialize(&without).contains("wsicon="));
        assert_eq!(parse(&serialize(&without)).unwrap(), without);
        let with = parse(&old.replace("wscolor=orange", "wscolor=orange\nwsicon=0123456789abcdef")).unwrap();
        assert_eq!(with.list[0].icon, "0123456789abcdef");
        assert_eq!(Workspace { icon: String::new(), ..with.list[0].clone() }, without.list[0]);
        assert_eq!((with.list[0].color.as_str(), with.list[0].pins.len(), with.list[0].state.panes[0].tabs.len()), ("orange", 1, 2));
        assert_eq!(parse(&serialize(&with)).unwrap(), with);
        // 파일 이름이 될 수 없는 값은 버린다
        for bad in ["..\\..\\x", "a/b", "", "UPPER", &"a".repeat(40)] {
            let w = parse(&old.replace("wscolor=orange", &format!("wsicon={bad}"))).unwrap();
            assert_eq!(w.list[0].icon, "", "{bad}");
        }
    }

    /// 색과 고정 줄이 없는 예전 파일도 그대로 읽히고, 새 줄이 있는 파일을 예전 빌드(세션 형식만 아는 쪽)가 읽어도 화면은 같다
    #[test]
    fn color_and_pins_are_optional_and_invisible_to_the_session_format() {
        let old = parse("sakadu-workspaces 1\ncurrent=0\nworkspace=하나\nlayout=3\npane=active:0\ntab=C:\\").unwrap();
        assert_eq!((old.list[0].color.as_str(), old.list[0].pins.len(), old.list[0].state.layout), ("", 0, 3));
        let new = "sakadu-workspaces 1\nworkspace=하나\nwscolor=orange\nwspin=dir\t자료\tD:\\자료\nwspin=dir\t\tD:\\자료\nwspin=file\t\tD:\\a.txt\nwscolor=nope\nlayout=3\npane=active:0\ntab=C:\\";
        let w = parse(new).unwrap();
        // 모르는 색은 비우고, 같은 경로는 한 번만, 이름이 비면 파일 이름으로
        assert_eq!(w.list[0].color, "");
        assert_eq!(w.list[0].pins.iter().map(|f| (f.name.as_str(), f.is_dir)).collect::<Vec<_>>(), [("자료", true), ("a.txt", false)]);
        let body = new.split_once("workspace=하나\n").unwrap().1;
        assert_eq!(session::parse(&format!("{}\n{body}", session::HEADER)).unwrap(), w.list[0].state);
    }

    #[test]
    fn new_spaces_get_unused_colors_and_the_last_space_stays() {
        let mut w = Workspaces::default();
        assert!(w.ensure_one(|| state(0, &["C:\\"], "none", "", None)));
        assert_eq!((w.list[0].name.as_str(), w.list[0].color.as_str(), w.current), ("기본", "", Some(0)));
        assert!(!w.ensure_one(|| unreachable!()));
        assert!(!w.remove(0), "the only workspace is not removed");
        // 색 없는 '기본'은 설정의 강조 색으로 센다: 강조 색이 파랑이면 새 공간은 보라부터
        assert_eq!((w.next_color("blue"), w.next_color("system")), ("purple", "blue"));
        for _ in 0..7 {
            let color = w.next_color("system").to_string();
            let mut ws = Workspace::new("새".into(), state(0, &["C:\\"], "none", "", None));
            ws.color = color;
            w.list.push(ws);
        }
        // 여섯 색을 한 번씩 쓴 뒤 처음 색으로 돌아온다
        assert_eq!(w.list[1..].iter().map(|x| x.color.as_str()).collect::<Vec<_>>(), ["blue", "purple", "orange", "green", "pink", "teal", "blue"]);
        // 지금 공간 앞의 것을 지우면 번호가 따라 내려가고, 지금 것을 지우면 그 자리의 다음 공간이 지금 것이 된다
        w.current = Some(3);
        assert!(!w.remove(1));
        assert_eq!((w.current, w.list[2].color.as_str()), (Some(2), "orange"));
        assert!(w.remove(2));
        assert_eq!((w.current, w.list[2].color.as_str()), (Some(2), "green"));
        // 고정: 같은 경로는 한 번만 (대소문자만 다르면 같은 경로)
        let ws = &mut w.list[0];
        assert_eq!((ws.pin("D:\\자료", true), ws.pin("d:\\자료", true), ws.pin("D:\\b.txt", false)), (0, 0, 1));
        assert_eq!(ws.pin_index("D:\\B.TXT"), Some(1));
    }

    #[test]
    fn current_points_into_the_list() {
        let w = parse("sakadu-workspaces 1\ncurrent=9\nworkspace=하나\nlayout=0").unwrap();
        assert_eq!(w.current, Some(0), "an out-of-range current falls back to the first");
        assert_eq!(parse("sakadu-workspaces 1\ncurrent=0").unwrap(), Workspaces::default(), "no workspaces, no current");
        assert_eq!(parse("something else"), None);
    }

    #[test]
    fn names_are_cleaned_and_kept_apart() {
        assert_eq!(clean_name("  월말\n정산  "), "월말 정산");
        let w = Workspaces { list: vec![Workspace::new("리뉴얼".into(), state(0, &["C:\\"], "none", "", None))], current: Some(0) };
        assert_eq!(w.unique_name("리뉴얼", None), "리뉴얼 2");
        assert_eq!(w.unique_name("리뉴얼", Some(0)), "리뉴얼", "renaming to its own name is fine");
        assert_eq!(w.unique_name("사진", None), "사진");
        // 길이 제한(40자)에 걸린 이름도 번호를 붙인 뒤 제한 안에 들고 서로 다르다
        let long = "가".repeat(40);
        let w = Workspaces { list: vec![Workspace::new(long.clone(), state(0, &["C:\\"], "none", "", None))], current: Some(0) };
        let second = w.unique_name(&long, None);
        assert_eq!(second.chars().count(), 40);
        assert_ne!(clean_name(&second), long);
    }

    #[test]
    fn summary_reads_like_the_screen() {
        assert_eq!(summary(&state(1, &["D:\\업무\\리뉴얼"], "search", "견적", Some("D:\\a.pdf"))), "두 칸 · 리뉴얼 · 검색 ‘견적’ · 고정 미리 보기");
        assert_eq!(summary(&state(0, &["::start"], "places", "견적", None)), "한 칸 · 새 탭", "a query of a closed search panel is not shown");
    }
}
