//! 폴더 목록 불러오기와 그 결과 반영

use super::*;

/// 빈 곳 메뉴의 셸 확장 줄(반디집의 '새 폴더', 새로 만들기 등)은 항목을 만들어도 사카두에 알리지 않는다. 탐색기는 그 항목을
/// 골라 이름 상자를 열어 주지만, 사카두에서는 목록 어딘가에 조용히 생겨서 걸러 보기 중이거나 항목이 많으면 아무 일도 없는 것처럼
/// 보였다 (#101). 실행한 뒤 잠깐 그 탭을 지켜보다가 새로 생긴 항목을 골라 보여 준다
pub(super) struct MenuWatch {
    tab: u64,
    /// 실행할 때 보던 폴더 (그사이 다른 폴더로 옮기면 그 폴더의 항목을 새 항목으로 보지 않게)
    dir: String,
    /// 실행하기 전에 있던 이름 (소문자)
    before: std::collections::HashSet<String>,
    until: std::time::Instant,
    /// 새 항목이 하나뿐이면 이름 상자를 연다. 붙여넣기·실행 취소처럼 있던 것을 가져오는 줄은 고르기만 한다
    rename: bool,
}

/// 메뉴 줄을 실행한 뒤 새 항목을 기다리는 시간. 셸이 폴더 변경을 알려 목록을 다시 읽기까지보다는 넉넉하게,
/// 그사이 다른 프로그램이 우연히 만든 파일을 고르지 않을 만큼은 짧게
const MENU_WATCH: std::time::Duration = std::time::Duration::from_secs(3);

/// before에 없던 항목의 이름 (목록에 온 순서)
fn new_names(before: &std::collections::HashSet<String>, entries: &[Entry]) -> Vec<String> {
    entries.iter().map(|e| e.name_string()).filter(|n| !before.contains(&n.to_lowercase())).collect()
}

/// 폴더를 열 때 셸 메뉴를 미리 만들어 둘 파일 수 (#188)
const MENU_WARM_BATCH: usize = 8;
/// 처음 보는 종류를 찾을 때 볼 항목 수 (아주 큰 폴더에서도 목록 반영이 늦지 않게)
const MENU_WARM_SCAN: usize = 10_000;
/// 셸 메뉴를 미리 만들지 않을 파일 속성: 연결(재분석 지점: 심볼릭 링크, OneDrive 같은 클라우드 파일), 오프라인,
/// 열거나 읽으면 내려받는 파일. 셸 확장이 파일을 읽으면 다른 곳을 찾아가거나 내려받기를 시작할 수 있다
const MENU_WARM_SKIP_ATTRS: u32 = 0x400 | 0x1000 | 0x4_0000 | 0x40_0000;

/// 셸 메뉴를 미리 만들어 둘 파일: 아직 해 보지 않은 종류(types에 없는 확장자, 소문자)마다 목록에 먼저 온 파일 하나 (종류, 경로).
/// 숨긴 파일, 바로 가기(메뉴를 만들 때 가리키는 곳을 찾아가 네트워크를 기다릴 수 있다), 위 속성의 파일,
/// 인터넷에서 받은 파일이라 건너뛴 경로(skipped)는 뺀다
fn menu_samples(dir: &str, entries: &[Entry], types: &std::collections::BTreeSet<String>, skipped: &std::collections::BTreeSet<String>) -> Vec<(String, String)> {
    let room = shell::MENU_WARM_TYPES.saturating_sub(types.len()).min(MENU_WARM_BATCH);
    let mut out: Vec<(String, String)> = Vec::new();
    for e in entries.iter().take(MENU_WARM_SCAN) {
        if out.len() >= room {
            break;
        }
        if e.kind != Kind::File || e.is_hidden() || e.attrs & MENU_WARM_SKIP_ATTRS != 0 {
            continue;
        }
        let ext = e.ext_lower();
        if matches!(ext.as_str(), "lnk" | "url") || types.contains(&ext) || out.iter().any(|(x, _)| *x == ext) {
            continue;
        }
        let path = util::join(dir, &e.name_string());
        if !skipped.contains(&path) {
            out.push((ext, path));
        }
    }
    out
}

