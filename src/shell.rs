//! Windows 셸 연동: PIDL, 아이콘·형식 이름, 우클릭 메뉴, 파일 작업, 클립보드, 드래그, 변경 알림.
//! 복사·이동·삭제·이름 바꾸기는 IFileOperation을 써서 탐색기와 같은 진행 창, 충돌 처리, 실행 취소를 얻는다.

use crate::listing::{ATTR_DIR, Entry, Kind};
use crate::undo::{Done, Sink, Undo, Undone};
use crate::util::{self, wide};
use std::cell::RefCell;
use std::ffi::c_void;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES, GetDiskFreeSpaceExW, GetDriveTypeW, GetFileAttributesW,
    GetLogicalDrives, INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::UI::Controls::HIMAGELIST;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// 스레드 사이로 창 핸들을 넘기기 위한 래퍼 (HWND는 프로세스 전역 값이라 안전)
#[derive(Clone, Copy)]
pub struct SendHwnd(pub HWND);
unsafe impl Send for SendHwnd {}
impl SendHwnd {
    pub fn get(&self) -> HWND {
        self.0
    }
}

/// 현재 스레드의 COM(STA) 초기화. drop 시 해제
/// 표준 열기 창에서 PNG 파일 하나를 고른다 (작업 공간 아이콘). 취소했으면 None
pub fn pick_png(owner: HWND) -> Option<String> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dlg.SetFileTypes(&[Common::COMDLG_FILTERSPEC { pszName: w!("PNG 그림"), pszSpec: w!("*.png") }]).ok()?;
        dlg.SetOptions(dlg.GetOptions().ok()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM).ok()?;
        dlg.SetTitle(w!("Workspace 아이콘 고르기")).ok()?;
        dlg.Show(Some(owner)).ok()?;
        display_name(&dlg.GetResult().ok()?, SIGDN_FILESYSPATH)
    }
}

/// 표준 열기 창에서 폴더 하나를 고른다 (공유 공간의 공유 폴더를 둘 곳, #145). start: 처음 보일 폴더. 취소했으면 None
pub fn pick_folder(owner: HWND, title: &str, start: Option<&str>) -> Option<String> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dlg.SetOptions(dlg.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST).ok()?;
        dlg.SetTitle(&HSTRING::from(title)).ok()?;
        if let Some(item) = start.and_then(|s| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(s), None).ok()) {
            let _ = dlg.SetFolder(&item);
        }
        dlg.Show(Some(owner)).ok()?;
        display_name(&dlg.GetResult().ok()?, SIGDN_FILESYSPATH)
    }
}

pub struct ComInit(bool);
impl ComInit {
    pub fn sta() -> ComInit {
        ComInit(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }

    /// 다중 스레드 아파트: WinRT 비동기 호출(PDF 그리기)을 막고 기다려도 되는 스레드
    pub fn mta() -> ComInit {
        ComInit(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}
impl Drop for ComInit {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub fn key_down(vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk.0 as i32) < 0 }
}

struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CoTaskMemFree(Some(self.0 as *const c_void)) };
        }
    }
}

fn parse_pidl(path: &str) -> Result<Pidl> {
    let mut p = std::ptr::null_mut();
    unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut p, 0, None)? };
    Ok(Pidl(p))
}

/// 같은 부모 폴더에 있는 항목들의 셸 UI 객체(IContextMenu, IDataObject, IDropTarget 등)
pub fn ui_object<T: Interface>(hwnd: HWND, paths: &[String]) -> Result<T> {
    // 흔한 경우(한 폴더 안의 항목들)는 부모 폴더를 한 번만 열고 그 안에서 이름만 찾는다. 전체 경로를 하나씩 해석하면
    // 바탕 화면부터 폴더마다 다시 따라가 항목 하나에 4ms 남짓 들었다 (측정: 100개 0.4초, 2000개 8초 동안 창이 멈췄다)
    if let Some(obj) = ui_object_in_one_folder(hwnd, paths) {
        return Ok(obj);
    }
    let pidls = paths.iter().map(|p| parse_pidl(p)).collect::<Result<Vec<_>>>()?;
    let first = pidls.first().ok_or_else(|| Error::from(E_INVALIDARG))?;
    // 부모가 다른 항목을 한꺼번에 고른 경우(내 PC에서 드라이브와 문서 폴더를 함께): 한 부모 폴더에 다른 폴더의 항목 이름을
    // 넘기면 메뉴·복사가 조용히 실패하거나 그 부모 아래 같은 이름의 다른 항목을 가리킨다. 셸 항목 묶음으로 넘긴다
    let parents_differ = paths.iter().filter_map(|p| util::parent(p)).collect::<Vec<_>>().windows(2).any(|w| !util::eq_path(&w[0], &w[1]))
        || paths.iter().any(|p| util::parent(p).is_none()) && paths.len() > 1;
    if parents_differ {
        let ids: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| p.0 as *const _).collect();
        unsafe {
            let items = SHCreateShellItemArrayFromIDLists(&ids)?;
            return items.BindToHandler(None, &BHID_SFUIObject);
        }
    }
    unsafe {
        let folder: IShellFolder = SHBindToParent(first.0, None)?;
        let children: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| ILFindLastID(p.0) as *const _).collect();
        folder.GetUIObjectOf(hwnd, &children, None)
    }
}

/// 모든 항목이 같은 부모 폴더에 있으면 그 폴더에서 이름으로 찾아 UI 객체를 만든다. 아니거나 실패하면 None (전체 경로로 다시 한다)
fn ui_object_in_one_folder<T: Interface>(hwnd: HWND, paths: &[String]) -> Option<T> {
    let dir = util::parent(paths.first()?)?;
    let names: Vec<&str> = paths.iter().map(|p| util::parent(p).filter(|d| util::eq_path(d, &dir)).map(|_| util::file_name(p))).collect::<Option<_>>()?;
    unsafe {
        let parent = parse_pidl(&dir).ok()?;
        let folder: IShellFolder = SHGetDesktopFolder().ok()?.BindToObject(parent.0, None).ok()?;
        let mut children = Vec::with_capacity(names.len());
        for name in names {
            let mut child = std::ptr::null_mut();
            folder.ParseDisplayName(hwnd, None, &HSTRING::from(name), None, &mut child, std::ptr::null_mut()).ok()?;
            children.push(Pidl(child));
            // 이름이 한 단계보다 깊게 풀리면(이름에 구분자가 있는 등) 부모 폴더 바로 아래 항목이 아니다
            let cb = (*child).mkid.cb as usize;
            if cb == 0 || (*((child as *const u8).add(cb) as *const ITEMIDLIST)).mkid.cb != 0 {
                return None;
            }
        }
        let ids: Vec<*const ITEMIDLIST> = children.iter().map(|p| p.0 as *const _).collect();
        folder.GetUIObjectOf(hwnd, &ids, None).ok()
    }
}

/// 폴더 빈 곳의 우클릭 메뉴 (새로 만들기, 붙여넣기, 속성 등)
pub fn background_menu(hwnd: HWND, dir: &str) -> Result<IContextMenu> {
    let pidl = parse_pidl(dir)?;
    unsafe {
        let desktop = SHGetDesktopFolder()?;
        let folder: IShellFolder = desktop.BindToObject(pidl.0, None)?;
        folder.CreateViewObject(hwnd)
    }
}

pub fn folder_drop_target(hwnd: HWND, dir: &str) -> Result<IDropTarget> {
    ui_object(hwnd, &[dir.to_string()])
}

// ---------- 우클릭 메뉴 ----------

pub const MENU_FIRST: u32 = 1;
const MENU_LAST: u32 = 0x6FFF;
pub const MENU_CUSTOM: u32 = 0x7000;
/// 사카두 모양 탐색기 메뉴의 맨 아래 'Windows 메뉴로 보기': 누르면 그 자리에 Windows 메뉴를 그대로 띄운다
const MENU_NATIVE: u32 = 0x7F00;
/// 하위 메뉴를 몇 겹까지 읽을지
const MENU_DEPTH: u32 = 4;
const MORE_LABEL: &str = "더 보기";
/// '더 보기'를 여는 글자. 맨 위에 남기는 탐색기 줄(core_group)의 글자(O·H·W·T·C·P·A·D·M·R), 사카두 줄의 글자(B·F·S·U·I)와 겹치지 않는 것
const MORE_KEY: char = 'V';
/// 맨 위 줄의 묶음: 사카두가 넣은 줄, 새 폴더 (나머지는 core_group)
const GROUP_CUSTOM: u8 = 0;
const GROUP_OPEN: u8 = 1;

/// 맨 위에 남기는 탐색기 줄의 동사와 그 묶음(묶음이 바뀌는 곳에 구분선): 열기·연결 프로그램·새로 만들기,
/// 잘라내기·복사·붙여넣기·경로로 복사, 삭제·이름 바꾸기, 속성.
/// 나머지 줄(다른 프로그램이 넣은 줄, 보내기, 공유 등)은 '더 보기'로 묶는다 (group_lines)
fn core_group(verb: &str) -> Option<u8> {
    match verb {
        "open" | "openas" | "new" | "newfolder" => Some(GROUP_OPEN),
        "cut" | "copy" | "paste" | "copyaspath" => Some(2),
        "delete" | "rename" => Some(3),
        "properties" => Some(4),
        _ => None,
    }
}
const CMIC_MASK_UNICODE: u32 = 0x0000_4000;

thread_local! {
    /// 메뉴가 열려 있는 동안 "보내기"·"연결 프로그램" 같은 하위 메뉴 메시지를 셸에 전달하기 위해 보관
    static ACTIVE_MENU: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

/// 메뉴가 열려 있을 때 하위 메뉴 그리기·초기화 메시지를 셸 메뉴로 넘긴다
pub fn forward_menu_msg(msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    ACTIVE_MENU.with(|m| handle_menu_msg(m.borrow().as_ref()?, msg, wp, lp))
}

/// 하위 메뉴를 미리 채울 때도 실제로 열 때와 같은 방식으로 셸에 알린다
fn handle_menu_msg(cm: &IContextMenu, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    unsafe {
        if let Ok(cm3) = cm.cast::<IContextMenu3>() {
            let mut res = LRESULT(0);
            cm3.HandleMenuMsg2(msg, wp, lp, Some(&mut res)).ok()?;
            Some(res)
        } else if msg != WM_MENUCHAR {
            cm.cast::<IContextMenu2>().ok()?.HandleMenuMsg(msg, wp, lp).ok()?;
            Some(LRESULT(if msg == WM_INITMENUPOPUP { 0 } else { 1 }))
        } else {
            None
        }
    }
}

/// 사카두가 탐색기 메뉴 맨 위에 넣는 줄
pub enum Custom<'a> {
    Item(u32, &'a str),
    /// 하위 메뉴 (번호, 이름, 줄). 번호는 맨 위에 남길 줄인지 알아보는 데만 쓴다 (고르는 것은 안의 줄이다)
    Sub(u32, &'a str, Vec<CustomLine<'a>>),
}

/// 사카두가 넣는 하위 메뉴의 줄: (번호, 이름, 체크), 흐린 줄(번호, 이름: 고를 수 없다) 또는 구분선
pub enum CustomLine<'a> {
    Item(u32, &'a str, bool),
    Off(u32, &'a str),
    Sep,
}

pub struct Picked {
    pub id: u32,
    pub verb: String,
    /// 고른 줄의 글 (밑줄 글자·단축키를 뺀 것)
    pub label: String,
}

pub struct ShellMenu {
    cm: IContextMenu,
    menu: HMENU,
    /// 사카두 모양으로 띄울 줄과 그 아이콘. 띄울 메뉴만 읽는다 (read_lines): 복사·속성처럼 동사만 실행할 때는 읽지 않는다
    entries: Vec<crate::popup::Entry>,
    icons: Vec<crate::popup::Icon>,
    /// 아직 채우지 않은 하위 메뉴: (entries에서의 자리, Windows 하위 메뉴, 위 메뉴에서의 순번, 깊이). 열 때 채운다
    subs: Vec<(Vec<usize>, HMENU, u32, u32)>,
    /// 사카두가 넣은 하위 메뉴의 번호 (맨 위에 남긴다)
    custom_subs: Vec<u32>,
}

impl ShellMenu {
    pub fn new(cm: IContextMenu, extended: bool, custom: &[Custom]) -> Result<ShellMenu> {
        unsafe {
            let menu = CreatePopupMenu()?;
            let mut flags = CMF_NORMAL | CMF_CANRENAME;
            if extended {
                flags |= CMF_EXTENDEDVERBS;
            }
            let hr = cm.QueryContextMenu(menu, 0, MENU_FIRST, MENU_LAST, flags);
            if hr.is_err() {
                let _ = DestroyMenu(menu);
                return Err(hr.into());
            }
            let mut custom_subs = Vec::new();
            for (i, c) in custom.iter().enumerate() {
                match c {
                    Custom::Item(id, label) => {
                        let _ = InsertMenuW(menu, i as u32, MF_BYPOSITION | MF_STRING, *id as usize, &HSTRING::from(*label));
                    }
                    Custom::Sub(id, label, lines) => {
                        // 진짜 하위 메뉴로 넣는다: 사카두 모양 메뉴도 'Windows 메뉴로 보기'도 같은 줄과 체크를 보인다.
                        // 번호를 따로 준다 (MF_POPUP으로 넣으면 번호 자리에 메뉴 핸들이 들어간다). 메뉴를 없앨 때 함께 없어진다
                        let Ok(sub) = CreatePopupMenu() else { continue };
                        for line in lines {
                            let _ = match line {
                                CustomLine::Item(id, label, on) => AppendMenuW(sub, MF_STRING | if *on { MF_CHECKED } else { MF_UNCHECKED }, *id as usize, &HSTRING::from(*label)),
                                CustomLine::Off(id, label) => AppendMenuW(sub, MF_STRING | MF_GRAYED, *id as usize, &HSTRING::from(*label)),
                                CustomLine::Sep => AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null()),
                            };
                        }
                        let mut text = wide(label);
                        let info = MENUITEMINFOW {
                            cbSize: size_of::<MENUITEMINFOW>() as u32,
                            fMask: MIIM_ID | MIIM_SUBMENU | MIIM_STRING,
                            wID: *id,
                            hSubMenu: sub,
                            dwTypeData: PWSTR(text.as_mut_ptr()),
                            ..Default::default()
                        };
                        if InsertMenuItemW(menu, i as u32, true, &info).is_ok() {
                            custom_subs.push(*id);
                        } else {
                            let _ = DestroyMenu(sub);
                        }
                    }
                }
            }
            if !custom.is_empty() {
                let _ = InsertMenuW(menu, custom.len() as u32, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            }
            Ok(ShellMenu { cm, menu, entries: Vec::new(), icons: Vec::new(), subs: Vec::new(), custom_subs })
        }
    }

    /// 사카두 모양으로 띄울 맨 위 줄을 읽는다 (띄울 메뉴만: 오른쪽 단추를 누를 때 미리). 하위 메뉴(보내기, 연결 프로그램 등)는
    /// 채우는 데 셸 확장을 불러 오래 걸리므로(파일 하나에 10~270ms) 빈 채로 두고, 열 때 채운다 (fill_sub).
    /// 맨 위에는 사카두가 넣은 줄과 늘 쓰는 줄(core_group)만 두고, 나머지는 '더 보기' 하위 메뉴로 묶는다.
    /// 그 맨 아래에는 Windows 메뉴를 그대로 띄우는 줄: 어떤 프로그램의 줄이 사카두 모양으로 다 나오지 않아도 쓸 수 있게
    pub fn read_lines(&mut self) {
        use crate::popup::Entry;
        if !self.entries.is_empty() {
            return;
        }
        self.icons.clear();
        self.subs.clear();
        let entries = read_menu(self.menu, 0, &[], 0, &mut self.icons, &mut self.subs);
        let mut new_folder = false;
        let core: Vec<Option<u8>> = entries
            .iter()
            .enumerate()
            .map(|(k, e)| match e {
                Entry::Item(id, _) if *id >= MENU_CUSTOM => Some(GROUP_CUSTOM),
                Entry::Item(id, l) => {
                    let verb = self.verb(*id - MENU_FIRST);
                    // '새 폴더'는 여러 프로그램이 넣는다: 맨 위에는 하나만
                    if is_new_folder(&verb, &l.label) { (!std::mem::replace(&mut new_folder, true)).then_some(GROUP_OPEN) } else { core_group(&verb) }
                }
                // 하위 메뉴 줄의 명령 번호는 탐색기 메뉴에서 다시 읽는다 (subs에 적힌 순번으로)
                Entry::Sub(..) => self.subs.iter().find(|s| s.0 == [k]).and_then(|s| self.submenu_group(s.2)),
                Entry::Sep => None,
            })
            .collect();
        let (entries, moved) = group_lines(entries, &core, Entry::item(MENU_NATIVE, "Windows 메뉴로 보기"));
        // 아직 채우지 않은 하위 메뉴의 자리도 옮긴 곳으로
        for s in &mut self.subs {
            if let Some(to) = s.0.first().and_then(|k| moved.get(*k)) {
                s.0.splice(0..1, to.iter().copied());
            }
        }
        self.entries = entries;
    }

    /// 사카두 모양으로 띄운다. 'Windows 메뉴로 보기'를 고르면 같은 자리에 Windows 메뉴를 띄운다
    pub fn track(&mut self, hwnd: HWND, pt: POINT) -> Option<Picked> {
        self.read_lines();
        let ShellMenu { cm, entries, icons, subs, .. } = self;
        let mut cmd = crate::popup::show_filling(hwnd, pt, entries, false, icons, &mut |path, base| fill_sub(cm, subs, path, base));
        if cmd == MENU_NATIVE {
            ACTIVE_MENU.with(|m| *m.borrow_mut() = Some(self.cm.clone()));
            cmd = unsafe { TrackPopupMenuEx(self.menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None) }.0 as u32;
            ACTIVE_MENU.with(|m| *m.borrow_mut() = None);
        }
        if cmd == 0 {
            return None;
        }
        let verb = if cmd >= MENU_CUSTOM { String::new() } else { self.verb(cmd - MENU_FIRST) };
        // 하위 메뉴 안의 줄도 명령 번호로 찾는다
        let mut buf = [0u16; 256];
        let n = unsafe { GetMenuStringW(self.menu, cmd, Some(&mut buf), MF_BYCOMMAND) }.max(0) as usize;
        let label = crate::popup::plain(&String::from_utf16_lossy(&buf[..n.min(buf.len())]));
        Some(Picked { id: cmd, verb, label })
    }

    /// 아직 채우지 않은 하위 메뉴를 모두 채운다 (예열: 하위 메뉴의 셸 확장까지 미리 불러 둔다)
    pub fn fill_all(&mut self) {
        self.read_lines();
        while let Some(path) = self.subs.first().map(|s| s.0.clone()) {
            let base = self.icons.len() as u32;
            match fill_sub(&self.cm, &mut self.subs, &path, base) {
                Some((items, icons)) => {
                    self.icons.extend(icons);
                    if let Some(at) = crate::popup::sub_items_mut(&mut self.entries, &path) {
                        *at = items;
                    }
                }
                None => {
                    self.subs.retain(|s| s.0 != path);
                }
            }
        }
    }

    /// 이 동사의 줄을 뺀다 (압축 파일 안처럼 읽기만 하는 곳에서 잘라내기·삭제·이름 바꾸기). 남은 구분선은 정리한다
    pub fn hide_verbs(&mut self, verbs: &[&str]) {
        unsafe {
            for i in (0..GetMenuItemCount(Some(self.menu)).max(0)).rev() {
                let id = GetMenuItemID(self.menu, i);
                if (MENU_FIRST..=MENU_LAST).contains(&id) && verbs.contains(&self.verb(id - MENU_FIRST).as_str()) {
                    let _ = DeleteMenu(self.menu, i as u32, MF_BYPOSITION);
                }
            }
            // 맨 앞·맨 뒤·겹친 구분선
            // GetMenuState는 하위 메뉴면 윗바이트에 항목 수를 담아 MF_SEPARATOR 비트와 겹친다 (8~15개짜리 하위 메뉴가 구분선으로
            // 보여 지워진다): 항목 종류(fType)로 본다
            let sep = |i: i32| {
                let mut info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE, ..Default::default() };
                GetMenuItemInfoW(self.menu, i as u32, true, &mut info).is_ok() && info.fType.0 & MFT_SEPARATOR.0 != 0
            };
            let mut i = GetMenuItemCount(Some(self.menu)) - 1;
            while i >= 0 {
                let n = GetMenuItemCount(Some(self.menu));
                if sep(i) && (i == 0 || i == n - 1 || sep(i - 1)) {
                    let _ = DeleteMenu(self.menu, i as u32, MF_BYPOSITION);
                }
                i -= 1;
            }
        }
        self.entries.clear();
    }

    /// 기본 줄(굵게 보이는 '열기')의 명령 번호. 압축 파일 안의 폴더처럼 동사 이름이 없는 '열기'를 알아볼 때 쓴다
    pub fn default_id(&self) -> Option<u32> {
        let id = unsafe { GetMenuDefaultItem(self.menu, 0, GET_MENU_DEFAULT_ITEM_FLAGS(0)) };
        (id != u32::MAX).then_some(id)
    }

    fn verb(&self, offset: u32) -> String {
        let mut buf = [0u16; 128];
        let ok = unsafe { self.cm.GetCommandString(offset as usize, GCS_VERBW, None, PSTR(buf.as_mut_ptr() as *mut u8), buf.len() as u32) };
        if ok.is_ok() { util::from_wide(&buf).to_lowercase() } else { String::new() }
    }

    /// 하위 메뉴의 명령 번호는 GetMenuItemID로 읽을 수 없어 GetMenuItemInfoW로 읽는다
    fn submenu_group(&self, index: u32) -> Option<u8> {
        let mut info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_ID, ..Default::default() };
        unsafe { GetMenuItemInfoW(self.menu, index, true, &mut info) }.ok()?;
        if self.custom_subs.contains(&info.wID) {
            Some(GROUP_CUSTOM)
        } else if (MENU_FIRST..=MENU_LAST).contains(&info.wID) {
            core_group(&self.verb(info.wID - MENU_FIRST))
        } else {
            None
        }
    }

    pub fn invoke(&self, hwnd: HWND, id: u32, pt: Option<POINT>, dir: Option<&str>) -> Result<()> {
        invoke(&self.cm, hwnd, Verb::Id(id - MENU_FIRST), pt, dir)
    }

    pub fn invoke_verb(&self, hwnd: HWND, verb: &str, dir: Option<&str>) -> Result<()> {
        invoke(&self.cm, hwnd, Verb::Name(verb), None, dir)
    }
}

