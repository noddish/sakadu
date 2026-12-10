import AppKit

/// 파일 목록 (목록·간단히 보기). 줄 높이 24 (ROW_H_MAC), 선택은 진한 파랑 + 흰 글자, 다른 칸이면 회색.
/// 맥 목록의 선택 모양은 '지금 키를 받는 목록인지'로 정해져, 지금 칸만 파랗고 다른 칸은 저절로 회색이 된다.
final class FileTableView: NSTableView {
    var onSpace: (() -> Void)?
    /// Tab 키 (1: 다음, -1: 이전). 처리했으면 true
    var onTab: ((Int) -> Bool)?
    var onFocus: (() -> Void)?
    var onOpen: (() -> Void)?
    var onRename: (() -> Void)?

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { onFocus?() }
        return ok
    }

    override func keyDown(with event: NSEvent) {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if event.charactersIgnoringModifiers == " ", mods.subtracting([.function, .numericPad]).isEmpty {
            onSpace?()
            return
        }
        if mods.contains(.command), event.specialKey == .downArrow {
            onOpen?()
            return
        }
        // Tab·⇧Tab: 칸이 여럿이면 다음·이전 칸으로 (시안). 하나면 시스템 키보드 탐색에 맡긴다
        if event.specialKey == .tab || event.specialKey == .backTab,
           mods.subtracting([.function, .numericPad, .shift]).isEmpty,
           onTab?(event.specialKey == .backTab || mods.contains(.shift) ? -1 : 1) == true {
            return
        }
        // Return: 이름 고치기 (Finder와 같다)
        if event.specialKey == .carriageReturn || event.specialKey == .enter, mods.subtracting([.function, .numericPad]).isEmpty {
            onRename?()
            return
        }
        super.keyDown(with: event)
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        super.mouseDown(with: event)
    }

    /// 우클릭 메뉴: 누른 줄(빈 곳이면 nil)을 알려 주고 메뉴를 받는다
    var onMenu: ((Int?) -> NSMenu?)?

    override func menu(for event: NSEvent) -> NSMenu? {
        window?.makeFirstResponder(self)
        let r = row(at: convert(event.locationInWindow, from: nil))
        return onMenu?(r >= 0 ? r : nil)
    }
}

/// 선택 줄: 양옆 8 띄우고 둥글기 6 (시안 .row 여백).
/// 이어진 줄을 여럿 고르면 한 덩어리로 보인다: 덩어리의 맨 위 줄만 위 모서리를, 맨 아래 줄만 아래 모서리를 둥글린다
final class FileRowView: NSTableRowView {
    override var isPreviousRowSelected: Bool { didSet { needsDisplay = true } }
    override var isNextRowSelected: Bool { didSet { needsDisplay = true } }

    /// 둥글릴 모서리 (위, 아래)
    var roundedEnds: (top: Bool, bottom: Bool) { (!isPreviousRowSelected, !isNextRowSelected) }

    override func drawSelection(in dirtyRect: NSRect) {
        let r = bounds.insetBy(dx: Tok.spS, dy: 0)
        (isEmphasized ? Pal.selFill : NSColor.unemphasizedSelectedContentBackgroundColor).setFill()
        let ends = roundedEnds
        // 줄 보기는 뒤집힌 좌표다: minY가 위
        let top = isFlipped ? ends.top : ends.bottom, bottom = isFlipped ? ends.bottom : ends.top
        let rad = Tok.rRow
        let p = NSBezierPath()
        p.move(to: NSPoint(x: r.minX, y: r.midY))
        if top {
            p.line(to: NSPoint(x: r.minX, y: r.minY + rad))
            p.appendArc(withCenter: NSPoint(x: r.minX + rad, y: r.minY + rad), radius: rad, startAngle: 180, endAngle: 270)
            p.line(to: NSPoint(x: r.maxX - rad, y: r.minY))
            p.appendArc(withCenter: NSPoint(x: r.maxX - rad, y: r.minY + rad), radius: rad, startAngle: 270, endAngle: 360)
        } else {
            p.line(to: NSPoint(x: r.minX, y: r.minY))
            p.line(to: NSPoint(x: r.maxX, y: r.minY))
        }
        if bottom {
            p.line(to: NSPoint(x: r.maxX, y: r.maxY - rad))
            p.appendArc(withCenter: NSPoint(x: r.maxX - rad, y: r.maxY - rad), radius: rad, startAngle: 0, endAngle: 90)
            p.line(to: NSPoint(x: r.minX + rad, y: r.maxY))
            p.appendArc(withCenter: NSPoint(x: r.minX + rad, y: r.maxY - rad), radius: rad, startAngle: 90, endAngle: 180)
        } else {
            p.line(to: NSPoint(x: r.maxX, y: r.maxY))
            p.line(to: NSPoint(x: r.minX, y: r.maxY))
        }
        p.close()
        p.fill()
    }

