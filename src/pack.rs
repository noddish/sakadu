//! 압축하기(고른 것들을 zip 하나로)와 압축 풀기(압축 파일 하나를 통째로). Windows와 맥 앱이 함께 쓴다.
//! 읽고 쓰는 일은 운영 체제의 libarchive가 한다 (crate::libarchive). 여기에는 규칙을 둔다: 만들 이름, 무엇을 넣고 뺄지, 어디에 풀지.
//!
//! - 덮어쓰지 않는다. 받는 폴더 안의 임시 이름에 만들고, 다 되면 비어 있는 이름으로 바꾼다 (겹치면 번호).
//!   하다 만 것은 치운다: 여기서 새로 만든 것만 하나씩 지운다 (Tree::clear). 그사이 누가 넣은 것이 있으면 남는다
//! - zip의 이름은 모아 쓴 한글(NFC)을 UTF-8로, 그렇다는 표시와 함께 적는다: 맥에서 만들어 Windows에서 풀어도 깨지지 않는다
//! - 풀 때는 맨 위가 하나면 그것을 바로, 여럿이면 압축 파일 이름의 폴더에 담는다 (파일이 받는 폴더에 흩어지지 않게)
//! - 풀 때 압축 파일 밖을 가리키는 이름은 버린다. 링크는 다 푼 뒤에, 푼 것 안을 가리키는 것만 만든다 (링크를 따라 밖에 쓰지 않게)
//! - 인터넷에서 받은 압축 파일의 표시(Windows의 Zone.Identifier, 맥의 격리 표시)는 푼 것에도 붙인다
//!
//! 앱은 Work로 시키고 Report로 받는다 (뒷줄에서: 오래 걸린다). 알림의 글도 두 앱이 함께 쓴다

use crate::archive_path;
use crate::libarchive::{AE_IFDIR, AE_IFLNK, AE_IFREG, NewEntry, NewKind, Reader, Writer};
use crate::{fileops, hangul, util};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// 하는 동안 그만두라는지 보고 진행을 알리는 것
pub struct Watch<'a> {
    pub stop: &'a AtomicBool,
    /// (한 양, 전체). 단위는 뜻이 없다: 비율로만 쓴다 (percent)
    pub step: &'a mut dyn FnMut(u64, u64),
}

impl Watch<'_> {
    fn go_on(&self) -> Result<(), Fail> {
        if self.stop.load(Ordering::Relaxed) { Err(Fail::Stopped) } else { Ok(()) }
    }
}

/// 진행을 백분율로 (끝나기 전에는 99까지)
pub fn percent(done: u64, total: u64) -> u8 {
    if total == 0 { 0 } else { (u128::from(done) * 100 / u128::from(total)).min(99) as u8 }
}

/// 만든 것
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// 받는 폴더 안의 이름
    pub name: String,
    pub is_dir: bool,
    /// 넣거나 풀지 못해 뺀 것의 수 (링크, 장치, 밖을 가리키는 이름)
    pub skipped: usize,
}

/// 하지 못한 까닭. 어느 경우든 만들던 것은 치운다
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// 그만두라고 했다
    Stopped,
    /// 암호가 걸린 압축 파일이다
    Locked,
    /// 그 밖의 까닭 (알림에 쓸 말)
    Other(String),
}

impl Fail {
    /// 알림에 쓸 까닭
    pub fn reason(&self) -> &str {
        match self {
            Fail::Stopped => "그만뒀어요",
            Fail::Locked if cfg!(windows) => "암호가 걸려 있어요 · 우클릭 → 탐색기 메뉴 불러오기의 압축 풀기로 해 보세요",
            Fail::Locked => "암호가 걸려 있어요 · Finder에서 열어 보세요",
            Fail::Other(why) => why,
        }
    }
}

/// 사용자가 시킨 일 하나 (우클릭 메뉴·명령 메뉴)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    /// 고른 것들을 폴더 dest 안의 zip 하나로
    Zip { paths: Vec<String>, dest: String },
    /// 압축 파일마다 그것이 있는 폴더에 푼다
    Unzip { archives: Vec<String> },
}

/// 시킨 일의 결과
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    /// 만든 것의 전체 경로 (압축 파일, 또는 압축 파일마다 푼 것)
    pub made: Vec<String>,
    /// 넣거나 풀지 못해 뺀 항목의 수
    pub skipped: usize,
    /// (압축 파일 이름, 까닭). 그만두면 거기서 끝난다
    pub failed: Vec<(String, Fail)>,
}

