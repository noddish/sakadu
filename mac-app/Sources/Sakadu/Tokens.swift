import AppKit

/// 디자인 값. 단일 출처는 design/mac-prototype/tokens.js: 이름과 값을 그대로 옮겼다. 바꿀 때는 tokens.js를 먼저 고친다.
/// 글꼴은 시스템 글꼴(영문·숫자 SF Pro, 한글 Apple SD Gothic Neo)이고 앱에 글꼴 파일을 넣지 않는다.
enum Tok {
    // 간격 (4pt 격자)
    static let spHair: CGFloat = 2
    static let spXS: CGFloat = 4
    static let spS: CGFloat = 8
    static let spM: CGFloat = 12
    static let spL: CGFloat = 16
    static let spXL: CGFloat = 24
    static let spXXL: CGFloat = 32

    // 크기
    static let row: CGFloat = 28  // ROW_H: 사이드바 줄, 경로 막대
    static let rowMac: CGFloat = 24  // ROW_H_MAC: 파일 줄 (Finder 밀도)
    static let ctrl: CGFloat = 32  // CTRL_H: 단추, 입력 칸
    static let tool: CGFloat = 36  // TOOL_H
    static let head: CGFloat = 44  // HEAD_H
    static let bar: CGFloat = 52  // BAR_H: 도구 막대
    static let icon: CGFloat = 16
    static let iconS: CGFloat = 12

    // 둥글기
    static let rCard: CGFloat = 14
    static let rCtrl: CGFloat = 10
    static let rRow: CGFloat = 6

    // 시안에서 정한 자리값
    static let sidebarWidth: CGFloat = 252  // .a-side
    static let sidebarRange: (CGFloat, CGFloat) = (210, 420)  // session::SIDE_W_RANGE
    static let tabStripH: CGFloat = 36  // 이어진 탭 줄
    static let tabMaxW: CGFloat = 176
    static let pathBarH: CGFloat = 28  // 경로 막대 = ROW_H
    static let crumbH: CGFloat = 20
    static let dateColW: CGFloat = 120
    static let sizeColW: CGFloat = 76
    static let kindColW: CGFloat = 152
}

/// 글자 단계 (tokens.js `type`). 행간은 줄 높이를 고정한 곳(파일 줄, 사이드바)에서 가운데 맞춤으로 쓴다
struct TypeStyle {
    let size: CGFloat
    let line: CGFloat
    let weight: NSFont.Weight
    /// 자간(pt). 0이면 SF의 크기별 자동 자간 그대로
    let track: CGFloat
    var mono = false

    var font: NSFont {
        mono ? .monospacedSystemFont(ofSize: size, weight: weight) : .systemFont(ofSize: size, weight: weight)
    }

    func attrs(_ color: NSColor, align: NSTextAlignment = .natural, truncate: NSLineBreakMode = .byTruncatingTail) -> [NSAttributedString.Key: Any] {
        let p = NSMutableParagraphStyle()
        p.lineBreakMode = truncate
        p.alignment = align
        var a: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color, .paragraphStyle: p]
        if track != 0 { a[.kern] = track }
        return a
    }

    static let title = TypeStyle(size: 15, line: 20, weight: .semibold, track: -0.2)  // T_TITLE
    static let body = TypeStyle(size: 13, line: 18, weight: .regular, track: 0)  // T_BODY
    static let strong = TypeStyle(size: 13, line: 18, weight: .semibold, track: 0)  // T_BODY_STRONG
    static let small = TypeStyle(size: 12, line: 16, weight: .regular, track: 0)  // T_SMALL
    static let label = TypeStyle(size: 11, line: 14, weight: .semibold, track: 0.1)  // T_LABEL
    static let mono = TypeStyle(size: 12, line: 18, weight: .regular, track: 0, mono: true)  // T_MONO
}

