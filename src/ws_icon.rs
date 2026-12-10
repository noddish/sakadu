//! 작업 공간 아이콘: 사용자가 고른 PNG를 설정 폴더의 icons\<식별자>.png로 넣어 두고, workspaces.txt에는 식별자만 적는다 (wsicon=).
//! 고른 원본 파일은 넣을 때 한 번만 읽는다: 옮기거나 지워도 아이콘은 남는다. 그릴 때는 넣어 둔 사본에서 미리 풀어 둔 그림만 쓴다.
//! 식별자는 파일 내용의 해시라, 같은 그림을 여러 공간에 쓰면 사본은 하나다.
//! 그림을 푸는 일(decode)은 앱이 넘긴다 (Windows는 WIC). 풀리지 않는 파일은 넣지 않고, 사본이 없거나 풀리지 않으면 기본 그림(가방, DEFAULT_GLYPH)으로 보인다.
//! 고를 수 있는 기본 아이콘(BUILTIN)은 사본 없이 wsicon=에 그 이름만 적는다. 이 이름을 모르는 예전 빌드에서는 기본 그림으로 보인다

use crate::workspaces::Workspaces;
use std::path::{Path, PathBuf};

/// 고를 수 있는 파일의 크기와 한 변의 길이: 시작할 때마다 푸는 그림이라 작게 묶어 둔다
pub const MAX_BYTES: u64 = 1024 * 1024;
pub const MAX_SIDE: u32 = 1024;

/// 직접 만드는 그림의 규격 (메뉴에 그대로 보인다). 레일에는 24×24로 보이고, 400% 배율까지 또렷하려면 96×96이면 된다.
/// 그림은 색을 바꾸지 않고 공간 색 판 위에 그대로 올리므로 배경은 투명하게 둔다
pub const CUSTOM_SPEC: &str = "정사각형 PNG · 96×96 권장 · 투명 배경";

/// 아이콘을 고르지 않은 공간의 그림: 가방 (Segoe 아이콘 글꼴). 예전의 "work"(업무)도 이 그림이다
pub const DEFAULT_GLYPH: u16 = 0xE821;

/// 고를 수 있는 기본 아이콘: (wsicon=에 적는 이름, 메뉴에 보이는 이름, 그릴 글자 번호).
/// 번호는 Segoe 아이콘 글꼴의 것(0xE000~0xF8FF)이거나, 그 밖이면 앱이 그 글자 모양을 격자 위 획으로 직접 그린다 (日·月·年, Windows gfx::han).
/// 이름은 직접 고른 그림의 식별자(16진수 16자)와 겹치지 않는다. 차례는 메뉴의 차례이고 GROUP_STARTS에서 묶음이 나뉜다
pub const BUILTIN: [(&str, &str, u16); 40] = [
    // 기간
    ("day", "일간", 0x65E5),
    ("month", "월간", 0x6708),
    ("year", "연간", 0x5E74),
    // 업무
    ("project", "프로젝트", 0xEADF),
    ("coupon", "쿠폰", 0xE8EC),
    ("campaign", "캠페인", 0xE7C1),
    ("marketing", "마케팅", 0xE789),
    ("accounting", "회계", 0xE8EF),
    ("sales", "매출", 0xEAFC),
    ("analytics", "분석", 0xEB05),
    ("report", "보고서", 0xE9F9),
    ("todo", "할 일", 0xE9D5),
    ("payment", "결제", 0xE8C7),
    ("finance", "금융", 0xE825),
    ("order", "주문", 0xE7BF),
    ("stock", "재고", 0xE7B8),
    ("customer", "고객", 0xE77B),
    ("team", "팀", 0xE902),
    ("meeting", "회의", 0xE8F2),
    ("support", "상담", 0xE8BD),
    ("idea", "아이디어", 0xEA80),
    ("deadline", "마감", 0xE823),
    ("urgent", "긴급", 0xE945),
    // 일상
    ("home", "집", 0xE80F),
    ("document", "문서", 0xE8A5),
    ("picture", "사진", 0xE8B9),
    ("music", "음악", 0xE8D6),
    ("video", "영상", 0xE714),
    ("download", "다운로드", 0xE896),
    ("code", "코드", 0xE943),
    ("game", "게임", 0xE7FC),
    ("globe", "웹", 0xE774),
    ("people", "사람", 0xE716),
    ("mail", "메일", 0xE715),
    ("calendar", "일정", 0xE787),
    ("shop", "쇼핑", 0xE719),
    ("study", "공부", 0xE7BE),
    ("heart", "하트", 0xEB51),
    ("star", "별", 0xE734),
    ("cloud", "구름", 0xE753),
];

