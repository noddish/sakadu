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

    /// 화면 나누기 그림 (Windows와 같은 모양. Icons.layout)
    var art: NSImage { Icons.layout(saved, label: name) }
}

/// 칸들이 놓이는 바탕: 회색 창 바탕 위에 칸 카드 (Windows와 같다: 칸 배치 ui::pane_rects, 사이·바깥 8).
/// 칸 사이 틈을 끌면 나눔 자리가 바뀐다. 칸의 그림자는 여기서 칸 아래에 그린다
final class PanesHost: NSView {
    weak var owner: PanesController?
    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        Pal.window.setFill()
        dirtyRect.fill()
        owner?.drawShadows()
    }

    override func resetCursorRects() {
        guard let o = owner else { return }
        let s = o.gaps
        if let v = s.vertical { addCursorRect(v, cursor: .resizeLeftRight) }
        if let h = s.horizontal { addCursorRect(h, cursor: .resizeUpDown) }
    }

    override func mouseDown(with event: NSEvent) {
        if owner?.beginSplitDrag(at: convert(event.locationInWindow, from: nil)) != true { super.mouseDown(with: event) }
    }

    override func mouseDragged(with event: NSEvent) {
        owner?.splitDragged(to: convert(event.locationInWindow, from: nil))
    }

    override func mouseUp(with event: NSEvent) {
        owner?.endSplitDrag()
    }
}

final class PanesController: NSViewController, PaneDelegate {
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
    /// 설정의 기본 보기 (#177): 저장된 값도 이어받을 칸도 없는 새 칸이 쓴다
    var defaultLook = PaneLook()
    private var host: PanesHost { view as! PanesHost }

    /// 모든 칸(접어 둔 칸 포함)의 모든 탭에 같은 정렬·보기·트리를 건다 (#177: 새 Workspace, 모든 칸에 적용). 바뀐 칸이 있었으면 true
    @discardableResult
    func setLookEverywhere(_ l: PaneLook) -> Bool {
        panes.reduce(false) { $1.setLook(l) || $0 }
    }
    /// 옆 칸 미리 보기 카드: 지금 칸에서 미리 볼 수 있는 파일 하나를 고르면 다른 칸의 오른쪽 아래에 뜬다
    let card = PreviewCardView()
    /// 모든 칸의 모든 탭이 연 폴더를 감시한다 (숨은 탭은 바뀌었다고만 적어 두고, 고를 때 다시 읽는다)
    private(set) lazy var watch: FolderWatch? = FolderWatch { [weak self] dir in
        DispatchQueue.main.async { self?.panes.forEach { $0.folderChanged(dir) } }
    }

    var active: PaneViewController { panes[activeIndex] }

    /// 창 위 작업 막대 (칸 카드들 위의 52 줄: 칸 나누기, 새 폴더·숨김 항목, 찾기)
    let workbar = Workbar()
    /// 끄는 탭 (TabDrag.swift): 떠서 마우스를 따라오는 카드와 끄는 동안의 값
    let tabCard = TabCardView()
    var tabDrag: TabDragState?
    /// 탭을 끄는 동안 Esc를 받는 감시 (끝나면 뗀다)
    var tabDragKeys: Any?
    /// 탭을 사이드바에 놓기 (Windows #181): 창 좌표의 놓을 자리, 그 자리 보이기, 놓기 (메인 창이 준다)
    var sideTabDrop: ((NSPoint) -> SidebarViewController.TabDrop?)?
    var showSideTabDrop: ((SidebarViewController.TabDrop?) -> Void)?
    var dropTabsOnSide: ((SidebarViewController.TabDrop, [String]) -> Void)?

    override func loadView() {
        let root = PanesHost()
        root.owner = self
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
        previewPane.isHidden = true
        previewPane.onPinChange = { [weak self] in
            self?.updateCard()
            self?.onScreenChange?()
        }
        previewPane.onOpen = { [weak self] item in
            guard let self else { return }
            if item.isFolder {
                self.active.go(item.path)
                self.active.focus()
            } else {
                PaneViewController.openFiles([item.url])
            }
        }
        root.addSubview(previewPane)
        root.addSubview(card)
        root.addSubview(workbar)
        view = root
    }

    override func viewDidLayout() {
        super.viewDidLayout()
        placePanes()
    }

    func paneDidSelect(_ pane: PaneViewController) {
        guard pane === active else { return }
        updateCard()
        // 목록을 다 읽은 뒤에도 온다: 새 폴더를 쓸 수 있는지가 그때 정해진다
        syncWorkbar()
    }

    /// 작업 막대의 상태: 칸 나누기 그림, 새 폴더(메뉴의 새 폴더와 같은 규칙. 압축 파일 안에서도 켜 두고 누르면 "읽기만 해요"라고 알린다), 숨김 항목
    func syncWorkbar() {
        workbar.setLayout(layout)
        workbar.newFolderButton.isEnabled = active.canChangeFiles || active.inArchive
        workbar.setHidden(showHidden)
    }

    /// 오른쪽 미리 보기 창 (⌥P. Windows Alt+P): 칸들 오른쪽 끝. 열려 있으면 카드는 뜨지 않는다
    let previewPane = PreviewPaneView()
    var previewOpen = false {
        didSet {
            guard previewOpen != oldValue else { return }
            previewPane.isHidden = !previewOpen
            if !previewOpen { previewPane.restorePin(nil); previewPane.show(nil) }
            placePanes()
        }
    }
    /// 찾기에서 고르고 있는 결과 (찾기가 열려 있으면 칸의 선택보다 먼저)
    var searchPick: (() -> SearchHit?)?

    /// 미리 보기 창을 지금 선택에 맞춘다: 고정했으면 고정한 파일 (없어졌으면 고정을 풀고 선택으로)
    func updatePreview() {
        guard previewOpen, isViewLoaded, panes.indices.contains(activeIndex) else { return }
        if previewPane.pinned {
            if let i = previewPane.pinnedItem() {
                previewPane.show(i)
                return
            }
            onScreenChange?()
        }
        if let hit = searchPick?() {
            previewPane.show(PreviewPaneView.item(at: hit.path))
        } else {
            previewPane.show(active.renaming == nil ? active.leadItem : nil)
        }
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
        guard cardOn, !previewOpen, !p.inArchive, p.renaming == nil else { return nil }
        let chosen = p.selectedItems
        if chosen.count != 1 || chosen[0].path != cardOff { cardOff = nil }
        guard chosen.count == 1, !chosen[0].isDir, chosen[0].path != cardOff, let kind = CardRule.kind(ext: chosen[0].ext) else { return nil }
        return (chosen[0], kind)
    }

