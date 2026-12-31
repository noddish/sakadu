//! 파일 작업 (복사·이동·삭제·새 폴더·되돌리기)

use super::*;
use sakadu::pack::Work;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

impl App {
    // ---------- 파일 작업 ----------

    /// 칸 p가 압축 파일 안을 보고 있으면 읽기만 한다고 알리고 true (지우기·잘라내기·붙여넣기·새 폴더·이름 바꾸기를 막는다)
    pub(super) fn archive_read_only(&mut self, p: usize) -> bool {
        let inside = self.panes[p].tab().loc.dir().is_some_and(|d| crate::archive::archive_of(d).is_some());
        if inside {
            self.flash(p, "압축 파일 안은 읽기만 해요 · 꺼내려면 복사해서 다른 폴더에 붙여넣으세요");
        }
        inside
    }

    /// 칸 p의 탭이 연결이 끊긴 네트워크 폴더(마지막으로 본 목록)면 알리고 true.
    /// 그 목록의 항목에 셸을 부르면(메뉴, 복사, 열기, 새 폴더…) 끊긴 서버를 기다리느라 창이 수십 초 멈춘다
    pub(super) fn offline_blocked(&mut self, p: usize) -> bool {
        let offline = self.panes[p].tab().offline;
        if offline {
            self.flash(p, "연결이 끊겨 마지막으로 본 목록이에요 · 다시 연결되면 할 수 있어요");
        }
        offline
    }

    pub(super) fn delete(&mut self, p: usize, permanent: bool) {
        let tab = self.panes[p].tab();
        if tab.loc == Location::Computer || self.archive_read_only(p) || self.offline_blocked(p) {
            return;
        }
        let tab = self.panes[p].tab();
        // 선택을 풀어 둔 상태에서는 커서 항목으로 대신하지 않는다. 함께 고른 폴더 안의 것(트리 보기)은 폴더째 간다
        let paths = sakadu::pane::outermost(tab.marked_paths());
        if paths.is_empty() {
            self.flash(p, "지울 항목을 먼저 고르세요");
            return;
        }
        match tab.shared_ask(false, permanent, is_local_path) {
            Some(text) => self.pending.push(Deferred::AskThen { text, then: Box::new(Deferred::Delete { paths, permanent }) }),
            None => shell::spawn_file_op(self.hwnd, FileOp::Delete { paths, permanent }),
        }
    }

    /// Ctrl+Shift+C: 고른 항목의 경로를 글자로 복사한다 (한 줄에 하나, 따옴표 없이). 고른 게 없으면 지금 폴더
    pub(super) fn copy_paths(&mut self, p: usize) {
        let tab = self.panes[p].tab();
        let mut paths = tab.marked_paths();
        if paths.is_empty() {
            paths.extend(tab.loc.dir().map(String::from));
        }
        if paths.is_empty() {
            return;
        }
        let n = paths.len();
        if shell::set_clipboard_text(self.hwnd, &paths.join("\r\n")).is_ok() {
            self.flash(p, if n == 1 { format!("경로를 복사했어요: {}", paths[0]) } else { format!("경로 {n}개를 복사했어요") });
        }
    }

    /// 폴더 dir의 경로를 글자로 복사한다 (빈 곳 메뉴. Link 구역에서 열었으면 그 구역의 폴더)
    pub(super) fn copy_dir_path(&mut self, p: usize, dir: &str) {
        match shell::set_clipboard_text(self.hwnd, dir) {
            Ok(()) => self.flash(p, format!("경로를 복사했어요: {dir}")),
            Err(e) => self.flash(p, format!("경로를 복사할 수 없어요: {}", sakadu::errtext::win(&e))),
        }
    }

    /// 경로 줄의 복사 단추: 지금 폴더의 경로를 글자로 복사한다 (고른 항목과 상관없이)
    pub(super) fn copy_folder_path(&mut self, p: usize) {
        let t = self.panes[p].active;
        self.copy_tab_path(p, t);
    }

    /// 그 탭이 보이는 폴더의 경로를 클립보드에 (탭 메뉴의 "경로 복사". #164)
    pub(super) fn copy_tab_path(&mut self, p: usize, t: usize) {
        let Some(dir) = self.panes[p].tabs.get(t).and_then(|tab| tab.loc.dir()).map(String::from) else { return };
        self.copy_dir_path(p, &dir);
    }

    pub(super) fn copy(&mut self, p: usize, cut: bool) {
        if (cut && self.archive_read_only(p)) || self.offline_blocked(p) {
            return;
        }
        let tab = self.panes[p].tab();
        // 고른 것이 없으면(커서만 남은 상태) 아무것도 올리지 않는다 (탐색기와 같음)
        let paths = sakadu::pane::outermost(tab.marked_paths());
        if paths.is_empty() {
            self.flash(p, if cut { "잘라낼 항목을 먼저 고르세요" } else { "복사할 항목을 먼저 고르세요" });
            return;
        }
        // 알림은 클립보드에 실제로 올린 뒤에 띄운다 (modal.rs)
        let verb = Deferred::Verb { paths, verb: if cut { "cut" } else { "copy" }, pane: p };
        match tab.shared_ask(cut, false, is_local_path).filter(|_| cut) {
            Some(text) => self.pending.push(Deferred::AskThen { text, then: Box::new(verb) }),
            None => self.pending.push(verb),
        }
    }