impl Work {
    /// 고른 것들을 압축한다: 모두 한 폴더에 있으면 그 폴더에 (트리 보기에서 펼친 폴더 속이면 그 속에), 아니면 보고 있는 폴더 shown에
    pub fn zip(paths: Vec<String>, shown: &str) -> Work {
        let first = paths.first().and_then(|p| util::parent(p));
        let dest = first.filter(|d| paths.iter().all(|p| util::parent(p).is_some_and(|x| util::eq_path(&x, d)))).unwrap_or_else(|| shown.to_string());
        Work::Zip { paths, dest }
    }

    /// 만든 것이 놓이는 폴더들
    pub fn dirs(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let all = match self {
            Work::Zip { dest, .. } => vec![dest.clone()],
            Work::Unzip { archives } => archives.iter().filter_map(|a| util::parent(a)).collect(),
        };
        for d in all {
            if !out.iter().any(|x| util::eq_path(x, &d)) {
                out.push(d);
            }
        }
        out
    }

    /// 되돌리기에 쓰는 이름
    pub fn name(&self) -> &'static str {
        match self {
            Work::Zip { .. } => "압축",
            Work::Unzip { .. } => "압축 풀기",
        }
    }

    /// 하는 동안의 알림
    pub fn step_text(&self, percent: u8) -> String {
        let what = if matches!(self, Work::Zip { .. }) { "압축하는 중" } else { "압축 푸는 중" };
        format!("{what}… {percent}% · Esc로 그만둬요")
    }

    /// 한다. step에는 백분율(끝나기 전에는 99까지)을 알린다. 압축 파일 여럿을 풀 때는 하나가 안 되어도 나머지를 푼다
    pub fn run(&self, stop: &AtomicBool, step: &mut dyn FnMut(u8)) -> Report {
        let mut out = Report::default();
        let mut add = |dest: &str, from: &str, r: Result<Made, Fail>| {
            match r {
                Ok(m) => {
                    out.made.push(util::join(dest, &m.name));
                    out.skipped += m.skipped;
                }
                Err(e) => out.failed.push((util::file_name(from).to_string(), e)),
            }
        };
        match self {
            Work::Zip { paths, dest } => {
                let r = compress(paths, dest, &mut Watch { stop, step: &mut |d, t| step(percent(d, t)) });
                add(dest, "", r);
            }
            Work::Unzip { archives } => {
                let all = archives.len() as u64;
                for (i, archive) in archives.iter().enumerate() {
                    let dest = util::parent(archive).unwrap_or_default();
                    let mut one = |d: u64, t: u64| step(percent(i as u64 * 100 + u64::from(percent(d, t)), all * 100));
                    let r = unpack(archive, &dest, &mut Watch { stop, step: &mut one });
                    let stopped = r == Err(Fail::Stopped);
                    add(&dest, archive, r);
                    if stopped {
                        break;
                    }
                }
            }
        }
        out
    }
}

impl Report {
    /// 끝났을 때의 알림: 무엇을 했는지, 뺀 것과 하지 못한 까닭
    pub fn text(&self, work: &Work) -> String {
        let zip = matches!(work, Work::Zip { .. });
        let made = match self.made.as_slice() {
            [] => String::new(),
            [one] => format!("{} · {}", if zip { "압축했어요" } else { "압축을 풀었어요" }, util::file_name(one)),
            many => format!("압축 파일 {}개를 풀었어요", util::grouped(many.len() as u64)),
        };
        let mut out: Vec<String> = Vec::from_iter((!made.is_empty()).then_some(made));
        if self.skipped > 0 {
            out.push(format!("{} 못한 항목 {}개", if zip { "넣지" } else { "풀지" }, util::grouped(self.skipped as u64)));
        }
        match self.failed.as_slice() {
            [] => {}
            [(_, Fail::Stopped)] => out.push(if zip { "압축하기를 그만뒀어요" } else { "압축 풀기를 그만뒀어요" }.to_string()),
            [(name, why)] if !self.made.is_empty() => out.push(format!("풀지 못했어요: {name} · {}", why.reason())),
            [(_, why)] => out.push(format!("{} 못했어요 · {}", if zip { "압축하지" } else { "압축을 풀지" }, why.reason())),
            [(name, why), rest @ ..] => out.push(format!("풀지 못했어요: {name} 외 {}개 · {}", rest.len(), why.reason())),
        }
        out.join(" · ")
    }
}

