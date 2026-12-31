import AppKit

/// 칸의 칩 줄 (Windows와 같다): 높이 44, 탭은 알약 모양의 칩이고 그 뒤에 새 탭(+), 오른쪽 끝에 돋보기(이 폴더에서 거르기).
/// 자리는 공용 계산 그대로다 (ui::chip_strip, tab_rects, tab_more, tab_natural_w, close_rect, add_rect, find_button, filter_chip):
/// 칩은 이름 길이대로, 넘치면 지금 탭은 제 폭을 지키고 나머지가 줄어든다. 지금 탭은 바탕이 있는 칩(지금 칸이면 옅은 강조 색),
/// 나머지는 글자만이고 바탕 없는 칩끼리는 짧은 세로선으로 나눈다. 걸러 보는 동안은 돋보기 대신 오른쪽에 거르기 칩이 선다.
/// 탭을 끄는 걸음 (탭 줄이 알리고, 칸 관리자가 떠 있는 탭과 놓을 곳을 정한다)
enum TabDragPhase {
    /// 그 탭을 끌기 시작했다 (함께 오는 자리는 처음 누른 자리)
    case began(tab: Int)
    case moved
    case ended
}

final class FolderTabStrip: NSView {
    struct Item: Equatable {
        var title: String
        var path: String
    }

    var items: [Item] = [] {
        didSet {
            if items.count != oldValue.count { flow = nil }
            rebuildTips(); rebuildElements(); needsLayout = true; needsDisplay = true
        }
    }
    var current = 0 { didSet { rebuildTips(); rebuildElements(); needsLayout = true; needsDisplay = true } }
    /// 이 칸이 지금 칸인지 (지금 탭 칩을 옅은 강조 색으로. 다른 칸의 지금 탭은 회색 바탕)
    var paneActive = true { didSet { needsDisplay = true } }
    /// 칸 바탕 (다른 칸은 한 단계 가라앉힌다)
    var fill: NSColor = Pal.pane { didSet { needsDisplay = true } }
    /// ⌘·⇧+클릭으로 함께 고른 탭 (#159, 지금 탭 포함). 지금 탭 말고도 고른 것이 있을 때만 채운다
    var picked: Set<Int> = [] { didSet { if picked != oldValue { needsDisplay = true } } }

    var onSelect: ((Int) -> Void)?
    /// ⌘(add)·⇧(range)+클릭: 여러 개 고르기 (#159, Windows의 Ctrl·Shift+클릭. 맥에서 ⌃+클릭은 우클릭이다)
    var onPick: ((_ tab: Int, _ add: Bool, _ range: Bool) -> Void)?
    var onClose: ((Int) -> Void)?
    var onAdd: (() -> Void)?
    /// 탭을 끈다: 걸음과 마우스 자리 (창 좌표)
    var onDrag: ((TabDragPhase, NSPoint) -> Void)?
    /// 탭 위에 파일을 놓으면 그 탭의 폴더로 (칸이 잇는다). 놓을 탭은 선택 색으로 강조한다
    private(set) lazy var drops = FolderDropZone { [weak self] in self?.needsDisplay = true }

    /// 돋보기: 누르면 이 폴더에서 거르기 (⇧⌘F와 같다). 걸러 보는 동안과 칸이 좁을 때는 없다
    let findButton = IconButton(icon: "search", tip: "이 폴더에서 거르기", key: "⇧⌘F", size: NSSize(width: Tok.findW, height: Tok.findW), radius: Tok.findW / 2)
    /// 걸러 보기: 켜면 돋보기 자리에 거르기 칩(그림, 입력 칸, 개수, 풀기)이 선다. 칸에 설명 글자는 넣지 않는다 (앞의 그림과 이름표로 알린다)
    var filtering = false {
        didSet {
            guard filtering != oldValue else { return }
            showFields()
            needsLayout = true
            needsDisplay = true
            NSAccessibility.post(element: self, notification: .layoutChanged)
        }
    }
    let filterField = SingleLineField()
    let clearButton = IconButton(icon: "close", tip: "거르기 풀기", key: "esc", size: NSSize(width: 20, height: 20), iconSize: 12, radius: 10)
    /// 거르기 칩 안의 개수 ("12개", 고른 것이 있으면 "2/12개". Windows와 같다)
    var filterCount = "" { didSet { if filterCount != oldValue { needsDisplay = true } } }

