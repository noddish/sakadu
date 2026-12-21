import AppKit
import SakaduBridge

/// 크기·간격·둥글기. 값의 단일 출처는 공용 코드 ui·palette (docs/design-rules.md 4장): 연결부로 받는다 (Windows와 같은 값).
/// 글꼴은 시스템 글꼴(영문·숫자 SF Pro, 한글 Apple SD Gothic Neo)이고 앱에 글꼴 파일을 넣지 않는다.
enum Tok {
    private static let m = Design.metrics

    // 간격 (4 격자)
    static let spHair = CGFloat(m.sp_hair)
    static let spXS = CGFloat(m.sp_xs)
    static let spS = CGFloat(m.sp_s)
    static let spM = CGFloat(m.sp_m)
    static let spL = CGFloat(m.sp_l)
    static let spXL = CGFloat(m.sp_xl)

    // 크기
    static let row = CGFloat(m.row_h)  // ROW_H: 줄 하나 (사이드바 줄, 경로 막대)
    static let ctrl = CGFloat(m.tool_h)  // TOOL_H: 단추, 입력 칸
    static let head = CGFloat(m.head_h)  // HEAD_H: 칸 머리 (탭 줄)
    static let bar = CGFloat(m.workbar_h)  // WORKBAR_H: 창 위 막대
    static let icon = CGFloat(m.icon)  // ICON: 아이콘 판
    static let margin = CGFloat(m.margin)  // MARGIN: 창 가장자리에서 칸까지
    static let gap = CGFloat(m.gap)  // GAP: 칸 사이
    static let pathH = CGFloat(m.path_h)  // PATH_H: 경로 줄
    static let footH = CGFloat(m.foot_h)  // FOOT_H: 아래 줄 (개수·보기 단추)
    static let navW = CGFloat(m.nav_w)  // NAV_W: 뒤로·앞으로 단추 너비

