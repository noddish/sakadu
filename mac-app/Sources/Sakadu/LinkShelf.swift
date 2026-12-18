import AppKit

/// 일반 목록의 선택·전체 선택은 Link로 넘어오지 않는다. 여기서 항목을 누르면 실제 폴더에서 그 항목을 고른다.
final class LinkShelf: NSView {
    weak var pane: PaneViewController?
    private let picker = NSPopUpButton(frame: .zero, pullsDown: false)
    private let open = NSButton(title: "열기", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let table = NSTableView()
    private var links: [FolderLink] = []
    private var listing: Listing?
    private var generation = 0
    private weak var source: Listing?
    private var member = ""
    private var hiddenFiles = false
    private var sort = SortOrder()
    private lazy var height = heightAnchor.constraint(equalToConstant: 0)
    var current: FolderLink? { links.indices.contains(picker.indexOfSelectedItem) ? links[picker.indexOfSelectedItem] : nil }
    var count: Int { listing?.count ?? 0 }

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
        table.style = .plain
        table.headerView = nil
        table.rowHeight = Tok.row
        table.intercellSpacing = .zero
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        let col = NSTableColumn(identifier: .init("file"))
        col.minWidth = 40
        col.resizingMask = .autoresizingMask
        table.addTableColumn(col)
        table.target = self
        table.action = #selector(reveal)
        table.dataSource = self
        table.delegate = self
        table.setAccessibilityLabel("Link 파일")
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        for v in [picker, open, scroll] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        let contentTop = scroll.topAnchor.constraint(equalTo: topAnchor, constant: Tok.row + Tok.spS)
        contentTop.priority = .defaultHigh
        NSLayoutConstraint.activate([
            height,
            picker.topAnchor.constraint(equalTo: topAnchor, constant: Tok.spXS),
            picker.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spS),
            open.leadingAnchor.constraint(equalTo: picker.trailingAnchor, constant: Tok.spS),
            open.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spS),
            open.centerYAnchor.constraint(equalTo: picker.centerYAnchor),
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

    func load(member path: String?, showHidden: Bool, order: SortOrder, force: Bool = false) {
        if !force, let path, path == member, let source, pane?.tab.listing === source, order == sort, hiddenFiles == showHidden { return }
        source = pane?.tab.listing
        generation += 1
        let request = generation
        let previous = current?.id
        hiddenFiles = showHidden
        sort = order
        if member != path || path == nil {
            links = []
            picker.removeAllItems()
            member = path ?? ""
            display(nil)
        }
        guard let path else { return }
        Task { [weak self] in
            let found = await Task.detached { FolderLink.list(member: path) }.value
            guard let self, request == generation else { return }
            links = found
            picker.removeAllItems()
            for link in found {
                let title = "Link · " + link.name + (link.available ? "" : " (사용할 수 없음)")
                let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
                item.toolTip = link.path
                picker.menu?.addItem(item)
            }
            if !found.isEmpty { picker.selectItem(at: found.firstIndex { $0.id == previous } ?? 0) }
            choose()
        }
    }

    @objc private func choose() {
        generation += 1
        display(nil)
        pane?.syncLinkWatch()
        guard let link = current, link.available else { return }
        let request = generation, show = hiddenFiles, order = sort, watch = pane?.watch
        Task { [weak self] in
            let result = await Task.detached { () -> Listing? in
                watch?.wait(link.path)
                guard link.valid() else { return nil }
                return try? Listing.load(path: link.path, showHidden: show, sort: order).get()
            }.value
            guard let self, request == generation else { return }
            display(result)
        }
    }

    private func display(_ items: Listing?) {
        listing = items
        open.isEnabled = current?.available == true
        picker.toolTip = current?.path
        isHidden = links.isEmpty
        // 숨긴 상태에서는 높이 0. 좁은 칸에 목록이 가려지지 않도록 세 줄까지만 고정한다.
        height.constant = isHidden ? 0 : Tok.spS + Tok.row * CGFloat(1 + min(count, 3))
        table.backgroundColor = Pal.pane
        table.reloadData()
        table.deselectAll(nil)
        table.sizeLastColumnToFit()
    }

    @objc private func openFolder() {
        if let link = current { pane?.openLink(link) }
    }

    @objc private func reveal() {
        guard let link = current, let listing, (0..<listing.count).contains(table.selectedRow) else { return }
        pane?.openLink(link, selecting: listing[table.selectedRow].name)
    }

    /// 1차 Link에서는 원본을 보존한다. 유효성 검사가 끝난 뒤 기존 복사 창구에 맡긴다.
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard current?.available == true, sender.draggingSourceOperationMask.contains(.copy),
              let path = current?.path else { return [] }
        return pane?.dropOperation(paths: FileDrag.paths(sender), copyOnly: true, to: path) ?? []
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        guard draggingEntered(sender) == .copy, let link = current else { return false }
        let paths = FileDrag.paths(sender)
        Task { [weak self] in
            let valid = await Task.detached { link.valid() }.value
            guard let self, current?.id == link.id, let pane else { return }
            guard valid else { pane.toast.show("Link 폴더를 확인할 수 없어요"); return }
            _ = pane.performDrop(paths: paths, copyOnly: true, to: link.path)
        }
        return true
    }
}

extension LinkShelf: NSTableViewDataSource, NSTableViewDelegate {
    func numberOfRows(in tableView: NSTableView) -> Int { count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        guard let listing, (0..<count).contains(row) else { return nil }
        let id = NSUserInterfaceItemIdentifier("link-item")
        let cell = tableView.makeView(withIdentifier: id, owner: nil) as? FileCell ?? FileCell(role: .name)
        cell.identifier = id
        let item = listing[row]
        cell.set(text: item.name, image: Kinds.icon(item))
        cell.toolTip = item.path
        return cell
    }
}
