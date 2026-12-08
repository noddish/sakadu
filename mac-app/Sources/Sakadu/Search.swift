import AppKit

/// 찾기 (시안 '찾기'): 도구 막대엔 돋보기 아이콘만. 누르거나 ⌘F면 그 자리에서 입력 칸이 펼쳐지고, 결과는 사이드바 자리에 남는다.
/// 입력할 때마다 Rust 색인(SearchIndex)에서 뒷줄로 찾는다. 결과를 둔 채 칸에서 일할 수 있다: 칸을 누르면 키보드만 칸으로 간다.
/// ↑↓로 고르고 Return이면 칸에서 그 자리를 연다 (폴더는 들어가고, 파일은 그 폴더에서 고른다). ⌘Return·두 번 누르면 파일 자체를 연다.
/// Esc는 글자를 지우고, 빈 칸에서 한 번 더 누르면 닫는다.
final class SearchController {
    /// 결과 수 (Windows판과 같다)
    static let limit = 200

    let box = SearchBox()
    let panel = SearchPanel()
    /// 칸에서 그 자리를 연다 / 파일 자체를 연다 (창이 칸에 맡긴다)
    var onReveal: ((SearchHit) -> Void)?
    var onOpenItem: ((SearchHit) -> Void)?
    /// 사이드바 자리에 결과를 보이거나 감춘다
    var onShow: ((Bool) -> Void)?
    /// 시험·창 그림: 홈 대신 훑을 폴더 (러너의 홈을 훑으면 권한 창이 뜬다)
    var roots: [String] = []

    private(set) var index: SearchIndex?
    private(set) var isOpen = false
    private(set) var result: SearchResult?
    private(set) var hot = 0
    private var text = ""
    private var seq = 0

    init() {
        box.onOpen = { [weak self] in self?.open() }
        box.onText = { [weak self] t in self?.textChanged(t) }
        box.onMove = { [weak self] d in self?.move(d) }
        box.onEnter = { [weak self] withCommand in self?.enter(openItem: withCommand) }
        box.onEscape = { [weak self] in self?.escape() }
        box.onEndEmpty = { [weak self] in self?.close() }
        box.onEditing = { [weak self] _ in self?.panel.restyleRows() }
        panel.onClose = { [weak self] in self?.close() }
        panel.onClick = { [weak self] i, twice in
            guard let self else { return }
            hot = i
            panel.hot = i
            if twice { openHit(openItem: true) } else { openHit(openItem: false) }
        }
        panel.isEmphasized = { [weak self] in self?.box.isEditing == true && self?.box.window?.isKeyWindow == true }
    }

    /// 앱이 시작할 때: 전에 검색을 쓴 적이 있으면 미리 훑어 둔다 (색인은 저장하지 않아 시작할 때마다 훑는다)
    func startIfWanted() {
        if SearchIndex.wanted { startIndex() }
    }

    /// 설정 창에서 '앱을 켤 때 미리 모으기'를 바꿨다: 켜면 바로 모으기 시작하고,
    /// 끄면 모아 둔 것을 버린다 (찾기를 열어 둔 동안은 그대로 두고, 다음에 ⌘F를 누르면 다시 모은다)
    func startupIndexingChanged(_ on: Bool) {
        if on {
            startIndex()
        } else if !isOpen {
            index = nil
        }
    }

    /// 확인용
    var debugHasIndex: Bool { index != nil }

    private func startIndex() {
        guard index == nil else { return }
        let idx = SearchIndex(roots: roots) { [weak self] in
            Task { @MainActor in self?.indexChanged() }
        }
        index = idx
        panel.scope = Self.scopeText(idx.roots)
        panel.status = idx.status
        if roots.isEmpty { SearchIndex.remember() }
    }

    // ── 열고 닫기 ──

    /// ⌘F, 돋보기: 입력 칸을 펼치고 결과 자리를 보인다. 이미 열려 있으면 입력 칸에 키보드를 주고 글자를 고른다
    func open() {
        startIndex()
        if !isOpen {
            isOpen = true
            panel.show(query: text, result: result, ready: index?.status.ready ?? false)
            onShow?(true)
        }
        box.expand()
    }

