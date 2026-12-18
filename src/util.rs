//! 문자열·경로 유틸리티 (Win32 의존 없음).
//! 경로 규칙은 Windows("C:\", "\\서버\공유")를 따른다. 맥·리눅스에서는 "/"로 시작하는 경로를 "/" 구분자로 다루고,
//! 그 밖의 글자는 Windows 규칙 그대로 둔다 (Windows에서는 이 갈래가 아예 없다)

/// n개를 돌아가며 한 칸 옮긴 자리 (back이면 앞으로). 끝에서 처음으로, 처음에서 끝으로 넘어간다
pub fn wrap_step(i: usize, n: usize, back: bool) -> usize {
    if back { (i + n - 1) % n } else { (i + 1) % n }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

/// 시험용: "/a/b" 꼴로 적은 경로를 시험이 도는 OS의 꼴로 (Windows에서는 "C:\a\b").
/// 경로에서 이름을 떼는 규칙이 OS마다 달라, 경로를 쓰는 규칙 시험은 그 OS의 경로로 본다
#[cfg(test)]
pub fn test_path(path: &str) -> String {
    if cfg!(windows) { format!("C:{}", path.replace('/', "\\")) } else { path.to_string() }
}

/// 맥·리눅스 경로("/Users/…")인지. Windows에서는 늘 아니다
fn unix_path(path: &str) -> bool {
    cfg!(not(windows)) && path.starts_with('/')
}

/// 경로의 구분자: 맥·리눅스 경로는 '/', 그 밖에는 '\'
pub fn sep_of(path: &str) -> char {
    if unix_path(path) { '/' } else { '\\' }
}

/// 경로의 루트 길이. "C:\" → 3, "\\server\share\x" → "\\server\share"의 길이, 맥·리눅스 "/…" → 1
pub fn root_len(path: &str) -> usize {
    if unix_path(path) {
        return 1;
    }
    let b = path.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return if b.len() >= 3 && b[2] == b'\\' { 3 } else { 2 };
    }
    if let Some(rest) = path.strip_prefix("\\\\") {
        let mut seps = 0;
        for (i, ch) in rest.char_indices() {
            if ch == '\\' {
                seps += 1;
                if seps == 2 {
                    return 2 + i;
                }
            }
        }
        return path.len();
    }
    0
}

/// 사용자 입력 경로 정규화: 따옴표 제거, '/'→'\', 드라이브 문자 대문자, 루트가 아닌 끝 '\' 제거
pub fn normalize(path: &str) -> String {
    if cfg!(not(windows)) {
        // 맥·리눅스 경로는 따옴표와 루트가 아닌 끝 '/'만 정리한다 ('\'는 이름에 쓸 수 있는 글자)
        let t = path.trim().trim_matches('"');
        if t.starts_with('/') {
            let mut s = t.to_string();
            while s.len() > 1 && s.ends_with('/') {
                s.pop();
            }
            return s;
        }
    }
    let mut s = path.trim().trim_matches('"').replace('/', "\\");
    if s.len() >= 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic() {
        let up = s[..1].to_ascii_uppercase();
        s.replace_range(..1, &up);
        if s.len() == 2 {
            s.push('\\');
        }
    }
    while s.len() > root_len(&s).max(1) && s.ends_with('\\') {
        s.pop();
    }
    s
}

pub fn join(dir: &str, name: &str) -> String {
    let sep = sep_of(dir);
    if dir.ends_with(sep) { format!("{dir}{name}") } else { format!("{dir}{sep}{name}") }
}

/// 상위 폴더. 루트면 None
pub fn parent(path: &str) -> Option<String> {
    let r = root_len(path);
    if r == 0 || path.len() <= r {
        return None;
    }
    let idx = path.rfind(sep_of(path))?;
    if idx >= r {
        return Some(path[..idx].to_string());
    }
    Some(if r == 2 { format!("{}\\", &path[..2]) } else { path[..r].to_string() })
}

/// 마지막 구성 요소. 루트면 루트 표시("C:", "\\server\share")
pub fn file_name(path: &str) -> &str {
    let r = root_len(path);
    if path.len() <= r {
        return path.trim_end_matches('\\');
    }
    path[r..].rsplit(sep_of(path)).find(|s| !s.is_empty()).unwrap_or("")
}

