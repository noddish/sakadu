//! 이름 자연 정렬: 이어진 숫자는 값으로 비교하고("file2" < "file10") 대소문자는 가리지 않는다.
//! Windows에서는 탐색기와 순서가 같도록 StrCmpLogicalW를 그대로 쓰고, 다른 OS에서는 같은 규칙을 직접 따른다.

use std::cmp::Ordering;

/// a, b는 끝에 NUL이 있는 UTF-16 (listing::Entry::name_z, util::wide). 없으면 붙여서 비교한다
pub fn cmp_z(a: &[u16], b: &[u16]) -> Ordering {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::StrCmpLogicalW;
        use windows::core::PCWSTR;
        // StrCmpLogicalW는 NUL까지 읽는다: 없는 것을 넘기면 조각 밖을 읽으므로 그때는 붙인 사본으로 (목록 정렬은 늘 붙어 있다)
        if a.last() != Some(&0) || b.last() != Some(&0) {
            let z = |s: &[u16]| s.iter().copied().take_while(|&c| c != 0).chain([0]).collect::<Vec<u16>>();
            return cmp_z(&z(a), &z(b));
        }
        unsafe { StrCmpLogicalW(PCWSTR(a.as_ptr()), PCWSTR(b.as_ptr())) }.cmp(&0)
    }
    #[cfg(not(windows))]
    {
        portable_utf16(a, b)
    }
}

/// 문자열끼리 자연 정렬 ("2.주간" < "10.월간"). 탐색기와 같은 순서
pub fn cmp_str(a: &str, b: &str) -> Ordering {
    #[cfg(windows)]
    {
        cmp_z(&crate::util::wide(a), &crate::util::wide(b))
    }
    #[cfg(not(windows))]
    {
        portable(a.chars(), b.chars())
    }
}

#[cfg(any(not(windows), test))]
fn portable_utf16(a: &[u16], b: &[u16]) -> Ordering {
    fn chars(w: &[u16]) -> impl Iterator<Item = char> + '_ {
        char::decode_utf16(w.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
    }
    portable(chars(a), chars(b))
}

/// StrCmpLogicalW의 큰 규칙만 따른다: 이어진 숫자는 값으로(앞의 0은 무시), 나머지 글자는 대소문자 없이 하나씩.
/// 정렬 중 이름 둘을 비교할 때마다 글자·숫자 배열을 만들지 않고 순서가 갈리는 곳까지만 읽는다
#[cfg(any(not(windows), test))]
fn portable<I: Iterator<Item = char>>(a: I, b: I) -> Ordering {
    let until_nul = |s: I| s.take_while(|&c| c != '\0').peekable();
    let (mut a, mut b) = (until_nul(a), until_nul(b));
    while let (Some(&x), Some(&y)) = (a.peek(), b.peek()) {
        let ord = if x.is_ascii_digit() && y.is_ascii_digit() {
            compare_numbers(&mut a, &mut b)
        } else {
            a.next();
            b.next();
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.peek().is_some().cmp(&b.peek().is_some())
}

/// 앞의 0을 뺀 자릿수가 먼저다. 자릿수가 같을 때만 처음 달랐던 숫자로 정한다
#[cfg(any(not(windows), test))]
fn compare_numbers<I: Iterator<Item = char>>(a: &mut std::iter::Peekable<I>, b: &mut std::iter::Peekable<I>) -> Ordering {
    while a.next_if_eq(&'0').is_some() {}
    while b.next_if_eq(&'0').is_some() {}
    let mut order = Ordering::Equal;
    loop {
        match (a.next_if(char::is_ascii_digit), b.next_if(char::is_ascii_digit)) {
            (Some(x), Some(y)) => order = order.then(x.cmp(&y)),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return order,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::wide;

    /// 끝에 NUL이 없는 조각도 조각 밖을 읽지 않고 같은 순서로 비교한다
    #[test]
    fn compares_slices_without_a_trailing_nul() {
        let bare = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(cmp_z(&bare("file2"), &bare("file10")), Ordering::Less);
        assert_eq!(cmp_z(&bare("b"), &wide("a")), Ordering::Greater);
        assert_eq!(cmp_z(&bare("Same"), &wide("same")), Ordering::Equal);
    }

    fn cmp(a: &str, b: &str) -> Ordering {
        cmp_z(&wide(a), &wide(b))
    }

    const SAMPLE: [&str; 14] = [
        "file10.txt", "File3.txt", "file2.txt", "file1.txt", "10.월간", "2.주간", "보고서 10", "보고서 2", "나", "가나", "abcd", "abc", "B", "a",
    ];

    #[test]
    fn numbers_by_value_and_case_ignored() {
        assert_eq!(cmp("file2", "file10"), Ordering::Less);
        assert_eq!(cmp("2.주간", "10.월간"), Ordering::Less);
        assert_eq!(cmp("a", "B"), Ordering::Less);
        assert_eq!(cmp("Readme", "README"), Ordering::Equal);
        assert_eq!(cmp("abc", "abcd"), Ordering::Less);
        let mut v = SAMPLE.to_vec();
        v.sort_by(|a, b| cmp(a, b));
        assert_eq!(
            v,
            ["2.주간", "10.월간", "a", "abc", "abcd", "B", "file1.txt", "file2.txt", "File3.txt", "file10.txt", "가나", "나", "보고서 2", "보고서 10"]
        );
    }

    #[test]
    fn portable_compares_digits_and_utf16_without_losing_boundaries() {
        for (a, b, expected) in [
            ("사진000", "사진0", Ordering::Equal),
            ("v01.0009", "V1.10", Ordering::Less),
            ("900000000000000000000", "1100000000000000000000", Ordering::Less),
            ("112", "101", Ordering::Greater),
            ("🙂0a", "🙂00B", Ordering::Less),
            ("a\0b", "A", Ordering::Equal),
        ] {
            assert_eq!(portable(a.chars(), b.chars()), expected);
            assert_eq!(portable_utf16(&wide(a), &wide(b)), expected);
        }
        assert_eq!(portable_utf16(&[0xd800, 0], &wide("�")), Ordering::Equal);
    }

    /// 다른 OS에서 쓰는 직접 구현이 탐색기 순서(StrCmpLogicalW)와 같은지
    #[cfg(windows)]
    #[test]
    fn portable_matches_explorer_order() {
        for a in SAMPLE {
            for b in SAMPLE {
                let (wa, wb) = (wide(a), wide(b));
                assert_eq!(portable_utf16(&wa, &wb), cmp_z(&wa, &wb), "{a} vs {b}");
            }
        }
    }
}