    /// 카드를 지금 선택과 칸 자리에 맞춘다: 보일 것이 없거나 놓을 자리가 없으면 숨긴다
    func updateCard() {
        // 칸을 다시 짜는 도중(화면을 불러올 때)에는 지금 칸의 번호가 아직 맞지 않을 수 있다
        guard isViewLoaded, panes.indices.contains(activeIndex) else { return }
        updatePreview()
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
    var screen: ScreenState {
        ScreenState(layout: layout, active: activeIndex, showHidden: showHidden, panes: panes.map(\.screen), split: split,
                    preview: PreviewSpot(on: previewOpen, pin: previewPane.pinPath))
    }

    /// 그 화면으로 연다 (시작할 때, 작업 공간을 바꿀 때). nil이면(처음 켰을 때) 시작 화면 한 칸. 숨김 항목 보기는 keepHidden이면 지금 것을 둔다 (작업 공간과 상관없다)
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
            return makePane(paths: kept.paths, active: kept.active, look: PaneLook(sort: s.sort, stop: s.stop, tree: s.tree), cols: s.cols)
        }
        if panes.isEmpty { panes = [makePane(paths: [PaneTab.startPath], look: defaultLook)] }
        // 적힌 칸이 화면 나누기보다 적으면 첫 칸의 폴더로 채운다
        while panes.count < layout.count { panes.append(makePane(paths: [panes[0].tab.path], look: defaultLook)) }
        activeIndex = min(max(0, state?.active ?? 0), layout.count - 1)
        // 미리 보기 창: 그 화면의 켜고 끄기와 고정한 파일 (Windows와 같다. 없어진 파일이면 고정을 푼다)
        if let p = state?.preview {
            previewOpen = p.on
            previewPane.restorePin(p.on ? p.pin : nil)
        }
        rebuild()
        setActive(activeIndex)
        syncWatch()
    }

    /// 저장된 탭 경로 가운데 지금 열 수 있는 것과, 그에 맞춘 지금 탭 번호. 없어진 폴더는 뺀다 (다 없으면 홈).
    /// Windows의 '내 PC'는 디스크 목록으로 연다. 시작 화면은 시작 화면으로 둔다. 압축 파일 안은 그 압축 파일이 있으면 둔다
    static func usable(_ paths: [String], active: Int) -> (paths: [String], active: Int) {
        var kept: [String] = []
        var at = 0
        for (i, p) in paths.enumerated() {
            var path: String?
            if p == "::computer" {
                path = "/Volumes"
            } else if p == PaneTab.startPath {
                path = p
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

    private func makePane(paths: [String], active: Int = 0, look: PaneLook = PaneLook(), cols: ColWidths? = nil) -> PaneViewController {
        let p = PaneViewController(paths: paths, active: active, look: look, cols: cols)
        p.delegate = self
        p.watch = watch
        p.showHidden = showHidden
        p.linkZones = linkZones
        p.wideCols = wideCols
        p.startData = { [weak self] in self?.startData() ?? StartData() }
        // nil은 '지금 폴더' (설정 ::same)라 시작 화면으로 바꾸지 않는다. 관리자가 없을 때만 시작 화면
        p.newTabPlace = { [weak self] in
            guard let self else { return PaneTab.startPath }
            return self.newTabPlace()
        }
        p.onForgetRecent = { [weak self] in self?.onForgetRecent?($0) }
        p.onTip = { [weak self] in self?.onTip?($0) }
        addChild(p)
        return p
    }

    /// 시작 화면에 보일 것 (메인 창이 모은다)
    var startData: () -> StartData = { StartData() }
    /// ⌘T·+로 여는 새 탭의 자리 (nil이면 지금 탭과 같은 폴더)
    var newTabPlace: () -> String? = { PaneTab.startPath }
    /// 시작 화면의 최근 위치에서 뺐다
    var onForgetRecent: ((String) -> Void)?
    /// 시작 화면의 기능 카드를 눌렀다 / 그 기능을 썼다 (Tips.swift)
    var onTip: ((FeatureTip) -> Void)?
    var onTry: ((FeatureTip) -> Void)?

    /// 시작 화면에 보일 것이 바뀌었다: 시작 화면을 보이는 칸들을 다시 그린다
    func refreshStart() { for p in panes { p.refreshStart() } }

    func setLayout(_ l: PaneLayout) {
        guard l != layout else { return }
        layout = l
        // 화면 나누기가 바뀌면 고른 탭은 풀린다 (#159, Windows와 같다)
        panes.forEach { $0.clearPick() }
        // 나누기를 바꾸면 칸을 같은 크기로 다시 나눈다
        split = .even(l)
        // 칸이 모자라면 지금 칸의 폴더로 새 칸을 만든다. 남는 칸은 버리지 않고 다시 늘릴 때 쓴다
        while panes.count < l.count { panes.append(makePane(paths: [active.tab.path], look: active.look)) }
        if activeIndex >= l.count { activeIndex = 0 }
        rebuild()
        setActive(activeIndex)
        active.focus()
        syncWatch()
        if l.count > 1 { onTry?(.split) }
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

    /// 보이는 칸을 바탕에 올린다 (접어 둔 칸은 내린다). 미리 보기 카드와 끄는 탭은 늘 칸 위에 둔다
    private func rebuild() {
        let shown = Array(panes.prefix(layout.count))
        for p in panes where !shown.contains(where: { $0 === p }) { p.view.removeFromSuperview() }
        for p in shown where p.view.superview !== host {
            p.view.translatesAutoresizingMaskIntoConstraints = true
            host.addSubview(p.view, positioned: .below, relativeTo: card)
        }
        placePanes()
    }

    /// 칸 사이 나눔 자리 (0~1의 비율: x는 세로 줄, y는 가로 줄. 세 칸은 오른쪽 위아래를 나누는 줄. Windows와 같다). 작업 공간마다 저장된다
    private(set) var split = SplitSpot.even(.one)

    /// 저장된 자리 가운데 그 나누기에 쓸 수 있는 것 (범위 안으로)
    static func usable(_ s: SplitSpot?, for layout: PaneLayout) -> SplitSpot {
        guard let s else { return .even(layout) }
        let r = SplitSpot.range
        return SplitSpot(x: min(max(s.x, r.lowerBound), r.upperBound), y: min(max(s.y, r.lowerBound), r.upperBound))
    }

    /// 칸들이 놓이는 자리: 도구 막대 아래에서 양옆·아래 8을 뺀 곳 (Windows의 area)
    /// 칸이 놓이는 곳: 작업 막대(52) 아래, 바깥 8 (Windows와 같다). 사이드바가 내용 위에 떠 있으면 그만큼 비운다.
    /// 레일이 칸 쪽(오른쪽·위·아래)에 있으면 그 띠를 뺀 나머지에서 (Windows의 body)
    var area: CGRect {
        var a = fullArea
        if previewOpen { a.size.width = max(0, a.width - PreviewPaneView.width(in: a.width) - Tok.gap) }
        return a
    }

    /// 칸들과 미리 보기 창이 함께 쓰는 자리
    private var fullArea: CGRect {
        let b = rail == nil ? belowBar : Geom.railStrip(belowBar, edge: railEdge, rest: true)
        return CGRect(x: b.minX + Tok.margin, y: b.minY, width: max(0, b.width - Tok.margin * 2), height: max(0, b.height - Tok.margin))
    }

    /// 미리 보기 창의 자리: 칸 자리의 오른쪽 끝 (Windows preview_rect와 같다)
    var previewRect: CGRect? {
        guard previewOpen else { return nil }
        let a = fullArea
        let w = PreviewPaneView.width(in: a.width)
        return CGRect(x: a.maxX - w, y: a.minY, width: w, height: max(100, a.height))
    }

    /// 작업 막대 아래 전부 (사이드바가 내용 위에 떠 있으면 그만큼 비운다): 레일 띠와 칸들이 나눠 쓴다
    private var belowBar: CGRect {
        let b = host.bounds
        let left = host.safeAreaInsets.left
        return CGRect(x: left, y: Tok.bar, width: max(0, b.width - left), height: max(0, b.height - Tok.bar))
    }

    /// 칸 쪽에 둔 Workspace 레일 (레일 보기이고 변이 오른쪽·위·아래일 때. 왼쪽 레일은 사이드바 안에 있다)
    private(set) weak var rail: NSView?
    private(set) var railEdge: RailEdge = .left

    /// 레일을 칸 쪽의 그 변에 둔다 (nil이면 치운다)
    func placeRail(_ r: NSView?, edge: RailEdge) {
        guard isViewLoaded else { return }
        if let old = rail, old !== r, old.superview === host { old.removeFromSuperview() }
        rail = r
        railEdge = edge
        if let r {
            if r.superview !== host {
                r.removeFromSuperview()
                r.translatesAutoresizingMaskIntoConstraints = true
                host.addSubview(r, positioned: .below, relativeTo: workbar)
            }
        }
        placePanes()
    }

    /// 칸 사이 틈 (세로, 가로)과 두 틈이 만나는 곳 (세 칸·네 칸. 여기를 끌면 두 줄이 함께 움직인다)
    var gaps: (vertical: CGRect?, horizontal: CGRect?, cross: CGRect?) {
        Geom.splitters(area: area, split: CGPoint(x: split.x, y: split.y), layout: layout.saved)
    }

    /// 칸을 나눔 자리대로 놓는다 (공용 계산 ui::pane_rects)
    func placePanes() {
        guard isViewLoaded else { return }
        let a = area
        let rects = Geom.paneRects(area: a, split: CGPoint(x: split.x, y: split.y), layout: layout.saved)
        for (p, r) in zip(panes.prefix(layout.count), rects) where p.view.frame != r { p.view.frame = r }
        if let r = previewRect, previewPane.frame != r { previewPane.frame = r }
        let bar = CGRect(x: 0, y: 0, width: host.bounds.width, height: Tok.bar)
        if workbar.frame != bar { workbar.frame = bar }
        workbar.left = a.minX
        if let rail {
            let r = Geom.railStrip(belowBar, edge: railEdge)
            if rail.frame != r { rail.frame = r }
        }
        host.needsDisplay = true
        host.window?.invalidateCursorRects(for: host)
        updateCard()
        onPlaced?()
    }

    /// 칸을 다시 놓았다 (창 크기가 바뀌었다): 떠 있는 패널 카드가 따라간다
    var onPlaced: (() -> Void)?

    /// 끄는 나눔 줄: 누른 곳과 틈의 왼쪽(위) 끝 사이 (세로 줄은 x, 가로 줄은 y. 만나는 곳이면 둘 다)
    private var splitDrag: (x: CGFloat?, y: CGFloat?)?

    /// 틈을 눌렀으면 끌기를 시작한다 (Windows와 같은 차례: 만나는 곳 → 세로 틈 → 가로 틈)
    func beginSplitDrag(at p: CGPoint) -> Bool {
        let g = gaps
        if let c = g.cross, c.contains(p), let v = g.vertical, let h = g.horizontal {
            splitDrag = (p.x - v.minX, p.y - h.minY)
        } else if let v = g.vertical, v.contains(p) {
            splitDrag = (p.x - v.minX, nil)
        } else if let h = g.horizontal, h.contains(p) {
            splitDrag = (nil, p.y - h.minY)
        } else {
            return false
        }
        return true
    }

    /// 틈의 왼쪽(위) 끝이 오는 자리로 비율을 정한다 (Windows: (x - 왼쪽) / (너비 - 틈), 범위 안으로).
    /// 누른 곳과 틈 끝의 거리를 지켜 누르자마자 틈이 튀지 않게 한다
    func splitDragged(to p: CGPoint) {
        guard let d = splitDrag else { return }
        let a = area
        var now = split
        if let dx = d.x { now.x = Self.ratio(p.x - dx - a.minX, a.width) }
        if let dy = d.y { now.y = Self.ratio(p.y - dy - a.minY, a.height) }
        guard now != split else { return }
        split = now
        placePanes()
        onScreenChange?()
    }

    func endSplitDrag() { splitDrag = nil }

    private static func ratio(_ at: CGFloat, _ length: CGFloat) -> CGFloat {
        let r = SplitSpot.range
        return min(max(at / max(1, length - Tok.gap), r.lowerBound), r.upperBound)
    }

    /// 칸의 그림자 (Windows의 soft_shadow): 칸이 여럿이면 지금 칸만 진하게 떠 있고, 하나면 밝은 테마에서 옅게. 고대비에서는 없다
    func drawShadows() {
        let shown = Array(panes.prefix(layout.count))
        let multi = shown.count > 1
        guard !NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast else { return }
        let dark = host.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        for (i, p) in shown.enumerated() {
            if multi && i == activeIndex {
                Self.softShadow(p.view.frame, depth: Tok.shadowM.depth, strength: Tok.shadowM.strength, dark: dark)
            } else if !multi && !dark {
                Self.softShadow(p.view.frame, depth: Tok.shadowS.depth, strength: Tok.shadowS.strength, dark: false)
            }
        }
        // 미리 보기 창: 밝게에서만 옅은 그림자 (Windows paint_preview와 같다)
        if let r = previewRect, !dark { Self.softShadow(r, depth: 6, strength: 0.06, dark: false) }
    }

    /// 아래로 부드럽게 번지는 그림자: 조금씩 내려가며 커지는 옅은 둥근 사각형 8겹 (ui::soft_shadow와 같은 계산. 위가 0인 좌표)
    static func softShadow(_ r: CGRect, depth: CGFloat, strength: CGFloat, dark: Bool, radius: CGFloat = Tok.rCard) {
        let layers = 8
        let (base, k): ((CGFloat, CGFloat, CGFloat), CGFloat) = dark ? ((0, 0, 0), 2.5) : ((0.06, 0.09, 0.16), 1)
        let ink = NSColor(srgbRed: base.0, green: base.1, blue: base.2, alpha: min(strength * k, 0.7) / CGFloat(layers))
        ink.setFill()
        for i in 1...layers {
            let f = CGFloat(i) / CGFloat(layers)
            let spread = depth * (f * 0.5 - 0.25)
            let dy = depth * f * 0.6
            let s = CGRect(x: r.minX - spread, y: r.minY + dy - spread, width: r.width + spread * 2, height: r.height + spread * 2)
            NSBezierPath(roundedRect: s, xRadius: radius + max(spread, 0), yRadius: radius + max(spread, 0)).fill()
        }
        // 가장자리에 붙은 얇은 그림자 (카드가 바닥에 닿은 곳)
        ink.withAlphaComponent(dark ? 0.25 : 0.05).setFill()
        NSBezierPath(roundedRect: CGRect(x: r.minX - 0.5, y: r.minY + 0.5, width: r.width + 1, height: r.height + 1), xRadius: radius + 0.5, yRadius: radius + 0.5).fill()
    }

    /// 확인용: 나눔 줄을 그 비율 자리로 끈 것처럼 (axis 0 세로 줄, 1 가로 줄: 만나는 곳에서 먼 곳을 잡는다. 2 만나는 곳: 두 줄 모두 r로)
    func debugDragSplit(_ axis: Int, to r: CGFloat) {
        let a = area
        let g = gaps
        let start: CGPoint
        switch axis {
        case 0:
            guard let v = g.vertical else { return }
            start = CGPoint(x: v.midX, y: v.minY + 2)
        case 1:
            guard let h = g.horizontal else { return }
            start = CGPoint(x: h.maxX - 2, y: h.midY)
        default:
            guard let c = g.cross else { return }
            start = CGPoint(x: c.midX, y: c.midY)
        }
        guard beginSplitDrag(at: start), let d = splitDrag else { return }
        splitDragged(to: CGPoint(x: d.x.map { a.minX + r * (a.width - Tok.gap) + $0 } ?? start.x,
                                 y: d.y.map { a.minY + r * (a.height - Tok.gap) + $0 } ?? start.y))
        endSplitDrag()
    }

    /// 확인용: 지금 화면에 놓인 칸에서 읽은 나눔 자리 (나누기에 있는 줄만: 세로 줄 x, 가로 줄 y 차례)
    var debugSplitRatios: [CGFloat] {
        let a = area
        let f = panes.prefix(layout.count).map(\.view.frame)
        guard a.width > Tok.gap, a.height > Tok.gap, !f.isEmpty else { return [] }
        let x = (f[0].maxX - a.minX) / (a.width - Tok.gap)
        let y: CGFloat = switch layout {
        case .three: (f[1].maxY - a.minY) / (a.height - Tok.gap)
        default: (f[0].maxY - a.minY) / (a.height - Tok.gap)
        }
        return switch layout {
        case .one: []
        case .twoH: [x]
        case .twoV: [y]
        case .three, .four: [x, y]
        }
    }

    /// 확인용: 지금 보이는 칸들의 자리 (이 뷰의 좌표, 위가 0)
    var debugPaneFrames: [CGRect] { panes.prefix(layout.count).map(\.view.frame) }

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

    /// 지금 칸 테두리에 섞는 색 (지금 작업 공간의 색). 새로 생기는 칸에도 준다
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
        host.needsDisplay = true  // 그림자는 지금 칸 아래에
        updateCard()
        onChange?()
        onScreenChange?()
    }

    func paneDidActivate(_ pane: PaneViewController) {
        if let i = panes.firstIndex(where: { $0 === pane }), i != activeIndex { setActive(i) }
    }

    func paneDidNavigate(_ pane: PaneViewController) {
        syncWatch()
        // 다녀간 폴더를 최근 위치에 (압축 파일 안은 디스크의 폴더가 아니라 뺀다. 시작 화면은 폴더가 아니다)
        if !pane.inArchive && !pane.tab.isStart { onVisit?(pane.tab.path) }
        if pane === active { onChange?() }
        onScreenChange?()
    }

    func paneDidChangeLook(_ pane: PaneViewController) { onScreenChange?() }

    func paneDidChangeTops(_ pane: PaneViewController, dirs: Set<String>) {
        for p in panes { p.topsChanged(in: dirs) }
    }

    /// 폴더 감시가 알리지 않는 바뀜 (숨김 표시): 그 폴더를 보이는 다른 칸도 다시 읽는다
    func paneDidChangeAttributes(_ pane: PaneViewController, dir: String) {
        for p in panes where p !== pane { p.folderChanged(dir) }
        // 숨긴 칸의 다른 탭도: 지금 탭은 이미 다시 읽었고, 숨은 탭은 들고 있던 목록을 버려 고를 때 다시 읽는다
        pane.forgetBackgroundTabs(showing: dir)
    }

    func paneWillLoad(_ pane: PaneViewController) { syncWatch() }
    func paneDidRead(_ pane: PaneViewController, listing: Listing) { syncWatch(); onListingRead?(listing) }
    /// 칸이 폴더를 읽었다 (사이드바 폴더 트리가 고친다)
    var onListingRead: ((Listing) -> Void)?
    func paneDidLink(_ pane: PaneViewController, folder: String, members: [String]) { onLinked?(folder, members) }
    func paneWantsLinkSettings(_ pane: PaneViewController) { onLinkSettings?() }
    func paneDidTry(_ pane: PaneViewController, _ tip: FeatureTip) { onTry?(tip) }
    /// 칸의 우클릭 메뉴에서 폴더들을 연결했다 (만든 Link 폴더, 연결한 폴더들)
    var onLinked: ((String, [String]) -> Void)?
    /// 칸 아래 Link 구역의 메뉴에서 설정 › Link를 열려 한다
    var onLinkSettings: (() -> Void)?
    /// 번호 폴더에 보일 이름(Link 이름)이 바뀌었다: 탭 제목과 경로 줄을 다시 적는다
    func refreshTitles() { panes.forEach { $0.refreshTitles() } }

    func paneCycle(_ pane: PaneViewController, by step: Int) -> Bool { cycle(step) }

    func paneTabDrag(_ pane: PaneViewController, _ phase: TabDragPhase, at point: NSPoint) { dragTab(pane, phase, at: point) }

    func paneSlot(_ pane: PaneViewController) -> (index: Int, count: Int)? {
        guard let i = panes.prefix(layout.count).firstIndex(where: { $0 === pane }) else { return nil }
        return (i, layout.count)
    }

    func paneMoveTabs(_ pane: PaneViewController, _ group: [Int], toPane q: Int) {
        guard let p = panes.firstIndex(where: { $0 === pane }), q < layout.count, panes.indices.contains(q) else { return }
        moveTabs(from: p, group, to: q, at: panes[q].tabs.count)
    }

    /// 칸 p의 탭들(번호, 작은 것부터)을 칸 q의 at 자리로 옮긴다 (#159, Windows move_picked와 같다). 그 칸이 지금 칸이 되고,
    /// 옮긴 탭 가운데 지금 탭이던 것(없으면 첫 탭)이 그 칸의 지금 탭이다. 여럿이면 고른 채로 남는다.
    /// 칸의 탭을 모두 옮기면 시작 화면 탭 하나를 남긴다. 받은 칸에서의 그 탭 번호를 돌려준다
    @discardableResult
    func moveTabs(from p: Int, _ group: [Int], to q: Int, at: Int) -> Int? {
        guard p != q, panes.indices.contains(p), panes.indices.contains(q) else { return nil }
        let src = panes[p], dst = panes[q]
        let was = src.tab
        let moved = src.detachTabs(group)
        guard !moved.isEmpty else { return nil }
        let k = moved.firstIndex { $0 === was } ?? 0
        let at = min(at, dst.tabs.count)
        dst.attachTabs(moved, at: at, current: k)
        setActive(q)
        return at + k
    }

    /// 감시할 폴더를 탭들이 연 폴더로 맞춘다. 압축 파일 안은 디스크의 폴더가 아니라 뺀다 (예전 시제품·Windows와 같다)
    private func syncWatch() {
        var dirs: [String] = []
        for p in panes {
            dirs.append(contentsOf: p.linkShelf.watchDirs.filter { !dirs.contains($0) })
            for t in p.tabs where !t.isStart && Archive.of(t.path) == nil {
                if !dirs.contains(t.path) { dirs.append(t.path) }
                if t.treeActive { dirs.append(contentsOf: t.expanded.filter { !dirs.contains($0) }) }
            }
        }
        watch?.set(dirs)
    }

    /// Link 함께 보기 (Windows #168): 끄면 모든 칸·탭에서 Link 구역과 그 감시를 치운다
    var linkZones = true

    func setLinkZones(_ on: Bool) {
        linkZones = on
        for p in panes { p.setLinkZones(on) }
        syncWatch()
    }

    /// 좁은 칸 (설정 › 화면 › 좁은 칸): 켜면 목록 보기의 열을 숨기지 않고 옆으로 밀어 본다. 모든 칸이 같이 따른다
    var wideCols = true

    func setWideCols(_ on: Bool) {
        wideCols = on
        for p in panes { p.wideCols = on }
    }

    func setShowHidden(_ on: Bool) {
        showHidden = on
        workbar.setHidden(on)
        for p in panes { p.setShowHidden(on) }
        onScreenChange?()
    }
}

/// 메인 창: 사이드바(작업 공간 메뉴 + 구역) | 칸들. 칸들 위에 작업 막대 (Windows와 같다: 칸 나누기, 새 폴더·숨김 항목, 찾기).
/// 시스템 도구 막대는 단추 없이 둔다: 신호등 단추를 작업 막대 높이(52)의 가운데에 두려고
final class MainWindowController: NSWindowController, NSMenuItemValidation {
    let split = NSSplitViewController()
    let sidebar = SidebarViewController()
    let panes = PanesController()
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
    private var fullScreen: [NSObjectProtocol] = []

    /// 앱이 다시 앞에 왔을 때: 칸마다 연 폴더를 다시 읽는다 (압축 파일 안은 디스크에서 바뀌지 않는다)
    func refreshAfterAway() {
        for p in panes.panes where !p.inArchive { p.refreshAfterAway() }
    }

    init(persists: Bool = true) {
        self.persists = persists
        let win = MainWindow(contentRect: NSRect(x: 0, y: 0, width: 1180, height: 740),
                             styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                             backing: .buffered, defer: false)
        win.minSize = NSSize(width: 720, height: 420)
        win.toolbarStyle = .unified
        // 제목은 그리지 않는다 (작업 막대가 그 자리를 쓴다. 창 메뉴·미션 컨트롤에는 제목이 그대로 보인다)
        win.titleVisibility = .hidden
        // 제목 막대의 바탕을 그리지 않는다: 그리면 칸 카드 위쪽(맥의 도구 막대 자리 66까지)을 덮는다. 작업 막대가 창 바탕 위에 직접 놓인다
        win.titlebarAppearsTransparent = true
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

        // 단추 없는 시스템 도구 막대: 제목 막대를 52로 만들어 신호등 단추가 작업 막대의 가운데에 온다. 단추는 작업 막대에 있다
        // (예전 "sakadu.main"과 다른 이름이라 전에 저장된 단추 구성을 읽지 않는다)
        let tb = NSToolbar(identifier: "sakadu.bar")
        tb.allowsUserCustomization = false
        tb.autosavesConfiguration = false
        if #available(macOS 15.0, *) { tb.allowsDisplayModeCustomization = false }
        win.toolbar = tb
        // 전체 화면에서는 이 도구 막대가 따로 된 창이 되어 작업 막대를 덮는다 (macOS 15·26에서 확인). 전체 화면에는 신호등이 없으니 그동안 뗀다
        // (다 나온 뒤에 다시 붙인다: 나오는 도중에 붙이면 macOS 15에서 신호등이 가운데로 돌아오지 않는다)
        let swaps: [(Notification.Name, NSToolbar?)] = [(NSWindow.willEnterFullScreenNotification, nil), (NSWindow.didExitFullScreenNotification, tb)]
        for (name, bar) in swaps {
            fullScreen.append(NotificationCenter.default.addObserver(forName: name, object: win, queue: nil) { [weak win] _ in
                MainActor.assumeIsolated { win?.toolbar = bar }
            })
        }
        let bar = panes.workbar
        win.workbar = bar
        bar.layoutButton.target = self
        bar.layoutButton.action = #selector(showLayoutMenu(_:))
        bar.newFolderButton.target = self
        bar.newFolderButton.action = #selector(newFolder(_:))
        bar.hiddenButton.target = self
        bar.hiddenButton.action = #selector(toggleHidden(_:))
        bar.search = search.box

        // 떠 있는 패널에서 위치를 고르면 패널을 닫는다 (Windows open_favorite와 같다)
        sidebar.onOpen = { [weak self] path in self?.open(path); self?.closeFloat() }
        sidebar.onPick = { [weak self] path, flip in self?.openFromSidebar(path, flip: flip); self?.closeFloat() }
        sidebar.onOpenInTab = { [weak self] path in self?.openInNewTab(path); self?.closeFloat() }
        sidebar.onCollapse = { [weak self] in self?.collapsePanel() }
        sidebar.onNote = { [weak self] note in self?.panes.active.toast.show(note, sticky: true) }
        // 사이드바의 폴더 줄에 놓은 것은 지금 칸이 맡는다 (알림도 그 칸에 뜬다)
        sidebar.dropOperation = { [weak self] paths, copyOnly, dest in self?.panes.active.dropOperation(paths: paths, copyOnly: copyOnly, to: dest) ?? [] }
        sidebar.performDrop = { [weak self] paths, copyOnly, dest in self?.panes.active.performDrop(paths: paths, copyOnly: copyOnly, to: dest) ?? false }
        sidebar.onLink = { [weak self] link, act in self?.actOnLink(link, act) }
        sidebar.onFoldLinks = { [weak self] folded in self?.setSide(.linksFolded, folded) }
        sidebar.onNewLink = { [weak self] in self?.onLinkSettings?() }
        sidebar.onLinkSettings = { [weak self] in self?.onLinkSettings?() }
        sidebar.performLinkDrop = { [weak self] paths, copyOnly, link in self?.dropOnLink(paths, copyOnly: copyOnly, link) ?? false }
        panes.onLinked = { [weak self] folder, members in self?.nameNewLink(folder, members) }
        panes.onLinkSettings = { [weak self] in self?.onLinkSettings?() }
        sidebar.setSearchPanel(search.panel)
        search.onShow = { [weak self] on in
            self?.showSearch(on)
            self?.panes.updatePreview()
            if on { self?.tried(.find) }
        }
        search.onHot = { [weak self] in self?.panes.updatePreview() }
        panes.searchPick = { [weak self] in self?.search.previewHit }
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
        panes.onVisit = { [weak self] path in
            // 설정에서 껐으면 기록하지 않는다 (Windows #167). 시작 화면을 보이는 칸이 있으면 새 기록을 보인다
            guard let self, self.store.side(.startRecent), self.store.noteRecent(path) else { return }
            self.panes.refreshStart()
        }
        panes.startData = { [weak self] in self?.startData() ?? StartData() }
        panes.newTabPlace = { [weak self] in self?.newTabPlace() }
        panes.onForgetRecent = { [weak self] path in
            guard let self else { return }
            self.store.forgetRecent(path)
            self.panes.refreshStart()
            self.saveNow()
        }
        panes.onTip = { [weak self] in self?.runTip($0) }
        panes.onTry = { [weak self] in self?.tried($0) }
        commands.source = { [weak self] typed in self?.commandItems(typed) ?? [] }
        commands.onClose = { [weak self] in self?.panes.active.focus() }
        commands.onRun = { [weak self] item, place in self?.runCommand(item, place) }
        commands.onRemove = { [weak self] item in self?.removeCommandRow(item) }
        // 쓸 수 있는 명령은 판을 열기 직전에 모은다 (칸에 키보드가 있을 때: 복사·붙여넣기 같은 명령은 칸이 받는다)
        commands.onWillOpen = { [weak self] in
            self?.menuCommands = CommandList.menuCommands(NSApp.mainMenu, in: self?.window, skip: [#selector(MainWindowController.showCommands(_:)), #selector(MainWindowController.pickWorkspace(_:))])
        }
        search.currentFolder = { [weak self] in
            guard let p = self?.panes.active, !p.inArchive, !p.tab.isStart else { return nil }
            return p.tab.path
        }
        search.onStart = { [weak self] in self?.panes.active.tab.isStart == true }
        sidebar.onWorkspace = { [weak self] i in self?.switchWorkspace(i) }
        sidebar.switchMenu = { [weak self] in self?.switchMenu() }
        sidebar.currentSpaceMenu = { [weak self] in self.flatMap { $0.spaceMenu($0.currentWorkspace) } }
        sidebar.carousel.onPick = { [weak self] i in self?.switchWorkspace(i) }
        sidebar.carousel.onName = { [weak self] r in self?.showSwitchMenu(at: r) }
        sidebar.carousel.spaceMenu = { [weak self] i in self?.spaceMenu(i) }
        sidebar.carousel.currentMenu = { [weak self] in self.flatMap { $0.spaceMenu($0.currentWorkspace) } }
        // 지금 공간 아이콘을 누르면 사이드바를 접고 편다 (Windows bar_click), 머무르면 접은 패널을 잠시 띄운다
        rail.onPick = { [weak self] i in self?.switchWorkspace(i) }
        rail.onCurrent = { [weak self] in self?.spaceButtonPressed() }
        rail.onHoverCurrent = { [weak self] on in self?.armFloat(on) }
        let compact = panes.workbar.compact
        compact.onPress = { [weak self] in self?.spaceButtonPressed() }
        compact.onHover = { [weak self] on in self?.armFloat(on) }
        compact.switchMenu = { [weak self] in self?.switchMenu() }
        panes.onPlaced = { [weak self] in self?.placeCard() }
        rail.onAdd = { [weak self] in self?.newWorkspace(nil) }
        rail.spaceMenu = { [weak self] i in self?.spaceMenu(i) }
        rail.listMenu = { [weak self] in self?.listMenu() }
        rail.onMove = { [weak self] a, b in self?.moveWorkspace(a, to: b) ?? false }
        rail.canPin = { paths in !paths.isEmpty && paths.allSatisfy { Archive.of($0) == nil } }
        rail.addPins = { [weak self] paths in self?.pinPaths(paths) ?? false }
        sidebar.onUnpin = { [weak self] path in self?.togglePins([(path, true)]) }
        sidebar.onPinEdit = { [weak self] edit in self?.editPin(edit) }
        sidebar.onRemoveFavorite = { [weak self] path in self?.removeFavorite(path) }
        sidebar.onFavoriteEdit = { [weak self] edit in self?.editFavorites(edit) }
        sidebar.canAddFavorites = { paths in !paths.isEmpty && paths.allSatisfy { Archive.of($0) == nil } }
        sidebar.addFavorites = { [weak self] paths in self?.addFavorites(paths.map { ($0, Self.isFolder($0)) }) ?? false }
        sidebar.canPin = { paths in !paths.isEmpty && paths.allSatisfy { Archive.of($0) == nil } }
        sidebar.addPins = { [weak self] paths in self?.pinPaths(paths) ?? false }
        // 탭을 사이드바에 놓으면 그 폴더를 고정하거나 즐겨찾기에 넣는다 (탭은 그대로, Windows #181)
        // 레일의 지금 공간 아이콘도 고정 자리다 (Windows tab_pin_target). 다른 공간 아이콘 위면 놓을 곳이 아니다
        panes.sideTabDrop = { [weak self] point in
            guard let self else { return nil }
            tabDropOnRail = rail.tabDropHit(atWindow: point)
            return tabDropOnRail ? .pin : sidebar.tabDrop(atWindow: point)
        }
        panes.showSideTabDrop = { [weak self] drop in
            guard let self else { return }
            let onRail = drop != nil && tabDropOnRail
            rail.showTabDrop(onRail)
            sidebar.showTabDrop(onRail ? nil : drop)
        }
        panes.dropTabsOnSide = { [weak self] drop, dirs in
            guard let self else { return }
            switch drop {
            case .pin: _ = pinPaths(dirs)
            case .favorite: _ = addFavorites(dirs.map { ($0, true) })
            }
        }
        panes.onChange = { [weak self] in self?.syncChrome() }

        _ = panes.view
        _ = sidebar.view
        // 첫 칸을 복원하면 바로 syncChrome이 지금 폴더를 알린다. 트리를 읽기 전에 설정부터 맞춘다.
        applySidebarSettings()
        panelOpen = store.panelOpen
        applySpaceView()
        panes.cardOn = store.side(.card)
        panes.defaultLook = store.defaultView
        panes.setLinkZones(store.side(.linkZones))
        panes.setWideCols(store.side(.wideCols))
        refreshLinks()
        NotificationCenter.default.addObserver(self, selector: #selector(linksChanged), name: .sakaduLinksChanged, object: nil)
        // 이미 쓰고 있는 기능은 시작 화면에서 권하지 않는다
        store.inferTips()
        panes.show(store.screen(store.current))
        // 공간이 하나도 없었으면 지금 화면으로 '기본'이 생긴다 (파일에는 화면이 바뀌거나 끌 때 쓴다)
        store.follow(panes.screen)
        syncWorkspaces()
        panes.onScreenChange = { [weak self] in self?.screenChanged() }
        panes.onListingRead = { [weak self] l in self?.sidebar.observeTree(l) }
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

    private func applySidebarSettings() {
        sidebar.commonFirst = store.side(.commonFirst)
        sidebar.placeKeys = store.places
        sidebar.treeFollow = store.side(.treeFollow)
    }

    /// 작업 공간 목록이 바뀌었다: 사이드바의 작업 공간 메뉴와 고정한 곳을 맞춘다
    private func syncWorkspaces() {
        workspaces = store.list
        currentWorkspace = store.current
        sidebar.setWorkspaces(workspaces, current: currentWorkspace)
        rail.spaces = workspaces
        rail.current = currentWorkspace
        if workspaces.indices.contains(currentWorkspace) { panes.workbar.compact.space = workspaces[currentWorkspace] }
        applySidebarSettings()
        // 강조 색은 지금 작업 공간의 색, 색을 고르지 않은 공간은 설정의 강조 색 (Windows와 같다). 지금 칸 테두리도 그 색
        let space = workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].color : ""
        if Pal.setAccent(space: space, settings: store.accent) { redrawAll() }
        panes.markColor = Pal.workspace(space)
        sidebar.reload(pins: workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].pins : [], favorites: Core.favorites())
        panes.refreshStart()
        onWorkspacesChange?()
    }

    // ── 고정하기 (지금 작업 공간의 '고정한 곳') ──

    /// 고정을 켜고 끌 것: 지금 칸에서 고른 것, 고른 것이 없으면 지금 폴더. 앱 같은 패키지는 파일로 고정한다 (누르면 열린다)
    private var pinTargets: [(path: String, isDir: Bool)] {
        let p = panes.active
        // 시작 화면은 폴더가 아니다: 고정·Global에 넣을 것이 없다 (Windows favorite_target과 같다)
        guard !p.tab.isStart else { return [] }
        let chosen = p.selectedItems
        return chosen.isEmpty ? [(p.tab.path, true)] : chosen.map { ($0.path, $0.isDir && !$0.isPackage) }
    }

    /// 메뉴에 보일 이름: 모두 고정돼 있으면 "고정 풀기"
    var pinTitle: String {
        let t = pinTargets
        return !t.isEmpty && t.allSatisfy { store.isPinned($0.path) } ? "고정 풀기" : "고정하기"
    }

    /// ⌃⌘T: 고른 것(없으면 지금 폴더)을 지금 작업 공간에 고정하거나 푼다
    @objc func togglePin(_ sender: Any?) { togglePins(pinTargets) }

    /// note: 알림을 띄울 칸 (없으면 지금 칸)
    func togglePins(_ items: [(path: String, isDir: Bool)], note: PaneViewController? = nil) {
        let pane = note ?? panes.active
        // 압축 파일 안은 디스크의 자리가 아니라 고정하지 않는다
        guard !items.contains(where: { Archive.of($0.path) != nil }) else {
            pane.toast.show("압축 파일 안은 고정할 수 없어요", sticky: true)
            return
        }
        guard let pinned = store.togglePins(items) else { return }
        syncWorkspaces()
        saveNow()
        let what = items.count == 1 ? "‘\(Fmt.displayName(items[0].path))’" : "\(items.count)개"
        pane.toast.show(pinned ? "\(what) 고정했어요" : "\(what) 고정을 풀었어요")
    }

    /// 탭 메뉴의 '이 공간에 고정': 고정만 한다. 이미 있으면 알린다 (Windows pin_one과 같다)
    func pinFolder(_ path: String, note: PaneViewController) {
        if store.isPinned(path) {
            note.toast.show("이미 이 공간에 고정돼 있어요")
            return
        }
        togglePins([(path, true)], note: note)
    }

    /// 사이드바의 Pinned 묶음에 끌어 놓은 것을 이 공간에 고정한다 (이미 고정한 것은 건너뛴다. Windows pin_many와 같은 알림). 고정했으면 true
    @discardableResult
    func pinPaths(_ paths: [String]) -> Bool {
        let pane = panes.active
        guard !paths.isEmpty, !paths.contains(where: { Archive.of($0) != nil }) else {
            pane.toast.show("압축 파일 안은 고정할 수 없어요", sticky: true)
            return false
        }
        let fresh = paths.filter { !store.isPinned($0) }
        guard !fresh.isEmpty else {
            pane.toast.show("이미 이 공간에 고정돼 있어요")
            return false
        }
        guard store.togglePins(fresh.map { ($0, Self.isFolder($0)) }) == true else { return false }
        syncWorkspaces()
        saveNow()
        pane.toast.show(fresh.count == 1 ? "‘\(Fmt.displayName(fresh[0]))’ 고정했어요" : "\(fresh.count)개를 고정했어요")
        return true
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
            panes.active.toast.show("‘\(pin.name == (path as NSString).lastPathComponent ? Fmt.displayName(path) : pin.name)’ 즐겨찾기에 두었어요")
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
            toast.show("즐겨찾기 목록을 저장하지 못했어요: \(e.message)", sticky: true)
            return false
        }
        switch Core.addFavorites(items) {
        case .failure(let e):
            toast.show("즐겨찾기 목록을 저장하지 못했어요: \(e.message)", sticky: true)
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
            toast.show("즐겨찾기 목록을 저장하지 못했어요: \(e.message)", sticky: true)
            return
        }
        switch Core.removeFavorite(path) {
        case .failure(let e): toast.show("즐겨찾기 목록을 저장하지 못했어요: \(e.message)", sticky: true)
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
            toast.show("즐겨찾기 목록을 저장하지 못했어요: \(e.message)", sticky: true)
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
                 look: { [weak self] in self?.store.look($0) ?? 0 }, setLook: { [weak self] in self?.setLook($0, $1) },
                 font: { [weak self] in self?.store.font ?? "" }, setFont: { [weak self] in self?.setFont($0) },
                 newTabPlace: { [weak self] in self?.store.newTabPlace ?? PaneTab.startPath },
                 setNewTabPlace: { [weak self] value in
                     guard let self, store.setNewTabPlace(value) else { return }
                     saveNow()
                 },
                 places: { [weak self] in self?.store.places ?? [] },
                 setPlaces: { [weak self] keys in
                     guard let self, store.setPlaces(keys) else { return }
                     syncWorkspaces()
                     saveNow()
                 },
                 previewOpen: { [weak self] in self?.panes.previewOpen ?? false },
                 setPreviewOpen: { [weak self] open in
                     guard let self, panes.previewOpen != open else { return }
                     togglePreviewPane(nil)
                     saveNow()
                 },
                 defaultView: { [weak self] in self?.store.defaultView ?? PaneLook() },
                 setDefaultView: { [weak self] in self?.setDefaultView($0) },
                 applyDefaultView: { [weak self] in self?.applyDefaultViewEverywhere() },
                 recentCount: { [weak self] in self?.store.recent.count ?? 0 },
                 clearRecent: { [weak self] in self?.clearRecent() },
                 openFolder: { [weak self] path in
                     guard let self else { return }
                     openInNewTab(path)
                     window?.makeKeyAndOrderFront(nil)
                 },
                 linkFolders: { [weak self] in self?.linkFolders() ?? [] })
    }

    /// 링크 그림판에 둘 만한 폴더들 (Windows board_tray와 같은 차례. 디스크에 묻지 않는다)
    private func linkFolders() -> [String] {
        let here = panes.active
        var out = ([here] + panes.shown.filter { $0 !== here }).flatMap(\.tabs).filter { !$0.isStart && $0.listing?.archive == nil }.map(\.path)
        let known = SidebarViewController.defaultFavorites().map(\.path).filter { $0 != "/Applications" }
        for list in [workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].pins : [], Core.favorites() ?? []] {
            out += list.filter { $0.isDir && !$0.isGroup }.map(\.path)
        }
        // 나란히 있는 폴더를 잇는 일이 가장 많다: 지금 보는 폴더 안의 폴더들 (읽어 둔 목록에서)
        if !here.tab.isStart, let l = here.tab.listing, l.archive == nil {
            out += (0..<min(l.count, 300)).lazy.map { l[$0] }.filter { $0.isFolder && !$0.isHidden }.prefix(20).map(\.path)
        }
        return out + known
    }

    /// 최근 위치를 모두 지우고 바로 저장한다 (설정 › 최근 위치 비우기, Windows와 같다): 시작 화면도 다시 그린다
    func clearRecent() {
        guard store.clearRecent() > 0 else { return }
        panes.refreshStart()
        saveNow()
    }

    // ── 기본 보기 (#177) ──

    /// 기본 보기를 바꾸고 바로 저장한다 (칸들은 그대로: 칸에 거는 것은 '모든 칸에 적용')
    func setDefaultView(_ l: PaneLook) {
        guard store.setDefaultView(l) else { return }
        panes.defaultLook = store.defaultView
        saveNow()
    }

    /// '모든 칸에 적용'을 물어본다 (시험에서는 바꿔 끼운다). 말은 Windows와 같다
    var confirmApplyView: (PaneLook) -> Bool = { l in
        let a = NSAlert()
        a.messageText = "모든 작업 공간의 칸을 기본 보기로 바꿀까요?"
        a.informativeText = "정렬: \(PaneLook.sortName(l.sort)) · 분류: \(PaneLook.groupName(l.sort.group)) · 보기: \(l.viewName)\n\n"
            + "칸마다 바꿔 둔 정렬·분류·보기 형태는 되돌릴 수 없어요.\n탭과 열 너비는 그대로예요."
        a.addButton(withTitle: "바꾸기")
        a.addButton(withTitle: "취소")
        return a.runModal() == .alertFirstButtonReturn
    }

    /// 설정의 '모든 칸에 적용': 먼저 묻고, 지금 화면의 모든 칸·탭과 모든 Workspace에 저장된 칸에 기본 보기를 걸고 저장한다.
    /// 그만뒀으면 nil, 아니면 바뀐 칸이 있었는지
    @discardableResult
    func applyDefaultViewEverywhere() -> Bool? {
        let l = store.defaultView
        guard confirmApplyView(l) else { return nil }
        let live = panes.setLookEverywhere(l)
        store.follow(panes.screen)
        let saved = store.applyView(l) > 0
        saveNow()
        panes.active.toast.show(live || saved ? "모든 작업 공간의 칸에 기본 보기를 걸었어요" : "이미 모든 칸이 기본 보기예요")
        return live || saved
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

    // ── Workspace 보기 (레일·목록·회전판. Windows와 같은 설정 spaces=·rail=) ──

    /// Workspace 레일 (레일 보기일 때만 보인다. 왼쪽이면 유리 사이드바 안의 왼쪽 줄, 아니면 칸 쪽의 그 변)
    let rail = WorkspaceRail()
    /// 끄는 탭이 레일의 지금 공간 아이콘 위인지 (그 아이콘에 놓을 자리를 보인다)
    private var tabDropOnRail = false

    var spaceView: SpaceView { SpaceView(rawValue: store.look(.spaces)) ?? .rail }
    /// 레일을 둘 변: 맥은 왼쪽·오른쪽만 둔다 (사용자 결정. 위·아래는 칸 쪽에만 띠가 생겨 떠 보인다).
    /// Windows가 적은 위·아래는 왼쪽으로 보인다 (파일은 고치지 않는다: 설정에서 고를 때만 적는다)
    var railEdge: RailEdge { RailEdge(rawValue: store.look(.rail)) == .right ? .right : .left }

    /// 세션의 Workspace 보기와 레일 변을 화면에 건다 (켤 때와 바꿀 때)
    func applySpaceView() {
        closeFloat()
        let view = spaceView, edge = railEdge
        sidebar.spaceView = view
        rail.edge = edge
        let inside = view == .rail && edge == .left
        sidebar.placeRail(inside ? rail : nil)
        panes.placeRail(view == .rail && !inside ? rail : nil, edge: edge)
        applyPanel()
    }

    // ── 사이드바 접기와 잠시 띄우기 (Windows sidebar.rs의 side_pinned·side_peek) ──

    /// 사이드바 패널을 열어 두었는가 (세션의 side: 접으면 none. 작업 공간과 상관없이 하나)
    private(set) var panelOpen = true
    /// 찾기 결과를 보이려고 접은 패널을 잠시 연 동안 (찾기를 닫으면 다시 접는다. 세션에는 적지 않는다: Windows side_before_search)
    private var openForSearch = false
    /// 패널이 지금 보이는가 (열어 두었거나 찾기 때문에 연 것. 떠 있는 것은 아니다)
    var panelShown: Bool { panelOpen || openForSearch }
    /// 접은 패널이 칸 위에 떠 있다
    private(set) var floating = false
    /// 떠 있는 패널의 카드 (칸들 위)
    let panelCard = PanelCard()
    /// 지금 공간 아이콘(단추)에 머무르면 띄우기까지 (HOVER_OPEN_MS)
    static let floatDelay: TimeInterval = 0.3
    /// 떠 있는 패널 밖으로 나간 뒤 닫히기까지 (PEEK_CLOSE_MS)
    static let floatCloseDelay: TimeInterval = 0.4
    private var floatArm: Timer?
    private var floatWatch: Timer?
    private var floatLeftAt: Date?
    private var floatClicks: Any?
    /// 마우스 자리 (창 좌표). 시험이 바꿔 끼운다
    var mouseInWindow: () -> NSPoint? = { nil }

    /// 사이드바를 그 상태로 놓는다: 열었으면 기억한 너비, 접었으면 레일만(사이드바 안의 레일) 또는 모두 접기.
    /// 사이드바 안에 레일이 있으면 그 폭만큼 사이드바가 넓다 (기억하는 너비 sidew는 레일을 뺀 패널 너비. Windows와 같다)
    private func applyPanel() {
        guard let side = split.splitViewItems.first else { return }
        let inset = sidebar.railInset
        let shown = panelShown
        if !floating { sidebar.showPanel(shown) }
        let ready = sideReady
        sideReady = false
        defer { sideReady = ready }
        if shown || inset > 0 {
            if side.isCollapsed { side.isCollapsed = false }
            // 레일이 안에 있으면 끝까지 접히지 않는다 (맥은 레일 폭까지 줄이면 사이드바를 접어 레일까지 숨긴다)
            side.canCollapse = inset == 0
            side.minimumThickness = shown ? Tok.sidebarRange.0 + inset : inset
            side.maximumThickness = shown ? Tok.sidebarRange.1 + inset : inset
            if ready { placeDivider(width: shown ? sideWidth + inset : inset) }
        } else if !side.isCollapsed {
            side.canCollapse = true
            side.isCollapsed = true
        }
        // 레일이 없는 보기에서 접었으면 신호등 오른쪽에 지금 공간 단추
        panes.workbar.showsCompact = !shown && spaceView != .rail
        sidebar.setCollapseSide(right: floating && floatsRight)
    }

    /// 사이드바를 열고 접는다 (세션에 적고 바로 저장한다)
    func setPanel(open: Bool) {
        floatArm?.invalidate()
        closeFloat()
        openForSearch = false
        if open == panelOpen { return applyPanel() }
        let hadFocus = view(isIn: sidebar.panelBox)
        panelOpen = open
        store.setPanelOpen(open)
        applyPanel()
        if !open && hadFocus { panes.active.focus() }
        saveNow()
    }

    /// 키보드가 그 뷰 안에 있는가
    private func view(isIn box: NSView) -> Bool {
        (window?.firstResponder as? NSView)?.isDescendant(of: box) == true
    }

    /// 지금 공간 아이콘·단추를 눌렀다: 열어 둔 패널이면 접고, 아니면(접었거나 떠 있으면) 열어 둔다 (Windows bar_click)
    func spaceButtonPressed() {
        setPanel(open: !panelShown)
    }

    /// 패널 머리의 접기 단추: 열어 둔 것이든 떠 있는 것이든 한 번에 접는다 (Windows side_collapse)
    func collapsePanel() {
        floatArm?.invalidate()
        if floating && !panelShown { return closeFloat() }
        setPanel(open: false)
    }

    @objc func togglePanel(_ sender: Any?) { setPanel(open: !panelShown) }

    /// 지금 공간 아이콘(단추)에 올라왔다·떠났다: 머무르면 접은 패널을 띄운다 (열어 두었으면 하지 않는다)
    private func armFloat(_ on: Bool) {
        floatArm?.invalidate()
        floatArm = nil
        guard on, !panelShown, !floating else { return }
        let t = Timer(timeInterval: Self.floatDelay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.armFired() }
        }
        RunLoop.main.add(t, forMode: .common)
        floatArm = t
    }

    private func armFired() {
        floatArm = nil
        let still = spaceView == .rail ? rail.isHoveringCurrent : panes.workbar.compact.hovering
        guard still, NSEvent.pressedMouseButtons == 0, window?.attachedSheet == nil else { return }
        floatPanel()
    }

    /// 떠 있는 패널이 오른쪽인가 (레일이 오른쪽이면 그 옆에 뜬다)
    private var floatsRight: Bool { spaceView == .rail && railEdge == .right }

    /// 접은 패널을 칸 위에 잠시 띄운다 (마우스가 떠나거나 위치를 고르면 닫힌다)
    func floatPanel() {
        guard !panelShown, !floating, let win = window else { return }
        floating = true
        let host = panes.view
        host.addSubview(panelCard)
        placeCard()
        sidebar.movePanel(into: panelCard.content)
        sidebar.setCollapseSide(right: floatsRight)
        floatLeftAt = nil
        let t = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.watchFloat() }
        }
        // 메뉴가 떠 있는 동안(.eventTracking)은 재지 않는다: 패널의 우클릭 메뉴를 쓰는 동안 닫히지 않게
        RunLoop.main.add(t, forMode: .default)
        floatWatch = t
        // 패널 밖을 누르면 바로 닫는다 (누른 것은 그대로 간다)
        floatClicks = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] e in
            MainActor.assumeIsolated {
                if let self, e.window === win, !self.floatKeeps(e.locationInWindow) { self.closeFloat() }
            }
            return e
        }
    }

    /// 떠 있는 패널을 닫는다 (열어 둔 패널은 그대로)
    func closeFloat() {
        guard floating else { return }
        floating = false
        floatWatch?.invalidate()
        floatWatch = nil
        if let m = floatClicks { NSEvent.removeMonitor(m) }
        floatClicks = nil
        let hadFocus = view(isIn: sidebar.panelBox)
        sidebar.movePanel(into: nil)
        panelCard.removeFromSuperview()
        sidebar.showPanel(panelShown)
        sidebar.setCollapseSide(right: false)
        if hadFocus { panes.active.focus() }
    }

    /// 떠 있는 카드를 놓는다: 작업 막대 아래부터 바닥(여백 8)까지, 기억한 너비. 레일이 왼쪽이면 레일 바로 옆(칸 쪽 왼쪽 끝),
    /// 오른쪽이면 레일 왼쪽, 레일이 없으면 칸의 왼쪽 여백에서 (Windows side_panel_rect)
    func placeCard() {
        guard floating else { return }
        let b = panes.view.bounds
        let h = max(100, b.height - Tok.bar - Tok.margin)
        let x: CGFloat
        if floatsRight, rail.superview === panes.view {
            x = rail.frame.minX - sideWidth
        } else {
            x = spaceView == .rail ? 0 : Tok.margin
        }
        panelCard.place(CGRect(x: x, y: Tok.bar, width: sideWidth, height: h))
    }

    /// 그 자리(창 좌표)가 떠 있는 패널을 지킬 곳인가: 카드, 레일, 지금 공간 단추
    private func floatKeeps(_ p: NSPoint) -> Bool {
        let host = panes.view
        let card = host.convert(panelCard.contentFrame, to: nil)
        var keep = [card]
        if !rail.isHidden, rail.window != nil { keep.append(rail.convert(rail.bounds, to: nil)) }
        let c = panes.workbar.compact
        if !c.isHidden, c.window != nil { keep.append(c.convert(c.bounds, to: nil)) }
        return keep.contains { $0.contains(p) }
    }

    /// 확인용: 창의 그 자리(창 좌표)를 누른 것처럼 (떠 있는 패널 밖이면 닫는다)
    func debugClickForFloat(at p: NSPoint) {
        if floating && !floatKeeps(p) { closeFloat() }
    }

    /// 0.1초마다: 나간 순간부터 재고, 돌아오면 멈춘다. 끌거나 이름을 고치는 중, 키보드가 패널에 있으면 닫지 않는다
    private func watchFloat() {
        guard floating, let win = window else { return }
        let p = mouseInWindow() ?? win.mouseLocationOutsideOfEventStream
        if floatKeeps(p) {
            floatLeftAt = nil
            return
        }
        let now = Date()
        guard let left = floatLeftAt else {
            floatLeftAt = now
            return
        }
        guard now.timeIntervalSince(left) >= Self.floatCloseDelay else { return }
        floatLeftAt = nil
        if NSEvent.pressedMouseButtons != 0 || sidebar.isRenamingWorkspace || sidebar.isEditingRow || view(isIn: sidebar.panelBox) { return }
        closeFloat()
    }

    /// i번 공간의 메뉴 (Windows show_rail_menu와 같은 줄): 이름 바꾸기·이 Workspace로 바꾸기, 색, 아이콘, (레일이 없으면) 위로·아래로 옮기기, 지우기
    func spaceMenu(_ i: Int) -> NSMenu? {
        guard workspaces.indices.contains(i) else { return nil }
        let space = workspaces[i]
        let menu = NSMenu()
        menu.autoenablesItems = false
        if i == currentWorkspace {
            menu.addItem(actionItem("이름 바꾸기") { [weak self] in self?.renameWorkspace(nil) })
        } else {
            menu.addItem(actionItem("이 작업 공간으로 바꾸기") { [weak self] in self?.switchWorkspace(i) })
        }
        let colors = NSMenu()
        colors.autoenablesItems = false
        for c in WorkspaceStore.colorChoices {
            let name = WorkspaceDesk.colors.first { $0.key == c }?.name ?? c
            let item = actionItem(name, state: space.color == c ? .on : .off) { [weak self] in self?.setWorkspaceColor(i, c) }
            item.image = WorkspaceSwitch.tile(color: Pal.workspace(c), side: 14)
            colors.addItem(item)
        }
        colors.addItem(.separator())
        colors.addItem(actionItem("설정의 강조 색 따르기", state: space.color.isEmpty ? .on : .off) { [weak self] in self?.setWorkspaceColor(i, "") })
        let colorItem = NSMenuItem(title: "색", action: nil, keyEquivalent: "")
        colorItem.submenu = colors
        menu.addItem(colorItem)
        let icons = NSMenu()
        icons.autoenablesItems = false
        icons.addItem(actionItem("가방 (기본)", state: space.icon == nil && space.builtin == nil ? .on : .off) { [weak self] in self?.resetWorkspaceIcon(i) })
        for icon in WorkspaceStore.builtinIcons {
            if icon.groupStart { icons.addItem(.separator()) }
            let item = actionItem(icon.name, state: space.builtin == icon.id ? .on : .off) { [weak self] in self?.setWorkspaceBuiltinIcon(i, icon.id) }
            item.image = WorkspaceSwitch.tile(color: Pal.workspace(space.color), side: 14, builtin: icon.id)
            icons.addItem(item)
        }
        icons.addItem(.separator())
        icons.addItem(actionItem("내 그림 고르기…") { [weak self] in self?.pickWorkspacePicture(i) })
        let iconItem = NSMenuItem(title: "아이콘", action: nil, keyEquivalent: "")
        iconItem.submenu = icons
        menu.addItem(iconItem)
        let n = workspaces.count
        // 레일은 끌어 옮긴다. 목록·회전판에는 옮길 곳이 없어 메뉴에 둔다
        if n > 1, spaceView != .rail {
            menu.addItem(.separator())
            menu.addItem(actionItem("위로 옮기기", enabled: i > 0) { [weak self] in self?.moveWorkspace(i, to: i - 1) })
            menu.addItem(actionItem("아래로 옮기기", enabled: i < n - 1) { [weak self] in self?.moveWorkspace(i, to: i + 1) })
        }
        if n > 1 {
            if spaceView == .rail { menu.addItem(.separator()) }
            menu.addItem(actionItem("이 작업 공간 지우기…") { [weak self] in self?.deleteWorkspace(at: i) })
        }
        return menu
    }

    /// 레일의 +를 우클릭: 모든 공간(눌러 바꾸기, 요약 한 줄)과 만들기·이름 바꾸기·지우기 (Windows와 같다)
    func listMenu() -> NSMenu {
        store.follow(panes.screen)
        let menu = NSMenu()
        menu.autoenablesItems = false
        for (i, space) in workspaces.enumerated() {
            let item = actionItem(space.name, state: i == currentWorkspace ? .on : .off) { [weak self] in self?.switchWorkspace(i) }
            let summary = store.summary(i)
            if !summary.isEmpty {
                // 이름 뒤에 요약을 흐리게 (Windows는 오른쪽 끝에. 맥 메뉴는 탭 칸을 쓴다)
                let text = NSMutableAttributedString(string: space.name, attributes: [.font: NSFont.menuFont(ofSize: 0)])
                let para = NSMutableParagraphStyle()
                para.tabStops = [NSTextTab(textAlignment: .left, location: 160)]
                text.append(NSAttributedString(string: "\t" + summary, attributes: [.font: NSFont.menuFont(ofSize: 0), .foregroundColor: NSColor.secondaryLabelColor]))
                text.addAttribute(.paragraphStyle, value: para, range: NSRange(location: 0, length: text.length))
                item.attributedTitle = text
            }
            item.image = WorkspaceSwitch.tile(color: Pal.workspace(space.color), side: 14, icon: space.icon, builtin: space.builtin)
            menu.addItem(item)
        }
        menu.addItem(.separator())
        menu.addItem(actionItem("새 작업 공간 만들기 (지금 화면으로)") { [weak self] in self?.newWorkspace(nil) })
        menu.addItem(actionItem("이름 바꾸기") { [weak self] in self?.renameWorkspace(nil) })
        if workspaces.count > 1 {
            let i = currentWorkspace
            menu.addItem(actionItem("이 작업 공간 지우기…") { [weak self] in self?.deleteWorkspace(at: i) })
        }
        return menu
    }

    /// 목록 보기의 바꾸기 판 (Windows와 같은 줄): 공간들(지금 것에 표시, 1~9를 누르면 그 줄), 만들기
    func switchMenu() -> NSMenu {
        let menu = NSMenu()
        menu.autoenablesItems = false
        for (i, space) in workspaces.enumerated() {
            let item = actionItem(space.name, state: i == currentWorkspace ? .on : .off) { [weak self] in self?.switchWorkspace(i) }
            if i < 9 {
                item.keyEquivalent = String(i + 1)
                item.keyEquivalentModifierMask = []
            }
            item.image = WorkspaceSwitch.tile(color: Pal.workspace(space.color), side: 16, icon: space.icon, builtin: space.builtin)
            menu.addItem(item)
        }
        menu.addItem(.separator())
        menu.addItem(actionItem("새 작업 공간 만들기 (지금 화면으로)") { [weak self] in self?.newWorkspace(nil) })
        return menu
    }

    /// i번 공간의 그림을 PNG 파일에서 고른다
    private func pickWorkspacePicture(_ i: Int) {
        guard let path = WorkspaceDesk.openPanel() else { return }
        if let why = setWorkspaceIcon(i, from: path) { panes.active.toast.show(why, sticky: true) }
    }

    // ── 작업 공간 만들기·이름 바꾸기·지우기 ──

    /// 지금 화면으로 새 공간을 만들어 그리로 옮기고, 이름을 바로 고칠 수 있게 한다 (이름은 지금 폴더 이름, 겹치면 번호가 붙는다).
    /// 탭·칸 나누기는 가져가고, 정렬·분류·보기 형태는 설정의 기본 보기로 시작한다 (#177, Windows와 같다)
    @objc func newWorkspace(_ sender: Any?) {
        sidebar.endWorkspaceRename(commit: true)
        store.follow(panes.screen)
        store.add(title: panes.active.tab.title)
        panes.setLookEverywhere(store.defaultView)
        store.follow(panes.screen)
        syncWorkspaces()
        saveNow()
        tried(.space)
        renameWorkspace(sender)
    }

    /// 지금 공간의 이름을 사이드바의 이름 자리에서 고친다
    @objc func renameWorkspace(_ sender: Any?) {
        // 접어 두었으면 편다 (떠 있는 패널에서는 그 자리에서 고친다)
        if !panelShown && !floating { setPanel(open: true) }
        sidebar.beginWorkspaceRename { [weak self] text in
            guard let self, store.rename(store.current, to: text) else { return }
            syncWorkspaces()
            saveNow()
        }
    }

    /// 지울지 묻는다: 지울 공간의 이름, 지금 공간이면 지운 뒤에 바뀔 공간의 이름 (시험에서는 바꿔 끼운다). 말은 Windows와 같다
    var confirmDelete: (String, String?) -> Bool = { name, next in
        let a = NSAlert()
        a.messageText = "‘\(name)’ 작업 공간을 지울까요?"
        a.informativeText = "이 공간에 고정한 것도 함께 지워져요." + (next.map { "\n지우면 ‘\($0)’ 작업 공간으로 바뀌어요." } ?? "")
        a.addButton(withTitle: "지우기").hasDestructiveAction = true
        a.addButton(withTitle: "취소")
        return a.runModal() == .alertFirstButtonReturn
    }

    /// 지금 공간을 지운다 (마지막 하나는 지우지 않는다). 그 자리의 다음 공간을 연다
    @objc func deleteWorkspace(_ sender: Any?) { deleteWorkspace(at: currentWorkspace) }

    /// i번 공간을 지운다 (먼저 묻는다. 마지막 하나는 지우지 않는다). 지금 공간이면 그 자리의 다음 공간을 연다
    func deleteWorkspace(at i: Int) {
        sidebar.endWorkspaceRename(commit: true)
        guard store.count > 1, workspaces.indices.contains(i) else { NSSound.beep(); return }
        let current = i == currentWorkspace
        // 지운 뒤에 바뀔 공간: 그 자리의 다음 공간 (끝이면 앞 공간)
        let next = current ? workspaces[i + 1 < workspaces.count ? i + 1 : i - 1].name : nil
        store.follow(panes.screen)
        guard confirmDelete(workspaces[i].name, next), store.remove(i) else { return }
        if current {
            openCurrentWorkspace()
        } else {
            syncWorkspaces()
            saveNow()
        }
    }

    /// 화면이 바뀌었다: 지금 공간에 적고, 잇따른 변화를 잠깐 모아 한 번에 저장한다
    private func screenChanged() {
        sidebar.showHidden = panes.showHidden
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
        sideReady = true
        applyPanel()
    }

    /// 사이드바를 끌어 너비를 바꿨다: 세션에 적고 다른 화면 변화처럼 1초 모아 저장한다.
    /// 처음 너비를 놓기 전의 자리 잡기, 접은 동안, 창 크기를 바꾸는 동안(좁아진 창에 밀려 줄어든 것)은 적지 않는다
    private func sidebarResized() {
        guard sideReady, panelShown, window?.inLiveResize != true, let side = split.splitViewItems.first, !side.isCollapsed else { return }
        let width = (side.viewController.view.frame.width - sidebar.railInset).rounded()
        guard width >= Tok.sidebarRange.0, width <= Tok.sidebarRange.1, abs(width - sideWidth) >= 1 else { return }
        sideWidth = width
        store.setSideWidth(width)
        screenChanged()
    }

    /// 저장 값은 패널의 너비이고 분할선은 분할 창 안의 좌표다. 떠 있는 사이드바 왼쪽 여백은 저장하지 않는다.
    private func placeDivider(width: CGFloat) {
        split.splitView.layoutSubtreeIfNeeded()
        let left = sidebar.view.convert(sidebar.view.bounds, to: split.splitView).minX
        split.splitView.setPosition(left + width, ofDividerAt: 0)
    }

    /// 확인용: 사이드바 패널이 지금 화면에서 차지하는 너비 (안에 둔 레일은 뺀다)
    var debugSidebarWidth: CGFloat { (split.splitViewItems.first?.viewController.view.frame.width ?? 0) - sidebar.railInset }
    /// 확인용: 사이드바를 그 패널 너비로 끈 것처럼 (안에 둔 레일 폭을 더해 나눔 줄을 옮긴다)
    func debugDragSidebar(to width: CGFloat) { placeDivider(width: width + sidebar.railInset) }

    // ── 화면 맞추기 ──

    private func syncChrome() {
        let p = panes.active
        window?.title = p.tab.title
        // 제목을 ⌘-누르면 위 폴더들이 메뉴로 뜬다 (맥의 관례). 압축 파일 안은 디스크의 경로가 아니라 뺀다
        window?.representedURL = p.inArchive || p.tab.isStart ? nil : URL(fileURLWithPath: p.tab.path)
        panes.syncWorkbar()
        // 트리가 숨긴 폴더를 보일지를 먼저 맞춘다 (지금 폴더를 따라 펼칠 때 쓴다)
        sidebar.showHidden = panes.showHidden
        sidebar.currentPath = p.tab.isStart ? "" : p.tab.path
        search.folderChanged()
    }

    private func open(_ path: String) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir) else { NSSound.beep(); return }
        if dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) {
            panes.active.go(path)
            panes.active.focus()
        } else {
            Launch.open(URL(fileURLWithPath: path))
        }
    }

    /// 사이드바 설정을 바꾸고 바로 저장한다 (설정 창이 부른다). 구역 순서가 바뀌면 사이드바를 다시 그린다
    func setSide(_ which: WorkspaceStore.Side, _ on: Bool) {
        guard store.setSide(which, on) else { return }
        if which == .commonFirst || which == .treeFollow { syncWorkspaces() }
        if which == .startRecent || which == .tips { panes.refreshStart() }
        if which == .card { panes.cardOn = on }
        if which == .linkZones { panes.setLinkZones(on) }
        if which == .wideCols { panes.setWideCols(on) }
        if which == .linksFolded { sidebar.setLinks(links, folded: on) }
        saveNow()
        onSideChange?()
    }

    /// 테마나 날짜 꼴을 바꾸고 바로 저장한다 (설정 창이 부른다)
    func setLook(_ which: WorkspaceStore.Look, _ value: Int) {
        guard store.setLook(which, value) else { return }
        if which == .spaces || which == .rail { applySpaceView() } else { applyLook() }
        saveNow()
        onSideChange?()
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

    /// 세션의 글꼴을 화면에 건다 (켤 때와 바꿀 때). 이 맥에 없는 글꼴이면 시스템 글꼴
    func applyFont() {
        guard TypeStyle.setFamily(store.font) else { return }
        FontFollow.apply()
        redrawAll()
    }

    /// 설정에서 글꼴을 골랐다 (빈 글자는 기본 = 시스템 글꼴)
    func setFont(_ name: String) {
        guard store.setFont(name) else { return }
        applyFont()
        saveNow()
        onSideChange?()
    }

    /// 강조 색·글꼴이 바뀌었다: 창 안을 모두 다시 재고 그린다 (색·글꼴은 그릴 때 읽는다)
    func redrawAll() {
        func walk(_ v: NSView) {
            v.needsDisplay = true
            v.needsLayout = true
            v.subviews.forEach(walk)
        }
        if let v = window?.contentView { walk(v) }
        panes.panes.forEach { $0.redrawRows() }
        search.redraw()
    }

    /// 세션의 설정이 바뀌었다 (설정 창이 열려 있으면 따라온다)
    var onSideChange: (() -> Void)?
    /// 설정 › 링크를 연다
    var onLinkSettings: (() -> Void)?

    /// 보기 › 미리 보기 창 ⌥P (Windows Alt+P): 칸들 오른쪽 끝에 고른 것을 크게 본다. 작업 공간마다 기억한다 (Windows와 같다)
    @objc func togglePreviewPane(_ sender: Any?) {
        panes.previewOpen.toggle()
        onSideChange?()
        panes.updateCard()
        panes.onScreenChange?()
    }

    /// 보기 › 미리 보기 카드: 켜고 끈다 (설정 창의 것과 같은 값)
    @objc func toggleCard(_ sender: Any?) { setSide(.card, !store.side(.card)) }

    /// 보기 › Link 함께 보기 (Windows #168): 끄면 모든 칸·탭에서 Link 구역을 숨긴다. Link 기록은 건드리지 않는다
    @objc func toggleLinkZones(_ sender: Any?) {
        let on = !store.side(.linkZones)
        setSide(.linkZones, on)
        panes.active.toast.show(on ? "링크를 다시 보여요" : "링크를 숨겼어요 · 보기 메뉴에서 다시 켜요")
    }

    /// Link들 (사이드바의 Link 구역). Link 폴더를 확인하느라 디스크에 묻기에 메뉴를 열 때 읽지 않고 기억해 둔다
    private(set) var links: [FolderLink] = []
    /// Link가 하나라도 있는가 (보기 › Link 함께 보기를 켤 수 있는지)
    var hasLinks: Bool { !links.isEmpty }
    /// 다시 읽기 차례 (늦게 끝난 옛 읽기가 새 결과를 덮지 않게)
    private var linkTurn = 0
    /// 이 창의 탭 제목과 경로 줄에 적어 둔 번호 폴더의 이름
    private var shownLinkNames: [String: String] = [:]

    /// 방금 만든 Link의 이름을 바로 고치게 한다: 연결한 폴더를 보는 칸이 있으면 그 구역의 머리글에서, 없으면 사이드바의 줄에서 (Windows와 같다)
    private func nameNewLink(_ folder: String, _ members: [String]) {
        let seen = panes.panes.first { $0.linkZones && $0.view.window != nil && !$0.view.isHiddenOrHasHiddenAncestor && members.contains($0.tab.path) }
        if let seen { seen.linkShelf.newLink = folder } else if panelShown, !store.side(.linksFolded) { sidebar.newLink = folder }
    }

    func refreshLinks() {
        linkTurn += 1
        let turn = linkTurn
        Task { [weak self] in
            let list = await Task.detached(priority: .utility) { FolderLink.list(member: nil) }.value
            guard let self, turn == linkTurn else { return }
            links = list
            let names = Dictionary(list.filter(\.numbered).map { ($0.path, $0.name) }, uniquingKeysWith: { a, _ in a })
            if names != shownLinkNames {
                shownLinkNames = names
                Fmt.linkNames = names
                panes.refreshTitles()
                window?.title = panes.active.tab.title
            }
            sidebar.setLinks(list, folded: store.side(.linksFolded))
            if !list.isEmpty { tried(.link) }
        }
    }

    /// 사이드바의 Link 줄로 한 일 (#168). 경로만 같고 다른 폴더로 바뀌어 있을 수 있어, 열기 직전에 기록과 파일 번호를 다시 확인한다
    private func actOnLink(_ link: FolderLink, _ act: SidebarViewController.LinkAct) {
        if case .name(let text) = act {
            Task { [weak self] in
                let result = await Task.detached(priority: .userInitiated) { link.rename(text) }.value
                switch result {
                case .success(let note):
                    NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
                    self?.panes.active.toast.show(note)
                case .failure(let error):
                    self?.panes.active.toast.show(error.message, sticky: true)
                }
            }
            return
        }
        closeFloat()
        checkLink(link) { [weak self] in
            switch act {
            case .pick(let flip): self?.openFromSidebar(link.path, flip: flip)
            case .open: self?.open(link.path)
            case .openInTab: self?.openInNewTab(link.path)
            case .name: break
            }
        }
    }

    /// 사이드바의 Link 줄에 놓았다: Link 폴더를 확인한 뒤 폴더 줄처럼 지금 칸이 맡는다
    private func dropOnLink(_ paths: [String], copyOnly: Bool, _ link: FolderLink) -> Bool {
        guard panes.active.dropOperation(paths: paths, copyOnly: copyOnly, to: link.path) != [] else { return false }
        checkLink(link) { [weak self] in _ = self?.panes.active.performDrop(paths: paths, copyOnly: copyOnly, to: link.path) }
        return true
    }

    /// Link 폴더가 기록한 그 폴더 그대로면 이어서 하고, 아니면 알린다
    private func checkLink(_ link: FolderLink, then: @escaping @MainActor () -> Void) {
        Task { [weak self] in
            let valid = await Task.detached(priority: .userInitiated) { link.available && link.valid() }.value
            guard let self else { return }
            guard valid else {
                panes.active.toast.show("‘\(link.name)’의 링크 폴더를 확인할 수 없어요 · \(link.path)", sticky: true)
                return
            }
            then()
        }
    }

    @objc private func linksChanged() { refreshLinks() }

    /// 사이드바 줄을 누르거나 Return으로 연다 (Windows와 같은 규칙, 같은 설정): 그 폴더가 이미 탭에 열려 있으면(설정) 새로 열지 않고
    /// 그 탭으로 가고, 아니면 설정에 따라 새 탭이나 지금 탭에서 연다. flip(⌘를 누른 채)이면 반대로. 파일은 그냥 연다.
    /// 우클릭 메뉴의 '열기'(지금 탭)와 '새 탭에서 열기'는 여기를 거치지 않는다
    private func openFromSidebar(_ path: String, flip: Bool) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir) else { NSSound.beep(); return }
        guard dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) else {
            Launch.open(URL(fileURLWithPath: path))
            return
        }
        if store.side(.reuseTab), panes.showTab(at: path) {
            panes.active.focus()
            return
        }
        // 빈 새 탭(시작 화면)에서 고르면 그 탭을 채운다: 빈 탭이 남지 않게 (Windows와 같다)
        if store.side(.newTab) != flip && !panes.active.tab.isStart { panes.active.newTab(path: path) } else { panes.active.go(path) }
        panes.active.focus()
    }

    /// 사이드바 우클릭 › 새 탭에서 열기: 폴더는 지금 칸의 새 탭으로, 파일은 그냥 연다
    private func openInNewTab(_ path: String) {
        var dir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &dir) else { NSSound.beep(); return }
        if dir.boolValue && !Kinds.isPackageExt((path as NSString).pathExtension.lowercased()) {
            panes.active.newTab(path: path)
        } else {
            Launch.open(URL(fileURLWithPath: path))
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
        onSideChange?()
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
            all.append(CommandItem(group: .path, icon: "", label: text, kind: .goPath(text)))
        }
        // 보이는 칸의 탭만: 접힌 칸의 탭으로 가면 화면에 없는 칸이 지금 칸이 된다
        let split = panes.shown.count > 1
        for (pi, p) in panes.shown.enumerated() {
            for (ti, t) in p.tabs.enumerated() {
                // 칸의 마지막 탭은 닫지 못한다
                all.append(CommandItem(group: .tab, icon: "", label: t.title, sub: t.isStart ? "" : Fmt.displayPath(t.path),
                                       keys: split ? "\(pi + 1)번 칸" : "", kind: .tab(pane: pi, tab: ti), remove: p.tabs.count > 1 ? "탭 닫기" : nil))
            }
        }
        func place(_ group: CommandItem.Group, _ s: SideItem) -> CommandItem {
            let leaf = (s.path as NSString).lastPathComponent
            // 따로 붙인 이름이 없으면 사이드바처럼 맥의 표시 이름으로
            let label = s.name == leaf || s.name.isEmpty ? Fmt.displayName(s.path) : s.name
            return CommandItem(group: group, icon: "", label: label, sub: Fmt.displayPath((s.path as NSString).deletingLastPathComponent),
                               kind: .place(path: s.path, isDir: s.isDir), alias: leaf, remove: group == .pin ? "고정 풀기" : "즐겨찾기에서 빼기")
        }
        if workspaces.indices.contains(currentWorkspace) {
            all += workspaces[currentWorkspace].pins.filter { !$0.isGroup }.map { place(.pin, $0) }
        }
        let favs = Core.favorites()?.filter { !$0.isGroup }
            ?? SidebarViewController.defaultFavorites().map { SideItem(name: $0.title, path: $0.path, isDir: true, isGroup: false, collapsed: false) }
        all += favs.map { place(.favorite, $0) }
        let recent = store.side(.startRecent) ? store.recent : []
        for path in text.isEmpty ? Array(recent.prefix(CommandList.recentShown)) : recent {
            all.append(CommandItem(group: .recent, icon: "", label: Fmt.displayName(path),
                                   sub: Fmt.displayPath((path as NSString).deletingLastPathComponent), kind: .recent(path), alias: (path as NSString).lastPathComponent,
                                   remove: "최근 위치에서 빼기"))
        }
        for (i, w) in workspaces.enumerated() where i != currentWorkspace {
            all.append(CommandItem(group: .workspace, icon: "workspace-list", label: w.name, keys: i < 9 ? "⌃\(i + 1)" : "", kind: .workspace(i)))
        }
        all += menuCommands
        // 마지막 줄: 찾기(⌘F)에서 디스크 전체로 (경로를 친 것이 아닐 때)
        if !text.isEmpty, !CommandMatch.looksLikePath(text) {
            all.append(CommandItem(group: .search, icon: "search", label: "디스크에서 ‘\(text)’ 찾기", keys: "⌘F", kind: .searchDisk(text)))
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
            panes.refreshStart()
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
    var openURL: (URL) -> Void = { Launch.open($0) }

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
        // 접어 두었으면 결과를 보이는 동안만 편다 (닫으면 다시 접는다. Windows side_before_search)
        if on && !panelShown {
            closeFloat()
            openForSearch = true
            applyPanel()
        } else if !on && openForSearch {
            openForSearch = false
            applyPanel()
        }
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

    // ── 작업 막대 ──

    /// 화면 나누기 메뉴 (작업 막대의 칸 나누기 단추가 편다). 체크는 validateMenuItem이 한다
    private func layoutMenu() -> NSMenu {
        let menu = NSMenu()
        for l in PaneLayout.allCases {
            let item = NSMenuItem(title: l.name, action: #selector(setLayout(_:)), keyEquivalent: "\(l.rawValue)")
            item.keyEquivalentModifierMask = [.option, .command]
            item.tag = l.rawValue
            item.target = self
            item.image = l.art
            menu.addItem(item)
        }
        return menu
    }

    /// 칸 나누기 단추: 단추 바로 아래에 메뉴를 편다. 열려 있는 동안 단추는 옅은 강조 색
    @objc func showLayoutMenu(_ sender: Any?) {
        let button = panes.workbar.layoutButton
        let menu = layoutMenu()
        panes.workbar.layoutOpen = true
        defer { panes.workbar.layoutOpen = false }
        let y = button.isFlipped ? button.bounds.maxY + 4 : -4
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: y), in: button)
    }

    /// 회전판의 이름을 눌렀다: 그 아래에 바꾸기 판 (목록 보기의 것과 같다)
    private func showSwitchMenu(at r: NSRect) {
        let c = sidebar.carousel
        c.renaming = false
        switchMenu().popUp(positioning: nil, at: NSPoint(x: r.minX, y: r.maxY + 4), in: c)
    }

    /// 확인용: 칸 나누기 메뉴의 줄 (펴지 않고 만든다)
    var debugLayoutMenu: [String] { layoutMenu().items.map(\.title) }

    // ── 메뉴 동작 (메뉴 막대에서 응답 사슬로 온다) ──

    @objc func setLayout(_ sender: NSMenuItem) {
        guard let l = PaneLayout(rawValue: sender.tag) else { return }
        panes.setLayout(l)
        syncChrome()
    }

    @objc func newTab(_ sender: Any?) { panes.active.addTab() }

    /// 시작 화면에 보일 것: 이 공간에 고정한 것, 즐겨찾기(없으면 맥의 기본 폴더들), 최근 위치(설정에서 껐으면 없음), 디스크, 권할 기능
    func startData() -> StartData {
        func place(_ s: SideItem) -> StartData.Place {
            let leaf = (s.path as NSString).lastPathComponent
            // 따로 붙인 이름이 없으면 사이드바처럼 맥의 표시 이름으로
            return StartData.Place(name: s.name == leaf || s.name.isEmpty ? Fmt.displayName(s.path) : s.name, path: s.path, isDir: s.isDir)
        }
        let pins = workspaces.indices.contains(currentWorkspace) ? workspaces[currentWorkspace].pins.filter { !$0.isGroup } : []
        let favs = Core.favorites()?.filter { !$0.isGroup }
            ?? SidebarViewController.defaultFavorites().map { SideItem(name: $0.title, path: $0.path, isDir: true, isGroup: false, collapsed: false) }
        return StartData(pins: pins.map(place), favs: favs.map(place), recent: store.side(.startRecent) ? store.recent : [], disks: StartData.disks(), tips: store.tips)
    }

    /// ⌘T·+로 여는 새 탭의 자리 (세션의 newtab2. Windows와 같은 값): 시작 화면, 같은 폴더(nil), 또는 그 폴더
    func newTabPlace() -> String? {
        let v = store.newTabPlace
        if v == "::same" { return nil }
        return v.hasPrefix("/") || v == PaneTab.startPath ? v : PaneTab.startPath
    }

    /// ⌘W: 탭을 닫는다. 칸의 마지막 탭이면 칸이 여럿일 때는 그 칸만 접고, 하나뿐이면 창을 닫는다
    @objc func closeTabOrWindow(_ sender: Any?) {
        if panes.active.tabs.count > 1 {
            // 함께 고른 탭이 있으면 모두 닫는다 (#159)
            panes.active.closeTabOrPicked()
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
    @objc func zipSelection(_ sender: Any?) { panes.active.zipSelection() }
    @objc func unzipSelection(_ sender: Any?) { panes.active.unzipSelection() }
    /// 편집 › 경로 복사 ⌥⌘C: 고른 것(없으면 지금 폴더)의 경로를 글자로 담는다
    @objc func copyPaths(_ sender: Any?) {
        // 찾는 중(키보드가 찾기 입력 칸에)이면 고른 결과의 경로를 담는다
        if search.isOpen, search.box.isEditing, search.copyPickedPaths() { return }
        panes.active.copyPaths()
    }
    /// 파일 › 맨 위에 고정: 고른 것을 이 폴더의 목록 맨 위에 둔다 (모두 고정돼 있으면 푼다)
    @objc func toggleTop(_ sender: Any?) { panes.active.toggleTop() }
    /// 파일 › 숨기기·숨김 풀기 ⌃⌘H (#191, Windows Ctrl+Shift+H)
    @objc func toggleHiddenItems(_ sender: Any?) { panes.active.toggleHiddenSelection() }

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

    @objc func toggleListTree(_ sender: Any?) { panes.active.toggleTree() }
    @objc func toggleHidden(_ sender: Any?) { panes.setShowHidden(!showHidden) }

    @objc func pickWorkspace(_ sender: NSMenuItem) { switchWorkspace(sender.tag) }

    @objc func find(_ sender: Any?) { search.open() }
    /// ⌥⌘F: 지금 폴더에서만 찾는다 (다시 누르면 전체로)
    @objc func findHere(_ sender: Any?) { search.openNarrowed() }
    /// ⇧⌘F: 지금 칸의 목록을 이름으로 거른다 (하위 폴더는 보지 않는다)
    @objc func filterHere(_ sender: Any?) { panes.active.beginFilter() }
    @objc func typePath(_ sender: Any?) { panes.active.beginAddress() }

    /// Esc가 칸에서 올라오면: 진행을 보이고 있는 파일 작업이나 압축 파일에서 꺼내기가 있으면 그만두고, 아니면 찾기가 열려 있으면 닫는다
    override func cancelOperation(_ sender: Any?) {
        if commands.isOpen { commands.close(); return }
        if panes.panes.contains(where: { $0.cancelFileOp() }) { return }
        if Extracting.cancel() { return }
        if panes.active.clearFilter() { return }
        if search.isOpen { search.close() }
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        let p = panes.active
        switch item.action {
        case #selector(togglePanel(_:)):
            item.state = panelShown ? .on : .off
            return true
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
        case #selector(unzipSelection(_:)):
            item.title = p.unzipTitle
            return p.unzipTargets != nil
        case #selector(moveToTrash(_:)), #selector(duplicateSelection(_:)), #selector(zipSelection(_:)): return (p.canChangeFiles || p.inArchive) && !p.selectedItems.isEmpty
        case #selector(setViewStop(_:)):
            item.state = p.tab.stop.rawValue == item.tag ? .on : .off
            return true
        case #selector(viewIcons(_:)):
            item.state = p.tab.stop.isIcons ? .on : .off
            return true
        case #selector(toggleListTree(_:)):
            item.state = p.tab.treeActive ? .on : .off
            return !p.tab.stop.isIcons && !p.tab.isStart && !p.inArchive && p.renaming == nil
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
            return !pinTargets.isEmpty
        case #selector(addFavorite(_:)):
            return !pinTargets.isEmpty
        case #selector(toggleCard(_:)):
            item.state = store.side(.card) ? .on : .off
            return true
        case #selector(toggleLinkZones(_:)):
            let on = store.side(.linkZones)
            item.state = on ? .on : .off
            // Link가 없으면 보일 구역이 없어 흐리게 둔다. 꺼 둔 것은 늘 다시 켤 수 있다
            return hasLinks || !on
        case #selector(togglePreviewPane(_:)):
            item.state = panes.previewOpen ? .on : .off
            return true
        case #selector(toggleTop(_:)):
            item.title = p.topTitle
            return p.topState != nil
        case #selector(toggleHiddenItems(_:)):
            item.title = p.hideTitle
            // 고른 것이 없어도 폴더에서는 켜 둔다: 누르면 "숨길 항목을 먼저 고르세요" (Windows와 같다)
            return p.hideState != nil || (p.selectedItems.isEmpty && p.canChangeFiles && !p.inArchive)
        default: return true
        }
    }
}

