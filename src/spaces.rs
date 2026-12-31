//! 공유 공간 (#145): 진짜 폴더 하나(공유 폴더)를 여러 폴더(구성 폴더)의 목록 맨 아래 구역에 함께 보여 준다.
//! 한 파일이 여러 분류(거래처 폴더·캠페인 폴더)에 걸치는 일을 "함께 쓰는 서랍"으로 푼다.
//! 설정 폴더의 spaces.txt 에 공간마다 "space=이름" 줄과 그 아래 "folder=공유 폴더", "id=파일 번호", "member=구성 폴더" 줄로 적는다.
//!
//! 고른 방식과 그 까닭:
//! - 파일은 늘 공유 폴더 안에 진짜로 있다. 이 기록은 "어느 폴더들이 어느 공유 폴더를 함께 본다"는 것뿐이라,
//!   기록이 깨지거나 공유를 끝내도 공유 폴더와 그 안의 파일은 그대로 남는다 (탐색기·다른 PC에서는 보통 폴더로 보인다)
//! - 폴더 안에 표시 파일을 두지 않는다: 남의 폴더에 흔적을 남기지 않고, 받은 압축 파일·NAS에 누가 심어 둔 표시로
//!   사카두가 엉뚱한 경로(다른 서버)를 읽게 되는 일도 없다. 공간은 사용자가 이 PC에서 만든 것만 있다
//! - 폴더는 경로 글자로 알아본다 (tops와 같은 규칙: 대소문자·한글 자모 나뉨·끝의 '\'를 가리지 않는다)
//! - 공유 폴더의 파일 번호(id)를 적어 둔다: 읽을 때 같은 폴더인지(정션으로 바꿔치기되지 않았는지), 밖에서 옮겼으면 어디인지 찾는 데 쓴다
//!
//! 새 공유 폴더의 자리: Windows는 한곳(C:\LINK)에 01, 02 …로 이어 만들고(plan_home), 맥은 사용자가 고른 곳에 "링크 - 이름"으로 만든다(plan_named)
//!
//! 만들 때 막는 것 (plan_home, plan_new, check_member):
//! - 서로 위아래인 구성 폴더 (같은 파일이 일반 줄과 구역에 두 번 보이고, 모두 고르기로 공유 폴더째 지워질 수 있다)
//! - 공유 폴더가 구성 폴더 안이나 위, 다른 공간의 공유 폴더 안에 생기는 것. 공유 폴더를 다른 공간의 구성 폴더로 쓰는 것

use crate::link_scopes::{self, Kept, Scope};
use crate::tops::{dir_key, rest_under};
use crate::util;

pub const HEADER: &str = "sakadu-spaces 1";
const FILE: &str = "spaces.txt";
/// 저장할 때마다 바로 앞의 기록을 남기는 파일 ("전 기록으로 되돌리기")
const PREV_FILE: &str = "spaces.prev.txt";
pub const MAX_SPACES: usize = 200;
pub const MAX_MEMBERS: usize = 32;
/// 공간 이름의 최대 글자 수
pub const NAME_MAX: usize = 60;
/// 만들기 판의 이름 칸에 처음 들어 있는 이름. 그대로 두고 만들면 같은 이름의 폴더가 있을 때 뒤에 번호를 붙인다 (plan_named)
pub const NEW_NAME: &str = "새 링크";
/// 고른 자리에 만드는 공유 폴더 이름의 앞말
pub const FOLDER_PREFIX: &str = "링크 - ";
/// Windows에서 새 공유 폴더를 모아 두는 폴더의 이름 (C:\LINK). 이 폴더만 숨김으로 만들고, 안의 번호 폴더는 숨기지 않는다
pub const HOME_NAME: &str = "LINK";
/// 그 안의 폴더에 붙이는 가장 큰 번호. 더 긴 숫자("2027")는 사용자가 지은 이름으로 본다
const HOME_LAST: u32 = 999;

/// 공유 폴더의 파일 번호: (볼륨 일련번호, 파일 번호). 모르면(번호로 열 수 없는 디스크) None
pub type FolderId = Option<(u32, u64)>;

#[derive(Debug, Clone, PartialEq)]
pub struct Space {
    pub name: String,
    /// 공유 폴더 (정규화한 경로)
    pub folder: String,
    pub folder_id: FolderId,
    /// 구성 폴더들 (정규화한 경로, 적은 순서)
    pub members: Vec<String>,
    /// 몇 폴더에서만 보이는 파일이 든 범위 폴더들 (#168, link_scopes). spaces.txt가 아니라 link-scopes.txt에 적는다
    pub scopes: Vec<Scope>,
}

#[derive(Debug, Clone, Default)]
pub struct Spaces {
    list: Vec<Space>,
    /// 지금 없는 Link의 범위 (연결을 끝냈거나 전 기록에만 있다). 그 Link가 돌아오면 다시 붙인다
    kept: Vec<Kept>,
}

/// 남겨 둔 범위(kept)는 견주지 않는다: 지금 Link들이 같으면 같은 기록이다
impl PartialEq for Spaces {
    fn eq(&self, other: &Spaces) -> bool {
        self.list == other.list
    }
}

/// 공간을 만들거나 고치지 못한 까닭. 사용자에게는 text()로 알린다
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// 구성 폴더가 둘보다 적다
    TooFew,
    TooMany,
    /// 이름이 비었거나 너무 길거나 폴더 이름으로 쓸 수 없다 (까닭)
    BadName(String),
    /// 두 구성 폴더가 서로 위아래다
    Nested(String, String),
    /// 모아 두는 폴더(C:\LINK)를 쓸 수 없어 사용자가 자리를 골라야 한다
    PickPlace,
    /// 고른 자리(공유 폴더)가 구성 폴더와 같거나 그 안·위다
    PlaceInMember(String),
    /// 공유 폴더 자리에 이미 무엇이 있다
    Exists(String),
    /// 같은 이름의 공간이 이미 있다 (이름)
    NameTaken(String),
    /// 그 폴더는 다른 공간의 공유 폴더이거나 그 안·위다
    OtherSpace(String),
    /// 이미 그 공간의 구성 폴더다
    AlreadyMember,
    /// 공간이 너무 많다
    Full,
}

impl Problem {
    pub fn text(&self) -> String {
        match self {
            Problem::TooFew => "폴더를 두 개 이상 골라 주세요".to_string(),
            Problem::TooMany => format!("한 링크에는 폴더를 {MAX_MEMBERS}개까지 연결할 수 있어요"),
            Problem::BadName(why) => why.clone(),
            Problem::Nested(a, b) => format!("한 폴더가 다른 폴더 안에 있어서 연결할 수 없어요: {} · {}", util::file_name(a), util::file_name(b)),
            Problem::PickPlace => "링크 폴더를 만들 곳을 골라 주세요".to_string(),
            Problem::PlaceInMember(m) => format!("연결할 폴더({}) 안이나 그 위에는 링크 폴더를 만들 수 없어요", util::file_name(m)),
            Problem::Exists(p) => format!("같은 이름이 이미 있어요: {p}"),
            Problem::NameTaken(n) => format!("같은 이름의 링크가 이미 있어요: {n}"),
            Problem::OtherSpace(p) => format!("다른 링크와 겹쳐서 쓸 수 없어요: {p}"),
            Problem::AlreadyMember => "이미 이 링크에 연결된 폴더예요".to_string(),
            Problem::Full => format!("링크는 {MAX_SPACES}개까지 만들 수 있어요"),
        }
    }
}

/// a와 b가 같은 폴더인지
pub fn same_dir(a: &str, b: &str) -> bool {
    dir_key(a) == dir_key(b)
}

/// child가 dir 안(아래 어딘가)에 있는지. 같은 폴더면 false
pub fn is_inside(child: &str, dir: &str) -> bool {
    rest_under(&util::normalize(child), &dir_key(dir)).is_some_and(|rest| !rest.is_empty())
}

/// a와 b가 같거나 한쪽이 다른 쪽 안에 있는지
fn overlaps(a: &str, b: &str) -> bool {
    same_dir(a, b) || is_inside(a, b) || is_inside(b, a)
}

/// 드라이브나 공유의 맨 위인지 ("D:\", "\\nas\share")
pub fn is_root(dir: &str) -> bool {
    let d = util::normalize(dir);
    d.len() <= util::root_len(&d)
}

/// 공간 이름을 다듬고 쓸 수 있는지 본다 (공유 폴더 이름의 일부가 된다)
pub fn clean_name(name: &str) -> Result<String, Problem> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_end_matches('.').trim().to_string();
    if name.is_empty() {
        return Err(Problem::BadName("이름을 적어 주세요".to_string()));
    }
    if name.chars().count() > NAME_MAX {
        return Err(Problem::BadName(format!("이름은 {NAME_MAX}자까지 쓸 수 있어요")));
    }
    if let Some(why) = util::name_problem(&name) {
        return Err(Problem::BadName(why));
    }
    Ok(name)
}

