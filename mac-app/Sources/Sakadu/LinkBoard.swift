import AppKit
import SwiftUI
import UniformTypeIdentifiers

// 설정 › 링크의 그림판 (Windows ui/link_board.rs, app/link_board.rs와 같은 판): 폴더 그림을 끌어 서로 잇는다.
// 위에는 '폴더'(열어 둔 탭, 고정한 곳, 즐겨찾기 …), 그 아래에 링크마다 이은 그림 하나.
// 폴더를 폴더에 놓으면 그 자리에서 링크가 생기고, 링크에 놓으면 그 링크에 더해진다.
// 끌지 않고 누르면 골라 두었다가 한꺼번에 잇는다 (키보드도 같다)

// MARK: - 자리

/// 폴더들을 이은 그림의 자리. 둘이면 가운데 사슬을 두고 나란히, 셋 이상이면 점 셋 단추에서 갈라져 나온 가지로 놓는다
nonisolated struct LinkPicture: Equatable {
    static let tile = CGSize(width: 74, height: 80)
    static let gap: CGFloat = 4
    static let hubSide: CGFloat = 30
    private static let side: CGFloat = 48  // 폴더 그림의 한 변
    private static let pairGap: CGFloat = 8  // 둘일 때 폴더 칸과 링크 단추 사이
    private static let drop: CGFloat = 12  // 셋 이상일 때 가로줄에서 폴더 칸까지
    private static let line: CGFloat = 2

    var tiles: [CGRect] = []
    var add = CGRect.zero
    var hub = CGRect.zero
    var wires: [CGRect] = []

    /// 폴더 칸에서 그림의 자리
    static func art(in tile: CGRect) -> CGRect { CGRect(x: tile.midX - side / 2, y: tile.minY + 4, width: side, height: side) }

    /// n칸을 폭 안에서 줄 바꿔 놓는다
    private static func flow(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ n: Int, row: CGFloat) -> [CGRect] {
        let cols = max(1, Int((width + gap) / (tile.width + gap)))
        return (0..<n).map { CGRect(x: x + CGFloat($0 % cols) * (tile.width + gap), y: y + CGFloat($0 / cols) * row, width: tile.width, height: tile.height) }
    }

    /// '폴더' 판: 폴더 n개와 맨 뒤의 더하기 칸
    static func tray(x: CGFloat, y: CGFloat, width: CGFloat, count n: Int) -> LinkPicture {
        var cells = flow(x, y, width, n + 1, row: tile.height + gap)
        let add = cells.removeLast()
        return LinkPicture(tiles: cells, add: add)
    }

    /// 폴더 n개를 이은 링크
    static func link(x: CGFloat, y: CGFloat, width: CGFloat, count n: Int) -> LinkPicture {
        if n <= 2 {
            let a = CGRect(x: x, y: y, width: tile.width, height: tile.height)
            let step = tile.width + 2 * pairGap + hubSide
            let b = a.offsetBy(dx: step, dy: 0)
            let third = b.offsetBy(dx: tile.width + gap, dy: 0)
            let mid = art(in: a).midY
            let hub = CGRect(x: a.maxX + pairGap, y: mid - hubSide / 2, width: hubSide, height: hubSide)
            let end = n == 2 ? b.midX : hub.midX
            return LinkPicture(tiles: Array([a, b].prefix(n)), add: n == 2 ? third : n == 1 ? b : a, hub: hub,
                               wires: n == 0 ? [] : [CGRect(x: a.midX, y: mid - line / 2, width: end - a.midX, height: line)])
        }
        let hub = CGRect(x: x, y: y, width: hubSide, height: hubSide)
        let left = hub.maxX + drop
        var cells = flow(left, hub.midY + drop, x + width - left, n + 1, row: drop + tile.height + gap)
        let add = cells.removeLast()
        // 줄마다 가로줄 하나와 폴더로 내려가는 짧은 선, 줄이 여럿이면 단추에서 내려가는 기둥
        var wires: [CGRect] = []
        for (i, c) in cells.enumerated() {
            let y = c.minY - drop
            if i + 1 == cells.count || cells[i + 1].minY > c.minY {
                wires.append(CGRect(x: hub.midX, y: y - line / 2, width: c.midX + line / 2 - hub.midX, height: line))
            }
            wires.append(CGRect(x: c.midX - line / 2, y: y, width: line, height: art(in: c).midY - y))
        }
        if let last = cells.last, last.minY - drop > hub.midY {
            wires.append(CGRect(x: hub.midX - line / 2, y: hub.midY, width: line, height: last.minY - drop + line / 2 - hub.midY))
        }
        return LinkPicture(tiles: cells, add: add, hub: hub, wires: wires)
    }

    var bottom: CGFloat { max(add.maxY, tiles.map(\.maxY).max() ?? 0) }
}

