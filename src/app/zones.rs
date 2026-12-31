//! 공유 공간(#145)의 구역: 묶인 폴더를 열면 공유 폴더를 따로 읽어 목록 맨 아래에 붙인다.
//! 공유 폴더는 읽기 전에 확인한다 (space_probe): 연결(정션)이나 다른 폴더로 바뀌었으면 읽지 않는다

use super::*;
use crate::space_probe::{Probe, probe};
use sakadu::spaces;
use sakadu::ui::paint::{zone_name_area, zone_name_l, zone_name_w};

/// 한 칸에서 감시하는 공유 폴더 수 (shell::WATCH_SLOTS가 이만큼씩 자리를 둔다)
pub(super) use sakadu::pane::ZONE_WATCH;

/// 구역 머리글의 오른쪽 버튼 메뉴 (#168): 그 Link 폴더(Link 폴더를 연 탭이면 연결된 폴더)를 지금 탭이나 새 탭에서 열거나,
/// 그 안에 새 폴더를 만든다. Link면 이름도 바꾼다
pub(super) fn show_zone_menu(hwnd: HWND, pane: usize, folder: String, pt: POINT) {
    let Some((link, ready)) = with_app(|a| {
        let ready = a.panes.get(pane).is_some_and(|p| p.tab().zones.iter().any(|z| z.shows(&folder)));
        (a.spaces.of_folder(&folder).is_some(), ready)
    }) else {
        return;
    };
    let mut lines = vec![(1, "열기(&O)"), (2, "새 탭에서 열기(&B)"), (0, "")];
    if ready {
        lines.push((3, "새 폴더(&W)"));
    }
    if link {
        lines.extend([(4, "이름 바꾸기(&M)"), (0, ""), (5, "링크 설정(&S)")]);
    }
    if lines.last().is_some_and(|l| l.0 == 0) {
        lines.pop();
    }
    let cmd = fav_ui::popup_menu(hwnd, pt, &lines);
    with_app(|a| match cmd {
        1 | 2 => a.open_link_folder(pane, folder, cmd == 2),
        3 => a.new_folder_in(pane, folder),
        // 메뉴가 떠 있는 동안 Link가 바뀌었을 수 있다: 번호가 아니라 Link 폴더로 다시 찾는다
        4 => {
            if let Some(space) = a.spaces.of_folder(&folder) {
                a.begin_space_name(pane, space);
            }
        }
        5 => a.open_settings(settings_ui::Page::Spaces),
        _ => {}
    });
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

/// 공유 폴더와 함께 볼 범위 폴더(#168) 하나: 뒤 스레드가 확인하고, show면 읽어 섞는다
#[derive(Clone)]
struct ScopeAsk {
    name: String,
    want: spaces::FolderId,
    /// 이 폴더가 그 범위에 든다: 안의 파일을 섞어 보인다. 아니면 범위 폴더 줄만 감춘다
    show: bool,
    tag: Option<String>,
}

/// 범위 폴더 하나를 확인한 결과: 적어 둔 이름, 지금 이름과 파일 번호
struct ScopeSeen {
    was: String,
    now: String,
    id: spaces::FolderId,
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
    /// 섞어 보인 범위 폴더들 (Entry.part의 차례)와, 확인한 범위 폴더 모두
    parts: Vec<ZonePart>,
    scopes: Vec<ScopeSeen>,
}

/// 읽어도 되는 범위 폴더면 지금 이름과 번호 (scopes::real_scope)
fn scope_seen(dir: &str, s: &ScopeAsk) -> Option<ScopeSeen> {
    let (path, id) = scopes::real_scope(dir, &s.name, s.want)?;
    Some(ScopeSeen { was: s.name.clone(), now: util::file_name(&path).to_string(), id })
}

/// 공유 폴더의 목록에 범위 폴더(#168)를 섞는다: 확인된 범위 폴더의 줄은 감추고, 이 폴더가 든 범위의 파일을 함께 넣는다.
/// 확인하지 못했거나 읽지 못한 범위 폴더는 보통 폴더 줄로 남긴다: 파일이 없어진 것처럼 보이지 않게
fn mix_scopes(dir: &str, items: &mut Vec<Entry>, asks: &[ScopeAsk]) -> (Vec<ZonePart>, Vec<ScopeSeen>) {
    let (mut parts, mut seen) = (Vec::new(), Vec::new());
    for ask in asks {
        let Some(s) = scope_seen(dir, ask) else { continue };
        if ask.show && parts.len() < u8::MAX as usize {
            let folder = util::join(dir, &s.now);
            let Ok(mut inner) = list_dir(&folder) else { continue };
            parts.push(ZonePart { folder: folder.clone(), tag: ask.tag.clone() });
            for e in &mut inner {
                e.target = Some(util::join(&folder, &e.name_string()).into());
                e.part = parts.len() as u8;
            }
            items.append(&mut inner);
        }
        seen.push(s);
    }
    let hidden: HashSet<String> = seen.iter().map(|s| sakadu::pane::top_key(&s.now)).collect();
    items.retain(|e| e.part > 0 || !e.is_dir() || !hidden.contains(&sakadu::pane::top_key(&e.name_string())));
    (parts, seen)
}

/// 공유 폴더를 확인하고 읽는다. 옮겨졌으면 옮겨 간 곳을 읽는다
fn spawn_zone(hwnd: HWND, tab: u64, generation: u64, zone: u8, ask: ZoneAsk) {
    let ZoneAsk { folder, want, scopes } = ask;
    let owner = shell::SendHwnd(hwnd);
    std::thread::spawn(move || {
        let _com = shell::ComInit::sta();
        let probe = probe(&folder, want);
        let at = match &probe {
            Probe::Ready(_) => Some(folder.clone()),
            Probe::Moved(to) => Some(to.clone()),
            _ => None,
        };
        let (mut parts, mut seen) = (Vec::new(), Vec::new());
        let result = match at {
            Some(dir) => list_dir(&dir).map(|mut items| {
                for e in &mut items {
                    e.target = Some(util::join(&dir, &e.name_string()).into());
                }
                (parts, seen) = mix_scopes(&dir, &mut items, &scopes);
                items
            }),
            None => Ok(Vec::new()),
        };
        shell::post_box(owner.get(), crate::WM_APP_ZONE, Box::new(ZoneRead { tab, generation, zone, folder, probe, result, parts, scopes: seen }));
    });
}

/// 공유 폴더 하나를 읽을 때 뒤 스레드에 넘길 것
struct ZoneAsk {
    folder: String,
    want: spaces::FolderId,
    scopes: Vec<ScopeAsk>,
}

/// 묶인 폴더 dir에서 본 공유 공간 s를 읽을 몫. 범위(#168)마다 dir이 들어 있는지와 이름표를 정해 둔다
fn zone_ask(s: &spaces::Space, dir: &str) -> ZoneAsk {
    let here = s.member_at(dir);
    let scopes = (0..s.scopes.len())
        .map(|k| {
            let seen = s.seen_by(Some(k));
            let show = here.is_some_and(|h| seen.contains(&h));
            ScopeAsk { name: s.scopes[k].name.clone(), want: s.scopes[k].id, show, tag: if show { s.tag(&seen, here) } else { None } }
        })
        .collect();
    ZoneAsk { folder: s.folder.clone(), want: s.folder_id, scopes }
}

/// Link 폴더를 연 탭의 구역(#168)을 읽을 몫: 묶인 폴더 바로 아래 항목만 (번호는 적어 두지 않아 견주지 않는다)
fn member_ask(folder: &str) -> ZoneAsk {
    ZoneAsk { folder: folder.to_string(), want: None, scopes: Vec::new() }
}

impl App {
    /// 폴더 목록이 왔다: 이 폴더가 묶인 공유 공간마다 구역을 두고 공유 폴더를 따로 읽는다.
    /// 이 폴더가 어느 Link의 Link 폴더면(#168) 거기에 묶인 폴더마다 구역을 둔다.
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
                reads.push(((zones.len() + 1) as u8, zone_ask(s, &dir)));
            }
            zones.push(Zone { collapsed, parts: old.map(|z| z.parts.clone()).unwrap_or_default(), linked: s.members.len(), ..Zone::new(&s.name, &s.folder, state) });
        }
        // Link 폴더를 직접 열었다: 묶인 폴더들을 아래에 (거꾸로 된 구역). 겹쳐서 읽지 않는 Link면 두지 않는다
        let link = self.spaces.of_folder(&dir).filter(|&i| on && !self.spaces.clashes(i)).and_then(|i| self.spaces.get(i));
        for (member, name) in link.iter().flat_map(|s| s.members.iter().zip(sakadu::link_scopes::labels(&s.members))) {
            let old = tab.zones.iter().find(|z| spaces::same_dir(&z.folder, member));
            // 다른 서버의 폴더는 눌러야 읽는다 (auto_read의 까닭과 같다)
            let auto = spaces::auto_read(&dir, member) || old.is_some_and(|z| z.state != ZoneState::Ask);
            let state = match (auto, old) {
                (false, _) => ZoneState::Ask,
                (true, Some(z)) if z.state == ZoneState::Ready => ZoneState::Ready,
                _ => ZoneState::Loading,
            };
            let collapsed = old.is_some_and(|z| z.collapsed) && state == ZoneState::Ready;
            if zones.len() >= u8::MAX as usize - 1 {
                break;
            }
            if auto && !collapsed {
                reads.push(((zones.len() + 1) as u8, member_ask(member)));
            }
            zones.push(Zone { collapsed, ..Zone::of_member(&name, member, state) });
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
        for (zone, ask) in reads {
            spawn_zone(self.hwnd, id, generation, zone, ask);
        }
    }

    /// 탭의 구역 하나를 (다시) 읽는다. 그 공유 폴더가 기록에 없으면 읽지 않는다
    fn read_zone(&self, p: usize, zone: u8) {
        let tab = self.panes[p].tab();
        let (Some(dir), Some(z)) = (tab.loc.dir(), tab.zones.get(zone as usize - 1)) else { return };
        if z.member {
            return spawn_zone(self.hwnd, tab.id, tab.generation, zone, member_ask(&z.folder));
        }
        if let Some(s) = self.spaces.of_folder(&z.folder).and_then(|i| self.spaces.get(i)) {
            spawn_zone(self.hwnd, tab.id, tab.generation, zone, zone_ask(s, dir));
        }
    }

    pub(super) fn on_zone(&mut self, r: ZoneRead) {
        let Some((p, t)) = self.find_tab(r.tab) else { return };
        let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
        let tab = &mut self.panes[p].tabs[t];
        let Some(z) = tab.zones.get(r.zone as usize - 1).filter(|z| tab.generation == r.generation && spaces::same_dir(&z.folder, &r.folder)) else { return };
        // 기록을 따라가게 한다: 처음 본 파일 번호를 적고, 사카두 밖에서 옮겨졌으면 새 경로로 (묶인 폴더의 구역은 적어 둘 것이 없다)
        let space = if z.member { None } else { self.spaces.of_folder(&r.folder) };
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
        // 범위 폴더(#168)의 이름이 밖에서 바뀌었거나 번호를 처음 알았으면 적어 둔다
        if let Some(i) = space {
            for s in &r.scopes {
                changed |= self.spaces.edit(i, |space| space.scope_found(&s.was, &s.now, s.id).then_some(())).is_some();
            }
        }
        if changed && let Err(e) = self.spaces.save() {
            crate::diag::log(|| format!("spaces: save failed: {e}"));
        }
        let tab = &mut self.panes[p].tabs[t];
        let ready = state == ZoneState::Ready;
        if ready && let (Probe::Moved(to), Some(z)) = (&r.probe, tab.zones.get_mut(r.zone as usize - 1)) {
            z.folder = to.clone();
        }
        if ready && let Some(z) = tab.zones.get_mut(r.zone as usize - 1) {
            z.parts = r.parts;
        }
        let items = if ready { r.result.unwrap_or_default() } else { Vec::new() };
        let picked = tab.set_zone(r.zone, state, items, sort, hidden);
        if self.panes[p].active == t {
            self.clamp_scroll(p);
            self.sync_watches();
            // 이 구역에 만든 새 폴더: 골랐으면 보이는 곳으로 옮기고 이름 상자를 연다 (load::on_listed와 같은 규칙)
            if let Some(r) = picked.filter(|r| r.rename || r.reveal) {
                self.ensure_visible(p);
                let found = r.cursor.as_deref().is_some_and(|c| self.panes[p].tab().cursor_is(c));
                if r.rename && found && p == self.active && self.edit_mode == EditMode::None {
                    self.begin_rename(p);
                }
            }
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
                self.read_zone(p, zone);
            }
            ZoneState::Ready => {
                let opening = z.collapsed;
                tab.toggle_zone(zone, sort, hidden);
                // 접혀 있는 동안은 읽지 않았다: 펼치면 새로 읽는다
                if opening {
                    self.read_zone(p, zone);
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
        let note = if on { "링크를 다시 보여요" } else { "링크를 숨겼어요" };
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

    /// 칸 p의 지금 탭에서 감시할 공유 폴더 (읽은 구역만)와, 그 안까지 볼지: 범위 폴더(#168)를 섞어 보이는 구역만 안까지 본다
    pub(super) fn zone_watches(&self, p: usize) -> [Option<(String, bool)>; ZONE_WATCH] {
        let mut ready = self.panes[p].tab().watched_zones().map(|z| (z.folder.clone(), !z.parts.is_empty()));
        std::array::from_fn(|_| ready.next())
    }
}

/// 새 Link 폴더를 모아 두는 폴더: Windows가 든 드라이브의 LINK (보통 C:\LINK)
pub(super) fn link_home() -> String {
    let drive = std::env::var("SystemDrive").ok().filter(|d| matches!(d.as_bytes(), [c, b':'] if c.is_ascii_alphabetic()));
    format!("{}\\{}", drive.as_deref().unwrap_or("C:"), spaces::HOME_NAME)
}

/// 모아 두는 폴더 home(없으면 만든다) 안에 Link 폴더 folder를 만든다. 만들 권한이 없거나, home 자리에 파일이나
/// 다른 곳을 가리키는 연결(정션)이 있거나, 그사이 folder가 생겼으면 false (연결을 따라가 엉뚱한 곳에 만들지 않는다).
/// home은 처음 쓸 때(비어 있을 때)만 숨긴다: 사용자가 숨김을 풀어 두었으면 다음 Link를 만들 때 다시 숨기지 않는다
fn make_in_home(home: &str, folder: &str) -> bool {
    let _ = std::fs::create_dir(home);
    if crate::space_probe::plain_dir(home).is_none() {
        return false;
    }
    let first = std::fs::read_dir(home).is_ok_and(|mut items| items.next().is_none());
    if std::fs::create_dir(folder).is_err() {
        return false;
    }
    if first {
        let hidden = crate::hide::apply(&[home.to_string()], true, &mut |_| {});
        if let Some((_, e)) = hidden.failed.first() {
            crate::diag::log(|| format!("spaces: hiding {} failed: {e}", spaces::HOME_NAME));
        }
    }
    true
}

/// 공유 공간 만들기 (폴더 우클릭 메뉴와 설정의 그림판. link_make). name_next면 만든 뒤 이름 상자를 연다. C:\LINK에 다음 번호로 만든다.
/// 거기에 만들 수 없으면 폴더 고르기 창을 띄워 고른 자리에 "링크 - 이름"으로 만든다 (App 빌림 밖에서)
pub(super) fn make_space(hwnd: HWND, pane: usize, members: Vec<String>, name: &str, name_next: bool) {
    // 표시해 둔 뒤 밖에서 지우거나 옮긴 폴더는 묶지 않는다 (없는 폴더가 구성 폴더로 남는다): 표시에서 빼고 알린다
    if let Some(gone) = members.iter().find(|m| !std::path::Path::new(m).is_dir()).cloned() {
        with_app(|a| {
            a.space_marks.unmark(&gone);
            a.make_failed(pane, format!("폴더를 찾을 수 없어 뺐어요: {}", util::file_name(&gone)));
        });
        return;
    }
    let there = |p: &str| std::fs::symlink_metadata(p).is_ok();
    let home = link_home();
    let planned = match with_app(|a| a.spaces.plan_home(&members, name, &home, there)) {
        Some(Ok(plan)) if make_in_home(&home, &plan.folder) => Some(plan),
        Some(Ok(_) | Err(spaces::Problem::PickPlace)) => None,
        Some(Err(problem)) => {
            with_app(|a| a.make_failed(pane, problem.text()));
            return;
        }
        None => return,
    };
    let plan = match planned {
        Some(plan) => plan,
        None => {
            let start = members.first().and_then(|m| util::parent(m));
            let title = format!("{home}를 쓸 수 없어요 · 링크 폴더를 만들 곳 고르기");
            let Some(place) = shell::pick_folder(hwnd, &title, start.as_deref()) else { return };
            let plan = match with_app(|a| a.spaces.plan_picked(&members, name, &place, there)) {
                Some(Ok(plan)) => plan,
                Some(Err(problem)) => {
                    with_app(|a| a.make_failed(pane, problem.text()));
                    return;
                }
                None => return,
            };
            if let Err(e) = std::fs::create_dir(&plan.folder) {
                with_app(|a| a.make_failed(pane, format!("링크 폴더를 만들지 못했어요: {}", sakadu::errtext::io(&e))));
                return;
            }
            plan
        }
    };
    let id = crate::undo::attrs_and_id(&plan.folder).map(|(_, id)| id);
    with_app(|a| a.space_made(pane, plan, id, name_next));
}

impl App {
    /// 공유 폴더를 만들었다: 기록에 넣고 저장한다. 저장하지 못하면 만든 빈 폴더를 치운다.
    /// 구성 폴더를 보고 있는 칸을 다시 읽는다. name_next면 이름을 바로 적을 수 있게 이름 상자를 연다 (새 폴더와 같다)
    fn space_made(&mut self, pane: usize, plan: spaces::NewSpace, id: spaces::FolderId, name_next: bool) {
        let folder = plan.folder.clone();
        let members = plan.members.clone();
        let i = self.spaces.add(plan, id);
        if let Err(e) = self.spaces.save() {
            self.spaces.remove(i);
            let _ = std::fs::remove_dir(&folder);
            self.make_failed(pane, format!("링크를 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
            return;
        }
        // 묶은 폴더는 표시를 푼다 (표시한 폴더로 만든 것이든, 한 폴더 안에서 고른 것이든)
        for m in &members {
            self.space_marks.unmark(m);
        }
        // 구성 폴더를 보는 칸(구역이 생긴다)과 공유 폴더가 든 폴더를 보는 칸(새 폴더 줄)을 다시 읽는다
        let parent = util::parent(&folder);
        for p in 0..self.layout.count() {
            let here = self.panes[p].tab().loc.dir().map(String::from);
            if here.is_some_and(|d| members.iter().any(|m| spaces::same_dir(m, &d)) || parent.as_deref().is_some_and(|q| spaces::same_dir(q, &d))) {
                self.load(p, true);
            }
        }
        // 네트워크 폴더면 그 자리를 볼 수 있는 사람이 공유 파일도 본다고 알린다
        let who = if is_local_path(&folder) { "" } else { " · 이 위치를 볼 수 있는 사람은 링크 파일도 볼 수 있어요" };
        // Link 함께 보기를 꺼 두었으면(#168) 연결된 폴더에 구역이 보이지 않는다고 알린다
        let hidden = if self.look.link_zones { "" } else { " · 링크 함께 보기가 꺼져 있어요" };
        if self.settings.is_some() {
            // 그림판에서는 새 그림이 곧 결과다: 알아야 할 것이 있을 때만 알린다
            self.clear_settings_note();
            if !who.is_empty() || !hidden.is_empty() {
                self.settings_note(format!("연결했어요{who}{hidden}"));
            }
            self.refresh_settings();
        } else {
            self.flash(pane, format!("폴더 {}개를 연결했어요{who}{hidden}", members.len()));
        }
        self.side_rows_moved();
        self.tip_tried(Tip::Link);
        if name_next {
            if self.settings.is_some() {
                self.begin_link_title(i);
            } else {
                self.name_new_link(i, &folder, &members);
            }
        }
    }

    /// 방금 만든 Link i의 이름 상자를 연다: 묶인 폴더를 보는 칸이 있으면 곧 생길 구역 머리글에 (다 읽으면 on_zone이 연다),
    /// 없으면 사이드바의 Link 줄에. 사이드바도 접혀 있으면 열지 않는다 (숨겨 둔 패널을 꺼내지 않는다)
    fn name_new_link(&mut self, i: usize, folder: &str, members: &[String]) {
        let here = |d: &str| members.iter().any(|m| spaces::same_dir(m, d)) && spaces::auto_read(d, folder);
        if self.look.link_zones && (0..self.layout.count()).any(|p| self.panes[p].tab().loc.dir().is_some_and(here)) {
            self.space_naming = Some(folder.to_string());
        } else if self.side_panel() == Some(Panel::Main) && !self.side_floating() {
            self.fold_links(false);
            self.begin_link_rename(i);
        }
    }

    /// 복사하는 것 가운데 공유 공간에 묶인 폴더가 있으면 알릴 말 (공유 파일은 그 폴더 안에 있지 않다)
    pub(super) fn member_copy_note(&self, paths: &[String]) -> Option<String> {
        let n = paths.iter().filter(|p| !self.spaces.of_member(p).is_empty()).count();
        (n > 0).then(|| "링크에 든 파일은 함께 복사되지 않아요".to_string())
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
            self.flash(pane, sakadu::ui::link_menu::unmarked_note(self.space_marks.len()));
            self.refresh_settings();
            return;
        }
        match sakadu::ui::link_menu::mark_all(&mut self.space_marks, &targets, &self.spaces) {
            Ok(note) => self.flash(pane, note),
            Err(problem) => return self.flash(pane, problem.text()),
        }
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
        let added = match sakadu::ui::link_menu::add_all(&mut self.spaces, k, &targets) {
            Ok(added) => added,
            Err(problem) => return self.flash(pane, problem.text()),
        };
        if added == 0 {
            return self.flash(pane, sakadu::ui::link_menu::added_note(&name, 0));
        }
        if let Err(e) = self.spaces.save() {
            self.spaces = before;
            return self.flash(pane, format!("링크를 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
        }
        for t in &targets {
            self.space_marks.unmark(t);
        }
        // 더한 폴더를 보는 칸과 그 Link 폴더를 보는 칸은 다시 읽는다 (목록 아래에 구역이 생긴다)
        let folder = self.spaces.get(k).map(|s| s.folder.clone());
        for p in 0..self.layout.count() {
            let here = self.panes[p].tab().loc.dir().map(String::from);
            if here.is_some_and(|d| targets.iter().chain(&folder).any(|t| spaces::same_dir(t, &d))) && matches!(self.panes[p].tab().state, LoadState::Ready) {
                self.load(p, true);
            }
        }
        let more = self.spaces.get(k).map(sakadu::ui::link_menu::joined_note).unwrap_or_default();
        self.flash(pane, format!("{}{more}", sakadu::ui::link_menu::added_note(&name, added)));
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
        // 따라오는 고정 묶음(맨 위 고정)과 붙은 폴더 줄(#225) 위는 이 폴더의 자리다 (그 아래로 지나가는 구역 줄은 가려져 있다)
        if y < grid.uncovered(&grid.stuck(&tab.tree_rows, g.list, tab.scroll), g.list).t {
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
        let l = zone_name_l(h, !tab.zones.get(zone as usize - 1)?.member) - SP_XS;
        (h.t >= g.list.t && h.b <= g.list.b).then(|| R::new(l, h.t, (l + 320.0).min(h.r).min(g.list.r - LIST_R_INSET), h.b))
    }

    /// 칸 p의 구역 머리글 h에서 눌러 고칠 수 있는 Link 이름 자리. Link 폴더를 연 탭의 연결된 폴더 이름은 고치지 않는다
    pub(super) fn zone_name_at(&self, p: usize, zone: u8, h: R) -> Option<R> {
        let z = self.panes[p].tab().zones.get((zone as usize).checked_sub(1)?).filter(|z| !z.member)?;
        Some(zone_name_area(h, self.zone_name_shown(p, zone, h, z.title())?))
    }

    /// 칸 p의 구역 머리글 h에 보이는 이름 글자의 폭 (그리기와 같은 계산: 좁은 칸에서는 뒤의 개수 자리만큼 줄어든다)
    fn zone_name_shown(&self, p: usize, zone: u8, h: R, title: &str) -> Option<f32> {
        let tab = self.panes[p].tab();
        let link = !tab.zones.get((zone as usize).checked_sub(1)?)?.member;
        let len = tab.shown_sections().iter().find(|s| s.zone == zone)?.len;
        let count = tab.zone_status(zone, len).map_or(0.0, |s| self.gfx.measure(&s, Font::Normal));
        let list = geom(self.pane_rect(p)?).list;
        Some(zone_name_w(h, link, self.gfx.measure(title, Font::Strong), count, list.r - LIST_R_INSET))
    }

    /// 이름이 잘린 구역 머리글에 올리면 전체 이름. 다 보이면 말풍선이 없다
    pub(super) fn zone_name_tip(&self, p: usize, zone: u8) -> Option<(R, String)> {
        let list = geom(self.pane_rect(p)?).list;
        let pane = &self.panes[p];
        let tab = pane.tab();
        let k = tab.shown_sections().iter().position(|s| s.zone == zone)?;
        let title = tab.zones.get((zone as usize).checked_sub(1)?)?.title();
        let h = Sectioned::of_tab(Grid::of(self.dlist(p, list), pane.view), tab, list).header(k, tab.scroll);
        let shown = self.zone_name_shown(p, zone, h, title)?;
        let at = R::new(h.l.max(list.l + SP_S), h.t, h.r.min(list.r - LIST_R_INSET), h.b);
        (self.gfx.measure(title, Font::Strong) > shown).then(|| (at, title.to_string()))
    }

    /// 설정에서 이름을 바꾸려는 공유 공간의 이름 상자를 열 수 있으면 연다: 보이는 칸 가운데 그 구역(구성 폴더를 볼 때)이나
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

    /// 공유 공간 이름 확정 (공유 폴더의 이름은 그대로 둔다)
    pub(super) fn commit_space_name(&mut self, p: usize, space: usize) {
        let text = edit_text(self.rename_edit);
        self.close_edit();
        let before = self.spaces.clone();
        match self.spaces.rename(space, &text) {
            Ok(false) => return,
            Ok(true) => {}
            Err(problem) => {
                self.make_failed(p, problem.text());
                return;
            }
        }
        if let Err(e) = self.spaces.save() {
            // 기록 전체를 바꾸기 전으로 되돌린다 (restore는 빼낸 공간을 다시 넣는 것이라 이름 바꾸기를 되돌리지 못한다)
            self.spaces = before;
            self.make_failed(p, format!("이름을 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
            return;
        }
        let Some(new) = self.spaces.get(space).cloned() else { return };
        // 뒤에 있는 탭까지 모두: 머리글은 구역의 이름을 바로 읽는다 (목록을 다시 읽지 않는다)
        for tab in self.panes.iter_mut().flat_map(|pane| &mut pane.tabs) {
            tab.rename_zone(&new.folder, &new.name);
        }
        // 번호뿐인 Link 폴더를 보고 있으면 창 제목도 새 이름으로
        self.update_title();
        self.refresh_settings();
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// 새 Link 폴더를 모아 두는 폴더는 없으면 만들고 그 폴더만 숨긴다. 사용자가 숨김을 풀어 두면 다시 숨기지 않는다.
    /// 그 자리에 파일이나 다른 곳을 가리키는 연결이 있으면 아무것도 만들지 않는다
    #[test]
    fn the_home_is_made_hidden_once_and_never_through_a_junction() {
        use std::os::windows::fs::MetadataExt;
        let d = crate::testutil::fresh_dir("link-home");
        let s = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let hidden = |p: &std::path::Path| std::fs::metadata(p).unwrap().file_attributes() & 2 != 0;
        let home = d.join("LINK");
        assert!(make_in_home(&s(&home), &s(&home.join("01"))));
        assert!(hidden(&home), "the home is hidden");
        assert!(home.join("01").is_dir() && !hidden(&home.join("01")), "the numbered folder is not");
        assert!(!make_in_home(&s(&home), &s(&home.join("01"))), "a folder that is already there is not taken over");
        crate::hide::apply(&[s(&home)], false, &mut |_| {});
        assert!(make_in_home(&s(&home), &s(&home.join("02"))));
        assert!(!hidden(&home), "shown again by the user");
        let file = d.join("파일");
        std::fs::write(&file, "x").unwrap();
        assert!(!make_in_home(&s(&file), &s(&file.join("01"))));
        let elsewhere = d.join("다른 곳");
        std::fs::create_dir(&elsewhere).unwrap();
        let junction = d.join("연결");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&junction).arg(&elsewhere).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        assert!(!make_in_home(&s(&junction), &s(&junction.join("01"))));
        assert!(std::fs::read_dir(&elsewhere).unwrap().next().is_none(), "nothing is made behind the junction");
        let _ = std::fs::remove_dir(&junction);
        let _ = std::fs::remove_dir_all(&d);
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

    /// 섞은 뒤의 목록: 이름과 몇 번째 범위에서 왔는지 (이름순)
    fn rows(items: &[Entry]) -> Vec<(String, u8)> {
        let mut v: Vec<(String, u8)> = items.iter().map(|e| (e.name_string(), e.part)).collect();
        v.sort();
        v
    }

    fn ask(name: &str, want: spaces::FolderId, show: bool) -> ScopeAsk {
        ScopeAsk { name: name.into(), want, show, tag: show.then(|| "봄과".to_string()) }
    }

    /// 이 폴더가 든 범위의 파일은 섞이고, 범위 폴더 줄은 (든 것도 들지 않은 것도) 보이지 않는다.
    /// 적어 둔 번호가 아니거나 연결(정션)이거나 없어진 범위는 읽지 않고, 있던 폴더 줄은 그대로 둔다
    #[test]
    fn scopes_mix_in_only_after_the_folder_is_confirmed() {
        let d = crate::testutil::fresh_dir("zone-scopes");
        let dir = d.to_string_lossy().into_owned();
        for f in ["가나·봄", "봄·여름", "다른 폴더로 바뀜", "보통"] {
            std::fs::create_dir(d.join(f)).unwrap();
            std::fs::write(d.join(f).join(format!("{f} 파일.txt")), b"x").unwrap();
        }
        std::fs::write(d.join("모두.txt"), b"x").unwrap();
        let id = |n: &str| crate::undo::attrs_and_id(&util::join(&dir, n)).map(|(_, id)| id);
        let (a, b) = (id("가나·봄"), id("봄·여름"));
        assert!(a.is_some() && a != b);

        let mut items = list_dir(&dir).unwrap();
        // '없음'은 폴더가 없다. '다른 폴더로 바뀜'은 적어 둔 번호의 폴더가 이미 Link 폴더 밖에 있다
        let gone = crate::testutil::fresh_dir("zone-scopes-gone");
        let gone = crate::undo::attrs_and_id(&gone.to_string_lossy()).map(|(_, id)| id);
        let asks = [ask("가나·봄", a, true), ask("봄·여름", b, false), ask("없음", None, true), ask("다른 폴더로 바뀜", gone, true)];
        let (parts, seen) = mix_scopes(&dir, &mut items, &asks);
        assert_eq!(rows(&items), [("가나·봄 파일.txt".to_string(), 1), ("다른 폴더로 바뀜".into(), 0), ("모두.txt".into(), 0), ("보통".into(), 0)]);
        assert_eq!(parts.iter().map(|p| (p.folder.clone(), p.tag.clone())).collect::<Vec<_>>(), [(util::join(&dir, "가나·봄"), Some("봄과".to_string()))]);
        assert_eq!(seen.iter().map(|s| (s.now.as_str(), s.id)).collect::<Vec<_>>(), [("가나·봄", a), ("봄·여름", b)]);
        // 섞인 파일은 진짜 자리를 가리킨다 (열기·지우기·끌기가 그 경로로 간다)
        let mixed = items.iter().find(|e| e.part == 1).unwrap();
        assert_eq!(mixed.target.as_deref(), Some(util::join(&util::join(&dir, "가나·봄"), "가나·봄 파일.txt").as_str()));

        // 밖에서 이름을 바꾸면 번호로 따라가고, 새 이름의 줄도 감춘다
        std::fs::rename(d.join("봄·여름"), d.join("새 이름")).unwrap();
        let mut items = list_dir(&dir).unwrap();
        let (_, seen) = mix_scopes(&dir, &mut items, &[ask("봄·여름", b, false)]);
        if let Some(s) = seen.first() {
            assert_eq!((s.was.as_str(), s.now.as_str()), ("봄·여름", "새 이름"));
            assert!(!rows(&items).iter().any(|(n, _)| n == "새 이름"));
        } else {
            // 번호로 찾을 수 없는 디스크(FAT 등)에서는 보통 폴더로 남는다
            assert!(rows(&items).iter().any(|(n, _)| n == "새 이름"));
        }

        // Link 폴더 밖으로 나간 범위 폴더는 읽지 않는다
        let out = crate::testutil::fresh_dir("zone-scopes-out");
        std::fs::rename(d.join("가나·봄"), out.join("가나·봄")).unwrap();
        let mut items = list_dir(&dir).unwrap();
        let (parts, seen) = mix_scopes(&dir, &mut items, &[ask("가나·봄", a, true)]);
        assert!(parts.is_empty() && seen.is_empty() && items.iter().all(|e| e.part == 0));
    }

    /// 범위 폴더 자리에 연결(정션)이 있으면 그 너머를 읽지 않는다: 남의 폴더가 Link 파일처럼 보이지 않게
    #[test]
    fn a_junction_in_place_of_a_scope_is_not_read() {
        let d = crate::testutil::fresh_dir("zone-scope-junction");
        let secret = crate::testutil::fresh_dir("zone-scope-secret");
        std::fs::write(secret.join("비밀.txt"), b"x").unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(d.join("가나·봄")).arg(&secret).output().is_ok_and(|o| o.status.success());
        if !made {
            return; // 정션을 만들 수 없는 디스크
        }
        let dir = d.to_string_lossy().into_owned();
        let mut items = list_dir(&dir).unwrap();
        let before = rows(&items);
        let (parts, seen) = mix_scopes(&dir, &mut items, &[ask("가나·봄", None, true)]);
        assert!(parts.is_empty() && seen.is_empty());
        assert_eq!(rows(&items), before);
    }
}