/// 공유 폴더가 구성 폴더나 다른 공간과 겹치는 곳으로 옮겨져 그 구역을 열지 않을 때 머리글에 보일 말
pub fn moved_into_text(to: &str) -> String {
    format!("링크 폴더가 다른 링크와 겹치는 곳으로 옮겨졌어요: {to}")
}

/// 새 공유 폴더의 이름 ("링크 - 이름")
pub fn folder_name(name: &str) -> String {
    format!("{FOLDER_PREFIX}{name}")
}

/// 모아 두는 폴더(C:\LINK) 안의 번호 폴더면 그 폴더와 번호 ("C:\LINK\01" → "C:\LINK", 1)
fn home_number(folder: &str) -> Option<(String, u32)> {
    let home = util::parent(folder).filter(|h| util::file_name(h).eq_ignore_ascii_case(HOME_NAME))?;
    let digits = Some(util::file_name(folder)).filter(|n| n.len() >= 2 && n.bytes().all(|b| b.is_ascii_digit()))?;
    let n = digits.parse().ok().filter(|n| (1..=HOME_LAST).contains(n))?;
    Some((home, n))
}

/// 네트워크 경로(\\서버\…)의 서버 이름 (소문자). 아니면 None
fn server_of(path: &str) -> Option<String> {
    let rest = path.strip_prefix("\\\\")?;
    Some(rest.split('\\').next().unwrap_or("").to_lowercase())
}

/// 구성 폴더 member를 열 때 공유 폴더 folder를 저절로 읽어도 되는지.
/// 공유 폴더가 다른 서버(\\서버\…)에 있으면 저절로 읽지 않는다: 기록이 고쳐져(손으로, 동기화된 설정, 악성 프로그램)
/// 낯선 서버를 가리키면 폴더를 열 때마다 그 서버에 접속해 Windows 로그인 정보가 넘어갈 수 있다. 그때는 사용자가 누를 때만 읽는다.
/// 드라이브 문자 경로는 이 PC의 디스크이거나 사용자가 연결해 둔 드라이브라 읽는다
pub fn auto_read(member: &str, folder: &str) -> bool {
    match server_of(folder) {
        None => true,
        Some(server) => !server.is_empty() && server_of(member).as_deref() == Some(server.as_str()),
    }
}

/// 새 공간을 만들 계획: 만들 공유 폴더의 경로와 다듬은 이름
#[derive(Debug, Clone, PartialEq)]
pub struct NewSpace {
    pub name: String,
    pub folder: String,
    pub members: Vec<String>,
}

impl Spaces {
    /// 저장된 공간을 읽는다. 파일이 없으면 빈 것, 형식이 다르면 사본을 남기고 빈 것
    pub fn load() -> Spaces {
        let mut spaces = util::load_config(FILE, Spaces::parse).unwrap_or_default();
        spaces.attach(util::load_config(link_scopes::FILE, link_scopes::parse).unwrap_or_default());
        crate::pane::set_link_names(spaces.shown_names());
        spaces
    }

    /// 읽은 범위를 제 Link에 붙인다. 지금 없는 Link의 것은 남겨 둔다
    fn attach(&mut self, scopes: Vec<Kept>) {
        for k in scopes {
            match self.list.iter_mut().find(|s| s.scopes.is_empty() && k.is_for(s)) {
                Some(s) => s.scopes = k.scopes,
                None => self.kept.push(k),
            }
        }
    }

    /// link-scopes.txt에 적을 글. 적을 범위가 하나도 없으면 None
    fn scopes_text(&self) -> Option<String> {
        let own = self.list.iter().filter(|s| !s.scopes.is_empty()).map(|s| Kept { folder: s.folder.clone(), id: s.folder_id, scopes: s.scopes.clone() });
        let all: Vec<Kept> = own.chain(self.kept.iter().cloned()).collect();
        (!all.is_empty()).then(|| link_scopes::serialize(&all))
    }

    /// 범위를 path에 적는다. 바뀐 것이 없거나, 범위를 쓴 적이 없으면 파일을 만들지 않는다
    fn save_scopes_at(&self, path: &std::path::Path) -> std::io::Result<()> {
        let old = util::read_config(path);
        match self.scopes_text() {
            None if old.is_none() => Ok(()),
            text => {
                let text = text.unwrap_or_else(|| link_scopes::serialize(&[]));
                if old.as_deref() == Some(text.as_str()) { Ok(()) } else { util::write_config(path, &text) }
            }
        }
    }

    /// 저장한다. 바로 앞의 파일을 spaces.prev.txt로 남긴 뒤 새로 쓴다 (임시 파일에 쓰고 바꿔 넣는다).
    /// 범위를 먼저 적는다: 그 뒤에 멈춰도 파일 번호로 제 Link에 붙는다
    pub fn save(&self) -> std::io::Result<()> {
        match (util::config_file(FILE), util::config_file(PREV_FILE), util::config_file(link_scopes::FILE)) {
            (Some(path), Some(prev), Some(scopes)) => {
                self.save_scopes_at(&scopes)?;
                self.save_at(&path, &prev)?;
                crate::pane::set_link_names(self.shown_names());
                Ok(())
            }
            _ => Err(std::io::Error::other("APPDATA 없음")),
        }
    }

    /// path에 쓴다. 그 자리에 읽을 수 있는 다른 기록이 있으면 먼저 prev에 옮겨 적는다
    /// (읽지 못하는 파일은 prev를 덮지 않는다: 그 파일은 util이 따로 사본을 남긴다)
    fn save_at(&self, path: &std::path::Path, prev: &std::path::Path) -> std::io::Result<()> {
        let text = self.serialize();
        if let Some(old) = util::read_config(path)
            && old != text
            && Spaces::parse(&old).is_some()
        {
            util::write_config(prev, &old)?;
        }
        util::write_config(path, &text)
    }

    /// 바로 앞에 저장했던 기록 (없거나 읽지 못하면 None). 범위는 지금 것을 붙인다 (범위 폴더는 디스크에 있는 그대로다)
    pub fn load_prev() -> Option<Spaces> {
        let mut spaces = Spaces::read_at(&util::config_file(PREV_FILE)?)?;
        let scopes = util::config_file(link_scopes::FILE).and_then(|p| util::read_config(&p)).and_then(|t| link_scopes::parse(&t));
        spaces.attach(scopes.unwrap_or_default());
        Some(spaces)
    }

    /// 적은 글을 다시 읽어도 같은 Link들인지 (겹치는 폴더가 생기면 다시 읽을 때 그 줄이 빠진다). 범위는 따로 적으니 견주지 않는다
    pub fn reads_back(&self) -> bool {
        let strip = |s: &Space| Space { scopes: Vec::new(), ..s.clone() };
        Spaces::parse(&self.serialize()).is_some_and(|back| back.list.iter().eq(self.list.iter().map(strip).collect::<Vec<_>>().iter()))
    }

    fn read_at(path: &std::path::Path) -> Option<Spaces> {
        Spaces::parse(&util::read_config(path)?)
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from(HEADER);
        out.push('\n');
        for s in &self.list {
            out.push_str(&format!("space={}\nfolder={}\n", s.name, s.folder));
            if let Some((vol, id)) = s.folder_id {
                out.push_str(&format!("id={}\n", id_text((vol, id))));
            }
            for m in &s.members {
                out.push_str(&format!("member={m}\n"));
            }
        }
        out
    }

    /// 머리 줄이 다르면 None. 모르는 줄, 제어 문자가 든 값, 공유 폴더가 없는 공간은 건너뛴다.
    /// 읽은 뒤에도 만들 때의 규칙을 다시 본다: 손으로 고친 파일에 겹치는 폴더가 있으면 그 줄을 버린다
    pub fn parse(text: &str) -> Option<Spaces> {
        let lines = util::config_lines(text, HEADER)?;
        let mut raw: Vec<Space> = Vec::new();
        for line in lines {
            let line = line.trim_end_matches('\r');
            let Some((key, value)) = line.split_once('=') else { continue };
            if value.chars().any(|c| (c as u32) < 0x20) {
                continue;
            }
            match key {
                "space" => raw.push(Space { name: value.trim().to_string(), folder: String::new(), folder_id: None, members: Vec::new(), scopes: Vec::new() }),
                "folder" if !value.trim().is_empty() => {
                    if let Some(s) = raw.last_mut() {
                        s.folder = util::normalize(value);
                    }
                }
                "id" => {
                    if let Some(s) = raw.last_mut() {
                        s.folder_id = parse_id(value);
                    }
                }
                "member" if !value.trim().is_empty() => {
                    if let Some(s) = raw.last_mut() {
                        s.members.push(util::normalize(value));
                    }
                }
                _ => {}
            }
        }
        let mut spaces = Spaces::default();
        for mut s in raw {
            if s.folder.is_empty() || s.name.is_empty() || spaces.list.len() >= MAX_SPACES {
                continue;
            }
            if spaces.list.iter().any(|o| overlaps(&o.folder, &s.folder) || o.members.iter().any(|m| overlaps(m, &s.folder))) {
                continue;
            }
            let members = std::mem::take(&mut s.members);
            for m in members {
                if s.members.len() < MAX_MEMBERS && spaces.member_ok(&s, &m).is_ok() {
                    s.members.push(m);
                }
            }
            spaces.list.push(s);
        }
        Some(spaces)
    }

