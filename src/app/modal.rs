//! 모달 작업 실행 (App 빌림이 풀린 상태), 메뉴, 입력 상자 색

use super::*;

// ---------- 모달 작업 실행 (App 빌림이 풀린 상태) ----------

pub fn execute(hwnd: HWND, act: Deferred) {
    let _stage = crate::stall::stage(deferred_stage(&act));
    match act {
        Deferred::Close => unsafe {
            // 복사·이동이 도는 중에 끝내면 그 작업이 파일 중간에서 끊긴다: 창만 숨기고 작업이 끝난 뒤에 끝낸다 (진행 창은 그대로 보인다)
            if crate::quit_would_lose_work(hwnd) {
                crate::diag::log(|| "close: waiting for file operations".to_string());
                let _ = ShowWindow(hwnd, SW_HIDE);
                set_timer(hwnd, TIMER_CLOSE_WAIT, 500);
            } else {
                let _ = DestroyWindow(hwnd);
            }
        },
        Deferred::WindowMenu { pt } => unsafe {
            // Windows의 창 메뉴를 그대로 띄우되 고른 것만 실행한다 (최대화 여부에 맞춰 줄을 켜고 끈다: 기본 처리가 하던 일)
            let menu = GetSystemMenu(hwnd, false);
            let zoomed = IsZoomed(hwnd).as_bool();
            for (id, on) in [(SC_RESTORE, zoomed), (SC_MOVE, !zoomed), (SC_SIZE, !zoomed), (SC_MAXIMIZE, !zoomed), (SC_MINIMIZE, true), (SC_CLOSE, true)] {
                let _ = EnableMenuItem(menu, id, MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED });
            }
            let cmd = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_LEFTBUTTON).0, pt.x, pt.y, hwnd, None).0 as u32;
            with_app(|a| a.window_menu_closed = Some(std::time::Instant::now()));
            if cmd != 0 {
                let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(cmd as usize), LPARAM(0));
            }
        },
        Deferred::HideToTray => unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
            // 숨어 있는 동안 그림을 놓는다 (썸네일·아이콘·움직이는 gif 프레임, 그리기 판). 다시 보이면 보이는 것만 다시 만든다
            with_app(|a| a.gfx.discard());
            // 숨어 있는 동안 쓰지 않는 메모리를 돌려준다. 다시 띄우면 필요한 만큼 돌아온다
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        },
        Deferred::Open { pane, paths, dir } => {
            // 압축 파일 하나만 열 때는 폴더처럼 들어간다 (여럿이면 기본 프로그램으로)
            let one = paths.len() == 1;
            for path in paths {
                open_one(hwnd, pane, &path, dir.as_deref(), one);
            }
        }
        Deferred::ConfirmRename { tab, path, old, new } => {
            let text = format!("확장자를 바꾸면 파일을 열지 못할 수도 있어요.\n\n‘{old}’ → ‘{new}’\n\n이대로 바꿀까요?");
            let yes = unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(text), w!("이름 바꾸기"), MB_YESNO | MB_ICONWARNING) } == IDYES;
            with_app(|a| if yes { a.start_rename(tab, path, new) } else { a.reopen_rename(tab, &path, &new) });
        }
        Deferred::AskThen { text, then } => {
            let yes = unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(text), w!("Link"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) } == IDYES;
            if yes {
                execute(hwnd, *then);
            }
        }
        Deferred::Delete { paths, permanent } => shell::spawn_file_op(hwnd, FileOp::Delete { paths, permanent }),
        Deferred::ConfirmOpen { pane, paths } => {
            let text = format!("파일 {}개를 한꺼번에 열까요?", paths.len());
            if ask_yes(hwnd, &text) {
                for path in paths {
                    let dir = util::parent(&path);
                    open_one(hwnd, pane, &path, dir.as_deref(), false);
                }
            }
        }
        Deferred::DragOut(paths, copy_only) => {
            let _ = shell::drag_out(hwnd, &paths, copy_only);
        }
        Deferred::Verb { paths, verb: "properties", pane } => open_properties(hwnd, pane, &paths),
        Deferred::Verb { paths, verb, pane } => {
            // 복사·잘라내기는 탐색기 메뉴 없이 바로 클립보드에 (안 되면 메뉴의 동사로)
            let quick = matches!(verb, "copy" | "cut") && shell::put_files_on_clipboard(hwnd, &paths, verb == "cut").inspect_err(|e| crate::diag::log(|| format!("clipboard: data object failed: {e}"))).is_ok();
            let ok = quick || shell::invoke_verb(hwnd, &paths, verb).is_ok();
            if matches!(verb, "copy" | "cut") {
                let text = match (ok, verb) {
                    (false, _) => "클립보드에 올리지 못했어요 · 다시 해 보세요".to_string(),
                    (true, "cut") => format!("항목 {}개를 잘라냈어요", paths.len()),
                    (true, _) => format!("항목 {}개를 복사했어요", paths.len()),
                };
                // 공유 공간(#145)에 묶인 폴더를 복사하면 공유 파일은 함께 가지 않는다 (공유 폴더에 따로 있다)
                let text = match with_app(|a| a.member_copy_note(&paths)).flatten() {
                    Some(note) if ok => format!("{text} · {note}"),
                    _ => text,
                };
                with_app(|a| a.flash(pane.min(a.panes.len() - 1), text));
            }
        }
        Deferred::Paste { pane, dest } => match shell::clipboard_files() {
            Some((paths, false)) if !paths.is_empty() => {
                // 공유 폴더(#145)에 붙여 넣으면 어디에 들어갔는지 알린다
                with_app(|a| a.note_shared_drop(&dest));
                shell::spawn_file_op(hwnd, FileOp::Copy { paths, dest });
            }
            Some((clip, true)) if !clip.is_empty() => {
                // 클립보드는 옮기기가 끝난 뒤에 정리한다 (같은 폴더·취소·실패면 다시 붙여넣을 수 있게)
                let seq = shell::clipboard_seq();
                let paths: Vec<String> = clip.iter().filter(|p| !util::parent(p).is_some_and(|d| util::eq_path(&d, &dest))).cloned().collect();
                let busy = with_app(|a| a.moving.busy(&paths)).unwrap_or(false);
                if busy {
                    with_app(|a| a.flash(pane, "잘라낸 파일을 옮기는 중이에요"));
                } else if paths.is_empty() {
                    with_app(|a| a.flash(pane, "이미 이 폴더에 있어요 · 다른 폴더에 붙여넣으세요"));
                } else if let Some(id) = with_app(|a| a.moving.begin(&paths)) {
                    with_app(|a| a.note_shared_drop(&dest));
                    shell::spawn_cut_paste(hwnd, paths, dest, seq, clip, id);
                }
            }
            _ => {
                with_app(|a| a.flash(pane, "클립보드에 붙여넣을 파일이 없어요"));
            }
        },
        Deferred::Menu { pane, paths, dir, pt } => show_menu(hwnd, MenuRequest { pane, paths, dir, pt }),
        Deferred::PrepareMenu { pane, paths, dir } => prepare_menu(hwnd, pane, paths, dir),
        Deferred::FavMenu { row, pt } => with_menu(|| fav_ui::show_fav_menu(hwnd, row, pt)),
        Deferred::SideMenu { side, pt } => with_menu(|| sidebar::show_side_menu(hwnd, side, pt)),
        Deferred::PinMenu { index, pt } => with_menu(|| fav_ui::show_pin_menu(hwnd, index, pt)),
        Deferred::RailMenu { index, pt } => with_menu(|| ws_rail::show_rail_menu(hwnd, index, pt)),
        Deferred::TabMenu { pane, tab, pt } => with_menu(|| tabs::show_tab_menu(hwnd, pane, tab, pt)),
        Deferred::WsDropMenu { pt } => with_menu(|| ws_drop::show_drop_menu(hwnd, pt)),
        Deferred::ZoneMenu { pane, folder, pt } => with_menu(|| zones::show_zone_menu(hwnd, pane, folder, pt)),
        Deferred::PreviewSync => preview::sync_handler(),
        Deferred::Settings { ctl, index, pt } => settings_ui::run_deferred(hwnd, ctl, index, pt),
        Deferred::PalMenu { pt } => palette::show_pal_menu(hwnd, pt),
        Deferred::InstallService => palette::install_service(hwnd),
        Deferred::StartMenu { pane, item, loc, pt } => with_menu(|| start::show_start_menu(hwnd, pane, item, loc, pt)),
        Deferred::WorkspaceMenu { pt } => with_menu(|| ws_rail::show_workspace_menu(hwnd, pt)),
        Deferred::NetFix { tab, share, ask } => {
            let r = crate::listing::net_connect(hwnd, &share, ask);
            with_app(|a| a.after_net_fix(tab, r));
        }
    }
}