/// 어느 항목을 하다 실패했는지 붙인 까닭
fn at(name: &str, e: &io::Error) -> Fail {
    Fail::Other(format!("{name} · {}", fileops::reason(e)))
}

const UNREADABLE: &str = if cfg!(windows) { "손상됐거나 이 PC가 읽지 못하는 형식이에요" } else { "손상됐거나 이 Mac이 읽지 못하는 형식이에요" };

/// 한 번에 옮기는 양. 그만두라는지는 이만큼마다 본다
const CHUNK: usize = 256 * 1024;

// ---------- 이름 ----------

/// 같은 이름이 있을 때 n번째로 시도할 이름 (Windows는 "보고서 (2).zip", 맥은 "보고서 2.zip").
/// 길이 한도를 꽉 채운 이름은 앞부분을 줄여 번호와 확장자를 지킨다
fn numbered(name: &str, n: usize, is_dir: bool) -> String {
    if n <= 1 {
        return name.to_string();
    }
    let (mut stem, ext) = match name.rfind('.') {
        // 아주 긴 꼬리는 확장자로 치지 않는다: 번호를 붙일 자리가 없어진다
        Some(i) if i > 0 && !is_dir && units(&name[i..]) <= fileops::NAME_MAX / 2 => name.split_at(i),
        _ => (name, ""),
    };
    let tail = if cfg!(windows) { format!(" ({n}){ext}") } else { format!(" {n}{ext}") };
    while units(stem) + units(&tail) > fileops::NAME_MAX {
        stem = &stem[..stem.char_indices().next_back().map_or(0, |(i, _)| i)];
    }
    format!("{stem}{tail}")
}

/// 만들 zip의 이름: 하나를 고르면 그 이름(파일은 확장자를 떼고), 여럿이면 담긴 폴더의 이름. 드라이브 맨 위처럼 이름이 없으면 "압축"
pub fn zip_name(paths: &[String], dest: &str) -> String {
    let base = match paths {
        [one] => {
            let name = util::file_name(one);
            match name.rfind('.').filter(|&i| i > 0 && !Path::new(one).is_dir()) {
                Some(i) => &name[..i],
                None => name,
            }
        }
        _ => util::file_name(dest),
    };
    // 드라이브("C:")와 맥의 맨 위("/")는 이름으로 쓸 수 없다
    let base = if base.is_empty() || base.contains([':', '/', '\\']) { "압축" } else { base };
    fit(&format!("{}.zip", hangul::compose(base)))
}

/// 디스크에 만들 수 있는 이름으로: Windows에서는 쓸 수 없는 글자를 바꾸고, 너무 긴 이름은 앞부분만 쓴다 (확장자는 지킨다).
/// Windows에서 만든 압축 파일의 긴 한글 이름은 맥의 한도(255바이트)를 넘을 수 있다
fn disk_name(name: &str) -> String {
    if cfg!(windows) { fit(&archive_path::windows_name(name)) } else { fit(name) }
}

/// 이름의 길이. 한도(fileops::NAME_MAX)를 Windows는 UTF-16으로, 맥은 UTF-8로 센다
fn units(s: &str) -> usize {
    if cfg!(windows) { s.encode_utf16().count() } else { s.len() }
}

fn fit(name: &str) -> String {
    if units(name) <= fileops::NAME_MAX {
        return name.to_string();
    }
    // 확장자처럼 보이는 짧은 꼬리만 지킨다
    let ext = name.rfind('.').filter(|&i| i > 0 && units(&name[i..]) <= 16).map_or("", |i| &name[i..]);
    let mut stem = name[..name.len() - ext.len()].to_string();
    while units(&stem) + units(ext) > fileops::NAME_MAX {
        stem.pop();
    }
    format!("{stem}{ext}")
}

// ---------- 자리 ----------

