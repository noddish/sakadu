//! Direct2D/DirectWrite 렌더링 래퍼. 좌표는 모두 DIP(96 DPI 기준) 단위

pub use sakadu::draw::{Font, R};

use sakadu::draw::Color;
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Controls::{HIMAGELIST, ILD_NORMAL, ImageList_GetIcon};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetClientRect};
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

/// 공통 화면 코드(sakadu::ui)가 쓰는 그리기: 같은 이름의 메서드를 그대로 부른다
impl sakadu::ui::Canvas for Gfx {
    fn fill(&self, r: R, c: Color) {
        Gfx::fill(self, r, c)
    }
    fn fill_round(&self, r: R, radius: f32, c: Color) {
        Gfx::fill_round(self, r, radius, c)
    }
    fn stroke_round(&self, r: R, radius: f32, c: Color, width: f32) {
        Gfx::stroke_round(self, r, radius, c, width)
    }
    fn text(&self, s: &str, r: R, f: Font, c: Color) {
        Gfx::text(self, s, r, f, c)
    }
    fn text_w(&self, s: &[u16], r: R, f: Font, c: Color) {
        Gfx::text_w(self, s, r, f, c)
    }
    fn measure(&self, s: &str, f: Font) -> f32 {
        Gfx::measure(self, s, f)
    }
    fn fit_name(&self, name: &[u16], max_w: f32) -> (String, bool) {
        let raw = String::from_utf16_lossy(name);
        let shown = sakadu::typo::display_name(&raw);
        self.names.borrow_mut().fit(&shown, max_w, |s| Gfx::measure(self, s, Font::Name))
    }
    fn glyph(&self, code: u16, r: R, small: bool, c: Color) {
        Gfx::glyph(self, code, r, small, c)
    }
    fn glyph_font(&self, code: u16, r: R, f: Font, c: Color) {
        Gfx::glyph_font(self, code, r, f, c)
    }
    fn clip(&self, r: R) {
        Gfx::clip(self, r)
    }
    fn unclip(&self) {
        Gfx::unclip(self)
    }
}

/// 글자 자리의 양 끝을 픽셀 경계(배율 k)에 맞춘다. 맞춘 뒤의 폭이 원래 폭보다 좁아지지 않게 한다:
/// 양 끝을 따로 반올림하면 자리가 픽셀 사이에 걸칠 때 1픽셀 좁아져, 글자 폭에 꼭 맞춘 자리(탭 이름, 항목 수)의 글자가 말줄임으로 잘린다
fn snap_span(l: f32, r: f32, k: f32) -> (f32, f32) {
    let snap = |v: f32| (v * k).round() / k;
    let (sl, sr) = (snap(l), snap(r));
    // 원래 폭을 담는 가장 적은 픽셀 수 (부동소수 오차로 한 픽셀 더 잡지 않게 조금 뺀다)
    let need = ((r - l) * k - 0.01).ceil().max(0.0) / k;
    (sl, sr.max(sl + need))
}

/// Direct2D 사각형
fn d2d(r: R) -> D2D_RECT_F {
    D2D_RECT_F { left: r.l, top: r.t, right: r.r, bottom: r.b }
}

/// Direct2D 색 (공통 `Color`와 배치가 같다)
fn d2c(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}

/// 썸네일 비트맵 캐시 상한. 96 DIP 썸네일(150%에서 약 80KB)이 이 개수까지
const MAX_THUMBS: usize = 360;
/// 썸네일 캐시 픽셀 상한 (4바이트씩, 약 64MB). 아주 큰 아이콘(256 DIP)은 100%에서 250장쯤.
/// 훑어보기의 PDF는 이 안에 들어갈 만큼만 미리 읽는다
pub const MAX_THUMB_PIXELS: u64 = 16 * 1024 * 1024;
/// 시스템 이미지 목록 아이콘을 비트맵으로 바꿔 둔 것의 상한 (16~32px라 1~4KB씩)
const MAX_ICONS: usize = 2048;

/// 글리프 크기: 작은 것 10, 가운데 12, 나머지 16
fn glyph_size(f: Font) -> f32 {
    match f {
        Font::GlyphSmall => 10.0,
        Font::GlyphMid => 12.0,
        _ => 16.0,
    }
}

/// 메모리의 BGRA 픽셀(한 줄 w*4바이트)로 비트맵을 만든다. 픽셀이 모자라거나 만들지 못하면 None
fn bgra_bitmap(rt: &ID2D1HwndRenderTarget, w: u32, h: u32, pixels: &[u8], alpha: D2D1_ALPHA_MODE) -> Option<ID2D1Bitmap> {
    // 크기를 u32로 곱하면 넘쳐 작은 값이 되어 검사를 지날 수 있다
    if (pixels.len() as u64) < u64::from(w) * u64::from(h) * 4 {
        return None;
    }
    let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha }, dpiX: 96.0, dpiY: 96.0 };
    unsafe { rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr() as *const _), w * 4, &props) }.ok()
}

/// 캐시에 px픽셀짜리 하나를 더 넣을 자리를 만든다: 개수(MAX_THUMBS)와 픽셀 양(MAX_THUMB_PIXELS) 아래로 들어갈 때까지
/// 가장 오래 안 그린 것부터 버린다. 한 번에 4분의 1만 버리면, 작은 썸네일이 가득한 뒤에 큰 미리 보기가 들어올 때 한도의 두 배까지 찼다
fn make_room<B>(cache: &mut HashMap<String, (B, u64)>, px: u64, pixels_of: impl Fn(&B) -> u64) {
    let mut total: u64 = cache.values().map(|v| pixels_of(&v.0)).sum();
    if cache.len() < MAX_THUMBS && total + px <= MAX_THUMB_PIXELS {
        return;
    }
    let mut by_age: Vec<(u64, String)> = cache.iter().map(|(k, v)| (v.1, k.clone())).collect();
    by_age.sort_unstable();
    for (_, k) in by_age {
        if cache.len() < MAX_THUMBS && total + px <= MAX_THUMB_PIXELS {
            break;
        }
        if let Some((b, _)) = cache.remove(&k) {
            total -= pixels_of(&b);
        }
    }
}

