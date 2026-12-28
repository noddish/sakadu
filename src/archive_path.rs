//! 압축 파일(zip·7z 등)을 폴더처럼 다루는 공통 규칙 (Win32·AppKit 없음): 어떤 이름이 압축 파일인지, 경로의 어디까지가
//! 압축 파일인지, 압축 파일 안 항목 이름을 다듬어 폴더 목록으로 엮는 법, 손상된 압축 파일을 가리는 표식, 미리 보기 글.
//! 경로는 "…\자료.zip\폴더"(맥은 "…/자료.zip/폴더")처럼 압축 파일 이름 뒤로 이어 쓴다.
//! 읽기는 운영 체제마다 따로 있다 (Windows는 셸의 압축 폴더: src/archive.rs, 맥은 libarchive: src/archive_mac.rs)

use crate::hangul;
use crate::listing::{ATTR_DIR, ATTR_HIDDEN, Entry, Kind, format_size};
use crate::util;
use std::collections::HashMap;

/// 폴더처럼 들어가 보는 압축 형식 (확장자, 소문자). 읽지 못하는 PC·맥에서는 기본 프로그램으로 연다
pub const EXTS: &[&str] = &["zip", "7z", "rar", "tar", "tgz", "gz", "tbz2", "bz2", "txz", "xz", "tzst", "zst", "cab"];

/// 이름이 압축 파일 확장자로 끝나는지
pub fn is_archive_name(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => EXTS.iter().any(|x| x.eq_ignore_ascii_case(ext)),
        _ => false,
    }
}

/// 경로가 압축 파일 자체이거나 그 안이면, 그 압축 파일의 경로 (맨 앞의 압축 파일).
/// 이름이 압축 확장자인 폴더("자료.zip"이라는 폴더)는 그냥 폴더다 (파일인지는 디스크에 묻는다)
pub fn archive_of(path: &str) -> Option<String> {
    archive_of_with(path, |p| std::fs::metadata(p).is_ok_and(|m| m.is_file()))
}

/// archive_of와 같되, 그 자리가 파일인지는 is_file에 묻는다 (압축 확장자로 끝나는 조각에서만 묻는다)
pub fn archive_of_with(path: &str, is_file: impl Fn(&str) -> bool) -> Option<String> {
    let sep = util::sep_of(path);
    let mut end = 0;
    for part in path.split(sep) {
        let start = end;
        end = start + part.len();
        if (start > 0 || !part.is_empty()) && is_archive_name(part) && is_file(&path[..end]) {
            return Some(path[..end].to_string());
        }
        // 구분자('\', '/')는 한 바이트다
        end += 1;
    }
    None
}

/// 경로가 압축 파일 '안'의 항목인지 (압축 파일 자체는 아니다). 압축 파일 자체는 보통 파일처럼 옮기고 끈다
pub fn inside(path: &str) -> bool {
    archive_of(path).is_some_and(|a| !util::eq_path(&a, path))
}