/// 파일 하나 열기. 폴더를 가리키는 바로 가기(.lnk)는 Sakadu 안에서 그 폴더로 간다.
/// enter_archive면 셸이 폴더로 읽는 압축 파일(zip·7z 등)은 같은 탭에서 들어간다 (못 읽는 형식과 압축 파일 안의 압축 파일은 연다)
pub(super) fn open_one(hwnd: HWND, pane: usize, path: &str, dir: Option<&str>, enter_archive: bool) {
    if path.to_lowercase().ends_with(".lnk") {
        if let Some(target) = shell::shortcut_target_dir(path) {
            with_app(|a| a.navigate(pane, Location::Dir(target), None));
            return;
        }
    }
    if enter_archive && crate::archive::enterable(path) {
        with_app(|a| a.navigate(pane, Location::Dir(path.to_string()), None));
        return;
    }
    // 압축 파일 안의 파일은 셸의 '열기'로 (임시 폴더에 풀어 연다)
    if crate::archive::inside(path) {
        if let Err(e) = shell::open_default(hwnd, path) {
            crate::diag::log(|| format!("open: archive item failed: {e}"));
        }
        return;
    }
    shell::open_path(hwnd, path, dir);
}

/// 속성 창을 연다 (Alt+Enter, 메뉴의 '속성'). 열지 못하면 알린다: 많이 골랐을 때 아무 말 없이 뜨지 않았다 (#190)
fn open_properties(hwnd: HWND, pane: usize, paths: &[String]) {
    if let Err(e) = shell::show_properties(hwnd, paths) {
        crate::diag::log(|| format!("properties: {} items failed: {e}", paths.len()));
        with_app(|a| a.flash(pane.min(a.panes.len() - 1), "속성 창을 열지 못했어요"));
    }
}

/// 팝업 메뉴를 띄우는 동안 표시해 둔다: 메뉴 위로 간 마우스 때문에 떠 있는 패널이 닫히지 않게
pub(super) fn with_menu(f: impl FnOnce()) {
    with_app(|a| a.menu_open = true);
    f();
    with_app(|a| a.menu_open = false);
}

pub(super) fn remove_search_folder(hwnd: HWND, folders: &crate::folders::Folders, root: &str) {
    let text = format!("이 폴더를 검색에서 뺄까요?\n{root}");
    if !ask_yes(hwnd, &text) {
        return;
    }
    let msg = match folders.remove(root) {
        Ok(()) => format!("검색에서 뺐어요: {root}"),
        Err(e) => crate::folders::save_failed(&e),
    };
    with_app(|a| a.flash(a.active, msg));
}

pub(super) struct MenuRequest {
    pane: usize,
    paths: Vec<String>,
    dir: Option<String>,
    pt: POINT,
}

/// 멈춤 기록에 적을 이름 (stall.rs)
fn deferred_stage(act: &Deferred) -> &'static str {
    match act {
        Deferred::Open { .. } | Deferred::ConfirmOpen { .. } => "파일 열기",
        Deferred::Menu { .. } => "탐색기 메뉴 띄우기",
        Deferred::PrepareMenu { .. } => "탐색기 메뉴 준비",
        Deferred::Verb { .. } => "셸 동작(복사·잘라내기·속성)",
        Deferred::Paste { .. } => "붙여넣기 준비(클립보드 읽기)",
        Deferred::DragOut { .. } => "끌어 내보내기",
        Deferred::PreviewSync => "미리 보기 처리기 맞추기",
        Deferred::NetFix { .. } => "네트워크 연결",
        Deferred::ConfirmRename { .. } => "이름 바꾸기 확인",
        _ => "메뉴·설정",
    }
}

pub(super) struct PreparedMenu {
    paths: Vec<String>,
    dir: Option<String>,
    extended: bool,
    menu: shell::ShellMenu,
    single_dir: bool,
    state: MenuState,
}

thread_local! {
    /// 오른쪽 버튼을 누를 때 미리 만든 셸 메뉴
    static PREPARED_MENU: RefCell<Option<PreparedMenu>> = const { RefCell::new(None) };
    static PREPARING_MENU: Cell<bool> = const { Cell::new(false) };
    /// 준비 도중(셸 확장이 메시지를 돌리는 사이) 버튼을 떼면, 준비가 끝나는 즉시 띄운다
    static SHOW_AFTER_PREPARE: RefCell<Option<MenuRequest>> = const { RefCell::new(None) };
}

/// 미리 만들어 둔 셸 메뉴를 놓는다. 앱이 끝날 때 OLE를 풀기 전에 불러야 한다: 놓지 않으면 스레드가 끝날 때야 놓이는데,
/// 그때는 메뉴를 만든 셸 확장 DLL이 이미 내려가 있을 수 있다 (오른쪽 버튼을 누른 채 창 밖에서 뗀 경우)
pub fn drop_prepared_menu() {
    PREPARED_MENU.with(|m| m.borrow_mut().take());
    SHOW_AFTER_PREPARE.with(|s| s.borrow_mut().take());
}

/// 빈 곳 메뉴의 '정렬 기준' 줄: 기준들(지금 것에 체크), 구분선, 오름차순·내림차순 (탐색기의 정렬 메뉴와 같은 짜임)
fn sort_lines(sort: Arrange) -> Vec<shell::CustomLine<'static>> {
    use shell::CustomLine;
    let mut lines: Vec<CustomLine> = OrderKey::ALL.iter().map(|k| CustomLine::Item(ID_SORT_KEY + k.to_u8() as u32, sort_key_line(*k), *k == sort.key)).collect();
    lines.push(CustomLine::Sep);
    lines.push(CustomLine::Item(ID_SORT_ASC, "오름차순(&A)", !sort.desc));
    lines.push(CustomLine::Item(ID_SORT_DESC, "내림차순(&D)", sort.desc));
    lines
}

/// '정렬 기준' 안의 줄 글: 기준 이름(OrderKey::label)에 그 줄을 고르는 글자를 붙인 것
fn sort_key_line(key: OrderKey) -> &'static str {
    match key {
        OrderKey::Name => "이름(&N)",
        OrderKey::Modified => "수정한 날짜(&M)",
        OrderKey::Type => "유형(&T)",
        OrderKey::Size => "크기(&S)",
        OrderKey::Created => "만든 날짜(&C)",
    }
}

