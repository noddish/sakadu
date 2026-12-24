//! 화면 읽기 프로그램(내레이터·NVDA)에 화면을 알려 주는 창구 (UI Automation 제공자).
//!
//! Sakadu는 화면을 직접 그리므로 Windows가 대신 알려 줄 것이 없다. 화면 읽기 프로그램이 물으면(WM_GETOBJECT)
//! 창 → 칸마다 목록 → 파일 줄마다 목록 항목으로 답한다.
//!
//! - 한 번도 묻지 않으면 아무것도 하지 않는다 (UI Automation DLL도 불러오지 않는다).
//! - 줄은 물을 때 번호로 하나씩 만든다. 파일이 3만 개인 폴더도 전체를 훑지 않는다.
//! - 질문은 창을 그리는 스레드로 온다 (Agile = false + UseComThreading). App이 다른 메시지를 처리하는 도중에
//!   끼어든 질문에는 "지금은 없는 요소"로 답한다 (with_app이 None).

// Windows가 정한 상수 이름(UIA_NamePropertyId 등)을 match에 그대로 쓴다
#![allow(non_upper_case_globals)]

use super::*;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, Error, HRESULT, IUnknown, IUnknownImpl, Interface, Result, implement};

thread_local! {
    /// 화면 읽기 프로그램이 한 번이라도 물었는가. 그 전에는 알림도 보내지 않는다
    static ON: Cell<bool> = const { Cell::new(false) };
    /// 창의 뿌리 요소. 물을 때마다 같은 것을 돌려준다
    static ROOT: RefCell<Option<IRawElementProviderSimple>> = const { RefCell::new(None) };
    /// 마지막으로 알린 키보드 자리. 메시지를 처리할 때마다 견줘 바뀌었으면 알린다 (sync)
    static LAST: Cell<Option<Focus>> = const { Cell::new(None) };
    /// 마지막으로 본 칸마다의 고른 상태 (칸 순서). 메시지를 처리할 때마다 견준다 (sync)
    static SELS: RefCell<Vec<Sel>> = const { RefCell::new(Vec::new()) };
    /// 다음 sync에 화면 읽기 프로그램이 읽을 말 (화면 알림과 같은 말. 맨 위에 고정했어요 …)
    static SAY: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// 화면 읽기 프로그램에 말을 남긴다. App을 처리하는 도중에는 알리지 않고(알림을 받은 쪽이 되묻는다) 메시지 처리가 끝난 뒤 sync가 알린다.
/// 화면 읽기 프로그램이 한 번도 묻지 않았으면 버린다
pub(super) fn say(text: &str) {
    if ON.get() {
        SAY.replace(Some(text.to_string()));
    }
}

/// 한 칸의 목록 상태를 가리키는 표: 어느 목록(tab·rev)의 몇 번째 줄 세우기(view)·몇 번째 고르기(sel)인가
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Sel {
    tab: u64,
    rev: u64,
    view: u64,
    /// 줄 수. 줄 세우기 번호를 올리지 않고 줄을 비우는 길(읽기 실패)도 잡는다
    rows: usize,
    sel: u64,
}

/// 키보드가 있는 자리: 지금 칸의 커서 줄 (줄이 없으면 그 칸의 목록)
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Focus {
    pane: usize,
    row: Option<RowKey>,
    /// 보이는 순서의 자리 (요소를 만들 때의 힌트)
    vi: usize,
    /// 그 줄이 골라져 있는가
    selected: bool,
}

/// 메시지를 처리한 뒤마다: 목록의 줄이 바뀌었거나, 키보드 자리가 다른 줄로 옮겨 갔거나, 고른 것이 바뀌었으면 화면 읽기 프로그램에 알린다.
/// 알리는 동안 화면 읽기 프로그램이 요소를 되물으므로 App 빌림 밖에서 부른다 (crate::run_deferred)
pub fn sync(hwnd: HWND) {
    if !ON.get() {
        return;
    }
    // App이 처리 중이면(재진입) 다음 메시지 때 본다
    let Some((now, sels)) = with_app(|a| (a.a11y_focus(), a.a11y_sels())) else { return };
    let said = SAY.take();
    let before = LAST.replace(now);
    let moved = now.and_then(|f| Some((f, what_changed(before, f)?)));
    // 고른 것이 바뀐 칸. 키보드가 옮겨 간 칸은 뺀다: 옮겨 간 줄을 읽을 때 고른 상태도 같이 읽는다
    let moved_pane = moved.filter(|(_, e)| *e == UIA_AutomationFocusChangedEventId).map(|(f, _)| f.pane);
    let old = SELS.replace(sels.clone());
    let picked: Vec<usize> =
        (0..sels.len()).filter(|&p| Some(p) != moved_pane && selection_changed(old.get(p).copied(), sels[p])).collect();
    // 줄이 바뀐 칸 (다른 탭·다른 폴더·다시 읽기·정렬·필터)
    let rebuilt: Vec<usize> = (0..sels.len()).filter(|&p| structure_changed(old.get(p).copied(), sels[p])).collect();
    if (moved.is_none() && picked.is_empty() && rebuilt.is_empty() && said.is_none()) || !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    // 먼저 "이 목록의 줄을 다시 물어보라"고 알린다: 쥐고 있던 줄 요소는 이제 없는 요소다. 그 뒤에 새 키보드 자리를 알린다
    for pane in rebuilt {
        let el: IRawElementProviderSimple = List { hwnd, pane }.into();
        let mut id = [UiaAppendRuntimeId as i32, ID_LIST, pane as i32];
        let _ = unsafe { UiaRaiseStructureChangedEvent(&el, StructureChangeType_ChildrenInvalidated, id.as_mut_ptr(), id.len() as i32) };
    }
    if let Some((f, event)) = moved {
        let el: IRawElementProviderSimple = match f.row {
            Some(key) => Row::new(hwnd, key, f.vi).into(),
            None => List { hwnd, pane: f.pane }.into(),
        };
        let _ = unsafe { UiaRaiseAutomationEvent(&el, event) };
    }
    // 커서 줄 말고 다른 줄들의 고르기가 바뀌었을 수 있다 (모두 고르기·끌어서 고르기·고르기 풀기): 목록에 "고른 것을 다시 물어보라"고 알린다
    for pane in picked {
        let el: IRawElementProviderSimple = List { hwnd, pane }.into();
        let _ = unsafe { UiaRaiseAutomationEvent(&el, UIA_Selection_InvalidatedEventId) };
    }
    // 남긴 말은 키보드 자리를 알린 뒤에: 줄을 읽고 나서 "맨 위에 고정했어요". 같은 일의 앞선 말은 새 말이 밀어낸다
    if let Some(text) = said {
        let el = root(hwnd);
        let _ = unsafe {
            UiaRaiseNotificationEvent(&el, NotificationKind_ActionCompleted, NotificationProcessing_ImportantMostRecent, &BSTR::from(text), &BSTR::from("sakadu.note"))
        };
    }
}

/// 같은 목록에서 고른 것만 바뀌었는가. 목록이 바뀌었으면(다른 탭·다른 폴더·다시 읽기) 줄들이 새로 생긴 것이라 structure_changed가 알린다
fn selection_changed(before: Option<Sel>, now: Sel) -> bool {
    before.is_some_and(|b| b.tab == now.tab && b.rev == now.rev && b.sel != now.sel)
}

/// 그 칸의 줄이 바뀌었는가: 다른 목록이 되었거나(탭·폴더·다시 읽기) 같은 목록의 줄을 다시 세웠다(정렬·필터). 처음 본 칸은 알릴 것이 없다
fn structure_changed(before: Option<Sel>, now: Sel) -> bool {
    before.is_some_and(|b| (b.tab, b.rev, b.view, b.rows) != (now.tab, now.rev, now.view, now.rows))
}

/// 키보드 자리가 before에서 now로 바뀌었을 때 알릴 것. 알릴 것이 없으면 None
fn what_changed(before: Option<Focus>, now: Focus) -> Option<UIA_EVENT_ID> {
    match before.filter(|b| b.pane == now.pane && b.row == now.row) {
        // 다른 줄(이나 다른 칸, 다른 폴더)로 옮겨 갔다
        None => Some(UIA_AutomationFocusChangedEventId),
        // 같은 줄에서 고르기만 바뀌었다 (Ctrl+Space)
        Some(b) if now.row.is_some() && b.selected != now.selected => {
            Some(if now.selected { UIA_SelectionItem_ElementAddedToSelectionEventId } else { UIA_SelectionItem_ElementRemovedFromSelectionEventId })
        }
        // 같은 줄이 자리만 바뀌었다 (정렬·필터)
        Some(_) => None,
    }
}

/// 화면 읽기 프로그램이 줄에 시키는 일
#[derive(Clone, Copy)]
enum Act {
    Select,
    Add,
    Remove,
    Focus,
}

/// WM_GETOBJECT: UI Automation이 창의 뿌리 요소를 물으면 답한다. 다른 질문(MSAA)은 Windows 기본 처리에 맡긴다
pub fn get_object(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp.0 as i32 != UiaRootObjectId {
        return None;
    }
    if !ON.replace(true) {
        crate::diag::log(|| "a11y: first UI Automation request".to_string());
    }
    let root = root(hwnd);
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, &root) })
}

