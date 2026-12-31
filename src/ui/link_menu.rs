//! 우클릭 메뉴의 'Link' 하위 메뉴 줄 (#145). Windows와 맥 앱이 함께 쓴다: 어떤 줄을 어떤 차례로 둘지와 그 말.
//! 메뉴 번호, 밑줄 글자(Windows의 &), 실제 메뉴 만들기는 앱마다 한다

use super::glyph::{G_LINK, G_LINK_MANY};
use crate::spaces::{Marks, Problem, Space, Spaces, is_inside, same_dir};
use crate::util;

/// 'Link' 하위 메뉴의 줄 하나
#[derive(Debug, Clone, PartialEq)]
pub enum LinkLine {
    /// 고른 폴더(한 폴더 안의 폴더 둘 이상)로 바로 새 Link 만들기
    NewFromPicked,
    /// 대상 폴더를 연결할 폴더로 표시
    Mark,
    /// 대상 폴더가 모두 표시돼 있다: 표시 풀기
    Unmark,
    /// 표시한 폴더 n개와 (대상이 모두 표시돼 있으면 표시한 폴더만으로) 새 Link 만들기
    FromMarks { n: usize, all_marked: bool },
    /// 구분선 (있는 Link 줄 앞)
    Sep,
    /// 있는 Link k(Spaces의 차례)에 더하기. joined면 대상이 모두 이미 묶여 있다(체크), can이 아니면 더할 수 없다(흐리게)
    Add { k: usize, name: String, joined: bool, can: bool },
}

impl LinkLine {
    /// 메뉴에 보일 말 (밑줄 글자 없이)
    pub fn label(&self) -> String {
        match self {
            LinkLine::NewFromPicked => "고른 폴더 연결하기".into(),
            LinkLine::Mark => "연결할 폴더로 표시".into(),
            LinkLine::Unmark => "연결할 폴더 표시 풀기".into(),
            LinkLine::FromMarks { n, all_marked: true } => format!("표시한 폴더 {n}개 연결하기"),
            LinkLine::FromMarks { n, all_marked: false } => format!("표시한 폴더 {n}개와 연결하기"),
            LinkLine::Sep => String::new(),
            LinkLine::Add { name, .. } => format!("‘{name}’에 더하기"),
        }
    }
}

/// 'Link' 하위 메뉴의 줄. targets: 메뉴의 대상 폴더 (고른 폴더들, 고른 것이 없으면 그 칸의 폴더. 비었으면 줄이 없다),
/// siblings: 고른 폴더들로 바로 만들 수 있다 (한 폴더 안의 폴더 둘 이상), max: 있는 Link 줄을 이만큼까지.
/// 줄: [고른 폴더로 만들기] · 표시(또는 표시 풀기) · [표시한 폴더와 이어 만들기] | 있는 Link마다 '이름'에 더하기
/// (이미 다 묶였으면 체크, 더할 수 없으면 흐리게)
pub fn lines(targets: &[String], siblings: bool, marks: &Marks, spaces: &Spaces, max: usize) -> Vec<LinkLine> {
    let mut out = Vec::new();
    if targets.is_empty() {
        return out;
    }
    if siblings {
        out.push(LinkLine::NewFromPicked);
    }
    let all_marked = targets.iter().all(|t| marks.contains(t));
    out.push(if all_marked { LinkLine::Unmark } else { LinkLine::Mark });
    if !marks.is_empty() && marks.with(targets).len() >= 2 {
        out.push(LinkLine::FromMarks { n: marks.len(), all_marked });
    }
    if !spaces.is_empty() {
        out.push(LinkLine::Sep);
    }
    for (k, sp) in spaces.list().iter().enumerate().take(max) {
        let joined = targets.iter().all(|t| sp.members.iter().any(|m| same_dir(m, t)));
        let can = targets.iter().all(|t| matches!(spaces.can_add(k, t), Ok(()) | Err(Problem::AlreadyMember)));
        out.push(LinkLine::Add { k, name: sp.name.clone(), joined, can: joined || can });
    }
    out
}

/// 대상 폴더를 표시한 뒤의 알림. n은 표시한 폴더 수
pub fn marked_note(n: usize) -> String {
    format!("연결할 폴더로 표시했어요 ({n}개)")
}

/// 표시를 푼 뒤의 알림. n은 남은 표시 수
pub fn unmarked_note(n: usize) -> String {
    if n == 0 { "연결할 폴더 표시를 풀었어요".to_string() } else { format!("연결할 폴더 표시를 풀었어요 · 남은 표시 {n}개") }
}

