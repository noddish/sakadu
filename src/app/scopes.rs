//! 범위 있는 Link (#168): Link 파일마다 함께 볼 폴더를 고른다. 규칙과 기록은 sakadu::link_scopes, 메뉴 말은 sakadu::ui::link_menu.
//! 좁히는 일은 사카두가 만든 범위 폴더(Link 폴더 바로 아래의 진짜 폴더)로 옮기는 것이라 Ctrl+Z가 그대로 된다

use super::*;
use crate::popup::Entry as MenuEntry;
use crate::space_probe::{Probe, probe};
use sakadu::link_scopes;
use sakadu::spaces::{self, Space};
use sakadu::ui::link_menu::{self, ScopeLine};

/// '함께 볼 폴더' 하위 메뉴: 어느 Link의 파일들인지, 줄들, 메뉴를 만든 때의 묶인 폴더들(줄이 그 번호로 가리킨다).
/// 줄이 없으면 하위 메뉴를 두지 않는다
#[derive(Clone, PartialEq, Default)]
pub(super) struct ScopeMenu {
    link: String,
    members: Vec<String>,
    here: Option<usize>,
    lines: Vec<ScopeLine>,
}

impl ScopeMenu {
    /// 시험용: 줄이 '모두' 하나뿐인 메뉴
    #[cfg(test)]
    pub(super) fn sample() -> ScopeMenu {
        ScopeMenu { link: "D:\\Link".into(), members: Vec::new(), here: None, lines: vec![ScopeLine::All { on: true }] }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// (메뉴 번호, 글, 체크). 폴더 이름의 &는 글자 그대로
    pub(super) fn labels(&self) -> Vec<(u32, String, bool)> {
        self.lines
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let text = match l {
                    ScopeLine::All { .. } => "모두(&A)".to_string(),
                    ScopeLine::Only { label, .. } => modal::menu_text(label),
                    ScopeLine::Pick => format!("{}(&P)", l.label()),
                };
                (ID_SCOPE + k as u32, text, matches!(l, ScopeLine::All { on: true } | ScopeLine::Only { on: true, .. }))
            })
            .collect()
    }

    pub(super) fn entries(&self) -> Vec<MenuEntry> {
        self.labels().into_iter().map(|(id, text, on)| MenuEntry::check(id, &text, on)).collect()
    }

    /// 고른 줄 id를 한다. 이 하위 메뉴의 줄이 아니면 false. App을 빌린 채로 부르지 않는다 (여럿 고르기가 메뉴를 다시 띄운다)
    pub(super) fn run(&self, hwnd: HWND, pane: usize, paths: &[String], pt: POINT, id: u32) -> bool {
        let Some(line) = id.checked_sub(ID_SCOPE).and_then(|k| self.lines.get(k as usize)) else { return false };
        let seen = match line {
            ScopeLine::All { .. } => (0..self.members.len()).collect(),
            ScopeLine::Only { seen, .. } => seen.clone(),
            ScopeLine::Pick => match self.pick(hwnd, pt) {
                Some(seen) => seen,
                None => return true,
            },
        };
        // 메뉴가 떠 있는 사이 묶인 폴더가 바뀌었을 수 있다: 번호가 아니라 폴더로 넘긴다
        let dirs: Vec<String> = seen.iter().filter_map(|&i| self.members.get(i).cloned()).collect();
        with_app(|a| a.set_scope(pane, &self.link, paths, &dirs));
        true
    }

    /// 여럿 고르기: 폴더를 하나씩 켜고 끄는 메뉴. 줄을 누르면 체크만 바뀌고 메뉴가 그 자리에 다시 뜬다.
    /// 지금 폴더(here)는 늘 함께 보므로 줄이 없다. 그만두면 None
    fn pick(&self, hwnd: HWND, pt: POINT) -> Option<Vec<usize>> {
        const DONE: u32 = 1;
        const FIRST: u32 = 2;
        let names = link_scopes::labels(&self.members);
        let now = self.lines.iter().find_map(|l| match l {
            ScopeLine::Only { seen, on: true, .. } => Some(seen.clone()),
            _ => None,
        });
        let mut on: Vec<bool> = (0..self.members.len()).map(|i| Some(i) == self.here || now.as_ref().is_some_and(|s| s.contains(&i))).collect();
        loop {
            let mut lines: Vec<MenuEntry> =
                (0..on.len()).filter(|&i| Some(i) != self.here).map(|i| MenuEntry::check(FIRST + i as u32, &modal::menu_text(&names[i]), on[i])).collect();
            lines.push(MenuEntry::Sep);
            let mut done = MenuEntry::item(DONE, "고른 폴더와만 함께 보기(&O)");
            if let MenuEntry::Item(_, line) = &mut done {
                line.disabled = on.iter().filter(|o| **o).count() < 2;
            }
            lines.push(done);
            match crate::popup::show(hwnd, pt, &lines, false) {
                0 => return None,
                DONE => return Some((0..on.len()).filter(|&i| on[i]).collect()),
                id => {
                    if let Some(o) = on.get_mut((id - FIRST) as usize) {
                        *o = !*o;
                    }
                }
            }
        }
    }
}

