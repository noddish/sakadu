import AppKit
import QuickLookThumbnailing

/// 옆 칸 미리 보기 카드 (시안 '미리 보기 카드'): 미리 볼 수 있는 파일 하나를 고르면 다른 칸의 오른쪽 아래에 뜨는 작은 카드.
/// 위에는 그림(그림·PDF 첫 쪽)이나 글의 앞부분, 아래에는 이름과 종류·크기, 훑어보기와 닫기 단추.
/// 자리와 미리 볼 파일의 규칙은 공용 코드(CardRule)가 정한다. 그림은 맥이 만들어 주는 미리 보기 그림을 받아 쓴다
final class PreviewCardView: NSView {
    /// 아래쪽 이름 줄의 높이 (공용 코드의 FOOT_H)
    static let footH: CGFloat = 56
    /// 글은 앞부분만 읽는다
    static let textBytes = 4096

    /// 훑어보기 단추 (Space와 같다)
    var onExpand: (() -> Void)?
    /// 닫기 단추
    var onClose: (() -> Void)?

    private(set) var item: FileItem?
    private(set) var kind: CardRule.Kind?
    private let box = NSView()
    private let media = NSView()
    private let text = NSTextField(wrappingLabelWithString: "")
    private let name = NSTextField(labelWithString: "")
    private let detail = NSTextField(labelWithString: "")
    private let expandButton = IconButton(symbol: "arrow.up.left.and.arrow.down.right", tip: "훑어보기", key: "Space", size: CGSize(width: Tok.row, height: Tok.row), pointSize: 12, radius: Tok.row / 2)
    private let closeButton = IconButton(symbol: "xmark", tip: "닫기", key: nil, size: CGSize(width: Tok.row, height: Tok.row), pointSize: 12, radius: Tok.row / 2)
    private let line = HairlineView()
    /// 그림을 맡긴 차례: 늦게 온 옛 그림은 버린다
    private var gen = 0
    private(set) var hasImage = false

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityRole(.group)
        setAccessibilityLabel("미리 보기 카드")
        wantsLayer = true
        shadow = NSShadow()
        layer?.shadowColor = NSColor.black.cgColor
        layer?.shadowOpacity = 0.16
        layer?.shadowRadius = 16
        layer?.shadowOffset = CGSize(width: 0, height: -6)

        box.wantsLayer = true
        box.layer?.cornerRadius = Tok.rCard
        box.layer?.masksToBounds = true
        box.layer?.borderWidth = 0.5
        addSubview(box)

        media.wantsLayer = true
        media.layer?.masksToBounds = true
        text.isSelectable = false
        text.maximumNumberOfLines = 0
        text.lineBreakMode = .byCharWrapping
        text.isHidden = true
        name.lineBreakMode = .byTruncatingMiddle
        detail.lineBreakMode = .byTruncatingTail
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        detail.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        expandButton.target = self
        expandButton.action = #selector(expandClicked)
        closeButton.target = self
        closeButton.action = #selector(closeClicked)
        expandButton.setAccessibilityLabel("훑어보기")
        closeButton.setAccessibilityLabel("카드 닫기")