/// 창을 닫을 때: 화면 읽기 프로그램이 쥐고 있는 요소를 끊는다
pub fn shutdown(hwnd: HWND) {
    if !ON.replace(false) {
        return;
    }
    unsafe {
        UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None::<&IRawElementProviderSimple>);
        if let Some(root) = ROOT.take() {
            let _ = UiaDisconnectProvider(&root);
        }
    }
}

fn root(hwnd: HWND) -> IRawElementProviderSimple {
    ROOT.with_borrow_mut(|r| r.get_or_insert_with(|| Root { hwnd }.into()).clone())
}

/// 이미 사라진 요소 (탭을 바꿨거나 목록을 다시 읽었다), 또는 App이 다른 일을 처리하는 중
fn gone<T>() -> Result<T> {
    Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)))
}

/// "없음"을 성공으로 답한다 (돌려줄 요소가 없을 때의 약속: S_OK와 빈 값)
fn none<T>() -> Result<T> {
    Err(Error::empty())
}

fn runtime_id(parts: &[i32]) -> Result<*mut SAFEARRAY> {
    unsafe {
        let sa = SafeArrayCreateVector(VT_I4, 0, parts.len() as u32);
        if sa.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        for (i, v) in parts.iter().enumerate() {
            SafeArrayPutElement(sa, &(i as i32), v as *const i32 as *const c_void)?;
        }
        Ok(sa)
    }
}