/// 압축 파일 archive 안의 경로 path에서 압축 파일 뒤의 안쪽 경로 (맨 위면 ""). 조각은 압축 파일 안 이름처럼 '/'로 잇는다.
/// path가 archive 자신이나 그 안이 아니면 None
pub fn inner_path(path: &str, archive: &str) -> Option<String> {
    let sep = util::sep_of(archive);
    let rest = util::rest_under(path, archive, sep)?;
    Some(rest.split(sep).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/"))
}

/// 압축 파일에 적힌 항목 이름을 안쪽 경로로 다듬는다: 앞의 "./", 빈 조각과 ".", 끝의 '/'를 뺀다.
/// 압축 파일 밖을 가리키는 이름(절대 경로, ".." 조각)과 빈 이름은 None: 그런 항목은 보이지도 꺼내지도 않는다
pub fn entry_path(raw: &str) -> Option<String> {
    if raw.starts_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for part in raw.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// 압축 파일 안 항목 하나 (압축 파일에 적힌 차례대로): entry_path로 다듬은 안쪽 경로, 폴더인지, 크기, 수정한 때 (FILETIME 단위, 모르면 0)
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: String,
    pub dir: bool,
    pub size: u64,
    pub modified: u64,
}

/// 안쪽 경로 path가 폴더 dir("" 이면 맨 위) 안이면 그 뒤의 나머지 (dir 자신이면 ""). 아니면 None.
/// 맥이 만든 압축 파일은 한글 이름이 자모로 나뉘어 적혀 있기도 해서, 둘 다 모아 쓴 꼴로 맞춘다
pub fn rest_under(path: &str, dir: &str) -> Option<String> {
    let (path, dir) = (hangul::compose(path), hangul::compose(dir));
    if dir.is_empty() {
        return Some(path.into_owned());
    }
    if path == dir {
        return Some(String::new());
    }
    path.strip_prefix(&*dir).and_then(|r| r.strip_prefix('/')).map(str::to_string)
}

/// 폴더 inner("" 이면 맨 위)의 바로 아래 항목들 (압축 파일 안의 목록). 폴더 항목이 따로 적혀 있지 않아도 그 안의 항목이 있으면
/// 폴더로 보인다. 이름은 한글을 모아 쓴 꼴로 보이고 (꺼낼 때도 그 꼴로 맞춘다), 같은 이름은 한 번만 (폴더가 이기고, 크기와 때는
/// 나중에 적힌 것). 점으로 시작하는 이름과 맥이 붙이는 __MACOSX 폴더는 숨김
pub fn children(items: &[Item], inner: &str) -> Vec<Entry> {
    struct Child {
        name: String,
        dir: bool,
        size: u64,
        modified: u64,
    }
    let mut out: Vec<Child> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for it in items {
        let Some(rest) = rest_under(&it.path, inner).filter(|r| !r.is_empty()) else { continue };
        // 더 깊은 항목이면 그 첫 조각이 폴더다 (그 폴더의 크기와 때는 모른다)
        let (name, deeper) = match rest.split_once('/') {
            Some((first, _)) => (first.to_string(), true),
            None => (rest, false),
        };
        let dir = deeper || it.dir;
        let i = *at.entry(name.clone()).or_insert_with(|| {
            out.push(Child { name, dir, size: 0, modified: 0 });
            out.len() - 1
        });
        let c = &mut out[i];
        c.dir |= dir;
        if !deeper {
            c.modified = it.modified;
            c.size = it.size;
        }
    }
    out.into_iter()
        .map(|c| {
            let mut e = Entry::from_str(&c.name, if c.dir { Kind::Dir } else { Kind::File });
            e.attrs = if c.dir { ATTR_DIR } else { 0 };
            if c.name.starts_with('.') || c.name == "__MACOSX" {
                e.attrs |= ATTR_HIDDEN;
            }
            e.size = if c.dir { 0 } else { c.size };
            e.modified = c.modified;
            e
        })
        .collect()
}

/// 안쪽 경로 inner가 폴더면 Some(true), 파일이면 Some(false), 압축 파일에 없으면 None. 맨 위("")는 폴더다
pub fn kind_of(items: &[Item], inner: &str) -> Option<bool> {
    if inner.is_empty() {
        return Some(true);
    }
    let mut file = false;
    for it in items {
        match rest_under(&it.path, inner).as_deref() {
            Some("") if it.dir => return Some(true),
            Some("") => file = true,
            Some(_) => return Some(true),
            None => {}
        }
    }
    file.then_some(false)
}

/// 압축 파일 이름에서 확장자를 뗀 것 (풀어 담을 폴더의 이름): "자료.zip" → "자료", "묶음.tar.gz" → "묶음"
pub fn stem(name: &str) -> &str {
    let cut = |s: &str| s.rfind('.').filter(|&i| i > 0);
    let Some(i) = cut(name).filter(|_| is_archive_name(name)) else { return name };
    let stem = &name[..i];
    match cut(stem) {
        Some(j) if stem[j + 1..].eq_ignore_ascii_case("tar") => &stem[..j],
        _ => stem,
    }
}

/// 파일 하나만 누른 형식인지 ("메모.txt.gz"). 묶음(tar)을 누른 것이면 아니다
pub fn single_file(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "gz" | "bz2" | "xz" | "zst") && is_archive_name(name) && !name.to_ascii_lowercase().ends_with(&format!(".tar.{ext}"))
}

