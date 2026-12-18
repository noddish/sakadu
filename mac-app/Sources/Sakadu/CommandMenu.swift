import AppKit

/// 명령 메뉴의 한 줄 (시안 '명령 메뉴'): 갈 곳이나 실행할 명령
struct CommandItem {
    enum Kind {
        /// 친 글자가 경로처럼 보이면 그 경로로
        case goPath(String)
        case tab(pane: Int, tab: Int)
        /// 고정한 곳, 즐겨찾기
        case place(path: String, isDir: Bool)
        case recent(String)
        case workspace(Int)
        case command(NSMenuItem)
        /// 마지막 줄: 찾기(⌘F)에서 디스크 전체로
        case searchDisk(String)
    }

    /// 묶음. 보이는 순서는 공용 코드(sakadu::ui::commands::cmd_items)와 같다: 경로 → 열린 탭 → 고정한 곳·즐겨찾기 → 최근 위치 → 작업 공간 → 명령 → 디스크에서 찾기.
    /// 고정한 곳과 즐겨찾기는 이름표를 따로 달아 나눠 보인다
    enum Group: Int {
        case path, tab, pin, favorite, recent, workspace, command, search

        /// 묶음 위에 다는 이름 (없으면 빈 글)
        var head: String {
            switch self {
            case .path, .search: return ""
            case .tab: return "열린 탭"
            case .pin: return "Pinned"
            case .favorite: return "Global"
            case .recent: return "최근 위치"
            case .workspace: return "Workspace"
            case .command: return "명령"
            }
        }
    }

    let group: Group
    /// 사카두 아이콘 이름 (Icons). 비면 파일 아이콘: 폴더, 파일이면 그 종류 (Windows와 같다)
    let icon: String
    /// 줄의 그림
    var art: NSImage? {
        if !icon.isEmpty { return Icons.image(icon) }
        if case .place(let path, false) = kind { return Icons.file(path) }
        return Icons.folder
    }
    var label: String
    var sub = ""
    var keys = ""
    let kind: Kind
    /// 맞춰 볼 다른 이름 (경로의 끝 이름 따위)
    var alias: String?
    /// 이름에서 친 글자에 맞은 곳 (굵게 보인다. 다른 이름으로 맞았거나 치지 않았으면 nil)
    var mark: NSRange?
    /// 이 줄에서 바로 할 수 있는 치우기의 이름 (탭 닫기, 고정 풀기 …). ⌘⌫나 고른 줄의 ×로 한다. 치울 수 없는 줄은 nil
    var remove: String?
}

/// 열 곳: 지금 칸(Return), 옆 칸(⌥Return), 새 탭(⌘Return). 공용 코드의 CmdOpen과 같다
enum CommandOpen { case here, other, newTab }

/// 명령 메뉴에 보이는 줄: 묶음 이름이거나 고를 수 있는 줄
enum CommandRow {
    case head(String)
    case item(CommandItem)
}

enum CommandList {
    /// 치기 전에 보여 줄 최근 위치 수 (공용 코드의 RECENT_SHOWN)
    static let recentShown = 5

    /// 후보에서 친 글자에 맞는 것만 남긴다: 묶음 순서대로, 같은 묶음 안에서는 앞부분이 맞는 것부터 (공용 코드의 맞추기 규칙).
    /// 경로 줄과 디스크에서 찾기 줄은 맞추지 않고 그대로 둔다.
    /// used는 최근에 쓴 명령의 이름들 (최근 것이 앞): 명령 묶음 안에서 맞는 정도가 같으면 최근에 쓴 것이 먼저다
    static func pick(_ all: [CommandItem], typed: String, used: [String] = []) -> [CommandItem] {
        var out: [(Int, Int, Int, Int, CommandItem)] = []
        for (k, item) in all.enumerated() {
            let score: Int?
            switch item.kind {
            case .goPath, .searchDisk: score = 0
            default:
                let a = CommandMatch.score(item.label, typed: typed)
                let b = item.alias.flatMap { CommandMatch.score($0, typed: typed) }
                score = [a, b].compactMap { $0 }.min()
            }
            guard let score else { continue }
            var item = item
            // 맞은 곳은 합친 꼴의 이름에서 센다: 보이는 이름도 그 꼴로 둔다 (모습은 같다)
            if case .goPath = item.kind {} else if case .searchDisk = item.kind {} else {
                item.label = item.label.precomposedStringWithCanonicalMapping
                item.mark = CommandMatch.span(item.label, typed: typed)
            }
            let recency = item.group == .command ? used.firstIndex(of: item.label) ?? used.count : 0
            out.append((item.group.rawValue, score, recency, k, item))
        }
        out.sort { ($0.0, $0.1, $0.2, $0.3) < ($1.0, $1.1, $1.2, $1.3) }
        return out.map(\.4)
    }