/// 덮어쓰지 않는 이름 바꾸기 (같은 디스크 안)
#[cfg(target_os = "macos")]
fn rename_new(from: &str, to: &str) -> io::Result<()> {
    fileops::rename_excl(from, to)
}
#[cfg(all(unix, not(target_os = "macos")))]
fn rename_new(from: &str, to: &str) -> io::Result<()> {
    fileops::rename_checked(from, to)
}
#[cfg(windows)]
fn rename_new(from: &str, to: &str) -> io::Result<()> {
    use windows::Win32::Foundation::WIN32_ERROR;
    use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
    use windows::core::HSTRING;
    // 260자를 넘는 경로는 이 앞말을 붙여야 어느 PC에서나 된다 (std::fs는 스스로 붙인다)
    let long = |p: &str| match p.strip_prefix("\\\\") {
        _ if p.len() < 240 || p.starts_with("\\\\?\\") => HSTRING::from(p),
        Some(share) => HSTRING::from(format!("\\\\?\\UNC\\{share}")),
        None => HSTRING::from(format!("\\\\?\\{p}")),
    };
    let (from, to) = (long(from), long(to));
    let mut tries = 0;
    loop {
        // MOVEFILE_REPLACE_EXISTING을 주지 않는다: 같은 이름이 있으면 실패한다
        let Err(e) = (unsafe { MoveFileExW(&from, &to, MOVE_FILE_FLAGS(0)) }) else { return Ok(()) };
        let code = WIN32_ERROR::from_error(&e).map_or(0, |w| w.0);
        // 막 만든 파일은 백신이나 색인이 잠깐 열어 본다 (5 접근 거부, 32 쓰는 중): 조금 기다렸다 다시
        if !matches!(code, 5 | 32) || tries == 20 {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        tries += 1;
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// 다 만든 것(from)을 dest 안의 비어 있는 이름으로 옮긴다. 그 이름
fn settle(from: &str, dest: &str, name: &str, is_dir: bool) -> Result<String, Fail> {
    for n in 1..10_000 {
        let name = numbered(name, n, is_dir);
        match rename_new(from, &util::join(dest, &name)) {
            Ok(()) => return Ok(name),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(at(&name, &e)),
        }
    }
    Err(Fail::Other("같은 이름이 너무 많아요".to_string()))
}

/// dest 안에 아직 없는 임시 이름을 make로 새로 만든다. (그 경로, make가 돌려준 것)
fn stage<T>(dest: &str, name: &str, make: impl Fn(&str) -> io::Result<T>) -> Result<(String, T), Fail> {
    for n in 1..1000 {
        let path = util::join(dest, &fileops::staging_name(name, n));
        match make(&path) {
            Ok(made) => return Ok((path, made)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Fail::Other(format!("이 폴더에 만들 수 없어요 · {}", fileops::reason(&e)))),
        }
    }
    Err(Fail::Other("임시 이름을 정하지 못했어요".to_string()))
}

// ---------- 압축하기 ----------

/// zip에 넣을 것 하나
struct Source {
    disk: PathBuf,
    /// zip 안의 경로 ('/'로 잇는다)
    name: String,
    kind: SourceKind,
    perm: u32,
    mtime: i64,
}

enum SourceKind {
    Dir,
    File(u64),
    Link(String),
}

/// 항목 하나마다 더하는 진행의 양: 작은 파일이 아주 많으면 여는 데 시간이 다 간다
const ITEM_COST: u64 = 4096;

/// 고른 것들(전체 경로)을 폴더 dest 안의 새 zip 하나로 묶는다. 폴더는 속까지. 읽지 못한 것이 하나라도 있으면 zip을 남기지 않는다
/// (빠진 것이 있는 줄 모르고 원본을 지우는 일이 없게)
pub fn compress(paths: &[String], dest: &str, w: &mut Watch) -> Result<Made, Fail> {
    let (list, skipped) = gather(paths, w)?;
    if list.is_empty() {
        return Err(Fail::Other("압축할 것이 없어요".to_string()));
    }
    let name = zip_name(paths, dest);
    let (temp, file) = stage(dest, &name, |p| File::options().write(true).create_new(true).open(p))?;
    let made = write_zip(&list, file, w).and_then(|()| settle(&temp, dest, &name, false));
    match made {
        Ok(name) => Ok(Made { name, is_dir: false, skipped }),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

/// Finder가 폴더마다 만드는 것과 맥이 zip에 따로 붙이는 것: 넣지도 풀지도 않는다
fn mac_junk(path: &str) -> bool {
    path.split('/').next() == Some("__MACOSX") || path.rsplit('/').next() == Some(".DS_Store")
}

/// 넣을 것들을 폴더 속까지 모은다. (넣을 것, 뺀 것의 수)
fn gather(paths: &[String], w: &Watch) -> Result<(Vec<Source>, usize), Fail> {
    let mut out = Vec::new();
    let mut skipped = 0;
    // 여러 폴더에서 고른 것(트리 보기)의 이름이 겹치면 번호를 붙인다
    let mut tops = std::collections::HashSet::new();
    for path in paths {
        let is_dir = Path::new(path).is_dir();
        let own = hangul::compose(util::file_name(path)).into_owned();
        let Some(top) = (1..).map(|n| numbered(&own, n, is_dir)).find(|n| tops.insert(n.to_lowercase())) else { continue };
        // 뒤에서 꺼내므로 거꾸로 넣는다: zip 안의 차례가 이름순이 되게
        let mut todo = vec![(PathBuf::from(path), top)];
        while let Some((disk, name)) = todo.pop() {
            w.go_on()?;
            if mac_junk(&name) {
                continue;
            }
            let meta = std::fs::symlink_metadata(&disk).map_err(|e| at(&name, &e))?;
            let Some((kind, meta)) = kind_of(&disk, meta).map_err(|e| at(&name, &e))? else {
                skipped += 1;
                continue;
            };
            if matches!(kind, SourceKind::Dir) {
                let mut inside = Vec::new();
                for e in std::fs::read_dir(&disk).map_err(|e| at(&name, &e))? {
                    let e = e.map_err(|e| at(&name, &e))?;
                    let child = e.file_name().to_string_lossy().into_owned();
                    inside.push((e.path(), format!("{name}/{}", hangul::compose(&child))));
                }
                inside.sort_by(|a, b| b.1.cmp(&a.1));
                todo.extend(inside);
            }
            let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
            out.push(Source { disk, name, perm: perm_of(&meta), kind, mtime });
        }
    }
    Ok((out, skipped))
}

/// 넣을 종류. 넣지 않는 것(장치, 소켓, Windows의 폴더 링크)이면 None.
/// 맥은 링크를 링크로 넣는다 (앱 묶음 안의 링크가 살아 있어야 앱이 열린다). Windows는 파일을 가리키는 링크면 그 내용을 넣고,
/// 폴더를 가리키는 링크와 정션은 뺀다: 제 위 폴더를 가리키면 끝없이 들어간다
fn kind_of(disk: &Path, meta: std::fs::Metadata) -> io::Result<Option<(SourceKind, std::fs::Metadata)>> {
    let t = meta.file_type();
    Ok(if t.is_symlink() {
        if cfg!(windows) {
            let to = std::fs::metadata(disk)?;
            to.is_file().then(|| (SourceKind::File(to.len()), to))
        } else {
            let to = std::fs::read_link(disk)?.to_string_lossy().into_owned();
            Some((SourceKind::Link(to), meta))
        }
    } else if t.is_dir() {
        Some((SourceKind::Dir, meta))
    } else if t.is_file() {
        Some((SourceKind::File(meta.len()), meta))
    } else {
        None
    })
}

#[cfg(unix)]
fn perm_of(meta: &std::fs::Metadata) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777
}
#[cfg(not(unix))]
fn perm_of(meta: &std::fs::Metadata) -> u32 {
    if meta.is_dir() { 0o755 } else { 0o644 }
}

fn write_zip(list: &[Source], file: File, w: &mut Watch) -> Result<(), Fail> {
    let total = list.iter().map(|s| ITEM_COST + if let SourceKind::File(n) = s.kind { n } else { 0 }).sum();
    let mut done = 0;
    let mut zip = Writer::create(file).map_err(Fail::Other)?;
    let mut buf = vec![0u8; CHUNK];
    for s in list {
        w.go_on()?;
        let kind = match &s.kind {
            SourceKind::Dir => NewKind::Dir,
            SourceKind::File(n) => NewKind::File(*n),
            SourceKind::Link(to) => NewKind::Link(to),
        };
        // 여는 것이 먼저다: 읽지 못할 파일의 머리를 쓰지 않는다
        let from = if let SourceKind::File(n) = s.kind { Some((File::open(&s.disk).map_err(|e| at(&s.name, &e))?, n)) } else { None };
        zip.entry(&NewEntry { name: &s.name, kind, perm: s.perm, mtime: s.mtime }).map_err(Fail::Other)?;
        if let Some((from, size)) = from {
            // 압축하는 동안 뒤에 덧붙는 파일(기록 파일)은 처음 본 크기까지만 넣는다
            let mut from = from.take(size);
            let mut read = 0;
            loop {
                let n = from.read(&mut buf).map_err(|e| at(&s.name, &e))?;
                if n == 0 {
                    break;
                }
                zip.write(&buf[..n]).map_err(Fail::Other)?;
                read += n as u64;
                w.go_on()?;
                (w.step)(done + read, total);
            }
            if read != size {
                return Err(Fail::Other(format!("{} · 압축하는 동안 파일이 바뀌었어요", s.name)));
            }
            done += size;
        }
        zip.end_entry().map_err(Fail::Other)?;
        done += ITEM_COST;
        (w.step)(done, total);
    }
    zip.finish().map_err(Fail::Other)
}

// ---------- 압축 풀기 ----------

/// 압축 파일 archive를 폴더 dest 안에 통째로 푼다. 맨 위에 하나만 들었으면 그것을 바로, 여럿이면 압축 파일 이름의 폴더에 담는다.
/// 맨 위까지 올라가는 링크가 있어도 폴더에 담는다: 하나만 꺼내 옮기면 그 링크가 받는 폴더에 원래 있던 파일을 가리킨다
pub fn unpack(archive: &str, dest: &str, w: &mut Watch) -> Result<Made, Fail> {
    let file = util::file_name(archive);
    let stem = disk_name(&hangul::compose(archive_path::stem(file)));
    // 열리는 압축 파일인지 먼저 본다: 못 읽는 것 때문에 폴더를 만들었다 지우지 않게
    let r = Reader::open_with(archive, archive_path::single_file(file)).map_err(|e| unreadable(&e))?;
    let (temp, ()) = stage(dest, &stem, |p| std::fs::create_dir(p))?;
    let mut tree = Tree { root: PathBuf::from(&temp), mark: Mark::of(archive), dirs: HashMap::new(), files: HashMap::new(), links: Vec::new(), at_top: false };
    let made = unpack_into(r, archive, &mut tree, w).and_then(|skipped| {
        let only = if tree.at_top { None } else { only_child(&temp).map_err(|e| at(&stem, &e))? };
        match only {
            Some((name, is_dir)) => {
                let made = settle(&util::join(&temp, &name), dest, &name, is_dir)?;
                let _ = std::fs::remove_dir(&temp);
                Ok(Made { name: made, is_dir, skipped })
            }
            None => settle(&temp, dest, &stem, true).map(|name| Made { name, is_dir: true, skipped }),
        }
    });
    if made.is_err() {
        tree.clear();
    }
    made
}

fn unreadable(why: &str) -> Fail {
    crate::diag::log(|| format!("unpack: cannot read: {why}"));
    Fail::Other(UNREADABLE.to_string())
}

/// 폴더에 하나만 들었으면 그 이름과 폴더인지
fn only_child(dir: &str) -> io::Result<Option<(String, bool)>> {
    let mut list = std::fs::read_dir(dir)?;
    let Some(first) = list.next().transpose()? else { return Ok(None) };
    if list.next().is_some() {
        return Ok(None);
    }
    Ok(Some((first.file_name().to_string_lossy().into_owned(), first.file_type()?.is_dir())))
}

/// 새로 만든 빈 폴더(tree)에 푼다. 뺀 것의 수
fn unpack_into(mut r: Reader, archive: &str, tree: &mut Tree, w: &mut Watch) -> Result<usize, Fail> {
    let size = std::fs::metadata(archive).map_or(0, |m| m.len());
    let single = archive_path::single_file(util::file_name(archive));
    let mut links = Vec::new();
    let (mut skipped, mut made) = (0, 0);
    let mut buf = vec![0u8; CHUNK];
    loop {
        w.go_on()?;
        let h = match r.next() {
            Ok(Some(h)) => h,
            Ok(None) => break,
            Err(_) if r.locked() => return Err(Fail::Locked),
            Err(e) => return Err(unreadable(&e)),
        };
        // 파일 하나만 누른 형식은 이름이 "data"로 온다: 압축 파일 이름에서 확장자를 뗀 것이 제 이름이다
        let raw = if single && h.name.as_deref() == Some("data") { Some(archive_path::stem(util::file_name(archive)).to_string()) } else { h.name };
        let path = raw.and_then(|n| archive_path::entry_path(&if cfg!(windows) { n.replace('\\', "/") } else { n }));
        let Some(path) = path.map(|p| hangul::compose(&p).into_owned()) else {
            skipped += 1;
            continue;
        };
        if mac_junk(&path) {
            continue;
        }
        match h.kind {
            AE_IFDIR => {
                tree.dir(&path).map_err(|e| at(&path, &e))?;
                made += 1;
            }
            // 보통 파일 (종류를 적지 않는 형식은 0). 하드 링크는 내용이 없다: 앞서 푼 그 파일을 복사한다
            0 | AE_IFREG => {
                if h.locked {
                    return Err(Fail::Locked);
                }
                if let Some(to) = h.hardlink {
                    let from = archive_path::entry_path(&to).and_then(|to| tree.files.get(&*hangul::compose(&to)).cloned());
                    match from {
                        // 저를 가리킨다 (같은 파일을 두 번 넣은 tar): 이미 풀었다. 다시 열면 내용이 비워진다
                        Some(from) if tree.files.get(&path) == Some(&from) => {}
                        Some(from) => {
                            let (mut out, _) = tree.file(&path).map_err(|e| at(&path, &e))?;
                            File::open(&from).and_then(|mut f| io::copy(&mut f, &mut out)).map_err(|e| at(&path, &e))?;
                            finish_file(&out, h.mtime, h.perm);
                            made += 1;
                        }
                        None => skipped += 1,
                    }
                    continue;
                }
                let (mut out, _) = tree.file(&path).map_err(|e| at(&path, &e))?;
                loop {
                    let n = match r.read(&mut buf) {
                        Ok(n) => n,
                        Err(_) if r.locked() => return Err(Fail::Locked),
                        Err(e) => {
                            crate::diag::log(|| format!("unpack: {path}: {e}"));
                            return Err(Fail::Other(format!("{path} · {UNREADABLE}")));
                        }
                    };
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buf[..n]).map_err(|e| at(&path, &e))?;
                    w.go_on()?;
                    (w.step)(r.consumed().min(size), size);
                }
                finish_file(&out, h.mtime, h.perm);
                made += 1;
            }
            // 링크는 맨 끝에 만든다. Windows에서는 만들지 않는다 (관리자 권한이 든다)
            AE_IFLNK if cfg!(unix) => links.push((path, h.symlink.unwrap_or_default())),
            _ => skipped += 1,
        }
        (w.step)(r.consumed().min(size), size);
    }
    for (path, to) in links {
        match link_depth(&path, &to) {
            Some(depth) if tree.link(&path, &to).is_ok() => {
                tree.at_top |= depth == 0;
                made += 1;
            }
            _ => skipped += 1,
        }
    }
    if made == 0 {
        // 0으로 채운 zip처럼 깨진 것도 빈 묶음으로 읽힌다: 그 형식의 표식으로 가린다
        return Err(if archive_path::marks_missing(archive) { unreadable("empty without marks") } else { Fail::Other("안에 풀 것이 없어요".to_string()) });
    }
    Ok(skipped)
}

/// 푼 파일에 수정한 때와, 맥에서는 실행할 수 있는 파일이라는 표시를 (적혀 있던 대로. 못 해도 그대로 둔다)
fn finish_file(f: &File, mtime: i64, perm: u32) {
    if mtime > 0 {
        let _ = f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime as u64));
    }
    #[cfg(unix)]
    if perm & 0o111 != 0 {
        let _ = f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755));
    }
    #[cfg(not(unix))]
    let _ = perm;
}