/// Windows에서 쓸 수 있는 이름으로: 쓸 수 없는 글자와 끝의 점·빈칸은 '_'로, 예약 이름(CON, NUL …)은 앞에 '_'를 붙인다.
/// 이런 이름을 그대로 쓰면 만들지 못하거나, "a.txt:b"처럼 다른 파일의 숨은 자료가 되거나, 장치가 열린다
pub fn windows_name(name: &str) -> String {
    let mut out: String = name.chars().map(|c| if util::bad_name_char(c) { '_' } else { c }).collect();
    let kept = out.trim_end_matches(['.', ' ']).len();
    if kept < out.len() {
        let tail = out.split_off(kept);
        out.extend(tail.chars().map(|_| '_'));
    }
    if util::name_problem(&out).is_some() {
        out.insert(0, '_');
    }
    out
}

/// zip 안의 이름이 UTF-8이라는 표시 없이 적혀 있으면 어느 글자 집합으로 읽을지. 표시가 있거나 영문뿐이면 None.
/// 표시 없는 이름들이 모두 UTF-8로 읽히면 UTF-8이다 (맥의 압축하기는 UTF-8로 적으면서 표시를 붙이지 않는다).
/// 아니면 CP949로 본다: 한국어 Windows의 예전 압축 프로그램들이 그렇게 적는다. 그대로 두면 한글 이름이 깨져 보인다
pub fn zip_charset(path: &str) -> Option<&'static str> {
    use std::io::{Read, Seek, SeekFrom};
    if !util::ext_lower(path).eq("zip") {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let base = len.saturating_sub(ZIP_TAIL + ZIP64_TAIL);
    f.seek(SeekFrom::Start(base)).ok()?;
    let mut tail = Vec::new();
    f.by_ref().take(ZIP_TAIL + ZIP64_TAIL).read_to_end(&mut tail).ok()?;
    let (start, size) = central_dir(&tail, base)?;
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut dir = Vec::new();
    f.take(size.min(ZIP_DIR_READ)).read_to_end(&mut dir).ok()?;
    charset_of(&dir)
}

/// zip64의 끝 레코드(56바이트)와 그것을 가리키는 레코드(20바이트)
const ZIP64_TAIL: u64 = 56 + 20;
/// 이름을 훑을 때 목차에서 읽는 양 (항목 수십만 개. 한 압축 파일의 이름들은 한 프로그램이 같은 글자 집합으로 적는다)
const ZIP_DIR_READ: u64 = 32 << 20;

fn le(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at + n)?.iter().rev().fold(0, |v, x| v << 8 | u64::from(*x)))
}

/// 파일 끝부분 tail(파일의 base 자리부터)에서 목차의 (자리, 크기)
fn central_dir(tail: &[u8], base: u64) -> Option<(u64, u64)> {
    let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let (size, start) = (le(tail, end + 12, 4)?, le(tail, end + 16, 4)?);
    if size != 0xFFFF_FFFF && start != 0xFFFF_FFFF {
        // 목차는 끝 레코드 바로 앞에 있다. 적힌 자리는 앞에 다른 것이 붙은 zip(스스로 풀리는 exe)에서 어긋난다
        return Some(((base + end as u64).checked_sub(size)?, size));
    }
    let rec = end.checked_sub(ZIP64_TAIL as usize).filter(|&r| tail[r..].starts_with(b"PK\x06\x06"))?;
    let size = le(tail, rec + 40, 8)?;
    Some(((base + rec as u64).checked_sub(size)?, size))
}

/// 목차의 이름들로 글자 집합을 정한다 (zip_charset)
fn charset_of(dir: &[u8]) -> Option<&'static str> {
    const UTF8_NAME: u64 = 1 << 11;
    let (mut at, mut found) = (0, None);
    while dir.get(at..at + 4) == Some(b"PK\x01\x02") {
        let (Some(flags), Some(n), Some(extra), Some(note)) = (le(dir, at + 8, 2), le(dir, at + 28, 2), le(dir, at + 30, 2), le(dir, at + 32, 2)) else { break };
        let Some(name) = dir.get(at + 46..at + 46 + n as usize) else { break };
        if flags & UTF8_NAME == 0 && !name.is_ascii() {
            if std::str::from_utf8(name).is_err() {
                return Some("CP949");
            }
            found = Some("UTF-8");
        }
        at += 46 + (n + extra + note) as usize;
    }
    found
}