/// '정렬 기준'에서 고른 줄대로 바꾼 정렬. 정렬 줄이 아니면 None.
/// 기준을 고르면 그 기준의 처음 방향으로 (지금 기준을 다시 고르면 그대로), 방향을 고르면 방향만
fn picked_sort(sort: Arrange, id: u32) -> Option<Arrange> {
    match id {
        ID_SORT_ASC => Some(Arrange { desc: false, ..sort }),
        ID_SORT_DESC => Some(Arrange { desc: true, ..sort }),
        _ => {
            let key = OrderKey::ALL.into_iter().find(|k| ID_SORT_KEY + k.to_u8() as u32 == id)?;
            Some(if key == sort.key { sort } else { Arrange { key, desc: key.starts_desc(), ..sort } })
        }
    }
}

/// 빈 곳 메뉴의 '분류 방법' 줄들: 없음 | 기준들. 지금 값에 체크
fn group_lines(sort: Arrange) -> Vec<shell::CustomLine<'static>> {
    use shell::CustomLine;
    let line = |k: GroupKey| CustomLine::Item(ID_GROUP_KEY + k.to_u8() as u32, group_key_line(k), k == sort.group);
    let mut lines = vec![line(GroupKey::None), CustomLine::Sep];
    lines.extend(GroupKey::ALL.into_iter().filter(|k| *k != GroupKey::None).map(line));
    lines
}

/// ‘분류 방법’ 안의 줄 글: 없음밖에는 정렬 기준과 같은 글 (같은 글자로 고른다)
fn group_key_line(key: GroupKey) -> &'static str {
    key.order_key().map_or("없음(&X)", sort_key_line)
}

/// '분류 방법'에서 고른 줄대로 바꾼 정렬 (묶음만 바뀐다). 분류 줄이 아니면 None
fn picked_group(sort: Arrange, id: u32) -> Option<Arrange> {
    let group = GroupKey::ALL.into_iter().find(|k| ID_GROUP_KEY + k.to_u8() as u32 == id)?;
    Some(Arrange { group, ..sort })
}

/// 메뉴를 만들 때의 칸 상태: 사카두가 넣는 줄의 체크와 글이 여기서 나온다. 띄울 때와 다르면 미리 만든 메뉴를 버린다
#[derive(Clone, PartialEq, Default)]
pub(super) struct MenuState {
    /// 빈 곳 메뉴에 넣을 '정렬 기준'의 지금 값 (그 칸의 정렬)
    sort: Option<Arrange>,
    /// 고른 항목을 맨 위에 고정할 수 있으면: 지금 모두 고정돼 있는지 (App::top_state)
    top: Option<bool>,
    /// 고른 항목을 숨기거나 풀 수 있으면: 지금 모두 숨김인지 (App::hide_state, #191. 목록의 속성으로만 정한다)
    hidden: Option<bool>,
    /// '공유 공간' 하위 메뉴의 줄 (#145). 비었으면 하위 메뉴를 두지 않는다
    spaces: Vec<SpaceLine>,
    /// 고른 것에 공유 파일이 있다: 메뉴의 '삭제'도 사카두가 묻고 지운다 (#145)
    shared: bool,
    /// 고른 것이 모두 한 Link 구역의 항목이면 그 Link 폴더: 'Link 폴더에서 보기' 줄을 넣는다 (#168)
    link_folder: Option<String>,
}

fn menu_state(pane: usize, paths: &[String]) -> MenuState {
    with_app(|a| {
        let targets = a.space_targets(pane, paths);
        let here = a.panes.get(pane).and_then(|p| p.tab().loc.dir().map(String::from));
        MenuState {
            sort: a.panes.get(pane).map(|p| p.sort),
            top: a.top_state(pane, paths),
            hidden: a.hide_state(pane, paths),
            spaces: space_lines(&targets, a.can_make_space(pane, paths), &a.space_marks, &a.spaces),
            shared: paths.iter().any(|p| a.in_shared_folder(p)),
            link_folder: zones::link_folder_of(paths, here.as_deref(), |d| a.spaces.of_folder(d).is_some()),
        }
    })
    .unwrap_or_default()
}

/// '공유 공간' 하위 메뉴의 줄 (글을 지닌다: 메뉴를 만들 때 빌려 준다)
#[derive(Clone, PartialEq, Debug)]
pub(super) enum SpaceLine {
    Item(u32, String, bool),
    Off(u32, String),
    Sep,
}

/// 메뉴 글에서 '&'가 밑줄 글자로 읽히지 않게 한다 (공간 이름은 사용자가 지은 것)
fn menu_text(s: &str) -> String {
    s.replace('&', "&&")
}

/// '공유 공간' 하위 메뉴의 줄 (#145). targets: 메뉴의 대상 폴더 (고른 폴더들, 고른 것이 없으면 그 칸의 폴더. 비었으면 줄이 없다),
/// siblings: 고른 폴더들로 바로 만들 수 있다 (한 폴더 안의 폴더 둘 이상).
/// 줄: [고른 폴더로 만들기] · 묶을 폴더로 표시(또는 표시 풀기) · [표시한 폴더와 묶어 만들기] | 있는 공간마다 '이름'에 더하기
/// (이미 다 묶였으면 체크, 더할 수 없으면 흐리게)
pub(super) fn space_lines(targets: &[String], siblings: bool, marks: &sakadu::spaces::Marks, spaces: &sakadu::spaces::Spaces) -> Vec<SpaceLine> {
    use sakadu::spaces::{Problem, same_dir};
    let mut out = Vec::new();
    if targets.is_empty() {
        return out;
    }
    if siblings {
        out.push(SpaceLine::Item(ID_NEW_SPACE, "고른 폴더로 새 Link 만들기(&N)".into(), false));
    }
    let all_marked = targets.iter().all(|t| marks.contains(t));
    out.push(if all_marked {
        SpaceLine::Item(ID_SPACE_UNMARK, "연결 표시 풀기(&U)".into(), false)
    } else {
        SpaceLine::Item(ID_SPACE_MARK, "연결할 폴더로 표시(&M)".into(), false)
    });
    if !marks.is_empty() && marks.with(targets).len() >= 2 {
        let n = marks.len();
        let label = if all_marked { format!("표시한 폴더 {n}개로 새 Link 만들기(&C)") } else { format!("표시한 폴더 {n}개와 이어 새 Link 만들기(&C)") };
        out.push(SpaceLine::Item(ID_SPACE_FROM_MARKS, label, false));
    }
    if !spaces.is_empty() {
        out.push(SpaceLine::Sep);
    }
    for (k, sp) in spaces.list().iter().enumerate().take(SPACE_MENU_MAX) {
        let id = ID_SPACE_ADD + k as u32;
        let label = format!("‘{}’에 더하기", menu_text(&sp.name));
        let joined = targets.iter().all(|t| sp.members.iter().any(|m| same_dir(m, t)));
        let can = targets.iter().all(|t| matches!(spaces.can_add(k, t), Ok(()) | Err(Problem::AlreadyMember)));
        out.push(if joined {
            SpaceLine::Item(id, label, true)
        } else if can {
            SpaceLine::Item(id, label, false)
        } else {
            SpaceLine::Off(id, label)
        });
    }
    out
}

/// 압축 파일 안을 보는 중인지 (칸의 폴더로, 칸이 없으면 항목 경로로). 압축 파일 자체의 메뉴는 그대로 둔다
fn menu_in_archive(dir: Option<&str>, paths: &[String]) -> bool {
    match (dir, paths.first()) {
        (Some(d), _) => crate::archive::archive_of(d).is_some(),
        (None, Some(p)) => crate::archive::inside(p),
        (None, None) => false,
    }
}

/// 이만큼 넘게 고르면 탐색기 메뉴를 만들지 않고 사카두 줄로 된 가벼운 메뉴를 먼저 띄운다 (#190).
/// 탐색기 메뉴는 고른 항목마다 일해서 이 PC(SSD)에서도 800개에 1초, 2000개에 1~1.6초가 걸렸고, 느린 외장 하드에서는
/// 메뉴가 뜨지 않고 계속 기다리는 것처럼 보였다. 다른 프로그램의 줄(압축 등)은 '탐색기 메뉴 불러오기'를 고를 때 만든다
const MANY_ITEMS: usize = 100;

