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

    /// 저장 형식의 화면 나누기 번호 (Rust ui::Layout::ALL): 0 한 칸, 1 좌우 두 칸, 2 위아래 두 칸, 3 세 칸, 4 네 칸
    var saved: UInt8 { UInt8(rawValue - 1) }

    init(saved: UInt8) {
        self = PaneLayout(rawValue: Int(saved) + 1) ?? .one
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
    // 시스템 구분선 색: 밝게·어둡게·대비 높이기를 따라 늘 보인다 (Pal.sep 8%는 칸 사이에서 거의 안 보였다)
    override var dividerColor: NSColor { .separatorColor }
}

/// 칸들을 화면 나누기에 맞춰 놓는다. 지금 칸이 사이드바·도구 막대·메뉴의 대상이다
final class PanesController: NSViewController, PaneDelegate, NSSplitViewDelegate {
    private(set) var panes: [PaneViewController] = []
    /// 화면에 보이는 칸들. 칸을 줄이면 뒤의 칸은 접힌 채 남아 있다 (다시 늘리면 돌아온다): 가거나 고를 곳은 여기서만 찾는다
    var shown: [PaneViewController] { Array(panes.prefix(layout.count)) }
    private(set) var layout: PaneLayout = .one
    private(set) var activeIndex = 0
    var onChange: (() -> Void)?
    /// 저장할 화면이 바뀌었다 (탭·폴더·칸·정렬·보기·숨김)
    var onScreenChange: (() -> Void)?
    /// 칸이 폴더를 옮겼다 (최근 위치에 적는다)
    var onVisit: ((String) -> Void)?
    private(set) var showHidden = false
    private let host = NSView()
    /// 옆 칸 미리 보기 카드: 지금 칸에서 미리 볼 수 있는 파일 하나를 고르면 다른 칸의 오른쪽 아래에 뜬다
    let card = PreviewCardView()
    /// 모든 칸의 모든 탭이 연 폴더를 감시한다 (숨은 탭은 바뀌었다고만 적어 두고, 고를 때 다시 읽는다)
    private(set) lazy var watch: FolderWatch? = FolderWatch { [weak self] dir in
        DispatchQueue.main.async { self?.panes.forEach { $0.folderChanged(dir) } }
    }

    var active: PaneViewController { panes[activeIndex] }