/// zip의 끝 레코드는 마지막 22바이트에 주석(최대 65,535바이트)이 붙은 자리에 있다
const ZIP_TAIL: u64 = 22 + 65_535;

/// 압축 파일에 그 형식의 표식이 없는지 (파일을 읽지 못해도 없다고 본다).
/// 맨 위가 빈 목록일 때 정말 빈 압축 파일인지, 손상되거나 다른 형식이라 읽지 못한 것인지 가린다
pub fn marks_missing(archive: &str) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let ext = archive.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let Ok(mut f) = std::fs::File::open(archive) else { return true };
    let mut head = [0u8; 8];
    let n = f.read(&mut head).unwrap_or(0);
    let mut tail = Vec::new();
    if ext == "zip" {
        // 크기를 모르면 끝을 찾지 못한 것으로 친다 (0으로 두면 처음부터 파일 전체를 읽는다)
        let Ok(len) = f.metadata().map(|m| m.len()) else { return true };
        if f.seek(SeekFrom::Start(len.saturating_sub(ZIP_TAIL))).is_err() || f.take(ZIP_TAIL).read_to_end(&mut tail).is_err() {
            return true;
        }
    }
    unreadable(&ext, &head[..n], &tail)
}

/// 빈 목록을 준 압축 파일이 정말 빈 것인지, 손상되거나 다른 형식이라 읽지 못한 것인지 표식으로 가린다.
/// zip은 끝 레코드(PK 05 06), 나머지는 맨 앞의 표식. tar는 빈 파일이 0으로 채워져 있어 가리지 않는다
fn unreadable(ext: &str, head: &[u8], tail: &[u8]) -> bool {
    let starts = |m: &[u8]| head.starts_with(m);
    match ext {
        "zip" => !tail.windows(4).any(|w| w == [0x50, 0x4b, 0x05, 0x06]),
        "7z" => !starts(&[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c]),
        "rar" => !starts(&[0x52, 0x61, 0x72, 0x21, 0x1a, 0x07]),
        "gz" | "tgz" => !starts(&[0x1f, 0x8b]),
        "bz2" | "tbz2" => !starts(b"BZh"),
        "xz" | "txz" => !starts(&[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00]),
        "zst" | "tzst" => !starts(&[0x28, 0xb5, 0x2f, 0xfd]),
        "cab" => !starts(b"MSCF"),
        _ => false,
    }
}