/// 링크 path가 to를 가리킬 때 가장 높이 올라간 곳의 깊이 (0이면 푼 것의 맨 위). 푼 것 밖이면 None.
/// ".."는 맨 앞에만 받는다: 다른 링크를 거쳐 밖으로 나가는 길을 막는다
fn link_depth(path: &str, to: &str) -> Option<usize> {
    if to.is_empty() || to.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = to.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    let ups = parts.iter().take_while(|p| **p == "..").count();
    let depth = path.matches('/').count().checked_sub(ups)?;
    (!parts[ups..].contains(&"..")).then_some(depth)
}

/// 푸는 폴더 안의 자리. 압축 파일 안의 경로마다 실제로 만든 자리를 적어 둔다: 대소문자만 다른 이름, 파일과 폴더가 같은 이름,
/// Windows에서 쓸 수 없는 글자를 바꾸다 겹친 이름은 번호를 붙여 모두 남긴다. 겹치는지는 디스크에 묻는다 (새로 만들기가 실패한다)
struct Tree {
    root: PathBuf,
    mark: Mark,
    dirs: HashMap<String, PathBuf>,
    files: HashMap<String, PathBuf>,
    links: Vec<PathBuf>,
    /// 맨 위까지 올라가는 링크가 있다: 맨 위 폴더(root)째로 두어야 그 링크가 푼 것 안을 가리킨다
    at_top: bool,
}

