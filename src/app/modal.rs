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
            open_in_back(hwnd, pane, paths.into_iter().map(|p| (p, dir.clone())).collect(), one);
        }
        Deferred::OpenInArchive { pane, path } => {
            if let Err(e) = shell::open_default(hwnd, &path) {
                crate::diag::log(|| format!("open: archive item failed: {e}"));
                with_app(|a| a.flash(pane.min(a.panes.len() - 1), "압축 파일 안의 파일을 열지 못했어요"));
            }
        }
        Deferred::ConfirmRename { tab, path, old, new } => {
            let text = format!("확장자를 바꾸면 파일을 열지 못할 수도 있어요.\n\n‘{old}’ → ‘{new}’\n\n이대로 바꿀까요?");
            let yes = unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(text), w!("이름 바꾸기"), MB_YESNO | MB_ICONWARNING) } == IDYES;
            with_app(|a| if yes { a.start_rename(tab, path, new) } else { a.reopen_rename(tab, &path, &new) });
        }
        Deferred::AskThen { text, then } => {
            let yes = unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(text), w!("링크"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) } == IDYES;
            if yes {
                execute(hwnd, *then);
            }
        }
        Deferred::Delete { paths, permanent } => shell::spawn_file_op(hwnd, FileOp::Delete { paths, permanent }),
        Deferred::ConfirmOpen { pane, paths } => {
            let text = format!("파일 {}개를 한꺼번에 열까요?", paths.len());
            if ask_yes(hwnd, &text) {
                open_in_back(hwnd, pane, paths.into_iter().map(|p| {
                    let dir = util::parent(&p);
                    (p, dir)
                }).collect(), false);
            }
        }
        Deferred::DragOut(paths, copy_only) => {
            let _ = shell::drag_out(hwnd, &paths, copy_only);
        }
        Deferred::Verb { paths, verb: "properties", pane } => open_properties(hwnd, pane, &paths),
        // 복사·잘라내기는 탐색기 메뉴 없이 바로 클립보드에. 셸이 항목마다 디스크를 읽어 잠든 외장 하드에서는 창이 멈췄다:
        // 뒤 스레드에서 올리고 Clipped로 알린다 (#189)
        Deferred::Verb { paths, verb: verb @ ("copy" | "cut"), pane } => {
            with_app(|a| a.clip_jobs += 1);
            let owner = shell::SendHwnd(hwnd);
            shell::spawn_post(hwnd, crate::WM_APP_CLIPPED, false, move || {
                let _ole = shell::OleInit::new();
                let ok = shell::put_files_on_clipboard(owner.get(), &paths, verb == "cut").inspect_err(|e| crate::diag::log(|| format!("clipboard: data object failed: {e}"))).is_ok();
                Some(Clipped { paths, verb, pane, ok })
            });
        }
        Deferred::Verb { paths, verb, pane: _ } => {
            let _ = shell::invoke_verb(hwnd, &paths, verb);
        }
        Deferred::Clipped { paths, verb, pane, ok } => {
            // 안 되면 메뉴의 동사로
            let ok = ok || shell::invoke_verb(hwnd, &paths, verb).is_ok();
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
        Deferred::Menu { pane, paths, dir, pt, shift } => show_menu(hwnd, MenuRequest { pane, paths, dir, pt, shift }),
        Deferred::FavMenu { row, pt } => with_menu(|| fav_ui::show_fav_menu(hwnd, row, pt)),
        Deferred::SideMenu { side, pt } => with_menu(|| sidebar::show_side_menu(hwnd, side, pt)),
        Deferred::PinMenu { index, pt } => with_menu(|| fav_ui::show_pin_menu(hwnd, index, pt)),
        Deferred::RailMenu { index, pt } => with_menu(|| ws_rail::show_rail_menu(hwnd, index, pt)),
        Deferred::TabMenu { pane, tab, pt } => with_menu(|| tabs::show_tab_menu(hwnd, pane, tab, pt)),
        Deferred::WsDropMenu { pt } => with_menu(|| ws_drop::show_drop_menu(hwnd, pt)),
        Deferred::ScopeMenu { pane, paths, pt } => with_menu(|| scopes::show_scope_menu(hwnd, pane, &paths, pt)),
        Deferred::ZoneMenu { pane, folder, pt } => with_menu(|| zones::show_zone_menu(hwnd, pane, folder, pt)),
        Deferred::PreviewSync => preview::sync_handler(),
        Deferred::MakeLink(members) => link_make::make(hwnd, members),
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

/// 파일 열기는 뒤 스레드에서 한다: 바로 가기 풀기, 압축 파일인지 보기, 셸의 열기가 모두 디스크를 읽어
/// 잠든 외장 하드에서는 깨어날 때까지 창이 멈췄다 (#189). 칸이 할 일(폴더로 가기)은 WM_APP_OPENED로 돌려받는다.
/// items: (파일, 작업 폴더)
fn open_in_back(hwnd: HWND, pane: usize, items: Vec<(String, Option<String>)>, enter_archive: bool) {
    let owner = shell::SendHwnd(hwnd);
    shell::spawn_post(hwnd, crate::WM_APP_OPENED, true, move || {
        let steps: Vec<OpenStep> = items.into_iter().filter_map(|(path, dir)| open_one(owner.get(), &path, dir.as_deref(), enter_archive)).collect();
        (!steps.is_empty()).then_some(Opened { pane, steps })
    });
}

/// 뒤 스레드에서 파일을 연 뒤 칸이 할 일 (WM_APP_OPENED)
pub struct Opened {
    pub(super) pane: usize,
    pub(super) steps: Vec<OpenStep>,
}

pub(super) enum OpenStep {
    /// 폴더를 가리키는 바로 가기, 폴더처럼 들어갈 압축 파일: 그 칸에서 간다
    Go(String),
    /// 압축 파일 안의 파일: 화면 줄에서 셸의 '열기'로 (임시 폴더에 풀어 연다)
    InArchive(String),
}

/// 파일 하나 열기 (뒤 스레드). 폴더를 가리키는 바로 가기(.lnk)는 Sakadu 안에서 그 폴더로 간다.
/// enter_archive면 셸이 폴더로 읽는 압축 파일(zip·7z 등)은 같은 탭에서 들어간다 (못 읽는 형식과 압축 파일 안의 압축 파일은 연다)
fn open_one(hwnd: HWND, path: &str, dir: Option<&str>, enter_archive: bool) -> Option<OpenStep> {
    if path.to_lowercase().ends_with(".lnk") {
        if let Some(target) = shell::shortcut_target_dir(path) {
            return Some(OpenStep::Go(target));
        }
    }
    if enter_archive && crate::archive::enterable(path) {
        return Some(OpenStep::Go(path.to_string()));
    }
    if crate::archive::inside(path) {
        return Some(OpenStep::InArchive(path.to_string()));
    }
    shell::open_path(hwnd, path, dir);
    None
}

/// 뒤 스레드에서 복사·잘라내기를 클립보드에 올린 결과 (WM_APP_CLIPPED)
pub struct Clipped {
    paths: Vec<String>,
    verb: &'static str,
    pane: usize,
    ok: bool,
}

impl App {
    pub(super) fn on_clipped(&mut self, m: Clipped) {
        self.clip_jobs = self.clip_jobs.saturating_sub(1);
        self.pending.push(Deferred::Clipped { paths: m.paths, verb: m.verb, pane: m.pane, ok: m.ok });
        // 기다리던 붙여넣기는 알림 뒤에 (실행 순서 그대로)
        if self.clip_jobs == 0
            && let Some((pane, dest)) = self.paste_after_clip.take()
        {
            self.pending.push(Deferred::Paste { pane, dest });
        }
    }

    pub(super) fn on_opened(&mut self, m: Opened) {
        let p = m.pane.min(self.panes.len() - 1);
        for step in m.steps {
            match step {
                OpenStep::Go(target) => self.navigate(p, Location::Dir(target), None),
                OpenStep::InArchive(path) => self.pending.push(Deferred::OpenInArchive { pane: p, path }),
            }
        }
    }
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
    /// Shift를 누른 채 오른쪽 단추로 열었다: 탐색기 메뉴를 바로 띄운다
    shift: bool,
}

/// 멈춤 기록에 적을 이름 (stall.rs)
fn deferred_stage(act: &Deferred) -> &'static str {
    match act {
        Deferred::Open { .. } | Deferred::ConfirmOpen { .. } | Deferred::OpenInArchive { .. } => "파일 열기",
        Deferred::Menu { .. } => "우클릭 메뉴 띄우기",
        Deferred::Verb { .. } => "셸 동작(복사·잘라내기·속성)",
        Deferred::Clipped { .. } => "복사·잘라내기 알림",
        Deferred::Paste { .. } => "붙여넣기 준비(클립보드 읽기)",
        Deferred::DragOut { .. } => "끌어 내보내기",
        Deferred::PreviewSync => "미리 보기 처리기 맞추기",
        Deferred::NetFix { .. } => "네트워크 연결",
        Deferred::ConfirmRename { .. } => "이름 바꾸기 확인",
        _ => "메뉴·설정",
    }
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

/// 메뉴를 만들 때의 칸 상태: 사카두가 넣는 줄의 체크와 글이 여기서 나온다
#[derive(Clone, PartialEq, Default)]
pub(super) struct MenuState {
    /// 고른 것이 폴더 하나다 (칸이 읽은 목록으로 본다: 디스크에 묻지 않는다. 잠든 외장 하드가 깨어나기를 기다리지 않게)
    single_dir: bool,
    /// 고른 것이 파일 하나다 ('연결 프로그램'. 칸이 읽은 목록으로 본다)
    single_file: bool,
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
    /// '함께 볼 폴더' 하위 메뉴 (#168): 고른 것이 모두 한 Link의 파일이고 고를 것이 있을 때만 줄이 있다
    scopes: scopes::ScopeMenu,
    /// 확장자별 메뉴 줄 (#179): 고른 파일 모두에 둔 앱들 (menus::Menus::for_files). 고른 것이 모두 목록의 파일이고 MANY_ITEMS개 이하일 때만
    apps: Vec<sakadu::menus::OpenApp>,
    /// 고른 것이 모두 압축 파일이다 (압축 파일 밖의 파일, MANY_ITEMS개까지): '압축 풀기'를 둔다
    archives: bool,
    /// 파일 하나를 골랐으면 그 확장자에 둔 앱들: '연결 프로그램 › 첫 메뉴에 두기'의 체크
    pinned: Vec<sakadu::menus::OpenApp>,
}

fn menu_state(pane: usize, paths: &[String]) -> MenuState {
    with_app(|a| {
        let targets = a.space_targets(pane, paths);
        let here = a.panes.get(pane).and_then(|p| p.tab().loc.dir());
        let single = a.panes.get(pane).and_then(|p| listed_single(p.tab(), paths));
        let files = match paths.len() {
            1 => single == Some(false),
            n => n <= MANY_ITEMS && a.panes.get(pane).is_some_and(|p| selected_files(p.tab(), paths)),
        };
        let ext = (single == Some(false)).then(|| paths.first().and_then(|p| sakadu::menus::ext_of(p))).flatten();
        MenuState {
            single_dir: single == Some(true),
            single_file: single == Some(false),
            sort: a.panes.get(pane).map(|p| p.sort),
            top: a.top_state(pane, paths),
            hidden: a.hide_state(pane, paths),
            spaces: space_lines(&targets, a.can_make_space(pane, paths), &a.space_marks, &a.spaces),
            shared: paths.iter().any(|p| a.in_shared_folder(p)),
            link_folder: zones::link_folder_of(paths, here, |d| a.spaces.part_at(d).is_some()),
            scopes: a.scope_menu(pane, paths),
            apps: if files { menu_apps(&a.menus, paths) } else { Vec::new() },
            archives: files && paths.iter().all(|p| sakadu::archive_path::is_archive_name(p)),
            pinned: ext.map(|e| a.menus.entries().filter(|m| m.ext == e).cloned().collect()).unwrap_or_default(),
        }
    })
    .unwrap_or_default()
}

/// 고른 파일들에 둘 확장자별 줄 (#179). 탐색기의 '연결 프로그램'처럼 실행 파일과 바로 가기 종류에는 두지 않는다
/// (menus.txt를 손으로 고쳐 그런 종류에 적었어도). 종류마다 한 번만 묻는다
fn menu_apps(menus: &sakadu::menus::Menus, paths: &[String]) -> Vec<sakadu::menus::OpenApp> {
    let apps: Vec<sakadu::menus::OpenApp> = menus.for_files(paths).into_iter().cloned().collect();
    if apps.is_empty() {
        return apps;
    }
    let mut seen = std::collections::HashSet::new();
    let kinds_ok = paths.iter().filter(|p| seen.insert(sakadu::menus::ext_of(p))).all(|p| shell::offers_open_with(p));
    if kinds_ok { apps } else { Vec::new() }
}

/// 여럿 고른 것이 모두 칸에서 고른 파일인가 (폴더가 하나라도 있거나 고른 목록에 없으면 false: 검색 결과·사이드바처럼 목록 밖에서 연 메뉴).
/// 고른 줄만 견준다: 큰 폴더에서 경로마다 목록 전체를 훑지 않게
fn selected_files(tab: &sakadu::pane::Tab, paths: &[String]) -> bool {
    use sakadu::pane::tree_key;
    let keys: std::collections::HashSet<String> =
        tab.view.iter().map(|&i| &tab.entries[i as usize]).filter(|e| e.selected && !e.is_dir()).filter_map(|e| tab.path_of(e)).map(|p| tree_key(&p)).collect();
    !paths.is_empty() && paths.iter().all(|p| keys.contains(&tree_key(p)))
}

/// 고른 것이 하나면 그것이 폴더인지, 칸이 읽은 목록으로 본다 (오른쪽 단추로 누른 줄은 커서 줄이다). 하나가 아니거나 목록에 없으면 None
fn listed_single(tab: &sakadu::pane::Tab, paths: &[String]) -> Option<bool> {
    let [path] = paths else { return None };
    let is = |e: &&sakadu::listing::Entry| tab.path_of(e).is_some_and(|p| util::eq_path(&p, path));
    let entry = tab.cursor_entry().filter(|e| is(e)).or_else(|| tab.view_index_of(path).and_then(|i| tab.entry_at(i)));
    entry.map(|e| e.is_dir())
}

/// '공유 공간' 하위 메뉴의 줄 (글을 지닌다: 메뉴를 만들 때 빌려 준다)
#[derive(Clone, PartialEq, Debug)]
pub(super) enum SpaceLine {
    Item(u32, String, bool),
    Off(u32, String),
    Sep,
}

/// 메뉴 글에서 '&'가 밑줄 글자로 읽히지 않게 한다 (공간 이름은 사용자가 지은 것)
pub(super) fn menu_text(s: &str) -> String {
    s.replace('&', "&&")
}

/// '공유 공간' 하위 메뉴의 줄 (#145). targets: 메뉴의 대상 폴더 (고른 폴더들, 고른 것이 없으면 그 칸의 폴더. 비었으면 줄이 없다),
/// siblings: 고른 폴더들로 바로 만들 수 있다 (한 폴더 안의 폴더 둘 이상).
/// 줄: [고른 폴더로 만들기] · 묶을 폴더로 표시(또는 표시 풀기) · [표시한 폴더와 묶어 만들기] | 있는 공간마다 '이름'에 더하기
/// (이미 다 묶였으면 체크, 더할 수 없으면 흐리게)
pub(super) fn space_lines(targets: &[String], siblings: bool, marks: &sakadu::spaces::Marks, spaces: &sakadu::spaces::Spaces) -> Vec<SpaceLine> {
    use sakadu::ui::link_menu::{LinkLine, lines};
    lines(targets, siblings, marks, spaces, SPACE_MENU_MAX)
        .into_iter()
        .map(|line| match line {
            LinkLine::NewFromPicked => SpaceLine::Item(ID_NEW_SPACE, format!("{}(&N)", line.label()), false),
            LinkLine::Mark => SpaceLine::Item(ID_SPACE_MARK, format!("{}(&M)", line.label()), false),
            LinkLine::Unmark => SpaceLine::Item(ID_SPACE_UNMARK, format!("{}(&U)", line.label()), false),
            LinkLine::FromMarks { .. } => SpaceLine::Item(ID_SPACE_FROM_MARKS, format!("{}(&C)", line.label()), false),
            LinkLine::Sep => SpaceLine::Sep,
            LinkLine::Add { k, ref name, joined, can } => {
                let id = ID_SPACE_ADD + k as u32;
                let label = format!("‘{}’에 더하기", menu_text(name));
                if can { SpaceLine::Item(id, label, joined) } else { SpaceLine::Off(id, label) }
            }
        })
        .collect()
}

/// 압축 파일 안을 보는 중인지 (칸의 폴더로, 칸이 없으면 항목 경로로). 압축 파일 자체의 메뉴는 그대로 둔다
fn menu_in_archive(dir: Option<&str>, paths: &[String]) -> bool {
    match (dir, paths.first()) {
        (Some(d), _) => crate::archive::archive_of(d).is_some(),
        (None, Some(p)) => crate::archive::inside(p),
        (None, None) => false,
    }
}

/// 이만큼 넘게 고르면 사카두 항목 메뉴에 늘 쓰는 줄(잘라내기·복사·삭제·속성)만 둔다 (#190).
/// 이만큼 고르는 일은 드물고, 탐색기 메뉴는 고른 항목마다 일해서 이 PC(SSD)에서도 800개에 1초, 2000개에 1~1.6초가 걸렸다
/// (느린 외장 하드에서는 메뉴가 뜨지 않고 계속 기다리는 것처럼 보였다). 탐색기 메뉴는 '탐색기 메뉴 불러오기'를 고를 때 만든다
const MANY_ITEMS: usize = 100;

const LINK_LABEL: &str = "링크(&L)";
const SCOPE_LABEL: &str = "함께 볼 폴더(&W)";

/// 사카두 메뉴의 맨 아래 줄: 탐색기 메뉴(다른 프로그램의 줄까지)를 만들어 그 자리에 띄운다. 고르는 글자는 X:
/// E는 빈 곳 메뉴의 '새로 고침'이다 (탐색기와 같은 글자)
const SHELL_LINE: &str = "탐색기 메뉴 불러오기(&X)";

/// 탐색기 메뉴와 많이 골랐을 때의 메뉴가 같은 명령 번호·글·고르는 글자를 쓴다
impl MenuState {
    fn link_line(&self) -> Option<(u32, &'static str)> {
        self.link_folder.is_some().then_some((ID_SHOW_IN_LINK, "링크 폴더에서 보기(&V)"))
    }

    fn toggle_lines(&self) -> impl Iterator<Item = (u32, &'static str)> {
        [
            self.top.map(|on| if on { (ID_TOP_OFF, "맨 위 고정 풀기(&U)") } else { (ID_TOP_ON, "맨 위에 고정(&U)") }),
            self.hidden.map(|on| if on { (ID_HIDE_OFF, "숨김 풀기(&I)") } else { (ID_HIDE_ON, "숨기기(&I)") }),
        ].into_iter().flatten()
    }
}

/// 사카두가 띄우는 항목 메뉴의 대상 (#179, #188)
struct ItemMenu {
    /// 고른 항목 수
    count: usize,
    /// 고른 것이 폴더 하나 (MenuState::single_dir)
    single_dir: bool,
    /// 압축 파일 안: 읽기만 한다
    in_archive: bool,
    /// 클립보드에 붙여 넣을 파일이 있다 (고른 폴더에 붙여넣기)
    can_paste: bool,
    /// '연결 프로그램' 하위 메뉴를 둔다 (파일 하나, 압축 파일 밖). 안의 줄은 열 때 채운다 (open_with_lines)
    open_with: bool,
}

/// 탐색기 메뉴를 만들지 않고 사카두 메뉴부터 띄울 수 있는 곳인가 (#179, #188). 아니면 탐색기 메뉴를 바로 띄운다:
/// 내 PC, 드라이브·공유 폴더 자체 (꺼내기·네트워크 드라이브 연결 같은 줄은 탐색기만 한다), 공유 폴더 목록(\\서버)의 빈 곳
fn sakadu_menu_first(dir: Option<&str>, paths: &[String]) -> bool {
    let Some(dir) = dir else { return false };
    if paths.is_empty() {
        return !dir.starts_with("\\\\") || crate::listing::share_root(dir).is_some();
    }
    !paths.iter().any(|p| sakadu::spaces::is_root(p))
}

/// 사카두 메뉴의 'Link' 하위 메뉴 줄 (#145)
fn space_entries(spaces: &[SpaceLine]) -> Vec<crate::popup::Entry> {
    spaces
        .iter()
        .map(|l| match l {
            SpaceLine::Item(id, label, on) => crate::popup::Entry::check(*id, label, *on),
            SpaceLine::Off(id, label) => off_entry(*id, label),
            SpaceLine::Sep => crate::popup::Entry::Sep,
        })
        .collect()
}

/// 사카두 메뉴의 하위 메뉴 줄 (정렬 기준·분류 방법: 탐색기 메뉴에 넣는 줄과 같다)
fn custom_entries(lines: &[shell::CustomLine]) -> Vec<crate::popup::Entry> {
    lines
        .iter()
        .map(|l| match l {
            shell::CustomLine::Item(id, label, on) => crate::popup::Entry::check(*id, label, *on),
            shell::CustomLine::Off(id, label) => off_entry(*id, label),
            shell::CustomLine::Sep => crate::popup::Entry::Sep,
        })
        .collect()
}

/// 흐린 줄 (고를 수 없다)
fn off_entry(id: u32, label: &str) -> crate::popup::Entry {
    let mut e = crate::popup::Entry::item(id, label);
    if let crate::popup::Entry::Item(_, line) = &mut e {
        line.disabled = true;
    }
    e
}

/// 사카두가 띄우는 빈 곳 메뉴의 줄 (#179, #188): 이 폴더를 고정·Global·Link | 정렬 기준·분류 방법·새로 고침 |
/// 새 폴더·붙여넣기·경로 복사 | 속성 | 탐색기 메뉴 불러오기. 압축 파일 안은 읽기만 하므로 고정·새 폴더·붙여넣기를 뺀다.
/// 사카두 줄의 글은 탐색기 메뉴(build_menu)에 넣는 것과 같다. 새로 만들기(텍스트 문서 등)는 탐색기 메뉴에 있다
fn folder_lines(state: &MenuState, in_archive: bool, can_paste: bool) -> Vec<crate::popup::Entry> {
    use crate::popup::Entry;
    let mut out = Vec::new();
    if !in_archive {
        out.push(Entry::item(ID_PIN_HERE, "이 폴더를 이 공간에 고정(&P)"));
    }
    out.push(Entry::item(ID_ADD_FAV, "이 폴더를 즐겨찾기에 추가(&F)"));
    if !state.spaces.is_empty() {
        out.push(Entry::sub(LINK_LABEL, space_entries(&state.spaces)));
    }
    out.push(Entry::Sep);
    if let Some(sort) = state.sort {
        out.push(Entry::sub("정렬 기준(&S)", custom_entries(&sort_lines(sort))));
        out.push(Entry::sub("분류 방법(&G)", custom_entries(&group_lines(sort))));
    }
    out.push(Entry::item(ID_ITEM_REFRESH, "새로 고침(&E)"));
    out.push(Entry::Sep);
    if !in_archive {
        out.push(Entry::item(ID_ITEM_NEW_FOLDER, "새 폴더(&W)"));
        out.push(if can_paste { Entry::item(ID_ITEM_PASTE, "붙여넣기(&P)") } else { off_entry(ID_ITEM_PASTE, "붙여넣기(&P)") });
    } else {
        out.push(Entry::item(ID_ITEM_UNZIP, "이 압축 파일 풀기(&Z)"));
    }
    out.push(Entry::item(ID_ITEM_COPY_PATH, "경로 복사(&A)"));
    out.push(Entry::Sep);
    out.push(Entry::item(ID_ITEM_PROPERTIES, "속성(&R)"));
    out.push(Entry::Sep);
    out.push(Entry::item(ID_ITEM_SHELL, SHELL_LINE));
    out
}

/// 사카두 빈 곳 메뉴를 띄우고 고른 줄을 한다 (#179, #188). 줄마다 단축키·단추와 같은 길이다: 새로 고침 F5, 새 폴더 Ctrl+Shift+N,
/// 경로 줄의 경로 복사. 모두 메뉴를 연 자리의 폴더에: 빈 곳이면 이 폴더, Link 구역이면 그 폴더 (탐색기의 빈 곳 메뉴와 같다).
/// '탐색기 메뉴 불러오기'를 골랐으면 true: 부르는 쪽이 탐색기 메뉴를 만들어 띄운다
fn show_folder_menu(hwnd: HWND, req: &MenuRequest, state: &MenuState, dir: &str) -> bool {
    let t = std::time::Instant::now();
    let in_archive = menu_in_archive(Some(dir), &[]);
    let lines = folder_lines(state, in_archive, !in_archive && shell::clipboard_has_files());
    crate::diag::log(|| format!("menu: Sakadu folder menu in {:?} (no shell menu)", t.elapsed()));
    let id = crate::popup::show(hwnd, req.pt, &lines, false);
    let pane = req.pane;
    match id {
        0 => {}
        ID_ITEM_SHELL => return true,
        ID_ITEM_REFRESH => {
            with_app(|a| {
                a.refresh(pane);
                a.invalidate();
            });
        }
        ID_ITEM_NEW_FOLDER => {
            with_app(|a| a.new_folder_in(pane, dir.to_string()));
        }
        ID_ITEM_PASTE => execute(hwnd, Deferred::Paste { pane, dest: dir.to_string() }),
        ID_ITEM_UNZIP => {
            with_app(|a| a.unzip(pane, crate::archive::archive_of(dir).into_iter().collect()));
        }
        ID_ITEM_COPY_PATH => {
            with_app(|a| a.copy_dir_path(pane, dir));
        }
        ID_ITEM_PROPERTIES => open_properties(hwnd, pane, &[dir.to_string()]),
        _ => {
            run_sakadu_line(hwnd, pane, &[], Some(dir.to_string()), state, req.pt, id);
        }
    }
    false
}

/// 사카두가 띄우는 항목 메뉴의 줄 (#179, #188. 많이 골랐을 때의 메뉴 #190도 이것이다). 탐색기 메뉴 없이 만들어 바로 뜬다:
/// 사카두 줄(Link 폴더에서 보기·새 탭에서 열기·고정·Global·맨 위 고정·숨기기·Link) | 열기·확장자별 줄(#179)·연결 프로그램 | 잘라내기·복사·붙여넣기·경로 복사 |
/// 삭제·이름 바꾸기 | 속성 | 탐색기 메뉴 불러오기. 줄 글과 고르는 글자는 탐색기 메뉴(build_menu)와 같다.
/// 압축 파일 안은 읽기만 하므로 잘라내기·붙여넣기·삭제·이름 바꾸기와 확장자별 줄을 뺀다 (build_menu가 탐색기 메뉴에서 빼는 줄과 같다).
/// 많이 골랐으면(MANY_ITEMS) 열기·붙여넣기·경로 복사·이름 바꾸기 없이 늘 쓰는 줄만.
/// 확장자별 줄의 글은 사용자의 앱 이름이라 고르는 글자를 붙이지 않는다 (&는 글자 그대로)
fn item_lines(state: &MenuState, m: &ItemMenu) -> Vec<crate::popup::Entry> {
    use crate::popup::Entry;
    let few = m.count <= MANY_ITEMS;
    let mut out = Vec::new();
    if let Some((id, label)) = state.link_line() {
        out.push(Entry::item(id, label));
    }
    if !state.scopes.is_empty() {
        out.push(Entry::sub(SCOPE_LABEL, state.scopes.entries()));
    }
    if m.count == 1 {
        if m.single_dir {
            out.push(Entry::item(ID_OPEN_TAB, "새 탭에서 열기(&B)"));
            if !m.in_archive {
                out.push(Entry::item(ID_PIN_HERE, "이 공간에 고정(&P)"));
            }
        }
        out.push(Entry::item(ID_ADD_FAV, "즐겨찾기에 추가(&F)"));
    }
    out.extend(state.toggle_lines().map(|(id, label)| Entry::item(id, label)));
    if !state.spaces.is_empty() {
        out.push(Entry::sub(LINK_LABEL, space_entries(&state.spaces)));
    }
    if !out.is_empty() {
        out.push(Entry::Sep);
    }
    if few {
        out.push(Entry::item(ID_ITEM_OPEN, "열기(&O)"));
        if !m.in_archive {
            for (k, app) in state.apps.iter().enumerate().take(sakadu::menus::MAX) {
                out.push(Entry::item(ID_ITEM_MENU_APP + k as u32, &menu_text(&app.label())));
            }
        }
        if m.open_with {
            out.push(Entry::sub("연결 프로그램(&H)", Vec::new()));
        }
        out.push(Entry::Sep);
    }
    if !m.in_archive {
        out.push(Entry::item(ID_ITEM_CUT, "잘라내기(&T)"));
    }
    out.push(Entry::item(ID_ITEM_COPY, "복사(&C)"));
    if few && m.single_dir && !m.in_archive {
        out.push(if m.can_paste { Entry::item(ID_ITEM_PASTE, "붙여넣기(&P)") } else { off_entry(ID_ITEM_PASTE, "붙여넣기(&P)") });
    }
    if few {
        out.push(Entry::item(ID_ITEM_COPY_PATH, "경로 복사(&A)"));
    }
    out.push(Entry::Sep);
    if !m.in_archive {
        if state.archives {
            out.push(Entry::item(ID_ITEM_UNZIP, "압축 풀기(&E)"));
        }
        out.push(Entry::item(ID_ITEM_ZIP, "압축하기(&Z)"));
        out.push(Entry::Sep);
        out.push(Entry::item(ID_ITEM_DELETE, "삭제(&D)"));
        if m.count == 1 {
            out.push(Entry::item(ID_ITEM_RENAME, "이름 바꾸기(&M)"));
        }
        out.push(Entry::Sep);
    }
    out.push(Entry::item(ID_ITEM_PROPERTIES, "속성(&R)"));
    out.push(Entry::Sep);
    out.push(Entry::item(ID_ITEM_SHELL, SHELL_LINE));
    out
}

/// '연결 프로그램' 하위 메뉴의 줄 (#179): Windows가 권하는 앱들 | 다른 앱 선택 · '.확장자' 첫 메뉴에 두기 ›(같은 앱들, 둔 것에 체크).
/// apps: (보일 이름, 첫 메뉴에 두기의 줄: 그 확장자의 첫 메뉴에 두었는지. 앞에 같은 앱(찾을 이름·보일 이름)이 있으면 None: 줄을 두지 않는다).
/// ext: 파일의 확장자 (없으면 첫 메뉴에 두기를 두지 않는다). 앱 이름의 &는 글자 그대로 보인다
fn open_with_lines(apps: &[(String, Option<bool>)], ext: Option<&str>) -> Vec<crate::popup::Entry> {
    use crate::popup::Entry;
    let shown = || apps.iter().enumerate().filter(|(_, (n, _))| !n.is_empty());
    let mut out: Vec<Entry> = shown().map(|(k, (n, _))| Entry::item(ID_ITEM_OPEN_WITH_APP + k as u32, &menu_text(n))).collect();
    if !out.is_empty() {
        out.push(Entry::Sep);
    }
    out.push(Entry::item(ID_ITEM_OPEN_WITH_OTHER, "다른 앱 선택(&C)"));
    if let Some(ext) = ext.filter(|_| shown().next().is_some()) {
        let pins = shown().filter_map(|(k, (n, on))| on.map(|on| Entry::check(ID_ITEM_PIN_APP + k as u32, &menu_text(n), on))).collect();
        out.push(Entry::sub(&format!("‘.{}’ 첫 메뉴에 두기(&M)", menu_text(ext)), pins));
    }
    out
}

/// 사카두 항목 메뉴를 띄우고 고른 줄을 한다 (#179, #188, #190). 줄마다 단축키와 같은 길이다: 열기 Enter, 잘라내기·복사 Ctrl+X·Ctrl+C,
/// 경로 복사 Ctrl+Shift+C, 삭제 Delete, 이름 바꾸기 F2, 속성 Alt+Enter (공유 파일을 묻는 것, 압축 파일 안을 막는 것까지).
/// '탐색기 메뉴 불러오기'를 골랐으면 true: 부르는 쪽이 탐색기 메뉴를 만들어 띄운다
fn show_item_menu(hwnd: HWND, req: &MenuRequest, state: &MenuState) -> bool {
    let t = std::time::Instant::now();
    let in_archive = menu_in_archive(req.dir.as_deref(), &req.paths);
    let m = ItemMenu {
        count: req.paths.len(),
        single_dir: state.single_dir,
        in_archive,
        can_paste: state.single_dir && shell::clipboard_has_files(),
        open_with: state.single_file && !in_archive && shell::offers_open_with(&req.paths[0]),
    };
    let mut lines = item_lines(state, &m);
    crate::diag::log(|| format!("menu: Sakadu menu for {} items in {:?} (no shell menu)", req.paths.len(), t.elapsed()));
    // '연결 프로그램'의 앱 목록은 메뉴를 띄우며 뒷줄에서 읽고, 그 하위 메뉴(그것 하나만 비어 있다)를 열 때 받는다
    let mut soon = m.open_with.then(|| shell::OpenWithList::start(&req.paths[0]));
    let mut apps: Vec<shell::OpenWithApp> = Vec::new();
    let id = {
        let mut fill = |_: &[usize], _: u32| {
            let t = std::time::Instant::now();
            apps = soon.take().map(shell::OpenWithList::wait).unwrap_or_default();
            let lines: Vec<(String, Option<bool>)> = apps
                .iter()
                .enumerate()
                .map(|(k, a)| {
                    let repeat = apps[..k].iter().any(|b| b.id().to_lowercase() == a.id().to_lowercase() && b.name == a.name);
                    (a.name.clone(), (!repeat).then(|| state.pinned.iter().any(|m| m.is(a.id(), &a.name))))
                })
                .collect();
            crate::diag::log(|| format!("menu: open with lists {} apps, waited {:?}", lines.len(), t.elapsed()));
            Some((open_with_lines(&lines, sakadu::menus::ext_of(&req.paths[0]).as_deref()), Vec::new()))
        };
        crate::popup::show_filling(hwnd, req.pt, &mut lines, false, &mut Vec::new(), &mut fill)
    };
    let pane = req.pane;
    match id {
        0 => {}
        ID_ITEM_SHELL => return true,
        _ if (ID_ITEM_OPEN_WITH_APP..ID_ITEM_OPEN_WITH_APP + shell::OPEN_WITH_MAX as u32).contains(&id) => {
            let k = (id - ID_ITEM_OPEN_WITH_APP) as usize;
            let r = apps.get(k).map(|app| shell::open_with_app(hwnd, &req.paths[0], app));
            crate::diag::log(|| format!("menu: open with app {k} -> {r:?}"));
            if !matches!(r, Some(Ok(()))) {
                with_app(|a| a.flash(pane.min(a.panes.len() - 1), "그 앱으로 열지 못했어요"));
            }
        }
        // 첫 메뉴에 두기 (#179): 두었으면 빼고, 아니면 둔다
        _ if (ID_ITEM_PIN_APP..ID_ITEM_PIN_APP + shell::OPEN_WITH_MAX as u32).contains(&id) => {
            if let (Some(app), Some(ext)) = (apps.get((id - ID_ITEM_PIN_APP) as usize), sakadu::menus::ext_of(&req.paths[0])) {
                with_app(|a| a.toggle_menu_app(pane, &ext, &app.name, app.id()));
            }
        }
        // 확장자별 줄 (#179): 고른 파일 모두를 그 앱으로. 많으면 열기(Enter)처럼 먼저 묻는다
        _ if (ID_ITEM_MENU_APP..ID_ITEM_MENU_APP + sakadu::menus::MAX as u32).contains(&id) => {
            if let Some(app) = state.apps.get((id - ID_ITEM_MENU_APP) as usize) {
                open_with_menu_app(hwnd, pane, &req.paths, app);
            }
        }
        // 고르다 그만두면 Windows가 '취소'를 돌려준다: 알리지 않는다
        ID_ITEM_OPEN_WITH_OTHER => {
            let r = shell::open_with_dialog(hwnd, &req.paths[0]);
            crate::diag::log(|| format!("menu: choose another app -> {r:?}"));
        }
        ID_ITEM_OPEN => {
            with_app(|a| a.open_items(pane, false));
        }
        ID_ITEM_CUT | ID_ITEM_COPY => {
            with_app(|a| a.copy(pane, id == ID_ITEM_CUT));
        }
        // 고른 폴더 안으로 (탐색기 메뉴의 '붙여넣기'와 같다)
        ID_ITEM_PASTE => {
            if let Some(dest) = req.paths.first().cloned() {
                execute(hwnd, Deferred::Paste { pane, dest });
            }
        }
        ID_ITEM_COPY_PATH => {
            with_app(|a| a.copy_paths(pane));
        }
        ID_ITEM_ZIP => {
            with_app(|a| a.zip(pane, req.paths.clone()));
        }
        ID_ITEM_UNZIP => {
            with_app(|a| a.unzip(pane, req.paths.clone()));
        }
        ID_ITEM_DELETE => {
            with_app(|a| a.delete(pane, key_down(VK_SHIFT)));
        }
        ID_ITEM_RENAME => {
            with_app(|a| a.begin_rename(pane));
        }
        ID_ITEM_PROPERTIES => {
            with_app(|a| a.properties(pane));
        }
        _ => {
            run_sakadu_line(hwnd, pane, &req.paths, req.dir.clone(), state, req.pt, id);
        }
    }
    false
}

/// 확장자별 줄의 앱으로 파일들을 연다 (#179). OPEN_ASK_OVER개를 넘으면 먼저 묻는다. 앱을 찾지 못했거나 열지 못하면 알린다
fn open_with_menu_app(hwnd: HWND, pane: usize, paths: &[String], app: &sakadu::menus::OpenApp) {
    if paths.len() > OPEN_ASK_OVER && !ask_yes(hwnd, &format!("파일 {}개를 한꺼번에 열까요?", paths.len())) {
        return;
    }
    let r = shell::open_with_id(hwnd, paths, &app.id, &app.name);
    crate::diag::log(|| format!("menu: open {} files with menu app .{} -> {r:?}", paths.len(), app.ext));
    let note = match r {
        Ok(true) => return,
        Ok(false) => format!("‘{}’ 앱을 찾지 못했어요 · 설정에서 뺄 수 있어요", app.name),
        Err(_) => "그 앱으로 열지 못했어요".to_string(),
    };
    with_app(|a| a.flash(pane.min(a.panes.len() - 1), note));
}

impl App {
    /// 확장자별 메뉴 줄에 앱을 두거나 뺀다 (#179, '연결 프로그램 › 첫 메뉴에 두기'). 바로 저장하고 알린다
    pub(super) fn toggle_menu_app(&mut self, p: usize, ext: &str, name: &str, id: &str) {
        let p = p.min(self.panes.len() - 1);
        let label = sakadu::menus::OpenApp { ext: ext.to_string(), name: name.to_string(), id: id.to_string() }.label();
        let note = match self.menus.toggle(ext, name, id) {
            Err(sakadu::menus::Refused::Full) => sakadu::menus::full_note(),
            Err(sakadu::menus::Refused::Unknown) => "그 앱은 메뉴에 둘 수 없어요".to_string(),
            Ok(on) => match self.menus.save() {
                Err(e) => format!("우클릭 메뉴를 저장하지 못했어요: {}", sakadu::errtext::io(&e)),
                Ok(()) if on => format!("첫 메뉴에 ‘{label}’를 두었어요"),
                Ok(()) => format!("첫 메뉴에서 ‘{label}’를 뺐어요"),
            },
        };
        self.flash(p, note);
    }
}

pub(super) fn build_menu(hwnd: HWND, paths: &[String], dir: Option<&str>, extended: bool, state: &MenuState) -> Option<(shell::ShellMenu, bool)> {
    use shell::Custom;
    let t = std::time::Instant::now();
    let cm = if paths.is_empty() { shell::background_menu(hwnd, dir?) } else { shell::ui_object(hwnd, paths) }.ok()?;
    let object = t.elapsed();
    let in_archive = menu_in_archive(dir, paths);
    let single_dir = paths.len() == 1 && if in_archive { crate::archive::is_folder(&paths[0]) == Some(true) } else { shell::is_dir(&paths[0]) };
    let mut custom = Vec::new();
    if let Some((id, label)) = state.link_line() {
        custom.push(Custom::Item(id, label));
    }
    let scopes = state.scopes.labels();
    if !scopes.is_empty() {
        let lines = scopes.iter().map(|(id, label, on)| shell::CustomLine::Item(*id, label.as_str(), *on)).collect();
        custom.push(Custom::Sub(ID_SCOPE_MENU, SCOPE_LABEL, lines));
    }
    // 폴더 하나, 빈 곳이면 지금 폴더 (#181). 압축 파일 안은 고정하지 않는다
    if paths.len() == 1 {
        if single_dir {
            custom.push(Custom::Item(ID_OPEN_TAB, "새 탭에서 열기(&B)"));
            if !in_archive {
                custom.push(Custom::Item(ID_PIN_HERE, "이 공간에 고정(&P)"));
            }
        }
        custom.push(Custom::Item(ID_ADD_FAV, "즐겨찾기에 추가(&F)"));
    } else if paths.is_empty() {
        if !in_archive {
            custom.push(Custom::Item(ID_PIN_HERE, "이 폴더를 이 공간에 고정(&P)"));
        }
        custom.push(Custom::Item(ID_ADD_FAV, "이 폴더를 즐겨찾기에 추가(&F)"));
        if let Some(sort) = state.sort {
            custom.push(Custom::Sub(ID_SORT_MENU, "정렬 기준(&S)", sort_lines(sort)));
            custom.push(Custom::Sub(ID_GROUP_MENU, "분류 방법(&G)", group_lines(sort)));
        }
    }
    custom.extend(state.toggle_lines().map(|(id, label)| Custom::Item(id, label)));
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
        custom.push(Custom::Sub(ID_SPACE_MENU, LINK_LABEL, lines));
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

/// 사카두가 메뉴에 넣은 줄(새 탭에서 열기, 고정, Global, Link, 맨 위 고정, 숨기기, 정렬·분류)을 한다. 그런 줄이 아니면 false.
/// 탐색기 메뉴와 사카두 항목 메뉴(item_lines)가 함께 쓴다
fn run_sakadu_line(hwnd: HWND, pane: usize, paths: &[String], dir: Option<String>, state: &MenuState, pt: POINT, id: u32) -> bool {
    if state.scopes.run(hwnd, pane, paths, pt, id) {
        return true;
    }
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
            link_make::link_now(hwnd, pane, paths, false);
        }
        ID_SPACE_MARK | ID_SPACE_UNMARK => {
            with_app(|a| a.mark_for_space(pane, paths, id == ID_SPACE_MARK));
        }
        ID_SPACE_FROM_MARKS => {
            // 표시한 폴더들 + 이 메뉴의 대상
            link_make::link_now(hwnd, pane, paths, true);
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
    let state = menu_state(req.pane, &req.paths);
    // 사카두 메뉴부터 (#179, #188): 탐색기 메뉴(다른 프로그램의 셸 확장들)를 만들지 않아 바로 뜬다. '탐색기 메뉴 불러오기'를 골랐을 때만
    // 아래에서 탐색기 메뉴를 만든다. Shift를 누른 채 열었거나 사카두 메뉴가 없는 곳(sakadu_menu_first)이면 탐색기 메뉴를 바로
    if !req.shift && sakadu_menu_first(req.dir.as_deref(), &req.paths) {
        let more = match req.dir.as_deref() {
            Some(dir) if req.paths.is_empty() => show_folder_menu(hwnd, &req, &state, dir),
            _ => show_item_menu(hwnd, &req, &state),
        };
        if !more {
            return;
        }
    }
    let extended = key_down(VK_SHIFT);
    let Some((mut menu, single_dir)) = build_menu(hwnd, &req.paths, req.dir.as_deref(), extended, &state) else { return };
    let MenuRequest { pane, paths, dir, pt, .. } = req;
    let Some(picked) = menu.track(hwnd, pt) else { return };
    if run_sakadu_line(hwnd, pane, &paths, dir.clone(), &state, pt, picked.id) {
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
            with_app(|a| match dir {
                Some(dir) => a.new_folder_in(pane, dir),
                None => a.new_folder(pane),
            });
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
        assert_eq!(labels(&space_lines(&dirs(&["D:\\a", "D:\\b"]), true, &marks, &spaces))[0], "고른 폴더 연결하기(&N)");
        // 하나를 표시한 뒤: 그 폴더에서는 풀기만, 다른 폴더에서는 묶어 만들기
        marks.mark("D:\\a", &spaces).unwrap();
        assert_eq!(labels(&space_lines(&dirs(&["d:\\A\\"]), false, &marks, &spaces)), ["연결할 폴더 표시 풀기(&U)"]);
        assert_eq!(labels(&space_lines(&dirs(&["E:\\먼 곳"]), false, &marks, &spaces)), ["연결할 폴더로 표시(&M)", "표시한 폴더 1개와 연결하기(&C)"]);
        marks.mark("E:\\먼 곳", &spaces).unwrap();
        assert_eq!(labels(&space_lines(&dirs(&["E:\\먼 곳"]), false, &marks, &spaces)), ["연결할 폴더 표시 풀기(&U)", "표시한 폴더 2개 연결하기(&C)"]);
        // 있는 공간: 이미 묶였으면 체크, 공유 폴더 자체에서는 흐리게, 이름의 &는 글자 그대로
        let plan = spaces.plan_new(&dirs(&["D:\\업무\\a", "D:\\업무\\b"]), "봄 & 여름", "D:\\업무", |_| false).unwrap();
        spaces.add(plan, None);
        let marks = Marks::default();
        assert_eq!(labels(&space_lines(&dirs(&["D:\\업무\\a"]), false, &marks, &spaces)), ["연결할 폴더로 표시(&M)", "-", "[v] ‘봄 && 여름’에 더하기"]);
        assert_eq!(labels(&space_lines(&dirs(&["E:\\x"]), false, &marks, &spaces))[2], "‘봄 && 여름’에 더하기");
        assert_eq!(labels(&space_lines(&dirs(&["D:\\업무\\링크 - 봄 & 여름"]), false, &marks, &spaces))[2], "(off) ‘봄 && 여름’에 더하기");
        // 번호: 더하기 줄은 공간 번호를 지닌다
        assert!(matches!(space_lines(&dirs(&["E:\\x"]), false, &marks, &spaces)[2], SpaceLine::Item(id, _, false) if id == ID_SPACE_ADD));
    }
}

#[cfg(test)]
mod item_menu_tests {
    use super::*;
    use crate::popup::Entry;

    /// 많이 골랐을 때(#190)의 줄
    fn many_lines(state: &MenuState, in_archive: bool) -> Vec<Entry> {
        item_lines(state, &ItemMenu { count: MANY_ITEMS + 1, single_dir: false, in_archive, can_paste: true, open_with: false })
    }

    /// 사카두 항목 메뉴의 줄: count개, 폴더 하나인지, 압축 파일 안인지, 붙여 넣을 파일이 있는지.
    /// '연결 프로그램'은 show_item_menu와 같이 파일 하나이고 압축 파일 밖일 때
    fn few_lines(state: &MenuState, count: usize, single_dir: bool, in_archive: bool, can_paste: bool) -> Vec<String> {
        let open_with = count == 1 && !single_dir && !in_archive;
        shown(&item_lines(state, &ItemMenu { count, single_dir, in_archive, can_paste, open_with }))
    }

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
        assert_eq!(shown(&lines), ["64 잘라내기(T)", "65 복사(C)", "-", "76 압축하기(Z)", "-", "66 삭제(D)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(X)"]);
        // 번호가 다른 사카두 줄·정렬 줄과 겹치지 않는다 (run_sakadu_line이 가로채지 않는다)
        let ids = [
            ID_ITEM_CUT,
            ID_ITEM_COPY,
            ID_ITEM_DELETE,
            ID_ITEM_PROPERTIES,
            ID_ITEM_SHELL,
            ID_ITEM_OPEN,
            ID_ITEM_PASTE,
            ID_ITEM_COPY_PATH,
            ID_ITEM_RENAME,
            ID_ITEM_REFRESH,
            ID_ITEM_NEW_FOLDER,
            ID_ITEM_OPEN_WITH_OTHER,
            ID_ITEM_OPEN_WITH_APP,
            ID_ITEM_PIN_APP,
            ID_ITEM_ZIP,
            ID_ITEM_UNZIP,
        ];
        for id in ids {
            assert!(!(ID_SORT_KEY..=ID_SORT_DESC).contains(&id) && !(ID_GROUP_KEY..ID_GROUP_KEY + 16).contains(&id) && id < ID_SPACE_ADD);
            assert!(![ID_OPEN_TAB, ID_ADD_FAV, ID_TOP_ON, ID_TOP_OFF, ID_SHOW_IN_LINK, ID_PIN_HERE, ID_HIDE_ON, ID_HIDE_OFF].contains(&id));
        }
        let mut sorted = ids.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
    }

    /// 파일 하나: 사카두 줄 | 열기·연결 프로그램 | 잘라내기·복사·경로 복사 | 삭제·이름 바꾸기 | 속성 | 탐색기 메뉴 불러오기 (#179, #188).
    /// 줄 글과 고르는 글자는 탐색기 메뉴와 같다. '연결 프로그램'은 열 때 채운다 (비어 있다)
    #[test]
    fn item_menu_for_one_file() {
        let lines = few_lines(&MenuState::default(), 1, false, false, true);
        assert_eq!(
            lines,
            [
                "1 즐겨찾기에 추가(F)",
                "-",
                "69 열기(O)",
                "연결 프로그램 > ",
                "-",
                "64 잘라내기(T)",
                "65 복사(C)",
                "71 경로 복사(A)",
                "-",
                "76 압축하기(Z)",
                "-",
                "66 삭제(D)",
                "72 이름 바꾸기(M)",
                "-",
                "67 속성(R)",
                "-",
                "68 탐색기 메뉴 불러오기(X)"
            ]
        );
        let line = item_lines(&MenuState::default(), &ItemMenu { count: 1, single_dir: false, in_archive: false, can_paste: true, open_with: true });
        assert!(matches!(&line[3], Entry::Sub(l, items) if l.key == Some('H') && items.is_empty()));
    }

    /// '연결 프로그램' 안: 앱들 | 다른 앱 선택 · '.확장자' 첫 메뉴에 두기 ›(같은 앱들, 둔 것에 체크, 겹친 앱은 한 번, #179).
    /// 이름이 없는 앱은 빼되 번호는 목록 차례 그대로, 이름의 &는 글자 그대로. 확장자가 없거나 앱이 없으면 첫 메뉴에 두기도 없다
    #[test]
    fn open_with_lines_list_the_apps_then_the_chooser() {
        let apps = [("사진".to_string(), Some(false)), (String::new(), Some(false)), ("R&D 뷰어".to_string(), Some(true)), ("사진".to_string(), None)];
        assert_eq!(
            shown(&open_with_lines(&apps, Some("jpg"))),
            ["128 사진( )", "130 R&D 뷰어( )", "131 사진( )", "-", "75 다른 앱 선택(C)", "‘.jpg’ 첫 메뉴에 두기 > 160 사진( ) | [v] 162 R&D 뷰어( )"],
            "같은 앱이 목록에 두 번 있으면(LibreOffice) 첫 메뉴에 두기에는 한 번"
        );
        assert_eq!(shown(&open_with_lines(&apps, None)), ["128 사진( )", "130 R&D 뷰어( )", "131 사진( )", "-", "75 다른 앱 선택(C)"]);
        assert_eq!(shown(&open_with_lines(&[], Some("jpg"))), ["75 다른 앱 선택(C)"]);
        assert!(ID_ITEM_OPEN_WITH_APP + shell::OPEN_WITH_MAX as u32 <= ID_ITEM_PIN_APP, "the app lines do not reach the pin lines");
        assert!(ID_ITEM_PIN_APP + shell::OPEN_WITH_MAX as u32 <= ID_SPACE_ADD, "the pin lines do not reach the Link lines");
        assert!(ID_SPACE_ADD + SPACE_MENU_MAX as u32 <= ID_ITEM_MENU_APP, "the Link lines do not reach the menu app lines");
        assert!(ID_ITEM_MENU_APP + sakadu::menus::MAX as u32 <= shell::MENU_CUSTOM + 0xF00, "below the shell menu's own lines");
    }

    fn menu_app(ext: &str, name: &str) -> sakadu::menus::OpenApp {
        sakadu::menus::OpenApp { ext: ext.into(), name: name.into(), id: format!("{name}.exe") }
    }

    /// 여럿 고른 메뉴의 확장자별 줄은 고른 것이 모두 칸에서 고른 파일일 때만 (#179): 폴더가 섞이거나,
    /// 고르지 않은 줄이거나, 목록에 없는 경로(검색 결과·사이드바)가 끼면 두지 않는다. 대소문자는 가리지 않는다
    #[test]
    fn selected_files_needs_every_path_to_be_a_picked_file() {
        use sakadu::listing::{Entry as Item, Kind};
        use sakadu::pane::{Location, Sort, Tab};
        let mut tab = Tab::new(1, Location::Dir("C:\\t".into()));
        let items = [("a.txt", Kind::File), ("b.txt", Kind::File), ("c.txt", Kind::File), ("폴더", Kind::Dir)];
        tab.set_entries(items.iter().map(|(n, k)| Item::from_str(n, *k)).collect(), Sort::default(), false);
        for e in tab.entries.iter_mut() {
            e.selected = e.name_string() != "c.txt";
        }
        let paths = |names: &[&str]| names.iter().map(|n| format!("C:\\t\\{n}")).collect::<Vec<_>>();
        assert!(selected_files(&tab, &paths(&["a.txt", "b.txt"])));
        assert!(selected_files(&tab, &paths(&["A.TXT", "b.txt"])), "대소문자");
        assert!(!selected_files(&tab, &paths(&["a.txt", "폴더"])), "폴더가 섞임");
        assert!(!selected_files(&tab, &paths(&["a.txt", "c.txt"])), "고르지 않은 줄");
        assert!(!selected_files(&tab, &[paths(&["a.txt"])[0].clone(), "D:\\딴 곳\\x.txt".into()]), "목록에 없는 경로");
        assert!(!selected_files(&tab, &[]));
    }

    /// 확장자별 줄 (#179): 열기 바로 아래, 연결 프로그램 위. 고르는 글자가 없고 앱 이름의 &는 글자 그대로.
    /// 압축 파일 안과 많이 골랐을 때는 없다
    #[test]
    fn menu_app_lines_sit_below_open() {
        let state = MenuState { apps: vec![menu_app("psd", "Photoshop"), menu_app("psd", "R&D")], ..MenuState::default() };
        let lines = few_lines(&state, 1, false, false, true);
        assert_eq!(lines[2..6], ["69 열기(O)", "512 Photoshop에서 열기( )", "513 R&D에서 열기( )", "연결 프로그램 > "]);
        let lines = few_lines(&state, 3, false, false, true);
        assert_eq!(lines[..4], ["69 열기(O)", "512 Photoshop에서 열기( )", "513 R&D에서 열기( )", "-"]);
        assert!(!few_lines(&state, 1, false, true, false).iter().any(|l| l.contains("에서 열기")), "압축 파일 안");
        assert!(!shown(&many_lines(&state, false)).iter().any(|l| l.contains("에서 열기")), "많이 골랐다");
    }

    /// 폴더 하나: 새 탭에서 열기·이 공간에 고정이 더 있고, 그 폴더 안에 붙여넣기. 붙여 넣을 파일이 없으면 흐리게
    #[test]
    fn item_menu_for_one_folder_pastes_into_it() {
        let lines = few_lines(&MenuState::default(), 1, true, false, true);
        assert_eq!(lines[..4], ["0 새 탭에서 열기(B)", "10 이 공간에 고정(P)", "1 즐겨찾기에 추가(F)", "-"]);
        assert_eq!(lines[6..10], ["64 잘라내기(T)", "65 복사(C)", "70 붙여넣기(P)", "71 경로 복사(A)"]);
        let lines = few_lines(&MenuState::default(), 1, true, false, false);
        assert_eq!(lines[8], "(off) 70 붙여넣기(P)");
    }

    /// 고른 것이 모두 압축 파일이면 '압축하기' 위에 '압축 풀기'
    #[test]
    fn archives_can_be_unpacked_from_the_menu() {
        let state = MenuState { archives: true, ..MenuState::default() };
        for count in [1, 3] {
            let lines = few_lines(&state, count, false, false, true);
            let at = lines.iter().position(|l| l == "77 압축 풀기(E)").unwrap();
            assert_eq!(lines[at - 1..at + 3], ["-", "77 압축 풀기(E)", "76 압축하기(Z)", "-"]);
        }
    }

    /// 압축 파일 안은 읽기만 한다: 잘라내기·붙여넣기·압축하기·삭제·이름 바꾸기·고정이 없다
    #[test]
    fn item_menu_inside_an_archive_only_reads() {
        let lines = few_lines(&MenuState::default(), 1, true, true, true);
        assert_eq!(lines, ["0 새 탭에서 열기(B)", "1 즐겨찾기에 추가(F)", "-", "69 열기(O)", "-", "65 복사(C)", "71 경로 복사(A)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(X)"]);
    }

    /// Link 구역의 파일 (#168): 'Link 폴더에서 보기' 바로 아래에 '함께 볼 폴더' 하위 메뉴
    #[test]
    fn item_menu_for_a_link_file_offers_who_sees_it() {
        let state = MenuState { link_folder: Some("D:\\Link".into()), scopes: scopes::ScopeMenu::sample(), ..MenuState::default() };
        let lines = few_lines(&state, 1, false, false, true);
        assert_eq!(lines[..2], ["9 링크 폴더에서 보기(V)".to_string(), format!("함께 볼 폴더 > [v] {} 모두(A)", ID_SCOPE - shell::MENU_CUSTOM)]);
    }

    /// 여럿: 하나일 때만 쓰는 줄(새 탭에서 열기·고정·Global·이름 바꾸기·붙여넣기)이 없다. 사카두 줄은 그대로 맨 위에
    #[test]
    fn item_menu_for_several_items() {
        let lines = few_lines(&MenuState::default(), 3, false, false, true);
        assert_eq!(lines, ["69 열기(O)", "-", "64 잘라내기(T)", "65 복사(C)", "71 경로 복사(A)", "-", "76 압축하기(Z)", "-", "66 삭제(D)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(X)"]);
        let state = MenuState { top: Some(false), hidden: Some(true), ..MenuState::default() };
        assert_eq!(few_lines(&state, 3, false, false, true)[..4], ["2 맨 위에 고정(U)", "12 숨김 풀기(I)", "-", "69 열기(O)"]);
    }

    /// 한 메뉴 안에서 고르는 글자가 겹치지 않는다. 폴더 하나의 '이 공간에 고정'과 '붙여넣기'만 P를 함께 쓴다 (탐색기 메뉴에서도 그랬다:
    /// 누를 때마다 둘을 오간다)
    #[test]
    fn item_menu_keys_do_not_clash() {
        let state = MenuState { top: Some(false), hidden: Some(false), link_folder: Some("D:\\Link".into()), archives: true, ..MenuState::default() };
        let lines = item_lines(&state, &ItemMenu { count: 1, single_dir: true, in_archive: false, can_paste: true, open_with: false });
        let mut keys: Vec<char> = lines.iter().filter_map(|e| if let Entry::Item(_, l) = e { Some(l.key.expect(&l.label)) } else { None }).collect();
        keys.sort();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n - 1, "only P is shared: {keys:?}");
    }

    /// 탐색기 메뉴를 바로 띄우는 곳: 내 PC, 드라이브·공유 폴더 자체, 공유 폴더 목록(\\서버)의 빈 곳. 그 밖은 사카두 메뉴부터
    #[test]
    fn sakadu_menu_first_for_items_in_a_folder() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(sakadu_menu_first(Some("C:\\work"), &v(&["C:\\work\\a.txt", "C:\\work\\b"])));
        assert!(sakadu_menu_first(Some("C:\\"), &v(&["C:\\Users"])));
        assert!(sakadu_menu_first(Some("\\\\nas\\share"), &v(&["\\\\nas\\share\\a.txt"])));
        assert!(sakadu_menu_first(Some("C:\\a.zip\\in"), &v(&["C:\\a.zip\\in\\b.txt"])));
        assert!(sakadu_menu_first(Some("C:\\work"), &[]), "background");
        assert!(sakadu_menu_first(Some("C:\\"), &[]), "background of a drive");
        assert!(sakadu_menu_first(Some("\\\\nas\\share"), &[]), "background of a share");
        assert!(!sakadu_menu_first(Some("\\\\nas"), &[]), "background of the share list");
        assert!(!sakadu_menu_first(None, &[]), "background of this PC");
        assert!(!sakadu_menu_first(None, &v(&["C:\\"])), "this PC");
        assert!(!sakadu_menu_first(None, &v(&["C:\\Users\\me\\Documents"])), "this PC");
        assert!(!sakadu_menu_first(Some("\\\\nas"), &v(&["\\\\nas\\share"])), "a share");
        assert!(!sakadu_menu_first(Some("C:\\work"), &v(&["C:\\work\\a.txt", "D:\\"])), "a drive among the items");
    }

    /// 빈 곳 메뉴: 이 폴더를 고정·Global | 정렬 기준·분류 방법·새로 고침 | 새 폴더·붙여넣기·경로 복사 | 속성 | 탐색기 메뉴 불러오기.
    /// 정렬 줄은 탐색기 메뉴에 넣는 것과 같다 (지금 것에 체크). 붙여 넣을 파일이 없으면 붙여넣기는 흐리게
    #[test]
    fn folder_menu_lines() {
        let state = MenuState { sort: Some(Arrange { key: OrderKey::Size, ..Default::default() }), ..MenuState::default() };
        let lines = shown(&folder_lines(&state, false, true));
        assert_eq!(lines[..3], ["10 이 폴더를 이 공간에 고정(P)", "1 이 폴더를 즐겨찾기에 추가(F)", "-"]);
        assert!(lines[3].starts_with("정렬 기준 > ") && lines[3].contains("[v] 19 크기(S)") && lines[3].contains("[v] 32 오름차순(A)"), "{}", lines[3]);
        assert!(lines[4].starts_with("분류 방법 > [v] 48 없음(X)"), "{}", lines[4]);
        assert_eq!(lines[5..], ["73 새로 고침(E)", "-", "74 새 폴더(W)", "70 붙여넣기(P)", "71 경로 복사(A)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(X)"]);
        assert_eq!(shown(&folder_lines(&state, false, false))[8], "(off) 70 붙여넣기(P)");
        // 고르는 글자는 '이 폴더를 이 공간에 고정'과 '붙여넣기'만 P를 함께 쓴다 (탐색기 메뉴에서도 그랬다)
        let mut keys: Vec<char> = folder_lines(&state, false, true).iter().filter_map(|e| match e {
            Entry::Item(_, l) | Entry::Sub(l, _) => Some(l.key.expect(&l.label)),
            Entry::Sep => None,
        }).collect();
        keys.sort();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n - 1, "only P is shared: {keys:?}");
    }

    /// 압축 파일 안의 빈 곳: 고정·새 폴더·붙여넣기가 없다. Link 하위 메뉴는 고정 줄 다음에
    #[test]
    fn folder_menu_inside_an_archive_and_with_link_lines() {
        let lines = shown(&folder_lines(&MenuState::default(), true, true));
        assert_eq!(lines, ["1 이 폴더를 즐겨찾기에 추가(F)", "-", "73 새로 고침(E)", "-", "77 이 압축 파일 풀기(Z)", "71 경로 복사(A)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(X)"]);
        let state = MenuState { spaces: vec![SpaceLine::Item(ID_SPACE_MARK, "연결할 폴더로 표시(&M)".into(), false)], ..MenuState::default() };
        assert_eq!(shown(&folder_lines(&state, false, true))[2], "링크 > 6 연결할 폴더로 표시(M)");
    }

    /// 압축 파일 안은 읽기만 한다: 잘라내기·삭제가 없다
    #[test]
    fn many_menu_inside_an_archive_only_copies() {
        let lines = many_lines(&MenuState::default(), true);
        assert_eq!(shown(&lines), ["65 복사(C)", "-", "67 속성(R)", "-", "68 탐색기 메뉴 불러오기(X)"]);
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
        assert_eq!(lines[..4], ["9 링크 폴더에서 보기(V)", "3 맨 위 고정 풀기(U)", "링크 > 6 연결할 폴더로 표시(M) | - | (off) 256 ‘봄’에 더하기( )", "-"]);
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