/// BUILTIN에서 새 묶음이 시작하는 차례 (기간 | 업무 | 일상). 메뉴는 여기서 구분선을 넣는다
pub const GROUP_STARTS: [usize; 2] = [3, 23];

/// 기본 아이콘의 글자 번호. 기본 아이콘의 이름이 아니면 None
pub fn builtin(id: &str) -> Option<u16> {
    BUILTIN.iter().find(|b| b.0 == id).map(|b| b.2)
}

/// 그릴 글자 번호: 고른 기본 아이콘, 아니면 가방 (고른 그림이 있으면 앱이 그 그림을 쓴다).
/// 예전 빌드가 적은 "work"처럼 지금 목록에 없는 이름도 가방이다
pub fn glyph_or_default(id: &str) -> u16 {
    builtin(id).unwrap_or(DEFAULT_GLYPH)
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug)]
pub enum IconError {
    /// 고른 파일을 읽지 못했다
    Read(std::io::Error),
    NotPng,
    TooBig,
    /// PNG 머리는 맞지만 그림으로 풀리지 않는다 (깨진 파일)
    Decode,
    /// 설정 폴더에 넣지 못했다
    Write(std::io::Error),
}

impl IconError {
    /// 사용자에게 보일 말
    pub fn message(&self) -> String {
        match self {
            IconError::Read(e) => format!("그림 파일을 읽지 못했어요.\n{}", crate::errtext::io(e)),
            IconError::NotPng => "PNG 그림만 아이콘으로 쓸 수 있어요.".to_string(),
            IconError::TooBig => format!("그림이 너무 커요. 1MB, {MAX_SIDE}×{MAX_SIDE} 픽셀까지 쓸 수 있어요."),
            IconError::Decode => "그림을 열 수 없어요. 파일이 깨졌거나 보이는 부분이 없는 그림일 수 있어요.".to_string(),
            IconError::Write(e) => format!("아이콘을 저장하지 못했어요.\n{}", crate::errtext::io(e)),
        }
    }
}

/// 아이콘 사본을 두는 폴더 (설정 폴더 아래 icons)
pub fn dir() -> Option<PathBuf> {
    crate::util::config_dir().map(|d| d.join("icons"))
}

/// 식별자로 쓸 수 있는 글자인가: 영문 소문자·숫자만, 32자까지 (파일 이름이 되므로 경로 글자는 받지 않는다)
pub fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

/// 그 식별자의 사본 자리. 식별자가 이상하면 None
pub fn path_in(dir: &Path, id: &str) -> Option<PathBuf> {
    valid_id(id).then(|| dir.join(format!("{id}.png")))
}

/// PNG 머리(서명과 IHDR)에서 읽은 가로·세로. PNG가 아니면 None
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let be = |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Some((be(16), be(20))).filter(|(w, h)| *w > 0 && *h > 0)
}

/// 파일 내용의 식별자 (FNV-1a 64비트, 16진수 16자)
fn content_id(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{hash:016x}")
}

/// 고른 파일 src를 확인하고 dir에 넣는다: 크기와 PNG 머리를 보고, 사본을 임시 이름으로 쓴 뒤 decode로 풀어 본다.
/// 풀린 뒤에만 <식별자>.png가 된다 (풀리지 않으면 아무것도 남기지 않는다). 식별자와 푼 그림을 돌려준다
pub fn store<T>(dir: &Path, src: &Path, decode: impl Fn(&Path) -> Option<T>) -> Result<(String, T), IconError> {
    if std::fs::metadata(src).map_err(IconError::Read)?.len() > MAX_BYTES {
        return Err(IconError::TooBig);
    }
    let bytes = std::fs::read(src).map_err(IconError::Read)?;
    let (w, h) = png_size(&bytes).ok_or(IconError::NotPng)?;
    if bytes.len() as u64 > MAX_BYTES || w > MAX_SIDE || h > MAX_SIDE {
        return Err(IconError::TooBig);
    }
    let id = content_id(&bytes);
    std::fs::create_dir_all(dir).map_err(IconError::Write)?;
    let (tmp, dest) = (dir.join(format!("{id}.tmp")), dir.join(format!("{id}.png")));
    std::fs::write(&tmp, &bytes).map_err(IconError::Write)?;
    let Some(image) = decode(&tmp) else {
        let _ = std::fs::remove_file(&tmp);
        return Err(IconError::Decode);
    };
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        IconError::Write(e)
    })?;
    Ok((id, image))
}

