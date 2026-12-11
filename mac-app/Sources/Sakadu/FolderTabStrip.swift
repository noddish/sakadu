import AppKit

/// 이어진 탭 (시안 `[data-tabs='folder']`): 고른 탭이 아래 내용과 붙는다.
/// 줄 높이 36, 탭 너비 최대 176에서 줄어든다. 고르지 않은 탭끼리는 가는 세로선으로 나눈다.
/// 시안과 달리 첫 탭은 칸 왼쪽 끝과 줄 위 끝에 붙인다 (사용자 결정: 탭 옆·위에 남는 회색 띠가 거슬린다).
/// 그래서 탭은 줄 높이를 다 쓰고, 칸 끝에 붙은 모서리는 둥글리지 않는다.
final class FolderTabStrip: NSView {
    struct Item {
        var title: String
        var path: String
    }

    var items: [Item] = [] { didSet { rebuildTips(); rebuildElements(); needsDisplay = true } }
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

    private func tabRect(_ i: Int) -> NSRect {
        NSRect(x: padX + CGFloat(i) * tabWidth, y: 0, width: tabWidth, height: bounds.height)
    }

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
        let x = padX + CGFloat(items.count) * tabWidth + Tok.spXS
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

        for i in items.indices {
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
            }
        } else if event.clickCount == 2 {
            onAdd?()  // 빈 곳을 두 번 누르면 새 탭
        }
    }

    override func otherMouseDown(with event: NSEvent) {
        // 가운데 단추로 누르면 닫기
        if canClose, let t = tabAt(convert(event.locationInWindow, from: nil)) { onClose?(t) }
    }

    override var mouseDownCanMoveWindow: Bool { false }

    /// 확인용: 그 탭에 ×가 보이는지
    func debugShowsClose(_ i: Int) -> Bool { canClose && (i == current || hoverTab == i) }
}
