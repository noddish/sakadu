import AppKit

/// 목록과 아이콘 보기에서 같은 키와 마우스 동작을 같은 칸에 보낸다.
@MainActor
protocol FileItemView: AnyObject {
    var onSpace: (() -> Void)? { get set }
    var onTab: ((Int) -> Bool)? { get set }
    var onFocus: (() -> Void)? { get set }
    var onOpen: (() -> Void)? { get set }
    var onRename: (() -> Void)? { get set }
    var onType: ((NSEvent) -> Bool)? { get set }
    var onOpenTabs: (() -> Void)? { get set }
    var onMiddle: ((Int) -> Void)? { get set }
    var onMenu: ((Int?) -> NSMenu?)? { get set }
}

extension FileItemView {
    func handleFileKey(_ event: NSEvent) -> Bool {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if event.charactersIgnoringModifiers == " ", mods.subtracting([.function, .numericPad]).isEmpty {
            onSpace?()
            return true
        }
        if mods.contains(.command), event.specialKey == .downArrow {
            onOpen?()
            return true
        }
        // ⌘Return: 고른 폴더를 새 탭에서
        if event.specialKey == .carriageReturn || event.specialKey == .enter, mods.subtracting([.function, .numericPad]) == .command {
            onOpenTabs?()
            return true
        }
        // Tab·⇧Tab: 칸이 여럿이면 다음·이전 칸으로 (시안). 하나면 시스템 키보드 탐색에 맡긴다
        if event.specialKey == .tab || event.specialKey == .backTab,
           mods.subtracting([.function, .numericPad, .shift]).isEmpty,
           onTab?(event.specialKey == .backTab || mods.contains(.shift) ? -1 : 1) == true {
            return true
        }
        // Return: 이름 고치기 (Finder와 같다)
        if event.specialKey == .carriageReturn || event.specialKey == .enter, mods.subtracting([.function, .numericPad]).isEmpty {
            onRename?()
            return true
        }
        return onType?(event) == true
    }
}

/// 파일 목록 (목록·간단히 보기). 줄 높이 24 (ROW_H_MAC), 선택은 진한 파랑 + 흰 글자, 다른 칸이면 회색.
/// 맥 목록의 선택 모양은 '지금 키를 받는 목록인지'로 정해져, 지금 칸만 파랗고 다른 칸은 저절로 회색이 된다.
final class FileTableView: NSTableView, FileItemView {
    var onSpace: (() -> Void)?
    /// Tab 키 (1: 다음, -1: 이전). 처리했으면 true
    var onTab: ((Int) -> Bool)?
    var onFocus: (() -> Void)?
    var onOpen: (() -> Void)?
    var onRename: (() -> Void)?
    /// 글자 키: 받아 썼으면 true (목록에서 글자를 치면 바로 거르기)
    var onType: ((NSEvent) -> Bool)?
    /// 트리 보기의 →(true)·←(false). 처리하지 않은 키는 목록에 맡긴다
    var onTreeKey: ((Bool) -> Bool)?
    /// ⌘Return: 고른 폴더를 새 탭에서 연다
    var onOpenTabs: (() -> Void)?
    /// 가운데 단추로 누른 줄 (그 폴더를 새 탭에서 연다)
    var onMiddle: ((Int) -> Void)?

    override func otherMouseDown(with event: NSEvent) {
        guard event.buttonNumber == 2, let row = itemRow(at: convert(event.locationInWindow, from: nil)) else { return super.otherMouseDown(with: event) }
        onMiddle?(row)
    }
    /// 그 줄 위에 붙는 분류 머리글의 높이 (묶음의 첫 줄만. 없으면 0). 줄 번호는 항목 번호 그대로다:
    /// 머리글은 줄이 아니라 그 묶음 첫 줄의 위쪽 띠라서, 고르기·방향키·끌기가 머리글을 저절로 건너뛴다
    var band: ((Int) -> CGFloat)?