/// 폴더가 Windows가 깔린 드라이브(windir의 드라이브)에 있는지. 셸 메뉴 미리 만들기는 여기서만 한다 (#188):
/// USB 외장 하드도 고정 디스크로 잡혀 드라이브 종류만으로는 가릴 수 없다
fn on_windows_drive(dir: &str, windir: &str) -> bool {
    let (d, w) = (dir.as_bytes(), windir.as_bytes());
    d.len() >= 3 && w.len() >= 3 && d[1] == b':' && d[2] == b'\\' && w[1] == b':' && d[0].is_ascii_alphabetic() && d[0].eq_ignore_ascii_case(&w[0])
}

impl App {
    /// 빈 곳 메뉴의 셸 확장 줄을 실행하기 직전: 칸 p의 탭을 잠깐 지켜본다 (MenuWatch)
    pub(super) fn watch_menu_result(&mut self, p: usize, verb: &str) {
        let tab = self.panes[p].tab();
        self.menu_watch = match tab.loc.dir() {
            Some(dir) if !tab.in_archive && !tab.offline && matches!(tab.state, LoadState::Ready) => Some(MenuWatch {
                tab: tab.id,
                dir: dir.to_string(),
                before: tab.entries.iter().map(|e| e.name_string().to_lowercase()).collect(),
                until: std::time::Instant::now() + MENU_WATCH,
                rename: !["paste", "pastelink", "undo", "redo"].iter().any(|v| verb.eq_ignore_ascii_case(v)),
            }),
            _ => None,
        };
    }

    // ---------- 목록 불러오기 ----------

    pub(super) fn load(&mut self, p: usize, keep: bool) {
        let t = self.panes[p].active;
        self.load_at(p, t, keep);
    }

    /// keep이면 지금 목록을 보여 둔 채 새로 읽고, 선택·스크롤을 되살린다
    pub(super) fn load_at(&mut self, p: usize, t: usize, keep: bool) {
        let tab = &mut self.panes[p].tabs[t];
        tab.generation += 1;
        if keep {
            if tab.restore.is_none() {
                tab.restore = Some(tab.snapshot());
            }
            // 열지 못했던 폴더를 다시 읽을 때는 다시 "불러오는 중"으로 (오류 글이 그대로 남아 아무 일도 없는 것처럼 보이지 않게)
            if !matches!(tab.state, LoadState::Ready) {
                tab.state = LoadState::Loading;
            }
        } else {
            tab.state = LoadState::Loading;
        }
        if tab.loc != Location::Start {
            tab.loading_since = Some(std::time::Instant::now());
            set_timer(self.hwnd, TIMER_LOADING, LOADING_SHOW_MS as u32 + 20);
        }
        spawn_listing(self.hwnd, tab.id, tab.generation, tab.loc.clone());
    }

    pub(super) fn find_tab(&self, id: u64) -> Option<(usize, usize)> {
        self.panes.iter().enumerate().find_map(|(p, pane)| pane.tabs.iter().position(|t| t.id == id).map(|t| (p, t)))
    }

