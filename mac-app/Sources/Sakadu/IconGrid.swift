import AppKit
import QuickLookThumbnailing

/// 아이콘 보기 (56·80·112·144). 칸 너비 = 아이콘 + 32, 이름은 두 줄까지.
/// 선택: 아이콘 뒤 옅은 바탕, 이름에 선택 색 바탕 + 흰 글자 (시안 A안 .tile.sel). 다른 칸이면 회색.
final class IconGrid: NSCollectionView {
    weak var pane: PaneViewController?
    var onSpace: (() -> Void)?
    /// Tab 키 (1: 다음, -1: 이전). 처리했으면 true
    var onTab: ((Int) -> Bool)?
    var onFocus: (() -> Void)?
    var onOpen: (() -> Void)?
    var onRename: (() -> Void)?
    /// 글자 키: 받아 썼으면 true (목록에서 글자를 치면 바로 거르기)
    var onType: ((NSEvent) -> Bool)?
    var iconSize: CGFloat = 80 { didSet { relayout() } }

    let flow = IconFlow()
    private let source = IconGridSource()
    static let itemID = NSUserInterfaceItemIdentifier("icon")
    static let headID = NSUserInterfaceItemIdentifier("group-head")
    static let headHeight: CGFloat = 28

    /// 구역들 (비어 있으면 모든 항목이 한 구역). 분류를 켜면 묶음마다 구역 하나와 머리글.
    /// 분류를 켜지 않고 맨 위에 고정한 것이 있으면 머리글 없는 두 구역: 고정한 항목이 제 줄을 쓰고 나머지는 새 줄에서 (Windows #122와 같다).
    /// setSections로 바꾸고 reloadData를 부른다
    private(set) var sections: [ListSection] = []
    /// 구역마다 머리글이 있는지 (분류 묶음)
    private(set) var heads = true
    /// 첫 구역의 항목 수가 맨 위에 고정한 것들이면 그 수 (스크롤해도 위에 남을 수 있다). 아니면 0
    private(set) var pinCount = 0

    func setSections(_ s: [ListSection], heads: Bool, pinCount: Int) {
        sections = s
        self.heads = heads
        self.pinCount = pinCount
        flow.pinSection = pinCount > 0
    }

    /// 목록의 줄 번호(항목 번호) ↔ 이 격자의 자리. 밖에서는 줄 번호만 쓴다
    func indexPath(row: Int) -> IndexPath {
        guard let s = sections.firstIndex(where: { row >= $0.start && row < $0.start + $0.count }) else { return IndexPath(item: row, section: 0) }
        return IndexPath(item: row - sections[s].start, section: s)
    }
    func row(_ path: IndexPath) -> Int {
        sections.indices.contains(path.section) ? sections[path.section].start + path.item : path.item
    }
    var selectedRows: [Int] { selectionIndexPaths.map(row).sorted() }

