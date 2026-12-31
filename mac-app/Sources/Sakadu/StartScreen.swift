import AppKit
import SakaduBridge

/// 새 탭 시작 화면에 보일 것 (메인 창이 모은다): 이 공간에 고정한 것, 즐겨찾기, 최근 위치, 위치(디스크), 권할 기능
struct StartData {
    struct Place { var name: String; var path: String; var isDir: Bool }
    struct Disk { var name: String; var path: String; var free: UInt64; var total: UInt64 }
    var pins: [Place] = []
    var favs: [Place] = []
    var recent: [String] = []
    var disks: [Disk] = []
    /// 아직 써 보지 않은 기능 (앞의 몇 개만 카드로 놓인다)
    var tips: [FeatureTip] = []

    /// 붙어 있는 디스크들과 남은 자리 (사이드바의 이 Mac과 같은 것. Finder처럼 지울 수 있는 캐시까지 남은 자리로 센다)
    static func disks() -> [Disk] {
        let keys: [URLResourceKey] = [.volumeLocalizedNameKey, .volumeTotalCapacityKey, .volumeAvailableCapacityForImportantUsageKey]
        let urls = FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: keys, options: [.skipHiddenVolumes]) ?? []
        return urls.map { u in
            let v = try? u.resourceValues(forKeys: Set(keys))
            let total = UInt64(max(0, v?.volumeTotalCapacity ?? 0))
            let free = UInt64(max(0, v?.volumeAvailableCapacityForImportantUsage ?? 0))
            return Disk(name: v?.volumeLocalizedName ?? u.lastPathComponent, path: u.path, free: total > 0 ? free : 0, total: total)
        }
    }
}

/// 시작 화면 (Windows의 새 탭과 같다. 자리는 공용 계산 ui::start, 그리기는 여기서): 기능 카드, 제목, 고정한 폴더 카드, 최근 위치 줄, 위치 칸과 남은 자리 막대.
/// 누르면 연다(⌘는 새 탭, 가운데 단추도 새 탭). 화살표·Home·End로 옮기고 Return으로 연다 (처음 누른 키는 테두리만 보인다)
final class StartScreenView: NSView {
    enum Kind { case place, recent, disk, tip }
    struct Item {
        var kind: Kind
        var name: String
        var path: String
        var rect: NSRect
        var disk: StartData.Disk?
        /// 기능 카드 (name은 제목, path는 비어 있다)
        var tip: FeatureTip?
        var desc = ""
    }

    var data = StartData() { didSet { relayout() } }
    var filter = "" { didSet { if filter != oldValue { relayout(); cursor = 0 } } }
    var fill: NSColor = Pal.pane { didSet { needsDisplay = true } }
    /// 연다: 경로와 새 탭인지
    var onOpen: ((String, Bool) -> Void)?
    /// 최근 위치에서 뺀다
    var onForget: ((String) -> Void)?
    /// 기능 카드를 눌렀다
    var onTip: ((FeatureTip) -> Void)?
    /// 마우스로 눌렀다 (이 칸을 지금 칸으로)
    var onActivate: (() -> Void)?
    /// Tab·⇧Tab: 칸이 여럿이면 다음·이전 칸으로 (목록과 같다). 옮겼으면 true
    var onTab: ((Int) -> Bool)?
    /// 글자 키: 칸이 거르기 칩을 열고 넘겨받았으면 true (목록과 같다)
    var onType: ((NSEvent) -> Bool)?

    private(set) var items: [Item] = []
    private var heads: [(String, NSRect)] = []
    private var notes: [(String, NSRect)] = []
    private var titleRect = NSRect.zero
    private var contentHeight: CGFloat = 0
    private var laidWidth: CGFloat = -1
    private var laidHeight: CGFloat = -1
    private var hovered: Int? { didSet { if hovered != oldValue { needsDisplay = true } } }
    /// 키보드 자리 (테두리는 keys일 때만 보인다)
    private(set) var cursor = 0 { didSet { if cursor != oldValue { needsDisplay = true } } }
    /// 화살표를 눌렀다: 테두리를 보이고 Return으로 연다 (탭을 열자마자 Return으로 엉뚱한 곳에 가지 않게. Windows와 같다)
    private(set) var keys = false { didSet { if keys != oldValue { needsDisplay = true } } }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    /// 보이는 자리 (스크롤 뷰 안이면 그 창의 크기)
    private var visible: NSSize { enclosingScrollView?.contentView.bounds.size ?? bounds.size }

