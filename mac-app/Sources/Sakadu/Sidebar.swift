import AppKit
import SakaduBridge

/// 사이드바 (Windows와 같은 짜임): 맨 위에 작업 공간 메뉴, 그 아래 두 묶음을 이름 없이 가는 선 하나로 나눈다.
/// - Pinned: 지금 작업 공간에만 보이는 폴더·파일 (없으면 안내 두 줄)
/// - Global: 이 Mac(펼치면 디스크), 늘 보일 곳(세션의 places), 즐겨찾기와 그 그룹, 그 아래에 Link들 (#168. Link가 없으면 자리도 없다)
/// 위 묶음이 짧으면 아래 묶음은 목록 아래 끝에 붙는다 (ui::side_common_top)
final class SidebarViewController: NSViewController {
    /// 줄의 그림: 폴더·파일·디스크는 시스템 아이콘(Windows와 같다: 폴더 줄은 모두 같은 폴더 아이콘), 그룹 머리는 사카두 꺾쇠
    enum Art: Equatable {
        case icon(String)
        /// 줄 자신의 사카두 아이콘 (Link 줄)
        case glyph(String)
        case folder
        case file(String)
        /// 이 Mac (시스템의 컴퓨터 아이콘. Windows의 내 PC처럼)
        case computer

        var image: NSImage? {
            switch self {
            case .icon(let name): Icons.image(name, size: 12, color: Pal.faint)
            case .glyph(let name): Icons.image(name, color: Pal.dim)
            case .folder: Icons.folder
            case .file(let path): Icons.file(path)
            case .computer: NSImage(named: NSImage.computerName).map { Icons.sized($0, 16) }
            }
        }
    }

    /// 펼칠 수 있는 줄의 접기 표시: 없음, 접힘(›), 펼침(⌄)
    enum Twist: Equatable { case none, closed, open }

    struct Row {
        var title: String
        var path: String
        var art: Art
        var isPlaceholder = false
        var usage: Double?
        /// 디스크의 남은 자리 글 ("494 GB 중 312 GB 남음"): 이름표와 VoiceOver로 알린다
        var detail: String?
        /// 꺼낼 수 있는 디스크 (바깥 디스크, 네트워크 디스크)
        var ejectable = false
        /// 즐겨찾기 그룹의 머리 줄이면 그 그룹 번호 (누르면 접고 펼친다)
        var groupHead: Int?
        var collapsed = false
        /// 그룹 안의 줄이면 그 그룹 번호 (들여 쓴다)
        var inGroup: Int?
        /// 트리의 깊이 (이 Mac 아래 디스크는 1): 한 단마다 들여 쓴다
        var depth = 0
        /// 접기 표시: 뿌리 줄(이 Mac·늘 보일 곳)은 줄 오른쪽 끝, 트리 줄은 아이콘 앞에 그린다
        var twist = Twist.none
        /// 폴더 트리의 줄이면 그 자리 (펼치고 접을 때 쓴다)
        var tree: TreeSpot?
        /// 트리의 안내 줄 ('읽는 중…', '열 수 없어요'): 여린 작은 글이고 고르지 않는다
        var isNote = false
        /// Link 구역의 머리글 (누르면 접고 펼친다. 오른쪽 끝에 새 Link 만들기 단추)
        var linkHead = false
        /// Link 줄이면 그 Link (path는 Link 폴더)
        var link: FolderLink?
        /// 접고 펼치는 머리 줄인가 (즐겨찾기 그룹, Link)
        var isHead: Bool { groupHead != nil || linkHead }
    }

    /// 폴더 트리 줄의 자리: 매달린 뿌리(nil은 이 Mac, 아니면 늘 보일 곳의 경로)와 뿌리 줄 자신인지
    struct TreeSpot: Equatable {
        var root: String?
        var isRoot: Bool
    }

    /// 즐겨찾기 고치기 (창이 저장하고 다시 채운다)
    enum FavoriteEdit: Equatable {
        /// 그 경로의 줄에 이름 붙이기 (빈 이름이면 원래 이름으로)
        case name(String, String)
        /// 그 경로의 줄을 그룹(nil이면 그룹 없음)의 index번째 자리로 (그 줄을 빼낸 뒤의 자리)
        case move(String, group: Int?, index: Int)
        case newGroup
        case nameGroup(Int, String)
        case collapse(Int, Bool)
        /// 그룹 from을 자리 to로 (옮긴 뒤의 자리)
        case moveGroup(Int, to: Int)
        /// 그 경로의 줄을 보이는 줄들 사이 gap번째 틈에 끌어 놓았다 (틈은 끄는 줄도 센 번호)
        case drop(String, gap: Int)
        case dropGroup(Int, gap: Int)
        /// keepItems면 그룹만 풀고, 아니면 안의 것도 즐겨찾기에서 뺀다
        case removeGroup(Int, keepItems: Bool)
    }

    final class Section {
        let key: String
        let title: String
        var rows: [Row]
        init(key: String, title: String, rows: [Row]) {
            self.key = key
            self.title = title
            self.rows = rows
        }
    }

    /// Global(이 Mac·즐겨찾기)을 Pinned보다 위에 둔다 (사이드바 설정. 다음 reload부터 따른다)
    var commonFirst = false
    /// 늘 보일 곳 (세션의 places, Windows와 같은 값. 다음 reload부터 따른다)
    var placeKeys: [String] = []
    var treeFollow = true {
        didSet {
            guard oldValue != treeFollow else { return }
            if treeFollow { followTree() } else { treeReveal = nil; treeChanged() }
        }
    }
    /// 폴더 트리 (공용 규칙 sakadu::side_tree. Windows와 같다): 이 Mac › 디스크 › 폴더, 늘 보일 곳 › 폴더.
    /// 펼침과 읽은 하위 폴더는 앱이 켜 있는 동안만 둔다 (저장하지 않는다: 꺼진 NAS를 시작할 때 읽지 않게)
    private nonisolated(unsafe) let tree: OpaquePointer = sakadu_tree_new()!
    /// 숨김 항목 보기: 트리가 숨긴 폴더를 보일지 (지금 보는 폴더로 가는 길은 늘 보인다)
    var showHidden = false { didSet { if showHidden != oldValue { treeChanged() } } }
    /// 지금 폴더까지 펼친 뒤 그 줄이 생기면 보이게 스크롤한다 (손으로 펼치고 접으면 그만둔다)
    private var treeReveal: (root: String?, path: String)?
    /// 이름을 고치는 동안 트리가 바뀌었다: 끝난 뒤에 다시 채운다 (줄이 밀려 입력 칸이 엉뚱한 줄에 남지 않게)
    private var treeDirty = false
    /// 이 Mac 줄을 펼쳤는가 (Windows처럼 처음에는 접혀 있다)
    var computerOpen: Bool { sakadu_tree_root_twisty(tree, nil, showHidden, nil) == 2 }
    /// 이 Mac 줄이 여는 곳 (Windows의 내 PC: 디스크 목록)
    static let computerPath = "/Volumes"
    /// 끌어 온 파일을 이 공간에 고정할 수 있는가 / 고정하기 (Pinned 묶음에 놓을 때)
    var canPin: (([String]) -> Bool)?
    var addPins: (([String]) -> Bool)?
    /// 우클릭 › 열기: 지금 탭에서
    var onOpen: ((String) -> Void)?
    /// 줄을 누르거나 Return으로 열었다 (flip: ⌘를 누르고 있다 → 새 탭·지금 탭을 설정과 반대로).
    /// 어디에 열지는 메인 창이 정한다 (이미 열린 탭으로 가기, 새 탭에서 열기: 사이드바 설정)
    var onPick: ((String, Bool) -> Void)?
    /// 우클릭 › 새 탭에서 열기
    var onOpenInTab: ((String) -> Void)?
    /// 알릴 말 (디스크를 꺼내지 못했을 때)
    var onNote: ((String) -> Void)?
    /// 즐겨찾기 줄의 우클릭 › 즐겨찾기에서 빼기
    var onRemoveFavorite: ((String) -> Void)?
    /// 즐겨찾기 구역(구역 이름 위, 줄 사이)에 끌어 놓았다: 즐겨찾기에 넣는다. 넣을 수 있는 것이면 true
    var canAddFavorites: (([String]) -> Bool)?
    var addFavorites: (([String]) -> Bool)?
    /// 지금 보이는 즐겨찾기 줄들의 경로 (기본 폴더들도. 처음 넣거나 뺄 때 보이던 그대로 적어 두려고)
    var favoritePaths: [String] { sections.first { $0.key == "favs" }?.rows.filter { $0.groupHead == nil }.map(\.path) ?? [] }
    /// 즐겨찾기의 이름·그룹·순서를 고쳤다
    var onFavoriteEdit: ((FavoriteEdit) -> Void)?
    /// 즐겨찾기 그룹들의 이름 (번호 차례)
    private(set) var favoriteGroups: [String] = []
    /// 고정한 곳 줄의 우클릭 › 고정 풀기
    var onUnpin: ((String) -> Void)?
    /// 고정한 곳 줄을 고쳤다: 이름 붙이기(빈 이름이면 원래 이름으로), 틈에 끌어 놓기(틈은 끄는 줄도 센 번호), 즐겨찾기로 옮기기
    enum PinEdit: Equatable {
        case name(String, String)
        case drop(String, gap: Int)
        case toFavorites(String)
    }
    var onPinEdit: ((PinEdit) -> Void)?
    /// Link 줄로 할 일 (#168): 누르기(flip은 onPick과 같다), 지금 탭에서 열기, 새 탭에서 열기, 이름 고치기.
    /// 경로만 같고 다른 폴더로 바뀌어 있을 수 있어, 여는 쪽이 Link 폴더를 확인한 뒤에 연다
    enum LinkAct: Equatable {
        case pick(flip: Bool)
        case open
        case openInTab
        case name(String)
    }
    var onLink: ((FolderLink, LinkAct) -> Void)?
    /// Link 구역을 접거나 펼쳤다 (true면 접었다)
    var onFoldLinks: ((Bool) -> Void)?
    /// 새 Link 만들기 (머리글의 +, 우클릭 메뉴) / 설정 › Link 열기
    var onNewLink: (() -> Void)?
    var onLinkSettings: (() -> Void)?
    /// Link 줄에 놓기: Link 폴더를 확인한 뒤 넣는다 (경로들, ⌥로 복사만인지, Link)
    var performLinkDrop: (([String], Bool, FolderLink) -> Bool)?
    /// 폴더 줄 위에 파일 놓기 (창이 지금 칸에 잇는다): 놓으면 무엇을 할지(경로들, ⌥로 복사만인지, 놓을 폴더), 놓기
    var dropOperation: (([String], Bool, String) -> NSDragOperation)?
    var performDrop: (([String], Bool, String) -> Bool)?
    var onWorkspace: ((Int) -> Void)?
    /// 지금 칸의 폴더: 그 줄이 떠 있는 카드가 된다
    var currentPath = "" {
        didSet {
            guard currentPath != oldValue else { return }
            outline.needsDisplay = true
            followTree()
        }
    }

    private let switcher = WorkspaceSwitch()
    /// 패널 (머리·목록·찾기 결과): 사이드바 안에 있다가, 접어 둔 동안 잠시 띄우면 칸 위의 카드로 옮겨 간다 (`movePanel`)
    let panelBox = NSView()
    /// 머리 오른쪽의 접기 단추 (Windows의 SidePin: 회전판은 이름 줄 오른쪽 끝)
    let collapseButton = IconButton(icon: "sidebar-left", tip: "접기", key: "⌃⌘S", size: NSSize(width: Tok.mini, height: Tok.mini), radius: Tok.rCtrl)
    /// 접기 단추를 눌렀다
    var onCollapse: (() -> Void)?
    /// 패널이 사이드바 안에 있을 때의 자리 (레일 폭만큼 들인다)
    private var boxInSidebar: [NSLayoutConstraint] = []
    private var boxLead: NSLayoutConstraint?
    private var headerTop: NSLayoutConstraint?
    private var collapseY: NSLayoutConstraint?
    /// 회전판 (Workspace 보기가 회전판일 때 머리 자리)
    let carousel = WorkspaceCarousel()
    /// 머리 자리의 높이·레일 자리 (보기와 레일 변에 따라 바뀐다)
    private var headerHeight: NSLayoutConstraint?
    /// 유리판 안 왼쪽 줄에 둔 레일 (레일 보기이고 변이 왼쪽일 때만)
    private weak var rail: NSView?
    /// 목록 보기에서 머리 단추를 눌렀다: 바꾸기 판 (메인 창이 만든다)
    var switchMenu: (() -> NSMenu?)?
    /// 머리의 공간을 우클릭: 지금 공간의 메뉴
    var currentSpaceMenu: (() -> NSMenu?)?

    /// Workspace 보기: 레일은 머리에 이름만, 목록은 단추(누르면 바꾸기 판), 회전판은 공간 타일
    var spaceView: SpaceView = .rail {
        didSet {
            guard spaceView != oldValue, isViewLoaded else { return }
            applyHeader()
        }
    }
    private let outline = SidebarOutline()
    /// 탭을 끌어 놓을 구역의 테두리 (showTabDrop)
    private let tabDropRing = TabDropRing()
    private let listScroll = NSScrollView()
    private var searchPanel: NSView?
    private var sections: [Section] = []
    private var rowItems: [ObjectIdentifier: (Section, Int)] = [:]
    /// 구역마다의 줄 상자 (맥 목록이 줄마다 묻는다: 트리 줄이 수천 개여도 바로 찾게 구역별 배열로 둔다)
    private var boxes: [ObjectIdentifier: [RowBox]] = [:]

