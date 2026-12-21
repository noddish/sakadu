import AppKit

/// 탭을 끄는 동안의 값
struct TabDragState {
    /// 끌어 온 칸과 그 칸에서의 탭 번호
    var from: Int
    var tab: Int
    /// 함께 끄는 탭 번호 (작은 것부터, tab 포함). 함께 고른 탭을 잡았으면 고른 탭 모두, 아니면 tab 하나 (#159)
    var group: [Int]
    /// 탭의 왼쪽 위에서 누른 자리까지 (카드가 잡힌 곳)
    var grab: NSSize
    /// 놓을 칸과 자리 (그 칸의 지금 탭 차례: 그 탭 앞에 넣는다). 놓을 곳이 아니면 nil
    var to: (pane: Int, at: Int)?
    /// 사이드바 위: 놓으면 끄는 탭들의 폴더를 고정하거나 즐겨찾기에 넣는다 (Windows #181. 탭은 그대로)
    var side: SidebarViewController.TabDrop?
}

/// 떠서 마우스를 따라오는 탭 칩 (끄는 동안만 보인다. Windows paint_tab_card와 같다: 칸 바탕의 알약에 테두리와 그림자)
final class TabCardView: NSView {
    var title = "" { didSet { needsDisplay = true } }
    /// 함께 끄는 탭 수 (#159): 2 이상이면 오른쪽 위 귀퉁이에 강조 색 배지
    var count = 1 {
        didSet {
            badge.text = count > 1 ? "\(count)" : ""
            badge.isHidden = count <= 1
            needsLayout = true
        }
    }
    private let badge = TabCountBadge()

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        isHidden = true
        wantsLayer = true
        let s = NSShadow()
        s.shadowColor = NSColor.black.withAlphaComponent(min(Tok.shadowM.strength * 1.5, 0.4))
        s.shadowBlurRadius = Tok.shadowM.depth / 2
        s.shadowOffset = NSSize(width: 0, height: -Tok.shadowM.depth / 4)
        shadow = s
        // 배지는 칩 밖으로 조금 나온다 (Windows와 같다: 위로 8, 오른쪽으로 4)
        clipsToBounds = false
        badge.isHidden = true
        addSubview(badge)
    }

    override func layout() {
        super.layout()
        let w = badge.width
        badge.frame = NSRect(x: bounds.maxX - w + Tok.spXS, y: -Tok.spXS * 2, width: w, height: TabCountBadge.height)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func draw(_ dirtyRect: NSRect) {
        let rad = bounds.height / 2
        Pal.pane.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: rad, yRadius: rad).fill()
        let ring = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: rad - 0.5, yRadius: rad - 0.5)
        (NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? Pal.focus : Pal.sep).setStroke()
        ring.lineWidth = 1
        ring.stroke()
        let style = TypeStyle.body
        let text = NSRect(x: Tok.spM, y: bounds.midY - style.line / 2, width: max(0, bounds.width - Tok.spM * 2), height: style.line)
        (title as NSString).draw(with: text, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: style.attrs(Pal.text))
    }

    // 카드는 보이기만 한다: 마우스는 아래의 탭 줄이 계속 받는다
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    /// 확인용
    var debugBadge: String? { badge.isHidden ? nil : badge.text }
}

/// 함께 끄는 탭 수 배지 (#159, docs/design-rules.md: 높이 18 accent 알약, 작은 글자는 accent 위 글자 색)
final class TabCountBadge: NSView {
    static let height: CGFloat = 18
    var text = "" { didSet { needsDisplay = true } }
    override var isFlipped: Bool { true }

    /// 숫자 폭 + 양쪽 8 (높이보다 좁지 않게)
    var width: CGFloat {
        let tw = ceil((text as NSString).size(withAttributes: TypeStyle.small.attrs(Pal.text)).width)
        return max(Self.height, tw + Tok.spS * 2)
    }

    override func draw(_ dirtyRect: NSRect) {
        Pal.accent.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: bounds.height / 2, yRadius: bounds.height / 2).fill()
        let style = TypeStyle.small
        let attrs = style.attrs(Pal.inkOn(Pal.accent))
        let tw = (text as NSString).size(withAttributes: attrs).width
        (text as NSString).draw(at: NSPoint(x: bounds.midX - tw / 2, y: bounds.midY - style.line / 2), withAttributes: attrs)
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// 탭 끌기. 규칙은 Windows와 같다 (`src/app/strip_drag.rs`, `tabs.rs`의 `move_tab`):
/// 끄는 탭은 떠서 마우스를 따라오고, 다른 탭은 놓일 빈자리를 만들며 비켜난다. 놓으면 보이던 빈자리 그대로 옮긴다.
extension PanesController {
    func dragTab(_ pane: PaneViewController, _ phase: TabDragPhase, at point: NSPoint) {
        switch phase {
        case .began(let t):
            guard tabDrag == nil, let p = panes.firstIndex(where: { $0 === pane }), pane.tabs.indices.contains(t) else { return }
            let strip = pane.tabStrip
            let r = strip.convert(strip.slotRect(t), to: view)
            let at = view.convert(point, from: nil)
            // 함께 고른 탭을 잡았으면 고른 탭을 모두 함께 끈다 (#159)
            let picked = pane.pickedTabs
            let group = picked.count > 1 && picked.contains(t) ? picked : [t]
            tabDrag = TabDragState(from: p, tab: t, group: group, grab: NSSize(width: at.x - r.minX, height: at.y - r.minY), to: nil)
            tabCard.title = pane.tabs[t].title
            tabCard.count = group.count
            tabCard.frame = r
            view.addSubview(tabCard)  // 모든 칸과 미리 보기 카드 위에
            tabCard.isHidden = false
            // 끄는 동안 Esc를 누르면 그만둔다 (키보드는 목록에 있어 따로 받는다. 다른 키는 그대로 보낸다)
            if tabDragKeys == nil {
                tabDragKeys = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                    guard event.keyCode == 53, self?.tabDrag != nil else { return event }
                    self?.cancelTabDrag()
                    return nil
                }
            }
            followTab(point)
        case .moved:
            followTab(point)
        case .ended:
            followTab(point)
            dropTab()
        }
    }

