import AppKit

/// 이어진 탭 (시안 `[data-tabs='folder']`): 고른 탭이 아래 내용과 붙는다.
/// 줄 높이 36, 탭 너비 최대 176에서 줄어든다. 고르지 않은 탭끼리는 가는 세로선으로 나눈다.
/// 시안과 달리 첫 탭은 칸 왼쪽 끝과 줄 위 끝에 붙인다 (사용자 결정: 탭 옆·위에 남는 회색 띠가 거슬린다).
/// 그래서 탭은 줄 높이를 다 쓰고, 칸 끝에 붙은 모서리는 둥글리지 않는다.
/// 탭을 끄는 걸음 (탭 줄이 알리고, 칸 관리자가 떠 있는 탭과 놓을 곳을 정한다)
enum TabDragPhase {
    /// 그 탭을 끌기 시작했다 (함께 오는 자리는 처음 누른 자리)
    case began(tab: Int)
    case moved
    case ended
}

final class FolderTabStrip: NSView {
    struct Item {
        var title: String
        var path: String
    }

    var items: [Item] = [] {
        didSet {
            if items.count != oldValue.count { flow = nil }
            rebuildTips(); rebuildElements(); needsDisplay = true
        }
    }
    var current = 0 { didSet { rebuildElements(); needsDisplay = true } }
    /// 이 칸이 지금 칸인지 (지금 탭 글자를 굵고 진하게. 다른 칸의 지금 탭은 흐리게)
    var paneActive = true { didSet { needsDisplay = true } }
    /// 칸이 여럿일 때 지금 칸 표시 (지금 탭 위 끝 안쪽의 강조 색 선)
    var marksActive = false { didSet { needsDisplay = true } }
    /// 그 선의 색: 지금 작업 공간의 색 (색을 고르지 않은 공간은 맥의 강조 색)
    var markColor: NSColor = .controlAccentColor { didSet { needsDisplay = true } }
    /// 지금 탭 바탕 (아래 내용과 이어지므로 칸 바탕과 같은 색)
    var fill: NSColor = Pal.pane { didSet { needsDisplay = true } }

    var onSelect: ((Int) -> Void)?
    var onClose: ((Int) -> Void)?
    var onAdd: (() -> Void)?
    /// 탭을 끈다: 걸음과 마우스 자리 (창 좌표)
    var onDrag: ((TabDragPhase, NSPoint) -> Void)?
    /// 탭 위에 파일을 놓으면 그 탭의 폴더로 (칸이 잇는다). 놓을 탭은 선택 색으로 강조한다
    private(set) lazy var drops = FolderDropZone { [weak self] in self?.needsDisplay = true }

    private var hoverTab: Int?
    private var hoverClose = false
    private var hoverAdd = false

