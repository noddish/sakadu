import AppKit

/// 칸 아래 경로 막대 (시안 `.pathbar`): 위에 가는 선, 높이 28. 왼쪽부터 경로 조각, 오른쪽 끝에 보기 단추와 개수.
/// 경로 조각은 아이콘 12 + 이름(12pt), 마지막 조각만 진한 글자. 자리가 모자라면 앞 조각부터 이름을 줄인다.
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
    /// 개수 글자. 길이가 바뀌면 조각 자리도 바뀌니 다시 그린다 (조각은 손수 그린다: 자리만 다시 잡으면 옛 자리에 남는다)
    var status = "" { didSet { statusLabel.attributedStringValue = NSAttributedString(string: status, attributes: TypeStyle.small.attrs(Pal.dim)); needsLayout = true; needsDisplay = true } }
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
    /// 경로 입력: 켜면 경로 조각 자리가 입력 칸이 된다 (걸러 보기보다 먼저다: 끝나면 걸러 보기 칸이 다시 보인다).
    /// 칸에 설명 글자는 넣지 않는다 (앞의 그림과 이름표로 알린다)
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
    private let addressMark = NSImageView()
    /// 경로 조각이 없는 빈 곳을 눌렀다 (경로 입력을 연다)
    var onEmptyClick: (() -> Void)?

    private func showFields() {
        addressField.isHidden = !addressing
        addressMark.isHidden = !addressing
        let filter = filtering && !addressing
        filterField.isHidden = !filter
        filterMark.isHidden = !filter
        clearButton.isHidden = !filter
    }

    let filterField = FilterField()
    let clearButton = IconButton(symbol: "xmark.circle.fill", tip: "거르기 풀기", key: "esc", size: NSSize(width: 20, height: 20), pointSize: 11, radius: Tok.rRow)
    private let filterMark = NSImageView()

    let viewButton = IconButton(symbol: "list.bullet", tip: "보기", key: "⌘− ⌘+", size: NSSize(width: 24, height: 20), pointSize: 12, radius: Tok.rRow)
    private let statusLabel = NSTextField(labelWithString: "")
    private var frames: [NSRect] = []
    /// 좁아서 앞 조각을 뺐을 때 맨 앞에 그리는 … 의 자리 (뺀 것이 없으면 빈 네모)
    private var ellipsis = NSRect.zero
    private var ellW: CGFloat { textWidth("…") + gap * 2 }
    private var hover: Int?

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Tok.pathBarH) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        viewButton.translatesAutoresizingMaskIntoConstraints = true
        statusLabel.lineBreakMode = .byClipping
        addSubview(viewButton)
        addSubview(statusLabel)
        filterMark.image = .symbol("line.3.horizontal.decrease", "이 폴더에서 거르기", size: 11, weight: .medium)
        filterMark.contentTintColor = Pal.dim
        filterMark.toolTip = "이 폴더에서 거르기  ⇧⌘F"
        clearButton.translatesAutoresizingMaskIntoConstraints = true
        addressMark.image = .symbol("folder", "경로 입력", size: 11, weight: .medium)
        addressMark.contentTintColor = Pal.dim
        addressMark.toolTip = "경로 입력  ⌘L"
        addressField.setAccessibilityLabel("경로 입력")
        for v in [filterMark, filterField, clearButton, addressMark, addressField] as [NSView] {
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

    private func rebuildElements() {
        elements = crumbs.enumerated().map { k, c in
            PressElement(in: self, role: .button, label: c.title, help: c.path,
                         rect: { [weak self] in self.flatMap { $0.frames.indices.contains(k) ? $0.frames[k] : nil } ?? .zero },
                         press: { [weak self] in self?.onCrumb?(c.path) })
        }
        NSAccessibility.post(element: self, notification: .layoutChanged)
    }

    override func accessibilityChildren() -> [Any]? {
        var list: [Any] = []
        if addressing {
            list.append(addressField)
        } else if filtering {
            list.append(filterField)
            list.append(clearButton)
        } else {
            list.append(contentsOf: elements)
        }
        list.append(viewButton)
        list.append(statusLabel)
        return list
    }

    /// 확인용
    var debugElements: [PressElement] { elements }
    /// 확인용: 경로 조각들의 자리 (자리가 모자라 뺀 조각은 너비 0)와 조각이 쓸 수 있는 오른쪽 끝
    var debugCrumbFrames: [NSRect] { layoutSubtreeIfNeeded(); return frames }
    var debugCrumbLimit: CGFloat { layoutSubtreeIfNeeded(); return viewButton.frame.minX }
    var debugEllipsis: NSRect { layoutSubtreeIfNeeded(); return ellipsis }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private let sepW: CGFloat = 12
    private let gap = Tok.spHair

    override func layout() {
        super.layout()
        let midY = bounds.height / 2
        let sw = ceil(statusLabel.intrinsicContentSize.width) + 4
        statusLabel.frame = NSRect(x: bounds.width - Tok.spS - sw, y: midY - 8, width: sw, height: 16)
        viewButton.frame = NSRect(x: statusLabel.frame.minX - Tok.spS - 24, y: midY - 10, width: 24, height: 20)
        layoutCrumbs(maxX: viewButton.frame.minX - Tok.spS)
        // 걸러 보기: 그림, 입력 칸, 풀기 단추가 경로 조각 자리를 쓴다
        filterMark.frame = NSRect(x: Tok.spS + Tok.spXS, y: midY - 7, width: 14, height: 14)
        clearButton.frame = NSRect(x: viewButton.frame.minX - Tok.spS - 20, y: midY - 10, width: 20, height: 20)
        let fx = filterMark.frame.maxX + Tok.spXS
        filterField.frame = NSRect(x: fx, y: midY - 9, width: max(0, clearButton.frame.minX - Tok.spXS - fx), height: 18)
        // 경로 입력: 그림과 입력 칸이 보기 단추 앞까지 쓴다
        addressMark.frame = filterMark.frame
        addressField.frame = NSRect(x: fx, y: midY - 9, width: max(0, viewButton.frame.minX - Tok.spS - fx), height: 18)
    }

    private func textWidth(_ s: String) -> CGFloat {
        ceil((s as NSString).size(withAttributes: TypeStyle.small.attrs(Pal.dim)).width)
    }

    private func layoutCrumbs(maxX: CGFloat) {
        let pad = Tok.spXS
        let iconW = Tok.iconS
        let minW = pad + iconW + pad
        var widths = crumbs.map { pad + iconW + Tok.spXS + textWidth($0.title) + pad }
        let seps = CGFloat(max(0, crumbs.count - 1)) * (sepW + gap * 2)
        var over = widths.reduce(0, +) + seps - (maxX - Tok.spS)
        var i = 0
        while over > 0 && i < widths.count - 1 {
            let cut = min(over, widths[i] - minW)
            widths[i] -= cut
            over -= cut
            i += 1
        }
        // 아이콘만 남겨도 넘치면 앞 조각부터 뺀다: 개수 글자나 보기 단추 위로 넘어가지 않게 (마지막 조각은 늘 남긴다)
        var first = 0
        while over > 0 && first < widths.count - 1 {
            // 뺀 것이 있으면 맨 앞에 … 을 그린다: 그 자리도 센다
            if first == 0 { over += ellW }
            over -= widths[first] + sepW + gap * 2
            first += 1
        }
        if over > 0, !widths.isEmpty { widths[widths.count - 1] = max(minW, widths[widths.count - 1] - over) }
        ellipsis = first > 0 ? NSRect(x: Tok.spS, y: (bounds.height - Tok.crumbH) / 2, width: ellW - gap * 2, height: Tok.crumbH) : .zero
        // 앞 조각이 빠졌으면 이름표로 온전한 경로를 알린다
        toolTip = first > 0 && !filtering && !addressing ? crumbs.last.map { Fmt.displayPath($0.path) } : nil
        var x = Tok.spS + (first > 0 ? ellW : 0)
        frames = widths.enumerated().map { k, w in
            if k < first { return .zero }
            let r = NSRect(x: x, y: (bounds.height - Tok.crumbH) / 2, width: w, height: Tok.crumbH)
            x += w + (k < widths.count - 1 ? sepW + gap * 2 : 0)
            return r
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        fill.setFill()
        bounds.fill()
        Pal.sep.setFill()
        NSRect(x: 0, y: 0, width: bounds.width, height: 1).fill()
        if filtering || addressing { return }
        if ellipsis.width > 0 {
            let er = NSRect(x: ellipsis.minX, y: ellipsis.midY - TypeStyle.small.line / 2, width: ellipsis.width, height: TypeStyle.small.line)
            ("…" as NSString).draw(with: er, options: [.usesLineFragmentOrigin], attributes: TypeStyle.small.attrs(Pal.dim))
        }
        for (k, c) in crumbs.enumerated() where k < frames.count && frames[k].width > 0 {
            let r = frames[k]
            // 놓을 조각: 목록의 놓을 줄과 같은 선택 색
            let drop = drops.hot == k
            if drop || hover == k {
                (drop ? Pal.selFill : Pal.hover).setFill()
                NSBezierPath(roundedRect: r, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
            }
            let ir = NSRect(x: r.minX + Tok.spXS, y: r.midY - Tok.iconS / 2, width: Tok.iconS, height: Tok.iconS)
            c.icon.draw(in: ir, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            let last = k == crumbs.count - 1
            let tx = ir.maxX + Tok.spXS
            let tr = NSRect(x: tx, y: r.midY - TypeStyle.small.line / 2, width: max(0, r.maxX - Tok.spXS - tx), height: TypeStyle.small.line)
            if tr.width > 8 {
                (c.title as NSString).draw(with: tr, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine],
                                           attributes: TypeStyle.small.attrs(drop ? .alternateSelectedControlTextColor : (last && paneActive) || hover == k ? Pal.text : Pal.dim))
            }
            if !last {
                let sx = r.maxX + gap
                drawChevron(in: NSRect(x: sx, y: r.midY - 6, width: sepW, height: 12))
            }
        }
    }

    private func drawChevron(in r: NSRect) {
        let config = NSImage.SymbolConfiguration(pointSize: 8, weight: .semibold).applying(.init(paletteColors: [Pal.faint]))
        guard let img = NSImage(systemSymbolName: "chevron.right", accessibilityDescription: nil)?.withSymbolConfiguration(config) else { return }
        let s = img.size
        img.draw(in: NSRect(x: r.midX - s.width / 2, y: r.midY - s.height / 2, width: s.width, height: s.height),
                 from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseMoved(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        let h = filtering || addressing ? nil : frames.firstIndex { $0.contains(p) }
        if h != hover {
            hover = h
            needsDisplay = true
            removeAllToolTips()
            if let h { addToolTip(frames[h], owner: crumbs[h].path as NSString, userData: nil) }
        }
    }

    override func mouseExited(with event: NSEvent) {
        hover = nil
        needsDisplay = true
    }

    override func mouseDown(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        if filtering || addressing { return }
        if let k = frames.firstIndex(where: { $0.contains(p) }) { onCrumb?(crumbs[k].path) } else { onEmptyClick?() }
    }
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
