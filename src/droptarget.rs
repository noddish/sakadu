//! 다른 앱이나 다른 패널에서 끌어온 항목을 받는 OLE 드롭 대상.
//! 파일 목록(CF_HDROP)은 앱이 직접 IFileOperation으로 복사·이동해 Ctrl+Z로 되돌릴 수 있게 하고,
//! 그 밖의 데이터나 바로 가기(Alt)·오른쪽 버튼 끌기(메뉴)는 커서 아래 폴더의 셸 드롭 대상에 맡긴다.
//! 기본 동작은 탐색기와 같다: 같은 드라이브(같은 공유) 안은 이동, 다른 곳으로는 복사.
//! Shift는 이동, Ctrl은 복사, Ctrl+Shift·Alt는 바로 가기(셸에 맡김).

use crate::app::DropAt;
use crate::shell::{self, FileOp};
use crate::{util, with_app};
use sakadu::spaces::FolderId;
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, MK_ALT};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_RBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper};
use windows::core::{Ref, Result, implement};

#[implement(IDropTarget)]
pub struct DropTarget {
    hwnd: HWND,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    data: Option<IDataObject>,
    /// 끌어온 파일 경로 (파일이 아닌 데이터면 None)
    files: Option<Vec<String>>,
    dir: Option<String>,
    /// dir이 사이드바의 Link 줄이면 적어 둔 폴더 번호 (#168): 그 폴더가 그대로일 때만 넣는다
    link: Option<FolderId>,
    /// 셸에 맡길 때, 그 Link 폴더가 그대로인지 뒤 스레드에 물어본 것
    link_check: Option<LinkCheck>,
    /// 사이드바 목록 위: 놓으면 즐겨찾기에 넣거나 이 작업 공간에 고정한다 (파일은 그대로)
    favorites: bool,
    /// 그 가운데 고정 목록 쪽 (놓으면 이 작업 공간에 고정)
    pins: bool,
    /// 마지막으로 정한 처리 방식: true면 앱이 직접, false면 셸 드롭 대상
    own: bool,
    /// 끌어온 것에 공유 폴더(#145)의 파일이 있다: 다른 곳에 놓으면 기본이 복사다 (옮기면 묶인 폴더 모두에서 사라진다)
    from_shared: bool,
    target: Option<IDropTarget>,
    helper: Option<IDropTargetHelper>,
}

/// 사이드바의 Link 줄 위에 머무는 동안, 그 폴더가 적어 둔 그대로인지 뒤 스레드에 물어본 것 (#168).
/// 셸에 맡기려면 놓기 전에 대상을 정해야 하는데, 꺼진 NAS의 폴더를 여기서 열어 보면 창과 끌기가 한참 멈춘다
struct LinkCheck {
    dir: String,
    id: FolderId,
    answer: Arc<OnceLock<bool>>,
}

/// dir에 넣어도 되는지. 아직 모르면 뒤에서 look으로 알아보게 하고 아니라고 답한다: 끄는 동안 DragOver가 계속 와서 다시 묻는다.
/// fresh: 줄에 새로 들어왔으니 전에 받은 답을 쓰지 않는다 (묻는 중이던 것은 기다린다: 드나들 때마다 스레드가 늘지 않게)
fn link_ready(slot: &mut Option<LinkCheck>, dir: &str, id: FolderId, fresh: bool, look: fn(&str, FolderId) -> bool) -> bool {
    let known = slot.as_ref().filter(|c| c.dir == dir && c.id == id).map(|c| c.answer.get().copied());
    match known {
        Some(None) => false,
        Some(Some(ready)) if !fresh => ready,
        _ => {
            let answer = Arc::new(OnceLock::new());
            *slot = Some(LinkCheck { dir: dir.to_string(), id, answer: answer.clone() });
            let dir = dir.to_string();
            std::thread::spawn(move || answer.set(look(&dir, id)));
            false
        }
    }
}

/// 앱이 직접 처리할지: 파일 목록이고, 바로 가기(Alt, Ctrl+Shift)나 오른쪽 버튼 끌기(셸 메뉴)가 아닐 때
fn handle_ourselves(files: &Option<Vec<String>>, keys: MODIFIERKEYS_FLAGS) -> bool {
    let link = keys.0 & MK_ALT != 0 || (keys.0 & MK_CONTROL.0 != 0 && keys.0 & MK_SHIFT.0 != 0);
    files.is_some() && !link && keys.0 & MK_RBUTTON.0 == 0
}