/// 많이 골랐을 때의 가벼운 메뉴 줄 (#190): 사카두가 넣는 줄(Link 폴더에서 보기·맨 위 고정·숨기기·Link) | 잘라내기·복사 | 삭제 | 속성 |
/// 탐색기 메뉴 불러오기. 사카두 줄의 글은 build_menu가 넣는 것과 같다. 압축 파일 안은 읽기만 하므로 잘라내기·삭제를 뺀다
/// (build_menu가 탐색기 메뉴에서 빼는 줄과 같다)
fn many_lines(state: &MenuState, in_archive: bool) -> Vec<crate::popup::Entry> {
    use crate::popup::Entry;
    let mut out = Vec::new();
    if state.link_folder.is_some() {
        out.push(Entry::item(ID_SHOW_IN_LINK, "Link 폴더에서 보기(&V)"));
    }
    match state.top {
        Some(true) => out.push(Entry::item(ID_TOP_OFF, "맨 위 고정 풀기(&U)")),
        Some(false) => out.push(Entry::item(ID_TOP_ON, "맨 위에 고정(&U)")),
        None => {}
    }
    match state.hidden {
        Some(true) => out.push(Entry::item(ID_HIDE_OFF, "숨김 풀기(&I)")),
        Some(false) => out.push(Entry::item(ID_HIDE_ON, "숨기기(&I)")),
        None => {}
    }
    if !state.spaces.is_empty() {
        let lines = state
            .spaces
            .iter()
            .map(|l| match l {
                SpaceLine::Item(id, label, on) => Entry::check(*id, label, *on),
                SpaceLine::Off(id, label) => {
                    let mut e = Entry::item(*id, label);
                    if let Entry::Item(_, line) = &mut e {
                        line.disabled = true;
                    }
                    e
                }
                SpaceLine::Sep => Entry::Sep,
            })
            .collect();
        out.push(Entry::sub("Link(&L)", lines));
    }
    if !out.is_empty() {
        out.push(Entry::Sep);
    }
    if !in_archive {
        out.push(Entry::item(ID_MANY_CUT, "잘라내기(&T)"));
    }
    out.push(Entry::item(ID_MANY_COPY, "복사(&C)"));
    out.push(Entry::Sep);
    if !in_archive {
        out.push(Entry::item(ID_MANY_DELETE, "삭제(&D)"));
        out.push(Entry::Sep);
    }
    out.push(Entry::item(ID_MANY_PROPERTIES, "속성(&R)"));
    out.push(Entry::Sep);
    out.push(Entry::item(ID_MANY_SHELL, "탐색기 메뉴 불러오기(&E)"));
    out
}

/// 많이 골랐을 때의 가벼운 메뉴를 띄우고 고른 줄을 한다 (#190). 잘라내기·복사·삭제·속성은 Ctrl+X·Ctrl+C·Delete·Alt+Enter와 같은 길이다
/// (공유 파일을 묻는 것, 압축 파일 안을 막는 것까지). '탐색기 메뉴 불러오기'를 골랐으면 true: 부르는 쪽이 탐색기 메뉴를 만들어 띄운다
fn show_many_menu(hwnd: HWND, req: &MenuRequest, state: &MenuState) -> bool {
    let lines = many_lines(state, menu_in_archive(req.dir.as_deref(), &req.paths));
    crate::diag::log(|| format!("menu: {} items, Sakadu lines first (no shell menu)", req.paths.len()));
    let id = crate::popup::show(hwnd, req.pt, &lines, false);
    match id {
        0 => {}
        ID_MANY_SHELL => return true,
        ID_MANY_CUT | ID_MANY_COPY => {
            with_app(|a| a.copy(req.pane, id == ID_MANY_CUT));
        }
        ID_MANY_DELETE => {
            with_app(|a| a.delete(req.pane, key_down(VK_SHIFT)));
        }
        ID_MANY_PROPERTIES => {
            with_app(|a| a.properties(req.pane));
        }
        _ => {
            run_sakadu_line(hwnd, req.pane, &req.paths, req.dir.clone(), state, id);
        }
    }
    false
}

pub(super) fn build_menu(hwnd: HWND, paths: &[String], dir: Option<&str>, extended: bool, state: &MenuState) -> Option<(shell::ShellMenu, bool)> {
    use shell::Custom;
    let t = std::time::Instant::now();
    let cm = if paths.is_empty() { shell::background_menu(hwnd, dir?) } else { shell::ui_object(hwnd, paths) }.ok()?;
    let object = t.elapsed();
    let in_archive = menu_in_archive(dir, paths);
    let single_dir = paths.len() == 1 && if in_archive { crate::archive::is_folder(&paths[0]) == Some(true) } else { shell::is_dir(&paths[0]) };
    // 이 공간에 고정: 폴더 하나, 빈 곳이면 지금 폴더 (#181, 책갈피 단추 대신). 압축 파일 안은 고정하지 않는다
    let mut custom: Vec<Custom> = if single_dir {
        let mut v = vec![Custom::Item(ID_OPEN_TAB, "새 탭에서 열기(&B)")];
        if !in_archive {
            v.push(Custom::Item(ID_PIN_HERE, "이 공간에 고정(&P)"));
        }
        v.push(Custom::Item(ID_ADD_FAV, "Global에 추가(&F)"));
        v
    } else if paths.len() == 1 {
        vec![Custom::Item(ID_ADD_FAV, "Global에 추가(&F)")]
    } else if paths.is_empty() {
        let mut v = Vec::new();
        if !in_archive {
            v.push(Custom::Item(ID_PIN_HERE, "이 폴더를 이 공간에 고정(&P)"));
        }
        v.push(Custom::Item(ID_ADD_FAV, "이 폴더를 Global에 추가(&F)"));
        v
    } else {
        Vec::new()
    };
    if state.link_folder.is_some() {
        custom.insert(0, Custom::Item(ID_SHOW_IN_LINK, "Link 폴더에서 보기(&V)"));
    }
    if let Some(sort) = state.sort.filter(|_| paths.is_empty()) {
        custom.push(Custom::Sub(ID_SORT_MENU, "정렬 기준(&S)", sort_lines(sort)));
        custom.push(Custom::Sub(ID_GROUP_MENU, "분류 방법(&G)", group_lines(sort)));
    }
    match state.top {
        Some(true) => custom.push(Custom::Item(ID_TOP_OFF, "맨 위 고정 풀기(&U)")),
        Some(false) => custom.push(Custom::Item(ID_TOP_ON, "맨 위에 고정(&U)")),
        None => {}
    }
    match state.hidden {
        Some(true) => custom.push(Custom::Item(ID_HIDE_OFF, "숨김 풀기(&I)")),
        Some(false) => custom.push(Custom::Item(ID_HIDE_ON, "숨기기(&I)")),
        None => {}
    }
    if !state.spaces.is_empty() {
        let lines = state
            .spaces
            .iter()
            .map(|l| match l {
                SpaceLine::Item(id, label, on) => shell::CustomLine::Item(*id, label.as_str(), *on),
                SpaceLine::Off(id, label) => shell::CustomLine::Off(*id, label.as_str()),
                SpaceLine::Sep => shell::CustomLine::Sep,
            })
            .collect();
        custom.push(Custom::Sub(ID_SPACE_MENU, "Link(&L)", lines));
    }
    let query = std::time::Instant::now();
    let mut menu = shell::ShellMenu::new(cm, extended, &custom).ok()?;
    let query = query.elapsed();
    // 압축 파일 안은 읽기만 한다: 압축 파일을 고치는 줄을 뺀다 (꺼내기는 복사·압축 풀기로)
    if in_archive {
        menu.hide_verbs(&["cut", "delete", "rename", "paste", "pastelink", "link"]);
    }
    menu.read_lines();
    // 어디서 오래 걸렸는지 (#188): 셸 객체 만들기, 셸 메뉴 만들기(셸 확장들의 QueryContextMenu), 전체
    crate::diag::log(|| format!("menu: built for {} items: shell object {object:?}, shell menu {query:?}, total {:?}", paths.len(), t.elapsed()));
    Some((menu, single_dir))
}

