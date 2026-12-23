//! 범위 있는 Link (#168): Link 폴더의 파일을 묶인 폴더 가운데 몇 곳에서만 보이게 한다.
//! 설정 폴더의 link-scopes.txt 에 Link마다 "link=Link 폴더", "linkid=파일 번호" 줄과 그 아래 범위마다
//! "scope=범위 폴더 이름", "id=파일 번호", "member=함께 볼 폴더" 줄로 적는다.
//!
//! 고른 방식과 그 까닭:
//! - Link 폴더 바로 아래의 파일은 묶인 폴더 모두가 본다. 좁힌 파일은 사카두가 만든 범위 폴더(Link 폴더 바로 아래의 진짜 폴더,
//!   예: "가나·봄") 안에 있다. 파일은 늘 한 곳에 있어, 기록이 없어져도 보통 하위 폴더로 모두에게 보일 뿐이다
//! - spaces.txt에 적지 않는다: 예전 판이 저장할 때 모르는 줄을 지운다
//! - 범위 폴더는 이름만 적는다 (경로가 아니다): 기록을 고쳐도 Link 폴더 밖이나 다른 서버를 가리킬 수 없다
//! - 실제로 보이는 곳 = 적어 둔 폴더 가운데 지금 그 Link에 묶인 폴더. 뺐다가 다시 묶으면 원래대로 돌아간다
//! - 지금 없는 Link의 범위도 지우지 않고 남겨 둔다 (Kept): Link를 되돌리거나 전 기록으로 돌아가면 다시 붙는다

use crate::hangul;
use crate::spaces::{FolderId, MAX_MEMBERS, MAX_SPACES, Space, id_text, parse_id, same_dir};
use crate::tops::dir_key;
use crate::util;

pub const HEADER: &str = "sakadu-link-scopes 1";
pub const FILE: &str = "link-scopes.txt";
/// 한 Link의 범위 폴더 수 (구역 하나를 읽을 때 이만큼의 폴더를 더 읽을 수 있다)
pub const MAX_SCOPES: usize = 64;
/// 자동으로 짓는 범위 폴더 이름의 최대 글자 수
const NAME_MAX: usize = 60;

/// 범위 하나: Link 폴더 바로 아래의 폴더와 그 안의 파일을 함께 볼 폴더들
#[derive(Debug, Clone, PartialEq)]
pub struct Scope {
    /// 범위 폴더의 이름 (Link 폴더 바로 아래)
    pub name: String,
    pub id: FolderId,
    /// 함께 볼 폴더 (정규화한 경로). 지금 그 Link에 묶이지 않은 폴더도 남아 있을 수 있다
    pub members: Vec<String>,
}

/// link-scopes.txt의 한 Link 몫
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub folder: String,
    pub id: FolderId,
    pub scopes: Vec<Scope>,
}

impl Kept {
    /// 이 몫이 그 Link의 것인지: 파일 번호를 둘 다 알면 번호로 (옮겨도 따라가고, 같은 자리에 새로 만든 폴더와 갈린다), 모르면 자리로
    pub fn is_for(&self, s: &Space) -> bool {
        match (self.id, s.folder_id) {
            (Some(a), Some(b)) => a == b,
            _ => same_dir(&self.folder, &s.folder),
        }
    }
}

/// 기록할 수 있는 범위 폴더 이름인지. 경로 구분자·"."·".."이 들면 Link 폴더 밖을 가리킬 수 있어 받지 않는다
pub fn name_ok(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\']) && !name.chars().any(char::is_control) && util::file_name(&util::join("x", name)) == name
}

fn same_name(a: &str, b: &str) -> bool {
    crate::pane::top_key(a) == crate::pane::top_key(b)
}

pub fn serialize(list: &[Kept]) -> String {
    let mut out = format!("{HEADER}\n");
    for k in list.iter().filter(|k| !k.scopes.is_empty()) {
        out.push_str(&format!("link={}\n", k.folder));
        if let Some(id) = k.id {
            out.push_str(&format!("linkid={}\n", id_text(id)));
        }
        for s in &k.scopes {
            out.push_str(&format!("scope={}\n", s.name));
            if let Some(id) = s.id {
                out.push_str(&format!("id={}\n", id_text(id)));
            }
            for m in &s.members {
                out.push_str(&format!("member={m}\n"));
            }
        }
    }
    out
}

