//! Sakadu 훑어보기의 Office 문서 도우미 (sakadu-office.exe).
//!
//! sakadu.exe가 띄워 두고 표준 입출력으로 일을 맡긴다. 한 줄에 한 요청, 칸은 탭으로 나눈다:
//! - `info<TAB>경로` → `ok<TAB>가로 세로;가로 세로;…` (쪽마다의 크기, DIP) 또는 `err<TAB>까닭`.
//!   엑셀 문서에 이 도우미가 그리지 않는 그림·차트·도형이 있으면 끝에 `<TAB>drawings`가 붙는다
//! - `page<TAB>경로<TAB>쪽(0부터)<TAB>긴 변 px` → `img<TAB>가로<TAB>세로` 줄 뒤에 가로×세로×4 바이트(BGRA, 흰 바탕) 또는 `err<TAB>까닭`
//! - `drop` → `ok`: 읽어 둔 문서를 놓는다 (한동안 일이 없을 때 sakadu.exe가 보낸다. 글꼴 목록은 쥐고 있다)
//!
//! 입력이 닫히면 끝낸다 (sakadu.exe가 끝났거나 놓았다). 읽은 문서 하나는 다음 요청을 위해 쥐고 있다.
#![windows_subsystem = "windows"]

use std::io::Write;
use std::path::Path;

mod sheet;
mod trim;

/// 그림의 긴 변 상한 (sakadu.exe도 이보다 크게 달라지 않는다)
const MAX_PX: u32 = 8192;
/// 쪽 크기 단위: Craft는 포인트(1/72인치), sakadu.exe는 DIP(1/96인치)
const PT_TO_DIP: f32 = 96.0 / 72.0;

enum Doc {
    Word { doc: Box<wordcraft_doc::Document>, pages: Vec<wordcraft_layout::Page> },
    Deck(Box<deckcraft_model::Presentation>),
    Sheet(Box<sheet::Book>),
}

impl Doc {
    fn open(path: &str) -> Result<Doc, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        match ext(path).as_str() {
            "docx" | "docm" | "dotx" | "dotm" => {
                let doc = wordcraft_docx::read(&bytes).map_err(|e| format!("{e:?}"))?;
                let opts = wordcraft_layout::LayoutOptions { view: wordcraft_layout::ViewMode::Print, ..Default::default() };
                let layout = wordcraft_layout::layout(&doc, &mut wordcraft_layout::LayoutCache::new(), &opts);
                if layout.pages.is_empty() {
                    return Err("no pages".into());
                }
                Ok(Doc::Word { doc: Box::new(doc), pages: layout.pages })
            }
            "pptx" | "pptm" | "ppsx" | "ppsm" | "potx" | "potm" => {
                let mut p = deckcraft_pptx::import(&bytes).map_err(|e| format!("{e:?}"))?;
                deckcraft_format::repair(&mut p);
                if p.slides.is_empty() {
                    return Err("no slides".into());
                }
                Ok(Doc::Deck(Box::new(p)))
            }
            "xlsx" | "xlsm" | "xltx" | "xltm" => Ok(Doc::Sheet(Box::new(sheet::Book::open(&bytes)?))),
            e => Err(format!("not an Office document: .{e}")),
        }
    }

    /// 한 쪽의 크기 (포인트). 스크롤하면서 그릴 때마다 모든 쪽의 크기를 모으지 않는다
    fn page_size(&self, index: usize) -> Option<(f32, f32)> {
        match self {
            Doc::Word { pages, .. } => pages.get(index).map(|p| (p.w, p.h)),
            Doc::Deck(p) => p.slides.get(index).map(|_| (p.slide_size.width as f32, p.slide_size.height as f32)),
            // 시트는 픽셀(DIP)로 잰다
            Doc::Sheet(b) => b.page_size(index).map(|(w, h)| (w / PT_TO_DIP, h / PT_TO_DIP)),
        }
    }

    fn sizes(&self) -> impl Iterator<Item = (f32, f32)> {
        (0..).map_while(|index| self.page_size(index))
    }

    /// 한 쪽을 긴 변 px로 그린다: (가로, 세로, 미리 곱한 RGBA)
    fn render(&self, index: usize, px: u32) -> Option<(u32, u32, Vec<u8>)> {
        let (w, h) = self.page_size(index)?;
        let longest = w.max(h);
        if !(longest.is_finite() && longest > 0.0) {
            return None;
        }
        let px = px.clamp(16, MAX_PX) as f32;
        match self {
            Doc::Word { doc, pages } => {
                let r = wordcraft_render::render_page(doc, &pages[index], px / longest, &wordcraft_render::RenderOptions::default());
                Some((r.width, r.height, r.pixels))
            }
            Doc::Deck(p) => {
                let opts = deckcraft_render::RenderOpts { scale: (px / longest) as f64, ..Default::default() };
                let r = deckcraft_render::render_slide(p, index, &opts);
                Some((r.width, r.height, r.pixels))
            }
            Doc::Sheet(b) => b.render(index, px),
        }
    }
}

fn ext(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// 미리 곱한 RGBA를 흰 바탕에 얹은 BGRA로 (그대로 불투명)
fn to_bgra_on_white(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let fill = 255 - px[3];
        let (r, g, b) = (px[0].saturating_add(fill), px[1].saturating_add(fill), px[2].saturating_add(fill));
        px[0] = b;
        px[1] = g;
        px[2] = r;
        px[3] = 255;
    }
}

/// 마지막으로 읽은 문서 (경로, 고친 때, 크기로 알아본다)
struct Cache {
    key: Option<(String, Option<std::time::SystemTime>, u64)>,
    doc: Option<Doc>,
}

