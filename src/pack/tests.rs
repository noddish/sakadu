use super::*;
use std::cell::RefCell;

/// 시험마다 새 폴더 (끝나면 지운다)
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("sakadu-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }

    fn at(&self, rel: &str) -> String {
        // Windows의 경로는 '\'로 잇는다
        let rel = if cfg!(windows) { rel.replace('/', "\\") } else { rel.to_string() };
        if rel.is_empty() { self.0.to_string_lossy().into_owned() } else { self.0.join(rel).to_string_lossy().into_owned() }
    }

    fn write(&self, rel: &str, data: &[u8]) -> String {
        let p = self.at(rel);
        std::fs::create_dir_all(Path::new(&p).parent().unwrap()).unwrap();
        std::fs::write(&p, data).unwrap();
        p
    }

    fn dir(&self, rel: &str) -> String {
        std::fs::create_dir_all(self.at(rel)).unwrap();
        self.at(rel)
    }

    fn read(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.at(rel)).unwrap_or_else(|e| panic!("{rel}: {e} · {:?}", self.tree()))
    }

    /// 안의 모든 것 ('/'로 잇고, 폴더는 끝에 '/'). 이름순
    fn tree(&self) -> Vec<String> {
        fn walk(dir: &Path, base: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let e = e.unwrap();
                let name = format!("{base}{}", hangul::compose(&e.file_name().to_string_lossy()));
                if e.file_type().unwrap().is_dir() {
                    out.push(format!("{name}/"));
                    walk(&e.path(), &format!("{name}/"), out);
                } else {
                    out.push(name);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.0, "", &mut out);
        out.sort();
        out
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn zip(paths: &[String], dest: &str) -> Result<Made, Fail> {
    compress(paths, dest, &mut Watch { stop: &AtomicBool::new(false), step: &mut |_, _| {} })
}

fn unzip(archive: &str, dest: &str) -> Result<Made, Fail> {
    unpack(archive, dest, &mut Watch { stop: &AtomicBool::new(false), step: &mut |_, _| {} })
}

/// 압축하지 않은 zip을 바이트로 만든다 (다른 프로그램이 만든 zip을 흉내 낸다). (이름, 내용, 표시 비트, 유닉스 종류·권한)
fn raw_zip(items: &[(&[u8], &[u8], u16, u32)]) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        !data.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }))
    }
    let mut out = Vec::new();
    let mut dir = Vec::new();
    for (name, data, flags, mode) in items {
        let at = out.len() as u32;
        let mut common = Vec::new();
        common.extend(20u16.to_le_bytes());
        common.extend(flags.to_le_bytes());
        common.extend(0u16.to_le_bytes());
        common.extend([0, 0, 0x21, 0x5A]); // 2025-01-01
        common.extend(crc(data).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend(*name);
        out.extend(*data);
        dir.extend(b"PK\x01\x02");
        dir.extend(if *mode == 0 { 20u16 } else { 3 << 8 | 20 }.to_le_bytes());
        dir.extend(&common);
        dir.extend([0; 6]);
        dir.extend((mode << 16).to_le_bytes());
        dir.extend(at.to_le_bytes());
        dir.extend(*name);
    }
    let at = out.len() as u32;
    out.extend(&dir);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((items.len() as u16).to_le_bytes());
    out.extend((items.len() as u16).to_le_bytes());
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

#[test]
fn a_folder_comes_back_the_same() {
    let t = Temp::new("same");
    t.write("원본/자료/메모.txt", "안녕하세요".as_bytes());
    t.write("원본/자료/사진/큰 것.bin", &(0..700_000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>());
    t.write("원본/자료/빈 파일", b"");
    t.dir("원본/자료/빈 폴더");
    t.write("원본/자료/.DS_Store", b"x");
    t.dir("푼 것");
    let made = zip(&[t.at("원본/자료")], &t.at("원본")).unwrap();
    assert_eq!(made, Made { name: "자료.zip".into(), is_dir: false, skipped: 0 });
    let got = unzip(&t.at("원본/자료.zip"), &t.at("푼 것")).unwrap();
    assert_eq!(got, Made { name: "자료".into(), is_dir: true, skipped: 0 });
    assert_eq!(t.read("푼 것/자료/메모.txt"), "안녕하세요".as_bytes());
    assert_eq!(t.read("푼 것/자료/사진/큰 것.bin"), t.read("원본/자료/사진/큰 것.bin"));
    let out: Vec<String> = t.tree().into_iter().filter_map(|p| p.strip_prefix("푼 것/").map(str::to_string)).collect();
    assert_eq!(out, ["", "자료/", "자료/메모.txt", "자료/빈 파일", "자료/빈 폴더/", "자료/사진/", "자료/사진/큰 것.bin"]);
    // 수정한 때도 그대로 (zip은 2초 단위까지 적기도 한다)
    let time = |rel: &str| std::fs::metadata(t.at(rel)).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert!(time("푼 것/자료/메모.txt").abs_diff(time("원본/자료/메모.txt")) <= 2);
}

/// 맥에서 만들어 Windows에서 풀어도 깨지지 않으려면: 모아 쓴 한글, UTF-8, 그렇다는 표시(비트 11)
#[test]
fn names_are_written_composed_and_flagged() {
    let t = Temp::new("flag");
    let split = "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.txt";
    let p = t.write(split, b"1");
    let made = zip(&[p], &t.at("")).unwrap();
    assert_eq!(made.name, "한글.zip");
    let bytes = t.read(&made.name);
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let name = "한글.txt".as_bytes();
    assert_eq!(&bytes[30..30 + name.len()], name);
    let dir = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    assert_ne!(u16::from_le_bytes([bytes[dir + 8], bytes[dir + 9]]) & 0x800, 0, "UTF-8 표시가 없다");
    // 목차 뒤에 덧붙은 것이 없다
    assert_eq!(&bytes[bytes.len() - 22..][..4], b"PK\x05\x06");
}

/// 표시 없이 적힌 이름: 한국어 Windows(CP949)와 맥 Finder(UTF-8)가 만든 zip
#[test]
fn unflagged_korean_names_are_read() {
    let t = Temp::new("cp949");
    // "한글.txt"의 CP949
    t.write("윈도우.zip", &raw_zip(&[(b"\xC7\xD1\xB1\xDB.txt", b"win", 0, 0)]));
    assert_eq!(unzip(&t.at("윈도우.zip"), &t.at("")).unwrap().name, "한글.txt");
    assert_eq!(t.read("한글.txt"), b"win");
    t.write("맥.zip", &raw_zip(&[("사진첩.txt".as_bytes(), b"mac", 0, 0o100644)]));
    assert_eq!(unzip(&t.at("맥.zip"), &t.at("")).unwrap().name, "사진첩.txt");
    assert_eq!(t.read("사진첩.txt"), b"mac");
}

#[test]
fn loose_items_go_into_one_folder() {
    let t = Temp::new("loose");
    let (a, b) = (t.write("모음/a.txt", b"a"), t.write("모음/b.txt", b"b"));
    let made = zip(&[a, b], &t.at("모음")).unwrap();
    assert_eq!(made.name, "모음.zip");
    let got = unzip(&t.at("모음/모음.zip"), &t.at("모음")).unwrap();
    assert_eq!((got.name.as_str(), got.is_dir), ("모음", true));
    assert_eq!(t.read("모음/모음/b.txt"), b"b");
    // 있던 것은 그대로 두고 번호를 붙인다
    let again = unzip(&t.at("모음/모음.zip"), &t.at("모음")).unwrap();
    assert_eq!(again.name, if cfg!(windows) { "모음 (2)" } else { "모음 2" });
    let again = zip(&[t.at("모음/a.txt"), t.at("모음/b.txt")], &t.at("모음")).unwrap();
    assert_eq!(again.name, if cfg!(windows) { "모음 (2).zip" } else { "모음 2.zip" });
}

/// 푼 것 하나가 이미 있는 파일과 같은 이름이면 덮어쓰지 않는다
#[test]
fn nothing_is_overwritten() {
    let t = Temp::new("keep");
    let p = t.write("메모.txt", b"old");
    zip(&[p], &t.at("")).unwrap();
    t.write("메모.txt", b"new");
    let got = unzip(&t.at("메모.zip"), &t.at("")).unwrap();
    assert_eq!(got.name, if cfg!(windows) { "메모 (2).txt" } else { "메모 2.txt" });
    assert_eq!((t.read("메모.txt"), t.read(&got.name)), (b"new".to_vec(), b"old".to_vec()));
}

#[test]
fn paths_outside_are_dropped() {
    let t = Temp::new("outside");
    let up = "../나쁜 것.txt".as_bytes();
    t.write("안/x.zip", &raw_zip(&[(up, b"bad", 0x800, 0), (b"/abs.txt", b"bad", 0, 0), (b"ok.txt", b"ok", 0, 0)]));
    let got = unzip(&t.at("안/x.zip"), &t.at("안")).unwrap();
    assert!(got.skipped >= 1, "{got:?}");
    let tree = t.tree();
    assert!(!tree.iter().any(|p| p.contains("나쁜")), "{tree:?}");
    assert!(!Path::new("/abs.txt").exists());
}

#[test]
fn a_failed_or_stopped_one_leaves_nothing() {
    let t = Temp::new("clean");
    t.write("깨진.zip", b"PK\x03\x04 this is not a zip at all");
    t.write("글.zip", b"hello");
    let before = t.tree();
    assert_eq!(unzip(&t.at("깨진.zip"), &t.at("")), Err(Fail::Other(UNREADABLE.into())));
    assert_eq!(unzip(&t.at("글.zip"), &t.at("")), Err(Fail::Other(UNREADABLE.into())));
    assert_eq!(t.tree(), before);
    // 뒤가 잘린 zip: 앞의 파일은 읽히지만 온전하지 않으므로 하나도 남기지 않는다
    let big: Vec<u8> = (0..900_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let p = t.write("큰 것.bin", &big);
    zip(&[p], &t.at("")).unwrap();
    let whole = t.read("큰 것.zip");
    t.write("잘린.zip", &whole[..whole.len() / 2]);
    let before = t.tree();
    assert!(matches!(unzip(&t.at("잘린.zip"), &t.at("")), Err(Fail::Other(_))));
    assert_eq!(t.tree(), before);
    // 깊은 폴더와 링크까지 푼 뒤에 깨진 곳이 나와도 다 치운다
    let mut deep = raw_zip(&[(b"a/b/c/1.txt", b"1", 0, 0o100644), (b"a/b/l", b"c", 0, 0o120777), (b"a/2.txt", b"22222222", 0, 0o100644)]);
    let hit = deep.windows(8).position(|w| w == b"22222222").unwrap();
    deep[hit] = b'x';
    t.write("깊은.zip", &deep);
    let before = t.tree();
    assert!(matches!(unzip(&t.at("깊은.zip"), &t.at("")), Err(Fail::Other(_))));
    assert_eq!(t.tree(), before);
    // 하는 도중에 그만둔다
    let stop = AtomicBool::new(false);
    let mut step = |_: u64, _: u64| stop.store(true, Ordering::Relaxed);
    assert_eq!(unpack(&t.at("큰 것.zip"), &t.at(""), &mut Watch { stop: &stop, step: &mut step }), Err(Fail::Stopped));
    stop.store(false, Ordering::Relaxed);
    assert_eq!(compress(&[t.at("큰 것.bin")], &t.at(""), &mut Watch { stop: &stop, step: &mut step }), Err(Fail::Stopped));
    assert_eq!(t.tree(), before);
    // 없는 것을 압축하면 zip이 남지 않는다
    assert!(matches!(zip(&[t.at("큰 것.bin"), t.at("없는 것")], &t.at("")), Err(Fail::Other(_))));
    assert_eq!(t.tree(), before);
}

/// 푸는 사이에 누가 그 폴더에 넣은 것은 지우지 않는다
#[test]
fn clearing_keeps_what_others_put_there() {
    let t = Temp::new("others");
    let mut tree = Tree { root: PathBuf::from(t.dir("임시")), mark: Mark(None), dirs: HashMap::new(), files: HashMap::new(), links: Vec::new(), at_top: false };
    tree.file("a/b/1.txt").unwrap();
    tree.file("c/2.txt").unwrap();
    t.write("임시/a/내 것.txt", b"mine");
    tree.clear();
    assert_eq!(t.tree(), ["임시/", "임시/a/", "임시/a/내 것.txt"]);
}

#[test]
fn a_password_is_told_apart() {
    let t = Temp::new("locked");
    // 표시 비트 0이 암호다
    t.write("비밀.zip", &raw_zip(&[(b"a.txt", b"0123456789abcdef", 1, 0)]));
    assert_eq!(unzip(&t.at("비밀.zip"), &t.at("")), Err(Fail::Locked));
    assert_eq!(t.tree(), ["비밀.zip"]);
}

#[test]
fn progress_only_goes_forward() {
    let t = Temp::new("progress");
    for i in 0..5 {
        t.write(&format!("자료/{i}.bin"), &vec![i as u8; 600_000]);
    }
    let seen = RefCell::new(Vec::new());
    let stop = AtomicBool::new(false);
    let mut step = |done: u64, total: u64| seen.borrow_mut().push((done, total));
    compress(&[t.at("자료")], &t.at(""), &mut Watch { stop: &stop, step: &mut step }).unwrap();
    let check = |list: Vec<(u64, u64)>| {
        assert!(list.len() > 5, "{list:?}");
        assert!(list.windows(2).all(|w| w[0].0 <= w[1].0 && w[0].1 == w[1].1), "{list:?}");
        assert!(list.iter().all(|(d, t)| d <= t), "{list:?}");
    };
    check(seen.take());
    unpack(&t.at("자료.zip"), &t.at(""), &mut Watch { stop: &stop, step: &mut |d, t| seen.borrow_mut().push((d, t)) }).unwrap();
    check(seen.take());
    assert_eq!((percent(0, 0), percent(1, 2), percent(9, 9)), (0, 50, 99));
}

#[test]
fn mac_leftovers_are_not_unpacked() {
    let t = Temp::new("junk");
    let items: [(&[u8], &[u8], u16, u32); 3] = [(b"a.txt", b"a", 0, 0o100644), (b"__MACOSX/._a.txt", b"x", 0, 0o100644), (b".DS_Store", b"x", 0, 0o100644)];
    t.write("맥.zip", &raw_zip(&items));
    assert_eq!(unzip(&t.at("맥.zip"), &t.at("")).unwrap(), Made { name: "a.txt".into(), is_dir: false, skipped: 0 });
}

/// 대소문자만 다른 이름, 파일과 폴더가 같은 이름: 하나도 잃지 않는다
#[test]
fn clashing_names_are_all_kept() {
    let t = Temp::new("clash");
    let items: [(&[u8], &[u8], u16, u32); 3] = [(b"d/a", b"file", 0, 0), (b"d/a/b.txt", b"inside", 0, 0), (b"d/c.txt", b"c", 0, 0)];
    t.write("x.zip", &raw_zip(&items));
    unzip(&t.at("x.zip"), &t.at("")).unwrap();
    let files = t.tree().into_iter().filter(|p| p.starts_with("d/") && !p.ends_with('/')).count();
    assert_eq!(files, 3, "{:?}", t.tree());
}

#[test]
fn zip_names_follow_the_selection() {
    let t = Temp::new("name");
    let dir = t.dir("v1.2");
    assert_eq!(zip_name(&[dir], &t.at("")), "v1.2.zip");
    assert_eq!(zip_name(&[t.write("보고서.최종.hwp", b"")], &t.at("")), "보고서.최종.zip");
    assert_eq!(zip_name(&[t.write(".env", b"")], &t.at("")), ".env.zip");
    assert_eq!(zip_name(&["a".into(), "b".into()], if cfg!(windows) { "C:\\" } else { "/" }), "압축.zip");
    // 긴 이름은 줄이고 확장자는 지킨다
    let long = format!("{}.zip", "가".repeat(400));
    assert!(fit(&long).ends_with("가.zip") && fit(&long).len() < long.len());
}

/// 이름이 길이 한도를 꽉 채워도 번호가 잘리지 않는다: 잘리면 같은 이름만 되풀이해 시도하거나 한도를 넘어 실패한다
#[test]
fn numbers_fit_in_full_length_names() {
    let full = |ext: &str| format!("{}{ext}", "a".repeat(fileops::NAME_MAX - ext.len()));
    let odd = format!("a.{}", "b".repeat(fileops::NAME_MAX - 2));
    for (name, is_dir) in [(full(".zip"), false), (full(""), false), (full(""), true), (full(".v2"), true), (odd, false), (fit(&"가".repeat(400)), true)] {
        let made: std::collections::HashSet<String> = (1..=12).map(|n| numbered(&name, n, is_dir)).collect();
        assert_eq!(made.len(), 12, "{name}");
        assert!(made.iter().all(|m| units(m) <= fileops::NAME_MAX), "{name}");
        assert!(!name.ends_with(".zip") || made.iter().all(|m| m.ends_with(".zip")));
    }
    // 실제로: 같은 zip을 두 번 만들고 두 번 푼다
    let t = Temp::new("full");
    let dir = t.dir(&"a".repeat(120));
    t.write(&format!("{}/x.txt", "a".repeat(120)), b"x");
    for _ in 0..2 {
        let zip = zip(&[dir.clone()], &t.at("")).unwrap().name;
        assert!(unzip(&t.at(&zip), &t.at("")).unwrap().is_dir);
    }
    // 260자를 넘는 깊은 곳에서도
    let deep = t.dir(&["깊은 폴더 이름".repeat(6), "깊은 폴더 이름".repeat(6), "깊은 폴더 이름".repeat(6), "깊은 폴더 이름".repeat(6), "깊은 폴더 이름".repeat(6), "깊은 폴더 이름".repeat(6)].join("/"));
    assert_eq!(zip(&[dir], &deep).unwrap().name, format!("{}.zip", "a".repeat(120)));
}

#[test]
fn links_must_stay_inside() {
    // 남는 깊이: 0이면 맨 위까지 올라간다
    assert_eq!((link_depth("a/b", "c.txt"), link_depth("a/b", "../c"), link_depth("App/Versions/Current", "A"), link_depth("a", "b")), (Some(1), Some(0), Some(2), Some(0)));
    for to in ["", "/etc", "../../c", "x/../../..", "x/../y"] {
        assert_eq!(link_depth("a/b", to), None, "{to}");
    }
}

#[cfg(unix)]
#[test]
fn links_and_run_permission_survive() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let t = Temp::new("links");
    let run = t.write("앱/run.sh", b"#!/bin/sh");
    std::fs::set_permissions(&run, PermissionsExt::from_mode(0o755)).unwrap();
    symlink("run.sh", t.at("앱/현재")).unwrap();
    symlink("/etc/hosts", t.at("앱/밖")).unwrap();
    zip(&[t.at("앱")], &t.at("")).unwrap();
    t.dir("out");
    let got = unzip(&t.at("앱.zip"), &t.at("out")).unwrap();
    assert_eq!(got.skipped, 1);
    assert_eq!(std::fs::read_link(t.at("out/앱/현재")).unwrap(), Path::new("run.sh"));
    assert!(std::fs::symlink_metadata(t.at("out/앱/밖")).is_err());
    assert_ne!(std::fs::metadata(t.at("out/앱/run.sh")).unwrap().permissions().mode() & 0o100, 0);
}

/// 맨 위까지 올라가는 링크가 있으면 하나만 들었어도 압축 파일 이름의 폴더에 담는다: 하나만 꺼내 옮기면
/// 그 링크가 받는 폴더에 원래 있던 남의 파일을 가리킨다
#[cfg(unix)]
#[test]
fn links_never_point_at_files_that_were_already_there() {
    let t = Temp::new("top-links");
    t.write("비밀.txt", b"mine");
    t.write("in/파일.txt", b"mine");
    const LINK: u32 = 0o120777;
    // 안의 폴더 하나, 그 안의 링크가 폴더 밖(압축 파일의 맨 위)을 가리킨다
    t.write("하나.zip", &raw_zip(&[(b"in/a.txt", b"a", 0, 0), (b"in/up", "../비밀.txt".as_bytes(), 0x800, LINK), (b"in/self", "../in/a.txt".as_bytes(), 0x800, LINK)]));
    assert_eq!(unzip(&t.at("하나.zip"), &t.at("")).unwrap(), Made { name: "하나".into(), is_dir: true, skipped: 0 });
    assert!(std::fs::metadata(t.at("하나/in/up")).is_err(), "가리키는 것이 푼 폴더 안에는 없다");
    assert_eq!(std::fs::read(t.at("하나/in/self")).unwrap(), b"a");
    // 링크 하나만
    t.write("링크.zip", &raw_zip(&[(b"up", "비밀.txt".as_bytes(), 0x800, LINK)]));
    assert_eq!(unzip(&t.at("링크.zip"), &t.at("")).unwrap(), Made { name: "링크".into(), is_dir: true, skipped: 0 });
    assert!(std::fs::metadata(t.at("링크/up")).is_err());
    // 폴더 안에서만 가리키면 전처럼 그 폴더를 바로
    t.write("안.zip", &raw_zip(&[(b"top/b/a.txt", b"a", 0, 0), (b"top/b/up", "../b/a.txt".as_bytes(), 0x800, LINK)]));
    assert_eq!(unzip(&t.at("안.zip"), &t.at("")).unwrap().name, "top");
    assert_eq!(t.read("top/b/up"), b"a");
}

/// 링크를 먼저 만들게 한 뒤 그 링크를 지나 밖에 쓰려는 압축 파일
#[cfg(unix)]
#[test]
fn a_link_is_never_followed_out() {
    let t = Temp::new("follow");
    t.dir("밖");
    let out = t.at("밖");
    let items: [(&[u8], &[u8], u16, u32); 2] = [(b"in/link", out.as_bytes(), 0, 0o120777), (b"in/link/evil.txt", b"evil", 0, 0o100644)];
    t.write("x.zip", &raw_zip(&items));
    unzip(&t.at("x.zip"), &t.at("")).unwrap();
    assert_eq!(std::fs::read_dir(t.at("밖")).unwrap().count(), 0);
    assert_eq!(t.read("in/link/evil.txt"), b"evil");
}

/// 시험용 tar: (이름, 종류, 링크가 가리키는 것, 권한, 내용)
fn raw_tar(items: &[(&str, u8, &str, u32, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, kind, link, perm, data) in items {
        let mut h = [0u8; 512];
        let mut put = |at: usize, b: &[u8]| h[at..at + b.len()].copy_from_slice(b);
        put(0, name.as_bytes());
        put(100, format!("{perm:07o}").as_bytes());
        put(124, format!("{:011o}", data.len()).as_bytes());
        put(136, format!("{:011o}", 1_600_000_000).as_bytes());
        put(148, &[b' '; 8]);
        put(156, &[*kind]);
        put(157, link.as_bytes());
        put(257, b"ustar\x0000");
        let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
        h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        out.extend(h);
        out.extend(*data);
        out.resize(out.len().next_multiple_of(512), 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

/// tar의 하드 링크: 앞서 푼 파일을 복사한다 (실행 표시도). 저를 가리키면(같은 파일을 두 번 넣은 tar) 그대로 둔다
#[test]
fn hard_links_become_copies() {
    let t = Temp::new("hard");
    t.write("x.tar", &raw_tar(&[("d/a", b'0', "", 0o755, b"hello"), ("d/b", b'1', "d/a", 0o755, b""), ("d/a", b'1', "d/a", 0o755, b""), ("d/c", b'1', "없음", 0o644, b""), ("d/가", b'0', "", 0o644, b"ga"), ("d/나", b'1', "d/가", 0o644, b"")]));
    assert_eq!(unzip(&t.at("x.tar"), &t.at("")).unwrap(), Made { name: "d".into(), is_dir: true, skipped: 1 });
    assert_eq!((t.read("d/a"), t.read("d/b"), t.read("d/나")), (b"hello".to_vec(), b"hello".to_vec(), b"ga".to_vec()));
    #[cfg(unix)]
    assert_ne!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(t.at("d/b")).unwrap().permissions()) & 0o100, 0);
}

/// 파일 하나만 누른 것 (tar가 아닌 gz): 압축 파일 이름에서 확장자를 뗀 것이 이름이 된다
#[test]
fn a_single_gz_gets_its_name_back() {
    let t = Temp::new("gz");
    // "hello\n"을 이름 없이 누른 gzip
    let gz = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0xe7, 2, 0, 0x20, 0x30, 0x3a, 0x36, 6, 0, 0, 0];
    t.write("메모.txt.gz", &gz);
    assert_eq!(unzip(&t.at("메모.txt.gz"), &t.at("")).unwrap().name, "메모.txt");
    assert_eq!(t.read("메모.txt"), b"hello\n");
}

/// 인터넷에서 받은 압축 파일의 표시는 푼 것에도 붙는다
#[cfg(windows)]
#[test]
fn the_mark_of_the_web_is_passed_on() {
    let t = Temp::new("motw");
    let p = t.write("a.txt", b"a");
    zip(&[p], &t.at("")).unwrap();
    std::fs::write(format!("{}:Zone.Identifier", t.at("a.zip")), b"[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    let got = unzip(&t.at("a.zip"), &t.at("")).unwrap();
    assert_eq!(std::fs::read(format!("{}:Zone.Identifier", t.at(&got.name))).unwrap(), b"[ZoneTransfer]\r\nZoneId=3\r\n");
}

/// 시킨 일: 놓을 자리, 여럿 풀기, 알림의 글
#[test]
fn work_reports_what_it_made() {
    let t = Temp::new("work");
    let (a, b) = (t.write("가/a.txt", b"a"), t.write("가/b.txt", b"b"));
    let c = t.write("나/c.txt", b"c");
    let stop = AtomicBool::new(false);
    // 한 폴더의 것이면 그 폴더에, 여러 폴더의 것이면 보고 있는 폴더에
    assert_eq!(Work::zip(vec![a.clone(), b.clone()], &t.at("")).dirs(), [t.at("가")]);
    let both = Work::zip(vec![a.clone(), c.clone()], &t.at(""));
    assert_eq!(both.dirs(), [t.at("")]);
    let mut seen = Vec::new();
    let one = Work::zip(vec![a, b], &t.at(""));
    let r = one.run(&stop, &mut |p| seen.push(p));
    assert_eq!(r.made, [t.at("가/가.zip")]);
    assert_eq!(r.text(&one), "압축했어요 · 가.zip");
    assert!(!seen.is_empty() && seen.iter().all(|p| *p <= 99));
    assert_eq!(one.step_text(35), "압축하는 중… 35% · Esc로 그만둬요");

    // 압축 파일 여럿: 하나가 깨졌어도 나머지는 푼다
    let r = Work::zip(vec![c], &t.at("")).run(&stop, &mut |_| {});
    let bad = t.write("나/깨진.zip", b"nope");
    let many = Work::Unzip { archives: vec![t.at("가/가.zip"), bad.clone(), r.made[0].clone()] };
    assert_eq!(many.dirs(), [t.at("가"), t.at("나")]);
    let mut seen = Vec::new();
    let r = many.run(&stop, &mut |p| seen.push(p));
    let copy = if cfg!(windows) { "나/c (2).txt" } else { "나/c 2.txt" };
    assert_eq!(r.made, [t.at("가/가"), t.at(copy)]);
    assert_eq!(r.text(&many), format!("압축 파일 2개를 풀었어요 · 풀지 못했어요: 깨진.zip · {UNREADABLE}"));
    assert!(seen.is_sorted(), "{seen:?}");
    let only = Work::Unzip { archives: vec![bad] };
    assert_eq!(only.run(&stop, &mut |_| {}).text(&only), format!("압축을 풀지 못했어요 · {UNREADABLE}"));

    // 그만두면 거기서 끝난다
    stop.store(true, Ordering::Relaxed);
    let r = many.run(&stop, &mut |_| {});
    assert_eq!((r.failed.len(), r.text(&many).as_str()), (1, "압축 풀기를 그만뒀어요"));
    let r = Report { made: vec![t.at("앱")], skipped: 2, failed: Vec::new() };
    assert_eq!(r.text(&many), "압축을 풀었어요 · 앱 · 풀지 못한 항목 2개");
}
