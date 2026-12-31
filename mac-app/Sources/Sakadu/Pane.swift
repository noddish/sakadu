import AppKit
import Quartz

/// 보기 단계 (시안 VSTOPS): 간단히 → 목록 → 아이콘 56·80·112·144. ⌘−·⌘+로 한 단계씩.
enum ViewStop: Int, CaseIterable {
    case compact = 0, list, iconS, iconM, iconL, iconXL

    var name: String {
        switch self {
        case .compact: "간단히"
        case .list: "목록"
        case .iconS: "아이콘 · 작게"
        case .iconM: "아이콘 · 보통"
        case .iconL: "아이콘 · 크게"
        case .iconXL: "아이콘 · 아주 크게"
        }
    }

    var iconSize: CGFloat? {
        switch self {
        case .iconS: 56
        case .iconM: 80
        case .iconL: 112
        case .iconXL: 144
        default: nil
        }
    }

    var isIcons: Bool { iconSize != nil }

    /// 저장 형식의 보기 번호 (Rust pane::ViewMode): 0 자세히, 1 큰 아이콘, 2 아주 큰 아이콘, 3 보통 아이콘, 4 작은 아이콘, 5 목록(이름만)
    var saved: UInt8 {
        switch self {
        case .list: 0
        case .iconL: 1
        case .iconXL: 2
        case .iconM: 3
        case .iconS: 4
        case .compact: 5
        }
    }

    init(saved: UInt8) {
        self = ViewStop.allCases.first { $0.saved == saved } ?? .list
    }

    /// 보기 단추 그림 (Windows의 보기 그림: 간단히 = 목록, 목록 = 자세히, 아이콘은 크기마다)
    var art: Icons.View {
        switch self {
        case .compact: .list
        case .list: .details
        case .iconS: .small
        case .iconM: .medium
        case .iconL: .large
        case .iconXL: .huge
        }
    }
}

/// 설정의 기본 보기 (#177)에 보이는 이름과 고르는 차례
extension PaneLook {
    /// 기본 보기 형태 메뉴: 보기 단계 여섯과 트리 (번호는 ViewStop의 차례, 트리는 6)
    static let viewChoices: [(String, Int)] = ViewStop.allCases.map { ($0.name, $0.rawValue) } + [("트리", ViewStop.allCases.count)]

    /// 기본 보기 형태 메뉴의 번호
    var viewChoice: Int { tree && !stop.isIcons ? ViewStop.allCases.count : stop.rawValue }

    /// 메뉴 번호의 보기 (모르는 번호는 목록)
    static func view(choice: Int) -> (stop: ViewStop, tree: Bool) {
        choice == ViewStop.allCases.count ? (.list, true) : (ViewStop(rawValue: choice) ?? .list, false)
    }

    var viewName: String { Self.viewChoices.first { $0.1 == viewChoice }?.0 ?? ViewStop.list.name }

    static func sortName(_ s: SortOrder) -> String {
        (SortKey.menu.first { $0.1 == s.key }?.0 ?? "이름") + (s.desc ? " 내림차순" : " 오름차순")
    }

    static func groupName(_ g: GroupKey) -> String { GroupKey.menu.first { $0.1 == g }?.0 ?? "없음" }
}

/// 탭 하나: 지금 폴더, 방문 기록, 정렬, 보기 단계, 읽은 목록
final class PaneTab {
    /// 다른 폴더로 가면 걸러 보기는 풀린다 (Windows와 같다)
    var path: String { didSet { if path != oldValue { filter = ""; expanded.removeAll() } } }
    var tree = false
    var expanded: Set<String> = []
    var treeActive: Bool { tree && !stop.isIcons && !isStart && listing?.archive == nil }
    /// 걸러 보기에 친 글자 (이 폴더에서 거르기). 비어 있으면 거르지 않는다. 저장하지 않는다
    var filter = ""
    var back: [String] = []
    var forward: [String] = []
    var sort = SortOrder()
    var stop: ViewStop = .list
    var listing: Listing?
    var error: String?
    var loading = false
    /// 다시 읽은 뒤 되살릴 선택 (이름)
    var selection: [String] = []
    var gen = 0

    init(path: String) {
        self.path = path
    }

    /// 새 탭 시작 화면의 경로 (세션 파일에 Windows와 같은 말로 적힌다)
    static let startPath = "::start"
    /// 시작 화면을 보이는 탭인가 (폴더가 아니다: 읽지 않고, 파일 작업을 하지 않는다)
    var isStart: Bool { path == Self.startPath }

    var title: String { isStart ? "새 탭" : Fmt.displayName(path) }
}

@MainActor protocol PaneDelegate: AnyObject {
    func paneDidNavigate(_ pane: PaneViewController)
    func paneDidActivate(_ pane: PaneViewController)
    /// 폴더를 읽기 직전: 감시할 폴더를 맞춘다
    func paneWillLoad(_ pane: PaneViewController)
    /// 폴더를 읽었다 (지금 탭이 아니어도): 사이드바 폴더 트리가 그 폴더의 하위 폴더를 고친다
    func paneDidRead(_ pane: PaneViewController, listing: Listing)
    /// 고른 것이나 보이는 목록이 바뀌었다 (미리 보기 카드를 맞춘다)
    func paneDidSelect(_ pane: PaneViewController)
    /// 정렬이나 보기 단계가 바뀌었다 (저장할 것이 생겼다)
    func paneDidChangeLook(_ pane: PaneViewController)
    /// 그 폴더의 '맨 위에 고정'이 바뀌었다: 그 폴더를 보이는 모든 칸·탭이 다시 늘어놓는다
    func paneDidChangeTops(_ pane: PaneViewController, dirs: Set<String>)
    /// 그 폴더 항목의 속성(숨김 표시)이 바뀌었다: 폴더 감시는 알리지 않으니 그 폴더를 보이는 다른 칸이 다시 읽는다
    func paneDidChangeAttributes(_ pane: PaneViewController, dir: String)
    /// Tab 키로 다음·이전 칸으로. 칸이 하나면 false
    func paneCycle(_ pane: PaneViewController, by step: Int) -> Bool
    /// 이 칸의 탭을 끈다: 걸음과 마우스 자리 (창 좌표)
    func paneTabDrag(_ pane: PaneViewController, _ phase: TabDragPhase, at point: NSPoint)
    /// 이 칸의 번호와 보이는 칸 수 (탭 메뉴의 "N번 칸으로 옮기기", #159)
    func paneSlot(_ pane: PaneViewController) -> (index: Int, count: Int)?
    /// 이 칸의 탭들(번호, 작은 것부터)을 q번 칸의 맨 뒤로 옮긴다 (#159)
    func paneMoveTabs(_ pane: PaneViewController, _ group: [Int], toPane q: Int)
    /// 우클릭 'Link'로 폴더들(members)을 연결했다: 만든 Link 폴더의 이름을 바로 고치게 한다
    func paneDidLink(_ pane: PaneViewController, folder: String, members: [String])
    /// 칸 아래 Link 구역의 '링크 설정'
    func paneWantsLinkSettings(_ pane: PaneViewController)
    /// 이 칸에서 그 기능을 썼다 (시작 화면의 기능 카드에서 빠진다)
    func paneDidTry(_ pane: PaneViewController, _ tip: FeatureTip)
}

/// 칸 하나: 위에 이어진 탭, 가운데 파일 목록(목록·간단히·아이콘), 아래 경로 막대.
final class PaneViewController: NSViewController {
    weak var delegate: PaneDelegate?
    /// 폴더 감시 (없으면 감시 없이). 읽기 전에 그 폴더의 감시가 걸리기를 기다린다
    var watch: FolderWatch?
    /// 이름 고치기 칸 (FileOps.swift)
    var renaming: RenameEditor?
    /// 이름을 고치는 동안 폴더가 바뀌었다: 끝나면 다시 읽는다
    var reloadAfterRename = false
    /// 다시 읽은 뒤 이름 고치기를 시작할 이름 (새 폴더)
    /// 다시 읽은 뒤 이름 고치기를 시작할 것 (새 폴더): 만든 탭과 폴더를 함께 둔다.
    /// 읽는 사이 다른 탭이나 폴더로 가면 버린다 (거기에 같은 이름의 것이 있으면 엉뚱한 것을 고치게 된다)
    var pendingRename: (tab: PaneTab, dir: String, name: String)?
    /// 그 폴더를 읽어 보인 뒤에 할 일 (기능 카드가 연 폴더에서 이어서 한다). 읽는 사이 다른 탭이나 폴더로 가면 버린다
    var afterLoad: (tab: PaneTab, dir: String, run: () -> Void)?
    /// 파일 작업의 알림
    let toast = ToastView()
    private(set) var tabs: [PaneTab]
    private(set) var current = 0
    var showHidden = false
    /// 칸 아래에 Link 구역을 보이는가 (보기 › Link 함께 보기. 칸들이 함께 맞춘다)
    var linkZones = true
    /// 좁은 칸 (설정 › 화면 › 좁은 칸. 칸들이 함께 맞춘다): 켜면 목록 보기의 열을 숨기지 않고 옆으로 밀어 본다(Windows의 기본),
    /// 끄면 칸이 좁을 때 뒤쪽 열을 숨긴다
    var wideCols = true {
        didSet {
            guard wideCols != oldValue else { return }
            tableScroll.hasHorizontalScroller = wideCols
            if isViewLoaded { view.needsLayout = true }
        }
    }

    var tab: PaneTab { tabs[current] }

    var isActive = false {
        didSet {
            // 고르기는 지금 칸에서만 (#159): 다른 칸으로 가면 이 칸에서 고른 탭은 풀린다
            if !isActive { clearPick() }
            showActive()
        }
    }
    /// 칸이 여럿으로 나뉘었는지 (그때만 다른 칸을 가라앉히고 지금 칸에 테두리를 두른다)
    var isSplit = false {
        didSet { showActive() }
    }

    /// 지금 칸 테두리에 섞는 강조 색: 지금 작업 공간의 색 (메인 창이 맞춘다)
    var markColor: NSColor = Pal.accent {
        didSet { showActive() }
    }

    /// 지금 칸 표시 (Windows와 같다): 다른 칸은 바탕을 창 바탕 쪽으로 가라앉히고, 지금 칸은 강조 색을 섞은 1px 테두리.
    /// 어두운 모드는 모든 칸에 칸 테두리 색 1px, 대비 높이기는 2px
    private func showActive() {
        let sunk = isSplit && !isActive && !NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let fill = sunk ? Pal.paneSunk : Pal.pane
        (viewIfLoaded as? PaneRootView)?.setLook(fill: fill, current: isActive && isSplit, accent: markColor)
        strip.paneActive = isActive
        strip.fill = fill
        pathBar.paneActive = isActive
        pathBar.fill = fill
        foot.fill = fill
        foot.faint = sunk
        table.backgroundColor = fill
        table.headerView?.needsDisplay = true
        tableScroll.backgroundColor = fill
        grid.backgroundColors = [fill]
        gridScroll.backgroundColor = fill
        startView.fill = fill
        startScroll.backgroundColor = fill
    }

    /// 확인용: 그 줄 선택 바탕의 둥근 끝 (위, 아래)
    func debugRowEnds(_ row: Int) -> (top: Bool, bottom: Bool)? {
        (table.rowView(atRow: row, makeIfNecessary: true) as? FileRowView)?.roundedEnds
    }
    var debugViewValue: String? { foot.viewButton.accessibilityValue() as? String }

    var debugMessage: String? { message.isHidden ? nil : message.stringValue }

    /// 확인용
    var debugTabElements: [PressElement] { strip.debugElements }
    var debugTabStrip: FolderTabStrip { strip }
    var tabStrip: FolderTabStrip { strip }
    var debugMarkColor: NSColor { markColor }
    /// 확인용: 칸 테두리 (너비, 색)
    var debugBorder: (width: CGFloat, color: NSColor?) {
        let v = view as! PaneRootView
        return (v.layer?.borderWidth ?? 0, v.layer?.borderColor.flatMap { NSColor(cgColor: $0) })
    }
    var debugPathBar: PathBar { pathBar }
    var debugCrumbElements: [PressElement] { pathBar.debugElements }
    var debugShowsClose: Bool { strip.debugShowsClose(current) }
    var debugFill: NSColor { table.backgroundColor }

    private let strip = FolderTabStrip()
    /// 오래 걸리는 파일 작업의 진행 보기 (하나만. FileOps.swift의 watch가 쓴다)
    var progressWatch: ProgressWatch?
    let linkShelf = LinkShelf()
    let table = FileTableView()
    private let tableScroll = NSScrollView()
    /// 스크롤해도 목록 위에 남는 고정한 줄 (목록 보기. 목록을 내렸을 때만 보인다)
    let pinBand = PinBandView()
    /// 트리 보기에서 목록 위(고정한 줄의 띠 아래)에 붙은 폴더 줄의 띠 (#225)
    let folderBand = PinBandView()
    /// 맥이 정한 Page Up·Down의 남겨 두는 높이 (고정한 줄이 따라오면 그 높이만큼 더 남긴다)
    private var basePageScroll: CGFloat = 0
    let grid = IconGrid()
    private let gridScroll = NSScrollView()
    private let message = NSTextField(labelWithString: "")
    /// 새 탭 시작 화면 (탭이 시작 화면일 때 목록 대신)
    let startView = StartScreenView()
    private let startScroll = NSScrollView()
    /// 시작 화면에 보일 것 (메인 창이 모은다)
    var startData: () -> StartData = { StartData() }
    /// ⌘T·+로 여는 새 탭의 자리 (세션의 newtab2): 시작 화면, nil이면 지금 탭과 같은 폴더, 또는 그 폴더
    var newTabPlace: () -> String? = { PaneTab.startPath }
    /// 시작 화면의 최근 위치에서 뺐다 (메인 창이 기록에서 빼고 모든 시작 화면을 고친다)
    var onForgetRecent: ((String) -> Void)?
    /// 시작 화면의 기능 카드를 눌렀다
    var onTip: ((FeatureTip) -> Void)?
    private let pathBar = PathBar()
    private let foot = FootBar()
    private var columns: [NSUserInterfaceItemIdentifier: NSTableColumn] = [:]
    private var popover: NSPopover?
    private var restoring = false

    /// 목록 보기의 열 너비 (사용자가 끌어 바꾼 것. nil이면 기본 너비). 작업 공간이 칸마다 기억한다
    private(set) var colWidths: ColWidths?

    init(paths: [String], active: Int = 0, look: PaneLook = PaneLook(), cols: ColWidths? = nil) {
        colWidths = cols
        tabs = (paths.isEmpty ? [NSHomeDirectory()] : paths).map { PaneTab(path: $0) }
        for t in tabs {
            t.sort = look.sort
            t.stop = look.stop
            t.tree = look.tree
        }
        current = min(max(0, active), tabs.count - 1)
        super.init(nibName: nil, bundle: nil)
    }

    /// 저장할 이 칸의 모습 (정렬과 보기, 트리는 지금 탭의 것)
    var screen: PaneScreen { PaneScreen(tabs: tabs.map(\.path), active: current, sort: tab.sort, stop: tab.stop, tree: tab.tree, cols: colWidths) }

    /// 지금 탭의 정렬·보기·트리
    var look: PaneLook { PaneLook(sort: tab.sort, stop: tab.stop, tree: tab.tree) }