/// 넣어 둔 사본을 푼다. 식별자가 비었거나 이상하거나, 사본이 없거나 풀리지 않으면 None (기본 그림으로 보인다)
pub fn load<T>(dir: &Path, id: &str, decode: impl Fn(&Path) -> Option<T>) -> Option<T> {
    let path = path_in(dir, id)?;
    path.is_file().then(|| decode(&path)).flatten()
}

/// 작업 공간 i의 아이콘을 src로 바꾼다 (지금 공간이 아니어도 그 공간만). 넣지 못하면 그 공간은 그대로다. 푼 그림을 돌려준다
pub fn assign<T>(ws: &mut Workspaces, i: usize, dir: &Path, src: &Path, decode: impl Fn(&Path) -> Option<T>) -> Result<(String, T), IconError> {
    let (id, image) = store(dir, src, decode)?;
    if let Some(w) = ws.list.get_mut(i) {
        w.icon = id.clone();
    }
    Ok((id, image))
}

/// 작업 공간 i의 아이콘을 기본 아이콘 id로 바꾼다. 모르는 이름이거나 이미 그 아이콘이면 false
pub fn assign_builtin(ws: &mut Workspaces, i: usize, id: &str) -> bool {
    match ws.list.get_mut(i) {
        Some(w) if builtin(id).is_some() && w.icon != id => {
            w.icon = id.to_string();
            true
        }
        _ => false,
    }
}

/// 작업 공간 i를 기본 그림으로 되돌린다. 바뀌었으면 true
pub fn reset(ws: &mut Workspaces, i: usize) -> bool {
    ws.list.get_mut(i).is_some_and(|w| !std::mem::take(&mut w.icon).is_empty())
}

