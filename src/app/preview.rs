//! 오른쪽 미리 보기 창 (Alt+P). 활성 패널에서 선택한 항목을 보여 준다.
//! 그림·글 파일을 고르면 저절로 뜨는 작은 카드는 preview_card.rs (이 창이 열려 있으면 카드는 뜨지 않는다).
//! 사진은 셸 썸네일, 텍스트는 앞부분, 그 밖은 Windows 미리 보기 처리기(PDF·Office 등. 엑셀 처리기는 매크로 통합 문서(xlsm)를 받지 않는다),
//! 처리기가 없으면 셸 썸네일(동영상 장면, 음악 앨범 그림 등), 그것도 없으면 큰 아이콘과 정보.
//! 한글 문서는 안에 든 미리 보기 그림(없으면 미리 보기 글), SVG는 직접 그린다 (thumbs.rs). 바로 가기는 가리키는 파일을 본다.
//! 머리의 핀으로 파일을 고정하면 선택을 바꿔도 그 파일을 계속 보여 준다. 고정한 파일은 파일 번호로 기억해,
//! 이름이 바뀌거나 옮겨지면 새 경로를 따라가고 지워지면 고정을 푼다 (확인은 뒤에서).
//! 미리 보기 처리기는 다른 프로세스(prevhost)에서 돈다. 열기·크기 맞추기·닫기는 따로 도는 일꾼 스레드가 해서,
//! 큰 엑셀·PDF를 처리기가 오래 읽어도 창은 멈추지 않는다. 처리기가 다 그리기 전까지는 '불러오는 중…'을 보인다.
//! Space로 뜨는 훑어보기 창(quick_look.rs)도 같은 Preview를 하나 더 가지고 여기의 읽기·그리기를 쓴다 (Spot으로 가른다).
//! 처리기는 한 번에 하나라서, 훑어보기가 처리기를 쓰는 동안 이 창의 처리기는 내려 둔다.
//! 훑어보기의 PDF는 처리기 대신 사카두가 모든 쪽을 직접 그려 스크롤로 본다 (Windows.Data.Pdf, 보이는 쪽만 thumbs.rs에서).
//! 훑어보기의 동영상·소리는 바로 튼다 (Media Foundation, media.rs).
//! 훑어보기의 Word·PowerPoint는 옆의 도우미(sakadu-office.exe, office.rs)가 그린 쪽을 PDF처럼 늘어놓는다.
//! 도우미가 없거나 읽지 못한 문서는 처리기로 본다.

use super::*;
use crate::thumbs::Request;
use crate::WM_APP_PREVIEW;
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory, WICDecodeMetadataCacheOnDemand};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CLSIDFromString, CoCreateInstance, STGM_READ, STGM_SHARE_DENY_NONE};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::{
    ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW, IInitializeWithItem, IPreviewHandler, IPreviewHandlerVisuals,
    IShellItem, SHCreateItemFromParsingName, SHCreateStreamOnFileEx,
};
use windows::core::{GUID, Interface, PWSTR};

pub(super) const PREVIEW_W: f32 = 340.0;
pub(super) const TIMER_PREVIEW: usize = 30;
/// 머리: 아이콘, 이름과 그 아래 종류·크기, 오른쪽에 고정·열기 단추 (자동 미리 보기 카드의 아래 줄과 같은 구성).
/// 그림 크기·수정한 날짜·위치는 이름에 마우스를 올리면 말풍선으로 보인다
const HEAD_H: f32 = 56.0;
const BTN: f32 = 28.0;
const G_OPEN: u16 = 0xE8A7;
/// 정보 카드의 그림 크기(DIP)
const INFO_IMG: f32 = 128.0;
/// 이 크기 이하면 확장자를 몰라도 텍스트인지 열어 본다
const SNIFF_MAX: u64 = 2 * 1024 * 1024;
const TEXT_READ: u64 = 64 * 1024;
const TEXT_LINES: usize = 600;

pub(super) use sakadu::ui::preview_card::{IMAGE_EXTS, TEXT_EXTS};

/// 셸이 그리지 못해 사카두가 직접 그리는 그림 형식 (thumbs.rs): SVG, 한글 문서의 미리 보기 그림, 포토샵의 합친 그림, 일러스트레이터 안의 PDF
pub(super) const DRAWN_EXTS: &[&str] = &["svg", "hwp", "psd", "psb", "ai"];

/// 미리 보기가 놓인 곳: 오른쪽 미리 보기 창(Alt+P), 따로 뜬 훑어보기 창(Space, quick_look.rs)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Spot {
    Pane,
    Quick,
}

#[derive(Clone)]
pub(super) struct Target {
    pub(super) path: String,
    pub(super) name: String,
    pub(super) kind: Kind,
    pub(super) size: u64,
    pub(super) modified: u64,
    pub(super) type_name: String,
    pub(super) icon: i32,
}

enum Content {
    /// 고른 직후 잠깐 기다리는 중 (키를 누르고 있을 때 하나하나 열지 않도록)
    Waiting,
    Image,
    /// 셸 썸네일만 (동영상 장면, 음악 앨범 그림 등): 없으면 큰 아이콘 대신 '미리 볼 수 없어요'
    Thumb,
    Text(String),
    /// html을 Edge로 찍은 화면 (page.rs). 찍지 못하면 글로 바꾼다
    Page,
    Handler(GUID),
    Info,
    /// 인터넷에서 받은 파일이라 미리 보기 처리기로 열지 않았다
    Blocked,
    /// PDF 여러 쪽 (훑어보기): 쪽 크기를 먼저 읽고, 보이는 쪽만 그림으로 받는다
    Pdf(PdfView),
    /// 동영상·소리 (훑어보기): 재생 스레드가 튼다 (media.rs). 버리면 멈춘다
    Media(media::Player),
}

pub(super) struct PdfView {
    /// 쪽마다 가로×세로 (DIP)
    pages: Vec<(f32, f32)>,
    /// 쪽마다 마지막으로 그린 그림 키: 창 크기를 바꿔 새 크기의 그림을 기다리는 동안 이것을 늘려 그린다
    shown: HashMap<usize, String>,
    /// 지난번에 쪽을 늘어놓은 폭 (DIP): 폭이 바뀌면 보던 자리를 같은 비율로 옮긴다
    width: f32,
}

/// PDF 쪽을 늘어놓을 때 바탕 가장자리와 쪽 사이의 여백 (DIP)
const PDF_PAD: f32 = 12.0;
const PDF_GAP: f32 = 12.0;
/// 쪽 그림의 긴 변 상한 (아주 길쭉한 쪽은 이보다 작게 그려 늘인다)
const PDF_PX_MAX: u32 = 6000;
/// 쪽마다 (위, 높이): 폭 w에 맞춰 위에서부터 쌓는다 (바탕 위쪽 기준, 스크롤 전). 둘째 값은 아래 여백까지 친 전체 높이
fn pdf_rows(pages: &[(f32, f32)], w: f32) -> (Vec<(f32, f32)>, f32) {
    let mut y = PDF_PAD;
    let rows = pages
        .iter()
        .map(|&(pw, ph)| {
            let h = w * ph / pw;
            let row = (y, h);
            y += h + PDF_GAP;
            row
        })
        .collect();
    (rows, y - PDF_GAP + PDF_PAD)
}

/// 쪽 그림의 폭(픽셀): 창 폭에 맞추되 64픽셀 단위로 끊어, 창 크기를 조금 바꿀 때마다 다시 그리지 않게 한다
fn pdf_width_px(w: f32, scale: f32) -> u32 {
    (((w * scale) / 64.0).round().max(4.0) * 64.0) as u32
}

/// 쪽 그림 하나의 픽셀 몫: 한꺼번에 보일 수 있는 쪽들과 미리 만드는 한 쪽이 그림 캐시에 함께 들어가야
/// 새 쪽이 들어올 때 보이는 쪽이 밀려나 다시 그리기를 되풀이하지 않는다 (아주 큰 창에서는 조금 늘여 그린다).
/// 보일 수 있는 쪽 수는 가장 낮은 쪽으로 어림하고, 쪽 크기를 어림하며 생기는 끝수 몫으로 2%를 남긴다
fn pdf_share(rows: &[(f32, f32)], view_h: f32) -> u64 {
    let shortest = rows.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
    let at_once = (view_h / (shortest + PDF_GAP)).ceil().max(1.0) as u64 + 1;
    crate::gfx::MAX_THUMB_PIXELS / 50 * 49 / (at_once + 1)
}

/// 쪽 그림을 요청할 긴 변 픽셀 (폭이 wpx가 되게, 픽셀 수는 share까지)
fn pdf_px((pw, ph): (f32, f32), wpx: u32, share: u64) -> u32 {
    let ratio = pw.max(ph) / pw.min(ph);
    let long = if ph > pw { wpx as f32 * ratio } else { wpx as f32 };
    let cap = (share as f32 * ratio).sqrt();
    (long.min(cap).round() as u32).clamp(16, PDF_PX_MAX)
}

/// 그 긴 변으로 그린 쪽 그림의 픽셀 수 (어림)
fn pdf_pixels(size: (f32, f32), px: u32) -> u64 {
    let ratio = size.0.max(size.1) / size.0.min(size.1);
    (px as f64 * px as f64 / ratio as f64) as u64
}

/// 고정해 둔 파일. 선택을 바꿔도 target을 바꾸지 않는다
struct Pin {
    /// (볼륨, 파일 번호). 고정한 직후 뒤에서 읽어 채운다. 번호로 다시 열 수 있는 것은 같은 NTFS 드라이브 안뿐이라,
    /// 다른 드라이브로 옮기거나 공유 폴더·FAT USB에서 이름을 바꾸면 찾지 못하고 고정이 풀린다
    id: Option<(u32, u64)>,
    /// 늦게 도착한 이전 확인 결과를 버리기 위한 순번 (고정할 때마다 바뀐다)
    round: u64,
    /// 뒤에서 확인하는 중이면 true. 그사이 다시 확인할 일이 생기면 again
    busy: bool,
    again: bool,
}

pub(super) struct Preview {
    pub(super) target: Option<Target>,
    pin: Option<Pin>,
    /// 그림 파일의 가로×세로 (픽셀). 뒤에서 읽어 채운다
    pub(super) dims: Option<(u32, u32)>,
    content: Content,
    /// 늦게 도착한 이전 결과를 버리기 위한 순번
    seq: u64,
    scroll: f32,
    layout: Option<(f32, IDWriteTextLayout)>,
    /// 처리기 창(호스트)을 둔 자리(클라이언트 픽셀). 처리기를 쓰지 않으면 None
    host_rect: Option<RECT>,
    /// 처리기가 다 열려 그렸다. 그 전에는 호스트 창을 숨기고 '불러오는 중…'을 보인다
    handler_ready: bool,
    /// 호스트 창을 보이고 있다
    host_shown: bool,
    /// 지금 대상을 읽기 시작한 때 ('불러오는 중…'은 0.3초가 지나야 보인다)
    since: std::time::Instant,
    /// 내용을 읽을 경로: 바로 가기면 가리키는 파일, 아니면 None(대상 그대로)
    source: Option<String>,
    /// source의 수정 시각 (그림 캐시 키에 쓴다). source가 없으면 쓰지 않는다
    source_modified: u64,
}

