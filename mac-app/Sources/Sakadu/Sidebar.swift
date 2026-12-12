import AppKit

/// 사이드바 (A안, Finder 구조): 맨 위에 작업 공간 메뉴, 그 아래 구역 셋.
/// - 고정한 곳: 지금 작업 공간에만 보이는 폴더·파일
/// - 즐겨찾기: 어느 공간에서나 보이는 것
/// - 위치: 붙어 있는 디스크
final class SidebarViewController: NSViewController {
    struct Row {
        var title: String
        var path: String
        var symbol: String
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

    /// 즐겨찾기·위치를 고정한 곳보다 위에 둔다 (사이드바 설정. 다음 reload부터 따른다)
    var commonFirst = false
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
    /// 폴더 줄 위에 파일 놓기 (창이 지금 칸에 잇는다): 놓으면 무엇을 할지(경로들, ⌥로 복사만인지, 놓을 폴더), 놓기
    var dropOperation: (([String], Bool, String) -> NSDragOperation)?
    var performDrop: (([String], Bool, String) -> Bool)?
    var onWorkspace: ((Int) -> Void)?
    /// 지금 칸의 폴더: 그 줄에 옅은 바탕
    var currentPath = "" { didSet { if currentPath != oldValue { outline.needsDisplay = true; outline.reloadData(); expandAll() } } }

    private let switcher = WorkspaceSwitch()
    private let outline = SidebarOutline()
    private let listScroll = NSScrollView()
    private var searchPanel: NSView?
    private var sections: [Section] = []
    private var rowItems: [ObjectIdentifier: (Section, Int)] = [:]
    private var boxes: [RowBox] = []

    override func loadView() {
        let v = NSView()
        switcher.translatesAutoresizingMaskIntoConstraints = false
        switcher.target = self
        switcher.action = #selector(showWorkspaceMenu)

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
        outline.onMenu = { [weak self] in self?.contextMenu(row: $0) }
        outline.onMiddle = { [weak self] in self?.openRowInTab($0) }
        outline.registerForDraggedTypes([.fileURL, Self.favoriteDragType])
        // 즐겨찾기 줄은 사이드바 안에서만 끌어 옮긴다 (밖으로는 끌려 나가지 않는다)
        outline.setDraggingSourceOperationMask(.move, forLocal: true)
        outline.setDraggingSourceOperationMask([], forLocal: false)
        outline.focusRingType = .none
        outline.setAccessibilityLabel("사이드바")

        v.addSubview(switcher)
        v.addSubview(scroll)
        NSLayoutConstraint.activate([
            // 시안: 작업 공간 메뉴가 신호등 바로 아래 (창 위에서 48 = 도구 막대 52 - 4)
            switcher.topAnchor.constraint(equalTo: v.safeAreaLayoutGuide.topAnchor, constant: Tok.spXS - Tok.spS),
            switcher.leadingAnchor.constraint(equalTo: v.leadingAnchor, constant: Tok.spS),
            switcher.trailingAnchor.constraint(equalTo: v.trailingAnchor, constant: -Tok.spS),
            switcher.heightAnchor.constraint(equalToConstant: Tok.ctrl),
            scroll.topAnchor.constraint(equalTo: switcher.bottomAnchor),  // 시안 .ws-switch: 아래 여백 없음
            scroll.leadingAnchor.constraint(equalTo: v.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: v.trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: v.bottomAnchor),
        ])
        view = v
    }

    // ── 찾기 결과 ──

