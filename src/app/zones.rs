//! 공유 공간(#145)의 구역: 묶인 폴더를 열면 공유 폴더를 따로 읽어 목록 맨 아래에 붙인다.
//! 공유 폴더는 읽기 전에 확인한다 (space_probe): 연결(정션)이나 다른 폴더로 바뀌었으면 읽지 않는다

use super::*;
use crate::space_probe::{Probe, probe};
use sakadu::spaces;

/// 한 칸에서 감시하는 공유 폴더 수 (shell::WATCH_SLOTS와 맞춘다: 칸마다 자기 폴더 하나 + 이만큼)
pub(super) const ZONE_WATCH: usize = 3;
const _: () = assert!(shell::WATCH_SLOTS == 4 * (1 + ZONE_WATCH));

/// Link 구역 머리글 메뉴의 줄 (#168): (id, 글)
const ZONE_MENU: [(u32, &str); 2] = [(1, "Link 폴더 열기(&O)"), (2, "새 탭에서 열기(&B)")];

/// Link 구역 머리글의 오른쪽 버튼 메뉴 (#168): 그 Link 폴더를 지금 탭이나 새 탭에서 연다
pub(super) fn show_zone_menu(hwnd: HWND, pane: usize, folder: String, pt: POINT) {
    let cmd = fav_ui::popup_menu(hwnd, pt, &ZONE_MENU);
    if cmd == 1 || cmd == 2 {
        with_app(|a| a.open_link_folder(pane, folder, cmd == 2));
    }
}

/// 'Link 폴더에서 보기'로 열 Link 폴더 (#168): 고른 것이 모두 한 Link 폴더 바로 아래의 항목(그 Link 구역의 줄)일 때만.
/// here: 그 칸이 보는 폴더 (이미 그 Link 폴더를 보고 있으면 None), is_link: 그 폴더가 어느 Link의 Link 폴더인지
pub(super) fn link_folder_of(paths: &[String], here: Option<&str>, is_link: impl Fn(&str) -> bool) -> Option<String> {
    let folder = util::parent(paths.first()?)?;
    if !is_link(&folder) || here.is_some_and(|h| spaces::same_dir(h, &folder)) {
        return None;
    }
    paths.iter().all(|p| util::parent(p).is_some_and(|d| spaces::same_dir(&d, &folder))).then_some(folder)
}

/// 공유 폴더를 읽은 결과 (뒤 스레드 → 창)
pub struct ZoneRead {
    tab: u64,
    generation: u64,
    zone: u8,
    /// 읽기로 한 공유 폴더 (기록의 경로)
    folder: String,
    probe: Probe,
    result: Result<Vec<Entry>, String>,
}

/// 공유 폴더를 확인하고 읽는다. 옮겨졌으면 옮겨 간 곳을 읽는다
fn spawn_zone(hwnd: HWND, tab: u64, generation: u64, zone: u8, folder: String, want: spaces::FolderId) {
    let owner = shell::SendHwnd(hwnd);
    std::thread::spawn(move || {
        let _com = shell::ComInit::sta();
        let probe = probe(&folder, want);
        let at = match &probe {
            Probe::Ready(_) => Some(folder.clone()),
            Probe::Moved(to) => Some(to.clone()),
            _ => None,
        };
        let result = match at {
            Some(dir) => list_dir(&dir).map(|mut items| {
                for e in &mut items {
                    e.target = Some(util::join(&dir, &e.name_string()).into());
                }
                items
            }),
            None => Ok(Vec::new()),
        };
        shell::post_box(owner.get(), crate::WM_APP_ZONE, Box::new(ZoneRead { tab, generation, zone, folder, probe, result }));
    });
}

