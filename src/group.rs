//! 분류 방법 (#120): 목록을 묶음으로 나눈다 (탐색기의 "분류 방법").
//!
//! 묶음은 순서의 한 층이다 (pane::order의 2층): 고정한 항목 다음, '폴더 먼저' 앞.
//! 여기서는 항목이 어느 묶음인지(차례와 이름)만 정하고, 묶음 안의 순서는 정렬 기준이 정한다.
//! 화면의 머리글 줄은 sections가 돌려주는 목록으로 그린다 (ui::Sectioned).

use crate::listing::Entry;
use crate::pane::{Arrange, OrderKey};
use std::cmp::Ordering;

/// 무엇으로 묶을지 (칸마다 하나, 세션에 저장)
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GroupKey {
    #[default]
    None,
    Name,
    Modified,
    Type,
    Size,
    Created,
}

impl GroupKey {
    /// 분류 방법 메뉴에 보이는 순서
    pub const ALL: [GroupKey; 6] = [GroupKey::None, GroupKey::Name, GroupKey::Modified, GroupKey::Type, GroupKey::Size, GroupKey::Created];

    /// 세션 파일 값. 모르는 값은 없음
    pub fn from_u8(v: u8) -> GroupKey {
        GroupKey::ALL.into_iter().find(|k| k.to_u8() == v).unwrap_or_default()
    }

    pub fn to_u8(self) -> u8 {
        self as u8
    }

    pub fn label(self) -> &'static str {
        self.order_key().map_or("없음", OrderKey::label)
    }

    /// 같은 것을 보는 정렬 기준: 그 기준으로 정렬하는 동안에는 묶음의 차례가 정렬 방향을 따른다
    pub fn order_key(self) -> Option<OrderKey> {
        Some(match self {
            GroupKey::None => return None,
            GroupKey::Name => OrderKey::Name,
            GroupKey::Modified => OrderKey::Modified,
            GroupKey::Type => OrderKey::Type,
            GroupKey::Size => OrderKey::Size,
            GroupKey::Created => OrderKey::Created,
        })
    }

    /// 묶음의 본디 차례가 큰 값부터인지: 날짜는 최근 것이 위
    fn starts_desc(self) -> bool {
        matches!(self, GroupKey::Modified | GroupKey::Created)
    }
}

/// 하루 (FILETIME 단위: 100ns)
const DAY: i64 = 864_000_000_000;
/// 1601-01-01(FILETIME의 0)부터 1970-01-01까지의 날 수
pub(crate) const DAYS_TO_1970: i64 = 134_774;

