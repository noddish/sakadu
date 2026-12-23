import AppKit

/// 칸 아래의 Link 구역. 연 폴더에 따라 둘 가운데 하나다 (#168, Windows와 같다):
/// - 묶인 폴더: 그 폴더가 묶인 Link의 파일 (Link가 여럿이면 위에서 고른다). 몇 폴더에서만 보는 파일은 누구와 보는지 이름표가 붙는다
/// - Link 폴더 자체: 연결된 폴더마다 머리글과 그 폴더의 파일 (머리글을 누르면 접고 펼친다)
/// 일반 목록의 선택·전체 선택은 여기로 넘어오지 않는다. 항목을 누르면 실제 폴더에서 그 항목을 고른다.
final class LinkShelf: NSView {
    weak var pane: PaneViewController?
    private let picker = NSPopUpButton(frame: .zero, pullsDown: false)
    private let open = NSButton(title: "열기", target: nil, action: nil)
    private let title = NSTextField(labelWithString: "")
    private let scroll = NSScrollView()
    private let table = LinkShelfTable()
    private var links: [FolderLink] = []
    private var listing: Listing?
    private var generation = 0
    private weak var source: Listing?
    /// 연 폴더 (묶인 폴더이거나 Link 폴더)
    private var place = ""
    private var hiddenFiles = false
    private var sort = SortOrder()
    private lazy var height = heightAnchor.constraint(equalToConstant: 0)
    /// Link 폴더를 연 칸에서 이 구역이 차지할 수 있는 몫 (칸이 놓는다. 나머지는 Link 폴더의 목록)
    var cap: NSLayoutConstraint?
    static let maxShare: CGFloat = 0.5
    /// 묶인 폴더에서는 좁은 칸의 목록이 가려지지 않게 이 줄 수까지만
    private static let memberRows = 3

    /// 묶인 폴더를 열었을 때 보이는 Link
    var current: FolderLink? { links.indices.contains(picker.indexOfSelectedItem) ? links[picker.indexOfSelectedItem] : nil }
    /// 그 Link에서 보이는 항목 수
    var count: Int { listing?.count ?? 0 }

    /// Link 폴더를 열었을 때의 그 Link와, 연결된 폴더마다 읽은 것
    private(set) var hub: FolderLink?
    private struct Part {
        let path: String
        let name: String
        var listing: Listing?
        var error: String?
        /// 읽기를 시작한 차례 (다시 읽기 시작했으면 앞의 결과는 버린다)
        var turn = 0
    }
    private var parts: [Part] = []
    /// 접은 연결된 폴더 (칸이 살아 있는 동안)
    private var closed: Set<String> = []
    /// 다른 서버에 있는 연결된 폴더: 누르기 전에는 읽지도 지켜보지도 않는다 (Windows와 같다. 꺼진 서버를 기다리지 않게)
    private var remote: Set<String> = []
    /// 그 가운데 이 폴더를 연 뒤로 누른 것
    private var pressed: Set<String> = []
    /// 확인용: 다른 서버에 있는 것으로 볼 연결된 폴더
    var debugRemote: Set<String>?
    private enum Line: Equatable { case head(Int), item(Int, Int), note(Int) }
    private var lines: [Line] = []
    /// 고른 것의 경로와, 줄을 다시 채우는 중인지 (사용자가 고른 것이 아니다)
    private var picked: Set<String> = []
    private var refilling = false
    /// 끌어 온 것을 놓을 연결된 폴더 (머리글을 강조한다)
    private var hot: Int? {
        didSet {
            guard hot != oldValue else { return }
            for i in [oldValue, hot].compactMap({ $0 }) {
                guard let row = lines.firstIndex(of: .head(i)), row < table.numberOfRows else { continue }
                table.rowView(atRow: row, makeIfNecessary: false)?.isTargetForDropOperation = i == hot
            }
        }
    }