    pub fn list(&self) -> &[Space] {
        &self.list
    }

    pub fn get(&self, i: usize) -> Option<&Space> {
        self.list.get(i)
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// dir을 구성 폴더로 둔 공간들의 번호 (적은 순서)
    pub fn of_member(&self, dir: &str) -> Vec<usize> {
        let key = dir_key(dir);
        (0..self.list.len()).filter(|&i| self.list[i].members.iter().any(|m| dir_key(m) == key)).collect()
    }

    /// dir이 공유 폴더인 공간의 번호
    pub fn of_folder(&self, dir: &str) -> Option<usize> {
        self.list.iter().position(|s| same_dir(&s.folder, dir))
    }

    /// 함께 묶을 폴더들을 정규화하고(중복은 하나로) 묶을 수 있는지 본다: 수, 서로 위아래, 다른 공간의 공유 폴더
    fn check_members(&self, members: &[String]) -> Result<Vec<String>, Problem> {
        if self.list.len() >= MAX_SPACES {
            return Err(Problem::Full);
        }
        let mut list: Vec<String> = Vec::new();
        for m in members {
            let m = util::normalize(m);
            if !m.is_empty() && !list.iter().any(|o| same_dir(o, &m)) {
                list.push(m);
            }
        }
        if list.len() < 2 {
            return Err(Problem::TooFew);
        }
        if list.len() > MAX_MEMBERS {
            return Err(Problem::TooMany);
        }
        for (i, a) in list.iter().enumerate() {
            for b in &list[i + 1..] {
                if is_inside(a, b) || is_inside(b, a) {
                    return Err(Problem::Nested(a.clone(), b.clone()));
                }
            }
        }
        match list.iter().find(|m| self.list.iter().any(|s| overlaps(&s.folder, m))) {
            Some(m) => Err(Problem::OtherSpace(m.clone())),
            None => Ok(list),
        }
    }

    /// 모아 두는 폴더 home(C:\LINK)에 다음 번호(01, 02 …)로 만들 계획 (Windows). 번호는 기록에 있는 가장 큰 번호 다음부터 보고,
    /// 이미 무엇이 있는 번호는 건너뛴다: 끝낸 공간의 폴더에 남은 파일이 새 공간에 섞이지 않게.
    /// 폴더 이름에 공간 이름이 없으니 이름은 기록끼리 견준다: 처음 이름(NEW_NAME) 그대로면 "새 링크 2", "3" …, 적은 이름이 겹치면 막는다.
    /// home을 쓸 수 없으면(그 폴더나 그 위가 묶여 있다, 번호가 다 찼다) Problem::PickPlace: 고른 자리로 plan_picked를 부른다.
    /// exists는 그 경로에 무엇이 있는지 묻는다 (디스크를 보는 일은 부르는 쪽이 한다)
    pub fn plan_home(&self, members: &[String], name: &str, home: &str, exists: impl Fn(&str) -> bool) -> Result<NewSpace, Problem> {
        let members = self.check_members(members)?;
        let name = self.free_name(name)?;
        let taken: Vec<&String> = members.iter().chain(self.list.iter().flat_map(|s| s.members.iter().chain([&s.folder]))).collect();
        if taken.iter().any(|d| same_dir(d, home) || is_inside(home, d)) {
            return Err(Problem::PickPlace);
        }
        let last = self.list.iter().filter_map(|s| home_number(&s.folder)).filter(|(h, _)| same_dir(h, home)).map(|(_, n)| n).max().unwrap_or(0);
        let mut folders = (last + 1..=HOME_LAST).map(|n| util::join(home, &format!("{n:02}")));
        let folder = folders.find(|f| !taken.iter().any(|d| overlaps(d, f)) && !exists(f)).ok_or(Problem::PickPlace)?;
        Ok(NewSpace { name, folder, members })
    }

    /// 다듬은 이름. 같은 이름의 공간이 있으면 처음 이름은 뒤에 번호를 붙이고, 사용자가 적은 이름은 막는다
    fn free_name(&self, name: &str) -> Result<String, Problem> {
        let name = clean_name(name)?;
        if !self.has_name(&name) {
            return Ok(name);
        }
        let mut numbered = (2..=MAX_SPACES + 1).map(|n| format!("{NEW_NAME} {n}"));
        if name == NEW_NAME { numbered.find(|n| !self.has_name(n)) } else { None }.ok_or(Problem::NameTaken(name))
    }

    /// 고른 자리 place에 "링크 - 이름"으로 만들 계획
    pub fn plan_new(&self, members: &[String], name: &str, place: &str, exists: impl Fn(&str) -> bool) -> Result<NewSpace, Problem> {
        let list = self.check_members(members)?;
        let name = clean_name(name)?;
        let folder = util::join(&util::normalize(place), &folder_name(&name));
        if let Some(m) = list.iter().find(|m| overlaps(m, &folder)) {
            return Err(Problem::PlaceInMember(m.clone()));
        }
        // 다른 공간의 공유 폴더·구성 폴더와 겹치면 안 된다: 구역이 구역 안에 보이거나 공유 폴더째 다른 구역에 걸린다
        for s in &self.list {
            // 같은 이름의 Link를 같은 곳에 또 만들려 했다: 겹친 게 아니라 이름이 있는 것이다
            if same_dir(&s.folder, &folder) {
                return Err(Problem::Exists(folder));
            }
            if overlaps(&s.folder, &folder) || s.members.iter().any(|m| overlaps(m, &folder)) {
                return Err(Problem::OtherSpace(s.folder.clone()));
            }
        }
        if exists(&folder) {
            return Err(Problem::Exists(folder));
        }
        Ok(NewSpace { name, folder, members: list })
    }

    /// 고른 자리에 만들 계획 (plan_new와 같은 규칙). 이름을 정하지 않아 처음 이름(NEW_NAME) 그대로인데 같은 이름의 폴더가
    /// 이미 있으면 "새 링크 2", "3" … 으로 짓는다
    pub fn plan_named(&self, members: &[String], name: &str, place: &str, exists: impl Fn(&str) -> bool) -> Result<NewSpace, Problem> {
        let mut last = Problem::Full;
        for n in 1..=if name == NEW_NAME { 20 } else { 1 } {
            let name = if n == 1 { name.to_string() } else { format!("{name} {n}") };
            match self.plan_new(members, &name, place, &exists) {
                Err(Problem::Exists(f)) => last = Problem::Exists(f),
                other => return other,
            }
        }
        Err(last)
    }

    /// plan_home이 자리를 고르라고 했을 때 고른 자리 place에 만들 계획 (Windows). plan_named에 더해 이름을 기록끼리도 견준다
    pub fn plan_picked(&self, members: &[String], name: &str, place: &str, exists: impl Fn(&str) -> bool) -> Result<NewSpace, Problem> {
        self.free_name(name)?;
        let named = |folder: &str| util::file_name(folder).strip_prefix(FOLDER_PREFIX).is_some_and(|n| self.has_name(n));
        self.plan_named(members, name, place, |p| named(p) || exists(p))
    }

    fn has_name(&self, name: &str) -> bool {
        self.list.iter().any(|s| s.name.to_lowercase() == name.to_lowercase())
    }

    /// 번호 폴더의 보일 이름: (경로, Link 이름). 폴더 이름이 "01"뿐이라 탭 제목과 경로 줄에는 공간 이름으로 보인다 (pane::set_link_names)
    pub fn shown_names(&self) -> Vec<(String, String)> {
        self.list.iter().filter(|s| home_number(&s.folder).is_some()).map(|s| (s.folder.clone(), s.name.clone())).collect()
    }

    /// 계획대로 만든 공유 폴더를 기록에 넣는다 (폴더는 부르는 쪽이 먼저 만든다). 넣은 공간의 번호
    pub fn add(&mut self, plan: NewSpace, folder_id: FolderId) -> usize {
        let space = Space { name: plan.name, folder: plan.folder, folder_id, members: plan.members, scopes: Vec::new() };
        // 같은 자리에 있던 예전 Link의 범위가 새 Link에 붙지 않게
        self.kept.retain(|k| !k.is_for(&space));
        self.list.push(space);
        self.list.len() - 1
    }

    /// 공간을 기록에서 뺀다 (공유를 끝낸다). 공유 폴더와 그 안의 파일은 건드리지 않는다: 빼낸 공간을 돌려준다
    pub fn remove(&mut self, i: usize) -> Option<Space> {
        let space = (i < self.list.len()).then(|| self.list.remove(i))?;
        if !space.scopes.is_empty() {
            self.kept.retain(|k| !k.is_for(&space));
            self.kept.push(Kept { folder: space.folder.clone(), id: space.folder_id, scopes: space.scopes.clone() });
        }
        Some(space)
    }

    /// 공간 i의 범위를 고친다 (f). f가 돌려준 것. 없는 공간이면 None
    pub fn edit<T>(&mut self, i: usize, f: impl FnOnce(&mut Space) -> Option<T>) -> Option<T> {
        f(self.list.get_mut(i)?)
    }

    /// dir이 어느 공간의 공유 폴더(None)나 범위 폴더(Some(k))인지
    pub fn part_at(&self, dir: &str) -> Option<(usize, Option<usize>)> {
        if let Some(i) = self.of_folder(dir) {
            return Some((i, None));
        }
        self.list.iter().enumerate().find_map(|(i, s)| s.scope_at(dir).map(|k| (i, Some(k))))
    }

    /// 빼낸 공간을 그 자리에 다시 넣는다 (되돌리기). 그사이 겹치는 공간이 생겼으면 넣지 않고 false
    pub fn restore(&mut self, i: usize, space: Space) -> bool {
        if self.list.len() >= MAX_SPACES || self.list.iter().any(|o| overlaps(&o.folder, &space.folder) || o.members.iter().any(|m| overlaps(m, &space.folder))) {
            return false;
        }
        self.kept.retain(|k| !k.is_for(&space));
        self.list.insert(i.min(self.list.len()), space);
        true
    }

    /// 공간 이름을 바꾼다 (기록의 이름만. 공유 폴더 이름은 그대로 둔다). 바뀌었으면 Ok(true)
    pub fn rename(&mut self, i: usize, name: &str) -> Result<bool, Problem> {
        let name = clean_name(name)?;
        let Some(s) = self.list.get_mut(i) else { return Ok(false) };
        let changed = s.name != name;
        s.name = name;
        Ok(changed)
    }

    /// space에 dir을 구성 폴더로 더해도 되는지
    fn member_ok(&self, space: &Space, dir: &str) -> Result<(), Problem> {
        if space.members.iter().any(|m| same_dir(m, dir)) {
            return Err(Problem::AlreadyMember);
        }
        if space.members.len() >= MAX_MEMBERS {
            return Err(Problem::TooMany);
        }
        if overlaps(&space.folder, dir) {
            return Err(Problem::PlaceInMember(dir.to_string()));
        }
        if let Some(m) = space.members.iter().find(|m| is_inside(m, dir) || is_inside(dir, m)) {
            return Err(Problem::Nested(m.clone(), dir.to_string()));
        }
        if let Some(o) = self.list.iter().find(|o| !same_dir(&o.folder, &space.folder) && overlaps(&o.folder, dir)) {
            return Err(Problem::OtherSpace(o.folder.clone()));
        }
        Ok(())
    }

    /// 이 폴더들로 새 공간을 만들 수 있는지 (끌고 있는 동안 놓을 자리를 보여 줄지 미리 본다)
    pub fn can_link(&self, members: &[String]) -> Result<(), Problem> {
        self.check_members(members).map(|_| ())
    }

    /// dir이 어느 공간의 공유 폴더와도 겹치지 않는지 (겹치면 묶을 수 없다)
    pub fn linkable(&self, dir: &str) -> bool {
        !self.list.iter().any(|s| overlaps(&s.folder, dir))
    }

    /// 공간 i에 dir을 구성 폴더로 더할 수 있는지 (메뉴 줄을 흐리게 할지 미리 본다). 없는 공간이면 Ok
    pub fn can_add(&self, i: usize, dir: &str) -> Result<(), Problem> {
        match self.list.get(i) {
            Some(space) => self.member_ok(space, &util::normalize(dir)),
            None => Ok(()),
        }
    }

    /// 공간 i에 구성 폴더를 더한다. 바뀌었으면 Ok(true)
    pub fn add_member(&mut self, i: usize, dir: &str) -> Result<bool, Problem> {
        let Some(space) = self.list.get(i) else { return Ok(false) };
        let dir = util::normalize(dir);
        self.member_ok(space, &dir)?;
        self.list[i].members.push(dir);
        Ok(true)
    }

    /// 공간 i에서 구성 폴더를 뺀다 (그 폴더의 목록에서 구역만 없어진다). 바뀌었으면 true
    pub fn remove_member(&mut self, i: usize, dir: &str) -> bool {
        let Some(s) = self.list.get_mut(i) else { return false };
        let before = s.members.len();
        s.members.retain(|m| !same_dir(m, dir));
        s.members.len() != before
    }

    /// 공유 폴더가 옮겨진 곳을 찾았다 (파일 번호로). 바뀌었으면 true
    pub fn relocate(&mut self, i: usize, folder: &str) -> bool {
        let folder = util::normalize(folder);
        let clash = self.clash_at(i, &folder);
        match self.list.get_mut(i) {
            Some(s) if !clash && !same_dir(&s.folder, &folder) => {
                s.folder = folder;
                true
            }
            _ => false,
        }
    }

    /// i번 공간의 공유 폴더를 folder에 두면 제 구성 폴더나 다른 공간(공유 폴더·구성 폴더)과 같거나 그 안·위인지
    fn clash_at(&self, i: usize, folder: &str) -> bool {
        self.list.iter().enumerate().any(|(k, o)| (k != i && overlaps(&o.folder, folder)) || o.members.iter().any(|m| overlaps(m, folder)))
    }

    /// i번 공간의 공유 폴더가 지금 제 구성 폴더나 다른 공간과 겹치는지 (사카두 안에서 옮긴 결과로 그렇게 됐을 수 있다).
    /// 겹치면 그 구역은 열지 않는다: 공유 파일이 구성 폴더의 보통 항목으로도 보여 함께 지워질 수 있다
    pub fn clashes(&self, i: usize) -> bool {
        self.get(i).is_some_and(|s| self.clash_at(i, &s.folder))
    }

    /// 사카두 밖에서 옮겨진 공유 폴더를 따라간다. 기록이 to를 가리키게 되면(이미 그랬던 것도) Some(바뀌었는지),
    /// 구성 폴더나 다른 공간과 겹치는 곳이라 따라갈 수 없으면 None
    pub fn follow_move(&mut self, i: usize, to: &str) -> Option<bool> {
        if self.relocate(i, to) {
            return Some(true);
        }
        self.get(i).filter(|s| same_dir(&s.folder, to)).map(|_| false)
    }

    /// 공유 폴더의 파일 번호를 적는다 (처음 만들 때 몰랐거나, 다시 찾았을 때). 바뀌었으면 true
    pub fn set_folder_id(&mut self, i: usize, id: FolderId) -> bool {
        match self.list.get_mut(i) {
            Some(s) if s.folder_id != id => {
                s.folder_id = id;
                true
            }
            _ => false,
        }
    }

    /// 사카두가 항목을 from에서 to로 옮겼거나 이름을 바꿨다 (전체 경로). from과 같거나 그 아래인 공유 폴더·구성 폴더가
    /// 새 경로를 따라간다. 바뀐 것이 있으면 true
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        if self.list.is_empty() && self.kept.is_empty() {
            return false;
        }
        let from_key = dir_key(from);
        let to_dir = util::normalize(to);
        self.moved_with(|path| carry(path, &from_key, &to_dir))
    }

