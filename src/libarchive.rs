//! 운영 체제에 들어 있는 libarchive를 부르는 얇은 층: 압축 파일 읽기(Reader)와 zip 쓰기(Writer). 맥과 Windows가 함께 쓴다.
//! 맥은 /usr/lib/libarchive.2.dylib, Windows 11은 System32\archiveint.dll (둘 다 그 OS의 tar 명령이 쓰는 것이다).
//! 실행 파일에 링크하지 않고 처음 쓸 때 연다: 열지 못하거나 함수가 없으면 lib()가 None이고, 부르는 쪽이 못 한다고 알린다.
//! 다른 OS(리눅스)에서는 공통 코드의 시험에만 쓴다.
//! 무엇을 읽고 쓸지(이름 규칙, 한도, 자리)는 여기에 두지 않는다: 맥의 압축 파일 안 보기는 archive_mac, 압축하기·압축 풀기는 pack

use crate::archive_path;
use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_void};
use std::io;
use std::sync::OnceLock;

/// libarchive 3의 돌려주는 값 (archive.h)
const ARCHIVE_EOF: c_int = 1;
const ARCHIVE_OK: c_int = 0;
const ARCHIVE_WARN: c_int = -20;

/// 항목의 종류 (archive_entry.h의 AE_IF*)
const AE_IFMT: u32 = 0o170000;
pub const AE_IFREG: u32 = 0o100000;
pub const AE_IFDIR: u32 = 0o040000;
pub const AE_IFLNK: u32 = 0o120000;

/// struct archive*, struct archive_entry* (안을 보지 않는 포인터)
type Ar = *mut c_void;
type En = *mut c_void;

/// mode_t: 맥과 Windows(archive_entry.h의 __LA_MODE_T)는 16비트, 리눅스는 32비트
#[cfg(any(target_os = "macos", windows))]
type Mode = u16;
#[cfg(not(any(target_os = "macos", windows)))]
type Mode = u32;

/// 이름과 경로를 넘기는 글자: Windows는 UTF-16, 그 밖은 UTF-8
#[cfg(windows)]
type Ch = u16;
#[cfg(not(windows))]
type Ch = c_char;

type SupportFn = unsafe extern "C" fn(Ar) -> c_int;
type OpenFn = unsafe extern "C" fn(Ar, *mut c_void) -> c_int;
type WriteFn = unsafe extern "C" fn(Ar, *mut c_void, *const c_void, usize) -> isize;
type CloseFn = unsafe extern "C" fn(Ar, *mut c_void) -> c_int;

/// 읽는 압축과 묶음 형식. 모두 켜는 함수(…_all)는 쓰지 않는다: 글로 된 파일을 mtree 목록으로 잘못 알아보고
/// (그 목록은 디스크의 다른 파일을 가리켜 읽게 할 수도 있다), 어떤 압축은 PATH에서 찾은 다른 프로그램을 띄운다
const FILTERS: [&CStr; 6] = [
    c"archive_read_support_filter_gzip",
    c"archive_read_support_filter_bzip2",
    c"archive_read_support_filter_xz",
    c"archive_read_support_filter_lzma",
    c"archive_read_support_filter_zstd",
    c"archive_read_support_filter_compress",
];
const FORMATS: [&CStr; 11] = [
    c"archive_read_support_format_zip",
    c"archive_read_support_format_7zip",
    c"archive_read_support_format_tar",
    c"archive_read_support_format_rar",
    c"archive_read_support_format_rar5",
    c"archive_read_support_format_cab",
    c"archive_read_support_format_lha",
    c"archive_read_support_format_iso9660",
    c"archive_read_support_format_cpio",
    c"archive_read_support_format_xar",
    c"archive_read_support_format_empty",
];