/// 머리 줄이 다르면 None. 모르는 줄, 제어 문자가 든 값, 쓸 수 없는 이름, 함께 볼 폴더가 없는 범위는 건너뛴다
pub fn parse(text: &str) -> Option<Vec<Kept>> {
    let mut out: Vec<Kept> = Vec::new();
    // 받지 않은 범위에 딸린 줄이 앞의 범위에 붙지 않게
    let mut in_scope = false;
    for line in util::config_lines(text, HEADER)? {
        let Some((key, value)) = line.trim_end_matches('\r').split_once('=') else { continue };
        if key == "link" {
            in_scope = false;
        }
        let ok = !value.trim().is_empty() && !value.chars().any(|c| (c as u32) < 0x20);
        match key {
            // 읽을 수 없는 Link의 줄도 앞의 Link에 붙지 않게 빈 몫으로 둔다 (끝에 버린다)
            "link" => out.push(Kept { folder: if ok { util::normalize(value) } else { String::new() }, id: None, scopes: Vec::new() }),
            "scope" => {
                in_scope = false;
                if let Some(k) = out.last_mut()
                    && name_ok(value)
                    && k.scopes.len() < MAX_SCOPES
                    && !k.scopes.iter().any(|s| same_name(&s.name, value))
                {
                    k.scopes.push(Scope { name: value.to_string(), id: None, members: Vec::new() });
                    in_scope = true;
                }
            }
            "linkid" => {
                if let Some(k) = out.last_mut() {
                    k.id = parse_id(value);
                }
            }
            "id" if in_scope => {
                if let Some(s) = out.last_mut().and_then(|k| k.scopes.last_mut()) {
                    s.id = parse_id(value);
                }
            }
            "member" if in_scope && ok => {
                if let Some(s) = out.last_mut().and_then(|k| k.scopes.last_mut())
                    && s.members.len() < MAX_MEMBERS
                    && !s.members.iter().any(|m| same_dir(m, value))
                {
                    s.members.push(util::normalize(value));
                }
            }
            _ => {}
        }
    }
    for k in &mut out {
        k.scopes.retain(|s| !s.members.is_empty());
    }
    out.retain(|k| !k.folder.is_empty() && !k.scopes.is_empty());
    out.truncate(2 * MAX_SPACES);
    Some(out)
}

/// 폴더들을 짧게 부르는 이름: 폴더 이름. 같은 이름이 둘이면 갈리는 위 폴더를 괄호로 붙인다 ("봄 (2026)")
pub fn labels(dirs: &[String]) -> Vec<String> {
    let name = |d: &str| util::file_name(d).to_string();
    dirs.iter()
        .enumerate()
        .map(|(i, d)| {
            let twins: Vec<&String> = dirs.iter().enumerate().filter(|(k, o)| *k != i && same_name(util::file_name(o), util::file_name(d))).map(|(_, o)| o).collect();
            if twins.is_empty() {
                return name(d);
            }
            let up = |p: &str, n: usize| (0..n).try_fold(p.to_string(), |p, _| util::parent(&p));
            // 다른 폴더들과 처음 갈리는 위 폴더
            for n in 1..=util::segments(d).len() {
                let Some(at) = up(d, n) else { break };
                if twins.iter().all(|t| up(t, n).is_none_or(|o| !same_name(util::file_name(&o), util::file_name(&at)))) {
                    return format!("{} ({})", name(d), util::file_name(&at));
                }
            }
            format!("{} ({})", name(d), util::parent(d).unwrap_or_default())
        })
        .collect()
}