impl Preview {
    pub(super) fn new() -> Preview {
        Preview {
            target: None,
            pin: None,
            dims: None,
            content: Content::Waiting,
            seq: next_seq(),
            scroll: 0.0,
            layout: None,
            host_rect: None,
            handler_ready: false,
            host_shown: false,
            since: std::time::Instant::now(),
            source: None,
            source_modified: 0,
        }
    }

    /// 처음부터 다시 읽는다: 늦게 온 앞선 결과를 버리고(seq) 내용·스크롤·배치를 비운다
    fn restart(&mut self) {
        self.seq = next_seq();
        self.since = std::time::Instant::now();
        self.content = Content::Waiting;
        self.scroll = 0.0;
        self.layout = None;
        self.dims = None;
    }

    /// 그림을 읽는 파일(바로 가기면 가리키는 파일)의 수정 시각
    fn content_modified(&self, t: &Target) -> u64 {
        if self.source.is_some() { self.source_modified } else { t.modified }
    }

    /// 쪽 크기를 읽은 PDF·Office 문서면 쪽 수 (훑어보기 머리에 적는다)
    pub(super) fn pdf_page_count(&self) -> Option<usize> {
        match &self.content {
            Content::Pdf(v) => Some(v.pages.len()),
            _ => None,
        }
    }

    /// 트는 동영상·소리 (훑어보기)
    pub(super) fn player(&self) -> Option<&media::Player> {
        match &self.content {
            Content::Media(p) => Some(p),
            _ => None,
        }
    }
}

/// 뒤에서 읽은 미리 보기 결과 (WM_APP_PREVIEW)
pub enum PreviewMsg {
    /// 텍스트 파일 앞부분. 이진 파일이면 None
    Text { seq: u64, text: Option<String> },
    /// 그림 파일의 가로×세로
    Dims { seq: u64, dims: (u32, u32) },
    /// 미리 보기 처리기로 열기 전에 확인한 인터넷 표시 (Mark of the Web)
    Zone { seq: u64, clsid: GUID, internet: bool },
    /// 고정한 파일의 지금 자리. 찾지 못했으면(지워짐·휴지통) None
    Pin { round: u64, found: Option<Found> },
    /// 한글 문서에 미리 보기 그림이 있다 (없으면 Text로 미리 보기 글을 보낸다)
    HwpImage { seq: u64 },
    /// 미리 보기 처리기가 열려 그렸다 / 열지 못했다 (일꾼 스레드에서)
    HandlerReady { seq: u64 },
    HandlerFailed { seq: u64 },
    /// PDF 쪽마다의 크기 (훑어보기). 열지 못했으면 None
    PdfPages { seq: u64, pages: Option<Vec<(f32, f32)>> },
    /// 움직이는 gif의 프레임 (gif.rs). 움직이지 않을 gif면 None
    Gif { key: String, frames: Option<crate::thumbs::GifFrames> },
    /// 바로 가기를 풀었다 (spawn_link). 따라가지 않을 바로 가기면 None
    Link { seq: u64, target: Option<LinkTarget> },
}

/// 바로 가기가 가리키는 파일
pub struct LinkTarget {
    path: String,
    /// (크기, 수정 시각). 읽지 못하면 None (바로 가기 자신의 것을 쓴다)
    meta: Option<(u64, u64)>,
}

pub struct Found {
    path: String,
    id: Option<(u32, u64)>,
    size: u64,
    modified: u64,
    dir: bool,
}

/// 뒤에서 읽은 결과가 지금 것인지 가리는 순번. 미리 보기를 닫았다 다시 열어도 되풀이되지 않게 앱 전체에서 하나씩 늘린다
/// (닫기 전에 시작한 읽기·확인이 늦게 도착해 새 대상에 붙지 않게)
pub(super) fn next_seq() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// 휴지통이나, 열린 채 지워져 사라지기를 기다리는 곳($Extend\$Deleted). 파일 번호로 찾았더니 여기 있으면 지운 것으로 본다
fn in_trash(path: &str) -> bool {
    let p = path.to_lowercase();
    p.contains("\\$recycle.bin\\") || p.contains("\\$extend\\")
}

/// 고정한 파일이 지금 어디 있는지 뒤에서 확인한다.
/// 같은 경로에 파일이 있으면 그 경로를 지킨다: 저장할 때 원본을 백업 이름(notes.txt~ 등)으로 바꾸고 새로 쓰는 프로그램은
/// 번호가 바뀌지만 사용자에게는 같은 파일이다. 경로가 비었을 때만 번호로 옮겨 간 곳을 찾는다
fn spawn_pin_check(hwnd: HWND, round: u64, path: String, id: Option<(u32, u64)>) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, false, move || {
        use std::os::windows::fs::MetadataExt;
        let at = match (crate::undo::file_id(&path), id) {
            (Some(_), _) => Some(path),
            (None, Some(want)) => crate::undo::path_of_file_id(&path, want).filter(|p| !in_trash(p)),
            (None, None) => None,
        };
        let found = at.and_then(|p| {
            let md = std::fs::metadata(&p).ok()?;
            Some(Found { id: crate::undo::file_id(&p), size: md.file_size(), modified: md.last_write_time(), dir: md.is_dir(), path: p })
        });
        Some(PreviewMsg::Pin { round, found })
    });
}

/// 바로 가기(.lnk)가 가리키는 파일을 뒤에서 푼다 (링크에 적힌 대상을 읽는다. 대상이 폴더면 따라가지 않는다).
/// 받은 바로 가기나 이 PC의 고정 디스크 밖을 가리키는 것은 따라가지 않는다: 고르기만 해도 적힌 서버에 접속하게 된다
fn spawn_link(hwnd: HWND, seq: u64, path: String) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, true, move || {
        let target = crate::origin::trusted(&path)
            .then(|| shell::shortcut_target(&path))
            .flatten()
            .filter(|(target, dir)| !dir && crate::origin::on_fixed_disk(target))
            .map(|(target, _)| {
                let meta = std::fs::metadata(&target).ok().map(|md| (md.len(), std::os::windows::fs::MetadataExt::last_write_time(&md)));
                LinkTarget { path: target, meta }
            });
        Some(PreviewMsg::Link { seq, target })
    });
}

/// 그림 파일의 가로×세로를 뒤에서 읽는다 (WIC가 머리만 읽는다). 읽지 못하면 보내지 않는다
fn spawn_dims(hwnd: HWND, seq: u64, path: String) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, true, move || {
        let dims = unsafe {
            CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok().and_then(|f| {
                let frame = f.CreateDecoderFromFilename(&HSTRING::from(path.as_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
                let (mut w, mut h) = (0u32, 0u32);
                frame.GetSize(&mut w, &mut h).ok()?;
                (w > 0 && h > 0).then_some((w, h))
            })
        };
        dims.map(|dims| PreviewMsg::Dims { seq, dims })
    });
}

/// PDF 쪽마다의 크기를 뒤에서 읽는다 (PDF 프로세스를 한 번 띄운다)
fn spawn_pdf_pages(hwnd: HWND, seq: u64, path: String) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, false, move || {
        let pages = crate::thumbs::pdf_pages(&path);
        Some(PreviewMsg::PdfPages { seq, pages })
    });
}

/// Office 문서의 쪽마다의 크기를 도우미에게 뒤에서 받는다. 읽지 못하면 처리기가 있으면 처리기로, 없으면 셸 썸네일로.
/// Office 문서 꼴(zip, 암호를 건 문서는 OLE 복합 파일)이 아니면 처리기에도 넘기지 않는다: 워드 처리기는 그런 파일에서 멈춘 채로 있다
fn spawn_office_pages(hwnd: HWND, seq: u64, path: String, clsid: Option<GUID>) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, false, move || {
        // 엑셀 문서의 그림·차트·도형은 도우미가 그리지 않는다: 미리 보기 처리기가 있으면 그쪽으로
        let pages = crate::office::pages(&path).filter(|i| !(i.drawings && clsid.is_some())).map(|i| i.sizes);
        let clsid = clsid.filter(|_| pages.is_none() && crate::office::looks_like_office(&path));
        let msg = match (pages, clsid) {
            (Some(pages), _) => PreviewMsg::PdfPages { seq, pages: Some(pages) },
            (None, Some(clsid)) => PreviewMsg::Zone { seq, clsid, internet: crate::origin::from_internet(&path) },
            (None, None) => PreviewMsg::PdfPages { seq, pages: None },
        };
        Some(msg)
    });
}

/// 머리의 단추: (고정, 기본 앱으로 열기)
fn head_buttons(pr: R) -> (R, R) {
    let t = pr.t + (HEAD_H - BTN) / 2.0;
    let open = R::new(pr.r - 12.0 - BTN, t, pr.r - 12.0, t + BTN);
    let pin = R::new(open.l - 4.0 - BTN, open.t, open.l - 4.0, open.b);
    (pin, open)
}

/// 머리의 글자 자리: (이름, 그 아래 종류·크기)
fn head_text(pr: R) -> (R, R) {
    let (pin, _) = head_buttons(pr);
    let (l, r) = (pr.l + 40.0, pin.l - 8.0);
    (R::new(l, pr.t + 10.0, r, pr.t + 30.0), R::new(l, pr.t + 30.0, r, pr.t + 46.0))
}

/// 그림 파일 확장자인지 (즐겨찾기 카드의 작은 그림)
pub(super) fn is_image_ext(ext: &str) -> bool {
    IMAGE_EXTS.contains(&ext)
}

/// 확장자에 등록된 셸 확장(iid 종류)의 CLSID
fn shell_extension(ext: &str, iid: PCWSTR) -> Option<GUID> {
    if ext.is_empty() {
        return None;
    }
    let mut buf = [0u16; 64];
    let mut len = buf.len() as u32;
    unsafe {
        AssocQueryStringW(ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, &HSTRING::from(format!(".{ext}")), iid, Some(PWSTR(buf.as_mut_ptr())), &mut len)
            .ok()
            .ok()?;
        CLSIDFromString(&HSTRING::from(util::from_wide(&buf))).ok()
    }
}

/// 확장자에 등록된 미리 보기 처리기.
/// (엑셀 처리기는 매크로 통합 문서를 경로·내용·확장자를 바꾼 복사본 어느 쪽으로 넘겨도 받지 않아, 같은 형식의 처리기로 대신 보지 않는다)
fn handler_for(ext: &str) -> Option<GUID> {
    shell_extension(ext, w!("{8895b1c6-b41f-4c1c-a562-0d564250836f}"))
}

/// 셸 썸네일을 만들 수 있는 형식인지 (문서 첫 장, 동영상 장면, 음악 앨범 그림 등). 바로 가기·실행 파일은 뺀다 (아이콘이 나온다)
pub(super) fn thumb_provider(ext: &str) -> bool {
    !matches!(ext, "" | "lnk" | "url" | "exe" | "dll" | "msi" | "appref-ms" | "ico" | "cur")
        && shell_extension(ext, w!("{e357fccd-a995-4576-b01f-234630154e96}")).is_some()
}

