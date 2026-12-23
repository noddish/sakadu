import AppKit
import SakaduBridge

// Workspace 보기 셋 (Windows v0.22와 같은 방식·같은 계산): 레일(창 한 변의 아이콘 줄), 목록(사이드바 머리의 단추와 바꾸기 판),
// 회전판(사이드바 머리의 공간 타일). 자리는 공용 코드 ui::rail·ui::ws_carousel이 정하고 여기서는 그리기와 누르기만 한다.
// 공간을 바꾸고 만들고 옮기는 일은 메인 창이 한다 (MainWindowController).

/// Workspace 보기 (세션 spaces=. 값과 차례는 공용 코드 ui::ws_switch::WsView)
enum SpaceView: Int, CaseIterable {
    case rail = 0
    case list = 1
    case carousel = 2
}

/// 레일을 둘 창의 변 (세션 rail=. 차례는 공용 코드 ui::rail::RailSide). 왼쪽은 유리 사이드바 안, 나머지는 칸 쪽에 둔다
enum RailEdge: Int, CaseIterable {
    case left = 0
    case right = 1
    case top = 2
    case bottom = 3

    var horizontal: Bool { self == .top || self == .bottom }
}

extension Geom {
    /// bounds의 그 변에 붙은 레일 띠 (rest면 띠를 뺀 나머지)
    static func railStrip(_ bounds: CGRect, edge: RailEdge, rest: Bool = false) -> CGRect {
        rect(sakadu_rail_strip(sakadu(bounds), UInt8(edge.rawValue), rest))
    }

    struct Rail {
        /// 보이는 공간 (공간 번호, 자리). 띠가 짧으면 지금 공간이 보이는 범위만
        var spaces: [(Int, CGRect)]
        var add: CGRect
    }

    static func rail(strip: CGRect, edge: RailEdge, n: Int, current: Int) -> Rail {
        var out = SakaduRail()
        let cap = max(n, 1)
        var rects = [SakaduRect](repeating: SakaduRect(), count: cap)
        let shown = sakadu_rail_geom(sakadu(strip), UInt8(edge.rawValue), max(n, 0), max(current, 0), false, &rects, cap, &out)
        return Rail(spaces: (0..<min(shown, cap)).map { (out.first + $0, rect(rects[$0])) }, add: rect(out.add))
    }

    struct Carousel {
        /// 타일 (공간 번호, 자리): 바깥 것부터 가운데 것 차례 (가운데가 맨 위에 그려진다)
        var tiles: [(Int, CGRect)]
        var band: CGRect
        var prev: CGRect?
        var next: CGRect?
        var nameButton: CGRect
        var name: CGRect
        var chevron: CGRect
        var dots: [CGRect]
    }

    static func carousel(area: CGRect, n: Int, current: Int, shift: CGFloat, nameW: CGFloat, reserve: CGFloat) -> Carousel {
        let cap = max(n, 1) * 3 + 2
        var tiles = [SakaduRect](repeating: SakaduRect(), count: cap)
        var ids = [Int](repeating: 0, count: cap)
        var dots = [SakaduRect](repeating: SakaduRect(), count: max(n, 1))
        var out = SakaduCarousel()
        sakadu_carousel_geom(sakadu(area), max(n, 0), max(current, 0), Float(shift), Float(nameW), Float(reserve), &tiles, &ids, cap, &dots, dots.count, &out)
        return Carousel(tiles: (0..<min(out.tiles, cap)).map { (ids[$0], rect(tiles[$0])) }, band: rect(out.band),
                        prev: out.has_arrows ? rect(out.prev) : nil, next: out.has_arrows ? rect(out.next) : nil,
                        nameButton: rect(out.name_button), name: rect(out.name), chevron: rect(out.chevron),
                        dots: (0..<min(out.dots, dots.count)).map { rect(dots[$0]) })
    }

    /// 회전판에서 i번 공간이 지금 공간에서 몇 칸인가 (오른쪽이 +)
    static func carouselOffset(_ i: Int, current: Int, n: Int) -> Int {
        Int(sakadu_carousel_offset(max(i, 0), max(current, 0), max(n, 0)))
    }
}