pub(super) fn prepare_menu(hwnd: HWND, pane: usize, paths: Vec<String>, dir: Option<String>) {
    // 많이 골랐으면 탐색기 메뉴를 미리 만들지 않는다: 띄울 때 가벼운 메뉴부터 보인다 (#190)
    if paths.len() > MANY_ITEMS {
        return;
    }
    let extended = key_down(VK_SHIFT);
    let t = std::time::Instant::now();
    let state = menu_state(pane, &paths);
    PREPARING_MENU.set(true);
    let built = build_menu(hwnd, &paths, dir.as_deref(), extended, &state);
    PREPARING_MENU.set(false);
    crate::diag::log(|| format!("menu: prepared in {:?}", t.elapsed()));
    PREPARED_MENU.with(|m| *m.borrow_mut() = built.map(|(menu, single_dir)| PreparedMenu { paths, dir, extended, menu, single_dir, state }));
    if let Some(req) = SHOW_AFTER_PREPARE.with(|s| s.borrow_mut().take()) {
        show_menu(hwnd, req);
    }
}

/// 사카두가 메뉴에 넣은 줄(새 탭에서 열기, 고정, Global, Link, 맨 위 고정, 숨기기, 정렬·분류)을 한다. 그런 줄이 아니면 false.
/// 탐색기 메뉴와 많이 골랐을 때의 가벼운 메뉴(#190)가 함께 쓴다
fn run_sakadu_line(hwnd: HWND, pane: usize, paths: &[String], dir: Option<String>, state: &MenuState, id: u32) -> bool {
    match id {
        ID_SHOW_IN_LINK => {
            if let Some(folder) = state.link_folder.clone() {
                with_app(|a| a.show_in_link_folder(pane, folder, paths));
            }
        }
        ID_OPEN_TAB => {
            with_app(|a| a.new_tab(pane, Some(Location::Dir(paths[0].clone())), false));
        }
        ID_PIN_HERE => {
            if let Some(target) = paths.first().cloned().or(dir) {
                with_app(|a| a.pin_one(pane, &target, None));
            }
        }
        ID_ADD_FAV => {
            if let Some(target) = paths.first().cloned().or(dir) {
                with_app(|a| a.add_favorite_path(&target, None));
            }
        }
        ID_NEW_SPACE => {
            // 메뉴가 닫힌 뒤라 App 빌림 밖이다: 자리를 고르는 창도 여기서 띄운다
            zones::make_space(hwnd, pane, paths.to_vec());
        }
        ID_SPACE_MARK | ID_SPACE_UNMARK => {
            with_app(|a| a.mark_for_space(pane, paths, id == ID_SPACE_MARK));
        }
        ID_SPACE_FROM_MARKS => {
            // 표시한 폴더들 + 이 메뉴의 대상: 서로 멀리 있으면 공유 폴더를 둘 곳을 고르는 창이 뜬다
            let members = with_app(|a| a.space_marks.with(&a.space_targets(pane, paths))).unwrap_or_default();
            zones::make_space(hwnd, pane, members);
        }
        _ if (ID_SPACE_ADD..ID_SPACE_ADD + SPACE_MENU_MAX as u32).contains(&id) => {
            with_app(|a| a.add_to_space(pane, (id - ID_SPACE_ADD) as usize, paths));
        }
        ID_TOP_ON | ID_TOP_OFF => {
            with_app(|a| a.pin_top(pane, paths, id == ID_TOP_ON));
        }
        ID_HIDE_ON | ID_HIDE_OFF => {
            with_app(|a| a.set_hidden(pane, paths.to_vec(), id == ID_HIDE_ON));
        }
        // '정렬 기준'·'분류 방법'의 줄: 그 칸의 정렬을 바꾼다 (열 머리글을 누른 것과 같은 길)
        _ if (ID_SORT_KEY..=ID_SORT_DESC).contains(&id) || (ID_GROUP_KEY..ID_GROUP_KEY + 16).contains(&id) => {
            with_app(|a| {
                let now = a.panes[pane].sort;
                if let Some(sort) = picked_sort(now, id).or_else(|| picked_group(now, id)) {
                    a.set_sort(pane, sort);
                    a.save_session();
                    a.invalidate();
                }
            });
        }
        _ => return false,
    }
    true
}

pub(super) fn show_menu(hwnd: HWND, req: MenuRequest) {
    if PREPARING_MENU.get() {
        SHOW_AFTER_PREPARE.with(|s| *s.borrow_mut() = Some(req));
        return;
    }
    let extended = key_down(VK_SHIFT);
    let state = menu_state(req.pane, &req.paths);
    // 많이 골랐으면 탐색기 메뉴 없이 사카두 줄부터 (#190). '탐색기 메뉴 불러오기'를 골랐을 때만 아래에서 탐색기 메뉴를 만든다
    if req.paths.len() > MANY_ITEMS && !show_many_menu(hwnd, &req, &state) {
        return;
    }
    let prepared = PREPARED_MENU.with(|m| m.borrow_mut().take());
    // 미리 만든 메뉴를 쓰지 못하면 그 까닭 (기록용: 다시 만드느라 수백 ms 더 걸린다)
    let miss = match &prepared {
        None => "none",
        Some(p) if p.paths != req.paths || p.dir != req.dir => "items",
        Some(p) if p.extended != extended => "shift",
        Some(p) if p.state != state => "state",
        Some(_) => "",
    };
    let prepared = prepared.filter(|_| miss.is_empty());
    let reused = prepared.is_some();
    let (mut menu, single_dir) = match prepared {
        Some(p) => (p.menu, p.single_dir),
        None => match build_menu(hwnd, &req.paths, req.dir.as_deref(), extended, &state) {
            Some(b) => b,
            None => return,
        },
    };
    crate::diag::log(|| if reused { "menu: show (prepared=true)".to_string() } else { format!("menu: show (prepared=false, {miss})") });
    let MenuRequest { pane, paths, dir, pt } = req;
    let Some(picked) = menu.track(hwnd, pt) else { return };
    if run_sakadu_line(hwnd, pane, &paths, dir.clone(), &state, picked.id) {
        return;
    }
    // 폴더 열기·이름 바꾸기는 탐색기 창 대신 이 앱 안에서 처리
    match picked.verb.as_str() {
        "rename" => {
            with_app(|a| a.begin_rename(pane));
        }
        // 공유 파일(#145)이 섞인 삭제는 사카두가 묻고 지운다 (셸의 삭제는 묻지 않는다)
        "delete" if state.shared => {
            with_app(|a| a.delete(pane, key_down(VK_SHIFT)));
        }
        // 잘라내기도 같다: 붙여 넣으면 공유 파일이 모든 구성 폴더에서 빠지므로 Ctrl+X와 같이 먼저 묻는다
        "cut" if state.shared => {
            with_app(|a| a.copy(pane, true));
        }
        "open" | "explore" if single_dir => {
            with_app(|a| a.navigate(pane, Location::Dir(util::normalize(&paths[0])), None));
        }
        // 압축 파일 안의 폴더: '열기'에 동사 이름이 없다 (기본 줄로 알아본다)
        "" if single_dir && menu.default_id() == Some(picked.id) => {
            with_app(|a| a.navigate(pane, Location::Dir(paths[0].clone()), None));
        }
        "opennewwindow" if single_dir => {
            with_app(|a| a.new_tab(pane, Some(Location::Dir(util::normalize(&paths[0]))), true));
        }
        // 한 폴더 안의 여럿은 Alt+Enter와 같이 여러 파일 속성 창을 바로 연다 (#190): 많이 고르면 메뉴의 '속성'이 뜨지 않았다
        "properties" if shell::properties_way(&paths, crate::archive::inside) == shell::PropsWay::Multi => {
            open_properties(hwnd, pane, &paths);
        }
        // 빈 곳 메뉴의 '새 폴더'(반디집 등 다른 프로그램이 넣은 줄, 새로 만들기 > 폴더)는 사카두가 직접 만든다: Ctrl+Shift+N과 같이
        // 걸러 보기를 풀고 이름 상자를 열고 되돌릴 수 있다. 반디집의 Windows 11 메뉴 확장은 탐색기 창 밖에서 실행되면 아무것도 만들지 않았다 (#101)
        _ if paths.is_empty() && is_new_folder_line(&picked) => {
            with_app(|a| a.new_folder(pane));
        }
        _ => {
            // 빈 곳 메뉴의 줄이 항목을 만들면(반디집 '새 폴더', 새로 만들기) 그 항목을 골라 보여 준다 (load::MenuWatch)
            if paths.is_empty() {
                with_app(|a| a.watch_menu_result(pane, &picked.verb));
            }
            // 셸 확장의 줄은 결과를 화면에 알리지 않으므로, 아무 일도 없을 때 원인을 찾을 수 있게 남긴다 (#101)
            let r = menu.invoke(hwnd, picked.id, Some(pt), dir.as_deref());
            crate::diag::log(|| format!("menu: invoke id {} verb {:?} -> {r:?}", picked.id, picked.verb));
            if picked.verb == "properties" && r.is_err() {
                with_app(|a| a.flash(pane.min(a.panes.len() - 1), "속성 창을 열지 못했어요"));
            }
        }
    }
}