impl Tree {
    /// 안쪽 폴더 path의 자리 (""이면 root). 없으면 위 폴더부터 만든다
    fn dir(&mut self, path: &str) -> io::Result<PathBuf> {
        if path.is_empty() {
            return Ok(self.root.clone());
        }
        if let Some(p) = self.dirs.get(path) {
            return Ok(p.clone());
        }
        // 아주 깊은 경로에서 스택을 넘기지 않게 되풀이로: 있는 데까지 올라갔다가 내려오며 만든다
        let mut at = self.root.clone();
        for end in path.match_indices('/').map(|(i, _)| i).chain([path.len()]) {
            let here = &path[..end];
            at = match self.dirs.get(here) {
                Some(p) => p.clone(),
                None => {
                    let ((), p) = fresh(&at, last(here), true, |p| std::fs::create_dir(p))?;
                    self.mark.put(&p);
                    self.dirs.insert(here.to_string(), p.clone());
                    p
                }
            };
        }
        Ok(at)
    }

    /// 안쪽 파일 path를 새로 만들어 연다. 같은 경로가 다시 나오면(tar에 덧붙인 새 판) 그 파일을 새 내용으로 바꾼다
    fn file(&mut self, path: &str) -> io::Result<(File, PathBuf)> {
        if let Some(p) = self.files.get(path) {
            return Ok((File::options().write(true).truncate(true).open(p)?, p.clone()));
        }
        let dir = self.dir(path.rfind('/').map_or("", |i| &path[..i]))?;
        let (f, p) = fresh(&dir, last(path), false, |p| File::options().write(true).create_new(true).open(p))?;
        // 내용을 쓰기 전에 붙인다: 풀다 멈춰도 표시 없는 파일이 남지 않는다
        self.mark.put(&p);
        self.files.insert(path.to_string(), p.clone());
        Ok((f, p))
    }