impl App {
    /// 폴더 목록이 왔다: 이 폴더가 묶인 공유 공간마다 구역을 두고 공유 폴더를 따로 읽는다.
    /// 지금 보이는 구역 항목은 새로 읽을 때까지 그대로 둔다 (깜박이지 않게)
    pub(super) fn start_zones(&mut self, p: usize, t: usize) {
        let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
        // Link 함께 보기를 껐으면(#168) 구역을 하나도 두지 않는다: 남은 구역과 그 항목도 아래에서 치운다
        let on = self.look.link_zones;
        let tab = &mut self.panes[p].tabs[t];
        let dir = match tab.loc.dir() {
            Some(d) if !tab.in_archive => d.to_string(),
            _ => {
                tab.zones.clear();
                return;
            }
        };
        let mut zones = Vec::new();
        let mut reads = Vec::new();
        for i in if on { self.spaces.of_member(&dir) } else { Vec::new() } {
            let Some(s) = self.spaces.get(i) else { continue };
            let old = tab.zones.iter().find(|z| spaces::same_dir(&z.folder, &s.folder));
            let clash = self.spaces.clashes(i);
            let auto = !clash && (spaces::auto_read(&dir, &s.folder) || old.is_some_and(|z| z.state != ZoneState::Ask));
            let state = match (auto, old) {
                // 사카두 안에서 옮겨 구성 폴더나 다른 공간과 겹치게 됐다: 읽지 않는다
                _ if clash => ZoneState::Error(spaces::moved_into_text(&s.folder)),
                (false, _) => ZoneState::Ask,
                (true, Some(z)) if z.state == ZoneState::Ready => ZoneState::Ready,
                _ => ZoneState::Loading,
            };
            // 접어 둔 구역은 다시 읽지 않는다 (큰 공유 폴더를 칸을 새로 읽을 때마다 훑지 않게). 펼칠 때 읽는다
            let collapsed = old.is_some_and(|z| z.collapsed) && state == ZoneState::Ready;
            if auto && !collapsed && zones.len() < u8::MAX as usize - 1 {
                reads.push(((zones.len() + 1) as u8, s.folder.clone(), s.folder_id));
            }
            zones.push(Zone { name: s.name.clone(), folder: s.folder.clone(), state, collapsed, cut: 0 });
        }
        if zones.is_empty() && tab.zones.is_empty() {
            return;
        }
        // 구역 번호가 바뀌면(공간을 더하거나 뺐으면) 남은 구역 항목의 번호를 새 번호로
        let renumber: Vec<u8> = tab.zones.iter().map(|z| zones.iter().position(|n: &Zone| spaces::same_dir(&n.folder, &z.folder)).map_or(0, |k| (k + 1) as u8)).collect();
        // 지금 선택·커서를 먼저 기억한다 (항목을 빼낸 뒤에는 읽을 수 없다)
        let keep = tab.snapshot();
        let mut entries = std::mem::take(&mut tab.entries);
        entries.retain_mut(|e| {
            if e.zone == 0 {
                return true;
            }
            e.zone = renumber.get(e.zone as usize - 1).copied().unwrap_or(0);
            e.zone != 0
        });
        tab.zones = zones;
        tab.restore = Some(keep);
        tab.set_entries(entries, sort, hidden);
        let (id, generation) = (tab.id, tab.generation);
        for (zone, folder, want) in reads {
            spawn_zone(self.hwnd, id, generation, zone, folder, want);
        }
    }

    pub(super) fn on_zone(&mut self, r: ZoneRead) {
        let Some((p, t)) = self.find_tab(r.tab) else { return };
        let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
        let tab = &mut self.panes[p].tabs[t];
        if tab.generation != r.generation || tab.zones.get(r.zone as usize - 1).is_none_or(|z| !spaces::same_dir(&z.folder, &r.folder)) {
            return;
        }
        // 기록을 따라가게 한다: 처음 본 파일 번호를 적고, 사카두 밖에서 옮겨졌으면 새 경로로
        let space = self.spaces.of_folder(&r.folder);
        let mut changed = false;
        let state = match (&r.probe, &r.result) {
            (Probe::Ready(_), Ok(_)) if space.is_some_and(|i| self.spaces.clashes(i)) => ZoneState::Error(spaces::moved_into_text(&r.folder)),
            (Probe::Ready(id), Ok(_)) => {
                if let Some(i) = space {
                    changed |= self.spaces.set_folder_id(i, *id);
                }
                ZoneState::Ready
            }
            // 옮겨 간 곳이 구성 폴더나 다른 공간과 겹치면 따라가지 않고 열지 않는다
            (Probe::Moved(to), Ok(_)) => match space.map(|i| self.spaces.follow_move(i, to)) {
                Some(None) => ZoneState::Error(spaces::moved_into_text(to)),
                Some(Some(c)) => {
                    changed |= c;
                    ZoneState::Ready
                }
                None => ZoneState::Ready,
            },
            (Probe::Ready(_) | Probe::Moved(_), Err(why)) => ZoneState::Error(why.clone()),
            (Probe::Missing, _) => ZoneState::Missing,
            (Probe::Unreachable, _) => ZoneState::Unreachable,
            (Probe::Replaced, _) => ZoneState::Replaced,
        };
        if changed && let Err(e) = self.spaces.save() {
            crate::diag::log(|| format!("spaces: save failed: {e}"));
        }
        let tab = &mut self.panes[p].tabs[t];
        let ready = state == ZoneState::Ready;
        if ready && let (Probe::Moved(to), Some(z)) = (&r.probe, tab.zones.get_mut(r.zone as usize - 1)) {
            z.folder = to.clone();
        }
        let items = if ready { r.result.unwrap_or_default() } else { Vec::new() };
        tab.set_zone(r.zone, state, items, sort, hidden);
        if self.panes[p].active == t {
            self.clamp_scroll(p);
            self.sync_watches();
        }
        if ready {
            self.try_space_naming();
        }
        self.invalidate();
    }

