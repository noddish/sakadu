import AppKit

/// 아이콘만 있는 단추. 평소엔 아이콘만, 올리면 둥근 바탕, 켜져 있으면(isOn) 바탕 유지.
/// 올려 두면 이름표(이름 + 단축키)가 뜬다. 컨트롤 안에 설명 글자를 넣지 않는다 (AGENTS.md UI 규칙).
final class IconButton: NSButton {
    var tipName: String
    var tipKey: String?
    /// 메뉴가 열려 있거나 켜진 상태: 옅은 강조 색 바탕에 강조 색 그림 (Windows와 같다)
    var isOn = false { didSet { needsDisplay = true; updateTint() } }
    var radius: CGFloat
    /// 바탕을 단추 안쪽으로 들이는 만큼 (작업 막대의 회색 묶음 안 단추: 3)
    var inset: CGFloat = 0 { didSet { needsDisplay = true } }
    /// 켜진 바탕에 강조 색을 섞은 테두리를 두른다 (회색 묶음 위의 켜고 끄는 단추: 옅은 바탕만으로는 잘 드러나지 않는다)
    var onRing = false { didSet { needsDisplay = true } }
    private var hovering = false { didSet { needsDisplay = true; updateTint() } }
    private let side: CGSize

    /// icon: 사카두 아이콘 이름 (Icons), iconSize: 그림 판 (16, 작은 단추는 12)
    init(icon: String, tip: String, key: String? = nil, size: CGSize = CGSize(width: Tok.ctrl, height: Tok.ctrl),
         iconSize: CGFloat = 16, radius: CGFloat = Tok.rCtrl) {
        tipName = tip
        tipKey = key
        side = size
        self.radius = radius
        super.init(frame: NSRect(origin: .zero, size: size))
        isBordered = false
        bezelStyle = .regularSquare
        imagePosition = .imageOnly
        image = Icons.image(icon, size: iconSize, label: tip)
        setAccessibilityLabel(tip)
        translatesAutoresizingMaskIntoConstraints = false
        widthAnchor.constraint(equalToConstant: size.width).isActive = true
        heightAnchor.constraint(equalToConstant: size.height).isActive = true
        updateTint()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var intrinsicContentSize: NSSize { side }

    /// 그림을 바꾼다 (보기 단추: 보기 단계마다 다른 그림)
    func setArt(_ art: NSImage) {
        art.accessibilityDescription = tipName
        image = art
    }

    override var isEnabled: Bool { didSet { updateTint(); needsDisplay = true } }

    private func updateTint() {
        contentTintColor = !isEnabled ? Pal.dim.withAlphaComponent(0.45) : isOn ? Pal.chipText : hovering ? Pal.text : Pal.dim
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseEntered(with event: NSEvent) {
        hovering = isEnabled
        // 시스템 이름표(toolTip)를 준 단추는 직접 그린 이름표를 띄우지 않는다 (도구 막대)
        if toolTip == nil { Tip.shared.schedule(for: self, name: tipName, key: tipKey) }
    }

    override func mouseExited(with event: NSEvent) {
        hovering = false
        Tip.shared.cancel(for: self)
    }

    override func mouseDown(with event: NSEvent) {
        Tip.shared.cancel(for: self)
        super.mouseDown(with: event)
    }

    override func draw(_ dirtyRect: NSRect) {
        let r = bounds.insetBy(dx: inset, dy: inset)
        let rad = max(0, radius - inset)
        if isOn {
            Pal.accentSoft.setFill()
            NSBezierPath(roundedRect: r, xRadius: rad, yRadius: rad).fill()
            if onRing && !NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast {
                let ring = NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: max(0, rad - 0.5), yRadius: max(0, rad - 0.5))
                ring.lineWidth = 1
                (Pal.accentSoft.blended(withFraction: Tok.activeBorderMix, of: Pal.accent) ?? Pal.accent).setStroke()
                ring.stroke()
            }
        } else if isEnabled && hovering {
            Pal.hover.setFill()
            NSBezierPath(roundedRect: r, xRadius: rad, yRadius: rad).fill()
        }
        super.draw(dirtyRect)
    }
}

/// 이름표: 어두운 바탕에 이름과 단축키 (style.css .tip). 시스템 툴팁 대신 쓴다.
/// 처음엔 조금 기다렸다 뜨고, 이름표가 막 떠 있던 참이면 옆 단추로 옮길 때 바로 뜬다 (맥 툴팁처럼).
final class Tip {
    static let shared = Tip()
    private let panel: NSPanel
    private let label = NSTextField(labelWithString: "")
    private var timer: Timer?
    private weak var owner: NSView?
    private var lastHidden = Date.distantPast