/// 공간 그림 하나 (Windows paint_rail_space·회전판 paint_tile과 같은 말): 지금 공간은 공간 색으로 채우고 그 위 그림은 흰색·검정 가운데 또렷한 쪽,
/// 다른 공간은 창 바탕에 공간 색을 옅게 섞은 면에 공간 색 그림. 고른 그림(PNG)이 있으면 판 안쪽에 그 그림
@MainActor enum SpaceTile {
    /// center: 1이면 지금 공간 모습, 0이면 옆 모습 (회전판이 미끄러지는 동안 사이 값). ring: 지금 공간 고리(레일). drop: 파일을 놓을 곳 고리
    static func draw(_ w: WorkspaceInfo, in r: CGRect, radius: CGFloat, center: CGFloat, hovered: Bool, ring: Bool, drop: Bool,
                     glyph: CGFloat, imageInset: CGFloat, appearance ap: NSAppearance) {
        let color = Pal.workspace(w.color).resolved(in: ap)
        let text = Pal.text.resolved(in: ap)
        let shape = NSBezierPath(roundedRect: r, xRadius: radius, yRadius: radius)
        let ink: NSColor
        if ap.isHighContrast {
            // 대비 높이기: 지금 공간은 강조 색 면, 나머지는 테두리만
            if center >= 0.5 {
                Pal.accent.resolved(in: ap).setFill()
                shape.fill()
                ink = Pal.selText.resolved(in: ap)
            } else {
                let edge = NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: radius, yRadius: radius)
                edge.lineWidth = 1
                (hovered ? Pal.focus : Pal.sep).resolved(in: ap).setStroke()
                edge.stroke()
                ink = text
            }
        } else {
            if ring {
                let gap = Tok.railRingGap
                let o = NSBezierPath(roundedRect: r.insetBy(dx: -gap + 0.75, dy: -gap + 0.75), xRadius: radius + gap, yRadius: radius + gap)
                o.lineWidth = 1.5
                color.setStroke()
                o.stroke()
            }
            let window = Pal.window.resolved(in: ap)
            let side = window.blended(withFraction: hovered ? 0.30 : 0.18, of: color) ?? color
            let fill = center >= 1 ? color : center <= 0 ? side : (side.blended(withFraction: center, of: color) ?? color)
            fill.setFill()
            shape.fill()
            // 그림 색은 섞지 않고 반을 넘으면 바꾼다 (섞으면 중간에 면과 그림 색이 비슷해져 흐려진다)
            ink = center >= 0.5 ? Pal.inkOn(color) : (ap.isDark ? color : (color.blended(withFraction: 0.15, of: text) ?? color))
        }
        if let picture = w.icon.flatMap(WorkspaceSwitch.picture(at:)) {
            let box = r.insetBy(dx: imageInset, dy: imageInset)
            NSGraphicsContext.saveGraphicsState()
            NSBezierPath(roundedRect: box, xRadius: max(2, radius - imageInset / 2), yRadius: max(2, radius - imageInset / 2)).addClip()
            let s = min(box.width / max(picture.size.width, 1), box.height / max(picture.size.height, 1))
            let fit = NSSize(width: picture.size.width * s, height: picture.size.height * s)
            picture.draw(in: NSRect(x: box.midX - fit.width / 2, y: box.midY - fit.height / 2, width: fit.width, height: fit.height),
                         from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: [.interpolation: NSImageInterpolation.high.rawValue])
            NSGraphicsContext.restoreGraphicsState()
        } else {
            let art = Icons.paths(w.builtin.flatMap(BuiltinArt.icon(for:)) ?? BuiltinArt.plain) ?? []
            Icons.draw(art, in: NSRect(x: (r.midX - glyph / 2).rounded(), y: (r.midY - glyph / 2).rounded(), width: glyph, height: glyph), color: ink)
        }
        if drop {
            let gap = Tok.railRingGap
            let o = NSBezierPath(roundedRect: r.insetBy(dx: -gap + 0.75, dy: -gap + 0.75), xRadius: radius + gap, yRadius: radius + gap)
            o.lineWidth = 1.5
            Pal.accent.resolved(in: ap).setStroke()
            o.stroke()
        }
    }
}

// ── 레일 ──

/// 창 한 변의 Workspace 아이콘 줄 (Windows의 레일과 같은 자리·같은 동작). 공간마다 아이콘, 끝에 새 공간(+).
/// 누르면 그 공간으로 (지금 공간이면 사이드바를 접고 편다), 끌어 순서를 바꾸고, 지금 공간 아이콘에 파일을 놓으면 그 공간에 고정한다
final class WorkspaceRail: NSView {
    var edge: RailEdge = .left { didSet { if edge != oldValue { needsDisplay = true } } }
    var spaces: [WorkspaceInfo] = [] { didSet { needsDisplay = true } }
    var current = 0 { didSet { needsDisplay = true } }
    /// 다른 공간을 눌렀다
    var onPick: ((Int) -> Void)?
    /// 지금 공간을 눌렀다 (사이드바를 접고 편다)
    var onCurrent: (() -> Void)?
    var onAdd: (() -> Void)?
    /// 공간을 우클릭: 그 공간의 메뉴
    var spaceMenu: ((Int) -> NSMenu?)?
    /// +를 우클릭: 모든 공간과 만들기·이름 바꾸기·지우기
    var listMenu: (() -> NSMenu?)?
    /// 공간 from을 자리 to로 (to는 옮긴 뒤의 자리)
    var onMove: ((Int, Int) -> Bool)?
    /// 지금 공간 아이콘에 놓은 파일을 이 공간에 고정할 수 있는지, 고정하기
    var canPin: (([String]) -> Bool)?
    var addPins: (([String]) -> Bool)?

    enum Hit: Equatable {
        case none
        case space(Int)
        case add
    }

    private var hover = Hit.none { didSet { if hover != oldValue { needsDisplay = true; hoverChanged() } } }
    private var dropLit = false { didSet { if dropLit != oldValue { needsDisplay = true } } }
    /// 누른 곳 (끌기 문턱을 넘기 전)
    private var press: (point: NSPoint, hit: Hit)?
    /// 끄는 공간: 그 번호, 누른 곳과 아이콘 시작의 거리, 아이콘 시작의 지금 자리 (늘어선 방향)
    private var drag: (index: Int, grab: CGFloat, at: CGFloat)?
    /// 끄는 동안 다른 아이콘의 자리와 놓을 자리 (공용 계산 strip_plan)
    private var plan: (targets: [CGFloat], slot: Int)?

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        registerForDraggedTypes([.fileURL])
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("Workspace")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    var geom: Geom.Rail { Geom.rail(strip: bounds, edge: edge, n: max(spaces.count, 1), current: current) }