    // 둥글기·선·겹침
    static let rCard = CGFloat(m.radius)  // RADIUS: 칸·카드
    static let rCtrl = CGFloat(m.r_ctrl)  // R_CTRL: 단추, 입력 칸
    static let rRow = CGFloat(m.r_row)  // R_ROW: 줄, 칩
    static let focusW = CGFloat(m.focus_w)  // FOCUS_W: 키보드 포커스 테두리
    static let aHover = CGFloat(m.a_hover)  // A_HOVER: 올림 겹침
    static let aPress = CGFloat(m.a_press)  // A_PRESS: 누르는 중, 놓을 자리
    static let aDisabled = CGFloat(m.a_disabled)  // A_DISABLED: 꺼진 것
    static let shadowS = (depth: CGFloat(m.shadow_s_depth), strength: CGFloat(m.shadow_s_strength))  // SHADOW_S: 칸이 하나일 때 카드
    static let shadowM = (depth: CGFloat(m.shadow_m_depth), strength: CGFloat(m.shadow_m_strength))  // SHADOW_M: 칸이 여럿일 때 지금 칸
    static let activeBorderMix = CGFloat(m.active_border_mix)  // 지금 칸 테두리: 칸 면에서 강조 색 쪽으로 섞는 양
    static let tabSepAlpha = CGFloat(m.tab_sep_alpha)  // 탭 사이 구분선의 진하기 (dim 색에)
    static let tabSepH = CGFloat(m.tab_sep_h)  // 탭 사이 구분선의 높이
    static let headerH = CGFloat(m.header_h)  // HEADER_H: 열 머리
    static let chevW = CGFloat(m.chev_w)  // CHEV_W: 경로 조각 사이 꺾쇠 자리
    static let crumbPad = CGFloat(m.crumb_pad)  // CRUMB_PAD: 경로 조각 안 여백
    static let viewW = CGFloat(m.view_w)  // VIEW_W: 보기 방식 단추 폭
    static let findW = CGFloat(m.find_w)  // FIND_W: 칩 줄 돋보기 폭
    static let toolW = CGFloat(m.tool_w)  // TOOL_W: 작업 막대 단추 폭
    static let toolR = CGFloat(m.tool_r)  // TOOL_R: 작업 막대 단추 묶음의 모서리
    // 사이드바 (ui의 SIDE_…)
    static let sideRow = CGFloat(m.side_row_h)  // SIDE_ROW_H: 사이드바 줄
    static let sideLabelL = CGFloat(m.side_label_l)  // SIDE_LABEL_L: 줄 왼쪽에서 이름까지 (8 + 16 + 8)
    static let sideRowPad = CGFloat(m.side_row_pad)  // SIDE_ROW_PAD: 줄 왼쪽에서 아이콘까지
    static let sideHintH = CGFloat(m.side_hint_h)  // SIDE_HINT_H: 고정한 것이 없을 때의 안내 자리
    static let sideDividerH = CGFloat(m.side_divider_h)  // SIDE_DIVIDER_H: 두 묶음 사이 구분 줄
    static let sideGauge = NSSize(width: CGFloat(m.side_gauge_w), height: CGFloat(m.side_gauge_h))  // 드라이브 줄의 용량 막대
    static let indent = CGFloat(m.indent)  // INDENT: 그룹 안 항목·트리 한 단의 들여쓰기
    static let sideHeader = CGFloat(m.side_header_h)  // SIDE_HEADER_H: 사이드바 머리 (Workspace 이름·단추)
    // Workspace 보기 (ui::rail, ui::ws_carousel, ui::ws_switch)
    static let barW = CGFloat(m.bar_w)  // BAR_W: 레일 띠 두께
    static let railItem = CGFloat(m.rail_item)  // RAIL_ITEM: 레일 아이콘 한 변
    static let railPitch = CGFloat(m.rail_pitch)  // RAIL_PITCH: 아이콘 사이 거리
    static let railR = CGFloat(m.rail_r)  // 레일 아이콘 모서리
    static let railRingGap = CGFloat(m.rail_ring_gap)  // 지금 공간 고리까지 거리
    static let railImageInset = CGFloat(m.rail_image_inset)  // 고른 그림을 판 안쪽으로 들이는 폭
    static let carouselH = CGFloat(m.carousel_h)  // CAROUSEL_H: 회전판 전체 높이
    static let carouselTile = [CGFloat(m.carousel_tile.0), CGFloat(m.carousel_tile.1), CGFloat(m.carousel_tile.2)]  // 타일: 가운데·첫째 옆·둘째 옆
    static let carouselTileR = [CGFloat(m.carousel_tile_r.0), CGFloat(m.carousel_tile_r.1), CGFloat(m.carousel_tile_r.2)]
    static let switchIcon = CGFloat(m.switch_icon)  // SWITCH_ICON: 목록 단추 안의 공간 아이콘
    /// MINI (Windows src/app/sidebar.rs): 패널 머리의 작은 단추 (접기). 회전판이 이름 줄 오른쪽에 비우는 자리(24 + 8)와 같은 값
    static let mini: CGFloat = 24
    static let wsCompact = CGFloat(m.ws_compact)  // COMPACT: 사이드바를 접었을 때 남는 지금 공간 단추

    // 맥 앱에만 있는 자리값 (예전 시안 design/mac-prototype). 칸 짜임을 Windows처럼 바꿀 때 공용 값으로 옮긴다
    static let sidebarWidth: CGFloat = 252  // .a-side
    static let sidebarRange: (CGFloat, CGFloat) = (210, 420)  // session::SIDE_W_RANGE
    static let dateColW: CGFloat = 120
    static let sizeColW: CGFloat = 76
    static let kindColW: CGFloat = 152
    /// 좁은 칸을 옆으로 밀어 볼 때(설정 › 화면 › 좁은 칸) 이름 열에 남기는 폭 (ui::NAME_SCROLL_MIN, Windows와 같다)
    static let nameScrollMin = CGFloat(m.name_scroll_min)
}