    /// 기억해 둘 최근 명령 수
    static let usedKeep = 8

    /// 방금 쓴 명령을 맨 앞에 적는다 (같은 것은 한 번만, usedKeep개까지)
    static func note(used: [String], _ label: String) -> [String] {
        Array(([label] + used.filter { $0 != label }).prefix(usedKeep))
    }

    /// 묶음이 바뀌는 곳에 이름 줄을 넣는다
    static func rows(_ items: [CommandItem]) -> [CommandRow] {
        var out: [CommandRow] = []
        var last: CommandItem.Group?
        for item in items {
            if item.group != last, !item.group.head.isEmpty { out.append(.head(item.group.head)) }
            last = item.group
            out.append(.item(item))
        }
        return out
    }

    /// 메뉴 막대에서 지금 쓸 수 있는 명령을 모은다 (이름·단축키는 메뉴 그대로). 칸에 키보드가 있을 때 부른다: 쓸 수 있는지는 그때의 받는 곳이 정한다.
    /// 빼는 것: 명령 메뉴 자체, 작업 공간 줄(따로 묶는다), 맥이 채우는 메뉴(서비스·윈도우 목록), 숨긴 항목
    static func menuCommands(_ menu: NSMenu?, in window: NSWindow?, skip: Set<Selector>) -> [CommandItem] {
        var out: [CommandItem] = []
        func walk(_ m: NSMenu, _ prefix: String) {
            for item in m.items where !item.isSeparatorItem && !item.isHidden {
                if let sub = item.submenu {
                    if sub !== NSApp.servicesMenu { walk(sub, m === menu ? "" : item.title + ": ") }
                    continue
                }
                guard let action = item.action, !skip.contains(action) else { continue }
                guard let target = receiver(of: item, in: window) else { continue }
                if let v = target as? NSMenuItemValidation, !v.validateMenuItem(item) { continue }
                guard !item.title.isEmpty else { continue }
                out.append(CommandItem(group: .command, icon: "chevron-right", label: prefix + item.title, keys: keys(item), kind: .command(item)))
            }
        }
        if let menu { walk(menu, "") }
        return out
    }

    /// 그 메뉴 항목을 받을 곳: 정해 둔 받는 곳, 없으면 이 창의 키보드가 있는 곳부터 위로 (창, 창 관리자, 앱 순서. 메뉴가 찾는 순서와 같다).
    /// 앱이 앞에 있지 않아도 이 창을 기준으로 찾는다
    static func receiver(of item: NSMenuItem, in window: NSWindow?) -> AnyObject? {
        guard let action = item.action else { return nil }
        if let t = item.target { return t }
        var r: NSResponder? = window?.firstResponder ?? window
        while let cur = r {
            if cur.responds(to: action) { return cur }
            r = cur.nextResponder
        }
        let rest: [AnyObject?] = [window, window?.delegate, window?.windowController, NSApp, NSApp.delegate]
        return rest.compactMap { $0 }.first { $0.responds(to: action) }
    }