/// 알림의 '범위 바꾸기': 방금 넣은 것들의 '함께 볼 폴더' 줄만 메뉴로
pub(super) fn show_scope_menu(hwnd: HWND, pane: usize, paths: &[String], pt: POINT) {
    let Some(menu) = with_app(|a| a.scope_menu(pane, paths)).filter(|m| !m.is_empty()) else { return };
    let id = crate::popup::show(hwnd, pt, &menu.entries(), true);
    menu.run(hwnd, pane, paths, pt, id);
}

/// 고른 것이 모두 한 Link의 파일이면 (Link 번호, 파일마다의 자리: None = 모두, Some = 범위 번호).
/// 범위 폴더 자체가 섞였으면 None (범위 폴더를 다른 범위 안으로 옮기지 않는다)
fn scope_places(spaces: &spaces::Spaces, paths: &[String]) -> Option<(usize, Vec<Option<usize>>)> {
    let mut link = None;
    let mut places = Vec::with_capacity(paths.len());
    // 고른 것은 보통 한두 폴더에 있다: 앞의 것과 같은 폴더면 다시 찾지 않는다
    let mut last: Option<(String, (usize, Option<usize>))> = None;
    for p in paths {
        let dir = util::parent(p)?;
        let at = match &last {
            Some((d, at)) if *d == dir => *at,
            _ => spaces.part_at(&dir)?,
        };
        if *link.get_or_insert(at.0) != at.0 || (at.1.is_none() && spaces.get(at.0)?.scope_at(p).is_some()) {
            return None;
        }
        places.push(at.1);
        last = Some((dir, at));
    }
    link.map(|i| (i, places))
}

/// Link 폴더 dir 바로 아래의 범위 폴더 name을 읽어도 되는지: 연결(정션)이 아니고 적어 둔 번호의 폴더일 때만 지금 경로와 번호.
/// 이름이 바뀌었으면 번호로 찾되, Link 폴더 바로 아래에 있을 때만 (밖으로 나간 것은 범위 폴더가 아니다)
pub(super) fn real_scope(dir: &str, name: &str, want: spaces::FolderId) -> Option<(String, spaces::FolderId)> {
    let at = util::join(dir, name);
    match probe(&at, want) {
        Probe::Ready(id) => Some((at, id)),
        Probe::Moved(to) if util::parent(&to).is_some_and(|p| spaces::same_dir(&p, dir)) => Some((to, want)),
        _ => None,
    }
}

/// Link s에서 어느 폴더에도 보이지 않는 범위 폴더들 (함께 볼 폴더가 모두 빠졌다). 그 자리에 다른 폴더나 연결(정션)이 있으면 뺀다:
/// 남의 파일을 Link 파일로 세거나, 먼 곳으로 이어진 폴더를 읽느라 창이 멈추지 않게. 이 PC의 디스크만 본다 (꺼진 NAS를 기다리지 않게)
fn unseen_folders(s: &Space) -> Vec<String> {
    let unseen = s.unseen();
    if unseen.is_empty() || !is_local_path(&s.folder) || !matches!(probe(&s.folder, s.folder_id), Probe::Ready(_)) {
        return Vec::new();
    }
    unseen.into_iter().filter_map(|k| real_scope(&s.folder, &s.scopes[k].name, s.scopes[k].id)).map(|(at, _)| at).collect()
}