    pub(super) fn on_listed(&mut self, l: Listed) {
        let _stage = crate::stall::stage("목록 반영");
        let Some((p, t)) = self.find_tab(l.tab) else { return };
        let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
        let tree = self.panes[p].view == ViewMode::Tree;
        let is_active = t == self.panes[p].active;
        let tab = &mut self.panes[p].tabs[t];
        if tab.generation != l.generation {
            return;
        }
        // 트리 보기: 새 목록을 늘어놓을 때 펼친 하위 항목도 함께 (압축 파일 안과 끊긴 폴더에서는 펴지 않는다)
        tab.tree = tree && !l.archive;
        let waited = tab.loading_since.take().is_some();
        tab.in_archive = l.archive;
        let ok = l.result.is_ok();
        let mut went_offline = false;
        let mut unfiltered = false;
        let mut tree_seen = false;
        // 이 폴더에서 맨 위에 고정한 이름: 목록을 적용하기 전에 넣어 두면 정렬과 같은 단계에서 맨 위로 간다 (깜빡임 없음).
        // 끊긴 폴더의 기억한 목록에도 보인다. 압축 파일 안과 내 PC에는 고정이 없다
        tab.tops = match tab.loc.dir() {
            Some(dir) if !l.archive => self.tops.keys(dir),
            _ => Default::default(),
        };
        let restore = match l.result {
            Ok(entries) => {
                if let Some(dir) = tab.loc.dir().filter(|_| !l.archive) {
                    self.folders.observe(dir, &entries);
                    // 사이드바 폴더 트리가 이 폴더의 하위 폴더를 읽어 두었으면 새 목록으로 맞춘다 (새로 만든 하위 폴더도 펼칠 수 있게)
                    tree_seen = self.tree.observe(dir, &entries);
                    // 네트워크 폴더는 마지막으로 본 목록을 기억해 둔다 (연결이 끊기면 흐리게 보여 준다)
                    if !is_local_path(dir) && entries.len() <= 20_000 {
                        // 폴더 수(64)와 항목 수 합(NET_CACHE_ITEMS)을 함께 묶는다: 큰 NAS 폴더를 여럿 다니면 수백 MB까지 쌓였다
                        let items: usize = self.net_cache.iter().filter(|(k, _)| **k != dir.to_lowercase()).map(|(_, v)| v.len()).sum();
                        if self.net_cache.len() >= 64 || items + entries.len() > NET_CACHE_ITEMS {
                            self.net_cache.clear();
                        }
                        self.net_cache.insert(dir.to_lowercase(), entries.clone());
                    }
                }
                tab.offline = false;
                tab.net_fix = None;
                // 보는 폴더에 Office 문서가 있으면 훑어보기 도우미를 미리 띄운다: 시스템 글꼴을 읽는 1–2초를 Space를 누르기 전에 끝내 둔다
                if is_active && !l.archive && entries.iter().any(|e| e.kind == crate::listing::Kind::File && crate::office::is_office_ext(&e.ext_lower())) {
                    crate::office::warm_up();
                }
                // 처음 보는 파일 종류는 셸 메뉴를 뒤에서 미리 만들어 둔다: 종류마다 첫 우클릭이 확장을 불러오느라 수백 ms 더 걸린다 (#188).
                // Windows가 깔린 드라이브만 (외장·네트워크 디스크는 메뉴를 만들 때 디스크를 깨우거나 기다릴 수 있다)
                if is_active
                    && let Some(dir) = tab.loc.dir().filter(|_| !l.archive)
                    && std::env::var("WINDIR").is_ok_and(|w| on_windows_drive(dir, &w))
                {
                    let (types, skipped) = shell::menu_warm_known();
                    let samples = menu_samples(dir, &entries, &types, &skipped);
                    // 드라이브 안의 연결(정션 등)을 거쳐 다른 디스크에 닿는 폴더는 뺀다
                    if !samples.is_empty() && crate::origin::on_fixed_disk(dir) {
                        shell::warm_menu_types(samples);
                    }
                }
                // 메뉴 줄로 새로 생긴 항목: 골라서 보이는 곳으로, 하나뿐이면 이름 상자까지 (MenuWatch)
                if let Some(w) = self.menu_watch.take() {
                    let live = std::time::Instant::now() <= w.until;
                    let here = w.tab == l.tab && tab.loc.dir() == Some(w.dir.as_str());
                    let fresh = if here && live { new_names(&w.before, &entries) } else { Vec::new() };
                    if !fresh.is_empty() {
                        // 걸러 보기에 걸려 안 보이면 이름 상자가 엉뚱한 항목에 열리므로 먼저 푼다 (새 폴더 단축키와 같다)
                        if !tab.filter.is_empty() {
                            tab.filter.clear();
                            unfiltered = true;
                        }
                        let rename = w.rename && fresh.len() == 1;
                        tab.restore = Some(Restore { cursor: fresh.first().cloned(), selected: fresh, reveal: true, rename, scroll: tab.scroll, cursor_index: tab.cursor, ..Default::default() });
                    } else if live && (here || w.tab != l.tab) {
                        // 아직 안 생겼거나 다른 탭의 목록이면 다음에 읽을 때 다시 본다 (그 탭이 다른 폴더로 옮겼으면 그만 본다)
                        self.menu_watch = Some(w);
                    }
                }
                // 공유 구역(#145)의 항목은 구역을 새로 읽을 때까지 그대로 둔다 (start_zones가 맞춘다)
                let mut entries = entries;
                // 고른 표시는 되살리기(restore)가 다시 정한다
                entries.extend(tab.entries.iter().filter(|e| e.zone > 0).cloned().map(|mut e| {
                    e.selected = false;
                    e
                }));
                tab.set_entries(entries, sort, hidden)
            }
            Err(msg) => {
                // 로그인이 필요하면 단추를 보이고, 닿지 못한 것이면 기억한 목록을 흐리게
                let cached = match (&l.net, tab.loc.dir()) {
                    (Some(f), _) if f.ask => None,
                    (_, Some(dir)) if !is_local_path(dir) => self.net_cache.get(&dir.to_lowercase()).cloned(),
                    _ => None,
                };
                tab.net_fix = l.net.clone();
                match cached {
                    Some(entries) => {
                        went_offline = !tab.offline && is_active;
                        tab.offline = true;
                        tab.set_entries(entries, sort, hidden)
                    }
                    None => {
                        tab.offline = false;
                        tab.clear_list();
                        tab.state = LoadState::Error(msg);
                        None
                    }
                }
            }
        };
        if ok {
            self.start_zones(p, t);
            // 막 만든 공유 공간: 공유 폴더 줄이 보이면 이름 상자를 연다 (구역은 다 읽은 뒤에 on_zone이 본다)
            if self.panes[p].active == t {
                self.try_space_naming();
            }
        }
        // 지워졌거나 옮겨진 폴더는 시작 화면의 최근 위치에서 뺀다 (잠깐 못 연 것은 그대로)
        if l.gone {
            if let Some(d) = self.panes[p].tabs[t].loc.dir().map(str::to_string) {
                self.forget_recent(&d);
            }
        }
        // 새 항목을 보이려고 걸러 보기를 풀었으면 입력 상자도 비운다
        if unfiltered && p == self.active && self.panes[p].active == t {
            self.set_filter_edit_text("");
        }
        if self.panes[p].active == t {
            self.clamp_scroll(p);
            // 이름을 바꾸는 중이면 상자는 아래에서 바꾸던 줄로 커서를 되돌린 뒤에 놓는다. 여기서 먼저 놓으면
            // 위에 파일이 생긴 만큼 줄이 밀려 화면 밖으로 보고 반쯤 친 이름으로 바꿔 버린다
            if p == self.active && self.edit_mode != EditMode::Rename(p) {
                self.layout_edits();
            }
            if let Some(r) = restore {
                if r.reveal {
                    self.ensure_visible(p);
                }
                // 고르려던 항목(새 폴더)을 실제로 찾았을 때만: 못 찾았는데 열면 엉뚱한 항목의 이름이 바뀐다
                let found = self.panes[p].tab().cursor_entry().map(|e| e.name_string().to_lowercase()) == r.cursor.as_ref().map(|c| c.to_lowercase());
                if r.rename && p == self.active && found && self.edit_mode == EditMode::None {
                    self.begin_rename(p);
                }
            }
            // 이름을 바꾸는 중에 목록이 다시 오면(폴더 감시, 앞선 작업의 고르기) 상자를 바꾸던 항목에 그대로 둔다
            if self.edit_mode == EditMode::Rename(p) {
                if let Some(path) = self.rename.as_ref().filter(|c| c.tab == l.tab).map(|c| c.path.clone()) {
                    let tab = self.panes[p].tab_mut();
                    // 경로로 찾는다: 트리 보기의 펼친 폴더나 공유 구역(#145)에 같은 이름이 있을 수 있다
                    match tab.view_index_of(&path) {
                        Some(vi) => {
                            tab.cursor = vi;
                            tab.anchor = vi;
                            let i = tab.view[vi] as usize;
                            tab.entries[i].selected = true;
                            // 줄이 밀려 화면 밖으로 나갔어도 상자가 따라가게 보이는 곳으로 스크롤한다
                            self.ensure_visible(p);
                        }
                        None => {
                            self.cancel_edit();
                            self.flash(p, "바꾸던 항목이 다른 곳에서 지워졌거나 옮겨졌어요");
                        }
                    }
                }
            }
            if self.edit_mode == EditMode::Rename(p) {
                self.layout_edits();
            }
            // 다 읽은 폴더를 이제 감시한다 (읽기 전에는 꺼진 NAS를 기다리며 멈출 수 있어 미뤄 두었다)
            if ok {
                self.sync_watches();
            }
            if waited {
                self.refresh_cursor();
            }
        }
        // 펼친 폴더도 다시 읽는다 (F5·폴더 감시로 다시 읽을 때 하위 항목도 따라오게)
        if ok {
            self.request_tree(p, t, true);
        }
        if self.panes[p].tabs.get(t).is_some_and(|tab| tab.offline) {
            if went_offline {
                self.flash(p, "연결이 끊겨 마지막으로 본 목록을 보여 줘요 · 다시 연결되면 저절로 새로 고쳐요");
            }
            set_timer(self.hwnd, TIMER_OFFLINE, 10_000);
        }
        if tree_seen {
            self.tree_changed();
        }
        self.invalidate();
    }