/// 글자 단계 (docs/design-rules.md 3장). 크기·굵기·숫자 꼴은 공용 코드 typo에서 받는다 (Windows와 같은 값). 자간은 글꼴 기본값.
/// 줄 높이는 맥의 시스템 글꼴에 맞춘 값이고, 줄 높이를 고정한 곳(파일 줄, 사이드바)에서 가운데 맞춤으로 쓴다
struct TypeStyle {
    let size: CGFloat
    let line: CGFloat
    let weight: NSFont.Weight
    /// 고정폭 숫자 (날짜·크기·개수)
    var tnum = false
    var mono = false

    init(_ t: Design.Step, line: CGFloat) {
        let s = Design.type(t)
        size = CGFloat(s.size)
        weight = s.weight >= 600 ? .semibold : .regular
        tnum = s.tnum
        self.line = line
    }

    init(size: CGFloat, line: CGFloat, weight: NSFont.Weight, mono: Bool) {
        (self.size, self.line, self.weight, self.mono) = (size, line, weight, mono)
    }

    /// 고른 글꼴(family)이 있으면 그 글꼴, 없거나 그 굵기를 못 찾으면 맥 시스템 글꼴. 고정폭(Mono)은 늘 시스템 고정폭이다 (Windows도 Cascadia Mono 그대로)
    var font: NSFont {
        if mono { return .monospacedSystemFont(ofSize: size, weight: weight) }
        if let family = Self.family, let f = Self.picked(family, size: size, weight: weight, tnum: tnum) { return f }
        return tnum ? .monospacedDigitSystemFont(ofSize: size, weight: weight) : .systemFont(ofSize: size, weight: weight)
    }

    /// 설정에서 고른 글꼴 무리 (세션의 font). nil이면 기본 = 맥 시스템 글꼴 (Windows의 기본 맑은 고딕 자리. docs/design-rules.md 3.1)
    private(set) static var family: String?
    private static var cache: [String: NSFont] = [:]

    /// 고른 글꼴을 건다: 빈 글자나 이 맥에 없는 글꼴(예: Windows에서 고른 맑은 고딕)은 기본으로. 바뀌었으면 true
    @discardableResult
    static func setFamily(_ name: String) -> Bool {
        let next = name.isEmpty || !installed(name) ? nil : name
        guard next != family else { return false }
        family = next
        cache = [:]
        return true
    }

    /// 이 맥에 깔린 글꼴 무리인가
    static func installed(_ name: String) -> Bool { NSFontManager.shared.availableFontFamilies.contains(name) }

    /// 글꼴 무리에서 그 굵기에 가장 가까운 꼴 (600이 없는 글꼴은 맥이 가까운 굵기를 고른다). 고정폭 숫자는 OpenType tnum. 찾지 못하면 nil
    private static func picked(_ family: String, size: CGFloat, weight: NSFont.Weight, tnum: Bool) -> NSFont? {
        let key = "\(size)/\(weight.rawValue)/\(tnum)"
        if let f = cache[key] { return f }
        var d = NSFontDescriptor(fontAttributes: [.family: family, .traits: [NSFontDescriptor.TraitKey.weight: weight]])
        if tnum {
            d = d.addingAttributes([.featureSettings: [[NSFontDescriptor.FeatureKey.typeIdentifier: kNumberSpacingType,
                                                        NSFontDescriptor.FeatureKey.selectorIdentifier: kMonospacedNumbersSelector]]])
        }
        guard let f = NSFont(descriptor: d, size: size), f.familyName == family else { return nil }
        cache[key] = f
        return f
    }

    func attrs(_ color: NSColor, align: NSTextAlignment = .natural, truncate: NSLineBreakMode = .byTruncatingTail) -> [NSAttributedString.Key: Any] {
        let p = NSMutableParagraphStyle()
        p.lineBreakMode = truncate
        p.alignment = align
        return [.font: font, .foregroundColor: color, .paragraphStyle: p]
    }