/// 어느 폴더에도 보이지 않는 항목의 수
pub(super) fn unseen_items(s: &Space) -> usize {
    unseen_folders(s).into_iter().filter_map(|f| std::fs::read_dir(f).ok()).map(|d| d.count()).sum()
}

/// 메뉴가 떠 있거나 폴더를 준비하는 사이 Link가 바뀌었다
const LINK_CHANGED: &str = "그사이 Link가 바뀌었어요 · 다시 골라 주세요";

/// 옮겨 넣을 폴더 (뒤 스레드가 준비한다)
struct Place {
    dest: String,
    /// 범위 폴더면 기록에 적을 것. Link 폴더 바로 아래로 옮기면 None
    scope: Option<PlaceScope>,
    /// 방금 만든 폴더다: 적지 못하면 치운다
    made: bool,
}

struct PlaceScope {
    /// 이미 적어 둔 범위면 그 이름
    was: Option<String>,
    id: spaces::FolderId,
}

/// 범위 폴더를 준비한 결과 (뒤 스레드 → 창)
pub struct ScopeReady {
    pane: usize,
    tab: u64,
    link: String,
    paths: Vec<String>,
    dirs: Vec<String>,
    place: Result<Place, String>,
}

/// Link s에서 묶인 폴더 seen만 보는 자리를 준비한다: 모두면 Link 폴더, 아니면 범위 폴더 (있으면 확인하고 쓰고, 없으면 만든다).
/// 디스크를 기다릴 수 있어 뒤 스레드에서 부른다
fn prepare_place(s: &Space, seen: &[usize]) -> Result<Place, String> {
    // 연결(정션)이나 다른 폴더로 바뀌었으면 옮기지 않는다
    if !matches!(probe(&s.folder, s.folder_id), Probe::Ready(_)) {
        return Err("Link 폴더를 찾을 수 없어요 · 설정 → Link에서 확인해 주세요".to_string());
    }
    if seen.len() == s.members.len() {
        return Ok(Place { dest: s.folder.clone(), scope: None, made: false });
    }
    let old = s.scope_for(seen).map(|k| &s.scopes[k]);
    // 있던 범위 폴더: 제자리에 있거나, 밖에서 이름만 바꿨으면 그대로 쓴다. 없어졌거나 다른 것으로 바뀌었으면 새로 만든다
    if let Some(o) = old
        && let Some((dest, id)) = real_scope(&s.folder, &o.name, o.id)
    {
        return Ok(Place { dest, scope: Some(PlaceScope { was: Some(o.name.clone()), id }), made: false });
    }
    let labels = link_scopes::labels(&s.members);
    let names: Vec<String> = seen.iter().filter_map(|&k| labels.get(k).cloned()).collect();
    let own = old.map(|o| o.name.as_str());
    let name = link_scopes::folder_name(&names, |n| {
        let at = util::join(&s.folder, n);
        shell::exists(&at) || s.scope_at(&at).is_some_and(|k| own != Some(s.scopes[k].name.as_str()))
    });
    let dest = util::join(&s.folder, &name);
    std::fs::create_dir(&dest).map_err(|e| format!("범위 폴더를 만들지 못했어요: {}", sakadu::errtext::io(&e)))?;
    let id = crate::undo::attrs_and_id(&dest).map(|(_, id)| id);
    Ok(Place { dest, scope: Some(PlaceScope { was: own.map(String::from), id }), made: true })
}

impl App {
    /// Link i의 범위 폴더들의 파일 번호를 새로 읽는다: Link 폴더를 다른 드라이브로 옮겼거나 다시 골라 번호가 모두 바뀌었다
    pub(super) fn renumber_scopes(&mut self, i: usize) {
        self.spaces.edit(i, |s| {
            for k in 0..s.scopes.len() {
                if let Some(Probe::Ready(id)) = s.scope_path(k).map(|at| probe(&at, None)) {
                    let name = s.scopes[k].name.clone();
                    s.scope_found(&name, &name, id);
                }
            }
            Some(())
        });
    }

