//! 라이트/다크/고대비 색상 팔레트. 칸·탭·파일 줄·메뉴의 상태 표시(활성 칸의 지금 탭, 선택, 키보드 포커스 등)는 모두 여기 값을 쓴다.
//! 운영 체제의 설정(어두운 모드, 고대비, 강조 색)은 `System`으로 받아, Windows와 맥이 같은 규칙으로 테마를 정한다

pub use crate::draw::Color;

/// 둥글기: 팝업, 파일 줄·메뉴 줄, 단추 (칸 카드는 app.rs RADIUS, 칩·고르기 판은 알약)
pub const R_PANE: f32 = 10.0;
pub const R_ROW: f32 = 6.0;
pub const R_CTRL: f32 = 10.0;
/// 키보드 포커스 테두리 두께
pub const FOCUS_W: f32 = 1.25;

/// 칸이 여럿일 때 지금 칸이 아닌 칸의 면: 칸 면에서 창 바탕 쪽으로 가라앉는다.
/// 밝게는 바탕과 1.08:1 이상 떨어지게 덜 섞고(경계선이 없다), 어둡게는 반만 섞는다(1px 칸 테두리가 경계를 그린다)
pub fn sunk(t: &Theme) -> Color {
    mix(t.pane, t.window, if t.dark { 0.5 } else { 0.35 })
}