/// 범위 폴더 이름을 짓는다: 함께 볼 폴더의 이름을 '·'로 잇는다 ("가나·봄"). 길면 뒤를 "외 n"으로 줄인다.
/// taken(그 이름이 이미 있는지)이면 뒤에 번호를 붙인다: 사용자가 만든 같은 이름의 폴더를 범위 폴더로 삼지 않는다
pub fn folder_name(names: &[String], taken: impl Fn(&str) -> bool) -> String {
    let clean: Vec<String> = names.iter().map(|n| n.chars().filter(|&c| !util::bad_name_char(c)).collect::<String>().trim().trim_end_matches('.').to_string()).filter(|n| !n.is_empty()).collect();
    let mut base = clean.join("·");
    let mut shown = clean.len();
    while base.chars().count() > NAME_MAX && shown > 1 {
        shown -= 1;
        base = format!("{} 외 {}", clean[..shown].join("·"), clean.len() - shown);
    }
    let mut base: String = base.chars().take(NAME_MAX).collect::<String>().trim_end_matches([' ', '.']).to_string();
    if base.is_empty() || util::name_problem(&base).is_some() || !name_ok(&base) {
        base = "일부만".to_string();
    }
    if !taken(&base) {
        return base;
    }
    (2..).map(|n| format!("{base} ({n})")).find(|n| !taken(n)).unwrap_or(base)
}

impl Space {
    /// 범위 k의 폴더 경로
    pub fn scope_path(&self, k: usize) -> Option<String> {
        self.scopes.get(k).map(|s| util::join(&self.folder, &s.name))
    }

    /// dir이 이 Link의 범위 폴더면 그 번호
    pub fn scope_at(&self, dir: &str) -> Option<usize> {
        let parent = util::parent(dir)?;
        if !same_dir(&parent, &self.folder) {
            return None;
        }
        self.scopes.iter().position(|s| same_name(&s.name, util::file_name(dir)))
    }

    /// 그 자리(None = Link 폴더 바로 아래, Some = 범위 k)의 파일이 실제로 보이는 폴더: 지금 묶인 폴더(members)의 번호, 작은 것부터
    pub fn seen_by(&self, scope: Option<usize>) -> Vec<usize> {
        let Some(k) = scope else { return (0..self.members.len()).collect() };
        let Some(s) = self.scopes.get(k) else { return Vec::new() };
        let keys: Vec<String> = s.members.iter().map(|m| dir_key(m)).collect();
        (0..self.members.len()).filter(|&i| keys.contains(&dir_key(&self.members[i]))).collect()
    }

    /// dir(묶인 폴더)의 번호
    pub fn member_at(&self, dir: &str) -> Option<usize> {
        self.members.iter().position(|m| same_dir(m, dir))
    }

    /// 묶인 폴더 seen에게만 보이는 파일의 이름표, here(지금 폴더의 번호) 쪽에서 본 말: "봄과", "가나·봄과", "가나 외 2곳과", "여기만".
    /// 모두에게 보이면 None (이름표를 붙이지 않는다). here가 없으면(Link 폴더를 직접 열었을 때) 폴더를 모두 적는다: "가나·봄만"
    pub fn tag(&self, seen: &[usize], here: Option<usize>) -> Option<String> {
        if seen.len() == self.members.len() {
            return None;
        }
        let names = labels(&self.members);
        let others: Vec<&str> = seen.iter().filter(|&&i| Some(i) != here).filter_map(|&i| names.get(i)).map(String::as_str).collect();
        let list = match others.as_slice() {
            [] if seen.is_empty() => return Some("보이는 곳 없음".into()),
            [] => return Some("여기만".into()),
            [a] => a.to_string(),
            [a, b] => format!("{a}·{b}"),
            [a, rest @ ..] => format!("{a} 외 {}곳", rest.len()),
        };
        let end = if here.is_some() { hangul::and_after(&list) } else { "만" };
        Some(format!("{list}{end}"))
    }

    /// 함께 볼 폴더가 꼭 want(묶인 폴더의 번호들)인 범위. 지금 묶이지 않은 폴더가 더 적혀 있으면 고르지 않는다
    /// (그 폴더를 다시 묶으면 뜻하지 않게 보인다)
    pub fn scope_for(&self, want: &[usize]) -> Option<usize> {
        let mut want: Vec<String> = want.iter().filter_map(|&i| self.members.get(i)).map(|m| dir_key(m)).collect();
        want.sort();
        self.scopes.iter().position(|s| {
            let mut have: Vec<String> = s.members.iter().map(|m| dir_key(m)).collect();
            have.sort();
            have == want
        })
    }