    /// 끄는 탭 (TabDrag.swift): 떠서 마우스를 따라오는 카드와 끄는 동안의 값
    let tabCard = TabCardView()
    var tabDrag: TabDragState?
    /// 탭을 끄는 동안 Esc를 받는 감시 (끝나면 뗀다)
    var tabDragKeys: Any?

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
        card.isHidden = true
        card.onExpand = { [weak self] in
            guard let self else { return }
            self.active.focus()
            self.active.toggleQuickLook()
        }
        // 닫으면 그 파일에서만 숨긴다: 다른 파일을 고르면 다시 뜬다
        card.onClose = { [weak self] in
            guard let self else { return }
            self.cardOff = self.card.item?.path
            self.updateCard()
        }
        // 그림·글 자리를 누르면 크게(놓인 칸을 채운다)·작게. 카드가 사라지면 작게로 돌아간다 (Windows와 같다)
        card.onResize = { [weak self] in
            guard let self else { return }
            self.cardLarge.toggle()
            self.updateCard()
        }
        root.addSubview(card)
        view = root
    }

    override func viewDidLayout() {
        super.viewDidLayout()
        if splitWaiting { applySplit() }
        updateCard()
    }

    func paneDidSelect(_ pane: PaneViewController) {
        if pane === active { updateCard() }
    }

    /// 미리 보기 카드를 쓰는지 (설정. 끄면 어떤 파일을 골라도 뜨지 않는다)
    var cardOn = true { didSet { if cardOn != oldValue { updateCard() } } }

    /// 닫기 단추로 카드를 닫은 파일 (다른 것을 고르면 잊는다)
    private var cardOff: String?
    /// 카드를 크게 보는 중인지 (카드가 떠 있는 동안)
    private(set) var cardLarge = false

    /// 카드에 보일 파일: 지금 칸에서 고른 것이 하나이고 미리 볼 수 있는 파일일 때 (압축 파일 안은 디스크의 파일이 아니라 뺀다).
    /// 이름을 고치는 동안과 닫은 파일은 보이지 않는다
    private var cardTarget: (item: FileItem, kind: CardRule.Kind)? {
        let p = active
        guard cardOn, !p.inArchive, p.renaming == nil else { return nil }
        let chosen = p.selectedItems
        if chosen.count != 1 || chosen[0].path != cardOff { cardOff = nil }
        guard chosen.count == 1, !chosen[0].isDir, chosen[0].path != cardOff, let kind = CardRule.kind(ext: chosen[0].ext) else { return nil }
        return (chosen[0], kind)
    }

    /// 카드를 지금 선택과 칸 자리에 맞춘다: 보일 것이 없거나 놓을 자리가 없으면 숨긴다
    func updateCard() {
        // 칸을 다시 짜는 도중(화면을 불러올 때)에는 지금 칸의 번호가 아직 맞지 않을 수 있다
        guard isViewLoaded, panes.indices.contains(activeIndex) else { return }
        let shown = Array(panes.prefix(layout.count))
        // 칸의 본문 자리를 이 뷰의 좌표로 (위가 0)
        let rects = shown.map { $0.view.convert($0.bodyRect, to: view) }
        guard let target = cardTarget, activeIndex < shown.count, let place = CardRule.place(panes: rects, active: activeIndex, large: cardLarge) else {
            cardLarge = false
            if !card.isHidden {
                card.isHidden = true
                card.clear()
            }
            return
        }
        card.frame = place.frame
        card.large = cardLarge
        card.show(target.item, kind: target.kind)
        card.isHidden = false
    }

    /// 확인용: 카드가 놓인 칸 (안 보이면 nil)
    var debugCardHost: Int? {
        guard !card.isHidden else { return nil }
        return panes.prefix(layout.count).firstIndex { $0.view.convert($0.bodyRect, to: view).intersects(card.frame) }
    }

    /// 저장할 지금 화면 (접어 둔 칸도 든다)
    var screen: ScreenState { ScreenState(layout: layout, active: activeIndex, showHidden: showHidden, panes: panes.map(\.screen), split: split) }

    /// 그 화면으로 연다 (시작할 때, 작업 공간을 바꿀 때). nil이면 홈 한 칸. 숨김 항목 보기는 keepHidden이면 지금 것을 둔다 (작업 공간과 상관없다)
    func show(_ state: ScreenState?, keepHidden: Bool = false) {
        for p in panes {
            p.view.removeFromSuperview()
            p.removeFromParent()
        }
        if !keepHidden { showHidden = state?.showHidden ?? false }
        layout = state?.layout ?? .one
        split = Self.usable(state?.split, for: layout)
        panes = (state?.panes ?? []).map { s in
            let kept = Self.usable(s.tabs, active: s.active)
            return makePane(paths: kept.paths, active: kept.active, sort: s.sort, stop: s.stop, cols: s.cols)
        }
        if panes.isEmpty { panes = [makePane(paths: [NSHomeDirectory()])] }
        // 적힌 칸이 화면 나누기보다 적으면 첫 칸의 폴더로 채운다
        while panes.count < layout.count { panes.append(makePane(paths: [panes[0].tab.path])) }
        activeIndex = min(max(0, state?.active ?? 0), layout.count - 1)
        rebuild()
        setActive(activeIndex)
        syncWatch()
    }

    /// 저장된 탭 경로 가운데 지금 열 수 있는 것과, 그에 맞춘 지금 탭 번호. 없어진 폴더는 뺀다 (다 없으면 홈).
    /// Windows의 '내 PC'는 디스크 목록으로, 시작 화면은 홈으로 연다. 압축 파일 안은 그 압축 파일이 있으면 둔다
    static func usable(_ paths: [String], active: Int) -> (paths: [String], active: Int) {
        var kept: [String] = []
        var at = 0
        for (i, p) in paths.enumerated() {
            var path: String?
            if p == "::computer" {
                path = "/Volumes"
            } else if p == "::start" {
                path = NSHomeDirectory()
            } else if p.hasPrefix("/") {
                var dir: ObjCBool = false
                if FileManager.default.fileExists(atPath: p, isDirectory: &dir), dir.boolValue {
                    path = p
                } else if let archive = Archive.of(p), FileManager.default.fileExists(atPath: archive) {
                    path = p
                }
            }
            if i == active { at = kept.count }
            if let path { kept.append(path) }
        }
        if kept.isEmpty { return ([NSHomeDirectory()], 0) }
        return (kept, min(at, kept.count - 1))
    }

    private func makePane(paths: [String], active: Int = 0, sort: SortOrder = SortOrder(), stop: ViewStop = .list, cols: ColWidths? = nil) -> PaneViewController {
        let p = PaneViewController(paths: paths, active: active, sort: sort, stop: stop, cols: cols)
        p.delegate = self
        p.watch = watch
        p.showHidden = showHidden
        addChild(p)
        return p
    }

    func setLayout(_ l: PaneLayout) {
        guard l != layout else { return }
        layout = l
        // 나누기를 바꾸면 칸을 같은 크기로 다시 나눈다
        split = .even(l)
        // 칸이 모자라면 지금 칸의 폴더로 새 칸을 만든다. 남는 칸은 버리지 않고 다시 늘릴 때 쓴다
        while panes.count < l.count { panes.append(makePane(paths: [active.tab.path], sort: active.tab.sort, stop: active.tab.stop)) }
        if activeIndex >= l.count { activeIndex = 0 }
        rebuild()
        setActive(activeIndex)
        active.focus()
        syncWatch()
    }

    /// 다음·이전 칸 (끝에서 처음으로 돈다). 칸이 하나면 false
    @discardableResult
    func cycle(_ step: Int) -> Bool {
        let n = layout.count
        guard n > 1 else { return false }
        setActive((activeIndex + step + n) % n)
        active.focus()
        return true
    }

    /// 지금 칸을 접는다 (마지막 탭을 닫을 때). 남은 칸으로 한 단계 적은 화면 나누기가 된다
    func closeActivePane() {
        guard layout.count > 1 else { return }
        let gone = panes.remove(at: activeIndex)
        gone.view.removeFromSuperview()
        gone.removeFromParent()
        layout = switch layout {
        case .four: .three
        case .three: .twoH
        default: .one
        }
        split = .even(layout)
        activeIndex = min(activeIndex, layout.count - 1)
        rebuild()
        setActive(activeIndex)
        syncWatch()
        active.focus()
    }

    private func rebuild() {
        // 칸을 다시 짜는 동안의 크기 변화는 사용자가 끈 것이 아니다 (applySplit이 끝나며 푼다)
        splitMoving = true
        host.subviews.forEach { $0.removeFromSuperview() }
        let shown = Array(panes.prefix(layout.count))
        func split(_ vertical: Bool, _ views: [NSView]) -> NSSplitView {
            let s = HairSplitView()
            s.isVertical = vertical
            s.dividerStyle = .thin
            s.delegate = self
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
        applySplit()
    }

    /// 칸 사이 나눔 자리 (0~1의 비율: x는 세로 줄, y는 가로 줄. 나란히 세 칸이면 y가 둘째 세로 줄). 작업 공간마다 저장된다
    private(set) var split = SplitSpot.even(.one)
    /// 나눔 자리를 코드가 옮기는 동안: 그때의 크기 변화는 사용자가 끈 것으로 읽지 않는다
    private var splitMoving = false
    /// 아직 크기가 없어 자리를 잡지 못했다: 크기가 생기면(viewDidLayout) 잡는다
    private var splitWaiting = false

    /// 저장된 자리 가운데 그 나누기에 쓸 수 있는 것. 나란히 세 칸인데 두 줄이 붙어 있으면(다른 나누기에서 온 값) 같은 크기로 둔다
    static func usable(_ s: SplitSpot?, for layout: PaneLayout) -> SplitSpot {
        guard let s else { return .even(layout) }
        let r = SplitSpot.range
        let spot = SplitSpot(x: min(max(s.x, r.lowerBound), r.upperBound), y: min(max(s.y, r.lowerBound), r.upperBound))
        if layout == .three, spot.y - spot.x < 0.15 { return .even(layout) }
        return spot
    }

    private var rootSplit: NSSplitView? { host.subviews.first as? NSSplitView }
    private var rowSplits: [NSSplitView] { rootSplit?.arrangedSubviews.compactMap { $0 as? NSSplitView } ?? [] }

    /// 나눔 줄을 저장된 자리에 둔다
    private func applySplit() {
        splitMoving = true
        defer { splitMoving = false }
        guard let root = rootSplit else { splitWaiting = false; return }
        guard root.bounds.width > 1, root.bounds.height > 1 else { splitWaiting = true; return }
        splitWaiting = false
        func place(_ s: NSSplitView, _ ratios: [CGFloat]) {
            let total = (s.isVertical ? s.bounds.width : s.bounds.height) - s.dividerThickness * CGFloat(ratios.count)
            for (i, r) in ratios.enumerated() { s.setPosition((total * r).rounded() + s.dividerThickness * CGFloat(i), ofDividerAt: i) }
        }
        switch layout {
        case .one: break
        case .twoH: place(root, [split.x])
        case .twoV: place(root, [split.y])
        case .three: place(root, [split.x, split.y])
        case .four:
            place(root, [split.y])
            root.layoutSubtreeIfNeeded()
            rowSplits.forEach { place($0, [split.x]) }
        }
    }

    /// 나눔 줄 i의 자리 (0~1)
    private func ratio(_ s: NSSplitView, _ i: Int) -> CGFloat? {
        let n = s.arrangedSubviews.count
        guard i < n - 1 else { return nil }
        let total = (s.isVertical ? s.bounds.width : s.bounds.height) - s.dividerThickness * CGFloat(n - 1)
        guard total > 1 else { return nil }
        let f = s.arrangedSubviews[i].frame
        return ((s.isVertical ? f.maxX : f.maxY) - s.dividerThickness * CGFloat(i)) / total
    }

    /// 사용자가 나눔 줄을 끌었다: 그 자리를 읽어 적는다. 네 칸이면 다른 줄의 세로 줄을 같은 자리로 맞춘다 (저장 형식에 세로 줄은 하나다)
    func splitViewDidResizeSubviews(_ notification: Notification) {
        guard !splitMoving, !splitWaiting, let s = notification.object as? NSSplitView, let root = rootSplit else { return }
        var now = split
        switch layout {
        case .one: return
        case .twoH: now.x = ratio(root, 0) ?? now.x
        case .twoV: now.y = ratio(root, 0) ?? now.y
        case .three:
            now.x = ratio(root, 0) ?? now.x
            now.y = ratio(root, 1) ?? now.y
        case .four:
            if s === root { now.y = ratio(root, 0) ?? now.y } else { now.x = ratio(s, 0) ?? now.x }
        }
        guard now != split else { return }
        split = now
        if layout == .four, s !== root {
            splitMoving = true
            for other in rowSplits where other !== s {
                let total = other.bounds.width - other.dividerThickness
                other.setPosition((total * now.x).rounded(), ofDividerAt: 0)
            }
            splitMoving = false
        }
        updateCard()
        onScreenChange?()
    }

    func splitView(_ splitView: NSSplitView, constrainMinCoordinate proposedMinimumPosition: CGFloat, ofSubviewAt dividerIndex: Int) -> CGFloat {
        max(proposedMinimumPosition, (splitView.isVertical ? splitView.bounds.width : splitView.bounds.height) * SplitSpot.range.lowerBound)
    }

    func splitView(_ splitView: NSSplitView, constrainMaxCoordinate proposedMaximumPosition: CGFloat, ofSubviewAt dividerIndex: Int) -> CGFloat {
        min(proposedMaximumPosition, (splitView.isVertical ? splitView.bounds.width : splitView.bounds.height) * SplitSpot.range.upperBound)
    }

    /// 확인용: 나눔 줄을 그 자리로 끈 것처럼 (row는 네 칸일 때 세로 줄을 끌 줄: 0 윗줄, 1 아랫줄. nil이면 뿌리의 줄)
    func debugDragSplit(_ i: Int, to r: CGFloat, row: Int? = nil) {
        guard let s = row.map({ rowSplits.indices.contains($0) ? rowSplits[$0] : nil }) ?? rootSplit else { return }
        let n = s.arrangedSubviews.count
        let total = (s.isVertical ? s.bounds.width : s.bounds.height) - s.dividerThickness * CGFloat(n - 1)
        s.setPosition((total * r).rounded() + s.dividerThickness * CGFloat(i), ofDividerAt: i)
        s.layoutSubtreeIfNeeded()
    }
    /// 확인용: 지금 화면에 놓인 나눔 줄의 자리들 (뿌리의 줄들, 그다음 줄마다의 세로 줄)
    var debugSplitRatios: [CGFloat] {
        guard let root = rootSplit else { return [] }
        return (0..<max(0, root.arrangedSubviews.count - 1)).compactMap { ratio(root, $0) } + rowSplits.compactMap { ratio($0, 0) }
    }

    /// 그 폴더를 연 탭이 있으면 그 탭으로 간다 (지금 칸을 먼저 찾고, 그다음 다른 칸을 차례로). 없으면 false.
    /// 보이는 칸만 찾는다: 칸을 줄여 접어 둔 칸은 남아 있어도 화면에 없다
    func showTab(at path: String) -> Bool {
        for p in [activeIndex] + panes.indices.prefix(layout.count).filter({ $0 != activeIndex }) {
            guard let t = panes[p].tabs.firstIndex(where: { $0.path == path }) else { continue }
            if panes[p].current != t { panes[p].selectTab(t) }
            if p != activeIndex { setActive(p) }
            return true
        }
        return false
    }

    /// 지금 칸의 강조 선 색 (지금 작업 공간의 색). 새로 생기는 칸에도 준다
    var markColor: NSColor = Pal.accent {
        didSet { panes.forEach { $0.markColor = markColor } }
    }

    func setActive(_ i: Int) {
        activeIndex = i
        for (k, p) in panes.enumerated() {
            p.isSplit = layout.count > 1
            p.isActive = k == i
            p.markColor = markColor
        }
        updateCard()
        onChange?()
        onScreenChange?()
    }

    func paneDidActivate(_ pane: PaneViewController) {
        if let i = panes.firstIndex(where: { $0 === pane }), i != activeIndex { setActive(i) }
    }

    func paneDidNavigate(_ pane: PaneViewController) {
        syncWatch()
        // 다녀간 폴더를 최근 위치에 (압축 파일 안은 디스크의 폴더가 아니라 뺀다)
        if !pane.inArchive { onVisit?(pane.tab.path) }
        if pane === active { onChange?() }
        onScreenChange?()
    }

    func paneDidChangeLook(_ pane: PaneViewController) { onScreenChange?() }

    func paneDidChangeTops(_ pane: PaneViewController, dir: String) {
        for p in panes { p.topsChanged(in: dir) }
    }

    func paneWillLoad(_ pane: PaneViewController) { syncWatch() }

    func paneCycle(_ pane: PaneViewController, by step: Int) -> Bool { cycle(step) }

    func paneTabDrag(_ pane: PaneViewController, _ phase: TabDragPhase, at point: NSPoint) { dragTab(pane, phase, at: point) }

    /// 감시할 폴더를 탭들이 연 폴더로 맞춘다. 압축 파일 안은 디스크의 폴더가 아니라 뺀다 (예전 시제품·Windows와 같다)
    private func syncWatch() {
        var dirs: [String] = []
        for p in panes { for t in p.tabs where !dirs.contains(t.path) && Archive.of(t.path) == nil { dirs.append(t.path) } }
        watch?.set(dirs)
    }

    func setShowHidden(_ on: Bool) {
        showHidden = on
        for p in panes { p.setShowHidden(on) }
        onScreenChange?()
    }
}

