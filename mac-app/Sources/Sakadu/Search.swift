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
    /// 결과 줄의 우클릭 메뉴: 새 탭에서 열기, 휴지통으로 이동, 알릴 말 (창이 칸에 맡긴다)
    var onOpenInTab: ((SearchHit) -> Void)?
    var onTrash: ((SearchHit) -> Void)?
    var onNote: ((String) -> Void)?
    /// 사이드바 자리에 결과를 보이거나 감춘다
    var onShow: ((Bool) -> Void)?
    /// 시험·창 그림: 홈 대신 훑을 폴더 (러너의 홈을 훑으면 권한 창이 뜬다)
    var roots: [String] = []
    /// 시험: roots 가운데 맥이 접근을 묻는 폴더로 칠 것 (앱에서는 공용 코드가 정한다: 데스크탑·문서·다운로드, iCloud Drive)
    var asking: [String] = []
    /// 맥의 설정을 여는 길 (시험은 가짜로 바꾼다)
    var openURL: (URL) -> Void = { NSWorkspace.shared.open($0) }
    /// 맥 설정의 '파일 및 폴더' (접근을 거절한 폴더를 다시 허용하는 곳. 예전 시제품과 같은 주소)
    static let privacyURL = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders")!
    /// 지금 칸의 폴더 (창이 준다). 압축 파일 안처럼 디스크의 폴더가 아니면 nil
    var currentFolder: (() -> String?)?
    /// 지금 폴더 아래에서만 찾는다 (⌥⌘F, 머리 줄의 찾는 곳을 눌러 바꾼다). 닫으면 풀린다
    private(set) var narrowed = false
    /// 종류·수정한 날짜로 거르기 (머리 줄의 거르기 단추). 닫으면 풀린다
    private(set) var filter = SearchFilter()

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
        panel.onScope = { [weak self] in self?.toggleNarrow() }
        panel.onFilter = { [weak self] f in self?.setFilter(f) }
        panel.onDenied = { [weak self] in self?.openURL(Self.privacyURL) }
        panel.onClick = { [weak self] i, twice in
            guard let self else { return }
            hot = i
            panel.hot = i
            if twice { openHit(openItem: true) } else { openHit(openItem: false) }
        }
        panel.menuFor = { [weak self] row in self?.menu(row: row) }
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

    /// 설정 창에서 찾을 곳(iCloud Drive, 더 찾을 폴더)을 바꿨다: 모아 둔 이름을 버리고 새 범위로 다시 모은다.
    /// 아직 모으지 않았으면 그대로 둔다 (다음에 모을 때 새 설정을 읽는다)
    func placesChanged() {
        guard index != nil else { return }
        index = nil
        result = nil
        startIndex()
        if isOpen { ask() }
    }

    /// 확인용
    var debugHasIndex: Bool { index != nil }

    private func startIndex() {
        guard index == nil else { return }
        let idx = SearchIndex(roots: roots, asking: asking) { [weak self] in
            Task { @MainActor in self?.indexChanged() }
        }
        index = idx
        refreshScope()
        showStatus()
        if roots.isEmpty { SearchIndex.remember() }
    }

    // ── 열고 닫기 ──

    /// ⌘F, 돋보기: 입력 칸을 펼치고 결과 자리를 보인다. 이미 열려 있으면 입력 칸에 키보드를 주고 글자를 고른다
    func open() {
        startIndex()
        if !isOpen {
            isOpen = true
            refreshScope()
            ask()
            onShow?(true)
        }
        box.expand()
    }

    /// 명령 메뉴의 '디스크에서 찾기': 찾기를 열고 그 글자로 찾는다
    func open(with text: String) {
        open()
        box.field.stringValue = text
        textChanged(text)
    }

    /// ⌥⌘F: 찾기를 열고 지금 폴더로 좁힌다. 이미 좁혀 있으면 푼다
    func openNarrowed() {
        let wasNarrowed = isOpen && narrowed
        open()
        setNarrowed(!wasNarrowed)
    }

    /// 머리 줄의 찾는 곳을 눌렀다
    func toggleNarrow() { setNarrowed(!narrowed) }

    private func setNarrowed(_ on: Bool) {
        guard narrowed != on else { return }
        narrowed = on
        refreshScope()
        if isOpen { ask() }
    }

    /// 거르기를 바꾼다: 같은 검색어로 다시 찾는다
    func setFilter(_ f: SearchFilter) {
        guard filter != f else { return }
        filter = f
        panel.filter = f
        if isOpen { ask() }
    }

    /// 창: 지금 칸이나 그 칸의 폴더가 바뀌었다. 좁혀 찾는 중이면 그 폴더로 다시 찾는다
    func folderChanged() {
        guard isOpen, narrowed else { return }
        refreshScope()
        ask()
    }

    /// 머리 줄의 찾는 곳: 전체면 훑는 곳들, 좁혔으면 지금 폴더
    private func refreshScope() {
        panel.narrowed = narrowed
        if narrowed {
            panel.scope = "찾는 곳: " + (currentFolder?().map { Fmt.displayName($0) } ?? "압축 파일 안")
        } else {
            panel.scope = Self.scopeText(index?.roots ?? [])
        }
    }

    /// 좁힌 폴더가 찾는 곳 밖일 때의 말 (홈의 라이브러리, 다른 디스크, 압축 파일 안)
    static func outsideText(_ folder: String?) -> String {
        guard let folder else { return "압축 파일 안은 찾는 곳이 아니에요. 위의 ‘찾는 곳’을 누르면 전체에서 찾아요." }
        return "이 폴더(\(Fmt.displayName(folder)))는 찾는 곳 밖이에요. 위의 ‘찾는 곳’을 누르면 전체에서 찾아요. 설정(⌘,)에서 찾을 곳에 더할 수도 있어요."
    }

    func close() {
        guard isOpen else { return }
        isOpen = false
        narrowed = false
        filter = SearchFilter()
        panel.filter = filter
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
        // 좁혔으면 지금 폴더 아래만. 그 폴더가 찾는 곳 밖이면 찾지 않고 그렇다고 알린다
        var scope: String?
        var note: String?
        if narrowed, let idx = index {
            if let f = currentFolder?(), idx.covers(f) { scope = f } else { note = Self.outsideText(currentFolder?()) }
        }
        guard let idx = index, note == nil, !q.trimmingCharacters(in: .whitespaces).isEmpty else {
            result = nil
            hot = 0
            panel.show(query: q, result: nil, ready: index?.status.ready ?? false, note: note)
            return
        }
        let limit = Self.limit
        let filter = filter
        Task.detached(priority: .userInitiated) { [weak self] in
            let r = idx.find(q, scope: scope, limit: limit, filter: filter)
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
        showStatus()
        panel.show(query: text, result: r, ready: panel.status.ready, hot: hot)
    }

    /// 색인이 바뀌었다 (훑는 중이면 0.25초마다): 상태를 고치고 같은 검색어로 다시 찾는다
    private func indexChanged() {
        guard index != nil else { return }
        showStatus()
        guard isOpen else { return }
        ask()
    }

    /// 색인의 상태를 결과 자리에 보인다. 읽지 못한 폴더가 있으면 그 목록도 (수가 바뀔 때만 다시 읽는다)
    private func showStatus() {
        let st = index?.status ?? SearchStatus()
        if st.denied != panel.denied.count { panel.denied = st.denied > 0 ? (index?.denied ?? []) : [] }
        panel.status = st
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

    // ── 결과에서 바로 하는 일 ──

    /// 결과 줄의 우클릭 메뉴: 그 줄을 고르고 그 하나에 한다. 휴지통은 실수로 누르지 않게 맨 끝에 둔다 (칸의 메뉴와 같다)
    func menu(row: Int) -> NSMenu? {
        guard let r = result, r.hits.indices.contains(row) else { return nil }
        hot = row
        panel.hot = row
        let hit = r.hits[row]
        let menu = NSMenu()
        menu.autoenablesItems = false
        func add(_ title: String, _ action: Selector) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            menu.addItem(item)
        }
        add("열기", #selector(menuOpen(_:)))
        if !hit.isFolder { add("폴더에서 보기", #selector(menuReveal(_:))) }
        add("새 탭에서 열기", #selector(menuOpenInTab(_:)))
        menu.addItem(.separator())
        add("복사", #selector(menuCopy(_:)))
        add("경로 복사", #selector(menuCopyPath(_:)))
        menu.addItem(.separator())
        add("휴지통으로 이동", #selector(menuTrash(_:)))
        return menu
    }

    private var hotHit: SearchHit? {
        guard let r = result, r.hits.indices.contains(hot) else { return nil }
        return r.hits[hot]
    }

    @objc private func menuOpen(_ sender: Any?) { openHit(openItem: true) }
    @objc private func menuReveal(_ sender: Any?) { openHit(openItem: false) }
    @objc private func menuOpenInTab(_ sender: Any?) { if let h = hotHit { onOpenInTab?(h) } }
    @objc private func menuCopy(_ sender: Any?) { if let h = hotHit { FileClipboard.write([URL(fileURLWithPath: h.path)]) } }
    /// 경로를 글자로 담는다 (말은 칸의 경로 복사와 같다)
    @objc private func menuCopyPath(_ sender: Any?) {
        guard let h = hotHit else { return }
        FileClipboard.writeText(h.path)
        onNote?("경로를 복사했어요: \(h.path)")
    }
    @objc private func menuTrash(_ sender: Any?) { if let h = hotHit { onTrash?(h) } }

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
    /// 찾는 곳을 눌렀다 (전체 ↔ 지금 폴더)
    var onScope: (() -> Void)?
    /// 결과 줄의 우클릭 메뉴
    var menuFor: ((Int) -> NSMenu?)?
    /// 거르기 메뉴에서 골랐다
    var onFilter: ((SearchFilter) -> Void)?
    /// 지금 거르기: 걸러 보는 동안 단추가 켜진 모습이고 이름표에 무엇으로 거르는지 적힌다
    var filter = SearchFilter() { didSet { restyleFilter() } }
    /// 읽지 못한 폴더 줄을 눌렀다 (맥의 설정을 연다)
    var onDenied: (() -> Void)?
    /// 읽지 못한 폴더 가운데 맥이 접근을 묻는 것들: 다 훑은 뒤 아래 줄에 조용히 알린다
    var denied: [String] = [] { didSet { refreshFoot() } }
    var scope = "" { didSet { restyleScope() } }
    /// 지금 폴더로 좁혔다: 찾는 곳을 본문 색으로 보이고, 빈 검색어의 머리 글이 바뀐다
    var narrowed = false { didSet { restyleScope() } }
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
    private let filterButton = IconButton(symbol: "line.3.horizontal.decrease", tip: "거르기", size: CGSize(width: 24, height: 24), pointSize: 12, radius: Tok.rRow)
    private let table = SearchTable()
    private let scroll = NSScrollView()
    private let help = NSTextField(wrappingLabelWithString: "")
    private let foot = NSView()
    private let scopeLabel = NSButton(title: "", target: nil, action: nil)
    private var note: String?
    private let deniedButton = NSButton(title: "", target: nil, action: nil)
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
        filterButton.target = self
        filterButton.action = #selector(filterClicked)
        filterButton.setAccessibilityLabel("거르기")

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
        table.menuFor = { [weak self] row in self?.menuFor?(row) }
        // 결과 줄을 끌면 그 파일을 끈다 (칸·탭·사이드바의 폴더나 다른 앱에 놓는다)
        table.dragURL = { [weak self] row in
            guard let self, hits.indices.contains(row) else { return nil }
            return URL(fileURLWithPath: hits[row].path)
        }
        table.setAccessibilityLabel("찾은 결과 목록")
        scroll.documentView = table
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.automaticallyAdjustsContentInsets = false
        scroll.contentInsets = NSEdgeInsets(top: 0, left: 0, bottom: Tok.spS, right: 0)

        help.isSelectable = false

        let line = HairlineView()
        // 찾는 곳은 누르면 전체와 지금 폴더 사이를 오간다 (테두리 없는 단추: 글자가 곧 지금 상태다)
        scopeLabel.isBordered = false
        scopeLabel.setButtonType(.momentaryChange)
        scopeLabel.focusRingType = .none
        scopeLabel.refusesFirstResponder = true
        scopeLabel.lineBreakMode = .byTruncatingTail
        scopeLabel.target = self
        scopeLabel.action = #selector(scopeClicked)
        scopeLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        timeLabel.font = .monospacedDigitSystemFont(ofSize: TypeStyle.small.size, weight: .regular)
        timeLabel.textColor = Pal.dim
        timeLabel.setContentCompressionResistancePriority(.required, for: .horizontal)
        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false
        spinner.setAccessibilityLabel("이름을 모으는 중")

        deniedButton.isBordered = false
        deniedButton.setButtonType(.momentaryChange)
        deniedButton.focusRingType = .none
        deniedButton.refusesFirstResponder = true
        deniedButton.lineBreakMode = .byTruncatingTail
        deniedButton.target = self
        deniedButton.action = #selector(deniedClicked)
        deniedButton.isHidden = true
        deniedButton.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        for v in [filterButton, head, closeButton, scroll, help, foot, line, scopeLabel, timeLabel, spinner, deniedButton] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
        }
        addSubview(head)
        addSubview(closeButton)
        addSubview(filterButton)
        addSubview(scroll)
        addSubview(help)
        addSubview(foot)
        foot.addSubview(line)
        // 찾는 곳은 결과 수 옆 머리 줄에 둔다: 맨 아래에 있으면 결과가 어디서 나왔는지 놓치기 쉽다
        addSubview(scopeLabel)
        foot.addSubview(timeLabel)
        foot.addSubview(spinner)
        foot.addSubview(deniedButton)
        NSLayoutConstraint.activate([
            closeButton.topAnchor.constraint(equalTo: topAnchor, constant: Tok.spXS),
            closeButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spS),
            head.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
            head.centerYAnchor.constraint(equalTo: closeButton.centerYAnchor),
            scopeLabel.leadingAnchor.constraint(equalTo: head.trailingAnchor, constant: Tok.spS),
            filterButton.centerYAnchor.constraint(equalTo: closeButton.centerYAnchor),
            filterButton.trailingAnchor.constraint(equalTo: closeButton.leadingAnchor, constant: -Tok.spXS),
            scopeLabel.trailingAnchor.constraint(lessThanOrEqualTo: filterButton.leadingAnchor, constant: -Tok.spS),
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
            deniedButton.leadingAnchor.constraint(equalTo: foot.leadingAnchor, constant: Tok.spL),
            deniedButton.centerYAnchor.constraint(equalTo: timeLabel.centerYAnchor),
            deniedButton.trailingAnchor.constraint(lessThanOrEqualTo: spinner.leadingAnchor, constant: -Tok.spS),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    @objc private func closeClicked() { onClose?() }
    @objc private func scopeClicked() { onScope?() }
    @objc private func deniedClicked() { onDenied?() }

    /// 거르기 메뉴: 종류와 수정한 날짜. 지금 것에 체크 (이름은 공용 코드의 것)
    func filterMenu() -> NSMenu {
        let menu = NSMenu()
        let choices = SearchFilter.choices
        menu.addItem(.sectionHeader(title: "종류"))
        for (i, name) in choices.kinds.enumerated() {
            let item = NSMenuItem(title: name, action: #selector(pickKind(_:)), keyEquivalent: "")
            item.target = self
            item.tag = i
            item.state = UInt32(i) == filter.kind ? .on : .off
            menu.addItem(item)
        }
        menu.addItem(.separator())
        menu.addItem(.sectionHeader(title: "수정한 날짜"))
        for d in choices.days {
            let item = NSMenuItem(title: d.name, action: #selector(pickDays(_:)), keyEquivalent: "")
            item.target = self
            item.tag = Int(d.days)
            item.state = d.days == filter.days ? .on : .off
            menu.addItem(item)
        }
        return menu
    }

    @objc private func filterClicked() {
        filterMenu().popUp(positioning: nil, at: NSPoint(x: 0, y: filterButton.bounds.maxY + Tok.spXS), in: filterButton)
    }

    @objc private func pickKind(_ sender: NSMenuItem) {
        var f = filter
        f.kind = UInt32(sender.tag)
        onFilter?(f)
    }

    @objc private func pickDays(_ sender: NSMenuItem) {
        var f = filter
        f.days = UInt32(sender.tag)
        onFilter?(f)
    }

    private func restyleFilter() {
        filterButton.isOn = !filter.isNone
        filterButton.tipName = filter.isNone ? "거르기" : "거르기: \(filter.label)"
        filterButton.setAccessibilityValue(filter.isNone ? "거르지 않음" : filter.label)
    }

    /// 읽지 못한 폴더를 알리는 말: 하나면 그 이름, 여럿이면 첫 이름과 수
    static func deniedText(_ folders: [String]) -> String {
        guard let first = folders.first else { return "" }
        let name = Fmt.displayName(first)
        return folders.count == 1 ? "‘\(name)’ 폴더를 읽지 못했어요" : "‘\(name)’ 등 \(folders.count)곳을 읽지 못했어요"
    }

    private func restyleScope() {
        scopeLabel.attributedTitle = NSAttributedString(string: scope, attributes: TypeStyle.small.attrs(narrowed ? Pal.text : Pal.dim, truncate: .byTruncatingTail))
        scopeLabel.toolTip = narrowed ? "전체에서 찾기  ⌥⌘F" : "지금 폴더에서만 찾기  ⌥⌘F"
        scopeLabel.setAccessibilityLabel(scope)
        scopeLabel.setAccessibilityHelp(narrowed ? "누르면 전체에서 찾아요" : "누르면 지금 폴더에서만 찾아요")
    }

    /// 검색어와 결과를 보인다. 결과가 없으면 안내 글 (검색어가 없을 때, 맞는 것이 없을 때, 아직 모으는 중일 때)
    /// note가 있으면 결과 대신 그 말을 보인다 (좁힌 폴더가 찾는 곳 밖일 때)
    func show(query q: String, result: SearchResult?, ready: Bool, hot h: Int = 0, note n: String? = nil) {
        query = q
        note = n
        hits = result?.hits ?? []
        micros = result?.micros ?? 0
        let empty = q.trimmingCharacters(in: .whitespaces).isEmpty
        if empty || n != nil {
            head.stringValue = narrowed ? "이 폴더에서 찾기" : "디스크 전체에서 찾기"
        } else {
            let total = result?.total ?? 0
            head.stringValue = "결과 \(total.formatted())개"
        }
        table.reloadData()
        scroll.isHidden = hits.isEmpty
        help.isHidden = !hits.isEmpty
        if hits.isEmpty {
            if let n {
                help.attributedStringValue = NSAttributedString(string: n, attributes: TypeStyle.small.attrs(Pal.dim, truncate: .byWordWrapping))
            } else {
                help.attributedStringValue = empty ? Self.helpText() : Self.noneText(q, ready: ready, filter: filter)
            }
        }
        hot = min(h, max(0, hits.count - 1))
        refreshFoot()
    }

    private func refreshFoot() {
        if status.ready { spinner.stopAnimation(nil) } else { spinner.startAnimation(nil) }
        // 다 훑은 뒤에만 알린다: 훑는 동안은 맥이 접근을 묻는 중일 수 있다
        let text = status.ready ? Self.deniedText(denied) : ""
        deniedButton.isHidden = text.isEmpty
        if !text.isEmpty {
            deniedButton.attributedTitle = NSAttributedString(string: text, attributes: TypeStyle.small.attrs(Pal.dim, truncate: .byTruncatingTail))
            deniedButton.toolTip = denied.map { Fmt.displayPath($0) }.joined(separator: "\n") + "\n누르면 맥의 설정에서 접근을 허용할 수 있어요"
            deniedButton.setAccessibilityLabel(text)
            deniedButton.setAccessibilityHelp("누르면 맥 설정의 파일 및 폴더를 열어요")
        }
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

    /// 맞는 것이 없을 때의 말. 걸러 보는 중이면 무엇으로 거르는지와 푸는 곳도 알린다
    static func noneText(_ q: String, ready: Bool, filter: SearchFilter = SearchFilter()) -> NSAttributedString {
        var text = ready ? "‘\(q.trimmingCharacters(in: .whitespaces))’와 맞는 이름이 없어요." : "아직 이름을 모으는 중이에요. 찾는 대로 여기에 보여요."
        if ready, !filter.isNone { text += " 지금 ‘\(filter.label)’로 걸러 보고 있어요. 위의 거르기 단추에서 풀 수 있어요." }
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
    var debugScopeInHead: Bool { layoutSubtreeIfNeeded(); return !scope.isEmpty && abs(scopeLabel.frame.midY - head.frame.midY) < 4 }
    var debugNote: String? { note }
    func debugPressScope() { scopeLabel.performClick(nil) }
    /// 확인용: 아래 줄의 읽지 못한 폴더 알림 (안 보이면 nil)
    var debugDenied: String? { deniedButton.isHidden ? nil : deniedButton.attributedTitle.string }
    var debugDeniedFits: Bool { layoutSubtreeIfNeeded(); return deniedButton.frame.minX >= Tok.spL - 1 && deniedButton.frame.maxX <= foot.bounds.maxX - Tok.spL + 1 }
    func debugPressDenied() { deniedButton.performClick(nil) }
    /// 확인용: 거르기 단추의 켜진 모습과 이름표, 안내 글
    var debugFilterOn: Bool { filterButton.isOn }
    var debugFilterTip: String { filterButton.tipName }
    var debugHelp: String { help.isHidden ? "" : help.attributedStringValue.string }
    /// 확인용: 그 줄을 끌면 실리는 파일
    func debugDragURL(_ row: Int) -> URL? { table.dragURL?(row) }
}

/// 결과 목록: 키보드를 가져가지 않는다 (입력 칸에 남는다). 누르면 그 줄, 두 번 누르면 연다
final class SearchTable: NSTableView {
    var onClick: ((Int, Bool) -> Void)?
    var menuFor: ((Int) -> NSMenu?)?
    /// 그 줄을 끌 때 실을 파일
    var dragURL: ((Int) -> URL?)?
    private var downRow = -1
    private var downAt = NSPoint.zero
    private var dragging = false

    override func mouseDown(with event: NSEvent) {
        downAt = convert(event.locationInWindow, from: nil)
        downRow = self.row(at: downAt)
        dragging = false
        guard downRow >= 0 else { return }
        onClick?(downRow, event.clickCount == 2)
    }

    /// 누른 줄을 조금(4pt) 넘게 끌면 그 파일을 끌기 시작한다. 따라다니는 그림은 그 파일의 아이콘
    override func mouseDragged(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        guard !dragging, downRow >= 0, hypot(p.x - downAt.x, p.y - downAt.y) > 4, let url = dragURL?(downRow) else { return }
        dragging = true
        let item = NSDraggingItem(pasteboardWriter: url as NSURL)
        let icon = NSWorkspace.shared.icon(forFile: url.path)
        icon.size = NSSize(width: 32, height: 32)
        item.setDraggingFrame(NSRect(x: p.x - 16, y: p.y - 16, width: 32, height: 32), contents: icon)
        beginDraggingSession(with: [item], event: event, source: self)
    }

    override func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation {
        [.copy, .move, .generic]
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        let row = self.row(at: convert(event.locationInWindow, from: nil))
        return row >= 0 ? menuFor?(row) : nil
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