/// 경로 표시줄용 (표시 이름, 전체 경로) 목록
pub fn segments(path: &str) -> Vec<(String, String)> {
    let r = root_len(path);
    let root = &path[..r];
    let mut cur = if root.len() == 2 { format!("{root}\\") } else { root.to_string() };
    let mut out = vec![(root.trim_end_matches('\\').to_string(), cur.clone())];
    for part in path[r..].split(sep_of(path)).filter(|p| !p.is_empty()) {
        cur = join(&cur, part);
        out.push((part.to_string(), cur.clone()));
    }
    out
}

pub fn eq_path(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    // 양쪽이 ASCII라면 위 비교로 충분하다. 한쪽에만 비ASCII 문자가 있어도 소문자는 같을 수 있다 (K → k)
    (!a.is_ascii() || !b.is_ascii()) && a.to_lowercase() == b.to_lowercase()
}

/// path가 dir 자신이거나 그 안이면 dir 다음 부분: 같으면 "", 안이면 구분자(sep)로 시작하는 나머지. 아니면 None.
/// 대소문자는 eq_path처럼 가리지 않는다. dir 끝의 구분자는 없는 것으로 본다 ("C:\"도 "/"도 뿌리로 맞는다).
/// 한글처럼 여러 바이트인 글자 가운데를 자르지 않게 글자 경계에서만 비교한다
pub fn rest_under<'a>(path: &'a str, dir: &str, sep: char) -> Option<&'a str> {
    let d = dir.trim_end_matches(sep);
    let ends_there = |i: usize| path[i..].is_empty() || path[i..].starts_with(sep);
    // 보통은 dir과 같은 바이트 길이에서 맞는다
    if path.get(..d.len()).is_some_and(|h| eq_path(h, d)) {
        return ends_there(d.len()).then(|| &path[d.len()..]);
    }
    // 대문자와 소문자의 바이트 길이가 다른 글자(Ⱥ와 ⱥ)가 있으면 길이가 달라진다: 구분자 자리와 끝에서 하나씩 맞춰 본다
    path.match_indices(sep).map(|(i, _)| i).chain([path.len()]).find(|&i| eq_path(&path[..i], d)).map(|i| &path[i..])
}

/// 파일 이름에 쓸 수 없는 문자가 있으면 그 문자를 돌려준다
pub fn invalid_name_char(name: &str) -> Option<char> {
    name.chars().find(|c| bad_name_char(*c))
}

/// 파일 이름(경로여도 된다)의 확장자, 소문자로. 없으면 "".
/// 점으로 시작하는 이름(".gitignore")은 Windows에서는 탐색기처럼 "gitignore", 맥에서는 Finder처럼 확장자 없음으로 본다
pub fn ext_lower(name: &str) -> String {
    match file_name(name).rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() || cfg!(windows) => ext.to_lowercase(),
        _ => String::new(),
    }
}

/// 두 경로가 같은 파일인지 (실제 경로로 풀어 대소문자 없이 비교한다). 어느 쪽이든 풀지 못하면 false
pub fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => eq_path(&a.to_string_lossy(), &b.to_string_lossy()),
        _ => false,
    }
}

/// Windows 파일 이름에 쓸 수 없는 글자 (예약 글자와 제어 문자)
pub fn bad_name_char(c: char) -> bool {
    reserved_name_char(c) || (c as u32) < 0x20
}

/// Windows 파일 이름의 예약 글자 \ / : * ? " < > | (키 입력을 막을 때 쓴다: 제어 문자는 Backspace·Enter 같은 키라 막지 않는다)
pub fn reserved_name_char(c: char) -> bool {
    matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}

/// 이름에 쓸 수 없는 글자 c를 알리는 말
pub fn bad_char_text(c: char) -> String {
    if (c as u32) < 0x20 { "이름에 쓸 수 없는 제어 문자가 들어 있어요".to_string() } else { format!("이름에는 {c} 문자를 쓸 수 없어요") }
}