    /// 구역 머리글을 눌렀다: 다른 서버에 있어 읽지 않은 것은 이제 읽고, 읽은 것은 접거나 편다
    pub(super) fn zone_head_click(&mut self, p: usize, zone: u8) {
        let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
        let tab = self.panes[p].tab_mut();
        let Some(z) = tab.zones.get_mut(zone as usize - 1) else { return };
        match z.state {
            ZoneState::Ask | ZoneState::Missing | ZoneState::Unreachable | ZoneState::Error(_) => {
                z.state = ZoneState::Loading;
                let folder = z.folder.clone();
                let want = self.spaces.of_folder(&folder).and_then(|i| self.spaces.get(i)).and_then(|s| s.folder_id);
                let (id, generation) = (tab.id, tab.generation);
                spawn_zone(self.hwnd, id, generation, zone, folder, want);
            }
            ZoneState::Ready => {
                let opening = z.collapsed;
                let folder = z.folder.clone();
                tab.toggle_zone(zone, sort, hidden);
                // 접혀 있는 동안은 읽지 않았다: 펼치면 새로 읽는다
                if opening {
                    let want = self.spaces.of_folder(&folder).and_then(|i| self.spaces.get(i)).and_then(|s| s.folder_id);
                    let (id, generation) = (tab.id, tab.generation);
                    spawn_zone(self.hwnd, id, generation, zone, folder, want);
                }
                self.clamp_scroll(p);
                self.sync_watches();
            }
            ZoneState::Loading | ZoneState::Replaced => {}
        }
        self.invalidate();
    }

    /// Link 함께 보기를 켜거나 끈다 (#168, 보기 방식 메뉴): 모든 칸·탭의 구역을 맞추고 저장한다.
    /// 끄면 구역 항목과 감시가 함께 빠지고, 켜면 지금 연 폴더의 Link 폴더를 다시 읽는다. Link 기록은 건드리지 않는다
    pub(super) fn set_link_zones(&mut self, on: bool) {
        if self.look.link_zones == on {
            return;
        }
        self.look.link_zones = on;
        // 다 읽은 탭만 맞춘다: 읽는 중인 탭은 목록이 오면 load가 start_zones를 부른다 (되살릴 선택을 빈 목록으로 덮지 않게)
        for p in 0..self.panes.len() {
            for t in 0..self.panes[p].tabs.len() {
                if matches!(self.panes[p].tabs[t].state, LoadState::Ready) {
                    self.start_zones(p, t);
                }
            }
        }
        for p in 0..self.layout.count() {
            self.clamp_scroll(p);
        }
        self.sync_watches();
        self.save_session();
        let note = if on { "Link 구역을 다시 보여요" } else { "Link 구역을 숨겼어요 · 보기 메뉴나 설정 → Link에서 다시 켜요" };
        // 설정 창에서 바꿨으면 칸 대신 설정 창의 안내 자리에 (칸은 설정 창에 가려 있다)
        if self.settings.is_some() {
            self.settings_note(note);
        } else {
            self.flash(self.active, note.to_string());
        }
        self.invalidate();
    }

    /// Link 폴더를 연다 (#168 구역 머리글 메뉴). 지금 탭이면 뒤로 가기로 돌아온다. 그사이 칸이 줄었으면 지금 칸에서
    pub(super) fn open_link_folder(&mut self, pane: usize, folder: String, new_tab: bool) {
        let p = if pane < self.layout.count() { pane } else { self.active };
        self.open_loc(p, Location::Dir(folder), new_tab, true);
    }