/// 어느 작업 공간도 쓰지 않는 사본을 지운다 (이 모듈이 만든 <식별자>.png와 남은 임시 파일만 건드린다)
pub fn prune(dir: &Path, ws: &Workspaces) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        let ours = valid_id(stem) && matches!(path.extension().and_then(|x| x.to_str()), Some("png" | "tmp"));
        if ours && !ws.list.iter().any(|w| w.icon == stem) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session;
    use crate::workspaces::{self, Workspace};

    /// 기본 아이콘의 이름은 wsicon=에 적을 수 있는 글자이고 서로 겹치지 않으며, 직접 고른 그림의 식별자(16진수 16자)와 헷갈리지 않는다
    #[test]
    fn builtin_icon_names_are_valid_and_distinct_from_file_ids() {
        for (k, (id, name, glyph)) in BUILTIN.iter().enumerate() {
            assert!(valid_id(id) && id.len() < 16 && !name.is_empty(), "{id}");
            assert_eq!(builtin(id), Some(*glyph));
            assert!(BUILTIN[..k].iter().all(|b| b.0 != *id && b.1 != *name && b.2 != *glyph), "{id} is listed twice");
        }
        assert_eq!(builtin(&content_id(b"x")), None);
        assert_eq!(builtin(""), None);
        // 고르지 않은 공간과 예전의 "work"는 가방. 가방은 목록에 없어 '기본' 줄과 겹치지 않는다
        assert_eq!((glyph_or_default(""), glyph_or_default("work"), glyph_or_default("team")), (DEFAULT_GLYPH, DEFAULT_GLYPH, 0xE902));
        assert!(BUILTIN.iter().all(|b| b.2 != DEFAULT_GLYPH));
        // 묶음은 차례대로이고 비어 있지 않다. 기간 묶음은 글자(아이콘 글꼴 밖), 나머지는 아이콘 글꼴
        assert!(GROUP_STARTS[0] > 0 && GROUP_STARTS.windows(2).all(|w| w[0] < w[1]) && GROUP_STARTS[1] < BUILTIN.len());
        let icon_font = |c: u16| (0xE000..=0xF8FF).contains(&c);
        assert!(BUILTIN[..GROUP_STARTS[0]].iter().all(|b| !icon_font(b.2)));
        assert!(BUILTIN[GROUP_STARTS[0]..].iter().all(|b| icon_font(b.2)));
    }

    /// 시험용 폴더 (끝나면 지운다)
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("sakadu-wsicon-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn crc32(data: &[u8]) -> u32 {
        !data.iter().fold(!0u32, |mut c, b| {
            c ^= *b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            c
        })
    }

    /// 진짜 PNG: w×h, 8비트 RGBA 한 색 (압축하지 않은 deflate 블록 하나). 한 줄이 짧은 작은 그림만 만든다
    pub(crate) fn png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        // 줄마다 필터 없음(0)과 점들
        let row: Vec<u8> = std::iter::once(0).chain(rgba.repeat(w as usize)).collect();
        let raw = row.repeat(h as usize);
        assert!(raw.len() <= 0xFFFF);
        let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), x| ((a + *x as u32) % 65521, (b + (a + *x as u32) % 65521) % 65521));
        let mut z = vec![0x78, 0x01, 0x01];
        z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
        z.extend_from_slice(&raw);
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut out = PNG_SIGNATURE.to_vec();
        for (kind, data) in [(b"IHDR", ihdr), (b"IDAT", z), (b"IEND", Vec::new())] {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend_from_slice(&data);
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc32(&body).to_be_bytes());
        }
        out
    }

    /// 시험용 풀기: 파일이 PNG 머리로 시작하면 그 크기 (진짜 풀기는 앱의 WIC가 한다: src/app/workspace_ui.rs의 시험)
    fn fake_decode(p: &Path) -> Option<(u32, u32)> {
        png_size(&std::fs::read(p).ok()?)
    }

    fn two_spaces() -> Workspaces {
        let state = |layout: u8| session::parse(&format!("{}\nlayout={layout}\npane=active:0\ntab=C:\\", session::HEADER)).unwrap();
        let mut a = Workspace::new("A".into(), state(1));
        a.color = "purple".into();
        a.pin("D:\\자료", true);
        Workspaces { list: vec![a, Workspace::new("B".into(), state(3))], current: Some(1) }
    }

    #[test]
    fn png_header_gives_the_size_and_other_files_are_not_png() {
        assert_eq!(png_size(&png(8, 6, [255, 0, 0, 128])), Some((8, 6)));
        assert_eq!(png_size(b"GIF89a..........................."), None);
        assert_eq!(png_size(&PNG_SIGNATURE), None, "a cut-off file");
        assert!(valid_id("00ff00ff00ff00ff") && !valid_id("") && !valid_id("..\\x") && !valid_id("a/b") && !valid_id("A1") && !valid_id(&"a".repeat(33)));
    }

    /// B가 지금 공간일 때 A의 아이콘을 바꾼다: A에만 들어가고, 원본을 지워도, 저장했다 읽어도, A의 칸 나누기를 바꿔도 남는다. 복원하면 기본으로
    #[test]
    fn assigning_stores_a_copy_for_that_space_only_and_reset_restores_the_default() {
        let t = Temp::new("assign");
        let (dir, src) = (t.0.join("Sakadu").join("icons"), t.0.join("고른 그림.png"));
        std::fs::write(&src, png(8, 8, [0, 128, 255, 200])).unwrap();
        let mut ws = two_spaces();
        let (id, size) = assign(&mut ws, 0, &dir, &src, fake_decode).unwrap();
        assert_eq!(size, (8, 8));
        assert!(valid_id(&id));
        assert_eq!((ws.list[0].icon.as_str(), ws.list[1].icon.as_str(), ws.current), (id.as_str(), "", Some(1)));
        assert!(!dir.join(format!("{id}.tmp")).exists());
        // 원본을 옮기거나 지워도 사본에서 읽는다
        std::fs::remove_file(&src).unwrap();
        assert_eq!(load(&dir, &id, fake_decode), Some((8, 8)));
        // 다시 시작: 파일로 저장했다 읽어도 A의 아이콘·색·고정·탭이 그대로다
        ws.list[0].state.layout = 4;
        let again = workspaces::parse(&workspaces::serialize(&ws)).unwrap();
        assert_eq!(again, ws);
        assert_eq!((again.list[0].icon.as_str(), again.list[0].color.as_str(), again.list[0].pins.len(), again.list[0].state.layout), (id.as_str(), "purple", 1, 4));
        assert_eq!(load(&dir, &again.list[0].icon, fake_decode), Some((8, 8)));
        // 같은 그림을 B에도: 사본은 하나
        std::fs::write(&src, png(8, 8, [0, 128, 255, 200])).unwrap();
        assert_eq!(assign(&mut ws, 1, &dir, &src, fake_decode).unwrap().0, id);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        // A를 기본으로: B는 그대로고, B가 쓰는 사본은 지우지 않는다
        assert!(reset(&mut ws, 0));
        assert!(!reset(&mut ws, 0) && !reset(&mut ws, 9));
        prune(&dir, &ws);
        assert_eq!((ws.list[0].icon.as_str(), ws.list[1].icon.as_str()), ("", id.as_str()));
        assert!(path_in(&dir, &id).unwrap().exists());
        // B도 기본으로: 쓰지 않는 사본은 지운다. 이 모듈이 만들지 않은 파일은 그대로 둔다
        std::fs::write(dir.join("메모.txt"), "x").unwrap();
        assert!(reset(&mut ws, 1));
        prune(&dir, &ws);
        assert!(!path_in(&dir, &id).unwrap().exists() && dir.join("메모.txt").exists());
        assert_eq!(load(&dir, &id, fake_decode), None);
    }

    /// 고르지 못하는 파일: 그 공간의 아이콘은 그대로고 폴더에 아무것도 남지 않는다
    #[test]
    fn files_that_cannot_be_icons_change_nothing() {
        let t = Temp::new("reject");
        let dir = t.0.join("icons");
        let mut ws = two_spaces();
        let write = |name: &str, bytes: &[u8]| {
            let p = t.0.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        let good = write("good.png", &png(4, 4, [9, 9, 9, 255]));
        let (kept, _) = assign(&mut ws, 0, &dir, &good, fake_decode).unwrap();
        // PNG가 아님, 없는 파일, 너무 큼(용량·한 변), 풀리지 않음
        assert!(matches!(assign(&mut ws, 0, &dir, &write("a.png", b"not a png at all, just text...."), fake_decode), Err(IconError::NotPng)));
        assert!(matches!(assign(&mut ws, 0, &dir, &t.0.join("없음.png"), fake_decode), Err(IconError::Read(_))));
        let mut huge = png(4, 4, [1, 2, 3, 4]);
        huge.resize(MAX_BYTES as usize + 1, 0);
        assert!(matches!(assign(&mut ws, 0, &dir, &write("huge.png", &huge), fake_decode), Err(IconError::TooBig)));
        let mut wide = png(4, 4, [1, 2, 3, 4]);
        wide[16..20].copy_from_slice(&(MAX_SIDE + 1).to_be_bytes());
        assert!(matches!(assign(&mut ws, 0, &dir, &write("wide.png", &wide), fake_decode), Err(IconError::TooBig)));
        let broken = write("broken.png", &png(5, 5, [1, 2, 3, 4]));
        assert!(matches!(assign(&mut ws, 0, &dir, &broken, |_| None::<()>), Err(IconError::Decode)));
        assert_eq!(ws.list[0].icon, kept);
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, [format!("{kept}.png")]);
        assert!(IconError::TooBig.message().contains("1024"));
    }

    /// 읽을 수 없는 아이콘은 기본 그림으로: 빈 식별자, 이상한 식별자, 없는 사본, 풀리지 않는 사본
    #[test]
    fn a_missing_or_unreadable_icon_falls_back() {
        let t = Temp::new("fallback");
        std::fs::write(t.0.join("0123456789abcdef.png"), b"broken").unwrap();
        std::fs::write(t.0.join("secret.txt"), png(2, 2, [0; 4])).unwrap();
        assert_eq!(load(&t.0, "", fake_decode), None);
        assert_eq!(load(&t.0, "ffffffffffffffff", fake_decode), None);
        assert_eq!(load(&t.0, "0123456789abcdef", fake_decode), None);
        assert_eq!(load(&t.0, "..\\secret.txt", fake_decode), None);
        assert_eq!(path_in(&t.0, "secret.txt"), None);
    }
}