/// 쓰는 libarchive 함수들 (C 선언 그대로. la_int64_t·time_t는 64비트)
pub struct Lib {
    read_new: unsafe extern "C" fn() -> Ar,
    /// 켤 압축·묶음 형식 (FILTERS, FORMATS 가운데 이 libarchive에 있는 것)
    filters: Vec<SupportFn>,
    formats: Vec<SupportFn>,
    format_tar: SupportFn,
    format_raw: Option<SupportFn>,
    read_options: Option<unsafe extern "C" fn(Ar, *const c_char) -> c_int>,
    open_filename: unsafe extern "C" fn(Ar, *const Ch, usize) -> c_int,
    next_header: unsafe extern "C" fn(Ar, *mut En) -> c_int,
    pathname: unsafe extern "C" fn(En) -> *const c_char,
    #[cfg(windows)]
    pathname_w: unsafe extern "C" fn(En) -> *const u16,
    /// 없을 수도 있다 (옛 libarchive)
    #[cfg(not(windows))]
    pathname_utf8: Option<unsafe extern "C" fn(En) -> *const c_char>,
    filetype: unsafe extern "C" fn(En) -> Mode,
    perm: Option<unsafe extern "C" fn(En) -> Mode>,
    size: unsafe extern "C" fn(En) -> i64,
    mtime: unsafe extern "C" fn(En) -> i64,
    hardlink: Option<unsafe extern "C" fn(En) -> *const c_char>,
    #[cfg(windows)]
    hardlink_w: Option<unsafe extern "C" fn(En) -> *const u16>,
    hardlink_is_set: Option<unsafe extern "C" fn(En) -> c_int>,
    symlink: Option<unsafe extern "C" fn(En) -> *const c_char>,
    encrypted: Option<unsafe extern "C" fn(En) -> c_int>,
    has_encrypted: Option<unsafe extern "C" fn(Ar) -> c_int>,
    filter_bytes: Option<unsafe extern "C" fn(Ar, c_int) -> i64>,
    read_data: unsafe extern "C" fn(Ar, *mut c_void, usize) -> isize,
    data_skip: unsafe extern "C" fn(Ar) -> c_int,
    read_free: unsafe extern "C" fn(Ar) -> c_int,
    error_string: unsafe extern "C" fn(Ar) -> *const c_char,
    /// zip 쓰기. 하나라도 없으면 쓰지 못한다 (읽기는 된다)
    write: Option<WriteLib>,
}

struct WriteLib {
    new: unsafe extern "C" fn() -> Ar,
    format_zip: unsafe extern "C" fn(Ar) -> c_int,
    options: unsafe extern "C" fn(Ar, *const c_char) -> c_int,
    last_block: unsafe extern "C" fn(Ar, c_int) -> c_int,
    open: unsafe extern "C" fn(Ar, *mut c_void, Option<OpenFn>, Option<WriteFn>, Option<CloseFn>) -> c_int,
    header: unsafe extern "C" fn(Ar, En) -> c_int,
    data: unsafe extern "C" fn(Ar, *const c_void, usize) -> isize,
    finish_entry: unsafe extern "C" fn(Ar) -> c_int,
    close: unsafe extern "C" fn(Ar) -> c_int,
    free: unsafe extern "C" fn(Ar) -> c_int,
    entry_new: unsafe extern "C" fn() -> En,
    entry_free: unsafe extern "C" fn(En),
    /// Windows는 …_w, 그 밖은 로케일의 글자로 받는 것 (Utf8Ctype이 UTF-8로 둔다). …_utf8은 쓰지 않는다:
    /// 맥에서는 한글을 풀어 쓴 꼴(NFD)로 바꿔 넣어, Windows에서 풀면 자모가 흩어져 보인다
    set_pathname: unsafe extern "C" fn(En, *const Ch),
    set_symlink: unsafe extern "C" fn(En, *const Ch),
    set_filetype: unsafe extern "C" fn(En, c_uint),
    set_perm: unsafe extern "C" fn(En, Mode),
    set_size: unsafe extern "C" fn(En, i64),
    set_mtime: unsafe extern "C" fn(En, i64, c_long),
}