    /// 어디에도 보이지 않는 범위들 (함께 볼 폴더가 모두 빠졌다)
    pub fn unseen(&self) -> Vec<usize> {
        (0..self.scopes.len()).filter(|&k| self.seen_by(Some(k)).is_empty()).collect()
    }

    /// 새 범위를 적는다 (폴더는 부르는 쪽이 먼저 만든다). 넣은 번호, 너무 많거나 쓸 수 없는 이름이면 None
    pub fn add_scope(&mut self, name: &str, id: FolderId, want: &[usize]) -> Option<usize> {
        let members: Vec<String> = want.iter().filter_map(|&i| self.members.get(i).cloned()).collect();
        if members.is_empty() || !name_ok(name) || self.scopes.len() >= MAX_SCOPES || self.scopes.iter().any(|s| same_name(&s.name, name)) {
            return None;
        }
        self.scopes.push(Scope { name: name.to_string(), id, members });
        Some(self.scopes.len() - 1)
    }

    /// 범위 폴더 was를 디스크에서 확인했다: 지금 이름 now와 파일 번호를 적는다 (밖에서 이름을 바꿨거나, 없어져 다시 만들었거나,
    /// 번호를 몰랐을 때). 바뀌었으면 true. now가 다른 범위의 이름이면 그대로 둔다
    pub fn scope_found(&mut self, was: &str, now: &str, id: FolderId) -> bool {
        let Some(k) = self.scopes.iter().position(|s| same_name(&s.name, was)) else { return false };
        if !name_ok(now) || self.scopes.iter().enumerate().any(|(i, s)| i != k && same_name(&s.name, now)) {
            return false;
        }
        let s = &mut self.scopes[k];
        let changed = s.name != now || s.id != id;
        (s.name, s.id) = (now.to_string(), id);
        changed
    }

    /// 범위 폴더들이 이동을 따라간다 (spaces.moved_with). link: 옮기기 전의 Link 폴더. 바뀌었으면 true.
    /// Link 폴더 밖으로 나간 범위 폴더의 기록은 그대로 둔다: 되돌리면 다시 맞고, 그동안은 그 이름의 폴더가 없어 쓰이지 않는다
    pub(crate) fn scopes_moved(&mut self, link: &str, update: &mut impl FnMut(&mut String) -> bool) -> bool {
        let mut changed = false;
        for k in 0..self.scopes.len() {
            let mut at = util::join(link, &self.scopes[k].name);
            if update(&mut at) && util::parent(&at).is_some_and(|p| same_dir(&p, &self.folder)) {
                let name = util::file_name(&at).to_string();
                if name != self.scopes[k].name && name_ok(&name) {
                    self.scopes[k].name = name;
                    changed = true;
                }
            }
        }
        changed | members_moved(&mut self.scopes, update)
    }
}