    func hit(_ p: NSPoint) -> Hit {
        let g = geom
        if let s = g.spaces.first(where: { $0.1.contains(p) }) { return .space(s.0) }
        return g.add.contains(p) ? .add : .none
    }

    private func info(_ i: Int) -> WorkspaceInfo {
        spaces.indices.contains(i) ? spaces[i] : WorkspaceInfo(name: "기본", color: "", pins: [])
    }

    private func along(_ r: CGRect) -> CGFloat { edge.horizontal ? r.minX : r.minY }

    private func moved(_ r: CGRect, to a: CGFloat) -> CGRect {
        edge.horizontal ? CGRect(x: a, y: r.minY, width: r.width, height: r.height) : CGRect(x: r.minX, y: a, width: r.width, height: r.height)
    }

    override func draw(_ dirtyRect: NSRect) {
        let ap = effectiveAppearance
        if ap.isHighContrast {
            // 대비 높이기: 띠 안쪽 변에 선 하나 (Windows와 같다)
            Pal.sep.resolved(in: ap).setFill()
            switch edge {
            case .left: NSRect(x: bounds.maxX - 1, y: 0, width: 1, height: bounds.height).fill(using: .sourceOver)
            case .right: NSRect(x: 0, y: 0, width: 1, height: bounds.height).fill(using: .sourceOver)
            case .top: NSRect(x: 0, y: bounds.maxY - 1, width: bounds.width, height: 1).fill(using: .sourceOver)
            case .bottom: NSRect(x: 0, y: 0, width: bounds.width, height: 1).fill(using: .sourceOver)
            }
        }
        let g = geom
        var lifted: (Int, CGRect)?
        for (k, (i, r)) in g.spaces.enumerated() {
            var place = r
            if let drag, drag.index == i {
                lifted = (i, moved(r, to: drag.at))
                continue
            }
            if let plan, plan.targets.indices.contains(k), !plan.targets[k].isNaN { place = moved(r, to: plan.targets[k]) }
            SpaceTile.draw(info(i), in: place, radius: Tok.railR, center: i == current ? 1 : 0, hovered: hover == .space(i) && drag == nil,
                           ring: i == current, drop: dropLit && i == current, glyph: 16, imageInset: Tok.railImageInset, appearance: ap)
        }
        // + (도구 막대 단추와 같은 단추판, 올리면 한 단계 더)
        let add = g.add
        let addHover = hover == .add
        if ap.isHighContrast {
            if addHover { Pal.hover.resolved(in: ap).setFill(); NSBezierPath(roundedRect: add, xRadius: Tok.railR, yRadius: Tok.railR).fill() }
        } else {
            let control = Pal.control.resolved(in: ap)
            (addHover ? (control.blended(withFraction: 0.06, of: Pal.text.resolved(in: ap)) ?? control) : control).setFill()
            NSBezierPath(roundedRect: add, xRadius: Tok.railR, yRadius: Tok.railR).fill()
        }
        if let plus = Icons.image("add", size: 16, color: addHover ? Pal.text : Pal.dim) {
            plus.draw(in: NSRect(x: add.midX - 8, y: add.midY - 8, width: 16, height: 16), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
        // 끄는 공간은 그림자를 깔고 맨 위에
        if let (i, r) = lifted {
            NSGraphicsContext.saveGraphicsState()
            let shadow = NSShadow()
            shadow.shadowBlurRadius = 8
            shadow.shadowOffset = NSSize(width: 0, height: -2)
            shadow.shadowColor = NSColor.black.withAlphaComponent(ap.isDark ? 0.45 : 0.18)
            shadow.set()
            Pal.workspace(info(i).color).resolved(in: ap).setFill()
            NSBezierPath(roundedRect: r, xRadius: Tok.railR, yRadius: Tok.railR).fill()
            NSGraphicsContext.restoreGraphicsState()
            SpaceTile.draw(info(i), in: r, radius: Tok.railR, center: i == current ? 1 : 0, hovered: false, ring: false, drop: false,
                           glyph: 16, imageInset: Tok.railImageInset, appearance: ap)
        }
    }

    // ── 마우스 ──

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseMoved(with event: NSEvent) { hover = hit(convert(event.locationInWindow, from: nil)) }
    override func mouseExited(with event: NSEvent) { hover = .none }

    /// 이름표: 공간은 그 이름, +는 하는 일 (Windows와 같은 말. 단축키는 적지 않는다)
    /// 지금 공간 아이콘에 마우스가 올라오고 떠났다 (머무르면 접은 패널을 잠시 띄운다: Windows와 같다)
    var onHoverCurrent: ((Bool) -> Void)?
    var isHoveringCurrent: Bool { hover == .space(current) }

    private func hoverChanged() {
        onHoverCurrent?(isHoveringCurrent)
        let g = geom
        switch hover {
        case .space(let i):
            if let r = g.spaces.first(where: { $0.0 == i })?.1 {
                Tip.shared.schedule(for: self, name: info(i).name, key: nil, rect: r)
            } else {
                Tip.shared.cancel(for: self)
            }
        case .add:
            Tip.shared.schedule(for: self, name: "새 Workspace (지금 화면으로)", key: nil, rect: g.add)
        case .none:
            Tip.shared.cancel(for: self)
        }
    }

    override func mouseDown(with event: NSEvent) {
        Tip.shared.cancel(for: self)
        // 두 번 누르기의 둘째는 받지 않는다 (Windows와 같다: 지금 공간을 두 번 눌러 접었다 펴지 않게)
        guard event.clickCount < 2 else { return }
        let p = convert(event.locationInWindow, from: nil)
        press = (p, hit(p))
    }

    override func mouseDragged(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        if drag == nil, let press, case .space(let i) = press.hit, spaces.count > 1, hypot(p.x - press.point.x, p.y - press.point.y) > 6,
           let r = geom.spaces.first(where: { $0.0 == i })?.1 {
            let a = edge.horizontal ? press.point.x : press.point.y
            drag = (i, a - along(r), along(r))
        }
        guard let d = drag else { return }
        dragTo(edge.horizontal ? p.x : p.y, index: d.index, grab: d.grab)
    }

    /// 끄는 아이콘을 늘어선 방향의 자리 a(누른 곳)로: 보이는 첫 아이콘과 끝 아이콘 사이로 묶고, 다른 아이콘이 비켜날 자리를 다시 잰다
    private func dragTo(_ a: CGFloat, index: Int, grab: CGFloat) {
        let g = geom
        guard let first = g.spaces.first?.1, let last = g.spaces.last?.1, let k = g.spaces.firstIndex(where: { $0.0 == index }) else { return }
        let at = min(max(a - grab, along(first)), along(last))
        drag = (index, grab, at)
        let n = g.spaces.count
        let sizes = [Float](repeating: Float(Tok.railItem), count: n)
        var targets = [Float](repeating: 0, count: n)
        var end: Float = 0
        let slot = sakadu_strip_plan(sizes, n, Float(along(first)), Float(Tok.railPitch - Tok.railItem), k, true,
                                     Float(at + Tok.railItem / 2), Float(Tok.railItem), &targets, &end)
        plan = (targets.map { CGFloat($0) }, Int(slot))
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        defer { press = nil }
        if drag != nil {
            endDrag()
            return
        }
        guard let press, hit(convert(event.locationInWindow, from: nil)) == press.hit else { return }
        activate(press.hit)
    }

    /// 끌기를 끝내고 놓은 자리로 옮긴다. 옮겼으면 true
    @discardableResult
    private func endDrag() -> Bool {
        guard let d = drag else { return false }
        let slot = plan?.slot
        let first = geom.spaces.first?.0
        drag = nil
        plan = nil
        needsDisplay = true
        // 놓을 자리 slot은 보이는 아이콘 차례의 '그 앞에 넣기' → 공간 번호. 옮긴 뒤의 번호로 바꾼다 (Windows rail_drag와 같다)
        guard let slot, first != nil else { return false }
        let shown = geom.spaces
        let before = shown.indices.contains(slot) ? shown[slot].0 : (shown.last?.0 ?? 0) + 1
        let to = before > d.index ? before - 1 : before
        return to != d.index && onMove?(d.index, to) == true
    }

    /// 누른 것을 한다 (마우스와 손쉬운 사용이 같이 쓴다)
    func activate(_ h: Hit) {
        switch h {
        case .space(let i) where i == current: onCurrent?()
        case .space(let i): onPick?(i)
        case .add: onAdd?()
        case .none: break
        }
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        Tip.shared.cancel(for: self)
        switch hit(convert(event.locationInWindow, from: nil)) {
        case .space(let i): return spaceMenu?(i)
        case .add: return listMenu?()
        case .none: return nil
        }
    }

    // ── 파일 놓기: 지금 공간 아이콘에만 (그 공간에 고정) ──

    private func paths(_ info: NSDraggingInfo) -> [String] {
        (info.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL])?.map(\.path) ?? []
    }

    private func dropOp(_ info: NSDraggingInfo) -> NSDragOperation {
        let p = convert(info.draggingLocation, from: nil)
        let ok = hit(p) == .space(current) && canPin?(paths(info)) == true
        dropLit = ok
        return ok ? .link : []
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { dropOp(sender) }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { dropOp(sender) }
    override func draggingExited(_ sender: NSDraggingInfo?) { dropLit = false }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        defer { dropLit = false }
        guard dropOp(sender) == .link else { return false }
        return addPins?(paths(sender)) ?? false
    }

    // ── 탭 끌기 (Windows #181 tab_pin_target): 끄는 탭을 지금 공간 아이콘에 놓으면 그 폴더를 이 공간에 고정한다 ──

    /// 창 좌표 point가 지금 공간 아이콘 위인지 (보이는 레일에서만)
    func tabDropHit(atWindow point: NSPoint) -> Bool {
        guard window != nil, !isHiddenOrHasHiddenAncestor else { return false }
        return hit(convert(point, from: nil)) == .space(current)
    }

    /// 탭을 놓을 수 있으면 지금 공간 아이콘에 놓을 자리 표시 (파일을 끌어 올 때와 같다)
    func showTabDrop(_ on: Bool) { dropLit = on }

    // ── 손쉬운 사용: 아이콘마다 누를 수 있는 요소 ──

    override func accessibilityChildren() -> [Any]? {
        let g = geom
        var out: [Any] = g.spaces.map { i, r in
            PressElement(in: self, role: .button, label: i == current ? "\(info(i).name), 지금 Workspace" : info(i).name,
                         rect: { [weak self] in self?.geom.spaces.first { $0.0 == i }?.1 ?? r }, press: { [weak self] in self?.activate(.space(i)) })
        }
        out.append(PressElement(in: self, role: .button, label: "새 Workspace (지금 화면으로)",
                                rect: { [weak self] in self?.geom.add ?? g.add }, press: { [weak self] in self?.activate(.add) }))
        return out
    }

    // ── 확인용 ──

    func debugPress(_ h: Hit) { activate(h) }
    var debugHover: Hit { hover }
    func debugSetHover(_ p: NSPoint) { hover = hit(p) }
    var debugDropLit: Bool { dropLit }
    /// 확인용: 지금 공간 아이콘의 가운데 (창 좌표)
    var debugCurrentPoint: NSPoint? {
        guard let r = geom.spaces.first(where: { $0.0 == current })?.1 else { return nil }
        return convert(NSPoint(x: r.midX, y: r.midY), to: nil)
    }
    /// 확인용: 다른 공간 아이콘의 가운데 (창 좌표)
    var debugOtherPoint: NSPoint? {
        guard let r = geom.spaces.first(where: { $0.0 != current })?.1 else { return nil }
        return convert(NSPoint(x: r.midX, y: r.midY), to: nil)
    }
    /// 공간 i를 늘어선 방향으로 by만큼 끈 것처럼 하고 놓는다. 옮겼으면 true
    func debugDrag(_ i: Int, by: CGFloat) -> Bool {
        guard let r = geom.spaces.first(where: { $0.0 == i })?.1 else { return false }
        let a = along(r) + Tok.railItem / 2
        drag = (i, Tok.railItem / 2, along(r))
        dragTo(a + by, index: i, grab: Tok.railItem / 2)
        return endDrag()
    }
    /// 파일을 그 자리로 끌어 온 것처럼 / 놓은 것처럼 (지금 공간 아이콘에만 받는다)
    func debugDragOver(_ paths: [String], at p: NSPoint) -> Bool {
        let ok = hit(p) == .space(current) && canPin?(paths) == true
        dropLit = ok
        return ok
    }
    func debugDrop(_ paths: [String], at p: NSPoint) -> Bool {
        defer { dropLit = false }
        return debugDragOver(paths, at: p) && addPins?(paths) == true
    }
}

/// 누르면 그 일을 하는 메뉴 항목 (Workspace 메뉴처럼 줄마다 다른 공간을 다루는 곳). 할 일은 항목이 지닌 받는 쪽(representedObject)에 둔다
@MainActor func actionItem(_ title: String, state: NSControl.StateValue = .off, enabled: Bool = true, run: @escaping () -> Void) -> NSMenuItem {
    let t = MenuAction(run)
    let item = NSMenuItem(title: title, action: #selector(MenuAction.fire), keyEquivalent: "")
    item.target = t
    item.representedObject = t
    item.state = state
    item.isEnabled = enabled
    return item
}

final class MenuAction: NSObject {
    let run: () -> Void
    init(_ run: @escaping () -> Void) { self.run = run }
    @objc func fire() { run() }
}

extension NSMenuItem {
    /// 확인용: actionItem으로 만든 항목을 누른 것처럼
    func debugFire() { (representedObject as? MenuAction)?.run() }
}

// ── 회전판 ──

/// 스크롤 조각들을 옆 공간으로 가는 걸음으로 바꾼다 (-1 이전, 1 다음, 0 그대로)
/// - 마우스 휠: 한 번 굴리면 한 칸 (Windows와 같다)
/// - 트랙패드·매직 마우스: 한 번 쓸면 한 칸. 손을 뗀 뒤 저절로 더 가는 것(관성)은 세지 않는다
/// - 휠을 부드럽게 바꿔 주는 마우스 프로그램(Logi Options+ 따위): 휠 한 번이 시작·끝 표시 없이 잘게 나뉘어 온다. 한 칸 가면 잠시 쉰다
struct ScrollStep {
    /// 이만큼은 쓸어야 한 칸이다 (스친 것은 세지 않는다)
    static let travel: CGFloat = 24
    /// 시작·끝 표시가 없는 스크롤: 이만큼 끊기면 새로 굴린 것, 한 칸 간 뒤에는 이만큼 쉰다
    static let gap: TimeInterval = 0.15
    static let rest: TimeInterval = 0.4

    private var moved = CGSize.zero
    /// 쓸기가 시작됐고 아직 넘기지 않았다
    private var armed = false
    private var last: TimeInterval = 0
    private var restUntil: TimeInterval = 0

    mutating func take(dx: CGFloat, dy: CGFloat, smooth: Bool, phase: NSEvent.Phase, glide: NSEvent.Phase, at now: TimeInterval) -> Int {
        guard smooth else { return Self.way(CGSize(width: dx, height: dy)) }
        guard glide.isEmpty else { return 0 }
        if phase.isEmpty {
            if now - last > Self.gap { moved = .zero }
            last = now
            guard now >= restUntil else { return 0 }
        } else {
            if phase.contains(.began) { moved = .zero; armed = true }
            if !phase.isDisjoint(with: [.ended, .cancelled]) { armed = false }
            guard armed else { return 0 }
        }
        moved.width += dx
        moved.height += dy
        guard max(abs(moved.width), abs(moved.height)) >= Self.travel else { return 0 }
        let by = Self.way(moved)
        moved = .zero
        armed = false
        if phase.isEmpty { restUntil = now + Self.rest }
        return by
    }

    /// 더 많이 간 쪽(옆이나 위아래)의 방향: 내용이 오른쪽·아래로 밀리면 이전
    private static func way(_ d: CGSize) -> Int {
        let v = abs(d.width) > abs(d.height) ? d.width : d.height
        return v == 0 ? 0 : v > 0 ? -1 : 1
    }
}

/// 사이드바 머리의 Workspace 회전판 (Windows와 같은 자리·동작): 지금 공간 타일을 가운데, 양옆에 다른 공간 타일, 아래에 이름과 점, 양 끝에 ‹ ›.
/// 옆 타일을 누르면 그 공간으로 미끄러지고(220ms), 가운데 타일이나 이름을 누르면 바꾸기 판이 뜬다
final class WorkspaceCarousel: NSView {
    var spaces: [WorkspaceInfo] = [] { didSet { needsDisplay = true } }
    /// 지금 공간. 바뀌면 그쪽으로 미끄러진다 (두 칸 넘게 떨어졌거나 동작 줄이기면 바로)
    var current = 0 {
        didSet {
            guard current != oldValue else { return }
            slide(from: oldValue)
            needsDisplay = true
        }
    }
    /// 이름을 고치는 중: 이름과 꺾쇠를 그리지 않는다 (그 자리에 입력 칸이 온다)
    var renaming = false { didSet { needsDisplay = true } }
    var onPick: ((Int) -> Void)?
    /// 가운데 타일이나 이름을 눌렀다: 바꾸기 판을 이 자리(이 뷰의 좌표) 아래에
    var onName: ((NSRect) -> Void)?
    var spaceMenu: ((Int) -> NSMenu?)?
    var currentMenu: (() -> NSMenu?)?

    /// 이름 줄 오른쪽 끝에 두는 접기 단추의 자리 폭 (Windows PIN_RESERVE = MINI 24 + 8)
    static let reserve: CGFloat = Tok.mini + Tok.spS
    /// 미끄러지는 시간과 가장 먼 거리 (Windows SLIDE_MS, SLIDE_MAX)
    static let slideTime: TimeInterval = 0.22
    static let slideMax = 2

    enum Hit: Equatable {
        case tile(Int)
        case prev
        case next
        case name
    }

    private var hover: Hit? { didSet { if hover != oldValue { needsDisplay = true; hoverChanged() } } }
    /// 미끄러지는 중의 남은 거리 (멈춰 있으면 0)
    private(set) var shift: CGFloat = 0
    private var slideStart: (at: Date, from: CGFloat)?
    private var timer: Timer?
    var debugNoMotion = false
    private var motion: Bool { !debugNoMotion && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("Workspace")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private func info(_ i: Int) -> WorkspaceInfo {
        spaces.indices.contains(i) ? spaces[i] : WorkspaceInfo(name: "기본", color: "", pins: [])
    }

    private var count: Int { max(spaces.count, 1) }

    var geom: Geom.Carousel {
        let w = (info(current).name as NSString).size(withAttributes: TypeStyle.strong.attrs(Pal.text)).width
        return Geom.carousel(area: bounds, n: count, current: current, shift: shift, nameW: w, reserve: Self.reserve)
    }

    /// 이름 입력 칸의 자리: 이름 줄에서 양옆으로 접기 단추 자리 + 8을 뺀 곳 (Windows와 같다)
    var nameRect: NSRect {
        let t = Tok.spS + Tok.carouselTile[0] + Tok.spXS
        let side = Self.reserve + Tok.spS
        return NSRect(x: side, y: t, width: max(0, bounds.width - side * 2), height: 22)
    }

    func hit(_ p: NSPoint) -> Hit? {
        let g = geom
        if g.prev?.contains(p) == true { return .prev }
        if g.next?.contains(p) == true { return .next }
        if g.nameButton.contains(p) { return .name }
        // 가운데 것이 위에 그려지므로 뒤에서부터
        if g.band.contains(p), let t = g.tiles.last(where: { $0.1.contains(p) }) { return .tile(t.0) }
        return nil
    }

    // ── 미끄러지기 ──

    private func slide(from old: Int) {
        let n = count
        let d = CGFloat(Geom.carouselOffset(current, current: old, n: n))
        // 미끄러지는 도중에 또 바뀌면 지금 자리에서 이어 간다
        let start = shift + d
        guard motion, abs(Geom.carouselOffset(current, current: old, n: n)) <= Self.slideMax, abs(start) <= CGFloat(Self.slideMax) + 1 else {
            stopSlide()
            return
        }
        shift = start
        slideStart = (Date(), start)
        timer?.invalidate()
        let t = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.step() }
        }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    private func step() {
        guard let s = slideStart else { return stopSlide() }
        let p = min(1, Date().timeIntervalSince(s.at) / Self.slideTime)
        // 끝으로 갈수록 느려진다 (Windows와 같은 1-(1-p)³)
        let eased = 1 - pow(1 - p, 3)
        shift = s.from * CGFloat(1 - eased)
        needsDisplay = true
        if p >= 1 { stopSlide() }
    }

    private func stopSlide() {
        timer?.invalidate()
        timer = nil
        slideStart = nil
        shift = 0
        needsDisplay = true
    }

    // ── 그리기 (Windows paint_carousel과 같은 말) ──

    override func draw(_ dirtyRect: NSRect) {
        let ap = effectiveAppearance
        let g = geom
        NSGraphicsContext.saveGraphicsState()
        NSBezierPath(rect: g.band).addClip()
        for (i, r) in g.tiles {
            let t = Tok.carouselTile
            let k = r.width >= t[0] - 0.5 ? 0 : r.width >= t[1] - 0.5 ? 1 : 2
            let center = min(max((r.width - t[1]) / (t[0] - t[1]), 0), 1)
            // 그림은 타일의 반 (40에 20, 30에 16, 24에 12)
            let glyph = (r.width / 4).rounded() * 2
            SpaceTile.draw(info(i), in: r, radius: Tok.carouselTileR[k], center: center, hovered: hover == .tile(i), ring: false, drop: false,
                           glyph: glyph, imageInset: (r.width / 8).rounded(), appearance: ap)
        }
        NSGraphicsContext.restoreGraphicsState()
        func arrow(_ r: CGRect?, _ name: String, _ h: Hit) {
            guard let r else { return }
            let on = hover == h
            if on {
                Pal.hover.setFill()
                NSBezierPath(roundedRect: r, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
            }
            if let img = Icons.image(name, size: 12, color: on ? Pal.text : Pal.dim) {
                img.draw(in: NSRect(x: r.midX - 6, y: r.midY - 6, width: 12, height: 12), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            }
        }
        arrow(g.prev, "chevron-left", .prev)
        arrow(g.next, "chevron-right", .next)
        if !renaming {
            let on = hover == .name
            if on {
                Pal.hover.setFill()
                NSBezierPath(roundedRect: g.nameButton, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
            }
            let style = TypeStyle.strong
            let line = NSRect(x: g.name.minX, y: g.name.midY - style.line / 2, width: g.name.width, height: style.line)
            (info(current).name as NSString).draw(with: line, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: style.attrs(Pal.text))
            if let img = Icons.image("chevron-down", size: 10, color: on ? Pal.text : Pal.dim) {
                img.draw(in: NSRect(x: g.chevron.midX - 5, y: g.chevron.midY - 5, width: 10, height: 10), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            }
        }
        for (i, r) in g.dots.enumerated() {
            // 지금 공간의 점은 공간 색 (대비 높이기는 강조 색)
            let c: NSColor = i == current ? (ap.isHighContrast ? Pal.accent : Pal.workspace(info(i).color)) : Pal.faint
            c.setFill()
            NSBezierPath(ovalIn: r).fill()
        }
    }

    // ── 마우스 ──

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseMoved(with event: NSEvent) { hover = hit(convert(event.locationInWindow, from: nil)) }
    override func mouseExited(with event: NSEvent) { hover = nil }

    /// 이름표: 옆 타일은 그 이름, ‹ ›는 하는 일 (Windows와 같은 말)
    private func hoverChanged() {
        let g = geom
        switch hover {
        case .tile(let i) where i != current:
            if let r = g.tiles.last(where: { $0.0 == i })?.1 { Tip.shared.schedule(for: self, name: info(i).name, key: nil, rect: r) }
        case .prev:
            if let r = g.prev { Tip.shared.schedule(for: self, name: "이전 Workspace", key: nil, rect: r) }
        case .next:
            if let r = g.next { Tip.shared.schedule(for: self, name: "다음 Workspace", key: nil, rect: r) }
        default:
            Tip.shared.cancel(for: self)
        }
    }

    override func mouseDown(with event: NSEvent) {
        Tip.shared.cancel(for: self)
        guard let h = hit(convert(event.locationInWindow, from: nil)) else { return }
        activate(h)
    }

    /// 누른 것을 한다 (마우스와 손쉬운 사용이 같이 쓴다)
    func activate(_ h: Hit) {
        let n = count
        switch h {
        case .tile(let i) where i != current: onPick?(i)
        case .tile, .name: onName?(geom.nameButton)
        case .prev: onPick?((current - 1 + n) % n)
        case .next: onPick?((current + 1) % n)
        }
    }

    private var scroll = ScrollStep()

    /// 스크롤: 위로 굴리면 이전, 아래로 굴리면 다음 공간 (Windows와 같다). 트랙패드는 옆으로 쓸어도 된다
    override func scrollWheel(with event: NSEvent) {
        guard spaces.count > 1 else { return super.scrollWheel(with: event) }
        let by = scroll.take(dx: event.scrollingDeltaX, dy: event.scrollingDeltaY, smooth: event.hasPreciseScrollingDeltas,
                             phase: event.phase, glide: event.momentumPhase, at: event.timestamp)
        if by != 0 { activate(by < 0 ? .prev : .next) }
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        Tip.shared.cancel(for: self)
        switch hit(convert(event.locationInWindow, from: nil)) {
        case .tile(let i): return spaceMenu?(i)
        case .name: return currentMenu?()
        default: return nil
        }
    }

    override func accessibilityChildren() -> [Any]? {
        let g = geom
        var out: [Any] = []
        if let p = g.prev {
            out.append(PressElement(in: self, role: .button, label: "이전 Workspace", rect: { [weak self] in self?.geom.prev ?? p }, press: { [weak self] in self?.activate(.prev) }))
        }
        out.append(PressElement(in: self, role: .popUpButton, label: "Workspace: \(info(current).name)",
                                rect: { [weak self] in self?.geom.nameButton ?? g.nameButton }, press: { [weak self] in self?.activate(.name) }))
        if let nx = g.next {
            out.append(PressElement(in: self, role: .button, label: "다음 Workspace", rect: { [weak self] in self?.geom.next ?? nx }, press: { [weak self] in self?.activate(.next) }))
        }
        return out
    }

    // ── 확인용 ──

    func debugPress(_ h: Hit) { activate(h) }
    var debugSliding: Bool { slideStart != nil }
    /// 보이는 타일의 공간 번호 (그리는 차례: 가운데가 끝)
    var debugTiles: [Int] { geom.tiles.map(\.0) }
}

/// 사이드바를 접었을 때 작업 막대 왼쪽(신호등 오른쪽)에 남는 지금 공간 단추 (목록·회전판 보기. Windows paint_ws_compact와 같다).
/// 누르면 사이드바가 열리고, 머무르면 잠시 떠서 열린다. 우클릭은 바꾸기 판
final class WorkspaceCompact: NSView {
    var space = WorkspaceInfo(name: "", color: "", pins: []) {
        didSet {
            needsDisplay = true
            setAccessibilityLabel("Workspace: \(space.name)")
        }
    }
    var onPress: (() -> Void)?
    var onHover: ((Bool) -> Void)?
    var switchMenu: (() -> NSMenu?)?
    private(set) var hovering = false {
        didSet {
            guard hovering != oldValue else { return }
            needsDisplay = true
            onHover?(hovering)
            if hovering { Tip.shared.schedule(for: self, name: space.name, key: nil) } else { Tip.shared.cancel(for: self) }
        }
    }

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityHelp("사이드바 펼치기")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// COMPACT_R (ui::ws_switch)
    static let radius: CGFloat = 10

    override func draw(_ dirtyRect: NSRect) {
        let ap = effectiveAppearance
        let color = Pal.workspace(space.color).resolved(in: ap)
        let r = bounds
        if NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast {
            if hovering {
                Pal.focus.setStroke()
                let p = NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: Self.radius, yRadius: Self.radius)
                p.lineWidth = 1
                p.stroke()
            }
        } else {
            (Pal.window.resolved(in: ap).blended(withFraction: hovering ? 0.30 : 0.18, of: color) ?? color).setFill()
            NSBezierPath(roundedRect: r, xRadius: Self.radius, yRadius: Self.radius).fill()
        }
        let inner = r.insetBy(dx: Tok.spXS, dy: Tok.spXS)
        WorkspaceSwitch.tile(color: color, side: inner.width, icon: space.icon, builtin: space.builtin).draw(in: inner)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseEntered(with event: NSEvent) { hovering = true }
    override func mouseExited(with event: NSEvent) { hovering = false }
    override func mouseDown(with event: NSEvent) { Tip.shared.cancel(for: self) }
    override func mouseUp(with event: NSEvent) {
        if bounds.contains(convert(event.locationInWindow, from: nil)) { onPress?() }
    }
    override func menu(for event: NSEvent) -> NSMenu? { switchMenu?() }
    override func accessibilityPerformPress() -> Bool {
        onPress?()
        return true
    }

    /// 확인용: 마우스를 올리고 내린 것처럼
    func debugHover(_ on: Bool) { hovering = on }
}

/// 접어 둔 패널을 잠시 띄우는 카드 (Windows: 패널 바탕 + 테두리 + 그림자 SHADOW_M). 칸들 위에 뜬다.
/// 그림자를 그리려고 내용보다 pad만큼 크고, 그 바깥을 누르면 아래(칸)가 받는다
final class PanelCard: NSView {
    /// 패널이 들어가는 둥근 판 (내용을 둥근 모서리로 자른다)
    let content = PanelCardContent()
    static let pad: CGFloat = 24

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        addSubview(content)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 내용의 자리(부모 좌표)에 맞춰 카드를 놓는다
    func place(_ r: CGRect) {
        frame = r.insetBy(dx: -Self.pad, dy: -Self.pad)
        content.frame = bounds.insetBy(dx: Self.pad, dy: Self.pad)
        needsDisplay = true
    }

    /// 내용이 놓인 자리 (부모 좌표)
    var contentFrame: CGRect { frame.insetBy(dx: Self.pad, dy: Self.pad) }

    override func draw(_ dirtyRect: NSRect) {
        guard !NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast else { return }
        let dark = effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        PanesController.softShadow(content.frame, depth: Tok.shadowM.depth, strength: Tok.shadowM.strength, dark: dark)
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let sup = superview else { return nil }
        return content.frame.contains(convert(point, from: sup)) ? super.hitTest(point) : nil
    }
}

final class PanelCardContent: NSView {
    override var isFlipped: Bool { true }
    override var wantsUpdateLayer: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = Tok.rCard
        layer?.masksToBounds = true
        layer?.borderWidth = 1
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("사이드바")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func updateLayer() {
        let hc = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        layer?.backgroundColor = Pal.pane.resolved(in: effectiveAppearance).cgColor
        layer?.borderColor = (hc ? Pal.sepStrong : Pal.sep).resolved(in: effectiveAppearance).cgColor
    }
}