/// 그림판 전체의 자리 (폴더와 링크의 수, 폭만으로 정해진다)
nonisolated struct LinkBoardPlan: Equatable {
    struct Card: Equatable {
        var frame: CGRect
        /// 이름과 단추가 놓이는 줄, 어디에도 안 보이는 항목을 알리는 줄
        var head: CGRect
        var picture: LinkPicture
        var unseen: CGRect?
    }
    static let pad: CGFloat = 14
    static let row: CGFloat = 26

    var head: CGRect
    var tray: CGRect
    var folders: LinkPicture
    var cards: [Card] = []
    var height: CGFloat

    init(folders n: Int, links: [(members: Int, unseen: Bool)], width: CGFloat) {
        let pad = Self.pad, row = Self.row, inner = width - 2 * pad
        head = CGRect(x: 0, y: 0, width: width, height: row)
        folders = LinkPicture.tray(x: pad, y: row + 6 + 10, width: inner, count: n)
        tray = CGRect(x: 0, y: row + 6, width: width, height: folders.bottom + 10 - row - 6)
        var y = tray.maxY + 16
        for link in links {
            let head = CGRect(x: pad, y: y + 10, width: inner, height: row)
            let picture = LinkPicture.link(x: pad, y: head.maxY + 10, width: inner, count: link.members)
            let unseen = link.unseen ? CGRect(x: pad, y: picture.bottom + 8, width: inner, height: row) : nil
            let frame = CGRect(x: 0, y: y, width: width, height: (unseen?.maxY ?? picture.bottom) + 10 - y)
            cards.append(Card(frame: frame, head: head, picture: picture, unseen: unseen))
            y = frame.maxY + 16
        }
        height = y - 16
    }
}

// MARK: - 그리기

/// 그림판의 그림 조각
private enum LinkArt {
    static func folder(_ r: CGRect, fraction: CGFloat = 1) {
        NSWorkspace.shared.icon(for: .folder).draw(in: r, from: .zero, operation: .sourceOver, fraction: fraction, respectFlipped: true, hints: nil)
    }

    /// 가운데 링크 단추: 폴더가 둘이면 사슬, 셋 이상이면 점 셋
    static func hub(_ r: CGRect, folders: Int) {
        // 선이 단추 둘레에서 끊겨 보이게 바탕을 한 겹 두른다
        NSColor.windowBackgroundColor.setFill()
        NSBezierPath(ovalIn: r.insetBy(dx: -2, dy: -2)).fill()
        NSColor.controlAccentColor.setFill()
        NSBezierPath(ovalIn: r).fill()
        let side = (r.width * 0.56).rounded()
        Icons.image(FolderLink.icon(folders), size: side, color: .alternateSelectedControlTextColor)?
            .draw(in: CGRect(x: r.midX - side / 2, y: r.midY - side / 2, width: side, height: side), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }

    static var wire: NSColor {
        NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? .controlAccentColor : .controlAccentColor.withAlphaComponent(0.55)
    }

    static func target(_ r: CGRect, radius: CGFloat) {
        let path = NSBezierPath(roundedRect: r.insetBy(dx: 0.75, dy: 0.75), xRadius: radius, yRadius: radius)
        NSColor.controlAccentColor.withAlphaComponent(0.12).setFill()
        path.fill()
        path.lineWidth = 1.5
        NSColor.controlAccentColor.setStroke()
        path.stroke()
    }

    static func text(_ color: NSColor) -> [NSAttributedString.Key: Any] {
        let p = NSMutableParagraphStyle()
        p.alignment = .center
        p.lineBreakMode = .byTruncatingMiddle
        return [.font: NSFont.systemFont(ofSize: 11), .foregroundColor: color, .paragraphStyle: p]
    }
}

// MARK: - 폴더 칸

/// 그림판의 칸 하나가 무엇인가
enum LinkSpot: Hashable {
    /// 폴더 판의 폴더, 링크(id)에 이은 폴더
    case folder(String), member(link: String, dir: String)
    /// 폴더 판의 더하기, 링크(id)의 더하기
    case addFolder, addMember(link: String)