/// 대상 폴더를 모두 표시한다 (하나라도 안 되면 하나도 하지 않고 그 까닭). 표시한 뒤의 알림을 돌려준다
pub fn mark_all(marks: &mut Marks, targets: &[String], spaces: &Spaces) -> Result<String, Problem> {
    let mut next = marks.clone();
    for t in targets {
        next.mark(t, spaces)?;
    }
    *marks = next;
    Ok(marked_note(marks.len()))
}

/// 대상 폴더를 Link k에 더한다 (모두 되거나 하나도 안 된다). 더한 수. 이미 모두 묶여 있으면 0
pub fn add_all(spaces: &mut Spaces, k: usize, targets: &[String]) -> Result<usize, Problem> {
    let before = spaces.clone();
    let mut added = 0;
    for t in targets {
        match spaces.add_member(k, t) {
            Ok(true) => added += 1,
            Ok(false) | Err(Problem::AlreadyMember) => {}
            Err(problem) => {
                *spaces = before;
                return Err(problem);
            }
        }
    }
    Ok(added)
}

/// 더한 뒤의 알림 (Windows와 맥이 같은 말)
pub fn added_note(name: &str, added: usize) -> String {
    if added == 0 { format!("이미 ‘{name}’에 연결돼 있어요") } else { format!("‘{name}’에 연결했어요") }
}

/// 폴더를 더한 뒤 덧붙일 말 (#168): 좁혀 둔 파일이 있는 Link면, 새로 들어온 폴더에는 그 파일이 보이지 않는다고 알린다
pub fn joined_note(space: &Space) -> &'static str {
    let narrow = (0..space.scopes.len()).any(|k| space.seen_by(Some(k)).len() < space.members.len());
    if narrow { " · 몇 폴더에서만 보기로 한 파일은 여기에 보이지 않아요" } else { "" }
}

/// '함께 볼 폴더' 하위 메뉴의 줄 하나 (#168)
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeLine {
    /// 묶인 폴더 모두 (Link 폴더 바로 아래로)
    All { on: bool },
    /// 그 폴더들(묶인 폴더의 번호)에서만
    Only { label: String, seen: Vec<usize>, on: bool },
    /// 폴더를 하나씩 켜고 끄며 고르기
    Pick,
}

impl ScopeLine {
    /// 메뉴에 보일 말 (밑줄 글자 없이)
    pub fn label(&self) -> &str {
        match self {
            ScopeLine::All { .. } => "모두",
            ScopeLine::Only { label, .. } => label,
            ScopeLine::Pick => "여럿 고르기…",
        }
    }
}

/// '함께 볼 폴더' 하위 메뉴의 줄. here: 메뉴를 연 묶인 폴더의 번호 (Link 폴더를 직접 열었으면 None),
/// now: 고른 파일마다 지금 있는 자리 (None = 모두, Some = 범위 번호).
/// 묶인 폴더가 셋이면 모두 / B와만 / C와만, 넷부터 '여럿 고르기…'가 붙는다. 둘뿐이면 고를 것이 없어 줄이 없지만,
/// 고른 것 가운데 이미 좁힌 파일이 있으면 되돌릴 수 있게 둔다. 지금 자리가 위 줄에 없으면(여럿 고른 것) 그 줄을 체크해 더한다
pub fn scope_lines(space: &Space, here: Option<usize>, now: &[Option<usize>]) -> Vec<ScopeLine> {
    let n = space.members.len();
    let mut seen: Vec<Vec<usize>> = now.iter().map(|&k| space.seen_by(k)).collect();
    let narrowed = seen.iter().any(|s| s.len() < n);
    if now.is_empty() || (n < 3 && !narrowed) {
        return Vec::new();
    }
    seen.dedup();
    let current = if let [one] = seen.as_slice() { Some(one.clone()) } else { None };
    let names = crate::link_scopes::labels(&space.members);
    let mut out = vec![ScopeLine::All { on: current.as_ref().is_some_and(|s| s.len() == n) }];
    if let Some(h) = here.filter(|_| n >= 3) {
        for m in (0..n).filter(|&m| m != h) {
            let mut pair = vec![h, m];
            pair.sort();
            let on = current.as_ref() == Some(&pair);
            out.push(ScopeLine::Only { label: format!("{}{}만", names[m], crate::hangul::and_after(&names[m])), seen: pair, on });
        }
    }
    let shown = out.iter().any(|l| matches!(l, ScopeLine::All { on: true } | ScopeLine::Only { on: true, .. }));
    if let Some(now) = current.filter(|_| !shown) {
        let tag = space.tag(&now, here).unwrap_or_default();
        let label = if tag.ends_with('만') || now.is_empty() { tag } else { format!("{tag}만") };
        out.push(ScopeLine::Only { label, seen: now, on: true });
    }
    if n >= 4 || (n == 3 && here.is_none()) {
        out.push(ScopeLine::Pick);
    }
    out
}