/// 메인 창: 사이드바(작업 공간 메뉴 + 구역) | 칸들.
/// 도구 막대는 시스템 단추에 아이콘만 (뒤로·앞으로, 제목, 화면 나누기, 찾기). 이름과 단축키는 시스템 이름표(toolTip)로 알린다
final class MainWindowController: NSWindowController, NSToolbarDelegate, NSMenuItemValidation {
    let split = NSSplitViewController()
    let sidebar = SidebarViewController()
    let panes = PanesController()
    /// 도구 막대에 실제로 들어간 항목 (사용자가 막대에서 빼면 없다)
    private weak var backItem: NSToolbarItem?
    private weak var forwardItem: NSToolbarItem?
    private weak var layoutItem: NSMenuToolbarItem?
    let search = SearchController()
    let commands = CommandMenuController()
    /// 작업 공간 목록 (앱이 켜 있는 동안 하나). 화면이 바뀌면 지금 공간에 적어 저장한다
    let store = WorkspaceStore()
    private var workspaces: [WorkspaceInfo] = []
    private var currentWorkspace = 0
    var showHidden: Bool { panes.showHidden }
    /// 파일에 저장할지 (그림 찍기는 사용자의 설정을 읽기만 한다)
    private let persists: Bool
    private var saveTimer: Timer?
    /// 저장하지 못했다고 이미 알렸다 (화면이 바뀔 때마다 되풀이해 알리지 않는다)
    private var saveFailed = false

    private var away: NSObjectProtocol?
    /// 사이드바 너비: 지금 쓰는 값 (세션에 적힌 것, 없으면 기본 너비). 사용자가 끌어 바꾸면 적는다
    private(set) var sideWidth = Tok.sidebarWidth
    /// 처음 너비를 놓은 뒤부터 너비가 바뀌면 사용자가 끈 것으로 읽는다 (그 전의 자리 잡기는 읽지 않는다)
    private var sideReady = false
    private var sideResize: NSObjectProtocol?

    /// 앱이 다시 앞에 왔을 때: 칸마다 연 폴더를 다시 읽는다 (압축 파일 안은 디스크에서 바뀌지 않는다)
    func refreshAfterAway() {
        for p in panes.panes where !p.inArchive { p.refreshAfterAway() }
    }

