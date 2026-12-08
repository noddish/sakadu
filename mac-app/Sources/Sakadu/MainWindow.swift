import AppKit

/// 화면 나누기 (⌥⌘1~5)
enum PaneLayout: Int, CaseIterable {
    case one = 1, twoH, twoV, three, four

    var count: Int {
        switch self {
        case .one: 1
        case .twoH, .twoV: 2
        case .three: 3
        case .four: 4
        }
    }

    var name: String {
        switch self {
        case .one: "1칸"
        case .twoH: "2칸 좌우"
        case .twoV: "2칸 위아래"
        case .three: "3칸"
        case .four: "4칸"
        }
    }

    var symbol: String {
        switch self {
        case .one: "rectangle"
        case .twoH: "rectangle.split.2x1"
        case .twoV: "rectangle.split.1x2"
        case .three: "rectangle.split.3x1"
        case .four: "rectangle.split.2x2"
        }
    }
}

/// 칸 나눔: 가는 선 (시안 '칸 나눔: 가는 선')
final class HairSplitView: NSSplitView {
    override var dividerThickness: CGFloat { 1 }
    override var dividerColor: NSColor { Pal.sep }
}

/// 칸들을 화면 나누기에 맞춰 놓는다. 지금 칸이 사이드바·도구 막대·메뉴의 대상이다
final class PanesController: NSViewController, PaneDelegate {
    private(set) var panes: [PaneViewController] = []
    private(set) var layout: PaneLayout = .one
    private(set) var activeIndex = 0
    var onChange: (() -> Void)?
    private let host = NSView()

    var active: PaneViewController { panes[activeIndex] }

    override func loadView() {
        let root = PaneRootView()
        host.translatesAutoresizingMaskIntoConstraints = false
        root.addSubview(host)
        let line = HairlineView()
        line.translatesAutoresizingMaskIntoConstraints = false
        root.addSubview(line)
        NSLayoutConstraint.activate([
            line.topAnchor.constraint(equalTo: root.safeAreaLayoutGuide.topAnchor),
            line.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            line.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            line.heightAnchor.constraint(equalToConstant: 1),
            host.topAnchor.constraint(equalTo: line.bottomAnchor),
            host.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            host.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            host.bottomAnchor.constraint(equalTo: root.bottomAnchor),
        ])
        view = root
    }

    func start(paths: [String], active: Int) {
        let p = makePane(paths: paths, active: active)
        panes = [p]
        rebuild()
        setActive(0)
    }

    private func makePane(paths: [String], active: Int = 0) -> PaneViewController {
        let p = PaneViewController(paths: paths, active: active)
        p.delegate = self
        addChild(p)
        return p
    }

    func setLayout(_ l: PaneLayout) {
        guard l != layout else { return }
        layout = l
        // 칸이 모자라면 지금 칸의 폴더로 새 칸을 만든다. 남는 칸은 버리지 않고 다시 늘릴 때 쓴다
        while panes.count < l.count { panes.append(makePane(paths: [active.tab.path])) }
        if activeIndex >= l.count { activeIndex = 0 }
        rebuild()
        setActive(activeIndex)
        active.focus()
    }

    private func rebuild() {
        host.subviews.forEach { $0.removeFromSuperview() }
        let shown = Array(panes.prefix(layout.count))
        func split(_ vertical: Bool, _ views: [NSView]) -> NSSplitView {
            let s = HairSplitView()
            s.isVertical = vertical
            s.dividerStyle = .thin
            for v in views { s.addArrangedSubview(v) }
            return s
        }
        let root: NSView
        switch layout {
        case .one: root = shown[0].view
        case .twoH: root = split(true, shown.map(\.view))
        case .twoV: root = split(false, shown.map(\.view))
        case .three: root = split(true, shown.map(\.view))
        case .four: root = split(false, [split(true, [shown[0].view, shown[1].view]), split(true, [shown[2].view, shown[3].view])])
        }
        root.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(root)
        NSLayoutConstraint.activate([
            root.topAnchor.constraint(equalTo: host.topAnchor),
            root.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            root.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            root.bottomAnchor.constraint(equalTo: host.bottomAnchor),
        ])
        host.layoutSubtreeIfNeeded()
        equalize(root)
    }