    init() {
        super.init(frame: .zero)
        collectionViewLayout = flow
        flow.minimumInteritemSpacing = Tok.spS
        flow.minimumLineSpacing = Tok.spS
        flow.sectionInset = NSEdgeInsets(top: Tok.spL, left: Tok.spL, bottom: Tok.spXL, right: Tok.spL)
        relayout()
        isSelectable = true
        allowsMultipleSelection = true
        allowsEmptySelection = true
        backgroundColors = [Pal.pane]
        // 자료와 알림은 따로 둔 객체가 맡는다 (NSCollectionView 자신을 delegate로 두면 안에서 자기에게 되물어 멈춘다)
        dataSource = source
        delegate = source
        source.grid = self
        register(IconItem.self, forItemWithIdentifier: Self.itemID)
        register(IconGroupHead.self, forSupplementaryViewOfKind: NSCollectionView.elementKindSectionHeader, withIdentifier: Self.headID)
        setAccessibilityLabel("파일 아이콘")
        // 끌어 놓기: 칸끼리, Finder와 주고받는다
        registerForDraggedTypes([.fileURL])
        setDraggingSourceOperationMask([.copy, .move], forLocal: true)
        setDraggingSourceOperationMask([.copy, .move], forLocal: false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private func relayout() {
        flow.itemSize = NSSize(width: iconSize + 32, height: iconSize + Tok.spS + TypeStyle.small.line * 2 + Tok.spS)
        flow.invalidateLayout()
    }

    /// 우클릭 메뉴: 누른 항목(빈 곳이면 nil)을 알려 주고 메뉴를 받는다
    var onMenu: ((Int?) -> NSMenu?)?
    /// ⌘Return: 고른 폴더를 새 탭에서 연다
    var onOpenTabs: (() -> Void)?
    /// 가운데 단추로 누른 항목 (그 폴더를 새 탭에서 연다)
    var onMiddle: ((Int) -> Void)?

    // ── 따라오는 고정한 항목 (배치는 IconFlow가 한다) ──

    /// 그 자리의 항목. 고정한 항목이 따라오는 동안 그 띠 위에서는 띠의 항목만 (밑으로 지나가는 항목은 가려 있다)
    override func indexPathForItem(at point: NSPoint) -> IndexPath? {
        let s = flow.shift
        guard s > 0.5, point.y < s + flow.bandHeight else { return super.indexPathForItem(at: point) }
        return (0..<numberOfItems(inSection: 0)).map { IndexPath(item: $0, section: 0) }.first { flow.layoutAttributesForItem(at: $0)?.frame.contains(point) == true }
    }

    /// 그 줄(항목 번호)이 따라오는 고정한 항목인지
    func isFrozen(row: Int) -> Bool { flow.bandHeight > 0 && row < pinCount }

    /// 따라오는 고정한 항목은 늘 보여서 스크롤하지 않는다. 다른 항목은 그 띠에 가려지지 않는 자리로 (목록 보기와 같다)
    override func scrollToItems(at indexPaths: Set<IndexPath>, scrollPosition: NSCollectionView.ScrollPosition) {
        guard pinCount > 0 else { return super.scrollToItems(at: indexPaths, scrollPosition: scrollPosition) }
        // 따라올지는 배치를 마쳐야 안다 (방금 다시 채웠을 수 있다)
        layoutSubtreeIfNeeded()
        let band = flow.bandHeight
        guard band > 0 else { return super.scrollToItems(at: indexPaths, scrollPosition: scrollPosition) }
        let rest = indexPaths.filter { $0.section != 0 }
        guard !rest.isEmpty else { return }
        super.scrollToItems(at: rest, scrollPosition: scrollPosition)
        guard let top = rest.compactMap({ flow.layoutAttributesForItem(at: $0)?.frame.minY }).min() else { return }
        if top < flow.visibleTop + band { scrollTop(to: top - band - Tok.spS) }
    }

    /// 격자 좌표 y가 보이는 위 끝에 오게 스크롤한다 (끝을 넘지 않게)
    func scrollTop(to y: CGFloat) {
        guard let sv = enclosingScrollView else { return }
        let clip = sv.contentView
        let want = NSRect(origin: NSPoint(x: clip.bounds.minX, y: y - clip.contentInsets.top), size: clip.bounds.size)
        clip.scroll(to: clip.constrainBoundsRect(want).origin)
        sv.reflectScrolledClipView(clip)
    }

    func scrollToTop() { scrollTop(to: 0) }

    override func otherMouseDown(with event: NSEvent) {
        guard event.buttonNumber == 2, let path = indexPathForItem(at: convert(event.locationInWindow, from: nil)) else { return super.otherMouseDown(with: event) }
        onMiddle?(row(path))
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        window?.makeFirstResponder(self)
        return onMenu?(indexPathForItem(at: convert(event.locationInWindow, from: nil)).map(row))
    }

    // ── 키·초점 ──

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { onFocus?(); refreshVisible() }
        return ok
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok { refreshVisible() }
        return ok
    }

    override func keyDown(with event: NSEvent) {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if event.charactersIgnoringModifiers == " ", mods.subtracting([.function, .numericPad]).isEmpty {
            onSpace?()
            return
        }
        if mods.contains(.command), event.specialKey == .downArrow {
            onOpen?()
            return
        }
        // ⌘Return: 고른 폴더를 새 탭에서
        if event.specialKey == .carriageReturn || event.specialKey == .enter, mods.subtracting([.function, .numericPad]) == .command {
            onOpenTabs?()
            return
        }
        // Tab·⇧Tab: 칸이 여럿이면 다음·이전 칸으로 (시안). 하나면 시스템 키보드 탐색에 맡긴다
        if event.specialKey == .tab || event.specialKey == .backTab,
           mods.subtracting([.function, .numericPad, .shift]).isEmpty,
           onTab?(event.specialKey == .backTab || mods.contains(.shift) ? -1 : 1) == true {
            return
        }
        // Return: 이름 고치기 (Finder와 같다)
        if event.specialKey == .carriageReturn || event.specialKey == .enter, mods.subtracting([.function, .numericPad]).isEmpty {
            onRename?()
            return
        }
        if onType?(event) == true { return }
        super.keyDown(with: event)
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        super.mouseDown(with: event)
        if event.clickCount == 2, !selectionIndexPaths.isEmpty { onOpen?() }
    }

    var emphasized: Bool { window?.isKeyWindow == true && window?.firstResponder === self }

    func refreshVisible() {
        for case let item as IconItem in visibleItems() { item.restyle() }
    }

}

/// 아이콘 보기의 자료와 선택 알림
final class IconGridSource: NSObject, NSCollectionViewDataSource, NSCollectionViewDelegateFlowLayout {
    weak var grid: IconGrid?