    override func loadView() {
        let v = NSView()
        switcher.translatesAutoresizingMaskIntoConstraints = false
        switcher.target = self
        switcher.action = #selector(showWorkspaceMenu)
        switcher.onMenu = { [weak self] in self?.currentSpaceMenu?() }
        carousel.translatesAutoresizingMaskIntoConstraints = false

        let scroll = listScroll
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = outline
        scroll.automaticallyAdjustsContentInsets = false
        scroll.contentInsets = NSEdgeInsets(top: 0, left: 0, bottom: Tok.spS, right: 0)

        let col = NSTableColumn(identifier: .init("main"))
        col.resizingMask = .autoresizingMask
        outline.addTableColumn(col)
        outline.outlineTableColumn = col
        outline.headerView = nil
        // .sourceList는 구역 머리 위에 13pt를 더 띄운다: 간격은 시안 값(heightOfRow)만 쓰게 plain으로 둔다. 유리 바탕은 분할 창 사이드바가 그린다
        outline.style = .plain
        outline.rowSizeStyle = .custom
        outline.selectionHighlightStyle = .none
        outline.backgroundColor = .clear
        outline.indentationPerLevel = 0
        outline.intercellSpacing = NSSize(width: 0, height: 0)
        outline.floatsGroupRows = false
        outline.dataSource = self
        outline.delegate = self
        outline.target = self
        outline.action = #selector(clicked)
        outline.onActivate = { [weak self] in self?.openSelected() }
        outline.onRowKey = { [weak self] key in self?.rowKey(key) ?? false }
        outline.onTreeKey = { [weak self] right in self?.treeKey(right: right) ?? false }
        outline.onMenu = { [weak self] in self?.contextMenu(row: $0) }
        outline.onMiddle = { [weak self] in self?.openRowInTab($0) }
        outline.rowLook = { [weak self] in self?.rowLook($0) ?? (false, false) }
        outline.registerForDraggedTypes([.fileURL, Self.favoriteDragType])
        // 즐겨찾기 줄은 사이드바 안에서만 끌어 옮긴다 (밖으로는 끌려 나가지 않는다)
        outline.setDraggingSourceOperationMask(.move, forLocal: true)
        outline.setDraggingSourceOperationMask([], forLocal: false)
        outline.focusRingType = .none
        outline.setAccessibilityLabel("사이드바")

        let box = panelBox
        box.translatesAutoresizingMaskIntoConstraints = false
        collapseButton.target = self
        collapseButton.action = #selector(collapseClicked)
        box.addSubview(switcher)
        box.addSubview(carousel)
        box.addSubview(scroll)
        box.addSubview(collapseButton)
        v.addSubview(box)
        let height = switcher.heightAnchor.constraint(equalToConstant: Tok.ctrl)
        let lead = switcher.leadingAnchor.constraint(equalTo: box.leadingAnchor, constant: Tok.spS)
        let listLead = scroll.leadingAnchor.constraint(equalTo: box.leadingAnchor)
        // 작업 공간 머리가 신호등 바로 아래 (창 위에서 48 = 작업 막대 52 - 4). 맥의 안전 영역은 쓰지 않는다:
        // 단추 없는 시스템 도구 막대는 66을 내준다 (작업 막대는 52다. Windows와 같다). 떠 있는 카드에서는 카드 위 끝에서 (`movePanel`)
        let top = switcher.topAnchor.constraint(equalTo: box.topAnchor, constant: Self.headerTopInSidebar)
        let pinY = collapseButton.centerYAnchor.constraint(equalTo: switcher.topAnchor, constant: Tok.ctrl / 2)
        NSLayoutConstraint.activate([
            top,
            lead,
            // 오른쪽 끝은 접기 단추 자리 (단추 + 양옆 틈)
            switcher.trailingAnchor.constraint(equalTo: box.trailingAnchor, constant: -(Tok.spS + Tok.mini + Tok.spXS)),
            height,
            collapseButton.trailingAnchor.constraint(equalTo: box.trailingAnchor, constant: -Tok.spS),
            pinY,
            // 회전판은 머리 자리 전체 (패널 너비. 자리 계산이 양옆 여백과 접기 단추 자리를 둔다)
            carousel.topAnchor.constraint(equalTo: switcher.topAnchor),
            carousel.leadingAnchor.constraint(equalTo: switcher.leadingAnchor, constant: -Tok.spS),
            carousel.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            carousel.bottomAnchor.constraint(equalTo: switcher.bottomAnchor),
            scroll.topAnchor.constraint(equalTo: switcher.bottomAnchor),  // 시안 .ws-switch: 아래 여백 없음
            listLead,
            scroll.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: box.bottomAnchor),
        ])
        headerHeight = height
        headerTop = top
        collapseY = pinY
        view = v
        movePanel(into: nil)
        applyHeader()
    }

    /// 사이드바 안에서 머리의 위 끝 (창 위에서 48)
    static let headerTopInSidebar = Tok.bar + Tok.spXS - Tok.spS

    /// 패널을 옮긴다: nil이면 사이드바 안(레일 폭만큼 들여), 아니면 그 뷰(떠 있는 카드)를 가득 채운다
    func movePanel(into host: NSView?) {
        let box = panelBox
        guard box.superview !== (host ?? view) || boxInSidebar.isEmpty else { return }
        endWorkspaceRename(commit: true)
        NSLayoutConstraint.deactivate(boxInSidebar)
        box.removeFromSuperview()
        let to = host ?? view
        to.addSubview(box)
        let lead = box.leadingAnchor.constraint(equalTo: to.leadingAnchor, constant: host == nil ? railInset : 0)
        boxInSidebar = [
            box.topAnchor.constraint(equalTo: to.topAnchor),
            lead,
            box.trailingAnchor.constraint(equalTo: to.trailingAnchor),
            box.bottomAnchor.constraint(equalTo: to.bottomAnchor),
        ]
        NSLayoutConstraint.activate(boxInSidebar)
        boxLead = host == nil ? lead : nil
        headerTop?.constant = host == nil ? Self.headerTopInSidebar : Tok.spXS
        to.layoutSubtreeIfNeeded()
    }

    /// 패널이 지금 떠 있는 카드에 있는가
    var panelFloats: Bool { panelBox.superview != nil && panelBox.superview !== view }

    /// 사이드바를 접었으면 사이드바 안의 패널을 뗀다 (레일만 남는다). 숨기기만 하면 패널의 자리 규칙이 남아 사이드바가 레일 폭까지 줄지 않는다
    func showPanel(_ on: Bool) {
        if on {
            if panelBox.superview == nil { movePanel(into: nil) }
        } else if panelBox.superview === view {
            endWorkspaceRename(commit: true)
            NSLayoutConstraint.deactivate(boxInSidebar)
            boxInSidebar = []
            boxLead = nil
            panelBox.removeFromSuperview()
        }
    }

    /// 패널이 보이는 곳에 있는가 (사이드바 안이나 떠 있는 카드)
    var panelInWindow: Bool { panelBox.superview != nil }

    /// 접기 단추의 그림: 패널이 왼쪽이면 왼쪽 막대, 오른쪽이면 오른쪽 막대 (Windows G_COLLAPSE·G_COLLAPSE_RIGHT)
    func setCollapseSide(right: Bool) {
        if let art = Icons.image(right ? "sidebar-right" : "sidebar-left", label: collapseButton.tipName) { collapseButton.setArt(art) }
    }

    @objc private func collapseClicked() { onCollapse?() }

    /// 보기에 맞춰 머리를 바꾼다: 레일은 이름만(누르는 것이 아니다), 목록은 단추, 회전판은 타일 (높이 CAROUSEL_H)
    private func applyHeader() {
        endWorkspaceRename(commit: true)
        let wheel = spaceView == .carousel
        switcher.plain = spaceView == .rail
        switcher.isHidden = wheel
        carousel.isHidden = !wheel
        headerHeight?.constant = wheel ? Tok.carouselH : Tok.ctrl
        // 접기 단추: 머리 줄의 가운데, 회전판은 이름 줄의 가운데 (이름 줄의 높이는 너비와 상관없다)
        collapseY?.constant = wheel ? Geom.carousel(area: CGRect(x: 0, y: 0, width: 240, height: Tok.carouselH), n: 1, current: 0, shift: 0, nameW: 40,
                                                    reserve: WorkspaceCarousel.reserve).nameButton.midY : Tok.ctrl / 2
        view.needsLayout = true
    }

    /// 레일을 유리판 안 왼쪽 줄에 둔다 (nil이면 치운다): 작업 막대 아래부터 바닥까지 BAR_W, 머리와 목록은 그 오른쪽
    func placeRail(_ r: NSView?) {
        guard isViewLoaded, r !== rail || r?.superview !== view else { return }
        if let old = rail, old.superview === view { old.removeFromSuperview() }
        rail = r
        boxLead?.constant = r == nil ? 0 : Tok.barW
        guard let r else { return }
        r.removeFromSuperview()
        r.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(r)
        NSLayoutConstraint.activate([
            r.topAnchor.constraint(equalTo: view.topAnchor, constant: Tok.bar),
            r.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            r.widthAnchor.constraint(equalToConstant: Tok.barW),
            r.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
    }

    /// 사이드바 안 왼쪽에 레일이 있으면 그 폭 (사이드바 전체 너비 = 패널 너비 + 이 폭)
    /// 확인용: 보이는 줄의 칸 뷰가 모두 목록 너비를 채우는지 (안쪽 들여쓰기 뺌)
    var debugCellsFill: Bool {
        view.layoutSubtreeIfNeeded()
        return (0..<outline.numberOfRows).allSatisfy { r in
            guard let v = outline.view(atColumn: 0, row: r, makeIfNecessary: false) else { return true }
            return abs(v.frame.maxX - outline.bounds.width) < 2
        }
    }

    var railInset: CGFloat { rail?.superview === view ? Tok.barW : 0 }

    // ── 찾기 결과 ──

    /// 찾기 결과 자리를 구역 목록과 같은 자리에 둔다 (처음엔 숨긴다)
    func setSearchPanel(_ p: NSView) {
        p.translatesAutoresizingMaskIntoConstraints = false
        p.isHidden = true
        panelBox.addSubview(p)
        NSLayoutConstraint.activate([
            p.topAnchor.constraint(equalTo: listScroll.topAnchor),
            p.leadingAnchor.constraint(equalTo: listScroll.leadingAnchor),
            p.trailingAnchor.constraint(equalTo: panelBox.trailingAnchor),
            p.bottomAnchor.constraint(equalTo: panelBox.bottomAnchor),
        ])
        searchPanel = p
    }

    /// 찾는 동안은 구역 목록 대신 결과를 보인다 (작업 공간 메뉴는 그대로)
    func showSearch(_ on: Bool) {
        listScroll.isHidden = on
        searchPanel?.isHidden = !on
    }

    var isShowingSearch: Bool { searchPanel?.isHidden == false }

    /// 고른 줄에서 누른 키: ⌘⌫는 그 줄을 치우고(고정 풀기, 즐겨찾기에서 빼기, 그룹 지우기), F2는 이름을 고친다.
    /// 우클릭 메뉴의 같은 줄을 부른다 (규칙이 한 곳에 있게). 그 줄에 그런 메뉴가 없으면 false
    func rowKey(_ key: SidebarOutline.RowKey) -> Bool {
        let titles = key == .remove ? ["고정 풀기", "즐겨찾기에서 빼기", "그룹 지우기"] : ["이름 바꾸기…"]
        guard outline.selectedRow >= 0, let item = contextMenu(row: outline.selectedRow)?.items.first(where: { titles.contains($0.title) }),
              let action = item.action else { return false }
        return NSApp.sendAction(action, to: item.target, from: item)
    }

    /// 확인용: 그 구역의 그 경로 줄을 고르고 키를 누른 것처럼
    func debugRowKey(_ key: SidebarOutline.RowKey, path: String, section: String) -> Bool {
        guard let r = favoriteRow(in: section, where: { $0.path == path }) else { return false }
        outline.selectRowIndexes([r], byExtendingSelection: false)
        return rowKey(key)
    }

    /// 시험용: 그 경로 줄의 우클릭 메뉴 항목 이름들
    func debugMenuTitles(path: String) -> [String] {
        debugRow(path: path).flatMap { contextMenu(row: $0)?.items.map(\.title) } ?? []
    }

    /// 시험용: 디스크 줄의 남은 자리 글
    var debugDiskDetails: [String] { sections.flatMap { $0.rows.compactMap(\.detail) } }

    /// 확인용: 작업 공간 단추가 그리는 기본 아이콘의 이름
    var debugSwitcherBuiltin: String? { switcher.builtin }
    /// 구역은 이름을 그리지 않는다: 구역 자리는 "#" + 구역 키 ("#pinned", "#places", "#favs")
    var debugTitles: [String] { sections.flatMap { ["#" + $0.key] + $0.rows.map(\.title) } }

    /// 시험용: 줄마다 (윗줄 끝과 이 줄 시작 사이 틈, 구역 머리인가)
    var debugRowGaps: [(gap: CGFloat, header: Bool)] {
        (1..<max(1, outline.numberOfRows)).map { r in
            (outline.rect(ofRow: r).minY - outline.rect(ofRow: r - 1).maxY, outline.item(atRow: r) is Section)
        }
    }

    /// 시험용: 작업 공간 메뉴의 창 위에서부터 거리
    var debugWorkspaceName: String { switcher.name }
    var debugSwitcherTop: CGFloat {
        guard let h = view.window?.contentView?.frame.height else { return -1 }
        return h - switcher.convert(switcher.bounds, to: nil).maxY
    }
    /// 확인용: 머리 단추의 자리 (창 좌표)
    var debugHeaderFrame: NSRect { switcher.convert(switcher.bounds, to: nil) }
    /// 확인용: 머리 자리의 높이와 왼쪽 끝 (사이드바 안), 머리가 이름만인지
    var debugHeader: (height: CGFloat, left: CGFloat, plain: Bool, wheel: Bool) {
        view.layoutSubtreeIfNeeded()
        return (switcher.frame.height, switcher.convert(switcher.bounds, to: view).minX, switcher.plain, !carousel.isHidden)
    }

    // ── 채우기 ──

    private var workspaces: [WorkspaceInfo] = []
    private var currentWorkspace = 0

    func setWorkspaces(_ list: [WorkspaceInfo], current: Int) {
        workspaces = list
        currentWorkspace = current
        let ws = list.indices.contains(current) ? list[current] : nil
        switcher.name = ws?.name ?? "기본"
        switcher.color = Pal.workspace(ws?.color ?? "")
        switcher.icon = ws?.icon
        switcher.builtin = ws?.builtin
        carousel.spaces = list
        carousel.current = current
    }

    /// Link들과, 그 구역을 접었는지 (세션의 fold=links)
    private var links: [FolderLink] = []
    private var linksFolded = false
    /// 이름을 고치는 동안 Link가 바뀌었다: 끝난 뒤에 다시 채운다
    private var linksDirty = false

    /// Link 목록이나 접기가 바뀌었다: Link 구역만 다시 채운다
    func setLinks(_ list: [FolderLink], folded: Bool) {
        guard list != links || folded != linksFolded else { return }
        links = list
        linksFolded = folded
        if rowField != nil { linksDirty = true } else { reloadLinks() }
        nameNewLink()
    }

    /// 방금 만든 Link(폴더 경로)의 줄이 보이면 그 자리에서 이름을 고친다. 접어 두었으면 그대로 둔다
    var newLink: String? { didSet { nameNewLink() } }

    private func nameNewLink() {
        guard let folder = newLink, let link = links.first(where: { $0.path == folder }) else { return }
        newLink = nil
        beginLinkRename(link)
    }

    /// Link 구역: 머리글과, 펼쳤으면 Link마다 한 줄. Link가 없으면 구역도 없다 (Windows와 같다)
    private func linkSection() -> Section? {
        guard !links.isEmpty else { return nil }
        var rows = [Row(title: "링크", path: "", art: .icon(linksFolded ? "chevron-right" : "chevron-down"), collapsed: linksFolded, linkHead: true)]
        if !linksFolded { rows += links.map { Row(title: $0.name, path: $0.path, art: .glyph($0.icon), link: $0) } }
        return Section(key: "links", title: "링크", rows: rows)
    }

    private func reloadLinks() {
        // 아직 한 번도 채우지 않았으면 첫 reload가 함께 채운다
        guard let favs = sections.firstIndex(where: { $0.key == "favs" }) else { return }
        rebuildKeepingRow {
            sections.removeAll { $0.key == "links" }
            if let s = linkSection() { sections.insert(s, at: favs + 1) }
        }
    }

    private var lastPins: [SideItem] = []
    private var lastFavorites: [SideItem]?

    /// favorites가 nil이면(즐겨찾기 파일이 아직 없으면) 맥의 기본 폴더들을 보인다
    func reload(pins: [SideItem], favorites: [SideItem]?) {
        lastPins = pins
        lastFavorites = favorites
        // 이름을 따로 붙이지 않은 줄(저장된 이름이 경로 끝 그대로)은 탭·경로 막대와 같은 맥의 표시 이름으로 보인다 ("Library" → "라이브러리")
        func title(_ item: SideItem) -> String { item.name == (item.path as NSString).lastPathComponent ? Fmt.displayName(item.path) : item.name }
        let pinRows = pins.map { Row(title: title($0), path: $0.path, art: Self.art(for: $0.path, isDir: $0.isDir)) }
        endRowRename(commit: false)
        favoriteGroups = (favorites ?? []).filter(\.isGroup).map(\.name)
        // 그룹 없는 줄들, 그다음 그룹마다 머리 줄과 (펼쳐져 있으면) 그 안의 줄들
        let favs = favorites.map { list in
            var rows: [Row] = []
            var group: Int?
            var hidden = false
            for item in list {
                if item.isGroup {
                    group = (group ?? -1) + 1
                    hidden = item.collapsed
                    rows.append(Row(title: item.name, path: "", art: .icon(item.collapsed ? "chevron-right" : "chevron-down"), groupHead: group, collapsed: item.collapsed))
                } else if !hidden {
                    rows.append(Row(title: title(item), path: item.path, art: Self.art(for: item.path, isDir: item.isDir), inGroup: group))
                }
            }
            return rows
        } ?? Self.defaultFavorites()
        // 고정한 것이 없으면 안내 두 줄 (Windows와 같은 말. 고정하는 길은 끌어 놓기와 우클릭 메뉴)
        let pinned = Section(key: "pinned", title: "이 공간에 고정", rows: pinRows.isEmpty ? [Self.pinHint] : pinRows)
        // Global: 이 Mac(과 펼치면 그 디스크), 늘 보일 곳, 즐겨찾기, Link. Pinned와 어느 쪽을 위에 둘지는 설정이 정한다
        linksDirty = false
        let common = [Section(key: "places", title: "즐겨찾기", rows: places()), Section(key: "favs", title: "", rows: favs)] + [linkSection()].compactMap { $0 }
        sections = commonFirst ? common + [pinned] : [pinned] + common
        rebuild()
    }

    /// 고정한 것이 없을 때의 안내 (Windows와 같은 말)
    static let pinHint = Row(title: "이 공간에 고정한 폴더가 없어요", path: "", art: .folder, isPlaceholder: true, detail: "끌어 놓거나 우클릭으로 고정해요")

    /// 구역들을 바꾼 뒤 목록을 다시 그린다
    private func rebuild() {
        boxes = Dictionary(uniqueKeysWithValues: sections.map { s in (ObjectIdentifier(s), s.rows.indices.map { RowBox(section: s, index: $0) }) })
        outline.reloadData()
        expandAll()
        lowerExtra = -1
        placeLowerBlock()
    }

    /// 구역 하나를 바꾸고 다시 그린다. 키보드로 고른 줄은 다시 채운 뒤에도 같은 줄에 (줄이 늘고 줄어 번호가 밀려도)
    private func rebuildKeepingRow(_ change: () -> Void) {
        let kept = (outline.item(atRow: outline.selectedRow) as? RowBox).map { ($0.section.key, $0.section.rows[$0.index]) }
        change()
        rebuild()
        guard let (key, was) = kept else { return }
        let same = favoriteRow(in: key) { row in
            row.path == was.path && row.tree == was.tree && row.groupHead == was.groupHead && row.linkHead == was.linkHead
                && (row.title == was.title || was.link != nil)
        }
        // Link를 고른 채 구역을 접었으면 머리글로
        if let r = same ?? (was.link == nil ? nil : favoriteRow(in: key) { $0.linkHead }) {
            outline.selectRowIndexes([r], byExtendingSelection: false)
        }
    }

    // ── 아래 묶음 바닥 붙이기 ──

    /// 아래 묶음의 첫 구역 (그 머리가 구분선이다): Global이 위면 Pinned, 아니면 이 Mac의 구역
    private var lowerFirst: Section? { sections.first { $0.key == (commonFirst ? "pinned" : "places") } }
    /// 구분선 위에 더 띄우는 높이 (아래 묶음을 목록 아래 끝에 붙이려고)
    private var lowerExtra: CGFloat = 0

    private func rowsHeight(_ s: Section) -> CGFloat { s.rows.reduce(0) { $0 + ($1.isPlaceholder ? Tok.sideHintH : Tok.sideRow) } }

    /// 위 묶음이 짧으면 아래 묶음(구분선부터)을 목록 아래 끝에 붙이고, 길면 바로 아래에 잇는다 (Windows side_slots와 같은 계산)
    private func placeLowerBlock() {
        guard let lower = lowerFirst, let split = sections.firstIndex(where: { $0 === lower }) else { return }
        let upper = sections[..<split].reduce(CGFloat(0)) { $0 + Self.headerH + rowsHeight($1) }
        let below = sections[split...].reduce(Tok.sideDividerH + 4) { $0 + rowsHeight($1) } + CGFloat(sections.count - split - 1) * Self.headerH
        let inset = listScroll.contentInsets
        let listH = max(0, listScroll.contentView.bounds.height - inset.top - inset.bottom)
        let extra = max(0, CGFloat(sakadu_side_common_top(Float(upper), Float(below), Float(listH), 0)) - upper).rounded()
        guard extra != lowerExtra else { return }
        lowerExtra = extra
        let r = outline.row(forItem: lower)
        guard r >= 0 else { return }
        outline.noteHeightOfRows(withIndexesChanged: [r])
        (outline.view(atColumn: 0, row: r, makeIfNecessary: false) as? SectionHeaderView)?.lineY = extra + Tok.spS
    }

    override func viewDidLayout() {
        super.viewDidLayout()
        // 떠 있는 유리 사이드바에서는 AppKit이 이미 위 여백을 둔다. 창 위 끝에서 잰 위치는 그대로 둔다.
        if panelBox.superview === view, let content = view.window?.contentView, let headerTop {
            let inset = content.convert(content.bounds, to: nil).maxY - view.convert(view.bounds, to: nil).maxY
            let top = max(0, Self.headerTopInSidebar - inset)
            if abs(headerTop.constant - top) >= 0.5 { headerTop.constant = top }
        }
        placeLowerBlock()
    }

    /// 구분선이 아닌 구역 머리의 높이 (보이지 않는다. 개요 보기의 줄은 0일 수 없다)
    static let headerH: CGFloat = 1

    /// 확인용: 그 경로 줄에 마우스를 올린 것처럼 하고, 그 줄이 올린 줄이 되었는지 (nil이면 내린다)
    func debugHover(path: String?) -> Bool {
        let r = path.flatMap { debugRow(path: $0) } ?? -1
        outline.debugHover(r)
        return r >= 0 && outline.hoverRow == r
    }
    /// 확인용: 그 경로 줄이 지금 위치(떠 있는 카드)로 그려지는지
    func debugIsCurrent(path: String) -> Bool { debugRow(path: path).map { rowLook($0).current } ?? false }
    /// 확인용: 구분선 줄의 높이 (구분선 줄이 없으면 -1)
    var debugDividerHeight: CGFloat {
        guard let lower = lowerFirst else { return -1 }
        let r = outline.row(forItem: lower)
        return r < 0 ? -1 : outline.rect(ofRow: r).height
    }
    /// 확인용: 마지막으로 받은 것으로 다시 채운다 (늘 보일 곳을 바꾼 뒤)
    func debugRefill() { reload(pins: lastPins, favorites: lastFavorites) }

    /// 확인용: 구분선 위에 더 띄운 높이, 아래 묶음 마지막 줄의 아래 끝과 목록 아래 끝 사이
    var debugLowerExtra: CGFloat { lowerExtra }
    var debugBottomGap: CGFloat {
        let n = outline.numberOfRows
        guard n > 0 else { return -1 }
        let inset = listScroll.contentInsets
        return listScroll.contentView.bounds.height - inset.top - inset.bottom - outline.rect(ofRow: n - 1).maxY
    }

    // ── 이 Mac ──

    /// 이 Mac 줄을 펼치거나 접는다 (디스크 줄을 보이거나 숨긴다)
    func setComputerOpen(_ open: Bool) {
        guard open != computerOpen else { return }
        treeReveal = nil
        _ = sakadu_tree_set_open(tree, nil, nil, open)
        treeChanged()
    }

    deinit { sakadu_tree_free(tree) }

    // ── 폴더 트리 ──

    /// 트리가 지금 보는 폴더로 칠 곳 (압축 파일 안은 디스크의 폴더가 아니라 뺀다)
    private var treeKeep: String? { currentPath.isEmpty || Archive.of(currentPath) != nil ? nil : currentPath }

    private static func twist(_ code: UInt8) -> Twist { code == 2 ? .open : code == 1 ? .closed : .none }

    /// 트리 줄을 공용 규칙으로 모은다 (Windows rebuild_tree와 같은 차례): 이 Mac 아래(-1), 그다음 늘 보일 곳마다 (그 차례)
    private func treeRows(disks: [Row], places: [String], keep: String?) -> [(root: Int, row: Row)] {
        let n = withCStrings(disks.map(\.title)) { names in
            withCStrings(disks.map(\.path)) { paths in
                withCStrings(places) { sakadu_tree_rebuild(tree, names, paths, disks.count, $0, places.count, showHidden, keep) }
            }
        }
        guard n > 0, let base = sakadu_tree_rows(tree) else { return [] }
        return (0..<n).map { i in
            let t = base[i]
            let root = Int(t.root)
            let spot = TreeSpot(root: root < 0 ? nil : places[root], isRoot: false)
            // 안내 줄: 말은 공용 코드의 것 (이름 자리에 온다)
            if t.note != 0 { return (root, Row(title: String(cString: t.name), path: "", art: .folder, depth: Int(t.depth), tree: spot, isNote: true)) }
            let path = String(cString: t.path)
            // 이 Mac 아래 디스크는 디스크 줄 그대로 (트리 줄이라 용량 막대는 없다. 남은 자리는 이름표에. Windows와 같다), 폴더는 맥의 표시 이름으로
            var row = t.icon >= 0 && Int(t.icon) < disks.count ? disks[Int(t.icon)] : Row(title: treeName(path), path: path, art: .folder)
            row.usage = nil
            row.depth = Int(t.depth)
            row.twist = Self.twist(t.twisty)
            row.tree = spot
            return (root, row)
        }
    }

    /// 트리 폴더 줄의 이름: 맥의 표시 이름 ("Library" → "라이브러리"). 디스크에 묻는 것이라 앱이 켜 있는 동안 기억한다
    /// (폴더가 수천 개인 곳을 펼쳐도 트리가 바뀔 때마다 다시 묻지 않게. 이름을 바꾸면 경로가 달라져 새로 묻는다)
    private func treeName(_ path: String) -> String {
        if let name = treeNames[path] { return name }
        let name = Fmt.displayName(path)
        treeNames[path] = name
        return name
    }
    private var treeNames: [String: String] = [:]

    /// 트리 줄을 펼치거나 접는다 (손으로: 따라가던 스크롤은 그만둔다). 새로 읽어야 하면 뒷줄에서 읽는다
    private func toggleRow(_ row: Row) {
        guard let spot = row.tree, row.twist != .none else { return }
        treeReveal = nil
        // 뿌리 줄은 그 뿌리 자신 (이 Mac은 읽을 것이 없다)
        let path = spot.isRoot ? spot.root : row.path
        if sakadu_tree_set_open(tree, spot.root, path, row.twist != .open), let path { readTree(path) }
        treeChanged()
    }

    /// 하위 폴더를 뒷줄에서 읽고 트리에 넣는다 (읽는 중으로는 이미 적혀 있다).
    /// Swift 작업 줄(수가 정해져 있다) 대신 GCD 줄에서 읽는다: 꺼진 NAS·자동 마운트에서는 한참 멈출 수 있어서
    private func readTree(_ path: String) {
        treeReads += 1
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let kids = TreeKids(raw: sakadu_tree_read(path))
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    // 창이 없어졌으면 읽은 것만 푼다
                    guard let self else { sakadu_tree_finish(nil, path, kids.raw); return }
                    sakadu_tree_finish(self.tree, path, kids.raw)
                    self.treeReads -= 1
                    self.treeChanged()
                }
            }
        }
    }

    /// 뒷줄에서 읽는 중인 수 (확인용으로 기다릴 때 쓴다)
    private(set) var treeReads = 0

    /// 칸이 폴더를 읽었다: 트리가 그 폴더의 하위 폴더를 읽어 두었으면 고친다 (Windows의 observe)
    func observeTree(_ listing: Listing) {
        if listing.observe(tree) { treeChanged() }
    }

    /// 지금 칸의 폴더가 바뀌었다: 트리를 거기까지 펼친다 (Windows의 '지금 폴더 따라가기').
    /// 늘 보일 곳 가운데 그 폴더를 담은 가장 깊은 것 아래에서, 없으면 이 Mac › 디스크 아래에서. 접은 것을 다시 접지는 않는다
    private func followTree() {
        guard treeFollow, let dir = treeKeep else { return treeChanged() }
        let places = placeRows().map(\.path)
        let disks = Self.disks().map(\.path)
        var root: Int32 = -1
        let list = withCStrings(places) { p in withCStrings(disks) { d in sakadu_tree_follow(tree, p, places.count, d, disks.count, dir, &root) } }
        if let list {
            let items = sakadu_rows_items(list)
            for i in 0..<sakadu_rows_count(list) { readTree(String(cString: items![i].path)) }
            sakadu_rows_free(list)
            treeReveal = (root < 0 ? nil : places[Int(root)], dir)
        }
        treeChanged()
    }

    /// 트리가 바뀐 뒤: 이 Mac 구역을 다시 채우고, 따라간 폴더의 줄이 생겼으면 보이게 한다
    private func treeChanged() {
        if rowField != nil { treeDirty = true; return }
        reloadPlaces()
        guard let want = treeReveal,
              let r = (0..<outline.numberOfRows).first(where: { r in
                  guard let box = outline.item(atRow: r) as? RowBox else { return false }
                  let row = box.section.rows[box.index]
                  return !row.isNote && row.tree?.root == want.root && row.path == want.path
              }) else { return }
        outline.scrollRowToVisible(r)
        treeReveal = nil
    }

    /// 키보드 → ←: 트리 줄을 펼치고 접는다 (Windows tree_key_right·left). →는 펼친 줄이면 첫 하위 줄로, ←는 접힌 줄이면 부모 줄로
    func treeKey(right: Bool) -> Bool {
        let r = outline.selectedRow
        guard r >= 0, let box = outline.item(atRow: r) as? RowBox else { return false }
        let rows = box.section.rows
        let row = rows[box.index]
        guard let spot = row.tree else { return false }
        if right {
            switch row.twist {
            case .closed: toggleRow(row)
            case .open:
                if box.index + 1 < rows.count, rows[box.index + 1].depth > row.depth, !rows[box.index + 1].isNote { selectRow(r + 1) }
            case .none: break
            }
            return true
        }
        if row.twist == .open { toggleRow(row); return true }
        guard row.depth > 0, let p = rows[..<box.index].lastIndex(where: { $0.tree?.root == spot.root && $0.depth == row.depth - 1 && !$0.isNote }) else { return false }
        selectRow(r - (box.index - p))
        return true
    }

    private func selectRow(_ r: Int) {
        outline.selectRowIndexes([r], byExtendingSelection: false)
        outline.scrollRowToVisible(r)
    }

    private func expandAll() {
        for s in sections { outline.expandItem(s) }
    }

    /// 즐겨찾기를 아직 만들지 않았을 때 보일 맥 기본 폴더 (저장하지 않는다)
    static func defaultFavorites() -> [Row] {
        let home = NSHomeDirectory()
        let list = [home, home + "/Desktop", home + "/Documents", home + "/Downloads", "/Applications"]
        // 그림은 저장한 즐겨찾기와 같은 곳에서 정한다: 처음 하나를 넣었을 때 줄의 그림이 바뀌지 않게
        return list.filter { FileManager.default.fileExists(atPath: $0) }.map { Row(title: Fmt.displayName($0), path: $0, art: art(for: $0, isDir: true)) }
    }

    /// 이 Mac의 구역: 이 Mac 줄과 늘 보일 곳, 저마다 펼친 트리 줄을 그 아래에 (Windows와 같은 차례)
    private func places() -> [Row] {
        let disks = Self.disks()
        let places = placeRows(disks: disks)
        let keep = treeKeep
        let grown = treeRows(disks: disks, places: places.map(\.path), keep: keep)
        var rows = [Row(title: "이 Mac", path: Self.computerPath, art: .computer, twist: Self.twist(sakadu_tree_root_twisty(tree, nil, showHidden, keep)), tree: TreeSpot(root: nil, isRoot: true))]
        rows += grown.filter { $0.root < 0 }.map(\.row)
        for (i, place) in places.enumerated() {
            var place = place
            place.twist = Self.twist(sakadu_tree_root_twisty(tree, place.path, showHidden, keep))
            place.tree = TreeSpot(root: place.path, isRoot: true)
            rows.append(place)
            rows += grown.filter { $0.root == i }.map(\.row)
        }
        return rows
    }

    /// 늘 보일 곳의 줄 (세션의 places: 이름이면 그 사용자 폴더, 경로면 디스크)
    private func placeRows(disks: [Row]? = nil) -> [Row] {
        var rows: [Row] = []
        let home = NSHomeDirectory()
        // Windows의 이름(알려진 폴더)을 맥의 같은 폴더로 (videos는 맥의 Movies)
        let known = ["desktop": "Desktop", "downloads": "Downloads", "documents": "Documents", "pictures": "Pictures", "music": "Music", "videos": "Movies"]
        for key in placeKeys {
            if let leaf = known[key.lowercased()] {
                let path = home + "/" + leaf
                if FileManager.default.fileExists(atPath: path) { rows.append(Row(title: Fmt.displayName(path), path: path, art: .folder)) }
            } else if let d = (disks ?? Self.disks()).first(where: { $0.path == key }) {
                rows.append(d)
            }
        }
        return rows
    }

    /// 붙어 있는 디스크들 (이름, 쓴 만큼, 남은 자리 글, 꺼낼 수 있는지)
    static func disks() -> [Row] {
        let keys: [URLResourceKey] = [.volumeLocalizedNameKey, .volumeTotalCapacityKey, .volumeAvailableCapacityForImportantUsageKey, .volumeIsRemovableKey, .volumeIsLocalKey, .volumeIsEjectableKey, .volumeIsInternalKey]
        let urls = FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: keys, options: [.skipHiddenVolumes]) ?? []
        return urls.compactMap { u in
            let v = try? u.resourceValues(forKeys: Set(keys))
            let name = v?.volumeLocalizedName ?? u.lastPathComponent
            var usage: Double?
            var detail: String?
            // Finder처럼 지울 수 있는 캐시까지 남은 자리로 센다
            if let total = v?.volumeTotalCapacity, let free = v?.volumeAvailableCapacityForImportantUsage, total > 0 {
                usage = 1 - Double(free) / Double(total)
                detail = "\(Fmt.bytes(UInt64(total))) 중 \(Fmt.bytes(UInt64(max(0, free)))) 남음"
            }
            // 꺼낼 수 있는 것: 시스템이 꺼낼 수 있다고 한 디스크, 네트워크 디스크, 안에 달리지 않은 디스크. 시동 디스크는 아니다
            let ejectable = u.path != "/" && (v?.volumeIsEjectable == true || v?.volumeIsLocal == false || v?.volumeIsInternal == false)
            return Row(title: name, path: u.path, art: .file(u.path), usage: usage, detail: detail, ejectable: ejectable)
        }
    }

    /// 저장한 줄의 그림: 폴더는 폴더 아이콘, 파일(앱 같은 패키지 포함)은 그 아이콘
    static func art(for path: String, isDir: Bool) -> Art { isDir ? .folder : .file(path) }

    // ── 동작 ──

    @objc private func clicked() {
        let r = outline.clickedRow
        // 뿌리 줄 오른쪽 끝의 접기 표시를 누르면 펼치고 접기만 한다 (Windows와 같다)
        if r >= 0, let event = NSApp.currentEvent, let box = outline.item(atRow: r) as? RowBox, box.section.rows[box.index].twist != .none {
            let at = outline.convert(event.locationInWindow, from: nil)
            if SidebarRowView.twistRect(for: box.section.rows[box.index], width: outline.bounds.width, in: outline.rect(ofRow: r)).insetBy(dx: -Tok.spXS, dy: 0).contains(at) {
                toggleRow(box.section.rows[box.index])
                outline.deselectAll(nil)
                return
            }
        }
        openRow(r, flip: NSApp.currentEvent?.modifierFlags.contains(.command) == true)
        outline.deselectAll(nil)  // 마우스로 누른 줄에 키보드 선택 표시를 남기지 않는다
    }

    /// 확인용: 그 경로 줄의 접기 표시를 누른 것처럼
    func debugClickTwist(path: String) {
        guard let r = debugRow(path: path), let box = outline.item(atRow: r) as? RowBox else { return }
        toggleRow(box.section.rows[box.index])
    }

    // ── 우클릭 메뉴 ──

    /// 누른 줄의 메뉴: 열기, 새 탭에서 열기. 꺼낼 수 있는 디스크에는 꺼내기 (맨 끝).
    /// 즐겨찾기 줄에는 이름 바꾸기와 그룹으로 옮기기, 그룹 머리 줄에는 이름 바꾸기·풀기·지우기, 즐겨찾기 구역 이름과 빈 곳에는 새 그룹
    func contextMenu(row r: Int) -> NSMenu? {
        let menu = NSMenu()
        guard r >= 0, let box = outline.item(atRow: r) as? RowBox else {
            // 구역 이름 가운데는 즐겨찾기만, 그리고 줄이 없는 빈 곳
            if r >= 0, favoritesSection(outline.item(atRow: r)) == nil { return nil }
            let item = NSMenuItem(title: "새 그룹", action: #selector(menuNewGroup(_:)), keyEquivalent: "")
            item.target = self
            menu.addItem(item)
            return menu
        }
        let row = box.section.rows[box.index]
        func add(_ title: String, _ action: Selector, to m: NSMenu? = nil, tag: Int = 0) -> NSMenuItem {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            item.representedObject = row.path
            item.tag = tag
            (m ?? menu).addItem(item)
            return item
        }
        if let g = row.groupHead {
            _ = add("이름 바꾸기…", #selector(menuRenameRow(_:)), tag: g)
            menu.addItem(.separator())
            _ = add("그룹 풀기", #selector(menuUngroup(_:)), tag: g)
            _ = add("그룹 지우기", #selector(menuDeleteGroup(_:)), tag: g)
            return menu
        }
        if row.linkHead {
            _ = add("새 링크…", #selector(menuNewLink(_:)))
            menu.addItem(.separator())
            _ = add(linksFolded ? "펼치기" : "접기", #selector(menuFoldLinks(_:)))
            _ = add("링크 설정", #selector(menuLinkSettings(_:)))
            return menu
        }
        if let link = row.link {
            // 메뉴가 떠 있는 동안 Link 목록이 바뀔 수 있어 누른 Link 자체를 싣는다
            add("열기", #selector(menuOpenLink(_:))).representedObject = link
            add("새 탭에서 열기", #selector(menuOpenLinkInTab(_:))).representedObject = link
            menu.addItem(.separator())
            add("이름 바꾸기", #selector(menuRenameLink(_:))).representedObject = link
            _ = add("링크 설정", #selector(menuLinkSettings(_:)))
            return menu
        }
        guard !row.isPlaceholder, !row.path.isEmpty else { return nil }
        _ = add("열기", #selector(menuOpen(_:)))
        _ = add("새 탭에서 열기", #selector(menuOpenInTab(_:)))
        if row.twist != .none {
            // 같은 폴더가 이 Mac 아래와 늘 보일 곳 아래에 둘 다 있을 수 있어 누른 줄 자체를 싣는다
            add(row.twist == .open ? "접기" : "펼치기", #selector(menuToggle(_:))).representedObject = box
        }
        if box.section.key == "pinned" {
            menu.addItem(.separator())
            _ = add("이름 바꾸기…", #selector(menuRenamePin(_:)))
            _ = add("즐겨찾기에 두기", #selector(menuPinToFavorites(_:)))
            _ = add("고정 풀기", #selector(menuUnpin(_:)))
        }
        if box.section.key == "favs" {
            menu.addItem(.separator())
            _ = add("이름 바꾸기…", #selector(menuRenameRow(_:)), tag: -1)
            if !favoriteGroups.isEmpty {
                let sub = NSMenu()
                add("그룹 없음", #selector(menuMoveToGroup(_:)), to: sub, tag: -1).state = row.inGroup == nil ? .on : .off
                sub.addItem(.separator())
                for (g, name) in favoriteGroups.enumerated() {
                    add(name, #selector(menuMoveToGroup(_:)), to: sub, tag: g).state = row.inGroup == g ? .on : .off
                }
                let parent = NSMenuItem(title: "그룹으로 옮기기", action: nil, keyEquivalent: "")
                parent.submenu = sub
                menu.addItem(parent)
            }
            _ = add("즐겨찾기에서 빼기", #selector(menuRemoveFavorite(_:)))
        }
        if row.ejectable {
            menu.addItem(.separator())
            _ = add("꺼내기", #selector(menuEject(_:)))
        }
        return menu
    }

    @objc private func menuNewGroup(_ sender: NSMenuItem) { onFavoriteEdit?(.newGroup) }

    @objc private func menuNewLink(_ sender: Any?) { onNewLink?() }
    @objc private func menuFoldLinks(_ sender: NSMenuItem) { onFoldLinks?(!linksFolded) }
    @objc private func menuLinkSettings(_ sender: NSMenuItem) { onLinkSettings?() }
    @objc private func menuOpenLink(_ sender: NSMenuItem) {
        if let link = sender.representedObject as? FolderLink { onLink?(link, .open) }
    }
    @objc private func menuOpenLinkInTab(_ sender: NSMenuItem) {
        if let link = sender.representedObject as? FolderLink { onLink?(link, .openInTab) }
    }
    @objc private func menuRenameLink(_ sender: NSMenuItem) {
        if let link = sender.representedObject as? FolderLink { beginLinkRename(link) }
    }

    @objc private func menuToggle(_ sender: NSMenuItem) {
        guard let box = sender.representedObject as? RowBox, box.index < box.section.rows.count else { return }
        toggleRow(box.section.rows[box.index])
    }

    /// 이름 바꾸기…: 그룹 머리 줄이면 tag가 그 그룹 번호, 즐겨찾기 줄이면 -1이고 경로가 들어 있다
    @objc private func menuRenameRow(_ sender: NSMenuItem) {
        if sender.tag >= 0 { beginGroupRename(sender.tag) } else if let path = sender.representedObject as? String { beginFavoriteRename(path: path) }
    }

    @objc private func menuRenamePin(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String { beginPinRename(path: path) }
    }
    @objc private func menuPinToFavorites(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String { onPinEdit?(.toFavorites(path)) }
    }

    @objc private func menuUngroup(_ sender: NSMenuItem) { onFavoriteEdit?(.removeGroup(sender.tag, keepItems: true)) }
    @objc private func menuDeleteGroup(_ sender: NSMenuItem) { onFavoriteEdit?(.removeGroup(sender.tag, keepItems: false)) }

    /// 그룹으로 옮기기: 그 그룹(없음이면 그룹 없는 자리)의 끝으로
    @objc private func menuMoveToGroup(_ sender: NSMenuItem) {
        guard let path = sender.representedObject as? String else { return }
        onFavoriteEdit?(.move(path, group: sender.tag >= 0 ? sender.tag : nil, index: Int.max))
    }

    // ── 즐겨찾기 줄과 그룹의 이름 고치기 (그 줄의 이름 자리에서 바로) ──

    private var rowField: NSTextField?
    private var rowCommit: ((String) -> Void)?

    /// 그 경로의 즐겨찾기 줄 이름을 고친다
    func beginFavoriteRename(path: String) {
        endRowRename(commit: true)
        endWorkspaceRename(commit: true)
        guard let r = favoriteRow(where: { $0.groupHead == nil && $0.path == path }) else { return }
        beginRowRename(row: r) { [weak self] text in self?.onFavoriteEdit?(.name(path, text)) }
    }

    /// 그 경로의 고정한 줄 이름을 고친다
    func beginPinRename(path: String) {
        endRowRename(commit: true)
        endWorkspaceRename(commit: true)
        guard let r = favoriteRow(in: "pinned", where: { $0.path == path }) else { return }
        beginRowRename(row: r) { [weak self] text in self?.onPinEdit?(.name(path, text)) }
    }

    /// 그룹 g의 이름을 고친다
    func beginGroupRename(_ g: Int) {
        endRowRename(commit: true)
        endWorkspaceRename(commit: true)
        guard let r = favoriteRow(where: { $0.groupHead == g }) else { return }
        beginRowRename(row: r) { [weak self] text in self?.onFavoriteEdit?(.nameGroup(g, text)) }
    }

    /// 그 Link의 이름을 고친다 (Link 폴더의 이름은 그대로다)
    func beginLinkRename(_ link: FolderLink) {
        endRowRename(commit: true)
        endWorkspaceRename(commit: true)
        guard let r = favoriteRow(in: "links", where: { $0.link?.id == link.id }) else { return }
        beginRowRename(row: r) { [weak self] text in self?.onLink?(link, .name(text)) }
    }

    /// 즐겨찾기 구역(key를 주면 그 구역)에서 그 조건에 맞는 줄의 번호 (목록의 줄 번호)
    private func favoriteRow(in key: String = "favs", where match: (Row) -> Bool) -> Int? {
        (0..<outline.numberOfRows).first { r in
            guard let box = outline.item(atRow: r) as? RowBox, box.section.key == key else { return false }
            return match(box.section.rows[box.index])
        }
    }

    private func renameField(_ name: String, font: NSFont) -> NSTextField {
        let f = NSTextField(string: name)
        f.font = font
        f.isBordered = false
        f.drawsBackground = true
        f.backgroundColor = .textBackgroundColor
        f.focusRingType = .exterior
        f.usesSingleLineMode = true
        f.lineBreakMode = .byTruncatingTail
        f.delegate = self
        return f
    }

    /// r번째 줄의 이름 자리에 입력 칸을 띄운다. Return이나 다른 곳을 누르면 (이름이 바뀌었을 때만) commit을 부르고, Esc면 그만둔다
    private func beginRowRename(row r: Int, commit: @escaping (String) -> Void) {
        guard let box = outline.item(atRow: r) as? RowBox else { return }
        let row = box.section.rows[box.index]
        outline.scrollRowToVisible(r)
        let f = renameField(row.title, font: TypeStyle.body.font)
        f.setAccessibilityLabel(box.section.key == "pinned" ? "고정한 곳 이름" : row.link != nil ? "링크 이름" : row.groupHead == nil ? "즐겨찾기 이름" : "그룹 이름")
        let line = outline.rect(ofRow: r)
        let x = SidebarRowView.labelX(row)
        f.frame = NSRect(x: x - 2, y: line.midY - 11, width: max(40, line.width - x - Tok.spM + 2), height: 22)
        outline.addSubview(f)
        rowField = f
        let before = row.title
        rowCommit = { text in if text != before { commit(text) } }
        view.window?.makeFirstResponder(f)
        f.currentEditor()?.selectAll(nil)
    }

    /// 줄 이름 고치기를 끝낸다 (commit이면 적힌 이름을 넘긴다)
    func endRowRename(commit: Bool) {
        guard let f = rowField else { return }
        let (text, done) = (f.stringValue, rowCommit)
        rowField = nil
        rowCommit = nil
        f.delegate = nil
        let hadFocus = f.currentEditor() != nil
        f.removeFromSuperview()
        if hadFocus { view.window?.makeFirstResponder(outline) }
        if commit { done?(text) }
        if linksDirty {
            linksDirty = false
            reloadLinks()
        }
        if treeDirty {
            treeDirty = false
            treeChanged()
        }
    }

    var isRenamingRow: Bool { rowField != nil }

    /// 확인용: 줄 이름 칸에 글을 넣고 Return을 누른 것처럼 / Esc를 누른 것처럼
    func debugCommitRowRename(_ text: String) {
        rowField?.stringValue = text
        endRowRename(commit: true)
    }
    func debugCancelRowRename() { endRowRename(commit: false) }
    /// 확인용: 그 이름의 줄(그룹 머리 줄도)이나 즐겨찾기 구역 이름(nil)의 우클릭 메뉴
    func debugMenu(title: String?) -> NSMenu? {
        for r in 0..<outline.numberOfRows {
            let item = outline.item(atRow: r)
            if let title {
                if let t = debugFind({ $0.title == title }) { return contextMenu(row: t) }
            } else if favoritesSection(item) != nil {
                return contextMenu(row: r)
            }
        }
        return nil
    }
    /// 확인용: 메뉴에서 그 이름의 항목을 고른 것처럼 (하위 메뉴의 것은 "그룹으로 옮기기/업무" 꼴). 골랐으면 true
    func debugPick(_ path: String, in menu: NSMenu?) -> Bool {
        var m = menu
        var item: NSMenuItem?
        for part in path.split(separator: "/") {
            item = m?.items.first { $0.title == part }
            m = item?.submenu
        }
        guard let item, let action = item.action else { return false }
        return NSApp.sendAction(action, to: item.target, from: item)
    }
    /// 확인용: 즐겨찾기 구역의 줄들 ("#이름"은 그룹 머리 줄, 접혔으면 끝에 "-", 그룹 안의 줄은 앞에 "·")
    var debugFavorites: [String] {
        (sections.first { $0.key == "favs" }?.rows ?? []).map { r in
            r.groupHead != nil ? "#\(r.title)\(r.collapsed ? "-" : "")" : (r.inGroup != nil ? "·" : "") + r.title
        }
    }
    /// 확인용: 그 이름의 줄을 누른 것처럼 (그룹 머리 줄이면 접고 펼친다)
    func debugClick(title: String, command: Bool = false) {
        if let r = debugFind({ $0.title == title }) { openRow(r, flip: command) }
    }
    /// 확인용: 그 경로의 줄을 누른 것처럼 (command: ⌘를 누른 채)
    func debugClick(path: String, command: Bool = false) {
        if let r = debugRow(path: path) { openRow(r, flip: command) }
    }

    @objc private func menuOpen(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String { onOpen?(path) }
    }

    @objc private func menuRemoveFavorite(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String { onRemoveFavorite?(path) }
    }

    @objc private func menuUnpin(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String { onUnpin?(path) }
    }

    @objc private func menuOpenInTab(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String { onOpenInTab?(path) }
    }

    /// 디스크를 꺼낸다. 쓰는 중이라 꺼내지 못하면 맥이 준 까닭을 알린다
    @objc private func menuEject(_ sender: NSMenuItem) {
        guard let path = sender.representedObject as? String else { return }
        do {
            try NSWorkspace.shared.unmountAndEjectDevice(at: URL(fileURLWithPath: path))
            reloadPlaces()
        } catch {
            onNote?("꺼내지 못했어요: \(error.localizedDescription)")
        }
    }

    /// 이 Mac의 구역만 다시 읽는다 (펼치거나 접을 때, 디스크를 꺼낸 뒤)
    private func reloadPlaces() {
        guard let i = sections.firstIndex(where: { $0.key == "places" }) else { return }
        rebuildKeepingRow { sections[i] = Section(key: "places", title: "즐겨찾기", rows: places()) }
    }

    // ── 끌어 놓기: 폴더 줄 위에 놓으면 그 폴더로 ──

    /// 그 줄에 놓을 수 있으면 그 폴더. 구역 이름, 안내 글, 파일 줄, 압축 파일에는 놓지 못한다
    private func dropFolder(_ item: Any?) -> String? {
        guard let box = item as? RowBox else { return nil }
        let row = box.section.rows[box.index]
        var isDir: ObjCBool = false
        guard !row.isPlaceholder, !row.path.isEmpty, Archive.of(row.path) == nil,
              FileManager.default.fileExists(atPath: row.path, isDirectory: &isDir), isDir.boolValue else { return nil }
        return row.path
    }

    /// 즐겨찾기 구역 자체에 놓는가 (구역 이름 위나 그 구역의 줄 사이): 그러면 즐겨찾기에 넣는다. 줄 위에 놓는 것은 그 폴더로 옮기기·복사다
    private func favoritesSection(_ item: Any?) -> Section? {
        (item as? Section).flatMap { $0.key == "favs" ? $0 : nil }
    }

    // ── 끌어 놓기: 즐겨찾기 줄과 그룹의 순서 바꾸기 ──

    static let favoriteDragType = NSPasteboard.PasteboardType("io.github.noddish.sakadu.favorite-row")

    /// 끌고 있는 즐겨찾기 줄: 항목(경로)이거나 그룹(번호)
    enum FavoriteDrag: Equatable {
        case item(String)
        case group(Int)
        /// 고정한 곳의 줄 (그 구역 안에서만 순서를 바꾼다)
        case pin(String)

        var text: String {
            switch self {
            case .item(let path): "i:" + path
            case .group(let g): "g:\(g)"
            case .pin(let path): "p:" + path
            }
        }

        init?(text: String?) {
            guard let text, text.count > 2 else { return nil }
            let rest = String(text.dropFirst(2))
            if text.hasPrefix("i:") { self = .item(rest) } else if text.hasPrefix("p:") { self = .pin(rest) } else if text.hasPrefix("g:"), let g = Int(rest) { self = .group(g) } else { return nil }
        }
    }

    /// 놓을 곳: 보이는 줄들 사이의 틈이거나, 그룹 머리 줄 위(그 그룹의 끝으로)
    enum FavoriteTarget: Equatable {
        case gap(Int)
        case into(Int)
    }

    /// 즐겨찾기 줄만 끌 수 있다 (그룹 머리 줄도. 다른 구역의 줄과 안내 글은 끌지 못한다)
    func outlineView(_ outlineView: NSOutlineView, pasteboardWriterForItem item: Any) -> NSPasteboardWriting? {
        guard let drag = favoriteDrag(of: item) else { return nil }
        let board = NSPasteboardItem()
        board.setString(drag.text, forType: Self.favoriteDragType)
        return board
    }

    private func favoriteDrag(of item: Any?) -> FavoriteDrag? {
        guard let box = item as? RowBox else { return nil }
        if box.section.key == "pinned" { return .pin(box.section.rows[box.index].path) }
        guard box.section.key == "favs" else { return nil }
        let row = box.section.rows[box.index]
        if let g = row.groupHead { return .group(g) }
        return row.isPlaceholder || row.path.isEmpty ? nil : .item(row.path)
    }

    /// 사이드바 안에서 끌고 있는 즐겨찾기 줄 (다른 곳에서 끌고 온 것이면 nil)
    private func favoriteDrag(_ info: NSDraggingInfo) -> FavoriteDrag? {
        guard (info.draggingSource as? NSOutlineView) === outline else { return nil }
        return FavoriteDrag(text: info.draggingPasteboard.string(forType: Self.favoriteDragType))
    }

    /// 그 자리에 놓으면 어디로 가는지. 즐겨찾기 구역 밖이면 nil.
    /// 구역 이름 위는 맨 끝, 줄 사이는 그 틈, 줄 위는 그 줄 위의 틈. 항목을 그룹 머리 줄 위에 놓으면 그 그룹의 끝
    private func favoriteTarget(_ drag: FavoriteDrag, item: Any?, index: Int) -> FavoriteTarget? {
        // 고정한 줄은 고정한 곳 구역 안의 틈으로만 간다 (구역 이름 위는 맨 끝, 줄 위는 그 줄 위의 틈)
        if case .pin = drag {
            if let s = item as? Section, s.key == "pinned" { return .gap(index < 0 ? s.rows.count : index) }
            guard let box = item as? RowBox, box.section.key == "pinned", index == NSOutlineViewDropOnItemIndex else { return nil }
            return .gap(box.index)
        }
        if let favs = favoritesSection(item) { return .gap(index < 0 ? favs.rows.count : index) }
        guard let box = item as? RowBox, box.section.key == "favs", index == NSOutlineViewDropOnItemIndex else { return nil }
        if case .item = drag, let g = box.section.rows[box.index].groupHead { return .into(g) }
        return .gap(box.index)
    }

    private func dropFavorite(_ drag: FavoriteDrag, on target: FavoriteTarget) {
        switch (drag, target) {
        case (.item(let path), .gap(let gap)): onFavoriteEdit?(.drop(path, gap: gap))
        case (.item(let path), .into(let g)): onFavoriteEdit?(.move(path, group: g, index: Int.max))
        case (.group(let g), .gap(let gap)): onFavoriteEdit?(.dropGroup(g, gap: gap))
        case (.group, .into): break
        case (.pin(let path), .gap(let gap)): onPinEdit?(.drop(path, gap: gap))
        case (.pin, .into): break
        }
    }

    /// 확인용: 그 이름의 즐겨찾기 줄(그룹 머리 줄도)을 끌어 gap번째 틈에 놓은 것처럼 / 다른 줄 위에 놓은 것처럼. 놓을 수 있었으면 true
    func debugDragFavorite(_ title: String, toGap gap: Int) -> Bool {
        guard let favs = sections.first(where: { $0.key == "favs" }), let drag = debugDrag(title), let target = favoriteTarget(drag, item: favs, index: gap) else { return false }
        dropFavorite(drag, on: target)
        return true
    }
    func debugDragFavorite(_ title: String, onto other: String) -> Bool {
        guard let drag = debugDrag(title), let r = favoriteRow(where: { $0.title == other }),
              let target = favoriteTarget(drag, item: outline.item(atRow: r), index: NSOutlineViewDropOnItemIndex) else { return false }
        dropFavorite(drag, on: target)
        return true
    }
    /// 확인용: 그 경로의 고정한 줄을 끌어 고정한 곳 구역의 gap번째 틈에 / 즐겨찾기 구역에 놓은 것처럼. 놓을 수 있었으면 true
    func debugDragPin(path: String, toGap gap: Int, section key: String = "pinned") -> Bool {
        guard let s = sections.first(where: { $0.key == key }), let r = favoriteRow(in: "pinned", where: { $0.path == path }),
              let drag = favoriteDrag(of: outline.item(atRow: r)), let target = favoriteTarget(drag, item: s, index: gap) else { return false }
        dropFavorite(drag, on: target)
        return true
    }
    private func debugDrag(_ title: String) -> FavoriteDrag? {
        favoriteRow(where: { $0.title == title }).flatMap { favoriteDrag(of: outline.item(atRow: $0)) }
    }
    /// 확인용: 그 이름의 줄을 끌 수 있는지 (끌 때 맥이 묻는 규칙 그대로), 끌 때 적는 글을 다시 읽으면 같은지
    func debugCanDrag(title: String) -> Bool {
        guard let r = debugFind({ $0.title == title }), let item = outline.item(atRow: r), let drag = favoriteDrag(of: item),
              let board = outlineView(outline, pasteboardWriterForItem: item) as? NSPasteboardItem else { return false }
        return FavoriteDrag(text: board.string(forType: Self.favoriteDragType)) == drag
    }

    func outlineView(_ outlineView: NSOutlineView, validateDrop info: NSDraggingInfo, proposedItem item: Any?, proposedChildIndex index: Int) -> NSDragOperation {
        // 즐겨찾기 줄을 끌어 순서를 바꾼다: 줄 위에 놓으면 그 줄 위의 틈으로 보인다 (그룹 머리 줄 위의 항목은 그 그룹으로)
        if let drag = favoriteDrag(info) {
            var key = "favs"
            if case .pin = drag { key = "pinned" }
            guard let target = favoriteTarget(drag, item: item, index: index), let favs = sections.first(where: { $0.key == key }) else { return [] }
            if case .gap(let gap) = target { outlineView.setDropItem(favs, dropChildIndex: gap) }
            return .move
        }
        // Pinned 묶음(줄 사이, 안내 줄)에 놓으면 이 공간에 고정한다 (Windows와 같다. 폴더 줄 위는 그 폴더로 옮기기·복사)
        if let pinned = pinnedArea(item, index: index) {
            guard canPin?(FileDrag.paths(info)) == true else { return [] }
            outlineView.setDropItem(pinned, dropChildIndex: NSOutlineViewDropOnItemIndex)
            return .link
        }
        if let favs = favoritesSection(item) {
            guard canAddFavorites?(FileDrag.paths(info)) == true else { return [] }
            // 순서는 아직 정하지 못한다 (끝에 넣는다): 줄 사이 대신 구역 전체를 놓을 곳으로 보인다
            outlineView.setDropItem(favs, dropChildIndex: NSOutlineViewDropOnItemIndex)
            return .link
        }
        // 다른 구역의 줄 사이(끼워 넣기)는 받지 않는다
        guard index == NSOutlineViewDropOnItemIndex, let dest = dropFolder(item) else { return [] }
        return dropOperation?(FileDrag.paths(info), FileDrag.copyOnly(info), dest) ?? []
    }

    func outlineView(_ outlineView: NSOutlineView, acceptDrop info: NSDraggingInfo, item: Any?, childIndex index: Int) -> Bool {
        if let drag = favoriteDrag(info) {
            guard let target = favoriteTarget(drag, item: item, index: index) else { return false }
            dropFavorite(drag, on: target)
            return true
        }
        if pinnedArea(item, index: index) != nil { return addPins?(FileDrag.paths(info)) ?? false }
        if favoritesSection(item) != nil { return addFavorites?(FileDrag.paths(info)) ?? false }
        guard index == NSOutlineViewDropOnItemIndex else { return false }
        return drop(FileDrag.paths(info), copyOnly: FileDrag.copyOnly(info), on: item)
    }

    /// 폴더 줄에 놓았다: 그 폴더로. Link 줄이면 Link 폴더가 그대로인지 확인한 뒤에 넣는다
    private func drop(_ paths: [String], copyOnly: Bool, on item: Any?) -> Bool {
        guard let dest = dropFolder(item) else { return false }
        if let box = item as? RowBox, let link = box.section.rows[box.index].link { return performLinkDrop?(paths, copyOnly, link) ?? false }
        return performDrop?(paths, copyOnly, dest) ?? false
    }

    /// 끌어 온 파일을 놓으면 이 공간에 고정하는 자리면 Pinned 구역: 구역 자체(줄 사이), 안내 줄 위
    private func pinnedArea(_ item: Any?, index: Int) -> Section? {
        if let s = item as? Section { return s.key == "pinned" ? s : nil }
        guard let box = item as? RowBox, box.section.key == "pinned", box.section.rows[box.index].isPlaceholder else { return nil }
        return box.section
    }

    /// 확인용: Pinned 묶음 위로 끌고 온 것처럼 / 놓은 것처럼
    func debugDragOverPinned(_ paths: [String]) -> Bool { canPin?(paths) == true }
    func debugDropOnPinned(_ paths: [String]) -> Bool {
        guard let s = sections.first(where: { $0.key == "pinned" }), pinnedArea(s, index: -1) != nil else { return false }
        return addPins?(paths) ?? false
    }

    /// 확인용: 즐겨찾기 구역 위로 끌고 온 것처럼 / 놓은 것처럼
    func debugDragOverFavorites(_ paths: [String]) -> Bool { canAddFavorites?(paths) == true }
    func debugDropOnFavorites(_ paths: [String]) -> Bool { addFavorites?(paths) ?? false }

    /// 확인용: r번째 줄 위로 끌고 온 것처럼 / 놓은 것처럼 (줄 번호는 구역 이름도 센다)
    func debugDragOver(_ paths: [String], row r: Int) -> NSDragOperation {
        guard let dest = dropFolder(outline.item(atRow: r)) else { return [] }
        return dropOperation?(paths, false, dest) ?? []
    }
    func debugDrop(_ paths: [String], row r: Int) -> Bool { drop(paths, copyOnly: false, on: outline.item(atRow: r)) }
    /// 확인용: Link 구역의 줄들 (구역이 없으면 비어 있다)과, 그 이름의 Link 줄 번호
    var debugLinks: [String] { sections.first { $0.key == "links" }?.rows.map(\.title) ?? [] }
    func debugLinkRow(_ name: String) -> Int? { favoriteRow(in: "links") { $0.link != nil && $0.title == name } }
    /// 확인용: Link 줄·머리글(nil)의 우클릭 메뉴 / 누르기 / 머리글의 + 누르기
    func debugLinkMenu(_ name: String?) -> NSMenu? {
        (name.map { debugLinkRow($0) } ?? favoriteRow(in: "links") { $0.linkHead }).flatMap { contextMenu(row: $0) }
    }
    func debugClickLink(_ name: String?) {
        if let r = name.map({ debugLinkRow($0) }) ?? favoriteRow(in: "links", where: { $0.linkHead }) { openRow(r) }
    }
    func debugAddLink() { debugAddButton?.performClick(nil) }
    var debugAddButton: IconButton? {
        favoriteRow(in: "links", where: { $0.linkHead }).flatMap { (outline.view(atColumn: 0, row: $0, makeIfNecessary: true) as? SidebarRowView)?.addButton }
    }
    /// 확인용: 이 Mac 구역의 줄 (경로, 이름, 깊이, 접기 표시 0 없음·1 접힘·2 펼침, 안내 줄인지)
    var debugTree: [(path: String, title: String, depth: Int, twist: Int, note: Bool)] {
        (sections.first { $0.key == "places" }?.rows ?? []).map { ($0.path, $0.title, $0.depth, $0.twist == .open ? 2 : $0.twist == .closed ? 1 : 0, $0.isNote) }
    }
    /// 확인용: 그 경로의 줄을 키보드로 고른 것처럼
    func debugSelect(path: String) {
        if let r = debugRow(path: path) { outline.selectRowIndexes([r], byExtendingSelection: false) }
    }
    /// 확인용: 고른 줄의 경로
    var debugSelectedPath: String? {
        (outline.item(atRow: outline.selectedRow) as? RowBox).map { $0.section.rows[$0.index].path }
    }
    /// 확인용: 그 경로의 줄 번호
    func debugRow(path: String) -> Int? { debugFind { $0.path == path } }
    /// 확인용: 맞는 줄. 같은 폴더가 폴더 트리에도 있을 수 있어 트리 밖의 줄(Pinned·즐겨찾기), 뿌리 줄(이 Mac·늘 보일 곳), 트리 줄 차례로 찾는다
    func debugFind(_ match: (Row) -> Bool) -> Int? {
        func row(_ r: Int) -> Row? { (outline.item(atRow: r) as? RowBox).map { $0.section.rows[$0.index] } }
        let hits = (0..<outline.numberOfRows).filter { row($0).map(match) == true }
        return hits.first { row($0)?.tree == nil } ?? hits.first { row($0)?.tree?.isRoot == true } ?? hits.first
    }
    /// 확인용: r번째 줄을 놓을 곳으로 켜거나 끄고, 그 줄의 글자가 강조 꼴인지 돌려준다
    func debugDropLit(row r: Int, on: Bool) -> Bool {
        guard let back = outline.rowView(atRow: r, makeIfNecessary: true) as? SidebarRowBackground else { return false }
        back.isTargetForDropOperation = on
        return (back.view(atColumn: 0) as? SidebarRowView)?.dropLit == true
    }

    /// 키보드로 고른 줄을 연다 (Return)
    private func openSelected() { openRow(outline.selectedRow, flip: NSApp.currentEvent?.modifierFlags.contains(.command) == true) }

    private func openRow(_ r: Int, flip: Bool = false) {
        guard r >= 0, let box = outline.item(atRow: r) as? RowBox else { return }
        let row = box.section.rows[box.index]
        // 그룹 머리 줄: 접고 펼친다
        if let g = row.groupHead { onFavoriteEdit?(.collapse(g, !row.collapsed)); return }
        if row.linkHead { onFoldLinks?(!row.collapsed); return }
        if let link = row.link { onLink?(link, .pick(flip: flip)); return }
        guard !row.isPlaceholder, !row.path.isEmpty else { return }
        onPick?(row.path, flip)
    }

    /// 가운데 단추: 그 줄의 폴더를 새 탭에서 연다 (설정과 상관없이. 우클릭 › 새 탭에서 열기와 같다)
    private func openRowInTab(_ r: Int) {
        guard r >= 0, let box = outline.item(atRow: r) as? RowBox else { return }
        let row = box.section.rows[box.index]
        if let link = row.link { onLink?(link, .openInTab); return }
        var isDir: ObjCBool = false
        guard !row.isHead, !row.isPlaceholder, !row.path.isEmpty,
              FileManager.default.fileExists(atPath: row.path, isDirectory: &isDir), isDir.boolValue else { return }
        onOpenInTab?(row.path)
    }

    /// 확인용: 그 경로의 줄을 가운데 단추로 누른 것처럼
    func debugMiddleClick(path: String) {
        if let r = debugRow(path: path) { openRowInTab(r) }
    }

    /// 확인용: 줄을 키보드로 고르고 Return을 누른 것처럼
    func debugSelectAndOpen(path: String) -> Bool {
        if let r = debugRow(path: path), let box = outline.item(atRow: r) as? RowBox {
            guard outlineView(outline, shouldSelectItem: box) else { return false }
            outline.selectRowIndexes([r], byExtendingSelection: false)
            guard outline.selectedRow == r else { return false }
            outline.onActivate?()
            return true
        }
        return false
    }
    /// 확인용: 첫 줄(구역 이름)을 고를 수 있는지 (사용자가 고를 때 묻는 규칙 그대로)
    var debugCanSelectHeader: Bool {
        guard let item = outline.item(atRow: 0) else { return false }
        return outlineView(outline, shouldSelectItem: item)
    }

    /// 작업 공간 메뉴: 공간들, 그 아래에 만들기·이름 바꾸기·지우기 (아래 셋은 메인 창이 받는다)
    func workspaceMenu() -> NSMenu {
        let menu = NSMenu()
        let list = workspaces.isEmpty ? [WorkspaceInfo(name: "기본", color: "", pins: [])] : workspaces
        for (i, w) in list.enumerated() {
            let item = NSMenuItem(title: w.name, action: #selector(pickWorkspace(_:)), keyEquivalent: i < 9 ? "\(i + 1)" : "")
            item.keyEquivalentModifierMask = .control
            item.tag = i
            item.target = self
            item.state = i == currentWorkspace ? .on : .off
            item.image = WorkspaceSwitch.tile(color: Pal.workspace(w.color), side: 16, icon: w.icon, builtin: w.builtin)
            menu.addItem(item)
        }
        menu.addItem(.separator())
        for (title, action) in WorkspaceCommands.items { menu.addItem(NSMenuItem(title: title, action: action, keyEquivalent: "")) }
        return menu
    }

    // ── 작업 공간 이름 고치기 (이름 자리에서 바로) ──

    private var nameField: NSTextField?
    private var nameCommit: ((String) -> Void)?

    /// 작업 공간 이름 자리에 입력 칸을 띄운다. Return이나 다른 곳을 누르면 그 이름으로 commit을 부르고, Esc면 그만둔다
    func beginWorkspaceRename(commit: @escaping (String) -> Void) {
        endWorkspaceRename(commit: false)
        let f = renameField(switcher.name, font: spaceView == .carousel ? TypeStyle.strong.font : TypeStyle.title.font)
        f.setAccessibilityLabel("작업 공간 이름")
        f.frame = (spaceView == .carousel ? carousel.convert(carousel.nameRect, to: panelBox) : switcher.convert(switcher.nameRect, to: panelBox)).insetBy(dx: -2, dy: -2)
        panelBox.addSubview(f)
        nameField = f
        nameCommit = commit
        switcher.isEditing = true
        carousel.renaming = true
        view.window?.makeFirstResponder(f)
        f.currentEditor()?.selectAll(nil)
    }

    /// 이름 고치기를 끝낸다 (commit이면 적힌 이름을 넘긴다)
    func endWorkspaceRename(commit: Bool) {
        guard let f = nameField else { return }
        let (text, done) = (f.stringValue, nameCommit)
        nameField = nil
        nameCommit = nil
        f.delegate = nil
        let hadFocus = f.currentEditor() != nil
        f.removeFromSuperview()
        switcher.isEditing = false
        carousel.renaming = false
        if hadFocus { view.window?.makeFirstResponder(outline) }
        if commit { done?(text) }
    }

    var isRenamingWorkspace: Bool { nameField != nil }
    /// 줄(즐겨찾기·고정한 곳)의 이름을 고치는 중
    var isEditingRow: Bool { rowField != nil }

    /// 확인용: 이름 칸에 글을 넣고 Return을 누른 것처럼 / Esc를 누른 것처럼
    func debugCommitRename(_ text: String) {
        nameField?.stringValue = text
        endWorkspaceRename(commit: true)
    }
    func debugCancelRename() { endWorkspaceRename(commit: false) }

    @objc private func showWorkspaceMenu() {
        endWorkspaceRename(commit: true)
        guard !switcher.plain, let menu = switchMenu?() ?? Optional(workspaceMenu()) else { return }
        switcher.isOpen = true
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: switcher.bounds.height + Tok.spXS), in: switcher)
        switcher.isOpen = false
    }

    @objc private func pickWorkspace(_ sender: NSMenuItem) {
        onWorkspace?(sender.tag)
    }
}

extension SidebarViewController: NSTextFieldDelegate {
    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        let cancel = selector == #selector(NSResponder.cancelOperation(_:))
        guard cancel || selector == #selector(NSResponder.insertNewline(_:)) else { return false }
        if control === rowField { endRowRename(commit: !cancel) } else { endWorkspaceRename(commit: !cancel) }
        return true
    }

    /// 다른 곳을 눌러 입력이 끝났다: 적힌 이름으로 고친다 (Finder의 이름 바꾸기와 같다)
    func controlTextDidEndEditing(_ obj: Notification) {
        if (obj.object as? NSTextField) === nameField { endWorkspaceRename(commit: true) }
        if let f = obj.object as? NSTextField, f === rowField { endRowRename(commit: true) }
    }
}

/// 작업 공간 만들기·이름 바꾸기·지우기 메뉴 항목 (사이드바의 작업 공간 메뉴와 메뉴 막대가 같이 쓴다. 메인 창이 받는다)
enum WorkspaceCommands {
    static var items: [(String, Selector)] {
        [("새 작업 공간 만들기 (지금 화면으로)", #selector(MainWindowController.newWorkspace(_:))),
         ("이름 바꾸기…", #selector(MainWindowController.renameWorkspace(_:))),
         ("이 작업 공간 지우기…", #selector(MainWindowController.deleteWorkspace(_:)))]
    }
}

/// 개요 보기의 항목은 객체여야 한다: 줄마다 상자 하나
final class RowBox {
    let section: SidebarViewController.Section
    let index: Int
    init(section: SidebarViewController.Section, index: Int) {
        self.section = section
        self.index = index
    }
}

final class SidebarOutline: NSOutlineView {
    /// Return·Enter·Space: 고른 줄 열기
    var onActivate: (() -> Void)?

    // ── 줄 바탕: 지금 위치는 떠 있는 카드, 마우스를 올린 줄은 옅은 면 (Windows ui::side_row_bg) ──

    /// 그 줄이 지금 위치인가, 올리면 옅은 면을 보이는가
    var rowLook: ((Int) -> (current: Bool, hoverable: Bool))?
    /// 마우스가 올라간 줄 (-1은 없음)
    private(set) var hoverRow = -1 {
        didSet {
            guard hoverRow != oldValue else { return }
            for r in [oldValue, hoverRow] where r >= 0 && r < numberOfRows { setNeedsDisplay(rect(ofRow: r).insetBy(dx: 0, dy: -Tok.spXS)) }
        }
    }

    override func drawBackground(inClipRect clipRect: NSRect) {
        super.drawBackground(inClipRect: clipRect)
        let range = rows(in: clipRect.insetBy(dx: 0, dy: -Tok.spS))
        guard range.length > 0 else { return }
        for r in range.location..<(range.location + range.length) {
            guard let look = rowLook?(r) else { continue }
            let rr = rect(ofRow: r).insetBy(dx: Tok.spS, dy: 0)
            if look.current {
                Self.drawRaised(rr, radius: Tok.rRow, appearance: effectiveAppearance)
            } else if look.hoverable && r == hoverRow {
                Self.hoverFill(effectiveAppearance).setFill()
                NSBezierPath(roundedRect: rr, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
            }
        }
    }

    /// 마우스를 올린 줄의 바탕: 창 바탕에서도 보이도록 반투명으로 겹친다 (Windows ui::hover_fill)
    static func hoverFill(_ ap: NSAppearance) -> NSColor {
        if ap.isHighContrast { return Pal.hover }
        return ap.isDark ? NSColor(white: 1, alpha: 0.06) : Pal.text.resolved(in: ap).withAlphaComponent(0.06)
    }

    /// 떠 있는 카드 (Windows ui::seg_on): 밝게는 옅은 그림자 위 흰 면, 어둡게는 한 단 밝은 면과 위 가장자리의 빛, 대비 높이기는 테두리
    static func drawRaised(_ r: NSRect, radius: CGFloat, appearance ap: NSAppearance) {
        let shape = NSBezierPath(roundedRect: r, xRadius: radius, yRadius: radius)
        if ap.isHighContrast {
            Pal.pane.setFill()
            shape.fill()
            Pal.sep.setStroke()
            NSBezierPath(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), xRadius: radius, yRadius: radius).stroke()
        } else if ap.isDark {
            (Pal.control.resolved(in: ap).blended(withFraction: 0.12, of: Pal.text.resolved(in: ap)) ?? Pal.control).setFill()
            shape.fill()
            NSColor(white: 1, alpha: 0.10).setFill()
            NSRect(x: r.minX + radius, y: r.minY + 0.5, width: r.width - radius * 2, height: 1).fill(using: .sourceOver)
        } else {
            PanesController.softShadow(r, depth: 3, strength: 0.12, dark: false, radius: radius)
            Pal.pane.setFill()
            shape.fill()
        }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.filter { $0.owner === self && $0.userInfo?["hover"] != nil }.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self, userInfo: ["hover": true]))
    }

    override func mouseMoved(with event: NSEvent) {
        super.mouseMoved(with: event)
        let r = row(at: convert(event.locationInWindow, from: nil))
        hoverRow = rowLook?(r).hoverable == true ? r : -1
    }

    override func mouseExited(with event: NSEvent) {
        super.mouseExited(with: event)
        hoverRow = -1
    }

    override func reloadData() {
        hoverRow = -1
        super.reloadData()
    }

    /// 확인용: 그 줄에 마우스를 올린 것처럼
    func debugHover(_ r: Int) { hoverRow = rowLook?(r).hoverable == true ? r : -1 }

    override func frameOfOutlineCell(atRow row: Int) -> NSRect { .zero }  // 펼침 삼각형을 그리지 않는다

    /// 우클릭 메뉴: 누른 줄을 알려 주고 메뉴를 받는다
    var onMenu: ((Int) -> NSMenu?)?

    override func menu(for event: NSEvent) -> NSMenu? {
        onMenu?(row(at: convert(event.locationInWindow, from: nil)))
    }

    /// 가운데 단추로 누른 줄
    var onMiddle: ((Int) -> Void)?

    override func otherMouseDown(with event: NSEvent) {
        let r = row(at: convert(event.locationInWindow, from: nil))
        guard event.buttonNumber == 2, r >= 0 else { return super.otherMouseDown(with: event) }
        onMiddle?(r)
    }

    /// 고른 줄에서 누른 키: 치우기(⌘⌫), 이름 바꾸기(F2). 한 일이 있으면 true
    enum RowKey { case remove, rename }
    var onRowKey: ((RowKey) -> Bool)?
    /// → (true) ←: 트리 줄을 펼치고 접는다. 한 일이 있으면 true
    var onTreeKey: ((Bool) -> Bool)?

    /// ⌘⌫는 메뉴 막대(휴지통으로 이동)보다 먼저 받는다: 키보드가 사이드바에 있을 때 칸의 파일이 휴지통으로 가지 않게.
    /// 치울 수 없는 줄이면 소리만 낸다
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let mods = event.modifierFlags.intersection([.command, .option, .control, .shift])
        guard event.type == .keyDown, mods == .command, event.keyCode == 51, window?.firstResponder === self else { return super.performKeyEquivalent(with: event) }
        if onRowKey?(.remove) != true { NSSound.beep() }
        return true
    }

    override func keyDown(with event: NSEvent) {
        let mods = event.modifierFlags.intersection([.command, .option, .control, .shift])
        if mods.isEmpty, event.keyCode == 120, selectedRow >= 0 {  // F2
            if onRowKey?(.rename) != true { NSSound.beep() }
            return
        }
        // → ←: 트리 줄을 펼치고 접는다 (트리 줄이 아니면 맥 목록의 기본 동작)
        if mods.isEmpty || mods == .function, event.specialKey == .rightArrow || event.specialKey == .leftArrow, selectedRow >= 0,
           onTreeKey?(event.specialKey == .rightArrow) == true {
            return
        }
        // ⌘Return은 마우스의 ⌘+클릭처럼 설정과 반대로 연다 (여는 쪽이 ⌘를 본다)
        if mods.isEmpty || (mods == .command && event.charactersIgnoringModifiers != " "), selectedRow >= 0,
           event.specialKey == .carriageReturn || event.specialKey == .enter || event.charactersIgnoringModifiers == " " {
            onActivate?()
            return
        }
        super.keyDown(with: event)
    }

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { enumerateAvailableRowViews { v, _ in v.needsDisplay = true } }
        return ok
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok { enumerateAvailableRowViews { v, _ in v.needsDisplay = true } }
        return ok
    }
}

extension SidebarViewController: NSOutlineViewDataSource, NSOutlineViewDelegate {
    func outlineView(_ outlineView: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
        if item == nil { return sections.count }
        if let s = item as? Section { return s.rows.count }
        return 0
    }

    func outlineView(_ outlineView: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
        if item == nil { return sections[index] }
        let s = item as! Section
        return boxes[ObjectIdentifier(s)]![index]
    }

    func outlineView(_ outlineView: NSOutlineView, isItemExpandable item: Any) -> Bool { item is Section }

    func outlineView(_ outlineView: NSOutlineView, isGroupItem item: Any) -> Bool { item is Section }

    /// 글자를 치면 그 이름으로 시작하는 줄로 간다 (맥 목록의 기본 동작에 이름만 알려 준다). 구역 이름과 안내 글은 뺀다
    func outlineView(_ outlineView: NSOutlineView, typeSelectStringFor tableColumn: NSTableColumn?, item: Any) -> String? {
        guard let box = item as? RowBox else { return nil }
        let row = box.section.rows[box.index]
        return row.isPlaceholder || row.isNote ? nil : row.title
    }

    /// 확인용: 그 구역의 그 경로 줄을 글자로 찾을 때 쓰는 이름
    func debugTypeName(path: String, section: String) -> String? {
        guard let r = favoriteRow(in: section, where: { $0.path == path }), let item = outline.item(atRow: r) else { return nil }
        return outlineView(outline, typeSelectStringFor: nil, item: item)
    }

    /// 열 수 있는 줄은 고를 수 있다 (키보드·VoiceOver로 옮겨 다니고 Return으로 연다). 구역 이름과 안내 글은 고르지 않는다
    func outlineView(_ outlineView: NSOutlineView, shouldSelectItem item: Any) -> Bool {
        guard let box = item as? RowBox else { return false }
        let row = box.section.rows[box.index]
        return row.isHead || (!row.isPlaceholder && !row.path.isEmpty)
    }

    /// 구역 머리는 보이지 않고, 아래 묶음의 첫 머리만 구분선이다 (그 위로 바닥 붙이기만큼 띄운다)
    func outlineView(_ outlineView: NSOutlineView, heightOfRowByItem item: Any) -> CGFloat {
        if let s = item as? Section { return s === lowerFirst ? Tok.sideDividerH + lowerExtra : Self.headerH }
        if let box = item as? RowBox, box.section.rows[box.index].isPlaceholder { return Tok.sideHintH }
        return Tok.sideRow
    }

    func outlineView(_ outlineView: NSOutlineView, viewFor tableColumn: NSTableColumn?, item: Any) -> NSView? {
        if let s = item as? Section {
            let v = SectionHeaderView()
            // 열 너비를 따라간다 (손으로 만든 뷰는 따라가지 않는다: 사이드바 안에 레일을 두면 처음 만든 뒤에 사이드바가 넓어진다)
            v.autoresizingMask = [.width]
            v.lineY = s === lowerFirst ? lowerExtra + Tok.spS : nil
            return v
        }
        guard let box = item as? RowBox else { return nil }
        let row = box.section.rows[box.index]
        let v = SidebarRowView()
        v.autoresizingMask = [.width]
        v.configure(row)
        if row.linkHead { v.showAddButton(target: self, action: #selector(menuNewLink(_:))) }
        // 디스크 줄은 막대만으로는 값을 알 수 없다: 경로와 남은 자리를 이름표와 VoiceOver로 알린다
        v.toolTip = row.isPlaceholder || row.path.isEmpty ? nil : [row.path, row.detail].compactMap { $0 }.joined(separator: "\n")
        v.setAccessibilityElement(true)
        v.setAccessibilityRole(.staticText)
        if row.isPlaceholder {
            v.setAccessibilityLabel([row.title, row.detail].compactMap { $0 }.joined(separator: ". "))
        } else if row.groupHead != nil {
            // 그룹 머리 줄·이 Mac: 꺾쇠만으로는 접혔는지 들리지 않는다
            v.setAccessibilityLabel("\(row.title) 그룹, \(row.collapsed ? "접힘" : "펼침")")
        } else if row.linkHead {
            v.setAccessibilityLabel("링크 구역, \(row.collapsed ? "접힘" : "펼침")")
        } else if row.twist != .none {
            v.setAccessibilityLabel("\(row.title), \(row.twist == .open ? "펼침" : "접힘")")
        } else {
            v.setAccessibilityLabel([row.title, row.detail].compactMap { $0 }.joined(separator: ", "))
        }
        return v
    }

    func outlineView(_ outlineView: NSOutlineView, rowViewForItem item: Any) -> NSTableRowView? { SidebarRowBackground() }

    /// 줄의 바탕 상태: 지금 위치(떠 있는 카드)인가, 마우스를 올리면 옅은 면을 보이는가 (열 수 있는 줄과 그룹 머리 줄)
    func rowLook(_ r: Int) -> (current: Bool, hoverable: Bool) {
        guard r >= 0, let box = outline.item(atRow: r) as? RowBox else { return (false, false) }
        let row = box.section.rows[box.index]
        if row.isPlaceholder { return (false, false) }
        // 지금 칸의 폴더와 같은 경로의 줄 (파일 줄은 폴더 경로와 같을 수 없다)
        return (!row.path.isEmpty && row.path == currentPath, row.isHead || !row.path.isEmpty)
    }
}

/// 구역 머리: 보이지 않는다. 아래 묶음의 첫 머리만 두 묶음을 가르는 가는 선이다 (이름은 적지 않는다. Windows와 같다)
final class SectionHeaderView: NSView {
    /// 구분선의 y (위에서. nil이면 선이 없다): 바닥 붙이기로 더 띄운 높이 + 간격 8.
    /// 머리 줄 높이가 바뀌어도 뷰의 높이는 그대로일 수 있어 아래 끝에서 재지 않는다
    var lineY: CGFloat? { didSet { needsDisplay = true } }
    override var isFlipped: Bool { true }
    override func draw(_ dirtyRect: NSRect) {
        guard let y = lineY else { return }
        // 줄 자리(양옆 8) 안에서 아이콘 자리부터
        Pal.sep.setFill()
        // 반투명 색이라 덮어쓰지 않고 겹쳐 칠한다 (NSRect.fill은 덮어쓴다)
        NSRect(x: Tok.spS + Tok.sideRowPad, y: y, width: bounds.width - Tok.spS * 2 - Tok.sideRowPad - Tok.spHair, height: 1).fill(using: .sourceOver)
    }
}

/// 사이드바 줄 (Windows의 사이드바 줄과 같은 자리): 줄 자리는 양옆 8 안, 그 안에서 아이콘 8, 이름 32.
/// 그룹 안의 줄은 이름을 INDENT만큼, 트리 줄은 깊이마다 INDENT만큼 들여 쓴다. 펼칠 수 있는 뿌리 줄은 오른쪽 끝에 접기 표시
final class SidebarRowView: NSView {
    private var row: SidebarViewController.Row?
    private var iconImage: NSImage?
    /// 놓을 곳으로 강조한 줄: 선택 색 바탕 위라 글자와 아이콘을 밝게
    var dropLit = false { didSet { if dropLit != oldValue { needsDisplay = true } } }

    override var isFlipped: Bool { true }

    /// 트리 줄에서 이름에 남길 너비 (들여쓰기를 멈추는 기준. Windows의 TREE_NAME_MIN)
    static let treeNameMin: CGFloat = 96

    /// 그 줄의 아이콘이 시작하는 자리 (뷰 왼쪽에서)
    static func iconX(_ row: SidebarViewController.Row, width: CGFloat) -> CGFloat {
        if row.inGroup != nil { return labelX(row, width: width) - Tok.spS - Tok.icon }
        guard row.depth > 0 else { return Tok.spS + Tok.sideRowPad }
        let rowW = width - Tok.spS * 2
        let most = max(Tok.indent, rowW - Tok.sideRowPad - Tok.icon - Tok.spS - treeNameMin)
        return Tok.spS + Tok.sideRowPad + min(CGFloat(row.depth) * Tok.indent, most)
    }

    /// 그 줄의 이름이 시작하는 자리 (이름을 고칠 때 입력 칸이 여기에 뜬다)
    static func labelX(_ row: SidebarViewController.Row, width: CGFloat = 0) -> CGFloat {
        if row.depth > 0 { return iconX(row, width: width) + Tok.icon + Tok.spS }
        return Tok.spS + Tok.sideLabelL + (row.inGroup != nil ? Tok.indent : 0)
    }

    /// 접기 표시 자리: 뿌리 줄(이 Mac·늘 보일 곳)은 줄 오른쪽 끝 (아이콘 줄을 Pinned·즐겨찾기와 맞추려고 앞에 두지 않는다),
    /// 트리 줄은 아이콘 바로 앞의 들여쓰기 한 칸 (Windows와 같다)
    static func twistRect(for row: SidebarViewController.Row, width: CGFloat, in r: NSRect) -> NSRect {
        if row.depth > 0 { return NSRect(x: iconX(row, width: width) - Tok.indent, y: r.minY, width: Tok.indent, height: r.height) }
        return NSRect(x: width - Tok.spS * 2 - Tok.icon, y: r.minY, width: Tok.icon, height: r.height)
    }

    /// Link 머리글 오른쪽 끝의 '새 Link 만들기' 단추
    private(set) var addButton: IconButton?

    func showAddButton(target: AnyObject, action: Selector) {
        let b = IconButton(icon: "add", tip: "새 링크", size: NSSize(width: Tok.mini, height: Tok.mini), radius: Tok.rRow)
        b.target = target
        b.action = action
        addSubview(b)
        // 접기 단추·접기 표시와 같은 세로줄: 줄 자리 오른쪽 끝에서 아이콘 판의 가운데를 맞춘다
        NSLayoutConstraint.activate([
            b.centerXAnchor.constraint(equalTo: trailingAnchor, constant: -(Tok.spS * 2 + Tok.icon / 2)),
            b.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        addButton = b
    }

    func configure(_ row: SidebarViewController.Row) {
        self.row = row
        iconImage = row.isPlaceholder ? nil : row.art.image
        needsDisplay = true
    }

    /// 너비가 바뀌면 다시 그린다: 글자를 줄 너비에서 자르므로
    override func setFrameSize(_ newSize: NSSize) {
        let wider = newSize.width != frame.width
        super.setFrameSize(newSize)
        if wider { needsDisplay = true }
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let row else { return }
        let w = bounds.width
        let right = w - Tok.spS * 2  // 줄 자리 오른쪽 끝에서 간격 8
        if row.isPlaceholder {
            // 안내 두 줄: 작은 글, faint
            let x = Tok.spS + Tok.sideRowPad
            let attrs = TypeStyle.small.attrs(Pal.faint)
            (row.title as NSString).draw(with: NSRect(x: x, y: Tok.spXS, width: right - x, height: TypeStyle.small.line), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: attrs)
            ((row.detail ?? "") as NSString).draw(with: NSRect(x: x, y: Tok.spXS + TypeStyle.small.line, width: right - x, height: TypeStyle.small.line), options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: attrs)
            return
        }
        // 트리의 안내 줄: 아이콘 자리부터 여린 작은 글 (Windows와 같다)
        if row.isNote {
            let x = Self.iconX(row, width: w)
            let style = TypeStyle.small
            (row.title as NSString).draw(with: NSRect(x: x, y: ((bounds.height - style.line) / 2).rounded(), width: max(0, right - x), height: style.line),
                                         options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: style.attrs(Pal.faint))
            return
        }
        let text = dropLit ? Pal.selText : Pal.text
        var nameRight = right
        // 접기 표시 (› 접힘, ⌄ 펼침): 뿌리 줄은 오른쪽 끝(이름은 그 앞에서 줄인다), 트리 줄은 아이콘 앞
        if row.twist != .none {
            let tr = Self.twistRect(for: row, width: w, in: bounds)
            draw(Icons.image(row.twist == .open ? "chevron-down" : "chevron-right", size: 12, color: Pal.faint), centeredIn: tr)
            if row.depth == 0 { nameRight = tr.minX }
        }
        // 드라이브는 쓴 만큼 채운 막대를 오른쪽 끝에 (이름은 그 앞에서 줄인다). 거의 찼으면(90% 넘게) 빨간색 (Windows paint_gauge)
        if let used = row.usage {
            let g = Tok.sideGauge
            let bar = NSRect(x: nameRight - g.width, y: (bounds.midY - g.height / 2).rounded(), width: g.width, height: g.height)
            Pal.text.withAlphaComponent(0.10).setFill()
            NSBezierPath(roundedRect: bar, xRadius: g.height / 2, yRadius: g.height / 2).fill()
            if used > 0 {
                (used > 0.9 ? NSColor(srgbRed: 0.80, green: 0.20, blue: 0.16, alpha: 1) : Pal.faint).setFill()
                NSBezierPath(roundedRect: NSRect(x: bar.minX, y: bar.minY, width: bar.width * min(used, 1), height: bar.height), xRadius: g.height / 2, yRadius: g.height / 2).fill()
            }
            nameRight = bar.minX - Tok.spS
        }
        if row.linkHead { nameRight = right - Tok.mini }  // 오른쪽 끝은 새 Link 만들기 단추
        let lx = Self.labelX(row, width: w)
        let style = row.isHead ? TypeStyle.strong : TypeStyle.body
        if row.isHead {
            // 그룹 머리: 아이콘 자리에 접기 표시, 이름은 굵게 (안의 항목과 구분)
            draw(iconImage, centeredIn: NSRect(x: Tok.spS + Tok.sideRowPad, y: 0, width: Tok.icon, height: bounds.height))
        } else {
            draw(iconImage, centeredIn: NSRect(x: Self.iconX(row, width: w), y: 0, width: Tok.icon, height: bounds.height))
        }
        let r = NSRect(x: lx, y: ((bounds.height - style.line) / 2).rounded(), width: max(0, nameRight - lx), height: style.line)
        (row.title as NSString).draw(with: r, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: style.attrs(text))
    }

    private func draw(_ img: NSImage?, centeredIn r: NSRect) {
        guard let img else { return }
        let s = img.size
        img.draw(in: NSRect(x: (r.midX - s.width / 2).rounded(), y: (r.midY - s.height / 2).rounded(), width: s.width, height: s.height),
                 from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }
}

/// 줄 뷰 뒤: 키보드로 고른 줄의 포커스 테두리와 놓을 줄의 강조. 지금 위치·올림 바탕은 목록(SidebarOutline)이 그린다 (그림자가 줄 밖으로 번지게)
final class SidebarRowBackground: NSTableRowView {
    /// 줄이 넓어지면 안의 칸 뷰도 함께: 창을 띄우며 사이드바가 기억한 너비로 넓어질 때 표는 줄만 넓히고 칸 뷰는 처음 너비로 둔다 (글자가 일찍 잘린다)
    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        guard numberOfColumns > 0, let cell = view(atColumn: 0) as? NSView, cell.frame.maxX != newSize.width else { return }
        cell.setFrameSize(NSSize(width: max(0, newSize.width - cell.frame.minX), height: cell.frame.height))
    }

    override var isSelected: Bool { didSet { needsDisplay = true } }
    /// 놓을 줄: 목록의 놓을 줄과 같은 선택 색 바탕, 글자는 밝게
    override var isTargetForDropOperation: Bool {
        didSet {
            needsDisplay = true
            (numberOfColumns > 0 ? view(atColumn: 0) as? SidebarRowView : nil)?.dropLit = isTargetForDropOperation
        }
    }

    override func drawDraggingDestinationFeedback(in dirtyRect: NSRect) {
        Pal.selFill.setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: Tok.spS, dy: 0), xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
    }

    override func drawBackground(in dirtyRect: NSRect) {
        // 키보드로 고른 줄: 사이드바에 키보드가 있을 때만 포커스 테두리 (design-rules 7장: focus 색 1.25)
        guard isSelected, let table = superview as? NSTableView, table.window?.firstResponder === table else { return }
        let r = bounds.insetBy(dx: Tok.spS, dy: 0)
        Pal.focus.setStroke()
        let inset = Tok.focusW / 2
        let ring = NSBezierPath(roundedRect: r.insetBy(dx: inset, dy: inset), xRadius: Tok.rRow - inset, yRadius: Tok.rRow - inset)
        ring.lineWidth = Tok.focusW
        ring.stroke()
    }
}

/// 작업 공간 메뉴 단추 (시안 .ws-switch): 색 타일 20 + 이름(15pt 굵게) + 아래 꺾쇠. 높이 32, 둥글기 10
final class WorkspaceSwitch: NSControl {
    var name = "" { didSet { needsDisplay = true; setAccessibilityLabel("작업 공간: \(name)") } }
    var color: NSColor = Pal.accent { didSet { needsDisplay = true } }
    /// 고른 아이콘의 경로 (없으면 기본 그림)
    var icon: String? { didSet { needsDisplay = true } }
    /// 고른 기본 아이콘의 이름
    var builtin: String? { didSet { needsDisplay = true } }
    var isOpen = false { didSet { needsDisplay = true } }
    /// 이름을 고치는 중: 이름은 그 자리의 입력 칸이 보인다
    var isEditing = false { didSet { needsDisplay = true } }
    private var hovering = false { didSet { needsDisplay = true } }
    /// 레일 보기의 머리: 이름만 그리고 누르는 것이 아니다 (공간은 레일에서 고른다. Windows와 같다)
    var plain = false {
        didSet {
            needsDisplay = true
            setAccessibilityRole(plain ? .staticText : .popUpButton)
        }
    }
    /// 우클릭: 지금 공간의 메뉴
    var onMenu: (() -> NSMenu?)?

    /// 이름을 그리는 자리 (고칠 때 입력 칸이 여기에 뜬다)
    var nameRect: NSRect {
        if plain {
            return NSRect(x: Tok.spS, y: bounds.midY - TypeStyle.title.line / 2, width: max(0, bounds.width - Tok.spS * 2), height: TypeStyle.title.line)
        }
        let chevronW: CGFloat = 12
        let tx = Tok.spS + 20 + Tok.spS
        return NSRect(x: tx, y: bounds.midY - TypeStyle.title.line / 2, width: bounds.width - tx - Tok.spS - chevronW - Tok.spS, height: TypeStyle.title.line)
    }

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityElement(true)
        setAccessibilityRole(.popUpButton)
        toolTip = nil
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 작업 공간 그림: 고른 그림 파일이 있으면 그 그림(모서리를 둥글려), 아니면 공간 색 바탕에 사카두 그림
    /// (고른 기본 아이콘 builtin이 있으면 그것, 없으면 가방). 그림 색은 공간 색 위에서 더 또렷한 흰색·검정 (Windows와 같다)
    static func tile(color: NSColor, side: CGFloat, icon: String? = nil, builtin: String? = nil) -> NSImage {
        let picture = icon.flatMap(picture(at:))
        let art = Icons.paths(builtin.flatMap(BuiltinArt.icon(for:)) ?? BuiltinArt.plain) ?? []
        // 타일 32에 그림 16, 20에 12 (docs/design-rules.md 5.3)
        let g = side >= 32 ? side / 2 : (side * 0.6).rounded()
        return NSImage(size: NSSize(width: side, height: side), flipped: true) { r in
            let shape = NSBezierPath(roundedRect: r, xRadius: side * 0.3, yRadius: side * 0.3)
            if let picture {
                shape.addClip()
                // 그림을 자르지 않고 가운데에 맞춘다
                let s = min(r.width / max(picture.size.width, 1), r.height / max(picture.size.height, 1))
                let fit = NSSize(width: picture.size.width * s, height: picture.size.height * s)
                picture.draw(in: NSRect(x: r.midX - fit.width / 2, y: r.midY - fit.height / 2, width: fit.width, height: fit.height),
                             from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: [.interpolation: NSImageInterpolation.high.rawValue])
                return true
            }
            color.setFill()
            shape.fill()
            Icons.draw(art, in: NSRect(x: (r.midX - g / 2).rounded(), y: (r.midY - g / 2).rounded(), width: g, height: g), color: Pal.inkOn(color))
            return true
        }
    }

    /// 넣어 둔 아이콘 사본을 푼 그림 (경로가 내용의 식별자라 한 번 풀면 그대로 쓴다). 풀리지 않으면 nil (기본 그림으로 보인다)
    private static var pictures: [String: NSImage] = [:]
    static func picture(at path: String) -> NSImage? {
        if let p = pictures[path] { return p }
        guard let p = NSImage(contentsOfFile: path), p.isValid, p.size.width > 0, p.size.height > 0 else { return nil }
        pictures[path] = p
        return p
    }

    override func draw(_ dirtyRect: NSRect) {
        if plain {
            if !isEditing {
                (name as NSString).draw(with: nameRect, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: TypeStyle.title.attrs(Pal.text))
            }
            return
        }
        if hovering || isOpen {
            (isOpen ? Pal.press : Pal.hover).setFill()
            NSBezierPath(roundedRect: bounds, xRadius: Tok.rCtrl, yRadius: Tok.rCtrl).fill()
        }
        let t = Self.tile(color: color, side: 20, icon: icon, builtin: builtin)
        t.draw(in: NSRect(x: Tok.spS, y: bounds.midY - 10, width: 20, height: 20), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        let chevronW: CGFloat = 12
        if !isEditing {
            (name as NSString).draw(with: nameRect, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: TypeStyle.title.attrs(Pal.text))
        }
        if let c = Icons.image("chevron-down", size: 12, color: Pal.dim) {
            c.draw(in: NSRect(x: bounds.width - Tok.spS - chevronW / 2 - c.size.width / 2, y: bounds.midY - c.size.height / 2, width: c.size.width, height: c.size.height),
                   from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseEntered(with event: NSEvent) {
        guard !plain else { return }
        hovering = true
        Tip.shared.schedule(for: self, name: "작업 공간 바꾸기", key: "⌃1~9")
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        Tip.shared.cancel(for: self)
        return onMenu?()
    }

    override func mouseExited(with event: NSEvent) {
        hovering = false
        Tip.shared.cancel(for: self)
    }

    override func mouseDown(with event: NSEvent) {
        Tip.shared.cancel(for: self)
        guard !plain else { return }
        sendAction(action, to: target)
    }

    override func accessibilityPerformPress() -> Bool {
        !plain && sendAction(action, to: target)
    }
}

/// 고를 수 있는 기본 아이콘의 그림 (이름은 공용 코드 ws_icon::BUILTIN의 것). 그림은 Windows와 같은 공용 아이콘 표의 것이다.
/// 목록에 새 이름이 생겼는데 표에 없으면 가방으로 보인다 (시험이 알린다)
enum BuiltinArt {
    /// 아이콘을 고르지 않은 공간의 그림 (가방)
    static let plain = "ws-default"

    /// 고른 기본 아이콘의 사카두 그림 이름 ("ws-" + 저장 이름. 일간·월간·연간의 日·月·年도 같은 선으로 그린다). 표에 없으면 nil
    static func icon(for id: String) -> String? {
        let name = "ws-" + id
        return Icons.paths(name) == nil ? nil : name
    }
}

/// 뒷줄에서 읽은 트리의 하위 폴더 (연결부가 준 것을 화면 줄로 넘긴다. 한 번만 넘긴다)
private nonisolated struct TreeKids: @unchecked Sendable {
    let raw: OpaquePointer?
}

/// C 문자열 배열로 잠깐 빌려 준다 (연결부 함수에 넘기는 동안만)
func withCStrings<R>(_ list: [String], _ body: (UnsafePointer<UnsafePointer<CChar>?>?) -> R) -> R {
    let copies = list.map { strdup($0) }
    defer { copies.forEach { free($0) } }
    let ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
    return ptrs.withUnsafeBufferPointer { body($0.baseAddress) }
}

// ── 탭을 끌어 놓기 (Windows #181): Pinned 구역이면 이 공간에 고정, 즐겨찾기 구역이면 즐겨찾기 ──

extension SidebarViewController {
    enum TabDrop: Equatable { case pin, favorite }

    /// 창 좌표 point 아래에 탭을 놓으면 할 일. 사이드바가 안 보이거나 다른 구역(이 Mac·폴더 줄)이면 nil
    func tabDrop(atWindow point: NSPoint) -> TabDrop? {
        // 찾기 결과가 보이는 동안은 목록(outline)이 숨어 있다: 보이지 않는 구역에 놓지 않는다
        guard isViewLoaded, let window = view.window, window.isVisible, !outline.isHiddenOrHasHiddenAncestor,
              view.bounds.contains(view.convert(point, from: nil)) else { return nil }
        let row = outline.row(at: outline.convert(point, from: nil))
        switch tabDropKey(row) {
        case "pinned": return .pin
        case "favs": return .favorite
        default: return nil
        }
    }

    private func tabDropKey(_ row: Int) -> String? {
        guard row >= 0 else { return nil }
        let item = outline.item(atRow: row)
        return (item as? Section)?.key ?? (item as? RowBox)?.section.key
    }

    /// 탭을 놓을 구역을 테두리로 보인다 (nil이면 지운다). 파일을 끌어 올 때 맥이 그 구역을 감싸 보이는 것과 같은 자리
    func showTabDrop(_ drop: TabDrop?) {
        let key = drop.map { $0 == .pin ? "pinned" : "favs" }
        let rows = key.map { k in (0 ..< outline.numberOfRows).filter { tabDropKey($0) == k } } ?? []
        guard let first = rows.first, let last = rows.last else {
            tabDropRing.isHidden = true
            return
        }
        if tabDropRing.superview !== outline { outline.addSubview(tabDropRing) }
        tabDropRing.frame = outline.rect(ofRow: first).union(outline.rect(ofRow: last)).insetBy(dx: Tok.spXS, dy: 1)
        tabDropRing.isHidden = false
    }

    /// 확인용: 탭을 놓을 구역 테두리가 보이는지
    var debugTabDropShown: Bool { !tabDropRing.isHidden && tabDropRing.superview != nil }

    /// 확인용: 그 구역의 가운데 (창 좌표)
    func debugTabDropPoint(_ drop: TabDrop) -> NSPoint? {
        let k = drop == .pin ? "pinned" : "favs"
        guard let r = (0 ..< outline.numberOfRows).last(where: { tabDropKey($0) == k }) else { return nil }
        // 목록이 길면 그 줄이 스크롤 밖에 있을 수 있다 (밖이면 사이드바 위가 아니다)
        outline.scrollRowToVisible(r)
        let rect = outline.rect(ofRow: r)
        return outline.convert(NSPoint(x: rect.midX, y: rect.midY), to: nil)
    }
}

/// 탭을 놓을 사이드바 구역의 테두리 (보이기만 한다)
final class TabDropRing: NSView {
    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = Tok.rRow
        layer?.borderWidth = 2
        isHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func updateLayer() { layer?.borderColor = Pal.accent.cgColor }
    override var wantsUpdateLayer: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}