    private init() {
        panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.level = .popUpMenu
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.transient, .ignoresCycle]
        let bg = NSView()
        bg.wantsLayer = true
        bg.layer?.cornerRadius = Tok.rRow
        bg.layer?.backgroundColor = Pal.tip.cgColor
        label.translatesAutoresizingMaskIntoConstraints = false
        bg.addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: bg.leadingAnchor, constant: Tok.spS),
            label.trailingAnchor.constraint(equalTo: bg.trailingAnchor, constant: -Tok.spS),
            label.centerYAnchor.constraint(equalTo: bg.centerYAnchor),
        ])
        panel.contentView = bg
    }

    /// rect: 이름표를 붙일 자리 (그 뷰의 좌표. 없으면 뷰 전체): 한 뷰에 그린 여러 단추(레일 아이콘)마다 그 아래에 띄운다
    func schedule(for view: NSView, name: String, key: String?, rect: NSRect? = nil) {
        timer?.invalidate()
        owner = view
        let quick = Date().timeIntervalSince(lastHidden) < 0.5 || panel.isVisible
        timer = Timer.scheduledTimer(withTimeInterval: quick ? 0.05 : 0.6, repeats: false) { [weak self, weak view] _ in
            MainActor.assumeIsolated {
                guard let self, let view, self.owner === view else { return }
                self.show(for: view, name: name, key: key, rect: rect)
            }
        }
    }

    func cancel(for view: NSView) {
        guard owner === view else { return }
        timer?.invalidate()
        timer = nil
        if panel.isVisible {
            panel.orderOut(nil)
            lastHidden = Date()
        }
        owner = nil
    }

    private func show(for view: NSView, name: String, key: String?, rect: NSRect?) {
        guard let win = view.window else { return }
        let s = NSMutableAttributedString(string: name, attributes: TypeStyle.small.attrs(.white))
        if let key {
            s.append(NSAttributedString(string: "  " + key, attributes: TypeStyle.small.attrs(NSColor.white.withAlphaComponent(0.6))))
        }
        label.attributedStringValue = s
        panel.contentView?.layer?.backgroundColor = Pal.tip.resolved(in: win.effectiveAppearance).cgColor
        let w = ceil(label.intrinsicContentSize.width) + Tok.spS * 2
        let h: CGFloat = 24
        let r = win.convertToScreen(view.convert(rect ?? view.bounds, to: nil))
        var x = r.midX - w / 2
        if let screen = win.screen?.visibleFrame { x = min(max(x, screen.minX + 4), screen.maxX - w - 4) }
        panel.setFrame(NSRect(x: x, y: r.minY - h - 6, width: w, height: h), display: true)
        panel.orderFront(nil)
    }
}

extension NSColor {
    /// 지금 모양(밝게·어둡게)에서의 실제 색 (CALayer처럼 동적 색을 모르는 곳에 쓴다)
    func resolved(in appearance: NSAppearance) -> NSColor {
        var out = self
        appearance.performAsCurrentDrawingAppearance { out = self.usingColorSpace(.sRGB) ?? self }
        return out
    }
}

/// 가는 선 (칸 나눔, 경로 막대 위)
final class HairlineView: NSView {
    var color: NSColor = Pal.sep { didSet { needsDisplay = true } }
    override var isFlipped: Bool { true }
    override func draw(_ dirtyRect: NSRect) {
        color.setFill()
        bounds.fill()
    }
}

/// 직접 그린 컨트롤의 한 조각(탭, 닫기 단추, 경로 조각)을 VoiceOver·키보드 탐색에 내놓는 손쉬운 사용 요소.
/// 자리는 물을 때마다 그 뷰의 좌표에서 다시 잰다 (창을 옮기거나 칸 크기가 바뀌어도 맞는다).
nonisolated final class PressElement: NSAccessibilityElement {
    private let screenRect: @MainActor () -> NSRect
    private let press: @MainActor () -> Void

    @MainActor
    init(in view: NSView, role: NSAccessibility.Role, label: String, help: String? = nil, rect: @escaping @MainActor () -> NSRect, press: @escaping @MainActor () -> Void) {
        screenRect = { [weak view] in
            guard let view else { return .zero }
            return NSAccessibility.screenRect(fromView: view, rect: rect())
        }
        self.press = press
        super.init()
        setAccessibilityParent(view)
        setAccessibilityRole(role)
        setAccessibilityLabel(label)
        if let help { setAccessibilityHelp(help) }
    }

    // 누를 수 있는 요소다: 알리지 않으면 보조 기술이 꺼진(흐린) 단추로 읽는다
    override func isAccessibilityEnabled() -> Bool { true }

    // 손쉬운 사용은 늘 주 스레드에서 묻는다
    override func accessibilityFrame() -> NSRect {
        let f = screenRect
        return MainActor.assumeIsolated { f() }
    }

    override func accessibilityPerformPress() -> Bool {
        let f = press
        MainActor.assumeIsolated { f() }
        return true
    }
}

/// 경로 입력, 폴더 안 거르기, 전체 찾기가 공유하는 한 줄 입력 칸. 접근성 이름은 쓰는 쪽에서 정한다.
class SingleLineField: NSTextField {
    var onFocus: (() -> Void)?

    override init(frame: NSRect) {
        super.init(frame: frame)
        isBordered = false
        drawsBackground = false
        focusRingType = .none
        FontFollow.add(self) { TypeStyle.body.font }
        textColor = Pal.text
        lineBreakMode = .byTruncatingTail
        usesSingleLineMode = true
        cell?.isScrollable = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { onFocus?() }
        return ok
    }
}

/// 명령 메뉴와 찾기 결과는 입력 칸에 키보드를 두고 선택한 줄을 직접 그린다.
extension NSTableView {
    func configureResults(_ identifier: NSUserInterfaceItemIdentifier, owner: NSTableViewDataSource & NSTableViewDelegate, height: CGFloat? = nil) {
        let col = NSTableColumn(identifier: identifier)
        col.resizingMask = .autoresizingMask
        addTableColumn(col)
        headerView = nil
        style = .plain
        if let height { rowHeight = height }
        intercellSpacing = .zero
        backgroundColor = .clear
        selectionHighlightStyle = .none
        refusesFirstResponder = true
        focusRingType = .none
        dataSource = owner
        delegate = owner
        columnAutoresizingStyle = .uniformColumnAutoresizingStyle
    }
}

extension NSScrollView {
    func showResults(_ table: NSTableView) {
        documentView = table
        drawsBackground = false
        hasVerticalScroller = true
        autohidesScrollers = true
        automaticallyAdjustsContentInsets = false
        contentInsets = NSEdgeInsets(top: 0, left: 0, bottom: Tok.spS, right: 0)
    }
}