/// 파일·폴더 이름으로 쓸 수 없으면 그 까닭 (쓸 수 없는 문자, Windows 예약 이름)
pub fn name_problem(name: &str) -> Option<String> {
    if let Some(c) = invalid_name_char(name) {
        return Some(bad_char_text(c));
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |p: &str| stem.len() == 4 && stem.starts_with(p) && matches!(stem.as_bytes()[3], b'1'..=b'9');
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT") {
        return Some(format!("‘{stem}’ 이름은 Windows가 따로 써서 쓸 수 없어요"));
    }
    None
}

/// 설정 파일(세션·즐겨찾기·작업 공간·단축키)을 두는 폴더. Windows는 %APPDATA%\Sakadu, 맥은 ~/Library/Application Support/Sakadu
pub fn config_dir() -> Option<std::path::PathBuf> {
    if let Some(dir) = config_dir_override().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(dir);
    }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library").join("Application Support"));
    base.map(|b| b.join("Sakadu"))
}

/// 사용자별 캐시·기록을 두는 폴더 %LOCALAPPDATA%\Sakadu (Windows만)
#[cfg(windows)]
pub fn local_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Sakadu"))
}

fn config_dir_override() -> &'static std::sync::Mutex<Option<std::path::PathBuf>> {
    static DIR: std::sync::OnceLock<std::sync::Mutex<Option<std::path::PathBuf>>> = std::sync::OnceLock::new();
    DIR.get_or_init(Default::default)
}

/// 확인용: 설정 폴더를 다른 곳(임시 폴더)으로 돌린다. 앱의 자체 시험과 그림 찍기가 사용자의 설정 파일을 읽거나 쓰지 않게 한다.
/// None이면 원래 폴더로 되돌린다
pub fn set_config_dir(dir: Option<std::path::PathBuf>) {
    *config_dir_override().lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

/// 설정 파일을 처음 고쳐 쓰기 전에 그때의 모습을 한 번만 남긴다 ("이름.tag.확장자"). 이미 남겼거나 원본이 없으면 그대로 둔다.
/// 남아 있거나 남길 것이 없으면 true
pub fn keep_first(path: &std::path::Path, tag: &str) -> bool {
    keep_copy(path, tag, false).is_ok()
}

/// 처음 모습은 한 번만 남기고, 깨진 파일은 같은 초에 바뀌었어도 내용이 다르면 따로 남긴다
fn keep_copy(path: &std::path::Path, tag: &str, check_contents: bool) -> std::io::Result<()> {
    use std::fs;
    if !path.try_exists()? {
        return Ok(());
    }
    let stem = path.file_stem().ok_or_else(|| std::io::Error::other("설정 파일 이름 없음"))?.to_string_lossy();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut kept = path.with_file_name(format!("{stem}.{tag}{ext}"));
    let mut n = 1;
    while kept.try_exists()? {
        if !fs::symlink_metadata(&kept)?.is_file() {
            return Err(std::io::Error::other("사본 자리에 다른 항목이 있어요"));
        }
        if !check_contents || fs::read(&kept)? == fs::read(path)? {
            return Ok(());
        }
        kept = path.with_file_name(format!("{stem}.{tag}-{n}{ext}"));
        n += 1;
    }
    // 복사 중 공간이 모자라도 다음 저장에서 덜 쓴 파일을 완성된 사본으로 보지 않는다
    let mut src = fs::File::open(path)?;
    let tmp = kept.with_added_extension(format!("tmp-{}", std::process::id()));
    let mut out = fs::File::create_new(&tmp)?;
    let result = (|| {
        std::io::copy(&mut src, &mut out)?;
        out.set_permissions(src.metadata()?.permissions())?;
        out.sync_all()?;
        drop(out);
        fs::rename(&tmp, kept)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

/// 설정 파일을 읽는다. 없으면 None. 있는데 글로 읽히지 않으면(다른 인코딩으로 저장됐거나 깨진 파일) 옆에 그대로 남겨 두고 None:
/// 앱은 기본값으로 시작해 곧 그 파일을 새로 쓰므로, 남겨 두지 않으면 작업 공간·즐겨찾기가 말없이 사라진다
///
/// 없는 것 말고 다른 까닭으로 못 읽으면(백신·OneDrive가 잠깐 잡고 있음, 권한) 몇 번 다시 해 본다. 그래도 못 읽으면 None이지만,
/// 다음에 그 파일을 쓰기 전에 사본을 남기게 적어 둔다 (write_config): 있는 파일을 기본값으로 말없이 덮어쓰지 않으려고
pub fn read_config(path: &std::path::Path) -> Option<String> {
    let mut tries = 0;
    let bytes = loop {
        match std::fs::read(path) {
            Ok(b) => break b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) if tries < 3 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => {
                mark_unread(path);
                return None;
            }
        }
    };
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(_) => {
            keep_or_retry(path);
            None
        }
    }
}

/// 있는데 읽지 못한 설정 파일들 (read_config가 적고 write_config가 덮어쓰기 전에 사본을 남긴다)
fn unread_configs() -> &'static std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>> {
    static SET: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>>> = std::sync::OnceLock::new();
    SET.get_or_init(Default::default)
}

/// 읽지 못한 설정 파일의 사본을 같은 폴더에 남긴다 ("이름.broken-고친 시각.확장자"). 같은 파일은 한 번만 남긴다
/// 사본이 있거나(이번에 남겼거나 전에 남김) 남길 원본이 없으면 true
pub fn keep_aside(path: &std::path::Path) -> bool {
    let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    keep_copy(path, &format!("broken-{stamp}"), true).is_ok()
}

fn mark_unread(path: &std::path::Path) {
    unread_configs().lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf());
}