/// 날짜 묶음. 차례는 최근 것부터
const DATE_LABELS: [&str; 9] = ["오늘", "어제", "이번 주", "지난주", "이번 달", "지난달", "올해", "오래전", "날짜 없음"];
/// 크기 묶음과 그 위 끝(미만). 차례는 작은 것부터. 폴더는 크기를 모르니 따로 둔다
const SIZE_LABELS: [&str; 7] = ["폴더", "비어 있음 (0 KB)", "아주 작음 (16 KB 미만)", "작음 (1 MB 미만)", "보통 (128 MB 미만)", "큼 (1 GB 미만)", "아주 큼 (1 GB 이상)"];
const SIZE_CUTS: [u64; 4] = [16 << 10, 1 << 20, 128 << 20, 1 << 30];
/// 이름 묶음의 한글 첫소리 (쌍자음은 홑자음 묶음에 든다: 이름순에서 바로 뒤에 오므로 묶음이 끊기지 않는다)
const INITIALS: [char; 14] = ['ㄱ', 'ㄴ', 'ㄷ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅅ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
/// 첫소리 19개(ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ)가 드는 묶음
const INITIAL_GROUP: [u32; 19] = [0, 0, 1, 2, 2, 3, 4, 5, 5, 6, 6, 7, 8, 8, 9, 10, 11, 12, 13];

/// 한 번 늘어놓을 때 쓰는 묶음 규칙: 기준, 차례의 방향, 날짜 묶음의 경계.
/// 날짜 경계는 만들 때의 '지금'으로 정한다: 자정을 넘기면 다시 늘어놓을 때(폴더를 다시 읽을 때) 바뀐다
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grouping {
    key: GroupKey,
    /// 묶음의 차례를 본디 차례와 거꾸로
    flip: bool,
    /// 날짜 묶음이 시작하는 때 (FILETIME, 최근 것부터): 오늘·어제·이번 주·지난주·이번 달·지난달·올해
    cuts: [u64; 7],
}

impl Grouping {
    /// 묶지 않는다
    pub const fn none() -> Grouping {
        Grouping { key: GroupKey::None, flip: false, cuts: [0; 7] }
    }

    /// now: 지금 (FILETIME), offset_at: 그 시각(FILETIME)의 현지 시각 − UTC (FILETIME 단위).
    /// 경계(현지 자정)마다 그때의 차이를 쓴다: 일광 절약 시간이 바뀐 날의 앞뒤로 한 시간 어긋나지 않는다
    pub fn new(arrange: Arrange, now: u64, offset_at: impl Fn(u64) -> i64) -> Grouping {
        let key = arrange.group;
        // 같은 것을 기준으로 정렬하고 있으면 묶음도 그 방향으로 (오래된 것부터 정렬하면 '오래전'이 위)
        let flip = key.order_key() == Some(arrange.key) && arrange.desc != key.starts_desc();
        let mut cuts = [0; 7];
        if matches!(key, GroupKey::Modified | GroupKey::Created) {
            let offset = offset_at(now);
            let today = (now as i64 + offset).div_euclid(DAY);
            let (y, m, _) = civil_from_days(today - DAYS_TO_1970);
            let day = |y: i64, m: i64| days_from_civil(y, m, 1) + DAYS_TO_1970;
            // 한 주는 일요일부터 (1601-01-01은 월요일)
            let week = today - (today + 1).rem_euclid(7);
            let last_month = if m == 1 { day(y - 1, 12) } else { day(y, m - 1) };
            let starts = [today, today - 1, week, week - 7, day(y, m), last_month, day(y, 1)];
            cuts = starts.map(|d| {
                // 현지 자정 → UTC: 지금의 차이로 어림한 시각에서 그때의 차이를 다시 읽는다
                let guess = (d * DAY - offset).max(0) as u64;
                (d * DAY - offset_at(guess)).max(0) as u64
            });
        }
        Grouping { key, flip, cuts }
    }

    /// 지금 시각과 이 PC의 시간대로
    pub fn now(arrange: Arrange) -> Grouping {
        if arrange.group == GroupKey::None {
            return Grouping::none();
        }
        let now = crate::listing::now_filetime();
        Grouping::new(arrange, now, crate::listing::local_offset)
    }

    pub fn is_on(&self) -> bool {
        self.key != GroupKey::None
    }

    /// 묶음의 차례 번호 (유형은 확장자로 견주므로 폴더인지만)
    fn rank(&self, e: &Entry) -> u32 {
        match self.key {
            GroupKey::None => 0,
            GroupKey::Type => !e.is_dir() as u32,
            GroupKey::Modified => self.date_rank(e.modified),
            GroupKey::Created => self.date_rank(e.created),
            GroupKey::Size if e.is_dir() => 0,
            GroupKey::Size if e.size == 0 => 1,
            GroupKey::Size => 2 + SIZE_CUTS.iter().filter(|c| e.size >= **c).count() as u32,
            GroupKey::Name => name_rank(e.name()),
        }
    }

    fn date_rank(&self, t: u64) -> u32 {
        if t == 0 {
            return 8;
        }
        self.cuts.iter().position(|c| t >= *c).unwrap_or(7) as u32
    }

    /// 두 항목의 묶음 차례 (같은 묶음이면 Equal). pane::order의 2층
    pub fn cmp(&self, a: &Entry, b: &Entry) -> Ordering {
        if self.key == GroupKey::None {
            return Ordering::Equal;
        }
        // '확장자 없음'은 묶음의 차례가 뒤집혀도 파일 묶음 가운데 맨 뒤 (정렬과 같은 규칙, #187)
        if self.key == GroupKey::Type && !a.is_dir() && !b.is_dir() {
            let last = crate::pane::no_ext_last(a, b);
            if last != Ordering::Equal {
                return last;
            }
        }
        let mut ord = self.rank(a).cmp(&self.rank(b));
        if self.key == GroupKey::Type && ord == Ordering::Equal && !a.is_dir() {
            ord = crate::pane::cmp_ext(a.ext(), b.ext());
        }
        if self.flip { ord.reverse() } else { ord }
    }

    /// 그 항목이 든 묶음의 이름 (머리글 줄)
    pub fn label(&self, e: &Entry) -> String {
        let rank = self.rank(e) as usize;
        match self.key {
            GroupKey::None => String::new(),
            GroupKey::Modified | GroupKey::Created => DATE_LABELS[rank.min(8)].to_string(),
            GroupKey::Size => SIZE_LABELS[rank.min(6)].to_string(),
            GroupKey::Type if e.is_dir() => "폴더".to_string(),
            GroupKey::Type if e.ext().is_empty() => "확장자 없음".to_string(),
            GroupKey::Type => format!("{} 파일", String::from_utf16_lossy(e.ext()).to_uppercase()),
            GroupKey::Name => match rank as u32 {
                NAME_OTHER => "기타".to_string(),
                NAME_DIGIT => "0–9".to_string(),
                r @ NAME_LATIN..NAME_HANGUL => char::from(b'A' + (r - NAME_LATIN) as u8).to_string(),
                r @ NAME_HANGUL..NAME_REST => INITIALS[(r - NAME_HANGUL) as usize].to_string(),
                _ => "그 밖의 글자".to_string(),
            },
        }
    }
}

const NAME_OTHER: u32 = 0;
const NAME_DIGIT: u32 = 1;
const NAME_LATIN: u32 = 10;
const NAME_HANGUL: u32 = 100;
const NAME_REST: u32 = 1000;

/// 이름의 첫 글자가 드는 묶음: 기호 → 숫자 → A–Z → ㄱ–ㅎ → 그 밖의 글자.
/// 한글은 합친 글자(가)와 풀린 첫소리(맥에서 온 이름, U+1100…)를 모두 받는다
fn name_rank(name: &[u16]) -> u32 {
    let Some(&c) = name.first() else { return NAME_OTHER };
    match c {
        0x30..=0x39 => NAME_DIGIT,
        0x41..=0x5A => NAME_LATIN + (c - 0x41) as u32,
        0x61..=0x7A => NAME_LATIN + (c - 0x61) as u32,
        0xAC00..=0xD7A3 => NAME_HANGUL + INITIAL_GROUP[crate::hangul::initial_index(c as u32)],
        0x1100..=0x1112 => NAME_HANGUL + INITIAL_GROUP[(c - 0x1100) as usize],
        // 홑 자모로 시작하는 이름 (ㄱ…ㅎ, U+3131…): 그 첫소리의 묶음에 둔다
        0x3131..=0x314E => INITIALS.iter().position(|i| *i as u32 == c as u32).map_or(NAME_REST, |i| NAME_HANGUL + i as u32),
        c if c < 0x80 => NAME_OTHER,
        _ => NAME_REST,
    }
}

/// 묶음 하나: 보이는 목록(view)에서 start부터 len개, 머리글에 쓸 이름
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub start: usize,
    pub len: usize,
    /// 분류 묶음의 이름. 공유 구역이면 비어 있다: 보일 이름은 pane::Tab::heading이 구역에서 읽는다
    pub label: String,
    /// 머리글 줄이 있는지. 공유 구역(#145)이 있을 때 분류를 켜지 않은 폴더 자신의 항목은 머리글 없는 묶음이 된다
    pub head: bool,
    /// 공유 구역의 묶음이면 그 번호 (Entry.zone과 같다). 0이면 폴더 자신의 항목
    pub zone: u8,
}

