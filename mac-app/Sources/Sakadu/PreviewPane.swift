import AppKit
import Quartz

/// 오른쪽 미리 보기 창 (⌥P. Windows의 Alt+P와 같다): 지금 칸에서 고른 것(찾기 결과를 고르고 있으면 그것)을 칸들 오른쪽 끝에서 본다.
/// 머리에는 아이콘·이름·종류와 크기, 고정(핀)·열기 단추 (Windows `src/app/preview.rs`와 같은 짜임). 본문은 맥의 훑어보기(Quick Look) 화면이다:
/// Windows의 미리 보기 처리기·썸네일·글 읽기를 맥에서는 이것 하나가 맡는다 (맥에 들어 있다. 동영상은 누를 때까지 틀지 않는다).
/// 고정하면 선택을 바꿔도 그 파일을 계속 보이고, 이름이 바뀌거나 옮겨지면 새 경로를 따라가며 휴지통에 가거나 없어지면 고정을 푼다
/// (Windows는 파일 번호로, 맥은 맥의 책갈피(bookmark)로 따라간다).
final class PreviewPaneView: NSView {
    /// 머리 높이 (Windows HEAD_H)
    static let headH: CGFloat = 56
    /// 머리 단추 (Windows BTN)
    static let button: CGFloat = 28
    /// 넓이: 340, 창이 좁으면 칸 자리의 40% (Windows PREVIEW_W, preview_w)
    static func width(in area: CGFloat) -> CGFloat { min(340, area * 0.4) }

    /// 고정 단추를 눌렀다 (칸 관리자가 저장한다)
    var onPinChange: (() -> Void)?
    /// 열기 단추: 파일은 기본 앱으로, 폴더는 지금 칸에서 (Windows와 같다)
    var onOpen: ((FileItem) -> Void)?

    /// 보이는 것 (없으면 안내 글)
    private(set) var item: FileItem?
    /// 고정했으면 그 파일의 책갈피 (이름이 바뀌거나 옮겨져도 찾는다)
    private var pinMark: Data?
    var pinned: Bool { pinMark != nil }