const OPTIONS: ProviderOptions = ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);
/// 요소 번호(runtime id)의 종류: 칸의 목록, 파일 줄
const ID_LIST: i32 = 1;
const ID_ROW: i32 = 2;

/// 파일 줄 하나를 가리키는 표. 목록을 갈아 끼우면(Tab::rev) 다른 줄이고, 정렬·필터가 바뀌어도 같은 줄이다.
/// 읽기를 시작할 때 오르는 generation으로 가리면, 새 목록이 오기 전에 만든 줄이 갈아 끼운 뒤 딴 파일을 가리킨다
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct RowKey {
    pane: usize,
    tab: u64,
    rev: u64,
    /// Tab::entries의 번호
    entry: u32,
}

/// entry가 지금 보이는 순서(view)의 몇 번째인지. hint(만들 때의 자리)가 맞으면 훑지 않는다
fn view_index(tab: &Tab, entry: u32, hint: usize) -> Option<usize> {
    if tab.view.get(hint) == Some(&entry) {
        return Some(hint);
    }
    tab.view.iter().position(|&i| i == entry)
}

/// 줄이 실제로 보이는 부분: 목록 자리 안. 스크롤해 지나가는 줄은 따라오는 고정 묶음(#122) 아래만 보인다
/// 트리 보기에서 위에 붙은 폴더 줄(#225)은 붙은 자리에 보이고, 다른 줄은 그 아래만 보인다
fn seen_part(grid: &Sectioned, rows: &[TreeRow], list: R, vi: usize, scroll: f32) -> R {
    let stuck = grid.stuck(rows, list, scroll);
    let it = stuck.iter().find(|k| k.vi == vi).map_or_else(|| grid.item(vi, scroll), |k| k.seen);
    let room = if grid.is_frozen(vi) || stuck.iter().any(|k| k.vi == vi) { list } else { grid.uncovered(&stuck, list) };
    R::new(it.l.max(room.l), it.t.max(room.t), it.r.min(room.r), it.b.min(room.b))
}

/// 화면 읽기 프로그램에 알려 줄 줄의 지금 모습
struct RowInfo {
    name: String,
    vi: usize,
    count: usize,
    rect: UiaRect,
    offscreen: bool,
    /// 상태(ItemStatus)로 알릴 말: 맨 위에 고정한 항목(#122)은 "고정됨", 몇 폴더에서만 보이는 Link 파일(#168)은 그 이름표
    status: Option<String>,
    /// 트리 보기의 단계 (보는 폴더의 항목이 1). 다른 보기는 None
    level: Option<i32>,
}

impl App {
    /// 칸 p의 목록에 보이는 탭. 칸이 화면에 없으면 None
    fn a11y_tab(&self, p: usize) -> Option<&Tab> {
        (p < self.layout.count()).then(|| self.panes[p].tab())
    }

    /// 줄 수. 시작 화면(새 탭)에는 파일 줄이 없다
    fn a11y_rows(&self, p: usize) -> Option<usize> {
        let tab = self.a11y_tab(p)?;
        Some(if tab.loc == Location::Start { 0 } else { tab.view.len() })
    }

    fn a11y_key(&self, p: usize, vi: usize) -> Option<RowKey> {
        let tab = self.a11y_tab(p)?;
        if tab.loc == Location::Start {
            return None;
        }
        Some(RowKey { pane: p, tab: tab.id, rev: tab.rev, entry: *tab.view.get(vi)? })
    }

    /// 그 줄이 아직 있으면 (탭, 보이는 순서의 자리)
    fn a11y_find(&self, k: RowKey, hint: usize) -> Option<(&Tab, usize)> {
        let tab = self.a11y_tab(k.pane)?;
        if tab.id != k.tab || tab.rev != k.rev || tab.loc == Location::Start {
            return None;
        }
        Some((tab, view_index(tab, k.entry, hint)?))
    }