const fn hex(v: u32) -> Color {
    Color {
        r: ((v >> 16) & 0xFF) as f32 / 255.0,
        g: ((v >> 8) & 0xFF) as f32 / 255.0,
        b: (v & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

/// 테마를 정할 때 운영 체제에 묻는 것 (Windows: 레지스트리·시스템 색, 맥: 외관 설정)
pub trait System {
    /// 앱 모드가 어둡게인지
    fn prefers_dark(&self) -> bool;
    /// 고대비 모드가 켜져 있으면 그 색: 창, 글자, 강조, 강조 위 글자, 흐린 글자, 링크, 단추 면
    fn high_contrast(&self) -> Option<[Color; 7]>;
    /// 운영 체제 강조 색. 밝은 테마에는 진한 변형, 어두운 테마에는 밝은 변형
    fn accent(&self, dark: bool) -> Option<Color>;
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Windows 고대비 모드 (시스템 색을 그대로 쓴다)
    pub high_contrast: bool,
    pub window: Color,
    pub pane: Color,
    pub strip: Color,
    pub field: Color,
    pub text: Color,
    pub dim: Color,
    /// 목록의 날짜·유형·크기 열. dim보다 한 단계 옅어 파일 이름이 먼저 읽힌다 (사용자 결정 2026-12-17).
    /// 칸 바탕과 가라앉은 칸 위에서만 쓰고, 마우스를 올리거나 고른 줄에서는 dim으로 (그 바탕에서는 4.5:1이 안 된다)
    pub meta: Color,
    pub faint: Color,
    pub border: Color,
    pub hover: Color,
    /// 활성 칸에서 선택한 파일 (바탕·글자)
    pub sel: Color,
    pub sel_text: Color,
    /// 비활성 칸에 남아 있는 선택
    pub sel_inactive: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub thumb: Color,
    /// 칸의 경계. 칸이 여럿일 때 지금 칸만 강조 색의 옅은 선으로 바뀐다 (ui::paint의 border)
    pub pane_border: Color,
    /// 옅은 강조 색(accent_soft) 바탕 위의 강조 색 글자·아이콘 (필터 칩). 어느 강조 색에서도 또렷하게 맞춘다
    pub chip_text: Color,
    /// 키보드 포커스 테두리
    pub focus: Color,
    /// 창 바탕 위의 단추판 (도구 막대 단추, 고르기 판, 레일의 +). 창 바탕과 같은 빛에서 한 단계 진하게(어두운 테마는 밝게)
    pub control: Color,
}

impl Theme {
    pub const LIGHT: Theme = Theme {
        dark: false,
        high_contrast: false,
        // 흰 칸이 바탕 위에 떠 보이게 한 단계 진하게 (칸 대 창 1.13:1, #181. 어둡게는 1.11:1)
        window: hex(0xEFF1F4),
        pane: hex(0xFFFFFF),
        strip: hex(0xF4F5F7),
        field: hex(0xF0F2F5),
        text: hex(0x1B1C1F),
        // dim과 faint는 체감 대비로 10 이상 떨어뜨린다 (칸 위 Lc 86.4 / 75.8). faint는 진해진 창 바탕 위에서도 4.5:1 이상
        dim: hex(0x50545C),
        meta: hex(0x6E737C),
        faint: hex(0x686D76),
        border: hex(0xDCDFE4),
        hover: hex(0xF0F1F3),
        sel: hex(0xD5E4FD),
        sel_text: hex(0x1B1C1F),
        sel_inactive: hex(0xE6E8EC),
        accent: hex(0x2F6FEB),
        accent_soft: hex(0xE1EAFC),
        thumb: hex(0xC4C8CF),
        pane_border: hex(0xD5D8DD),
        chip_text: hex(0x2F6FEB),
        focus: hex(0x6A6F78),
        control: hex(0xE0E1E4),
    };

    /// 라이트를 뒤집지 않고 어두운 바탕에서의 명암에 맞췄다: 활성 칸의 지금 탭은 밝은 회색, 선택은 어두운 파랑
    pub const DARK: Theme = Theme {
        dark: true,
        high_contrast: false,
        window: hex(0x141518),
        pane: hex(0x1E1F23),
        strip: hex(0x18191C),
        field: hex(0x2A2C31),
        text: hex(0xE7E8EB),
        // 어두운 바탕의 회색 글자는 같은 WCAG 대비라도 밝은 테마보다 흐리게 읽혀서 체감 대비(APCA)로 맞췄다 (#166)
        dim: hex(0xB8BBC2),
        // 어둡게는 아직 dim 그대로 (밝게에서 써 보고 정한다)
        meta: hex(0xB8BBC2),
        faint: hex(0x93969E),
        border: hex(0x2E3036),
        hover: hex(0x27292E),
        sel: hex(0x23406F),
        sel_text: hex(0xF2F4F7),
        sel_inactive: hex(0x30333A),
        accent: hex(0x5B9BFF),
        accent_soft: hex(0x1F3354),
        thumb: hex(0x4B4E56),
        pane_border: hex(0x34363C),
        chip_text: hex(0x5B9BFF),
        focus: hex(0xA3A8B2),
        control: hex(0x262729),
    };

    /// 고대비 모드: 시스템 색으로만 만든다. 활성 칸의 지금 탭과 선택은 강조(Highlight), 포커스는 HotLight 색
    fn high_contrast(window: Color, text: Color, highlight: Color, highlight_text: Color, gray: Color, hot: Color, face: Color) -> Theme {
        let dark = window.r * 0.299 + window.g * 0.587 + window.b * 0.114 < 0.5;
        let soft = mix(window, text, 0.18);
        Theme {
            dark,
            high_contrast: true,
            window,
            pane: window,
            strip: face,
            field: window,
            text,
            dim: text,
            meta: text,
            faint: gray,
            border: text,
            hover: soft,
            sel: highlight,
            sel_text: highlight_text,
            sel_inactive: mix(window, text, 0.3),
            accent: highlight,
            accent_soft: mix(window, highlight, 0.3),
            thumb: text,
            pane_border: text,
            chip_text: text,
            focus: hot,
            control: window,
        }
    }

    /// 설정의 테마("system"·"light"·"dark")와 강조 색(ACCENTS의 키)에 맞춘 색. 운영 체제 고대비 모드면 그 색을 따른다.
    /// SAKADU_THEME=dark|light|contrast가 있으면 테마는 그것을 따른다 (스크린샷·시험용, contrast는 '고대비 검정' 색)
    pub fn resolve(mode: &str, accent: &str, sys: &impl System) -> Theme {
        let forced = std::env::var("SAKADU_THEME").ok();
        if forced.as_deref() == Some("contrast") {
            return Self::high_contrast(hex(0x000000), hex(0xFFFFFF), hex(0x1AEBFF), hex(0x000000), hex(0x3FF23F), hex(0xFFFF00), hex(0x000000));
        }
        if forced.is_none()
            && let Some([window, text, highlight, highlight_text, gray, hot, face]) = sys.high_contrast()
        {
            return Self::high_contrast(window, text, highlight, highlight_text, gray, hot, face);
        }
        let dark = match forced.as_deref() {
            Some("dark") => true,
            Some("light") => false,
            _ => match mode {
                "dark" => true,
                "light" => false,
                _ => sys.prefers_dark(),
            },
        };
        let mut t = if dark { Self::DARK } else { Self::LIGHT };
        // 기본 파랑은 손으로 맞춘 색을 그대로 쓰고, 나머지는 강조 색을 바탕색에 섞어 만든다
        if accent != "blue"
            && let Some(c) = accent_color(accent, dark, sys)
        {
            t.accent = c;
            t.accent_soft = mix(t.pane, c, if dark { 0.22 } else { 0.12 });
            t.sel = mix(t.pane, c, if dark { 0.35 } else { 0.2 });
        }
        // 활성 칸의 지금 탭 칩 글자도 강조 색을 따르되, 옅은 강조 색 바탕 위에서 또렷하게
        t.chip_text = chip_text(t.accent, t.accent_soft, t.text);
        // 창 바탕과 회색들(띠, 입력 칸, 올렸을 때, 비활성 선택, 테두리, 스크롤 막대)은 강조 색을 품지 않는다:
        // 강조 색(작업 공간 색)을 바꿔도 바탕은 그대로이고, 상태를 나타내는 곳(선택, 지금 탭, 켜진 것)만 바뀐다
        // 단추판: 창 바탕에서 글자 색 쪽으로 한 단계 (밝은 테마는 진하게, 어두운 테마는 밝게). 바탕과 같은 빛이라 떠 보이지 않는다
        t.control = mix(t.window, t.text, if dark { CONTROL_DARK } else { CONTROL_LIGHT });
        t
    }
}

/// 글자와 바탕의 체감 대비 (APCA Lc, 절댓값 0~106쯤). WCAG 대비는 청록·주황 같은 중간 밝기 색에
/// 검은 글자를 고르는 경향이 있어, 사람이 실제로 읽기 쉬운 쪽에 가까운 APCA를 쓴다
pub fn apca(text: Color, bg: Color) -> f32 {
    let y = |c: Color| {
        let y = 0.2126729 * c.r.powf(2.4) + 0.7151522 * c.g.powf(2.4) + 0.0721750 * c.b.powf(2.4);
        if y < 0.022 { y + (0.022 - y).powf(1.414) } else { y }
    };
    let (yt, yb) = (y(text), y(bg));
    let s = if yb > yt { (yb.powf(0.56) - yt.powf(0.57)) * 1.14 } else { (yb.powf(0.65) - yt.powf(0.62)) * 1.14 };
    if s.abs() < 0.1 { 0.0 } else { (s.abs() - 0.027) * 100.0 }
}

/// 색 면 위에 올릴 그림 색: 흰색과 검정 가운데 더 또렷한 쪽
pub fn ink_on(bg: Color) -> Color {
    let white = Color::WHITE;
    let black = Color { r: 0.07, g: 0.08, b: 0.10, a: 1.0 };
    if apca(white, bg) >= apca(black, bg) { white } else { black }
}

/// 단추판을 창 바탕에서 글자 색 쪽으로 옮기는 양: 밝은 테마(진하게), 어두운 테마(밝게)
const CONTROL_LIGHT: f32 = 0.085;
const CONTROL_DARK: f32 = 0.07;

/// 탭 칩 글자(13px 굵게)에 필요한 체감 대비
const CHIP_LC: f32 = 68.0;

/// 활성 칸의 지금 탭 칩 글자: 옅은 강조 색(soft) 바탕 위의 강조 색. 충분히 또렷하지 않으면
/// 본문 글자 색(ink) 쪽으로 조금씩 옮긴다 (밝은 테마는 어둡게, 어두운 테마는 밝게)
pub fn chip_text(accent: Color, soft: Color, ink: Color) -> Color {
    let mut fg = accent;
    for _ in 0..20 {
        if apca(fg, soft) >= CHIP_LC {
            break;
        }
        fg = mix(fg, ink, 0.08);
    }
    fg
}

/// 강조 색: (설정 키, 이름, 밝은 테마 색, 어두운 테마 색). "system"은 운영 체제 강조 색
pub const ACCENTS: [(&str, &str, u32, u32); 7] = [
    ("system", "Windows 강조 색", 0, 0),
    ("blue", "파랑", 0x2F6FEB, 0x5B9BFF),
    ("green", "초록", 0x1E9E5A, 0x4CC38A),
    ("purple", "보라", 0x7B4DE0, 0xA98BFF),
    ("orange", "주황", 0xD9731A, 0xFFA552),
    ("pink", "분홍", 0xD6457C, 0xFF7EB0),
    ("teal", "청록", 0x0F9AA8, 0x3CC8D6),
];

pub fn accent_color(key: &str, dark: bool, sys: &impl System) -> Option<Color> {
    if key == "system" {
        return sys.accent(dark);
    }
    ACCENTS.iter().find(|a| a.0 == key).map(|a| hex(if dark { a.3 } else { a.2 }))
}

/// 두 색을 섞는다 (k=0이면 a, 1이면 b). 결과는 불투명
pub fn mix(a: Color, b: Color, k: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * k, g: a.g + (b.g - a.g) * k, b: a.b + (b.b - a.b) * k, a: 1.0 }
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 지금 탭 칩 글자: 어떤 강조 색이든 옅은 강조 색 바탕 위에서 체감 대비(APCA) 60 이상이고, 강조 색에서 크게 벗어나지 않는다
    #[test]
    fn chip_text_stays_readable_on_every_accent() {
        for dark in [false, true] {
            let base = if dark { Theme::DARK } else { Theme::LIGHT };
            for a in &ACCENTS[1..] {
                let c = hex(if dark { a.3 } else { a.2 });
                let soft = mix(base.pane, c, if dark { 0.22 } else { 0.12 });
                let fg = chip_text(c, soft, base.text);
                assert!(apca(fg, soft) >= CHIP_LC, "{} dark={dark} {:?} Lc {}", a.0, fg, apca(fg, soft));
                assert!((fg.r - c.r).abs() < 0.5 && (fg.g - c.g).abs() < 0.5 && (fg.b - c.b).abs() < 0.5, "{} too far", a.0);
            }
        }
        // APCA 기준값: 흰 바탕 검은 글자는 100 안팎, 같은 색끼리는 0
        let white = hex(0xFFFFFF);
        assert!(apca(hex(0x000000), white) > 100.0);
        assert_eq!(apca(white, white), 0.0);
    }

    struct Sys(bool);
    impl System for Sys {
        fn prefers_dark(&self) -> bool {
            self.0
        }
        fn high_contrast(&self) -> Option<[Color; 7]> {
            None
        }
        fn accent(&self, _dark: bool) -> Option<Color> {
            None
        }
    }

    /// 밝기 L* (0~100)
    fn lightness(c: Color) -> f32 {
        let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let y = 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
        if y > 0.008856 { 116.0 * y.cbrt() - 16.0 } else { 903.3 * y }
    }

    /// 단추판은 어느 강조 색·밝기에서든 창 바탕과 밝기가 또렷이 다르다 (밝은 테마는 진하게, 어두운 테마는 밝게)
    #[test]
    fn controls_stand_out_from_the_window_on_every_accent() {
        for dark in [false, true] {
            for a in &ACCENTS[1..] {
                let t = Theme::resolve(if dark { "dark" } else { "light" }, a.0, &Sys(dark));
                let (w, c) = (lightness(t.window), lightness(t.control));
                let step = if dark { c - w } else { w - c };
                assert!(step >= 4.0, "{} dark={dark}: window L* {w:.1}, control L* {c:.1}", a.0);
                // 바탕은 참고 화면(#FAFAFA 바탕, #E1E1E1 고른 줄)처럼 밝게
                if !dark {
                    assert!(w > 94.0, "{}: window L* {w:.1}", a.0);
                }
            }
        }
    }

    /// 강조 색과 상관없는 색들: 바탕, 면, 회색, 글자
    fn neutrals(t: &Theme) -> [(&'static str, Color); 15] {
        [
            ("window", t.window),
            ("pane", t.pane),
            ("strip", t.strip),
            ("field", t.field),
            ("hover", t.hover),
            ("sel_inactive", t.sel_inactive),
            ("border", t.border),
            ("pane_border", t.pane_border),
            ("thumb", t.thumb),
            ("control", t.control),
            ("text", t.text),
            ("dim", t.dim),
            ("faint", t.faint),
            ("sel_text", t.sel_text),
            ("focus", t.focus),
        ]
    }

    /// 운영 체제 강조 색이 있는 시스템 (설정의 "system")
    struct SysAccent(Color);
    impl System for SysAccent {
        fn prefers_dark(&self) -> bool {
            false
        }
        fn high_contrast(&self) -> Option<[Color; 7]> {
            None
        }
        fn accent(&self, _dark: bool) -> Option<Color> {
            Some(self.0)
        }
    }

    /// 강조 색을 바꿔도 창 바탕·입력 칸·테두리·단추판 같은 회색은 그대로다. 바뀌는 것은 강조 색과 거기서 나온 색(선택, 옅은 강조)뿐
    #[test]
    fn neutral_colors_do_not_follow_the_accent() {
        for dark in [false, true] {
            let mode = if dark { "dark" } else { "light" };
            let base = if dark { Theme::DARK } else { Theme::LIGHT };
            let blue = Theme::resolve(mode, "blue", &Sys(dark));
            // 회색은 테마에 적힌 값 그대로다 (단추판만 창 바탕에서 계산)
            for ((name, got), (_, plain)) in neutrals(&blue).into_iter().zip(neutrals(&base)) {
                if name != "control" {
                    assert_eq!(got, plain, "{name} dark={dark}");
                }
            }
            for a in &ACCENTS[2..] {
                let t = Theme::resolve(mode, a.0, &Sys(dark));
                for ((name, got), (_, want)) in neutrals(&t).into_iter().zip(neutrals(&blue)) {
                    assert_eq!(got, want, "{}: {name} dark={dark}", a.0);
                }
                assert!(t.accent != blue.accent && t.sel != blue.sel && t.accent_soft != blue.accent_soft, "{} dark={dark}: the accent colors must change", a.0);
            }
            // 운영 체제 강조 색도 마찬가지
            let sys = Theme::resolve(mode, "system", &SysAccent(hex(0xC42B1C)));
            assert_eq!(sys.accent, hex(0xC42B1C));
            for ((name, got), (_, want)) in neutrals(&sys).into_iter().zip(neutrals(&blue)) {
                assert_eq!(got, want, "system: {name} dark={dark}");
            }
        }
    }

    /// 고른 줄의 글자는 어느 강조 색의 선택 바탕 위에서도 또렷하다 (활성 칸의 선택, 다른 칸에 남은 선택)
    #[test]
    fn selected_row_text_stays_readable_on_every_accent() {
        for dark in [false, true] {
            for a in &ACCENTS[1..] {
                let t = Theme::resolve(if dark { "dark" } else { "light" }, a.0, &Sys(dark));
                assert!(apca(t.sel_text, t.sel) >= 75.0, "{} dark={dark}: sel Lc {}", a.0, apca(t.sel_text, t.sel));
                assert!(apca(t.sel_text, t.sel_inactive) >= 75.0, "{} dark={dark}: sel_inactive Lc {}", a.0, apca(t.sel_text, t.sel_inactive));
            }
        }
    }

    /// WCAG 대비 (1~21)
    fn wcag(a: Color, b: Color) -> f32 {
        let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let y = |c: Color| 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
        let (ya, yb) = (y(a), y(b));
        (ya.max(yb) + 0.05) / (ya.min(yb) + 0.05)
    }

    /// 보조 글자(dim: 경로 앞부분, 열 머리글, 날짜·크기)는 칸·가라앉은 칸·고른 줄 바탕 위에서 4.5:1 이상이고 체감 대비도 60 이상이다.
    /// faint(개수 등 12px 글자)도 칸·가라앉은 칸·창 바탕 위에서 4.5:1 이상이다 (#181).
    /// 글자 세 단계(text > dim > faint)의 순서는 두 테마에서 같고, dim과 faint는 체감 대비로 10 이상 떨어진다 (#166, #181)
    #[test]
    fn secondary_text_is_readable_in_both_themes() {
        for t in [Theme::LIGHT, Theme::DARK] {
            let sunk = sunk(&t);
            for (name, bg) in [("pane", t.pane), ("sunk", sunk), ("sel_inactive", t.sel_inactive), ("hover", t.hover), ("window", t.window)] {
                assert!(wcag(t.dim, bg) >= 4.5, "dark={} dim on {name}: {:.2}", t.dark, wcag(t.dim, bg));
                assert!(wcag(t.faint, bg) >= 3.0, "dark={} faint on {name}: {:.2}", t.dark, wcag(t.faint, bg));
            }
            for (name, bg) in [("pane", t.pane), ("sunk", sunk), ("window", t.window)] {
                assert!(wcag(t.faint, bg) >= 4.5, "dark={} faint on {name}: {:.2}", t.dark, wcag(t.faint, bg));
            }
            assert!(apca(t.dim, t.pane).abs() - apca(t.faint, t.pane).abs() >= 10.0, "dark={} dim and faint are too close", t.dark);
            // 목록 보조 열: 쓰는 바탕(칸, 가라앉은 칸)에서 4.5:1 이상, dim보다 진하지 않게
            for (name, bg) in [("pane", t.pane), ("sunk", sunk)] {
                assert!(wcag(t.meta, bg) >= 4.5, "dark={} meta on {name}: {:.2}", t.dark, wcag(t.meta, bg));
                assert!(apca(t.meta, bg) <= apca(t.dim, bg), "dark={} meta darker than dim on {name}", t.dark);
            }
            for (name, bg) in [("pane", t.pane), ("sunk", sunk)] {
                assert!(apca(t.text, bg) >= 75.0, "dark={} text on {name}: Lc {:.0}", t.dark, apca(t.text, bg));
                assert!(apca(t.dim, bg) >= 60.0, "dark={} dim on {name}: Lc {:.0}", t.dark, apca(t.dim, bg));
                assert!(apca(t.faint, bg) >= 40.0, "dark={} faint on {name}: Lc {:.0}", t.dark, apca(t.faint, bg));
                assert!(apca(t.text, bg) > apca(t.dim, bg) && apca(t.dim, bg) > apca(t.faint, bg), "dark={} order on {name}", t.dark);
            }
        }
    }

    /// 칸이 바탕 위에 떠 보인다: 칸 면은 창 바탕과 1.10:1 이상 (두 테마), 다른 칸의 가라앉은 면은 밝게에서 1.08:1 이상
    /// (어둡게는 1px 칸 테두리가 경계를 그린다) (#181)
    #[test]
    fn panes_stand_out_from_the_window() {
        for t in [Theme::LIGHT, Theme::DARK] {
            assert!(wcag(t.pane, t.window) >= 1.10, "dark={} pane on window: {:.3}", t.dark, wcag(t.pane, t.window));
        }
        let t = Theme::LIGHT;
        assert!(wcag(sunk(&t), t.window) >= 1.08, "sunk pane on window: {:.3}", wcag(sunk(&t), t.window));
        assert!(wcag(t.pane, sunk(&t)) > 1.02, "the active pane still reads above the sunk ones");
    }

    struct Contrast;
    impl System for Contrast {
        fn prefers_dark(&self) -> bool {
            false
        }
        fn high_contrast(&self) -> Option<[Color; 7]> {
            Some([hex(0x000000), hex(0xFFFFFF), hex(0x1AEBFF), hex(0x000000), hex(0x3FF23F), hex(0xFFFF00), hex(0x202020)])
        }
        fn accent(&self, _dark: bool) -> Option<Color> {
            None
        }
    }

    /// 고대비 모드는 시스템 색만 쓴다: 설정의 테마·강조 색이 무엇이든 같다
    #[test]
    fn high_contrast_uses_only_system_colors() {
        let (window, text, highlight, face) = (hex(0x000000), hex(0xFFFFFF), hex(0x1AEBFF), hex(0x202020));
        for accent in ["blue", "orange", "teal", "system"] {
            let t = Theme::resolve("light", accent, &Contrast);
            assert!(t.high_contrast && t.dark, "{accent}");
            for (name, got, want) in [
                ("window", t.window, window),
                ("pane", t.pane, window),
                ("strip", t.strip, face),
                ("field", t.field, window),
                ("control", t.control, window),
                ("text", t.text, text),
                ("border", t.border, text),
                ("pane_border", t.pane_border, text),
                ("thumb", t.thumb, text),
                ("hover", t.hover, mix(window, text, 0.18)),
                ("sel_inactive", t.sel_inactive, mix(window, text, 0.3)),
                ("sel", t.sel, highlight),
                ("sel_text", t.sel_text, hex(0x000000)),
                ("accent", t.accent, highlight),
                ("accent_soft", t.accent_soft, mix(window, highlight, 0.3)),
                ("chip_text", t.chip_text, text),
                ("faint", t.faint, hex(0x3FF23F)),
                ("focus", t.focus, hex(0xFFFF00)),
            ] {
                assert_eq!(got, want, "{accent}: {name}");
            }
        }
    }
}
