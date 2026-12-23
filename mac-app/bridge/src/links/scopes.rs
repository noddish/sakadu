//! 맥의 범위 있는 Link (#168): Link 파일마다 함께 볼 폴더를 고른다. 규칙과 기록은 공용 sakadu::link_scopes, 메뉴 말은 link_menu.
//! 범위 폴더는 Link 폴더 바로 아래의 진짜 폴더다. 읽거나 옮겨 넣기 전마다 심볼릭 링크가 아닌지, 적어 둔 번호의 폴더인지 본다.
//! 디스크를 기다릴 수 있어 메뉴 줄(menu)만 빼고 모두 뒷줄에서 부른다

use super::{EDIT, available, directory, folder_id, key, save};
use sakadu::link_scopes;
use sakadu::listing::{self, Entry};
use sakadu::spaces::{FolderId, Space, Spaces};
use sakadu::ui::link_menu::{self, ScopeLine};
use sakadu::{errtext, pane, util};
use std::fs;
use std::os::unix::fs::DirEntryExt;

const CHANGED: &str = "그사이 Link가 바뀌었어요 · 다시 골라 주세요";
const GONE: &str = "Link 폴더를 찾을 수 없어요 · 설정 › Link에서 확인해 주세요";

/// Link 폴더 dir 바로 아래의 범위 폴더 name이 적어 둔 폴더(want)면 지금 경로와 번호. 밖에서 이름만 바꿨으면 번호로 찾는다.
/// 심볼릭 링크이거나, 그 자리에 다른 폴더가 있거나, Link 폴더 밖으로 나갔으면 None
fn real_scope(dir: &str, name: &str, want: FolderId) -> Option<(String, FolderId)> {
    let at = util::join(dir, name);
    let now = folder_id(&at);
    if now.is_some() && (want.is_none() || now == want) {
        return Some((at, now));
    }
    let (_, ino) = want?;
    let names = fs::read_dir(dir).ok()?.flatten().filter(|e| e.ino() == ino).filter_map(|e| e.file_name().into_string().ok());
    names.map(|n| util::join(dir, &n)).find(|p| folder_id(p) == want).map(|p| (p, want))
}

/// 어느 폴더에도 보이지 않는 범위 폴더들 (함께 볼 폴더가 모두 빠졌다)
fn unseen_folders(s: &Space) -> Vec<String> {
    let unseen = s.unseen();
    if unseen.is_empty() || !available(s) {
        return Vec::new();
    }
    unseen.into_iter().filter_map(|k| real_scope(&s.folder, &s.scopes[k].name, s.scopes[k].id)).map(|(at, _)| at).collect()
}

/// 어느 폴더에도 보이지 않는 항목의 수 (설정 › Link)
pub(super) fn unseen_items(s: &Space) -> usize {
    unseen_folders(s).into_iter().filter_map(|f| fs::read_dir(f).ok()).map(|d| d.count()).sum()
}

/// 그 항목들이 있는 곳: 범위 폴더 하나면 그 폴더, 여럿이면 Link 폴더
pub(super) fn unseen_place(s: &Space) -> String {
    match unseen_folders(s).as_slice() {
        [one] => one.clone(),
        _ => s.folder.clone(),
    }
}

/// Link 폴더를 다른 디스크로 옮겼거나 다시 골라 번호가 모두 바뀌었다: 범위 폴더들의 번호를 새로 읽는다
pub(super) fn renumber(spaces: &mut Spaces, i: usize) {
    spaces.edit(i, |s| {
        for k in 0..s.scopes.len() {
            let name = s.scopes[k].name.clone();
            if let Some(id) = folder_id(&util::join(&s.folder, &name)) {
                s.scope_found(&name, &name, Some(id));
            }
        }
        Some(())
    });
}

// ── 묶인 폴더에서 본 Link 파일 ──

/// 묶인 폴더에서 본 Link 파일들
pub(crate) struct Zone {
    pub folder: String,
    pub items: Vec<Entry>,
    /// 섞어 보인 범위 폴더 (Entry.part = 번호 + 1): 경로와 이름표 ("봄과")
    pub parts: Vec<(String, Option<String>)>,
}

/// 확인한 범위 폴더: 적어 둔 이름, 지금 이름과 번호
type Found = Vec<(String, String, FolderId)>;