    static let title = TypeStyle(.title, line: 20)  // Title: 작업 공간 이름, 설정 쪽 제목
    static let body = TypeStyle(.normal, line: 18)  // Normal·Name: 탭, 메뉴, 본문, 파일 이름
    static let strong = TypeStyle(.strong, line: 18)  // Strong
    static let meta = TypeStyle(.meta, line: 18)  // Meta: 날짜·크기 열 (고정폭 숫자)
    static let small = TypeStyle(.small, line: 16)  // Small: 설명, 개수 (고정폭 숫자)
    static let caption = TypeStyle(.caption, line: 16)  // Caption: 썸네일 아래 이름
    static let label = TypeStyle(.label, line: 16)  // Label: 구역 이름 (faint)
    static let mono = TypeStyle(size: 12, line: 18, weight: .regular, mono: true)  // Mono: 글 파일 미리 보기
}

/// 한 번 만들어 오래 쓰는 입력 칸·이름표의 글꼴. 다른 것은 그릴 때 TypeStyle.font를 읽어 저절로 따라온다.
/// 설정에서 글꼴을 바꾸면 apply가 여기 적힌 칸에 다시 건다
enum FontFollow {
    private final class Item {
        weak var view: NSControl?
        let font: () -> NSFont
        init(_ view: NSControl, _ font: @escaping () -> NSFont) { (self.view, self.font) = (view, font) }
    }
    private static var items: [Item] = []

    /// 칸에 글꼴을 걸고, 바뀌면 다시 건다
    static func add(_ view: NSControl, _ font: @escaping () -> NSFont) {
        view.font = font()
        items.removeAll { $0.view == nil }
        items.append(Item(view, font))
    }

    static func apply() {
        items.removeAll { $0.view == nil }
        for i in items { i.view?.font = i.font() }
    }
}

/// 색. 값의 단일 출처는 공용 코드 palette (docs/design-rules.md 2장): 연결부(sakadu_theme)로 밝게·어둡게 두 벌을 받아 두고,
/// 그릴 때 맥 설정(밝게·어둡게)에 맞는 벌을 고른다. 강조 색은 Windows와 같은 규칙이다: 지금 작업 공간의 색, 색을 고르지 않은 공간이면
/// 설정의 강조 색(세션의 accent, 기본 파랑). 바꾸는 곳은 `setAccent` 하나.
/// 맥 설정 '대비 높이기'를 켜면 글자·선·겹침을 더 진하게 한다 (Windows 고대비 모드의 색 묶음은 맥에 없다: 맥 앱만의 값)
enum Pal {
    static let window = role { $0.window }
    static let pane = role { $0.pane }
    /// 칸이 여럿일 때 지금 칸이 아닌 칸의 면 (palette::sunk)
    static let paneSunk = role { $0.sunk }
    static let strip = role { $0.strip }
    static let field = role { $0.field }
    static let text = role { $0.text }
    static let dim = role(hc: (0x3A3D43, 0xD2D4D9)) { $0.dim }
    static let faint = role(hc: (0x5F636B, 0xA3A6AD)) { $0.faint }
    /// 구분선 (border)
    static let sep = role(hcA: ((0, 0, 0, 0.35), (255, 255, 255, 0.40))) { $0.border }
    /// 칸·카드 테두리 (pane_border)
    static let sepStrong = role(hcA: ((0, 0, 0, 0.50), (255, 255, 255, 0.55))) { $0.pane_border }
    /// 줄·단추에 올렸을 때의 겹침 (밝게 검정 6%, 어둡게 흰색 6%)
    static let hover = overlay(Tok.aHover, hc: 2)
    /// 누르는 중, 지금 위치 (밝게 검정 10%, 어둡게 흰색 10%)
    static let press = overlay(Tok.aPress, hc: 2)
    static let accent = role { $0.accent }
    /// 옅은 강조 바탕 (지금 탭 칩, 필터 칩)
    static let accentSoft = role { $0.accent_soft }
    /// 옅은 강조 바탕 위 강조 글자
    static let chipText = role { $0.chip_text }
    /// 지금 칸의 선택 바탕과 그 위 글자
    static let selFill = role { $0.sel }
    static let selText = role { $0.sel_text }
    /// 다른 칸(키보드가 없는 목록)에 남은 선택
    static let selInactive = role { $0.sel_inactive }
    /// 함께 고른 탭의 바탕 (#159): 칸 면과 지금 탭 바탕(accentSoft)을 반씩. 대비 높이기에서는 sepStrong 1px 테두리를 더한다
    static let picked = role { $0.picked }
    /// 키보드 포커스 테두리 (Tok.focusW)
    static let focus = role { $0.focus }
    /// 단추판
    static let control = role { $0.control }
    /// 스크롤 막대 손잡이
    static let thumb = role { $0.thumb }
    /// 이름표(툴팁) 바탕 (예전 시안 style.css .tip. 맥 앱만의 값)
    static let tip = dyn(0x1D1E21, 0x3A3B40)