    /// 네트워크 연결(로그인 창)이 끝났다: 되면 그 탭을 다시 읽고, 안 됐으면 까닭을 알린다 (취소는 조용히)
    pub(super) fn after_net_fix(&mut self, tab: u64, r: u32) {
        let Some((p, t)) = self.find_tab(tab) else { return };
        match r {
            0 => self.load_at(p, t, true),
            1223 => {}
            e => {
                let msg = sakadu::errtext::win32(e);
                self.flash(p, format!("연결하지 못했어요 · {msg}"));
            }
        }
        self.invalidate();
    }

    /// 열지 못한 네트워크 폴더의 로그인·다시 연결 단추 (목록 자리 안내 글 아래)
    pub(super) fn net_button(&self, p: usize) -> Option<(R, &'static str)> {
        let tab = self.panes[p].tab();
        let f = tab.net_fix.as_ref().filter(|_| matches!(tab.state, LoadState::Error(_)))?;
        let list = geom(self.pane_rect(p)?).list;
        let label = if f.ask { "로그인" } else { "다시 연결" };
        let w = self.gfx.measure(label, Font::Normal) + 32.0;
        Some((R::new(list.l + 24.0, list.t + 120.0, list.l + 24.0 + w, list.t + 152.0), label))
    }

    pub(super) fn net_fix_click(&mut self, p: usize) {
        let tab = self.panes[p].tab();
        if let Some(f) = tab.net_fix.clone() {
            self.pending.push(Deferred::NetFix { tab: tab.id, share: f.share, ask: f.ask });
        }
    }