/// Link s의 파일을 묶인 폴더 member에서 본 목록. 확인한 범위 폴더의 줄은 감추고, 이 폴더가 든 범위의 파일을 함께 넣는다.
/// 확인하지 못했거나 읽지 못한 범위 폴더는 보통 폴더 줄로 남긴다: 파일이 없어진 것처럼 보이지 않게
fn read(s: &Space, member: &str) -> Result<(Zone, Found), String> {
    if !available(s) {
        return Err(GONE.into());
    }
    let mut items = listing::list_dir(&s.folder).map_err(|e| listing::explain(&e))?;
    let here = s.members.iter().position(|m| m == member);
    let (mut parts, mut found) = (Vec::new(), Vec::new());
    for (k, scope) in s.scopes.iter().enumerate() {
        let Some((path, id)) = real_scope(&s.folder, &scope.name, scope.id) else { continue };
        let seen = s.seen_by(Some(k));
        if here.is_some_and(|h| seen.contains(&h)) {
            let Ok(mut inner) = listing::list_dir(&path) else { continue };
            parts.push((path.clone(), s.tag(&seen, here)));
            for e in &mut inner {
                e.target = Some(util::join(&path, &e.name_string()).into());
                e.part = parts.len() as u8;
            }
            items.append(&mut inner);
        }
        found.push((scope.name.clone(), util::file_name(&path).to_string(), id));
    }
    // 이름만 보면 대소문자를 가리는 디스크에서 확인하지 않은 다른 폴더까지 감춘다: 번호도 같아야 그 폴더다
    let hidden: std::collections::HashSet<(String, u64)> = found.iter().filter_map(|(_, now, id)| Some((pane::top_key(now), (*id)?.1))).collect();
    items.retain(|e| e.part > 0 || !e.is_dir() || !hidden.contains(&(pane::top_key(&e.name_string()), e.file_id)));
    Ok((Zone { folder: s.folder.clone(), items, parts }, found))
}

/// 확인한 범위 폴더의 이름이 밖에서 바뀌었거나 번호를 처음 알았으면 적는다. 바뀌었으면 true
fn note_found(spaces: &mut Spaces, id: &str, found: &Found) -> bool {
    let Some(i) = find(spaces, id) else { return false };
    spaces.edit(i, |s| {
        let mut changed = false;
        for (was, now, id) in found {
            changed |= s.scope_found(was, now, *id);
        }
        changed.then_some(())
    }).is_some()
}

fn find(spaces: &Spaces, id: &str) -> Option<usize> {
    spaces.list().iter().position(|s| key(s) == id)
}

/// id의 Link를 묶인 폴더 member에서 본 목록
pub(crate) fn zone(id: &str, member: &str) -> Result<Zone, String> {
    let spaces = Spaces::load();
    let s = find(&spaces, id).and_then(|i| spaces.get(i)).ok_or(CHANGED)?;
    let member = directory(member).unwrap_or_else(|_| member.to_string());
    let (zone, found) = read(s, &member)?;
    if note_found(&mut spaces.clone(), id, &found) {
        // 읽는 사이 다른 창이 고쳤을 수 있다: 잠그고 새로 읽어 적는다. 적지 못해도 목록은 그대로 보인다
        let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
        let mut now = Spaces::load();
        if note_found(&mut now, id, &found) {
            let _ = save(&now);
        }
    }
    Ok(zone)
}

/// id의 Link에 묶인 폴더 member의 목록 (Link 폴더를 열었을 때 그 아래에 보인다). 그 자리가 심볼릭 링크로 바뀌었으면 읽지 않는다
pub(crate) fn member_items(id: &str, member: &str) -> Result<Vec<Entry>, String> {
    let spaces = Spaces::load();
    let s = find(&spaces, id).and_then(|i| spaces.get(i)).ok_or(CHANGED)?;
    if !s.members.iter().any(|m| m == member) {
        return Err(CHANGED.into());
    }
    if folder_id(member).is_none() {
        return Err("폴더를 찾을 수 없어요".into());
    }
    listing::list_dir(member).map_err(|e| listing::explain(&e))
}

// ── 함께 볼 폴더 ──

/// '함께 볼 폴더' 하위 메뉴
#[derive(Debug)]
pub(super) struct ScopeMenu {
    pub id: String,
    pub members: Vec<String>,
    /// 묶인 폴더들을 짧게 부르는 이름 (여럿 고르기의 줄)
    pub names: Vec<String>,
    pub here: Option<usize>,
    pub lines: Vec<ScopeLine>,
}