    /// 줄 안에서 칸이 놓이는 자리: 머리글 띠 아래 (맥이 칸을 놓을 때와 이름 고치기 칸·훑어보기가 이 자리를 쓴다)
    override func frameOfCell(atColumn column: Int, row: Int) -> NSRect {
        var r = super.frameOfCell(atColumn: column, row: row)
        let b = band?(row) ?? 0
        if b > 0, r.height > b {
            r.origin.y += b
            r.size.height -= b
        }
        return r
    }

    /// 그 자리의 줄. 머리글 띠 위면 줄이 아니다 (빈 곳처럼 다룬다)
    func itemRow(at point: NSPoint) -> Int? {
        let r = row(at: point)
        guard r >= 0 else { return nil }
        return point.y - rect(ofRow: r).minY < (band?(r) ?? 0) ? nil : r
    }

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok {
            onFocus?()
            onFocusChange?()
        }
        return ok
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok { onFocusChange?() }
        return ok
    }

    /// 키보드를 얻거나 잃었다 (선택 줄의 색이 바뀐다: 따라오는 고정 줄도 맞춘다)
    var onFocusChange: (() -> Void)?

    /// 스크롤해도 목록 위에 남는 고정한 줄 (#122): 앞의 몇 줄이 따라오는지와 그 높이 (머리글 띠까지). 따라오지 않으면 0
    var frozenRows = 0
    var frozenHeight: CGFloat = 0

    /// 트리 보기에서 그 줄 위에 비워 둘 높이: 그 줄이 든 폴더 줄들이 거기에 붙는다 (#225)
    var stuckRoom: ((Int) -> CGFloat)?
    /// 누름을 먼저 받아 본다: true면 여기서 끝낸다 (붙은 폴더 줄을 두 번 누를 때의 두 번째 누름)
    var onPress: ((NSEvent) -> Bool)?

    /// 따라오는 고정한 줄은 늘 보여서 스크롤하지 않는다. 다른 줄은 그 띠와 붙은 폴더 줄에 가려지지 않는 자리로 (Windows와 같다)
    override func scrollRowToVisible(_ row: Int) {
        guard row >= 0, row < numberOfRows else { return super.scrollRowToVisible(row) }
        if frozenHeight > 0, row < frozenRows { return }
        let room = frozenHeight + (stuckRoom?(row) ?? 0)
        let r = rect(ofRow: row)
        if room > 0, r.minY < visibleTop + room {
            scrollTop(to: r.minY - room)
        } else {
            super.scrollRowToVisible(row)
        }
    }

    private var clip: NSClipView? { enclosingScrollView?.contentView }

    /// 열 머리 아래로 보이는 위 끝 (목록 좌표). 맨 위면 0. 열 머리가 목록 위에 겹쳐 놓이면 그 높이만큼은 보이지 않는 자리라 뺀다
    var visibleTop: CGFloat {
        guard let clip else { return visibleRect.minY }
        return clip.bounds.minY + clip.contentInsets.top
    }

    /// 목록 좌표 y가 열 머리 바로 아래에 오게 스크롤한다 (끝을 넘지 않게. 가로 자리는 그대로)
    func scrollTop(to y: CGFloat) {
        guard let clip, let sv = enclosingScrollView else { return scroll(NSPoint(x: visibleRect.minX, y: max(0, y))) }
        let want = NSRect(origin: NSPoint(x: clip.bounds.minX, y: y - clip.contentInsets.top), size: clip.bounds.size)
        clip.scroll(to: clip.constrainBoundsRect(want).origin)
        sv.reflectScrolledClipView(clip)
    }

    /// 목록 맨 위로
    func scrollToTop() { scrollTop(to: 0) }

    override func keyDown(with event: NSEvent) {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if event.specialKey == .rightArrow || event.specialKey == .leftArrow,
           mods.subtracting([.function, .numericPad, .capsLock]).isEmpty,
           onTreeKey?(event.specialKey == .rightArrow) == true {
            return
        }
        if !handleFileKey(event) { super.keyDown(with: event) }
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if onPress?(event) == true { return }
        let point = convert(event.locationInWindow, from: nil)
        // 머리글 띠를 누르면 빈 곳을 누른 것처럼 선택을 푼다 (그 아래 줄을 고르지 않는다)
        if row(at: point) >= 0, itemRow(at: point) == nil {
            deselectAll(nil)
            return
        }
        super.mouseDown(with: event)
    }

    /// 우클릭 메뉴: 누른 줄(빈 곳이면 nil)을 알려 주고 메뉴를 받는다
    var onMenu: ((Int?) -> NSMenu?)?

    override func menu(for event: NSEvent) -> NSMenu? {
        window?.makeFirstResponder(self)
        return onMenu?(itemRow(at: convert(event.locationInWindow, from: nil)))
    }
}