    func numberOfSections(in collectionView: NSCollectionView) -> Int { max(1, grid?.sections.count ?? 0) }

    func collectionView(_ collectionView: NSCollectionView, numberOfItemsInSection section: Int) -> Int {
        guard let g = grid else { return 0 }
        return g.sections.indices.contains(section) ? g.sections[section].count : (g.pane?.tab.listing?.count ?? 0)
    }

    // 분류 머리글: 묶음마다 구역 위에 한 줄. 분류를 끄면 높이 0 (머리글 없음)

    func collectionView(_ collectionView: NSCollectionView, layout collectionViewLayout: NSCollectionViewLayout, referenceSizeForHeaderInSection section: Int) -> NSSize {
        grid?.sections.isEmpty == false && grid?.heads == true ? NSSize(width: collectionView.bounds.width, height: IconGrid.headHeight) : .zero
    }

    /// 묶음 사이는 좁게: 구역마다 아래를 크게 띄우면 묶음이 흩어져 보인다. 마지막 구역만 아래를 넉넉히.
    /// 머리글 없는 구역(고정한 항목의 줄과 나머지)은 한 구역일 때와 같은 간격으로 이어 붙인다: 줄만 새로 시작한다
    func collectionView(_ collectionView: NSCollectionView, layout collectionViewLayout: NSCollectionViewLayout, insetForSectionAt section: Int) -> NSEdgeInsets {
        let n = grid?.sections.count ?? 0
        guard n > 0 else { return NSEdgeInsets(top: Tok.spL, left: Tok.spL, bottom: Tok.spXL, right: Tok.spL) }
        let last = section == n - 1
        if grid?.heads == false {
            return NSEdgeInsets(top: section == 0 ? Tok.spL : Tok.spS, left: Tok.spL, bottom: last ? Tok.spXL : 0, right: Tok.spL)
        }
        return NSEdgeInsets(top: Tok.spXS, left: Tok.spL, bottom: last ? Tok.spXL : Tok.spS, right: Tok.spL)
    }

    func collectionView(_ collectionView: NSCollectionView, viewForSupplementaryElementOfKind kind: NSCollectionView.SupplementaryElementKind, at indexPath: IndexPath) -> NSView {
        let v = collectionView.makeSupplementaryView(ofKind: kind, withIdentifier: IconGrid.headID, for: indexPath)
        if let head = v as? IconGroupHead, let g = grid, g.sections.indices.contains(indexPath.section) { head.set(g.sections[indexPath.section].label) }
        return v
    }

