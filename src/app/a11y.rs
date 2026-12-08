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
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::core::{Error, HRESULT, IUnknown, IUnknownImpl, Interface, Result, implement};

thread_local! {
    /// 화면 읽기 프로그램이 한 번이라도 물었는가. 그 전에는 알림도 보내지 않는다
    static ON: Cell<bool> = const { Cell::new(false) };
    /// 창의 뿌리 요소. 물을 때마다 같은 것을 돌려준다
    static ROOT: RefCell<Option<IRawElementProviderSimple>> = const { RefCell::new(None) };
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

/// 파일 줄 하나를 가리키는 표. 목록을 다시 읽으면(generation) 다른 줄이고, 정렬·필터가 바뀌어도 같은 줄이다
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct RowKey {
    pane: usize,
    tab: u64,
    generation: u64,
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

/// 화면 읽기 프로그램에 알려 줄 줄의 지금 모습
struct RowInfo {
    name: String,
    vi: usize,
    count: usize,
    rect: UiaRect,
    offscreen: bool,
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
        Some(RowKey { pane: p, tab: tab.id, generation: tab.generation, entry: *tab.view.get(vi)? })
    }

    /// 그 줄이 아직 있으면 (탭, 보이는 순서의 자리)
    fn a11y_find(&self, k: RowKey, hint: usize) -> Option<(&Tab, usize)> {
        let tab = self.a11y_tab(k.pane)?;
        if tab.id != k.tab || tab.generation != k.generation || tab.loc == Location::Start {
            return None;
        }
        Some((tab, view_index(tab, k.entry, hint)?))
    }

    fn a11y_row(&self, k: RowKey, hint: usize) -> Option<RowInfo> {
        let (tab, vi) = self.a11y_find(k, hint)?;
        let name = tab.entry_at(vi)?.name_string();
        let count = tab.view.len();
        let (list, grid) = self.grid(k.pane)?;
        let it = grid.item(vi, tab.scroll);
        // 목록 자리 안에 보이는 부분만
        let seen = R::new(it.l.max(list.l), it.t.max(list.t), it.r.min(list.r), it.b.min(list.b));
        let offscreen = seen.r <= seen.l || seen.b <= seen.t;
        Some(RowInfo { name, vi, count, rect: if offscreen { UiaRect::default() } else { self.a11y_screen(seen) }, offscreen })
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

    /// 화면 자리(픽셀)에 있는 것: 줄, 아니면 그 칸의 목록
    fn a11y_at(&self, x: f64, y: f64) -> Option<(usize, Option<(RowKey, usize)>)> {
        let mut pt = POINT { x: x as i32, y: y as i32 };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        let (dx, dy) = (pt.x as f32 / self.scale(), pt.y as f32 / self.scale());
        match self.hit(dx, dy) {
            Hit::Row(p, vi) => Some((p, self.a11y_key(p, vi).map(|k| (k, vi)))),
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

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        none()
    }
}

// ---------- 칸의 파일 목록 ----------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, Agile = false)]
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

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_ControlTypePropertyId => UIA_ListControlTypeId.0.into(),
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

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        root(self.hwnd).cast()
    }
}

// ---------- 파일 줄 ----------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, Agile = false)]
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

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_ControlTypePropertyId => UIA_ListItemControlTypeId.0.into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId | UIA_IsKeyboardFocusablePropertyId => true.into(),
            UIA_NamePropertyId => self.info()?.name.as_str().into(),
            UIA_IsOffscreenPropertyId => self.info()?.offscreen.into(),
            // 화면 읽기 프로그램이 "3/120"처럼 읽는다
            UIA_PositionInSetPropertyId => (self.info()?.vi as i32 + 1).into(),
            UIA_SizeOfSetPropertyId => (self.info()?.count as i32).into(),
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
        runtime_id(&[UiaAppendRuntimeId as i32, ID_ROW, k.pane as i32, k.tab as i32, k.generation as i32, k.entry as i32])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(self.info()?.rect)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        root(self.hwnd).cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{Entry, Kind};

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
}