impl Drop for ShellMenu {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.menu);
        }
    }
}

/// 새 폴더를 만드는 줄인가: Windows의 새로 만들기 > 폴더(동사 NewFolder), 또는 다른 프로그램이 넣은
/// 이름이 꼭 '새 폴더'·'New folder'인 줄 (반디집은 동사 이름이 없거나 Windows 11 메뉴 확장의 GUID다)
pub fn is_new_folder(verb: &str, label: &str) -> bool {
    verb == "newfolder" || label.trim() == "새 폴더" || label.trim().eq_ignore_ascii_case("new folder")
}

/// 맨 위 줄을 둘로 나눈다: core에 묶음 번호가 있는 줄은 맨 위에, 나머지는 '더 보기' 하위 메뉴로. 순서는 탐색기 메뉴 그대로다.
/// 맨 위의 구분선은 탐색기 것을 버리고 묶음이 바뀌는 곳에만 둔다 (줄이 빠진 자리마다 구분선이 남지 않게).
/// '더 보기' 안은 탐색기 구분선을 그대로 쓰되 맨 앞·맨 뒤·겹친 것을 정리한다.
/// tail(Windows 메뉴로 보기)은 '더 보기'의 맨 아래에, 묶을 줄이 없으면 맨 위의 맨 아래에 둔다.
/// 돌려주는 것: 새 줄 목록, 그리고 원래 자리마다 옮겨 간 자리 (맨 위면 [k], '더 보기' 안이면 [더 보기 자리, k]. 구분선은 빈 것)
fn group_lines(entries: Vec<crate::popup::Entry>, core: &[Option<u8>], tail: crate::popup::Entry) -> (Vec<crate::popup::Entry>, Vec<Vec<usize>>) {
    use crate::popup::Entry;
    let n = entries.len();
    // usize::MAX: 새로 넣은 구분선 (원래 자리가 없다)
    let mut top: Vec<(usize, Entry)> = Vec::new();
    let mut more: Vec<(usize, Entry)> = Vec::new();
    let mut last_group = None;
    for (k, e) in entries.into_iter().enumerate() {
        match (e, core.get(k).copied().flatten()) {
            (Entry::Sep, _) => more.push((k, Entry::Sep)),
            (e, Some(group)) => {
                if last_group.is_some_and(|g| g != group) {
                    top.push((usize::MAX, Entry::Sep));
                }
                last_group = Some(group);
                top.push((k, e));
            }
            (e, None) => more.push((k, e)),
        }
    }
    more.dedup_by(|b, a| matches!((&a.1, &b.1), (Entry::Sep, Entry::Sep)));
    if matches!(more.first(), Some((_, Entry::Sep))) {
        more.remove(0);
    }
    if matches!(more.last(), Some((_, Entry::Sep))) {
        more.pop();
    }
    let mut moved = vec![Vec::new(); n];
    for (at, (k, e)) in top.iter().enumerate() {
        if !matches!(e, Entry::Sep) {
            moved[*k] = vec![at];
        }
    }
    let mut out: Vec<Entry> = top.into_iter().map(|(_, e)| e).collect();
    let at_more = out.len() + if out.is_empty() { 0 } else { 1 };
    for (at, (k, e)) in more.iter().enumerate() {
        if !matches!(e, Entry::Sep) {
            moved[*k] = vec![at_more, at];
        }
    }
    let mut more: Vec<Entry> = more.into_iter().map(|(_, e)| e).collect();
    if !out.is_empty() {
        out.push(Entry::Sep);
    }
    if more.is_empty() {
        out.push(tail);
    } else {
        more.push(Entry::Sep);
        more.push(tail);
        out.push(Entry::sub(&format!("{MORE_LABEL}(&{MORE_KEY})"), more));
    }
    (out, moved)
}

/// 탐색기 메뉴(HMENU)의 줄을 사카두 메뉴 줄로 읽는다: 글(밑줄 글자·단축키는 뺀다), 체크, 쓸 수 없음, 아이콘, 하위 메뉴.
/// 하위 메뉴(보내기, 연결 프로그램, 다른 프로그램의 메뉴)는 빈 채로 두고 subs에 적는다: 열 때 셸에 '열린다'고 알려 채운 뒤 읽는다 (fill_sub).
/// 프로그램이 스스로 그리는 줄 가운데 글이 없는 것은 넣지 않는다 ('Windows 메뉴로 보기'로 볼 수 있다).
/// at은 이 줄 목록의 자리 (맨 위 줄 목록에서), 그림 번호는 이미 있는 base개 뒤로 이어 붙인다
fn read_menu(menu: HMENU, depth: u32, at: &[usize], base: u32, icons: &mut Vec<crate::popup::Icon>, subs: &mut Vec<(Vec<usize>, HMENU, u32, u32)>) -> Vec<crate::popup::Entry> {
    use crate::popup::Entry;
    use sakadu::ui::menu::{MenuIcon, MenuLine};
    let mut out = Vec::new();
    let n = unsafe { GetMenuItemCount(Some(menu)) };
    for i in 0..n.max(0) as u32 {
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_BITMAP | MIIM_STRING,
            ..Default::default()
        };
        // 먼저 글 길이를 묻고, 그만큼 받을 자리를 주고 다시 읽는다
        if unsafe { GetMenuItemInfoW(menu, i, true, &mut info) }.is_err() {
            continue;
        }
        if info.fType.0 & MFT_SEPARATOR.0 != 0 {
            out.push(Entry::Sep);
            continue;
        }
        let mut buf = vec![0u16; info.cch as usize + 1];
        info.dwTypeData = PWSTR(buf.as_mut_ptr());
        info.cch = buf.len() as u32;
        if info.cch > 1 && unsafe { GetMenuItemInfoW(menu, i, true, &mut info) }.is_err() {
            continue;
        }
        let (label, key) = crate::popup::label_and_key(&util::from_wide(&buf));
        if label.trim().is_empty() {
            continue;
        }
        // 그 줄을 고르는 글자는 탐색기 메뉴가 정한 것을 그대로 쓴다 ("복사(&C)"의 C)
        let mut line = MenuLine::new(label).key(key);
        line.checked = info.fState.0 & MFS_CHECKED.0 != 0;
        line.disabled = info.fState.0 & MFS_DISABLED.0 != 0;
        if let Some(icon) = bitmap_icon(info.hbmpItem) {
            line.icon = MenuIcon::Image(base + icons.len() as u32);
            icons.push(icon);
        }
        if !info.hSubMenu.is_invalid() && depth < MENU_DEPTH {
            line.sub = true;
            subs.push(([at, &[out.len()]].concat(), info.hSubMenu, i, depth + 1));
            out.push(Entry::Sub(line, Vec::new()));
        } else if info.hSubMenu.is_invalid() {
            out.push(Entry::Item(info.wID, line));
        }
    }
    out
}

/// 하위 메뉴 path를 채운다: 셸에 '열린다'고 알린 뒤 그 줄을 읽는다. 그 안의 하위 메뉴는 다시 빈 채로 subs에 적는다.
/// 그림 번호는 base부터. 모르는 자리거나 줄이 하나도 없으면 None (그 하위 메뉴는 열리지 않는다)
fn fill_sub(cm: &IContextMenu, subs: &mut Vec<(Vec<usize>, HMENU, u32, u32)>, path: &[usize], base: u32) -> Option<(Vec<crate::popup::Entry>, Vec<crate::popup::Icon>)> {
    let k = subs.iter().position(|s| s.0 == path)?;
    let (at, menu, index, depth) = subs.remove(k);
    let _ = handle_menu_msg(cm, WM_INITMENUPOPUP, WPARAM(menu.0 as usize), LPARAM(index as isize));
    let mut icons = Vec::new();
    let items = read_menu(menu, depth, &at, base, &mut icons, subs);
    items.iter().any(|e| !matches!(e, crate::popup::Entry::Sep)).then_some((items, icons))
}

/// 메뉴 줄의 비트맵을 아이콘 픽셀(미리 곱한 BGRA)로. 비트맵이 없거나 Windows가 그리는 특별한 값(HBMMENU_*)이면 None
fn bitmap_icon(hbm: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<crate::popup::Icon> {
    let v = hbm.0 as isize;
    if (-1..=11).contains(&v) {
        return None;
    }
    let (w, h, pixels) = crate::thumbs::read_bitmap_within(hbm, 256)?;
    Some(crate::popup::Icon { w, h, pixels })
}

enum Verb<'a> {
    Id(u32),
    Name(&'a str),
}

fn invoke(cm: &IContextMenu, hwnd: HWND, verb: Verb, pt: Option<POINT>, dir: Option<&str>) -> Result<()> {
    let (verb_a, verb_w) = match verb {
        Verb::Name(v) => (v.bytes().chain(Some(0)).collect::<Vec<u8>>(), wide(v)),
        Verb::Id(_) => (Vec::new(), Vec::new()),
    };
    let dir_w = dir.map(wide);
    let mut info = CMINVOKECOMMANDINFOEX {
        cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: CMIC_MASK_UNICODE,
        hwnd,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match verb {
        Verb::Id(id) => {
            // MAKEINTRESOURCE: 하위 16비트에 명령 오프셋
            info.lpVerb = PCSTR(id as usize as *const u8);
            info.lpVerbW = PCWSTR(id as usize as *const u16);
        }
        Verb::Name(_) => {
            info.lpVerb = PCSTR(verb_a.as_ptr());
            info.lpVerbW = PCWSTR(verb_w.as_ptr());
        }
    }
    if let Some(d) = &dir_w {
        info.lpDirectoryW = PCWSTR(d.as_ptr());
    }
    if let Some(p) = pt {
        info.fMask |= CMIC_MASK_PTINVOKE;
        info.ptInvoke = p;
    }
    if key_down(VK_SHIFT) {
        info.fMask |= CMIC_MASK_SHIFT_DOWN;
    }
    if key_down(VK_CONTROL) {
        info.fMask |= CMIC_MASK_CONTROL_DOWN;
    }
    unsafe { cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO) }
}

/// 이번 실행에서 셸 메뉴를 미리 만들어 둘 파일 종류 수 (#188). 셸 메뉴를 만들 때마다 Windows의 Work Folders 확장
/// (workfoldersshell.dll)이 스레드를 하나 남기므로(우클릭 때도 같다) 끝없이 늘지 않게 묶는다
pub const MENU_WARM_TYPES: usize = 32;
/// 인터넷에서 받은 파일이라 건너뛴 경로를 기억할 수 (넘으면 그 종류는 더 해 보지 않는다)
const MENU_WARM_SKIPPED: usize = 256;

/// 셸 메뉴를 미리 만들 줄 (#188). 줄을 비우는 스레드는 다 비우면 끝난다: 메시지를 돌리지 않는 STA에
/// 셸 확장이 만든 창·객체를 붙잡아 두지 않게
struct MenuWarm {
    /// (종류, 경로)
    queue: std::collections::VecDeque<(String, String)>,
    /// 줄을 비우는 스레드가 돌고 있는지
    running: bool,
    /// 메뉴를 만들었거나 만들 차례인 종류 (소문자 확장자)
    types: std::collections::BTreeSet<String>,
    /// 인터넷에서 받은 파일이라 건너뛴 경로. 그 종류는 다음에 다른 파일로 다시 해 본다
    skipped: std::collections::BTreeSet<String>,
}

impl MenuWarm {
    const fn new() -> MenuWarm {
        MenuWarm { queue: std::collections::VecDeque::new(), running: false, types: std::collections::BTreeSet::new(), skipped: std::collections::BTreeSet::new() }
    }

    /// 아직 해 보지 않은 종류만 줄에 넣는다 (MENU_WARM_TYPES까지). 줄을 비우는 스레드를 새로 띄워야 하면 true
    fn add(&mut self, samples: Vec<(String, String)>) -> bool {
        for (ext, path) in samples {
            if self.types.len() >= MENU_WARM_TYPES {
                break;
            }
            if self.types.insert(ext.clone()) {
                self.queue.push_back((ext, path));
            }
        }
        !self.queue.is_empty() && !std::mem::replace(&mut self.running, true)
    }

    /// 다음 파일. 줄이 비었으면 None이고, 비우던 스레드는 끝난 것으로 친다 (같은 잠금 안에서)
    fn next(&mut self) -> Option<(String, String)> {
        let next = self.queue.pop_front();
        if next.is_none() {
            self.running = false;
        }
        next
    }

    /// 인터넷에서 받은 파일이라 건너뛴다: 그 종류는 만든 것으로 치지 않고 다음에 다른 파일로 다시 해 본다.
    /// 건너뛴 경로가 너무 많으면 그 종류는 그만 해 본다
    fn skip(&mut self, ext: &str, path: String) {
        if self.skipped.len() < MENU_WARM_SKIPPED {
            self.skipped.insert(path);
            self.types.remove(ext);
        }
    }
}

static MENU_WARM: std::sync::Mutex<MenuWarm> = std::sync::Mutex::new(MenuWarm::new());

fn menu_warm() -> std::sync::MutexGuard<'static, MenuWarm> {
    MENU_WARM.lock().unwrap_or_else(|e| e.into_inner())
}