    pub(super) fn paste(&mut self, p: usize) {
        if self.archive_read_only(p) || self.offline_blocked(p) {
            return;
        }
        // 커서가 공유 구역(#145)의 항목에 있으면 그 공유 폴더에 붙여 넣는다
        let tab = self.panes[p].tab();
        let zone = tab.cursor_entry().map_or(0, |e| e.zone);
        let dest = if zone > 0 { tab.zone_folder(zone).map(String::from) } else { tab.loc.dir().map(String::from) };
        if let Some(dest) = dest {
            // 방금 한 복사·잘라내기를 아직 클립보드에 올리는 중이면 다 올린 뒤에 붙여 넣는다 (on_clipped)
            if self.clip_jobs > 0 {
                self.paste_after_clip = Some((p, dest));
            } else {
                self.pending.push(Deferred::Paste { pane: p, dest });
            }
        }
    }

    /// 칸 p에 새 폴더를 만들 수 있는지 (도구 막대 단추를 흐리게 할지). 알림 없이 묻기만 한다:
    /// 흐린 단추를 눌러도 new_folder가 압축 파일 안·끊긴 폴더에서는 까닭을 알린다
    pub(super) fn can_new_folder(&self, p: usize) -> bool {
        let tab = self.panes[p].tab();
        !tab.offline && tab.loc.dir().is_some_and(|d| crate::archive::archive_of(d).is_none())
    }

    /// 새 폴더는 뒤 스레드에서 만든다: 잠든 외장 하드는 깨어날 때까지 몇 초 걸려 그동안 창이 멈춘다 (#189).
    /// 다 만들면 on_folder_made가 되돌리기 기록과 이름 상자를 맡는다
    /// Link 구역(#145)의 항목을 고르고 있으면 그 구역의 폴더에 만든다 (붙여넣기와 같다)
    pub(super) fn new_folder(&mut self, p: usize) {
        let tab = self.panes[p].tab();
        let zone = tab.cursor_entry().filter(|e| e.selected && e.zone > 0).and_then(|e| tab.zone_folder(e.zone));
        let Some(dir) = zone.or(tab.loc.dir()).map(String::from) else { return };
        self.new_folder_in(p, dir);
    }

    /// 칸 p에 보이는 폴더 dir(그 칸의 폴더나 Link 구역의 폴더)에 새 폴더를 만든다
    pub(super) fn new_folder_in(&mut self, p: usize, dir: String) {
        if self.archive_read_only(p) || self.offline_blocked(p) {
            return;
        }
        let tab = self.panes[p].tab();
        let (id, sel) = (tab.id, tab.sel_rev);
        let seq = self.probe_seq[p.min(3)];
        shell::spawn_post(self.hwnd, crate::WM_APP_FOLDER_MADE, false, move || {
            let result = make_folder(&dir);
            Some(FolderMade { pane: p, tab: id, sel, seq, dir, result })
        });
    }

    pub(super) fn on_folder_made(&mut self, m: FolderMade) {
        let p = m.pane;
        // 그사이 칸을 줄여 그 칸이 안 보이면 알림은 지금 칸에
        let shown = p < self.layout.count();
        let at = if shown { p } else { self.active };
        let (name, stamp) = match m.result {
            Ok(made) => made,
            Err(e) => return self.flash(at, format!("폴더를 만들 수 없어요: {}", sakadu::errtext::io(&e))),
        };
        let path = util::join(&m.dir, &name);
        // 만든 직후 표식을 남겨, 되돌릴 때 그사이 자료가 들어왔으면 지우지 않게 한다
        if let Some(s) = stamp {
            self.push_undo(crate::undo::Undo::Create(path.clone(), s));
        }
        // 이름 상자는 누른 그대로일 때만 연다: 그 칸이 보이는 지금 칸이고, 같은 탭·폴더이고, 그사이 고른 것을 바꾸거나
        // 이름 바꾸기·경로 입력을 시작하지 않았다. 디스크가 깨어나는 동안 다른 일을 시작했으면 그것을 건드리지 않고
        // (고른 것·스크롤은 지킨 채) 목록만 새로 읽고 만든 것을 알린다
        let tab = self.panes[at].tab();
        let still = shown
            && p == self.active
            && self.edit_mode == EditMode::None
            && tab.id == m.tab
            && tab.shows_dir(&m.dir)
            && tab.sel_rev == m.sel
            && self.probe_seq[p.min(3)] == m.seq;
        if !still {
            self.reload_dirs(std::slice::from_ref(&m.dir));
            return self.flash(at, format!("폴더를 만들었어요: {name}"));
        }
        // 필터에 걸려 새 폴더가 보이지 않으면 다른 항목에 이름 상자가 열리므로 필터를 먼저 푼다
        if !self.panes[p].tab().filter.is_empty() {
            self.clear_filter();
        }
        // Link 구역에 만들었으면 전체 경로로 고른다: 구역은 따로 읽어, 다 읽은 뒤에 이름 상자를 연다 (zones::on_zone)
        let tab = self.panes[p].tab_mut();
        let key = tab.restore_key(&path, &name);
        tab.restore = Some(Restore { rename: true, scroll: tab.scroll, cursor_index: tab.cursor, ..Restore::select(&key) });
        self.load(p, true);
    }

    pub(super) fn push_undo(&mut self, u: crate::undo::Undo) {
        crate::diag::log(|| format!("undo: recorded ({})", u.describe()));
        self.undo.push(u);
        self.undo_rev += 1;
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
    }