/// 고른 것이 모두 한 Link의 파일이면 (Link 번호, 파일마다의 자리: None = 모두, Some = 범위 번호).
/// 범위 폴더 자체가 섞였으면 None (범위 폴더를 다른 범위 안으로 옮기지 않는다)
pub fn scope_places(spaces: &Spaces, paths: &[String]) -> Option<(usize, Vec<Option<usize>>)> {
    let mut link = None;
    let mut places = Vec::with_capacity(paths.len());
    // 고른 것은 보통 한두 폴더에 있다: 앞의 것과 같은 폴더면 다시 찾지 않는다
    let mut last: Option<(String, (usize, Option<usize>))> = None;
    for p in paths {
        let dir = util::parent(p)?;
        let at = match &last {
            Some((d, at)) if *d == dir => *at,
            _ => spaces.part_at(&dir)?,
        };
        if *link.get_or_insert(at.0) != at.0 || (at.1.is_none() && spaces.get(at.0)?.scope_at(p).is_some()) {
            return None;
        }
        places.push(at.1);
        last = Some((dir, at));
    }
    link.map(|i| (i, places))
}

/// 한 Link의 파일들(paths)을 그 Link 폴더 안의 보통 폴더 dest에 놓는지: 끌어 놓으면 복사가 아니라 옮긴다 (Link 밖으로 끌어낼 때만 복사가 기본이다).
/// Link 폴더 자체와 범위 폴더는 보통 폴더가 아니다 (함께 볼 폴더를 바꾸는 일이다)
pub fn into_link_folder(spaces: &Spaces, paths: &[String], dest: &str) -> bool {
    scope_places(spaces, paths).and_then(|(i, _)| spaces.get(i)).is_some_and(|s| is_inside(dest, &s.folder)) && spaces.part_at(dest).is_none()
}

/// Link의 그림: 폴더 둘을 이었으면 사슬, 셋 이상이면 세 점이 만나는 그림
pub fn link_glyph(folders: usize) -> u16 {
    if folders > 2 { G_LINK_MANY } else { G_LINK }
}