/// 색 (tokens.js `color.light` / `color.dark`). 밝게·어둡게는 맥 설정을 따라 저절로 바뀐다.
/// 선택 색만은 맥의 시스템 색을 쓴다: 기본값이 tokens의 selFill(#0064E1)과 같고, 사용자가 고른 강조 색을 따른다.
enum Pal {
    static let window = dyn(0xF1F2F4, 0x141518)
    static let pane = dyn(0xFFFFFF, 0x1E1F23)
    static let paneSunk = dyn(0xFAFAFB, 0x1A1B1E)
    static let strip = dyn(0xF4F5F7, 0x18191C)
    static let field = dyn(0xEEF0F3, 0x2A2C31)
    static let text = dyn(0x1B1C1F, 0xECEDEF)
    // 뒤의 두 값은 맥 설정 '대비 높이기'를 켰을 때 (tokens.js에는 없고 맥 앱에서만 쓴다: 글자는 더 진하게, 선과 바탕은 더 뚜렷하게)
    static let dim = dyn(0x5F636B, 0xA3A6AD, hc: (0x3A3D43, 0xD2D4D9))
    /// 글자에는 쓰지 않는다 (작은 글자의 대비가 모자란다). 경로 꺾쇠처럼 글자가 아닌 것에만
    static let faint = dyn(0x8A8E96, 0x7E828A, hc: (0x5F636B, 0xA3A6AD))
    static let sep = dynA((0, 0, 0, 0.08), (255, 255, 255, 0.08), hc: ((0, 0, 0, 0.35), (255, 255, 255, 0.40)))
    static let sepStrong = dynA((0, 0, 0, 0.14), (255, 255, 255, 0.14), hc: ((0, 0, 0, 0.50), (255, 255, 255, 0.55)))
    static let hover = dynA((27, 28, 31, 0.06), (255, 255, 255, 0.06), hc: ((27, 28, 31, 0.12), (255, 255, 255, 0.14)))
    static let press = dynA((27, 28, 31, 0.10), (255, 255, 255, 0.10), hc: ((27, 28, 31, 0.20), (255, 255, 255, 0.22)))
    static let accent = dyn(0x0A72EF, 0x4C9BFF)
    static let accentSoft = dyn(0xDCE8FD, 0x1F3354)
    static let selInactive = dyn(0xE2E4E8, 0x34373E)
    /// 이름표(툴팁) 바탕: style.css .tip
    static let tip = dyn(0x1D1E21, 0x3A3B40)

    static var selFill: NSColor { .selectedContentBackgroundColor }

    /// 작업 공간 색 (workspaces::COLORS, 값은 palette::ACCENTS). 빈 이름은 강조 색
    static func workspace(_ name: String) -> NSColor {
        switch name {
        case "blue": dyn(0x2F6FEB, 0x5B9BFF)
        case "green": dyn(0x1E9E5A, 0x4CC38A)
        case "purple": dyn(0x7B4DE0, 0xA98BFF)
        case "orange": dyn(0xD9731A, 0xFFA552)
        case "pink": dyn(0xD6457C, 0xFF7EB0)
        case "teal": dyn(0x0F9AA8, 0x3CC8D6)
        default: .controlAccentColor
        }
    }

    static func hex(_ v: UInt32, _ a: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: CGFloat((v >> 16) & 0xFF) / 255, green: CGFloat((v >> 8) & 0xFF) / 255, blue: CGFloat(v & 0xFF) / 255, alpha: a)
    }

    /// `hc`: '대비 높이기'를 켰을 때의 (밝게, 어둡게) 값. 없으면 평소 값
    static func dyn(_ light: UInt32, _ dark: UInt32, hc: (UInt32, UInt32)? = nil) -> NSColor {
        let l = hex(light), d = hex(dark)
        let hl = hc.map { hex($0.0) } ?? l, hd = hc.map { hex($0.1) } ?? d
        return NSColor(name: nil) { $0.isHighContrast ? ($0.isDark ? hd : hl) : ($0.isDark ? d : l) }
    }

    typealias RGBA = (CGFloat, CGFloat, CGFloat, CGFloat)

    static func dynA(_ light: RGBA, _ dark: RGBA, hc: (RGBA, RGBA)? = nil) -> NSColor {
        func c(_ v: RGBA) -> NSColor { NSColor(srgbRed: v.0 / 255, green: v.1 / 255, blue: v.2 / 255, alpha: v.3) }
        let l = c(light), d = c(dark)
        let hl = hc.map { c($0.0) } ?? l, hd = hc.map { c($0.1) } ?? d
        return NSColor(name: nil) { $0.isHighContrast ? ($0.isDark ? hd : hl) : ($0.isDark ? d : l) }
    }
}

extension NSAppearance {
    private static let four: [NSAppearance.Name] = [.aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua]
    var isDark: Bool {
        let m = bestMatch(from: Self.four)
        return m == .darkAqua || m == .accessibilityHighContrastDarkAqua
    }
    /// 맥 설정 › 손쉬운 사용 › 디스플레이 › 대비 높이기
    var isHighContrast: Bool {
        let m = bestMatch(from: Self.four)
        return m == .accessibilityHighContrastAqua || m == .accessibilityHighContrastDarkAqua
    }
}

extension NSImage {
    /// SF Symbol (이름표는 접근성용 설명)
    static func symbol(_ name: String, _ label: String? = nil, size: CGFloat = 13, weight: NSFont.Weight = .regular) -> NSImage? {
        NSImage(systemSymbolName: name, accessibilityDescription: label)?
            .withSymbolConfiguration(.init(pointSize: size, weight: weight))
    }
}
