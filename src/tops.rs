//! 폴더별 '맨 위에 고정': 폴더마다 고정한 항목의 이름을 적어 둔다 (#122).
//! 고정은 작업 공간이 아니라 폴더에 붙는다: 어느 작업 공간·탭·칸에서 열어도 같은 폴더면 같은 고정이다.
//! 설정 폴더의 folder-tops.txt 에 "dir=폴더" 줄과 그 아래 "top=이름" 줄들로 저장한다 (바뀔 때마다 바로).
//!
//! 고른 방식과 그 한계:
//! - 폴더는 경로 글자로 알아본다 (대소문자·한글 자모 나뉨·끝의 '\'는 가리지 않는다). 같은 폴더의 다른 경로
//!   (연결 드라이브 Z:\ 와 \\서버\공유, 정션, 문자가 바뀐 USB)는 다른 폴더로 본다
//! - 항목은 이름으로 알아본다. 사카두 안에서 한 이름 바꾸기와 폴더 옮기기는 따라가고(moved), 밖에서 한 것은 못 따라간다
//! - 항목이 없어져도 적어 둔 이름은 그대로 둔다: 같은 이름이 돌아오면(휴지통에서 되돌리기, 저장하며 다시 쓰는 프로그램,
//!   잠깐 끊긴 네트워크 폴더) 다시 고정된다. 남은 이름은 그 폴더에서 고정을 바꿀 때 함께 치운다 (change의 present)
//! - 폴더 안에 파일을 쓰지 않는다 (남의 폴더·읽기 전용·NAS에 흔적을 남기지 않는다). 그래서 다른 PC로는 따라가지 않는다

use crate::pane::top_key;
use crate::util;
use std::collections::HashSet;
use std::path::PathBuf;

pub const HEADER: &str = "sakadu-folder-tops 1";
/// 한 폴더에 고정할 수 있는 수. 넘으면 더 고정하지 않고 알린다
pub const MAX_PER_FOLDER: usize = 200;
/// 고정을 기억하는 폴더 수. 넘으면 가장 오래전에 바꾼 폴더부터 잊는다
pub const MAX_FOLDERS: usize = 2000;

#[derive(Debug, Clone, PartialEq)]
struct Folder {
    /// 고정할 때의 경로 (정규화한 것)와 견줄 때 쓰는 꼴
    dir: String,
    key: String,
    /// 고정한 이름: (견줄 때 쓰는 꼴, 적어 둔 이름)
    names: Vec<(String, String)>,
}

/// 고정을 바꾸지 못한 까닭
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refused {
    /// 그 폴더에 고정한 것이 이미 MAX_PER_FOLDER개다
    Full,
}

/// 폴더별 고정 목록. 뒤에 있는 폴더일수록 최근에 바꾼 것이다
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tops {
    folders: Vec<Folder>,
}

/// 고정을 바꾼 뒤 알릴 말 (n개를 고정했거나 풀었다)
pub fn note(on: bool, n: usize) -> String {
    match (on, n) {
        (true, n) if n > 1 => format!("{n}개를 맨 위에 고정했어요"),
        (true, _) => "맨 위에 고정했어요".to_string(),
        (false, _) => "맨 위 고정을 풀었어요".to_string(),
    }
}

/// 한 폴더에 더 고정할 수 없을 때 알릴 말
pub fn full_note() -> String {
    format!("한 폴더에는 {MAX_PER_FOLDER}개까지 고정할 수 있어요")
}

/// 폴더를 견주는 꼴: 정규화한 경로를 대소문자·한글 자모 나뉨 없이
pub fn dir_key(dir: &str) -> String {
    top_key(&util::normalize(dir))
}

const FILE: &str = "folder-tops.txt";

pub fn file_path() -> Option<PathBuf> {
    util::config_file(FILE)
}

impl Tops {
    /// 저장된 고정을 읽는다. 파일이 없으면 빈 것, 형식이 다르면 사본을 남기고 빈 것
    pub fn load() -> Tops {
        util::load_config(FILE, Tops::parse).unwrap_or_default()
    }