impl Cache {
    fn get(&mut self, path: &str) -> Result<&Doc, String> {
        let md = std::fs::metadata(path).map_err(|e| e.to_string())?;
        let key = (path.to_string(), md.modified().ok(), md.len());
        if self.key.as_ref() != Some(&key) || self.doc.is_none() {
            self.doc = None;
            self.key = None;
            let doc = catch(|| Doc::open(path))??;
            self.doc = Some(doc);
            self.key = Some(key);
        }
        Ok(self.doc.as_ref().expect("just set"))
    }
}

/// 문서 하나를 다루다 난 패닉은 그 요청의 실패로
fn catch<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|e| {
        e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into())
    })
}

fn reply(out: &mut impl Write, cache: &mut Cache, line: &str) -> std::io::Result<()> {
    let f: Vec<&str> = line.split('\t').collect();
    match f.as_slice() {
        ["info", path] => match cache.get(path) {
            Ok(doc) => {
                let sizes: Vec<String> = doc.sizes().map(|(w, h)| format!("{} {}", w * PT_TO_DIP, h * PT_TO_DIP)).collect();
                let drawings = if matches!(doc, Doc::Sheet(b) if b.drawings) { "\tdrawings" } else { "" };
                writeln!(out, "ok\t{}{drawings}", sizes.join(";"))
            }
            Err(e) => writeln!(out, "err\t{}", one_line(&e)),
        },
        ["page", path, index, px] => {
            let (Ok(index), Ok(px)) = (index.parse::<usize>(), px.parse::<u32>()) else { return writeln!(out, "err\tbad request") };
            let drawn = cache.get(path).and_then(|doc| catch(|| doc.render(index, px)));
            match drawn {
                Ok(Some((w, h, mut pixels))) if w > 0 && h > 0 && pixels.len() == w as usize * h as usize * 4 => {
                    to_bgra_on_white(&mut pixels);
                    writeln!(out, "img\t{w}\t{h}")?;
                    out.write_all(&pixels)
                }
                Ok(_) => writeln!(out, "err\tnothing drawn"),
                Err(e) => writeln!(out, "err\t{}", one_line(&e)),
            }
        }
        ["drop"] => {
            cache.doc = None;
            cache.key = None;
            writeln!(out, "ok")
        }
        _ => writeln!(out, "err\tunknown request"),
    }
}

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n', '\t'], " ")
}

#[cfg(windows)]
fn main() {
    use std::io::BufRead;
    let out = protocol_out();
    // 시스템 글꼴 목록을 뒤에서 미리 읽는다: 첫 문서를 그릴 때 기다리지 않게 (Word·PowerPoint 쪽이 따로 가진다)
    wordcraft_fonts::FontDb::global().scan_in_background();
    deckcraft_fonts::FontDb::global().scan_in_background();
    // 패닉 메시지가 화면이나 응답 사이에 섞이지 않게 (요청마다 받아서 err로 돌려준다)
    std::panic::set_hook(Box::new(|_| {}));
    let mut out = std::io::BufWriter::new(out);
    let mut cache = Cache { key: None, doc: None };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if reply(&mut out, &mut cache, line.trim_end_matches('\r')).and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

/// 응답은 받은 표준 출력으로만 쓴다. 표준 출력 자리는 표준 오류로 돌려,
/// 문서 라이브러리 안에서 어쩌다 찍는 글이 응답 사이에 끼지 않게 한다
#[cfg(windows)]
fn protocol_out() -> std::fs::File {
    use std::os::windows::io::{FromRawHandle, RawHandle};
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n: u32) -> RawHandle;
        fn SetStdHandle(n: u32, h: RawHandle) -> i32;
    }
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        SetStdHandle(STD_OUTPUT_HANDLE, GetStdHandle(STD_ERROR_HANDLE));
        std::fs::File::from_raw_handle(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_request_uses_the_same_size_as_the_info_list() {
        let mut deck = deckcraft_model::defaults::blank_presentation(deckcraft_model::Size::new(960.0, 540.0), Default::default(), true);
        deck.slides.push(deck.slides[0].clone());
        let doc = Doc::Deck(Box::new(deck));
        assert_eq!(doc.sizes().collect::<Vec<_>>(), [(960.0, 540.0); 2]);
        assert_eq!(doc.page_size(1), Some((960.0, 540.0)));
        assert_eq!(doc.page_size(2), None);
        assert!(doc.render(usize::MAX, 256).is_none());
    }

    #[test]
    fn premultiplied_rgba_lands_on_white_as_bgra() {
        // 불투명 빨강, 반투명 파랑(미리 곱함), 완전 투명
        let mut px = vec![255, 0, 0, 255, 0, 0, 128, 128, 0, 0, 0, 0];
        to_bgra_on_white(&mut px);
        assert_eq!(px, vec![0, 0, 255, 255, 255, 127, 127, 255, 255, 255, 255, 255]);
    }

    #[test]
    fn rejects_other_files() {
        assert!(Doc::open("C:\\없는 폴더\\메모.txt").is_err());
        let mut out = Vec::new();
        let mut cache = Cache { key: None, doc: None };
        reply(&mut out, &mut cache, "page\tx.docx\tone\t100").unwrap();
        assert_eq!(out, b"err\tbad request\n");
    }

    #[test]
    fn drop_lets_the_document_go() {
        let mut out = Vec::new();
        let mut cache = Cache { key: Some(("x.docx".into(), None, 1)), doc: None };
        reply(&mut out, &mut cache, "drop").unwrap();
        assert_eq!(out, b"ok\n");
        assert!(cache.key.is_none() && cache.doc.is_none());
    }
}