    /// 카드를 마우스에 맞추고, 놓을 곳을 정해 탭 줄들이 빈자리를 보이게 한다
    private func followTab(_ point: NSPoint) {
        guard var d = tabDrag else { return }
        let at = view.convert(point, from: nil)
        var card = tabCard.frame
        card.origin = NSPoint(x: at.x - d.grab.width, y: at.y - d.grab.height)
        // 창 밖으로 나가지 않게
        card.origin.x = min(max(card.minX, 0), max(0, view.bounds.width - card.width))
        card.origin.y = min(max(card.minY, 0), max(0, view.bounds.height - card.height))
        tabCard.frame = card

        d.to = nil
        // 사이드바 위 (Windows #181): 끄는 탭 가운데 폴더 탭이 있을 때만. 탭 줄은 탭이 빠진 채로 둔다
        d.side = sidePinDirs(d).isEmpty ? nil : sideTabDrop?(point)
        showSideTabDrop?(d.side)
        if d.side != nil {
            for (q, pane) in panes.enumerated() {
                if q == d.from { pane.tabStrip.showDrag(skip: d.tab, fold: Set(d.group), drop: nil) } else { pane.tabStrip.clearDrag() }
            }
            tabDrag = d
            return
        }
        for (q, pane) in panes.prefix(layout.count).enumerated() {
            let strip = pane.tabStrip
            let skip = q == d.from ? d.tab : nil
            // 끌어 온 칸에서는 함께 끄는 탭이 접힌다 (#159)
            let fold: Set<Int> = q == d.from ? Set(d.group) : []
            guard pane.view.convert(pane.view.bounds, to: view).contains(at) else {
                // 마우스가 이 칸 밖: 끌어 온 칸은 탭이 빠진 채 당겨지고, 다른 칸은 그대로
                if q == d.from { strip.showDrag(skip: skip, fold: fold, drop: nil) } else { strip.clearDrag() }
                continue
            }
            if strip.convert(strip.bounds, to: view).contains(at) {
                // 탭 줄 위: 카드가 있는 자리에
                let center = strip.convert(NSPoint(x: card.midX, y: card.midY), from: view).x
                d.to = (q, strip.showDrag(skip: skip, fold: fold, drop: (center, card.width)))
            } else if q == d.from {
                // 끌어 온 칸의 목록 위: 옮기지 않는다 (원래 자리를 비워 둔다. 함께 끄는 탭이 떨어져 있어도 모으지 않는다)
                strip.showDrag(skip: skip, fold: fold, drop: (strip.slotRect(d.tab).midX, card.width))
                d.to = d.group.count > 1 ? nil : (q, d.tab)
            } else {
                // 다른 칸의 목록 위: 그 칸의 맨 뒤로
                strip.showDrag(skip: nil, drop: (.infinity, card.width))
                d.to = (q, pane.tabs.count)
            }
        }
        tabDrag = d
    }

    /// 탭을 놓았다: 보이던 빈자리 그대로 옮기고, 옮긴 탭은 카드 자리에서 새 자리로 미끄러져 들어간다
    /// 끌기를 그만둔다 (Esc): 탭은 제자리로 돌아간다. 마우스 단추를 뗄 때까지의 움직임은 받지 않는다
    func cancelTabDrag() {
        guard tabDrag != nil else { return }
        tabDrag?.to = nil
        tabDrag?.side = nil  // 사이드바 위에서 그만둬도 고정하거나 즐겨찾기에 넣지 않는다
        dropTab()
    }