    /// 공유 폴더와 구성 폴더가 이동을 따라간다. 맥은 대소문자를 가리고 실제 경로를 확인한다.
    pub fn moved_with(&mut self, mut update: impl FnMut(&mut String) -> bool) -> bool {
        let mut changed = false;
        for s in &mut self.list {
            let link = s.folder.clone();
            changed |= update(&mut s.folder);
            for m in &mut s.members {
                changed |= update(m);
            }
            // 옮긴 결과 같은 폴더가 둘이 되면 하나만 남긴다
            keep_first_of_same(&mut s.members);
            changed |= s.scopes_moved(&link, &mut update);
        }
        for k in &mut self.kept {
            changed |= update(&mut k.folder);
            changed |= link_scopes::members_moved(&mut k.scopes, &mut update);
        }
        changed
    }
}

/// 같은 폴더가 여럿이면 먼저 적은 하나만 남긴다
pub(crate) fn keep_first_of_same(dirs: &mut Vec<String>) {
    let mut seen: Vec<String> = Vec::new();
    dirs.retain(|m| {
        let k = dir_key(m);
        let fresh = !seen.contains(&k);
        seen.push(k);
        fresh
    });
}

/// 공유 공간에 묶으려고 표시해 둔 폴더들 (앱이 켜 있는 동안만 기억한다. 저장하지 않는다).
/// 서로 멀리 있는 폴더는 한 목록에서 함께 고를 수 없어, 하나씩 표시해 두었다가 한꺼번에 묶는다
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    list: Vec<String>,
}