    pub(super) fn on_icons(&mut self, ic: IconsReady) {
        let Some((p, t)) = self.find_tab(ic.tab) else { return };
        let tab = &mut self.panes[p].tabs[t];
        if tab.generation != ic.generation {
            return;
        }
        for (i, icon) in ic.icons {
            if let Some(e) = tab.entries.get_mut(i as usize) {
                e.icon = icon;
            }
        }
        self.invalidate();
    }

    // ---------- 트리 보기 (#150) ----------

    /// 칸 p의 탭들을 칸의 보기에 맞춘다: 트리 보기면 펼친 하위 항목을 보이고(읽지 않은 것은 읽고), 아니면 숨긴다
    pub(super) fn sync_tree(&mut self, p: usize) {
        let want = self.panes[p].view == ViewMode::Tree;
        let (sort, hidden) = (self.panes[p].sort, self.show_hidden);
        for tab in &mut self.panes[p].tabs {
            let want = want && !tab.in_archive;
            if tab.tree != want {
                tab.tree = want;
                if matches!(tab.state, LoadState::Ready) {
                    tab.rebuild_view(sort, hidden);
                }
            }
        }
        let t = self.panes[p].active;
        self.request_tree(p, t, false);
        self.sync_watches();
    }

    /// 탭의 펼친 폴더 가운데 읽을 것을 뒤에서 읽는다. all이면 이미 읽은 것도 다시 (그 탭을 다시 읽을 때)
    pub(super) fn request_tree(&mut self, p: usize, t: usize, all: bool) {
        let tab = &self.panes[p].tabs[t];
        if !tab.tree_on() || tab.offline || !matches!(tab.state, LoadState::Ready) {
            return;
        }
        let id = tab.id;
        for dir in tab.tree_to_read(all) {
            if self.tree_pending.insert((id, sakadu::pane::tree_key(&dir))) {
                spawn_child_listing(self.hwnd, id, dir);
            }
        }
    }