    func close() {
        guard isOpen else { return }
        isOpen = false
        text = ""
        result = nil
        seq += 1
        box.clear()
        onShow?(false)
    }

    // ── 입력 ──

    private func textChanged(_ t: String) {
        text = t
        if !isOpen { open() }
        ask()
    }

    /// 지금 검색어로 찾는다 (뒷줄). 늦게 온 옛 결과는 버린다
    private func ask() {
        seq += 1
        let my = seq
        let q = text
        guard let idx = index, !q.trimmingCharacters(in: .whitespaces).isEmpty else {
            result = nil
            hot = 0
            panel.show(query: q, result: nil, ready: index?.status.ready ?? false)
            return
        }
        let limit = Self.limit
        Task.detached(priority: .userInitiated) { [weak self] in
            let r = idx.find(q, limit: limit)
            await self?.received(r, seq: my)
        }
    }

    private func received(_ r: SearchResult, seq my: Int) {
        guard my == seq, isOpen else { return }
        // 같은 검색어를 다시 찾은 것이면 (색인이 바뀌어서) 고른 줄을 그대로 둔다
        let same = result?.query == r.query
        let keep = same ? result.flatMap { old in old.hits.indices.contains(hot) ? old.hits[hot] : nil } : nil
        result = r
        hot = keep.flatMap { k in r.hits.firstIndex(of: k) } ?? 0
        panel.status = index?.status ?? SearchStatus()
        panel.show(query: text, result: r, ready: panel.status.ready, hot: hot)
    }

    /// 색인이 바뀌었다 (훑는 중이면 0.25초마다): 상태를 고치고 같은 검색어로 다시 찾는다
    private func indexChanged() {
        guard let idx = index else { return }
        panel.status = idx.status
        guard isOpen else { return }
        if text.trimmingCharacters(in: .whitespaces).isEmpty {
            panel.show(query: text, result: nil, ready: panel.status.ready)
        } else {
            ask()
        }
    }

    private func move(_ d: Int) {
        guard let r = result, !r.hits.isEmpty else { return }
        hot = max(0, min(r.hits.count - 1, hot + d))
        panel.hot = hot
    }

    private func enter(openItem: Bool) {
        openHit(openItem: openItem)
    }

    private func openHit(openItem: Bool) {
        guard let r = result, r.hits.indices.contains(hot) else { NSSound.beep(); return }
        let hit = r.hits[hot]
        if openItem { onOpenItem?(hit) } else { onReveal?(hit) }
    }

    /// Esc: 글자가 있으면 지우고, 비어 있으면 닫는다
    private func escape() {
        if text.isEmpty {
            close()
        } else {
            box.clear(keepOpen: true)
            textChanged("")
        }
    }

    /// 찾는 곳 (아래 줄): 홈 · 응용 프로그램 · 더한 폴더
    static func scopeText(_ roots: [String]) -> String {
        var names: [String] = []
        for r in roots {
            let name: String
            if r == "/Applications" || r == "/System/Applications" { name = Fmt.displayName("/Applications") }
            else if r.hasSuffix("/com~apple~CloudDocs") { name = "iCloud Drive" }
            else { name = Fmt.displayName(r) }
            if !names.contains(name) { names.append(name) }
        }
        return "찾는 곳: " + names.joined(separator: " · ")
    }
}

// ── 도구 막대의 찾기 칸 ──

/// 평소엔 돋보기 아이콘만. 누르거나 ⌘F면 그 자리에서 입력 칸이 펼쳐지고, 비운 채로 벗어나면 다시 접힌다.
/// 칸 안에 설명 글자를 넣지 않는다 (돋보기와 이름표로 뜻을 전한다)
final class SearchBox: NSView, NSSearchFieldDelegate {
    var onOpen: (() -> Void)?
    var onText: ((String) -> Void)?
    var onMove: ((Int) -> Void)?
    var onEnter: ((Bool) -> Void)?
    var onEscape: (() -> Void)?
    var onEndEmpty: (() -> Void)?
    var onEditing: ((Bool) -> Void)?