    func collectionView(_ collectionView: NSCollectionView, itemForRepresentedObjectAt indexPath: IndexPath) -> NSCollectionViewItem {
        let item = collectionView.makeItem(withIdentifier: IconGrid.itemID, for: indexPath)
        if let item = item as? IconItem, let g = grid, let l = g.pane?.tab.listing, g.row(indexPath) < l.count {
            let f = l[g.row(indexPath)]
            // 썸네일: 디스크의 그림·PDF만 (압축 파일 안은 디스크의 파일이 아니다)
            let thumb = g.pane?.inArchive == false && Thumbs.wants(f) ? f : nil
            item.configure(name: f.name, image: Kinds.icon(f), size: g.iconSize, grid: g, pinned: f.isTop, thumb: thumb)
        }
        return item
    }

    // 끌어 놓기 (아이콘 보기)

    func collectionView(_ collectionView: NSCollectionView, pasteboardWriterForItemAt indexPath: IndexPath) -> NSPasteboardWriting? {
        grid.flatMap { $0.pane?.dragItem(row: $0.row(indexPath)) }
    }

    /// 끄는 동안 따라다니는 그림: 목록과 같은 작은 조각 (DragChip). 맥 기본값(아이콘 칸 통째)은 놓을 폴더를 덮는다
    func collectionView(_ collectionView: NSCollectionView, draggingSession session: NSDraggingSession, willBeginAt screenPoint: NSPoint, forItemsAt indexPaths: Set<IndexPath>) {
        guard let l = grid?.pane?.tab.listing, let win = collectionView.window else { return }
        // 끄는 항목의 차례는 정해져 있지 않다: 실린 경로로 어느 파일인지 찾는다
        var byPath: [String: Int] = [:]
        for i in indexPaths.compactMap({ grid?.row($0) }) where i < l.count { byPath[l[i].path] = i }
        let at = collectionView.convert(win.convertPoint(fromScreen: screenPoint), from: nil)
        let look = collectionView.effectiveAppearance
        session.draggingFormation = .none
        session.enumerateDraggingItems(options: [], for: collectionView, classes: [NSURL.self], searchOptions: [:]) { drag, i, _ in
            guard let path = (drag.item as? URL)?.path, let row = byPath[path] else { return }
            let chip = DragChip.image(l[row], appearance: look)
            drag.setDraggingFrame(DragChip.frame(size: chip.size, pointer: at, index: i), contents: chip)
        }
    }

    /// 폴더 아이콘 위면 그 폴더, 아니면 지금 폴더
    private func dropRow(_ indexPath: IndexPath, _ op: NSCollectionView.DropOperation) -> Int? {
        guard op == .on, let g = grid, let l = g.pane?.tab.listing else { return nil }
        let row = g.row(indexPath)
        return row < l.count && l[row].isFolder ? row : nil
    }

    func collectionView(_ collectionView: NSCollectionView, validateDrop draggingInfo: NSDraggingInfo, proposedIndexPath proposedDropIndexPath: AutoreleasingUnsafeMutablePointer<NSIndexPath>,
                        dropOperation proposedDropOperation: UnsafeMutablePointer<NSCollectionView.DropOperation>) -> NSDragOperation {
        guard let pane = grid?.pane else { return [] }
        let row = dropRow(proposedDropIndexPath.pointee as IndexPath, proposedDropOperation.pointee)
        guard let dest = pane.dropFolder(onRow: row) else { return [] }
        // 폴더 위가 아니면 아이콘 사이에 끼우는 표시를 하지 않는다 (차례는 정렬이 정한다)
        if row == nil { proposedDropOperation.pointee = .before }
        return pane.dropOperation(draggingInfo, to: dest)
    }

    func collectionView(_ collectionView: NSCollectionView, acceptDrop draggingInfo: NSDraggingInfo, indexPath: IndexPath, dropOperation: NSCollectionView.DropOperation) -> Bool {
        guard let pane = grid?.pane, let dest = pane.dropFolder(onRow: dropRow(indexPath, dropOperation)) else { return false }
        return pane.performDrop(draggingInfo, to: dest)
    }

    func collectionView(_ collectionView: NSCollectionView, didSelectItemsAt indexPaths: Set<IndexPath>) {
        grid?.pane?.selectionChanged()
    }