    /// Ctrl+Z: 이 앱에서 한 마지막 파일 작업을 되돌린다
    pub(super) fn undo_last(&mut self) {
        let p = self.active;
        // 진행 중인 작업은 끝나야 기록이 생긴다: 지금 되돌리면 그 앞 작업이 되돌려진다
        if shell::file_ops_running() {
            self.flash(p, "진행 중인 작업이 끝난 뒤 되돌릴 수 있어요");
            return;
        }
        match self.undo.pop() {
            Some(u) => {
                self.undo_rev += 1;
                self.flash(p, u.describe());
                let op = FileOp::Undo(u);
                self.hold_reloads(&op);
                shell::spawn_file_op(self.hwnd, op);
            }
            None => self.flash(p, "되돌릴 작업이 없어요"),
        }
    }

    pub(super) fn on_file_op(&mut self, mut r: shell::OpReport) {
        let _stage = crate::stall::stage("파일 작업 뒤처리");
        // 맨 위 고정이 이름 바꾸기·폴더 옮기기(되돌리기도)를 따라간다. 다시 읽기 전에: 새 목록이 새 이름으로 고정된다
        self.tops_follow(&r.moved);
        self.spaces_follow(&r.moved);
        // 이 작업 동안 미뤄 둔 다시 읽기를 푼다 (바로 아래에서 그 폴더를 다시 읽는다)
        for d in &r.held {
            if let Some(i) = self.reload_held.iter().position(|x| x == d) {
                self.reload_held.remove(i);
            }
        }
        let packed = r.packed.take();
        if let Some(k) = &packed {
            self.select_packed(&k.made);
        }
        // 바뀐 폴더를 보이는 칸은 셸 변경 알림을 기다리지 않고 바로 다시 읽는다 (선택·스크롤은 지킨다)
        self.reload_dirs(&r.dirs);
        let note = r.note.take().or(packed.map(|k| k.text));
        if let Some(u) = r.undo {
            // 옮기기·복사·휴지통·숨기기: 무엇을 했는지와 되돌리기 단추를 알림으로 (Ctrl+Z와 같은 기록을 쓴다)
            let (text, scope) = match self.scope_done_text(&u) {
                Some((text, paths)) => (Some(note.map_or(text.clone(), |n| format!("{text} · {n}"))), paths),
                None => (self.done_text(&u, note.as_deref()), Vec::new()),
            };
            let hid = matches!(u, crate::undo::Undo::Hidden { .. } | crate::undo::Undo::Packed { .. });
            self.push_undo(u);
            if let Some(text) = text {
                // 숨김 항목 보기가 켜져 있으면 목록이 그대로라 화면 읽기 프로그램은 바뀐 것을 모른다 (맨 위 고정과 같다).
                // 압축은 오래 걸려 끝난 것을 알려야 한다
                if hid {
                    a11y::say(&text);
                }
                let p = self.active;
                self.flash(p, text);
                self.toast_undo = Some((p, self.undo_rev));
                self.toast_scope = scope;
                set_timer(self.hwnd, TIMER_FLASH, UNDO_TOAST_MS);
            }
        } else if let Some(note) = note {
            a11y::say(&note);
            self.flash(self.active, note);
        }
        if let Some(o) = r.undone {
            self.on_undone(o);
        }
        if let Some(cut) = r.cut {
            self.after_cut_paste(cut);
        }
        // 복사·이동·삭제로 남은 용량이 바뀌었다
        self.refresh_places();
        // 고정한 미리 보기 파일의 이름이 바뀌었거나 옮겨졌거나 지워졌을 수 있다
        self.preview_pin_check();
    }

    /// 작업이 끝났을 때 알림에 쓸 말 (되돌리기 단추와 함께). 숨겼는데 숨김 항목 보기가 꺼져 있으면 다시 보는 키를 알려 준다.
    /// note: 바꾸지 못한 항목이 있었다는 말 (덧붙인다)
    fn done_text(&self, u: &crate::undo::Undo, note: Option<&str>) -> Option<String> {
        let mut text = u.done_text();
        if matches!(u, crate::undo::Undo::Hidden { hide: true, .. })
            && !self.show_hidden
            && note.is_none()
            && let Some(key) = self.keys.get(crate::keys::Action::Hidden)
        {
            text = text.map(|t| format!("{t} · {}로 보기", key.label()));
        }
        match (text, note) {
            (Some(t), Some(n)) => Some(format!("{t} · {n}")),
            (t, n) => t.or_else(|| n.map(String::from)),
        }
    }

    // ---------- 숨기기·숨김 풀기 (#191, crate::hide) ----------

    /// 칸 p에서 paths를 숨기거나 풀 수 있으면 지금 상태: Some(true)면 모두 숨김이다 (메뉴가 '숨김 풀기'를 보인다).
    /// 폴더가 아닌 곳(내 PC·시작 화면)·압축 파일 안·끊긴 목록이거나, 그 칸에서 고른 항목이 아닌 것이 섞였으면 None.
    /// 디스크를 읽지 않고 목록에 적힌 속성으로 정한다: 메뉴를 만들 때마다 부르므로 느려지면 안 된다 (바꿀 때 다시 읽는다)
    pub(super) fn hide_state(&self, p: usize, paths: &[String]) -> Option<bool> {
        let tab = self.panes.get(p)?.tab();
        if paths.is_empty() || tab.loc.dir().is_none() || tab.in_archive || tab.offline {
            return None;
        }
        let want: HashSet<String> = paths.iter().map(|x| x.to_lowercase()).collect();
        let (mut found, mut all) = (0, true);
        for e in tab.view.iter().map(|&i| &tab.entries[i as usize]).filter(|e| e.selected) {
            if tab.path_of(e).is_some_and(|path| want.contains(&path.to_lowercase())) {
                found += 1;
                all &= e.is_hidden();
            }
        }
        (found == want.len()).then_some(all)
    }