    /// 고정한 것이 하나도 없는지
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    pub fn save(&self) -> std::io::Result<()> {
        util::save_config(FILE, &self.serialize())
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from(HEADER);
        out.push('\n');
        for f in &self.folders {
            out.push_str(&format!("dir={}\n", f.dir));
            for (_, name) in &f.names {
                out.push_str(&format!("top={name}\n"));
            }
        }
        out
    }

    /// 머리 줄이 다르면 None. 모르는 줄, 폴더 없이 나온 이름, 빈 값은 건너뛴다. 같은 폴더가 두 번 나오면 합친다
    pub fn parse(text: &str) -> Option<Tops> {
        let lines = util::config_lines(text, HEADER)?;
        let mut tops = Tops::default();
        let mut at: Option<usize> = None;
        for line in lines {
            let line = line.trim_end_matches('\r');
            match line.split_once('=') {
                Some(("dir", dir)) if !dir.trim().is_empty() => at = Some(tops.folder_mut(dir)),
                Some(("dir", _)) => at = None,
                Some(("top", name)) if !name.is_empty() => {
                    if let Some(f) = at.map(|i| &mut tops.folders[i]) {
                        let key = top_key(name);
                        if f.names.len() < MAX_PER_FOLDER && !f.names.iter().any(|(k, _)| *k == key) {
                            f.names.push((key, name.to_string()));
                        }
                    }
                }
                _ => {}
            }
        }
        tops.tidy();
        Some(tops)
    }

    /// 이름이 없는 폴더를 지우고 폴더 수를 상한에 맞춘다 (오래된 것부터 잊는다)
    fn tidy(&mut self) {
        self.folders.retain(|f| !f.names.is_empty());
        if self.folders.len() > MAX_FOLDERS {
            let extra = self.folders.len() - MAX_FOLDERS;
            self.folders.drain(..extra);
        }
    }

    fn find(&self, dir: &str) -> Option<&Folder> {
        let key = dir_key(dir);
        self.folders.iter().find(|f| f.key == key)
    }

    /// 그 폴더의 자리 (없으면 맨 뒤에 만든다)
    fn folder_mut(&mut self, dir: &str) -> usize {
        let key = dir_key(dir);
        match self.folders.iter().position(|f| f.key == key) {
            Some(i) => i,
            None => {
                self.folders.push(Folder { dir: util::normalize(dir), key, names: Vec::new() });
                self.folders.len() - 1
            }
        }
    }

    /// 그 폴더에 고정한 이름들 (견줄 때 쓰는 꼴): Tab.tops에 넣는다
    pub fn keys(&self, dir: &str) -> HashSet<String> {
        self.find(dir).map(|f| f.names.iter().map(|(k, _)| k.clone()).collect()).unwrap_or_default()
    }

    pub fn is_top(&self, dir: &str, name: &str) -> bool {
        let key = top_key(name);
        self.find(dir).is_some_and(|f| f.names.iter().any(|(k, _)| *k == key))
    }

    pub fn folder_count(&self) -> usize {
        self.folders.len()
    }

    /// 폴더 dir에서 names를 고정하거나(on) 푼다. 바뀐 것이 있으면 Ok(true).
    /// present는 지금 그 폴더에 실제로 있는 이름들(견줄 때 쓰는 꼴)이다: 다 읽은 목록을 보고 있을 때만 넘긴다.
    /// 넘기면 적어 둔 이름 가운데 지금 없는 것을 함께 치운다 (고정을 손댈 때가 남은 이름을 치우는 유일한 때다).
    /// 고정할 자리가 모자라면 아무것도 바꾸지 않고 Refused::Full
    pub fn change(&mut self, dir: &str, names: &[String], on: bool, present: Option<&HashSet<String>>) -> Result<bool, Refused> {
        let i = self.folder_mut(dir);
        let mut f = self.folders.remove(i);
        let old = f.names.clone();
        if let Some(present) = present {
            f.names.retain(|(k, _)| present.contains(k));
        }
        for name in names.iter().filter(|n| !n.is_empty()) {
            let key = top_key(name);
            let at = f.names.iter().position(|(k, _)| *k == key);
            match (on, at) {
                (true, None) => f.names.push((key, name.clone())),
                (false, Some(k)) => {
                    f.names.remove(k);
                }
                _ => {}
            }
        }
        if f.names.len() > MAX_PER_FOLDER {
            f.names = old;
            self.folders.insert(i, f);
            self.tidy();
            return Err(Refused::Full);
        }
        let changed = f.names != old;
        // 방금 손댄 폴더가 맨 뒤(가장 최근)로 간다
        self.folders.push(f);
        self.tidy();
        Ok(changed)
    }