/// 선택 줄: 양옆 8 띄우고 둥글기 6 (시안 .row 여백).
/// 이어진 줄을 여럿 고르면 한 덩어리로 보인다: 덩어리의 맨 위 줄만 위 모서리를, 맨 아래 줄만 아래 모서리를 둥글린다
final class FileRowView: NSTableRowView {
    override var isPreviousRowSelected: Bool { didSet { needsDisplay = true } }
    override var isNextRowSelected: Bool { didSet { needsDisplay = true } }

    /// 분류 머리글 띠 (이 줄이 묶음의 첫 줄일 때): 줄 위쪽의 높이와 글. 다음 줄에 띠가 있으면 선택 덩어리가 여기서 끊긴다
    static let bandHeight: CGFloat = 28
    private(set) var band: CGFloat = 0
    private var nextHasBand = false
    private let bandLabel = NSTextField(labelWithString: "")

    func setBand(_ label: String?, nextHasBand: Bool) {
        band = label == nil ? 0 : Self.bandHeight
        self.nextHasBand = nextHasBand
        bandLabel.isHidden = label == nil
        if let label {
            if bandLabel.superview == nil { addSubview(bandLabel) }
            bandLabel.attributedStringValue = NSAttributedString(string: label, attributes: TypeStyle.label.attrs(Pal.dim))
            // 화면 읽기는 이 글을 머리글로 읽는다
            bandLabel.setAccessibilityRole(.staticText)
        }
        needsLayout = true
        needsDisplay = true
    }
    var bandText: String? { band > 0 ? bandLabel.stringValue : nil }

    override func layout() {
        super.layout()
        guard band > 0 else { return }
        let h = TypeStyle.label.line
        // 줄 보기는 뒤집힌 좌표다 (minY가 위): 띠의 아래쪽에 글을 둔다
        bandLabel.frame = NSRect(x: Tok.spL, y: isFlipped ? band - h - Tok.spXS : bounds.height - band + Tok.spXS, width: max(0, bounds.width - Tok.spL * 2), height: h)
    }

    /// 둥글릴 모서리 (위, 아래). 머리글 띠가 사이에 있으면 이어진 줄이 아니다
    var roundedEnds: (top: Bool, bottom: Bool) { (!isPreviousRowSelected || band > 0, !isNextRowSelected || nextHasBand) }