    func collectionView(_ collectionView: NSCollectionView, didDeselectItemsAt indexPaths: Set<IndexPath>) {
        grid?.pane?.selectionChanged()
    }
}

/// 아이콘 보기의 배치: 맥의 흐름 배치 그대로에, 맨 위에 고정한 항목(첫 구역. 분류를 켰으면 '고정됨' 머리글까지)이
/// 스크롤해도 위에 남게 한다 (Windows #122와 같다: 목록 높이의 절반을 넘으면 함께 스크롤한다. 공용 규칙 sections::freezes).
/// 따라오는 동안 첫 구역의 항목·머리글을 보이는 위 끝만큼 내려 놓고 그 뒤에 바탕을 깐다: 다른 항목이 그 밑으로 지나간다.
/// 항목 자체가 움직이므로 고르기·끌기·이름 고치기는 맥의 것 그대로다
final class IconFlow: NSCollectionViewFlowLayout {
    static let bandKind = "pin-band"
    /// 첫 구역이 맨 위에 고정한 항목들인지 (격자가 정한다)
    var pinSection = false
    /// 따라오는 고정 묶음의 높이 (격자 맨 위부터). 따라오지 않으면 0
    private(set) var bandHeight: CGFloat = 0

    override init() {
        super.init()
        register(IconBandBack.self, forDecorationViewOfKind: Self.bandKind)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 보이는 위 끝 (격자 좌표. 맨 위면 0)
    var visibleTop: CGFloat {
        guard let clip = collectionView?.enclosingScrollView?.contentView else { return 0 }
        return max(0, clip.bounds.minY + clip.contentInsets.top)
    }

    /// 고정한 항목이 지금 내려와 있는 만큼 (따라오지 않거나 맨 위면 0)
    var shift: CGFloat { bandHeight > 0 ? visibleTop : 0 }

    override func prepare() {
        super.prepare()
        bandHeight = measureBand()
    }

    /// 칸 높이가 바뀌어 따라올지가 달라졌으면 다시 놓는다
    func recheck() {
        if measureBand() != bandHeight { invalidateLayout() }
    }

    /// 첫 구역이 차지하는 높이 (마지막 항목 아래까지), 따라오지 않으면 0
    private func measureBand() -> CGFloat {
        guard pinSection, let cv = collectionView, cv.numberOfSections > 0, cv.numberOfItems(inSection: 0) > 0,
              let clip = cv.enclosingScrollView?.contentView,
              let last = super.layoutAttributesForItem(at: IndexPath(item: cv.numberOfItems(inSection: 0) - 1, section: 0)) else { return 0 }
        let h = last.frame.maxY + Tok.spXS
        return Listing.pinBandFreezes(h, listHeight: clip.bounds.height - clip.contentInsets.top - clip.contentInsets.bottom) ? h : 0
    }

    private func shifted(_ a: NSCollectionViewLayoutAttributes) -> NSCollectionViewLayoutAttributes {
        guard let c = a.copy() as? NSCollectionViewLayoutAttributes else { return a }
        c.frame.origin.y += shift
        c.zIndex = 2
        return c
    }

    private var band: NSCollectionViewLayoutAttributes? {
        guard let cv = collectionView, bandHeight > 0 else { return nil }
        let a = NSCollectionViewLayoutAttributes(forDecorationViewOfKind: Self.bandKind, with: IndexPath(item: 0, section: 0))
        a.frame = NSRect(x: 0, y: shift, width: cv.bounds.width, height: bandHeight)
        a.zIndex = 1
        return a
    }

    override func layoutAttributesForElements(in rect: NSRect) -> [NSCollectionViewLayoutAttributes] {
        let all = super.layoutAttributesForElements(in: rect)
        guard bandHeight > 0, let cv = collectionView else { return all }
        var out = all.filter { $0.indexPath?.section != 0 || $0.representedElementCategory == .decorationView }
        // 첫 구역은 rect와 상관없이 내려 놓은 자리로 (보이는 위 끝에 붙어 늘 보인다)
        for i in 0..<cv.numberOfItems(inSection: 0) {
            if let a = super.layoutAttributesForItem(at: IndexPath(item: i, section: 0)) { out.append(shifted(a)) }
        }
        if let h = super.layoutAttributesForSupplementaryView(ofKind: NSCollectionView.elementKindSectionHeader, at: IndexPath(item: 0, section: 0)), h.frame.height > 0 {
            out.append(shifted(h))
        }
        // 바탕은 내렸을 때만 (맨 위에서는 밑으로 지나가는 것이 없다)
        if shift > 0.5, let b = band { out.append(b) }
        return out
    }

    override func layoutAttributesForItem(at indexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        guard let a = super.layoutAttributesForItem(at: indexPath) else { return nil }
        return bandHeight > 0 && indexPath.section == 0 ? shifted(a) : a
    }

    override func layoutAttributesForSupplementaryView(ofKind elementKind: NSCollectionView.SupplementaryElementKind, at indexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        guard let a = super.layoutAttributesForSupplementaryView(ofKind: elementKind, at: indexPath) else { return nil }
        return bandHeight > 0 && indexPath.section == 0 ? shifted(a) : a
    }

    override func layoutAttributesForDecorationView(ofKind elementKind: NSCollectionView.DecorationElementKind, at indexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        elementKind == Self.bandKind ? band : super.layoutAttributesForDecorationView(ofKind: elementKind, at: indexPath)
    }

    /// 끌어 놓을 곳: 따라오는 띠 위에서는 띠의 항목만 (밑으로 지나가는 항목에는 놓지 않는다)
    override func layoutAttributesForDropTarget(at point: NSPoint) -> NSCollectionViewLayoutAttributes? {
        let s = shift
        guard s > 0.5, point.y < s + bandHeight, let cv = collectionView else { return super.layoutAttributesForDropTarget(at: point) }
        return (0..<cv.numberOfItems(inSection: 0)).lazy.compactMap { self.layoutAttributesForItem(at: IndexPath(item: $0, section: 0)) }.first { $0.frame.contains(point) }
    }

    // 스크롤하면 첫 구역과 바탕만 다시 놓는다 (너비가 바뀌면 맥이 모두 다시 놓는다)

    override func shouldInvalidateLayout(forBoundsChange newBounds: NSRect) -> Bool {
        bandHeight > 0 || super.shouldInvalidateLayout(forBoundsChange: newBounds)
    }

    override func invalidationContext(forBoundsChange newBounds: NSRect) -> NSCollectionViewLayoutInvalidationContext {
        let ctx = super.invalidationContext(forBoundsChange: newBounds)
        guard bandHeight > 0, !super.shouldInvalidateLayout(forBoundsChange: newBounds), let cv = collectionView,
              let flowCtx = ctx as? NSCollectionViewFlowLayoutInvalidationContext else { return ctx }
        flowCtx.invalidateFlowLayoutAttributes = false
        flowCtx.invalidateFlowLayoutDelegateMetrics = false
        flowCtx.invalidateItems(at: Set((0..<cv.numberOfItems(inSection: 0)).map { IndexPath(item: $0, section: 0) }))
        flowCtx.invalidateSupplementaryElements(ofKind: NSCollectionView.elementKindSectionHeader, at: [IndexPath(item: 0, section: 0)])
        flowCtx.invalidateDecorationElements(ofKind: Self.bandKind, at: [IndexPath(item: 0, section: 0)])
        return flowCtx
    }
}

/// 따라오는 고정한 항목 뒤의 바탕: 격자 바탕색, 아래 끝에 구분선 (목록 보기의 띠와 같다)
final class IconBandBack: NSView, NSCollectionViewElement {
    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        var v = superview
        while v != nil, !(v is NSCollectionView) { v = v?.superview }
        ((v as? NSCollectionView)?.backgroundColors.first ?? Pal.pane).setFill()
        bounds.intersection(dirtyRect).fill()
        Pal.sep.setFill()
        NSRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1).fill()
    }
}