    /// Link 구역의 항목을 Link 폴더에서 보인다 (#168): 지금 탭에서 Link 폴더를 열고 그 항목들을 고른다 (검색의 '위치 열기'와 같은 길)
    pub(super) fn show_in_link_folder(&mut self, pane: usize, folder: String, paths: &[String]) {
        let p = if pane < self.layout.count() { pane } else { self.active };
        let names: Vec<String> = paths.iter().map(|path| util::file_name(path).to_lowercase()).collect();
        self.navigate(p, Location::Dir(folder), None);
        self.panes[p].tab_mut().restore = Some(Restore { cursor: names.first().cloned(), selected: names, reveal: true, ..Default::default() });
    }

    /// 칸 p의 지금 탭에서 감시할 공유 폴더 (읽은 구역만)
    pub(super) fn zone_watches(&self, p: usize) -> [Option<String>; ZONE_WATCH] {
        let tab = self.panes[p].tab();
        let mut ready = tab.zones.iter().filter(|z| z.state == ZoneState::Ready && !z.collapsed).map(|z| z.folder.clone());
        std::array::from_fn(|_| ready.next())
    }
}

/// 공유 폴더를 저절로 만들면 안 되는 자리의 기준: 사용자 폴더들의 위(C:\Users), Windows, Program Files, ProgramData
fn guarded_places() -> Vec<String> {
    let mut out = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").map(|h| h.to_string_lossy().into_owned()) {
        out.extend(util::parent(&home));
    }
    for var in ["WINDIR", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
        if let Some(v) = std::env::var_os(var) {
            out.push(util::normalize(&v.to_string_lossy()));
        }
    }
    out
}

/// 새 공간의 처음 이름 (만든 뒤 바로 이름 상자가 열린다)
const NEW_SPACE_NAME: &str = "새 Link";

/// 공유 공간 만들기 (메뉴 → 모달 실행). 자리를 골라야 하면 폴더 고르기 창을 띄운다 (App 빌림 밖에서)
pub(super) fn make_space(hwnd: HWND, pane: usize, members: Vec<String>) {
    // 표시해 둔 뒤 밖에서 지우거나 옮긴 폴더는 묶지 않는다 (없는 폴더가 구성 폴더로 남는다): 표시에서 빼고 알린다
    if let Some(gone) = members.iter().find(|m| !std::path::Path::new(m).is_dir()).cloned() {
        with_app(|a| {
            a.space_marks.unmark(&gone);
            a.flash(pane, format!("폴더를 찾을 수 없어 표시에서 뺐어요: {}", util::file_name(&gone)));
            a.refresh_settings();
        });
        return;
    }
    let guarded = guarded_places();
    let plan = |place: Option<&str>| {
        with_app(|a| {
            // 같은 이름의 폴더가 이미 있으면 "새 공유 공간 2", "3" …
            let mut last = None;
            for n in 1..=20 {
                let name = if n == 1 { NEW_SPACE_NAME.to_string() } else { format!("{NEW_SPACE_NAME} {n}") };
                match a.spaces.plan_new(&members, &name, place, &guarded, |p| std::path::Path::new(p).exists()) {
                    Err(spaces::Problem::Exists(f)) => last = Some(Err(spaces::Problem::Exists(f))),
                    other => return other,
                }
            }
            last.unwrap_or(Err(spaces::Problem::Full))
        })
    };
    let mut result = plan(None);
    if matches!(result, Some(Err(spaces::Problem::PickPlace))) {
        let start = members.first().and_then(|m| util::parent(m));
        let Some(place) = shell::pick_folder(hwnd, "Link 폴더를 만들 곳 고르기", start.as_deref()) else { return };
        result = plan(Some(&place));
    }
    let plan = match result {
        Some(Ok(plan)) => plan,
        Some(Err(problem)) => {
            with_app(|a| a.flash(pane, problem.text()));
            return;
        }
        None => return,
    };
    if let Err(e) = std::fs::create_dir(&plan.folder) {
        with_app(|a| a.flash(pane, format!("Link 폴더를 만들지 못했어요: {}", sakadu::errtext::io(&e))));
        return;
    }
    let id = crate::undo::attrs_and_id(&plan.folder).map(|(_, id)| id);
    with_app(|a| a.space_made(pane, plan, id));
}