    private let button = IconButton(symbol: "magnifyingglass", tip: "찾기", key: "⌘F")
    let field = NSSearchField()
    /// 지금 너비 (접힘 32, 펼침 240). 도구 막대는 이 크기(intrinsicContentSize)를 따라 자리를 다시 잡는다
    private var span: CGFloat = Tok.ctrl
    private(set) var expanded = false
    /// 입력 칸에 키보드가 있다 (글자를 치기 전에도)
    var isEditing: Bool {
        guard let editor = window?.firstResponder as? NSTextView else { return false }
        return editor.delegate === field
    }
    static let openWidth: CGFloat = 240

    override init(frame: NSRect) {
        super.init(frame: frame)
        translatesAutoresizingMaskIntoConstraints = false
        button.target = self
        button.action = #selector(expandClicked)
        // 도구 막대의 다른 단추처럼 시스템 이름표를 쓴다
        button.toolTip = "찾기  ⌘F"
        field.translatesAutoresizingMaskIntoConstraints = false
        // 빈 칸에 시스템이 넣는 "검색" 글자도 넣지 않는다 (nil이면 시스템 글자가 보인다)
        field.placeholderString = ""
        field.delegate = self
        field.isHidden = true
        field.sendsSearchStringImmediately = true
        field.target = self
        field.action = #selector(fieldAction)
        field.setAccessibilityLabel("디스크 전체에서 이름으로 찾기")
        addSubview(button)
        addSubview(field)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        NSLayoutConstraint.activate([
            button.centerYAnchor.constraint(equalTo: centerYAnchor),
            button.trailingAnchor.constraint(equalTo: trailingAnchor),
            field.leadingAnchor.constraint(equalTo: leadingAnchor),
            field.trailingAnchor.constraint(equalTo: trailingAnchor),
            field.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    var text: String { field.stringValue }

    @objc private func expandClicked() { onOpen?() }

    /// 입력 칸을 펼치고 키보드를 준다 (이미 펼쳐져 있으면 글자를 고른다)
    func expand() {
        if !expanded {
            expanded = true
            button.isHidden = true
            field.isHidden = false
            resize(Self.openWidth)
        }
        window?.makeFirstResponder(field)
        field.currentEditor()?.selectAll(nil)
        onEditing?(true)
    }

    func collapse() {
        guard expanded else { return }
        expanded = false
        field.isHidden = true
        button.isHidden = false
        resize(Tok.ctrl)
    }

    override var intrinsicContentSize: NSSize { NSSize(width: span, height: Tok.ctrl) }

    private func resize(_ w: CGFloat) {
        span = w
        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion ? 0 : 0.18
            ctx.allowsImplicitAnimation = true
            invalidateIntrinsicContentSize()
            window?.contentView?.superview?.layoutSubtreeIfNeeded()
        }
    }

    /// 글자를 지운다. keepOpen이 아니면 칸도 접는다
    func clear(keepOpen: Bool = false) {
        field.stringValue = ""
        if !keepOpen {
            if window?.firstResponder === field.currentEditor() { window?.makeFirstResponder(nil) }
            collapse()
        }
    }

    // 입력 칸 안의 지우기 단추도 여기로 온다
    @objc private func fieldAction() { onText?(field.stringValue) }

    func controlTextDidChange(_ obj: Notification) { onText?(field.stringValue) }

    func controlTextDidEndEditing(_ obj: Notification) {
        onEditing?(false)
        // 비운 채로 벗어나면 접고 결과 자리도 닫는다. 글자가 있으면 결과를 남긴다
        if field.stringValue.isEmpty {
            collapse()
            onEndEmpty?()
        }
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
        switch sel {
        case #selector(NSResponder.moveDown(_:)): onMove?(1)
        case #selector(NSResponder.moveUp(_:)): onMove?(-1)
        case #selector(NSResponder.insertNewline(_:)):
            onEnter?(NSApp.currentEvent?.modifierFlags.contains(.command) == true)
        case #selector(NSResponder.cancelOperation(_:)): onEscape?()
        default: return false
        }
        return true
    }
}

// ── 사이드바 자리의 결과 ──

/// 결과 자리: 머리(결과 수, 닫기), 결과 목록(44pt 줄: 아이콘, 이름, 위 폴더), 아래 줄(찾는 곳, 걸린 시간 또는 훑는 중)
final class SearchPanel: NSView, NSTableViewDataSource, NSTableViewDelegate {
    var onClose: (() -> Void)?
    var onClick: ((Int, Bool) -> Void)?
    var isEmphasized: (() -> Bool)?
    var scope = "" { didSet { scopeLabel.stringValue = scope } }
    var status = SearchStatus() { didSet { refreshFoot() } }
    var hot = 0 {
        didSet {
            restyleRows()
            if hits.indices.contains(hot) {
                table.scrollRowToVisible(hot)
                // 그리기는 그대로 두고, 표의 선택도 맞춘다: VoiceOver가 고른 줄을 읽는다
                if table.selectedRow != hot { table.selectRowIndexes([hot], byExtendingSelection: false) }
            }
        }
    }

    private(set) var hits: [SearchHit] = []
    private var query = ""
    private var micros: UInt64 = 0
    private let head = NSTextField(labelWithString: "")
    private let closeButton = IconButton(symbol: "xmark", tip: "닫기", key: "Esc", size: CGSize(width: 24, height: 24), pointSize: 12, radius: Tok.rRow)
    private let table = SearchTable()
    private let scroll = NSScrollView()
    private let help = NSTextField(wrappingLabelWithString: "")
    private let foot = NSView()
    private let scopeLabel = NSTextField(labelWithString: "")
    private let timeLabel = NSTextField(labelWithString: "")
    private let spinner = NSProgressIndicator()
    static let rowH = Tok.head

    override init(frame: NSRect) {
        super.init(frame: frame)
        translatesAutoresizingMaskIntoConstraints = false
        setAccessibilityLabel("찾은 결과")

        head.font = TypeStyle.label.font
        head.textColor = Pal.dim
        head.lineBreakMode = .byTruncatingTail
        head.setContentHuggingPriority(.required, for: .horizontal)
        head.setContentCompressionResistancePriority(.required, for: .horizontal)
        closeButton.target = self
        closeButton.action = #selector(closeClicked)

        let col = NSTableColumn(identifier: .init("hit"))
        col.resizingMask = .autoresizingMask
        table.addTableColumn(col)
        table.headerView = nil
        table.style = .plain
        table.rowHeight = Self.rowH
        table.intercellSpacing = .zero
        table.backgroundColor = .clear
        table.selectionHighlightStyle = .none
        table.refusesFirstResponder = true
        table.focusRingType = .none
        table.dataSource = self
        table.delegate = self
        table.columnAutoresizingStyle = .uniformColumnAutoresizingStyle
        table.onClick = { [weak self] row, twice in self?.onClick?(row, twice) }
        table.setAccessibilityLabel("찾은 결과 목록")
        scroll.documentView = table
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.automaticallyAdjustsContentInsets = false
        scroll.contentInsets = NSEdgeInsets(top: 0, left: 0, bottom: Tok.spS, right: 0)

        help.isSelectable = false

        let line = HairlineView()
        scopeLabel.font = TypeStyle.small.font
        scopeLabel.textColor = Pal.dim
        scopeLabel.lineBreakMode = .byTruncatingTail
        scopeLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        timeLabel.font = .monospacedDigitSystemFont(ofSize: TypeStyle.small.size, weight: .regular)
        timeLabel.textColor = Pal.dim
        timeLabel.setContentCompressionResistancePriority(.required, for: .horizontal)
        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false
        spinner.setAccessibilityLabel("이름을 모으는 중")

        for v in [head, closeButton, scroll, help, foot, line, scopeLabel, timeLabel, spinner] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
        }
        addSubview(head)
        addSubview(closeButton)
        addSubview(scroll)
        addSubview(help)
        addSubview(foot)
        foot.addSubview(line)
        // 찾는 곳은 결과 수 옆 머리 줄에 둔다: 맨 아래에 있으면 결과가 어디서 나왔는지 놓치기 쉽다
        addSubview(scopeLabel)
        foot.addSubview(timeLabel)
        foot.addSubview(spinner)
        NSLayoutConstraint.activate([
            closeButton.topAnchor.constraint(equalTo: topAnchor, constant: Tok.spXS),
            closeButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spS),
            head.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
            head.centerYAnchor.constraint(equalTo: closeButton.centerYAnchor),
            scopeLabel.leadingAnchor.constraint(equalTo: head.trailingAnchor, constant: Tok.spS),
            scopeLabel.trailingAnchor.constraint(lessThanOrEqualTo: closeButton.leadingAnchor, constant: -Tok.spS),
            scopeLabel.firstBaselineAnchor.constraint(equalTo: head.firstBaselineAnchor),

            scroll.topAnchor.constraint(equalTo: closeButton.bottomAnchor, constant: Tok.spXS),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: foot.topAnchor),

            help.topAnchor.constraint(equalTo: closeButton.bottomAnchor, constant: Tok.spS),
            help.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
            help.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spL),

            foot.leadingAnchor.constraint(equalTo: leadingAnchor),
            foot.trailingAnchor.constraint(equalTo: trailingAnchor),
            foot.bottomAnchor.constraint(equalTo: bottomAnchor),
            foot.heightAnchor.constraint(equalToConstant: Tok.spS + TypeStyle.small.line + Tok.spM),
            line.topAnchor.constraint(equalTo: foot.topAnchor),
            line.leadingAnchor.constraint(equalTo: foot.leadingAnchor),
            line.trailingAnchor.constraint(equalTo: foot.trailingAnchor),
            line.heightAnchor.constraint(equalToConstant: 1),
            timeLabel.trailingAnchor.constraint(equalTo: foot.trailingAnchor, constant: -Tok.spL),
            timeLabel.topAnchor.constraint(equalTo: foot.topAnchor, constant: Tok.spS),
            spinner.centerYAnchor.constraint(equalTo: timeLabel.centerYAnchor),
            spinner.trailingAnchor.constraint(equalTo: timeLabel.leadingAnchor, constant: -Tok.spXS),
            spinner.leadingAnchor.constraint(greaterThanOrEqualTo: foot.leadingAnchor, constant: Tok.spL),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    @objc private func closeClicked() { onClose?() }

    /// 검색어와 결과를 보인다. 결과가 없으면 안내 글 (검색어가 없을 때, 맞는 것이 없을 때, 아직 모으는 중일 때)
    func show(query q: String, result: SearchResult?, ready: Bool, hot h: Int = 0) {
        query = q
        hits = result?.hits ?? []
        micros = result?.micros ?? 0
        let empty = q.trimmingCharacters(in: .whitespaces).isEmpty
        if empty {
            head.stringValue = "디스크 전체에서 찾기"
        } else {
            let total = result?.total ?? 0
            head.stringValue = "결과 \(total.formatted())개"
        }
        table.reloadData()
        scroll.isHidden = hits.isEmpty
        help.isHidden = !hits.isEmpty
        if hits.isEmpty { help.attributedStringValue = empty ? Self.helpText() : Self.noneText(q, ready: ready) }
        hot = min(h, max(0, hits.count - 1))
        refreshFoot()
    }

    private func refreshFoot() {
        if status.ready { spinner.stopAnimation(nil) } else { spinner.startAnimation(nil) }
        let showTime = status.ready && !hits.isEmpty
        timeLabel.stringValue = showTime ? (micros < 1000 ? "1ms 안" : "\(Int((Double(micros) / 1000).rounded()))ms") : ""
    }

    /// 검색어가 없을 때의 안내 (시안 res-help). 이 색인이 하는 것만 적는다
    static func helpText() -> NSAttributedString {
        let s = NSMutableAttributedString()
        let p = NSMutableParagraphStyle()
        p.lineSpacing = TypeStyle.small.line - TypeStyle.small.size - 2
        p.paragraphSpacing = Tok.spM
        let plain: [NSAttributedString.Key: Any] = [.font: TypeStyle.small.font, .foregroundColor: Pal.dim, .paragraphStyle: p]
        let code: [NSAttributedString.Key: Any] = [.font: TypeStyle.mono.font, .foregroundColor: Pal.text, .backgroundColor: Pal.hover, .paragraphStyle: p]
        s.append(NSAttributedString(string: "몇 글자만 치면 바로 나와요. 결과는 여기 남아서 하나씩 열어 볼 수 있어요.\n", attributes: plain))
        let rows: [(String, String)] = [("견적 2026", "띄어 쓰면 모두 포함"), ("견적 | 계약서", "둘 중 하나"), ("사진/", "끝에 /를 붙이면 경로로")]
        for (k, (c, t)) in rows.enumerated() {
            s.append(NSAttributedString(string: "\u{2009}\(c)\u{2009}", attributes: code))
            s.append(NSAttributedString(string: " \(t)" + (k < rows.count - 1 ? "\u{2028}" : ""), attributes: plain))
        }
        return s
    }

    static func noneText(_ q: String, ready: Bool) -> NSAttributedString {
        let text = ready ? "‘\(q.trimmingCharacters(in: .whitespaces))’와 맞는 이름이 없어요." : "아직 이름을 모으는 중이에요. 찾는 대로 여기에 보여요."
        return NSAttributedString(string: text, attributes: TypeStyle.small.attrs(Pal.dim, truncate: .byWordWrapping))
    }

    func restyleRows() {
        table.enumerateAvailableRowViews { row, i in
            (row as? SearchRowView)?.isHot = i == hot
            (row as? SearchRowView)?.keyFocus = isEmphasized?() ?? false
            row.needsDisplay = true
            if let cell = row.view(atColumn: 0) as? SearchCell { cell.restyle(hot: i == hot, emphasized: isEmphasized?() ?? false) }
        }
    }

    // ── 표 ──

    func numberOfRows(in tableView: NSTableView) -> Int { hits.count }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        let v = SearchRowView()
        v.isHot = row == hot
        v.keyFocus = isEmphasized?() ?? false
        return v
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let id = NSUserInterfaceItemIdentifier("hit")
        let cell = tableView.makeView(withIdentifier: id, owner: nil) as? SearchCell ?? SearchCell(id: id)
        let h = hits[row]
        cell.set(hit: h, marks: SearchIndex.marks(query: query, name: h.name))
        cell.restyle(hot: row == hot, emphasized: isEmphasized?() ?? false)
        return cell
    }