    /// 칸 p에서 paths를 숨기거나(hide) 숨김을 푼다. 뒷줄에서 바꾸고, 끝나면 그 폴더를 한 번 다시 읽고 되돌리기 알림을 띄운다 (on_file_op)
    pub(super) fn set_hidden(&mut self, p: usize, paths: Vec<String>, hide: bool) {
        if self.hide_state(p, &paths).is_none() {
            return;
        }
        let op = FileOp::Hide { paths, hide };
        self.hold_reloads(&op);
        shell::spawn_file_op(self.hwnd, op);
    }

    /// 단축키(Ctrl+Shift+H): 고른 항목을 숨긴다. 모두 숨김이면 푼다 (우클릭 메뉴와 같은 규칙: 일부만 숨겼으면 숨기기)
    pub(super) fn toggle_hidden_items(&mut self, p: usize) {
        if self.archive_read_only(p) || self.offline_blocked(p) {
            return;
        }
        // 커서만 남은 항목으로 대신하지 않는다 (지우기와 같다): 방금 풀어 둔 항목이 숨지 않게.
        // 고른 폴더 안의 것을 빼지(outermost) 않는다: 폴더와 그 안의 것을 함께 숨겨도 탈이 없다
        let paths = self.panes[p].tab().marked_paths();
        if paths.is_empty() {
            return self.flash(p, "숨길 항목을 먼저 고르세요");
        }
        match self.hide_state(p, &paths) {
            Some(all) => self.set_hidden(p, paths, !all),
            None => self.flash(p, "여기서는 숨길 수 없어요"),
        }
    }

    /// 오래 걸리는 숨기기와 압축의 진행을 알림 자리에 ("숨기는 중 1,200/5,000"). 끝나면 on_file_op의 알림이 이 글을 바꾼다
    /// (진행 알림은 작업이 끝났다는 알림보다 먼저 온다: 같은 일꾼이 차례로 보낸다)
    pub(super) fn on_op_step(&mut self, s: shell::OpStep) {
        let p = self.active;
        // 글만 바꾼다: flash는 부를 때마다 나타나는 움직임을 다시 시작해 깜박인다
        let fresh = self.panes[p].tab().message.is_none();
        self.toast_undo = None;
        self.panes[p].tab_mut().message = Some(s.text);
        if fresh {
            self.start_anim(|a| &mut a.toast_at);
        }
        set_timer(self.hwnd, TIMER_FLASH, FLASH_MS);
        self.invalidate();
    }

    // ---------- 압축하기·압축 풀기 (sakadu::pack) ----------

    /// 고른 것들을 zip 하나로 (명령 메뉴, 단축키). 지우기처럼 커서만 남은 항목으로 대신하지 않는다
    pub(super) fn zip_selected(&mut self, p: usize) {
        let paths = self.panes[p].tab().marked_paths();
        self.zip(p, paths);
    }

    /// paths를 zip 하나로 압축한다. 함께 고른 폴더 안의 것(트리 보기)은 폴더째 들어간다
    pub(super) fn zip(&mut self, p: usize, paths: Vec<String>) {
        if self.archive_read_only(p) || self.offline_blocked(p) {
            return;
        }
        let Some(dir) = self.panes[p].tab().loc.dir().map(String::from) else {
            return self.flash(p, "폴더를 연 뒤에 압축할 수 있어요");
        };
        let paths = sakadu::pane::outermost(paths);
        if paths.is_empty() {
            return self.flash(p, "압축할 항목을 먼저 고르세요");
        }
        self.pack(p, Work::zip(paths, &dir));
    }

    /// 고른 압축 파일들을 푼다. 압축 파일 안을 보고 있으면 그 압축 파일을 (명령 메뉴, 단축키)
    pub(super) fn unzip_selected(&mut self, p: usize) {
        let tab = self.panes[p].tab();
        let archives = match tab.loc.dir().and_then(crate::archive::archive_of) {
            Some(open) => vec![open],
            None => {
                let files = tab.view.iter().map(|&i| &tab.entries[i as usize]).filter(|e| e.selected && !e.is_dir());
                files.filter_map(|e| tab.path_of(e)).filter(|x| sakadu::archive_path::is_archive_name(x)).collect()
            }
        };
        self.unzip(p, archives);
    }

    /// 압축 파일들을 저마다 있는 폴더에 푼다
    pub(super) fn unzip(&mut self, p: usize, archives: Vec<String>) {
        if self.offline_blocked(p) {
            return;
        }
        if archives.is_empty() {
            return self.flash(p, "압축 파일을 먼저 고르세요");
        }
        self.pack(p, Work::Unzip { archives });
    }