#[cfg(test)]
mod space_menu_tests {
    use super::*;
    use sakadu::spaces::{Marks, Spaces};

    fn dirs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn labels(lines: &[SpaceLine]) -> Vec<String> {
        lines
            .iter()
            .map(|l| match l {
                SpaceLine::Item(_, t, true) => format!("[v] {t}"),
                SpaceLine::Item(_, t, false) => t.clone(),
                SpaceLine::Off(_, t) => format!("(off) {t}"),
                SpaceLine::Sep => "-".into(),
            })
            .collect()
    }

    /// 대상이 없으면 하위 메뉴가 없다. 표시 → 묶어 만들기 → 있는 공간에 더하기 차례이고, 이미 묶인 공간은 체크, 더할 수 없으면 흐리다
    #[test]
    fn space_lines_follow_marks_and_spaces() {
        let mut spaces = Spaces::default();
        let mut marks = Marks::default();
        assert!(space_lines(&[], true, &marks, &spaces).is_empty());
        // 처음: 표시만 (한 폴더 안의 여럿이면 바로 만들기도)
        assert_eq!(labels(&space_lines(&dirs(&["D:\\a"]), false, &marks, &spaces)), ["연결할 폴더로 표시(&M)"]);
        assert_eq!(labels(&space_lines(&dirs(&["D:\\a", "D:\\b"]), true, &marks, &spaces))[0], "고른 폴더로 새 Link 만들기(&N)");
        // 하나를 표시한 뒤: 그 폴더에서는 풀기만, 다른 폴더에서는 묶어 만들기
        marks.mark("D:\\a", &spaces).unwrap();
        assert_eq!(labels(&space_lines(&dirs(&["d:\\A\\"]), false, &marks, &spaces)), ["연결 표시 풀기(&U)"]);
        assert_eq!(labels(&space_lines(&dirs(&["E:\\먼 곳"]), false, &marks, &spaces)), ["연결할 폴더로 표시(&M)", "표시한 폴더 1개와 이어 새 Link 만들기(&C)"]);
        marks.mark("E:\\먼 곳", &spaces).unwrap();
        assert_eq!(labels(&space_lines(&dirs(&["E:\\먼 곳"]), false, &marks, &spaces)), ["연결 표시 풀기(&U)", "표시한 폴더 2개로 새 Link 만들기(&C)"]);
        // 있는 공간: 이미 묶였으면 체크, 공유 폴더 자체에서는 흐리게, 이름의 &는 글자 그대로
        let plan = spaces.plan_new(&dirs(&["D:\\업무\\a", "D:\\업무\\b"]), "봄 & 여름", None, &[], |_| false).unwrap();
        spaces.add(plan, None);
        let marks = Marks::default();
        assert_eq!(labels(&space_lines(&dirs(&["D:\\업무\\a"]), false, &marks, &spaces)), ["연결할 폴더로 표시(&M)", "-", "[v] ‘봄 && 여름’에 더하기"]);
        assert_eq!(labels(&space_lines(&dirs(&["E:\\x"]), false, &marks, &spaces))[2], "‘봄 && 여름’에 더하기");
        assert_eq!(labels(&space_lines(&dirs(&["D:\\업무\\Link - 봄 & 여름"]), false, &marks, &spaces))[2], "(off) ‘봄 && 여름’에 더하기");
        // 번호: 더하기 줄은 공간 번호를 지닌다
        assert!(matches!(space_lines(&dirs(&["E:\\x"]), false, &marks, &spaces)[2], SpaceLine::Item(id, _, false) if id == ID_SPACE_ADD));
    }
}

#[cfg(test)]
mod many_menu_tests {
    use super::*;
    use crate::popup::Entry;

    /// 줄을 "번호 글 (글자)"로. 체크는 [v], 흐린 줄은 (off), 하위 메뉴는 > 뒤에 안의 줄
    fn shown(lines: &[Entry]) -> Vec<String> {
        lines
            .iter()
            .map(|e| match e {
                Entry::Item(id, l) => {
                    let mark = if l.disabled { "(off) " } else if l.checked { "[v] " } else { "" };
                    format!("{mark}{} {}({})", id - shell::MENU_CUSTOM, l.label, l.key.unwrap_or(' '))
                }
                Entry::Sub(l, items) => format!("{} > {}", l.label, shown(items).join(" | ")),
                Entry::Sep => "-".into(),
            })
            .collect()
    }

    /// 사카두 줄이 없으면 잘라내기·복사 | 삭제 | 속성 | 탐색기 메뉴 불러오기. 줄 글과 고르는 글자는 탐색기 메뉴와 같다
    #[test]
    fn many_menu_has_the_everyday_lines_and_the_way_to_the_shell_menu() {
        let lines = many_lines(&MenuState::default(), false);
        assert_eq!(shown(&lines), ["64 잘라내기(T)", "65 복사(C)", "-", "66 삭제(D)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(E)"]);
        // 번호가 다른 사카두 줄·정렬 줄과 겹치지 않는다 (run_sakadu_line이 가로채지 않는다)
        for id in [ID_MANY_CUT, ID_MANY_COPY, ID_MANY_DELETE, ID_MANY_PROPERTIES, ID_MANY_SHELL] {
            assert!(!(ID_SORT_KEY..=ID_SORT_DESC).contains(&id) && !(ID_GROUP_KEY..ID_GROUP_KEY + 16).contains(&id) && id < ID_SPACE_ADD);
        }
    }

    /// 압축 파일 안은 읽기만 한다: 잘라내기·삭제가 없다
    #[test]
    fn many_menu_inside_an_archive_only_copies() {
        let lines = many_lines(&MenuState::default(), true);
        assert_eq!(shown(&lines), ["65 복사(C)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(E)"]);
    }