/// 메뉴를 미리 만드는 스레드: 낮은 우선순위, 제 STA
fn menu_warm_thread(work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        let _com = ComInit::sta();
        work();
    });
}

/// 셸 확장 DLL을 미리 불러 두어 첫 우클릭 메뉴를 빠르게 한다.
/// 측정상 첫 메뉴 400~500ms → 예열 후 약 150ms. 낮은 우선순위 스레드에서 한 번만 실행하고,
/// 그동안 warm_menu_types로 들어온 파일이 있으면 이어서 만든다
pub fn warm_up_menus() {
    // 줄을 비우는 스레드가 이미 돌고 있으면 그 스레드가 줄을 맡는다
    let drain = !std::mem::replace(&mut menu_warm().running, true);
    menu_warm_thread(move || {
        let t = std::time::Instant::now();
        // 폴더용·파일용 확장이 다르므로 둘 다 연다
        let mut items = Vec::new();
        items.extend(known_folder(&FOLDERID_Documents));
        if let Some(w) = std::env::var_os("WINDIR") {
            items.push(format!("{}\\win.ini", w.to_string_lossy()));
        }
        for _ in 0..2 {
            for p in &items {
                if let Ok(cm) = ui_object::<IContextMenu>(HWND::default(), std::slice::from_ref(p))
                    && let Ok(mut m) = ShellMenu::new(cm, false, &[])
                {
                    m.fill_all();
                }
            }
        }
        if let Some(parent) = items.first().and_then(|d| util::parent(d))
            && let Ok(cm) = background_menu(HWND::default(), &parent)
            && let Ok(mut m) = ShellMenu::new(cm, false, &[])
        {
            m.fill_all();
        }
        crate::diag::log(|| format!("menu: warm-up done in {:?}", t.elapsed()));
        if drain {
            warm_queued_menus();
        }
    });
}

/// 줄에 든 파일의 셸 메뉴를 하나씩 만든다. 줄이 비면 끝난다 (running을 내리는 것도 같은 잠금 안에서)
fn warm_queued_menus() {
    loop {
        let next = menu_warm().next();
        let Some((ext, path)) = next else { return };
        // 인터넷에서 받은 파일은 사용자가 누르기 전에 셸 확장에 건네지 않는다
        if !crate::origin::trusted(&path) {
            crate::diag::log(|| format!("menu: warm skipped .{ext} (not trusted)"));
            menu_warm().skip(&ext, path);
            continue;
        }
        let t = std::time::Instant::now();
        if let Ok(cm) = ui_object::<IContextMenu>(HWND::default(), std::slice::from_ref(&path))
            && let Ok(mut m) = ShellMenu::new(cm, false, &[])
        {
            m.fill_all();
        }
        crate::diag::log(|| format!("menu: warmed .{ext} in {:?}", t.elapsed()));
    }
}

/// 셸 메뉴를 미리 만들었거나 만들 차례인 종류와, 받은 파일이라 건너뛴 경로 (새로 고를 때 뺀다)
pub fn menu_warm_known() -> (std::collections::BTreeSet<String>, std::collections::BTreeSet<String>) {
    let w = menu_warm();
    (w.types.clone(), w.skipped.clone())
}

/// 이 파일들((종류, 경로))의 셸 메뉴를 뒤 스레드에서 미리 만든다 (#188). 기다리지 않는다.
/// 셸 메뉴는 파일 종류마다 처음 만들 때 그 종류의 확장을 불러오느라 수백 ms 더 걸린다: 한 번 만들어 두면 본 창의
/// 첫 우클릭도 두 번째처럼 빠르다 (측정 2026-12-17: png 첫 우클릭 550~660ms → 335~360ms)
pub fn warm_menu_types(samples: Vec<(String, String)>) {
    let start = menu_warm().add(samples);
    if start {
        menu_warm_thread(warm_queued_menus);
    }
}

/// 항목에 셸 동사(copy, cut, properties 등)를 실행
pub fn invoke_verb(hwnd: HWND, paths: &[String], verb: &str) -> Result<()> {
    let cm: IContextMenu = ui_object(hwnd, paths)?;
    ShellMenu::new(cm, false, &[])?.invoke_verb(hwnd, verb, None)
}

/// 속성 창을 여는 길 (#190)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PropsWay {
    /// 여러 파일 속성 창을 바로 연다 (SHMultiFileProperties)
    Multi,
    /// 항목 하나의 속성 창을 경로로 바로 연다 (SHObjectProperties. #179, #188)
    One,
    /// 탐색기 메뉴의 '속성' (그 항목에 맞는 창: 드라이브면 드라이브 속성 창)
    Verb,
}

/// 탐색기 메뉴를 만들지 않고 속성 창을 바로 연다: 한 폴더 안의 여러 항목은 여러 파일 속성 창, 항목 하나는 그 경로의 속성 창.
/// 탐색기 메뉴는 다른 프로그램의 셸 확장까지 불러 하나에도 수백 ms가 걸렸고, 고른 항목마다 일해 2000개에 1~1.6초,
/// 느린 외장 하드에서는 훨씬 오래 걸렸다.
/// 드라이브(부모가 없다), 다른 폴더에 흩어진 것, 압축 파일 안(in_archive)은 탐색기 메뉴의 '속성'으로
pub fn properties_way(paths: &[String], in_archive: impl Fn(&str) -> bool) -> PropsWay {
    let Some(dir) = paths.first().and_then(|p| util::parent(p)) else { return PropsWay::Verb };
    let one_folder = paths.iter().all(|p| util::parent(p).is_some_and(|d| util::eq_path(&d, &dir)));
    match paths.len() {
        _ if in_archive(&paths[0]) => PropsWay::Verb,
        1 => PropsWay::One,
        _ if one_folder => PropsWay::Multi,
        _ => PropsWay::Verb,
    }
}

/// 고른 항목의 속성 창을 연다 (properties_way). Ok는 창을 띄우기 시작했다는 뜻이다 (창은 셸이 따로 띄운다)
pub fn show_properties(hwnd: HWND, paths: &[String]) -> Result<()> {
    match properties_way(paths, crate::archive::inside) {
        PropsWay::Multi => {
            let obj: IDataObject = ui_object(hwnd, paths)?;
            unsafe { SHMultiFileProperties(&obj, 0) }
        }
        PropsWay::One => {
            if unsafe { SHObjectProperties(Some(hwnd), SHOP_FILEPATH, &HSTRING::from(paths[0].as_str()), PCWSTR::null()) }.as_bool() {
                Ok(())
            } else {
                crate::diag::log(|| "properties: by path failed, using the menu verb".to_string());
                invoke_verb(hwnd, paths, "properties")
            }
        }
        PropsWay::Verb => invoke_verb(hwnd, paths, "properties"),
    }
}

// ---------- 연결 프로그램 (#179) ----------

/// '연결 프로그램'에 보일 앱 수 (그 밖은 '다른 앱 선택'에서 고른다)
pub const OPEN_WITH_MAX: usize = 24;

/// 탐색기 메뉴에 '연결 프로그램'이 없는 실행 파일 종류 (이 PC의 탐색기 메뉴로 확인했다. .pif는 바로 가기로도 걸린다)
const RUNS_ITSELF: [&str; 7] = ["exe", "com", "bat", "cmd", "scr", "scf", "pif"];

/// 탐색기 메뉴처럼 '연결 프로그램'을 두는 파일인가: 실행 파일과 바로 가기(.lnk, .url …)에는 두지 않는다.
/// 그 종류를 다른 앱에 연결하면 프로그램과 바로 가기가 더는 열리지 않는다 ('다른 앱 선택'은 늘 그 앱으로 열기를 고를 수 있다)
pub fn offers_open_with(path: &str) -> bool {
    let ext = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    !runs_itself(&ext) && !(!ext.is_empty() && is_shortcut_type(&ext))
}

fn runs_itself(ext: &str) -> bool {
    RUNS_ITSELF.contains(&ext)
}

/// 그 확장자에 연결된 종류가 바로 가기인가 (그 종류의 레지스트리 키에 IsShortcut이 있다: .lnk, .url, .appref-ms, .website …).
/// 사용자가 고른 연결(UserChoice)이 있으면 그 종류를 본다
fn is_shortcut_type(ext: &str) -> bool {
    use windows::Win32::System::Registry::{RegCloseKey, RegQueryValueExW};
    let Ok(key) = (unsafe { AssocQueryKeyW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCKEY_CLASS, &HSTRING::from(format!(".{ext}")), PCWSTR::null()) }) else {
        return false;
    };
    let found = unsafe { RegQueryValueExW(key, w!("IsShortcut"), None, None, None, None) } == ERROR_SUCCESS;
    let _ = unsafe { RegCloseKey(key) };
    found
}

/// '연결 프로그램'의 앱 하나: 보일 이름, 고른 뒤 다시 찾을 이름(실행 파일 경로나 앱 ID)과 목록에서의 자리.
/// 찾을 이름은 겹칠 수 있다 (LibreOffice가 .txt에 두 번)
#[derive(Debug, Clone)]
pub struct OpenWithApp {
    pub name: String,
    id: String,
    index: usize,
}

/// 이 파일을 열 수 있다고 Windows가 권하는 앱들: 탐색기 메뉴의 '연결 프로그램'과 같은 목록이다.
/// 등록된 연결만 읽는다 (다른 프로그램의 셸 확장을 부르지 않는다). 읽는 데 이 PC에서 70~100 ms가 걸려 (읽을 때마다)
/// 메뉴를 띄울 때 뒷줄에서 읽기 시작한다: 하위 메뉴는 줄을 가리키자마자 열리므로, 지나가기만 해도 메뉴가 멈칫하지 않게
pub struct OpenWithList(std::sync::mpsc::Receiver<Vec<OpenWithApp>>);

impl OpenWithList {
    pub fn start(path: &str) -> OpenWithList {
        let (tx, rx) = std::sync::mpsc::channel();
        let path = path.to_string();
        let _ = std::thread::Builder::new().name("open-with".into()).spawn(move || {
            let _com = ComInit::sta();
            let apps = assoc_handlers(&path)
                .iter()
                .enumerate()
                .map(|(index, h)| OpenWithApp { name: handler_text(h, true), id: handler_text(h, false), index })
                .collect();
            let _ = tx.send(apps);
        });
        OpenWithList(rx)
    }

    /// 다 읽을 때까지 기다린다 (보통 이미 다 읽었다). 2초 안에 못 읽으면 빈 목록 ('다른 앱 선택'만 남는다)
    pub fn wait(self) -> Vec<OpenWithApp> {
        self.0.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default()
    }
}

/// 확장자에 등록된 권하는 앱들 (OPEN_WITH_MAX개까지). 확장자가 없으면 빈 목록
fn assoc_handlers(path: &str) -> Vec<IAssocHandler> {
    let mut handlers = Vec::new();
    let ext = std::path::Path::new(path).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    if !ext.is_empty()
        && let Ok(list) = unsafe { SHAssocEnumHandlers(&HSTRING::from(ext), ASSOC_FILTER_RECOMMENDED) }
    {
        while handlers.len() < OPEN_WITH_MAX {
            let mut one = [None];
            let mut got = 0u32;
            if unsafe { list.Next(&mut one, Some(&mut got)) }.is_err() || got == 0 {
                break;
            }
            handlers.extend(one[0].take());
        }
    }
    handlers
}

/// 앱의 보일 이름(ui) 또는 찾을 이름. 읽지 못하면 빈 글
fn handler_text(h: &IAssocHandler, ui: bool) -> String {
    let got = unsafe { if ui { h.GetUIName() } else { h.GetName() } };
    match got {
        Ok(p) => {
            let text = unsafe { p.to_string() }.unwrap_or_default();
            unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
            text
        }
        Err(_) => String::new(),
    }
}

/// 고른 앱으로 연다. 앱 객체는 읽은 줄 밖에서 쓰지 않으므로 목록을 다시 읽어 같은 앱을 찾는다:
/// 같은 자리의 앱이 이름까지 같으면 그것, 아니면(그사이 목록이 바뀌었다) 이름이 같은 첫 앱
pub fn open_with_app(hwnd: HWND, path: &str, app: &OpenWithApp) -> Result<()> {
    let same = |h: &IAssocHandler| !app.id.is_empty() && handler_text(h, false) == app.id && handler_text(h, true) == app.name;
    let mut handlers = assoc_handlers(path);
    let k = if handlers.get(app.index).is_some_and(same) { Some(app.index) } else { handlers.iter().position(same) };
    let handler = k.map(|k| handlers.swap_remove(k)).ok_or_else(|| Error::from(E_FAIL))?;
    let obj: IDataObject = ui_object(hwnd, &[path.to_string()])?;
    unsafe { handler.Invoke(&obj) }
}

/// Windows의 '다른 앱 선택' 창 (탐색기 메뉴의 연결 프로그램 > 다른 앱 선택과 같다: 늘 이 앱으로 열기를 고를 수 있다)
pub fn open_with_dialog(hwnd: HWND, path: &str) -> Result<()> {
    let file = HSTRING::from(path);
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OPEN_AS_INFO_FLAGS(OAIF_ALLOW_REGISTRATION.0 | OAIF_REGISTER_EXT.0 | OAIF_EXEC.0),
    };
    unsafe { SHOpenWithDialog(Some(hwnd), &info) }
}

// ---------- 열기·경로 ----------

pub fn open_path(hwnd: HWND, path: &str, dir: Option<&str>) {
    let p = HSTRING::from(path);
    let d = HSTRING::from(dir.unwrap_or(""));
    unsafe { ShellExecuteW(Some(hwnd), PCWSTR::null(), &p, PCWSTR::null(), &d, SW_SHOWNORMAL) };
}

/// 셸 항목을 기본 동작('열기')으로 연다. 압축 파일 안의 파일은 셸이 임시 폴더에 풀어 연다 (탐색기와 같다)
pub fn open_default(hwnd: HWND, path: &str) -> Result<()> {
    let cm: IContextMenu = ui_object(hwnd, &[path.to_string()])?;
    let menu = ShellMenu::new(cm, false, &[])?;
    let id = menu.default_id().ok_or_else(|| Error::from(E_FAIL))?;
    menu.invoke(hwnd, id, None, None)
}

/// 바로 가기(.lnk)가 폴더를 가리키면 그 경로
pub fn shortcut_target_dir(path: &str) -> Option<String> {
    shortcut_target(path).and_then(|(target, dir)| dir.then_some(target))
}

/// 바로 가기(.lnk)가 가리키는 경로와 폴더인지
pub fn shortcut_target(path: &str) -> Option<(String, bool)> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        let mut fd = windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW::default();
        link.GetPath(&mut buf, &mut fd, 0).ok()?;
        let target = util::from_wide(&buf);
        // 링크에 저장된 대상 속성을 쓴다 (NAS 대상에 다시 물으면 꺼져 있을 때 창이 멈춘다). 속성이 비어 있는 링크만 직접 확인
        if target.is_empty() {
            return None;
        }
        let dir = if fd.dwFileAttributes != 0 { fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 } else { is_dir(&target) };
        Some((target, dir))
    }
}

/// "shell:Downloads" 같은 셸 이름을 파일 시스템 경로로
pub fn resolve_shell_path(name: &str) -> Option<String> {
    let pidl = parse_pidl(name).ok()?;
    let mut buf = [0u16; 260];
    unsafe { SHGetPathFromIDListW(pidl.0, &mut buf) }.as_bool().then(|| util::from_wide(&buf))
}

fn attributes(path: &str) -> u32 {
    unsafe { GetFileAttributesW(&HSTRING::from(path)) }
}

pub fn exists(path: &str) -> bool {
    attributes(path) != INVALID_FILE_ATTRIBUTES
}

pub fn is_dir(path: &str) -> bool {
    let a = attributes(path);
    a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_DIRECTORY.0 != 0
}

pub fn known_folder(id: &GUID) -> Option<String> {
    take_pwstr(unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?)
}

/// COM이 내준 글자(PWSTR)를 String으로 읽고 그 메모리를 돌려준다
pub fn take_pwstr(p: PWSTR) -> Option<String> {
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    s
}

/// 셸 항목의 이름 (kind: 파일 경로, 부모 안에서의 이름 등)
pub fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    take_pwstr(unsafe { item.GetDisplayName(kind) }.ok()?)
}

// ---------- 아이콘·형식 이름 ----------

fn file_info(path: &str, attrs: u32, flags: SHGFI_FLAGS) -> SHFILEINFOW {
    let mut sfi = SHFILEINFOW::default();
    unsafe {
        SHGetFileInfoW(
            &HSTRING::from(path),
            FILE_FLAGS_AND_ATTRIBUTES(attrs),
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    sfi
}

/// 표시 이름(현지화된 "다운로드", "로컬 디스크 (C:)")과 아이콘
pub fn display_info(path: &str) -> (String, i32) {
    let sfi = file_info(path, 0, SHGFI_DISPLAYNAME | SHGFI_SYSICONINDEX | SHGFI_SMALLICON);
    (util::from_wide(&sfi.szDisplayName), sfi.iIcon)
}

/// "내 PC"의 작은 아이콘 (없으면 -1)
pub fn computer_icon() -> i32 {
    let Ok(p) = parse_pidl("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}") else { return -1 };
    let mut sfi = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(p.0 as *const u16),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_PIDL | SHGFI_SYSICONINDEX | SHGFI_SMALLICON,
        )
    };
    if ok == 0 { -1 } else { sfi.iIcon }
}