    fn pack(&mut self, p: usize, work: Work) {
        if self.packing.is_some() {
            return self.flash(p, "앞의 압축이 끝난 뒤에 할 수 있어요 · Esc로 그만둘 수 있어요");
        }
        let tab = self.panes[p].tab();
        let stop = Arc::new(AtomicBool::new(false));
        self.packing = Some(Packing { stop: stop.clone(), pane: p, tab: tab.id, sel: tab.sel_rev });
        let op = FileOp::Pack { work, stop };
        self.hold_reloads(&op);
        shell::spawn_file_op(self.hwnd, op);
    }

    /// Esc: 도는 압축이 있으면 그만두게 하고 true. 만들던 것을 치우고 나면 on_file_op가 알린다
    pub(super) fn stop_packing(&mut self, p: usize) -> bool {
        // 이미 그만두게 했으면 Esc는 하던 대로 (필터·고르기 풀기)
        if self.packing.as_ref().is_none_or(|k| k.stop.swap(true, Ordering::Relaxed)) {
            return false;
        }
        self.flash(p, "그만두는 중…");
        true
    }

    /// 만든 것을 고른다: 누른 칸이 그대로이고(같은 탭, 그사이 고른 것을 바꾸지 않음) 만든 것이 보고 있는 폴더에 있을 때만.
    /// 부르는 쪽이 이어서 그 폴더를 다시 읽는다
    fn select_packed(&mut self, made: &[String]) {
        let Some(k) = self.packing.take() else { return };
        if k.pane >= self.layout.count() {
            return;
        }
        let tab = self.panes[k.pane].tab_mut();
        let here = |x: &String| util::parent(x).is_some_and(|d| tab.loc.dir().is_some_and(|dir| util::eq_path(dir, &d)));
        let names: Vec<String> = made.iter().filter(|x| here(x)).map(|x| util::file_name(x).to_string()).collect();
        if tab.id == k.tab && tab.sel_rev == k.sel && !names.is_empty() {
            tab.restore = Some(Restore { cursor: names.first().cloned(), selected: names, reveal: true, scroll: tab.scroll, cursor_index: tab.cursor, ..Default::default() });
        }
    }

    /// 이 작업이 도는 동안 그 폴더들을 폴더 변경 알림으로 다시 읽지 않는다 (숨기기와 그 되돌리기, 압축. on_file_op에서 푼다)
    fn hold_reloads(&mut self, op: &FileOp) {
        self.reload_held.extend(shell::held_dirs(op));
    }

    /// 칸 p가 다시 읽기를 미뤄 둔 폴더를 보이고 있는가
    pub(super) fn reload_held(&self, p: usize) -> bool {
        !self.reload_held.is_empty() && self.shows_dir(p, &self.reload_held)
    }

    // ---------- 맨 위에 고정 (#122, sakadu::tops) ----------

    /// 칸 p의 항목 path를 고정할 때 적을 폴더: 보는 폴더의 항목이면 그 폴더, 트리 보기에서 펼쳐 읽어 둔 폴더의 하위 항목이면 그 폴더 (#180).
    /// 폴더가 아닌 곳(내 PC)·압축 파일 안·끊긴 목록, 이 칸의 항목이 아닌 것(검색 결과)은 None
    fn pin_dir(&self, p: usize, path: &str) -> Option<String> {
        let tab = self.panes.get(p)?.tab();
        let dir = tab.loc.dir().filter(|_| !tab.in_archive && !tab.offline)?;
        let parent = util::parent(path)?;
        if sakadu::tops::dir_key(&parent) == sakadu::tops::dir_key(dir) {
            return Some(dir.to_string());
        }
        tab.open_dir_of(path)
    }

    /// 칸 p에서 paths를 맨 위에 고정하거나 풀 수 있으면 지금 상태: Some(true)면 모두 고정돼 있다 (메뉴가 '풀기'를 보인다).
    /// 고정할 폴더(pin_dir)를 찾지 못한 것이 하나라도 섞였으면 None. 여러 폴더의 항목이 섞인 것은 된다 (트리 보기)
    pub(super) fn top_state(&self, p: usize, paths: &[String]) -> Option<bool> {
        if paths.is_empty() {
            return None;
        }
        let mut all = true;
        for path in paths {
            let dir = self.pin_dir(p, path)?;
            all &= self.tops.is_top(&dir, util::file_name(path));
        }
        Some(all)
    }

    /// 칸 p에서 paths를 맨 위에 고정하거나(on) 푼다. 같은 폴더를 보이거나 펼쳐 둔 모든 탭이 함께 바뀐다.
    /// 여러 폴더의 항목이면 폴더마다 나눠 바꾸고 한 번에 저장한다. 한 폴더라도 자리가 모자라면 아무것도 바꾸지 않는다
    pub(super) fn pin_top(&mut self, p: usize, paths: &[String], on: bool) {
        // (폴더, 그 폴더의 이름들): 고른 차례대로
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for path in paths {
            let Some(dir) = self.pin_dir(p, path) else { return };
            let name = util::file_name(path).to_string();
            match groups.iter_mut().find(|(d, _)| sakadu::tops::dir_key(d) == sakadu::tops::dir_key(&dir)) {
                Some((_, names)) => names.push(name),
                None => groups.push((dir, vec![name])),
            }
        }
        if groups.is_empty() {
            return;
        }
        let tab = self.panes[p].tab();
        let root = tab.loc.dir().map(sakadu::tops::dir_key);
        let changes: Vec<(String, Vec<String>, Option<HashSet<String>>)> = groups
            .into_iter()
            .map(|(dir, names)| {
                // 다 읽은 목록을 보고 있을 때만 지금 없는 이름을 함께 치운다 (걸러 보기·숨김으로 안 보이는 항목도 있는 것이다).
                // 펼친 하위 폴더는 다 읽어 넣은 그 폴더의 하위 항목으로만 본다
                let present = if root.as_deref() == Some(&sakadu::tops::dir_key(&dir)) {
                    matches!(tab.state, LoadState::Ready).then(|| tab.entries.iter().map(|e| sakadu::pane::top_key(&e.name_string())).collect())
                } else {
                    tab.children_names(&dir)
                };
                (dir, names, present)
            })
            .collect();
        match self.tops.change_many(&changes, on) {
            Err(sakadu::tops::Refused::Full) => self.pin_note(p, sakadu::tops::full_note()),
            Ok(false) => {}
            Ok(true) => {
                let saved = self.tops.save();
                self.refresh_tops();
                match saved {
                    Err(e) => self.pin_note(p, format!("고정을 저장하지 못했어요: {}", sakadu::errtext::io(&e))),
                    Ok(()) => self.pin_note(p, sakadu::tops::note(on, paths.len())),
                }
                if on {
                    self.tip_tried(Tip::Top);
                }
            }
        }
        self.invalidate();
    }