/// 텍스트 파일 앞부분을 글자로. 이진 파일이면 None
pub fn decode_text(b: &[u8]) -> Option<String> {
    let utf16 = |b: &[u8], be: bool| {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    let s = if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        utf16(rest, false)
    } else if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        utf16(rest, true)
    } else if b[..b.len().min(8192)].contains(&0) {
        return None;
    } else {
        match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            // 읽기를 자른 자리가 글자 중간이면 그 앞까지
            Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
            Err(_) => ansi(b),
        }
    };
    Some(tidy_text(&s))
}

/// 미리 보기에 보일 글: 앞쪽 줄만, 줄마다 앞쪽 TEXT_LINE_CHARS자만, 탭은 칸 넷으로.
/// 줄 길이를 묶지 않으면 줄바꿈 없는 긴 글(수백만 자)을 그리느라 창이 멈췄다
fn tidy_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len().min(48 * 1024));
    for line in s.lines().take(TEXT_LINES) {
        let line: String = line.chars().take(TEXT_LINE_CHARS).collect();
        out.push_str(&line.replace('\t', "    "));
        out.push('\n');
    }
    out
}

/// 미리 보기 글 한 줄의 상한 (넘는 부분은 보이지 않는다: 창이 그보다 넓지 않다)
const TEXT_LINE_CHARS: usize = 2000;

/// 한글 문서: 미리 보기 그림이 있으면 그림으로, 없으면 미리 보기 글로
fn spawn_hwp(hwnd: HWND, seq: u64, path: String) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, true, move || {
        let msg = if crate::thumbs::hwp_has_image(&path) {
            PreviewMsg::HwpImage { seq }
        } else {
            PreviewMsg::Text { seq, text: crate::thumbs::hwp_text(&path).map(|s| tidy_text(&s)) }
        };
        Some(msg)
    });
}

/// UTF-8이 아닌 옛 한글 파일(CP949 등)은 시스템 코드 페이지로
fn ansi(b: &[u8]) -> String {
    use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
    unsafe {
        let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, None);
        if n <= 0 {
            return String::from_utf8_lossy(b).into_owned();
        }
        let mut w = vec![0u16; n as usize];
        MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut w));
        String::from_utf16_lossy(&w)
    }
}

pub(super) fn spawn_text(hwnd: HWND, seq: u64, path: String) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, false, move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let text = std::fs::File::open(&path).and_then(|f| f.take(TEXT_READ).read_to_end(&mut buf)).ok().and_then(|_| decode_text(&buf));
        Some(PreviewMsg::Text { seq, text })
    });
}

/// 압축 파일 안의 맨 위 항목을 글로 보인다 (폴더 먼저). 셸이 읽지 못하는 압축 파일은 정보만
fn spawn_archive_list(hwnd: HWND, seq: u64, path: String) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, true, move || {
        let text = crate::archive::opens_as_folder(&path).then(|| crate::archive::list(&path, &path).ok()).flatten().map(|v| sakadu::archive_path::archive_text(&v));
        Some(PreviewMsg::Text { seq, text })
    });
}

/// 미리 보기 처리기로 열기 전에 인터넷 표시를 뒤에서 확인한다 (네트워크 경로라도 창이 멈추지 않게)
fn spawn_zone(hwnd: HWND, seq: u64, path: String, clsid: GUID) {
    shell::spawn_post(hwnd, WM_APP_PREVIEW, false, move || {
        let internet = crate::origin::from_internet(&path);
        Some(PreviewMsg::Zone { seq, clsid, internet })
    });
}

/// 그림 요청 크기를 단계로 맞춰, 창 크기를 바꾸는 동안 매번 새로 만들지 않게 한다
pub(super) fn image_px(longest_dip: f32, scale: f32) -> u32 {
    image_px_up_to(longest_dip, scale, 1536)
}

/// 훑어보기 창은 화면의 큰 부분을 차지하니 더 크게 받는다. 셸 썸네일 캐시의 가장 큰 크기(2560)까지
fn image_px_up_to(longest_dip: f32, scale: f32, max: u32) -> u32 {
    (((longest_dip * scale) / 256.0).ceil() as u32 * 256).clamp(256, max)
}

const QUICK_MAX_PX: u32 = 2560;

/// 그 곳의 처리기 타이머 (고른 직후 잠깐 기다렸다 읽기 시작한다)
fn timer_of(s: Spot) -> usize {
    match s {
        Spot::Pane => TIMER_PREVIEW,
        Spot::Quick => quick_look::TIMER_QUICK,
    }
}

/// 그 곳의 Preview (App을 나눠 빌릴 때)
fn pick<'a>(preview: &'a mut Option<Preview>, quick: &'a mut Option<quick_look::QuickLook>, s: Spot) -> Option<&'a mut Preview> {
    match s {
        Spot::Pane => preview.as_mut(),
        Spot::Quick => quick.as_mut()?.pv.as_mut(),
    }
}

impl App {
    pub(super) fn pv(&self, s: Spot) -> Option<&Preview> {
        match s {
            Spot::Pane => self.preview.as_ref(),
            Spot::Quick => self.quick.as_ref()?.pv.as_ref(),
        }
    }

    fn pv_mut(&mut self, s: Spot) -> Option<&mut Preview> {
        pick(&mut self.preview, &mut self.quick, s)
    }

    /// 내용 자리 (그 창의 DIP)
    fn body_at(&self, s: Spot) -> Option<R> {
        match s {
            Spot::Pane => self.preview_body(),
            Spot::Quick => self.quick_body(),
        }
    }

    /// 그 곳이 그려지는 창의 배율
    fn scale_at(&self, s: Spot) -> f32 {
        match s {
            Spot::Pane => self.scale(),
            Spot::Quick => self.quick_scale(),
        }
    }

    /// 내용 자리에 맞춘 그림 요청 크기
    pub(super) fn px_at(&self, s: Spot, body: R) -> u32 {
        let longest = body.w().max(body.h());
        match s {
            Spot::Pane => image_px(longest, self.scale()),
            Spot::Quick => image_px_up_to(longest, self.quick_scale(), QUICK_MAX_PX),
        }
    }

    fn invalidate_at(&self, s: Spot) {
        match s {
            Spot::Pane => self.invalidate(),
            Spot::Quick => self.invalidate_quick(),
        }
    }

    /// 처리기가 그려 넣을 자식 창
    fn host_of(&self, s: Spot) -> Option<HWND> {
        match s {
            Spot::Pane => Some(self.preview_host),
            Spot::Quick => self.quick_host(),
        }
    }

    /// 뒤에서 읽은 결과(순번)가 어느 곳의 것인지
    fn spot_of_seq(&self, seq: u64) -> Option<Spot> {
        [Spot::Quick, Spot::Pane].into_iter().find(|s| self.pv(*s).is_some_and(|pv| pv.seq == seq))
    }

    /// 그 곳이 처리기를 쓰는 중인지
    fn uses_handler(&self, s: Spot) -> bool {
        self.pv(s).is_some_and(|pv| matches!(pv.content, Content::Handler(_)))
    }
    pub(super) fn preview_w(&self) -> f32 {
        PREVIEW_W.min(self.w * 0.4)
    }

    pub(super) fn preview_rect(&self) -> Option<R> {
        self.preview.as_ref()?;
        // 칸과 같은 자리 안에서: 레일과 고정한 패널을 뺀 곳의 오른쪽 끝
        let (b, r) = (self.body(), self.panes_right());
        Some(R::new(r - self.preview_w(), b.t, r, (b.b - MARGIN).max(b.t + 100.0)))
    }

    /// 머리(아이콘·이름·종류) 아래 전부
    fn preview_body(&self) -> Option<R> {
        self.preview_rect().map(|pr| {
            let t = pr.t + HEAD_H;
            R::new(pr.l + 16.0, t, pr.r - 16.0, (pr.b - 16.0).max(t + 40.0))
        })
    }

    pub(super) fn toggle_preview(&mut self) {
        if self.preview.take().is_some() {
            unsafe {
                let _ = ShowWindow(self.preview_host, SW_HIDE);
            }
            self.pending.push(Deferred::PreviewSync);
        } else {
            self.preview = Some(Preview::new());
        }
        self.clamp_all();
        self.layout_edits();
        self.invalidate();
    }

    /// 그리기 전에: 대상이 바뀌었으면 새로 읽을 준비, 처리기 창 자리 맞추기
    pub(super) fn sync_preview(&mut self) {
        let Some(pinned) = self.preview.as_ref().map(|pv| pv.pin.is_some()) else { return };
        // 고정했으면 선택을 따라가지 않는다
        let target = if pinned { None } else { self.preview_target() };
        let changed = self.retarget(Spot::Pane, target);
        // 설정 화면이 덮고 있거나 훑어보기가 떠 있는 동안은 처리기를 내린다 (처리기는 하나뿐이라, 훑어보기가 파일을 옮겨 다닐 때
        // 이 창이 그사이 처리기를 가져갔다 뺏기지 않게 훑어보기를 닫을 때까지 내려 둔다).
        // 명령 메뉴·보기 메뉴는 이 창 안에 그리므로 위에 놓인 처리기 창(자식 창)이 가리고 클릭을 가로챈다.
        // 그동안은 숨기기만 하고 자리(host_rect)는 그대로 두어, 메뉴를 열 때마다 처리기를 내렸다 다시 올리지 않는다
        let park = self.settings.is_some() || self.quick_open();
        let hide = self.cmd.is_some() || self.view_menu.is_some();
        self.sync_host(Spot::Pane, park, hide, changed);
    }

    /// 미리 볼 대상: 검색 패널에서 고르고 있는 결과가 있으면 그것, 아니면 지금 칸의 커서에 있는 고른 항목
    pub(super) fn preview_target(&mut self) -> Option<Target> {
        let p = self.active;
        let search = self.search_preview_pick();
        let App { panes, types, .. } = self;
        let tab = panes[p].tab();
        let from_search = search.map(|(path, name, is_dir, size, modified, type_name, icon)| Target {
            path,
            name,
            kind: if is_dir { Kind::Dir } else { Kind::File },
            size,
            modified,
            type_name,
            icon,
        });
        from_search.or_else(|| {
            tab.entry_at(tab.cursor).filter(|e| e.selected).and_then(|e| {
                let (type_name, icon) = type_info(types, e);
                Some(Target {
                    path: tab.path_of(e)?,
                    name: e.name_string(),
                    kind: e.kind,
                    size: e.size,
                    modified: e.modified,
                    type_name: if e.kind == Kind::Drive { drive_type_label(e.drive_type).to_string() } else { type_name },
                    icon: if e.icon >= 0 { e.icon } else { icon },
                })
            })
        })
    }