    #[cfg(unix)]
    fn link(&mut self, path: &str, to: &str) -> io::Result<()> {
        let at = self.dir(path.rfind('/').map_or("", |i| &path[..i]))?.join(disk_name(last(path)));
        std::os::unix::fs::symlink(to, &at)?;
        self.links.push(at);
        Ok(())
    }
    #[cfg(not(unix))]
    fn link(&mut self, _: &str, _: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// 풀던 것을 치운다: 만든 파일과 링크를 지우고, 폴더는 안쪽부터 비었을 때만 지운다 (푸는 사이에 누가 넣은 것은 건드리지 않는다)
    fn clear(&self) {
        for p in self.files.values().chain(&self.links) {
            let _ = std::fs::remove_file(p);
        }
        let mut dirs: Vec<&PathBuf> = self.dirs.values().collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
        for d in dirs.into_iter().chain([&self.root]) {
            let _ = std::fs::remove_dir(d);
        }
    }
}

/// 안쪽 경로의 마지막 조각
fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// dir 안에 name(디스크에 쓸 수 있게 다듬은 것, 겹치면 번호)으로 make한다
fn fresh<T>(dir: &Path, name: &str, is_dir: bool, make: impl Fn(&Path) -> io::Result<T>) -> io::Result<(T, PathBuf)> {
    let name = disk_name(name);
    for n in 1..100_000 {
        let p = dir.join(numbered(&name, n, is_dir));
        match make(&p) {
            Ok(made) => return Ok((made, p)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// 인터넷에서 받은 압축 파일이라는 표시: 푼 것에도 붙여야 운영 체제가 처음 열 때 확인한다 (탐색기·Finder의 압축 풀기와 같다)
struct Mark(Option<Vec<u8>>);

#[cfg(windows)]
impl Mark {
    fn of(archive: &str) -> Mark {
        // 짧은 글이다. 아주 크면 우리가 아는 표시가 아니다
        let mut data = Vec::new();
        let read = File::open(format!("{archive}:Zone.Identifier")).and_then(|f| f.take(64 * 1024).read_to_end(&mut data));
        Mark(read.ok().filter(|n| *n > 0).map(|_| data))
    }

    /// 파일에만 붙는다. FAT·공유 폴더처럼 붙일 수 없는 곳이면 그대로 둔다
    fn put(&self, path: &Path) {
        if let Some(data) = self.0.as_deref().filter(|_| !path.is_dir()) {
            let mut stream = path.as_os_str().to_os_string();
            stream.push(":Zone.Identifier");
            let _ = std::fs::write(stream, data);
        }
    }
}

#[cfg(target_os = "macos")]
impl Mark {
    fn of(archive: &str) -> Mark {
        Mark(crate::archive_mac::quarantine_of(archive))
    }

    fn put(&self, path: &Path) {
        if let Some(q) = &self.0 {
            crate::archive_mac::set_quarantine(path, q);
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
impl Mark {
    fn of(_: &str) -> Mark {
        Mark(None)
    }

    fn put(&self, _: &Path) {
        let _ = &self.0;
    }
}

#[cfg(test)]
mod tests;