    /// 자리를 다시 구한다 (크기·거르기·보일 것이 바뀌었을 때). 스크롤 뷰의 문서 높이를 내용에 맞춘다
    func relayout() {
        let size = visible
        laidWidth = size.width
        laidHeight = size.height
        let c = Self.layout(width: size.width, height: size.height, filter: filter, data: data)
        items = c.items
        heads = c.heads
        notes = c.notes
        titleRect = c.title
        contentHeight = c.height
        let h = max(size.height, contentHeight)
        if frame.size != NSSize(width: size.width, height: h) { setFrameSize(NSSize(width: size.width, height: h)) }
        cursor = min(cursor, max(0, items.count - 1))
        if keys && items.isEmpty { keys = false }
        rebuildTips()
        needsDisplay = true
        NSAccessibility.post(element: self, notification: .layoutChanged)
    }

    override func layout() {
        super.layout()
        let size = visible
        if size.width != laidWidth || size.height != laidHeight { relayout() }
    }

    /// 공용 자리 계산 (sakadu_start_layout): 보이는 자리 전체에서 (스크롤은 스크롤 뷰가 한다)
    static func layout(width: CGFloat, height: CGFloat, filter: String, data: StartData)
        -> (items: [Item], heads: [(String, NSRect)], notes: [(String, NSRect)], title: NSRect, height: CGFloat) {
        var keep: [UnsafeMutablePointer<CChar>] = []
        defer { keep.forEach { free($0) } }
        func c(_ s: String) -> UnsafePointer<CChar> {
            let p = strdup(s)!
            keep.append(p)
            return UnsafePointer(p)
        }
        let pins = data.pins.map { SakaduPlace(name: c($0.name), path: c($0.path), is_dir: $0.isDir) }
        let favs = data.favs.map { SakaduPlace(name: c($0.name), path: c($0.path), is_dir: $0.isDir) }
        let recent: [UnsafePointer<CChar>?] = data.recent.map { c($0) }
        let disks = data.disks.map { SakaduStartDrive(name: c($0.name), free: $0.free, total: $0.total) }
        let tips = data.tips.map(\.rawValue)
        let area = SakaduRect(l: 0, t: 0, r: Float(width), b: Float(height))
        let s = pins.withUnsafeBufferPointer { p in favs.withUnsafeBufferPointer { f in recent.withUnsafeBufferPointer { r in disks.withUnsafeBufferPointer { d in
            sakadu_start_layout(area, filter, 0, p.baseAddress, p.count, f.baseAddress, f.count, r.baseAddress, r.count, d.baseAddress, d.count, tips, tips.count)
        } } } }
        defer { sakadu_start_free(s) }
        func rect(_ r: SakaduRect) -> NSRect { NSRect(x: CGFloat(r.l), y: CGFloat(r.t), width: CGFloat(r.r - r.l), height: CGFloat(r.b - r.t)) }
        var items: [Item] = []
        for i in 0..<sakadu_start_count(s) {
            var it = SakaduStartItem()
            guard sakadu_start_item(s, i, &it) else { continue }
            let path = String(cString: it.path)
            switch it.kind {
            case 0: items.append(Item(kind: .place, name: String(cString: it.name), path: path, rect: rect(it.rect)))
            // 최근 위치는 탭·사이드바처럼 맥의 표시 이름으로 ("Library" → "라이브러리")
            case 1: items.append(Item(kind: .recent, name: Fmt.displayName(path), path: path, rect: rect(it.rect)))
            case 3 where data.disks.indices.contains(it.drive):
                let d = data.disks[it.drive]
                items.append(Item(kind: .disk, name: d.name, path: d.path, rect: rect(it.rect), disk: d))
            case 4:
                guard let tip = FeatureTip(rawValue: UInt32(it.drive)) else { continue }
                items.append(Item(kind: .tip, name: String(cString: it.name), path: "", rect: rect(it.rect), tip: tip, desc: path))
            default: break
            }
        }
        func texts(_ which: UInt32) -> [(String, NSRect)] {
            var out: [(String, NSRect)] = []
            var t = SakaduStartText()
            var i = 0
            while sakadu_start_text(s, which, i, &t) {
                out.append((String(cString: t.text), rect(t.rect)))
                i += 1
            }
            return out
        }
        var title = SakaduRect()
        let h = sakadu_start_frame(s, &title)
        return (items, texts(0), texts(1), rect(title), CGFloat(h))
    }