    var dir: String? {
        switch self {
        case .folder(let dir), .member(_, let dir): dir
        case .addFolder, .addMember: nil
        }
    }
}

/// 폴더 그림과 그 아래 이름 (또는 더하기). 누르면 그 칸의 일, 폴더는 끌어서 잇는다
private final class LinkTileView: NSView {
    let spot: LinkSpot
    private weak var board: LinkBoardView?
    private let title: String
    private var pressed: NSPoint?
    private var hover = false { didSet { if hover != oldValue { needsDisplay = true } } }
    /// 골라 두었다
    var on = false { didSet { if on != oldValue { needsDisplay = true } } }
    /// 끄는 동안 제자리에 남은 것
    var gone = false { didSet { if gone != oldValue { needsDisplay = true } } }

    init(_ spot: LinkSpot, board: LinkBoardView) {
        (self.spot, self.board) = (spot, board)
        title = spot.dir.map(Fmt.displayName) ?? ""
        super.init(frame: .zero)
        toolTip = spot.dir.map(Fmt.displayPath) ?? "폴더 더하기"
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { NSApp.isFullKeyboardAccessEnabled }
    override var focusRingMaskBounds: NSRect { bounds }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: 8, yRadius: 8).fill() }

    override func draw(_ dirtyRect: NSRect) {
        let art = LinkPicture.art(in: bounds)
        if on {
            LinkArt.target(bounds, radius: 8)
        } else if hover {
            NSColor.quaternaryLabelColor.setFill()
            NSBezierPath(roundedRect: bounds, xRadius: 8, yRadius: 8).fill()
        }
        guard spot.dir != nil else {
            LinkArt.folder(art, fraction: 0.35)
            Icons.image("add", size: 18, color: hover ? .labelColor : .secondaryLabelColor)?
                .draw(in: CGRect(x: art.midX - 9, y: art.midY - 7, width: 18, height: 18), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            return
        }
        LinkArt.folder(art, fraction: gone ? 0.3 : 1)
        (title as NSString).draw(in: CGRect(x: 3, y: art.maxY + 5, width: bounds.width - 6, height: 16), withAttributes: LinkArt.text(gone ? .tertiaryLabelColor : .labelColor))
    }

    override func mouseEntered(with event: NSEvent) { hover = true }
    override func mouseExited(with event: NSEvent) { hover = false }

    override func mouseDown(with event: NSEvent) {
        pressed = event.locationInWindow
        board?.endNaming()
    }

    override func mouseDragged(with event: NSEvent) {
        guard let from = pressed, let board, spot.dir != nil else { return }
        if !board.moving {
            let at = event.locationInWindow
            guard abs(at.x - from.x) > 4 || abs(at.y - from.y) > 4 else { return }
            hover = false
            board.begin(self, grab: convert(from, from: nil))
        }
        board.follow(event)
    }

    override func mouseUp(with event: NSEvent) {
        guard pressed != nil else { return }
        pressed = nil
        guard let board else { return }
        if board.moving {
            board.drop()
        } else if bounds.contains(convert(event.locationInWindow, from: nil)) {
            board.act(on: spot, from: self)
        }
    }

    /// 끌기를 그만두었다: 뗄 때 누른 것으로 치지 않는다
    func forgetPress() { pressed = nil }

    override func keyDown(with event: NSEvent) {
        guard [36, 49, 76].contains(event.keyCode) else { return super.keyDown(with: event) }
        board?.act(on: spot, from: self)
    }

    override func menu(for event: NSEvent) -> NSMenu? { board?.menu(for: spot) }

    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .button }
    override func accessibilityLabel() -> String? { spot.dir == nil ? "폴더 더하기" : title }
    override func isAccessibilitySelected() -> Bool { on }
    override func accessibilityPerformPress() -> Bool {
        board?.act(on: spot, from: self)
        return board != nil
    }
}

// MARK: - 링크 이름

/// 링크 이름: 누르면 그 자리에서 고친다. Return이나 다른 곳을 누르면 그 이름으로, Esc면 그대로
private final class LinkTitleView: NSView, NSTextFieldDelegate {
    private let field = NSTextField(string: "")
    private var hover = false { didSet { if hover != oldValue { needsDisplay = true } } }
    private var dropped = false
    private(set) var editing = false
    var name = "" { didSet { if !editing { field.stringValue = name } } }
    var onCommit: (String) -> Void = { _ in }
    /// 고치기 시작하거나 끝나 폭이 바뀌었다
    var onResize: () -> Void = {}

