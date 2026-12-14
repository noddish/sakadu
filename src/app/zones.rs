//! 공유 공간(#145)의 구역: 묶인 폴더를 열면 공유 폴더를 따로 읽어 목록 맨 아래에 붙인다.
//! 공유 폴더는 읽기 전에 확인한다 (space_probe): 연결(정션)이나 다른 폴더로 바뀌었으면 읽지 않는다

use super::*;
use crate::space_probe::{Probe, probe};
use sakadu::spaces;

/// 한 칸에서 감시하는 공유 폴더 수 (shell::WATCH_SLOTS와 맞춘다: 칸마다 자기 폴더 하나 + 이만큼)
pub(super) const ZONE_WATCH: usize = 3;
const _: () = assert!(shell::WATCH_SLOTS == 4 * (1 + ZONE_WATCH));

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
        for i in self.spaces.of_member(&dir) {
            let Some(s) = self.spaces.get(i) else { continue };
            let old = tab.zones.iter().find(|z| spaces::same_dir(&z.folder, &s.folder));
            let auto = spaces::auto_read(&dir, &s.folder) || old.is_some_and(|z| z.state != ZoneState::Ask);
            let state = match (auto, old) {
                (false, _) => ZoneState::Ask,
                (true, Some(z)) if z.state == ZoneState::Ready => ZoneState::Ready,
                _ => ZoneState::Loading,
            };
            if auto && zones.len() < u8::MAX as usize - 1 {
                reads.push(((zones.len() + 1) as u8, s.folder.clone(), s.folder_id));
            }
            zones.push(Zone { name: s.name.clone(), folder: s.folder.clone(), state, collapsed: old.is_some_and(|z| z.collapsed), cut: 0 });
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
            (Probe::Ready(id), Ok(_)) => {
                if let Some(i) = space {
                    changed |= self.spaces.set_folder_id(i, *id);
                }
                ZoneState::Ready
            }
            (Probe::Moved(to), Ok(_)) => {
                if let Some(i) = space {
                    changed |= self.spaces.relocate(i, to);
                }
                ZoneState::Ready
            }
            (Probe::Ready(_) | Probe::Moved(_), Err(why)) => ZoneState::Error(why.clone()),
            (Probe::Missing, _) => ZoneState::Missing,
            (Probe::Unreachable, _) => ZoneState::Unreachable,
            (Probe::Replaced, _) => ZoneState::Replaced,
        };
        if changed && let Err(e) = self.spaces.save() {
            crate::diag::log(|| format!("spaces: save failed: {e}"));
        }
        let tab = &mut self.panes[p].tabs[t];
        if let (Probe::Moved(to), Some(z)) = (&r.probe, tab.zones.get_mut(r.zone as usize - 1)) {
            z.folder = to.clone();
        }
        tab.set_zone(r.zone, state, r.result.unwrap_or_default(), sort, hidden);
        if self.panes[p].active == t {
            self.clamp_scroll(p);
            self.sync_watches();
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
                tab.toggle_zone(zone, sort, hidden);
                self.clamp_scroll(p);
            }
            ZoneState::Loading | ZoneState::Replaced => {}
        }
        self.invalidate();
    }

    /// 칸 p의 지금 탭에서 감시할 공유 폴더 (읽은 구역만)
    pub(super) fn zone_watches(&self, p: usize) -> [Option<String>; ZONE_WATCH] {
        let tab = self.panes[p].tab();
        let mut ready = tab.zones.iter().filter(|z| z.state == ZoneState::Ready).map(|z| z.folder.clone());
        std::array::from_fn(|_| ready.next())
    }
}