        for v in [media, text, line, name, detail, expandButton, closeButton] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            box.addSubview(v)
        }
        NSLayoutConstraint.activate([
            media.topAnchor.constraint(equalTo: box.topAnchor),
            media.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            media.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            media.bottomAnchor.constraint(equalTo: box.bottomAnchor, constant: -Self.footH),
            text.topAnchor.constraint(equalTo: box.topAnchor, constant: Tok.spM),
            text.leadingAnchor.constraint(equalTo: box.leadingAnchor, constant: Tok.spL),
            text.trailingAnchor.constraint(equalTo: box.trailingAnchor, constant: -Tok.spL),
            text.bottomAnchor.constraint(lessThanOrEqualTo: media.bottomAnchor),
            line.topAnchor.constraint(equalTo: media.bottomAnchor),
            line.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            line.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            line.heightAnchor.constraint(equalToConstant: 1),
            closeButton.trailingAnchor.constraint(equalTo: box.trailingAnchor, constant: -Tok.spS),
            closeButton.centerYAnchor.constraint(equalTo: box.bottomAnchor, constant: -Self.footH / 2),
            expandButton.trailingAnchor.constraint(equalTo: closeButton.leadingAnchor, constant: -Tok.spXS),
            expandButton.centerYAnchor.constraint(equalTo: closeButton.centerYAnchor),
            name.leadingAnchor.constraint(equalTo: box.leadingAnchor, constant: Tok.spL),
            name.trailingAnchor.constraint(lessThanOrEqualTo: expandButton.leadingAnchor, constant: -Tok.spS),
            name.bottomAnchor.constraint(equalTo: closeButton.centerYAnchor, constant: 1),
            detail.leadingAnchor.constraint(equalTo: name.leadingAnchor),
            detail.trailingAnchor.constraint(lessThanOrEqualTo: expandButton.leadingAnchor, constant: -Tok.spS),
            detail.topAnchor.constraint(equalTo: closeButton.centerYAnchor, constant: 1),
        ])
        recolor()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        box.frame = bounds
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        recolor()
    }

    private func recolor() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            box.layer?.backgroundColor = Pal.pane.cgColor
            box.layer?.borderColor = Pal.sepStrong.cgColor
            media.layer?.backgroundColor = Pal.strip.cgColor
        }
    }

    // 카드 위를 눌러도 아래 칸으로 가지 않는다
    override func mouseDown(with event: NSEvent) {}

    @objc private func expandClicked() { onExpand?() }
    @objc private func closeClicked() { onClose?() }

    /// 그 파일을 보인다. 같은 파일을 다시 보이라고 하면 그대로 둔다 (그림을 다시 받지 않는다)
    func show(_ i: FileItem, kind k: CardRule.Kind) {
        if item?.path == i.path, item?.modified == i.modified, item?.size == i.size { return }
        item = i
        kind = k
        gen += 1
        hasImage = false
        media.layer?.contents = nil
        text.isHidden = true
        name.attributedStringValue = NSAttributedString(string: i.name, attributes: TypeStyle.strong.attrs(Pal.text, truncate: .byTruncatingMiddle))
        detail.attributedStringValue = NSAttributedString(string: "\(Kinds.kind(i)) · \(Fmt.bytes(i.size))", attributes: TypeStyle.small.attrs(Pal.dim))
        setAccessibilityLabel("미리 보기 카드, \(i.name)")
        switch k {
        case .text: showText(i.path)
        case .image, .page: loadImage(i.path, cover: k == .image)
        }
    }

    /// 카드를 비운다 (숨길 때): 다음에 같은 파일을 골라도 새로 읽는다
    func clear() {
        item = nil
        kind = nil
        gen += 1
        hasImage = false
        media.layer?.contents = nil
    }

    /// 글의 앞부분을 고정 폭 글자로 보인다 (UTF-8로 읽히지 않으면 비워 둔다)
    private func showText(_ path: String) {
        var body = ""
        if let h = FileHandle(forReadingAtPath: path) {
            defer { try? h.close() }
            let data = (try? h.read(upToCount: Self.textBytes)) ?? Data()
            body = String(decoding: data, as: UTF8.self)
        }
        text.attributedStringValue = NSAttributedString(string: body, attributes: TypeStyle.mono.attrs(Pal.text, truncate: .byCharWrapping))
        text.isHidden = false
    }

    /// 맥이 만들어 주는 미리 보기 그림을 받는다 (뒷줄에서 만들고, 늦게 온 옛 그림은 버린다). 그림은 자리를 채우고, PDF 쪽은 다 보이게 넣는다
    private func loadImage(_ path: String, cover: Bool) {
        let my = gen
        let scale = window?.backingScaleFactor ?? 2
        let size = CGSize(width: max(bounds.width, 288), height: max(bounds.height - Self.footH, 184))
        let request = QLThumbnailGenerator.Request(fileAt: URL(fileURLWithPath: path), size: size, scale: scale, representationTypes: .thumbnail)
        media.layer?.contentsGravity = cover ? .resizeAspectFill : .resizeAspect
        QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { [weak self] rep, _ in
            let image = rep?.cgImage
            Task { @MainActor in
                guard let self, self.gen == my, let image else { return }
                self.media.layer?.contents = image
                self.hasImage = true
            }
        }
    }

    // ── 확인용 (--selftest) ──
    var debugName: String { name.stringValue }
    var debugDetail: String { detail.stringValue }
    var debugText: String? { text.isHidden ? nil : text.stringValue }
    func debugPressExpand() { expandButton.performClick(nil) }
    func debugPressClose() { closeButton.performClick(nil) }
}