    /// 사카두 줄(Link 폴더에서 보기·맨 위 고정·Link 하위 메뉴)이 탐색기 메뉴와 같은 글로 맨 위에, 구분선 뒤에 늘 쓰는 줄
    #[test]
    fn many_menu_keeps_the_sakadu_lines_on_top() {
        let state = MenuState {
            top: Some(true),
            link_folder: Some("D:\\Link".into()),
            spaces: vec![SpaceLine::Item(ID_SPACE_MARK, "연결할 폴더로 표시(&M)".into(), false), SpaceLine::Sep, SpaceLine::Off(ID_SPACE_ADD, "‘봄’에 더하기".into())],
            ..MenuState::default()
        };
        let lines = shown(&many_lines(&state, false));
        assert_eq!(lines[..4], ["9 Link 폴더에서 보기(V)", "3 맨 위 고정 풀기(U)", "Link > 6 연결할 폴더로 표시(M) | - | (off) 256 ‘봄’에 더하기( )", "-"]);
        assert_eq!(lines[4], "64 잘라내기(T)");
        let state = MenuState { top: Some(false), ..MenuState::default() };
        assert_eq!(shown(&many_lines(&state, false))[..2], ["2 맨 위에 고정(U)", "-"]);
    }

    /// 숨기기(#191)도 탐색기 메뉴와 같은 글로 맨 위 고정 다음에: 모두 숨김이면 '숨김 풀기'. 고르는 글자 I는 다른 줄과 겹치지 않는다
    #[test]
    fn many_menu_offers_hide_and_unhide() {
        let state = MenuState { top: Some(false), hidden: Some(false), ..MenuState::default() };
        let lines = shown(&many_lines(&state, false));
        assert_eq!(lines[..3], ["2 맨 위에 고정(U)", "11 숨기기(I)", "-"]);
        assert_eq!(lines.iter().filter(|l| l.ends_with("(I)")).count(), 1);
        let state = MenuState { hidden: Some(true), ..MenuState::default() };
        assert_eq!(shown(&many_lines(&state, false))[..2], ["12 숨김 풀기(I)", "-"]);
        // 압축 파일 안에서는 hide_state가 None이라 줄이 없다
        assert!(!shown(&many_lines(&MenuState::default(), true)).iter().any(|l| l.contains("숨기")));
    }
}

#[cfg(test)]
mod sort_menu_tests {
    use super::*;

    /// 정렬 기준 줄: 기준 다섯과 방향 둘, 지금 것에만 체크. 기준을 고르면 그 기준의 처음 방향, 지금 기준을 다시 고르면 그대로,
    /// 방향을 고르면 방향만 바뀐다. 다른 줄의 번호는 정렬이 아니다
    #[test]
    fn group_lines_show_and_pick_the_group() {
        use shell::CustomLine;
        let now = Arrange { key: OrderKey::Size, desc: true, group: GroupKey::Modified };
        let lines = group_lines(now);
        let checked: Vec<&str> = lines.iter().filter_map(|l| if let CustomLine::Item(_, label, true) = l { Some(*label) } else { None }).collect();
        assert_eq!(checked, ["수정한 날짜(&M)"]);
        assert!(matches!(lines[0], CustomLine::Item(_, "없음(&X)", false)) && matches!(lines[1], CustomLine::Sep));
        assert_eq!(lines.len(), GroupKey::ALL.len() + 1);
        // 줄 글은 이름에 글자를 붙인 것이고 글자가 겹치지 않는다
        let mut keys: Vec<char> = GroupKey::ALL.iter().map(|k| crate::popup::key_of(group_key_line(*k)).unwrap()).collect();
        assert!(GroupKey::ALL.iter().all(|k| group_key_line(*k).starts_with(k.label())));
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), GroupKey::ALL.len());
        // 고르면 묶음만 바뀐다. 다른 줄은 아니다
        let id = |k: GroupKey| ID_GROUP_KEY + k.to_u8() as u32;
        assert_eq!(picked_group(now, id(GroupKey::Type)), Some(Arrange { group: GroupKey::Type, ..now }));
        assert_eq!(picked_group(now, id(GroupKey::None)), Some(Arrange { group: GroupKey::None, ..now }));
        assert_eq!(picked_group(now, ID_SORT_ASC), None);
        assert_eq!(picked_group(now, ID_GROUP_MENU), None);
        assert_eq!(picked_sort(now, id(GroupKey::Type)), None, "the two submenus do not share ids");
    }

    #[test]
    fn sort_lines_show_and_pick_the_arrangement() {
        use shell::CustomLine;
        let now = Arrange { key: OrderKey::Type, desc: false, ..Default::default() };
        let checked: Vec<&str> = sort_lines(now)
            .iter()
            .filter_map(|l| match l {
                CustomLine::Item(_, label, true) => Some(*label),
                _ => None,
            })
            .collect();
        assert_eq!(checked, ["유형(&T)", "오름차순(&A)"]);
        // 줄 글은 기준 이름에 고르는 글자를 붙인 것이고, 한 메뉴 안에서 글자가 겹치지 않는다
        let mut keys: Vec<char> = Vec::new();
        for l in sort_lines(now) {
            if let CustomLine::Item(_, label, _) = l {
                keys.push(crate::popup::key_of(label).expect(label));
            }
        }
        assert!(OrderKey::ALL.iter().all(|k| sort_key_line(*k).starts_with(k.label())));
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n, "{keys:?}");
        assert_eq!(sort_lines(now).len(), OrderKey::ALL.len() + 3);
        let id = |k: OrderKey| ID_SORT_KEY + k.to_u8() as u32;
        assert_eq!(picked_sort(now, id(OrderKey::Created)), Some(Arrange { key: OrderKey::Created, desc: true, ..Default::default() }));
        assert_eq!(picked_sort(now, id(OrderKey::Name)), Some(Arrange { key: OrderKey::Name, desc: false, ..Default::default() }));
        let down = Arrange { key: OrderKey::Type, desc: true, ..Default::default() };
        assert_eq!(picked_sort(now, ID_SORT_DESC), Some(down));
        assert_eq!(picked_sort(down, id(OrderKey::Type)), Some(down), "picking the current key keeps the direction");
        assert_eq!(picked_sort(down, ID_SORT_ASC), Some(now));
        assert_eq!(picked_sort(now, ID_ADD_FAV), None);
        assert_eq!(picked_sort(now, ID_SORT_MENU), None);
        // 기준·방향을 바꿔도 분류는 그대로
        let grouped = Arrange { group: GroupKey::Size, ..now };
        assert_eq!(picked_sort(grouped, id(OrderKey::Created)).map(|a| a.group), Some(GroupKey::Size));
        assert_eq!(picked_sort(grouped, ID_SORT_DESC).map(|a| a.group), Some(GroupKey::Size));
        // 모든 줄 번호는 고를 수 있는 범위 안이고 서로 다르다
        assert!(OrderKey::ALL.iter().all(|k| id(*k) < ID_SORT_ASC && id(*k) > ID_SORT_MENU));
    }
}

/// 빈 곳 메뉴에서 고른 줄이 새 폴더를 만드는 줄인가 (shell::is_new_folder)
fn is_new_folder_line(p: &shell::Picked) -> bool {
    shell::is_new_folder(&p.verb, &p.label)
}

