//! 확장자별 우클릭 메뉴 줄 (#179): 파일 종류마다 첫 메뉴에 바로 둘 앱. 사카두 항목 메뉴의 '열기' 바로 아래에 "앱에서 열기"로 보인다.
//! 설정 폴더의 menus.txt 에 머리 줄 다음 "open<TAB>확장자<TAB>보일 앱 이름<TAB>앱을 찾을 이름" 줄로 저장한다 (바뀔 때마다 바로).
//! 줄의 차례가 메뉴의 차례다.
//!
//! 고른 방식과 그 한계 (사용자 결정 2026-12-21):
//! - 앱은 Windows에 등록된 것만 둔다 ('연결 프로그램' 목록에서 고른다). 찾을 이름은 그 목록의 이름(실행 파일 경로나 앱 ID)이고,
//!   열 때 그 확장자의 목록에서 다시 찾는다. 사카두는 앱에 따로 넘기는 글(인자)도, 명령 줄도 적지 않는다
//! - 찾을 이름은 겹칠 수 있어(한 실행 파일이 여러 이름으로) 앱은 찾을 이름과 보일 이름의 짝으로 알아본다
//! - 앱을 지워 목록에서 사라져도 줄은 그대로 둔다 (누르면 찾지 못했다고 알린다). 빼는 것은 설정에서
//! - 사카두가 모르는 줄은 읽은 그대로 두었다가 다시 쓴다 (뒤에 폴더용 줄 같은 것을 더해도 앞 판이 지우지 않게)

use crate::util;

pub const HEADER: &str = "sakadu-menus 1";
/// 둘 수 있는 줄의 수 (모든 확장자를 합쳐서). 넘으면 더 넣지 않고 알린다
pub const MAX: usize = 64;

const FILE: &str = "menus.txt";
const OPEN: &str = "open";

/// 확장자 하나에 둔 앱 하나
#[derive(Debug, Clone, PartialEq)]
pub struct OpenApp {
    /// 확장자: 작은 글자, 앞의 점 없이 ("psd")
    pub ext: String,
    /// 메뉴에 보일 앱 이름 ("Adobe Photoshop 2025")
    pub name: String,
    /// 열 때 다시 찾을 이름 (연결 프로그램 목록의 이름: 실행 파일 경로나 앱 ID)
    pub id: String,
}

impl OpenApp {
    /// 메뉴 줄의 글 ("Adobe Photoshop 2025에서 열기"). 고르는 글자는 붙이지 않는다
    pub fn label(&self) -> String {
        format!("{}에서 열기", self.name)
    }

    /// 같은 앱인가: 찾을 이름(대소문자는 가리지 않는다)과 보일 이름이 같다
    pub fn is(&self, id: &str, name: &str) -> bool {
        self.id.to_lowercase() == id.to_lowercase() && self.name == name
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Line {
    Open(OpenApp),
    /// 모르는 줄: 그대로 둔다
    Other(String),
}

/// 줄을 바꾸지 못한 까닭
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refused {
    /// 이미 MAX개다
    Full,
    /// 확장자나 앱 이름을 알 수 없다 (확장자 없는 파일, 이름을 읽지 못한 앱)
    Unknown,
}

/// 더 넣을 수 없을 때 알릴 말
pub fn full_note() -> String {
    format!("우클릭 메뉴에는 {MAX}개까지 둘 수 있어요")
}

/// 확장자별 메뉴 줄 전체
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Menus {
    lines: Vec<Line>,
}

/// 경로의 확장자 (작은 글자, 점 없이). 없거나 이름이 점으로만 시작하면(".gitignore") None
pub fn ext_of(path: &str) -> Option<String> {
    let name = util::file_name(path);
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| ext.to_lowercase())
}

/// 저장할 칸에서 줄을 나누는 글자를 빈칸으로
fn field(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\r' || c == '\n' { ' ' } else { c }).collect::<String>().trim().to_string()
}

fn norm_ext(ext: &str) -> String {
    field(ext).trim_start_matches('.').to_lowercase()
}

impl Menus {
    /// 저장된 줄을 읽는다. 파일이 없으면 빈 것, 형식이 다르면 사본을 남기고 빈 것
    pub fn load() -> Menus {
        util::load_config(FILE, Menus::parse).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        util::save_config(FILE, &self.serialize())
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from(HEADER);
        out.push('\n');
        for line in &self.lines {
            match line {
                Line::Open(a) => out.push_str(&format!("{OPEN}\t{}\t{}\t{}\n", a.ext, a.name, a.id)),
                Line::Other(raw) => {
                    out.push_str(raw);
                    out.push('\n');
                }
            }
        }
        out
    }