    /// 여러 폴더에서 한꺼번에 고정하거나(on) 푼다 (트리 보기에서 여러 폴더의 항목을 함께 골랐을 때, #180).
    /// 폴더마다 (폴더, 이름들, 그 폴더에 지금 있는 이름들: change의 present). 한 폴더라도 자리가 모자라면 아무것도 바꾸지 않고 Refused::Full
    pub fn change_many(&mut self, changes: &[(String, Vec<String>, Option<HashSet<String>>)], on: bool) -> Result<bool, Refused> {
        let mut next = self.clone();
        let mut changed = false;
        for (dir, names, present) in changes {
            changed |= next.change(dir, names, on, present.as_ref())?;
        }
        if changed {
            *self = next;
        }
        Ok(changed)
    }

    /// 사카두가 항목을 from에서 to로 옮겼거나 이름을 바꿨다 (전체 경로). 바뀐 것이 있으면 true.
    /// - 같은 폴더 안에서 이름만 바뀐 고정 항목: 고정이 새 이름을 따라간다
    /// - 폴더가 옮겨졌거나 이름이 바뀌었으면: 그 폴더와 그 아래 폴더들의 고정을 새 경로로 옮긴다 (이미 있으면 합친다)
    /// - 다른 폴더로 나간 항목의 고정은 그대로 둔다 (돌아오면 다시 고정된다)
    ///
    /// 파일 작업이 끝날 때 옮긴 항목마다 불린다: 고정이 하나도 없으면 바로 돌아간다
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        if self.folders.is_empty() {
            return false;
        }
        let mut changed = false;
        // 이름 바꾸기 따라가기
        let (old, new) = (top_key(util::file_name(from)), util::file_name(to));
        if let (Some(a), Some(b)) = (util::parent(from), util::parent(to))
            && dir_key(&a) == dir_key(&b)
            && let Some(f) = self.folders.iter_mut().find(|f| f.key == dir_key(&a))
            && let Some(at) = f.names.iter().position(|(k, _)| *k == old)
        {
            let key = top_key(new);
            f.names[at] = (key.clone(), new.to_string());
            // 새 이름이 이미 적혀 있었으면(고정된 다른 항목을 덮어썼다) 하나만 남긴다
            let mut k = 0;
            f.names.retain(|(other, _)| {
                k += 1;
                k - 1 == at || *other != key
            });
            changed = true;
        }
        // 폴더 옮기기 따라가기: from과 같거나 그 아래인 폴더의 기록을 떼어 새 경로에 붙인다
        let from_key = dir_key(from);
        let to_dir = util::normalize(to);
        let mut carried = Vec::new();
        let mut i = 0;
        while i < self.folders.len() {
            let rest = Some(&self.folders[i]).filter(|f| f.key.starts_with(&from_key)).and_then(|f| rest_under(&f.dir, &from_key).map(String::from));
            match rest {
                Some(rest) => carried.push((rest, self.folders.remove(i).names)),
                None => i += 1,
            }
        }
        for (rest, names) in carried {
            let dir = if rest.is_empty() { to_dir.clone() } else { format!("{}{rest}", to_dir.trim_end_matches(util::sep_of(&to_dir))) };
            let i = self.folder_mut(&dir);
            for (key, name) in names {
                if self.folders[i].names.len() < MAX_PER_FOLDER && !self.folders[i].names.iter().any(|(k, _)| *k == key) {
                    self.folders[i].names.push((key, name));
                }
            }
            changed = true;
        }
        if changed {
            self.tidy();
        }
        changed
    }
}