/// 같은 드라이브나 같은 공유 폴더에 있는가 ("C:", "\\서버\공유"를 대소문자 없이 비교).
/// 경로 글자만 본다: 끄는 동안 디스크·네트워크에 묻지 않게. 연결 드라이브(Z:)와 그 공유의 UNC 경로는 다른 곳으로 보고 복사한다
fn same_volume(a: &str, b: &str) -> bool {
    let ra = a[..util::root_len(a)].trim_end_matches('\\');
    let rb = b[..util::root_len(b)].trim_end_matches('\\');
    !ra.is_empty() && ra.eq_ignore_ascii_case(rb)
}

fn is_inside(folder: &str, path: &str) -> bool {
    sakadu::util::rest_under(path, folder, '\\').is_some_and(|r| !r.is_empty())
}

/// 즐겨찾기에 넣을 때의 커서: 바로 가기(링크)처럼 보이게, 안 되면 복사
fn fav_effect(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.0 & DROPEFFECT_LINK.0 != 0 {
        DROPEFFECT_LINK
    } else if allowed.0 & DROPEFFECT_COPY.0 != 0 {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    }
}

/// 끌어온 것이 Link 파일(#145)인지, 놓을 곳이 같은 Link 안인지 (#168)
#[derive(Clone, Copy, PartialEq, Debug)]
enum FromLink {
    No,
    /// Link 파일을 Link 밖으로 (섞여 있어도)
    Out,
    /// 같은 Link 안에서
    Within,
    /// 같은 Link 안에서, 놓은 구역의 폴더에서 이미 보이는 파일들
    Seen,
}

/// 끌어온 파일 files를 dest에 놓을 때의 FromLink. shared: 끌어온 것에 Link 파일이 있다
fn from_link(files: &[String], dest: &str, shared: bool) -> FromLink {
    if !shared {
        return FromLink::No;
    }
    match with_app(|app| app.drop_within_link(files, dest)).flatten() {
        Some(true) => FromLink::Seen,
        Some(false) => FromLink::Within,
        None => FromLink::Out,
    }
}

/// 직접 처리할 때의 동작 (탐색기와 같은 규칙): 수정 키가 없으면 같은 드라이브·공유 안은 이동, 다른 곳으로는 복사.
/// Shift는 이동, Ctrl은 복사. 자기 자신·하위 폴더에 놓기와 같은 폴더로 이동은 막는다
fn own_effect(files: &[String], dest: &str, keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT, link: FromLink) -> DROPEFFECT {
    if files.iter().any(|f| util::eq_path(f, dest) || is_inside(f, dest)) {
        return DROPEFFECT_NONE;
    }
    // 같은 Link 안(#168): 옮기는 것이 기본이다 (끌어낼 때처럼 복사하면 사본이 생긴다). 놓은 곳에서 이미 보이면 할 일이 없다
    let from_shared = link == FromLink::Out;
    if link == FromLink::Seen && keys.0 & MK_CONTROL.0 == 0 {
        return DROPEFFECT_NONE;
    }
    let (shift, ctrl) = (keys.0 & MK_SHIFT.0 != 0, keys.0 & MK_CONTROL.0 != 0);
    // 압축 파일 안에서 꺼내는 것은 늘 복사 (옮기면 압축 파일에서 지워야 한다)
    let from_archive = files.iter().any(|f| crate::archive::inside(f));
    let want = match (shift, ctrl) {
        _ if from_archive => DROPEFFECT_COPY,
        (true, false) => DROPEFFECT_MOVE,
        (false, true) => DROPEFFECT_COPY,
        _ if from_shared => DROPEFFECT_COPY,
        _ if files.iter().all(|f| same_volume(f, dest)) => DROPEFFECT_MOVE,
        _ => DROPEFFECT_COPY,
    };
    let same_dir = files.iter().all(|f| util::parent(f).is_some_and(|p| util::eq_path(&p, dest)));
    // 같은 폴더에 놓기: 이동은 할 일이 없고, 복사는 Ctrl을 눌렀을 때만 ("- 복사본"을 만든다. 탐색기와 같음).
    // 살짝 끌었다 제자리에 놓는 실수로 사본이 생기지 않게 한다
    if same_dir && (want == DROPEFFECT_MOVE || keys.0 & MK_CONTROL.0 == 0) {
        return DROPEFFECT_NONE;
    }
    if allowed.0 & want.0 != 0 {
        want
    } else if allowed.0 & DROPEFFECT_COPY.0 != 0 {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    }
}