    /// 단축키(Ctrl+P): 고른 항목(없으면 커서 항목)을 맨 위에 고정한다. 모두 고정돼 있으면 푼다 (우클릭 메뉴와 같은 규칙).
    /// 트리 보기에서 펼친 하위 항목은 그 폴더에 고정한다 (#180)
    pub(super) fn toggle_pin_top(&mut self, p: usize) {
        let paths = self.panes[p].tab().selected_paths();
        if paths.is_empty() {
            return self.pin_note(p, "고정할 파일이나 폴더가 없어요");
        }
        match self.top_state(p, &paths) {
            Some(all) => self.pin_top(p, &paths, !all),
            None => self.pin_note(p, "여기서는 맨 위에 고정할 수 없어요"),
        }
    }

    /// 사카두가 옮기거나 이름을 바꾼 폴더: 공유 공간(#145)의 공유 폴더·구성 폴더 기록이 따라간다
    pub(super) fn spaces_follow(&mut self, moved: &[(String, String)]) {
        let mut changed = false;
        let mut marks_changed = false;
        for (from, to) in moved {
            changed |= self.spaces.moved(from, to);
            // 묶으려고 표시해 둔 폴더도 따라간다 (저장하지 않는 목록이라 저장할 것은 없다)
            marks_changed |= self.space_marks.moved(from, to);
        }
        // 설정 창이 열려 있으면 공유 공간·'묶을 준비' 카드의 경로를 새로 (설정 창이 열린 채 칸에 끌어 놓아 옮길 수 있다)
        if changed || marks_changed {
            self.refresh_settings();
        }
        if changed {
            // 다른 드라이브로 옮기면 폴더의 파일 번호가 새로 생긴다: 옮겨진 공유 폴더의 번호를 새 자리에서 다시 읽는다
            // (그대로 두면 다음에 읽을 때 '다른 것이 있다'로 막힌다). 위 폴더째 옮긴 것도 같다
            for i in 0..self.spaces.list().len() {
                let Some(folder) = self.spaces.get(i).map(|s| s.folder.clone()) else { continue };
                let followed = moved.iter().any(|(_, to)| sakadu::spaces::same_dir(&folder, to) || sakadu::spaces::is_inside(&folder, to));
                if followed && let Some((_, id)) = crate::undo::attrs_and_id(&folder) {
                    self.spaces.set_folder_id(i, Some(id));
                    self.renumber_scopes(i);
                }
            }
            if let Err(e) = self.spaces.save() {
                crate::diag::log(|| format!("spaces: save failed: {e}"));
            }
            // 구역의 공유 폴더 경로가 바뀌었을 수 있다: 보이는 칸을 다시 읽어 구역을 새로 맞춘다
            for p in 0..self.layout.count() {
                if !self.panes[p].tab().zones.is_empty() {
                    self.load(p, true);
                }
            }
        }
    }

    /// 맨 위 고정의 결과를 화면 알림으로 보이고 화면 읽기 프로그램에도 읽어 준다: 커서 줄이 그대로라 화면 읽기 프로그램은 바뀐 것을 모른다
    fn pin_note(&mut self, p: usize, msg: impl Into<String>) {
        let msg = msg.into();
        a11y::say(&msg);
        self.flash(p, msg);
    }

    /// 사카두가 옮기거나 이름을 바꾼 항목들 (원래 경로, 새 경로): 고정이 따라간다
    pub(super) fn tops_follow(&mut self, moved: &[(String, String)]) {
        let mut changed = false;
        for (from, to) in moved {
            changed |= self.tops.moved(from, to);
        }
        if changed {
            if let Err(e) = self.tops.save() {
                crate::diag::log(|| format!("tops: save failed: {e}"));
            }
            self.refresh_tops();
        }
    }

    /// 고정이 바뀌었다: 모든 탭에 그 폴더의 고정을 다시 넣고, 바뀐 탭만 다시 늘어놓는다 (커서·선택은 같은 항목에 남는다)
    fn refresh_tops(&mut self) {
        let hidden = self.show_hidden;
        for pane in &mut self.panes {
            let sort = pane.sort;
            for tab in &mut pane.tabs {
                let keys = match tab.loc.dir() {
                    Some(dir) if !tab.in_archive => self.tops.keys(dir),
                    _ => Default::default(),
                };
                // 둘 다 부른다 (||는 뒤를 건너뛴다)
                let root = tab.set_tops(keys);
                let subs = tab.set_sub_tops(sub_tops_for(&self.tops, tab));
                if root || subs {
                    tab.rebuild_view(sort, hidden);
                }
            }
        }
        self.clamp_all();
        self.layout_edits();
        self.invalidate();
    }