    /// 대상이 바뀌었으면 새로 읽을 준비를 하고 잠깐 기다린다 (키를 누르고 있을 때 하나하나 열지 않게). 고정해 두었으면 그대로.
    /// 바뀌었으면 true
    pub(super) fn retarget(&mut self, s: Spot, target: Option<Target>) -> bool {
        let hwnd = self.hwnd;
        let Some(pv) = self.pv_mut(s) else { return false };
        let same = pv.pin.is_some()
            || match (&pv.target, &target) {
                (Some(a), Some(b)) => a.path == b.path && a.modified == b.modified && a.size == b.size,
                (None, None) => true,
                _ => false,
            };
        if same {
            return false;
        }
        pv.target = target;
        pv.restart();
        if pv.target.is_some() {
            set_timer(hwnd, timer_of(s), 120);
        } else {
            kill_timer(hwnd, timer_of(s));
        }
        true
    }

    /// 처리기 창 자리 맞추기: 처리기를 쓸 때만 내용 자리에 두고, 처리기가 다 그렸으면 보인다.
    /// park면 자리를 놓아 처리기를 내리고, hide면 자리는 둔 채 숨기기만 한다. changed: 대상이 바뀌었다
    pub(super) fn sync_host(&mut self, s: Spot, park: bool, hide: bool, changed: bool) {
        let want = match (self.uses_handler(s), park) {
            (true, false) => self.body_at(s).map(|b| {
                let k = self.scale_at(s);
                RECT { left: (b.l * k).round() as i32, top: (b.t * k).round() as i32, right: (b.r * k).round() as i32, bottom: (b.b * k).round() as i32 }
            }),
            _ => None,
        };
        let Some(host) = self.host_of(s) else { return };
        let Some(pv) = self.pv_mut(s) else { return };
        let show = want.is_some() && pv.handler_ready && !hide;
        if want != pv.host_rect || show != pv.host_shown {
            let moved = want != pv.host_rect;
            // 자리를 놓으면 처리기를 내린다(설정 화면 등): 다시 열 때 새 처리기가 준비될 때까지 빈 창을 보이지 않게 한다
            if want.is_none() {
                pv.handler_ready = false;
            }
            pv.host_rect = want;
            pv.host_shown = show;
            unsafe {
                match want {
                    Some(r) => {
                        let vis = if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
                        let _ = SetWindowPos(host, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | vis);
                    }
                    None => {
                        let _ = ShowWindow(host, SW_HIDE);
                    }
                }
            }
            if moved || changed {
                self.pending.push(Deferred::PreviewSync);
            }
        } else if changed {
            self.pending.push(Deferred::PreviewSync);
        }
    }

    /// 잠깐 기다린 뒤: 무엇으로 보여 줄지 정하고 읽기 시작
    pub(super) fn start_preview(&mut self) {
        self.start_preview_at(Spot::Pane);
    }

    pub(super) fn start_preview_at(&mut self, s: Spot) {
        kill_timer(self.hwnd, timer_of(s));
        let hwnd = self.hwnd;
        let App { preview, quick, .. } = self;
        let Some(pv) = pick(preview, quick, s) else { return };
        let Some(t) = pv.target.clone() else { return };
        pv.source = None;
        // 바로 가기는 가리키는 파일을 본다. 풀려면 바로 가기와 대상을 디스크에서 읽어야 해서(잠든 외장 하드면 깨어날 때까지 몇 초)
        // 뒤에서 풀고, 받으면(on_link_read) 이어서 보인다 (#189). 그동안은 '불러오는 중'
        if t.kind == Kind::File && util::ext_lower(&t.name) == "lnk" {
            pv.content = Content::Waiting;
            spawn_link(hwnd, pv.seq, t.path.clone());
            self.invalidate_at(s);
            return;
        }
        self.show_preview(s, t, None);
    }

    /// 뒤에서 푼 바로 가기 (spawn_link): 그사이 고른 것이 바뀌지 않았으면 이어서 보인다
    fn on_link_read(&mut self, seq: u64, link: Option<LinkTarget>) {
        let Some(s) = self.spot_of_seq(seq) else { return };
        let Some(t) = self.pv(s).and_then(|pv| pv.target.clone()) else { return };
        self.show_preview(s, t, link);
        // 다른 뒤 결과처럼 훑어보기 창은 본 창이 그릴 때를 기다리지 않고 처리기 창 자리를 맞춘다 (on_preview_msg)
        if s == Spot::Quick {
            self.sync_quick_host();
        }
    }

    /// 무엇으로 보여 줄지 정하고 읽기 시작한다. link: 바로 가기가 가리키는 파일 (따라가지 않으면 None)
    fn show_preview(&mut self, s: Spot, mut t: Target, link: Option<LinkTarget>) {
        let hwnd = self.hwnd;
        // html 화면을 이 크기로 이미 찍지 못했는지 보려고 그림 크기를 미리 잰다 (그리기와 같은 키)
        let page_px = self.body_at(s).map(|b| self.px_at(s, b));
        // 옮겨 간 직후 본 창을 내려 훑어보기가 숨었으면, 그사이 늦게 여는 재생기는 멈춘 채로 둔다
        let media = media::Opts { muted: self.quick_muted(), play: self.quick_shown() };
        let App { preview, quick, thumb_failed, .. } = self;
        let Some(pv) = pick(preview, quick, s) else { return };
        let mut ext = util::ext_lower(&t.name);
        if let Some(l) = link {
            ext = util::ext_lower(util::file_name(&l.path));
            // 그림 키·크기 판단·압축 파일 여부는 가리키는 파일의 것으로 한다 (바로 가기 자신의 시각이면 대상을 고쳐도 옛 그림이 남는다)
            // pv.target(고른 바로 가기 자신)은 그대로 둔다: 고른 것이 바뀌었는지는 그것과 비교한다
            if let Some((size, modified)) = l.meta {
                t.size = size;
                t.modified = modified;
            }
            pv.source_modified = t.modified;
            t.name = util::file_name(&l.path).to_string();
            pv.source = Some(l.path);
        }
        let path = pv.source.clone().unwrap_or_else(|| t.path.clone());
        let e = ext.as_str();
        // 압축 파일 안의 파일은 정보만 (풀지 않고는 읽을 수 없다)
        pv.content = if t.kind != Kind::File || e == "lnk" || crate::archive::inside(&path) {
            Content::Info
        } else if crate::archive::is_archive_name(&t.name) {
            spawn_archive_list(hwnd, pv.seq, path);
            Content::Waiting
        } else if IMAGE_EXTS.contains(&e) {
            spawn_dims(hwnd, pv.seq, path);
            Content::Image
        } else if e == "hwp" {
            spawn_hwp(hwnd, pv.seq, path);
            Content::Waiting
        } else if DRAWN_EXTS.contains(&e) {
            Content::Image
        } else if crate::page::is_page_ext(e)
            && crate::page::available()
            // 앞서 찍지 못한 html(인터넷에서 받은 파일 등)은 실패가 다시 오지 않으니 처음부터 코드로
            && !page_px.is_some_and(|px| thumb_failed.contains(&thumb_key(&path, t.modified, px, true)))
        {
            Content::Page
        } else if TEXT_EXTS.contains(&e) {
            spawn_text(hwnd, pv.seq, path);
            Content::Waiting
        } else if s == Spot::Quick && e == "pdf" {
            // 훑어보기의 PDF는 처리기(설치된 PDF 앱에 따라 다르다) 대신 직접 그린다. 쪽 크기부터 읽는다
            spawn_pdf_pages(hwnd, pv.seq, path);
            Content::Waiting
        } else if s == Spot::Quick && media::is_media_ext(e) {
            // 훑어보기의 동영상·소리는 바로 튼다 (열지 못하면 on_media가 셸 썸네일로 넘긴다)
            Content::Media(media::Player::start(hwnd, pv.seq, path, media))
        } else if s == Spot::Quick && crate::office::handles(e, t.size) {
            // 훑어보기의 Word·PowerPoint·Excel은 도우미가 쪽마다 그린다. 쪽 크기부터 읽는다 (읽지 못하면 처리기로)
            spawn_office_pages(hwnd, pv.seq, path, handler_for(e));
            Content::Waiting
        } else if let Some(clsid) = handler_for(e) {
            spawn_zone(hwnd, pv.seq, path, clsid);
            Content::Waiting
        } else if thumb_provider(e) {
            Content::Thumb
        } else if t.size <= SNIFF_MAX {
            spawn_text(hwnd, pv.seq, path);
            Content::Waiting
        } else {
            Content::Info
        };
        crate::diag::log(|| format!("preview ({s:?}): {} -> {}", t.name, match pv.content {
            Content::Image => "image",
            Content::Thumb => "thumbnail",
            Content::Page => "page",
            Content::Handler(_) => "handler",
            Content::Info => "info",
            Content::Blocked => "blocked",
            Content::Pdf(_) => "pdf",
            Content::Media(_) => "media",
            _ => "text",
        }));
        self.invalidate_at(s);
    }

    pub(super) fn on_preview_msg(&mut self, m: PreviewMsg) {
        let seq = match m {
            PreviewMsg::Gif { key, frames } => return self.on_gif_frames(key, frames),
            PreviewMsg::Pin { round, found } => return self.on_pin_checked(round, found),
            PreviewMsg::Link { seq, target } => return self.on_link_read(seq, target),
            PreviewMsg::Text { seq, .. }
            | PreviewMsg::Dims { seq, .. }
            | PreviewMsg::Zone { seq, .. }
            | PreviewMsg::HwpImage { seq }
            | PreviewMsg::HandlerReady { seq }
            | PreviewMsg::HandlerFailed { seq }
            | PreviewMsg::PdfPages { seq, .. } => seq,
        };
        // 자동 미리 보기 카드가 읽어 달라고 한 글이면 카드가 받는다
        if let PreviewMsg::Text { seq, text } = &m
            && self.card_text(*seq, text)
        {
            return;
        }
        let Some(s) = self.spot_of_seq(seq) else { return };
        let Some(pv) = self.pv_mut(s) else { return };
        match m {
            PreviewMsg::Text { text, .. } => {
                pv.content = match text {
                    Some(t) => Content::Text(t),
                    None => Content::Info,
                };
                pv.layout = None;
            }
            PreviewMsg::Dims { dims, .. } => pv.dims = Some(dims),
            PreviewMsg::HwpImage { .. } => pv.content = Content::Image,
            PreviewMsg::Zone { clsid, internet, .. } => {
                crate::diag::log(|| format!("preview: mark of the web = {internet}"));
                pv.content = if internet { Content::Blocked } else { Content::Handler(clsid) };
                pv.handler_ready = false;
            }
            PreviewMsg::HandlerReady { .. } => pv.handler_ready = true,
            PreviewMsg::HandlerFailed { .. } => pv.content = Content::Info,
            // 열지 못한 PDF(암호 등)는 셸 썸네일로 (그것도 없으면 '미리 볼 수 없어요')
            PreviewMsg::PdfPages { pages, .. } => {
                crate::diag::log(|| format!("preview ({s:?}): pdf pages = {:?}", pages.as_ref().map(Vec::len)));
                pv.content = match pages {
                    Some(pages) => Content::Pdf(PdfView { pages, shown: HashMap::new(), width: 0.0 }),
                    None => Content::Thumb,
                };
                pv.scroll = 0.0;
            }
            _ => return,
        }
        // 훑어보기 창은 본 창이 그릴 때를 기다리지 않고 처리기 창 자리를 바로 맞춘다
        if s == Spot::Quick {
            self.sync_quick_host();
        }
        self.invalidate_at(s);
    }

