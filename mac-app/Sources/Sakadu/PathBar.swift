import AppKit

/// 칸의 경로 줄 (Windows와 같다): 칩 줄 바로 아래, 높이 28. 왼쪽부터 뒤로·앞으로·위로·새로 고침, 경로 조각(글자만, 사이에 꺾쇠), 경로 복사.
/// 자리는 공용 계산 그대로다 (ui::geom_with, crumb_layout): 좁으면 경로 복사 → 새로 고침 → 위로 차례로 빠지고, 경로는 앞을 "…" 하나로 접는다.
/// 경로 위에 올리면 옅은 바탕, 조각을 누르면 그 폴더로, 빈 곳을 누르면 경로 입력
final class PathBar: NSView {
    struct Crumb {
        var title: String
        var path: String
        var icon: NSImage
    }

    var crumbs: [Crumb] = [] { didSet { rebuildElements(); needsLayout = true; needsDisplay = true } }
    /// 칸 바탕 (다른 칸은 한 단계 가라앉힌다)
    var fill: NSColor = Pal.pane { didSet { needsDisplay = true } }
    /// 지금 칸이면 마지막 조각을 진하게
    var paneActive = true { didSet { needsDisplay = true } }
    var onCrumb: ((String) -> Void)?
    /// 경로 조각 위에 파일을 놓으면 그 폴더로 (칸이 잇는다). 놓을 조각은 선택 색으로 강조한다
    private(set) lazy var drops = FolderDropZone { [weak self] in self?.needsDisplay = true }

    /// 걸러 보기 (이 폴더에서 거르기): 켜면 경로 조각 자리가 입력 칸이 된다. 칸에 설명 글자는 넣지 않는다 (앞의 그림과 이름표로 알린다)
    var filtering = false {
        didSet {
            guard filtering != oldValue else { return }
            showFields()
            hover = nil
            removeAllToolTips()
            needsLayout = true
            needsDisplay = true
            NSAccessibility.post(element: self, notification: .layoutChanged)
        }
    }
    /// 경로 입력: 켜면 경로 조각 자리가 입력 상자가 된다 (걸러 보기보다 먼저다: 끝나면 걸러 보기 칸이 다시 보인다).
    /// 상자에 설명 글자는 넣지 않는다 (이름표와 손쉬운 사용 이름으로 알린다)
    var addressing = false {
        didSet {
            guard addressing != oldValue else { return }
            showFields()
            hover = nil
            removeAllToolTips()
            needsLayout = true
            needsDisplay = true
            NSAccessibility.post(element: self, notification: .layoutChanged)
        }
    }
    let addressField = FilterField()
    /// 경로 조각이 없는 빈 곳을 눌렀다 (경로 입력을 연다)
    var onEmptyClick: (() -> Void)?

    private func showFields() {
        addressField.isHidden = !addressing
        let filter = filtering && !addressing
        filterField.isHidden = !filter
        filterMark.isHidden = !filter
        clearButton.isHidden = !filter
        copyButton.isHidden = addressing || filtering || !nearPath
    }

    let filterField = FilterField()
    let clearButton = IconButton(icon: "close", tip: "거르기 풀기", key: "esc", size: NSSize(width: 20, height: 20), iconSize: 12, radius: Tok.rRow)
    private let filterMark = NSImageView()

    /// 이동 단추: 단추 판 없이 그림만 (올리면 옅은 바탕, 쓸 수 없으면 흐리게). 새로 고침은 늘 쓸 수 있다
    let backButton = IconButton(icon: "chevron-left", tip: "뒤로", key: "⌘[", size: NSSize(width: Tok.navW, height: Tok.pathH))
    let forwardButton = IconButton(icon: "chevron-right", tip: "앞으로", key: "⌘]", size: NSSize(width: Tok.navW, height: Tok.pathH))
    let upButton = IconButton(icon: "chevron-up", tip: "위로", key: "⌘↑", size: NSSize(width: Tok.navW, height: Tok.pathH))
    let refreshButton = IconButton(icon: "refresh", tip: "새로 고침", key: "⌘R", size: NSSize(width: Tok.navW, height: Tok.pathH))
    /// 경로 복사: 경로 줄에 마우스를 올렸을 때만 보인다 (자리는 늘 비워 두어 나타나도 경로가 밀리지 않는다)
    let copyButton = IconButton(icon: "copy", tip: "경로 복사", size: NSSize(width: Tok.spXL, height: Tok.spXL))