    fn a11y_row(&self, k: RowKey, hint: usize) -> Option<RowInfo> {
        let (tab, vi) = self.a11y_find(k, hint)?;
        let entry = tab.entry_at(vi)?;
        let name = entry.name_string();
        let status = if entry.top { Some(sakadu::group::TOP_LABEL.to_string()) } else { tab.scope_tag(entry).map(String::from) };
        let count = tab.view.len();
        let (list, grid) = self.grid(k.pane)?;
        let seen = seen_part(&grid, &tab.tree_rows, list, vi, tab.scroll);
        let offscreen = seen.r <= seen.l || seen.b <= seen.t;
        let level = tab.tree_rows.get(vi).map(|r| r.depth as i32 + 1);
        Some(RowInfo { name, vi, count, rect: if offscreen { UiaRect::default() } else { self.a11y_screen(seen) }, offscreen, status, level })
    }

    fn a11y_list_name(&self, p: usize) -> Option<String> {
        let tab = self.a11y_tab(p)?;
        let title = tab.loc.title();
        Some(if title.is_empty() { tab.loc.to_session() } else { title })
    }

    /// 창 안 자리(DIP)를 화면 자리(픽셀)로
    fn a11y_screen(&self, r: R) -> UiaRect {
        let (a, b) = (self.to_screen(r.l, r.t), self.to_screen(r.r, r.b));
        UiaRect { left: a.x as f64, top: a.y as f64, width: (b.x - a.x) as f64, height: (b.y - a.y) as f64 }
    }

    /// 키보드가 파일 목록에 있으면 그 자리. 다른 곳(이름 상자·검색·사이드바·설정·메뉴)이나 다른 앱에 있으면 None.
    /// 키보드 포커스는 화면 밖에 둔 필터 상자가 쥐고 있고(목록에서 바로 글자를 치면 걸러지게), 화살표는 목록을 움직인다.
    /// 화면 밖에 따로 띄운 시험 창은 활성 창이 될 수 없어, 그때는 포커스가 있는 것으로 본다
    fn a11y_focus(&self) -> Option<Focus> {
        if self.view_menu.is_some() || self.focus_target() != self.filter_edit {
            return None;
        }
        if unsafe { GetFocus() } != self.filter_edit && !crate::isolated() {
            return None;
        }
        let p = self.active;
        let tab = self.a11y_tab(p)?;
        let row = self.a11y_key(p, tab.cursor);
        Some(Focus { pane: p, row, vi: tab.cursor, selected: row.is_some() && tab.is_selected(tab.cursor) })
    }

    /// 보이는 칸마다의 고른 상태 (칸 순서)
    fn a11y_sels(&self) -> Vec<Sel> {
        (0..self.layout.count())
            .map(|p| self.panes[p].tab())
            .map(|t| Sel { tab: t.id, rev: t.rev, view: t.view_rev, rows: t.view.len(), sel: t.sel_rev })
            .collect()
    }

    fn a11y_selected(&self, k: RowKey, hint: usize) -> Option<bool> {
        let (tab, vi) = self.a11y_find(k, hint)?;
        Some(tab.is_selected(vi))
    }

    /// 칸 p에서 고른 줄들 (보이는 순서)
    fn a11y_selection(&self, p: usize) -> Option<Vec<(RowKey, usize)>> {
        let tab = self.a11y_tab(p)?;
        if tab.loc == Location::Start {
            return Some(Vec::new());
        }
        Some((0..tab.view.len()).filter(|&vi| tab.is_selected(vi)).filter_map(|vi| Some((self.a11y_key(p, vi)?, vi))).collect())
    }

    /// 화면 읽기 프로그램이 시킨 고르기·포커스 옮기기. 그 줄이 사라졌으면 false
    fn a11y_act(&mut self, k: RowKey, hint: usize, act: Act) -> bool {
        let Some(vi) = self.a11y_find(k, hint).map(|(_, vi)| vi) else { return false };
        if matches!(act, Act::Focus) {
            self.a11y_to_list(k.pane);
        }
        let tab = self.panes[k.pane].tab_mut();
        match act {
            Act::Select => tab.select_only(vi),
            Act::Add if !tab.is_selected(vi) => tab.toggle(vi),
            Act::Remove if tab.is_selected(vi) => tab.toggle(vi),
            Act::Add | Act::Remove => {}
            // 고른 것은 그대로 두고 커서만 옮긴다 (Ctrl+화살표와 같다)
            Act::Focus => tab.move_cursor(vi, false, true),
        }
        self.ensure_visible(k.pane);
        self.invalidate();
        true
    }