    init(persists: Bool = true) {
        self.persists = persists
        let win = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1180, height: 740),
                           styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                           backing: .buffered, defer: false)
        win.minSize = NSSize(width: 720, height: 420)
        win.toolbarStyle = .unified
        win.titleVisibility = .visible
        win.isReleasedWhenClosed = false
        win.tabbingMode = .disallowed
        super.init(window: win)
        // 다른 앱에 갔다 오면 목록을 다시 읽는다 (예전 시제품의 refresh_shown과 같다). 시험 창은 스스로 부른다
        if persists {
            away = NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.refreshAfterAway() }
            }
        }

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
        // 사이드바 너비는 세션에 하나 (작업 공간과 상관없다. Windows와 같다). 끌어 바꾸면 적는다
        sideWidth = store.sideWidth ?? Tok.sidebarWidth
        sideResize = NotificationCenter.default.addObserver(forName: NSSplitView.didResizeSubviewsNotification, object: split.splitView, queue: nil) { [weak self] _ in
            MainActor.assumeIsolated { self?.sidebarResized() }
        }

        let tb = NSToolbar(identifier: "sakadu.main")
        tb.delegate = self
        tb.displayMode = .iconOnly
        // 사용자가 단추를 빼거나 순서를 바꿀 수 있다 (사용자 결정). 아이콘만 쓰는 꼴은 바꾸지 못하게 둔다
        tb.allowsUserCustomization = true
        tb.autosavesConfiguration = true
        if #available(macOS 15.0, *) { tb.allowsDisplayModeCustomization = false }
        win.toolbar = tb

        sidebar.onOpen = { [weak self] path in self?.open(path) }
        sidebar.onPick = { [weak self] path, flip in self?.openFromSidebar(path, flip: flip) }
        sidebar.onOpenInTab = { [weak self] path in self?.openInNewTab(path) }
        sidebar.onNote = { [weak self] note in self?.panes.active.toast.show(note, sticky: true) }
        // 사이드바의 폴더 줄에 놓은 것은 지금 칸이 맡는다 (알림도 그 칸에 뜬다)
        sidebar.dropOperation = { [weak self] paths, copyOnly, dest in self?.panes.active.dropOperation(paths: paths, copyOnly: copyOnly, to: dest) ?? [] }
        sidebar.performDrop = { [weak self] paths, copyOnly, dest in self?.panes.active.performDrop(paths: paths, copyOnly: copyOnly, to: dest) ?? false }
        sidebar.setSearchPanel(search.panel)
        search.onShow = { [weak self] on in self?.showSearch(on) }
        search.onReveal = { [weak self] hit in self?.reveal(hit) }
        search.onOpenItem = { [weak self] hit in self?.openItem(hit) }
        // 결과 줄의 우클릭 메뉴: 지금 칸이 맡는다 (알림도 그 칸에 뜬다)
        search.onOpenInTab = { [weak self] hit in
            guard let p = self?.panes.active else { return }
            if hit.isFolder {
                p.newTab(path: hit.path)
            } else {
                p.newTab(path: hit.parent)
                p.go(hit.parent, select: hit.name)
            }
        }
        search.onTrash = { [weak self] hits in
            // 휴지통 창구는 폴더 하나의 항목들을 받는다: 여럿이면 폴더마다 묶어 보낸다 (되돌리기도 폴더마다 한 번).
            // 그 파일의 번호를 받아 그때 그 항목일 때만 보낸다: 색인은 번호를 모르니 누른 지금 읽는다 (링크는 링크 자체)
            var dirs: [String] = []
            var byDir: [String: [(String, UInt64)]] = [:]
            for hit in hits {
                let id = ((try? FileManager.default.attributesOfItem(atPath: hit.path))?[.systemFileNumber] as? NSNumber)?.uint64Value ?? 0
                if byDir[hit.parent] == nil { dirs.append(hit.parent) }
                byDir[hit.parent, default: []].append((hit.name, id))
            }
            for dir in dirs {
                FileDesk.shared.trash(in: dir, items: byDir[dir] ?? []) { [weak self] o in self?.panes.active.apply(o, in: dir) }
            }
        }
        search.onNote = { [weak self] note in self?.panes.active.toast.show(note) }
        panes.onVisit = { [weak self] path in self?.store.noteRecent(path) }
        commands.source = { [weak self] typed in self?.commandItems(typed) ?? [] }
        commands.onClose = { [weak self] in self?.panes.active.focus() }
        commands.onRun = { [weak self] item, place in self?.runCommand(item, place) }
        commands.onRemove = { [weak self] item in self?.removeCommandRow(item) }
        // 쓸 수 있는 명령은 판을 열기 직전에 모은다 (칸에 키보드가 있을 때: 복사·붙여넣기 같은 명령은 칸이 받는다)
        commands.onWillOpen = { [weak self] in
            self?.menuCommands = CommandList.menuCommands(NSApp.mainMenu, in: self?.window, skip: [#selector(MainWindowController.showCommands(_:)), #selector(MainWindowController.pickWorkspace(_:))])
        }
        search.currentFolder = { [weak self] in
            guard let p = self?.panes.active, !p.inArchive else { return nil }
            return p.tab.path
        }
        sidebar.onWorkspace = { [weak self] i in self?.switchWorkspace(i) }
        sidebar.onUnpin = { [weak self] path in self?.togglePins([(path, true)]) }
        sidebar.onPinEdit = { [weak self] edit in self?.editPin(edit) }
        sidebar.onRemoveFavorite = { [weak self] path in self?.removeFavorite(path) }
        sidebar.onFavoriteEdit = { [weak self] edit in self?.editFavorites(edit) }
        sidebar.canAddFavorites = { paths in !paths.isEmpty && paths.allSatisfy { Archive.of($0) == nil } }
        sidebar.addFavorites = { [weak self] paths in self?.addFavorites(paths.map { ($0, Self.isFolder($0)) }) ?? false }
        panes.onChange = { [weak self] in self?.syncChrome() }

        _ = panes.view
        panes.cardOn = store.side(.card)
        panes.show(store.screen(store.current))
        // 공간이 하나도 없었으면 지금 화면으로 '기본'이 생긴다 (파일에는 화면이 바뀌거나 끌 때 쓴다)
        store.follow(panes.screen)
        syncWorkspaces()
        panes.onScreenChange = { [weak self] in self?.screenChanged() }
        win.setFrameAutosaveName("sakadu.main")
        if !win.setFrameUsingName("sakadu.main") { win.center() }
        syncChrome()
        // 전에 검색을 쓴 적이 있으면 미리 훑어 둔다 (확인용 실행에서는 홈을 훑지 않는다: 권한 창이 뜬다)
        if !CommandLine.arguments.contains(where: { $0 == "--selftest" || $0 == "--snapshot" }) { search.startIfWanted() }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    // ── 작업 공간 저장 ──

    /// 작업 공간 목록이 바뀌었다 (메뉴 막대의 작업 공간 메뉴를 다시 채운다)
    var onWorkspacesChange: (() -> Void)?

    /// 작업 공간 목록이 바뀌었다: 사이드바의 작업 공간 메뉴와 고정한 곳을 맞춘다
    private func syncWorkspaces() {
        workspaces = store.list
        currentWorkspace = store.current
        sidebar.setWorkspaces(workspaces, current: currentWorkspace)
        sidebar.commonFirst = store.side(.commonFirst)
        // 강조 색은 지금 작업 공간의 색, 색을 고르지 않은 공간은 설정의 강조 색 (Windows와 같다). 지금 칸의 강조 선도 그 색
        let space = workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].color : ""
        if Pal.setAccent(space: space, settings: store.accent) { redrawAll() }
        panes.markColor = Pal.workspace(space)
        sidebar.reload(pins: workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].pins : [], favorites: Core.favorites())
        onWorkspacesChange?()
    }

    // ── 고정하기 (지금 작업 공간의 '고정한 곳') ──

    /// 고정을 켜고 끌 것: 지금 칸에서 고른 것, 고른 것이 없으면 지금 폴더. 앱 같은 패키지는 파일로 고정한다 (누르면 열린다)
    private var pinTargets: [(path: String, isDir: Bool)] {
        let p = panes.active
        let chosen = p.selectedItems
        return chosen.isEmpty ? [(p.tab.path, true)] : chosen.map { ($0.path, $0.isDir && !$0.isPackage) }
    }

    /// 메뉴에 보일 이름: 모두 고정돼 있으면 "고정 풀기"
    var pinTitle: String { pinTargets.allSatisfy { store.isPinned($0.path) } ? "고정 풀기" : "고정하기" }

    /// ⌃⌘T: 고른 것(없으면 지금 폴더)을 지금 작업 공간에 고정하거나 푼다
    @objc func togglePin(_ sender: Any?) { togglePins(pinTargets) }

    func togglePins(_ items: [(path: String, isDir: Bool)]) {
        // 압축 파일 안은 디스크의 자리가 아니라 고정하지 않는다
        guard !items.contains(where: { Archive.of($0.path) != nil }) else {
            panes.active.toast.show("압축 파일 안은 고정할 수 없어요", sticky: true)
            return
        }
        guard let pinned = store.togglePins(items) else { return }
        syncWorkspaces()
        saveNow()
        let what = items.count == 1 ? "‘\(Fmt.displayName(items[0].path))’" : "\(items.count)개"
        panes.active.toast.show(pinned ? "\(what) 고정했어요" : "\(what) 고정을 풀었어요")
    }

    /// 고정한 줄을 고친다: 이름, 순서, 즐겨찾기로 옮기기. 바뀌면 바로 저장하고 사이드바를 다시 채운다
    func editPin(_ edit: SidebarViewController.PinEdit) {
        switch edit {
        case .name(let path, let name):
            guard store.namePin(path, name) else { return }
        case .drop(let path, let gap):
            guard store.dropPin(path, gap: gap) else { return }
        case .toFavorites(let path):
            // 즐겨찾기에 먼저 넣고, 넣어졌을 때만 이 공간에서 뺀다 (저장하지 못했는데 빼면 양쪽에서 사라진다. Windows와 같다)
            guard let pin = (workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].pins : []).first(where: { $0.path == path }) else { return }
            if Core.favorites()?.contains(where: { !$0.isGroup && $0.path == path }) != true {
                guard addFavorites([(path, pin.isDir)]) else { return }
                // 붙여 둔 이름은 가지고 간다
                if pin.name != (path as NSString).lastPathComponent { _ = Core.nameFavorite(path, pin.name) }
            }
            guard store.togglePins([(path, pin.isDir)]) == false else { return }
            syncWorkspaces()
            saveNow()
            panes.active.toast.show("‘\(pin.name == (path as NSString).lastPathComponent ? Fmt.displayName(path) : pin.name)’ 즐겨찾기로 옮겼어요")
            return
        }
        syncWorkspaces()
        saveNow()
    }

    // ── 즐겨찾기 (어느 작업 공간에서나 보이는 것) ──

    /// 폴더인가 (앱 같은 패키지는 파일로 친다: 누르면 열린다)
    static func isFolder(_ path: String) -> Bool {
        var dir: ObjCBool = false
        return FileManager.default.fileExists(atPath: path, isDirectory: &dir) && dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased())
    }

    /// 즐겨찾기 파일이 아직 없으면, 지금 보이는 기본 폴더들을 먼저 그대로 적어 둔다 (하나를 넣거나 뺐다고 나머지가 사라지지 않게)
    private func keepShownFavorites() -> CoreError? {
        guard Core.favorites() == nil else { return nil }
        if case .failure(let e) = Core.addFavorites(sidebar.favoritePaths.map { ($0, Self.isFolder($0)) }) { return e }
        return nil
    }

    /// 파일 › 즐겨찾기에 추가, 목록 우클릭: 고른 것(없으면 지금 폴더)을 즐겨찾기에 넣는다
    @objc func addFavorite(_ sender: Any?) { addFavorites(pinTargets) }

    @discardableResult
    func addFavorites(_ items: [(path: String, isDir: Bool)]) -> Bool {
        let toast = panes.active.toast
        guard !items.isEmpty, !items.contains(where: { Archive.of($0.path) != nil }) else {
            toast.show("압축 파일 안은 즐겨찾기에 넣을 수 없어요", sticky: true)
            return false
        }
        if let e = keepShownFavorites() {
            toast.show("즐겨찾기를 저장하지 못했어요: \(e.message)", sticky: true)
            return false
        }
        switch Core.addFavorites(items) {
        case .failure(let e):
            toast.show("즐겨찾기를 저장하지 못했어요: \(e.message)", sticky: true)
            return false
        case .success(let n):
            syncWorkspaces()
            let what = items.count == 1 ? "‘\(Fmt.displayName(items[0].path))’" : "\(n)개"
            toast.show(n == 0 ? "이미 즐겨찾기에 있어요" : "\(what) 즐겨찾기에 넣었어요")
            return true
        }
    }

    func removeFavorite(_ path: String) {
        let toast = panes.active.toast
        if let e = keepShownFavorites() {
            toast.show("즐겨찾기를 저장하지 못했어요: \(e.message)", sticky: true)
            return
        }
        switch Core.removeFavorite(path) {
        case .failure(let e): toast.show("즐겨찾기를 저장하지 못했어요: \(e.message)", sticky: true)
        case .success:
            syncWorkspaces()
            toast.show("‘\(Fmt.displayName(path))’ 즐겨찾기에서 뺐어요")
        }
    }

    /// 안에 줄이 있는 그룹을 지우기 전에 묻는다 (그룹 이름, 안의 줄 수). 시험은 바꿔 끼운다
    var confirmDeleteGroup: (String, Int) -> Bool = { name, count in
        let alert = NSAlert()
        alert.messageText = "‘\(name)’ 그룹을 지울까요?"
        alert.informativeText = "안에 있는 \(count)개도 즐겨찾기에서 빠져요. 폴더와 파일은 그대로 있어요."
        alert.addButton(withTitle: "지우기")
        alert.addButton(withTitle: "취소")
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// 즐겨찾기의 이름·그룹·순서를 고치고 저장한 뒤 사이드바를 다시 채운다. 바뀌었으면 true
    @discardableResult
    func editFavorites(_ edit: SidebarViewController.FavoriteEdit) -> Bool {
        let toast = panes.active.toast
        func failed(_ e: CoreError) -> Bool {
            toast.show("즐겨찾기를 저장하지 못했어요: \(e.message)", sticky: true)
            return false
        }
        if case .removeGroup(let g, keepItems: false) = edit {
            // 그 그룹 안의 줄 수: 머리 줄 다음부터 다음 머리 줄 전까지
            let rows = Core.favorites() ?? []
            let heads = rows.indices.filter { rows[$0].isGroup }
            guard heads.indices.contains(g) else { return false }
            let count = (g + 1 < heads.count ? heads[g + 1] : rows.count) - heads[g] - 1
            if count > 0, !confirmDeleteGroup(rows[heads[g]].name, count) { return false }
        }
        if let e = keepShownFavorites() { return failed(e) }
        var made: Int?
        let result: Result<Bool, CoreError> = switch edit {
        case .name(let path, let name): Core.nameFavorite(path, name)
        case .move(let path, let group, let index): Core.moveFavorite(path, group: group, index: index)
        case .newGroup: Core.addFavoriteGroup().map { made = $0; return true }
        case .nameGroup(let g, let name): Core.nameFavoriteGroup(g, name)
        case .collapse(let g, let on): Core.collapseFavoriteGroup(g, on)
        case .moveGroup(let from, let to): Core.moveFavoriteGroup(from, to: to)
        case .drop(let path, let gap): Core.dropFavorite(path, gap: gap)
        case .dropGroup(let g, let gap): Core.dropFavoriteGroup(g, gap: gap)
        case .removeGroup(let g, let keep): Core.removeFavoriteGroup(g, keepItems: keep)
        }
        switch result {
        case .failure(let e): return failed(e)
        case .success(let changed):
            syncWorkspaces()
            // 새 그룹은 만들자마자 이름을 고치게 한다
            if let made { sidebar.beginGroupRename(made) }
            return changed
        }
    }

    /// 확인용: 사이드바를 설정 파일대로 다시 채운다
    func debugReloadSidebar() { syncWorkspaces() }

    // ── 작업 공간 색·순서 (설정 창) ──

    /// i번 공간의 색을 고르고 저장한다 (빈 글자면 강조 색을 따른다). 바꿨으면 true
    @discardableResult
    func setWorkspaceColor(_ i: Int, _ color: String) -> Bool {
        guard store.setColor(i, to: color) else { return false }
        syncWorkspaces()
        saveNow()
        return true
    }

    /// 공간 from을 자리 to로 옮기고 저장한다 (to는 옮긴 뒤의 자리. ⌃1~⌃9가 이 순서를 따른다). 옮겼으면 true
    @discardableResult
    func moveWorkspace(_ from: Int, to: Int) -> Bool {
        sidebar.endWorkspaceRename(commit: true)
        store.follow(panes.screen)
        guard store.move(from, to: to) else { return false }
        syncWorkspaces()
        saveNow()
        return true
    }

    /// i번 공간의 아이콘을 그 PNG 파일로 바꾸고 저장한다. 넣지 못했으면 알릴 말
    func setWorkspaceIcon(_ i: Int, from path: String) -> String? {
        if let why = store.setIcon(i, from: path) { return why }
        syncWorkspaces()
        saveNow()
        return nil
    }

    /// i번 공간의 아이콘을 기본 아이콘(공용 코드의 목록에 있는 이름)으로 바꾸고 저장한다. 바뀌었으면 true
    @discardableResult
    func setWorkspaceBuiltinIcon(_ i: Int, _ id: String) -> Bool {
        guard store.setBuiltinIcon(i, id) else { return false }
        syncWorkspaces()
        saveNow()
        return true
    }

    /// i번 공간을 기본 그림으로 되돌리고 저장한다. 바뀌었으면 true
    @discardableResult
    func resetWorkspaceIcon(_ i: Int) -> Bool {
        guard store.resetIcon(i) else { return false }
        syncWorkspaces()
        saveNow()
        return true
    }

    /// 설정 창이 사이드바 설정을 읽고 고치는 길
    var sideDesk: SideDesk {
        SideDesk(get: { [weak self] in self?.store.side($0) ?? false }, set: { [weak self] in self?.setSide($0, $1) },
                 look: { [weak self] in self?.store.look($0) ?? 0 }, setLook: { [weak self] in self?.setLook($0, $1) })
    }

    /// 설정 창이 작업 공간을 읽고 고치는 길
    var workspaceDesk: WorkspaceDesk {
        WorkspaceDesk(list: { [weak self] in self?.workspaces ?? [] }, current: { [weak self] in self?.currentWorkspace ?? 0 },
                      setColor: { [weak self] i, c in self?.setWorkspaceColor(i, c) ?? false },
                      move: { [weak self] a, b in self?.moveWorkspace(a, to: b) ?? false },
                      setIcon: { [weak self] i, p in self.map { $0.setWorkspaceIcon(i, from: p) } ?? "아이콘을 바꾸지 못했어요." },
                      resetIcon: { [weak self] i in self?.resetWorkspaceIcon(i) ?? false },
                      setBuiltin: { [weak self] i, id in self?.setWorkspaceBuiltinIcon(i, id) ?? false })
    }

    // ── 작업 공간 만들기·이름 바꾸기·지우기 ──

    /// 지금 화면으로 새 공간을 만들어 그리로 옮기고, 이름을 바로 고칠 수 있게 한다 (이름은 지금 폴더 이름, 겹치면 번호가 붙는다)
    @objc func newWorkspace(_ sender: Any?) {
        sidebar.endWorkspaceRename(commit: true)
        store.follow(panes.screen)
        store.add(title: panes.active.tab.title)
        syncWorkspaces()
        saveNow()
        renameWorkspace(sender)
    }

    /// 지금 공간의 이름을 사이드바의 이름 자리에서 고친다
    @objc func renameWorkspace(_ sender: Any?) {
        if let side = split.splitViewItems.first, side.isCollapsed { side.isCollapsed = false }
        sidebar.beginWorkspaceRename { [weak self] text in
            guard let self, store.rename(store.current, to: text) else { return }
            syncWorkspaces()
            saveNow()
        }
    }

    /// 지울지 묻는다 (시험에서는 바꿔 끼운다)
    var confirmDelete: (String) -> Bool = { name in
        let a = NSAlert()
        a.messageText = "‘\(name)’ 작업 공간을 지울까요?"
        a.informativeText = "이 공간에 고정한 곳과 열어 둔 탭이 목록에서 사라져요. 파일과 폴더는 그대로 있어요."
        a.addButton(withTitle: "지우기").hasDestructiveAction = true
        a.addButton(withTitle: "취소")
        return a.runModal() == .alertFirstButtonReturn
    }

    /// 지금 공간을 지운다 (마지막 하나는 지우지 않는다). 그 자리의 다음 공간을 연다
    @objc func deleteWorkspace(_ sender: Any?) {
        sidebar.endWorkspaceRename(commit: true)
        guard store.count > 1, workspaces.indices.contains(currentWorkspace) else { NSSound.beep(); return }
        guard confirmDelete(workspaces[currentWorkspace].name), store.remove(store.current) else { return }
        openCurrentWorkspace()
    }

    /// 화면이 바뀌었다: 지금 공간에 적고, 잇따른 변화를 잠깐 모아 한 번에 저장한다
    private func screenChanged() {
        store.follow(panes.screen)
        guard persists else { return }
        saveTimer?.invalidate()
        saveTimer = Timer.scheduledTimer(withTimeInterval: Self.saveDelay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.saveNow() }
        }
    }

    /// 화면이 바뀐 뒤 저장하기까지 모으는 시간
    static var saveDelay = 1.0

    /// 지금 화면을 지금 공간에 적고 파일에 저장한다 (끌 때, 작업 공간을 바꿀 때, 모아 둔 변화를 쓸 때)
    func saveNow() {
        saveTimer?.invalidate()
        saveTimer = nil
        store.follow(panes.screen)
        guard persists else { return }
        if let why = store.save() {
            if !saveFailed { panes.active.toast.show("화면을 저장하지 못했어요: \(why)", sticky: true) }
            saveFailed = true
        } else {
            saveFailed = false
        }
    }

    /// 확인용: 저장을 기다리는 중인지
    var debugSavePending: Bool { saveTimer != nil }

    override func showWindow(_ sender: Any?) {
        super.showWindow(sender)
        placeSidebar()
        panes.active.focus()
    }

    /// 사이드바를 기억한 너비로 놓는다 (창을 띄울 때). 그 뒤의 너비 변화는 사용자가 끈 것으로 읽는다
    func placeSidebar() {
        split.splitView.setPosition(sideWidth, ofDividerAt: 0)
        sideReady = true
    }

    /// 사이드바를 끌어 너비를 바꿨다: 세션에 적고 다른 화면 변화처럼 1초 모아 저장한다.
    /// 처음 너비를 놓기 전의 자리 잡기, 접은 동안, 창 크기를 바꾸는 동안(좁아진 창에 밀려 줄어든 것)은 적지 않는다
    private func sidebarResized() {
        guard sideReady, window?.inLiveResize != true, let side = split.splitViewItems.first, !side.isCollapsed else { return }
        let width = side.viewController.view.frame.width.rounded()
        guard width >= Tok.sidebarRange.0, width <= Tok.sidebarRange.1, abs(width - sideWidth) >= 1 else { return }
        sideWidth = width
        store.setSideWidth(width)
        screenChanged()
    }

    /// 확인용: 사이드바가 지금 화면에서 차지하는 너비
    var debugSidebarWidth: CGFloat { split.splitViewItems.first?.viewController.view.frame.width ?? 0 }

    // ── 화면 맞추기 ──

    private func syncChrome() {
        let p = panes.active
        window?.title = p.tab.title
        // 제목을 ⌘-누르면 위 폴더들이 메뉴로 뜬다 (맥의 관례). 압축 파일 안은 디스크의 경로가 아니라 뺀다
        window?.representedURL = p.inArchive ? nil : URL(fileURLWithPath: p.tab.path)
        backItem?.isEnabled = p.canGoBack
        forwardItem?.isEnabled = p.canGoForward
        layoutItem?.image = NSImage(systemSymbolName: panes.layout.symbol, accessibilityDescription: "화면 나누기")
        sidebar.currentPath = p.tab.path
        search.folderChanged()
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

    /// 사이드바 설정을 바꾸고 바로 저장한다 (설정 창이 부른다). 구역 순서가 바뀌면 사이드바를 다시 그린다
    func setSide(_ which: WorkspaceStore.Side, _ on: Bool) {
        guard store.setSide(which, on) else { return }
        if which == .commonFirst { syncWorkspaces() }
        if which == .card { panes.cardOn = on }
        saveNow()
        onSideChange?()
    }

    /// 테마나 날짜 꼴을 바꾸고 바로 저장한다 (설정 창이 부른다)
    func setLook(_ which: WorkspaceStore.Look, _ value: Int) {
        guard store.setLook(which, value) else { return }
        applyLook()
        saveNow()
    }

    /// 세션의 테마와 날짜 꼴을 화면에 건다 (켤 때와 바꿀 때). 테마는 앱 전체(설정 창·메뉴 포함)에 건다
    func applyLook() {
        let theme = store.look(.theme)
        NSApp.appearance = theme == 1 ? NSAppearance(named: .aqua) : theme == 2 ? NSAppearance(named: .darkAqua) : nil
        let full = store.look(.dates) == 1
        guard full != Fmt.fullDates else { return }
        Fmt.fullDates = full
        // 보이는 날짜를 새 꼴로 다시 그린다
        panes.panes.forEach { $0.redrawRows() }
        search.redraw()
    }

    /// 강조 색이 바뀌었다: 창 안을 모두 다시 그린다 (색은 그릴 때 읽는다)
    func redrawAll() {
        func walk(_ v: NSView) {
            v.needsDisplay = true
            v.subviews.forEach(walk)
        }
        if let v = window?.contentView { walk(v) }
        panes.panes.forEach { $0.redrawRows() }
        search.redraw()
    }

    /// 세션의 설정이 바뀌었다 (설정 창이 열려 있으면 따라온다)
    var onSideChange: (() -> Void)?

    /// 보기 › 미리 보기 카드: 켜고 끈다 (설정 창의 것과 같은 값)
    @objc func toggleCard(_ sender: Any?) { setSide(.card, !store.side(.card)) }

    /// 사이드바 줄을 누르거나 Return으로 연다 (Windows와 같은 규칙, 같은 설정): 그 폴더가 이미 탭에 열려 있으면(설정) 새로 열지 않고
    /// 그 탭으로 가고, 아니면 설정에 따라 새 탭이나 지금 탭에서 연다. flip(⌘를 누른 채)이면 반대로. 파일은 그냥 연다.
    /// 우클릭 메뉴의 '열기'(지금 탭)와 '새 탭에서 열기'는 여기를 거치지 않는다
    private func openFromSidebar(_ path: String, flip: Bool) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir) else { NSSound.beep(); return }
        guard dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) else {
            NSWorkspace.shared.open(URL(fileURLWithPath: path))
            return
        }
        if store.side(.reuseTab), panes.showTab(at: path) {
            panes.active.focus()
            return
        }
        if store.side(.newTab) != flip { panes.active.newTab(path: path) } else { panes.active.go(path) }
        panes.active.focus()
    }

    /// 사이드바 우클릭 › 새 탭에서 열기: 폴더는 지금 칸의 새 탭으로, 파일은 그냥 연다
    private func openInNewTab(_ path: String) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir) else { NSSound.beep(); return }
        if dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) {
            panes.active.newTab(path: path)
        } else {
            NSWorkspace.shared.open(URL(fileURLWithPath: path))
        }
    }

    /// 바깥(Dock 아이콘에 놓기, Finder의 다음으로 열기, `open -a`)에서 넘어온 경로를 연다 (Windows의 open_external과 같다):
    /// 폴더는 지금 칸의 새 탭으로, 파일은 그 폴더를 새 탭으로 열고 그 파일을 고른다 (한 폴더의 파일이 여럿이면 탭 하나에 첫 파일). 없으면 알린다.
    /// 명령 메뉴가 덮고 있으면 닫는다: 새 탭이 그 뒤에 가려지지 않게 (Windows가 설정 화면을 닫는 것과 같다)
    func openExternal(_ paths: [String]) {
        guard !paths.isEmpty else { return }
        if let w = window, w.isMiniaturized { w.deminiaturize(nil) }
        if commands.isOpen { commands.close() }
        panes.active.endRename()
        var parents = Set<String>()
        for raw in paths {
            let path = URL(fileURLWithPath: raw).standardized.path
            var dir: ObjCBool = false
            if FileManager.default.fileExists(atPath: path, isDirectory: &dir), !dir.boolValue || Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) {
                guard parents.insert((path as NSString).deletingLastPathComponent).inserted else { continue }
            }
            openPlace(path, .newTab)
        }
    }

    /// 공간 i로 바꾼다: 떠나는 공간에 지금 화면을 적어 두고, 고른 공간의 화면(칸 나누기·칸·탭)을 연다.
    /// 숨김 항목 보기는 작업 공간과 상관없어 그대로 둔다 (예전 시제품·Windows와 같다)
    func switchWorkspace(_ i: Int) {
        sidebar.endWorkspaceRename(commit: true)
        store.follow(panes.screen)
        guard store.switchTo(i) else { return }
        openCurrentWorkspace()
    }

    /// 지금 공간에 적힌 화면을 열고 저장한다 (공간을 바꾸거나 만들거나 지운 뒤)
    private func openCurrentWorkspace() {
        panes.onScreenChange = nil
        panes.show(store.screen(store.current), keepHidden: true)
        panes.onScreenChange = { [weak self] in self?.screenChanged() }
        syncWorkspaces()
        syncChrome()
        panes.active.focus()
        saveNow()
    }

    // ── 명령 메뉴 (⌘K) ──

    @objc func showCommands(_ sender: Any?) { commands.toggle(in: window) }

    /// 판을 열 때 메뉴 막대에서 모아 둔, 지금 쓸 수 있는 명령
    private var menuCommands: [CommandItem] = []
    /// 명령 메뉴에서 최근에 쓴 명령의 이름들 (최근 것이 앞). 앱이 켜 있는 동안만 기억한다 (저장 형식에 자리가 없다)
    private(set) var usedCommands: [String] = []

    /// 명령 메뉴의 줄: 친 글자가 경로면 그 경로 → 열린 탭 → 고정한 곳 → 즐겨찾기 → 최근 위치 → 다른 작업 공간 → 명령 → 디스크에서 찾기.
    /// 맞추기와 순서는 공용 규칙(CommandList.pick)
    func commandItems(_ typed: String) -> [CommandItem] {
        let text = typed.trimmingCharacters(in: .whitespaces)
        var all: [CommandItem] = []
        if CommandMatch.looksLikePath(text) {
            all.append(CommandItem(group: .path, symbol: "arrow.right", label: text, kind: .goPath(text)))
        }
        // 보이는 칸의 탭만: 접힌 칸의 탭으로 가면 화면에 없는 칸이 지금 칸이 된다
        let split = panes.shown.count > 1
        for (pi, p) in panes.shown.enumerated() {
            for (ti, t) in p.tabs.enumerated() {
                // 칸의 마지막 탭은 닫지 못한다
                all.append(CommandItem(group: .tab, symbol: "square.on.square", label: t.title, sub: Fmt.displayPath(t.path),
                                       keys: split ? "\(pi + 1)번 칸" : "", kind: .tab(pane: pi, tab: ti), remove: p.tabs.count > 1 ? "탭 닫기" : nil))
            }
        }
        func place(_ group: CommandItem.Group, _ symbol: String, _ s: SideItem) -> CommandItem {
            let leaf = (s.path as NSString).lastPathComponent
            // 따로 붙인 이름이 없으면 사이드바처럼 맥의 표시 이름으로
            let label = s.name == leaf || s.name.isEmpty ? Fmt.displayName(s.path) : s.name
            return CommandItem(group: group, symbol: symbol, label: label, sub: Fmt.displayPath((s.path as NSString).deletingLastPathComponent),
                               kind: .place(path: s.path, isDir: s.isDir), alias: leaf, remove: group == .pin ? "고정 풀기" : "즐겨찾기에서 빼기")
        }
        if workspaces.indices.contains(currentWorkspace) {
            all += workspaces[currentWorkspace].pins.filter { !$0.isGroup }.map { place(.pin, "pin", $0) }
        }
        let favs = Core.favorites()?.filter { !$0.isGroup }
            ?? SidebarViewController.defaultFavorites().map { SideItem(name: $0.title, path: $0.path, isDir: true, isGroup: false, collapsed: false) }
        all += favs.map { place(.favorite, "star", $0) }
        let recent = store.recent
        for path in text.isEmpty ? Array(recent.prefix(CommandList.recentShown)) : recent {
            all.append(CommandItem(group: .recent, symbol: "clock", label: Fmt.displayName(path),
                                   sub: Fmt.displayPath((path as NSString).deletingLastPathComponent), kind: .recent(path), alias: (path as NSString).lastPathComponent,
                                   remove: "최근 위치에서 빼기"))
        }
        for (i, w) in workspaces.enumerated() where i != currentWorkspace {
            all.append(CommandItem(group: .workspace, symbol: "square.stack", label: w.name, keys: i < 9 ? "⌃\(i + 1)" : "", kind: .workspace(i)))
        }
        all += menuCommands
        // 마지막 줄: 찾기(⌘F)에서 디스크 전체로 (경로를 친 것이 아닐 때)
        if !text.isEmpty, !CommandMatch.looksLikePath(text) {
            all.append(CommandItem(group: .search, symbol: "magnifyingglass", label: "디스크에서 ‘\(text)’ 찾기", keys: "⌘F", kind: .searchDisk(text)))
        }
        return CommandList.pick(all, typed: text, used: usedCommands)
    }

    /// 명령 메뉴의 줄에서 바로 치운다 (⌘⌫, 고른 줄의 ×): 탭은 닫고, 고정한 곳은 풀고, 즐겨찾기·최근 위치에서는 뺀다. 묻지 않는다
    func removeCommandRow(_ item: CommandItem) {
        switch item.kind {
        case .tab(let pi, let ti):
            guard panes.shown.indices.contains(pi) else { return }
            panes.shown[pi].closeTab(ti)
        case .place(let path, let isDir):
            if item.group == .pin { togglePins([(path, isDir)]) } else { removeFavorite(path) }
        case .recent(let path):
            store.forgetRecent(path)
            saveNow()
        default:
            break
        }
    }

    /// 명령 메뉴에서 고른 줄을 연다. place: 지금 칸(Return), 옆 칸(⌥Return), 새 탭(⌘Return)
    func runCommand(_ item: CommandItem, _ place: CommandOpen) {
        switch item.kind {
        case .tab(let pi, let ti):
            guard panes.shown.indices.contains(pi) else { return }
            let p = panes.shown[pi]
            panes.paneDidActivate(p)
            p.selectTab(ti)
            p.focus()
        case .place(let path, _):
            openPlace(path, place)
        case .recent(let path):
            // 없어진 폴더는 최근 위치에서도 뺀다
            if !FileManager.default.fileExists(atPath: path) { store.forgetRecent(path) }
            openPlace(path, place)
        case .goPath(let text):
            // 공유 주소(smb:// 따위)는 맥이 연결해서 연다
            if text.contains("://") {
                if let url = URL(string: text) ?? text.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed).flatMap(URL.init(string:)) { openURL(url) }
                return
            }
            openPlace(((text as NSString).expandingTildeInPath as NSString).standardizingPath, place)
        case .workspace(let i):
            switchWorkspace(i)
        case .command(let menuItem):
            usedCommands = CommandList.note(used: usedCommands, item.label)
            // 판이 닫혀 키보드가 칸으로 돌아온 뒤에 보낸다 (메뉴에서 고른 것과 같다)
            if let action = menuItem.action, let target = CommandList.receiver(of: menuItem, in: window) { NSApp.sendAction(action, to: target, from: menuItem) }
        case .searchDisk(let text):
            search.open(with: text)
        }
    }

    /// 맥에 주소를 맡겨 연다 (시험은 가짜로 바꾼다)
    var openURL: (URL) -> Void = { NSWorkspace.shared.open($0) }

    /// 그 경로를 칸에서 연다: 폴더는 들어가고, 파일(앱 같은 패키지 포함)은 그 폴더에서 고른다. 없으면 알린다
    private func openPlace(_ path: String, _ place: CommandOpen) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir) else {
            panes.active.toast.show("‘\(Fmt.displayPath(path))’을(를) 찾을 수 없어요", sticky: true)
            return
        }
        let folder = dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased())
        let parent = (path as NSString).deletingLastPathComponent, name = (path as NSString).lastPathComponent
        // 옆 칸: 칸이 하나뿐이면 새 탭으로
        var target = panes.active
        var asTab = place == .newTab
        if place == .other {
            if panes.shown.count > 1 {
                target = panes.shown[(panes.activeIndex + 1) % panes.shown.count]
                panes.paneDidActivate(target)
            } else {
                asTab = true
            }
        }
        if asTab { target.newTab(path: folder ? path : parent) }
        if folder {
            if !asTab { target.go(path) }
        } else {
            target.go(parent, select: name)
        }
        target.focus()
    }

    // ── 찾기 ──

    /// 결과 자리를 보이거나 감춘다. 사이드바가 접혀 있으면 편다. 닫으면 키보드를 지금 칸으로
    private func showSearch(_ on: Bool) {
        if on, let side = split.splitViewItems.first, side.isCollapsed { side.animator().isCollapsed = false }
        sidebar.showSearch(on)
        // 닫으면 키보드를 지금 칸으로 돌려준다
        if !on { panes.active.focus() }
    }

    /// 찾은 것을 지금 칸에서 연다: 폴더는 들어가고, 파일(앱 같은 패키지 포함)은 그 폴더에서 고른다. 키보드는 입력 칸에 남는다
    private func reveal(_ hit: SearchHit) {
        let p = panes.active
        if hit.isFolder { p.go(hit.path) } else { p.go(hit.parent, select: hit.name) }
    }

    /// 파일 자체를 연다 (⌘Return, 두 번 누르기). 폴더는 칸에서 들어간다
    private func openItem(_ hit: SearchHit) {
        if hit.isFolder { reveal(hit); return }
        PaneViewController.openFiles([URL(fileURLWithPath: hit.path)])
    }

    var workspaceNames: [(String, String)] { workspaces.map { ($0.name, $0.color) } }
    var workspaceList: [WorkspaceInfo] { workspaces }

    var currentWorkspaceIndex: Int { currentWorkspace }

    /// 확인용: 시험용 공간을 지금 화면으로 하나 더하고(지금 공간은 그대로) 뺀다
    func debugAddWorkspace() {
        store.follow(panes.screen)
        let here = store.current
        store.add(title: "시험")
        _ = store.switchTo(here)
        syncWorkspaces()
    }
    func debugRemoveLastWorkspace() {
        if store.count > 1 && store.current < store.count - 1 { store.remove(store.count - 1) }
        syncWorkspaces()
    }

    // ── 도구 막대 ──

    private static let navID = NSToolbarItem.Identifier("nav")
    private static let layoutID = NSToolbarItem.Identifier("layout")
    private static let searchID = NSToolbarItem.Identifier("search")
    private static let newFolderID = NSToolbarItem.Identifier("newFolder")

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [.sidebarTrackingSeparator, Self.navID, .flexibleSpace, Self.newFolderID, Self.layoutID, Self.searchID]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar) + [.toggleSidebar, .space]
    }

    /// 시스템 단추 하나: 아이콘만, 이름과 단축키는 이름표로 (`뒤로  ⌘[`)
    private func toolbarButton(_ id: String, symbol: String, name: String, key: String, action: Selector) -> NSToolbarItem {
        let item = NSToolbarItem(itemIdentifier: .init(id))
        item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: name)
        item.label = name
        item.paletteLabel = name
        item.toolTip = "\(name)  \(key)"
        item.isBordered = true
        item.target = self
        item.action = action
        item.autovalidates = false  // 켜고 끄기는 syncChrome이 한다
        return item
    }

    /// 화면 나누기 메뉴 (도구 막대 단추가 편다). 체크는 validateMenuItem이 한다
    private func layoutMenu() -> NSMenu {
        let menu = NSMenu()
        for l in PaneLayout.allCases {
            let item = NSMenuItem(title: l.name, action: #selector(setLayout(_:)), keyEquivalent: "\(l.rawValue)")
            item.keyEquivalentModifierMask = [.option, .command]
            item.tag = l.rawValue
            item.target = self
            item.image = .symbol(l.symbol, l.name, size: 14)
            menu.addItem(item)
        }
        return menu
    }

    /// `flag`가 false면 사용자화 판에 보일 견본이다 (막대에 들어간 것만 기억한다)
    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier, willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
        switch id {
        case Self.navID:
            let group = NSToolbarItemGroup(itemIdentifier: id)
            let b = toolbarButton("back", symbol: "chevron.left", name: "뒤로", key: "⌘[", action: #selector(goBack(_:)))
            let f = toolbarButton("forward", symbol: "chevron.right", name: "앞으로", key: "⌘]", action: #selector(goForward(_:)))
            group.subitems = [b, f]
            group.label = "뒤로/앞으로"
            group.paletteLabel = "뒤로/앞으로"
            group.isNavigational = true
            if flag {
                backItem = b
                forwardItem = f
                b.isEnabled = !panes.panes.isEmpty && panes.active.canGoBack
                f.isEnabled = !panes.panes.isEmpty && panes.active.canGoForward
            }
            return group
        case Self.layoutID:
            let item = NSMenuToolbarItem(itemIdentifier: id)
            item.image = NSImage(systemSymbolName: panes.layout.symbol, accessibilityDescription: "화면 나누기")
            item.label = "화면 나누기"
            item.paletteLabel = "화면 나누기"
            item.toolTip = "화면 나누기  ⌥⌘1~5"
            item.isBordered = true
            item.showsIndicator = false
            item.menu = layoutMenu()
            if flag { layoutItem = item }
            return item
        case Self.newFolderID:
            let item = toolbarButton(id.rawValue, symbol: "folder.badge.plus", name: "새 폴더", key: "⇧⌘N", action: #selector(newFolder(_:)))
            // 지금 칸에 따라 켜고 끈다 (메뉴의 새 폴더와 같은 규칙: validateToolbarItem)
            item.autovalidates = true
            return item
        case Self.searchID:
            let item = NSToolbarItem(itemIdentifier: id)
            item.label = "찾기"
            item.paletteLabel = "찾기"
            if flag {
                // 돋보기에서 그 자리로 펼쳐지는 입력 칸 (시스템 찾기 칸은 설명 글자를 넣는 꼴이라 쓰지 않는다)
                item.view = search.box
                let menu = NSMenuItem(title: "찾기", action: #selector(find(_:)), keyEquivalent: "")
                menu.target = self
                item.menuFormRepresentation = menu
            } else {
                item.image = NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: "찾기")
            }
            return item
        default:
            return nil
        }
    }

    /// 확인용: 도구 막대의 새 폴더 단추 (막대에서 뺐어도 볼 수 있게 새로 만든다)
    var debugNewFolderItem: NSToolbarItem? {
        window?.toolbar.flatMap { toolbar($0, itemForItemIdentifier: Self.newFolderID, willBeInsertedIntoToolbar: false) }
    }
    var debugToolbarDefaults: [String] { window?.toolbar.map { toolbarDefaultItemIdentifiers($0).map(\.rawValue) } ?? [] }

    /// 확인용: 도구 막대 단추의 이름표와 켜짐
    var debugToolbar: (backTip: String?, backOn: Bool, forwardTip: String?, layoutTip: String?, layoutMenu: [String], bordered: Bool) {
        (backItem?.toolTip, backItem?.isEnabled ?? false, forwardItem?.toolTip, layoutItem?.toolTip,
         layoutItem?.menu.items.map(\.title) ?? [], [backItem, forwardItem, layoutItem].allSatisfy { $0?.isBordered == true })
    }

    // ── 메뉴 동작 (메뉴 막대에서 응답 사슬로 온다) ──

    @objc func setLayout(_ sender: NSMenuItem) {
        guard let l = PaneLayout(rawValue: sender.tag) else { return }
        panes.setLayout(l)
        syncChrome()
    }

    @objc func newTab(_ sender: Any?) { panes.active.newTab() }

    /// ⌘W: 탭을 닫는다. 칸의 마지막 탭이면 칸이 여럿일 때는 그 칸만 접고, 하나뿐이면 창을 닫는다
    @objc func closeTabOrWindow(_ sender: Any?) {
        if panes.active.tabs.count > 1 {
            panes.active.closeTab()
        } else if panes.layout.count > 1 {
            panes.closeActivePane()
            syncChrome()
        } else {
            window?.performClose(sender)
        }
    }

    @objc func reopenClosedTab(_ sender: Any?) { panes.active.reopenClosedTab() }
    @objc func closeWindow(_ sender: Any?) { window?.performClose(sender) }
    @objc func nextTab(_ sender: Any?) { panes.active.cycleTab(1) }
    @objc func previousTab(_ sender: Any?) { panes.active.cycleTab(-1) }
    @objc func nextPane(_ sender: Any?) { panes.cycle(1) }
    @objc func previousPane(_ sender: Any?) { panes.cycle(-1) }

    // ── 마우스의 옆 단추와 쓸어 넘기기: 뒤로·앞으로 (Windows의 마우스 뒤로·앞으로 단추와 같다) ──

    /// 마우스 아래의 칸 (없으면 지금 칸)
    private func pane(at point: NSPoint?) -> PaneViewController {
        guard let point else { return panes.active }
        return panes.panes.prefix(panes.layout.count).first { $0.view.convert($0.view.bounds, to: nil).contains(point) } ?? panes.active
    }

    /// 옆 단추(3: 뒤로, 4: 앞으로)를 눌렀다. 고치던 이름은 먼저 끝낸다. 처리했으면 true
    @discardableResult
    func sideButton(_ number: Int, at point: NSPoint?) -> Bool {
        // 명령 메뉴가 덮고 있으면 뒤의 칸을 몰래 옮기지 않는다 (Windows와 같다)
        guard number == 3 || number == 4, window?.attachedSheet == nil, !commands.isOpen else { return false }
        let p = pane(at: point)
        p.endRename()
        if number == 3 { p.goBack() } else { p.goForward() }
        return true
    }

    override func otherMouseUp(with event: NSEvent) {
        if !sideButton(event.buttonNumber, at: event.locationInWindow) { super.otherMouseUp(with: event) }
    }

    /// 세 손가락으로 옆으로 쓸기 (맥 설정에서 켜 둔 경우에 온다): 오른쪽으로 쓸면 뒤로
    override func swipe(with event: NSEvent) {
        guard event.deltaX != 0 else { return super.swipe(with: event) }
        sideButton(event.deltaX > 0 ? 3 : 4, at: event.locationInWindow)
    }

    @objc func goBack(_ sender: Any?) { panes.active.goBack() }
    @objc func goForward(_ sender: Any?) { panes.active.goForward() }
    @objc func goUp(_ sender: Any?) { panes.active.goUp() }
    @objc func openSelection(_ sender: Any?) { panes.active.openSelection() }
    @objc func quickLook(_ sender: Any?) { panes.active.toggleQuickLook() }
    @objc func reloadFolder(_ sender: Any?) { panes.active.reload() }
    @objc func newFolder(_ sender: Any?) { panes.active.newFolder() }
    @objc func renameSelection(_ sender: Any?) { panes.active.renameSelection() }
    @objc func moveToTrash(_ sender: Any?) { panes.active.trashSelection() }

    /// 확인용: 사이드바의 고정한 곳을 시험 줄로 바꾼다 (nil이면 지금 작업 공간의 것으로 되돌린다)
    func debugSetPins(_ pins: [SideItem]?) {
        let own = workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].pins : []
        sidebar.reload(pins: pins ?? own, favorites: Core.favorites())
    }
    @objc func duplicateSelection(_ sender: Any?) { panes.active.duplicateSelection() }
    /// 편집 › 경로 복사 ⌥⌘C: 고른 것(없으면 지금 폴더)의 경로를 글자로 담는다
    @objc func copyPaths(_ sender: Any?) {
        // 찾는 중(키보드가 찾기 입력 칸에)이면 고른 결과의 경로를 담는다
        if search.isOpen, search.box.isEditing, search.copyPickedPaths() { return }
        panes.active.copyPaths()
    }
    /// 파일 › 맨 위에 고정: 고른 것을 이 폴더의 목록 맨 위에 둔다 (모두 고정돼 있으면 푼다)
    @objc func toggleTop(_ sender: Any?) { panes.active.toggleTop() }

    /// 보기 › 정렬 기준 (아이콘·간단히 보기에는 열 머리가 없다). 같은 기준을 다시 고르면 차례를 뒤집는다 (열 머리와 같다)
    @objc func sortBy(_ sender: NSMenuItem) {
        guard let key = SortKey(rawValue: UInt8(sender.tag)) else { return }
        panes.active.sort(by: key)
    }

    /// 정렬 기준 › 오름차순·내림차순 (tag 1이 내림차순): 기준은 그대로 두고 차례만 고른다
    @objc func sortDirection(_ sender: NSMenuItem) { panes.active.setSort(desc: sender.tag == 1) }

    /// 보기 › 분류 방법: 목록을 묶음으로 나눈다 (묶음 안의 차례는 정렬 기준이 정한다)
    @objc func groupBy(_ sender: NSMenuItem) {
        guard let key = GroupKey(rawValue: UInt8(sender.tag)) else { return }
        panes.active.setGroup(key)
    }

    /// 분류 방법 메뉴 (메뉴 막대의 보기, 목록 빈 곳의 우클릭)
    static func groupMenu(target: AnyObject?) -> NSMenu {
        let menu = NSMenu(title: "분류 방법")
        for (title, key) in GroupKey.menu {
            let item = NSMenuItem(title: title, action: #selector(groupBy(_:)), keyEquivalent: "")
            item.tag = Int(key.rawValue)
            item.target = target
            menu.addItem(item)
            if key == .none { menu.addItem(.separator()) }
        }
        return menu
    }

    /// 정렬 기준 메뉴 (메뉴 막대의 보기, 목록 빈 곳의 우클릭). target이 nil이면 이 창이 응답 사슬에서 받는다
    static func sortMenu(target: AnyObject?) -> NSMenu {
        let menu = NSMenu(title: "정렬 기준")
        func add(_ title: String, _ action: Selector, tag: Int) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.tag = tag
            item.target = target
            menu.addItem(item)
        }
        for (title, key) in SortKey.menu { add(title, #selector(sortBy(_:)), tag: Int(key.rawValue)) }
        menu.addItem(.separator())
        add("오름차순", #selector(sortDirection(_:)), tag: 0)
        add("내림차순", #selector(sortDirection(_:)), tag: 1)
        return menu
    }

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

    @objc func toggleHidden(_ sender: Any?) { panes.setShowHidden(!showHidden) }

    @objc func pickWorkspace(_ sender: NSMenuItem) { switchWorkspace(sender.tag) }

    @objc func find(_ sender: Any?) { search.open() }
    /// ⌥⌘F: 지금 폴더에서만 찾는다 (다시 누르면 전체로)
    @objc func findHere(_ sender: Any?) { search.openNarrowed() }
    /// ⇧⌘F: 지금 칸의 목록을 이름으로 거른다 (하위 폴더는 보지 않는다)
    @objc func filterHere(_ sender: Any?) { panes.active.beginFilter() }
    @objc func typePath(_ sender: Any?) { panes.active.beginAddress() }

    /// Esc가 칸에서 올라오면: 진행을 보이고 있는 파일 작업이 있으면 그만두고, 아니면 찾기가 열려 있으면 닫는다
    override func cancelOperation(_ sender: Any?) {
        if commands.isOpen { commands.close(); return }
        if panes.panes.contains(where: { $0.cancelFileOp() }) { return }
        if panes.active.clearFilter() { return }
        if search.isOpen { search.close() }
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        let p = panes.active
        switch item.action {
        case #selector(goBack(_:)): return p.canGoBack
        case #selector(findHere(_:)):
            item.state = search.isOpen && search.narrowed ? .on : .off
            return true
        case #selector(goForward(_:)): return p.canGoForward
        case #selector(goUp(_:)): return p.canGoUp
        case #selector(openSelection(_:)), #selector(quickLook(_:)): return !p.selectedItems.isEmpty
        // 압축 파일 안에서는 눌러 볼 수 있게 두고, 누르면 읽기만 한다고 알린다
        case #selector(newFolder(_:)): return p.canChangeFiles || p.inArchive
        case #selector(renameSelection(_:)): return (p.canChangeFiles || p.inArchive) && p.selectedItems.count == 1
        case #selector(moveToTrash(_:)), #selector(duplicateSelection(_:)): return (p.canChangeFiles || p.inArchive) && !p.selectedItems.isEmpty
        case #selector(setViewStop(_:)):
            item.state = p.tab.stop.rawValue == item.tag ? .on : .off
            return true
        case #selector(viewIcons(_:)):
            item.state = p.tab.stop.isIcons ? .on : .off
            return true
        case #selector(toggleHidden(_:)):
            item.state = showHidden ? .on : .off
            return true
        case #selector(nextTab(_:)), #selector(previousTab(_:)): return p.tabs.count > 1
        case #selector(nextPane(_:)), #selector(previousPane(_:)): return panes.layout.count > 1
        case #selector(closeTabOrWindow(_:)):
            item.title = p.tabs.count == 1 && panes.layout.count > 1 ? "칸 닫기" : "탭 닫기"
            return true
        case #selector(setLayout(_:)):
            item.state = panes.layout.rawValue == item.tag ? .on : .off
            return true
        case #selector(sortBy(_:)):
            item.state = Int(p.tab.sort.key.rawValue) == item.tag ? .on : .off
            return true
        case #selector(groupBy(_:)):
            item.state = Int(p.tab.sort.group.rawValue) == item.tag ? .on : .off
            return true
        case #selector(sortDirection(_:)):
            item.state = p.tab.sort.desc == (item.tag == 1) ? .on : .off
            return true
        case #selector(pickWorkspace(_:)):
            item.state = item.tag == currentWorkspace ? .on : .off
            return workspaces.indices.contains(item.tag)
        case #selector(deleteWorkspace(_:)): return store.count > 1
        case #selector(reopenClosedTab(_:)): return p.canReopenTab
        case #selector(togglePin(_:)):
            item.title = pinTitle
            return true
        case #selector(toggleCard(_:)):
            item.state = store.side(.card) ? .on : .off
            return true
        case #selector(toggleTop(_:)):
            item.title = p.topTitle
            return p.topState != nil
        default: return true
        }
    }
}

extension MainWindowController: NSToolbarItemValidation {
    /// 스스로 켜고 끄는 도구 막대 단추 (새 폴더): 메뉴의 같은 항목과 같은 규칙
    func validateToolbarItem(_ item: NSToolbarItem) -> Bool {
        let p = panes.active
        switch item.action {
        case #selector(newFolder(_:)): return p.canChangeFiles || p.inArchive
        default: return true
        }
    }
}