impl App {
    /// 공유 폴더를 만들었다: 기록에 넣고 저장한다. 저장하지 못하면 만든 빈 폴더를 치운다.
    /// 구성 폴더를 보고 있는 칸을 다시 읽고, 구역이 보이면 이름 상자를 연다
    fn space_made(&mut self, pane: usize, plan: spaces::NewSpace, id: spaces::FolderId) {
        let folder = plan.folder.clone();
        let members = plan.members.clone();
        let i = self.spaces.add(plan, id);
        if let Err(e) = self.spaces.save() {
            self.spaces.remove(i);
            let _ = std::fs::remove_dir(&folder);
            self.flash(pane, format!("Link를 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
            return;
        }
        // 묶은 폴더는 표시를 푼다 (표시한 폴더로 만든 것이든, 한 폴더 안에서 고른 것이든)
        for m in &members {
            self.space_marks.unmark(m);
        }
        // 구성 폴더를 보는 칸(구역이 생긴다)과 공유 폴더가 든 폴더를 보는 칸(새 폴더 줄)을 다시 읽는다. 다 읽으면 이름 상자를 연다
        let parent = util::parent(&folder);
        // Link 함께 보기를 꺼 두었으면(#168) 구역이 생기지 않는다: 새 폴더 줄이 보일 칸이 없으면 이름 상자를 기다리지 않는다
        // (기다리면 한참 뒤 폴더를 옮겨 다니다 뜬금없이 열린다). 이름은 설정의 Link에서 바꾼다
        let shows_parent = (0..self.layout.count()).any(|p| self.panes[p].tab().loc.dir().is_some_and(|d| parent.as_deref().is_some_and(|q| spaces::same_dir(q, d))));
        let naming = self.look.link_zones || shows_parent;
        if naming {
            self.space_naming = Some(folder.clone());
        }
        self.space_fresh = Some(folder.clone());
        for p in 0..self.layout.count() {
            let here = self.panes[p].tab().loc.dir().map(String::from);
            if here.is_some_and(|d| members.iter().any(|m| spaces::same_dir(m, &d)) || parent.as_deref().is_some_and(|q| spaces::same_dir(q, &d))) {
                self.load(p, true);
            }
        }
        // 네트워크 폴더면 그 자리를 볼 수 있는 사람이 공유 파일도 본다고 알린다
        let who = if is_local_path(&folder) { "" } else { " · 이 위치를 볼 수 있는 사람은 Link 파일도 볼 수 있어요" };
        // Link 함께 보기를 꺼 두었으면(#168) 연결된 폴더에 구역이 보이지 않는다고 알린다
        let hidden = match (self.look.link_zones, naming) {
            (true, _) => "",
            (false, true) => " · Link 함께 보기가 꺼져 있어 구역은 보이지 않아요",
            (false, false) => " · Link 함께 보기가 꺼져 있어 구역은 보이지 않아요 · 이름은 설정의 Link에서 바꿔요",
        };
        self.flash(pane, format!("Link를 만들었어요 · Link 폴더 ‘{}’{who}{hidden}", util::file_name(&folder)));
    }

    /// 복사하는 것 가운데 공유 공간에 묶인 폴더가 있으면 알릴 말 (공유 파일은 그 폴더 안에 있지 않다)
    pub(super) fn member_copy_note(&self, paths: &[String]) -> Option<String> {
        let n = paths.iter().filter(|p| !self.spaces.of_member(p).is_empty()).count();
        (n > 0).then(|| "Link 구역의 파일은 Link 폴더에 있어 함께 복사되지 않아요".to_string())
    }

    /// 고른 것으로 공유 공간을 만들 수 있는지 (메뉴 줄을 보일지): 이 칸 폴더 안의 폴더 둘 이상, 압축 파일 안이 아니고 공유 구역의 항목이 아닐 때
    pub(super) fn can_make_space(&self, pane: usize, paths: &[String]) -> bool {
        let Some(tab) = self.panes.get(pane).map(|p| p.tab()) else { return false };
        let Some(dir) = tab.loc.dir() else { return false };
        paths.len() >= 2
            && !tab.in_archive
            && paths.iter().all(|p| util::parent(p).is_some_and(|d| util::eq_path(&d, dir)))
            && tab.entries.iter().filter(|e| e.selected && e.zone == 0 && e.is_dir()).count() == paths.len()
    }

    /// '공유 공간' 하위 메뉴의 대상 폴더: 고른 것이 모두 이 칸 폴더 안의 폴더면 그것들, 고른 것이 없으면 이 칸의 폴더.
    /// 파일이 섞였거나 압축 파일 안·공유 구역의 항목이면 빈 목록 (하위 메뉴를 두지 않는다)
    pub(super) fn space_targets(&self, pane: usize, paths: &[String]) -> Vec<String> {
        let Some(tab) = self.panes.get(pane).map(|p| p.tab()) else { return Vec::new() };
        let Some(dir) = tab.loc.dir() else { return Vec::new() };
        if tab.in_archive {
            return Vec::new();
        }
        if paths.is_empty() {
            return vec![util::normalize(dir)];
        }
        let ok = paths.iter().all(|p| util::parent(p).is_some_and(|d| util::eq_path(&d, dir)))
            && tab.entries.iter().filter(|e| e.selected && e.zone == 0 && e.is_dir()).count() == paths.len();
        if ok { paths.iter().map(|p| util::normalize(p)).collect() } else { Vec::new() }
    }

    /// 메뉴의 대상 폴더를 공유 공간에 묶을 폴더로 표시하거나(on) 표시를 푼다
    pub(super) fn mark_for_space(&mut self, pane: usize, paths: &[String], on: bool) {
        let targets = self.space_targets(pane, paths);
        if targets.is_empty() {
            return;
        }
        if !on {
            for t in &targets {
                self.space_marks.unmark(t);
            }
            let n = self.space_marks.len();
            let rest = if n == 0 { String::new() } else { format!(" · 남은 표시 {n}개") };
            self.flash(pane, format!("연결 표시를 풀었어요{rest}"));
            self.refresh_settings();
            return;
        }
        let mut marks = self.space_marks.clone();
        for t in &targets {
            if let Err(problem) = marks.mark(t, &self.spaces) {
                self.flash(pane, problem.text());
                return;
            }
        }
        self.space_marks = marks;
        let n = self.space_marks.len();
        // 알림은 한 줄에 들어가게 짧게 (다음 할 일은 하위 메뉴와 설정 카드가 알려 준다)
        self.flash(pane, if n < 2 { "연결할 폴더로 표시했어요 · 다른 폴더에서 우클릭 → Link".to_string() } else { format!("연결할 폴더로 표시했어요 ({n}개)") });
        self.refresh_settings();
    }

    /// 메뉴의 대상 폴더를 공간 k에 더한다 (모두 되거나 하나도 안 된다). 더한 폴더는 표시를 푼다
    pub(super) fn add_to_space(&mut self, pane: usize, k: usize, paths: &[String]) {
        let targets = self.space_targets(pane, paths);
        let Some(name) = self.spaces.get(k).map(|s| s.name.clone()) else { return };
        if targets.is_empty() {
            return;
        }
        let before = self.spaces.clone();
        let mut added = 0;
        for t in &targets {
            match self.spaces.add_member(k, t) {
                Ok(true) => added += 1,
                Ok(false) | Err(spaces::Problem::AlreadyMember) => {}
                Err(problem) => {
                    self.spaces = before;
                    return self.flash(pane, problem.text());
                }
            }
        }
        if added == 0 {
            return self.flash(pane, format!("이미 ‘{name}’에 묶여 있어요"));
        }
        if let Err(e) = self.spaces.save() {
            self.spaces = before;
            return self.flash(pane, format!("Link를 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
        }
        for t in &targets {
            self.space_marks.unmark(t);
        }
        // 더한 폴더를 보는 칸은 다시 읽는다 (목록 아래에 공유 구역이 생긴다)
        for p in 0..self.layout.count() {
            let here = self.panes[p].tab().loc.dir().map(String::from);
            if here.is_some_and(|d| targets.iter().any(|t| spaces::same_dir(t, &d))) && matches!(self.panes[p].tab().state, LoadState::Ready) {
                self.load(p, true);
            }
        }
        self.flash(pane, format!("‘{name}’에 묶었어요"));
        self.refresh_settings();
    }

    /// 칸 p의 목록 빈 곳(높이 y)이 어느 공유 구역의 자리인지: 그 높이가 속한 묶음(머리글부터 다음 묶음 앞까지)이 공유 구역이면
    /// Some((구역 번호, 그 공유 폴더)). 마지막 구역 아래 빈 곳도 그 구역이다 (비어 있는 구역은 머리글 한 줄뿐이라 맞히기 어렵다),
    /// 아이콘 보기의 줄 끝 빈 칸도 그 줄의 구역이다. 그 구역을 읽지 못한 때(사라짐·다른 서버·읽는 중)는 폴더가 None:
    /// 지금 폴더로 대신 놓지 않는다. 이 폴더 자신의 자리면 None
    pub(super) fn zone_at(&self, p: usize, y: f32) -> Option<(u8, Option<String>)> {
        let r = self.pane_rect(p)?;
        let g = geom(r);
        let pane = &self.panes[p];
        let tab = pane.tab();
        let sections = tab.shown_sections();
        let grid = Sectioned::of_tab(Grid::of(self.dlist(p, g.list), pane.view), tab, g.list);
        // 따라오는 고정 묶음(맨 위 고정) 위는 이 폴더의 자리다 (그 아래로 지나가는 구역 줄은 가려져 있다)
        if y < grid.below_band(g.list).t {
            return None;
        }
        let k = (0..sections.len()).rev().find(|&k| grid.header(k, tab.scroll).t <= y)?;
        let zone = sections[k].zone;
        (zone > 0).then(|| (zone, tab.zone_folder(zone).map(String::from)))
    }

    /// 칸 p에서 그 구역 머리글의 이름 자리 (이름 상자를 놓는다). 화면 밖이면 None
    pub(super) fn zone_name_rect(&self, p: usize, zone: u8) -> Option<R> {
        let r = self.pane_rect(p)?;
        let g = geom(r);
        let pane = &self.panes[p];
        let tab = pane.tab();
        let k = tab.shown_sections().iter().position(|s| s.zone == zone)?;
        let grid = Sectioned::of_tab(Grid::of(self.dlist(p, g.list), pane.view), tab, g.list);
        let h = grid.header(k, tab.scroll);
        (h.t >= g.list.t && h.b <= g.list.b).then(|| R::new(h.l, h.t, (h.l + 320.0).min(h.r), h.b))
    }

    /// 막 만든 공유 공간의 이름 상자를 열 수 있으면 연다: 보이는 칸 가운데 그 구역(구성 폴더를 볼 때)이나
    /// 공유 폴더 줄(구성 폴더들의 위 폴더를 볼 때)이 있는 칸에서. 지금 칸을 먼저 본다
    pub(super) fn try_space_naming(&mut self) {
        let Some(folder) = self.space_naming.clone() else { return };
        if self.edit_mode != EditMode::None {
            return;
        }
        let Some(space) = self.spaces.of_folder(&folder) else {
            self.space_naming = None;
            return;
        };
        let order = std::iter::once(self.active).chain((0..self.layout.count()).filter(|&p| p != self.active));
        for p in order.collect::<Vec<_>>() {
            let tab = self.panes[p].tab();
            if !matches!(tab.state, LoadState::Ready) {
                continue;
            }
            let zone = tab.zones.iter().any(|z| z.state == ZoneState::Ready && spaces::same_dir(&z.folder, &folder));
            if zone || tab.view_index_of(&folder).is_some() {
                self.space_naming = None;
                self.begin_space_name(p, space);
                return;
            }
        }
    }

    /// 공유 공간 이름 상자를 연다: 칸 p의 그 공간 구역 머리글 위, 없으면 공유 폴더 줄 위
    pub(super) fn begin_space_name(&mut self, p: usize, space: usize) {
        let Some(s) = self.spaces.get(space) else { return };
        let name = s.name.clone();
        let folder = s.folder.clone();
        if self.edit_mode != EditMode::None {
            self.cancel_edit();
        }
        self.activate_pane(p);
        let zone = self.panes[p].tab().zones.iter().position(|z| spaces::same_dir(&z.folder, &folder)).map(|k| (k + 1) as u8);
        match zone {
            Some(zone) => {
                // 머리글이 목록 밖에 있으면 보이게 옮긴다
                if self.zone_name_rect(p, zone).is_none()
                    && let (Some(r), Some(k)) = (self.pane_rect(p), self.panes[p].tab().shown_sections().iter().position(|s| s.zone == zone))
                {
                    let g = geom(r);
                    let pane = &self.panes[p];
                    let grid = Sectioned::of_tab(Grid::of(self.dlist(p, g.list), pane.view), pane.tab(), g.list);
                    let h = grid.header(k, 0.0);
                    self.panes[p].tab_mut().scroll = (h.t - g.list.t - 8.0).max(0.0);
                    self.clamp_scroll(p);
                }
            }
            None => {
                // 공유 폴더 줄을 골라 그 이름 자리에 상자를 둔다
                let Some(vi) = self.panes[p].tab().view_index_of(&folder) else { return };
                self.panes[p].tab_mut().select_only(vi);
                self.ensure_visible(p);
            }
        }
        self.edit_label(EditMode::SpaceName(p, space), &name);
    }

    /// 공유 공간 이름 상자 자리: 구역 머리글의 이름 자리, 구역이 없으면 공유 폴더 줄(커서 줄)의 이름 자리
    pub(super) fn space_name_rect(&self, p: usize, space: usize) -> Option<R> {
        let folder = &self.spaces.get(space)?.folder;
        let tab = self.panes[p].tab();
        match tab.zones.iter().position(|z| spaces::same_dir(&z.folder, folder)) {
            Some(k) => self.zone_name_rect(p, (k + 1) as u8),
            None => {
                let on_row = tab.cursor_entry().and_then(|e| tab.path_of(e)).is_some_and(|c| util::eq_path(&c, folder));
                if on_row { self.rename_box(p) } else { None }
            }
        }
    }

    /// 공유 공간 이름 확정. 막 만든 공간이면 공유 폴더 이름("Link - 이름")도 함께 바꾼다 (비어 있고 처음 이름 그대로일 때만)
    pub(super) fn commit_space_name(&mut self, p: usize, space: usize) {
        let text = edit_text(self.rename_edit);
        self.close_edit();
        let Some(old) = self.spaces.get(space).cloned() else { return };
        let before = self.spaces.clone();
        match self.spaces.rename(space, &text) {
            Ok(false) => return,
            Ok(true) => {}
            Err(problem) => {
                self.flash(p, problem.text());
                return;
            }
        }
        if let Err(e) = self.spaces.save() {
            // 기록 전체를 바꾸기 전으로 되돌린다 (restore는 빼낸 공간을 다시 넣는 것이라 이름 바꾸기를 되돌리지 못한다)
            self.spaces = before;
            self.flash(p, format!("이름을 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
            return;
        }
        let Some(new) = self.spaces.get(space).cloned() else { return };
        let fresh = self.space_fresh.as_deref().is_some_and(|f| spaces::same_dir(f, &old.folder));
        self.space_fresh = None;
        let empty = std::fs::read_dir(&old.folder).is_ok_and(|mut d| d.next().is_none());
        if fresh && empty && util::file_name(&old.folder) == spaces::folder_name(&old.name) {
            // 이름을 바꾼 뒤 spaces_follow가 기록의 경로를 따라 고친다
            shell::spawn_file_op(self.hwnd, FileOp::Rename { path: old.folder.clone(), name: spaces::folder_name(&new.name) });
        }
        for q in 0..self.layout.count() {
            let tab = self.panes[q].tab_mut();
            for z in &mut tab.zones {
                if spaces::same_dir(&z.folder, &new.folder) {
                    z.name = new.name.clone();
                }
            }
        }
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::link_folder_of;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// D:\업무\Link - 봄과 D:\업무\Link - 여름이 Link 폴더다
    fn is_link(d: &str) -> bool {
        matches!(d.to_lowercase().as_str(), "d:\\업무\\link - 봄" | "d:\\업무\\link - 여름")
    }

    #[test]
    fn show_in_link_only_for_items_of_one_link() {
        let here = Some("D:\\업무\\거래처 가나");
        // 한 Link 구역의 줄들: 그 Link 폴더
        let spring = paths(&["D:\\업무\\Link - 봄\\포스터.png", "D:\\업무\\Link - 봄\\기획안.docx"]);
        assert_eq!(link_folder_of(&spring, here, is_link).as_deref(), Some("D:\\업무\\Link - 봄"));
        // 자기 항목, 자기 항목과 구역 줄이 섞인 것, 두 Link의 줄이 섞인 것은 아니다
        assert_eq!(link_folder_of(&paths(&["D:\\업무\\거래처 가나\\계약서.pdf"]), here, is_link), None);
        assert_eq!(link_folder_of(&paths(&["D:\\업무\\Link - 봄\\포스터.png", "D:\\업무\\거래처 가나\\계약서.pdf"]), here, is_link), None);
        assert_eq!(link_folder_of(&paths(&["D:\\업무\\Link - 봄\\포스터.png", "D:\\업무\\Link - 여름\\표.xlsx"]), here, is_link), None);
        // Link 폴더 안의 하위 폴더 속 파일은 구역의 줄이 아니다
        assert_eq!(link_folder_of(&paths(&["D:\\업무\\Link - 봄\\사진\\a.jpg"]), here, is_link), None);
        // 이미 그 Link 폴더를 보고 있으면 (대소문자·끝의 \가 달라도) 넣지 않는다
        assert_eq!(link_folder_of(&spring, Some("d:\\업무\\link - 봄\\"), is_link), None);
        // 고른 것이 없으면 아니다
        assert_eq!(link_folder_of(&[], here, is_link), None);
    }
}