    /// 키보드를 칸 p의 파일 목록으로 돌린다: 고치던 이름은 확정하고 경로 입력은 닫는다 (목록을 누를 때와 같다).
    /// 사이드바·검색 상자에서도 나온다. 칸이 화면에 없으면 false
    fn a11y_to_list(&mut self, p: usize) -> bool {
        if p >= self.layout.count() {
            return false;
        }
        self.end_edits_for_click();
        self.fav_focus = false;
        self.pal_focus = false;
        self.activate_pane(p);
        self.focus();
        true
    }

    /// 화면 자리(픽셀)에 있는 것: 줄, 아니면 그 칸의 목록
    fn a11y_at(&self, x: f64, y: f64) -> Option<(usize, Option<(RowKey, usize)>)> {
        let mut pt = POINT { x: x as i32, y: y as i32 };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        let (dx, dy) = (pt.x as f32 / self.scale(), pt.y as f32 / self.scale());
        match self.hit(dx, dy) {
            Hit::Row(p, vi) | Hit::TreeToggle(p, vi) => Some((p, self.a11y_key(p, vi).map(|k| (k, vi)))),
            Hit::ListEmpty(p) => Some((p, None)),
            _ => None,
        }
    }
}

fn ask<T>(f: impl FnOnce(&App) -> Option<T>) -> Option<T> {
    with_app(|a| f(a)).flatten()
}

// ---------- 창 (뿌리) ----------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, Agile = false)]
struct Root {
    hwnd: HWND,
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }

    /// 창 제목·종류는 Windows가 창 손잡이에서 읽어 채운다
    fn GetPropertyValue(&self, _property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default())
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.hwnd) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let Some(count) = with_app(|a| a.layout.count()) else { return gone() };
        match direction {
            NavigateDirection_FirstChild => Ok(List { hwnd: self.hwnd, pane: 0 }.into()),
            NavigateDirection_LastChild => Ok(List { hwnd: self.hwnd, pane: count - 1 }.into()),
            _ => none(),
        }
    }

    /// 뿌리의 번호와 자리는 창 손잡이에서 온다
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        match ask(|a| a.a11y_at(x, y)) {
            Some((_, Some((key, vi)))) => Ok(Row::new(self.hwnd, key, vi).into()),
            Some((pane, None)) => Ok(List { hwnd: self.hwnd, pane }.into()),
            None => none(),
        }
    }

    /// 창이 키보드를 쥐고 있을 때 그 안의 어느 요소에 있는지
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match with_app(|a| a.a11y_focus()).flatten() {
            Some(Focus { row: Some(key), vi, .. }) => Ok(Row::new(self.hwnd, key, vi).into()),
            Some(f) => Ok(List { hwnd: self.hwnd, pane: f.pane }.into()),
            None => none(),
        }
    }
}

// ---------- 칸의 파일 목록 ----------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, ISelectionProvider, Agile = false)]
struct List {
    hwnd: HWND,
    pane: usize,
}

impl List_Impl {
    fn row(&self, vi: usize) -> Result<IRawElementProviderFragment> {
        match ask(|a| a.a11y_key(self.pane, vi)) {
            Some(key) => Ok(Row::new(self.hwnd, key, vi).into()),
            None => none(),
        }
    }
}

impl IRawElementProviderSimple_Impl for List_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_SelectionPatternId { Ok(self.to_interface::<ISelectionProvider>().into()) } else { none() }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_ControlTypePropertyId => UIA_ListControlTypeId.0.into(),
            // 줄이 없는 목록(빈 폴더)에서는 목록이 키보드 자리다
            UIA_HasKeyboardFocusPropertyId => with_app(|a| a.a11y_focus()).flatten().is_some_and(|f| f.pane == self.pane && f.row.is_none()).into(),
            UIA_NamePropertyId => match ask(|a| a.a11y_list_name(self.pane)) {
                Some(name) => name.as_str().into(),
                None => return gone(),
            },
            UIA_AutomationIdPropertyId => format!("pane{}", self.pane + 1).as_str().into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId | UIA_IsKeyboardFocusablePropertyId => true.into(),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for List_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let Some((panes, rows)) = with_app(|a| (a.layout.count(), a.a11y_rows(self.pane))) else { return gone() };
        let Some(rows) = rows else { return gone() };
        let list = |pane: usize| -> Result<IRawElementProviderFragment> { Ok(List { hwnd: self.hwnd, pane }.into()) };
        match direction {
            NavigateDirection_Parent => root(self.hwnd).cast(),
            NavigateDirection_NextSibling if self.pane + 1 < panes => list(self.pane + 1),
            NavigateDirection_PreviousSibling if self.pane > 0 => list(self.pane - 1),
            NavigateDirection_FirstChild if rows > 0 => self.row(0),
            NavigateDirection_LastChild if rows > 0 => self.row(rows - 1),
            _ => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        runtime_id(&[UiaAppendRuntimeId as i32, ID_LIST, self.pane as i32])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        match ask(|a| a.list_rect(self.pane).map(|r| a.a11y_screen(r))) {
            Some(r) => Ok(r),
            None => gone(),
        }
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    /// 화면 읽기 프로그램이 이 목록으로 가라고 한다 (빈 폴더에는 줄이 없어 목록이 키보드 자리다)
    fn SetFocus(&self) -> Result<()> {
        if with_app(|a| a.a11y_to_list(self.pane)) != Some(true) {
            return gone();
        }
        // 미뤄 둔 일을 하고, 옮겨 간 키보드 자리를 알린다
        crate::run_deferred(self.hwnd);
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        root(self.hwnd).cast()
    }
}