pub struct Gfx {
    factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    wic: IWICImagingFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    fonts: Vec<IDWriteTextFormat>,
    icons: HashMap<i32, ID2D1Bitmap>,
    /// 키 → (비트맵, 마지막으로 그린 순번)
    thumbs: HashMap<String, (ID2D1Bitmap, u64)>,
    /// 움직이는 gif 한 개의 프레임들 (썸네일 키, 프레임). 썸네일 캐시와 따로 두어 오래 안 그린 것으로 밀려나지 않게 한다
    anim: Option<(String, Vec<ID2D1Bitmap>)>,
    /// 훑어보기에서 트는 동영상의 지금 장면 (재생기 번호, 비트맵). 새 장면은 같은 비트맵에 덮어쓴다
    video: Option<(u64, ID2D1Bitmap)>,
    clock: u64,
    imagelist: HIMAGELIST,
    pub dpi: f32,
    text_look: TextLook,
    /// GDI ClearType처럼 획을 픽셀에 맞추는 설정
    sharp_params: Option<IDWriteRenderingParams>,
    /// 시스템 기본(부드럽게). 예전 방식 글자와 아이콘 글리프에 쓴다
    soft_params: Option<IDWriteRenderingParams>,
    /// 페이드에 쓰는 레이어 (렌더 타깃마다 한 번 만든다)
    layer: RefCell<Option<ID2D1Layer>>,
    /// 고정폭 숫자(tnum). 글자 형식에는 붙일 수 없어 그 단계(Font::tabular)의 글자를 배치할 때마다 붙인다
    tabular: Option<IDWriteTypography>,
    /// 파일 이름 줄임 결과. 글꼴·배율·글자 그리기 방식이 바뀌면 비운다
    names: RefCell<sakadu::typo::NameCache>,
    /// 사카두 아이콘(sakadu::icons)의 도형: 번호 → (칠하는 방법, 판 좌표의 도형). 팩토리 자원이라 렌더 타깃을 다시 만들어도 쓴다
    vectors: RefCell<HashMap<u16, Vec<(sakadu::icons::Paint, ID2D1PathGeometry)>>>,
    /// 앱 로고의 도형 (판 좌표, 처음 그릴 때 만든다). 팩토리 자원
    logo: RefCell<Option<ID2D1PathGeometry>>,
    /// 아이콘 선: 둥근 끝, 둥근 이음
    round: Option<ID2D1StrokeStyle>,
}

/// 글자 그리기 방식 (설정 → 화면 → 글자 표시)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TextLook {
    /// 획을 픽셀에 맞추지 않고 부드럽게 (DirectWrite 기본)
    Soft,
    /// GDI ClearType처럼 획을 픽셀에 맞춘다 (Q-Dir 같은 기존 Windows 앱과 같은 방식)
    Sharp,
    /// Sharp처럼 맞추되 ClearType 색 번짐 없이 회색조로
    Gray,
}

impl TextLook {
    /// 설정 파일 값. 모르는 값이면 회색조
    pub fn from_key(key: &str) -> TextLook {
        match key {
            "soft" => TextLook::Soft,
            "sharp" => TextLook::Sharp,
            _ => TextLook::Gray,
        }
    }
}

/// 시스템 글꼴 모음. 읽지 못하면 None
fn system_fonts(dw: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    let mut coll = None;
    unsafe { dw.GetSystemFontCollection(&mut coll, false) }.ok()?;
    coll
}

/// 글꼴 모음에서 그 이름의 글꼴 번호. 없거나 찾지 못하면 None
fn find_family(coll: &IDWriteFontCollection, name: PCWSTR) -> Option<u32> {
    let (mut idx, mut exists) = (0u32, BOOL(0));
    unsafe { coll.FindFamilyName(name, &mut idx, &mut exists) }.ok()?;
    exists.as_bool().then_some(idx)
}

/// 사용자 언어 이름 ("ko-KR", 끝에 NUL). 읽지 못하면 빈 이름
fn user_locale() -> [u16; 85] {
    let mut locale = [0u16; 85];
    if unsafe { GetUserDefaultLocaleName(&mut locale) } == 0 {
        locale[0] = 0;
    }
    locale
}

/// 넘치는 글자를 말줄임표로 줄인다. delimiter가 0이 아니면 그 글자로 나눈 마지막 count 마디는 남긴다
fn set_ellipsis(dw: &IDWriteFactory, f: &IDWriteTextFormat, delimiter: u32, count: u32) -> Result<()> {
    unsafe {
        let sign = dw.CreateEllipsisTrimmingSign(f)?;
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter, delimiterCount: count };
        f.SetTrimming(&trim, &sign)
    }
}

fn family_exists(dw: &IDWriteFactory, name: PCWSTR) -> bool {
    system_fonts(dw).is_some_and(|coll| find_family(&coll, name).is_some())
}

/// 한글 대체 글꼴. Segoe UI(Variable)에는 한글이 없어 한글은 늘 대체 글꼴로 그린다:
/// 시스템에 맡기지 않고 정해 둔다 (sakadu::typo::dwrite::hangul_fallback). 없는 PC에서는 시스템 대체 그대로
const HANGUL_FAMILY: PCWSTR = w!("Malgun Gothic");
/// 한글 크기 보정: 맑은 고딕 한글이 Segoe 라틴보다 커 보이지 않게 살짝 줄인다 (눈으로 맞춘 값, 0.96~0.98 사이에서 정한다)
const HANGUL_SCALE: f32 = 0.97;

/// 한글 대체 규칙. SAKADU_HANGUL_SCALE(0.9~1.0, 스크린샷·시험용)이 있으면 그 보정값, "system"이면 앱이 정하지 않는다
fn hangul_fallback(dwrite: &IDWriteFactory) -> Option<IDWriteFontFallback> {
    let scale = match std::env::var("SAKADU_HANGUL_SCALE").ok().as_deref() {
        Some("system") => return None,
        Some(v) => v.parse::<f32>().ok().filter(|k| (0.9..=1.0).contains(k)).unwrap_or(HANGUL_SCALE),
        None => HANGUL_SCALE,
    };
    if !family_exists(dwrite, HANGUL_FAMILY) {
        return None;
    }
    sakadu::typo::dwrite::hangul_fallback(dwrite, HANGUL_FAMILY, scale).inspect_err(|e| crate::diag::log(|| format!("font: hangul fallback failed: {e}"))).ok()
}

/// 설정에서 고른 글꼴이 있으면 그것, 없으면 Windows 11 글꼴(없으면 Windows 10 글꼴)
fn ui_family(dw: &IDWriteFactory, chosen: &str) -> HSTRING {
    let name = HSTRING::from(chosen);
    if !chosen.is_empty() && family_exists(dw, PCWSTR(name.as_ptr())) {
        return name;
    }
    if family_exists(dw, w!("Segoe UI Variable Text")) { HSTRING::from("Segoe UI Variable Text") } else { HSTRING::from("Segoe UI") }
}