    // ── 그리기 (Windows paint_start와 같다) ──

    override func draw(_ dirtyRect: NSRect) {
        fill.setFill()
        dirtyRect.fill()
        let ap = effectiveAppearance
        if titleRect.height > 0 {
            ("어디로 이동할까요?" as NSString).draw(with: titleRect, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: TypeStyle.title.attrs(Pal.text))
        }
        for (s, r) in heads { draw(s, in: r, TypeStyle.label, Pal.faint) }
        for (s, r) in notes { draw(s, in: r, TypeStyle.small, Pal.faint) }
        for (i, it) in items.enumerated() where it.rect.intersects(dirtyRect) {
            let r = it.rect
            let hot = hovered == i
            let ic = NSRect(x: r.minX + 12, y: (r.midY - 8).rounded(), width: 16, height: 16)
            let radius: CGFloat
            if it.kind == .recent {
                radius = Tok.rRow
                if hot { SidebarOutline.hoverFill(ap).setFill(); NSBezierPath(roundedRect: r, xRadius: radius, yRadius: radius).fill() }
                Icons.folder.draw(in: ic)
                let name = it.name as NSString
                let parent = Fmt.displayPath((it.path as NSString).deletingLastPathComponent)
                // 이름이 먼저다: 위치가 짧으면 남는 폭을 이름이 다 쓴다 (위치가 길 때만 6:4). 위치가 뜰 때 이름이 줄지 않게 늘 위치만큼 빼고 잰다 (Windows와 같다)
                let room = r.width - 36 - 8
                let parentW = ceil((parent as NSString).size(withAttributes: TypeStyle.small.attrs(Pal.faint)).width) + 1 + 12
                let nw = min(name.size(withAttributes: TypeStyle.body.attrs(Pal.text)).width + 4, max(room - parentW, room * 0.6))
                draw(it.name, in: NSRect(x: r.minX + 36, y: r.minY, width: nw, height: r.height), TypeStyle.body, Pal.text)
                // 어디 있는 폴더인지는 마우스를 올리거나 키보드로 고른 줄에만
                if hot || (keys && cursor == i) {
                    let x = r.minX + 36 + nw + 12
                    draw(parent, in: NSRect(x: x, y: r.minY, width: max(0, r.maxX - 8 - x), height: r.height), TypeStyle.small, Pal.faint, truncate: .byTruncatingMiddle)
                }
            } else if let tip = it.tip {
                radius = Tok.rCtrl
                drawTip(tip, it, hot: hot, ap)
            } else {
                // 칸: 옅은 면에 아이콘과 이름 한 줄, 올리면 한 단계 진한 면 (대비 높이기에서는 테두리)
                radius = Tok.rCtrl
                drawCell(r, hot: hot, ap)
                (it.kind == .disk ? Icons.file(it.path) : Icons.folder).draw(in: ic)
                draw(it.name, in: NSRect(x: r.minX + 36, y: r.minY, width: max(0, r.width - 48), height: r.height), TypeStyle.body, Pal.text)
                if let d = it.disk, d.total > 0 {
                    let used = CGFloat(sakadu_drive_used(d.free, d.total))
                    Self.drawGauge(NSRect(x: r.minX + 12, y: r.maxY - 8, width: r.width - 24, height: 4), used: used)
                }
            }
            if keys && cursor == i && (window?.firstResponder === self || !filter.isEmpty) {
                Pal.focus.setStroke()
                let f = NSBezierPath(roundedRect: r.insetBy(dx: Tok.focusW / 2, dy: Tok.focusW / 2), xRadius: radius, yRadius: radius)
                f.lineWidth = Tok.focusW
                f.stroke()
            }
        }
    }