    /// 설정의 강조 색 키 (세션의 accent): 색을 고르지 않은 작업 공간의 색
    private(set) static var settingsAccent = "blue"
    /// 지금 강조 색 키 (지금 작업 공간의 색, 없으면 settingsAccent)
    private(set) static var accentKey = "blue"

    /// 강조 색을 정한다 (Windows의 accent_key와 같은 규칙: 공간 색이 있으면 그것, 없으면 설정의 강조 색). 바뀌었으면 true: 부른 쪽이 다시 그린다
    @discardableResult
    static func setAccent(space: String, settings: String) -> Bool {
        let key = space.isEmpty ? settings : space
        guard key != accentKey || settings != settingsAccent else { return false }
        settingsAccent = settings
        accentKey = key
        ThemeBox.shared.resolve(accent: key)
        return true
    }

    /// 맥의 강조 색이 바뀌었다: "system"을 쓰고 있으면 다시 정한다. 바뀌었으면 true
    static func systemAccentChanged() -> Bool {
        guard accentKey == "system" else { return false }
        ThemeBox.shared.resolve(accent: accentKey)
        return true
    }

    /// 작업 공간 색 (workspaces::COLORS, 값은 palette::ACCENTS). 빈 이름은 설정의 강조 색 (Windows의 space_color와 같다)
    static func workspace(_ name: String) -> NSColor {
        let key = name.isEmpty ? settingsAccent : name
        if let l = Design.accentColor(key, dark: false), let d = Design.accentColor(key, dark: true) {
            let light = color(l), dark = color(d)
            return NSColor(name: nil) { $0.isDark ? dark : light }
        }
        // "system"이나 모르는 키: 맥의 강조 색으로 만든 테마의 강조 색
        let light = color(ThemeBox.system(dark: false)), dark = color(ThemeBox.system(dark: true))
        return key == "system" ? NSColor(name: nil) { $0.isDark ? dark : light } : accent
    }