    /// 조각마다의 자리 (뺀 조각은 너비 0)와 맨 앞 "…" 자리 (접지 않았으면 빈 네모)
    private var frames: [NSRect] = []
    private var ellipsis = NSRect.zero
    /// 경로 자리 전체 (올리면 옅은 바탕, 빈 곳을 누르면 경로 입력)
    private var crumbArea = NSRect.zero
    /// 경로 입력 상자 자리 (경로 자리가 좁으면 오른쪽 끝까지)
    private var addressBox = NSRect.zero
    /// 마우스가 올라간 조각 (-1은 "…")
    private var hover: Int?
    private var nearPath = false { didSet { if nearPath != oldValue { showFields(); needsDisplay = true } } }

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Tok.pathH) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        for b in [backButton, forwardButton, upButton, refreshButton, copyButton, clearButton] {
            b.translatesAutoresizingMaskIntoConstraints = true
            addSubview(b)
        }
        copyButton.isHidden = true
        filterMark.image = Icons.image("filter", size: 12, label: "이 폴더에서 거르기")
        filterMark.contentTintColor = Pal.dim
        filterMark.toolTip = "이 폴더에서 거르기  ⇧⌘F"
        addressField.font = TypeStyle.body.font
        addressField.setAccessibilityLabel("경로 입력")
        addressField.toolTip = "경로 입력  ⌘L"
        for v in [filterMark, filterField, clearButton, addressField] as [NSView] {
            v.isHidden = true
            addSubview(v)
        }
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("경로 막대")
        registerForDraggedTypes([.fileURL])
    }

    // ── 끌어 놓기: 경로 조각 위에 놓으면 그 폴더로 ──

    private func crumbAt(_ info: NSDraggingInfo) -> Int? {
        let p = convert(info.draggingLocation, from: nil)
        return filtering || addressing ? nil : frames.firstIndex { $0.contains(p) }.flatMap { crumbs.indices.contains($0) ? $0 : nil }
    }

    private func dragOver(_ info: NSDraggingInfo) -> NSDragOperation {
        let k = crumbAt(info)
        return drops.over(paths: FileDrag.paths(info), copyOnly: FileDrag.copyOnly(info), index: k, dest: k.map { crumbs[$0].path })
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { dragOver(sender) }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { dragOver(sender) }
    override func draggingExited(_ sender: NSDraggingInfo?) { drops.leave() }
    override func draggingEnded(_ sender: NSDraggingInfo) { drops.leave() }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        drops.drop(paths: FileDrag.paths(sender), copyOnly: FileDrag.copyOnly(sender), dest: crumbAt(sender).map { crumbs[$0].path })
    }

    /// 확인용: k번째 조각 위로 끌고 온 것처럼 / 놓은 것처럼
    func debugDragOver(_ paths: [String], crumb k: Int?) -> NSDragOperation {
        drops.over(paths: paths, copyOnly: false, index: k, dest: k.map { crumbs[$0].path })
    }
    func debugDrop(_ paths: [String], crumb k: Int) -> Bool { drops.drop(paths: paths, copyOnly: false, dest: crumbs[k].path) }

    // ── 손쉬운 사용: 경로 조각을 하나씩 내놓는다 (누르면 그 폴더로) ──

    private var elements: [PressElement] = []
    private var ellipsisElement: PressElement?

    private func rebuildElements() {
        elements = crumbs.enumerated().map { k, c in
            PressElement(in: self, role: .button, label: c.title, help: c.path,
                         rect: { [weak self] in self.flatMap { $0.frames.indices.contains(k) ? $0.frames[k] : nil } ?? .zero },
                         press: { [weak self] in self?.onCrumb?(c.path) })
        }
        NSAccessibility.post(element: self, notification: .layoutChanged)
    }

    /// "…" 이 가는 곳: 보이는 첫 조각의 바로 앞 조각
    private var ellipsisTarget: Crumb? {
        guard ellipsis.width > 0, let first = frames.firstIndex(where: { $0.width > 0 }), first > 0 else { return nil }
        return crumbs[first - 1]
    }

    override func accessibilityChildren() -> [Any]? {
        var list: [Any] = [backButton, forwardButton, upButton, refreshButton].filter { !$0.isHidden && $0.frame.width > 0 }
        if addressing {
            list.append(addressField)
        } else if filtering {
            list.append(filterField)
            list.append(clearButton)
        } else {
            if let t = ellipsisTarget {
                let e = PressElement(in: self, role: .button, label: "…", help: t.path, rect: { [weak self] in self?.ellipsis ?? .zero }, press: { [weak self] in self?.onCrumb?(t.path) })
                ellipsisElement = e
                list.append(e)
            }
            list.append(contentsOf: elements.enumerated().filter { frames.indices.contains($0.offset) && frames[$0.offset].width > 0 }.map(\.element))
            list.append(copyButton)
        }
        return list
    }

    /// 확인용
    var debugElements: [PressElement] { elements }
    /// 확인용: 경로 조각들의 자리 (자리가 모자라 뺀 조각은 너비 0)와 조각이 쓸 수 있는 오른쪽 끝, 맨 앞 "…" 자리
    var debugCrumbFrames: [NSRect] { layoutSubtreeIfNeeded(); return frames }
    var debugCrumbLimit: CGFloat { layoutSubtreeIfNeeded(); return crumbArea.maxX }
    var debugEllipsis: NSRect { layoutSubtreeIfNeeded(); return ellipsis }
    /// 확인용: "…" 을 누른 것처럼 (접지 않았으면 false)
    func debugPressEllipsis() -> Bool {
        guard let t = ellipsisTarget else { return false }
        onCrumb?(t.path)
        return true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 칸 안 자리를 이 줄의 좌표로 (칸 위 끝에서 칩 줄만큼 내려온 줄)
    private var geom: Geom.Pane { Geom.pane(CGRect(x: 0, y: -Tok.head, width: bounds.width, height: Tok.head + Tok.pathH + 400)) }

    override func layout() {
        super.layout()
        let g = geom
        backButton.frame = g.back
        forwardButton.frame = g.fwd
        upButton.frame = g.up
        refreshButton.frame = g.refresh
        for b in [upButton, refreshButton] { b.isHidden = b.frame.width <= 0 }
        copyButton.frame = g.copy
        crumbArea = g.crumb
        addressBox = g.address
        layoutCrumbs()
        // 걸러 보기: 그림, 입력 칸, 풀기 단추가 경로 자리를 쓴다
        let midY = bounds.height / 2
        filterMark.frame = NSRect(x: crumbArea.minX + Tok.spXS, y: midY - 7, width: 14, height: 14)
        let end = max(crumbArea.maxX, g.copy.maxX)
        clearButton.frame = NSRect(x: end - 20, y: midY - 10, width: 20, height: 20)
        let fx = filterMark.frame.maxX + Tok.spXS
        filterField.frame = NSRect(x: fx, y: midY - 9, width: max(0, clearButton.frame.minX - Tok.spXS - fx), height: 18)
        // 경로 입력: 상자 안쪽 8에 글자
        addressField.frame = NSRect(x: addressBox.minX + Tok.spS, y: addressBox.midY - TypeStyle.body.line / 2, width: max(0, addressBox.width - Tok.spS * 2), height: TypeStyle.body.line)
    }

    private func textWidth(_ s: String) -> CGFloat {
        ceil((s as NSString).size(withAttributes: TypeStyle.body.attrs(Pal.text)).width)
    }

    private func layoutCrumbs() {
        let lay = Geom.crumbLayout(widths: crumbs.map { textWidth($0.title) + Tok.crumbPad * 2 }, area: crumbArea)
        var spans = lay.spans[...]
        ellipsis = .zero
        if lay.ellipsis, let e = spans.popFirst() { ellipsis = NSRect(x: e.x0, y: crumbArea.minY, width: e.x1 - e.x0, height: crumbArea.height) }
        frames = crumbs.indices.map { k in
            guard k >= lay.first, let s = spans.popFirst() else { return .zero }
            return NSRect(x: s.x0, y: crumbArea.minY, width: s.x1 - s.x0, height: crumbArea.height)
        }
        // 앞 조각을 접었으면 이름표로 온전한 경로를 알린다
        toolTip = lay.first > 0 && !filtering && !addressing ? crumbs.last.map { Fmt.displayPath($0.path) } : nil
    }

    override func draw(_ dirtyRect: NSRect) {
        fill.setFill()
        bounds.fill()
        if addressing {
            // 경로 입력 상자: 입력 바탕에 강조 색 테두리 (Windows와 같다)
            Pal.field.setFill()
            NSBezierPath(roundedRect: addressBox, xRadius: Tok.rCtrl, yRadius: Tok.rCtrl).fill()
            let ring = NSBezierPath(roundedRect: addressBox.insetBy(dx: 0.75, dy: 0.75), xRadius: Tok.rCtrl, yRadius: Tok.rCtrl)
            ring.lineWidth = 1.5
            Pal.accent.setStroke()
            ring.stroke()
            return
        }
        if filtering { return }
        // 경로 위에 올리면 옅은 바탕 (빈 곳을 누르면 경로 입력)
        if hover != nil || nearPathArea {
            Pal.hover.setFill()
            NSBezierPath(roundedRect: crumbArea, xRadius: Tok.rCtrl, yRadius: Tok.rCtrl).fill()
        }
        let style = TypeStyle.body
        if ellipsis.width > 0 {
            if hover == -1 {
                Pal.selInactive.setFill()
                NSBezierPath(roundedRect: ellipsis.insetBy(dx: 0, dy: Tok.spHair), xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
            }
            drawIcon("more", in: ellipsis, size: 16, color: Pal.dim)
            drawIcon("chevron-right", in: NSRect(x: ellipsis.maxX, y: ellipsis.minY, width: Tok.chevW, height: ellipsis.height), size: 12, color: Pal.faint)
        }
        for (k, c) in crumbs.enumerated() where k < frames.count && frames[k].width > 0 {
            let r = frames[k]
            // 놓을 조각: 목록의 놓을 줄과 같은 선택 색
            let drop = drops.hot == k
            if drop || hover == k {
                (drop ? Pal.selFill : Pal.selInactive).setFill()
                NSBezierPath(roundedRect: r.insetBy(dx: 0, dy: Tok.spHair), xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
            }
            let last = k == crumbs.count - 1
            let tr = NSRect(x: r.minX + Tok.crumbPad, y: r.midY - style.line / 2, width: max(0, r.width - Tok.crumbPad * 1.5), height: style.line)
            (c.title as NSString).draw(with: tr, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine],
                                       attributes: style.attrs(drop ? Pal.selText : last && paneActive ? Pal.text : Pal.dim))
            if !last {
                drawIcon("chevron-right", in: NSRect(x: r.maxX, y: r.minY, width: Tok.chevW, height: r.height), size: 12, color: Pal.faint)
            }
        }
    }

    /// 마우스가 경로 자리의 빈 곳에 있는지 (그때도 옅은 바탕)
    private var nearPathArea = false

    private func drawIcon(_ name: String, in r: NSRect, size: CGFloat, color: NSColor) {
        guard let img = Icons.image(name, size: size, color: color) else { return }
        let s = img.size
        img.draw(in: NSRect(x: r.midX - s.width / 2, y: r.midY - s.height / 2, width: s.width, height: s.height),
                 from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    private func hit(_ p: NSPoint) -> Int? {
        if ellipsis.contains(p) { return -1 }
        return frames.firstIndex { $0.contains(p) }
    }

    override func mouseMoved(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        let h = filtering || addressing ? nil : hit(p)
        let area = !filtering && !addressing && crumbArea.contains(p)
        nearPath = !filtering && !addressing && (crumbArea.contains(p) || copyButton.frame.contains(p))
        if h != hover || area != nearPathArea {
            hover = h
            nearPathArea = area
            needsDisplay = true
            removeAllToolTips()
            if let h, h >= 0 { addToolTip(frames[h], owner: crumbs[h].path as NSString, userData: nil) }
            if h == -1, let t = ellipsisTarget { addToolTip(ellipsis, owner: t.path as NSString, userData: nil) }
        }
    }

    override func mouseExited(with event: NSEvent) {
        hover = nil
        nearPathArea = false
        nearPath = false
        needsDisplay = true
    }

    override func mouseDown(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        if filtering || addressing { return }
        if let k = hit(p) {
            if k == -1 { if let t = ellipsisTarget { onCrumb?(t.path) } } else { onCrumb?(crumbs[k].path) }
        } else if crumbArea.contains(p) {
            onEmptyClick?()
        }
    }
}

/// 칸 아래쪽 줄 (Windows와 같다): 높이 24, 왼쪽에 항목 수·고른 개수와 크기, 오른쪽에 보기 방식 단추 (지금 모양 그림과 작은 아래 꺾쇠).
/// 지금 칸이 아닌 칸은 글자를 한 단계 옅게
final class FootBar: NSView {
    var status = "" { didSet { if status != oldValue { needsDisplay = true; setAccessibilityValue(status) } } }
    var fill: NSColor = Pal.pane { didSet { needsDisplay = true } }
    /// 칸이 여럿인데 지금 칸이 아니면 글자를 옅게
    var faint = false { didSet { needsDisplay = true } }
    let viewButton = IconButton(icon: "more", tip: "보기", key: "⌘− ⌘+", size: NSSize(width: Tok.viewW, height: Tok.footH - Tok.spHair * 2))

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Tok.footH) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        viewButton.translatesAutoresizingMaskIntoConstraints = true
        addSubview(viewButton)
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("개수")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 칸 안 자리를 이 줄의 좌표로 (칸 아래 끝의 줄)
    private var geom: Geom.Pane {
        let h: CGFloat = 400
        let g = Geom.pane(CGRect(x: 0, y: bounds.height - h, width: bounds.width, height: h))
        return g
    }

    /// 보기 단추의 그림: 지금 모양(22 자리)과 작은 아래 꺾쇠(14 자리)
    func setView(_ stop: ViewStop) {
        let art = NSImage(size: NSSize(width: 36, height: 16), flipped: false) { r in
            Icons.view(stop.art).draw(in: NSRect(x: 3, y: 0, width: 16, height: 16))
            Icons.image("chevron-down", size: 12)?.draw(in: NSRect(x: 22 + 1, y: 1, width: 12, height: 12))
            return true
        }
        art.isTemplate = true
        viewButton.setArt(art)
        viewButton.tipName = "보기: \(stop.name)"
        viewButton.setAccessibilityValue(stop.name)
    }

    var statusRect: NSRect { geom.status }

    override func layout() {
        super.layout()
        viewButton.frame = geom.view
    }

    override func draw(_ dirtyRect: NSRect) {
        fill.setFill()
        bounds.fill()
        let r = statusRect
        let style = TypeStyle.small
        (status as NSString).draw(with: NSRect(x: r.minX, y: r.midY - style.line / 2, width: max(0, r.width), height: style.line),
                                  options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: style.attrs(faint ? Pal.faint : Pal.dim))
    }

    override func accessibilityChildren() -> [Any]? { [viewButton] }
}

/// 걸러 보기의 입력 칸: 테두리·바탕·안내 글자 없이 경로 막대에 놓인다. 키보드를 받으면 알린다 (그 칸이 지금 칸이 된다)
final class FilterField: NSTextField {
    var onFocus: (() -> Void)?

    override init(frame: NSRect) {
        super.init(frame: frame)
        isBordered = false
        drawsBackground = false
        focusRingType = .none
        font = TypeStyle.small.font
        textColor = Pal.text
        lineBreakMode = .byTruncatingTail
        usesSingleLineMode = true
        cell?.isScrollable = true
        setAccessibilityLabel("이 폴더에서 거르기")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { onFocus?() }
        return ok
    }
}