    /// 머리 줄이 다르면 None. 칸이 빈 open 줄과 겹친 줄(같은 확장자·같은 앱)은 버리고, 모르는 줄과 빈 줄 아닌 것은 그대로 둔다
    pub fn parse(text: &str) -> Option<Menus> {
        let mut menus = Menus::default();
        for line in util::config_lines(text, HEADER)? {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                [OPEN, ext, name, id, ..] => {
                    let app = OpenApp { ext: norm_ext(ext), name: field(name), id: field(id) };
                    if !app.ext.is_empty() && !app.name.is_empty() && !app.id.is_empty() && !menus.has(&app.ext, &app.id, &app.name) && menus.len() < MAX {
                        menus.lines.push(Line::Open(app));
                    }
                }
                [OPEN, ..] => {}
                _ => menus.lines.push(Line::Other(line.to_string())),
            }
        }
        Some(menus)
    }

    /// 둔 줄들, 메뉴의 차례대로
    pub fn entries(&self) -> impl Iterator<Item = &OpenApp> {
        self.lines.iter().filter_map(|l| match l {
            Line::Open(a) => Some(a),
            Line::Other(_) => None,
        })
    }

    pub fn len(&self) -> usize {
        self.entries().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 그 확장자에 그 앱을 두었는가 (확장자는 점·대소문자를, 찾을 이름은 대소문자를 가리지 않는다)
    pub fn has(&self, ext: &str, id: &str, name: &str) -> bool {
        let ext = norm_ext(ext);
        let (id, name) = (field(id), field(name));
        self.entries().any(|a| a.ext == ext && a.is(&id, &name))
    }

    /// 그 확장자에 그 앱을 두거나(맨 뒤에), 이미 두었으면 뺀다. 두었으면 Ok(true), 뺐으면 Ok(false)
    pub fn toggle(&mut self, ext: &str, name: &str, id: &str) -> Result<bool, Refused> {
        let ext = norm_ext(ext);
        let (name, id) = (field(name), field(id));
        if ext.is_empty() || id.is_empty() || name.is_empty() {
            return Err(Refused::Unknown);
        }
        if let Some(i) = self.lines.iter().position(|l| matches!(l, Line::Open(a) if a.ext == ext && a.is(&id, &name))) {
            self.lines.remove(i);
            return Ok(false);
        }
        if self.len() >= MAX {
            return Err(Refused::Full);
        }
        self.lines.push(Line::Open(OpenApp { ext, name, id }));
        Ok(true)
    }

    /// k번째 줄(entries의 차례)을 뺀다
    pub fn remove(&mut self, k: usize) -> Option<OpenApp> {
        let i = self.line_of(k)?;
        match self.lines.remove(i) {
            Line::Open(a) => Some(a),
            Line::Other(_) => None,
        }
    }

    /// k번째 줄을 한 칸 위(up)나 아래로. 옮겼으면 true (끝이면 false). 모르는 줄은 제자리에 둔다
    pub fn move_by(&mut self, k: usize, up: bool) -> bool {
        let other = if up { k.checked_sub(1) } else { Some(k + 1) };
        let (Some(i), Some(j)) = (self.line_of(k), other.and_then(|o| self.line_of(o))) else { return false };
        self.lines.swap(i, j);
        true
    }

    /// entries의 k번째가 lines의 몇 번째인지
    fn line_of(&self, k: usize) -> Option<usize> {
        self.lines.iter().enumerate().filter(|(_, l)| matches!(l, Line::Open(_))).nth(k).map(|(i, _)| i)
    }

    /// 고른 파일들(폴더는 부르는 쪽이 뺀다) 모두에 둔 앱들: 파일마다 그 확장자에 같은 앱을 두었을 때만.
    /// 앱마다 하나, 처음 나온 줄의 차례로. 확장자 없는 파일이 끼거나 고른 것이 없으면 빈 목록
    pub fn for_files(&self, paths: &[String]) -> Vec<&OpenApp> {
        let Some(exts) = paths.iter().map(|p| ext_of(p)).collect::<Option<Vec<_>>>() else { return Vec::new() };
        let Some(first) = exts.first() else { return Vec::new() };
        let mut out: Vec<&OpenApp> = Vec::new();
        for a in self.entries() {
            if a.ext != *first || out.iter().any(|o| o.is(&a.id, &a.name)) {
                continue;
            }
            if exts.iter().all(|e| self.entries().any(|b| b.ext == *e && b.is(&a.id, &a.name))) {
                out.push(a);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn labels(v: &[&OpenApp]) -> Vec<String> {
        v.iter().map(|a| a.label()).collect()
    }

    const PS: &str = r"C:\Program Files\Adobe\Photoshop.exe";
    const CODE: &str = r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe";

    /// 확장자: 작은 글자로, 점으로 시작하는 이름과 확장자 없는 이름은 없음
    #[test]
    fn ext_of_reads_the_last_dot() {
        assert_eq!(ext_of(r"C:\a\그림.PSD").as_deref(), Some("psd"));
        assert_eq!(ext_of(r"C:\a\b.tar.gz").as_deref(), Some("gz"));
        assert_eq!(ext_of(r"C:\a\.gitignore"), None);
        assert_eq!(ext_of(r"C:\a\README"), None);
        assert_eq!(ext_of(r"C:\a\끝점."), None);
    }

    /// 두기와 빼기: 같은 확장자·같은 앱이면 뺀다 (확장자의 점·대소문자, 찾을 이름의 대소문자는 가리지 않는다)
    #[test]
    fn toggle_adds_then_removes() {
        let mut m = Menus::default();
        assert_eq!(m.toggle(".PSD", "Adobe Photoshop", PS), Ok(true));
        assert!(m.has("psd", &PS.to_uppercase(), "Adobe Photoshop"));
        assert_eq!(m.entries().next().unwrap().ext, "psd");
        assert_eq!(m.toggle("psd", "Adobe Photoshop", &PS.to_lowercase()), Ok(false));
        assert!(m.is_empty());
        assert_eq!(m.toggle("", "앱", PS), Err(Refused::Unknown), "확장자 없는 파일");
        assert_eq!(m.toggle("psd", "", PS), Err(Refused::Unknown), "이름을 읽지 못한 앱은 넣지 않는다");
    }

    /// MAX개가 차면 더 넣지 않지만 빼기는 된다
    #[test]
    fn toggle_stops_at_max() {
        let mut m = Menus::default();
        for k in 0..MAX {
            assert_eq!(m.toggle(&format!("e{k}"), "앱", PS), Ok(true));
        }
        assert_eq!(m.toggle("more", "앱", PS), Err(Refused::Full));
        assert_eq!(m.toggle("e0", "앱", PS), Ok(false));
        assert_eq!(m.toggle("more", "앱", PS), Ok(true));
    }

    /// 찾을 이름이 같아도 보일 이름이 다르면 다른 앱이다 (한 실행 파일이 '문서'·'표' 두 이름으로). 이름까지 같으면 하나다
    #[test]
    fn same_lookup_name_with_other_names_are_other_apps() {
        let office = r"C:\Program Files\LibreOffice\program\soffice.exe";
        let mut m = Menus::default();
        assert_eq!(m.toggle("csv", "LibreOffice Calc", office), Ok(true));
        assert_eq!(m.toggle("csv", "LibreOffice Writer", office), Ok(true));
        assert!(m.has("csv", office, "LibreOffice Calc") && m.has("csv", office, "LibreOffice Writer"));
        assert!(!m.has("csv", office, "LibreOffice"));
        assert_eq!(labels(&m.for_files(&paths(&[r"C:\a\x.csv"]))), ["LibreOffice Calc에서 열기", "LibreOffice Writer에서 열기"]);
        assert_eq!(m.toggle("csv", "LibreOffice Writer", office), Ok(false), "Writer만 뺀다");
        assert_eq!(labels(&m.for_files(&paths(&[r"C:\a\x.csv"]))), ["LibreOffice Calc에서 열기"]);
        // 파일의 같은 이름 줄은 하나로 읽는다
        let text = format!("{HEADER}\nopen\tcsv\tLibreOffice\t{office}\nopen\tcsv\tLibreOffice\t{office}\n");
        assert_eq!(Menus::parse(&text).unwrap().len(), 1);
    }

    /// 저장하고 다시 읽으면 같다. 줄 나누는 글자는 칸에 남지 않는다
    #[test]
    fn round_trip() {
        let mut m = Menus::default();
        m.toggle("psd", "Adobe\tPhotoshop", PS).unwrap();
        m.toggle("md", "Visual Studio Code", CODE).unwrap();
        let text = m.serialize();
        assert_eq!(text, format!("{HEADER}\nopen\tpsd\tAdobe Photoshop\t{PS}\nopen\tmd\tVisual Studio Code\t{CODE}\n"));
        assert_eq!(Menus::parse(&text), Some(m));
    }

    /// 머리 줄이 다르면 읽지 않는다. 모르는 줄은 그 자리에 그대로 남고, 칸이 빈 줄·겹친 줄은 버린다
    #[test]
    fn parse_keeps_unknown_lines() {
        assert_eq!(Menus::parse("sakadu-menus 9\nopen\tpsd\tPS\tps.exe\n"), None);
        let text = format!("{HEADER}\nfolder\tcode\tCode.exe\r\nopen\tpsd\tPS\tps.exe\nopen\tpsd\tPS\tPS.EXE\nopen\tmd\t\tcode.exe\nopen\tmd\n\n");
        let mut m = Menus::parse(&text).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m.serialize(), format!("{HEADER}\nfolder\tcode\tCode.exe\nopen\tpsd\tPS\tps.exe\n"));
        // 옮기기·빼기는 모르는 줄을 건드리지 않는다
        m.toggle("md", "Code", "code.exe").unwrap();
        assert!(m.move_by(1, true));
        assert_eq!(m.serialize(), format!("{HEADER}\nfolder\tcode\tCode.exe\nopen\tmd\tCode\tcode.exe\nopen\tpsd\tPS\tps.exe\n"));
        assert_eq!(m.remove(0).map(|a| a.ext), Some("md".into()));
        assert_eq!(m.serialize(), format!("{HEADER}\nfolder\tcode\tCode.exe\nopen\tpsd\tPS\tps.exe\n"));
    }

    /// 한 칸씩 옮기기: 끝에서는 옮기지 않는다
    #[test]
    fn move_by_swaps_neighbours() {
        let mut m = Menus::default();
        for e in ["a", "b", "c"] {
            m.toggle(e, "앱", PS).unwrap();
        }
        assert!(!m.move_by(0, true));
        assert!(!m.move_by(2, false));
        assert!(m.move_by(0, false));
        assert_eq!(m.entries().map(|a| a.ext.as_str()).collect::<Vec<_>>(), ["b", "a", "c"]);
        assert!(!m.move_by(9, true));
        assert!(m.remove(9).is_none());
    }

    /// 고른 파일들에 맞는 줄: 파일마다 그 확장자에 같은 앱을 두었을 때만, 앱마다 하나, 줄의 차례로
    #[test]
    fn for_files_needs_every_file() {
        let mut m = Menus::default();
        m.toggle("psd", "Photoshop", PS).unwrap();
        m.toggle("md", "VS Code", CODE).unwrap();
        m.toggle("psd", "VS Code", CODE).unwrap();
        m.toggle("png", "Photoshop", PS).unwrap();
        m.toggle("png", "Photoshop 2026", PS).unwrap();
        assert_eq!(labels(&m.for_files(&paths(&[r"C:\a\x.PSD"]))), ["Photoshop에서 열기", "VS Code에서 열기"]);
        assert_eq!(labels(&m.for_files(&paths(&[r"C:\a\x.psd", r"D:\b\y.png"]))), ["Photoshop에서 열기"], "다른 폴더여도 된다");
        assert_eq!(labels(&m.for_files(&paths(&[r"C:\a\x.md", r"C:\a\y.psd"]))), ["VS Code에서 열기"]);
        assert!(m.for_files(&paths(&[r"C:\a\x.psd", r"C:\a\y.txt"])).is_empty(), "둔 앱이 없는 확장자가 끼었다");
        assert!(m.for_files(&paths(&[r"C:\a\x.psd", r"C:\a\README"])).is_empty(), "확장자 없는 파일이 끼었다");
        assert!(m.for_files(&[]).is_empty());
    }
}