/// 잘못된 형식도 읽기 오류와 마찬가지로, 사본을 만들지 못하면 다음 저장 전에 다시 시도한다
fn keep_or_retry(path: &std::path::Path) {
    if !keep_aside(path) {
        mark_unread(path);
    }
}

/// 설정 폴더 안의 파일 경로 ("session.txt" → %APPDATA%\Sakadu\session.txt)
pub fn config_file(name: &str) -> Option<std::path::PathBuf> {
    config_dir().map(|d| d.join(name))
}

/// 설정 폴더의 파일을 읽어 parse로 푼다. 없거나 읽지 못하면 None.
/// parse가 알아보지 못하면(None) 사본을 남기고 None: 앱은 기본값으로 시작해 곧 그 파일을 새로 쓰기 때문이다
pub fn load_config<T>(name: &str, parse: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    let path = config_file(name)?;
    let text = read_config(&path)?;
    let v = parse(&text);
    if v.is_none() {
        keep_or_retry(&path);
    }
    v
}

/// 설정 폴더의 파일에 쓴다 (write_config)
pub fn save_config(name: &str, text: &str) -> std::io::Result<()> {
    let path = config_file(name).ok_or_else(|| std::io::Error::other("APPDATA 없음"))?;
    write_config(&path, text)
}

/// 설정 글의 머리 줄이 header면 그 뒤의 줄들. 메모장 등이 붙이는 UTF-8 BOM과 머리 줄 앞뒤 빈칸은 무시한다
pub fn config_lines<'a>(text: &'a str, header: &str) -> Option<std::str::Lines<'a>> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    (lines.next()?.trim() == header).then_some(lines)
}

/// 빈 파일이거나 headers 가운데 하나로 시작하는 설정 글인지 (빈 파일도 아는 형식으로 친다)
pub fn known_config(text: &str, headers: &[&str]) -> bool {
    text.trim_start_matches('\u{feff}').trim().is_empty() || headers.iter().any(|h| config_lines(text, h).is_some())
}