/// 입력 상자 색. 입력 상자는 App이 다른 메시지를 처리하는 도중에도 다시 그려지며 색을 물으므로
/// App 밖에 두고 창 프로시저에서 바로 답한다
#[derive(Clone, Copy)]
pub(super) struct EditColors {
    pub(super) text: COLORREF,
    pub(super) field: COLORREF,
    pub(super) field_brush: HBRUSH,
    pub(super) pane: COLORREF,
    pub(super) pane_brush: HBRUSH,
    /// 필터 칩 바탕 (옅은 강조 색)
    pub(super) chip: COLORREF,
    pub(super) chip_brush: HBRUSH,
    pub(super) rename: HWND,
    pub(super) preview_host: HWND,
    pub(super) filter: HWND,
    pub(super) cmd: HWND,
}

thread_local! {
    /// 처리한 키에 뒤따르는 WM_CHAR를 삼켜 삑 소리나 제어 문자가 들어가지 않게 한다
    pub(super) static SUPPRESS_CHAR: Cell<bool> = const { Cell::new(false) };
    pub(super) static EDIT_COLORS: Cell<Option<EditColors>> = const { Cell::new(None) };
}

/// WM_CTLCOLOREDIT 응답
pub fn edit_ctl_color(wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let c = EDIT_COLORS.get()?;
    let hdc = HDC(wp.0 as *mut c_void);
    let target = HWND(lp.0 as *mut c_void);
    let (bg, brush) = if target == c.rename || target == c.preview_host || target == c.cmd {
        (c.pane, c.pane_brush)
    } else if target == c.filter {
        (c.chip, c.chip_brush)
    } else {
        (c.field, c.field_brush)
    };
    unsafe {
        SetTextColor(hdc, c.text);
        SetBkColor(hdc, bg);
    }
    Some(LRESULT(brush.0 as isize))
}

pub unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _data: usize) -> LRESULT {
    unsafe {
        match msg {
            WM_GETDLGCODE => return LRESULT(DefSubclassProc(hwnd, msg, wp, lp).0 | DLGC_WANTALLKEYS as isize),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                SUPPRESS_CHAR.set(false);
                let repeat = lp.0 & (1 << 30) != 0;
                let handled = with_app(|app| {
                    app.key_repeat = repeat;
                    app.on_edit_key(id as i32, VIRTUAL_KEY(wp.0 as u16))
                })
                .unwrap_or(false);
                // 글자를 만드는 키(Enter·Esc·Tab·Backspace·Space·Ctrl 조합)를 처리했을 때만 뒤따르는 WM_CHAR를 삼킨다.
                // 미뤄 둔 확인 창(이름·열기)의 메시지 루프가 그 글자를 먼저 꺼내 가므로, 창을 띄우기 전에 정해 둔다
                if handled {
                    let vk = VIRTUAL_KEY(wp.0 as u16);
                    SUPPRESS_CHAR.set(matches!(vk, VK_RETURN | VK_ESCAPE | VK_TAB | VK_BACK | VK_SPACE) || key_down(VK_CONTROL));
                }
                if let Ok(parent) = GetParent(hwnd) {
                    crate::run_deferred(parent);
                }
                if handled {
                    return LRESULT(0);
                }
            }
            // 이름 상자에 붙여넣을 때는 첫 줄에서 쓸 수 없는 문자를 뺀다
            WM_PASTE if id as i32 == ID_RENAME && with_app(|app| matches!(app.edit_mode, EditMode::Rename(_))).unwrap_or(false) => {
                if let Some(text) = shell::clipboard_text(hwnd) {
                    let clean: String = text.lines().next().unwrap_or("").chars().filter(|c| !util::bad_name_char(*c)).collect();
                    replace_sel(hwnd, &clean);
                    return LRESULT(0);
                }
            }
            // 검색 상자에 여러 줄(엑셀 열 등)을 붙여넣으면 줄마다 `|`로 이어 한 번에 찾는다
            WM_PASTE if id as i32 == ID_SEARCH => {
                if let Some(text) = shell::clipboard_text(hwnd).filter(|t| t.trim().contains('\n')) {
                    replace_sel(hwnd, &sakadu::query::lines_to_query(&text));
                    return LRESULT(0);
                }
            }
            WM_CHAR | WM_SYSCHAR => {
                if SUPPRESS_CHAR.replace(false) || wp.0 == 0x7F {
                    return LRESULT(0);
                }
                if msg == WM_CHAR
                    && id as i32 == ID_RENAME
                    && char::from_u32(wp.0 as u32).is_some_and(util::reserved_name_char)
                    && with_app(|app| app.rename_char_blocked()).unwrap_or(false)
                {
                    return LRESULT(0);
                }
                // 보기 메뉴가 열려 있으면 글자가 필터 상자로 들어가지 않게 삼킨다
                if id as i32 == ID_FILTER && with_app(|app| app.view_menu.is_some()).unwrap_or(false) {
                    return LRESULT(0);
                }
                // 키보드가 즐겨찾기에 있으면 글자는 필터 대신 줄 찾기에 쓴다
                if msg == WM_CHAR && id as i32 == ID_FILTER && with_app(|app| app.fav_type_char(wp.0 as u16)).unwrap_or(false) {
                    return LRESULT(0);
                }
            }
            // 필터 상자를 직접 누르면 키보드는 칸으로 돌아온다 (즐겨찾기 조작이 필터 글자·Delete를 가로채지 않게).
            // 앱이 스스로 포커스를 줄 때는 App이 빌려져 있어 여기서 아무것도 하지 않는다
            WM_SETFOCUS if id as i32 == ID_FILTER => {
                with_app(|app| {
                    if app.fav_focus {
                        app.fav_focus = false;
                        app.invalidate();
                    }
                });
            }
            // 검색 상자를 직접 누르면 키보드는 검색 쪽으로
            WM_SETFOCUS if id as i32 == ID_SEARCH => {
                with_app(|app| {
                    if !app.pal_focus {
                        app.pal_focus = true;
                        app.invalidate();
                    }
                });
            }
            WM_KILLFOCUS => {
                let r = DefSubclassProc(hwnd, msg, wp, lp);
                // 검색 상자에서 이 창의 다른 곳으로 키보드가 옮겨 갔다 (wParam이 0이면 다른 앱으로: 돌아오면 검색 상자로)
                if id as i32 == ID_SEARCH && wp.0 != 0 {
                    with_app(|app| {
                        if app.pal_focus {
                            app.pal_focus = false;
                            app.invalidate();
                        }
                    });
                }
                with_app(|app| app.on_edit_blur(id as i32));
                if let Ok(parent) = GetParent(hwnd) {
                    crate::run_deferred(parent);
                    // 훑어보기에 띄운 미리 보기 처리기(Office 등)가 키보드를 가져가면 Space·↑↓가 Sakadu에 닿지 않아
                    // 목록을 누를 때까지 아무 키도 듣지 않는다. 포커스가 다 옮겨진 뒤에 돌려받는다 (여기서 바로 옮기지 않는다)
                    if with_app(|app| app.quick_took_focus(HWND(wp.0 as *mut c_void))).unwrap_or(false) {
                        let _ = PostMessageW(Some(parent), crate::WM_APP_REFOCUS, WPARAM(0), LPARAM(0));
                    }
                }
                return r;
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(verb: &str, label: &str) -> shell::Picked {
        shell::Picked { id: 1, verb: verb.into(), label: label.into() }
    }

    #[test]
    fn new_folder_lines_are_the_windows_verb_or_an_exact_new_folder_label() {
        assert!(is_new_folder_line(&picked("newfolder", "폴더")));
        assert!(is_new_folder_line(&picked("", "새 폴더")));
        assert!(is_new_folder_line(&picked("{0001dead-9bf7-4cfa-8a5c-de8679340002}", "새 폴더")));
        assert!(is_new_folder_line(&picked("", "New folder")));
        assert!(!is_new_folder_line(&picked("", "새 폴더로 압축 풀기")));
        assert!(!is_new_folder_line(&picked(".txt", "텍스트 문서")));
    }
}