    override func drawSelection(in dirtyRect: NSRect) {
        var r = bounds.insetBy(dx: Tok.spS, dy: 0)
        // 머리글 띠는 고른 줄에 들지 않는다
        r.size.height -= band
        if isFlipped { r.origin.y += band }
        (isEmphasized ? Pal.selFill : Pal.selInactive).setFill()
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
    private var iconLeading: NSLayoutConstraint?
    private(set) var treeDepth: Int?
    private(set) var disclosure: IconButton?
    private var onToggle: (() -> Void)?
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
            // 깊이 들어가도 이름과 핀이 보이게 들여쓰기만 줄인다. 이름 열의 최소 너비는 120이다
            let leading = icon.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL)
            leading.priority = .defaultHigh
            iconLeading = leading
            NSLayoutConstraint.activate([
                leading,
                icon.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -64),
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

    private(set) var text = ""
    private(set) var pinned = false

    func set(text: String, image: NSImage? = nil, pinned: Bool = false,
             treeDepth: Int? = nil, expanded: Bool? = nil, onToggle: (() -> Void)? = nil) {
        self.text = text
        self.pinned = pinned
        icon.image = image
        pin.isHidden = !pinned
        pinWidth?.constant = pinned ? Self.pinSize : 0
        if role == .name { setTree(depth: treeDepth, expanded: expanded, onToggle: onToggle) }
        restyle()
    }

    /// 트리 보기에서는 파일도 꺾쇠 자리를 비워 같은 깊이의 아이콘을 맞춘다.
    /// 목록과 위에 고정한 띠 모두 칸 안의 단추가 눌러서 펴고 접는 일을 맡는다
    private func setTree(depth: Int?, expanded: Bool?, onToggle: (() -> Void)?) {
        treeDepth = depth
        iconLeading?.constant = Tok.spL + (depth.map { Tok.icon + CGFloat(max(0, $0)) * Tok.indent } ?? 0)
        guard depth != nil, let expanded else {
            disclosure?.isHidden = true
            self.onToggle = nil
            return
        }
        self.onToggle = onToggle
        let tip = "\(text) \(expanded ? "접기" : "펼치기")"
        let art = expanded ? "chevron-down" : "chevron-right"
        if disclosure == nil {
            let button = IconButton(icon: art, tip: tip, size: NSSize(width: Tok.icon, height: Tok.mini), iconSize: Tok.spM)
            button.setAccessibilityRole(.disclosureTriangle)
            button.target = self
            button.action = #selector(toggleFolder)
            addSubview(button)
            NSLayoutConstraint.activate([
                button.trailingAnchor.constraint(equalTo: icon.leadingAnchor),
                button.centerYAnchor.constraint(equalTo: centerYAnchor),
            ])
            disclosure = button
        } else {
            disclosure?.image = Icons.image(art, size: Tok.spM, label: tip)
        }
        disclosure?.tipName = tip
        disclosure?.setAccessibilityLabel(tip)
        disclosure?.setAccessibilityExpanded(expanded)
        disclosure?.isEnabled = onToggle != nil
        disclosure?.isHidden = false
    }

    @objc private func toggleFolder() { onToggle?() }

    /// 이름 칸 오른쪽 끝의 흐린 글 (Link 구역에서: 누구와 함께 보는 파일인지 "봄과", 연결된 폴더의 항목 수). 처음 쓸 때 만든다
    private(set) var mark: String?
    private var markLabel: NSTextField?

    func setMark(_ text: String?) {
        mark = text
        guard text != nil || markLabel != nil else { return }
        if markLabel == nil {
            let l = NSTextField(labelWithString: "")
            l.translatesAutoresizingMaskIntoConstraints = false
            l.lineBreakMode = .byTruncatingTail
            // 좁으면 이름이 먼저 준다. 이 글도 칸의 절반을 넘지 않는다
            l.setContentCompressionResistancePriority(.init(NSLayoutConstraint.Priority.defaultLow.rawValue + 1), for: .horizontal)
            l.setContentHuggingPriority(.defaultHigh, for: .horizontal)
            addSubview(l)
            NSLayoutConstraint.activate([
                l.leadingAnchor.constraint(greaterThanOrEqualTo: pin.trailingAnchor, constant: Tok.spS),
                l.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spL),
                l.widthAnchor.constraint(lessThanOrEqualTo: widthAnchor, multiplier: 0.5),
                l.centerYAnchor.constraint(equalTo: centerYAnchor),
            ])
            markLabel = l
        }
        markLabel?.isHidden = text == nil
        restyle()
    }