    private func dropTab() {
        if let keys = tabDragKeys {
            NSEvent.removeMonitor(keys)
            tabDragKeys = nil
        }
        guard let d = tabDrag else { return }
        tabDrag = nil
        tabCard.isHidden = true
        showSideTabDrop?(nil)
        if let side = d.side, panes.indices.contains(d.from) {
            // 사이드바에 놓았다: 탭은 제자리로 돌아가고 그 폴더들을 넣는다
            let strip = panes[d.from].tabStrip
            for (q, pane) in panes.enumerated() where q != d.from { pane.tabStrip.clearDrag() }
            strip.slideIn(d.tab, fromX: strip.convert(tabCard.frame.origin, from: view).x, keep: true)
            dropTabsOnSide?(side, sidePinDirs(d))
            return
        }
        let card = tabCard.frame
        guard panes.indices.contains(d.from) else { return panes.forEach { $0.tabStrip.clearDrag() } }
        let src = panes[d.from]
        let strip = src.tabStrip
        let x = strip.convert(card.origin, from: view).x
        let n = src.tabs.count
        // 제자리: 같은 칸에서 차례가 그대로인 곳 (함께 끄는 탭이 떨어져 있으면 모이는 것도 옮기기다, #159)
        let still = { (at: Int) in d.group.count > 1 ? TabPick.movedOrder(n: n, picked: d.group, at: at) == Array(0 ..< n) : at == d.tab || at == d.tab + 1 }
        guard let to = d.to, panes.indices.contains(to.pane), to.pane != d.from || !still(to.at) else {
            // 제자리에 놓았거나 놓을 곳이 아니다: 돌아간다
            for (q, pane) in panes.enumerated() where q != d.from { pane.tabStrip.clearDrag() }
            strip.slideIn(d.tab, fromX: x, keep: true)
            return
        }
        if to.pane == d.from {
            strip.slideIn(d.group.count > 1 ? src.movePicked(holding: d.tab, before: to.at) : src.moveTab(d.tab, before: to.at), fromX: x)
            return
        }
        if d.group.count > 1 {
            // 함께 고른 탭을 다른 칸으로: 모두 그 자리에, 지금 탭이던 것이 그 칸의 지금 탭 (#159)
            let dst = panes[to.pane]
            let held = src.tabs.indices.contains(d.tab) ? src.tabs[d.tab] : nil
            strip.clearDrag()
            guard moveTabs(from: d.from, d.group, to: to.pane, at: to.at) != nil, let i = dst.tabs.firstIndex(where: { $0 === held }) else {
                return panes.forEach { $0.tabStrip.clearDrag() }
            }
            dst.tabStrip.slideIn(i, fromX: dst.tabStrip.convert(card.origin, from: view).x)
            return
        }
        // 다른 칸으로: 그 칸의 그 자리에 넣고 그 칸을 지금 칸으로
        let dst = panes[to.pane]
        guard let tab = src.detachTab(d.tab) else { return panes.forEach { $0.tabStrip.clearDrag() } }
        strip.clearDrag()
        let at = min(to.at, dst.tabs.count)
        dst.attachTab(tab, at: at)
        setActive(to.pane)
        dst.tabStrip.slideIn(at, fromX: dst.tabStrip.convert(card.origin, from: view).x)
    }

    /// 사이드바에 놓으면 넣을 폴더: 함께 끄는 탭 가운데 폴더인 것 (시작 화면·압축 파일 안은 건너뛴다. Windows drag_pin_dirs와 같다)
    private func sidePinDirs(_ d: TabDragState) -> [String] {
        guard panes.indices.contains(d.from) else { return [] }
        let tabs = panes[d.from].tabs
        return d.group.compactMap { tabs.indices.contains($0) ? tabs[$0] : nil }
            .filter { !$0.isStart && Archive.of($0.path) == nil }
            .map(\.path)
    }

    /// 확인용: 든 탭을 그 자리에 놓는다
    func debugDropTab() { dropTab() }

    /// 확인용: 칸 p의 탭 t를 끌어 창 좌표 point(사이드바 위)에 놓은 것처럼. hold면 놓지 않고 든 채로 둔다
    func debugDragTab(pane p: Int, tab t: Int, toWindow point: NSPoint, hold: Bool = false) {
        let from = panes[p].tabStrip
        let slot = from.slotRect(t)
        dragTab(panes[p], .began(tab: t), at: from.convert(NSPoint(x: slot.midX, y: slot.midY), to: nil))
        dragTab(panes[p], .moved, at: point)
        if !hold { dragTab(panes[p], .ended, at: point) }
    }

    /// 확인용: 칸 p의 탭 t를 끌어, 칸 q의 탭 줄 위 x(그 탭 줄의 좌표)에 카드 가운데가 오게 놓은 것처럼. hold면 놓지 않고 든 채로 둔다.
    /// onList면 탭 줄이 아니라 그 칸의 목록 위에 놓는다
    func debugDragTab(pane p: Int, tab t: Int, to q: Int, x: CGFloat, onList: Bool = false, hold: Bool = false) {
        let from = panes[p].tabStrip
        let slot = from.slotRect(t)
        dragTab(panes[p], .began(tab: t), at: from.convert(NSPoint(x: slot.midX, y: slot.midY), to: nil))
        let strip = panes[q].tabStrip
        let end: NSPoint = onList
            ? panes[q].view.convert(NSPoint(x: panes[q].bodyRect.midX, y: panes[q].bodyRect.midY), to: nil)
            : strip.convert(NSPoint(x: x, y: strip.bounds.midY), to: nil)
        dragTab(panes[p], .moved, at: end)
        if !hold { dragTab(panes[p], .ended, at: end) }
    }
}