    /// 메뉴 항목의 단축키를 글로 (⌥⌘F)
    static func keys(_ item: NSMenuItem) -> String {
        let key = item.keyEquivalent
        guard !key.isEmpty else { return "" }
        let m = item.keyEquivalentModifierMask
        var s = ""
        if m.contains(.control) { s += "⌃" }
        if m.contains(.option) { s += "⌥" }
        if m.contains(.shift) || (key != key.lowercased() && key.count == 1) { s += "⇧" }
        if m.contains(.command) { s += "⌘" }
        switch key.unicodeScalars.first?.value {
        case 0x08, 0x7F: s += "⌫"
        case 0x09: s += "⇥"
        case 0x0D: s += "↩"
        case UInt32(NSUpArrowFunctionKey): s += "↑"
        case UInt32(NSDownArrowFunctionKey): s += "↓"
        case UInt32(NSLeftArrowFunctionKey): s += "←"
        case UInt32(NSRightArrowFunctionKey): s += "→"
        default: s += key.uppercased()
        }
        return s
    }
}

/// 명령 메뉴 (⌘K): 창 위에 뜨는 판. 입력 칸 하나와 줄 목록. ↑↓로 고르고 Return이면 연다 (⌥Return 옆 칸, ⌘Return 새 탭), Esc나 판 밖을 누르면 닫는다.
/// 입력 칸에는 설명 글자를 넣지 않는다 (돋보기와 손쉬운 사용 이름으로 뜻을 전한다)
final class CommandMenuController {
    /// 친 글자에 맞는 줄들 (창이 만든다)
    var source: ((String) -> [CommandItem])?
    /// 고른 줄을 연다 (판은 먼저 닫힌다)
    var onRun: ((CommandItem, CommandOpen) -> Void)?
    /// 닫혔다 (키보드를 칸으로 돌려준다)
    var onClose: (() -> Void)?
    /// 고른 줄을 치운다 (탭 닫기, 고정 풀기, 즐겨찾기·최근 위치에서 빼기). 판은 열린 채로 줄을 다시 채운다
    var onRemove: ((CommandItem) -> Void)?
    /// 열기 직전 (칸에 키보드가 있을 때): 쓸 수 있는 명령을 이때 모은다
    var onWillOpen: (() -> Void)?

    private(set) var view: CommandMenuView?
    var isOpen: Bool { view != nil }

    func toggle(in window: NSWindow?) {
        if isOpen { close() } else { open(in: window) }
    }

    func open(in window: NSWindow?) {
        guard view == nil, let host = window?.contentView else { return }
        onWillOpen?()
        let v = CommandMenuView(frame: host.bounds)
        v.autoresizingMask = [.width, .height]
        v.onText = { [weak self] t in self?.fill(t) }
        v.onRun = { [weak self] item, place in self?.run(item, place) }
        v.onClose = { [weak self] in self?.close() }
        v.onRemove = { [weak self] item in self?.remove(item) }
        host.addSubview(v)
        view = v
        fill("")
        window?.makeFirstResponder(v.field)
    }

    func close() {
        guard let v = view else { return }
        view = nil
        v.removeFromSuperview()
        onClose?()
    }

    private func fill(_ typed: String) {
        view?.show(CommandList.rows(source?(typed) ?? []))
    }

    private func run(_ item: CommandItem, _ place: CommandOpen) {
        close()
        onRun?(item, place)
    }

    /// 줄을 치우고, 친 글자 그대로 다시 채운다. 고른 줄은 같은 자리에 둔다 (이어서 치울 수 있게)
    private func remove(_ item: CommandItem) {
        guard let v = view, item.remove != nil else { return }
        let at = v.hot
        onRemove?(item)
        v.show(CommandList.rows(source?(v.field.stringValue) ?? []), hot: at)
    }
}

/// 판과 그 뒤의 누르는 자리 (창 내용 전체를 덮는다)
final class CommandMenuView: NSView, NSTextFieldDelegate, NSTableViewDataSource, NSTableViewDelegate {
    var onText: ((String) -> Void)?
    var onRun: ((CommandItem, CommandOpen) -> Void)?
    var onClose: (() -> Void)?
    var onRemove: ((CommandItem) -> Void)?