    /// 설정의 '어디에도 안 보이는 항목 › 열기': 그 범위 폴더를 새 탭에 연다. 둘 이상이면 Link 폴더를
    pub(super) fn open_unseen(&mut self, i: usize) {
        let Some(s) = self.spaces.get(i) else { return };
        let folder = match unseen_folders(s).as_slice() {
            [one] => one.clone(),
            _ => s.folder.clone(),
        };
        self.close_settings();
        self.open_loc(self.active, Location::Dir(folder), true, true);
    }

    /// 칸 p에서 paths를 골랐을 때의 '함께 볼 폴더' 하위 메뉴
    pub(super) fn scope_menu(&self, p: usize, paths: &[String]) -> ScopeMenu {
        let Some((i, places)) = scope_places(&self.spaces, paths) else { return ScopeMenu::default() };
        let Some(s) = self.spaces.get(i) else { return ScopeMenu::default() };
        let here = self.scope_here(p, s);
        ScopeMenu { link: s.folder.clone(), members: s.members.clone(), here, lines: link_menu::scope_lines(s, here, &places) }
    }

    /// 칸 p가 보는 폴더가 Link s에 묶인 폴더면 그 번호 (Link 폴더를 직접 열었으면 None)
    fn scope_here(&self, p: usize, s: &Space) -> Option<usize> {
        s.member_at(self.panes.get(p)?.tab().loc.dir()?)
    }

    /// Link 파일 paths를 묶인 폴더 dirs에서만 보이게 한다 (모두면 Link 폴더 바로 아래로). 옮겨 넣을 폴더를 확인하고 만드는 일은
    /// 뒤 스레드가 한다: Link 폴더가 꺼진 NAS에 있으면 그것만으로 한참 멈출 수 있다. 준비되면 on_scope_ready가 옮긴다
    fn set_scope(&mut self, p: usize, link: &str, paths: &[String], dirs: &[String]) {
        let Some((i, seen)) = self.link_part(link, dirs) else { return self.flash(p, LINK_CHANGED) };
        let Some(s) = self.spaces.get(i).cloned() else { return };
        // 같은 Link에서 앞의 것이 아직 준비 중이면 같은 범위 폴더를 두 번 만들 수 있다
        if self.scope_busy.iter().any(|l| spaces::same_dir(l, link)) {
            return self.flash(p, "앞에서 고른 것을 아직 옮기는 중이에요 · 잠시 뒤에 다시 골라 주세요");
        }
        self.scope_busy.push(link.to_string());
        let (tab, link, paths, dirs) = (self.panes[p].tab().id, link.to_string(), paths.to_vec(), dirs.to_vec());
        shell::spawn_post(self.hwnd, crate::WM_APP_SCOPE, false, move || Some(ScopeReady { pane: p, tab, place: prepare_place(&s, &seen), link, paths, dirs }));
    }

    /// Link 폴더 link의 번호와, 묶인 폴더 dirs의 번호들 (작은 것부터). 그 사이 Link가 바뀌어 하나라도 없으면 None
    fn link_part(&self, link: &str, dirs: &[String]) -> Option<(usize, Vec<usize>)> {
        let i = self.spaces.of_folder(link)?;
        let s = self.spaces.get(i)?;
        let mut seen: Vec<usize> = dirs.iter().filter_map(|d| s.member_at(d)).collect();
        seen.sort();
        (seen.len() == dirs.len() && !seen.is_empty()).then_some((i, seen))
    }