impl ISelectionProvider_Impl for List_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let Some(rows) = ask(|a| a.a11y_selection(self.pane)) else { return gone() };
        unsafe {
            let sa = SafeArrayCreateVector(VT_UNKNOWN, 0, rows.len() as u32);
            if sa.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (i, (key, vi)) in rows.into_iter().enumerate() {
                let el: IRawElementProviderSimple = Row::new(self.hwnd, key, vi).into();
                // 넣을 때 배열이 요소를 하나 더 쥔다 (AddRef)
                SafeArrayPutElement(sa, &(i as i32), el.as_raw())?;
            }
            Ok(sa)
        }
    }

    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(true.into())
    }

    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

// ---------- 파일 줄 ----------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, ISelectionItemProvider, Agile = false)]
struct Row {
    hwnd: HWND,
    key: RowKey,
    /// 만들 때 보이는 순서의 자리. 정렬·필터가 바뀌지 않았으면 그대로 맞는다
    hint: usize,
}

impl Row {
    fn new(hwnd: HWND, key: RowKey, hint: usize) -> Row {
        Row { hwnd, key, hint }
    }
}

impl Row_Impl {
    fn act(&self, act: Act) -> Result<()> {
        if with_app(|a| a.a11y_act(self.key, self.hint, act)) != Some(true) {
            return gone();
        }
        // 미뤄 둔 일을 하고, 옮겨 간 키보드 자리를 알린다
        crate::run_deferred(self.hwnd);
        Ok(())
    }

    fn info(&self) -> Result<RowInfo> {
        match ask(|a| a.a11y_row(self.key, self.hint)) {
            Some(info) => Ok(info),
            None => gone(),
        }
    }
}

impl IRawElementProviderSimple_Impl for Row_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_SelectionItemPatternId { Ok(self.to_interface::<ISelectionItemProvider>().into()) } else { none() }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_ControlTypePropertyId => UIA_ListItemControlTypeId.0.into(),
            UIA_HasKeyboardFocusPropertyId => with_app(|a| a.a11y_focus()).flatten().is_some_and(|f| f.row == Some(self.key)).into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId | UIA_IsKeyboardFocusablePropertyId => true.into(),
            UIA_NamePropertyId => self.info()?.name.as_str().into(),
            UIA_IsOffscreenPropertyId => self.info()?.offscreen.into(),
            // 화면 읽기 프로그램이 "3/120"처럼 읽는다
            UIA_PositionInSetPropertyId => (self.info()?.vi as i32 + 1).into(),
            UIA_SizeOfSetPropertyId => (self.info()?.count as i32).into(),
            // 맨 위에 고정한 항목과 몇 폴더에서만 보이는 Link 파일: 이름은 그대로 두고 상태로 알린다 (화면에 보이는 것과 같은 말)
            UIA_ItemStatusPropertyId => self.info()?.status.map_or_else(VARIANT::default, |s| s.as_str().into()),
            // 트리 보기에서 펼친 하위 항목은 몇 단계 아래인지 (화면 읽기 프로그램이 "2단계"처럼 읽는다)
            UIA_LevelPropertyId => self.info()?.level.map_or_else(VARIANT::default, VARIANT::from),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for Row_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let info = self.info()?;
        let row = |vi: usize| -> Result<IRawElementProviderFragment> {
            match ask(|a| a.a11y_key(self.key.pane, vi)) {
                Some(key) => Ok(Row::new(self.hwnd, key, vi).into()),
                None => none(),
            }
        };
        match direction {
            NavigateDirection_Parent => Ok(List { hwnd: self.hwnd, pane: self.key.pane }.into()),
            NavigateDirection_NextSibling if info.vi + 1 < info.count => row(info.vi + 1),
            NavigateDirection_PreviousSibling if info.vi > 0 => row(info.vi - 1),
            _ => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let k = self.key;
        runtime_id(&[UiaAppendRuntimeId as i32, ID_ROW, k.pane as i32, k.tab as i32, k.rev as i32, k.entry as i32])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(self.info()?.rect)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    /// 화면 읽기 프로그램이 이 줄로 가라고 한다: 그 칸을 지금 칸으로 하고 커서를 옮긴다
    fn SetFocus(&self) -> Result<()> {
        self.act(Act::Focus)
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        root(self.hwnd).cast()
    }
}