    /// 재생 스레드의 알림 (WM_APP_MEDIA): 다시 그리고, 열지 못했으면 셸 썸네일로 넘어간다
    pub(super) fn on_media(&mut self, seq: u64) {
        let seeking = self.quick_seeking();
        let Some(pv) = self.pv_mut(Spot::Quick).filter(|pv| pv.seq == seq) else { return };
        let Content::Media(p) = &pv.content else { return };
        p.ack();
        let st = p.state();
        if !seeking {
            p.settle_scrub(st.time);
        }
        if st.failed {
            crate::diag::log(|| "preview (Quick): media failed -> thumbnail".to_string());
            pv.content = Content::Thumb;
        } else if st.video.is_some() {
            pv.dims = st.video;
        }
        self.invalidate_quick();
    }

    // ---------- 고정 ----------

    /// 핀·칩: 지금 보이는 파일을 고정하거나, 고정을 풀고 다시 선택을 따라간다
    pub(super) fn toggle_preview_pin(&mut self) {
        let Some(pv) = self.preview.as_mut() else { return };
        if pv.pin.take().is_none() {
            if pv.target.is_none() {
                return;
            }
            pv.pin = Some(Pin { id: None, round: next_seq(), busy: false, again: false });
            // 파일 번호를 읽어 둔다 (이름이 바뀌거나 옮겨져도 찾을 수 있게)
            self.preview_pin_check();
        }
        self.invalidate();
    }

    /// 고정해 둔 파일의 경로와 파일 번호 (세션·작업 공간에 저장한다)
    pub(super) fn preview_pin(&self) -> Option<(String, Option<(u32, u64)>)> {
        let pv = self.preview.as_ref()?;
        let pin = pv.pin.as_ref()?;
        pv.target.as_ref().map(|t| (t.path.clone(), pin.id))
    }

    /// 세션·작업 공간에 저장해 둔 고정 파일을 되살린다 (None이면 고정을 풀고 다시 선택을 따라간다).
    /// 크기·종류는 모르니 뒤에서 확인한 결과가 오면 채우고 그때 읽기 시작한다 (없어졌으면 고정을 푼다)
    pub(super) fn preview_restore_pin(&mut self, path: Option<&str>, id: Option<(u32, u64)>) {
        let Some(pv) = self.preview.as_mut() else { return };
        let Some(path) = path else {
            pv.pin = None;
            self.invalidate();
            return;
        };
        let name = util::file_name(path).to_string();
        // 드라이브 뿌리는 이름이 바뀌거나 옮겨지지 않으니 확인 없이 바로 보인다
        let drive = util::parent(path).is_none();
        let ext = if drive { String::new() } else { util::ext_lower(&name) };
        let key = if drive { "\\dir".to_string() } else { ext.clone() };
        let (type_name, icon) = self.types.entry(key).or_insert_with(|| shell::type_info(&ext, drive)).clone();
        let (kind, type_name) = if drive {
            (Kind::Drive, drive_type_label(unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(&HSTRING::from(path)) }).to_string())
        } else {
            (Kind::File, type_name)
        };
        pv.target = Some(Target { path: path.to_string(), name, kind, size: 0, modified: 0, type_name, icon });
        pv.pin = Some(Pin { id, round: next_seq(), busy: false, again: false });
        pv.restart();
        if drive {
            set_timer(self.hwnd, TIMER_PREVIEW, 120);
        } else {
            kill_timer(self.hwnd, TIMER_PREVIEW);
        }
        // 이전 대상의 처리기를 내린다
        self.pending.push(Deferred::PreviewSync);
        self.preview_pin_check();
        self.invalidate();
    }

    /// 고정한 파일이 그대로 있는지 뒤에서 확인한다 (파일 작업 뒤, 폴더가 바뀐 알림 뒤, 창으로 돌아올 때)
    pub(super) fn preview_pin_check(&mut self) {
        let hwnd = self.hwnd;
        let Some(pv) = self.preview.as_mut() else { return };
        let (Some(pin), Some(t)) = (pv.pin.as_mut(), &pv.target) else { return };
        if t.kind == Kind::Drive {
            return;
        }
        if pin.busy {
            pin.again = true;
            return;
        }
        pin.busy = true;
        spawn_pin_check(hwnd, pin.round, t.path.clone(), pin.id);
    }

    fn on_pin_checked(&mut self, round: u64, found: Option<Found>) {
        let Some(pv) = self.preview.as_mut() else { return };
        let Some(pin) = pv.pin.as_mut().filter(|p| p.round == round) else { return };
        pin.busy = false;
        let again = std::mem::take(&mut pin.again);
        let Some(f) = found else {
            // 지워졌거나 휴지통으로 갔다: 고정을 풀고 다시 선택을 따라간다
            pv.pin = None;
            self.flash(self.active, "고정한 파일을 찾을 수 없어 고정을 풀었어요");
            self.invalidate();
            return;
        };
        pin.id = f.id.or(pin.id);
        let Some(t) = pv.target.as_mut() else { return };
        let moved = t.path != f.path;
        // 되살린 고정(종류를 몰라 파일로 둔 것)이 폴더였다
        let became_dir = f.dir && t.kind == Kind::File;
        if became_dir {
            t.kind = Kind::Dir;
            let (type_name, icon) = self.types.entry("\\dir".to_string()).or_insert_with(|| shell::type_info("", true)).clone();
            t.type_name = type_name;
            t.icon = icon;
        }
        let changed = became_dir || (t.kind == Kind::File && (t.size != f.size || t.modified != f.modified));
        if moved || changed {
            if moved {
                let name = util::file_name(&f.path).to_string();
                // 확장자가 바뀌었을 때만 종류·아이콘을 다시 정한다
                if !f.dir && util::ext_lower(&name) != util::ext_lower(&t.name) {
                    let ext = util::ext_lower(&name);
                    let (type_name, icon) = self.types.entry(ext.clone()).or_insert_with(|| shell::type_info(&ext, false)).clone();
                    t.type_name = type_name;
                    t.icon = icon;
                }
                t.name = name;
            }
            if t.kind == Kind::File {
                t.size = f.size;
                t.modified = f.modified;
            }
            t.path = f.path;
            self.preview_reload();
        }
        if again {
            self.preview_pin_check();
        }
        self.invalidate();
    }

    /// 같은 대상을 처음부터 다시 읽는다 (고정한 파일이 옮겨지거나 바뀌었을 때)
    fn preview_reload(&mut self) {
        let Some(pv) = self.preview.as_mut() else { return };
        pv.restart();
        set_timer(self.hwnd, TIMER_PREVIEW, 120);
        self.pending.push(Deferred::PreviewSync);
    }

    /// 머리의 열기 단추: 파일은 기본 앱으로, 폴더·드라이브는 지금 칸에서 연다
    pub(super) fn preview_open(&mut self) {
        self.preview_open_at(Spot::Pane);
    }

    pub(super) fn preview_open_at(&mut self, s: Spot) {
        let Some(t) = self.pv(s).and_then(|pv| pv.target.clone()) else { return };
        let p = self.active;
        if t.kind == Kind::File {
            self.pending.push(Deferred::Open { pane: p, paths: vec![t.path.clone()], dir: util::parent(&t.path) });
        } else {
            self.navigate(p, Location::Dir(t.path), None);
        }
    }

    /// 미리 보기 머리의 단추와 이름 자리 (그 밖의 미리 보기 자리는 None: 지금처럼 아무것도 누르지 않는다)
    pub(super) fn preview_hit(&self, x: f32, y: f32) -> Option<Hit> {
        let pr = self.preview_rect().filter(|r| r.contains(x, y))?;
        let pv = self.preview.as_ref()?;
        let (pin, open) = head_buttons(pr);
        if pin.contains(x, y) {
            return Some(Hit::PreviewPin);
        }
        if open.contains(x, y) {
            return Some(Hit::PreviewOpen);
        }
        // 머리의 나머지(아이콘·이름): 누르면 아무 일도 없고, 올려 두면 자세한 정보가 뜬다
        if pv.target.is_some() && y < pr.t + HEAD_H {
            return Some(Hit::PreviewHead);
        }
        None
    }

    pub(super) fn preview_tip(&self) -> Option<(R, String)> {
        let pr = self.preview_rect()?;
        let pv = self.preview.as_ref()?;
        let target = pv.target.as_ref()?;
        let (pin, open) = head_buttons(pr);
        match self.hover {
            Hit::PreviewPin if pv.pin.is_some() => Some((pin, "고정 풀기 · 다시 선택을 따라가요".to_string())),
            Hit::PreviewPin => Some((pin, "이 파일을 고정 · 다른 파일을 골라도 계속 보여요".to_string())),
            Hit::PreviewOpen => Some((open, if target.kind == Kind::File { "기본 앱으로 열기" } else { "열기" }.to_string())),
            // 이름: 머리에 늘어놓지 않는 것들 (그림 크기, 수정한 날짜, 위치)
            Hit::PreviewHead => {
                let mut parts = Vec::new();
                if let Some((w, h)) = pv.dims {
                    parts.push(format!("{w} × {h}"));
                }
                let modified = format_time(target.modified);
                if target.kind != Kind::Drive && !modified.is_empty() {
                    parts.push(modified);
                }
                parts.extend(util::parent(&target.path));
                (!parts.is_empty()).then(|| (head_text(pr).0, parts.join(" · ")))
            }
            _ => None,
        }
    }

    /// 지금 띄워야 할 처리기 (execute 쪽에서 물어본다). 처리기는 하나뿐이라 훑어보기 창이 먼저
    fn handler_wanted(&self) -> Option<Wanted> {
        self.handler_wanted_at(Spot::Quick).or_else(|| self.handler_wanted_at(Spot::Pane))
    }

    fn handler_wanted_at(&self, s: Spot) -> Option<Wanted> {
        let pv = self.pv(s)?;
        let (Content::Handler(clsid), Some(t), Some(r)) = (&pv.content, &pv.target, pv.host_rect) else { return None };
        Some(Wanted {
            seq: pv.seq,
            path: pv.source.clone().unwrap_or_else(|| t.path.clone()),
            clsid: *clsid,
            host: shell::SendHwnd(self.host_of(s)?),
            owner: shell::SendHwnd(self.hwnd),
            rect: RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top },
            bg: colorref(self.theme.pane),
            fg: colorref(self.theme.text),
        })
    }

    /// 그 곳에 보이는 gif: (썸네일 키, 경로, 긴 변 px). 그림으로 보이는 gif만 (gif.rs가 움직인다)
    pub(super) fn gif_at(&self, s: Spot) -> Option<(String, String, u32)> {
        let pv = self.pv(s)?;
        let t = pv.target.as_ref()?;
        let body = self.body_at(s)?;
        let source = pv.source.clone().unwrap_or_else(|| t.path.clone());
        if !matches!(pv.content, Content::Image) || util::ext_lower(util::file_name(&source)) != "gif" {
            return None;
        }
        let px = self.px_at(s, body);
        Some((thumb_key(&source, pv.content_modified(t), px, false), source, px))
    }

    /// 그림을 만들지 못했다(key): html 화면을 기다리던 곳은 지금처럼 글(코드)로 보인다
    pub(super) fn page_shot_failed(&mut self, key: &str) {
        let hwnd = self.hwnd;
        for s in [Spot::Pane, Spot::Quick] {
            let Some(pv) = self.pv_mut(s) else { continue };
            let Some(t) = &pv.target else { continue };
            let source = pv.source.clone().unwrap_or_else(|| t.path.clone());
            if matches!(pv.content, Content::Page) && key.ends_with(&format!("|{}|{source}", pv.content_modified(t))) {
                spawn_text(hwnd, pv.seq, source);
                pv.content = Content::Waiting;
            }
        }
    }

    pub(super) fn preview_wheel(&mut self, dy: f32) -> bool {
        self.preview_wheel_at(Spot::Pane, dy)
    }

    /// 글·PDF 미리 보기를 굴린다. 그 곳이 없으면 false
    pub(super) fn preview_wheel_at(&mut self, s: Spot, dy: f32) -> bool {
        let Some(body) = self.body_at(s) else { return false };
        let Some(pv) = self.pv_mut(s) else { return false };
        let height = match (&pv.content, &pv.layout) {
            (Content::Pdf(v), _) => pdf_rows(&v.pages, body.w() - PDF_PAD * 2.0).1,
            (_, Some((_, l))) => Gfx::layout_height(l) + 16.0,
            _ => return true,
        };
        let max = (height - body.h()).max(0.0);
        pv.scroll = (pv.scroll + dy).clamp(0.0, max);
        self.invalidate_at(s);
        true
    }

    pub(super) fn paint_preview(&mut self, missing: &mut Vec<Request>) {
        let (Some(pr), Some(body)) = (self.preview_rect(), self.preview_body()) else { return };
        let t = self.theme;
        let scale = self.scale();
        let hover = self.hover;
        let hwnd = self.hwnd;
        let anim = self.gif_now();
        let px = self.px_at(Spot::Pane, body);
        let App { gfx, preview, thumb_failed, .. } = self;
        let Some(pv) = preview.as_mut() else { return };
        if !t.high_contrast && !t.dark {
            soft_shadow(gfx, pr, RADIUS, 6.0, 0.06, false);
        }
        gfx.fill_round(pr, RADIUS, t.pane);
        if t.high_contrast || t.dark {
            gfx.stroke_round(pr.inset(0.5, 0.5), RADIUS, t.pane_border, 1.0);
        }
        // 머리: 고정(핀)·열기 단추. 고정했으면 핀 단추가 옅은 강조 색으로 켜진다
        let pinned = pv.pin.is_some();
        let (pin_r, open_r) = head_buttons(pr);
        let has = pv.target.is_some();
        let button_bg = |gfx: &Gfx, r: R, hovered: bool| -> Color {
            if hovered && has {
                gfx.fill_round(r, R_CTRL, sidebar::hover_fill(&t));
            }
            if !has { t.faint } else if hovered { t.text } else { t.dim }
        };
        if pinned && has && !t.high_contrast {
            gfx.fill_round(pin_r, R_CTRL, t.accent_soft);
            sidebar::draw_pin(gfx, pin_r, true, t.chip_text);
        } else {
            let c = button_bg(gfx, pin_r, hover == Hit::PreviewPin);
            sidebar::draw_pin(gfx, pin_r, pinned, c);
        }
        let c = button_bg(gfx, open_r, hover == Hit::PreviewOpen);
        gfx.glyph(G_OPEN, open_r, false, c);
        let Some(target) = &pv.target else {
            gfx.text("파일을 선택하면\n여기에서 미리 봐요", R::new(pr.l + 16.0, pr.t + HEAD_H + 8.0, pr.r - 16.0, pr.t + HEAD_H + 88.0), Font::Hint, t.faint);
            return;
        };
        // 아이콘, 이름, 그 아래 종류 · 크기 (좁으면 크기만)
        let (name_r, sub_r) = head_text(pr);
        gfx.icon(target.icon, R::new(pr.l + 16.0, pr.t + 20.0, pr.l + 32.0, pr.t + 36.0));
        gfx.text(&target.name, name_r, Font::Strong, t.text);
        let size = matches!(target.kind, Kind::File).then(|| format_size(target.size));
        let both = match &size {
            Some(s) => format!("{} · {s}", target.type_name),
            None => target.type_name.clone(),
        };
        let sub = match size {
            Some(s) if gfx.measure(&both, Font::Small) > sub_r.w() => s,
            _ => both,
        };
        gfx.text(&sub, sub_r, Font::Small, t.dim);

        let ctx = BodyCtx { t, body, px, scale, redraw: hwnd, anim, thumb_failed, large: false, media_hover: None };
        paint_body(gfx, pv, &ctx, missing);
    }
}