    /// dirs 가운데 하나를 보이는 칸을 다시 읽는다. 트레이에 숨어 있으면 다시 보일 때 읽는다
    pub(super) fn reload_dirs(&mut self, dirs: &[String]) {
        // 범위 폴더(#168)가 바뀌면 그 Link를 보이는 칸 모두: 이 작업으로 새로 보이게 된 폴더의 칸은 그 범위 폴더를 아직 모른다
        let links: Vec<String> = dirs.iter().filter_map(|d| self.spaces.part_at(d)).filter(|(_, k)| k.is_some()).filter_map(|(i, _)| self.spaces.get(i)).map(|s| s.folder.clone()).collect();
        let with_links = [dirs, &links].concat();
        let dirs = if links.is_empty() { dirs } else { &with_links };
        let visible = unsafe { IsWindowVisible(self.hwnd) }.as_bool();
        for p in 0..self.layout.count() {
            if !self.shows_dir(p, dirs) {
                continue;
            }
            if visible {
                self.load(p, true);
            } else {
                self.stale[p] = true;
            }
        }
        if !dirs.is_empty() {
            self.pal_requery();
        }
    }

    /// 칸 p가 dirs 가운데 하나를 보이고 있는가: 그 칸의 폴더이거나, 읽어 보이는 공유 구역의 폴더이거나,
    /// 트리 보기에서 펼쳐 둔 폴더면 (구역은 칸마다 셋까지만 감시하고, 펼친 폴더는 감시가 닿지 않을 수 있다:
    /// 드라이브 맨 위는 그 안까지 보지 않는다. 그런 곳은 reload_dirs로만 새로 읽는다. 다시 읽으면 펼친 폴더도 다시 읽는다)
    fn shows_dir(&self, p: usize, dirs: &[String]) -> bool {
        let tab = self.panes[p].tab();
        tab.loc.dir().is_some_and(|d| dirs.iter().any(|x| util::eq_path(x, d)))
            || tab.zones.iter().any(|z| z.state == ZoneState::Ready && !z.collapsed && dirs.iter().any(|x| sakadu::spaces::same_dir(x, &z.folder)))
            || (tab.tree_on() && dirs.iter().any(|x| tab.is_expanded(x)))
    }

    /// 되돌리기가 일부만 됐으면 알리고, 실패한 항목은 기록으로 되돌려 놓아 다시 시도할 수 있게 한다
    pub(super) fn on_undone(&mut self, o: crate::undo::Undone) {
        let failed = o.retry.as_ref().map_or(0, |r| r.len());
        if let Some(r) = o.retry {
            self.push_undo(r);
        }
        let changed = match o.changed.as_slice() {
            [] => String::new(),
            [one] => format!("‘{}’ 항목은 그사이 바뀌었거나 없어져 그대로 두었어요", util::file_name(one)),
            many => format!("{}개는 그사이 바뀌었거나 없어져 그대로 두었어요", many.len()),
        };
        let msg = match (failed, changed.is_empty()) {
            (0, true) => return,
            (0, false) => changed,
            (n, true) => format!("{n}개를 되돌리지 못했어요 · 다시 되돌리면 한 번 더 해 봐요"),
            (n, false) => format!("{n}개를 되돌리지 못했어요(다시 되돌리면 한 번 더 해 봐요) · {changed}"),
        };
        self.flash(self.active, msg);
    }

    /// 알림의 되돌리기: 알린 뒤로 다른 작업·되돌리기가 없었을 때만 (그 작업이 기록 맨 위에 있다)
    pub(super) fn toast_undo_click(&mut self, p: usize) {
        let ours = self.toast_undo.is_some_and(|(tp, rev)| tp == p && rev == self.undo_rev);
        self.panes[p].tab_mut().message = None;
        self.toast_undo = None;
        if ours {
            self.undo_last();
        }
        self.invalidate();
    }

    /// 칸 p의 알림 자리: 알약과 그 안의 단추들
    pub(super) fn toast_rects(&self, p: usize) -> Option<ToastRects> {
        let r = self.pane_rect(p)?;
        let m = self.panes[p].tab().message.as_ref()?;
        let g = &self.gfx;
        let list = geom(r).list;
        let undo = self.toast_undo.is_some_and(|(tp, rev)| tp == p && rev == self.undo_rev);
        let bw = |label: &str| g.measure(label, Font::Normal) + 24.0;
        let undo_w = if undo { bw(TOAST_UNDO) + 8.0 } else { 0.0 };
        let scope_w = if undo && !self.toast_scope.is_empty() { bw(TOAST_SCOPE) + 8.0 } else { 0.0 };
        let extra = undo_w + scope_w;
        let tw = g.measure(m, Font::Normal).min((r.w() - 80.0 - extra).max(40.0));
        let cx = r.cx();
        let w = tw + 30.0 + extra;
        let pill = R::new(cx - w / 2.0, list.b - 52.0, cx + w / 2.0, list.b - 16.0);
        let btn = |r: f32, w: f32| (w > 0.0).then(|| R::new(r - (w - 8.0), pill.t + 5.0, r, pill.b - 5.0));
        Some(ToastRects { pill, undo: btn(pill.r - 6.0, undo_w), scope: btn(pill.r - 6.0 - undo_w, scope_w) })
    }