    static let width: CGFloat = 600  // 시안 .palette
    static let listMax: CGFloat = 380  // 시안 .pal-list
    static let headH: CGFloat = Tok.spM + TypeStyle.label.line + Tok.spXS

    let field = NSTextField()
    private let lift = NSView()
    private let card = NSVisualEffectView()
    private let glass = NSImageView()
    private let line = HairlineView()
    private let table = CommandTable()
    private let scroll = NSScrollView()
    private let empty = NSTextField(labelWithString: "맞는 것이 없어요")
    private(set) var rows: [CommandRow] = []
    private(set) var hot = -1

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityRole(.group)
        setAccessibilityLabel("명령 메뉴")

        lift.wantsLayer = true
        lift.shadow = NSShadow()
        lift.layer?.shadowColor = NSColor.black.cgColor
        lift.layer?.shadowOpacity = 0.26
        lift.layer?.shadowRadius = 30
        lift.layer?.shadowOffset = CGSize(width: 0, height: -12)
        card.material = .menu
        card.blendingMode = .withinWindow
        card.state = .active
        card.wantsLayer = true
        card.layer?.cornerRadius = Tok.rCard
        card.layer?.masksToBounds = true
        card.layer?.borderWidth = 0.5
        addSubview(lift)
        lift.addSubview(card)

        glass.image = Icons.image("search")
        glass.contentTintColor = Pal.dim
        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.font = .systemFont(ofSize: 15)
        field.textColor = Pal.text
        field.placeholderString = ""
        field.lineBreakMode = .byTruncatingTail
        field.cell?.usesSingleLineMode = true
        field.delegate = self
        field.setAccessibilityLabel("폴더나 명령 찾기")

        let col = NSTableColumn(identifier: .init("row"))
        col.resizingMask = .autoresizingMask
        table.addTableColumn(col)
        table.headerView = nil
        table.style = .plain
        table.intercellSpacing = .zero
        table.backgroundColor = .clear
        table.selectionHighlightStyle = .none
        table.refusesFirstResponder = true
        table.focusRingType = .none
        table.dataSource = self
        table.delegate = self
        table.columnAutoresizingStyle = .uniformColumnAutoresizingStyle
        table.onClick = { [weak self] row, point in self?.clicked(row, point) }
        table.onHover = { [weak self] row in self?.setHot(row) }
        table.setAccessibilityLabel("갈 곳과 명령")
        scroll.documentView = table
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.automaticallyAdjustsContentInsets = false
        scroll.contentInsets = NSEdgeInsets(top: 0, left: 0, bottom: Tok.spS, right: 0)
        empty.font = TypeStyle.small.font
        empty.textColor = Pal.dim
        empty.isHidden = true