impl ISelectionItemProvider_Impl for Row_Impl {
    fn Select(&self) -> Result<()> {
        self.act(Act::Select)
    }

    fn AddToSelection(&self) -> Result<()> {
        self.act(Act::Add)
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        self.act(Act::Remove)
    }

    fn IsSelected(&self) -> Result<BOOL> {
        match ask(|a| a.a11y_selected(self.key, self.hint)) {
            Some(v) => Ok(v.into()),
            None => gone(),
        }
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(List { hwnd: self.hwnd, pane: self.key.pane }.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{Entry, Kind};

    /// 다른 줄로 가면 포커스가 옮겨 갔다고, 같은 줄에서 고르기만 바뀌면 그것만 알린다. 정렬로 자리만 바뀐 줄은 알리지 않는다
    #[test]
    fn only_real_moves_are_announced() {
        let key = |entry| RowKey { pane: 0, tab: 1, rev: 1, entry };
        let at = |entry, vi, selected| Focus { pane: 0, row: Some(key(entry)), vi, selected };
        assert_eq!(what_changed(None, at(0, 0, false)), Some(UIA_AutomationFocusChangedEventId), "the window got the keyboard");
        assert_eq!(what_changed(Some(at(0, 0, true)), at(1, 1, true)), Some(UIA_AutomationFocusChangedEventId));
        assert_eq!(what_changed(Some(at(0, 0, true)), at(0, 5, true)), None, "same file, new place after a sort");
        assert_eq!(what_changed(Some(at(0, 0, false)), at(0, 0, true)), Some(UIA_SelectionItem_ElementAddedToSelectionEventId));
        assert_eq!(what_changed(Some(at(0, 0, true)), at(0, 0, false)), Some(UIA_SelectionItem_ElementRemovedFromSelectionEventId));
        // 다른 칸의 줄, 다시 읽은 목록의 줄은 다른 줄이다
        assert_eq!(what_changed(Some(at(0, 0, true)), Focus { pane: 1, ..at(0, 0, true) }), Some(UIA_AutomationFocusChangedEventId));
        let reloaded = Focus { row: Some(RowKey { rev: 2, ..key(0) }), ..at(0, 0, true) };
        assert_eq!(what_changed(Some(at(0, 0, true)), reloaded), Some(UIA_AutomationFocusChangedEventId));
        // 빈 폴더: 목록이 키보드 자리다
        let empty = Focus { pane: 0, row: None, vi: 0, selected: false };
        assert_eq!(what_changed(Some(at(0, 0, true)), empty), Some(UIA_AutomationFocusChangedEventId));
        assert_eq!(what_changed(Some(empty), empty), None);
    }

    /// 고른 것이 바뀌면 알리되, 목록이 통째로 바뀐 것(다른 탭·다시 읽기)과 처음 본 칸은 알리지 않는다
    #[test]
    fn selection_changes_are_announced_for_the_same_list_only() {
        let s = |tab, rev, sel| Sel { tab, rev, view: 1, rows: 3, sel };
        assert!(!selection_changed(None, s(1, 1, 0)), "a pane seen for the first time");
        assert!(!selection_changed(Some(s(1, 1, 3)), s(1, 1, 3)));
        assert!(selection_changed(Some(s(1, 1, 3)), s(1, 1, 4)));
        assert!(!selection_changed(Some(s(1, 1, 3)), s(2, 1, 4)), "another tab");
        assert!(!selection_changed(Some(s(1, 1, 3)), s(1, 2, 4)), "reloaded list");
    }

    /// 줄이 바뀌면(다른 탭·다시 읽기·정렬·필터·비워짐) 알리고, 고르기만 바뀐 것과 처음 본 칸은 알리지 않는다
    #[test]
    fn row_changes_are_announced() {
        let base = Sel { tab: 1, rev: 1, view: 1, rows: 3, sel: 0 };
        assert!(!structure_changed(None, base), "a pane seen for the first time");
        assert!(!structure_changed(Some(base), base));
        assert!(!structure_changed(Some(base), Sel { sel: 1, ..base }), "only the selection changed");
        assert!(structure_changed(Some(base), Sel { tab: 2, ..base }), "another tab");
        assert!(structure_changed(Some(base), Sel { rev: 2, ..base }), "reloaded list");
        assert!(structure_changed(Some(base), Sel { view: 2, ..base }), "sorted or filtered");
        assert!(structure_changed(Some(base), Sel { rows: 0, ..base }), "emptied");
        // 정렬과 필터는 줄 세우기 번호를 올린다
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(["a", "b"].iter().map(|n| Entry::from_str(n, Kind::File)).collect(), Sort::default(), false);
        let at = t.view_rev;
        t.rebuild_view(Sort { key: SortKey::Name, desc: true }, false);
        assert!(t.view_rev > at);
    }

    /// 고르기 번호(sel_rev)는 고른 것이 정말 바뀔 때만 오른다
    #[test]
    fn the_selection_counter_moves_only_on_real_changes() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(["a", "b", "c"].iter().map(|n| Entry::from_str(n, Kind::File)).collect(), Sort::default(), false);
        let at = t.sel_rev;
        t.clear_selection();
        assert_eq!(t.sel_rev, at, "nothing was selected");
        t.select_all();
        let all = t.sel_rev;
        assert!(all > at);
        t.select_all();
        assert_eq!(t.sel_rev, all, "already all selected");
        t.clear_selection();
        assert!(t.sel_rev > all);
    }

    /// 줄은 정렬이 바뀌어도 같은 파일을 가리키고, 필터로 가려지면 없는 줄이 된다
    #[test]
    fn a_row_follows_its_file_across_sort_and_filter() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(["b.txt", "a.txt", "c.txt"].iter().map(|n| Entry::from_str(n, Kind::File)).collect(), Sort::default(), false);
        // 보이는 순서는 a, b, c. entries 순서는 b, a, c
        let entry_of_a = t.view[0];
        assert_eq!(t.entries[entry_of_a as usize].name_string(), "a.txt");
        assert_eq!(view_index(&t, entry_of_a, 0), Some(0));
        t.rebuild_view(Sort { key: SortKey::Name, desc: true }, false);
        assert_eq!(view_index(&t, entry_of_a, 0), Some(2), "a stale hint falls back to a search");
        t.filter = "c".into();
        t.rebuild_view(Sort::default(), false);
        assert_eq!(view_index(&t, entry_of_a, 0), None);
    }