    /// VoiceOver 등이 표의 선택을 옮기면 고른 줄도 따라간다
    func tableViewSelectionDidChange(_ notification: Notification) {
        let r = table.selectedRow
        if r >= 0, r != hot { onClick?(r, false) }
    }

    var debugSelectedRow: Int { table.selectedRow }

    /// 확인용: 보이는 결과 이름들 (--selftest)
    var debugNames: [String] { hits.map(\.name) }
    var debugHead: String { head.stringValue }
    /// 확인용: 찾는 곳이 머리 줄(결과 수 옆)에 있는지
    var debugScopeInHead: Bool { layoutSubtreeIfNeeded(); return !scopeLabel.stringValue.isEmpty && abs(scopeLabel.frame.midY - head.frame.midY) < 4 }
}

/// 결과 목록: 키보드를 가져가지 않는다 (입력 칸에 남는다). 누르면 그 줄, 두 번 누르면 연다
final class SearchTable: NSTableView {
    var onClick: ((Int, Bool) -> Void)?

    override func mouseDown(with event: NSEvent) {
        let row = self.row(at: convert(event.locationInWindow, from: nil))
        guard row >= 0 else { return }
        onClick?(row, event.clickCount == 2)
    }
}

/// 결과 줄 바탕: 고른 줄은 선택 색(입력 칸에 키보드가 있으면 진하게, 아니면 회색), 올리면 옅은 바탕. 옆으로 8 들여 둥글게
final class SearchRowView: NSTableRowView {
    var isHot = false { didSet { needsDisplay = true } }
    var keyFocus = false { didSet { needsDisplay = true } }
    private var hover = false { didSet { needsDisplay = true } }
    private var tracking: NSTrackingArea?

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let t = tracking { removeTrackingArea(t) }
        let t = NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self)
        addTrackingArea(t)
        tracking = t
    }

    override func mouseEntered(with event: NSEvent) { hover = true }
    override func mouseExited(with event: NSEvent) { hover = false }

    override func drawBackground(in dirtyRect: NSRect) {
        let r = bounds.insetBy(dx: Tok.spS, dy: 0)
        let color: NSColor? = isHot ? (keyFocus ? Pal.selFill : .unemphasizedSelectedContentBackgroundColor) : (hover ? Pal.hover : nil)
        guard let color else { return }
        color.setFill()
        NSBezierPath(roundedRect: r, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
    }

    override func drawSelection(in dirtyRect: NSRect) {}
}