/// 확장자별 형식 이름과 아이콘 (디스크 접근 없음)
pub fn type_info(ext: &str, dir: bool) -> (String, i32) {
    let (name, attrs) = if dir { ("folder".to_string(), FILE_ATTRIBUTE_DIRECTORY.0) } else { (format!("file.{ext}"), FILE_ATTRIBUTE_NORMAL.0) };
    let sfi = file_info(&name, attrs, SHGFI_TYPENAME | SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES);
    (util::from_wide(&sfi.szTypeName), sfi.iIcon)
}

/// 파일마다 아이콘이 다른 형식(exe, lnk 등)용. 디스크를 읽으므로 백그라운드에서 호출
pub fn icon_for_path(path: &str) -> i32 {
    file_info(path, 0, SHGFI_SYSICONINDEX | SHGFI_SMALLICON).iIcon
}

pub fn system_imagelist() -> HIMAGELIST {
    let mut sfi = SHFILEINFOW::default();
    let h = unsafe {
        SHGetFileInfoW(
            w!(".txt"),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
        )
    };
    HIMAGELIST(h as isize)
}

// ---------- 내 PC ----------

/// "내 PC": 주요 사용자 폴더 + 드라이브. 네트워크·광학 드라이브 때문에 느릴 수 있어 백그라운드에서 호출한다
pub fn list_computer() -> Vec<Entry> {
    let mut out: Vec<Entry> = known_places().into_iter().map(|(_, e)| e).collect();
    out.extend(list_drives());
    out
}

/// 내 PC의 주요 사용자 폴더와 그 설정 이름 (session의 places 값). 없는 폴더는 빠진다
pub fn known_places() -> Vec<(&'static str, Entry)> {
    let mut out = Vec::new();
    for (key, id) in [
        ("desktop", FOLDERID_Desktop),
        ("downloads", FOLDERID_Downloads),
        ("documents", FOLDERID_Documents),
        ("pictures", FOLDERID_Pictures),
        ("music", FOLDERID_Music),
        ("videos", FOLDERID_Videos),
    ] {
        if let Some(path) = known_folder(&id) {
            let (name, icon) = display_info(&path);
            let mut e = Entry::from_str(&name, Kind::Known);
            e.attrs = ATTR_DIR;
            e.icon = icon;
            e.target = Some(path.into());
            out.push((key, e));
        }
    }
    out
}

/// 드라이브마다 표시 이름·아이콘·종류·남은/전체 용량. 네트워크·광 드라이브는 느릴 수 있으니 백그라운드에서 부른다
pub fn list_drives() -> Vec<Entry> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u8 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i) as char);
        let h = HSTRING::from(root.as_str());
        let (name, icon) = display_info(&root);
        let mut e = Entry::from_str(&name, Kind::Drive);
        e.attrs = ATTR_DIR;
        e.icon = icon;
        e.drive_type = unsafe { GetDriveTypeW(&h) };
        let (mut free, mut total) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(&h, Some(&mut free), Some(&mut total), None) }.is_ok() {
            e.free = free;
            e.size = total;
        }
        e.target = Some(root.into());
        out.push(e);
    }
    out
}

// ---------- 파일 작업 ----------

pub enum FileOp {
    Delete { paths: Vec<String>, permanent: bool },
    Copy { paths: Vec<String>, dest: String },
    Move { paths: Vec<String>, dest: String },
    Rename { path: String, name: String },
    /// 숨기기(hide)·숨김 풀기 (#191): 셸을 거치지 않고 속성만 바꾼다 (crate::hide)
    Hide { paths: Vec<String>, hide: bool },
    /// Ctrl+Z: 기록해 둔 작업을 반대로 실행
    Undo(Undo),
}

/// 파일 작업이 끝난 뒤 창에 알리는 내용 (WM_APP_FILEOP)
#[derive(Default)]
pub struct OpReport {
    /// 새로 남길 되돌리기 기록
    pub undo: Option<Undo>,
    /// Ctrl+Z 결과
    pub undone: Option<Undone>,
    /// 잘라내기 붙여넣기 뒤처리
    pub cut: Option<CutLeft>,
    /// 내용이 바뀌었을 폴더들 (원래 자리와 놓은 자리). 창은 이 폴더를 보이는 칸을 바로 다시 읽는다
    pub dirs: Vec<String>,
    /// 옮기거나 이름을 바꾼 항목의 (원래 경로, 새 경로). 되돌리기로 옮긴 것도 넣는다 (맨 위 고정이 따라간다)
    pub moved: Vec<(String, String)>,
    /// 알림에 덧붙일 말: 바꾸지 못한 항목이 있었다 (숨기기. 셸 작업은 셸이 직접 안내 창을 띄운다)
    pub note: Option<String>,
    /// 이 작업이 도는 동안 폴더 변경 알림으로 다시 읽기를 미뤄 둔 폴더 (held_dirs). 창이 이 알림을 받으면 푼다
    pub held: Vec<String>,
    /// 창이 이 알림을 처리할 때까지 작업 중으로 센다. 그 전에 끝나면 되돌리기 기록·잘라내기 뒤처리를 잃는다
    _running: Option<RunningOp>,
}

/// 오래 걸리는 숨기기(#191)의 진행 (WM_APP_OPSTEP): "숨기는 중 1,200/5,000"
pub struct OpStep {
    pub label: &'static str,
    pub done: usize,
    pub total: usize,
}

/// 이만큼 넘게 걸리면 진행을 알리기 시작하고, 그 뒤로는 이 간격마다
const STEP_AFTER: std::time::Duration = std::time::Duration::from_millis(500);
const STEP_EVERY: std::time::Duration = std::time::Duration::from_millis(200);

/// 진행을 알릴 때인가: 시작하고 STEP_AFTER가 지났고, 지난번 알림에서 STEP_EVERY가 지났고, 아직 끝나지 않았다
fn step_due(elapsed: std::time::Duration, since_last: Option<std::time::Duration>, done: usize, total: usize) -> bool {
    done < total && elapsed >= STEP_AFTER && since_last.is_none_or(|d| d >= STEP_EVERY)
}

/// 항목 하나를 끝낼 때마다 부를 진행 알리미 (crate::hide::apply의 step). 창에 너무 자주 보내지 않는다 (step_due)
fn step_poster(owner: HWND, label: &'static str, total: usize) -> impl FnMut(usize) {
    let owner = SendHwnd(owner);
    let start = std::time::Instant::now();
    let mut last: Option<std::time::Instant> = None;
    move |done| {
        if step_due(start.elapsed(), last.map(|t| t.elapsed()), done, total) {
            last = Some(std::time::Instant::now());
            post_box(owner.get(), crate::WM_APP_OPSTEP, Box::new(OpStep { label, done, total }));
        }
    }
}

/// 잘라낸 파일을 붙여넣은 결과. 클립보드가 그대로일 때만 left로 바꾼다
pub struct CutLeft {
    /// 붙여넣을 때 클립보드 번호와 목록 (그사이 사용자가 새로 복사했는지 보는 데 씀)
    pub seq: u32,
    pub clip: Vec<String>,
    /// 아직 옮기지 못한 파일
    pub left: Vec<String>,
    /// 진행 중 목록에서 이 작업만 지우는 데 쓰는 번호
    pub id: u64,
}

/// 진행 창이 떠 있는 동안에도 UI가 멈추지 않도록 별도 STA 스레드에서 실행.
/// 끝나면 실제 결과(되돌리기 기록 등)를 창에 보낸다
pub fn spawn_file_op(hwnd: HWND, op: FileOp) {
    spawn_op(hwnd, op, None);
}

/// 잘라낸 파일(clip) 중 paths를 dest로 옮긴다. 끝나면 옮기지 못한 파일을 클립보드에 남길 수 있게 알린다
pub fn spawn_cut_paste(hwnd: HWND, paths: Vec<String>, dest: String, seq: u32, clip: Vec<String>, id: u64) {
    spawn_op(hwnd, FileOp::Move { paths, dest }, Some((seq, clip, id)));
}

/// 진행 중인 파일 작업 수. 다른 버전이 이어받으려 할 때 복사·이동 도중에 끝나지 않도록 본다
static RUNNING_OPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn file_ops_running() -> bool {
    RUNNING_OPS.load(std::sync::atomic::Ordering::SeqCst) > 0
}

struct RunningOp;
impl Drop for RunningOp {
    fn drop(&mut self) {
        RUNNING_OPS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

fn spawn_op(hwnd: HWND, op: FileOp, cut: Option<(u32, Vec<String>, u64)>) {
    let owner = SendHwnd(hwnd);
    RUNNING_OPS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let running = RunningOp;
    std::thread::spawn(move || {
        let _com = ComInit::sta();
        let mut report = OpReport { _running: Some(running), ..Default::default() };
        // 취소나 실패는 셸이 직접 안내 창을 띄우므로 여기서는 결과만 모은다
        let done = match &op {
            FileOp::Hide { paths, hide } => {
                let t = std::time::Instant::now();
                let label = if *hide { "숨기는 중" } else { "숨김 푸는 중" };
                let o = crate::hide::apply(paths, *hide, &mut step_poster(owner.get(), label, paths.len()));
                crate::diag::log(|| format!("hide: {} item(s) hide={hide} in {:?}: changed {}, already {}, failed {}", paths.len(), t.elapsed(), o.changed.len(), o.already, o.failed.len()));
                report.note = crate::hide::failed_text(&o.failed);
                report.undo = (!o.changed.is_empty()).then_some(Undo::Hidden { hide: *hide, items: o.changed });
                Vec::new()
            }
            FileOp::Undo(u) => {
                let mut undone = run_undo(owner.get(), u);
                report.moved = std::mem::take(&mut undone.moved);
                report.undone = Some(undone);
                Vec::new()
            }
            _ => run_file_op(owner.get(), &op).unwrap_or_else(|e| {
                crate::diag::log(|| format!("file op failed: {e}"));
                Vec::new()
            }),
        };
        report.dirs = op_dirs(&op, &done);
        // 숨기기와 그 되돌리기는 셸 결과가 없어 시작할 때 보류한 폴더가 곧 다시 읽을 폴더다
        if holds_reload(&op) {
            report.held = report.dirs.clone();
        }
        // 숨기기·되돌리기는 위에서 기록을 이미 만들었다 (셸이 알려 온 결과가 없다)
        if !done.is_empty() {
            (report.moved, report.undo) = crate::undo::history(&done, crate::undo::stamp);
        }
        report.cut = cut.map(|(seq, clip, id)| CutLeft { seq, left: crate::undo::not_moved(&clip, &done), clip, id });
        post_box(owner.get(), crate::WM_APP_FILEOP, Box::new(report));
    });
}

/// 작업으로 내용이 바뀌었을 폴더들: 고른 항목의 폴더, 놓은 폴더, 셸이 알려 온 결과의 폴더 (겹치면 하나만)
fn op_dirs(op: &FileOp, done: &[Done]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // 같은 폴더에서 고른 항목들은 바로 거른다. 여러 폴더에 걸쳐 있으면 앞의 경로를 매번 모두 훑지 않는다
    let mut add = |dir: String| {
        if !out.last().is_some_and(|prev| prev.eq_ignore_ascii_case(&dir)) && seen.insert(dir.to_lowercase()) {
            out.push(dir);
        }
    };
    match op {
        FileOp::Delete { paths, .. } | FileOp::Hide { paths, .. } => paths.iter().filter_map(|p| util::parent(p)).for_each(&mut add),
        FileOp::Copy { paths, dest } | FileOp::Move { paths, dest } => {
            paths.iter().filter_map(|p| util::parent(p)).for_each(&mut add);
            add(dest.clone());
        }
        FileOp::Rename { path, .. } => util::parent(path).into_iter().for_each(&mut add),
        FileOp::Undo(u) => u.dirs().into_iter().for_each(&mut add),
    }
    for d in done {
        if let Some(dir) = util::parent(d.source()) {
            add(dir);
        }
        if let Done::Renamed { to, .. } | Done::Moved { to, .. } = d
            && let Some(dir) = util::parent(to)
        {
            add(dir);
        }
    }
    out
}

/// 숨기기와 그 되돌리기는 항목마다 변경 알림이 와서, 끝났을 때만 한 번 다시 읽는다
fn holds_reload(op: &FileOp) -> bool {
    matches!(op, FileOp::Hide { .. } | FileOp::Undo(Undo::Hidden { .. }))
}

/// 작업 도중에 폴더 변경 알림으로 다시 읽지 않을 폴더
pub fn held_dirs(op: &FileOp) -> Vec<String> {
    if holds_reload(op) { op_dirs(op, &[]) } else { Vec::new() }
}

/// 기록을 반대로 실행한다. 작업 직후와 달라진 항목은 건드리지 않고, 처리하지 못한 항목은 다시 시도할 수 있게 돌려준다
fn run_undo(owner: HWND, u: &Undo) -> Undone {
    let (todo, changed) = u.verified(crate::undo::stamp);
    let mut out = Undone { changed, ..Default::default() };
    let Some(mut todo) = todo else { return out };
    // 원래 있던 폴더가 그사이 없어졌으면(폴더가 합쳐지며 옮겨진 경우 등) 다시 만든다. 만들지 못한 항목은 되돌릴 수 없으니
    // 기록에서 뺀다: 남겨 두면 Ctrl+Z가 같은 실패만 되풀이해 그보다 앞선 작업을 되돌릴 수 없다
    if let Undo::Move(moves) = &mut todo {
        let ready = |was: &str| util::parent(was).is_some_and(|d| std::fs::create_dir_all(&d).is_ok());
        let (go, lost): (Vec<_>, Vec<_>) = std::mem::take(moves).into_iter().partition(|(_, was, _)| ready(was));
        out.changed.extend(lost.into_iter().map(|(now, ..)| now));
        if go.is_empty() {
            return out;
        }
        *moves = go;
    }
    // (처리한 항목, 영영 사라져 다시 해도 소용없는 항목)
    let (handled, gone): (Vec<String>, Vec<String>) = match &todo {
        Undo::Recycle(items) => {
            let (restored, missing) = restore_from_recycle_bin(owner, items);
            out.changed.extend(missing.iter().map(|(_, was)| was.clone()));
            (restored, missing.into_iter().map(|(bin, _)| bin).collect())
        }
        // 숨김: 같은 번호의 항목이 아직 바꾼 그대로일 때만 되돌린다. 바꾸지 못한 것은 다시 시도할 수 있게 남는다
        Undo::Hidden { hide, items } => {
            let o = crate::hide::undo(items, *hide, &mut step_poster(owner, "되돌리는 중", items.len()));
            for (p, e) in &o.failed {
                crate::diag::log(|| format!("undo: could not change hidden on {p}: {e}"));
            }
            out.changed.extend(o.changed_since.iter().cloned());
            (o.changed.into_iter().map(|(p, _)| p).collect(), o.changed_since)
        }
        _ => match run_file_op(owner, &FileOp::Undo(todo.clone())) {
            Ok(done) => (done.iter().map(|d| d.source().to_string()).collect(), Vec::new()),
            Err(e) => {
                crate::diag::log(|| format!("undo failed: {e}"));
                (Vec::new(), Vec::new())
            }
        },
    };
    out.finish(&todo, &handled, &gone);
    if let Some(r) = &out.retry {
        crate::diag::log(|| format!("undo: {} item(s) left for retry: {r:?}", r.len()));
    }
    if !out.changed.is_empty() {
        crate::diag::log(|| format!("undo: left untouched (changed since): {:?}", out.changed));
    }
    out
}

/// 백그라운드 스레드의 결과를 창 메시지로 넘긴다 (창이 없으면 해제)
pub fn post_box<T>(hwnd: HWND, msg: u32, payload: Box<T>) {
    let raw = Box::into_raw(payload);
    if unsafe { PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(raw as isize)) }.is_err() {
        drop(unsafe { Box::from_raw(raw) });
    }
}

/// 뒤 스레드에서 f를 돌리고, 결과가 있으면 창 메시지로 넘긴다. com이면 그 스레드에서 COM(STA)을 켠다
pub fn spawn_post<T: 'static>(hwnd: HWND, msg: u32, com: bool, f: impl FnOnce() -> Option<T> + Send + 'static) {
    let owner = SendHwnd(hwnd);
    std::thread::spawn(move || {
        let _com = com.then(ComInit::sta);
        if let Some(payload) = f() {
            post_box(owner.get(), msg, Box::new(payload));
        }
    });
}

/// 휴지통 폴더를 열거해 기록해 둔 항목($Recycle.Bin 안 실제 파일 경로)을 찾고, 그 항목의 "복원" 동사를 실행한다.
/// 셸이 삭제 직후 알려 주는 항목은 실제 파일이라 "복원"이 없으므로 휴지통 화면의 항목으로 다시 찾아야 한다.
/// (복원한 휴지통 항목, 휴지통에 없는 항목의 원래 경로)를 돌려준다. 복원하다 실패한 항목은 어느 쪽에도 없다
fn restore_from_recycle_bin(owner: HWND, items: &[(String, String)]) -> (Vec<String>, Vec<(String, String)>) {
    let mut restored = Vec::new();
    let mut seen = Vec::new();
    if let Err(e) = restore_found(owner, items, &mut restored, &mut seen) {
        crate::diag::log(|| format!("undo: recycle bin restore stopped: {e}"));
        // 휴지통을 끝까지 보지 못했으면 없다고 단정하지 않는다 (다시 시도할 수 있게)
        return (restored, Vec::new());
    }
    let missing = items.iter().filter(|(b, _)| !seen.iter().any(|s| util::eq_path(s, b))).cloned().collect();
    (restored, missing)
}