    override var interiorBackgroundStyle: NSView.BackgroundStyle {
        isSelected && isEmphasized ? .emphasized : .normal
    }
}

/// 목록 칸 하나: 이름 칸은 아이콘 16 + 13pt, 나머지(날짜·크기·종류)는 12pt 흐린 글자.
/// 선택된 지금 칸에서는 흰 글자 (흐린 글자는 흰색 82%)
final class FileCell: NSTableCellView {
    enum Role { case name, date, size, kind }
    let role: Role
    private let label = NSTextField(labelWithString: "")
    private let icon = NSImageView()
    /// 맨 위에 고정한 항목의 표시: 이름 바로 뒤의 작은 핀 (이름 칸에만)
    private let pin = NSImageView()
    private var pinWidth: NSLayoutConstraint?
    static let pinSize: CGFloat = 11

    init(role: Role) {
        self.role = role
        super.init(frame: .zero)
        label.translatesAutoresizingMaskIntoConstraints = false
        label.lineBreakMode = role == .name ? .byTruncatingMiddle : .byTruncatingTail
        label.cell?.truncatesLastVisibleLine = true
        label.alignment = role == .size ? .right : .natural
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        addSubview(label)
        textField = label
        if role == .name {
            icon.translatesAutoresizingMaskIntoConstraints = false
            icon.imageScaling = .scaleProportionallyUpOrDown
            addSubview(icon)
            imageView = icon
            NSLayoutConstraint.activate([
                icon.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
                icon.centerYAnchor.constraint(equalTo: centerYAnchor),
                icon.widthAnchor.constraint(equalToConstant: Tok.icon),
                icon.heightAnchor.constraint(equalToConstant: Tok.icon),
                label.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: Tok.spS),
            ])
            // 이름은 글자만큼만 차지하고 핀이 바로 뒤에 붙는다. 칸이 좁으면 이름이 줄고 핀은 남는다
            pin.translatesAutoresizingMaskIntoConstraints = false
            pin.imageScaling = .scaleProportionallyDown
            pin.setAccessibilityLabel("맨 위에 고정됨")
            addSubview(pin)
            label.setContentHuggingPriority(.defaultHigh, for: .horizontal)
            let w = pin.widthAnchor.constraint(equalToConstant: 0)
            pinWidth = w
            NSLayoutConstraint.activate([
                pin.leadingAnchor.constraint(equalTo: label.trailingAnchor, constant: Tok.spXS),
                pin.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Tok.spXS),
                pin.centerYAnchor.constraint(equalTo: centerYAnchor),
                pin.heightAnchor.constraint(equalToConstant: Self.pinSize),
                w,
            ])
        } else {
            NSLayoutConstraint.activate([
                label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spS),
                label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: role == .size ? -Tok.spL : -Tok.spXS),
            ])
        }
        label.centerYAnchor.constraint(equalTo: centerYAnchor).isActive = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private var text = ""
    private(set) var pinned = false

    func set(text: String, image: NSImage? = nil, pinned: Bool = false) {
        self.text = text
        self.pinned = pinned
        icon.image = image
        pin.isHidden = !pinned
        pinWidth?.constant = pinned ? Self.pinSize : 0
        restyle()
    }

    override var backgroundStyle: NSView.BackgroundStyle {
        didSet { restyle() }
    }

    private func restyle() {
        let selected = backgroundStyle == .emphasized
        let style: TypeStyle = role == .name ? .body : .small
        let onFill = NSColor.alternateSelectedControlTextColor
        let color: NSColor = role == .name ? (selected ? onFill : Pal.text) : (selected ? onFill.withAlphaComponent(0.82) : Pal.dim)
        var a = style.attrs(color, align: role == .size ? .right : .natural, truncate: role == .name ? .byTruncatingMiddle : .byTruncatingTail)
        if role != .name { a[.font] = NSFont.monospacedDigitSystemFont(ofSize: style.size, weight: style.weight) }
        label.attributedStringValue = NSAttributedString(string: text, attributes: a)
        if pinned { pin.image = PinMark.image(selected ? onFill.withAlphaComponent(0.82) : Pal.dim, size: Self.pinSize) }
    }
}