/// 결과 한 줄: 아이콘 24, 이름(맞은 곳은 굵게), 그 아래 위 폴더
final class SearchCell: NSTableCellView {
    private let icon = NSImageView()
    private let name = NSTextField(labelWithString: "")
    private let place = NSTextField(labelWithString: "")
    private var hit: SearchHit?
    private var marks: [NSRange] = []

    init(id: NSUserInterfaceItemIdentifier) {
        super.init(frame: .zero)
        identifier = id
        icon.imageScaling = .scaleProportionallyUpOrDown
        for v in [icon, name, place] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        name.lineBreakMode = .byTruncatingMiddle
        place.lineBreakMode = .byTruncatingHead
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        place.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        NSLayoutConstraint.activate([
            icon.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
            icon.centerYAnchor.constraint(equalTo: centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: Tok.spXL),
            icon.heightAnchor.constraint(equalToConstant: Tok.spXL),
            name.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: Tok.spS),
            name.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Tok.spL),
            name.bottomAnchor.constraint(equalTo: centerYAnchor, constant: 1),
            place.leadingAnchor.constraint(equalTo: name.leadingAnchor),
            place.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Tok.spL),
            place.topAnchor.constraint(equalTo: centerYAnchor, constant: 1),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func set(hit h: SearchHit, marks m: [NSRange]) {
        hit = h
        marks = m
        icon.image = Kinds.icon(FileItem(name: h.name, path: h.path, size: 0, modified: nil, isDir: h.isDir, isHidden: false, fileID: 0))
        setAccessibilityLabel("\(h.name), \(Fmt.displayPath(h.parent))")
        toolTip = h.path
    }

    func restyle(hot: Bool, emphasized: Bool) {
        guard let h = hit else { return }
        let onFill = hot && emphasized
        let text: NSColor = onFill ? .alternateSelectedControlTextColor : Pal.text
        let dim: NSColor = onFill ? NSColor.alternateSelectedControlTextColor.withAlphaComponent(0.82) : Pal.dim
        let s = NSMutableAttributedString(string: h.name, attributes: TypeStyle.body.attrs(text, truncate: .byTruncatingMiddle))
        let len = (h.name as NSString).length
        for r in marks where r.location + r.length <= len { s.addAttribute(.font, value: TypeStyle.strong.font, range: r) }
        name.attributedStringValue = s
        place.attributedStringValue = NSAttributedString(string: Fmt.displayPath(h.parent), attributes: TypeStyle.small.attrs(dim, truncate: .byTruncatingHead))
    }
}
