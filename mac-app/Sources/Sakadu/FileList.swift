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
}

/// 선택 줄: 양옆 8 띄우고 둥글기 6 (시안 .row 여백)
final class FileRowView: NSTableRowView {
    override func drawSelection(in dirtyRect: NSRect) {
        let r = bounds.insetBy(dx: Tok.spS, dy: 0)
        (isEmphasized ? Pal.selFill : NSColor.unemphasizedSelectedContentBackgroundColor).setFill()
        NSBezierPath(roundedRect: r, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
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
                label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spXS),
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

    func set(text: String, image: NSImage? = nil) {
        self.text = text
        icon.image = image
        restyle()
    }

    override var backgroundStyle: NSView.BackgroundStyle {
        didSet { restyle() }
    }

    private func restyle() {
        let selected = backgroundStyle == .emphasized
        let style: TypeStyle = role == .name ? .body : .small
        let color: NSColor = role == .name ? (selected ? .white : Pal.text) : (selected ? NSColor.white.withAlphaComponent(0.82) : Pal.dim)
        var a = style.attrs(color, align: role == .size ? .right : .natural, truncate: role == .name ? .byTruncatingMiddle : .byTruncatingTail)
        if role != .name { a[.font] = NSFont.monospacedDigitSystemFont(ofSize: style.size, weight: style.weight) }
        label.attributedStringValue = NSAttributedString(string: text, attributes: a)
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