/// 고정한 항목들의 묶음 이름 (분류를 켰을 때만 머리글이 보인다)
pub const TOP_LABEL: &str = "고정됨";

/// 늘어놓은 목록(view: entries의 번호, pane::order 순서)을 묶음으로 나눈다. 묶지 않으면 빈 목록.
/// 빈 묶음은 없다: 걸러 보기·숨김으로 항목이 모두 빠진 묶음은 머리글도 없다
pub fn sections(entries: &[Entry], view: &[u32], g: &Grouping) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    if !g.is_on() {
        return out;
    }
    let mut prev: Option<&Entry> = None;
    for (vi, &i) in view.iter().enumerate() {
        let e = &entries[i as usize];
        // 트리 보기의 펼친 하위 항목은 부모를 따라 부모의 묶음에 든다 (#150). 다음 맨 위 항목은 하위 항목이 아니라 앞의 맨 위 항목과 견준다
        if e.depth > 0 {
            if let Some(s) = out.last_mut() {
                s.len += 1;
            }
            continue;
        }
        let same = prev.is_some_and(|p| p.top == e.top && (e.top || g.cmp(p, e) == Ordering::Equal));
        match out.last_mut() {
            Some(s) if same => s.len += 1,
            _ => out.push(Section { start: vi, len: 1, label: if e.top { TOP_LABEL.to_string() } else { g.label(e) }, head: true, zone: 0 }),
        }
        prev = Some(e);
    }
    out
}