    init() {
        super.init(frame: .zero)
        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.isEditable = false
        field.isSelectable = false
        field.font = .systemFont(ofSize: 13, weight: .semibold)
        field.lineBreakMode = .byTruncatingTail
        field.cell?.usesSingleLineMode = true
        field.cell?.isScrollable = true
        field.delegate = self
        field.setAccessibilityLabel("링크 이름")
        addSubview(field)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { !editing && NSApp.isFullKeyboardAccessEnabled }
    override var focusRingMaskBounds: NSRect { bounds }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: 6, yRadius: 6).fill() }

    /// 이름이 다 보이는 폭 (고치는 동안에는 넉넉히)
    func width(most: CGFloat) -> CGFloat {
        editing ? min(most, 240) : min(most, ceil((name as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: 13, weight: .semibold)]).width) + 20)
    }

    override func layout() {
        super.layout()
        let h = field.fittingSize.height
        field.frame = CGRect(x: 6, y: ((bounds.height - h) / 2).rounded(), width: bounds.width - 12, height: h)
    }

    override func draw(_ dirtyRect: NSRect) {
        guard editing || hover else { return }
        let path = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.75, dy: 0.75), xRadius: 6, yRadius: 6)
        (editing ? NSColor.textBackgroundColor : .quaternaryLabelColor).setFill()
        path.fill()
        guard editing else { return }
        path.lineWidth = 1.5
        NSColor.controlAccentColor.setStroke()
        path.stroke()
    }

    override func mouseEntered(with event: NSEvent) { hover = true }
    override func mouseExited(with event: NSEvent) { hover = false }
    /// 고치기 전에는 이름을 눌러도 이 칸이 받는다
    override func hitTest(_ point: NSPoint) -> NSView? { editing ? super.hitTest(point) : (frame.contains(point) ? self : nil) }
    override func mouseDown(with event: NSEvent) { begin() }
    override func keyDown(with event: NSEvent) {
        guard [36, 49, 76].contains(event.keyCode) else { return super.keyDown(with: event) }
        begin()
    }

    override func isAccessibilityElement() -> Bool { !editing }
    override func accessibilityRole() -> NSAccessibility.Role? { .button }
    override func accessibilityLabel() -> String? { name }
    override func accessibilityPerformPress() -> Bool {
        begin()
        return editing
    }

    func begin() {
        guard !editing, let window else { return }
        (editing, dropped) = (true, false)
        field.isEditable = true
        field.isSelectable = true
        onResize()
        needsDisplay = true
        window.makeFirstResponder(field)
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard selector == #selector(NSResponder.cancelOperation(_:)) else { return false }
        dropped = true
        window?.makeFirstResponder(nil)
        return true
    }

    func controlTextDidEndEditing(_ obj: Notification) {
        guard editing else { return }
        let typed = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        editing = false
        field.isEditable = false
        field.isSelectable = false
        let old = name
        field.stringValue = old
        onResize()
        needsDisplay = true
        guard !dropped, !typed.isEmpty, typed != old else { return }
        // 바뀐 이름을 바로 보인다 (못 바꾸면 다시 읽을 때 돌아온다)
        name = typed
        onCommit(typed)
    }

    /// 확인용: 적고 끝낸다
    func debugType(_ text: String) {
        if let editor = field.currentEditor() { editor.string = text } else { field.stringValue = text }
        window?.makeFirstResponder(nil)
    }
}

/// 누르면 act를 하는 단추
private final class LinkButton: NSButton {
    var act: () -> Void = {}

    static func make(_ title: String = "") -> LinkButton {
        let b = LinkButton(frame: .zero)
        b.title = title
        b.bezelStyle = .rounded
        b.target = b
        b.action = #selector(fire)
        return b
    }

    @objc private func fire() { act() }

    /// 오른쪽 끝을 right에 맞춰 줄 row 가운데에 놓는다. 왼쪽 끝을 돌려준다
    func place(right: CGFloat, in row: CGRect) -> CGFloat {
        let size = fittingSize
        frame = CGRect(x: right - size.width, y: (row.midY - size.height / 2).rounded(), width: size.width, height: size.height)
        return frame.minX
    }
}

// MARK: - 판

/// 끌고 있는 폴더
private struct LinkMove {
    /// 놓으면 일이 있는 자리
    struct Landing {
        let spot: LinkSpot
        let frame: CGRect
        let fit: BoardDrop
        /// 이으면 폴더가 몇인가
        let folders: Int
    }
    let tile: LinkTileView
    let dir: String
    let grab: NSPoint
    var at: NSPoint
    var landing: Landing?
}