/// libarchive (처음 쓸 때 한 번 연다. 뒷줄 여럿이 함께 불러도 한 번만). 열지 못했으면 None
pub fn lib() -> Option<&'static Lib> {
    static LOADED: OnceLock<Option<Lib>> = OnceLock::new();
    LOADED
        .get_or_init(|| {
            let Some(h) = load() else {
                crate::diag::log(|| "archive: libarchive did not load".to_string());
                return None;
            };
            // SAFETY: Lib의 형은 libarchive 3의 그 함수들의 C 선언과 같다
            let got = unsafe { resolve(h) };
            match &got {
                None => crate::diag::log(|| "archive: a libarchive function is missing".to_string()),
                Some(l) if l.write.is_none() => crate::diag::log(|| "archive: libarchive cannot write zip".to_string()),
                Some(_) => {}
            }
            got
        })
        .as_ref()
}

#[cfg(windows)]
type Handle = windows::Win32::Foundation::HMODULE;
#[cfg(not(windows))]
type Handle = *mut c_void;

/// 라이브러리를 연다. 받은 핸들은 닫지 않는다 (앱이 끝날 때까지 쓴다)
#[cfg(windows)]
fn load() -> Option<Handle> {
    use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    // SAFETY: 고정된 이름이고, System32에서만 찾는다 (앱 폴더에 누가 넣어 둔 같은 이름을 열지 않게)
    unsafe { LoadLibraryExW(windows::core::w!("archiveint.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()
}

#[cfg(not(windows))]
fn load() -> Option<Handle> {
    let path = if cfg!(target_os = "macos") { c"/usr/lib/libarchive.2.dylib" } else { c"libarchive.so.13" };
    // SAFETY: NUL로 끝나는 고정된 이름이다
    let h = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    (!h.is_null()).then_some(h)
}

/// SAFETY: h는 libarchive의 핸들이어야 한다 (기호마다 Lib의 그 칸의 형으로 읽는다)
unsafe fn resolve(h: Handle) -> Option<Lib> {
    // SAFETY: 칸마다 그 함수의 C 선언과 같은 형이다
    unsafe {
        Some(Lib {
            read_new: sym(h, c"archive_read_new")?,
            filters: FILTERS.iter().filter_map(|name| sym(h, name)).collect(),
            formats: FORMATS.iter().filter_map(|name| sym(h, name)).collect(),
            format_tar: sym(h, c"archive_read_support_format_tar")?,
            format_raw: sym(h, c"archive_read_support_format_raw"),
            read_options: sym(h, c"archive_read_set_options"),
            open_filename: sym(h, if cfg!(windows) { c"archive_read_open_filename_w" } else { c"archive_read_open_filename" })?,
            next_header: sym(h, c"archive_read_next_header")?,
            pathname: sym(h, c"archive_entry_pathname")?,
            #[cfg(windows)]
            pathname_w: sym(h, c"archive_entry_pathname_w")?,
            #[cfg(not(windows))]
            pathname_utf8: sym(h, c"archive_entry_pathname_utf8"),
            filetype: sym(h, c"archive_entry_filetype")?,
            perm: sym(h, c"archive_entry_perm"),
            size: sym(h, c"archive_entry_size")?,
            mtime: sym(h, c"archive_entry_mtime")?,
            hardlink: sym(h, c"archive_entry_hardlink"),
            #[cfg(windows)]
            hardlink_w: sym(h, c"archive_entry_hardlink_w"),
            hardlink_is_set: sym(h, c"archive_entry_hardlink_is_set"),
            symlink: sym(h, c"archive_entry_symlink"),
            encrypted: sym(h, c"archive_entry_is_encrypted"),
            has_encrypted: sym(h, c"archive_read_has_encrypted_entries"),
            filter_bytes: sym(h, c"archive_filter_bytes"),
            read_data: sym(h, c"archive_read_data")?,
            data_skip: sym(h, c"archive_read_data_skip")?,
            read_free: sym(h, c"archive_read_free")?,
            error_string: sym(h, c"archive_error_string")?,
            write: resolve_write(h),
        })
    }
}

/// SAFETY: resolve와 같다
unsafe fn resolve_write(h: Handle) -> Option<WriteLib> {
    // SAFETY: 칸마다 그 함수의 C 선언과 같은 형이다
    unsafe {
        Some(WriteLib {
            new: sym(h, c"archive_write_new")?,
            format_zip: sym(h, c"archive_write_set_format_zip")?,
            options: sym(h, c"archive_write_set_options")?,
            last_block: sym(h, c"archive_write_set_bytes_in_last_block")?,
            open: sym(h, c"archive_write_open")?,
            header: sym(h, c"archive_write_header")?,
            data: sym(h, c"archive_write_data")?,
            finish_entry: sym(h, c"archive_write_finish_entry")?,
            close: sym(h, c"archive_write_close")?,
            free: sym(h, c"archive_write_free")?,
            entry_new: sym(h, c"archive_entry_new")?,
            entry_free: sym(h, c"archive_entry_free")?,
            set_pathname: sym(h, if cfg!(windows) { c"archive_entry_copy_pathname_w" } else { c"archive_entry_set_pathname" })?,
            set_symlink: sym(h, if cfg!(windows) { c"archive_entry_copy_symlink_w" } else { c"archive_entry_set_symlink" })?,
            set_filetype: sym(h, c"archive_entry_set_filetype")?,
            set_perm: sym(h, c"archive_entry_set_perm")?,
            set_size: sym(h, c"archive_entry_set_size")?,
            set_mtime: sym(h, c"archive_entry_set_mtime")?,
        })
    }
}

/// 기호 하나를 함수 포인터로. 없으면 None
/// SAFETY: T는 그 기호의 함수 포인터 형이어야 한다
unsafe fn sym<T: Copy>(h: Handle, name: &CStr) -> Option<T> {
    debug_assert_eq!(size_of::<T>(), size_of::<*mut c_void>());
    #[cfg(windows)]
    {
        use windows::Win32::System::LibraryLoader::GetProcAddress;
        // SAFETY: NUL로 끝나는 이름이다
        let p = unsafe { GetProcAddress(h, windows::core::PCSTR(name.as_ptr().cast())) }?;
        // SAFETY: 함수 포인터끼리 바꾼다. T가 맞는 형인지는 부르는 쪽이 보장한다
        Some(unsafe { std::mem::transmute_copy(&p) })
    }
    #[cfg(not(windows))]
    {
        // SAFETY: NUL로 끝나는 이름이다
        let p = unsafe { libc::dlsym(h, name.as_ptr()) };
        // SAFETY: 함수 포인터와 데이터 포인터는 크기가 같다. T가 맞는 형인지는 부르는 쪽이 보장한다
        (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
    }
}

/// 이 줄(스레드)의 글자 집합을 UTF-8로 두는 동안. libarchive는 항목 이름을 지금 로케일의 글자로 바꾸는데, 앱의 로케일은 "C"라
/// 한글 같은 이름을 바꾸지 못하고 버린다 (이름이 비어 온다). 이 값이 사라질 때 원래대로 되돌린다.
/// Windows에서는 쓰지 않는다: 이름을 UTF-16으로 주고받는다
#[cfg(not(windows))]
struct Utf8Ctype(libc::locale_t);

#[cfg(not(windows))]
impl Utf8Ctype {
    fn set() -> Option<Utf8Ctype> {
        static LOCALE: OnceLock<usize> = OnceLock::new();
        let loc = *LOCALE.get_or_init(|| {
            for name in [c"UTF-8", c"C.UTF-8", c"en_US.UTF-8"] {
                // SAFETY: NUL로 끝나는 이름. 만든 로케일은 놓지 않는다 (앱이 끝날 때까지 여러 줄이 쓴다)
                let l = unsafe { libc::newlocale(libc::LC_CTYPE_MASK, name.as_ptr(), std::ptr::null_mut()) };
                if !l.is_null() {
                    return l as usize;
                }
            }
            crate::diag::log(|| "archive: no UTF-8 locale".to_string());
            0
        });
        // SAFETY: 위에서 만든 로케일을 이 줄에만 쓴다
        (loc != 0).then(|| Utf8Ctype(unsafe { libc::uselocale(loc as libc::locale_t) }))
    }
}

#[cfg(not(windows))]
impl Drop for Utf8Ctype {
    fn drop(&mut self) {
        // SAFETY: uselocale이 돌려준 원래 로케일로 되돌린다
        unsafe { libc::uselocale(self.0) };
    }
}

#[cfg(windows)]
struct Utf8Ctype;

#[cfg(windows)]
impl Utf8Ctype {
    fn set() -> Option<Utf8Ctype> {
        None
    }
}

/// libarchive에 넘길 꼴로 (NUL로 끝난다)
#[cfg(windows)]
fn chars(s: &str) -> Result<Vec<u16>, String> {
    if s.contains('\0') { Err(BAD_CHAR.to_string()) } else { Ok(crate::util::wide(s)) }
}
#[cfg(not(windows))]
fn chars(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| BAD_CHAR.to_string())
}
const BAD_CHAR: &str = "이름에 쓸 수 없는 글자가 있어요";

/// 항목 머리 (이름은 libarchive가 준 그대로. 다듬기 전)
pub struct Header {
    pub name: Option<String>,
    /// AE_IF* (종류를 적지 않는 형식은 0)
    pub kind: u32,
    pub perm: u32,
    pub size: u64,
    /// 1970년부터의 초 (모르면 0)
    pub mtime: i64,
    /// 하드 링크면 가리키는 항목의 이름 (내용이 없다. 이름을 읽지 못했으면 빈 글자)
    pub hardlink: Option<String>,
    /// 심볼릭 링크면 가리키는 곳
    pub symlink: Option<String>,
    /// 암호가 걸렸다 (내용을 읽을 수 없다)
    pub locked: bool,
}

/// NUL로 끝나는 글을 복사한다 (UTF-8이 아닌 바이트는 바꿔 읽는다)
/// SAFETY: p는 NULL이거나 NUL로 끝나는 글이어야 한다
unsafe fn text(p: *const c_char) -> Option<String> {
    // SAFETY: 부르는 쪽이 보장한다
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// SAFETY: p는 NULL이거나 NUL로 끝나는 UTF-16이어야 한다
#[cfg(windows)]
unsafe fn wide_text(p: *const u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let p = windows::core::PCWSTR(p);
    // SAFETY: 부르는 쪽이 보장한다
    let s = unsafe { p.as_wide() };
    (!s.is_empty()).then(|| String::from_utf16_lossy(s))
}

/// 압축 파일 하나를 처음부터 차례로 읽는 것 (libarchive의 읽기 개체). 한 줄에서만 쓴다
pub struct Reader {
    lib: &'static Lib,
    a: Ar,
    /// 놓을 때(read_free)까지 UTF-8로 둔다. 필드는 drop 뒤에 사라지므로 놓은 다음에 되돌려진다
    _ctype: Option<Utf8Ctype>,
}

impl Reader {
    /// 압축 파일을 연다. 읽는 형식은 FILTERS와 FORMATS다
    pub fn open(path: &str) -> Result<Reader, String> {
        Reader::open_with(path, false)
    }

    /// raw면 묶음이 아니라 파일 하나만 누른 것("메모.txt.gz")도 연다: 이름이 "data"인 항목 하나로 나온다.
    /// 그 안이 tar면 tar로 읽고, 다른 묶음(zip을 다시 누른 것)이면 안을 보지 않고 그 파일 그대로 꺼낸다
    pub fn open_with(path: &str, raw: bool) -> Result<Reader, String> {
        let lib = lib().ok_or("libarchive를 열지 못했어요")?;
        let c = chars(path)?;
        // 이름이 UTF-8이라는 표시 없이 적힌 zip: 이름들을 먼저 훑어 어느 글자 집합인지 정한다 (한국어 Windows는 CP949로 적는다)
        let charset = archive_path::zip_charset(path);
        let ctype = Utf8Ctype::set();
        // SAFETY: 읽기 개체를 만들어 압축·묶음 형식을 켜고 파일을 연다. 열지 못하면 그 개체를 바로 놓는다
        unsafe {
            let a = (lib.read_new)();
            if a.is_null() {
                return Err("libarchive가 읽기를 시작하지 못했어요".to_string());
            }
            for f in &lib.filters {
                f(a);
            }
            if let (true, Some(f)) = (raw, lib.format_raw) {
                (lib.format_tar)(a);
                f(a);
            } else {
                for f in &lib.formats {
                    f(a);
                }
            }
            if let Some(options) = lib.read_options {
                if let Some(charset) = charset {
                    let opt = CString::new(format!("zip:hdrcharset={charset}")).unwrap_or_default();
                    if options(a, opt.as_ptr()) < ARCHIVE_WARN {
                        crate::diag::log(|| format!("archive: cannot read names as {charset}"));
                    }
                }
                // tar의 이름은 글자 집합을 적지 않는다: 요즘 것은 UTF-8이다 (맥은 로케일이 UTF-8이라 그대로 읽는다)
                if cfg!(windows) {
                    options(a, c"tar:hdrcharset=UTF-8".as_ptr());
                }
            }
            if (lib.open_filename)(a, c.as_ptr(), 64 * 1024) < ARCHIVE_WARN {
                let why = text((lib.error_string)(a)).unwrap_or_default();
                (lib.read_free)(a);
                return Err(why);
            }
            Ok(Reader { lib, a, _ctype: ctype })
        }
    }

    /// 다음 항목의 머리 (끝이면 None)
    pub fn next(&mut self) -> Result<Option<Header>, String> {
        let lib = self.lib;
        let mut e: En = std::ptr::null_mut();
        // SAFETY: 연 읽기 개체. 받은 항목은 다음 next_header까지 쓸 수 있고, 그 안에서 다 복사해 둔다
        unsafe {
            let r = (lib.next_header)(self.a, &mut e);
            if r == ARCHIVE_EOF {
                return Ok(None);
            }
            if (r != ARCHIVE_OK && r != ARCHIVE_WARN) || e.is_null() {
                return Err(self.error());
            }
            #[cfg(windows)]
            // 이 PC의 코드 페이지에 없는 글자는 좁은 글자로 받으면 없는 것이 된다: 이름도 링크도 UTF-16으로 받는다
            let (name, hardlink) = (wide_text((lib.pathname_w)(e)), lib.hardlink_w.and_then(|f| wide_text(f(e))));
            #[cfg(not(windows))]
            let (name, hardlink) = (lib.pathname_utf8.and_then(|f| text(f(e))), None::<String>);
            Ok(Some(Header {
                name: name.or_else(|| text((lib.pathname)(e))),
                kind: u32::from((lib.filetype)(e)) & AE_IFMT,
                perm: lib.perm.map_or(0, |f| u32::from(f(e))) & 0o7777,
                size: (lib.size)(e).max(0) as u64,
                mtime: (lib.mtime)(e),
                // 가리키는 이름을 읽지 못해도 링크라는 것은 알린다 (빈 이름): 보통 파일로 치면 빈 파일이 된다
                hardlink: hardlink.or_else(|| lib.hardlink.and_then(|f| text(f(e)))).or_else(|| lib.hardlink_is_set.is_some_and(|f| f(e) != 0).then(String::new)),
                symlink: lib.symlink.and_then(|f| text(f(e))),
                locked: lib.encrypted.is_some_and(|f| f(e) != 0),
            }))
        }
    }

    /// 지금 항목의 내용을 buf에 읽는다. 읽은 만큼 (끝이면 0)
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        // SAFETY: buf의 길이까지만 쓴다
        let n = unsafe { (self.lib.read_data)(self.a, buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 { Err(self.error()) } else { Ok(n as usize) }
    }

    /// 지금 항목의 내용을 건너뛴다
    pub fn skip(&mut self) {
        // SAFETY: 연 읽기 개체
        unsafe { (self.lib.data_skip)(self.a) };
    }

    /// 압축 파일에서 지금까지 읽은 바이트 (모르면 0). 진행을 압축 파일의 크기와 견줘 센다
    pub fn consumed(&self) -> u64 {
        // SAFETY: 연 읽기 개체. -1은 가장 바깥(파일에서 읽은 것)
        self.lib.filter_bytes.map_or(0, |f| unsafe { f(self.a, -1) }.max(0) as u64)
    }

    /// 암호가 걸린 항목이 있는지 (이름까지 암호를 건 7z는 머리를 읽다 실패한다: 그때 까닭을 가린다)
    pub fn locked(&self) -> bool {
        // SAFETY: 연 읽기 개체. 모르면 음수를 준다
        self.lib.has_encrypted.is_some_and(|f| unsafe { f(self.a) } > 0)
    }

    pub fn error(&self) -> String {
        // SAFETY: 연 읽기 개체의 마지막 오류 글 (없으면 NULL)
        unsafe { text((self.lib.error_string)(self.a)) }.unwrap_or_else(|| "알 수 없는 오류".to_string())
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: open에서 만든 개체를 한 번만 놓는다
        unsafe { (self.lib.read_free)(self.a) };
    }
}

/// zip에 넣을 항목의 머리
pub struct NewEntry<'a> {
    /// 안쪽 경로 ("자료/사진/a.jpg". 폴더도 끝의 '/' 없이)
    pub name: &'a str,
    pub kind: NewKind<'a>,
    /// 접근 권한 (유닉스 꼴 0o644 따위)
    pub perm: u32,
    /// 수정한 때 (1970년부터의 초)
    pub mtime: i64,
}

pub enum NewKind<'a> {
    Dir,
    /// 이 크기만큼 이어서 write로 적는다
    File(u64),
    /// 심볼릭 링크와 가리키는 곳
    Link(&'a str),
}

/// 쓰는 동안 libarchive가 돌려주러 오는 곳
struct Out {
    file: io::BufWriter<std::fs::File>,
    /// 파일에 쓰다 난 오류 (까닭을 그대로 알린다. libarchive는 번호를 돌려주지 않는다)
    failed: Option<io::Error>,
}

/// zip 하나를 차례로 쓴다. 이름은 늘 UTF-8이고 그렇다는 표시를 붙인다: 어느 나라의 Windows·맥에서 풀어도 이름이 깨지지 않는다
pub struct Writer {
    lib: &'static Lib,
    w: &'static WriteLib,
    a: Ar,
    /// libarchive가 이 자리를 가리키고 있다 (옮기지 않게 상자째)
    out: Box<Out>,
    _ctype: Option<Utf8Ctype>,
}

unsafe extern "C" fn write_out(_: Ar, client: *mut c_void, buf: *const c_void, len: usize) -> isize {
    use io::Write;
    // SAFETY: client는 Writer::create가 넘긴 Out이고 Writer가 살아 있는 동안만 불린다. buf는 len바이트다
    let (out, bytes) = unsafe { (&mut *client.cast::<Out>(), std::slice::from_raw_parts(buf.cast::<u8>(), len)) };
    match out.file.write_all(bytes) {
        Ok(()) => len as isize,
        Err(e) => {
            out.failed.get_or_insert(e);
            -1
        }
    }
}

impl Writer {
    /// 새로 만든 빈 파일에 zip을 쓰기 시작한다
    pub fn create(file: std::fs::File) -> Result<Writer, String> {
        const NONE: &str = "운영 체제의 압축 기능을 쓸 수 없어요";
        let lib = lib().ok_or(NONE)?;
        let w = lib.write.as_ref().ok_or(NONE)?;
        let ctype = Utf8Ctype::set();
        let mut out = Box::new(Out { file: io::BufWriter::with_capacity(256 * 1024, file), failed: None });
        // SAFETY: 쓰기 개체를 만들어 zip으로 정하고, out이 살아 있는 동안만 write_out을 부르게 한다. 실패하면 바로 놓는다
        unsafe {
            let a = (w.new)();
            if a.is_null() {
                return Err(NONE.to_string());
            }
            let client: *mut Out = &mut *out;
            // 끝을 블록 크기로 채우지 않는다: zip 뒤에 0이 붙으면 다른 프로그램이 깨진 것으로 볼 수 있다
            let ok = (w.format_zip)(a) == ARCHIVE_OK
                && (w.options)(a, c"zip:hdrcharset=UTF-8".as_ptr()) >= ARCHIVE_WARN
                && (w.last_block)(a, 1) == ARCHIVE_OK
                && (w.open)(a, client.cast(), None, Some(write_out), None) == ARCHIVE_OK;
            if !ok {
                let why = text((lib.error_string)(a)).unwrap_or_default();
                crate::diag::log(|| format!("archive: cannot start a zip: {why}"));
                (w.free)(a);
                return Err(NONE.to_string());
            }
            Ok(Writer { lib, w, a, out, _ctype: ctype })
        }
    }

    /// 항목 하나를 시작한다. 파일이면 이어서 write로 내용을 적는다
    pub fn entry(&mut self, e: &NewEntry) -> Result<(), String> {
        let (kind, size, link) = match e.kind {
            NewKind::Dir => (AE_IFDIR, 0, None),
            NewKind::File(n) => (AE_IFREG, n, None),
            NewKind::Link(to) => (AE_IFLNK, 0, Some(chars(to)?)),
        };
        let name = chars(e.name)?;
        let w = self.w;
        // SAFETY: 항목 개체를 만들어 채우고 머리를 쓴 뒤 놓는다. 이름은 NUL로 끝나고 libarchive가 복사해 둔다
        let r = unsafe {
            let en = (w.entry_new)();
            if en.is_null() {
                return Err("메모리가 모자라요".to_string());
            }
            (w.set_pathname)(en, name.as_ptr());
            (w.set_filetype)(en, kind);
            (w.set_perm)(en, (e.perm & 0o777) as Mode);
            (w.set_size)(en, size as i64);
            (w.set_mtime)(en, e.mtime, 0);
            if let Some(link) = &link {
                (w.set_symlink)(en, link.as_ptr());
            }
            let r = (w.header)(self.a, en);
            (w.entry_free)(en);
            r
        };
        // 경고는 이름의 글자를 바꾸지 못했다는 것이다: 깨진 이름으로 적힌 zip을 남기지 않는다
        if r == ARCHIVE_OK { Ok(()) } else { Err(self.why()) }
    }

    /// 지금 항목의 내용을 이어 적는다
    pub fn write(&mut self, mut data: &[u8]) -> Result<(), String> {
        while !data.is_empty() {
            // SAFETY: data의 길이까지만 읽는다
            let n = unsafe { (self.w.data)(self.a, data.as_ptr().cast(), data.len()) };
            if n <= 0 {
                return Err(self.why());
            }
            data = &data[(n as usize).min(data.len())..];
        }
        Ok(())
    }

    /// 지금 항목을 끝낸다
    pub fn end_entry(&mut self) -> Result<(), String> {
        // SAFETY: 연 쓰기 개체
        if unsafe { (self.w.finish_entry)(self.a) } < ARCHIVE_WARN { Err(self.why()) } else { Ok(()) }
    }

    /// 목차를 쓰고 끝낸다. 디스크에 다 썼을 때만 Ok
    pub fn finish(mut self) -> Result<(), String> {
        use io::Write;
        // SAFETY: 연 쓰기 개체. 닫아도 놓는 것은 drop이 한다
        if unsafe { (self.w.close)(self.a) } < ARCHIVE_WARN || self.out.failed.is_some() {
            return Err(self.why());
        }
        self.out.file.flush().map_err(|e| crate::fileops::reason(&e))
    }

    /// 실패한 까닭: 파일에 쓰지 못한 것이면 그 까닭, 아니면 libarchive의 말 (기록에 남기고 사용자에게는 짧게)
    fn why(&self) -> String {
        if let Some(e) = &self.out.failed {
            return crate::fileops::reason(e);
        }
        // SAFETY: 연 쓰기 개체의 마지막 오류 글 (없으면 NULL)
        let why = unsafe { text((self.lib.error_string)(self.a)) }.unwrap_or_default();
        crate::diag::log(|| format!("archive: zip write failed: {why}"));
        "zip으로 쓰지 못했어요".to_string()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // SAFETY: create에서 만든 개체를 한 번만 놓는다. 닫지 않았으면 여기서 닫으며 write_out을 부를 수 있는데, out은 아직 살아 있다
        let _ = unsafe { (self.w.free)(self.a) };
    }
}