impl DropTarget {
    pub fn new(hwnd: HWND) -> DropTarget {
        // 끌고 있는 항목의 미리보기 이미지를 그려 주는 셸 도우미
        let helper = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
        DropTarget { hwnd, state: RefCell::new(State { helper, ..Default::default() }) }
    }

    /// 커서 아래 대상 폴더와 처리 방식을 정하고 *effect(커서 모양)를 채운다
    fn retarget(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) {
        let found = with_app(|app| app.drop_dir_at(*pt));
        if found.is_none() {
            crate::diag::log(|| "drop: app busy, cannot resolve folder".to_string());
        }
        let pins = matches!(found, Some(DropAt::Pins));
        let link = if let Some(DropAt::Link(_, id)) = &found { Some(*id) } else { None };
        let (dir, favorites) = match found {
            Some(DropAt::Dir(d) | DropAt::Link(d, _)) => (Some(d), false),
            Some(DropAt::Favorites | DropAt::Pins) => (None, true),
            _ => (None, false),
        };
        let mut st = self.state.borrow_mut();
        let own = handle_ourselves(&st.files, keys);
        let was_own = std::mem::replace(&mut st.own, own);
        st.favorites = favorites;
        st.pins = pins;
        let moved = dir != st.dir || link != st.link;
        st.link = link;
        unsafe {
            if st.own {
                if let Some(t) = st.target.take() {
                    let _ = t.DragLeave();
                }
                if dir != st.dir {
                    crate::diag::log(|| format!("drop: own target {dir:?}"));
                }
                st.dir = dir;
                *effect = match (&st.dir, &st.files) {
                    (Some(d), Some(f)) => own_effect(f, d, keys, *effect, from_link(f, d, st.from_shared)),
                    (None, Some(_)) if favorites => fav_effect(*effect),
                    _ => DROPEFFECT_NONE,
                };
                return;
            }
            if moved || st.target.is_none() {
                if let Some(t) = st.target.take() {
                    let _ = t.DragLeave();
                }
                st.dir = dir.clone();
                if let (Some(d), Some(data)) = (dir, st.data.clone())
                    && link.is_none_or(|id| link_ready(&mut st.link_check, &d, id, moved || was_own, crate::app::drop_ready))
                {
                    match shell::folder_drop_target(self.hwnd, &d) {
                        Ok(t) => {
                            let r = t.DragEnter(&data, keys, *pt, effect);
                            crate::diag::log(|| format!("drop: shell target {d} DragEnter {r:?} effect={}", (*effect).0));
                            if r.is_ok() {
                                st.target = Some(t);
                            }
                        }
                        Err(e) => crate::diag::log(|| format!("drop: no shell target for {d}: {e}")),
                    }
                }
                if st.target.is_none() {
                    *effect = DROPEFFECT_NONE;
                }
            } else if let Some(t) = &st.target {
                if t.DragOver(keys, *pt, effect).is_err() {
                    *effect = DROPEFFECT_NONE;
                }
            }
        }
    }

    fn reset(&self) {
        {
            let mut st = self.state.borrow_mut();
            st.data = None;
            st.files = None;
            st.dir = None;
            st.link = None;
            st.favorites = false;
            st.pins = false;
            st.target = None;
        }
        with_app(|app| app.clear_drop_hover());
    }
}