        for v in [glass, field, line, scroll, empty] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            card.addSubview(v)
        }
        NSLayoutConstraint.activate([
            glass.leadingAnchor.constraint(equalTo: card.leadingAnchor, constant: Tok.spL),
            glass.centerYAnchor.constraint(equalTo: card.topAnchor, constant: Tok.bar / 2),
            glass.widthAnchor.constraint(equalToConstant: Tok.icon + 2),
            field.leadingAnchor.constraint(equalTo: glass.trailingAnchor, constant: Tok.spM),
            field.trailingAnchor.constraint(equalTo: card.trailingAnchor, constant: -Tok.spL),
            field.centerYAnchor.constraint(equalTo: glass.centerYAnchor),
            line.topAnchor.constraint(equalTo: card.topAnchor, constant: Tok.bar),
            line.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            line.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            line.heightAnchor.constraint(equalToConstant: 1),
            scroll.topAnchor.constraint(equalTo: line.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: card.bottomAnchor),
            empty.leadingAnchor.constraint(equalTo: card.leadingAnchor, constant: Tok.spL),
            empty.topAnchor.constraint(equalTo: line.bottomAnchor, constant: Tok.spL),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        effectiveAppearance.performAsCurrentDrawingAppearance { card.layer?.borderColor = Pal.sepStrong.cgColor }
    }

    /// 판 자리: 가운데, 위에서 16% (시안). 높이는 줄 수를 따른다
    override func layout() {
        super.layout()
        let w = min(Self.width, bounds.width - 2 * Tok.spXL)
        let content = rows.reduce(CGFloat(0)) { $0 + height($1) } + Tok.spS
        let list = rows.isEmpty ? Tok.spL * 2 + TypeStyle.small.line : min(Self.listMax, content)
        let h = min(Tok.bar + 1 + list, bounds.height - 2 * Tok.spXL)
        let top = min((bounds.height * 0.16).rounded(), max(Tok.spXL, bounds.height - h - Tok.spXL))
        lift.frame = NSRect(x: ((bounds.width - w) / 2).rounded(), y: top, width: w, height: h)
        card.frame = lift.bounds
        effectiveAppearance.performAsCurrentDrawingAppearance { card.layer?.borderColor = Pal.sepStrong.cgColor }
    }

    private func height(_ row: CommandRow) -> CGFloat {
        if case .head = row { return Self.headH }
        return Tok.row
    }

    /// 줄을 바꿔 보인다. 고른 줄은 첫 줄로 (keep을 주면 그 자리나 그 가까운 줄로: 줄을 치운 뒤)
    func show(_ r: [CommandRow], hot keep: Int? = nil) {
        rows = r
        if let keep {
            let at = min(keep, rows.count - 1)
            hot = firstItem(from: at, step: 1) ?? firstItem(from: at, step: -1) ?? -1
        } else {
            hot = firstItem(from: 0, step: 1) ?? -1
        }
        table.reloadData()
        empty.isHidden = !rows.isEmpty
        scroll.isHidden = rows.isEmpty
        needsLayout = true
        if hot >= 0 { table.scrollRowToVisible(keep == nil ? 0 : hot) }
    }

    private func isItem(_ i: Int) -> Bool {
        guard rows.indices.contains(i) else { return false }
        if case .item = rows[i] { return true }
        return false
    }

    private func firstItem(from: Int, step: Int) -> Int? {
        var i = from
        while rows.indices.contains(i) {
            if isItem(i) { return i }
            i += step
        }
        return nil
    }

    private func setHot(_ i: Int) {
        guard isItem(i), i != hot else { return }
        hot = i
        table.enumerateAvailableRowViews { row, k in
            (row as? CommandRowView)?.isHot = k == hot
            (row.view(atColumn: 0) as? CommandCell)?.restyle(hot: k == hot)
        }
        // 첫 줄을 고르면 그 위의 묶음 이름까지 보이게
        table.scrollRowToVisible(i > 0 && !isItem(i - 1) ? i - 1 : i)
        table.scrollRowToVisible(i)
        if table.selectedRow != i { table.selectRowIndexes([i], byExtendingSelection: false) }
    }

    /// ↑↓: 끝에서 반대쪽 끝으로 넘어간다 (공용 코드의 cmd_step과 같다)
    private func move(_ d: Int) {
        guard hot >= 0 else { return }
        if let next = firstItem(from: hot + d, step: d) {
            setHot(next)
        } else if let wrap = d > 0 ? firstItem(from: 0, step: 1) : firstItem(from: rows.count - 1, step: -1) {
            setHot(wrap)
        }
    }

    /// Page Up/Down: 끝에서 멈춘다
    private func page(_ d: Int) {
        guard hot >= 0 else { return }
        let target = max(0, min(rows.count - 1, hot + d * 11))
        if let i = firstItem(from: target, step: d) ?? firstItem(from: target, step: -d) { setHot(i) }
    }

    private func run(_ place: CommandOpen) {
        guard rows.indices.contains(hot), case .item(let item) = rows[hot] else { NSSound.beep(); return }
        onRun?(item, place)
    }

    private func clicked(_ row: Int, _ point: NSPoint) {
        guard isItem(row) else { return }
        setHot(row)
        // 고른 줄의 ×를 누르면 열지 않고 치운다
        if let cell = table.view(atColumn: 0, row: row, makeIfNecessary: false) as? CommandCell, cell.closeFrame(in: table).contains(point) {
            removeHot()
            return
        }
        run(.here)
    }

    /// 고른 줄을 치운다 (탭 닫기, 고정 풀기 …). 치울 수 없는 줄이면 false
    @discardableResult
    private func removeHot() -> Bool {
        guard rows.indices.contains(hot), case .item(let item) = rows[hot], item.remove != nil else { return false }
        onRemove?(item)
        return true
    }

    // 판 밖을 누르면 닫는다. 판 안의 빈 곳은 그대로 둔다
    override func mouseDown(with event: NSEvent) {
        if !lift.frame.contains(convert(event.locationInWindow, from: nil)) { onClose?() }
    }

    override func rightMouseDown(with event: NSEvent) {}
    override func scrollWheel(with event: NSEvent) {}

    // ⌘Return은 입력 칸까지 오지 않는다: 여기서 받는다
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let mods = event.modifierFlags.intersection([.command, .option, .control, .shift])
        if event.keyCode == 36 || event.keyCode == 76, mods == .command {
            run(.newTab)
            return true
        }
        // ⌘⌫: 고른 줄을 치운다. 치울 수 없는 줄이면 입력 칸의 글자를 줄 앞까지 지운다 (메뉴의 '휴지통으로 이동'으로 새지 않게 여기서 끝낸다)
        if event.keyCode == 51, mods == .command {
            if !removeHot() { (field.currentEditor() as? NSTextView)?.deleteToBeginningOfLine(nil) }
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    func controlTextDidChange(_ obj: Notification) { onText?(field.stringValue) }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
        switch sel {
        case #selector(NSResponder.moveDown(_:)): move(1)
        case #selector(NSResponder.moveUp(_:)): move(-1)
        case #selector(NSResponder.pageDown(_:)), #selector(NSResponder.scrollPageDown(_:)): page(1)
        case #selector(NSResponder.pageUp(_:)), #selector(NSResponder.scrollPageUp(_:)): page(-1)
        case #selector(NSResponder.insertNewline(_:)):
            let mods = NSApp.currentEvent?.modifierFlags ?? []
            run(mods.contains(.command) ? .newTab : mods.contains(.option) ? .other : .here)
        // ⌥Return
        case #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)): run(.other)
        case #selector(NSResponder.cancelOperation(_:)): onClose?()
        default: return false
        }
        return true
    }

    // ── 표 ──

    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }

    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat { height(rows[row]) }

    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool { isItem(row) }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        let v = CommandRowView()
        v.isHot = row == hot
        return v
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        switch rows[row] {
        case .head(let name):
            let id = NSUserInterfaceItemIdentifier("head")
            let cell = tableView.makeView(withIdentifier: id, owner: nil) as? CommandHeadCell ?? CommandHeadCell(id: id)
            cell.set(name)
            return cell
        case .item(let item):
            let id = NSUserInterfaceItemIdentifier("item")
            let cell = tableView.makeView(withIdentifier: id, owner: nil) as? CommandCell ?? CommandCell(id: id)
            cell.set(item)
            cell.onRemove = { [weak self] in
                guard let self, let r = self.rows.firstIndex(where: { if case .item(let i) = $0 { return i.label == item.label && i.group == item.group && i.sub == item.sub } else { return false } }) else { return }
                self.setHot(r)
                self.removeHot()
            }
            cell.restyle(hot: row == hot)
            return cell
        }
    }

    /// VoiceOver 등이 표의 선택을 옮기면 고른 줄도 따라간다
    func tableViewSelectionDidChange(_ notification: Notification) {
        let r = table.selectedRow
        if r >= 0, r != hot { setHot(r) }
    }

    // ── 확인용 (--selftest) ──

    /// 보이는 줄들: 묶음 이름은 "# 이름", 줄은 이름
    var debugRows: [String] {
        rows.map {
            switch $0 {
            case .head(let h): return "# " + h
            case .item(let i): return i.label
            }
        }
    }
    var debugHot: CommandItem? {
        guard rows.indices.contains(hot), case .item(let i) = rows[hot] else { return nil }
        return i
    }
    var debugCard: NSRect { layoutSubtreeIfNeeded(); return lift.frame }
    /// 줄마다 굵게 보일 글자 (없으면 빈 글)
    var debugMarks: [String: String] {
        var out: [String: String] = [:]
        for case .item(let i) in rows { out[i.label] = i.mark.map { (i.label as NSString).substring(with: $0) } ?? "" }
        return out
    }
    func debugType(_ t: String) {
        field.stringValue = t
        onText?(t)
    }
    func debugPress(_ sel: Selector) {
        guard let editor = field.currentEditor() as? NSTextView else { return }
        _ = control(field, textView: editor, doCommandBy: sel)
    }
    func debugRun(_ place: CommandOpen) { run(place) }
    /// ⌘⌫를 누른 것처럼 (치웠으면 true)
    func debugRemove() -> Bool { removeHot() }
    /// 고른 줄에 ×가 보이는지와 그 이름표
    var debugClose: (shown: Bool, tip: String?) {
        guard hot >= 0, let cell = table.view(atColumn: 0, row: hot, makeIfNecessary: true) as? CommandCell else { return (false, nil) }
        return cell.debugClose
    }
    func debugClickOutside() { onClose?() }
}