    /// 잘라내기 붙여넣기가 끝나면 클립보드를 정리한다. 다 옮겼으면 비우고, 남은 파일이 있으면 그것만 다시 잘라 둔다.
    /// 그사이 사용자가 다른 것을 복사했으면 건드리지 않는다
    pub(super) fn after_cut_paste(&mut self, cut: shell::CutLeft) {
        self.moving.end(cut.id);
        let untouched = shell::clipboard_seq() == cut.seq || shell::clipboard_files().is_some_and(|(paths, is_move)| is_move && paths == cut.clip);
        if !untouched || cut.left == cut.clip {
            return;
        }
        if cut.left.is_empty() {
            shell::clear_clipboard();
        } else if let Err(e) = shell::set_clipboard_files(self.hwnd, &cut.left, true) {
            crate::diag::log(|| format!("cut: could not keep remaining files on clipboard: {e}"));
        }
    }

    pub(super) fn properties(&mut self, p: usize) {
        if self.offline_blocked(p) {
            return;
        }
        let tab = self.panes[p].tab();
        let any_selected = tab.selection_stats().0 > 0;
        let paths = if any_selected {
            tab.selected_paths()
        } else {
            match tab.loc.dir() {
                Some(d) => vec![d.to_string()],
                None => return,
            }
        };
        self.pending.push(Deferred::Verb { paths, verb: "properties", pane: self.active });
    }

    pub(super) fn context_menu_at_cursor(&mut self, p: usize) {
        if self.offline_blocked(p) {
            return;
        }
        let Some((list, grid)) = self.grid(p) else { return };
        let tab = self.panes[p].tab();
        let it = grid.place(&self.stuck(p), tab.cursor, tab.scroll);
        let pt = self.to_screen(it.l + 36.0, it.b.clamp(list.t, list.b));
        // 고른 것이 없으면 빈 곳 메뉴 (커서만 남은 항목의 메뉴를 띄우지 않는다). 빈 곳 메뉴가 없는 내 PC는 커서 항목
        let dir = tab.loc.dir().map(String::from);
        let paths = sakadu::pane::outermost(if dir.is_none() { tab.selected_paths() } else { tab.marked_paths() });
        // 키보드 메뉴는 Shift+F10으로도 연다: Shift를 탐색기 메뉴로 읽지 않는다
        self.pending.push(Deferred::Menu { pane: p, paths, dir, pt, shift: false });
    }
}

/// 알림의 자리 (toast_rects)
pub(super) struct ToastRects {
    pub(super) pill: R,
    /// 되돌리기 단추
    pub(super) undo: Option<R>,
    /// 그 왼쪽의 '범위 바꾸기' 단추 (Link 폴더에 넣었을 때, #168)
    pub(super) scope: Option<R>,
}

/// 도는 압축하기·압축 풀기: 그만두게 하는 것과, 끝났을 때 만든 것을 고를 자리 (누른 때의 칸·탭·고르기 번호)
pub(super) struct Packing {
    stop: Arc<AtomicBool>,
    pane: usize,
    tab: u64,
    sel: u64,
}

/// 뒤 스레드에서 새 폴더를 만든 결과 (WM_APP_FOLDER_MADE)
pub struct FolderMade {
    pane: usize,
    /// 누른 때의 탭. 그사이 칸이 다른 탭으로 바뀌었으면 이름 상자를 열지 않는다
    tab: u64,
    /// 누른 때의 고르기 번호(Tab::sel_rev)와 칸의 요청 번호(App::probe_seq). 그사이 바뀌었으면 사용자가 다른 일을 시작한 것
    sel: u64,
    seq: u64,
    dir: String,
    /// (만든 이름, 되돌리기 표식)
    result: std::io::Result<(String, Option<crate::undo::Stamp>)>,
}

/// 탭이 펼쳐 둔 폴더마다 고정한 이름 (Tab::set_sub_tops에 넣는다, #180). 고정이 없는 폴더는 넣지 않는다. 압축 파일 안은 없다
pub(super) fn sub_tops_for(tops: &sakadu::tops::Tops, tab: &sakadu::pane::Tab) -> std::collections::HashMap<String, HashSet<String>> {
    if tab.in_archive || tab.expanded.is_empty() {
        return Default::default();
    }
    tab.expanded.iter().map(|(k, dir)| (k.clone(), tops.keys(dir))).filter(|(_, names)| !names.is_empty()).collect()
}

/// dir에 "새 폴더", "새 폴더 (2)" … 가운데 비어 있는 첫 이름으로 폴더를 만든다 (디스크를 읽고 쓴다: 뒤 스레드에서)
fn make_folder(dir: &str) -> std::io::Result<(String, Option<crate::undo::Stamp>)> {
    for n in 1..10_000 {
        let name = if n == 1 { "새 폴더".to_string() } else { format!("새 폴더 ({n})") };
        let path = util::join(dir, &name);
        if shell::exists(&path) {
            continue;
        }
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok((name, crate::undo::stamp(&path, true))),
            // 그사이 같은 이름이 생겼다 (새 폴더를 빠르게 두 번 눌렀을 때 등): 다음 이름으로
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}