/// 모든 것 위에 떠서 끄는 그림을 보인다: 놓을 자리, 제자리에서 이어진 선, 마우스를 따라오는 폴더와 생길 링크의 모양
private final class LinkDragView: NSView {
    var move: LinkMove? { didSet { needsDisplay = true } }

    override var isFlipped: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func draw(_ dirtyRect: NSRect) {
        guard let m = move else { return }
        let home = LinkPicture.art(in: m.tile.frame)
        let art = LinkPicture.art(in: CGRect(origin: CGPoint(x: m.at.x - m.grab.x, y: m.at.y - m.grab.y), size: LinkPicture.tile))
        let line = NSBezierPath()
        line.move(to: CGPoint(x: home.midX, y: home.midY))
        line.line(to: CGPoint(x: art.midX, y: art.midY))
        line.lineWidth = 2
        LinkArt.wire.setStroke()
        line.stroke()
        if let to = m.landing, to.fit == .make || to.fit == .join {
            LinkArt.target(to.frame, radius: to.fit == .make ? 8 : 10)
            LinkArt.folder(art)
            LinkArt.hub(CGRect(x: art.maxX - 16, y: art.minY - 4, width: 24, height: 24), folders: to.folders)
            return
        }
        LinkArt.folder(art)
        // 놓을 자리 위에서는 이름표를 거둔다: 받는 폴더의 이름을 가리지 않게
        let name = Fmt.displayName(m.dir) as NSString, look = LinkArt.text(.labelColor)
        let w = min(ceil(name.size(withAttributes: look).width) + 16, 200)
        let tag = CGRect(x: art.midX - w / 2, y: art.maxY, width: w, height: 20)
        NSColor.windowBackgroundColor.setFill()
        NSColor.separatorColor.setStroke()
        let path = NSBezierPath(roundedRect: tag, xRadius: 6, yRadius: 6)
        path.fill()
        path.stroke()
        name.draw(in: tag.insetBy(dx: 6, dy: 3), withAttributes: look)
    }
}

/// 그림판. 폴더 칸·이름·단추는 저마다 뷰이고, 카드와 이은 선은 이 뷰가 그린다
final class LinkBoardView: NSView {
    /// 링크 카드 하나의 뷰들
    private struct Parts {
        let title = LinkTitleView(), open = LinkButton.make(), end = LinkButton.make("끊기…"), unseen = LinkButton.make("열기")
        let gone = NSTextField(labelWithString: "찾을 수 없어요"), lost = NSTextField(labelWithString: "")
        var all: [NSView] { [title, gone, open, end, lost, unseen] }
    }

    private let model: SettingsModel
    private var plan: LinkBoardPlan
    private let head = NSTextField(labelWithString: "폴더")
    private let make = LinkButton.make()
    private var tiles: [LinkSpot: LinkTileView] = [:]
    private var parts: [String: Parts] = [:]
    private let over = LinkDragView()
    /// 끄는 동안 Esc를 받는 감시 (끝나면 뗀다)
    private var keys: Any?