/// 미리 보기 내용을 그릴 때 필요한 것 (미리 보기 창과 훑어보기 창이 같이 쓴다)
/// 읽기 시작한 지 0.3초가 지났으면 true ("불러오는 중…"을 띄울 때). 아직이면 그때 다시 그리게 타이머를 건다
fn loading_due(since: std::time::Instant, hwnd: HWND) -> bool {
    let waited = since.elapsed().as_millis();
    if waited < 300 {
        set_timer(hwnd, TIMER_REDRAW, (300 - waited) as u32);
    }
    waited >= 300
}

pub(super) struct BodyCtx<'a> {
    pub(super) t: Theme,
    /// 내용 자리 (그 창의 DIP)
    pub(super) body: R,
    /// 그림 요청 크기
    pub(super) px: u32,
    pub(super) scale: f32,
    /// '불러오는 중…'을 늦게 띄울 때 다시 그릴 창
    pub(super) redraw: HWND,
    /// 움직이는 gif의 지금 프레임 (썸네일 키, 번호)
    pub(super) anim: Option<(String, usize)>,
    pub(super) thumb_failed: &'a HashSet<String>,
    /// 훑어보기 창: 정보만 보일 때 그림을 크게, 그 아래 종류·크기·날짜·위치를 적는다
    pub(super) large: bool,
    /// 마우스가 올라간 재생 조작 (훑어보기)
    pub(super) media_hover: Option<media::MediaHit>,
}

/// 미리 보기 내용 (머리 아래). 그림이 아직 없으면 missing에 넣는다
pub(super) fn paint_body(gfx: &mut Gfx, pv: &mut Preview, c: &BodyCtx, missing: &mut Vec<Request>) {
    let (t, body, scale, hwnd) = (c.t, c.body, c.scale, c.redraw);
    let anim = &c.anim;
    let thumb_failed = c.thumb_failed;
    let Some(target) = &pv.target else { return };
    // 그림이 있으면 그리고, 없으면 요청 목록에 넣는다 (only_thumb이면 썸네일만: 큰 아이콘을 받지 않는다)
    let source = pv.source.clone().unwrap_or_else(|| target.path.clone());
    let modified = pv.content_modified(target);
    // 동영상이 아니면 앞서 튼 장면 비트맵을 놓는다
    if !matches!(pv.content, Content::Media(_)) {
        gfx.clear_video();
    }
    if let Content::Pdf(v) = &mut pv.content {
        paint_pdf(gfx, v, &mut pv.scroll, c, &source, modified, missing);
        return;
    }
    let mut image = |gfx: &mut Gfx, r: R, px: u32, only_thumb: bool| -> bool {
        let key = thumb_key(&source, modified, px, only_thumb);
        // 움직이는 gif는 지금 프레임을, 아니면 썸네일(첫 장)을
        if anim.as_ref().is_some_and(|(k, i)| *k == key && gfx.anim_frame(&key, *i, r, 1.0)) || gfx.thumb(&key, r, 1.0) {
            return true;
        }
        if !thumb_failed.contains(&key) {
            // 미리 보기 그림은 목록보다 먼저 만든다
            missing.insert(0, Request { key, path: source.clone(), px, only_thumb, page: None });
        }
        false
    };
    match &pv.content {
        // PDF는 위에서 그렸다
        Content::Waiting | Content::Pdf(_) => {}
        Content::Media(p) => {
            media::paint(gfx, p, c, target.icon, &mut image);
            // 네트워크의 큰 파일처럼 여는 데 오래 걸리면 0.3초 뒤에 알린다
            if !p.state().ready && loading_due(pv.since, hwnd) {
                gfx.text("불러오는 중…", media::bar(body).stage, Font::Hint, t.faint);
            }
        }
        Content::Handler(_) if pv.handler_ready => {}
        Content::Handler(_) => {
            // 큰 엑셀·PDF는 처리기가 오래 읽는다: 창은 그대로 쓸 수 있고, 다 그리면 처리기 창이 덮는다
            if loading_due(pv.since, hwnd) {
                gfx.text("불러오는 중…", body, Font::Hint, t.faint);
            }
        }
        Content::Image | Content::Thumb | Content::Page => {
            let px = c.px;
            // 페이지는 위에서부터 읽으니 창의 위쪽에 붙인다 (찍은 화면의 비율로 자리를 잡는다)
            let r = match pv.content {
                Content::Page => R::new(body.l, body.t, body.r, (body.t + body.w() * crate::page::VIEW.1 as f32 / crate::page::VIEW.0 as f32).min(body.b)),
                _ => body,
            };
            if !image(gfx, r, px, matches!(pv.content, Content::Thumb | Content::Page)) {
                let failed = thumb_failed.contains(&thumb_key(&source, modified, px, matches!(pv.content, Content::Thumb | Content::Page)));
                if failed {
                    gfx.text("미리 볼 수 없어요", body, Font::Hint, t.faint);
                } else if loading_due(pv.since, hwnd) {
                    // 그림이 곧 오면 글자를 보이지 않는다. 늦으면 0.3초에 다시 그려 띄운다
                    gfx.text("불러오는 중…", body, Font::Hint, t.faint);
                }
            }
        }
        Content::Text(s) => {
            gfx.fill_round(body, R_CTRL, t.field);
            let w = body.w() - 24.0;
            if pv.layout.as_ref().is_none_or(|(lw, _)| (*lw - w).abs() > 0.5) {
                pv.layout = gfx.layout(s, Font::Mono, w).map(|l| (w, l));
            }
            if let Some((_, l)) = &pv.layout {
                gfx.clip(body.inset(1.0, 1.0));
                gfx.draw_layout(l, body.l + 12.0, body.t + 10.0 - pv.scroll, t.text);
                gfx.unclip();
            }
        }
        Content::Blocked => {
            gfx.text(
                "인터넷에서 받은 파일이라 미리 보기를 막았어요\n바깥 주소를 숨긴 파일은 미리 보기만으로도 Windows 로그인 정보를 보낼 수 있어요\n믿을 수 있는 파일이면 파일 속성에서 ‘차단 해제’를 누르세요",
                body,
                Font::Hint,
                t.faint,
            );
        }
        // 훑어보기 창: 그림을 크게, 그 아래에 종류·크기, 수정한 날짜, 위치 (머리에는 이름만 있다)
        Content::Info if c.large => {
            let img = INFO_IMG * 2.0;
            let mut lines = vec![match target.kind {
                Kind::File => format!("{} · {}", target.type_name, format_size(target.size)),
                _ => target.type_name.clone(),
            }];
            let modified = format_time(target.modified);
            if target.kind != Kind::Drive && !modified.is_empty() {
                lines.push(modified);
            }
            lines.extend(util::parent(&target.path));
            const LINE_H: f32 = 22.0;
            let total = img + 16.0 + LINE_H * lines.len() as f32;
            let cx = body.cx();
            let top = (body.cy() - total / 2.0).max(body.t);
            let ir = R::new(cx - img / 2.0, top, cx + img / 2.0, top + img);
            if !image(gfx, ir, (img * scale).round() as u32, false) {
                gfx.icon(target.icon, R::new(cx - 16.0, top + img / 2.0 - 16.0, cx + 16.0, top + img / 2.0 + 16.0));
            }
            for (i, line) in lines.iter().enumerate() {
                let y = top + img + 16.0 + LINE_H * i as f32;
                gfx.text(line, R::new(body.l, y, body.r, y + LINE_H), Font::Caption, t.dim);
            }
        }
        // 폴더·드라이브·알 수 없는 파일: 큰 그림(없으면 아이콘)만 가운데에
        Content::Info => {
            let (cx, cy) = (body.cx(), body.cy());
            let ir = R::new(cx - INFO_IMG / 2.0, cy - INFO_IMG / 2.0, cx + INFO_IMG / 2.0, cy + INFO_IMG / 2.0);
            if !image(gfx, ir, (INFO_IMG * scale).round() as u32, false) {
                gfx.icon(target.icon, R::new(cx - 16.0, cy - 16.0, cx + 16.0, cy + 16.0));
            }
        }
    }
}