/// 함께 볼 폴더를 바꾼 뒤의 알림. n은 옮긴 항목 수
pub fn scoped_note(space: &Space, seen: &[usize], here: Option<usize>, n: usize) -> String {
    match space.tag(seen, here) {
        None => format!("{n}개를 연결된 폴더 모두에서 봐요"),
        Some(tag) if tag.ends_with('만') => format!("{n}개를 {}에서만 봐요", tag.trim_end_matches('만')),
        Some(tag) => format!("{n}개를 {tag}만 함께 봐요"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(lines: &[LinkLine]) -> Vec<String> {
        lines
            .iter()
            .map(|l| match l {
                LinkLine::Sep => "-".into(),
                LinkLine::Add { joined: true, .. } => format!("[v] {}", l.label()),
                LinkLine::Add { can: false, .. } => format!("(off) {}", l.label()),
                _ => l.label(),
            })
            .collect()
    }

    /// 대상이 없으면 줄이 없다. 표시 → 이어 만들기 → 있는 Link에 더하기 차례이고, 이미 묶인 Link는 체크, 더할 수 없으면 흐리다
    #[test]
    fn lines_follow_marks_and_spaces() {
        let root = if cfg!(windows) { "D:\\" } else { "/d/" };
        let p = |s: &str| format!("{root}{}", s.replace('/', std::path::MAIN_SEPARATOR_STR));
        let mut spaces = Spaces::default();
        let mut marks = Marks::default();
        assert!(lines(&[], true, &marks, &spaces, 32).is_empty());
        assert_eq!(labels(&lines(&[p("a")], false, &marks, &spaces, 32)), ["연결할 폴더로 표시"]);
        assert_eq!(labels(&lines(&[p("a"), p("b")], true, &marks, &spaces, 32))[0], "고른 폴더 연결하기");
        assert_eq!(mark_all(&mut marks, &[p("a")], &spaces), Ok("연결할 폴더로 표시했어요 (1개)".to_string()));
        assert_eq!(labels(&lines(&[p("a")], false, &marks, &spaces, 32)), ["연결할 폴더 표시 풀기"]);
        assert_eq!(labels(&lines(&[p("먼 곳")], false, &marks, &spaces, 32)), ["연결할 폴더로 표시", "표시한 폴더 1개와 연결하기"]);
        assert!(mark_all(&mut marks, &[p("먼 곳"), p("a/안")], &spaces).is_err(), "표시한 폴더 안이면 하나도 표시하지 않는다");
        assert_eq!(marks.len(), 1);
        assert_eq!(mark_all(&mut marks, &[p("먼 곳")], &spaces), Ok("연결할 폴더로 표시했어요 (2개)".to_string()));
        assert_eq!(labels(&lines(&[p("먼 곳")], false, &marks, &spaces, 32)), ["연결할 폴더 표시 풀기", "표시한 폴더 2개 연결하기"]);
        assert_eq!((unmarked_note(1), unmarked_note(0)), ("연결할 폴더 표시를 풀었어요 · 남은 표시 1개".to_string(), "연결할 폴더 표시를 풀었어요".to_string()));
        // 있는 Link: 이미 묶였으면 체크, Link 폴더 자체에서는 흐리게
        let plan = spaces.plan_new(&[p("업무/a"), p("업무/b")], "봄", &p("업무"), |_| false).unwrap();
        spaces.add(plan, None);
        let none = Marks::default();
        assert_eq!(labels(&lines(&[p("업무/a")], false, &none, &spaces, 32)), ["연결할 폴더로 표시", "-", "[v] ‘봄’에 더하기"]);
        assert_eq!(labels(&lines(&[p("x")], false, &none, &spaces, 32))[2], "‘봄’에 더하기");
        assert_eq!(labels(&lines(&[p("업무/링크 - 봄")], false, &none, &spaces, 32))[2], "(off) ‘봄’에 더하기");
        assert_eq!(lines(&[p("x")], false, &none, &spaces, 0).len(), 2, "max까지만");
        // 더하기: 모두 되거나 하나도 안 된다
        assert_eq!(add_all(&mut spaces, 0, &[p("x")]), Ok(1));
        assert_eq!(add_all(&mut spaces, 0, &[p("x")]), Ok(0));
        assert_eq!((added_note("봄", 1), added_note("봄", 0)), ("‘봄’에 연결했어요".to_string(), "이미 ‘봄’에 연결돼 있어요".to_string()));
        let before = spaces.clone();
        assert!(add_all(&mut spaces, 0, &[p("y"), p("업무/링크 - 봄")]).is_err());
        assert_eq!(spaces, before, "하나라도 안 되면 그대로");
    }

    /// 고른 것이 모두 한 Link의 파일일 때만 자리를 안다. 범위 폴더 자체, 다른 폴더의 파일, 더 깊은 파일이 섞이면 메뉴가 없다
    #[test]
    fn places_are_known_only_for_files_of_one_link() {
        let root = if cfg!(windows) { "D:\\" } else { "/d/" };
        let p = |s: &str| format!("{root}{}", s.replace('/', std::path::MAIN_SEPARATOR_STR));
        let at = |names: &[&str]| -> Vec<String> { names.iter().map(|n| p(&format!("업무/링크 - 봄/{n}"))).collect() };
        let mut s = Spaces::default();
        let plan = s.plan_new(&["가나", "봄", "여름"].map(|m| p(&format!("업무/{m}"))), "봄", &p("업무"), |_| false).unwrap();
        s.add(plan, None);
        s.edit(0, |s| s.add_scope("가나·봄", None, &[0, 1])).unwrap();
        assert_eq!(scope_places(&s, &at(&["a.txt", "가나·봄/b.txt", "보통 폴더"])), Some((0, vec![None, Some(0), None])));
        for bad in [at(&["가나·봄"]), at(&["a.txt", "보통 폴더/c.txt"]), vec![p("업무/가나/x.txt")], Vec::new()] {
            assert_eq!(scope_places(&s, &bad), None, "{bad:?}");
        }
    }

    /// Link 파일을 그 Link 안의 보통 폴더에 놓으면 옮긴다. Link 폴더 자체·범위 폴더·Link 밖은 아니다
    #[test]
    fn a_folder_inside_the_link_takes_its_files() {
        let root = if cfg!(windows) { "D:\\" } else { "/d/" };
        let p = |s: &str| format!("{root}{}", s.replace('/', std::path::MAIN_SEPARATOR_STR));
        let link = |n: &str| p(&format!("업무/링크 - 봄/{n}"));
        let mut s = Spaces::default();
        let plan = s.plan_new(&["가나", "봄", "여름"].map(|m| p(&format!("업무/{m}"))), "봄", &p("업무"), |_| false).unwrap();
        s.add(plan, None);
        s.edit(0, |s| s.add_scope("가나·봄", None, &[0, 1])).unwrap();
        let files = [link("a.txt"), link("가나·봄/b.txt")];
        assert!(into_link_folder(&s, &files, &link("사진")));
        assert!(into_link_folder(&s, &files, &link("사진/더 안쪽")));
        for out in [p("업무/링크 - 봄"), link("가나·봄"), p("업무/가나"), p("업무/링크 - 봄 2"), p("업무")] {
            assert!(!into_link_folder(&s, &files, &out), "{out}");
        }
        assert!(!into_link_folder(&s, &[link("a.txt"), p("업무/가나/x.txt")], &link("사진")), "섞이면 끌어내기와 같은 규칙");
        assert_eq!((link_glyph(2), link_glyph(3)), (G_LINK, G_LINK_MANY));
    }

    fn scope_labels(lines: &[ScopeLine]) -> Vec<String> {
        lines.iter().map(|l| if matches!(l, ScopeLine::All { on: true } | ScopeLine::Only { on: true, .. }) { format!("[v] {}", l.label()) } else { l.label().to_string() }).collect()
    }

    /// 함께 볼 폴더 (#168): 둘이면 줄이 없고, 셋이면 모두 / 하나씩, 넷부터 여럿 고르기. 지금 자리는 체크한다
    #[test]
    fn scope_lines_depend_on_how_many_folders_are_linked() {
        let root = if cfg!(windows) { "D:\\" } else { "/d/" };
        let mut s = Space { name: "봄".into(), folder: format!("{root}L"), folder_id: None, members: ["가나", "봄"].map(|n| format!("{root}{n}")).to_vec(), scopes: Vec::new() };
        assert!(scope_lines(&s, Some(0), &[None]).is_empty());
        s.members.push(format!("{root}여름"));
        assert_eq!(scope_labels(&scope_lines(&s, Some(0), &[None, None])), ["[v] 모두", "봄과만", "여름과만"]);
        assert_eq!(scope_labels(&scope_lines(&s, None, &[None])), ["[v] 모두", "여럿 고르기…"]);
        assert!(scope_lines(&s, Some(0), &[]).is_empty());
        s.add_scope("가나·봄", None, &[0, 1]).unwrap();
        assert_eq!(scope_labels(&scope_lines(&s, Some(1), &[Some(0)])), ["모두", "[v] 가나와만", "여름과만"]);
        assert_eq!(scope_labels(&scope_lines(&s, Some(1), &[Some(0), None])), ["모두", "가나와만", "여름과만"], "섞이면 체크 없음");
        assert_eq!(scope_labels(&scope_lines(&s, None, &[Some(0)])), ["모두", "[v] 가나·봄만", "여럿 고르기…"]);
        s.members.push(format!("{root}가을"));
        s.add_scope("셋", None, &[0, 1, 2]).unwrap();
        assert_eq!(scope_labels(&scope_lines(&s, Some(0), &[Some(1)])), ["모두", "봄과만", "여름과만", "가을과만", "[v] 봄·여름과만", "여럿 고르기…"]);
        assert_eq!(scoped_note(&s, &[0, 1, 2], Some(0), 2), "2개를 봄·여름과만 함께 봐요");
        assert_eq!(scoped_note(&s, &[0, 1], None, 1), "1개를 가나·봄에서만 봐요");
        assert_eq!(scoped_note(&s, &[0], Some(0), 1), "1개를 여기에서만 봐요");
        assert_eq!(scoped_note(&s, &[0, 1, 2, 3], Some(0), 1), "1개를 연결된 폴더 모두에서 봐요");
        // 둘만 남았는데 좁힌 파일이면 되돌릴 수 있다
        s.members.truncate(2);
        s.scopes = Vec::new();
        s.add_scope("가나", None, &[0]).unwrap();
        assert_eq!(scope_labels(&scope_lines(&s, Some(0), &[Some(0)])), ["모두", "[v] 여기만"]);
    }
}