/// 고른 파일 paths의 '함께 볼 폴더' 메뉴. here: 지금 보는 묶인 폴더 (Link 폴더를 직접 열었으면 None). 고를 것이 없으면 None.
/// 디스크에 묻지 않는다: 경로 그대로 Link 기록과 견준다
pub(super) fn menu(spaces: &Spaces, paths: &[String], here: Option<&str>) -> Option<ScopeMenu> {
    let (i, places) = link_menu::scope_places(spaces, paths)?;
    let s = spaces.get(i)?;
    let here = here.and_then(|h| s.members.iter().position(|m| m == h));
    let lines = link_menu::scope_lines(s, here, &places);
    (!lines.is_empty()).then(|| ScopeMenu { id: key(s), members: s.members.clone(), names: link_scopes::labels(&s.members), here, lines })
}

/// 고른 파일들을 옮겨 넣을 준비가 됐다
#[derive(Debug)]
pub(crate) struct Place {
    pub dest: String,
    pub items: Vec<(String, u64)>,
    space: Space,
    seen: Vec<usize>,
    here: Option<usize>,
}

impl Place {
    /// n개를 옮긴 뒤의 알림 ("2개를 봄과만 함께 봐요")
    pub fn note(&self, n: usize) -> String {
        link_menu::scoped_note(&self.space, &self.seen, self.here, n)
    }
}

/// id의 Link 파일 paths를 묶인 폴더 dirs에서만 보이게 할 준비: 옮겨 넣을 폴더(모두면 Link 폴더, 아니면 범위 폴더)를 확인하고,
/// 범위 폴더가 없으면 만들어 적는다. 옮기는 일은 부르는 쪽이 파일 작업 창구에 맡긴다 (⌘Z로 되돌릴 수 있다)
pub(crate) fn prepare(id: &str, paths: &[String], dirs: &[String], here: Option<&str>) -> Result<Place, String> {
    let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
    prepare_in(&mut Spaces::load(), id, paths, dirs, here, save)
}

fn prepare_in(spaces: &mut Spaces, id: &str, paths: &[String], dirs: &[String], here: Option<&str>, save: impl FnOnce(&Spaces) -> std::io::Result<()>) -> Result<Place, String> {
    let i = find(spaces, id).ok_or(CHANGED)?;
    let s = spaces.list()[i].clone();
    let mut seen: Vec<usize> = dirs.iter().filter_map(|d| s.members.iter().position(|m| m == d)).collect();
    seen.sort();
    seen.dedup();
    if seen.len() != dirs.len() || seen.is_empty() {
        return Err(CHANGED.into());
    }
    if !available(&s) {
        return Err(GONE.into());
    }
    // 고른 것이 정말 이 Link의 파일인지: 메뉴는 경로만 보았다 (대소문자만 다른 폴더, 그 사이 바뀐 폴더)
    let own: Vec<FolderId> = std::iter::once(s.folder_id).chain(s.scopes.iter().filter_map(|c| real_scope(&s.folder, &c.name, c.id)).map(|(_, id)| id)).collect();
    if !paths.iter().all(|p| util::parent(p).is_some_and(|d| own.contains(&folder_id(&d)))) {
        return Err(CHANGED.into());
    }
    let here = here.and_then(|h| s.members.iter().position(|m| m == h));
    let dest = if seen.len() == s.members.len() { s.folder.clone() } else { scope_folder(spaces, i, &seen, save)? };
    let dest_id = folder_id(&dest);
    // 이미 그 자리에 있는 것은 옮길 것이 없다
    let items = paths.iter().filter(|p| util::parent(p).is_some_and(|d| folder_id(&d) != dest_id)).map(|p| (p.clone(), 0)).collect();
    Ok(Place { dest, items, space: s, seen, here })
}