    /// 찾기 결과 자리를 구역 목록과 같은 자리에 둔다 (처음엔 숨긴다)
    func setSearchPanel(_ p: NSView) {
        p.translatesAutoresizingMaskIntoConstraints = false
        p.isHidden = true
        view.addSubview(p)
        NSLayoutConstraint.activate([
            p.topAnchor.constraint(equalTo: listScroll.topAnchor),
            p.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            p.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            p.bottomAnchor.constraint(equalTo: view.bottomAnchor),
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
        for r in 0..<outline.numberOfRows {
            if let box = outline.item(atRow: r) as? RowBox, box.section.rows[box.index].path == path {
                return contextMenu(row: r)?.items.map(\.title) ?? []
            }
        }
        return []
    }

    /// 시험용: 디스크 줄의 남은 자리 글
    var debugDiskDetails: [String] { sections.flatMap { $0.rows.compactMap(\.detail) } }

    /// 시험용: 구역 이름과 줄 이름들
    /// 확인용: 작업 공간 단추가 그리는 기본 아이콘의 이름
    var debugSwitcherBuiltin: String? { switcher.builtin }
    var debugTitles: [String] { sections.flatMap { [$0.title] + $0.rows.map(\.title) } }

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
    }

    /// favorites가 nil이면(즐겨찾기 파일이 아직 없으면) 맥의 기본 폴더들을 보인다
    func reload(pins: [SideItem], favorites: [SideItem]?) {
        // 고정한 곳이 없으면 구역을 보이지 않는다: 고정하기(⌃⌘T)가 아직 없어서, 없는 단축키를 약속하는 안내 글을 두지 않는다
        // 이름을 따로 붙이지 않은 줄(저장된 이름이 경로 끝 그대로)은 탭·경로 막대와 같은 맥의 표시 이름으로 보인다 ("Library" → "라이브러리")
        func title(_ item: SideItem) -> String { item.name == (item.path as NSString).lastPathComponent ? Fmt.displayName(item.path) : item.name }
        let pinRows = pins.map { Row(title: title($0), path: $0.path, symbol: Self.symbol(for: $0.path, isDir: $0.isDir)) }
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
                    rows.append(Row(title: item.name, path: "", symbol: item.collapsed ? "chevron.right" : "chevron.down", groupHead: group, collapsed: item.collapsed))
                } else if !hidden {
                    rows.append(Row(title: title(item), path: item.path, symbol: Self.symbol(for: item.path, isDir: item.isDir), inGroup: group))
                }
            }
            return rows
        } ?? Self.defaultFavorites()
        // 고정한 곳(이 작업 공간의 것)과 즐겨찾기·위치(모든 공간의 것) 가운데 어느 쪽을 위에 둘지는 설정이 정한다
        let pinned = pinRows.isEmpty ? [] : [Section(key: "pinned", title: "고정한 곳", rows: pinRows)]
        let common = [Section(key: "favs", title: "즐겨찾기", rows: favs), Section(key: "places", title: "위치", rows: Self.places())]
        sections = commonFirst ? common + pinned : pinned + common
        boxes = sections.flatMap { s in s.rows.indices.map { RowBox(section: s, index: $0) } }
        outline.reloadData()
        expandAll()
    }

    private func expandAll() {
        for s in sections { outline.expandItem(s) }
    }

    /// 즐겨찾기를 아직 만들지 않았을 때 보일 맥 기본 폴더 (저장하지 않는다)
    static func defaultFavorites() -> [Row] {
        let home = NSHomeDirectory()
        let list: [(String, String)] = [
            (home, "house"), (home + "/Desktop", "menubar.dock.rectangle"), (home + "/Documents", "doc"),
            (home + "/Downloads", "arrow.down.circle"), ("/Applications", "app"),
        ]
        // 그림은 저장한 즐겨찾기와 같은 곳에서 정한다: 처음 하나를 넣었을 때 줄의 그림이 바뀌지 않게
        return list.filter { FileManager.default.fileExists(atPath: $0.0) }.map { Row(title: Fmt.displayName($0.0), path: $0.0, symbol: symbol(for: $0.0, isDir: true)) }
    }

    static func places() -> [Row] {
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
            let symbol = v?.volumeIsLocal == false ? "server.rack" : (v?.volumeIsRemovable == true ? "externaldrive" : "internaldrive")
            // 꺼낼 수 있는 것: 시스템이 꺼낼 수 있다고 한 디스크, 네트워크 디스크, 안에 달리지 않은 디스크. 시동 디스크는 아니다
            let ejectable = u.path != "/" && (v?.volumeIsEjectable == true || v?.volumeIsLocal == false || v?.volumeIsInternal == false)
            return Row(title: name, path: u.path, symbol: symbol, usage: usage, detail: detail, ejectable: ejectable)
        }
    }

    static func symbol(for path: String, isDir: Bool) -> String {
        let home = NSHomeDirectory()
        switch path {
        case home: return "house"
        case home + "/Desktop": return "menubar.dock.rectangle"
        case home + "/Documents": return "doc"
        case home + "/Downloads": return "arrow.down.circle"
        case home + "/Pictures": return "photo"
        case "/Applications": return "app"  // square.grid.2x2는 아이콘 보기의 기호다
        default: return isDir ? "folder" : "doc"
        }
    }

    // ── 동작 ──

    @objc private func clicked() {
        openRow(outline.clickedRow, flip: NSApp.currentEvent?.modifierFlags.contains(.command) == true)
        outline.deselectAll(nil)  // 마우스로 누른 줄에 키보드 선택 표시를 남기지 않는다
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
        guard !row.isPlaceholder, !row.path.isEmpty else { return nil }
        _ = add("열기", #selector(menuOpen(_:)))
        _ = add("새 탭에서 열기", #selector(menuOpenInTab(_:)))
        if box.section.key == "pinned" {
            menu.addItem(.separator())
            _ = add("이름 바꾸기…", #selector(menuRenamePin(_:)))
            _ = add("즐겨찾기로 옮기기", #selector(menuPinToFavorites(_:)))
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

    /// 즐겨찾기 구역(key를 주면 그 구역)에서 그 조건에 맞는 줄의 번호 (목록의 줄 번호)
    private func favoriteRow(in key: String = "favs", where match: (Row) -> Bool) -> Int? {
        (0..<outline.numberOfRows).first { r in
            guard let box = outline.item(atRow: r) as? RowBox, box.section.key == key else { return false }
            return match(box.section.rows[box.index])
        }
    }

    /// r번째 줄의 이름 자리에 입력 칸을 띄운다. Return이나 다른 곳을 누르면 (이름이 바뀌었을 때만) commit을 부르고, Esc면 그만둔다
    private func beginRowRename(row r: Int, commit: @escaping (String) -> Void) {
        guard let box = outline.item(atRow: r) as? RowBox else { return }
        let row = box.section.rows[box.index]
        outline.scrollRowToVisible(r)
        let f = NSTextField(string: row.title)
        f.font = TypeStyle.body.font
        f.isBordered = false
        f.drawsBackground = true
        f.backgroundColor = .textBackgroundColor
        f.focusRingType = .exterior
        f.usesSingleLineMode = true
        f.lineBreakMode = .byTruncatingTail
        f.delegate = self
        f.setAccessibilityLabel(box.section.key == "pinned" ? "고정한 곳 이름" : row.groupHead == nil ? "즐겨찾기 이름" : "그룹 이름")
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
                if let box = item as? RowBox, box.section.rows[box.index].title == title { return contextMenu(row: r) }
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
        if let r = (0..<outline.numberOfRows).first(where: { ((outline.item(atRow: $0) as? RowBox).map { $0.section.rows[$0.index].title }) == title }) { openRow(r, flip: command) }
    }
    /// 확인용: 그 경로의 줄을 누른 것처럼 (command: ⌘를 누른 채)
    func debugClick(path: String, command: Bool = false) {
        if let r = (0..<outline.numberOfRows).first(where: { ((outline.item(atRow: $0) as? RowBox).map { $0.section.rows[$0.index].path }) == path }) { openRow(r, flip: command) }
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

    /// 위치 구역만 다시 읽는다 (디스크를 꺼낸 뒤)
    private func reloadPlaces() {
        guard let i = sections.firstIndex(where: { $0.key == "places" }) else { return }
        sections[i] = Section(key: "places", title: "위치", rows: Self.places())
        boxes = sections.flatMap { s in s.rows.indices.map { RowBox(section: s, index: $0) } }
        outline.reloadData()
        expandAll()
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
        guard let r = (0..<outline.numberOfRows).first(where: { ((outline.item(atRow: $0) as? RowBox).map { $0.section.rows[$0.index].title }) == title }),
              let item = outline.item(atRow: r), let board = outlineView(outline, pasteboardWriterForItem: item) as? NSPasteboardItem else { return false }
        return FavoriteDrag(text: board.string(forType: Self.favoriteDragType)) == favoriteDrag(of: item)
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
        if favoritesSection(item) != nil { return addFavorites?(FileDrag.paths(info)) ?? false }
        guard index == NSOutlineViewDropOnItemIndex, let dest = dropFolder(item) else { return false }
        return performDrop?(FileDrag.paths(info), FileDrag.copyOnly(info), dest) ?? false
    }

    /// 확인용: 즐겨찾기 구역 위로 끌고 온 것처럼 / 놓은 것처럼
    func debugDragOverFavorites(_ paths: [String]) -> Bool { canAddFavorites?(paths) == true }
    func debugDropOnFavorites(_ paths: [String]) -> Bool { addFavorites?(paths) ?? false }

    /// 확인용: r번째 줄 위로 끌고 온 것처럼 / 놓은 것처럼 (줄 번호는 구역 이름도 센다)
    func debugDragOver(_ paths: [String], row r: Int) -> NSDragOperation {
        guard let dest = dropFolder(outline.item(atRow: r)) else { return [] }
        return dropOperation?(paths, false, dest) ?? []
    }
    func debugDrop(_ paths: [String], row r: Int) -> Bool {
        guard let dest = dropFolder(outline.item(atRow: r)) else { return false }
        return performDrop?(paths, false, dest) ?? false
    }
    /// 확인용: 그 경로의 줄 번호
    func debugRow(path: String) -> Int? {
        (0..<outline.numberOfRows).first { ((outline.item(atRow: $0) as? RowBox).map { $0.section.rows[$0.index].path }) == path }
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
        guard !row.isPlaceholder, !row.path.isEmpty else { return }
        onPick?(row.path, flip)
    }

    /// 가운데 단추: 그 줄의 폴더를 새 탭에서 연다 (설정과 상관없이. 우클릭 › 새 탭에서 열기와 같다)
    private func openRowInTab(_ r: Int) {
        guard r >= 0, let box = outline.item(atRow: r) as? RowBox else { return }
        let row = box.section.rows[box.index]
        var isDir: ObjCBool = false
        guard row.groupHead == nil, !row.isPlaceholder, !row.path.isEmpty,
              FileManager.default.fileExists(atPath: row.path, isDirectory: &isDir), isDir.boolValue else { return }
        onOpenInTab?(row.path)
    }

    /// 확인용: 그 경로의 줄을 가운데 단추로 누른 것처럼
    func debugMiddleClick(path: String) {
        if let r = (0..<outline.numberOfRows).first(where: { ((outline.item(atRow: $0) as? RowBox).map { $0.section.rows[$0.index].path }) == path }) { openRowInTab(r) }
    }

    /// 확인용: 줄을 키보드로 고르고 Return을 누른 것처럼
    func debugSelectAndOpen(path: String) -> Bool {
        for r in 0..<outline.numberOfRows {
            guard let box = outline.item(atRow: r) as? RowBox, box.section.rows[box.index].path == path else { continue }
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
        let f = NSTextField(string: switcher.name)
        f.font = TypeStyle.title.font
        f.isBordered = false
        f.drawsBackground = true
        f.backgroundColor = .textBackgroundColor
        f.focusRingType = .exterior
        f.usesSingleLineMode = true
        f.lineBreakMode = .byTruncatingTail
        f.delegate = self
        f.setAccessibilityLabel("작업 공간 이름")
        f.frame = switcher.convert(switcher.nameRect, to: view).insetBy(dx: -2, dy: -2)
        view.addSubview(f)
        nameField = f
        nameCommit = commit
        switcher.isEditing = true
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
        if hadFocus { view.window?.makeFirstResponder(outline) }
        if commit { done?(text) }
    }

    var isRenamingWorkspace: Bool { nameField != nil }

    /// 확인용: 이름 칸에 글을 넣고 Return을 누른 것처럼 / Esc를 누른 것처럼
    func debugCommitRename(_ text: String) {
        nameField?.stringValue = text
        endWorkspaceRename(commit: true)
    }
    func debugCancelRename() { endWorkspaceRename(commit: false) }

    @objc private func showWorkspaceMenu() {
        endWorkspaceRename(commit: true)
        let menu = workspaceMenu()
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
        [("새 작업 공간", #selector(MainWindowController.newWorkspace(_:))),
         ("이름 바꾸기…", #selector(MainWindowController.renameWorkspace(_:))),
         ("작업 공간 지우기…", #selector(MainWindowController.deleteWorkspace(_:)))]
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
        return boxes.first { $0.section === s && $0.index == index }!
    }

    func outlineView(_ outlineView: NSOutlineView, isItemExpandable item: Any) -> Bool { item is Section }

    func outlineView(_ outlineView: NSOutlineView, isGroupItem item: Any) -> Bool { item is Section }

    /// 글자를 치면 그 이름으로 시작하는 줄로 간다 (맥 목록의 기본 동작에 이름만 알려 준다). 구역 이름과 안내 글은 뺀다
    func outlineView(_ outlineView: NSOutlineView, typeSelectStringFor tableColumn: NSTableColumn?, item: Any) -> String? {
        guard let box = item as? RowBox else { return nil }
        let row = box.section.rows[box.index]
        return row.isPlaceholder ? nil : row.title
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
        return row.groupHead != nil || (!row.isPlaceholder && !row.path.isEmpty)
    }

    func outlineView(_ outlineView: NSOutlineView, heightOfRowByItem item: Any) -> CGFloat {
        if let s = item as? Section { return s === sections.first ? Tok.spS + TypeStyle.label.line + Tok.spXS : Tok.spL + TypeStyle.label.line + Tok.spXS }
        return Tok.row
    }

    func outlineView(_ outlineView: NSOutlineView, viewFor tableColumn: NSTableColumn?, item: Any) -> NSView? {
        if let s = item as? Section {
            let v = SectionHeaderView()
            v.title = s.title
            return v
        }
        guard let box = item as? RowBox else { return nil }
        let row = box.section.rows[box.index]
        let v = SidebarRowView()
        v.configure(row)
        // 디스크 줄은 막대만으로는 값을 알 수 없다: 남은 자리를 이름표와 VoiceOver로 알린다
        v.toolTip = row.detail ?? (row.path.isEmpty ? nil : row.path)
        if let d = row.detail {
            v.setAccessibilityElement(true)
            v.setAccessibilityRole(.staticText)
            v.setAccessibilityLabel("\(row.title), \(d)")
        }
        // 그룹 머리 줄: 꺾쇠만으로는 접혔는지 들리지 않는다
        if row.groupHead != nil {
            v.toolTip = nil
            v.setAccessibilityElement(true)
            v.setAccessibilityRole(.staticText)
            v.setAccessibilityLabel("\(row.title) 그룹, \(row.collapsed ? "접힘" : "펼침")")
        }
        return v
    }

    func outlineView(_ outlineView: NSOutlineView, rowViewForItem item: Any) -> NSTableRowView? {
        let r = SidebarRowBackground()
        if let box = item as? RowBox { r.isCurrent = !box.section.rows[box.index].path.isEmpty && box.section.rows[box.index].path == currentPath }
        return r
    }
}

/// 구역 이름: 11pt 굵게, 흐린 색 (T_LABEL, 시안 .sb-h)
final class SectionHeaderView: NSView {
    var title = "" { didSet { needsDisplay = true } }
    override var isFlipped: Bool { true }
    override func draw(_ dirtyRect: NSRect) {
        let r = NSRect(x: Tok.spL, y: bounds.height - Tok.spXS - TypeStyle.label.line, width: bounds.width - Tok.spL - Tok.spM, height: TypeStyle.label.line)
        (title as NSString).draw(with: r, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: TypeStyle.label.attrs(Pal.dim))
    }
}

/// 사이드바 줄: 아이콘 16(강조 색) + 13pt 이름. 양옆 8 띄우고 안쪽 8 (시안 .sb-row)
final class SidebarRowView: NSView {
    private let icon = NSImageView()
    private let label = NSTextField(labelWithString: "")
    private var usage: Double?
    private var withIcon: NSLayoutConstraint!
    private var withoutIcon: NSLayoutConstraint!

    override init(frame: NSRect) {
        super.init(frame: frame)
        for v in [icon, label] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        label.lineBreakMode = .byTruncatingTail
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        iconLeading = icon.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL)
        NSLayoutConstraint.activate([
            iconLeading,
            icon.centerYAnchor.constraint(equalTo: centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: Tok.icon + 2),
            label.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        withIcon = label.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: Tok.spS - 2)
        withoutIcon = label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL)
        trailing = label.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Tok.spM)
        withIcon.isActive = true
        trailing.isActive = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private var trailing: NSLayoutConstraint!
    private var iconLeading: NSLayoutConstraint!

    /// 그룹 안의 줄을 들여 쓰는 너비
    static let groupIndent: CGFloat = 14
    /// 그 줄의 이름이 시작하는 자리 (이름을 고칠 때 입력 칸이 여기에 뜬다)
    static func labelX(_ row: SidebarViewController.Row) -> CGFloat {
        Tok.spL + (row.inGroup != nil ? groupIndent : 0) + Tok.icon + 2 + Tok.spS - 2
    }

    private var row: SidebarViewController.Row?
    /// 놓을 곳으로 강조한 줄: 선택 색 바탕 위라 글자와 아이콘을 밝게
    var dropLit = false { didSet { if dropLit != oldValue, let row { configure(row) } } }

    func configure(_ row: SidebarViewController.Row) {
        self.row = row
        withIcon.isActive = !row.isPlaceholder
        withoutIcon.isActive = row.isPlaceholder
        // 디스크 사용량 막대 자리를 비워 둔다
        trailing.constant = row.usage == nil ? -Tok.spM : -(Tok.spL + 32 + Tok.spS)
        iconLeading.constant = Tok.spL + (row.inGroup != nil ? Self.groupIndent : 0)
        if row.isPlaceholder {
            icon.image = nil
            label.attributedStringValue = NSAttributedString(string: row.title, attributes: TypeStyle.small.attrs(Pal.dim))
        } else if row.groupHead != nil {
            // 그룹 머리 줄: 꺾쇠와 이름을 한 단 흐리게 (줄보다 조용하게)
            icon.image = .symbol(row.symbol, nil, size: 10, weight: .semibold)
            icon.contentTintColor = dropLit ? .alternateSelectedControlTextColor : Pal.dim
            label.attributedStringValue = NSAttributedString(string: row.title, attributes: TypeStyle.body.attrs(dropLit ? .alternateSelectedControlTextColor : Pal.dim))
        } else {
            icon.image = .symbol(row.symbol, row.title, size: 14)
            icon.contentTintColor = dropLit ? .alternateSelectedControlTextColor : .controlAccentColor
            label.attributedStringValue = NSAttributedString(string: row.title, attributes: TypeStyle.body.attrs(dropLit ? .alternateSelectedControlTextColor : Pal.text))
        }
        usage = row.usage
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        // 디스크 사용량 막대 (32×4, 시안 .usage)
        guard let u = usage else { return }
        let r = NSRect(x: bounds.width - Tok.spL - 32, y: bounds.midY - 2, width: 32, height: 4)
        Pal.sepStrong.setFill()
        NSBezierPath(roundedRect: r, xRadius: 2, yRadius: 2).fill()
        Pal.dim.setFill()
        NSBezierPath(roundedRect: NSRect(x: r.minX, y: r.minY, width: max(4, r.width * u), height: r.height), xRadius: 2, yRadius: 2).fill()
    }
}

/// 지금 폴더 줄의 옅은 바탕 (시안 .sb-row.cur: press 색)
final class SidebarRowBackground: NSTableRowView {
    var isCurrent = false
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
        let r = bounds.insetBy(dx: Tok.spS, dy: 0)
        if isCurrent {
            Pal.press.setFill()
            NSBezierPath(roundedRect: r, xRadius: Tok.rRow, yRadius: Tok.rRow).fill()
        }
        // 키보드로 고른 줄: 사이드바에 키보드가 있을 때만 강조 색 테두리
        if isSelected, let table = superview as? NSTableView, table.window?.firstResponder === table {
            NSColor.controlAccentColor.setStroke()
            let ring = NSBezierPath(roundedRect: r.insetBy(dx: 1, dy: 1), xRadius: Tok.rRow - 1, yRadius: Tok.rRow - 1)
            ring.lineWidth = 2
            ring.stroke()
        }
    }
}

/// 작업 공간 메뉴 단추 (시안 .ws-switch): 색 타일 20 + 이름(15pt 굵게) + 아래 꺾쇠. 높이 32, 둥글기 10
final class WorkspaceSwitch: NSControl {
    var name = "" { didSet { needsDisplay = true; setAccessibilityLabel("작업 공간: \(name)") } }
    var color: NSColor = .controlAccentColor { didSet { needsDisplay = true } }
    /// 고른 아이콘의 경로 (없으면 기본 그림)
    var icon: String? { didSet { needsDisplay = true } }
    /// 고른 기본 아이콘의 이름
    var builtin: String? { didSet { needsDisplay = true } }
    var isOpen = false { didSet { needsDisplay = true } }
    /// 이름을 고치는 중: 이름은 그 자리의 입력 칸이 보인다
    var isEditing = false { didSet { needsDisplay = true } }
    private var hovering = false { didSet { needsDisplay = true } }

    /// 이름을 그리는 자리 (고칠 때 입력 칸이 여기에 뜬다)
    var nameRect: NSRect {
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

    /// 작업 공간 그림: 고른 그림 파일이 있으면 그 그림(모서리를 둥글려), 아니면 공간 색 바탕에 흰 그림
    /// (고른 기본 아이콘 builtin이 있으면 그것, 없으면 겹친 네모)
    static func tile(color: NSColor, side: CGFloat, icon: String? = nil, builtin: String? = nil) -> NSImage {
        let picture = icon.flatMap(picture(at:))
        return NSImage(size: NSSize(width: side, height: side), flipped: false) { r in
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
            // 일간·월간·연간은 글자로 그린다 (Windows와 같은 모습: 日·月·年)
            if let letter = builtin.flatMap(BuiltinArt.letter(for:)) {
                let text = NSAttributedString(string: letter, attributes: [.font: NSFont.systemFont(ofSize: side * 0.62, weight: .semibold), .foregroundColor: NSColor.white])
                let size = text.size()
                text.draw(at: NSPoint(x: r.midX - size.width / 2, y: r.midY - size.height / 2))
                return true
            }
            let config = NSImage.SymbolConfiguration(pointSize: side * 0.55, weight: .semibold).applying(.init(paletteColors: [.white]))
            let symbol = builtin.flatMap(BuiltinArt.symbol(for:)) ?? BuiltinArt.plain
            if let g = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?.withSymbolConfiguration(config) {
                // 넓적한 그림도 판 안에 들게 줄인다
                let s = min(1, side * 0.78 / max(g.size.width, g.size.height, 1))
                let fit = NSSize(width: g.size.width * s, height: g.size.height * s)
                g.draw(in: NSRect(x: r.midX - fit.width / 2, y: r.midY - fit.height / 2, width: fit.width, height: fit.height))
            }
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
        let config = NSImage.SymbolConfiguration(pointSize: 9, weight: .semibold).applying(.init(paletteColors: [Pal.dim]))
        if let c = NSImage(systemSymbolName: "chevron.down", accessibilityDescription: nil)?.withSymbolConfiguration(config) {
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
        hovering = true
        Tip.shared.schedule(for: self, name: "작업 공간 바꾸기", key: "⌃1~9")
    }

    override func mouseExited(with event: NSEvent) {
        hovering = false
        Tip.shared.cancel(for: self)
    }

    override func mouseDown(with event: NSEvent) {
        Tip.shared.cancel(for: self)
        sendAction(action, to: target)
    }

    override func accessibilityPerformPress() -> Bool {
        sendAction(action, to: target)
    }
}

/// 고를 수 있는 기본 아이콘의 맥 그림 (이름은 공용 코드 ws_icon::BUILTIN의 것. 공용 코드의 글자 번호는 Windows 글꼴의 것이라
/// 맥에서는 같은 뜻의 맥 기본 그림으로 짝짓는다). 목록에 새 이름이 생겼는데 여기 없으면 겹친 네모로 보인다 (시험이 알린다)
enum BuiltinArt {
    /// 아이콘을 고르지 않은 공간의 그림
    static let plain = "square.on.square"

    /// 글자로 그리는 것 (Windows와 같은 글자)
    static func letter(for id: String) -> String? { letters[id] }
    /// 맥 기본 그림의 이름
    static func symbol(for id: String) -> String? { symbols[id] }

    private static let letters = ["day": "日", "month": "月", "year": "年"]
    private static let symbols = [
        // 업무
        "project": "folder", "coupon": "ticket", "campaign": "megaphone", "marketing": "chart.line.uptrend.xyaxis", "accounting": "function",
        "sales": "banknote", "analytics": "chart.bar", "report": "doc.text", "todo": "checklist", "payment": "creditcard",
        "finance": "building.columns", "order": "cart", "stock": "shippingbox", "customer": "person", "team": "person.3",
        "meeting": "bubble.left.and.bubble.right", "support": "headphones", "idea": "lightbulb", "deadline": "alarm", "urgent": "exclamationmark.triangle",
        // 일상
        "home": "house", "document": "doc", "picture": "photo", "music": "music.note", "video": "film",
        "download": "arrow.down.circle", "code": "chevron.left.forwardslash.chevron.right", "game": "gamecontroller", "globe": "globe", "people": "person.2",
        "mail": "envelope", "calendar": "calendar", "shop": "bag", "study": "book", "heart": "heart",
        "star": "star", "cloud": "cloud",
    ]
}