impl Gfx {
    /// font: 설정에서 고른 글꼴 이름 (빈 문자열이면 기본)
    pub fn new(dpi: f32, imagelist: HIMAGELIST, font: &str) -> Result<Gfx> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let fonts = build_fonts(&dwrite, &ui_family(&dwrite, font))?;
            let tabular = sakadu::typo::dwrite::tabular_typography(&dwrite).ok();
            // 감마·대비·ClearType 정도는 시스템(ClearType 텍스트 조정) 값을 그대로 쓰고, 그리기 방식만 GDI식으로 바꾼다
            let soft_params = dwrite.CreateRenderingParams().ok();
            let sharp_params = soft_params.as_ref().and_then(|p| {
                dwrite
                    .CreateCustomRenderingParams(p.GetGamma(), p.GetEnhancedContrast(), p.GetClearTypeLevel(), p.GetPixelGeometry(), DWRITE_RENDERING_MODE_GDI_CLASSIC)
                    .ok()
            });
            let round_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let round = factory.CreateStrokeStyle(&round_props, None).ok();
            Ok(Gfx {
                factory,
                dwrite,
                wic,
                rt: None,
                brush: None,
                fonts,
                icons: HashMap::new(),
                thumbs: HashMap::new(),
                anim: None,
                video: None,
                clock: 0,
                imagelist,
                dpi,
                text_look: TextLook::Gray,
                sharp_params,
                soft_params,
                layer: RefCell::new(None),
                tabular,
                names: RefCell::new(sakadu::typo::NameCache::default()),
                vectors: RefCell::new(HashMap::new()),
                logo: RefCell::new(None),
                round,
            })
        }
    }

    /// 화면 글꼴을 바꾼다 (빈 문자열이면 기본). 없는 글꼴이면 기본으로
    pub fn set_font(&mut self, font: &str) -> Result<()> {
        self.fonts = build_fonts(&self.dwrite, &ui_family(&self.dwrite, font))?;
        self.names.borrow_mut().clear();
        Ok(())
    }

    /// 이 PC에 설치된 글꼴 이름 (사용자 언어 이름이 있으면 그것, 가나다순)
    pub fn installed_fonts(&self) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let Some(coll) = system_fonts(&self.dwrite) else { return out };
            let locale = user_locale();
            for i in 0..coll.GetFontFamilyCount() {
                let Ok(names) = coll.GetFontFamily(i).and_then(|f| f.GetFamilyNames()) else { continue };
                let (mut idx, mut exists) = (0u32, BOOL(0));
                if names.FindLocaleName(PCWSTR(locale.as_ptr()), &mut idx, &mut exists).is_err() || !exists.as_bool() {
                    idx = 0;
                }
                let len = names.GetStringLength(idx).unwrap_or(0) as usize;
                let mut buf = vec![0u16; len + 1];
                if names.GetString(idx, &mut buf).is_ok() {
                    let name = String::from_utf16_lossy(&buf[..len]);
                    if !name.starts_with('@') {
                        out.push(name);
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// 글꼴의 ascent·descent (em 비율). 시스템 글꼴 모음에서 그 굵기의 글꼴을 찾아 읽는다.
/// 읽지 못하면 None (그 형식은 줄 높이를 고정하지 않고 글꼴 기본값으로 둔다)
fn em_metrics(dwrite: &IDWriteFactory, family: PCWSTR, weight: DWRITE_FONT_WEIGHT) -> Option<(f32, f32)> {
    unsafe {
        let coll = system_fonts(dwrite)?;
        let idx = find_family(&coll, family)?;
        let font = coll.GetFontFamily(idx).ok()?.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?;
        let face = font.CreateFontFace().ok()?;
        Some(sakadu::typo::dwrite::font_em_metrics(&face))
    }
}

/// 줄 높이와 기준선을 주 글꼴 지표로 고정한다 (DWRITE_LINE_SPACING_METHOD_UNIFORM).
/// 한글처럼 대체 글꼴이 끼어도 그 글꼴 지표가 줄 높이에 섞이지 않아, 한글 줄과 영문 줄의 기준선이 같다.
/// min_line: 여러 줄 글처럼 줄 간격을 넉넉히 둘 때의 줄 높이 (늘어난 만큼 위아래로 나눠 기준선을 내린다). 0이면 지표 그대로
fn fix_line(dwrite: &IDWriteFactory, f: &IDWriteTextFormat, family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT, min_line: f32) {
    let Some((ascent, descent)) = em_metrics(dwrite, family, weight) else { return };
    let (mut line, mut base) = sakadu::typo::uniform_line(size, ascent, descent);
    if min_line > line {
        base += ((min_line - line) / 2.0).round();
        line = min_line;
    }
    crate::diag::log(|| format!("font: {size}px weight {} -> line {line} baseline {base} (ascent {ascent:.3}, descent {descent:.3})", weight.0));
    let _ = sakadu::typo::dwrite::fix_line(f, line, base);
}

/// 여러 줄로 쓰는 안내 글(Hint)과 글 파일 미리 보기(Mono)의 줄 높이
const HINT_LINE: f32 = 20.0;
const MONO_LINE: f32 = 18.0;

fn build_fonts(dwrite: &IDWriteFactory, ui: &HSTRING) -> Result<Vec<IDWriteTextFormat>> {
    unsafe {
        {
            let ui: PCWSTR = PCWSTR(ui.as_ptr());
            let icons = if family_exists(dwrite, w!("Segoe Fluent Icons")) { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") };
            let locale = user_locale();
            let fallback = hangul_fallback(dwrite);

            let make = |family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, wrap: bool| -> Result<IDWriteTextFormat> {
                let f = dwrite.CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    PCWSTR(locale.as_ptr()),
                )?;
                // 모든 글자 형식에 한글 대체 규칙을 붙인다 (Windows 8.1 이전처럼 IDWriteTextFormat1이 없으면 시스템 대체 그대로)
                if let Some(fb) = &fallback {
                    let _ = sakadu::typo::dwrite::use_fallback(&f, fb);
                }
                f.SetTextAlignment(align)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                if wrap {
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                } else {
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    set_ellipsis(dwrite, &f, 0, 0)?;
                }
                Ok(f)
            };
            // 글자 형식(아이콘 글꼴 말고): 줄 높이·기준선을 주 글꼴 지표로 고정한다
            let text = |size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, wrap: bool, min_line: f32| -> Result<IDWriteTextFormat> {
                let f = make(ui, size, weight, align, wrap)?;
                fix_line(dwrite, &f, ui, size, weight, min_line);
                Ok(f)
            };
            let path = text(13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?;
            set_ellipsis(dwrite, &path, '\\' as u32, 1)?;
            let caption = text(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, true, 0.0)?;
            caption.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            // 긴 파일 이름은 공백이 없어도 글자 단위로 끊는다
            caption.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            set_ellipsis(dwrite, &caption, 0, 0)?;
            let mono_family = if family_exists(dwrite, w!("Cascadia Mono")) { w!("Cascadia Mono") } else { w!("Consolas") };
            let mono = make(mono_family, 12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, true)?;
            fix_line(dwrite, &mono, mono_family, 12.0, DWRITE_FONT_WEIGHT_NORMAL, MONO_LINE);
            mono.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            mono.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            // Font 순서와 같게
            let fonts = vec![
                text(13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?,
                text(13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING, false, 0.0)?,
                text(13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?,
                make(icons, 16.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, false)?,
                make(icons, 10.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, false)?,
                text(13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, true, HINT_LINE)?,
                path,
                caption,
                mono,
                text(15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?,
                text(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?,
                make(icons, 12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, false)?,
                text(12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?,
                // Name·Meta·MetaRight
                text(13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?,
                text(13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, false, 0.0)?,
                text(13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING, false, 0.0)?,
            ];
            debug_assert_eq!(fonts.len(), Font::COUNT);
            Ok(fonts)
        }
    }
}

impl Gfx {
    /// 그리기 시작. 렌더 타깃이 없으면(최초·장치 손실 후) 새로 만든다
    pub fn begin(&mut self, hwnd: HWND) -> bool {
        unsafe {
            if self.rt.is_none() {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_UNKNOWN, alphaMode: D2D1_ALPHA_MODE_UNKNOWN },
                    dpiX: self.dpi,
                    dpiY: self.dpi,
                    usage: D2D1_RENDER_TARGET_USAGE_NONE,
                    minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
                };
                let hprops = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: D2D_SIZE_U { width: rc.right.max(1) as u32, height: rc.bottom.max(1) as u32 },
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                };
                let Ok(rt) = self.factory.CreateHwndRenderTarget(&props, &hprops) else { return false };
                let black = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
                let Ok(brush) = rt.CreateSolidColorBrush(&black, None) else { return false };
                self.rt = Some(rt);
                self.brush = Some(brush);
                self.apply_text_look();
            }
            self.rt.as_ref().unwrap().BeginDraw();
        }
        true
    }

    /// 그리기를 마친다. 그리기 장치를 잃어(그래픽 드라이버 재시작 등) 이번 그림이 버려졌으면 true:
    /// 부른 쪽이 창을 다시 그리게 해야 한다 (이미 BeginPaint로 그린 것으로 쳐져 그대로 두면 옛 그림이 남는다)
    #[must_use]
    pub fn end(&mut self) -> bool {
        if let Some(rt) = &self.rt
            && let Err(e) = unsafe { rt.EndDraw(None, None) }
            && e.code() == D2DERR_RECREATE_TARGET
        {
            self.discard();
            return true;
        }
        false
    }

    pub fn discard(&mut self) {
        *self.layer.get_mut() = None;
        self.icons.clear();
        self.thumbs.clear();
        self.anim = None;
        self.video = None;
        self.brush = None;
        self.rt = None;
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if let Some(rt) = &self.rt {
            unsafe {
                let _ = rt.Resize(&D2D_SIZE_U { width: width.max(1), height: height.max(1) });
            }
        }
    }

    pub fn set_dpi(&mut self, dpi: f32) {
        self.dpi = dpi;
        // 아이콘·썸네일 비트맵은 DPI에 따라 크기가 달라지므로 새로 만든다
        self.icons.clear();
        self.thumbs.clear();
        self.anim = None;
        // GDI식 글자 폭은 배율에 따라 픽셀 단위로 달라진다
        self.names.borrow_mut().clear();
        if let Some(rt) = &self.rt {
            unsafe { rt.SetDpi(dpi, dpi) };
        }
    }

    fn rt(&self) -> &ID2D1HwndRenderTarget {
        self.rt.as_ref().expect("begin() 이후에만 호출")
    }

    fn brush(&self, c: Color) -> &ID2D1SolidColorBrush {
        let b = self.brush.as_ref().expect("begin() 이후에만 호출");
        unsafe { b.SetColor(&d2c(c)) };
        b
    }

    pub fn clear(&self, c: Color) {
        unsafe { self.rt().Clear(Some(&d2c(c))) };
    }

    pub fn fill(&self, r: R, c: Color) {
        unsafe { self.rt().FillRectangle(&d2d(r), self.brush(c)) };
    }

    pub fn fill_round(&self, r: R, radius: f32, c: Color) {
        let rr = D2D1_ROUNDED_RECT { rect: d2d(r), radiusX: radius, radiusY: radius };
        unsafe { self.rt().FillRoundedRectangle(&rr, self.brush(c)) };
    }

    pub fn stroke_round(&self, r: R, radius: f32, c: Color, width: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: d2d(r), radiusX: radius, radiusY: radius };
        unsafe { self.rt().DrawRoundedRectangle(&rr, self.brush(c), width, None) };
    }

    pub fn text(&self, s: &str, r: R, f: Font, c: Color) {
        let w: Vec<u16> = s.encode_utf16().collect();
        self.text_w(&w, r, f, c);
    }

    pub fn text_w(&self, s: &[u16], r: R, f: Font, c: Color) {
        if self.text_look == TextLook::Soft {
            self.draw(s, r, f, c, DWRITE_MEASURING_MODE_NATURAL);
            return;
        }
        // 글자 시작·끝을 픽셀 경계에 맞춰야 GDI식 그리기에서 획이 두 픽셀로 번지지 않는다
        let (l, right) = snap_span(r.l, r.r, self.dpi / 96.0);
        self.draw(s, R::new(l, r.t, right, r.b), f, c, DWRITE_MEASURING_MODE_GDI_CLASSIC);
    }

    /// 글자 그리기 방식을 바꾼다. 렌더 타깃이 있으면 바로 적용
    pub fn set_text_look(&mut self, look: TextLook) {
        self.text_look = look;
        self.names.borrow_mut().clear();
        self.apply_text_look();
    }

    fn apply_text_look(&self) {
        let Some(rt) = &self.rt else { return };
        let params = if self.text_look == TextLook::Soft { &self.soft_params } else { &self.sharp_params };
        let aa = if self.text_look == TextLook::Gray { D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE } else { D2D1_TEXT_ANTIALIAS_MODE_DEFAULT };
        unsafe {
            if let Some(p) = params {
                rt.SetTextRenderingParams(p);
            }
            rt.SetTextAntialiasMode(aa);
        }
    }

    fn draw(&self, s: &[u16], r: R, f: Font, c: Color, mode: DWRITE_MEASURING_MODE) {
        if s.is_empty() || r.w() <= 0.0 {
            return;
        }
        // 고정폭 숫자 단계는 배치를 만들어 그린다 (그리기 방식은 text_layout이 measure와 같게 고른다)
        if f.tabular()
            && let Some(layout) = self.text_layout(s, f, r.w(), r.h())
        {
            let pt = windows_numerics::Vector2 { X: r.l, Y: r.t };
            unsafe { self.rt().DrawTextLayout(pt, &layout, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
            return;
        }
        unsafe {
            self.rt().DrawText(s, &self.fonts[f as usize], &d2d(r), self.brush(c), D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, mode)
        };
    }

    /// 아이콘 글리프는 ClearType 색 번짐이 눈에 띄므로 회색조로, 힌팅이 거의 없는 아이콘 글꼴이라 원래의 부드러운 방식으로 그린다
    /// 아이콘 글리프. small이면 장식 크기(10px), 아니면 도구 아이콘 크기(16px)
    pub fn glyph(&self, code: u16, r: R, small: bool, c: Color) {
        self.glyph_font(code, r, if small { Font::GlyphSmall } else { Font::Glyph }, c);
    }

    /// 크기를 직접 고른 아이콘 글리프 (Glyph·GlyphMid·GlyphSmall).
    /// 사카두 아이콘 표(sakadu::icons)에 있는 번호는 도형으로 그리고, 없으면 아이콘 글꼴로 그린다
    pub fn glyph_font(&self, code: u16, r: R, f: Font, c: Color) {
        if self.vector_icon(code, r, glyph_size(f), c) {
            return;
        }
        // 아이콘 글꼴 밖의 번호(작업 공간 아이콘의 日·月·年)는 격자 위 획으로 직접 그린다
        if !(0xE000..=0xF8FF).contains(&code) && self.han(code, r, f, c) {
            return;
        }
        let rt = self.rt();
        unsafe {
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            if let Some(p) = &self.soft_params {
                rt.SetTextRenderingParams(p);
            }
        }
        self.draw(&[code], r, f, c, DWRITE_MEASURING_MODE_NATURAL);
        self.apply_text_look();
    }

    /// 日·月·年을 아이콘처럼 그린다: 16칸 격자 위의 한 칸 굵기 획을 픽셀 경계에 맞춰 칠한다.
    /// 글꼴(맑은 고딕)로 쓰면 세로획이 1.3픽셀쯤이라 두 픽셀에 번져, 1픽셀 격자로 만든 옆 아이콘(가방)보다 흐려 보인다.
    /// 그릴 모양이 없는 글자면 false
    fn han(&self, code: u16, r: R, f: Font, c: Color) -> bool {
        // (왼쪽 칸, 위 칸, 너비, 높이): 16칸 격자에서 칠할 막대. 비스듬한 획은 (x0, y0, x1, y1)
        type Cells = (f32, f32, f32, f32);
        const DAY: &[Cells] = &[(4.0, 3.0, 9.0, 1.0), (4.0, 8.0, 9.0, 1.0), (4.0, 14.0, 9.0, 1.0), (4.0, 3.0, 1.0, 12.0), (12.0, 3.0, 1.0, 12.0)];
        const MONTH: &[Cells] = &[(5.0, 3.0, 8.0, 1.0), (5.0, 7.0, 8.0, 1.0), (5.0, 10.0, 8.0, 1.0), (5.0, 3.0, 1.0, 9.0), (12.0, 3.0, 1.0, 12.0), (10.0, 14.0, 2.0, 1.0)];
        const YEAR: &[Cells] = &[(5.0, 4.0, 9.0, 1.0), (4.0, 7.0, 9.0, 1.0), (4.0, 7.0, 1.0, 5.0), (1.0, 11.0, 14.0, 1.0), (8.0, 4.0, 1.0, 11.0)];
        // 비스듬한 획 (격자 칸의 가운데를 잇는 선): 月의 왼쪽 삐침, 年의 위 삐침
        let (bars, slant): (&[Cells], Option<Cells>) = match code {
            0x65E5 => (DAY, None),
            0x6708 => (MONTH, Some((5.5, 11.5, 2.5, 14.8))),
            0x5E74 => (YEAR, Some((6.5, 2.0, 3.5, 5.8))),
            _ => return false,
        };
        let size = glyph_size(f);
        let (k, u) = (self.dpi / 96.0, size / 16.0);
        let snap = |v: f32| (v * k).round() / k;
        let (ox, oy) = (snap(r.cx() - size / 2.0), snap(r.cy() - size / 2.0));
        // 한 칸이 한 픽셀보다 작아도(작은 크기) 획은 한 픽셀은 남긴다
        let px = 1.0 / k;
        for &(x, y, w, h) in bars {
            let (l, t) = (snap(ox + x * u), snap(oy + y * u));
            let (rr, b) = (snap(ox + (x + w) * u).max(l + px), snap(oy + (y + h) * u).max(t + px));
            self.fill(R::new(l, t, rr, b), c);
        }
        if let Some((x0, y0, x1, y1)) = slant {
            let pt = |x: f32, y: f32| windows_numerics::Vector2 { X: ox + x * u, Y: oy + y * u };
            unsafe { self.rt().DrawLine(pt(x0, y0), pt(x1, y1), self.brush(c), (u * 1.4).max(px * 1.4), None) };
        }
        true
    }

    /// 사카두 아이콘을 r 가운데에 size × size로 그린다. 표에 없는 번호면 false.
    /// 판(16 × 16)의 왼쪽 위를 픽셀 경계에 맞춰, 같은 아이콘이 자리마다 다르게 번지지 않게 한다. 선 굵기는 icons::stroke_width
    fn vector_icon(&self, code: u16, r: R, size: f32, c: Color) -> bool {
        use sakadu::icons::{stroke_width, Paint, VIEW};
        let Some(icon) = sakadu::icons::icon(code) else { return false };
        if self.rt.is_none() {
            return true;
        }
        let mut cache = self.vectors.borrow_mut();
        let shapes: &_ = cache.entry(code).or_insert_with(|| icon.paths.iter().filter_map(|(paint, d)| Some((*paint, self.path_geometry(d)?))).collect());
        let brush = self.brush(c);
        self.on_board(r, size, VIEW, |rt, s| unsafe {
            for (paint, geo) in shapes {
                if *paint != Paint::Stroke {
                    rt.FillGeometry(geo, brush, None);
                }
                if *paint != Paint::Fill {
                    rt.DrawGeometry(geo, brush, stroke_width(size) / s, self.round.as_ref());
                }
            }
        });
        true
    }

    /// 판(view × view) 좌표로 그리게 변환을 걸고 draw(렌더 타깃, 판 1의 DIP)를 부른 뒤 되돌린다.
    /// 판은 r 가운데에 size × size로 놓고, 왼쪽 위를 픽셀 경계에 맞춰 같은 그림이 자리마다 다르게 번지지 않게 한다
    fn on_board(&self, r: R, size: f32, view: f32, draw: impl FnOnce(&ID2D1HwndRenderTarget, f32)) {
        let k = self.dpi / 96.0;
        let snap = |v: f32| (v * k).round() / k;
        let s = size / view;
        let (ox, oy) = (snap(r.cx() - size / 2.0), snap(r.cy() - size / 2.0));
        let rt = self.rt();
        unsafe {
            let mut old = windows_numerics::Matrix3x2::default();
            rt.GetTransform(&mut old);
            // 판 좌표 → 화면: s배 키우고 (ox, oy)로 옮긴 뒤 원래 변환(페이드의 이동)을 잇는다
            let m = windows_numerics::Matrix3x2 {
                M11: s * old.M11,
                M12: s * old.M12,
                M21: s * old.M21,
                M22: s * old.M22,
                M31: ox * old.M11 + oy * old.M21 + old.M31,
                M32: ox * old.M12 + oy * old.M22 + old.M32,
            };
            rt.SetTransform(&m);
            draw(rt, s);
            rt.SetTransform(&old);
        }
    }

    /// SVG 경로 글로 판 좌표의 도형을 만든다. 읽지 못하면 None (표의 시험이 막는다)
    fn path_geometry(&self, d: &str) -> Option<ID2D1PathGeometry> {
        use sakadu::icons::{Pt, Seg};
        let segs = sakadu::icons::parse(d).ok()?;
        let v = |p: Pt| windows_numerics::Vector2 { X: p.x, Y: p.y };
        unsafe {
            let geo = self.factory.CreatePathGeometry().ok()?;
            let sink = geo.Open().ok()?;
            // 열린 도형이 있는지와 그 시작점 (Z 뒤에 M 없이 이어지면 시작점에서 새로 연다: SVG 규칙)
            let (mut open, mut start) = (false, Pt { x: 0.0, y: 0.0 });
            for seg in segs {
                if let Seg::Move(p) = seg {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(v(p), D2D1_FIGURE_BEGIN_FILLED);
                    (open, start) = (true, p);
                    continue;
                }
                if !open && seg != Seg::Close {
                    sink.BeginFigure(v(start), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                match seg {
                    Seg::Line(p) => sink.AddLine(v(p)),
                    Seg::Cubic(a, b, p) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a), point2: v(b), point3: v(p) }),
                    Seg::Close if open => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                    _ => {}
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close().ok()?;
            Some(geo)
        }
    }

    /// 그릴 때와 같은 방식으로 배치한다. 너비 재기와 그리기가 어긋나지 않게
    fn text_layout(&self, s: &[u16], f: Font, w: f32, h: f32) -> Option<IDWriteTextLayout> {
        let format = &self.fonts[f as usize];
        let layout = unsafe {
            if self.text_look == TextLook::Soft {
                self.dwrite.CreateTextLayout(s, format, w, h).ok()
            } else {
                // GDI식: 글자 간격을 픽셀 단위로
                self.dwrite.CreateGdiCompatibleTextLayout(s, format, w, h, self.dpi / 96.0, None, false).ok()
            }
        }?;
        if f.tabular()
            && let Some(t) = &self.tabular
        {
            let _ = sakadu::typo::dwrite::apply_tabular(&layout, t, s.len() as u32);
        }
        Some(layout)
    }

    pub fn measure(&self, s: &str, f: Font) -> f32 {
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Some(layout) = self.text_layout(&w, f, 10000.0, 100.0) else { return 0.0 };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_err() {
                return 0.0;
            }
            m.widthIncludingTrailingWhitespace
        }
    }

    /// 이어서 그리는 것을 투명도 opacity로 겹치고 (dx, dy)만큼 옮긴다. true를 받았으면 pop_fade로 닫는다
    pub fn push_fade(&self, opacity: f32, dx: f32, dy: f32) -> bool {
        let mut layer = self.layer.borrow_mut();
        if layer.is_none() {
            *layer = unsafe { self.rt().CreateLayer(None) }.ok();
        }
        let Some(l) = layer.as_ref() else { return false };
        let params = D2D1_LAYER_PARAMETERS {
            contentBounds: D2D_RECT_F { left: -1.0e6, top: -1.0e6, right: 1.0e6, bottom: 1.0e6 },
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: windows_numerics::Matrix3x2::identity(),
            opacity: opacity.clamp(0.0, 1.0),
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        unsafe {
            self.rt().PushLayer(&params, l);
            self.rt().SetTransform(&windows_numerics::Matrix3x2::translation(dx, dy));
        }
        true
    }

    pub fn pop_fade(&self) {
        unsafe {
            self.rt().SetTransform(&windows_numerics::Matrix3x2::identity());
            self.rt().PopLayer();
        }
    }

    pub fn clip(&self, r: R) {
        unsafe { self.rt().PushAxisAlignedClip(&d2d(r), D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn unclip(&self) {
        unsafe { self.rt().PopAxisAlignedClip() };
    }

    /// 시스템 이미지 목록의 아이콘을 그린다. 변환한 비트맵은 인덱스별로 캐시
    pub fn icon(&mut self, index: i32, r: R) {
        if index < 0 || self.rt.is_none() {
            return;
        }
        if !self.icons.contains_key(&index) {
            match self.make_icon(index) {
                Some(b) => {
                    // 파일마다 아이콘이 다른 폴더(exe·바로 가기 모음)를 오래 다니면 끝없이 늘지 않게 한 번씩 비운다 (보이는 것은 바로 다시 만든다)
                    if self.icons.len() >= MAX_ICONS {
                        self.icons.clear();
                    }
                    self.icons.insert(index, b);
                }
                None => return,
            }
        }
        let bmp = &self.icons[&index];
        unsafe {
            self.rt().DrawBitmap(bmp, Some(&d2d(r)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }

    /// 앱 로고(번개 틈이 가르는 폴더, sakadu::icons::LOGO_*)를 색 c로 r 가운데에 그린다 (밝은 테마에서는 어둡게, 어두운 테마에서는 밝게).
    /// 그림 파일을 줄여 쓰지 않고 도형을 칠한다: 판의 왼쪽 위를 픽셀 경계에 맞춰 어느 배율에서도 가장자리가 또렷하다
    pub fn app_icon(&self, r: R, c: Color) {
        if self.rt.is_none() {
            return;
        }
        let mut cache = self.logo.borrow_mut();
        if cache.is_none() {
            *cache = self.logo_geometry();
        }
        let Some(geo) = cache.as_ref() else { return };
        let brush = self.brush(c);
        self.on_board(r, r.w().min(r.h()), sakadu::icons::LOGO_VIEW, |rt, _| unsafe { rt.FillGeometry(geo, brush, None) });
    }

    /// 로고 도형(판 좌표): 폴더에서 번개 틈 선을 틈 폭만큼 넓힌 자리를 뺀 것. 만들지 못하면 None
    fn logo_geometry(&self) -> Option<ID2D1PathGeometry> {
        use sakadu::icons::{LOGO_FOLDER, LOGO_GAP, LOGO_GAP_W};
        // 곡선을 펼 때의 허용 오차 (판 단위). 판 1이 화면에서 1~3화소라 기본값(0.25)으로는 폴더 모서리가 각져 보인다
        const TOLERANCE: f32 = 0.01;
        let (folder, line) = (self.path_geometry(LOGO_FOLDER)?, self.path_geometry(LOGO_GAP)?);
        unsafe {
            let gap = self.factory.CreatePathGeometry().ok()?;
            let sink = gap.Open().ok()?;
            // 넓힌 선은 제 자신과 겹칠 수 있어 겹친 곳도 안으로 친다
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            // 기본 선 모양: 잘린 끝, 뾰족한 이음 (번개의 꺾인 곳이 뾰족하다)
            line.Widen(LOGO_GAP_W, None::<&ID2D1StrokeStyle>, None, TOLERANCE, &sink).ok()?;
            sink.Close().ok()?;
            let out = self.factory.CreatePathGeometry().ok()?;
            let sink = out.Open().ok()?;
            folder.CombineWithGeometry(&gap, D2D1_COMBINE_MODE_EXCLUDE, None, TOLERANCE, &sink).ok()?;
            sink.Close().ok()?;
            Some(out)
        }
    }

    /// 백그라운드에서 만든 픽셀(미리 곱한 BGRA)을 비트맵으로 올린다. 렌더 타깃이 아직 없으면 false
    pub fn add_thumb(&mut self, key: String, w: u32, h: u32, pixels: &[u8]) -> bool {
        let Some(rt) = &self.rt else { return false };
        let Some(bmp) = bgra_bitmap(rt, w, h, pixels, D2D1_ALPHA_MODE_PREMULTIPLIED) else { return false };
        make_room(&mut self.thumbs, w as u64 * h as u64, |b| {
            let s = unsafe { b.GetPixelSize() };
            s.width as u64 * s.height as u64
        });
        self.clock += 1;
        self.thumbs.insert(key, (bmp, self.clock));
        true
    }

    /// 그 키의 그림이 캐시에 있으면 방금 쓴 것으로 표시하고 true. 그리지는 않는다
    /// (미리 만들어 둔 PDF 쪽이 다른 그림보다 먼저 밀려나지 않게)
    pub fn keep_thumb(&mut self, key: &str) -> bool {
        self.touch(key).is_some()
    }

    /// 캐시에 그 키의 그림이 있으면 방금 쓴 것으로 표시하고 돌려준다
    fn touch(&mut self, key: &str) -> Option<ID2D1Bitmap> {
        self.clock += 1;
        let clock = self.clock;
        let (bmp, used) = self.thumbs.get_mut(key)?;
        *used = clock;
        Some(bmp.clone())
    }

    /// 썸네일을 r에 꼭 맞게 늘이거나 줄여 그린다 (PDF 쪽: 비율이 같은 그림이라 맞추기만 한다). 캐시에 없으면 false
    pub fn thumb_fill(&mut self, key: &str, r: R) -> bool {
        let Some(bmp) = self.touch(key) else { return false };
        unsafe {
            self.rt().DrawBitmap(&bmp, Some(&d2d(r)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        true
    }

    /// 썸네일을 r 안에 비율을 지켜 가운데 그린다(키우지는 않는다). 캐시에 없으면 false
    pub fn thumb(&mut self, key: &str, r: R, opacity: f32) -> bool {
        let Some(bmp) = self.touch(key) else { return false };
        self.draw_fit(&bmp, r, opacity);
        true
    }

    /// 메모리에 풀어 둔 그림(미리 곱한 BGRA)을 r 안에 맞춰 그린다 (작업 공간 아이콘). 비트맵은 썸네일처럼 key로 기억해 두고,
    /// 버려졌으면(기기를 잃었거나 캐시가 찼으면) 픽셀에서 다시 올린다: 그리는 동안 파일을 읽지 않는다
    pub fn image(&mut self, key: &str, w: u32, h: u32, pixels: &[u8], r: R) {
        self.image_alpha(key, w, h, pixels, r, 1.0);
    }

    /// image와 같되 opacity(0~1)만큼 비쳐 보이게
    pub fn image_alpha(&mut self, key: &str, w: u32, h: u32, pixels: &[u8], r: R, opacity: f32) {
        if !self.thumb(key, r, opacity) && self.add_thumb(key.to_string(), w, h, pixels) {
            self.thumb(key, r, opacity);
        }
    }

    /// 비트맵을 r 안에 비율을 지켜 가운데 그린다 (키우지는 않는다)
    fn draw_fit(&self, bmp: &ID2D1Bitmap, r: R, opacity: f32) {
        let px = unsafe { bmp.GetPixelSize() };
        let scale = self.dpi / 96.0;
        let (nw, nh) = (px.width as f32 / scale, px.height as f32 / scale);
        let k = (r.w() / nw).min(r.h() / nh).min(1.0);
        let (w, h) = (nw * k, nh * k);
        let (x, y) = ((r.l + r.r - w) / 2.0, (r.t + r.b - h) / 2.0);
        let dst = R::new(x.round(), y.round(), (x + w).round(), (y + h).round());
        unsafe {
            self.rt().DrawBitmap(bmp, Some(&d2d(dst)), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }

    /// 움직이는 gif의 프레임들(미리 곱한 BGRA)을 올린다. 앞의 것은 버린다. 렌더 타깃이 없거나 만들지 못했으면 false
    pub fn set_anim(&mut self, key: String, frames: &[(u32, u32, Vec<u8>)]) -> bool {
        self.anim = None;
        let Some(rt) = &self.rt else { return false };
        let mut out = Vec::with_capacity(frames.len());
        for (w, h, px) in frames {
            let Some(bmp) = bgra_bitmap(rt, *w, *h, px, D2D1_ALPHA_MODE_PREMULTIPLIED) else { return false };
            out.push(bmp);
        }
        self.anim = Some((key, out));
        true
    }

    /// 올려 둔 gif 프레임들의 썸네일 키
    pub fn anim_key(&self) -> Option<&str> {
        self.anim.as_ref().map(|(k, _)| k.as_str())
    }

    pub fn clear_anim(&mut self) {
        self.anim = None;
    }

    /// gif의 i번째 프레임을 썸네일처럼 그린다. 그 키의 프레임이 없으면 false
    pub fn anim_frame(&self, key: &str, i: usize, r: R, opacity: f32) -> bool {
        let Some(bmp) = self.anim.as_ref().filter(|(k, _)| k == key).and_then(|(_, f)| f.get(i)) else { return false };
        self.draw_fit(bmp, r, opacity);
        true
    }

    /// 그 재생기의 장면을 올려 두었는지
    pub fn has_video(&self, id: u64) -> bool {
        self.video.as_ref().is_some_and(|(k, _)| *k == id)
    }

    /// 동영상 장면(BGRA, 알파는 쓰지 않는다)을 올린다. 같은 재생기의 같은 크기면 있던 비트맵에 덮어쓴다. 렌더 타깃이 없으면 false
    pub fn set_video(&mut self, id: u64, w: u32, h: u32, pixels: &[u8]) -> bool {
        let Some(rt) = &self.rt else { return false };
        if w == 0 || h == 0 || (pixels.len() as u64) < u64::from(w) * u64::from(h) * 4 {
            return false;
        }
        if let Some((k, bmp)) = &self.video
            && *k == id
            && unsafe { bmp.GetPixelSize() } == (D2D_SIZE_U { width: w, height: h })
        {
            return unsafe { bmp.CopyFromMemory(None, pixels.as_ptr() as *const _, w * 4) }.is_ok();
        }
        let Some(bmp) = bgra_bitmap(rt, w, h, pixels, D2D1_ALPHA_MODE_IGNORE) else {
            self.video = None;
            return false;
        };
        self.video = Some((id, bmp));
        true
    }

    pub fn clear_video(&mut self) {
        self.video = None;
    }

    /// 올려 둔 동영상 장면을 r에 꼭 맞게 그린다. 그 재생기의 장면이 없으면 false
    pub fn draw_video(&self, id: u64, r: R) -> bool {
        let Some((_, bmp)) = self.video.as_ref().filter(|(k, _)| *k == id) else { return false };
        unsafe {
            self.rt().DrawBitmap(bmp, Some(&d2d(r)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        true
    }

    /// 긴 글(미리 보기)을 매번 다시 배치하지 않도록 레이아웃을 만들어 둔다
    pub fn layout(&self, s: &str, f: Font, w: f32) -> Option<IDWriteTextLayout> {
        let w16: Vec<u16> = s.encode_utf16().collect();
        self.text_layout(&w16, f, w.max(1.0), 1.0e6)
    }

    pub fn layout_height(l: &IDWriteTextLayout) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { l.GetMetrics(&mut m) }.map(|_| m.height).unwrap_or(0.0)
    }

    pub fn draw_layout(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color) {
        unsafe {
            self.rt().DrawTextLayout(windows_numerics::Vector2 { X: x, Y: y }, l, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }

    fn make_icon(&self, index: i32) -> Option<ID2D1Bitmap> {
        unsafe {
            let hicon = ImageList_GetIcon(self.imagelist, index, ILD_NORMAL);
            if hicon.is_invalid() {
                return None;
            }
            let bmp = (|| -> Result<ID2D1Bitmap> {
                let src = self.wic.CreateBitmapFromHICON(hicon)?;
                let conv = self.wic.CreateFormatConverter()?;
                conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
                self.rt().CreateBitmapFromWicBitmap(&conv, None)
            })();
            let _ = DestroyIcon(hicon);
            bmp.ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 캐시는 한도 아래로 들어갈 때까지 오래된 것부터 버린다: 작은 것이 가득한 뒤 큰 것이 와도 한도를 넘지 않는다
    #[test]
    fn the_thumbnail_cache_stays_under_its_limit() {
        let mut cache: HashMap<String, (u64, u64)> = HashMap::new();
        let mut clock = 0u64;
        let mut put = |cache: &mut HashMap<String, (u64, u64)>, key: String, px: u64| {
            make_room(cache, px, |b| *b);
            clock += 1;
            cache.insert(key, (px, clock));
        };
        // 작은 목록 썸네일 300장
        for i in 0..300 {
            put(&mut cache, format!("s{i}"), 20_000);
        }
        // 큰 미리 보기 30장 (1536×1536)
        for i in 0..30 {
            put(&mut cache, format!("b{i}"), 1536 * 1536);
            let total: u64 = cache.values().map(|v| v.0).sum();
            assert!(total <= MAX_THUMB_PIXELS && cache.len() <= MAX_THUMBS, "after big {i}: {total} px in {} entries", cache.len());
            assert!(cache.contains_key(&format!("b{i}")), "the newest one stays");
        }
        // 가장 최근 큰 것들이 남고 오래된 작은 것부터 빠졌다
        assert!(cache.contains_key("b29") && cache.contains_key("b28") && !cache.contains_key("s0"));
        // 한도 안이면 버리지 않는다
        let mut small: HashMap<String, (u64, u64)> = (0..10).map(|i| (format!("k{i}"), (100, i))).collect();
        make_room(&mut small, 100, |b| *b);
        assert_eq!(small.len(), 10);
    }

    /// 픽셀에 맞춘 글자 자리는 원래 자리보다 좁아지지 않고, 양 끝은 픽셀 경계에 놓인다 (100%·125%·150%·175%)
    #[test]
    fn snapped_text_span_never_gets_narrower() {
        for k in [1.0f32, 1.25, 1.5, 1.75] {
            for i in 0..400 {
                let l = 700.0 + i as f32 * 0.137;
                for w in [29.6f32, 34.0, 34.4, 61.25, 120.8] {
                    let (sl, sr) = snap_span(l, l + w, k);
                    assert!(sr - sl >= w - 0.02, "k {k} l {l} w {w}: {sl}..{sr}");
                    assert!(sr - sl < w + 2.0 / k, "k {k} l {l} w {w}: {sl}..{sr}");
                    for v in [sl, sr] {
                        assert!(((v * k).round() - v * k).abs() < 0.01, "k {k}: {v} is not on a pixel");
                    }
                    assert!((sl - l).abs() <= 0.5 / k + 0.001);
                }
            }
        }
        // 이미 픽셀에 놓인 자리는 그대로
        assert_eq!(snap_span(10.0, 44.0, 1.0), (10.0, 44.0));
    }
}