    /// 칸 p의 줄 vi 폴더를 펴거나 접는다 (트리 보기에서 ▸를 누르거나 →·←)
    pub(super) fn toggle_tree(&mut self, p: usize, vi: usize, open: bool) {
        let tab = self.panes[p].tab();
        if !tab.tree_on() {
            return;
        }
        let Some(path) = tab.entry_at(vi).filter(|e| e.is_dir()).and_then(|e| tab.path_of(e)) else { return };
        if matches!(self.edit_mode, EditMode::Rename(e) if e == p) {
            self.commit_rename();
        }
        let tab = self.panes[p].tab_mut();
        let changed = if open { tab.expand(&path) } else { tab.collapse(&path) };
        if changed {
            let t = self.panes[p].active;
            self.request_tree(p, t, false);
            self.sync_watches();
            self.clamp_scroll(p);
            self.layout_edits();
            self.invalidate();
        }
    }

    /// 트리 보기의 →·←: →는 접힌 폴더를 펴고 펼친 폴더면 첫 하위 항목으로, ←는 펼친 폴더를 접고 아니면 부모 폴더로 (탐색기 트리와 같다)
    pub(super) fn tree_key(&mut self, p: usize, right: bool) {
        let tab = self.panes[p].tab();
        let vi = tab.cursor;
        let (Some(tr), Some(e)) = (tab.tree_rows.get(vi).copied(), tab.entry_at(vi)) else { return };
        // 공유 구역(#145)의 폴더는 펼치지 않는다
        let dir = e.kind == Kind::Dir && e.zone == 0;
        let first_child = tab.tree_rows.get(vi + 1).is_some_and(|n| n.depth > tr.depth);
        let parent = tab.tree_parent(vi);
        match (right, dir, tr.open) {
            (true, true, false) | (false, true, true) => return self.toggle_tree(p, vi, right),
            (true, true, true) if first_child => self.panes[p].tab_mut().select_only(vi + 1),
            (false, _, _) if parent.is_some() => self.panes[p].tab_mut().select_only(parent.unwrap_or(vi)),
            _ => return,
        }
        self.ensure_visible(p);
        self.invalidate();
    }