    override var backgroundStyle: NSView.BackgroundStyle {
        didSet { restyle() }
    }

    private func restyle() {
        let selected = backgroundStyle == .emphasized
        disclosure?.contentTintColor = selected ? Pal.selText : Pal.dim
        let style: TypeStyle = role == .name ? .body : .small
        let color: NSColor = role == .name ? (selected ? Pal.selText : Pal.text) : Pal.dim
        var a = style.attrs(color, align: role == .size ? .right : .natural, truncate: role == .name ? .byTruncatingMiddle : .byTruncatingTail)
        if role != .name { a[.font] = NSFont.monospacedDigitSystemFont(ofSize: style.size, weight: style.weight) }
        label.attributedStringValue = NSAttributedString(string: text, attributes: a)
        if pinned { pin.image = PinMark.image(Pal.dim, size: Self.pinSize) }
        markLabel?.attributedStringValue = NSAttributedString(string: mark ?? "", attributes: TypeStyle.small.attrs(selected ? Pal.selText : Pal.dim, truncate: .byTruncatingTail))
    }
}

/// 스크롤해도 목록 위에 남는 고정한 줄 (#122. Windows와 같다: 엑셀의 틀 고정처럼): 목록을 내려도 맨 위에 고정한 줄이 위에 남고, 나머지 줄은 그 아래로 지나간다.
/// 맥 목록은 줄을 제자리에만 두어서, 고정한 줄을 같은 모양(FileRowView·FileCell)으로 이 띠에 다시 그린다.
/// 목록을 내렸을 때만 보인다 (맨 위에서는 목록의 그 줄들이 바로 그 자리에 있다. 고정한 줄의 이름을 고치는 동안은 늘 보인다).
/// 누르기·끌기·놓기·우클릭은 목록의 그 줄에 한 것과 같다: 고르기는 목록에, 열기·메뉴·놓기는 칸에 맡긴다.
/// 화면 읽기는 이 띠의 줄을 읽지 않는다 (같은 줄을 목록에서 읽는다).
/// 트리 보기에서 목록 위에 붙는 폴더 줄(#225)도 이 띠 하나를 따로 쓴다: 붙는 줄이 스크롤에 따라 바뀌고, 밀려나는 줄은 보이는 만큼만 그린다 (place)
final class PinBandView: NSView, NSDraggingSource {
    /// 띠에 놓을 줄 하나: 목록의 몇 번째 줄인지, 같은 모양의 줄, 그 칸들
    struct Line {
        let index: Int
        let row: FileRowView
        let cells: [FileCell]
    }

    /// 줄 하나를 보이는 만큼만 그리는 틀 (밀려나는 줄이 위의 줄이나 고정한 줄에 겹쳐 그려지지 않게)
    private final class Clip: NSView {
        override var isFlipped: Bool { true }
    }