/// 압축 파일 미리 보기 글: 항목 수, 폴더(이름 뒤에 경로 구분자), 파일(이름 · 크기). 폴더 먼저, 이름은 자연 순서. 너무 많으면 앞부분만
pub fn archive_text(entries: &[Entry]) -> String {
    const SHOW: usize = 300;
    let mut v: Vec<&Entry> = entries.iter().collect();
    v.sort_by(|a, b| b.is_dir().cmp(&a.is_dir()).then_with(|| crate::natural::cmp_z(a.name_z(), b.name_z())));
    let dirs = v.iter().filter(|e| e.is_dir()).count();
    let mut out = format!("압축 파일 안 · 폴더 {dirs}개, 파일 {}개\n\n", v.len() - dirs);
    for e in v.iter().take(SHOW) {
        if e.is_dir() {
            out.push_str(&format!("{}{}\n", e.name_string(), std::path::MAIN_SEPARATOR));
        } else {
            out.push_str(&format!("{} · {}\n", e.name_string(), format_size(e.size)));
        }
    }
    if v.len() > SHOW {
        out.push_str(&format!("… 외 {}개\n", v.len() - SHOW));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_names() {
        assert!(is_archive_name("자료.zip"));
        assert!(is_archive_name("a.tar.GZ"));
        assert!(is_archive_name("b.7z"));
        assert!(!is_archive_name(".zip"));
        assert!(!is_archive_name("zip"));
        assert!(!is_archive_name("notes.txt"));
    }

    /// 빈 압축 파일(주석이 긴 빈 zip, 0으로 채운 빈 tar)은 읽은 것이고, 표식이 없는 것만 읽지 못한 것이다
    #[test]
    fn empty_archives_are_not_broken() {
        let mut empty_zip = vec![0x50, 0x4b, 0x05, 0x06];
        empty_zip.resize(22, 0);
        assert!(!unreadable("zip", &empty_zip[..8], &empty_zip));
        // 주석 2,000바이트가 붙은 빈 zip
        let mut commented = empty_zip.clone();
        commented.extend(std::iter::repeat_n(b'x', 2000));
        assert!(!unreadable("zip", &commented[..8], &commented));
        // 0으로 채운 빈 tar (10,240바이트)
        assert!(!unreadable("tar", &[0; 8], &[]));
        assert!(!unreadable("7z", &[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c, 0, 4], &[]));
        assert!(!unreadable("gz", &[0x1f, 0x8b, 8, 0], &[]));
        // 아무 바이트나 든 가짜 압축 파일
        let junk = [0xc8, 0x9f, 0xe3, 0x11, 0x42, 0x07, 0x99, 0x31];
        assert!(unreadable("zip", &junk, &junk));
        assert!(unreadable("7z", &junk, &[]));
        assert!(unreadable("gz", &junk, &[]));
    }

    #[test]
    fn stems_and_single_files() {
        for (name, want) in [("자료.zip", "자료"), ("묶음.tar.gz", "묶음"), ("묶음.TAR.XZ", "묶음"), ("묶음.tgz", "묶음"), ("v1.2.zip", "v1.2"), ("메모.txt.gz", "메모.txt"), ("그냥.txt", "그냥.txt"), (".zip", ".zip")] {
            assert_eq!(stem(name), want, "{name}");
        }
        assert!(single_file("메모.txt.gz") && single_file("a.ZST"));
        assert!(!single_file("묶음.tar.gz") && !single_file("묶음.Tar.GZ") && !single_file("묶음.tgz") && !single_file("a.zip") && !single_file("a.txt"));
    }

    #[test]
    fn names_windows_cannot_use_are_changed() {
        for (name, want) in [("보고서.docx", "보고서.docx"), ("회의 3:30.txt", "회의 3_30.txt"), ("a.txt:숨은", "a.txt_숨은"), ("끝에 점.", "끝에 점_"), ("끝 빈칸. ", "끝 빈칸__"), ("CON", "_CON"), ("nul.txt", "_nul.txt"), ("왜?*", "왜__"), ("a\\b", "a_b")] {
            assert_eq!(windows_name(name), want, "{name}");
        }
        assert_eq!(windows_name("..."), "___");
    }

    /// 목차 한 줄: 이름과 깃발만 채운다
    fn central(name: &[u8], flags: u16) -> Vec<u8> {
        let mut v = b"PK\x01\x02".to_vec();
        v.resize(46, 0);
        v[8..10].copy_from_slice(&flags.to_le_bytes());
        v[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
        v.extend(name);
        v
    }

    /// 표시 없는 한글 이름: 모두 UTF-8로 읽히면 UTF-8(맥의 압축하기), 아니면 CP949(예전 Windows 프로그램)
    #[test]
    fn zip_names_without_the_flag_are_told_apart() {
        // "한글"을 CP949로
        let cp949 = [0xC7, 0xD1, 0xB1, 0xDB];
        let ascii = central(b"readme.txt", 0);
        assert_eq!(charset_of(&ascii), None);
        assert_eq!(charset_of(&central("한글.txt".as_bytes(), 1 << 11)), None, "표시가 있다");
        assert_eq!(charset_of(&[ascii.clone(), central("한글.txt".as_bytes(), 0)].concat()), Some("UTF-8"));
        assert_eq!(charset_of(&[ascii, central(&cp949, 0)].concat()), Some("CP949"));
        assert_eq!(charset_of(&[central("한글.txt".as_bytes(), 0), central(&cp949, 0)].concat()), Some("CP949"));
        assert_eq!(charset_of(b"PK\x01\x02"), None);
        // 파일에서: 앞에 다른 것이 붙었어도 (스스로 풀리는 exe) 목차를 찾는다
        let dir = std::env::temp_dir().join(format!("sakadu-charset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zip = dir.join("한글.zip");
        let list = central(&cp949, 0);
        let mut bytes = [b"MZ stub".as_slice(), &list].concat();
        let mut end = b"PK\x05\x06".to_vec();
        end.resize(22, 0);
        end[12..16].copy_from_slice(&(list.len() as u32).to_le_bytes());
        bytes.extend(&end);
        std::fs::write(&zip, &bytes).unwrap();
        assert_eq!(zip_charset(&zip.to_string_lossy()), Some("CP949"));
        // zip64: 크기와 자리가 넘쳐 다른 레코드에 적혀 있다
        let mut rec = b"PK\x06\x06".to_vec();
        rec.resize(56, 0);
        rec[40..48].copy_from_slice(&(list.len() as u64).to_le_bytes());
        end[12..20].fill(0xFF);
        std::fs::write(&zip, [list.as_slice(), &rec, &[0; 20], &end].concat()).unwrap();
        assert_eq!(zip_charset(&zip.to_string_lossy()), Some("CP949"));
        assert_eq!(zip_charset(&dir.join("없음.zip").to_string_lossy()), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 표식은 파일에서 읽는다: 0으로 채운 zip과 없는 파일은 읽지 못한 것, 끝 레코드만 있는 빈 zip은 읽은 것
    #[test]
    fn marks_are_read_from_the_file() {
        let dir = std::env::temp_dir().join(format!("sakadu-marks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zeros = dir.join("영.zip");
        std::fs::write(&zeros, vec![0u8; 4096]).unwrap();
        let mut empty = vec![0x50, 0x4b, 0x05, 0x06];
        empty.resize(22, 0);
        let ok = dir.join("빈.zip");
        std::fs::write(&ok, &empty).unwrap();
        assert!(marks_missing(&zeros.to_string_lossy()));
        assert!(!marks_missing(&ok.to_string_lossy()));
        assert!(marks_missing(&dir.join("없음.zip").to_string_lossy()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn archive_of_needs_a_file() {
        let dir = std::env::temp_dir().join(format!("sakadu-arch-lib-{}", std::process::id()));
        let fake_dir = dir.join("폴더.zip");
        std::fs::create_dir_all(&fake_dir).unwrap();
        let file = dir.join("묶음.zip");
        std::fs::write(&file, b"PK").unwrap();
        let d = dir.to_string_lossy().to_string();
        let at = |rel: &[&str]| rel.iter().fold(d.clone(), |p, s| util::join(&p, s));
        let zip = at(&["묶음.zip"]);
        assert_eq!(archive_of(&at(&["폴더.zip", "안"])), None);
        assert_eq!(archive_of(&zip), Some(zip.clone()));
        assert_eq!(archive_of(&at(&["묶음.zip", "사진", "a.jpg"])), Some(zip.clone()));
        assert_eq!(archive_of(&d), None);
        assert!(!inside(&zip));
        assert!(inside(&at(&["묶음.zip", "사진"])));
        assert!(!inside(&at(&["폴더.zip", "안"])));
        // 압축 파일 안의 압축 파일은 바깥 것이 먼저다
        assert_eq!(archive_of(&at(&["묶음.zip", "안.zip", "x"])), Some(zip.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 파일인지 묻는 것은 압축 확장자로 끝나는 조각뿐이고, 맨 앞의 것이 이긴다
    #[test]
    fn archive_of_asks_only_archive_names() {
        let asked = std::cell::RefCell::new(Vec::new());
        let root = if cfg!(windows) { "C:\\자료" } else { "/자료" };
        let path = util::join(&util::join(&util::join(root, "a.zip"), "b.7z"), "c.txt");
        let got = archive_of_with(&path, |p| {
            asked.borrow_mut().push(p.to_string());
            true
        });
        assert_eq!(got, Some(util::join(root, "a.zip")));
        assert_eq!(*asked.borrow(), [util::join(root, "a.zip")]);
    }

    #[test]
    fn inner_paths_use_slashes() {
        let root = if cfg!(windows) { "C:\\자료" } else { "/자료" };
        let zip = util::join(root, "묶음.zip");
        assert_eq!(inner_path(&zip, &zip).as_deref(), Some(""));
        assert_eq!(inner_path(&util::join(&util::join(&zip, "사진"), "여름"), &zip).as_deref(), Some("사진/여름"));
        assert_eq!(inner_path(&util::join(root, "묶음.zipx"), &zip), None);
        assert_eq!(inner_path(root, &zip), None);
    }

    /// 압축 파일 밖을 가리키는 이름은 버리고, 나머지는 "./"·끝 '/'·빈 조각을 뺀 꼴로
    #[test]
    fn entry_names_are_tidied_and_escapes_refused() {
        assert_eq!(entry_path("./사진/a.jpg").as_deref(), Some("사진/a.jpg"));
        assert_eq!(entry_path("사진/").as_deref(), Some("사진"));
        assert_eq!(entry_path("a//b/./c").as_deref(), Some("a/b/c"));
        assert_eq!(entry_path("./"), None);
        assert_eq!(entry_path(""), None);
        for bad in ["../evil", "a/../../evil", "/etc/passwd", "a/.."] {
            assert_eq!(entry_path(bad), None, "{bad}");
        }
        // '..'로 시작할 뿐인 이름은 괜찮다
        assert_eq!(entry_path("..숨김/x").as_deref(), Some("..숨김/x"));
    }

    fn item(path: &str, dir: bool, size: u64) -> Item {
        Item { path: path.to_string(), dir, size, modified: 7 }
    }

    /// 폴더 항목이 따로 없어도 그 안의 항목으로 폴더가 생기고, 맥의 자모로 나뉜 한글 이름은 모아 쓴 꼴로 보이고 찾아진다
    #[test]
    fn children_build_the_folder_tree() {
        // "사진" 폴더를 자모로 나눠 적은 이름 (맥이 만든 zip)
        let nfd = "\u{1109}\u{1161}\u{110c}\u{1175}\u{11ab}";
        let items = [
            item("메모.txt", false, 5),
            item(&format!("{nfd}/바다.jpg"), false, 300),
            item(&format!("{nfd}/여름/노을.jpg"), false, 200),
            item("문서", true, 0),
            item("__MACOSX/._메모.txt", false, 1),
            item(".숨김", false, 1),
        ];
        let top = children(&items, "");
        let seen: Vec<(String, bool, u64)> = top.iter().map(|e| (e.name_string(), e.is_dir(), e.size)).collect();
        let want = [("메모.txt", false, 5), ("사진", true, 0), ("문서", true, 0), ("__MACOSX", true, 0), (".숨김", false, 1)];
        assert_eq!(seen, want.map(|(n, d, s)| (n.to_string(), d, s)));
        assert!(top.iter().filter(|e| e.is_hidden()).map(Entry::name_string).eq(["__MACOSX", ".숨김"]));
        // 모아 쓴 꼴로 쳐도 자모로 적힌 폴더 안이 보인다. 더 깊은 폴더도 폴더로
        let inside: Vec<(String, bool)> = children(&items, "사진").iter().map(|e| (e.name_string(), e.is_dir())).collect();
        assert_eq!(inside, [("바다.jpg".to_string(), false), ("여름".to_string(), true)]);
        assert_eq!(children(&items, "사진/여름").len(), 1);
        assert!(children(&items, "없는 폴더").is_empty());
        assert_eq!(kind_of(&items, "사진"), Some(true));
        assert_eq!(kind_of(&items, "사진/바다.jpg"), Some(false));
        assert_eq!(kind_of(&items, "문서"), Some(true));
        assert_eq!(kind_of(&items, "없음"), None);
        assert_eq!(kind_of(&items, ""), Some(true));
    }

    /// 같은 이름이 두 번 적혔으면(덧붙여 쓴 tar) 한 줄로, 크기는 나중 것. 폴더와 파일이 겹치면 폴더
    #[test]
    fn children_merge_repeated_names() {
        let items = [item("a.txt", false, 1), item("a.txt", false, 9), item("b", false, 3), item("b/c", false, 4)];
        let top: Vec<(String, bool, u64)> = children(&items, "").iter().map(|e| (e.name_string(), e.is_dir(), e.size)).collect();
        assert_eq!(top, [("a.txt".to_string(), false, 9), ("b".to_string(), true, 0)]);
    }

    #[test]
    fn preview_text_lists_folders_first() {
        let items = [item("나.txt", false, 2048), item("가/x", false, 1), item("다.txt", false, 10)];
        let text = archive_text(&children(&items, ""));
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(text, format!("압축 파일 안 · 폴더 1개, 파일 2개\n\n가{sep}\n나.txt · 2.0 KB\n다.txt · 10 B\n"));
    }
}