fn point(pt: &POINTL) -> POINT {
    POINT { x: pt.x, y: pt.y }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(&self, pdataobj: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let data = pdataobj.ok()?.clone();
        let files = shell::dropped_paths(&data).filter(|f| !f.is_empty());
        crate::diag::log(|| format!("drop: DragEnter at {},{} files={:?}", pt.x, pt.y, files.as_ref().map(|f| f.len())));
        {
            let mut st = self.state.borrow_mut();
            st.data = Some(data.clone());
            st.from_shared = files.as_ref().is_some_and(|f| with_app(|app| f.iter().any(|p| app.in_shared_folder(p))).unwrap_or(false));
            st.files = files;
            st.dir = None;
            st.target = None;
        }
        self.retarget(keys, pt, effect);
        if let Some(h) = &self.state.borrow().helper {
            unsafe {
                let _ = h.DragEnter(self.hwnd, &data, &point(pt), *effect);
            }
        }
        Ok(())
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.retarget(keys, pt, effect);
        if let Some(h) = &self.state.borrow().helper {
            unsafe {
                let _ = h.DragOver(&point(pt), *effect);
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        crate::diag::log(|| "drop: DragLeave".to_string());
        if let Some(t) = self.state.borrow_mut().target.take() {
            unsafe {
                let _ = t.DragLeave();
            }
        }
        if let Some(h) = &self.state.borrow().helper {
            unsafe {
                let _ = h.DragLeave();
            }
        }
        self.reset();
        Ok(())
    }

    /// 놓을 때는 버튼이 이미 떼어져 키 상태로 방식을 다시 정할 수 없으므로 마지막 DragOver의 결정을 따른다
    fn Drop(&self, pdataobj: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let data = pdataobj.ok()?.clone();
        let (own, target, helper, dir, link, files, favorites, pins, from_shared) = {
            let mut st = self.state.borrow_mut();
            (st.own, st.target.take(), st.helper.clone(), st.dir.clone(), st.link, st.files.take(), st.favorites, st.pins, st.from_shared)
        };
        unsafe {
            if own {
                *effect = match (&dir, &files) {
                    (Some(d), Some(f)) => own_effect(f, d, keys, *effect, from_link(f, d, from_shared)),
                    (None, Some(_)) if favorites => fav_effect(*effect),
                    _ => DROPEFFECT_NONE,
                };
            }
            if let Some(h) = &helper {
                let _ = h.Drop(&data, &point(pt), *effect);
            }
            match (own, dir, files, target) {
                (true, Some(dest), Some(paths), _) => {
                    let e = *effect;
                    crate::diag::log(|| format!("drop: own {} {} item(s) -> {dest}", if e == DROPEFFECT_MOVE { "move" } else { "copy" }, paths.len()));
                    let op = match e {
                        DROPEFFECT_COPY => Some(FileOp::Copy { paths, dest: dest.clone() }),
                        DROPEFFECT_MOVE => Some(FileOp::Move { paths, dest: dest.clone() }),
                        _ => None,
                    };
                    if e == DROPEFFECT_MOVE {
                        // 앱이 옮기므로 끌어온 쪽이 원본을 지우지 않도록 NONE으로 알린다 (최적화된 이동)
                        *effect = DROPEFFECT_NONE;
                    }
                    match (op, link) {
                        (Some(op), Some(id)) => {
                            with_app(|app| app.drop_on_link(op, dest, id));
                        }
                        (Some(op), None) => {
                            shell::spawn_file_op(self.hwnd, op);
                            with_app(|app| app.note_shared_drop(&dest));
                        }
                        (None, _) => {}
                    }
                }
                // 즐겨찾기에 넣거나 이 작업 공간에 고정하기만 하고 파일은 건드리지 않는다
                (true, None, Some(paths), _) if favorites && *effect != DROPEFFECT_NONE => {
                    crate::diag::log(|| format!("drop: add {} item(s) to {}", paths.len(), if pins { "pins" } else { "favorites" }));
                    with_app(|app| if pins { app.pin_paths(&paths) } else { app.add_favorite_paths(&paths) });
                }
                (false, _, _, Some(t)) => {
                    let r = t.Drop(&data, keys, *pt, effect);
                    crate::diag::log(|| format!("drop: shell Drop {r:?} effect={}", (*effect).0));
                }
                _ => *effect = DROPEFFECT_NONE,
            }
        }
        self.reset();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: DROPEFFECT = DROPEFFECT(7);

    /// 공유 폴더(#145)에서 끌어낸 파일은 같은 드라이브여도 기본이 복사다 (옮기면 묶인 폴더 모두에서 사라진다). Shift면 옮긴다
    #[test]
    fn files_from_a_shared_folder_copy_by_default() {
        let none = MODIFIERKEYS_FLAGS(0);
        let f = vec!["C:\\일\\공유 - 봄\\x.txt".to_string()];
        assert_eq!(own_effect(&f, "C:\\일\\거래처", none, ALL, FromLink::Out), DROPEFFECT_COPY);
        assert_eq!(own_effect(&f, "C:\\일\\거래처", MK_SHIFT, ALL, FromLink::Out), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&f, "C:\\일\\거래처", none, ALL, FromLink::No), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&f, "C:\\일\\공유 - 봄", none, ALL, FromLink::Out), DROPEFFECT_NONE, "back onto its own zone");
    }

    /// 같은 Link 안(#168)에서는 옮긴다: 좁힌 파일을 다른 폴더의 구역에 놓으면 모두에게 보인다. 이미 보이는 구역이면 아무 일도 없다
    #[test]
    fn files_move_within_their_own_link() {
        let none = MODIFIERKEYS_FLAGS(0);
        let f = vec!["C:\\일\\Link - 봄\\가나·봄\\x.txt".to_string()];
        let link = "C:\\일\\Link - 봄";
        assert_eq!(own_effect(&f, link, none, ALL, FromLink::Within), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&f, link, MK_CONTROL, ALL, FromLink::Within), DROPEFFECT_COPY);
        assert_eq!(own_effect(&f, link, none, ALL, FromLink::Seen), DROPEFFECT_NONE);
        assert_eq!(own_effect(&f, link, MK_SHIFT, ALL, FromLink::Seen), DROPEFFECT_NONE);
        assert_eq!(own_effect(&f, link, MK_CONTROL, ALL, FromLink::Seen), DROPEFFECT_COPY);
    }

    /// 탐색기 규칙: 같은 드라이브·공유 안은 이동, 다른 곳은 복사. Shift는 이동, Ctrl은 복사
    #[test]
    fn moves_within_a_volume_and_copies_across() {
        let none = MODIFIERKEYS_FLAGS(0);
        let f = vec!["C:\\a\\x.txt".to_string()];
        assert_eq!(own_effect(&f, "C:\\b", none, ALL, FromLink::No), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&f, "c:\\b", none, ALL, FromLink::No), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&f, "D:\\b", none, ALL, FromLink::No), DROPEFFECT_COPY);
        assert_eq!(own_effect(&f, "\\\\nas\\share\\b", none, ALL, FromLink::No), DROPEFFECT_COPY);
        assert_eq!(own_effect(&f, "D:\\b", MK_SHIFT, ALL, FromLink::No), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&f, "C:\\b", MK_CONTROL, ALL, FromLink::No), DROPEFFECT_COPY);
        let n = vec!["\\\\nas\\share\\a\\x.txt".to_string()];
        assert_eq!(own_effect(&n, "\\\\NAS\\Share\\b", none, ALL, FromLink::No), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&n, "\\\\nas\\other\\b", none, ALL, FromLink::No), DROPEFFECT_COPY);
        assert_eq!(own_effect(&n, "C:\\b", none, ALL, FromLink::No), DROPEFFECT_COPY);
        // 다른 드라이브에서 섞여 온 파일은 복사
        let mixed = vec!["C:\\a\\x.txt".to_string(), "D:\\y.txt".to_string()];
        assert_eq!(own_effect(&mixed, "C:\\b", none, ALL, FromLink::No), DROPEFFECT_COPY);
    }

    /// 압축 파일 안에서 꺼내는 것은 복사, 압축 파일 자체는 다른 파일처럼 같은 드라이브면 이동
    #[test]
    fn archive_contents_copy_but_archive_files_move() {
        let dir = std::env::temp_dir().join(format!("sakadu-drop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zip = dir.join("묶음.zip");
        std::fs::write(&zip, b"PK").unwrap();
        let z = zip.to_string_lossy().into_owned();
        let dest = format!("{}\\다른 곳", &z[..2]);
        let none = MODIFIERKEYS_FLAGS(0);
        assert_eq!(own_effect(std::slice::from_ref(&z), &dest, none, ALL, FromLink::No), DROPEFFECT_MOVE);
        assert_eq!(own_effect(&[format!("{z}\\a.txt")], &dest, none, ALL, FromLink::No), DROPEFFECT_COPY);
        assert_eq!(own_effect(&[format!("{z}\\a.txt")], &dest, MK_SHIFT, ALL, FromLink::No), DROPEFFECT_COPY);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_into_itself_or_same_folder_move() {
        let dir = vec!["C:\\a\\폴더".to_string()];
        assert_eq!(own_effect(&dir, "C:\\a\\폴더", MODIFIERKEYS_FLAGS(0), ALL, FromLink::No), DROPEFFECT_NONE);
        assert_eq!(own_effect(&dir, "C:\\a\\폴더\\하위", MODIFIERKEYS_FLAGS(0), ALL, FromLink::No), DROPEFFECT_NONE);
        // 이름이 앞부분만 같은 다른 폴더는 허용 (같은 드라이브라 이동)
        assert_eq!(own_effect(&dir, "C:\\a\\폴더2", MODIFIERKEYS_FLAGS(0), ALL, FromLink::No), DROPEFFECT_MOVE);
        let f = vec!["C:\\a\\x.txt".to_string()];
        assert_eq!(own_effect(&f, "C:\\a", MK_SHIFT, ALL, FromLink::No), DROPEFFECT_NONE);
        // 같은 폴더에 그냥 놓으면 아무 일도 없고, Ctrl을 누르고 놓아야 "- 복사본"을 만든다
        assert_eq!(own_effect(&f, "C:\\a", MODIFIERKEYS_FLAGS(0), ALL, FromLink::No), DROPEFFECT_NONE);
        assert_eq!(own_effect(&f, "C:\\a", MK_CONTROL, ALL, FromLink::No), DROPEFFECT_COPY);
    }

    #[test]
    fn respects_allowed_effects_and_modes() {
        let f = vec!["C:\\a\\x.txt".to_string()];
        assert_eq!(own_effect(&f, "D:\\b", MK_SHIFT, DROPEFFECT_COPY, FromLink::No), DROPEFFECT_COPY);
        // 원본이 이동을 허락하지 않으면(읽기 전용 원본 등) 같은 드라이브여도 복사
        assert_eq!(own_effect(&f, "C:\\b", MODIFIERKEYS_FLAGS(0), DROPEFFECT_COPY, FromLink::No), DROPEFFECT_COPY);
        // Ctrl+Shift는 바로 가기라 셸에 맡긴다
        assert!(!handle_ourselves(&Some(f.clone()), MODIFIERKEYS_FLAGS(MK_CONTROL.0 | MK_SHIFT.0)));
        assert!(!handle_ourselves(&Some(f.clone()), MODIFIERKEYS_FLAGS(MK_ALT)));
        assert!(!handle_ourselves(&Some(f.clone()), MK_RBUTTON));
        assert!(!handle_ourselves(&None, MODIFIERKEYS_FLAGS(0)));
        assert!(handle_ourselves(&Some(f), MODIFIERKEYS_FLAGS(0)));
    }

    /// 셸에 맡기는 끌기(Alt·오른쪽 버튼)도 Link 폴더를 창 스레드에서 열어 보지 않는다: 답이 올 때까지는 놓을 수 없고, 줄을 떠났다 오면 다시 묻는다
    #[test]
    fn a_link_row_waits_for_its_check() {
        static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        fn slow_yes(_: &str, _: FolderId) -> bool {
            drop(GATE.lock());
            true
        }
        fn no(_: &str, _: FolderId) -> bool {
            false
        }
        fn answered(slot: &Option<LinkCheck>) {
            for _ in 0..500 {
                if slot.as_ref().unwrap().answer.get().is_some() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("no answer");
        }
        let (a, b) = (Some((1, 2)), Some((1, 3)));
        let mut slot = None;
        let hold = GATE.lock().unwrap();
        assert!(!link_ready(&mut slot, "Z:\\Link", a, true, slow_yes), "asks first");
        let asked = slot.as_ref().unwrap().answer.clone();
        assert!(!link_ready(&mut slot, "Z:\\Link", a, true, slow_yes), "left and came back while asking");
        assert!(Arc::ptr_eq(&asked, &slot.as_ref().unwrap().answer), "still the same question");
        drop(hold);
        answered(&slot);
        assert!(link_ready(&mut slot, "Z:\\Link", a, false, no), "the answer is kept while over the row");
        assert!(!link_ready(&mut slot, "Z:\\Link", b, false, no), "another folder is another question");
        answered(&slot);
        assert!(!link_ready(&mut slot, "Z:\\Link", b, false, slow_yes), "refused");
        assert!(!link_ready(&mut slot, "Z:\\Link", b, true, slow_yes), "asks again after coming back");
        answered(&slot);
        assert!(link_ready(&mut slot, "Z:\\Link", b, false, no));
    }
}