    /// 고정한 줄(#122)은 스크롤해도 보이고, 그 띠 뒤로 지나간 줄은 화면 밖이다. 반쯤 가린 줄은 띠 아래 부분만
    #[test]
    fn rows_under_the_pinned_band_are_offscreen() {
        let list = R::new(0.0, 0.0, 400.0, 300.0);
        let grid = Grid::of(list, ViewMode::Details);
        let s = Sectioned::with_pins(grid, &[], 2, 60, list);
        let band = s.band(list).expect("two pinned rows follow").b;
        let hidden = |r: R| r.r <= r.l || r.b <= r.t;
        // 스크롤하지 않았을 때는 가리는 것이 없다
        assert_eq!(seen_part(&s, &[], list, 2, 0.0), s.item(2, 0.0));
        let scroll = 200.0;
        for vi in 0..2 {
            assert_eq!(seen_part(&s, &[], list, vi, scroll), s.item(vi, scroll), "a pinned row stays in view");
        }
        let mut cut = 0;
        for vi in 2..60 {
            let (it, seen) = (s.item(vi, scroll), seen_part(&s, &[], list, vi, scroll));
            if it.b <= band {
                assert!(hidden(seen), "row {vi} passed under the band");
            } else if it.t < band {
                assert_eq!(seen.t, band, "row {vi} shows only below the band");
                cut += 1;
            } else if it.b <= list.b {
                assert_eq!(seen, it);
            }
        }
        assert!(cut <= 1);
    }

    /// 트리 보기에서 위에 붙은 폴더 줄(#225)은 붙은 자리에 보이고, 그 아래로 지나간 줄은 화면 밖이다
    #[test]
    fn stuck_folder_rows_are_seen_where_they_stick() {
        let list = R::new(0.0, 0.0, 400.0, 320.0);
        let rows: Vec<TreeRow> = (0..40).map(|i| TreeRow { depth: (i > 0) as u8, last: false, rails: 0, open: i == 0 }).collect();
        let s = Sectioned::with_pins(Grid::of(list, ViewMode::Tree), &[], 0, 40, list);
        let scroll = 5.5 * ROW_H;
        let folder = seen_part(&s, &rows, list, 0, scroll);
        assert_eq!((folder.t, folder.b), (0.0, ROW_H));
        let hidden = seen_part(&s, &rows, list, 5, scroll);
        assert!(hidden.b <= hidden.t, "passed under the folder row: {hidden:?}");
        let half = seen_part(&s, &rows, list, 6, scroll);
        assert_eq!((half.t, half.b), (ROW_H, 1.5 * ROW_H));
    }

    /// 다시 읽기를 시작해도(generation) 예전 항목이 남아 있는 동안은 같은 줄이고, 새 목록을 끼우면 다른 줄이다
    #[test]
    fn rows_change_identity_when_the_entries_are_replaced() {
        let mut t = Tab::new(1, Location::Dir("C:\\t".into()));
        t.set_entries(vec![Entry::from_str("a.txt", Kind::File)], Sort::default(), false);
        let before = t.rev;
        t.generation += 1;
        assert_eq!(t.rev, before, "a reload that has only started keeps the old rows");
        t.set_entries(vec![Entry::from_str("b.txt", Kind::File)], Sort::default(), false);
        assert_ne!(t.rev, before, "the same entry index is now another file");
    }
}
