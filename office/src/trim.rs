//! 큰 엑셀 시트는 앞부분만 읽게 한다.
//!
//! 이 도우미가 그리는 것은 시트마다 앞의 행 몇천 줄뿐인데(sheet.rs의 MAX_ROWS), gridcraft는 통합 문서를 통째로 읽는다:
//! 칸이 60만 개면 1초, 400만 개면 6초에 메모리 2GB 가까이를 쓴다. 그래서 읽기 전에 큰 시트 부분(xl/worksheets/*.xml)의
//! `<sheetData>`에서 그리지 않을 뒤쪽 `<row>`를 잘라 낸 새 묶음(zip)을 만들어 넘긴다. 다른 부분은 압축된 그대로 옮긴다.
//!
//! 자를 자리는 XML을 다 풀지 않고 `<row` 꼬리표만 세어 찾는다 (칸 글자 안의 `<`는 `&lt;`로 적히므로 꼬리표로 잘못 읽지 않는다).
//! 조금이라도 이상하면(sheetData가 없거나 닫는 꼬리표를 못 찾으면) 손대지 않는다. 조건부 서식이 있는 시트도 손대지 않는다.

use std::io::{Cursor, Read, Write};
use std::ops::Range;

/// 풀었을 때 이보다 큰 시트 부분만 손댄다 (작은 시트는 통째로 읽어도 빠르다)
const BIG_PART: u64 = 2 << 20;
/// 풀었을 때 이보다 큰 부분은 손대지 않는다 (gridcraft의 부분 상한과 같다: 어차피 읽지 못한다)
const PART_MAX: u64 = 512 << 20;

/// 큰 시트마다 보이는 행을 앞에서 `keep_rows`개만 남긴 통합 문서. 자를 것이 없으면 None (받은 것을 그대로 쓴다)
pub fn trim(bytes: &[u8], keep_rows: usize) -> Option<Vec<u8>> {
    trim_parts(bytes, keep_rows, BIG_PART)
}

fn trim_parts(bytes: &[u8], keep_rows: usize, big: u64) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let sheets: Vec<usize> = (0..zip.len())
        .filter(|&i| zip.by_index_raw(i).is_ok_and(|f| f.size() > big && f.size() <= PART_MAX && f.name().is_ok_and(|n| is_sheet_part(&n))))
        .collect();
    if sheets.is_empty() {
        return None;
    }
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(bytes.len() / 2)));
    let mut changed = false;
    for i in 0..zip.len() {
        if sheets.contains(&i) {
            let (name, xml) = {
                let mut f = zip.by_index(i).ok()?;
                let name = f.name().ok()?.into_owned();
                let mut xml = Vec::with_capacity(f.size().min(64 << 20) as usize);
                (&mut f).take(PART_MAX).read_to_end(&mut xml).ok()?;
                (name, xml)
            };
            if let Some(cut) = cut_rows(&xml, keep_rows) {
                // 곧 다시 풀 것이라 가볍게만 누른다
                let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1));
                out.start_file(name, options).ok()?;
                out.write_all(&xml[..cut.start]).ok()?;
                out.write_all(&xml[cut.end..]).ok()?;
                changed = true;
                continue;
            }
        }
        out.raw_copy_file(zip.by_index_raw(i).ok()?).ok()?;
    }
    if !changed {
        return None;
    }
    out.finish().ok().map(Cursor::into_inner)
}

/// 시트 부분인지: xl/worksheets 바로 아래의 xml (그 아래 _rels 같은 폴더는 아니다)
fn is_sheet_part(name: &str) -> bool {
    let n = name.trim_start_matches('/').to_ascii_lowercase();
    n.strip_prefix("xl/worksheets/").is_some_and(|rest| !rest.contains('/') && rest.ends_with(".xml"))
}