/// 줄 목록: 키보드를 가져가지 않는다 (입력 칸에 남는다). 누르면 그 줄을 연다
final class CommandTable: NSTableView {
    /// 누른 줄과 그 자리 (표의 좌표)
    var onClick: ((Int, NSPoint) -> Void)?
    /// 마우스가 올라간 줄: 그 줄을 고른다 (메뉴처럼. 고른 줄에만 ×가 보인다)
    var onHover: ((Int) -> Void)?

    override func mouseDown(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        let row = self.row(at: p)
        if row >= 0 { onClick?(row, p) }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseMoved(with event: NSEvent) {
        let row = self.row(at: convert(event.locationInWindow, from: nil))
        if row >= 0 { onHover?(row) }
    }
}

/// 줄 바탕: 고른 줄은 선택 색, 올리면 옅은 바탕. 옆으로 8 들여 둥글게 (시안 .pal-row)
final class CommandRowView: NSTableRowView {
    var isHot = false { didSet { needsDisplay = true } }

    override func drawBackground(in dirtyRect: NSRect) {
        guard isHot else { return }
        Pal.selFill.setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: Tok.spS, dy: 0), xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
    }

    override func drawSelection(in dirtyRect: NSRect) {}
}

/// 묶음 이름 줄
final class CommandHeadCell: NSTableCellView {
    private let name = NSTextField(labelWithString: "")