    private let icon = NSImageView()
    private let name = NSTextField(labelWithString: "")
    private let detail = NSTextField(labelWithString: "")
    private let empty = NSTextField(wrappingLabelWithString: "파일을 선택하면\n여기에서 미리 봐요")
    private let pinButton = IconButton(icon: "pin", tip: "이 파일을 고정 · 다른 파일을 골라도 계속 보여요", size: CGSize(width: PreviewPaneView.button, height: PreviewPaneView.button))
    private let openButton = IconButton(icon: "open-out", tip: "기본 앱으로 열기", size: CGSize(width: PreviewPaneView.button, height: PreviewPaneView.button))
    /// 맥의 훑어보기 화면 (창이 닫힐 때 함께 닫는다)
    private let look: QLPreviewView = {
        let v = QLPreviewView(frame: .zero, style: .compact)!
        v.autostarts = false
        v.shouldCloseWithWindow = true
        return v
    }()

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityRole(.group)
        setAccessibilityLabel("미리 보기 창")
        wantsLayer = true
        layer?.cornerRadius = Tok.rCard
        layer?.masksToBounds = true
        icon.imageScaling = .scaleProportionallyUpOrDown
        name.lineBreakMode = .byTruncatingMiddle
        detail.lineBreakMode = .byTruncatingTail
        empty.isSelectable = false
        pinButton.target = self
        pinButton.action = #selector(pinClicked)
        openButton.target = self
        openButton.action = #selector(openClicked)
        pinButton.translatesAutoresizingMaskIntoConstraints = true
        openButton.translatesAutoresizingMaskIntoConstraints = true
        for v in [look, icon, name, detail, empty, pinButton, openButton] as [NSView] { addSubview(v) }
        show(nil)
        recolor()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        recolor()
        show(item, force: true)
    }

    /// 바탕은 칸과 같은 카드. 어둡게·대비 높이기에서는 테두리 (Windows paint_preview와 같다)
    private func recolor() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            let dark = effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            let hc = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
            layer?.backgroundColor = Pal.pane.cgColor
            layer?.borderColor = Pal.sepStrong.cgColor
            layer?.borderWidth = dark || hc ? 1 : 0
        }
    }

    override func layout() {
        super.layout()
        let b = bounds
        let top = (Self.headH - Self.button) / 2
        openButton.frame = CGRect(x: b.maxX - 12 - Self.button, y: top, width: Self.button, height: Self.button)
        pinButton.frame = CGRect(x: openButton.frame.minX - 4 - Self.button, y: top, width: Self.button, height: Self.button)
        icon.frame = CGRect(x: 12, y: (Self.headH - 24) / 2, width: 24, height: 24)
        let textW = max(0, pinButton.frame.minX - 8 - 40)
        name.frame = CGRect(x: 40, y: 10, width: textW, height: 20)
        detail.frame = CGRect(x: 40, y: 30, width: textW, height: 16)
        let body = CGRect(x: 16, y: Self.headH, width: max(0, b.width - 32), height: max(40, b.height - Self.headH - 16))
        look.frame = body
        empty.frame = CGRect(x: 16, y: Self.headH + 8, width: max(0, b.width - 32), height: 80)
    }

    // 창 위를 눌러도 아래 칸으로 가지 않는다
    override func mouseDown(with event: NSEvent) {}

    /// 보일 것을 맞춘다 (고정했으면 칸 관리자가 고정한 파일을 넘긴다). 같은 파일이면 다시 읽지 않는다
    func show(_ i: FileItem?, force: Bool = false) {
        let same = i?.path == item?.path && i?.modified == item?.modified && i?.size == item?.size
        item = i
        let has = i != nil
        empty.attributedStringValue = NSAttributedString(string: "파일을 선택하면\n여기에서 미리 봐요", attributes: TypeStyle.small.attrs(Pal.faint, truncate: .byWordWrapping))
        empty.isHidden = has
        look.isHidden = !has
        icon.isHidden = !has
        pinButton.isEnabled = has
        openButton.isEnabled = has
        pinButton.isOn = pinned && has
        pinButton.tipName = pinned ? "고정 풀기 · 다시 선택을 따라가요" : "이 파일을 고정 · 다른 파일을 골라도 계속 보여요"
        pinButton.setAccessibilityLabel(pinned ? "고정 풀기" : "이 파일을 고정")
        guard let i else {
            name.stringValue = ""
            detail.stringValue = ""
            toolTipNames = ""
            if look.previewItem != nil { look.previewItem = nil }
            setAccessibilityLabel("미리 보기 창")
            return
        }
        openButton.tipName = i.isFolder ? "열기" : "기본 앱으로 열기"
        openButton.setAccessibilityLabel(openButton.tipName)
        name.attributedStringValue = NSAttributedString(string: i.name, attributes: TypeStyle.strong.attrs(Pal.text, truncate: .byTruncatingMiddle))
        let parts = i.isFolder ? [Kinds.kind(i)] : [Kinds.kind(i), Fmt.bytes(i.size)]
        detail.attributedStringValue = NSAttributedString(string: parts.joined(separator: " · "), attributes: TypeStyle.small.attrs(Pal.dim))
        icon.image = Icons.file(i.path, size: 24)
        // 이름에 올리면: 머리에 늘어놓지 않는 것들 (수정한 날짜, 위치. Windows와 같다)
        toolTipNames = [Fmt.date(i.modified), Fmt.displayPath((i.path as NSString).deletingLastPathComponent)].filter { !$0.isEmpty }.joined(separator: " · ")
        setAccessibilityLabel("미리 보기 창, \(i.name)")
        if !same || force || look.previewItem == nil { look.previewItem = i.url as NSURL }
    }

    private var toolTipNames = "" {
        didSet {
            name.toolTip = toolTipNames.isEmpty ? nil : toolTipNames
            icon.toolTip = name.toolTip
        }
    }

    // ── 고정 ──

    /// 지금 보이는 파일을 고정하거나 푼다
    func togglePin() {
        if pinMark != nil {
            pinMark = nil
        } else if let item {
            pinMark = try? item.url.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil)
        }
        show(item, force: false)
        onPinChange?()
    }

    /// 저장해 둔 고정 파일로 되살린다 (nil이면 푼다. 없어졌으면 풀고 false)
    @discardableResult
    func restorePin(_ path: String?) -> Bool {
        guard let path, let i = Self.item(at: path) else {
            pinMark = nil
            return path == nil
        }
        pinMark = try? i.url.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil)
        show(i)
        return true
    }

    /// 고정한 파일의 지금 자리: 이름이 바뀌거나 옮겨졌으면 따라가고, 휴지통에 갔거나 없어졌으면 nil (그때는 고정을 푼다)
    func pinnedItem() -> FileItem? {
        guard let mark = pinMark else { return nil }
        var stale = false
        guard let url = Self.resolve(mark, stale: &stale), let i = Self.item(at: url.path) else {
            pinMark = nil
            return nil
        }
        if stale { pinMark = try? url.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil) }
        return i
    }

    /// 고정해 둔 파일의 경로 (세션·작업 공간에 저장한다). 책갈피로 지금 자리를 다시 찾는다: 보이는 동안 Finder에서
    /// 이름을 바꿨어도(그 폴더를 감시하지 않으면 창이 모른다) 새 이름을 적는다. 찾지 못하면 마지막으로 보인 경로
    var pinPath: String? {
        guard let mark = pinMark else { return nil }
        var stale = false
        return Self.resolve(mark, stale: &stale)?.path ?? item?.path
    }

    /// 책갈피가 가리키는 지금 자리 (휴지통 안이면 nil: 지운 것으로 친다)
    private static func resolve(_ mark: Data, stale: inout Bool) -> URL? {
        guard let url = try? URL(resolvingBookmarkData: mark, options: [.withoutUI, .withoutMounting], relativeTo: nil, bookmarkDataIsStale: &stale),
              !inTrash(url.path) else { return nil }
        return url
    }

    /// 휴지통 안인지 (맥의 휴지통, 시험의 가짜 휴지통)
    static func inTrash(_ path: String) -> Bool {
        let p = (path as NSString).standardizingPath
        let trash = (NSHomeDirectory() as NSString).appendingPathComponent(".Trash")
        return p.hasPrefix(trash + "/") || p.contains("/.Trashes/") || p.contains("/sakadu-fake-trash-")
    }

    /// 디스크의 그 경로를 목록 항목으로 (없으면 nil)
    static func item(at path: String) -> FileItem? {
        let url = URL(fileURLWithPath: path)
        guard let v = try? url.resourceValues(forKeys: [.isDirectoryKey, .fileSizeKey, .contentModificationDateKey, .isHiddenKey, .fileResourceIdentifierKey]) else { return nil }
        return FileItem(name: url.lastPathComponent, path: url.path, size: UInt64(v.fileSize ?? 0), modified: v.contentModificationDate,
                        isDir: v.isDirectory ?? false, isHidden: v.isHidden ?? false, fileID: 0)
    }

    @objc private func pinClicked() { togglePin() }
    @objc private func openClicked() { if let item { onOpen?(item) } }

    // ── 확인용 (--selftest) ──
    var debugName: String { name.stringValue }
    var debugDetail: String { detail.stringValue }
    var debugEmpty: Bool { !empty.isHidden }
    var debugLooking: URL? { (look.previewItem as? NSURL) as URL? }
    var debugPinOn: Bool { pinButton.isOn }
    func debugPressPin() { pinButton.performClick(nil) }
    func debugPressOpen() { openButton.performClick(nil) }
}