impl Marks {
    pub fn list(&self) -> &[String] {
        &self.list
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn contains(&self, dir: &str) -> bool {
        self.list.iter().any(|m| same_dir(m, dir))
    }

    /// dir을 표시한다. 이미 표시했으면 Ok(false).
    /// 표시한 폴더와 위아래이거나, 어느 공간의 공유 폴더(또는 그 안·위)이거나, 너무 많으면 막는다
    pub fn mark(&mut self, dir: &str, spaces: &Spaces) -> Result<bool, Problem> {
        let dir = util::normalize(dir);
        if dir.is_empty() {
            return Ok(false);
        }
        if self.contains(&dir) {
            return Ok(false);
        }
        if self.list.len() >= MAX_MEMBERS {
            return Err(Problem::TooMany);
        }
        if let Some(m) = self.list.iter().find(|m| is_inside(m, &dir) || is_inside(&dir, m)) {
            return Err(Problem::Nested(m.clone(), dir));
        }
        if let Some(s) = spaces.list.iter().find(|s| overlaps(&s.folder, &dir)) {
            return Err(Problem::OtherSpace(s.folder.clone()));
        }
        self.list.push(dir);
        Ok(true)
    }

    /// 표시를 푼다. 풀었으면 true
    pub fn unmark(&mut self, dir: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|m| !same_dir(m, dir));
        self.list.len() != before
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// 사카두가 폴더를 옮기거나 이름을 바꿨다: 표시한 경로가 따라간다 (Spaces::moved와 같은 규칙). 바뀌었으면 true
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        let from_key = dir_key(from);
        let to_dir = util::normalize(to);
        let mut changed = false;
        for m in &mut self.list {
            changed |= carry(m, &from_key, &to_dir);
        }
        keep_first_of_same(&mut self.list);
        changed
    }

    /// 표시한 폴더들에 dirs를 더한 구성 폴더 목록 (이미 표시한 것은 한 번만). plan_new에 넘긴다
    pub fn with(&self, dirs: &[String]) -> Vec<String> {
        let mut out = self.list.clone();
        for d in dirs {
            let d = util::normalize(d);
            if !d.is_empty() && !out.iter().any(|m| same_dir(m, &d)) {
                out.push(d);
            }
        }
        out
    }
}

/// path가 from(그 열쇠 from_key) 자신이거나 그 안이면 to_dir 쪽으로 옮겨 적는다. 바꿨으면 true
fn carry(path: &mut String, from_key: &str, to_dir: &str) -> bool {
    let Some(rest) = rest_under(path, from_key).map(String::from) else { return false };
    *path = if rest.is_empty() { to_dir.to_string() } else { format!("{}{rest}", to_dir.trim_end_matches(util::sep_of(to_dir))) };
    true
}

pub(crate) fn id_text((vol, id): (u32, u64)) -> String {
    format!("{vol:08x}:{id:016x}")
}

