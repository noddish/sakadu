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
        portable(until_nul(a), until_nul(b))
    }
}

/// 문자열끼리 자연 정렬 ("2.주간" < "10.월간"). 탐색기와 같은 순서
pub fn cmp_str(a: &str, b: &str) -> Ordering {
    cmp_z(&crate::util::wide(a), &crate::util::wide(b))
}

#[cfg_attr(windows, allow(dead_code))]
fn until_nul(w: &[u16]) -> &[u16] {
    &w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())]
}

/// StrCmpLogicalW의 큰 규칙만 따른다: 이어진 숫자는 값으로(앞의 0은 무시), 나머지 글자는 대소문자 없이 하나씩.
/// 기호의 순서처럼 Windows 언어별 비교에 맡기던 세세한 부분은 다를 수 있다
#[cfg_attr(windows, allow(dead_code))]
fn portable(a: &[u16], b: &[u16]) -> Ordering {
    let chars = |w: &[u16]| char::decode_utf16(w.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect::<Vec<_>>();
    let (a, b) = (chars(a), chars(b));
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let ord = if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let trim = |d: &[char]| -> Vec<char> { d.iter().copied().skip_while(|&c| c == '0').collect() };
            let (na, nb) = (trim(&a[si..i]), trim(&b[sj..j]));
            na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb))
        } else {
            let ord = a[i].to_lowercase().cmp(b[j].to_lowercase());
            i += 1;
            j += 1;
            ord
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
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

    /// 다른 OS에서 쓰는 직접 구현이 탐색기 순서(StrCmpLogicalW)와 같은지
    #[cfg(windows)]
    #[test]
    fn portable_matches_explorer_order() {
        for a in SAMPLE {
            for b in SAMPLE {
                let (wa, wb) = (wide(a), wide(b));
                assert_eq!(portable(until_nul(&wa), until_nul(&wb)), cmp_z(&wa, &wb), "{a} vs {b}");
            }
        }
    }
}