pub(crate) fn members_moved(scopes: &mut [Scope], update: &mut impl FnMut(&mut String) -> bool) -> bool {
    let mut changed = false;
    for s in scopes {
        for m in &mut s.members {
            changed |= update(m);
        }
        crate::spaces::keep_first_of_same(&mut s.members);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spaces::Spaces;

    fn root() -> &'static str {
        if cfg!(windows) { "D:\\" } else { "/d/" }
    }

    fn p(s: &str) -> String {
        format!("{}{}", root(), s.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    fn space(members: &[&str]) -> Space {
        Space { name: "봄".into(), folder: p("업무/Link - 봄"), folder_id: Some((7, 42)), members: members.iter().map(|m| p(m)).collect(), scopes: Vec::new() }
    }

    fn scope(name: &str, members: &[&str]) -> Scope {
        Scope { name: name.into(), id: Some((7, 50)), members: members.iter().map(|m| p(m)).collect() }
    }

    /// 실제로 보이는 곳은 적어 둔 폴더 가운데 지금 묶인 폴더뿐이다. 이름표는 지금 폴더에서 본 나머지, 모두면 없다
    #[test]
    fn a_scope_is_seen_only_by_its_linked_folders() {
        let mut s = space(&["가나", "봄", "여름"]);
        s.scopes = vec![scope("가나·봄", &["가나", "봄"]), scope("겨울", &["겨울"]), scope("가나", &["가나", "겨울"])];
        assert_eq!(s.seen_by(None), [0, 1, 2]);
        assert_eq!(s.tag(&s.seen_by(None), Some(0)), None);
        assert_eq!(s.seen_by(Some(0)), [0, 1]);
        assert_eq!(s.tag(&[0, 1], Some(0)).as_deref(), Some("봄과"));
        assert_eq!(s.tag(&[0, 1], Some(1)).as_deref(), Some("가나와"));
        assert_eq!(s.tag(&[0, 1], None).as_deref(), Some("가나·봄만"));
        assert_eq!(s.seen_by(Some(2)), [0]);
        assert_eq!(s.tag(&[0], Some(0)).as_deref(), Some("여기만"));
        assert_eq!(s.unseen(), [1], "묶이지 않은 폴더만 남은 범위");
        assert_eq!(s.tag(&[], None).as_deref(), Some("보이는 곳 없음"));
        // 여름을 빼면 가나·봄이 곧 모두다. 다시 묶으면 원래대로 좁다
        let all = s.members.clone();
        s.members.pop();
        assert_eq!(s.tag(&s.seen_by(Some(0)), Some(0)), None);
        s.members = all;
        s.members.push(p("겨울"));
        assert_eq!(s.tag(&s.seen_by(Some(2)), Some(0)).as_deref(), Some("겨울과"));
        assert_eq!(s.tag(&[0, 1, 2], Some(0)).as_deref(), Some("봄·여름과"));
        s.members.push(p("가을"));
        assert_eq!(s.tag(&[0, 1, 2, 3], Some(3)).as_deref(), Some("가나 외 2곳과"));
        assert_eq!(s.seen_by(Some(9)), Vec::<usize>::new(), "없는 범위");
    }

    /// 꼭 그 폴더들만 적힌 범위를 다시 쓴다. 지금 빠진 폴더가 더 적혀 있으면 쓰지 않는다
    #[test]
    fn a_scope_is_reused_only_when_it_names_exactly_those_folders() {
        let mut s = space(&["가나", "봄", "여름"]);
        s.scopes = vec![scope("가나·봄·겨울", &["가나", "봄", "겨울"]), scope("가나·봄", &["봄", "가나"])];
        assert_eq!(s.scope_for(&[0, 1]), Some(1), "차례는 가리지 않는다");
        assert_eq!(s.scope_for(&[0, 2]), None);
        assert_eq!(s.add_scope("가나·여름", None, &[0, 2]), Some(2));
        assert_eq!(s.scope_for(&[2, 0]), Some(2));
        assert_eq!(s.add_scope("가나·여름", None, &[1, 2]), None, "같은 이름");
        assert_eq!(s.add_scope("..", None, &[1, 2]), None);
        assert_eq!(s.add_scope("빈 것", None, &[]), None);
        assert!(!s.scope_found("가나·여름", "가나·여름", None), "바뀐 것이 없다");
        assert!(s.scope_found("가나·여름", "둘", Some((7, 51))));
        assert_eq!((s.scopes[2].name.as_str(), s.scopes[2].id), ("둘", Some((7, 51))));
        assert!(!s.scope_found("둘", "가나·봄", None), "다른 범위의 이름");
        assert!(!s.scope_found("없는 것", "x", None));
        assert_eq!(s.scope_at(&s.scope_path(2).unwrap()), Some(2));
        assert_eq!(s.scope_at(&util::join(&s.folder, "남의 폴더")), None);
        assert_eq!(s.scope_at(&util::join(&s.scope_path(2).unwrap(), "가나·봄")), None, "범위 폴더 안의 폴더");
    }

    /// 범위 폴더 이름은 폴더 이름을 이은 것이고, 이미 있는 이름은 피한다. 같은 이름의 폴더는 위 폴더로 가른다
    #[test]
    fn names_come_from_the_folders() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(folder_name(&n(&["가나", "봄"]), |_| false), "가나·봄");
        assert_eq!(folder_name(&n(&["가나", "봄"]), |x| x == "가나·봄" || x == "가나·봄 (2)"), "가나·봄 (3)");
        let long: String = "가".repeat(40);
        assert_eq!(folder_name(&n(&[&long, &long, "봄"]), |_| false), format!("{long} 외 2"));
        assert_eq!(folder_name(&n(&[&"가".repeat(100)]), |_| false).chars().count(), 60);
        assert_eq!(folder_name(&n(&["D:\\", "봄."]), |_| false), "D·봄");
        assert_eq!(folder_name(&n(&["CON"]), |_| false), "일부만");
        assert_eq!(folder_name(&[], |_| false), "일부만");
        let dirs: Vec<String> = ["2025/봄", "2026/봄", "가나"].iter().map(|d| p(d)).collect();
        assert_eq!(labels(&dirs), ["봄 (2025)", "봄 (2026)", "가나"]);
        let deep: Vec<String> = ["2025/행사/봄", "2026/행사/봄"].iter().map(|d| p(d)).collect();
        assert_eq!(labels(&deep), ["봄 (2025)", "봄 (2026)"]);
        for bad in ["", ".", "..", "a/b", "a\\b", "a\u{1}b"] {
            assert!(!name_ok(bad), "{bad:?}");
        }
        assert!(name_ok("가나·봄 (2)"));
    }

    /// 적은 대로 다시 읽는다. 손으로 고친 이름이 Link 폴더 밖을 가리킬 수 없고, 버린 범위의 줄이 앞 범위에 붙지 않는다
    #[test]
    fn records_round_trip_and_bad_lines_are_dropped() {
        let list = vec![Kept { folder: p("업무/Link - 봄"), id: Some((7, 42)), scopes: vec![scope("가나·봄", &["가나", "봄"]), Scope { id: None, ..scope("가나", &["가나"]) }] }];
        assert_eq!(parse(&serialize(&list)), Some(list.clone()));
        assert_eq!(parse(&serialize(&list).replace('\n', "\r\n")), Some(list));
        assert_eq!(parse("sakadu-spaces 1\n"), None);
        let (link, a, b) = (p("L"), p("a"), p("b"));
        let text = format!("{HEADER}\nscope=앞에 Link 없음\nmember={a}\nlink={link}\nscope=좋은\nmember={a}\nmember={a}\nscope=..\\..\\밖\nid=00000001:1\nmember={b}\nscope=좋은\nmember={b}\nscope=빈 범위\n이상한 줄\nlink=\nscope=버림\nmember={b}\nlink={b}\n");
        assert_eq!(parse(&text), Some(vec![Kept { folder: link, id: None, scopes: vec![Scope { name: "좋은".into(), id: None, members: vec![a] }] }]));
    }

    /// 묶인 폴더·Link 폴더·범위 폴더를 옮기거나 이름을 바꾸면 따라간다. 밖으로 나간 범위 폴더의 기록은 남는다
    #[test]
    fn scopes_follow_moves() {
        let mut spaces = Spaces::default();
        let plan = spaces.plan_new(&[p("업무/가나"), p("업무/봄"), p("업무/여름")], "봄", None, &[], |_| false).unwrap();
        let i = spaces.add(plan, Some((7, 42)));
        spaces.edit(i, |s| s.add_scope("가나·봄", Some((7, 50)), &[0, 1]));
        assert!(spaces.moved(&p("업무/봄"), &p("업무/봄 행사")));
        assert_eq!(spaces.list()[i].scopes[0].members, [p("업무/가나"), p("업무/봄 행사")]);
        assert!(spaces.moved(&p("업무/Link - 봄/가나·봄"), &p("업무/Link - 봄/둘만")));
        assert_eq!(spaces.list()[i].scopes[0].name, "둘만");
        assert!(!spaces.moved(&p("업무/Link - 봄/둘만"), &p("다른 곳/둘만")), "밖으로 나가도 기록은 그대로");
        assert_eq!(spaces.list()[i].scopes[0].name, "둘만");
        assert!(spaces.moved(&p("업무"), &p("일")));
        assert_eq!(spaces.list()[i].scope_path(0), Some(p("일/Link - 봄/둘만")));
        assert_eq!(spaces.list()[i].seen_by(Some(0)), [0, 1]);
    }
}