    override var isFlipped: Bool { true }
    weak var table: FileTableView?
    /// 띠의 줄. 고정한 줄의 띠는 목록의 0번 줄부터 차례로고, 띠의 위 끝이 목록의 0번 줄 위 끝이다
    private(set) var rows: [FileRowView] = []
    /// 그 줄이 목록의 몇 번째 줄인지 (rows와 같은 차례)
    private(set) var tableRows: [Int] = []
    /// 줄마다의 틀 (rows와 같은 차례). 붙은 폴더 줄의 띠에만 있다
    private var clips: [Clip] = []
    /// 그 줄에 붙은 칸들 (rows와 같은 차례)
    private var cells: [[FileCell]] = []
    /// 목록이 가로로 밀린 만큼 (띠는 그만큼 왼쪽으로 그린다)
    private(set) var shiftX: CGFloat = 0
    var onOpen: (() -> Void)?
    var onMenu: ((Int?) -> NSMenu?)?
    var onMiddle: ((Int) -> Void)?
    /// 누름을 먼저 받아 본다: true면 여기서 끝낸다 (붙은 폴더 줄을 두 번 누를 때의 두 번째 누름)
    var onPress: ((NSEvent) -> Bool)?
    /// 그냥 눌렀다 떼면 (끌지 않고, ⌘·⇧ 없이) 그 줄의 제자리로 간다. 붙은 폴더 줄의 띠에만 있다
    var onJump: ((Int) -> Void)?
    /// 끌기 시작할 때 실을 것과 따라다니는 조각 (줄 번호)
    var dragItem: ((Int) -> NSPasteboardWriting?)?
    var dragChip: ((Int) -> NSImage?)?
    /// 그 줄(머리글 띠 위면 nil)에 놓으면: 강조할 줄(폴더 줄일 때)과 놓을 폴더. 칸이 정한다
    var dropAt: ((Int?) -> (hot: Int?, dest: String?))?
    /// 놓기의 판단·실행은 칸이 맡는다 (PaneViewController.wireDrops)
    private(set) lazy var drops = FolderDropZone { [weak self] in self?.refreshSelection() }

    override init(frame: NSRect) {
        super.init(frame: frame)
        registerForDraggedTypes([.fileURL])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 줄들을 바꿔 단다. 이름 고치기 칸처럼 줄이 아닌 것은 그대로 위에 남는다.
    /// clipped면 줄마다 틀에 넣는다: 자리는 place가 정한다
    func setRows(_ new: [Line], shiftX: CGFloat, clipped: Bool = false) {
        rows.forEach { $0.removeFromSuperview() }
        clips.forEach { $0.removeFromSuperview() }
        rows = new.map(\.row)
        cells = new.map(\.cells)
        tableRows = new.map(\.index)
        clips = clipped ? new.map { _ in Clip() } : []
        self.shiftX = shiftX
        for (i, r) in rows.enumerated() {
            if clipped {
                clips[i].clipsToBounds = true
                clips[i].addSubview(r)
                addSubview(clips[i], positioned: .below, relativeTo: nil)
            } else {
                addSubview(r, positioned: .below, relativeTo: nil)
            }
        }
        refreshSelection()
        needsDisplay = true
    }

    /// 틀에 넣은 줄들의 자리 (rows와 같은 차례). base: 띠의 위 끝이 목록이 보이는 위 끝에서 얼마나 아래인지
    func place(_ at: [Listing.StuckRow], base: CGFloat) {
        for (i, s) in at.enumerated() where i < clips.count {
            let f = NSRect(x: 0, y: s.seenTop - base, width: bounds.width, height: max(0, s.seenBottom - s.seenTop))
            if clips[i].frame != f { clips[i].frame = f }
            let origin = NSPoint(x: rows[i].frame.minX, y: s.top - s.seenTop)
            if rows[i].frame.origin != origin { rows[i].setFrameOrigin(origin) }
        }
    }

    /// 띠의 i번째 줄이 보이는 자리 (띠 좌표)
    func shown(_ i: Int) -> NSRect { clips.isEmpty ? rows[i].frame : clips[i].frame }

    /// 목록의 그 줄이 띠에 보이는 자리 (띠 좌표). 띠에 없으면 nil
    func shown(tableRow: Int) -> NSRect? {
        guard !isHidden, let i = tableRows.firstIndex(of: tableRow) else { return nil }
        return shown(i)
    }

    /// 목록의 고른 줄과 같은 모양으로 (키보드가 목록에 있으면 강조 색, 아니면 회색). 끌어 온 것을 놓을 폴더 줄도 고른 색으로
    func refreshSelection() {
        guard let table else { return }
        let emphasized = table.window?.isKeyWindow == true && table.window?.firstResponder === table
        let hot = drops.hot
        func on(_ i: Int) -> Bool { table.isRowSelected(i) || hot == i }
        for (i, r) in rows.enumerated() {
            let at = tableRows[i]
            r.isSelected = on(at)
            r.isEmphasized = emphasized || hot == at
            r.isPreviousRowSelected = i > 0 && on(tableRows[i - 1])
            // 고정한 줄의 띠 바로 아래는 다음 줄이다. 붙은 폴더 줄 아래로는 아무 줄이나 지나간다
            r.isNextRowSelected = i + 1 < rows.count ? on(tableRows[i + 1]) : clips.isEmpty && on(at + 1)
            for c in cells[i] { c.backgroundStyle = r.interiorBackgroundStyle }
            r.needsDisplay = true
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self)
        guard let window else { return }
        for name in [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(keyChanged), name: name, object: window)
        }
    }