    /// 옮겨 넣을 폴더가 준비됐다: 새 범위 폴더면 적고 옮긴다. 끝나면 on_file_op이 알린다 (scope_done_text)
    pub(super) fn on_scope_ready(&mut self, r: ScopeReady) {
        self.scope_busy.retain(|l| !spaces::same_dir(l, &r.link));
        let p = r.pane.min(self.layout.count().saturating_sub(1));
        let place = match r.place {
            Ok(place) => place,
            Err(why) => return self.flash(p, why),
        };
        let noted = match self.link_part(&r.link, &r.dirs) {
            Some((i, seen)) => self.note_place(i, &place, &seen),
            None => Err(LINK_CHANGED.to_string()),
        };
        if let Err(why) = noted {
            // 방금 만든 빈 폴더만 치운다 (비어 있지 않으면 지워지지 않는다)
            if place.made {
                std::thread::spawn(move || std::fs::remove_dir(&place.dest));
            }
            return self.flash(p, why);
        }
        let dest = place.dest;
        let paths: Vec<String> = r.paths.into_iter().filter(|x| util::parent(x).is_some_and(|d| !spaces::same_dir(&d, &dest))).collect();
        if paths.is_empty() {
            return;
        }
        // 옮긴 뒤 다시 읽을 때 같은 파일들을 고른 채로 둔다 (자리가 바뀌어 경로로는 찾지 못한다). 그 사이 다른 탭으로 갔으면 두지 않는다
        if let Some(tab) = self.panes.get_mut(p).map(|x| x.tab_mut()).filter(|t| t.id == r.tab) {
            let now: Vec<String> = paths.iter().map(|x| util::join(&dest, util::file_name(x))).collect();
            let keys: Vec<String> = now.iter().zip(&paths).map(|(to, from)| if tab.loc.dir().is_some_and(|d| util::parent(from).is_some_and(|q| util::eq_path(d, &q))) { util::file_name(to).to_string() } else { to.clone() }).collect();
            tab.restore = Some(Restore { cursor: keys.first().cloned(), selected: keys, scroll: tab.scroll, cursor_index: tab.cursor, ..Default::default() });
        }
        shell::spawn_file_op(self.hwnd, FileOp::Move { paths, dest });
    }

    /// 준비한 범위 폴더를 Link i에 적는다: 있던 범위면 지금 이름과 번호를, 새로 만들었으면 새 범위로. 바뀐 것이 없으면 저장하지 않는다
    fn note_place(&mut self, i: usize, place: &Place, seen: &[usize]) -> Result<(), String> {
        let Some(scope) = &place.scope else { return Ok(()) };
        let before = self.spaces.clone();
        let name = util::file_name(&place.dest).to_string();
        match &scope.was {
            Some(was) => {
                if self.spaces.edit(i, |s| s.scope_found(was, &name, scope.id).then_some(())).is_none() {
                    return Ok(());
                }
            }
            None => {
                if self.spaces.edit(i, |s| s.add_scope(&name, scope.id, seen)).is_none() {
                    return Err(format!("한 Link에서 폴더를 {}가지까지 골라 묶을 수 있어요", link_scopes::MAX_SCOPES));
                }
            }
        }
        self.spaces.save().map_err(|e| {
            self.spaces = before;
            format!("Link를 저장하지 못했어요: {}", sakadu::errtext::io(&e))
        })
    }

    /// 끝난 작업이 Link와 얽힌 것이면 알림에 쓸 말과, '범위 바꾸기' 단추를 달 항목들 (#168).
    /// 같은 Link 안에서 옮겼으면(함께 볼 폴더를 바꿨다) 누구와 보는지를, Link 폴더에 새로 넣었으면 모두가 본다는 것을 알린다.
    /// 단추는 좁힐 수 있을 때(묶인 폴더가 셋 이상)만
    pub(super) fn scope_done_text(&self, u: &crate::undo::Undo) -> Option<(String, Vec<String>)> {
        use crate::undo::Undo;
        let (now, was): (Vec<String>, Vec<String>) = match u {
            Undo::Move(v) => v.iter().map(|(now, was, _)| (now.clone(), was.clone())).unzip(),
            Undo::Copy(v) => (v.iter().map(|(now, _)| now.clone()).collect(), Vec::new()),
            _ => return None,
        };
        let (i, places) = scope_places(&self.spaces, &now)?;
        let s = self.spaces.get(i)?;
        let place = *places.first()?;
        if places.iter().any(|p| *p != place) {
            return None;
        }
        let here = self.scope_here(self.active, s);
        let within = !was.is_empty() && scope_places(&self.spaces, &was).is_some_and(|(k, _)| k == i);
        if within {
            return Some((link_menu::scoped_note(s, &s.seen_by(place), here, now.len()), Vec::new()));
        }
        let can = place.is_none() && !link_menu::scope_lines(s, here, &places).is_empty();
        can.then(|| (format!("{} · 모두 함께 봐요", u.done_text().unwrap_or_default()), now))
    }