    /// 칸을 같은 크기로 나눈다
    private func equalize(_ v: NSView) {
        guard let s = v as? NSSplitView else { return }
        let n = s.arrangedSubviews.count
        let total = s.isVertical ? s.bounds.width : s.bounds.height
        for i in 0..<(n - 1) { s.setPosition(total * CGFloat(i + 1) / CGFloat(n), ofDividerAt: i) }
        s.arrangedSubviews.forEach(equalize)
    }

    private func setActive(_ i: Int) {
        activeIndex = i
        for (k, p) in panes.enumerated() { p.isActive = k == i }
        onChange?()
    }

    func paneDidActivate(_ pane: PaneViewController) {
        if let i = panes.firstIndex(where: { $0 === pane }), i != activeIndex { setActive(i) }
    }

    func paneDidNavigate(_ pane: PaneViewController) {
        if pane === active { onChange?() }
    }

    func setShowHidden(_ on: Bool) {
        for p in panes {
            p.showHidden = on
            p.reload()
        }
    }
}

/// 메인 창: 사이드바(작업 공간 메뉴 + 구역) | 칸들. 도구 막대는 아이콘만 (뒤로·앞으로, 제목, 화면 나누기, 찾기)
final class MainWindowController: NSWindowController, NSToolbarDelegate, NSMenuItemValidation {
    let split = NSSplitViewController()
    let sidebar = SidebarViewController()
    let panes = PanesController()
    private let back = IconButton(symbol: "chevron.left", tip: "뒤로", key: "⌘[", weight: .medium)
    private let forward = IconButton(symbol: "chevron.right", tip: "앞으로", key: "⌘]", weight: .medium)
    private let layoutButton = IconButton(symbol: PaneLayout.one.symbol, tip: "화면 나누기", key: "⌥⌘1~5")
    private let search = SearchBox()
    private var workspaces: [WorkspaceInfo] = []
    private var currentWorkspace = 0
    private(set) var showHidden = false