pub(crate) fn parse_id(value: &str) -> FolderId {
    let (vol, id) = value.trim().split_once(':')?;
    Some((u32::from_str_radix(vol, 16).ok()?, u64::from_str_radix(id, 16).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn none(_: &str) -> bool {
        false
    }

    fn made(spaces: &mut Spaces, members: &[&str], name: &str) -> usize {
        let mut place = util::parent(members[0]).unwrap();
        while !members.iter().all(|m| is_inside(m, &place)) {
            place = util::parent(&place).unwrap();
        }
        let plan = spaces.plan_new(&dirs(members), name, &place, none).unwrap();
        spaces.add(plan, Some((7, 42)))
    }

    /// 고른 자리에 "링크 - 이름"을 만든다. 구성 폴더는 정규화되고 중복은 하나로 친다
    #[test]
    fn a_new_space_goes_in_the_picked_place() {
        let s = Spaces::default();
        let plan = s.plan_new(&dirs(&["D:\\업무\\캠페인\\봄", "d:\\업무\\거래처\\가나\\", "D:\\업무\\캠페인\\봄"]), "  봄  캠페인 ", "D:\\업무\\", none).unwrap();
        assert_eq!(plan.name, "봄 캠페인");
        assert_eq!(plan.folder, "D:\\업무\\링크 - 봄 캠페인");
        assert_eq!(plan.members, dirs(&["D:\\업무\\캠페인\\봄", "D:\\업무\\거래처\\가나"]));
    }

    const HOME: &str = "C:\\LINK";

    /// 새 Link 폴더는 한곳(C:\LINK)에 01, 02…로 이어 만든다: 묶는 폴더들이 어디에 있든, 같은 상위 폴더에서 또 만들든 겹치지 않는다.
    /// 0.29.0은 공통 상위 폴더에 늘 "Link - 새 Link"를 만들려다 "다른 Link와 겹쳐서 쓸 수 없어요"로 막혔다
    #[test]
    fn new_links_are_numbered_in_one_home() {
        let mut s = Spaces::default();
        let old = s.plan_new(&dirs(&["C:\\팀\\03_마케팅\\a", "C:\\팀\\03_마케팅\\b"]), NEW_NAME, "C:\\팀\\03_마케팅", none).unwrap();
        s.add(old, Some((7, 1)));
        let mut make = |m: &[&str], name: &str| {
            let plan = s.plan_home(&dirs(m), name, HOME, none).unwrap();
            let made = (plan.name.clone(), plan.folder.clone());
            s.add(plan, None);
            made
        };
        let is = |name: &str, folder: &str| (name.to_string(), folder.to_string());
        assert_eq!(make(&["C:\\팀\\03_마케팅\\캠페인\\새해", "C:\\팀\\03_마케팅\\인쇄물\\새해"], NEW_NAME), is("새 링크 2", "C:\\LINK\\01"));
        assert_eq!(make(&["C:\\팀\\03_마케팅\\캠페인\\새해", "C:\\팀\\03_마케팅\\인쇄물\\새해"], NEW_NAME), is("새 링크 3", "C:\\LINK\\02"));
        assert_eq!(make(&["D:\\a", "\\\\nas\\팀\\b"], "봄"), is("봄", "C:\\LINK\\03"), "other drives and servers need no question");
        assert_eq!(s.list()[0].folder, "C:\\팀\\03_마케팅\\링크 - 새 링크", "an older Link stays where it is");
        assert_eq!(Spaces::parse(&s.serialize()), Some(s.clone()), "the record reads back whole");
    }

    /// 번호는 가장 큰 번호 다음으로 간다. 끊은 Link의 폴더처럼 이미 있는 번호는 건너뛰고(그 파일이 새 Link에 섞이지 않게), 번호가 아닌 이름은 세지 않는다
    #[test]
    fn numbers_go_on_and_skip_what_is_there() {
        let mut s = Spaces::default();
        let next = |s: &Spaces, there: &[&str]| s.plan_home(&dirs(&["D:\\a", "D:\\b"]), NEW_NAME, HOME, |p| there.contains(&p)).unwrap();
        assert_eq!(next(&s, &["C:\\LINK\\01", "C:\\LINK\\02", "C:\\LINK\\2027"]).folder, "C:\\LINK\\03");
        for _ in 0..3 {
            let plan = next(&s, &[]);
            s.add(plan, None);
        }
        s.remove(0);
        assert_eq!(next(&s, &[]).folder, "C:\\LINK\\04", "an ended number is not filled again");
        assert_eq!(next(&s, &["C:\\LINK\\04"]).folder, "C:\\LINK\\05");
        s.relocate(0, "C:\\LINK\\2027");
        assert_eq!(next(&s, &[]).folder, "C:\\LINK\\04", "a folder renamed to a year is not a number");
        s.relocate(0, "C:\\LINK\\99");
        assert_eq!(next(&s, &[]).folder, "C:\\LINK\\100");
        // 묶는 폴더가 그 안에 있어도 번호만 비켜 간다
        let inside = Spaces::default().plan_home(&dirs(&["C:\\LINK\\01", "D:\\b"]), "x", HOME, none).unwrap();
        assert_eq!(inside.folder, "C:\\LINK\\02");
    }

    /// C:\LINK를 쓸 수 없어 고른 자리에 만들 때도 이름은 기록끼리 견준다: 다른 곳에 있는 Link와 같은 이름이 생기지 않게
    #[test]
    fn names_do_not_repeat_in_a_picked_place_either() {
        let mut s = Spaces::default();
        for name in [NEW_NAME, "봄"] {
            made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], name);
        }
        let plan = |name: &str, there: &str| s.plan_picked(&dirs(&["D:\\a", "D:\\b"]), name, "E:\\모음", |p| p == there);
        let made = plan(NEW_NAME, "").unwrap();
        assert_eq!((made.name.as_str(), made.folder.as_str()), ("새 링크 2", "E:\\모음\\링크 - 새 링크 2"));
        assert_eq!(plan(NEW_NAME, "E:\\모음\\링크 - 새 링크 2").unwrap().name, "새 링크 3", "a folder left there is skipped too");
        assert_eq!(plan("봄", ""), Err(Problem::NameTaken("봄".into())));
        assert_eq!(plan("여름", "").unwrap().folder, "E:\\모음\\링크 - 여름");
    }

    /// 번호로만 된 폴더는 공간 이름으로 보인다. 이름이 든 예전 폴더와 사용자가 지은 이름은 그대로
    #[test]
    fn numbered_folders_are_shown_by_the_link_name() {
        let mut s = Spaces::default();
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "예전");
        for name in ["봄", "여름", "가을"] {
            let plan = s.plan_home(&dirs(&["D:\\a", "D:\\b"]), name, HOME, none).unwrap();
            s.add(plan, None);
        }
        s.relocate(2, "C:\\LINK\\여름 자료");
        s.relocate(3, "D:\\2027\\03");
        assert_eq!(s.shown_names(), vec![("C:\\LINK\\01".to_string(), "봄".to_string())]);
    }

    /// 그 자리를 쓸 수 없으면(그 폴더나 그 위를 묶었다) 자리를 고르게 한다. 폴더가 번호라 이름은 기록끼리만 견준다
    #[test]
    fn a_home_in_use_asks_for_a_place_and_names_do_not_repeat() {
        let mut s = Spaces::default();
        let plan = |s: &Spaces, m: &[&str], name: &str| s.plan_home(&dirs(m), name, HOME, none);
        assert_eq!(plan(&s, &["C:\\", "D:\\b"], "x"), Err(Problem::PickPlace));
        assert_eq!(plan(&s, &["c:\\link\\", "D:\\b"], "x"), Err(Problem::PickPlace));
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "봄");
        assert_eq!(plan(&s, &["D:\\a", "D:\\b"], " 봄 "), Err(Problem::NameTaken("봄".into())));
        assert_eq!(plan(&s, &["D:\\업무\\링크 - 봄", "D:\\b"], "x"), Err(Problem::OtherSpace("D:\\업무\\링크 - 봄".into())));
        assert_eq!(plan(&s, &["D:\\a"], "x"), Err(Problem::TooFew));
        let shows_home = s.plan_new(&dirs(&["C:\\LINK", "D:\\업무\\c"]), "여름", "E:\\", none).unwrap();
        s.add(shows_home, None);
        assert_eq!(plan(&s, &["D:\\a", "D:\\b"], "x"), Err(Problem::PickPlace), "another Link shows C:\\LINK itself");
    }

    /// 서로 위아래인 구성 폴더, 하나뿐인 구성 폴더, 쓸 수 없는 이름, 이미 있는 자리는 막는다
    #[test]
    fn bad_plans_are_refused() {
        let s = Spaces::default();
        let plan = |m: &[&str], name: &str| s.plan_new(&dirs(m), name, "D:\\업무", none);
        assert_eq!(plan(&["D:\\업무\\a"], "x"), Err(Problem::TooFew));
        assert_eq!(plan(&["D:\\업무\\a", "d:\\업무\\A\\"], "x"), Err(Problem::TooFew), "the same folder twice");
        assert!(matches!(plan(&["D:\\업무\\a", "D:\\업무\\a\\b"], "x"), Err(Problem::Nested(..))));
        assert!(matches!(plan(&["D:\\업무\\a", "D:\\업무\\b"], ""), Err(Problem::BadName(_))));
        assert!(matches!(plan(&["D:\\업무\\a", "D:\\업무\\b"], "..\\..\\Windows"), Err(Problem::BadName(_))), "no path in the name");
        assert!(matches!(plan(&["D:\\업무\\a", "D:\\업무\\b"], "a:b"), Err(Problem::BadName(_))));
        assert!(matches!(plan(&["D:\\업무\\a", "D:\\업무\\b"], "CON"), Err(Problem::BadName(_))));
        assert_eq!(plan(&["D:\\업무\\a", "D:\\업무\\b"], "줄\n바꿈").unwrap().name, "줄 바꿈", "whitespace is folded into one space");
        assert!(matches!(plan(&["D:\\업무\\a", "D:\\업무\\b"], &"가".repeat(NAME_MAX + 1)), Err(Problem::BadName(_))));
        assert_eq!(plan(&["D:\\업무\\a", "D:\\업무\\b"], "끝에 점..").unwrap().name, "끝에 점");
        let taken = s.plan_new(&dirs(&["D:\\업무\\a", "D:\\업무\\b"]), "x", "D:\\업무", |p| p == "D:\\업무\\링크 - x");
        assert_eq!(taken, Err(Problem::Exists("D:\\업무\\링크 - x".into())));
        // 고른 자리가 구성 폴더 안이면 막는다
        let inside = s.plan_new(&dirs(&["D:\\업무\\a", "E:\\b"]), "x", "D:\\업무\\a\\속", none);
        assert_eq!(inside, Err(Problem::PlaceInMember("D:\\업무\\a".into())));
    }

    /// 처음 이름을 그대로 두면 번호를 붙여 비켜 가고, 스스로 적은 이름이면 이미 있다고 알린다 (#168)
    #[test]
    fn only_the_first_name_gets_a_number() {
        let s = Spaces::default();
        let taken = |p: &str| ["D:\\업무\\링크 - 새 링크", "D:\\업무\\링크 - 새 링크 2", "D:\\업무\\링크 - 봄"].contains(&p);
        let plan = |name: &str| s.plan_named(&dirs(&["D:\\업무\\a", "D:\\업무\\b"]), name, "D:\\업무", taken);
        let made = plan(NEW_NAME).unwrap();
        assert_eq!((made.name.as_str(), made.folder.as_str()), ("새 링크 3", "D:\\업무\\링크 - 새 링크 3"));
        assert_eq!(plan("봄"), Err(Problem::Exists("D:\\업무\\링크 - 봄".into())));
        assert_eq!(plan("여름").unwrap().name, "여름");
        let full = s.plan_named(&dirs(&["D:\\업무\\a", "D:\\업무\\b"]), NEW_NAME, "D:\\업무", |_| true);
        assert!(matches!(full, Err(Problem::Exists(_))));
    }

    /// 폴더를 셋 이상 묶을 수 있다 (#168): 처음부터 셋, 뒤에 넷째부터 더하기, MAX_MEMBERS개까지. 넘으면 그 수를 말한다
    #[test]
    fn three_or_more_folders_can_share_one_link() {
        let mut s = Spaces::default();
        let i = made(&mut s, &["D:\\업무\\가나", "D:\\업무\\다라", "D:\\업무\\마바"], "셋");
        assert_eq!(s.get(i).unwrap().members.len(), 3);
        for m in ["D:\\업무\\가나", "D:\\업무\\다라", "D:\\업무\\마바"] {
            assert_eq!(s.of_member(m), vec![i], "{m}");
        }
        assert_eq!(s.add_member(i, "D:\\업무\\사아"), Ok(true));
        for n in 5..=MAX_MEMBERS {
            assert_eq!(s.add_member(i, &format!("D:\\업무\\폴더{n}")), Ok(true), "member {n}");
        }
        assert_eq!(s.get(i).unwrap().members.len(), MAX_MEMBERS);
        assert_eq!(s.add_member(i, "D:\\업무\\하나 더"), Err(Problem::TooMany));
        assert!(Problem::TooMany.text().contains(&MAX_MEMBERS.to_string()));
        assert_eq!(Spaces::parse(&s.serialize()), Some(s.clone()), "every member is kept in the file");
        // 처음 만들 때도 같은 한도
        let many: Vec<String> = (0..=MAX_MEMBERS).map(|n| format!("E:\\일\\{n}")).collect();
        assert_eq!(Spaces::default().plan_new(&many, "많음", "E:\\일", none), Err(Problem::TooMany));
        assert_eq!(Spaces::default().plan_new(&many[..MAX_MEMBERS], "많음", "E:\\일", none).unwrap().members.len(), MAX_MEMBERS);
    }

    /// 공간끼리 겹치지 않는다: 다른 공간의 공유 폴더를 구성 폴더로 쓰거나 그 안에 새 공유 폴더를 만들 수 없다
    #[test]
    fn spaces_do_not_overlap() {
        let mut s = Spaces::default();
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "첫째");
        let shared = "D:\\업무\\링크 - 첫째".to_string();
        let r = s.plan_new(&[shared.clone(), "D:\\업무\\c".into()], "둘째", "D:\\업무", none);
        assert!(matches!(r, Err(Problem::OtherSpace(_))), "a shared folder cannot be a member: {r:?}");
        let r = s.plan_new(&dirs(&["E:\\x", "F:\\y"]), "둘째", &shared, none);
        assert!(matches!(r, Err(Problem::OtherSpace(_))), "no shared folder inside another: {r:?}");
        // 같은 곳에 같은 이름으로 또 만들면 겹쳤다고 하지 않고 이름이 이미 있다고 한다 (만들기 판의 처음 이름은 그때 뒤에 번호를 붙인다)
        let again = s.plan_new(&dirs(&["D:\\업무\\c", "D:\\업무\\d"]), "첫째", "D:\\업무", none);
        assert_eq!(again, Err(Problem::Exists(shared.clone())));
        // 다른 공간의 구성 폴더를 또 묶는 것은 된다 (한 폴더가 여러 공간에 든다)
        let ok = s.plan_new(&dirs(&["D:\\업무\\a", "D:\\업무\\c"]), "둘째", "D:\\업무", none).unwrap();
        s.add(ok, None);
        assert_eq!(s.of_member("d:\\업무\\A"), vec![0, 1]);
        assert_eq!(s.of_member("D:\\업무\\c"), vec![1]);
        assert_eq!(s.of_folder("d:\\업무\\링크 - 첫째\\"), Some(0));
        assert_eq!(s.add_member(0, &shared), Err(Problem::PlaceInMember(shared.clone())));
        assert!(matches!(s.add_member(0, "D:\\업무\\링크 - 둘째"), Err(Problem::OtherSpace(_))));
        assert!(matches!(s.add_member(0, "D:\\업무\\a\\아래"), Err(Problem::Nested(..))));
        assert_eq!(s.add_member(0, "D:\\업무\\A"), Err(Problem::AlreadyMember));
        assert_eq!(s.add_member(0, "D:\\업무\\c"), Ok(true));
        assert!(s.remove_member(0, "d:\\업무\\C\\"));
        assert!(!s.remove_member(0, "D:\\업무\\c"));
        // 더하기 전에 미리 보기: add_member와 같은 판단, 기록은 그대로
        assert_eq!(s.can_add(0, "D:\\업무\\A\\"), Err(Problem::AlreadyMember));
        assert!(matches!(s.can_add(0, "D:\\업무\\링크 - 둘째"), Err(Problem::OtherSpace(_))));
        assert_eq!(s.can_add(0, "E:\\먼 곳"), Ok(()));
        assert_eq!(s.can_add(99, "E:\\먼 곳"), Ok(()), "a missing space has nothing to refuse");
        assert_eq!(s.of_member("E:\\먼 곳"), Vec::<usize>::new());
    }

    /// 표시해 두기: 먼 폴더끼리도 모아서 묶는다. 같은 폴더는 한 번, 위아래·공유 폴더는 막는다
    #[test]
    fn marks_gather_far_apart_folders() {
        let mut s = Spaces::default();
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "첫째");
        let mut marks = Marks::default();
        assert_eq!(marks.mark("D:\\업무\\거래처\\가나", &s), Ok(true));
        assert_eq!(marks.mark("d:\\업무\\거래처\\가나\\", &s), Ok(false), "the same folder once");
        assert_eq!(marks.mark("E:\\캠페인\\봄", &s), Ok(true), "another drive is fine");
        assert!(matches!(marks.mark("D:\\업무\\거래처", &s), Err(Problem::Nested(..))), "above a marked folder");
        assert!(matches!(marks.mark("E:\\캠페인\\봄\\사진", &s), Err(Problem::Nested(..))), "inside a marked folder");
        assert!(matches!(marks.mark("D:\\업무\\링크 - 첫째", &s), Err(Problem::OtherSpace(_))), "a shared folder");
        assert_eq!(marks.mark("", &s), Ok(false));
        assert_eq!(marks.len(), 2);
        assert!(marks.contains("e:\\캠페인\\봄"));
        // 표시한 것에 지금 폴더를 더해 묶는다
        let members = marks.with(&dirs(&["F:\\팀\\자료", "d:\\업무\\거래처\\가나"]));
        assert_eq!(members, dirs(&["D:\\업무\\거래처\\가나", "E:\\캠페인\\봄", "F:\\팀\\자료"]));
        assert_eq!(s.plan_new(&members, "x", "G:\\함께", none).unwrap().members, members);
        assert!(marks.unmark("E:\\캠페인\\봄\\"));
        assert!(!marks.unmark("E:\\캠페인\\봄"));
        marks.clear();
        assert!(marks.is_empty());
        // 사카두가 폴더를 옮기거나 이름을 바꾸면 표시도 따라간다 (안에 든 것도). 겹치면 하나만
        let mut m = Marks::default();
        m.mark("D:\\업무\\거래처\\가나", &s).unwrap();
        m.mark("D:\\업무\\캠페인", &s).unwrap();
        assert!(m.moved("d:\\업무\\거래처\\", "D:\\업무\\협력사"));
        assert_eq!(m.list(), dirs(&["D:\\업무\\협력사\\가나", "D:\\업무\\캠페인"]));
        assert!(m.moved("D:\\업무\\캠페인", "E:\\캠페인 자료"));
        assert_eq!(m.list(), dirs(&["D:\\업무\\협력사\\가나", "E:\\캠페인 자료"]));
        assert!(!m.moved("D:\\다른 곳", "D:\\또 다른 곳"));
        assert!(m.moved("E:\\캠페인 자료", "D:\\업무\\협력사\\가나"));
        assert_eq!(m.list(), dirs(&["D:\\업무\\협력사\\가나"]), "two marks that become one");
        // 너무 많이는 표시하지 않는다
        for i in 0..MAX_MEMBERS {
            assert_eq!(marks.mark(&format!("D:\\많이\\{i}"), &s), Ok(true));
        }
        assert_eq!(marks.mark("D:\\많이\\더", &s), Err(Problem::TooMany));
    }

    /// 저장하고 다시 읽으면 같다. 파일 번호·'='·빈칸이 든 경로도 그대로다
    #[test]
    fn the_file_round_trips() {
        let mut s = Spaces::default();
        made(&mut s, &["D:\\a=b\\봄 캠페인", "D:\\a=b\\거래처"], "봄=1");
        let plan = s.plan_new(&dirs(&["\\\\nas\\팀\\x\\가", "\\\\nas\\팀\\x\\나"]), "팀", "\\\\nas\\팀\\x", none).unwrap();
        s.add(plan, None);
        let text = s.serialize();
        assert!(text.contains("id=00000007:000000000000002a\n"), "{text}");
        assert_eq!(Spaces::parse(&text), Some(s));
        assert_eq!(Spaces::parse("다른 형식\nspace=x"), None);
        assert_eq!(Spaces::parse(&format!("\u{feff}{HEADER}\n")), Some(Spaces::default()));
    }

    /// 손으로 고친 파일: 공유 폴더 없는 공간, 제어 문자가 든 값, 겹치는 공간·구성 폴더, 깨진 번호는 버린다
    #[test]
    fn a_hand_edited_file_is_checked_again() {
        let text = format!(
            "{HEADER}\nspace=폴더 없음\nmember=D:\\x\nspace=좋음\nfolder=D:\\업무\\링크 - 좋음\nid=zz:1\nmember=D:\\업무\\a\nmember=D:\\업무\\a\\아래\nmember=D:\\업무\\링크 - 좋음\\속\nmember=D:\\업무\\b\x07\nmember=D:\\업무\\b\nspace=겹침\nfolder=D:\\업무\\링크 - 좋음\\안\nmember=E:\\q\nspace=구성 폴더 자리\nfolder=D:\\업무\\a\nmember=F:\\q\n"
        );
        let s = Spaces::parse(&text).unwrap();
        assert_eq!(s.list().len(), 1, "{s:?}");
        let good = &s.list()[0];
        assert_eq!(good.folder_id, None);
        assert_eq!(good.members, dirs(&["D:\\업무\\a", "D:\\업무\\b"]));
    }

    /// 사카두 안에서 옮기거나 이름을 바꾸면 공유 폴더와 구성 폴더가 따라간다. 이름만 비슷한 형제는 그대로다
    #[test]
    fn moves_inside_sakadu_are_followed() {
        let mut s = Spaces::default();
        made(&mut s, &["D:\\업무\\캠페인\\봄", "D:\\업무\\거래처\\가나"], "봄");
        assert!(s.moved("D:\\업무\\거래처", "D:\\업무\\협력사"));
        assert_eq!(s.list()[0].members, dirs(&["D:\\업무\\캠페인\\봄", "D:\\업무\\협력사\\가나"]));
        assert!(s.moved("d:\\업무\\링크 - 봄", "D:\\업무\\봄 자료"));
        assert_eq!(s.list()[0].folder, "D:\\업무\\봄 자료");
        assert!(!s.moved("D:\\업무\\캠페", "D:\\업무\\x"), "a sibling with a longer name is not the same folder");
        assert!(s.moved("D:\\업무", "E:\\옛 업무"));
        assert_eq!(s.list()[0].folder, "E:\\옛 업무\\봄 자료");
    }

    /// 공유를 끝내도 기록만 빠진다. 되돌리면 그 자리에 다시 들어간다
    #[test]
    fn ending_a_space_can_be_undone() {
        let mut s = Spaces::default();
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "첫째");
        made(&mut s, &["E:\\업무\\a", "E:\\업무\\b"], "둘째");
        let gone = s.remove(0).unwrap();
        assert_eq!(gone.name, "첫째");
        assert!(s.of_member("D:\\업무\\a").is_empty());
        assert!(s.restore(0, gone.clone()));
        assert_eq!(s.list()[0].name, "첫째");
        // 그사이 같은 자리에 다른 공간이 생겼으면 되돌리지 않는다
        let gone = s.remove(0).unwrap();
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "첫째");
        assert!(!s.restore(0, gone));
        assert_eq!(s.rename(0, "새 이름"), Ok(true));
        assert_eq!(s.rename(0, "새 이름"), Ok(false));
        assert!(matches!(s.rename(0, " "), Err(Problem::BadName(_))));
    }

    /// 밖에서 옮긴 공유 폴더를 찾았을 때: 겹치지 않는 자리면 따라간다
    #[test]
    fn a_found_folder_is_followed_unless_it_clashes() {
        let mut s = Spaces::default();
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "첫째");
        made(&mut s, &["E:\\업무\\a", "E:\\업무\\b"], "둘째");
        assert!(s.relocate(0, "D:\\보관\\링크 - 첫째"));
        assert!(!s.relocate(0, "E:\\업무\\a\\속"), "inside another space's member");
        assert!(!s.relocate(0, "D:\\업무\\a\\속"), "inside its own member");
        // 구역이 따를지: 겹치면 None (기록은 그대로), 이미 그 자리면 Some(false), 새 자리면 Some(true)
        assert_eq!(s.follow_move(0, "E:\\업무\\a\\속"), None);
        assert_eq!(s.follow_move(0, "D:\\업무\\b\\링크 - 첫째"), None);
        assert_eq!(s.list()[0].folder, "D:\\보관\\링크 - 첫째");
        assert_eq!(s.follow_move(0, "D:\\보관\\링크 - 첫째"), Some(false));
        assert_eq!(s.follow_move(0, "D:\\다른 곳\\링크 - 첫째"), Some(true));
        assert_eq!(s.follow_move(9, "D:\\또\\링크 - 첫째"), None);
        // 사카두 안에서 옮겨 겹치게 된 것은 기록은 따라가되 겹친다고 알린다 (구역을 열지 않게)
        assert!(!s.clashes(0) && !s.clashes(1));
        assert!(s.moved("D:\\다른 곳\\링크 - 첫째", "D:\\업무\\a\\링크 - 첫째"));
        assert!(s.clashes(0), "inside its own member");
        assert!(!s.clashes(1));
        assert!(s.moved("D:\\업무\\a\\링크 - 첫째", "E:\\업무\\b\\링크 - 첫째"));
        assert!(s.clashes(0), "inside another space's member");
        assert!(s.moved("E:\\업무\\b\\링크 - 첫째", "D:\\보관\\링크 - 첫째"));
        assert!(!s.clashes(0));
        assert!(!s.clashes(9));
        assert!(s.set_folder_id(0, Some((1, 2))));
        assert!(!s.set_folder_id(0, Some((1, 2))));
    }

    /// 다른 서버의 공유 폴더는 저절로 읽지 않는다 (같은 서버·이 PC의 드라이브는 읽는다)
    #[test]
    fn other_servers_are_not_read_by_themselves() {
        assert!(auto_read("D:\\업무\\a", "D:\\업무\\링크 - x"));
        assert!(auto_read("D:\\업무\\a", "Z:\\팀\\링크 - x"), "a drive the user mapped");
        assert!(auto_read("\\\\NAS\\팀\\a", "\\\\nas\\다른 공유\\링크 - x"), "same server");
        assert!(!auto_read("D:\\업무\\a", "\\\\nas\\팀\\링크 - x"));
        assert!(!auto_read("\\\\nas\\팀\\a", "\\\\evil\\팀\\링크 - x"));
        assert!(!auto_read("\\\\nas\\팀\\a", "\\\\\\x"), "no server name");
    }

    /// 저장하면 바로 앞의 기록이 남는다. 같은 것을 다시 저장하면 앞 기록을 덮지 않는다
    #[test]
    fn saving_keeps_the_previous_record() {
        let dir = std::env::temp_dir().join(format!("sakadu-spaces-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (path, prev) = (dir.join("spaces.txt"), dir.join("spaces.prev.txt"));
        let mut s = Spaces::default();
        made(&mut s, &["D:\\업무\\a", "D:\\업무\\b"], "첫째");
        s.save_at(&path, &prev).unwrap();
        assert_eq!(Spaces::read_at(&prev), None, "nothing before the first save");
        let first = s.clone();
        made(&mut s, &["E:\\업무\\a", "E:\\업무\\b"], "둘째");
        s.save_at(&path, &prev).unwrap();
        s.save_at(&path, &prev).unwrap();
        assert_eq!(Spaces::read_at(&path), Some(s));
        assert_eq!(Spaces::read_at(&prev), Some(first));
        // 읽지 못하는 파일 자리에 쓸 때는 앞 기록을 그것으로 덮지 않는다
        std::fs::write(&path, "깨진 파일").unwrap();
        Spaces::default().save_at(&path, &prev).unwrap();
        assert_eq!(Spaces::read_at(&prev).map(|p| p.list().len()), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 범위(#168)는 따로 적고 읽을 때 제 Link에 붙는다. 연결을 끝내도 남아 있다가 되돌리면 다시 붙고, 같은 자리의 새 Link에는 붙지 않는다
    #[test]
    fn scopes_are_kept_apart_and_come_back_with_their_link() {
        let mut s = Spaces::default();
        let i = made(&mut s, &["D:\\업무\\가나", "D:\\업무\\봄", "D:\\업무\\여름"], "봄");
        assert_eq!(s.scopes_text(), None, "범위가 없으면 적을 것도 없다");
        s.edit(i, |s| s.add_scope("가나·봄", Some((7, 50)), &[0, 1])).unwrap();
        assert!(!s.serialize().contains("scope"), "spaces.txt의 꼴은 그대로");
        assert!(s.reads_back());
        let read = |text: &str, scopes: &Option<String>| {
            let mut r = Spaces::parse(text).unwrap();
            r.attach(link_scopes::parse(scopes.as_deref().unwrap()).unwrap());
            r
        };
        let (text, scopes) = (s.serialize(), s.scopes_text());
        assert_eq!(read(&text, &scopes), s);
        assert_eq!(s.part_at("d:\\업무\\링크 - 봄\\가나·봄"), Some((0, Some(0))));
        assert_eq!(s.part_at("D:\\업무\\링크 - 봄"), Some((0, None)));
        assert_eq!(s.part_at("D:\\업무\\링크 - 봄\\보통 폴더"), None);
        // 밖에서 옮긴 Link: 경로가 달라도 파일 번호로 붙는다
        assert_eq!(read(&text.replace("folder=D:\\업무\\링크 - 봄", "folder=D:\\업무\\옮긴 곳"), &scopes).list[0].scopes.len(), 1);
        // 끝냈다가 되돌리기, 전 기록으로 되돌리기
        let gone = s.remove(0).unwrap();
        assert_eq!(s.scopes_text(), scopes, "끝낸 묶음의 범위도 남는다");
        assert_eq!(read(&text, &s.scopes_text()).list[0].scopes.len(), 1);
        assert!(s.restore(0, gone));
        assert_eq!((s.scopes_text(), s.kept.len()), (scopes, 0));
        // 같은 자리에 새로 만든 Link(번호가 다르다)에는 붙지 않는다
        s.remove(0);
        let plan = s.plan_new(&dirs(&["D:\\업무\\가나", "D:\\업무\\봄"]), "봄", "D:\\업무", none).unwrap();
        s.add(plan, Some((7, 99)));
        assert_eq!(read(&s.serialize(), &s.scopes_text()).list[0].scopes, []);
    }

    /// 범위를 쓴 적이 없으면 파일을 만들지 않고, 쓰던 범위가 없어지면 빈 기록으로 바꾼다
    #[test]
    fn the_scope_file_appears_only_when_needed() {
        let dir = std::env::temp_dir().join(format!("sakadu-scopes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("link-scopes.txt");
        let mut s = Spaces::default();
        let i = made(&mut s, &["D:\\업무\\가나", "D:\\업무\\봄", "D:\\업무\\여름"], "봄");
        s.save_scopes_at(&path).unwrap();
        assert!(!path.exists());
        s.edit(i, |s| s.add_scope("가나", None, &[0])).unwrap();
        s.save_scopes_at(&path).unwrap();
        assert_eq!(util::read_config(&path), s.scopes_text());
        s.edit(i, |s| {
            s.scopes.clear();
            Some(())
        });
        s.save_scopes_at(&path).unwrap();
        assert_eq!(util::read_config(&path).as_deref(), Some("sakadu-link-scopes 1\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
