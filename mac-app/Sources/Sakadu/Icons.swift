import AppKit
import SakaduBridge

/// 사카두 아이콘 (docs/design-rules.md 5장): Windows와 같은 그림이다.
/// 모양은 공용 코드 icons의 표(16 × 16 판 위의 경로)를 연결부로 받아 둥근 선으로 그린다. 화면 나누기·보기 그림은 공용 코드
/// (ui::draw_layout_icon, toolbar::draw_view_icon)처럼 코드로 그린다. 예외는 파일 종류 아이콘(시스템 그림)과 사용자가 고른 PNG.
/// 색이 없으면 템플릿 그림이라 놓인 자리의 색(contentTintColor)을 따른다. 색을 주면 그 색으로 그린다
nonisolated enum Icons {
    /// 경로 하나 (연결부의 것을 Swift 값으로 옮겨 둔다)
    struct Path: Sendable {
        let paint: UInt32
        let segs: [SakaduSeg]
    }

    /// 표의 모든 이름 (아이콘 판 그림과 시험용)
    static var names: [String] { (0..<sakadu_icon_count()).compactMap { sakadu_icon_name($0).map { String(cString: $0) } } }

    /// 그 이름의 경로들. 표에 없는 이름은 nil
    static func paths(_ name: String) -> [Path]? {
        sakadu_icon(name).map { paths(of: $0.pointee) }
    }

    static func paths(of icon: SakaduIcon) -> [Path] {
        (0..<icon.count).map { i in
            let p = icon.paths[i]
            return Path(paint: p.paint, segs: Array(UnsafeBufferPointer(start: p.segs, count: p.count)))
        }
    }

    /// 표의 아이콘을 size × size 그림으로 (이름표는 화면 읽기용). 이름을 여럿 주면 차례로 겹쳐 그린다 (켜진 핀: "pin-fill", "pin")
    static func image(_ names: String..., size: CGFloat = 16, label: String? = nil, color: NSColor? = nil) -> NSImage? {
        let all = names.compactMap(paths)
        guard all.count == names.count else { return nil }
        return make(NSSize(width: size, height: size), label: label, color: color) { r, c in all.forEach { draw($0, in: r, color: c) } }
    }

    /// 파일 종류 아이콘 (시스템 그림. 아이콘 세트의 예외): 폴더 (Windows도 폴더 줄은 모두 같은 폴더 아이콘)
    static var folder: NSImage { sized(NSWorkspace.shared.icon(for: .folder), 16) }

    /// 그 파일·디스크의 시스템 아이콘 (파일은 종류, 앱은 앱 그림, 디스크는 디스크 그림)
    static func file(_ path: String, size: CGFloat = 16) -> NSImage { sized(NSWorkspace.shared.icon(forFile: path), size) }

    static func sized(_ img: NSImage, _ side: CGFloat) -> NSImage {
        let copy = img.copy() as? NSImage ?? img
        copy.size = NSSize(width: side, height: side)
        return copy
    }

    /// 경로들을 r에 그린다: 선은 둥근 끝·이음, 굵기는 크기를 따른다 (icons::stroke_width). 그리는 곳은 위가 0인 좌표여야 한다.
    /// view는 경로 좌표의 판 폭 (아이콘은 정사각형 16), line은 그 판에서의 선 굵기 (기능 카드의 그림)
    static func draw(_ paths: [Path], in r: NSRect, color: NSColor, view: CGFloat = 16, line: CGFloat? = nil) {
        let k = r.width / view
        let width = line.map { $0 * k } ?? CGFloat(sakadu_icon_stroke(Float(r.width)))
        func pt(_ x: Float, _ y: Float) -> NSPoint { NSPoint(x: r.minX + CGFloat(x) * k, y: r.minY + CGFloat(y) * k) }
        color.set()
        for p in paths {
            let b = NSBezierPath()
            for s in p.segs {
                let v = s.pts
                switch s.kind {
                case 0: b.move(to: pt(v.0, v.1))
                case 1: b.line(to: pt(v.0, v.1))
                case 2: b.curve(to: pt(v.4, v.5), controlPoint1: pt(v.0, v.1), controlPoint2: pt(v.2, v.3))
                default: b.close()
                }
            }
            b.lineWidth = width
            b.lineCapStyle = .round
            b.lineJoinStyle = .round
            if p.paint != 0 { b.fill() }
            if p.paint != 2 { b.stroke() }
        }
    }

    /// 화면 나누기 그림 (ui::draw_layout_icon과 같은 모양: 18 × 14 둥근 네모와 가르는 선).
    /// saved는 저장 형식의 번호 (0 한 칸, 1 좌우, 2 위아래, 3 세 칸, 4 네 칸). 세 칸은 맥 앱의 나란히 세 칸으로 그린다 (Windows는 왼쪽 하나 + 오른쪽 위아래)
    static func layout(_ saved: UInt8, label: String? = nil, color: NSColor? = nil) -> NSImage {
        make(NSSize(width: 20, height: 16), label: label, color: color) { r, c in
            let ic = NSRect(x: r.midX - 9, y: r.midY - 7, width: 18, height: 14)
            c.set()
            let frame = NSBezierPath(roundedRect: ic.insetBy(dx: 0.65, dy: 0.65), xRadius: 2, yRadius: 2)
            frame.lineWidth = 1.3
            frame.stroke()
            func v(_ x: CGFloat) { NSRect(x: x - 0.65, y: ic.minY, width: 1.3, height: ic.height).fill() }
            func h(_ y: CGFloat, from l: CGFloat? = nil) { NSRect(x: l ?? ic.minX, y: y - 0.65, width: ic.maxX - (l ?? ic.minX), height: 1.3).fill() }
            switch saved {
            case 1: v(ic.midX)
            case 2: h(ic.midY)
            case 3:  // 왼쪽 하나 + 오른쪽 위아래
                v(ic.midX)
                h(ic.midY, from: ic.midX)
            case 4:
                v(ic.midX)
                h(ic.midY)
            default: break
            }
        }
    }

    /// 보기 단추 그림 (toolbar::draw_view_icon과 같은 모양, 판 16)
    enum View: Sendable {
        /// 큰 아이콘 · 보통 아이콘 · 작은 아이콘 · 목록(점과 긴 이름) · 자세히(이름과 다른 열)
        case huge, large, medium, small, list, details
    }

    static func view(_ kind: View, label: String? = nil, color: NSColor? = nil) -> NSImage {
        make(NSSize(width: 16, height: 16), label: label, color: color) { r, c in
            c.set()
            let (x, y) = (r.midX - 8, r.midY - 8)
            func sq(_ dx: CGFloat, _ dy: CGFloat, _ s: CGFloat) -> NSRect { NSRect(x: x + dx, y: y + dy, width: s, height: s) }
            func line(_ dx0: CGFloat, _ dx1: CGFloat, _ dy: CGFloat) {
                NSBezierPath(roundedRect: NSRect(x: x + dx0, y: y + dy - 0.75, width: dx1 - dx0, height: 1.5), xRadius: 0.75, yRadius: 0.75).fill()
            }
            func ring(_ rect: NSRect, _ radius: CGFloat, _ w: CGFloat) {
                let p = NSBezierPath(roundedRect: rect.insetBy(dx: w / 2, dy: w / 2), xRadius: radius, yRadius: radius)
                p.lineWidth = w
                p.stroke()
            }
            switch kind {
            case .huge: ring(sq(2.75, 2.75, 10.5), 2.5, 1.5)
            case .large:
                for (dx, dy) in [(2.2, 2.2), (9.2, 2.2), (2.2, 9.2), (9.2, 9.2)] as [(CGFloat, CGFloat)] { ring(sq(dx, dy, 4.6), 1.3, 1.4) }
            case .medium:
                for dy in [2.0, 6.5, 11.0] as [CGFloat] {
                    for dx in [2.0, 6.5, 11.0] as [CGFloat] { NSBezierPath(roundedRect: sq(dx, dy, 3), xRadius: 0.8, yRadius: 0.8).fill() }
                }
            case .small:
                for dy in [4.0, 8.0, 12.0] as [CGFloat] {
                    for dx in [1.8, 9.0] as [CGFloat] {
                        NSBezierPath(roundedRect: sq(dx, dy - 1.2, 2.4), xRadius: 0.6, yRadius: 0.6).fill()
                        line(dx + 3.4, dx + 5.6, dy)
                    }
                }
            case .list:
                for dy in [3.5, 8.0, 12.5] as [CGFloat] {
                    NSBezierPath(ovalIn: sq(1.7, dy - 1.1, 2.2)).fill()
                    line(5.4, 14.3, dy)
                }
            case .details:
                for dy in [3.5, 8.0, 12.5] as [CGFloat] {
                    line(1.5, 7.9, dy)
                    line(10.1, 14.5, dy)
                }
                c.withAlphaComponent(c.alphaComponent * 0.45).set()
                NSRect(x: x + 8.5, y: y + 2, width: 1, height: 12).fill()
            }
        }
    }

    /// 그리는 손을 그림으로. 위가 0인 좌표로 그린다
    private static func make(_ size: NSSize, label: String?, color: NSColor?, _ body: @escaping (NSRect, NSColor) -> Void) -> NSImage {
        let img = NSImage(size: size, flipped: true) { r in
            body(r, color ?? .black)
            return true
        }
        img.isTemplate = color == nil
        img.accessibilityDescription = label
        return img
    }
}