    init() {
        let win = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1180, height: 740),
                           styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                           backing: .buffered, defer: false)
        win.minSize = NSSize(width: 720, height: 420)
        win.toolbarStyle = .unified
        win.titleVisibility = .visible
        win.isReleasedWhenClosed = false
        win.tabbingMode = .disallowed
        super.init(window: win)

        let side = NSSplitViewItem(sidebarWithViewController: sidebar)
        side.minimumThickness = Tok.sidebarRange.0
        side.maximumThickness = Tok.sidebarRange.1
        side.canCollapse = true
        let content = NSSplitViewItem(viewController: panes)
        content.minimumThickness = 360
        split.addSplitViewItem(side)
        split.addSplitViewItem(content)
        win.contentViewController = split
        win.setContentSize(NSSize(width: 1180, height: 740))

        let tb = NSToolbar(identifier: "sakadu.main")
        tb.delegate = self
        tb.displayMode = .iconOnly
        tb.allowsUserCustomization = false
        win.toolbar = tb

        back.target = self
        back.action = #selector(goBack(_:))
        forward.target = self
        forward.action = #selector(goForward(_:))
        layoutButton.target = self
        layoutButton.action = #selector(showLayoutMenu(_:))

        sidebar.onOpen = { [weak self] path in self?.open(path) }
        sidebar.onWorkspace = { [weak self] i in self?.switchWorkspace(i) }
        panes.onChange = { [weak self] in self?.syncChrome() }

        let ws = Core.workspaces()
        workspaces = ws.list
        currentWorkspace = ws.current
        let first = workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace] : nil
        _ = panes.view
        panes.start(paths: Self.usable(first?.tabs ?? []), active: first?.activeTab ?? 0)
        sidebar.setWorkspaces(workspaces, current: currentWorkspace)
        sidebar.reload(pins: first?.pins ?? [], favorites: Core.favorites())
        win.setFrameAutosaveName("sakadu.main")
        if !win.setFrameUsingName("sakadu.main") { win.center() }
        syncChrome()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 작업 공간에 저장된 탭 경로 가운데 맥에서 열 수 있는 것 (Windows 경로, 시작 화면 따위는 홈으로)
    static func usable(_ paths: [String]) -> [String] {
        paths.map { p in
            if p == "::computer" { return "/Volumes" }
            var dir: ObjCBool = false
            return p.hasPrefix("/") && FileManager.default.fileExists(atPath: p, isDirectory: &dir) && dir.boolValue ? p : NSHomeDirectory()
        }
    }

    override func showWindow(_ sender: Any?) {
        super.showWindow(sender)
        split.splitView.setPosition(Tok.sidebarWidth, ofDividerAt: 0)
        panes.active.focus()
    }

    // ── 화면 맞추기 ──

    private func syncChrome() {
        let p = panes.active
        window?.title = p.tab.title
        back.isEnabled = p.canGoBack
        forward.isEnabled = p.canGoForward
        layoutButton.setSymbol(panes.layout.symbol)
        sidebar.currentPath = p.tab.path
    }

    private func open(_ path: String) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir) else { NSSound.beep(); return }
        if dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) {
            panes.active.go(path)
            panes.active.focus()
        } else {
            NSWorkspace.shared.open(URL(fileURLWithPath: path))
        }
    }

    func switchWorkspace(_ i: Int) {
        guard workspaces.indices.contains(i), i != currentWorkspace else { return }
        currentWorkspace = i
        let w = workspaces[i]
        sidebar.setWorkspaces(workspaces, current: i)
        sidebar.reload(pins: w.pins, favorites: Core.favorites())
        panes.active.replaceTabs(Self.usable(w.tabs), active: w.activeTab)
        syncChrome()
    }

    var workspaceNames: [(String, String)] { workspaces.map { ($0.name, $0.color) } }
    var currentWorkspaceIndex: Int { currentWorkspace }

    // ── 도구 막대 ──

    private static let backID = NSToolbarItem.Identifier("back")
    private static let forwardID = NSToolbarItem.Identifier("forward")
    private static let layoutID = NSToolbarItem.Identifier("layout")
    private static let searchID = NSToolbarItem.Identifier("search")

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [.sidebarTrackingSeparator, Self.backID, Self.forwardID, .flexibleSpace, Self.layoutID, Self.searchID]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar)
    }

    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier, willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
        let item = NSToolbarItem(itemIdentifier: id)
        item.isBordered = false
        switch id {
        case Self.backID:
            item.view = back
            item.label = "뒤로"
            item.isNavigational = true
        case Self.forwardID:
            item.view = forward
            item.label = "앞으로"
            item.isNavigational = true
        case Self.layoutID:
            item.view = layoutButton
            item.label = "화면 나누기"
        case Self.searchID:
            item.view = search
            item.label = "찾기"
        default:
            return nil
        }
        return item
    }

    @objc private func showLayoutMenu(_ sender: IconButton) {
        let menu = NSMenu()
        for l in PaneLayout.allCases {
            let item = NSMenuItem(title: l.name, action: #selector(setLayout(_:)), keyEquivalent: "\(l.rawValue)")
            item.keyEquivalentModifierMask = [.option, .command]
            item.tag = l.rawValue
            item.target = self
            item.image = .symbol(l.symbol, l.name, size: 14)
            item.state = l == panes.layout ? .on : .off
            menu.addItem(item)
        }
        sender.isOn = true
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: sender.bounds.height + Tok.spXS), in: sender)
        sender.isOn = false
    }

    // ── 메뉴 동작 (메뉴 막대에서 응답 사슬로 온다) ──

    @objc func setLayout(_ sender: NSMenuItem) {
        guard let l = PaneLayout(rawValue: sender.tag) else { return }
        panes.setLayout(l)
        syncChrome()
    }

    @objc func newTab(_ sender: Any?) { panes.active.newTab() }

    @objc func closeTabOrWindow(_ sender: Any?) {
        if panes.active.tabs.count > 1 { panes.active.closeTab() } else { window?.performClose(sender) }
    }

    @objc func goBack(_ sender: Any?) { panes.active.goBack() }
    @objc func goForward(_ sender: Any?) { panes.active.goForward() }
    @objc func goUp(_ sender: Any?) { panes.active.goUp() }
    @objc func openSelection(_ sender: Any?) { panes.active.openSelection() }
    @objc func quickLook(_ sender: Any?) { panes.active.toggleQuickLook() }
    @objc func reloadFolder(_ sender: Any?) { panes.active.reload() }

    @objc func goPlace(_ sender: NSMenuItem) {
        let home = NSHomeDirectory()
        let path = switch sender.tag {
        case 1: home + "/Desktop"
        case 2: home + "/Downloads"
        case 3: "/Applications"
        case 4: home + "/Documents"
        default: home
        }
        open(path)
    }

    @objc func setViewStop(_ sender: NSMenuItem) {
        guard let s = ViewStop(rawValue: sender.tag) else { return }
        panes.active.setStop(s)
    }

    @objc func viewIcons(_ sender: Any?) {
        let cur = panes.active.tab.stop
        panes.active.setStop(cur.isIcons ? cur : .iconM)
    }

    @objc func zoomIn(_ sender: Any?) { panes.active.stepStop(1) }
    @objc func zoomOut(_ sender: Any?) { panes.active.stepStop(-1) }

    @objc func toggleHidden(_ sender: Any?) {
        showHidden.toggle()
        panes.setShowHidden(showHidden)
    }

    @objc func pickWorkspace(_ sender: NSMenuItem) { switchWorkspace(sender.tag) }

    @objc func find(_ sender: Any?) { search.expand() }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        let p = panes.active
        switch item.action {
        case #selector(goBack(_:)): return p.canGoBack
        case #selector(goForward(_:)): return p.canGoForward
        case #selector(goUp(_:)): return p.canGoUp
        case #selector(openSelection(_:)), #selector(quickLook(_:)): return !p.selectedItems.isEmpty
        case #selector(setViewStop(_:)):
            item.state = p.tab.stop.rawValue == item.tag ? .on : .off
            return true
        case #selector(viewIcons(_:)):
            item.state = p.tab.stop.isIcons ? .on : .off
            return true
        case #selector(toggleHidden(_:)):
            item.state = showHidden ? .on : .off
            return true
        case #selector(setLayout(_:)):
            item.state = panes.layout.rawValue == item.tag ? .on : .off
            return true
        case #selector(pickWorkspace(_:)):
            item.state = item.tag == currentWorkspace ? .on : .off
            return workspaces.indices.contains(item.tag)
        default: return true
        }
    }
}