fn restore_found(owner: HWND, items: &[(String, String)], restored: &mut Vec<String>, seen: &mut Vec<String>) -> Result<()> {
    unsafe {
        let bin: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems)?;
        let mut left = items.len();
        loop {
            let mut one = [None];
            let mut got = 0u32;
            // 읽다 실패한 것은 끝이 아니다: 끝까지 못 봤다고 알려야 아직 남은 항목을 "없다"고 단정하지 않는다
            all.Next(&mut one, Some(&mut got))?;
            if got == 0 {
                break;
            }
            let Some(it) = one[0].take() else { break };
            let path = display_name(&it, SIGDN_FILESYSPATH);
            let Some(p) = path.filter(|p| items.iter().any(|(b, _)| util::eq_path(b, p))) else { continue };
            seen.push(p.clone());
            let undelete = it
                .BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject)
                .and_then(|cm| ShellMenu::new(cm, false, &[]))
                .and_then(|m| m.invoke_verb(owner, "undelete", None));
            match undelete {
                Ok(()) => restored.push(p),
                Err(e) => crate::diag::log(|| format!("undo: restore failed for {p}: {e}")),
            }
            left -= 1;
            if left == 0 {
                break;
            }
        }
        Ok(())
    }
}

/// 실행하고 셸이 알려 준 실제 결과를 돌려준다. 중간에 취소돼도 이미 끝난 부분은 기록한다
fn run_file_op(owner: HWND, op: &FileOp) -> Result<Vec<Done>> {
    unsafe {
        let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        fo.SetOwnerWindow(owner)?;
        let sink = ComObject::new(Sink::new());
        let cookie = fo.Advise(&sink.to_interface::<IFileOperationProgressSink>())?;
        let item = |p: &str| -> Result<IShellItem> { SHCreateItemFromParsingName(&HSTRING::from(p), None) };
        let to_recycle = FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_WANTNUKEWARNING.0 | FOFX_RECYCLEONDELETE.0;
        match op {
            FileOp::Delete { paths, permanent } => {
                // 휴지통 삭제는 확인 없이(되돌릴 수 있음), 영구 삭제나 휴지통에 못 넣는 경우는 확인을 받는다
                let flags = if *permanent { FOF_WANTNUKEWARNING.0 } else { to_recycle };
                fo.SetOperationFlags(FILEOPERATION_FLAGS(flags))?;
                for p in paths {
                    fo.DeleteItem(&item(p)?, None)?;
                }
            }
            FileOp::Copy { paths, dest } | FileOp::Move { paths, dest } => {
                let copy = matches!(op, FileOp::Copy { .. });
                let same_dir = paths.iter().all(|p| util::parent(p).is_some_and(|d| util::eq_path(&d, dest)));
                if same_dir && !copy {
                    return Ok(Vec::new());
                }
                let mut flags = FOF_ALLOWUNDO.0 | FOF_NOCONFIRMMKDIR.0;
                if same_dir {
                    // 같은 폴더에 붙여넣으면 탐색기처럼 "- 복사본"을 만든다
                    flags |= FOF_RENAMEONCOLLISION.0;
                }
                fo.SetOperationFlags(FILEOPERATION_FLAGS(flags))?;
                let target = item(dest)?;
                for p in paths {
                    let it = item(p)?;
                    if copy {
                        fo.CopyItem(&it, &target, PCWSTR::null(), None)?;
                    } else {
                        fo.MoveItem(&it, &target, PCWSTR::null(), None)?;
                    }
                }
            }
            FileOp::Rename { path, name } => {
                fo.SetOperationFlags(FOF_ALLOWUNDO)?;
                fo.RenameItem(&item(path)?, &HSTRING::from(name.as_str()), None)?;
            }
            // 숨기기는 셸 파일 작업을 쓰지 않는다 (spawn_op)
            FileOp::Hide { .. } => {
                let _ = fo.Unadvise(cookie);
                return Ok(Vec::new());
            }
            FileOp::Undo(u) => match u {
                Undo::Rename { now, name, .. } => {
                    fo.SetOperationFlags(FOF_ALLOWUNDO)?;
                    fo.RenameItem(&item(now)?, &HSTRING::from(name.as_str()), None)?;
                }
                Undo::Move(moves) => {
                    fo.SetOperationFlags(FILEOPERATION_FLAGS(FOF_ALLOWUNDO.0 | FOF_NOCONFIRMMKDIR.0))?;
                    for (now, was, _) in moves {
                        let parent = util::parent(was).ok_or_else(|| Error::from(E_INVALIDARG))?;
                        fo.MoveItem(&item(now)?, &item(&parent)?, &HSTRING::from(util::file_name(was)), None)?;
                    }
                }
                Undo::Copy(paths) => {
                    fo.SetOperationFlags(FILEOPERATION_FLAGS(to_recycle))?;
                    for (p, _) in paths {
                        fo.DeleteItem(&item(p)?, None)?;
                    }
                }
                Undo::Create(p, _) => {
                    fo.SetOperationFlags(FILEOPERATION_FLAGS(to_recycle))?;
                    fo.DeleteItem(&item(p)?, None)?;
                }
                // 휴지통 복원과 숨김 되돌리기는 셸 파일 작업을 쓰지 않는다 (run_undo)
                Undo::Recycle(_) | Undo::Hidden { .. } => {}
            },
        }
        let r = fo.PerformOperations();
        let _ = fo.Unadvise(cookie);
        if let Err(e) = r {
            crate::diag::log(|| format!("file op ended early: {e}"));
        }
        Ok(sink.done.take())
    }
}

// ---------- 클립보드·드래그 ----------

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// 클립보드에 파일 목록이 있는지 (열지 않고 형식만 본다)
pub fn clipboard_has_files() -> bool {
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
    // 압축 파일 안에서 복사한 항목은 CF_HDROP 없이 셸 항목 목록만 있다
    let idlist = unsafe { RegisterClipboardFormatW(w!("Shell IDList Array")) };
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() || IsClipboardFormatAvailable(idlist).is_ok() }
}

/// 데이터 객체에 들어 있는 파일 경로 목록(CF_HDROP)
pub fn hdrop_paths(obj: &IDataObject) -> Option<Vec<String>> {
    unsafe {
        let mut med = obj.GetData(&hdrop_format()).ok()?;
        // 청한 대로 HGLOBAL로 왔는지 본다 (다른 꼴이면 공용체의 다른 칸을 핸들로 읽게 된다)
        if med.tymed != TYMED_HGLOBAL.0 as u32 {
            ReleaseStgMedium(&mut med);
            return None;
        }
        let hdrop = HDROP(med.u.hGlobal.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(hdrop, i, Some(&mut buf));
            paths.push(util::from_wide(&buf));
        }
        ReleaseStgMedium(&mut med);
        Some(paths)
    }
}

/// 데이터 객체의 파일 경로: CF_HDROP, 없으면 압축 파일 안의 항목 (압축 폴더는 CF_HDROP 대신 셸 항목 목록만 준다)
pub fn dropped_paths(obj: &IDataObject) -> Option<Vec<String>> {
    hdrop_paths(obj).or_else(|| archive_paths(obj))
}

/// 데이터 객체가 압축 파일 안의 항목만 담고 있으면 그 경로들 ("C:\자료\묶음.zip.txt"처럼 셸이 알아듣는 경로)
fn archive_paths(obj: &IDataObject) -> Option<Vec<String>> {
    unsafe {
        let items: IShellItemArray = SHCreateShellItemArrayFromDataObject(obj).ok()?;
        let n = items.GetCount().ok()?;
        let mut paths = Vec::with_capacity(n as usize);
        for i in 0..n {
            paths.push(display_name(&items.GetItemAt(i).ok()?, SIGDN_DESKTOPABSOLUTEPARSING)?);
        }
        (!paths.is_empty() && paths.iter().all(|p| crate::archive::inside(p))).then_some(paths)
    }
}

/// 진단 로그용: 셸 이동·복사는 비동기일 수 있어 잠시 뒤 경로가 있는지 기록한다
pub fn log_exists_later(what: &'static str, paths: Vec<String>) {
    if !crate::diag::enabled() || paths.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let present = paths.iter().filter(|p| std::path::Path::new(p).exists()).count();
        crate::diag::log(|| format!("{what}: {present}/{} after 1.5s (e.g. {})", paths.len(), paths[0]));
    });
}

/// 붙여넣을 때 복사인지 옮기기인지 알리는 클립보드 형식 ("Preferred DropEffect")
fn drop_effect_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

/// 클립보드의 파일 목록과 "잘라내기"였는지 여부
pub fn clipboard_files() -> Option<(Vec<String>, bool)> {
    unsafe {
        let obj = OleGetClipboard().ok()?;
        let paths = dropped_paths(&obj)?;
        let mut fmt = hdrop_format();
        fmt.cfFormat = drop_effect_format() as u16;
        let is_move = match obj.GetData(&fmt) {
            Ok(mut m) => {
                // HGLOBAL로 왔고 4바이트가 있을 때만 읽는다
                let ok = m.tymed == TYMED_HGLOBAL.0 as u32 && GlobalSize(m.u.hGlobal) >= 4;
                let p = if ok { GlobalLock(m.u.hGlobal) as *const u32 } else { std::ptr::null() };
                let v = if p.is_null() { 0 } else { p.read_unaligned() };
                if !p.is_null() {
                    let _ = GlobalUnlock(m.u.hGlobal);
                }
                ReleaseStgMedium(&mut m);
                v & DROPEFFECT_MOVE.0 != 0
            }
            Err(_) => false,
        };
        Some((paths, is_move))
    }
}

pub fn clear_clipboard() {
    unsafe {
        let _ = OleSetClipboard(None);
    }
}

/// bytes를 담은 전역 메모리 (클립보드에 넘기면 시스템이 해제한다)
fn global_bytes(bytes: &[u8]) -> Result<HGLOBAL> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(h));
            return Err(E_OUTOFMEMORY.into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        Ok(h)
    }
}

/// 클립보드를 비우고 (형식, 내용)들을 넣는다
fn set_clipboard(hwnd: HWND, items: Vec<(u32, Vec<u8>)>) -> Result<()> {
    unsafe {
        OpenClipboard(Some(hwnd))?;
        let r = EmptyClipboard().and_then(|_| {
            for (format, bytes) in items {
                let h = global_bytes(&bytes)?;
                if let Err(e) = SetClipboardData(format, Some(HANDLE(h.0))) {
                    let _ = GlobalFree(Some(h));
                    return Err(e);
                }
            }
            Ok(())
        });
        let _ = CloseClipboard();
        r
    }
}

fn utf16_bytes(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|u| u.to_le_bytes()).collect()
}

/// CF_HDROP 내용: DROPFILES 머리 + 경로들(NUL로 구분, 끝에 NUL 하나 더)
fn hdrop_bytes(paths: &[String]) -> Vec<u8> {
    let header = size_of::<DROPFILES>();
    let df = DROPFILES { pFiles: header as u32, fWide: true.into(), ..Default::default() };
    let mut bytes = unsafe { std::slice::from_raw_parts(&df as *const DROPFILES as *const u8, header) }.to_vec();
    let mut names: Vec<u16> = Vec::new();
    for p in paths {
        names.extend(p.encode_utf16());
        names.push(0);
    }
    names.push(0);
    bytes.extend(utf16_bytes(&names));
    bytes
}

/// 파일 목록을 복사(cut이면 잘라내기)한 상태로 클립보드에 넣는다. 여러 폴더에 흩어진 파일도 한 번에 붙여넣을 수 있다
pub fn set_clipboard_files(hwnd: HWND, paths: &[String], cut: bool) -> Result<()> {
    let effect = drop_effect_format();
    let value = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
    set_clipboard(hwnd, vec![(CF_HDROP.0 as u32, hdrop_bytes(paths)), (effect, value.0.to_le_bytes().to_vec())])
}

/// 고른 파일을 탐색기와 같은 셸 데이터 객체로 클립보드에 올린다 (cut이면 잘라내기).
/// 탐색기 메뉴를 만들지 않으므로 셸 확장을 부르지 않아 바로 끝난다. 앱을 닫아도 붙여넣을 수 있게 클립보드에 내용을 넘겨 둔다
pub fn put_files_on_clipboard(hwnd: HWND, paths: &[String], cut: bool) -> Result<()> {
    let obj: IDataObject = ui_object(hwnd, paths)?;
    // 탐색기와 같은 값: 복사는 복사·바로 가기, 잘라내기는 옮기기
    set_preferred_effect(&obj, if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK })?;
    unsafe {
        OleSetClipboard(&obj)?;
        OleFlushClipboard()
    }
}

/// 클립보드 내용이 바뀔 때마다 늘어나는 번호
pub fn clipboard_seq() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn set_clipboard_text(hwnd: HWND, text: &str) -> Result<()> {
    set_clipboard(hwnd, vec![(CF_UNICODETEXT.0 as u32, utf16_bytes(&wide(text)))])
}

pub fn clipboard_text(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if p.is_null() {
                return None;
            }
            // 다른 앱이 끝의 NUL 없이 넣은 글도 있을 수 있다: 할당 크기 안에서만 찾는다
            let cap = GlobalSize(HGLOBAL(h.0)) / 2;
            let len = (0..cap).take_while(|&i| *p.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        });
        let _ = CloseClipboard();
        text
    }
}

/// 데이터 객체에 "Preferred DropEffect"를 적는다 (붙여넣기·놓기 쪽이 기본 동작으로 읽는다)
fn set_preferred_effect(obj: &IDataObject, value: DROPEFFECT) -> Result<()> {
    let fmt = FORMATETC { cfFormat: drop_effect_format() as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let h = global_bytes(&value.0.to_le_bytes())?;
    let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: h }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
    unsafe {
        // fRelease: 데이터 객체가 메모리를 맡는다 (실패하면 여기서 푼다)
        if let Err(e) = obj.SetData(&fmt, &medium, true) {
            let _ = GlobalFree(Some(h));
            return Err(e);
        }
    }
    Ok(())
}

/// prefer_copy: 놓는 쪽에 기본을 복사로 알린다 (공유 폴더의 파일, #145: 옮기면 묶인 폴더 모두에서 사라진다).
/// Shift로 옮기는 것은 그대로 된다. 사카두 안에 놓을 때는 droptarget이 같은 규칙을 따로 지킨다
pub fn drag_out(hwnd: HWND, paths: &[String], prefer_copy: bool) -> Result<()> {
    let obj: IDataObject = ui_object(hwnd, paths).inspect_err(|e| crate::diag::log(|| format!("drag: data object failed: {e}")))?;
    if prefer_copy && let Err(e) = set_preferred_effect(&obj, DROPEFFECT_COPY) {
        crate::diag::log(|| format!("drag: preferred effect failed: {e}"));
    }
    // 탐색기 등 다른 앱에 놓을 때는 그쪽 규칙대로 (같은 드라이브면 이동, 다른 곳이면 복사).
    // 압축 파일 안의 항목은 꺼내 복사만 한다 (옮기면 압축 파일에서 지워진다)
    let allowed = if paths.iter().any(|p| crate::archive::inside(p)) {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK
    };
    crate::diag::log(|| format!("drag: SHDoDragDrop begin, lbutton down={}", key_down(windows::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON)));
    let r = unsafe { SHDoDragDrop(Some(hwnd), &obj, None, allowed) };
    crate::diag::log(|| format!("drag: SHDoDragDrop -> {r:?}"));
    log_exists_later("drag: sources still at original place", paths.to_vec());
    r.map(|_| ())
}

// ---------- 변경 알림 ----------

/// 폴더 변경 알림 등록. 실패하면 0
/// deep이면 그 안의 폴더들까지 (트리 보기에서 펼친 폴더가 있을 때)
pub fn watch(hwnd: HWND, dir: &str, deep: bool, msg: u32) -> u32 {
    let Ok(pidl) = parse_pidl(dir) else { return 0 };
    let entry = SHChangeNotifyEntry { pidl: pidl.0, fRecursive: deep.into() };
    unsafe {
        SHChangeNotifyRegister(
            hwnd,
            SHCNRF_ShellLevel | SHCNRF_InterruptLevel | SHCNRF_NewDelivery,
            SHCNE_ALLEVENTS.0 as i32,
            msg,
            1,
            &entry,
        )
    }
}

pub fn unwatch(id: u32) {
    if id != 0 {
        unsafe {
            let _ = SHChangeNotifyDeregister(id);
        }
    }
}

/// 칸 감시 일꾼에게 보내는 일
enum WatchCmd {
    /// 칸 p의 변경을 first_msg + p로 알린다. retry인 칸은 지난번 등록에 실패했으면 다시 시도한다 (F5)
    Set { hwnd: SendHwnd, first_msg: u32, dirs: Box<[Option<(String, bool)>; WATCH_SLOTS]>, retry: [bool; WATCH_SLOTS] },
    /// 모두 풀고 알린 뒤 끝낸다 (창을 닫을 때)
    Stop(std::sync::mpsc::Sender<()>),
}

static WATCH_TX: std::sync::Mutex<Option<std::sync::mpsc::Sender<WatchCmd>>> = std::sync::Mutex::new(None);

fn watch_send(cmd: WatchCmd) {
    let Ok(mut tx) = WATCH_TX.lock() else { return };
    let tx = tx.get_or_insert_with(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || watch_worker(rx));
        tx
    });
    let _ = tx.send(cmd);
}