/// 아이콘 보기의 분류 머리글: 목록 보기의 머리글 띠와 같은 글자 (11pt 굵게, 흐린 색), 아이콘 칸의 왼쪽 끝에 맞춘다
final class IconGroupHead: NSView, NSCollectionViewElement {
    private let label = NSTextField(labelWithString: "")

    override init(frame: NSRect) {
        super.init(frame: frame)
        addSubview(label)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    var text: String { label.stringValue }

    func set(_ text: String) {
        label.attributedStringValue = NSAttributedString(string: text, attributes: TypeStyle.label.attrs(Pal.dim))
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let h = TypeStyle.label.line
        // 머리글의 아래쪽에 글을 둔다 (아래 아이콘들에 붙어 보이게)
        label.frame = NSRect(x: Tok.spL + Tok.spXS, y: isFlipped ? bounds.height - h - Tok.spXS : Tok.spXS, width: max(0, bounds.width - Tok.spL * 2), height: h)
    }
}

/// 아이콘 보기의 썸네일: 그림과 PDF 첫 쪽을 맥의 미리 보기 그림(QLThumbnailGenerator, 맥에 들어 있다)으로 받는다.
/// 받기 전에는 종류 아이콘을 보이고, 받은 그림은 앱이 켜 있는 동안 기억한다 (파일이 바뀌면 다시 받는다)
enum Thumbs {
    private static let cache: NSCache<NSString, NSImage> = {
        let c = NSCache<NSString, NSImage>()
        c.countLimit = 600
        return c
    }()