    init() {
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = false
        isHidden = true
        picker.target = self
        picker.action = #selector(choose)
        picker.setAccessibilityLabel("Link")
        picker.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        open.target = self
        open.action = #selector(openFolder)
        open.bezelStyle = .rounded
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        table.style = .plain
        table.headerView = nil
        table.rowHeight = Tok.row
        table.intercellSpacing = .zero
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        table.allowsMultipleSelection = true
        table.allowsTypeSelect = false
        let col = NSTableColumn(identifier: .init("file"))
        col.minWidth = 40
        col.resizingMask = .autoresizingMask
        table.addTableColumn(col)
        table.target = self
        table.action = #selector(clicked)
        table.dataSource = self
        table.delegate = self
        table.onMenu = { [weak self] in self?.contextMenu(row: $0) }
        table.onFocus = { [weak self] in self?.pane?.becameActive() }
        table.setAccessibilityLabel("Link 파일")
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        for v in [picker, open, title, scroll] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        let contentTop = scroll.topAnchor.constraint(equalTo: topAnchor, constant: Tok.row + Tok.spS)
        contentTop.priority = .defaultHigh
        // 칸의 몫(cap)에 걸리면 그만큼 줄고 안에서 스크롤한다
        height.priority = .init(NSLayoutConstraint.Priority.defaultHigh.rawValue + 100)
        NSLayoutConstraint.activate([
            height,
            picker.topAnchor.constraint(equalTo: topAnchor, constant: Tok.spXS),
            picker.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spS),
            open.leadingAnchor.constraint(equalTo: picker.trailingAnchor, constant: Tok.spS),
            open.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spS),
            open.centerYAnchor.constraint(equalTo: picker.centerYAnchor),
            title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spL),
            title.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -Tok.spL),
            title.centerYAnchor.constraint(equalTo: picker.centerYAnchor),
            contentTop,
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        registerForDraggedTypes([.fileURL])
        NotificationCenter.default.addObserver(self, selector: #selector(changed), name: .sakaduLinksChanged, object: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    @objc private func changed() { pane?.refreshLinks(force: true) }

    // ── 읽기 ──

    /// 연 폴더 path의 구역을 읽는다 (nil이면 치운다). 묶인 폴더도 Link 폴더도 아니면 보이지 않는다
    func load(place path: String?, showHidden: Bool, order: SortOrder, force: Bool = false) {
        if !force, let path, path == place, let source, pane?.tab.listing === source, order == sort, hiddenFiles == showHidden { return }
        source = pane?.tab.listing
        generation += 1
        let request = generation
        let previous = current?.id
        hiddenFiles = showHidden
        sort = order
        if place != path || path == nil {
            links = []
            picker.removeAllItems()
            listing = nil
            hub = nil
            parts = []
            pressed = []
            place = path ?? ""
            refill()
        }
        guard let path else { return }
        Task { [weak self] in
            let (found, folder, far) = await Task.detached { () -> ([FolderLink], FolderLink?, Set<String>) in
                let found = FolderLink.list(member: path)
                let folder = found.isEmpty ? FolderLink.of(folder: path) : nil
                return (found, folder, folder?.remoteMembers ?? [])
            }.value
            guard let self, request == generation else { return }
            remote = debugRemote ?? far
            links = found
            picker.removeAllItems()
            for link in found {
                let title = "Link · " + link.name + (link.available ? "" : " (사용할 수 없음)")
                let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
                item.toolTip = link.path
                picker.menu?.addItem(item)
            }
            if !found.isEmpty { picker.selectItem(at: found.firstIndex { $0.id == previous } ?? 0) }
            showHub(folder?.available == true ? folder : nil)
            choose()
        }
    }

    /// 묶인 폴더에서 고른 Link의 파일을 읽는다
    @objc private func choose() {
        generation += 1
        // 같은 Link를 다시 읽는 동안에는 앞의 목록을 그대로 둔다 (깜빡이지 않게)
        if current?.available != true || listing?.path != current?.path { listing = nil }
        refill()
        pane?.syncLinkWatch()
        if hub != nil {
            for i in parts.indices { read(i) }
            return
        }
        guard let link = current, link.available else { return }
        readShared(link)
    }

    /// 묶인 폴더에서 보는 Link의 파일을 읽는다
    private func readShared(_ link: FolderLink) {
        let request = generation, show = hiddenFiles, order = sort, watch = pane?.watch, here = link.here ?? place, dirs = watchDirs
        Task { [weak self] in
            let result = await Task.detached { () -> Listing? in
                dirs.forEach { watch?.wait($0) }
                return try? Listing.loadLink(link, member: here, showHidden: show, sort: order).get()
            }.value
            guard let self, request == generation else { return }
            listing = result
            refill()
            // 섞은 범위 폴더의 바뀜도 지켜본다
            let now = watchDirs
            if now != dirs { pane?.syncLinkWatch() }
            // 범위 폴더는 읽어야 알 수 있다: 새로 지켜보는 것이 있으면, 지켜보기 전에 바뀐 것을 놓치지 않게 한 번 더 읽는다
            if now.contains(where: { !dirs.contains($0) }) { readShared(link) }
        }
    }

    /// Link 폴더를 열었다: 연결된 폴더마다 자리를 잡는다. 전에 읽은 것은 새로 읽을 때까지 그대로 보인다
    private func showHub(_ link: FolderLink?) {
        let old = parts, members = link?.members ?? []
        hub = link
        parts = members.map { path in
            var part = old.first { $0.path == path } ?? Part(path: path, name: Self.shortName(path, among: members))
            part.turn += 1
            return part
        }
    }

    /// 폴더를 짧게 부르는 이름. 끝 이름이 같은 폴더가 또 있으면 바로 위 폴더를 붙인다 ("봄/원고")
    static func shortName(_ path: String, among all: [String]) -> String {
        let name = (path as NSString).lastPathComponent
        guard all.filter({ ($0 as NSString).lastPathComponent == name }).count > 1 else { return name }
        return ((path as NSString).deletingLastPathComponent as NSString).lastPathComponent + "/" + name
    }

    /// 다른 서버에 있어 누르기를 기다린다
    private func waits(_ path: String) -> Bool { remote.contains(path) && !pressed.contains(path) }

    /// 머리글만 보인다: 접었거나, 누르기를 기다린다
    private func shut(_ path: String) -> Bool { closed.contains(path) || waits(path) }

    /// 연결된 폴더 하나를 읽는다 (머리글만 보이면 읽지 않는다)
    private func read(_ i: Int) {
        guard let link = hub, parts.indices.contains(i), !shut(parts[i].path) else { return }
        parts[i].turn += 1
        let turn = parts[i].turn, path = parts[i].path, show = hiddenFiles, order = sort, watch = pane?.watch
        Task { [weak self] in
            let result = await Task.detached(priority: .userInitiated) { () -> Result<Listing, CoreError> in
                watch?.wait(path)
                return Listing.loadMember(path, of: link, showHidden: show, sort: order)
            }.value
            guard let self, hub?.id == link.id, parts.indices.contains(i), parts[i].path == path, parts[i].turn == turn else { return }
            switch result {
            case .success(let l): (parts[i].listing, parts[i].error) = (l, nil)
            case .failure(let e): (parts[i].listing, parts[i].error) = (nil, e.message)
            }
            refill()
        }
    }

    /// 지켜볼 폴더: 묶인 폴더에서는 Link 폴더와 섞은 범위 폴더, Link 폴더에서는 펼친 연결된 폴더
    var watchDirs: [String] {
        if hub != nil { return parts.map(\.path).filter { !shut($0) } }
        guard let link = current, link.available else { return [] }
        return [link.path] + (listing?.parts ?? [])
    }

    /// 지켜보던 폴더 dir이 바뀌었다: 여기에 보이는 것이면 다시 읽는다
    func folderChanged(_ dir: String) {
        guard watchDirs.contains(dir) else { return }
        if hub == nil { pane?.refreshLinks(force: true) } else if let i = parts.firstIndex(where: { $0.path == dir }) { read(i) }
    }

    // ── 보이기 ──

    private func refill() {
        lines = hub == nil ? [] : parts.indices.flatMap { i -> [Line] in
            guard !shut(parts[i].path) else { return [.head(i)] }
            guard let l = parts[i].listing, l.count > 0 else { return [.head(i), .note(i)] }
            return [Line.head(i)] + (0..<l.count).map { Line.item(i, $0) }
        }
        hot = nil
        open.isEnabled = current?.available == true
        picker.toolTip = current?.path
        picker.isHidden = hub != nil
        open.isHidden = hub != nil
        title.isHidden = hub == nil
        title.attributedStringValue = NSAttributedString(string: "연결된 폴더 \(parts.count)개", attributes: TypeStyle.label.attrs(Pal.dim))
        isHidden = links.isEmpty && hub == nil
        cap?.isActive = hub != nil
        // 숨긴 상태에서는 높이 0
        let rows = hub == nil ? min(count, Self.memberRows) : lines.count
        height.constant = isHidden ? 0 : Tok.spS + Tok.row * CGFloat(1 + rows)
        table.backgroundColor = Pal.pane
        // 다시 읽어도 고른 것은 그대로 (고른 채 거듭 붙여 넣어도 같은 구역으로 가게)
        refilling = true
        table.reloadData()
        let keep = picked.isEmpty ? [] : (0..<table.numberOfRows).filter { r in item(at: r).map { picked.contains($0.list[$0.index].path) } ?? false }
        table.selectRowIndexes(IndexSet(keep), byExtendingSelection: false)
        refilling = false
        notePicked()
        table.sizeLastColumnToFit()
    }

    /// 고른 줄의 경로를 적어 둔다
    private func notePicked() { picked = Set(table.selectedRowIndexes.compactMap { item(at: $0).map { $0.list[$0.index].path } }) }

    /// 그 줄의 항목과 그것이 든 목록
    private func item(at row: Int) -> (list: Listing, index: Int)? {
        if hub == nil {
            guard let listing, (0..<listing.count).contains(row) else { return nil }
            return (listing, row)
        }
        guard lines.indices.contains(row), case .item(let i, let k) = lines[row], let l = parts[i].listing, k < l.count else { return nil }
        return (l, k)
    }

    private func toggle(_ i: Int) {
        let path = parts[i].path
        if shut(path) {
            closed.remove(path)
            pressed.insert(path)
        } else {
            closed.insert(path)
        }
        refill()
        pane?.syncLinkWatch()
        read(i)
    }

    // ── 누르기 ──

    @objc private func openFolder() {
        if let link = current { pane?.openLink(link) }
    }

    @objc private func clicked() {
        // ⌘·⇧를 누른 채면 여럿 고르기만 한다 (우클릭 › 함께 볼 폴더)
        if NSApp.currentEvent?.modifierFlags.intersection([.command, .shift]).isEmpty == false || table.numberOfSelectedRows > 1 { return }
        press(table.clickedRow)
    }

    private func press(_ row: Int) {
        if lines.indices.contains(row), case .head(let i) = lines[row] { toggle(i) } else { reveal(row) }
    }

    /// 실제 폴더로 가서 그 항목을 고른다
    private func reveal(_ row: Int) {
        guard let (list, k) = item(at: row) else { return }
        let item = list[k]
        if hub == nil {
            guard let link = current else { return }
            // 몇 폴더에서만 보는 파일은 Link 폴더 안의 범위 폴더에 있다
            let dir = (item.path as NSString).deletingLastPathComponent
            pane?.openLink(link, at: dir == link.path ? nil : dir, selecting: item.name)
        } else {
            pane?.go(list.path, select: item.name)
            pane?.focus()
        }
    }

    // ── 우클릭 메뉴 ──

    func contextMenu(row: Int) -> NSMenu? {
        let menu = NSMenu()
        menu.autoenablesItems = false
        func add(_ title: String, _ action: Selector, _ path: String) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            item.representedObject = path
            menu.addItem(item)
        }
        if lines.indices.contains(row), case .head(let i) = lines[row] {
            let path = parts[i].path
            add("열기", #selector(menuOpen(_:)), path)
            add("새 탭에서 열기", #selector(menuOpenTab(_:)), path)
            menu.addItem(.separator())
            add(shut(path) ? "펼치기" : "접기", #selector(menuToggle(_:)), path)
            return menu
        }
        guard let (list, k) = item(at: row) else { return nil }
        if !table.isRowSelected(row) { table.selectRowIndexes([row], byExtendingSelection: false) }
        add(hub == nil ? "Link 폴더에서 보기" : "‘\((list.path as NSString).lastPathComponent)’ 폴더에서 보기", #selector(menuReveal(_:)), list[k].path)
        // 함께 볼 폴더: 고른 것 모두에
        if let link = current, hub == nil {
            let paths = table.selectedRowIndexes.compactMap { item(at: $0).map { $0.list[$0.index].path } }
            if let scope = pane?.scopeItem(paths: paths, here: link.here) { menu.addItem(scope) }
        }
        return menu
    }

    @objc private func menuOpen(_ sender: NSMenuItem) {
        guard let path = sender.representedObject as? String else { return }
        pane?.go(path)
        pane?.focus()
    }

    @objc private func menuOpenTab(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String { pane?.newTab(path: path) }
    }

    @objc private func menuToggle(_ sender: NSMenuItem) {
        if let path = sender.representedObject as? String, let i = parts.firstIndex(where: { $0.path == path }) { toggle(i) }
    }

    @objc private func menuReveal(_ sender: NSMenuItem) {
        // 메뉴가 떠 있는 사이 목록이 바뀌었을 수 있다: 경로로 다시 찾는다
        guard let path = sender.representedObject as? String else { return }
        let rows = hub == nil ? count : lines.count
        if let row = (0..<rows).first(where: { item(at: $0).map { $0.list[$0.index].path } == path }) { reveal(row) }
    }

    /// 고른 것을 푼다 (칸의 목록에서 골랐다)
    func clearSelection() {
        if table.numberOfSelectedRows > 0 { table.deselectAll(nil) }
    }

    // ── 끌어 놓기 ──

    private enum Drop {
        /// Link 폴더에 복사한다: 묶인 폴더 모두에서 보인다
        case link
        /// 이미 이 Link의 파일이다: 사본을 만들지 않고 모두가 보게 넓힌다
        case widen
        /// 연결된 폴더 하나에만 복사한다
        case part(Int)
    }

    /// 끌고 있는 것을 여기에 놓으면 할 일. 원본은 옮기지 않는다 (유효성 검사가 끝난 뒤 기존 복사 창구에 맡긴다)
    private func plan(_ info: NSDraggingInfo) -> (Drop, NSDragOperation)? {
        guard let pane else { return nil }
        let mask = info.draggingSourceOperationMask
        let paths = FileDrag.paths(info)
        if hub != nil {
            guard let i = part(at: table.convert(info.draggingLocation, from: nil)), parts[i].error == nil, mask.contains(.copy) else { return nil }
            let op = pane.dropOperation(paths: paths, copyOnly: true, to: parts[i].path)
            return op.isEmpty ? nil : (.part(i), op)
        }
        guard let link = current, link.available else { return nil }
        // ⌥를 눌렀으면 사용자가 사본을 바란 것이다
        if !FileDrag.copyOnly(info) {
            switch within(info.draggingSequenceNumber, link, paths) {
            case .nothing: return nil
            case .widen: return (.widen, mask.contains(.move) ? .move : .copy)
            case .copy: break
            }
        }
        guard mask.contains(.copy) else { return nil }
        let op = pane.dropOperation(paths: paths, copyOnly: true, to: link.path)
        return op.isEmpty ? nil : (.link, op)
    }

    /// 한 번의 끌기에서는 Link 기록을 한 번만 읽는다
    private var asked: (drag: Int, id: String, answer: FolderLink.DropWithin)?

    private func within(_ drag: Int, _ link: FolderLink, _ paths: [String]) -> FolderLink.DropWithin {
        if let asked, asked.drag == drag, asked.id == link.id { return asked.answer }
        let answer = link.dropWithin(paths: paths, here: link.here ?? place)
        asked = (drag, link.id, answer)
        return answer
    }

    /// 그 자리(목록 좌표)의 연결된 폴더. 줄이 없는 아래쪽이면 마지막 폴더, 머리 줄 위면 없음
    private func part(at point: NSPoint) -> Int? {
        guard !lines.isEmpty, point.y >= table.visibleRect.minY else { return nil }
        let row = table.row(at: point)
        switch lines[row < 0 ? lines.count - 1 : row] {
        case .head(let i), .item(let i, _), .note(let i): return i
        }
    }

    private func over(_ info: NSDraggingInfo) -> NSDragOperation {
        guard let (drop, op) = plan(info) else {
            hot = nil
            return []
        }
        if case .part(let i) = drop { hot = i } else { hot = nil }
        return op
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { over(sender) }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { over(sender) }
    override func draggingExited(_ sender: NSDraggingInfo?) { hot = nil }
    override func draggingEnded(_ sender: NSDraggingInfo) { hot = nil }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        guard let (drop, _) = plan(sender) else { return false }
        hot = nil
        self.drop(FileDrag.paths(sender), drop)
        return true
    }

    private func drop(_ paths: [String], _ drop: Drop) {
        if case .widen = drop {
            guard let link = current else { return }
            pane?.setScope(id: link.id, paths: paths, dirs: link.members, here: link.here)
        } else {
            confirm(drop) { pane, dest, note in _ = pane.performDrop(paths: paths, copyOnly: true, to: dest, note: note) }
        }
    }

    /// 넣을 폴더가 그대로인지 뒤에서 확인한 뒤 put(칸, 폴더, 다 넣고 알릴 말)을 부른다: 읽은 뒤에 심볼릭 링크로 바뀌었을 수 있다
    private func confirm(_ into: Drop, then put: @escaping @MainActor (PaneViewController, String, String?) -> Void) {
        switch into {
        case .link:
            guard let link = current else { return }
            Task { [weak self] in
                let valid = await Task.detached { link.valid() }.value
                guard let self, current?.id == link.id, let pane else { return }
                guard valid else { pane.toast.show("Link 폴더를 확인할 수 없어요"); return }
                put(pane, link.path, nil)
            }
        case .part(let i):
            let path = parts[i].path, name = parts[i].name
            Task { [weak self] in
                let real = await Task.detached { ((try? FileManager.default.attributesOfItem(atPath: path))?[.type] as? FileAttributeType) == .typeDirectory }.value
                guard let self, let pane else { return }
                guard real else { pane.toast.show("‘\(name)’ 폴더를 확인할 수 없어요"); return }
                put(pane, path, "‘\(name)’ 폴더에만 넣었어요")
            }
        case .widen: break
        }
    }

    /// 여기서 고른 채 붙여 넣으면 고른 줄이 든 구역의 폴더로 간다 (Windows와 같다: Link 구역이면 Link 폴더, 연결된 폴더의 구역이면 그 폴더에만).
    /// 고른 것이 없으면 false: 칸이 연 폴더에 넣는다
    func paste(then put: @escaping @MainActor (PaneViewController, String, String?) -> Void) -> Bool {
        let row = table.selectedRow
        guard item(at: row) != nil else { return false }
        if hub == nil { confirm(.link, then: put) } else if case .item(let i, _) = lines[row] { confirm(.part(i), then: put) }
        return true
    }

    // ── 확인용 ──

    /// 보이는 줄들: 머리글은 "▾ 이름"·"▸ 이름", 항목은 이름과 [이름표], 안내는 (글)
    var debugLines: [String] {
        guard hub != nil else { return (0..<count).map { i in listing!.name(at: i) + (listing!.tag(at: i).map { " [\($0)]" } ?? "") } }
        return lines.map { line in
            switch line {
            case .head(let i): (shut(parts[i].path) ? "▸ " : "▾ ") + parts[i].name + (waits(parts[i].path) ? " (\(Self.elsewhere))" : "")
            case .item(let i, let k): parts[i].listing?.name(at: k) ?? ""
            case .note(let i): "(\(note(i)))"
            }
        }
    }
    /// 확인용: 앞의 줄 n개를 고른 것처럼 (0이면 푼다)과, 고른 줄 수
    func debugSelect(_ n: Int) { table.selectRowIndexes(IndexSet(0..<min(n, table.numberOfRows)), byExtendingSelection: false) }
    var debugSelected: Int { table.numberOfSelectedRows }
    /// 확인용: 그 이름의 항목을 ⌘로 누른 것처럼 고른다
    func debugPick(_ name: String) {
        guard let row = debugLines.firstIndex(of: name) else { return }
        debugFocus()
        table.selectRowIndexes([row], byExtendingSelection: false)
    }
    /// 확인용: 구역을 누른 것처럼 키보드를 준다
    @discardableResult
    func debugFocus() -> Bool { window?.makeFirstResponder(table) == true && window?.firstResponder === table }
    func debugPress(_ line: String) { if let row = debugLines.firstIndex(of: line) { press(row) } }
    func debugMenu(_ line: String) -> NSMenu? { debugLines.firstIndex(of: line).flatMap { contextMenu(row: $0) } }
    /// 파일을 그 이름의 연결된 폴더 구역(nil이면 Link 구역)에 놓은 것처럼
    func debugDrop(_ paths: [String], on name: String?) {
        if let name { if let i = parts.firstIndex(where: { $0.name == name }) { drop(paths, .part(i)) } } else { drop(paths, .link) }
    }
}

extension LinkShelf: NSTableViewDataSource, NSTableViewDelegate {
    func numberOfRows(in tableView: NSTableView) -> Int { hub == nil ? count : lines.count }

    /// 누르기를 기다리는 머리글의 말 (Windows와 같다: pane::ZoneState::Ask)
    private static let elsewhere = "다른 서버에 있어요 · 눌러서 열기"

    /// 연결된 폴더의 안내 줄 (읽는 중, 비어 있음, 읽지 못한 까닭)
    private func note(_ i: Int) -> String { parts[i].error ?? (parts[i].listing == nil ? "읽는 중…" : "비어 있음") }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let id = NSUserInterfaceItemIdentifier("link-item")
        let cell = tableView.makeView(withIdentifier: id, owner: nil) as? FileCell ?? FileCell(role: .name)
        cell.identifier = id
        if let (list, k) = item(at: row) {
            let item = list[k]
            // 연결된 폴더의 항목은 머리글보다 한 칸 들여 쓴다
            cell.set(text: item.name, image: Kinds.icon(item), treeDepth: hub == nil ? nil : 1)
            cell.setMark(hub == nil ? list.tag(at: k) : nil)
            cell.toolTip = item.path
            return cell
        }
        guard lines.indices.contains(row) else { return nil }
        switch lines[row] {
        case .head(let i):
            let path = parts[i].path
            cell.set(text: parts[i].name, image: Icons.folder, treeDepth: 0, expanded: !shut(path)) { [weak self] in
                guard let self, let i = parts.firstIndex(where: { $0.path == path }) else { return }
                toggle(i)
            }
            cell.setMark(waits(path) ? Self.elsewhere : parts[i].listing.map { "\($0.count)개" })
            cell.toolTip = path
        case .note(let i):
            cell.set(text: "", treeDepth: 1)
            cell.setMark(note(i))
            cell.toolTip = parts[i].error
        case .item: return nil
        }
        return cell
    }

    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool { item(at: row) != nil }

    /// 여기서 골랐으면 칸의 목록에서 고른 것을 푼다 (takeSelection의 반대쪽)
    func tableViewSelectionDidChange(_ notification: Notification) {
        guard !refilling else { return }
        notePicked()
        if !picked.isEmpty { pane?.yieldSelection() }
    }
}

/// 우클릭한 줄과 키보드를 얻은 것을 알려 주는 목록
final class LinkShelfTable: NSTableView {
    var onMenu: ((Int) -> NSMenu?)?
    var onFocus: (() -> Void)?

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { onFocus?() }
        return ok
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        let r = row(at: convert(event.locationInWindow, from: nil))
        return r < 0 ? nil : onMenu?(r)
    }
}