/// 칸마다 감시할 폴더(없으면 None)를 맞춘다. 등록·해제는 따로 도는 일꾼이 한다:
/// 네트워크 폴더(꺼진 NAS, 잠든 스캐너 공유)에서는 오래 걸릴 수 있어 창이 기다리지 않게
/// 감시 자리 수: 칸 넷의 폴더 (0..4), 그 뒤로 칸마다 공유 공간(#145)의 공유 폴더 셋 (자리 s는 칸 s % 4)
pub const WATCH_SLOTS: usize = 16;

/// dirs: (폴더, 그 안까지 볼지)
pub fn set_watches(hwnd: HWND, first_msg: u32, dirs: [Option<(String, bool)>; WATCH_SLOTS], retry: [bool; WATCH_SLOTS]) {
    watch_send(WatchCmd::Set { hwnd: SendHwnd(hwnd), first_msg, dirs: Box::new(dirs), retry });
}

/// 감시를 모두 푼다 (창을 닫을 때). 일꾼이 등록하느라 늦으면 1초만 기다린다
pub fn stop_watches() {
    if WATCH_TX.lock().map(|t| t.is_none()).unwrap_or(true) {
        return;
    }
    let (ack, done) = std::sync::mpsc::channel();
    watch_send(WatchCmd::Stop(ack));
    let _ = done.recv_timeout(std::time::Duration::from_secs(1));
}