    private let padX: CGFloat = 0
    private let addSide: CGFloat = Tok.row  // .tab-add 28
    private let closeSide = Tok.icon

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Tok.tabStripH) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityElement(true)
        setAccessibilityRole(.tabGroup)
        setAccessibilityLabel("탭")
        registerForDraggedTypes([.fileURL])
    }

    // ── 끌어 놓기: 탭 위에 놓으면 그 탭의 폴더로 ──

    private func dragOver(_ info: NSDraggingInfo) -> NSDragOperation {
        let t = tabAt(convert(info.draggingLocation, from: nil))
        return drops.over(paths: FileDrag.paths(info), copyOnly: FileDrag.copyOnly(info), index: t, dest: t.map { items[$0].path })
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { dragOver(sender) }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { dragOver(sender) }
    override func draggingExited(_ sender: NSDraggingInfo?) { drops.leave() }
    override func draggingEnded(_ sender: NSDraggingInfo) { drops.leave() }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let t = tabAt(convert(sender.draggingLocation, from: nil))
        return drops.drop(paths: FileDrag.paths(sender), copyOnly: FileDrag.copyOnly(sender), dest: t.map { items[$0].path })
    }

    /// 확인용: i번째 탭 위로 끌고 온 것처럼 / 놓은 것처럼
    func debugDragOver(_ paths: [String], tab i: Int?) -> NSDragOperation {
        drops.over(paths: paths, copyOnly: false, index: i, dest: i.map { items[$0].path })
    }
    func debugDrop(_ paths: [String], tab i: Int) -> Bool { drops.drop(paths: paths, copyOnly: false, dest: items[i].path) }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    // ── 자리 ──

    private var tabWidth: CGFloat {
        guard !items.isEmpty else { return 0 }
        let room = bounds.width - Tok.spS - addSide - Tok.spXS
        return max(56, min(Tok.tabMaxW, floor(room / CGFloat(items.count))))
    }

    /// 탭이 그려지는 자리 (끄는 동안과 놓은 뒤에는 미끄러지는 중일 수 있다)
    private func tabRect(_ i: Int) -> NSRect {
        var r = slotRect(i)
        if let f = flow, f.count == items.count + 1 { r.origin.x = f[i] }
        return r
    }

    /// 탭의 제자리 (끌지 않을 때의 자리)
    func slotRect(_ i: Int) -> NSRect {
        NSRect(x: padX + CGFloat(i) * tabWidth, y: 0, width: tabWidth, height: bounds.height)
    }

    // ── 탭 끌기: 빈자리를 만들며 비켜나기 (계산은 공용 코드 StripPlan, Windows와 같다) ──

    /// 끄는 동안의 모습: 이 줄에서 끌어낸 탭과, 이 줄에 놓으려는 카드 (가운데는 이 줄의 좌표)
    private var drag: (skip: Int?, drop: (center: CGFloat, width: CGFloat)?)?
    /// 지금 그려지는 자리: 탭마다 왼쪽 끝, 마지막 하나는 새 탭 단추가 붙는 끝. 움직이지 않을 때는 nil (제자리)
    private var flow: [CGFloat]?
    private var flowTimer: Timer?
    /// 확인용: 미끄러지지 않고 바로 옮긴다
    var debugNoMotion = false
    private var motion: Bool { !debugNoMotion && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    private var slots: [CGFloat] { (0...items.count).map { padX + CGFloat($0) * tabWidth } }

    private func plan() -> StripPlan {
        StripPlan.make(sizes: items.map { _ in tabWidth }, origin: padX, skip: drag?.skip, drop: drag?.drop)
    }

    /// 가야 할 자리 (끄는 중이면 빈자리를 둔 자리, 아니면 제자리)
    private var goals: [CGFloat] {
        guard drag != nil else { return slots }
        let p = plan()
        let home = slots
        return items.indices.map { p.targets[$0] ?? home[$0] } + [p.end]
    }

    /// 끄는 동안 부른다: 빈자리를 만들고, 놓을 자리(그 탭 앞에 넣는다. 끝이면 탭 수)를 돌려준다
    @discardableResult
    func showDrag(skip: Int?, drop: (center: CGFloat, width: CGFloat)?) -> Int {
        drag = (skip, drop)
        hoverTab = nil
        hoverClose = false
        hoverAdd = false
        settle()
        return plan().insert
    }

    /// 끌기가 끝났다 (이 줄과 상관없어졌다): 제자리로
    func clearDrag() {
        guard drag != nil else { return }
        drag = nil
        settle()
    }

    /// 놓은 탭이 카드가 있던 자리에서 제자리로 미끄러져 들어간다. keep이면 다른 탭도 지금 자리에서 제자리로 간다
    func slideIn(_ i: Int, fromX x: CGFloat, keep: Bool = false) {
        drag = nil
        var f = keep ? flow.flatMap { $0.count == items.count + 1 ? $0 : nil } ?? slots : slots
        if f.indices.contains(i) { f[i] = x }
        flow = f
        settle()
    }

    private func settle() {
        needsDisplay = true
        guard motion else {
            flow = drag == nil ? nil : goals
            return
        }
        if flow?.count != items.count + 1 { flow = slots }
        guard flowTimer == nil else { return }
        let t = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] _ in self?.flowStep() }
        RunLoop.main.add(t, forMode: .common)
        flowTimer = t
    }

    private func flowStep() {
        let to = goals
        guard var f = flow, f.count == to.count else { return flowStop() }
        var moving = false
        for i in f.indices {
            let d = to[i] - f[i]
            if abs(d) < 0.5 { f[i] = to[i] } else { f[i] += d * 0.3; moving = true }
        }
        flow = f
        needsDisplay = true
        if !moving { flowStop() }
    }

    private func flowStop() {
        flowTimer?.invalidate()
        flowTimer = nil
        if drag == nil { flow = nil }
        rebuildTips()
        needsDisplay = true
    }

    /// 확인용: 끄는 동안 탭들이 가야 할 자리 (끌어낸 탭은 nil)와 끌어낸 탭
    var debugDragGoals: [CGFloat?]? { drag.map { _ in plan().targets } }
    var debugDragSkip: Int? { drag?.skip }

    private func closeRect(_ i: Int) -> NSRect {
        let r = tabRect(i)
        return NSRect(x: r.maxX - Tok.spXS - closeSide, y: r.midY - closeSide / 2, width: closeSide, height: closeSide)
    }

    // ── 손쉬운 사용: 탭, 탭 닫기, 새 탭을 하나씩 내놓는다 ──

    private var elements: [PressElement] = []

    private func rebuildElements() {
        var list: [PressElement] = []
        for (i, it) in items.enumerated() {
            let tab = PressElement(in: self, role: .radioButton, label: it.title, help: it.path,
                                   rect: { [weak self] in self?.tabRect(i) ?? .zero }, press: { [weak self] in self?.onSelect?(i) })
            tab.setAccessibilityValue(i == current ? 1 : 0)
            tab.setAccessibilitySubrole(.tabButtonSubrole)
            list.append(tab)
            if canClose {
                list.append(PressElement(in: self, role: .button, label: "\(it.title) 탭 닫기",
                                         rect: { [weak self] in self?.closeRect(i) ?? .zero }, press: { [weak self] in self?.onClose?(i) }))
            }
        }
        list.append(PressElement(in: self, role: .button, label: "새 탭", help: "⌘T",
                                 rect: { [weak self] in self?.addRect ?? .zero }, press: { [weak self] in self?.onAdd?() }))
        elements = list
        NSAccessibility.post(element: self, notification: .layoutChanged)
    }

    override func accessibilityChildren() -> [Any]? { elements }

    /// 확인용
    var debugElements: [PressElement] { elements }

    /// 탭이 하나면 닫을 수 없다 (× 없음)
    private var canClose: Bool { items.count > 1 }

    private var addRect: NSRect {
        let end = flow.flatMap { $0.count == items.count + 1 ? $0.last : nil } ?? padX + CGFloat(items.count) * tabWidth
        let x = end + Tok.spXS
        return NSRect(x: x, y: (bounds.height - addSide) / 2, width: addSide, height: addSide)
    }

    private func rebuildTips() {
        removeAllToolTips()
        for (i, it) in items.enumerated() { addToolTip(tabRect(i), owner: it.path as NSString, userData: nil) }
    }

    override func resize(withOldSuperviewSize oldSize: NSSize) {
        super.resize(withOldSuperviewSize: oldSize)
        rebuildTips()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        rebuildTips()
    }

    // ── 그리기 ──

    override func draw(_ dirtyRect: NSRect) {
        Pal.strip.setFill()
        bounds.fill()
        // 아래 가는 선 (지금 탭이 이 선을 덮어 내용과 이어진다)
        Pal.sep.setFill()
        NSRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1).fill()

        for i in items.indices where drag?.skip != i {
            let r = tabRect(i)
            let cur = i == current
            if cur {
                let path = topRounded(r.insetBy(dx: 0, dy: 0), extendBottom: 1)
                fill.setFill()
                path.fill()
                Pal.sepStrong.setStroke()
                let edge = topRoundedOpen(r)
                edge.lineWidth = 0.5
                edge.stroke()
                if paneActive && marksActive {
                    markColor.setFill()
                    NSRect(x: r.minX + Tok.spS, y: r.minY, width: max(0, r.width - Tok.spS * 2), height: 2).fill()
                }
            } else {
                if hoverTab == i {
                    Pal.hover.setFill()
                    topRounded(r, extendBottom: 0).fill()
                }
                // 고르지 않은 탭끼리 가는 세로선
                if i > 0 && i - 1 != current && hoverTab != i && hoverTab != i - 1 {
                    Pal.sepStrong.setFill()
                    NSRect(x: r.minX - 0.5, y: r.minY + 9, width: 1, height: r.height - 18).fill()
                }
            }
            // 놓을 탭: 목록의 놓을 줄과 같은 선택 색
            let drop = drops.hot == i
            if drop {
                Pal.selFill.setFill()
                topRounded(r, extendBottom: 0).fill()
            }
            let showClose = canClose && (cur || hoverTab == i) && !drop
            let style: TypeStyle = cur && paneActive ? .strong : .body
            let color: NSColor = drop ? .alternateSelectedControlTextColor : cur && paneActive ? Pal.text : Pal.dim
            let textRight = showClose ? closeRect(i).minX - Tok.spXS : r.maxX - Tok.spXS
            let textRect = NSRect(x: r.minX + Tok.spM, y: r.midY - style.line / 2, width: max(0, textRight - r.minX - Tok.spM), height: style.line)
            (items[i].title as NSString).draw(with: textRect, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: style.attrs(color))
            if showClose {
                let c = closeRect(i)
                if hoverTab == i && hoverClose {
                    Pal.press.setFill()
                    NSBezierPath(ovalIn: c).fill()
                }
                drawSymbol("xmark", in: c, size: 8, weight: .bold, color: hoverClose && hoverTab == i ? Pal.text : Pal.dim)
            }
        }
        // 새 탭 단추
        if hoverAdd {
            Pal.hover.setFill()
            NSBezierPath(ovalIn: addRect).fill()
        }
        drawSymbol("plus", in: addRect, size: 12, weight: .regular, color: hoverAdd ? Pal.text : Pal.dim)
    }

    private func topRounded(_ r: NSRect, extendBottom: CGFloat) -> NSBezierPath {
        let rad = Tok.rCtrl
        let p = NSBezierPath()
        let bottom = r.maxY + extendBottom
        p.move(to: NSPoint(x: r.minX, y: bottom))
        if r.minX <= 0 {
            p.line(to: NSPoint(x: r.minX, y: r.minY))  // 칸 왼쪽 끝에 붙은 모서리는 각지게
        } else {
            p.line(to: NSPoint(x: r.minX, y: r.minY + rad))
            p.appendArc(withCenter: NSPoint(x: r.minX + rad, y: r.minY + rad), radius: rad, startAngle: 180, endAngle: 270)
        }
        p.line(to: NSPoint(x: r.maxX - rad, y: r.minY))
        p.appendArc(withCenter: NSPoint(x: r.maxX - rad, y: r.minY + rad), radius: rad, startAngle: 270, endAngle: 360)
        p.line(to: NSPoint(x: r.maxX, y: bottom))
        p.close()
        return p
    }

    /// 옆 테두리와 둥근 모서리만 (아래는 내용과 이어지고, 위는 줄 위 끝에 붙어 선을 긋지 않는다.
    /// 칸 왼쪽 끝에 붙은 쪽도 긋지 않는다)
    private func topRoundedOpen(_ r: NSRect) -> NSBezierPath {
        let rad = Tok.rCtrl
        let p = NSBezierPath()
        if r.minX > 0 {
            p.move(to: NSPoint(x: r.minX, y: r.maxY))
            p.line(to: NSPoint(x: r.minX, y: r.minY + rad))
            p.appendArc(withCenter: NSPoint(x: r.minX + rad, y: r.minY + rad), radius: rad, startAngle: 180, endAngle: 270)
        }
        p.move(to: NSPoint(x: r.maxX - rad, y: r.minY))
        p.appendArc(withCenter: NSPoint(x: r.maxX - rad, y: r.minY + rad), radius: rad, startAngle: 270, endAngle: 360)
        p.line(to: NSPoint(x: r.maxX, y: r.maxY))
        return p
    }

    private func drawSymbol(_ name: String, in r: NSRect, size: CGFloat, weight: NSFont.Weight, color: NSColor) {
        let config = NSImage.SymbolConfiguration(pointSize: size, weight: weight).applying(.init(paletteColors: [color]))
        guard let img = NSImage(systemSymbolName: name, accessibilityDescription: nil)?.withSymbolConfiguration(config) else { return }
        let s = img.size
        img.draw(in: NSRect(x: r.midX - s.width / 2, y: r.midY - s.height / 2, width: s.width, height: s.height),
                 from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }

    // ── 마우스 ──

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    private func tabAt(_ p: NSPoint) -> Int? {
        items.indices.first { tabRect($0).contains(p) }
    }

    override func mouseMoved(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        let t = tabAt(p)
        let c = canClose && (t.map { closeRect($0).insetBy(dx: -2, dy: -2).contains(p) } ?? false)
        let a = addRect.contains(p)
        if t != hoverTab || c != hoverClose || a != hoverAdd {
            hoverTab = t
            hoverClose = c
            hoverAdd = a
            needsDisplay = true
        }
    }

    override func mouseExited(with event: NSEvent) {
        hoverTab = nil
        hoverClose = false
        hoverAdd = false
        needsDisplay = true
    }

    override func mouseDown(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        if addRect.contains(p) {
            onAdd?()
        } else if let t = tabAt(p) {
            if canClose, closeRect(t).insetBy(dx: -2, dy: -2).contains(p), current == t || hoverTab == t {
                onClose?(t)
            } else {
                onSelect?(t)
                pressed = (t, event.locationInWindow)
            }
        } else if event.clickCount == 2 {
            onAdd?()  // 빈 곳을 두 번 누르면 새 탭
        }
    }

    /// 누른 탭과 누른 자리 (창 좌표). 이만큼 움직여야 끌기로 본다 (Windows와 같은 거리)
    private var pressed: (tab: Int, at: NSPoint)?
    private var dragging = false
    static let dragStart: CGFloat = 6

    override func mouseDragged(with event: NSEvent) {
        guard let pr = pressed, items.indices.contains(pr.tab) else { return }
        let p = event.locationInWindow
        if !dragging {
            guard hypot(p.x - pr.at.x, p.y - pr.at.y) >= Self.dragStart else { return }
            dragging = true
            onDrag?(.began(tab: pr.tab), pr.at)
        }
        onDrag?(.moved, p)
    }

    override func mouseUp(with event: NSEvent) {
        if dragging { onDrag?(.ended, event.locationInWindow) }
        pressed = nil
        dragging = false
    }

    override func otherMouseDown(with event: NSEvent) {
        // 가운데 단추로 누르면 닫기 (옆 단추는 뒤로·앞으로라 창에 넘긴다)
        guard event.buttonNumber == 2 else { return super.otherMouseDown(with: event) }
        if canClose, let t = tabAt(convert(event.locationInWindow, from: nil)) { onClose?(t) }
    }

    /// 탭 줄 위에서 마우스 휠을 굴리면 옆 탭으로 (1: 다음, -1: 이전. 끝에서 처음으로 돈다. Windows와 같다)
    var onWheel: ((Int) -> Void)?

    override func scrollWheel(with event: NSEvent) {
        // 트랙패드는 뺀다: 두 손가락으로 조금만 쓸어도 탭이 여러 개 넘어간다
        guard !event.hasPreciseScrollingDeltas, items.count > 1 else { return super.scrollWheel(with: event) }
        let d = event.scrollingDeltaY != 0 ? event.scrollingDeltaY : event.scrollingDeltaX
        if d != 0 { onWheel?(d > 0 ? -1 : 1) }
    }

    override var mouseDownCanMoveWindow: Bool { false }

    /// 확인용: 그 탭에 ×가 보이는지
    func debugShowsClose(_ i: Int) -> Bool { canClose && (i == current || hoverTab == i) }
}