/// dir이 from(견줄 때 쓰는 꼴)과 같은 폴더거나 그 아래면, from 뒤에 남는 부분 ("" 또는 "\아래\폴더").
/// 글자 수로 자르지 않고 구분자마다 견준다: 견주는 꼴은 대소문자·한글 자모를 바꿔 길이가 원래 경로와 다를 수 있다.
/// 이름만 같은 글자로 시작하는 형제 폴더("보고"와 "보고서")는 구분자에서 맞지 않아 걸러진다
pub(crate) fn rest_under<'a>(dir: &'a str, from_key: &str) -> Option<&'a str> {
    let sep = util::sep_of(dir);
    let cuts = dir.char_indices().filter(|(_, c)| *c == sep).map(|(i, _)| i).chain(Some(dir.len()));
    cuts.filter(|&i| i > 0).find(|&i| dir_key(&dir[..i]) == from_key).map(|i| &dir[i..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn keys(v: &[&str]) -> HashSet<String> {
        v.iter().map(|s| top_key(s)).collect()
    }

    /// 고정하고 풀기: 폴더는 대소문자·끝의 '\'·한글 자모 나뉨을 가리지 않고, 이름도 그렇다. 같은 것을 다시 고정하면 바뀐 것이 없다
    #[test]
    fn pins_are_kept_per_folder_and_matched_loosely() {
        let mut t = Tops::default();
        assert_eq!(t.change("C:\\작업\\보고", &names(&["주간.xlsx", "메모.txt"]), true, None), Ok(true));
        assert!(t.is_top("c:\\작업\\보고\\", "주간.XLSX"));
        assert!(t.is_top("C:/작업/보고", "메모.txt"));
        assert!(!t.is_top("C:\\작업", "메모.txt"), "a pin belongs to its folder only");
        assert!(!t.is_top("C:\\작업\\보고서", "메모.txt"));
        assert_eq!(t.keys("C:\\작업\\보고"), keys(&["주간.xlsx", "메모.txt"]));
        assert!(t.keys("C:\\다른 곳").is_empty());
        assert_eq!(t.change("C:\\작업\\보고", &names(&["메모.TXT"]), true, None), Ok(false));
        assert_eq!(t.change("C:\\작업\\보고", &names(&["없는 것"]), false, None), Ok(false));
        assert_eq!(t.change("C:\\작업\\보고", &names(&["주간.xlsx"]), false, None), Ok(true));
        assert_eq!(t.keys("C:\\작업\\보고"), keys(&["메모.txt"]));
        // 마지막 하나를 풀면 그 폴더의 기록이 없어진다
        assert_eq!(t.change("C:\\작업\\보고", &names(&["메모.txt"]), false, None), Ok(true));
        assert_eq!(t, Tops::default());
        // 자모가 나뉜 꼴로 저장된 이름(맥에서 온 파일)과 합친 꼴은 같은 이름이다
        let nfd = "\u{110C}\u{116E}\u{1100}\u{1161}\u{11AB}.txt";
        t.change("D:\\", &names(&[nfd]), true, None).unwrap();
        assert!(t.is_top("d:\\", "주간.txt"));
    }

    /// #180: 여러 폴더를 한꺼번에. 한 폴더라도 꽉 찼으면 어느 폴더도 바뀌지 않는다. 없는 이름 치우기는 폴더마다 제 present로
    #[test]
    fn many_folders_change_together_or_not_at_all() {
        let mut t = Tops::default();
        t.change("C:\\t", &names(&["photos"]), true, None).unwrap();
        t.change("C:\\t\\docs", &names(&["gone.txt"]), true, None).unwrap();
        let both = [("C:\\t".to_string(), names(&["x.txt"]), None), ("C:\\t\\docs".to_string(), names(&["a.txt"]), Some(keys(&["a.txt", "b.txt"])))];
        assert_eq!(t.change_many(&both, true), Ok(true));
        assert_eq!(t.keys("C:\\t"), keys(&["photos", "x.txt"]));
        assert_eq!(t.keys("C:\\t\\docs"), keys(&["a.txt"]), "gone.txt is cleaned with docs' own names");
        assert_eq!(t.change_many(&both, true), Ok(false), "already pinned");

        // docs가 꽉 차면 C:\t도 바뀌지 않는다
        let full: Vec<String> = (0..MAX_PER_FOLDER - 1).map(|i| format!("f{i}")).collect();
        t.change("C:\\t\\docs", &full, true, None).unwrap();
        let before = t.serialize();
        let more = [("C:\\t".to_string(), names(&["y.txt"]), None), ("C:\\t\\docs".to_string(), names(&["b.txt", "c.txt"]), None)];
        assert_eq!(t.change_many(&more, true), Err(Refused::Full));
        assert_eq!(t.serialize(), before);
        assert_eq!(t.change_many(&both, false), Ok(true), "unpinning works across folders");
        assert_eq!(t.keys("C:\\t"), keys(&["photos"]));
    }

    /// 저장하고 다시 읽으면 같다. 경로와 이름의 '='·빈칸은 그대로 남는다
    #[test]
    fn the_file_round_trips() {
        let mut t = Tops::default();
        t.change("C:\\a=b\\자료", &names(&["x=1.txt", " 앞 빈칸.txt", "폴더"]), true, None).unwrap();
        t.change("\\\\nas\\공유\\사진", &names(&["2026"]), true, None).unwrap();
        let text = t.serialize();
        assert!(text.starts_with("sakadu-folder-tops 1\ndir=C:\\a=b\\자료\ntop=x=1.txt\n"), "{text}");
        assert_eq!(Tops::parse(&text), Some(t.clone()));
        // 메모장이 붙인 BOM과 CRLF도 읽는다
        assert_eq!(Tops::parse(&format!("\u{feff}{}", text.replace('\n', "\r\n"))), Some(t));
    }

    /// 깨진 파일: 머리 줄이 다르면 읽지 않고(사본을 남긴다), 모르는 줄·폴더 없는 이름·빈 값은 건너뛰며 같은 폴더는 합친다
    #[test]
    fn odd_files_are_read_safely() {
        assert_eq!(Tops::parse(""), None);
        assert_eq!(Tops::parse("sakadu-session 1\ndir=C:\\a\ntop=x\n"), None);
        let t = Tops::parse("sakadu-folder-tops 1\ntop=주인 없음\ndir=\ntop=이것도\n모르는 줄\ndir=C:\\a\ntop=x\ntop=\ntop=X\nnew=1\ndir=c:\\A\\\ntop=y\ndir=C:\\빈 폴더\n").unwrap();
        assert_eq!(t.folder_count(), 1);
        assert_eq!(t.keys("C:\\a"), keys(&["x", "y"]));
        assert_eq!(Tops::parse(HEADER), Some(Tops::default()));
    }

    /// 상한: 한 폴더에 200개까지 (넘기면 아무것도 바꾸지 않는다), 폴더는 2000개까지 (오래전에 바꾼 폴더부터 잊는다)
    #[test]
    fn caps_hold() {
        let mut t = Tops::default();
        let many: Vec<String> = (0..MAX_PER_FOLDER).map(|i| format!("f{i}.txt")).collect();
        assert_eq!(t.change("C:\\a", &many, true, None), Ok(true));
        let before = t.clone();
        assert_eq!(t.change("C:\\a", &names(&["하나 더.txt", "f0.txt"]), true, None), Err(Refused::Full));
        assert_eq!(t, before);
        // 풀고 나면 다시 고정할 수 있다
        assert_eq!(t.change("C:\\a", &names(&["f0.txt"]), false, None), Ok(true));
        assert_eq!(t.change("C:\\a", &names(&["하나 더.txt"]), true, None), Ok(true));
        // 파일에 상한보다 많이 적혀 있어도 상한까지만 읽는다
        let mut text = format!("{HEADER}\ndir=C:\\b\n");
        for i in 0..MAX_PER_FOLDER + 50 {
            text.push_str(&format!("top=g{i}\n"));
        }
        assert_eq!(Tops::parse(&text).unwrap().keys("C:\\b").len(), MAX_PER_FOLDER);

        let mut t = Tops::default();
        for i in 0..MAX_FOLDERS + 3 {
            t.change(&format!("C:\\d{i}"), &names(&["x"]), true, None).unwrap();
        }
        assert_eq!(t.folder_count(), MAX_FOLDERS);
        assert!(!t.is_top("C:\\d0", "x") && !t.is_top("C:\\d2", "x") && t.is_top("C:\\d3", "x"));
        // 다시 손댄 폴더는 최근 것이 되어 남는다
        t.change("C:\\d3", &names(&["y"]), true, None).unwrap();
        t.change("C:\\새 폴더", &names(&["x"]), true, None).unwrap();
        assert!(t.is_top("C:\\d3", "x") && !t.is_top("C:\\d4", "x"));
    }

    /// 없어진 항목의 이름은 남아 있다가(돌아오면 다시 고정), 그 폴더에서 고정을 바꿀 때 지금 없는 것만 치워진다
    #[test]
    fn missing_names_stay_until_the_folder_is_edited() {
        let mut t = Tops::default();
        t.change("C:\\a", &names(&["남음.txt", "지워짐.txt"]), true, None).unwrap();
        // 목록을 모를 때(끊긴 폴더)는 치우지 않는다
        t.change("C:\\a", &names(&["새것.txt"]), true, None).unwrap();
        assert!(t.is_top("C:\\a", "지워짐.txt"));
        let present = keys(&["남음.txt", "새것.txt", "또.txt", "딴 파일.txt"]);
        assert_eq!(t.change("C:\\a", &names(&["또.txt"]), true, Some(&present)), Ok(true));
        assert_eq!(t.keys("C:\\a"), keys(&["남음.txt", "새것.txt", "또.txt"]));
        // 풀 때도 치운다. 다 치워지면 폴더 기록도 없어진다
        assert_eq!(t.change("C:\\a", &names(&["또.txt"]), false, Some(&keys(&["또.txt"]))), Ok(true));
        assert_eq!(t, Tops::default());
    }

    /// 사카두 안에서 이름을 바꾸면 고정이 따라간다. 대소문자만 바꿔도, 고정된 다른 이름을 덮어써도 하나로 남는다.
    /// 고정하지 않은 항목의 이름 바꾸기와 다른 폴더로 옮기기는 고정을 바꾸지 않는다
    #[test]
    fn a_rename_inside_the_folder_carries_the_pin() {
        let mut t = Tops::default();
        t.change("C:\\a", &names(&["초안.txt", "b.txt", "c.txt"]), true, None).unwrap();
        assert!(t.moved("C:\\a\\초안.txt", "C:\\a\\최종.txt"));
        assert_eq!(t.keys("C:\\a"), keys(&["최종.txt", "b.txt", "c.txt"]));
        assert!(t.serialize().contains("dir=C:\\a\ntop=최종.txt\ntop=b.txt\n"), "the renamed pin keeps its place: {}", t.serialize());
        assert!(t.moved("C:\\a\\b.txt", "C:\\a\\B.TXT"));
        assert!(t.serialize().contains("top=B.TXT\n"));
        assert_eq!(t.keys("C:\\a").len(), 3);
        assert!(t.moved("C:\\a\\c.txt", "C:\\a\\최종.txt"), "renamed over another pinned name");
        assert_eq!(t.keys("C:\\a"), keys(&["최종.txt", "b.txt"]));
        let before = t.clone();
        assert!(!t.moved("C:\\a\\고정 안 함.txt", "C:\\a\\딴 이름.txt"));
        assert!(!t.moved("C:\\a\\최종.txt", "C:\\b\\최종.txt"), "moved out: the name stays pinned for when it comes back");
        assert!(!t.moved("C:\\b\\최종.txt", "C:\\a\\최종.txt"));
        assert_eq!(t, before);
    }

    /// 폴더를 옮기거나 이름을 바꾸면 그 폴더와 아래 폴더의 고정이 새 경로로 간다. 이름이 겹치는 형제 폴더는 그대로고,
    /// 옮겨 간 곳에 이미 고정이 있으면 합친다. 고정된 폴더 자체의 이름 바꾸기는 부모의 고정도 따라간다
    #[test]
    fn moving_a_folder_carries_its_pins() {
        let mut t = Tops::default();
        t.change("C:\\일", &names(&["보고"]), true, None).unwrap();
        t.change("C:\\일\\보고", &names(&["a.txt"]), true, None).unwrap();
        t.change("C:\\일\\보고\\2026\\12월", &names(&["b.txt"]), true, None).unwrap();
        t.change("C:\\일\\보고서", &names(&["c.txt"]), true, None).unwrap();
        assert!(t.moved("C:\\일\\보고", "C:\\일\\Report"));
        assert!(t.is_top("C:\\일", "Report") && !t.is_top("C:\\일", "보고"));
        assert!(t.is_top("C:\\일\\Report", "a.txt") && t.is_top("C:\\일\\Report\\2026\\12월", "b.txt"));
        assert!(t.keys("C:\\일\\보고").is_empty() && t.keys("C:\\일\\보고\\2026\\12월").is_empty());
        assert!(t.is_top("C:\\일\\보고서", "c.txt"), "a sibling whose name only starts the same is untouched");
        // 다른 드라이브의, 이미 고정이 있는 폴더로
        t.change("D:\\보관\\Report", &names(&["z.txt"]), true, None).unwrap();
        assert!(t.moved("C:\\일\\Report", "D:\\보관\\Report"));
        assert_eq!(t.keys("D:\\보관\\Report"), keys(&["z.txt", "a.txt"]));
        assert!(t.is_top("D:\\보관\\Report\\2026\\12월", "b.txt"));
        assert!(t.is_top("C:\\일", "Report"), "moved out of its parent: the parent's pin stays for when it comes back");
        // 되돌리기(반대로 옮기기)도 같은 길이다
        assert!(t.moved("D:\\보관\\Report", "C:\\일\\Report"));
        assert!(t.is_top("C:\\일\\Report", "a.txt") && t.is_top("C:\\일\\Report", "z.txt") && t.keys("D:\\보관\\Report").is_empty());
        // 드라이브 루트로 옮겨도 경로가 바르게 이어진다
        assert!(t.moved("C:\\일\\Report", "E:\\R"));
        assert!(t.is_top("E:\\R\\2026\\12월", "b.txt") && t.is_top("E:\\R", "a.txt"));
        assert!(t.serialize().contains("dir=E:\\R\\2026\\12월\n"), "{}", t.serialize());
    }

    /// 회귀 (PR #124 리뷰): 고정한 파일이 든 폴더를 같은 이름 폴더에 합쳤다가 되돌려도 고정이 원래 폴더에 남아 있다.
    /// 합칠 때는 안의 항목만 하나씩 옮겨졌다고 알려 온다 (undo::moves): 다른 폴더로 나간 항목의 고정은 그대로 둔다
    #[test]
    fn pins_survive_a_folder_merge_and_its_undo() {
        let mut t = Tops::default();
        t.change("C:\\src\\A", &["new.txt".to_string()], true, None).unwrap();
        t.change("D:\\dst\\A", &["old.txt".to_string()], true, None).unwrap();
        // 합치기: 안의 파일이 옮겨진다
        t.moved("C:\\src\\A\\new.txt", "D:\\dst\\A\\new.txt");
        assert!(t.is_top("D:\\dst\\A", "old.txt") && !t.is_top("D:\\dst\\A", "new.txt"), "the destination keeps only its own pins");
        // 되돌리기: 파일이 돌아온다
        t.moved("D:\\dst\\A\\new.txt", "C:\\src\\A\\new.txt");
        assert!(t.is_top("C:\\src\\A", "new.txt"), "the restored file is still pinned");
        assert!(t.is_top("D:\\dst\\A", "old.txt") && !t.is_top("D:\\dst\\A", "new.txt"));
    }
}