/// 시트 XML에서 잘라 낼 범위: 보이는 행을 `keep`개 센 다음 행부터 `</sheetData>` 앞까지. 그만큼 행이 없으면 None.
/// 숨긴 행과 높이가 0인 행은 세지 않는다: sheet.rs도 그리지 않는 줄이다 (걸러 보기로 대부분을 숨긴 큰 표도 보이는 행을 다 남긴다).
/// 내용이 든 첫 행부터 센다: 앞쪽에 높이·서식만 적힌 빈 행이 길게 있어도 그 뒤의 내용을 잘라 내지 않는다
/// (sheet.rs는 쓰인 범위가 한참 아래에서 시작하면 거기서부터 그린다)
fn cut_rows(xml: &[u8], keep: usize) -> Option<Range<usize>> {
    let mut at = find(xml, b"<sheetData", 0)?;
    let mut shown = 0;
    let mut started = false;
    loop {
        let row = find(xml, b"<row", at)?;
        at = row + 4;
        // `<rowBreaks` 같은 다른 꼬리표가 아닌 `<row`만
        if !matches!(xml.get(at), Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')) {
            continue;
        }
        let end = at + xml[at..].iter().position(|&b| b == b'>')?;
        let tag = &xml[at..end];
        // 꼬리표의 속성을 읽지 못하면 이 시트는 자르지 않는다 (숨긴 행을 보이는 행으로 세어 내용을 잘라 낼 수 있다)
        let hidden = not_drawn(tag)?;
        if !started {
            // 이 행에 값·수식·글이 든 칸이 있는지 (다음 행 앞까지만 본다)
            let body_end = find(xml, b"<row", end).or_else(|| find(xml, b"</sheetData>", end)).unwrap_or(xml.len());
            let body = &xml[end..body_end];
            started = !tag.ends_with(b"/") && [&b"<v"[..], b"<f", b"<is"].iter().any(|t| find(body, t, 0).is_some());
        }
        if hidden || !started {
            continue;
        }
        shown += 1;
        if shown > keep {
            let close = xml.windows(12).rposition(|w| w == b"</sheetData>")?;
            // 조건부 서식(색조·상위 N·평균 등)은 범위 전체의 값으로 남은 칸의 모양을 정한다: 그런 시트는 자르지 않는다
            // (`<conditionalFormatting`과 확장 목록의 `<x14:conditionalFormatting` 모두)
            if find(xml, b"conditionalFormatting", close).is_some() {
                return None;
            }
            return (close > row).then_some(row..close);
        }
    }
}