    @objc private func keyChanged() { refreshSelection() }

    /// 바탕은 목록과 같은 색, 아래 끝에 가는 선 (지나가는 줄과의 경계)
    override func draw(_ dirtyRect: NSRect) {
        // 제 자리만 칠한다: 맥은 하위 뷰를 잘라 그리지 않아 dirtyRect가 띠 밖(탭 줄·목록)까지 올 수 있다
        (table?.backgroundColor ?? Pal.pane).setFill()
        bounds.intersection(dirtyRect).fill()
        Pal.sep.setFill()
        NSRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1).fill()
    }

    /// 띠의 그 자리에 놓인 목록의 줄. 머리글 띠 위나 줄이 없는 곳이면 nil (목록과 같다: 빈 곳처럼 다룬다)
    func row(at point: NSPoint) -> Int? {
        guard let i = rows.indices.first(where: { shown($0).minY <= point.y && point.y < shown($0).maxY }) else { return nil }
        return point.y - shown(i).minY < rows[i].band ? nil : tableRows[i]
    }

    /// 목록 좌표의 자리를 띠 좌표로 (띠의 위 끝이 목록의 0번 줄 위 끝)
    func fromTable(_ r: NSRect) -> NSRect { r.offsetBy(dx: -shiftX, dy: 0) }

    /// 확인용: 띠의 줄들이 보이는 이름
    var debugNames: [String] { cells.map { $0.first { $0.role == .name }?.text ?? "" } }

    // ── 누르기: 목록의 그 줄을 누른 것과 같게 ──

    private var pressRow: Int?
    private var pressAt: NSPoint = .zero
    /// 고른 것 가운데 하나를 그냥 눌렀다: 끌지 않고 떼면 그것만 고른다 (그 사이에 고른 것 모두를 끌 수 있게. 목록과 같다)
    private var narrowOnUp = false
    private var jumpOnUp = false
    private var dragged = false

    override func mouseDown(with event: NSEvent) {
        guard let table else { return }
        window?.makeFirstResponder(table)
        let p = convert(event.locationInWindow, from: nil)
        pressAt = p
        dragged = false
        narrowOnUp = false
        jumpOnUp = false
        if onPress?(event) == true {
            pressRow = nil
            return
        }
        guard let r = row(at: p) else {
            pressRow = nil
            table.deselectAll(nil)
            return
        }
        pressRow = r
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if mods.contains(.command) {
            if table.isRowSelected(r) { table.deselectRow(r) } else { table.selectRowIndexes([r], byExtendingSelection: true) }
        } else if mods.contains(.shift), table.selectedRow >= 0 {
            let a = table.selectedRow
            table.selectRowIndexes(IndexSet(integersIn: min(a, r)...max(a, r)), byExtendingSelection: true)
        } else if !table.isRowSelected(r) {
            table.selectRowIndexes([r], byExtendingSelection: false)
        } else {
            narrowOnUp = table.numberOfSelectedRows > 1
        }
        jumpOnUp = onJump != nil && event.clickCount == 1 && mods.isDisjoint(with: [.command, .shift])
        if event.clickCount == 2, !mods.contains(.command), !mods.contains(.shift) { onOpen?() }
    }

    override func mouseDragged(with event: NSEvent) {
        guard let table, !dragged, pressRow != nil else { return }
        let p = convert(event.locationInWindow, from: nil)
        guard hypot(p.x - pressAt.x, p.y - pressAt.y) > 3 else { return }
        dragged = true
        var items: [NSDraggingItem] = []
        for (i, r) in table.selectedRowIndexes.enumerated() {
            guard let w = dragItem?(r), let chip = dragChip?(r) else { continue }
            let item = NSDraggingItem(pasteboardWriter: w)
            item.setDraggingFrame(DragChip.frame(size: chip.size, pointer: p, index: i), contents: chip)
            items.append(item)
        }
        guard !items.isEmpty else { return }
        beginDraggingSession(with: items, event: event, source: self).draggingFormation = .none
    }

    override func mouseUp(with event: NSEvent) {
        let r = dragged ? nil : pressRow, jump = jumpOnUp
        if narrowOnUp, let r { table?.selectRowIndexes([r], byExtendingSelection: false) }
        narrowOnUp = false
        jumpOnUp = false
        pressRow = nil
        if jump, let r { onJump?(r) }
    }

    override func otherMouseDown(with event: NSEvent) {
        guard event.buttonNumber == 2, let r = row(at: convert(event.locationInWindow, from: nil)) else { return super.otherMouseDown(with: event) }
        onMiddle?(r)
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        if let table { window?.makeFirstResponder(table) }
        return onMenu?(row(at: convert(event.locationInWindow, from: nil)))
    }

    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation { [.copy, .move] }

    // ── 놓기: 폴더 줄 위면 그 폴더, 아니면 지금 폴더 (목록과 같다) ──

    private func dragOver(_ info: NSDraggingInfo) -> NSDragOperation {
        let at = dropAt?(row(at: convert(info.draggingLocation, from: nil)))
        return drops.over(paths: FileDrag.paths(info), copyOnly: FileDrag.copyOnly(info), index: at?.hot, dest: at?.dest)
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { dragOver(sender) }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { dragOver(sender) }
    override func draggingExited(_ sender: NSDraggingInfo?) { drops.leave() }
    override func draggingEnded(_ sender: NSDraggingInfo) { drops.leave() }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let at = dropAt?(row(at: convert(sender.draggingLocation, from: nil)))
        return drops.drop(paths: FileDrag.paths(sender), copyOnly: FileDrag.copyOnly(sender), dest: at?.dest)
    }

    /// 확인용: 그 줄(띠 좌표의 자리) 위로 끌고 와 놓은 것처럼
    func debugDrop(_ paths: [String], at point: NSPoint) -> (hot: Int?, done: Bool) {
        let at = dropAt?(row(at: point))
        _ = drops.over(paths: paths, copyOnly: false, index: at?.hot, dest: at?.dest)
        let hot = drops.hot
        return (hot, drops.drop(paths: paths, copyOnly: false, dest: at?.dest))
    }

    // 화면 읽기: 띠의 줄은 목록에서 읽는다. 이름 고치기 칸처럼 줄이 아닌 것만 알린다
    override func accessibilityChildren() -> [Any]? {
        subviews.filter { v in !rows.contains { $0 === v } && !clips.contains { $0 === v } }
    }
}

/// 맨 위에 고정한 항목의 작은 핀 그림 (목록의 이름 뒤, 아이콘의 귀퉁이)
enum PinMark {
    static func image(_ color: NSColor, size: CGFloat) -> NSImage? {
        Icons.image("pin-fill", "pin", size: size, label: "맨 위에 고정됨", color: color)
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
        let img = sortedAscending.flatMap { Icons.image($0 ? "chevron-up" : "chevron-down", size: 12, color: Pal.text) }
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
        super.init(frame: NSRect(x: frame.minX, y: frame.minY, width: frame.width, height: Tok.headerH))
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