    /// 썸네일을 보일 파일인지: 미리 보기 카드가 그림·쪽으로 보이는 것과 같다 (글은 종류 아이콘 그대로)
    static func wants(_ f: FileItem) -> Bool {
        guard !f.isDir, let kind = CardRule.kind(ext: f.ext) else { return false }
        return kind == .image || kind == .page
    }

    /// 같은 파일(경로·수정한 때·크기)의 같은 크기 그림이면 같은 열쇠
    static func key(_ f: FileItem, side: CGFloat) -> String {
        "\(f.path)|\(f.modified?.timeIntervalSince1970 ?? 0)|\(f.size)|\(Int(side))"
    }

    static func cached(_ key: String) -> NSImage? { cache.object(forKey: key as NSString) }

    /// 그림을 받아 기억하고 돌려준다 (화면 줄에서). 받지 못하면 nil
    static func load(_ f: FileItem, side: CGFloat, scale: CGFloat, done: @escaping @MainActor (NSImage?) -> Void) {
        let key = key(f, side: side)
        let request = QLThumbnailGenerator.Request(fileAt: URL(fileURLWithPath: f.path), size: CGSize(width: side, height: side), scale: scale, representationTypes: .thumbnail)
        QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { rep, _ in
            let image = rep?.cgImage
            Task { @MainActor in
                guard let image else { return done(nil) }
                let made = NSImage(cgImage: image, size: NSSize(width: CGFloat(image.width) / scale, height: CGFloat(image.height) / scale))
                cache.setObject(made, forKey: key as NSString)
                done(made)
            }
        }
    }
}

final class IconItem: NSCollectionViewItem {
    private let icon = NSImageView()
    private let iconBack = NSView()
    private let name = NSTextField(wrappingLabelWithString: "")
    private let nameBack = NSView()
    private weak var grid: IconGrid?
    private var size: CGFloat = 80
    private var text = ""
    /// 맨 위에 고정한 항목의 표시: 아이콘 오른쪽 위 귀퉁이의 작은 핀
    private let pin = NSImageView()
    private(set) var pinned = false

    override func loadView() {
        let v = NSView()
        iconBack.wantsLayer = true
        iconBack.layer?.cornerRadius = Tok.rCtrl
        nameBack.wantsLayer = true
        nameBack.layer?.cornerRadius = 4
        icon.imageScaling = .scaleProportionallyUpOrDown
        name.maximumNumberOfLines = 2
        name.alignment = .center
        name.lineBreakMode = .byTruncatingMiddle
        name.isSelectable = false
        pin.isHidden = true
        for s in [iconBack, icon, nameBack, name, pin] { v.addSubview(s) }
        view = v
    }

    /// 지금 보이는 파일의 썸네일 열쇠 (늦게 온 다른 파일의 그림을 넣지 않는다)와, 썸네일이 보이는 중인지
    private var thumbKey: String?
    private(set) var showsThumb = false