/// 행 꼬리표(`<row` 뒤부터 `>` 앞까지)가 그리지 않는 행인지: 숨겼거나(`hidden`) 높이가 0이다(`ht`). sheet.rs가 그리지 않는 줄이다.
/// 속성은 XML대로 읽는다 (`hidden = "1"`처럼 `=` 둘레에 빈칸이 있어도). 읽지 못하는 모양이면 None
fn not_drawn(tag: &[u8]) -> Option<bool> {
    let space = |b: &u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    let skip = |i: usize| i + tag[i..].iter().take_while(|b| space(b)).count();
    let mut drawn = true;
    let mut i = skip(0);
    while i < tag.len() && tag[i] != b'/' {
        let name_end = i + tag[i..].iter().position(|b| space(b) || *b == b'=')?;
        let name = &tag[i..name_end];
        i = skip(name_end);
        if tag.get(i) != Some(&b'=') || name.is_empty() {
            return None;
        }
        i = skip(i + 1);
        let quote = *tag.get(i).filter(|q| matches!(q, b'"' | b'\''))?;
        let value_end = i + 1 + tag[i + 1..].iter().position(|&b| b == quote)?;
        let value = std::str::from_utf8(&tag[i + 1..value_end]).ok()?.trim();
        match name {
            b"hidden" if matches!(value, "1" | "true") => drawn = false,
            b"ht" if value.parse::<f32>().ok()? <= 0.0 => drawn = false,
            _ => {}
        }
        i = skip(value_end + 1);
    }
    // `/` 뒤에는 아무것도 없어야 한다 (속성 값 안의 `>`에서 꼬리표가 끊긴 것일 수 있다)
    (i >= tag.len() || i + 1 == tag.len()).then_some(!drawn)
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let first = needle[0];
    let mut i = from;
    while let Some(p) = hay.get(i..)?.iter().position(|&b| b == first) {
        i += p;
        if hay[i..].starts_with(needle) {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(rows: &[(u32, bool)]) -> String {
        let rows: String = rows.iter().map(|(r, hidden)| format!(r#"<row r="{r}"{}><c r="A{r}"><v>{r}</v></c></row>"#, if *hidden { r#" hidden="1""# } else { "" })).collect();
        format!(r#"<worksheet><sheetData>{rows}</sheetData><rowBreaks count="1"/><mergeCells/></worksheet>"#)
    }

    fn cut(xml: &str, keep: usize) -> Option<String> {
        cut_rows(xml.as_bytes(), keep).map(|c| format!("{}{}", &xml[..c.start], &xml[c.end..]))
    }

    #[test]
    fn cuts_rows_after_the_kept_ones() {
        let xml = sheet(&[(1, false), (2, false), (3, false), (4, false)]);
        assert_eq!(cut(&xml, 2).unwrap(), sheet(&[(1, false), (2, false)]));
        // 딱 그만큼이거나 모자라면 그대로
        assert!(cut(&xml, 4).is_none());
        assert!(cut(&xml, 9).is_none());
    }

    #[test]
    fn hidden_rows_do_not_count() {
        let xml = sheet(&[(1, false), (2, true), (3, true), (4, false), (5, false), (6, true)]);
        assert_eq!(cut(&xml, 2).unwrap(), sheet(&[(1, false), (2, true), (3, true), (4, false)]));
    }

    #[test]
    fn leading_rows_without_content_do_not_count() {
        // 높이만 적힌 빈 행, 서식만 있는 칸의 행, 그 뒤에 내용
        let blank = r#"<row r="1" ht="30" customHeight="1"/><row r="2"><c r="A2" s="3"/></row><row r="3" ht="30"></row>"#;
        let data = |rows: std::ops::RangeInclusive<u32>| rows.map(|r| format!(r#"<row r="{r}"><c r="A{r}"><v>{r}</v></c></row>"#)).collect::<String>();
        let xml = format!("<worksheet><sheetData>{blank}{}</sheetData></worksheet>", data(4..=8));
        assert_eq!(cut(&xml, 2).unwrap(), format!("<worksheet><sheetData>{blank}{}</sheetData></worksheet>", data(4..=5)));
        // 내용이 시작된 뒤의 빈 행은 센다 (그리는 줄이다)
        let xml = format!(r#"<worksheet><sheetData>{}<row r="5"/>{}</sheetData></worksheet>"#, data(4..=4), data(6..=7));
        assert_eq!(cut(&xml, 2).unwrap(), format!(r#"<worksheet><sheetData>{}<row r="5"/></sheetData></worksheet>"#, data(4..=4)));
        // 내용이 아예 없으면 손대지 않는다
        assert!(cut(&format!("<worksheet><sheetData>{blank}{blank}</sheetData></worksheet>"), 1).is_none());
    }

    #[test]
    fn zero_height_rows_do_not_count() {
        let row = |r: u32, attrs: &str| format!(r#"<row r="{r}"{attrs}><c r="A{r}"><v>{r}</v></c></row>"#);
        let zero = format!("{}{}", row(2, r#" ht="0" customHeight="1""#), row(3, " ht='0.0'"));
        let xml = format!("<worksheet><sheetData>{}{zero}{}{}</sheetData></worksheet>", row(1, ""), row(4, r#" ht="20""#), row(5, ""));
        assert_eq!(cut(&xml, 2).unwrap(), format!("<worksheet><sheetData>{}{zero}{}</sheetData></worksheet>", row(1, ""), row(4, r#" ht="20""#)));
        let d = |tag: &str| not_drawn(tag.as_bytes());
        assert_eq!(d(r#" r="1" ht="0""#), Some(true));
        assert_eq!(d(r#" r="1" ht="0.75""#), Some(false));
        assert_eq!(d(r#" r="1" spans="1:3" x14ac:dyDescent="0.3"/"#), Some(false));
        assert_eq!(d(""), Some(false));
        // 읽지 못하는 모양
        assert_eq!(d(r#" r="1" ht="""#), None);
        assert_eq!(d(r#" r="1" ht="0"#), None);
        assert_eq!(d(r#" r="1" hidden"#), None);
    }

    #[test]
    fn hidden_is_read_as_xml_writes_it() {
        let d = |tag: &str| not_drawn(tag.as_bytes());
        for tag in [r#" r="2" hidden="1""#, r#" hidden = "1" r="2""#, " r='2'
	hidden	=
'true' /", r#" r="2" hidden="1"/"#] {
            assert_eq!(d(tag), Some(true), "{tag}");
        }
        for tag in [r#" r="2" hidden="0""#, r#" r="2" customHidden="1""#, r#" r="2" s="hidden=1""#] {
            assert_eq!(d(tag), Some(false), "{tag}");
        }
        // 빈칸을 둔 숨긴 행도 세지 않는다
        let row = |r: u32, attrs: &str| format!(r#"<row r="{r}"{attrs}><c r="A{r}"><v>{r}</v></c></row>"#);
        let xml = format!("<worksheet><sheetData>{}{}{}{}</sheetData></worksheet>", row(1, ""), row(2, r#" hidden = "1""#), row(3, ""), row(4, ""));
        assert_eq!(cut(&xml, 2).unwrap(), format!("<worksheet><sheetData>{}{}{}</sheetData></worksheet>", row(1, ""), row(2, r#" hidden = "1""#), row(3, "")));
        // 속성을 읽지 못하는 행이 있으면 자르지 않는다
        let xml = format!("<worksheet><sheetData>{}<row r=2><c r=\"A2\"><v>2</v></c></row>{}{}</sheetData></worksheet>", row(1, ""), row(3, ""), row(4, ""));
        assert!(cut(&xml, 2).is_none());
    }

    #[test]
    fn leaves_odd_sheets_alone() {
        let rows = r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row>"#;
        assert!(cut(&format!("<worksheet>{rows}</worksheet>"), 1).is_none());
        assert!(cut(&format!("<worksheet><sheetData>{rows}"), 1).is_none());
        // 조건부 서식이 있는 시트는 자르지 않는다 (잘린 행의 값이 남은 칸의 모양에 든다)
        for cf in [r#"<conditionalFormatting sqref="A1:A9"><cfRule type="colorScale" priority="1"/></conditionalFormatting>"#, r#"<extLst><ext><x14:conditionalFormattings><x14:conditionalFormatting/></x14:conditionalFormattings></ext></extLst>"#] {
            assert!(cut(&format!("<worksheet><sheetData>{rows}</sheetData>{cf}</worksheet>"), 1).is_none());
        }
        assert!(cut(&format!("<worksheet><sheetData>{rows}</sheetData><mergeCells/></worksheet>"), 1).is_some());
        // 다른 꼬리표는 행으로 세지 않는다
        assert!(cut("<worksheet><sheetData><row r=\"1\"/></sheetData><rowBreaks/><rowBreaks/></worksheet>", 1).is_none());
    }

    #[test]
    fn only_sheet_parts_are_touched() {
        assert!(is_sheet_part("xl/worksheets/sheet1.xml") && is_sheet_part("/XL/Worksheets/Sheet12.XML"));
        assert!(!is_sheet_part("xl/worksheets/_rels/sheet1.xml.rels") && !is_sheet_part("xl/sharedStrings.xml") && !is_sheet_part("xl/worksheets/sheet1.bin"));
    }

    #[test]
    fn rebuilds_the_package_with_the_other_parts_as_they_were() {
        let big = sheet(&(1..=50).map(|r| (r, false)).collect::<Vec<_>>());
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in [("[Content_Types].xml", "<Types/>"), ("xl/worksheets/sheet1.xml", big.as_str()), ("xl/worksheets/sheet2.xml", "<worksheet><sheetData/></worksheet>"), ("xl/sharedStrings.xml", big.as_str())] {
            w.start_file(name, o).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        let bytes = w.finish().unwrap().into_inner();
        // 문턱보다 작으면 손대지 않는다
        assert!(trim_parts(&bytes, 10, 1 << 20).is_none());
        // 행이 모자라 자를 것이 없어도 손대지 않는다
        assert!(trim_parts(&bytes, 50, 100).is_none());
        let out = trim_parts(&bytes, 10, 100).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(out)).unwrap();
        let mut read = |name: &str| {
            let mut s = String::new();
            z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
            s
        };
        assert_eq!(read("xl/worksheets/sheet1.xml"), sheet(&(1..=10).map(|r| (r, false)).collect::<Vec<_>>()));
        assert_eq!(read("xl/worksheets/sheet2.xml"), "<worksheet><sheetData/></worksheet>");
        assert_eq!(read("xl/sharedStrings.xml"), big);
        assert_eq!(read("[Content_Types].xml"), "<Types/>");
    }
}