    nonisolated static func hex(_ v: UInt32, _ a: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: CGFloat((v >> 16) & 0xFF) / 255, green: CGFloat((v >> 8) & 0xFF) / 255, blue: CGFloat(v & 0xFF) / 255, alpha: a)
    }

    /// 색 면(작업 공간 타일) 위의 그림 색: 흰색과 검정 가운데 더 또렷한 쪽 (지금 그리는 모습의 색으로 본다)
    static func inkOn(_ bg: NSColor) -> NSColor {
        guard let c = bg.usingColorSpace(.sRGB) else { return .white }
        return color(Design.inkOn(SakaduRgba(r: Float(c.redComponent), g: Float(c.greenComponent), b: Float(c.blueComponent), a: 1)))
    }

    nonisolated static func color(_ c: SakaduRgba) -> NSColor {
        NSColor(srgbRed: CGFloat(c.r), green: CGFloat(c.g), blue: CGFloat(c.b), alpha: CGFloat(c.a))
    }

    typealias RGBA = (CGFloat, CGFloat, CGFloat, CGFloat)

    /// 테마의 색 역할 하나. 그릴 때마다 지금 강조 색의 테마에서 읽는다. `hc`·`hcA`: '대비 높이기'를 켰을 때의 (밝게, 어둡게) 값
    private static func role(hc: (UInt32, UInt32)? = nil, hcA: (RGBA, RGBA)? = nil, _ pick: @escaping @Sendable (SakaduTheme) -> SakaduRgba) -> NSColor {
        let high: (NSColor, NSColor)? = hc.map { (hex($0.0), hex($0.1)) } ?? hcA.map { (rgba($0.0), rgba($0.1)) }
        return NSColor(name: nil) { ap in
            if ap.isHighContrast, let high { return ap.isDark ? high.1 : high.0 }
            return color(pick(ThemeBox.shared.theme(dark: ap.isDark)))
        }
    }

    /// 겹침 색: 밝게는 검정, 어둡게는 흰색을 alpha만큼. 대비 높이기에서는 hc배
    private static func overlay(_ alpha: CGFloat, hc: CGFloat) -> NSColor {
        dynA((0, 0, 0, alpha), (255, 255, 255, alpha), hc: ((0, 0, 0, alpha * hc), (255, 255, 255, alpha * hc)))
    }

    private static func rgba(_ v: RGBA) -> NSColor { NSColor(srgbRed: v.0 / 255, green: v.1 / 255, blue: v.2 / 255, alpha: v.3) }

    /// `hc`: '대비 높이기'를 켰을 때의 (밝게, 어둡게) 값. 없으면 평소 값
    static func dyn(_ light: UInt32, _ dark: UInt32, hc: (UInt32, UInt32)? = nil) -> NSColor {
        let l = hex(light), d = hex(dark)
        let hl = hc.map { hex($0.0) } ?? l, hd = hc.map { hex($0.1) } ?? d
        return NSColor(name: nil) { $0.isHighContrast ? ($0.isDark ? hd : hl) : ($0.isDark ? d : l) }
    }

    static func dynA(_ light: RGBA, _ dark: RGBA, hc: (RGBA, RGBA)? = nil) -> NSColor {
        let l = rgba(light), d = rgba(dark)
        let hl = hc.map { rgba($0.0) } ?? l, hd = hc.map { rgba($0.1) } ?? d
        return NSColor(name: nil) { $0.isHighContrast ? ($0.isDark ? hd : hl) : ($0.isDark ? d : l) }
    }
}

/// 공용 코드가 정한 밝게·어둡게 테마 두 벌. 그릴 때(어느 줄에서든) 읽고, 강조 색이 바뀔 때만 고친다
nonisolated final class ThemeBox: @unchecked Sendable {
    static let shared = ThemeBox()
    private let lock = NSLock()
    private var light: SakaduTheme
    private var dark: SakaduTheme

    private init() {
        light = Design.theme(dark: false, accent: "blue", system: ThemeBox.system(dark: false))
        dark = Design.theme(dark: true, accent: "blue", system: ThemeBox.system(dark: true))
    }

    func theme(dark isDark: Bool) -> SakaduTheme {
        lock.lock()
        defer { lock.unlock() }
        return isDark ? dark : light
    }

    func resolve(accent: String) {
        let l = Design.theme(dark: false, accent: accent, system: Self.system(dark: false))
        let d = Design.theme(dark: true, accent: accent, system: Self.system(dark: true))
        lock.lock()
        (light, dark) = (l, d)
        lock.unlock()
    }

    /// 맥의 강조 색 (밝게·어둡게에서 각각 읽는다). 강조 색 키가 "system"일 때 쓴다
    static func system(dark: Bool) -> SakaduRgba {
        var out = SakaduRgba()
        NSAppearance(named: dark ? .darkAqua : .aqua)?.performAsCurrentDrawingAppearance {
            if let c = NSColor.controlAccentColor.usingColorSpace(.sRGB) {
                out = SakaduRgba(r: Float(c.redComponent), g: Float(c.greenComponent), b: Float(c.blueComponent), a: 1)
            }
        }
        return out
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