    pub(super) fn on_child_listed(&mut self, c: ChildListed) {
        let key = sakadu::pane::tree_key(&c.dir);
        self.tree_pending.remove(&(c.tab, key));
        let Some((p, t)) = self.find_tab(c.tab) else { return };
        match c.result {
            Ok(kids) => {
                let tab = &mut self.panes[p].tabs[t];
                if !tab.set_children(&c.dir, kids) {
                    return;
                }
                // 그 안에서 펼쳐 두었던 폴더가 이제 목록에 보이면 이어서 읽는다
                self.request_tree(p, t, false);
            }
            Err(msg) => {
                // 읽지 못한 폴더(권한 없음, 그사이 지워짐)는 접고 까닭을 알린다
                if self.panes[p].tabs[t].collapse(&c.dir) && t == self.panes[p].active {
                    self.flash(p, format!("‘{}’ 폴더를 펼치지 못했어요 · {msg}", util::file_name(&c.dir)));
                }
            }
        }
        if t == self.panes[p].active {
            self.clamp_scroll(p);
            if p == self.active && self.edit_mode != EditMode::Rename(p) {
                self.layout_edits();
            }
            self.sync_watches();
        }
        self.invalidate();
    }

    pub(super) fn sync_watches(&mut self) {
        // 다 읽은 폴더만 감시한다. 읽는 중이거나 열지 못한 폴더(꺼진 NAS)는 등록이 네트워크를 오래 기다릴 수 있다.
        // 등록·해제는 따로 도는 일꾼이 하므로 창은 기다리지 않는다.
        // 트리 보기에서 펼친 폴더가 있으면 그 안까지 본다 (펼친 폴더가 바뀌어도 다시 읽게)
        let own: [Option<(String, bool)>; 4] = std::array::from_fn(|p| {
            (p < self.layout.count())
                .then(|| {
                    let tab = self.panes[p].tab();
                    // 압축 파일 안은 감시하지 않는다 (바뀌면 F5로 다시 읽는다)
                    tab.loc
                        .dir()
                        .filter(|d| matches!(tab.state, LoadState::Ready) || (matches!(tab.state, LoadState::Loading) && is_local_path(d)))
                        .filter(|d| crate::archive::archive_of(d).is_none())
                        // 드라이브 맨 위(C:\)는 그 안까지 보지 않는다: 디스크 어디서든 바뀔 때마다 다시 읽게 된다 (그때는 F5)
                        .map(|d| (d.to_string(), tab.tree_on() && !tab.expanded.is_empty() && util::parent(d).is_some()))
                })
                .flatten()
        });
        // 그 뒤 자리: 칸마다 읽은 공유 폴더 (자리 s는 칸 s % 4)
        let zones: Vec<[Option<String>; zones::ZONE_WATCH]> = (0..4).map(|p| if p < self.layout.count() { self.zone_watches(p) } else { Default::default() }).collect();
        let want: [Option<(String, bool)>; shell::WATCH_SLOTS] = std::array::from_fn(|s| if s < 4 { own[s].clone() } else { zones[s % 4][s / 4 - 1].clone().map(|d| (d, false)) });
        let pane_retry = std::mem::take(&mut self.watch_retry);
        let retry: [bool; shell::WATCH_SLOTS] = std::array::from_fn(|s| pane_retry[s % 4]);
        if want == self.watches && !retry.contains(&true) {
            return;
        }
        self.watches = want.clone();
        shell::set_watches(self.hwnd, WM_APP_NOTIFY, want, retry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_names_are_the_ones_missing_from_before_ignoring_case() {
        let before: std::collections::HashSet<String> = ["a001.txt", "readme"].iter().map(|s| s.to_string()).collect();
        let entries = [Entry::from_str("a001.txt", Kind::File), Entry::from_str("README", Kind::File), Entry::from_str("새 폴더", Kind::Dir)];
        assert_eq!(new_names(&before, &entries), ["새 폴더"]);
        assert!(new_names(&before, &entries[..2]).is_empty());
    }

    type Set = std::collections::BTreeSet<String>;

    #[test]
    fn menu_samples_take_one_file_per_new_type() {
        let mut hidden = Entry::from_str("thumbs.db", Kind::File);
        hidden.attrs |= crate::listing::ATTR_HIDDEN;
        // OneDrive에만 있는 파일(읽으면 내려받는다)과 심볼릭 링크는 건너뛴다
        let mut cloud = Entry::from_str("클라우드.pdf", Kind::File);
        cloud.attrs |= 0x40_0000;
        let mut link = Entry::from_str("링크.pdf", Kind::File);
        link.attrs |= 0x400;
        let entries = [
            Entry::from_str("사진", Kind::Dir),
            Entry::from_str("a.PNG", Kind::File),
            Entry::from_str("b.png", Kind::File),
            Entry::from_str("메모.txt", Kind::File),
            Entry::from_str("README", Kind::File),
            Entry::from_str("바로 가기.lnk", Kind::File),
            hidden,
            cloud,
            link,
            Entry::from_str("c.jpg", Kind::File),
        ];
        let types: Set = ["jpg".to_string()].into_iter().collect();
        let got = menu_samples("C:\\자료", &entries, &types, &Set::new());
        assert_eq!(
            got,
            [("png".to_string(), "C:\\자료\\a.PNG".to_string()), ("txt".to_string(), "C:\\자료\\메모.txt".to_string()), (String::new(), "C:\\자료\\README".to_string())]
        );
        // 드라이브 맨 위에서도 경로가 맞다
        assert_eq!(menu_samples("C:\\", &entries[1..2], &Set::new(), &Set::new())[0].1, "C:\\a.PNG");
    }

    /// 인터넷에서 받은 파일이라 건너뛴 경로는 다시 고르지 않고, 같은 종류의 다른 파일을 고른다
    #[test]
    fn menu_samples_pass_over_skipped_files() {
        let entries = [Entry::from_str("받은.pdf", Kind::File), Entry::from_str("내.pdf", Kind::File)];
        let skipped: Set = ["C:\\d\\받은.pdf".to_string()].into_iter().collect();
        assert_eq!(menu_samples("C:\\d", &entries, &Set::new(), &skipped), [("pdf".to_string(), "C:\\d\\내.pdf".to_string())]);
        let both: Set = ["C:\\d\\받은.pdf".to_string(), "C:\\d\\내.pdf".to_string()].into_iter().collect();
        assert!(menu_samples("C:\\d", &entries, &Set::new(), &both).is_empty());
    }

    #[test]
    fn menu_samples_stop_at_the_batch_and_total_limits() {
        let entries: Vec<Entry> = (0..20).map(|i| Entry::from_str(&format!("f.e{i}"), Kind::File)).collect();
        assert_eq!(menu_samples("C:\\d", &entries, &Set::new(), &Set::new()).len(), MENU_WARM_BATCH);
        let almost: Set = (0..shell::MENU_WARM_TYPES - 3).map(|i| format!("x{i}")).collect();
        assert_eq!(menu_samples("C:\\d", &entries, &almost, &Set::new()).len(), 3);
        let full: Set = (0..shell::MENU_WARM_TYPES).map(|i| format!("x{i}")).collect();
        assert!(menu_samples("C:\\d", &entries, &full, &Set::new()).is_empty());
    }

    #[test]
    fn menu_warm_only_on_the_windows_drive() {
        assert!(on_windows_drive("C:\\Users\\me\\사진", "C:\\WINDOWS"));
        assert!(on_windows_drive("c:\\", "C:\\Windows"));
        assert!(!on_windows_drive("D:\\자료", "C:\\WINDOWS"));
        assert!(!on_windows_drive("\\\\nas\\공유", "C:\\WINDOWS"));
        assert!(!on_windows_drive("C:", "C:\\WINDOWS"));
        assert!(!on_windows_drive("C:\\자료", ""));
    }
}