/// 밀린 일은 마지막 것만 맞춘다 (칸을 빠르게 옮겨 다니면 지나간 폴더는 등록하지 않는다)
fn watch_worker(rx: std::sync::mpsc::Receiver<WatchCmd>) {
    let _com = ComInit::sta();
    let mut regs: [Option<(u32, (String, bool))>; WATCH_SLOTS] = Default::default();
    while let Ok(first) = rx.recv() {
        let mut last = None;
        let mut retry = [false; WATCH_SLOTS];
        let mut stop = None;
        for cmd in std::iter::once(first).chain(rx.try_iter()) {
            match cmd {
                WatchCmd::Set { hwnd, first_msg, dirs, retry: r } => {
                    for (a, b) in retry.iter_mut().zip(r) {
                        *a |= b;
                    }
                    last = Some((hwnd, first_msg, dirs));
                }
                WatchCmd::Stop(ack) => stop = Some(ack),
            }
        }
        if let Some(ack) = stop {
            for (id, _) in regs.iter_mut().filter_map(Option::take) {
                unwatch(id);
            }
            let _ = ack.send(());
            return;
        }
        let Some((hwnd, first_msg, dirs)) = last else { continue };
        for p in 0..WATCH_SLOTS {
            let same = dirs[p].as_ref() == regs[p].as_ref().map(|(_, d)| d);
            let failed = regs[p].as_ref().is_some_and(|(id, _)| *id == 0);
            if same && !(retry[p] && failed) {
                continue;
            }
            if let Some((id, _)) = regs[p].take() {
                unwatch(id);
            }
            if let Some(d) = &dirs[p] {
                let t = std::time::Instant::now();
                // 등록에 실패해도(id 0) 기억해 두어, 같은 폴더를 오갈 때마다 다시 시도하지 않는다 (F5면 다시)
                let id = watch(hwnd.get(), &d.0, d.1, first_msg + p as u32);
                crate::diag::log(|| format!("watch: pane {p} id {id} deep {} in {:?}", d.1, t.elapsed()));
                regs[p] = Some((id, d.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use windows::Win32::System::SystemServices::{MK_CONTROL, MK_LBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS};

    fn sample(ext: &str) -> (String, String) {
        (ext.to_string(), format!("C:\\d\\a.{ext}"))
    }

    /// 셸 메뉴 미리 만들기 줄: 같은 종류는 한 번, 스레드는 하나만 띄우고 줄이 비면 끝난다 (#188)
    #[test]
    fn menu_warm_queue_takes_each_type_once() {
        let mut w = MenuWarm::new();
        assert!(w.add(vec![sample("png"), sample("png"), sample("txt")]), "첫 파일이 오면 스레드를 띄운다");
        assert_eq!(w.queue.len(), 2);
        assert!(!w.add(vec![sample("pdf"), sample("txt")]), "도는 스레드가 이어서 맡는다");
        assert_eq!(w.queue.iter().map(|(x, _)| x.as_str()).collect::<Vec<_>>(), ["png", "txt", "pdf"]);
        for _ in 0..3 {
            assert!(w.next().is_some());
        }
        assert!(w.next().is_none() && !w.running, "줄이 비면 스레드는 끝난다");
        assert!(!w.add(vec![sample("png")]), "해 본 종류는 다시 넣지 않는다");
        assert!(w.add(vec![sample("zip")]), "끝난 뒤에 새 종류가 오면 다시 띄운다");
    }

    /// 인터넷에서 받은 파일이라 건너뛴 종류는 만든 것으로 치지 않는다: 다른 파일로 다시 해 볼 수 있다 (#188)
    #[test]
    fn menu_warm_skipped_file_frees_its_type() {
        let mut w = MenuWarm::new();
        w.add(vec![sample("pdf")]);
        let (ext, path) = w.next().unwrap();
        w.skip(&ext, path.clone());
        assert!(!w.types.contains("pdf") && w.skipped.contains(&path));
        w.next();
        assert!(w.add(vec![("pdf".to_string(), "C:\\d\\b.pdf".to_string())]));
        // 건너뛴 경로가 가득 차면 그 종류는 그만 해 본다 (든 채로 둔다)
        let mut full = MenuWarm::new();
        full.skipped = (0..MENU_WARM_SKIPPED).map(|i| format!("p{i}")).collect();
        full.add(vec![sample("pdf")]);
        let (ext, path) = full.next().unwrap();
        full.skip(&ext, path);
        assert!(full.types.contains("pdf"));
    }

    #[test]
    fn menu_warm_stops_at_the_type_limit() {
        let mut w = MenuWarm::new();
        w.add((0..MENU_WARM_TYPES + 5).map(|i| sample(&format!("e{i}"))).collect());
        assert_eq!(w.types.len(), MENU_WARM_TYPES);
        assert_eq!(w.queue.len(), MENU_WARM_TYPES);
    }

    /// 한 폴더 안의 항목들(부모를 한 번만 여는 빠른 길): 데이터 객체가 고른 경로를 그대로 담고, 메뉴도 만들어지고, 없는 파일은 실패한다.
    /// 다른 폴더의 항목이 섞이면 빠른 길을 쓰지 않는다 (예전 길로 간다)
    #[test]
    fn ui_object_holds_the_chosen_paths() {
        let _com = ComInit::sta();
        let d = std::env::current_dir().unwrap().join("target").join(format!("ui-object-{}", std::process::id()));
        let sub = d.join("하위 폴더");
        std::fs::create_dir_all(&sub).unwrap();
        let mut paths: Vec<String> = ["가.txt", "b c.txt", "점.이.름"].iter().map(|n| { let p = d.join(n); std::fs::write(&p, b"x").unwrap(); p.to_string_lossy().into_owned() }).collect();
        paths.push(sub.to_string_lossy().into_owned());
        assert!(ui_object_in_one_folder::<IDataObject>(HWND::default(), &paths).is_some(), "the fast path is taken");
        let obj: IDataObject = ui_object(HWND::default(), &paths).unwrap();
        assert_eq!(dropped_paths(&obj).unwrap(), paths, "one folder");
        let menu: Result<IContextMenu> = ui_object(HWND::default(), &paths[..2]);
        assert!(menu.is_ok(), "context menu for two files");
        assert!(ui_object::<IDataObject>(HWND::default(), &[d.join("없는.txt").to_string_lossy().into_owned()]).is_err());
        let inner = sub.join("안.txt");
        std::fs::write(&inner, b"x").unwrap();
        let mixed = vec![paths[0].clone(), inner.to_string_lossy().into_owned()];
        assert!(ui_object_in_one_folder::<IDataObject>(HWND::default(), &mixed).is_none(), "two folders");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// 속성 창의 길: 한 폴더 안의 여럿만 여러 파일 속성 창, 하나·드라이브·흩어진 것·압축 파일 안은 탐색기 메뉴의 '속성'
    #[test]
    fn properties_way_picks_the_multi_file_sheet_for_one_folder() {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let plain = |_: &str| false;
        assert_eq!(properties_way(&v(&["E:\\사진\\a.jpg", "E:\\사진\\하위 폴더"]), plain), PropsWay::Multi);
        assert_eq!(properties_way(&v(&["E:\\사진\\a.jpg", "e:\\사진\\B.JPG"]), plain), PropsWay::Multi, "case");
        assert_eq!(properties_way(&v(&["\\\\nas\\공유\\a.txt", "\\\\nas\\공유\\b.txt"]), plain), PropsWay::Multi, "network");
        assert_eq!(properties_way(&v(&["E:\\사진\\a.jpg"]), plain), PropsWay::One, "one item: by its path, without the menu");
        assert_eq!(properties_way(&v(&["E:\\사진"]), plain), PropsWay::One, "one folder");
        assert_eq!(properties_way(&v(&["C:\\"]), plain), PropsWay::Verb, "one drive");
        assert_eq!(properties_way(&v(&["E:\\묶음.zip\\a.txt"]), |p: &str| p.contains(".zip\\")), PropsWay::Verb, "one item in an archive");
        assert_eq!(properties_way(&v(&["C:\\", "D:\\"]), plain), PropsWay::Verb, "drives");
        assert_eq!(properties_way(&v(&["E:\\사진\\a.jpg", "E:\\사진\\여행\\b.jpg"]), plain), PropsWay::Verb, "two folders");
        assert_eq!(properties_way(&v(&["E:\\묶음.zip\\a.txt", "E:\\묶음.zip\\b.txt"]), |p: &str| p.contains(".zip\\")), PropsWay::Verb, "archive");
        assert_eq!(properties_way(&[], plain), PropsWay::Verb);
    }

    /// 압축 파일 안의 항목도 같은 결과다 (빠른 길이든 예전 길이든): 데이터 객체가 압축 파일 안의 경로를 담고, 메뉴가 만들어진다.
    /// 시험 압축 파일은 Windows에 든 tar로 만들고, 꺼내거나 고치지 않는다 (셸 창이 뜰 수 있다).
    /// 이름은 영문이다: 영문 Windows(CI)의 tar는 인자로 받은 한글 이름을 ??로 바꿔 열지 못한다 (한글 경로는 위 시험이 본다)
    #[test]
    fn ui_object_inside_an_archive() {
        let _com = ComInit::sta();
        let d = std::env::current_dir().unwrap().join("target").join(format!("ui-object-zip-{}", std::process::id()));
        let src = d.join("src");
        std::fs::create_dir_all(src.join("folder")).unwrap();
        std::fs::write(src.join("memo.txt"), "memo").unwrap();
        std::fs::write(src.join("folder").join("in.txt"), "inside").unwrap();
        let zip = d.join("bundle.zip");
        let made = std::process::Command::new("tar").args(["-a", "-cf"]).arg(&zip).args(["memo.txt", "folder"]).current_dir(&src).status().unwrap();
        assert!(made.success());
        let z = zip.to_string_lossy().into_owned();
        let inner = vec![format!("{z}\\memo.txt"), format!("{z}\\folder")];
        let obj: IDataObject = ui_object(HWND::default(), &inner).unwrap();
        let got = dropped_paths(&obj).unwrap();
        assert!(got.len() == 2 && got.iter().zip(&inner).all(|(a, b)| util::eq_path(a, b)), "{got:?}");
        assert!(ui_object::<IContextMenu>(HWND::default(), &inner).is_ok(), "context menu inside the archive");
        drop(obj);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 압축 파일 안을 읽고, 그 안의 항목을 꺼내 복사한다 (셸 압축 폴더). 시험 압축 파일은 Windows에 든 tar로 만든다.
    /// 셸 복사 창이 잠깐 뜰 수 있어 손으로 돌린다: cargo test archive_round_trip -- --ignored
    #[test]
    #[ignore]
    fn archive_round_trip() {
        let _com = ComInit::sta();
        let dir = std::env::temp_dir().join(format!("sakadu-archive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("원본");
        std::fs::create_dir_all(src.join("폴더")).unwrap();
        std::fs::write(src.join("메모.txt"), "제주").unwrap();
        std::fs::write(src.join("폴더").join("안.txt"), "안쪽").unwrap();
        let zip = dir.join("묶음.zip");
        let made = std::process::Command::new("tar").args(["-a", "-cf"]).arg(&zip).args(["메모.txt", "폴더"]).current_dir(&src).status().unwrap();
        assert!(made.success());
        let s = |p: &std::path::Path| p.to_string_lossy().into_owned();

        let z = s(&zip);
        assert_eq!(crate::archive::archive_of(&format!("{z}\\폴더")), Some(z.clone()));
        let mut names: Vec<(String, bool)> = crate::archive::list(&z, &z).unwrap().iter().map(|e| (e.name_string(), e.is_dir())).collect();
        names.sort();
        assert_eq!(names, vec![("메모.txt".to_string(), false), ("폴더".to_string(), true)]);
        assert_eq!(crate::archive::list(&format!("{z}\\폴더"), &z).unwrap().len(), 1);
        assert_eq!(crate::archive::is_folder(&format!("{z}\\폴더")), Some(true));
        assert_eq!(crate::archive::is_folder(&format!("{z}\\메모.txt")), Some(false));

        // 끌기·클립보드의 데이터 객체는 CF_HDROP 없이 셸 항목만 준다: 압축 파일 안의 경로로 읽는다
        let inner = vec![format!("{z}\\메모.txt"), format!("{z}\\폴더")];
        let obj: IDataObject = ui_object(HWND::default(), &inner).unwrap();
        assert!(hdrop_paths(&obj).is_none());
        let got = dropped_paths(&obj).unwrap();
        assert!(got.len() == 2 && got.iter().zip(&inner).all(|(a, b)| util::eq_path(a, b)), "{got:?}");

        // 읽기만 하는 메뉴: 잘라내기·삭제 줄을 빼고 복사는 남긴다
        let cm: IContextMenu = ui_object(HWND::default(), &inner[..1]).unwrap();
        let mut menu = ShellMenu::new(cm, false, &[]).unwrap();
        let verbs = |m: &ShellMenu| -> Vec<String> {
            (0..unsafe { GetMenuItemCount(Some(m.menu)) }.max(0)).map(|i| unsafe { GetMenuItemID(m.menu, i) }).filter(|id| (MENU_FIRST..=MENU_LAST).contains(id)).map(|id| m.verb(id - MENU_FIRST)).collect()
        };
        assert!(verbs(&menu).iter().any(|v| v == "delete"), "{:?}", verbs(&menu));
        // 파일을 열 때 쓰는 기본 줄('열기')이 있다 (open_default)
        assert!(menu.default_id().is_some_and(|id| (MENU_FIRST..=MENU_LAST).contains(&id)));
        menu.hide_verbs(&["cut", "delete", "rename"]);
        let left = verbs(&menu);
        assert!(left.iter().any(|v| v == "copy") && !left.iter().any(|v| v == "delete" || v == "cut"), "{left:?}");

        let out = dir.join("꺼냄");
        std::fs::create_dir_all(&out).unwrap();
        let done = run_file_op(HWND::default(), &FileOp::Copy { paths: inner, dest: s(&out) }).unwrap();
        assert_eq!(std::fs::read_to_string(out.join("메모.txt")).unwrap(), "제주");
        assert_eq!(std::fs::read_to_string(out.join("폴더").join("안.txt")).unwrap(), "안쪽");
        assert!(!done.is_empty(), "copies out of an archive are recorded for undo");
        // 꺼내기는 복사라 압축 파일은 그대로
        assert_eq!(crate::archive::list(&z, &z).unwrap().len(), 2);
        // 빈 압축 파일은 빈 목록 (주석이 긴 빈 zip, 0으로 채운 빈 tar), 표식이 없는 가짜는 읽지 못했다고
        let mut empty_zip = vec![0x50, 0x4b, 0x05, 0x06];
        empty_zip.resize(20, 0);
        empty_zip.extend_from_slice(&2000u16.to_le_bytes());
        empty_zip.extend(std::iter::repeat_n(b'x', 2000));
        for (name, bytes, ok) in [("빈.zip", empty_zip, true), ("빈.tar", vec![0u8; 10240], true), ("가짜.zip", vec![0x5a; 4096], false)] {
            let f = s(&dir.join(name));
            std::fs::write(&f, bytes).unwrap();
            let r = crate::archive::list(&f, &f);
            assert_eq!(r.is_ok(), ok, "{name}: {r:?}");
            assert!(r.map_or(true, |v| v.is_empty()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 사카두가 넣은 하위 메뉴(정렬 기준)는 빈 곳 메뉴의 맨 위에 남고, 열면 넣은 줄·구분선·체크가 그대로 읽힌다
    #[test]
    fn a_custom_submenu_stays_on_top_with_its_checks() {
        use crate::popup::Entry;
        let _com = ComInit::sta();
        let dir = std::env::temp_dir().join(format!("sakadu-shellmenu-sub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cm = background_menu(HWND::default(), &dir.to_string_lossy()).unwrap();
        let lines = vec![
            CustomLine::Item(MENU_CUSTOM + 0x10, "이름", false),
            CustomLine::Item(MENU_CUSTOM + 0x11, "수정한 날짜", true),
            CustomLine::Sep,
            CustomLine::Item(MENU_CUSTOM + 0x20, "오름차순", true),
        ];
        let mut menu = ShellMenu::new(cm, false, &[Custom::Item(MENU_CUSTOM + 1, "추가"), Custom::Sub(MENU_CUSTOM + 2, "정렬 기준", lines)]).unwrap();
        menu.read_lines();
        assert!(matches!(&menu.entries[0], Entry::Item(id, l) if *id == MENU_CUSTOM + 1 && l.label == "추가"));
        assert!(matches!(&menu.entries[1], Entry::Sub(l, items) if l.label == "정렬 기준" && items.is_empty()), "the submenu is next to the custom line, not under 'more'");
        menu.fill_all();
        let Entry::Sub(_, items) = &menu.entries[1] else { panic!() };
        let read: Vec<(u32, &str, bool)> = items
            .iter()
            .map(|e| match e {
                Entry::Item(id, l) => (*id, l.label.as_str(), l.checked),
                _ => (0, "", false),
            })
            .collect();
        assert_eq!(read, [(MENU_CUSTOM + 0x10, "이름", false), (MENU_CUSTOM + 0x11, "수정한 날짜", true), (0, "", false), (MENU_CUSTOM + 0x20, "오름차순", true)]);
        drop(menu);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 임시 파일의 탐색기 메뉴를 창 없이 만들어 사카두 메뉴 줄로 읽는다: 이름이 있는 줄들, 사카두가 넣은 줄이 맨 위,
    /// 맨 아래는 나머지 줄을 묶은 '더 보기'이고 그 맨 아래가 'Windows 메뉴로 보기'. 맨 위는 열 줄 안팎이다.
    /// 고를 수 있는 줄의 번호는 탐색기 메뉴의 번호 범위 안이다
    #[test]
    fn explorer_menus_are_read_into_sakadu_menu_lines() {
        use crate::popup::Entry;
        let _com = ComInit::sta();
        let dir = std::env::temp_dir().join(format!("sakadu-shellmenu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("메모.txt");
        std::fs::write(&file, b"x").unwrap();
        let path = file.to_string_lossy().into_owned();
        let cm: IContextMenu = ui_object(HWND::default(), std::slice::from_ref(&path)).unwrap();
        let mut menu = ShellMenu::new(cm, false, &[Custom::Item(MENU_CUSTOM + 1, "Global에 추가")]).unwrap();
        assert!(menu.entries.is_empty(), "lines are read only for menus that are shown");
        menu.read_lines();
        let labels: Vec<&str> = menu
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::Item(_, l) | Entry::Sub(l, _) => Some(l.label.as_str()),
                Entry::Sep => None,
            })
            .collect();
        assert!((4..=12).contains(&labels.len()), "{labels:?}");
        assert_eq!(labels.first(), Some(&"Global에 추가"));
        assert_eq!(labels.last(), Some(&MORE_LABEL));
        // 맨 위에 남는 줄은 동사 이름으로 본다 (줄의 글은 Windows 표시 언어에 따라 다르다)
        let verbs: Vec<String> = menu
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::Item(id, _) if (MENU_FIRST..=MENU_LAST).contains(id) => Some(menu.verb(*id - MENU_FIRST)),
                _ => None,
            })
            .collect();
        for v in ["cut", "copy", "delete", "rename", "properties"] {
            assert!(verbs.iter().any(|x| x == v), "{v} stays on top: {verbs:?} {labels:?}");
        }
        let Some(Entry::Sub(_, more)) = menu.entries.last() else { panic!("the last line is the 'more' submenu") };
        assert!(matches!(more.last(), Some(Entry::Item(MENU_NATIVE, l)) if l.label == "Windows 메뉴로 보기"));
        assert!(more.len() >= 3, "the other explorer lines are under 'more'");
        assert!(labels.iter().all(|l| !l.trim().is_empty() && !l.contains('&') && !l.contains('\t')), "{labels:?}");
        fn ids(entries: &[Entry], out: &mut Vec<u32>) {
            for e in entries {
                match e {
                    Entry::Item(id, _) => out.push(*id),
                    Entry::Sub(_, items) => ids(items, out),
                    Entry::Sep => {}
                }
            }
        }
        // 하위 메뉴는 빈 채로 읽고, 채운 뒤에도 줄 번호와 그림 번호가 맞다
        fn empty_subs(entries: &[Entry]) -> bool {
            entries.iter().all(|e| match e {
                Entry::Sub(l, items) if l.label == MORE_LABEL => empty_subs(items),
                Entry::Sub(_, items) => items.is_empty(),
                _ => true,
            })
        }
        assert!(empty_subs(&menu.entries), "submenus are left empty until opened");
        // 채울 하위 메뉴의 자리는 묶은 뒤의 자리다
        let subs: Vec<Vec<usize>> = menu.subs.iter().map(|s| s.0.clone()).collect();
        assert!(!subs.is_empty() && subs.iter().all(|p| crate::popup::sub_items_mut(&mut menu.entries, p).is_some()), "{subs:?}");
        let top_icons = menu.icons.len();
        menu.fill_all();
        assert!(menu.subs.is_empty());
        assert!(menu.icons.len() >= top_icons);
        fn images(entries: &[Entry], out: &mut Vec<u32>) {
            for e in entries {
                if let Entry::Item(_, l) | Entry::Sub(l, _) = e
                    && let sakadu::ui::menu::MenuIcon::Image(k) = l.icon
                {
                    out.push(k);
                }
                if let Entry::Sub(_, items) = e {
                    images(items, out);
                }
            }
        }
        let mut pics = Vec::new();
        images(&menu.entries, &mut pics);
        assert!(pics.iter().all(|&k| (k as usize) < menu.icons.len()), "{pics:?} of {}", menu.icons.len());
        let mut all = Vec::new();
        ids(&menu.entries, &mut all);
        assert!(all.iter().all(|id| (MENU_FIRST..=MENU_LAST).contains(id) || *id >= MENU_CUSTOM), "{all:?}");
        drop(menu);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 맨 위에는 core인 줄만 남고 나머지는 순서대로 '더 보기' 안으로 간다. 맨 위의 구분선은 묶음이 바뀌는 곳에만 있고,
    /// 옮겨 간 자리(하위 메뉴를 채울 때 쓴다)가 새 줄 목록과 맞는다. 묶을 줄이 없으면 '더 보기'를 만들지 않는다
    #[test]
    fn other_lines_are_grouped_under_more() {
        use crate::popup::Entry;
        let label = |e: &Entry| match e {
            Entry::Item(_, l) | Entry::Sub(l, _) => l.label.clone(),
            Entry::Sep => "-".to_string(),
        };
        let labels = |v: &[Entry]| v.iter().map(label).collect::<Vec<_>>().join(" ");
        let tail = || Entry::item(MENU_NATIVE, "W");
        // 0 추가 | 1 - | 2 열기 | 3 반디집(하위) | 4 압축 | 5 - | 6 경로 복사 | 7 - | 8 보내기(하위) | 9 - | 10 잘라내기 | 11 복사 | 12 - | 13 속성
        let lines = vec![
            Entry::item(MENU_CUSTOM + 1, "추가"),
            Entry::Sep,
            Entry::item(1, "열기"),
            Entry::sub("반디집", Vec::new()),
            Entry::item(2, "압축"),
            Entry::Sep,
            Entry::item(5, "경로"),
            Entry::Sep,
            Entry::sub("보내기", Vec::new()),
            Entry::Sep,
            Entry::item(6, "잘라내기"),
            Entry::item(3, "복사"),
            Entry::Sep,
            Entry::item(4, "속성"),
        ];
        let core = [Some(0), None, Some(1), None, None, None, Some(2), None, None, None, Some(2), Some(2), None, Some(4)];
        let (out, moved) = group_lines(lines.clone(), &core, tail());
        // 경로·잘라내기·복사는 탐색기 메뉴에서 구분선으로 떨어져 있어도 같은 묶음이라 붙는다
        assert_eq!(labels(&out), "추가 - 열기 - 경로 잘라내기 복사 - 속성 - 더 보기");
        let Some(Entry::Sub(_, more)) = out.last() else { panic!() };
        assert_eq!(labels(more), "반디집 압축 - 보내기 - W");
        for (k, e) in lines.iter().enumerate() {
            let got = match moved[k].as_slice() {
                [] => None,
                [a] => Some(label(&out[*a])),
                [a, b] => match &out[*a] {
                    Entry::Sub(_, items) => Some(label(&items[*b])),
                    _ => panic!(),
                },
                _ => panic!(),
            };
            assert_eq!(got, (!matches!(e, Entry::Sep)).then(|| label(e)), "line {k}");
        }
        assert_eq!(moved[8], [10, 3], "the unfilled submenu is found at its new place");

        // 묶을 줄이 없으면 그대로, 맨 아래에 Windows 메뉴 줄
        let (out, moved) = group_lines(vec![Entry::item(1, "열기"), Entry::Sep, Entry::item(4, "속성")], &[Some(1), None, Some(4)], tail());
        assert_eq!(labels(&out), "열기 - 속성 - W");
        assert_eq!(moved, [vec![0], vec![], vec![2]]);
        // 맨 위에 남는 줄이 없어도 '더 보기'는 열린다
        let (out, moved) = group_lines(vec![Entry::item(2, "압축")], &[None], tail());
        assert_eq!(labels(&out), "더 보기");
        assert_eq!(moved, [vec![0, 0]]);
    }

    /// 숨기기의 진행은 0.5초가 지나서부터 0.2초마다, 끝난 뒤에는 알리지 않는다 (마지막 결과는 OpReport가 알린다)
    #[test]
    fn progress_is_posted_late_and_sparsely() {
        let ms = std::time::Duration::from_millis;
        assert!(!step_due(ms(100), None, 10, 100), "too early");
        assert!(step_due(ms(500), None, 10, 100));
        assert!(!step_due(ms(600), Some(ms(100)), 20, 100), "posted just now");
        assert!(step_due(ms(800), Some(ms(200)), 30, 100));
        assert!(!step_due(ms(900), None, 100, 100), "finished");
    }

    /// 작업이 끝나면 다시 읽을 폴더: 고른 항목의 폴더와 놓은 폴더, 셸이 알려 온 결과의 폴더. 대소문자만 다른 경로는 하나로
    #[test]
    fn file_ops_name_the_folders_they_changed() {
        let s = |v: &[&str]| v.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        let copy = FileOp::Copy { paths: s(&["C:\\a\\x.txt", "C:\\A\\y.txt"]), dest: "D:\\b".into() };
        assert_eq!(op_dirs(&copy, &[]), ["C:\\a", "D:\\b"]);
        let del = FileOp::Delete { paths: s(&["C:\\a\\x.txt"]), permanent: false };
        assert_eq!(op_dirs(&del, &[Done::Recycled { from: "C:\\a\\x.txt".into(), item: "C:\\$Recycle.Bin\\S\\$R1.txt".into() }]), ["C:\\a"]);
        let mv = FileOp::Move { paths: s(&["C:\\a\\x.txt"]), dest: "C:\\b".into() };
        let done = [Done::Moved { from: "C:\\a\\x.txt".into(), to: "C:\\b\\x (2).txt".into() }];
        assert_eq!(op_dirs(&mv, &done), ["C:\\a", "C:\\b"]);
        // 숨기기: 고른 항목의 폴더. 도는 동안 그 폴더는 변경 알림으로 다시 읽지 않는다
        let hide = FileOp::Hide { paths: s(&["C:\\a\\x.txt", "C:\\A\\y.txt", "D:\\b\\z"]), hide: true };
        assert_eq!(op_dirs(&hide, &[]), ["C:\\a", "D:\\b"]);
        assert_eq!(held_dirs(&hide), ["C:\\a", "D:\\b"]);
        let back = FileOp::Undo(Undo::Hidden { hide: true, items: vec![("C:\\a\\x.txt".into(), (1, 2))] });
        assert_eq!(held_dirs(&back), ["C:\\a"]);
        assert!(held_dirs(&mv).is_empty(), "shell operations do not hold reloads");
        // 떨어져 있는 같은 폴더, 소문자로 쓸 때 바이트 수가 다른 글자도 처음 경로만 남긴다
        let many = FileOp::Hide { paths: s(&["C:\\Ⱥ\\x", "D:\\다른 곳\\y", "c:\\ⱥ\\z", "D:\\다른 곳\\u"]), hide: false };
        assert_eq!(held_dirs(&many), ["C:\\Ⱥ", "D:\\다른 곳"]);
    }

    /// 여러 폴더의 파일을 담은 CF_HDROP 내용을 셸이 그대로 읽는지 (클립보드는 건드리지 않는다)
    #[test]
    fn hdrop_bytes_are_readable_by_the_shell() {
        let paths = vec!["C:\\업무\\견적서.xlsx".to_string(), "\\\\nas\\scan\\20260420_160559.pdf".to_string()];
        let h = global_bytes(&hdrop_bytes(&paths)).unwrap();
        let hdrop = HDROP(h.0);
        let read: Vec<String> = unsafe {
            (0..DragQueryFileW(hdrop, u32::MAX, None))
                .map(|i| {
                    let mut buf = vec![0u16; DragQueryFileW(hdrop, i, None) as usize + 1];
                    DragQueryFileW(hdrop, i, Some(&mut buf));
                    util::from_wide(&buf)
                })
                .collect()
        };
        unsafe {
            let _ = GlobalFree(Some(h));
        }
        assert_eq!(read, paths);
    }

    /// 같은 이름 폴더가 이미 있는 곳으로 복사·이동하면 셸이 묻지 않고 합친다. 되돌릴 때는 새로 들어간 항목만 다루고,
    /// 그 폴더에 원래 있던 파일은 그 자리에 둔다. 폴더를 통째로 복사한 것은 되돌리면 지워진다 (실제 파일로, 손으로 돌린다)
    #[test]
    #[ignore]
    fn undo_leaves_what_a_merged_folder_already_had() {
        let _com = ComInit::sta();
        let owner = HWND::default();
        let s = |p: &std::path::Path| p.to_string_lossy().into_owned();
        // (이동인지, 대상에 같은 이름 폴더가 이미 있는지)
        for (moving, merge) in [(false, true), (true, true), (false, false)] {
            let base = std::env::temp_dir().join(format!("sakadu-undo-merge-{}-{}{}", std::process::id(), moving as u8, merge as u8));
            let _ = std::fs::remove_dir_all(&base);
            let (src, dst) = (base.join("src"), base.join("dst"));
            std::fs::create_dir_all(src.join("A").join("sub")).unwrap();
            std::fs::create_dir_all(&dst).unwrap();
            std::fs::write(src.join("A").join("new.txt"), b"new").unwrap();
            std::fs::write(src.join("A").join("sub").join("deep.txt"), b"deep").unwrap();
            let old = dst.join("A").join("old.txt");
            if merge {
                std::fs::create_dir_all(dst.join("A")).unwrap();
                std::fs::write(&old, b"was here before").unwrap();
            }
            let (paths, dest) = (vec![s(&src.join("A"))], s(&dst));
            let done = run_file_op(owner, &if moving { FileOp::Move { paths, dest } } else { FileOp::Copy { paths, dest } }).unwrap();
            println!("moving {moving} merge {merge}: {done:?}");
            assert_eq!(done.iter().any(|d| matches!(d, Done::Merged { .. })), merge, "the merged folder is told apart");
            assert!(dst.join("A").join("new.txt").exists() && dst.join("A").join("sub").join("deep.txt").exists());
            assert_eq!(src.join("A").exists(), !moving);
            let u = Undo::from_done(&done, crate::undo::stamp).expect("recorded");
            // 합쳐졌으면 안에 새로 들어간 두 항목(new.txt, sub), 아니면 폴더 하나
            assert_eq!(u.len(), if merge { 2 } else { 1 }, "{u:?}");
            let out = run_undo(owner, &u);
            assert_eq!((out.done, out.changed.len(), out.retry.is_none()), (u.len(), 0, true), "{out:?}");
            assert!(!dst.join("A").join("new.txt").exists() && !dst.join("A").join("sub").exists(), "what came in is taken back");
            assert_eq!((dst.join("A").exists(), old.exists()), (merge, merge), "what was there before stays");
            assert!(src.join("A").join("new.txt").exists() && src.join("A").join("sub").join("deep.txt").exists(), "the source is whole again");
            assert!(!src.join("A").join("old.txt").exists(), "nothing of the destination came along");
            std::fs::remove_dir_all(&base).unwrap();
        }
    }

    /// 압축 파일 안의 폴더를 같은 이름 폴더가 있는 곳으로 꺼내도(원본에 파일 경로가 없다) 합친 것으로 알아보고,
    /// 되돌리면 꺼낸 것만 치우고 원래 있던 파일은 둔다 (실제 파일로, 손으로 돌린다. 압축 파일에는 쓰지 않고 읽기만 한다)
    #[test]
    #[ignore]
    fn undo_leaves_what_a_folder_from_an_archive_merged_into() {
        let _com = ComInit::sta();
        let owner = HWND::default();
        let base = std::env::temp_dir().join(format!("sakadu-undo-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (pack, dst) = (base.join("pack"), base.join("dst"));
        std::fs::create_dir_all(pack.join("A")).unwrap();
        std::fs::write(pack.join("A").join("new.txt"), b"new").unwrap();
        let zip = base.join("자료.zip");
        let made = std::process::Command::new("tar").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&pack).arg("A").status().unwrap();
        assert!(made.success());
        std::fs::create_dir_all(dst.join("A")).unwrap();
        std::fs::write(dst.join("A").join("old.txt"), b"was here before").unwrap();
        let inside = zip.join("A").to_string_lossy().into_owned();
        let done = run_file_op(owner, &FileOp::Copy { paths: vec![inside], dest: dst.to_string_lossy().into_owned() }).unwrap();
        println!("from the zip: {done:?}");
        assert!(done.iter().any(|d| matches!(d, Done::Merged { from: None, .. })), "the merged folder is told apart: {done:?}");
        assert!(dst.join("A").join("new.txt").exists());
        let u = Undo::from_done(&done, crate::undo::stamp).expect("recorded");
        let out = run_undo(owner, &u);
        assert_eq!(out.changed.len(), 0, "{out:?}");
        assert!(!dst.join("A").join("new.txt").exists(), "what came out is taken back");
        assert!(dst.join("A").join("old.txt").exists(), "what was there before stays");
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// 되돌리기 왕복: 이름 바꾸기·이동·휴지통 삭제를 실제로 하고 기록대로 되돌린다
    #[test]
    #[ignore]
    fn undo_roundtrip() {
        let _com = ComInit::sta();
        let base = std::env::temp_dir().join(format!("qp-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (src, dst) = (base.join("src"), base.join("dst"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let a = src.join("sakadu-undo-test.txt");
        std::fs::write(&a, b"hello").unwrap();
        let a_s = a.to_string_lossy().into_owned();
        let owner = HWND::default();
        let run = |op: FileOp| run_file_op(owner, &op).unwrap();
        let record = |done: &[Done]| Undo::from_done(done, crate::undo::stamp);

        let done = run(FileOp::Rename { path: a_s.clone(), name: "renamed.txt".into() });
        let u = record(&done).expect("rename recorded");
        println!("rename -> {}", u.describe());
        assert!(src.join("renamed.txt").exists());
        assert_eq!(run_undo(owner, &u).done, 1);
        assert!(a.exists(), "rename undone");

        let done = run(FileOp::Move { paths: vec![a_s.clone()], dest: dst.to_string_lossy().into_owned() });
        let u = record(&done).expect("move recorded");
        println!("move -> {}", u.describe());
        assert!(!a.exists());
        assert_eq!(run_undo(owner, &u).done, 1);
        assert!(a.exists(), "move undone");

        // 회귀: 복사한 폴더에 다른 앱이 새 자료를 넣으면 되돌려도 지우지 않고, 다시 시도할 기록도 남기지 않는다
        let folder = src.join("자료");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join("sub\\a.txt"), b"a").unwrap();
        let done = run(FileOp::Copy { paths: vec![folder.to_string_lossy().into_owned()], dest: dst.to_string_lossy().into_owned() });
        println!("copy reported {} item(s): {done:?}", done.len());
        let u = record(&done).expect("copy recorded");
        assert_eq!(u.len(), 1, "only the top folder is recorded");
        std::fs::write(dst.join("자료\\sub\\받은 자료.txt"), b"keep me").unwrap();
        let out = run_undo(owner, &u);
        assert_eq!((out.done, out.changed.len(), out.retry.is_none()), (0, 1, true));
        assert!(dst.join("자료\\sub\\받은 자료.txt").exists(), "new data kept");

        let done = run(FileOp::Delete { paths: vec![a_s.clone()], permanent: false });
        let u = record(&done).expect("recycle recorded");
        println!("recycle -> {} {:?}", u.describe(), u);
        assert!(!a.exists());
        assert_eq!(run_undo(owner, &u).done, 1);
        let t0 = Instant::now();
        while !a.exists() && t0.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let restored = a.exists();
        assert!(restored, "restored from recycle bin");

        // 회귀: 휴지통에서 그 항목이 사라졌으면(휴지통 비우기) 다시 시도할 기록으로 남기지 않는다.
        // 이 시험의 더미 파일 하나만 휴지통에서 지워 흉내 낸다 ($R 본체와 $I 정보 파일)
        let b = src.join("sakadu-undo-gone.txt");
        std::fs::write(&b, b"bye").unwrap();
        let done = run(FileOp::Delete { paths: vec![b.to_string_lossy().into_owned()], permanent: false });
        let u = record(&done).expect("recycle recorded");
        let Undo::Recycle(items) = &u else { panic!("{u:?}") };
        let bin = std::path::PathBuf::from(&items[0].0);
        let info = bin.with_file_name(bin.file_name().unwrap().to_string_lossy().replacen("$R", "$I", 1));
        std::fs::remove_file(&bin).unwrap();
        let _ = std::fs::remove_file(&info);
        let out = run_undo(owner, &u);
        assert_eq!((out.done, out.changed.len(), out.retry.is_none()), (0, 1, true), "gone item is reported, not retried");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 놓을 파일과 도착할 경로, 셸 데이터 객체와 드롭 대상
    fn prepare_drop(base: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf, IDataObject, IDropTarget) {
        let (src, dst) = (base.join("src"), base.join("dst"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let file = src.join("a.txt");
        std::fs::write(&file, b"hello").unwrap();
        let data = ui_object(HWND::default(), &[file.to_string_lossy().into_owned()]).unwrap();
        let target = folder_drop_target(HWND::default(), dst.to_str().unwrap()).unwrap();
        (file, dst.join("a.txt"), data, target)
    }

    /// 셸 복사·이동은 비동기일 수 있어 파일이 도착할 때까지 메시지를 돌리며 기다린다
    fn wait_for_drop(destination: &std::path::Path) {
        let t0 = Instant::now();
        while !destination.exists() && t0.elapsed().as_secs() < 5 {
            let mut msg = MSG::default();
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// 끌어서 놓기를 셸 드롭 대상(탐색기와 같은 것)에 맡겼을 때의 규칙: 같은 드라이브는 이동, Ctrl은 복사, Shift는 이동.
    /// 밖으로 끌어낼 때 선호 동작을 적지 않으므로 탐색기에 놓아도 이 규칙대로 된다 (파일을 실제로 만들고 옮겨 본다)
    #[test]
    #[ignore]
    fn shell_drop_follows_explorer_rule() {
        unsafe { OleInitialize(None).unwrap() };
        let none = MODIFIERKEYS_FLAGS(0);
        // (설명, 끄는 중 키, 놓을 때 키) -> (원본 남음, 대상 도착)
        let run = |label: &str, drag_keys: MODIFIERKEYS_FLAGS, drop_keys: MODIFIERKEYS_FLAGS| -> (bool, bool) {
            let base = std::env::temp_dir().join(format!("qp-rule-{}-{}", std::process::id(), label.len()));
            let _ = std::fs::remove_dir_all(&base);
            let (source, destination, data, target) = prepare_drop(&base);
            let allowed = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
            let pt = POINTL::default();
            let mut effect = allowed;
            unsafe { target.DragEnter(&data, drag_keys, pt, &mut effect).unwrap() };
            let shown = effect.0;
            let mut effect = allowed;
            unsafe { target.Drop(&data, drop_keys, pt, &mut effect).unwrap() };
            wait_for_drop(&destination);
            std::thread::sleep(std::time::Duration::from_millis(200));
            let r = (source.exists(), destination.exists());
            println!("{label}: cursor effect={shown} -> source kept={}, arrived={}", r.0, r.1);
            let _ = std::fs::remove_dir_all(&base);
            r
        };
        let same_drive = run("same drive, no keys", MK_LBUTTON, none);
        let ctrl = run("Ctrl copies", MODIFIERKEYS_FLAGS(MK_LBUTTON.0 | MK_CONTROL.0), MK_CONTROL);
        let shift = run("Shift moves", MODIFIERKEYS_FLAGS(MK_LBUTTON.0 | MK_SHIFT.0), MK_SHIFT);
        assert_eq!(same_drive, (false, true), "same drive moves");
        assert_eq!(ctrl, (true, true), "Ctrl copies");
        assert_eq!(shift, (false, true), "Shift moves");
    }

    /// 셸 드롭 대상에 데이터 객체를 넘기면 실제로 복사되는지 (화면 없이 실행)
    #[test]
    #[ignore]
    fn shell_drop_target_copies_file() {
        unsafe { OleInitialize(None).unwrap() };
        let base = std::env::temp_dir().join(format!("qp-drop-{}", std::process::id()));
        let (_, destination, data, target) = prepare_drop(&base);
        let mut effect = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
        let pt = POINTL::default();
        unsafe { target.DragEnter(&data, MK_LBUTTON, pt, &mut effect).unwrap() };
        println!("DragEnter effect = {}", effect.0);
        let mut effect = DROPEFFECT_COPY;
        unsafe { target.Drop(&data, MK_LBUTTON, pt, &mut effect).unwrap() };
        println!("Drop effect = {}", effect.0);

        wait_for_drop(&destination);
        let copied = destination.exists();
        let _ = std::fs::remove_dir_all(&base);
        assert!(copied, "drop did not copy the file");
    }

    /// 백그라운드 스레드 예열이 다른 스레드의 첫 메뉴를 빠르게 하는지
    #[test]
    #[ignore]
    fn bench_context_menu_after_warmup() {
        let folder = known_folder(&FOLDERID_Documents).unwrap();
        let f2 = folder.clone();
        let t = Instant::now();
        std::thread::spawn(move || {
            let _com = ComInit::sta();
            for _ in 0..2 {
                let cm: IContextMenu = ui_object(HWND::default(), std::slice::from_ref(&f2)).unwrap();
                drop(ShellMenu::new(cm, false, &[]).unwrap());
            }
        })
        .join()
        .unwrap();
        println!("warm-up thread {:?}", t.elapsed());
        unsafe { OleInitialize(None).unwrap() };
        for round in 1..=3 {
            let t = Instant::now();
            let cm: IContextMenu = ui_object(HWND::default(), std::slice::from_ref(&folder)).unwrap();
            drop(ShellMenu::new(cm, false, &[]).unwrap());
            println!("after warm-up round {round}: {:?}", t.elapsed());
        }
    }

    /// 실제 드래그 순서 재현: 놓기 직전 버튼이 떼어진 상태로 DragOver를 다시 부르면 이동이 일어나는지
    #[test]
    #[ignore]
    fn shell_drop_after_buttonless_dragover() {
        unsafe { OleInitialize(None).unwrap() };
        let run = |extra_dragover: bool| -> (u32, bool) {
            let base = std::env::temp_dir().join(format!("qp-drop2-{}-{extra_dragover}", std::process::id()));
            let (_, destination, data, target) = prepare_drop(&base);
            let allowed = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
            let pt = POINTL::default();
            let mut effect = allowed;
            unsafe { target.DragEnter(&data, MK_LBUTTON, pt, &mut effect).unwrap() };
            let mut effect = allowed;
            unsafe { target.DragOver(MK_LBUTTON, pt, &mut effect).unwrap() };
            let mut effect = allowed;
            if extra_dragover {
                // 기존 Drop 구현이 하던 일: 버튼 없는 상태로 DragOver를 한 번 더 부르고 그 결과를 Drop에 넘김
                unsafe { target.DragOver(MODIFIERKEYS_FLAGS(0), pt, &mut effect).unwrap() };
            }
            let before = effect.0;
            unsafe { target.Drop(&data, MODIFIERKEYS_FLAGS(0), pt, &mut effect).unwrap() };
            println!("  Drop returned effect = {}", effect.0);
            wait_for_drop(&destination);
            let moved = destination.exists();
            let _ = std::fs::remove_dir_all(&base);
            (before, moved)
        };
        let (before_old, moved_old) = run(true);
        let (before_new, moved_new) = run(false);
        println!("old order: effect passed to Drop = {before_old}, file arrived = {moved_old}");
        println!("fixed order: effect passed to Drop = {before_new}, file arrived = {moved_new}");
        assert!(moved_new);
    }

    /// 실행 파일과 바로 가기에는 '연결 프로그램'을 두지 않는다 (탐색기 메뉴와 같다: explorer_open_with_by_type).
    /// 바로 가기 종류는 레지스트리에서 읽는다 (.lnk, .url은 Windows가 늘 등록해 둔다)
    #[test]
    fn open_with_is_left_out_for_programs_and_shortcuts() {
        for path in ["C:\\a\\설치.exe", "C:\\a\\B.BAT", "C:\\a\\run.cmd", "C:\\a\\x.com", "C:\\a\\s.scr", "C:\\a\\d.scf", "C:\\a\\p.pif", "C:\\a\\링크.lnk", "C:\\a\\사이트.url"] {
            assert!(!offers_open_with(path), "{path}");
        }
        for path in ["C:\\a\\메모.txt", "C:\\a\\사진.PNG", "C:\\a\\setup.msi", "C:\\a\\script.ps1", "C:\\a\\README", "C:\\a\\이름.exe.txt"] {
            assert!(offers_open_with(path), "{path}");
        }
    }

    /// '연결 프로그램' 앱 목록을 읽는 시간과 그 이름 (#179. 이 PC에 깔린 앱에 따라 다르다)
    #[test]
    #[ignore]
    fn bench_open_with() {
        unsafe { OleInitialize(None).unwrap() };
        for file in ["a.lnk", "a.exe", "a.txt"] {
            let t = Instant::now();
            let offered = offers_open_with(file);
            println!("{file}: offered {offered} in {:?}", t.elapsed());
        }
        for round in 1..=3 {
            let t = Instant::now();
            let list = OpenWithList::start("b.png");
            let started = t.elapsed();
            let apps = list.wait();
            println!("round {round} png: start {started:?}, ready after {:?} ({} apps)", t.elapsed(), apps.len());
        }
        for file in ["a.txt", "a.png", "a.pdf", "a.zip", "a.mp4", "a"] {
            let apps = OpenWithList::start(file).wait();
            let ids: std::collections::HashSet<&str> = apps.iter().map(|a| a.id.as_str()).collect();
            println!("{file}: {} apps, {} distinct ids: {apps:?}", apps.len(), ids.len());
        }
    }

    /// 탐색기 메뉴가 종류마다 '연결 프로그램'을 두는지 (사카두 메뉴의 '연결 프로그램'을 같은 종류에만 두려고 본다)
    #[test]
    #[ignore]
    fn explorer_open_with_by_type() {
        unsafe { OleInitialize(None).unwrap() };
        let dir = std::env::temp_dir().join(format!("qp-openwith-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 2026-12-18 이 PC: '연결 프로그램'이 없는 것은 exe com bat cmd scr scf pif lnk url appref-ms website
        let names = [
            "a.txt", "a.exe", "a.lnk", "a.bat", "a.cmd", "a.url", "a.msi", "a.ps1", "a.reg", "a.scr", "a.com", "a.vbs", "a.appref-ms", "a.library-ms", "a",
            "a.cpl", "a.pif", "a.scf", "a.msc", "a.js", "a.application", "a.website", "a.jar", "a.search-ms", "a.hta", "a.wsf", "a.theme",
            "a.settingcontent-ms", "a.diagcab", "a.msp", "a.inf",
        ];
        for name in names {
            let file = dir.join(name);
            std::fs::write(&file, b"").unwrap();
            let path = file.to_string_lossy().into_owned();
            let Ok(cm) = ui_object::<IContextMenu>(HWND::default(), std::slice::from_ref(&path)) else {
                println!("{name}: no menu");
                continue;
            };
            let mut menu = ShellMenu::new(cm, false, &[]).unwrap();
            menu.read_lines();
            let labels: Vec<String> = menu
                .entries
                .iter()
                .filter_map(|e| match e {
                    crate::popup::Entry::Item(_, l) => Some(l.label.clone()),
                    crate::popup::Entry::Sub(l, _) => Some(format!("{} >", l.label)),
                    crate::popup::Entry::Sep => None,
                })
                .collect();
            println!("{name}: {labels:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 우클릭 메뉴를 만드는 단계별 시간 (처음 / 두 번째 이후)
    #[test]
    #[ignore]
    fn bench_context_menu() {
        unsafe { OleInitialize(None).unwrap() };
        let folder = known_folder(&FOLDERID_Documents).unwrap();
        let parent = util::parent(&folder).unwrap();
        for round in 1..=3 {
            let t0 = Instant::now();
            let cm: IContextMenu = ui_object(HWND::default(), std::slice::from_ref(&folder)).unwrap();
            let t1 = Instant::now();
            let menu = ShellMenu::new(cm, false, &[]).unwrap();
            let t2 = Instant::now();
            drop(menu);
            let bg = background_menu(HWND::default(), &parent).unwrap();
            let t3 = Instant::now();
            let menu = ShellMenu::new(bg, false, &[]).unwrap();
            let t4 = Instant::now();
            drop(menu);
            println!(
                "round {round}: item ui_object {:?}, item QueryContextMenu {:?} | background create {:?}, background QueryContextMenu {:?}",
                t1 - t0,
                t2 - t1,
                t3 - t2,
                t4 - t3
            );
        }
        // 플래그별 비교 (항목 메뉴)
        for (name, flags) in [("normal", CMF_NORMAL | CMF_CANRENAME), ("async", CMF_NORMAL | CMF_CANRENAME | CMF_ASYNCVERBSTATE)] {
            let mut times = Vec::new();
            for _ in 0..4 {
                let cm: IContextMenu = ui_object(HWND::default(), std::slice::from_ref(&folder)).unwrap();
                let menu = unsafe { CreatePopupMenu().unwrap() };
                let t = Instant::now();
                let _ = unsafe { cm.QueryContextMenu(menu, 0, MENU_FIRST, MENU_LAST, flags) };
                times.push(t.elapsed().as_millis());
                let count = unsafe { GetMenuItemCount(Some(menu)) };
                unsafe {
                    let _ = DestroyMenu(menu);
                }
                if times.len() == 1 {
                    println!("{name}: {count} items");
                }
            }
            println!("{name}: QueryContextMenu ms = {times:?}");
        }
    }
}

/// 새 방식(NewDelivery) 알림은 공유 메모리를 잠갔다 풀어야 해제된다
pub fn ack_notify(wp: WPARAM, lp: LPARAM) {
    unsafe {
        let lock = SHChangeNotification_Lock(HANDLE(wp.0 as *mut c_void), lp.0 as u32, None, None);
        if !lock.is_invalid() {
            let _ = SHChangeNotification_Unlock(lock);
        }
    }
}