/// 1970-01-01부터 며칠째인지 → (년, 월, 일)
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// (년, 월, 일) → 1970-01-01부터 며칠째인지
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::Kind;

    const HOUR: i64 = DAY / 24;
    /// 한국 시간 (UTC+9)
    const KST: i64 = 9 * HOUR;

    /// 현지 시각 y-m-d h시의 FILETIME
    fn at(y: i64, m: i64, d: i64, h: i64) -> u64 {
        ((days_from_civil(y, m, d) + DAYS_TO_1970) * DAY + h * HOUR - KST) as u64
    }

    fn file(name: &str, modified: u64, size: u64) -> Entry {
        let mut e = Entry::from_str(name, Kind::File);
        (e.modified, e.size) = (modified, size);
        e
    }

    fn by(group: GroupKey) -> Arrange {
        Arrange { group, ..Default::default() }
    }

    #[test]
    fn dates_round_trip() {
        for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (2026, 12, 10), (1601, 1, 1), (2027, 1, 1)] {
            assert_eq!(civil_from_days(days_from_civil(y, m, d)), (y, m, d));
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1601, 1, 1), -DAYS_TO_1970);
    }

    /// 2026-12-10은 목요일. 경계는 현지 자정이다 (UTC로는 전날 15시)
    #[test]
    fn date_groups_follow_the_local_calendar() {
        let g = Grouping::new(by(GroupKey::Modified), at(2026, 12, 10, 14), |_| KST);
        let label = |t: u64| g.label(&file("a", t, 1));
        assert_eq!(label(at(2026, 12, 10, 0)), "오늘");
        assert_eq!(label(at(2026, 12, 10, 23)), "오늘");
        assert_eq!(label(at(2026, 12, 11, 9)), "오늘", "a clock that is ahead stays in the first group");
        assert_eq!(label(at(2026, 12, 9, 23)), "어제");
        assert_eq!(label(at(2026, 12, 6, 0)), "이번 주", "the week starts on Sunday");
        assert_eq!(label(at(2026, 12, 5, 23)), "지난주");
        assert_eq!(label(at(2026, 11, 29, 0)), "지난주");
        assert_eq!(label(at(2026, 11, 28, 23)), "지난달");
        assert_eq!(label(at(2026, 11, 1, 0)), "지난달");
        assert_eq!(label(at(2026, 10, 31, 23)), "올해");
        assert_eq!(label(at(2025, 12, 31, 23)), "오래전");
        assert_eq!(label(0), "날짜 없음");
        // 달 첫 주: 이번 주가 지난달에 걸쳐도 차례가 뒤집히지 않는다
        let g = Grouping::new(by(GroupKey::Modified), at(2026, 12, 2, 10), |_| KST);
        let label = |t: u64| g.label(&file("a", t, 1));
        assert_eq!(label(at(2026, 12, 1, 5)), "어제");
        assert_eq!(label(at(2026, 11, 30, 5)), "이번 주");
        assert_eq!(label(at(2026, 11, 25, 5)), "지난주");
        assert_eq!(label(at(2026, 11, 10, 5)), "지난달");
        // 1월: 지난달은 지난해 12월
        let g = Grouping::new(by(GroupKey::Modified), at(2027, 1, 20, 10), |_| KST);
        assert_eq!(g.label(&file("a", at(2026, 12, 25, 5), 1)), "지난달");
        assert_eq!(g.label(&file("a", at(2026, 11, 25, 5), 1)), "오래전");
    }

    /// 회귀 (PR #129 리뷰): 일광 절약 시간이 시작한 날(뉴욕 2026-03-08, 02:00에 UTC−5 → UTC−4)의 오후에 보면
    /// 그날 자정은 아직 UTC−5였다. 전날 23시대의 파일이 '오늘'에 들지 않는다
    #[test]
    fn date_boundaries_use_the_offset_of_their_own_time() {
        // 2026-03-08 07:00 UTC에 바뀐다
        let switch = ((days_from_civil(2026, 3, 8) + DAYS_TO_1970) * DAY + 7 * HOUR) as u64;
        let new_york = |t: u64| if t < switch { -5 * HOUR } else { -4 * HOUR };
        let utc = |d: i64, h: i64, min: i64| ((days_from_civil(2026, 3, d) + DAYS_TO_1970) * DAY + h * HOUR + min * HOUR / 60) as u64;
        // 지금: 3월 8일 15:00 현지 (19:00 UTC)
        let g = Grouping::new(by(GroupKey::Modified), utc(8, 19, 0), new_york);
        let label = |t: u64| g.label(&file("a", t, 1));
        assert_eq!(label(utc(8, 4, 30)), "어제", "23:30 local on the 7th");
        assert_eq!(label(utc(8, 5, 0)), "오늘", "midnight local");
        assert_eq!(label(utc(8, 12, 0)), "오늘");
        assert_eq!(label(utc(7, 5, 0)), "어제", "midnight of the 7th, still UTC-5");
        assert_eq!(label(utc(7, 4, 59)), "지난주", "the 6th, 23:59 local (the week starts on Sunday the 8th)");
    }

    #[test]
    fn size_groups() {
        let g = Grouping::new(by(GroupKey::Size), 0, |_| 0);
        let label = |s: u64| g.label(&file("a", 1, s));
        assert_eq!(label(0), "비어 있음 (0 KB)");
        assert_eq!(label(1), "아주 작음 (16 KB 미만)");
        assert_eq!(label((16 << 10) - 1), "아주 작음 (16 KB 미만)");
        assert_eq!(label(16 << 10), "작음 (1 MB 미만)");
        assert_eq!(label(1 << 20), "보통 (128 MB 미만)");
        assert_eq!(label(128 << 20), "큼 (1 GB 미만)");
        assert_eq!(label(5 << 30), "아주 큼 (1 GB 이상)");
        assert_eq!(g.label(&Entry::from_str("폴더", Kind::Dir)), "폴더");
    }

    #[test]
    fn name_groups() {
        let g = Grouping::new(by(GroupKey::Name), 0, |_| 0);
        let label = |n: &str| g.label(&file(n, 1, 1));
        assert_eq!(label("apple.txt"), "A");
        assert_eq!(label("Zoo"), "Z");
        assert_eq!(label("2026 계획"), "0–9");
        assert_eq!(label("_tmp"), "기타");
        assert_eq!(label("가계부"), "ㄱ");
        assert_eq!(label("까치"), "ㄱ", "double consonants join the plain one");
        assert_eq!(label("회의록"), "ㅎ");
        assert_eq!(label("ㅋㅋ"), "ㅋ");
        assert_eq!(label("日本語"), "그 밖의 글자");
        // 맥에서 온 풀린 한글(NFD)도 같은 묶음
        let nfd: String = ['\u{1112}', '\u{116C}'].iter().collect();
        assert_eq!(label(&nfd), "ㅎ");
        // 차례: 기호 → 숫자 → 영문 → 한글 → 그 밖
        let order = ["_a", "1", "b", "나", "日"];
        for w in order.windows(2) {
            assert_eq!(g.cmp(&file(w[0], 1, 1), &file(w[1], 1, 1)), Ordering::Less, "{w:?}");
        }
    }

    #[test]
    fn type_groups_use_the_extension() {
        let g = Grouping::new(by(GroupKey::Type), 0, |_| 0);
        assert_eq!(g.label(&file("a.TXT", 1, 1)), "TXT 파일");
        assert_eq!(g.label(&file("README", 1, 1)), "확장자 없음");
        assert_eq!(g.label(&Entry::from_str("사진", Kind::Dir)), "폴더");
        assert_eq!(g.cmp(&file("a.txt", 1, 1), &file("b.TXT", 9, 9)), Ordering::Equal);
        assert_eq!(g.cmp(&file("a.md", 1, 1), &file("b.txt", 1, 1)), Ordering::Less);
        assert_eq!(g.cmp(&Entry::from_str("zz", Kind::Dir), &file("a.aaa", 1, 1)), Ordering::Less, "folders first");
        // 폴더 이름의 점 뒤는 확장자가 아니다: 폴더는 모두 한 묶음
        assert_eq!(g.cmp(&Entry::from_str("v1.0", Kind::Dir), &Entry::from_str("v2.5", Kind::Dir)), Ordering::Equal);
    }

    /// '확장자 없음' 묶음은 차례가 뒤집혀도 파일 묶음 가운데 맨 뒤 (#187). 폴더 묶음은 전처럼 방향을 따른다
    #[test]
    fn files_without_extension_group_last_in_both_directions() {
        let (dir, md, txt, readme, license) = (Entry::from_str("사진", Kind::Dir), file("a.md", 1, 1), file("b.txt", 1, 1), file("README", 1, 1), file("LICENSE", 1, 1));
        let up = Grouping::new(by(GroupKey::Type), 0, |_| 0);
        let down = Grouping::new(Arrange { key: OrderKey::Type, desc: true, group: GroupKey::Type }, 0, |_| 0);
        for (g, what) in [(up, "ascending"), (down, "flipped")] {
            assert_eq!(g.cmp(&md, &readme), Ordering::Less, "{what}");
            assert_eq!(g.cmp(&readme, &txt), Ordering::Greater, "{what}");
            assert_eq!(g.cmp(&readme, &license), Ordering::Equal, "{what}: one group");
        }
        let order = |g: Grouping| {
            let mut v = [&readme, &dir, &txt, &md];
            v.sort_by(|a, b| g.cmp(a, b));
            v.map(|e| g.label(e))
        };
        assert_eq!(order(up), ["폴더", "MD 파일", "TXT 파일", "확장자 없음"]);
        assert_eq!(order(down), ["TXT 파일", "MD 파일", "확장자 없음", "폴더"]);
    }

    /// 같은 것을 기준으로 정렬하는 동안에는 묶음의 차례도 그 방향을 따른다. 다른 기준이면 본디 차례
    #[test]
    fn group_order_follows_the_sort_direction_of_the_same_key() {
        let now = at(2026, 12, 10, 14);
        let (new, old) = (file("a", at(2026, 12, 10, 1), 1), file("b", at(2020, 1, 1, 1), 1));
        let g = |key, desc| Grouping::new(Arrange { key, desc, group: GroupKey::Modified }, now, |_| KST);
        assert_eq!(g(OrderKey::Modified, true).cmp(&new, &old), Ordering::Less, "newest first");
        assert_eq!(g(OrderKey::Modified, false).cmp(&new, &old), Ordering::Greater, "oldest first");
        assert_eq!(g(OrderKey::Name, false).cmp(&new, &old), Ordering::Less);
        assert_eq!(g(OrderKey::Name, true).cmp(&new, &old), Ordering::Less);
        let (small, big) = (file("a", 1, 1), file("b", 1, 5 << 30));
        let g = |key, desc| Grouping::new(Arrange { key, desc, group: GroupKey::Size }, now, |_| KST);
        assert_eq!(g(OrderKey::Size, false).cmp(&small, &big), Ordering::Less);
        assert_eq!(g(OrderKey::Size, true).cmp(&small, &big), Ordering::Greater, "biggest first");
        assert_eq!(g(OrderKey::Name, true).cmp(&small, &big), Ordering::Less);
    }

    #[test]
    fn group_keys_round_trip() {
        for k in GroupKey::ALL {
            assert_eq!(GroupKey::from_u8(k.to_u8()), k);
        }
        assert_eq!(GroupKey::from_u8(200), GroupKey::None);
        assert!(!Grouping::none().is_on());
        assert!(sections(&[file("a", 1, 1)], &[0], &Grouping::none()).is_empty());
    }
}