/// 훑어보기의 PDF: 쪽을 폭에 맞춰 위에서부터 쌓고 보이는 쪽만 그린다. 그림이 아직 없는 쪽은 흰 종이만 두고 요청한다.
/// 보이는 쪽을 먼저, 그다음 아래·위 한 쪽씩 그림 캐시에 함께 들어갈 만큼만 미리 만든다. 여러 쪽이면 가운데 아래에 'n / 전체'
fn paint_pdf(gfx: &mut Gfx, v: &mut PdfView, scroll: &mut f32, c: &BodyCtx, source: &str, modified: u64, missing: &mut Vec<Request>) {
    let (t, body) = (c.t, c.body);
    gfx.fill_round(body, R_CTRL, t.field);
    let w = body.w() - PDF_PAD * 2.0;
    if w < 16.0 {
        return;
    }
    let (rows, total) = pdf_rows(&v.pages, w);
    if v.width > 0.0 && v.width != w {
        *scroll *= total / pdf_rows(&v.pages, v.width).1;
    }
    v.width = w;
    *scroll = scroll.clamp(0.0, (total - body.h()).max(0.0));
    let wpx = pdf_width_px(w, c.scale);
    let share = pdf_share(&rows, body.h());
    let px_of = |i: usize| pdf_px(v.pages[i], wpx, share);
    let key_of = |i: usize| pdf_key(source, modified, px_of(i), i);
    let request = |i: usize| Request { key: key_of(i), path: source.to_string(), px: px_of(i), only_thumb: false, page: Some(i as u32) };
    let paper = Color::WHITE;
    let ink = Color { r: 0.45, g: 0.46, b: 0.5, a: 1.0 };
    let mut want = Vec::new();
    let mut seen: Option<(usize, usize)> = None;
    gfx.clip(body.inset(1.0, 1.0));
    for (i, &(top, h)) in rows.iter().enumerate() {
        let y = body.t + top - *scroll;
        if y + h < body.t || y > body.b {
            continue;
        }
        seen = Some(seen.map_or((i, i), |(first, _)| (first, i)));
        let r = R::new(body.l + PDF_PAD, y, body.r - PDF_PAD, y + h);
        let key = key_of(i);
        if gfx.thumb_fill(&key, r) {
            v.shown.insert(i, key);
            continue;
        }
        // 흰 종이는 그림이 없을 때만 (그림 밑에 깔면 가장자리에 흰 줄이 비친다).
        // 창 크기를 바꿔 새 크기의 그림을 기다리는 동안에는 앞서 그린 것을 늘려서
        if !v.shown.get(&i).is_some_and(|old| gfx.thumb_fill(old, r)) {
            gfx.fill(r, paper);
        }
        if c.thumb_failed.contains(&key) {
            gfx.text("이 쪽은 그리지 못했어요", r, Font::Hint, ink);
        } else {
            want.push(request(i));
        }
    }
    gfx.unclip();
    if let Some((first, last)) = seen {
        // 미리 만들 쪽은 아래, 위 차례로 몫을 더해 가며 캐시에 함께 들어갈 때까지만. 이미 만든 쪽도 몫을 차지하고,
        // 방금 쓴 것으로 표시해 다른 그림보다 먼저 밀려나지 않게 한다 (밀려나면 다시 그리기를 되풀이한다)
        let mut used: u64 = (first..=last).map(|i| pdf_pixels(v.pages[i], px_of(i))).sum();
        for i in [last + 1, first.wrapping_sub(1)] {
            if i >= v.pages.len() {
                continue;
            }
            used += pdf_pixels(v.pages[i], px_of(i));
            if used > crate::gfx::MAX_THUMB_PIXELS {
                break;
            }
            let key = key_of(i);
            if !gfx.keep_thumb(&key) && !c.thumb_failed.contains(&key) {
                want.push(request(i));
            }
        }
        // 지금 쪽: 보이는 자리의 가운데를 지나는 쪽
        let n = v.pages.len();
        if n > 1 {
            let mid = *scroll + body.h() / 2.0;
            let now = rows.iter().position(|&(top, h)| mid < top + h + PDF_GAP).unwrap_or(n - 1);
            let label = format!("{} / {n}", now + 1);
            let lw = gfx.measure(&label, Font::Hint) + 20.0;
            let pill = R::new((body.l + body.r - lw) / 2.0, body.b - 36.0, (body.l + body.r + lw) / 2.0, body.b - 12.0);
            gfx.fill_round(pill, pill.h() / 2.0, Color { r: 0.08, g: 0.08, b: 0.1, a: 0.72 });
            gfx.text(&label, pill, Font::Hint, paper);
        }
    }
    // 보이는 쪽부터 먼저 만든다
    missing.splice(0..0, want);
}

/// PDF 쪽 그림의 캐시 키 (같은 파일의 썸네일과 겹치지 않게 쪽 번호를 넣는다)
fn pdf_key(path: &str, modified: u64, px: u32, page: usize) -> String {
    format!("{px}p{page}|{modified}|{path}")
}

// 썸네일 캐시 키. only_thumb(문서·html: 썸네일만, 없으면 실패)은 따로 둔다: 같은 크기의 목록 아이콘(셸 아이콘으로 대신함)과
/// 키가 같으면 카드에 셸 아이콘이 보이거나, 카드의 실패가 목록 아이콘까지 막는다
pub(super) fn thumb_key(path: &str, modified: u64, px: u32, only_thumb: bool) -> String {
    let only = if only_thumb { "t" } else { "" };
    format!("{px}{only}|{modified}|{path}")
}

// ---------- 미리 보기 처리기 (App 빌림 밖에서) ----------

#[derive(Clone)]
struct Wanted {
    seq: u64,
    path: String,
    clsid: GUID,
    /// 처리기가 그려 넣을 창과 결과를 알릴 창
    host: shell::SendHwnd,
    owner: shell::SendHwnd,
    rect: RECT,
    bg: COLORREF,
    fg: COLORREF,
}

/// 처리기 일꾼에게 보내는 일
enum HandlerCmd {
    /// 이 파일의 처리기를 연다 (열려 있던 것은 닫는다)
    Show(Wanted),
    /// 열려 있는 처리기(순번)의 크기를 맞춘다
    Resize(u64, RECT),
    Unload,
    /// 앱을 닫는다: 처리기를 닫고 알린 뒤 끝낸다
    Quit(std::sync::mpsc::Sender<()>),
}

thread_local! {
    /// 일꾼에게 마지막으로 보낸 상태 (순번, 자리). 같은 일을 다시 보내지 않는다
    static SENT: Cell<Option<(u64, RECT)>> = const { Cell::new(None) };
    static WORKER: RefCell<Option<std::sync::mpsc::Sender<HandlerCmd>>> = const { RefCell::new(None) };
}

fn send_handler(cmd: HandlerCmd) {
    WORKER.with(|w| {
        let mut w = w.borrow_mut();
        let tx = w.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || handler_worker(rx));
            tx
        });
        let _ = tx.send(cmd);
    });
}

/// 띄워 둔 처리기를 App이 원하는 상태(없음 / 다른 파일 / 크기 변경)에 맞추도록 일꾼에게 맡긴다 (창은 기다리지 않는다)
pub(super) fn sync_handler() {
    let want = with_app(|a| a.handler_wanted()).flatten();
    let sent = SENT.get();
    let cmd = match (&want, sent) {
        (Some(w), Some((seq, rect))) if w.seq == seq => (w.rect != rect).then_some(HandlerCmd::Resize(seq, w.rect)),
        (Some(w), _) => Some(HandlerCmd::Show(w.clone())),
        (None, Some(_)) => Some(HandlerCmd::Unload),
        (None, None) => None,
    };
    SENT.set(want.map(|w| (w.seq, w.rect)));
    if let Some(cmd) = cmd {
        send_handler(cmd);
    }
}

/// 창을 닫을 때: 처리기를 닫고 잠깐(최대 2초) 기다린다. 큰 파일을 읽는 중이라 늦으면 기다리지 않고 닫는다
pub fn unload_handler() {
    SENT.set(None);
    if WORKER.with(|w| w.borrow().is_none()) {
        return;
    }
    let (ack, done) = std::sync::mpsc::channel();
    send_handler(HandlerCmd::Quit(ack));
    WORKER.with(|w| *w.borrow_mut() = None);
    // 처리기 창은 이 스레드의 창에 붙은 다른 프로세스의 자식 창이라, 닫히면서 이 스레드로 보내는 메시지를 받아 줘야 닫기가 끝난다
    use windows::Win32::UI::WindowsAndMessaging::{MSG, MsgWaitForMultipleObjects, PM_NOREMOVE, PM_QS_SENDMESSAGE, PeekMessageW, QS_SENDMESSAGE};
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while let Err(std::sync::mpsc::TryRecvError::Empty) = done.try_recv() {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        unsafe {
            MsgWaitForMultipleObjects(None, false, left.as_millis().min(20) as u32, QS_SENDMESSAGE);
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
        }
    }
}