/// Link i에서 묶인 폴더 seen만 보는 범위 폴더의 경로. 있으면 확인하고 쓰고, 없으면 만들어 적는다
fn scope_folder(spaces: &mut Spaces, i: usize, seen: &[usize], save: impl FnOnce(&Spaces) -> std::io::Result<()>) -> Result<String, String> {
    let s = spaces.list()[i].clone();
    let old = s.scope_for(seen).map(|k| &s.scopes[k]);
    let found = old.and_then(|o| real_scope(&s.folder, &o.name, o.id));
    let made = found.is_none();
    let (at, id) = match found {
        Some(found) => found,
        None => {
            let labels = link_scopes::labels(&s.members);
            let names: Vec<String> = seen.iter().filter_map(|&k| labels.get(k).cloned()).collect();
            let own = old.map(|o| o.name.as_str());
            let name = link_scopes::folder_name(&names, |n| {
                let at = util::join(&s.folder, n);
                fs::symlink_metadata(&at).is_ok() || s.scope_at(&at).is_some_and(|k| own != Some(s.scopes[k].name.as_str()))
            });
            let at = util::join(&s.folder, &name);
            fs::create_dir(&at).map_err(|e| format!("범위 폴더를 만들지 못했어요: {}", errtext::io(&e)))?;
            let id = folder_id(&at);
            (at, id)
        }
    };
    let name = util::file_name(&at).to_string();
    let changed = match old {
        Some(o) => Ok(spaces.edit(i, |s| s.scope_found(&o.name, &name, id).then_some(())).is_some()),
        None => spaces.edit(i, |s| s.add_scope(&name, id, seen)).map(|_| true).ok_or_else(|| format!("한 Link에서 폴더를 {}가지까지 골라 묶을 수 있어요", link_scopes::MAX_SCOPES)),
    };
    let saved = changed.and_then(|c| if c { save(spaces).map_err(|e| format!("Link를 저장하지 못했어요: {}", errtext::io(&e))) } else { Ok(()) });
    if saved.is_err() && made && id.is_some() && folder_id(&at) == id {
        // 방금 만든 폴더가 그대로 있고 비어 있을 때만 되돌린다
        let _ = fs::remove_dir(&at);
    }
    saved.map(|()| at)
}

/// Link 파일을 같은 Link의 구역에 끌어 놓았을 때 할 일 (사본을 만들지 않는다)
#[derive(Debug, PartialEq)]
pub(super) enum Within {
    /// 이 Link의 파일이 아니다: 보통 놓기
    No,
    /// 지금 폴더에서 이미 보인다: 할 일이 없다
    Seen,
    /// 모두가 보게 넓힌다
    Widen,
}

/// paths를 묶인 폴더 here의 구역(id의 Link)에 끌어 놓으면 할 일. 디스크에 묻지 않는다
pub(super) fn within(spaces: &Spaces, id: &str, paths: &[String], here: &str) -> Within {
    let Some((i, places)) = link_menu::scope_places(spaces, paths) else { return Within::No };
    let Some(s) = spaces.get(i).filter(|s| key(s) == id) else { return Within::No };
    let here = s.members.iter().position(|m| m == here);
    if here.is_some_and(|h| places.iter().all(|&k| s.seen_by(k).contains(&h))) { Within::Seen } else { Within::Widen }
}

#[cfg(test)]
mod tests {
    use super::super::tests::with_dirs;
    use super::super::{create, relocate};
    use super::*;
    use std::os::unix::fs::symlink;

    /// 폴더 셋을 묶은 Link와 그 안의 파일 셋. (기록, id, Link 폴더, 묶인 폴더들)
    fn linked(parent: &str, members: &[String]) -> (Spaces, String, String, Vec<String>) {
        let c = util::join(parent, "C");
        fs::create_dir(&c).unwrap();
        let members = [members, &[c]].concat();
        let mut spaces = Spaces::default();
        let path = create(Spaces::default(), "봄", parent, &members, |s| {
            spaces = s.clone();
            Ok(())
        }).unwrap();
        for f in ["a.txt", "b.txt", "c.txt"] {
            fs::write(util::join(&path, f), b"x").unwrap();
        }
        let id = key(&spaces.list()[0]);
        (spaces, id, path, members)
    }

    fn names(zone: &Zone) -> Vec<String> {
        let mut out: Vec<String> = zone.items.iter().map(|e| format!("{}{}", e.name_string(), zone.parts.get((e.part as usize).wrapping_sub(1)).and_then(|p| p.1.as_deref()).map(|t| format!(" [{t}]")).unwrap_or_default())).collect();
        out.sort();
        out
    }

    fn ok(_: &Spaces) -> std::io::Result<()> {
        Ok(())
    }