    init(id: NSUserInterfaceItemIdentifier) {
        super.init(frame: .zero)
        identifier = id
        name.translatesAutoresizingMaskIntoConstraints = false
        addSubview(name)
        NSLayoutConstraint.activate([
            name.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
            name.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -Tok.spXS),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func set(_ text: String) {
        name.attributedStringValue = NSAttributedString(string: text, attributes: TypeStyle.label.attrs(Pal.dim))
    }
}

/// 고를 수 있는 줄: 아이콘 16, 이름, 흐린 덧말(어디에 있는지), 오른쪽에 단축키
final class CommandCell: NSTableCellView {
    private let icon = NSImageView()
    private let name = NSTextField(labelWithString: "")
    private let sub = NSTextField(labelWithString: "")
    private let keys = NSTextField(labelWithString: "")
    /// 고른 줄의 치우기 표시 (×). 치울 수 있는 줄을 골랐을 때만 보인다
    private let close = NSImageView()
    private var keysToEdge: NSLayoutConstraint!
    private var keysToClose: NSLayoutConstraint!
    private var item: CommandItem?
    /// 손쉬운 사용의 동작으로 치운다
    var onRemove: (() -> Void)?

    init(id: NSUserInterfaceItemIdentifier) {
        super.init(frame: .zero)
        identifier = id
        close.image = Icons.image("close", size: 12)
        close.isHidden = true
        keysToEdge = keys.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spL)
        keysToClose = keys.trailingAnchor.constraint(equalTo: close.leadingAnchor, constant: -Tok.spS)
        for v in [icon, name, sub, keys, close] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        name.setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
        name.setContentHuggingPriority(.required, for: .horizontal)
        sub.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        sub.setContentHuggingPriority(.defaultLow, for: .horizontal)
        keys.setContentCompressionResistancePriority(.required, for: .horizontal)
        keys.setContentHuggingPriority(.required, for: .horizontal)
        NSLayoutConstraint.activate([
            icon.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
            icon.centerYAnchor.constraint(equalTo: centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: Tok.icon + 2),
            name.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: Tok.spS),
            name.centerYAnchor.constraint(equalTo: centerYAnchor),
            sub.leadingAnchor.constraint(equalTo: name.trailingAnchor, constant: Tok.spS),
            sub.firstBaselineAnchor.constraint(equalTo: name.firstBaselineAnchor),
            sub.trailingAnchor.constraint(lessThanOrEqualTo: keys.leadingAnchor, constant: -Tok.spS),
            keysToEdge,
            keys.firstBaselineAnchor.constraint(equalTo: name.firstBaselineAnchor),
            close.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spL),
            close.centerYAnchor.constraint(equalTo: centerYAnchor),
            close.widthAnchor.constraint(equalToConstant: 14),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func set(_ i: CommandItem) {
        item = i
        icon.image = i.art
        setAccessibilityLabel([i.label, i.sub, i.keys].filter { !$0.isEmpty }.joined(separator: ", "))
        setAccessibilityCustomActions(i.remove.map { [NSAccessibilityCustomAction(name: $0) { [weak self] in self?.onRemove?(); return true }] })
    }

    /// × 자리 (넉넉하게: 줄의 오른쪽 끝까지). 보이지 않으면 빈 자리
    func closeFrame(in view: NSView) -> NSRect {
        guard !close.isHidden else { return .zero }
        return convert(NSRect(x: close.frame.minX - Tok.spS, y: 0, width: bounds.maxX - close.frame.minX + Tok.spS, height: bounds.height), to: view)
    }

    var debugClose: (shown: Bool, tip: String?) { (!close.isHidden, close.toolTip) }

    func restyle(hot: Bool) {
        guard let i = item else { return }
        let text: NSColor = hot ? Pal.selText : Pal.text
        let dim: NSColor = Pal.dim
        icon.contentTintColor = dim
        let removable = hot && i.remove != nil
        close.isHidden = !removable
        close.contentTintColor = dim
        close.toolTip = i.remove.map { "\($0)  ⌘⌫" }
        close.setAccessibilityLabel(i.remove)
        keysToEdge.isActive = !removable
        keysToClose.isActive = removable
        let label = NSMutableAttributedString(string: i.label, attributes: TypeStyle.body.attrs(text))
        // 맞은 글자는 굵게 (찾기 결과와 같은 표시)
        if let m = i.mark, m.location + m.length <= label.length {
            label.addAttribute(.font, value: NSFont.systemFont(ofSize: TypeStyle.body.size, weight: .semibold), range: m)
        }
        name.attributedStringValue = label
        sub.attributedStringValue = NSAttributedString(string: i.sub, attributes: TypeStyle.small.attrs(dim, truncate: .byTruncatingHead))
        keys.attributedStringValue = NSAttributedString(string: i.keys, attributes: TypeStyle.body.attrs(dim))
    }
}
