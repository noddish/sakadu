import AppKit
import AVKit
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
    /// 그림·글 자리를 눌렀다: 크게·작게 (칸 관리자가 자리를 바꾼다)
    var onResize: (() -> Void)?
    /// 크게 보는 중인지 (이름표와 손쉬운 사용 동작의 이름이 바뀐다)
    var large = false { didSet { nameResize() } }

    private(set) var item: FileItem?
    private(set) var kind: CardRule.Kind?
    private let box = NSView()
    private let media = NSView()
    private let text = NSTextField(wrappingLabelWithString: "")
    private let name = NSTextField(labelWithString: "")
    private let detail = NSTextField(labelWithString: "")
    private let expandButton = IconButton(icon: "expand", tip: "훑어보기", key: "Space", size: CGSize(width: Tok.row, height: Tok.row), radius: Tok.row / 2)
    private let closeButton = IconButton(icon: "close", tip: "닫기", key: nil, size: CGSize(width: Tok.row, height: Tok.row), radius: Tok.row / 2)
    private let line = HairlineView()
    /// 동영상·소리의 재생 단추 (그림 자리 가운데). 누르기 전에는 재생하지 않는다 (사용자 결정: 파일을 훑을 때 갑자기 소리가 나지 않게)
    private let playButton = NSButton(title: "", target: nil, action: nil)
    /// 재생 중일 때만 있는 맥의 재생 화면 (재생 막대는 맥의 것을 쓴다)
    private var playerView: AVPlayerView?
    /// 확인용: 시험은 소리가 나지 않게 0으로 둔다
    static var testVolume: Float?
    /// 그림을 맡긴 차례: 늦게 온 옛 그림은 버린다
    private var gen = 0
    private(set) var hasImage = false
    /// 그림을 맡길 때의 카드 크기
    private var imageFor = CGSize.zero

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
        playButton.isBordered = false
        playButton.imagePosition = .imageOnly
        playButton.image = Icons.image("play", size: 20, label: "재생")
        playButton.contentTintColor = .white
        playButton.wantsLayer = true
        playButton.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.45).cgColor
        playButton.layer?.cornerRadius = 22
        playButton.toolTip = "재생"
        playButton.setAccessibilityLabel("재생")
        playButton.target = self
        playButton.action = #selector(playClicked)
        playButton.isHidden = true
        expandButton.setAccessibilityLabel("훑어보기")
        closeButton.setAccessibilityLabel("카드 닫기")

        for v in [media, text, playButton, line, name, detail, expandButton, closeButton] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            box.addSubview(v)
        }
        NSLayoutConstraint.activate([
            media.topAnchor.constraint(equalTo: box.topAnchor),
            media.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            media.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            media.bottomAnchor.constraint(equalTo: box.bottomAnchor, constant: -Self.footH),
            playButton.centerXAnchor.constraint(equalTo: media.centerXAnchor),
            playButton.centerYAnchor.constraint(equalTo: media.centerYAnchor),
            playButton.widthAnchor.constraint(equalToConstant: 44),
            playButton.heightAnchor.constraint(equalToConstant: 44),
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
        nameResize()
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

    // 카드 위를 눌러도 아래 칸으로 가지 않는다. 그림·글 자리를 누르면 크게·작게 (재생 중에는 그 자리가 재생 화면의 것이다)
    override func mouseDown(with event: NSEvent) {
        if playerView == nil, media.frame.contains(box.convert(event.locationInWindow, from: nil)) { onResize?() }
    }

    private func nameResize() {
        let name = large ? "작게 보기" : "크게 보기"
        media.toolTip = name
        setAccessibilityCustomActions([NSAccessibilityCustomAction(name: name) { [weak self] in self?.onResize?(); return true }])
    }

    @objc private func expandClicked() { onExpand?() }
    @objc private func closeClicked() { onClose?() }
    @objc private func playClicked() { startPlaying() }

    private var playable: Bool { kind == .video || kind == .audio }

    /// 카드 안에서 재생을 시작한다: 그림 자리에 맥의 재생 화면을 올린다
    func startPlaying() {
        guard let i = item, playable, playerView == nil else { return }
        let v = AVPlayerView()
        v.controlsStyle = .inline
        v.player = AVPlayer(url: URL(fileURLWithPath: i.path))
        if let volume = Self.testVolume { v.player?.volume = volume }
        v.translatesAutoresizingMaskIntoConstraints = false
        box.addSubview(v, positioned: .above, relativeTo: playButton)
        NSLayoutConstraint.activate([
            v.topAnchor.constraint(equalTo: media.topAnchor), v.bottomAnchor.constraint(equalTo: media.bottomAnchor),
            v.leadingAnchor.constraint(equalTo: media.leadingAnchor), v.trailingAnchor.constraint(equalTo: media.trailingAnchor),
        ])
        playerView = v
        playButton.isHidden = true
        v.player?.play()
    }

    /// 재생을 멈추고 재생 화면을 치운다 (다른 파일을 고르거나 카드가 사라질 때)
    func stopPlaying() {
        playerView?.player?.pause()
        playerView?.removeFromSuperview()
        playerView = nil
        playButton.isHidden = !playable
    }

    /// 그 파일을 보인다. 같은 파일을 다시 보이라고 하면 그대로 둔다 (그림을 다시 받지 않는다)
    func show(_ i: FileItem, kind k: CardRule.Kind) {
        if item?.path == i.path, item?.modified == i.modified, item?.size == i.size {
            // 같은 파일인데 카드 크기가 바뀌었으면(크게·작게) 그 크기의 그림을 다시 받는다
            if k != .text, bounds.size != imageFor { loadImage(i.path, cover: k == .image && !large) }
            return
        }
        item = i
        kind = k
        gen += 1
        stopPlaying()
        hasImage = false
        media.layer?.contents = nil
        text.isHidden = true
        name.attributedStringValue = NSAttributedString(string: i.name, attributes: TypeStyle.strong.attrs(Pal.text, truncate: .byTruncatingMiddle))
        detail.attributedStringValue = NSAttributedString(string: "\(Kinds.kind(i)) · \(Fmt.bytes(i.size))", attributes: TypeStyle.small.attrs(Pal.dim))
        setAccessibilityLabel("미리 보기 카드, \(i.name)")
        switch k {
        case .text: showText(i.path)
        case .image, .page, .video, .audio: loadImage(i.path, cover: k == .image && !large)
        }
    }

    /// 카드를 비운다 (숨길 때): 다음에 같은 파일을 골라도 새로 읽는다
    func clear() {
        item = nil
        kind = nil
        gen += 1
        stopPlaying()
        hasImage = false
        media.layer?.contents = nil
    }

    /// 글의 앞부분을 고정 폭 글자로 보인다 (글이 아닌 파일이면 비워 둔다).
    /// 뒷줄에서 읽는다: 답이 없는 네트워크 디스크의 파일을 골라도 앱이 멈추지 않는다. 늦게 온 옛 글은 버린다
    private func showText(_ path: String) {
        setText("")
        let my = gen
        let bytes = Self.textBytes
        Task { [weak self] in
            let body = await Task.detached(priority: .userInitiated) { CardText.read(path, upTo: bytes) }.value
            guard let self, self.gen == my else { return }
            self.setText(body)
        }
    }

    private func setText(_ body: String) {
        text.attributedStringValue = NSAttributedString(string: body, attributes: TypeStyle.mono.attrs(Pal.text, truncate: .byCharWrapping))
        text.isHidden = false
    }

    /// 맥이 만들어 주는 미리 보기 그림을 받는다 (뒷줄에서 만들고, 늦게 온 옛 그림은 버린다). 그림은 자리를 채우고, PDF 쪽은 다 보이게 넣는다. 크게 볼 때는 그림도 다 보이게 넣는다 (잘리지 않게)
    private func loadImage(_ path: String, cover: Bool) {
        gen += 1
        imageFor = bounds.size
        let my = gen
        let scale = window?.backingScaleFactor ?? 2
        let size = CGSize(width: max(bounds.width, 288), height: max(bounds.height - Self.footH, 184))
        // 소리 파일은 앨범 그림이 없으면 종류 아이콘을 받는다 (빈 카드가 되지 않게)
        let types: QLThumbnailGenerator.Request.RepresentationTypes = kind == .audio ? [.thumbnail, .icon] : .thumbnail
        let request = QLThumbnailGenerator.Request(fileAt: URL(fileURLWithPath: path), size: size, scale: scale, representationTypes: types)
        media.layer?.contentsGravity = cover ? .resizeAspectFill : .resizeAspect
        let video = kind == .video
        QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { [weak self] rep, _ in
            let made = rep?.cgImage
            Task { @MainActor in
                guard let self, self.gen == my else { return }
                var image = made
                // 맥이 동영상의 미리 보기 그림을 만들지 못할 때가 있다 (Intel 맥에서 보았다): 첫 장면을 직접 뽑는다
                if image == nil, video { image = await Self.firstFrame(path, within: CGSize(width: size.width * scale, height: size.height * scale)) }
                guard self.gen == my, let image else { return }
                self.media.layer?.contents = image
                self.hasImage = true
            }
        }
    }

    private static func firstFrame(_ path: String, within size: CGSize) async -> CGImage? {
        let maker = AVAssetImageGenerator(asset: AVURLAsset(url: URL(fileURLWithPath: path)))
        maker.appliesPreferredTrackTransform = true
        maker.maximumSize = size
        return try? await maker.image(at: .zero).image
    }

    // ── 확인용 (--selftest) ──
    var debugName: String { name.stringValue }
    var debugDetail: String { detail.stringValue }
    var debugText: String? { text.isHidden ? nil : text.stringValue }
    func debugPressExpand() { expandButton.performClick(nil) }
    func debugPressClose() { closeButton.performClick(nil) }
    /// 그림·글 자리를 누른 것처럼
    func debugPressMedia() { onResize?() }
    var debugMediaTip: String? { media.toolTip }
    var debugPlayShown: Bool { !playButton.isHidden }
    func debugPressPlay() { playButton.performClick(nil) }
    var debugHasPlayer: Bool { playerView != nil }
    /// 재생이 실제로 굴러가는지 (맥이 파일을 읽어 재생을 시작했는지)
    var debugPlaying: Bool { playerView?.player?.timeControlStatus == .playing }
    var debugPlayFailed: Bool { playerView?.player?.currentItem?.status == .failed }
    /// 확인용: 그림이 자리를 채우는지 (넘치는 곳은 잘린다). 아니면 다 보이게 넣는다
    var debugCovers: Bool { media.layer?.contentsGravity == .resizeAspectFill }
    var debugImageFor: CGSize { imageFor }
}

/// 카드에 보일 글 읽기. 규칙은 Windows판(src/app/preview.rs의 decode_text)과 같다:
/// 표식(BOM)이 있으면 그대로(UTF-8, UTF-16), NUL이 들어 있으면 글이 아니다, UTF-8로 읽히면 그대로
/// (읽기를 자른 자리가 글자 중간이면 그 앞까지), 아니면 옛 한글 파일(CP949)로 읽는다
nonisolated enum CardText {
    /// 보일 줄 수와 한 줄의 글자 수 (넘는 것은 보이지 않는다: 카드가 그보다 크지 않다)
    static let lines = 60
    static let lineChars = 400

    /// 파일의 앞부분을 글로 읽는다. 보통 파일이 아니면(이름 붙은 파이프, 장치 …) 열지 않는다: 열기만 해도 쓰는 쪽을 기다리며 멈춘다
    static func read(_ path: String, upTo bytes: Int) -> String {
        var st = stat()
        guard stat(path, &st) == 0, st.st_mode & S_IFMT == S_IFREG, let h = FileHandle(forReadingAtPath: path) else { return "" }
        defer { try? h.close() }
        return decode((try? h.read(upToCount: bytes)) ?? Data()) ?? ""
    }

    /// 글이 아니면(이진 파일) nil
    static func decode(_ data: Data) -> String? {
        let b = [UInt8](data)
        let text: String
        if b.starts(with: [0xEF, 0xBB, 0xBF]) {
            text = String(decoding: b.dropFirst(3), as: UTF8.self)
        } else if b.starts(with: [0xFF, 0xFE]) {
            text = utf16(b.dropFirst(2), bigEndian: false)
        } else if b.starts(with: [0xFE, 0xFF]) {
            text = utf16(b.dropFirst(2), bigEndian: true)
        } else if b.contains(0) {
            return nil
        } else if let s = utf8(b) {
            text = s
        } else {
            text = korean(b)
        }
        return tidy(text)
    }

    /// UTF-8로 읽는다. 끝의 잘린 글자(세 바이트까지)는 버린다. 가운데가 UTF-8이 아니면 nil
    private static func utf8(_ b: [UInt8]) -> String? {
        if let s = String(bytes: b, encoding: .utf8) { return s }
        for cut in 1...3 where cut <= b.count {
            // 잘린 글자여야 한다: 첫 바이트가 그보다 긴 글자의 머리이고 나머지는 이어지는 바이트
            let tail = b[(b.count - cut)...]
            guard let lead = tail.first, tail.dropFirst().allSatisfy({ $0 & 0xC0 == 0x80 }) else { continue }
            let want = lead >= 0xF0 ? 4 : lead >= 0xE0 ? 3 : lead >= 0xC2 ? 2 : 0
            if want > cut, let s = String(bytes: b[..<(b.count - cut)], encoding: .utf8) { return s }
        }
        return nil
    }

    private static func utf16(_ b: ArraySlice<UInt8>, bigEndian: Bool) -> String {
        let a = Array(b)
        let units = stride(from: 0, to: a.count - 1, by: 2).map { i -> UInt16 in
            let high = UInt16(a[bigEndian ? i : i + 1])
            let low = UInt16(a[bigEndian ? i + 1 : i])
            return (high << 8) | low
        }
        return String(decoding: units, as: UTF16.self)
    }

    /// 옛 한글 파일 (CP949). 끝의 잘린 글자는 버리고, 그래도 읽히지 않으면 읽히는 글자만 남긴다
    private static func korean(_ b: [UInt8]) -> String {
        let cp949 = String.Encoding(rawValue: CFStringConvertEncodingToNSStringEncoding(CFStringEncoding(CFStringEncodings.dosKorean.rawValue)))
        for cut in 0...min(1, b.count) {
            if let s = String(bytes: b[..<(b.count - cut)], encoding: cp949) { return s }
        }
        return String(decoding: b, as: UTF8.self)
    }

    /// 앞쪽 줄만, 줄마다 앞쪽 글자만, 탭은 칸 넷으로
    private static func tidy(_ s: String) -> String {
        s.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).prefix(lines)
            .map { String($0.prefix(lineChars)).replacingOccurrences(of: "\t", with: "    ") }
            .joined(separator: "\n")
    }
}