    /// 같은 Link 안에서 끌어 놓기 (#168): files가 모두 dest와 같은 Link의 파일이면 Some.
    /// 값이 true면 할 일이 없다: 놓은 구역의 폴더에서 이미 보이는 파일들이다 (구역 안에서 조금 끌었다 놓아도 '모두'로 풀리지 않게)
    pub fn drop_within_link(&self, files: &[String], dest: &str) -> Option<bool> {
        let (i, places) = scope_places(&self.spaces, files)?;
        if self.spaces.part_at(dest)?.0 != i {
            return None;
        }
        let s = self.spaces.get(i)?;
        let here = self.drop_zone.and_then(|(p, _)| self.scope_here(p, s));
        Some(here.is_some_and(|h| places.iter().all(|&k| s.seen_by(k).contains(&h))))
    }

    /// 알림의 '범위 바꾸기'를 눌렀다: 단추 위로 '함께 볼 폴더' 메뉴를 띄운다
    pub(super) fn toast_scope_click(&mut self, p: usize) {
        let Some(at) = self.toast_rects(p).and_then(|t| t.scope) else { return };
        let paths = std::mem::take(&mut self.toast_scope);
        self.panes[p].tab_mut().message = None;
        self.toast_undo = None;
        let pt = self.to_screen(at.l, at.t);
        self.pending.push(Deferred::ScopeMenu { pane: p, paths, pt });
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(members: &[&str]) -> spaces::Spaces {
        let mut spaces = spaces::Spaces::default();
        let dirs: Vec<String> = members.iter().map(|m| format!("D:\\업무\\{m}")).collect();
        let plan = spaces.plan_new(&dirs, "봄", None, &[], |_| false).unwrap();
        spaces.add(plan, None);
        spaces
    }

    fn at(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| format!("D:\\업무\\Link - 봄\\{n}")).collect()
    }

    /// 고른 것이 모두 한 Link의 파일일 때만 자리를 안다. 범위 폴더 자체, 다른 폴더의 파일, 더 깊은 파일이 섞이면 메뉴가 없다
    #[test]
    fn places_are_known_only_for_files_of_one_link() {
        let mut s = link(&["가나", "봄", "여름"]);
        s.edit(0, |s| s.add_scope("가나·봄", None, &[0, 1])).unwrap();
        assert_eq!(scope_places(&s, &at(&["a.txt", "가나·봄\\b.txt", "보통 폴더"])), Some((0, vec![None, Some(0), None])));
        for bad in [at(&["가나·봄"]), at(&["a.txt", "보통 폴더\\c.txt"]), vec!["D:\\업무\\가나\\x.txt".to_string()], Vec::new()] {
            assert_eq!(scope_places(&s, &bad), None, "{bad:?}");
        }
    }