    /// 좁히면 범위 폴더를 만들어 적고, 그 폴더들에서만 이름표를 달고 보인다. 범위 폴더의 줄은 어디에서도 보이지 않는다
    #[test]
    fn a_narrowed_file_shows_only_in_its_folders() {
        with_dirs("scope", |parent, members| {
            let (mut spaces, id, link, m) = linked(parent, members);
            let a = util::join(&link, "a.txt");
            let place = prepare_in(&mut spaces, &id, std::slice::from_ref(&a), &m[..2], Some(&m[0]), ok).unwrap();
            assert_eq!(place.dest, util::join(&link, "A·B"));
            assert_eq!((place.items.as_slice(), place.note(1).as_str()), ([(a.clone(), 0)].as_slice(), "1개를 B와만 함께 봐요"));
            fs::rename(&a, util::join(&place.dest, "a.txt")).unwrap();
            let zone = |s: &Spaces, at: &str| read(&s.list()[0], at).unwrap().0;
            assert_eq!(names(&zone(&spaces, &m[0])), ["a.txt [B와]", "b.txt", "c.txt"]);
            assert_eq!(names(&zone(&spaces, &m[1])), ["a.txt [A와]", "b.txt", "c.txt"]);
            assert_eq!(names(&zone(&spaces, &m[2])), ["b.txt", "c.txt"]);
            // 다시 고르면 같은 폴더를 쓰고 새로 적지 않는다. 이미 거기 있으면 옮길 것이 없다
            let moved = util::join(&place.dest, "a.txt");
            let again = prepare_in(&mut spaces, &id, std::slice::from_ref(&moved), &m[..2], None, |_| panic!("nothing to save")).unwrap();
            assert!(again.dest == place.dest && again.items.is_empty());
            // 모두: Link 폴더 바로 아래로
            let all = prepare_in(&mut spaces, &id, std::slice::from_ref(&moved), &m, None, |_| panic!("nothing to save")).unwrap();
            assert_eq!((all.dest.as_str(), all.items.len()), (link.as_str(), 1));
            assert_eq!(all.note(1), "1개를 연결된 폴더 모두에서 봐요");
        });
    }

    /// 범위 폴더의 이름을 밖에서 바꾸면 번호로 찾아 적는다. 다른 폴더나 심볼릭 링크로 바뀌면 섞지 않는다
    #[test]
    fn a_scope_folder_is_known_by_its_number() {
        with_dirs("scope-id", |parent, members| {
            let (mut spaces, id, link, m) = linked(parent, members);
            let a = util::join(&link, "a.txt");
            let dest = prepare_in(&mut spaces, &id, std::slice::from_ref(&a), &m[..2], None, ok).unwrap().dest;
            fs::rename(&a, util::join(&dest, "a.txt")).unwrap();
            let renamed = util::join(&link, "새 이름");
            fs::rename(&dest, &renamed).unwrap();
            let (zone, found) = read(&spaces.list()[0], &m[0]).unwrap();
            assert_eq!(names(&zone), ["a.txt [B와]", "b.txt", "c.txt"]);
            assert!(note_found(&mut spaces, &id, &found) && !note_found(&mut spaces, &id, &found));
            assert_eq!(spaces.list()[0].scopes[0].name, "새 이름");
            // 심볼릭 링크로 바꿨다: 너머를 읽지 않고 링크 줄 그대로 둔다
            let secret = util::join(parent, "비밀");
            fs::create_dir(&secret).unwrap();
            fs::write(util::join(&secret, "s.txt"), b"x").unwrap();
            fs::rename(&renamed, util::join(parent, "치움")).unwrap();
            symlink(&secret, &renamed).unwrap();
            assert_eq!(names(&read(&spaces.list()[0], &m[0]).unwrap().0), ["b.txt", "c.txt", "새 이름"]);
            // 그 자리에 다른 폴더: 섞지 않는다. 다시 좁히면 번호를 붙여 새로 만든다
            fs::remove_file(&renamed).unwrap();
            fs::rename(&secret, util::join(&link, "A·B")).unwrap();
            let b = util::join(&link, "b.txt");
            assert_eq!(names(&read(&spaces.list()[0], &m[0]).unwrap().0), ["A·B", "b.txt", "c.txt"]);
            assert_eq!(prepare_in(&mut spaces, &id, std::slice::from_ref(&b), &m[..2], None, ok).unwrap().dest, util::join(&link, "A·B (2)"));
            // Link 파일이 아닌 것, 바뀐 Link, 없는 폴더는 받지 않는다
            let other = util::join(&m[0], "x.txt");
            assert!(prepare_in(&mut spaces, &id, &[other], &m[..2], None, ok).is_err());
            assert!(prepare_in(&mut spaces, "stale", std::slice::from_ref(&b), &m[..2], None, ok).is_err());
            assert!(prepare_in(&mut spaces, &id, std::slice::from_ref(&b), &[parent.to_string()], None, ok).is_err());
        });
    }