    /// 모든 탭에 같은 정렬·보기·트리를 건다 (설정의 기본 보기, #177). 지금 탭은 다시 그리고(트리가 바뀌면 다시 읽고), 숨은 탭은 고를 때 다시 읽는다
    /// 바뀐 탭이 있었으면 true
    @discardableResult
    func setLook(_ l: PaneLook) -> Bool {
        guard tabs.contains(where: { PaneLook(sort: $0.sort, stop: $0.stop, tree: $0.tree) != l }) else { return false }
        rememberSelection()
        let treeChanged = tab.tree != l.tree
        for (i, t) in tabs.enumerated() {
            let changed = PaneLook(sort: t.sort, stop: t.stop, tree: t.tree) != l
            (t.sort, t.stop, t.tree) = (l.sort, l.stop, l.tree)
            if changed && i != current { forget(t) }
        }
        if treeChanged {
            loadCurrent()
        } else {
            tab.listing?.resort(l.sort)
            refreshChrome()
            showBody()
        }
        delegate?.paneDidChangeLook(self)
        return true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    // ── 화면 짜기 ──

    override func loadView() {
        let root = PaneRootView()
        view = root

        strip.translatesAutoresizingMaskIntoConstraints = false
        strip.onSelect = { [weak self] in
            self?.clearPick()
            self?.selectTab($0)
        }
        strip.onPick = { [weak self] t, add, range in self?.pickClick(t, add: add, range: range) }
        strip.onClose = { [weak self] in self?.closeTabOrPicked($0) }
        strip.onAdd = { [weak self] in self?.addTab() }
        strip.onWheel = { [weak self] in self?.cycleTab($0) }
        strip.menuFor = { [weak self] in self?.tabMenu($0) }
        strip.onDrag = { [weak self] phase, at in self.map { $0.delegate?.paneTabDrag($0, phase, at: at) } }
        wireDrops(strip.drops)
        wireDrops(pathBar.drops)

        linkShelf.pane = self
        setUpTable()
        setUpGrid()
        setUpStart()

        message.translatesAutoresizingMaskIntoConstraints = false
        message.alignment = .center
        // 긴 안내(권한을 어디서 허락하는지)는 잘리지 않게 여러 줄로
        message.maximumNumberOfLines = 0
        message.lineBreakMode = .byWordWrapping
        message.preferredMaxLayoutWidth = 360
        message.widthAnchor.constraint(lessThanOrEqualToConstant: 360).isActive = true
        message.isHidden = true

        pathBar.translatesAutoresizingMaskIntoConstraints = false
        pathBar.onCrumb = { [weak self] in self?.go($0) }
        for (b, a) in [(pathBar.backButton, #selector(backClicked(_:))), (pathBar.forwardButton, #selector(forwardClicked(_:))),
                       (pathBar.upButton, #selector(upClicked(_:))), (pathBar.refreshButton, #selector(refreshClicked(_:))),
                       (pathBar.copyButton, #selector(copyPathClicked(_:)))] {
            b.target = self
            b.action = a
        }
        foot.translatesAutoresizingMaskIntoConstraints = false
        foot.viewButton.target = self
        foot.viewButton.action = #selector(showViewStops(_:))
        pathBar.onEmptyClick = { [weak self] in self?.beginAddress() }
        pathBar.addressField.delegate = self
        pathBar.addressField.onFocus = { [weak self] in self?.becameActive() }
        strip.filterField.delegate = self
        strip.filterField.onFocus = { [weak self] in self?.becameActive() }
        strip.clearButton.target = self
        strip.clearButton.action = #selector(clearFilterClicked(_:))
        strip.findButton.target = self
        strip.findButton.action = #selector(findClicked(_:))

        toast.translatesAutoresizingMaskIntoConstraints = false
        // 위에서부터 칩 줄, 경로 줄, (열 머리와) 목록, 목록 아래 8, 아래쪽 줄 (Windows의 칸 안 짜임 ui::geom_with)
        for v in [strip, pathBar, tableScroll, gridScroll, startScroll, message, linkShelf, foot, toast] as [NSView] { root.addSubview(v) }
        NSLayoutConstraint.activate([
            strip.topAnchor.constraint(equalTo: root.topAnchor),
            strip.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            strip.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            strip.heightAnchor.constraint(equalToConstant: Tok.head),
            pathBar.topAnchor.constraint(equalTo: strip.bottomAnchor),
            pathBar.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            pathBar.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            pathBar.heightAnchor.constraint(equalToConstant: Tok.pathH),
            linkShelf.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            linkShelf.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            linkShelf.bottomAnchor.constraint(equalTo: foot.topAnchor),
            foot.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            foot.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            foot.bottomAnchor.constraint(equalTo: root.bottomAnchor),
            foot.heightAnchor.constraint(equalToConstant: Tok.footH),
            message.centerXAnchor.constraint(equalTo: root.centerXAnchor),
            message.centerYAnchor.constraint(equalTo: tableScroll.centerYAnchor),
            message.leadingAnchor.constraint(greaterThanOrEqualTo: root.leadingAnchor, constant: Tok.spL),
            toast.centerXAnchor.constraint(equalTo: root.centerXAnchor),
            toast.bottomAnchor.constraint(equalTo: foot.topAnchor, constant: -Tok.spS),
            toast.leadingAnchor.constraint(greaterThanOrEqualTo: root.leadingAnchor, constant: Tok.spM),
        ])
        for s in [tableScroll, gridScroll, startScroll] {
            s.translatesAutoresizingMaskIntoConstraints = false
            NSLayoutConstraint.activate([
                s.topAnchor.constraint(equalTo: pathBar.bottomAnchor),
                s.leadingAnchor.constraint(equalTo: root.leadingAnchor),
                s.trailingAnchor.constraint(equalTo: root.trailingAnchor),
                s.bottomAnchor.constraint(equalTo: linkShelf.topAnchor, constant: -Tok.spS),
            ])
        }
        linkShelf.cap = linkShelf.heightAnchor.constraint(lessThanOrEqualTo: root.heightAnchor, multiplier: LinkShelf.maxShare)
        showActive()
        refreshChrome()
        loadCurrent()
    }

    private func bindFileActions(_ view: any FileItemView) {
        view.onSpace = { [weak self] in self?.toggleQuickLook() }
        view.onMenu = { [weak self] in self?.contextMenu(row: $0) }
        view.onTab = { [weak self] step in self.map { $0.delegate?.paneCycle($0, by: step) ?? false } ?? false }
        view.onFocus = { [weak self] in
            self?.becameActive()
            // 목록의 빈 곳을 눌렀어도 구역에서 고른 것은 푼다: 붙여넣기가 다시 이 폴더로 간다
            self?.linkShelf.clearSelection()
        }
        view.onOpen = { [weak self] in self?.openSelection() }
        view.onOpenTabs = { [weak self] in self?.openSelectionInTabs() }
        view.onMiddle = { [weak self] in self?.openInTab(row: $0) }
        view.onRename = { [weak self] in self?.renameSelection() }
        view.onType = { [weak self] in self?.typeToFilter($0) ?? false }
    }

    private func setUpTable() {
        table.style = .plain
        table.rowHeight = Tok.row
        table.intercellSpacing = .zero
        table.backgroundColor = Pal.pane
        table.gridStyleMask = []
        table.allowsMultipleSelection = true
        table.allowsEmptySelection = true
        table.allowsColumnReordering = false
        // 글자를 치면 이름으로 건너뛰지 않고 거른다 (Windows와 같다. onType)
        table.allowsTypeSelect = false
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        table.headerView = FileHeaderView(frame: NSRect(x: 0, y: 0, width: 200, height: Tok.headerH))
        table.focusRingType = .none
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.doubleAction = #selector(openClicked)
        bindFileActions(table)
        table.onTreeKey = { [weak self] right in self?.treeKey(right: right) ?? false }
        table.band = { [weak self] row in self?.bands[row] == nil ? 0 : FileRowView.bandHeight }
        table.setAccessibilityLabel("파일 목록")
        // 끌어 놓기: 칸끼리, Finder와 주고받는다
        table.registerForDraggedTypes([.fileURL])
        table.setDraggingSourceOperationMask([.copy, .move], forLocal: true)
        table.setDraggingSourceOperationMask([.copy, .move], forLocal: false)

        func col(_ id: String, _ title: String, width: CGFloat, align: NSTextAlignment = .natural, lead: CGFloat = Tok.spS, trail: CGFloat = Tok.spXS) {
            let c = NSTableColumn(identifier: .init(id))
            let h = FileHeaderCell(textCell: title)
            h.alignment = align
            h.leadingPad = lead
            h.trailingPad = trail
            c.headerCell = h
            c.width = width
            c.minWidth = id == "name" ? ColWidths.nameMin : 48
            c.resizingMask = id == "name" ? [.autoresizingMask, .userResizingMask] : .userResizingMask
            table.addTableColumn(c)
            columns[c.identifier] = c
        }
        col("name", "이름", width: 320, lead: Tok.spL + Tok.icon + Tok.spS)
        let widths = colWidths ?? ColWidths()
        col("date", "수정한 날짜", width: widths.date)
        col("size", "크기", width: widths.size, align: .right, trail: Tok.spL)
        col("kind", "종류", width: widths.kind)

        tableScroll.documentView = table
        tableScroll.hasVerticalScroller = true
        // 좁은 칸을 옆으로 밀어 볼 때만. 넘치지 않으면 막대는 숨는다
        tableScroll.hasHorizontalScroller = wideCols
        tableScroll.autohidesScrollers = true
        tableScroll.drawsBackground = true
        tableScroll.backgroundColor = Pal.pane
        tableScroll.borderType = .noBorder
        setUpPinBand()
    }

    /// 고정한 줄의 따라오는 띠: 목록 위(열 머리 아래)에 겹쳐 두고, 누르기·끌기·놓기·우클릭은 목록의 그 줄과 같은 길로 보낸다
    private func setUpPinBand() {
        for band in [pinBand, folderBand] {
            band.table = table
            band.isHidden = true
            band.onOpen = { [weak self] in self?.openSelection() }
            band.onMenu = { [weak self] in self?.contextMenu(row: $0) }
            band.onMiddle = { [weak self] in self?.openInTab(row: $0) }
            band.onPress = { [weak self] in self?.secondPress($0) ?? false }
            band.dragItem = { [weak self] in self?.dragItem(row: $0) }
            band.dragChip = { [weak self] row in
                guard let self, let l = self.tab.listing, row < l.count else { return nil }
                return DragChip.image(l[row], appearance: self.table.effectiveAppearance)
            }
            // 폴더 줄 위면 그 폴더(강조한다), 아니면 지금 폴더 (목록과 같다)
            band.dropAt = { [weak self] row in
                guard let self, let l = self.tab.listing else { return (nil, nil) }
                let folder = row.map { $0 < l.count && l[$0].isFolder } ?? false
                return (folder ? row : nil, self.dropFolder(onRow: folder ? row : nil))
            }
            wireDrops(band.drops)
        }
        folderBand.clipsToBounds = true
        folderBand.onJump = { [weak self] in self?.jumpToFolder(row: $0) }
        table.onPress = { [weak self] in self?.secondPress($0) ?? false }
        table.stuckRoom = { [weak self] row in
            guard let self, let s = self.stuckList else { return 0 }
            return s.list.stuckRoom(s.heights, row: row)
        }
        table.onFocusChange = { [weak self] in
            self?.pinBand.refreshSelection()
            self?.folderBand.refreshSelection()
        }
        // 맥이 그리는 스크롤 막대보다는 아래, 목록보다는 위
        tableScroll.addSubview(folderBand, positioned: .above, relativeTo: tableScroll.contentView)
        tableScroll.addSubview(pinBand, positioned: .above, relativeTo: folderBand)
        tableScroll.contentView.postsBoundsChangedNotifications = true
        NotificationCenter.default.addObserver(self, selector: #selector(listScrolled), name: NSView.boundsDidChangeNotification, object: tableScroll.contentView)
        basePageScroll = tableScroll.verticalPageScroll
    }

    @objc private func listScrolled() {
        // 가로로 밀렸으면 띠의 줄도 다시 놓는다
        if table.frozenRows > 0, abs(table.visibleRect.minX - pinBand.shiftX) > 0.5 { refreshPinBand() } else { placePinBand() }
        refreshFolderBand(rebuild: false)
    }

    // ── 트리 보기에서 목록 위에 붙은 폴더 줄 (#225) ──

    /// 붙은 폴더 줄을 셈할 목록과 높이들. 목록 보기의 트리에서만 (고정한 줄처럼 간단히 보기에는 붙지 않는다)
    private var stuckList: (list: Listing, heights: Listing.RowHeights)? {
        guard tab.stop == .list, tab.treeActive, tab.error == nil, let l = tab.listing, l.count > 0, table.numberOfRows == l.count else { return nil }
        let clip = tableScroll.contentView
        return (l, .init(row: Tok.row, head: FileRowView.bandHeight, list: clip.bounds.height - clip.contentInsets.top - clip.contentInsets.bottom))
    }

    /// 지금 스크롤에 맞는 폴더 줄들을 띠에 놓는다. 붙는 줄이 그대로면 자리만 옮기고, 목록을 다시 채웠으면(rebuild) 줄도 새로 만든다
    private func refreshFolderBand(rebuild: Bool) {
        var found: [Listing.StuckRow] = []
        if !tableScroll.isHidden, let s = stuckList {
            found = s.list.stuckRows(s.heights, scroll: max(0, table.visibleTop - table.rect(ofRow: 0).minY))
        }
        guard let first = found.first, let last = found.last else {
            if !folderBand.isHidden { folderBand.isHidden = true }
            // 감춘 동안 목록이 바뀔 수 있다: 지난 줄을 남겨 두지 않는다
            if !folderBand.rows.isEmpty { folderBand.setRows([], shiftX: 0) }
            return
        }
        let shift = table.visibleRect.minX
        if rebuild || folderBand.tableRows != found.map(\.row) || abs(shift - folderBand.shiftX) > 0.5 {
            folderBand.setRows(found.map { bandLine($0.row, shift: shift, y: 0, heads: false) }, shiftX: shift, clipped: true)
        }
        let clip = tableScroll.contentView, base = first.seenTop
        var f = clip.frame
        f.size.height = last.seenBottom - base + 1
        f.origin.y = tableScroll.isFlipped ? clip.frame.minY + clip.contentInsets.top + base : clip.frame.maxY - clip.contentInsets.top - base - f.height
        if folderBand.frame != f {
            folderBand.frame = f
            folderBand.needsDisplay = true
        }
        folderBand.place(found, base: base)
        if folderBand.isHidden { folderBand.isHidden = false }
    }

    /// 붙은 폴더 줄을 한 번 누른 뒤에 할 일을 기억한다: 목록이 움직여 두 번째 누름은 다른 줄 위일 수 있다
    private enum FolderPress {
        /// 그 폴더(항목 열쇠)의 제자리로 갔다: 한 번 더 누르면 그 폴더로 들어간다
        case jumped(String)
        /// ▾로 접었다: 한 번 더 눌러도 아무것도 하지 않는다
        case folded
    }
    private var folderPress: FolderPress?

    /// 붙은 폴더 줄을 눌렀다 뗐다: 그 폴더의 제자리로
    private func jumpToFolder(row: Int) {
        guard let l = tab.listing, row < l.count else { return }
        folderPress = .jumped(l.key(at: row))
        table.scrollRowToVisible(row)
    }

    /// 붙은 폴더 줄을 누른 데 이어진 두 번째 누름이면 처음 누른 폴더에 하고 true. 그 밖의 누름은 목록·띠가 받는다
    private func secondPress(_ event: NSEvent) -> Bool {
        let pressed = folderPress
        folderPress = nil
        guard event.clickCount > 1, let pressed else { return false }
        if case .jumped(let key) = pressed, event.clickCount == 2, let row = tab.listing?.index(of: key) {
            select(rows: [row])
            openSelection()
        }
        return true
    }

    /// 맨 앞에 모인 고정한 항목들이 스크롤해도 목록 위에 남을지: 몇 줄인지와 그 높이 (분류를 켰으면 '고정됨' 머리글까지).
    /// 목록 보기에서만. 분류를 켰으면 첫 묶음이 바로 고정한 항목들일 때만 (Windows와 같다). 목록 높이의 절반을 넘으면 따라오지 않는다
    private func frozenPins() -> (rows: Int, height: CGFloat) {
        guard tab.stop == .list, tab.error == nil, let l = tab.listing, table.numberOfRows == l.count else { return (0, 0) }
        let n = l.leadingTops
        guard n > 0 else { return (0, 0) }
        if let first = l.sections.first, first.start != 0 || first.count != n { return (0, 0) }
        let h = table.rect(ofRow: n - 1).maxY - table.rect(ofRow: 0).minY
        let clip = tableScroll.contentView
        guard Listing.pinBandFreezes(h, listHeight: clip.bounds.height - clip.contentInsets.top - clip.contentInsets.bottom) else { return (0, 0) }
        return (n, h)
    }

    /// 아이콘 보기의 구역: 분류를 켰으면 묶음마다 (첫 묶음이 바로 고정한 항목들이면 그것이 따라온다).
    /// 분류를 켜지 않았으면 고정한 항목이 제 줄을 쓰고 나머지는 새 줄에서 (머리글 없는 두 구역. Windows와 같다)
    private func setGridSections(_ l: Listing?) {
        let secs = l?.sections ?? [], pins = l?.leadingTops ?? 0, total = l?.count ?? 0
        if let first = secs.first {
            grid.setSections(secs, heads: true, pinCount: pins > 0 && first.start == 0 && first.count == pins ? pins : 0)
        } else if pins > 0 {
            let rest = total > pins ? [ListSection(start: pins, count: total - pins, label: "")] : []
            grid.setSections([ListSection(start: 0, count: pins, label: "")] + rest, heads: false, pinCount: pins)
        } else {
            grid.setSections([], heads: true, pinCount: 0)
        }
    }

    /// 확인용: 목록·아이콘을 끝까지 내린다 (--snapshot --scroll-end)
    func debugScrollToEnd() {
        if tab.stop.isIcons { grid.scrollTop(to: grid.bounds.height) } else { table.scrollRowToVisible(table.numberOfRows - 1) }
    }

    /// 이름 고치기 칸을 따라오는 고정한 아이콘 위에 띄울 곳 (격자 밖: 스크롤해도 제자리)
    var gridHost: NSView { gridScroll }

    /// 고정한 줄을 띠에 다시 그린다 (목록을 다시 채웠을 때, 칸 크기·열 너비·날짜 꼴이 바뀌었을 때)
    func refreshPinBand() {
        let (n, h) = frozenPins()
        table.frozenRows = n
        table.frozenHeight = h
        // Page Up·Down은 띠와 붙은 폴더 줄에 가린 만큼 덜 넘긴다
        tableScroll.verticalPageScroll = basePageScroll + h + (stuckList.map { $0.list.stuckMax($0.heights) } ?? 0)
        let shift = table.visibleRect.minX
        let top = n > 0 ? table.rect(ofRow: 0).minY : 0
        pinBand.setRows((0..<n).map { bandLine($0, shift: shift, y: table.rect(ofRow: $0).minY - top, heads: true) }, shiftX: shift)
        placePinBand()
        refreshFolderBand(rebuild: true)
    }

    /// 목록의 그 줄을 띠에 놓을 같은 모양으로 만든다. y: 띠에서의 위 끝, heads: 분류 머리글 띠까지 (붙은 폴더 줄은 머리글을 빼고 줄만)
    private func bandLine(_ r: Int, shift: CGFloat, y: CGFloat, heads: Bool) -> PinBandView.Line {
        var rr = table.rect(ofRow: r)
        if !heads, bands[r] != nil {
            rr.origin.y += FileRowView.bandHeight
            rr.size.height -= FileRowView.bandHeight
        }
        let rv = FileRowView(frame: NSRect(x: rr.minX - shift, y: y, width: rr.width, height: rr.height))
        rv.setBand(heads ? bands[r] : nil, nextHasBand: heads && bands[r + 1] != nil)
        var cells: [FileCell] = []
        for (c, col) in table.tableColumns.enumerated() where !col.isHidden {
            guard let cell = makeCell(col.identifier, row: r) else { continue }
            let f = table.frameOfCell(atColumn: c, row: r)
            cell.frame = NSRect(x: f.minX - rr.minX, y: rv.isFlipped ? f.minY - rr.minY : rr.maxY - f.maxY, width: f.width, height: f.height)
            rv.addSubview(cell)
            cells.append(cell)
        }
        return .init(index: r, row: rv, cells: cells)
    }

    /// 확인용: 띠의 위 끝과 열 머리의 아래 끝 사이 (창 좌표. 붙어 있으면 0)
    var debugPinBandGap: CGFloat? { debugGap(pinBand) }
    /// 확인용: 붙은 폴더 줄의 띠의 위 끝과 열 머리의 아래 끝 사이 (고정한 줄의 띠가 없으면 0, 있으면 그 높이)
    var debugFolderBandGap: CGFloat? { debugGap(folderBand) }
    private func debugGap(_ band: NSView) -> CGFloat? {
        guard let header = table.headerView else { return nil }
        return header.convert(header.bounds, to: nil).minY - band.convert(band.bounds, to: nil).maxY
    }
    /// 확인용: 붙은 폴더 줄이 차지할 수 있는 줄 수와 그 줄 위에 비워 두는 높이
    func debugStuck(row: Int) -> (cap: Int, room: CGFloat) {
        guard let s = stuckList else { return (0, 0) }
        return (Int((s.list.stuckMax(s.heights) / Tok.row).rounded()), s.list.stuckRoom(s.heights, row: row))
    }
    /// 확인용: Page Up·Down이 남겨 두는 높이 (맥이 정한 것, 지금 것)
    var debugPageKeep: (base: CGFloat, now: CGFloat) { (basePageScroll, tableScroll.verticalPageScroll) }

    /// 띠를 목록의 위 끝(열 머리 아래)에 맞추고, 목록을 내렸을 때만 보인다 (고정한 줄의 이름을 고치는 동안은 늘)
    func placePinBand() {
        let clip = tableScroll.contentView
        let h = table.frozenHeight
        var f = clip.frame
        f.size.height = h + 1
        f.origin.y = tableScroll.isFlipped ? clip.frame.minY + clip.contentInsets.top : clip.frame.maxY - clip.contentInsets.top - f.height
        if pinBand.frame != f { pinBand.frame = f }
        let editing = renaming.map { $0.field.superview === pinBand } ?? false
        let show = h > 0 && !tableScroll.isHidden && (table.visibleTop > 0.5 || editing)
        if pinBand.isHidden == show { pinBand.isHidden = !show }
    }

    private func setUpGrid() {
        grid.pane = self
        bindFileActions(grid)
        gridScroll.documentView = grid
        gridScroll.hasVerticalScroller = true
        gridScroll.autohidesScrollers = true
        gridScroll.drawsBackground = true
        gridScroll.backgroundColor = Pal.pane
        gridScroll.borderType = .noBorder
        gridScroll.isHidden = true
    }

    /// 시작 화면: 스크롤 뷰 안에 둔다 (넘치면 스크롤). 여는 일은 이 칸이 한다
    private func setUpStart() {
        startScroll.documentView = startView
        startScroll.hasVerticalScroller = true
        startScroll.autohidesScrollers = true
        startScroll.drawsBackground = true
        startScroll.backgroundColor = Pal.pane
        startScroll.borderType = .noBorder
        startScroll.isHidden = true
        startView.onOpen = { [weak self] path, newTab in self?.openFromStart(path, newTab: newTab) }
        startView.onForget = { [weak self] in self?.onForgetRecent?($0) }
        startView.onTip = { [weak self] tip in
            // 가운데 단추로 다른 칸의 카드를 눌러도 그 칸에서 한다 (runTip은 지금 칸에서 한다)
            self?.becameActive()
            self?.onTip?(tip)
        }
        startView.onActivate = { [weak self] in self?.becameActive() }
        startView.onTab = { [weak self] step in self.map { $0.delegate?.paneCycle($0, by: step) ?? false } ?? false }
        startView.onType = { [weak self] in self?.typeToFilter($0) ?? false }
    }

    /// 시작 화면에서 고른 곳을 연다: 이 탭에서(시작 화면을 그 폴더로 채운다), 또는 새 탭에서. 없어진 곳이면 알리고 최근 위치에서 뺀다
    func openFromStart(_ path: String, newTab: Bool) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir), dir.boolValue else {
            toast.show("‘\(Fmt.displayName(path))’ 폴더를 찾을 수 없어요")
            onForgetRecent?(path)
            return
        }
        if newTab { self.newTab(path: path) } else { go(path); focus() }
    }

    /// 시작 화면에 보일 것이 바뀌었다 (고정·Global·최근 위치·디스크): 지금 탭이 시작 화면이면 다시 그린다
    func refreshStart() {
        guard tab.isStart else { return }
        startView.data = startData()
        updateStatus()
    }

    override func viewDidLayout() {
        super.viewDidLayout()
        hideColumns()
        fitColumns()
        refreshPinBand()
        // 칸 높이가 바뀌면 고정한 아이콘이 따라올지도 바뀔 수 있다
        if tab.stop.isIcons { grid.flow.recheck() }
    }

    /// 간단히 보기는 이름만. 목록 보기는 칸이 좁으면 종류 → 크기 → 날짜 차례로 숨긴다 (이름이 읽히게. 시안: 기본 너비에서 560보다 좁으면 종류).
    /// 좁은 칸을 옆으로 밀어 보면(wideCols) 숨기지 않는다
    private func hideColumns() {
        guard !tab.stop.isIcons else { return }
        let hide: Set<String> = tab.stop == .compact ? ["date", "size", "kind"]
            : wideCols ? [] : (colWidths ?? ColWidths()).hidden(avail: view.bounds.width)
        for id in ["date", "size", "kind"] {
            let c = columns[.init(id)]
            if c?.isHidden != hide.contains(id) { c?.isHidden = hide.contains(id) }
        }
    }

    /// 열 머리의 경계를 끌어 너비를 바꿨다: 기억하고 저장하게 알린다 (이름 열은 남는 자리를 쓰니 적지 않는다)
    func tableViewColumnDidResize(_ notification: Notification) {
        // 따라오는 고정한 줄과 붙은 폴더 줄의 칸도 새 너비로
        if table.frozenRows > 0 || !folderBand.rows.isEmpty { refreshPinBand() }
        guard let c = notification.userInfo?["NSTableColumn"] as? NSTableColumn, !c.isHidden else { return }
        var w = colWidths ?? ColWidths()
        switch c.identifier.rawValue {
        case "date": w.date = c.width
        case "size": w.size = c.width
        case "kind": w.kind = c.width
        default: return
        }
        guard w != (colWidths ?? ColWidths()) else { return }
        colWidths = w
        view.needsLayout = true
        delegate?.paneDidChangeLook(self)
    }

    /// 확인용: 그 열을 그 너비로 끈 것처럼
    func debugDragColumn(_ id: String, to width: CGFloat) { columns[.init(id)]?.width = width }
    var debugHiddenColumns: [String] { ["date", "size", "kind"].filter { columns[.init($0)]?.isHidden == true } }
    func debugColumnWidth(_ id: String) -> CGFloat { columns[.init(id)]?.width ?? 0 }

    /// 이름 열이 남는 너비를 모두 쓴다 (목록이 칸보다 넓어져 오른쪽 열이 가려지지 않게).
    /// 좁은 칸을 옆으로 밀어 보면(wideCols, 목록 보기) 이름 열에 Windows와 같은 폭(Tok.nameScrollMin)은 남기고, 모자라면 목록이 칸보다 넓어져 옆으로 민다
    private func fitColumns() {
        guard let name = columns[.init("name")] else { return }
        let avail = tableScroll.contentView.bounds.width
        guard avail > 0 else { return }
        let scrolls = wideCols && tab.stop == .list
        // 이름 열이 이 폭보다 좁아지지 않게 (맥의 첫 열 맞추기도 이 아래로는 줄이지 않는다)
        let least = scrolls ? max(ColWidths.nameMin, Tok.nameScrollMin) : ColWidths.nameMin
        if name.minWidth != least { name.minWidth = least }
        let others = table.tableColumns.filter { $0 !== name && !$0.isHidden }.reduce(CGFloat(0)) { $0 + $1.width }
        let w = max(name.minWidth, floor(avail - others))
        if abs(name.width - w) > 0.5 { name.width = w }
    }

    /// 확인용: 목록이 옆으로 넘쳐 밀어 볼 수 있는가, 이름 열 폭
    var debugListOverflows: Bool { table.frame.width > tableScroll.contentView.bounds.width + 0.5 }
    var debugNameWidth: CGFloat { columns[.init("name")]?.width ?? 0 }

    // ── 탭 ──

    func selectTab(_ i: Int) {
        guard tabs.indices.contains(i), i != current else { return }
        pendingRename = nil
        rememberSelection()
        current = i
        refreshChrome()
        showBody()
        if tab.listing == nil && !tab.loading { loadCurrent() }
        delegate?.paneDidNavigate(self)
    }

    /// 다음·이전 탭 (끝에서 처음으로 돈다)
    func cycleTab(_ step: Int) {
        guard tabs.count > 1 else { return }
        selectTab((current + step + tabs.count) % tabs.count)
        focus()
    }

    /// ⌘T·탭 줄의 +: 설정의 새 탭 자리로 (기본은 시작 화면. Windows와 같다)
    func addTab() { newTab(path: newTabPlace()) }

    func newTab(path: String? = nil) {
        rememberSelection()
        let t = PaneTab(path: path ?? tab.path)
        t.stop = tab.stop
        t.tree = tab.tree
        t.sort = tab.sort
        tabs.insert(t, at: current + 1)
        current += 1
        refreshChrome()
        loadCurrent()
        focus()
        delegate?.paneDidNavigate(self)
    }

    /// 탭을 이 칸 안에서 옮긴다 (끌어 놓기). at은 옮기기 전 차례의 번호: 그 탭 앞에 넣는다 (끝이면 탭 수).
    /// 옮긴 탭이 지금 탭이 된다 (Windows와 같다). 옮긴 뒤의 번호를 돌려준다
    @discardableResult
    func moveTab(_ t: Int, before at: Int) -> Int {
        guard tabs.indices.contains(t) else { return t }
        let to = min(at > t ? at - 1 : at, tabs.count - 1)
        guard to != t else { return t }
        if t != current { selectTab(t) }
        tabs.insert(tabs.remove(at: t), at: to)
        current = to
        refreshChrome()
        delegate?.paneDidChangeLook(self)
        return to
    }

    /// 다른 칸으로 보낼 탭을 떼어 낸다 (끌어 놓기). 방문 기록·정렬·보기·거른 글자는 탭이 지닌 채로 간다.
    /// 칸에 하나뿐인 탭은 칸을 비울 수 없으니 남겨 두고, 같은 폴더의 새 탭을 준다 (Windows와 같다)
    func detachTab(_ t: Int) -> PaneTab? {
        guard tabs.indices.contains(t) else { return nil }
        guard tabs.count > 1 else {
            let copy = PaneTab(path: tab.path)
            copy.stop = tab.stop
            copy.tree = tab.tree
            copy.sort = tab.sort
            return copy
        }
        if t == current { rememberSelection() }
        let gone = tabs.remove(at: t)
        // 읽던 것은 버린다: 받는 칸이 다시 읽는다
        gone.loading = false
        gone.gen += 1
        if current >= tabs.count || t < current { current = max(0, current - 1) }
        refreshChrome()
        showBody()
        if tab.listing == nil && !tab.loading { loadCurrent() }
        delegate?.paneDidNavigate(self)
        return gone
    }

    /// 다른 칸에서 온 탭을 그 자리에 넣고 지금 탭으로 한다. 폴더는 다시 읽는다
    func attachTab(_ t: PaneTab, at i: Int) {
        rememberSelection()
        let at = min(max(i, 0), tabs.count)
        tabs.insert(t, at: at)
        current = at
        refreshChrome()
        // 온 탭의 목록과 고른 것을 바로 보인다: 다시 읽는 동안 앞 탭의 줄이 남아 있으면 고른 줄이 온 탭의 다른 항목을 가리킨다
        showBody()
        loadCurrent()
        focus()
        delegate?.paneDidNavigate(self)
    }

    private func rememberClosedTab(at i: Int) {
        let gone = tabs.remove(at: i)
        // 다시 열 수 있게 둔다 (방문 기록·정렬·보기는 그대로, 읽은 목록은 버린다)
        gone.listing = nil
        gone.loading = false
        gone.gen += 1
        closed.append((gone, i))
    }

    private func finishClosingTabs() {
        if closed.count > Self.closedKeep { closed.removeFirst(closed.count - Self.closedKeep) }
        refreshChrome()
        showBody()
        if tab.listing == nil && !tab.loading { loadCurrent() }
        delegate?.paneDidNavigate(self)
    }

    func closeTab(_ i: Int? = nil) {
        let i = i ?? current
        guard tabs.count > 1, tabs.indices.contains(i) else { NSSound.beep(); return }
        if i == current { rememberSelection() }
        rememberClosedTab(at: i)
        if current >= tabs.count || i < current { current = max(0, current - 1) }
        finishClosingTabs()
    }

    /// 다른 탭 모두 닫기·오른쪽 탭 닫기 (Windows close_tabs): 누른 탭은 남는다. 지금 탭이 닫히면 누른 탭이 지금 탭이 된다.
    /// 닫은 탭은 하나씩 다시 열 수 있다 (⇧⌘T: 앞의 것부터 있던 자리에)
    func closeTabs(keeping keep: Int, rightOnly: Bool) {
        guard tabs.indices.contains(keep) else { return }
        let targets = rightOnly ? Array(keep + 1 ..< tabs.count) : tabs.indices.filter { $0 != keep }
        guard !targets.isEmpty else { return }
        let kept = tabs[keep], was = tab
        if targets.contains(current) { rememberSelection() }
        // 뒤에서부터 빼야 앞의 번호가 그대로다
        for i in targets.reversed() { rememberClosedTab(at: i) }
        current = tabs.firstIndex { $0 === was } ?? tabs.firstIndex { $0 === kept } ?? 0
        finishClosingTabs()
    }

    /// 탭의 우클릭 메뉴 (Windows #164와 같은 줄). 누른 탭으로 바꾸지는 않는다 (브라우저와 같다). 쓸 수 없는 줄은 뺀다.
    /// "모두 닫기"는 두지 않았다: 맥 앱에는 빈 칸에 둘 시작 화면이 없다
    func tabMenu(_ t: Int) -> NSMenu? {
        guard tabs.indices.contains(t) else { return nil }
        let n = tabs.count, target = tabs[t]
        // 함께 고른 탭을 눌렀으면 닫기는 고른 탭 모두, "다른 탭"은 고르지 않은 탭이다 (#159). 메뉴를 열 때 고른 탭으로 한다
        let group = pickedTabs
        let picked = group.count > 1 && group.contains(t) ? group.count : 0
        menuPick = picked > 0 ? group.map { tabs[$0] } : []
        let menu = NSMenu()
        menu.autoenablesItems = false
        func add(_ title: String, _ action: Selector, key: String = "", mods: NSEvent.ModifierFlags = []) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
            item.keyEquivalentModifierMask = mods
            item.target = self
            // 번호가 아니라 탭 자체를 들고 간다: 메뉴가 떠 있는 동안 탭이 바뀌어도 누른 탭에 한다
            item.representedObject = target
            menu.addItem(item)
        }
        // 마지막 탭은 닫지 않는다 (⌘W도 칸의 마지막 탭은 칸·창을 닫는다)
        if n > 1 {
            add(picked > 0 ? "고른 탭 \(picked)개 닫기" : "닫기", #selector(tabMenuClose(_:)), key: "w", mods: .command)
            if picked < n { add(picked > 0 ? "나머지 탭 닫기" : "다른 탭 모두 닫기", #selector(tabMenuCloseOthers(_:))) }
        }
        if t + 1 < n { add("오른쪽 탭 닫기", #selector(tabMenuCloseRight(_:))) }
        // 모두 닫으면 칸을 비울 수 없으니 시작 화면 탭 하나를 남긴다 (Windows와 같다)
        if !(n == 1 && target.isStart) { add("모두 닫기", #selector(tabMenuCloseAll(_:))) }
        // 다른 칸으로 옮기기 (#159): 칸 번호는 명령 메뉴의 "N번 칸"과 같다. 고른 탭이면 모두 옮긴다.
        // 칸에 하나뿐인 탭은 옮기면 칸이 비니 두지 않는다 (끌면 같은 위치를 새 탭으로 연다)
        if let slot = delegate?.paneSlot(self), slot.count > 1, n > 1 {
            if !menu.items.isEmpty { menu.addItem(.separator()) }
            for q in 0 ..< slot.count where q != slot.index {
                add("\(q + 1)번 칸으로 옮기기", #selector(tabMenuMove(_:)))
                menu.items.last?.tag = q
            }
        }
        if canReopenTab {
            if !menu.items.isEmpty { menu.addItem(.separator()) }
            add("닫은 탭 다시 열기", #selector(tabMenuReopen(_:)), key: "t", mods: [.command, .shift])
        }
        // 시작 화면 탭에는 경로가 없다
        guard !target.isStart else { return menu.items.isEmpty ? nil : menu }
        if !menu.items.isEmpty { menu.addItem(.separator()) }
        add("경로 복사", #selector(tabMenuCopyPath(_:)))
        // 책갈피 단추 대신 (Windows #181). 압축 파일 안은 고정하지 않는다
        if Archive.of(target.path) == nil { add("이 공간에 고정", #selector(tabMenuPin(_:))) }
        return menu
    }

    /// 확인용: 탭 줄의 그 탭 위에서 오른쪽 단추를 누른 것처럼 (맥이 탭 줄에 묻는 메뉴)
    func debugRightClickTab(_ t: Int) -> NSMenu? {
        guard let win = view.window else { return nil }
        strip.layoutSubtreeIfNeeded()
        let r = strip.slotRect(t)
        let at = strip.convert(NSPoint(x: r.midX, y: r.midY), to: nil)
        guard let e = NSEvent.mouseEvent(with: .rightMouseDown, location: at, modifierFlags: [], timestamp: 0, windowNumber: win.windowNumber,
                                         context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { return nil }
        return strip.menu(for: e)
    }

    private func menuTab(_ sender: NSMenuItem) -> Int? {
        guard let t = sender.representedObject as? PaneTab else { return nil }
        return tabs.firstIndex { $0 === t }
    }

    /// 메뉴를 열 때 함께 고른 탭 (#159. 고른 탭을 누르지 않았으면 비었다)
    private var menuPick: [PaneTab] = []

    /// 메뉴를 열 때 고른 탭을 다시 고른다 (그사이 고른 것이 바뀌었어도). 고른 탭으로 할 일이면 true
    private func restoreMenuPick() -> Bool {
        guard !menuPick.isEmpty else { return false }
        let group = menuPick.compactMap { t in tabs.firstIndex { $0 === t } }
        menuPick = []
        guard group.contains(current) else { return false }
        setPick(group)
        return pickedTabs.count > 1
    }

    @objc private func tabMenuClose(_ sender: NSMenuItem) {
        guard let t = menuTab(sender) else { return }
        if restoreMenuPick() { closePicked() } else { closeTab(t) }
    }
    @objc private func tabMenuCloseOthers(_ sender: NSMenuItem) {
        guard let t = menuTab(sender) else { return }
        if restoreMenuPick() { closeUnpicked() } else { closeTabs(keeping: t, rightOnly: false) }
    }
    @objc private func tabMenuMove(_ sender: NSMenuItem) {
        guard let t = menuTab(sender) else { return }
        let group = restoreMenuPick() ? pickedTabs : [t]
        delegate?.paneMoveTabs(self, group, toPane: sender.tag)
    }
    @objc private func tabMenuCloseRight(_ sender: NSMenuItem) { if let t = menuTab(sender) { closeTabs(keeping: t, rightOnly: true) } }
    @objc private func tabMenuCloseAll(_ sender: NSMenuItem) { closeAllTabs() }

    /// 탭 메뉴의 모두 닫기: 시작 화면 탭 하나를 남기고 모두 닫는다 (Windows close_tabs의 All. 닫은 탭은 하나씩 ⇧⌘T로)
    func closeAllTabs() {
        guard !(tabs.count == 1 && tab.isStart) else { return }
        let fresh = PaneTab(path: PaneTab.startPath)
        fresh.sort = tab.sort
        fresh.stop = tab.stop
        fresh.tree = tab.tree
        tabs.append(fresh)
        closeTabs(keeping: tabs.count - 1, rightOnly: false)
    }
    @objc private func tabMenuReopen(_ sender: NSMenuItem) { reopenClosedTab() }
    @objc private func tabMenuCopyPath(_ sender: NSMenuItem) { if let t = menuTab(sender) { copyFolderPath(of: tabs[t]) } }
    @objc private func tabMenuPin(_ sender: NSMenuItem) {
        guard let t = menuTab(sender) else { return }
        (view.window?.windowController as? MainWindowController)?.pinFolder(tabs[t].path, note: self)
    }

    // ── 탭 여러 개 고르기 (#159, Windows와 같은 규칙) ──

    /// ⌘·⇧+클릭으로 함께 고른 탭 (지금 탭 말고)과 그때의 지금 탭. 지금 탭이 바뀌면 풀린다. 저장하지 않는다
    private var pick: (anchor: PaneTab, tabs: [PaneTab])?

    /// 고른 탭 번호 (작은 것부터). 지금 탭은 늘 든다: 고른 것이 없으면 지금 탭 하나. 닫히거나 옮겨진 탭은 건너뛴다
    var pickedTabs: [Int] {
        guard let p = pick, p.anchor === tab else { return [current] }
        return tabs.indices.filter { i in i == current || p.tabs.contains { $0 === tabs[i] } }
    }

    /// 이 탭 번호들을 고른 것으로 둔다 (지금 탭은 따로 넣지 않아도 든다)
    func setPick(_ picked: [Int]) {
        let others = picked.filter { tabs.indices.contains($0) && $0 != current }.map { tabs[$0] }
        pick = others.isEmpty ? nil : (tab, others)
        showPick()
    }

    func clearPick() {
        guard pick != nil else { return }
        pick = nil
        showPick()
    }

    private func showPick() {
        let p = pickedTabs
        strip.picked = p.count > 1 ? Set(p) : []
    }

    /// 탭을 ⌘(add)·⇧(range)+클릭했다: 넣고 빼기, 지금 탭부터 누른 탭까지 (지금 탭은 바뀌지 않는다)
    func pickClick(_ t: Int, add: Bool, range: Bool) {
        guard tabs.indices.contains(t) else { return }
        becameActive()
        setPick(TabPick.click(n: tabs.count, active: current, picked: pickedTabs, tab: t, add: add, range: range))
    }

    /// 탭 t를 닫는다. t가 함께 고른 탭이면 고른 탭을 모두 닫는다 (⌘W·가운데 단추·×)
    func closeTabOrPicked(_ t: Int? = nil) {
        let t = t ?? current
        let group = pickedTabs
        if group.count > 1 && group.contains(t) { closePicked() } else { closeTab(t) }
    }

    /// 고른 탭을 함께 닫는다. 지금 탭도 닫히니 그 자리 뒤의 첫 남은 탭이 지금 탭이 된다.
    /// 칸의 모든 탭이면 모두 닫기처럼 시작 화면 탭 하나를 남긴다. 닫은 탭은 하나씩 ⇧⌘T로 다시 연다
    func closePicked() {
        let group = pickedTabs
        pick = nil
        guard let next = TabPick.activeAfterClose(n: tabs.count, active: current, closing: group) else { return closeAllTabs() }
        rememberSelection()
        // 뒤에서부터 빼야 앞의 번호가 그대로다
        for i in group.reversed() { rememberClosedTab(at: i) }
        current = next
        finishClosingTabs()
    }

    /// 고른 탭만 남기고 나머지 탭을 닫는다 (탭 메뉴의 "나머지 탭 닫기"). 지금 탭은 고른 것에 들어 있어 그대로다
    func closeUnpicked() {
        let group = pickedTabs
        let targets = tabs.indices.filter { !group.contains($0) }
        guard !targets.isEmpty else { return }
        let was = tab
        for i in targets.reversed() { rememberClosedTab(at: i) }
        current = tabs.firstIndex { $0 === was } ?? 0
        finishClosingTabs()
    }

    /// 고른 탭을 이 칸 안에서 한 덩어리로 원래 차례의 at 앞으로 옮긴다 (끌어 놓기). 지금 탭과 고른 것은 그대로다.
    /// 옮긴 뒤 그 탭(번호 t)의 번호를 돌려준다
    @discardableResult
    func movePicked(holding t: Int, before at: Int) -> Int {
        let group = pickedTabs
        let held = tabs.indices.contains(t) ? tabs[t] : tab
        let order = TabPick.movedOrder(n: tabs.count, picked: group, at: at)
        guard order.count == tabs.count, order != Array(tabs.indices) else { return t }
        let was = tab, keep = pick
        tabs = order.map { tabs[$0] }
        current = tabs.firstIndex { $0 === was } ?? 0
        pick = keep
        refreshChrome()
        delegate?.paneDidChangeLook(self)
        return tabs.firstIndex { $0 === held } ?? t
    }

    /// 다른 칸으로 보낼 탭 여럿(번호, 작은 것부터)을 떼어 낸다 (#159. 탭 메뉴의 칸으로 옮기기, 함께 끌기).
    /// 지금 탭이 떠나면 그 자리 뒤의 첫 남은 탭이 지금 탭이 된다. 칸의 탭을 모두 떼면 시작 화면 탭 하나를 남긴다
    func detachTabs(_ group: [Int]) -> [PaneTab] {
        let group = group.filter { tabs.indices.contains($0) }
        guard !group.isEmpty else { return [] }
        let next = TabPick.activeAfterClose(n: tabs.count, active: current, closing: group)
        if group.contains(current) { rememberSelection() }
        let look = tab
        var gone: [PaneTab] = []
        for i in group.reversed() {
            let t = tabs.remove(at: i)
            // 읽던 것은 버린다: 받는 칸이 다시 읽는다
            t.loading = false
            t.gen += 1
            gone.insert(t, at: 0)
        }
        if let next {
            current = next
        } else {
            let fresh = PaneTab(path: PaneTab.startPath)
            fresh.sort = look.sort
            fresh.stop = look.stop
            fresh.tree = look.tree
            tabs = [fresh]
            current = 0
        }
        pick = nil
        refreshChrome()
        showBody()
        if tab.listing == nil && !tab.loading { loadCurrent() }
        delegate?.paneDidNavigate(self)
        return gone
    }

    /// 다른 칸에서 온 탭 여럿을 at 자리에 넣는다. k번째 것이 지금 탭이 되고, 여럿이면 고른 채로 둔다 (#159). 폴더는 다시 읽는다
    func attachTabs(_ list: [PaneTab], at i: Int, current k: Int) {
        guard !list.isEmpty else { return }
        rememberSelection()
        let at = min(max(i, 0), tabs.count)
        tabs.insert(contentsOf: list, at: at)
        current = at + min(max(k, 0), list.count - 1)
        let now = tab
        pick = list.count > 1 ? (now, list.filter { $0 !== now }) : nil
        refreshChrome()
        showBody()
        loadCurrent()
        focus()
        delegate?.paneDidNavigate(self)
    }

    /// 닫은 탭들 (앱이 켜 있는 동안, 이 칸에서. 최근 것이 뒤)과 그 탭이 있던 자리
    private var closed: [(tab: PaneTab, index: Int)] = []
    private static let closedKeep = 20

    var canReopenTab: Bool { !closed.isEmpty }

    /// ⇧⌘T: 방금 닫은 탭을 있던 자리에 다시 연다 (방문 기록·정렬·보기까지). 폴더는 다시 읽는다
    func reopenClosedTab() {
        guard let last = closed.popLast() else { NSSound.beep(); return }
        rememberSelection()
        let at = min(last.index, tabs.count)
        tabs.insert(last.tab, at: at)
        current = at
        refreshChrome()
        loadCurrent()
        focus()
        delegate?.paneDidNavigate(self)
    }

    // ── 이동 ──

    var canGoBack: Bool { !tab.back.isEmpty }
    var canGoForward: Bool { !tab.forward.isEmpty }
    var canGoUp: Bool { tab.path != "/" && !tab.isStart }

    func go(_ path: String, select: String? = nil) {
        let t = tab
        guard path != t.path else {
            // 같은 폴더면 고르기만 한다 (찾은 파일이 지금 폴더에 있을 때)
            if let select {
                t.selection = [select]
                restoreSelection()
            }
            return
        }
        rememberSelection()
        t.back.append(t.path)
        t.forward.removeAll()
        t.path = path
        t.selection = select.map { [$0] } ?? []
        loadCurrent()
        delegate?.paneDidNavigate(self)
    }

    func goBack() {
        let t = tab
        guard let to = t.back.popLast() else { return }
        t.forward.append(t.path)
        let from = t.path
        t.path = to
        t.selection = Self.child(toward: from, from: to).map { [$0] } ?? []
        loadCurrent()
        delegate?.paneDidNavigate(self)
    }

    func goForward() {
        let t = tab
        guard let to = t.forward.popLast() else { return }
        t.back.append(t.path)
        t.path = to
        t.selection = []
        loadCurrent()
        delegate?.paneDidNavigate(self)
    }

    func goUp() {
        guard canGoUp else { return }
        let from = tab.path
        go((from as NSString).deletingLastPathComponent, select: (from as NSString).lastPathComponent)
    }

    /// ancestor 바로 아래에서 current 쪽으로 가는 이름 (pane::child_toward와 같은 규칙)
    static func child(toward current: String, from ancestor: String) -> String? {
        let base = ancestor.hasSuffix("/") ? ancestor : ancestor + "/"
        guard current.hasPrefix(base) else { return nil }
        return current.dropFirst(base.count).split(separator: "/").first.map(String.init)
    }

    func reload() {
        rememberSelection()
        loadCurrent()
    }

    /// 폴더 dir이 바뀌었다 (폴더 감시): 그 폴더를 연 지금 탭은 다시 읽고, 숨은 탭은 고를 때 다시 읽는다
    func folderChanged(_ dir: String) {
        linkShelf.folderChanged(dir)
        for (i, t) in tabs.enumerated() where t.path == dir || (t.treeActive && t.expanded.contains(dir)) {
            if i == current && renaming != nil {
                reloadAfterRename = true  // 고치는 칸이 흔들리지 않게 끝난 뒤에 읽는다
            } else if i == current {
                reload()
            } else {
                forget(t)
            }
        }
    }

    /// 그 폴더를 보이는 숨은 탭(지금 탭 말고)의 목록만 버린다: 고를 때 다시 읽는다 (숨기기처럼 지금 탭은 이미 다시 읽었을 때)
    func forgetBackgroundTabs(showing dir: String) {
        for (i, t) in tabs.enumerated() where i != current && (t.path == dir || (t.treeActive && t.expanded.contains(dir))) { forget(t) }
    }

    /// 숨은 탭의 목록을 버린다: 고를 때 다시 읽는다. 읽는 중이던 것도 버린다 (그 결과는 바뀌기 전의 모습일 수 있다)
    private func forget(_ t: PaneTab) {
        t.gen += 1
        t.loading = false
        t.listing = nil
    }

    /// 숨김 파일 보기가 바뀌었다: 지금 탭은 다시 읽고, 숨은 탭은 고를 때 다시 읽는다
    func setShowHidden(_ on: Bool) {
        showHidden = on
        for (i, t) in tabs.enumerated() where i != current { forget(t) }
        reload()
    }

    /// 앱이 다시 앞에 왔다: 다른 앱이 파일의 내용을 고친 것은 폴더 감시에 오지 않으니 (폴더에 생기고 없어지는 것만 온다) 다시 읽는다.
    /// 지금 탭은 바로 (이름을 고치는 중이면 끝난 뒤에), 숨은 탭은 고를 때
    func refreshAfterAway() {
        var seen: [String] = []
        for t in tabs where !seen.contains(t.path) {
            seen.append(t.path)
            folderChanged(t.path)
        }
    }

    // ── 읽기 ──

    func loadCurrent() {
        let t = tab
        if t.isStart {
            // 시작 화면은 읽을 것이 없다: 보일 것(디스크 남은 자리 포함)을 새로 모아 그린다
            t.gen += 1
            t.loading = false
            t.listing = nil
            t.error = nil
            if afterLoad?.tab === t { afterLoad = nil }
            refreshChrome()
            delegate?.paneWillLoad(self)
            showBody()
            return
        }
        t.gen += 1
        let gen = t.gen
        t.loading = true
        let path = t.path, hidden = showHidden, sort = t.sort
        if t.listing?.path != path { linkShelf.load(place: nil, showHidden: hidden, order: sort) }
        let branches: Set<String> = t.treeActive ? t.expanded : []
        refreshChrome()
        delegate?.paneWillLoad(self)
        let watch = watch
        Task { [weak self] in
            let result = await Task.detached(priority: .userInitiated) {
                // 감시가 먼저 걸려야 읽는 사이의 변화도 알림으로 온다
                watch?.wait(path)
                let result = Listing.load(path: path, showHidden: hidden, sort: sort)
                if case .success(let l) = result { l.loadBranches(branches, showHidden: hidden, sort: sort, watch: watch) }
                return result
            }.value
            self?.apply(result, to: t, gen: gen, sort: sort)
        }
    }

    /// sort는 읽을 때 쓴 순서다: 읽는 사이에 정렬·분류를 바꿨으면 지금 것으로 다시 늘어놓는다
    private func apply(_ result: Result<Listing, CoreError>, to t: PaneTab, gen: Int, sort: SortOrder) {
        guard t.gen == gen else { return }
        t.loading = false
        switch result {
        case .success(let l):
            // 걸러 보는 중이면 새로 읽은 목록도 거른다 (다시 늘어놓기까지 함께 한다)
            if !t.filter.isEmpty { l.filter(t.filter, t.sort) } else if t.sort != sort { l.resort(t.sort) }
            t.listing = l
            if t.treeActive {
                t.expanded = l.opened
                if t === tab, let error = l.treeError { toast.show(error) }
            }
            t.error = nil
            delegate?.paneDidRead(self, listing: l)
        case .failure(let e):
            t.listing = nil
            t.error = e.message
        }
        // 이 탭의 것이면 꺼낸다: 가려진 사이에 읽었으면 하지 않고 버린다
        let next = afterLoad?.tab === t ? afterLoad : nil
        if next != nil { afterLoad = nil }
        guard t === tab else { return }
        showBody()
        refreshChrome()
        if let wait = pendingRename {
            pendingRename = nil
            if wait.tab === t && t.path == wait.dir { beginRename(named: wait.name) }
        }
        if let next, t.path == next.dir, t.error == nil { next.run() }
    }

    // ── 보이기 ──

    func syncLinkWatch() { delegate?.paneWillLoad(self) }

    func refreshLinks(force: Bool = false) {
        linkShelf.load(place: linkZones && canChangeFiles && !tab.isStart ? tab.path : nil, showHidden: showHidden, order: tab.sort, force: force)
    }

    /// Link 함께 보기를 켜거나 끈다 (#168): 지금 탭은 바로 맞추고, 숨은 탭은 고를 때 맞춘다 (showBody가 refreshLinks를 부른다)
    func setLinkZones(_ on: Bool) {
        guard linkZones != on else { return }
        linkZones = on
        refreshLinks(force: true)
    }

    private func showBody() {
        refreshLinks()
        let t = tab
        startScroll.isHidden = !t.isStart
        if t.isStart {
            tableScroll.isHidden = true
            gridScroll.isHidden = true
            pinBand.isHidden = true
            folderBand.isHidden = true
            message.isHidden = true
            startView.filter = t.filter
            startView.data = startData()
            updateStatus()
            delegate?.paneDidSelect(self)
            return
        }
        let icons = t.stop.isIcons
        tableScroll.isHidden = icons
        gridScroll.isHidden = !icons
        let compact = t.stop == .compact
        hideColumns()
        table.headerView = compact ? nil : (table.headerView ?? FileHeaderView(frame: NSRect(x: 0, y: 0, width: 200, height: Tok.headerH)))
        fitColumns()
        updateHeaders()
        restoring = true
        // 분류 머리글: 목록 보기에서 묶음의 첫 줄 위에 띠로 붙는다 (간단히 보기는 묶음을 순서로만 보인다)
        bands = t.stop == .list ? Dictionary((t.listing?.sections ?? []).map { ($0.start, $0.label) }, uniquingKeysWith: { a, _ in a }) : [:]
        if icons {
            setGridSections(t.listing)
            grid.iconSize = t.stop.iconSize ?? 80
            grid.reloadData()
        } else {
            table.reloadData()
        }
        // 고르기 전에: 고른 줄로 스크롤할 때 따라오는 고정한 줄을 셈한다
        refreshPinBand()
        restoreSelection()
        restoring = false
        let count = t.listing?.count ?? 0
        if let e = t.error {
            showMessage(e)
        } else if let l = t.listing, count == 0, !t.filter.isEmpty, l.total > 0 {
            showMessage("‘\(t.filter)’에 맞는 것이 없어요")
        } else if let l = t.listing, count == 0 {
            // 숨김 파일만 든 폴더는 비어 있지 않다 (Windows와 같은 말)
            showMessage(l.total == 0 && l.hiddenCount > 0 ? "숨김 항목만 있어요" : "폴더가 비어 있어요")
        } else {
            message.isHidden = true
        }
        updateStatus()
        delegate?.paneDidSelect(self)
    }

    private func showMessage(_ text: String) {
        message.attributedStringValue = NSAttributedString(string: text, attributes: TypeStyle.body.attrs(Pal.dim, align: .center, truncate: .byWordWrapping))
        message.isHidden = false
    }

    /// 보일 이름만 바뀌었다 (Link의 번호 폴더): 탭 제목과 경로 줄을 다시 적는다
    func refreshTitles() {
        strip.items = tabs.map { .init(title: $0.title, path: $0.path) }
        pathBar.crumbs = tab.isStart ? [] : Self.crumbs(for: tab.path)
    }

    private func refreshChrome() {
        strip.items = tabs.map { .init(title: $0.title, path: $0.path) }
        strip.current = current
        // 지금 탭이 바뀌면 고른 탭은 풀린다 (#159. 여러 탭을 다루는 쪽은 뒤에 다시 고른다)
        if let p = pick, p.anchor !== tab { pick = nil }
        showPick()
        pathBar.crumbs = tab.isStart ? [] : Self.crumbs(for: tab.path)
        pathBar.backButton.isEnabled = canGoBack
        pathBar.forwardButton.isEnabled = canGoForward
        pathBar.upButton.isEnabled = canGoUp
        foot.setView(tab.stop)
        // 시작 화면에는 보기 방식이 없다 (Windows와 같다)
        foot.viewButton.isHidden = tab.isStart
        syncAddressField()
        syncFilterField()
        updateStatus()
    }

    private func updateHeaders() {
        for (id, key) in [("name", SortKey.name), ("date", .modified), ("size", .size), ("kind", .kind)] {
            (columns[.init(id)]?.headerCell as? FileHeaderCell)?.sortedAscending = tab.sort.key.column == key ? !tab.sort.desc : nil
        }
        // 만든 날짜로 보는 동안에는 날짜 열이 만든 날짜를 보인다 (pane::Arrange::date_of)
        columns[.init("date")]?.title = tab.sort.key == .created ? "만든 날짜" : "수정한 날짜"
        table.headerView?.needsDisplay = true
    }

    private func updateStatus() {
        if tab.isStart {
            foot.status = ""
            strip.filterCount = "\(startView.items.count)개"
            return
        }
        guard let l = tab.listing else { foot.status = tab.loading ? "읽는 중…" : ""; strip.filterCount = ""; return }
        // 탭을 바꾸거나 닫은 직후에는 표가 아직 앞 탭의 선택을 지닌다: 이 목록에 없는 줄은 뺀다 (선택 항목 읽기와 같게)
        let rows = selectedRows.filter { $0 < l.count }
        let bytes = rows.reduce(UInt64(0)) { s, i in let it = l[i]; return s + (it.isDir ? 0 : it.size) }
        // 걸러 보는 중이고 고른 것이 없으면 몇 개 가운데 몇 개가 남았는지
        foot.status = !tab.filter.isEmpty && rows.isEmpty ? "\(l.total)개 중 \(l.count)개" : Fmt.status(total: l.count, selected: rows.count, selectedBytes: bytes)
        // 거르기 칩 안의 개수: 남은 개수, 고른 것이 있으면 "고른/남은개" (Windows filter_count_text와 같다)
        strip.filterCount = rows.isEmpty ? "\(l.count)개" : "\(rows.count)/\(l.count)개"
    }

    // ── 경로 입력 ──

    /// 경로 입력을 연 탭과 그때의 경로: 치는 동안 탭이나 폴더가 바뀌면 그만둔다 (Windows와 같다)
    private weak var addressTab: PaneTab?
    private var addressPath = ""
    /// 공유 주소(smb:// 따위)는 맥에 맡겨 연다 (시험은 가짜로 바꾼다)
    var openURL: (URL) -> Void = { Launch.open($0) }

    /// ⌘L, 경로 막대의 빈 곳: 경로 조각 자리에 입력 칸을 열고 지금 경로를 모두 고른 채로 키보드를 준다
    func beginAddress() {
        endRename()
        addressTab = tab
        addressPath = tab.path
        // 시작 화면에는 경로가 없다: 빈 칸으로 연다
        pathBar.addressField.stringValue = tab.isStart ? "" : tab.path
        pathBar.addressing = true
        view.window?.makeFirstResponder(pathBar.addressField)
        pathBar.addressField.currentEditor()?.selectAll(nil)
    }

    /// 경로 입력을 닫는다 (가지 않는다). 열려 있지 않았으면 false
    @discardableResult
    func endAddress() -> Bool {
        guard pathBar.addressing else { return false }
        let typing = pathBar.addressField.currentEditor() != nil
        pathBar.addressing = false
        addressTab = nil
        if typing { focus() }
        return true
    }

    /// 친 경로로 간다. 규칙은 ⌘K에 경로를 칠 때와 같다: ~는 홈, 폴더는 들어가고 파일은 그 폴더에서 고른다.
    /// 더해서 앞뒤 빈칸과 따옴표는 떼고, /나 ~로 시작하지 않으면 지금 폴더에서 센다. 없으면 알린다
    func commitAddress(_ typed: String) {
        endAddress()
        var text = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        for q in ["\"", "'"] where text.count >= 2 && text.hasPrefix(q) && text.hasSuffix(q) { text = String(text.dropFirst().dropLast()) }
        guard !text.isEmpty else { return }
        if text.contains("://") {
            if let url = URL(string: text) ?? text.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed).flatMap(URL.init(string:)) { openURL(url) }
            return
        }
        var path = (text as NSString).expandingTildeInPath
        if !path.hasPrefix("/") { path = ((tab.isStart ? NSHomeDirectory() : tab.path) as NSString).appendingPathComponent(path) }
        // . 과 .. 만 정리한다 (standardizingPath는 /private도 떼어 /private/var/… 가 다른 경로로 보인다)
        path = URL(fileURLWithPath: path).standardized.path
        var dir: ObjCBool = false
        if FileManager.default.fileExists(atPath: path, isDirectory: &dir) {
            if dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) {
                go(path)
            } else {
                go((path as NSString).deletingLastPathComponent, select: (path as NSString).lastPathComponent)
            }
        } else if let zip = Archive.of(path), zip != path {
            go(path)  // 압축 파일 안의 길
        } else {
            toast.show("‘\(Fmt.displayPath(path))’을(를) 찾을 수 없어요", sticky: true)
        }
    }

    /// 경로 입력의 Tab 완성: 마지막 마디를 그 글자로 시작하는 폴더 이름으로 채운다 (맥의 "폴더로 이동"·셸과 같은 방식).
    /// 하나면 그 이름과 "/", 여럿이면 함께 시작하는 데까지. 폴더만 본다 (파일·앱 같은 패키지는 빼고, 숨긴 것은 .으로 시작할 때만).
    /// 대소문자는 가리지 않고, 한글은 합친 꼴로 맞춰 본다. 더 채울 것이 없으면 nil
    enum AddressComplete {
        static func complete(_ typed: String, base: String) -> String? {
            if typed == "~" { return "~/" }
            guard !typed.isEmpty, !typed.contains("://") else { return nil }
            let cut = typed.range(of: "/", options: .backwards)
            let head = cut.map { String(typed[..<$0.upperBound]) } ?? ""
            let part = (cut.map { String(typed[$0.upperBound...]) } ?? typed).precomposedStringWithCanonicalMapping
            guard !part.isEmpty else { return nil }
            var dir = head.isEmpty ? base : (head as NSString).expandingTildeInPath
            if !dir.hasPrefix("/") { dir = (base as NSString).appendingPathComponent(dir) }
            let url = URL(fileURLWithPath: dir, isDirectory: true)
            guard let items = try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: [.isDirectoryKey, .isPackageKey]) else { return nil }
            let names = items.compactMap { item -> String? in
                let v = try? item.resourceValues(forKeys: [.isDirectoryKey, .isPackageKey])
                guard v?.isDirectory == true, v?.isPackage != true else { return nil }
                let name = item.lastPathComponent.precomposedStringWithCanonicalMapping
                guard part.hasPrefix(".") || !name.hasPrefix(".") else { return nil }
                return name.lowercased().hasPrefix(part.lowercased()) ? name : nil
            }.sorted()
            guard let first = names.first else { return nil }
            if names.count == 1 { return head + first + "/" }
            // 여럿: 모두가 함께 시작하는 데까지 (대소문자를 가리지 않고 세되, 글자는 첫 이름의 것)
            var common = Array(first)
            for name in names.dropFirst() {
                let other = Array(name)
                var n = 0
                while n < common.count, n < other.count, String(common[n]).lowercased() == String(other[n]).lowercased() { n += 1 }
                common = Array(common.prefix(n))
            }
            return common.count > part.count ? head + String(common) : nil
        }
    }

    /// 목록의 글을 다시 그린다 (날짜 꼴이 바뀌었을 때). 고른 것과 스크롤은 그대로다
    func redrawRows() {
        guard !tab.stop.isIcons, table.numberOfRows > 0 else { return }
        table.reloadData(forRowIndexes: IndexSet(integersIn: 0..<table.numberOfRows), columnIndexes: IndexSet(integersIn: 0..<table.numberOfColumns))
        refreshPinBand()
    }

    /// 지금 탭에 맞춘다: 경로 입력을 연 뒤에 탭이나 폴더가 바뀌었으면 닫는다
    private func syncAddressField() {
        guard pathBar.addressing else { return }
        if addressTab !== tab || addressPath != tab.path { endAddress() }
    }

    /// 확인용: 경로 입력 칸이 보이는지와 그 글자, 치는 중인지 / 글자를 넣고 키를 누른 것처럼
    var debugAddress: (shown: Bool, text: String, typing: Bool) {
        (pathBar.addressing && !pathBar.addressField.isHidden, pathBar.addressField.stringValue, pathBar.addressField.currentEditor() != nil)
    }
    func debugAddressKey(_ command: Selector, typed: String? = nil) -> Bool {
        if let typed { pathBar.addressField.stringValue = typed }
        return control(pathBar.addressField, textView: NSTextView(), doCommandBy: command)
    }

    // ── 걸러 보기 (이 폴더에서 거르기) ──

    /// ⇧⌘F·돋보기: 칩 줄 오른쪽에 거르기 칩을 열고 키보드를 준다. 친 글자가 이름에 든 것만 남는다 (하위 폴더는 보지 않는다: 그것은 ⌥⌘F 찾기)
    func beginFilter() {
        guard tab.error == nil else { NSSound.beep(); return }
        typedOpen = false
        endRename()
        strip.filtering = true
        view.window?.makeFirstResponder(strip.filterField)
    }

    /// 목록에서 글자를 쳐서 연 거르기 칩인가: 글자를 다 지우면 칩을 닫고 목록으로 돌아간다 (Windows와 같다. ⇧⌘F·돋보기로 연 칩은 남는다)
    private var typedOpen = false

    /// 목록에서 글자를 치면 바로 거르기 (Windows와 같다): 거르기 칩을 열고 그 키를 입력 칸에 그대로 넘긴다.
    /// 글자로 바꾸는 일은 입력 칸이 한다 (한글 조합이 그 칸에서 이어지게)
    func typeToFilter(_ event: NSEvent) -> Bool {
        guard Self.typesText(event), tab.error == nil else { return false }
        let opening = !strip.filtering
        beginFilter()
        if opening { typedOpen = true }
        guard let editor = strip.filterField.currentEditor() as? NSTextView else { return false }
        // 걸러 둔 글자가 있으면 그 뒤에 잇는다 (칸을 받으면 글자가 모두 골라져 덮어쓰이므로)
        editor.setSelectedRange(NSRange(location: (editor.string as NSString).length, length: 0))
        editor.keyDown(with: event)
        return true
    }

    /// 입력 칸에서 누른 ↑·↓를 목록에 보낸다: 목록이 제 방식대로 고른 것을 옮기고 보이게 한다 (⇧는 넓혀 고르기)
    private func moveInList(_ selector: Selector) {
        let up = selector == #selector(NSResponder.moveUp(_:)) || selector == #selector(NSResponder.moveUpAndModifySelection(_:))
        let shift = selector == #selector(NSResponder.moveUpAndModifySelection(_:)) || selector == #selector(NSResponder.moveDownAndModifySelection(_:))
        let chars = String(utf16CodeUnits: [unichar(up ? NSUpArrowFunctionKey : NSDownArrowFunctionKey)], count: 1)
        let flags: NSEvent.ModifierFlags = shift ? [.shift, .numericPad, .function] : [.numericPad, .function]
        guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                                           windowNumber: view.window?.windowNumber ?? 0, context: nil, characters: chars,
                                           charactersIgnoringModifiers: chars, isARepeat: false, keyCode: up ? 126 : 125) else { return }
        if tab.isStart { startView.move(up ? 2 : 3); return }
        (tab.stop.isIcons ? grid as NSView : table).keyDown(with: event)
    }

    /// 거르기를 여는 글자 키인가: ⌘·⌃·⌥ 없이 글자를 내는 키 (방향·기능 키, 빈칸, 제어 문자는 아니다. 빈칸은 훑어보기)
    static func typesText(_ event: NSEvent) -> Bool {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask).subtracting([.shift, .capsLock, .numericPad, .function])
        guard mods.isEmpty, event.specialKey == nil, let text = event.characters, !text.isEmpty else { return false }
        return text.unicodeScalars.allSatisfy { !CharacterSet.controlCharacters.contains($0) && !CharacterSet.whitespacesAndNewlines.contains($0) }
    }

    /// 거를 글자를 바꾼다. 글자를 치는 동안에는 맞는 첫 항목을 골라 Return으로 바로 열 수 있게 한다 (Windows와 같다)
    func setFilter(_ text: String) {
        let t = tab
        guard t.filter != text else { return }
        // 시작 화면: 이름에 그 글자가 든 곳만 남기고 맞는 첫 것에 둔다 (Windows와 같다)
        if t.isStart {
            t.filter = text
            startView.filter = text
            startView.filtered()
            updateStatus()
            return
        }
        // 읽는 중이면 글자만 적어 둔다: 읽은 뒤에 거른다
        guard let l = t.listing, !t.loading else { t.filter = text; return }
        rememberSelection()
        t.filter = text
        l.filter(text, t.sort)
        if !text.isEmpty { t.selection = l.count > 0 ? [l.key(at: 0)] : [] }
        showBody()
    }

    /// 걸러 보기를 풀고 입력 칸을 닫는다. 걸러 보는 중도 입력 칸이 열린 것도 아니면 false (Esc를 다음 차례에 넘긴다)
    @discardableResult
    func clearFilter() -> Bool {
        guard strip.filtering || !tab.filter.isEmpty else { return false }
        let typing = strip.filterField.currentEditor() != nil
        typedOpen = false
        setFilter("")
        strip.filterField.stringValue = ""
        strip.filtering = false
        if typing { focus() }
        return true
    }

    /// 칩 줄의 돋보기: 이 칸을 지금 칸으로 하고 거르기 칩을 연다 (⇧⌘F와 같다)
    @objc private func findClicked(_ sender: Any?) {
        becameActive()
        beginFilter()
    }

    @objc private func clearFilterClicked(_ sender: Any?) {
        clearFilter()
        focus()
    }

    /// 입력 칸을 지금 탭에 맞춘다: 걸러 보는 중이거나 글자를 치는 중이면 보인다
    private func syncFilterField() {
        let field = strip.filterField
        let typing = field.currentEditor() != nil
        if typing && tab.filter.isEmpty && !field.stringValue.isEmpty {
            // 치는 중에 폴더가 바뀌어 풀렸다 (다른 탭, 다른 폴더): 칸을 닫고 목록에 키보드를 돌려준다
            field.stringValue = ""
            strip.filtering = false
            focus()
            return
        }
        if field.stringValue != tab.filter { field.stringValue = tab.filter }
        strip.filtering = typing || !tab.filter.isEmpty
    }

    /// 확인용: 걸러 보기 입력 칸이 보이는지와 그 글자, 치는 중인지
    var debugFilter: (shown: Bool, text: String, typing: Bool) {
        (strip.filtering && !strip.filterField.isHidden, strip.filterField.stringValue, strip.filterField.currentEditor() != nil)
    }
    /// 확인용: 입력 칸에 글자를 친 것처럼 / 키를 누른 것처럼
    func debugTypeFilter(_ text: String) {
        strip.filterField.stringValue = text
        setFilter(text)
    }
    func debugFilterKey(_ command: Selector) -> Bool {
        control(strip.filterField, textView: NSTextView(), doCommandBy: command)
    }
    /// 확인용: 지금 보기의 목록(목록·아이콘)에 글자 키를 누른 것처럼. keyCode는 그 글자의 자판 자리 (입력기가 자리로 읽는다)
    func debugListKey(_ chars: String, keyCode: UInt16) {
        guard let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                       windowNumber: view.window?.windowNumber ?? 0, context: nil, characters: chars,
                                       charactersIgnoringModifiers: chars, isARepeat: false, keyCode: keyCode) else { return }
        debugListView.keyDown(with: e)
    }
    var debugListView: NSView { tab.stop.isIcons ? grid : table }
    /// 확인용: 거르기 입력 칸에 글자를 넣은 것처럼 / 뒤로 지운 것처럼 (입력 칸이 키보드를 가졌을 때)
    func debugFilterInsert(_ text: String) {
        (strip.filterField.currentEditor() as? NSTextView)?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    func debugFilterBackspace() { (strip.filterField.currentEditor() as? NSTextView)?.deleteBackward(nil) }
    var debugStatus: String { foot.status }

    static func crumbs(for path: String) -> [PathBar.Crumb] {
        let archive = Archive.of(path)
        return Fmt.crumbPaths(path).map { p in
            // 압축 파일 안의 마디는 디스크에 없는 폴더다: 맥에 묻지 않고 폴더 아이콘을 쓴다
            let inside = archive.map { p.count > $0.count } ?? false
            let folder = FileItem(name: (p as NSString).lastPathComponent, path: p, size: 0, modified: nil, isDir: true, isHidden: false, fileID: 0)
            return .init(title: Fmt.displayName(p), path: p, icon: inside ? Kinds.icon(folder) : Kinds.fileIcon(p))
        }
    }

    // ── 선택 ──

    /// 확인용: 지금 목록 보기에 놓인 줄 수
    var debugShownRows: Int { table.numberOfRows }

    var selectedRows: [Int] {
        tab.stop.isIcons ? grid.selectedRows : Array(table.selectedRowIndexes)
    }

    var selectedItems: [FileItem] {
        guard let l = tab.listing else { return [] }
        return selectedRows.filter { $0 < l.count }.map { l[$0] }
    }

    /// 미리 보기 창에 보일 항목: 고른 것이 하나면 그것, 여럿이면 마지막으로 고른 줄 (시작 화면·압축 파일 안은 없다: 디스크의 파일이 아니다)
    var leadItem: FileItem? {
        guard !tab.isStart, !inArchive, let l = tab.listing else { return nil }
        let rows = selectedRows.filter { $0 < l.count }
        guard !rows.isEmpty else { return nil }
        if rows.count == 1 { return l[rows[0]] }
        let lead = tab.stop.isIcons ? rows.last! : (rows.contains(table.selectedRow) ? table.selectedRow : rows.last!)
        return l[lead]
    }

    func rememberSelection() {
        // 읽는 중이면 보이는 줄이 낡았다: 읽기를 맡길 때 정해 둔 것을 그대로 둔다
        guard let l = tab.listing, !tab.loading else { return }
        tab.selection = selectedRows.filter { $0 < l.count }.map { l.key(at: $0) }
    }

    private func restoreSelection() {
        guard let l = tab.listing else { return }
        let keys = Set(tab.selection)
        let idx = keys.isEmpty ? IndexSet() : IndexSet((0..<l.count).filter { keys.contains(l.key(at: $0)) })
        if tab.stop.isIcons {
            grid.selectionIndexPaths = Set(idx.map { grid.indexPath(row: $0) })
            takeSelection()
            // 맨 앞이 고정한 항목이면 맨 위로 (따라오는 항목으로 가라고 하면 스크롤하지 않는다)
            if let first = idx.first {
                if first < grid.pinCount { grid.scrollToTop() } else { grid.scrollToItems(at: [grid.indexPath(row: first)], scrollPosition: .nearestHorizontalEdge) }
            }
        } else {
            table.selectRowIndexes(idx, byExtendingSelection: false)
            // 고른 것이 없거나 맨 앞이 따라오는 고정한 줄이면 맨 위로 (그 줄로 가라고 하면 따라오는 줄은 스크롤하지 않는다)
            if let first = idx.first, first >= table.frozenRows { table.scrollRowToVisible(first) } else { table.scrollToTop() }
        }
    }

    /// 확인용: 열 너비와 숨김 (--snapshot)
    var debugColumns: String {
        "table \(table.frame.width) clip \(tableScroll.contentView.bounds.width) " + table.tableColumns.map { "\($0.identifier.rawValue)=\(Int($0.width))\($0.isHidden ? "(숨김)" : "")" }.joined(separator: " ")
    }

    /// 확인용: 앞의 줄 몇 개를 고른다 (--snapshot --select)
    /// 줄들을 고른다 (보기 방식에 맞춰)
    func select(rows: IndexSet) {
        if tab.stop.isIcons {
            grid.selectionIndexPaths = Set(rows.map { grid.indexPath(row: $0) })
            takeSelection()
        } else {
            table.selectRowIndexes(rows, byExtendingSelection: false)
        }
    }

    func selectFirstRows(_ n: Int) {
        select(rows: IndexSet(0..<min(n, tab.listing?.count ?? 0)))
        focus()
    }

    /// 파일 목록 자리 (탭 줄과 경로 막대 사이. 칸의 좌표)
    var bodyRect: NSRect { tableScroll.frame }

    /// 고른 것은 목록과 아래 Link 구역 가운데 한쪽에만 있다: 구역에서 고른 채 누른 ⌘⌫가 목록에 남은 파일을 지우지 않게 (#168).
    /// 목록에서 골랐으면 구역에서 고른 것을 푼다. 아이콘 보기는 코드로 고르면 알림이 없어 고른 곳에서 부른다
    func takeSelection() {
        if !selectedRows.isEmpty { linkShelf.clearSelection() }
    }

    /// Link 구역에서 골랐다: 이 칸이 지금 칸이 되고 (⌘⌫는 지금 칸의 파일을 지운다), 목록에서 고른 것을 푼다
    func yieldSelection() {
        becameActive()
        guard !selectedRows.isEmpty else { return }
        select(rows: [])
        selectionChanged()
    }

    func selectionChanged() {
        takeSelection()
        guard !restoring else { return }
        updateStatus()
        delegate?.paneDidSelect(self)
        if QLPreviewPanel.sharedPreviewPanelExists(), QLPreviewPanel.shared().isVisible, (QLPreviewPanel.shared().currentController as AnyObject?) === self {
            QLPreviewPanel.shared().reloadData()
        }
    }

    // ── 열기 ──

    @objc private func openClicked() {
        guard table.clickedRow >= 0 else { return }
        openSelection()
    }

    /// 파일을 기본 앱으로 연다 (시험은 바꿔 끼워 앱을 띄우지 않는다)
    static let openAskOver = 15
    /// 파일 여럿을 한꺼번에 열지 묻는다 (개수). 시험은 바꿔 끼운다
    static var confirmOpenMany: (Int) -> Bool = { count in
        let a = NSAlert()
        a.messageText = "파일 \(count)개를 한꺼번에 열까요?"
        a.addButton(withTitle: "열기")
        a.addButton(withTitle: "취소")
        return a.runModal() == .alertFirstButtonReturn
    }
    static var openFiles: ([URL]) -> Void = { urls in urls.forEach { Launch.open($0) } }

    /// 고른 것을 연다: 폴더와 압축 파일은 들어가고(여럿이면 새 탭), 파일은 기본 앱으로.
    /// 압축 파일 안의 파일은 임시 폴더에 꺼낸 뒤에 연다
    func openSelection() {
        let items = selectedItems
        guard !items.isEmpty else { return }
        // 파일을 많이 열면 먼저 묻는다 (Windows와 같은 개수: 15개를 넘으면)
        let fileCount = items.filter { !$0.isFolder }.count
        if fileCount > Self.openAskOver, !Self.confirmOpenMany(fileCount) { return }
        if let archive = tab.listing?.archive {
            let files = items.filter { !$0.isFolder }.map(\.path)
            openItems(items, enter: [])
            if !files.isEmpty { extractThen(archive, files) { Self.openFiles($0.map { URL(fileURLWithPath: $0) }) } }
            return
        }
        let files = items.filter { !$0.isFolder }.map(\.path)
        guard !files.isEmpty else { openItems(items, enter: []); return }
        // 들어갈 압축 파일인지는 파일을 읽어 본다: 뒷줄에서
        let dir = tab.path
        Task { [weak self] in
            let enter = await Task.detached(priority: .userInitiated) { Set(files.filter { Archive.enterable($0) }) }.value
            guard let self, self.tab.path == dir else { return }
            self.openItems(items, enter: enter)
            let rest = items.filter { !$0.isFolder && !enter.contains($0.path) }.map(\.url)
            if !rest.isEmpty { Self.openFiles(rest) }
        }
    }

    /// 고른 것 가운데 새 탭에서 열 수 있는 것 (폴더. 앱 같은 패키지는 파일이다)
    var tabbableSelection: [FileItem] { selectedItems.filter(\.isFolder) }

    /// ⌘Return, 우클릭 › 새 탭에서 열기: 고른 폴더마다 새 탭을 연다 (마지막 것이 지금 탭). 폴더가 없으면 보통 열기
    func openSelectionInTabs() {
        let folders = tabbableSelection
        guard !folders.isEmpty else { openSelection(); return }
        for f in folders { newTab(path: f.path) }
    }

    /// 가운데 단추: 그 줄이 폴더면 새 탭에서 연다 (고른 것은 그대로 둔다). 폴더가 아니면 아무 일도 없다
    func openInTab(row: Int) {
        guard let l = tab.listing, row < l.count, l[row].isFolder else { return }
        newTab(path: l[row].path)
    }

    /// 폴더와 들어갈 압축 파일(enter)을 연다: 하나면 이 탭에서, 여럿이면 새 탭으로
    private func openItems(_ items: [FileItem], enter: Set<String>) {
        let into = items.filter { $0.isFolder || enter.contains($0.path) }
        if items.count == 1, let f = into.first {
            go(f.path)
            return
        }
        for f in into { newTab(path: f.path) }
    }

    // ── 보기 단계 ──

    /// 목록과 간단히 보기에서만 트리를 그린다. 아이콘으로 잠시 바꿔도 펼친 경로는 탭이 기억한다.
    func toggleTree() {
        guard !tab.isStart, !inArchive, !tab.stop.isIcons, renaming == nil else { return }
        tab.tree.toggle()
        reload()
        // 트리도 칸의 보기로 저장한다 (보기 번호 6, Windows와 같다)
        delegate?.paneDidChangeLook(self)
    }

    func toggleBranch(_ item: FileItem) {
        guard tab.treeActive, !tab.loading, renaming == nil, item.isFolder,
              let l = tab.listing, let i = l.index(of: item.selectionKey), l[i].path == item.path else { return }
        guard item.depth < 32 else { toast.show("이 폴더는 열어서 확인해 주세요"); return }
        becameActive()
        focus()
        // 붙은 폴더 줄의 ▾를 두 번 누르면 접은 뒤에 그 자리에 온 다른 줄을 열지 않는다. 접은 줄은 다시 읽은 뒤에 보이게 된다 (restoreSelection)
        if folderBand.shown(tableRow: i) != nil { folderPress = .folded }
        if tab.expanded.contains(item.path) {
            tab.expanded = tab.expanded.filter { $0 != item.path && !$0.hasPrefix(item.path + "/") }
        } else {
            tab.expanded.insert(item.path)
        }
        tab.selection = [item.selectionKey]
        loadCurrent()
    }

    func treeKey(right: Bool) -> Bool {
        guard tab.treeActive, !tab.loading, let l = tab.listing, selectedRows.count == 1,
              let row = selectedRows.first, row < l.count else { return false }
        let item = l[row]
        if item.isFolder && right != item.expanded {
            toggleBranch(item)
        } else if right {
            if row + 1 < l.count, l[row + 1].depth > item.depth {
                select(rows: [row + 1])
                table.scrollRowToVisible(row + 1)
            }
        } else if item.depth > 0, let parent = (0..<row).last(where: { l[$0].depth < item.depth }) {
            select(rows: [parent])
            table.scrollRowToVisible(parent)
        }
        return true
    }

    func setStop(_ s: ViewStop) {
        guard s != tab.stop else { return }
        rememberSelection()
        let wasTree = tab.treeActive
        tab.stop = s
        if wasTree != tab.treeActive && !tab.expanded.isEmpty {
            tab.listing = nil
            loadCurrent()
        }
        refreshChrome()
        showBody()
        if popover == nil { focus() }
        delegate?.paneDidChangeLook(self)
    }

    func stepStop(_ d: Int) {
        let next = ViewStop(rawValue: tab.stop.rawValue + d)
        if let next { setStop(next) } else { NSSound.beep() }
    }

    // 경로 줄의 이동 단추와 경로 복사
    @objc private func backClicked(_ sender: Any?) { becameActive(); goBack() }
    @objc private func forwardClicked(_ sender: Any?) { becameActive(); goForward() }
    @objc private func upClicked(_ sender: Any?) { becameActive(); goUp() }
    @objc private func refreshClicked(_ sender: Any?) { becameActive(); reload() }
    @objc private func copyPathClicked(_ sender: Any?) { becameActive(); copyFolderPath() }

    @objc private func showViewStops(_ sender: IconButton) {
        if let p = popover, p.isShown { p.performClose(nil); return }
        let p = NSPopover()
        p.behavior = .transient
        p.animates = true
        p.contentViewController = ViewStopController(stop: tab.stop) { [weak self] s in self?.setStop(s) }
        p.delegate = self
        sender.isOn = true
        p.show(relativeTo: sender.bounds, of: sender, preferredEdge: .maxY)
        popover = p
    }

    // ── 정렬 ──

    func sort(by key: SortKey) {
        rememberSelection()
        var s = tab.sort
        if s.key == key { s.desc.toggle() } else { (s.key, s.desc) = (key, key.startsDesc) }
        apply(s)
    }

    // ── 분류 방법 (묶음: sakadu::group) ──

    /// 분류 머리글이 붙는 줄(묶음의 첫 줄)과 그 글. 목록 보기에서만 있다
    private(set) var bands: [Int: String] = [:]

    func setGroup(_ group: GroupKey) {
        guard tab.sort.group != group else { return }
        rememberSelection()
        var s = tab.sort
        s.group = group
        apply(s)
    }

    /// 확인용: 화면의 머리글들 (붙은 줄 번호, 글) 차례로. 줄 보기가 실제로 지닌 글을 읽는다
    var debugBands: [(row: Int, label: String)] {
        (0..<table.numberOfRows).compactMap { row in
            (table.rowView(atRow: row, makeIfNecessary: true) as? FileRowView)?.bandText.map { (row, $0) }
        }
    }
    /// 확인용: 아이콘 보기의 머리글들 (구역마다 화면의 머리글이 지닌 글)과 구역마다의 항목 수
    var debugIconGroups: [(label: String, count: Int)] {
        grid.layoutSubtreeIfNeeded()
        guard grid.heads else { return [] }
        // 화면 밖의 머리글은 만들어지지 않는다: 그 묶음까지 스크롤해 읽고, 다 읽으면 스크롤을 되돌린다
        let clip = gridScroll.contentView
        let kept = clip.bounds.origin
        defer {
            if clip.bounds.origin != kept {
                clip.scroll(to: kept)
                gridScroll.reflectScrolledClipView(clip)
                grid.layoutSubtreeIfNeeded()
            }
        }
        return grid.sections.indices.map { s in
            let at = IndexPath(item: 0, section: s)
            var head = grid.supplementaryView(forElementKind: NSCollectionView.elementKindSectionHeader, at: at) as? IconGroupHead
            if head == nil, let f = grid.layoutAttributesForSupplementaryElement(ofKind: NSCollectionView.elementKindSectionHeader, at: at)?.frame {
                grid.scrollToVisible(f)
                grid.layoutSubtreeIfNeeded()
                head = grid.supplementaryView(forElementKind: NSCollectionView.elementKindSectionHeader, at: at) as? IconGroupHead
            }
            return (head?.text ?? "", grid.numberOfItems(inSection: s))
        }
    }
    /// 확인용: 그 줄(항목 번호)의 아이콘 칸이 보이는 이름
    /// 확인용: 아이콘 보기의 그 항목이 썸네일을 보이는 중인지
    func debugIconThumb(row: Int) -> Bool { (grid.item(at: grid.indexPath(row: row)) as? IconItem)?.showsThumb == true }
    func debugIconName(row: Int) -> String? { (grid.item(at: grid.indexPath(row: row)) as? IconItem)?.debugName }

    /// 확인용: 그 줄의 전체 자리와 이름 칸의 자리 (머리글 띠가 있으면 칸은 띠 아래)
    func debugRowRects(_ row: Int) -> (row: NSRect, cell: NSRect) { (table.rect(ofRow: row), table.frameOfCell(atColumn: 0, row: row)) }
    /// 확인용: 목록의 그 자리(목록 좌표)를 누른 것처럼: 그 자리의 줄 (머리글 띠나 빈 곳이면 nil)
    func debugRow(at point: NSPoint) -> Int? { table.itemRow(at: point) }

    // ── 맨 위에 고정 (폴더에 붙는다: sakadu::tops) ──

    /// 고른 것을 맨 위에 고정하거나 풀 수 있으면 지금 상태: true면 모두 고정돼 있다 (메뉴가 '풀기'를 보인다).
    /// 트리 보기에서 펼친 하위 항목은 그 폴더에 고정한다 (#180). 고른 것이 없거나, 압축 파일 안이거나, 읽지 못한 폴더면 nil
    var topState: Bool? {
        let items = selectedItems
        guard !items.isEmpty, tab.error == nil, tab.listing?.archive == nil else { return nil }
        return items.allSatisfy(\.isTop)
    }
    var topTitle: String { topState == true ? "맨 위 고정 풀기" : "맨 위에 고정" }

    /// 고른 것을 맨 위에 고정한다. 모두 고정돼 있으면 푼다
    func toggleTop() {
        guard let l = tab.listing, let state = topState else { return NSSound.beep() }
        let paths = selectedItems.map(\.path)
        let result = l.setTops(paths: paths, on: !state)
        if let note = result.note { toast.show(note, sticky: result.failed) }
        if result.changed {
            delegate?.paneDidChangeTops(self, dirs: Set(paths.map { ($0 as NSString).deletingLastPathComponent }))
            if !state { delegate?.paneDidTry(self, .top) }
        }
    }

    /// 그 폴더들의 고정이 바뀌었다: 그 폴더를 보이거나 펼쳐 둔 탭마다 고정을 다시 읽고 다시 늘어놓는다. 고른 것은 같은 항목에 남는다
    func topsChanged(in dirs: Set<String>) {
        for (i, t) in tabs.enumerated() where t.listing.map({ l in dirs.contains { l.shows(dir: $0) } }) == true {
            if i == current { rememberSelection() }
            t.listing?.retop(t.sort)
            if i == current { showBody() }
        }
    }

    /// 확인용: 보이는 이름 칸·아이콘 칸에 핀 표시가 있는 항목들의 이름
    var debugPinMarks: [String] {
        guard let l = tab.listing else { return [] }
        return (0..<l.count).filter { row in
            if tab.stop.isIcons { return (grid.item(at: grid.indexPath(row: row)) as? IconItem)?.pinned == true }
            return (table.view(atColumn: 0, row: row, makeIfNecessary: true) as? FileCell)?.pinned == true
        }.map { l.name(at: $0) }
    }

    /// 차례만 고른다 (정렬 기준 › 오름차순·내림차순)
    func setSort(desc: Bool) {
        guard tab.sort.desc != desc else { return }
        rememberSelection()
        var s = tab.sort
        s.desc = desc
        apply(s)
    }

    private func apply(_ s: SortOrder) {
        tab.sort = s
        tab.listing?.resort(s)
        showBody()
        delegate?.paneDidChangeLook(self)
    }

    /// 확인용: 날짜 열 머리의 이름과 화살표 (오름차순이면 true, 이 열로 정렬하지 않으면 nil)
    var debugDateColumn: (title: String, ascending: Bool?) {
        let c = columns[.init("date")]
        return (c?.title ?? "", (c?.headerCell as? FileHeaderCell)?.sortedAscending)
    }
    /// 확인용: 그 열의 머리를 누른 것처럼
    func debugClickHeader(_ id: String) {
        if let c = columns[.init(id)] { tableView(table, didClick: c) }
    }

    // ── 지금 칸 ──

    func focus() {
        view.window?.makeFirstResponder(tab.isStart ? startView : tab.stop.isIcons ? grid as NSView : table)
    }

    /// 키보드가 이 칸으로 왔다: 지금 칸이 된다 (키보드는 옮기지 않는다)
    func becameActive() {
        delegate?.paneDidActivate(self)
    }

    // ── 훑어보기 (Quick Look) ──

    func toggleQuickLook() {
        guard let panel = QLPreviewPanel.shared() else { return }
        if QLPreviewPanel.sharedPreviewPanelExists() && panel.isVisible {
            panel.orderOut(nil)
        } else if inArchive {
            // 압축 파일 안의 항목은 디스크에 없어 훑어볼 수 없다: 열면(꺼내서) 볼 수 있다고 알린다
            if !selectedItems.isEmpty { toast.show(Archive.noLook) }
        } else if !selectedItems.isEmpty {
            panel.makeKeyAndOrderFront(nil)
            delegate?.paneDidTry(self, .look)
        }
    }

    // 훑어보기 판은 응답 사슬에서 이 칸을 찾는다. AppKit은 메인 줄에서 부른다
    nonisolated override func acceptsPreviewPanelControl(_ panel: QLPreviewPanel!) -> Bool { true }

    nonisolated override func beginPreviewPanelControl(_ panel: QLPreviewPanel!) {
        MainActor.assumeIsolated {
            panel.dataSource = self
            panel.delegate = self
        }
    }

    nonisolated override func endPreviewPanelControl(_ panel: QLPreviewPanel!) {
        MainActor.assumeIsolated {
            panel.dataSource = nil
            panel.delegate = nil
        }
    }
}

/// 칸 바탕 (pane 색)
/// 칸 카드: 둥근 모서리(RADIUS)로 안의 것을 자르고, 테두리는 안의 것 위에 그린다 (Windows paint_pane_border와 같은 규칙)
final class PaneRootView: NSView {
    private(set) var fill: NSColor = Pal.pane
    private var current = false
    private var accent: NSColor = Pal.accent
    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = Tok.rCard
        layer?.cornerCurve = .continuous
        layer?.masksToBounds = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func setLook(fill: NSColor, current: Bool, accent: NSColor) {
        self.fill = fill
        self.current = current
        self.accent = accent
        needsDisplay = true
        applyBorder()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyBorder()
    }

    /// 대비 높이기는 2px(지금 칸은 초점 색), 지금 칸은 칸 면과 강조 색을 섞은 1px, 어두운 모드는 칸 테두리 색 1px, 밝은 모드의 다른 칸은 없음
    private func applyBorder() {
        let look = effectiveAppearance
        let high = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let dark = look.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        let width: CGFloat = high ? 2 : dark || current ? 1 : 0
        let color: NSColor = switch () {
        case _ where high && current: Pal.focus.resolved(in: look)
        case _ where current: Pal.pane.resolved(in: look).blended(withFraction: Tok.activeBorderMix, of: accent.resolved(in: look)) ?? accent
        default: Pal.sepStrong.resolved(in: look)
        }
        layer?.borderWidth = width
        layer?.borderColor = color.cgColor
    }

    override func draw(_ dirtyRect: NSRect) {
        fill.setFill()
        dirtyRect.fill()
    }
}

// ── 목록 ──

extension PaneViewController: NSTableViewDataSource, NSTableViewDelegate {
    func numberOfRows(in tableView: NSTableView) -> Int {
        tab.listing?.count ?? 0
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        guard let id = tableColumn?.identifier else { return nil }
        return makeCell(id, row: row, reuse: tableView)
    }

    /// 그 줄의 그 열 칸. reuse를 주면 목록이 쓰고 난 칸을 다시 쓴다 (따라오는 고정한 줄은 제 칸을 새로 만든다)
    func makeCell(_ id: NSUserInterfaceItemIdentifier, row: Int, reuse tableView: NSTableView? = nil) -> FileCell? {
        guard let l = tab.listing, row < l.count else { return nil }
        let role: FileCell.Role = switch id.rawValue {
        case "name": .name
        case "date": .date
        case "size": .size
        default: .kind
        }
        let cell = (tableView?.makeView(withIdentifier: id, owner: nil) as? FileCell) ?? {
            let c = FileCell(role: role)
            c.identifier = id
            return c
        }()
        let item = l[row]
        switch role {
        case .name:
            cell.set(text: item.name, image: Kinds.icon(item), pinned: item.isTop,
                     treeDepth: tab.treeActive ? item.depth : nil, expanded: item.isFolder ? item.expanded : nil,
                     onToggle: { [weak self] in self?.toggleBranch(item) })
        case .date: cell.set(text: Fmt.date(tab.sort.key == .created ? item.created : item.modified))
        case .size: cell.set(text: item.isFolder ? "" : Fmt.bytes(item.size))
        case .kind: cell.set(text: Kinds.kind(item))
        }
        return cell
    }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        let v = FileRowView()
        v.setBand(bands[row], nextHasBand: bands[row + 1] != nil)
        return v
    }

    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat {
        Tok.row + (bands[row] == nil ? 0 : FileRowView.bandHeight)
    }

    // 끌어 놓기 (목록)

    func tableView(_ tableView: NSTableView, pasteboardWriterForRow row: Int) -> NSPasteboardWriting? {
        dragItem(row: row)
    }

    /// 끄는 동안 따라다니는 그림. 맥 기본값(줄 전체 너비)은 놓을 폴더의 이름을 가린다:
    /// 아이콘과 이름만 담은 작은 조각을 포인터 오른쪽 아래에 두어, 포인터가 가리키는 줄이 통째로 보이게 한다
    func tableView(_ tableView: NSTableView, draggingSession session: NSDraggingSession, willBeginAt screenPoint: NSPoint, forRowIndexes rowIndexes: IndexSet) {
        guard let l = tab.listing, let win = tableView.window else { return }
        let rows = Array(rowIndexes)
        let at = tableView.convert(win.convertPoint(fromScreen: screenPoint), from: nil)
        let look = tableView.effectiveAppearance
        session.draggingFormation = .none  // 맥이 조각을 포인터 밑으로 다시 모으지 않게
        session.enumerateDraggingItems(options: [], for: tableView, classes: [NSURL.self], searchOptions: [:]) { drag, i, _ in
            guard i < rows.count, rows[i] < l.count else { return }
            let chip = DragChip.image(l[rows[i]], appearance: look)
            drag.setDraggingFrame(DragChip.frame(size: chip.size, pointer: at, index: i), contents: chip)
        }
    }

    func tableView(_ tableView: NSTableView, validateDrop info: NSDraggingInfo, proposedRow row: Int, proposedDropOperation dropOperation: NSTableView.DropOperation) -> NSDragOperation {
        // 폴더 줄 위가 아니면 줄 사이가 아니라 목록 전체(지금 폴더)에 놓는다
        // 목록 전체에 놓을 때 맥은 줄 번호로 -1을 준다: 목록을 읽기 전에 거른다
        let onFolder = dropOperation == .on && row >= 0 && (tab.listing.map { row < $0.count && $0[row].isFolder } ?? false)
        guard let dest = dropFolder(onRow: onFolder ? row : nil) else { return [] }
        if !onFolder { tableView.setDropRow(-1, dropOperation: .on) }
        return self.dropOperation(info, to: dest)
    }

    func tableView(_ tableView: NSTableView, acceptDrop info: NSDraggingInfo, row: Int, dropOperation: NSTableView.DropOperation) -> Bool {
        guard let dest = dropFolder(onRow: row >= 0 && dropOperation == .on ? row : nil) else { return false }
        return performDrop(info, to: dest)
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        pinBand.refreshSelection()
        folderBand.refreshSelection()
        selectionChanged()
    }

    func tableView(_ tableView: NSTableView, didClick tableColumn: NSTableColumn) {
        let key: SortKey = switch tableColumn.identifier.rawValue {
        // 만든 날짜로 보는 동안에는 날짜 자리가 만든 날짜다 (pane::Arrange::key_at)
        case "date": tab.sort.key == .created ? .created : .modified
        case "size": .size
        case "kind": .kind
        default: .name
        }
        sort(by: key)
    }
}

extension PaneViewController: NSPopoverDelegate {
    func popoverDidClose(_ notification: Notification) {
        foot.viewButton.isOn = false
        popover = nil
    }
}

extension PaneViewController: @preconcurrency QLPreviewPanelDataSource, @preconcurrency QLPreviewPanelDelegate {
    func numberOfPreviewItems(in panel: QLPreviewPanel!) -> Int {
        // 압축 파일 안의 항목은 디스크에 없다 (훑어보기 판이 떠 있는 채로 들어왔을 때)
        inArchive ? 0 : selectedItems.count
    }

    func previewPanel(_ panel: QLPreviewPanel!, previewItemAt index: Int) -> (any QLPreviewItem)! {
        let items = selectedItems
        guard items.indices.contains(index) else { return nil }
        return items[index].url as NSURL
    }

    func previewPanel(_ panel: QLPreviewPanel!, handle event: NSEvent!) -> Bool {
        // 훑어보기가 떠 있는 동안에도 화살표로 목록을 옮기고, Space로 닫는다
        guard event.type == .keyDown else { return false }
        (tab.stop.isIcons ? grid as NSView : table).keyDown(with: event)
        return true
    }

    func previewPanel(_ panel: QLPreviewPanel!, sourceFrameOnScreenFor item: (any QLPreviewItem)!) -> NSRect {
        guard let url = item as? URL, let l = tab.listing, let win = view.window,
              let row = l.index(of: url.path) ?? l.index(of: url.lastPathComponent), l[row].path == url.path, !tab.stop.isIcons else { return .zero }
        let r = table.frameOfCell(atColumn: 0, row: row)
        let icon = NSRect(x: r.minX + Tok.spL, y: r.midY - Tok.icon / 2, width: Tok.icon, height: Tok.icon)
        // 따라오는 고정한 줄이면 띠에 보이는 자리에서
        if row < table.frozenRows, !pinBand.isHidden { return win.convertToScreen(pinBand.convert(pinBand.fromTable(icon), to: nil)) }
        // 위에 붙은 폴더 줄이면 붙은 자리에서
        if let at = folderBand.shown(tableRow: row) {
            let stuck = NSRect(x: icon.minX - folderBand.shiftX, y: at.midY - Tok.icon / 2, width: Tok.icon, height: Tok.icon)
            return win.convertToScreen(folderBand.convert(stuck, to: nil))
        }
        return win.convertToScreen(table.convert(icon, to: nil))
    }

    func previewPanel(_ panel: QLPreviewPanel!, transitionImageFor item: (any QLPreviewItem)!, contentRect: UnsafeMutablePointer<NSRect>!) -> Any! {
        guard let url = item as? URL else { return nil }
        return NSWorkspace.shared.icon(forFile: url.path)
    }
}

/// 보기 조절바 (시안 E안 '누르면 조절바'): 간단히 아이콘 · 6칸 단계 막대 · 격자 아이콘. 글자 설명은 넣지 않는다
final class ViewStopController: NSViewController {
    private let stop: ViewStop
    private let onChange: (ViewStop) -> Void
    private let slider = NSSlider()
    static let size = NSSize(width: 232, height: Tok.head)
    /// 확인용: 단계 막대의 틀 (조절바 안에서)
    var debugSliderFrame: NSRect { slider.convert(slider.bounds, to: view) }

    init(stop: ViewStop, onChange: @escaping (ViewStop) -> Void) {
        self.stop = stop
        self.onChange = onChange
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func loadView() {
        let v = NSView(frame: NSRect(origin: .zero, size: Self.size))
        let left = NSImageView(image: Icons.view(.list, label: "간단히"))
        let right = NSImageView(image: Icons.view(.large, label: "아이콘"))
        for i in [left, right] { i.contentTintColor = Pal.dim }
        slider.minValue = 0
        slider.maxValue = Double(ViewStop.allCases.count - 1)
        slider.numberOfTickMarks = ViewStop.allCases.count
        slider.allowsTickMarkValuesOnly = true
        slider.tickMarkPosition = .below
        slider.isContinuous = true
        slider.doubleValue = Double(stop.rawValue)
        slider.target = self
        slider.action = #selector(changed)
        slider.toolTip = stop.name
        slider.setAccessibilityLabel("보기 방식과 크기")
        slider.setAccessibilityValueDescription(stop.name)
        let row = NSStackView(views: [left, slider, right])
        row.orientation = .horizontal
        row.spacing = Tok.spM
        row.alignment = .centerY
        row.edgeInsets = NSEdgeInsets(top: 0, left: Tok.spM, bottom: 0, right: Tok.spM)
        // NSStackView(views:)는 틀 크기 지정을 따르지 않는다 (제약으로만 놓인다): 네 변에 붙이지 않으면 왼쪽 아래로 쪼그라든다
        v.addSubview(row)
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: v.leadingAnchor), row.trailingAnchor.constraint(equalTo: v.trailingAnchor),
            row.topAnchor.constraint(equalTo: v.topAnchor), row.bottomAnchor.constraint(equalTo: v.bottomAnchor),
        ])
        preferredContentSize = Self.size
        view = v
    }

    @objc private func changed() {
        guard let s = ViewStop(rawValue: Int(slider.doubleValue.rounded())) else { return }
        slider.toolTip = s.name
        slider.setAccessibilityValueDescription(s.name)
        onChange(s)
    }
}

/// 목록에서 끌 때 포인터를 따라다니는 작은 조각 (아이콘 + 이름)
enum DragChip {
    static let maxWidth: CGFloat = 240
    /// 포인터에서 조각까지: 오른쪽 아래. 한 줄 높이만큼 내려, 포인터가 줄의 어디에 있어도 그 줄을 덮지 않는다
    static let offset = NSPoint(x: Tok.spM, y: Tok.row)
    /// 여러 개를 끌면 조금씩 어긋나게 겹쳐 쌓는다 (넷째부터는 셋째 뒤에 숨는다. 개수는 맥이 붙이는 숫자가 알린다)
    static let step: CGFloat = 4

    /// 뒤집힌 좌표(목록)에서 i번째 조각의 자리
    static func frame(size: NSSize, pointer: NSPoint, index i: Int) -> NSRect {
        let d = CGFloat(min(i, 2)) * step
        return NSRect(x: pointer.x + offset.x + d, y: pointer.y + offset.y + d, width: size.width, height: size.height)
    }

    static func image(_ item: FileItem, appearance: NSAppearance) -> NSImage {
        let name = NSAttributedString(string: item.name, attributes: TypeStyle.body.attrs(Pal.text))
        let pad = Tok.spS, gap = Tok.spS - Tok.spHair
        let textW = min(ceil(name.size().width), maxWidth - pad * 2 - Tok.icon - gap)
        let size = NSSize(width: pad + Tok.icon + gap + textW + pad, height: Tok.row)
        let icon = Kinds.icon(item)
        return NSImage(size: size, flipped: false) { rect in
            appearance.performAsCurrentDrawingAppearance {
                let box = NSBezierPath(roundedRect: rect.insetBy(dx: 0.5, dy: 0.5), xRadius: Tok.rRow, yRadius: Tok.rRow)
                Pal.pane.setFill()
                box.fill()
                Pal.sepStrong.setStroke()
                box.stroke()
                icon.draw(in: NSRect(x: pad, y: (rect.height - Tok.icon) / 2, width: Tok.icon, height: Tok.icon))
                let h = ceil(name.size().height)
                name.draw(with: NSRect(x: pad + Tok.icon + gap, y: (rect.height - h) / 2, width: textW, height: h), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
            }
            return true
        }
    }
}

extension PaneViewController: NSTextFieldDelegate {
    func controlTextDidChange(_ note: Notification) {
        guard (note.object as? NSTextField) === strip.filterField else { return }
        setFilter(strip.filterField.stringValue)
        // 목록에서 쳐서 연 칩은 글자를 다 지우면 닫고 목록으로 (조합 중인 글자가 남아 있으면 그대로)
        let composing = (strip.filterField.currentEditor() as? NSTextView)?.hasMarkedText() ?? false
        if typedOpen, tab.filter.isEmpty, !composing {
            typedOpen = false
            strip.filtering = false
            focus()
        }
    }

    /// 입력 칸을 떠났다: 거르는 글자가 없으면 칸을 닫고 경로를 다시 보인다
    func controlTextDidEndEditing(_ note: Notification) {
        // 경로 입력 칸을 떠나면 그만둔다
        if (note.object as? NSTextField) === pathBar.addressField {
            pathBar.addressing = false
            addressTab = nil
            return
        }
        guard (note.object as? NSTextField) === strip.filterField else { return }
        if tab.filter.isEmpty { strip.filtering = false }
    }

    /// Esc는 풀고 닫기, Return·↓·Tab은 거른 채로 목록으로
    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        // 경로 입력: Return은 그 경로로, Esc는 그만두기
        if control === pathBar.addressField {
            switch selector {
            case #selector(NSResponder.insertNewline(_:)):
                commitAddress(pathBar.addressField.stringValue)
                focus()
                return true
            case #selector(NSResponder.cancelOperation(_:)):
                endAddress()
                focus()
                return true
            case #selector(NSResponder.insertTab(_:)):
                // Tab: 치던 폴더 이름을 채운다 (맞는 것이 없거나 더 채울 것이 없으면 소리만)
                if let done = AddressComplete.complete(pathBar.addressField.stringValue, base: tab.isStart ? NSHomeDirectory() : tab.path) {
                    pathBar.addressField.stringValue = done
                    pathBar.addressField.currentEditor()?.selectedRange = NSRange(location: (done as NSString).length, length: 0)
                } else {
                    NSSound.beep()
                }
                return true
            default:
                return false
            }
        }
        guard control === strip.filterField else { return false }
        switch selector {
        case #selector(NSResponder.cancelOperation(_:)):
            clearFilter()
            focus()
            return true
        case #selector(NSResponder.insertNewline(_:)):
            // Return: 고른 것(치는 동안은 맞는 첫 항목)을 연다. 걸러 둔 채다 (Windows와 같다)
            if tab.isStart { startView.openCursor(newTab: NSApp.currentEvent?.modifierFlags.contains(.command) == true) } else { openSelection() }
            return true
        case #selector(NSResponder.moveUp(_:)), #selector(NSResponder.moveDown(_:)),
             #selector(NSResponder.moveUpAndModifySelection(_:)), #selector(NSResponder.moveDownAndModifySelection(_:)):
            // ↑·↓: 키보드는 입력 칸에 둔 채 목록에서 고른 것을 옮긴다 (Windows와 같다)
            moveInList(selector)
            return true
        case #selector(NSResponder.insertTab(_:)):
            focus()
            return true
        default:
            return false
        }
    }
}
