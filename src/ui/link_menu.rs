//! 우클릭 메뉴의 'Link' 하위 메뉴 줄 (#145). Windows와 맥 앱이 함께 쓴다: 어떤 줄을 어떤 차례로 둘지와 그 말.
//! 메뉴 번호, 밑줄 글자(Windows의 &), 실제 메뉴 만들기는 앱마다 한다

use crate::spaces::{Marks, Problem, Spaces, same_dir};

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
            LinkLine::NewFromPicked => "고른 폴더로 새 Link 만들기".into(),
            LinkLine::Mark => "연결할 폴더로 표시".into(),
            LinkLine::Unmark => "연결 표시 풀기".into(),
            LinkLine::FromMarks { n, all_marked: true } => format!("표시한 폴더 {n}개로 새 Link 만들기"),
            LinkLine::FromMarks { n, all_marked: false } => format!("표시한 폴더 {n}개와 이어 새 Link 만들기"),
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

/// 대상 폴더를 표시한 뒤의 알림. n은 표시한 폴더 수 (한 줄에 들어가게 짧게: 다음 할 일은 하위 메뉴가 알려 준다)
pub fn marked_note(n: usize) -> String {
    if n < 2 { "연결할 폴더로 표시했어요 · 다른 폴더에서 우클릭 → Link".to_string() } else { format!("연결할 폴더로 표시했어요 ({n}개)") }
}

/// 표시를 푼 뒤의 알림. n은 남은 표시 수
pub fn unmarked_note(n: usize) -> String {
    if n == 0 { "연결 표시를 풀었어요".to_string() } else { format!("연결 표시를 풀었어요 · 남은 표시 {n}개") }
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
    if added == 0 { format!("이미 ‘{name}’에 묶여 있어요") } else { format!("‘{name}’에 묶었어요") }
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
        assert_eq!(labels(&lines(&[p("a"), p("b")], true, &marks, &spaces, 32))[0], "고른 폴더로 새 Link 만들기");
        assert_eq!(mark_all(&mut marks, &[p("a")], &spaces), Ok("연결할 폴더로 표시했어요 · 다른 폴더에서 우클릭 → Link".to_string()));
        assert_eq!(labels(&lines(&[p("a")], false, &marks, &spaces, 32)), ["연결 표시 풀기"]);
        assert_eq!(labels(&lines(&[p("먼 곳")], false, &marks, &spaces, 32)), ["연결할 폴더로 표시", "표시한 폴더 1개와 이어 새 Link 만들기"]);
        assert!(mark_all(&mut marks, &[p("먼 곳"), p("a/안")], &spaces).is_err(), "표시한 폴더 안이면 하나도 표시하지 않는다");
        assert_eq!(marks.len(), 1);
        assert_eq!(mark_all(&mut marks, &[p("먼 곳")], &spaces), Ok("연결할 폴더로 표시했어요 (2개)".to_string()));
        assert_eq!(labels(&lines(&[p("먼 곳")], false, &marks, &spaces, 32)), ["연결 표시 풀기", "표시한 폴더 2개로 새 Link 만들기"]);
        assert_eq!((unmarked_note(1), unmarked_note(0)), ("연결 표시를 풀었어요 · 남은 표시 1개".to_string(), "연결 표시를 풀었어요".to_string()));
        // 있는 Link: 이미 묶였으면 체크, Link 폴더 자체에서는 흐리게
        let plan = spaces.plan_new(&[p("업무/a"), p("업무/b")], "봄", None, &[], |_| false).unwrap();
        spaces.add(plan, None);
        let none = Marks::default();
        assert_eq!(labels(&lines(&[p("업무/a")], false, &none, &spaces, 32)), ["연결할 폴더로 표시", "-", "[v] ‘봄’에 더하기"]);
        assert_eq!(labels(&lines(&[p("x")], false, &none, &spaces, 32))[2], "‘봄’에 더하기");
        assert_eq!(labels(&lines(&[p("업무/Link - 봄")], false, &none, &spaces, 32))[2], "(off) ‘봄’에 더하기");
        assert_eq!(lines(&[p("x")], false, &none, &spaces, 0).len(), 2, "max까지만");
        // 더하기: 모두 되거나 하나도 안 된다
        assert_eq!(add_all(&mut spaces, 0, &[p("x")]), Ok(1));
        assert_eq!(add_all(&mut spaces, 0, &[p("x")]), Ok(0));
        assert_eq!((added_note("봄", 1), added_note("봄", 0)), ("‘봄’에 묶었어요".to_string(), "이미 ‘봄’에 묶여 있어요".to_string()));
        let before = spaces.clone();
        assert!(add_all(&mut spaces, 0, &[p("y"), p("업무/Link - 봄")]).is_err());
        assert_eq!(spaces, before, "하나라도 안 되면 그대로");
    }
}