    /// 대소문자를 가리는 디스크: 범위 폴더와 대소문자만 다른 보통 폴더는 그대로 보인다 (가리지 않는 디스크에서는 둘을 만들 수 없다)
    #[test]
    fn only_the_verified_folder_row_is_hidden() {
        with_dirs("scope-case", |parent, members| {
            let (mut spaces, id, link, m) = linked(parent, members);
            let a = util::join(&link, "a.txt");
            let dest = prepare_in(&mut spaces, &id, std::slice::from_ref(&a), &m[..2], None, ok).unwrap().dest;
            fs::rename(&a, util::join(&dest, "a.txt")).unwrap();
            if fs::create_dir(util::join(&link, "a·b")).is_ok() {
                assert_eq!(names(&read(&spaces.list()[0], &m[0]).unwrap().0), ["a.txt [B와]", "a·b", "b.txt", "c.txt"]);
                assert_eq!(names(&read(&spaces.list()[0], &m[2]).unwrap().0), ["a·b", "b.txt", "c.txt"]);
            }
        });
    }

    /// 저장하지 못하면 만든 폴더를 치운다
    #[test]
    fn a_failed_save_leaves_no_scope_folder() {
        with_dirs("scope-fail", |parent, members| {
            let (mut spaces, id, link, m) = linked(parent, members);
            let a = util::join(&link, "a.txt");
            assert!(prepare_in(&mut spaces, &id, &[a], &m[..2], None, |_| Err(std::io::Error::other("fail"))).is_err());
            assert!(!std::path::Path::new(&util::join(&link, "A·B")).exists());
        });
    }

    /// 메뉴 줄과 끌어 놓기 판단, 어디에도 안 보이는 항목 수. Link 폴더를 다시 고르면 범위 폴더의 번호도 새로 안다
    #[test]
    fn menu_drop_and_unseen_items_follow_the_records() {
        with_dirs("scope-menu", |parent, members| {
            let (mut spaces, id, link, m) = linked(parent, members);
            let a = util::join(&link, "a.txt");
            let labels = |s: &Spaces, p: &str, here: Option<&str>| menu(s, &[p.to_string()], here).map(|m| m.lines.iter().map(|l| l.label().to_string()).collect::<Vec<_>>());
            assert_eq!(labels(&spaces, &a, Some(&m[0])).unwrap(), ["모두", "B와만", "C와만"]);
            assert_eq!(labels(&spaces, &util::join(&m[0], "x"), Some(&m[0])), None);
            assert_eq!(within(&spaces, &id, std::slice::from_ref(&a), &m[2]), Within::Seen);
            let dest = prepare_in(&mut spaces, &id, std::slice::from_ref(&a), &m[..2], None, ok).unwrap().dest;
            let moved = util::join(&dest, "a.txt");
            fs::rename(&a, &moved).unwrap();
            assert_eq!(within(&spaces, &id, std::slice::from_ref(&moved), &m[2]), Within::Widen);
            assert_eq!(within(&spaces, &id, std::slice::from_ref(&moved), &m[1]), Within::Seen);
            assert_eq!(within(&spaces, &id, &[util::join(&m[0], "x")], &m[1]), Within::No);
            assert_eq!(unseen_items(&spaces.list()[0]), 0);
            for d in &m[..2] {
                assert!(spaces.remove_member(0, d));
            }
            assert_eq!((unseen_items(&spaces.list()[0]), unseen_place(&spaces.list()[0])), (1, dest));
            // 다른 곳으로 옮긴 Link 폴더를 다시 고른다
            let next = util::join(parent, "옮김");
            fs::create_dir(&next).unwrap();
            fs::create_dir(util::join(&next, "A·B")).unwrap();
            fs::rename(&link, util::join(parent, "치움")).unwrap();
            relocate(&mut spaces, &id, &next, folder_id(&next)).unwrap();
            assert_eq!(spaces.list()[0].scopes[0].id, folder_id(&util::join(&next, "A·B")));
        });
    }
}