    /// 카드와 칸의 바탕: 옅은 면, 올리면 한 단계 진한 면, 대비 높이기에서는 테두리
    private func drawCell(_ r: NSRect, hot: Bool, _ ap: NSAppearance) {
        let shape = NSBezierPath(roundedRect: r, xRadius: Tok.rCtrl, yRadius: Tok.rCtrl)
        (ap.isHighContrast ? Pal.window : Pal.control).setFill()
        shape.fill()
        if hot { SidebarOutline.hoverFill(ap).setFill(); shape.fill() }
        guard ap.isHighContrast else { return }
        Pal.sep.setStroke()
        let b = NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: Tok.rCtrl, yRadius: Tok.rCtrl)
        b.lineWidth = 1
        b.stroke()
    }

    /// 기능 카드 (Windows tips::paint_card와 같다): 그림, 제목, 설명, '해 보기' 단추. 강조 색은 그림에만 쓰고, 올리면 단추가 진해진다
    private func drawTip(_ tip: FeatureTip, _ it: Item, hot: Bool, _ ap: NSAppearance) {
        drawCell(it.rect, hot: false, ap)
        let p = sakadu_tip_parts(Geom.sakadu(it.rect))
        tip.draw(layer: 0, in: Geom.rect(p.art), color: Pal.dim)
        tip.draw(layer: 1, in: Geom.rect(p.art), color: Pal.accent)
        draw(it.name, in: Geom.rect(p.title), TypeStyle.strong, Pal.text)
        draw(it.desc, in: Geom.rect(p.desc), TypeStyle.small, Pal.dim)
        let go = Geom.rect(p.go)
        SidebarOutline.drawRaised(go, radius: Tok.rRow, appearance: ap)
        if hot {
            SidebarOutline.hoverFill(ap).setFill()
            NSBezierPath(roundedRect: go, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
        }
        draw(FeatureTip.go, in: go, TypeStyle.body, Pal.text, align: .center)
    }

    private func draw(_ s: String, in r: NSRect, _ style: TypeStyle, _ color: NSColor, align: NSTextAlignment = .natural, truncate: NSLineBreakMode = .byTruncatingTail) {
        let y = (r.midY - style.line / 2).rounded()
        (s as NSString).draw(with: NSRect(x: r.minX, y: y, width: r.width, height: style.line), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine],
                             attributes: style.attrs(color, align: align, truncate: truncate))
    }

    /// 쓴 만큼 채운 막대 (Windows paint_gauge): 거의 찼으면(90% 넘게) 빨간색
    static func drawGauge(_ bar: NSRect, used: CGFloat) {
        let radius = bar.height / 2
        Pal.text.withAlphaComponent(0.10).setFill()
        NSBezierPath(roundedRect: bar, xRadius: radius, yRadius: radius).fill()
        guard used > 0 else { return }
        (used > 0.9 ? NSColor(srgbRed: 0.80, green: 0.20, blue: 0.16, alpha: 1) : Pal.faint).setFill()
        NSBezierPath(roundedRect: NSRect(x: bar.minX, y: bar.minY, width: bar.width * min(used, 1), height: bar.height), xRadius: radius, yRadius: radius).fill()
    }

    // ── 마우스 ──

    func item(at point: NSPoint) -> Int? { items.firstIndex { $0.rect.contains(point) } }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseMoved(with event: NSEvent) { hovered = item(at: convert(event.locationInWindow, from: nil)) }
    override func mouseExited(with event: NSEvent) { hovered = nil }

    /// 한 번 누르면 연다 (⌘이면 새 탭에서. Windows의 Ctrl)
    override func mouseDown(with event: NSEvent) {
        onActivate?()
        window?.makeFirstResponder(self)
        guard let i = item(at: convert(event.locationInWindow, from: nil)) else { return }
        cursor = i
        keys = false
        open(i, newTab: event.modifierFlags.contains(.command))
    }

    /// 가운데 단추: 새 탭에서 연다
    override func otherMouseUp(with event: NSEvent) {
        guard event.buttonNumber == 2 else { super.otherMouseUp(with: event); return }
        if let i = item(at: convert(event.locationInWindow, from: nil)) { open(i, newTab: true) } else { super.otherMouseUp(with: event) }
    }

    func open(_ i: Int, newTab: Bool) {
        guard items.indices.contains(i) else { return }
        keys = false
        if let tip = items[i].tip { onTip?(tip) } else { onOpen?(items[i].path, newTab) }
    }

    /// 우클릭 메뉴: 열기·새 탭에서 열기, 최근 위치면 빼기 (Windows와 같은 줄. 속성은 맥에 없다)
    override func menu(for event: NSEvent) -> NSMenu? {
        onActivate?()
        guard let i = item(at: convert(event.locationInWindow, from: nil)) else { return nil }
        cursor = i
        return menu(for: i)
    }

    func menu(for i: Int) -> NSMenu? {
        // 기능 카드에는 메뉴가 없다 (열 곳이 아니다)
        guard items.indices.contains(i), items[i].tip == nil else { return nil }
        let it = items[i]
        let m = NSMenu()
        m.autoenablesItems = false
        m.addItem(actionItem("열기") { [weak self] in self?.onOpen?(it.path, false) })
        m.addItem(actionItem("새 탭에서 열기") { [weak self] in self?.onOpen?(it.path, true) })
        if it.kind == .recent {
            m.addItem(.separator())
            m.addItem(actionItem("최근 위치에서 빼기") { [weak self] in self?.onForget?(it.path) })
        }
        return m
    }

    // ── 키 ──

    /// 화살표 방향으로 옮긴다 (nav 0 ← 1 → 2 ↑ 3 ↓ 4 Home 5 End: 공용 neighbor). 처음 누른 화살표는 테두리만 보인다 (어디에 있는지 먼저 보이게)
    func move(_ nav: UInt32) {
        let n = items.count
        guard n > 0 else { return }
        if keys {
            var rects = items.map { SakaduRect(l: Float($0.rect.minX), t: Float($0.rect.minY), r: Float($0.rect.maxX), b: Float($0.rect.maxY)) }
            cursor = sakadu_start_neighbor(&rects, n, cursor, nav)
        }
        keys = true
        reveal()
    }

    /// 키보드 자리의 것을 연다 (거르기 칸의 Return)
    func openCursor(newTab: Bool) {
        if items.indices.contains(cursor) { open(cursor, newTab: newTab) } else { NSSound.beep() }
    }

    override func keyDown(with event: NSEvent) {
        let mods = event.modifierFlags.intersection([.command, .option, .control, .shift])
        let n = items.count
        // Tab·⇧Tab: 칸이 여럿이면 다음·이전 칸으로 (목록·아이콘 보기와 같다). 하나면 시스템 키보드 탐색에 맡긴다
        if event.specialKey == .tab || event.specialKey == .backTab, mods.subtracting([.shift]).isEmpty,
           onTab?(event.specialKey == .backTab || mods.contains(.shift) ? -1 : 1) == true {
            return
        }
        switch event.specialKey {
        case .leftArrow? where mods.isEmpty: move(0)
        case .rightArrow? where mods.isEmpty: move(1)
        case .upArrow? where mods.isEmpty: move(2)
        case .downArrow? where mods.isEmpty: move(3)
        case .home? where mods.isEmpty: move(4)
        case .end? where mods.isEmpty: move(5)
        case .pageUp?, .pageDown?:
            guard let clip = enclosingScrollView?.contentView else { return }
            let page = max(40, clip.bounds.height - 40)
            var o = clip.bounds.origin
            o.y = min(max(0, o.y + (event.specialKey == .pageUp ? -page : page)), max(0, frame.height - clip.bounds.height))
            clip.scroll(to: o)
            enclosingScrollView?.reflectScrolledClipView(clip)
        case .carriageReturn?, .enter? where !mods.contains(.shift):
            // 테두리가 보이거나 글자로 걸러 두었을 때만 연다 (아니면 테두리부터 보인다)
            if (keys || !filter.isEmpty) && items.indices.contains(cursor) { open(cursor, newTab: mods.contains(.command)) } else { keys = n > 0 }
        case .delete? where mods == [.command], .deleteForward? where mods.isEmpty:
            // 최근 위치 줄이면 목록에서 뺀다. 다른 것은 지우지 않는다 (Windows와 같다)
            if keys, items.indices.contains(cursor), items[cursor].kind == .recent { onForget?(items[cursor].path) } else { NSSound.beep() }
        default:
            if onType?(event) == true { return }
            super.keyDown(with: event)
        }
    }

    /// ⌘⌫는 메뉴 막대의 '휴지통으로 이동'보다 먼저 받는다 (시작 화면에는 휴지통으로 보낼 것이 없다)
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self, event.specialKey == .delete,
              event.modifierFlags.intersection([.command, .option, .control, .shift]) == [.command] else { return super.performKeyEquivalent(with: event) }
        keyDown(with: event)
        return true
    }

    // 키보드를 받으면 이 칸이 지금 칸이 된다 (목록·아이콘 보기와 같다: 메뉴의 ⌘W·⌘T가 이 칸에 간다)
    override func becomeFirstResponder() -> Bool {
        needsDisplay = true
        onActivate?()
        return true
    }
    override func resignFirstResponder() -> Bool { needsDisplay = true; return true }

    /// 키보드로 옮긴 항목이 보이게 스크롤한다. 첫 항목이면 제목까지, 기능 카드면 구역 이름까지 보이게 맨 위로
    private func reveal() {
        guard items.indices.contains(cursor) else { return }
        let r = items[cursor].rect
        scrollToVisible(cursor == 0 || items[cursor].tip != nil ? NSRect(x: 0, y: 0, width: 1, height: r.maxY + 8) : r.insetBy(dx: 0, dy: -8))
    }

    /// 거르는 글자를 친 뒤: 맞는 첫 항목에 둔다 (Windows와 같다. 테두리는 글자가 있을 때 보인다)
    func filtered() {
        cursor = 0
        keys = !filter.isEmpty && !items.isEmpty
    }

    /// 확인용: 그 키를 누른 것처럼 (자리 이름: left right up down home end return delete, ⌘이면 cmd)
    func debugKey(_ name: String, cmd: Bool = false) {
        let keys: [String: (Int, UInt16)] = ["left": (NSLeftArrowFunctionKey, 123), "right": (NSRightArrowFunctionKey, 124), "up": (NSUpArrowFunctionKey, 126),
                                            "down": (NSDownArrowFunctionKey, 125), "home": (NSHomeFunctionKey, 115), "end": (NSEndFunctionKey, 119),
                                            "return": (13, 36), "delete": (127, 51)]
        guard let (ch, code) = keys[name] else { return }
        let chars = String(utf16CodeUnits: [unichar(ch)], count: 1)
        var flags: NSEvent.ModifierFlags = ch > 0xF000 ? [.numericPad, .function] : []
        if cmd { flags.insert(.command) }
        guard let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window?.windowNumber ?? 0,
                                       context: nil, characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code) else { return }
        keyDown(with: e)
    }
    var debugState: (cursor: Int, keys: Bool) { (cursor, keys) }

    // ── 이름표·손쉬운 사용 ──

    private var tips: [NSView.ToolTipTag] = []

    /// 마우스를 올려 두면: 경로, 디스크는 남은 자리 (Windows와 같다). 기능 카드는 카드에 다 적혀 있다
    private func rebuildTips() {
        tips.forEach(removeToolTip)
        tips = items.filter { $0.tip == nil }.map { it in
            let text = it.disk.map { $0.total > 0 ? "\(Fmt.bytes($0.free)) 남음" : Fmt.displayPath($0.path) } ?? Fmt.displayPath(it.path)
            return addToolTip(it.rect, owner: text as NSString, userData: nil)
        }
        elements = items.enumerated().map { i, it in
            PressElement(in: self, role: .button, label: it.name, help: it.tip != nil ? it.desc : it.disk.map { $0.total > 0 ? "\(Fmt.bytes($0.free)) 남음" : "" } ?? Fmt.displayPath(it.path),
                         rect: { [weak self] in self?.items.indices.contains(i) == true ? self!.items[i].rect : .zero }) { [weak self] in self?.open(i, newTab: false) }
        }
    }

    private var elements: [PressElement] = []
    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .group }
    override func accessibilityLabel() -> String? { "새 탭" }
    override func accessibilityChildren() -> [Any]? { elements }
}