    init(model: SettingsModel) {
        self.model = model
        plan = model.linkPlan(width: 0)
        super.init(frame: .zero)
        head.font = .systemFont(ofSize: 13, weight: .semibold)
        make.act = { Task { await model.linkFolders([], marked: true) } }
        [head, make, over].forEach(addSubview)
        over.autoresizingMask = [.width, .height]
        setAccessibilityElement(false)
    }

    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        show()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        nameNew()
    }

    /// 모델의 지금 폴더와 링크로 다시 놓는다. 끄는 동안에는 자리를 바꾸지 않고, 놓은 뒤에 한다
    func show() {
        guard !moving else { return }
        plan = model.linkPlan(width: bounds.width)
        head.frame = CGRect(x: 2, y: plan.head.midY - 8, width: 120, height: 17)
        let picked = model.linkMarks.count
        make.isHidden = picked < 2
        make.title = "\(picked)개 연결하기"
        _ = make.place(right: plan.head.maxX, in: plan.head)

        var live: Set<LinkSpot> = []
        func tile(_ spot: LinkSpot, _ frame: CGRect, on: Bool = false) {
            let v: LinkTileView
            if let old = tiles[spot] { v = old } else {
                v = LinkTileView(spot, board: self)
                tiles[spot] = v
                addSubview(v, positioned: .below, relativeTo: over)
            }
            v.frame = frame
            v.on = on
            live.insert(spot)
        }
        for (dir, frame) in zip(model.linkTray, plan.folders.tiles) { tile(.folder(dir), frame, on: model.linkMarks.contains(dir)) }
        tile(.addFolder, plan.folders.add)
        for (link, card) in zip(model.links, plan.cards) {
            for (dir, frame) in zip(link.members, card.picture.tiles) { tile(.member(link: link.id, dir: dir), frame) }
            tile(.addMember(link: link.id), card.picture.add)
            place(link, card)
        }
        for (spot, v) in tiles where !live.contains(spot) {
            v.removeFromSuperview()
            tiles[spot] = nil
        }
        let ids = Set(model.links.map(\.id))
        for (id, p) in parts where !ids.contains(id) {
            p.all.forEach { $0.removeFromSuperview() }
            parts[id] = nil
        }
        needsDisplay = true
        nameNew()
    }

    /// 링크 하나의 이름과 단추
    private func place(_ link: FolderLink, _ card: LinkBoardPlan.Card) {
        let p: Parts
        if let old = parts[link.id] { p = old } else {
            p = Parts()
            parts[link.id] = p
            for v in p.all { addSubview(v, positioned: .below, relativeTo: over) }
            for label in [p.gone, p.lost] {
                label.font = .systemFont(ofSize: 11)
                label.textColor = .secondaryLabelColor
            }
        }
        let model = model
        p.title.name = link.name
        p.title.toolTip = Fmt.displayPath(link.path)
        p.title.onCommit = { name in Task { await model.renameLink(link, to: name) } }
        p.title.onResize = { [weak self] in self?.show() }
        p.end.act = { model.promptUnlink(link) }
        p.open.title = link.available ? "열기" : "다시 고르기…"
        p.open.act = { if link.available { model.openLink(link) } else { model.promptRelocate(link) } }
        let left = p.open.place(right: p.end.place(right: card.head.maxX, in: card.head) - 8, in: card.head)
        // 이름 글자가 그림의 왼쪽 끝과 나란하게
        let x = card.head.minX - 8
        p.title.frame = CGRect(x: x, y: card.head.minY, width: p.title.width(most: max(40, left - 8 - x)), height: card.head.height)
        p.gone.isHidden = link.available || p.title.editing
        p.gone.frame = CGRect(x: p.title.frame.maxX + 6, y: card.head.midY - 7, width: max(0, left - p.title.frame.maxX - 12), height: 15)
        for v in [p.lost, p.unseen] as [NSView] { v.isHidden = card.unseen == nil }
        guard let row = card.unseen else { return }
        p.lost.stringValue = "어디에도 안 보이는 항목 \(link.unseen)개"
        p.lost.frame = CGRect(x: row.minX, y: row.midY - 7, width: row.width - 90, height: 15)
        p.unseen.act = { model.openUnseen(link) }
        _ = p.unseen.place(right: row.maxX, in: row)
    }

    override func draw(_ dirtyRect: NSRect) {
        for r in [plan.tray] + plan.cards.map(\.frame) {
            let path = NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: 10, yRadius: 10)
            NSColor.quinaryLabel.setFill()
            path.fill()
            NSColor.separatorColor.setStroke()
            path.stroke()
        }
        for (link, card) in zip(model.links, plan.cards) {
            LinkArt.wire.setFill()
            card.picture.wires.forEach { $0.fill(using: .sourceOver) }
            LinkArt.hub(card.picture.hub, folders: link.members.count)
        }
    }

    // ── 누르기 ──

    /// 끌지 않고 눌렀다: 판의 폴더는 골라 두거나 풀고, 이은 폴더는 메뉴, 더하기는 폴더 고르기
    fileprivate func act(on spot: LinkSpot, from tile: NSView) {
        switch spot {
        case .folder(let dir): Task { [model] in await model.pickLinkFolder(dir) }
        case .member: menu(for: spot)?.popUp(positioning: nil, at: NSPoint(x: 0, y: tile.bounds.maxY + 4), in: tile)
        case .addFolder: model.promptAddMarks()
        case .addMember(let id): if let link = model.links.first(where: { $0.id == id }) { model.promptAddFolder(link) }
        }
    }

    /// 이은 폴더의 메뉴
    fileprivate func menu(for spot: LinkSpot) -> NSMenu? {
        guard case .member(let id, let dir) = spot, let link = model.links.first(where: { $0.id == id }) else { return nil }
        let menu = NSMenu(), model = model
        func add(_ title: String, _ run: @escaping () -> Void) {
            let item = NSMenuItem(title: title, action: #selector(menuPicked(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = Act(run: run)
            menu.addItem(item)
        }
        add("새 탭에서 열기") { model.openLinkFolder(dir) }
        add("이 링크에서 빼기") { Task { await model.removeLinkMember(link, dir) } }
        return menu
    }

    /// 메뉴 줄을 고르면 할 일
    private struct Act { let run: () -> Void }

    @objc private func menuPicked(_ sender: NSMenuItem) { (sender.representedObject as? Act)?.run() }

    // ── 끌기 ──

    var moving: Bool { over.move != nil }

    fileprivate func begin(_ tile: LinkTileView, grab: NSPoint) {
        guard let dir = tile.spot.dir else { return }
        model.linkNote = nil
        tile.gone = true
        over.frame = bounds
        over.move = LinkMove(tile: tile, dir: dir, grab: grab, at: grab)
        keys = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard event.keyCode == 53, let self, moving else { return event }
            finish()
            return nil
        }
    }

    fileprivate func follow(_ event: NSEvent) {
        guard var m = over.move else { return }
        // 창 끝으로 가져가면 그쪽을 더 보여 준다
        if !debugStill { autoscroll(with: event) }
        m.at = convert(event.locationInWindow, from: nil)
        m.landing = landing(m)
        over.move = m
    }

    /// 지금 자리에 놓으면 되는 일. 놓을 곳이 아니면 nil. 자리가 바뀔 때만 링크 기록에 묻는다
    private func landing(_ m: LinkMove) -> LinkMove.Landing? {
        func at(_ spot: LinkSpot, _ frame: CGRect, folders: Int, _ fit: () -> BoardDrop) -> LinkMove.Landing {
            if let l = m.landing, l.spot == spot { return l }
            return .init(spot: spot, frame: frame, fit: fit(), folders: folders)
        }
        for (dir, frame) in zip(model.linkTray, plan.folders.tiles) where frame.contains(m.at) {
            return at(.folder(dir), frame, folders: 2) { FolderLink.boardDrop(m.dir, onFolder: dir) }
        }
        for (link, card) in zip(model.links, plan.cards) where card.frame.contains(m.at) {
            // 제 링크 안에서 놓으면 아무 일도 없다
            if case .member(link.id, _) = m.tile.spot { return nil }
            return at(.addMember(link: link.id), card.frame, folders: link.members.count + 1) { FolderLink.boardDrop(m.dir, onLink: link.id) }
        }
        return nil
    }

    fileprivate func drop() {
        guard let m = over.move else { return }
        finish()
        guard let to = m.landing else { return }
        let model = model
        switch (to.fit, to.spot) {
        case (.make, .folder(let dir)): Task { await model.linkFolders([dir, m.dir]) }
        case (.join, .addMember(let id)):
            guard let link = model.links.first(where: { $0.id == id }) else { return }
            Task { await model.addLinkFolders(link, [m.dir]) }
        case (.told(let note, let failed), _): model.linkNote = (note, failed)
        default: break
        }
    }

    /// 끌기를 끝낸다 (Esc면 아무 일도 하지 않은 채로)
    private func finish() {
        if let keys { NSEvent.removeMonitor(keys) }
        keys = nil
        over.move?.tile.gone = false
        over.move?.tile.forgetPress()
        over.move = nil
        show()
    }

    // ── 이름 ──

    /// 이름을 고치던 것이 있으면 끝낸다 (적힌 이름으로)
    fileprivate func endNaming() {
        if parts.values.contains(where: \.title.editing) { window?.makeFirstResponder(nil) }
    }

    /// 방금 만든 링크의 이름을 바로 고치게 한다. 카드가 다 놓인 뒤에 (창 안에서 자리가 정해지고 나서)
    private func nameNew() {
        guard let folder = model.namingLink, window != nil, card(at: folder) != nil else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self, model.namingLink == folder, let (id, frame) = card(at: folder) else { return }
            model.namingLink = nil
            // 카드가 창보다 크면 이름이 있는 위쪽만 보이게
            let height = min(frame.height + 16, max(visibleRect.height, 40))
            scrollToVisible(CGRect(x: frame.minX, y: frame.minY - 8, width: frame.width, height: height))
            parts[id]?.title.begin()
        }
    }

    /// 그 링크 폴더의 카드. 이 뷰가 아직 그만큼 자라지 않았으면 nil
    private func card(at folder: String) -> (String, CGRect)? {
        guard let (link, card) = zip(model.links, plan.cards).first(where: { $0.0.path == folder }), bounds.height + 1 >= card.frame.maxY else { return nil }
        return (link.id, card.frame)
    }

    // ── 확인용 ──

    var debugSpots: [LinkSpot: CGRect] { tiles.mapValues(\.frame) }
    var debugFits: Bool { abs(bounds.height - plan.height) < 1 && subviews.allSatisfy { $0.isHidden || $0 === over || bounds.insetBy(dx: -10, dy: -1).contains($0.frame) } }
    var debugMake: NSButton { make }
    var debugNaming: String? { parts.values.first { $0.title.editing }?.title.name }
    var debugLanding: BoardDrop? { over.move?.landing?.fit }
    func debugCard(_ id: String) -> CGRect? { zip(model.links, plan.cards).first { $0.0.id == id }?.1.frame }
    func debugMenu(_ spot: LinkSpot) -> [String] { menu(for: spot)?.items.map(\.title) ?? [] }
    func debugName(_ text: String) { parts.values.first { $0.title.editing }?.title.debugType(text) }
    func debugRename(_ id: String) { parts[id]?.title.begin() }

    /// 시험은 창에 다 들어오지 않는 자리로도 끈다: 저절로 밀리면 놓을 자리가 달라진다
    private var debugStill = false

    /// 마우스로 칸을 누르고 to까지 끈다 (이 뷰의 좌표). to가 없으면 누르기만 한다. drop이 거짓이면 떼지 않는다.
    /// 그 자리에서 창이 그 칸을 찾는지도 본다
    func debugMouse(_ spot: LinkSpot, to: CGPoint? = nil, drop: Bool = true) {
        debugWhy = "칸이 없음"
        guard let tile = tiles[spot], let window else { return }
        debugStill = true
        defer { debugStill = false }
        scrollToVisible(tile.frame)
        let from = CGPoint(x: tile.frame.midX, y: tile.frame.midY)
        func event(_ type: NSEvent.EventType, _ p: CGPoint) -> NSEvent? {
            NSEvent.mouseEvent(with: type, location: convert(p, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                               windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1)
        }
        guard let down = event(.leftMouseDown, from) else { return }
        let hit = window.contentView?.superview?.hitTest(down.locationInWindow)
        var up: [String] = [], v: NSView? = tile
        while let w = v { up.append("\(type(of: w)) \(w.frame) 보임 \(w.visibleRect)"); v = w.superview }
        debugWhy = "창 안 \(down.locationInWindow), 맞은 것 \(hit.map { "\(type(of: $0)) \($0.convert($0.bounds, to: nil))" } ?? "없음"), 위로 \(up.joined(separator: " < "))"
        guard hit === tile else { return }
        tile.mouseDown(with: down)
        if let to {
            for p in [CGPoint(x: (from.x + to.x) / 2, y: (from.y + to.y) / 2), to] {
                if let e = event(.leftMouseDragged, p) { tile.mouseDragged(with: e) }
            }
        }
        if drop, let up = event(.leftMouseUp, to ?? from) { tile.mouseUp(with: up) }
    }

    func debugCancel() { finish() }
    var debugWhy = ""
}

/// 설정 창(SwiftUI)에 그림판을 넣는다. 높이는 폴더와 링크의 수로 정해진다
struct LinkBoard: NSViewRepresentable {
    @ObservedObject var model: SettingsModel

    func makeNSView(context: Context) -> LinkBoardView { LinkBoardView(model: model) }
    func updateNSView(_ view: LinkBoardView, context: Context) { view.show() }
}

/// 한 일이나 안 된 까닭: 어디까지 밀어 보았든 창 아래에 잠깐 뜬다
struct LinkNote: View {
    @ObservedObject var model: SettingsModel

    var body: some View {
        if let note = model.linkNote {
            Text(note.text)
                .font(.callout)
                .foregroundStyle(note.failed ? .red : .primary)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.separator))
                .padding(12)
                .allowsHitTesting(false)  // 뜬 동안에도 아래의 폴더를 누르고 끌 수 있게
                .task(id: note.text) {
                    do { try await Task.sleep(for: .seconds(note.failed ? 8 : 4)) } catch { return }
                    model.linkNote = nil
                }
        }
    }
}