/// 처리기를 다 쓴 뒤에도 그 종류의 빈 처리기를 쥐고 있는 시간.
/// Office 처리기는 열 때마다 Word·Excel·PowerPoint를 새로 띄워 0.6초(처음엔 몇 초)가 더 걸리는데, 빈 처리기 하나가 그 프로세스를 살려 둔다
const SPARE_KEEP: std::time::Duration = std::time::Duration::from_secs(60);

/// 다음 열기에 쓸 빈 처리기 (종류마다 하나)
struct Spare {
    clsid: GUID,
    handler: IPreviewHandler,
    /// 이 종류를 마지막으로 다 쓴 때
    used: std::time::Instant,
}

/// 열려 있는 처리기를 닫는다. 그 종류의 빈 처리기는 지금부터 SPARE_KEEP 동안 둔다
fn unload(loaded: &mut Option<(u64, GUID, IPreviewHandler)>, spares: &mut [Spare]) {
    if let Some((_, clsid, h)) = loaded.take() {
        unsafe {
            let _ = h.Unload();
        }
        for s in spares.iter_mut().filter(|s| s.clsid == clsid) {
            s.used = std::time::Instant::now();
        }
    }
}

/// 처리기 일꾼: 밀린 일은 마지막 열기(또는 닫기)부터만 한다 (파일을 빠르게 옮겨 다니면 지나간 파일은 열지 않는다)
fn handler_worker(rx: std::sync::mpsc::Receiver<HandlerCmd>) {
    use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
    let _com = shell::ComInit::sta();
    let mut loaded: Option<(u64, GUID, IPreviewHandler)> = None;
    let mut spares: Vec<Spare> = Vec::new();
    // 방금 연 종류: 밀린 일이 없을 때 빈 처리기를 하나 만들어 둔다 (그 프로세스가 떠 있어 몇 ms면 된다)
    let mut refill: Option<GUID> = None;
    loop {
        let first = match rx.try_recv() {
            Ok(c) => c,
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => {
                if let Some(clsid) = refill.take()
                    && let Ok(handler) = unsafe { CoCreateInstance::<_, IPreviewHandler>(&clsid, None, CLSCTX_LOCAL_SERVER) }
                {
                    spares.push(Spare { clsid, handler, used: std::time::Instant::now() });
                }
                // 열려 있는 종류는 그대로, 다 쓴 지 오래된 종류는 놓는다 (그 프로세스가 끝난다)
                let in_use = loaded.as_ref().map(|l| l.1);
                let now = std::time::Instant::now();
                spares.retain(|s| Some(s.clsid) == in_use || now.duration_since(s.used) < SPARE_KEEP);
                let next = spares.iter().filter(|s| Some(s.clsid) != in_use).map(|s| SPARE_KEEP.saturating_sub(now.duration_since(s.used))).min();
                match next {
                    Some(wait) => match rx.recv_timeout(wait) {
                        Ok(c) => c,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                    None => match rx.recv() {
                        Ok(c) => c,
                        Err(_) => break,
                    },
                }
            }
        };
        let mut cmds: Vec<HandlerCmd> = std::iter::once(first).chain(rx.try_iter()).collect();
        let start = cmds.iter().rposition(|c| !matches!(c, HandlerCmd::Resize(..))).unwrap_or(0);
        for cmd in cmds.drain(start..) {
            match cmd {
                HandlerCmd::Show(w) => {
                    unload(&mut loaded, &mut spares);
                    let t = std::time::Instant::now();
                    let spare = spares.iter().position(|s| s.clsid == w.clsid).map(|i| spares.swap_remove(i).handler);
                    crate::diag::log(|| format!("preview handler: opening seq {} (spare {})", w.seq, spare.is_some()));
                    let had_spare = spare.is_some();
                    let mut opened = unsafe { open_handler(&w, spare) };
                    if had_spare && opened.is_err() {
                        // 빈 처리기의 프로세스가 그사이 끝났을 수 있다: 새로 만들어 한 번 더
                        opened = unsafe { open_handler(&w, None) };
                    }
                    let msg = match opened {
                        Ok(h) => {
                            crate::diag::log(|| format!("preview handler: opened in {:?}", t.elapsed()));
                            loaded = Some((w.seq, w.clsid, h));
                            refill = Some(w.clsid);
                            PreviewMsg::HandlerReady { seq: w.seq }
                        }
                        Err(e) => {
                            crate::diag::log(|| format!("preview handler: failed {e:?}"));
                            PreviewMsg::HandlerFailed { seq: w.seq }
                        }
                    };
                    shell::post_box(w.owner.get(), WM_APP_PREVIEW, Box::new(msg));
                }
                HandlerCmd::Resize(seq, rect) => {
                    if let Some((_, _, h)) = loaded.as_ref().filter(|(s, _, _)| *s == seq) {
                        unsafe {
                            let _ = h.SetRect(&rect);
                        }
                    }
                }
                HandlerCmd::Unload => unload(&mut loaded, &mut spares),
                HandlerCmd::Quit(ack) => {
                    // 빈 처리기부터 놓는다 (열린 처리기를 닫다가 기다림이 끝나도 그 프로세스들은 남지 않게)
                    let t = std::time::Instant::now();
                    spares.clear();
                    unload(&mut loaded, &mut spares);
                    crate::diag::log(|| format!("preview handler: closed for quit in {:?}", t.elapsed()));
                    let _ = ack.send(());
                    return;
                }
            }
        }
    }
    unload(&mut loaded, &mut spares);
}

/// 처리기를 열어 그린다. `spare`가 있으면 새로 만들지 않고 그것을 쓴다
unsafe fn open_handler(w: &Wanted, spare: Option<IPreviewHandler>) -> windows::core::Result<IPreviewHandler> {
    unsafe {
        // 처리기가 죽어도 이 앱은 살아 있도록 별도 프로세스(prevhost)에서만 연다
        let h: IPreviewHandler = match spare {
            Some(h) => h,
            None => CoCreateInstance(&w.clsid, None, CLSCTX_LOCAL_SERVER)?,
        };
        let path = HSTRING::from(w.path.as_str());
        if let Ok(i) = h.cast::<IInitializeWithFile>() {
            i.Initialize(&path, STGM_READ.0)?;
        } else if let Ok(i) = h.cast::<IInitializeWithItem>() {
            let item: IShellItem = SHCreateItemFromParsingName(&path, None)?;
            i.Initialize(&item, STGM_READ.0)?;
        } else {
            let i = h.cast::<IInitializeWithStream>()?;
            let stream = SHCreateStreamOnFileEx(&path, (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None)?;
            i.Initialize(&stream, STGM_READ.0)?;
        }
        if let Ok(v) = h.cast::<IPreviewHandlerVisuals>() {
            let _ = v.SetBackgroundColor(w.bg);
            let _ = v.SetTextColor(w.fg);
        }
        h.SetWindow(w.host.get(), &w.rect)?;
        h.DoPreview()?;
        Ok(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 어느 자리로 스크롤해도, 보이는 쪽들과 미리 만드는 한 쪽(가장 큰 쪽으로 쳐서)이 그림 캐시에 함께 들어간다
    #[test]
    fn visible_pdf_pages_and_one_more_fit_the_picture_cache() {
        let a4 = (595.0, 842.0);
        let slide = (960.0, 540.0);
        let banner = (1000.0, 120.0);
        let docs: [(&str, Vec<(f32, f32)>); 4] = [
            ("A4", vec![a4; 30]),
            ("slides", vec![slide; 30]),
            ("banners", vec![banner; 60]),
            ("mixed", (0..40).map(|i| [a4, slide, banner][i % 3]).collect()),
        ];
        // (본문 폭, 높이 DIP, 배율): 보통 창, 4K 꽉 찬 창, 5K를 100%로 쓰는 꽉 찬 창
        for (w, h, scale) in [(860.0, 600.0, 1.0), (3800.0, 2050.0, 1.0), (5100.0, 2800.0, 1.0), (1400.0, 900.0, 2.5)] {
            for (name, pages) in &docs {
                let (rows, total) = pdf_rows(pages, w);
                let share = pdf_share(&rows, h);
                let wpx = pdf_width_px(w, scale);
                let px: Vec<u64> = pages.iter().map(|&p| pdf_pixels(p, pdf_px(p, wpx, share))).collect();
                let biggest = *px.iter().max().unwrap();
                let mut top = 0.0;
                while top < total {
                    let shown: u64 = rows.iter().zip(&px).filter(|((t, ph), _)| t + ph >= top && *t <= top + h).map(|(_, p)| p).sum();
                    assert!(shown + biggest <= crate::gfx::MAX_THUMB_PIXELS, "{name} {w}x{h}@{scale} at {top}: {shown} + {biggest}");
                    top += 37.0;
                }
            }
        }
    }

    #[test]
    fn decodes_common_encodings() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFhi\r\nthere").as_deref(), Some("hi\nthere\n"));
        assert_eq!(decode_text(b"\xFF\xFEh\0i\0").as_deref(), Some("hi\n"));
        assert_eq!(decode_text("한글".as_bytes()).as_deref(), Some("한글\n"));
        // 읽기를 글자 중간에서 자른 UTF-8
        let cut = &"가나".as_bytes()[..4];
        assert_eq!(decode_text(cut).as_deref(), Some("가\n"));
        assert_eq!(decode_text(b"a\tb").as_deref(), Some("a    b\n"));
    }

    #[test]
    fn rejects_binary() {
        assert_eq!(decode_text(b"MZ\x90\0\x03\0\0\0"), None);
    }

    #[test]
    fn extensions() {
        assert_eq!(util::ext_lower("photo.JPG"), "jpg");
        assert_eq!(util::ext_lower(".gitignore"), "gitignore");
        assert_eq!(util::ext_lower("Makefile"), "");
        assert_eq!(util::ext_lower("a.tar.gz"), "gz");
    }

    #[test]
    fn trash_locations_count_as_deleted() {
        assert!(in_trash("C:\\$Recycle.Bin\\S-1-5-21-1\\$RAB12.png"));
        assert!(in_trash("D:\\$Extend\\$Deleted\\0001"));
        assert!(!in_trash("C:\\Users\\a\\recycle.bin\\x.png"));
    }

    #[test]
    fn image_px_steps() {
        assert_eq!(image_px(300.0, 1.0), 512);
        assert_eq!(image_px(300.0, 1.5), 512);
        assert_eq!(image_px(5000.0, 2.0), 1536);
    }

    /// 이 PC에 등록된 처리기 조회 (없을 수도 있어 결과만 출력)
    #[test]
    #[ignore]
    fn lists_handlers() {
        for ext in ["pdf", "docx", "xlsx", "txt", "html", "mp4", "svg"] {
            println!("{ext}: {:?}", handler_for(ext));
        }
    }
}
