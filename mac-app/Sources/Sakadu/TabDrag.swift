import AppKit

/// 탭을 끄는 동안의 값
struct TabDragState {
    /// 끌어 온 칸과 그 칸에서의 탭 번호
    var from: Int
    var tab: Int
    /// 탭의 왼쪽 위에서 누른 자리까지 (카드가 잡힌 곳)
    var grab: NSSize
    /// 놓을 칸과 자리 (그 칸의 지금 탭 차례: 그 탭 앞에 넣는다). 놓을 곳이 아니면 nil
    var to: (pane: Int, at: Int)?
}

/// 떠서 마우스를 따라오는 탭 칩 (끄는 동안만 보인다. Windows paint_tab_card와 같다: 칸 바탕의 알약에 테두리와 그림자)
final class TabCardView: NSView {
    var title = "" { didSet { needsDisplay = true } }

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
            tabDrag = TabDragState(from: p, tab: t, grab: NSSize(width: at.x - r.minX, height: at.y - r.minY), to: nil)
            tabCard.title = pane.tabs[t].title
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
        for (q, pane) in panes.prefix(layout.count).enumerated() {
            let strip = pane.tabStrip
            let skip = q == d.from ? d.tab : nil
            guard pane.view.convert(pane.view.bounds, to: view).contains(at) else {
                // 마우스가 이 칸 밖: 끌어 온 칸은 탭이 빠진 채 당겨지고, 다른 칸은 그대로
                if q == d.from { strip.showDrag(skip: skip, drop: nil) } else { strip.clearDrag() }
                continue
            }
            if strip.convert(strip.bounds, to: view).contains(at) {
                // 탭 줄 위: 카드가 있는 자리에
                let center = strip.convert(NSPoint(x: card.midX, y: card.midY), from: view).x
                d.to = (q, strip.showDrag(skip: skip, drop: (center, card.width)))
            } else if q == d.from {
                // 끌어 온 칸의 목록 위: 옮기지 않는다 (원래 자리를 비워 둔다)
                strip.showDrag(skip: skip, drop: (strip.slotRect(d.tab).midX, card.width))
                d.to = (q, d.tab)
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
        let card = tabCard.frame
        guard panes.indices.contains(d.from) else { return panes.forEach { $0.tabStrip.clearDrag() } }
        let src = panes[d.from]
        let strip = src.tabStrip
        let x = strip.convert(card.origin, from: view).x
        guard let to = d.to, panes.indices.contains(to.pane), to.pane != d.from || (to.at != d.tab && to.at != d.tab + 1) else {
            // 제자리에 놓았거나 놓을 곳이 아니다: 돌아간다
            for (q, pane) in panes.enumerated() where q != d.from { pane.tabStrip.clearDrag() }
            strip.slideIn(d.tab, fromX: x, keep: true)
            return
        }
        if to.pane == d.from {
            strip.slideIn(src.moveTab(d.tab, before: to.at), fromX: x)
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

    /// 확인용: 든 탭을 그 자리에 놓는다
    func debugDropTab() { dropTab() }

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