/// 설정 파일을 쓴다. 쓰는 도중 종료돼도 기존 파일이 깨지지 않게 임시 파일에 쓰고 디스크에 내린 뒤 바꿔 넣는다
/// (내리지 않고 바꾸면 전원이 나갔을 때 빈 파일만 남을 수 있다)
pub fn write_config(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // 시작할 때 읽지 못했던 파일이면 덮어쓰기 전에 사본을 남긴다 (그 내용을 앱이 모르고 기본값으로 쓰려는 참이다)
    // 사본을 못 남겼으면(아직 잠겨 있음) 쓰지 않고 표시도 그대로 둔다: 다음 저장 때 다시 해 본다
    {
        let mut unread = unread_configs().lock().unwrap_or_else(|e| e.into_inner());
        if unread.contains(path) {
            if !keep_aside(path) {
                return Err(std::io::Error::other("읽지 못한 설정 파일의 사본을 아직 남기지 못했어요"));
            }
            unread.remove(path);
        }
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(tmp, path)
}

/// 천 단위 쉼표 (12345 → "12,345")
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 네트워크 공유 주소의 앞부분 (맥 Finder의 '서버에 연결'이 받는 것)
const SHARE_SCHEMES: [&str; 5] = ["smb", "cifs", "afp", "nfs", "ftp"];

/// 친 글이 네트워크 공유 주소(smb://, cifs://, afp://, nfs://, ftp://)면 연결에 쓸 주소로 돌려준다 (맥 주소 칸).
/// 앞부분은 소문자로, 공백·한글처럼 주소에 그대로 쓸 수 없는 글자는 %로 바꾼다 (이미 %로 바꾼 것은 그대로 둔다).
/// 서버 이름이 없으면 None
pub fn share_url(text: &str) -> Option<String> {
    let (scheme, rest) = text.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !SHARE_SCHEMES.contains(&scheme.as_str()) {
        return None;
    }
    // 서버: 첫 '/' 앞에서 사용자 이름(…@) 뒤
    let server = rest.split('/').next().unwrap_or_default();
    let host = server.rsplit('@').next().unwrap_or_default();
    if host.is_empty() || host.starts_with(':') {
        return None;
    }
    let mut out = format!("{scheme}://");
    for b in rest.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~:/@!$&'()*+,;=%[]".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 읽히지 않는 설정 파일은 사본을 남기고, 없는 파일과 멀쩡한 파일은 그대로
    #[test]
    fn an_unreadable_config_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("sakadu-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("workspaces.txt");
        assert_eq!(read_config(&file), None);
        write_config(&file, "sakadu-workspaces 1\n").unwrap();
        assert_eq!(read_config(&file).as_deref(), Some("sakadu-workspaces 1\n"));
        assert!(!dir.join("workspaces.tmp").exists());
        let asides = || std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("workspaces.broken-")).count();
        assert_eq!(asides(), 0);
        // 메모장에서 UTF-16으로 저장한 파일
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain("sakadu-workspaces 1\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        std::fs::write(&file, &wide).unwrap();
        assert_eq!(read_config(&file), None);
        assert_eq!(read_config(&file), None);
        assert_eq!(asides(), 1, "one copy, however often it is read");
        let aside = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).find(|e| e.file_name().to_string_lossy().contains(".broken-")).unwrap();
        assert!(aside.file_name().to_string_lossy().ends_with(".txt"));
        assert_eq!(std::fs::read(aside.path()).unwrap(), wide);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_partial_copy_cannot_stand_in_for_the_original() {
        let dir = std::env::temp_dir().join(format!("sakadu-config-partial-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("session.txt");
        std::fs::write(&file, [0xff, 0xfe]).unwrap();
        let stamp = std::fs::metadata(&file).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let copy = dir.join(format!("session.broken-{stamp}.txt"));
        std::fs::write(&copy, [0xff]).unwrap();
        assert!(keep_aside(&file));
        assert!(keep_aside(&file));
        assert_eq!(std::fs::read(&copy).unwrap(), [0xff]);
        assert_eq!(std::fs::read(dir.join(format!("session.broken-{stamp}-1.txt"))).unwrap(), [0xff, 0xfe]);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_backup_blocks_writes_until_the_original_is_preserved() {
        let dir = std::env::temp_dir().join(format!("sakadu-config-retry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("session.txt");
        std::fs::write(&file, [0xff, 0xfe]).unwrap();
        // 사본 자리를 폴더로 막아 둔다. 쓰기 권한과 상관없이 실패를 재현한다
        let stamp = std::fs::metadata(&file).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let copy = dir.join(format!("session.broken-{stamp}.txt"));
        std::fs::create_dir(&copy).unwrap();
        assert_eq!(read_config(&file), None);
        assert!(write_config(&file, "new").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0xfe]);
        std::fs::rename(&copy, dir.join("blocker")).unwrap();
        let pending = copy.with_added_extension(format!("tmp-{}", std::process::id()));
        std::fs::write(&pending, [0xff]).unwrap();
        assert!(write_config(&file, "new").is_err());
        assert_eq!(std::fs::read(&pending).unwrap(), [0xff]);
        std::fs::rename(&pending, dir.join("partial")).unwrap();
        write_config(&file, "new").unwrap();
        assert!(!pending.exists());
        assert_eq!(std::fs::read(&copy).unwrap(), [0xff, 0xfe]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 다른 프로그램이 잠깐 잡고 있어 시작할 때 못 읽은 설정 파일은, 앱이 기본값을 쓰기 전에 사본을 남긴다
    #[cfg(windows)]
    #[test]
    fn a_config_file_locked_at_start_is_kept_before_it_is_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("sakadu-config-locked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("favorites.txt");
        std::fs::write(&file, "sakadu-favorites 2\nitem\t자료\tC:\\자료\tdir\n").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        assert_eq!(read_config(&file), None);
        // 아직 잠겨 있으면 사본을 못 남기니 쓰지 않는다 (원본 그대로)
        assert!(write_config(&file, "sakadu-favorites 2\n").is_err());
        drop(lock);
        assert!(std::fs::read_to_string(&file).unwrap().contains("자료\tdir"));
        write_config(&file, "sakadu-favorites 2\n").unwrap();
        let aside = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).find(|e| e.file_name().to_string_lossy().starts_with("favorites.broken-")).expect("copy kept");
        assert!(std::fs::read_to_string(aside.path()).unwrap().contains("C:\\자료"));
        // 한 번만: 다음 저장은 그냥 쓴다
        write_config(&file, "sakadu-favorites 2\n").unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains(".broken-")).count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn grouped_puts_commas_every_three_digits() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(1234567), "1,234,567");
    }

    /// 쓸 수 없는 문자와 Windows 예약 이름은 막고, 비슷하지만 괜찮은 이름은 통과시킨다
    #[test]
    fn name_problem_blocks_reserved_and_invalid() {
        for bad in ["a?b.txt", "보고서:최종.xlsx", "CON", "con.txt", "Nul.docx", "COM1.log", "lpt9"] {
            assert!(name_problem(bad).is_some(), "{bad}");
        }
        for ok in ["보고서.xlsx", "CONTRACT.pdf", "COM0.txt", "COM10.txt", "console", ".gitignore", "aux2"] {
            assert!(name_problem(ok).is_none(), "{ok}");
        }
    }

    #[test]
    fn root_lengths() {
        assert_eq!(root_len("C:\\"), 3);
        assert_eq!(root_len("C:\\Users"), 3);
        assert_eq!(root_len("C:"), 2);
        assert_eq!(root_len("\\\\srv\\share"), 11);
        assert_eq!(root_len("\\\\srv\\share\\dir"), 11);
        assert_eq!(root_len("relative"), 0);
    }

    #[test]
    fn normalizes_input() {
        assert_eq!(normalize("c:/users/"), "C:\\users");
        assert_eq!(normalize("c:"), "C:\\");
        assert_eq!(normalize("\"D:\\Work\\\""), "D:\\Work");
        assert_eq!(normalize("C:\\"), "C:\\");
        assert_eq!(normalize("\\\\srv\\share\\"), "\\\\srv\\share");
    }

    #[test]
    fn parents() {
        assert_eq!(parent("C:\\a\\b").as_deref(), Some("C:\\a"));
        assert_eq!(parent("C:\\a").as_deref(), Some("C:\\"));
        assert_eq!(parent("C:\\"), None);
        assert_eq!(parent("\\\\srv\\share\\x").as_deref(), Some("\\\\srv\\share"));
        assert_eq!(parent("\\\\srv\\share"), None);
    }

    #[test]
    fn names_and_segments() {
        assert_eq!(file_name("C:\\a\\b.txt"), "b.txt");
        assert_eq!(file_name("C:\\"), "C:");
        assert_eq!(join("C:\\", "a"), "C:\\a");
        assert_eq!(join("C:\\a", "b"), "C:\\a\\b");
        let s = segments("C:\\Users\\hong");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], ("C:".to_string(), "C:\\".to_string()));
        assert_eq!(s[2], ("hong".to_string(), "C:\\Users\\hong".to_string()));
    }

    /// 맥·리눅스 경로: "/" 루트와 "/" 구분자. 드라이브 문자 경로는 위의 Windows 규칙 그대로
    #[cfg(not(windows))]
    #[test]
    fn unix_paths() {
        assert_eq!(root_len("/"), 1);
        assert_eq!(root_len("/Users/hong"), 1);
        assert_eq!(normalize(" \"/Users/hong/문서/\" "), "/Users/hong/문서");
        assert_eq!(normalize("/"), "/");
        assert_eq!(join("/", "Users"), "/Users");
        assert_eq!(join("/Users", "hong"), "/Users/hong");
        assert_eq!(parent("/Users/hong").as_deref(), Some("/Users"));
        assert_eq!(parent("/Users").as_deref(), Some("/"));
        assert_eq!(parent("/"), None);
        assert_eq!(file_name("/Users/hong/a\\b.txt"), "a\\b.txt");
        assert_eq!(file_name("/"), "/");
        let s = segments("/Users/hong");
        let want = [("/", "/"), ("Users", "/Users"), ("hong", "/Users/hong")];
        assert_eq!(s, want.map(|(a, b)| (a.to_string(), b.to_string())));
    }

    #[test]
    fn config_dir_is_the_app_folder() {
        let d = config_dir().expect("설정 폴더");
        assert!(d.ends_with("Sakadu"));
        #[cfg(not(windows))]
        assert!(d.ends_with("Library/Application Support/Sakadu"), "{d:?}");
    }

    /// 처음 고쳐 쓰기 전의 모습은 한 번만 남는다: 그 뒤에 원본이 바뀌어도 남긴 것은 그대로
    #[test]
    fn the_first_copy_is_kept_once() {
        let dir = std::env::temp_dir().join(format!("sakadu-keep-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("workspaces.txt");
        assert!(keep_first(&file, "before"), "없는 파일은 남길 것이 없다");
        assert!(!dir.join("workspaces.before.txt").exists());
        std::fs::write(&file, "처음").unwrap();
        assert!(keep_first(&file, "before"));
        std::fs::write(&file, "나중").unwrap();
        assert!(keep_first(&file, "before"));
        assert_eq!(std::fs::read_to_string(dir.join("workspaces.before.txt")).unwrap(), "처음");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_chars() {
        assert_eq!(invalid_name_char("a?b"), Some('?'));
        assert_eq!(invalid_name_char("보고서 (최종).txt"), None);
    }

    /// 키 입력은 예약 글자만 막고(Backspace·Enter는 제어 문자라 통과), 붙여넣은 이름은 제어 문자까지 거른다
    #[test]
    fn reserved_and_control_chars() {
        assert!(reserved_name_char('?') && bad_name_char('?'));
        assert!(!reserved_name_char('\u{8}') && !reserved_name_char('\r'));
        assert!(bad_name_char('\t') && bad_name_char('\u{1}'));
        assert!(!bad_name_char('가') && !bad_name_char(' '));
        assert_eq!(bad_char_text('*'), "이름에는 * 문자를 쓸 수 없어요");
        assert_eq!(bad_char_text('\t'), "이름에 쓸 수 없는 제어 문자가 들어 있어요");
    }

    /// 확장자: 소문자로, 경로면 이름만 본다. 점으로 시작하는 이름은 Windows만 확장자로 친다
    #[test]
    fn ext_lower_rules() {
        assert_eq!(ext_lower("photo.JPG"), "jpg");
        assert_eq!(ext_lower(&test_path("/사진/a.tar.GZ")), "gz");
        assert_eq!(ext_lower("Makefile"), "");
        assert_eq!(ext_lower("이름."), "");
        assert_eq!(ext_lower(".gitignore"), if cfg!(windows) { "gitignore" } else { "" });
    }

    /// 설정 글의 머리 줄: BOM과 앞뒤 빈칸은 무시하고, 빈 파일은 아는 형식으로 친다
    #[test]
    fn config_header_rules() {
        let lines: Vec<&str> = config_lines("\u{feff}sakadu-x 1 \nA\nB", "sakadu-x 1").unwrap().collect();
        assert_eq!(lines, ["A", "B"]);
        assert!(config_lines("sakadu-x 2\nA", "sakadu-x 1").is_none());
        assert!(config_lines("", "sakadu-x 1").is_none());
        assert!(known_config("\u{feff} \n", &["sakadu-x 1"]));
        assert!(known_config("sakadu-x 2\n", &["sakadu-x 1", "sakadu-x 2"]));
        assert!(!known_config("something\n", &["sakadu-x 1"]));
    }

    /// 폴더 아래: 같은 경로는 "", 안은 구분자로 시작하는 나머지. 이름 중간("a"와 "ab")과 글자 가운데는 맞추지 않는다
    #[test]
    fn rest_under_rules() {
        assert!(eq_path("K.txt", "k.txt"));
        assert!(!eq_path("ab.txt", "abc.txt"));
        assert_eq!(rest_under("C:\\Tmp\\a", "c:\\tmp", '\\'), Some("\\a"));
        assert_eq!(rest_under("C:\\tmp", "C:\\tmp\\", '\\'), Some(""));
        assert_eq!(rest_under("C:\\tmp\\ab", "C:\\tmp\\a", '\\'), None);
        assert_eq!(rest_under("C:\\tmp\\한글", "C:\\tmp\\a", '\\'), None);
        assert_eq!(rest_under("C:\\사용자\\hong", "C:\\", '\\'), Some("\\사용자\\hong"));
        assert_eq!(rest_under("/Users/hong", "/", '/'), Some("/Users/hong"));
        assert_eq!(rest_under("C:\\tm", "C:\\tmp", '\\'), None);
        // 대소문자의 바이트 길이가 다른 글자: Ⱥ(2바이트)와 ⱥ(3바이트)
        assert_eq!(rest_under("C:\\ⱥ\\file.txt", "C:\\Ⱥ", '\\'), Some("\\file.txt"));
        assert_eq!(rest_under("C:\\Ⱥ\\file.txt", "C:\\ⱥ\\", '\\'), Some("\\file.txt"));
        assert_eq!(rest_under("C:\\ⱥ", "C:\\Ⱥ", '\\'), Some(""));
        assert_eq!(rest_under("C:\\ⱥb\\x", "C:\\Ⱥ", '\\'), None);
    }

    /// 같은 파일: 실제 경로로 풀어 비교한다. 없는 파일은 같다고 하지 않는다
    #[test]
    fn same_file_resolves_paths() {
        let dir = std::env::temp_dir().join(format!("sakadu-same-file-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("sub"));
        let file = dir.join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(same_file(&file, &dir.join("sub").join("..").join("a.txt")));
        assert!(!same_file(&file, &dir.join("없음.txt")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 네트워크 공유 주소: 아는 앞부분만, 서버 이름이 있을 때만. 공백과 한글은 %로 바꾸고 이미 바꾼 것은 그대로
    #[test]
    fn share_urls() {
        assert_eq!(share_url("smb://nas.local/사진 폴더").as_deref(), Some("smb://nas.local/%EC%82%AC%EC%A7%84%20%ED%8F%B4%EB%8D%94"));
        assert_eq!(share_url("  SMB://hong@NAS/share  ").as_deref(), Some("smb://hong@NAS/share"));
        assert_eq!(share_url("afp://nas/a%20b/").as_deref(), Some("afp://nas/a%20b/"));
        for ok in ["cifs://nas/x", "nfs://192.0.2.1/export", "ftp://ftp.example.com", "smb://nas:445/share"] {
            assert!(share_url(ok).is_some(), "{ok}");
        }
        for no in ["smb://", "smb:///share", "smb://user@/share", "http://nas/share", "/Volumes/nas", "smb:/nas", "~/smb://nas", "smb://:445/x"] {
            assert_eq!(share_url(no), None, "{no}");
        }
    }
}