/// 맨 위에 고정한 항목의 작은 핀 그림 (목록의 이름 뒤, 아이콘의 귀퉁이)
enum PinMark {
    static func image(_ color: NSColor, size: CGFloat) -> NSImage? {
        let conf = NSImage.SymbolConfiguration(pointSize: size - 2, weight: .medium).applying(.init(paletteColors: [color]))
        return NSImage(systemSymbolName: "pin.fill", accessibilityDescription: "맨 위에 고정됨")?.withSymbolConfiguration(conf)
    }
}

/// 열 머리: 높이 24, 12pt 흐린 글자, 정렬한 열은 진한 글자와 꺾쇠, 아래 가는 선 (시안 A안 .thead)
final class FileHeaderCell: NSTableHeaderCell {
    var leadingPad: CGFloat = Tok.spS
    var trailingPad: CGFloat = Tok.spXS
    var sortedAscending: Bool?

    override func draw(withFrame cellFrame: NSRect, in controlView: NSView) {
        ((controlView as? NSTableHeaderView)?.tableView?.backgroundColor ?? Pal.pane).setFill()
        cellFrame.fill()
        Pal.sep.setFill()
        NSRect(x: cellFrame.minX, y: cellFrame.maxY - 1, width: cellFrame.width, height: 1).fill()
        drawInterior(withFrame: cellFrame, in: controlView)
    }

    override func drawInterior(withFrame cellFrame: NSRect, in controlView: NSView) {
        let color = sortedAscending != nil ? Pal.text : Pal.dim
        let attrs = TypeStyle.small.attrs(color)
        let s = stringValue as NSString
        let config = NSImage.SymbolConfiguration(pointSize: 8, weight: .bold).applying(.init(paletteColors: [Pal.text]))
        let img = sortedAscending.flatMap {
            NSImage(systemSymbolName: $0 ? "chevron.up" : "chevron.down", accessibilityDescription: nil)?.withSymbolConfiguration(config)
        }
        let iw = img.map { $0.size.width + Tok.spXS } ?? 0
        let w = min(max(0, cellFrame.width - leadingPad - trailingPad - iw), ceil(s.size(withAttributes: attrs).width))
        let x = alignment == .right ? cellFrame.maxX - trailingPad - iw - w : cellFrame.minX + leadingPad
        let y = cellFrame.midY - TypeStyle.small.line / 2 - 0.5
        s.draw(with: NSRect(x: x, y: y, width: w, height: TypeStyle.small.line), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: attrs)
        if let img {
            img.draw(in: NSRect(x: x + w + Tok.spXS, y: cellFrame.midY - img.size.height / 2 - 0.5, width: img.size.width, height: img.size.height),
                     from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
    }

    override func drawSortIndicator(withFrame cellFrame: NSRect, in controlView: NSView, ascending: Bool, priority: Int) {}
}

final class FileHeaderView: NSTableHeaderView {
    override init(frame: NSRect) {
        super.init(frame: NSRect(x: frame.minX, y: frame.minY, width: frame.width, height: Tok.rowMac))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func draw(_ dirtyRect: NSRect) {
        (tableView?.backgroundColor ?? Pal.pane).setFill()
        bounds.fill()
        super.draw(dirtyRect)
        Pal.sep.setFill()
        NSRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1).fill()
    }
}