/// 찾기: 평소엔 돋보기 아이콘만. 누르거나 ⌘F면 그 자리에서 입력 칸이 펼쳐지고, 비운 채로 벗어나면 다시 접힌다.
/// (검색 결과를 사이드바에 보이는 일은 다음 단계에서 Rust 검색 색인과 잇는다)
final class SearchBox: NSView, NSSearchFieldDelegate {
    private let button = IconButton(symbol: "magnifyingglass", tip: "찾기", key: "⌘F")
    private let field = NSSearchField()
    private var width: NSLayoutConstraint!
    private(set) var expanded = false

    override init(frame: NSRect) {
        super.init(frame: frame)
        translatesAutoresizingMaskIntoConstraints = false
        button.target = self
        button.action = #selector(expandClicked)
        field.translatesAutoresizingMaskIntoConstraints = false
        field.placeholderString = "이름으로 찾기"
        field.delegate = self
        field.isHidden = true
        field.sendsSearchStringImmediately = true
        field.setAccessibilityLabel("디스크 전체에서 이름으로 찾기")
        addSubview(button)
        addSubview(field)
        width = widthAnchor.constraint(equalToConstant: Tok.ctrl)
        NSLayoutConstraint.activate([
            width,
            heightAnchor.constraint(equalToConstant: Tok.ctrl),
            button.centerYAnchor.constraint(equalTo: centerYAnchor),
            button.trailingAnchor.constraint(equalTo: trailingAnchor),
            field.leadingAnchor.constraint(equalTo: leadingAnchor),
            field.trailingAnchor.constraint(equalTo: trailingAnchor),
            field.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    @objc private func expandClicked() { expand() }

    func expand() {
        guard !expanded else { window?.makeFirstResponder(field); return }
        expanded = true
        button.isHidden = true
        field.isHidden = false
        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion ? 0 : 0.18
            ctx.allowsImplicitAnimation = true
            width.animator().constant = 240
            superview?.layoutSubtreeIfNeeded()
        }
        window?.makeFirstResponder(field)
    }

    private func collapse() {
        guard expanded else { return }
        expanded = false
        field.isHidden = true
        button.isHidden = false
        width.constant = Tok.ctrl
    }

    func controlTextDidEndEditing(_ obj: Notification) {
        if field.stringValue.isEmpty { collapse() }
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
        if sel == #selector(NSResponder.cancelOperation(_:)) {
            field.stringValue = ""
            window?.makeFirstResponder(nil)
            collapse()
            return true
        }
        return false
    }
}