    /// 어디에도 안 보이는 항목은 사카두가 만든 범위 폴더 안의 것만 센다. 그 자리에 다른 폴더나 연결(정션)이 있으면 세지 않는다
    #[test]
    fn unseen_items_are_counted_only_in_the_real_scope_folder() {
        let d = crate::testutil::fresh_dir("scope-unseen");
        let path = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let (scope, other) = (d.join("가나·봄"), d.join("다른 폴더"));
        std::fs::create_dir(&scope).unwrap();
        std::fs::create_dir(&other).unwrap();
        for f in [scope.join("a.txt"), scope.join("b.txt"), other.join("비밀.txt")] {
            std::fs::write(f, b"x").unwrap();
        }
        let id = |p: &std::path::Path| crate::undo::attrs_and_id(&path(p)).map(|(_, id)| id);
        let mut spaces = link(&["가나", "봄", "여름", "가을"]);
        spaces.edit(0, |s| {
            s.folder = path(&d);
            s.folder_id = None;
            s.add_scope("가나·봄", id(&scope), &[0, 1])
        });
        assert_eq!(unseen_items(spaces.get(0).unwrap()), 0, "both folders are still linked");
        for m in ["D:\\업무\\가나", "D:\\업무\\봄"] {
            assert!(spaces.remove_member(0, m));
        }
        assert_eq!(unseen_items(spaces.get(0).unwrap()), 2);
        // 범위 폴더를 치우고 같은 이름으로 다른 폴더를 두었다
        std::fs::remove_dir_all(&scope).unwrap();
        std::fs::rename(&other, &scope).unwrap();
        assert_eq!(unseen_items(spaces.get(0).unwrap()), 0, "another folder with the same name");
        // 연결(정션)로 바꾸었다: 번호를 모르던 때(None)에도 너머를 읽지 않는다
        let secret = crate::testutil::fresh_dir("scope-unseen-secret");
        std::fs::rename(&scope, secret.join("속")).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&scope).arg(&secret).output().is_ok_and(|o| o.status.success());
        if made {
            spaces.edit(0, |s| {
                s.scopes[0].id = None;
                Some(())
            });
            assert_eq!(unseen_items(spaces.get(0).unwrap()), 0, "a junction");
        }
    }

    /// 함께 볼 자리: 모두면 Link 폴더, 아니면 범위 폴더. 없으면 만들고, 밖에서 이름을 바꿨으면 번호로 찾아 쓰고, 다른 폴더로 바뀌었으면 새로 만든다
    #[test]
    fn the_place_is_the_link_folder_or_its_own_scope_folder() {
        let d = crate::testutil::fresh_dir("scope-place");
        let path = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let mut spaces = link(&["가나", "봄", "여름"]);
        spaces.edit(0, |s| {
            s.folder = path(&d);
            s.folder_id = crate::undo::attrs_and_id(&path(&d)).map(|(_, id)| id);
            Some(())
        });
        let all = prepare_place(spaces.get(0).unwrap(), &[0, 1, 2]).unwrap();
        assert!(all.dest == path(&d) && all.scope.is_none() && !all.made);
        // 처음: 이름을 지어 만든다
        let new = prepare_place(spaces.get(0).unwrap(), &[0, 1]).unwrap();
        let scope = new.scope.unwrap();
        assert!(new.made && scope.was.is_none() && new.dest == path(&d.join("가나·봄")));
        spaces.edit(0, |s| s.add_scope("가나·봄", scope.id, &[0, 1]));
        assert!(!prepare_place(spaces.get(0).unwrap(), &[0, 1]).unwrap().made, "the same folder is used again");
        // 다른 폴더가 그 이름을 차지했다: 섞지 않고 번호를 붙여 새로 만든다 (지우기 전에 만들어, 지운 폴더의 번호를 물려받지 않게)
        std::fs::create_dir(d.join("다른 폴더")).unwrap();
        std::fs::remove_dir(d.join("가나·봄")).unwrap();
        std::fs::rename(d.join("다른 폴더"), d.join("가나·봄")).unwrap();
        let again = prepare_place(spaces.get(0).unwrap(), &[0, 1]).unwrap();
        assert!(again.made && again.dest == path(&d.join("가나·봄 (2)")) && again.scope.unwrap().was.as_deref() == Some("가나·봄"));
        // Link 폴더가 없어졌으면 만들지 않는다
        std::fs::remove_dir_all(&d).unwrap();
        assert!(prepare_place(spaces.get(0).unwrap(), &[0, 1]).is_err() && !d.exists());
    }

    /// 메뉴 줄의 번호는 차례대로이고, 폴더 이름의 &는 글자 그대로 보인다
    #[test]
    fn scope_menu_lines_keep_their_ids_and_ampersands() {
        let s = link(&["가나", "R&D", "여름"]);
        let sp = s.get(0).unwrap();
        let m = ScopeMenu { link: sp.folder.clone(), members: sp.members.clone(), here: Some(0), lines: link_menu::scope_lines(sp, Some(0), &[None]) };
        assert_eq!(m.labels(), [(ID_SCOPE, "모두(&A)".to_string(), true), (ID_SCOPE + 1, "R&&D와만".to_string(), false), (ID_SCOPE + 2, "여름과만".to_string(), false)]);
        // 가장 긴 메뉴(모두, 하나씩 31줄, 지금 것, 여럿 고르기)도 다른 줄의 번호와 겹치지 않는다
        const { assert!(ID_SCOPE > ID_SPACE_ADD + SPACE_MENU_MAX as u32 && ID_SCOPE + spaces::MAX_MEMBERS as u32 + 2 < ID_ITEM_MENU_APP) };
    }
}