    private var hoverTab: Int?
    private var hoverClose = false
    private var hoverAdd = false
    /// 마우스가 올라간 가려진 탭 표시 (0: 앞쪽 ‹, 1: 뒤쪽 ›)
    private var hoverMore: Int?

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: Tok.head) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        for v in [findButton, clearButton] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = true
            addSubview(v)
        }
        filterField.setAccessibilityLabel("이 폴더에서 거르기")
        addSubview(filterField)
        showFields()
        setAccessibilityElement(true)
        setAccessibilityRole(.tabGroup)
        setAccessibilityLabel("탭")
        registerForDraggedTypes([.fileURL])
    }

    private func showFields() {
        filterField.isHidden = !filtering
        clearButton.isHidden = !filtering
        findButton.isHidden = filtering || chipGeom.find.width <= 0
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

    // ── 자리 (공용 계산) ──

    private struct ChipGeom {
        var chips: [NSRect] = []
        var add = NSRect.zero
        /// 가려진 탭이 있는 쪽 끝의 표시 [앞쪽, 뒤쪽] (없으면 폭 0)
        var more = [NSRect.zero, NSRect.zero]
        var find = NSRect.zero
        var filter = NSRect.zero
        /// 칩을 그리는 오른쪽 끝 (오른쪽 자리 앞까지)
        var clipRight: CGFloat = 0
    }
    private struct GeomKey: Equatable {
        var width: CGFloat
        var titles: [String]
        var current: Int
        var filtering: Bool
    }
    private var geomCache: (key: GeomKey, geom: ChipGeom)?

    private var chipGeom: ChipGeom {
        let key = GeomKey(width: bounds.width, titles: items.map(\.title), current: current, filtering: filtering)
        if let c = geomCache, c.key == key { return c.geom }
        let pane = CGRect(x: 0, y: 0, width: bounds.width, height: Tok.head + 400)
        let g = Geom.pane(pane)
        var out = ChipGeom()
        // 오른쪽 자리: 걸러 보는 동안은 거르기 칩, 아니면 오른쪽 끝의 폭 0 자리 (개수는 아래쪽 줄에 있다)
        let right = filtering ? g.filter : NSRect(x: g.head.maxX - Tok.spS, y: g.head.minY + Tok.spS, width: 0, height: g.head.height - Tok.spS * 2)
        out.filter = filtering ? g.filter : .zero
        out.find = filtering ? .zero : Geom.findButton(pane: pane, right: right)
        let reserve = right.width + (out.find.width > 0 ? out.find.width + Tok.spXS : 0)
        let strip = Geom.chipStrip(pane: pane, right: reserve)
        let natural = items.map { Geom.tabNaturalW(Self.textWidth($0.title), tabs: items.count) }
        (out.chips, out.add) = Geom.tabRects(strip: strip, natural: natural, active: current)
        out.more = Geom.tabMore(out.chips)
        out.clipRight = max(0, right.minX - Tok.spXS)
        geomCache = (key, out)
        return out
    }

    static func textWidth(_ s: String) -> CGFloat { (s as NSString).size(withAttributes: TypeStyle.body.attrs(Pal.text)).width }

    /// 탭이 그려지는 자리 (끄는 동안과 놓은 뒤에는 미끄러지는 중일 수 있다. 가려진 칩은 폭 0)
    private func tabRect(_ i: Int) -> NSRect {
        var r = slotRect(i)
        if let f = flow, f.count == items.count + 1, r.width > 0 { r.origin.x = f[i] }
        return r
    }

    /// 탭의 제자리 (끌지 않을 때의 자리)
    func slotRect(_ i: Int) -> NSRect {
        let c = chipGeom.chips
        return c.indices.contains(i) ? c[i] : .zero
    }

    /// 보이는 칩 사이의 간격 (칩이 하나뿐이면 4. Windows strip_origin_gap과 같다)
    var dragGap: CGFloat {
        let shown = chipGeom.chips.filter { $0.width > 0 }
        return shown.count >= 2 ? max(0, shown[1].minX - shown[0].maxX) : Tok.spXS
    }

    // ── 탭 끌기: 빈자리를 만들며 비켜나기 (계산은 공용 코드 StripPlan, Windows와 같다) ──

    /// 끄는 동안의 모습: 이 줄에서 끌어낸 탭과, 이 줄에 놓으려는 카드 (가운데는 이 줄의 좌표)
    private var drag: (skip: Int?, fold: Set<Int>, drop: (center: CGFloat, width: CGFloat)?)?
    /// 지금 그려지는 자리: 탭마다 왼쪽 끝, 마지막 하나는 새 탭 단추가 붙는 끝. 움직이지 않을 때는 nil (제자리)
    private var flow: [CGFloat]?
    private var flowTimer: Timer?
    /// 확인용: 미끄러지지 않고 바로 옮긴다
    var debugNoMotion = false
    private var motion: Bool { !debugNoMotion && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    private var slots: [CGFloat] { let g = chipGeom; return g.chips.map(\.minX) + [g.add.minX] }

    private func plan() -> StripPlan {
        let chips = chipGeom.chips
        let origin = chips.first { $0.width > 0 }?.minX ?? 0
        // 함께 끄는 탭(#159)은 접힌다: 잡은 탭 말고는 폭 0으로 넘긴다 (잡은 탭은 skip으로 빠진다. Windows sizes_without과 같다)
        let fold = drag?.fold ?? []
        let sizes = chips.enumerated().map { i, r in i != drag?.skip && fold.contains(i) ? 0 : r.width }
        return StripPlan.make(sizes: sizes, origin: origin, gap: dragGap, skip: drag?.skip, drop: drag?.drop)
    }

    /// 가야 할 자리 (끄는 중이면 빈자리를 둔 자리, 아니면 제자리)
    private var goals: [CGFloat] {
        guard drag != nil else { return slots }
        let p = plan()
        let home = slots
        return items.indices.map { p.targets[$0] ?? home[$0] } + [p.end]
    }

    /// 끄는 동안 부른다: 빈자리를 만들고, 놓을 자리(그 탭 앞에 넣는다. 끝이면 탭 수)를 돌려준다.
    /// fold: 잡은 탭과 함께 끌어 줄에서 접히는 탭들 (#159)
    @discardableResult
    func showDrag(skip: Int?, fold: Set<Int> = [], drop: (center: CGFloat, width: CGFloat)?) -> Int {
        drag = (skip, fold, drop)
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
    var debugDragFold: Set<Int> { drag?.fold ?? [] }

    private func closeRect(_ i: Int) -> NSRect { Geom.tabClose(tabRect(i)) }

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

    override func accessibilityChildren() -> [Any]? {
        var list: [Any] = elements
        if filtering { list += [filterField, clearButton] } else if !findButton.isHidden { list.append(findButton) }
        return list
    }

    /// 확인용
    var debugElements: [PressElement] { elements }

    /// 탭이 하나면 닫을 수 없다 (× 없음)
    private var canClose: Bool { items.count > 1 }

    private var addRect: NSRect {
        var r = chipGeom.add
        if let f = flow, f.count == items.count + 1, let x = f.last { r.origin.x = x }
        return r
    }

    /// 가려진 탭 표시의 자리. 탭을 끄는 동안과 미끄러지는 동안에는 칩이 비켜나므로 거둔다
    private func moreRect(_ side: Int) -> NSRect { drag == nil && flow == nil ? chipGeom.more[side] : .zero }

    /// 그쪽에 가려진 탭의 수와 가장 가까운 탭
    private func hidden(_ side: Int) -> (count: Int, nearest: Int)? {
        let chips = chipGeom.chips
        guard let first = chips.firstIndex(where: { $0.width > 0 }), let last = chips.lastIndex(where: { $0.width > 0 }) else { return nil }
        if side == 0 { return first > 0 ? (first, first - 1) : nil }
        return last + 1 < chips.count ? (chips.count - 1 - last, last + 1) : nil
    }

    private func moreAt(_ p: NSPoint) -> Int? { [0, 1].first { moreRect($0).width > 0 && moreRect($0).contains(p) } }

    /// 확인용: 가려진 탭 표시의 자리 [앞쪽, 뒤쪽]
    var debugMore: [NSRect] { [moreRect(0), moreRect(1)] }

    private func rebuildTips() {
        removeAllToolTips()
        for side in [0, 1] where moreRect(side).width > 0 {
            if let h = hidden(side) { addToolTip(moreRect(side), owner: "\(side == 0 ? "앞" : "뒤")에 탭 \(h.count)개 더" as NSString, userData: nil) }
        }
        for (i, it) in items.enumerated() where tabRect(i).width > 0 { addToolTip(tabRect(i), owner: it.path as NSString, userData: nil) }
    }

    override func layout() {
        super.layout()
        let g = chipGeom
        showFields()
        findButton.frame = g.find
        // 거르기 칩 안: 그림 (왼쪽 8), 입력 칸 (왼쪽 28부터 개수 앞까지), 개수, 풀기 (오른쪽 4). Windows filter_parts와 같은 자리
        let chip = g.filter
        clearButton.frame = NSRect(x: chip.maxX - 24, y: chip.minY + 4, width: 20, height: max(0, chip.height - 8))
        let count = countRect(chip)
        let line = TypeStyle.body.line
        filterField.frame = NSRect(x: chip.minX + 28, y: chip.midY - line / 2, width: max(0, max(count.minX - 6, chip.minX + 60) - chip.minX - 28), height: line)
        rebuildTips()
    }

    /// 거르기 칩 안의 개수 자리 ("0,000개"만큼은 늘 잡아 둔다: 개수가 바뀌어도 입력 칸이 밀리지 않게)
    private func countRect(_ chip: NSRect) -> NSRect {
        let attrs = TypeStyle.small.attrs(Pal.dim)
        let w = ceil(max((filterCount as NSString).size(withAttributes: attrs).width, ("0,000개" as NSString).size(withAttributes: attrs).width))
        let right = chip.maxX - 24 - 4
        return NSRect(x: right - w, y: chip.minY, width: w, height: chip.height)
    }

    override func resize(withOldSuperviewSize oldSize: NSSize) {
        super.resize(withOldSuperviewSize: oldSize)
        rebuildTips()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        needsLayout = true
    }

    // ── 그리기 ──

    override func draw(_ dirtyRect: NSRect) {
        fill.setFill()
        bounds.fill()
        let g = chipGeom
        let hc = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        // 칩은 오른쪽 자리(돋보기·거르기 칩) 앞까지만 그린다
        NSGraphicsContext.saveGraphicsState()
        NSRect(x: 1, y: 0, width: max(1, g.clipRight - 1), height: bounds.height).clip()
        let group = picked.count > 1
        let filled = { (k: Int) in k == self.current || self.hoverTab == k || (group && self.picked.contains(k)) }
        for i in items.indices where drag?.skip != i && !(drag?.fold.contains(i) ?? false) {
            let r = tabRect(i)
            guard r.width > 0 else { continue }  // 칸이 좁아 가려진 탭 (휠·⌃Tab으로 닿는다)
            let cur = i == current
            let pill = NSBezierPath(roundedRect: r, xRadius: r.height / 2, yRadius: r.height / 2)
            // 놓을 탭: 목록의 놓을 줄과 같은 선택 색
            let drop = drops.hot == i
            if drop {
                Pal.selFill.setFill()
                pill.fill()
            } else if cur {
                (paneActive ? Pal.accentSoft : Pal.selInactive).setFill()
                pill.fill()
                // 대비 높이기에서는 바탕색만으로 구분이 어려우니 테두리를 더한다
                if hc {
                    let ring = NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: r.height / 2, yRadius: r.height / 2)
                    ring.lineWidth = 1
                    (paneActive ? Pal.focus : Pal.sepStrong).setStroke()
                    ring.stroke()
                }
            } else if group && picked.contains(i) {
                // 함께 고른 탭 (#159): 지금 탭보다 옅은 강조 색 바탕에 보통 글자 (올려도 그대로). Windows와 같다
                Pal.picked.setFill()
                pill.fill()
                if hc {
                    let ring = NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: r.height / 2, yRadius: r.height / 2)
                    ring.lineWidth = 1
                    Pal.sepStrong.setStroke()
                    ring.stroke()
                }
            } else if hoverTab == i {
                Pal.hover.setFill()
                pill.fill()
            }
            let showClose = canClose && (cur || hoverTab == i) && !drop
            let style = TypeStyle.body
            let color: NSColor = drop ? Pal.selText : cur && paneActive ? Pal.chipText : Pal.text
            let textRight = showClose ? closeRect(i).minX - Tok.spHair : r.maxX - Tok.spM
            let textRect = NSRect(x: r.minX + Tok.spM, y: r.midY - style.line / 2, width: max(0, textRight - r.minX - Tok.spM), height: style.line)
            (items[i].title as NSString).draw(with: textRect, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: style.attrs(color))
            if showClose {
                let c = closeRect(i)
                if hoverTab == i && hoverClose {
                    Pal.press.setFill()
                    NSBezierPath(ovalIn: c).fill()
                }
                drawIcon("close", in: c, size: 12, color: hoverClose && hoverTab == i ? Pal.text : Pal.dim)
            }
        }
        // 탭 사이 구분선: 바탕 없는 탭끼리 붙은 곳에만 짧은 세로선 (Windows #166과 같다)
        if drag == nil {
            let line = Pal.dim.withAlphaComponent(Pal.dim.alphaComponent * Tok.tabSepAlpha)
            line.setFill()
            for i in items.indices.dropLast() {
                let a = tabRect(i), b = tabRect(i + 1)
                guard a.width > 0, b.width > 0, !filled(i), !filled(i + 1), drops.hot != i, drops.hot != i + 1 else { continue }
                let x = ((a.maxX + b.minX) / 2).rounded()
                NSRect(x: x - 0.5, y: a.midY - Tok.tabSepH / 2, width: 1, height: Tok.tabSepH).fill()
            }
        }
        // 가려진 탭이 있는 쪽의 ‹ ›: 새 탭(+)과 같은 모양 (Windows와 같다). 손쉬운 사용에는 내놓지 않는다: 가려진 탭도 하나씩 이미 나와 있다
        for (side, icon) in ["chevron-left", "chevron-right"].enumerated() where moreRect(side).width > 0 {
            let r = moreRect(side)
            if hoverMore == side {
                Pal.hover.setFill()
                NSBezierPath(roundedRect: r, xRadius: r.width / 2, yRadius: r.width / 2).fill()
            }
            drawIcon(icon, in: r, size: 12, color: hoverMore == side ? Pal.text : Pal.dim)
        }
        // 새 탭(+): 평소엔 흐리게, 올리면 옅은 바탕
        if hoverAdd {
            Pal.hover.setFill()
            NSBezierPath(roundedRect: addRect, xRadius: addRect.height / 2, yRadius: addRect.height / 2).fill()
        }
        drawIcon("add", in: addRect, size: 16, color: hoverAdd ? Pal.text : Pal.dim)
        NSGraphicsContext.restoreGraphicsState()

        // 거르기 칩: 옅은 강조 색 바탕에 거르기 그림, 입력 칸, 개수, 풀기
        if filtering, g.filter.width > 0 {
            let chip = g.filter
            Pal.accentSoft.setFill()
            NSBezierPath(roundedRect: chip, xRadius: chip.height / 2, yRadius: chip.height / 2).fill()
            if hc {
                let ring = NSBezierPath(roundedRect: chip.insetBy(dx: 0.5, dy: 0.5), xRadius: chip.height / 2, yRadius: chip.height / 2)
                ring.lineWidth = 1
                Pal.sepStrong.setStroke()
                ring.stroke()
            }
            drawIcon("filter", in: NSRect(x: chip.minX + Tok.spS, y: chip.minY, width: Tok.icon, height: chip.height), size: 16, color: Pal.chipText)
            let count = countRect(chip)
            let style = TypeStyle.small
            let attrs = style.attrs(Pal.dim)
            let w = ceil((filterCount as NSString).size(withAttributes: attrs).width)
            (filterCount as NSString).draw(with: NSRect(x: count.maxX - w - 1, y: count.midY - style.line / 2, width: w + 1, height: style.line),
                                           options: [.usesLineFragmentOrigin], attributes: attrs)
        }
    }

    /// 사카두 아이콘을 r 가운데에 (판의 왼쪽 위를 점 경계에 맞춘다)
    private func drawIcon(_ name: String, in r: NSRect, size: CGFloat, color: NSColor) {
        guard let img = Icons.image(name, size: size, color: color) else { return }
        img.draw(in: NSRect(x: (r.midX - size / 2).rounded(), y: (r.midY - size / 2).rounded(), width: size, height: size),
                 from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }

    // ── 마우스 ──

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    private func tabAt(_ p: NSPoint) -> Int? {
        guard p.x < chipGeom.clipRight else { return nil }
        return items.indices.first { tabRect($0).width > 0 && tabRect($0).contains(p) }
    }

    override func mouseMoved(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        let t = tabAt(p)
        let c = canClose && (t.map { closeRect($0).contains(p) } ?? false)
        let a = addRect.contains(p) && p.x < chipGeom.clipRight
        let m = moreAt(p)
        if t != hoverTab || c != hoverClose || a != hoverAdd || m != hoverMore {
            hoverMore = m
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
        hoverMore = nil
        needsDisplay = true
    }

    override func mouseDown(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        if addRect.contains(p) && p.x < chipGeom.clipRight {
            onAdd?()
        } else if let side = moreAt(p) {
            // 그쪽에 가려진 탭 가운데 가장 가까운 탭으로
            if let h = hidden(side) { onSelect?(h.nearest) }
        } else if let t = tabAt(p) {
            let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
            if canClose, closeRect(t).contains(p), current == t || hoverTab == t {
                onClose?(t)
            } else if mods.contains(.command) || mods.contains(.shift) {
                // 여러 개 고르기 (#159): 지금 탭은 그대로
                onPick?(t, mods.contains(.command), mods.contains(.shift))
            } else {
                // 함께 고른 탭을 누르면 바로 풀지 않는다: 함께 끌 수 있게 두고, 끌지 않고 떼면 그 탭 하나로 (Windows와 같다)
                let group = picked.count > 1 && picked.contains(t)
                if !group { onSelect?(t) }
                pressed = (t, event.locationInWindow, group)
            }
        } else if event.clickCount == 2 {
            onAdd?()  // 빈 곳을 두 번 누르면 새 탭
        }
    }

    /// 누른 탭과 누른 자리 (창 좌표). 이만큼 움직여야 끌기로 본다 (Windows와 같은 거리)
    private var pressed: (tab: Int, at: NSPoint, group: Bool)?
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
        if dragging {
            onDrag?(.ended, event.locationInWindow)
        } else if let pr = pressed, pr.group, items.indices.contains(pr.tab) {
            // 함께 고른 탭을 끌지 않고 뗐다: 그 탭 하나로 (#159)
            onSelect?(pr.tab)
        }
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

    /// 탭의 우클릭 메뉴 (칸이 만든다). 누른 탭으로 바꾸지는 않는다 (Windows·브라우저와 같다)
    var menuFor: ((Int) -> NSMenu?)?

    override func menu(for event: NSEvent) -> NSMenu? {
        guard let t = tabAt(convert(event.locationInWindow, from: nil)) else { return nil }
        return menuFor?(t)
    }

    /// 확인용: i번째 탭을 그 수식키로 누르고 끌지 않고 뗀 것처럼 (×를 피해 칩의 왼쪽을 누른다)
    func debugClick(_ i: Int, mods: NSEvent.ModifierFlags = []) {
        guard items.indices.contains(i) else { return }
        debugClick(in: slotRect(i), mods: mods)
    }

    /// 확인용: 가려진 탭 표시를 누른다 (0: 앞쪽, 1: 뒤쪽)
    func debugClickMore(_ side: Int) { debugClick(in: moreRect(side)) }

    private func debugClick(in r: NSRect, mods: NSEvent.ModifierFlags = []) {
        guard let win = window, r.width > 0 else { return }
        let at = convert(NSPoint(x: r.minX + min(12, r.width / 3), y: r.midY), to: nil)
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            guard let e = NSEvent.mouseEvent(with: type, location: at, modifierFlags: mods, timestamp: 0, windowNumber: win.windowNumber,
                                             context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { continue }
            if type == .leftMouseDown { mouseDown(with: e) } else { mouseUp(with: e) }
        }
    }

    /// 확인용: 그 탭에 ×가 보이는지
    func debugShowsClose(_ i: Int) -> Bool { canClose && (i == current || hoverTab == i) }
}