    func configure(name text: String, image: NSImage, size: CGFloat, grid: IconGrid, pinned: Bool = false, thumb: FileItem? = nil) {
        showThumb(thumb, size: size, scale: grid.window?.backingScaleFactor ?? 2, fallback: image)
        self.text = text
        self.pinned = pinned
        pin.isHidden = !pinned
        pin.image = pinned ? PinMark.image(Pal.dim, size: FileCell.pinSize) : nil
        self.size = size
        self.grid = grid
        restyle()
        view.needsLayout = true
    }

    private func showThumb(_ f: FileItem?, size: CGFloat, scale: CGFloat, fallback: NSImage) {
        showsThumb = false
        guard let f else {
            thumbKey = nil
            icon.image = fallback
            return
        }
        let key = Thumbs.key(f, side: size)
        thumbKey = key
        if let have = Thumbs.cached(key) {
            icon.image = have
            showsThumb = true
            return
        }
        icon.image = fallback
        Thumbs.load(f, side: size, scale: scale) { [weak self] image in
            guard let self, self.thumbKey == key, let image else { return }
            self.icon.image = image
            self.showsThumb = true
        }
    }

    override var isSelected: Bool { didSet { restyle() } }
    /// 끌어 온 것을 이 폴더 위에 놓으려 할 때 (맥이 .asDropTarget으로 바꾼다): 고른 것처럼 강조해 어디에 놓이는지 보인다
    override var highlightState: NSCollectionViewItem.HighlightState { didSet { restyle() } }
    /// 확인용: 보이는 이름
    var debugName: String { text }
    /// 확인용: 이름 바탕이 칠해져 있나
    var debugNameFilled: Bool { nameBack.layer?.backgroundColor != nil }

    /// 이름 자리 (이름 고치기 칸을 겹쳐 띄울 곳)
    var nameFrame: NSRect { nameBack.frame }

    override func viewDidLayout() {
        super.viewDidLayout()
        let w = view.bounds.width
        let top: CGFloat = 0
        // NSView는 아래에서 위로 잰다: 위쪽에 아이콘, 그 아래 이름
        let iconRect = NSRect(x: (w - size - Tok.spS) / 2, y: view.bounds.height - top - size - Tok.spS, width: size + Tok.spS, height: size + Tok.spS)
        iconBack.frame = iconRect
        icon.frame = iconRect.insetBy(dx: Tok.spXS, dy: Tok.spXS)
        let p = FileCell.pinSize
        pin.frame = NSRect(x: iconRect.maxX - p - 1, y: iconRect.maxY - p - 1, width: p, height: p)
        // 이름은 두 줄까지: 실제로 그릴 크기를 재서 바탕을 글자에 맞춘다
        let maxW = w - Tok.spXS
        let fit = name.sizeThatFits(NSSize(width: maxW - 8, height: TypeStyle.small.line * 2 + 4))
        let tw = min(maxW, ceil(fit.width) + 8)
        let th = min(TypeStyle.small.line * 2 + 4, ceil(fit.height))
        let nameRect = NSRect(x: (w - tw) / 2, y: iconRect.minY - Tok.spXS - th, width: tw, height: th)
        nameBack.frame = nameRect
        name.frame = nameRect.insetBy(dx: 4, dy: 0)
    }

    func restyle() {
        // 놓을 폴더는 지금 칸이 아니어도 진한 강조로 (목록의 놓을 줄과 같다)
        let drop = highlightState == .asDropTarget
        let lit = isSelected || drop
        let on = drop || (grid?.emphasized ?? false)
        let appearance = view.effectiveAppearance
        iconBack.layer?.backgroundColor = lit ? Pal.press.resolved(in: appearance).cgColor : nil
        let fill: NSColor? = lit ? (on ? Pal.selFill : Pal.selInactive) : nil
        nameBack.layer?.backgroundColor = fill?.resolved(in: appearance).cgColor
        let color: NSColor = lit && on ? Pal.selText : Pal.text
        name.attributedStringValue = NSAttributedString(string: text, attributes: TypeStyle.small.attrs(color, align: .center, truncate: .byTruncatingMiddle))
        view.needsLayout = true
    }
}
